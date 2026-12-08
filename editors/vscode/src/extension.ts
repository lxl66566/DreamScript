import * as vscode from 'vscode';
import {
  LanguageClient,
  type LanguageClientOptions,
  type ServerOptions,
} from 'vscode-languageclient/node';

import {
  devParts,
  terminalLine,
  terminalName,
  type TerminalKind,
} from './commands';
import { resolveServer, serverLaunch } from './server';
import { START_TIMEOUT_MS, startClient } from './startup';

let client: LanguageClient | undefined;

export function activate(context: vscode.ExtensionContext): void {
  const server = resolveServer(
    vscode.workspace.getConfiguration('dreamscript').get('serverPath'),
    process.env,
    process.platform,
    vscode.workspace.workspaceFolders?.[0]?.uri.fsPath,
  );
  if (server.found) {
    const outputChannel = vscode.window.createOutputChannel('DreamScript', {
      log: true,
    });
    context.subscriptions.push(outputChannel);
    const serverOptions: ServerOptions = serverLaunch(server);
    const clientOptions: LanguageClientOptions = {
      documentSelector: [{ language: 'dreamscript', scheme: 'file' }],
      outputChannel,
    };
    client = new LanguageClient(
      'dreamscript',
      'DreamScript Language Server',
      serverOptions,
      clientOptions,
    );
    startClient(client, {
      launch: [server.command, ...server.args].join(' '),
      outputChannel: outputChannel.name,
      report(message) {
        void vscode.window.showErrorMessage(message);
      },
      timeoutMs: START_TIMEOUT_MS,
    });
    context.subscriptions.push(client);
  } else {
    void vscode.window.showWarningMessage(
      `DreamScript: server '${server.command}' not found. Install ds or set dreamscript.serverPath, then reload the window.`,
    );
  }
  registerTerminalCommands(context, () => server.command);
}

export function deactivate(): Promise<void> | undefined {
  return client?.stop();
}

/** The active editor's file URI when it is a saved DreamScript document. */
function activeDsFile(): undefined | vscode.Uri {
  const document = vscode.window.activeTextEditor?.document;
  if (
    document?.languageId === 'dreamscript' &&
    document.uri.scheme === 'file'
  ) {
    return document.uri;
  }
  return undefined;
}

function registerTerminalCommands(
  context: vscode.ExtensionContext,
  serverCommand: () => string,
): void {
  // One terminal per kind: the two foreground commands keep their process
  // on dedicated terminals, so a later command line can never land in a
  // running repl's or watch's stdin; run and test share one.
  const terminals = new Map<TerminalKind, vscode.Terminal>();
  context.subscriptions.push(
    vscode.window.onDidCloseTerminal(closed => {
      for (const [kind, terminal] of terminals) {
        if (closed === terminal) {
          terminals.delete(kind);
        }
      }
    }),
  );

  function send(kind: TerminalKind, parts: readonly string[]): void {
    let terminal = terminals.get(kind);
    if (!terminal) {
      terminal = vscode.window.createTerminal({
        cwd: vscode.workspace.workspaceFolders?.[0]?.uri,
        name: terminalName(kind),
      });
      terminals.set(kind, terminal);
      context.subscriptions.push(terminal);
    }
    terminal.show(true);
    terminal.sendText(terminalLine(serverCommand(), parts), true);
  }

  function withActiveFile(
    kind: TerminalKind,
    parts: (file: string) => readonly string[],
  ): void {
    const file = activeDsFile();
    if (file) {
      send(kind, parts(file.fsPath));
    } else {
      void vscode.window.showInformationMessage(
        'DreamScript: open a saved .ds file in the editor first.',
      );
    }
  }

  context.subscriptions.push(
    vscode.commands.registerCommand('dreamscript.run', () => {
      withActiveFile('shared', file => ['run', file]);
    }),
    vscode.commands.registerCommand('dreamscript.dev', () => {
      withActiveFile('dev', devParts);
    }),
    vscode.commands.registerCommand('dreamscript.repl', () => {
      send('repl', ['repl']);
    }),
    vscode.commands.registerCommand('dreamscript.test', () => {
      send('shared', ['test', '.']);
    }),
  );
}
