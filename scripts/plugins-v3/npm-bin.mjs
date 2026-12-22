export const MIN_NODE = "22.15";

export function binSource(command, start) {
  const [major, minor] = MIN_NODE.split(".");
  return `#!/usr/bin/env node
const [major, minor] = process.versions.node.split(".").map(Number);

if (major < ${major} || (major === ${major} && minor < ${minor})) {
  process.stderr.write("error: ${command} needs Node ${MIN_NODE} or newer, and this is Node " + process.versions.node + ": install a newer one from https://nodejs.org\\n");
  process.exitCode = 1;
} else {
  import("../dist/index.mjs").then(${start}).then(
    (code) => {
      process.exitCode = code;
    },
    (error) => {
      process.stderr.write("error: " + (error instanceof Error ? error.message : String(error)) + "\\n");
      process.exitCode = 1;
    },
  );
}
`;
}
