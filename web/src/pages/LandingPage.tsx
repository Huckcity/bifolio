import { HeroMiniWorkbench } from "../components/HeroMiniWorkbench";
import { PricingSection } from "../components/PricingSection";
import type { AppRoute } from "../lib/router";

interface LandingPageProps {
  onNavigate: (route: AppRoute) => void;
  onOpenResendModal: () => void;
}

export function LandingPage({ onNavigate, onOpenResendModal }: LandingPageProps) {
  return (
    <>
      <section className="hero-section">
        <div className="container hero-grid">
          <div>
            <div className="eyebrow">§01 · Native Rust + WebAssembly Localization Platform</div>
            <h1 className="hero-h1">
              Translation memory, ICU checks, and lossless XLIFF in one fast workbench
            </h1>
            <p className="hero-copy">
              Bifolio gives localization engineers and technical translators a native macOS, Linux,
              and Windows toolkit alongside a browser WebAssembly studio. Edit XLIFF 2.1, Gettext
              PO, Mozilla Fluent, and Android XML with deterministic quality checks and flat annual
              seat pricing.
            </p>

            <div className="hero-cta-row">
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => onNavigate("/studio")}
              >
                Open Browser WASM Studio
              </button>
              <a href="#pricing" className="btn btn-ghost">
                View Annual Pricing
              </a>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => onNavigate("/compare")}
              >
                Compare Incumbents
              </button>
            </div>

            <div className="hero-ledger-strip" aria-label="Measured engine benchmarks">
              <div className="hero-stat">
                <div className="hero-stat-val">100.0%</div>
                <div className="hero-stat-label">CLDR 49 &amp; FormatJS ICU vectors</div>
              </div>
              <div className="hero-stat">
                <div className="hero-stat-val">5,028 / s</div>
                <div className="hero-stat-label">TM lookups on 105k OPUS units</div>
              </div>
              <div className="hero-stat">
                <div className="hero-stat-val">28.67×</div>
                <div className="hero-stat-label">Faster SRX 2.0 than Okapi</div>
              </div>
            </div>
          </div>

          <HeroMiniWorkbench onOpenFullStudio={() => onNavigate("/studio")} />
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / Engines</span>
            <div>
              <h2 className="section-title">Six verified engines sharing one unified document model</h2>
              <p className="section-lead">
                Every parser, segmenter, translation memory index, and quality check runs in the
                exact same Rust core on desktop, server, and inside your browser tab.
              </p>
            </div>
          </div>

          <div className="ledger-grid">
            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Multi-Format Lossless Codecs</h3>
                <span className="ledger-metric">19 formats</span>
              </div>
              <p>
                Extract, edit, and reconstruct OASIS XLIFF 2.1/2.0/1.2, SDLXLIFF, MQXLIFF, GNU
                Gettext PO/POT, Mozilla Fluent, Android XML, Apple Strings/XCStrings, JSON/ARB,
                YAML, Properties, TMX 1.4b, and TBX v3 while preserving original file skeletons.
              </p>
              <div className="ledger-meta">
                Validated locally against OASIS XLIFF 2.1 XSD, GNU msgfmt, and @fluent/syntax
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>ICU MessageFormat &amp; CLDR 49</h3>
                <span className="ledger-metric">12,280 / 12,280 pass</span>
              </div>
              <p>
                Parse ICU MessageFormat 1 and 2 syntax, verify required CLDR 49 cardinal and
                ordinal plural categories across 334 locale groups, and extract printf, Android,
                Apple, Mustache, and Fluent placeholders with byte offsets.
              </p>
              <div className="ledger-meta">
                100.0% CLDR 49 plural match · 100.0% FormatJS agreement (545/545) · 98/98 Fluent
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>SQLite Fuzzy Translation Memory</h3>
                <span className="ledger-metric">99.54% Recall@5</span>
              </div>
              <p>
                Store hundreds of thousands of translation units in a local SQLite WAL database
                with trigram candidate indexing, Myers bit-parallel Levenshtein distance, 101%
                in-context exact matching, and weighted word-count leverage reports.
              </p>
              <div className="ledger-meta">
                5,028 lookups/sec on 105,000 OPUS units · Pearson r = 0.9991 · TMX 1.4b DTD valid
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Automated LQA &amp; SARIF 2.1.0</h3>
                <span className="ledger-metric">44 rules · 32.1 ms</span>
              </div>
              <p>
                Catch missing inline tags, broken ICU plurals, dropped printf placeholders, number
                and punctuation mismatches, forbidden TBX glossary terms, and RTL bidi errors
                before strings reach release builds.
              </p>
              <div className="ledger-meta">
                100.0% precision (0 false positives on 1,322 cases) · 100.0% critical recall
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>LISA SRX 2.0 Segmentation</h3>
                <span className="ledger-metric">99.903% F1</span>
              </div>
              <p>
                Split and merge multilingual paragraphs using standards-compliant LISA SRX 2.0 XML
                rulesets combined with Unicode UAX #29 sentence boundaries across English, German,
                French, Spanish, Japanese, Arabic, and custom rule files.
              </p>
              <div className="ledger-meta">
                28.67× faster than Okapi across 2,574 paragraphs · SRX 2.0 XSD validated
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Offline Ed25519 Licensing &amp; Sync</h3>
                <span className="ledger-metric">Zero phone-home</span>
              </div>
              <p>
                Activate Pro and Team installations with cryptographically signed Ed25519 licence
                tokens that verify offline. Generate HTML and TSV bilingual review sheets, run
                3-way bilingual merges, and migrate legacy SDLXLIFF or MQXLIFF packages.
              </p>
              <div className="ledger-meta">
                Works offline in air-gapped networks · GitHub Actions SARIF &amp; VS Code plugin
              </div>
            </article>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§03 / Cost</span>
            <div>
              <h2 className="section-title">Published pricing compared against legacy tools</h2>
              <p className="section-lead">
                Legacy desktop CAT suites require Windows virtual machines on macOS or Linux, while
                hosted TMS vendors charge monthly fees tied to hosted or processed word counts.
              </p>
            </div>
          </div>

          <div className="table-wrap">
            <table className="editorial-table">
              <thead>
                <tr>
                  <th>Platform</th>
                  <th>Published Pricing</th>
                  <th>Operating Systems</th>
                  <th>Metering Model</th>
                </tr>
              </thead>
              <tbody>
                <tr className="highlight-row">
                  <td>Bifolio</td>
                  <td>£290/yr Pro · £990/yr Team (5 seats) · £3,900/yr Site (50 seats)</td>
                  <td>macOS, Linux, Windows, WebAssembly</td>
                  <td>Flat annual seat licence, unlimited words and locales</td>
                </tr>
                <tr>
                  <td>RWS Trados Studio</td>
                  <td>~$408/yr Freelance · ~$3,435+ Professional</td>
                  <td>Windows desktop</td>
                  <td>Per-seat subscription plus paid major upgrades</td>
                </tr>
                <tr>
                  <td>memoQ</td>
                  <td>€396 / $436/yr translator pro · TMS contact sales</td>
                  <td>Windows desktop</td>
                  <td>Per-seat annual licence plus server quote</td>
                </tr>
                <tr>
                  <td>Phrase TMS</td>
                  <td>$1,245/mo Team (billed annually)</td>
                  <td>Cloud web app</td>
                  <td>Processed word caps (~2.5M/yr) and tier gates</td>
                </tr>
                <tr>
                  <td>Lokalise</td>
                  <td>$144–$1,049/mo across Explorer, Growth, Advanced</td>
                  <td>Cloud web app</td>
                  <td>Processed words, manager seats, and AI credits</td>
                </tr>
                <tr>
                  <td>Crowdin</td>
                  <td>$75–$450/mo across Pro and Team tiers</td>
                  <td>Cloud web app</td>
                  <td>Hosted words (source words × target locales)</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div style={{ marginTop: 16 }}>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => onNavigate("/compare")}
            >
              Read Full Feature &amp; Migration Comparison
            </button>
          </div>
        </div>
      </section>

      <PricingSection onNavigate={onNavigate} onOpenResendModal={onOpenResendModal} />
    </>
  );
}
