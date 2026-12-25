# Changelog

This project follows [Semantic Versioning](https://semver.org/).

## 0.4.0

- **Functions for AI agents** with [SoulMCP](https://github.com/hthoene/SoulMCP), which is
  optional: read the bans, who is silenced and a player's history; ban, kick, timeout, chat ban,
  warn and lift. Every change is `danger`, so SoulMCP asks a person by default; protected players
  stay protected, and reasons of these changes stay out of the server log.
- Changes of the web page are only taken as JSON.
- Saving the settings in the browser keeps a byte order mark and the line ends of each line, also
  in a file that mixes both kinds.
- A punishment or lift that arrives while SoulBans stops is refused instead of being written
  after a reload has read the records.

## 0.3.0

Needs Soulshale `v0.1.0-beta.39+mc26.4.1` or newer. In the game SoulBans works as in 0.2.0.

- Moderation in the browser with [Soul2Web](https://github.com/megapanelcloud/soul2web) 0.2.0 or
  newer, which is optional: player lists and search, histories, punishing and lifting with the
  same rights and limits as in the game. Moderators have to be in the game while they use it.
  The page shares Soul2Web's look, light and dark: what can be done to a player is one list with
  penalties in red, and each is confirmed in a dialog.
  `/soulbans editor` sends a one-time link that opens SoulBans and nothing else. Without Soul2Web
  SoulBans runs normally, and the log says that it has to be installed for the web page.
- The settings of `config.toml` as a web form for `soulbans.admin`. The moderation page leads there
  with **Settings** at the top. A save keeps your comments, your own keys in warning steps, the
  line ends and the file rights. Comments inside a step you remove and at the end of the line of a
  removed entry go with it.
- On Soulshale beta.39 with its default settings, command blocks cannot ban or kick: `ban`,
  `kick`, `minecraft:ban` and `minecraft:kick` in a command block have no effect.

Updating: an existing `config.toml` keeps its `muted-commands`. If it is older than 0.2.0, add
`"lockblock", "lb"` by hand.

## 0.2.0

A new look for everything players and moderators see. Punishments, protection and records work as
before.

Menu:

- Framed screens with one layout: back bottom left, close bottom right, pages in the middle.
- Every button says what it does and what a click does. Actions that cannot be used show why
  (yourself, already in force, kick of an offline player), and a sign names your longest
  duration.
- The confirmation and the question before a lift have a confirm and a cancel button. Confirm
  moved from slot 40 (49 for a lift) to slot 42, cancel is on slot 38.
- Back goes one step, not to the start. Lists hold 36 entries per page and say when they are
  empty.

Messages:

- One style in chat, screens and menus, in English and German.
- Times and dates are written out (`7 days`, `24 Dec 2026, 12:46 UTC`) in the reader's language.
- History and ban list show two lines per entry and clickable pages.
- `/soulbans` and `/soulbans help` list the commands you may use; a click types one.
- A title for somebody who is warned or silenced, and short sounds. Switch them off with
  `titles` and `sounds` in `config.toml`.
- Tab completion of durations only offers what the command accepts from you.

Silenced players:

- `lockblock` and `lb` are new in the default of `muted-commands`, since `/lb set` of LockBlock
  writes on signs. **An existing `config.toml` keeps its list: add `"lockblock", "lb"` by hand.**

Updating: a file in `lang/` that you never changed is brought up to date on start. In a file you
did change, your own texts stay, and texts you left as they were follow the new release.

## 0.1.4

Behaviour changes:

- Players with `soulbans.exempt` stay protected while they are offline, also with
  soulshale-perms: SoulBans remembers who had the right. For a player it has not seen since this
  version, the moderator is told that protection could not be checked.
- A player can only be warned once a minute, all moderators together (`warning-interval`).
- Lifting in the menu asks first. The confirm button of a punishment moved one row down, so that
  a double click on a reason cannot reach it.

New:

- `/soulbans deletehistory <player> confirm` deletes a player's history except what is in force
  (`soulbans.admin`).

Fixes:

- Two moderators lifting the same ban of the server's list at once no longer put it back.
- A long list of missing bans in the log names the first 20.
- Directory category `administration`.

Documented: `soulbans.warn` can end in a ban through the warning steps, chat bans do not cover
voice chat, only operators join while the records are damaged, and what an older backup does.

## 0.1.3

Fixes:

- `/unban` is no longer undone while a long list from elsewhere is being taken over.
- A `lockdown.jsonl` with unreadable lines is kept under another name once it has been read, so
  that a later backup does not bring lifted punishments back.
- A punishment recorded after a cut off line in `lockdown.jsonl` is no longer lost with it.
- Filling the server's ban list, after an update from 0.1.0 for example, writes one line with the
  number of bans to the log instead of one line per ban.

## 0.1.2

Fixes:

- Bans given while the records are damaged are on the server's ban list at once, and nothing given
  or lifted then is lost when a backup takes the file's place, with `/soulbans recover` or a
  restart.
- Players read the language of their client from the moment they join, not only after changing it.
- A long ban list no longer holds up a server stop: one check writes at most 200 entries and ends
  when the plugin stops.
- `/unban` right after `/minecraft:ban` lifts that ban.
- `/soulbans recover` works when the damaged file was deleted, and names in the log the bans in
  force that the server's list did not have.
- A ban that is put on the server's list again is named in the log.
- German wording of the messages about lifted punishments. Delete
  `plugins/soulbans/lang/de_de.json` to get the new texts on an existing server.

## 0.1.1

Behaviour changes:

- Bans in force are now also on the server's ban list, so they hold when the plugin is not loaded.
  0.1.0 emptied that list; the first start of 0.1.1 fills it. A ban removed from the list alone is
  put back.
- `/ban`, `/kick`, `/pardon` and `/banlist` are also handed over for players who only have the
  server's `minecraft.command.*` permission, and in the form `/minecraft:ban`.
- Nobody lifts their own punishment without `soulbans.admin`.
- A punishment longer than `moderator-max-duration`, permanent ones among them, can only be lifted
  with `soulbans.unlimited`. Warnings are not affected.
- A first word that starts with a number and is no duration is refused. `30min`, `1hr`, `1week`
  and other written-out units are durations now.
- Silenced players cannot name items on an anvil (`muted-anvils`).
- The menu's lists of banned and silenced players need `soulbans.banlist` and `soulbans.history`.

Fixed:

- `/soulbans recover` no longer loses bans or repeats ids when the file could not be read at start.
- A warning step replaces a shorter punishment instead of doing nothing.
- `/banlist players` works; the console's selectors (`/kick @a`) stay Minecraft's.
- A long ban list no longer holds up the start.

## 0.1.0

First release.

- Ban, kick, timeout, chat ban and warning with reasons and durations, also for offline players
- Early lifting and a history per player
- Moderator menu (`/punish`)
- Automatic steps at a number of warnings
- One ban list: entries of the server's list are taken over
- Ban screen and messages in English and German, editable
- Placeholders under `%soulbans_...%`
- Records survive restarts and crashes; damaged records close the server to all but
  administrators until someone decides
