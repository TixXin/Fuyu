# create-fuyu-plugin

Creates a TypeScript plugin for [Fuyu](https://github.com/TixXin/fuyu):

```sh
npm create fuyu-plugin@latest [folder] -- --owner <github-user> --name <name>
```

It asks which template to start from; `--template <name>` picks one without asking:

| Template | What you get |
|---|---|
| `island` (default) | A host part that uses the timer service `timers/v1`, an island page (`island.page/v1`) and a settings section (`settings.section/v1`) |
| `command` | A unified search command with `mode: "view"`: a list view with an action panel, a detail view and a form (`ctx.commands.view`, `onAction`, `update`) |
| `search-source` | Rows of your own in unified search (`search.sources`); Enter copies one |
| `clipboard-action` | An action in the clipboard panel and the selection bar (`clipboard.actions`) |
| `desktop-widget` | A widget on the desktop (`desktop.widget/v1`) that shows the weather when a weather plugin is there |

Every project has `tsconfig.json` and the ESLint rules from `fuyu-plugin/eslint` that stop raw `setTimeout` /
`setInterval`, `addEventListener` and injected styles, and the templates with a host part come with a test that
`npm test` runs. Created from npm, it also gets `.github/workflows/ci.yml`: type check, lint, test and check on every
push, and a packed `.fuyu` plus a `publish --dry-run` on `v*` tags. All interfaces it uses are stable and ready
for market submission.

## Names

| | In this repository | On npm |
|---|---|---|
| This package | `@fuyu/create-plugin` (private, `packages/create-plugin`) | `create-fuyu-plugin` 2.0 and later |
| The command line it sets up | `@fuyu/plugin-cli` | `fuyu-plugin` 2.0 and later |
| The old plugin system (before 2026-11) | removed in E36.6.6 | `create-fuyu-plugin` and `fuyu-plugin` 0.x, stopped at 0.7.0 |

From npm the project depends on `fuyu-plugin`. To try changes that are not published yet, run it from a
checkout of this repository: the project's `devDependencies` then link `@fuyu/plugin-base`,
`@fuyu/plugin-services` and `@fuyu/plugin-cli` from that checkout (`file:`):

```sh
node packages/create-plugin/bin/create-fuyu-plugin.mjs ~/my-plugin --owner you --name my-plugin
```

`--fuyu <folder>` links from another checkout. `--help` lists the other options.

Guide for plugin authors: [docs/plugins](https://github.com/TixXin/fuyu/tree/main/docs/plugins). CLI reference:
[docs/plugins/cli.md](https://github.com/TixXin/fuyu/blob/main/docs/plugins/cli.md).
