# fuyu-libs-agents

The part the plugins for AI coding agents share: sessions, cards, banners and the page.

## Licence: not yet cleared for publishing

The code was written from the behaviour of the old Fuyu, first inside the AGPL plugin for Claude
Code, and moved here unchanged (5497c9adb). Everything under `sdk/` is MIT, so the move changed its
licence. `publish = false` stays in `Cargo.toml` until the user has agreed; ask before removing it.
`src/hookfile/`, the editing of hooks kept in a JSON file, moved here from the same plugin in the same
way; its history there has no commit by another author.

Checked on 2026-12-24 against the commits of other authors to the code it replaces
(`agent_status`, `features/agent-status`, `claude_usage` and `agent_approval` of the old
repository). There are four, all by feiyu-labs and none in the usage or approval code:

| Old commit | What it does | In the new code |
| --- | --- | --- |
| `9a5fea386` | OpenCode and ZCode tool call steps stay at work | not rewritten yet |
| `87aaa1942` | non-blocking Claude Code hooks run asynchronously | the behaviour only, set in `plugins/agent-claude/src/setup.rs` |
| `1e7b2812f` | cached OpenCode sessions, indexed Codex thread query | not rewritten yet |
| `bc74343c1` | caches for sub agents, compat listings and desktop folders | not rewritten |

No added line of theirs is in `src/fuyu` apart from common Rust such as `use` lists and loop heads,
and none of the functions, constants or types they named. Whoever rewrites one of the four later
writes it from the behaviour and checks it again.
