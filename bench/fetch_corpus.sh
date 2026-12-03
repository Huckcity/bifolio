#!/usr/bin/env bash
set -euo pipefail

# Idempotent, resumable corpus & external judge toolchain fetcher for Bifolio.
# Downloads into gitignored bench/tools/ and bench/corpus/.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TOOLS_DIR="${SCRIPT_DIR}/tools"
CORPUS_DIR="${SCRIPT_DIR}/corpus"
SCHEMAS_DIR="${TOOLS_DIR}/schemas"
OKAPI_DIR="${TOOLS_DIR}/okapi"
NODE_DIR="${TOOLS_DIR}/node-judges"

mkdir -p "${TOOLS_DIR}" "${CORPUS_DIR}" "${SCHEMAS_DIR}" "${OKAPI_DIR}" "${NODE_DIR}"

log() {
  printf '[fetch_corpus] %s\n' "$*" >&2
}

download_file() {
  local url="$1"
  local dest="$2"
  if [[ -s "${dest}" ]]; then
    log "Already present: ${dest}"
    return 0
  fi
  mkdir -p "$(dirname "${dest}")"
  local tmp="${dest}.part"
  log "Downloading ${url} -> ${dest}"
  curl -fL --retry 3 --retry-delay 2 --connect-timeout 20 -C - -o "${tmp}" "${url}"
  mv "${tmp}" "${dest}"
}

sparse_clone() {
  local repo_url="$1"
  local dest="$2"
  shift 2
  local paths=("$@")

  if [[ -d "${dest}/.git" ]]; then
    log "Already cloned: ${dest}"
    return 0
  fi

  local tmp_dest="${dest}.tmp"
  rm -rf "${tmp_dest}"
  mkdir -p "$(dirname "${dest}")"
  log "Sparse cloning ${repo_url} -> ${dest} (${paths[*]})"
  git clone --depth 1 --filter=blob:none --sparse --no-checkout "${repo_url}" "${tmp_dest}"
  git -C "${tmp_dest}" sparse-checkout set --cone "${paths[@]}"
  git -C "${tmp_dest}" checkout
  mv "${tmp_dest}" "${dest}"
}

# ---------------------------------------------------------------------------
# 1. OASIS XLIFF 2.1 / 2.0 / 1.2 Schemas + OpenXLIFF TMX/SRX/TBX + W3C xml.xsd
# ---------------------------------------------------------------------------
log "=== Step 1: Schemas (XLIFF 2.1/1.2, TMX 1.4b, SRX 2.0, TBX v3) ==="

download_file \
  "https://docs.oasis-open.org/xliff/xliff-core/v2.1/os/xliff-core-v2.1-os.zip" \
  "${SCHEMAS_DIR}/xliff-core-v2.1-os.zip"

if [[ ! -f "${SCHEMAS_DIR}/xliff21/xliff_core_2.0.xsd" ]]; then
  mkdir -p "${SCHEMAS_DIR}/xliff21"
  unzip -qo "${SCHEMAS_DIR}/xliff-core-v2.1-os.zip" 'schemas/*' -d "${SCHEMAS_DIR}/xliff21_extract"
  cp -a "${SCHEMAS_DIR}/xliff21_extract/schemas/." "${SCHEMAS_DIR}/xliff21/"
  rm -rf "${SCHEMAS_DIR}/xliff21_extract"
fi

download_file \
  "https://docs.oasis-open.org/xliff/v1.2/os/xliff-core-1.2-strict.xsd" \
  "${SCHEMAS_DIR}/xliff-core-1.2-strict.xsd"

download_file \
  "https://docs.oasis-open.org/xliff/v1.2/os/xliff-core-1.2-transitional.xsd" \
  "${SCHEMAS_DIR}/xliff-core-1.2-transitional.xsd"

download_file \
  "https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/tmx/tmx14.dtd" \
  "${SCHEMAS_DIR}/tmx14.dtd"

download_file \
  "https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/srx/srx20.xsd" \
  "${SCHEMAS_DIR}/srx20.xsd"

download_file \
  "https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/tbx/TBXcoreStructV03.rng" \
  "${SCHEMAS_DIR}/TBXcoreStructV03.rng"

# Local W3C xml.xsd + XML catalog so xmllint validates completely offline
download_file \
  "https://www.w3.org/2001/xml.xsd" \
  "${SCHEMAS_DIR}/xml.xsd"

cat > "${SCHEMAS_DIR}/catalog.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <system systemId="http://www.w3.org/2001/xml.xsd" uri="${SCHEMAS_DIR}/xml.xsd"/>
  <system systemId="https://www.w3.org/2001/xml.xsd" uri="${SCHEMAS_DIR}/xml.xsd"/>
  <uri name="http://www.w3.org/2001/xml.xsd" uri="${SCHEMAS_DIR}/xml.xsd"/>
  <uri name="http://www.w3.org/XML/1998/namespace" uri="${SCHEMAS_DIR}/xml.xsd"/>
  <system systemId="tmx14.dtd" uri="${SCHEMAS_DIR}/tmx14.dtd"/>
</catalog>
EOF

# ---------------------------------------------------------------------------
# 2. Okapi Framework 1.48.0 (tikal headless CLI + SRX/filter JARs)
# ---------------------------------------------------------------------------
log "=== Step 2: Okapi Framework 1.48.0 ==="

OKAPI_ZIP="${TOOLS_DIR}/okapi-apps_gtk2-linux-x86_64_1.48.0.zip"
download_file \
  "https://okapiframework.org/binaries/main/1.48.0/okapi-apps_gtk2-linux-x86_64_1.48.0.zip" \
  "${OKAPI_ZIP}"

if [[ ! -x "${OKAPI_DIR}/tikal.sh" ]]; then
  unzip -qo "${OKAPI_ZIP}" -d "${OKAPI_DIR}"
  chmod +x "${OKAPI_DIR}/tikal.sh"
fi

log "Verifying Okapi tikal.sh headless..."
"${OKAPI_DIR}/tikal.sh" -h >/dev/null

# ---------------------------------------------------------------------------
# 3. Node reference judges (CLDR 49, FormatJS ICU parser, @fluent/syntax)
# ---------------------------------------------------------------------------
log "=== Step 3: Node reference judges ==="

if [[ ! -f "${NODE_DIR}/package.json" ]]; then
  (cd "${NODE_DIR}" && npm init -y >/dev/null)
fi

if [[ ! -d "${NODE_DIR}/node_modules/cldr-core" ]] || \
   [[ ! -d "${NODE_DIR}/node_modules/@formatjs/icu-messageformat-parser" ]] || \
   [[ ! -d "${NODE_DIR}/node_modules/@fluent/syntax" ]]; then
  (cd "${NODE_DIR}" && npm install --no-audit --no-fund \
    cldr-core@49.0.0 \
    @formatjs/icu-messageformat-parser@3.5.23 \
    @fluent/syntax@0.19.0)
fi

# ---------------------------------------------------------------------------
# 4. Okapi XLIFF 2.1 Official Test Suite
# ---------------------------------------------------------------------------
log "=== Step 4: Okapi XLIFF 2.1 Conformance Suite ==="

sparse_clone \
  "https://gitlab.com/okapiframework/Okapi.git" \
  "${CORPUS_DIR}/xliff2-suite" \
  "okapi/libraries/lib-xliff2/src/test/resources"

# ---------------------------------------------------------------------------
# 5. Official Mozilla Fluent Fixtures (fluent.js + fluent-rs)
# ---------------------------------------------------------------------------
log "=== Step 5: Official Fluent Fixtures ==="

mkdir -p "${CORPUS_DIR}/fluent-fixtures"
sparse_clone \
  "https://github.com/projectfluent/fluent.js.git" \
  "${CORPUS_DIR}/fluent-fixtures/fluent-js" \
  "fluent-syntax/test/fixtures_structure"

sparse_clone \
  "https://github.com/projectfluent/fluent-rs.git" \
  "${CORPUS_DIR}/fluent-fixtures/fluent-rs" \
  "fluent-syntax/tests/fixtures"

# ---------------------------------------------------------------------------
# 6. Real-World Multi-Format Corpora
# ---------------------------------------------------------------------------
log "=== Step 6: Mozilla Firefox .ftl corpus (12 locales) ==="

sparse_clone \
  "https://github.com/mozilla-l10n/firefox-l10n.git" \
  "${CORPUS_DIR}/mozilla-ftl" \
  de fr es-ES pl ru ar ja zh-CN uk cs he vi

log "=== Step 7: GNOME GTK, GIMP & Git .po corpus ==="

mkdir -p "${CORPUS_DIR}/gettext-po"
sparse_clone "https://github.com/GNOME/gtk.git"  "${CORPUS_DIR}/gettext-po/gtk"  "po"
sparse_clone "https://github.com/GNOME/gimp.git" "${CORPUS_DIR}/gettext-po/gimp" "po"
sparse_clone "https://github.com/git/git.git"    "${CORPUS_DIR}/gettext-po/git"  "po"

log "=== Step 8: Android strings.xml corpus (Thunderbird + AntennaPod) ==="

mkdir -p "${CORPUS_DIR}/android-xml"
sparse_clone \
  "https://github.com/thunderbird/thunderbird-android.git" \
  "${CORPUS_DIR}/android-xml/thunderbird" \
  "legacy/ui/legacy/src/main/res"

sparse_clone \
  "https://github.com/AntennaPod/AntennaPod.git" \
  "${CORPUS_DIR}/android-xml/antennapod" \
  "ui/i18n/src/main/res"

log "=== Step 9: OPUS Parallel TMX corpora (GNOME, KDE4, Ubuntu, Tatoeba JA/AR) ==="

OPUS_DIR="${CORPUS_DIR}/opus-tmx"
mkdir -p "${OPUS_DIR}"

fetch_opus_tmx() {
  local name="$1"
  local url="$2"
  local required="${3:-yes}"
  local gz="${OPUS_DIR}/${name}.tmx.gz"
  local tmx="${OPUS_DIR}/${name}.tmx"

  if [[ -s "${tmx}" ]]; then
    log "Already unpacked: ${tmx}"
    return 0
  fi

  if download_file "${url}" "${gz}"; then
    log "Decompressing ${gz} -> ${tmx}"
    gzip -dc "${gz}" > "${tmx}.tmp"
    mv "${tmx}.tmp" "${tmx}"
  else
    if [[ "${required}" == "yes" ]]; then
      log "ERROR: Failed to fetch required OPUS corpus ${url}"
      return 1
    else
      log "WARN: Optional OPUS corpus unavailable: ${url}"
      rm -f "${gz}" "${gz}.part"
    fi
  fi
}

fetch_opus_tmx "gnome-en-fr"  "https://object.pouta.csc.fi/OPUS-GNOME/v1/tmx/en-fr.tmx.gz" yes
fetch_opus_tmx "gnome-de-en"  "https://object.pouta.csc.fi/OPUS-GNOME/v1/tmx/de-en.tmx.gz" yes
fetch_opus_tmx "gnome-en-es"  "https://object.pouta.csc.fi/OPUS-GNOME/v1/tmx/en-es.tmx.gz" yes
fetch_opus_tmx "kde4-en-fr"   "https://object.pouta.csc.fi/OPUS-KDE4/v2/tmx/en-fr.tmx.gz"  yes
fetch_opus_tmx "kde4-de-en"   "https://object.pouta.csc.fi/OPUS-KDE4/v2/tmx/de-en.tmx.gz"  yes
fetch_opus_tmx "ubuntu-en-fr" "https://object.pouta.csc.fi/OPUS-Ubuntu/v14.10/tmx/en-fr.tmx.gz" yes

# Optional multilingual JA/AR OPUS corpora for SRX multilingual paragraph benchmark
fetch_opus_tmx "tatoeba-en-ja" "https://object.pouta.csc.fi/OPUS-Tatoeba/v2023-04-12/tmx/en-ja.tmx.gz" no
fetch_opus_tmx "tatoeba-ar-en" "https://object.pouta.csc.fi/OPUS-Tatoeba/v2023-04-12/tmx/ar-en.tmx.gz" no

# ---------------------------------------------------------------------------
# Summary verification
# ---------------------------------------------------------------------------
log "=== Verification Summary ==="
printf 'Schemas (XSD/SCH/DTD/RNG): %d\n' "$(find "${SCHEMAS_DIR}" -maxdepth 2 -type f \( -name '*.xsd' -o -name '*.sch' -o -name '*.dtd' -o -name '*.rng' \) | wc -l)"
printf 'Okapi JARs: %d\n' "$(find "${OKAPI_DIR}/lib" -maxdepth 1 -name '*.jar' | wc -l)"
printf 'XLIFF2 suite (.xlf): %d\n' "$(find "${CORPUS_DIR}/xliff2-suite" -type f -name '*.xlf' | wc -l)"
printf 'Fluent fixtures (.ftl): %d\n' "$(find "${CORPUS_DIR}/fluent-fixtures" -type f -name '*.ftl' | wc -l)"
printf 'Mozilla FTL files: %d\n' "$(find "${CORPUS_DIR}/mozilla-ftl" -type f -name '*.ftl' | wc -l)"
printf 'Gettext PO files: %d\n' "$(find "${CORPUS_DIR}/gettext-po" -type f -name '*.po' | wc -l)"
printf 'Android strings.xml files: %d\n' "$(find "${CORPUS_DIR}/android-xml" -type f -name 'strings.xml' | wc -l)"
printf 'OPUS TMX files: %d\n' "$(find "${OPUS_DIR}" -maxdepth 1 -type f -name '*.tmx' | wc -l)"
log "All corpora and judge tools fetched successfully."
