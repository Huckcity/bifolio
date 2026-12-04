import { RELEASES_LATEST_URL, RELEASE_VERSION } from "../lib/releases";
import type { AppRoute, NavigateOptions } from "../lib/router";

interface ComparePageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
}

export function ComparePage({ onNavigate }: ComparePageProps) {
  return (
    <>
      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§01 / Matrix</span>
            <div>
              <h1 className="section-title">Side-by-side comparison with localization incumbents</h1>
              <p className="section-lead">
                Every competitor price below reflects published vendor pricing pages. Every Bifolio
                accuracy and speed figure comes from local headless verification scripts runnable
                against public localization corpora.
              </p>
            </div>
          </div>

          <div className="table-wrap">
            <table className="editorial-table">
              <thead>
                <tr>
                  <th>Capability / Metric</th>
                  <th>Bifolio</th>
                  <th>RWS Trados Studio</th>
                  <th>memoQ</th>
                  <th>Phrase TMS</th>
                  <th>Lokalise</th>
                  <th>Crowdin</th>
                </tr>
              </thead>
              <tbody>
                <tr className="highlight-row">
                  <td>Published Annual Cost</td>
                  <td>£290/yr Pro · £990/yr Team (5-seat packs, up to 45 seats) · £3,900/yr Site (50 seats)</td>
                  <td>~$408/yr Freelance · ~$3,435+ Pro</td>
                  <td>€396 / $436/yr translator pro · Server quote</td>
                  <td>$1,245/mo Team (~$14,940/yr)</td>
                  <td>$144–$1,049/mo ($1,728–$12,588/yr)</td>
                  <td>$75–$450/mo ($900–$5,400/yr)</td>
                </tr>
                <tr>
                  <td>Word or Locale Metering</td>
                  <td>Unlimited words and target locales</td>
                  <td>Unlimited local words</td>
                  <td>Unlimited local words</td>
                  <td>~2.5M processed words/yr on Team</td>
                  <td>Metered processed words + AI credits</td>
                  <td>Hosted words (source × target locales)</td>
                </tr>
                <tr>
                  <td>Delivery &amp; OS Support</td>
                  <td>Native CLI + local Web CAT + Browser WASM (macOS, Linux, Windows)</td>
                  <td>Windows-only desktop app</td>
                  <td>Windows-only desktop app</td>
                  <td>Cloud web app</td>
                  <td>Cloud web app</td>
                  <td>Cloud web app</td>
                </tr>
                <tr>
                  <td>Offline Execution</td>
                  <td>Full offline CLI, SQLite TM, Ed25519 licence</td>
                  <td>Desktop offline</td>
                  <td>Desktop offline</td>
                  <td>Cloud required</td>
                  <td>Cloud required</td>
                  <td>Cloud required</td>
                </tr>
                <tr>
                  <td>ICU MessageFormat 1 &amp; 2 + CLDR 49</td>
                  <td>100.0% CLDR 49 (12,280/12,280) &amp; 100.0% FormatJS (545/545)</td>
                  <td>Plugin / limited MF2</td>
                  <td>Regex tag filters</td>
                  <td>Partial ICU checks</td>
                  <td>ICU editor support</td>
                  <td>ICU preview support</td>
                </tr>
                <tr>
                  <td>Mozilla Fluent (.ftl)</td>
                  <td>Native parser (98/98 official fixtures)</td>
                  <td>Third-party filter</td>
                  <td>Custom regex filter</td>
                  <td>Basic key extraction</td>
                  <td>Supported</td>
                  <td>Supported</td>
                </tr>
                <tr>
                  <td>Automated LQA + SARIF 2.1.0</td>
                  <td>44 rules, MQM &amp; SARIF 2.1.0 in 32.1 ms</td>
                  <td>QA Checker (desktop XML)</td>
                  <td>QA report (HTML/CSV)</td>
                  <td>Cloud LQA profiles</td>
                  <td>Web QA checks</td>
                  <td>Web QA checks</td>
                </tr>
                <tr>
                  <td>Local TM Fuzzy Speed</td>
                  <td>4,935 lookups/sec on 105k segments (99.54% R@5)</td>
                  <td>Local SDLTM desktop</td>
                  <td>Local TM desktop</td>
                  <td>Cloud network latency</td>
                  <td>Cloud network latency</td>
                  <td>Cloud network latency</td>
                </tr>
                <tr>
                  <td>SRX 2.0 &amp; Extract/Export Speed</td>
                  <td>99.903% F1 at 26.23× Okapi SRX · 5.61× faster than Okapi tikal</td>
                  <td>Custom rules</td>
                  <td>Custom rules</td>
                  <td>Server SRX</td>
                  <td>Sentence splitting</td>
                  <td>Sentence splitting</td>
                </tr>
                <tr>
                  <td>Parser Fuzz Hardening</td>
                  <td>3.64M clean fuzz runs across all parsers</td>
                  <td>Closed source</td>
                  <td>Closed source</td>
                  <td>Closed source</td>
                  <td>Closed source</td>
                  <td>Closed source</td>
                </tr>
                <tr>
                  <td>Official Pricing Source</td>
                  <td>Self-serve on this site</td>
                  <td>trados.com</td>
                  <td>memoq.com</td>
                  <td>phrase.com/pricing</td>
                  <td>lokalise.com/pricing</td>
                  <td>crowdin.com/pricing</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div style={{ marginTop: 18, display: "flex", gap: 10, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/", { hash: "pricing" })}
            >
              See Annual Pricing (£290/yr)
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/vs-trados")}
            >
              Bifolio vs Trados Studio
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/vs-lokalise-crowdin")}
            >
              Bifolio vs Lokalise &amp; Crowdin
            </button>
            <a
              href={RELEASES_LATEST_URL}
              className="btn btn-ghost"
              target="_blank"
              rel="noopener noreferrer"
            >
              Download Signed {RELEASE_VERSION}
            </a>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / Migration</span>
            <div>
              <h2 className="section-title">Bring existing agency packages and cloud exports</h2>
              <p className="section-lead">
                Keep your translation memories, terminology glossaries, segment confirmation states,
                and reviewer comments when moving projects into Bifolio.
              </p>
            </div>
          </div>

          <div className="ledger-grid">
            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>RWS Trados (.sdlxliff &amp; .tmx)</h3>
                <span className="ledger-metric">Full round-trip</span>
              </div>
              <p>
                Imports SDL segment definitions, confirmation states (Draft, Translated,
                ApprovedTranslation), match percentages, locked flags, and comment definitions into
                Bifolio while preserving skeleton structure for delivery back to Trados users.
              </p>
              <div className="ledger-meta">
                Formats: .sdlxliff, TMX 1.4b, TBX v3 ·{" "}
                <a
                  href="/studio/?sample=sdlxliff"
                  onClick={(e) => {
                    e.preventDefault();
                    onNavigate("/studio", { query: { sample: "sdlxliff" } });
                  }}
                >
                  Open seeded .sdlxliff in Studio
                </a>
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>memoQ (.mqxliff &amp; .tmx)</h3>
                <span className="ledger-metric">State preserved</span>
              </div>
              <p>
                Reads memoQ status attributes, fuzzy match percentages, locked segment markers,
                inline tags, and reviewer comments on macOS, Linux, or Windows with no virtual
                machine.
              </p>
              <div className="ledger-meta">Formats: .mqxliff, TMX 1.4b, TBX v3</div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Lokalise Key Exports</h3>
                <span className="ledger-metric">Plurals + notes</span>
              </div>
              <p>
                Converts Lokalise JSON exports including plural categories, screenshot context
                notes, and platform tags into structured Bifolio documents and a clean bifolio.toml
                project manifest.
              </p>
              <div className="ledger-meta">
                Formats: Lokalise JSON, XLIFF 1.2/2.1, Android XML, Apple Strings
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Crowdin Bundles &amp; crowdin.yml</h3>
                <span className="ledger-metric">Zero word caps</span>
              </div>
              <p>
                Reads Crowdin YAML project definitions alongside JSON, Gettext PO, Fluent, and
                XLIFF bundles so teams can move to flat annual seat pricing with unlimited locales.
              </p>
              <div className="ledger-meta">
                Formats: crowdin.yml, JSON/i18next, PO/POT, Fluent .ftl, XLIFF 2.1
              </div>
            </article>
          </div>

          <div style={{ marginTop: 22, display: "flex", gap: 12, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/studio")}
            >
              Test Your Own File in Browser Studio
            </button>
            <button
              type="button"
              className="btn btn-ink"
              onClick={() => onNavigate("/", { hash: "pricing" })}
            >
              View Annual Pricing (£290/yr)
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => onNavigate("/docs")}>
              View Downloads &amp; CLI Commands
            </button>
          </div>
        </div>
      </section>
    </>
  );
}
