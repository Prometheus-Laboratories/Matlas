# Terrain graphs

[← Back to the README](../README.md)

The **Terrain** side of Massif makes landscapes from nodes, in the spirit of Gaea and World Machine: shapes, erosion, rivers, climate, caves and villages wired into a graph, seen lit in a viewer, then written into the map. Switch to it at the top left of the window.

Its **Generator** workspace holds the **Terrain Generator** of 1.2, four panels that work together: the **Node Library**, the **Generator Viewer**, the **Generator Graph** and **Node Properties**. The first pages below are about it. A graph can also be written as text, in [MassifScript](massifscript.md).

The Terrain Generator is Massif's only generator. A map made with the generator of earlier versions, the classic graph, opens with that graph converted into the Terrain Generator's, node by node (see [Graphs of earlier versions](#graphs-of-earlier-versions)).

Every node and every setting is listed in [terrain-nodes.md](terrain-nodes.md).

## The Terrain Generator

The Terrain side opens on the **Generator** workspace, its panels marked **Experimental** while the generator finds its way. The samples and templates of the home screen open there, with their graph and its preview, and the World side only when you go to it (Apply, or the side switch).

[![Annotated generator with an alpine preview above the connected terrain nodes.](assets/workspaces/terrain-generator.webp)](assets/workspaces/terrain-generator.webp)

Follow the connections beneath the preview to see how each node contributes to the alpine terrain. [View full size](assets/workspaces/terrain-generator.webp).

The four panels are laid out as one, and like every panel of Massif each can be moved, swapped, put in tabs, floated in a window of its own or closed, and chosen again from any area's panel chooser, in its **Terrain** section:

- **Node Library**, on the left: the generator's nodes by category, to search and add. A node clicked lands in the middle of the graph's view; dragged, where it is dropped. Nodes are sorted by what they do (Shapes, Simulate, Colours, Masks, Structures, Outputs…); Massif's composites stand first in their topic's section, marked with the composite icon (Alpine Range with the Shapes, the Village Generator with the Structures), and the world's own composites and those installed from the Workshop under **Custom nodes**, a heading per pack (a pack's SatMap palettes there too, as **SatMap → name**, adding a SatMap set to the palette), in the order the Asset Library's **Nodes** tab sets (where packs are also hidden and renamed, and their composites opened).
- **Generator Viewer**, top middle: the selected node's terrain, or the Map Output's, lit, in 2D or 3D, with **Live** and **Apply to map** (see [The Generator Viewer](#the-generator-viewer)).
- **Generator Graph**, below it: the nodes and their wires, with the **Script** pane (MassifScript) and a status line at its foot: what is computing, how long the last picture took, the graphics card, the cache (see [The generator graph](#the-generator-graph)).
- **Node Properties**, on the right: the selected node's settings, or the graph's own when no node is selected (see [Node settings](#node-settings)).

They work together wherever they are: selecting a node in the graph shows its settings and its terrain, and undo over any of them undoes the graph's last change. Several Generator Graph panels can be open at once, each with its own place and zoom on the same graph (one can show the top of a large graph, another its bottom); they share the selection, and the map keeps each panel's view. The graph is saved with the world.

![The Terrain side's Generator workspace: Node Library, Viewer, Graph and Node Properties, the Alpine Range composite selected](images/generator-workspace.png)

### What a graph makes

A graph ends in one **Map Output**, like Blender's
Material Output: one node with an input for each thing the map can take —
Height, Water, Albedo (the colour of the ground), Terrain, Biome,
Temperature and Humidity, Vegetation, Caves, four layers of rock (with their
colours) and any mask (`mask.snow`, `mask.flow`, `mask.<name>`). Each input is
optional and says what it stands for when left empty. Sockets have types, in
colours: heights, masks (0 to 1), colours, vectors (wind), terrains and
biomes; a height and a mask feed each other, a colour feeds a number by its
brightness, a number a colour as a grey.

### Nodes

Shapes a mountain map is made of (ranges along a drawn crest,
peaks placed by hand, alpine and rounded massifs, volcanoes, mesas, canyons,
glacial valleys, fault scarps, dunes, karst, craters, islands, archipelagos
along a chain, coastlines), adjustments (levels, curves, terraces, strata,
folds, warps, sharpening, transforms), simulations (thermal and stream
erosion, water flow), climate (temperature with height and sunny slopes, wind
shaped by the relief, rainfall with rain shadows, humidity, the game's
biomes on Whittaker's diagram), masks of what the relief is (slope, height,
curvature, facing, sunlight, openness, snow, wetness, distance, region), colours
(gradients from nature, mixes) and terrains (layers by masks). Positions are
fractions of the terrain, distances and heights blocks. Every node and
setting is listed in [terrain-nodes.md](terrain-nodes.md).

### Region: a basin's own outline

**Region** (Masks) follows a basin's real outline rather than a circle. Its
**Seeds** are placed on the Generator Viewer: with the node selected, click
the terrain (in 2D, or on the 3D relief) to add one, drag one to move it,
right-click one to take it away. With no seed it grows from the middle of
the terrain. It reads its **Height** input at the scale of **Rim width**, so
that gullies and notches narrower than the rim do not cut it: water rising
from the seeds fills the basin up to its pour point, the lowest saddle of
the rim, and the region is that lake and all that rises from it, up to the
crest that rings it. A crater or a caldera thus stops on its rim's crest all
round, its outer slopes and the valleys beyond its notches left out, and its
outline is one closed line, smooth at that scale; a seed in a valley takes
the valley up to its ridges. **Keep** says what the mask covers: **Floor**, the bottom of the
basin (its lowest **Floor share** of the depth, a quarter at first);
**Inside**, the floor and the inner walls up to the crest; **Rim**, a band
**Rim width** blocks wide astride the crest; **Outside**, everything beyond
it. **Fade** softens the edge over that many blocks (0: sharp). While the
node is selected, the viewer draws the outline of what it keeps, in 2D and
on the 3D relief. In MassifScript it is `RegionMask`, or `Basin` and
`Watershed`: `RegionMask(height, seeds: [{ x: 0.5, z: 0.5 }], keep: "rim")`.

### Light primitives, Transform and Combine

As in Gaea, a landscape can be built from a few light pieces rather than
one heavy node. **Mountain** makes one mountain in the middle of the
terrain from six settings: **Scale** (its width at the foot), **Height**,
**Style** (Basic, Eroded, Old, Alpine, Strata), **Bulk** (Low, a slender
peak, to High, a massif), **Reduce details** (leaves the finest relief to
erosion, and previews faster) and **Seed**. It costs about half what
Alpine mountains cost (10.5 against 23.4 ms for a tile of 256² at full
detail on one core). **Mountain range** fills the whole terrain with a
range from the same few settings: **Scale** (the size of its main ridges),
**Height**, **Style** (Basic; Eroded, with deeper gullies and valleys;
Stratified, with ledges of rock; Alpine, with sharp crests and horns),
**Bulk** (Low, separate summits over broad valleys, to High, a massive
block) and **Seed**. Its gullies run down every flank and its relief is
rugged at every scale, as if worn a little already. **Edges** eases it down
before the terrain's edges (**Fall off**) or runs it on to them, cut as by
a wall (**Walls**, for a piece of a larger land); **Drawn range**, the range
that follows a line you draw, has the same setting (its version 2, the one
new nodes get, reads a smooth distance to the line, so its flanks have no
seams where version 1 drew straight ones from each bend and arcs inside
each bend). **Transform** then moves, turns, scales, stretches and
deforms a relief, at full detail, tile by tile (its first version worked at
the simulations' resolution and stays for graphs made with it). **Combine**
gathers any number of reliefs: connect **In 1**, and an empty **In 2**
appears, and so on; each input after the first has a **Mask** of its own,
and they combine in the order of their numbers by one mode (Blend, Add,
Subtract, Max, Min, Multiply, Average, Difference, Screen, Overlay, Power)
and **Strength**. Difference is |A − B|, how far the inputs lie apart: low
where both are high, so mountains next to a caldera become hollows. To set
one landform into another, use Max (a caldera into a range) or Blend
through a mask. In MassifScript the inputs are given in order,
`Mixer(a, b, c, mode: "max")`, a mask by its name in backquotes
(`` `mask.2`: m ``); in a graph's JSON they are `in.1`, `in.2`… and
`mask.2`, `mask.3`….

**Blend**, **Mix colours**, **Terrain layers**, **Merge cave layers** and
**Combine volumes** grow the same way since 1.3: Blend takes **A**, **B**,
**C** and on, a new empty input appearing as soon as the last one is
connected, so that one Blend · Max stands for a chain of them. Each input
after A has its own mask and, in the node's settings under **Per input**,
its own mode (the node's Mode unless another is picked): B added, C taken
by Max, D subtracted, in one node. Mix colours lays any number of
colourings, each with its mask and mode; Terrain layers takes as many
layers as needed (Layer 1, Layer 2…), each with its terrain under Per
input; Merge cave layers and Combine volumes take any number of inputs, a
volume with an operation of its own if asked. Graphs made before keep their
nodes as they were (Blend with A, B and Mask, Terrain layers with six
layers): they load and compute unchanged, and new nodes are the new
versions. In a graph's JSON the inputs are `in.1`, `in.2`… (`layer.1`… for
Terrain layers) and an input's setting is written after its number:
`"mode.3": "subtract"`, `"terrain.2": "Sand"`.

### Erosion

**Erosion** (in the Simulate family, a new version of Stream erosion) turns
lumps into ranges drained by real valleys. Water gathers into rivers that
cut their beds by stream power (the more water and the steeper, the
deeper), carry what they cut and lay it down where they slow, while the
slopes between them creep and slide back to the talus angle. It works
coarse to fine over the whole terrain, so that a river runs on from one
valley to the next, and Apply window by window gives the same as one
Apply: there are no seams. Its settings are Gaea's: **Duration** (how long
the land has eroded), **Downcutting** (deep narrow valleys and sharp
ridges, or broad valleys and rounded hills), **Erosion scale** (how wide
the smallest valleys are; wider works coarser and quicker), **Sediment
removal** (0 fills the valley floors and spreads fans, 1 carries it all
out), **Rock softness**, **Base level** (nothing is cut below it, nor
below the sea), with the **Talus angle**, **Steps** and **Seed** further
down. **Hardness** and **Rainfall** masks vary the rock and the rain; its
**Flow**, **Wear**, **Deposition** and **Sediment** masks colour rivers,
gullies and alluvium. It is about a hundred times quicker than Stream
erosion: 46, 148 and 660 ms for a simulation of 512², 1024² and 2048²
samples, against 3.0, 15.4 and 83 s. The same graph gives the same result
on any machine. Graphs made with Stream erosion keep it (`Erosion@1` in
MassifScript), and the **Alpine Range** composite now uses Erosion (its
version 2: Erosion and Downcutting exposed, a Deposition output).

Erosion's version 3 makes the large valleys wind as rivers do. The
drainage is still worked out coarse to fine, but each level's change is
brought to the finer one through a smooth warp of about a coarse sample,
so the valleys no longer run in straight lines along the coarse grid's
eight directions; the warps of every level add up into bends at every
scale. It costs about a fifth more (0.69 s instead of 0.47 s on a
2048² relief). Graphs made before keep version 2 (`Erosion@2`).

Erosion's version 4 leaves ridges and summits sharp. In version 3 the
slopes crept over about half the Erosion scale, and with its default 64
blocks that wore every summit into a dome: on a mountain range the whole
relief came out smoother than the shape it was given. Version 4 creeps
over less than a fifth of what version 3 did, so creep only rounds what
is well under the smallest valleys, and its defaults cut valleys up every
slope: Duration 3, Downcutting 0.6, Erosion scale 16 blocks. The levels
finer than the simulated ones, which only enlarge the change, are let
slide to the talus angle, so no needle of uncut ground is left standing
beside a valley. It takes the same time (7.3 s instead of 6.9 s for a
4096² view of a 2048-block range). Graphs made before keep version 3
(`Erosion@3`).

Erosion's version 6 cuts plateaus back at their rims instead of wearing
them down. Version 5 worked its coarse levels over the whole relief, and
on a level 128 to 512 blocks a sample a mesa is a bump of a sample or
two, eroded as a hill: at Duration 3 the tops of Mesas and buttes were
lowered 23 blocks on average, only 4 % of them kept within 2 blocks,
while its finest simulated level, 16 blocks a sample at the default
Erosion scale, was too coarse to cut gullies into walls 30 blocks across.
Version 6 makes flat ground standing over the land around it (under 10°,
half the Erosion scale over the mean of eight scales around) as hard as
**Cap rock** says (0.5 by default), each coarse level as hard as the
hardest sample it covers, so that a mesa is not worn whole; it simulates
the finest valleys four times finer (8 blocks a sample at the default
scale); and it lays a gentle relief of a tenth of the Erosion scale under
the run, taken off its result, so that water on a flat top gathers into
rills instead of spreading. Branching gullies then notch every rim and
reach further into the tops as Duration grows, the tops flat between
them. It takes about 0.6 s instead of 0.2 s for the whole of a 1024²
simulation. Graphs made before keep version 5 (`Erosion@5`).

### Fine erosion: Micro erosion, Rock slide, Glacial valleys

Three nodes of the Simulate family finish a relief Erosion has shaped,
the way Gaea's erosion leaves it, at the simulation's full resolution:

- **Micro erosion** cuts the fine texture: on every slope the rain gathers
  into rills that run down side by side, join and cut gullies, and what
  they wear away settles where the slope eases. It leaves the large
  valleys as they are. **Scale** is how far apart the gullies run,
  **Strength** how deep they cut, **Debris** how much of what they cut
  stays at the slopes' feet; **Hardness** keeps rock smooth and **Mask**
  says where it acts. Its **Wear** and **Deposition** masks colour them.
- **Rock slide** makes bare faces over scree: slopes steeper than **Cliff
  angle** shed rock, more down their hollows (chutes) than off their ribs;
  the rock falls while the ground is steeper than the **Talus angle**, then
  gathers into aprons and cones standing at that angle, burying the foot
  of the faces. **Amount** is how much the faces wear back, **River
  removal** how much of what falls into a stream is carried away. Its
  **Scree** and **Rock** masks colour gravel and stone.
- **Glacial valleys** turns the V valleys rivers cut into the U troughs
  glaciers leave, at once rather than by simulating the ice (**Glaciers**
  does that, slowly): every valley draining at least **Smallest glacier**
  is lowered by up to **Depth** blocks and widened around its axis, its
  floor up to **Width** blocks wide and its walls rising at **Wall angle**;
  where troughs meet the lowest wins, so spurs are cut off, side valleys
  hang over the main one and floors run even, below the sea as fjords.
  **Snow line** keeps the ice to the high valleys.

Use them in that order after Erosion: Glacial valleys, Micro erosion, Rock
slide. The **Eroded Massif** composite chains them into a massif read as
a whole. Its version 2, which the library adds, raises one main summit on
a ridge over lower mountains and broad ridged noise; a first Erosion at a
large scale cuts a few large valleys with flat floors, a second at a fine
scale the spurs and side valleys; then come Glacial valleys, Micro
erosion, Rock slide, and Rivers, whose water and river mask it gives as
outputs (its **Rivers** setting says how much land drains to a valley
before a river runs in it). It is made whole at 2048 × 2048 blocks, a
sample a block, in 6.9 s on an M4 (the best of three). Maps made before
keep version 1.

Version 2 of **Micro erosion** spreads what each step lays down over the
samples around it rather than leaving it, sample by sample, in beads down
the gullies' beds; version 2 of **Rock slide** lets its scree run together
over a wider patch. Graphs made before keep version 1 of both. The **Alpine Range** composite's
version 3 adds them too, with Glaciers and Gullies exposed; maps made
before keep version 2.

Version 3 of **Micro erosion** and **Rock slide** gives the same relief at
every resolution. Both step from sample to sample (a rill one sample wide,
loose rock cascading down one sample's way), so finer than 2 blocks a
sample they stood up needles a block or two wide and up to some 40 blocks
high that coarser views never showed: Caldera seen at 4096 samples a side
of its 4096 blocks had 337 a square kilometre on its crater's walls, none
at 1024. Version 3 works at 2 blocks a sample or more: on a finer grid
(a 4K or 8K view of a 4096-block terrain, Apply a block a sample with the
simulations at full resolution) its inputs are averaged down to 2 blocks,
and the change it makes there is brought back over the grid's own detail.
It also takes its noise by the place on the terrain, so that the windows
of a large map and its whole run agree. Measured on Caldera at 1K, 2K and
4K: no needles at any, and its heights within 6.3 blocks of the 1K view on
average; at 4K it takes half the time (41 s of processor rather than 76).
Graphs made before keep version 2 and their result.

Version 4 of the **Alpine Range** composite is sharp at every scale: a
Mountain range node set to Alpine stands on the drawn crest's mass, so
that knife-edge crests, horns and arêtes rise from it before its rivers
cut their valleys and the ice its troughs and cirques. **Ruggedness** is
how high those crests stand over the mass, **Peak size** how large they
are; its defaults fill a terrain of 1024 to 2048 blocks. Version 2 of the
**Volcano** node wears a stratovolcano as time does, with no Erosion node
after it: a lobed outline, ravines branching down every flank with
gullies between them, young lava flows standing over them (**Lava
flows**), a crater whose rim is broken on one side (**Breach**) and
parasitic cones; with none placed, one fills the middle of the terrain.
Maps made before keep version 3 of Alpine Range and version 1 of Volcano.
Version 5 of the **Erosion** node cuts as plainly at its defaults: Rock
softness 0.75, Sediment removal 0.9, Erosion scale 32, Talus 35° and
Downcutting 0.35, so that at its default Duration of 3 an Alpine Range left
uneroded is cut 10 blocks deep on average and 39 in the deepest valleys
(version 4: 1.7 and 9.6), and Mesas 18 and 60 (version 4: 6 and 30); graphs
made before keep version 4.
Version 6 of the Alpine Range erodes plainly: at its default Erosion of 2
its rivers cut about 9 blocks deep on average and 34 in the deepest valleys
of a terrain of 4,096 blocks (version 5 cut 1 and 6), its softer rock
giving way faster and the sediment carried out of its valleys. Version 2
of **Mesas and buttes** lets the scree at a wall's foot rise to the wall
and stay there, where version 1 left a lip along every foot, and version 3
of the **Canyon** joins a network's side canyons to the main ones without a
step through their walls.
Version 4 of the Volcano makes a stratovolcano, a shield or a cinder cone
(the Caldera composite makes calderas): with none placed, its foot is as
wide as **Size** says (at 1 it spans the terrain) and its summit as high as
**Height** says over **Ground level**, the plain it stands on. Graphs set to
a collapsed caldera keep the version they have.

### SatMap

**SatMap** (in the Colour family) colours the ground as satellite pictures
of mountains do, in one node. Connect the relief to Height, and an Erosion
node's **Flow**, **Wear** and **Deposition** to the inputs of the same
names: the colours then follow its gullies and fans. A palette gives two
gradients over the height, the ground's (soil, grass, snow) and the rock's,
and two colours, the sediment's and the gullies'. Slopes steeper than
**Rock from** take the rock's colours, all of them at **Rock at**, their
edge frayed by **Variation** so that grass holds on some ledges and rock
shows through some meadows. Hollows darken toward the gully colour and
crests lighten (**Cavity**, over **Cavity size**), the water's paths darken
on slopes and only faintly on the flats (**Flow**), worn ground shows rock
(**Wear**), deposits take the sediment's colour (**Deposition**), a Rock
slide's (or Thermal erosion's) **Scree** a paler broken rock and its bare
faces (**Rock**) the rock's colours. An input left empty says on the node
what stands in: without Flow, hollows darken by Cavity alone; without Wear
or Rock, the slope alone shows rock; without Deposition, the gentle floors
of valleys (the lower under the ground around, the more) take the
sediment's colour. **Detail** darkens and lightens the finest rills and ribs,
a block or two across; **Tones** gives the rock beds and a fine grain, and
the colours warmer and cooler patches. Fed by Micro erosion and Rock
slide, whose masks are made at the simulation's full resolution, the
colours follow every gully.
**Auto** spreads the palette from the relief's lowest to its highest
ground; turn it off to give **Low** and **High** in blocks. **Shift** moves
every colour up or down the slopes: snow lower, grass higher.

The palettes are Alpine (green valleys, olive and brown meadows, grey rock,
snow), Olive ridge (olive grass on gentle slopes, grey rock on steep ones),
Ochre (dry ochre ground, dark brown rock), Desert, Badlands (bands of red,
orange and cream rock), Highlands, Tundra, Volcanic, Stone, Tropical, Ice
(snow over packed ice), Ultra ice (blue ice, packed ice and snow even on the
faces), Martian (rusty dust, red rock), Moon (grey regolith, dark rock,
bright ejecta), Red rock canyon, Icelandic moss (green moss over black
basalt), Autumn forest, Savanna, Mossy rainforest, Chalk cliffs (green downs
over white chalk), Salt flats and Dolomites (green alps under pale limestone
towers). In the Palette list, each name follows its five main colours (low,
middle and high ground, rock, sediment); pointing at one shows the same patch
of mountains coloured by it, to compare them.
**Custom** uses the **Ground** and **Rock** gradients and the **Sediment**
and **Gully** colours under Advanced, to make a palette of your own.

#### Colours and blocks

The colours are the preview's: what Apply lays are **blocks**, and each
palette names its own for each zone. SatMap's **Terrain** output gives every
place the palette's block for its zone, and the Map Output takes it by
itself when its Terrain input is left empty: connecting the Colour to
Albedo is enough. The Generator Viewer shows the map in the Albedo's
colours, as SatMap's own preview does; the blocks show on the World side's
map once applied.

SatMap nodes added from 1.5.2 on (version 3) choose the blocks by the
ground's shape more than by its height: on a face, the rock's lighter blocks
(andesite for Alpine) run down the crests and spurs and its darker ones
(stone) fill the gullies, the scree block gathers in steep hollows, and the
ground's zones by height climb the crests and come down the hollows. Where
zones meet by height they mingle over many blocks, in blots, rather than
along one level line round the mountain, and no lone blocks are left. SatMap
nodes already in a graph keep version 2, so maps already made export as
they did.

| Palette | Ground (low → high) | Rock | Scree · deposits · water's paths |
|---|---|---|---|
| Alpine | grass, coarse dirt, stone, snow | stone, andesite, calcite | gravel · coarse dirt · gravel |
| Olive ridge | grass, coarse dirt | andesite, stone | gravel · coarse dirt · coarse dirt |
| Ochre | coarse dirt, packed mud, sandstone | brown terracotta, dripstone, granite | gravel · sand · mud |
| Desert | sand, sandstone, red sand | sandstone, orange terracotta, terracotta | sand · sand · terracotta |
| Badlands | red sand, coarse dirt on the tops | thin beds of terracotta: plain, orange, red, yellow, white, brown, light grey | red sand · red sand · coarse dirt |
| Highlands | grass, coarse dirt | andesite, stone | gravel · coarse dirt · dirt |
| Tundra | grass, coarse dirt, stone, snow | stone, andesite, calcite | gravel · gravel · coarse dirt |
| Volcanic | smooth basalt, tuff | blackstone, basalt | gravel · coarse dirt · blackstone |
| Stone | stone, andesite | stone, andesite | gravel · gravel · tuff |
| Tropical | sand, grass, moss, coarse dirt | stone, andesite | gravel · coarse dirt · mud |
| Ice | snow, packed ice, snow | stone, packed ice | packed ice · snow · ice |
| Ultra ice | packed ice, blue ice, snow | blue ice, packed ice | packed ice · snow · blue ice |
| Martian | red sand, orange terracotta | red terracotta, granite, terracotta | granite · red sand · brown terracotta |
| Moon | andesite, stone | deepslate, tuff | calcite · diorite · deepslate |
| Red rock canyon | red sand, coarse dirt | red sandstone, orange terracotta, terracotta | red sand · sand · red terracotta |
| Icelandic moss | moss, coarse dirt, tuff | basalt, smooth basalt | gravel · tuff · blackstone |
| Autumn forest | podzol, coarse dirt, podzol | stone, andesite | gravel · dirt · mud |
| Savanna | grass, coarse dirt, red sand | granite, terracotta | gravel · coarse dirt · dirt |
| Mossy rainforest | moss, grass, podzol | mossy cobblestone, stone | gravel · mud · mud |
| Chalk cliffs | grass | calcite, diorite | calcite · gravel · dirt |
| Salt flats | calcite, white terracotta, sand | terracotta, white terracotta | sand · calcite · light grey terracotta |
| Dolomites | grass, gravel, snow | diorite, calcite | gravel · gravel · andesite |

Rock takes the slopes past **Rock from** (and worn ground, bare faces);
scree, deposits and the water's paths take theirs where their masks are
strong; the ground's blocks follow the height as its colours do. Zones meet
along organic edges a few blocks across, never block by block, and a block
alike none of its neighbours takes theirs. Badlands' rock is thin beds of
terracotta, one to five blocks thick, following the height across every
face as the game's badlands do. A block the world has no terrain of yet
becomes one at Apply (in the terrain list's **Blocks** group); terracotta
and red sand suggest the **Badlands** biome, sand the **Desert**, wherever
the map's biome is left automatic (the graph's Biome, or its Temperature
and Humidity, still win).

**Custom** has no blocks of its own, nor do other colourings (Gradient,
Colour ramp, Mix colours): Apply then lays the blocks nearest to the
colours, from the Map Output's **Albedo blocks** palette. The colours are
first smoothed over a couple of blocks and blocks mix in patches a few
blocks across, so that areas of one block form instead of a speckle.
A Terrain input given to the Map Output (Terrain layers) always wins.

The Generator Viewer's **Map** view (the Map Output, as a whole) shows
these blocks, as Apply will lay them, not the colours. Its **Rock** output
is a mask of where the rock's colours show, to lay Stone or Gravel through
**Terrain layers** instead. Colouring a map of 2048 × 2048 blocks takes
about 140 ms.

When the Generator Viewer's Resolution is finer than the graph's
Simulation resolution, its simulations run at the viewer's (up to the
terrain's size, and 8192, past which they refine their result region by
region; the legend says so): an erosion made at half the samples and stretched would
blur the relief it shows.

### Canyon Lands

The **Canyon Lands** composite cuts canyons the way water cuts them,
where the Canyon node draws one: a plateau falling gently towards where
its rivers leave is given a faint course (the Canyon node, a few blocks
deep, along the drawn **Course** or as a network **Spacing** apart), then
Erosion with high downcutting carves the gorges and their side canyons,
Micro erosion textures the tables, Thermal erosion with **Strata** leaves
hard beds standing as cliffs over benches of the soft ones, and Rock
slide piles scree at the cliffs' feet. Its outputs give the canyons, the
talus, the scree and the bare rock as masks. In version 2 the seed sets the main
canyon's course too, when none is drawn: another seed, another course
across the terrain, the plateau falling along it (Canyon version 2's
**Layout** One course and **Tilt**). Maps made before keep version 1. A map of 2048 × 2048 blocks
is made in about 5 s. On the relief bench it stands at 0.32 from the
Grand Canyon (drainage 0.03, ridges 0.03), where the Canyon node alone
stands at 1.39.

### Climate

Version 2 of the climate nodes (Massif 1.5) works the climate out as the
weather makes it, for biomes, forests and villages to follow. Maps made
before keep the first versions, whose results never change; nodes added
now are the second.

- **Wind** blows the prevailing wind (**Direction**, **Speed** in km/h)
  over the relief: it goes round hills (**Deflection**), lines up with
  the valleys and speeds along those that lie with it, slower in those
  across it (**Channelling**), speeds up over crests (**Ridges**), and
  drops in the lee of high ground out to about twice **Scale** (**Lee**);
  it blows a fifth faster over the sea. **Scale** is the size of the
  relief that steers it, in blocks. Its outputs are the Wind (its way,
  its length the speed, 1 for Speed), Speed (1 for 150 km/h) and km/h.
  In 2D, the Generator Viewer draws arrows along the wind over whichever
  of the node's outputs it shows, longer where it blows harder; the
  wind button of its quick bar hides them. They are drawn into the
  picture and never move.
- **Temperature** falls **Lapse** degrees a kilometre (6.5), a block of
  height standing for **Block height** metres (8: a summit 250 blocks up
  is 13 °C colder); goes from **Cold** to **Warm** toward the warm side;
  warms slopes facing the sun and cools those facing away by about
  **Sun** degrees on a slope of 30° (the sun shines from the warm side,
  **Sun height** high). Its **Heat** input adds **Ground heat** degrees
  over volcanic land, geysers and hot springs; its **Humidity** input,
  the one feedback, makes dry air up to **Dry warmth** degrees warmer.
- **Humidity** carries the air's moisture along the Wind (or
  **Direction**): the sea, and lakes from **Water**, give it back over
  **Refill** blocks; it rains out over **Inland** blocks of flat land and
  faster where the air climbs (**Orographic**), so that slopes facing the
  wind are wet and the land behind mountains dry. The banks of large
  rivers stay damp (**Rivers**, from the water's flow over the relief or
  the **Flow** input). Its outputs are Humidity, from 0 to 1 (3,000 mm of
  rain a year), and Rain, where it falls.
- **Biomes** reads temperature and humidity on Whittaker's diagram: under
  −5 °C tundra (snowy plains), to 3 °C taiga, to 18 °C steppe, forests,
  dark forests and swamps, above deserts, badlands up high, savanna,
  sparse jungle and jungle; the dry limit rises with the warmth. Oceans,
  beaches, rivers and peaks come by height, as in the first version.
  **Trees** is how densely trees grow, from 0 to 1.

Wind and Humidity work on a grid of their own, cells a 24th of the
wind's Scale (at most 1,024 a side) and 4 blocks or more (at most 512 a
side), brought smoothly to the terrain's: the same terrain gives the same
climate whether the preview makes it at 256 samples or Apply at 4,096.
Everything is deterministic. On the example `m5-climate` (4,096 blocks),
Wind takes 120 ms and Humidity 190 ms at the preview's 512 samples, 180 ms
each at Apply's 4,096.

The **Climate** composite (`massif:climate`, in the Node Library's Climate
section) is the whole of it in one node: one input, **Height**, and the
outputs **Wind**, **Temperature**, **Humidity**, **Rain**, **Biome**,
**Trees** and **Colour**. Inside, Wind feeds Humidity, Humidity feeds
Temperature (dry air is warmer), and both feed Biomes, each reading the
relief; it gives exactly what those four nodes give wired so by hand. Its
settings are the ones most maps change: **Wind direction** and **Wind
speed** (and **Wind scale**), **Warm side**, **Warm**, **Cold** (and
**Lapse**, **Block height**), **Moisture**, **Inland** (and
**Orographic**), **Peaks**, **Beach** (and **Wiggle**), and one **Seed**
for the temperature's and humidity's patches and the biomes' borders. The
rest keep the nodes' defaults: open it (double-click, or Tab) to see the
four nodes, and **Edit a copy** to change any of them, add Water or Heat,
or rewire it. Plug its Temperature, Humidity, Biome and Trees into a
**Forest** (Trees into its Density) and into the Map Output: the example
`climate-forest` does Height → Climate → Forest. In MassifScript it is
`Climate(height, direction: 10, warm: 27)`.

### Forest

The **Forest** node (Massif 1.5) stands trees over the terrain, and Apply
grows them as blocks.

- **Where.** Candidate trunks lie one in each square of Spacing ÷ √2
  blocks, at a place and a rank of their own drawn from the seed; taken
  in the order of their ranks, each is kept where no trunk kept stands
  within **Spacing** (Poisson disks, Matérn's third process). The layout
  depends on the seed and the terrain's size only. Each trunk is then
  kept where a draw falls under the **Density** there and **Exclude** is
  under a half, on ground over the sea level and not under **Water**, no
  steeper than **Max slope** (over two blocks each way), between
  **Lowest** and **Highest**. A mask of 0.5 keeps half the trunks: the
  forest's density follows the mask, and since the masks are read only
  where the trunks stand, the same trees grow whether the viewer makes
  the terrain at 256 samples or Apply at 4,096.
- **Which.** Up to four species, each one of the map's species of trees
  (see the guide's *Species of trees*: the generator's `oak`, `spruce`…,
  the tree pack's `tall_spruces`, `big_oaks`…, or the map's own made in
  Grow trees), picked from a list or written by id in MassifScript
  (`species.1: "spruce"`), with its **Size** (times the species' height;
  the tree pack's trees keep theirs), share the
  trunks by their **Share** among those whose ranges hold there: from
  **Coldest** to **Warmest** (°C, from the Temperature input), from
  **Driest** to **Wettest** (the Humidity input), and in its **Biomes**
  (names such as `forest, birch_forest`, from the Biome input). The
  ranges are blurred by a few degrees so that woods mingle where they
  meet. Each tree's size varies by up to **Size variation**, and it is
  turned at random.
- **Ground.** **Grows on** says what ground trees stand on: **Only
  these blocks** (the default of a new Forest) or **Any ground**. The
  blocks are listed in **Soil blocks** by their ids, `podzol` for the
  game's, `conquest:forest_floor` for a mod's (in MassifScript
  `soil: "#soil, sand"`), `#soil` standing for every soil: grass blocks
  (snowy too), dirt, coarse and rooted dirt, podzol, mycelium, moss,
  mud, and the mods' grounds by their names. **Never on**
  (`soil_exclude`) lists blocks no tree stands on whatever Grows on
  says. **Soil around** (`soil_around`, 0.5 at first) is how much of
  the ground around a trunk must be blocks it grows on, within **Soil
  radius** (`soil_radius`, 0: as far as the tree's crown reaches): a
  lone patch of dirt in the rock grows no tree, the edge of a meadow
  against a cliff grows few. Apply reads the block at the top of the
  ground as it writes it (the terrains, the palette's blocks of a
  SatMap), under each trunk and around it; the viewer shows the trees
  that the map's ground as it is lets stand (as applied, after an
  Apply). Forests of graphs saved before (format version 4 and older)
  grow on any ground, as they did.
- **Outputs.** **Trees** are the trunks (points: the species' name as
  their kind, their size as their scale, their turn, and the
  temperature and humidity where they stand); **Coverage** is 1
  under their crowns, for a ground cover or an understory.
- **Apply.** Connected to the Map Output's **Forest**, the trees are
  grown as their species says: **Variants** trees of each species
  (8 to 16; a few sizes spread over the variation, three shapes each),
  kept as the map's objects in an object layer of the species' own,
  "Forest · Oak", made again at each Apply. Each trunk takes the variant
  nearest its size, turned a quarter turn and mirrored as its point
  says. The map keeps only where each tree stands; the map, the 3D view
  and the export stand them on the ground as it is, never in water nor
  past the top of the world. A re-Apply replaces the trees the graph
  stood (over a graph area, those inside it). Everything is
  deterministic: the same graph exports byte for byte the same.
- **Floor.** Apply also lays the forest's floor around the trunks it
  stood: up to three plants, **Plant 1** to **3** (Tall grass, Ferns and Flowers at
  first; any of Populate's ground covers or plant presets, picked from a
  list), as ground covers of those names, and bushes, as the tree pack's
  Bushes sub-canopy layer. Each trunk reaches as far as its crown and a
  few blocks more; where two trees' reaches meet the floor is full, under
  a lone tree it is a ring. **Plants** is how much of a dense wood's floor
  grows plants, **Bushes** how many bushes stand under them (0 for none
  of either). The plants grow in patches a few blocks wide, each patch
  one plant, picked by its **Amount** and by how near the humidity where
  the trees stand comes to its **Humidity** (ferns where it is wet,
  flowers where it is dry); a wetter climate grows a fuller floor, a
  frozen one little. Nothing grows in water, under the sea level or on
  ground steeper than Max slope. A re-Apply takes off the floor's plants
  and bushes over the part written and lays them again; the same forest
  over the same ground lays the same floor.

The example `m5-forest` feeds the Forest from `m5-climate`'s Biomes:
oaks, spruces and birches by the climate.

### Large maps: erosion by regions

A simulation runs once over the whole terrain at the simulation
resolution (the viewer's Resolution, 2048 samples a side for Live), and
finer levels used to get its result smoothly enlarged: on a map of 16,384
blocks the valleys narrower than 8 blocks were not there. Erosion
(version 3), Micro erosion and Rock slide now refine their result where
the map is made finer than that (Apply, a close view): window by window
of 2048 samples with 128 more all around, each starting from the whole
run's result there, Erosion cutting on the finer levels only where they are
no finer than its Erosion scale (a river is never cut narrower than its
smallest valleys: finer, it would be a groove of one block running straight
down the slope), Micro
erosion and Rock slide running on the window's own relief. No node refines over
simulations run at a block a sample or finer: a block is the finest a
map is made at, and a view finer than that (8K of a 4096-block terrain)
takes the whole run's result enlarged smoothly, where refining made every
simulation of a chain again window by window (Caldera at 8K: 375 s, now
39 s). A node whose
refinement would change nothing makes no window either: Erosion 4 where the whole
run is already as fine as its Erosion scale, Micro erosion 3 and Rock
slide 3 where it is already 2 blocks a sample or finer (they work no finer
than that); the finer tiles take the whole run's result, enlarged
smoothly. Neighbouring
windows overlap and are blended over 128 samples, so no seam shows; a
chain of these nodes passes each window on before blending, so it costs
one window per node. On an M4 a window of 2048² blocks takes about 0.8 s
of Erosion, 3.4 s of Micro erosion and 1.8 s of Rock slide (35 s for a
square of 2048 blocks straddling four windows of an 8192 map simulated at
1024, with all three). Thermal erosion refines too: each window starts
from the whole run's result and slides again at its own spacing for a few
passes (at most 8: the whole run slid the large slopes, and more passes at a
block smear a long smooth slope into streaks), so the window's own detail
comes to the Talus angle (about 1 s a window of 2304²; an
8192 map of a range and Thermal erosion applies in 19 s). Rivers and Lakes
refine their water to the finer ground. The other simulations (Glaciers,
Glacial valleys, Wind, Particle and Stream erosion before version 3) keep
the whole run's result, smoothly enlarged.

### Bake

Right-click a node ▸ **Bake** makes its result once, over the whole map at
up to 4096 samples a side, in the background, and keeps it in a file
beside the map (`Massif baked/<node>-<hash>.mbake`, compressed floats);
a **Baked** node reading that file then takes the node's place in
everything it fed, as one step to undo, the node itself left beside it to
bake again. A baked result is read back number for number on any machine
(simulations may otherwise differ slightly between graphics cards and
processors), and nothing before it is computed again.

### The relief bench

`tools/relief_bench.sh fetch` downloads five real landforms once
(Copernicus GLO-30 elevation tiles, 168 MB, outside the repository: the
Bernese Alps, Monte Perdido, the Grand Canyon, the Appalachian plateau and
Pico in the Azores); `tools/relief_bench.sh run` measures each against
Massif's nodes on a terrain as wide (16.4 km), their heights brought to the
same range: the slope distribution, the hypsometric curve, the drainage and
ridge densities and the curvature of valley floors, with a gap from 0 (the
same) to 1 (far) for each, and a board of hillshades side by side
(`relief-bench.md`, `relief-bench.png`). The measures live in
`massif_terrain::bench`, so that work on erosion and shapes is judged by
numbers.

### Underground

A **Cave layer** node is one of the map's cave layers
made by the graph (chambers, tunnels, noodles and ravines with their
densities, sizes and heights, the roof, the surface entrances, sealed
aquifers and the lava floor), and its mask says where its caves go; a
**Cave biome** node paints lush caves, dripstone caves or the deep dark
between two heights where a mask says. **Merge cave layers** takes the
stronger of two, or, with **Both**, stacks cave biomes at their own heights
in the same columns. The composite **Cave System** puts them together over a
relief: the game's caves, lush caves under wet ground, the deep dark far
under the mountains, dripstone caves between, with its densities, depths,
water and lava and biomes as settings; open it to change its rules. They go
to the Map Output's **Caves** and **Cave biomes**: Apply adds or updates the
graph's own cave layer (marked as the graph's, removed when its node is),
leaves the layers painted by hand where the graph puts no caves, and the
caves are carved, sealed and decorated on export as painted ones are.
**Volumes** are for what cave layers cannot do: a **Tube** along a drawn
line or a river's or road's splines, a **Sphere** (a hall, or one at each
point Scatter places), a **Box**, **Cave noise** (the game's noise caves as a
volume), a **Noise volume**, combined by **Combine volumes** (union,
subtract, intersect, with a smooth seam), roughened by **Shape volume** and
kept to a band of heights, a mask or under the ground by **Limit volume**.
The Map Output's **Volume carve** cuts its volume out of the ground, **Volume
add** fills its volume with rock: Apply writes them into the map's sculpted
blocks, where only the volume reaches.

### Examples

The bottom of the Library, **Quick start**, holds eight graphs to start
from, by kind of landscape, each with its picture and what it shows; a
click replaces the graph (Undo brings it back). Each is laid out in frames,
one a step, with a note on what the step does, and wires the Map Output's
Height, Water, Albedo, Biome, Temperature and Humidity:

- **Alpine massif**: a Mountain range cut by Erosion, Glacial valleys,
  Micro erosion and Rock slide, Rivers in the valleys, SatMap fed by the
  erosion's masks, snow above 195 blocks.
- **Canyon country**: the Canyon Lands composite (open it to see the
  plateau, the drawn course, the erosion and the beds), the badlands
  palette.
- **Dunes and mesas**: two Dunes nodes (crests and star dunes), Mesas
  through their own mask, a desert and a badlands SatMap mixed.
- **Coastal continent**: a Coastline whose Land mask goes through Levels and
  Blur so that the mountains added by Blend fade out before the coast, then
  Erosion, Micro erosion and Rivers.
- **Volcanic island**: an Island with a Volcano on it, Micro erosion and Rock
  slide, ash above and green below through a Height mask.
- **Tropical archipelago**: Archipelago along a drawn arc with two islands
  placed by hand, a warm climate for beaches and jungles.
- **River valley**: eroded hills tilted one way, Erosion, then Rivers and
  lakes wired to the Map Output's Water.
- **Showcase A–Z**: a strip of 2048 × 12288 blocks from a sand sea to a
  volcano through canyons, a sea with islands, hills and an alpine range,
  each zone blended into the next. Apply it to a map of that shape; Bake its
  node *The whole journey* first, or Apply refines its eleven erosions
  window by window (minutes rather than seconds).

All but the last make a map of 2048 blocks in a few seconds.

### Node versions and updating

When a node is made better in a way that changes what it makes (Erosion 4's
sharper ridges, SatMap 3's blocks by the ground's shape), it gets a new
version, and nodes added from then on take it. A graph opened (a map's, an
area's) has its nodes brought up to their latest versions, those inside its
composites too, and a Workshop composite added takes them as well: their
settings and inputs are kept, those the new version no longer has dropped,
and the new settings take their defaults. A composite Massif ships keeps
its footprint, and so does a node: a setting left at its default that the
new version gives another default, though it means the same, keeps the old
one (an Alpine Range 4 updated stays 900 blocks wide, not 5's 2,600; a
Mountain 1 keeps its foot of 1,500 blocks, and Peaks 1 its one summit), a
setting the new version offers of what the old one fixed starts at the old
value (an Eroded Massif 2 updated keeps its size of 1,800), and a node whose new
version no longer has a setting it sets or an input it is given (renamed,
or gone) keeps its version, which still works. The canvas then says how many
nodes were updated, as the relief (and the blocks, and the export) may
differ. A copy of a Workshop composite follows its package the same way:
when the package brings a new version of it (Caldera 1.1.0's Size, where 1
spans the terrain), the graph's copy becomes that version, its settings
kept, and is counted with the nodes. **Undo** there puts back the versions the nodes had and keeps them
whenever the graph is opened again; **Update to the latest version**, in a
node's menu (right click), still updates one of them.

### Graphs of earlier versions

A map made with the classic graph, the generator of Massif before the
Terrain Generator, opens with that graph converted: each node becomes the
node (or the few nodes) doing the same, with its settings, links, place and
seed, and the Map Output takes what its outputs took. What the Terrain
Generator has no node of its own for (floating islands, overhangs, tectonic
plates, the classic Erosion, rivers, lakes, the sea, Auto colour) becomes a
node marked 1.2, which runs the old code, so it makes the same terrain.
Nodes of plain arithmetic (Constant, Levels, Clamp, Combine, Blend, Normalize
and the like) make the same heights too. The noises are the Terrain
Generator's own, so the nodes built on noise (Noise, Cells, Mountain,
Drawn range, Volcano, Craters, Dunes, Canyon, Mesas, Island, Warp,
Gradient colours and the like) keep their shape, size and settings but not
their exact patterns: a converted mountain range of 71 to 144 blocks rises
from 72 to 161 blocks, its mean height within two blocks.

A map that has a Terrain Generator graph of its own keeps it to drive the
map: the converted nodes are added below it, unwired, in a frame titled
**From the classic graph**, with their own Map Output, which is not the
active one. Link them to the graph, or make their Map Output the active one,
to use them. Once the map is opened, a notice says how many nodes were
converted and which ones are close rather than the same. Saved, the map
keeps only the Terrain Generator's graph; older files still open.

### For models and scripts

A graph is a readable JSON document (named
nodes, inputs naming what feeds them). [terrain-graph.schema.json](terrain-graph.schema.json)
is its JSON Schema and [terrain-nodes.md](terrain-nodes.md) its catalogue,
both written from the generator itself. From the command line:
`massif-cli terrain validate` names each mistake by its path and the name
probably meant; `terrain patch` applies edits a step at a time (add, set,
link, unlink, remove, rename) or a JSON Patch; `terrain render` draws a
graph; `terrain migrate` prints a world's graph, migrated; `terrain build`
builds a graph into a world.

## The generator graph

- **Add a node**: right-click the graph, press **Shift A** (or Tab outside a composite), or use
  the **+** at the graph's top right, and type a few letters of its name:
  the start of a word (`therm` finds Thermal erosion), or its letters in
  order (`mtnrange` finds Mountain range). Arrows choose, Enter adds. A
  node can also be clicked or dragged from the Library.
- **Select** a node by clicking it (Shift or ⌘ adds to the selection), or
  drag a box around nodes on the empty graph. Drag a node to move it with
  the rest of the selection; let go, it snaps to the grid (the magnet at
  the graph's top right places nodes freely instead).
- **View** a node in the viewer: press **V**, or double-click it (a
  composite opens instead). The eye on a node says it is the one viewed.
  With none viewed, the viewer shows the active Map Output.
- **Name** a node: its settings' **Name** gives it a name to show. Its id,
  by which wires and scripts name it, never changes.
- **Bypass** a node (**M**, as Blender's mute, or its menu): it is left out, and what it feeds
  takes its first input instead. It shows dimmed, struck through, its
  thumbnail that of what passes through.
- **Fold** a node to its title with the chevron at its left, or **H**.
- **Copy and paste** nodes (⌘C, ⌘V): they go through the clipboard as
  JSON, with the wires among them, their frames and the composites they are
  made of, so that they paste into another world too. **⌘D** duplicates
  beside them; **Shift D** duplicates and moves the copies with the pointer.
- **Drop a node onto a wire** to put it there, as in Blender: dragged
  over a wire (a node with no wire of its own), the wire lights up, and let
  go, what fed the wire feeds the node's first input that takes it, and the
  node's first output that fits feeds what the wire fed, in one step to
  undo. **Alt-drag** a node to take it out of its chain: its wires go, and
  what it fed is fed from what fed it.
- **Remove and reconnect** (⌘X, as Blender's Ctrl X, or a node's menu):
  the selected nodes go, and what they fed is wired from what fed them, by
  their first wired input, when what it carries fits.
- **Arrange**: the grid button lays the selected nodes (or all) out in
  layers from their sources on the left to their output on the right, each
  node spaced by its real size so that none overlaps another, the order in
  each layer the one where the fewest wires cross, each node drawn toward
  what it is wired to and put in the layer where its wires are shortest.
  A wire that crosses several layers runs through reroute points in the
  gaps between them rather than over the nodes (the points it had before
  are dropped). A frame is laid out as a block: its nodes inside
  it, the frame fitted round them, placed whole among the rest; a folded
  frame moves as one piece. Nodes wired to nothing wait in rows under the
  rest. With nodes selected only they move; it is one step to undo. A
  node's menu also aligns
  the selected nodes' left edges or tops, and spaces them evenly.
- **Zoom and move**: a mouse wheel or a pinch zooms around the pointer,
  from far enough out to see a big graph whole to close enough to read a
  node's every word; **⌘+** and **⌘−** zoom too, **⌘0** back to full size.
  Two fingers on a trackpad move the view, as dragging with the middle
  button does (or with Space held). **F**, the frame button, or a
  double-click on the empty ground shows the whole graph.
- **Minimap**: at the bottom left when part of the graph is out of view,
  the part in view outlined. Click in it to go there, drag the outline to
  move the view; the wheel over it still zooms the graph.
- **Undo** and **Redo** (⌘Z, ⌘⇧Z) take back the graph's changes while the
  pointer is over the area, inside composites too; a drag or a slider
  moved is one step.

Every change to what the graph makes goes through the graph's own editing
steps (add, set, link, rename, bypass, frame, group, expose…), the same a
script or a model uses: see [For models and scripts](#for-models-and-scripts).

Each node shows its result as a thumbnail, lit as the viewer lights it,
with the range of its values (in blocks for a height, from 0 to 1 for a
mask) when the graph is zoomed in.

![The add-node search of the Generator Graph after typing therm](images/generator-add-node.png)

### Composites

A composite is a node that holds a graph of its own, with inputs, outputs
and settings it exposes. Massif ships **Alpine Range** (a chain along a drawn crest, its rivers
cutting valleys up every flank, snow above a line), **Eroded Massif** (a
worn massif of crests, troughs, gullies, scree and rivers), **Canyon Lands** (a
plateau cut by its rivers into stepped canyons), **Cave System**,
**Village Generator** and **Climate** (wind, temperature, humidity and
biomes from a relief); any nodes can be made into one of the world's own.

- **Make a composite**: select nodes and press **⌘G** (or the composite
  button). They go inside a new composite, one node of it in their place;
  the wires that crossed into them become its inputs, those that left them
  its outputs. **⌘⇧G** (or **Ungroup**) puts a composite's nodes back.
- **Open** a composite: double-click it, click the stack at its top right,
  or **Open** in its settings. The graph shows what it holds, a breadcrumb
  at the top (`Graph › Alpine Range`) leads back, as **Esc** does. Its inputs
  and outputs are two columns at the graph's edges: wire from the inputs'
  column, and into the outputs' column to say what each output gives.
- **Massif's composites** open read only. **Edit a copy** makes the world's
  own copy, under a new name, which the node then is; its settings are
  kept.
- **Expose a setting**: inside a composite of the world, the **⤴** beside a
  node's setting shows it on the composite, under a label, in a group,
  with its range, folded away as advanced if you like. Every node of the
  composite then shows it in its settings, as a node's own.
- With nothing selected inside, the settings show the composite itself:
  its name, its group in the library, its inputs and outputs (add or
  remove them) and its exposed settings.

Composites are listed in the library in the section of what they do, marked
with the composite icon (the world's own and the Workshop's under **Custom
nodes**), and found by the search like any node. They are saved with the world.

![The Alpine Range composite opened: the breadcrumb Graph › Alpine Range, its outputs as a column](images/generator-composite.png)

### Frames

Frames gather nodes under a title, a colour and a note; frames sit in
frames. Select nodes and press **⌘J** (or the frame button) to frame them,
in the frame they all sit in. As in Blender, a frame **shrinks** to fit its
nodes: it follows them as they move, and grows or shrinks as nodes join and
leave it. Drag a frame by its title, or by any empty place inside it, to
move it with everything it holds (hold Shift or ⌘ to draw a selection box
inside a frame instead); a node dropped inside a frame joins it, dragged out
it leaves it; a frame dropped in another sits in it. Drag its edges or
corners to resize it: its **Shrink** turns off, and it keeps the size given
(never smaller than its nodes) until Shrink is turned on again, in its
settings or its right-click menu. The chevron folds a frame to its title
bar, its wires ending on it. Click its title to show its settings (title,
colour, note, folded, Shrink); double-click to rename it; right-click it for
its colour, Shrink, or to remove it (the nodes stay).

### Sockets and wires

What a socket carries shows in its colour and shape:

| Socket | Carries | Colour |
|---|---|---|
| ● | a height, in blocks | slate grey |
| ● | a mask, from 0 to 1 | amber |
| ● | a colour | pink |
| ● | a vector (wind, the way water flows) | indigo |
| ■ | a terrain (the block material), one per column | green |
| ■ | a biome of the game, one per column | teal |
| ■ | a painted layer (its number and strength) | olive |
| ▶ | points (where things stand) | cyan |
| ▶ | lines (roads, rivers, walls) | orange |
| ▶ | footprints (the ground things take) | tan |
| ▶ | instances (what stands there) | sky blue |
| ⬢ | a volume (caves, arches, overhangs) | violet |
| ◆ | a setting driven by a field (see [Settings](#node-settings)) | amber |

Circles carry values that vary smoothly, squares categories, triangles
geometry made whole, hexagons volumes, diamonds settings that vary over the
map. A filled socket is connected; an empty
ring is an input left empty, which takes the default its node says.

Drag from an output to an input to connect them; let go on an empty part
of the graph to add a node that takes what the wire carries, connected.
Drag from a connected input to take its wire elsewhere. A wire between
two different types (a height into a colour, a colour into a mask) is
converted on its way, and a dot on the wire says so; categories are never
made from numbers on a wire: a node says how. An input that cannot take
what the wire carries turns red under it, and says why and which node to
put between them (points into a mask: **Points to mask**). Right-click (or Alt-click) a
wire to cut it; double-click it to add a reroute point, which drags, and
which a right-click removes.

Outputs and inputs of the same name mean the same thing on every node, so
that they connect by name:

| Name | What it says, from 0 to 1 | Made by |
|---|---|---|
| **Flow** | where water runs, 1 in the largest rivers | Erosion, Micro erosion, Particle erosion, Flow |
| **Wear** | where the ground was worn away, the most where it lost the most | Erosion, Micro erosion, Rock slide, Glacial valleys, Glaciers, Sediment, Wind |
| **Deposition** | where what was worn away came to rest (fans, valley floors, debris, moraines) | Erosion, Micro erosion, Particle erosion, Glaciers, Sediment |
| **Scree** | where loose rock lies at the foot of faces | Rock slide, Thermal erosion |
| **Rock** | bare rock faces | Rock slide, SatMap |
| **Load** | how much sediment the water still carries at the end | Erosion, Sediment |

SatMap, the Map Output and the composites take them under the same names.
Thermal erosion's Scree was called Talus before 1.5.2, and graphs naming
`talus` still read it (they are written back with `scree`).

## The Map Output

A graph ends in one **Map Output**, as a Blender material ends in its
Material Output: one node with an input for everything the map can take,
in groups that fold (Ground and Surface open, and any group with an input
connected):

A wire drawn over the Map Output opens nothing on its way. Rest it on a
folded group's title for a moment (0.4 s), as on a spring-loaded folder, and
that group opens, alone; it folds again if the wire leaves it without
plugging in. Dropped on a folded group's title, the wire plugs into the
group's first free input that takes it, without opening the group; when every
such input is taken, a small list of them opens under the pointer to pick
one. The inputs that take the wire glow, on every node. Folded, a group says how many
inputs it holds, and how many are connected, and still shows the inputs
wired in it under its title, so every wire ends on its socket. A graph with no Map Output
says so at the top of the canvas, with a button that adds one, its Height
fed by the rightmost node making heights; Apply says so too.

- **Ground**: Height, Water.
- **Surface**: Albedo (the ground's colour), Terrain, Biome. Terrain left
  empty takes the Terrain of the node feeding Albedo (a SatMap's: its
  palette's blocks, zone by zone; a Custom one's, by default the block
  nearest to each zone's colour), else the blocks nearest to Albedo's
  colours.
- **Climate**: Temperature, Humidity. **Life**: Vegetation. **Underground**:
  Caves.
- **Rock over the void**: the top and underside of layers of rock over the
  ground (floating islands, arches).
- **Masks**: Flow, Wear, Deposition, Snow, and masks of one's own: **+ Mask**
  adds one (double-click its name on the node to rename it), written to the
  map under its name.

Every input is optional. A connected one shows a small picture of what
arrives and where from; an empty one shows in grey what stands for it
("the map's ground as it is", "none"). A graph can hold several Map
Outputs to compare variants: the one marked **Active** is the one the map
takes; click **Inactive** on another (or use its menu) to make it the
active one.

## Node settings

The selected node's settings are made from the node's own description, in
groups: its main settings, **Shape**, **Detail**, and **Advanced** on demand.
Every setting has its editor: a slider with its unit for a number (the
slider covers the usual range; a value beyond it can be typed, and the
slider then stays at its end; a horizontal size in blocks (a radius, a
width, a spacing, a scale) slides from 0 up to the
terrain's own size, 0 to 1,024 on a 1K terrain, and is typed up to
100,000, kept as typed when the graph is saved and opened; a height keeps
the world's limits), a switch, a
choice, a colour, a seed with a die for another one, a file, points and
lines (placed on the viewer, or typed in a table), a curve from 0 to 1
(drag its points, double-click to add one, right-click to remove one), and
a gradient (drag its stops, click one to colour it, double-click the bar to
add one). A dot beside a setting changed from its default puts it back.
The foot of the panel says what the setting under the pointer does.

**A place on the map.** A setting such as a delta's centre is a square
showing the map under it (what feeds the node, else the current height)
with a dot where the place is: click or drag in it to move the dot, or
type **X** (west to east) and **Z** (north to south), each from 0 to 1.
A composite can expose it like any other setting.

**◇ — settings driven by a field.** A number marked ◇ can vary over the
map: click the ◇ and the node gets a diamond socket for it; connect a mask
there and the setting takes, at each place, the mask's value there
(a mountain higher in the north, an erosion stronger on soft rock).

The icons at the top right of the panel view the node, put every one of
its settings back to its default (**Reset to defaults**, one step to undo;
its wires stay), duplicate it and remove it.

With no node selected, the panel shows the whole graph's settings: the
terrain's size, its seed, its **Sea** and the resolution simulations run
at in the previews.

**Sea** says whether the graph has a sea: water up to its **Sea level**
wherever the ground lies lower. A new graph has none: Apply lays no water
but what the Map Output's **Water** carries (rivers, lakes), takes away the
map's old sea where it lays its ground, and the viewer and the nodes'
thumbnails draw none; the graph's nodes see no ground under a sea (trees
grow down to the lowest ground, erosion runs to the bottom). Turn it on for
an ocean, an island or a coast. Graphs saved before the setting keep their
sea, so that they apply as they did.

![Node Properties of a Mountain range node, its Height driven by a mask wired into its diamond socket](images/generator-node-settings.png)

## The Generator Viewer

The viewer shows the node viewed, or the active Map Output, lit as a
render: a sun from the north-west, soft shadows, light from the sky in
the hollows. **2D** shows it from above; **3D** from a camera turning
around it. **Clay** shows the shape alone, in neutral grey, as Gaea does;
**Colours** shows the ground's colours, the Albedo reaching it: with
none wired, the clay too, as Apply then lays no blocks of its own and the
map keeps its terrains and biomes. In 3D, **Sides** walls the relief down
to its base, as a block; released, the surface shows alone, as a sheet.
These choices of how to look (2D or 3D, Clay, Sides, the relief, the
mask, contours, the background, the resolution, the sun, the clouds, the
sea and the render settings, Live) are Massif's own, kept from one start
to the next and shown by every map; the camera and the node pinned stay
with the map.
A mask shows in amber over the relief it
comes from; a colour, a terrain or a biome as its colours on that relief.
A picture comes coarse first, then sharp. It is made beside the rest of
Massif: the interface answers while it is computed, a zoom or a move in
2D shows the last picture where that part of the terrain now lies until
the new one comes, a newer view stops the work under way, and going to
another side stops it too.

- 2D: drag to move, scroll to zoom around the pointer, double-click to see
  the whole terrain again.
- 3D: drag to turn around the terrain, scroll to come closer; turning
  keeps the camera's distance, only the wheel changes it.
- **Shift + drag** turns the sun, in both.
- A **Shape** node selected shows its outline over the picture, in 2D and
  laid on the relief in 3D. Click the terrain to place its centre (in 3D the
  click lands on the ground under the pointer), drag the centre to move it
  and the handle on its outline to set its radius. The pointer's place, in
  blocks, shows at the bottom right: the same numbers as the Centre's x and
  z in Node Properties. **Fit to basin**, under its settings, moves the
  centre to the middle of the basin around it (a crater, a valley's floor)
  and grows the radius to its nearest rim, from the Map Output's heights.
- At the picture's top right, the settings changed most often are at
  hand: **Relief** (how much it is exaggerated), **Mask** (the opacity of a
  mask over its relief), the **Resolution**, and in 2D the contour lines.
- Where the viewer looks from, in 2D and in 3D, is kept in the map: it opens
  where it was when the map was saved.
- Several viewers: split an area or add one with the panel chooser and pick
  **Generator Viewer** again. Each has its own camera, 2D or 3D, Clay,
  relief, mask, resolution, sun, clouds and sea, all kept in the map; a new
  one starts as a copy of the one shown. The pin before **Viewing** keeps a
  viewer on the node it shows whatever is selected (the Map Output in one,
  an erosion pinned in the other, say); click it again, or the X, to
  follow the selection again. With another viewer open, the link icon on
  the right shares this viewer's camera with the other's, so that both
  turn and zoom together. The nodes are computed once for all viewers;
  each draws its own picture.
- **View** options, the sliders beside 2D/3D and Clay/Colours: they
  change only what the viewer shows, never the map. How much the relief is
  exaggerated, contour lines, the mask's opacity, the sun's height, the 3D
  view's **Light** (the badge at its top left: **Sun**, the sky's sun and
  its shadows, or **Studio**, an even light with no sun disc, shadows
  optional, to show a relief plainly), the 3D view's **Background** (plain **Dark**, as in Gaea, by default, or the
  **Sky**), the **Resolution** (Auto: as many samples as the picture
  needs, at most 1024 a side; or 1K, 2K, 4K or 8K, the last two heavy in
  memory and slow, as the options say; or 16K and 32K). The resolution is
  the terrain's own, apart from its **Terrain size** (the graph's setting,
  in Node Properties with no node selected; see below): 16K over a terrain
  of 1,024 blocks is 16,384 samples a side, 16 a block, in the viewer and
  in the height maps saved (16-bit PNG, OpenEXR) for Blender and other
  tools; 1K, 2K and 4K over the default 4,096 blocks are 1,024, 2,048 and
  4,096 samples exactly. Mountains, noise and erosion keep their size in
  the terrain's blocks, so a finer resolution is the same terrain with more
  detail. The resolution reads what was asked; it reads **32K → 16K** only
  when less is made, past 32 samples a block or when this computer's memory
  cannot give it for this graph, and its tooltip says why. **The terrain
  is the graph's, not the map's.** Its **Terrain size** is its own scale,
  4,096 blocks unless set (a power of two, from 512), what every length in
  the graph is measured against; the map never changes it. In Node
  Properties, on the node's picture and in the viewer's legend, the
  graph's lengths and heights read in its own unit, never blocks: **the
  terrain is 10 wide, and a height of 1 is a tenth of its side**, the same
  unit on every axis (a terrain is a cube of 10 a side). Dunes 0.34 apart
  stand 0.34 apart on any map, a Mountain 6.4 wide covers 64 % of the
  terrain, and points placed on it read from 0 to 10 across. True ratios
  stay ratios: a Volcano or Caldera of Size 1 spans the whole terrain. **Apply** stretches the terrain over the map:
  the same graph over a map of 2,048, 6,400 or 12,000 blocks gives the
  same relief, a volcano spanning the same share of each, with more or less
  detail a block (a terrain of 4,096 blocks over a map of 6,400 is
  stretched ×1.56, made at a sample about every block). The Map Output's
  **Heights** say where its heights stand in the world: **Keep
  proportions** (a new graph's) shrinks them about the world's sea level as
  much as the terrain when the map is smaller, so that its slopes stay as
  steep and what stood over the sea still does (a quarter as high over the
  sea on a map of 1,024 blocks for a terrain of 4,096), and never
  stretches them taller on a larger map; **World range** lays the terrain's height
  range from **Ground from Y** to **Ground to Y** whatever the map's size.
  Graphs made before 1.5.2 keep World range from 0 to 320, a unit a block,
  and apply as they did. The world's things stay in blocks: the sea level,
  the Map Output's range, volumes, caves, forests and villages. The map's **Apply** menu (the arrow
  beside it) says how much, and its **Terrain** row lays it **At its
  scale** instead: a block of the terrain a block of the map, its square
  around the map's middle. Forests keep their spacing and villages their
  size in the map's blocks either way. To place a graph in a part of the
  map, give it a graph area: the terrain is stretched over the area the
  same way. A level whose
  memory is more than this computer can give (three quarters of its
  memory) is greyed out, and a map that kept one is made at the finest
  level that fits. The memory grows with the samples and with the
  simulations in the graph: Eroded Massif, six of them, takes about 5 GB
  at 4K and would take about 20 GB at 8K, so a 16 GB computer stops it
  at 4K, where a range with one Erosion goes to 8K (about 9 GB). Each option's tooltip says the samples it makes, the
  memory it takes at most and, once a picture is made, about how long it
  would take at that picture's pace. Past 8K the terrain is made by
  regions of 4096 × 4096 samples, each brought down to 8192 a side as it
  comes (the mean of the samples under each, a terrain picked rather than
  averaged, water where most of them are wet): the simulations run whole
  at 8192 and refine their result region by region, as for Apply. The 3D
  view shows such a terrain at 8K; the 2D view shows the finer samples
  only zoomed in. The legend at the picture's foot says what was
  computed: the samples a side, the samples shown, and the simulations'
  own when they are coarser, for example **16K, shown at 8K · simulations
  8K, refined**. Settings ▸ Experimental ▸ Larger terrain graphs lets the
  terrain be up to 131,072 blocks a side rather than 32,768, for Apply,
  which makes it window by window at a sample a block; the viewer stays
  at 32K at most. How a terrain is made finer than a sample a block is in
  [terrain-resolution.md](terrain-resolution.md).
- Whether the nodes' thumbnails are in clay or in colours is the graph's
  setting **Node thumbnails**, in Node Properties with no node selected.
- The selected node's points or line (a range's spine, peaks) show over the
  2D picture: drag them, double-click to add one, right-click to remove
  one.
- What is done to the map stands apart, on the right after a line:
  **Live** shows the graph's result on the World map as it is edited,
  without writing it; **Apply to map** writes it, in one step that can be
  undone (see [Apply](#live-and-apply)); the arrow beside it holds the
  other ways to write the terrain.

The viewer opens in **3D**, under the sky. A map made from a template, or a sample of the home screen, is seen as its template is best seen: its sun, clouds, haze and sea. With the Map Output viewed, the 3D view shows the map's whole result: its relief and colours, the water of its rivers and lakes (the Water input), and its layers of rock over the ground (floating islands, overhangs), as the map will have them. The arrow beside **Apply to map** holds **Keep the map's ground**, which writes what the graph digs and raises into levels of their own, the map's ground staying as it was (they can be hidden or deleted in the Levels panel), and **Height map: Save…**, which saves the terrain at a block a sample as a 16-bit PNG height map, black the world's lowest Y and white its highest, without writing it into the map. The camera button at the foot of the view saves it as a PNG with no dialog: in 2D the picture at the resolution it was made, in 3D the view rendered at full quality (1920 × 1080), into Pictures/Massif as *map · node viewed · date time.png* (Settings ▸ Export ▸ **Quick exports** picks another folder, or asks every time); a message that goes by itself says so, and shows the file in Finder.

In **3D**, the viewer draws the generator's output under a sky with soft light, clouds, the sea at the world's sea level and the sides of the terrain, with a camera you turn, move and zoom freely. Its bar at the foot opens the render settings (sun, clouds, haze, exposure), turns the clouds and the sea on and off, frames the relief and saves the view as an image. The **Dark** background shows a plain dark backdrop in place of the sky.

![The Generator Viewer in 3D, its bar at the foot](images/generator-viewer.png)

## Live and Apply

With Live on, the World side's map shows the graph as it is
edited, without writing it: the area in view first, sharp within a few
milliseconds on the graphics card, the rest of the map behind; simulations
run quick first and exact once the graph rests. **Apply** writes it to the
map in one undoable step, as Convert does.

**Apply to map** writes everything the active Map Output carries into the
map, as one step that ⌘Z takes back whole:

- the ground (heights, water, terrains, colours as blocks, layers of rock,
  biomes of the climate), made window after window of 1024 blocks, so that
  a large map is written without ever holding all of it;
- what goes underground: the cave layers of its Cave Layer nodes (marked as
  the graph's, updated on the next Apply, never mixed with those painted by
  hand), the cave biomes, and the volumes carved out of the ground or added
  to it;
- its villages: the Map Output's structures and roads, laid on the ground
  as written. The villages an earlier Apply laid are replaced; structures
  placed by hand stay.

A dialog shows how far it is (the terrain window by window, then the
caves, then the villages); **Cancel** stops it and leaves the map as it
was. A map of 2048 blocks a side with a mountain and its erosion is
written in about a second.

Thumbnails and the viewer show every kind of output: points, lines,
footprints and instances drawn over the relief they stand on, and a volume
as its cut a little under the sea's level, laid over the relief.

> 📷 **Screenshot:** the World side's map with **Live** on, the graph's result drawn over the map before Apply, and the Apply progress dialog.

### Graph areas

A graph can be applied to part of the map only, and blended into what is
there: a mountain on a hand-made map, a valley redone, a coast grown out
of an existing island. The arrow beside **Apply to map** opens the
**Map** menu; its **Where** list says what the graph works on: the
**Whole map**, or one of the map's areas.

- **New area from the selection** makes an area of the selection's shape:
  a rectangle stays a rectangle, any other selection (an ellipse, a lasso,
  a painted selection) becomes the area's mask. With nothing selected, a
  square of 512 blocks in the middle of the map. The area's outline is
  drawn on the World map with its name; the one the generator works on is
  in the accent colour, with a dashed line where its border ends inside
  and handles: drag the knob in its middle to move it, a corner to resize
  it. Each move is one step to undo.
- A map holds any number of areas. Each takes the map's graph, or a graph
  of its own (**Own graph**, which starts as a copy of the graph shown):
  picking an area in **Where** shows its graph in the Generator Graph.
- **Border** (0 to 512 blocks) and **Falloff** set how the graph's result
  meets the map: whole in the middle, fading into the map across the
  border, inside the outline. **Smooth** starts and ends gently (no crease
  where the land meets the map), **Linear** fades evenly, **Wide** lets the
  graph's result reach far out, **Narrow** holds the map far in.
- **Erode the border** (on for a new area) does more than blend: the
  graph's relief is set into the map around it (which the Map node reads
  outside the outline) and carved by running water over the area's whole
  square, the map outside included, so that the area's slopes drain out
  through the border towards the map's low ground. The valleys the water
  cut (not the broad wearing down around them, which would leave a moat)
  are kept across the whole border band, deepened so that they read in
  blocks, fading to nothing at the outline and where the area is whole.
  Off, the border is a smooth blend.
- With an area picked, the graph's square is the area's (its outline's
  bounds, on whole tiles): the viewer and Live show the area, at full
  detail, and **Apply to area** computes it only. A mountain of 2000 blocks
  on a map of 30,000 takes as long as a map of 2000 blocks.
- What Apply writes inside the outline: the heights mixed by the border's
  share, the graph's terrains and biomes in patches as large as that share
  (patches of a few blocks, never single speckled blocks), its water where
  it holds more than the map's and at a level between both where both have
  water, so that a river joins a lake or the sea of the map; layers of rock
  thinning to nothing; caves fading out, cave biomes and volumes kept
  inside; villages only where they stand at least half inside. Outside the
  outline nothing is written: the map stays as it was, block for block.
- The first Apply of an area keeps the map's ground under it as it was.
  Applying again blends into that again, so that the area can be tuned and
  applied over and over: twice gives the same map as once. **Take the map
  as it is now** forgets it, after painting under the area by hand.
- The **Map** node, in an area's graph, reads the map under the area as it
  was before the area's first Apply (so that a graph raising the map raises
  it once, however often it is applied). Its **Area** output is the area's
  own mask, 1 inside and fading to 0 across its border; its **Layer**
  output is the layer its setting names (a ground cover or an object
  layer) as a mask, and its **Border** output 1 across the area's border,
  0 at the outline and where the area is whole.
- **Protect** makes a protected area of the selection's shape: every Apply,
  the whole map's and the areas', leaves it as it is, fading into it across
  its border. The protected areas are listed in the Map menu, to delete.
- The caves an area's graph lays are its own cave layers: its next Apply
  updates them, the whole map's graph and other areas leave them alone;
  the villages it laid are replaced by its next Apply only.

Apply to an area is one step to undo, the area's kept ground with it.

> 📷 **Screenshot:** the World map with a graph area's outline, its border's inside edge and handles, and the Map menu's Where list.

## MassifScript

A graph can be written as text, and text made into a graph: the **script** button at the top right of the Generator Graph (a page with `<>`) shows the **Script** pane. **Apply** builds the graph from the script (one step to undo), **From graph** writes the graph open as a script, and **Copy for AI** copies a guide to paste into any AI chat (ChatGPT, Claude, Mistral…): the language, every node, examples and the graph open now. Paste the script it answers into the pane, and Apply. See [MassifScript](massifscript.md) and [its reference](massifscript-reference.md). An MCP server, so that an AI assistant could work on the graph in Massif directly, is planned, not shipped.

![The Script pane beside the Generator Graph, the Copy for AI button among its commands](images/generator-script.png)

## Generator keys

The keys are Blender's node editor's: Ctrl works as ⌘ on a Mac. They act
while the pointer is over the graph and no text field is typed in (the
Script pane's included).

| Key | Over the graph |
|---|---|
| Shift A, right-click | add a node at the pointer |
| Tab | open the composite selected, or leave the one open (at the top, with none selected: add a node) |
| double-click | open a composite, view another node |
| Esc | deselect; nothing selected, leave the composite open |
| V | view the node |
| ⌘A | select every node |
| Alt A, ⌘⇧A, Esc | deselect |
| ⌘I | invert the selection |
| B | box select: drag a box from the next press, over nodes too |
| L, Shift L | add the nodes feeding the selection, or those it feeds |
| G | move the selection with the pointer: a click puts it down, Esc or a right-click puts it back |
| Shift D | duplicate and move the copies with the pointer |
| ⌘D | duplicate beside them |
| ⌘C, ⌘V | copy, paste at the pointer |
| X, Delete, Backspace | remove the selected nodes (a frame selected: the frame, its nodes staying) |
| ⌘X | remove and reconnect |
| M | bypass the selected nodes, or stop (Blender's mute) |
| H | fold or unfold the selected nodes |
| ⌘G | make a composite of the selected nodes |
| ⌘⇧G, ⌘⌥G | ungroup the composite |
| ⌘J | frame the selected nodes |
| F, Home, double-click the ground | show the whole graph |
| . (numpad .) | show the selected nodes |
| wheel, pinch, + − 0 | zoom (0: full size); ⌘+ ⌘− ⌘0 size the whole interface |
| ⌘Z, ⌘⇧Z | undo, redo |
