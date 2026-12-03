import type { AppRoute } from "../lib/router";

interface LegalPageProps {
  kind: "terms" | "privacy" | "refunds";
  onNavigate: (route: AppRoute) => void;
}

export function LegalPage({ kind, onNavigate }: LegalPageProps) {
  return (
    <section className="section">
      <div className="container">
        <div className="section-header">
          <span className="folio-num">Legal · {kind.toUpperCase()}</span>
          <div>
            <h1 className="section-title">
              {kind === "terms" && "Terms of Service"}
              {kind === "privacy" && "Privacy Policy"}
              {kind === "refunds" && "Refunds & Cancellation Policy"}
            </h1>
            <p className="section-lead">
              Effective 2026-09-28 · Contact{" "}
              <a href="mailto:support@bifolio.io">support@bifolio.io</a>
            </p>
          </div>
        </div>

        <div style={{ display: "flex", gap: 8, marginBottom: 24, flexWrap: "wrap" }}>
          <button
            type="button"
            className={`tab-btn${kind === "terms" ? " active" : ""}`}
            onClick={() => onNavigate("/legal/terms")}
          >
            Terms of Service
          </button>
          <button
            type="button"
            className={`tab-btn${kind === "privacy" ? " active" : ""}`}
            onClick={() => onNavigate("/legal/privacy")}
          >
            Privacy Policy
          </button>
          <button
            type="button"
            className={`tab-btn${kind === "refunds" ? " active" : ""}`}
            onClick={() => onNavigate("/legal/refunds")}
          >
            Refunds Policy
          </button>
        </div>

        {kind === "terms" && (
          <article className="prose-article">
            <p>
              Bifolio is provided by ALGD LTD, 121 Glencam Road, Omagh, Tyrone, BT79 7HB, United
              Kingdom (company number NI744090), contact support@bifolio.io.
            </p>
            <p>
              Bifolio is offered in a free browser and single-file tier (£0) and paid annual seat
              tiers billed in advance through Stripe: Pro Seat at £290 per year, Team (5 seats) at
              £990 per year, and Site (50 seats) at £3,900 per year.
            </p>
            <p>
              You own the localization files, translation memories, glossaries, and records you
              create and may export them at any time; we process them to run the service when you
              use hosted surfaces. Browser WebAssembly studio operations execute locally inside
              your browser without uploading your localization files to our servers.
            </p>
            <p>
              The service is provided on a best-efforts basis and is not a substitute for the
              customer&apos;s own professional judgement or regulatory obligations. Bifolio makes
              no regulatory compliance or certification claims.
            </p>
            <p>
              To the extent the law allows, our total liability is limited to the fees paid in the
              12 months before the claim, and we exclude liability for consequential loss.
            </p>
            <p>
              You may cancel at any time; access continues to the end of the paid period and export
              stays available for 30 days after that.
            </p>
            <p>Governed by the laws of Northern Ireland. Last updated 2026-09-28.</p>
          </article>
        )}

        {kind === "privacy" && (
          <article className="prose-article">
            <p>
              Controller: ALGD LTD, company number NI744090, 121 Glencam Road, Omagh, Tyrone, BT79
              7HB, United Kingdom. Data-protection contact: support@bifolio.io.
            </p>
            <p>
              We hold account details, operational records the customer&apos;s team enters into
              hosted Bifolio services, licence issuance metadata, and billing identifiers from
              Stripe — never card data. Files inspected in the free browser WebAssembly studio stay
              in local browser memory and are not transmitted to ALGD LTD servers.
            </p>
            <p>
              The customer is the controller of the localization records it enters; we are the
              processor. Hosted data lives on servers provided by Fly.io (US Virginia) with the
              database on an encrypted-at-rest volume; payments are handled by Stripe, Inc.
            </p>
            <p>
              One session cookie is used on signed-in hosted workspaces; no advertising trackers,
              no analytics cookies, and no third-party ad embeds are used.
            </p>
            <p>
              Records are kept while the account is open and deleted within 30 days of cancellation
              on request; backups age out within 7 days. Export, correction and deletion requests
              go to support@bifolio.io. Last updated 2026-09-28.
            </p>
          </article>
        )}

        {kind === "refunds" && (
          <article className="prose-article">
            <p>
              Seller: ALGD LTD, company number NI744090, 121 Glencam Road, Omagh, Tyrone, BT79 7HB,
              United Kingdom. Support contact: support@bifolio.io.
            </p>
            <p>
              Cancel any time from the Stripe billing portal or by writing to support@bifolio.io.
              We refund the current billing period in full if you cancel within 14 days of a
              charge, and pro-rata for any month where a hosted service was unavailable for more
              than 48 hours due to our fault.
            </p>
            <p>
              Failed renewal payments are retried for 7 days with email notice; after that the
              hosted workspace becomes read-only until payment succeeds, while export remains
              available for 30 days.
            </p>
            <p>Governed by the laws of Northern Ireland. Last updated 2026-09-28.</p>
          </article>
        )}
      </div>
    </section>
  );
}
