import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  BifolioDocument,
  ConcordanceResponse,
  EvalPluralResponse,
  ExportReviewPackResponse,
  IcuParseResponse,
  ImportTmxResponse,
  LeverageResponse,
  LicenceStatusResponse,
  LoadTbxResponse,
  NativeLqaResponse,
  OpenFileResponse,
  PseudoLocalizeResponse,
  QueryTmResponse,
  SaveFileResponse,
  SaveTextResponse,
  SegmentSrxResponse,
} from "../types/bifolio";
import { SAMPLE_DESKTOP_DOCUMENT, SAMPLE_LQA_REPORT, SAMPLE_TM_MATCHES } from "./demoFixture";
import { richTextToPlain } from "../types/bifolio";

type MockInvokeFn = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    __BIFOLIO_TAURI_MOCK__?: MockInvokeFn;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

async function callBackend<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (typeof window !== "undefined" && typeof window.__BIFOLIO_TAURI_MOCK__ === "function") {
    return (await window.__BIFOLIO_TAURI_MOCK__(cmd, args)) as T;
  }
  if (isTauriRuntime()) {
    return await invoke<T>(cmd, args);
  }
  return browserFallbackInvoke<T>(cmd, args);
}

function browserFallbackInvoke<T>(cmd: string, args: Record<string, unknown>): T {
  switch (cmd) {
    case "get_startup_file":
      return null as T;
    case "get_default_tm_db_path":
      return "~/.config/bifolio/desktop-tm.sqlite" as T;
    case "get_licence_status":
      return {
        ok: true,
        status_kind: "missing",
        tier: "free",
        active: false,
        licence_file_path: "~/.config/bifolio/licence.key",
        free_segment_limit: 500,
        upgrade_url: "https://bifolio.io/#pricing",
        message:
          "Free tier active (up to 500 segments per file). Activate an offline Ed25519 key for unlimited segments, batch TM leverage, and review packs.",
      } as T;
    case "activate_licence_key": {
      const key = String(args.key ?? "").trim();
      if (key.startsWith("BFL1.") || key.startsWith("BIFOLIO-v1.")) {
        return {
          ok: true,
          status_kind: "valid",
          tier: "pro",
          active: true,
          source: "Config file (~/.config/bifolio/licence.key)",
          licence_file_path: "~/.config/bifolio/licence.key",
          claims: {
            licence_id: "BFL-2026-000142",
            tier: "pro",
            holder_email: "lead@example.com",
            holder_org: "ALGD Localization Lab",
            seats: 1,
            issued_at: "2026-01-01T00:00:00Z",
            expires_at: "2027-01-01T00:00:00Z",
            features: ["tm", "lqa_sarif", "review_pack", "unlimited_segments"],
            key_id: "prod-2026-1",
          },
          free_segment_limit: 500,
          upgrade_url: "https://bifolio.io/#pricing",
          message: "Verified Pro offline licence BFL-2026-000142 for lead@example.com.",
        } as T;
      }
      return {
        ok: false,
        status_kind: "invalid_signature",
        tier: "free",
        active: false,
        licence_file_path: "~/.config/bifolio/licence.key",
        free_segment_limit: 500,
        upgrade_url: "https://bifolio.io/#pricing",
        message: "Ed25519 signature verification failed: expected BFL1.<payload>.<signature>.",
      } as T;
    }
    case "open_local_file":
      return {
        ok: true,
        path: String(args.path ?? "release-proof.xlf"),
        file_name: String(args.path ?? "release-proof.xlf").split("/").pop() ?? "release-proof.xlf",
        format: "xliff21",
        total_segments: 4,
        returned_segments: 4,
        truncated_free_tier: false,
        free_limit: 500,
        licence_tier: "free",
        licence_required: false,
        document: structuredClone(SAMPLE_DESKTOP_DOCUMENT),
        validation_issues: [],
      } as T;
    case "save_local_file":
      return {
        ok: true,
        path: String(args.path ?? "release-proof.xlf"),
        format: "xliff21",
        bytes_written: 1842,
      } as T;
    case "run_native_lqa": {
      try {
        const doc = JSON.parse(String(args.docJson ?? args.doc_json ?? "{}")) as BifolioDocument;
        const firstSeg = doc.files?.[0]?.units?.[0]?.segments?.[0];
        const target = richTextToPlain(firstSeg?.target);
        const hasCount = target.includes("{count}");
        const hasForbidden = target.includes("Workspatz");
        const issues = SAMPLE_LQA_REPORT.issues.filter((i) => {
          if (i.rule_id === "LQA-ICU-003" && hasCount) return false;
          if (i.rule_id === "LQA-TERM-002" && !hasForbidden) return false;
          return true;
        });
        const score = issues.length === 0 ? 100.0 : Math.max(0, 100 - issues.length * 14.3);
        const report = {
          ...SAMPLE_LQA_REPORT,
          issues,
          mqm_score: Number(score.toFixed(1)),
          passed: issues.length === 0,
        };
        return {
          ok: true,
          report,
          sarif_json: JSON.stringify(
            {
              $schema: "https://json.schemastore.org/sarif-2.1.0.json",
              version: "2.1.0",
              runs: [{ tool: { driver: { name: "Bifolio LQA" } }, results: issues }],
            },
            null,
            2,
          ),
          rule_count: 44,
          glossary_entries: 2,
        } as T;
      } catch {
        return {
          ok: true,
          report: SAMPLE_LQA_REPORT,
          sarif_json: "{}",
          rule_count: 44,
          glossary_entries: 2,
        } as T;
      }
    }
    case "query_local_tm":
      return {
        ok: true,
        db_path: String(args.dbPath ?? args.db_path ?? "~/.config/bifolio/desktop-tm.sqlite"),
        source: String(args.source ?? ""),
        matches: SAMPLE_TM_MATCHES,
        total_units_in_db: 12840,
      } as T;
    case "concordance_local_tm":
      return {
        ok: true,
        db_path: String(args.dbPath ?? args.db_path ?? ""),
        term: String(args.term ?? ""),
        units: [
          {
            id: "tu-82",
            source_locale: { language: "en", region: "US" },
            target_locale: { language: "de", region: "DE" },
            source: { parts: [{ kind: "text", value: "Open workspace for {count} project files." }] },
            target: {
              parts: [
                { kind: "text", value: "Arbeitsbereich für {count} Lokalisierungsdateien öffnen." },
              ],
            },
            origin: "tm",
            usage_count: 4,
          },
        ],
      } as T;
    case "parse_icu_native": {
      const msg = String(args.msg ?? "");
      return {
        ok: true,
        is_mf2: msg.trim().startsWith(".input") || msg.trim().startsWith(".match"),
        ast: [{ kind: "message", raw: msg }],
        placeholders: [{ raw: "{count}", name: "count", kind: "icu", span: [0, 7] }],
      } as T;
    }
    case "eval_plural_native":
      return {
        ok: true,
        locale: String(args.locale ?? "pl"),
        value: String(args.value ?? "2"),
        ordinal: Boolean(args.ordinal),
        category: String(args.locale ?? "pl").startsWith("pl") ? "few" : "other",
        required_categories: ["one", "few", "many", "other"],
        operands: { i: String(args.value ?? "2"), v: 0, w: 0, f: "0", t: "0", c: 0 },
      } as T;
    case "segment_srx_native": {
      const text = String(args.text ?? "");
      const parts = text
        .split(/(?<!\b(?:Dr|Mr|Mrs|Ms|Prof|vs|e\.g|i\.e)\.)(?<=[.!?])\s+/)
        .filter(Boolean)
        .map((s, idx) => ({ text: s, start_byte: idx * 20, end_byte: idx * 20 + s.length }));
      return {
        ok: true,
        locale: String(args.locale ?? "en-US"),
        matched_rules: ["en", "default"],
        segments: parts,
      } as T;
    }
    case "pseudo_localize_native": {
      const text = String(args.text ?? "");
      return {
        ok: true,
        mode: String(args.mode ?? "expanded"),
        original: text,
        transformed: `[!! ${text} — ëxpäñdëd !!]`,
        expansion_actual: 1.38,
        preserved_placeholders: [],
      } as T;
    }
    case "analyze_leverage":
      return {
        ok: true,
        db_path: String(args.dbPath ?? "~/.config/bifolio/desktop-tm.sqlite"),
        total_units_in_db: 12840,
        licence_required: false,
        report: {
          source_locale: { language: "en", region: "US" },
          target_locale: { language: "de", region: "DE" },
          total: { segments: 4, source_words: 35, source_chars: 221, target_words: 31, target_chars: 238 },
          repetitions: { segments: 0, source_words: 0, source_chars: 0, target_words: 0, target_chars: 0 },
          buckets: [
            { band: "context_101", segments: 1, words: 9, chars: 58, weighted_words: 0 },
            { band: "exact_100", segments: 1, words: 9, chars: 56, weighted_words: 1.8 },
            { band: "fuzzy_85_94", segments: 1, words: 10, chars: 61, weighted_words: 6.0 },
            { band: "fuzzy_75_84", segments: 1, words: 7, chars: 46, weighted_words: 5.6 },
          ],
          weighted_word_count: 13.4,
          estimated_savings_pct: 61.7,
        },
      } as T;
    case "export_review_pack":
      return {
        ok: true,
        out_path: String(args.outPath ?? "review-pack.html"),
        format: String(args.format ?? "html"),
        bytes_written: 14280,
        segment_count: 4,
        licence_required: false,
      } as T;
    case "save_text_file":
      return {
        ok: true,
        path: String(args.path ?? "report.sarif.json"),
        bytes_written: String(args.content ?? "").length,
      } as T;
    default:
      return { ok: false, error: `Unsupported fallback command: ${cmd}` } as T;
  }
}

export const desktopApi = {
  openLocalFile: (path: string) => callBackend<OpenFileResponse>("open_local_file", { path }),

  saveLocalFile: (docJson: string, path: string, formatOverride?: string) =>
    callBackend<SaveFileResponse>("save_local_file", {
      docJson,
      path,
      formatOverride: formatOverride ?? null,
    }),

  importLocalTmx: (tmxPath: string, dbPath?: string) =>
    callBackend<ImportTmxResponse>("import_local_tmx", {
      tmxPath,
      dbPath: dbPath ?? null,
    }),

  queryLocalTm: (
    dbPath: string,
    source: string,
    minScore = 55,
    limit = 6,
    sourceLocale?: string,
    targetLocale?: string,
  ) =>
    callBackend<QueryTmResponse>("query_local_tm", {
      dbPath,
      source,
      minScore,
      limit,
      sourceLocale: sourceLocale ?? null,
      targetLocale: targetLocale ?? null,
    }),

  concordanceLocalTm: (dbPath: string, term: string, locale?: string, limit = 15) =>
    callBackend<ConcordanceResponse>("concordance_local_tm", {
      dbPath,
      term,
      locale: locale ?? null,
      limit,
    }),

  analyzeLeverage: (docJson: string, dbPath: string, minScore = 50) =>
    callBackend<LeverageResponse>("analyze_leverage", {
      docJson,
      dbPath,
      minScore,
    }),

  loadLocalTbx: (path: string) => callBackend<LoadTbxResponse>("load_local_tbx", { path }),

  runNativeLqa: (docJson: string, glossaryJson?: string | null) =>
    callBackend<NativeLqaResponse>("run_native_lqa", {
      docJson,
      glossaryJson: glossaryJson ?? null,
    }),

  parseIcuNative: (msg: string) => callBackend<IcuParseResponse>("parse_icu_native", { msg }),

  evalPluralNative: (locale: string, value: string, ordinal: boolean) =>
    callBackend<EvalPluralResponse>("eval_plural_native", { locale, value, ordinal }),

  segmentSrxNative: (locale: string, text: string) =>
    callBackend<SegmentSrxResponse>("segment_srx_native", { locale, text }),

  pseudoLocalizeNative: (text: string, mode: string) =>
    callBackend<PseudoLocalizeResponse>("pseudo_localize_native", { text, mode }),

  exportReviewPack: (docJson: string, outPath: string, format: string, reviewerName?: string) =>
    callBackend<ExportReviewPackResponse>("export_review_pack", {
      docJson,
      outPath,
      format,
      reviewerName: reviewerName ?? null,
    }),

  saveTextFile: (path: string, content: string) =>
    callBackend<SaveTextResponse>("save_text_file", { path, content }),

  getLicenceStatus: () => callBackend<LicenceStatusResponse>("get_licence_status"),

  activateLicenceKey: (key: string) =>
    callBackend<LicenceStatusResponse>("activate_licence_key", { key }),

  getStartupFile: () => callBackend<string | null>("get_startup_file"),

  getDefaultTmDbPath: () => callBackend<string>("get_default_tm_db_path"),

  pickLocalizationFile: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const picked = await openDialog({
      multiple: false,
      title: "Open Localization File",
      filters: [
        {
          name: "Localization Files",
          extensions: [
            "xlf",
            "xliff",
            "sdlxliff",
            "mqxliff",
            "po",
            "pot",
            "ftl",
            "xml",
            "strings",
            "xcstrings",
            "json",
            "arb",
            "yaml",
            "yml",
            "properties",
            "tmx",
            "tbx",
          ],
        },
        { name: "All Files", extensions: ["*"] },
      ],
    });
    return typeof picked === "string" ? picked : null;
  },

  pickTmxFile: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const picked = await openDialog({
      multiple: false,
      title: "Import TMX 1.4b Translation Memory",
      filters: [{ name: "TMX Translation Memory", extensions: ["tmx", "xml"] }],
    });
    return typeof picked === "string" ? picked : null;
  },

  pickTbxFile: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const picked = await openDialog({
      multiple: false,
      title: "Load TBX v3 Termbase",
      filters: [{ name: "TBX Termbase", extensions: ["tbx", "xml"] }],
    });
    return typeof picked === "string" ? picked : null;
  },

  pickSavePath: async (defaultName: string, extensions: string[], filterName: string) => {
    if (!isTauriRuntime()) return defaultName;
    const picked = await saveDialog({
      defaultPath: defaultName,
      filters: [{ name: filterName, extensions }],
    });
    return typeof picked === "string" ? picked : null;
  },

  openExternalUrl: async (url: string) => {
    if (isTauriRuntime()) {
      await openUrl(url);
    } else {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },

  onMenuAction: async (handler: (actionId: string) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return () => {};
    return await listen<string>("menu-action", (event) => handler(event.payload));
  },

  onOpenFileRequest: async (handler: (path: string) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return () => {};
    return await listen<string>("open-file-request", (event) => handler(event.payload));
  },

  onNativeDragDrop: async (
    onHover: (hovering: boolean) => void,
    onDropPaths: (paths: string[]) => void,
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return () => {};
    return await getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "over" || event.payload.type === "enter") {
        onHover(true);
      } else if (event.payload.type === "drop") {
        onHover(false);
        onDropPaths(event.payload.paths);
      } else {
        onHover(false);
      }
    });
  },
};
