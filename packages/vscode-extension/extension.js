const vscode = require("vscode");
const { parseQuery, pickTerminal } = require("./match.js");
const { startBridge } = require("./bridge.js");

let activeBridge = null;

async function showSessionTerminal(uri) {
  if (uri.path !== "/focus") {
    return;
  }
  const query = parseQuery(uri.query);
  const terminals = vscode.window.terminals;
  const processIds = await Promise.all(
    terminals.map((terminal) => Promise.resolve(terminal.processId).catch(() => undefined)),
  );
  const index = pickTerminal(
    terminals.map((terminal, i) => ({ processId: processIds[i], name: terminal.name })),
    query,
  );
  if (index >= 0) {
    terminals[index].show(false);
  }
}

function activate(context) {
  context.subscriptions.push(vscode.window.registerUriHandler({ handleUri: showSessionTerminal }));
  const bridge = startBridge({
    listTerminals: () => vscode.window.terminals,
    appName: vscode.env?.appName || "VS Code",
  });
  activeBridge = bridge;
  bridge.ready.catch(() => {});
  context.subscriptions.push({
    dispose: () => {
      void bridge.stop();
    },
  });
}

function deactivate() {
  const bridge = activeBridge;
  activeBridge = null;
  return bridge ? bridge.stop() : undefined;
}

module.exports = { activate, deactivate };
