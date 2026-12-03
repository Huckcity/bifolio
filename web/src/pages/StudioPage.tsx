import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { startCheckout } from "../lib/billing";
import { renderSourceRichText } from "../lib/richText";
import { readQueryParam, type AppRoute, type NavigateOptions } from "../lib/router";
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

interface StudioPageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
}

const STATE_CYCLE: SegmentState[] = ["initial", "translated", "reviewed", "final"];

const SUPPORTED_FORMATS_LIST =
  "XLIFF 2.1/2.0/1.2 (.xlf, .xliff), Trados (.sdlxliff), memoQ (.mqxliff), GNU Gettext (.po, .pot), Mozilla Fluent (.ftl), Android XML (.xml), Apple (.strings, .xcstrings), JSON / ARB (.json, .arb), YAML (.yaml, .yml), Java Properties (.properties), TMX 1.4b (.tmx), and TBX v3 (.tbx)";

const UNSUPPORTED_BINARY_EXTS = new Set([
  "docx",
  "doc",
  "pdf",
  "xlsx",
  "xls",
  "pptx",
  "ppt",
  "zip",
  "tar",
  "gz",
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "mp4",
  "exe",
  "dmg",
]);

function getExtension(filename: string): string {
  const parts = filename.toLowerCase().split(".");
  return parts.length > 1 ? parts[parts.length - 1] : "";
}

function flattenDocument(doc: BifolioDocument | null): FlatRow[] {
  if (!doc || !Array.isArray(doc.files)) return [];
  const rows: FlatRow[] = [];
  doc.files.forEach((file, fileIdx) => {
    (file.units || []).forEach((unit, unitIdx) => {
      (unit.segments || []).forEach((segment, segIdx) => {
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

function escapeRegExp(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

const INSERT_ONLY_RULES = new Set([
  "LQA-ICU-003",
  "LQA-PH-001",
  "LQA-PH-004",
  "LQA-PH-005",
  "LQA-TERM-001",
  "LQA-TERM-003",
]);

function applySuggestionToTarget(currentTarget: string, issue: LqaIssue): string {
  const suggestion = (issue.suggestion || "").trim();
  if (!suggestion) return currentTarget;

  // 1. Forbidden glossary term: replace the forbidden term quoted in the message
  if (issue.rule_id === "LQA-TERM-002") {
    const forbiddenMatch = issue.message.match(/Forbidden glossary term ['"]([^'"]+)['"]/i);
    if (forbiddenMatch?.[1]) {
      const re = new RegExp(escapeRegExp(forbiddenMatch[1]), "gi");
      if (re.test(currentTarget)) {
        return currentTarget.replace(re, suggestion);
      }
    }
  }

  // 2. Direct target excerpt replacement ONLY when the excerpt is a specific sub-span (not the whole segment)
  if (
    !INSERT_ONLY_RULES.has(issue.rule_id) &&
    issue.target_excerpt &&
    issue.target_excerpt.trim().length > 0 &&
    issue.target_excerpt.trim() !== currentTarget.trim() &&
    currentTarget.includes(issue.target_excerpt)
  ) {
    return currentTarget.replace(issue.target_excerpt, suggestion);
  }

  // 3. Empty target
  if (!currentTarget.trim()) {
    return suggestion;
  }

  // 4. Avoid duplicating an already-present token
  if (currentTarget.includes(suggestion)) {
    return currentTarget;
  }

  // 5. Missing placeholder, tag, or required term: insert cleanly before trailing punctuation
  const trailingPunct = currentTarget.match(/([.!?…]+)\s*$/);
  if (trailingPunct && trailingPunct.index !== undefined) {
    const head = currentTarget.slice(0, trailingPunct.index).trimEnd();
    return `${head} ${suggestion}${trailingPunct[1]}`;
  }
  return `${currentTarget.trimEnd()} ${suggestion}`;
}

export function StudioPage({ onNavigate }: StudioPageProps) {
  const [engine, setEngine] = useState<WasmEngineHandle | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<StudioTab>(() => {
    const qTab = readQueryParam("tab");
    if (qTab === "icu" || qTab === "fluent" || qTab === "srx" || qTab === "cat") return qTab;
    return "cat";
  });

  const initialSample = useMemo<DemoFileSpec>(() => {
    const qSample = readQueryParam("sample");
    if (qSample) {
      const found = DEMO_FILES.find((s) => s.id === qSample || s.filename === qSample);
      if (found) return found;
    }
    return DEMO_FILES[0];
  }, []);

  // CAT Editor state
  const [selectedSampleId, setSelectedSampleId] = useState<string>(initialSample.id);
  const [currentFilename, setCurrentFilename] = useState<string>(initialSample.filename);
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
  const [checkoutBusy, setCheckoutBusy] = useState<boolean>(false);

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
      setCurrentFilename(filename);
      if (sampleId) setSelectedSampleId(sampleId);
      setExportStatus(null);

      const ext = getExtension(filename);
      if (UNSUPPORTED_BINARY_EXTS.has(ext)) {
        setInspectMeta({
          totalSegments: 0,
          returnedSegments: 0,
          truncatedFreeTier: false,
          freeLimit: engine.freeLimit,
          error: `Unsupported file format (.${ext}). Bifolio Browser Studio inspects plain-text localization formats: ${SUPPORTED_FORMATS_LIST}.`,
        });
        setDoc(null);
        setActiveSegId(null);
        return;
      }

      try {
        const res = engine.inspectFile(filename, content);
        const flat = res.ok && res.document ? flattenDocument(res.document) : [];

        if (!res.ok || !res.document || flat.length === 0) {
          const reason = res.error
            ? res.error
            : `No translatable segments were found in ${filename}.`;
          setInspectMeta({
            format: res.format,
            totalSegments: res.total_segments || 0,
            returnedSegments: 0,
            truncatedFreeTier: false,
            freeLimit: res.free_limit || engine.freeLimit,
            error: `${reason} Supported formats: ${SUPPORTED_FORMATS_LIST}.`,
          });
          setDoc(null);
          setActiveSegId(null);
          return;
        }

        setInspectMeta({
          format: res.format,
          totalSegments: res.total_segments,
          returnedSegments: res.returned_segments,
          truncatedFreeTier: res.truncated_free_tier,
          freeLimit: res.free_limit,
          error: undefined,
        });
        setDoc(res.document);
        setActiveSegId(flat[0]?.rowKey ?? null);
      } catch (err) {
        const msg = err instanceof Error ? err.message : "Failed to parse file.";
        setInspectMeta({
          totalSegments: 0,
          returnedSegments: 0,
          truncatedFreeTier: false,
          freeLimit: engine.freeLimit,
          error: `${msg} Supported formats: ${SUPPORTED_FORMATS_LIST}.`,
        });
        setDoc(null);
        setActiveSegId(null);
      }
    },
    [engine]
  );

  useEffect(() => {
    if (engine && !doc && !inspectMeta) {
      loadSourceIntoEditor(initialSample.filename, initialSample.content, initialSample.id);
    }
  }, [engine, doc, inspectMeta, initialSample, loadSourceIntoEditor]);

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
    return res.ok && Array.isArray(res.matches) ? res.matches : [];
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

  const handleApplyIssueSuggestion = (issue: LqaIssue) => {
    const matched = rows.find(
      (r) => r.segment.id === issue.segment_id && (!issue.unit_id || r.unitId === issue.unit_id)
    );
    if (!matched || !issue.suggestion) return;
    const currentText = richTextToPlain(matched.segment.target);
    const updatedText = applySuggestionToTarget(currentText, issue);
    handleTargetChange(matched, updatedText);
    setActiveSegId(matched.rowKey);
    setTimeout(() => {
      textareaRefs.current[matched.rowKey]?.focus();
    }, 0);
  };

  const handleFileUpload = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const ext = getExtension(file.name);
    if (UNSUPPORTED_BINARY_EXTS.has(ext)) {
      loadSourceIntoEditor(file.name, "", "custom");
      e.target.value = "";
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const content = typeof reader.result === "string" ? reader.result : "";
      loadSourceIntoEditor(file.name, content, "custom");
    };
    reader.onerror = () => {
      setInspectMeta({
        totalSegments: 0,
        returnedSegments: 0,
        truncatedFreeTier: false,
        freeLimit: engine?.freeLimit ?? 500,
        error: `Could not read ${file.name}. Supported formats: ${SUPPORTED_FORMATS_LIST}.`,
      });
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

  const handleBuyPro = async () => {
    setCheckoutBusy(true);
    await startCheckout("pro");
    setCheckoutBusy(false);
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
          <div className="studio-toolbar-row">
            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              <h1 style={{ fontSize: "1.35rem" }}>Bifolio Browser Studio</h1>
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

          {activeTab === "cat" && (
            <div
              className="studio-controls-row"
              aria-label="Seeded sample files and upload controls"
            >
              <label htmlFor="studio-sample-select" className="sr-only">
                Choose a seeded sample file
              </label>
              <select
                id="studio-sample-select"
                data-testid="studio-sample-select"
                className="select-input"
                style={{ width: "auto", minWidth: 250, padding: "6px 10px", fontSize: "0.84rem" }}
                value={selectedSampleId}
                onChange={(e) => {
                  const spec = DEMO_FILES.find((s) => s.id === e.target.value);
                  if (spec) handleLoadSample(spec);
                }}
              >
                {DEMO_FILES.map((spec) => (
                  <option key={spec.id} value={spec.id}>
                    {spec.label} ({spec.formatLabel})
                  </option>
                ))}
                {selectedSampleId === "custom" && (
                  <option value="custom">{currentFilename} (Uploaded)</option>
                )}
              </select>

              <label className="btn btn-ghost btn-sm" style={{ cursor: "pointer" }}>
                Upload File
                <input
                  data-testid="studio-file-upload"
                  type="file"
                  accept=".xlf,.xliff,.sdlxliff,.mqxliff,.po,.pot,.ftl,.xml,.json,.arb,.strings,.xcstrings,.yaml,.yml,.properties,.tmx,.tbx"
                  style={{ display: "none" }}
                  onChange={handleFileUpload}
                />
              </label>

              <span className="local-trust-pill" data-testid="studio-local-guarantee">
                100% local WebAssembly — files never leave your browser
              </span>

              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => setShowPasteDrawer((v) => !v)}
              >
                {showPasteDrawer ? "Hide Paste" : "Paste"}
              </button>

              <button
                type="button"
                className={`btn btn-sm ${showPseudo ? "btn-ink" : "btn-ghost"}`}
                onClick={() => setShowPseudo((v) => !v)}
                title="Shortcut: Alt+P"
              >
                Pseudo-L10n: {showPseudo ? "ON" : "OFF"}
              </button>
            </div>
          )}
        </div>

        {engineError && (
          <div className="alert-box error" style={{ marginBottom: 16 }}>
            WebAssembly initialization failed: {engineError}
          </div>
        )}

        {activeTab === "cat" && (
          <>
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
                  placeholder="Paste XLIFF 2.1, Trados SDLXLIFF, Gettext PO, Fluent .ftl, Android strings.xml, or JSON here..."
                  value={pasteContent}
                  onChange={(e) => setPasteContent(e.target.value)}
                />
              </div>
            )}

            {inspectMeta?.truncatedFreeTier && (
              <div
                className="alert-box warn"
                style={{
                  marginBottom: 16,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 12,
                  flexWrap: "wrap",
                }}
              >
                <span>
                  Showing {inspectMeta.freeLimit} of {inspectMeta.totalSegments} segments — unlock
                  unlimited files &amp; SQLite TMX in Pro CLI.
                </span>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  disabled={checkoutBusy}
                  onClick={handleBuyPro}
                >
                  Buy Pro (£290/yr)
                </button>
              </div>
            )}

            {inspectMeta?.error && (
              <div
                className="alert-box error"
                data-testid="studio-format-error"
                role="alert"
                style={{ marginBottom: 16 }}
              >
                <strong>Could not open {currentFilename}:</strong> {inspectMeta.error}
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
                      className="btn btn-primary btn-sm"
                      data-testid="studio-export-native"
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
                    (lqaResult?.report?.issues || []).filter(
                      (i) => i.segment_id === segId && (!i.unit_id || i.unit_id === row.unitId)
                    );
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
                        <label htmlFor={`cat-target-${row.unitId}-${segId}`} className="sr-only">
                          Target ({row.unitId} · {segId})
                        </label>
                        <textarea
                          id={`cat-target-${row.unitId}-${segId}`}
                          data-testid={`cat-target-${idx + 1}`}
                          ref={(el) => {
                            textareaRefs.current[row.rowKey] = el;
                          }}
                          className="seg-target-input"
                          rows={3}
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
                              {(m.diff_hints ?? []).slice(0, 3).map((hint, hIdx) => (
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

                  <div className="tm-pro-note">
                    <span>Load your own .tmx memory (105k+ segments in local SQLite) in Pro CLI.</span>
                    <a
                      href="/#pricing"
                      onClick={(e) => {
                        e.preventDefault();
                        onNavigate("/", { hash: "pricing" });
                      }}
                    >
                      View Pro CLI (£290/yr)
                    </a>
                  </div>
                </div>
              </div>

              <aside className="rail-panel" aria-label="Live LQA diagnostics rail">
                <div className="rail-header">
                  <strong>Live LQA Diagnostics</strong>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => setShowSarifPreview((v) => !v)}
                  >
                    {showSarifPreview ? "Hide SARIF" : "View SARIF"}
                  </button>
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

                  <div className="sev-filter-grid" role="group" aria-label="Filter LQA issues by severity">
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

                  <div className="pro-callout-bar">
                    <span>Batch SARIF &amp; GitHub Actions gate in Pro CLI — £290/yr</span>
                    <button
                      type="button"
                      className="btn btn-ink btn-sm"
                      disabled={checkoutBusy}
                      onClick={handleBuyPro}
                    >
                      Buy Pro
                    </button>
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
                        <div
                          key={`${issue.rule_id}-${issue.segment_id}-${idx}`}
                          className={`issue-card sev-${issue.severity}`}
                        >
                          <div
                            className="issue-card-focus"
                            role="button"
                            tabIndex={0}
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
                            onKeyDown={(e) => {
                              if (e.key === "Enter" || e.key === " ") {
                                e.preventDefault();
                                const matched = rows.find(
                                  (r) =>
                                    r.segment.id === issue.segment_id &&
                                    (!issue.unit_id || r.unitId === issue.unit_id)
                                );
                                if (matched) {
                                  setActiveSegId(matched.rowKey);
                                  textareaRefs.current[matched.rowKey]?.focus();
                                }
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
                                {issue.unit_id ? `${issue.unit_id}:${issue.segment_id}` : issue.segment_id} ·{" "}
                                {issue.mqm}
                              </span>
                            </div>
                            <div style={{ fontSize: "0.86rem", lineHeight: 1.45 }}>
                              {issue.message}
                            </div>
                          </div>

                          {issue.suggestion && (
                            <div className="issue-card-suggestion-row">
                              <span className="issue-card-suggestion-text">
                                Suggestion: {issue.suggestion}
                              </span>
                              <button
                                type="button"
                                className="btn btn-ghost btn-sm"
                                data-testid={`apply-suggestion-${issue.rule_id}-${issue.segment_id}`}
                                onClick={() => handleApplyIssueSuggestion(issue)}
                              >
                                Apply
                              </button>
                            </div>
                          )}
                        </div>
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
                  Extracted Placeholders ({(icuResult?.placeholders || []).length})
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
                    {(pluralResult.required_categories || []).map((cat) => (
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
                    ? `Valid · ${(fluentResult.messages || []).length} messages · ${(fluentResult.terms || []).length} terms`
                    : `${(fluentResult?.diagnostics || []).length} diagnostics`}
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
                        {(res.preserved_placeholders || []).length} preserved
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
