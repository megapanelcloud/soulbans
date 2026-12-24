# Records, backups and the server's ban list

## Where it is kept

`plugins/soulbans/data/journal.jsonl` holds every punishment, one change per line, and is only
appended to. It is written in the background right after each action, and synced to disk, so a
crash of the server costs at most an action of that very moment. Copy the file to back it up.

It contains account IDs, player names, moderator names, reasons and times. No IP addresses.

If the file is missing, after a move for example, SoulBans takes the bans on the server's list
back into new records and warns in the log. Mutes, warnings and the history are only in this file.

## Damaged records

A line that was cut off at the end of the file, as after a power cut, is dropped with a warning.

If any other line is unreadable, or the file cannot be read, SoulBans cannot tell who is punished.
It then

- writes an error to the log,
- keeps a copy as `journal.damaged-<time>.jsonl`, and
- lets only players with `soulbans.admin` join. Everyone else is told that the server cannot check
  its bans right now.

While this lasts, nothing is taken from or written to the server's ban list. New punishments get
ids far above the old ones, so that both fit together later.

To get out, repair the file (or put a backup in its place) and restart, or run
`/soulbans recover` to go on with all that can be read, including what was given since the start.
Punishments in unreadable lines are then gone, except bans that are still on the server's list:
those are taken back.

## The server's ban list

SoulBans keeps a copy of every ban in force on the server's list (`banned-players.json`), so that
the server refuses these players even when the plugin is not loaded. The copy's reason ends in
`(SoulBans #12, ends 2026-12-30 14:05 UTC)` or `(SoulBans #12, permanent)`.

- Lifting a ban or its end removes the copy. The list is checked every five seconds, on start and
  on stop.
- An entry without that mark, from `/minecraft:ban`, an edited file or another plugin, is taken
  into the records with its end and reason and then replaced by a copy. Expired entries are
  removed.
- A copy that is removed from the list without lifting the ban is put back.
- IP bans (`banned-ips.json`) stay with the server.

## Removing the plugin

The bans in force stay on the server's list, so nothing has to be done for them. The server cannot
end such an entry by itself: **a timed ban lasts until `/pardon`**. The date in its reason says
when it was meant to end. The same holds if the plugin cannot be loaded after a server update.
Chat bans, timeouts and warnings are only enforced by the plugin.
