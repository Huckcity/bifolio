import initWasm, {
  bifolio_version,
  eval_plural,
  export_file,
  free_segment_limit,
  fuzzy_match_memory,
  inspect_file,
  parse_fluent,
  parse_icu,
  pseudo_localize,
  run_lqa,
  segment_text,
} from "../wasm-pkg/bifolio_wasm";
import wasmUrl from "../wasm-pkg/bifolio_wasm_bg.wasm?url";

export interface InlineTag {
  id: string;
  kind: "open" | "close" | "placeholder" | "paired";
  name?: string;
  original_data?: string;
  equiv_text?: string;
  disp?: string;
  can_copy?: boolean;
  can_delete?: boolean;
  can_reorder?: boolean;
  paired_id?: string;
  position?: number;
}

export type TextPart =
  | { kind: "text"; value: string }
  | { kind: "tag"; value: InlineTag };

export interface RichText {
  parts: TextPart[];
}

export type SegmentState =
  | "initial"
  | "needs_translation"
  | "translated"
  | "needs_review"
  | "reviewed"
  | "final"
  | "signed_off"
  | "locked";

export interface Segment {
  id: string;
  unit_id?: string;
  source: RichText;
  target?: RichText | null;
  state: SegmentState;
  sub_state?: string;
  locked?: boolean;
  approved?: boolean;
  match_origin?: string;
  match_score?: number;
}

export interface TranslationUnit {
  id: string;
  key?: string;
  context?: string;
  segments: Segment[];
  max_length?: number;
  translate: boolean;
}

export interface LocaleId {
  language: string;
  script?: string;
  region?: string;
  variants?: string[];
  extensions?: string[];
}

export function formatLocale(loc?: LocaleId | string | null, fallback = "en"): string {
  if (!loc) return fallback;
  if (typeof loc === "string") return loc;
  const parts = [loc.language];
  if (loc.script) parts.push(loc.script);
  if (loc.region) parts.push(loc.region);
  if (loc.variants && loc.variants.length > 0) parts.push(...loc.variants);
  return parts.join("-");
}

export interface FileUnit {
  id: string;
  original_path: string;
  source_locale?: LocaleId;
  target_locale?: LocaleId;
  units: TranslationUnit[];
}

export interface BifolioDocument {
  id: string;
  source_format: string;
  source_locale: LocaleId;
  target_locale?: LocaleId | null;
  files: FileUnit[];
  metadata?: Record<string, string>;
}

export interface LqaIssue {
  rule_id: string;
  category: string;
  mqm: string;
  severity: "info" | "warning" | "error" | "critical";
  file_id?: string;
  unit_id?: string;
  segment_id: string;
  message: string;
  source_excerpt?: string;
  target_excerpt?: string;
  suggestion?: string;
  penalty_weight: number;
}

export interface LqaReport {
  document_id: string;
  source_locale: LocaleId;
  target_locale?: LocaleId | null;
  checked_segments: number;
  checked_words: number;
  issues: LqaIssue[];
  counts_by_severity: Record<string, number>;
  counts_by_category: Record<string, number>;
  mqm_score: number;
  passed: boolean;
}

export interface InspectResponse {
  ok: boolean;
  format?: string;
  total_segments: number;
  returned_segments: number;
  truncated_free_tier: boolean;
  free_limit: number;
  document?: BifolioDocument;
  validation_issues: LqaIssue[];
  error?: string;
}

export interface ExportResponse {
  ok: boolean;
  format?: string;
  extension?: string;
  content?: string;
  error?: string;
}

export interface LqaResponse {
  ok: boolean;
  report?: LqaReport;
  sarif?: unknown;
  sarif_json?: string;
  rule_count: number;
  glossary_entries: number;
  error?: string;
}

export interface Placeholder {
  raw: string;
  name?: string;
  position?: number;
  kind: string;
  format_spec?: string;
  span: [number, number];
}

export interface IcuParseResponse {
  ok: boolean;
  is_mf2: boolean;
  ast: unknown[];
  placeholders: Placeholder[];
  error?: string;
}

export interface EvalPluralResponse {
  ok: boolean;
  locale: string;
  value: string;
  ordinal: boolean;
  category?: string;
  required_categories: string[];
  operands?: {
    i: string;
    v: number;
    w: number;
    f: string;
    t: string;
    c: number;
  };
  error?: string;
}

export interface FluentMessageSummary {
  id: string;
  has_value: boolean;
  attributes: string[];
  variables: string[];
}

export interface FluentTermSummary {
  id: string;
  attributes: string[];
}

export interface FluentDiagnostic {
  message: string;
  offset: number;
}

export interface FluentParseResponse {
  ok: boolean;
  messages: FluentMessageSummary[];
  terms: FluentTermSummary[];
  diagnostics: FluentDiagnostic[];
  entry_count: number;
  error?: string;
}

export interface SegmentedSpan {
  text: string;
  start_byte: number;
  end_byte: number;
  leading_ws?: string;
  trailing_ws?: string;
}

export interface SegmentTextResponse {
  ok: boolean;
  locale: string;
  matched_rules: string[];
  segments: SegmentedSpan[];
  error?: string;
}

export interface PseudoResponse {
  ok: boolean;
  mode: string;
  original: string;
  transformed: string;
  expansion_actual: number;
  preserved_placeholders: Placeholder[];
  error?: string;
}

export interface MemoryCandidate {
  id: string;
  source: string;
  target: string;
  domain?: string;
  origin?: string;
}

export interface MemoryFuzzyMatch {
  unit_id: string;
  source: string;
  target: string;
  score: number;
  band: string;
  origin: string;
  domain?: string;
  penalties: Array<{ reason: string; points: number }>;
  context_matched: boolean;
  diff_hints: string[];
}

export interface FuzzyMatchResponse {
  ok: boolean;
  source: string;
  matches: MemoryFuzzyMatch[];
  error?: string;
}

export interface WasmEngineHandle {
  version: string;
  freeLimit: number;
  initMs: number;
  inspectFile: (filename: string, content: string) => InspectResponse;
  exportFile: (doc: BifolioDocument, format?: string) => ExportResponse;
  runLqa: (doc: BifolioDocument, glossaryTbx?: string | null) => LqaResponse;
  parseIcu: (message: string) => IcuParseResponse;
  evalPlural: (locale: string, valueStr: string, ordinal: boolean) => EvalPluralResponse;
  parseFluent: (ftlSource: string) => FluentParseResponse;
  segmentText: (locale: string, text: string) => SegmentTextResponse;
  pseudoLocalize: (text: string, mode: string) => PseudoResponse;
  fuzzyMatchMemory: (
    source: string,
    candidates: MemoryCandidate[],
    minScore: number
  ) => FuzzyMatchResponse;
}

let cachedHandle: Promise<WasmEngineHandle> | null = null;

export function loadBifolioWasm(): Promise<WasmEngineHandle> {
  if (!cachedHandle) {
    cachedHandle = (async () => {
      const t0 = performance.now();
      await initWasm({ module_or_path: wasmUrl });
      const initMs = Math.round((performance.now() - t0) * 10) / 10;
      const version = bifolio_version();
      const freeLimit = free_segment_limit();

      return {
        version,
        freeLimit,
        initMs,
        inspectFile(filename: string, content: string): InspectResponse {
          return JSON.parse(inspect_file(filename, content)) as InspectResponse;
        },
        exportFile(doc: BifolioDocument, format = "auto"): ExportResponse {
          return JSON.parse(export_file(JSON.stringify(doc), format)) as ExportResponse;
        },
        runLqa(doc: BifolioDocument, glossaryTbx?: string | null): LqaResponse {
          return JSON.parse(
            run_lqa(JSON.stringify(doc), glossaryTbx && glossaryTbx.trim() ? glossaryTbx : undefined)
          ) as LqaResponse;
        },
        parseIcu(message: string): IcuParseResponse {
          return JSON.parse(parse_icu(message)) as IcuParseResponse;
        },
        evalPlural(locale: string, valueStr: string, ordinal: boolean): EvalPluralResponse {
          return JSON.parse(eval_plural(locale, valueStr, ordinal)) as EvalPluralResponse;
        },
        parseFluent(ftlSource: string): FluentParseResponse {
          return JSON.parse(parse_fluent(ftlSource)) as FluentParseResponse;
        },
        segmentText(locale: string, text: string): SegmentTextResponse {
          return JSON.parse(segment_text(locale, text)) as SegmentTextResponse;
        },
        pseudoLocalize(text: string, mode: string): PseudoResponse {
          return JSON.parse(pseudo_localize(text, mode)) as PseudoResponse;
        },
        fuzzyMatchMemory(
          source: string,
          candidates: MemoryCandidate[],
          minScore: number
        ): FuzzyMatchResponse {
          return JSON.parse(
            fuzzy_match_memory(source, JSON.stringify(candidates), minScore)
          ) as FuzzyMatchResponse;
        },
      };
    })();
  }
  return cachedHandle;
}

export function richTextToPlain(rt?: RichText | null): string {
  if (!rt || !Array.isArray(rt.parts)) return "";
  return rt.parts
    .map((p) => (p.kind === "text" ? p.value : p.value.disp || p.value.equiv_text || ""))
    .join("");
}

export function plainToRichText(text: string, preserveTagsFrom?: RichText | null): RichText {
  if (!preserveTagsFrom || !preserveTagsFrom.parts.some((p) => p.kind === "tag")) {
    return { parts: text ? [{ kind: "text", value: text }] : [] };
  }
  // When user edits plain text in a segment that had inline tags, keep text clean;
  // inline tags from source remain visible as pills in the source column and can be inserted.
  return { parts: text ? [{ kind: "text", value: text }] : [] };
}
