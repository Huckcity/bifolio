import type {
  LocaleId,
  LqaReport,
  Placeholder,
  RichText,
  SegmentState,
} from "./wasm";

export type TmsRole = "admin" | "manager" | "reviewer" | "translator";
export type LicenceTier = "free" | "pro" | "team" | "site";

export interface HealthResponse {
  status: string;
  service: string;
  version: string;
  timestamp: string;
}

export interface TenantRecord {
  id: string;
  name: string;
  slug: string;
  plan: LicenceTier;
  seat_limit: number;
  stripe_customer_id?: string | null;
  stripe_subscription_id?: string | null;
  licence_key?: string | null;
  created_at: string;
  updated_at: string;
}

export interface UserRecord {
  id: string;
  tenant_id: string;
  email: string;
  display_name: string;
  role: TmsRole;
  active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AuthResponse {
  token: string;
  expires_at: number;
  user: UserRecord;
  tenant: TenantRecord;
}

export interface MeResponse {
  user: UserRecord;
  tenant: TenantRecord;
  seats_used: number;
  seat_limit: number;
  max_segments_per_file?: number | null;
}

export interface ProjectRecord {
  id: string;
  tenant_id: string;
  name: string;
  slug: string;
  description?: string | null;
  source_locale: string;
  target_locales: string[];
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface ProjectStats {
  project_id: string;
  document_count: number;
  segment_count: number;
  translated_count: number;
  approved_count: number;
  tm_entry_count: number;
  glossary_count: number;
  lqa_run_count: number;
  latest_mqm_score?: number | null;
}

export interface DocumentRecord {
  id: string;
  tenant_id: string;
  project_id: string;
  name: string;
  original_path: string;
  source_format: string;
  source_locale: string;
  target_locale?: string | null;
  segment_count: number;
  translated_count: number;
  approved_count: number;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface SegmentRecord {
  id: string;
  tenant_id: string;
  project_id: string;
  document_id: string;
  file_id: string;
  unit_id: string;
  segment_key: string;
  ord: number;
  source: RichText;
  source_plain: string;
  target?: RichText | null;
  target_plain?: string | null;
  state: SegmentState;
  locked: boolean;
  approved: boolean;
  match_origin?: string | null;
  match_score?: number | null;
  updated_by?: string | null;
  updated_at: string;
}

export interface ImportDocumentResponse {
  document: DocumentRecord;
  segments: SegmentRecord[];
  srx_segmented: boolean;
}

export interface SegmentRevisionRecord {
  id: string;
  tenant_id: string;
  segment_id: string;
  revision_no: number;
  previous_target_plain?: string | null;
  new_target_plain?: string | null;
  previous_state: SegmentState;
  new_state: SegmentState;
  edited_by: string;
  comment?: string | null;
  created_at: string;
}

export interface SegmentCommentRecord {
  id: string;
  tenant_id: string;
  project_id: string;
  document_id: string;
  segment_id: string;
  author_id: string;
  author_email: string;
  body: string;
  resolved: boolean;
  created_at: string;
}

export interface SegmentDetailResponse {
  segment: SegmentRecord;
  revisions: SegmentRevisionRecord[];
  comments: SegmentCommentRecord[];
}

export interface PatchSegmentRequest {
  target_text?: string;
  target?: RichText;
  state?: SegmentState;
  approved?: boolean;
  locked?: boolean;
  match_origin?: string;
  match_score?: number;
  comment?: string;
  save_to_tm?: boolean;
}

export interface PatchSegmentResponse {
  segment: SegmentRecord;
  revision: SegmentRevisionRecord;
  saved_to_tm: boolean;
}

export interface SegmentIcuResponse {
  segment_id: string;
  source_locale: string;
  target_locale?: string | null;
  source_icu_valid: boolean;
  source_icu_error?: string | null;
  source_ast: unknown[];
  source_placeholders: Placeholder[];
  target_icu_valid?: boolean | null;
  target_icu_error?: string | null;
  target_ast: unknown[];
  target_placeholders: Placeholder[];
  missing_placeholders_in_target: string[];
  target_required_cardinal_categories: string[];
  sample_cardinal_category?: string | null;
  sample_ordinal_category?: string | null;
  pseudo_preview?: {
    original: string;
    transformed: string;
    expansion_actual: number;
    preserved_placeholders: Placeholder[];
  } | null;
}

export interface TmEntryRecord {
  id: string;
  tenant_id: string;
  project_id?: string | null;
  source_locale: string;
  target_locale: string;
  source: RichText;
  source_plain: string;
  target: RichText;
  target_plain: string;
  prev_context?: string | null;
  next_context?: string | null;
  key_context?: string | null;
  origin: string;
  domain?: string | null;
  usage_count: number;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface ImportTmxResponse {
  imported: number;
  project_id?: string | null;
}

export interface ServerTmMatch {
  unit_id: string;
  source: RichText;
  target: RichText;
  score: number;
  band: string;
  origin: string;
  penalties?: Array<{ reason: string; points: number }>;
  context_matched?: boolean;
  diff_hints?: string[];
}

export interface QueryTmResponse {
  query: string;
  total_tm_units: number;
  matches: ServerTmMatch[];
}

export interface ServerTmUnit {
  id: string;
  source_locale: LocaleId;
  target_locale: LocaleId;
  source: RichText;
  target: RichText;
  origin: string;
  domain?: string | null;
}

export interface GlossaryRecord {
  id: string;
  tenant_id: string;
  project_id?: string | null;
  name: string;
  source_locale: string;
  entry_count: number;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface LqaRunRecord {
  id: string;
  tenant_id: string;
  project_id: string;
  document_id: string;
  mqm_score: number;
  passed: boolean;
  issue_count: number;
  critical_count: number;
  error_count: number;
  warning_count: number;
  triggered_by: string;
  created_at: string;
}

export interface RunLqaResponse {
  run: LqaRunRecord;
  report: LqaReport;
  sarif: unknown;
}

export interface AuditLogRecord {
  id: string;
  tenant_id: string;
  actor_user_id?: string | null;
  actor_email?: string | null;
  action: string;
  resource_type: string;
  resource_id?: string | null;
  detail: unknown;
  ip_addr?: string | null;
  created_at: string;
}

export interface SubscriptionResponse {
  tenant: TenantRecord;
  seats_used: number;
  seat_limit: number;
  max_segments_per_file?: number | null;
  allows_pro_features: boolean;
  allows_team_features: boolean;
  allows_site_features: boolean;
}

export interface ApplyLicenceResponse {
  status: unknown;
  tenant: TenantRecord;
}

export interface WsEvent {
  event_type:
    | "presence_joined"
    | "presence_left"
    | "segment_focus"
    | "segment_updated"
    | "segment_commented"
    | "document_imported"
    | "lqa_completed"
    | string;
  tenant_id: string;
  project_id: string;
  document_id?: string | null;
  segment_id?: string | null;
  actor_user_id: string;
  actor_email: string;
  payload: Record<string, unknown>;
  timestamp: string;
}

export class TmsApiError extends Error {
  status: number;
  code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "TmsApiError";
    this.status = status;
    this.code = code;
  }
}

const TOKEN_STORAGE_KEY = "bifolio_tms_token";
const SERVER_URL_STORAGE_KEY = "bifolio_tms_server_url";

export function normalizeServerUrl(raw: string): string {
  const trimmed = raw.trim().replace(/\/+$/, "");
  if (!trimmed) {
    if (typeof window !== "undefined" && window.location.origin.startsWith("http")) {
      return window.location.origin;
    }
    return "http://127.0.0.1:8080";
  }
  return trimmed;
}

export function loadStoredServerUrl(): string {
  if (typeof window === "undefined") return "http://127.0.0.1:8080";
  const saved = window.sessionStorage.getItem(SERVER_URL_STORAGE_KEY);
  if (saved && saved.trim()) {
    return normalizeServerUrl(saved);
  }
  if (window.location.origin.startsWith("http")) {
    return window.location.origin;
  }
  return "http://127.0.0.1:8080";
}

export function saveStoredServerUrl(url: string): void {
  if (typeof window === "undefined") return;
  window.sessionStorage.setItem(SERVER_URL_STORAGE_KEY, normalizeServerUrl(url));
}

export function loadStoredToken(): string | null {
  if (typeof window === "undefined") return null;
  const tok = window.sessionStorage.getItem(TOKEN_STORAGE_KEY);
  return tok && tok.trim() ? tok : null;
}

export function saveStoredToken(token: string | null): void {
  if (typeof window === "undefined") return;
  if (token && token.trim()) {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, token.trim());
  } else {
    window.sessionStorage.removeItem(TOKEN_STORAGE_KEY);
  }
}

export interface ProjectWsHandle {
  sendFocusSegment: (segmentId: string) => void;
  close: () => void;
}

export interface ProjectWsCallbacks {
  onStatus: (status: "connecting" | "connected" | "disconnected") => void;
  onEvent: (event: WsEvent) => void;
}

export class TmsClient {
  readonly baseUrl: string;
  readonly token: string | null;

  constructor(baseUrl: string, token: string | null = null) {
    this.baseUrl = normalizeServerUrl(baseUrl);
    this.token = token;
  }

  private headers(hasJsonBody = false): Record<string, string> {
    const out: Record<string, string> = {};
    if (hasJsonBody) {
      out["Content-Type"] = "application/json";
    }
    if (this.token) {
      out["Authorization"] = `Bearer ${this.token}`;
    }
    return out;
  }

  private async requestJson<T>(
    method: string,
    path: string,
    body?: unknown
  ): Promise<T> {
    const url = `${this.baseUrl}${path}`;
    let resp: Response;
    try {
      resp = await fetch(url, {
        method,
        headers: this.headers(body !== undefined),
        body: body !== undefined ? JSON.stringify(body) : undefined,
      });
    } catch {
      throw new TmsApiError(
        0,
        "network_error",
        `Could not reach ${this.baseUrl}. Check that bifolio-server is running and accessible.`
      );
    }

    const contentType = resp.headers.get("content-type") || "";
    const text = await resp.text();
    let parsed: unknown = null;
    if (text && contentType.includes("json")) {
      try {
        parsed = JSON.parse(text);
      } catch {
        parsed = null;
      }
    }

    if (!resp.ok) {
      const errObj = (parsed as { error?: { code?: string; message?: string } } | null)?.error;
      throw new TmsApiError(
        resp.status,
        errObj?.code || "request_failed",
        errObj?.message || `Server returned HTTP ${resp.status}.`
      );
    }

    return (parsed ?? (text ? JSON.parse(text) : null)) as T;
  }

  async health(): Promise<HealthResponse> {
    return this.requestJson<HealthResponse>("GET", "/health");
  }

  async signup(req: {
    organization_name: string;
    email: string;
    display_name?: string;
    password: string;
  }): Promise<AuthResponse> {
    return this.requestJson<AuthResponse>("POST", "/api/v1/auth/signup", req);
  }

  async login(req: { email: string; password: string }): Promise<AuthResponse> {
    return this.requestJson<AuthResponse>("POST", "/api/v1/auth/login", req);
  }

  async logout(): Promise<{ ok: boolean }> {
    return this.requestJson<{ ok: boolean }>("POST", "/api/v1/auth/logout");
  }

  async me(): Promise<MeResponse> {
    return this.requestJson<MeResponse>("GET", "/api/v1/auth/me");
  }

  async listMembers(): Promise<UserRecord[]> {
    return this.requestJson<UserRecord[]>("GET", "/api/v1/auth/members");
  }

  async createMember(req: {
    email: string;
    display_name?: string;
    password: string;
    role: TmsRole;
  }): Promise<UserRecord> {
    return this.requestJson<UserRecord>("POST", "/api/v1/auth/members", req);
  }

  async updateMember(
    userId: string,
    req: { role?: TmsRole; active?: boolean }
  ): Promise<UserRecord> {
    return this.requestJson<UserRecord>(
      "PATCH",
      `/api/v1/auth/members/${encodeURIComponent(userId)}`,
      req
    );
  }

  async listAuditLogs(limit = 100): Promise<AuditLogRecord[]> {
    return this.requestJson<AuditLogRecord[]>(
      "GET",
      `/api/v1/audit-logs?limit=${limit}`
    );
  }

  async listProjects(): Promise<ProjectRecord[]> {
    return this.requestJson<ProjectRecord[]>("GET", "/api/v1/projects");
  }

  async createProject(req: {
    name: string;
    description?: string;
    source_locale: string;
    target_locales: string[];
  }): Promise<ProjectRecord> {
    return this.requestJson<ProjectRecord>("POST", "/api/v1/projects", req);
  }

  async deleteProject(projectId: string): Promise<{ deleted: boolean; id: string }> {
    return this.requestJson<{ deleted: boolean; id: string }>(
      "DELETE",
      `/api/v1/projects/${encodeURIComponent(projectId)}`
    );
  }

  async projectStats(projectId: string): Promise<ProjectStats> {
    return this.requestJson<ProjectStats>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/stats`
    );
  }

  async listDocuments(projectId: string): Promise<DocumentRecord[]> {
    return this.requestJson<DocumentRecord[]>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/documents`
    );
  }

  async importDocument(
    projectId: string,
    req: {
      name: string;
      original_path?: string;
      format?: string;
      content: string;
      source_locale?: string;
      target_locale?: string;
      segment_with_srx?: boolean;
    }
  ): Promise<ImportDocumentResponse> {
    return this.requestJson<ImportDocumentResponse>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/documents/import`,
      req
    );
  }

  async deleteDocument(
    projectId: string,
    docId: string
  ): Promise<{ deleted: boolean; id: string }> {
    return this.requestJson<{ deleted: boolean; id: string }>(
      "DELETE",
      `/api/v1/projects/${encodeURIComponent(projectId)}/documents/${encodeURIComponent(docId)}`
    );
  }

  async exportDocument(
    projectId: string,
    docId: string,
    format?: string
  ): Promise<{ content: string; filename: string; contentType: string }> {
    const qs = format ? `?format=${encodeURIComponent(format)}` : "";
    const url = `${this.baseUrl}/api/v1/projects/${encodeURIComponent(projectId)}/documents/${encodeURIComponent(docId)}/export${qs}`;
    const resp = await fetch(url, {
      method: "GET",
      headers: this.headers(false),
    });
    if (!resp.ok) {
      throw new TmsApiError(resp.status, "export_failed", `Export returned HTTP ${resp.status}.`);
    }
    const content = await resp.text();
    const contentType = resp.headers.get("content-type") || "application/octet-stream";
    const cd = resp.headers.get("content-disposition") || "";
    const match = cd.match(/filename="([^"]+)"/);
    const filename = match ? match[1] : "export.xlf";
    return { content, filename, contentType };
  }

  async listSegments(
    projectId: string,
    docId: string,
    opts?: { offset?: number; limit?: number; search?: string }
  ): Promise<SegmentRecord[]> {
    const params = new URLSearchParams();
    if (opts?.offset !== undefined) params.set("offset", String(opts.offset));
    if (opts?.limit !== undefined) params.set("limit", String(opts.limit));
    if (opts?.search) params.set("search", opts.search);
    const qs = params.toString() ? `?${params.toString()}` : "";
    return this.requestJson<SegmentRecord[]>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/documents/${encodeURIComponent(docId)}/segments${qs}`
    );
  }

  async getSegment(projectId: string, segId: string): Promise<SegmentDetailResponse> {
    return this.requestJson<SegmentDetailResponse>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/segments/${encodeURIComponent(segId)}`
    );
  }

  async updateSegment(
    projectId: string,
    segId: string,
    req: PatchSegmentRequest
  ): Promise<PatchSegmentResponse> {
    return this.requestJson<PatchSegmentResponse>(
      "PATCH",
      `/api/v1/projects/${encodeURIComponent(projectId)}/segments/${encodeURIComponent(segId)}`,
      req
    );
  }

  async addSegmentComment(
    projectId: string,
    segId: string,
    body: string
  ): Promise<SegmentCommentRecord> {
    return this.requestJson<SegmentCommentRecord>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/segments/${encodeURIComponent(segId)}/comments`,
      { body }
    );
  }

  async inspectSegmentIcu(
    projectId: string,
    segId: string,
    sampleNumber?: string
  ): Promise<SegmentIcuResponse> {
    const params = new URLSearchParams({ pseudo: "true" });
    if (sampleNumber && sampleNumber.trim()) {
      params.set("sample_number", sampleNumber.trim());
    }
    return this.requestJson<SegmentIcuResponse>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/segments/${encodeURIComponent(segId)}/icu?${params.toString()}`
    );
  }

  async listTmEntries(projectId: string, limit = 100): Promise<TmEntryRecord[]> {
    return this.requestJson<TmEntryRecord[]>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/tm/entries?limit=${limit}`
    );
  }

  async importTmx(
    projectId: string,
    tmxXml: string,
    tenantWide = false
  ): Promise<ImportTmxResponse> {
    return this.requestJson<ImportTmxResponse>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/tm/import-tmx`,
      { tmx_xml: tmxXml, tenant_wide: tenantWide }
    );
  }

  async exportTmx(projectId: string): Promise<string> {
    const url = `${this.baseUrl}/api/v1/projects/${encodeURIComponent(projectId)}/tm/export-tmx`;
    const resp = await fetch(url, {
      method: "GET",
      headers: this.headers(false),
    });
    if (!resp.ok) {
      throw new TmsApiError(resp.status, "export_tmx_failed", `TMX export returned HTTP ${resp.status}.`);
    }
    return resp.text();
  }

  async queryTm(
    projectId: string,
    req: {
      source_text: string;
      source_locale: string;
      target_locale: string;
      min_score?: number;
      max_results?: number;
    }
  ): Promise<QueryTmResponse> {
    return this.requestJson<QueryTmResponse>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/tm/query`,
      req
    );
  }

  async concordanceTm(
    projectId: string,
    term: string,
    locale: string,
    limit = 20
  ): Promise<ServerTmUnit[]> {
    return this.requestJson<ServerTmUnit[]>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/tm/concordance`,
      { term, locale, limit }
    );
  }

  async listGlossaries(projectId: string): Promise<GlossaryRecord[]> {
    return this.requestJson<GlossaryRecord[]>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/glossaries`
    );
  }

  async createGlossary(
    projectId: string,
    req: { name: string; tbx_xml: string; tenant_wide?: boolean }
  ): Promise<GlossaryRecord> {
    return this.requestJson<GlossaryRecord>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/glossaries`,
      req
    );
  }

  async listLqaRuns(projectId: string, docId: string): Promise<LqaRunRecord[]> {
    return this.requestJson<LqaRunRecord[]>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/documents/${encodeURIComponent(docId)}/lqa`
    );
  }

  async runDocumentLqa(
    projectId: string,
    docId: string,
    useGlossary = true
  ): Promise<RunLqaResponse> {
    return this.requestJson<RunLqaResponse>(
      "POST",
      `/api/v1/projects/${encodeURIComponent(projectId)}/documents/${encodeURIComponent(docId)}/lqa`,
      { use_glossary: useGlossary }
    );
  }

  async downloadSarif(projectId: string, runId: string): Promise<string> {
    const url = `${this.baseUrl}/api/v1/projects/${encodeURIComponent(projectId)}/lqa/${encodeURIComponent(runId)}/sarif`;
    const resp = await fetch(url, {
      method: "GET",
      headers: this.headers(false),
    });
    if (!resp.ok) {
      throw new TmsApiError(resp.status, "sarif_failed", `SARIF download returned HTTP ${resp.status}.`);
    }
    return resp.text();
  }

  async getSubscription(): Promise<SubscriptionResponse> {
    return this.requestJson<SubscriptionResponse>("GET", "/api/v1/billing/subscription");
  }

  async applyLicence(licenceKey: string): Promise<ApplyLicenceResponse> {
    return this.requestJson<ApplyLicenceResponse>("POST", "/api/v1/billing/licence", {
      licence_key: licenceKey,
    });
  }

  connectProjectWs(projectId: string, callbacks: ProjectWsCallbacks): ProjectWsHandle {
    if (!this.token || typeof WebSocket === "undefined") {
      callbacks.onStatus("disconnected");
      return {
        sendFocusSegment: () => {},
        close: () => {},
      };
    }

    const wsBase = this.baseUrl.replace(/^http:/i, "ws:").replace(/^https:/i, "wss:");
    const wsUrl = `${wsBase}/ws/projects/${encodeURIComponent(projectId)}?token=${encodeURIComponent(this.token)}`;
    let closedByCaller = false;
    let ws: WebSocket | null = null;
    let reconnectTimer: number | null = null;

    const connect = () => {
      if (closedByCaller) return;
      callbacks.onStatus("connecting");
      try {
        ws = new WebSocket(wsUrl);
      } catch {
        callbacks.onStatus("disconnected");
        return;
      }

      ws.onopen = () => {
        if (!closedByCaller) callbacks.onStatus("connected");
      };

      ws.onmessage = (evt) => {
        if (closedByCaller || typeof evt.data !== "string") return;
        try {
          const parsed = JSON.parse(evt.data) as WsEvent;
          callbacks.onEvent(parsed);
        } catch {
          // ignore malformed frame
        }
      };

      ws.onclose = () => {
        if (closedByCaller) return;
        callbacks.onStatus("disconnected");
        reconnectTimer = window.setTimeout(connect, 2500);
      };

      ws.onerror = () => {
        // onclose will handle status update
      };
    };

    connect();

    return {
      sendFocusSegment(segmentId: string) {
        if (ws && ws.readyState === WebSocket.OPEN) {
          ws.send(JSON.stringify({ type: "focus_segment", segment_id: segmentId }));
        }
      },
      close() {
        closedByCaller = true;
        if (reconnectTimer !== null) {
          window.clearTimeout(reconnectTimer);
        }
        if (ws) {
          ws.onclose = null;
          ws.close();
          ws = null;
        }
      },
    };
  }
}

export function triggerTextDownload(
  filename: string,
  content: string,
  mime = "text/plain; charset=utf-8"
): void {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}
