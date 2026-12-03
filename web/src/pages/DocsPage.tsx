import type { AppRoute } from "../lib/router";

interface DocsPageProps {
  onNavigate: (route: AppRoute) => void;
}

export function DocsPage({ onNavigate }: DocsPageProps) {
  return (
    <>
      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§01 / Quickstart</span>
            <div>
              <h1 className="section-title">Command-line quickstart and verification guide</h1>
              <p className="section-lead">
                Every command below runs locally with deterministic JSON or SARIF 2.1.0 output.
                Exit code 0 indicates success, exit code 1 indicates malformed input, and exit code
                2 indicates a quality gate or licence verification failure.
              </p>
            </div>
          </div>

          <div className="prose-article">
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

# Query ranked exact (101%/100%) and fuzzy matches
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
                  <th>Verified Score</th>
                  <th>Reproduction Command</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>ICU, CLDR 49 &amp; Fluent</td>
                  <td>Unicode CLDR 49.0.0 (12,280 vectors), FormatJS (545 cases), Fluent (98 fixtures)</td>
                  <td>100.0% across all 4 metrics (0.37 s)</td>
                  <td><code>python3 bench/judge_icu.py --full</code></td>
                </tr>
                <tr>
                  <td>LISA SRX 2.0</td>
                  <td>OpenXLIFF srx20.xsd + Okapi Framework v1.48.0 (2,574 multilingual paragraphs)</td>
                  <td>99.903% F1 · 28.67× Okapi speed</td>
                  <td><code>python3 bench/judge_srx.py --full</code></td>
                </tr>
                <tr>
                  <td>Translation Memory</td>
                  <td>OpenXLIFF tmx14.dtd + exact Levenshtein oracle on 105,000 OPUS TUs</td>
                  <td>99.54% Recall@5 · r = 0.9991 · 5,028/s</td>
                  <td><code>python3 bench/judge_tm.py --full</code></td>
                </tr>
                <tr>
                  <td>Automated LQA</td>
                  <td>1,322 labeled clean and defect-injected cases + SARIF 2.1.0 validator</td>
                  <td>100.0% precision · 100.0% critical recall (32.1 ms)</td>
                  <td><code>python3 bench/judge_lqa.py --full</code></td>
                </tr>
              </tbody>
            </table>
          </div>

          <div className="prose-article">
            <pre className="code-block">{`# 1. Build the release binary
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
