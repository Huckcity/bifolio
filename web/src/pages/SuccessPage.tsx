import { useEffect, useState } from "react";
import { retrieveLicenceBySession, type RetrievedLicence } from "../lib/billing";
import { readQueryParam, type AppRoute } from "../lib/router";

interface SuccessPageProps {
  onNavigate: (route: AppRoute) => void;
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
            <h1 className="section-title">Your Bifolio offline Ed25519 licence</h1>
            <p className="section-lead">
              Store this signed key in your password manager or environment variable. Bifolio
              verifies it offline on macOS, Linux, and Windows.
            </p>
          </div>
        </div>

        {!sessionId && (
          <div className="alert-box warn">
            No Checkout session ID was provided in the address bar. If you completed a purchase,
            use the Resend Licence Key button in the footer or email support@bifolio.io.
          </div>
        )}

        {loading && <div className="alert-box">Retrieving your signed licence key...</div>}

        {!loading && state && !state.ok && (
          <div className="alert-box warn">{state.message}</div>
        )}

        {!loading && state?.ok && state.licenceKey && (
          <div className="panel-card" style={{ maxWidth: 760 }}>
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
      </div>
    </section>
  );
}
