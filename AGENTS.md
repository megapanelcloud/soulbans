# Agent guide for this plugin

This repository is a plugin for [Soulshale](https://github.com/hthoene/soulshale), a Minecraft
Java server. Before you change anything, read the guide
[Building plugins with an AI agent](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md).
It explains owners and threads, where to look up events and functions, and the rules below
with examples.

## This plugin

- Kind: native (Rust)
- Oldest Soulshale release supported: `v0.1.0-beta.39+mc26.4.1` (the SDK is pinned to it in
  `Cargo.toml`)
- Build: `cargo build --release`; `scripts/package.sh` writes the `.soul` package
- Test: `cargo test` for the logic; on a local server with
  [soulshale-bots](https://github.com/hthoene/soulshale-bots), with players in two worlds,
  soulshale-placeholders and a permission for a moderator who is no operator; the web page also with
  [Soul2Web](https://github.com/megapanelcloud/soul2web) in a browser, and once without it; the functions for agents with
  [SoulMCP](https://github.com/hthoene/SoulMCP), also with a key that may only look, and its log
- Licences: after every change of `Cargo.lock` or `rust-toolchain.toml` run
  `scripts/third-party-licenses.py` (Python 3) and commit `THIRD_PARTY_LICENSES`;
  `scripts/package.sh` packs it.
- It is an own implementation. Do not take code, texts or configuration from other ban plugins.

## Layout

| Where | What |
|---|---|
| `src/lib.rs` | Start and registration, nothing else |
| `src/config.rs` | Typed settings with defaults and `config-version` |
| `src/logic/` | Rules without SDK calls, unit-tested; knows none of the other parts |
| `src/actions/` | What moderators do, the same for commands, menu, web page and warning steps; `view.rs` says who sees and may do what in menu and web page |
| `src/commands/`, `src/events/`, `src/menus/` | Commands, what the player does, screens |
| `src/storage/` | The only module that loads and saves |
| `src/vanilla.rs` | Keeps the server's ban list a copy of the bans in force |
| `src/placeholders.rs` | The placeholder API |
| `src/feedback.rs` | Sounds and titles |
| `src/web/` | The page in Soul2Web: routes and the settings form |
| `src/tools.rs`, `src/tools/` | The functions for AI agents (`soulbans:tools`): the calls; their table is in `src/logic/tools.rs` |
| `web/` | The files of that page |
| `lang/` | Texts per language; English is always there |
| `lang/earlier/` | Texts earlier releases shipped, so that unchanged files follow |

A new feature gets a file of its own.

## Code rules

- Everything in the repository is in English: code, names, comments, logs, docs, commit messages.
  Translations are the only exception.
- Rust edition 2024; `rust-toolchain.toml` and the SDK tag follow the supported Soulshale release.
- At most 400 lines per file and 80 per function, tests not counted.
- Before handing over: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.
- No `unwrap`, `expect` or `panic` outside tests. Return errors and log them so that they can be
  understood.
- Never block the server: files, databases and the internet belong in the background. Hold no lock
  of your own across a call into the server.
- No dupes: take items or money first, check that it worked, then give.
- Unit tests for all logic, and a run on a test server.
- Dependencies only when really needed, with a fitting licence, a fixed version and `Cargo.lock` in
  the repository.
- Never: credentials in the code, dead code, copied blocks.

## Rules of the platform

- **Look it up, don't guess.** Check every API in the SDK source or `cargo doc --open`; do not
  assume a Paper API exists.
- **No main thread.** Callbacks run on the owner of their subject with a context valid only
  during the call. Never block in a callback; files go to `scheduler::run_async`, and back to the
  game with `scheduler::run_on`.
- **No panics on input.** Check lengths and ranges of everything from players, commands, configs
  and files.
- **Web requests** check the right on every request, take no name or right from the browser and
  put player texts on the page with `textContent` only. Soul2Web gets nothing that is only for
  this plugin.
- **Unsafe code** is denied; the one exception is the call into the server's ban list in
  `src/vanilla.rs`.
- **Menus stay closed boxes.** Cancel every click and drag while a menu is open.
- **Bans fail closed.** Nothing may stop the plugin from loading over a wrong file, records that
  cannot be read never let a banned player back in unnoticed, and every ban in force stays on the
  server's list for the case that the plugin is not loaded.
- **Privacy.** No IP addresses are stored; placeholders carry no reasons or moderator names.
- **Texts.** Every text comes from `lang/`; what players and moderators write never becomes a tag.
- **Least rights.** Permission nodes with safe defaults; register only `soulbans.*` nodes.
- **Compatibility.** SemVer for the plugin, a changelog entry per release; keep the SDK pinned to
  the oldest supported Soulshale release. Keep the format of the journal, the commands,
  permissions, config keys and message keys.
- **Changing a shipped text:** add the text of the last release to `lang/earlier/<language>.json`,
  otherwise servers that already have the file keep the old one.
- **Menu layout:** back slot 45, pages 48 and 50, close 53, cancel 38 and confirm 42. No button
  that leads to a question may sit on 38 or 42.
- **Keep the docs true.** README: commands, permissions, placeholders, supported Soulshale
  versions. `docs/CONFIGURATION.md`: every config key. `docs/DATA.md`: what is stored and how.

## Before a release

Run the checklist in
[Before publishing](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md#10-before-publishing).
To list the plugin on [soulshale.org/plugins](https://soulshale.org/plugins): public GitHub
repository, topic `soulshale-plugin`, a short description.
