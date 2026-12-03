#!/usr/bin/env bash
set -euo pipefail

# Bifolio GitHub Action runner
# Runs deterministic LQA (MQM + SARIF 2.1.0) and optional TM leverage analysis.

INPUT_FILES="${INPUT_FILES:-}"
INPUT_FORMAT="${INPUT_FORMAT:-auto}"
INPUT_GLOSSARY="${INPUT_GLOSSARY:-}"
INPUT_TM_PATH="${INPUT_TM_PATH:-}"
INPUT_MIN_TM_SCORE="${INPUT_MIN_TM_SCORE:-50}"
INPUT_SARIF_FILE="${INPUT_SARIF_FILE:-bifolio-lqa.sarif}"
INPUT_FAIL_ON_ISSUES="${INPUT_FAIL_ON_ISSUES:-true}"
INPUT_BIFOLIO_VERSION="${INPUT_BIFOLIO_VERSION:-latest}"
INPUT_BIFOLIO_BIN="${INPUT_BIFOLIO_BIN:-}"

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

log_info() {
  printf '[bifolio-action] %s\n' "$*" >&2
}

log_error() {
  printf '::error::[bifolio-action] %s\n' "$*" >&2
}

write_output() {
  local key="$1"
  local val="$2"
  if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
    printf '%s=%s\n' "$key" "$val" >> "$GITHUB_OUTPUT"
  fi
}

resolve_bifolio_bin() {
  if [[ -n "$INPUT_BIFOLIO_BIN" ]]; then
    if [[ ! -x "$INPUT_BIFOLIO_BIN" ]]; then
      log_error "Configured bifolio-bin is not executable: $INPUT_BIFOLIO_BIN"
      exit 1
    fi
    printf '%s\n' "$INPUT_BIFOLIO_BIN"
    return 0
  fi

  if command -v bifolio >/dev/null 2>&1; then
    command -v bifolio
    return 0
  fi

  local os arch target url bin_dest
  os="$(uname -s | tr '[:upper:]' '[:lower:]')"
  arch="$(uname -m)"
  case "${os}-${arch}" in
    linux-x86_64|linux-amd64) target="x86_64-unknown-linux-gnu" ;;
    linux-aarch64|linux-arm64) target="aarch64-unknown-linux-gnu" ;;
    darwin-arm64) target="aarch64-apple-darwin" ;;
    darwin-x86_64) target="x86_64-apple-darwin" ;;
    *)
      log_error "Unsupported platform ${os}-${arch}; provide bifolio-bin explicitly."
      exit 1
      ;;
  esac

  if [[ "$INPUT_BIFOLIO_VERSION" == "latest" ]]; then
    url="https://github.com/Huckcity/bifolio/releases/latest/download/bifolio-${target}.tar.gz"
  else
    url="https://github.com/Huckcity/bifolio/releases/download/${INPUT_BIFOLIO_VERSION}/bifolio-${target}.tar.gz"
  fi

  log_info "Downloading bifolio (${INPUT_BIFOLIO_VERSION}) from ${url}"
  curl -fsSL "$url" -o "${TMP_DIR}/bifolio.tar.gz"
  tar -xzf "${TMP_DIR}/bifolio.tar.gz" -C "$TMP_DIR"
  bin_dest="$(find "$TMP_DIR" -maxdepth 2 -type f -name bifolio | head -n 1)"
  if [[ -z "$bin_dest" ]]; then
    log_error "Downloaded archive did not contain a bifolio binary"
    exit 1
  fi
  chmod +x "$bin_dest"
  printf '%s\n' "$bin_dest"
}

collect_files() {
  local raw="$1"
  local item
  # Split on newlines and spaces cleanly without unquoted glob expansion hazards.
  while IFS= read -r item; do
    [[ -z "$item" ]] && continue
    if [[ -d "$item" ]]; then
      find "$item" -type f \( \
        -name '*.xlf' -o -name '*.xliff' -o -name '*.sdlxliff' -o -name '*.mqxliff' \
        -o -name '*.po' -o -name '*.pot' -o -name '*.ftl' -o -name '*.xml' \
        -o -name '*.strings' -o -name '*.xcstrings' -o -name '*.arb' \
        -o -name '*.json' -o -name '*.yaml' -o -name '*.yml' -o -name '*.properties' \
      \) | sort
    elif [[ -f "$item" ]]; then
      printf '%s\n' "$item"
    else
      log_error "Input path not found: $item"
      exit 1
    fi
  done < <(printf '%s\n' "$raw" | tr ' ' '\n')
}

if [[ -z "$INPUT_FILES" ]]; then
  log_error "INPUT_FILES is required (pass files or directories via inputs.files)."
  exit 1
fi

BIFOLIO_BIN="$(resolve_bifolio_bin)"
log_info "Using bifolio binary: $BIFOLIO_BIN"

mapfile -t TARGET_FILES < <(collect_files "$INPUT_FILES")
if [[ "${#TARGET_FILES[@]}" -eq 0 ]]; then
  log_info "No matching localization files found."
  write_output "passed" "true"
  write_output "files_checked" "0"
  write_output "total_issues" "0"
  write_output "critical_or_error_issues" "0"
  write_output "min_mqm_score" "100.0"
  write_output "sarif_file" "$INPUT_SARIF_FILE"
  write_output "tm_savings_pct" "0.0"
  exit 0
fi

# Prepare optional TM SQLite database (auto-import TMX 1.4b if needed)
TM_DB_PATH=""
if [[ -n "$INPUT_TM_PATH" ]]; then
  if [[ ! -f "$INPUT_TM_PATH" ]]; then
    log_error "TM file not found: $INPUT_TM_PATH"
    exit 1
  fi
  case "${INPUT_TM_PATH,,}" in
    *.tmx)
      TM_DB_PATH="${TMP_DIR}/tm.sqlite"
      log_info "Importing TMX 1.4b into temporary SQLite TM: $INPUT_TM_PATH"
      "$BIFOLIO_BIN" tm-import "$INPUT_TM_PATH" --db "$TM_DB_PATH" --json >/dev/null
      ;;
    *)
      TM_DB_PATH="$INPUT_TM_PATH"
      ;;
  esac
fi

# Build JSONL batch manifest for unified SARIF 2.1.0 + per-file LQA evaluation
BATCH_JSONL="${TMP_DIR}/lqa-batch.jsonl"
: > "$BATCH_JSONL"
idx=0
for f in "${TARGET_FILES[@]}"; do
  idx=$((idx + 1))
  python3 -c 'import json, sys; print(json.dumps({"id": sys.argv[1], "file": sys.argv[2], "format": sys.argv[3]}))' \
    "file-${idx}" "$f" "$INPUT_FORMAT" >> "$BATCH_JSONL"
done

SARIF_DIR="$(dirname "$INPUT_SARIF_FILE")"
if [[ "$SARIF_DIR" != "." && ! -d "$SARIF_DIR" ]]; then
  mkdir -p "$SARIF_DIR"
fi

LQA_CMD=("$BIFOLIO_BIN" lqa --batch "$BATCH_JSONL" --sarif "$INPUT_SARIF_FILE" --json)
if [[ -n "$INPUT_GLOSSARY" ]]; then
  if [[ ! -f "$INPUT_GLOSSARY" ]]; then
    log_error "Glossary file not found: $INPUT_GLOSSARY"
    exit 1
  fi
  LQA_CMD+=(--glossary "$INPUT_GLOSSARY")
fi

LQA_JSON="${TMP_DIR}/lqa-report.json"
log_info "Running Bifolio LQA across ${#TARGET_FILES[@]} file(s)..."
"${LQA_CMD[@]}" > "$LQA_JSON"

# Optional TM leverage analysis per file
TM_RESULTS_JSONL="${TMP_DIR}/tm-results.jsonl"
: > "$TM_RESULTS_JSONL"
if [[ -n "$TM_DB_PATH" ]]; then
  log_info "Running Bifolio TM leverage analysis against $TM_DB_PATH..."
  for f in "${TARGET_FILES[@]}"; do
    if tm_out="$("$BIFOLIO_BIN" tm-analyze "$f" --db "$TM_DB_PATH" --format "$INPUT_FORMAT" --min-score "$INPUT_MIN_TM_SCORE" --json 2>/dev/null)"; then
      python3 -c 'import json, sys; d = json.loads(sys.argv[2]); d["file"] = sys.argv[1]; print(json.dumps(d))' \
        "$f" "$tm_out" >> "$TM_RESULTS_JSONL"
    fi
  done
fi

# Summarize results, emit GitHub Actions annotations & step summary
SUMMARY_ENV="${TMP_DIR}/summary.env"
python3 - "$LQA_JSON" "$TM_RESULTS_JSONL" "$SUMMARY_ENV" "${GITHUB_STEP_SUMMARY:-}" <<'PY'
import json
import sys

lqa_path, tm_path, env_path, gh_summary = sys.argv[1:5]
with open(lqa_path, "r", encoding="utf-8") as fh:
    lqa = json.load(fh)

results = lqa.get("results", [])
all_passed = True
total_issues = 0
crit_or_err = 0
min_mqm = 100.0

rows = []
for item in results:
    rep = item.get("report", {})
    doc_id = rep.get("document_id", item.get("id", "unknown"))
    passed = bool(rep.get("passed", True))
    mqm = float(rep.get("mqm_score", 100.0))
    issues = rep.get("issues", [])
    ce = sum(1 for i in issues if str(i.get("severity", "")).lower() in ("critical", "error"))
    total_issues += len(issues)
    crit_or_err += ce
    if mqm < min_mqm:
        min_mqm = mqm
    if not passed:
        all_passed = False
    rows.append((doc_id, passed, mqm, len(issues), ce))

    for issue in issues:
        sev = str(issue.get("severity", "warning")).lower()
        level = "error" if sev in ("critical", "error") else "warning"
        rule = issue.get("rule_id", "LQA")
        seg = issue.get("segment_id", "?")
        msg = str(issue.get("message", "")).replace("\n", " ")
        print(f"::{level} title=Bifolio {rule} (segment {seg})::{msg}")

tm_savings = []
with open(tm_path, "r", encoding="utf-8") as fh:
    for line in fh:
        line = line.strip()
        if not line:
            continue
        rec = json.loads(line)
        tm_savings.append(float(rec.get("estimated_savings_pct", 0.0)))

avg_savings = sum(tm_savings) / len(tm_savings) if tm_savings else 0.0

with open(env_path, "w", encoding="utf-8") as out:
    out.write(f"PASSED={'true' if all_passed else 'false'}\n")
    out.write(f"FILES_CHECKED={len(results)}\n")
    out.write(f"TOTAL_ISSUES={total_issues}\n")
    out.write(f"CRIT_OR_ERR={crit_or_err}\n")
    out.write(f"MIN_MQM={min_mqm:.2f}\n")
    out.write(f"TM_SAVINGS={avg_savings:.2f}\n")

summary_md = [
    "## Bifolio LQA & TM Report",
    "",
    f"- **Gate Status:** {'PASS' if all_passed else 'FAIL'}",
    f"- **Files Checked:** {len(results)}",
    f"- **Total Issues:** {total_issues} ({crit_or_err} critical/error)",
    f"- **Minimum MQM Score:** {min_mqm:.2f}",
]
if tm_savings:
    summary_md.append(f"- **Average TM Leverage Savings:** {avg_savings:.2f}%")
summary_md.extend([
    "",
    "| Document | Status | MQM Score | Issues | Critical/Error |",
    "|---|---|---:|---:|---:|",
])
for doc_id, passed, mqm, n_iss, ce in rows:
    summary_md.append(f"| `{doc_id}` | {'PASS' if passed else 'FAIL'} | {mqm:.2f} | {n_iss} | {ce} |")

md_text = "\n".join(summary_md) + "\n"
if gh_summary:
    with open(gh_summary, "a", encoding="utf-8") as sf:
        sf.write(md_text)
else:
    sys.stderr.write("\n" + md_text)
PY

# shellcheck source=/dev/null
source "$SUMMARY_ENV"

write_output "passed" "$PASSED"
write_output "files_checked" "$FILES_CHECKED"
write_output "total_issues" "$TOTAL_ISSUES"
write_output "critical_or_error_issues" "$CRIT_OR_ERR"
write_output "min_mqm_score" "$MIN_MQM"
write_output "sarif_file" "$INPUT_SARIF_FILE"
write_output "tm_savings_pct" "$TM_SAVINGS"

log_info "Completed: passed=${PASSED} files=${FILES_CHECKED} issues=${TOTAL_ISSUES} critical_or_error=${CRIT_OR_ERR} min_mqm=${MIN_MQM} sarif=${INPUT_SARIF_FILE}"

if [[ "$INPUT_FAIL_ON_ISSUES" == "true" && "$PASSED" != "true" ]]; then
  log_error "LQA gate failed with ${CRIT_OR_ERR} critical/error issue(s) (min MQM=${MIN_MQM})."
  exit 2
fi
