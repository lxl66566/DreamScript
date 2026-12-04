import * as vscode from 'vscode';
import {
  LanguageClient,
  type LanguageClientOptions,
  type ServerOptions,
  TransportKind,
} from 'vscode-languageclient/node';

import { terminalLine } from './commands';
import { resolveServer } from './server';
import { START_TIMEOUT_MS, startClient } from './startup';

let client: LanguageClient | undefined;

export function activate(context: vscode.ExtensionContext): void {
  const server = resolveServer(
    vscode.workspace.getConfiguration('dreamscript').get('serverPath'),
    process.env,
    process.platform,
  );
  if (server.found) {
    const outputChannel = vscode.window.createOutputChannel('DreamScript', {
      log: true,
    });
    context.subscriptions.push(outputChannel);
    const serverOptions: ServerOptions = {
      args: [...server.args],
      command: server.command,
      transport: TransportKind.stdio,
    };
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
  let terminal: undefined | vscode.Terminal;
  context.subscriptions.push(
    vscode.window.onDidCloseTerminal(closed => {
      if (closed === terminal) {
        terminal = undefined;
      }
    }),
  );

  function send(parts: readonly string[]): void {
    if (!terminal) {
      terminal = vscode.window.createTerminal({
        cwd: vscode.workspace.workspaceFolders?.[0]?.uri,
        name: 'DreamScript',
      });
      context.subscriptions.push(terminal);
    }
    terminal.show(true);
    terminal.sendText(terminalLine(serverCommand(), parts), true);
  }

  function withActiveFile(subcommand: string): void {
    const file = activeDsFile();
    if (file) {
      send([subcommand, file.fsPath]);
    } else {
      void vscode.window.showInformationMessage(
        'DreamScript: open a saved .ds file in the editor first.',
      );
    }
  }

  context.subscriptions.push(
    vscode.commands.registerCommand('dreamscript.run', () => {
      withActiveFile('run');
    }),
    vscode.commands.registerCommand('dreamscript.dev', () => {
      withActiveFile('dev');
    }),
    vscode.commands.registerCommand('dreamscript.repl', () => {
      send(['repl']);
    }),
    vscode.commands.registerCommand('dreamscript.test', () => {
      send(['test', '.']);
    }),
  );
}
