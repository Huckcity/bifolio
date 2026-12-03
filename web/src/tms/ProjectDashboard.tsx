import { useEffect, useState } from "react";
import { DEMO_FILES, DEMO_TBX_GLOSSARY } from "../lib/samples";
import {
  TmsApiError,
  TmsClient,
  triggerTextDownload,
  type DocumentRecord,
  type GlossaryRecord,
  type LqaRunRecord,
  type ProjectRecord,
  type ProjectStats,
  type TmsRole,
} from "../lib/tmsApi";

interface ProjectDashboardProps {
  client: TmsClient;
  userRole: TmsRole;
  projects: ProjectRecord[];
  selectedProjectId: string | null;
  onSelectProject: (projectId: string) => void;
  onProjectsChanged: (preferredId?: string) => Promise<void>;
  onOpenDocument: (project: ProjectRecord, doc: DocumentRecord) => void;
}

export function ProjectDashboard({
  client,
  userRole,
  projects,
  selectedProjectId,
  onSelectProject,
  onProjectsChanged,
  onOpenDocument,
}: ProjectDashboardProps) {
  const canManage = userRole === "admin" || userRole === "manager";
  const selectedProject = projects.find((p) => p.id === selectedProjectId) ?? null;

  const [showNewProject, setShowNewProject] = useState(projects.length === 0);
  const [projName, setProjName] = useState("");
  const [projDesc, setProjDesc] = useState("");
  const [srcLocale, setSrcLocale] = useState("en-US");
  const [trgLocales, setTrgLocales] = useState("de-DE");
  const [creatingProj, setCreatingProj] = useState(false);

  const [stats, setStats] = useState<ProjectStats | null>(null);
  const [documents, setDocuments] = useState<DocumentRecord[]>([]);
  const [docLatestLqa, setDocLatestLqa] = useState<Record<string, LqaRunRecord | null>>({});
  const [glossaries, setGlossaries] = useState<GlossaryRecord[]>([]);
  const [loadingProject, setLoadingProject] = useState(false);

  const [segmentWithSrx, setSegmentWithSrx] = useState(false);
  const [glossaryName, setGlossaryName] = useState("Project Termbase");
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<string | null>(null);

  const refreshSelectedProject = async (projectId: string) => {
    setLoadingProject(true);
    setErrorMsg(null);
    try {
      const [nextStats, nextDocs, nextGlossaries] = await Promise.all([
        client.projectStats(projectId),
        client.listDocuments(projectId),
        client.listGlossaries(projectId),
      ]);
      setStats(nextStats);
      setDocuments(nextDocs);
      setGlossaries(nextGlossaries);

      const lqaPairs = await Promise.all(
        nextDocs.map(async (d) => {
          try {
            const runs = await client.listLqaRuns(projectId, d.id);
            return [d.id, runs[0] ?? null] as const;
          } catch {
            return [d.id, null] as const;
          }
        })
      );
      setDocLatestLqa(Object.fromEntries(lqaPairs));
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Failed to load project records.");
    } finally {
      setLoadingProject(false);
    }
  };

  useEffect(() => {
    if (selectedProjectId) {
      void refreshSelectedProject(selectedProjectId);
    } else {
      setStats(null);
      setDocuments([]);
      setGlossaries([]);
      setDocLatestLqa({});
    }
  }, [selectedProjectId]);

  useEffect(() => {
    if (projects.length === 0) {
      setShowNewProject(true);
    }
  }, [projects.length]);

  const handleCreateProject = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    setStatusMsg(null);
    setCreatingProj(true);
    try {
      const targets = trgLocales
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      const created = await client.createProject({
        name: projName.trim(),
        description: projDesc.trim() || undefined,
        source_locale: srcLocale.trim(),
        target_locales: targets,
      });
      setProjName("");
      setProjDesc("");
      setShowNewProject(false);
      await onProjectsChanged(created.id);
      setStatusMsg(
        `Created project "${created.name}" (${created.source_locale} to ${created.target_locales.join(", ")}).`
      );
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not create project.");
    } finally {
      setCreatingProj(false);
    }
  };

  const handleDocumentUpload = async (file: File) => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setStatusMsg(null);
    setBusyAction("upload-doc");
    try {
      const content = await file.text();
      const targetLocale = selectedProject.target_locales[0];
      const imported = await client.importDocument(selectedProject.id, {
        name: file.name,
        original_path: file.name,
        format: "auto",
        content,
        source_locale: selectedProject.source_locale,
        target_locale: targetLocale,
        segment_with_srx: segmentWithSrx,
      });
      await refreshSelectedProject(selectedProject.id);
      setStatusMsg(
        `Imported "${imported.document.name}" with ${imported.segments.length} segments (${imported.document.source_format}).`
      );
    } catch (err) {
      setErrorMsg(
        err instanceof TmsApiError
          ? err.message
          : "Could not parse segments from this file. Check that it uses a supported localization format."
      );
    } finally {
      setBusyAction(null);
    }
  };

  const handleLoadSampleXliff = async () => {
    if (!selectedProject) return;
    const sample = DEMO_FILES[0];
    setErrorMsg(null);
    setStatusMsg(null);
    setBusyAction("sample-doc");
    try {
      const imported = await client.importDocument(selectedProject.id, {
        name: sample.filename,
        original_path: sample.filename,
        format: "xliff21",
        content: sample.content,
        source_locale: selectedProject.source_locale,
        target_locale: selectedProject.target_locales[0] || sample.targetLocale,
        segment_with_srx: segmentWithSrx,
      });
      await refreshSelectedProject(selectedProject.id);
      setStatusMsg(
        `Loaded sample XLIFF 2.1 file "${imported.document.name}" (${imported.segments.length} segments).`
      );
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not import sample XLIFF.");
    } finally {
      setBusyAction(null);
    }
  };

  const handleTmxUpload = async (file: File) => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setStatusMsg(null);
    setBusyAction("upload-tmx");
    try {
      const xml = await file.text();
      const res = await client.importTmx(selectedProject.id, xml, false);
      await refreshSelectedProject(selectedProject.id);
      setStatusMsg(`Imported ${res.imported} translation units from "${file.name}" into SQLite TM.`);
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not import TMX 1.4b file.");
    } finally {
      setBusyAction(null);
    }
  };

  const handleExportTmx = async () => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setBusyAction("export-tmx");
    try {
      const xml = await client.exportTmx(selectedProject.id);
      triggerTextDownload(`${selectedProject.slug}-tm.tmx`, xml, "application/xml; charset=utf-8");
      setStatusMsg(`Exported TMX 1.4b memory for "${selectedProject.name}".`);
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not export TMX memory.");
    } finally {
      setBusyAction(null);
    }
  };

  const handleTbxUpload = async (file: File) => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setStatusMsg(null);
    setBusyAction("upload-tbx");
    try {
      const tbxXml = await file.text();
      const label = glossaryName.trim() || file.name.replace(/\.tbx$/i, "");
      const rec = await client.createGlossary(selectedProject.id, {
        name: label,
        tbx_xml: tbxXml,
      });
      await refreshSelectedProject(selectedProject.id);
      setStatusMsg(
        `Imported TBX v3 glossary "${rec.name}" with ${rec.entry_count} concept${rec.entry_count === 1 ? "" : "s"}.`
      );
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not import TBX v3 glossary.");
    } finally {
      setBusyAction(null);
    }
  };

  const handleLoadSampleTbx = async () => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setStatusMsg(null);
    setBusyAction("sample-tbx");
    try {
      const rec = await client.createGlossary(selectedProject.id, {
        name: glossaryName.trim() || "Bifolio Core UI Termbase",
        tbx_xml: DEMO_TBX_GLOSSARY,
      });
      await refreshSelectedProject(selectedProject.id);
      setStatusMsg(`Loaded sample TBX v3 glossary "${rec.name}" (${rec.entry_count} concepts).`);
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not load sample glossary.");
    } finally {
      setBusyAction(null);
    }
  };

  const handleExportDoc = async (doc: DocumentRecord) => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setBusyAction(`export-${doc.id}`);
    try {
      const exported = await client.exportDocument(selectedProject.id, doc.id);
      triggerTextDownload(exported.filename, exported.content, exported.contentType);
      setStatusMsg(`Exported native file "${exported.filename}" with skeleton intact.`);
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Document export failed.");
    } finally {
      setBusyAction(null);
    }
  };

  const handleDeleteDoc = async (doc: DocumentRecord) => {
    if (!selectedProject) return;
    setErrorMsg(null);
    setBusyAction(`delete-${doc.id}`);
    try {
      await client.deleteDocument(selectedProject.id, doc.id);
      await refreshSelectedProject(selectedProject.id);
      setStatusMsg(`Removed document "${doc.name}".`);
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not delete document.");
    } finally {
      setBusyAction(null);
    }
  };

  const reviewedPct =
    stats && stats.segment_count > 0
      ? Math.round((stats.approved_count / stats.segment_count) * 100)
      : 0;

  return (
    <section className="tms-section">
      <div className="section-header">
        <div className="folio-num">§02 · Projects</div>
        <div>
          <h2 className="section-title">Project &amp; Document Dashboard</h2>
          <p className="section-lead">
            Manage multi-locale localization projects, upload XLIFF 2.1, SDLXLIFF, PO, Fluent, or
            Android XML files, and attach shared TMX 1.4b memories and TBX v3 glossaries.
          </p>
        </div>
      </div>

      <div className="tms-project-bar">
        <div className="tms-project-pills" role="group" aria-label="Projects">
          {projects.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`sample-pill${p.id === selectedProjectId ? " active" : ""}`}
              onClick={() => onSelectProject(p.id)}
              data-testid={`tms-project-pill-${p.id}`}
            >
              {p.name} · {p.source_locale} → {p.target_locales.join(", ") || "any"}
            </button>
          ))}
          {projects.length === 0 && (
            <span className="tms-muted">
              Create your first localization project below to begin importing files.
            </span>
          )}
        </div>

        {canManage && (
          <button
            type="button"
            className="btn btn-ink btn-sm"
            onClick={() => setShowNewProject((v) => !v)}
            data-testid="tms-toggle-new-project"
          >
            {showNewProject ? "Close Form" : "+ New Project"}
          </button>
        )}
      </div>

      {statusMsg && (
        <div className="alert-box ok" role="status" data-testid="tms-dashboard-status">
          {statusMsg}
        </div>
      )}
      {errorMsg && (
        <div className="alert-box error" role="alert" data-testid="tms-dashboard-error">
          {errorMsg}
        </div>
      )}

      {showNewProject && canManage && (
        <form className="panel-card tms-create-project-card" onSubmit={handleCreateProject}>
          <h3>Create Localization Project</h3>
          <div className="tms-grid-3">
            <div>
              <label className="field-label" htmlFor="tms-proj-name">
                Project Name
              </label>
              <input
                id="tms-proj-name"
                data-testid="tms-proj-name"
                className="text-input"
                type="text"
                required
                minLength={2}
                maxLength={120}
                value={projName}
                onChange={(e) => setProjName(e.target.value)}
                placeholder="Core App Strings"
              />
            </div>
            <div>
              <label className="field-label" htmlFor="tms-proj-src">
                Source Locale (BCP-47)
              </label>
              <input
                id="tms-proj-src"
                data-testid="tms-proj-src"
                className="text-input mono"
                type="text"
                required
                value={srcLocale}
                onChange={(e) => setSrcLocale(e.target.value)}
                placeholder="en-US"
              />
            </div>
            <div>
              <label className="field-label" htmlFor="tms-proj-targets">
                Target Locales (comma-separated)
              </label>
              <input
                id="tms-proj-targets"
                data-testid="tms-proj-targets"
                className="text-input mono"
                type="text"
                required
                value={trgLocales}
                onChange={(e) => setTrgLocales(e.target.value)}
                placeholder="de-DE, fr-FR, ja-JP"
              />
            </div>
          </div>

          <div>
            <label className="field-label" htmlFor="tms-proj-desc">
              Description (optional)
            </label>
            <input
              id="tms-proj-desc"
              data-testid="tms-proj-desc"
              className="text-input"
              type="text"
              value={projDesc}
              onChange={(e) => setProjDesc(e.target.value)}
              placeholder="Release 2.4 localization deliverables"
            />
          </div>

          <div className="tms-inline-row">
            <button
              type="submit"
              className="btn btn-primary btn-sm"
              disabled={creatingProj}
              data-testid="tms-create-project-submit"
            >
              {creatingProj ? "Creating..." : "Create Project"}
            </button>
          </div>
        </form>
      )}

      {selectedProject && (
        <>
          <div className="proof-strip tms-stats-strip" data-testid="tms-project-stats">
            <div className="proof-cell">
              <div className="proof-val">{stats?.document_count ?? documents.length}</div>
              <div className="proof-label">Documents</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">{stats?.segment_count ?? 0}</div>
              <div className="proof-label">Total Segments</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">{reviewedPct}%</div>
              <div className="proof-label">
                Reviewed ({stats?.approved_count ?? 0}/{stats?.segment_count ?? 0})
              </div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">{stats?.tm_entry_count ?? 0}</div>
              <div className="proof-label">SQLite TM Units</div>
            </div>
            <div className="proof-cell">
              <div className="proof-val">
                {stats?.latest_mqm_score !== null && stats?.latest_mqm_score !== undefined
                  ? `${stats.latest_mqm_score.toFixed(1)} / 100`
                  : "Not run"}
              </div>
              <div className="proof-label">
                Latest MQM · {glossaries.length} Glossar{glossaries.length === 1 ? "y" : "ies"}
              </div>
            </div>
          </div>

          <div className="table-wrap" style={{ marginBottom: 20 }}>
            <table className="editorial-table" data-testid="tms-documents-table">
              <thead>
                <tr>
                  <th>Document</th>
                  <th>Format</th>
                  <th>Pair</th>
                  <th>Segments</th>
                  <th>Reviewed</th>
                  <th>MQM Gate</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                {loadingProject && documents.length === 0 && (
                  <tr>
                    <td colSpan={7} className="tms-muted">
                      Loading project documents...
                    </td>
                  </tr>
                )}
                {!loadingProject && documents.length === 0 && (
                  <tr>
                    <td colSpan={7} className="tms-muted">
                      No documents imported in "{selectedProject.name}" yet. Upload an XLIFF 2.1,
                      SDLXLIFF, PO, Fluent, or Android XML file below.
                    </td>
                  </tr>
                )}
                {documents.map((doc) => {
                  const pct =
                    doc.segment_count > 0
                      ? Math.round((doc.approved_count / doc.segment_count) * 100)
                      : 0;
                  const lqa = docLatestLqa[doc.id];
                  return (
                    <tr key={doc.id} data-testid={`tms-doc-row-${doc.name}`}>
                      <td>
                        <div className="mono" style={{ fontWeight: 600 }}>
                          {doc.name}
                        </div>
                        <div className="tms-muted" style={{ fontSize: "0.78rem" }}>
                          {doc.translated_count}/{doc.segment_count} translated
                        </div>
                      </td>
                      <td>
                        <span className="badge badge-info">{doc.source_format}</span>
                      </td>
                      <td className="mono">
                        {doc.source_locale} → {doc.target_locale || "—"}
                      </td>
                      <td className="mono">{doc.segment_count}</td>
                      <td className="mono">
                        {pct}% ({doc.approved_count}/{doc.segment_count})
                      </td>
                      <td>
                        {lqa ? (
                          <span className={`badge ${lqa.passed ? "badge-ok" : "badge-error"}`}>
                            MQM {lqa.mqm_score.toFixed(1)} · {lqa.passed ? "Pass" : "Fail"}
                          </span>
                        ) : (
                          <span className="badge">Not checked</span>
                        )}
                      </td>
                      <td>
                        <div className="tms-action-row">
                          <button
                            type="button"
                            className="btn btn-primary btn-sm"
                            onClick={() => onOpenDocument(selectedProject, doc)}
                            data-testid={`tms-open-doc-${doc.name}`}
                          >
                            Open CAT Editor
                          </button>
                          <button
                            type="button"
                            className="btn btn-ghost btn-sm"
                            onClick={() => handleExportDoc(doc)}
                            disabled={busyAction === `export-${doc.id}`}
                          >
                            Export
                          </button>
                          {canManage && (
                            <button
                              type="button"
                              className="btn btn-ghost btn-sm"
                              onClick={() => handleDeleteDoc(doc)}
                              disabled={busyAction === `delete-${doc.id}`}
                            >
                              Delete
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>

          {canManage && (
            <div className="tms-upload-grid">
              <div className="panel-card">
                <h3>Upload Localization File</h3>
                <p className="tms-muted">
                  Supports XLIFF 2.1/2.0/1.2, Trados SDLXLIFF, memoQ MQXLIFF, Gettext PO, Fluent
                  FTL, Android XML, Apple Strings, JSON, YAML, and Properties.
                </p>
                <label className="tms-checkbox-row">
                  <input
                    type="checkbox"
                    checked={segmentWithSrx}
                    onChange={(e) => setSegmentWithSrx(e.target.checked)}
                  />
                  <span>Split multi-sentence strings with LISA SRX 2.0 rules</span>
                </label>
                <label className="field-label" htmlFor="tms-upload-doc">
                  Choose Localization File
                </label>
                <input
                  id="tms-upload-doc"
                  data-testid="tms-upload-doc"
                  className="text-input"
                  type="file"
                  accept=".xlf,.xliff,.sdlxliff,.mqxliff,.po,.pot,.ftl,.xml,.strings,.xcstrings,.json,.arb,.yaml,.yml,.properties"
                  disabled={busyAction === "upload-doc"}
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    if (f) void handleDocumentUpload(f);
                    e.target.value = "";
                  }}
                />
                <div>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={handleLoadSampleXliff}
                    disabled={busyAction === "sample-doc"}
                    data-testid="tms-load-sample-xliff"
                  >
                    Load Sample XLIFF 2.1 (EN-DE)
                  </button>
                </div>
              </div>

              <div className="panel-card">
                <h3>Translation Memory (TMX 1.4b)</h3>
                <p className="tms-muted">
                  Upload TMX 1.4b memories into your SQLite WAL store for ranked 101% context,
                  100% exact, and fuzzy matching during editing.
                </p>
                <label className="field-label" htmlFor="tms-upload-tmx">
                  Import TMX 1.4b File
                </label>
                <input
                  id="tms-upload-tmx"
                  data-testid="tms-upload-tmx"
                  className="text-input"
                  type="file"
                  accept=".tmx,.xml"
                  disabled={busyAction === "upload-tmx"}
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    if (f) void handleTmxUpload(f);
                    e.target.value = "";
                  }}
                />
                <div className="tms-inline-row">
                  <span className="badge badge-info" data-testid="tms-tm-count-badge">
                    {stats?.tm_entry_count ?? 0} TM units indexed
                  </span>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={handleExportTmx}
                    disabled={busyAction === "export-tmx" || (stats?.tm_entry_count ?? 0) === 0}
                  >
                    Export TMX 1.4b
                  </button>
                </div>
              </div>

              <div className="panel-card">
                <h3>Terminology Glossary (TBX v3)</h3>
                <p className="tms-muted">
                  Attach ISO 30042 TBX v3 termbases to flag missing preferred terms and forbidden
                  terms automatically during 44-rule LQA runs.
                </p>
                <div>
                  <label className="field-label" htmlFor="tms-glossary-name">
                    Glossary Name
                  </label>
                  <input
                    id="tms-glossary-name"
                    className="text-input"
                    type="text"
                    value={glossaryName}
                    onChange={(e) => setGlossaryName(e.target.value)}
                    placeholder="Product Termbase"
                  />
                </div>
                <label className="field-label" htmlFor="tms-upload-tbx">
                  Import TBX v3 File
                </label>
                <input
                  id="tms-upload-tbx"
                  data-testid="tms-upload-tbx"
                  className="text-input"
                  type="file"
                  accept=".tbx,.xml"
                  disabled={busyAction === "upload-tbx"}
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    if (f) void handleTbxUpload(f);
                    e.target.value = "";
                  }}
                />
                <div className="tms-inline-row">
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={handleLoadSampleTbx}
                    disabled={busyAction === "sample-tbx"}
                  >
                    Load Sample TBX v3
                  </button>
                  <span className="badge badge-info" data-testid="tms-glossary-count-badge">
                    {glossaries.length} active
                  </span>
                </div>
                {glossaries.length > 0 && (
                  <ul className="tms-mini-list">
                    {glossaries.map((g) => (
                      <li key={g.id} className="mono">
                        {g.name} ({g.entry_count} concept{g.entry_count === 1 ? "" : "s"})
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            </div>
          )}
        </>
      )}
    </section>
  );
}
