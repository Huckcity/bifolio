import { useState } from "react";
import {
  TmsApiError,
  TmsClient,
  normalizeServerUrl,
  type AuthResponse,
  type HealthResponse,
} from "../lib/tmsApi";

interface AuthGateProps {
  serverUrl: string;
  onServerUrlChange: (nextUrl: string) => void;
  health: HealthResponse | null;
  healthStatus: "checking" | "online" | "offline";
  healthError: string | null;
  onRecheckHealth: (url: string) => Promise<void>;
  onAuthenticated: (auth: AuthResponse, serverUrl: string) => void;
}

export function AuthGate({
  serverUrl,
  onServerUrlChange,
  health,
  healthStatus,
  healthError,
  onRecheckHealth,
  onAuthenticated,
}: AuthGateProps) {
  const [mode, setMode] = useState<"signup" | "login">("signup");
  const [urlInput, setUrlInput] = useState(serverUrl);
  const [orgName, setOrgName] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const handleCheckServer = async () => {
    const normalized = normalizeServerUrl(urlInput);
    setUrlInput(normalized);
    onServerUrlChange(normalized);
    await onRecheckHealth(normalized);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    const normalized = normalizeServerUrl(urlInput);
    onServerUrlChange(normalized);
    setSubmitting(true);
    try {
      const client = new TmsClient(normalized, null);
      const res =
        mode === "signup"
          ? await client.signup({
              organization_name: orgName.trim(),
              email: email.trim(),
              display_name: displayName.trim() || undefined,
              password,
            })
          : await client.login({
              email: email.trim(),
              password,
            });
      onAuthenticated(res, normalized);
    } catch (err) {
      if (err instanceof TmsApiError) {
        setErrorMsg(err.message);
      } else {
        setErrorMsg("Could not complete authentication against this server.");
      }
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <section className="section">
      <div className="container">
        <div className="section-header">
          <div className="folio-num">§01 · TMS</div>
          <div>
            <h1 className="section-title">Team Translation Management Workbench</h1>
            <p className="section-lead">
              Connect to your private Bifolio team server to edit XLIFF 2.1, SDLXLIFF, PO, Fluent,
              and Android XML together with shared SQLite translation memory, TBX v3 glossaries,
              live WebSocket sync, and automated 44-rule LQA.
            </p>
          </div>
        </div>

        <div className="sandbox-grid">
          <div className="panel-card">
            <div className="tms-panel-head">
              <h2>Server Connection</h2>
              {healthStatus === "online" && health && (
                <span className="badge badge-ok" data-testid="tms-health-badge">
                  Server online · {health.version}
                </span>
              )}
              {healthStatus === "checking" && (
                <span className="badge badge-info" data-testid="tms-health-badge">
                  Checking server...
                </span>
              )}
              {healthStatus === "offline" && (
                <span className="badge badge-error" data-testid="tms-health-badge">
                  Server unreachable
                </span>
              )}
            </div>

            <div>
              <label className="field-label" htmlFor="tms-server-url">
                Team Server URL
              </label>
              <div className="tms-inline-row">
                <input
                  id="tms-server-url"
                  data-testid="tms-server-url"
                  className="text-input mono"
                  type="url"
                  value={urlInput}
                  onChange={(e) => setUrlInput(e.target.value)}
                  placeholder="http://127.0.0.1:8080"
                />
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={handleCheckServer}
                  disabled={healthStatus === "checking"}
                >
                  Check Health
                </button>
              </div>
            </div>

            {healthStatus === "online" && health && (
              <div className="alert-box ok">
                Connected to <span className="mono">{health.service}</span> ({health.version}) at{" "}
                <span className="mono">{normalizeServerUrl(urlInput)}</span>. Create a workspace
                organization or sign in to open projects.
              </div>
            )}

            {healthStatus === "offline" && (
              <div className="alert-box warn">
                <div style={{ marginBottom: 8 }}>
                  <strong>No Bifolio team server responded at {normalizeServerUrl(urlInput)}.</strong>{" "}
                  {healthError ? `${healthError} ` : ""}
                  Start the single-binary server on your workstation or company host with SQLite WAL
                  storage and static assets:
                </div>
                <pre className="code-block">
                  <code>
                    {`bifolio-server \\
  --bind 127.0.0.1:8080 \\
  --db ./bifolio-team.sqlite \\
  --static-dir ./web/dist`}
                  </code>
                </pre>
                <div style={{ marginTop: 8 }}>
                  Then open <span className="mono">http://127.0.0.1:8080/tms</span> directly or
                  point the URL field above at your running server and click Check Health.
                </div>
              </div>
            )}

            <div className="tms-feature-ledger">
              <div className="tms-feature-item">
                <span className="mono tms-feature-tag">SQLite WAL</span>
                <span>Shared tenant projects, TMX 1.4b memory, TBX v3 glossaries, and revisions.</span>
              </div>
              <div className="tms-feature-item">
                <span className="mono tms-feature-tag">WebSocket</span>
                <span>Instant segment updates, review approvals, and collaborator focus markers.</span>
              </div>
              <div className="tms-feature-item">
                <span className="mono tms-feature-tag">RBAC + Audit</span>
                <span>Admin, Manager, Reviewer, and Translator permissions with an audit ledger.</span>
              </div>
            </div>
          </div>

          <div className="panel-card">
            <div className="tms-panel-head">
              <h2>Workspace Access</h2>
              <div className="tab-bar" role="tablist" aria-label="Authentication mode">
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "signup"}
                  className={`tab-btn${mode === "signup" ? " active" : ""}`}
                  onClick={() => {
                    setMode("signup");
                    setErrorMsg(null);
                  }}
                  data-testid="tms-tab-signup"
                >
                  Create Organization
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "login"}
                  className={`tab-btn${mode === "login" ? " active" : ""}`}
                  onClick={() => {
                    setMode("login");
                    setErrorMsg(null);
                  }}
                  data-testid="tms-tab-login"
                >
                  Sign In
                </button>
              </div>
            </div>

            <form className="tms-form" onSubmit={handleSubmit}>
              {mode === "signup" && (
                <>
                  <div>
                    <label className="field-label" htmlFor="tms-org-name">
                      Organization Name
                    </label>
                    <input
                      id="tms-org-name"
                      data-testid="tms-org-name"
                      className="text-input"
                      type="text"
                      required
                      minLength={2}
                      maxLength={120}
                      value={orgName}
                      onChange={(e) => setOrgName(e.target.value)}
                      placeholder="Nordic Publishing Localization"
                    />
                  </div>
                  <div>
                    <label className="field-label" htmlFor="tms-display-name">
                      Admin Display Name
                    </label>
                    <input
                      id="tms-display-name"
                      data-testid="tms-display-name"
                      className="text-input"
                      type="text"
                      maxLength={120}
                      value={displayName}
                      onChange={(e) => setDisplayName(e.target.value)}
                      placeholder="Clara Lindholm"
                    />
                  </div>
                </>
              )}

              <div>
                <label className="field-label" htmlFor="tms-email">
                  Work Email
                </label>
                <input
                  id="tms-email"
                  data-testid="tms-email"
                  className="text-input"
                  type="email"
                  required
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  placeholder="lead@company.com"
                />
              </div>

              <div>
                <label className="field-label" htmlFor="tms-password">
                  Password (minimum 10 characters)
                </label>
                <input
                  id="tms-password"
                  data-testid="tms-password"
                  className="text-input"
                  type="password"
                  required
                  minLength={10}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="Enter a strong passphrase"
                />
              </div>

              {errorMsg && (
                <div className="alert-box error" role="alert" data-testid="tms-auth-error">
                  {errorMsg}
                </div>
              )}

              <button
                type="submit"
                className="btn btn-primary"
                disabled={submitting}
                data-testid="tms-auth-submit"
              >
                {submitting
                  ? mode === "signup"
                    ? "Creating Organization..."
                    : "Signing In..."
                  : mode === "signup"
                    ? "Create Organization & Sign In"
                    : "Sign In to Workspace"}
              </button>
            </form>

            <p className="tms-footnote">
              Session bearer tokens stay in browser sessionStorage for this tab and are revoked
              immediately on Sign Out.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}
