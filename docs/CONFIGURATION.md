# Configuration

Both `config.toml` and `lang/` are in `plugins/soulbans/` and are written on the first start.
Apply changes with `/soulbans reload`.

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
| `muted-commands` | `msg`, `tell`, `w`, `me`, `teammsg`, `tm`, `say`, `r`, `reply` | Commands a silenced player cannot use, in any namespace |
| `muted-signs`, `muted-books` | `true` | Keep silenced players from writing signs and books |
| `muted-anvils` | `true` | Give silenced players no anvil result under a new name |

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

## Texts

`lang/<locale>.json` holds every text in
[MiniMessage](https://docs.advntr.dev/minimessage/format.html), one key per line. `en_us` and
`de_de` come with the plugin; add a file for another language. A player reads the file of their
client's language, then one of the same language family, then `language` from `config.toml`, then
English.

`{player}`, `{reason}` and the other slots are filled in as written: a reason never becomes a tag.
`screen.ban` and `screen.ban.permanent` are the ban screen. Placeholders of other plugins
(`%...%`) in these texts are resolved for the player who reads them.

Files are only written when they are missing. After an update that adds texts, the built-in
English or German text is used for a key your file does not have.
