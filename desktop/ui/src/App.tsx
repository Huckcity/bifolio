import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  BifolioDocument,
  Glossary,
  LeverageReport,
  LicenceStatusResponse,
  LqaIssue,
  LqaReport,
  Segment,
  TmMatch,
} from "./types/bifolio";
import { formatLocale, plainToRichText, richTextToPlain } from "./types/bifolio";
import { renderSourceRichText } from "./lib/richText";
import { desktopApi, isTauriRuntime } from "./lib/tauriBridge";
import { SAMPLE_DESKTOP_DOCUMENT, SAMPLE_GLOSSARY } from "./lib/demoFixture";
import { InspectorPanel, type InspectorTab } from "./components/InspectorPanel";
import { LicenceModal } from "./components/LicenceModal";
import { ReviewPackModal } from "./components/ReviewPackModal";

interface FlatSegmentRow {
  fileIdx: number;
  unitIdx: number;
  segIdx: number;
  fileId: string;
  unitKey?: string;
  segment: Segment;
}

const PRICING_URL = "https://bifolio.io/#pricing";
const DOCS_URL = "https://bifolio.io/docs";

export function App() {
  const [doc, setDoc] = useState<BifolioDocument>(() => structuredClone(SAMPLE_DESKTOP_DOCUMENT));
  const [filePath, setFilePath] = useState<string | null>(null);
  const [fileName, setFileName] = useState<string>("release-proof.xlf (Sample Proof Sheet)");
  const [dirty, setDirty] = useState(false);

  const [totalSegments, setTotalSegments] = useState(4);
  const [truncatedFree, setTruncatedFree] = useState(false);

  const [licence, setLicence] = useState<LicenceStatusResponse | null>(null);
  const [licenceModalOpen, setLicenceModalOpen] = useState(false);
  const [reviewPackModalOpen, setReviewPackModalOpen] = useState(false);

  const [tmDbPath, setTmDbPath] = useState<string>("~/.config/bifolio/desktop-tm.sqlite");
  const [tmUnitCount, setTmUnitCount] = useState<number>(0);
  const [tmMatches, setTmMatches] = useState<TmMatch[]>([]);
  const [leverageReport, setLeverageReport] = useState<LeverageReport | null>(null);

  const [glossary, setGlossary] = useState<Glossary | null>(SAMPLE_GLOSSARY);
  const [glossaryJson, setGlossaryJson] = useState<string | null>(() =>
    JSON.stringify(SAMPLE_GLOSSARY),
  );

  const [lqaReport, setLqaReport] = useState<LqaReport | null>(null);
  const [lqaRuleCount, setLqaRuleCount] = useState<number>(44);
  const [sarifJson, setSarifJson] = useState<string | null>(null);

  const [inspectorTab, setInspectorTab] = useState<InspectorTab>("lqa");
  const [activeSegmentId, setActiveSegmentId] = useState<string>("s1");
  const [searchQuery, setSearchQuery] = useState("");
  const [stateFilter, setStateFilter] = useState<"all" | "issues" | "untranslated" | "reviewed">(
    "all",
  );

  const [dragHover, setDragHover] = useState(false);
  const [banner, setBanner] = useState<{ kind: "info" | "warning" | "error"; text: string } | null>(
    null,
  );
  const [statusMessage, setStatusMessage] = useState<string>(
    "Native Rust engine ready — files stay strictly on local disk.",
  );

  const lqaTimerRef = useRef<number | null>(null);

  const flatRows = useMemo<FlatSegmentRow[]>(() => {
    const out: FlatSegmentRow[] = [];
    doc.files.forEach((file, fileIdx) => {
      file.units.forEach((unit, unitIdx) => {
        unit.segments.forEach((segment, segIdx) => {
          out.push({
            fileIdx,
            unitIdx,
            segIdx,
            fileId: file.id,
            unitKey: unit.key,
            segment,
          });
        });
      });
    });
    return out;
  }, [doc]);

  const issuesBySegment = useMemo(() => {
    const map = new Map<string, LqaIssue[]>();
    for (const issue of lqaReport?.issues ?? []) {
      const list = map.get(issue.segment_id) ?? [];
      list.push(issue);
      map.set(issue.segment_id, list);
    }
    return map;
  }, [lqaReport]);

  const activeRow = useMemo(
    () => flatRows.find((r) => r.segment.id === activeSegmentId) ?? flatRows[0] ?? null,
    [flatRows, activeSegmentId],
  );

  const visibleRows = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return flatRows.filter((row) => {
      if (stateFilter === "issues" && !(issuesBySegment.get(row.segment.id)?.length ?? 0)) {
        return false;
      }
      if (stateFilter === "untranslated") {
        const target = richTextToPlain(row.segment.target).trim();
        if (target.length > 0) return false;
      }
      if (stateFilter === "reviewed") {
        if (row.segment.state !== "reviewed" && row.segment.state !== "final") return false;
      }
      if (q) {
        const src = richTextToPlain(row.segment.source).toLowerCase();
        const trg = richTextToPlain(row.segment.target).toLowerCase();
        const key = (row.unitKey ?? "").toLowerCase();
        const id = row.segment.id.toLowerCase();
        return src.includes(q) || trg.includes(q) || key.includes(q) || id.includes(q);
      }
      return true;
    });
  }, [flatRows, searchQuery, stateFilter, issuesBySegment]);

  const sourceLocale = formatLocale(doc.source_locale, "en-US");
  const targetLocale = formatLocale(doc.target_locale, "de-DE");

  const runLqaCheck = useCallback(
    async (targetDoc: BifolioDocument, activeGlossaryJson: string | null) => {
      const res = await desktopApi.runNativeLqa(JSON.stringify(targetDoc), activeGlossaryJson);
      if (res.ok && res.report) {
        setLqaReport(res.report);
        setLqaRuleCount(res.rule_count);
        setSarifJson(res.sarif_json ?? null);
      } else if (res.error) {
        setBanner({ kind: "error", text: res.error });
      }
    },
    [],
  );

  const refreshTmMatches = useCallback(
    async (seg: Segment | null, db: string, srcLoc: string, trgLoc: string) => {
      if (!seg) {
        setTmMatches([]);
        return;
      }
      const srcPlain = richTextToPlain(seg.source).trim();
      if (!srcPlain) {
        setTmMatches([]);
        return;
      }
      const res = await desktopApi.queryLocalTm(db, srcPlain, 55, 6, srcLoc, trgLoc);
      if (res.ok) {
        setTmMatches(res.matches);
        setTmUnitCount(res.total_units_in_db);
      }
    },
    [],
  );

  const openPath = useCallback(
    async (path: string) => {
      const lower = path.toLowerCase();
      if (lower.endsWith(".tmx")) {
        const imported = await desktopApi.importLocalTmx(path, tmDbPath);
        if (imported.ok) {
          setTmDbPath(imported.db_path);
          setTmUnitCount(imported.total_units_in_db);
          setInspectorTab("tm");
          setBanner({
            kind: "info",
            text: `Imported ${imported.imported_units.toLocaleString()} translation units from ${path.split(/[\\/]/).pop()} (${imported.total_units_in_db.toLocaleString()} total in SQLite TM).`,
          });
          setStatusMessage(`SQLite TM updated: ${imported.total_units_in_db.toLocaleString()} TUs`);
        } else {
          setBanner({
            kind: imported.licence_required ? "warning" : "error",
            text: imported.error ?? "Failed to import TMX file.",
          });
          if (imported.licence_required) setLicenceModalOpen(true);
        }
        return;
      }

      if (lower.endsWith(".tbx")) {
        const loaded = await desktopApi.loadLocalTbx(path);
        if (loaded.ok && loaded.glossary) {
          setGlossary(loaded.glossary);
          setGlossaryJson(loaded.glossary_json ?? JSON.stringify(loaded.glossary));
          setInspectorTab("tbx");
          setBanner({
            kind: "info",
            text: `Loaded TBX termbase "${loaded.name}" (${loaded.entry_count} concepts).`,
          });
          await runLqaCheck(doc, loaded.glossary_json ?? JSON.stringify(loaded.glossary));
        } else {
          setBanner({ kind: "error", text: loaded.error ?? "Failed to load TBX termbase." });
        }
        return;
      }

      const opened = await desktopApi.openLocalFile(path);
      if (!opened.ok || !opened.document) {
        setBanner({
          kind: "error",
          text:
            opened.error ??
            "Could not parse segments from this file. Bifolio reads 19 localization formats including XLIFF 2.1/1.2, SDLXLIFF, MQXLIFF, PO, Fluent FTL, Android XML, Apple Strings, JSON, YAML, Properties, TMX, and TBX.",
        });
        return;
      }

      setDoc(opened.document);
      setFilePath(opened.path);
      setFileName(opened.file_name);
      setTotalSegments(opened.total_segments);
      setTruncatedFree(opened.truncated_free_tier);
      setDirty(false);
      setLeverageReport(null);

      const firstSeg = opened.document.files[0]?.units[0]?.segments[0]?.id ?? "";
      setActiveSegmentId(firstSeg);

      if (opened.truncated_free_tier) {
        setBanner({
          kind: "warning",
          text: `Loaded ${opened.returned_segments} of ${opened.total_segments} segments (Free tier limit is ${opened.free_limit}). Activate a Pro Ed25519 licence for unlimited segments.`,
        });
      } else {
        setBanner(null);
      }

      setStatusMessage(
        `Opened ${opened.file_name} (${opened.format ?? "auto"}, ${opened.returned_segments} segments)`,
      );
      await runLqaCheck(opened.document, glossaryJson);
    },
    [doc, glossaryJson, runLqaCheck, tmDbPath],
  );

  const handleOpenDialog = useCallback(async () => {
    const picked = await desktopApi.pickLocalizationFile();
    if (picked) {
      await openPath(picked);
    }
  }, [openPath]);

  const handleSave = useCallback(
    async (forceSaveAs = false) => {
      let targetPath = filePath;
      if (!targetPath || forceSaveAs) {
        const defaultName = fileName.replace(/\s*\(.*\)$/, "");
        targetPath = await desktopApi.pickSavePath(
          defaultName,
          ["xlf", "xliff", "sdlxliff", "mqxliff", "po", "pot", "ftl", "xml", "strings", "json", "yaml"],
          "Localization File",
        );
      }
      if (!targetPath) return;

      const res = await desktopApi.saveLocalFile(JSON.stringify(doc), targetPath);
      if (res.ok) {
        setFilePath(res.path);
        setFileName(res.path.split(/[\\/]/).pop() ?? fileName);
        setDirty(false);
        setStatusMessage(
          `Saved ${res.bytes_written.toLocaleString()} bytes to ${res.path} (${res.format ?? doc.source_format})`,
        );
        setBanner(null);
      } else {
        setBanner({ kind: "error", text: res.error ?? "Failed to save file." });
      }
    },
    [doc, fileName, filePath],
  );

  const handleImportTmxDialog = useCallback(async () => {
    const picked = await desktopApi.pickTmxFile();
    if (picked) {
      await openPath(picked);
    }
  }, [openPath]);

  const handleLoadTbxDialog = useCallback(async () => {
    const picked = await desktopApi.pickTbxFile();
    if (picked) {
      await openPath(picked);
    }
  }, [openPath]);

  const handleAnalyzeLeverage = useCallback(async () => {
    const res = await desktopApi.analyzeLeverage(JSON.stringify(doc), tmDbPath, 50);
    if (res.ok && res.report) {
      setLeverageReport(res.report);
      setTmUnitCount(res.total_units_in_db);
      setInspectorTab("tm");
      setStatusMessage(
        `Leverage analysis complete: ${res.report.estimated_savings_pct.toFixed(1)}% estimated savings.`,
      );
      setBanner(null);
    } else {
      setBanner({
        kind: res.licence_required ? "warning" : "error",
        text: res.error ?? "Leverage analysis failed.",
      });
      if (res.licence_required) setLicenceModalOpen(true);
    }
  }, [doc, tmDbPath]);

  const handleExportReviewPack = useCallback(
    async (format: "html" | "tsv" | "csv", reviewerName: string) => {
      const stem = (fileName.replace(/\s*\(.*\)$/, "").replace(/\.[^.]+$/, "") || "bifolio").trim();
      const outPath = await desktopApi.pickSavePath(
        `${stem}-review.${format}`,
        [format],
        `Bifolio Review Pack (.${format})`,
      );
      if (!outPath) return;

      const res = await desktopApi.exportReviewPack(
        JSON.stringify(doc),
        outPath,
        format,
        reviewerName || undefined,
      );
      if (res.ok) {
        setReviewPackModalOpen(false);
        setStatusMessage(
          `Exported ${format.toUpperCase()} review pack (${res.segment_count} segments, ${res.bytes_written.toLocaleString()} bytes) to ${res.out_path}`,
        );
        setBanner({
          kind: "info",
          text: `Review pack written to ${res.out_path} (${res.bytes_written.toLocaleString()} bytes).`,
        });
      } else {
        setReviewPackModalOpen(false);
        setBanner({
          kind: res.licence_required ? "warning" : "error",
          text: res.error ?? "Failed to export review pack.",
        });
        if (res.licence_required) setLicenceModalOpen(true);
      }
    },
    [doc, fileName],
  );

  const handleExportSarif = useCallback(async () => {
    if (!sarifJson) return;
    const stem = (fileName.replace(/\s*\(.*\)$/, "").replace(/\.[^.]+$/, "") || "bifolio").trim();
    const outPath = await desktopApi.pickSavePath(
      `${stem}.sarif.json`,
      ["json", "sarif"],
      "SARIF 2.1.0 Report",
    );
    if (!outPath) return;
    const saved = await desktopApi.saveTextFile(outPath, sarifJson);
    if (saved.ok) {
      setStatusMessage(`Exported SARIF 2.1.0 report (${saved.bytes_written.toLocaleString()} bytes) to ${saved.path}`);
    } else {
      setBanner({ kind: "error", text: saved.error ?? "Failed to save SARIF file." });
    }
  }, [fileName, sarifJson]);

  const updateSegment = useCallback(
    (
      segmentId: string,
      updater: (seg: Segment) => Segment,
    ) => {
      setDoc((prev) => {
        const next: BifolioDocument = {
          ...prev,
          files: prev.files.map((file) => ({
            ...file,
            units: file.units.map((unit) => ({
              ...unit,
              segments: unit.segments.map((seg) => (seg.id === segmentId ? updater(seg) : seg)),
            })),
          })),
        };
        if (lqaTimerRef.current !== null) {
          window.clearTimeout(lqaTimerRef.current);
        }
        lqaTimerRef.current = window.setTimeout(() => {
          void runLqaCheck(next, glossaryJson);
        }, 180);
        return next;
      });
      setDirty(true);
    },
    [glossaryJson, runLqaCheck],
  );

  const handleTargetChange = useCallback(
    (segmentId: string, newText: string) => {
      updateSegment(segmentId, (seg) => ({
        ...seg,
        target: plainToRichText(newText),
        state: newText.trim().length > 0 ? "translated" : "needs_translation",
      }));
    },
    [updateSegment],
  );

  const handleConfirmAndAdvance = useCallback(
    (segmentId: string) => {
      updateSegment(segmentId, (seg) => ({
        ...seg,
        state: "reviewed",
        approved: true,
      }));
      const idx = flatRows.findIndex((r) => r.segment.id === segmentId);
      if (idx >= 0 && idx + 1 < flatRows.length) {
        setActiveSegmentId(flatRows[idx + 1].segment.id);
      }
      setStatusMessage(`Confirmed segment ${segmentId} as Reviewed.`);
    },
    [flatRows, updateSegment],
  );

  const handleToggleLock = useCallback(
    (segmentId: string) => {
      updateSegment(segmentId, (seg) => ({
        ...seg,
        locked: !seg.locked,
      }));
    },
    [updateSegment],
  );

  const handleActivateLicence = useCallback(
    async (key: string) => {
      const res = await desktopApi.activateLicenceKey(key);
      setLicence(res);
      if (res.ok && filePath && truncatedFree) {
        await openPath(filePath);
      }
      return res;
    },
    [filePath, openPath, truncatedFree],
  );

  // Boot: load licence status, default SQLite TM path, startup file association, and initial LQA
  useEffect(() => {
    let mounted = true;
    (async () => {
      const [licStatus, defaultTm, startup] = await Promise.all([
        desktopApi.getLicenceStatus(),
        desktopApi.getDefaultTmDbPath(),
        desktopApi.getStartupFile(),
      ]);
      if (!mounted) return;
      setLicence(licStatus);
      setTmDbPath(defaultTm);

      if (startup) {
        await openPath(startup);
      } else {
        await runLqaCheck(SAMPLE_DESKTOP_DOCUMENT, JSON.stringify(SAMPLE_GLOSSARY));
      }
    })();
    return () => {
      mounted = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Refresh TM matches whenever active segment or TM database updates
  useEffect(() => {
    void refreshTmMatches(activeRow?.segment ?? null, tmDbPath, sourceLocale, targetLocale);
  }, [activeRow?.segment?.id, tmDbPath, sourceLocale, targetLocale, refreshTmMatches]);

  // Native menu bar & OS file-association events & drag-and-drop
  useEffect(() => {
    let unlistenMenu = () => {};
    let unlistenOpen = () => {};
    let unlistenDrop = () => {};

    (async () => {
      unlistenMenu = await desktopApi.onMenuAction((actionId) => {
        switch (actionId) {
          case "file.open":
            void handleOpenDialog();
            break;
          case "file.save":
            void handleSave(false);
            break;
          case "file.save_as":
            void handleSave(true);
            break;
          case "file.export_review_pack":
            setReviewPackModalOpen(true);
            break;
          case "file.load_tmx":
            void handleImportTmxDialog();
            break;
          case "file.load_tbx":
            void handleLoadTbxDialog();
            break;
          case "tools.run_lqa":
            setInspectorTab("lqa");
            void runLqaCheck(doc, glossaryJson);
            break;
          case "tools.leverage":
            void handleAnalyzeLeverage();
            break;
          case "tools.activate_licence":
            setLicenceModalOpen(true);
            break;
          case "help.docs":
            void desktopApi.openExternalUrl(DOCS_URL);
            break;
          case "help.pricing":
            void desktopApi.openExternalUrl(PRICING_URL);
            break;
        }
      });

      unlistenOpen = await desktopApi.onOpenFileRequest((path) => {
        void openPath(path);
      });

      unlistenDrop = await desktopApi.onNativeDragDrop(
        (hovering) => setDragHover(hovering),
        (paths) => {
          if (paths.length > 0) {
            void openPath(paths[0]);
          }
        },
      );
    })();

    return () => {
      unlistenMenu();
      unlistenOpen();
      unlistenDrop();
    };
  }, [
    doc,
    glossaryJson,
    handleAnalyzeLeverage,
    handleImportTmxDialog,
    handleLoadTbxDialog,
    handleOpenDialog,
    handleSave,
    openPath,
    runLqaCheck,
  ]);

  // Keyboard shortcuts
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void handleSave(e.shiftKey);
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void handleOpenDialog();
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "l") {
        e.preventDefault();
        setInspectorTab("lqa");
        void runLqaCheck(doc, glossaryJson);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [doc, glossaryJson, handleOpenDialog, handleSave, runLqaCheck]);

  const reviewedCount = flatRows.filter(
    (r) => r.segment.state === "reviewed" || r.segment.state === "final" || r.segment.approved,
  ).length;
  const issueCount = lqaReport?.issues.length ?? 0;

  return (
    <div
      className="desktop-shell"
      onDragOver={(e) => {
        if (!isTauriRuntime()) {
          e.preventDefault();
          setDragHover(true);
        }
      }}
      onDragLeave={() => {
        if (!isTauriRuntime()) setDragHover(false);
      }}
      onDrop={(e) => {
        if (!isTauriRuntime()) {
          e.preventDefault();
          setDragHover(false);
        }
      }}
    >
      {/* Top Masthead / Native Action Bar */}
      <header className="desktop-header">
        <div className="brand-cluster">
          <div className="brand-logo">
            <img src="./favicon.svg" alt="Bifolio mark" />
            <span className="brand-name">Bifolio</span>
          </div>
          <span className="brand-edition">Desktop v0.3.0</span>
        </div>

        <div className="toolbar-actions">
          <button type="button" className="btn btn-primary" onClick={() => void handleOpenDialog()}>
            Open File
          </button>
          <button type="button" className="btn" onClick={() => void handleSave(false)}>
            Save
          </button>
          <button type="button" className="btn" onClick={() => setReviewPackModalOpen(true)}>
            Review Pack
          </button>
          <span className="toolbar-divider" aria-hidden="true" />
          <button type="button" className="btn" onClick={() => void handleImportTmxDialog()}>
            Load TMX
          </button>
          <button type="button" className="btn" onClick={() => void handleLoadTbxDialog()}>
            Load TBX
          </button>
          <button
            type="button"
            className="btn btn-indigo"
            onClick={() => {
              setInspectorTab("lqa");
              void runLqaCheck(doc, glossaryJson);
            }}
          >
            Run 44-Rule LQA
          </button>
          <span className="toolbar-divider" aria-hidden="true" />
          <button
            type="button"
            className={`badge licence-pill ${licence?.active ? "badge-pass" : "badge-warn"}`}
            onClick={() => setLicenceModalOpen(true)}
            title="Inspect or activate offline Ed25519 licence"
          >
            {licence?.active ? `${licence.tier.toUpperCase()} LICENCE` : "FREE TIER · ACTIVATE"}
          </button>
        </div>
      </header>

      {/* Document & Live LQA Gate Strip */}
      <div>
        <div className="folio-strip">
          <div className="folio-meta">
            <span className="folio-file">
              {fileName}
              {dirty && <span className="dirty-dot" title="Unsaved local edits" />}
            </span>
            <span className="badge badge-indigo">
              {sourceLocale} → {targetLocale}
            </span>
            <span className="badge">{doc.source_format.toUpperCase()}</span>
            <span className="badge">
              {flatRows.length}
              {truncatedFree ? ` / ${totalSegments}` : ""} segs · {reviewedCount} reviewed
            </span>
          </div>

          <div className="folio-meta">
            {lqaReport && (
              <span className={`badge ${lqaReport.passed ? "badge-pass" : "badge-fail"}`}>
                MQM {lqaReport.mqm_score.toFixed(1)} / 100 ·{" "}
                {lqaReport.passed ? "Gate Pass" : `${issueCount} Active Issues`}
              </span>
            )}
            <span className="badge badge-pass">100% Local Native Engine</span>
          </div>
        </div>

        {banner && (
          <div className={`notice-banner ${banner.kind}`} role="status">
            <span>{banner.text}</span>
            <div className="notice-actions">
              {truncatedFree && (
                <button
                  type="button"
                  className="btn btn-sm btn-primary"
                  onClick={() => void desktopApi.openExternalUrl(PRICING_URL)}
                >
                  Upgrade to Pro (£290/yr)
                </button>
              )}
              <button type="button" className="btn btn-sm" onClick={() => setBanner(null)}>
                Dismiss
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Main Two-Pane Workbench */}
      <main className="workbench-body">
        {/* Left Pane: §01 Facing-Page Translation Grid */}
        <section className="grid-pane" aria-label="Bilingual Translation Grid">
          <div className="folio-section-bar">
            <div className="folio-heading-group">
              <span className="folio-marker">§01</span>
              <h1 className="folio-heading">Facing-Page Translation Folio</h1>
            </div>

            <div className="grid-filters">
              <input
                type="search"
                className="input-field"
                placeholder="Filter source, target, or key…"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
              />
              <select
                className="select-field"
                aria-label="Filter segments by status"
                value={stateFilter}
                onChange={(e) =>
                  setStateFilter(e.target.value as "all" | "issues" | "untranslated" | "reviewed")
                }
              >
                <option value="all">All Segments ({flatRows.length})</option>
                <option value="issues">With LQA Issues ({issuesBySegment.size})</option>
                <option value="untranslated">Untranslated</option>
                <option value="reviewed">Reviewed ({reviewedCount})</option>
              </select>
            </div>
          </div>

          <div className="bilingual-head">
            <div>Folio / ID</div>
            <div>Source ({sourceLocale})</div>
            <div>Target ({targetLocale})</div>
          </div>

          <div className="segment-scroll">
            {visibleRows.map((row, idx) => {
              const seg = row.segment;
              const segIssues = issuesBySegment.get(seg.id) ?? [];
              const hasError = segIssues.some(
                (i) => i.severity === "error" || i.severity === "critical",
              );
              const isActive = activeRow?.segment.id === seg.id;
              const targetText = richTextToPlain(seg.target);

              return (
                <div
                  key={`${row.fileId}-${seg.id}-${idx}`}
                  className={`bilingual-row ${isActive ? "active" : ""} ${
                    hasError ? "has-error" : ""
                  }`}
                  onClick={() => setActiveSegmentId(seg.id)}
                >
                  <div className="seg-id-cell">
                    <span className="seg-num">#{idx + 1}</span>
                    <span>{seg.id}</span>
                    <span className={`seg-state-chip ${seg.locked ? "locked" : seg.state}`}>
                      {seg.locked ? "locked" : seg.state.replace("_", " ")}
                    </span>
                    {typeof seg.match_score === "number" && (
                      <span className="mono">{seg.match_score}% TM</span>
                    )}
                  </div>

                  <div className="seg-source-cell">
                    {row.unitKey && <span className="seg-key-label">{row.unitKey}</span>}
                    <div>{renderSourceRichText(seg.source)}</div>
                  </div>

                  <div className="seg-target-cell">
                    <textarea
                      aria-label={`Target translation for segment ${seg.id}`}
                      className="seg-textarea"
                      disabled={Boolean(seg.locked)}
                      value={targetText}
                      onFocus={() => setActiveSegmentId(seg.id)}
                      onChange={(e) => handleTargetChange(seg.id, e.target.value)}
                      onKeyDown={(e) => {
                        if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                          e.preventDefault();
                          handleConfirmAndAdvance(seg.id);
                        }
                      }}
                    />

                    <div className="seg-row-footer">
                      <div className="seg-issue-pills">
                        {segIssues.map((issue, iIdx) => (
                          <span
                            key={`${issue.rule_id}-${iIdx}`}
                            className={`seg-issue-pill ${
                              issue.severity === "warning" ? "warning" : ""
                            }`}
                            title={issue.message}
                          >
                            {issue.rule_id}
                          </span>
                        ))}
                      </div>

                      <div className="seg-row-controls">
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={(e) => {
                            e.stopPropagation();
                            handleToggleLock(seg.id);
                          }}
                        >
                          {seg.locked ? "Unlock" : "Lock"}
                        </button>
                        <button
                          type="button"
                          className="btn btn-sm btn-indigo"
                          disabled={Boolean(seg.locked)}
                          onClick={(e) => {
                            e.stopPropagation();
                            handleConfirmAndAdvance(seg.id);
                          }}
                          title="Confirm segment and advance (Ctrl+Enter)"
                        >
                          Confirm
                        </button>
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        {/* Right Pane: TM / LQA / TBX / ICU-SRX Inspector */}
        <InspectorPanel
          activeTab={inspectorTab}
          onTabChange={setInspectorTab}
          activeSegment={activeRow?.segment ?? null}
          sourceLocale={sourceLocale}
          targetLocale={targetLocale}
          tmDbPath={tmDbPath}
          tmUnitCount={tmUnitCount}
          tmMatches={tmMatches}
          leverageReport={leverageReport}
          lqaReport={lqaReport}
          lqaRuleCount={lqaRuleCount}
          sarifJson={sarifJson}
          glossary={glossary}
          onLoadTmx={() => void handleImportTmxDialog()}
          onAnalyzeLeverage={() => void handleAnalyzeLeverage()}
          onLoadTbx={() => void handleLoadTbxDialog()}
          onRunLqa={() => void runLqaCheck(doc, glossaryJson)}
          onExportSarif={() => void handleExportSarif()}
          onApplyTextToActive={(text) => {
            if (activeRow) {
              handleTargetChange(activeRow.segment.id, text);
              setStatusMessage(`Applied translation to segment ${activeRow.segment.id}.`);
            }
          }}
          onApplySuggestionToSegment={(segmentId, suggestion) => {
            handleTargetChange(segmentId, suggestion);
            setActiveSegmentId(segmentId);
            setStatusMessage(`Applied LQA fix suggestion to segment ${segmentId}.`);
          }}
          onSelectSegmentById={(segmentId) => setActiveSegmentId(segmentId)}
        />
      </main>

      {/* Bottom Ledger Status Bar */}
      <footer className="desktop-footer">
        <div className="footer-group">
          <span>{statusMessage}</span>
        </div>
        <div className="footer-group">
          <span>Ctrl+O Open · Ctrl+S Save · Ctrl+Enter Confirm · Ctrl+L LQA</span>
          <span>Offline Ed25519 · Zero Telemetry</span>
        </div>
      </footer>

      {dragHover && (
        <div className="drop-overlay">
          <span className="folio-marker">DROP LOCALIZATION FILE</span>
          <h2>Release to open in Bifolio Desktop</h2>
          <p className="muted-note">
            Supports XLIFF 2.1/1.2, SDLXLIFF, MQXLIFF, PO/POT, Fluent FTL, TMX 1.4b, TBX v3, and 11
            additional formats.
          </p>
        </div>
      )}

      <LicenceModal
        open={licenceModalOpen}
        status={licence}
        onClose={() => setLicenceModalOpen(false)}
        onActivate={handleActivateLicence}
        onOpenPricing={() => void desktopApi.openExternalUrl(PRICING_URL)}
      />

      <ReviewPackModal
        open={reviewPackModalOpen}
        defaultStem={fileName.replace(/\s*\(.*\)$/, "").replace(/\.[^.]+$/, "") || "bifolio"}
        onClose={() => setReviewPackModalOpen(false)}
        onExport={handleExportReviewPack}
      />
    </div>
  );
}
