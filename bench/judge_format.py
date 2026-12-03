#!/usr/bin/env python3
"""Independent headless judge for bifolio-format (Component 1).

Validates:
  1. OASIS XLIFF 2.1/2.0 official conformance test suite (valid accept >= 99%, invalid reject 100%)
  2. Emitted XLIFF 2.1 against OASIS xliff_core_2.0.xsd and XLIFF 1.2 against xliff-core-1.2-transitional.xsd
  3. GNU Gettext .po corpus (GNOME GTK/GIMP + Git) round-trip + extract/reconstruct via msgfmt --check --strict & msgcmp
  4. Mozilla Firefox .ftl corpus round-trip via @fluent/syntax
  5. Android strings.xml corpus (Thunderbird + AntennaPod) round-trip via xmllint + ElementTree equivalence
  6. TMX 1.4b round-trip validated via xmllint --dtdvalid tmx14.dtd
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

from common import (
    CORPUS_DIR,
    SCHEMAS_DIR,
    emit_result,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    run_node_oracle,
    run_xmllint,
)

TARGETS = {
    "xliff2_valid_pct": 99.0,
    "xliff2_invalid_reject_pct": 100.0,
    "xliff_xsd_valid_pct": 100.0,
    "po_msgfmt_clean_pct": 100.0,
    "ftl_roundtrip_pct": 100.0,
    "android_roundtrip_pct": 100.0,
    "tmx_dtd_valid_pct": 100.0,
}

SAMPLE_XLIFF12 = """<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="messages.po" source-language="en" target-language="fr" datatype="plaintext">
    <body>
      <trans-unit id="u1">
        <source>Save changes</source>
        <target>Enregistrer les modifications</target>
      </trans-unit>
      <trans-unit id="u2">
        <source>Open <g id="1">Settings</g> now</source>
        <target>Ouvrir <g id="1">Paramètres</g> maintenant</target>
      </trans-unit>
    </body>
  </file>
</xliff>
"""


def strided_sample(items: list[Path], limit: int) -> list[Path]:
    if len(items) <= limit:
        return items
    step = len(items) / limit
    return [items[int(i * step)] for i in range(limit)]


def check_msgfmt(po_path: Path) -> tuple[bool, str]:
    with tempfile.NamedTemporaryFile(suffix=".mo", delete=True) as tmp_mo:
        res = subprocess.run(
            ["msgfmt", "--check", "--strict", "-o", tmp_mo.name, str(po_path)],
            capture_output=True,
            text=True,
            timeout=30,
        )
        return res.returncode == 0, (res.stderr or res.stdout).strip()


def check_msgcmp(out_po: Path, orig_po: Path) -> tuple[bool, str]:
    res = subprocess.run(
        ["msgcmp", "--use-untranslated", "--use-fuzzy", str(out_po), str(orig_po)],
        capture_output=True,
        text=True,
        timeout=30,
    )
    return res.returncode == 0, (res.stderr or res.stdout).strip()


def parse_android_xml_map(xml_path: Path) -> dict[str, Any]:
    tree = ET.parse(xml_path)
    root = tree.getroot()
    out: dict[str, Any] = {}
    for child in root:
        tag = child.tag
        name = child.attrib.get("name")
        if not name:
            continue
        if tag == "string":
            out[f"string:{name}"] = "".join(child.itertext())
        elif tag == "plurals":
            out[f"plurals:{name}"] = {
                item.attrib.get("quantity", ""): "".join(item.itertext())
                for item in child
                if item.tag == "item"
            }
        elif tag == "string-array":
            out[f"array:{name}"] = [
                "".join(item.itertext()) for item in child if item.tag == "item"
            ]
    return out


def make_tmx_slice(src_tmx: Path, dst_tmx: Path, max_tus: int) -> int:
    count = 0
    lines_out: list[str] = []
    in_tu = False
    tu_buf: list[str] = []
    header_done = False

    with src_tmx.open("r", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            if not header_done:
                lines_out.append(line)
                if "<body>" in line:
                    header_done = True
                continue
            if not in_tu and ("<tu>" in line or "<tu " in line):
                in_tu = True
                tu_buf = [line]
                if "</tu>" in line:
                    in_tu = False
                    lines_out.extend(tu_buf)
                    count += 1
                    if count >= max_tus:
                        break
            elif in_tu:
                tu_buf.append(line)
                if "</tu>" in line:
                    in_tu = False
                    lines_out.extend(tu_buf)
                    count += 1
                    if count >= max_tus:
                        break
    lines_out.append("  </body>\n</tmx>\n")
    dst_tmx.write_text("".join(lines_out), encoding="utf-8")
    return count


def main() -> int:
    parser = make_arg_parser("Bifolio format codec independent judge")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(missing_binary_result("judge_format", "bifolio-format", mode, TARGETS), args.out_json)

    t0 = time.perf_counter()
    details: dict[str, Any] = {}

    xliff2_xsd = SCHEMAS_DIR / "xliff21" / "xliff_core_2.0.xsd"
    xliff12_xsd = SCHEMAS_DIR / "xliff-core-1.2-transitional.xsd"
    tmx_dtd = SCHEMAS_DIR / "tmx14.dtd"

    # ------------------------------------------------------------------
    # 1. OASIS / Okapi XLIFF 2.1/2.0 Conformance Suite
    # ------------------------------------------------------------------
    suite_root = CORPUS_DIR / "xliff2-suite" / "okapi" / "libraries" / "lib-xliff2" / "src" / "test" / "resources"
    valid_xlfs = sorted((suite_root / "valid").rglob("*.xlf"))
    invalid_xlfs = sorted((suite_root / "invalid").rglob("*.xlf"))
    if mode == "fast":
        invalid_xlfs = strided_sample(invalid_xlfs, 60)

    valid_pass = 0
    valid_failures: list[dict[str, str]] = []
    for xlf in valid_xlfs:
        rc, stdout, stderr, _ = run_bifolio(bin_path, ["inspect", str(xlf), "--format", "auto", "--json"], timeout=20)
        ok = False
        if rc == 0:
            try:
                doc = json.loads(stdout)
                ok = isinstance(doc, dict) and bool(doc.get("source_format") or doc.get("format"))
            except Exception:
                ok = False
        if ok:
            valid_pass += 1
        else:
            valid_failures.append({"file": str(xlf.relative_to(suite_root)), "rc": str(rc), "err": stderr[:200]})

    invalid_reject = 0
    invalid_leaks: list[str] = []
    for xlf in invalid_xlfs:
        rc, _, _, _ = run_bifolio(bin_path, ["inspect", str(xlf), "--format", "auto", "--json"], timeout=20)
        if rc != 0:
            invalid_reject += 1
        else:
            invalid_leaks.append(str(xlf.relative_to(suite_root)))

    xliff2_valid_pct = (100.0 * valid_pass / len(valid_xlfs)) if valid_xlfs else 0.0
    xliff2_invalid_reject_pct = (100.0 * invalid_reject / len(invalid_xlfs)) if invalid_xlfs else 0.0
    details["xliff2_suite"] = {
        "valid_passed": valid_pass,
        "valid_total": len(valid_xlfs),
        "invalid_rejected": invalid_reject,
        "invalid_total": len(invalid_xlfs),
        "sample_valid_failures": valid_failures[:10],
        "sample_invalid_leaks": invalid_leaks[:10],
    }

    with tempfile.TemporaryDirectory(prefix="bifolio_fmt_") as tmp_str:
        tmp = Path(tmp_str)

        # ------------------------------------------------------------------
        # 2. XLIFF 2.1 & 1.2 XSD Validation
        # ------------------------------------------------------------------
        xsd_total = 0
        xsd_pass = 0
        xsd_failures: list[str] = []

        # XLIFF 1.2 round-trip -> validate against XLIFF 1.2 transitional XSD
        xlf12_in = tmp / "sample12.xlf"
        xlf12_out = tmp / "sample12_rt.xlf"
        xlf12_in.write_text(SAMPLE_XLIFF12, encoding="utf-8")
        xsd_total += 1
        rc, _, stderr, _ = run_bifolio(bin_path, ["roundtrip", str(xlf12_in), "-o", str(xlf12_out), "--format", "xliff12", "--json"])
        if rc == 0 and xlf12_out.is_file():
            ok, msg = run_xmllint(["--schema", str(xliff12_xsd), str(xlf12_out)])
            if ok:
                xsd_pass += 1
            else:
                xsd_failures.append(f"xliff12: {msg[:200]}")
        else:
            xsd_failures.append(f"xliff12 roundtrip failed rc={rc}: {stderr[:160]}")

        # ------------------------------------------------------------------
        # 3. GNU Gettext .po corpus (msgfmt --check --strict + msgcmp)
        # ------------------------------------------------------------------
        all_pos = sorted((CORPUS_DIR / "gettext-po").rglob("*.po"))
        candidate_pos = strided_sample(all_pos, 35 if mode == "fast" else len(all_pos))
        clean_input_pos: list[Path] = []
        for po in candidate_pos:
            ok, _ = check_msgfmt(po)
            if ok:
                clean_input_pos.append(po)
                if mode == "fast" and len(clean_input_pos) >= 20:
                    break

        po_pass = 0
        po_failures: list[dict[str, str]] = []
        po_extract_tested = 0
        for idx, po in enumerate(clean_input_pos):
            out_po = tmp / f"rt_{idx}_{po.name}"
            rc, _, stderr, _ = run_bifolio(bin_path, ["roundtrip", str(po), "-o", str(out_po), "--format", "po", "--json"], timeout=30)
            if rc != 0 or not out_po.is_file():
                po_failures.append({"file": po.name, "stage": "roundtrip", "err": stderr[:200]})
                continue
            ok_fmt, msg_fmt = check_msgfmt(out_po)
            if not ok_fmt:
                po_failures.append({"file": po.name, "stage": "msgfmt", "err": msg_fmt[:200]})
                continue
            ok_cmp, msg_cmp = check_msgcmp(out_po, po)
            if not ok_cmp:
                po_failures.append({"file": po.name, "stage": "msgcmp", "err": msg_cmp[:200]})
                continue
            po_pass += 1

            # Also test extract -> XLIFF 2.1 XSD -> reconstruct on first 5 POs
            if po_extract_tested < 5:
                po_extract_tested += 1
                xlf_out = tmp / f"ext_{idx}.xlf"
                rec_po = tmp / f"rec_{idx}_{po.name}"
                xsd_total += 1
                rc_e, _, err_e, _ = run_bifolio(
                    bin_path,
                    ["extract", str(po), "-o", str(xlf_out), "--format", "po", "--source-locale", "en", "--target-locale", po.stem, "--json"],
                    timeout=30,
                )
                if rc_e == 0 and xlf_out.is_file():
                    ok_xsd, msg_xsd = run_xmllint(["--schema", str(xliff2_xsd), str(xlf_out)])
                    if ok_xsd:
                        xsd_pass += 1
                    else:
                        xsd_failures.append(f"extract({po.name}): {msg_xsd[:200]}")
                    rc_r, _, err_r, _ = run_bifolio(
                        bin_path,
                        ["reconstruct", str(xlf_out), "-o", str(rec_po), "--format", "po", "--json"],
                        timeout=30,
                    )
                    if rc_r == 0 and rec_po.is_file():
                        ok_rf, msg_rf = check_msgfmt(rec_po)
                        if not ok_rf:
                            po_failures.append({"file": po.name, "stage": "reconstruct_msgfmt", "err": msg_rf[:200]})
                            po_pass -= 1
                    else:
                        po_failures.append({"file": po.name, "stage": "reconstruct", "err": err_r[:200]})
                        po_pass -= 1
                else:
                    xsd_failures.append(f"extract({po.name}) failed rc={rc_e}: {err_e[:160]}")

        po_msgfmt_clean_pct = (100.0 * max(0, po_pass) / len(clean_input_pos)) if clean_input_pos else 0.0
        details["gettext_po"] = {
            "passed": max(0, po_pass),
            "total": len(clean_input_pos),
            "extract_reconstruct_tested": po_extract_tested,
            "sample_failures": po_failures[:10],
        }

        # ------------------------------------------------------------------
        # 4. Mozilla Firefox .ftl corpus (@fluent/syntax oracle)
        # ------------------------------------------------------------------
        all_ftls = sorted((CORPUS_DIR / "mozilla-ftl").rglob("*.ftl"))
        sampled_ftls = strided_sample(all_ftls, 80 if mode == "fast" else 400)
        orig_batch = "\n".join(json.dumps({"id": str(i), "path": str(p)}) for i, p in enumerate(sampled_ftls))
        orig_oracle = run_node_oracle("fluent-parse-batch", payload=orig_batch)["results"]
        orig_by_id = {r["id"]: r for r in orig_oracle}

        clean_ftls: list[tuple[str, Path]] = []
        for i, p in enumerate(sampled_ftls):
            r = orig_by_id.get(str(i))
            if r and r.get("ok"):
                clean_ftls.append((str(i), p))

        rt_ftl_items: list[tuple[str, Path, Path]] = []
        ftl_failures: list[dict[str, str]] = []
        for fid, p in clean_ftls:
            out_ftl = tmp / f"rt_{fid}.ftl"
            rc, _, stderr, _ = run_bifolio(bin_path, ["roundtrip", str(p), "-o", str(out_ftl), "--format", "ftl", "--json"], timeout=20)
            if rc == 0 and out_ftl.is_file():
                rt_ftl_items.append((fid, p, out_ftl))
            else:
                ftl_failures.append({"file": p.name, "stage": "roundtrip", "err": stderr[:200]})

        ftl_pass = 0
        if rt_ftl_items:
            rt_batch = "\n".join(json.dumps({"id": fid, "path": str(out_p)}) for fid, _, out_p in rt_ftl_items)
            rt_oracle = run_node_oracle("fluent-parse-batch", payload=rt_batch)["results"]
            rt_by_id = {r["id"]: r for r in rt_oracle}
            for fid, orig_p, _ in rt_ftl_items:
                o_res = orig_by_id[fid]
                r_res = rt_by_id.get(fid)
                if not r_res or not r_res.get("ok"):
                    ftl_failures.append({"file": orig_p.name, "stage": "fluent_syntax", "err": f"junk_count={r_res.get('junk_count') if r_res else 'missing'}"})
                    continue
                o_msgs = sorted((m["id"], tuple(m["attributes"])) for m in o_res["messages"])
                r_msgs = sorted((m["id"], tuple(m["attributes"])) for m in r_res["messages"])
                o_terms = sorted((t["id"], tuple(t["attributes"])) for t in o_res["terms"])
                r_terms = sorted((t["id"], tuple(t["attributes"])) for t in r_res["terms"])
                if o_msgs == r_msgs and o_terms == r_terms:
                    ftl_pass += 1
                else:
                    ftl_failures.append({"file": orig_p.name, "stage": "ast_diff", "err": f"orig_msgs={len(o_msgs)} rt_msgs={len(r_msgs)}"})

        # Also validate XLIFF 2.1 extraction from 2 FTL files
        for fid, orig_p in clean_ftls[:2]:
            xlf_out = tmp / f"ftl_ext_{fid}.xlf"
            xsd_total += 1
            rc_e, _, err_e, _ = run_bifolio(
                bin_path,
                ["extract", str(orig_p), "-o", str(xlf_out), "--format", "ftl", "--source-locale", "en", "--target-locale", "de", "--json"],
                timeout=20,
            )
            if rc_e == 0 and xlf_out.is_file():
                ok_xsd, msg_xsd = run_xmllint(["--schema", str(xliff2_xsd), str(xlf_out)])
                if ok_xsd:
                    xsd_pass += 1
                else:
                    xsd_failures.append(f"extract({orig_p.name}): {msg_xsd[:200]}")
            else:
                xsd_failures.append(f"extract({orig_p.name}) failed rc={rc_e}: {err_e[:160]}")

        ftl_roundtrip_pct = (100.0 * ftl_pass / len(clean_ftls)) if clean_ftls else 0.0
        details["mozilla_ftl"] = {
            "passed": ftl_pass,
            "total": len(clean_ftls),
            "sample_failures": ftl_failures[:10],
        }

        # ------------------------------------------------------------------
        # 5. Android strings.xml corpus (xmllint + key/value equivalence)
        # ------------------------------------------------------------------
        all_android = sorted((CORPUS_DIR / "android-xml").rglob("strings.xml"))
        sampled_android = strided_sample(all_android, 30 if mode == "fast" else len(all_android))
        clean_android: list[tuple[Path, dict[str, Any]]] = []
        for ax in sampled_android:
            ok_xml, _ = run_xmllint([str(ax)])
            if ok_xml:
                try:
                    clean_android.append((ax, parse_android_xml_map(ax)))
                except Exception:
                    pass

        android_pass = 0
        android_failures: list[dict[str, str]] = []
        for idx, (ax, expected_map) in enumerate(clean_android):
            out_xml = tmp / f"android_{idx}.xml"
            rc, _, stderr, _ = run_bifolio(bin_path, ["roundtrip", str(ax), "-o", str(out_xml), "--format", "android", "--json"], timeout=20)
            if rc != 0 or not out_xml.is_file():
                android_failures.append({"file": str(ax.parent.name), "stage": "roundtrip", "err": stderr[:200]})
                continue
            ok_xml, msg_xml = run_xmllint([str(out_xml)])
            if not ok_xml:
                android_failures.append({"file": str(ax.parent.name), "stage": "xmllint", "err": msg_xml[:200]})
                continue
            try:
                actual_map = parse_android_xml_map(out_xml)
            except Exception as exc:
                android_failures.append({"file": str(ax.parent.name), "stage": "parse", "err": str(exc)[:200]})
                continue
            if actual_map == expected_map:
                android_pass += 1
            else:
                missing_k = len(set(expected_map) - set(actual_map))
                diff_v = sum(1 for k in set(expected_map) & set(actual_map) if expected_map[k] != actual_map[k])
                android_failures.append({"file": str(ax.parent.name), "stage": "equiv", "err": f"missing_keys={missing_k}, diff_values={diff_v}"})

        android_roundtrip_pct = (100.0 * android_pass / len(clean_android)) if clean_android else 0.0
        details["android_xml"] = {
            "passed": android_pass,
            "total": len(clean_android),
            "sample_failures": android_failures[:10],
        }

        # ------------------------------------------------------------------
        # 6. TMX 1.4b round-trip (xmllint --dtdvalid tmx14.dtd)
        # ------------------------------------------------------------------
        tmx_src = CORPUS_DIR / "opus-tmx" / "ubuntu-en-fr.tmx"
        tmx_slice = tmp / "slice.tmx"
        tmx_out = tmp / "slice_rt.tmx"
        tu_count = make_tmx_slice(tmx_src, tmx_slice, 400 if mode == "fast" else 1500)
        tmx_valid = False
        tmx_err = ""
        rc, _, stderr, _ = run_bifolio(bin_path, ["roundtrip", str(tmx_slice), "-o", str(tmx_out), "--format", "tmx", "--json"], timeout=30)
        if rc == 0 and tmx_out.is_file():
            tmx_valid, tmx_err = run_xmllint(["--dtdvalid", str(tmx_dtd), str(tmx_out)])
        else:
            tmx_err = f"roundtrip failed rc={rc}: {stderr[:200]}"
        tmx_dtd_valid_pct = 100.0 if tmx_valid else 0.0
        details["tmx_14b"] = {"tus_tested": tu_count, "dtd_valid": tmx_valid, "error": tmx_err[:200]}

        xliff_xsd_valid_pct = (100.0 * xsd_pass / xsd_total) if xsd_total else 0.0
        details["xliff_xsd"] = {"passed": xsd_pass, "total": xsd_total, "failures": xsd_failures[:10]}

    metrics = {
        "xliff2_valid_pct": round(xliff2_valid_pct, 2),
        "xliff2_invalid_reject_pct": round(xliff2_invalid_reject_pct, 2),
        "xliff_xsd_valid_pct": round(xliff_xsd_valid_pct, 2),
        "po_msgfmt_clean_pct": round(po_msgfmt_clean_pct, 2),
        "ftl_roundtrip_pct": round(ftl_roundtrip_pct, 2),
        "android_roundtrip_pct": round(android_roundtrip_pct, 2),
        "tmx_dtd_valid_pct": round(tmx_dtd_valid_pct, 2),
    }

    passed = all(metrics[k] >= v for k, v in TARGETS.items())
    result = {
        "judge": "judge_format",
        "component": "bifolio-format",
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
