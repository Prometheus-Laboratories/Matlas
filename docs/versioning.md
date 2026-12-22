# Working on one map together (beta)

Several people can work on the same map and join their work, the way
programmers join their code: one person, the **owner**, keeps the map; the
others, the **contributors**, start from a version of it, work on their own
copy, and send their changes back as a small file. The owner sees on the map
what each contribution changes, accepts or rejects it area by area, and
settles the places where both changed the same land. Nothing changes in the
map until the owner applies what they accepted, and applying it is one step
to undo and a new version, so the map can always go back.

The same review brings back a **zone edited in another tool**: a part of the
map sent to World Machine or Gaea as a heightmap and masks, and brought back
in its place.

Everything happens in the **Versions** panel (under World in an area's list
of editors). This is a beta: the files and the steps may still change
before Massif 1.1.

## Live, together

**File ▸ Work Together…** (or **Work Together…** on the home screen) puts
several Massifs on one map at the same time, each person's strokes showing
in the others' maps as they are made. Where their mouse is on the land, an
arrow in their colour points the way they look, with their name, on the map
and in 3D, while it is off the middle of their view. The **Generator**'s
graph is shared too (the map's graph, not an area's own): each sees the
others' nodes move, and their mouse on it while both look at its top level.
The graph goes whole, so of two changes made in the same instant the last to
reach the host is kept, and another's change clears your undo history of the
graph.

- **Without a Minecraft server** (a map of your own, or a singleplayer world
  linked to the game): **Start hosting** opens a port on your computer
  (47150 unless you pick another) and makes two invite links, one for
  **editors** and one for **viewers**. Send one on Discord or anywhere:
  the other person pastes it under **Join a map** (Discord does not make
  `massif://` links clickable; elsewhere a click on one opens Massif on it).
  They get your whole map as it is, then everything drawn. On the same
  network the links work as they are; across the internet, forward the port
  on your router or use a VPN such as Tailscale, and type its address in
  **Address**. **New links** stops the old ones letting anyone in. In the
  game, `/massif invite` shows your link, to click and copy.
- **Without a link**: under **Join a map**, type the address of the computer
  that hosts instead (`192.168.1.20`; where your friend's Minecraft server
  runs on the same computer, the server's address does, its port 25565 read
  as Massif's). Nothing is sent to you until the host, whose Massif shows
  your name under **Waiting to get in**, clicks **Let in**, **As viewer** or
  **Refuse**. The host must have clicked **Start hosting**: a server rented
  elsewhere, with no Massif running on it, cannot be joined this way.
- **On a Minecraft server, or a world opened to LAN**, the session goes
  through the game (see [Live in Minecraft](minecraft-link.md)): an admin
  types `/massif invite <player>` (or `/massif invite <player> viewer`),
  the player clicks **[Join]** in their chat, which turns on Live collab.

Roles: the host (on a server, its admins) is the **owner**: they give each
person a role and can remove them. An **editor** draws; a **viewer** watches,
their map read-only. Everyone sees the others where they look: on the 2D map,
a sphere in their colour with their name, and the outline of what their map
shows (a wedge for a 3D view); in the 3D views, the sphere where their camera
is, their name over it, and their map's outline on the land. Undo takes back
your own strokes only. Everyone needs the same version of Massif. What goes
between Massifs is the land's tiles, as with Live collab in the game: not
the map's settings, sculpted chunks, caves or structures.

## Versions

A map's save points are its **versions** (see [Save points](guide.md#save-points)).
Each version knows the version it was made from, who made it and when, so
that copies of a map sent to other people can be told apart and joined
again. The first version gives the map an identifier of its own, the same in
every copy of it. Save points made with Massif 0.6 to 1.0 become versions
when their map is opened: each one stands on the one before.

The Versions panel draws the versions as a **timeline**, the newest on top:
the map's own line on the left, a lane in the accent for each branch, a
curve where a branch leaves a version and where it is merged back, a ring
on a merge. Each version says who made it and when; **Current** marks the
one the map stands on (the last one made or put back), its branch's name
the branch it is on. Click a version for its picture and what to do with
it: **Restore**, **Compare**, **Open as a copy**, **Open read-only**,
**Rename…**, **Delete…**.

**Restore a zone…** puts back only a part of the map, chunk by chunk (16 ×
16 blocks), and leaves the rest as it is: say a village was right in an
older version and everything around it has moved on since. The map shows
its chunk grid, and where the version differs as **Compare** does. Click a
chunk or drag over chunks to pick them; **Shift** adds to the pick, **Cmd**
(**Ctrl**) takes chunks out; **Add the selection** takes the chunks a
selection made before touches (a selection already there when the zone
opens is its start). **Now** and **Version**, in the bar at the foot of the
window, show the picked chunks as the map is and as the version had them,
on the 2D map and in 3D. **Restore** puts back everything in them as the
version holds it: heights, water, terrains, biomes, layers, caves, streams,
the blocks sculpted in 3D, and the structures standing wholly within them,
as one step to undo. **Cancel** or **Esc** leaves the map as it was.

The **Versions** button at the right of the top bar names the version the
map stands on (with its branch) and opens the panel; a dot on it says that
a contribution waits in the map's shared folder or is under review.

A map without a version yet shows what working together is about, with
**Start a version** (its first version), **Import a contribution…** and
**Export a zone…**.

## A zone through another tool

1. **File ▸ Export Region…** (or **Export a zone…** in the Versions panel)
   writes a part of the map as images: the heightmap and an image for each
   terrain and layer found there (see [Import mask](guide.md#import-mask)).
   With **Review it when it comes back** on, as it is unless turned off,
   Massif also keeps a version of the map as it is (when it changed since its
   last version) and writes `zone.json` beside the images: which map, which
   version, which blocks.
2. Edit the images in the other tool: erosion in World Machine, a mask of
   rock or trees redrawn, keeping their names and their size.
3. Bring them back with **Import a contribution…** in the Versions panel
   (pick the `zone.json`, or any file of the folder), or with
   **Edit ▸ Import Mask…** and the images. The dialog shows the images as
   Import Mask does, with **Review it as a contribution** on: **Review…**
   paints them onto the version the zone left from, not onto the map, and
   compares the result with that version.
4. The review opens (see below). What the other tool did not change comes
   back through a 16-bit heightmap a hair off at most; those tiles are left
   out, so that only the land really changed is shown.

Without `zone.json`, or with the review turned off, Import Mask paints the
images onto the map at once, as one step to undo.

## A region of the map for someone else

The simplest way to work on a large map with others needs no shared
version list and no extra file format: send each person the part they work
on, as a map of its own.

1. **File ▸ Export Region…**, **Massif map** (rather than Images): the selection (or the
   whole map, or blocks typed in) and a **Border** of tiles of 128 blocks
   around it (1 by default) are written as a `.massif` of their own, at
   their coordinates, with the map's terrains, layers, objects, settings and
   versions, cut to those tiles. Massif keeps a version of the map as it is
   (when it changed since its last one): the work is compared with it when
   it comes back. A region of 1,000 × 1,000 blocks with its border is 81
   tiles, a few megabytes.
2. The collaborator opens it as any map (File ▸ Open…), works on it, adds
   terrains, layers or objects of their own, saves it, and sends the file
   back. Their work is never exported to Minecraft for this: the file holds
   every change the map can keep.
3. The owner chooses **File ▸ Merge Massif Map…** and the file. The review
   opens in the Versions panel (see below), with **The map shows: Before /
   After**: After draws the collaborator's land over the tiles it would
   bring, each outlined in the colour of what it is (green new, the accent
   changed, red in conflict where the owner changed the same tile since
   the region went out). **Apply** merges what was accepted as one step to
   undo and a version, **Merged from** the file.

Only the region's own tiles come back: the tiles outside it are left as
they are, though the region's file has none of them. The border is there to
see what lies around the work and to join the land to it; tiles of the
border left as they were are not changes.

**Merge Massif Map…** takes any `.massif`:

- a region of the map, as above;
- a whole copy of the map someone worked on: its changes since the newest
  version both maps have, every tile, as a contribution;
- another map, made apart: the tiles where it differs from the map as it
  is, none of them in conflict, and none taken away.

New terrains, biomes, ground covers, layers and objects of the merged map
come into the map with the tiles that use them (one of the same name is the
map's); its palette and settings are listed apart, each with a switch.

## Contributions from other copies

A contributor opens the map (a copy of the owner's file, with its versions),
works on it, and makes versions of their own. Then **Export my changes…**
(**Send my changes…** with a shared folder) writes a `.massifpatch`: the
tiles changed since a version they choose (by default the last one someone
else made), each with what it was in that version, the sculpted chunks over
them, the settings changed, the terrains and layers they use, a name and a
message. On a real map of 5,888 × 5,888 blocks made in WorldPainter (a
22.6 MB file), terraforming 1,000 × 1,000 blocks changed 96 tiles: a
contribution of 2.0 MB, written in 7 ms, read and classified in 9 ms.

The owner brings it in with **Import a contribution…**. A contribution to
another map is refused. Terrains, biomes, ground covers and layers the
contributor added are added to the map; one of the same name is the map's.

## The review

The panel shows the contribution (who, the version it starts from — **In
this map** when the map has it —, how many tiles, the message) and its
**areas**: the changed tiles that touch each other, numbered from the north.
Over the 2D map its tiles are drawn in colour:

- green: **new**, where the map had nothing;
- the accent: **changed**, by the contributor only, since the version they
  started from;
- red: **in conflict**, changed both by the contributor and in the map
  since then.

Click an area in the list to see it on the map. **Accept** or **Reject** an
area; **Accept all without conflict** accepts every area without a conflict.
**Undo** beside an area takes the choice back. **Resolve…** opens an area in
conflict: three pictures, the map's tiles (**Mine**), the contribution's
(**Theirs**) and the result, and **Keep**: Mine, Theirs, or **Tile by tile**,
a choice for each tile in conflict. The other tiles of the area, changed by
the contributor alone, are taken too unless turned off.

To take only part of an area, switch on **Pick tiles on the map**: a click
or a drag over the map picks tiles of 128 × 128 blocks, Shift adds to the
pick and Cmd (Ctrl) takes tiles out, as Restore a zone picks chunks. Then
**Accept** or **Reject** beside the count decides the tiles picked, in every
area they fall in; the rest of each area stays as it was decided (pending
tiles are left out). An area partly taken says how many of its tiles are, as
**3 of 7 tiles**, and the map draws the tiles taken in their colour and those
left out in grey; **Undo** takes the whole area back to undecided.

The settings of the map the contribution changes (sea level, seed, ores,
gradients…) are listed apart, each with its old and new value and a switch:
a setting changes only if switched on.

**Apply** merges what was accepted as one step to undo, then makes a
version: **Merged: message** (with two parents, the map's version and the
contributor's), or **Zone brought back**. If the map changed during the
review, what was accepted is classified again first, and the review shows
the new conflicts. **Cancel** or **Close** leaves the map as it is.

## A shared folder

A folder shared with Google Drive, Dropbox, iCloud or a Git working copy can
hold the map and its contributions, so that nobody sends files by hand:

1. The owner chooses the folder with **Shared folder ▸ Choose…** and
   **Publish**es the map into it: the map, with its versions, as the version
   it stands on (or a new one, **Published**, if it changed since).
2. A contributor opens the map from the folder (File ▸ Open…). Massif knows
   the folder; their work is saved as a map of their own, never over the
   owner's, and the versions they make go on a branch of their name (the
   name they sign their contributions with).
   **Send my changes…** puts their contribution in the folder.
3. The owner sees the contributions waiting under the panel's Share part,
   with **Review** and **Set aside**. A contribution merged or set aside
   waits no more; it stays in the folder.

Each file of the folder has one writer: the owner writes `depot.json` and
the map, contributors only add files to `contributions/`, and a contribution
is never rewritten. A sync service never has two versions of one file to
choose from. With Git, keep the `.massif` file in Git LFS: it is large, and
Git cannot join two of them.

```text
Alpes/                    the shared folder
  depot.json              the map, its owner, the version published, the contributions merged
  Alpes.massif            the map as published
  contributions/
    Jack 3f9a12c0.massifpatch
```

## The files

- **`.massifpatch`**: a contribution, in the container of the `.massif`
  file: the changed tiles (each distinct one once), a manifest (map,
  version, author, message, settings), the registry its numbers refer to and
  the sculpted chunks. A damaged or forged file is refused whole.
- **`zone.json`**: beside the images of a region, the map, version,
  dimension and blocks it was taken from.
- **`depot.json`**: in a shared folder.

Every tile is known by its **fingerprint**, 128 bits of the BLAKE3 hash of
its compressed bytes: a contribution records, for each tile it changes, the
fingerprint of what it was. If the owner's tile still has that fingerprint,
only the contributor changed it; if not, both did. Fingerprints are worked
out when needed, never stored: those of every tile of a map of 16,384 ×
16,384 blocks (16,384 tiles, 105 MB) take 0.014 s on an M4 (0.13 s of
processor).

The figures above come from
`cargo test --release -p massif-format --test patch_perf -- --ignored --nocapture`
(`MASSIF_PATCH_WORLD` names the `.massif` of a real map).

## Limits of the beta

- One owner merges; contributors do not merge each other's work.
- A conflict is settled by whole tiles (128 × 128 blocks): mine, theirs or
  tile by tile. Blending at the seams, and joining the columns each side
  changed within a tile, come later; a seam can be smoothed with a brush.
- Running the terrain graph again changes every tile: a contribution should
  carry changes made by hand.
- Contributors need this version of Massif or a later one.

## Versions from the command line, with a server

`massif-cli vcs` keeps a map's versions as Git keeps code, apart from the versions the map holds itself:

```
massif-cli vcs commit map.massif --message "the river"
massif-cli vcs log map.massif
massif-cli vcs push map.massif --server postgres://ana:password@host/massif?sslmode=require
massif-cli vcs pull map.massif --server postgres://…
```

- The versions are kept beside the map, in `map.vcs/`: the records in SQLite, each tile once in a file named by its fingerprint.
- The **server** is a PostgreSQL database (one schema a map, `massif_<map id>`, laid on first use), or a shared folder. `MASSIF_VCS_SERVER` can name it instead of `--server`, which keeps the password out of the shell's history. The connection is encrypted where the server offers it; add `sslmode=require` to refuse one in the clear. Who may read and write is the database's own rights.
- **push** sends the versions the server lacks, and is refused when the server holds versions this copy does not: **pull** first.
- **pull** brings them and writes them into the map. When both went on apart they are merged by cell of 4 × 4 columns, the server's winning the cells both changed, which are listed. A map with changes not committed is left alone: commit them first.
- Everyone works from a copy of the same `.massif` (its identifier names it on the server).

Only the tiles of the land are kept: not the sculpted chunks, the caves, the structures, the graph areas or the map's settings.

## Under the hood

- **Tile changes** (`massif_core::live`): one `TileDelta` per tile changed (dimension, level, place, the fingerprint of the tile before, the cells of 4 × 4 columns changed, the tile now). As a message: `MDLT`, a version (u16), a zstd JSON manifest holding the author's registry (its length first, u32), then the tiles' blobs, already compressed, each checked against its fingerprint.
- **Live editing** (`massif_core::live::Session`): only the cells a change names are put into the other copies. The server puts every change in one order and sends it to all, its author included; a change arriving leaves alone the cells of one's own that come after it in that order, so all copies end the same. Undo takes back one's own cells where nobody changed them since.
- **The version store** (`massif-vcs`): a commit names the tiles it changed by fingerprint, before and after, the registry their numbers refer to, and its parents; its id is derived from all of it. `VcsStore` is where versions are kept, `SqliteStore` or `PgStore` (their schemas in `crates/massif-vcs/migrations/`); `push`, `pull`, `checkout` and `merge` work over any.
