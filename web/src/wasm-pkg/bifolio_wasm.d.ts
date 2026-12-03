/* tslint:disable */
/* eslint-disable */

/**
 * Return the Bifolio WASM engine version string.
 */
export function bifolio_version(): string;

/**
 * Evaluate a CLDR 49 cardinal or ordinal plural category from an exact decimal/compact string.
 */
export function eval_plural(locale: string, value_str: string, ordinal: boolean): string;

/**
 * Re-emit an edited `Document` JSON into a native localization format.
 */
export function export_file(doc_json: string, format: string): string;

/**
 * Return the free-tier browser segment cap defined in `bifolio-core`.
 */
export function free_segment_limit(): number;

/**
 * Rank in-memory Translation Memory candidates against `source` without SQLite.
 */
export function fuzzy_match_memory(source: string, candidates_json: string, min_score: number): string;

/**
 * Parse and inspect a localization file into Bifolio's `Document` IR JSON.
 *
 * Free browser studio tier caps returned segments at 500 and sets `truncated_free_tier: true`.
 */
export function inspect_file(filename: string, content: string): string;

/**
 * Parse Mozilla Fluent 1.0 `.ftl` source into messages, terms, and recovery diagnostics.
 */
export function parse_fluent(ftl_source: string): string;

/**
 * Parse an ICU MessageFormat 1 or 2 string into AST nodes and extracted placeholders.
 */
export function parse_icu(message: string): string;

/**
 * Deterministically pseudo-localize `text` while preserving placeholders and inline tags.
 *
 * Supported modes: `"accented"`, `"expanded"`, `"rtl"`, `"bidi"`, `"brackets"`, `"compact"`.
 */
export function pseudo_localize(text: string, mode: string): string;

/**
 * Run Bifolio's 44-rule deterministic LQA engine against a `Document` JSON and optional TBX v3 glossary.
 *
 * Returns JSON containing the full `LqaReport`, structured `SarifReport`, and serialized `sarif_json`.
 */
export function run_lqa(doc_json: string, glossary_tbx_opt?: string | null): string;

/**
 * Segment text using Bifolio's LISA SRX 2.0 ruleset and UAX #29 baseline for `locale`.
 */
export function segment_text(locale: string, text: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly bifolio_version: () => [number, number];
    readonly eval_plural: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly export_file: (a: number, b: number, c: number, d: number) => [number, number];
    readonly free_segment_limit: () => number;
    readonly fuzzy_match_memory: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly inspect_file: (a: number, b: number, c: number, d: number) => [number, number];
    readonly parse_fluent: (a: number, b: number) => [number, number];
    readonly parse_icu: (a: number, b: number) => [number, number];
    readonly pseudo_localize: (a: number, b: number, c: number, d: number) => [number, number];
    readonly run_lqa: (a: number, b: number, c: number, d: number) => [number, number];
    readonly segment_text: (a: number, b: number, c: number, d: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
