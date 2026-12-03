import {
  GITHUB_REPO_URL,
  RELEASE_DOWNLOADS,
  RELEASE_TAG_URL,
  RELEASE_VERSION,
  SHA256SUMS_URL,
} from "../lib/releases";
import type { AppRoute, NavigateOptions } from "../lib/router";

interface DocsPageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
}

export function DocsPage({ onNavigate }: DocsPageProps) {
  return (
    <>
      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§01 / Downloads</span>
            <div>
              <h1 className="section-title">
                Signed {RELEASE_VERSION} downloads and command-line quickstart
              </h1>
              <p className="section-lead">
                Download notarised macOS, signed Windows, or static Linux binaries directly from
                GitHub Releases, or install the VS Code extension. Every command runs locally with
                deterministic JSON or SARIF 2.1.0 output.
              </p>
            </div>
          </div>

          <div className="download-grid" data-testid="docs-download-grid">
            {RELEASE_DOWNLOADS.map((item) => (
              <a
                key={item.id}
                href={item.url}
                className="download-card"
                target="_blank"
                rel="noopener noreferrer"
              >
                <span className="download-card-title">{item.label}</span>
                <span className="download-card-meta">{item.platform}</span>
                <span className="download-card-file">{item.filename}</span>
              </a>
            ))}
          </div>

          <div style={{ display: "flex", gap: 14, flexWrap: "wrap", marginBottom: 24, fontSize: "0.88rem" }}>
            <a href={RELEASE_TAG_URL} target="_blank" rel="noopener noreferrer">
              View Release {RELEASE_VERSION} on GitHub →
            </a>
            <a href={SHA256SUMS_URL} target="_blank" rel="noopener noreferrer">
              Download SHA256SUMS.txt →
            </a>
            <a href={GITHUB_REPO_URL} target="_blank" rel="noopener noreferrer">
              Browse Source on GitHub →
            </a>
          </div>

          <div className="prose-article">
            <h2>Quick install on macOS, Linux, or Windows</h2>
            <pre className="code-block">{`# macOS (Apple Silicon)
curl -fL https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-aarch64-apple-darwin.tar.gz | tar -xz
sudo mv bifolio /usr/local/bin/ && bifolio --version

# Linux (x64 static musl binary)
curl -fL https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-x86_64-unknown-linux-musl.tar.gz | tar -xz
sudo mv bifolio /usr/local/bin/ && bifolio --version

# Windows (PowerShell)
Invoke-WebRequest -Uri https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-x86_64-pc-windows-msvc.zip -OutFile bifolio.zip
Expand-Archive bifolio.zip -DestinationPath .\\bifolio-bin
.\\bifolio-bin\\bifolio.exe --version`}</pre>

            <h2>1. Inspect, extract, and reconstruct localization files</h2>
            <pre className="code-block">{`# Inspect any of 19 supported formats and emit structured Document IR JSON
bifolio inspect locales/de/checkout-flow.xlf --json

# Extract GNU Gettext PO, Mozilla Fluent, or Android XML into OASIS XLIFF 2.1
bifolio extract po/de.po -o build/de.xlf --source-locale en --target-locale de --json

# Reconstruct the native target file with original comments and skeleton preserved
bifolio reconstruct build/de.xlf -o po/de.reconstructed.po --json

# Verify lossless round-trip on a file
bifolio roundtrip strings.xml -o strings.roundtrip.xml --json`}</pre>

            <h2>2. Automated LQA, SARIF 2.1.0, and TBX glossary checks</h2>
            <pre className="code-block">{`# Run all 44 deterministic LQA rules with an ISO 30042 TBX v3 termbase
bifolio lqa locales/de/checkout-flow.xlf \\
  --glossary termbase.tbx \\
  --sarif reports/bifolio-lqa.sarif \\
  --json

# Inspect ICU MessageFormat 1 or 2 syntax and extract placeholders
echo '{count, plural, one {# file} other {# files}}' | bifolio icu-parse --stdin --json

# Evaluate CLDR 49 cardinal or ordinal plural rules for any locale
echo '["0", "1", "1.0", "2", "5", "21"]' | bifolio icu-plural --locale pl --kind cardinal --stdin --json

# Parse Mozilla Fluent 1.0 resources and list messages, terms, and diagnostics
bifolio ftl-parse locales/en/firefox-sync.ftl --json`}</pre>

            <h2>3. LISA SRX 2.0 segmentation and SQLite Translation Memory</h2>
            <pre className="code-block">{`# Export the built-in LISA SRX 2.0 ruleset (srx20.xsd validated)
bifolio srx-export -o rules/default.srx --json

# Segment text for a target BCP-47 locale
echo 'Dr. Smith exported 3.5 MB. The archive validated cleanly.' \\
  | bifolio segment --locale en-US --stdin --json

# Import a TMX 1.4b archive into a local SQLite WAL translation memory
bifolio tm-import --db project.tm.sqlite opus-en-de.tmx --json

# Look up ranked exact (101%/100%) and fuzzy matches
bifolio tm-query --db project.tm.sqlite --source-locale en --target-locale de \\
  --text "Open workspace and verify files" --min-score 70 --json

# Calculate weighted word-count leverage matrix for a document
bifolio tm-leverage --db project.tm.sqlite locales/de/checkout-flow.xlf --json`}</pre>

            <h2>4. Legacy package migration and offline licence activation</h2>
            <pre className="code-block">{`# Migrate RWS Trados .sdlxliff or memoQ .mqxliff packages into Bifolio XLIFF 2.1
bifolio migrate-import legacy/manual.sdlxliff -o migrated/manual.xlf --json
bifolio migrate-import legacy/app.mqxliff -o migrated/app.xlf --json

# Verify your offline Ed25519 licence key locally (zero network calls)
bifolio licence verify "$BIFOLIO_LICENCE_KEY" --json`}</pre>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / Benchmarks</span>
            <div>
              <h2 className="section-title">Reproduce every published benchmark locally</h2>
              <p className="section-lead">
                Bifolio makes zero regulatory compliance claims. Every accuracy and speed metric on
                this site is produced by headless local verification scripts against public
                specifications, external validators, and open-source corpora.
              </p>
            </div>
          </div>

          <div className="table-wrap" style={{ marginBottom: 20 }}>
            <table className="editorial-table">
              <thead>
                <tr>
                  <th>Engine</th>
                  <th>Independent Oracle / Corpus</th>
                  <th>Verified Score ({RELEASE_VERSION})</th>
                  <th>Reproduction Command</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>ICU, CLDR 49 &amp; Fluent</td>
                  <td>Unicode CLDR 49.0.0 (12,280 tests), FormatJS (545 cases), Fluent (98 fixtures)</td>
                  <td>100.0% across all 4 metrics (0.37 s)</td>
                  <td><code>python3 bench/judge_icu.py --full</code></td>
                </tr>
                <tr>
                  <td>LISA SRX 2.0</td>
                  <td>OpenXLIFF srx20.xsd + Okapi Framework v1.48.0 (2,574 multilingual paragraphs)</td>
                  <td>99.903% F1 · 26.23× Okapi speed</td>
                  <td><code>python3 bench/judge_srx.py --full</code></td>
                </tr>
                <tr>
                  <td>Translation Memory</td>
                  <td>OpenXLIFF tmx14.dtd + exact Levenshtein oracle on 105,000 segments</td>
                  <td>99.54% Recall@5 · r = 0.9991 · 4,935/s</td>
                  <td><code>python3 bench/judge_tm.py --full</code></td>
                </tr>
                <tr>
                  <td>Extract &amp; Reconstruct</td>
                  <td>OASIS XLIFF 2.1 XSD (51/51 valid, 157/157 invalid) + Okapi tikal comparison</td>
                  <td>5.61× faster than Okapi tikal · 59.49M clean fuzz runs (8 CPU-h)</td>
                  <td><code>python3 bench/judge_formats.py --full</code></td>
                </tr>
                <tr>
                  <td>Automated LQA</td>
                  <td>1,322 labeled clean and defect-injected cases + SARIF 2.1.0 validator</td>
                  <td>44 rules · 100.0% precision · 100.0% critical recall (32.1 ms)</td>
                  <td><code>python3 bench/judge_lqa.py --full</code></td>
                </tr>
              </tbody>
            </table>
          </div>

          <div className="prose-article">
            <pre className="code-block">{`# 1. Build from source (or use the signed 0.3.0 binary above)
cargo build --release --bin bifolio

# 2. Download public corpora and external validators (Mozilla FTL, GNOME PO, Android XML, OPUS TMX, Okapi)
bash bench/fetch_corpus.sh

# 3. Run the complete scoreboard against the release binary
python3 bench/scoreboard --bin target/release/bifolio --full`}</pre>

            <div style={{ display: "flex", gap: 12, flexWrap: "wrap", marginTop: 8 }}>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => onNavigate("/studio")}
              >
                Try the Compiled WASM Engine in Browser
              </button>
              <button
                type="button"
                className="btn btn-ink"
                onClick={() => onNavigate("/", { hash: "pricing" })}
              >
                See Annual Pricing (£290/yr)
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => onNavigate("/compare")}
              >
                View Incumbent Comparison
              </button>
            </div>
          </div>
        </div>
      </section>
    </>
  );
}
