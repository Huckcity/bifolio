#!/usr/bin/env python3
"""Independent headless judge for bifolio-lqa (Component 5).

Validates:
  1. 1,260+ labeled clean & defect-injected cases across all 7 LQA categories & 35+ rule classes
     - Precision >= 98.0%
     - Recall >= 98.0%
     - Critical Recall (broken ICU / tags / placeholders) == 100.0%
  2. Cross-checked labels against FormatJS, GNU msgfmt, and xmllint (including TBX v3 RelaxNG)
  3. Emitted SARIF 2.1.0 structural validity
"""

from __future__ import annotations

import json
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from common import (
    emit_result,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    validate_sarif_210,
)
from gen_lqa_corpus import write_corpus

TARGETS = {
    "precision_pct": 98.0,
    "recall_pct": 98.0,
    "critical_recall_pct": 100.0,
    "sarif_valid": True,
}


def main() -> int:
    parser = make_arg_parser("Bifolio automated LQA independent judge")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(missing_binary_result("judge_lqa", "bifolio-lqa", mode, TARGETS), args.out_json)

    t0 = time.perf_counter()

    with tempfile.TemporaryDirectory(prefix="bifolio_lqa_") as tmp_str:
        tmp = Path(tmp_str)
        _, glossary_path, all_cases, xcheck = write_corpus(tmp / "corpus")

        if mode == "fast":
            # Keep ALL critical cases + 40% of clean & non-critical cases deterministically
            cases = [
                c for idx, c in enumerate(all_cases)
                if c["critical"] or (idx % 2 == 0)
            ]
        else:
            cases = all_cases

        # Write clean CLI-contract input JSONL (strip ground-truth labels before sending to bifolio!)
        batch_jsonl = tmp / "lqa_batch.jsonl"
        sarif_path = tmp / "lqa_report.sarif"
        input_lines = []
        for c in cases:
            input_lines.append(
                json.dumps(
                    {
                        "id": c["id"],
                        "source_locale": c["source_locale"],
                        "target_locale": c["target_locale"],
                        "source": c["source"],
                        "target": c["target"],
                        "format": c["format"],
                        "max_length": c["max_length"],
                        "key": c["key"],
                    },
                    ensure_ascii=False,
                )
            )
        batch_jsonl.write_text("\n".join(input_lines) + "\n", encoding="utf-8")

        rc, stdout, stderr, wall_ms = run_bifolio(
            bin_path,
            [
                "lqa",
                "--batch",
                str(batch_jsonl),
                "--glossary",
                str(glossary_path),
                "--sarif",
                str(sarif_path),
                "--json",
            ],
            timeout=120,
        )
        if rc != 0:
            result = {
                "judge": "judge_lqa",
                "component": "bifolio-lqa",
                "mode": mode,
                "passed": False,
                "metrics": {
                    "precision_pct": 0.0,
                    "recall_pct": 0.0,
                    "f1_pct": 0.0,
                    "critical_recall_pct": 0.0,
                    "sarif_valid": False,
                },
                "targets": TARGETS,
                "elapsed_sec": round(time.perf_counter() - t0, 2),
                "details": {"cross_check": xcheck},
                "error": f"bifolio lqa failed rc={rc}: {stderr[:300]}",
            }
            return emit_result(result, args.out_json)

        out_json = json.loads(stdout)
        reports_by_id = {r["id"]: r.get("report", {}) for r in out_json.get("results", [])}

        tp = fp = fn = tn = 0
        crit_total = crit_hit = 0
        per_cat: dict[str, dict[str, int]] = {}
        false_positives: list[dict[str, Any]] = []
        false_negatives: list[dict[str, Any]] = []
        critical_misses: list[dict[str, Any]] = []

        for c in cases:
            cid = c["id"]
            rep = reports_by_id.get(cid)
            issues = rep.get("issues", []) if isinstance(rep, dict) else []
            # A case is flagged as defective if LQA emitted at least one warning/error/critical issue
            flagged = any(
                str(iss.get("severity", "warning")).lower() in ("warning", "error", "critical")
                for iss in issues
            )
            exp = bool(c["expected_defect"])
            cat = c["category"]
            st = per_cat.setdefault(cat, {"total": 0, "hit": 0})
            st["total"] += 1

            if exp:
                if c["critical"]:
                    crit_total += 1
                if flagged:
                    tp += 1
                    st["hit"] += 1
                    if c["critical"]:
                        crit_hit += 1
                else:
                    fn += 1
                    if c["critical"] and len(critical_misses) < 20:
                        critical_misses.append({
                            "id": cid,
                            "subtype": c["subtype"],
                            "source": c["source"][:100],
                            "target": c["target"][:100],
                        })
                    elif len(false_negatives) < 20:
                        false_negatives.append({
                            "id": cid,
                            "subtype": c["subtype"],
                            "source": c["source"][:100],
                            "target": c["target"][:100],
                        })
            else:
                if flagged:
                    fp += 1
                    if len(false_positives) < 20:
                        false_positives.append({
                            "id": cid,
                            "subtype": c["subtype"],
                            "source": c["source"][:100],
                            "target": c["target"][:100],
                            "rules": [str(iss.get("rule_id")) for iss in issues[:5]],
                        })
                else:
                    tn += 1
                    st["hit"] += 1

        prec = (100.0 * tp / (tp + fp)) if (tp + fp) else 0.0
        rec = (100.0 * tp / (tp + fn)) if (tp + fn) else 0.0
        f1 = (2.0 * prec * rec / (prec + rec)) if (prec + rec) else 0.0
        crit_rec = (100.0 * crit_hit / crit_total) if crit_total else 0.0

        sarif_valid, sarif_errors = validate_sarif_210(sarif_path)

        per_cat_pct = {
            k: {"hit": v["hit"], "total": v["total"], "accuracy_pct": round(100.0 * v["hit"] / v["total"], 2)}
            for k, v in sorted(per_cat.items())
        }

        details = {
            "total_cases": len(cases),
            "confusion": {"tp": tp, "fp": fp, "fn": fn, "tn": tn},
            "critical_hits": crit_hit,
            "critical_total": crit_total,
            "per_category": per_cat_pct,
            "sarif_errors": sarif_errors[:10],
            "cross_check": xcheck,
            "elapsed_ms": out_json.get("elapsed_ms", round(wall_ms, 2)),
            "sample_critical_misses": critical_misses,
            "sample_false_negatives": false_negatives,
            "sample_false_positives": false_positives,
        }

    metrics = {
        "precision_pct": round(prec, 2),
        "recall_pct": round(rec, 2),
        "f1_pct": round(f1, 2),
        "critical_recall_pct": round(crit_rec, 2),
        "sarif_valid": sarif_valid,
    }
    passed = (
        metrics["precision_pct"] >= TARGETS["precision_pct"]
        and metrics["recall_pct"] >= TARGETS["recall_pct"]
        and metrics["critical_recall_pct"] >= TARGETS["critical_recall_pct"]
        and sarif_valid is True
    )
    result = {
        "judge": "judge_lqa",
        "component": "bifolio-lqa",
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
