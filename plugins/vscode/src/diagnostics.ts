import * as fs from 'fs/promises';
import * as os from 'os';
import * as path from 'path';
import * as vscode from 'vscode';
import { BifolioCliClient, LqaIssue, LqaReport, LqaSeverity } from './client';

export interface SupportedFileCheck {
  supported: boolean;
  kind: 'xliff' | 'po' | 'ftl' | 'android_xml' | 'unknown';
}

/**
 * Determine whether a VS Code document is a supported Bifolio localization file
 * (`.xlf`, `.xliff`, `.sdlxliff`, `.mqxliff`, `.po`, `.ftl`, or Android `strings.xml`).
 */
export function classifyDocument(doc: vscode.TextDocument): SupportedFileCheck {
  if (doc.uri.scheme !== 'file' && doc.uri.scheme !== 'untitled') {
    return { supported: false, kind: 'unknown' };
  }
  const fileName = path.basename(doc.fileName).toLowerCase();
  if (
    fileName.endsWith('.xlf') ||
    fileName.endsWith('.xliff') ||
    fileName.endsWith('.sdlxliff') ||
    fileName.endsWith('.mqxliff')
  ) {
    return { supported: true, kind: 'xliff' };
  }
  if (fileName.endsWith('.po') || fileName.endsWith('.pot')) {
    return { supported: true, kind: 'po' };
  }
  if (fileName.endsWith('.ftl')) {
    return { supported: true, kind: 'ftl' };
  }
  if (fileName === 'strings.xml' || (fileName.endsWith('.xml') && doc.getText().includes('<resources'))) {
    return { supported: true, kind: 'android_xml' };
  }
  return { supported: false, kind: 'unknown' };
}

/**
 * Manages live inline VS Code diagnostics by spawning `bifolio lqa --json` and
 * `bifolio icu-parse --json` (plus `bifolio ftl-parse --json` for Fluent `.ftl`).
 */
export class BifolioDiagnosticsManager implements vscode.Disposable {
  private readonly collection: vscode.DiagnosticCollection;
  private readonly output: vscode.OutputChannel;
  private readonly timers = new Map<string, NodeJS.Timeout>();

  constructor(output: vscode.OutputChannel) {
    this.collection = vscode.languages.createDiagnosticCollection('bifolio');
    this.output = output;
  }

  public dispose(): void {
    for (const timer of this.timers.values()) {
      clearTimeout(timer);
    }
    this.timers.clear();
    this.collection.dispose();
  }

  public clear(uri: vscode.Uri): void {
    this.collection.delete(uri);
  }

  /**
   * Schedule a debounced live analysis after document edits.
   */
  public scheduleRefresh(doc: vscode.TextDocument, debounceMs: number): void {
    const key = doc.uri.toString();
    const existing = this.timers.get(key);
    if (existing) {
      clearTimeout(existing);
    }
    const handle = setTimeout(() => {
      this.timers.delete(key);
      void this.refreshDocument(doc);
    }, debounceMs);
    this.timers.set(key, handle);
  }

  /**
   * Immediately run Bifolio LQA and ICU checks against `doc` and publish inline diagnostics.
   */
  public async refreshDocument(doc: vscode.TextDocument): Promise<LqaReport | undefined> {
    const classified = classifyDocument(doc);
    if (!classified.supported) {
      return undefined;
    }

    const client = this.buildClient(doc);
    const diagnostics: vscode.Diagnostic[] = [];
    let report: LqaReport | undefined;

    // For unsaved edits, write a temporary file preserving extension so `bifolio` sees live buffer contents.
    const { filePath, cleanup } = await this.materializeDocument(doc);
    try {
      // 1. Run full deterministic LQA (`bifolio lqa --json`)
      try {
        report = await client.runLqa(filePath);
        for (const issue of report.issues) {
          diagnostics.push(this.lqaIssueToDiagnostic(doc, issue));
        }
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        this.output.appendLine(`[lqa] ${doc.fileName}: ${msg}`);
      }

      // 2. Run ICU MessageFormat 1 & 2 validation (`bifolio icu-parse --stdin --json`) on candidate messages
      const icuCandidates = extractIcuCandidates(doc);
      if (icuCandidates.length > 0) {
        try {
          const icuRes = await client.parseIcuBatch(
            icuCandidates.map((c) => ({ id: c.id, message: c.message }))
          );
          const byId = new Map(icuCandidates.map((c) => [c.id, c]));
          for (const item of icuRes.results) {
            if (!item.ok && item.error) {
              const cand = byId.get(item.id);
              if (cand) {
                const diag = new vscode.Diagnostic(
                  cand.range,
                  `ICU syntax error: ${item.error}`,
                  vscode.DiagnosticSeverity.Error
                );
                diag.source = 'Bifolio ICU';
                diag.code = 'BIFOLIO-ICU-SYNTAX';
                diagnostics.push(diag);
              }
            }
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          this.output.appendLine(`[icu-parse] ${doc.fileName}: ${msg}`);
        }
      }

      // 3. For Fluent `.ftl`, also surface parser syntax diagnostics (`bifolio ftl-parse --json`)
      if (classified.kind === 'ftl') {
        try {
          const ftlRes = await client.parseFluentFile(filePath);
          for (const fdiag of ftlRes.diagnostics) {
            const pos = doc.positionAt(Math.min(fdiag.offset, doc.getText().length));
            const line = doc.lineAt(pos.line);
            const diag = new vscode.Diagnostic(
              new vscode.Range(pos, line.range.end),
              fdiag.message,
              vscode.DiagnosticSeverity.Error
            );
            diag.source = 'Bifolio Fluent';
            diag.code = 'BIFOLIO-FTL-SYNTAX';
            diagnostics.push(diag);
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          this.output.appendLine(`[ftl-parse] ${doc.fileName}: ${msg}`);
        }
      }

      this.collection.set(doc.uri, diagnostics);
      return report;
    } finally {
      await cleanup();
    }
  }

  public buildClient(doc?: vscode.TextDocument): BifolioCliClient {
    const cfg = vscode.workspace.getConfiguration('bifolio', doc?.uri);
    const executablePath = cfg.get<string>('executablePath', 'bifolio');
    const glossaryPath = cfg.get<string>('glossaryPath', '');
    const licenceKey = cfg.get<string>('licenceKey', '');
    const workspaceFolder = doc
      ? vscode.workspace.getWorkspaceFolder(doc.uri)?.uri.fsPath
      : vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;

    return new BifolioCliClient({
      executablePath,
      glossaryPath: glossaryPath || undefined,
      licenceKey: licenceKey || undefined,
      cwd: workspaceFolder,
    });
  }

  private async materializeDocument(
    doc: vscode.TextDocument
  ): Promise<{ filePath: string; cleanup: () => Promise<void> }> {
    if (!doc.isDirty && doc.uri.scheme === 'file') {
      return { filePath: doc.uri.fsPath, cleanup: async () => undefined };
    }
    const ext = path.extname(doc.fileName) || '.xlf';
    const base = path.basename(doc.fileName, ext) || 'buffer';
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'bifolio-vscode-'));
    const tmpFile = path.join(tmpDir, `${base}${ext}`);
    await fs.writeFile(tmpFile, doc.getText(), 'utf8');
    return {
      filePath: tmpFile,
      cleanup: async () => {
        await fs.rm(tmpDir, { recursive: true, force: true });
      },
    };
  }

  private lqaIssueToDiagnostic(doc: vscode.TextDocument, issue: LqaIssue): vscode.Diagnostic {
    const range = locateIssueRange(doc, issue);
    const severity = mapSeverity(issue.severity);
    const suggestionSuffix = issue.suggestion ? ` (Suggestion: ${issue.suggestion})` : '';
    const message = `[${issue.rule_id}] ${issue.message}${suggestionSuffix}`;
    const diag = new vscode.Diagnostic(range, message, severity);
    diag.source = 'Bifolio LQA';
    diag.code = issue.rule_id;
    return diag;
  }
}

function mapSeverity(sev: LqaSeverity): vscode.DiagnosticSeverity {
  switch (sev) {
    case 'critical':
    case 'error':
      return vscode.DiagnosticSeverity.Error;
    case 'warning':
      return vscode.DiagnosticSeverity.Warning;
    case 'info':
    default:
      return vscode.DiagnosticSeverity.Information;
  }
}

function locateIssueRange(doc: vscode.TextDocument, issue: LqaIssue): vscode.Range {
  const fullText = doc.getText();
  const candidates = [
    issue.target_excerpt,
    issue.source_excerpt,
    issue.unit_id,
    issue.segment_id,
  ].filter((v): v is string => typeof v === 'string' && v.trim().length > 0);

  for (const needle of candidates) {
    const idx = fullText.indexOf(needle);
    if (idx >= 0) {
      const start = doc.positionAt(idx);
      const end = doc.positionAt(Math.min(idx + needle.length, fullText.length));
      return new vscode.Range(start, end);
    }
  }

  const firstLine = doc.lineCount > 0 ? doc.lineAt(0).range : new vscode.Range(0, 0, 0, 0);
  return firstLine;
}

interface IcuCandidate {
  id: string;
  message: string;
  range: vscode.Range;
}

/**
 * Scan localization documents for ICU MessageFormat strings (plural/select/selectordinal or brace
 * expressions) inside XLIFF `<source>`/`<target>`, PO `msgstr`, or Android `<string>` elements.
 */
function extractIcuCandidates(doc: vscode.TextDocument): IcuCandidate[] {
  const text = doc.getText();
  const candidates: IcuCandidate[] = [];
  const patterns: RegExp[] = [
    /<(?:source|target|string)\b[^>]*>([^<]*\{[^<]*)<\/(?:source|target|string)>/g,
    /^msgstr\s+"([^"]*\{[^"]*)"$/gm,
  ];

  let idx = 0;
  for (const regex of patterns) {
    let match: RegExpExecArray | null;
    while ((match = regex.exec(text)) !== null) {
      const rawMsg = match[1];
      if (!rawMsg || (!rawMsg.includes(', plural,') && !rawMsg.includes(', select,') && !rawMsg.includes(', selectordinal,'))) {
        continue;
      }
      const innerOffset = match.index + match[0].indexOf(rawMsg);
      const start = doc.positionAt(innerOffset);
      const end = doc.positionAt(innerOffset + rawMsg.length);
      idx += 1;
      candidates.push({
        id: `icu-${idx}`,
        message: rawMsg.replace(/\\"/g, '"'),
        range: new vscode.Range(start, end),
      });
    }
  }
  return candidates;
}
