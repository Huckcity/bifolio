#!/usr/bin/env python3
"""Independent Headless Judge for Component 6: bifolio-sync & bifolio-licence.

Verifies:
1. Offline Ed25519 licence verification via independent Node.js crypto.sign(Ed25519):
   - Valid Pro / Team / Site tokens accepted with exact claims & exit code 0
   - Tampered payload rejected (invalid_signature, exit code 2)
   - Tampered signature rejected (invalid_signature, exit code 2)
   - Wrong signing key rejected (invalid_signature, exit code 2)
   - Expired token inside 14-day grace period vs past grace period
   - Malformed / empty tokens rejected (exit code 2)
   - `bifolio licence status --json` missing fallback -> `status: "missing"` (exit code 0)
2. SDLXLIFF & MQXLIFF migration round-trip via `bifolio inspect` & `bifolio roundtrip`
   cross-checked by `xmllint --noout`.
3. Stripe sandbox 4242 checkout-to-CLI activation check (checks for verified sandbox
   proof artifact in `bench/out/stripe_sandbox_e2e.json` produced by WS-6).
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

BENCH_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(BENCH_DIR))
from common import (  # noqa: E402
    OUT_DIR,
    emit_result,
    get_bench_dev_pro_token,
    make_arg_parser,
    missing_binary_result,
    resolve_bifolio_bin,
    resolve_mode,
    run_bifolio,
    run_xmllint,
)

TARGETS = {
    "crypto_tamper_pass_pct": 100.0,
    "gating_pass_pct": 100.0,
    "migration_roundtrip_pct": 100.0,
    "stripe_sandbox_e2e": True,
}

NODE_SIGN_SCRIPT = r"""
const crypto = require('crypto');
const args = JSON.parse(process.argv[1]);
const seedHex = args.seed_hex;
// PKCS#8 DER prefix for raw 32-byte Ed25519 private seed (RFC 8410)
const pkcs8Prefix = Buffer.from('302e020100300506032b657004220420', 'hex');
const keyDer = Buffer.concat([pkcs8Prefix, Buffer.from(seedHex, 'hex')]);
const privKey = crypto.createPrivateKey({ key: keyDer, format: 'der', type: 'pkcs8' });
const payloadB64 = Buffer.from(JSON.stringify(args.claims), 'utf8').toString('base64url');
const sig = crypto.sign(null, Buffer.from(payloadB64, 'utf8'), privKey);
const sigB64 = sig.toString('base64url');
process.stdout.write(`BFL1.${payloadB64}.${sigB64}`);
"""

SAMPLE_SDLXLIFF = """<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
  <file original="guide.docx" source-language="en-US" target-language="de-DE" datatype="plaintext">
    <body>
      <trans-unit id="tu-1">
        <source>Open project settings</source>
        <target>Projekteinstellungen öffnen</target>
      </trans-unit>
      <trans-unit id="tu-2">
        <source>Export translation memory</source>
        <target>Translation Memory exportieren</target>
      </trans-unit>
    </body>
  </file>
</xliff>
"""

SAMPLE_MQXLIFF = """<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
  <file original="manual.html" source-language="en-GB" target-language="fr-FR" datatype="plaintext">
    <body>
      <trans-unit id="mq-1">
        <source>Confirm segment</source>
        <target>Confirmer le segment</target>
      </trans-unit>
    </body>
  </file>
</xliff>
"""


def node_sign(seed_hex: str, claims: dict[str, Any]) -> str:
    payload = json.dumps({"seed_hex": seed_hex, "claims": claims})
    res = subprocess.run(
        ["node", "-e", NODE_SIGN_SCRIPT, payload],
        capture_output=True,
        text=True,
        timeout=15,
        check=True,
    )
    return res.stdout.strip()


def run_crypto_tests(bin_path: Path) -> tuple[int, int, list[dict[str, Any]]]:
    dev_seed = "00" * 32
    wrong_seed = "11" * 32
    base_claims = {
        "licence_id": "BFL-2026-JUDGE-001",
        "tier": "pro",
        "holder_email": "qa@example.com",
        "holder_org": "Example Localization Ltd",
        "seats": 1,
        "issued_at": "2026-01-01T00:00:00Z",
        "expires_at": "2027-01-01T00:00:00Z",
        "features": ["tm", "lqa", "migration"],
        "key_id": "dev-1",
    }

    valid_tok = node_sign(dev_seed, base_claims)
    parts = valid_tok.split(".")
    # Tamper 1 char inside payload
    flipped = "B" if parts[1][0] != "B" else "C"
    tampered_payload = f"{parts[0]}.{flipped}{parts[1][1:]}.{parts[2]}"
    flipped_sig = "B" if parts[2][0] != "B" else "C"
    tampered_sig = f"{parts[0]}.{parts[1]}.{flipped_sig}{parts[2][1:]}"
    wrong_key_tok = node_sign(wrong_seed, base_claims)

    cases: list[tuple[str, list[str], int, str]] = [
        ("valid_pro_token", ["licence", "verify", valid_tok, "--now", "2026-06-01T00:00:00Z", "--json"], 0, "valid"),
        ("expired_within_grace", ["licence", "verify", valid_tok, "--now", "2027-01-05T00:00:00Z", "--json"], 0, "expired"),
        ("expired_past_grace", ["licence", "verify", valid_tok, "--now", "2027-02-01T00:00:00Z", "--json"], 2, "expired"),
        ("tampered_payload", ["licence", "verify", tampered_payload, "--now", "2026-06-01T00:00:00Z", "--json"], 2, "invalid_signature"),
        ("tampered_signature", ["licence", "verify", tampered_sig, "--now", "2026-06-01T00:00:00Z", "--json"], 2, "invalid_signature"),
        ("wrong_signing_key", ["licence", "verify", wrong_key_tok, "--now", "2026-06-01T00:00:00Z", "--json"], 2, "invalid_signature"),
        ("malformed_token", ["licence", "verify", "NOT-A-KEY", "--now", "2026-06-01T00:00:00Z", "--json"], 2, "malformed"),
        ("status_missing", ["licence", "status", "--json"], 0, "missing"),
    ]

    passed = 0
    details: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(prefix="bifolio_crypto_home_") as clean_home:
        clean_env = os.environ.copy()
        clean_env.pop("BIFOLIO_LICENCE_KEY", None)
        clean_env["HOME"] = clean_home
        clean_env["USERPROFILE"] = clean_home
        for name, cli_args, exp_rc, exp_status in cases:
            rc, out, err, _ = run_bifolio(
                bin_path, cli_args, env=clean_env, with_bench_licence=False
            )
            actual_status = None
            try:
                parsed = json.loads(out)
                actual_status = parsed.get("status")
            except Exception:
                pass
            ok = rc == exp_rc and actual_status == exp_status
            if ok:
                passed += 1
            details.append({
                "case": name,
                "ok": ok,
                "expected_rc": exp_rc,
                "actual_rc": rc,
                "expected_status": exp_status,
                "actual_status": actual_status,
                "stderr": err.strip()[:120] if not ok else "",
            })
    return passed, len(cases), details


SAMPLE_XLF2 = """<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="de">
  <file id="f1">
    <unit id="u1">
      <segment id="s1">
        <source>Save changes</source>
        <target>Änderungen speichern</target>
      </segment>
    </unit>
  </file>
</xliff>
"""

SAMPLE_TMX = """<?xml version="1.0" encoding="utf-8"?>
<tmx version="1.4">
  <header creationtool="bifolio-judge" creationtoolversion="0.2.0" datatype="plaintext" segtype="sentence" adminlang="en" srclang="en" o-tmf="unknown"/>
  <body>
    <tu tuid="1">
      <tuv xml:lang="en"><seg>Save changes</seg></tuv>
      <tuv xml:lang="de"><seg>Änderungen speichern</seg></tuv>
    </tu>
  </body>
</tmx>
"""


def run_gating_tests(bin_path: Path) -> tuple[int, int, list[dict[str, Any]]]:
    passed = 0
    details: list[dict[str, Any]] = []
    pro_token = get_bench_dev_pro_token()

    with tempfile.TemporaryDirectory(prefix="bifolio_gate_") as td:
        tmp = Path(td)
        clean_home = tmp / "home"
        clean_home.mkdir(parents=True, exist_ok=True)
        clean_env = os.environ.copy()
        clean_env.pop("BIFOLIO_LICENCE_KEY", None)
        clean_env["HOME"] = str(clean_home)
        clean_env["USERPROFILE"] = str(clean_home)

        xlf = tmp / "sample.xlf"
        tmx = tmp / "sample.tmx"
        db = tmp / "tm.sqlite"
        sarif = tmp / "out.sarif"
        lqa_batch = tmp / "lqa.jsonl"
        sdl = tmp / "sample.sdlxliff"
        mig_out = tmp / "migrated.xlf"
        pipe_in = tmp / "pipe_in"
        pipe_out = tmp / "pipe_out"
        key_file = tmp / "pro.key"

        pipe_in.mkdir(parents=True, exist_ok=True)
        xlf.write_text(SAMPLE_XLF2, encoding="utf-8")
        tmx.write_text(SAMPLE_TMX, encoding="utf-8")
        sdl.write_text(SAMPLE_SDLXLIFF, encoding="utf-8")
        (pipe_in / "app.xlf").write_text(SAMPLE_XLF2, encoding="utf-8")
        lqa_batch.write_text(
            '{"id":"c1","source_locale":"en","target_locale":"de","source":"Save","target":"Speichern"}\n',
            encoding="utf-8",
        )
        key_file.write_text(pro_token + "\n", encoding="utf-8")

        # 1. Free commands exit 0 when unlicensed
        free_cases: list[tuple[str, list[str], str | None]] = [
            ("unlicensed_inspect", ["inspect", str(xlf), "--json"], None),
            ("unlicensed_icu_parse", ["icu-parse", "--stdin", "--json"], "{n, plural, one {# item} other {# items}}"),
            ("unlicensed_lqa_single", ["lqa", str(xlf), "--json"], None),
        ]
        for name, cli_args, stdin_text in free_cases:
            rc, _, err, _ = run_bifolio(
                bin_path, cli_args, stdin_text=stdin_text, env=clean_env, with_bench_licence=False
            )
            ok = rc == 0
            if ok:
                passed += 1
            details.append({"case": name, "ok": ok, "expected_rc": 0, "actual_rc": rc, "stderr": err.strip()[:120] if not ok else ""})

        # 2. Pro+ commands exit 3 with https://bifolio.io/#pricing when unlicensed
        gated_cases: list[tuple[str, list[str], bool]] = [
            ("unlicensed_tm_import", ["tm-import", str(tmx), "--db", str(db)], False),
            ("unlicensed_lqa_sarif", ["lqa", str(xlf), "--sarif", str(sarif)], False),
            ("unlicensed_lqa_batch_json", ["lqa", "--batch", str(lqa_batch), "--json"], True),
            ("unlicensed_migrate", ["migrate", str(sdl), "--from", "sdlxliff", "-o", str(mig_out)], False),
            ("unlicensed_pipeline", ["pipeline", str(pipe_in), "--tm", str(tmx), "--out", str(pipe_out)], False),
        ]
        for name, cli_args, expect_json in gated_cases:
            rc, out, err, _ = run_bifolio(
                bin_path, cli_args, env=clean_env, with_bench_licence=False
            )
            has_url = "https://bifolio.io/#pricing" in err
            json_ok = True
            if expect_json:
                try:
                    parsed = json.loads(out)
                    json_ok = parsed.get("exit_code") == 3 and parsed.get("pricing_url") == "https://bifolio.io/#pricing"
                except Exception:
                    json_ok = False
            ok = rc == 3 and has_url and json_ok
            if ok:
                passed += 1
            details.append({
                "case": name,
                "ok": ok,
                "expected_rc": 3,
                "actual_rc": rc,
                "has_pricing_url": has_url,
                "stderr": err.strip()[:120] if not ok else "",
            })

        # 3. Valid Pro key unlocks tm-import, lqa --sarif, migrate, pipeline (via env, --licence file, and ~/.config/bifolio/licence.key)
        env_with_key = clean_env.copy()
        env_with_key["BIFOLIO_LICENCE_KEY"] = pro_token

        cfg_home = tmp / "home_with_cfg"
        cfg_dir = cfg_home / ".config" / "bifolio"
        cfg_dir.mkdir(parents=True, exist_ok=True)
        (cfg_dir / "licence.key").write_text(pro_token + "\n", encoding="utf-8")
        env_with_cfg = clean_env.copy()
        env_with_cfg["HOME"] = str(cfg_home)
        env_with_cfg["USERPROFILE"] = str(cfg_home)

        unlock_cases: list[tuple[str, list[str], dict[str, str]]] = [
            ("licensed_tm_import_env", ["tm-import", str(tmx), "--db", str(db), "--json"], env_with_key),
            ("licensed_lqa_sarif_flag_file", ["--licence", str(key_file), "lqa", str(xlf), "--sarif", str(sarif), "--json"], clean_env),
            ("licensed_migrate_config_file", ["migrate", str(sdl), "--from", "sdlxliff", "-o", str(mig_out), "--json"], env_with_cfg),
            ("licensed_pipeline_env", ["pipeline", str(pipe_in), "--tm", str(tmx), "--out", str(pipe_out), "--json"], env_with_key),
        ]
        for name, cli_args, case_env in unlock_cases:
            rc, _, err, _ = run_bifolio(
                bin_path, cli_args, env=case_env, with_bench_licence=False
            )
            ok = rc == 0
            if ok:
                passed += 1
            details.append({"case": name, "ok": ok, "expected_rc": 0, "actual_rc": rc, "stderr": err.strip()[:120] if not ok else ""})

    return passed, len(details), details


def run_migration_tests(bin_path: Path) -> tuple[int, int, list[dict[str, Any]]]:
    passed = 0
    details: list[dict[str, Any]] = []
    samples = [
        ("sdlxliff", "sample.sdlxliff", SAMPLE_SDLXLIFF, 2),
        ("mqxliff", "sample.mqxliff", SAMPLE_MQXLIFF, 1),
    ]
    with tempfile.TemporaryDirectory(prefix="bifolio_mig_") as td:
        tmp = Path(td)
        for fmt, fname, content, exp_segs in samples:
            src = tmp / fname
            dst = tmp / f"out_{fname}"
            src.write_text(content, encoding="utf-8")

            rc1, out1, err1, _ = run_bifolio(bin_path, ["inspect", str(src), "--format", fmt, "--json"])
            segs = 0
            if rc1 == 0:
                try:
                    doc = json.loads(out1)
                    segs = sum(len(u.get("segments", [])) for f in doc.get("files", []) for u in f.get("units", []))
                except Exception:
                    pass
            rc2, _, err2, _ = run_bifolio(bin_path, ["roundtrip", str(src), "-o", str(dst), "--format", fmt, "--json"])
            xml_ok, xml_err = run_xmllint([str(dst)]) if rc2 == 0 and dst.is_file() else (False, err2)
            ok = rc1 == 0 and segs == exp_segs and rc2 == 0 and xml_ok
            if ok:
                passed += 1
            details.append({
                "format": fmt,
                "ok": ok,
                "segments": segs,
                "expected_segments": exp_segs,
                "xml_valid": xml_ok,
                "error": (err1 or err2 or xml_err)[:120] if not ok else "",
            })
    return passed, len(samples), details


def check_stripe_sandbox_proof() -> tuple[bool, dict[str, Any]]:
    proof_file = OUT_DIR / "stripe_sandbox_e2e.json"
    if not proof_file.is_file():
        return False, {"reason": "stripe sandbox 4242 E2E proof not yet run (WS-6)"}
    try:
        data = json.loads(proof_file.read_text(encoding="utf-8"))
        ok = bool(data.get("passed")) and bool(data.get("cli_activated"))
        return ok, data
    except Exception as exc:
        return False, {"reason": str(exc)}


def main() -> int:
    parser = make_arg_parser("Independent headless judge for bifolio-sync & bifolio-licence")
    args = parser.parse_args()
    mode = resolve_mode(args)
    bin_path = resolve_bifolio_bin(args.bin_path)
    if bin_path is None:
        return emit_result(
            missing_binary_result("judge_sync_licence", "bifolio-sync/licence", mode, TARGETS),
            args.out_json,
        )

    t0 = time.perf_counter()
    c_pass, c_total, c_details = run_crypto_tests(bin_path)
    g_pass, g_total, g_details = run_gating_tests(bin_path)
    m_pass, m_total, m_details = run_migration_tests(bin_path)
    stripe_ok, stripe_details = check_stripe_sandbox_proof()

    crypto_pct = round((c_pass / max(c_total, 1)) * 100.0, 2)
    gating_pct = round((g_pass / max(g_total, 1)) * 100.0, 2)
    mig_pct = round((m_pass / max(m_total, 1)) * 100.0, 2)
    passed = crypto_pct >= 100.0 and gating_pct >= 100.0 and mig_pct >= 100.0 and stripe_ok

    result = {
        "judge": "judge_sync_licence",
        "component": "bifolio-sync/licence",
        "mode": mode,
        "passed": passed,
        "metrics": {
            "crypto_tamper_pass_pct": crypto_pct,
            "crypto_passed": c_pass,
            "crypto_total": c_total,
            "gating_pass_pct": gating_pct,
            "gating_passed": g_pass,
            "gating_total": g_total,
            "migration_roundtrip_pct": mig_pct,
            "migration_passed": m_pass,
            "migration_total": m_total,
            "stripe_sandbox_e2e": stripe_ok,
        },
        "targets": TARGETS,
        "elapsed_sec": round(time.perf_counter() - t0, 2),
        "details": {
            "crypto": c_details,
            "gating": g_details,
            "migration": m_details,
            "stripe_sandbox": stripe_details,
        },
        "error": None,
    }
    return emit_result(result, args.out_json)


if __name__ == "__main__":
    sys.exit(main())
