import { RELEASES_LATEST_URL, RELEASE_VERSION } from "../lib/releases";
import type { AppRoute, NavigateOptions } from "../lib/router";

interface SeoPageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
}

export function XliffEditorPage({ onNavigate }: SeoPageProps) {
  return (
    <>
      <section className="hero-section">
        <div className="container">
          <div className="eyebrow">FREE BROWSER XLIFF 2.1 &amp; 1.2 EDITOR · 100% LOCAL WEBASSEMBLY</div>
          <h1 className="hero-h1">
            Edit and validate OASIS XLIFF 2.1, 2.0, and 1.2 files locally in your browser
          </h1>
          <p className="hero-copy" style={{ maxWidth: 820 }}>
            Open XLIFF, Trados SDLXLIFF, and memoQ MQXLIFF files directly inside your browser tab
            with zero server uploads. Inspect inline tags, run 44 automated LQA rules, and export
            lossless native files with original XML skeletons preserved.
          </p>

          <div className="hero-cta-row">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/studio", { query: { sample: "xliff" } })}
            >
              Open XLIFF Editor Free
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/studio", { query: { sample: "sdlxliff" } })}
            >
              Try Seeded Trados .sdlxliff
            </button>
            <a
              href={RELEASES_LATEST_URL}
              className="btn btn-ghost"
              target="_blank"
              rel="noopener noreferrer"
            >
              Download Signed {RELEASE_VERSION} CLI
            </a>
          </div>

          <div className="proof-strip" style={{ marginTop: 22, marginBottom: 0 }}>
            <div className="proof-cell">
              <div className="proof-val">51 / 51</div>
              <div className="proof-label">OASIS XLIFF 2.1 valid files passed</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">157 / 157</div>
              <div className="proof-label">Malformed OASIS XLIFF files rejected</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">44 rules</div>
              <div className="proof-label">Live inline tag, ICU &amp; TBX LQA checks</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">5.61×</div>
              <div className="proof-label">Faster extract &amp; export than Okapi tikal</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">3.64M</div>
              <div className="proof-label">Clean parser fuzz runs across codecs</div>
            </div>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§01 / Capabilities</span>
            <div>
              <h2 className="section-title">What Bifolio verifies on every XLIFF segment</h2>
              <p className="section-lead">
                Both the free Browser Studio and the Pro CLI run the exact same Rust XLIFF codec so
                what validates on your laptop matches what passes in automated GitHub checks.
              </p>
            </div>
          </div>

          <div className="ledger-grid">
            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>OASIS XLIFF 2.1, 2.0 &amp; 1.2 Codecs</h3>
                <span className="ledger-metric">Skeleton preserved</span>
              </div>
              <p>
                Parses XLIFF 2.1, XLIFF 2.0, XLIFF 1.2, SDLXLIFF, and MQXLIFF while keeping inline
                codes, segment states, unit identifiers, and file metadata intact on export.
              </p>
              <div className="ledger-meta">
                51/51 OASIS valid corpus passed · 157/157 invalid corpus rejected
              </div>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Private Local Browser Execution</h3>
                <span className="ledger-metric">Zero uploads</span>
              </div>
              <p>
                Every file opened in Browser Studio is parsed in client-side WebAssembly memory.
                Confidential product strings and client packages remain strictly on your device.
              </p>
              <div className="ledger-meta">
                Up to 500 segments free in browser · Unlimited files in Pro CLI (£290/yr)
              </div>
            </article>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / FAQ</span>
            <div>
              <h2 className="section-title">XLIFF Editor &amp; Validator FAQ</h2>
            </div>
          </div>

          <div className="faq-list">
            <article className="faq-card">
              <h3>Are my XLIFF files uploaded to a server?</h3>
              <p>
                No. Bifolio Browser Studio runs compiled Rust WebAssembly inside your browser tab,
                so uploaded or pasted XLIFF files never leave your computer.
              </p>
            </article>
            <article className="faq-card">
              <h3>Which XLIFF versions and dialects are supported?</h3>
              <p>
                Bifolio supports OASIS XLIFF 2.1, XLIFF 2.0, XLIFF 1.2, RWS Trados .sdlxliff, and
                memoQ .mqxliff, plus extraction from 14 other localization formats.
              </p>
            </article>
            <article className="faq-card">
              <h3>What happens if my XLIFF file has more than 500 segments?</h3>
              <p>
                Free Browser Studio inspects the first 500 segments immediately. Pro Seat (£290/yr)
                unlocks unlimited file sizes, local SQLite TMX memory, and batch SARIF checks on
                macOS, Linux, and Windows.
              </p>
            </article>
            <article className="faq-card">
              <h3>Can I validate XLIFF files automatically on GitHub?</h3>
              <p>
                Yes. The Bifolio CLI emits SARIF 2.1.0 reports with deterministic exit codes so
                broken inline tags or ICU plurals stop a release before merge.
              </p>
            </article>
          </div>

          <div style={{ marginTop: 22, display: "flex", gap: 12, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/studio")}
            >
              Launch Free XLIFF Studio
            </button>
            <button
              type="button"
              className="btn btn-ink"
              onClick={() => onNavigate("/", { hash: "pricing" })}
            >
              See Annual Pricing (£290/yr)
            </button>
          </div>
        </div>
      </section>
    </>
  );
}

export function VsTradosPage({ onNavigate }: SeoPageProps) {
  return (
    <>
      <section className="hero-section">
        <div className="container">
          <div className="eyebrow">NATIVE MACOS, LINUX &amp; WINDOWS ALTERNATIVE TO RWS TRADOS STUDIO</div>
          <h1 className="hero-h1">
            Open Trados .sdlxliff and TMX 1.4b files natively on macOS, Linux, and Windows
          </h1>
          <p className="hero-copy" style={{ maxWidth: 820 }}>
            Edit SDLXLIFF packages, preserve segment confirmation states and inline tags, search
            local SQLite translation memories at 4,935 lookups/sec, and pay £290/yr flat with no
            Windows virtual machine required.
          </p>

          <div className="hero-cta-row">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/studio", { query: { sample: "sdlxliff" } })}
            >
              Open Seeded .sdlxliff in Studio Free
            </button>
            <button
              type="button"
              className="btn btn-ink"
              onClick={() => onNavigate("/", { hash: "pricing" })}
            >
              See Pricing (£290/yr)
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
            <span className="folio-num">§01 / Comparison</span>
            <div>
              <h2 className="section-title">Bifolio vs RWS Trados Studio</h2>
              <p className="section-lead">
                Published pricing and platform capabilities compared side by side. Bifolio ships as
                a native CLI, local Web CAT server, and Browser WASM Studio across all three major
                operating systems.
              </p>
            </div>
          </div>

          <div className="table-wrap">
            <table className="editorial-table">
              <thead>
                <tr>
                  <th>Dimension</th>
                  <th>Bifolio</th>
                  <th>RWS Trados Studio</th>
                </tr>
              </thead>
              <tbody>
                <tr className="highlight-row">
                  <td>Annual Seat Price</td>
                  <td>£290/yr Pro · £990/yr Team (5-seat packs, up to 45 seats) · £3,900/yr Site (50 seats)</td>
                  <td>~$408/yr Freelance · ~$3,435+ Professional (trados.com)</td>
                </tr>
                <tr>
                  <td>Operating Systems</td>
                  <td>Native macOS (Apple Silicon &amp; Intel), Linux, Windows, Browser WASM</td>
                  <td>Windows-only desktop application (Parallels/VM required on Mac)</td>
                </tr>
                <tr>
                  <td>SDLXLIFF Round-Trip</td>
                  <td>Imports SDL segment states, match %, locked flags &amp; exports clean packages</td>
                  <td>Native .sdlxliff authoring</td>
                </tr>
                <tr>
                  <td>Translation Memory</td>
                  <td>Local SQLite WAL + TMX 1.4b (4,935 lookups/sec on 105k segments)</td>
                  <td>Local SDLTM desktop database</td>
                </tr>
                <tr>
                  <td>ICU MessageFormat &amp; Fluent</td>
                  <td>100.0% CLDR 49 (12,280 tests) &amp; 98/98 Fluent fixtures built in</td>
                  <td>Requires third-party plugins or custom regex filters</td>
                </tr>
                <tr>
                  <td>Offline Licensing &amp; Refund</td>
                  <td>Offline Ed25519 key · 14-day full refund · zero telemetry</td>
                  <td>Online activation server</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / Migration</span>
            <div>
              <h2 className="section-title">Migrate a Trados project in three commands</h2>
            </div>
          </div>

          <div className="prose-article">
            <pre className="code-block">{`# 1. Import an existing Trados .sdlxliff file into Bifolio XLIFF 2.1
bifolio migrate-import legacy/release-guide.sdlxliff -o migrated/release-guide.xlf --json

# 2. Import your TMX 1.4b memory export into a local SQLite WAL file
bifolio tm-import --db project.tm.sqlite exports/agency-en-de.tmx --json

# 3. Run all 44 LQA checks with your TBX v3 termbase before delivery
bifolio lqa migrated/release-guide.xlf --glossary termbase.tbx --sarif report.sarif --json`}</pre>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§03 / FAQ</span>
            <div>
              <h2 className="section-title">Trados Migration FAQ</h2>
            </div>
          </div>

          <div className="faq-list">
            <article className="faq-card">
              <h3>Can I open .sdlxliff files on Apple Silicon Mac without Parallels?</h3>
              <p>
                Yes. Bifolio ships notarised Apple Silicon (arm64) and Intel macOS binaries plus a
                local Browser Studio that opens .sdlxliff files immediately in Chrome, Safari, or
                Firefox.
              </p>
            </article>
            <article className="faq-card">
              <h3>Does Bifolio keep SDL confirmation states and inline tags?</h3>
              <p>
                Yes. Draft, Translated, and ApprovedTranslation states, match percentages, locked
                segment flags, and inline tag structures are read directly from SDLXLIFF metadata.
              </p>
            </article>
            <article className="faq-card">
              <h3>How do I bring my existing SDLTM translation memories?</h3>
              <p>
                Export your memory as standard TMX 1.4b and run bifolio tm-import to index 100k+
                segments into a portable SQLite WAL file on your local disk.
              </p>
            </article>
            <article className="faq-card">
              <h3>Is there a risk-free way to test on my own files?</h3>
              <p>
                Test your own .sdlxliff file free in Browser Studio right now with zero server
                uploads, and every paid annual licence carries a 14-day full refund guarantee.
              </p>
            </article>
          </div>
        </div>
      </section>
    </>
  );
}

export function VsLokaliseCrowdinPage({ onNavigate }: SeoPageProps) {
  return (
    <>
      <section className="hero-section">
        <div className="container">
          <div className="eyebrow">FLAT-RATE LOCALIZATION PLATFORM · ZERO PER-WORD LIMITS</div>
          <h1 className="hero-h1">
            Replace per-word cloud localization fees with flat annual seat licensing
          </h1>
          <p className="hero-copy" style={{ maxWidth: 820 }}>
            Stop paying monthly bills that multiply every time you add a target locale. Run local
            SQLite translation memory, a private Web CAT server on your own machine or cloud, and
            GitHub Actions SARIF checks across unlimited words for £290/yr Pro or £990/yr Team.
          </p>

          <div className="hero-cta-row">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/", { hash: "pricing" })}
            >
              See Flat Annual Pricing (£290/yr)
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/studio")}
            >
              Test Your Files Free in Studio
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/compare")}
            >
              Full Feature Matrix
            </button>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§01 / Annual Cost</span>
            <div>
              <h2 className="section-title">Published annual cost vs cloud TMS platforms</h2>
              <p className="section-lead">
                Cloud TMS plans scale with hosted keys, processed words, or target locale counts.
                Bifolio charges a flat annual seat fee with unlimited words and unlimited locales.
              </p>
            </div>
          </div>

          <div className="table-wrap">
            <table className="editorial-table">
              <thead>
                <tr>
                  <th>Platform</th>
                  <th>Published Cost</th>
                  <th>Word &amp; Locale Metering</th>
                  <th>Where Your Files Live</th>
                </tr>
              </thead>
              <tbody>
                <tr className="highlight-row">
                  <td>Bifolio</td>
                  <td>£290/yr Pro · £990/yr Team (5-seat packs, up to 45 seats) · £3,900/yr Site (50 seats)</td>
                  <td>Unlimited words, unlimited keys, unlimited locales</td>
                  <td>Your disk, your git tree, or your own server</td>
                </tr>
                <tr>
                  <td>Lokalise</td>
                  <td>$144–$1,049/mo ($1,728–$12,588/yr)</td>
                  <td>Metered processed words, manager seats, AI credits</td>
                  <td>Vendor cloud (lokalise.com/pricing)</td>
                </tr>
                <tr>
                  <td>Crowdin</td>
                  <td>$75–$450/mo ($900–$5,400/yr)</td>
                  <td>Hosted words (source words × target locales)</td>
                  <td>Vendor cloud (crowdin.com/pricing)</td>
                </tr>
                <tr>
                  <td>Phrase TMS</td>
                  <td>$1,245/mo Team (~$14,940/yr)</td>
                  <td>~2.5M processed words/yr cap and tier gates</td>
                  <td>Vendor cloud (phrase.com/pricing)</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / FAQ</span>
            <div>
              <h2 className="section-title">Moving off Lokalise, Crowdin, or Phrase FAQ</h2>
            </div>
          </div>

          <div className="faq-list">
            <article className="faq-card">
              <h3>How do teams collaborate without a vendor cloud?</h3>
              <p>
                Team (£990/yr per 5-seat pack, scaling up to 45 seats at checkout) and Site
                (£3,900/yr for 50 seats) include a single-binary Web CAT and TMS server with shared
                SQLite WAL translation memory, TBX glossaries, and HTML/TSV bilingual review packs
                for external linguists.
              </p>
            </article>
            <article className="faq-card">
              <h3>Can we import Lokalise JSON and Crowdin bundles?</h3>
              <p>
                Yes. Bifolio reads Lokalise JSON exports (including plurals and context notes) and
                Crowdin crowdin.yml project files alongside XLIFF, Gettext PO, Fluent, Android XML,
                and Apple Strings.
              </p>
            </article>
            <article className="faq-card">
              <h3>How does automated quality gating work with GitHub?</h3>
              <p>
                Run bifolio lqa --sarif in GitHub Actions to flag broken ICU plurals, dropped
                placeholders, missing inline tags, and forbidden glossary terms in 32.1 ms per file.
              </p>
            </article>
            <article className="faq-card">
              <h3>Are there hidden overage fees when adding new languages?</h3>
              <p>
                No. Every Bifolio paid tier includes unlimited words, unlimited string keys, and
                unlimited target locales under a single flat annual fee.
              </p>
            </article>
          </div>
        </div>
      </section>
    </>
  );
}

export function IcuPluralCheckerPage({ onNavigate }: SeoPageProps) {
  return (
    <>
      <section className="hero-section">
        <div className="container">
          <div className="eyebrow">ICU MESSAGEFORMAT 1 &amp; 2 + UNICODE CLDR 49 VALIDATOR</div>
          <h1 className="hero-h1">
            Validate ICU MessageFormat plurals and CLDR 49 locale rules locally
          </h1>
          <p className="hero-copy" style={{ maxWidth: 820 }}>
            Inspect ICU MessageFormat 1 and 2 syntax, test exact Unicode CLDR 49 cardinal and
            ordinal plural categories across 334 locale groups, and verify Mozilla Fluent .ftl
            resources with zero server uploads.
          </p>

          <div className="hero-cta-row">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/studio", { query: { tab: "icu" } })}
            >
              Open ICU &amp; CLDR 49 Sandbox Free
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/studio", { query: { tab: "fluent" } })}
            >
              Open Fluent .ftl Inspector
            </button>
            <a
              href={RELEASES_LATEST_URL}
              className="btn btn-ghost"
              target="_blank"
              rel="noopener noreferrer"
            >
              Download Signed {RELEASE_VERSION} CLI
            </a>
          </div>

          <div className="proof-strip" style={{ marginTop: 22, marginBottom: 0 }}>
            <div className="proof-cell">
              <div className="proof-val">12,280 / 12,280</div>
              <div className="proof-label">Unicode CLDR 49.0.0 plural tests passed</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">545 / 545</div>
              <div className="proof-label">FormatJS ICU parser parity checks</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">98 / 98</div>
              <div className="proof-label">Official Mozilla Fluent fixtures</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">334</div>
              <div className="proof-label">CLDR locale groups (cardinal &amp; ordinal)</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">0.37 s</div>
              <div className="proof-label">Full local verification run time</div>
            </div>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§01 / CLI Examples</span>
            <div>
              <h2 className="section-title">Run ICU and CLDR 49 checks from your terminal</h2>
            </div>
          </div>

          <div className="prose-article">
            <pre className="code-block">{`# Parse ICU MessageFormat 1 or 2 syntax and extract placeholder spans
echo '{count, plural, one {# file} other {# files}}' | bifolio icu-parse --stdin --json

# Check exact CLDR 49 plural categories for Polish, Arabic, Russian, or French compact forms
echo '["0", "1", "1.0", "2", "5", "21"]' | bifolio icu-plural --locale pl --kind cardinal --stdin --json

# Gate entire translation directories against missing plural branches and dropped placeholders
bifolio lqa locales/ --sarif reports/icu-lqa.sarif --json`}</pre>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / FAQ</span>
            <div>
              <h2 className="section-title">ICU &amp; CLDR 49 Validator FAQ</h2>
            </div>
          </div>

          <div className="faq-list">
            <article className="faq-card">
              <h3>Which Unicode CLDR version does Bifolio use?</h3>
              <p>
                Bifolio implements Unicode CLDR 49.0.0 cardinal and ordinal plural rules across 334
                locale groups, verified at 100.0% accuracy across all 12,280 official CLDR test
                cases including decimal and compact exponent operands.
              </p>
            </article>
            <article className="faq-card">
              <h3>Does it catch missing Polish, Arabic, or Russian plural branches?</h3>
              <p>
                Yes. Automated LQA rule LQA-ICU-002 checks that every target ICU plural block
                supplies all required CLDR 49 categories for the target locale (such as zero, one,
                two, few, many, and other in Arabic).
              </p>
            </article>
            <article className="faq-card">
              <h3>Does Bifolio support both ICU MessageFormat 1 and MessageFormat 2?</h3>
              <p>
                Yes. The parser validates both ICU MessageFormat 1 (FormatJS compatible, 545/545
                agreement) and MessageFormat 2 syntax, alongside Mozilla Fluent 1.0 (.ftl).
              </p>
            </article>
            <article className="faq-card">
              <h3>Can I run ICU checks locally without sending strings to a cloud tool?</h3>
              <p>
                Yes. Use the free Browser Studio ICU Sandbox locally in WebAssembly or install the
                signed macOS, Linux, and Windows CLI binary.
              </p>
            </article>
          </div>

          <div style={{ marginTop: 22, display: "flex", gap: 12, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => onNavigate("/studio", { query: { tab: "icu" } })}
            >
              Try ICU &amp; CLDR 49 Sandbox Now
            </button>
            <button
              type="button"
              className="btn btn-ink"
              onClick={() => onNavigate("/", { hash: "pricing" })}
            >
              See Pro CLI Pricing (£290/yr)
            </button>
          </div>
        </div>
      </section>
    </>
  );
}
