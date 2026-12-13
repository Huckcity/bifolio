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
          <span className="folio-num">§04 / Pricing</span>
          <div>
            <h2 className="section-title">Annual seat licensing with zero per-word metering</h2>
            <p className="section-lead">
              Every paid tier includes the Native Desktop App, Native CLI, private Team TMS
              server, Browser WASM Studio, unlimited words, unlimited locales, and offline Ed25519
              licence verification.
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
              Zero-install Browser WASM Studio and single-file CLI inspection on macOS, Linux, and
              Windows.
            </p>
            <ul className="price-features">
              <li>Browser WebAssembly Studio up to 500 segments per file</li>
              <li>XLIFF 2.1, SDLXLIFF, Gettext PO, Fluent, Android XML, and ICU checks</li>
              <li>Live CLDR 49 plural and SRX 2.0 segmentation inspector</li>
              <li>Signed {RELEASE_VERSION} single-file CLI inspect, check, and extract</li>
            </ul>
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => onNavigate("/studio")}
              >
                Launch Browser Studio
              </button>
              <a
                href={RELEASES_LATEST_URL}
                className="btn btn-ghost btn-sm"
                target="_blank"
                rel="noopener noreferrer"
              >
                Download Signed {RELEASE_VERSION} CLI
              </a>
            </div>
          </article>

          <article className="price-card featured">
            <div className="price-tier">Pro Seat</div>
            <div className="price-amount">
              £290 <span className="price-cadence">/ year</span>
            </div>
            <div className="price-per-seat">1 named seat · £290/seat/yr</div>
            <p className="price-summary">
              Native Desktop App, Native CLI, local Web CAT server, and offline Ed25519 key for
              macOS, Linux, and Windows.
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
            <div className="price-tier">Team · 5-Seat Packs</div>
            <div className="price-amount">
              £990 <span className="price-cadence">/ year</span>
            </div>
            <div className="price-per-seat">5-seat packs · £198/seat/yr · scale up to 45 seats at checkout</div>
            <p className="price-summary">
              Scale from 5 to 45 seats at checkout with a single-binary local Web CAT server,
              shared TM, and GitHub checks.
            </p>
            <ul className="price-features">
              <li>Single-binary local Web CAT &amp; TMS server on your own machine or cloud</li>
              <li>Shared SQLite WAL translation memory and TBX termbases</li>
              <li>Bilingual HTML and TSV review pack export and re-import</li>
              <li>GitHub Actions SARIF release gate and VS Code inline diagnostics</li>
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
            <div className="price-per-seat">50 team seats · £78/seat/yr</div>
            <p className="price-summary">
              Organization-wide licensing with 50 seats, multi-tenant RBAC, and embedding rights.
            </p>
            <ul className="price-features">
              <li>50 team seats (£78/seat/yr) with unlimited words and target locales</li>
              <li>Multi-tenant RBAC and immutable SQLite audit logs</li>
              <li>Rust and WebAssembly engine embedding licence</li>
              <li>Native Desktop App, Native CLI, private Team TMS, and Browser WASM Studio</li>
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

        <div className="pricing-trust-bar" data-testid="pricing-trust-bar">
          Signed macOS, Windows, and Linux binaries verify offline with zero telemetry and keep
          files on your disk. Every order includes an instant Stripe PDF invoice, a 14-day full
          refund, self-serve cancellation, and direct support at{" "}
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
            <strong>Already purchased a Bifolio seat?</strong> Retrieve your offline Ed25519 licence
            key or manage invoices and renewals through Stripe.
          </div>
          <div className="billing-banner-actions">
            <a
              href={BILLING_PORTAL_URL}
              className="btn btn-ink btn-sm"
              target="_blank"
              rel="noopener noreferrer"
              data-testid="manage-billing-link"
            >
              Manage Billing &amp; Invoices
            </a>
            <button type="button" className="btn btn-ghost btn-sm" onClick={onOpenResendModal}>
              Resend Lost Licence Key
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
            Resend Ed25519 Licence Key
          </h3>
          <button type="button" className="btn btn-ghost btn-sm" onClick={onClose}>
            Close
          </button>
        </div>
        <p style={{ fontSize: "0.92rem", color: "var(--ink-muted)" }}>
          Enter the email address used at Stripe Checkout. We will send your active offline licence
          token so you can reactivate the Native CLI or local Web CAT server.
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
