#!/usr/bin/env python3
"""Independent headless judge for bifolio-srx (Component 2).

Validates:
  1. Emitted SRX 2.0 ruleset (`bifolio srx-export`) against OpenXLIFF srx20.xsd via xmllint
  2. Multilingual sentence boundary agreement (Precision, Recall, F1 >= 99%) vs Okapi Framework 1.48.0
     SRXDocument on real multilingual paragraphs from OPUS across EN, DE, FR, ES, JA, AR
  3. Throughput speedup ratio (>= 5.0x vs Okapi SRXDocument)
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from common import (
    CORPUS_DIR,
    HELPERS_DIR,
    OKAPI_DIR,
    SCHEMAS_DIR,
    emit_result,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    run_xmllint,
)

TARGETS = {
    "srx_xsd_valid": True,
    "boundary_f1_pct": 99.0,
    "speedup_vs_okapi": 5.0,
}

SEG_RE = re.compile(r'<tuv\s+xml:lang="([^"]+)"[^>]*>\s*<seg>(.*?)</seg>\s*</tuv>')
XML_UNESCAPE = {
    "&amp;": "&",
    "&lt;": "<",
    "&gt;": ">",
    "&quot;": '"',
    "&apos;": "'",
}

CURATED_STRESS: dict[str, list[str]] = {
    "en": [
        "Dr. Smith went to Washington, D.C. yesterday. He met Prof. Jones at 3.5 miles away! Did they talk?",
        "Mrs. Davis paid $19.95 for v2.1 of the app. Wait... is that true? Yes, e.g. on Tuesday.",
        "See Fig. 3 on p. 12 for details. Mr. Brown confirmed it with St. Louis HQ.",
        "The U.S. government issued a statement. No. 42 was approved immediately! Are you ready?",
    ],
    "de": [
        "Am 12. Mai traf Dr. Müller z. B. Frau Schmidt. Das war sehr wichtig!",
        "Hr. Weber kam um 14.30 Uhr an. Er sagte ca. 50 Wörter! War das genug?",
        "Vgl. Abs. 2 bzw. S. 14 im Handbuch. Prof. Klein stimmte zu.",
    ],
    "fr": [
        "M. Dupont est arrivé à Paris. Il a parlé avec Mme. Martin! Est-ce vrai?",
        "Dr. Laurent habite au no. 12 rue Victor Hugo. Il arrive demain. Êtes-vous prêt?",
        "Mlle. Bernard a lu l'article p. 45. C'était excellent!",
    ],
    "es": [
        "El Sr. García llegó a Madrid. ¿Cómo está usted? ¡Muy bien!",
        "La Dra. López vive en el núm. 8. Ella trabaja allí. ¿Cuándo vuelve?",
        "El Prof. Martínez explicó el cap. 3 del libro. Todos entendieron.",
    ],
    "ja": [
        "今日は良い天気です。明日も晴れるでしょう！本当ですか？",
        "東京駅に到着しました。これから会議に向かいます。よろしくお願いします。",
        "新しいバージョンが公開されました！今すぐ更新しますか？はい、更新します。",
    ],
    "ar": [
        "ذهب أحمد إلى السوق. اشترى تفاحاً طازجاً! هل تحب الفاكهة؟",
        "وصل التحديث الجديد اليوم. يرجى حفظ عملك قبل إعادة التشغيل. هل أنت متأكد؟",
        "هذا البرنامج سريع جداً! يدعم العديد من اللغات. جربه الآن.",
    ],
}


def unescape_xml(s: str) -> str:
    for k, v in XML_UNESCAPE.items():
        s = s.replace(k, v)
    return s.strip()


def extract_opus_sentences(tmx_path: Path, lang_prefix: str, needed: int) -> list[str]:
    sentences: list[str] = []
    if not tmx_path.is_file():
        return sentences
    seen: set[str] = set()
    end_punct = (".", "!", "?", "。", "！", "？", "؟")
    with tmx_path.open("r", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            if "<tuv" not in line:
                continue
            m = SEG_RE.search(line)
            if not m:
                continue
            lang, raw = m.group(1).lower(), m.group(2)
            if not (lang == lang_prefix or lang.startswith(lang_prefix + "-") or lang.startswith(lang_prefix + "_")):
                continue
            text = unescape_xml(raw)
            if len(text) < 12 or len(text) > 180:
                continue
            if "\n" in text or "\t" in text or "<" in text or ">" in text:
                continue
            if not text.endswith(end_punct):
                continue
            if text in seen:
                continue
            seen.add(text)
            sentences.append(text)
            if len(sentences) >= needed:
                break
    return sentences


def build_multilingual_paragraphs(per_lang: int) -> list[dict[str, str]]:
    sources = {
        "en": CORPUS_DIR / "opus-tmx" / "gnome-en-fr.tmx",
        "de": CORPUS_DIR / "opus-tmx" / "gnome-de-en.tmx",
        "fr": CORPUS_DIR / "opus-tmx" / "gnome-en-fr.tmx",
        "es": CORPUS_DIR / "opus-tmx" / "gnome-en-es.tmx",
        "ja": CORPUS_DIR / "opus-tmx" / "tatoeba-en-ja.tmx",
        "ar": CORPUS_DIR / "opus-tmx" / "tatoeba-ar-en.tmx",
    }
    paragraphs: list[dict[str, str]] = []
    pid = 0
    for lang, tmx_path in sources.items():
        # Include curated stress paragraphs first
        curated = CURATED_STRESS.get(lang, [])
        for text in curated:
            pid += 1
            paragraphs.append({"id": f"{lang}_{pid}", "locale": lang, "text": text})

        rem = max(0, per_lang - len(curated))
        sents = extract_opus_sentences(tmx_path, lang, rem * 3 + 10)
        joiner = "" if lang == "ja" else " "
        idx = 0
        for p_i in range(rem):
            chunk_len = 2 + (p_i % 3)  # 2, 3, or 4 sentences per paragraph
            if idx + chunk_len > len(sents):
                break
            para = joiner.join(sents[idx : idx + chunk_len])
            idx += chunk_len
            pid += 1
            paragraphs.append({"id": f"{lang}_{pid}", "locale": lang, "text": para})
    return paragraphs


def escape_tsv(s: str) -> str:
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")


def canonical_boundaries(text: str, segments: list[dict[str, Any]]) -> set[int]:
    """Return canonical UTF-8 byte offsets of internal split boundaries (trimmed of trailing whitespace)."""
    if len(segments) <= 1:
        return set()
    raw = text.encode("utf-8")
    total_len = len(raw)
    bounds: set[int] = set()
    ws_bytes = (0x20, 0x09, 0x0A, 0x0D)
    for seg in segments[:-1]:
        end_b = int(seg.get("end_byte", 0))
        if end_b <= 0 or end_b >= total_len:
            continue
        while end_b > 0 and raw[end_b - 1] in ws_bytes:
            end_b -= 1
        if 0 < end_b < total_len:
            bounds.add(end_b)
    return bounds


def run_okapi_srx(paragraphs: list[dict[str, str]], tsv_path: Path) -> dict[str, Any]:
    lines = [f"{p['id']}\t{p['locale']}\t{escape_tsv(p['text'])}" for p in paragraphs]
    tsv_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    cp = str(OKAPI_DIR / "lib" / "*")
    cmd = ["java", "-cp", cp, str(HELPERS_DIR / "OkapiSrxRunner.java"), str(tsv_path)]
    res = subprocess.run(cmd, capture_output=True, text=True, timeout=180)
    if res.returncode != 0:
        raise RuntimeError(f"OkapiSrxRunner failed (rc={res.returncode}): {res.stderr[:400]}")
    return json.loads(res.stdout)


def main() -> int:
    parser = make_arg_parser("Bifolio SRX 2.0 independent judge")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(missing_binary_result("judge_srx", "bifolio-srx", mode, TARGETS), args.out_json)

    t0 = time.perf_counter()
    details: dict[str, Any] = {}
    srx_xsd = SCHEMAS_DIR / "srx20.xsd"

    with tempfile.TemporaryDirectory(prefix="bifolio_srx_") as tmp_str:
        tmp = Path(tmp_str)

        # ------------------------------------------------------------------
        # 1. Validate bifolio srx-export against srx20.xsd
        # ------------------------------------------------------------------
        exported_srx = tmp / "default.srx"
        rc_exp, _, err_exp, _ = run_bifolio(bin_path, ["srx-export", "-o", str(exported_srx), "--json"], timeout=30)
        srx_xsd_valid = False
        srx_xsd_err = ""
        if rc_exp == 0 and exported_srx.is_file():
            srx_xsd_valid, srx_xsd_err = run_xmllint(["--schema", str(srx_xsd), str(exported_srx)])
        else:
            srx_xsd_err = f"srx-export failed rc={rc_exp}: {err_exp[:200]}"
        details["srx_export"] = {"xsd_valid": srx_xsd_valid, "error": srx_xsd_err[:200]}

        # ------------------------------------------------------------------
        # 2. Build multilingual OPUS paragraph corpus (EN, DE, FR, ES, JA, AR)
        # ------------------------------------------------------------------
        per_lang = 100 if mode == "fast" else 500
        paragraphs = build_multilingual_paragraphs(per_lang)
        details["total_paragraphs"] = len(paragraphs)

        # ------------------------------------------------------------------
        # 3. Run Okapi Framework SRXDocument oracle
        # ------------------------------------------------------------------
        okapi_out = run_okapi_srx(paragraphs, tmp / "batch.tsv")
        okapi_ms = float(okapi_out["elapsed_ms"])
        okapi_by_id = {r["id"]: r for r in okapi_out["results"]}

        # ------------------------------------------------------------------
        # 4. Run bifolio segment --batch
        # ------------------------------------------------------------------
        batch_jsonl = tmp / "batch.jsonl"
        batch_jsonl.write_text("\n".join(json.dumps(p, ensure_ascii=False) for p in paragraphs) + "\n", encoding="utf-8")

        rc_seg, stdout_seg, stderr_seg, wall_ms = run_bifolio(
            bin_path,
            ["segment", "--locale", "en", "--batch", str(batch_jsonl), "--json"],
            timeout=120,
        )
        if rc_seg != 0:
            result = {
                "judge": "judge_srx",
                "component": "bifolio-srx",
                "mode": mode,
                "passed": False,
                "metrics": {"srx_xsd_valid": srx_xsd_valid, "boundary_f1_pct": 0.0, "speedup_vs_okapi": 0.0},
                "targets": TARGETS,
                "elapsed_sec": round(time.perf_counter() - t0, 2),
                "details": details,
                "error": f"bifolio segment failed rc={rc_seg}: {stderr_seg[:300]}",
            }
            return emit_result(result, args.out_json)

        bif_out = json.loads(stdout_seg)
        bif_ms = float(bif_out.get("elapsed_ms") or wall_ms)
        if bif_ms <= 0.0:
            bif_ms = max(wall_ms, 0.001)
        bif_by_id = {r["id"]: r for r in bif_out.get("results", [])}

        # ------------------------------------------------------------------
        # 5. Compute exact boundary Precision / Recall / F1 overall & per-lang
        # ------------------------------------------------------------------
        tp_all = fp_all = fn_all = 0
        per_lang_stats: dict[str, dict[str, int]] = {}
        mismatches: list[dict[str, Any]] = []

        for p in paragraphs:
            pid = p["id"]
            lang = p["locale"]
            text = p["text"]
            st = per_lang_stats.setdefault(lang, {"tp": 0, "fp": 0, "fn": 0, "paragraphs": 0})
            st["paragraphs"] += 1

            gold = canonical_boundaries(text, okapi_by_id[pid]["segments"])
            pred = canonical_boundaries(text, bif_by_id.get(pid, {}).get("segments", []))

            tp = len(gold & pred)
            fp = len(pred - gold)
            fn = len(gold - pred)
            tp_all += tp
            fp_all += fp
            fn_all += fn
            st["tp"] += tp
            st["fp"] += fp
            st["fn"] += fn

            if (fp > 0 or fn > 0) and len(mismatches) < 15:
                mismatches.append({
                    "id": pid,
                    "locale": lang,
                    "text": text[:160],
                    "gold_bounds": sorted(gold),
                    "pred_bounds": sorted(pred),
                })

        def prf(tp: int, fp: int, fn: int) -> tuple[float, float, float]:
            prec = (100.0 * tp / (tp + fp)) if (tp + fp) else 100.0
            rec = (100.0 * tp / (tp + fn)) if (tp + fn) else 100.0
            f1 = (2.0 * prec * rec / (prec + rec)) if (prec + rec) else 0.0
            return round(prec, 3), round(rec, 3), round(f1, 3)

        prec_all, rec_all, f1_all = prf(tp_all, fp_all, fn_all)
        per_lang_summary = {}
        for lang, st in sorted(per_lang_stats.items()):
            p_l, r_l, f_l = prf(st["tp"], st["fp"], st["fn"])
            per_lang_summary[lang] = {
                "paragraphs": st["paragraphs"],
                "precision_pct": p_l,
                "recall_pct": r_l,
                "f1_pct": f_l,
            }

        speedup = okapi_ms / bif_ms if bif_ms > 0 else 0.0
        details["per_language"] = per_lang_summary
        details["timing"] = {
            "okapi_elapsed_ms": round(okapi_ms, 3),
            "bifolio_elapsed_ms": round(bif_ms, 3),
            "bifolio_wall_ms": round(wall_ms, 3),
        }
        details["sample_mismatches"] = mismatches

    metrics = {
        "srx_xsd_valid": srx_xsd_valid,
        "boundary_precision_pct": prec_all,
        "boundary_recall_pct": rec_all,
        "boundary_f1_pct": f1_all,
        "speedup_vs_okapi": round(speedup, 2),
    }

    passed = (
        srx_xsd_valid is True
        and f1_all >= TARGETS["boundary_f1_pct"]
        and speedup >= TARGETS["speedup_vs_okapi"]
    )
    result = {
        "judge": "judge_srx",
        "component": "bifolio-srx",
        "mode": mode,
        "passed": passed,
        "metrics": metrics,
        "targets": TARGETS,
        "elapsed_sec": round(time.perf_counter() - t0, 2),
        "details": details,
        "error": None,
    }
    return emit_result(result, args.out_json)


if __name__ == "__main__":
    sys.exit(main())
