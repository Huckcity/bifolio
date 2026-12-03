import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DEFAULT_FLUENT_SAMPLE,
  DEFAULT_ICU_SAMPLE,
  DEFAULT_SRX_SAMPLES,
  DEMO_FILES,
  DEMO_TBX_GLOSSARY,
  DEMO_TM_CANDIDATES,
  type DemoFileSpec,
} from "../lib/samples";
import {
  formatLocale,
  loadBifolioWasm,
  richTextToPlain,
  type BifolioDocument,
  type EvalPluralResponse,
  type FluentParseResponse,
  type IcuParseResponse,
  type LqaIssue,
  type LqaResponse,
  type MemoryFuzzyMatch,
  type PseudoResponse,
  type RichText,
  type Segment,
  type SegmentState,
  type SegmentTextResponse,
  type WasmEngineHandle,
} from "../lib/wasm";

type StudioTab = "cat" | "icu" | "fluent" | "srx";

interface FlatRow {
  rowKey: string;
  fileIdx: number;
  unitIdx: number;
  segIdx: number;
  unitId: string;
  key: string;
  segment: Segment;
}

const STATE_CYCLE: SegmentState[] = ["initial", "translated", "reviewed", "final"];

const PLACEHOLDER_SPLIT_RE =
  /(\{\s*\$?[A-Za-z0-9_.-]+\s*\}|%(?:\d+\$)?[+#0 -]?(?:\d+)?(?:\.\d+)?(?:ll|l|h)?[sdifuxXo@%]|\{\{[^}]+\}\})/g;

function renderSourceRichText(rt: RichText) {
  return rt.parts.map((part, pIdx) => {
    if (part.kind === "tag") {
      const label = part.value.name
        ? `⟨${part.value.id}:${part.value.name}⟩`
        : `⟨${part.value.id}:${part.value.kind}⟩`;
      return (
        <span key={`tag-${pIdx}`} className="tag-pill" title={`Inline ${part.value.kind} tag`}>
          {label}
        </span>
      );
    }

    const chunks = part.value.split(PLACEHOLDER_SPLIT_RE);
    return chunks.map((chunk, cIdx) => {
      if (!chunk) return null;
      if (PLACEHOLDER_SPLIT_RE.test(chunk)) {
        PLACEHOLDER_SPLIT_RE.lastIndex = 0;
        return (
          <span key={`ph-${pIdx}-${cIdx}`} className="tag-pill placeholder">
            {chunk}
          </span>
        );
      }
      PLACEHOLDER_SPLIT_RE.lastIndex = 0;
      return <span key={`txt-${pIdx}-${cIdx}`}>{chunk}</span>;
    });
  });
}

function flattenDocument(doc: BifolioDocument | null): FlatRow[] {
  if (!doc) return [];
  const rows: FlatRow[] = [];
  doc.files.forEach((file, fileIdx) => {
    file.units.forEach((unit, unitIdx) => {
      unit.segments.forEach((segment, segIdx) => {
        rows.push({
          rowKey: `${file.id}:${unit.id}:${segment.id}`,
          fileIdx,
          unitIdx,
          segIdx,
          unitId: unit.id,
          key: unit.key || unit.id,
          segment,
        });
      });
    });
  });
  return rows;
}

function downloadTextFile(filename: string, content: string, mime = "text/plain;charset=utf-8") {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

export function StudioPage() {
  const [engine, setEngine] = useState<WasmEngineHandle | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<StudioTab>("cat");

  // CAT Editor state
  const [selectedSampleId, setSelectedSampleId] = useState<string>(DEMO_FILES[0].id);
  const [currentFilename, setCurrentFilename] = useState<string>(DEMO_FILES[0].filename);
  const [doc, setDoc] = useState<BifolioDocument | null>(null);
  const [inspectMeta, setInspectMeta] = useState<{
    format?: string;
    totalSegments: number;
    returnedSegments: number;
    truncatedFreeTier: boolean;
    freeLimit: number;
    error?: string;
  } | null>(null);
  const [activeSegId, setActiveSegId] = useState<string | null>(null);
  const [useGlossary, setUseGlossary] = useState<boolean>(true);
  const [glossaryXml, setGlossaryXml] = useState<string>(DEMO_TBX_GLOSSARY);
  const [showGlossaryEditor, setShowGlossaryEditor] = useState<boolean>(false);
  const [showPasteDrawer, setShowPasteDrawer] = useState<boolean>(false);
  const [pasteFilename, setPasteFilename] = useState<string>("custom.xlf");
  const [pasteContent, setPasteContent] = useState<string>("");
  const [showPseudo, setShowPseudo] = useState<boolean>(false);
  const [pseudoMode, setPseudoMode] = useState<string>("accented");
  const [sevFilter, setSevFilter] = useState<string>("all");
  const [showSarifPreview, setShowSarifPreview] = useState<boolean>(false);
  const [exportStatus, setExportStatus] = useState<string | null>(null);

  // ICU & CLDR 49 tab state
  const [icuInput, setIcuInput] = useState<string>(DEFAULT_ICU_SAMPLE);
  const [pluralLocale, setPluralLocale] = useState<string>("pl");
  const [pluralValue, setPluralValue] = useState<string>("2");
  const [pluralOrdinal, setPluralOrdinal] = useState<boolean>(false);

  // Fluent tab state
  const [fluentInput, setFluentInput] = useState<string>(DEFAULT_FLUENT_SAMPLE);

  // SRX & Pseudo tab state
  const [srxLocale, setSrxLocale] = useState<string>("en-US");
  const [srxText, setSrxText] = useState<string>(DEFAULT_SRX_SAMPLES["en-US"]);
  const [pseudoSandboxText, setPseudoSandboxText] = useState<string>(
    "Open workspace and verify {count} files (%1$s) before release."
  );

  const textareaRefs = useRef<Record<string, HTMLTextAreaElement | null>>({});

  useEffect(() => {
    let alive = true;
    loadBifolioWasm()
      .then((handle) => {
        if (alive) setEngine(handle);
      })
      .catch((err) => {
        if (alive) {
          setEngineError(
            err instanceof Error ? err.message : "Failed to initialize WebAssembly engine."
          );
        }
      });
    return () => {
      alive = false;
    };
  }, []);

  const loadSourceIntoEditor = useCallback(
    (filename: string, content: string, sampleId?: string) => {
      if (!engine) return;
      const res = engine.inspectFile(filename, content);
      setCurrentFilename(filename);
      if (sampleId) setSelectedSampleId(sampleId);
      setInspectMeta({
        format: res.format,
        totalSegments: res.total_segments,
        returnedSegments: res.returned_segments,
        truncatedFreeTier: res.truncated_free_tier,
        freeLimit: res.free_limit,
        error: res.error,
      });
      if (res.ok && res.document) {
        setDoc(res.document);
        const flat = flattenDocument(res.document);
        setActiveSegId(flat[0]?.rowKey ?? null);
      } else {
        setDoc(null);
        setActiveSegId(null);
      }
      setExportStatus(null);
    },
    [engine]
  );

  useEffect(() => {
    if (engine && !doc && !inspectMeta) {
      loadSourceIntoEditor(DEMO_FILES[0].filename, DEMO_FILES[0].content, DEMO_FILES[0].id);
    }
  }, [engine, doc, inspectMeta, loadSourceIntoEditor]);

  // Global Alt+P shortcut for Pseudo-L10n toggle
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.altKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setShowPseudo((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const rows = useMemo(() => flattenDocument(doc), [doc]);

  const lqaResult: LqaResponse | null = useMemo(() => {
    if (!engine || !doc) return null;
    return engine.runLqa(doc, useGlossary ? glossaryXml : null);
  }, [engine, doc, useGlossary, glossaryXml]);

  const activeRow = useMemo(
    () => rows.find((r) => r.rowKey === activeSegId) || rows[0] || null,
    [rows, activeSegId]
  );

  const tmMatches: MemoryFuzzyMatch[] = useMemo(() => {
    if (!engine || !activeRow) return [];
    const srcText = richTextToPlain(activeRow.segment.source);
    const res = engine.fuzzyMatchMemory(srcText, DEMO_TM_CANDIDATES, 50);
    return res.ok ? res.matches : [];
  }, [engine, activeRow]);

  const icuResult: IcuParseResponse | null = useMemo(() => {
    if (!engine) return null;
    return engine.parseIcu(icuInput);
  }, [engine, icuInput]);

  const pluralResult: EvalPluralResponse | null = useMemo(() => {
    if (!engine) return null;
    return engine.evalPlural(pluralLocale, pluralValue, pluralOrdinal);
  }, [engine, pluralLocale, pluralValue, pluralOrdinal]);

  const fluentResult: FluentParseResponse | null = useMemo(() => {
    if (!engine) return null;
    return engine.parseFluent(fluentInput);
  }, [engine, fluentInput]);

  const srxResult: SegmentTextResponse | null = useMemo(() => {
    if (!engine) return null;
    return engine.segmentText(srxLocale, srxText);
  }, [engine, srxLocale, srxText]);

  const pseudoSandboxResults: PseudoResponse[] = useMemo(() => {
    if (!engine) return [];
    return ["accented", "expanded", "rtl", "bidi"].map((mode) =>
      engine.pseudoLocalize(pseudoSandboxText, mode)
    );
  }, [engine, pseudoSandboxText]);

  const updateSegment = (
    fileIdx: number,
    unitIdx: number,
    segIdx: number,
    updater: (seg: Segment) => Segment
  ) => {
    setDoc((prev) => {
      if (!prev) return prev;
      const nextFiles = prev.files.map((f, fI) => {
        if (fI !== fileIdx) return f;
        return {
          ...f,
          units: f.units.map((u, uI) => {
            if (uI !== unitIdx) return u;
            return {
              ...u,
              segments: u.segments.map((s, sI) => (sI === segIdx ? updater(s) : s)),
            };
          }),
        };
      });
      return { ...prev, files: nextFiles };
    });
  };

  const handleTargetChange = (row: FlatRow, text: string) => {
    updateSegment(row.fileIdx, row.unitIdx, row.segIdx, (seg) => ({
      ...seg,
      target: { parts: text ? [{ kind: "text", value: text }] : [] },
      state: text.trim() ? (seg.state === "initial" ? "translated" : seg.state) : "initial",
    }));
  };

  const handleCycleState = (row: FlatRow) => {
    const idx = STATE_CYCLE.indexOf(row.segment.state);
    const nextState = STATE_CYCLE[(idx + 1) % STATE_CYCLE.length];
    updateSegment(row.fileIdx, row.unitIdx, row.segIdx, (seg) => ({
      ...seg,
      state: nextState,
      approved: nextState === "reviewed" || nextState === "final",
    }));
  };

  const handleConfirmAndNext = (rowIndex: number) => {
    const row = rows[rowIndex];
    if (!row) return;
    updateSegment(row.fileIdx, row.unitIdx, row.segIdx, (seg) => ({
      ...seg,
      state: "reviewed",
      approved: true,
    }));
    const nextRow = rows[rowIndex + 1];
    if (nextRow) {
      setActiveSegId(nextRow.rowKey);
      setTimeout(() => {
        textareaRefs.current[nextRow.rowKey]?.focus();
      }, 0);
    }
  };

  const handleFileUpload = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const content = typeof reader.result === "string" ? reader.result : "";
      loadSourceIntoEditor(file.name, content, "custom");
    };
    reader.readAsText(file);
    e.target.value = "";
  };

  const handleLoadSample = (spec: DemoFileSpec) => {
    loadSourceIntoEditor(spec.filename, spec.content, spec.id);
    setActiveTab("cat");
  };

  const handleExportNative = () => {
    if (!engine || !doc) return;
    const res = engine.exportFile(doc, "auto");
    if (res.ok && res.content) {
      const outName = currentFilename.includes(".")
        ? currentFilename.replace(/\.([^.]+)$/, ".edited.$1")
        : `${currentFilename}.${res.extension || "xlf"}`;
      downloadTextFile(outName, res.content);
      setExportStatus(`Exported ${outName} (${res.content.length} bytes).`);
    } else {
      setExportStatus(res.error || "Could not export file.");
    }
  };

  const handleDownloadSarif = () => {
    if (!lqaResult?.sarif_json) return;
    downloadTextFile(`${currentFilename}.sarif.json`, lqaResult.sarif_json, "application/json");
  };

  const filteredIssues: LqaIssue[] = useMemo(() => {
    const issues = lqaResult?.report?.issues || [];
    if (sevFilter === "all") return issues;
    return issues.filter((i) => i.severity === sevFilter);
  }, [lqaResult, sevFilter]);

  return (
    <div className="studio-shell">
      <div className="container">
        <div className="studio-toolbar">
          <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
            <h1 style={{ fontSize: "1.45rem" }}>Bifolio Browser Studio</h1>
            <span
              className={`wasm-badge${engine ? "" : " loading"}`}
              data-testid="studio-wasm-status"
            >
              {engine
                ? `WASM ${engine.version} · ${lqaResult?.rule_count ?? 44} LQA rules · ${engine.initMs} ms`
                : "Initializing WASM..."}
            </span>
          </div>

          <div className="tab-bar" role="tablist" aria-label="Studio tools">
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "cat"}
              className={`tab-btn${activeTab === "cat" ? " active" : ""}`}
              onClick={() => setActiveTab("cat")}
            >
              Bilingual CAT &amp; LQA
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "icu"}
              className={`tab-btn${activeTab === "icu" ? " active" : ""}`}
              onClick={() => setActiveTab("icu")}
            >
              ICU &amp; CLDR 49 Sandbox
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "fluent"}
              className={`tab-btn${activeTab === "fluent" ? " active" : ""}`}
              onClick={() => setActiveTab("fluent")}
            >
              Fluent .ftl Inspector
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "srx"}
              className={`tab-btn${activeTab === "srx" ? " active" : ""}`}
              onClick={() => setActiveTab("srx")}
            >
              SRX 2.0 &amp; Pseudo-L10n
            </button>
          </div>
        </div>

        {engineError && (
          <div className="alert-box error" style={{ marginBottom: 16 }}>
            WebAssembly initialization failed: {engineError}
          </div>
        )}

        {activeTab === "cat" && (
          <>
            <div className="sample-strip" aria-label="Seeded sample files and upload controls">
              <span className="field-label" style={{ marginBottom: 0, marginRight: 4 }}>
                Seeded Files:
              </span>
              {DEMO_FILES.map((spec) => (
                <button
                  key={spec.id}
                  type="button"
                  className={`sample-pill${selectedSampleId === spec.id ? " active" : ""}`}
                  onClick={() => handleLoadSample(spec)}
                >
                  {spec.label} ({spec.formatLabel})
                </button>
              ))}

              <label className="btn btn-ghost btn-sm" style={{ cursor: "pointer" }}>
                Upload File
                <input
                  type="file"
                  accept=".xlf,.xliff,.sdlxliff,.mqxliff,.po,.pot,.ftl,.xml,.json,.arb,.strings,.xcstrings,.yaml,.yml,.properties,.tmx,.tbx"
                  style={{ display: "none" }}
                  onChange={handleFileUpload}
                />
              </label>

              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => setShowPasteDrawer((v) => !v)}
              >
                {showPasteDrawer ? "Hide Paste Box" : "Paste Raw File"}
              </button>

              <button
                type="button"
                className={`btn btn-sm ${showPseudo ? "btn-primary" : "btn-ghost"}`}
                onClick={() => setShowPseudo((v) => !v)}
                title="Shortcut: Alt+P"
              >
                Pseudo-L10n (Alt+P): {showPseudo ? "ON" : "OFF"}
              </button>
            </div>

            {showPasteDrawer && (
              <div className="panel-card" style={{ marginBottom: 16 }}>
                <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "flex-end" }}>
                  <div style={{ flex: "1 1 220px" }}>
                    <label htmlFor="paste-filename" className="field-label">
                      Filename (detects format)
                    </label>
                    <input
                      id="paste-filename"
                      className="text-input"
                      value={pasteFilename}
                      onChange={(e) => setPasteFilename(e.target.value)}
                    />
                  </div>
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    onClick={() => {
                      if (pasteContent.trim()) {
                        loadSourceIntoEditor(pasteFilename || "pasted.xlf", pasteContent, "custom");
                        setShowPasteDrawer(false);
                      }
                    }}
                  >
                    Inspect Pasted Content
                  </button>
                </div>
                <textarea
                  aria-label="Paste raw localization file content"
                  className="text-area code-area"
                  placeholder="Paste XLIFF 2.1, Gettext PO, Fluent .ftl, Android strings.xml, or JSON here..."
                  value={pasteContent}
                  onChange={(e) => setPasteContent(e.target.value)}
                />
              </div>
            )}

            {inspectMeta?.truncatedFreeTier && (
              <div className="alert-box warn" style={{ marginBottom: 16 }}>
                Free browser tier displays the first {inspectMeta.freeLimit} of{" "}
                {inspectMeta.totalSegments} segments in {currentFilename}. Upgrade to a Pro Seat
                (£290/yr) for unlimited offline CLI and workbench segment processing.
              </div>
            )}

            {inspectMeta?.error && (
              <div className="alert-box error" style={{ marginBottom: 16 }}>
                Format error in {currentFilename}: {inspectMeta.error}
              </div>
            )}

            <div className="studio-main-grid">
              <div className="codex-frame">
                <div className="codex-topbar">
                  <div className="codex-title-group">
                    <span className="codex-filename">{currentFilename}</span>
                    <span className="codex-pair-badge">
                      {formatLocale(doc?.source_locale, "en")} →{" "}
                      {formatLocale(doc?.target_locale, "de")}
                    </span>
                    <span className="badge">{rows.length} segments</span>
                  </div>

                  <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                    {showPseudo && (
                      <select
                        aria-label="Pseudo-localization mode"
                        className="select-input"
                        style={{ width: "auto", padding: "4px 8px", fontSize: "0.78rem" }}
                        value={pseudoMode}
                        onChange={(e) => setPseudoMode(e.target.value)}
                      >
                        <option value="accented">Accented</option>
                        <option value="expanded">Expanded (+45%)</option>
                        <option value="rtl">RTL Mirror</option>
                        <option value="bidi">RTL + Bidi Controls</option>
                      </select>
                    )}
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={handleExportNative}
                      disabled={!doc}
                    >
                      Export Native File
                    </button>
                  </div>
                </div>

                {exportStatus && (
                  <div className="alert-box ok" style={{ margin: 10 }}>
                    {exportStatus}
                  </div>
                )}

                <div className="bilingual-head">
                  <div>Folio</div>
                  <div>Source ({formatLocale(doc?.source_locale, "en")})</div>
                  <div>
                    Target ({formatLocale(doc?.target_locale, "de")} · Ctrl+Enter confirm &amp;
                    next)
                  </div>
                </div>

                {rows.map((row, idx) => {
                  const segId = row.segment.id;
                  const segIssues =
                    lqaResult?.report?.issues.filter(
                      (i) => i.segment_id === segId && (!i.unit_id || i.unit_id === row.unitId)
                    ) || [];
                  const targetPlain = richTextToPlain(row.segment.target);
                  const pseudoOut =
                    showPseudo && engine
                      ? engine.pseudoLocalize(richTextToPlain(row.segment.source), pseudoMode)
                      : null;

                  return (
                    <div
                      key={row.rowKey}
                      className={`bilingual-row${activeRow?.rowKey === row.rowKey ? " active" : ""}`}
                      onClick={() => setActiveSegId(row.rowKey)}
                    >
                      <div className="seg-gutter">
                        <span>§{String(idx + 1).padStart(2, "0")}</span>
                        <button
                          type="button"
                          className={`badge ${
                            row.segment.state === "reviewed" || row.segment.state === "final"
                              ? "badge-ok"
                              : row.segment.state === "translated"
                                ? "badge-info"
                                : "badge-warning"
                          }`}
                          style={{ cursor: "pointer", fontSize: "0.66rem", padding: "2px 5px" }}
                          onClick={(e) => {
                            e.stopPropagation();
                            handleCycleState(row);
                          }}
                          title="Click to cycle segment review state"
                        >
                          {row.segment.state}
                        </button>
                        {segIssues.length > 0 && (
                          <span className="badge badge-critical">{segIssues.length} LQA</span>
                        )}
                      </div>

                      <div className="seg-cell">
                        <div className="seg-key">{row.key}</div>
                        <div className="seg-source-text">
                          {renderSourceRichText(row.segment.source)}
                        </div>
                        {pseudoOut?.ok && (
                          <div className="pseudo-preview-box">
                            <strong>Pseudo ({pseudoMode}):</strong> {pseudoOut.transformed}
                          </div>
                        )}
                      </div>

                      <div className="seg-cell">
                        <label htmlFor={`cat-target-${row.unitId}-${segId}`} className="field-label">
                          Target ({row.unitId} · {segId})
                        </label>
                        <textarea
                          id={`cat-target-${row.unitId}-${segId}`}
                          data-testid={`cat-target-${idx + 1}`}
                          ref={(el) => {
                            textareaRefs.current[row.rowKey] = el;
                          }}
                          className="seg-target-input"
                          rows={2}
                          value={targetPlain}
                          onFocus={() => setActiveSegId(row.rowKey)}
                          onChange={(e) => handleTargetChange(row, e.target.value)}
                          onKeyDown={(e) => {
                            if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                              e.preventDefault();
                              handleConfirmAndNext(idx);
                            }
                          }}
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
                    <div className="field-label" style={{ marginBottom: 0 }}>
                      In-Browser Translation Memory Suggestions (Active:{" "}
                      {activeRow?.key || "none"})
                    </div>
                    <span className="badge badge-info">
                      {tmMatches.length} match{tmMatches.length === 1 ? "" : "es"} ≥ 50%
                    </span>
                  </div>

                  {tmMatches.length === 0 ? (
                    <p style={{ fontSize: "0.84rem", color: "var(--ink-muted)", marginTop: 8 }}>
                      No translation memory match above 50% for the active segment.
                    </p>
                  ) : (
                    <div className="tm-match-list">
                      {tmMatches.slice(0, 3).map((m) => (
                        <div key={m.unit_id} className="tm-match-item">
                          <div style={{ minWidth: 0, flex: 1 }}>
                            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 4 }}>
                              <span
                                className={`badge ${
                                  m.score >= 95
                                    ? "badge-ok"
                                    : m.score >= 75
                                      ? "badge-info"
                                      : "badge-warning"
                                }`}
                              >
                                {m.score}% ({m.band})
                              </span>
                              {m.domain && <span className="badge">{m.domain}</span>}
                              {m.diff_hints.slice(0, 3).map((hint, hIdx) => (
                                <span key={hIdx} className="badge">
                                  {hint}
                                </span>
                              ))}
                            </div>
                            <div style={{ fontSize: "0.82rem", color: "var(--ink-muted)" }}>
                              {m.source}
                            </div>
                            <div style={{ fontSize: "0.88rem", fontWeight: 500, marginTop: 2 }}>
                              {m.target}
                            </div>
                          </div>
                          {activeRow && (
                            <button
                              type="button"
                              className="btn btn-ghost btn-sm"
                              onClick={() => handleTargetChange(activeRow, m.target)}
                            >
                              Insert
                            </button>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              <aside className="rail-panel" aria-label="Live LQA diagnostics rail">
                <div className="rail-header">
                  <strong>Live LQA Diagnostics</strong>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => setShowSarifPreview((v) => !v)}
                    >
                      {showSarifPreview ? "Hide SARIF" : "View SARIF"}
                    </button>
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={!lqaResult?.sarif_json}
                      onClick={handleDownloadSarif}
                    >
                      Export SARIF
                    </button>
                  </div>
                </div>

                <div className="rail-body">
                  <div className="mqm-meter">
                    <div>
                      <div className="field-label" style={{ marginBottom: 2 }}>
                        MQM Quality Score
                      </div>
                      <div className="mqm-score-num" data-testid="studio-mqm-score">
                        {lqaResult?.report ? `${lqaResult.report.mqm_score.toFixed(1)}` : "—"}
                      </div>
                    </div>
                    <span
                      className={`badge ${lqaResult?.report?.passed ? "badge-ok" : "badge-critical"}`}
                    >
                      {lqaResult?.report?.passed ? "PASS (≥ 95)" : "GATE FAIL"}
                    </span>
                  </div>

                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    {["all", "critical", "error", "warning"].map((sev) => (
                      <button
                        key={sev}
                        type="button"
                        className={`sample-pill${sevFilter === sev ? " active" : ""}`}
                        onClick={() => setSevFilter(sev)}
                      >
                        {sev.toUpperCase()} (
                        {sev === "all"
                          ? lqaResult?.report?.issues.length ?? 0
                          : lqaResult?.report?.counts_by_severity?.[sev] ?? 0}
                        )
                      </button>
                    ))}
                  </div>

                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 8,
                      padding: "8px 10px",
                      background: "var(--paper)",
                      border: "1px solid var(--border-subtle)",
                    }}
                  >
                    <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.84rem" }}>
                      <input
                        type="checkbox"
                        checked={useGlossary}
                        onChange={(e) => setUseGlossary(e.target.checked)}
                      />
                      TBX v3 Termbase ({lqaResult?.glossary_entries ?? 0} concepts)
                    </label>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => setShowGlossaryEditor((v) => !v)}
                    >
                      {showGlossaryEditor ? "Hide TBX" : "Edit TBX"}
                    </button>
                  </div>

                  {showGlossaryEditor && (
                    <textarea
                      aria-label="TBX v3 glossary XML"
                      className="text-area code-area"
                      value={glossaryXml}
                      onChange={(e) => setGlossaryXml(e.target.value)}
                    />
                  )}

                  {showSarifPreview && lqaResult?.sarif_json && (
                    <pre className="json-viewer" data-testid="sarif-preview">
                      {lqaResult.sarif_json}
                    </pre>
                  )}

                  <div className="issue-list" data-testid="studio-lqa-issues">
                    {filteredIssues.length === 0 ? (
                      <div className="alert-box ok">
                        Zero LQA issues in this filter across{" "}
                        {lqaResult?.report?.checked_segments ?? 0} checked segments.
                      </div>
                    ) : (
                      filteredIssues.map((issue, idx) => (
                        <button
                          key={`${issue.rule_id}-${issue.segment_id}-${idx}`}
                          type="button"
                          className={`issue-card sev-${issue.severity}`}
                          onClick={() => {
                            const matched = rows.find(
                              (r) =>
                                r.segment.id === issue.segment_id &&
                                (!issue.unit_id || r.unitId === issue.unit_id)
                            );
                            if (matched) {
                              setActiveSegId(matched.rowKey);
                              textareaRefs.current[matched.rowKey]?.focus();
                            }
                          }}
                        >
                          <div
                            style={{
                              display: "flex",
                              justifyContent: "space-between",
                              gap: 6,
                              marginBottom: 4,
                              flexWrap: "wrap",
                            }}
                          >
                            <span className={`badge badge-${issue.severity}`}>{issue.rule_id}</span>
                            <span className="badge">
                              {issue.unit_id ? `${issue.unit_id}:${issue.segment_id}` : issue.segment_id} · {issue.mqm}
                            </span>
                          </div>
                          <div style={{ fontSize: "0.86rem", lineHeight: 1.45 }}>
                            {issue.message}
                          </div>
                          {issue.suggestion && (
                            <div
                              style={{
                                marginTop: 4,
                                fontSize: "0.78rem",
                                color: "var(--indigo)",
                                fontFamily: "var(--font-mono)",
                              }}
                            >
                              Suggestion: {issue.suggestion}
                            </div>
                          )}
                        </button>
                      ))
                    )}
                  </div>
                </div>
              </aside>
            </div>
          </>
        )}

        {activeTab === "icu" && (
          <div className="sandbox-grid">
            <div className="panel-card">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                <h2 style={{ fontSize: "1.35rem" }}>ICU MessageFormat 1 &amp; 2 Parser</h2>
                <span className={`badge ${icuResult?.ok ? "badge-ok" : "badge-critical"}`}>
                  {icuResult?.ok ? (icuResult.is_mf2 ? "Valid MF2" : "Valid MF1") : "Syntax Error"}
                </span>
              </div>

              <div>
                <label htmlFor="icu-sandbox-input" className="field-label">
                  ICU Message Source
                </label>
                <textarea
                  id="icu-sandbox-input"
                  className="text-area code-area"
                  value={icuInput}
                  onChange={(e) => setIcuInput(e.target.value)}
                />
              </div>

              {icuResult && !icuResult.ok && icuResult.error && (
                <div className="alert-box error">{icuResult.error}</div>
              )}

              <div>
                <div className="field-label">
                  Extracted Placeholders ({icuResult?.placeholders.length ?? 0})
                </div>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  {(icuResult?.placeholders || []).map((ph, idx) => (
                    <span key={idx} className="badge badge-info">
                      {ph.name || ph.raw} · {ph.kind}
                    </span>
                  ))}
                </div>
              </div>

              <div>
                <div className="field-label">Parsed AST (JSON)</div>
                <pre className="json-viewer" data-testid="icu-ast-output">
                  {JSON.stringify(icuResult?.ast ?? [], null, 2)}
                </pre>
              </div>
            </div>

            <div className="panel-card">
              <h2 style={{ fontSize: "1.35rem" }}>CLDR 49 Plural &amp; Ordinal Evaluator</h2>

              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
                <div>
                  <label htmlFor="plural-locale" className="field-label">
                    BCP-47 Locale
                  </label>
                  <select
                    id="plural-locale"
                    className="select-input"
                    value={pluralLocale}
                    onChange={(e) => setPluralLocale(e.target.value)}
                  >
                    <option value="en">en (English)</option>
                    <option value="pl">pl (Polish)</option>
                    <option value="ar">ar (Arabic — 6 categories)</option>
                    <option value="ru">ru (Russian)</option>
                    <option value="fr">fr (French — compact c=6)</option>
                    <option value="de">de (German)</option>
                    <option value="ja">ja (Japanese)</option>
                    <option value="cy">cy (Welsh)</option>
                  </select>
                </div>

                <div>
                  <label htmlFor="plural-value" className="field-label">
                    Exact Decimal / Compact Value
                  </label>
                  <input
                    id="plural-value"
                    className="text-input mono"
                    value={pluralValue}
                    onChange={(e) => setPluralValue(e.target.value)}
                    placeholder="e.g. 0, 1, 1.0, 2, 5, 1.2c6"
                  />
                </div>
              </div>

              <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "0.9rem" }}>
                <input
                  type="checkbox"
                  checked={pluralOrdinal}
                  onChange={(e) => setPluralOrdinal(e.target.checked)}
                />
                Evaluate ordinal rules (1st, 2nd, 3rd) instead of cardinal rules
              </label>

              {pluralResult?.ok ? (
                <div className="mqm-meter" data-testid="cldr-plural-result">
                  <div>
                    <div className="field-label" style={{ marginBottom: 2 }}>
                      CLDR 49 Category ({pluralResult.locale} ·{" "}
                      {pluralResult.ordinal ? "ordinal" : "cardinal"})
                    </div>
                    <div className="mqm-score-num">{pluralResult.category}</div>
                  </div>
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap", justifyContent: "flex-end" }}>
                    {pluralResult.required_categories.map((cat) => (
                      <span
                        key={cat}
                        className={`badge ${cat === pluralResult.category ? "badge-ok" : ""}`}
                      >
                        {cat}
                      </span>
                    ))}
                  </div>
                </div>
              ) : (
                <div className="alert-box error">{pluralResult?.error || "Invalid input"}</div>
              )}

              {pluralResult?.operands && (
                <div>
                  <div className="field-label">LDML Plural Operands</div>
                  <pre className="json-viewer">
                    {JSON.stringify(pluralResult.operands, null, 2)}
                  </pre>
                </div>
              )}
            </div>
          </div>
        )}

        {activeTab === "fluent" && (
          <div className="sandbox-grid">
            <div className="panel-card">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <h2 style={{ fontSize: "1.35rem" }}>Mozilla Fluent 1.0 (.ftl) Source</h2>
                <span className={`badge ${fluentResult?.ok ? "badge-ok" : "badge-critical"}`}>
                  {fluentResult?.ok
                    ? `Valid · ${fluentResult.messages.length} messages · ${fluentResult.terms.length} terms`
                    : `${fluentResult?.diagnostics.length ?? 0} diagnostics`}
                </span>
              </div>
              <textarea
                aria-label="Fluent FTL source"
                className="text-area code-area"
                style={{ minHeight: 260 }}
                value={fluentInput}
                onChange={(e) => setFluentInput(e.target.value)}
              />
            </div>

            <div className="panel-card">
              <h2 style={{ fontSize: "1.35rem" }}>Parsed Messages, Terms &amp; Diagnostics</h2>
              <pre className="json-viewer" style={{ maxHeight: 360 }}>
                {JSON.stringify(fluentResult, null, 2)}
              </pre>
            </div>
          </div>
        )}

        {activeTab === "srx" && (
          <div className="sandbox-grid">
            <div className="panel-card">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                <h2 style={{ fontSize: "1.35rem" }}>LISA SRX 2.0 Segmenter</h2>
                <select
                  aria-label="SRX Locale"
                  className="select-input"
                  style={{ width: "auto" }}
                  value={srxLocale}
                  onChange={(e) => {
                    const next = e.target.value;
                    setSrxLocale(next);
                    if (DEFAULT_SRX_SAMPLES[next]) setSrxText(DEFAULT_SRX_SAMPLES[next]);
                  }}
                >
                  {Object.keys(DEFAULT_SRX_SAMPLES).map((loc) => (
                    <option key={loc} value={loc}>
                      {loc}
                    </option>
                  ))}
                </select>
              </div>

              <textarea
                aria-label="Paragraph to segment"
                className="text-area"
                rows={4}
                value={srxText}
                onChange={(e) => setSrxText(e.target.value)}
              />

              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {(srxResult?.matched_rules || []).map((rule) => (
                  <span key={rule} className="badge badge-info">
                    Rule: {rule}
                  </span>
                ))}
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                {(srxResult?.segments || []).map((seg, idx) => (
                  <div
                    key={idx}
                    style={{
                      padding: "9px 11px",
                      background: "var(--white)",
                      border: "1px solid var(--border-strong)",
                    }}
                  >
                    <div className="seg-key">
                      §{String(idx + 1).padStart(2, "0")} · bytes [{seg.start_byte}..{seg.end_byte}]
                    </div>
                    <div>{seg.text}</div>
                  </div>
                ))}
              </div>
            </div>

            <div className="panel-card">
              <h2 style={{ fontSize: "1.35rem" }}>Deterministic Pseudo-L10n &amp; RTL Stress</h2>
              <div>
                <label htmlFor="pseudo-sandbox-input" className="field-label">
                  Source UI String
                </label>
                <input
                  id="pseudo-sandbox-input"
                  className="text-input"
                  value={pseudoSandboxText}
                  onChange={(e) => setPseudoSandboxText(e.target.value)}
                />
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                {pseudoSandboxResults.map((res) => (
                  <div
                    key={res.mode}
                    style={{
                      padding: "10px 12px",
                      background: "var(--white)",
                      border: "1px solid var(--border-strong)",
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        gap: 8,
                        marginBottom: 4,
                      }}
                    >
                      <span className="badge badge-info">{res.mode.toUpperCase()}</span>
                      <span className="badge">
                        {Math.round(res.expansion_actual * 100)}% length ·{" "}
                        {res.preserved_placeholders.length} preserved
                      </span>
                    </div>
                    <div
                      className="mono"
                      dir={res.mode === "rtl" || res.mode === "bidi" ? "rtl" : "ltr"}
                      style={{ fontSize: "0.86rem", wordBreak: "break-word" }}
                    >
                      {res.transformed}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
