# A terrain's resolution, apart from its size in blocks

Status: built for 1.5 (branch `viewer-uncapped`).

## What it is

The Terrain side is a tool of its own: many make terrains only to look at
them or to take them to Blender, Gaea or Houdini. A terrain's **Terrain
size** is its own scale in blocks (4,096 unless set, a power of two), what
every length in the graph is measured against: the map never sets it, and
Apply stretches the terrain over the map (or lays it at its own scale, in
Apply's menu). Its **Resolution** (the Generator Viewer's) is its detail,
how many samples a side it is computed with: 1K, 2K and 4K over 4,096
blocks are 1,024, 2,048 and 4,096 samples exactly. The two are apart:

- The Generator Viewer makes the resolution it is asked for, whatever the
  Terrain size: 16K over a terrain of 1,024 blocks is 16,384 samples a side,
  16 a block. Its resolution reads what was asked, with no arrow.
- It makes less only when this computer's memory cannot give what is asked
  for this graph, or past 32 samples a block (32K over 512 blocks makes
  16K): then it reads **32K → 16K**, and its tooltip says why.
- **Height map: Save…** (in the arrow beside Apply) saves the terrain at the
  viewer's Resolution when it is finer than the terrain's blocks; Auto, or a
  Resolution no finer than the blocks, saves a sample a block, as before and
  byte for byte the same.
- Apply, Live, the map, its 3D view, caves, volumes and villages stay a
  sample a block. Nothing changes in the Minecraft export.
- Mountains, noise and erosion keep their size in blocks: a finer level is
  the same terrain sampled more finely, never a different one.

## How

### Levels finer than a block

`massif_terrain::space`: a level of detail is now an `i8` (`space::Lod`), a
sample every `2^lod` blocks. Level 0 is a sample a block, as before; levels
under it, down to `MIN_LOD` = −5 (32 samples a block), are finer.

- `Space::spacing(lod)` is `2^lod` (exact in f64), `Space::samples(lod)`
  `size · 2^−lod` under 0. Every kernel turns samples into blocks through
  `spacing()`, so noise, shapes, masks and simulations follow by themselves.
  Relative shifts between levels (`Rect::at_lod`, the multigrids) take the
  difference of two levels, never negative where used.
- `Space::lod_for(max)` still stops at a block: Apply, Live, the map's
  views and thumbnails ask for it as before. `Space::lod_for_fine(max)`
  goes down to `MIN_LOD`: the viewer and the height maps saved use it.
- Levels of a block and coarser are what they were: every sample lies
  where it lay and is computed from the same spacing. Nothing that used
  level 0 as "a block" had to move, which is why the levels are signed
  rather than shifted by a constant (the first design).
- Map inputs read finer than a block take the block each sample lies in.
- `Compiled::fine`: a graph made `fine` runs its simulations finer than a
  block when its Simulation resolution is more than the terrain's size
  (`sim_lod` uses `lod_for_fine`); others stop at a block. Only the
  viewer's graph and the height maps' are made fine, so Live and Apply
  never run a simulation finer than they did. Live's own compiled graph is
  not lent to a viewer that asks finer than the blocks.
- The simulations run whole at most at 8K (the viewer's `SHOWN_MAX`);
  finer, the refining ones refine window by window, as on a large terrain.
- Memory: `viewer::memory_gb_with(made, sims, planes)` counts the picture's
  samples and the simulations' planes apart. When both at the picture's
  resolution would not fit, the simulations go coarser (halved down to 1K,
  `sims_fitting`) and the picture keeps what was asked: shapes, noise and
  colours at the resolution asked, simulations as fine as the memory left
  holds. The legend says it: **8K · simulations 4K**.
- The resolution never changes the terrain's extent. Before, a resolution
  finer than the terrain offered to raise the **Terrain size** to match;
  that made the graph cover more blocks, so shapes drawn in blocks (a
  caldera of 1,350 blocks made for 4,096) shrank to a corner of the view.
  The offer is gone: the Terrain size changes only when set.
- The 3D view: a relief goes to the graphics card a band a frame. Meanwhile
  the relief before is drawn with its own samples, size and range; drawn
  with the new one's, it showed as a needle or spikes until the upload ended.

### Measured

`tests/fine_levels.rs`: over a terrain of 1,024 blocks, a range and an fBm
noise at 1, 4 and 16 samples a block give the very same heights where their
samples meet (mean difference 0.000 block), with more detail finer (rms
Laplacian 0.17, 0.42, 1.82 a block² for the range). Stream erosion v3 over
128 blocks at 1, 4 and 16 a block stays within 0.04 block of the block
level on a relief of 6.7 blocks. Levels 0, 1 and 3 of a graph made `fine`
are byte for byte those of one that is not.

A caldera filling a terrain of 2,048 blocks, made at 1K and at 4K
(`a_caldera_fills_its_terrain_at_every_resolution`): the 4K one brought
down to 1K is 0.07 block from it on a relief of 176, its rim at the same
sample, 350 blocks from the middle.

The Generator Viewer in 3D on Caldera (its package graph, 12 simulation
planes), on an M-series Mac of 16 GB, other sessions running:

| Terrain size | Resolution | Made (simulations) | Time (CPU) | Memory at most |
|---|---|---|---|---|
| 1,024 | 1K | 1K (1K) | 1.5 s (7 s) | 0.43 GB |
| 4,096 | 1K | 1K (1K) | 2.1 s (7 s) | 0.44 GB |
| 4,096 | 8K | 8K (4K) | 166 s (654 s) | 4.3 GB |
| 4,096 | 16K, 32K | by regions (4K) | over 15 min | 5.4, 5.6 GB |
| 11,008 | 8K | 5,504 (5,504) | 58 s (158 s) | 6.2 GB |

Before, 8K over 4,096 blocks made 4K (made at a sample a block at most).
At 16K and 32K the erosion refines region by region at 4 and 8 samples a
block and had not finished in 15 minutes: those levels are made, but slow
for a graph this heavy.

## Terrains of 16K and more, computed rather than enlarged

Status: measured 2026-12-08; refinement of thermal erosion built.

A terrain larger than its simulations' level (Apply: 4,096; the viewer:
8,192, or the Simulation resolution) is made in three ways at once:

- **Local nodes** (noise, shapes, masks, adjustments, colours) are computed
  at every level: a 16K terrain has 16K of their detail.
- **Refining simulations** run whole at the simulations' level, then again
  over windows of 2,304² at the level asked (`Engine::window`), their whole
  result giving each window its large shapes and the window its detail. The
  windows overlap by 128 samples and are blended. These are Erosion (v3),
  Micro erosion, Rock slide, Rivers, Lakes and, since this change, Thermal
  erosion.
- **The other simulations** are enlarged from the simulations' level
  (bicubic, their change added to their input's fine relief).

### Measured (M-series Mac, 16 GB)

| Caldera, Apply | Windows | Time (CPU) | Memory at most |
|---|---|---|---|
| 8,192 | 64, each once | 497 s (899 s) | 4.0 GB |
| 9,088 | 100, each once | 422 s (786 s) | 4.1 GB |
| 16,384 | 256, each once | 609 s (2,018 s) | 5.7 GB |

The cache holds the refinement windows: Apply raises it to half the
computer's memory (8ce13981). A row of Apply's windows reads two rows of
refinement windows, so the windows held are a few rows' worth, not the whole
terrain's: memory grows with the terrain's side, not its area. The viewer
makes terrains past 8K by regions of 4,096² (`eval::by_regions`), each
brought down to the 8K picture.

### What is left, in order

1. **More simulations refine.** Each one a `RefineFn`: the local ones
   (Thermal erosion, done; Wind and Particle erosion, Deposit) start from the
   whole result brought to the window and run again at the window's spacing.
   The ones that carry water across the whole terrain (Stream erosion v1/v2,
   Flow, Glaciers, Sea) keep their whole run's paths: their refinement only
   sharpens the beds along the paths the whole run found.
2. **Parallel windows.** Windows run one after another (Caldera at 16K:
   2,018 s of CPU in 609 s, about three cores busy). Making the windows of a
   row side by side, as many as half the memory allows, would bring Caldera at
   16K to about 4 minutes.
3. **32K behind a memory check.** At 32K a row of windows is 14 windows
   a refining node; with four refining nodes and three planes a window, about
   2.5 GB. Apply checks it against half the memory before starting and says
   so rather than swapping.
4. **Windows on disk past the memory.** Above that, the windows of rows
   already passed are written to a scratch file (one file a node, 2,304²
   f32 per window) and mapped back when a later row reads them, so that no
   window is made twice.
5. **Progress.** Apply's bar counts Apply's windows, not the refinement
   windows they wait on: it shows 74 % when a 16K Apply ends. It should
   count the refinement windows made over those to make.
