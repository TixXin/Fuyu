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

SDK, CLI (\`build\`, \`check\`, \`pack\`, \`dev\`, \`review\`, \`keygen\`, \`sign\`) and test host for [Fuyu](https://github.com/TixXin/fuyu) plugins.

## Quick start

\`\`\`sh
npm create fuyu-plugin@latest my-plugin -- --owner <github-user> --name my-plugin
cd my-plugin
npm install
npx fuyu-plugin check
npx fuyu-plugin pack
\`\`\`

## Imports

- \`fuyu-plugin\`: \`Context\`, \`Service\`, \`defineService\`, \`isServiceDefinition\`, and programmatic CLI APIs (\`build\`, \`check\`, \`pack\`, \`dev\`, \`reviewSources\`, \`signCommitAt\`)
- \`fuyu-plugin/services\`: built-in service definitions and types (\`timersV1\`, \`todosV1\`, \`commandsV1\`, \`pluginConfigV1\`, \`marketV1\`, ...)
- \`fuyu-plugin/protocol\`: slot definitions, theme variables and protocol constants
- \`fuyu-plugin/ui\`: Fuyu's buttons, list rows, switches, inputs, selects, segmented controls, empty states and spinners for plugin windows (experimental \`ui/v1\`)
- \`fuyu-plugin/host\`: \`startHost\` for integration testing plugins in Node.js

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
