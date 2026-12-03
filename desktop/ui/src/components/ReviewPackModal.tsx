import { useState } from "react";

interface ReviewPackModalProps {
  open: boolean;
  defaultStem: string;
  onClose: () => void;
  onExport: (format: "html" | "tsv" | "csv", reviewerName: string) => Promise<void>;
}

export function ReviewPackModal({
  open,
  defaultStem,
  onClose,
  onExport,
}: ReviewPackModalProps) {
  const [format, setFormat] = useState<"html" | "tsv" | "csv">("html");
  const [reviewer, setReviewer] = useState("");
  const [busy, setBusy] = useState(false);

  if (!open) return null;

  async function handleExport(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    try {
      await onExport(format, reviewer.trim());
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Export Review Pack">
      <div className="modal-card">
        <div className="modal-header">
          <h2>Export Bilingual Review Pack</h2>
          <button type="button" className="btn btn-sm" onClick={onClose}>
            Close
          </button>
        </div>

        <form onSubmit={handleExport}>
          <div className="modal-body">
            <p className="muted-note">
              Generate an offline bilingual proof sheet for external linguistic reviewers. TSV and
              CSV sheets preserve inline tags and segment identifiers for lossless re-import.
            </p>

            <div className="form-row">
              <label htmlFor="review-pack-format" className="kv-label">
                Format
              </label>
              <select
                id="review-pack-format"
                className="select-field"
                value={format}
                onChange={(e) => setFormat(e.target.value as "html" | "tsv" | "csv")}
              >
                <option value="html">Printable HTML Proof Sheet (.html)</option>
                <option value="tsv">Lossless Bilingual TSV (.tsv)</option>
                <option value="csv">Lossless Bilingual CSV (.csv)</option>
              </select>
            </div>

            <div className="form-row">
              <label htmlFor="review-pack-reviewer" className="kv-label">
                Reviewer Name
              </label>
              <input
                id="review-pack-reviewer"
                type="text"
                className="input-field"
                placeholder="Optional reviewer name for header"
                value={reviewer}
                onChange={(e) => setReviewer(e.target.value)}
              />
            </div>

            <p className="muted-note mono">
              Suggested file: {defaultStem}-review.{format}
            </p>
          </div>

          <div className="modal-footer">
            <button type="button" className="btn" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="btn btn-primary" disabled={busy}>
              {busy ? "Exporting…" : `Export ${format.toUpperCase()} Pack`}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
