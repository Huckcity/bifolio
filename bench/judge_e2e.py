#!/usr/bin/env python3
"""Independent end-to-end headless judge for Bifolio (Component 7).

Validates:
  1. Full multi-format `bifolio pipeline` run on a real project directory containing:
       - Mozilla Firefox .ftl files
       - GNOME / Git .po files (pre-verified clean by msgfmt --check --strict)
       - Android strings.xml files (Thunderbird + AntennaPod)
       - OASIS valid XLIFF 2.1 .xlf files
       - OPUS TMX 1.4b translation memory + TBX v3 glossary
  2. External validation of EVERY reconstructed output file:
       - .po  -> /usr/bin/msgfmt --check --strict -o /dev/null
       - .ftl -> @fluent/syntax (zero Junk)
       - .xml -> xmllint --noout
       - .xlf -> xmllint --nonet --noout --schema xliff_core_2.0.xsd
       - .sarif -> OASIS SARIF 2.1.0 structural validator
  3. Throughput comparison against Okapi Framework 1.48.0 `tikal.sh -x` on the exact same
     real GNU Gettext .po extraction workload (target >= 5.0x speedup).
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from common import (
    CORPUS_DIR,
    OKAPI_DIR,
    SCHEMAS_DIR,
    emit_result,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    run_node_oracle,
    run_xmllint,
    validate_sarif_210,
)
from gen_lqa_corpus import TBX_GLOSSARY_XML

TARGETS = {
    "external_validation_pct": 100.0,
    "sarif_valid": True,
    "speedup_vs_okapi_tikal": 5.0,
}


def check_msgfmt(po_path: Path) -> tuple[bool, str]:
    with tempfile.NamedTemporaryFile(suffix=".mo", delete=True) as tmp_mo:
        res = subprocess.run(
            ["msgfmt", "--check", "--strict", "-o", tmp_mo.name, str(po_path)],
            capture_output=True,
            text=True,
            timeout=30,
        )
        return res.returncode == 0, (res.stderr or res.stdout).strip()


def pick_clean_pos(limit: int, *, max_size: int = 120_000) -> list[Path]:
    # Prefer git/po and medium-sized UTF-8 PO files that pass both msgfmt --strict and Okapi okf_po cleanly
    all_pos = sorted((CORPUS_DIR / "gettext-po").rglob("*.po"))
    sized = [p for p in all_pos if 10_000 <= p.stat().st_size <= max_size]
    if len(sized) < limit:
        sized = [p for p in all_pos if p.stat().st_size >= 5_000]
    chosen: list[Path] = []
    for p in sized:
        ok, _ = check_msgfmt(p)
        if ok:
            chosen.append(p)
            if len(chosen) >= limit:
                break
    return chosen


def pick_tikal_bench_pos(limit: int) -> list[Path]:
    # git/po/*.po are large, clean, UTF-8 GNU gettext files that Okapi tikal extracts with 0 errors
    git_pos = sorted((CORPUS_DIR / "gettext-po" / "git" / "po").glob("*.po"))
    chosen: list[Path] = []
    for p in git_pos:
        ok, _ = check_msgfmt(p)
        if ok:
            chosen.append(p)
            if len(chosen) >= limit:
                break
    if len(chosen) < limit:
        for p in pick_clean_pos(limit, max_size=500_000):
            if p not in chosen:
                chosen.append(p)
            if len(chosen) >= limit:
                break
    return chosen


def pick_clean_ftls(limit: int) -> list[Path]:
    candidates = sorted((CORPUS_DIR / "mozilla-ftl" / "fr").rglob("*.ftl"))[: limit * 3]
    if not candidates:
        candidates = sorted((CORPUS_DIR / "mozilla-ftl").rglob("*.ftl"))[: limit * 3]
    batch = "\n".join(json.dumps({"id": str(i), "path": str(p)}) for i, p in enumerate(candidates))
    oracle = run_node_oracle("fluent-parse-batch", payload=batch)["results"]
    chosen: list[Path] = []
    for r in oracle:
        if r.get("ok") and len(r.get("messages", [])) >= 3:
            chosen.append(candidates[int(r["id"])])
            if len(chosen) >= limit:
                break
    return chosen


def pick_clean_android(limit: int) -> list[Path]:
    candidates = sorted((CORPUS_DIR / "android-xml").rglob("strings.xml"))
    chosen: list[Path] = []
    for p in candidates:
        ok, _ = run_xmllint([str(p)])
        if ok and p.stat().st_size >= 1000:
            chosen.append(p)
            if len(chosen) >= limit:
                break
    return chosen


def pick_valid_xliffs(limit: int) -> list[Path]:
    xliff2_xsd = SCHEMAS_DIR / "xliff21" / "xliff_core_2.0.xsd"
    suite_valid = CORPUS_DIR / "xliff2-suite" / "okapi" / "libraries" / "lib-xliff2" / "src" / "test" / "resources" / "valid"
    chosen: list[Path] = []
    for p in sorted(suite_valid.glob("*.xlf")):
        ok, _ = run_xmllint(["--schema", str(xliff2_xsd), str(p)])
        if ok:
            chosen.append(p)
            if len(chosen) >= limit:
                break
    return chosen


def main() -> int:
    parser = make_arg_parser("Bifolio end-to-end platform independent judge")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(missing_binary_result("judge_e2e", "bifolio-e2e", mode, TARGETS), args.out_json)

    t0 = time.perf_counter()
    details: dict[str, Any] = {}
    xliff2_xsd = SCHEMAS_DIR / "xliff21" / "xliff_core_2.0.xsd"

    n_each = 3 if mode == "fast" else 8
    bench_po_count = 6 if mode == "fast" else 16

    po_files = pick_clean_pos(n_each, max_size=60_000 if mode == "fast" else 200_000)
    bench_po_files = pick_tikal_bench_pos(bench_po_count)
    ftl_files = pick_clean_ftls(n_each)
    android_files = pick_clean_android(n_each)
    xliff_files = pick_valid_xliffs(min(2, n_each))
    tmx_src = CORPUS_DIR / "opus-tmx" / "ubuntu-en-fr.tmx"

    with tempfile.TemporaryDirectory(prefix="bifolio_e2e_") as tmp_str:
        tmp = Path(tmp_str)
        proj_dir = tmp / "project"
        out_dir = tmp / "out"
        sarif_path = tmp / "e2e.sarif"
        glossary_path = tmp / "glossary.tbx"
        glossary_path.write_text(TBX_GLOSSARY_XML, encoding="utf-8")

        # Populate realistic multi-format project directory
        expected_rel_paths: list[tuple[Path, str]] = []
        for idx, p in enumerate(ftl_files):
            rel = Path("fluent") / f"{idx}_{p.name}"
            dst = proj_dir / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
            expected_rel_paths.append((rel, "ftl"))

        for idx, p in enumerate(po_files[:n_each]):
            rel = Path("gettext") / f"{idx}_{p.name}"
            dst = proj_dir / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
            expected_rel_paths.append((rel, "po"))

        for idx, p in enumerate(android_files):
            rel = Path("android") / f"values-{idx}" / "strings.xml"
            dst = proj_dir / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
            expected_rel_paths.append((rel, "xml"))

        for idx, p in enumerate(xliff_files):
            rel = Path("xliff") / f"{idx}_{p.name}"
            dst = proj_dir / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
            expected_rel_paths.append((rel, "xlf"))

        # Build a smaller TMX slice in fast mode so pipeline runs swiftly
        tmx_for_pipe = tmx_src
        if mode == "fast":
            tmx_slice = tmp / "tm_fast.tmx"
            tus = 0
            lines_out: list[str] = []
            in_body = False
            with tmx_src.open("r", encoding="utf-8", errors="replace") as fh:
                for line in fh:
                    if not in_body:
                        lines_out.append(line)
                        if "<body>" in line:
                            in_body = True
                        continue
                    lines_out.append(line)
                    if "</tu>" in line:
                        tus += 1
                        if tus >= 800:
                            break
            lines_out.append("  </body>\n</tmx>\n")
            tmx_slice.write_text("".join(lines_out), encoding="utf-8")
            tmx_for_pipe = tmx_slice

        # ------------------------------------------------------------------
        # 1. Run `bifolio pipeline` end-to-end
        # ------------------------------------------------------------------
        rc_pipe, stdout_pipe, stderr_pipe, pipe_wall_ms = run_bifolio(
            bin_path,
            [
                "pipeline",
                str(proj_dir),
                "--tm",
                str(tmx_for_pipe),
                "--out",
                str(out_dir),
                "--glossary",
                str(glossary_path),
                "--locale",
                "fr",
                "--sarif",
                str(sarif_path),
                "--json",
            ],
            timeout=180,
        )
        if rc_pipe != 0:
            result = {
                "judge": "judge_e2e",
                "component": "bifolio-e2e",
                "mode": mode,
                "passed": False,
                "metrics": {
                    "external_validation_pct": 0.0,
                    "sarif_valid": False,
                    "speedup_vs_okapi_tikal": 0.0,
                },
                "targets": TARGETS,
                "elapsed_sec": round(time.perf_counter() - t0, 2),
                "details": details,
                "error": f"bifolio pipeline failed rc={rc_pipe}: {stderr_pipe[:300]}",
            }
            return emit_result(result, args.out_json)

        pipe_json = json.loads(stdout_pipe)
        details["pipeline_summary"] = {
            "files_processed": pipe_json.get("files_processed"),
            "total_segments": pipe_json.get("total_segments"),
            "tm_units": pipe_json.get("tm_units"),
            "pretranslated_segments": pipe_json.get("pretranslated_segments"),
            "lqa_issues": pipe_json.get("lqa_issues"),
            "elapsed_ms": pipe_json.get("elapsed_ms", round(pipe_wall_ms, 2)),
        }

        # ------------------------------------------------------------------
        # 2. Externally validate EVERY reconstructed output file
        # ------------------------------------------------------------------
        ext_total = len(expected_rel_paths)
        ext_pass = 0
        ext_failures: list[dict[str, str]] = []
        ftl_outputs: list[tuple[Path, Path]] = []

        for rel, kind in expected_rel_paths:
            out_file = out_dir / rel
            if not out_file.is_file():
                ext_failures.append({"file": str(rel), "kind": kind, "err": "missing output file"})
                continue
            if kind == "po":
                ok, msg = check_msgfmt(out_file)
                if ok:
                    ext_pass += 1
                else:
                    ext_failures.append({"file": str(rel), "kind": "po", "err": msg[:200]})
            elif kind == "xml":
                ok, msg = run_xmllint([str(out_file)])
                if ok:
                    ext_pass += 1
                else:
                    ext_failures.append({"file": str(rel), "kind": "xml", "err": msg[:200]})
            elif kind == "xlf":
                ok, msg = run_xmllint(["--schema", str(xliff2_xsd), str(out_file)])
                if ok:
                    ext_pass += 1
                else:
                    ext_failures.append({"file": str(rel), "kind": "xlf", "err": msg[:200]})
            elif kind == "ftl":
                ftl_outputs.append((rel, out_file))

        if ftl_outputs:
            batch = "\n".join(
                json.dumps({"id": str(i), "path": str(out_f)})
                for i, (_, out_f) in enumerate(ftl_outputs)
            )
            ftl_res = run_node_oracle("fluent-parse-batch", payload=batch)["results"]
            by_id = {int(r["id"]): r for r in ftl_res}
            for i, (rel, _) in enumerate(ftl_outputs):
                r = by_id.get(i)
                if r and r.get("ok"):
                    ext_pass += 1
                else:
                    ext_failures.append({
                        "file": str(rel),
                        "kind": "ftl",
                        "err": f"junk_count={r.get('junk_count') if r else 'missing'}",
                    })

        external_validation_pct = (100.0 * ext_pass / ext_total) if ext_total else 0.0
        sarif_valid, sarif_errors = validate_sarif_210(sarif_path)
        details["external_validation"] = {
            "passed": ext_pass,
            "total": ext_total,
            "failures": ext_failures[:10],
            "sarif_valid": sarif_valid,
            "sarif_errors": sarif_errors[:10],
        }

        # ------------------------------------------------------------------
        # 3. Throughput benchmark: Bifolio vs Okapi tikal.sh -x on real .po workload
        # ------------------------------------------------------------------
        bench_dir = tmp / "bench_po"
        bench_dir.mkdir(parents=True, exist_ok=True)
        bench_inputs: list[Path] = []
        total_po_bytes = 0
        for idx, p in enumerate(bench_po_files):
            dst = bench_dir / f"po_{idx:02d}_{p.name}"
            shutil.copy2(p, dst)
            bench_inputs.append(dst)
            total_po_bytes += dst.stat().st_size

        # Okapi tikal.sh single-JVM batch extraction of all PO files -> XLIFF
        okapi_out = tmp / "okapi_out"
        okapi_out.mkdir(parents=True, exist_ok=True)
        t_okapi = time.perf_counter()
        okapi_cmd = [
            str(OKAPI_DIR / "tikal.sh"),
            "-x",
            *[str(p) for p in bench_inputs],
            "-sl",
            "en",
            "-tl",
            "fr",
            "-od",
            str(okapi_out),
        ]
        res_okapi = subprocess.run(okapi_cmd, capture_output=True, text=True, timeout=180)
        okapi_ms = (time.perf_counter() - t_okapi) * 1000.0

        # Bifolio extraction of the exact same PO files -> XLIFF 2.1
        bif_xlf_out = tmp / "bif_xlf_out"
        bif_xlf_out.mkdir(parents=True, exist_ok=True)
        t_bif = time.perf_counter()
        bif_extract_ok = 0
        for p in bench_inputs:
            xlf_dst = bif_xlf_out / (p.name + ".xlf")
            rc_e, _, _, _ = run_bifolio(
                bin_path,
                ["extract", str(p), "-o", str(xlf_dst), "--format", "po", "--source-locale", "en", "--target-locale", "fr", "--json"],
                timeout=60,
            )
            if rc_e == 0 and xlf_dst.is_file():
                bif_extract_ok += 1
        bif_ms = (time.perf_counter() - t_bif) * 1000.0

        speedup = (okapi_ms / bif_ms) if (bif_ms > 0 and res_okapi.returncode == 0 and bif_extract_ok == len(bench_inputs)) else 0.0
        details["tikal_benchmark"] = {
            "po_files": len(bench_inputs),
            "total_kb": round(total_po_bytes / 1024.0, 1),
            "okapi_rc": res_okapi.returncode,
            "okapi_ms": round(okapi_ms, 1),
            "bifolio_extracted": bif_extract_ok,
            "bifolio_ms": round(bif_ms, 1),
            "speedup": round(speedup, 2),
        }

    metrics = {
        "external_validation_pct": round(external_validation_pct, 2),
        "sarif_valid": sarif_valid,
        "speedup_vs_okapi_tikal": round(speedup, 2),
    }
    passed = (
        metrics["external_validation_pct"] >= TARGETS["external_validation_pct"]
        and sarif_valid is True
        and metrics["speedup_vs_okapi_tikal"] >= TARGETS["speedup_vs_okapi_tikal"]
    )
    result = {
        "judge": "judge_e2e",
        "component": "bifolio-e2e",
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
