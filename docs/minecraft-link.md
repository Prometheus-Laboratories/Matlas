# Live in Minecraft

Massif's mod for Fabric, NeoForge or Forge links a Minecraft world with Massif, in singleplayer or on a server: press **G** in the game, Massif opens on the land around you, and what you change in Massif shows in the game as you make it. Sculpt, paint terrains and biomes, place structures, flood a valley: the world takes it once the stroke is done, about half a second later, without exporting anything yourself.

## Setting it up

1. Install the mod (`mod/`, built with `gradlew build`; the jars are in `mod/versions/*/build/libs`) for your loader and Minecraft version, 26.1 to 26.4 (Fabric also needs Fabric API): in your game, and on the server too to link on a server.
2. Open a world and press **G** (Options ▸ Controls ▸ Key Binds ▸ Massif to change it).
3. The first time, tell the game where Massif is: the **▼** button beside **Launch Massif**, then type or paste the path or **Browse…** to `Massif.exe` (on a Mac, `Massif.app`), and **Save**. It is kept in `config/massif.json`; setting `MASSIF_EXE` does the same.

Massif opens in its own window on the 33 × 33 chunks around you (528 × 528 blocks), or with **Whole world** on all of it (see below), read as **File ▸ Import Minecraft World…** reads them, with what stands on the ground and the underground kept block for block. Keep both windows side by side: the game keeps running while you work in Massif (its pause on lost focus is off while linked, and back as it was once you leave the world).

## What G shows

- **Mode: Live**: each change made in Massif is written into the world at once, and outlined in your colour for a few seconds, for everyone there. **Undo** and **Redo** step Massif's own history, as Ctrl+Z and Ctrl+Y in Massif do, and the world follows: the game and Massif keep one history. With Massif closed, **Undo** puts back your last change written, from the world's build log, and **Redo** writes it again.
- **Mode: Preview**: Massif's changes are shown to you only, outlined in your colour, and the world keeps its blocks: walk around them, then **Apply** writes them into the world (one change to undo), **Discard** shows the world as it is again. Going back to Live applies them.
- **New area here**: Massif moves to the land around where you stand now. While at least half of that land is in Massif already (and what it has stays within four areas), only the chunks it lacks and those saved or changed since are sent, into the map open, as for **Whole world**; otherwise it is imported anew. The map in Massif is replaced without asking when everything in it was sent to the game.
- **Whole world**, beside it: Massif opens on every chunk the dimension has saved, with the 33 × 33 around you, the nearest first, up to 16,384 chunks (a square of 2,048 blocks a side); past that, the status says how many of how many came in. Changes far from any player are written all the same: the server loads their chunks in the background, then writes them, without holding up the game; a player's changes are written in the order they were made, undos and redos from the log too. Pressed again in the same dimension, **Whole world** sends only the chunks Massif lacks and those saved or changed since, into the land Massif already has: the map open takes them in and grows by the chunks added, without importing everything again.
- **World sync** (Off at first): what changes in the world comes into Massif's map too, as it happens, without importing again: blocks placed or broken by players, explosions, water and sand, and what the other players' Massifs write. The server notes the chunks changed in the land Massif has and, every 40 ticks, sends them as they are now; the game writes them into the land Massif follows, and Massif imports their tiles again in the background, with the map's own terrains and covers, and puts those chunks in place of its own: the rest of each tile stays as the map has it, since the land Massif follows never gets what Massif sent. What your own Massif wrote does not come back, nor does the world changing by itself (water flowing, kelp growing, leaves falling: random and scheduled ticks). Massif takes them in between strokes, once all it changed has gone to the game; it is not a step to undo, so Undo takes back your own changes, not what others built. Each chunk synced says the last of your Massif's sends the world had whole when it was read (`MassifSend`); one read before a send that reached it came is left out, so a sync never takes back a stroke. A chunk taken in is then compared with the land as taken in (the send's `rebased`), not with what Massif sent before, so what its import and export round off never goes back over what was built.
- **Event sync** (Off at first): Massif's 3D views follow the world's time of day and weather: the sun's place, the sky's colour, the dark of night and the grey of rain. Falling rain itself is not drawn.
- **While land comes in**, Massif shows how far it is (Receiving the land from Minecraft), with **Cancel**: the game asks the server for no more, and what came stays in the land Massif follows.
- **Live collab** (Off at first): draw on the same land from several Massifs at once. Everyone who wants in turns it on; each stroke then shows in the others' maps, its terrains, covers and layers as drawn, within a second or so. Two people on the same tile both keep their work; on the same 4 × 4 columns, the last one the server received wins. **Undo** and **Redo** in Massif (and in the game) take back and make again your own changes only, where nobody changed them since; turning it off clears the map's undo history. World sync goes off with it. Each change is written into the world by its author, as without it. What goes between players is the land's tiles: not sculpted chunks, caves, structures, graph areas or the map's settings, and only where the other map already has the tile. Each player's Massif should be the same version.
- **Teleport**: with a game linked, right-click a place on Massif's 2D map (with the Pan tool) and pick **Teleport here in the game**: your player goes to the ground there. As /tp, it needs creative or spectator mode, or an admin.

**Settings ▸ Minecraft Sync** in Massif sets the pace: the **update interval** (Immediate by default) and the **update limit** (200 chunks every 5 s by default, or **No limit**, which sends every changed chunk at once and may make the game stutter on large changes). Chunks past the limit wait for their turn; none is lost. The players of the linked game are shown over a connection to it: once it has failed for the time set in **Give up connecting after** (5 minutes by default), it is no longer tried until the game is started again.
- **Admin…**, for admins only: the build log and who may link (see Admins below).
- G again, or **Back to game**, closes the screen; the link stays.

## Commands

The G screen can also be typed in the chat:

| Command | Does |
|---|---|
| `/massif` | opens the screen |
| `/massif mode live`, `preview` | how changes come into the world |
| `/massif apply`, `discard` | the preview |
| `/massif undo`, `redo` | your changes |
| `/massif area`, `whole` | imports the land around you, or the whole world |
| `/massif sync on`, `off` and `events on`, `off` | Sync from the world, Event sync |
| `/massif launch`, `rejoin` | opens Massif; rejoins the world to take its height |
| `/massif color 4fa3ff` | your colour |
| `/massif option open on`, `off` and `option import on`, `off` | the Options |
| `/massif path C:\...\massif.exe` | where Massif is |
| `/massif collab on`, `off` | Live collab |
| `/massif invite <player>`, `<player> viewer` | admins: lets a player in, to edit or to watch, and asks them in their chat to join |
| `/massif invite` | Massif's invite link, when it hosts the map (File ▸ Work Together…) |
| `/massif admin viewer <player>` | lets a player in to watch only |
| `/massif admin` | the admins' screen |
| `/massif admin allow`, `deny`, `default <player>` | who may link |
| `/massif admin newcomers allow`, `deny` | the players not decided for |

The `admin` commands are for admins, as the Admin… screen is: the server checks them.

## On a server

The mod works on a multiplayer server as in singleplayer, once it is installed on the server too (with Fabric API on Fabric) and in each player's game. Each player runs Massif on their own computer:

- **G** asks the server for the land around you. It comes in batches (the status says how many chunks are in), is written into a world of its own in your game's `massif-link` folder, and Massif opens on it.
- What you change in Massif goes to the server, which writes it into the world. Everyone sees it outlined in **your colour**: each player gets one of their own the first time they link, and can change it with the coloured square beside the menu's title.
- **Preview** stays yours alone until you apply it, as in singleplayer.
- **Undo** and **Redo**: while Massif is open, they step Massif's own history, and what comes of it is written as any change. Once Massif is closed, they take back your last change, or write again the last you took back, from the server's log.
- **Massif's eye** is seen by everyone in the same dimension: each player's in their colour and with their name.
- A server's height is its admins' to change: when an admin's map is made taller or lower in Massif, its data pack goes to the server's world, which takes it once the server restarts. A player's map made taller comes in up to the world's height, and the screen says so.

## Joining a server from Massif

A Massif joins a dedicated server with the mod without the game: **File ▸ Work Together…**, type the server's address as you would in Minecraft (`play.example.org`, or `play.example.org:25173`) and **Join**. Massif connects through the server's own port, so a host that gives a single port needs nothing more. Put your Minecraft name in **Your name**.

- **Who you are**: the first time, if your player is online, the server asks them in their chat whether this Massif is theirs; click **[It's me]**. The server then knows your Massif, and you need not be in the game again. Massif proves who it is by signing a new challenge each time with a secret kept in its settings, which it never sends; each server's address gets a key of its own, so a server that changes address asks you to confirm again. The rest of the connection is not encrypted.
- **Getting in**: an operator gets in at once, as an editor. A player the admins allowed gets in as they allowed. Anyone else, and a Massif not confirmed, waits in a queue (16 at most) until an operator or an editor lets them in, as an editor or a viewer, or refuses: in their chat (**[Let in]**, **[As viewer]**, **[Refuse]**), in their own Massif's Work Together window, or with the server's commands below, from the console too. Once let in, a Massif is known and gets in by itself next time.
- **The land**: around your player if they are online, else where they left the game, else around the world's spawn; all of the world (saved chunks, the nearest first, 2,048 blocks a side at most) when Settings ▸ Performance loads the whole map or as far as 1,024 blocks and more, else as far around as the views load. It comes as **G** brings it in the game, and from then on what you change is written into the world, logged and outlined as a player's, and Live collab is on with the others.
- **Leave** in Work Together ends it.

| Server command | What it does |
|---|---|
| `/massif-queue` | who waits, by number |
| `/massif-allow <number or name>`, `... viewer` | lets them in, to edit or to watch |
| `/massif-deny <number or name>` | refuses them |
| `/massif-confirm <code>` | what **[It's me]** runs |

Operators, editors and the console may use the first three. The Massifs a server knows are kept in `massif/journal.json`, each by the hash of its public key; what a joined Massif's land and exports go through is in `massif/remote/<id>`.

## Admins

Operators of the server (level 2 and above), and the host of a singleplayer or LAN world, are its admins: they may always link with Massif, and G shows them **Admin…**:

- **Build log**: every change written from Massif, newest first: when, who (in their colour), how many blocks and chunks of biomes. **Shown: everyone** picks one player at a time. **Undo** takes a change back, **Redo** writes it again. A block comes back only where the world still holds what that change wrote (for a redo, what it replaced), so what others built since stays. The player's Massif no longer matches the world there until they press **New area here**.
- **Players**: everyone who has linked with Massif, in their colour. Each is **Allowed**, **Denied** or **Default**, which follows **Players not decided for** at the top (denied until an admin allows them). An admin is always allowed.

Who may link, the colours and the log are kept in the world's folder, `massif/journal.json`, with what each change replaced and wrote in `massif/log/<id>.nbt`: the last 1,000 changes. The server's own log names each change, undo and choice as it is made.

## Massif's eye

While linked, the game shows where you look in Massif: a ball 13.6 blocks across in your colour under your name, hidden like any mob by the blocks, water and clouds in front of it, its two eyes turned to what Massif looks at, and an arrow to the block under Massif's pointer. On the 2D map, the eye stands above the middle of the view, as high as a camera seeing all of it (up to 320 blocks over the ground), and the outline of what the map shows lies on the land, with lines from the eye to its corners. In a 3D view, or Sculpt 3D, the eye is the view's camera, walking included, with the lines of what it sees. It follows the view the pointer was last over, and glides as you pan, zoom and turn. Past 512 blocks it shows as a dot in your colour under your name, both one size on the screen and through the land. The name keeps one size on the screen, grows and turns yellow under your crosshair, and shows through everything. Massif closed, it is gone after a few seconds.

## The players in Massif

While linked, Massif shows the game's players as they move, live, with no delay. In the 3D views and Sculpt 3D each one stands in the land with their skin and their pose as the game draws them (walking, crouching, swimming, gliding, lying in bed, their arms swinging), their name over them, shortened past 14 letters; on the 2D maps their face stands where they are, their name under it. Only the players in the map's dimension show, those the game sees (on a server, those near enough to be seen), and not the invisible. Their skins come as the game has them. They show over the land, through hills too. In the 3D views, a player more than 32 blocks from the eyes shows as a small, half-seen head instead of their name, so a crowd does not crowd the screen; the pointer over that head brings it back whole, with the name beside it.

## What comes into the world

Only what Massif changed. Massif exports the land as it first read it, then, after each change, only the tiles it changed and a ring around them (wider where objects reach farther), and the game compares them block by block: whatever tool made a change, it comes in exactly, and nothing else is touched, not even what Massif's import and export round off (the same both times). Blocks you placed in the game meanwhile stay, unless Massif changes the same block.

- **Blocks** are written as terrain, without the side effects of a player placing them: no water flowing into lowered ground, no sand falling.
- **Biomes** are written with the blocks, section by section, and the game shows them at once.
- **Water** is not settled as **File ▸ Export to Minecraft…** settles it, so that a change comes in sooner: it comes in as Massif lays it on the map. Export the map to have the water settled.
- **The world's height**: when the map's build limits go past the game's (Massif's height settings), its data pack is put into the world, and the screen offers **Rejoin to take Massif's height**. The world is saved and opened again with the new limits, and what Massif built past the old ones comes in then.

## Limits

- The Overworld, the Nether and the End as the player stands in them.
- A chest, a sign or another block that holds data comes in empty.
- In Preview, chunks the game unloads and loads again (far away and back) show the world's blocks until the next change.
- Biomes are not part of the preview: they come with Apply. A new height is taken by the world in either mode, once rejoined.

## How it works

The game and Massif share a folder, `massif-link` in the game's folder. **G** asks the server (in singleplayer, the game's own) for the chunks around the player, if the player may link; it sends them 32 at a time, as the world holds them, without their light, and the game writes them as region files of a world of their own, `world-<seq>`, with a `level.dat` naming the game's version and its height. The game then writes `request.massiflink` (that world's folder, the dimension, the chunks and the game's version) and opens Massif on it, or a Massif linked already sees the file change. While the land comes in, the game writes `progress.json` (`seq`, `sent`, `total`; four times a second at most, removed once all is in), which Massif follows; its Cancel writes `cancel.json` (`seq`), and the game asks for no more. G or **New area here** asked again while the game still has the land it was sent (`keep`, that request's seq) and at least half of the new area is in it, the land kept no more than four areas, gets only the chunks it lacks and those saved or changed since (the region headers of the area tell), into that land, as Whole world asked again does. For **Whole world**, the server lists the chunks of the dimension's region files with the 33 × 33 around the player, the nearest first, at most 16,384 (`MassifServer.MOST`). Massif imports the area, and from then on, each time it rests after a change, exports the tiles changed since its last send and a ring of tiles around them (one at least, more where objects reach farther), without settling the water, to `sent-<seq>-<n>`, with a `send.json` in it: `seq`, `n`, `sent`, `base`, `chunks`, the boxes of chunks to compare, `[x0, z0, x1, z1]` inclusive (the tiles changed and as far around as their objects reach, 16 blocks at least), and `rebased`, the chunks `[x, z]` synced into the map since the last send, which the game then compares with `base` as met for the first time. Chunks met for the first time are exported as they were imported to `base-<seq>-<n>` (`base` is null when there are none), so there is no whole base to export when linking. A change of the map's settings, blocks, caves, height, levels or graph areas sends everything (`chunks` null: compare the whole area). `sent.json` is a copy of the last `send.json`. The game takes every send in turn, reading one it skipped from its folder's `send.json`, and compares only the boxes it names with the send before (or the base): the sections whose blocks or biomes differ are read, and only the blocks that differ go to the server, in parts of 500,000. The server checks again that the player may link, keeps what lies in the chunks it sent and within the world's height, loads in the background the chunks of the change no player has loaded, then writes it on its thread, a player's changes in order, and logs the change with what each block was and became (`massif/` in the world's folder), for Undo and Redo from the log. The game's Undo and Redo write `history.json` (`seq`, and `back`: the undos less the redos asked), and Massif steps its map's history by the difference; the change then goes to the game as any other. Massif also writes `view.json` as its view moves (ten times a second at most, and every two seconds besides): the eye, the point looked at and the blocks the 2D map shows; the game draws the eye from it, and takes Massif for gone once it is five seconds old. The players go the other way, live: once G was pressed, the game listens on a socket of this computer only, its port in `players.port`, and each frame it draws (each tick, should a mod drawing the world its own way skip the loader's end of the frame) sends every connected Massif a line of JSON, `dimension` and `players`, each with `id`, `name`, `skin`, `at` (where they stand) and `quads`, the faces of their model as the game poses it that frame (its own `LivingEntityRenderer` steps: lying, scale, `setupRotations`, then the model's `setupAnim`), 4 corners each of `x, y, z` in blocks from `at` and `u, v` across the skin. Only the latest frame is sent, so a Massif slow to read misses those between; a frame the same as the last is not sent again. Each skin is written once to `skins/<skin>.png` before the first frame naming it. Massif connects once a second while linked and not connected (see `crates/massif-app/src/game_players.rs`). See `crates/massif-app/src/game_link.rs` and `mod/src/main/java/massif/mod/`.

`gradlew runServer -Pselftest` (in `mod/`) has a server try the mod's server side by itself, on any version and loader. `mod/src/gametest` drives a real client: it writes sends as Massif does and checks Live, Undo, Preview and Apply, then on a dedicated server a player refused, an operator's change logged in their colour, an admin's undo from the log, a player denied, and what is kept in the world. With `MASSIF_CLI` (and `MASSIF_JAR`, the game's jar) set, it also has Massif's command line import the world and export it: exported as it is, it must change nothing, and a desert pyramid placed by Massif must come in. `gradlew runClient` opens this repository's Massif (`target/debug`).
