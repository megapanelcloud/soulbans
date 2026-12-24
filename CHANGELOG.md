# Changelog

This project follows [Semantic Versioning](https://semver.org/).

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
