import { spawn } from 'child_process';
import * as path from 'path';

export interface BifolioClientOptions {
  executablePath: string;
  glossaryPath?: string;
  licenceKey?: string;
  cwd?: string;
  timeoutMs?: number;
}

export type LqaSeverity = 'info' | 'warning' | 'error' | 'critical';

export interface LqaIssue {
  rule_id: string;
  category: string;
  mqm: string;
  severity: LqaSeverity;
  file_id?: string | null;
  unit_id?: string | null;
  segment_id: string;
  message: string;
  source_excerpt?: string | null;
  target_excerpt?: string | null;
  span?: [number, number] | null;
  suggestion?: string | null;
  penalty_weight?: number;
}

export interface LqaReport {
  document_id: string;
  source_locale: string;
  target_locale?: string | null;
  checked_segments: number;
  checked_words: number;
  issues: LqaIssue[];
  counts_by_severity: Record<string, number>;
  counts_by_category: Record<string, number>;
  mqm_score: number;
  passed: boolean;
}

export interface IcuPlaceholder {
  raw: string;
  name?: string | null;
  position?: number | null;
  kind: string;
  format_spec?: string | null;
  span: [number, number];
}

export interface IcuParseItem {
  id: string;
  ok: boolean;
  placeholders: IcuPlaceholder[];
  error?: string | null;
}

export interface IcuParseBatchResult {
  results: IcuParseItem[];
}

export interface FtlDiagnostic {
  message: string;
  offset: number;
}

export interface FtlParseSummary {
  ok: boolean;
  file?: string;
  messages: Array<{
    id: string;
    has_value: boolean;
    attributes: string[];
    variables: string[];
  }>;
  terms: Array<{
    id: string;
    attributes: string[];
  }>;
  diagnostics: FtlDiagnostic[];
}

export interface LicenceStatus {
  status: 'valid' | 'expired' | 'invalid_signature' | 'malformed' | 'missing';
  claims?: {
    licence_id: string;
    tier: string;
    holder_email: string;
    holder_org?: string | null;
    seats: number;
    expires_at: string;
  };
  grace_days_remaining?: number;
  reason?: string;
}

interface ExecResult {
  code: number;
  stdout: string;
  stderr: string;
}

/**
 * Thin process client invoking the local `bifolio` CLI binary with strict JSON stdout parsing.
 */
export class BifolioCliClient {
  private readonly options: BifolioClientOptions;

  constructor(options: BifolioClientOptions) {
    this.options = options;
  }

  /**
   * Run `bifolio lqa <filePath> --json` (and optional `--glossary`).
   * Note: exit code 2 indicates a valid LQA report with Critical/Error findings.
   */
  public async runLqa(filePath: string): Promise<LqaReport> {
    const args = ['lqa', filePath, '--format', 'auto', '--json'];
    if (this.options.glossaryPath && this.options.glossaryPath.trim().length > 0) {
      args.push('--glossary', this.options.glossaryPath.trim());
    }

    const res = await this.exec(args);
    if (res.code !== 0 && res.code !== 2) {
      throw new Error(
        `bifolio lqa failed (exit ${res.code}): ${res.stderr.trim() || res.stdout.trim()}`
      );
    }
    return this.parseJson<LqaReport>(res.stdout, 'bifolio lqa');
  }

  /**
   * Run `bifolio icu-parse --stdin --json` on a JSONL batch of ICU candidate strings.
   */
  public async parseIcuBatch(
    items: Array<{ id: string; message: string }>
  ): Promise<IcuParseBatchResult> {
    if (items.length === 0) {
      return { results: [] };
    }
    const stdinPayload = items.map((item) => JSON.stringify(item)).join('\n') + '\n';
    const res = await this.exec(['icu-parse', '--stdin', '--json'], stdinPayload);
    if (res.code !== 0) {
      throw new Error(
        `bifolio icu-parse failed (exit ${res.code}): ${res.stderr.trim() || res.stdout.trim()}`
      );
    }
    return this.parseJson<IcuParseBatchResult>(res.stdout, 'bifolio icu-parse');
  }

  /**
   * Run `bifolio ftl-parse <filePath> --json` for Mozilla Fluent `.ftl` syntax diagnostics.
   */
  public async parseFluentFile(filePath: string): Promise<FtlParseSummary> {
    const res = await this.exec(['ftl-parse', filePath, '--json']);
    if (res.code !== 0 && res.code !== 2) {
      throw new Error(
        `bifolio ftl-parse failed (exit ${res.code}): ${res.stderr.trim() || res.stdout.trim()}`
      );
    }
    return this.parseJson<FtlParseSummary>(res.stdout, 'bifolio ftl-parse');
  }

  /**
   * Run `bifolio licence status --json` to inspect active Free/Pro/Team/Site licence status.
   */
  public async checkLicenceStatus(): Promise<LicenceStatus> {
    const args = ['licence', 'status', '--json'];
    if (this.options.licenceKey && this.options.licenceKey.trim().length > 0) {
      args.push('--key', this.options.licenceKey.trim());
    }
    const res = await this.exec(args);
    if (res.code !== 0 && res.code !== 2) {
      throw new Error(
        `bifolio licence status failed (exit ${res.code}): ${res.stderr.trim() || res.stdout.trim()}`
      );
    }
    return this.parseJson<LicenceStatus>(res.stdout, 'bifolio licence status');
  }

  private exec(args: string[], stdinText?: string): Promise<ExecResult> {
    const timeoutMs = this.options.timeoutMs ?? 15_000;
    const env: NodeJS.ProcessEnv = { ...process.env };
    if (this.options.licenceKey && this.options.licenceKey.trim().length > 0) {
      env.BIFOLIO_LICENCE_KEY = this.options.licenceKey.trim();
    }

    return new Promise((resolve, reject) => {
      const child = spawn(this.options.executablePath, args, {
        cwd: this.options.cwd || path.dirname(args[1] || process.cwd()),
        env,
        stdio: ['pipe', 'pipe', 'pipe'],
      });

      let stdout = '';
      let stderr = '';
      let settled = false;

      const timer = setTimeout(() => {
        if (!settled) {
          settled = true;
          child.kill('SIGTERM');
          reject(new Error(`bifolio timed out after ${timeoutMs}ms`));
        }
      }, timeoutMs);

      child.stdout.setEncoding('utf8');
      child.stderr.setEncoding('utf8');
      child.stdout.on('data', (chunk: string) => {
        stdout += chunk;
      });
      child.stderr.on('data', (chunk: string) => {
        stderr += chunk;
      });

      child.on('error', (err: Error) => {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          reject(
            new Error(
              `Unable to launch '${this.options.executablePath}': ${err.message}. Configure "bifolio.executablePath" in Settings.`
            )
          );
        }
      });

      child.on('close', (code: number | null) => {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          resolve({ code: code ?? 1, stdout, stderr });
        }
      });

      if (stdinText !== undefined) {
        child.stdin.write(stdinText);
      }
      child.stdin.end();
    });
  }

  private parseJson<T>(raw: string, label: string): T {
    try {
      return JSON.parse(raw) as T;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      throw new Error(`Invalid JSON from ${label}: ${msg}`);
    }
  }
}

const ACCENT_MAP: Record<string, string> = {
  a: 'å', b: 'ƀ', c: 'ç', d: 'đ', e: 'ë', f: 'ƒ', g: 'ğ', h: 'ĥ',
  i: 'ï', j: 'ĵ', k: 'ķ', l: 'ĺ', m: 'ɱ', n: 'ñ', o: 'ö', p: 'þ',
  q: 'ǫ', r: 'ŕ', s: 'š', t: 'ţ', u: 'ü', v: 'ṽ', w: 'ŵ', x: 'ẋ',
  y: 'ÿ', z: 'ž',
  A: 'Å', B: 'Ɓ', C: 'Ç', D: 'Đ', E: 'Ë', F: 'Ƒ', G: 'Ğ', H: 'Ĥ',
  I: 'Ï', J: 'Ĵ', K: 'Ķ', L: 'Ĺ', M: 'Ɱ', N: 'Ñ', O: 'Ö', P: 'Þ',
  Q: 'Ǫ', R: 'Ŕ', S: 'Š', T: 'Ţ', U: 'Ü', V: 'Ṽ', W: 'Ŵ', X: 'Ẋ',
  Y: 'Ÿ', Z: 'Ž',
};

/**
 * Deterministic placeholder-preserving pseudo-localization preview helper
 * (preserves ICU `{var}`, Fluent `{ $var }`, printf `%s`/`%1$d`, and inline XML tags).
 */
export function previewPseudoLocalize(input: string, expansionRatio = 1.35): string {
  const tokenPattern = /(\{\s*\$?[A-Za-z_][A-Za-z0-9_.-]*\s*\}|%(?:\d+\$)?[-+0 #']*\d*(?:\.\d+)?[hlL]?[diuoxXfFeEgGaAcspn%]|<\/?[A-Za-z][^>]*>)/g;
  const parts = input.split(tokenPattern);
  const transformed = parts
    .map((part, idx) => {
      if (idx % 2 === 1) {
        return part;
      }
      let out = '';
      for (const ch of part) {
        out += ACCENT_MAP[ch] ?? ch;
      }
      return out;
    })
    .join('');

  const targetLen = Math.ceil(input.length * Math.max(1.0, expansionRatio));
  const deficit = Math.max(0, targetLen - transformed.length - 4);
  const pad = deficit > 0 ? ' ' + '~'.repeat(deficit) : '';
  return `[!! ${transformed}${pad} !!]`;
}
