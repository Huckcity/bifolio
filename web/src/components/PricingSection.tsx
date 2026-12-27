import { useState } from "react";
import {
  BILLING_PORTAL_URL,
  resendLicenceKey,
  startCheckout,
  type PaidPlanId,
} from "../lib/billing";
import { RELEASES_LATEST_URL, RELEASE_VERSION } from "../lib/releases";
import type { AppRoute, NavigateOptions } from "../lib/router";

interface PricingSectionProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
  onOpenResendModal: () => void;
}

export function PricingSection({ onNavigate, onOpenResendModal }: PricingSectionProps) {
  const [busyPlan, setBusyPlan] = useState<PaidPlanId | null>(null);
  const [notice, setNotice] = useState<{ kind: "ok" | "error"; text: string } | null>(null);

  const handleBuy = async (plan: PaidPlanId) => {
    setBusyPlan(plan);
    setNotice(null);
    const res = await startCheckout(plan);
    setBusyPlan(null);
    setNotice({ kind: res.ok ? "ok" : "error", text: res.message });
  };

  return (
    <section id="pricing" className="section">
      <div className="container">
        <div className="section-header">
          <span className="folio-num">§05 / Pricing</span>
          <div>
            <h2 className="section-title">Prices</h2>
            <p className="section-lead">
              You pay by the year for each person, with no limit on words or languages. After paying you
              get a licence key to paste into the desktop app.
            </p>
          </div>
        </div>

        <div className="pricing-grid">
          <article className="price-card">
            <div className="price-tier">Free</div>
            <div className="price-amount">
              £0 <span className="price-cadence">/ forever</span>
            </div>
            <p className="price-summary">
              For small files and for trying it out. Works in your browser with nothing to install.
            </p>
            <ul className="price-features">
              <li>Files with up to 500 lines of text</li>
              <li>Placeholder, plural and glossary checks as you type</li>
              <li>XLIFF, SDLXLIFF, PO, Fluent and Android files</li>
              <li>Command line for checking one file at a time</li>
            </ul>
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => onNavigate("/studio")}
              >
                Open the browser editor
              </button>
              <a
                href={RELEASES_LATEST_URL}
                className="btn btn-ghost btn-sm"
                target="_blank"
                rel="noopener noreferrer"
              >
                Download {RELEASE_VERSION}
              </a>
            </div>
          </article>

          <article className="price-card featured">
            <div className="price-tier">Pro</div>
            <div className="price-amount">
              £290 <span className="price-cadence">/ year</span>
            </div>
            <div className="price-per-seat">For one person</div>
            <p className="price-summary">
              The desktop app for Windows, Mac and Linux, for translators and localization managers.
            </p>
            <ul className="price-features">
              <li>Files of any length, in all 19 file types</li>
              <li>Translation memory and glossary, with TMX and TBX import</li>
              <li>Trados and memoQ bilingual files, saved back in the same format</li>
              <li>Check whole folders from the command line and save a report</li>
            </ul>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busyPlan !== null}
              onClick={() => handleBuy("pro")}
            >
              {busyPlan === "pro" ? "Opening Checkout..." : "Buy Pro, £290 a year"}
            </button>
          </article>

          <article className="price-card">
            <div className="price-tier">Team</div>
            <div className="price-amount">
              £990 <span className="price-cadence">/ year</span>
            </div>
            <div className="price-per-seat">For five people · add more in fives, up to 45</div>
            <p className="price-summary">
              Everyone works in a browser on a server you run, with one shared memory and glossary.
            </p>
            <ul className="price-features">
              <li>Team server for your own computer or cloud account</li>
              <li>Shared translation memory and glossaries</li>
              <li>Review spreadsheets you can import again from the command line</li>
              <li>Automatic checks in GitHub and VS Code</li>
            </ul>
            <button
              type="button"
              className="btn btn-ink"
              disabled={busyPlan !== null}
              onClick={() => handleBuy("team")}
            >
              {busyPlan === "team" ? "Opening Checkout..." : "Buy Team, £990 a year"}
            </button>
          </article>

          <article className="price-card">
            <div className="price-tier">Site</div>
            <div className="price-amount">
              £3,900 <span className="price-cadence">/ year</span>
            </div>
            <div className="price-per-seat">For fifty people</div>
            <p className="price-summary">
              For a whole organisation, or for building Bifolio into your own software.
            </p>
            <ul className="price-features">
              <li>Everything in Team for fifty people</li>
              <li>Separate workspaces, roles and an audit log</li>
              <li>Licence to embed the engine in your product</li>
            </ul>
            <button
              type="button"
              className="btn btn-ink"
              disabled={busyPlan !== null}
              onClick={() => handleBuy("site")}
            >
              {busyPlan === "site" ? "Opening Checkout..." : "Buy Site, £3,900 a year"}
            </button>
          </article>
        </div>

        <div className="pricing-trust-bar" data-testid="pricing-trust-bar">
          Your files stay on your own computer or server. You can cancel at any time, and we refund
          you in full within 14 days if it does not suit you. Stripe sends an invoice straight away.
          For help, write to{" "}
          <a href="mailto:support@bifolio.io">support@bifolio.io</a>.
        </div>

        {notice && (
          <div
            className={`alert-box ${notice.kind === "ok" ? "ok" : "warn"}`}
            style={{ marginTop: 16 }}
            role="status"
          >
            {notice.text}
          </div>
        )}

        <div className="billing-banner">
          <div>
            <strong>Already bought Bifolio?</strong> Get your licence key again, or see your invoices and
            renewals.
          </div>
          <div className="billing-banner-actions">
            <a
              href={BILLING_PORTAL_URL}
              className="btn btn-ink btn-sm"
              target="_blank"
              rel="noopener noreferrer"
              data-testid="manage-billing-link"
            >
              Invoices and renewals
            </a>
            <button type="button" className="btn btn-ghost btn-sm" onClick={onOpenResendModal}>
              Send my key again
            </button>
          </div>
        </div>

        <p className="pricing-partner-note" data-testid="pricing-partner-note">
          Consultants and resellers: earn 30% of the first payment on customers you refer
          through the{" "}
          <a href="https://partners.algd.store/?p=bifolio">ALGD partner programme</a>.
        </p>
      </div>
    </section>
  );
}

interface ResendModalProps {
  open: boolean;
  onClose: () => void;
}

export function ResendLicenceModal({ open, onClose }: ResendModalProps) {
  const [email, setEmail] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitting(true);
    setResult(null);
    const res = await resendLicenceKey(email);
    setSubmitting(false);
    setResult({ ok: res.ok, text: res.message });
  };

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="resend-modal-title"
      onClick={onClose}
    >
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <h3 id="resend-modal-title" style={{ fontSize: "1.3rem" }}>
            Send my licence key again
          </h3>
          <button type="button" className="btn btn-ghost btn-sm" onClick={onClose}>
            Close
          </button>
        </div>
        <p style={{ fontSize: "0.92rem", color: "var(--ink-muted)" }}>
          Type the email address you paid with. We will send your current licence key to it, ready to
          paste into the desktop app.
        </p>

        <form onSubmit={handleSubmit} style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div>
            <label htmlFor="resend-email" className="field-label">
              Billing Email Address
            </label>
            <input
              id="resend-email"
              type="email"
              required
              className="text-input"
              placeholder="translator@company.example"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
            />
          </div>

          <div style={{ display: "flex", gap: 10, justifyContent: "flex-end" }}>
            <button type="button" className="btn btn-ghost btn-sm" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="btn btn-primary btn-sm" disabled={submitting}>
              {submitting ? "Sending..." : "Send Licence Key"}
            </button>
          </div>
        </form>

        {result && (
          <div className={`alert-box ${result.ok ? "ok" : "warn"}`} role="status">
            {result.text}
          </div>
        )}
      </div>
    </div>
  );
}
