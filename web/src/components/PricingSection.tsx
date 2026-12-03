import { useState } from "react";
import { resendLicenceKey, startCheckout, type PaidPlanId } from "../lib/billing";
import type { AppRoute } from "../lib/router";

interface PricingSectionProps {
  onNavigate: (route: AppRoute) => void;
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
          <span className="folio-num">§04 / Pricing</span>
          <div>
            <h2 className="section-title">Annual seat licensing with zero per-word metering</h2>
            <p className="section-lead">
              Every paid tier includes unlimited words, unlimited locales, and offline Ed25519
              licence verification. Cancel any time through Stripe or by emailing support@bifolio.io.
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
              Zero-install browser studio and single-file command-line inspection.
            </p>
            <ul className="price-features">
              <li>Browser WebAssembly studio up to 500 segments per file</li>
              <li>XLIFF 2.1, Gettext PO, Fluent, Android XML, and ICU checks</li>
              <li>Live CLDR 49 plural and SRX 2.0 segmentation inspector</li>
              <li>Single-file CLI inspect, check, and extract</li>
            </ul>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("/studio")}
            >
              Launch Browser Studio
            </button>
          </article>

          <article className="price-card featured">
            <div className="price-tier">Pro Seat</div>
            <div className="price-amount">
              £290 <span className="price-cadence">/ year</span>
            </div>
            <p className="price-summary">
              Single seat with an offline Ed25519 licence key for macOS, Linux, and Windows.
            </p>
            <ul className="price-features">
              <li>Unlimited segments and unlimited words across 19 file formats</li>
              <li>Local SQLite TMX 1.4b fuzzy memory and TBX v3 glossary engine</li>
              <li>SDLXLIFF and MQXLIFF package migration with round-trip export</li>
              <li>Batch automated LQA checks with SARIF 2.1.0 and MQM reports</li>
            </ul>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busyPlan !== null}
              onClick={() => handleBuy("pro")}
            >
              {busyPlan === "pro" ? "Opening Checkout..." : "Buy Pro Seat (£290/yr)"}
            </button>
          </article>

          <article className="price-card">
            <div className="price-tier">Team · 5 Seats</div>
            <div className="price-amount">
              £990 <span className="price-cadence">/ year</span>
            </div>
            <p className="price-summary">
              Five seats with shared translation memory, review sheets, and GitHub checks.
            </p>
            <ul className="price-features">
              <li>Single-binary Web CAT and TMS server on your own machine or cloud</li>
              <li>Shared SQLite WAL translation memory and TBX termbases</li>
              <li>Bilingual HTML and TSV review pack export and re-import</li>
              <li>GitHub Actions SARIF gate and VS Code inline diagnostics</li>
            </ul>
            <button
              type="button"
              className="btn btn-ink"
              disabled={busyPlan !== null}
              onClick={() => handleBuy("team")}
            >
              {busyPlan === "team" ? "Opening Checkout..." : "Buy Team (£990/yr)"}
            </button>
          </article>

          <article className="price-card">
            <div className="price-tier">Site · 50 Seats</div>
            <div className="price-amount">
              £3,900 <span className="price-cadence">/ year</span>
            </div>
            <p className="price-summary">
              Organization-wide licensing with 50 seats, SSO configuration, and audit logs.
            </p>
            <ul className="price-features">
              <li>50 named seats with unlimited words and unlimited target locales</li>
              <li>Immutable audit log and role-based access controls</li>
              <li>Organization-wide shared TMX and TBX clusters</li>
              <li>Direct Rust and WebAssembly engine embedding licence</li>
            </ul>
            <button
              type="button"
              className="btn btn-ink"
              disabled={busyPlan !== null}
              onClick={() => handleBuy("site")}
            >
              {busyPlan === "site" ? "Opening Checkout..." : "Buy Site (£3,900/yr)"}
            </button>
          </article>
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
            <strong>Already purchased a Bifolio seat?</strong> Retrieve your offline Ed25519 licence
            key using your billing email address.
          </div>
          <button type="button" className="btn btn-ghost btn-sm" onClick={onOpenResendModal}>
            Resend Lost Licence Key
          </button>
        </div>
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
            Resend Ed25519 Licence Key
          </h3>
          <button type="button" className="btn btn-ghost btn-sm" onClick={onClose}>
            Close
          </button>
        </div>
        <p style={{ fontSize: "0.92rem", color: "var(--ink-muted)" }}>
          Enter the email address used at Stripe Checkout. We will send your active offline licence
          token so you can reactivate the CLI or desktop workbench.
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
