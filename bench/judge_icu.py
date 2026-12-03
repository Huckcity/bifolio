#!/usr/bin/env python3
"""Independent headless judge for bifolio-icu (Component 3).

Validates:
  1. CLDR 49 official cardinal (225 locales) & ordinal (109 locales) plural rules (100% pass)
  2. ICU MessageFormat parser accept/reject & placeholder extraction vs @formatjs/icu-messageformat-parser (>= 99.5%)
  3. Official Mozilla Fluent syntax fixtures (fluent-js + fluent-rs, 105 .ftl files) vs @fluent/syntax (>= 99%)
"""

from __future__ import annotations

import json
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

from common import (
    CORPUS_DIR,
    emit_result,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    run_node_oracle,
)

TARGETS = {
    "cldr_plural_pass_pct": 100.0,
    "formatjs_agreement_pct": 99.5,
    "fluent_fixture_match_pct": 99.0,
}


def generate_icu_corpus(mode: str) -> list[dict[str, str]]:
    """Generate 560+ (full) / 260+ (fast) diverse valid & invalid ICU MessageFormat cases."""
    cases: list[str] = []

    # --- 1. Plain literals & simple arguments ---
    cases.extend([
        "Hello world",
        "",
        "Simple {name}",
        "Hello {first_name} {last_name}, welcome to {app}!",
        "{a}{b}{c}{d}",
        "Value is {val123} and {_under}",
        "Unicode literal: 日本語とالعربية و Français — {user}",
        "Escaped apostrophe: It''s {count} o''clock",
        "Quoted braces: '{not_a_placeholder}' but {real_var} is",
        "Quoted hash outside plural: '#' and literal {x}",
        "Single apostrophe before normal char: don't touch {item}",
        "Multiple ''quotes'' around ''{escaped}'' and {live}",
    ])

    # --- 2. Number, date, time styles & skeletons ---
    for style in ["integer", "currency", "percent", "::currency/EUR", "::currency/USD .00", "::percent", "::compact-short", "::.00", "::group-off"]:
        cases.append(f"Total: {{amount, number, {style}}}")
    for style in ["short", "medium", "long", "full", "::yMMMd", "::yyyyMMdd", "::EEEEMMMd"]:
        cases.append(f"Date: {{created, date, {style}}}")
    for style in ["short", "medium", "long", "full", "::Hms", "::jmm"]:
        cases.append(f"Time: {{updated, time, {style}}}")
    cases.extend([
        "Default number {n, number}",
        "Default date {d, date}",
        "Default time {t, time}",
        "Combined {price, number, ::currency/GBP} on {when, date, medium} at {when, time, short}",
    ])

    # --- 3. Plurals (cardinal) with exact matches, offsets, hashes, all CLDR keywords ---
    plural_templates = [
        "{count, plural, one {# item} other {# items}}",
        "{count, plural, =0 {No items} one {# item} other {# items}}",
        "{count, plural, =0 {None} =1 {Just one} =2 {A pair} other {# things}}",
        "{count, plural, offset:1 =0 {Nobody liked this} =1 {{who} liked this} one {{who} and # other liked this} other {{who} and # others liked this}}",
        "{count, plural, offset:2 =0 {No guests} =1 {{host} alone} =2 {{host} and {guest}} one {{host}, {guest} and # other} other {{host}, {guest} and # others}}",
        "{n, plural, zero {0 файлов} one {# файл} two {# файла} few {# файла} many {# файлов} other {# файлов}}",
        "{n, plural, one {Literal '#' and real #} other {Literal '#' and # items}}",
        "You have {unread, plural, =0 {no unread messages} one {# unread message} other {# unread messages}} in {folder}.",
    ]
    cases.extend(plural_templates)
    for i in range(40):
        cases.append(f"Box {i}: {{n{i}, plural, =0 {{empty}} one {{# unit in {{loc{i}}}}} other {{# units in {{loc{i}}}}}}}")

    # --- 4. Select & SelectOrdinal ---
    cases.extend([
        "{gender, select, male {He} female {She} other {They}} liked your post.",
        "{role, select, admin {Administrator} mod {Moderator} guest {Guest} other {Member}}",
        "{rank, selectordinal, one {#st} two {#nd} few {#rd} other {#th}} place",
        "{pos, selectordinal, =1 {First} one {#st} two {#nd} few {#rd} other {#th}} in {race}",
        "{status, select, ok {OK ({code})} warn {Warning: {msg}} err {Error {code}: {msg}} other {Unknown}}",
    ])
    for i in range(30):
        cases.append(f"Choice {i}: {{s{i}, select, a {{val{i}}} b {{other{i}}} other {{fallback{i}}}}}")

    # --- 5. Nested plurals & selects (2-level and 3-level) ---
    cases.extend([
        "{gender, select, female {{count, plural, one {She has # cat} other {She has # cats}}} male {{count, plural, one {He has # cat} other {He has # cats}}} other {{count, plural, one {They have # cat} other {They have # cats}}}}",
        "{count, plural, =0 {No files in {dir}} one {{readonly, select, true {1 read-only file in {dir}} other {1 file in {dir}}}} other {{readonly, select, true {# read-only files in {dir}} other {# files in {dir}}}}}",
        "{a, select, x {{b, select, y {{c, plural, one {# match for {k}} other {# matches for {k}}}} other {none}}} other {other}}",
        "{n, plural, offset:1 =0 {No replies} =1 {1 reply from {u1}} one {{u1} and {g, select, f {her} m {his} other {their}} # friend} other {{u1} and # friends}}",
    ])
    for i in range(30):
        cases.append(
            f"{{g{i}, select, f {{{{c{i}, plural, one {{She took # item}} other {{She took # items}}}}}} other {{{{c{i}, plural, one {{They took # item}} other {{They took # items}}}}}}}}"
        )

    # --- 6. Rich HTML/XML tags inside ICU ---
    cases.extend([
        "Click <b>here</b> to continue.",
        "Hello <b>{name}</b>, you have <link>{count, plural, one {# alert} other {# alerts}}</link>.",
        "Read the <a-link>Terms</a-link> and <em>Privacy</em> policy.",
        "Nested <div><span-el>{user}</span-el></div>!",
        "Self closing <br/> line break for {x}",
    ])
    for i in range(25):
        cases.append(f"Tag {i}: <tag{i}>Hello {{u{i}}} with {{c{i}, plural, one {{# hit}} other {{# hits}}}}</tag{i}>")

    # --- 7. Parametric valid variants to reach 380+ valid cases ---
    for i in range(180):
        mod = i % 6
        if mod == 0:
            cases.append(f"Segment {i}: {{user_{i}}} updated {{count_{i}, number}} files on {{day_{i}, date, short}}.")
        elif mod == 1:
            cases.append(f"{{k{i}, plural, =0 {{zero}} one {{# file}} few {{# files}} many {{# files}} other {{# files}}}}")
        elif mod == 2:
            cases.append(f"{{o{i}, selectordinal, one {{#st}} two {{#nd}} few {{#rd}} other {{#th}}}} attempt by {{actor{i}}}")
        elif mod == 3:
            cases.append(f"It''s ''{{literal_{i}}}'' for {{real_{i}}} ({i})")
        elif mod == 4:
            cases.append(f"{{mode_{i}, select, fast {{Fast ({i})}} slow {{Slow ({{eta_{i}}})}} other {{Default}}}}")
        else:
            cases.append(f"<b>{{title_{i}}}</b>: {{pct_{i}, number, percent}} complete")

    # --- 8. Invalid / malformed ICU cases (~180 cases) ---
    invalid_cases = [
        "{",
        "}",
        "{}",
        "{ }",
        "Hello {name",
        "Hello name}",
        "Hello {a} and {b",
        "Hello {a}} extra",
        "{count, }",
        "{count, bogus}",
        "{count, bogus, foo}",
        "{count, plural}",
        "{count, plural, }",
        "{count, plural, one {# item}}",  # missing other
        "{count, plural, =0 {none} one {#}}",  # missing other
        "{count, plural, one {# item} other {# items}",  # unclosed
        "{count, plural, one {# item} other {# items}}}",  # extra brace
        "{count, plural, bogus {#} other {#}}",  # invalid selector keyword
        "{count, plural, =abc {#} other {#}}",  # non-numeric exact selector
        "{count, plural, offset:abc one {#} other {#}}",  # bad offset
        "{count, plural, offset:-1 one {#} other {#}}",  # negative offset
        "{count, plural, offset:1}",  # missing branches
        "{count, plural, one # item other {# items}}",  # missing branch braces
        "{gender, select}",
        "{gender, select, }",
        "{gender, select, male {He} female {She}}",  # missing other
        "{gender, select, male {He} other {They}",  # unclosed
        "{rank, selectordinal, one {#st} two {#nd}}",  # missing other
        "{rank, selectordinal, invalid {#} other {#}}",  # invalid ordinal keyword
        "{n, number, }",  # empty style
        "{n, date, }",
        "{n, time, }",
        "{n, number, ::invalid/skeleton/%%%}",
        "{n,,number}",
        "{, plural, other {#}}",
        "{a b}",  # whitespace in arg name
        "{123, plural, other {unclosed}",
        "<b>unclosed tag",
        "<b>mismatched</i>",
        "</b>stray close tag",
        "<123>bad tag name</123>",
        "Nested broken {g, select, m {{c, plural, one {#}}} other {x}}",
        "Nested unclosed {g, select, m {{c, plural, one {#} other {#}} other {x}}",
        "{a, plural, other {{b, select, x {hi}}}}",  # inner select missing other
    ]
    # Add programmatic malformed variants
    for i in range(136):
        mod = i % 8
        if mod == 0:
            invalid_cases.append(f"Unclosed var {{var_{i}")
        elif mod == 1:
            invalid_cases.append(f"Stray close var_{i}}}")
        elif mod == 2:
            invalid_cases.append(f"{{n{i}, plural, one {{# item}}}}")  # missing other
        elif mod == 3:
            invalid_cases.append(f"{{s{i}, select, a {{alpha}} b {{beta}}}}")  # missing other
        elif mod == 4:
            invalid_cases.append(f"{{x{i}, unknown_type_{i}, foo}}")
        elif mod == 5:
            invalid_cases.append(f"{{p{i}, plural, badkw_{i} {{x}} other {{y}}}}")
        elif mod == 6:
            invalid_cases.append(f"<tag{i}>mismatch</other{i}>")
        else:
            invalid_cases.append(f"{{o{i}, selectordinal, offset:bad other {{#}}}}")

    cases.extend(invalid_cases)

    if mode == "fast":
        # Take balanced deterministic subset (~260 cases: ~170 valid + ~90 invalid)
        valid_part = cases[: len(cases) - len(invalid_cases)]
        step_v = max(1, len(valid_part) // 170)
        step_i = max(1, len(invalid_cases) // 90)
        selected = valid_part[::step_v] + invalid_cases[::step_i]
    else:
        selected = cases

    return [{"id": f"icu_{idx:04d}", "message": msg} for idx, msg in enumerate(selected)]


def normalize_fluent_entry(res: dict[str, Any]) -> dict[str, Any]:
    msgs = sorted(
        (
            m["id"],
            bool(m.get("has_value", True)),
            tuple(sorted(m.get("attributes", []))),
            tuple(sorted(m.get("variables", []))),
        )
        for m in res.get("messages", [])
    )
    terms = sorted(
        (
            t["id"] if str(t["id"]).startswith("-") else "-" + str(t["id"]),
            tuple(sorted(t.get("attributes", []))),
        )
        for t in res.get("terms", [])
    )
    return {
        "ok": bool(res.get("ok")),
        "messages": msgs,
        "terms": terms,
    }


def main() -> int:
    parser = make_arg_parser("Bifolio ICU / CLDR 49 / Fluent independent judge")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(missing_binary_result("judge_icu", "bifolio-icu", mode, TARGETS), args.out_json)

    t0 = time.perf_counter()
    details: dict[str, Any] = {}

    with tempfile.TemporaryDirectory(prefix="bifolio_icu_") as tmp_str:
        tmp = Path(tmp_str)

        # ------------------------------------------------------------------
        # 1. CLDR 49 Official Cardinal & Ordinal Plural Rules (ALL locales)
        # ------------------------------------------------------------------
        cldr_data = run_node_oracle("cldr-plurals")
        cldr_cases = cldr_data["cases"]
        cldr_batch = tmp / "cldr_batch.jsonl"
        cldr_batch.write_text(
            "\n".join(
                json.dumps({"locale": c["locale"], "kind": c["kind"], "values": c["values"]})
                for c in cldr_cases
            )
            + "\n",
            encoding="utf-8",
        )

        rc_cldr, out_cldr, err_cldr, _ = run_bifolio(
            bin_path,
            ["icu-plural", "--locale", "en", "--kind", "cardinal", "--batch", str(cldr_batch), "--json"],
            timeout=120,
        )
        cldr_total = sum(len(c["expected"]) for c in cldr_cases)
        cldr_pass = 0
        cldr_failures: list[dict[str, Any]] = []
        if rc_cldr == 0:
            try:
                bif_cldr = json.loads(out_cldr)["results"]
                bif_map = {(r["locale"], r["kind"]): {str(x["n"]): x["category"] for x in r["cases"]} for r in bif_cldr}
                for c in cldr_cases:
                    got_map = bif_map.get((c["locale"], c["kind"]), {})
                    for n_str, exp_cat in c["expected"].items():
                        got_cat = got_map.get(n_str)
                        if got_cat == exp_cat:
                            cldr_pass += 1
                        elif len(cldr_failures) < 20:
                            cldr_failures.append({
                                "locale": c["locale"],
                                "kind": c["kind"],
                                "n": n_str,
                                "expected": exp_cat,
                                "got": got_cat,
                            })
            except Exception as exc:
                cldr_failures.append({"error": f"parse bifolio icu-plural JSON failed: {exc}"})
        else:
            cldr_failures.append({"error": f"bifolio icu-plural rc={rc_cldr}: {err_cldr[:250]}"})

        cldr_plural_pass_pct = (100.0 * cldr_pass / cldr_total) if cldr_total else 0.0
        details["cldr_49"] = {
            "locale_kind_groups": len(cldr_cases),
            "vectors_passed": cldr_pass,
            "vectors_total": cldr_total,
            "sample_failures": cldr_failures,
        }

        # ------------------------------------------------------------------
        # 2. ICU MessageFormat vs @formatjs/icu-messageformat-parser
        # ------------------------------------------------------------------
        icu_cases = generate_icu_corpus(mode)
        icu_jsonl_text = "\n".join(json.dumps(c, ensure_ascii=False) for c in icu_cases) + "\n"
        icu_batch = tmp / "icu_batch.jsonl"
        icu_batch.write_text(icu_jsonl_text, encoding="utf-8")

        fmtjs_res = run_node_oracle("icu-parse-batch", payload=icu_jsonl_text)["results"]
        fmtjs_by_id = {r["id"]: r for r in fmtjs_res}

        rc_icu, out_icu, err_icu, _ = run_bifolio(
            bin_path,
            ["icu-parse", "--batch", str(icu_batch), "--json"],
            timeout=120,
        )
        icu_agree = 0
        ph_total = 0
        ph_match = 0
        icu_mismatches: list[dict[str, Any]] = []
        if rc_icu == 0:
            try:
                bif_icu = {r["id"]: r for r in json.loads(out_icu)["results"]}
                for c in icu_cases:
                    cid = c["id"]
                    fjs = fmtjs_by_id[cid]
                    bif = bif_icu.get(cid)
                    if bif is None:
                        if len(icu_mismatches) < 20:
                            icu_mismatches.append({"id": cid, "msg": c["message"][:120], "err": "missing from output"})
                        continue
                    if bool(bif.get("ok")) == bool(fjs["ok"]):
                        icu_agree += 1
                        if fjs["ok"]:
                            ph_total += 1
                            bif_vars = sorted({
                                str(p.get("name"))
                                for p in bif.get("placeholders", [])
                                if p.get("name")
                            })
                            if bif_vars == fjs["variables"]:
                                ph_match += 1
                    else:
                        if len(icu_mismatches) < 20:
                            icu_mismatches.append({
                                "id": cid,
                                "message": c["message"][:120],
                                "formatjs_ok": fjs["ok"],
                                "formatjs_err": fjs.get("error"),
                                "bifolio_ok": bif.get("ok"),
                                "bifolio_err": bif.get("error"),
                            })
            except Exception as exc:
                icu_mismatches.append({"error": f"parse bifolio icu-parse JSON failed: {exc}"})
        else:
            icu_mismatches.append({"error": f"bifolio icu-parse rc={rc_icu}: {err_icu[:250]}"})

        formatjs_agreement_pct = (100.0 * icu_agree / len(icu_cases)) if icu_cases else 0.0
        placeholder_exact_pct = (100.0 * ph_match / ph_total) if ph_total else 0.0
        details["formatjs_icu"] = {
            "agreed": icu_agree,
            "total": len(icu_cases),
            "placeholder_exact": ph_match,
            "placeholder_total": ph_total,
            "sample_mismatches": icu_mismatches,
        }

        # ------------------------------------------------------------------
        # 3. Official Mozilla Fluent Fixtures (fluent-js + fluent-rs)
        # ------------------------------------------------------------------
        fjs_dir = CORPUS_DIR / "fluent-fixtures" / "fluent-js" / "fluent-syntax" / "test" / "fixtures_structure"
        frs_dir = CORPUS_DIR / "fluent-fixtures" / "fluent-rs" / "fluent-syntax" / "tests" / "fixtures"
        fixture_files = sorted(fjs_dir.glob("*.ftl")) + sorted(frs_dir.glob("*.ftl"))

        ftl_batch_lines = [
            json.dumps({"id": str(p.relative_to(CORPUS_DIR / "fluent-fixtures")), "path": str(p)})
            for p in fixture_files
        ]
        ftl_jsonl_text = "\n".join(ftl_batch_lines) + "\n"
        ftl_batch = tmp / "ftl_batch.jsonl"
        ftl_batch.write_text(ftl_jsonl_text, encoding="utf-8")

        oracle_ftl = {
            r["id"]: r for r in run_node_oracle("fluent-parse-batch", payload=ftl_jsonl_text)["results"]
        }

        rc_ftl, out_ftl, err_ftl, _ = run_bifolio(
            bin_path,
            ["ftl-parse", "--batch", str(ftl_batch), "--json"],
            timeout=120,
        )
        ftl_match = 0
        ftl_mismatches: list[dict[str, Any]] = []
        if rc_ftl == 0:
            try:
                bif_ftl = {r["id"]: r for r in json.loads(out_ftl)["results"]}
                for fid, o_raw in oracle_ftl.items():
                    b_raw = bif_ftl.get(fid)
                    if b_raw is None:
                        if len(ftl_mismatches) < 20:
                            ftl_mismatches.append({"id": fid, "err": "missing from output"})
                        continue
                    o_norm = normalize_fluent_entry(o_raw)
                    b_norm = normalize_fluent_entry(b_raw)
                    if o_norm == b_norm:
                        ftl_match += 1
                    elif len(ftl_mismatches) < 20:
                        ftl_mismatches.append({
                            "id": fid,
                            "oracle_ok": o_norm["ok"],
                            "bifolio_ok": b_norm["ok"],
                            "oracle_msgs": len(o_norm["messages"]),
                            "bifolio_msgs": len(b_norm["messages"]),
                            "oracle_terms": len(o_norm["terms"]),
                            "bifolio_terms": len(b_norm["terms"]),
                        })
            except Exception as exc:
                ftl_mismatches.append({"error": f"parse bifolio ftl-parse JSON failed: {exc}"})
        else:
            ftl_mismatches.append({"error": f"bifolio ftl-parse rc={rc_ftl}: {err_ftl[:250]}"})

        fluent_fixture_match_pct = (100.0 * ftl_match / len(fixture_files)) if fixture_files else 0.0
        details["fluent_fixtures"] = {
            "matched": ftl_match,
            "total": len(fixture_files),
            "sample_mismatches": ftl_mismatches,
        }

    metrics = {
        "cldr_plural_pass_pct": round(cldr_plural_pass_pct, 3),
        "formatjs_agreement_pct": round(formatjs_agreement_pct, 3),
        "placeholder_exact_pct": round(placeholder_exact_pct, 2),
        "fluent_fixture_match_pct": round(fluent_fixture_match_pct, 2),
    }
    passed = (
        metrics["cldr_plural_pass_pct"] >= TARGETS["cldr_plural_pass_pct"]
        and metrics["formatjs_agreement_pct"] >= TARGETS["formatjs_agreement_pct"]
        and metrics["fluent_fixture_match_pct"] >= TARGETS["fluent_fixture_match_pct"]
    )
    result = {
        "judge": "judge_icu",
        "component": "bifolio-icu",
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
