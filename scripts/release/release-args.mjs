const SWITCHES = ["--no-upload", "--no-issue-comments", "--no-smoke-test", "--no-mac", "--no-intel", "--mac-local", "--local", "--no-share-image", "--no-prebuild", "--no-site"];

export const RELEASE_USAGE = `Usage: pnpm release [--base-url <https url>] [${SWITCHES.join("] [")}]

Builds, signs and publishes the version already set by pnpm release:version.
  --base-url <url>       download base for latest.json (HTTPS)
  --no-upload            build only, publish nothing (also skips the Mac build, unless --mac-local)
  --local                build on our own machines instead of GitHub Actions: on Windows,
                         Windows here; on a Mac, Windows on the pnpm heavy Windows machine
                         and the Mac version here (same as --mac-local)
  --no-mac               release Windows only
  --no-intel             skip the experimental Intel Mac version. It is always built on
                         GitHub Actions, also with --local and --mac-local; when it is not
                         ready in time it is added right after publishing
  --mac-local            build the Mac version on this Mac instead of GitHub Actions
                         (on a Mac this also happens by itself once GitHub has no runner)
  --no-prebuild          build again instead of reusing the release PR's prebuild
  --no-smoke-test        skip the installer smoke test
  --no-issue-comments    do not comment on or close the shipped issues
  --no-share-image       do not render or push the share image
  --no-site              do not publish the notes to the website
  -h, --help             print this and exit`;

export function releaseArgsProblem(args) {
  if (args.includes("--help") || args.includes("-h")) return { help: true };
  const unknown = [];
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === "--base-url") i += 1;
    else if (!SWITCHES.includes(args[i])) unknown.push(args[i]);
  }
  return unknown.length ? { unknown } : null;
}
