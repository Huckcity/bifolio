import { useEffect, useState } from "react";
import {
  BILLING_PORTAL_URL,
  retrieveLicenceBySession,
  type RetrievedLicence,
} from "../lib/billing";
import {
  RELEASE_DOWNLOADS,
  RELEASE_TAG_URL,
  RELEASE_VERSION,
  SHA256SUMS_URL,
} from "../lib/releases";
import { readQueryParam, type AppRoute, type NavigateOptions } from "../lib/router";

interface SuccessPageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
}

export function SuccessPage({ onNavigate }: SuccessPageProps) {
  const sessionId = readQueryParam("session_id") || "";
  const [state, setState] = useState<RetrievedLicence | null>(null);
  const [loading, setLoading] = useState<boolean>(Boolean(sessionId));
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!sessionId) return;
    let alive = true;
    setLoading(true);
    retrieveLicenceBySession(sessionId).then((res) => {
      if (alive) {
        setState(res);
        setLoading(false);
      }
    });
    return () => {
      alive = false;
    };
  }, [sessionId]);

  const handleCopy = async () => {
    if (!state?.licenceKey) return;
    try {
      await navigator.clipboard.writeText(state.licenceKey);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  };

  return (
    <section className="section">
      <div className="container">
        <div className="section-header">
          <span className="folio-num">Licence · Issued</span>
          <div>
            <h1 className="section-title">Your Bifolio offline Ed25519 licence &amp; downloads</h1>
            <p className="section-lead">
              Store this signed key in your password manager or environment variable, then download
              the signed {RELEASE_VERSION} binary for macOS, Linux, or Windows below.
            </p>
          </div>
        </div>

        {!sessionId && (
          <div className="alert-box warn" style={{ marginBottom: 20 }}>
            No Checkout session ID was provided in the address bar. If you completed a purchase,
            use the Resend Licence Key button in the footer or email support@bifolio.io.
          </div>
        )}

        {loading && (
          <div className="alert-box" style={{ marginBottom: 20 }}>
            Retrieving your signed licence key...
          </div>
        )}

        {!loading && state && !state.ok && (
          <div className="alert-box warn" style={{ marginBottom: 20 }}>
            {state.message}
          </div>
        )}

        {!loading && state?.ok && state.licenceKey && (
          <div className="panel-card" style={{ maxWidth: 820, marginBottom: 28 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
              <span className="badge badge-ok">
                Tier: {state.tier || "Pro"} {state.seats ? `· ${state.seats} seats` : ""}
              </span>
              {state.expiresAt && (
                <span className="badge badge-info">Valid until {state.expiresAt}</span>
              )}
            </div>

            <pre className="code-block">{state.licenceKey}</pre>

            <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
              <button type="button" className="btn btn-primary btn-sm" onClick={handleCopy}>
                {copied ? "Copied Key" : "Copy Licence Key"}
              </button>
              <a
                href={BILLING_PORTAL_URL}
                className="btn btn-ink btn-sm"
                target="_blank"
                rel="noopener noreferrer"
              >
                Manage Billing &amp; Invoices
              </a>
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => onNavigate("/docs")}
              >
                CLI Activation Guide
              </button>
            </div>

            <pre className="code-block">{`export BIFOLIO_LICENCE_KEY="${state.licenceKey}"
bifolio licence verify "$BIFOLIO_LICENCE_KEY" --json`}</pre>
          </div>
        )}

        <div className="panel-card" style={{ maxWidth: 960 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
            <h2 style={{ fontSize: "1.35rem" }}>Download Signed Bifolio {RELEASE_VERSION}</h2>
            <div style={{ display: "flex", gap: 12, fontSize: "0.86rem" }}>
              <a href={RELEASE_TAG_URL} target="_blank" rel="noopener noreferrer">
                GitHub Release Page
              </a>
              <a href={SHA256SUMS_URL} target="_blank" rel="noopener noreferrer">
                SHA256SUMS.txt
              </a>
            </div>
          </div>

          <div className="download-grid" data-testid="success-download-grid">
            {RELEASE_DOWNLOADS.map((item) => (
              <a
                key={item.id}
                href={item.url}
                className="download-card"
                target="_blank"
                rel="noopener noreferrer"
              >
                <span className="download-card-title">{item.label}</span>
                <span className="download-card-meta">{item.platform}</span>
                <span className="download-card-file">{item.filename}</span>
              </a>
            ))}
          </div>

          <pre className="code-block">{`# Quick install on macOS (Apple Silicon) or Linux (x64)
curl -fL https://github.com/Huckcity/bifolio/releases/download/v0.1.1/bifolio-v0.1.1-aarch64-apple-darwin.tar.gz | tar -xz
./bifolio --version`}</pre>
        </div>
      </div>
    </section>
  );
}
