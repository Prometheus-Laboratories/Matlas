# Terrain graph nodes

<!-- Written by massif-terrain (format::catalog_markdown); do not edit by hand: `MASSIF_WRITE_DOCS=1 cargo test -p massif-terrain --test format` writes it again. -->

Every type of node a terrain graph of Massif can use, with its inputs, outputs, settings and an example. The JSON Schema of graphs is `terrain-graph.schema.json`, beside this file.

## How a graph is built

- A graph is a JSON object: `{ "format": "massif.terrain-graph", "version": 3, "terrain": { … }, "nodes": { … } }`. Only `nodes` is needed; `terrain` may give the terrain's `size` (blocks a side, the map's own when left out), its `seed`, its `sea_level`, and `sea`: false for a graph without a sea (no water but the Map Output's Water).
- Each node has an id of its own (letters, digits, `_` and `-`), by which the others refer to it and which never changes, and a `type` from this catalogue. `name` is what the editor shows, free to change. Their order does not matter.
- An input names what feeds it: a node's name (its first output), or `name.output` for another of its outputs. An optional input left out stands for what the catalogue says; a required one left out breaks the node, and what follows it.
- Settings left out take their defaults; a number outside a setting's range is brought back into it, with a warning.
- Positions (points, curves) are fractions of the terrain's side, from 0 (west, north) to 1 (east, south). Distances, widths and heights are in blocks, a block being a metre. Heights are absolute: the sea lies at the world's sea level (62 unless the map says otherwise), and Minecraft builds from y −64 to 320. A map of 16k is 16384 blocks a side.
- One `output.map` node, the Map Output, says what the map gets: its Height, and if wanted its Water, Albedo, Terrain, Biome, Temperature, Humidity, Vegetation, Caves, layers and any mask (`mask.<name>`). Each input left empty keeps what the map has, as the catalogue says.
- Sockets have types: height (blocks), mask (0 to 1), colour, vector, terrain and biome. A height and a mask feed each other as they are; a colour feeds a number by its brightness, a number feeds a colour as a grey; a terrain or a biome feeds only its own type.
- A setting marked drivable can follow a field: connect a height or a mask to the input `@<setting>`, and each place takes the value the field has there.
- Simulations (erosion, rainfall, humidity…) work over the whole terrain at the simulations' resolution; finer views of them carry the change they made.
- A seed left out comes from the node's id, so that two nodes never repeat each other; `terrain.seed` changes them all.
- A composite is a node that holds a graph: `massif:<name>` (shipped with Massif, such as `massif:mountain`) or `project:<name>` (defined under the document's `components`, each with its `label`, `inputs`, `outputs`, `exposed` settings and `nodes`; inside, `in.<name>` names its input). Its `params` are the settings it exposes. `"bypass": true` leaves a node out, what it feeds taking its first input.
- `frames` gather nodes under a title and a colour (`#rrggbb`), and nest (`parent`); they never change the terrain.
- `massif-cli terrain validate graph.json` says what is wrong, each mistake with its path (`nodes.hills.params.hieght`) and the name it probably meant. `massif-cli terrain patch` changes a graph a step at a time: `add`, `set`, `link`, `unlink`, `remove`, `rename` (the name shown), `bypass`, `frame`, `unframe`, `group` (nodes into a new composite), `ungroup`, `expose`, `unexpose`, `inside` (steps inside a composite), `port`, `unport`, `output`, `unoutput` (a composite's inputs and outputs), `fork` (a copy of a shipped composite to edit), or a JSON Patch.

## Sockets

| Type | Carries | Feeds |
|---|---|---|
| `height` | Heights of the ground, in blocks. | `height`, `mask`, `color` |
| `mask` | A value from 0 to 1 at each place: where something is, and how much. | `height`, `mask`, `color` |
| `color` | A colour at each place. | `height`, `mask`, `color` |
| `vector` | A direction and its strength at each place: wind, the way water flows. | `vector` |
| `terrain` | A terrain (the block material) at each place. | `terrain` |
| `biome` | A biome of the game at each place. | `biome` |
| `layer` | A painted layer of the world at each place (ground cover, objects, pockets, caves, annotations), and how strongly. | `layer` |
| `points` | Where things stand: points with a turn, a scale, a kind and numbers of their own. | `points` |
| `splines` | Lines through the terrain: roads, rivers, walls, each with a width and a kind. | `splines` |
| `footprints` | The ground things take: rectangles of columns, with the side they face and their entrance. | `footprints` |
| `instances` | What stands there: a pack's building, a structure of the game, an object, each placed and turned. | `instances` |
| `density` | A field over the volume, negative inside matter: caves, arches, overhangs. | `density` |

## Inputs

### Map — `input.map`

The map as it is: its ground, its water, its terrains, biomes and painted layers, read again whenever the map changes. Start from the map you painted or imported: run erosion over it, put rivers in its valleys, colour it from its relief, keep its terrains where a mask says. Water is 1 where water lies over the ground, Level the water's surface. The levels the graph writes itself are left out. Applied to a graph area, it reads the map under the area as it was before the area's first Apply, and Area is the area's own mask: 1 inside, fading to 0 across its border. Layer is the layer named in its setting (a ground cover or an object layer) as a mask. Border is 1 across the area's border, 0 at its outline and where the area is whole: where to carve or roughen the land the area meets.

It reads the map as it is, and follows it when it changes.

Outputs:

- `height` (height) — The ground's height.
- `water` (mask) — 1 where water lies over the ground.
- `level` (height) — The water's surface where there is water, the ground's elsewhere.
- `terrain` (terrain) — The terrain of each column.
- `biome` (biome) — The biome of each column.
- `color` (color) — The terrains' colours.
- `area` (mask) — 1 inside the graph area applied, fading to 0 across its border; 1 everywhere for the whole map.
- `layer` (mask) — Where the layer the setting names is painted, 0 to 1.
- `border` (mask) — 1 across the graph area's border, fading to 0 at its outline and where the area is whole; 0 for the whole map.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `layer` | text | `` |  | The layer the Layer output reads, by its name: a ground cover or an object layer of the map. |

```json
{
  "nodes": {
    "map": { "type": "input.map" },
    "out": { "type": "output.map", "inputs": { "height": "map" } }
  }
}
```

### Heightmap — `input.heightmap`

A heightmap image turned into relief: black at Low, white at High, laid over a rectangle of the terrain. Choose the file (PNG, TIFF, JPEG, BMP, OpenEXR or a square RAW of 16-bit samples; 16-bit greys and EXR floats keep their precision, an EXR's lowest value black and its highest white), then where it lies: X, Z, Width and Depth as shares of the terrain, Rotation, and how its shape fits. Outside it, the relief is Low (or the image repeats when Tile is on); the Mask output says where the image lies, fading over Edge fade, to blend several heightmaps or a heightmap into a generated relief.

It reads the files its settings name, and follows them when they change.

Outputs:

- `height` (height) — The relief the image gives.
- `mask` (mask) — 1 where the image lies, fading at its edges.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `file` | file | — | .png, .tif, .tiff, .jpg, .jpeg, .bmp, .raw, .r16, .exr | The heightmap: an image (16-bit greys keep their precision), an OpenEXR of floats (its lowest value black, its highest white) or a square RAW of 16-bit samples. |
| `low` | number | 40 | -2048 to 4096 blocks | The height black stands for, in blocks. Usually -64 to 320. |
| `high` | number | 200 | -2048 to 4096 blocks | The height white stands for, in blocks. Usually -64 to 320. |
| `x` | number | 0 | -4 to 4 fraction of the terrain's side | Where the image's west edge lies, as a share of the terrain. In fraction of the terrain's side. Usually -0.5 to 1.5. |
| `z` | number | 0 | -4 to 4 fraction of the terrain's side | Where the image's north edge lies, as a share of the terrain. In fraction of the terrain's side. Usually -0.5 to 1.5. |
| `width` | number | 1 | 0.001 to 16 fraction of the terrain's side | How wide the image is, as a share of the terrain. In fraction of the terrain's side. Usually 0.01 to 2. |
| `depth` | number | 1 | 0.001 to 16 fraction of the terrain's side | How deep (north to south) the image is, as a share of the terrain. In fraction of the terrain's side. Usually 0.01 to 2. |
| `rotation` | number | 0 | -180 to 180 degrees | How far the image is turned around its middle, in degrees. |
| `fit` | choice | `stretch` | `stretch`, `contain`, `cover` | How the image's shape meets the rectangle's. `stretch`: The image fills the rectangle, stretched if its shape differs. `contain`: The whole image within the rectangle, its shape kept. `cover`: The rectangle filled, the image's shape kept, its edges cut. |
| `edge` | number | 0 | 0 to 16000 blocks | How far inside its edges the image's mask fades out, in blocks. Usually 0 to 1000. |
| `tile` | boolean | false |  | Repeat the image beyond its rectangle. |
| `invert` | boolean | false |  | Read white as low and black as high. |

```json
{
  "nodes": {
    "heightmap": { "type": "input.heightmap", "params": { "file": "heightmap.png" } },
    "out": { "type": "output.map", "inputs": { "height": "heightmap" } }
  }
}
```

### Image — `input.image`

An image read as a mask (one of its channels, over a range) and as colours: a temperature or rainfall map, a painted mask, a satellite colour map. Choose the file and where it lies, as for a heightmap. Channel picks which of its values becomes the mask, Low and High the values read as 0 and 1 (a temperature map stored from −30 to 45 °C reads with Low −30 and High 45 into a temperature mask). The Colour output gives its colours, for the Map Output's Albedo.

It reads the files its settings name, and follows them when they change.

Outputs:

- `mask` (mask) — The channel read, from 0 to 1.
- `color` (color) — The image's colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `file` | file | — | .png, .tif, .tiff, .jpg, .jpeg, .bmp, .exr | The image: a climate map, a painted mask, a colour map. |
| `channel` | choice | `luminance` | `luminance`, `red`, `green`, `blue`, `alpha` | Which of the image's values makes the mask. `luminance`: The image's brightness. `red`: The red channel. `green`: The green channel. `blue`: The blue channel. `alpha`: The alpha (opacity) channel. |
| `low` | number | 0 | -1000 to 1000 | The value read as 0. Usually 0 to 1. |
| `high` | number | 1 | -1000 to 1000 | The value read as 1. Usually 0 to 1. |
| `invert` | boolean | false |  | Turn the mask over. |
| `x` | number | 0 | -4 to 4 fraction of the terrain's side | Where the image's west edge lies, as a share of the terrain. In fraction of the terrain's side. Usually -0.5 to 1.5. |
| `z` | number | 0 | -4 to 4 fraction of the terrain's side | Where the image's north edge lies, as a share of the terrain. In fraction of the terrain's side. Usually -0.5 to 1.5. |
| `width` | number | 1 | 0.001 to 16 fraction of the terrain's side | How wide the image is, as a share of the terrain. In fraction of the terrain's side. Usually 0.01 to 2. |
| `depth` | number | 1 | 0.001 to 16 fraction of the terrain's side | How deep (north to south) the image is, as a share of the terrain. In fraction of the terrain's side. Usually 0.01 to 2. |
| `rotation` | number | 0 | -180 to 180 degrees | How far the image is turned around its middle, in degrees. |
| `fit` | choice | `stretch` | `stretch`, `contain`, `cover` | How the image's shape meets the rectangle's. `stretch`: The image fills the rectangle, stretched if its shape differs. `contain`: The whole image within the rectangle, its shape kept. `cover`: The rectangle filled, the image's shape kept, its edges cut. |
| `tile` | boolean | false |  | Repeat the image beyond its rectangle. |
| `outside` | number | 0 | 0 to 1 | The mask's value outside the image. |

```json
{
  "nodes": {
    "image": { "type": "input.image", "params": { "file": "heightmap.png" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "image" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Baked — `input.baked`

A result made once and kept in a file: the same relief on every machine, at once, whatever the nodes before it would make now. Right-click a node ▸ Bake to make its result once, at full detail up to 4096 samples a side, and keep it in a file beside the map; a Baked node then stands in for it, fed from that file. Erosion and the other simulations may give slightly different results from one graphics card or processor to another: a baked result is read back as it was written, number for number. Bake again to take a change of the nodes before it.

It reads the files its settings name, and follows them when they change.

Outputs:

- `height` (height) — The baked result.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `file` | file | — | .mbake | The baked result, beside the map. |
| `fallback` | number | 64 | -2048 to 4096 blocks | The height given while the file is missing. In blocks. |

```json
{
  "nodes": {
    "baked": { "type": "input.baked", "params": { "file": "file.mbake" } },
    "out": { "type": "output.map", "inputs": { "height": "baked" } }
  }
}
```

### World file (1.2) — `legacy.file_input`

A world brought in (WorldPainter's .world, Massif's .massif): its surface, its water and its colours. Path is the world's file; Fit stretches it over the terrain, or lays it at its own blocks. Low and High are the heights a height map's black and white stand for (Heightmap reads those better).

A simulation: it works over the whole terrain at the simulations' resolution.

It reads the files its settings name, and follows them when they change.

Outputs:

- `height` (height) — The world's surface.
- `water` (mask) — Where water lies.
- `colour` (color) — The colour of its ground.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `path` | file | — | .world, .massif, .png, .r16, .r32 | The file. |
| `low` | number | 40 | -4096 to 4096 blocks | The height black stands for. In blocks. |
| `high` | number | 220 | -4096 to 4096 blocks | The height white stands for. In blocks. |
| `fit` | boolean | true |  | Stretched over the terrain, or at its own blocks. |

```json
{
  "nodes": {
    "file_input": { "type": "legacy.file_input", "params": { "path": "heightmap.png" } },
    "out": { "type": "output.map", "inputs": { "height": "file_input" } }
  }
}
```

## Primitives

### Constant — `pattern.constant`

The same height everywhere. A flat ground at one height: a start to build on, or a level to combine with another relief.

Outputs:

- `height` (height) — The height, everywhere.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `value` | number | 64 | -2048 to 4096 blocks | The height of the ground everywhere, in blocks. Usually -64 to 320. |

```json
{
  "nodes": {
    "constant": { "type": "pattern.constant" },
    "out": { "type": "output.map", "inputs": { "height": "constant" } }
  }
}
```

### Noise — `noise.fbm`

Fractal noise: relief at every scale, from its largest features down to fine detail. The base of most landscapes. Scale is the size of the largest features; each octave adds detail half as large (lacunarity) and weaker (roughness). Rolling makes hills, Ridged mountain crests, Billowy rounded mounds. Height is how far the lowest and highest points lie apart, Base where the lowest lies.

Outputs:

- `height` (height) — The relief, from Base to Base + Height.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `style` | choice | `fbm` | `fbm`, `ridged`, `billow` | How the octaves add up. `fbm`: Octaves summed: smooth hills and valleys. `ridged`: Octaves folded into sharp crests, with finer ridges branching where the coarser ones are high: mountain ranges. `billow`: Octaves folded the other way: puffy, rounded mounds with creases between them. |
| `scale` | number | 1000 | 2 to 65536 blocks | Blocks across the largest features. Usually 16 to 8000. |
| `height` | number | 200 | 0 to 4096 blocks | How far the lowest and the highest points lie apart, in blocks. Usually 0 to 1000. A field connected to the input `@height` drives it place by place. |
| `base` | number | 40 | -2048 to 4096 blocks | The height of the lowest points, in blocks. Usually -64 to 320. A field connected to the input `@base` drives it place by place. |
| `octaves` | integer | 8 | 1 to 16 | Octaves summed: each adds detail twice as fine. |
| `roughness` | number | 0.5 | 0.05 to 0.95 | How strong each octave is next to the one before: higher, rougher. |
| `lacunarity` | number | 2 | 1.2 to 4 | How much finer each octave is than the one before. |
| `offset_x` | number | 0 | -1000000 to 1000000 blocks | Moves the noise east, in blocks. Usually -10000 to 10000. |
| `offset_z` | number | 0 | -1000000 to 1000000 blocks | Moves the noise south, in blocks. Usually -10000 to 10000. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "fbm": { "type": "noise.fbm" },
    "out": { "type": "output.map", "inputs": { "height": "fbm" } }
  }
}
```

### Eroded noise — `noise.eroded`

Fractal noise whose fine detail fades on slopes and gathers on heights: smooth flanks, branching valleys, the look of an eroded relief without simulating it. Each octave is weakened where the coarser ones slope (after Iñigo Quilez), so slopes stay smooth and detail stays on crests and in hollows. Erosion is how strongly. A quick base for hills and old mountains, or a mask that follows the relief's structure.

Outputs:

- `height` (height) — The relief, from Base to Base + Height.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `scale` | number | 1200 | 2 to 65536 blocks | Blocks across the largest features. Usually 16 to 8000. |
| `height` | number | 120 | 0 to 4096 blocks | How far the lowest and the highest points lie apart, in blocks. Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `base` | number | 62 | -2048 to 4096 blocks | The height of the lowest points, in blocks. Usually -64 to 320. A field connected to the input `@base` drives it place by place. |
| `erosion` | number | 1.5 | 0 to 6 | How strongly slopes smooth the finer octaves. |
| `roughness` | number | 0.5 | 0.05 to 0.95 | How strong each octave is next to the one before. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "eroded": { "type": "noise.eroded" },
    "out": { "type": "output.map", "inputs": { "height": "eroded" } }
  }
}
```

### Cells — `noise.cells`

Cellular (Voronoi) noise: points scattered one per cell, and a value from where a sample lies among them — pits, pillows, ridges along the edges, or a mosaic. Scale is how far apart the points are, Jitter how far they stray from a grid. Distance makes round pits around the points, Edges ridges between cells (dried mud, crazed rock), Cells a mosaic of flat pieces (terraces, fields). Height and Base place the result in blocks; for a mask, 1 and 0.

Outputs:

- `height` (height) — The cells, from Base to Base + Height.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `mode` | choice | `edges` | `f1`, `f2`, `edges`, `cells` | What value a sample takes. `f1`: Distance to the nearest point: round pits around each point, high between them. `f2`: Distance to the second nearest point: soft, pillowy cells. `edges`: How far from the edge between two cells: ridges along the edges (cracks when inverted). `cells`: One value per cell: a mosaic of flat pieces. |
| `scale` | number | 300 | 2 to 65536 blocks | How far apart the points are, in blocks. Usually 8 to 4000. |
| `jitter` | number | 0.9 | 0 to 1 | How far the points stray from a grid. |
| `height` | number | 1 | -4096 to 4096 blocks | How far the lowest and the highest values lie apart (1 for a mask). In blocks. Usually 0 to 200. A field connected to the input `@height` drives it place by place. |
| `base` | number | 0 | -2048 to 4096 blocks | The lowest value (0 for a mask). In blocks. Usually -64 to 320. A field connected to the input `@base` drives it place by place. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "cells": { "type": "noise.cells" },
    "out": { "type": "output.map", "inputs": { "height": "cells" } }
  }
}
```

### Gradient — `pattern.gradient`

A value rising from one point to another, straight or around the first: tilt a relief, fade a mask towards a coast, raise a dome. Place the two ends on the viewer: the value is 0 at the first and 1 at the second (Radial: 0 at the first, 1 at the second's distance from it), shaped by the Profile; Height and Base place it in blocks. Multiply a relief by it to make it fade out, or add it to tilt land towards the sea.

Outputs:

- `value` (mask) — From Base at the first point to Base + Height at the second.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `kind` | choice | `linear` | `linear`, `radial` | Straight, or around the first point. `linear`: From the first point to the second, straight. `radial`: Out from the first point, reaching 1 at the second's distance. |
| `ends` | points | none | up to 2; each `x`, `z` | Where the value is 0, then where it is 1, placed on the viewer. |
| `profile` | profile | `[[0.0,0.0],[1.0,1.0]]` |  | How the value rises from the first point (left) to the second (right). |
| `height` | number | 1 | -4096 to 4096 blocks | The value at the second point, over Base (1 for a mask). In blocks. Usually -200 to 200. |
| `base` | number | 0 | -2048 to 4096 blocks | The value at the first point (0 for a mask). In blocks. Usually -64 to 320. |

```json
{
  "nodes": {
    "gradient": { "type": "pattern.gradient", "params": { "ends": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.value": "gradient" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Shape — `pattern.shape`

A geometric shape as a mask: a disc, a square, a polygon or a star, its edge as soft as wanted. Place its centre on the viewer; Radius is its size, Softness how far its edge fades (0 sharp), Angle turns it. Use it to keep something within an area, to raise a platform, to cut a crater-like hollow.

Outputs:

- `mask` (mask) — 1 inside the shape, 0 outside.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `shape` | choice | `circle` | `circle`, `square`, `polygon`, `star` | The shape. `circle`: A disc. `square`: A square, turned by Angle. `polygon`: A regular polygon of Sides sides. `star`: A star of Sides points. |
| `center` | points | none | up to 1; each `x`, `z` | Where the shape's centre is, placed on the viewer. |
| `radius` | number | 1000 | 1 to 65536 blocks | How far the shape reaches from its centre, in blocks. Usually 10 to 8000. |
| `softness` | number | 200 | 0 to 16000 blocks | How far the edge fades, in blocks. Usually 0 to 2000. |
| `sides` | integer | 6 | 3 to 32 | How many sides (or points) a polygon (or a star) has. |
| `angle` | number | 0 | -180 to 180 degrees | How far the shape is turned, in degrees. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "shape" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "shape": { "type": "pattern.shape", "params": { "center": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } }
  }
}
```

### Rocks (1.2) — `legacy.rocks`

Rocky detail around 0, to add to a relief. Scale is the size of the rocks, Height how high they stand, Sharpness from rounded boulders (0) to sharp crags (1). Add it to a relief with Blend.

A simulation: it works over the whole terrain at the simulations' resolution.

Outputs:

- `out` (height) — The rocks, around 0.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `scale` | number | 90 | 2 to 8000 blocks | The size of the rocks. In blocks. |
| `height` | number | 12 | 0 to 1000 blocks | How high they stand. In blocks. |
| `sharpness` | number | 0.6 | 0 to 1 | From rounded boulders (0) to sharp crags (1). |
| `seed` | integer | 10 | 0 to 4294967295 | Another seed places them otherwise. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "rocks" } },
    "rocks": { "type": "legacy.rocks" }
  }
}
```

## Shapes

### Mountain — `mountain.single@2`

One mountain in the middle of the terrain, a summit with ridges running down its flanks: light, fast, and a base for erosion. Scale is how wide the mountain is at its foot, Height how high its summit rises; Style gives it its character and Bulk how massive it is. It stands in the middle of the terrain and rises from 0: move, turn and copy it with Transform, set several side by side with Combine (Max), and give it its valleys with erosion. Reduce details leaves out the finest relief, for a faster preview or for erosion to make it.

Outputs:

- `height` (height) — The mountain, from 0 at its foot.
- `mask` (mask) — 1 on the mountain, fading to 0 at its foot.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `scale` | number | 2600 | 32 to 65536 blocks | How wide the mountain is at its foot, in blocks. Usually 128 to 8000. |
| `height` | number | 240 | 0 to 4096 blocks | How high its summit rises, in blocks. Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `style` | choice | `basic` | `basic`, `eroded`, `old`, `alpine`, `strata` | The mountain's character. `basic`: A summit with ridges running down from it. `eroded`: Gullies between the ridges, as water would wear them. `old`: Worn down: a rounded top and broad shoulders. `alpine`: Sharp crests and steep faces around a pointed summit. `strata`: Laid in beds of rock: ledges along its flanks. |
| `bulk` | choice | `medium` | `low`, `medium`, `high` | How massive it is, from a slender peak to a broad massif. `low`: A slender peak: the flanks fall away from the summit. `medium`: Between the two. `high`: A massive mountain: high all the way to its edges. |
| `reduce_details` | boolean | false |  | Leaves out the finest relief: faster, and smoother for erosion to work on. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "single" } },
    "single": { "type": "mountain.single@2" }
  }
}
```

### Alpine mountains — `mountain.alpine`

Young, sharp mountains: pyramidal summits, knife-edge ridges and deep valleys, like the Alps or the Himalaya. Mountains over an area: summits about Peak spacing apart joined by ridges, valleys between them, and the relief of Detail size on their slopes. Connect a mask to Area to say where they stand (a painted area, a coastline's land), or let Coverage spread them. Height is the summits' height over Base; the Profile shapes the massif from its edges to its heart. Run erosion after them for valleys carved by water.

Inputs:

- `area` (mask, optional) — Where the mountains stand, from 0 to 1 (where Coverage says, when unconnected).

Outputs:

- `height` (height) — The mountains over Base.
- `mask` (mask) — 1 on the mountains, fading to 0 at their feet.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `height` | number | 220 | 0 to 4096 blocks | How high the summits rise over Base, in blocks (a Minecraft world stops at 320 unless a data pack raises it). Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground at the mountains' feet, in blocks (0 to add them to another relief). Usually -64 to 320. |
| `peak_spacing` | number | 500 | 64 to 16000 blocks | How far apart the summits stand, in blocks. Usually 200 to 4000. |
| `coverage` | number | 0.55 | 0 to 1 | How much of the terrain the mountains cover when Area is unconnected. |
| `profile` | profile | `[[0.0,0.0],[0.3,0.08],[0.65,0.5],[1.0,1.0]]` |  | The shape of the flanks, from the foot (left) to the crest (right). |
| `sharpness` | number | 0.8 | 0 to 1 | 0 gives rounded crests and smooth valleys, 1 knife-edge arêtes. |
| `roughness` | number | 0.55 | 0 to 1 | How much small relief the slopes carry. |
| `detail` | number | 160 | 16 to 8000 blocks | The size of the largest relief on the slopes (ridges, gullies), in blocks. Usually 32 to 2000. |
| `warp` | number | 0.35 | 0 to 1 | How far the mountains' lines wander from straight. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "alpine": { "type": "mountain.alpine" },
    "out": { "type": "output.map", "inputs": { "height": "alpine" } }
  }
}
```

### Rounded mountains — `mountain.rounded`

Old, worn mountains: rounded summits, broad shoulders and gentle valleys, like the Appalachians or the Vosges. Mountains over an area: summits about Peak spacing apart joined by ridges, valleys between them, and the relief of Detail size on their slopes. Connect a mask to Area to say where they stand (a painted area, a coastline's land), or let Coverage spread them. Height is the summits' height over Base; the Profile shapes the massif from its edges to its heart. Run erosion after them for valleys carved by water.

Inputs:

- `area` (mask, optional) — Where the mountains stand, from 0 to 1 (where Coverage says, when unconnected).

Outputs:

- `height` (height) — The mountains over Base.
- `mask` (mask) — 1 on the mountains, fading to 0 at their feet.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `height` | number | 120 | 0 to 4096 blocks | How high the summits rise over Base, in blocks (a Minecraft world stops at 320 unless a data pack raises it). Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground at the mountains' feet, in blocks (0 to add them to another relief). Usually -64 to 320. |
| `peak_spacing` | number | 800 | 64 to 16000 blocks | How far apart the summits stand, in blocks. Usually 200 to 6000. |
| `coverage` | number | 0.6 | 0 to 1 | How much of the terrain the mountains cover when Area is unconnected. |
| `profile` | profile | `[[0.0,0.0],[0.3,0.3],[0.7,0.82],[1.0,1.0]]` |  | The shape of the flanks, from the foot (left) to the crest (right). |
| `sharpness` | number | 0.12 | 0 to 1 | 0 gives rounded crests and smooth valleys, 1 knife-edge arêtes. |
| `roughness` | number | 0.4 | 0 to 1 | How much small relief the slopes carry. |
| `detail` | number | 260 | 16 to 8000 blocks | The size of the largest relief on the slopes (ridges, gullies), in blocks. Usually 32 to 2000. |
| `warp` | number | 0.35 | 0 to 1 | How far the mountains' lines wander from straight. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "rounded" } },
    "rounded": { "type": "mountain.rounded" }
  }
}
```

### Mountain range — `mountain.full_range`

A whole range of mountains filling the terrain: ridges and summits, gullies down every flank, rugged at every scale as if already worn a little. Scale is the size of the main ridges, Height how high the summits rise; Style gives the range its character and Bulk how much of it stands high. Edges eases the relief down before the terrain's edges (Fall off) or runs it on to them (Walls). It rises from 0: raise it with Add or set it beside other shapes with Combine (Max), and run erosion after it for rivers.

Outputs:

- `height` (height) — The range, from 0 at its feet.
- `mask` (mask) — 1 on the mountains, fading to 0 at their feet.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `scale` | number | 600 | 64 to 65536 blocks | The size of the main ridges, in blocks: larger for fewer, broader mountains. Usually 150 to 6000. |
| `height` | number | 200 | 0 to 4096 blocks | How high the summits rise, in blocks. Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `style` | choice | `basic` | `basic`, `eroded`, `stratified`, `alpine` | The range's character. `basic`: Ridges and summits with gullies down their flanks. `eroded`: Worn by water: deep gullies and valleys between the ridges. `stratified`: Laid in beds of rock: ledges and cliffs along the flanks. `alpine`: Young and sharp: knife-edge crests, horns and steep faces. |
| `bulk` | choice | `medium` | `low`, `medium`, `high` | How much of the range stands high, from separate summits to a massive block. `low`: Separate summits over broad valleys. `medium`: Between the two. `high`: A massive range, high almost everywhere. |
| `edges` | choice | `falloff` | `falloff`, `walls` | Whether the relief eases down before the terrain's edges or runs on to them. `falloff`: The relief eases down before the terrain's edges, as a range seen whole. `walls`: The relief runs on to the edges, cut there as by a wall: for a piece of a larger land. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "full_range": { "type": "mountain.full_range" },
    "out": { "type": "output.map", "inputs": { "height": "full_range" } }
  }
}
```

### Drawn range — `mountain.range@2`

A range of mountains along a line drawn on the terrain: a crest of summits and saddles, with side ridges running down to its feet. Draw the Spine on the viewer: the crest follows it, summits about Peak spacing apart with saddles between (Saddles: how deep), and side ridges (Spurs) run down the flanks every Spur spacing, valleys between them. Width is the range's width from foot to foot; each point of the spine can make it higher or wider there. Asymmetry makes one side steeper (positive: the left of the way the spine runs). Edges can ease the relief down before the terrain's edges. Combine with a coastline or a plain with Max, or Add with Base 0.

Outputs:

- `height` (height) — The range over Base.
- `mask` (mask) — 1 on the mountains, fading to 0 at their feet.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `spine` | curve | none | each `x`, `z`, `height`, `width` | The line the crest follows, drawn on the viewer; each point can make the range higher or wider there. |
| `height` | number | 230 | 0 to 4096 blocks | How high the summits rise over Base, in blocks (a Minecraft world stops at 320 unless a data pack raises it). Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground at the mountains' feet, in blocks (0 to add them to another relief). Usually -64 to 320. |
| `width` | number | 1800 | 64 to 32000 blocks | How wide the range is from foot to foot, in blocks. Usually 300 to 10000. |
| `profile` | profile | `[[0.0,0.0],[0.25,0.14],[0.6,0.62],[1.0,1.0]]` |  | The shape of the flanks, from the foot (left) to the crest (right). |
| `peak_spacing` | number | 450 | 32 to 16000 blocks | How far apart the summits stand along the crest, in blocks. Usually 100 to 4000. |
| `saddles` | number | 0.45 | 0 to 1 | How deep the crest dips between summits. |
| `spurs` | number | 0.6 | 0 to 1 | How strongly side ridges run down the flanks, valleys between them. |
| `spur_spacing` | number | 260 | 32 to 8000 blocks | How far apart the side ridges are, in blocks. Usually 100 to 2000. |
| `asymmetry` | number | 0 | -1 to 1 | Makes one flank wider and gentler, the other steeper: positive widens the left of the way the spine runs. |
| `sharpness` | number | 0.75 | 0 to 1 | 0 gives rounded crests and smooth valleys, 1 knife-edge arêtes. |
| `roughness` | number | 0.5 | 0 to 1 | How much small relief the slopes carry. |
| `detail` | number | 150 | 16 to 8000 blocks | The size of the largest relief on the slopes (ridges, gullies), in blocks. Usually 32 to 2000. |
| `warp` | number | 0.35 | 0 to 1 | How far the mountains' lines wander from straight. |
| `edges` | choice | `walls` | `falloff`, `walls` | Whether the relief eases down before the terrain's edges or runs on to them. `falloff`: The relief eases down before the terrain's edges, as a range seen whole. `walls`: The relief runs on to the edges, cut there as by a wall: for a piece of a larger land. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "range" } },
    "range": { "type": "mountain.range@2", "params": { "spine": [{ "x": 0.2, "z": 0.55 }, { "x": 0.5, "z": 0.45 }, { "x": 0.8, "z": 0.5 }] } }
  }
}
```

### Peaks — `mountain.peaks@2`

Summits placed by hand, each with its height and reach: horns with ridges (arêtes) running down from the top. Place the peaks on the viewer; each has its own height and radius. Arêtes is how many main ridges run down from each summit (3 or 4 for a horn like the Matterhorn), Arête strength how deep the faces between them are cut. Where peaks meet, the higher one wins, with a saddle between. Add them to a range or a massif for the mountain everyone must recognise.

Outputs:

- `height` (height) — The peaks over Base.
- `mask` (mask) — 1 on the mountains, fading to 0 at their feet.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `peaks` | points | none | up to 64; each `x`, `z`, `height`, `radius` | The summits, placed on the viewer, each with its height and radius. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground at the mountains' feet, in blocks (0 to add them to another relief). Usually -64 to 320. |
| `profile` | profile | `[[0.0,0.0],[0.25,0.14],[0.6,0.62],[1.0,1.0]]` |  | The shape of the flanks, from the foot (left) to the crest (right). |
| `aretes` | integer | 4 | 2 to 8 | How many main ridges run down from each summit. |
| `arete_strength` | number | 0.7 | 0 to 1 | How deep the faces between the ridges are hollowed: 0 a round cone, 1 sharp ridges over deep cirques. |
| `sharpness` | number | 0.8 | 0 to 1 | 0 gives rounded crests and smooth valleys, 1 knife-edge arêtes. |
| `roughness` | number | 0.5 | 0 to 1 | How much small relief the slopes carry. |
| `detail` | number | 120 | 16 to 8000 blocks | The size of the largest relief on the slopes (ridges, gullies), in blocks. Usually 32 to 2000. |
| `warp` | number | 0.35 | 0 to 1 | How far the mountains' lines wander from straight. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "peaks" } },
    "peaks": { "type": "mountain.peaks@2", "params": { "peaks": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } }
  }
}
```

### Volcano — `mountain.volcano@4`

Volcanoes placed by hand, worn as real ones are: ravines and gullies down their flanks, lava flows standing over them, a crater with a broken rim, smaller cones on their sides. With none placed, one volcano stands in the middle of the terrain: Size sets how wide its foot is (at 1 it spans the terrain) and Height how high its summit rises over Ground level, the plain around it. Place volcanoes on the viewer for more, each with its own height and radius, Size scaling their radii. The kind sets its profile. Crater is the crater's width as a share of the radius, Crater depth how far below the rim its floor lies; Breach how deeply its rim is broken on one side. Gullies is how deeply ravines cut the flanks and Gully count how many run down each volcano; Lava flows how many young flows stand over them; Cones the smaller vents on the flanks; Erosion wears the flanks further. Lake fills the crater with water, its surface out of Water. On an island, take the Max with the sea floor.

Outputs:

- `height` (height) — The volcanoes over Base.
- `mask` (mask) — 1 on the landform, 0 around it.
- `water` (height) — The crater lake's surface where Lake fills it, in blocks; well under the ground elsewhere.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `volcanoes` | points | none | up to 16; each `x`, `z`, `height`, `radius` | The volcanoes, placed on the viewer, each with its height and radius. |
| `kind` | choice | `strato` | `strato`, `shield`, `cinder` | The kind of volcano: its profile and its crater. `strato`: Steep and concave, a small crater at the top, ravines down its flanks: Fuji, Mayon, Etna. `shield`: Broad and gentle, its top a wide dome with a pit, lava flows down its sides: Mauna Loa. `cinder`: A small, straight-sided cone with a deep crater. |
| `size` | number | 0.8 | 0.05 to 4 | How wide the volcano's foot is when none is placed: at 1 it spans the whole terrain. Placed volcanoes: their radius times this. Usually 0.1 to 1.5. |
| `height` | number | 180 | 0 to 4096 blocks | How high the summit rises over the ground around it when none is placed. In blocks. Usually 0 to 1024. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the plain the volcano stands on: it raises or lowers the whole volcano (0 to add it to another relief). In blocks. Usually -64 to 320. |
| `crater` | number | 0.1 | 0 to 0.6 | How wide the crater is, as a share of the radius. |
| `crater_depth` | number | 30 | 0 to 1024 blocks | How far below the rim the crater's floor lies. In blocks. Usually 0 to 200. |
| `breach` | number | 0 | 0 to 1 | How deeply the crater's rim is broken on one side, a ravine running down from the gap. |
| `gullies` | number | 0.6 | 0 to 1 | How deeply ravines and gullies cut the flanks. |
| `gully_count` | integer | 18 | 3 to 96 | How many ravines run down each volcano; finer gullies branch between them. |
| `flows` | integer | 0 | 0 to 16 | How many young lava flows stand over the flanks of each volcano. |
| `erosion` | number | 0 | 0 to 1 | How worn the flanks are: deeper gullies and sharper ridges between them. |
| `lake` | number | 0 | 0 to 1024 blocks | How deep the water stands over the crater's floor (0: dry); its surface comes out of Water, for the Map's Water. In blocks. Usually 0 to 120. |
| `cones` | integer | 0 | 0 to 16 | How many smaller cones stand on each volcano's flanks. |
| `roughness` | number | 0.4 | 0 to 1 | How much small relief it carries. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "volcano" } },
    "volcano": { "type": "mountain.volcano@4", "params": { "volcanoes": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } }
  }
}
```

### Mesas and buttes — `plateau.mesa@2`

Flat-topped tablelands cut by cliffs: mesas, buttes standing alone, stepped walls of rock layers, talus at their feet. Coverage is the share of the ground left high, Scale the size of the mesas: small ones stand alone as buttes. Cliff is how sheer their walls are, Layers how many steps the rock beds make in them, Talus how far the scree spreads at their feet. Dissection cuts canyons into the tablelands. Connect a mask to Area to say where they rise.

Inputs:

- `area` (mask, optional) — Where the tablelands rise, from 0 to 1 (Coverage spreads them when unconnected).

Outputs:

- `height` (height) — The tablelands over Base.
- `mask` (mask) — 1 on the landform, 0 around it.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `height` | number | 60 | 0 to 2048 blocks | How high the tops stand over Base. In blocks. Usually 0 to 164. A field connected to the input `@height` drives it place by place. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground around it, in blocks (0 to add it to another relief). Usually -64 to 320. |
| `scale` | number | 900 | 32 to 32000 blocks | The size of the mesas. In blocks. Usually 100 to 4000. |
| `coverage` | number | 0.45 | 0 to 1 | The share of the ground left high. |
| `cliff` | number | 0.85 | 0 to 1 | How sheer the walls are. |
| `layers` | integer | 3 | 0 to 16 | How many steps the rock beds make in the walls. |
| `talus` | number | 0.5 | 0 to 1 | How far scree spreads at the feet of the walls, easing down into the ground. |
| `dissection` | number | 0.35 | 0 to 1 | How much canyons cut into the tablelands. |
| `roughness` | number | 0.4 | 0 to 1 | How much small relief it carries. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "mesa": { "type": "plateau.mesa@2" },
    "out": { "type": "output.map", "inputs": { "height": "mesa" } }
  }
}
```

### Canyon — `valley.canyon@4`

A canyon cut into the relief: along a line drawn on the terrain, or a network of them winding across it, with a flat floor and stepped walls. Draw the Path on the viewer for one canyon (each point can make it deeper or wider there). Left empty, Layout makes a network of canyons, Scale apart, winding across the terrain with side canyons (Branches), or one canyon whose course the seed sets. Width is the canyon's width at the rim, Floor the share of it that is flat bottom, Steps how many ledges the rock beds make in its walls, Top relief how much the tops between the canyons roll. Feed it a plateau (a Mesas node, a Constant) through Height.

Inputs:

- `height` (height, optional) — The relief to cut into (a ground at Base when unconnected).

Outputs:

- `height` (height) — The relief with the canyon cut into it.
- `mask` (mask) — 1 in the canyon's floor, fading up its walls.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `path` | curve | none | each `x`, `z`, `depth`, `width` | The canyon's course, drawn on the viewer; when not drawn, as Layout says. |
| `layout` | choice | `network` | `network`, `course` | With no Path drawn: a network of canyons, or one whose course the seed sets. `network`: Canyons winding across the whole terrain, Scale apart, with side canyons. `course`: One canyon winding across the terrain, its course and the sides it runs between set by the seed. |
| `depth` | number | 55 | 0 to 2048 blocks | How deep the canyon is, in blocks. Usually 0 to 200. A field connected to the input `@depth` drives it place by place. |
| `width` | number | 260 | 4 to 16000 blocks | How wide the canyon is at its rim, in blocks. Usually 10 to 2000. |
| `floor` | number | 0.22 | 0 to 0.95 | The share of the width that is flat floor. |
| `steps` | integer | 3 | 0 to 16 | How many ledges the walls make. |
| `relief` | number | 0.1 | 0 to 1 | How much the tops between the canyons roll, in low swells and lumps, as a share of Depth: 0 leaves them as Height gives them. |
| `meander` | number | 0.4 | 0 to 1 | How much the canyon winds. |
| `scale` | number | 1600 | 64 to 32000 blocks | How far apart the canyons of a network are, in blocks. Usually 200 to 8000. |
| `branches` | number | 0.4 | 0 to 1 | How many side canyons a network has. |
| `tilt` | number | 0 | -2048 to 2048 blocks | How much higher the ground stands at the end of the canyon's course than at its start, in blocks: negative for a river running towards the end. With no course, nothing. Usually -200 to 200. |
| `base` | number | 140 | -2048 to 4096 blocks | The height of the ground cut into when Height is unconnected, in blocks. Usually -64 to 320. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "canyon": { "type": "valley.canyon@4", "params": { "path": [{ "x": 0.2, "z": 0.55 }, { "x": 0.5, "z": 0.45 }, { "x": 0.8, "z": 0.5 }] } },
    "out": { "type": "output.map", "inputs": { "height": "canyon" } }
  }
}
```

### Glacial valley — `valley.glacial`

A U-shaped valley a glacier carved, along a line drawn on the terrain: a wide flat floor gently descending between steep walls. Draw the Path on the viewer (each point can make it wider there). Floor height is the height of its flat floor where the path starts, Drop how much lower it lies at the end; Width is the valley's width from rim to rim, Floor the share of it that is flat, Steepness how sheer its walls are. Cut it into mountains through Height for a valley like Yosemite or Lauterbrunnen; a floor under the sea level makes a fjord.

Inputs:

- `height` (height, optional) — The relief to cut into (a ground at Base when unconnected).

Outputs:

- `height` (height) — The relief with the valley carved.
- `mask` (mask) — 1 on the valley's floor, fading up its walls.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `path` | curve | none | each `x`, `z`, `width` | The valley's course, drawn on the viewer. |
| `floor_height` | number | 75 | -2048 to 4096 blocks | The height of the valley's flat floor where the path starts, in blocks. Usually -64 to 320. A field connected to the input `@floor_height` drives it place by place. |
| `drop` | number | 20 | -2048 to 2048 blocks | How much lower the floor lies at the path's end than at its start, in blocks. Usually -50 to 150. |
| `width` | number | 700 | 16 to 16000 blocks | How wide the valley is from rim to rim, in blocks. Usually 50 to 4000. |
| `floor` | number | 0.35 | 0 to 0.95 | The share of the width that is flat floor. |
| `steepness` | number | 0.75 | 0 to 1 | How sheer the walls are. |
| `meander` | number | 0.2 | 0 to 1 | How much the valley winds. |
| `base` | number | 140 | -2048 to 4096 blocks | The height of the ground cut into when Height is unconnected, in blocks. Usually -64 to 320. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "glacial": { "type": "valley.glacial", "params": { "path": [{ "x": 0.2, "z": 0.55 }, { "x": 0.5, "z": 0.45 }, { "x": 0.8, "z": 0.5 }] } },
    "out": { "type": "output.map", "inputs": { "height": "glacial" } }
  }
}
```

### Fault — `fault.scarp@2`

A fault along a line drawn on the terrain: the ground on one side lifted, a scarp between the two. Draw the fault's line on the viewer. Throw is how much higher the left side (of the way the line runs) stands; a negative throw lifts the right side. Width is the scarp's width, Ragged how broken its face is. Feed it the relief to break through Height.

Inputs:

- `height` (height, optional) — The relief to cut into (a ground at Base when unconnected).

Outputs:

- `height` (height) — The relief with the fault.
- `mask` (mask) — 1 on the scarp's face.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `path` | curve | none | each `x`, `z` | The fault's line, drawn on the viewer. |
| `throw` | number | 60 | -1024 to 1024 blocks | How much higher the left side stands, in blocks (negative: the right side). Usually -100 to 100. A field connected to the input `@throw` drives it place by place. |
| `width` | number | 60 | 1 to 4000 blocks | How wide the scarp is, in blocks. Usually 2 to 300. |
| `ragged` | number | 0.5 | 0 to 1 | How broken the scarp's face and line are. |
| `base` | number | 140 | -2048 to 4096 blocks | The height of the ground cut into when Height is unconnected, in blocks. Usually -64 to 320. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "scarp" } },
    "scarp": { "type": "fault.scarp@2", "params": { "path": [{ "x": 0.2, "z": 0.55 }, { "x": 0.5, "z": 0.45 }, { "x": 0.8, "z": 0.5 }] } }
  }
}
```

### Dunes — `land.dunes@3`

Sand shaped by the wind: transverse crests, linear ridges, crescent barchans or star dunes, with ripples over them. Direction is where the wind blows to (0 east, 90 south); Wavelength how far apart the crests are; Height how tall they stand. Irregularity breaks and bends the crests. Connect a mask to Sand to say where there is sand (the dunes fade where there is less). Ripples add the wind's small waves where the samples are fine enough to hold them.

Inputs:

- `sand` (mask, optional) — Where there is sand, from 0 to 1 (everywhere when unconnected).

Outputs:

- `height` (height) — The dunes over Base.
- `mask` (mask) — 1 on the landform, 0 around it.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `kind` | choice | `transverse` | `transverse`, `linear`, `barchan`, `star` | The kind of dunes. `transverse`: Long crests across the wind, a gentle slope up and a steep one down: sand seas. `linear`: Long ridges along the wind (seifs), sharp crests between corridors. `barchan`: Crescents scattered on hard ground, their horns pointing downwind. `star`: Pyramids of sand with arms in three directions, where the wind turns. |
| `direction` | number | 20 | -180 to 180 degrees | Where the wind blows to, in degrees from east (90: south). |
| `wavelength` | number | 64 | 8 to 8000 blocks | How far apart the crests are, in blocks. Usually 12 to 400. |
| `height` | number | 8 | 0 to 512 blocks | How tall the dunes stand, in blocks. Usually 0 to 30. A field connected to the input `@height` drives it place by place. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground around it, in blocks (0 to add it to another relief). Usually -64 to 320. |
| `irregularity` | number | 0.5 | 0 to 1 | How much the crests bend, break and vary. |
| `ripples` | number | 0.3 | 0 to 1 | How strong the wind's small waves are. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "dunes": { "type": "land.dunes@3" },
    "out": { "type": "output.map", "inputs": { "height": "dunes" } }
  }
}
```

### Karst — `land.karst`

Limestone dissolved by water: steep towers on a plain, crowded cones around hollows, or a plain pitted with sinkholes. Spacing is how far apart the towers, cones or sinkholes are, Height how tall the towers (or deep the sinkholes) are. Steepness makes the towers' walls sheer. Coverage is the share of places that hold one. Put it over a coastline for a drowned karst like Ha Long Bay.

Outputs:

- `height` (height) — The karst over Base.
- `mask` (mask) — 1 on the landform, 0 around it.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `kind` | choice | `towers` | `towers`, `cockpit`, `sinkholes` | The kind of karst. `towers`: Steep pillars of limestone rising from a plain: Guilin, Ha Long Bay. `cockpit`: Crowded conical hills around star-shaped hollows: Jamaica's Cockpit Country. `sinkholes`: A plain pitted with round hollows where the rock dissolved beneath. |
| `spacing` | number | 160 | 8 to 8000 blocks | How far apart the towers, cones or sinkholes are, in blocks. Usually 30 to 1000. |
| `height` | number | 70 | 0 to 1024 blocks | How tall the towers are (how deep the sinkholes), in blocks. Usually 0 to 200. A field connected to the input `@height` drives it place by place. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground around it, in blocks (0 to add it to another relief). Usually -64 to 320. |
| `steepness` | number | 0.85 | 0 to 1 | How sheer the towers' walls are. |
| `coverage` | number | 0.6 | 0 to 1 | The share of places holding a tower, a cone or a sinkhole. |
| `roughness` | number | 0.4 | 0 to 1 | How much small relief it carries. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "karst": { "type": "land.karst" },
    "out": { "type": "output.map", "inputs": { "height": "karst" } }
  }
}
```

### Craters — `crater.field`

Impact craters: a bowl with a raised rim and its ejecta, a central peak in the large ones; placed by hand or scattered, many small and few large. Place craters on the viewer (each with its radius and depth) or let Count scatter them, from Smallest to Largest. Connect a relief to Height to dig them into it; otherwise they lie on a ground at Base. Large craters (over Peak size) get a central peak and a flat floor.

Inputs:

- `height` (height, optional) — The relief to dig them into (a ground at Base when unconnected).

Outputs:

- `height` (height) — The relief with its craters.
- `mask` (mask) — 1 on the landform, 0 around it.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `craters` | points | none | up to 64; each `x`, `z`, `radius`, `depth` | Craters placed by hand, each with its radius and depth. |
| `count` | integer | 30 | 0 to 2000 | How many craters are scattered. |
| `smallest` | number | 20 | 4 to 8000 blocks | The radius of the smallest scattered craters, in blocks. Usually 4 to 400. |
| `largest` | number | 400 | 4 to 16000 blocks | The radius of the largest scattered craters, in blocks. Usually 20 to 3000. |
| `depth_ratio` | number | 0.18 | 0 to 1 | How deep the scattered craters are, as a share of their radius. |
| `rim` | number | 0.35 | 0 to 1 | How high the rim stands, as a share of the depth. |
| `peak_size` | number | 250 | 8 to 16000 blocks | Craters wider than this get a central peak and a flat floor, in blocks. |
| `base` | number | 70 | -2048 to 4096 blocks | The height of the ground around it, in blocks (0 to add it to another relief). Usually -64 to 320. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "field": { "type": "crater.field", "params": { "craters": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } },
    "out": { "type": "output.map", "inputs": { "height": "field" } }
  }
}
```

### Island — `coast.island`

An island rising from the sea: a ragged coast, a beach, a shallow shelf around it, land rising inland. Place its centre on the viewer. Radius is its size, Height how high its middle rises over the sea, Coast roughness how ragged the shore is. Shelf and Depth shape the sea around it. Put mountains on it with Max (or Add with their Base at 0) through its Land mask.

Outputs:

- `height` (height) — The island and the sea floor around it.
- `land` (mask) — 1 on land, 0 at sea, soft across the shore.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `center` | points | none | up to 1; each `x`, `z` | Where the island's middle is, placed on the viewer. |
| `radius` | number | 1400 | 16 to 32000 blocks | How far the island reaches from its middle, in blocks. Usually 100 to 8000. |
| `height` | number | 70 | 0 to 4096 blocks | How high the island's middle rises over the sea, in blocks. Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `elongation` | number | 0.3 | 0 to 0.9 | How much longer than wide the island is. |
| `angle` | number | 30 | -180 to 180 degrees | Which way its length runs, in degrees from east. |
| `profile` | profile | `[[0.0,0.0],[0.35,0.18],[0.75,0.7],[1.0,1.0]]` |  | The shape of the land from the shore (left) to the middle (right). |
| `beach` | number | 40 | 0 to 2000 blocks | How wide the low, flat shore is, in blocks. Usually 0 to 300. |
| `shelf` | number | 400 | 0 to 16000 blocks | How far the shallow sea reaches from the shore, in blocks. Usually 0 to 3000. |
| `depth` | number | 40 | 0 to 1024 blocks | How deep the sea is at the shelf's edge, in blocks (it keeps sinking beyond). Usually 0 to 200. |
| `roughness` | number | 0.5 | 0 to 1 | How ragged the coastline is: capes and bays, small and large. |
| `outline_scale` | number | 600 | 16 to 16000 blocks | The size of the largest capes and bays, in blocks. Usually 50 to 4000. |
| `hills` | number | 0.35 | 0 to 1 | How much rolling relief the land carries. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "island": { "type": "coast.island", "params": { "center": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } },
    "out": { "type": "output.map", "inputs": { "height": "island" } }
  }
}
```

### Archipelago — `coast.archipelago`

A scatter of islands in the sea, many small and a few large, over the terrain or along a line. Count islands are scattered over the terrain, or along the Chain when one is drawn (an arc of islands), their sizes between Smallest and Largest (most of them small). Place islands by hand as Islands to set each one yourself; they come in addition. Shelf and Depth shape the sea around them, so that close islands share their shallows.

Outputs:

- `height` (height) — The islands and the sea floor around them.
- `land` (mask) — 1 on land, 0 at sea, soft across the shore.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `count` | integer | 14 | 0 to 400 | How many islands are scattered. |
| `smallest` | number | 70 | 16 to 16000 blocks | The radius of the smallest islands, in blocks. Usually 32 to 2000. |
| `largest` | number | 700 | 16 to 32000 blocks | The radius of the largest islands, in blocks. Usually 100 to 6000. |
| `height` | number | 60 | 0 to 4096 blocks | How high the largest islands rise over the sea, in blocks (smaller ones less). Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `chain` | curve | none | each `x`, `z` | A line the islands gather along (an arc of islands); over the whole terrain when not drawn. |
| `spread` | number | 1500 | 0 to 32000 blocks | How far islands stray from the Chain, in blocks. Usually 0 to 6000. |
| `islands` | points | none | up to 128; each `x`, `z`, `radius`, `height` | Islands placed by hand, in addition to the scattered ones. |
| `profile` | profile | `[[0.0,0.0],[0.35,0.18],[0.75,0.7],[1.0,1.0]]` |  | The shape of the land from the shore (left) to the middle (right). |
| `beach` | number | 40 | 0 to 2000 blocks | How wide the low, flat shore is, in blocks. Usually 0 to 300. |
| `shelf` | number | 400 | 0 to 16000 blocks | How far the shallow sea reaches from the shore, in blocks. Usually 0 to 3000. |
| `depth` | number | 40 | 0 to 1024 blocks | How deep the sea is at the shelf's edge, in blocks (it keeps sinking beyond). Usually 0 to 200. |
| `roughness` | number | 0.5 | 0 to 1 | How ragged the coastline is: capes and bays, small and large. |
| `hills` | number | 0.35 | 0 to 1 | How much rolling relief the land carries. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "archipelago": { "type": "coast.archipelago", "params": { "chain": [{ "x": 0.2, "z": 0.55 }, { "x": 0.5, "z": 0.45 }, { "x": 0.8, "z": 0.5 }], "islands": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } },
    "out": { "type": "output.map", "inputs": { "height": "archipelago" } }
  }
}
```

### Coastline — `coast.coastline`

Land and sea across the terrain: continents and seas, a ragged coast with capes and bays, beaches, a shelf, fjords if wanted. Land is the share of the terrain above the sea, Scale the size of the landmasses. Draw an Outline to say where the coast runs (a closed line: land inside), or connect a mask to Shape (an imported or painted land map); otherwise noise decides. Inland is how far the land takes to rise to Height. Fjords cut long, deep inlets into the coast. The Land output is the mask to put mountains, forests and beaches through.

Inputs:

- `shape` (mask, optional) — Where the land is, from 0 to 1 (noise or the Outline decide, when unconnected).

Outputs:

- `height` (height) — The land and the sea floor.
- `land` (mask) — 1 on land, 0 at sea, soft across the shore.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `land` | number | 0.5 | 0 to 1 | The share of the terrain that is land, when noise decides. |
| `scale` | number | 5000 | 64 to 65536 blocks | The size of the landmasses, in blocks. Usually 500 to 20000. |
| `height` | number | 80 | 0 to 4096 blocks | How high the land rises inland, in blocks over the sea. Usually 0 to 600. A field connected to the input `@height` drives it place by place. |
| `inland` | number | 1500 | 16 to 32000 blocks | How far from the shore the land reaches its height, in blocks. Usually 100 to 8000. |
| `outline` | area | none | each `x`, `z` | The coast, drawn on the viewer as a closed line: land inside. |
| `profile` | profile | `[[0.0,0.0],[0.35,0.18],[0.75,0.7],[1.0,1.0]]` |  | The shape of the land from the shore (left) to Inland (right). |
| `beach` | number | 40 | 0 to 2000 blocks | How wide the low, flat shore is, in blocks. Usually 0 to 300. |
| `shelf` | number | 400 | 0 to 16000 blocks | How far the shallow sea reaches from the shore, in blocks. Usually 0 to 3000. |
| `depth` | number | 40 | 0 to 1024 blocks | How deep the sea is at the shelf's edge, in blocks (it keeps sinking beyond). Usually 0 to 200. |
| `fjords` | number | 0 | 0 to 1 | How many long, deep inlets are cut into the coast. |
| `fjord_size` | number | 350 | 16 to 8000 blocks | How wide apart the fjords run, in blocks. Usually 50 to 2000. |
| `roughness` | number | 0.5 | 0 to 1 | How ragged the coastline is: capes and bays, small and large. |
| `hills` | number | 0.35 | 0 to 1 | How much rolling relief the land carries. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "coastline": { "type": "coast.coastline", "params": { "outline": [{ "x": 0.5, "z": 0.25 }, { "x": 0.74, "z": 0.42 }, { "x": 0.65, "z": 0.7 }, { "x": 0.35, "z": 0.7 }, { "x": 0.26, "z": 0.42 }] } },
    "out": { "type": "output.map", "inputs": { "height": "coastline" } }
  }
}
```

### Floating islands (1.2) — `legacy.floating_islands`

Islands of rock floating in the air: a rolling top on sheer sides, over an underside hanging down to a point. Altitude is the height of their middles and Spread how much it varies; Size the radius of the largest; Coverage how many of the places one could float have one; Depth how far the underside hangs, as a multiple of the radius. Top and Bottom feed a layer of the Map Output.

A simulation: it works over the whole terrain at the simulations' resolution.

Outputs:

- `top` (height) — The islands' top (the bottom where there is none).
- `bottom` (height) — Their underside.
- `islands` (mask) — Where they are.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `altitude` | number | 230 | -64 to 4096 blocks | The height of their middles. In blocks. |
| `spread` | number | 25 | 0 to 1000 blocks | How much their altitude varies. In blocks. |
| `size` | number | 70 | 4 to 4000 blocks | The radius of the largest. In blocks. |
| `coverage` | number | 0.5 | 0 to 1 | How many of the places one could float have one. |
| `depth` | number | 1.3 | 0 to 10 | How far the underside hangs, as a multiple of the radius. |
| `seed` | integer | 11 | 0 to 4294967295 | Another seed places them otherwise. |

```json
{
  "nodes": {
    "floating_islands": { "type": "legacy.floating_islands" },
    "out": { "type": "output.map", "inputs": { "height": "floating_islands" } }
  }
}
```

### Tectonic plates (1.2) — `legacy.tectonic`

Relief from tectonic plates: continents and oceans, mountains where plates collide, rifts where they pull apart. Plates are 1.2's plates, as JSON. Relief is the height of the highest ranges, Width how wide the belts along the boundaries are, Roughness how much the boundaries wind, Sea the sea level the oceans lie under.

A simulation: it works over the whole terrain at the simulations' resolution.

Outputs:

- `height` (height) — The relief.
- `ranges` (mask) — Where plates collide.
- `faults` (mask) — Where they pull apart.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `plates` | text | `[]` |  | The plates, as 1.2 wrote them (JSON). |
| `relief` | number | 170 | 0 to 4096 blocks | The height of the highest ranges. In blocks. |
| `width` | number | 260 | 1 to 20000 blocks | How wide the belts along the boundaries are. In blocks. |
| `roughness` | number | 0.6 | 0 to 1 | How much the boundaries wind. |
| `sea` | number | 63 | -64 to 320 blocks | The sea level the oceans lie under. In blocks. |
| `seed` | integer | 7 | 0 to 4294967295 | Another seed varies the boundaries. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "tectonic" } },
    "tectonic": { "type": "legacy.tectonic" }
  }
}
```

## Adjust

### Levels — `adjust.levels`

Maps one range of heights onto another, along a curve. What lies between In low and In high is spread between Out low and Out high; what lies outside is held at the ends. Gamma bends the way between them: above 1 lifts the low ground (rounded tops, wide valleys), below 1 flattens it (plains below sharp peaks). Works on masks too, with values from 0 to 1.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `in_low` | number | 0 | -4096 to 4096 blocks | The height taken as the bottom of the range. In blocks. Usually -64 to 512. |
| `in_high` | number | 256 | -4096 to 4096 blocks | The height taken as the top of the range. In blocks. Usually -64 to 512. |
| `out_low` | number | 0 | -4096 to 4096 blocks | Where the bottom of the range goes. In blocks. Usually -64 to 512. |
| `out_high` | number | 256 | -4096 to 4096 blocks | Where the top of the range goes. In blocks. Usually -64 to 512. |
| `gamma` | number | 1 | 0.05 to 20 | Above 1 lifts the middle of the range, below 1 lowers it. Usually 0.2 to 5. |

```json
{
  "nodes": {
    "levels": { "type": "adjust.levels", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "levels" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Curve — `adjust.curve`

Reshapes a relief along a curve drawn from its low to its high values: flatten the valleys, sharpen the peaks, lift a plateau. The values from In low to In high go through the Curve (left: In low, right: In high; bottom: Out low, top: Out high). A curve sagging under the diagonal flattens the low ground and steepens the summits; one bulging over it rounds the tops and lifts the plains. Works on masks too, with values from 0 to 1.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `curve` | profile | `[[0.0,0.0],[0.5,0.35],[1.0,1.0]]` |  | How the values are reshaped, from In low (left) to In high (right). |
| `in_low` | number | 62 | -4096 to 4096 blocks | The value at the curve's left. In blocks. Usually -64 to 320. |
| `in_high` | number | 300 | -4096 to 4096 blocks | The value at the curve's right. In blocks. Usually -64 to 320. |
| `out_low` | number | 62 | -4096 to 4096 blocks | What the curve's bottom stands for. In blocks. Usually -64 to 320. |
| `out_high` | number | 300 | -4096 to 4096 blocks | What the curve's top stands for. In blocks. Usually -64 to 320. |
| `range` | choice | `given` | `given`, `own` | Whether the curve goes from In low to In high, or over the input's own range (its ends then stand for the input's lowest and highest points). `given`: Between the heights set. `own`: From the input's lowest point to its highest, measured over the whole terrain. |

```json
{
  "nodes": {
    "curve": { "type": "adjust.curve", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "curve" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Terraces — `adjust.terrace`

Steps cut into a relief between two heights: flat ledges joined by risers, as rock beds or rice terraces make them. Steps is how many ledges there are between Low and High; Sharpness how abrupt the risers are (0 a gentle ramp, 1 a wall). Outside Low and High the relief is left as it is.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `steps` | integer | 8 | 1 to 256 | How many ledges between Low and High. |
| `sharpness` | number | 0.7 | 0 to 1 | How abrupt the risers are. |
| `low` | number | 62 | -4096 to 4096 blocks | Where the steps begin, in blocks. Usually -64 to 320. |
| `high` | number | 300 | -4096 to 4096 blocks | Where they end, in blocks. Usually -64 to 320. |
| `strength` | number | 1 | 0 to 1 | How much the steps replace the slope: 0 leaves the relief as it is. |
| `range` | choice | `given` | `given`, `own` | Whether the steps go from Low to High, or from the input's lowest point to its highest. `given`: Between the heights set. `own`: From the input's lowest point to its highest, measured over the whole terrain. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "terrace" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "terrace": { "type": "adjust.terrace", "inputs": { "in": "relief" } }
  }
}
```

### Strata — `adjust.stratify`

Layers of rock of uneven thickness cut into a relief: ledges on the slopes, as sedimentary rock weathers. Layers is how many beds the relief's range is cut into, of thicknesses that vary; Strength how flat their ledges are; Tilt leans the beds across the terrain, from west to east. Works over the input's own range.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `layers` | integer | 14 | 1 to 200 | How many beds the range is cut into. |
| `strength` | number | 0.7 | 0 to 1 | How flat their ledges are. |
| `tilt` | number | 6 | -60 to 60 degrees | How much the beds lean, from west to east. In degrees. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "stratify" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "stratify": { "type": "adjust.stratify", "inputs": { "in": "relief" } }
  }
}
```

### Clamp — `adjust.clamp`

A relief held between two heights: nothing under Min, nothing over Max. Cuts the tops off at Max (flat plateaus, a mesa's cap) and fills the bottoms up to Min (a sea floor, a valley's flat).

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `min` | number | -64 | -4096 to 4096 blocks | The lowest the relief goes, in blocks. Usually -64 to 320. |
| `max` | number | 320 | -4096 to 4096 blocks | The highest it goes, in blocks. Usually -64 to 320. |

```json
{
  "nodes": {
    "clamp": { "type": "adjust.clamp", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "clamp" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Fold — `adjust.fold`

Mirrors what rises over a level back down: ridges folded into crests and troughs. Everything above Level is reflected under it, as if the relief were folded there: a smooth hill becomes a ring of ridges, noise becomes sharp crests. Strength mixes the fold with the relief as it was.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `level` | number | 120 | -4096 to 4096 blocks | Where the relief is folded, in blocks. Usually -64 to 320. |
| `strength` | number | 1 | 0 to 1 | How much of the fold is taken. |

```json
{
  "nodes": {
    "fold": { "type": "adjust.fold", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "fold" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Invert — `adjust.invert`

Turns a relief upside down within its own range: its highest point where its lowest was. Valleys become ridges and peaks become pits, between the same lowest and highest heights, measured over the whole terrain. For a mask, Invert in Masks is 1 − the mask.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

```json
{
  "nodes": {
    "invert": { "type": "adjust.invert", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "invert" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Normalize — `adjust.normalize`

Stretches a relief so that its lowest point lies at Low and its highest at High. Measures the whole relief, then maps its lowest and highest points to Low and High: a relief of any range becomes one of known heights, or a mask from 0 to 1. Heights are measured at the simulation's resolution, so the finest peaks may touch the ends a little early; they are held there.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `low` | number | 0 | -4096 to 4096 blocks | Where the lowest point goes (0 for a mask). In blocks. Usually -64 to 512. |
| `high` | number | 1 | -4096 to 4096 blocks | Where the highest point goes (1 for a mask). In blocks. Usually -64 to 512. |

```json
{
  "nodes": {
    "normalize": { "type": "adjust.normalize", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "normalize" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Blur — `adjust.blur`

Smooths a relief: the detail smaller than Radius goes, the larger shapes stay. A Gaussian blur Radius blocks wide. Wide blurs are made at a coarser level of detail and brought back sharp, so that a blur of a thousand blocks costs as little as one of ten. Use it to soften noise before using it as a mask, to round off terraces, or to make broad uplifts from detailed shapes.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `radius` | number | 32 | 0 to 8192 blocks | How far the smoothing reaches, in blocks. Usually 1 to 512. |

```json
{
  "nodes": {
    "blur": { "type": "adjust.blur", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "blur" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Sharpen — `adjust.sharpen`

Brings out a relief's detail: what stands above its surroundings rises, what lies below sinks. The relief minus its blur over Radius, times Amount, is added back: crests and gullies about Radius wide stand out more. Large amounts make a relief look carved.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `radius` | number | 24 | 1 to 1024 blocks | The size of the detail brought out, in blocks. Usually 2 to 256. |
| `amount` | number | 0.8 | 0 to 8 | How much it is brought out. Usually 0 to 3. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "sharpen" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "sharpen": { "type": "adjust.sharpen", "inputs": { "in": "relief" } }
  }
}
```

### Warp — `adjust.warp`

Pushes a relief around by a noise: straight lines wander, round shapes twist, everything looks less made. Each place takes the height found up to Amount blocks away, in a direction that changes smoothly over Scale. Small amounts take the regularity off shapes; large ones swirl them like rock under pressure.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `amount` | number | 60 | 0 to 4096 blocks | How far the relief is pushed, in blocks. Usually 0 to 600. |
| `scale` | number | 400 | 4 to 65536 blocks | The size of the pushes, in blocks. Usually 32 to 4000. |
| `octaves` | integer | 3 | 1 to 8 | How much finer turns the pushes have. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "warp" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "warp": { "type": "adjust.warp", "inputs": { "in": "relief" } }
  }
}
```

### Transform — `adjust.transform@2`

Moves, turns, scales and deforms a relief over the terrain, at full detail. Scale above 1 enlarges the relief around the terrain's middle, Stretch makes it wider east to west than north to south; Rotate turns it, in degrees clockwise; Centre puts its middle on a place of the map, and Offset moves it on, as fractions of the terrain. Deform pushes it around by a smooth noise of Deform size, so that a shape made once looks less made. Place one Mountain, Volcano or Crater, then Transform copies of it and Combine them.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `offset_x` | number | 0 | -1 to 1 fraction of the terrain's side | How far it is moved east, as a fraction of the terrain. |
| `offset_z` | number | 0 | -1 to 1 fraction of the terrain's side | How far it is moved south, as a fraction of the terrain. |
| `centre` | position | {"x":0.5,"z":0.5} | `x` west to east, `z` north to south, each 0 to 1 | Where the relief's middle is put on the map, before Offset moves it on. |
| `rotate` | number | 0 | -360 to 360 degrees | How far it is turned, clockwise. In degrees. |
| `scale` | number | 1 | 0.05 to 20 | How much larger the relief is drawn. Usually 0.25 to 4. |
| `stretch` | number | 1 | 0.1 to 10 | How much wider east to west than north to south, before it is turned. Usually 0.25 to 4. |
| `deform` | number | 0 | 0 to 2048 blocks | How far the relief is pushed around, in blocks. Usually 0 to 400. |
| `deform_size` | number | 600 | 16 to 65536 blocks | The size of the pushes, in blocks. Usually 64 to 4000. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "transform" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "transform": { "type": "adjust.transform@2", "inputs": { "in": "relief" } }
  }
}
```

### Swirl — `adjust.swirl`

Twists a relief around a point, most at the middle, not at all at Radius. Angle is how far the middle turns, in degrees; Radius how far the twist reaches, as a fraction of the terrain; X and Z where its middle is. Worked over the whole terrain at the simulations' resolution.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief (or mask) to adjust.

Outputs:

- `out` (height) — The relief adjusted.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `angle` | number | 120 | -1080 to 1080 degrees | How far the middle turns. In degrees. |
| `radius` | number | 0.5 | 0.01 to 2 fraction of the terrain's side | How far the twist reaches, as a fraction of the terrain. |
| `x` | number | 0.5 | -1 to 2 fraction of the terrain's side | Where its middle is, west to east. In fraction of the terrain's side. |
| `z` | number | 0.5 | -1 to 2 fraction of the terrain's side | Where its middle is, north to south. In fraction of the terrain's side. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "swirl" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "swirl": { "type": "adjust.swirl", "inputs": { "in": "relief" } }
  }
}
```

### Overhang (1.2) — `legacy.overhang`

Rims jutting out from the top of cliffs over the void below: a slab of rock, as its top and bottom. Reach is how far the rims jut out, Thickness how thick they are where they leave the cliff, Drop the smallest drop that makes a cliff, Variation how unevenly they jut out along it. Top and Bottom feed a layer of the Map Output.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief it works on.

Outputs:

- `top` (height) — The rims' top (the bottom where there is none).
- `bottom` (height) — Their underside.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `reach` | number | 10 | 0 to 200 blocks | How far the rims jut out. In blocks. |
| `thickness` | number | 8 | 1 to 200 blocks | How thick a rim is where it leaves the cliff. In blocks. |
| `drop` | number | 24 | 1 to 400 blocks | The smallest drop that makes a cliff. In blocks. |
| `variation` | number | 0.6 | 0 to 1 | How unevenly the rims jut out along the cliffs. |
| `seed` | integer | 12 | 0 to 4294967295 | Another seed varies them otherwise. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "overhang" } },
    "overhang": { "type": "legacy.overhang", "inputs": { "in": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

## Simulate

### Erosion — `erosion.stream@6`

Rivers cut valleys that branch up into every slope, leaving sharp ridges between them; the slopes creep and slide, and what the water carries settles on valley floors and in fans at their feet. The erosion that makes mountains look like mountains, worked out coarse to fine over the whole terrain, the large valleys winding as rivers do: water gathers into rivers that cut their beds by stream power (the more water and the steeper, the deeper), carry what they cut and lay it down where they slow, while the slopes between them creep and slide back to the talus angle. Use it after shapes and noise: Duration is how long the land has eroded, Downcutting how much the rivers cut down rather than wear the land broad, Erosion scale the size of the smallest valleys, Sediment removal how much of what is cut leaves the terrain rather than filling the valleys, Rock softness how easily the rock gives. Hardness keeps some rock standing; Rainfall gives more water where it falls. The Flow, Wear and Deposition masks colour rivers, gullies and alluvium.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief to erode.
- `hardness` (mask, optional) — Rock that resists: 1 wears twenty times slower than 0. Left empty: soft rock everywhere.
- `rainfall` (mask, optional) — How much rain falls where: a rainfall map, a rain shadow. Left empty: the same rain everywhere.

Outputs:

- `height` (height) — The relief eroded.
- `flow` (mask) — Where water runs: 1 in the largest rivers, fading up the smallest rills.
- `wear` (mask) — Where the water wore the ground away, the most where it cut the most: river beds, gullies.
- `deposition` (mask) — Where what was worn away came to rest: fans, valley floors, deltas.
- `sediment` (mask) — How much sediment the water still carries at the end (not where it settled: that is Deposition): muddy rivers, gravel beds.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `duration` | number | 3 | 0 to 20 | How long the land has eroded: longer, valleys cut deeper and reaching further up into the land. Usually 0 to 8. |
| `downcutting` | number | 0.35 | 0 to 1 | How much the large rivers cut down rather than the slopes wear back: high, deep narrow valleys and sharp ridges; low, broad valleys and rounded hills. |
| `scale` | number | 32 | 4 to 4096 blocks | How wide the smallest valleys and rivers are: under it the ground only creeps and slides. Wider also works coarser, and quicker. In blocks. Usually 4 to 512. |
| `removal` | number | 0.9 | 0 to 1 | How much of what the rivers cut leaves the terrain: 0 fills the valley floors and spreads fans; 1 carries it all out. |
| `softness` | number | 0.75 | 0 to 1 | How easily the rock gives to the water and creeps. |
| `caprock` | number | 0.5 | 0 to 1 | How hard flat ground standing over the land around it is: the tops of mesas, buttes and plateaus stay flat while their rims are cut back into gullies and spurs. 0: as soft as the rest. |
| `base` | number | -64 | -64 to 512 blocks | The height under which the water has left: nothing is cut below it (the sea, when higher). In blocks. |
| `talus` | number | 35 | 10 to 80 degrees | The steepest the slopes stand: lower, wider valleys and rounder ridges. In degrees. |
| `steps` | integer | 24 | 4 to 400 | Steps at each level of the simulation: more, a finer result, slower. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "stream" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "stream": { "type": "erosion.stream@6", "inputs": { "height": "relief" } }
  }
}
```

### Micro erosion — `erosion.micro@3`

Fine rills and gullies cut down every slope, side by side and branching, their debris laid at the slopes' feet: the last texture of an eroded relief. Gives an eroded relief its fine texture: on every slope the rain gathers into rills a few blocks apart that run straight down, join and cut gullies, while what they wear away settles where the slope eases. It leaves the large valleys as they are, so use it after Erosion (or on any relief already shaped). Scale is how far apart the gullies are; Strength how deep they cut; Debris how much of what they cut stays at the slopes' feet rather than going down the rivers. Hardness keeps some rock smooth; Mask says where it acts.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief to texture, already eroded.
- `hardness` (mask, optional) — Rock that resists: 1 wears twenty times slower than 0. Left empty: soft rock everywhere.
- `mask` (mask, optional) — Where the gullies are cut: 0 nowhere. Left empty: everywhere.

Outputs:

- `height` (height) — The relief with its gullies.
- `flow` (mask) — Where water runs: 1 in the largest rivers, fading up the smallest rills.
- `wear` (mask) — Where the rills and gullies cut, the most in the deepest.
- `deposition` (mask) — Where what they cut came to rest: debris at the feet of slopes, in hollows.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `strength` | number | 1 | 0 to 10 | How deep the gullies cut. Usually 0 to 3. |
| `scale` | number | 16 | 2 to 256 blocks | How far apart the gullies run, and how wide the smallest is: under twice the simulation's sample it is that. In blocks. Usually 4 to 64. |
| `debris` | number | 0.5 | 0 to 1 | How much of what the gullies cut settles at the slopes' feet: 0 carries it all away. |
| `talus` | number | 50 | 10 to 80 degrees | The steepest the gullies' walls stand: lower, broader and softer gullies. In degrees. |
| `steps` | integer | 12 | 1 to 100 | Steps of the simulation: more, gullies more joined and branching, slower. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "micro": { "type": "erosion.micro@3", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "micro" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Rock slide — `erosion.rockslide@3`

Steep faces shed rock down their chutes, left bare and sharp above aprons and cones of scree at the angle of repose. What frost and gravity do to mountains: slopes steeper than Cliff angle are bare rock that sheds, more down the hollows of the faces (chutes) than off their ribs. The rock falls while the ground is steeper than the talus angle, then gathers at the faces' feet into aprons and cones standing at that angle, burying the foot of the cliffs. Amount is how much rock the faces shed, in blocks of retreat; Reach how far the scree may spread. Use it after Erosion and Micro erosion; colour the Scree and Rock masks as gravel and stone.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief whose faces shed.
- `hardness` (mask, optional) — Rock that holds: 1 sheds nothing. Left empty: the same rock everywhere.

Outputs:

- `height` (height) — The relief, its faces worn back over their scree.
- `scree` (mask) — Where the scree lies, by how deep (a half at a block and a half).
- `rock` (mask) — The bare faces steeper than Cliff angle.
- `wear` (mask) — Where the faces shed the most rock: their chutes.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `amount` | number | 6 | 0 to 200 blocks | How much rock the steepest faces shed, in blocks they wear back. Usually 0 to 32. |
| `angle` | number | 40 | 15 to 85 degrees | Slopes steeper than this are bare rock that sheds. In degrees. |
| `talus` | number | 32 | 10 to 80 degrees | The angle of repose the scree stands at: lower, wider aprons. In degrees. |
| `chutes` | number | 0.6 | 0 to 1 | How much more the hollows of the faces shed than their ribs: higher, deeper chutes between sharper ribs. |
| `removal` | number | 0.8 | 0 to 1 | How much of the rock that falls into a river or stream it carries away: 0 leaves cones in the valleys' beds. |
| `reach` | number | 160 | 8 to 2048 blocks | How far the scree may spread from the faces: further, slower. In blocks. Usually 32 to 512. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "rockslide" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "rockslide": { "type": "erosion.rockslide@3", "inputs": { "height": "relief" } }
  }
}
```

### Glacial valleys — `ice.valleys@2`

The valleys that drained enough ice are scoured into U-shaped troughs: broad floors, steep walls, truncated spurs and side valleys left hanging. Turns the V-shaped valleys rivers cut into the troughs glaciers leave, at once rather than by simulating the ice (Glaciers does that, slowly): every valley draining at least Smallest glacier is lowered Depth blocks for the largest, less for the smaller, even below the lowest ground there was (fjords deepen with it), and widened to a U around its axis, Width blocks across for the largest, narrowing toward its head. Where troughs meet the lowest wins, so spurs between them are cut off, side valleys hang over the main one and floors run even, through hollows and below the sea as fjords. Snow line keeps the ice to the high valleys; Snow, if wired, says where ice gathers. Use it after Erosion, before Micro erosion and Rock slide.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief whose valleys the ice scours, already eroded by rivers.
- `snow` (mask, optional) — Where snow gathers into ice: valleys drain more ice from more of it. Left empty: the same snow everywhere.

Outputs:

- `height` (height) — The relief, its valleys scoured into troughs.
- `ice` (mask) — Where the ice scoured, the most on the troughs' floors (not the ice itself: a Glaciers node's Ice).
- `wear` (mask) — Where the water wore the ground away, the most where it cut the most: river beds, gullies.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `depth` | number | 40 | 0 to 1000 blocks | How deep the largest trough is scoured below the river's bed; smaller ones less, left hanging. In blocks. Usually 0 to 160. |
| `width` | number | 160 | 8 to 8192 blocks | How wide the largest trough's floor is; smaller ones narrower. In blocks. Usually 16 to 1000. |
| `smallest` | number | 400 | 8 to 8192 blocks | The side of the least land that must drain to a valley for ice to fill it: higher, fewer troughs, only the large valleys. In blocks. Usually 64 to 2048. |
| `shape` | number | 0.5 | 0 to 1 | 0 rounded troughs; 1 flat floors meeting their walls sharply. |
| `walls` | number | 40 | 10 to 80 degrees | How steep the troughs' walls rise from their floors. In degrees. |
| `ela` | number | -64 | -64 to 2000 blocks | Valleys below it hold less and less ice: -64, every valley. In blocks. Usually -64 to 320. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "valleys" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "valleys": { "type": "ice.valleys@2", "inputs": { "height": "relief" } }
  }
}
```

### Particle erosion — `erosion.particle`

Raindrops run down the slopes, wearing gullies and rills where they speed up and laying soil where they slow down. The fine detail of erosion: each drop of rain runs downhill, picks up soil where it gathers speed and drops it where it slows, in hollows and at the feet of slopes. Use it after Stream erosion, or on its own on hills and cliffs, for gullies, rills, scree fans and soft valley floors. More Rain cuts deeper; Capacity is how much a drop carries; Radius how wide it wears.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief to erode.
- `hardness` (mask, optional) — Rock that resists: 1 wears twenty times slower than 0. Left empty: soft rock everywhere.
- `rainfall` (mask, optional) — How much rain falls where: a rainfall map, a rain shadow. Left empty: the same rain everywhere.

Outputs:

- `height` (height) — The relief eroded.
- `flow` (mask) — Where water runs: 1 in the largest rivers, fading up the smallest rills.
- `wear` (mask) — Where the water wore the ground away, the most where it cut the most: river beds, gullies.
- `deposition` (mask) — Where what was worn away came to rest: fans, valley floors, deltas.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `rain` | number | 1 | 0.05 to 16 | Raindrops for each sample of the simulation: more, deeper gullies, slower. Usually 0.1 to 4. |
| `erosion` | number | 0.3 | 0 to 1 | How fast a drop picks up soil where it can carry more. |
| `deposition` | number | 0.3 | 0 to 1 | How fast a drop lays down what it carries beyond what it can. |
| `capacity` | number | 4 | 0 to 32 | How much soil a fast drop on a steep slope can carry. Usually 0.5 to 16. |
| `evaporation` | number | 0.02 | 0 to 0.5 | How much of its water a drop loses at each step: higher, shorter gullies. |
| `radius` | number | 6 | 1 to 64 blocks | How wide a drop wears the ground around it. In blocks. |
| `inertia` | number | 0.05 | 0 to 0.95 | How much a drop keeps its way rather than turning downhill: higher, straighter and longer gullies. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "particle" } },
    "particle": { "type": "erosion.particle", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Thermal erosion — `erosion.thermal`

Loose rock slides down slopes steeper than its angle of repose, and gathers at their feet as scree. Wears cliffs back and fills the feet of slopes with talus, the way frost and gravity do: what is steeper than Talus angle sheds material to the lower neighbours until it is stable. More iterations go further towards that angle; Strength is how much moves at each; Hardness keeps cliffs of hard rock standing while soft beds crumble. The Scree output is where material came to rest: scree, gravel, rubble.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief to wear.
- `hardness` (mask, optional) — Rock that holds: 1 never crumbles, 0 crumbles as Strength says. Left empty: the same rock everywhere.

Outputs:

- `height` (height) — The relief worn.
- `scree` (mask) — Where loose rock came to rest, by how much (1 for 2 blocks and more).

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `angle` | number | 35 | 5 to 80 degrees | The steepest slope loose material holds on. In degrees. |
| `iterations` | integer | 50 | 1 to 1000 | How many times material slides: more, closer to the talus angle. |
| `strength` | number | 0.5 | 0.01 to 1 | How much of what is too steep moves at each iteration. |
| `strata` | number | 0 | 0 to 128 blocks | The thickness of the beds of rock: hard beds stand as cliffs while the soft ones between crumble back into benches, a staircase of terraces. 0: one rock throughout. In blocks. Usually 0 to 32. |
| `strata_hardness` | number | 0.85 | 0 to 1 | How much the hard beds resist: 1 never crumbles. |
| `strata_share` | number | 0.4 | 0.05 to 0.95 | How much of each pair of beds is hard rock: more, taller cliffs and narrower benches. |
| `strata_warp` | number | 0.3 | 0 to 2 | How far the beds wave up and down across the land, in beds. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "thermal" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "thermal": { "type": "erosion.thermal", "inputs": { "height": "relief" } }
  }
}
```

### Sediment — `sediment.deposit`

Loose rock and soil shed by steep slopes run down with the water and settle where it slows: fans at the feet of mountains, filled valleys and basins, deltas at the sea. Lays down what the mountains shed, without cutting anything: the steep slopes of Source give Amount blocks of material over the run, the water carries it down its ways and drops it where they flatten, spreading alluvial fans at the mouths of valleys, flat floors in the valleys and basins, and deltas where rivers meet the sea. Use it after Stream erosion, or on any range, to soften its feet into the plains.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief that sheds and gathers.
- `source` (mask, optional) — Where loose material comes from (still only from its steep slopes). Left empty: every steep slope.

Outputs:

- `height` (height) — The relief with its sediment laid down.
- `deposition` (mask) — Where what was worn away came to rest: fans, valley floors, deltas.
- `wear` (mask) — Where the material came from.
- `sediment` (mask) — How much sediment the water still carries at the end (not where it settled: that is Deposition): muddy rivers, gravel beds.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `amount` | number | 6 | 0 to 200 blocks | Blocks of material the steepest slopes shed over the run. Usually 0 to 40. |
| `deposition` | number | 0.7 | 0 to 1 | How readily the water drops what it carries: higher, shorter and steeper fans; lower, material carried far down the valleys and into the sea. |
| `iterations` | integer | 150 | 10 to 2000 | Steps at each level of the simulation: more, fans spreading further. |
| `creep` | number | 0.05 | 0 to 1 | How much the loose ground creeps and smooths. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "deposit": { "type": "sediment.deposit", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "deposit" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Glaciers — `ice.glacier`

Ice gathers above the snow line, flows down the valleys and scours them into U-shapes, with cirques at their heads, fjords below the sea and moraines at their ends. Snow above the equilibrium line (ELA) turns to ice, which flows downhill and melts below the line. Where it slides it wears its bed: V-shaped river valleys become broad U-shaped troughs, their heads armchair cirques, side valleys left hanging, and valleys the ice carried below the sea become fjords. Moraines are laid along its edges and where it ends. Lower the line or raise Accumulation for larger glaciers; Strength is how deep they cut.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief the ice covers.
- `snow` (mask, optional) — Where snow falls (a snow or rainfall map): 0 no ice grows. Left empty: the same snow everywhere.

Outputs:

- `height` (height) — The relief scoured by the ice, its moraines laid.
- `ice` (mask) — Where the ice lies at the end, by how thick (1 for 30 blocks and more).
- `wear` (mask) — Where the water wore the ground away, the most where it cut the most: river beds, gullies.
- `deposition` (mask) — Where the ice laid its moraines, along its edges and where it ends.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `ela` | number | 170 | -64 to 320 blocks | The equilibrium line: above it snow gathers into ice, below it the ice melts. In blocks. Usually 60 to 300. |
| `accumulation` | number | 1 | 0 to 10 | How fast ice gathers above the line, and melts below: higher, thicker glaciers reaching further down. Usually 0 to 4. |
| `strength` | number | 1 | 0 to 10 | How deep the ice scours its bed. Usually 0 to 4. |
| `iterations` | integer | 800 | 10 to 10000 | Steps of the simulation: more, an older ice age, deeper troughs. |
| `moraines` | number | 3 | 0 to 32 blocks | How high the ridges of rubble along the ice's edges stand. In blocks. |
| `flow` | number | 1 | 0 to 10 | How readily the ice flows and slides: higher, thinner and faster glaciers. |

```json
{
  "nodes": {
    "glacier": { "type": "ice.glacier", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "glacier" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Wind — `wind.erosion`

The wind blows loose sand into dunes, ridged where sand is plenty and crescents where it is scarce, and wears bare rock that faces it. Spreads Sand blocks of loose sand (where the Sand mask says) and lets the wind work it: it lifts sand in the open, carries it a hop downwind, and drops it in the lee of every rise, so that dunes grow with gentle backs to the wind and steep slip faces away from it. Plenty of sand makes transverse ridges; little makes barchans. Abrasion wears rock facing the wind into streamlined ridges (yardangs). Connect a wind vector (Climate's wind) to make the wind turn over the land.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The ground under the sand.
- `sand` (mask, optional) — Where loose sand lies at first. Left empty: sand everywhere.
- `wind` (vector, optional) — The wind's way at each place. Left empty: the Direction setting everywhere.

Outputs:

- `height` (height) — The ground with its dunes.
- `sand` (mask) — How deep the sand lies (1 for 8 blocks and more).
- `wear` (mask) — Where the water wore the ground away, the most where it cut the most: river beds, gullies.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `direction` | number | 0 | 0 to 360 degrees | Where the wind blows towards: 0° east, 90° south. In degrees. |
| `sand_depth` | number | 6 | 0 to 64 blocks | Blocks of loose sand to blow around: plenty, transverse ridges; little, crescents. Usually 0 to 24. |
| `hop` | number | 12 | 1 to 128 blocks | How far a grain flies in one hop: longer, larger dunes further apart. In blocks. Usually 4 to 48. |
| `iterations` | integer | 400 | 10 to 10000 | Steps of the simulation: more, dunes grown larger and more regular. |
| `strength` | number | 1 | 0 to 5 | How much sand the wind lifts at each step. |
| `abrasion` | number | 0 | 0 to 5 | How fast blown sand wears the bare rock that faces the wind. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "erosion": { "type": "wind.erosion", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "erosion" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Flow — `water.flow`

Where the rain runs off, as a mask: bright in the rivers, fading up every rill. Follows the rain down the relief, across hollows and flats to the sea or the terrain's edge, and measures how much land drains through each place. Use it to paint river beds, wet valley floors and gullies, or to drive vegetation. Small streams shows more of the rills next to the rivers.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief the water runs over.
- `rainfall` (mask, optional) — How much rain falls where: a rainfall map, a rain shadow. Left empty: the same rain everywhere.

Outputs:

- `flow` (mask) — Where water runs: 1 in the largest rivers, fading up the smallest rills.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `spread` | number | 0.5 | 0 to 1 | How much the small streams show next to the large rivers. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "flow": { "type": "water.flow", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.flow": "flow" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Rivers — `water.rivers`

Rivers where enough of the land drains, their beds and banks dug into the relief, wider and deeper downstream, holding lakes in deep hollows. Follows the rain to the sea or the terrain's edge and lays a river wherever enough land drains: a thread at its source, wider and deeper as water joins it. Its water only ever goes down, cutting through the rims of shallow hollows and filling deep ones with lakes. Threshold sets how many rivers there are; Width and Depth those of the largest; Banks how gently the land slopes down to them. Water already on the map (wired to Water) is kept, and rivers end where they reach it.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief the rivers run over.
- `water` (height, optional) — Water already there (a map's rivers and lakes): kept, and rivers end in it. Left empty: no water yet.

Outputs:

- `height` (height) — The relief with the rivers' beds and banks dug in.
- `rivers` (mask) — 1 in the rivers' beds, fading out over their banks.
- `water` (height) — The surface of the water where there is some, in blocks; well under the ground elsewhere.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `threshold` | number | 0.55 | 0 to 1 | How much land must drain to a place for a river to run there: higher, fewer and larger rivers. |
| `width` | number | 14 | 1 to 256 blocks | The width of the largest river; the smallest are a quarter of it. In blocks. Usually 2 to 64. |
| `depth` | number | 5 | 0.5 to 64 blocks | The depth of the largest river. In blocks. Usually 1 to 16. |
| `banks` | number | 1 | 0 to 8 | How far the banks slope down to the water, in river widths. Usually 0 to 4. |
| `meander` | number | 0.5 | 0 to 3 | How far the rivers wind about the water's way, in river widths: 0 follows it straight. Usually 0 to 1.5. |
| `lakes` | number | 0.5 | 0 to 1 | Which hollows hold lakes rather than being cut through: 0 none, 1 every hollow a block deep. |
| `sea` | number | 62 | -64 to 320 blocks | Rivers end where the ground goes under it. In blocks. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "rivers" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "rivers": { "type": "water.rivers", "inputs": { "height": "relief" } }
  }
}
```

### Lakes — `water.lakes`

Every hollow fills up to where it spills: with water, or with ground. Finds every hollow of the relief, where rain would gather, and fills it to the level where it overflows. Amount 0 makes them lakes; 1 fills them with ground, as sediment would, smoothing the land; between, both. What lies under the sea level is the sea's, not a lake.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief whose hollows fill.

Outputs:

- `height` (height) — The relief, its hollows filled with ground as much as Amount says.
- `lakes` (mask) — Where the lakes are, by how deep (1 for a block and a half and more).
- `water` (height) — The surface of the water where there is some, in blocks; well under the ground elsewhere.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `amount` | number | 0 | 0 to 1 | How much of each hollow fills with ground rather than water: 0, lakes; 1, flat ground. |
| `sea` | number | 62 | -64 to 320 blocks | Under it the hollows are the sea's: hollows spill into it. In blocks. |

```json
{
  "nodes": {
    "lakes": { "type": "water.lakes", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "lakes" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Sea — `water.sea`

The sea up to a level, where the terrain's edge lets it in, and the shore around it. Floods the relief up to Level from the terrain's edge: low ground behind higher ground stays dry unless Connected is off. Its Shore mask follows the coast, a band of height around the level, for beaches and cliffs' feet.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief the sea floods.

Outputs:

- `height` (height) — The relief, as it is.
- `water` (height) — The surface of the water where there is some, in blocks; well under the ground elsewhere.
- `shore` (mask) — A band along the coast, Shore blocks of height either side of the level.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `level` | number | 62 | -64 to 320 blocks | The sea's surface. In blocks. |
| `shore` | number | 4 | 0.5 to 64 blocks | How many blocks of height either side of the level the shore takes. Usually 0.5 to 16. |
| `connected` | boolean | true |  | Only where the sea comes in from the terrain's edge; off, every place under the level is sea. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "sea" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "sea": { "type": "water.sea", "inputs": { "height": "relief" } }
  }
}
```

### Erosion (1.2) — `legacy.erosion`

Water running down the slopes carries soil from the heights to the valleys: gullies, smoothed slopes, alluvial fans. Rain is how many drops fall on each sample; Erosion and Deposition how much soil a drop takes and leaves; Capacity how much it can carry; Evaporation how fast it dries; Radius the brush a drop wears with, in blocks.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief it works on.

Outputs:

- `height` (height) — The relief worn.
- `flow` (mask) — Where water ran.
- `deposits` (mask) — Where soil settled.
- `wear` (mask) — Where soil was taken.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `rain` | number | 1 | 0 to 20 | Drops on each sample. |
| `erosion` | number | 0.3 | 0 to 1 | How much soil a drop takes. |
| `deposition` | number | 0.3 | 0 to 1 | How much soil a drop leaves. |
| `capacity` | number | 4 | 0 to 64 | How much soil a drop can carry. |
| `evaporation` | number | 0.02 | 0 to 0.5 | How fast a drop dries. |
| `radius` | number | 6 | 1 to 64 blocks | The brush a drop wears with. In blocks. |
| `seed` | integer | 5 | 0 to 4294967295 | Another seed drops the rain otherwise. |

```json
{
  "nodes": {
    "erosion": { "type": "legacy.erosion", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "erosion" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Rivers (1.2) — `legacy.rivers`

Rivers traced where the water of the whole terrain runs, wider and deeper downstream, dug into their valleys, with lakes in the hollows they cross. Threshold is how much land must drain to a place for a river to run there (higher: fewer, larger rivers); Depth and Width those of the largest; Sea the level where rivers end; Banks how far the banks slope down, in river widths; Lakes which hollows hold lakes.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief it works on.
- `water_level` (height, optional) — Water already there (rivers of another node).

Outputs:

- `height` (height) — The relief with the rivers dug.
- `rivers` (mask) — Where they run.
- `water` (height) — The water's level.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `threshold` | number | 0.55 | 0 to 1 | How much land must drain to a place for a river to run there. |
| `depth` | number | 5 | 0 to 100 blocks | The depth of the largest river. In blocks. |
| `width` | number | 14 | 1 to 400 blocks | The width of the largest river. In blocks. |
| `sea` | number | 63 | -10000 to 320 blocks | The sea level, where rivers end (−10000: no sea). In blocks. |
| `banks` | number | 1 | 0 to 10 | How far the banks slope down to the water, in river widths. |
| `lakes` | number | 0.5 | 0 to 1 | Which hollows the rivers cross hold lakes. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "rivers" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "rivers": { "type": "legacy.rivers", "inputs": { "in": "relief" } }
  }
}
```

### Lakes (1.2) — `legacy.lakes`

The hollows water would fill, filled: lakes and flat valley floors. Amount goes from nothing (0) to every hollow full (1); Sea is the level under which a hollow is the sea's, not a lake.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief it works on.

Outputs:

- `height` (height) — The relief.
- `lakes` (mask) — Where the lakes are.
- `water` (height) — The lakes' level.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `amount` | number | 1 | 0 to 1 | From nothing to every hollow full. |
| `sea` | number | 63 | -10000 to 320 blocks | The sea level (−10000: no sea). In blocks. |

```json
{
  "nodes": {
    "lakes": { "type": "legacy.lakes", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "lakes" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Sea (1.2) — `legacy.sea`

A sea level: where the ground is under water, and its shore. Level is the sea's height; Shore how wide the shore is, in blocks of height around it.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief it works on.

Outputs:

- `height` (height) — The relief.
- `water` (mask) — Where the sea is.
- `shore` (mask) — Its shore.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `level` | number | 62 | -64 to 320 blocks | The sea's height. In blocks. |
| `shore` | number | 4 | 0 to 100 blocks | How wide the shore is, in blocks of height. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "sea" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "sea": { "type": "legacy.sea", "inputs": { "in": "relief" } }
  }
}
```

### Flow (1.2) — `legacy.flow`

Where the water of the terrain runs and gathers. Spread is how much small rills show beside the big rivers.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `in` (height) — The relief it works on.

Outputs:

- `mask` (mask) — Where water runs, 1 in the largest rivers.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `spread` | number | 0.5 | 0 to 1 | How much small rills show beside the big rivers. |

```json
{
  "nodes": {
    "flow": { "type": "legacy.flow", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "flow" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

## Climate

### Temperature — `climate.temperature@2`

How warm each place is: warmer toward one side of the terrain, 6.5 °C colder a kilometre up, warmer on slopes facing the sun and over hot ground. Toward is the warm side, the equator's (90 for the south, as in the northern hemisphere): the temperature goes from Cold on the far side to Warm on that one, at the sea's level, and the sun shines from that side. Lapse takes degrees off for every kilometre over the sea, and Block height says how many metres a block of height stands for (Minecraft's mountains are low: at 8, a summit 250 blocks up is 13 °C colder). Sun warms the slopes facing the sun and cools those facing away, by about that many degrees on a slope of 30°. Connect Heat for hot ground (volcanic land, geysers, hot springs): 1 is Ground heat degrees warmer. Connect Humidity for its one feedback: dry air is warmer by day, by up to Dry warmth. Sea moderation pulls the sea toward a mild 12 °C; Variation adds slow warmer and colder patches.

Inputs:

- `height` (height, optional) — The relief (flat at the sea level when unconnected). Left empty: flat.
- `heat` (mask, optional) — Hot ground: volcanic land, geysers, hot springs (none when unconnected). Left empty: none.
- `humidity` (mask, optional) — The humidity, as Humidity gives it: dry air is warmer. Left empty: none.

Outputs:

- `temperature` (mask) — 0 for −30 °C, 1 for +45 °C.
- `celsius` (height) — The temperature in °C.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `toward` | number | 90 | -360 to 360 degrees | The warm side, in degrees (0 east, 90 south). |
| `warm` | number | 26 | -30 to 45 °C | The temperature at the warm edge, at the sea's level, in °C. A field connected to the input `@warm` drives it place by place. |
| `cold` | number | 4 | -30 to 45 °C | The temperature at the cold edge, at the sea's level, in °C. A field connected to the input `@cold` drives it place by place. |
| `lapse` | number | 6.5 | 0 to 15 °C | How many degrees colder for every kilometre over the sea (6.5 in the air we breathe). In °C. |
| `block_height` | number | 8 | 1 to 50 | How many metres a block of height stands for. Usually 1 to 20. |
| `sun` | number | 3 | 0 to 15 °C | How much warmer a slope of 30° facing the sun is, and colder one facing away, in °C. |
| `ground_heat` | number | 20 | 0 to 80 °C | How much warmer hot ground (Heat at 1) is, in °C. |
| `dry_warmth` | number | 2 | 0 to 10 °C | How much warmer bone-dry air is than soaked air, in °C, when Humidity is connected. |
| `sun_height` | number | 40 | 5 to 90 degrees | How high the sun stands, in degrees: lower, sunny and shaded slopes differ more. |
| `sea_moderation` | number | 0.3 | 0 to 1 | How much the sea pulls toward a mild 12 °C. |
| `variation` | number | 1.5 | 0 to 20 °C | How much slow warmer and colder patches vary it, in °C. |
| `variation_scale` | number | 3000 | 32 to 65536 blocks | The size of those patches, in blocks. Usually 200 to 10000. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "temperature": "temperature" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "temperature": { "type": "climate.temperature@2" }
  }
}
```

### Wind — `climate.wind@2`

The prevailing wind as the relief shapes it: round hills, fast along valleys that lie with it and over ridges, calm in their lee. Direction is where the wind blows to (0 east, 90 south): the westerlies of Europe blow to the east; Speed is how fast it blows over open flat land. Scale is the size of the relief that steers it, in blocks: hills smaller than a tenth of it hardly do. Deflection turns the wind round high ground rather than over it; Channelling lines it up with the valleys and speeds it along those that lie with it (slower in those across it); Ridges speeds it over crests; Lee calms it behind them, out to about twice Scale. It blows a fifth faster over the sea. The Wind output gives its way and speed (1 for Speed) for Rain, dunes and Wind erosion; Speed is from 0 to 1 for 150 km/h, km/h in km/h.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height, optional) — The relief the wind crosses (flat when unconnected). Left empty: flat.

Outputs:

- `wind` (vector) — Where the wind blows, its length the speed (1 for the Speed setting).
- `speed` (mask) — How fast it blows: 1 for 150 km/h.
- `kmh` (height) — How fast it blows, in km/h.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `direction` | number | 0 | -360 to 360 degrees | Where the wind blows to, in degrees (0 east, 90 south). |
| `speed` | number | 30 | 0 to 300 km/h | How fast it blows over open flat land, in km/h. Usually 0 to 120. |
| `scale` | number | 600 | 32 to 16384 blocks | The size of the relief that steers it, in blocks. Usually 100 to 4000. |
| `deflection` | number | 0.6 | 0 to 1 | How much it goes round high ground rather than over it. |
| `channelling` | number | 0.7 | 0 to 1 | How much the valleys line it up and speed it along them. |
| `ridges` | number | 0.6 | 0 to 2 | How much faster it blows over crests. |
| `lee` | number | 0.7 | 0 to 1 | How calm it is behind high ground. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "wind": { "type": "climate.wind@2" }
  }
}
```

### Rainfall — `climate.rainfall`

Where rain falls: air carries moisture from the sea downwind and loses it as it rises, so that slopes facing the wind are wet and the land behind mountains dry. Direction is where the wind blows to. Moisture is how wet the air comes in; Orographic how much rain rising air sheds (high: deep rain shadows behind ranges); Refill how quickly the air takes moisture back over the sea; Drying how quickly it rains out over flat land. Worked over the whole terrain at the simulations' resolution; the result is from 0 (driest) to 1 (wettest).

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief the air crosses.

Outputs:

- `rain` (mask) — How much rain falls, from 0 to 1.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `direction` | number | 0 | -360 to 360 degrees | Where the wind blows to, in degrees (0 east, 90 south). |
| `moisture` | number | 1 | 0 to 4 | How wet the air comes in. |
| `orographic` | number | 1 | 0 to 10 | How much rain rising air sheds. |
| `refill` | number | 0.5 | 0 to 10 | How quickly the air takes moisture back over the sea. |
| `drying` | number | 0.5 | 0 to 10 | How quickly it rains out over flat land. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.rain": "rainfall" } },
    "rainfall": { "type": "climate.rainfall", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Humidity — `climate.humidity@2`

How humid each place is: the wind brings moisture from the sea and the lakes, rains it out on the slopes it climbs, leaves the land behind mountains dry, and rivers keep their banks damp. Connect Wind for the way the air goes, bent by the relief (the Direction setting when unconnected). Moisture is how wet the air comes in from the terrain's edges; Inland how far over flat land it carries before it has rained out, in blocks. Orographic is how much rising air sheds: high, wet windward slopes and deep rain shadows behind ranges. Connect Water for lakes and rivers that give moisture back (the sea always does); Rivers is how much the banks of large rivers stay damp, from the water's flow over the relief (or the Flow input, as Erosion gives it). The result is from 0 (bone dry) to 1 (soaked): about 3,000 mm of rain a year for Biomes. Rain is where it falls, the most on slopes facing the wind.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief: where it is under the sea level is sea.
- `wind` (vector, optional) — Where the wind blows, as Wind gives it (the Direction setting when unconnected). Left empty: Direction.
- `water` (height, optional) — The water's surface, for lakes and rivers. Left empty: the sea only.
- `flow` (mask, optional) — Where rivers run, as Erosion gives it (worked out from the relief when unconnected). Left empty: from the relief.

Outputs:

- `humidity` (mask) — From 0 (dry) to 1 (soaked).
- `rain` (mask) — Where rain falls, from 0 to 1.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `direction` | number | 0 | -360 to 360 degrees | Where the wind blows to when Wind is unconnected, in degrees (0 east, 90 south). |
| `moisture` | number | 0.8 | 0 to 1 | How wet the air comes in from the terrain's edges. |
| `inland` | number | 3000 | 50 to 65536 blocks | How far over flat land the air carries its moisture, in blocks. Usually 300 to 12000. |
| `orographic` | number | 1 | 0 to 10 | How much rising air sheds. Usually 0 to 4. |
| `rivers` | number | 0.3 | 0 to 1 | How damp the banks of large rivers stay. |
| `refill` | number | 400 | 10 to 65536 blocks | Over how many blocks of water the air takes its moisture back. Usually 50 to 4000. |
| `variation` | number | 0.05 | 0 to 1 | How much slow patches vary it. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "humidity": { "type": "climate.humidity@2", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "humidity": "humidity" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Biomes — `climate.biomes@2`

The game's biomes from the climate, on Whittaker's diagram of temperature against rain: tundra, taiga, steppe, forests, deserts, savanna and jungle, with oceans, beaches, rivers and peaks by height. Connect Temperature and Humidity (and Height, Water for oceans, beaches, rivers and peaks). Humidity is read as rain, up to 3,000 mm a year. On land, as on Whittaker's diagram: under −5 °C tundra (snowy plains); to 3 °C the boreal taiga, snowy where it freezes; to 18 °C the temperate lands, steppe where it is dry, forests where it rains, dark forests and swamps where it pours; above, deserts (badlands up high), savanna, sparse jungle and jungle. The dry limit rises with the warmth, as evaporation does. Above Peaks blocks over the sea lie frozen, jagged or stony peaks, meadows and groves just under them; within Beach blocks of the sea level, beaches. Trees is how densely trees grow, from 0 to 1, for a forest: none in deserts and tundra, the most in rainforests.

Inputs:

- `temperature` (mask) — The temperature, as a Temperature node gives it.
- `humidity` (mask) — The humidity, from 0 to 1.
- `height` (height, optional) — The relief, for oceans, beaches and peaks (land everywhere when unconnected). Left empty: land everywhere.
- `water` (height, optional) — The water's surface, for rivers and lakes. Left empty: the sea only.

Outputs:

- `biome` (biome) — The biome of each place.
- `color` (color) — Each biome's colour, as maps show it.
- `trees` (mask) — How densely trees grow, from 0 to 1.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `peaks` | number | 170 | 0 to 4096 blocks | How high over the sea the peaks begin, in blocks. Usually 0 to 300. |
| `beach` | number | 3 | 0 to 64 blocks | How high over the sea beaches reach, in blocks. |
| `wiggle` | number | 0.5 | 0 to 1 | How much the borders between biomes wander instead of following the climate's smooth lines. |
| `wiggle_scale` | number | 300 | 16 to 16000 blocks | The size of the borders' wanderings, in blocks. Usually 50 to 2000. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "biomes": { "type": "climate.biomes@2", "inputs": { "humidity": "slopes", "temperature": "slopes" } },
    "out": { "type": "output.map", "inputs": { "biome": "biomes", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

## Masks

### Height — `mask.height`

Where the ground lies between two heights: 1 from From to To, fading over Softness on either side. Picks bands of altitude: the snowy summits (From high, To at the top), the low ground by the sea, a band of forest. Heights are in blocks, as the relief's; Softness fades the edges so that what is painted through it mixes.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 between From and To.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `from` | number | 90 | -2048 to 4096 blocks | The bottom of the band, in blocks. Usually -64 to 320. |
| `to` | number | 200 | -2048 to 4096 blocks | The top of the band, in blocks. Usually -64 to 320. |
| `softness` | number | 10 | 0 to 1024 blocks | How far the edges fade, in blocks. Usually 0 to 60. |

```json
{
  "nodes": {
    "height": { "type": "mask.height", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "height" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Slope — `mask.slope`

Where the ground is steep: 0 below From degrees, 1 above To, a smooth step between (and back to 0 above Upper, when set). Picks slopes by their steepness: cliffs for rock, gentle ground for grass and snow (inverted). Upper keeps only a band of slopes (scree between 30° and 40°, say). The slope is measured between neighbouring samples, so a coarse preview shows slopes a little gentler than the final build.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 where it is steep.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `from` | number | 25 | 0 to 90 degrees | Slopes gentler than this are 0. In degrees. |
| `to` | number | 45 | 0 to 90 degrees | Slopes steeper than this are 1. In degrees. |
| `upper` | number | 90 | 0 to 90 degrees | Slopes steeper than this are 0 again (90: none). In degrees. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "slope" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slope": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

### Curvature — `mask.curvature`

Where the ground bulges into ridges or hollows into valleys, at the scale asked for. Compares the relief with its own smoothing over Scale blocks: higher than its surroundings is a ridge, lower a hollow. A small scale finds gullies and crests, a large one valleys and spurs. Sensitivity says how slight a bulge or hollow reaches 1. Ridges take rock and wind, hollows soil, water and snow drifts.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 on ridges or in hollows, as the mode says.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `mode` | choice | `convex` | `convex`, `concave`, `both` | Ridges, hollows, or both. `convex`: Where the ground bulges: crests, ridges, the edges of cliffs. `concave`: Where the ground hollows: valleys, gullies, the feet of slopes. `both`: 0.5 on even ground, toward 1 in hollows and toward 0 on ridges. |
| `scale` | number | 32 | 2 to 8192 blocks | The size of the ridges and hollows looked for, in blocks. Usually 4 to 512. |
| `sensitivity` | number | 0.5 | 0 to 1 | How slight a bulge or a hollow is enough to reach 1. |

```json
{
  "nodes": {
    "curvature": { "type": "mask.curvature", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "curvature" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Facing — `mask.facing`

Where slopes face a direction: 1 on slopes turned toward it, fading within Spread degrees, 0 on flat ground. Direction is where the slopes look to (0 east, 90 south, 180 west, 270 north). North-facing slopes keep snow and moss in the northern hemisphere, south-facing ones are dry and sunny; slopes facing the prevailing wind take its rain. Ground flatter than Min slope counts as facing nowhere.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 on slopes facing Direction.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `direction` | number | 270 | -360 to 360 degrees | Where the slopes look to, in degrees (0 east, 90 south, 270 north). |
| `spread` | number | 90 | 1 to 180 degrees | How far from Direction a slope still counts, in degrees. |
| `min_slope` | number | 5 | 0 to 45 degrees | Ground flatter than this faces nowhere. In degrees. |

```json
{
  "nodes": {
    "facing": { "type": "mask.facing", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "facing" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Sunlight — `mask.exposure`

How much sunlight the ground takes from a sun at a given direction and height: 1 facing it, 0 turned away. Azimuth is where the sun stands (0 east, 90 south, 180 west), Elevation how high above the horizon. Flat ground takes the sine of the elevation. Sunlit slopes dry out and lose their snow first; shaded ones keep moss, ice and forests that like the cold.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — The share of full sunlight.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `azimuth` | number | 90 | -360 to 360 degrees | Where the sun stands, in degrees (0 east, 90 south). |
| `elevation` | number | 35 | 0 to 90 degrees | How high the sun stands above the horizon, in degrees. |

```json
{
  "nodes": {
    "exposure": { "type": "mask.exposure", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "exposure" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Openness — `mask.occlusion`

How open to the sky the ground is: 1 on summits and plains, lower in gorges, gullies and at the feet of cliffs. Looks around each place in Directions directions up to Radius blocks, and takes how high the horizon rises. Narrow valleys, crevices and the feet of walls are dark; the dark is where moss, shade plants and old snow keep. Wide radii are worked at a coarser level.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 open to the sky, lower where the horizon rises.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `radius` | number | 64 | 2 to 4096 blocks | How far around each place the horizon is looked for, in blocks. Usually 4 to 512. |
| `directions` | integer | 8 | 4 to 32 | How many directions are looked in. |

```json
{
  "nodes": {
    "occlusion": { "type": "mask.occlusion", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "occlusion" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Snow — `mask.snow`

Where snow lies: above a snow line, lower on slopes facing north and in hollows where it drifts, never on slopes too steep to hold it. Line is the height above which snow lies on open ground, Softness how gradually it fades in. North bias lowers the line on north-facing slopes (the shady side), Drift fills hollows, Breakup frays the edge into patches. Max slope keeps cliffs bare. Depth, when above 0, also raises the Height output by the snow's depth.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 under snow.
- `height` (height) — The relief with the snow's depth on it.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `line` | number | 180 | -2048 to 4096 blocks | The height above which snow lies on open ground, in blocks. Usually -64 to 320. A field connected to the input `@line` drives it place by place. |
| `softness` | number | 20 | 0 to 512 blocks | How gradually the snow fades in around the line, in blocks. Usually 0 to 100. |
| `max_slope` | number | 40 | 0 to 90 degrees | Slopes steeper than this stay bare. In degrees. |
| `north_bias` | number | 20 | 0 to 512 blocks | How much lower the line comes on north-facing slopes, in blocks. Usually 0 to 100. |
| `drift` | number | 0.5 | 0 to 1 | How much snow gathers in hollows. |
| `breakup` | number | 0.3 | 0 to 1 | How much the snow's edge frays into patches. |
| `depth` | number | 0 | 0 to 64 blocks | How deep the snow is on the Height output, in blocks. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "snow" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "snow": { "type": "mask.snow", "inputs": { "height": "relief" } }
  }
}
```

### Wetness — `mask.wetness`

Where the ground stays wet: where much water gathers and it is flat (with a Flow mask), or in flat hollows. With a Flow mask from erosion connected, this is the topographic wetness index: the more water flows through a place and the flatter it is, the wetter. Without one, flat hollows of Scale blocks count as wet. Wet ground takes moss, mud, reeds, swamps and dense forest.

Inputs:

- `height` (height) — The relief to measure.
- `flow` (mask, optional) — How much water flows through each place, from erosion (hollows decide when unconnected).

Outputs:

- `mask` (mask) — 1 where the ground stays wet.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `scale` | number | 32 | 2 to 512 blocks | The size of the hollows that count, in blocks (without Flow). Usually 4 to 256. |
| `sensitivity` | number | 0.5 | 0 to 1 | How little water or hollowing is enough to count as wet. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "wetness" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "wetness": { "type": "mask.wetness", "inputs": { "height": "relief" } }
  }
}
```

### Distance — `mask.distance`

How far each place lies from where a mask is: 1 on the mask, fading to 0 Reach blocks away, and the distance itself in blocks. Feed it where something is — the sea, rivers, a road, a painted area — and get a band around it: beaches and reeds by the water, a margin along a cliff, forests thinning away from rivers. Threshold says where the mask counts as there. Worked over the whole terrain at the simulations' resolution.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `mask` (mask) — The mask to work on.

Outputs:

- `mask` (mask) — 1 on the mask, 0 Reach blocks from it.
- `distance` (height) — The distance to the mask, in blocks.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `threshold` | number | 0.5 | 0 to 1 | Where the mask counts as there. |
| `reach` | number | 200 | 1 to 65536 blocks | How far from the mask the first output fades to 0, in blocks. Usually 4 to 2000. |

```json
{
  "nodes": {
    "distance": { "type": "mask.distance", "inputs": { "mask": "slopes" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "distance" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

### Region — `mask.region`

The basin around its seeds, grown up to the crest that rings it: its floor, its inside, its rim or what lies outside. Place a seed or more on the viewer, in a crater, a caldera, a valley or a hollow: the region grows from them up to the surrounding crest, as water rising from the seeds would fill it up to the rim's lowest saddle, then up the walls to the crest, so it follows the basin's real outline rather than a circle. Gullies and notches narrower than Rim width do not cut the rim. Keep says what the mask covers; Fade softens its edge (0 sharp). Worked over the whole terrain at the simulations' resolution.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief to measure.

Outputs:

- `mask` (mask) — 1 on the part of the basin kept, 0 elsewhere.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `seeds` | points | none | up to 8; each `x`, `z` | Where the region grows from, placed on the viewer: one in each basin wanted. |
| `keep` | choice | `inside` | `floor`, `inside`, `rim`, `outside` | What the mask covers. `floor`: The bottom of the basin only, its lowest Floor share. `inside`: The floor and the inner walls, up to the crest. `rim`: A band Rim width wide along the crest, over both its walls. `outside`: Everything beyond the crest. |
| `fade` | number | 8 | 0 to 4096 blocks | How far the edge fades, in blocks (0 sharp). Usually 0 to 256. |
| `rim_width` | number | 48 | 1 to 4096 blocks | How wide the Rim band is, across the crest, in blocks. Usually 2 to 512. |
| `floor` | number | 0.25 | 0 to 1 | How much of the basin's depth, from its bottom, counts as its Floor. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "region" } },
    "region": { "type": "mask.region", "inputs": { "height": "relief" }, "params": { "seeds": [{ "x": 0.35, "z": 0.4 }, { "x": 0.65, "z": 0.6 }] } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Threshold — `mask.threshold`

A mask made sharp: 1 above At, 0 below, over Softness. Turns a soft mask (or any field) into a crisp one. Softness 0 gives a hard edge; a little softness keeps it from stair-stepping.

Inputs:

- `mask` (mask) — The mask to work on.

Outputs:

- `mask` (mask) — 1 above At.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `at` | number | 0.5 | -4096 to 4096 | The value where the mask turns from 0 to 1. Usually 0 to 1. |
| `softness` | number | 0.05 | 0 to 4096 | How wide the turn is. Usually 0 to 0.5. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "threshold" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } },
    "threshold": { "type": "mask.threshold", "inputs": { "mask": "slopes" } }
  }
}
```

### Invert — `mask.invert`

A mask turned over: 1 where it was 0, 0 where it was 1. Everywhere the mask is not: gentle ground from a slope mask, open ground from a forest mask, land from a sea mask.

Inputs:

- `mask` (mask) — The mask to work on.

Outputs:

- `mask` (mask) — 1 − the mask.

```json
{
  "nodes": {
    "invert": { "type": "mask.invert", "inputs": { "mask": "slopes" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "invert" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

### Grow or shrink — `mask.expand`

A mask grown outward by Radius blocks, or shrunk inward with a negative radius. Grow a river mask into its banks, a road into its verges; shrink a land mask away from the shore, a forest away from its edge. Wide radii are worked at a coarser level and come back smooth.

Inputs:

- `mask` (mask) — The mask to work on.

Outputs:

- `mask` (mask) — The mask grown or shrunk.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `radius` | number | 8 | -4096 to 4096 blocks | How far the mask grows, in blocks (negative: shrinks). Usually -128 to 128. |

```json
{
  "nodes": {
    "expand": { "type": "mask.expand", "inputs": { "mask": "slopes" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "expand" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

## Colours

### SatMap — `color.satmap@3`

Colours the ground as satellite pictures of mountains do: by height and slope, darker in gullies and where water runs, sediment in the valleys, from a palette. Connect the relief to Height; connect an Erosion or Micro erosion node's Flow, Wear and Deposition masks too, and a Rock slide's (or Thermal erosion's) Scree and Rock, for colours that follow its gullies, fans, scree and faces. Without them, the slope and the hollows come from the relief itself, and so do deposits: the gentle floors of valleys take the sediment's colour. The palette gives the ground's colours over the height (soil, grass, snow) and the rock's: slopes steeper than Rock from take the rock's, frayed by Variation. Hollows and the water's paths darken toward the gully colour, crests lighten (Cavity, Flow), worn ground shows rock (Wear), deposits take the sediment's colour (Deposition), scree a paler broken rock (Scree), and bare faces the rock's (Rock). Detail darkens and lightens the finest rills and ribs; Tones gives the rock beds and grain and the colours warmer and cooler patches. Auto spreads the palette from the relief's lowest to its highest ground. Custom uses the gradients and colours of Custom palette: start from a palette you like and change them. The colours are the preview's; the blocks follow the palette: Terrain gives each place the palette's block for its zone, chosen by the ground's shape more than by its height: the rock's lighter blocks on crests and spurs and its darker ones in gullies, scree in steep hollows, the ground's zones (by height) climbing the crests and coming down the hollows, thin beds of terracotta for Badlands, deposits, the water's paths; where zones meet by height, they mingle over many blocks rather than along a contour. Feed the Map Output's Albedo with the colours: when its Terrain is left empty, it takes this node's Terrain: Apply lays this palette's blocks (Custom lays those its Blocks names, by default for each zone the block nearest to its colour). Palettes installed from the Workshop are in the Palette list too: picking one sets Custom to its colours and its blocks. The Rock output is a mask of where rock shows, for Terrain layers.

Inputs:

- `height` (height) — The relief to colour.
- `flow` (mask, optional) — Where water runs (an Erosion node's Flow): darkened toward the gully colour. Left empty: none: hollows darken by Cavity alone.
- `wear` (mask, optional) — Where the ground was worn away (an Erosion node's Wear): rock shows. Left empty: none: the slope alone shows rock.
- `deposition` (mask, optional) — Where sediment settled (an Erosion node's Deposition): the sediment colour. Left empty: worked out from the relief: gentle valley floors.
- `scree` (mask, optional) — Where scree lies (a Rock slide's or Thermal erosion's Scree): broken rock, paler than the faces. Left empty: none.
- `cliffs` (mask, optional) — Bare faces (a Rock slide's Rock): the rock's colours, whatever the slope. Left empty: none: the slope alone shows rock.

Outputs:

- `color` (color) — The colours, for the preview.
- `rock` (mask) — 1 where the rock's colours show.
- `terrain` (terrain) — The palette's blocks, zone by zone: what Apply lays.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `palette` | choice | `alpine` | `alpine`, `olive`, `ochre`, `desert`, `badlands`, `highlands`, `tundra`, `volcanic`, `stone`, `tropical`, `ice`, `ultra_ice`, `martian`, `moon`, `canyon`, `iceland`, `autumn`, `savanna`, `rainforest`, `chalk`, `salt_flats`, `dolomites`, `custom` | The colours, after satellite pictures of real ranges, or Custom. `alpine`: Green valleys, olive and brown meadows, grey rock, snow on the summits. `olive`: Olive grass on gentle slopes, grey rock on steep ones. `ochre`: Dry ochre ground, dark brown rock in the gullies and on the cliffs. `desert`: Pale sand on the flats, red rock on the slopes. `badlands`: Bands of red, orange and cream rock by height. `highlands`: Green hills, olive moors, grey crags. `tundra`: Olive moss, grey stone, snow. `volcanic`: Black basalt and ash, rusty slopes. `stone`: Bare grey stone, darker in the gullies. `tropical`: White sand, deep greens, dark rock. `ice`: Frozen land: snow over packed ice, grey-blue rock, frozen streams. `ultra_ice`: Ice everywhere: blue ice, packed ice and snow, even on the faces. `martian`: Rusty dust, red rock, dark gullies. `moon`: Grey regolith, dark rock, bright ejecta around the craters. `canyon`: Red sand flats, walls of red sandstone and orange rock, pale sandy beds. `iceland`: Green moss over black basalt, dark sand in the valleys. `autumn`: Russet and gold forest floor, grey rock. `savanna`: Dry yellow grass, ochre plateaus, warm rock. `rainforest`: Deep green moss, wet dark ground, mossy rock. `chalk`: Green downs over white chalk faces. `salt_flats`: White salt on the flats, pink-beige clay and sand above, red-brown terracotta faces. `dolomites`: Green alps under pale limestone towers, grey scree, snow. `custom`: The gradients and colours under Custom palette. |
| `auto` | boolean | true |  | Spread the palette from the relief's lowest to its highest ground. |
| `low` | number | 62 | -4096 to 4096 blocks | The height that takes the palette's first colours, when Auto is off. In blocks. Usually -64 to 320. |
| `high` | number | 300 | -4096 to 4096 blocks | The height that takes its last colours, when Auto is off. In blocks. Usually -64 to 320. |
| `shift` | number | 0 | -1 to 1 | Moves every colour up (negative) or down the slopes: snow lower, grass higher. |
| `rock_from` | number | 32 | 0 to 90 degrees | The slope where the rock starts to show. In degrees. |
| `rock_to` | number | 48 | 0 to 90 degrees | The slope where only rock shows. In degrees. |
| `follow` | number | 0 | 0 to 1 | How much the ground's colours follow its shape rather than its height alone: grass climbing the valleys, snow lying on flats and crests but off steep slopes and more on north faces, the rock showing sooner, along an irregular edge. |
| `cavity` | number | 0.8 | 0 to 2 | How much hollows darken and crests lighten. |
| `cavity_size` | number | 10 | 1 to 64 blocks | The size of the hollows and crests measured. In blocks. |
| `detail` | number | 0.6 | 0 to 2 | How much the finest hollows and crests, a block or two across, darken and lighten: every rill and rib. |
| `flow_strength` | number | 0.6 | 0 to 1 | How dark the water's paths are, from the Flow input. |
| `wear_strength` | number | 0.5 | 0 to 1 | How much worn ground shows rock, from the Wear input. |
| `deposition_strength` | number | 0.7 | 0 to 1 | How much deposits take the sediment colour, from the Deposition input. |
| `scree_strength` | number | 0.7 | 0 to 1 | How much scree takes its paler colour, from the Scree input. |
| `variation` | number | 0.4 | 0 to 1 | How much the colours and the rock's edge vary from place to place. |
| `variation_size` | number | 96 | 8 to 1024 blocks | The size of the patches the colours vary in. In blocks. |
| `tones` | number | 0.5 | 0 to 1 | How many tones the rock and the ground take: beds across the faces, a fine grain, warmer and cooler patches. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |
| `ground` | gradient | `[{"at":0.0,"color":"#4a5a2c"},{"at":0.3,"color":"#66693a"},{"at":0.55,"color":"#7a7158"},{"at":0.74,"color":"#8b8780"},{"at":0.82,"color":"#dfe3e7"},{"at":1.0,"color":"#f4f6f8"}]` |  | The ground's colours over the height, when Palette is Custom. |
| `rock` | gradient | `[{"at":0.0,"color":"#5c5850"},{"at":0.5,"color":"#74716a"},{"at":0.8,"color":"#8a8883"},{"at":1.0,"color":"#b4b7bb"}]` |  | The rock's colours over the height, when Palette is Custom. |
| `sediment` | colour | `#8b8170` |  | The colour of deposits, when Palette is Custom. |
| `gully` | colour | `#36332e` |  | The colour hollows and the water's paths darken toward, when Palette is Custom. |
| `blocks` | choice | `colours` | `colours`, `alpine`, `olive`, `ochre`, `desert`, `badlands`, `highlands`, `tundra`, `volcanic`, `stone`, `tropical`, `ice`, `ultra_ice`, `martian`, `moon`, `canyon`, `iceland`, `autumn`, `savanna`, `rainforest`, `chalk`, `salt_flats`, `dolomites` | The blocks Apply lays when Palette is Custom: those nearest to its colours, or those of one of Massif's palettes. `colours`: The blocks whose colours are nearest to the palette's. `alpine`: The blocks Alpine lays. `olive`: The blocks Olive ridge lays. `ochre`: The blocks Ochre lays. `desert`: The blocks Desert lays. `badlands`: The blocks Badlands lays. `highlands`: The blocks Highlands lays. `tundra`: The blocks Tundra lays. `volcanic`: The blocks Volcanic lays. `stone`: The blocks Stone lays. `tropical`: The blocks Tropical lays. `ice`: The blocks Ice lays. `ultra_ice`: The blocks Ultra ice lays. `martian`: The blocks Martian lays. `moon`: The blocks Moon lays. `canyon`: The blocks Red rock canyon lays. `iceland`: The blocks Icelandic moss lays. `autumn`: The blocks Autumn forest lays. `savanna`: The blocks Savanna lays. `rainforest`: The blocks Mossy rainforest lays. `chalk`: The blocks Chalk cliffs lays. `salt_flats`: The blocks Salt flats lays. `dolomites`: The blocks Dolomites lays. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "albedo": "satmap", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "satmap": { "type": "color.satmap@3", "inputs": { "height": "relief" } }
  }
}
```

### Colour ramp — `color.ramp`

Colours the ground by its height, from one colour at Low to another at High. The simplest colouring: a colour for the low ground and one for the high ground, blended between. Feed the Map Output's Albedo with it, or mix several through masks.

Inputs:

- `height` (height) — The relief to colour.

Outputs:

- `color` (color) — The colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `low` | number | 60 | -2048 to 4096 blocks | The height that takes the low colour. In blocks. Usually -64 to 320. |
| `high` | number | 250 | -2048 to 4096 blocks | The height that takes the high colour. In blocks. Usually -64 to 320. |
| `color_low` | colour | `#5c7a3a` |  | The colour of the low ground. |
| `color_high` | colour | `#e8e8ea` |  | The colour of the high ground. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "albedo": "ramp", "height": "relief" } },
    "ramp": { "type": "color.ramp", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Gradient — `color.gradient`

Colours from a value — a height, a mask — mapped from Low to High onto a gradient: one from nature, or one of your own. The input from Low to High picks a colour along the gradient (Auto takes the input's own lowest and highest values). Presets give gradients from nature; Custom uses the stops of Gradient. Feed it a height for bands of altitude, a slope mask for rock on steep ground, a strata noise for badlands. Variation jitters the colours a little so that large areas do not look flat.

Inputs:

- `in` (height) — The value that picks the colour: a height or a mask.

Outputs:

- `color` (color) — The colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `preset` | choice | `alpine` | `custom`, `alpine`, `desert`, `tropical`, `tundra`, `volcanic`, `badlands` | A gradient from nature, or Custom. `custom`: The stops of Gradient. `alpine`: Meadow, forest, brown and grey rock, snow. `desert`: Pale sand to red rock. `tropical`: White sand, jungle greens, dark rock. `tundra`: Olive moss, grey stone, snow. `volcanic`: Black ash and basalt, rusty slopes. `badlands`: Bands of red, orange and cream rock. |
| `gradient` | gradient | `[{"at":0.0,"color":"#3d5a2a"},{"at":0.5,"color":"#7d7259"},{"at":1.0,"color":"#f2f5f7"}]` |  | The stops, when Preset is Custom. |
| `low` | number | 62 | -4096 to 4096 blocks | The value that takes the gradient's first colour. In blocks. Usually -64 to 320. |
| `high` | number | 300 | -4096 to 4096 blocks | The value that takes its last colour. In blocks. Usually -64 to 320. |
| `auto` | boolean | false |  | Take the input's own lowest and highest values as Low and High. |
| `reverse` | boolean | false |  | Run the gradient the other way. |
| `variation` | number | 0.05 | 0 to 1 | How much the colours are jittered. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "gradient": { "type": "color.gradient", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "albedo": "gradient", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Solid colour — `color.solid`

One colour everywhere. A colour to mix in through a mask: snow white where the snow mask says, grey rock on cliffs.

Outputs:

- `color` (color) — The colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `color` | colour | `#7f7f7f` |  | The colour. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "albedo": "solid", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "solid": { "type": "color.solid" }
  }
}
```

### Mix colours — `color.mix@2`

Colourings combined through masks: B laid over A, C over both and on, each where its mask is 1, by a mode. The way to put rock colour on cliffs (a slope mask), then snow on summits (a snow mask), then sand on beaches, in one node: connect the colourings to A, B and on, a new empty input appearing as the last one is connected, and each input after A its mask. Each takes the node's Mode unless given one of its own; Strength fades every input after A.
- `in.<name>` (color, optional) — Colours mixed in, in the order of the letters.
- `mask.<name>` (mask, optional) — Where the input of the same letter is mixed in (everywhere when unconnected).

Outputs:

- `color` (color) — The colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `mode` | choice | `mix` | `mix`, `multiply`, `screen`, `overlay` | How each input combines with the ones above it, unless it has a mode of its own. `mix`: B over A through the mask. `multiply`: A darkened by B: shadows, wet ground. `screen`: A lightened by B: dust, frost. `overlay`: B deepening A's contrast: tinting while keeping detail. |
| `strength` | number | 1 | 0 to 1 | How much of each input after A is taken: 0 leaves A. |

```json
{
  "nodes": {
    "colours": { "type": "color.gradient", "inputs": { "in": "relief" } },
    "mix": { "type": "color.mix@2", "inputs": { "in.1": "colours", "in.2": "colours", "mask.2": "slopes" } },
    "out": { "type": "output.map", "inputs": { "albedo": "mix", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

### Adjust colours — `color.adjust`

Colours turned in hue, made more or less vivid, lighter or darker, with more or less contrast. Hue turns every colour around the wheel; Saturation 0 makes greys, 2 doubles the vividness; Brightness and Contrast as in a photo editor.

Inputs:

- `color` (color) — The colours to adjust.

Outputs:

- `color` (color) — The colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `hue` | number | 0 | -180 to 180 degrees | How far every colour turns around the wheel. In degrees. |
| `saturation` | number | 1 | 0 to 3 | How vivid: 0 grey, 1 as it is. |
| `brightness` | number | 1 | 0 to 3 | How light: 1 as it is. |
| `contrast` | number | 1 | 0 to 3 | How far colours spread from mid-grey: 1 as it is. |

```json
{
  "nodes": {
    "adjust": { "type": "color.adjust", "inputs": { "color": "colours" } },
    "colours": { "type": "color.gradient", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "albedo": "adjust", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Terrain layers — `terrain.layers@2`

The terrain (block material) of each place, from masks: a base terrain, and layers laid over it where their masks say, as many as needed. Base is the terrain everywhere (or Under, where connected); each layer lays its terrain where its mask passes Threshold, later layers over earlier ones (rock on slopes, then gravel on scree, then sand on beaches, then snow). Connect a mask to the last, empty Layer and a new one appears; pick each layer's terrain in the node's settings. Dither frays the edges so that terrains mix block by block. Terrains are named as in the world's terrain list (Grass, Rock, Gravel, Sand, Snow…). Feed the Map Output's Terrain with it.

Inputs:

- `under` (terrain, optional) — The terrains where no layer is laid (the map's own, through a Map input). Left empty: Base everywhere.
- `layer.<name>` (mask, optional) — Where this layer's terrain lies, in the order of the numbers.

Outputs:

- `terrain` (terrain) — The terrain of each place.
- `color` (color) — Each terrain's colour, for previews.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `base` | text | `Grass` |  | The terrain everywhere no layer covers. |
| `threshold` | number | 0.5 | 0 to 1 | Where a layer's mask lays its terrain. |
| `dither` | number | 0.3 | 0 to 1 | How much the edges fray, block by block. |

```json
{
  "nodes": {
    "layers": { "type": "terrain.layers@2", "inputs": { "layer.1": "slopes", "layer.2": "slopes" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "terrain": "layers" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

### Select terrain — `terrain.select`

A mask of where a terrain lies: 1 where the terrain is the one named. Picks a terrain out of a terrain map (from Terrain layers, or the map's own through a Map input), to put plants on grass only, to raise snow where there is snow.

Inputs:

- `terrain` (terrain) — The terrains.

Outputs:

- `mask` (mask) — 1 where the terrain is Name.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `name` | text | `Grass` |  | The terrain picked, by its name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "select" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "select": { "type": "terrain.select", "inputs": { "terrain": "terrains" } },
    "terrains": { "type": "terrain.layers" }
  }
}
```

### Auto colour (1.2) — `legacy.auto_color`

The classic generator's colouring (Massif 1.2), kept for its graphs: natural colours from the relief alone, valleys, meadows, rock on the steep slopes, snow on the peaks. Palette is the land's colours; Snow line where snow starts, in blocks; Rock slope the slope where rock shows, in degrees. It is not SatMap: SatMap (Colour family) is the colouring to use in new graphs, after satellite pictures, following erosion's gullies and deposits, its palettes laying blocks of their own. Apply lays the blocks nearest to this node's colours, in patches with organic edges.

A simulation: it works over the whole terrain at the simulations' resolution.

Inputs:

- `height` (height) — The relief to colour.

Outputs:

- `colour` (color) — Its colours.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `palette` | choice | `temperate` | `temperate`, `alpine`, `desert`, `arctic`, `volcanic`, `tropical`, `lunar`, `martian` | The land's colours. `temperate`: Meadows, forests, grey rock, snow. `alpine`: High meadows, scree, snow. `desert`: Sand and red rock. `arctic`: Tundra, ice, snow. `volcanic`: Ash and basalt. `tropical`: Jungle and dark rock. `lunar`: Greys of the moon. `martian`: Rusty dust and rock. |
| `snow_line` | number | 200 | -64 to 4096 blocks | Where snow starts. In blocks. |
| `rock_slope` | number | 38 | 0 to 90 degrees | The slope where rock shows. In degrees. |
| `seed` | integer | 1 | 0 to 4294967295 | Another seed varies the colours. |

```json
{
  "nodes": {
    "auto_color": { "type": "legacy.auto_color", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "albedo": "auto_color", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

## Combine

### Combine — `combine.layers`

Combines any number of reliefs or masks into one by a mode, each input through its own mask. Connect the reliefs to In 1, In 2 and on: a new empty input appears as soon as the last one is connected. In 1 is the base; each input after it combines with what is above it by the mode, as much as its mask says (everywhere when its mask is unconnected) and Strength. A Constant mask gives an input a weight of its own. Max sets landforms side by side, Add raises them on a plain, Blend with masks lays one landscape into another.
- `in.<name>` (height, optional) — A relief or a mask combined in, in the order of the numbers.
- `mask.<name>` (mask, optional) — Where the input of the same number is combined, and how much (everywhere when unconnected).

Outputs:

- `height` (height) — The inputs combined.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `mode` | choice | `max` | `blend`, `add`, `subtract`, `max`, `min`, `multiply`, `average`, `difference`, `screen`, `overlay`, `power` | How each input combines with the ones before it. `blend`: Each input laid over the ones before, through its mask: where the mask is 1, the input. `add`: Each input raised on top of the ones before. `subtract`: Each input dug out of the ones before. `max`: The highest of the inputs: landforms side by side. `min`: The lowest of the inputs: one relief cut down by the others. `multiply`: The inputs multiplied: masks cutting each other. `average`: The mean of the inputs, each weighted by its mask. `difference`: \|input − the ones before\|: how far apart they lie, never below 0, low where both are high. To set one landform into another, use Max or Blend. `screen`: 1 − (1 − A)(1 − B), for masks: any of them. `overlay`: For masks: each input deepens the contrast of the ones before. `power`: For masks: the ones before raised to the power of each input, which darkens them where it is high. |
| `strength` | number | 1 | 0 to 1 | How much of each input after the first is taken: 0 leaves In 1. |

```json
{
  "nodes": {
    "layers": { "type": "combine.layers", "inputs": { "in.1": "relief", "in.2": "relief", "mask.2": "slopes" } },
    "out": { "type": "output.map", "inputs": { "height": "layers" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

### Blend — `combine.blend@2`

Combines reliefs, A, B, C and on, by a mode, each through its own mask where one is given. Connect the reliefs to A, B and on: a new empty input appears as soon as the last one is connected. A is the base; each input after it combines with what is above it by its mode (the node's Mode unless the input is given one of its own), as much as its mask says (everywhere when unconnected) and Strength. Add raises mountains on a plain, Max sets landforms side by side, Replace with a mask puts one landscape inside another.
- `in.<name>` (height, optional) — A relief combined in, in the order of the letters.
- `mask.<name>` (mask, optional) — Where the input of the same letter is combined, and how much (everywhere when unconnected).

Outputs:

- `height` (height) — The inputs combined.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `mode` | choice | `add` | `add`, `subtract`, `multiply`, `max`, `min`, `average`, `difference`, `screen`, `overlay`, `replace` | How each input combines with the ones above it, unless it has a mode of its own. `add`: A + B: B raised on top of A. `subtract`: A − B: B dug out of A. `multiply`: A × B: with a mask, A where the mask is 1 and 0 where it is 0. `max`: The higher of A and B: two landforms side by side, a caldera set into a range. `min`: The lower of A and B: one relief cut down by another. `average`: Halfway between A and B. `difference`: \|A − B\|: how far A and B lie apart, never below 0. Where both are high it is low: two reliefs give a third, not one set into the other (use Max, or Replace through a mask). `screen`: 1 − (1 − A)(1 − B), for masks: either one. `overlay`: For masks: B deepens A's contrast. `replace`: B: with a mask, B where the mask is 1 and A elsewhere. |
| `strength` | number | 1 | 0 to 1 | How much of each input after A is taken: 0 leaves A. |

```json
{
  "nodes": {
    "blend": { "type": "combine.blend@2", "inputs": { "in.1": "relief", "in.2": "relief", "mask.2": "slopes" } },
    "out": { "type": "output.map", "inputs": { "height": "blend" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```

## Geometry

### Scatter — `points.scatter`

Points spread over the terrain, as many as a density mask asks, never closer than a spacing. One point at most in each square of Spacing blocks, at a place of its own inside it: kept where a random draw falls under the density there. Trees, rocks, ruins or the places villages may start: give it the mask of where they may stand, and the relief for the points' heights.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

Inputs:

- `density` (mask, optional) — How likely a point is at each place, from 0 to 1. Left empty: 1 everywhere.
- `height` (height, optional) — The relief the points stand on: their height. Left empty: the sea level.

Outputs:

- `points` (points) — The points, each standing on the relief, turned at random.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `spacing` | number | 64 | 2 to 16384 blocks | The size of the squares the points are drawn in: no two points are much closer than half of it. In blocks. Usually 4 to 1024. |
| `jitter` | number | 0.8 | 0 to 1 | How far a point wanders inside its square: 0 lines them up on a grid. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "scatter": { "type": "points.scatter" }
  }
}
```

### Points to mask — `points.mask`

A mask of discs round points: 1 within Radius of one, fading to 0 over Softness. Where points stand, as a mask: keep the forest off the places a village takes, raise a mound under each ruin, paint the ground round each tree.

Inputs:

- `points` (points) — The points.

Outputs:

- `mask` (mask) — 1 near the points.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `radius` | number | 8 | 0 to 4096 blocks | How far round each point the mask is 1, in blocks (times the point's scale). Usually 0 to 128. |
| `softness` | number | 4 | 0 to 4096 blocks | How far beyond Radius it fades to 0, in blocks. Usually 0 to 64. |

```json
{
  "nodes": {
    "mask": { "type": "points.mask", "inputs": { "points": "places" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "mask.mask": "mask" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Forest — `points.forest`

Trees stood over the terrain: where a density mask asks, a species each by the climate, off the water and steep slopes; Apply grows them as blocks. Trunks are spread by Poisson disks, never closer than Spacing blocks, then kept where a random draw falls under the Density there (Biomes' Trees, a painted mask) and outside Exclude, on dry ground no steeper than Max slope between Lowest and Highest. Apply keeps a trunk only on the ground Grows on allows, read from the block at the top of the ground it writes (Only these blocks: Soil blocks, every soil at first; never on Never on), with Soil around that share of the ground within its crown's reach allowed too. Each takes one of up to four species, by their Shares among those whose temperature, humidity and biome ranges hold there. Trees gives the trunks (their species, size and turn) for the Map Output's Forest; Coverage is the ground under their crowns. Apply also lays the forest floor around the trees: Undergrowth of its floor plants (tall grass, ferns, flowers: ground covers, in patches, each where the humidity suits it) and Bushes under them, never in water nor on ground steeper than Max slope. Apply grows Variants trees of each species with the tree generator and stands them at their trunks on the ground as it is. The same seed gives the same forest at any resolution.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

Inputs:

- `density` (mask, optional) — How densely trees grow, from 0 to 1 (Biomes' Trees). Left empty: 1 everywhere.
- `height` (height, optional) — The relief: the trees' heights, slopes, and the sea under the sea level. Left empty: the sea level.
- `water` (height, optional) — The surface of rivers and lakes: no tree where it lies over the ground. Left empty: the sea only.
- `temperature` (mask, optional) — The temperature, as Temperature gives it, for the species' ranges. Left empty: any species.
- `humidity` (mask, optional) — The humidity, from 0 to 1, for the species' ranges. Left empty: any species.
- `biome` (biome, optional) — The biomes, as Biomes gives them, for the species' biomes. Left empty: any species.
- `exclude` (mask, optional) — Where no tree stands (a village's ground, a road): over a half. Left empty: nowhere.

Outputs:

- `trees` (points) — The trunks: each tree's species, size and turn.
- `coverage` (mask) — 1 under the trees' crowns.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `spacing` | number | 8 | 2 to 512 blocks | The least distance between two trunks, in blocks: a dense forest at 6, open woodland at 16. Usually 3 to 48. |
| `slope` | number | 38 | 0 to 90 degrees | No tree stands on ground steeper than this. In degrees. |
| `low` | number | -64 | -64 to 2048 blocks | No tree stands lower than this height, in blocks. Usually -64 to 320. |
| `high` | number | 320 | -64 to 2048 blocks | No tree stands higher than this height, in blocks: the tree line. Usually -64 to 320. |
| `variation` | number | 0.25 | 0 to 0.9 | How much the trees' sizes differ, more or less than their species' size. |
| `variants` | integer | 12 | 8 to 16 | How many trees Apply grows for each species, each turned and mirrored four ways as it stands. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |
| `species.1` | text | `oak` |  | The species of tree, by its id (oak, spruce, tall_spruces, or one of the map's own made in Grow trees); empty: none. Its trees grow as the species says, wherever the map uses it; `oak@grand`, `oak@game+detailed` make its Scale and Blocks there, and `oak@dead`, `oak@fallen`, `oak@stump` its form. |
| `share.1` | number | 1 | 0 to 1 | How many of the trees where it may grow are of this species, against the others that may grow there. |
| `size.1` | number | 1 | 0.2 to 3 | Its height, times its kind's (an oak is 22 blocks). |
| `cold.1` | number | 4 | -30 to 45 °C | The coldest it grows at, when a temperature is given. In °C. |
| `warm.1` | number | 26 | -30 to 45 °C | The warmest it grows at, when a temperature is given. In °C. |
| `dry.1` | number | 0.3 | 0 to 1 | The driest it grows at, when a humidity is given. |
| `wet.1` | number | 1 | 0 to 1 | The wettest it grows at, when a humidity is given. |
| `biomes.1` | text | `` |  | The biomes it grows in, by their names (forest, taiga…), when a biome is given; empty: any. |
| `species.2` | text | `spruce` |  | The species of tree, by its id (oak, spruce, tall_spruces, or one of the map's own made in Grow trees); empty: none. Its trees grow as the species says, wherever the map uses it; `oak@grand`, `oak@game+detailed` make its Scale and Blocks there, and `oak@dead`, `oak@fallen`, `oak@stump` its form. |
| `share.2` | number | 1 | 0 to 1 | How many of the trees where it may grow are of this species, against the others that may grow there. |
| `size.2` | number | 1 | 0.2 to 3 | Its height, times its kind's (an oak is 22 blocks). |
| `cold.2` | number | -25 | -30 to 45 °C | The coldest it grows at, when a temperature is given. In °C. |
| `warm.2` | number | 12 | -30 to 45 °C | The warmest it grows at, when a temperature is given. In °C. |
| `dry.2` | number | 0.2 | 0 to 1 | The driest it grows at, when a humidity is given. |
| `wet.2` | number | 1 | 0 to 1 | The wettest it grows at, when a humidity is given. |
| `biomes.2` | text | `` |  | The biomes it grows in, by their names (forest, taiga…), when a biome is given; empty: any. |
| `species.3` | text | `birch` |  | The species of tree, by its id (oak, spruce, tall_spruces, or one of the map's own made in Grow trees); empty: none. Its trees grow as the species says, wherever the map uses it; `oak@grand`, `oak@game+detailed` make its Scale and Blocks there, and `oak@dead`, `oak@fallen`, `oak@stump` its form. |
| `share.3` | number | 1 | 0 to 1 | How many of the trees where it may grow are of this species, against the others that may grow there. |
| `size.3` | number | 1 | 0.2 to 3 | Its height, times its kind's (an oak is 22 blocks). |
| `cold.3` | number | 0 | -30 to 45 °C | The coldest it grows at, when a temperature is given. In °C. |
| `warm.3` | number | 18 | -30 to 45 °C | The warmest it grows at, when a temperature is given. In °C. |
| `dry.3` | number | 0.35 | 0 to 1 | The driest it grows at, when a humidity is given. |
| `wet.3` | number | 1 | 0 to 1 | The wettest it grows at, when a humidity is given. |
| `biomes.3` | text | `` |  | The biomes it grows in, by their names (forest, taiga…), when a biome is given; empty: any. |
| `species.4` | text | `` |  | The species of tree, by its id (oak, spruce, tall_spruces, or one of the map's own made in Grow trees); empty: none. Its trees grow as the species says, wherever the map uses it; `oak@grand`, `oak@game+detailed` make its Scale and Blocks there, and `oak@dead`, `oak@fallen`, `oak@stump` its form. |
| `share.4` | number | 1 | 0 to 1 | How many of the trees where it may grow are of this species, against the others that may grow there. |
| `size.4` | number | 1 | 0.2 to 3 | Its height, times its kind's (an oak is 22 blocks). |
| `cold.4` | number | -30 | -30 to 45 °C | The coldest it grows at, when a temperature is given. In °C. |
| `warm.4` | number | 45 | -30 to 45 °C | The warmest it grows at, when a temperature is given. In °C. |
| `dry.4` | number | 0 | 0 to 1 | The driest it grows at, when a humidity is given. |
| `wet.4` | number | 1 | 0 to 1 | The wettest it grows at, when a humidity is given. |
| `biomes.4` | text | `` |  | The biomes it grows in, by their names (forest, taiga…), when a biome is given; empty: any. |
| `undergrowth` | number | 0.5 | 0 to 1 | How much of the floor of a dense wood grows small plants (tall grass, ferns, flowers), thinning out where the trees stand apart; 0 for a bare floor. Apply lays them as ground covers around the trees. |
| `bushes` | number | 0.2 | 0 to 1 | How many bushes stand under the trees, as the Bushes species' sub-canopy layer. |
| `floor.1` | text | `Tall grass` |  | A plant of the forest floor: one of the ground covers Populate lays (Tall grass, Ferns, Flowers…) or a plant preset, by its name; empty: none. |
| `floor_share.1` | number | 1 | 0 to 1 | How much of the floor grows this plant, against the others. |
| `floor_wet.1` | number | 0.5 | 0 to 1 | The humidity it likes best, when a humidity is given: ferns where it is wet, flowers where it is dry. |
| `floor.2` | text | `Ferns` |  | A plant of the forest floor: one of the ground covers Populate lays (Tall grass, Ferns, Flowers…) or a plant preset, by its name; empty: none. |
| `floor_share.2` | number | 0.6 | 0 to 1 | How much of the floor grows this plant, against the others. |
| `floor_wet.2` | number | 0.8 | 0 to 1 | The humidity it likes best, when a humidity is given: ferns where it is wet, flowers where it is dry. |
| `floor.3` | text | `Flowers` |  | A plant of the forest floor: one of the ground covers Populate lays (Tall grass, Ferns, Flowers…) or a plant preset, by its name; empty: none. |
| `floor_share.3` | number | 0.3 | 0 to 1 | How much of the floor grows this plant, against the others. |
| `floor_wet.3` | number | 0.35 | 0 to 1 | The humidity it likes best, when a humidity is given: ferns where it is wet, flowers where it is dry. |
| `grows_on` | choice | `soil` | `soil`, `any` | The ground trees stand on, read at Apply from the block at the top of the ground where each trunk stands: only the soil blocks listed, or any ground. Forests of graphs saved before it grow on any ground. `soil`: Trees grow only on the blocks listed in Soil blocks (grass, dirt, podzol, moss, mud… by default), never on rock or sand. `any`: Trees grow on any ground, rock included, but the blocks in Never on. |
| `soil` | text | `#soil` |  | The blocks trees grow on with Only these blocks, by their ids (podzol, minecraft:moss_block, conquest:forest_floor), separated by commas; #soil stands for every soil: grass blocks (snowy too), dirt, coarse and rooted dirt, podzol, mycelium, moss, mud, and the mods' grounds by their names. |
| `soil_exclude` | text | `` |  | Blocks no tree grows on, whatever Grows on says, by their ids, separated by commas. |
| `soil_around` | number | 0.5 | 0 to 1 | How much of the ground around a trunk, within Soil radius, must be blocks it grows on: a lone patch of dirt in the rock grows no tree. 0: the trunk's block alone. |
| `soil_radius` | number | 0 | 0 to 32 blocks | How far around the trunk Soil around looks, in blocks; 0: as far as the tree's crown reaches. |

```json
{
  "nodes": {
    "forest": { "type": "points.forest" },
    "out": { "type": "output.map", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Village site — `village.site`

Where a village's squares go: on flat dry land of the area, one for each district. The first stage of a village. The squares stand where the land is flattest and driest near the middle of the area, as much as Flat ground asks; a village of more than forty houses gets more districts, each round its own square. Houses, Density and Spread set how far the village reaches, which the roads follow.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

Inputs:

- `height` (height, optional) — The relief the village stands on. Left empty: the sea level.
- `area` (mask, optional) — Where the village may go: over a half. At most 4096 × 4096 blocks. Left empty: the whole terrain.

Outputs:

- `squares` (points) — The squares, the village's first.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `houses` | integer | 18 | 3 to 120 | How many houses (not counting wells, stalls, mills and towers): the village reaches as far as it needs to hold them. |
| `density` | number | 0.6 | 0.2 to 1 | From airy (0.2) to tight (1): how close the plots follow one another along the roads. |
| `spread` | number | 0.5 | 0 to 1 | From a compact hamlet (0) to a village strung out along its roads (1). |
| `flat` | number | 0.7 | 0 to 1 | How much the squares prefer flat land over the area's middle. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "site": { "type": "village.site" }
  }
}
```

### Village roads — `village.roads`

A village's roads: main roads that follow the land between its squares and out of it, side roads off them. Main roads find their way between the squares and toward the area's edge, choosing gentle slopes and dry land; side roads branch off them every few dozen blocks, longer as Spread grows. Type is the blocks they are laid in when the map is applied; Width the main roads' width (0: the pack's).

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

It reads the files its settings name, and follows them when they change.

Inputs:

- `height` (height, optional) — The relief the village stands on. Left empty: the sea level.
- `area` (mask, optional) — Where the village may go: over a half. At most 4096 × 4096 blocks. Left empty: the whole terrain.
- `squares` (points) — The squares, from Village site.

Outputs:

- `roads` (splines) — The roads: main, side, and the squares.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `pack` | text | `` |  | The folder of the village pack: its schematics by type (house/, church/, farm/…) and its village.json. |
| `road` | choice | `theme` | `theme`, `dirt`, `premium`, `stone`, `planks` | The blocks the roads are laid in. `theme`: The blocks the pack's village.json gives its roads. `dirt`: Dirt path and a little coarse dirt. `premium`: Dirt path and gravel, coarse dirt on the edges. `stone`: Cobblestone, andesite and stone bricks, slabs where they climb. `planks`: Spruce and oak planks. |
| `spread` | number | 0.5 | 0 to 1 | From a compact hamlet (0) to a village strung out along its roads (1). |
| `width` | integer | 0 | 0 to 9 | The main roads' width in blocks; 0 keeps the pack's. |
| `theme` | text | `` |  | Which theme of the pack, when it has several: the first one when left empty. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "roads": "roads" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "roads": { "type": "village.roads", "inputs": { "squares": "places" } }
  }
}
```

### Village walls — `village.walls`

What runs round a village, three blocks inside its area: a fence, a hedge, a low wall or ramparts with towers, a gate where a main road crosses. The wall's line follows the area's outline; side roads stop short of it, main roads pass through its gates (Roads out is the roads cut so). With Walls off, it draws no wall and lets the roads through as they are.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

It reads the files its settings name, and follows them when they change.

Inputs:

- `height` (height, optional) — The relief the village stands on. Left empty: the sea level.
- `area` (mask, optional) — Where the village may go: over a half. At most 4096 × 4096 blocks. Left empty: the whole terrain.
- `roads` (splines) — The roads, from Village roads (or Village walls).
- `squares` (points, optional) — The squares, from Village site: the walls go round the village's reach of them. Left empty: round the whole area.
- `buildings` (instances, optional) — The buildings, from Village buildings: the walls go round them, eight blocks out.
- `fields` (footprints, optional) — The fields, kept within the walls too.

Outputs:

- `walls` (splines) — The wall's line, closed.
- `towers` (points) — Its corners, towers and gates.
- `roads` (splines) — The roads, side roads cut at the wall, and the wall's lines: what the Map Output's roads take.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `on` | boolean | true |  | Whether the village has walls. |
| `style` | choice | `wooden-fence` | `wooden-fence`, `spruce-fence`, `post-and-rail`, `hedge`, `flowering-hedge`, `low-stone-wall`, `dry-stone-wall`, `stone-and-fence`, `palisade`, `ramparts` | What runs round it. `wooden-fence`: An oak fence, a post of oak now and then, some with a lantern. `spruce-fence`: A spruce fence on spruce posts. `post-and-rail`: Rails of birch between stripped posts. `hedge`: A hedge of oak leaves two blocks high, an arch over its gates. `flowering-hedge`: A hedge of azalea, flowering here and there. `low-stone-wall`: A cobblestone wall a block high, mossy in places. `dry-stone-wall`: Stones piled one or two high. `stone-and-fence`: A course of cobblestone with a fence on it. `palisade`: Spruce logs three or four high, a beam over its gates. `ramparts`: The theme's ramparts: battlements, towers at the corners and along them. |
| `pack` | text | `` |  | The folder of the village pack: its schematics by type (house/, church/, farm/…) and its village.json. |
| `theme` | text | `` |  | Which theme of the pack, when it has several: the first one when left empty. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "streets": { "type": "village.roads", "inputs": { "height": "relief", "squares": "places" } },
    "walls": { "type": "village.walls", "inputs": { "roads": "streets" } }
  }
}
```

### Village plots — `village.plots`

Plots along both sides of a village's roads, each the size of building it would like and its door to the road. A plot every 9 to 15 blocks along each road, fewer as Density falls; nearer the squares first. Their sizes lean small or large as Small ↔ large asks, and a little larger away from the squares.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

It reads the files its settings name, and follows them when they change.

Inputs:

- `squares` (points) — The squares, from Village site.
- `roads` (splines) — The roads, from Village roads (or Village walls).

Outputs:

- `plots` (footprints) — The plots: each its door, the way it faces, its size class.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `density` | number | 0.6 | 0.2 to 1 | From airy (0.2) to tight (1): how close the plots follow one another along the roads. |
| `size_bias` | number | 0 | -1 to 1 | From small houses (−1) to large houses and manors (+1). |
| `pack` | text | `` |  | The folder of the village pack: its schematics by type (house/, church/, farm/…) and its village.json. |
| `theme` | text | `` |  | Which theme of the pack, when it has several: the first one when left empty. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "plots": { "type": "village.plots", "inputs": { "roads": "streets", "squares": "places" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "streets": { "type": "village.roads", "inputs": { "height": "relief", "squares": "places" } }
  }
}
```

### Village buildings — `village.buildings`

A building of the pack on each plot with room for it, its door to the road: houses, the church by the square, farms with their fields toward the edge. Each plot draws a type by the pack's shares and rules (the church and wells near the square, forges and taverns near the market, farms and towers toward the edge, manors on the heights), then a schematic of the size the plot likes, turned to face the road; a smaller one when it has not the room. Farms keep a field behind them, as often as Fields asks. It stops at Houses houses.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

It reads the files its settings name, and follows them when they change.

Inputs:

- `height` (height, optional) — The relief the village stands on. Left empty: the sea level.
- `area` (mask, optional) — Where the village may go: over a half. At most 4096 × 4096 blocks. Left empty: the whole terrain.
- `squares` (points) — The squares, from Village site.
- `roads` (splines) — The roads, from Village roads (or Village walls).
- `walls` (splines, optional) — The walls' line, from Village walls: kept clear.
- `plots` (footprints) — The plots, from Village plots.

Outputs:

- `buildings` (instances) — The buildings: the pack's schematics placed and turned.
- `fields` (footprints) — The farms' fields, each its crop.
- `roads` (splines) — The roads, side roads cut after their last building (no door opens on the rest).

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `pack` | text | `` |  | The folder of the village pack: its schematics by type (house/, church/, farm/…) and its village.json. |
| `houses` | integer | 18 | 3 to 120 | How many houses (not counting wells, stalls, mills and towers): the village reaches as far as it needs to hold them. |
| `size_bias` | number | 0 | -1 to 1 | From small houses (−1) to large houses and manors (+1). |
| `fields` | number | 1 | 0 to 1 | The share of farms that keep a field. |
| `mill` | choice | `auto` | `auto`, `wind`, `water`, `none` | Which mill the village has. `auto`: A watermill when water is near and the pack has one, else a windmill. `wind`: A windmill, toward the edge. `water`: A watermill by the water. `none`: No mill. |
| `max_slope` | integer | 10 | 1 to 32 | The most a plot's land may rise across it, in blocks. |
| `margin` | integer | 1 | 0 to 8 | Blocks kept free round each building, at least. |
| `theme` | text | `` |  | Which theme of the pack, when it has several: the first one when left empty. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "buildings": { "type": "village.buildings", "inputs": { "plots": "lots", "roads": "streets", "squares": "places" } },
    "lots": { "type": "village.plots", "inputs": { "roads": "streets", "squares": "places" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "structures": "buildings" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "streets": { "type": "village.roads", "inputs": { "height": "relief", "squares": "places" } }
  }
}
```

### Village props — `village.props`

A village's props: market stalls round the square, lampposts and benches along the roads, hay and carts by the farms, fences round the fields. The pack's own props (its props/ and market/ folders) where it has them, Massif's simple ones otherwise; Props sets how many, the market's stalls standing whatever it says. Everything is the buildings and the props together, for the map.

It makes geometry over the whole terrain at once, reading reliefs and masks at the simulations' resolution.

It reads the files its settings name, and follows them when they change.

Inputs:

- `height` (height, optional) — The relief the village stands on. Left empty: the sea level.
- `area` (mask, optional) — Where the village may go: over a half. At most 4096 × 4096 blocks. Left empty: the whole terrain.
- `squares` (points) — The squares, from Village site.
- `roads` (splines) — The roads, from Village roads (or Village walls).
- `walls` (splines, optional) — The walls' line, from Village walls: kept clear.
- `buildings` (instances) — The buildings, from Village buildings.
- `fields` (footprints, optional) — The fields, from Village buildings.

Outputs:

- `props` (instances) — The props.
- `all` (instances) — The buildings, the props and the fields: what the Map Output's structures take.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `pack` | text | `` |  | The folder of the village pack: its schematics by type (house/, church/, farm/…) and its village.json. |
| `props` | number | 0.5 | 0 to 1 | How many props: none (0) to many (1). |
| `theme` | text | `` |  | Which theme of the pack, when it has several: the first one when left empty. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "houses": { "type": "village.buildings", "inputs": { "height": "relief", "plots": "lots", "roads": "streets", "squares": "places" } },
    "lots": { "type": "village.plots", "inputs": { "roads": "streets", "squares": "places" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "structures": "props" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "props": { "type": "village.props", "inputs": { "buildings": "houses", "roads": "streets", "squares": "places" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "streets": { "type": "village.roads", "inputs": { "height": "relief", "squares": "places" } }
  }
}
```

### Village ground — `village.ground`

The relief levelled under a village's buildings and fields, and a mask of what the village takes. Each building's ground is cut or raised to its floor, sloping back to the land over four blocks; each field to its own. The mask is 1 under the buildings, the fields and the roads: keep the forest and the ores' veins out of the village with it.

Inputs:

- `height` (height, optional) — The relief. Left empty: the sea level.
- `buildings` (instances) — The buildings (and props), from the village.
- `fields` (footprints, optional) — The fields.
- `roads` (splines, optional) — The roads.

Outputs:

- `height` (height) — The relief levelled under the village.
- `mask` (mask) — 1 where the village stands.

```json
{
  "nodes": {
    "ground": { "type": "village.ground", "inputs": { "buildings": "houses" } },
    "houses": { "type": "village.buildings", "inputs": { "height": "relief", "plots": "lots", "roads": "streets", "squares": "places" } },
    "lots": { "type": "village.plots", "inputs": { "roads": "streets", "squares": "places" } },
    "out": { "type": "output.map", "inputs": { "height": "ground" } },
    "places": { "type": "points.scatter", "inputs": { "height": "relief" }, "params": { "spacing": 256 } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "streets": { "type": "village.roads", "inputs": { "height": "relief", "squares": "places" } }
  }
}
```

## Volumes

### Relief to volume — `volume.from_height`

The ground of a relief as a volume: matter under its heights, air above. Where volumes start: caves are cut out of it, arches and overhangs added to it, and Volume to relief reads its top back. Its value is the height above the ground in blocks, negative under it.

Inputs:

- `height` (height) — The relief.

Outputs:

- `volume` (density) — Negative under the ground, the height above it elsewhere.

```json
{
  "nodes": {
    "from_height": { "type": "volume.from_height", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "from_height" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Sphere — `volume.sphere`

A ball, or one round each point: a hall to carve, a boulder to add. A ball of Radius blocks at a place of the terrain and a height; given points, one at each instead (its radius times the point's scale, Depth blocks under it): chambers where Scatter put them. Its value is the distance to its surface, negative inside.

Inputs:

- `points` (points, optional) — Where the balls are. Left empty: one ball, at the settings' place.

Outputs:

- `volume` (density) — Negative inside the balls.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `x` | number | 0.5 | -1 to 2 fraction of the terrain's side | Where it is, west to east across the terrain. In fraction of the terrain's side. Usually 0 to 1. |
| `z` | number | 0.5 | -1 to 2 fraction of the terrain's side | Where it is, north to south across the terrain. In fraction of the terrain's side. Usually 0 to 1. |
| `y` | number | 20 | -2048 to 4096 blocks | The height of its middle, in blocks. Usually -64 to 320. |
| `radius` | number | 16 | 0 to 4096 blocks | In blocks. Usually 0 to 128. |
| `squash` | number | 1 | 0.1 to 4 | Its height against its width: under 1, a flat hall. |
| `depth` | number | 0 | 0 to 4096 blocks | Given points, how far under them the balls' middles lie. In blocks. Usually 0 to 256. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "sphere" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "sphere": { "type": "volume.sphere" }
  }
}
```

### Box — `volume.box`

A box with rounded edges: a room, a gallery, a block of rock. A box of Width × Height × Length blocks at a place of the terrain and a height, turned about the vertical and rounded at its edges. Its value is the distance to its surface, negative inside.

Outputs:

- `volume` (density) — Negative inside the box.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `x` | number | 0.5 | -1 to 2 fraction of the terrain's side | Where its middle is, west to east across the terrain. In fraction of the terrain's side. Usually 0 to 1. |
| `z` | number | 0.5 | -1 to 2 fraction of the terrain's side | Where its middle is, north to south across the terrain. In fraction of the terrain's side. Usually 0 to 1. |
| `y` | number | 20 | -2048 to 4096 blocks | The height of its middle, in blocks. Usually -64 to 320. |
| `width` | number | 32 | 0 to 4096 blocks | West to east, in blocks. Usually 0 to 256. |
| `height` | number | 16 | 0 to 4096 blocks | Bottom to top, in blocks. Usually 0 to 256. |
| `length` | number | 32 | 0 to 4096 blocks | North to south, in blocks. Usually 0 to 256. |
| `turn` | number | 0 | -180 to 180 degrees | Turned about the vertical. In degrees. |
| `rounding` | number | 2 | 0 to 4096 blocks | The radius of its rounded edges. In blocks. Usually 0 to 32. |

```json
{
  "nodes": {
    "box": { "type": "volume.box" },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "box" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Tube — `volume.tube`

A tunnel along lines: a cave that follows a drawn path, a lava tube, a mine. A round tunnel of Radius blocks along each line (its width, when Radius is 0), Depth blocks under the line's points, wider and narrower along its length by Variation. Draw the path, or give the splines of a river or a road to dig under. Its value is the distance to the tunnel's wall, negative inside.

Inputs:

- `splines` (splines, optional) — The lines to follow. Left empty: the line drawn in Path.

Outputs:

- `volume` (density) — Negative inside the tunnels.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `path` | curve | none | each `x`, `z` | The line the tunnel follows, when no splines are given (x and z across the terrain). |
| `y` | number | 20 | -2048 to 4096 blocks | The height of the drawn path. In blocks. Usually -64 to 320. |
| `radius` | number | 4 | 0 to 4096 blocks | In blocks; 0: half each line's width. Usually 0 to 32. |
| `depth` | number | 0 | 0 to 4096 blocks | How far under the lines' points the tunnel runs. In blocks. Usually 0 to 256. |
| `variation` | number | 0.3 | 0 to 1 | How much wider and narrower it gets along its length. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "tube" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "tube": { "type": "volume.tube", "params": { "path": [{ "x": 0.2, "z": 0.55 }, { "x": 0.5, "z": 0.45 }, { "x": 0.8, "z": 0.5 }] } }
  }
}
```

### Noise volume — `volume.noise`

Blobs of 3D noise taking a share of space: pockets, sponge-like rock, floating islands. 3D gradient noise of three octaves, cut so that the volume takes Share of space, in blobs about Scale blocks across (flatter as Squash falls). Limit it to a band of heights or a mask with Limit volume, carve it from the ground or add it above.

Outputs:

- `volume` (density) — Negative inside the blobs, about in blocks.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `share` | number | 0.2 | 0 to 1 | The share of space the blobs take. |
| `scale` | number | 48 | 0 to 4096 blocks | About how large a blob is, in blocks. Usually 0 to 256. |
| `squash` | number | 0.6 | 0.1 to 4 | Their height against their width. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "noise": { "type": "volume.noise" },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "noise" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Cave noise — `volume.caves`

The game's noise caves as a volume — chambers with pillars, winding tunnels, noodles — between two heights, where a mask says. The noise the game carves its caves from since 1.18, as a volume to shape further: cheese chambers with pillars, spaghetti tunnels and noodles, each with its density and size, fading out toward Lowest and Highest and where the mask falls. Unlike a Cave layer, it has no roof, aquifers or decoration: combine it with other volumes (keep it under a relief with Combine ▸ Intersect, carve it along a band of strata with a mask), then carve it through the Map Output's Volume carve.

Inputs:

- `mask` (mask, optional) — Where the caves go, from 0 to 1. Left empty: 1 everywhere.

Outputs:

- `volume` (density) — Negative in the caves, about in blocks.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `cheese` | number | 0.5 | 0 to 1 | How much of the rock the chambers take. |
| `spaghetti` | number | 0.5 | 0 to 1 | How many winding tunnels. |
| `noodles` | number | 0.3 | 0 to 1 | How many thin tunnels. |
| `low` | number | -56 | -2048 to 4096 blocks | The lowest height the caves reach. In blocks. Usually -64 to 320. |
| `high` | number | 48 | -2048 to 4096 blocks | The highest height they reach. In blocks. Usually -64 to 320. |
| `size` | number | 1 | 0.5 to 2 | How large they are (1: as the game carves them). |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "caves": { "type": "volume.caves" },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "caves" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Combine volumes — `volume.combine@2`

Volumes as one: their union, one without the others, or what they share, with a smooth seam if asked. The booleans of solids, over as many volumes as needed: connect them to A, B and on, a new empty input appearing as the last one is connected. Each input after A combines with what is above it by the node's Operation, or one of its own: Union joins caves into one network; Subtract cuts it out (a cave out of the ground, a doorway out of a wall); Intersect keeps only what they share. Smoothness rounds where they meet, over that many blocks.
- `in.<name>` (density, optional) — A volume, in the order of the letters.

Outputs:

- `volume` (density) — The volumes combined.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `op` | choice | `union` | `union`, `subtract`, `intersect` | How each input combines with the ones above it, unless it has an operation of its own. `union`: Both: what is inside either. `subtract`: A without B: B cut out of A. `intersect`: Only what is inside both. |
| `smooth` | number | 0 | 0 to 4096 blocks | Over how many blocks the seams are rounded. Usually 0 to 32. |

```json
{
  "nodes": {
    "combine": { "type": "volume.combine@2", "inputs": { "in.1": "ground", "in.2": "ground" } },
    "ground": { "type": "volume.from_height", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "combine" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Shape volume — `volume.shape`

A volume grown or shrunk, and roughened: rock walls that are not smooth. Grow pushes the surface out by that many blocks (negative: in); Roughness moves it in and out by up to that many blocks with 3D noise of Roughness scale, so that carved halls and tunnels get the uneven walls of real caves.

Inputs:

- `volume` (density) — The volume.

Outputs:

- `volume` (density) — Grown and roughened.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `grow` | number | 0 | -64 to 64 blocks | Blocks the surface moves out (in when negative). |
| `roughness` | number | 2 | 0 to 4096 blocks | How far the noise moves the surface, in blocks. Usually 0 to 16. |
| `scale` | number | 8 | 0 to 4096 blocks | How large the bumps are, in blocks. Usually 0 to 64. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "ground": { "type": "volume.from_height", "inputs": { "height": "relief" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "shape" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "shape": { "type": "volume.shape", "inputs": { "volume": "ground" } }
  }
}
```

### Limit volume — `volume.limit`

A volume kept between two heights, or under the ground, and where a mask says. Keeps a volume between Lowest and Highest and where the mask is over one half, fading it out over Fade blocks; with Under the ground and a relief, also at least Cover blocks under its surface, so that caves never break through it.

Inputs:

- `volume` (density) — The volume.
- `mask` (mask, optional) — Where it is kept. Left empty: everywhere.
- `height` (height, optional) — The relief, for Under the ground. Left empty: none.

Outputs:

- `volume` (density) — The volume, kept where asked.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `low` | number | -64 | -2048 to 4096 blocks | The lowest height it reaches. In blocks. Usually -64 to 320. |
| `high` | number | 320 | -2048 to 4096 blocks | The highest height it reaches. In blocks. Usually -64 to 320. |
| `fade` | number | 4 | 0 to 4096 blocks | Over how many blocks it thins out at its limits. Usually 0 to 32. |
| `under` | boolean | true |  | Keeps it under the relief given. |
| `cover` | number | 4 | 0 to 4096 blocks | Blocks of ground kept over it, under the relief. Usually 0 to 64. |

```json
{
  "nodes": {
    "ground": { "type": "volume.from_height", "inputs": { "height": "relief" } },
    "limit": { "type": "volume.limit", "inputs": { "volume": "ground" } },
    "out": { "type": "output.map", "inputs": { "height": "relief", "volume.carve": "limit" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Cave layer — `caves.layer`

Caves as the game carves them since 1.18 — chambers, tunnels, noodles, ravines, water and lava — where a mask says. One of the map's cave layers, made by the graph: its settings are the Caves tool's, and the mask says where its caves go (they thin out where it falls). Connect it to the Map Output's Caves; Apply adds or updates the layer, marked as the graph's, and the map carves it as it carves painted caves: sealed aquifers, lava under the lava floor, cave biomes and decoration on export. Several layers go through Merge cave layers.

Inputs:

- `mask` (mask, optional) — Where the caves go, from 0 to 1. Left empty: 1 everywhere.

Outputs:

- `layer` (layer) — The cave layer, and how much of each place it takes.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `amount` | number | 1 | 0 to 1 | How much of the masked area takes the layer: lower, its caves are fewer and patchier. A field connected to the input `@amount` drives it place by place. |
| `cheese` | boolean | true |  | Large chambers with pillars of rock standing in them (the game's cheese caves). |
| `cheese_density` | number | 0.5 | 0 to 1 | How much of the rock the chambers take. |
| `spaghetti` | boolean | true |  | Long winding tunnels (the game's spaghetti caves). |
| `spaghetti_density` | number | 0.5 | 0 to 1 | How many tunnels. |
| `noodles` | boolean | true |  | Thin tunnels, many of them. |
| `noodles_density` | number | 0.5 | 0 to 1 | How many noodles. |
| `ravines` | boolean | true |  | Long, deep, narrow cuts. |
| `ravines_density` | number | 0.3 | 0 to 1 | How many ravines. |
| `low` | number | -56 | -2048 to 4096 blocks | The lowest height the caves reach, in blocks. Usually -64 to 320. |
| `high` | number | 319 | -2048 to 4096 blocks | The highest height tunnels and noodles reach; the roof keeps them under the ground. In blocks. Usually -64 to 320. |
| `chambers_high` | number | 54 | -2048 to 4096 blocks | The highest height chambers and ravines reach: under the sea level, as in the game. In blocks. Usually -64 to 320. |
| `roof` | integer | 6 | 0 to 64 | Blocks of rock kept over the caves under the ground's surface, save at the entrances. |
| `openings` | number | 0.15 | 0 to 1 | The share of the land where caves may open to the sky. |
| `cheese_size` | number | 1 | 0.5 to 2 | How large the chambers are (1: as the game carves them). |
| `spaghetti_size` | number | 1 | 0.5 to 2 | How wide and long the tunnels are. |
| `noodles_size` | number | 1 | 0.5 to 2 | How wide the noodles are. |
| `ravines_size` | number | 1 | 0.5 to 2 | How long and deep the ravines are. |
| `aquifers` | boolean | true |  | Water and lava lakes at their own levels, sealed from each other by walls of rock as the game seals them. |
| `aquifer_density` | number | 0.35 | 0 to 1 | The share of the rock's zones holding water or lava. |
| `aquifer_size` | number | 1 | 0.5 to 2 | How large a zone of one level is (1: 48 blocks across, 24 high). |
| `water_high` | number | 56 | -2048 to 4096 blocks | The highest level an aquifer fills to. In blocks. Usually -64 to 320. |
| `lava` | number | 0.35 | 0 to 1 | The share of the flooded zones under Lava under holding lava rather than water. |
| `lava_under` | number | 0 | -2048 to 4096 blocks | Lakes of lava only below this height. In blocks. Usually -64 to 320. |
| `lava_floor` | boolean | true |  | Caves under Lava floor height are full of lava, whatever their zone (the game's lava under y −54). |
| `lava_floor_y` | number | -54 | -2048 to 4096 blocks | The top of the lava floor. In blocks. Usually -64 to 320. |
| `seed` | seed | — | 0 to 4294967295 | Another seed gives another variation of the same settings. Left out, it comes from the node's name. |

```json
{
  "nodes": {
    "layer": { "type": "caves.layer" },
    "out": { "type": "output.map", "inputs": { "caves": "layer", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Cave biome — `caves.biome`

A cave biome — lush, dripstone or deep dark — between two heights, where a mask says. Paints a cave biome in the rock between Lowest and Highest where the mask says, as the Cave biome tool paints it: the caves there take its decoration on export (moss and vines, dripstone, sculk). Connect it to the Map Output's Cave biomes; several go through Merge cave layers. Apply adds the biome where the graph gives it and leaves the rest of the map's cave biomes as they are.

Inputs:

- `mask` (mask, optional) — Where the biome goes, from 0 to 1. Left empty: 1 everywhere.

Outputs:

- `layer` (layer) — The biome, and how much of each place it takes.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `biome` | choice | `lush` | `lush`, `dripstone`, `deep_dark` | The cave biome. `lush`: Moss, azaleas, cave vines with glow berries, dripleaves over clay pools, spore blossoms. `dripstone`: Dripstone blocks, stalactites and stalagmites. `deep_dark`: Sculk, sensors, shriekers and catalysts (Minecraft 1.19 and later). |
| `low` | number | -64 | -2048 to 4096 blocks | The lowest height it fills, in blocks. Usually -64 to 320. |
| `high` | number | 40 | -2048 to 4096 blocks | The highest height it fills, in blocks. Usually -64 to 320. |
| `amount` | number | 1 | 0 to 1 | How much of the masked area takes it. A field connected to the input `@amount` drives it place by place. |

```json
{
  "nodes": {
    "biome": { "type": "caves.biome" },
    "out": { "type": "output.map", "inputs": { "cave_biomes": "biome", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

### Merge cave layers — `caves.merge@2`

Cave layers (or cave biomes) as one: each place takes the strongest, or, for cave biomes, all of them at their own heights. For a map with several kinds of caves (shallow tunnels everywhere, deep chambers under the mountains) or several cave biomes: connect them to A, B and on, a new empty input appearing as the last one is connected, and feed the Map Output's Caves or Cave biomes. A column holds one cave layer; with Both, cave biomes at different heights stack in a column.
- `in.<name>` (layer, optional) — A cave layer or cave biome, all of the same kind.

Outputs:

- `layer` (layer) — The strongest at each place.

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `mode` | choice | `stronger` | `stronger`, `both` | How layers given at the same place merge. `stronger`: Each place takes the stronger of the two, B where they are equal: for cave layers, and for cave biomes at the same heights. `both`: Cave biomes only: where both are given, both are painted, each between its own heights (deep dark low down, lush caves above it). |

```json
{
  "nodes": {
    "caves": { "type": "caves.layer" },
    "merge": { "type": "caves.merge@2", "inputs": { "in.1": "caves", "in.2": "caves" } },
    "out": { "type": "output.map", "inputs": { "caves": "merge", "height": "relief" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } }
  }
}
```

## Outputs

### Map output — `output.map`

What the graph gives the map: its ground, water, surface, climate, life, underground and masks, each input optional. The graph's final node, like a material output in Blender: one node with an input for each thing the map can take. Connect only what the graph makes; an input left empty keeps what the map has (or takes the default it shows). A graph can keep several Map Outputs to compare variants: the one marked Active is used.

Inputs:

- `height` (height, optional) — The ground's height, in blocks. Left empty: the map's ground as it is.
- `water` (height, optional) — The surface of rivers and lakes, in blocks: where it lies above the ground, water fills up to it. Left empty: none: the graph's sea, if it has one (its settings' Sea), else no water.
- `albedo` (color, optional) — The colour of the ground, for the preview. When Terrain is left empty, Apply lays the blocks of the node that made it (a SatMap's Terrain), else the blocks nearest to it. Left empty: none.
- `terrain` (terrain, optional) — The terrain (the block material) of each column. Left empty: the Terrain of the node feeding Albedo (a SatMap's blocks), else the blocks nearest to Albedo's colours, else the map's terrains.
- `biome` (biome, optional) — The game's biome of each column. Left empty: from Temperature and Humidity when given, else the map's biomes.
- `temperature` (mask, optional) — The climate's temperature: 0 is −30 °C, 1 is +45 °C. Left empty: none.
- `humidity` (mask, optional) — How wet the climate is, from 0 to 1. Left empty: none.
- `level.1.top` (height, optional) — The top of a level of rock over the ground (a Solid level of its own): floating islands, overhangs, arches. Left empty: none.
- `level.1.bottom` (height, optional) — The underside of that level: where it is above the ground, the void lies between. Left empty: none.
- `level.1.color` (color, optional) — The colour of that level's rock: the blocks nearest to it are chosen, from the Albedo palette. Left empty: the colour of the rock.
- `level.2.top` (height, optional) — The top of a level of rock over the ground (a Solid level of its own): floating islands, overhangs, arches. Left empty: none.
- `level.2.bottom` (height, optional) — The underside of that level: where it is above the ground, the void lies between. Left empty: none.
- `level.2.color` (color, optional) — The colour of that level's rock: the blocks nearest to it are chosen, from the Albedo palette. Left empty: the colour of the rock.
- `level.3.top` (height, optional) — The top of a level of rock over the ground (a Solid level of its own): floating islands, overhangs, arches. Left empty: none.
- `level.3.bottom` (height, optional) — The underside of that level: where it is above the ground, the void lies between. Left empty: none.
- `level.3.color` (color, optional) — The colour of that level's rock: the blocks nearest to it are chosen, from the Albedo palette. Left empty: the colour of the rock.
- `level.4.top` (height, optional) — The top of a level of rock over the ground (a Solid level of its own): floating islands, overhangs, arches. Left empty: none.
- `level.4.bottom` (height, optional) — The underside of that level: where it is above the ground, the void lies between. Left empty: none.
- `level.4.color` (color, optional) — The colour of that level's rock: the blocks nearest to it are chosen, from the Albedo palette. Left empty: the colour of the rock.
- `cover` (layer, optional) — The ground cover layer of each column (grass, flowers, moss…), by its number among the world's covers, and how strongly. Left empty: the map's.
- `objects` (layer, optional) — The object layer of each column (trees, rocks…), and how dense. Left empty: the map's.
- `understory` (layer, optional) — The understory layer of each column (bushes, ferns…), and how dense. Left empty: the map's.
- `pockets` (layer, optional) — The pocket layer of each column (ores, clay, gravel in the rock), and how strongly. Left empty: the map's.
- `caves` (layer, optional) — The caves of each column, from Cave Layer nodes: its first plane is the key of a Cave Layer node's settings (not a number among the map's layers), its second how much of the area the layer takes. Apply makes each node's layer one of the map's, marked as the graph's. Left empty: the map's.
- `cave_biomes` (layer, optional) — Cave biomes (lush, dripstone, deep dark) between their heights, from Cave Biome nodes: its first plane is the key of a Cave Biome node's settings (or of two merged with Both), its second how much of the area takes them. Left empty: the map's.
- `annotations` (layer, optional) — The annotation colour of each column. Left empty: the map's.
- `structures` (instances, optional) — Buildings, villages and the game's structures to place, each built on the generated ground; a re-Apply replaces those the graph placed, never those placed by hand. Left empty: none.
- `forest` (points, optional) — Trees to stand, from a Forest node: Apply grows each species with the tree generator and stands them on the ground as written; a re-Apply replaces those the graph stood. Left empty: none.
- `roads` (splines, optional) — Roads and paths laid along their lines, with their width and kind. Left empty: none.
- `volume.carve` (density, optional) — A volume cut out of the ground: where its value (about the distance to its surface, in blocks) is negative, air, written into the map's sculpted blocks. Left empty: none.
- `volume.add` (density, optional) — A volume of rock added: where its value (about the distance to its surface, in blocks) is negative, rock of the column's terrain (arches, overhangs, floating rock), written into the map's sculpted blocks. Left empty: none.
- `mask.flow` (mask, optional) — Where water runs, written to the map as the mask “flow”. Left empty: none.
- `mask.wear` (mask, optional) — Where the ground was worn away, written as the mask “wear”. Left empty: none.
- `mask.deposition` (mask, optional) — Where sediment settled, written as the mask “deposition”. Left empty: none.
- `mask.snow` (mask, optional) — Where snow lies, written as the mask “snow”. Left empty: none.
- `mask.<name>` (mask, optional) — Any other mask, written to the map under its name (mask.moss writes “moss”).

| Setting | Kind | Default | Range | What it does |
|---|---|---|---|---|
| `active` | boolean | true |  | Whether the map takes this output, when the graph has several. |
| `albedo_palette` | choice | `natural` | `natural`, `rock`, `desert`, `snowy`, `every` | The blocks Albedo and the levels' colours turn into. `natural`: Soils, stone, sand, snow: the blocks of a natural landscape. `rock`: Stones only. `desert`: Sands, sandstones, terracottas. `snowy`: Snow, ice, pale stone. `every`: Every full block of the game. |
| `paint_biomes` | boolean | false |  | Paints the ground to suit the biomes: sand in the deserts, snow in the tundra. |
| `heights` | choice | `proportions` | `proportions`, `range` | How the graph's heights stand in the world. Its heights are shares of the terrain's height range, its lengths of its side, so that it keeps its look whatever the map's size. `proportions`: The terrain's heights shrunk about the sea level as much as its width when Apply lays it over a smaller map, so that its slopes stay as steep and what stood over the sea still does; never stretched taller than its own (a world stops at 320). `range`: The terrain's height range from Ground from to Ground to, whatever the map's size (graphs made before 1.5.2: 0 to 320, a unit a block). |
| `y_min` | number | 0 | -64 to 320 blocks | With World range: the world height the bottom of the terrain's height range (0 %) stands at. In blocks. |
| `y_max` | number | 320 | -64 to 320 blocks | With World range: the world height the top of the terrain's height range (100 %) stands at; lower it for a gentler relief. In blocks. |

```json
{
  "nodes": {
    "colours": { "type": "color.gradient", "inputs": { "in": "relief" } },
    "out": { "type": "output.map", "inputs": { "albedo": "colours", "height": "relief", "mask.rock": "slopes" } },
    "relief": { "type": "noise.fbm", "params": { "height": 250, "scale": 1500 } },
    "slopes": { "type": "mask.slope", "inputs": { "height": "relief" } }
  }
}
```
