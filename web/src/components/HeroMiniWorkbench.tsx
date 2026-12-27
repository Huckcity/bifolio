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

/** Plain wording for the mistakes seeded in the demo; anything else shows the engine's own text. */
function plainProblem(issue: { rule_id: string; message: string }): string {
  const quoted = [...issue.message.matchAll(/['"]([^'"]+)['"]/g)].map((m) => m[1]);
  if (issue.rule_id === "LQA-ICU-003" && quoted[0] && issue.message.includes("extra=[]")) {
    return `{${quoted[0]}} is missing from the translation, so the app has nowhere to show the number.`;
  }
  if (issue.rule_id === "LQA-TERM-002" && quoted.length >= 2) {
    return `The glossary doesn’t allow “${quoted[0]}”. Use “${quoted[1]}”.`;
  }
  if (issue.rule_id === "LQA-TERM-001" && quoted.length >= 2) {
    return `The glossary translates “${quoted[0]}” as “${quoted[1]}”, which isn’t in this line.`;
  }
  return issue.message;
}

const SEVERITY_WORDS: Record<string, string> = {
  critical: "Must fix",
  error: "Error",
  warning: "Check",
  info: "Note",
};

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
    <div className="codex-frame" aria-label="Try the editor on a short German translation">
      <div className="codex-topbar">
        <div className="codex-title-group">
          <span className="codex-filename">checkout-flow.xlf</span>
          <span className="codex-pair-badge">en-US → de-DE</span>
        </div>
        <span className={`wasm-badge${engine ? "" : " loading"}`} data-testid="hero-wasm-status">
          {engine ? "Checks running" : "Starting checks..."}
        </span>
      </div>

      <div className="hero-workbench-caption">
        Try it: this German translation has mistakes in it. Edit the text, or use the suggested
        match, and watch the problems clear.
      </div>

      <div className="bilingual-head">
        <div>Line</div>
        <div>English</div>
        <div>German (type here)</div>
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
                title={`${segIssues.length} problems`}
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
              Score{" "}
              {lqaReport
                ? `${lqaReport.mqm_score.toFixed(1)} / 100 (${lqaReport.passed ? "pass" : "needs work"})`
                : "—"}
            </span>
            <span
              className={`badge ${
                lqaReport && lqaReport.issues.length === 0 ? "badge-ok" : "badge-critical"
              }`}
            >
              {lqaReport ? `${lqaReport.issues.length} ${lqaReport.issues.length === 1 ? "problem" : "problems"}` : "Checking..."}
            </span>
            {topMatch && (
              <span className="badge badge-ok">{topMatch.score}% match from memory</span>
            )}
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            {topMatch && (
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => updateTarget(activeRow.id, topMatch.target)}
              >
                Use the match
              </button>
            )}
            <button type="button" className="btn btn-ink btn-sm" onClick={onOpenFullStudio}>
              Open the full editor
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
                <span className={`badge badge-${issue.severity}`}>{SEVERITY_WORDS[issue.severity] ?? issue.severity}</span>
                <span>{plainProblem(issue)}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
