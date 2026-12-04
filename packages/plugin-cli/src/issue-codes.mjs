export const DOCS_SITE = "https://tixxin.github.io/Fuyu/";
export const ERRORS_PAGE = "errors";

export const ISSUE_CODES = Object.freeze({
  required: "Add the field the message names; package.md lists every field with an example.",
  type: "Give the field the kind of value the message names (text, a list, an object, true or false).",
  unknown: "Fix the spelling or remove the field: Fuyu ignores it as it is.",
  localized: 'Write the text in both languages: { "zh-CN": "…", "en": "…" }.',
  empty: "Add at least one condition to fuyu.activation, or remove the field so the plugin starts with Fuyu.",
  duplicate: "Remove the repeated entry, or give it a name of its own.",
  "too-many": "Keep at most 6 screenshots in fuyu.screenshots.",
  path: 'Use a path relative to the plugin folder, with "/" and no "..", ending in an extension the message allows.',
  semver: "Write the version as major.minor.patch, such as 1.2.0, without a leading v.",
  range: 'Write a semver range, such as ">=0.3.11".',
  engine: "Update Fuyu, or install a version of the plugin whose engines.fuyu includes this Fuyu.",
  name: "Name the package @<scope>/<name> in lowercase letters, digits, '-', '.' and '_'.",
  "name-unscoped": "Name the package @<repository owner>/<name>.",
  "name-reserved": "The @fuyu scope is for official plugins: use your own scope, the repository owner.",
  "name-owner": "Make the package scope the owner of the repository in package.json's repository, or fix the repository.",
  repository: 'Write the repository as "github:<owner>/<name>".',
  license: "Plugins are open source: set license to an SPDX id such as MIT.",
  module: 'Set "type": "module" in package.json.',
  manifest: "Set fuyu.manifest to 1.",
  experimental: "To try an experimental interface in development, list it in fuyu.experimental; the market takes no plugin that uses one, so switch to a stable interface before publishing.",
  "service-scope": "Name a service the plugin provides <scope>.<name>/v1 after its package scope, or list the built-in service it replaces in fuyu.replaces.",
  activation: 'Write each condition as "startup", "service:<name>/v<n>", "command:<id>", "window:<window>" or "schedule:<n>m|h".',
  "activation-service": "Add the service to fuyu.provides (or fuyu.replaces), or remove the condition.",
  "activation-command": "Add the command to fuyu.commands, or remove the condition.",
  "activation-window": "Add a client part for that window in fuyu.client, or remove the condition.",
  "activation-startup": 'Keep either "startup" or the other conditions: "startup" already starts the plugin with Fuyu.',
  "node-modules": "Leave node_modules out of the package: the build bundles dependencies into dist/.",
  native: "Native Node addons (.node) cannot be packed: use a pure JavaScript package or a Fuyu service.",
  executable: "Remove the program or compiled file (.exe, .dll, .so, .wasm, …) from the package's files: packages hold no executables.",
  missing: "Create the file, or fix the path that names it.",
  json: "Fix the JSON syntax of package.json (a missing comma, quote or brace near the place named).",
  build: "Fix the problems listed with it; the build stopped there.",
  esbuild: "Fix the code at the file and line shown: the bundler (esbuild) could not handle it.",
  output: 'Point the field into dist/, such as "dist/host.js"; the build makes that file from src/.',
  source: "Write src/<name>.ts or .tsx for dist/<name>.js, keep only one source file per output, and check that the config file exists.",
  symlink: "Replace the symbolic link with the file itself: packages hold regular files only.",
  special: "List only regular files and folders in files.",
  skipped: "Nothing to do: .git and node_modules are never packed. Move what the plugin needs out of them.",
  pattern: "List files and folders by name: files takes no wildcards.",
  "node-apis": "Remove fuyu.nodeApis from package.json: the build writes it.",
  "undeclared-domain": "Add the host to fuyu.network, or remove the request.",
  "undeclared-slot": "Add the slot to fuyu.slots.",
  "undeclared-window": "Add the window to fuyu.client.",
  engines: "Lower engines.fuyu so the newest Fuyu fits: write what create-fuyu-plugin writes, or the oldest Fuyu with every interface you use. If a newer Fuyu is out, update fuyu-plugin first.",
  "unknown-slot": "Pick a slot from services-and-slots.md: check the spelling and the /v1.",
  "service-name": 'Write services as <name>/v<version>, such as "timers/v1", or use one of the names the message lists.',
  "not-experimental": "Remove the name from fuyu.experimental: it is stable now.",
  "accounts-network": "List the provider's sign-in, token and API hosts in fuyu.network.",
  "listing:screenshots": "Take screenshots with fuyu-plugin shots and list them in fuyu.screenshots with a caption in both languages.",
  "listing:description-length": "Shorten fuyu.description to the two lines of the market card: about 58 Chinese characters wide, a Latin letter counting about half.",
  "listing:description-how": "Say what the plugin does for the user; move how it is built or set up to the README.",
  "listing:description-mismatch": "Make the top-level description the same as fuyu.description.en.",
  "listing:readme": "Add a README.md whose first heading is the plugin's name.",
  "listing:name-readme": "Put the plugin's name (fuyu.displayName) in the README's first heading.",
  "listing:name-page": "Title the island page with fuyu.displayName.",
  "review:manifest": "Remove experimental interfaces and fix package.json; the market refuses the version as it is.",
  "review:network": "Declare every host the code contacts in fuyu.network, and build URLs from whole host names.",
  "review:dependencies": "Lock dependencies with package-lock.json or pnpm-lock.yaml from the npm registry; a maintainer reviews the rest.",
  "review:sensitive": "Make sure the code only does what the plugin needs (programs, files outside its data folder, the system); a maintainer reviews it.",
  "review:obfuscation": "Commit readable source: no minified, packed or encoded code in the repository.",
  "review:files": "Remove native addons, executables and compiled code from the repository; new scripts, binaries and symbolic links get a maintainer's look.",
  "icon:grey": "Pick a colour that stands out from grey.",
  "icon:dark": "Pick a lighter colour: this one is hard to see on the dark island.",
  "icon:light": "Pick a darker colour: this one is hard to see on the light island.",
  "icon:same-colour": "Pick another colour: an official plugin uses this one.",
  "icon:close-colour": "Pick a colour further from the official plugin named.",
  "shots:unanswered": "Answer the method in host.calls (or the service in services) of shots/sample.ts.",
  "shots:unsettled": "Stop the page from changing on its own in the sample (animations, clocks), or accept the shot.",
  "shots:cover-colour": 'Pass --color "#rrggbb", or draw the icon with fuyu-plugin icon so the cover can take its colour.',
  "preview:icon": "Create the icon file named in fuyu.icon (fuyu-plugin icon draws one).",
  "preview:screenshot": "Create the screenshot named in fuyu.screenshots (fuyu-plugin shots takes them).",
  "preview:sample": "Write shots/sample.ts so the preview has data; screenshots.md shows how.",
  "preview:island": "Fix the error in the island page's code; the preview could not run it.",
  "publish:check-folder": "Commit your changes first, so check runs on what the market builds.",
  "publish:gh": "Install the GitHub command line (gh) and run gh auth login, or open the pull request yourself.",
  "publish:new-key": "Sign with the key earlier versions used; a new key makes every user confirm the update.",
});

export function issueAnchor(code) {
  return code.toLowerCase().replace(/[^a-z0-9-]/g, "");
}

export function issueDocsUrl(code) {
  return `${DOCS_SITE}${ERRORS_PAGE}#${issueAnchor(code)}`;
}

export function explainIssue(issue) {
  if (typeof issue?.code !== "string" || !Object.hasOwn(ISSUE_CODES, issue.code)) return issue;
  return { ...issue, fix: issue.fix ?? ISSUE_CODES[issue.code], docs: issue.docs ?? issueDocsUrl(issue.code) };
}
