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

While this lasts, nothing is taken from or removed from the server's ban list, except by lifting a
ban. Bans given now are copied to the list at once, and everything recorded now is also kept in
`data/lockdown.jsonl`, until the records are sound again. If that file has unreadable lines, it is
then kept as `lockdown.damaged-<time>.jsonl` and no longer read. New punishments get ids far above the old ones, so that both fit together
later.

To get out, repair the file (or put a backup in its place) and restart, or run
`/soulbans recover` to go on with all that can be read. Either way what was given and lifted
while this lasted is kept; where a backup has another punishment under the same id, it gets a new
one. `recover` also keeps what was read at the start and is missing from the backup.

What was only in unreadable or missing lines is gone, except bans that are still on the server's
list: those are taken back. **A lost lift makes its punishment count again.** `recover` names in
the log every ban in force that the server's list did not have; check these and lift them again
with `/unban` if needed.

## The server's ban list

SoulBans keeps a copy of every ban in force on the server's list (`banned-players.json`), so that
the server refuses these players even when the plugin is not loaded. The copy's reason ends in
`(SoulBans #12, ends 2026-12-30 14:05 UTC)` or `(SoulBans #12, permanent)`.

- Lifting a ban or its end removes the copy. The list is checked every five seconds and on
  start; a ban given just before a stop is copied during the stop.
- One check writes at most 200 entries, since the server rewrites the file for each. Filling an
  empty list with 10,000 bans therefore takes some minutes; the plugin enforces them meanwhile.
- An entry without that mark, from `/minecraft:ban`, an edited file or another plugin, is taken
  into the records with its end and reason and then replaced by a copy. Expired entries are
  removed.
- A copy that is removed from the list without lifting the ban is put back, with a line in the
  log that names the player. More than 20 at once, as on the first start after 0.1.0, are only
  counted.
- IP bans (`banned-ips.json`) stay with the server.

## Removing the plugin

The bans in force stay on the server's list, so nothing has to be done for them. The server cannot
end such an entry by itself: **a timed ban lasts until `/pardon`**. The date in its reason says
when it was meant to end. The same holds if the plugin cannot be loaded after a server update.
Chat bans, timeouts and warnings are only enforced by the plugin.

`/pardon` while the plugin is gone does not reach its records. If you put the plugin back, it puts
such bans on the list again and says so in the log: lift them once more with `/unban`.
