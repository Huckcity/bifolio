import * as vscode from 'vscode';
import { previewPseudoLocalize } from './client';
import { BifolioDiagnosticsManager, classifyDocument } from './diagnostics';

export function activate(context: vscode.ExtensionContext): void {
  const output = vscode.window.createOutputChannel('Bifolio');
  const diagnostics = new BifolioDiagnosticsManager(output);

  const statusBar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 100);
  statusBar.command = 'bifolio.runLqa';
  statusBar.text = '$(globe) Bifolio';
  statusBar.tooltip = 'Click to run Bifolio LQA Check on the active file';
  statusBar.show();

  context.subscriptions.push(output, diagnostics, statusBar);

  // Command 1: Bifolio: Run LQA Check
  const runLqaCmd = vscode.commands.registerCommand('bifolio.runLqa', async () => {
    const editor = vscode.window.activeTextEditor;
    if (!editor) {
      void vscode.window.showWarningMessage('Open a localization file (.xlf, .po, .ftl, strings.xml) to run Bifolio LQA.');
      return;
    }

    const doc = editor.document;
    const classified = classifyDocument(doc);
    if (!classified.supported) {
      void vscode.window.showWarningMessage(
        `Bifolio LQA supports .xlf, .xliff, .po, .ftl, and strings.xml files (got "${doc.fileName}").`
      );
      return;
    }

    statusBar.text = '$(sync~spin) Bifolio LQA...';
    try {
      const report = await diagnostics.refreshDocument(doc);
      if (!report) {
        statusBar.text = '$(globe) Bifolio';
        void vscode.window.showErrorMessage(
          'Bifolio LQA did not produce a report. See Output -> Bifolio for details.'
        );
        return;
      }

      const mqm = report.mqm_score.toFixed(1);
      const count = report.issues.length;
      statusBar.text = report.passed
        ? `$(check) Bifolio MQM ${mqm}`
        : `$(error) Bifolio MQM ${mqm} (${count})`;

      if (report.passed) {
        void vscode.window.showInformationMessage(
          `Bifolio LQA PASS — MQM ${mqm}/100 (${report.checked_segments} segments, ${count} issue(s)).`
        );
      } else {
        void vscode.window.showWarningMessage(
          `Bifolio LQA FAIL — MQM ${mqm}/100 with ${count} issue(s). Check the Problems panel.`
        );
      }
    } catch (err) {
      statusBar.text = '$(warning) Bifolio';
      const msg = err instanceof Error ? err.message : String(err);
      void vscode.window.showErrorMessage(`Bifolio LQA failed: ${msg}`);
    }
  });

  // Command 2: Bifolio: Preview Pseudo-Localization
  const pseudoCmd = vscode.commands.registerCommand('bifolio.previewPseudoLocalization', async () => {
    const editor = vscode.window.activeTextEditor;
    let sourceText = '';
    if (editor && !editor.selection.isEmpty) {
      sourceText = editor.document.getText(editor.selection);
    } else {
      const prompted = await vscode.window.showInputBox({
        prompt: 'Enter a source string to preview deterministic pseudo-localization',
        placeHolder: 'Save {count} changes to <b>{fileName}</b>',
      });
      if (!prompted) {
        return;
      }
      sourceText = prompted;
    }

    const cfg = vscode.workspace.getConfiguration('bifolio', editor?.document.uri);
    const expansionRatio = cfg.get<number>('pseudoExpansionRatio', 1.35);
    const transformed = previewPseudoLocalize(sourceText, expansionRatio);

    output.appendLine('--- Bifolio Pseudo-Localization Preview ---');
    output.appendLine(`Original:    ${sourceText}`);
    output.appendLine(`Transformed: ${transformed}`);
    output.appendLine(
      `Expansion:   ${sourceText.length} -> ${transformed.length} chars (${(
        transformed.length / Math.max(1, sourceText.length)
      ).toFixed(2)}x)`
    );
    output.show(true);

    void vscode.window.showInformationMessage(`Pseudo-L10n: ${transformed}`);
  });

  // Command 3: Bifolio: Check Licence Status
  const licenceCmd = vscode.commands.registerCommand('bifolio.checkLicenceStatus', async () => {
    const client = diagnostics.buildClient(vscode.window.activeTextEditor?.document);
    try {
      const status = await client.checkLicenceStatus();
      output.appendLine(`[licence] ${JSON.stringify(status)}`);
      if (status.status === 'valid' && status.claims) {
        void vscode.window.showInformationMessage(
          `Bifolio Licence: ${status.claims.tier.toUpperCase()} (${status.claims.seats} seats, holder: ${status.claims.holder_email}, expires: ${status.claims.expires_at})`
        );
      } else if (status.status === 'missing') {
        void vscode.window.showInformationMessage(
          'Bifolio Licence: Free tier (no commercial licence key configured).'
        );
      } else {
        void vscode.window.showWarningMessage(
          `Bifolio Licence status: ${status.status}${status.reason ? ` (${status.reason})` : ''}`
        );
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      void vscode.window.showErrorMessage(`Unable to check Bifolio licence status: ${msg}`);
    }
  });

  context.subscriptions.push(runLqaCmd, pseudoCmd, licenceCmd);

  // Live diagnostics lifecycle hooks
  const isLiveEnabled = (doc: vscode.TextDocument): boolean => {
    const cfg = vscode.workspace.getConfiguration('bifolio', doc.uri);
    return cfg.get<boolean>('enableLiveDiagnostics', true);
  };

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (isLiveEnabled(doc) && classifyDocument(doc).supported) {
        void diagnostics.refreshDocument(doc);
      }
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (isLiveEnabled(doc) && classifyDocument(doc).supported) {
        void diagnostics.refreshDocument(doc);
      }
    }),
    vscode.workspace.onDidChangeTextDocument((event) => {
      const doc = event.document;
      if (isLiveEnabled(doc) && classifyDocument(doc).supported) {
        const debounceMs = vscode.workspace
          .getConfiguration('bifolio', doc.uri)
          .get<number>('debounceMs', 500);
        diagnostics.scheduleRefresh(doc, debounceMs);
      }
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      diagnostics.clear(doc.uri);
    })
  );

  // Refresh any already-open supported localization files on activation
  for (const doc of vscode.workspace.textDocuments) {
    if (isLiveEnabled(doc) && classifyDocument(doc).supported) {
      void diagnostics.refreshDocument(doc);
    }
  }
}

export function deactivate(): void {
  // All disposables are registered on ExtensionContext.subscriptions.
}
