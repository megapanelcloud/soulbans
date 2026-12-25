# SoulBans

<img src="docs/images/icon.png" alt="MegaPanel" width="96" align="right">

Moderation for [Soulshale](https://github.com/hthoene/soulshale) servers: bans, kicks, timeouts,
chat bans and warnings with reasons and durations, a history per player and a menu for
moderators. A native plugin, written from scratch for Soulshale.

![License](https://img.shields.io/badge/license-Apache--2.0-blue)
![Soulshale](https://img.shields.io/badge/Soulshale-0.1.0--beta.39%2B-6a5acd)

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

![The history of a player in chat](docs/images/history.png)

## Features

- **Ban, kick, timeout, chat ban, warning**, each with a reason and, where it makes sense, a
  duration such as `10m`, `2h`, `7d` or `1d12h`. Bans and chat bans can be permanent.
- **Works on players who are offline**, including names the server has never seen.
- **Early lifting**, and a history per player that keeps everything: who, when, why, how long,
  lifted by whom. It can be deleted on request.
- **Moderator menu** (`/punish`): pick a player, an action, a duration and a reason from the
  config, read the history, lift what is in force (after a question). Every button says what it
  does, and what cannot be used says why.
- **Clear feedback**: written out times and dates, clickable help and pages, a title for warned
  and silenced players and short sounds, both of which can be switched off.
- **Warning steps**: an automatic timeout or ban at a number of warnings.
- **In the browser too**, with [Soul2Web](#in-the-browser): punish, look things up, lift and change
  the settings from a computer or a phone.
- **Rights per action**, a longest duration for moderators, and a right that protects staff.
- **Ban screen and messages** are yours to edit, in colour, in English and German, and every
  player reads them in the language of their client.
- **Bans that hold without the plugin**: every ban in force is also on the server's own ban list.
- **Records that survive** restarts and crashes. If they are ever damaged, the server does not
  silently let banned players back in.
- **Placeholders** for other plugins.
- **Functions for AI agents** with [SoulMCP](#ai-agents).

No IP bans and no stored IP addresses.

| The menu | The ban screen |
|---|---|
| ![The player list and the actions for one player](docs/images/menu.png) | ![The screen a banned player sees](docs/images/ban-screen.png) |

## In the browser

With [Soul2Web](https://github.com/megapanelcloud/soul2web) 0.2.0 or newer on the server,
moderators can also work in a web browser, on a computer or a phone, light or dark, in English or
German. Without it, SoulBans runs normally: only the web interface is missing, the log says once
that Soul2Web has to be installed, and `/soulbans editor` tells the player.

- The players who are online, banned or silenced, and a search by name, also for players who are
  away or were never on the server.
- Per player what is in force and the whole history.
- Punishing with the durations and reasons of the menu, lifting after a question.
- A form for the settings of `config.toml`. It changes what you change and keeps your comments,
  see [docs/CONFIGURATION.md](docs/CONFIGURATION.md#saving-from-the-browser). Whoever may change
  them finds **Settings** at the top of the page.

| Players | One player |
|---|---|
| ![The list of players on the web page](docs/images/web-players.png) | ![What is in force for a player and their history](docs/images/web-player.png) |

| A ban | The settings |
|---|---|
| ![Choosing duration and reason of a ban](docs/images/web-ban.png) | ![The settings of config.toml as a form](docs/images/web-settings.png) |

<img src="docs/images/web-phone.png" alt="A player on a phone, dark and in German" width="260">

**Set up:** put [Soul2Web](https://github.com/megapanelcloud/soul2web) 0.2.0 or newer into
`plugins/` next to SoulBans and restart. Give your moderators `soul2web.use` and `soulbans.menu`,
plus the rights of what they may do (operators have all of them).

**Open it:** `/soulbans editor`, in the game or the console, sends a link that works once and
opens SoulBans and nothing else, with the rights of who asked; a new one ends the old one, and the
game says when it was opened. `/web` opens all of Soul2Web instead. Soul2Web's documentation says
how to make the page reachable from other computers.

**The rules are those of the game.** The server checks every request for the same rights and
limits as the commands and the menu: `moderator-max-duration`, `soulbans.unlimited`,
`soulbans.exempt`, own punishments and the warning interval. The moderator is named in the history,
and others are told as usual.

- **Moderators have to be in the game while they use the page.** The server does not know the
  rights of a player who is away, so the page refuses them, even while Soul2Web still has them
  logged in. A link from the console (`soulbans editor` or `web`) has every right and counts as
  the console.
- **Settings** can be changed by the console and by players with `soulbans.admin`.
- Players hidden by a vanish plugin are not shown as online to those who cannot see them.
- A search for a name the server never saw asks the account service. So that nobody can use up
  what the server may ask there, one user can do that once at a time, every three seconds and
  eight times a minute; all users together two at once and twenty a minute.
- Reasons are chosen from `menu.reasons`; a text of your own needs the commands.
- Deleting a history stays in the game and the console (`/soulbans deletehistory`).

## Install

1. Download `soulbans-<version>.soul` from the releases and put it into the server's `plugins/`
   folder.
2. Restart the server.
3. Give your moderators their rights (operators have all of them).

**Updating:** update Soulshale to beta.39 first, then replace the old `.soul` file and restart.
Bans given with 0.1.0 are copied to the server's ban list after that start, 200 every five seconds.
Your `config.toml` stays as it is: if it is older than 0.2.0, add `"lockblock", "lb"` to
`muted-commands` by hand. Texts you changed in `lang/` stay, the rest follows the new release, see
[docs/CONFIGURATION.md](docs/CONFIGURATION.md#texts).
After an update from 0.1.3 or older, staff with `soulbans.exempt` are protected while away once each has
joined.

The server needs Linux on x86-64 and Soulshale `v0.1.0-beta.39+mc26.4.1` or newer.

## Commands

`[duration]` is left out for a permanent ban or chat ban. It is written `30s`, `10m` or `30min`,
`2h`, `7d`, `1week` or combined (`1d12h`). A first word that starts with a number and is no
duration is refused; write `perm` before a reason that starts with a number. The reason is always
optional.

| Command | What it does | Right |
|---|---|---|
| `/ban <player> [duration] [reason]` | Ban | `soulbans.ban` |
| `/unban <player>`, `/pardon <player>` | Lift a ban | `soulbans.unban` |
| `/kick <player> [reason]` | Kick an online player | `soulbans.kick` |
| `/timeout <player> <duration> [reason]` | No chat for a while (at most `timeout-max`) | `soulbans.timeout` |
| `/untimeout <player>` | Lift a timeout | `soulbans.untimeout` |
| `/mute <player> [duration] [reason]`, `/chatban` | Chat ban | `soulbans.mute` |
| `/unmute <player>`, `/unchatban` | Lift a chat ban | `soulbans.unmute` |
| `/warn <player> [reason]` | Warn, also in absence; can end in a ban, see [Rights](#rights) | `soulbans.warn` |
| `/unwarn <player> [number]` | Take back the latest or the numbered warning | `soulbans.unwarn` |
| `/history <player> [page]` | Everything recorded about a player | `soulbans.history` |
| `/banlist [page]` | Bans in force | `soulbans.banlist` |
| `/punish [player]` | The menu | `soulbans.menu` |
| `/soulbans`, `/soulbans help` | The commands you may use | any of these rights |
| `/soulbans editor` | A one-time link to [SoulBans in the browser](#in-the-browser) | `soulbans.menu` and `soul2web.use` |
| `/soulbans reload` | Read `config.toml` and `lang/` anew | `soulbans.admin` |
| `/soulbans recover` | Continue with damaged records, see [docs/DATA.md](docs/DATA.md) | `soulbans.admin` |
| `/soulbans deletehistory <player> [confirm]` | Delete a player's history for good. Without `confirm` it only says what would go. Punishments in force stay, see [docs/DATA.md](docs/DATA.md#deleting-a-players-history) | `soulbans.admin` |

### `/ban`, `/kick`, `/pardon` and `/banlist`

These four also exist in Minecraft. SoulBans takes their place, so that there is one set of
records and one set of rules. The server's own commands stay as `/minecraft:ban`,
`/minecraft:kick`, `/minecraft:pardon` and `/minecraft:banlist`.

- A player who types one of these `minecraft:` names gets SoulBans' command. This applies to every
  player who has the SoulBans right, the `minecraft.command.<name>` permission or operator status.
  So the server's permission alone does not get past a protected player or the longest duration.
- The console keeps `/minecraft:ban`, `/minecraft:kick`, `/minecraft:pardon` and selectors such
  as `/kick @a`. Players cannot use selectors with these four commands.
- A ban that gets into the server's list another way, by `/minecraft:ban` on the console or by
  another plugin, is taken into SoulBans' records within five seconds. **Lift bans with
  `/unban` or `/pardon`**: a ban removed from the server's list alone is put back.
- `/ban-ip`, `/pardon-ip` and `/banlist ips` stay Minecraft's. `/ban-ip` with a player's name
  also kicks a protected player; grant `minecraft.command.ban-ip` with that in mind.
- Command blocks cannot ban or kick: on Soulshale beta.39 with its default settings, `ban`,
  `kick`, `minecraft:ban` and `minecraft:kick` in a command block have no effect.
- Commands run through `/execute` or functions are not handed over. `/execute run ban` still
  reaches SoulBans, `/execute run minecraft:ban` and `minecraft:kick` do not. A moderator with
  `minecraft.command.execute` and `minecraft.command.kick` or `.ban` can therefore get past
  protected players: **do not give moderators these rights together**.

## The server's ban list

Every ban in force has an entry in `banned-players.json`, its reason marked like
`Spam (SoulBans #12, ends 2026-12-30 14:05 UTC)`. SoulBans still shows its own ban screen. If the
plugin is removed or cannot be loaded, the server keeps these players out on its own, **timed
bans too, until `/pardon`**. See [docs/DATA.md](docs/DATA.md).

## Rights

All rights are for operators unless a permission plugin such as soulshale-perms says otherwise.
Besides the rights of the commands:

| Right | What it allows |
|---|---|
| `soulbans.notify` | Read what other moderators do |
| `soulbans.unlimited` | Punish permanently or longer than `moderator-max-duration`, and lift such punishments |
| `soulbans.exempt` | Cannot be punished by players (the console still can) |
| `soulbans.admin` | Reload and recover, delete a history, lift an own punishment |

**`soulbans.warn` can ban.** The warning steps are the server owner's setting and apply whatever
other rights the moderator has: with the shipped `config.toml` the third warning in force is a
timeout of one hour and the fifth a ban of one day. Between two warnings of the same player,
whoever gives them, lies at least `warning-interval` (one minute; the console does not wait).
Change or remove the steps if warnings must never punish.

**Protected players who are away.** Permission plugins such as soulshale-perms only answer for
players who are online. SoulBans therefore remembers for each player whether they had
`soulbans.exempt` when it last saw them (on joining and leaving) and goes by that while they are
away:

- A right given or taken while a player is away counts from their next join. Operators are
  protected at once; somebody who lost operator status stays protected until the next join.
- A player SoulBans has not seen since 0.1.4 can be punished; the moderator is told that
  protection could not be checked. After an update, staff are covered once each has joined.
- The console can always punish.

**Damaged records.** While they are damaged only operators can join. With soulshale-perms the
right `soulbans.admin` alone is not enough: rights are only loaded after the login check.

Without `soulbans.unlimited` nobody lifts a ban, chat ban or timeout that was given for longer
than `moderator-max-duration`. Warnings can be taken back with `soulbans.unwarn` however long they
count. Nobody lifts their own punishment without `soulbans.admin`.

In the menu and on the web page, the list of banned players needs `soulbans.banlist`, the list of
silenced players and the records of a player need `soulbans.history`.

## Placeholders

With [soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders), or any
plugin that resolves through the server, these work in other plugins' texts. They never carry
reasons or moderator names. SoulBans runs without it.

| Placeholder | Example | Meaning |
|---|---|---|
| `%soulbans_muted%` | `yes` | A chat ban is in force |
| `%soulbans_timeout%` | `no` | A timeout is in force |
| `%soulbans_silenced%` | `yes` | Either of the two |
| `%soulbans_silence_left%` | `59m 56s` | Time left, `permanent`, or `-` |
| `%soulbans_warnings%` | `2` | Warnings in force |
| `%soulbans_punishments%` | `9` | Entries in the history |
| `%soulbans_active_bans%` | `2` | Bans in force on the server |

## AI agents

With [SoulMCP](https://github.com/hthoene/SoulMCP) installed, an AI agent can use these
functions of SoulBans, within the rights its key has. Without it nothing changes.

| Function | Does | Class |
|---|---|---|
| `bans` | The bans in force, as `/banlist` | read, private |
| `silenced` | Who is under a chat ban or timeout | read, private |
| `history` | Everything recorded about one player, as `/history` | read, private |
| `ban`, `kick`, `timeout`, `mute`, `warn` | Punishes, as the command of that name | danger |
| `unban`, `untimeout`, `unmute`, `unwarn` | Lifts, as the command of that name | danger |

By default SoulMCP asks a person before a `danger` function runs. Players with `soulbans.exempt`
cannot be punished this way, and a history cannot be deleted.
[Rights, answers and the log](docs/CONFIGURATION.md#functions-for-ai-agents).

## Configuration

`plugins/soulbans/config.toml` sets durations, the muted commands, the warning steps and the
choices of the menu; the files in `plugins/soulbans/lang/` hold every text, the ban screen among
them. See [docs/CONFIGURATION.md](docs/CONFIGURATION.md).

## Limits

- A silenced player cannot chat, use the commands listed in `muted-commands`, write signs, edit
  books or name items on an anvil. Other ways to write text are not covered. Add the message
  commands of your other plugins to `muted-commands`.
- A chat ban or timeout does **not** apply to voice chat: a silenced player can still talk
  through a voice chat plugin or mod.
- Replies to commands run through RCON or the control socket appear in the server log, not in
  the command's answer.
- Punishments are kept by account ID. On a server in offline mode a new name is a new account.

## Build

```bash
cargo test
scripts/package.sh   # dist/soulbans-<version>.soul and dist/SHA256SUMS
```

Rust is picked up from `rust-toolchain.toml`. With `cargo-zigbuild` and zig installed the library
is built for glibc 2.28.

## License

Apache-2.0, see [LICENSE](LICENSE). The licences of the libraries in the package are in
[THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES). The MegaPanel name and logo are not covered by the
Apache-2.0 license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
