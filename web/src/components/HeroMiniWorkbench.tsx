import { useEffect, useMemo, useState } from "react";
import { renderSourceRichText } from "../lib/richText";
import { DEMO_TBX_GLOSSARY, DEMO_TM_CANDIDATES } from "../lib/samples";
import {
  loadBifolioWasm,
  type BifolioDocument,
  type LqaReport,
  type MemoryFuzzyMatch,
  type WasmEngineHandle,
} from "../lib/wasm";

interface MiniSegment {
  id: string;
  key: string;
  source: string;
  target: string;
}

const INITIAL_MINI_SEGMENTS: MiniSegment[] = [
  {
    id: "s1",
    key: "workspace.verify",
    source: "Open workspace and verify {count} files before release.",
    target: "Workspatz öffnen und Dateien vor der Freigabe prüfen.",
  },
  {
    id: "s2",
    key: "export.queue",
    source: "{count, plural, one {# file queued for export} other {# files queued for export}}",
    target: "{count, plural, one {# Datei für den Export vorgemerkt} other {# Dateien für den Export vorgemerkt}}",
  },
  {
    id: "s3",
    key: "glossary.save",
    source: "Save changes to your workspace glossary.",
    target: "Änderungen in Ihrer Wortliste im Arbeitsbereich speichern.",
  },
];

function buildMiniDoc(rows: MiniSegment[]): BifolioDocument {
  const enUs = { language: "en", region: "US" };
  const deDe = { language: "de", region: "DE" };
  return {
    id: "landing-preview.xlf",
    source_format: "xliff21",
    source_locale: enUs,
    target_locale: deDe,
    files: [
      {
        id: "f1",
        original_path: "checkout-flow.xlf",
        source_locale: enUs,
        target_locale: deDe,
        units: rows.map((row, idx) => ({
          id: `u${idx + 1}`,
          key: row.key,
          translate: true,
          segments: [
            {
              id: row.id,
              unit_id: `u${idx + 1}`,
              source: { parts: [{ kind: "text", value: row.source }] },
              target: { parts: [{ kind: "text", value: row.target }] },
              state: "translated",
            },
          ],
        })),
      },
    ],
  };
}

interface HeroMiniWorkbenchProps {
  onOpenFullStudio: () => void;
}

export function HeroMiniWorkbench({ onOpenFullStudio }: HeroMiniWorkbenchProps) {
  const [engine, setEngine] = useState<WasmEngineHandle | null>(null);
  const [rows, setRows] = useState<MiniSegment[]>(INITIAL_MINI_SEGMENTS);
  const [activeId, setActiveId] = useState<string>("s1");

  useEffect(() => {
    let alive = true;
    loadBifolioWasm()
      .then((handle) => {
        if (alive) setEngine(handle);
      })
      .catch(() => {
        // Handled cleanly in badge state
      });
    return () => {
      alive = false;
    };
  }, []);

  const lqaReport: LqaReport | null = useMemo(() => {
    if (!engine) return null;
    const res = engine.runLqa(buildMiniDoc(rows), DEMO_TBX_GLOSSARY);
    return res.ok && res.report ? res.report : null;
  }, [engine, rows]);

  const activeRow = rows.find((r) => r.id === activeId) || rows[0];

  const topMatch: MemoryFuzzyMatch | null = useMemo(() => {
    if (!engine || !activeRow) return null;
    const res = engine.fuzzyMatchMemory(activeRow.source, DEMO_TM_CANDIDATES, 60);
    return res.ok && Array.isArray(res.matches) && res.matches.length > 0 ? res.matches[0] : null;
  }, [engine, activeRow]);

  const updateTarget = (id: string, value: string) => {
    setRows((prev) => prev.map((r) => (r.id === id ? { ...r, target: value } : r)));
  };

  return (
    <div className="codex-frame" aria-label="Interactive WebAssembly localization preview">
      <div className="codex-topbar">
        <div className="codex-title-group">
          <span className="codex-filename">checkout-flow.xlf</span>
          <span className="codex-pair-badge">en-US → de-DE</span>
        </div>
        <span className={`wasm-badge${engine ? "" : " loading"}`} data-testid="hero-wasm-status">
          {engine ? `WASM ${engine.version} · ${engine.initMs} ms` : "Loading WASM engine..."}
        </span>
      </div>

      <div className="hero-workbench-caption">
        Live local demo with 3 seeded bugs: edit the German target or click Apply{" "}
        {topMatch ? `${topMatch.score}% ` : ""}TM to watch checks pass.
      </div>

      <div className="bilingual-head">
        <div>Folio</div>
        <div>Source (en-US)</div>
        <div>Target (de-DE · editable)</div>
      </div>

      {rows.map((row, idx) => {
        const unitId = `u${idx + 1}`;
        const segIssues =
          lqaReport?.issues.filter(
            (i) => i.segment_id === row.id && (!i.unit_id || i.unit_id === unitId)
          ) || [];
        return (
          <div
            key={row.id}
            className={`bilingual-row${activeId === row.id ? " active" : ""}`}
            onClick={() => setActiveId(row.id)}
          >
            <div className="seg-gutter">
              <span>§0{idx + 1}</span>
              <span
                className={`badge ${segIssues.length === 0 ? "badge-ok" : "badge-critical"}`}
                title={`${segIssues.length} LQA findings`}
              >
                {segIssues.length === 0 ? "OK" : `${segIssues.length}!`}
              </span>
            </div>
            <div className="seg-cell">
              <div className="seg-key">{row.key}</div>
              <div className="seg-source-text">
                {renderSourceRichText({ parts: [{ kind: "text", value: row.source }] })}
              </div>
            </div>
            <div className="seg-cell">
              <label htmlFor={`mini-target-${row.id}`} className="sr-only">
                Target segment {idx + 1}
              </label>
              <textarea
                id={`mini-target-${row.id}`}
                className="seg-target-input"
                rows={3}
                value={row.target}
                onFocus={() => setActiveId(row.id)}
                onChange={(e) => updateTarget(row.id, e.target.value)}
              />
            </div>
          </div>
        );
      })}

      <div className="tm-pane">
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: 10,
            flexWrap: "wrap",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <span
              className={`badge ${lqaReport?.passed ? "badge-ok" : "badge-info"}`}
              data-testid="hero-mqm-badge"
            >
              MQM{" "}
              {lqaReport
                ? `${lqaReport.mqm_score.toFixed(1)} / 100 (${lqaReport.passed ? "Pass" : "Gate Fail"})`
                : "—"}
            </span>
            <span
              className={`badge ${
                lqaReport && lqaReport.issues.length === 0 ? "badge-ok" : "badge-critical"
              }`}
            >
              {lqaReport ? `${lqaReport.issues.length} LQA findings` : "Checking..."}
            </span>
            {topMatch && (
              <span className="badge badge-ok">TM {topMatch.score}% match ready</span>
            )}
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            {topMatch && (
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => updateTarget(activeRow.id, topMatch.target)}
              >
                Apply {topMatch.score}% TM
              </button>
            )}
            <button type="button" className="btn btn-ink btn-sm" onClick={onOpenFullStudio}>
              Full Studio
            </button>
          </div>
        </div>

        {lqaReport && lqaReport.issues.length > 0 && (
          <div
            style={{
              marginTop: 10,
              display: "flex",
              flexDirection: "column",
              gap: 6,
              fontSize: "0.82rem",
            }}
          >
            {lqaReport.issues.slice(0, 3).map((issue, idx) => (
              <div
                key={`${issue.rule_id}-${issue.segment_id}-${idx}`}
                style={{ display: "flex", gap: 8, alignItems: "baseline" }}
              >
                <span className={`badge badge-${issue.severity}`}>{issue.rule_id}</span>
                <span>{issue.message}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
