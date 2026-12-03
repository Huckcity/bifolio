import { useState } from "react";
import type {
  EvalPluralResponse,
  Glossary,
  IcuParseResponse,
  LeverageReport,
  LqaIssue,
  LqaReport,
  PseudoLocalizeResponse,
  Segment,
  SegmentSrxResponse,
  TmMatch,
  TmUnit,
} from "../types/bifolio";
import { formatLocale, richTextToPlain } from "../types/bifolio";
import { desktopApi } from "../lib/tauriBridge";

export type InspectorTab = "tm" | "lqa" | "tbx" | "tools";

interface InspectorPanelProps {
  activeTab: InspectorTab;
  onTabChange: (tab: InspectorTab) => void;
  activeSegment: Segment | null;
  sourceLocale: string;
  targetLocale: string;
  tmDbPath: string;
  tmUnitCount: number;
  tmMatches: TmMatch[];
  leverageReport: LeverageReport | null;
  lqaReport: LqaReport | null;
  lqaRuleCount: number;
  sarifJson: string | null;
  glossary: Glossary | null;
  onLoadTmx: () => void;
  onAnalyzeLeverage: () => void;
  onLoadTbx: () => void;
  onRunLqa: () => void;
  onExportSarif: () => void;
  onApplyTextToActive: (text: string) => void;
  onApplySuggestionToSegment: (segmentId: string, suggestion: string) => void;
  onSelectSegmentById: (segmentId: string) => void;
}

export function InspectorPanel({
  activeTab,
  onTabChange,
  activeSegment,
  sourceLocale,
  targetLocale,
  tmDbPath,
  tmUnitCount,
  tmMatches,
  leverageReport,
  lqaReport,
  lqaRuleCount,
  sarifJson,
  glossary,
  onLoadTmx,
  onAnalyzeLeverage,
  onLoadTbx,
  onRunLqa,
  onExportSarif,
  onApplyTextToActive,
  onApplySuggestionToSegment,
  onSelectSegmentById,
}: InspectorPanelProps) {
  // Concordance search state
  const [concTerm, setConcTerm] = useState("");
  const [concUnits, setConcUnits] = useState<TmUnit[]>([]);
  const [concBusy, setConcBusy] = useState(false);

  // ICU / CLDR 49 / SRX / Pseudo lab state
  const [icuInput, setIcuInput] = useState(
    "{count, plural, one {# file remaining} other {# files remaining}}",
  );
  const [icuRes, setIcuRes] = useState<IcuParseResponse | null>(null);

  const [pluralLocale, setPluralLocale] = useState("pl");
  const [pluralValue, setPluralValue] = useState("2");
  const [pluralOrdinal, setPluralOrdinal] = useState(false);
  const [pluralRes, setPluralRes] = useState<EvalPluralResponse | null>(null);

  const [srxLocale, setSrxLocale] = useState("en-US");
  const [srxInput, setSrxInput] = useState(
    "Dr. Smith exported 3.5 MB to local disk. Every XLIFF 2.1 segment validated cleanly.",
  );
  const [srxRes, setSrxRes] = useState<SegmentSrxResponse | null>(null);

  const [pseudoInput, setPseudoInput] = useState("Save {count} files to %s before release");
  const [pseudoMode, setPseudoMode] = useState("expanded");
  const [pseudoRes, setPseudoRes] = useState<PseudoLocalizeResponse | null>(null);

  async function runConcordance(e: React.FormEvent) {
    e.preventDefault();
    if (!concTerm.trim()) return;
    setConcBusy(true);
    try {
      const res = await desktopApi.concordanceLocalTm(tmDbPath, concTerm.trim(), sourceLocale, 12);
      if (res.ok) setConcUnits(res.units);
    } finally {
      setConcBusy(false);
    }
  }

  async function runIcuParse() {
    setIcuRes(await desktopApi.parseIcuNative(icuInput));
  }

  async function runPluralEval() {
    setPluralRes(await desktopApi.evalPluralNative(pluralLocale, pluralValue, pluralOrdinal));
  }

  async function runSrxSegment() {
    setSrxRes(await desktopApi.segmentSrxNative(srxLocale, srxInput));
  }

  async function runPseudo() {
    setPseudoRes(await desktopApi.pseudoLocalizeNative(pseudoInput, pseudoMode));
  }

  const activeSourcePlain = activeSegment ? richTextToPlain(activeSegment.source).toLowerCase() : "";
  const matchingTerms =
    glossary?.entries.filter((entry) =>
      entry.terms.some(
        (t) =>
          !t.forbidden &&
          t.locale.language === sourceLocale.split("-")[0] &&
          activeSourcePlain.includes(t.term.toLowerCase()),
      ),
    ) ?? [];

  const issueCount = lqaReport?.issues.length ?? 0;

  return (
    <aside className="inspector-pane" aria-label="Bifolio Inspector">
      <div className="inspector-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "tm"}
          className={`inspector-tab ${activeTab === "tm" ? "active" : ""}`}
          onClick={() => onTabChange("tm")}
        >
          §02 TM ({tmMatches.length})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "lqa"}
          className={`inspector-tab ${activeTab === "lqa" ? "active" : ""}`}
          onClick={() => onTabChange("lqa")}
        >
          §03 LQA ({issueCount})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "tbx"}
          className={`inspector-tab ${activeTab === "tbx" ? "active" : ""}`}
          onClick={() => onTabChange("tbx")}
        >
          TBX ({glossary?.entries.length ?? 0})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === "tools"}
          className={`inspector-tab ${activeTab === "tools" ? "active" : ""}`}
          onClick={() => onTabChange("tools")}
        >
          §04 ICU/SRX
        </button>
      </div>

      <div className="inspector-body">
        {activeTab === "tm" && (
          <>
            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">§02 Local SQLite Translation Memory</h3>
                <span className="badge badge-indigo">{tmUnitCount.toLocaleString()} TUs</span>
              </div>
              <p className="muted-note mono">{tmDbPath}</p>
              <div className="form-row">
                <button type="button" className="btn btn-sm" onClick={onLoadTmx}>
                  Import .tmx File
                </button>
                <button type="button" className="btn btn-sm btn-indigo" onClick={onAnalyzeLeverage}>
                  Analyze Document Leverage
                </button>
              </div>
            </section>

            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">Fuzzy Matches for Active Segment</h3>
                <span className="mono muted-note">
                  {sourceLocale} → {targetLocale}
                </span>
              </div>
              {tmMatches.length === 0 ? (
                <p className="muted-note">
                  No SQLite TM hits above 55% for the selected segment. Import a .tmx file to index
                  local translation units on disk.
                </p>
              ) : (
                tmMatches.map((m, idx) => {
                  const trgPlain = richTextToPlain(m.target);
                  return (
                    <div key={`${m.unit_id}-${idx}`} className="tm-hit">
                      <div className="tm-hit-head">
                        <span className={`score-badge ${m.score >= 100 ? "" : "fuzzy"}`}>
                          {m.score}% {m.band}
                        </span>
                        <button
                          type="button"
                          className="btn btn-sm btn-primary"
                          onClick={() => onApplyTextToActive(trgPlain)}
                        >
                          Apply {m.score}% TM
                        </button>
                      </div>
                      <div className="tm-text-src">{richTextToPlain(m.source)}</div>
                      <div className="tm-text-trg">{trgPlain}</div>
                    </div>
                  );
                })
              )}
            </section>

            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">Concordance Search</h3>
              </div>
              <form className="form-row" onSubmit={runConcordance}>
                <input
                  type="text"
                  className="input-field"
                  placeholder="Search local SQLite TM terms…"
                  value={concTerm}
                  onChange={(e) => setConcTerm(e.target.value)}
                />
                <button type="submit" className="btn btn-sm" disabled={concBusy}>
                  {concBusy ? "Searching…" : "Search"}
                </button>
              </form>
              {concUnits.map((u) => (
                <div key={u.id} className="tm-hit">
                  <div className="tm-text-src">{richTextToPlain(u.source)}</div>
                  <div className="tm-text-trg">{richTextToPlain(u.target)}</div>
                </div>
              ))}
            </section>

            {leverageReport && (
              <section className="panel-card">
                <div className="panel-card-header">
                  <h3 className="panel-card-title">Document Leverage Analysis</h3>
                  <span className="badge badge-pass">
                    {leverageReport.estimated_savings_pct.toFixed(1)}% savings
                  </span>
                </div>
                <table className="ledger-table">
                  <thead>
                    <tr>
                      <th>Band</th>
                      <th className="num">Segs</th>
                      <th className="num">Words</th>
                      <th className="num">Weighted</th>
                    </tr>
                  </thead>
                  <tbody>
                    {leverageReport.buckets.map((b) => (
                      <tr key={b.band}>
                        <td className="mono">{b.band}</td>
                        <td className="num">{b.segments}</td>
                        <td className="num">{b.words}</td>
                        <td className="num">{b.weighted_words.toFixed(1)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            )}
          </>
        )}

        {activeTab === "lqa" && (
          <>
            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">§03 Deterministic LQA ({lqaRuleCount} Rules)</h3>
                {lqaReport && (
                  <span className={`badge ${lqaReport.passed ? "badge-pass" : "badge-fail"}`}>
                    MQM {lqaReport.mqm_score.toFixed(1)} / 100 (
                    {lqaReport.passed ? "Gate Pass" : "Gate Fail"})
                  </span>
                )}
              </div>
              <div className="form-row">
                <button type="button" className="btn btn-sm btn-primary" onClick={onRunLqa}>
                  Re-run 44-Rule LQA
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={!sarifJson}
                  onClick={onExportSarif}
                >
                  Export SARIF 2.1.0
                </button>
              </div>
            </section>

            {lqaReport && lqaReport.issues.length === 0 ? (
              <section className="panel-card">
                <p className="muted-note">
                  All {lqaReport.checked_segments} segments passed {lqaRuleCount} deterministic LQA
                  checks with an MQM score of 100.0 / 100.
                </p>
              </section>
            ) : (
              (lqaReport?.issues ?? []).map((issue: LqaIssue, idx: number) => (
                <div key={`${issue.rule_id}-${issue.segment_id}-${idx}`} className="lqa-card">
                  <div className="lqa-card-head">
                    <span
                      className={`seg-issue-pill ${
                        issue.severity === "warning" ? "warning" : ""
                      }`}
                    >
                      {issue.rule_id} · {issue.severity.toUpperCase()}
                    </span>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => onSelectSegmentById(issue.segment_id)}
                    >
                      Seg {issue.segment_id}
                    </button>
                  </div>
                  <div>{issue.message}</div>
                  <div className="muted-note mono">MQM: {issue.mqm}</div>
                  {issue.suggestion && (
                    <div className="form-row">
                      <button
                        type="button"
                        className="btn btn-sm btn-primary"
                        onClick={() =>
                          onApplySuggestionToSegment(issue.segment_id, issue.suggestion!)
                        }
                      >
                        Apply Suggested Fix
                      </button>
                    </div>
                  )}
                </div>
              ))
            )}
          </>
        )}

        {activeTab === "tbx" && (
          <>
            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">TBX v3 Terminology</h3>
                <button type="button" className="btn btn-sm" onClick={onLoadTbx}>
                  Load .tbx File
                </button>
              </div>
              {glossary ? (
                <p className="muted-note">
                  Active termbase: <strong>{glossary.name}</strong> ({glossary.entries.length}{" "}
                  concepts, source {formatLocale(glossary.source_locale)}).
                </p>
              ) : (
                <p className="muted-note">
                  No TBX termbase loaded. Load an ISO 30042 .tbx file to highlight approved and
                  forbidden terms during editing and LQA.
                </p>
              )}
            </section>

            {matchingTerms.length > 0 && (
              <section className="panel-card">
                <div className="panel-card-header">
                  <h3 className="panel-card-title">Hits in Active Segment</h3>
                </div>
                {matchingTerms.map((entry) => (
                  <div key={entry.id} className="term-card">
                    {entry.terms.map((t, idx) => (
                      <div key={idx} className="tm-hit-head">
                        <span>
                          <span className="mono">{formatLocale(t.locale)}</span> ·{" "}
                          <strong>{t.term}</strong>
                        </span>
                        {t.forbidden ? (
                          <span className="badge badge-fail">Do Not Use</span>
                        ) : t.locale.language === targetLocale.split("-")[0] ? (
                          <button
                            type="button"
                            className="btn btn-sm"
                            onClick={() => {
                              const cur = activeSegment
                                ? richTextToPlain(activeSegment.target)
                                : "";
                              onApplyTextToActive(cur ? `${cur} ${t.term}` : t.term);
                            }}
                          >
                            Insert
                          </button>
                        ) : (
                          <span className="badge badge-pass">Source</span>
                        )}
                      </div>
                    ))}
                  </div>
                ))}
              </section>
            )}

            {glossary && (
              <section className="panel-card">
                <div className="panel-card-header">
                  <h3 className="panel-card-title">All Termbase Concepts</h3>
                </div>
                {glossary.entries.map((entry) => (
                  <div key={entry.id} className="term-card">
                    <div className="mono muted-note">
                      {entry.id}
                      {entry.domain ? ` · ${entry.domain}` : ""}
                    </div>
                    {entry.terms.map((t, i) => (
                      <div key={i}>
                        <span className="mono">{formatLocale(t.locale)}:</span> {t.term}{" "}
                        {t.forbidden && <span className="badge badge-fail">Forbidden</span>}
                      </div>
                    ))}
                  </div>
                ))}
              </section>
            )}
          </>
        )}

        {activeTab === "tools" && (
          <>
            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">§04 ICU MessageFormat 1 &amp; 2 Parser</h3>
              </div>
              <textarea
                className="seg-textarea mono"
                value={icuInput}
                onChange={(e) => setIcuInput(e.target.value)}
              />
              <button type="button" className="btn btn-sm btn-primary" onClick={runIcuParse}>
                Parse ICU AST
              </button>
              {icuRes && (
                <pre className="code-box">
                  {JSON.stringify(
                    {
                      ok: icuRes.ok,
                      is_mf2: icuRes.is_mf2,
                      placeholders: icuRes.placeholders.map((p) => p.raw),
                      ast_nodes: icuRes.ast.length,
                      error: icuRes.error,
                    },
                    null,
                    2,
                  )}
                </pre>
              )}
            </section>

            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">CLDR 49 Plural Evaluator</h3>
              </div>
              <div className="form-row">
                <input
                  type="text"
                  className="input-field mono"
                  value={pluralLocale}
                  onChange={(e) => setPluralLocale(e.target.value)}
                  placeholder="Locale (e.g. pl, ar, ru)"
                />
                <input
                  type="text"
                  className="input-field mono"
                  value={pluralValue}
                  onChange={(e) => setPluralValue(e.target.value)}
                  placeholder="Exact value (e.g. 2, 1.50)"
                />
                <label className="form-row">
                  <input
                    type="checkbox"
                    checked={pluralOrdinal}
                    onChange={(e) => setPluralOrdinal(e.target.checked)}
                  />
                  <span>Ordinal</span>
                </label>
                <button type="button" className="btn btn-sm btn-indigo" onClick={runPluralEval}>
                  Evaluate
                </button>
              </div>
              {pluralRes && (
                <pre className="code-box">{JSON.stringify(pluralRes, null, 2)}</pre>
              )}
            </section>

            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">SRX 2.0 Sentence Segmenter</h3>
              </div>
              <div className="form-row">
                <input
                  type="text"
                  className="input-field mono"
                  value={srxLocale}
                  onChange={(e) => setSrxLocale(e.target.value)}
                />
                <button type="button" className="btn btn-sm" onClick={runSrxSegment}>
                  Segment
                </button>
              </div>
              <textarea
                className="seg-textarea"
                value={srxInput}
                onChange={(e) => setSrxInput(e.target.value)}
              />
              {srxRes && (
                <pre className="code-box">
                  {srxRes.segments.map((s, i) => `[${i + 1}] ${s.text}`).join("\n")}
                </pre>
              )}
            </section>

            <section className="panel-card">
              <div className="panel-card-header">
                <h3 className="panel-card-title">Deterministic Pseudo-Localizer</h3>
              </div>
              <div className="form-row">
                <select
                  className="select-field"
                  value={pseudoMode}
                  onChange={(e) => setPseudoMode(e.target.value)}
                >
                  <option value="expanded">Expanded (+45% accented)</option>
                  <option value="accented">Accented</option>
                  <option value="rtl">RTL Mirror</option>
                  <option value="bidi">RTL + Bidi Controls</option>
                  <option value="brackets">Brackets Only</option>
                </select>
                <button type="button" className="btn btn-sm" onClick={runPseudo}>
                  Transform
                </button>
              </div>
              <input
                type="text"
                className="input-field"
                value={pseudoInput}
                onChange={(e) => setPseudoInput(e.target.value)}
              />
              {pseudoRes && (
                <pre className="code-box">
                  {pseudoRes.transformed}
                  {"\n"}
                  Expansion: {(pseudoRes.expansion_actual * 100).toFixed(0)}%
                </pre>
              )}
            </section>
          </>
        )}
      </div>
    </aside>
  );
}
