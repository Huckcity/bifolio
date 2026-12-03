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
  notes?: unknown[];
  metadata?: Record<string, string>;
}

export interface TranslationUnit {
  id: string;
  key?: string;
  context?: string;
  segments: Segment[];
  notes?: unknown[];
  plurals?: unknown;
  max_length?: number;
  max_width_px?: number;
  translate: boolean;
  metadata?: Record<string, string>;
}

export interface LocaleId {
  language: string;
  script?: string;
  region?: string;
  variants?: string[];
  extensions?: string[];
}

export interface FileUnit {
  id: string;
  original_path: string;
  source_locale?: LocaleId | null;
  target_locale?: LocaleId | null;
  units: TranslationUnit[];
  skeleton?: unknown;
  metadata?: Record<string, string>;
}

export interface BifolioDocument {
  id: string;
  source_format: string;
  source_locale: LocaleId;
  target_locale?: LocaleId | null;
  files: FileUnit[];
  skeleton?: unknown;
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

export interface OpenFileResponse {
  ok: boolean;
  path: string;
  file_name: string;
  format?: string;
  total_segments: number;
  returned_segments: number;
  truncated_free_tier: boolean;
  free_limit: number;
  licence_tier: string;
  licence_required: boolean;
  upgrade_url?: string;
  document?: BifolioDocument;
  validation_issues: LqaIssue[];
  error?: string;
}

export interface SaveFileResponse {
  ok: boolean;
  path: string;
  format?: string;
  bytes_written: number;
  error?: string;
}

export interface ImportTmxResponse {
  ok: boolean;
  tmx_path: string;
  db_path: string;
  imported_units: number;
  total_units_in_db: number;
  licence_required: boolean;
  upgrade_url?: string;
  error?: string;
}

export interface TmUnit {
  id: string;
  source_locale: LocaleId;
  target_locale: LocaleId;
  source: RichText;
  target: RichText;
  prev_context?: string;
  next_context?: string;
  key_context?: string;
  origin: string;
  domain?: string;
  usage_count: number;
}

export interface MatchPenalty {
  reason: string;
  points: number;
}

export interface TmMatch {
  unit_id: string;
  source: RichText;
  target: RichText;
  score: number;
  band: string;
  origin: string;
  penalties?: MatchPenalty[];
  context_matched?: boolean;
  diff_hints?: string[];
}

export interface QueryTmResponse {
  ok: boolean;
  db_path: string;
  source: string;
  matches: TmMatch[];
  total_units_in_db: number;
  error?: string;
}

export interface ConcordanceResponse {
  ok: boolean;
  db_path: string;
  term: string;
  units: TmUnit[];
  error?: string;
}

export interface LeverageBucket {
  band: string;
  segments: number;
  words: number;
  chars: number;
  weighted_words: number;
}

export interface WordCountStats {
  segments: number;
  source_words: number;
  source_chars: number;
  target_words: number;
  target_chars: number;
}

export interface LeverageReport {
  source_locale: LocaleId;
  target_locale: LocaleId;
  total: WordCountStats;
  buckets: LeverageBucket[];
  repetitions: WordCountStats;
  weighted_word_count: number;
  estimated_savings_pct: number;
}

export interface LeverageResponse {
  ok: boolean;
  db_path: string;
  report?: LeverageReport;
  total_units_in_db: number;
  licence_required: boolean;
  upgrade_url?: string;
  error?: string;
}

export interface GlossaryTerm {
  locale: LocaleId;
  term: string;
  case_sensitive: boolean;
  forbidden: boolean;
  part_of_speech?: string;
  notes?: string;
}

export interface GlossaryEntry {
  id: string;
  domain?: string;
  definition?: string;
  terms: GlossaryTerm[];
}

export interface Glossary {
  name: string;
  source_locale: LocaleId;
  entries: GlossaryEntry[];
}

export interface LoadTbxResponse {
  ok: boolean;
  path: string;
  name: string;
  source_locale: string;
  entry_count: number;
  glossary?: Glossary;
  glossary_json?: string;
  error?: string;
}

export interface NativeLqaResponse {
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

export interface SegmentedSpan {
  text: string;
  start_byte: number;
  end_byte: number;
}

export interface SegmentSrxResponse {
  ok: boolean;
  locale: string;
  matched_rules: string[];
  segments: SegmentedSpan[];
  error?: string;
}

export interface PseudoLocalizeResponse {
  ok: boolean;
  mode: string;
  original: string;
  transformed: string;
  expansion_actual: number;
  preserved_placeholders: Placeholder[];
  error?: string;
}

export interface ExportReviewPackResponse {
  ok: boolean;
  out_path: string;
  format: string;
  bytes_written: number;
  segment_count: number;
  licence_required: boolean;
  upgrade_url?: string;
  error?: string;
}

export interface SaveTextResponse {
  ok: boolean;
  path: string;
  bytes_written: number;
  error?: string;
}

export interface LicenceClaims {
  licence_id: string;
  tier: string;
  holder_email: string;
  holder_org?: string;
  seats: number;
  issued_at: string;
  expires_at: string;
  features: string[];
  key_id: string;
}

export interface LicenceStatusResponse {
  ok: boolean;
  status_kind: string;
  tier: string;
  active: boolean;
  source?: string;
  licence_file_path?: string;
  claims?: LicenceClaims;
  grace_days_remaining?: number;
  free_segment_limit: number;
  upgrade_url: string;
  message: string;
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

export function richTextToPlain(rt?: RichText | null): string {
  if (!rt || !Array.isArray(rt.parts)) return "";
  return rt.parts
    .map((p) => {
      if (p.kind === "text") return p.value;
      return p.value.equiv_text ?? p.value.disp ?? `{tag:${p.value.id}}`;
    })
    .join("");
}

export function plainToRichText(text: string): RichText {
  return {
    parts: text.length > 0 ? [{ kind: "text", value: text }] : [],
  };
}
