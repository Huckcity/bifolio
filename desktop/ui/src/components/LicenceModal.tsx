import { useState } from "react";
import type { LicenceStatusResponse } from "../types/bifolio";

interface LicenceModalProps {
  open: boolean;
  status: LicenceStatusResponse | null;
  onClose: () => void;
  onActivate: (key: string) => Promise<LicenceStatusResponse>;
  onOpenPricing: () => void;
}

export function LicenceModal({
  open,
  status,
  onClose,
  onActivate,
  onOpenPricing,
}: LicenceModalProps) {
  const [keyInput, setKeyInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ ok: boolean; text: string } | null>(null);

  if (!open) return null;

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!keyInput.trim()) return;
    setBusy(true);
    setFeedback(null);
    try {
      const result = await onActivate(keyInput.trim());
      setFeedback({ ok: result.ok, text: result.message });
      if (result.ok) {
        setKeyInput("");
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Offline Ed25519 Licence">
      <div className="modal-card">
        <div className="modal-header">
          <h2>Offline Ed25519 Licence</h2>
          <button type="button" className="btn btn-sm" onClick={onClose}>
            Close
          </button>
        </div>

        <form onSubmit={handleSubmit}>
          <div className="modal-body">
            <p className="muted-note">
              Bifolio verifies Ed25519 licence keys strictly offline against the embedded production
              public key and saves valid keys to your local config file with zero telemetry.
            </p>

            {status && (
              <div className="kv-grid">
                <span className="kv-label">Active Tier</span>
                <span className="mono">{status.tier.toUpperCase()}</span>

                <span className="kv-label">Status</span>
                <span>{status.status_kind}</span>

                {status.claims && (
                  <>
                    <span className="kv-label">Licence ID</span>
                    <span className="mono">{status.claims.licence_id}</span>

                    <span className="kv-label">Holder</span>
                    <span>{status.claims.holder_email}</span>

                    <span className="kv-label">Seats</span>
                    <span className="mono">{status.claims.seats}</span>

                    <span className="kv-label">Expires</span>
                    <span className="mono">{status.claims.expires_at}</span>
                  </>
                )}

                <span className="kv-label">Key Path</span>
                <span className="mono">{status.licence_file_path ?? "~/.config/bifolio/licence.key"}</span>
              </div>
            )}

            <label htmlFor="licence-key-input" className="kv-label">
              Paste Ed25519 Licence Key (BFL1.payload.signature)
            </label>
            <textarea
              id="licence-key-input"
              className="licence-textarea"
              placeholder="BFL1.eyJsaWNlbmNlX2lkIjoiQkZMLTIwMjYt..."
              value={keyInput}
              onChange={(e) => setKeyInput(e.target.value)}
            />

            {feedback && (
              <div className={`notice-banner ${feedback.ok ? "info" : "error"}`}>
                <span>{feedback.text}</span>
              </div>
            )}
          </div>

          <div className="modal-footer">
            <button type="button" className="btn" onClick={onOpenPricing}>
              Purchase Pro Seat (£290/yr)
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={busy || keyInput.trim().length === 0}
            >
              {busy ? "Verifying…" : "Verify & Save Key"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
