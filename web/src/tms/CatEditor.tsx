import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { renderSourceRichText } from "../lib/richText";
import {
  TmsApiError,
  TmsClient,
  triggerTextDownload,
  type DocumentRecord,
  type ProjectRecord,
  type ProjectWsHandle,
  type QueryTmResponse,
  type RunLqaResponse,
  type SegmentDetailResponse,
  type SegmentIcuResponse,
  type SegmentRecord,
  type ServerTmUnit,
  type TmsRole,
  type WsEvent,
} from "../lib/tmsApi";
import { richTextToPlain, type LqaIssue, type SegmentState } from "../lib/wasm";

interface CatEditorProps {
  client: TmsClient;
  userRole: TmsRole;
  userEmail: string;
  project: ProjectRecord;
  document: DocumentRecord;
  onBackToDashboard: () => void;
}

type SidebarTab = "tm" | "lqa" | "icu" | "history";

function formatFolioIndex(index: number): string {
  return `§${String(index + 1).padStart(2, "0")}`;
}

function stateBadgeClass(state: SegmentState, approved: boolean, locked: boolean): string {
  if (locked) return "badge badge-warning";
  if (approved || state === "reviewed" || state === "final" || state === "signed_off") {
    return "badge badge-ok";
  }
  if (state === "translated") return "badge badge-info";
  return "badge";
}

function stateLabel(state: SegmentState, approved: boolean, locked: boolean): string {
  if (locked) return "Locked";
  if (approved) return "Approved";
  switch (state) {
    case "initial":
      return "New";
    case "needs_translation":
      return "Draft";
    case "translated":
      return "Translated";
    case "needs_review":
      return "Needs Review";
    case "reviewed":
      return "Reviewed";
    case "final":
      return "Final";
    case "signed_off":
      return "Signed Off";
    case "locked":
      return "Locked";
    default:
      return state;
  }
}

export function CatEditor({
  client,
  userRole,
  userEmail,
  project,
  document: doc,
  onBackToDashboard,
}: CatEditorProps) {
  const canReview = userRole === "admin" || userRole === "manager" || userRole === "reviewer";
  const targetLocale = doc.target_locale || project.target_locales[0] || "de-DE";

  const [segments, setSegments] = useState<SegmentRecord[]>([]);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [dirty, setDirty] = useState<Record<string, boolean>>({});
  const [activeSegId, setActiveSegId] = useState<string | null>(null);
  const [searchFilter, setSearchFilter] = useState("");
  const [saveToTm, setSaveToTm] = useState(true);
  const [loadingSegments, setLoadingSegments] = useState(true);
  const [savingSegId, setSavingSegId] = useState<string | null>(null);

  const [sidebarTab, setSidebarTab] = useState<SidebarTab>("tm");
  const [tmResult, setTmResult] = useState<QueryTmResponse | null>(null);
  const [tmLoading, setTmLoading] = useState(false);
  const [concordanceTerm, setConcordanceTerm] = useState("");
  const [concordanceHits, setConcordanceHits] = useState<ServerTmUnit[]>([]);
  const [concordanceSearched, setConcordanceSearched] = useState(false);

  const [lqaResult, setLqaResult] = useState<RunLqaResponse | null>(null);
  const [lqaRunning, setLqaRunning] = useState(false);
  const [lqaSevFilter, setLqaSevFilter] = useState<string>("all");

  const [icuInfo, setIcuInfo] = useState<SegmentIcuResponse | null>(null);
  const [icuLoading, setIcuLoading] = useState(false);
  const [icuSampleNum, setIcuSampleNum] = useState("2");

  const [segDetail, setSegDetail] = useState<SegmentDetailResponse | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [newComment, setNewComment] = useState("");
  const [postingComment, setPostingComment] = useState(false);

  const [wsStatus, setWsStatus] = useState<"connecting" | "connected" | "disconnected">(
    "connecting"
  );
  const [lastWsNotice, setLastWsNotice] = useState<string | null>(null);
  const [remoteFocus, setRemoteFocus] = useState<Record<string, string>>({});
  const [editorNotice, setEditorNotice] = useState<string | null>(null);
  const [editorError, setEditorError] = useState<string | null>(null);

  const wsRef = useRef<ProjectWsHandle | null>(null);
  const dirtyRef = useRef<Record<string, boolean>>({});
  dirtyRef.current = dirty;

  const activeSegIdRef = useRef<string | null>(null);
  activeSegIdRef.current = activeSegId;

  const loadSegments = useCallback(async () => {
    setLoadingSegments(true);
    setEditorError(null);
    try {
      const list = await client.listSegments(project.id, doc.id, { limit: 500 });
      setSegments(list);
      const nextDrafts: Record<string, string> = {};
      for (const seg of list) {
        nextDrafts[seg.id] = seg.target_plain ?? "";
      }
      setDrafts(nextDrafts);
      setDirty({});
      setActiveSegId((prev) =>
        prev && list.some((s) => s.id === prev) ? prev : (list[0]?.id ?? null)
      );
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "Could not load document segments.");
    } finally {
      setLoadingSegments(false);
    }
  }, [client, project.id, doc.id]);

  useEffect(() => {
    void loadSegments();
  }, [loadSegments]);

  const activeSegment = useMemo(
    () => segments.find((s) => s.id === activeSegId) ?? null,
    [segments, activeSegId]
  );

  // Live project WebSocket subscription
  useEffect(() => {
    const handle = client.connectProjectWs(project.id, {
      onStatus: (nextStatus) => setWsStatus(nextStatus),
      onEvent: (evt: WsEvent) => {
        if (evt.event_type === "segment_updated" && evt.document_id === doc.id && evt.segment_id) {
          const targetPlain =
            typeof evt.payload.target_plain === "string" ? evt.payload.target_plain : null;
          const nextState = evt.payload.state as SegmentState | undefined;
          const nextApproved =
            typeof evt.payload.approved === "boolean" ? evt.payload.approved : undefined;

          setSegments((prev) =>
            prev.map((seg) => {
              if (seg.id !== evt.segment_id) return seg;
              return {
                ...seg,
                target_plain: targetPlain,
                target: targetPlain ? { parts: [{ kind: "text", value: targetPlain }] } : null,
                state: nextState ?? seg.state,
                approved: nextApproved ?? seg.approved,
                updated_by: evt.actor_user_id,
                updated_at: evt.timestamp,
              };
            })
          );

          if (!dirtyRef.current[evt.segment_id]) {
            setDrafts((prev) => ({
              ...prev,
              [evt.segment_id as string]: targetPlain ?? "",
            }));
          }

          setLastWsNotice(
            `Live sync: ${evt.actor_email} updated segment (${nextState ?? "saved"}).`
          );
        } else if (evt.event_type === "segment_focus" && evt.segment_id) {
          if (evt.actor_email !== userEmail) {
            setRemoteFocus((prev) => ({
              ...prev,
              [evt.actor_email]: evt.segment_id as string,
            }));
          }
        } else if (evt.event_type === "presence_left") {
          setRemoteFocus((prev) => {
            const copy = { ...prev };
            delete copy[evt.actor_email];
            return copy;
          });
        } else if (
          evt.event_type === "segment_commented" &&
          evt.segment_id &&
          evt.segment_id === activeSegIdRef.current
        ) {
          setLastWsNotice(`Live sync: ${evt.actor_email} posted a comment.`);
          void client
            .getSegment(project.id, evt.segment_id)
            .then((d) => setSegDetail(d))
            .catch(() => {});
        } else if (evt.event_type === "lqa_completed" && evt.document_id === doc.id) {
          const score =
            typeof evt.payload.mqm_score === "number" ? evt.payload.mqm_score.toFixed(1) : "—";
          setLastWsNotice(`Live sync: ${evt.actor_email} ran LQA (MQM ${score}).`);
        }
      },
    });

    wsRef.current = handle;
    return () => {
      handle.close();
      wsRef.current = null;
    };
  }, [client, project.id, doc.id, userEmail]);

  const handleSelectSegment = (segId: string) => {
    setActiveSegId(segId);
    wsRef.current?.sendFocusSegment(segId);
  };

  // Live TM lookup when active segment changes
  const fetchTmForSegment = useCallback(
    async (seg: SegmentRecord) => {
      setTmLoading(true);
      try {
        const res = await client.queryTm(project.id, {
          source_text: seg.source_plain,
          source_locale: doc.source_locale,
          target_locale: targetLocale,
          min_score: 40,
          max_results: 8,
        });
        setTmResult(res);
      } catch {
        setTmResult(null);
      } finally {
        setTmLoading(false);
      }
    },
    [client, project.id, doc.source_locale, targetLocale]
  );

  useEffect(() => {
    if (activeSegment && sidebarTab === "tm") {
      void fetchTmForSegment(activeSegment);
    }
  }, [activeSegment, sidebarTab, fetchTmForSegment]);

  // Live ICU inspection when active segment changes or sample number changes
  const fetchIcuForSegment = useCallback(
    async (segId: string, sample: string) => {
      setIcuLoading(true);
      try {
        const res = await client.inspectSegmentIcu(project.id, segId, sample);
        setIcuInfo(res);
      } catch {
        setIcuInfo(null);
      } finally {
        setIcuLoading(false);
      }
    },
    [client, project.id]
  );

  useEffect(() => {
    if (activeSegment && sidebarTab === "icu") {
      void fetchIcuForSegment(activeSegment.id, icuSampleNum);
    }
  }, [activeSegment, sidebarTab, icuSampleNum, fetchIcuForSegment]);

  // Revision history & comments when History tab active
  const fetchSegmentDetail = useCallback(
    async (segId: string) => {
      setDetailLoading(true);
      try {
        const res = await client.getSegment(project.id, segId);
        setSegDetail(res);
      } catch {
        setSegDetail(null);
      } finally {
        setDetailLoading(false);
      }
    },
    [client, project.id]
  );

  useEffect(() => {
    if (activeSegment && sidebarTab === "history") {
      void fetchSegmentDetail(activeSegment.id);
    }
  }, [activeSegment, sidebarTab, fetchSegmentDetail]);

  const handleSaveSegment = async (
    seg: SegmentRecord,
    overrides?: {
      targetText?: string;
      state?: SegmentState;
      approved?: boolean;
      locked?: boolean;
      matchOrigin?: string;
      matchScore?: number;
      comment?: string;
    }
  ) => {
    setEditorError(null);
    setSavingSegId(seg.id);
    const nextText = overrides?.targetText ?? drafts[seg.id] ?? "";
    try {
      const res = await client.updateSegment(project.id, seg.id, {
        target_text: nextText,
        state: overrides?.state ?? (nextText.trim() ? "translated" : "needs_translation"),
        approved: overrides?.approved,
        locked: overrides?.locked,
        match_origin: overrides?.matchOrigin,
        match_score: overrides?.matchScore,
        comment: overrides?.comment,
        save_to_tm: saveToTm,
      });

      setSegments((prev) => prev.map((s) => (s.id === seg.id ? res.segment : s)));
      setDrafts((prev) => ({ ...prev, [seg.id]: res.segment.target_plain ?? "" }));
      setDirty((prev) => ({ ...prev, [seg.id]: false }));
      setEditorNotice(
        `Saved segment revision #${res.revision.revision_no}${res.saved_to_tm ? " and indexed in SQLite TM" : ""}.`
      );
      if (sidebarTab === "history" && activeSegId === seg.id) {
        void fetchSegmentDetail(seg.id);
      }
      if (sidebarTab === "icu" && activeSegId === seg.id) {
        void fetchIcuForSegment(seg.id, icuSampleNum);
      }
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "Could not save segment edit.");
    } finally {
      setSavingSegId(null);
    }
  };

  const handleRunLqa = async () => {
    setEditorError(null);
    setLqaRunning(true);
    setSidebarTab("lqa");
    try {
      const res = await client.runDocumentLqa(project.id, doc.id, true);
      setLqaResult(res);
      setEditorNotice(
        `44-rule LQA complete: MQM ${res.run.mqm_score.toFixed(1)} / 100 (${res.run.passed ? "Gate Pass" : "Gate Fail"}, ${res.run.issue_count} finding${res.run.issue_count === 1 ? "" : "s"}).`
      );
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "LQA run failed.");
    } finally {
      setLqaRunning(false);
    }
  };

  const handleDownloadSarif = async () => {
    if (!lqaResult) return;
    setEditorError(null);
    try {
      const sarifJson = await client.downloadSarif(project.id, lqaResult.run.id);
      triggerTextDownload(
        `${doc.name}.sarif.json`,
        sarifJson,
        "application/sarif+json; charset=utf-8"
      );
      setEditorNotice(`Downloaded SARIF 2.1.0 report for ${doc.name}.`);
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "SARIF download failed.");
    }
  };

  const handleExportNative = async () => {
    setEditorError(null);
    try {
      const exported = await client.exportDocument(project.id, doc.id);
      triggerTextDownload(exported.filename, exported.content, exported.contentType);
      setEditorNotice(`Exported lossless native file "${exported.filename}".`);
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "Native export failed.");
    }
  };

  const handleConcordanceSearch = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!concordanceTerm.trim()) return;
    setEditorError(null);
    try {
      const hits = await client.concordanceTm(
        project.id,
        concordanceTerm.trim(),
        doc.source_locale,
        20
      );
      setConcordanceHits(hits);
      setConcordanceSearched(true);
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "Concordance search failed.");
    }
  };

  const handlePostComment = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeSegment || !newComment.trim()) return;
    setPostingComment(true);
    setEditorError(null);
    try {
      await client.addSegmentComment(project.id, activeSegment.id, newComment.trim());
      setNewComment("");
      await fetchSegmentDetail(activeSegment.id);
    } catch (err) {
      setEditorError(err instanceof TmsApiError ? err.message : "Could not add comment.");
    } finally {
      setPostingComment(false);
    }
  };

  const handleApplyLqaSuggestion = async (issue: LqaIssue) => {
    if (!issue.suggestion) return;
    const targetSeg = segments.find(
      (s) => s.id === issue.segment_id || s.segment_key === issue.segment_id
    );
    if (!targetSeg) return;
    setActiveSegId(targetSeg.id);
    await handleSaveSegment(targetSeg, {
      targetText: issue.suggestion,
      state: "translated",
      comment: `Applied ${issue.rule_id} suggestion`,
    });
  };

  const filteredSegments = useMemo(() => {
    const q = searchFilter.trim().toLowerCase();
    if (!q) return segments;
    return segments.filter(
      (s) =>
        s.source_plain.toLowerCase().includes(q) ||
        (s.target_plain ?? "").toLowerCase().includes(q) ||
        s.unit_id.toLowerCase().includes(q)
    );
  }, [segments, searchFilter]);

  const filteredIssues = useMemo(() => {
    if (!lqaResult) return [];
    if (lqaSevFilter === "all") return lqaResult.report.issues;
    return lqaResult.report.issues.filter((i) => i.severity === lqaSevFilter);
  }, [lqaResult, lqaSevFilter]);

  const approvedCount = segments.filter((s) => s.approved).length;
  const translatedCount = segments.filter((s) => Boolean(s.target_plain?.trim())).length;

  return (
    <section className="tms-section">
      <div className="studio-toolbar">
        <div className="studio-toolbar-row">
          <div className="codex-title-group">
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={onBackToDashboard}
              data-testid="tms-back-dashboard"
            >
              ← Projects
            </button>
            <span className="folio-num">§03 · CAT</span>
            <span className="codex-filename" data-testid="tms-editor-doc-name">
              {doc.name}
            </span>
            <span className="codex-pair-badge">
              {doc.source_locale} → {targetLocale}
            </span>
            <span className="badge badge-info">{doc.source_format}</span>
          </div>

          <div className="tms-action-row">
            <span
              className={`badge ${
                wsStatus === "connected"
                  ? "badge-ok"
                  : wsStatus === "connecting"
                    ? "badge-warning"
                    : "badge-error"
              }`}
              data-testid="tms-ws-status"
            >
              {wsStatus === "connected"
                ? "Live sync connected"
                : wsStatus === "connecting"
                  ? "Connecting live sync..."
                  : "Live sync offline"}
            </span>
            <button
              type="button"
              className="btn btn-ink btn-sm"
              onClick={handleRunLqa}
              disabled={lqaRunning}
              data-testid="tms-run-lqa-btn"
            >
              {lqaRunning ? "Running LQA..." : "Run 44-Rule LQA"}
            </button>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={handleExportNative}
              data-testid="tms-export-native-btn"
            >
              Export Native File
            </button>
          </div>
        </div>

        <div className="studio-controls-row">
          <input
            type="search"
            className="text-input tms-search-input"
            value={searchFilter}
            onChange={(e) => setSearchFilter(e.target.value)}
            placeholder="Filter segments by source, target, or key..."
            aria-label="Filter segments"
          />
          <label className="tms-checkbox-row">
            <input
              type="checkbox"
              checked={saveToTm}
              onChange={(e) => setSaveToTm(e.target.checked)}
            />
            <span>Save confirmed edits to SQLite TM</span>
          </label>
          <span className="tms-muted mono" style={{ marginLeft: "auto", fontSize: "0.78rem" }}>
            {translatedCount}/{segments.length} translated · {approvedCount}/{segments.length}{" "}
            approved · Ctrl+Enter saves
          </span>
        </div>
      </div>

      {lastWsNotice && (
        <div className="alert-box ok tms-compact-alert" data-testid="tms-ws-last-event">
          {lastWsNotice}
        </div>
      )}
      {editorNotice && (
        <div className="alert-box tms-compact-alert" data-testid="tms-editor-notice">
          {editorNotice}
        </div>
      )}
      {editorError && (
        <div className="alert-box error tms-compact-alert" role="alert" data-testid="tms-editor-error">
          {editorError}
        </div>
      )}

      <div className="studio-main-grid">
        <div className="codex-frame">
          <div className="bilingual-head">
            <div>Folio</div>
            <div>Source ({doc.source_locale})</div>
            <div>Target ({targetLocale})</div>
          </div>

          {loadingSegments && (
            <div style={{ padding: 20 }} className="tms-muted">
              Loading segments from SQLite store...
            </div>
          )}

          {!loadingSegments && filteredSegments.length === 0 && (
            <div style={{ padding: 20 }} className="tms-muted">
              No segments match this filter.
            </div>
          )}

          {filteredSegments.map((seg, idx) => {
            const isActive = seg.id === activeSegId;
            const draftVal = drafts[seg.id] ?? "";
            const isDirty = Boolean(dirty[seg.id]);
            const lockedForUser = seg.locked && !canReview;
            const focusedBy = Object.entries(remoteFocus)
              .filter(([, focusedSegId]) => focusedSegId === seg.id)
              .map(([em]) => em);

            return (
              <div
                key={seg.id}
                className={`bilingual-row${isActive ? " active" : ""}`}
                onClick={() => handleSelectSegment(seg.id)}
                data-testid={`tms-segment-row-${idx}`}
                data-segment-id={seg.id}
              >
                <div className="seg-gutter">
                  <span className="folio-num">{formatFolioIndex(idx)}</span>
                  <span className={stateBadgeClass(seg.state, seg.approved, seg.locked)}>
                    {stateLabel(seg.state, seg.approved, seg.locked)}
                  </span>
                  {seg.match_score !== null && seg.match_score !== undefined && (
                    <span className="badge badge-info">{seg.match_score}%</span>
                  )}
                  {focusedBy.length > 0 && (
                    <span className="badge badge-warning" title={`Editing: ${focusedBy.join(", ")}`}>
                      Live: {focusedBy[0].split("@")[0]}
                    </span>
                  )}
                </div>

                <div className="seg-cell">
                  <div className="seg-key">
                    {seg.unit_id} · #{seg.segment_key}
                  </div>
                  <div className="seg-source-text">{renderSourceRichText(seg.source)}</div>
                </div>

                <div className="seg-cell">
                  <textarea
                    className="seg-target-input"
                    aria-label={`Target translation for ${seg.unit_id}`}
                    data-testid={`tms-target-input-${idx}`}
                    value={draftVal}
                    disabled={lockedForUser}
                    placeholder="Enter translation (Ctrl+Enter to save)..."
                    onFocus={() => handleSelectSegment(seg.id)}
                    onChange={(e) => {
                      const val = e.target.value;
                      setDrafts((prev) => ({ ...prev, [seg.id]: val }));
                      setDirty((prev) => ({ ...prev, [seg.id]: true }));
                    }}
                    onKeyDown={(e) => {
                      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                        e.preventDefault();
                        void handleSaveSegment(seg);
                      }
                    }}
                  />

                  <div className="tms-seg-actions">
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={savingSegId === seg.id || lockedForUser}
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleSaveSegment(seg);
                      }}
                      data-testid={`tms-save-seg-${idx}`}
                    >
                      {savingSegId === seg.id
                        ? "Saving..."
                        : isDirty
                          ? "Save Edit"
                          : "Save"}
                    </button>

                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      disabled={!canReview || savingSegId === seg.id}
                      title={
                        canReview
                          ? "Approve segment for release"
                          : "Reviewer, Manager, or Admin role required"
                      }
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleSaveSegment(seg, {
                          state: seg.approved ? "translated" : "reviewed",
                          approved: !seg.approved,
                        });
                      }}
                      data-testid={`tms-approve-seg-${idx}`}
                    >
                      {seg.approved ? "Unapprove" : "Approve"}
                    </button>

                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      disabled={!canReview || savingSegId === seg.id}
                      title={
                        canReview
                          ? "Lock segment against translator edits"
                          : "Reviewer, Manager, or Admin role required"
                      }
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleSaveSegment(seg, {
                          locked: !seg.locked,
                          state: !seg.locked ? "locked" : seg.approved ? "reviewed" : "translated",
                        });
                      }}
                      data-testid={`tms-lock-seg-${idx}`}
                    >
                      {seg.locked ? "Unlock" : "Lock"}
                    </button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>

        <aside className="rail-panel" aria-label="CAT Workbench Inspector">
          <div className="rail-header">
            <div className="tab-bar" role="tablist" aria-label="Inspector panes">
              <button
                type="button"
                role="tab"
                aria-selected={sidebarTab === "tm"}
                className={`tab-btn${sidebarTab === "tm" ? " active" : ""}`}
                onClick={() => setSidebarTab("tm")}
                data-testid="tms-rail-tab-tm"
              >
                TM
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={sidebarTab === "lqa"}
                className={`tab-btn${sidebarTab === "lqa" ? " active" : ""}`}
                onClick={() => setSidebarTab("lqa")}
                data-testid="tms-rail-tab-lqa"
              >
                LQA{lqaResult ? ` (${lqaResult.run.issue_count})` : ""}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={sidebarTab === "icu"}
                className={`tab-btn${sidebarTab === "icu" ? " active" : ""}`}
                onClick={() => setSidebarTab("icu")}
                data-testid="tms-rail-tab-icu"
              >
                ICU
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={sidebarTab === "history"}
                className={`tab-btn${sidebarTab === "history" ? " active" : ""}`}
                onClick={() => setSidebarTab("history")}
                data-testid="tms-rail-tab-history"
              >
                History
              </button>
            </div>
          </div>

          <div className="rail-body">
            {sidebarTab === "tm" && (
              <div className="tms-rail-stack" data-testid="tms-tm-panel">
                <div className="tms-panel-head">
                  <strong>SQLite TM Matches</strong>
                  <span className="badge badge-info">
                    {tmResult ? `${tmResult.total_tm_units} units` : "Ready"}
                  </span>
                </div>

                {activeSegment ? (
                  <div className="tms-muted" style={{ fontSize: "0.82rem" }}>
                    Active segment: <span className="mono">{activeSegment.unit_id}</span>
                  </div>
                ) : (
                  <div className="tms-muted">Select a segment to look up fuzzy matches.</div>
                )}

                {tmLoading && <div className="tms-muted">Searching SQLite translation memory...</div>}

                {!tmLoading && tmResult && tmResult.matches.length === 0 && (
                  <div className="alert-box">
                    No fuzzy matches above 40% for this segment. Import a TMX 1.4b memory or save
                    confirmed segments to populate project TM.
                  </div>
                )}

                {!tmLoading && tmResult && tmResult.matches.length > 0 && (
                  <div className="tm-match-list" data-testid="tms-tm-match-list">
                    {tmResult.matches.map((m, idx) => {
                      const srcPlain = richTextToPlain(m.source);
                      const trgPlain = richTextToPlain(m.target);
                      return (
                        <div
                          key={`${m.unit_id}-${idx}`}
                          className="tm-match-item"
                          data-testid={`tms-tm-match-${idx}`}
                        >
                          <div style={{ minWidth: 0, flex: 1 }}>
                            <div className="tms-inline-row" style={{ marginBottom: 4 }}>
                              <span
                                className={`badge ${m.score >= 100 ? "badge-ok" : "badge-info"}`}
                              >
                                {m.score}% · {m.band}
                              </span>
                              <span className="badge">{m.origin}</span>
                            </div>
                            <div style={{ fontSize: "0.82rem", color: "var(--ink-muted)" }}>
                              {srcPlain}
                            </div>
                            <div style={{ fontSize: "0.86rem", fontWeight: 600, marginTop: 3 }}>
                              {trgPlain}
                            </div>
                          </div>
                          {activeSegment && (
                            <button
                              type="button"
                              className="btn btn-primary btn-sm"
                              onClick={() => {
                                setDrafts((prev) => ({
                                  ...prev,
                                  [activeSegment.id]: trgPlain,
                                }));
                                setDirty((prev) => ({ ...prev, [activeSegment.id]: true }));
                                void handleSaveSegment(activeSegment, {
                                  targetText: trgPlain,
                                  state: "translated",
                                  matchOrigin: m.origin,
                                  matchScore: m.score,
                                });
                              }}
                              data-testid={`tms-insert-tm-${idx}`}
                            >
                              Insert
                            </button>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}

                <div className="tm-pane" style={{ margin: "6px -14px -14px" }}>
                  <form onSubmit={handleConcordanceSearch}>
                    <label className="field-label" htmlFor="tms-concordance-input">
                      Concordance Search ({doc.source_locale})
                    </label>
                    <div className="tms-inline-row">
                      <input
                        id="tms-concordance-input"
                        data-testid="tms-concordance-input"
                        className="text-input"
                        type="text"
                        value={concordanceTerm}
                        onChange={(e) => setConcordanceTerm(e.target.value)}
                        placeholder="Search phrase in TM..."
                      />
                      <button
                        type="submit"
                        className="btn btn-ghost btn-sm"
                        data-testid="tms-concordance-submit"
                      >
                        Find
                      </button>
                    </div>
                  </form>
                  {concordanceSearched && (
                    <div className="tm-match-list" style={{ marginTop: 10 }}>
                      {concordanceHits.length === 0 && (
                        <div className="tms-muted" style={{ fontSize: "0.82rem" }}>
                          No concordance hits found for "{concordanceTerm}".
                        </div>
                      )}
                      {concordanceHits.map((u) => (
                        <div key={u.id} className="tm-match-item">
                          <div style={{ fontSize: "0.82rem" }}>
                            <div className="tms-muted">{richTextToPlain(u.source)}</div>
                            <div style={{ fontWeight: 600 }}>{richTextToPlain(u.target)}</div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}

            {sidebarTab === "lqa" && (
              <div className="tms-rail-stack" data-testid="tms-lqa-panel">
                <div className="tms-panel-head">
                  <strong>44-Rule Automated LQA</strong>
                  {lqaResult && (
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={handleDownloadSarif}
                      data-testid="tms-download-sarif"
                    >
                      Export SARIF 2.1.0
                    </button>
                  )}
                </div>

                {!lqaResult && (
                  <div className="alert-box">
                    Click <strong>Run 44-Rule LQA</strong> to evaluate inline tags, placeholders,
                    ICU plurals, CLDR rules, and TBX v3 terminology across all segments.
                  </div>
                )}

                {lqaResult && (
                  <>
                    <div className="mqm-meter" data-testid="tms-lqa-mqm-meter">
                      <div>
                        <div className="field-label" style={{ marginBottom: 2 }}>
                          MQM Score
                        </div>
                        <div className="mqm-score-num">
                          {lqaResult.run.mqm_score.toFixed(1)} / 100
                        </div>
                      </div>
                      <span
                        className={`badge ${lqaResult.run.passed ? "badge-ok" : "badge-error"}`}
                        data-testid="tms-lqa-gate-badge"
                      >
                        {lqaResult.run.passed ? "Gate Pass" : "Gate Fail"}
                      </span>
                    </div>

                    <div className="sev-filter-grid">
                      {(["all", "critical", "error", "warning"] as const).map((sev) => (
                        <button
                          key={sev}
                          type="button"
                          className={`sample-pill${lqaSevFilter === sev ? " active" : ""}`}
                          onClick={() => setLqaSevFilter(sev)}
                        >
                          {sev === "all"
                            ? `All (${lqaResult.report.issues.length})`
                            : `${sev} (${lqaResult.report.issues.filter((i) => i.severity === sev).length})`}
                        </button>
                      ))}
                    </div>

                    <div className="issue-list" data-testid="tms-lqa-issue-list">
                      {filteredIssues.length === 0 && (
                        <div className="alert-box ok">
                          Zero LQA issues in this severity filter.
                        </div>
                      )}
                      {filteredIssues.map((issue, iIdx) => (
                        <div
                          key={`${issue.rule_id}-${issue.segment_id}-${iIdx}`}
                          className={`issue-card sev-${issue.severity}`}
                          data-testid={`tms-lqa-issue-${iIdx}`}
                        >
                          <div
                            className="tms-panel-head issue-card-focus"
                            onClick={() => {
                              const found = segments.find(
                                (s) => s.id === issue.segment_id || s.segment_key === issue.segment_id
                              );
                              if (found) handleSelectSegment(found.id);
                            }}
                          >
                            <span className="mono" style={{ fontSize: "0.78rem", fontWeight: 600 }}>
                              {issue.rule_id} · #{issue.segment_id}
                            </span>
                            <span className={`badge badge-${issue.severity}`}>
                              {issue.severity}
                            </span>
                          </div>
                          <div style={{ fontSize: "0.84rem" }}>{issue.message}</div>
                          {issue.suggestion && (
                            <div className="issue-card-suggestion-row">
                              <span className="issue-card-suggestion-text">{issue.suggestion}</span>
                              <button
                                type="button"
                                className="btn btn-primary btn-sm"
                                onClick={() => void handleApplyLqaSuggestion(issue)}
                                data-testid={`tms-lqa-apply-${iIdx}`}
                              >
                                Apply
                              </button>
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  </>
                )}
              </div>
            )}

            {sidebarTab === "icu" && (
              <div className="tms-rail-stack" data-testid="tms-icu-panel">
                <div className="tms-panel-head">
                  <strong>ICU &amp; CLDR 49 Inspector</strong>
                  {icuInfo && (
                    <span
                      className={`badge ${icuInfo.source_icu_valid ? "badge-ok" : "badge-error"}`}
                    >
                      Source {icuInfo.source_icu_valid ? "Valid" : "Error"}
                    </span>
                  )}
                </div>

                <div>
                  <label className="field-label" htmlFor="tms-icu-sample-num">
                    Test Plural Sample Number ({targetLocale})
                  </label>
                  <input
                    id="tms-icu-sample-num"
                    className="text-input mono"
                    type="text"
                    value={icuSampleNum}
                    onChange={(e) => setIcuSampleNum(e.target.value)}
                    placeholder="2"
                  />
                </div>

                {icuLoading && <div className="tms-muted">Parsing ICU message AST...</div>}

                {!icuLoading && icuInfo && (
                  <>
                    <div className="tms-inline-row" style={{ flexWrap: "wrap" }}>
                      <span className="badge badge-info">
                        Required plurals: {icuInfo.target_required_cardinal_categories.join(", ")}
                      </span>
                      {icuInfo.sample_cardinal_category && (
                        <span className="badge badge-ok">
                          n={icuSampleNum}: {icuInfo.sample_cardinal_category}
                        </span>
                      )}
                    </div>

                    {icuInfo.missing_placeholders_in_target.length > 0 && (
                      <div className="alert-box error">
                        Missing placeholders in target:{" "}
                        <span className="mono">
                          {icuInfo.missing_placeholders_in_target.join(", ")}
                        </span>
                      </div>
                    )}

                    {icuInfo.target_icu_error && (
                      <div className="alert-box error">
                        Target ICU syntax error: {icuInfo.target_icu_error}
                      </div>
                    )}

                    {icuInfo.pseudo_preview && (
                      <div className="pseudo-preview-box">
                        <div style={{ fontWeight: 600, marginBottom: 3 }}>
                          Pseudo-L10n ({Math.round(icuInfo.pseudo_preview.expansion_actual * 100)}%
                          length)
                        </div>
                        <div>{icuInfo.pseudo_preview.transformed}</div>
                      </div>
                    )}

                    <div>
                      <div className="field-label">Source ICU AST</div>
                      <pre className="json-viewer">
                        {JSON.stringify(icuInfo.source_ast, null, 2)}
                      </pre>
                    </div>
                  </>
                )}
              </div>
            )}

            {sidebarTab === "history" && (
              <div className="tms-rail-stack" data-testid="tms-history-panel">
                <strong>Revisions &amp; Reviewer Notes</strong>
                {detailLoading && <div className="tms-muted">Loading revision ledger...</div>}
                {!detailLoading && segDetail && (
                  <>
                    <form className="tms-form" onSubmit={handlePostComment}>
                      <label className="field-label" htmlFor="tms-comment-input">
                        Add Segment Note
                      </label>
                      <div className="tms-inline-row">
                        <input
                          id="tms-comment-input"
                          data-testid="tms-comment-input"
                          className="text-input"
                          type="text"
                          value={newComment}
                          onChange={(e) => setNewComment(e.target.value)}
                          placeholder="Leave a note for reviewers..."
                        />
                        <button
                          type="submit"
                          className="btn btn-ink btn-sm"
                          disabled={postingComment || !newComment.trim()}
                          data-testid="tms-comment-submit"
                        >
                          Post
                        </button>
                      </div>
                    </form>

                    <div>
                      <div className="field-label">Comments ({segDetail.comments.length})</div>
                      {segDetail.comments.length === 0 ? (
                        <div className="tms-muted" style={{ fontSize: "0.84rem" }}>
                          No comments on this segment yet.
                        </div>
                      ) : (
                        <div className="tm-match-list">
                          {segDetail.comments.map((c) => (
                            <div key={c.id} className="tm-match-item">
                              <div style={{ fontSize: "0.84rem" }}>
                                <div className="mono tms-muted" style={{ fontSize: "0.74rem" }}>
                                  {c.author_email}
                                </div>
                                <div>{c.body}</div>
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    <div>
                      <div className="field-label">Revisions ({segDetail.revisions.length})</div>
                      {segDetail.revisions.length === 0 ? (
                        <div className="tms-muted" style={{ fontSize: "0.84rem" }}>
                          No edits recorded yet.
                        </div>
                      ) : (
                        <div className="tm-match-list">
                          {segDetail.revisions.map((r) => (
                            <div key={r.id} className="tm-match-item">
                              <div style={{ fontSize: "0.82rem", width: "100%" }}>
                                <div className="tms-panel-head">
                                  <span className="badge badge-info">Rev #{r.revision_no}</span>
                                  <span className="badge">{r.new_state}</span>
                                </div>
                                <div style={{ marginTop: 4 }}>
                                  {r.new_target_plain || "(empty)"}
                                </div>
                                {r.comment && (
                                  <div className="tms-muted" style={{ fontSize: "0.76rem" }}>
                                    {r.comment}
                                  </div>
                                )}
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  </>
                )}
              </div>
            )}
          </div>
        </aside>
      </div>
    </section>
  );
}
