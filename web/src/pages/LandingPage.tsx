import { HeroMiniWorkbench } from "../components/HeroMiniWorkbench";
import { PricingSection } from "../components/PricingSection";
import { GITHUB_REPO_URL, RELEASES_LATEST_URL, RELEASE_VERSION } from "../lib/releases";
import type { AppRoute, NavigateOptions } from "../lib/router";

interface LandingPageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
  onOpenResendModal: () => void;
}

export function LandingPage({ onNavigate, onOpenResendModal }: LandingPageProps) {
  return (
    <>
      <section className="hero-section">
        <div className="container hero-grid">
          <div>
            <div className="eyebrow">LOCAL-FIRST CAT, TM &amp; LQA FOR MACOS, LINUX &amp; WINDOWS</div>
            <h1 className="hero-h1">
              Ship clean translations on any OS with flat annual pricing
            </h1>
            <p className="hero-copy">
              Edit XLIFF 2.1, PO, Fluent, Android XML, and Trados SDLXLIFF locally, catch broken
              ICU plurals and tags before release, and pay £290/yr per seat for unlimited words.
            </p>

            <div className="hero-cta-row">
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => onNavigate("/studio")}
              >
                Test Your Own File Free
              </button>
              <a
                href={RELEASES_LATEST_URL}
                className="btn btn-ghost"
                target="_blank"
                rel="noopener noreferrer"
              >
                Download {RELEASE_VERSION}
              </a>
            </div>

            <div className="hero-subcta-row">
              <a href="#pricing" className="hero-subcta-link">
                See Pricing (£290/yr)
              </a>
              <span>Runs locally in WebAssembly — files stay on your device.</span>
            </div>

            <div className="hero-ledger-strip" aria-label="Local privacy and delivery guarantees">
              <div className="hero-stat">
                <div className="hero-stat-val">100% local in browser</div>
                <div className="hero-stat-label">Files stay on your device</div>
              </div>
              <div className="hero-stat">
                <div className="hero-stat-val">Signed {RELEASE_VERSION} binaries</div>
                <div className="hero-stat-label">macOS notarised · Windows signed · Linux</div>
              </div>
              <div className="hero-stat">
                <div className="hero-stat-val">14-day full refund</div>
                <div className="hero-stat-label">Instant Stripe invoice · Offline key</div>
              </div>
            </div>
          </div>

          <HeroMiniWorkbench onOpenFullStudio={() => onNavigate("/studio")} />
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / Proof</span>
            <div>
              <h2 className="section-title">
                Catch release-breaking string bugs and migrate legacy packages locally
              </h2>
              <p className="section-lead">
                Bifolio ships as a native desktop app, a native CLI, a single-binary Web CAT &amp;
                Team TMS server you run on your own hardware, and a zero-install Browser WASM Studio
                sharing the exact same verified Rust core.
              </p>
            </div>
          </div>

          <div className="proof-strip" aria-label="Verified benchmark measurements">
            <div className="proof-cell">
              <div className="proof-val">100.0%</div>
              <div className="proof-label">ICU / CLDR 49 accuracy across 12,280 tests</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">4,935 / s</div>
              <div className="proof-label">TM lookups/sec on 105k segments</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">26.23×</div>
              <div className="proof-label">Faster SRX 2.0 than Okapi</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">5.61×</div>
              <div className="proof-label">Faster extract &amp; export than Okapi tikal</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">59.49M</div>
              <div className="proof-label">Clean parser fuzz runs (8 CPU-h) · 44 LQA rules</div>
            </div>
          </div>

          <div className="ledger-grid">
            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>19 Lossless Localization Formats</h3>
                <span className="ledger-metric">19 formats</span>
              </div>
              <p>
                Extract, edit, and reconstruct OASIS XLIFF 2.1/2.0/1.2, Trados SDLXLIFF, memoQ
                MQXLIFF, GNU Gettext PO/POT, Mozilla Fluent, Android XML, Apple Strings/XCStrings,
                JSON/ARB, YAML, Properties, TMX 1.4b, and TBX v3 with file skeletons intact.
              </p>
              <div className="ledger-meta">
                Validated against OASIS XLIFF 2.1 XSD (51/51 valid, 157/157 invalid rejected)
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>ICU MessageFormat &amp; CLDR 49</h3>
                <span className="ledger-metric">12,280 / 12,280 pass</span>
              </div>
              <p>
                Parse ICU MessageFormat 1 and 2 syntax, verify required CLDR 49 cardinal and
                ordinal plural categories across 334 locale groups, and catch dropped printf,
                Android, Apple, Mustache, and Fluent placeholders before shipping.
              </p>
              <div className="ledger-meta">
                100.0% CLDR 49 plural match · 545/545 FormatJS agreement · 98/98 Fluent fixtures
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Local SQLite Translation Memory</h3>
                <span className="ledger-metric">4,935 lookups/sec</span>
              </div>
              <p>
                Store hundreds of thousands of translation units in a local SQLite WAL file on your
                disk with fast fuzzy ranking, 101% in-context exact matching, and weighted
                word-count leverage reports.
              </p>
              <div className="ledger-meta">
                4,935 lookups/sec on 105,000 segments · 99.54% Recall@5 · TMX 1.4b DTD valid
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Automated 44-Rule LQA &amp; SARIF</h3>
                <span className="ledger-metric">44 rules · 32.1 ms</span>
              </div>
              <p>
                Catch missing inline tags, broken ICU plurals, dropped printf placeholders, number
                and punctuation mismatches, forbidden TBX glossary terms, and RTL bidi errors
                before strings reach release builds.
              </p>
              <div className="ledger-meta">
                100.0% precision (0 false positives on 1,322 cases) · SARIF 2.1.0 GitHub Actions
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>LISA SRX 2.0 Segmentation</h3>
                <span className="ledger-metric">26.23× faster</span>
              </div>
              <p>
                Split and merge multilingual paragraphs using standards-compliant LISA SRX 2.0 XML
                rulesets combined with Unicode UAX #29 sentence boundaries across English, German,
                French, Spanish, Japanese, Arabic, and custom rules.
              </p>
              <div className="ledger-meta">
                99.903% F1 at 26.23× Okapi speed across 2,574 paragraphs · SRX 2.0 XSD valid
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Offline Ed25519 Keys &amp; Package Migration</h3>
                <span className="ledger-metric">Zero phone-home</span>
              </div>
              <p>
                Activate Pro and Team seats with signed Ed25519 keys that verify completely offline.
                Export HTML and TSV bilingual review sheets, run 3-way bilingual merges, and migrate
                legacy Trados SDLXLIFF or memoQ MQXLIFF files cleanly.
              </p>
              <div className="ledger-meta">
                Works offline in air-gapped networks · GitHub Actions SARIF &amp; VS Code .vsix
              </div>
            </article>
          </div>

          <div className="proof-links">
            <a
              href="/docs/"
              onClick={(e) => {
                e.preventDefault();
                onNavigate("/docs");
              }}
            >
              Inspect local benchmark commands in Docs →
            </a>
            <a href={GITHUB_REPO_URL} target="_blank" rel="noopener noreferrer">
              Verify benchmarks &amp; source on GitHub →
            </a>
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
                  <th>Operating Systems &amp; Delivery</th>
                  <th>Metering Model</th>
                </tr>
              </thead>
              <tbody>
                <tr className="highlight-row">
                  <td>Bifolio</td>
                  <td>£290/yr Pro · £990/yr Team (5-seat packs, up to 45 seats) · £3,900/yr Site (50 seats)</td>
                  <td>Native Desktop App + CLI + private Team TMS + Browser WASM (macOS, Linux, Windows)</td>
                  <td>Flat annual seat licence, unlimited words and locales</td>
                </tr>
                <tr>
                  <td>RWS Trados Studio</td>
                  <td>~$408/yr Freelance · ~$3,435+ Professional</td>
                  <td>Windows-only desktop app</td>
                  <td>Per-seat subscription plus paid major upgrades</td>
                </tr>
                <tr>
                  <td>memoQ</td>
                  <td>€396 / $436/yr translator pro · TMS contact sales</td>
                  <td>Windows-only desktop app</td>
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

          <div style={{ marginTop: 16, display: "flex", gap: 10, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => onNavigate("/compare")}
            >
              Read Full Feature &amp; Migration Comparison
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => onNavigate("/vs-trados")}
            >
              Bifolio vs Trados Studio
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => onNavigate("/vs-lokalise-crowdin")}
            >
              Bifolio vs Lokalise &amp; Crowdin
            </button>
          </div>
        </div>
      </section>

      <PricingSection onNavigate={onNavigate} onOpenResendModal={onOpenResendModal} />
    </>
  );
}
