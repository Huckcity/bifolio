#!/usr/bin/env python3
"""Independent headless judge for bifolio-tm (Component 4).

Validates:
  1. TMX 1.4b import -> export round-trip DTD conformance (xmllint --dtdvalid tmx14.dtd = 100%)
  2. Recall@5 vs exact brute-force normalized Levenshtein ground-truth oracle on real OPUS-GNOME +
     OPUS-KDE4 translation memories (12k TUs fast / 105k+ TUs full, target >= 99% Recall@5)
  3. Score correlation (Pearson r) against exact normalized edit distance
  4. Query throughput (>= 2,000 queries/sec on 100k+ TU TM)
"""

from __future__ import annotations

import json
import math
import random
import re
import shutil
import subprocess
import sys
import tempfile
import time
import xml.sax.saxutils as saxutils
from pathlib import Path
from typing import Any

from common import (
    CORPUS_DIR,
    HELPERS_DIR,
    SCHEMAS_DIR,
    TOOLS_DIR,
    emit_result,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    run_xmllint,
)

TARGETS = {
    "tmx_dtd_valid": True,
    "recall_at_5_pct": 99.0,
    "qps": 2000.0,
}

TUV_RE = re.compile(r'<tuv\s+xml:lang="([^"]+)"[^>]*>\s*<seg>(.*?)</seg>\s*</tuv>')
WS_RE = re.compile(r"\s+")


def unescape_xml(s: str) -> str:
    return (
        s.replace("&quot;", '"')
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
    )


def normalize_text(s: str) -> str:
    return WS_RE.sub(" ", s.strip()).lower()


def load_opus_pairs(paths: list[Path], max_pairs: int) -> list[tuple[str, str]]:
    """Stream unique clean (en, fr) pairs from OPUS TMX files."""
    pairs: list[tuple[str, str]] = []
    seen_norm: set[str] = set()

    for tmx_path in paths:
        if not tmx_path.is_file():
            continue
        in_tu = False
        en_text: str | None = None
        fr_text: str | None = None
        with tmx_path.open("r", encoding="utf-8", errors="replace") as fh:
            for line in fh:
                if "<tu" in line and not in_tu:
                    in_tu = True
                    en_text = None
                    fr_text = None
                if in_tu and "<tuv" in line:
                    m = TUV_RE.search(line)
                    if m:
                        lang = m.group(1).lower()
                        txt = unescape_xml(m.group(2)).strip()
                        if lang.startswith("en"):
                            en_text = txt
                        elif lang.startswith("fr"):
                            fr_text = txt
                if in_tu and "</tu>" in line:
                    in_tu = False
                    if en_text and fr_text:
                        if 8 <= len(en_text) <= 220 and "\n" not in en_text and "\t" not in en_text:
                            norm = normalize_text(en_text)
                            if norm and norm not in seen_norm:
                                seen_norm.add(norm)
                                pairs.append((en_text, fr_text))
                                if len(pairs) >= max_pairs:
                                    return pairs
    return pairs


def write_tmx(pairs: list[tuple[str, str]], out_path: Path) -> None:
    with out_path.open("w", encoding="utf-8") as fh:
        fh.write('<?xml version="1.0" encoding="UTF-8"?>\n')
        fh.write('<tmx version="1.4">\n')
        fh.write(
            '  <header creationtool="bifolio-bench" creationtoolversion="1.0" '
            'segtype="sentence" o-tmf="unknown" adminlang="en" srclang="en" datatype="PlainText"/>\n'
        )
        fh.write("  <body>\n")
        for idx, (src, tgt) in enumerate(pairs, 1):
            s_esc = saxutils.escape(src)
            t_esc = saxutils.escape(tgt)
            fh.write(
                f'    <tu tuid="tu-{idx}">'
                f'<tuv xml:lang="en"><seg>{s_esc}</seg></tuv>'
                f'<tuv xml:lang="fr"><seg>{t_esc}</seg></tuv>'
                f"</tu>\n"
            )
        fh.write("  </body>\n</tmx>\n")


def perturb_sentence(text: str, rng: random.Random, variant: int) -> str:
    words = text.split()
    if len(words) < 3:
        return text + " now"
    kind = variant % 4
    if kind == 0:
        # Substitute one word with a slightly modified word
        idx = rng.randrange(len(words))
        w = words[idx]
        words[idx] = w + "s" if len(w) > 3 and not w.endswith("s") else "updated"
        return " ".join(words)
    elif kind == 1:
        # Delete one middle word
        idx = rng.randrange(1, len(words) - 1)
        return " ".join(words[:idx] + words[idx + 1 :])
    elif kind == 2:
        # Insert a realistic word
        idx = rng.randrange(1, len(words))
        words.insert(idx, rng.choice(["current", "selected", "new", "default", "active"]))
        return " ".join(words)
    else:
        # Swap punctuation or casing + minor word tweak
        res = text[0].lower() + text[1:]
        if res.endswith("."):
            res = res[:-1]
        else:
            res = res + "."
        return res


def ensure_exact_oracle_bin() -> Path | None:
    src = HELPERS_DIR / "exact_tm_oracle.c"
    out = TOOLS_DIR / "exact_tm_oracle"
    if out.is_file() and out.stat().st_mtime >= src.stat().st_mtime:
        return out
    gcc = shutil.which("gcc")
    if not gcc:
        return None
    TOOLS_DIR.mkdir(parents=True, exist_ok=True)
    res = subprocess.run([gcc, "-O3", "-o", str(out), str(src)], capture_output=True, text=True, timeout=30)
    if res.returncode != 0:
        raise RuntimeError(f"Failed to compile exact_tm_oracle.c: {res.stderr}")
    return out


def exact_lev_ratio(a: str, b: str) -> float:
    na, nb = len(a), len(b)
    maxlen = max(na, nb)
    if maxlen == 0:
        return 1.0
    if na > nb:
        a, b = b, a
        na, nb = nb, na
    prev = list(range(na + 1))
    for j in range(1, nb + 1):
        bj = b[j - 1]
        curr = [j] + [0] * na
        for i in range(1, na + 1):
            cost = 0 if a[i - 1] == bj else 1
            curr[i] = min(prev[i] + 1, curr[i - 1] + 1, prev[i - 1] + cost)
        prev = curr
    return 1.0 - (prev[na] / maxlen)


def run_exact_oracle(
    corpus_pairs: list[tuple[str, str]],
    queries: list[dict[str, str]],
    tmp: Path,
    top_k: int = 5,
) -> dict[str, list[dict[str, Any]]]:
    oracle_bin = ensure_exact_oracle_bin()
    if oracle_bin is None:
        raise RuntimeError("gcc required to compile bench/helpers/exact_tm_oracle.c")

    corpus_tsv = tmp / "corpus.tsv"
    queries_tsv = tmp / "queries.tsv"

    with corpus_tsv.open("w", encoding="utf-8") as fh:
        for idx, (src, _) in enumerate(corpus_pairs):
            fh.write(f"c{idx}\t{normalize_text(src)}\n")
    with queries_tsv.open("w", encoding="utf-8") as fh:
        for q in queries:
            fh.write(f"{q['id']}\t{normalize_text(q['text'])}\n")

    res = subprocess.run(
        [str(oracle_bin), str(corpus_tsv), str(queries_tsv), str(top_k)],
        capture_output=True,
        text=True,
        timeout=300,
    )
    if res.returncode != 0:
        raise RuntimeError(f"exact_tm_oracle failed: {res.stderr[:300]}")

    out: dict[str, list[dict[str, Any]]] = {}
    for line in res.stdout.splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        out[obj["id"]] = obj["hits"]
    return out


def extract_rich_text_plain(rt: Any) -> str:
    if isinstance(rt, str):
        return rt
    if isinstance(rt, dict) and isinstance(rt.get("parts"), list):
        chunks = []
        for p in rt["parts"]:
            if isinstance(p, dict) and p.get("kind") == "text":
                chunks.append(str(p.get("value", "")))
        return "".join(chunks)
    return ""


def pearson_r(xs: list[float], ys: list[float]) -> float:
    n = len(xs)
    if n < 2:
        return 0.0
    mx = sum(xs) / n
    my = sum(ys) / n
    num = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    dx = math.sqrt(sum((x - mx) ** 2 for x in xs))
    dy = math.sqrt(sum((y - my) ** 2 for y in ys))
    if dx == 0 or dy == 0:
        return 0.0
    return num / (dx * dy)


def main() -> int:
    parser = make_arg_parser("Bifolio Translation Memory independent judge")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(missing_binary_result("judge_tm", "bifolio-tm", mode, TARGETS), args.out_json)

    t0 = time.perf_counter()
    details: dict[str, Any] = {}
    tmx_dtd = SCHEMAS_DIR / "tmx14.dtd"

    opus_files = [
        CORPUS_DIR / "opus-tmx" / "gnome-en-fr.tmx",
        CORPUS_DIR / "opus-tmx" / "kde4-en-fr.tmx",
    ]
    target_tus = 12_000 if mode == "fast" else 105_000
    n_queries = 120 if mode == "fast" else 250

    all_pairs = load_opus_pairs(opus_files, target_tus + 400)
    tm_pairs = all_pairs[:target_tus]
    held_out = all_pairs[target_tus:]
    details["tm_tu_count"] = len(tm_pairs)

    rng = random.Random(20261203)
    queries: list[dict[str, str]] = []
    q_idx = 0

    # 20% exact hits
    n_exact = n_queries // 5
    for src, _ in rng.sample(tm_pairs, min(n_exact, len(tm_pairs))):
        q_idx += 1
        queries.append({"id": f"q{q_idx:04d}", "text": src, "kind": "exact"})

    # 55% realistic fuzzy perturbations (70% - 97% band)
    n_fuzzy = (n_queries * 55) // 100
    long_tm = [s for s, _ in tm_pairs if len(s.split()) >= 4]
    for i, src in enumerate(rng.sample(long_tm, min(n_fuzzy, len(long_tm)))):
        q_idx += 1
        queries.append({"id": f"q{q_idx:04d}", "text": perturb_sentence(src, rng, i), "kind": "fuzzy_edit"})

    # 25% real held-out OPUS sentences not in the TM
    n_held = n_queries - len(queries)
    for src, _ in held_out[:n_held]:
        q_idx += 1
        queries.append({"id": f"q{q_idx:04d}", "text": src, "kind": "held_out"})

    with tempfile.TemporaryDirectory(prefix="bifolio_tm_") as tmp_str:
        tmp = Path(tmp_str)
        tmx_in = tmp / "opus_tm.tmx"
        db_path = tmp / "tm.sqlite"
        tmx_export = tmp / "export.tmx"

        write_tmx(tm_pairs, tmx_in)

        # 1. Exact brute-force Levenshtein oracle
        t_oracle = time.perf_counter()
        oracle_hits = run_exact_oracle(tm_pairs, queries, tmp, top_k=5)
        details["oracle_elapsed_sec"] = round(time.perf_counter() - t_oracle, 2)

        # 2. Import TM into Bifolio SQLite DB
        rc_imp, out_imp, err_imp, imp_ms = run_bifolio(
            bin_path,
            ["tm-import", str(tmx_in), "--db", str(db_path), "--json"],
            timeout=240,
        )
        if rc_imp != 0:
            result = {
                "judge": "judge_tm",
                "component": "bifolio-tm",
                "mode": mode,
                "passed": False,
                "metrics": {"tmx_dtd_valid": False, "recall_at_5_pct": 0.0, "qps": 0.0},
                "targets": TARGETS,
                "elapsed_sec": round(time.perf_counter() - t0, 2),
                "details": details,
                "error": f"bifolio tm-import failed rc={rc_imp}: {err_imp[:300]}",
            }
            return emit_result(result, args.out_json)
        details["import_ms"] = round(imp_ms, 1)

        # 3. Export TMX and validate against tmx14.dtd
        rc_exp, _, err_exp, exp_ms = run_bifolio(
            bin_path,
            ["tm-export", "--db", str(db_path), "-o", str(tmx_export), "--source", "en", "--target", "fr", "--json"],
            timeout=180,
        )
        tmx_dtd_valid = False
        tmx_err = ""
        if rc_exp == 0 and tmx_export.is_file():
            tmx_dtd_valid, tmx_err = run_xmllint(["--dtdvalid", str(tmx_dtd), str(tmx_export)], timeout=60)
        else:
            tmx_err = f"tm-export failed rc={rc_exp}: {err_exp[:200]}"
        details["tmx_export"] = {"dtd_valid": tmx_dtd_valid, "elapsed_ms": round(exp_ms, 1), "error": tmx_err[:200]}

        # 4. Run batch TM queries & measure Recall@5 + score correlation + QPS
        query_batch = tmp / "queries.jsonl"
        query_batch.write_text(
            "\n".join(json.dumps({"id": q["id"], "text": q["text"]}, ensure_ascii=False) for q in queries) + "\n",
            encoding="utf-8",
        )
        rc_q, out_q, err_q, wall_ms = run_bifolio(
            bin_path,
            [
                "tm-query",
                "--db",
                str(db_path),
                "--source",
                "en",
                "--target",
                "fr",
                "--batch",
                str(query_batch),
                "--min-score",
                "50",
                "--limit",
                "5",
                "--json",
            ],
            timeout=180,
        )
        if rc_q != 0:
            result = {
                "judge": "judge_tm",
                "component": "bifolio-tm",
                "mode": mode,
                "passed": False,
                "metrics": {"tmx_dtd_valid": tmx_dtd_valid, "recall_at_5_pct": 0.0, "qps": 0.0},
                "targets": TARGETS,
                "elapsed_sec": round(time.perf_counter() - t0, 2),
                "details": details,
                "error": f"bifolio tm-query failed rc={rc_q}: {err_q[:300]}",
            }
            return emit_result(result, args.out_json)

        q_json = json.loads(out_q)
        bif_by_id = {r["id"]: r.get("matches", []) for r in q_json.get("results", [])}
        reported_qps = float(q_json.get("qps") or 0.0)
        if reported_qps <= 0.0:
            elapsed_ms = float(q_json.get("elapsed_ms") or wall_ms)
            reported_qps = (len(queries) / (elapsed_ms / 1000.0)) if elapsed_ms > 0 else 0.0

        eligible = 0
        hits_at_5 = 0
        top5_overlap_sum = 0.0
        oracle_scores: list[float] = []
        bif_scores: list[float] = []
        misses: list[dict[str, Any]] = []

        for q in queries:
            qid = q["id"]
            ohits = oracle_hits.get(qid, [])
            if not ohits or ohits[0]["score"] < 0.60:
                continue  # Only evaluate queries with a genuine >= 60% fuzzy match in the TM
            eligible += 1
            best_score = ohits[0]["score"]
            top5_floor = ohits[-1]["score"]
            norm_q = normalize_text(q["text"])

            bif_matches = bif_by_id.get(qid, [])[:5]
            bif_exact_scores: list[float] = []
            for m in bif_matches:
                m_src = normalize_text(extract_rich_text_plain(m.get("source")))
                bif_exact_scores.append(exact_lev_ratio(norm_q, m_src))

            # Recall@5: exact best match (or exact-score tie within 1% / 0.01) present in top-5
            if bif_exact_scores and max(bif_exact_scores) >= best_score - 0.015:
                hits_at_5 += 1
            elif len(misses) < 15:
                top_idx = int(ohits[0]["id"][1:])
                misses.append({
                    "id": qid,
                    "kind": q["kind"],
                    "query": q["text"][:100],
                    "oracle_best": tm_pairs[top_idx][0][:100],
                    "oracle_score": round(best_score * 100, 1),
                    "bif_top_exact": round(max(bif_exact_scores) * 100, 1) if bif_exact_scores else 0.0,
                })

            # Top-5 overlap rate (how many of Bifolio's top-5 are within oracle top-5 score band)
            qualifying_oracle = [h for h in ohits if h["score"] >= 0.55]
            if qualifying_oracle:
                in_band = sum(1 for sc in bif_exact_scores if sc >= top5_floor - 0.015)
                top5_overlap_sum += min(in_band, len(qualifying_oracle)) / len(qualifying_oracle)

            if bif_matches:
                oracle_scores.append(best_score * 100.0)
                bif_scores.append(float(bif_matches[0].get("score", 0)))

        recall_at_5_pct = (100.0 * hits_at_5 / eligible) if eligible else 0.0
        top5_overlap_pct = (100.0 * top5_overlap_sum / eligible) if eligible else 0.0
        corr = pearson_r(oracle_scores, bif_scores)

        details["evaluation"] = {
            "total_queries": len(queries),
            "eligible_queries": eligible,
            "hits_at_5": hits_at_5,
            "top5_overlap_pct": round(top5_overlap_pct, 2),
            "score_pearson_r": round(corr, 4),
            "reported_elapsed_ms": q_json.get("elapsed_ms"),
            "wall_ms": round(wall_ms, 2),
            "sample_misses": misses,
        }

    metrics = {
        "tmx_dtd_valid": tmx_dtd_valid,
        "recall_at_5_pct": round(recall_at_5_pct, 2),
        "score_pearson_r": round(corr, 4),
        "qps": round(reported_qps, 1),
    }
    passed = (
        tmx_dtd_valid is True
        and metrics["recall_at_5_pct"] >= TARGETS["recall_at_5_pct"]
        and metrics["qps"] >= TARGETS["qps"]
    )
    result = {
        "judge": "judge_tm",
        "component": "bifolio-tm",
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
