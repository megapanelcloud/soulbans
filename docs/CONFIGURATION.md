# Configuration

Both `config.toml` and `lang/` are in `plugins/soulbans/` and are written on the first start.
Apply changes with `/soulbans reload`.

With [Soul2Web](https://github.com/megapanelcloud/soul2web) 0.2.0 or newer the settings can also
be changed in the browser, by the console and by players with `soulbans.admin` who are in the game,
see [Saving from the browser](#saving-from-the-browser). Without Soul2Web, SoulBans runs normally.

A wrong value never stops the plugin, since bans have to hold: it is named in the log and the
default is used. A `config.toml` that cannot be read at all keeps the settings in force on reload,
and the defaults (without warning steps) on start.

## Durations

`30s`, `10m`, `2h`, `7d`, `2w` or combined (`1d12h`). The units can be written out: `sec`, `min`,
`hr` or `hour`, `day`, `week`, also in the plural. Permanent is `perm`, `permanent` or `forever`.
A first word of a command that starts with a number and is no duration, such as `7dd`, `7,` or
`1month`, is refused instead of being read as the reason.

## `config.toml`

| Key | Default | Meaning |
|---|---|---|
| `config-version` | `1` | Format of the file |
| `language` | `"en_us"` | Console, unknown client languages and languages without a file |
| `moderator-max-duration` | `"7d"` | Longest punishment given or lifted without `soulbans.unlimited` |
| `timeout-max` | `"7d"` | Longest timeout for anyone |
| `warning-expiry` | `"30d"` | When warnings stop counting; `"never"` keeps them |
| `warning-interval` | `"1m"` | Shortest time between two warnings of the same player, all moderators together; `"off"` for none. The console does not wait |
| `muted-commands` | `msg`, `tell`, `w`, `me`, `teammsg`, `tm`, `say`, `r`, `reply`, `lockblock`, `lb` | Commands a silenced player cannot use, in any namespace |
| `muted-signs`, `muted-books` | `true` | Keep silenced players from writing signs and books |
| `muted-anvils` | `true` | Give silenced players no anvil result under a new name |
| `sounds` | `true` | Short sounds for menu clicks, carried out and refused actions, and punished players |
| `titles` | `true` | A title on the screen of somebody who is warned or silenced |

An existing `config.toml` keeps its list of `muted-commands`: if it is older than 0.2.0, add
`"lockblock", "lb"` by hand.

### Warning steps

```toml
[[escalation]]
warnings = 3
action = "timeout"   # kick, timeout, mute or ban
duration = "1h"      # not for kick; "perm" for mute and ban
```

Steps punish on their own authority: whoever may warn (`soulbans.warn`) can bring a player to
any step, a ban included, without holding the right for that punishment.

A step applies when a player reaches exactly that number of warnings in force. If a shorter
punishment of the same kind is running, the step's replaces it. Remove all blocks
to switch steps off.

### Menu

```toml
[menu]
timeouts = ["5m", "30m", "1h", "1d"]
mutes = ["1h", "1d", "7d", "30d", "perm"]
bans = ["1d", "7d", "30d", "perm"]
reasons = ["Spam", "Insults", "Harassment", "Cheating", "Griefing", "Advertising"]
```

Each list shows at most 21 entries. A moderator only sees the durations their rights allow.

## Saving from the browser

A save puts the changed values into `config.toml` and reads it in at once. `config-version` and
the texts are not in the form.

What you did not change stays: comments, other keys and tables, the line ends (also Windows) and
the rights of the file. A list entry that stays keeps the comments above it and at the end of its
line, a warning step that stays keeps its whole `[[escalation]]` block, keys of your own and
`[escalation.…]` tables below it included.

What goes when you remove something:

- Of a removed warning step, everything inside its block: keys of your own and the comments
  between or behind its lines. Changing a step to `kick` removes its `duration` line.
- Of a removed list entry, the comment at the end of its line.
- Comments on their own lines above a removed step or entry stay, above what follows.

A save also changes a few things about how the file is written:

- Warning steps written as one list, `escalation = [{ … }]`, are rewritten as `[[escalation]]`
  blocks. Keys of your own inside that list and comments in and behind it are lost.
- A file that mixes Windows and Unix line ends gets Windows line ends throughout.
- A byte order mark (BOM) at the start of the file is dropped.

A step counts as the same one if it has the same number of warnings, otherwise the same
punishment, otherwise the same place in the list. An edited list entry keeps the comments of its
place.

## Functions for AI agents

SoulBans offers functions as `soulbans:tools` (version 1.2 of
[SoulKit's agreement](https://github.com/hthoene/SoulKit/blob/main/docs/tools.md)).
[SoulMCP](https://github.com/hthoene/SoulMCP) passes them to AI agents under names such as
`soulbans_ban`. SoulBans does not need it: without a reader nothing happens.

| Function | Takes | Answers |
|---|---|---|
| `bans`, `silenced` | `from`, `limit` | `entries`, `total`, `next` |
| `history` | `player`, `from`, `limit` | `entries`, `total`, `next`, `warnings` (those that count) |
| `ban`, `mute` | `player`, `duration`, `reason` | `player`, `uuid`, `id`, `kind`, `until` |
| `timeout` | `player`, `duration` (required), `reason` | as `ban` |
| `kick`, `warn` | `player`, `reason` | as `ban` |
| `unban`, `untimeout`, `unmute` | `player` | `player`, `uuid`, `lifted` (the numbers) |
| `unwarn` | `player`, `id` (else the latest) | as `unban` |

An entry holds `id`, `kind`, `player`, `uuid`, `reason`, `by`, `at`, `until`, `state` (`active`,
`ended`, `lifted`, `done`) and `lifted_by`. Times are in UTC.

- **Rights.** Give a SoulMCP key the functions it may use, for example
  `/soulmcp key allow helper soulbans.history`; a `full` key has all of them. `bans`, `silenced`
  and `history` are private: SoulMCP also asks for its right `soulmcp.see.private`, which shows
  more than these (addresses and private messages of players).
- **Restricted.** No function is open: a WebAssembly plugin needs the server owner's approval to
  call one.
- **Later answers.** `ban`, `kick`, `timeout`, `mute` and `warn` answer later: another plugin
  calls them with `call_later`. SoulMCP does that by itself.
- **As a moderator.** The records name the calling plugin, for example `soulmcp`; so does a ban
  screen. Any length can be given, as from the console, and timeouts keep their longest length.
  Unlike the console, a call cannot punish a player with `soulbans.exempt`, and it waits
  `warning-interval` between two warnings of one player. Warning steps apply.
- `player` is a name in full or a UUID. A name the server never saw is asked of the account
  service for `ban`, `mute`, `timeout` and `warn`: one at a time, three seconds apart and at most
  eight a minute. `duration` is written
  as in the commands; `reason` is one line of at most 200 characters.
- A list holds at most 100 entries and fewer when reasons are long, as SoulMCP passes on at most
  20 kB. Go on with `from` set to `next`.
- A call that asks for a preview, or with `_by.player`, `_by.area` or `_by.blocks`, is refused.
- **Log.** A change gets a line in the server log with the calling plugin, the agent's name, the
  function and the player, but no reason: keys with few rights may read that log. The staff in
  the game are told as for any punishment, the console only through that line. A warning step a
  call sets off is SoulBans' own punishment and is logged as always. SoulMCP writes its own lines about what it
  asked a person, inputs included, and the server may log what it says to a kicked player.
  Punishments given by moderators in the game, the console or the web page are logged with their
  reason, as before.

## Texts

`lang/<locale>.json` holds every text in
[MiniMessage](https://docs.advntr.dev/minimessage/format.html), one key per line. `en_us` and
`de_de` come with the plugin; add a file for another language. A player reads the file of their
client's language, then one of the same language family, then `language` from `config.toml`, then
English.

`{player}`, `{reason}` and the other slots are filled in as written: a reason never becomes a tag.
`screen.ban` and `screen.ban.permanent` are the ban screen. Placeholders of other plugins
(`%...%`) in these texts are resolved for the player who reads them.

A missing file is written on start. An update never takes your own texts away:

- A file you never changed is written anew with the texts of the new release.
- In a file you changed, a text that is still what an earlier release shipped counts as not
  changed, and the current one is shown. Your file is not rewritten.
- A key your file does not have uses the built-in English or German text.

Times come from `time.*` (`{n}` is the number), dates from `format.date` (`{day}`, `{month}`,
`{month_number}`, `{year}`, `{time}`) and `format.months`. An empty `title.*` shows no title.
