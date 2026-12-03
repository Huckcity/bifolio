import { useCallback, useEffect, useMemo, useState } from "react";
import type { AppRoute, NavigateOptions } from "../lib/router";
import {
  TmsApiError,
  TmsClient,
  loadStoredServerUrl,
  loadStoredToken,
  normalizeServerUrl,
  saveStoredServerUrl,
  saveStoredToken,
  type AuthResponse,
  type DocumentRecord,
  type HealthResponse,
  type MeResponse,
  type ProjectRecord,
} from "../lib/tmsApi";
import { AuthGate } from "../tms/AuthGate";
import { CatEditor } from "../tms/CatEditor";
import { ProjectDashboard } from "../tms/ProjectDashboard";
import { TeamAdminPanel } from "../tms/TeamAdminPanel";

interface TmsPageProps {
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
}

type WorkspaceTab = "dashboard" | "editor" | "admin";

export function TmsPage({ onNavigate }: TmsPageProps) {
  const [serverUrl, setServerUrl] = useState<string>(() => loadStoredServerUrl());
  const [token, setToken] = useState<string | null>(() => loadStoredToken());
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [healthStatus, setHealthStatus] = useState<"checking" | "online" | "offline">("checking");
  const [healthError, setHealthError] = useState<string | null>(null);

  const [session, setSession] = useState<MeResponse | null>(null);
  const [restoringSession, setRestoringSession] = useState<boolean>(() => Boolean(loadStoredToken()));

  const [activeTab, setActiveTab] = useState<WorkspaceTab>("dashboard");
  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(null);
  const [activeDoc, setActiveDoc] = useState<{ project: ProjectRecord; doc: DocumentRecord } | null>(
    null
  );

  const client = useMemo(() => new TmsClient(serverUrl, token), [serverUrl, token]);

  const checkHealth = useCallback(async (urlToCheck: string) => {
    setHealthStatus("checking");
    setHealthError(null);
    try {
      const res = await new TmsClient(urlToCheck, null).health();
      if (res && res.service === "bifolio-server") {
        setHealth(res);
        setHealthStatus("online");
      } else {
        setHealth(null);
        setHealthStatus("offline");
        setHealthError("The server at this address did not identify as bifolio-server.");
      }
    } catch (err) {
      setHealth(null);
      setHealthStatus("offline");
      setHealthError(err instanceof TmsApiError ? err.message : null);
    }
  }, []);

  const refreshProjects = useCallback(
    async (c: TmsClient, preferredId?: string) => {
      const list = await c.listProjects();
      setProjects(list);
      setSelectedProjectId((prev) => {
        if (preferredId && list.some((p) => p.id === preferredId)) return preferredId;
        if (prev && list.some((p) => p.id === prev)) return prev;
        return list[0]?.id ?? null;
      });
    },
    []
  );

  const refreshMe = useCallback(async () => {
    if (!token) return;
    try {
      const meRes = await client.me();
      setSession(meRes);
    } catch {
      saveStoredToken(null);
      setToken(null);
      setSession(null);
    }
  }, [client, token]);

  useEffect(() => {
    void checkHealth(serverUrl);
  }, [serverUrl, checkHealth]);

  useEffect(() => {
    if (!token) {
      setSession(null);
      setRestoringSession(false);
      return;
    }
    let cancelled = false;
    setRestoringSession(true);
    const activeClient = new TmsClient(serverUrl, token);
    void activeClient
      .me()
      .then(async (meRes) => {
        if (cancelled) return;
        setSession(meRes);
        await refreshProjects(activeClient);
      })
      .catch(() => {
        if (cancelled) return;
        saveStoredToken(null);
        setToken(null);
        setSession(null);
      })
      .finally(() => {
        if (!cancelled) setRestoringSession(false);
      });

    return () => {
      cancelled = true;
    };
  }, [serverUrl, token, refreshProjects]);

  const handleServerUrlChange = (nextUrl: string) => {
    const normalized = normalizeServerUrl(nextUrl);
    saveStoredServerUrl(normalized);
    setServerUrl(normalized);
  };

  const handleAuthenticated = async (auth: AuthResponse, confirmedUrl: string) => {
    const normalized = normalizeServerUrl(confirmedUrl);
    saveStoredServerUrl(normalized);
    saveStoredToken(auth.token);
    setServerUrl(normalized);
    setToken(auth.token);
    const authedClient = new TmsClient(normalized, auth.token);
    try {
      const meRes = await authedClient.me();
      setSession(meRes);
      await refreshProjects(authedClient);
      setActiveTab("dashboard");
    } catch {
      setSession({
        user: auth.user,
        tenant: auth.tenant,
        seats_used: 1,
        seat_limit: auth.tenant.seat_limit,
        max_segments_per_file: auth.tenant.plan === "free" ? 500 : null,
      });
    }
  };

  const handleLogout = async () => {
    try {
      await client.logout();
    } catch {
      // ignore network error on logout
    }
    saveStoredToken(null);
    setToken(null);
    setSession(null);
    setProjects([]);
    setSelectedProjectId(null);
    setActiveDoc(null);
    setActiveTab("dashboard");
  };

  if (restoringSession) {
    return (
      <section className="section">
        <div className="container">
          <div className="panel-card">
            <div className="folio-num">§01 · TMS</div>
            <h2>Restoring team workspace session...</h2>
            <p className="tms-muted">Connecting to {serverUrl}.</p>
          </div>
        </div>
      </section>
    );
  }

  if (!session || !token) {
    return (
      <AuthGate
        serverUrl={serverUrl}
        onServerUrlChange={handleServerUrlChange}
        health={health}
        healthStatus={healthStatus}
        healthError={healthError}
        onRecheckHealth={checkHealth}
        onAuthenticated={handleAuthenticated}
      />
    );
  }

  return (
    <div className="studio-shell">
      <div className="container">
        <div className="tms-workspace-banner" data-testid="tms-workspace-banner">
          <div className="tms-workspace-identity">
            <span className="local-trust-pill">Team Server · {session.tenant.name}</span>
            <span className="badge badge-info">
              {session.user.display_name} ({session.user.role})
            </span>
            <span className="badge">
              {session.tenant.plan.toUpperCase()} · {session.seats_used}/{session.seat_limit} seats
            </span>
            <span className="tms-muted mono" style={{ fontSize: "0.76rem" }}>
              {serverUrl}
            </span>
          </div>

          <div className="tms-action-row">
            <div className="tab-bar" role="tablist" aria-label="TMS sections">
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "dashboard"}
                className={`tab-btn${activeTab === "dashboard" ? " active" : ""}`}
                onClick={() => setActiveTab("dashboard")}
                data-testid="tms-nav-dashboard"
              >
                Projects &amp; Files
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "editor"}
                className={`tab-btn${activeTab === "editor" ? " active" : ""}`}
                disabled={!activeDoc}
                onClick={() => setActiveTab("editor")}
                data-testid="tms-nav-editor"
              >
                CAT Editor
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "admin"}
                className={`tab-btn${activeTab === "admin" ? " active" : ""}`}
                onClick={() => setActiveTab("admin")}
                data-testid="tms-nav-admin"
              >
                Team &amp; Audit
              </button>
            </div>

            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => onNavigate("/studio")}
            >
              Local Studio
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => void handleLogout()}
              data-testid="tms-logout-btn"
            >
              Sign Out
            </button>
          </div>
        </div>

        {activeTab === "dashboard" && (
          <ProjectDashboard
            client={client}
            userRole={session.user.role}
            projects={projects}
            selectedProjectId={selectedProjectId}
            onSelectProject={setSelectedProjectId}
            onProjectsChanged={(preferredId) => refreshProjects(client, preferredId)}
            onOpenDocument={(project, doc) => {
              setActiveDoc({ project, doc });
              setActiveTab("editor");
            }}
          />
        )}

        {activeTab === "editor" && activeDoc && (
          <CatEditor
            client={client}
            userRole={session.user.role}
            userEmail={session.user.email}
            project={activeDoc.project}
            document={activeDoc.doc}
            onBackToDashboard={() => setActiveTab("dashboard")}
          />
        )}

        {activeTab === "admin" && (
          <TeamAdminPanel
            client={client}
            currentUserId={session.user.id}
            userRole={session.user.role}
            onTenantUpdated={refreshMe}
          />
        )}
      </div>
    </div>
  );
}
