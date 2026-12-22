# Massif for Minecraft

The mod links your Minecraft world to [Massif](../README.md), the map editor. Press **G** in the game: Massif opens on the land around you, and what you change there (relief, terrains, biomes, structures, water) shows in the game about half a second after each stroke. Nothing to export.

**Minecraft Java 26.1 to 26.4**, with **Fabric** (+ Fabric API), **NeoForge** or **Forge**. Singleplayer and multiplayer.

## Features

- **Live**: each change made in Massif is written into the world and outlined in your colour.
- **Preview**: only you see the changes, until you **Apply** or **Discard** them.
- **Undo / Redo**: the game and Massif share one history.
- **New area here / Whole world**: imports the 33 × 33 chunks around you, or up to 16,384 saved chunks.
- **World sync**: what changes in the game (blocks placed or broken, explosions, other players) comes into Massif.
- **Event sync**: Massif's 3D views follow the world's time of day and weather.
- **Live collab**: several Massifs draw on the same land.
- **Players and camera**: players show in Massif with their skins; in the game, an eye shows where each one looks in Massif.
- **Teleport**: right-click Massif's 2D map ▸ *Teleport here in the game* (creative, spectator or admin).
- **Admin** (servers): who may link, and a build log with undo per change.

Only what Massif changed is written: blocks you placed in the game stay, unless Massif changes the same block.

## Install

You need **the mod** and **the Massif app**, both built from the same branch of this repository.

1. Build the app (Rust, the version pinned in `rust-toolchain.toml`):
   ```bash
   cargo build --release -p massif-app
   ```
2. Build the mod (JDK 25):
   ```bash
   cd mod
   ./gradlew build      # Windows: .\gradlew.bat build
   ```
   The jars are in `mod/versions/<version>-<loader>/build/libs`.
3. Copy the jar for your version and loader into your `mods` folder (with Fabric API on Fabric). For a server, install it **on the server and for each player**.

## First use

1. Open a world and press **G**.
2. The first time, click **▼** beside **Launch Massif**, give the path to `massif.exe` (`target/release/massif.exe`; `Massif.app` on a Mac), then **Save**. The `MASSIF_EXE` environment variable does the same.
3. Choose **New area here**. Massif opens: keep both windows side by side.
4. Sculpt or paint in Massif and the world follows. **G** or **Back to game** closes the screen; the link stays.

Tip: when in doubt, switch to **Mode: Preview** before drawing.

## Keys

| Key | Action |
|---|---|
| **G** | opens the Massif screen |
| unbound | import the area |
| unbound | import the whole world |

Change them in Options ▸ Controls ▸ Key Binds ▸ Massif.

## Commands

| Command | Does |
|---|---|
| `/massif` | opens the screen |
| `/massif mode live` · `preview` | live or preview mode |
| `/massif apply` · `discard` | applies or discards the preview |
| `/massif undo` · `redo` | undoes or redoes your changes |
| `/massif area` · `whole` | imports the land around you, or the whole world |
| `/massif sync on\|off` | World sync |
| `/massif events on\|off` | Event sync |
| `/massif collab on\|off` | Live collab |
| `/massif launch` | opens Massif |
| `/massif rejoin` | rejoins the world to take its new height |
| `/massif color 4fa3ff` | your colour |
| `/massif option open on\|off` | open Massif with the screen |
| `/massif option import on\|off` | import at each opening |
| `/massif path <path>` | where Massif is |
| `/massif invite` | the invite link, when Massif hosts the map (File ▸ Work Together) |

### Admins

Operators (level 2 and above) and the host of a singleplayer or LAN world.

| Command | Does |
|---|---|
| `/massif admin` | the admin screen (build log, players) |
| `/massif admin allow` · `deny` · `default <player>` | who may link |
| `/massif admin viewer <player>` | lets a player in to watch only |
| `/massif admin newcomers allow` · `deny` | the players not decided for |
| `/massif invite <player>` (`editor` or `viewer`) | lets a player in and invites them in their chat |

## Limits

- Chests, signs and other blocks holding data come in empty.
- In Preview, biomes only show after **Apply**.
- Water is not settled as on export: export the map from Massif for that.

Technical details: [Live in Minecraft](../docs/minecraft-link.md).
