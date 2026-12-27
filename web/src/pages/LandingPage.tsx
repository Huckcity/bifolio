import { HeroMiniWorkbench } from "../components/HeroMiniWorkbench";
import { PricingSection } from "../components/PricingSection";
import { DESKTOP_DOWNLOADS, GITHUB_REPO_URL } from "../lib/releases";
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
            <div className="eyebrow">TRANSLATION SOFTWARE FOR APPS AND WEBSITES</div>
            <h1 className="hero-h1">Translate your app’s text and catch mistakes before release</h1>
            <p className="hero-copy">
              Bifolio opens the text files that apps, websites and games are built from and shows the
              original beside the translation. It points out missing placeholders, wrong plurals and
              words your glossary doesn’t allow while you type.
            </p>

            <div className="hero-cta-row">
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => onNavigate("/studio")}
              >
                Open a file free
              </button>
              <a href="#download" className="btn btn-ghost">
                Get the desktop app
              </a>
            </div>

            <div className="hero-subcta-row">
              <a href="#pricing" className="hero-subcta-link">
                £290 a year for each person
              </a>
              <span>Your files stay on your computer.</span>
            </div>

            <div className="hero-ledger-strip" aria-label="What to expect">
              <div className="hero-stat">
                <div className="hero-stat-val">19 file types</div>
                <div className="hero-stat-label">XLIFF, PO, Android, Apple, JSON and more</div>
              </div>
              <div className="hero-stat">
                <div className="hero-stat-val">Windows, Mac, Linux</div>
                <div className="hero-stat-label">Or in your browser with nothing to install</div>
              </div>
              <div className="hero-stat">
                <div className="hero-stat-val">No word limits</div>
                <div className="hero-stat-label">One yearly price, any number of languages</div>
              </div>
            </div>
          </div>

          <HeroMiniWorkbench onOpenFullStudio={() => onNavigate("/studio")} />
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§02 / Work</span>
            <div>
              <h2 className="section-title">Who it is for</h2>
              <p className="section-lead">
                Translators and localization teams who work on software text, and the developers who
                hand them the files. Bifolio does not open Word, Excel or PowerPoint documents. If an
                agency sends you a Trados or memoQ bilingual file (SDLXLIFF or MQXLIFF), you can open
                that and send it back in the same format.
              </p>
            </div>
          </div>

          <div className="ledger-grid">
            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Opens the files developers send</h3>
              </div>
              <p>
                XLIFF, Gettext PO, Android and Apple strings, Fluent, JSON, YAML, Properties, Trados
                SDLXLIFF and memoQ MQXLIFF. You edit only the words, and the file goes back with
                everything around them unchanged.
              </p>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Checks plurals in each language</h3>
              </div>
              <p>
                Polish needs more plural forms than English, and Arabic needs six. Bifolio knows which
                forms each language uses and tells you when one is missing, before it shows up as a
                broken sentence in the app.
              </p>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Remembers what you translated</h3>
              </div>
              <p>
                When a sentence is close to one you have done before, the earlier translation is
                offered with a match score. The memory is a file on your own computer, and you can
                bring in an existing one as TMX.
              </p>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Finds the errors that break apps</h3>
              </div>
              <p>
                It flags a missing <code>{"{count}"}</code>, a lost link tag, a number that changed,
                or a term your glossary forbids. Each problem says what is wrong and which line it is on.
              </p>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Sends a review copy to a colleague</h3>
              </div>
              <p>
                Save the original and translation side by side as a web page or a spreadsheet file, so
                a reviewer can read and mark it up without having Bifolio.
              </p>
            </article>

            <article className="ledger-card">
              <div className="ledger-card-top">
                <h3>Lets a team work together</h3>
              </div>
              <p>
                With a Team licence you run Bifolio on your own server. Translators and reviewers work
                in a browser and share one memory and glossary.{" "}
                <a
                  href="/tms/"
                  onClick={(e) => {
                    e.preventDefault();
                    onNavigate("/tms");
                  }}
                >
                  See the team version
                </a>
              </p>
            </article>
          </div>
        </div>
      </section>

      <section className="section" id="download">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§03 / App</span>
            <div>
              <h2 className="section-title">Get the desktop app</h2>
              <p className="section-lead">
                Install it, open a file, and paste your licence key when you are ready to use Pro. The
                Windows installer is signed and the Mac one is notarised by Apple.
              </p>
            </div>
          </div>
          <div className="download-grid">
            {DESKTOP_DOWNLOADS.map((item) => (
              <a key={item.id} href={item.url} className="download-card">
                <span className="download-card-title">{item.shortLabel}</span>
                <span className="download-card-meta">{item.platform}</span>
                <span className="download-card-file">{item.filename}</span>
              </a>
            ))}
          </div>
          <p className="section-lead">
            Developers can also use the command line, the GitHub Action and the VS Code extension to
            check translations on every build.{" "}
            <a
              href="/docs/"
              onClick={(e) => {
                e.preventDefault();
                onNavigate("/docs");
              }}
            >
              Developer downloads and guides
            </a>
          </p>
        </div>
      </section>

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§04 / Cost</span>
            <div>
              <h2 className="section-title">What other tools charge</h2>
              <p className="section-lead">
                Trados Studio and memoQ run on Windows and also handle Word documents. Phrase, Lokalise
                and Crowdin run online and charge by words, languages or users.
              </p>
            </div>
          </div>

          <div className="table-wrap">
            <table className="editorial-table">
              <thead>
                <tr>
                  <th>Tool</th>
                  <th>Price</th>
                  <th>Where it runs</th>
                  <th>What you pay for</th>
                </tr>
              </thead>
              <tbody>
                <tr className="highlight-row">
                  <td>Bifolio</td>
                  <td>£290 a year for one person · £990 for five · £3,900 for fifty</td>
                  <td>Windows, Mac and Linux app, browser, or your own server</td>
                  <td>Each person. Words and languages are unlimited</td>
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
              Compare features in full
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

      <section className="section">
        <div className="container">
          <div className="section-header">
            <span className="folio-num">§06 / Tests</span>
            <div>
              <h2 className="section-title">How it was tested</h2>
              <p className="section-lead">
                The checks run against the published test files for each standard, and against Okapi, a
                widely used open-source localization toolkit. The commands and results are public.
              </p>
            </div>
          </div>
          <div className="proof-strip proof-strip-3" aria-label="Test results">
            <div className="proof-cell">
              <div className="proof-val">12,280 / 12,280</div>
              <div className="proof-label">plural rules matched to the Unicode CLDR 49 tests</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">0</div>
              <div className="proof-label">false alarms on 1,322 checked cases</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">5.61×</div>
              <div className="proof-label">faster than Okapi at opening and saving files</div>
            </div>
          </div>
          <div className="proof-links">
            <a
              href="/docs/"
              onClick={(e) => {
                e.preventDefault();
                onNavigate("/docs");
              }}
            >
              Run the tests yourself
            </a>
            <a href={GITHUB_REPO_URL} target="_blank" rel="noopener noreferrer">
              Read the source on GitHub
            </a>
          </div>
        </div>
      </section>
    </>
  );
}
