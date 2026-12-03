"""Shared utilities for Bifolio independent headless judges."""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

BENCH_DIR = Path(__file__).resolve().parent
REPO_ROOT = BENCH_DIR.parent
TOOLS_DIR = BENCH_DIR / "tools"
CORPUS_DIR = BENCH_DIR / "corpus"
SCHEMAS_DIR = TOOLS_DIR / "schemas"
OKAPI_DIR = TOOLS_DIR / "okapi"
NODE_DIR = TOOLS_DIR / "node-judges"
HELPERS_DIR = BENCH_DIR / "helpers"
OUT_DIR = BENCH_DIR / "out"


def make_arg_parser(description: str) -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument(
        "--bin",
        dest="bin_path",
        default=None,
        help="Path to bifolio CLI binary (defaults to target/release/bifolio or target/debug/bifolio)",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--fast", action="store_true", help="Run fast subset for quick iteration")
    mode.add_argument("--full", action="store_true", help="Run full corpus benchmark")
    parser.add_argument(
        "--out",
        dest="out_json",
        default=None,
        help="Optional path to write standardized JSON result",
    )
    return parser


def resolve_bifolio_bin(explicit: str | None) -> Path | None:
    if explicit:
        p = Path(explicit).expanduser().resolve()
        return p if p.is_file() else None
    env_bin = os.environ.get("BIFOLIO_BIN")
    if env_bin:
        p = Path(env_bin).expanduser().resolve()
        if p.is_file():
            return p
    for candidate in (
        REPO_ROOT / "target" / "release" / "bifolio",
        REPO_ROOT / "target" / "debug" / "bifolio",
    ):
        if candidate.is_file():
            return candidate
    found = shutil.which("bifolio")
    return Path(found) if found else None


def resolve_mode(args: argparse.Namespace) -> str:
    if getattr(args, "full", False):
        return "full"
    return "fast"


def xmllint_env() -> dict[str, str]:
    env = os.environ.copy()
    catalog = SCHEMAS_DIR / "catalog.xml"
    if catalog.is_file():
        env["XML_CATALOG_FILES"] = str(catalog)
    return env


def run_xmllint(args: list[str], timeout: int = 30) -> tuple[bool, str]:
    cmd = ["xmllint", "--nonet", "--noout", *args]
    try:
        res = subprocess.run(
            cmd,
            env=xmllint_env(),
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        ok = res.returncode == 0
        msg = (res.stderr or res.stdout).strip()
        return ok, msg
    except Exception as exc:
        return False, str(exc)


_NODE_SIGN_SCRIPT = r"""
const crypto = require('crypto');
const args = JSON.parse(process.argv[1]);
const pkcs8Prefix = Buffer.from('302e020100300506032b657004220420', 'hex');
const keyDer = Buffer.concat([pkcs8Prefix, Buffer.from(args.seed_hex, 'hex')]);
const privKey = crypto.createPrivateKey({ key: keyDer, format: 'der', type: 'pkcs8' });
const payloadB64 = Buffer.from(JSON.stringify(args.claims), 'utf8').toString('base64url');
const sig = crypto.sign(null, Buffer.from(payloadB64, 'utf8'), privKey);
const sigB64 = sig.toString('base64url');
process.stdout.write(`BFL1.${payloadB64}.${sigB64}`);
"""

_BENCH_DEV_PRO_TOKEN: str | None = None


def mint_dev_pro_token() -> str:
    """Mint a short-lived `dev-1` Pro Ed25519 token using the public test seed.

    Only accepted by binaries compiled with `--features bench-key` (or debug builds);
    normal `--release` production binaries reject `dev-1` with InvalidSignature.
    """
    now = dt.datetime.now(dt.timezone.utc)
    issued = (now - dt.timedelta(minutes=5)).strftime("%Y-%m-%dT%H:%M:%SZ")
    expires = (now + dt.timedelta(days=1)).strftime("%Y-%m-%dT%H:%M:%SZ")
    claims = {
        "licence_id": "BFL-2026-BENCH-001",
        "tier": "pro",
        "holder_email": "bench@bifolio.local",
        "holder_org": "Bifolio Benchmark Harness",
        "seats": 1,
        "issued_at": issued,
        "expires_at": expires,
        "features": [
            "single_file_cli",
            "wasm_studio_free",
            "unlimited_segments",
            "tm",
            "lqa",
            "migration",
        ],
        "key_id": "dev-1",
    }
    payload = json.dumps({"seed_hex": "00" * 32, "claims": claims})
    res = subprocess.run(
        ["node", "-e", _NODE_SIGN_SCRIPT, payload],
        capture_output=True,
        text=True,
        timeout=15,
        check=True,
    )
    return res.stdout.strip()


def get_bench_dev_pro_token() -> str:
    global _BENCH_DEV_PRO_TOKEN
    if _BENCH_DEV_PRO_TOKEN is None:
        _BENCH_DEV_PRO_TOKEN = mint_dev_pro_token()
    return _BENCH_DEV_PRO_TOKEN


def run_bifolio(
    bin_path: Path,
    args: list[str],
    stdin_text: str | None = None,
    timeout: int = 120,
    env: dict[str, str] | None = None,
    with_bench_licence: bool = True,
) -> tuple[int, str, str, float]:
    run_env = env.copy() if env is not None else os.environ.copy()
    if with_bench_licence:
        if not run_env.get("BIFOLIO_LICENCE_KEY"):
            run_env["BIFOLIO_LICENCE_KEY"] = get_bench_dev_pro_token()
    elif env is None:
        run_env.pop("BIFOLIO_LICENCE_KEY", None)

    t0 = time.perf_counter()
    try:
        res = subprocess.run(
            [str(bin_path), *args],
            input=stdin_text,
            env=run_env,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        return res.returncode, res.stdout, res.stderr, elapsed_ms
    except subprocess.TimeoutExpired as exc:
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        return 124, "", f"timeout after {timeout}s: {exc}", elapsed_ms
    except Exception as exc:
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        return 127, "", str(exc), elapsed_ms


def run_node_oracle(subcmd: str, payload: str | None = None, args: list[str] | None = None, timeout: int = 120) -> Any:
    cmd = ["node", str(HELPERS_DIR / "node_oracle.mjs"), subcmd, *(args or [])]
    res = subprocess.run(
        cmd,
        input=payload,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if res.returncode != 0:
        raise RuntimeError(f"node_oracle {subcmd} failed (rc={res.returncode}): {res.stderr.strip()}")
    return json.loads(res.stdout)


def emit_result(result: dict[str, Any], out_json: str | None = None) -> int:
    text = json.dumps(result, indent=2, ensure_ascii=False)
    if out_json:
        p = Path(out_json)
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text + "\n", encoding="utf-8")
    print(text, flush=True)
    return 0 if result.get("passed") else 1


def missing_binary_result(judge: str, component: str, mode: str, targets: dict[str, Any]) -> dict[str, Any]:
    return {
        "judge": judge,
        "component": component,
        "mode": mode,
        "passed": False,
        "metrics": {},
        "targets": targets,
        "elapsed_sec": 0.0,
        "details": {},
        "error": "bifolio binary not found (pass --bin <path> or build cargo build --release)",
    }


def validate_sarif_210(sarif_path: Path) -> tuple[bool, list[str]]:
    """Validate SARIF 2.1.0 structural conformance against OASIS SARIF 2.1.0 requirements."""
    errors: list[str] = []
    if not sarif_path.is_file():
        return False, [f"SARIF file missing: {sarif_path}"]
    try:
        doc = json.loads(sarif_path.read_text(encoding="utf-8"))
    except Exception as exc:
        return False, [f"Invalid JSON: {exc}"]

    if not isinstance(doc, dict):
        return False, ["Top-level SARIF must be a JSON object"]
    if doc.get("version") != "2.1.0":
        errors.append(f"Expected version '2.1.0', got {doc.get('version')!r}")
    schema = doc.get("$schema", "")
    if not isinstance(schema, str) or "sarif" not in schema.lower():
        errors.append(f"Missing/invalid $schema: {schema!r}")
    runs = doc.get("runs")
    if not isinstance(runs, list) or len(runs) == 0:
        errors.append("Missing non-empty 'runs' array")
        return False, errors

    valid_levels = {"none", "note", "warning", "error"}
    for idx, run in enumerate(runs):
        if not isinstance(run, dict):
            errors.append(f"runs[{idx}] must be object")
            continue
        tool = run.get("tool", {})
        driver = tool.get("driver", {}) if isinstance(tool, dict) else {}
        if not isinstance(driver, dict) or not driver.get("name"):
            errors.append(f"runs[{idx}].tool.driver.name missing")
        rules = driver.get("rules", [])
        if not isinstance(rules, list):
            errors.append(f"runs[{idx}].tool.driver.rules must be list")
        else:
            for r_i, rule in enumerate(rules):
                if not isinstance(rule, dict) or not rule.get("id"):
                    errors.append(f"runs[{idx}].tool.driver.rules[{r_i}].id missing")
        results = run.get("results")
        if not isinstance(results, list):
            errors.append(f"runs[{idx}].results must be list")
            continue
        for res_i, item in enumerate(results[:200]):
            if not isinstance(item, dict):
                errors.append(f"runs[{idx}].results[{res_i}] must be object")
                continue
            if not item.get("ruleId"):
                errors.append(f"runs[{idx}].results[{res_i}].ruleId missing")
            lvl = item.get("level", "warning")
            if lvl not in valid_levels:
                errors.append(f"runs[{idx}].results[{res_i}].level invalid: {lvl!r}")
            msg = item.get("message")
            if not isinstance(msg, dict) or not isinstance(msg.get("text"), str):
                errors.append(f"runs[{idx}].results[{res_i}].message.text missing")

    return len(errors) == 0, errors
