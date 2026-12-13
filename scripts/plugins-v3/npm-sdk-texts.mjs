export const MIT_LICENSE = `MIT License

Copyright (c) 2026 TixXin

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
`;

export const FUYU_PLUGIN_README = `# fuyu-plugin

SDK, command line and test host for [Fuyu](https://github.com/TixXin/fuyu) plugins.

## Quick start

\`\`\`sh
npm create fuyu-plugin@latest my-plugin -- --owner <github-user> --name my-plugin
cd my-plugin
npm install
npx fuyu-plugin check
npx fuyu-plugin pack
\`\`\`

## Commands

| Command | What it does |
|---|---|
| \`build\` | Build the plugin into \`build/package/\` |
| \`check\` | What the market would stop, without running the plugin (\`--market\`, \`--strict\`); every problem ends with a code that \`docs/errors.md\` explains |
| \`test\` | Build the plugin and run the tests in \`tests/\` (TypeScript too) with Node's test runner; \`createTestHost\` loads that build |
| \`pack\` | Build and write a \`.fuyu\` package |
| \`dev\` | Build, register the plugin in Fuyu, rebuild on changes and print its log from Fuyu; \`--inspect\` opens a Node debugger |
| \`logs\` | Read the log Fuyu writes for the plugin under development (\`--follow\`, \`--json\`) |
| \`data\` | List the data, settings and secret names Fuyu keeps for the plugin; \`--reset\` starts it fresh |
| \`diag\` | Why a plugin waits or failed: each reason with a code and a fix, what it depends on and who depends on it |
| \`call\`, \`emit\`, \`trigger\` | Call a service as the plugin under development, send it a service event, or send an event Fuyu sends (an agent session changing, the screen locking, a timer due…) with sample data; \`logs --calls\` shows its service calls |
| \`reload\`, \`dev-mcp\` | After a change: build, have the running Fuyu load the plugin and wait until it runs or fails; \`dev-mcp\` serves this and the other debugging commands to AI agents as MCP tools |
| \`preview\` | Run the island page, collapsed item, alerts and settings sections in a browser with sample data (dark or light, Chinese or English, wide or narrow), and draw the market card |
| \`shots\` | Screenshot the island page and collapsed item, and make a cover; \`--matrix\` captures all of the preview in every theme, language and width |
| \`icon\` | Draw \`assets/icon.svg\` in the style of the official plugins |
| \`review\` | Compare two versions the way the market review does |
| \`keygen\`, \`sign\` | Create your signing key once; sign a commit or a package |
| \`publish\` | Check, sign and open the market pull request |
| \`upgrade\` | Bring a project up to this SDK: raise the \`fuyu-plugin\` dependency, refresh the \`AGENTS.md\` block and run the migrations (\`--dry-run\` lists them); run it as \`npx fuyu-plugin@latest upgrade\` |
| \`mcp\` | Serve Fuyu's Local API over stdio as an MCP server |

\`npx fuyu-plugin help\` lists every option; \`docs/cli.md\`, \`docs/debugging.md\` and \`docs/testing.md\` in this package explain them.

## Imports

- \`fuyu-plugin\`: \`Context\`, \`Service\`, \`defineService\`, \`isServiceDefinition\`, and programmatic CLI APIs (\`build\`, \`check\`, \`pack\`, \`dev\`, \`reviewSources\`, \`signCommitAt\`)
- \`fuyu-plugin/services\`: built-in service definitions and types (\`timersV1\`, \`todosV1\`, \`commandsV1\`, \`pluginConfigV1\`, \`marketV1\`, ...)
- \`fuyu-plugin/protocol\`: slot definitions, theme variables and protocol constants
- \`fuyu-plugin/view\`: unified declarative cross-surface UI protocol (\`fuyu-view/v1\`), renderer capability matrix, validation and legacy adapters
- \`fuyu-plugin/eslint\`: the lint rules for plugin code (\`fuyu.configs.recommended\`); eslint itself stays your project's devDependency
- \`fuyu-plugin/ui\`: Fuyu's buttons, list rows, switches, inputs, selects, segmented controls, empty states and spinners for plugin windows
- \`fuyu-plugin/host\`: \`startHost\`, the plugin host Fuyu runs, for tools that embed it
- \`fuyu-plugin/testing\`: \`createTestHost\` runs the plugin in a real host in memory with fake network, clock and app services, for \`fuyu-plugin test\`

Documentation: <https://github.com/TixXin/fuyu/tree/main/docs/plugins>, also in this package under \`docs/\` (in Chinese), matching this version.

The \`icon\` command draws with icon shapes from [Lucide](https://lucide.dev), which are included under the ISC license (see \`LICENSE-lucide\`).
`;

export const CREATE_FUYU_PLUGIN_README = `# create-fuyu-plugin

Scaffolds a TypeScript + React plugin project for [Fuyu](https://github.com/TixXin/fuyu).

\`\`\`sh
npm create fuyu-plugin@latest my-plugin -- --owner <github-user> --name my-plugin
cd my-plugin
npm install
npm run typecheck && npm run lint && npm run check
\`\`\`

Documentation: <https://github.com/TixXin/fuyu/tree/main/docs/plugins>
`;

export const COSMOKIT_TYPES = `export type Dict<T = any, K extends keyof any = string> = { [P in K]: T };
export type Awaitable<T> = T | PromiseLike<T>;
export type Promisify<T> = Promise<Awaited<T>>;
`;

export const STANDARD_SCHEMA_TYPES = `export declare namespace StandardSchemaV1 {
  interface Issue {
    readonly message: string;
    readonly path?: ReadonlyArray<PropertyKey | { readonly key: PropertyKey }> | undefined;
  }
}
export interface StandardSchemaV1<Input = unknown, Output = Input> {
  readonly "~standard": {
    readonly version: 1;
    readonly vendor: string;
    readonly validate: (value: unknown) => unknown;
    readonly types?: { readonly input: Input; readonly output: Output } | undefined;
  };
}
`;
