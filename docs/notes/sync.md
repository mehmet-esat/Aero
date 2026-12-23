# Keeping computers in step

No account and no server: every computer writes one encrypted file of its own into a
folder that something else carries over (OneDrive, Dropbox, a network drive), and reads
the others'. `aero-app/src/sync.rs`, and `changes` / `merge` in `aero-store`.

- **What changed when** is noted by triggers on `bookmarks` and `settings`
  (`schema-3.sql`), so no code path can forget it. Saving a setting with the value it
  already has does not count. What was removed keeps its row, otherwise the next merge
  would bring it back; it is passed on for a year.
- **Merging** is by item: the later change wins, and of two at the same millisecond the
  one with the greater value, so all computers take the same one. An item that was taken
  over keeps the other computer's time. The clocks have to be roughly right: a computer
  that is ahead wins for as long as it is ahead.
- **Joining** a folder that holds files already: the settings here get the time -1, so
  those in the folder win. Bookmarks of both sides are kept.
- **What travels:** bookmarks with a web address, and the settings in `TRAVEL`. Never
  keys, permissions, folders, the own wallpaper picture, or the memory limits and the
  place of the tabs, which depend on the computer.
- **The file:** `AEROSY01`, rounds, salt, nonce, then AES-256-GCM over JSON; everything
  before the nonce is authenticated too. The key comes from the password by
  PBKDF2-HMAC-SHA256 with 600,000 rounds. Both are Windows' own (CNG). The name of the
  file is random. Who sees the folder learns how many computers there are, when they
  write and how much, nothing else.
- **The password** is kept with DPAPI and cannot be recovered. A wrong one is noticed by
  the tag of the other file, before anything is written or merged.
- **When:** every 20 s, but the files are only opened if a name, time or size differs,
  and only written if our own items differ. Once more on closing.
- "Kapat" forgets folder and password here. The file stays, so that a new computer can
  still take over from it.
- A copy that OneDrive makes of a conflict is read like the file of one more computer.
  That does no harm: its times are old.

Tried on 2026-12-23 with two profiles on one computer: a bookmark and the search engine
arrived in the open window of the other, and a wrong password was refused. Not tried:
two real computers with OneDrive in between.
