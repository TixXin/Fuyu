const VIEW_CALL = /\bcommands\s*\.\s*view\s*\(\s*(?:["'`]([^"'`]+)["'`]|([^\s"'`)]))/g;

export function checkCommandViews({ app, appKey, sources }) {
  const warnings = [];
  const commands = Array.isArray(app.commands) ? app.commands : [];
  const viewIds = new Set(commands.filter((command) => command?.mode === "view" && typeof command.id === "string").map((command) => command.id));
  const provided = new Set();
  let dynamic = false;
  for (const match of sources.matchAll(VIEW_CALL)) {
    if (match[1] !== undefined) provided.add(match[1]);
    else dynamic = true;
  }
  commands.forEach((command, index) => {
    if (command?.mode !== "view" || typeof command.id !== "string" || dynamic || provided.has(command.id)) return;
    warnings.push({
      path: `${appKey}.commands[${index}]`,
      code: "command-view-missing",
      message: `command "${command.id}" has mode "view", but the host code never calls ctx.commands.view("${command.id}", …): opening it in the quick panel shows an error`,
    });
  });
  for (const id of provided) {
    if (viewIds.has(id)) continue;
    warnings.push({
      path: `${appKey}.commands`,
      code: "command-view-mode",
      message: `the host code gives a view for command "${id}", but ${appKey}.commands has no command "${id}" with mode "view", so the quick panel never opens it`,
    });
  }
  return { errors: [], warnings };
}
