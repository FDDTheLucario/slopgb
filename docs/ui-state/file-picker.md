# File picker (in-app file manager)

The picker every file purpose opens: Load ROM, save/load state, symbols, boot
ROM paths, CDL, cheats, settings import/export, and the plugins dir
(`Mode::Directory`). It draws over the game window; the typed modal
(`ui::dialog::InputDialog`) is only for the non-file prompts (link `host:port`,
MCP port).

- Model: `crates/slopfp` — std-only, no rendering. `Picker` holds the listing,
  places, tree, history, clipboard and prompts; the host feeds `Key`s / clicks
  and draws a `View` each frame. Disk access only in `slopfp::source`.
- Frontend: `crates/slopgb/src/file_picker.rs` (struct, click routing, winit
  key map, per-purpose filters) + `file_picker/{layout,chrome,panes}.rs`.
  Opened from `app_path.rs::open_file_picker`; keys arrive via
  `app_keys.rs`, clicks via `app_menu.rs::on_game_click`, drawn from
  `app_draw.rs`.

## Layout

The panel fills the game window minus an 8 px margin, capped at 1100x820.
Top to bottom:

| Band | Contents |
|---|---|
| title | the purpose's title |
| nav | `<` back, `>` forward, `^` up, `Reload`; then breadcrumbs (click a segment to go there; a long path drops leading segments behind `..`). While the path bar has focus this is the editable path with a `_` cursor. Clicking the crumb area's blank part focuses it. |
| toolbar | New folder, Rename, Delete, Copy, Cut, Paste, Bookmark, then toggles Tree, Hidden, All files (only when the purpose has a filter). A lit button is a toggle that is on (Bookmark lit = cwd is bookmarked). Greyed = nothing to act on. |
| body | places, tree, listing side by side. The listing has Name / Size / Modified headers: click to sort, click again to reverse (`^` / `v` marks the sort column). Folders end in `/`. |
| field | Save: `Save as:` name box (red `Overwrite? Enter again:` on the second-stage confirm). Open: the active filter (`Files: *.gb ...`). Then the accept button (Open / Save / Select this folder) and Cancel. With a prompt open: the name box (rename / new folder) and OK / Cancel, or Yes / No, or (permanent delete) `Delete permanently`, the answer box and Cancel. |
| status | item count, highlighted entry + size, clipboard; or the last action's message (red on error); or the open prompt's question (red when irreversible). A prompt's refused answer (empty or invalid name, a missing `delete`) shows instead, in red, until the next key. |
| hints | the keys for the focused pane / prompt. |

Narrow windows: the listing keeps at least 36 columns; the tree drops out
first (below ~570 px of panel width), then places (below ~390 px). The
listing drops its Modified column, then Size, before its name column gets
narrower than 16 characters. The focused pane gets the accent frame and paints
its highlight in `selection_bg/fg`; unfocused panes show a `border`-coloured
bar. All colours come from `Theme` (Light / Dark / Classic, and custom); a
theme swap only recolours (pinned by
`every_theme_and_size_renders_and_only_recolours`).

## Panes

- **Places**: `Places` (Home + Desktop / Documents / Downloads / Music /
  Pictures / Videos that exist; Linux reads `$XDG_CONFIG_HOME/user-dirs.dirs`
  and falls back to the conventional names; macOS uses `Movies`), `Devices`
  (`/` always, plus real filesystems mounted under `/media`, `/mnt`,
  `/run/media/$USER/` or below home, parsed from `/proc/self/mounts` (falls
  back to `/proc/mounts`), labelled by last path component; Windows: drive
  letters; macOS: `/Volumes/*`), `Recent` (the folders of the recent ROMs),
  `Bookmarks`. Empty sections are omitted. Off the panel, the highlight marks
  the place equal to cwd.
- **Tree**: from the filesystem roots, collapsed by default, folders listed
  lazily on first expand (hidden folders only with Hidden on). Navigating
  anywhere reveals and selects cwd's node (a hidden or new folder on the way
  is added). Selecting a node navigates there; a folder that cannot be read
  leaves the selection on it with the error shown, so the arrows can move
  past it. `+` / `-` is the disclosure marker (click it to toggle).
- **Listing**: dirs first, then the sort key; type-ahead search (not in Save
  mode, where typing starts the file name).

## Keys

| Key | Action |
|---|---|
| Tab / Shift+Tab | focus places → tree → listing → (Save: name field →) path bar, skipping hidden panes. In the path bar Tab completes first when it can. |
| Up / Down / PgUp / PgDn / Home / End | move in the focused pane (the tree navigates as it moves) |
| Left / Right | tree: collapse or go to parent / expand or go to first child |
| Enter | listing: open folder / pick file; places: go; tree: toggle; path bar: go; name field: save (a folder's name opens it instead, fresh name); prompt: yes |
| Esc | close a prompt / leave a text field, else close the picker |
| `delete`, Enter | the permanent-delete prompt only: delete (Esc keeps the file; Enter without the word only says what to type) |
| Alt+Left / Alt+Right | history back / forward |
| Alt+Up, Backspace | up one level (highlights the folder left) |
| Ctrl+L | toggle the editable path bar (`~` = home, relative = from cwd) |
| F5 | reload (listing + tree, keeping open folders) |
| Ctrl+H | show hidden |
| Ctrl+A | the purpose's extension filter vs all files |
| Ctrl+K / Ctrl+R | cycle sort key / reverse |
| Ctrl+T | show / hide the tree |
| Ctrl+D | bookmark cwd (again: remove) |
| Del | listing: delete (prompted); places: remove the highlighted bookmark |
| F2 | rename (prompted) |
| Ctrl+Shift+N | new folder (prompted) |
| Ctrl+C / Ctrl+X / Ctrl+V | copy / cut / paste |

Toolbar buttons do the same as their key with the listing focused, whatever
had focus. While a prompt is open it takes every key, only its buttons are
clickable, and auto-repeated keys are ignored. Every key, and every click
once it hits something, drops the click targets of the last frame, so a
click arriving before the redraw does nothing rather than hitting what used
to be drawn there.

## File operations

All go through `slopfp::source` and never replace an existing entry. The
refusal is atomic, not a check followed by a write: every new name is claimed
by a call that fails if it is taken (`create_dir`, `create_new`, `symlink`,
`hard_link`; a folder rename claims the name with an empty folder the unix
rename then replaces; a link is recreated, never hard-linked), so an entry
appearing meanwhile survives; a hard link under another name counts as
taken. A file that can't be hard-linked (FAT / exFAT, or another user's
file under Linux `protected_hardlinks`) claims the name with an empty
`create_new` file and is renamed over it, the claim re-checked (identity)
right before; the file itself keeps its contents, times and owner, and an
unreadable file renames too. Only a move to another filesystem copies. A
case-only rename (`foo` -> `Foo`) onto the same entry — a
case-insensitive filesystem, unix only — is a plain rename, then verified
from the folder listing (some filesystems report success without changing
anything; that is shown as an error). The new name is flushed to disk
before the old one is removed, and removed again if that fails. The flush
is skipped, like the settings writer's, where a folder can't be flushed at
all (it can't be opened, e.g. write-only `0300`; or the filesystem has no
folder sync: EINVAL on VirtualBox shared folders, ENOTSUP on some macOS
volumes); only a real I/O error from it undoes the move. Copies keep the
source's permissions and modification time (best effort), are synced to
disk, and a file copy that fails part-way is removed, before any
source is deleted. Operations use the entry's exact
on-disk name, also when it is not UTF-8 (the list shows a lossy rendering;
path completion never offers one).

- **New folder / Rename**: a name prompt; empty, `.`, `..`, or a name with a
  separator is refused and the prompt stays open. Renaming onto an existing
  name fails with the error shown. On unix the entry's identity is re-checked
  first, and a replaced entry is not renamed in its place.
- **Delete**: `Move 'x' to the trash?` (Yes / No). Linux/BSD: the
  freedesktop.org home trash (`$XDG_DATA_HOME/Trash`, default
  `~/.local/share/Trash`) — the entry moves to `files/` with a `.trashinfo`
  (percent-encoded `Path=`, `DeletionDate=`), so the desktop's trash can
  restore it. When the trash can't take it (another filesystem, a trash
  folder that can't be created or written, or Windows / macOS) a second
  prompt in red asks `Delete 'x' PERMANENTLY? Type delete, then Enter.`
  with an answer box. Only the word `delete` (any case) in the box, then
  Enter or the `Delete permanently` button (drawn at the far left, away
  from where Yes was, and left out when it would not fit clear of Cancel),
  deletes; Enter or the button without it only says what to type, and Esc
  / Cancel keep the file. A word, not a key: `y` / `n` are also type-ahead
  letters, so neither a double Enter nor a name typed right after the trash
  prompt can delete permanently. A failure moving the entry itself
  (permission denied) is just reported.
- **Copy / Cut / Paste**: one entry on the picker's own clipboard. A copy into
  a folder already holding the name becomes `name (copy).ext`,
  `name (copy 2).ext`, ... A move onto an existing name is refused. A move
  to another filesystem can only be a copy and a delete, so it asks first:
  `'x' is on another filesystem: copy it here, then delete the original?`
  (Yes / No; No keeps the clipboard). Yes re-checks the cut entry, copies,
  then deletes the source only after the copy succeeded, and only if the
  source is still the entry that was copied (it may have been swapped
  during a long copy); otherwise both are kept and the status line says
  so. A delete of the source that then fails is reported as such, not as
  a kept original: a folder's may stop part-way (a read-only subfolder),
  leaving part of it. Files created inside a source folder during its
  copy are not seen and are deleted with it. Folders copy recursively; symlinks are recreated, not followed;
  devices, FIFOs and sockets are refused. A folder can't be pasted into
  itself, also through a symlinked spelling of its own subtree (canonical
  paths are compared).

Each prompt holds the full paths it was opened for, and navigating closes it.
A delete prompt and a cut also record the entry's identity (device + inode,
plus size + mtime for files — unix only); confirming the delete, pasting
the cut entry, or answering Yes to its cross-filesystem move first
re-checks it and does nothing if the path now names a
replacement. An entry whose identity can't be read is refused at once,
before any prompt ("cannot be checked"). The permanent delete re-checks once more right before deleting;
std cannot delete "this inode", so an entry swapped in during that last
instant (or inside a folder while it is being removed) is the remaining
window. Save asks before replacing a file even when it appeared after the
listing was read (the disk is checked at submit).

## Persistence

- Bookmarks: the native `slopgb.conf` `[bookmarks]` section (`0 = /path`, ...),
  written on every change (`settings_file::save_bookmarks`, read into
  `App::bookmarks`). Not exported to `bgb.ini` (bgb has no equivalent).
  A path that would not read back as itself is not written (not UTF-8, a
  line break, surrounding whitespace); the picker's status line says how
  many were left out. If the existing `slopgb.conf` can't be read
  (unreadable, not UTF-8) nothing is written and the status line says so;
  only a missing file starts empty. The same rule holds for every settings
  save, whose failure shows the `Settings not saved` error box.
- Recent places: derived from the persisted recent-ROMs list. A loaded
  ROM's path is stored absolute (a CLI path is relative to a working
  directory that may change).
- Every path the picker is given (start folder, recent, bookmarks) is made
  absolute against the process's working directory, `.` / `..` folded
  (`slopfp::absolute`), so Up, the breadcrumbs, the tree and new bookmarks
  work from a relative start.
- Sort, hidden, tree toggle, history and clipboard are per picker session.

## Limitations

- No mouse-wheel scrolling and no scrollbars: the panes scroll with the
  keyboard selection (and clicks).
- Single selection: operations act on one entry.
- File operations run synchronously; a huge copy blocks the UI until done,
  and a failure part-way leaves what was copied.
- Trash: home trash only — no per-volume `$topdir/.Trash-$uid` (std has no
  uid), so files on other filesystems go to the permanent-delete prompt.
  `DeletionDate` is UTC (std has no time zones).
- Windows (and other non-unix): std exposes no device + inode, so nothing
  has an identity: delete and cut are refused with "not supported on this
  platform" (copy, paste of a copy, new folder and file renames work; a
  rename goes ahead without the identity check, as it keeps every byte).
  Renaming a folder and moving a link are refused: std's rename there
  (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`, retried through
  `FileRenameInfoEx` with replace + POSIX semantics) can replace an existing
  entry, so no claim makes it safe. A file that can't be hard-linked is
  renamed over a claim re-checked only for still being an empty file.
  Case-only renames are refused (rename via another name). A cross-device
  folder move syncs the copied files but can't flush the new folders'
  entries. A permanent delete of a directory symlink fails (it is removed
  as a file); copying any symlink is refused.
- Text fields are append-only (no cursor movement); the font is ASCII, so
  non-ASCII names draw `?` glyphs.
- The case-sensitive overwrite check in Save mode (see `slopfp` keys.rs).
