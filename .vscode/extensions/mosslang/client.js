const path = require("path");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function activate(context) {
  const serverCommand = path.resolve(
    "/home/james/mosslang/rust/target/debug/moss-lsp"
  );

  client = new LanguageClient(
    "moss-lsp",
    "Moss Language Server",
    { command: serverCommand },
    {
      documentSelector: [{ scheme: "file", language: "moss" }]
    }
  );

  context.subscriptions.push(client.start());
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };