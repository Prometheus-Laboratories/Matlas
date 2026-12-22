Massif is a map editor for Minecraft Java worlds in the spirit of WorldPainter, with a node-based terrain generator in the spirit of Gaea, written in Rust.

## New in 1.5.2

**Ground covers that float on the water**

A ground cover's settings have a **Where** choice: **Ground** (as before), **Under water** (seagrass, coral) or **On water**. A cover on water grows in the air just over the top of still water, as lily pads or Conquest Reforged's duckweed do in the game: on the map, in the 3D views and in the export alike, never on the flowing water at the edge of a step or a fall, nor on dry ground, so it can be painted over a whole lake and its shores. A **Lily pads** preset joins the water plants in Packs, and a block of lily pads or duckweed picked in the Blocks panel makes a cover on water by itself. Maps saved before open unchanged.


**The Generator's nodes speak one language**
An output and an input of the same name now mean the same thing on every node, so masks connect by name: Flow, Wear, Deposition, Scree and Rock. Micro erosion's Gullies and Debris, Rock slide's Chutes, Glaciers' Moraines and Sediment's Source are now Wear and Deposition; Thermal erosion's Talus is Scree (graphs that named it still load, and are saved with the new name); SatMap's Cliffs input is Rock; and Erosion's Sediment, which is what the water still carries rather than where it settled, is now Load so that it is not mistaken for Deposition. SatMap's empty inputs say what stands in for them, and in a SatMap added from now on (version 2; those already in a graph keep their colours) the gentle floors of valleys take the sediment's colour by themselves when Deposition is left empty. When SatMap colours the Map Output's Albedo and its Terrain is left empty, Apply lays SatMap's blocks, zone by zone; a Custom palette, Workshop palettes included, now picks for each zone the block nearest to its colour instead of leaving the Map Output to match each column against its own list (which could paint a whole map grass). Combine's Difference says what it does, |A − B|, low where both reliefs are high, and points to Max to set a caldera into a range.


**Plants on land and in shallow water**

A ground cover's **Where** choice has **Ground & water**: the cover grows on dry ground and in water no deeper than its plants are high, rising out of it, so one cover of reeds or cattails paints a river's bank and its shallows alike, instead of a land cover and a water one. In the water its plants are waterlogged where their block can be, and the map and the 3D views show them where the export puts them. **Under water** still grows only in water, at any depth, and covers of older maps keep their place. A reed or cattail block of a mod picked in the Blocks panel makes such a cover by itself.


**Erosion keeps sharp ridges and cuts valleys up every slope**
A new Erosion node (version 6) no longer wears mountains into smooth domes: its ridges and summits stay sharp, valleys branch from the valley floors up to the crests, the look of Gaea's erosion, and it cuts plainly at its default settings. The needles of rock that could stand beside a deep valley are gone, and it takes about the same time as before. Erosion nodes already in a graph keep their version and their result, so maps already made export as they did.

**Mods' OBJ models in the Render**

The Render side draws the OBJ models mods load (Conquest Reforged's pine and spruce needles, leaf plates, branches and many of its props), which it drew as plain cubes or left out before, turned as their block states say. A model that reaches past its block, as Conquest Reforged's needles spread over the blocks around them, is drawn there too instead of being cut at its block's edge, and the larger textures of models keep up to 64 pixels instead of being shrunk to the game's 16, so needles and leaves stay sharp up close instead of turning into a haze.


**Micro erosion and Rock slide look the same at every resolution, and 8K views take seconds**
A Micro erosion or Rock slide node added from now on (version 3) gives the same relief whether the Generator Viewer shows the terrain at 1K, 2K, 4K or 8K, and in the map once applied. Before, seen finer than 2 blocks a sample, steep faces grew thousands of thin needles up to some 40 blocks high (the walls of the Caldera package's crater at 4K), because both nodes stepped from sample to sample; they now work at 2 blocks a sample or more and bring their change back over the finer relief. Nodes already in a graph keep version 2 and their result, so maps already made export as they did. The Generator Viewer at a resolution finer than the terrain's blocks (8K of a 4096-block terrain) no longer makes every simulation again window by window, which with a composite such as Caldera took more than six minutes and grew the node's figures past 30 GB: Caldera at 8K now takes about 40 s with its present nodes, 30 s with the new ones, and about 6 GB of memory.


**Cover steep terrain shows every terrain's blocks in the 3D view**

With the game's textures on in the 3D view (Settings ▸ Graphics), World Information ▸ Cover steep terrain now shows a cliff's own terrain all the way down its exposed sides, as the export lays it, whatever terrain is painted: a block terrain such as Blue Schist, a custom terrain or a palette's. The view textured the sides of most columns with stone under their top three blocks whether the option was on or off, so the cliffs looked the same either way; the export was already right.


**SatMap lays its blocks by the ground's shape**
A SatMap node added from now on (version 3) chooses each place's block by the shape of the ground more than by its height: on a mountain's faces the rock's lighter blocks run down the crests and spurs and its darker ones fill the gullies, broken rock gathers in steep hollows, and grass and soil climb the crests and come down the hollows. Where zones meet by height they mingle over many blocks rather than along one level line round the mountain (the hard band across the ridges), and no lone blocks are left dotted about. SatMap nodes already in a graph keep version 2, so maps already made export as they did.


**Nodes take their latest version when a graph is opened**
Nodes keep improving between versions of Massif (Erosion 4, SatMap 3…), and until now a graph kept the versions it was made with, so taking a better one meant replacing the node by hand. Opening a map's graph now brings every node up to its latest version, inside its composites too, with its settings and links kept and the new settings at their defaults; a composite keeps its footprint, an Alpine Range left at its default width staying as wide as it was (version 4's default is narrower), and a node whose new version renamed a setting it uses keeps its own; a notice over the graph says how many nodes were updated, as the relief, the blocks and the export may differ. Undo in that notice puts the old versions back and keeps them for that graph; Update to the latest version, in a node's menu, still updates one.


**Trees grown limb by limb, and Conquest Reforged's blocks (Experimental)**

Grow trees has three new choices. **Block set** lays Conquest Reforged's own blocks instead of the game's: its logs, branches of every thickness, bark, leaves and needle plates, each where it belongs on the tree, with the mod's woods and leaves to pick from. **Engine** ▸ **Growth** (with Conquest Reforged's blocks in this version) grows a tree limb by limb towards the light, as a real one fills its crown: pines and spruces carry their needles in pads and drooping sprays, oaks and beeches their leaves in clumps at the ends of the twigs with sky between them, willows hang in veils. **Form** makes any species stand dead, lie fallen or be cut to a stump. All three are kept in a saved species, so the Forest node, Populate and the Packs panel grow them too. Both are Experimental: the trees grown before stay block for block the same, and some species are still being refined.


**Grow trees, wider and textured**

The Grow trees window now uses the width of the screen: its settings stand in two columns and the picture of the tree fills the rest, as tall as the settings. The picture shows the tree with its blocks' own textures, the game's or Conquest Reforged's, instead of a few pixels of colour.


**Smooth terrain without plates or steps standing on Conquest Reforged's slopes.** A mountain of Conquest Reforged's rock, smoothed, showed thin vertical plates standing out of its steep slopes at regular intervals, and a checker of small steps on its large slopes. A stair, a vertical slab or a corner piece now goes only where it carries the slope on, against land a block higher; a slope that climbs half a block a column keeps its slabs by eighths, and the foot of a cliff stays whole blocks. Conquest's vertical slabs are laid half a block thick and against the step, where they used to stand a quarter of a block thick on the far side of their block. The height each column is smoothed to is evened with its neighbours', so that large slopes no longer show bands of steps.


**The terrain keeps its own scale, whatever the map's size**
A terrain graph used to take the map's size: on a map of 6,400 blocks a Caldera meant to fill most of the map came out about 1,000 blocks wide, since the graph's mountains, noise and erosion are measured in blocks. The terrain now has a size of its own, 4,096 blocks unless you set another (a power of two, in the graph's settings), and Apply stretches it over the map, heights kept: the same graph gives the same relief on a map of 2,048, 6,400 or 12,000 blocks, with more or less detail a block. The arrow beside Apply says how much the terrain is stretched and can lay it at its own scale instead, a block of the terrain a block of the map around the map's middle; forests keep their spacing and villages their size in the map's blocks. The viewer's 1K, 2K and 4K are now exactly 1,024, 2,048 and 4,096 samples of the terrain, and Fit to the map is gone. Graphs saved without a size of their own open at 4,096 blocks, stretched over their map.


**The home screen's background keeps moving behind other windows**

The pond or the forest river behind the home screen no longer freezes when you switch to another window: with **Animate in the background** on (Settings ▸ Appearance, under Animate the background, on by default) it goes on moving at 30 frames a second at most, so a home screen left on a second screen stays alive. It still stops while the window is minimised or hidden, and under Reduce motion; turned off, the background stops behind other windows as before.


**Shapes nodes fill a terrain of 4,096 blocks fresh**

A Shapes node added fresh now shows a clear subject on the terrain's own scale of 4,096 blocks, with no setting touched. The Mountain stands 2,600 blocks wide at its foot rather than 1,500. Peaks stands three summits around the middle, rather than one of 1,400 blocks, their feet easing into the ground and blending where they meet, without the rings and creases of before. A Fault lifts its side by 60 blocks over a scarp 60 wide, rather than 30 over 40. The Alpine Range is again the chain of Alpine Range 3: one continuous crest with snow along it and valleys spreading off both sides, about two thirds of the terrain wide. The Eroded Massif is again a massif filling about half the terrain with a snowy core, its rivers kept, and gains a Size. A graph made before keeps its nodes' look when they are brought up to date: a setting left at its old default keeps that default, and a setting newly offered (the massif's Size) starts at what the old version had.


**No water a graph did not ask for**

A new terrain graph no longer floods its low ground with the world's sea. Its settings (with no node selected) have a **Sea** switch, off for a new graph: Apply then lays no water but what the Map Output's Water carries, and takes the map's old sea away where it lays its ground; the Generator Viewer and the nodes' thumbnails draw no sea, and the graph's nodes treat no ground as under water, so that trees grow down to the lowest ground. Turn **Sea** on, at its level, for an ocean, an island or a coast. Graphs saved before keep their sea and apply as they did.


**Removing or moving a layer no longer freezes Massif**

Removing a layer from the Layers panel, or dragging one to another place in the list, froze Massif for several seconds on a big map (Fenrir, 1.5.1). Moving a layer now only changes the list, and removing one draws again only the parts of the map it was painted on; both are undone and redone at once.


**An axolotl on the home screen**

Settings ▸ Appearance ▸ Home background has a fourth style, Axolotl: a cute pink axolotl floats on its back in the middle of a pond drawn in the same blocks as the Pond, breathing slowly, its frilly gills swaying, rings spreading from it as it drifts. Light gathers in rounded cells on the bed, tiny fish and bubble trails pass, and corals, seaweed and lily pads line the sides, leaving the middle clear for the words. It is pastel in the light theme and a deep blue night with glowing motes in the dark one; it turns to greys in high contrast and stands still with Reduce motion on.


**A graph keeps its proportions on any map**

A terrain graph no longer turns into needles on a small map. The graph's lengths and heights now read in the graph's own unit (the terrain is 10 wide, see below), never blocks, and height sliders go past the top of the range. The Map Output's new Heights setting says where they stand in the world: Keep proportions, a new graph's, shrinks the heights about the sea level as much as the terrain when Apply lays it over a smaller map, so that slopes stay as steep and land stays land (a quarter as high over the sea on a map of 1,024 blocks for a terrain of 4,096); World range lays the terrain's height range between Ground from Y and Ground to Y whatever the map's size. A Volcano added fresh (Volcano 3) has plain flanks cut by its ravines and gullies, its Size a share of the terrain (at 1 its foot spans the whole terrain); lava flows, smaller cones and a breached rim are there when asked, at 0 by default. The Map Output's thumbnail shows the map's colours even with the thumbnails in clay. Graphs made before keep their heights in blocks and apply as they did.

**Nothing wired, nothing laid: no colours of the viewer's own**

With nothing on the Map Output's Albedo, the Generator Viewer, the 3D view and the thumbnails show the terrain in clay, as Apply lays no blocks of its own then and the map keeps its terrains and biomes; they no longer tint it green, grey and white by height. Graphs made before apply as they did.

**Workshop composites follow their package**

A composite added from the Workshop now follows its package: when the package brings a new version of it, a graph opened has its copy brought up to that version with its nodes, its settings kept, said on the canvas with Undo. The Caldera's copies become Caldera 1.1.0, whose Size is a share of the terrain: at 1 its rim spans the whole terrain.


**Steep faces without stripes in the 3D views**

The lee faces of dunes and a Fault's scarp no longer show dark streaks running down them in the Generator Viewer's 3D view: the rock's lumps, grain and beds are now laid where the face is drawn, where they were laid in blocks and so stretched from top to bottom when the relief is drawn steeper than it is. The relief and the export are unchanged.

**Barchans whole**

Barchan dunes (Dunes 2) each fade out before the edge of their patch, where they were cut by a straight wall where two patches met. Graphs made before keep Dunes 1 until updated.

**The Seed field in line**

In Node Properties, the Seed field and its dice now stand where the other rows' sliders do, as wide, instead of reaching to the panel's edge.


**A Workshop composite follows its update at once**

A composite copied from a Workshop package, such as the Caldera, now follows the package as soon as it is updated in the Workshop, while the graph is open: before, it only followed on the next opening of the graph, so that a Caldera at Size 1 kept its old, smaller size after updating to Caldera 1.1.0. The update is counted with the nodes updated and undone with them.

**The Workshop tells of updates sooner**

The dot on the Workshop button, which says an installed package has an update, now shows within the hour of the update's release: Massif checks the Workshop when it starts if it has not for an hour (it waited a day) and every six hours while it stays open.

**Volcano 4: as tall as asked**

New Volcano nodes have a Height, how high the summit rises over the plain around it, up to well over the terrain's height range, so that a stratovolcano can stand as tall as wanted. Base is now called Ground level and says what it does, raise or lower the whole volcano; Size alone sets how wide its foot is. The collapsed caldera is gone from new Volcanos, the Caldera composite making calderas; graphs set to one keep their Volcano.

**The graph in its own unit, never blocks**

In Node Properties, on the nodes' pictures and in the viewer's legend, the graph's lengths and heights now read in one unit on every axis: the terrain is 10 wide, and a height of 1 is a tenth of its side. Dunes 140 blocks apart on a terrain of 4,096 read 0.34, and points placed on the terrain read from 0 to 10 across. What is stored does not change, and true ratios, such as a Caldera's Size or a crater's share of its volcano, stay ratios.


**Mesas whose feet ease into the ground**

Mesas and buttes (version 2) no longer leave a lip along the foot of their cliffs, where the scree rose, dropped back to the ground and rose again into the wall: the scree now climbs to the wall and eases down into the plain. Their Height slider stops at a height mesas have, where it reached twice the terrain's height range; any height can still be typed. Height sliders in general reach past the top of the range only where the node's own heights reach it.

**Cliffs without painted strata or ticks**

The 3D views no longer paint dark bands across rock faces, which read as the shadows of ledges that were not there: the rock's beds now show only in the light their relief catches. At 4K and finer, the lips of cliffs and ledges no longer show rows of light and dark ticks, where a flat sample was lit on a face the view draws steep.

**Canyons whose walls are whole**

In a network of canyons (Canyon, version 3), a side canyon now meets the main one without a thin straight step through their walls, where one canyon's depth gave way to the other's along the line they met.

**Erosion that shows**

The Alpine Range (version 6) erodes plainly: at its default Erosion its rivers cut about 9 blocks deep on average and 34 in the deepest valleys of a terrain of 4,096 blocks, where version 5 cut 1 and 6, so that Erosion 0 and 2 look clearly apart. Its softer rock gives way faster and the sediment leaves its valleys.


**Trees in 3D, leaf colour and snow**

The tree in Grow trees can now be turned with a drag and zoomed with the wheel. Above it, Procedural shows the tree as it grows before it is laid in blocks, and Minecraft and Conquest show its blocks with their textures, whatever block set the species has. Roots and root earth under the foot now show as patches of the ground, as in the game, instead of a floating mound. Two new settings come with it: Leaf colour lays part of the leaves in a yellower or a darker kind, in patches, and Snow lays layers of snow on the tops of the leaves and limbs. Both are kept in the species, so the Forest node and Populate grow them too.

**Conquest trees laid as by hand (Experimental)**

With the Growth engine and Conquest Reforged's blocks, an oak or a Scots pine (Orange pine wood, Pine needles) is now laid as the mod's builders lay their trees: a trunk on one block in the mod's pillars and quarter logs, limbs in diagonal branches that follow them block by block and end in sprays of twigs, no piece floating, leaves in notched clumps against the wood with the main limbs showing, and a pine's needles in pads with their rims and twigs. A tree takes about the blocks a hand-built one of its height does. Beech, birch and acacia are laid the same way but are not tuned yet.


**A selection painted with a filter keeps to it**

The Selection brush now keeps to the brush's filter, as every other brush does: painted with Only on dry land, a terrain or heights, it selects only the columns the filter lets through, weighed as the filter weighs them, where it selected the whole stroke, water included. A graph area made from that selection, and Apply, keep to the same columns (reported by Akgdmu).


**Grow trees shows its tree as the game draws it**

The tree beside Grow trees' settings is now seen in perspective, as in the World 3D view: drag to turn it, from above or from below, right-drag (or Shift-drag) to move it, scroll to come nearer. In Minecraft and Conquest its blocks have their own models and textures, as the game draws them: Conquest Reforged's diagonal branches, bushy leaves and needle pads, and fences and walls joined to their neighbours, where every block that was not a whole cube showed as a small floating box. In Procedural, the bark turns with the limbs instead of staying put on the screen. Conquest Reforged is offered, as a block set and as a view, only once the mod is loaded in File ▸ Game & mods….


**Pines stand straight, and Grow trees shows the tree on its ground**

A pine or a fir grown with the Growth engine stands on one straight column of logs, in the game's blocks as in Conquest Reforged's, where its trunk stepped aside or moved from corner to corner of its blocks every few heights; a Conquest pine's limbs end in needles, not in a cut end. Grow trees shows its tree on the backdrop of the 3D views, which follows the theme, standing on a patch of its ground's blocks (grass, or podzol under a conifer) that fades out at its edges, with its shadow, instead of a flat disc on a blue sky.


**Growth grows Conquest Reforged's trees for now**

In Grow trees, the Growth engine is offered with Conquest Reforged's blocks only in this version: with the game's blocks, trees grow by Rules, as the window says. Growth in the game's blocks is being reworked for a later version.


**The Caldera's rim reaches the terrain's edges at Size 1**

Caldera 1.1.1 (Workshop) puts its rim's crest on the terrain's edges at Size 1, where it stood about four fifths of the way out; its outer slopes go on beyond them. Its default Size goes from 0.18 to 0.15, which keeps its look. Copies already in a graph follow it when the world is opened. The package's own graph computes again: its Caldera asked for a version no composite had.

**One Caldera in node search**

A composite added from the Workshop shows once in node search, tagged Workshop, where the world's copy showed beside it as a second "Caldera · Composite". The world's own composites are tagged This graph.

**Dunes that read as dunes**

New Dunes nodes (version 3) lay ridges 64 blocks apart and 8 tall by default, where version 2 laid 160 and 24: on a terrain stretched over a big map, version 2's ridges rose as hills. Dunes already in a graph keep theirs.

**Erosion cuts mesas back at their rims**

New Erosion nodes (version 6) keep the flat tops of mesas, buttes and plateaus and cut gullies back into their rims, deeper as Duration grows: at the default Duration of 3 branching gullies notch every rim of Mesas and buttes, and at 8 they reach far into the tops, where version 5 wore whole mesas down as hills. A new Cap rock setting (0.5) is how hard those flat tops are. Erosion nodes already in a graph keep version 5.

**Cliffs without painted blotches**

The Generator Viewer's 3D view no longer paints dark blotches over cliffs: steep rock took the graph's colour darkened and lightened by lumps about 12 blocks across, from 0.62 to 1.28 times, which read as shading where there was none. Its lumps and beds now show only in the light, the colour varying by a tenth. New Canyon nodes (version 4) give the tops a low relief (Top relief, 0.1 of the depth) instead of a flat plain.


**Paint terrain in 3D as wide as on the map.** In the 3D Sculpt view, Paint terrain no longer stops at 64 blocks of radius: it paints with the brush at the size it has on the map, the matter sculpted under it included, and costs about what it does there. Raise, Lower and smoothing still shape 64 blocks around at most, as their work grows with the cube of the brush. Thanks to Deveris for asking.


**Caves no longer flood structures placed on the map**

A structure placed in a painted cave layer, such as an Ancient City, keeps the caves' water and lava a block beyond its edges: rock stays where an aquifer would have run into its halls, and no dripstone, lichen or other cave decoration grows inside it. Moving or removing the structure updates the caves around it.

## New in 1.5.1

**Streams change the land only on export**

The Streams tool paints a layer, as WorldPainter's layers are: the map's heights, terrains and water stay as they are, and a stream's bed, water and banks are made when the world is exported, from the land as it is then, while the 2D map and the 3D view show them already. Rubbing a stream out leaves nothing of it, even where the land was sculpted under it since, and a profile changed changes every stream painted with it; trees, rocks and plants painted over a stream stand in it at their height. The settings are laid out as asked: Bed (cut, max depth, terrain), Non-full blocks (on the streambed, on the banks, bank width) and Water (smooth water, height), and the warning about smooth water over non-full blocks no longer shows when the Water Levels extension is installed. Maps saved by 1.4 and 1.5, whose streams were cut into the land, get their land back when opened.


**One list of tree species for every tool**

Trees came from three places that did not agree: the Forest node's fixed list, the tree pack that Populate and the Packs panel use, and Grow trees, whose settings were kept nowhere. They now share one list of species: the tree generator's ten, the tree pack's sixteen, and the map's own. Grow trees edits a species: **Save species** keeps it in the map and grows every tree of it again wherever it stands (the Forest's, Populate's, a group's, the Packs panel's), and a name under **New species** saves a new one. The Forest node's species slots, Populate's **Trees** of each family of biomes, vegetation groups and scripts pick from that list, by id or by name; maps, graphs and scripts of before keep their trees (`species.1: "spruce"` still works, and `species.1: "big_oaks"` now does).


**Forests with a floor**

The Forest node now lays the floor of its woods when you Apply: tall grass, ferns and flowers in patches around and under the trees, as Populate's own ground covers, and bushes under them. A dense wood gets a full floor and a lone tree a ring under its crown; wet climates grow more ferns, dry ones more flowers, and nothing grows in water or on steep ground. Floor and Bushes set how much, and three Plant slots pick which plants, from the same list Populate uses.


**One Climate node for the whole climate**

The Generator Graph has a **Climate** node, in the Node Library's Climate section: plug a relief into its Height and it gives the wind, temperature, humidity, rain, biomes, tree density and biome colours, ready for a Forest and the Map Output. It holds the Wind, Humidity, Temperature and Biomes nodes wired together and shows the settings most maps change (wind direction and speed, the warm side, Warm and Cold, moisture, peaks, beaches, one seed); open it to see the nodes inside, and Edit a copy to change anything else. A new example, **Climate and forest**, goes from a relief through Climate to a Forest. Graphs made before are unchanged.


**Tall modded plants, the Biome tool's settings and exports that remember**

A mod's plant two blocks high (Conquest Reforged's, Let's Do's…) now grows as both its halves however it came to the map: typed by its id, set in a ground cover, laid by Populate, a Workshop pack or a Forest's floor; it was written as its lower half alone. With Paint biome in hand, Tool Settings lists the biomes, with their search, to pick the one to paint there. Each map remembers, in its file, the part of its last Minecraft export (Only the selection, a test export's blocks or regions) and its data packs, and the export dialog offers them again. Smoothing painted over a stream leaves no slab or stair behind once the stream is rubbed out, in maps of 1.5.0 too.


**A new map in one sentence**

The home screen's New map is now a single line, "A map of 1024 × 1024 blocks, 384 high from −64, with Hills", whose words in pills are its fields: the size, the world's height and bottom, and the land (a landform, a template of the terrain generator, or Surprise me, picked by the seed). "+ sea level" adds a sea at the level you type, and "made of" appears when you have block palettes to choose from. Tab moves between the fields and Enter creates the map; the open, import, height map and real place links sit under it. The defaults make the same map as before.


**Water over layered ground: Flood, the 2D map and the 3D view agree**

Three water fixes announced in 1.5.0 did not cover layered ground (maps smoothed with layers or slabs, such as Conquest maps imported from WorldPainter). Flood filled the shallowest step of layers under its waterline, but the 2D map showed it as dry land, so a shallow pond of layers did not show at all and a lake looked flooded in some places and not others; the sculpting brushes then took that water away, and the water tools said the ground there was dry. The 2D map now shows that water on a smoothed map, and the brushes and the water tools keep it. In the 3D view, water over layers seven eighths high lay exactly on them and flickered with them pixel by pixel, near and far, as the view moved: the water is now always drawn over them.


**Region follows a caldera's rim**

The Region node's outline now stays on the crest that rings its basin. On a caldera with gullied walls it used to leak down the outer slopes, through the rim's lowest notch and along a valley to the terrain's edge, and it was jagged where it did follow the rim. It now reads the relief at the scale of Rim width, so gullies and notches narrower than the rim no longer cut it: the whole crater is inside, the outer slopes outside, and the outline is one closed, smooth line. Keep, Fade and the seeds work as before.


**The map no longer freezes when it opens with streams**

Opening a map, or switching dimension, while the 2D or 3D view was drawing could freeze Massif for good on a map with streams: reading which tiles hold a stream and drawing the tiles near them waited on each other. They no longer do.


**Trees at the game's size**

Every tree species now makes two choices, in Grow trees: **Scale**, Game or Grand, and **Blocks**, Survival or Detailed. Game trees have the game's proportions: an oak 5 to 8 blocks tall on a trunk of one with its leaves within reach, a spruce 7 to 11, the Great oak and the Giant sequoia as the game's dark oak and mega spruce. Grand trees are the two to four times taller ones every tree of Massif was until now. Survival keeps to logs and leaves; Detailed adds thin branches of fences and walls and flared trunks. New maps grow Game and Survival trees, in the Forest node, Populate and vegetation groups alike; maps made before keep their grand trees, block for block. A Forest slot or a script can make the choices for its own trees after an `@`, `species.1: "oak@grand+detailed"`, shown as Oak · Grand · Detailed; graphs made before are written so, and keep their trees.


**Height limits with decimals**

A brush's **At or above** and **At or below** height limits take a height with its decimals, such as 19.375 (three layers on block 19), and compare it with the ground's precise height: on layered maps a brush can keep to a step of layers. Whole heights work as before, counting whole blocks, and saved filters and maps are unchanged. The fields show decimals only when typed, or slide in eighths of a block with **Settings ▸ Appearance ▸ Heights with decimals in Info** on.


**Map Size: grow or crop the map by tiles (nedgar).** Edit ▸ Map Size… adds tiles of 128 blocks to any side of the map or takes them away, and a click or a drag on the map's picture adds or removes tiles one by one, as WorldPainter's Add/Remove Tiles. The land added continues the map's edges (their heights, water, terrains and biomes, smoothed farther out), or slopes into a sea, eases to flat land, or into generated hills, over as many blocks as you choose, so the map ends in no cliff. One step to undo. Tiles taken away drop what lay on them (layers, streams, caves, sculpted blocks, Forest trees, and the structures, villages and graph areas left with nothing on the map).


**Accept or reject single tiles of a contribution (Fenrir).** In the Versions panel's review, Pick tiles on the map lets you click or drag over the map to pick tiles of 128 blocks (Shift adds, Cmd or Ctrl takes out), then Accept or Reject only those, instead of a whole area at once. The rest of each area stays as you decided it, and the area says how many of its tiles are taken.


**A living pond behind the home screen**

The home screen has a new background, **Pond**, now the default for new installs: a pond seen from above, laid in blocks. Koi swim their rounds under the surface, lily pads bob, a lotus opens, willow strands sway from the top corners and caustics dance on the bed; now and then a koi rises toward the light, a petal is pushed by a koi's wake and a dragonfly lands on the lotus. The light theme drifts from day to golden hour, the dark one is a moonlit pond with fireflies. It is a 20-second loop at 30 frames a second, stops when the window is behind another, and stands still with Reduce motion. Pick it, or keep your current background, in **Settings ▸ Appearance ▸ Home background**.


**WorldPainter maps keep their colours**

Custom terrains and custom layers imported from WorldPainter show on the 2D map in the colours WorldPainter shows them in (Jack). A ground cover or a custom object layer took Massif's default colour instead of its own, a terrain's colour from WorldPainter was replaced by its blocks' once the game was read, and a custom terrain without one took its first block's colour rather than that of the blocks it mixes. A terrain's colour from WorldPainter now counts as one set with Map colour in its right-click menu, which Auto turns back to its blocks' colour, and a colour set there no longer goes back to the blocks' when the game is read again. Maps imported before keep the colours they were saved with: import the .world again to get WorldPainter's.


**Arranging a graph with a node wired to nothing no longer crashes**

Arrange in the Generator Graph stopped Massif with an error when the graph held a node connected to nothing. Such a node is now left where the layout puts it.


**Cover steep terrain**

File ▸ World Information… has WorldPainter's Cover steep terrain (Jack). On, the terrain painted on a column goes on down its sides to the lowest column around, so that cliffs and steep slopes show the blocks painted on them (dirt under grass, a custom terrain's own blocks) in the export and in the 3D view, rather than the grey stone under the terrain's top layers. It is off for new maps and maps of before, whose exports stay exactly as they were, and a WorldPainter world brings the setting it had.


**Forests grow on soil, not on bare rock**

A new Forest node grows its trees only on soil: grass blocks (snowy too), dirt, coarse and rooted dirt, podzol, mycelium, moss, mud and the mods' soils, read from the block at the top of the ground as Apply writes it, so a caldera of basalt stays bare. Its new Grows on setting switches to Any ground; Soil blocks lists the blocks trees grow on (add or remove blocks from its list, type any block's id), Never on the blocks they never grow on, and Soil around asks that much of the ground within a tree's crown be soil too, so a lone dirt block in the rock grows no tree. The Generator Viewer shows the trees the map's ground lets stand. Forests of graphs made before keep growing on any ground. In the 3D View, the underside of oak, spruce and other tinted leaves is green again, where it showed grey like stone when seen from below.


**Hide the water to see the ground under it, and hidden layers hidden in 3D**

The 2D map's header has a **Show water** button (the waves), as the 3D views had: off, the water and lava are no longer drawn and the ground under them shows as if dry, to see and paint a lake's or the sea's floor. **View ▸ Show Water** (⌥W, in Settings ▸ Keyboard) turns them off or on in every map and 3D view at once. Only the views change; the map keeps its water and exports it. In the 3D view, ground covers hidden in the Layers panel (such as Conquest's grass layers on a smoothed map) still coloured the layers and slabs of the smoothed ground: hidden, those now show their own blocks, and shown, they take the cover's colour only where it grows, as the full blocks around them do.


**Palettes in the brush filter**

Brush Settings ▸ What is on the map can now be only on, or except on, a whole palette of the Layers panel: **Add** lists your palettes with the terrains, biomes and layers, marked Palette and found by their name in the search, and a palette's chip carries a layers icon. One entry stands for every layer in the palette ("only on Trees" in place of each species one by one), and it follows the palette: a layer moved into it or out of it later counts, or stops counting, the next time you paint. The filter keeps the palette by its name with the brush settings.


**Shallow water over layered ground counts as water for the brush filter and Info**

On a map smoothed with layers, the shallow water Flood lays over the layers under its waterline showed in the 3D view (and, since the fixes above, on the 2D map) but the brush filter's **Only on Water** did not paint there and **Except on Water** painted over it, as if it were dry land; the Info panel gave it no depth. The filter, its Keep away from and Only near water, and Info now judge water as Flood, the 2D map, the 3D view and the export do: over a smoothed map's layers under the waterline, the water is there. Maps not smoothed are unchanged.


**Lowering the land into the sea deepens it, with no walls**

Lowering the land into the sea, with Raise / Lower or any tool that lowers the ground, left a dry pit walled all around by a ring of columns at the sea's level, white walls in the 3D view and an outline on the 2D map, unless the water was erased first. The sea now runs into the land lowered under its level beside it, on plain and layered ground alike: the 2D map, the 3D view and the export show the sea widened and deeper. Land lowered beside a lake or a river still stops at its level, and a pit dug inland stays dry.


**The 3D View's Studio shows the land whole**

In the 3D View's Studio, the map's outer sides are drawn as in the normal view. Left out, the land was a hollow skin: seen from beside or below the map's edge, the surface floated over the dark sky, and the walls of some columns (over caves, under overhangs) hung from it as long thin pillars of stone.


**Trees turned off stay off**

The map's **Objects** button (the tree) turned off did not hide the trees with the Objects tool or another Decor tool in hand, nor in True Colour, nor with most other tools: off only meant "as the tool calls for". Clicked, it now shows or hides the trees, bushes and rocks whatever the tool, and its right-click's **Automatic** goes back to letting the tool and the view decide. The Diorama and the Render side also left in the trees of object layers hidden in the Layers panel (a Forest node's "Forest · Oak", Bushes…); they leave them out now, as the map and the 3D view do. The export still lays every layer.


**Smooth terrain on Conquest Reforged maps: every piece by default**

With Conquest Reforged read, Smooth terrain gave its grass, dirt, sands, gravels and mycelium layers only, so steep slopes of soil kept whole steps wherever the land climbs more than a block from one column to the next, and dirt (no layers in Conquest) was not smoothed at all; the game's terracottas (Conquest's mudstones) and dripstone had no vertical slabs or corners. They now take every piece Conquest has: layers, slabs, stairs, vertical slabs and corners. Terrains you set by hand in Edit ▸ Smooth terrain… keep your choice; **Back to the defaults** gives them the new ones.


**Three home backgrounds, and nothing behind the words**

Settings ▸ Appearance ▸ Home background now offers three styles: the Pond, a new **Forest river** (a river winding through a forest, seen from above in the same blocks as the pond: only its water flows and a few crowns sway, a summer day in the light theme and a warm dusk in the dark one) and **Solid colour**, one of twelve plain colours picked straight in the settings' picture. Ridges, Waves, Pixel and Prism are gone, and a background chosen among them comes back as the pond. The pale mist that sat behind the home screen's sentence is gone too: the picture only darkens gently towards its foot, across its whole width (lightens, on the pond by day), which keeps the words readable instead.

**The new map in one short sentence**

The new map is now one short sentence set large near the foot of the home screen, straight on the background: "A 1024 × 1024 map of Hills in Vanilla", its values in the accent colour to click, type or pick in place, and **Create map** at its end; the chain between the two sides links them, as before. The height, the bottom and the sea level moved to the small line under the button, set the same way ("384 high from −64 · sea off · …"). Every value keeps its width whatever you pick, so nothing moves; a narrow window puts the sentence on two lines.

## New in 1.5.0

**Place a Shape by pointing**

With a Shape node selected, the Generator Viewer draws its outline, on the 2D picture and laid on the 3D relief. Click the terrain to put its centre there, in 2D or 3D, drag the centre to move it and the handle on the outline to set the radius; the pointer's place in blocks shows in a corner, the same numbers as the Centre's fields. **Fit to basin** moves the circle to the middle of the crater or hollow around its centre and grows it to the nearest rim: filling a Caldera's floor with Mix colours is a click.


**Clearer analysis views in 3D**

In the 3D View's Height, Slope, Biome and Relief modes, trees and other objects are hidden by default so the colours read cleanly; they still show in Terrain and True Colour, and the Objects button turns them on for the analysis modes too. The map's outer sides are drawn in a neutral grey in those modes, instead of each edge column's colour running down in vertical stripes.

**Studio in the 3D View**

A new Studio button in the 3D View's header shows the land on its own, like the Terrain side's studio: a plain dark sky, no fog, haze, clouds or shader effects, and the surface without the map's outer sides. Handy for clean pictures of a map; it is remembered between sessions.

**Trees on the 2D map follow the tool**

The trees and objects drawn on the map (the green spots) now show with the Decor tools and in True Colour, and step aside in the Slope, Biome and Relief views and while sculpting or painting, so they no longer hide the ground you are working on. A new Objects button in the map's bar keeps them on everywhere.

**Mix colours names its inputs from A**

Mix colours, and the other nodes whose inputs grow, always list their inputs from A on, each input after A with its own mask, even when A is left empty: they no longer read "B, C, Mask C, D". Node Properties also keeps the usual gap between its rows and the scroll bar.


**No more stop when the window changes size, and workspaces can be renamed**

Massif no longer stops on a "Scissor Rect is not contained in the render target" error when its window is resized or moved to another screen while a frame is drawn: that frame is skipped and the next one drawn at the new size. A workspace tab, such as "Generator 2", is renamed by double-clicking it or with Rename in its right-click menu; Return keeps the new name and Escape the old one.


**Size sliders fit the terrain**

In Node Properties, every size in blocks (a radius, a width, a scale) slides from 0 up to the terrain's own size rather than over the node's whole range: on a 1K terrain Shape's radius slides from 10 to 1,024, no longer to 8,000, so the slightest move changes it by a block or two rather than by hundreds. A larger size is typed in its field, up to 100,000; the number stays as typed, with the slider at its end, and the graph keeps it when it is saved and opened again. Heights keep their own range and the world's height limit.


**Region mask: a basin's real outline**

A new mask node, **Region** (Masks), follows the real outline of a crater, a caldera, a valley or any hollow instead of a circle. Select it and click the terrain in the Generator Viewer, in 2D or on the 3D relief, to place its seeds; it grows from them over its Height up to the crest that rings the basin, as rising water would, and stops on the crest all round. **Keep** chooses what the mask covers: the **Floor**, the **Inside** up to the crest, the **Rim** (a band of **Rim width** blocks astride the crest) or the **Outside**, with a **Fade** in blocks for a soft edge (0 is sharp). The viewer draws its outline while it is selected. In MassifScript it is `RegionMask`, also called `Basin` or `Watershed`.


**Arrange lays the graph out in layers**

The Generator Graph's Arrange button lays the nodes out from their sources on the left to the output on the right, in layers, rather than in columns by depth. Each node is spaced by its real size, so none overlaps another; the order within each layer is the one where the fewest wires cross, and each node sits level with what it is wired to, in the layer where its wires are shortest: an input used only near the output sits near the output. A wire that crosses several layers runs through reroute points in the gaps between them instead of over the nodes, and its old reroute points are dropped. Frames such as a "Misty Mountains" group are laid out as blocks, their nodes inside them and the frame fitted round them, instead of being torn apart. Nodes wired to nothing are set aside in rows under the rest, a selection is arranged without moving the other nodes, and the whole arrangement is one step to undo.


**Apply to map no longer takes all night above 4K**

Applying a node graph to a map larger than 4,096 blocks no longer computes the same eroded regions over and over: Apply now keeps as many of them in memory as the computer allows, half its RAM, and gives that memory back when it ends. A Caldera graph applied at 8,192 blocks now takes about 8 minutes where it stopped at a third after more than half an hour, and at 9,088 blocks about 7 minutes where it took hours.


**Thermal erosion keeps its detail on large maps**

On a map larger than the simulations' resolution (Apply past 4,096 blocks, the Generator Viewer past 8K), Thermal erosion is now worked out again at the finer resolution, window by window, instead of being enlarged from the coarser run: slopes come to the Talus angle block by block, and the small cliffs of the relief it wears no longer stand untouched. An 8,192-block map with Thermal erosion applies in about 19 seconds.


**No more straight grooves on large eroded maps**

On a map larger than the simulations' resolution (Apply past 4,096 blocks, the Generator Viewer past 8K), Erosion no longer cuts grooves one block wide running in straight lines across the slopes: its refinement keeps to the valleys at least as wide as its Erosion scale, as the whole run does, and a Caldera map of 16,384 blocks applies in about 9 minutes rather than 10.


**Villages and buildings placed by hand (preview)**

World has three new tools for villages. **Village** draws a village on the map, as a rectangle or a free outline, then its districts inside it, and lists the map's villages in Tool Settings as a tree of villages, districts and buildings. **Building** places a building with a click, its footprint shown under the pointer and turned with R, of one type or a random type from a list, and draws walls along a line. **Selection** picks one building, several with Shift or a box, and moves, turns and spreads them with a transform box; copy, paste and Delete work over the map, and each change is one step to undo. A selected building's settings are in Tool Settings, and the Building Designer edits its cells (rooms, canopies, arches, gardens, terraces) floor by floor. Buildings are saved with the map, drawn on the 2D map and as blocks in the 3D view and the export, and Apply keeps the land under them. The Asset Library has a Villages tab listing Village Packs, Architecture Packs and Structures. This is a preview: the buildings' blocks are simple placeholders until Architecture Packs come.


**Apply's progress bar tells the time it takes**

The bar of Apply to map no longer crawls at a tenth for most of an Apply and jumps at the end: it counts the terrain's simulations for what they weigh, the windows past 4,096 blocks with their refinement, and the time each window really took, and it never goes back. A Caldera map of 4,096 blocks shows half way after 20 s of its 25, where it showed 11 %.


**A realistic climate in the Generator Graph**

Wind, Temperature, Humidity and Biomes have a second version that works the climate out as the weather does. Wind goes round hills, runs fast along valleys that lie with it and over ridges, drops in their lee, and gives its speed in km/h; the 2D Generator Viewer draws arrows along it. Temperature falls 6.5 °C a kilometre, is warmer on slopes facing the sun and over hot ground such as volcanic land or geysers, and dry air is warmer. Humidity carries the sea's moisture along the wind, rains it out on the slopes it climbs, leaves the land behind mountains dry and keeps river banks damp. Biomes reads them on Whittaker's diagram, from tundra and taiga to deserts, savanna and jungle, and says how densely trees grow. The climate is the same whatever resolution the terrain is made at, and maps made before keep the first versions.


**Optional inputs no longer say "required"**

In a node's settings, an optional input left unconnected now says "optional" in grey (or what it stands for, such as "the sea only") rather than "required" in red; only an input the node cannot work without is still marked required.


**Drawn range without seams**

A new Drawn range node no longer draws thin seams across its flanks, straight from each bend of the line you draw or curved inside each bend: its version 2 measures a smooth distance to the line, so its slopes run on unbroken. Graphs made before keep version 1 and compute the same. On maps larger than the simulations' resolution, Thermal erosion's refinement also no longer smears long smooth slopes into streaks.


**Forests in the Generator Graph.** A new Forest node stands trees over the terrain: trunks spread evenly, never closer than a spacing in blocks, as dense as a mask asks (the Trees output of Biomes, or any mask), off water, steep slopes and an excluded area, between a lowest and a highest height. Up to four species (oak, spruce, birch, cherry, palm, willow, acacia, dead tree, great oak, giant sequoia) share them by the temperature, humidity and biomes each likes. The 2D Generator Viewer shows every tree as a small disc of its species' colour, and the node also gives the ground its crowns cover as a mask. Connected to the Map Output's new Forest input, Apply grows 8 to 16 trees of each species with the tree generator and stands them, turned and mirrored, on the ground; they show on the map, in 3D and in the export, and a new Apply replaces them. The same graph gives the same forest every time and at any resolution; the example m5-forest shows it.


**Gradient by slope**

The Gradient brush has a third way to lay its bands, **Slope**: flat ground takes the first band, the steepest the last, and the bands between share the slopes in between, measured as the map's Slope view shows them. Set the **Minimum** and **Maximum slope**, a **Curve** towards the gentle or the steep bands, whether ground flatter than the minimum takes the first band or stays as it is, and give any band a **Max height** above which it yields to the next (grass only below y 150). Noise and blob transitions blend the bands, so there are no contour lines. Paint it with the brush, or fill the selection or the whole map in one click and one undo (a 4,096 × 4,096 map in about a third of a second). Three built-in slope gradients start you off, Alpine, Desert canyon and Temperate hills, and yours are saved and shared in packs like the others.


**Better-looking grown trees**

Trees from Grow trees and the Forest node look more like hand-built ones. Crowns are uneven clusters of leaves round the ends of the branches, with gaps and no flat faces, rather than square clumps; branch ends no longer poke out of the leaves as log rings; trunks bend a little and narrow as they rise, and only large ones spread short roots into the ground; spruces have layered plates of needles, birches a slim white trunk under a light crown, oaks a broad low crown on a crooked trunk. Oaks mix in some dark oak leaves, willows and jungle or dark oak trees have hanging vines, and oaks, birches and cherries drop leaf litter or pink petals on the ground under them in the export. Trees already placed in a map keep their look; the Forest grows the new ones at its next Apply.


**Sculpting no longer spills water, and WorldPainter's painted water imports as water**

Raise and Lower, Flatten, Set height and Roughen now keep to the rule Smooth got in 1.4.1: land that was dry before a stroke stays dry, even where the map keeps a water level under the ground (every WorldPainter map does), and land lowered beside a river or lake stops at the water's level instead of being flooded. A hole dug inland stays dry until you Flood it, and a road cut through the land stays dry too. Rivers, streams and ponds painted in WorldPainter with a ground cover of water blocks, as Conquest maps paint them, now import as real water: the 2D map shows them, Flood, Drain and the water tools work on them, and they hold in the game instead of standing in steps over the land.


**No more freezes when zooming out on a large map with the Info panel open**

With the Info panel open in the Terrain or Biome view, each zoom or move of the map could freeze Massif for seconds on a large map (up to 5.7 s on a map of 53,888 × 43,008 blocks imported from WorldPainter), because its Legend read every tile on screen. It now reads at most 16 × 16 tiles spread over the view: the whole of such a map takes a few milliseconds instead of 4.7 s, and the Legend's shares stay close to the full count.


**No more flickering shores in the 3D view from far away**

Seen from high up over a large map, the 3D view no longer flickers along shores between the water and the shallow ground under it as the camera moves. The view keeps its depth precise however far the camera is, so water and ground a fraction of a block apart are always told apart.


**Switching workspace keeps the map where it was**

Switching to another workspace, such as Sculpting or Painting, no longer zooms the 2D map back out to the whole map: its map opens on the spot the last one showed, at the same zoom, as the 3D view already did. Opening another map still frames it whole.


**Heights with decimals in the Info panel**

A new option, **Settings ▸ Appearance ▸ Heights with decimals in Info** (off by default), shows the ground's height in the Info panel as the map stores it, with three decimals (18.875 on a layered map imported from WorldPainter, as WorldPainter's own builds show it), and the water's depth to match ("20, 1.125 deep" rather than "20, 1 deep").


**Clean Height, Slope and Relief views**

The 2D map's Height, Slope and Relief views, which read the shape of the ground, no longer draw the trees and objects of the object layers (such as the "Forest · Oak" layers the Forest node grows at Apply) nor the structures, even with the map bar's Objects button on or a Decor tool in hand. They still show in the Terrain and True Colour views, and in the Biome view with the Objects button.


**Searching a terrain in the Replace terrain dialog**

The terrain pickers of Edit ▸ Replace terrain closed as soon as their "Search terrain" field was clicked, and with them, on some systems, the whole dialog, so a terrain could not be searched for. A click inside a picker now keeps it open, a click anywhere while a picker or menu of a dialog is open closes that picker only, and Escape closes the picker first, then the dialog.


**Numbered settings in MassifScript work as the reference writes them**

A Forest's `species.1: "spruce"`, `share.2: 0.5` and the other numbered settings can be written bare, as the MassifScript reference lists them. The script stopped with "expected “,” or “)” between the arguments, found the number 0.1", and only the backticked form, `` `species.1`: ``, worked; both now give the same graph.


**Conquest Reforged's reeds keep the layers under them**

Exported for Conquest Reforged, the mod's plants that have no `layers` property of their own (its giant wild reeds, cattails and other marsh plants) turned the layers under them into a whole block, a full block showing under each plant. They now stand on the layers as WorldPainter lays them: the ground keeps its layers, smooth terrain's or a cover's, and the plant grows in the block above. The mod's plants with `layers` still sit as high as the layers under them, and the game's own plants still keep a whole block under them, as they would float.


**The Generator Viewer makes the resolution you ask for, whatever the terrain's size**

The viewer's Resolution is now the terrain's own detail, apart from its Terrain size in blocks: 8K over Caldera's 4,096 blocks makes 8,192 samples a side (it made 4K before and read "8K → 4K"), the same caldera with finer detail, since mountains, noise and erosion keep their size in blocks; 16K over a terrain of 1,024 blocks is 16 samples a block. The resolution never changes the terrain's extent any more: the offer to raise the Terrain size to the resolution, which made a caldera drawn for 4,096 blocks shrink to a corner of an 11,008-block terrain, is gone. When this computer's memory cannot hold the simulations as fine as the picture, they run coarser and the picture keeps what was asked ("8K · simulations 4K"); the arrow ("32K → 16K") shows only when less is made, and its tooltip says why. The 3D view no longer shows a needle or spikes while a large relief loads. Height map: Save… saves at the viewer's Resolution when it is finer than the blocks; Apply and the Minecraft export are unchanged.


**Dry land is dry, and a brush can stay near something**

The brush filter's **Dry land** counted a bank at the level of the water next to it as under water, when its ground holds none: a column whose top block is at or above the water's surface is now dry land, as the game and the export have it, so a "Dry land" stroke along a lake reaches the bank. A new **Only nearby** option, beside Keep away, is its inverse: the brush acts only within a distance of water, a terrain, a layer or a structure's blocks, with the same list, distance and soft edge (sand along the water, moss by the paths; with Dry land, a ring of the shore).


**The world export remembers where and for which version**

File ▸ Export to Minecraft now opens in the folder of your last export (your SSD, say) and for the version you last exported for, across restarts. When the folder you choose is in an instance (Prism Launcher, MultiMC, CurseForge, the Modrinth app or Minecraft's own launcher), the version that instance plays is proposed, else that of the world last saved there, with a short line saying why; you can still pick another. Settings ▸ Export ▸ Minecraft worlds sets the default folder and version, turns the detection off, and names the worlds from a template of the same tokens as the files' ({name} by default, {name} {date}, {name} {counter}…), cleaned of characters no system takes, a name already in the folder getting -2, -3.


**Restore a zone from a version**

The Versions panel's **Restore a zone…** puts back only a part of the map as an older version had it, chunk by chunk, and leaves the rest as it is now (Fenrir). Pick chunks on the map with a click or a drag, Shift to add and Cmd (Ctrl) to take out, or take those of a selection; switch between **Now** and **Version** to see them before and after, on the 2D map and in 3D; then **Restore** brings back their heights, water, terrains, biomes, layers, caves, sculpted blocks and the structures standing wholly within them, as one step to undo.

## New in 1.4.1

**An updated package's composite is the one you add**

After a Workshop package is updated, the Node Library adds its new version of a composite, with any settings the update brought, even when the document holds a copy of the older one. That copy used to be taken for the new one whenever its nodes were the same, so a setting added by the update, such as Caldera's Eye, did not show. The nodes already placed keep their own copy.


**Node-graph cards show their picture**

A node-graph package that names a cover picture now shows it on its Workshop card, cropped across the card's right and fading into it; Caldera, Coastal Cliffs, Fjords and River Deltas show a view of their own terrain. A package without a picture keeps the drawing of three nodes.


**Package pictures fill their frame**

A package's pictures in the Workshop now show in a frame of their own shape instead of a 16:9 one, so pictures of another ratio, such as the node graphs' 16:10 views, no longer leave grey bands on their sides.


**Node-graph cards in full picture**

A node-graph package with a picture now shows it across its whole Workshop card, behind a gradient from the card's colour that keeps the title, chips and buttons legible on the left and lets the picture show whole on the right.


**Palette packs show their palettes**

A node-graph package made only of SatMap palettes, such as Winter Colours, now shows them on its Workshop card: a column for each palette, side by side, its colours sharing the column's height, in place of a drawing of nodes.


**Grown trees have roots**

Every grown tree now has roots that fit its trunk: a thin birch, acacia or dead tree gets one to four logs lying at its foot instead of a bare pole coming out of the grass, and thick trunks keep their flare with roots spreading from it. The roots dip into the ground, so a tree on a slope holds to it instead of floating on one side, and the ground at its foot turns to rooted and coarse dirt. Conifers keep shallow roots, and palms only a small bulb. Grow the trees again (Grow trees…) to get the new roots in a layer made before.


**A legend for the map's colours, Auto paint's styles in colour, a clearer Eyedropper**

The Info panel has a Legend: in the Terrain and Biome views it lists the terrains or biomes on screen with their colours and shares, the most seen first, marks the one under the cursor, and pointing at a row brings it out on the map; the Height, Slope and True Colour views say how their colours read. Auto paint's Style menu shows each style's terrains in their map colours, and the style chosen shows them beside the menu. The Eyedropper always lists what it can pick, even a lone terrain, so the tool in hand no longer switches to Paint terrain on a plain click; a right-click picks nothing, and Tool Settings says in one line what a click and a Shift-click take.


**Grown trees' roots in the 3D view and in smaller sizes**

The 3D view now shows a grown tree's roots and root ground as the export lays them: only in the ground, so nothing hangs in the air at the foot of a tree on a slope. The bushes and small trees Tree sizes makes from grown trees keep their roots under the ground too, instead of standing on a layer of dirt.


**Grown trees are survival friendly at first**

Grow trees… now starts with **Survival friendly** on, for every kind of tree: the trees it grows are made of logs and leaves only, with no fences, walls, stairs or slabs, so players can cut them down as the game's own. Turn it off for the fuller look. Trees already in a map stay as they were grown.


**Older Intel cards on Windows draw with OpenGL, not the software renderer**

When Direct3D 12 and Vulkan only find Windows' software renderer (Microsoft Basic Render Driver), as on an Intel HD 4600, Massif now tries the card's OpenGL driver first, instead of drawing at a couple of frames a second. Cards with a Direct3D 12 driver, AMD's among them, are not affected.


**Noise blocks keep their columns**

In Paint terrain ▸ Noise, every block's share is as wide as the others' whatever its name, and the bin to take one out always shows, even in a narrow panel.


**Smoothing a riverbank no longer floods it**

Smoothing land next to a river or lake above the sea no longer spreads rectangles of water onto the shore: land that was dry stays dry, and a bank smoothed down stops at the water's level instead of standing under it.

## New in 1.4.0

**Eight new examples to start from, with pictures**: the bottom of the Terrain Generator's Library, Quick start, now shows each example as a card with its picture, its name and what it shows, grouped by kind of landscape (mountains, deserts, coasts and seas, rivers, journeys). The examples are new: an alpine massif worn by its rivers and glaciers, canyon country, dunes and mesas, a coastal continent, a volcanic island, a tropical archipelago, a river valley with its lakes, and the Showcase A–Z strip. Each is laid out in frames, one a step, with notes saying what each step does, and gives the map its height, water, colours and biomes; they replace the earlier eight, several of which were a single node.


**Lakes stay flat**

A lake whose finer rim has a notch now drops, flat, to the notch's height when the map is written, instead of taking a staircase surface, and a stream no longer stands higher than its lowest bank.


**Water never written hanging over lower ground**

Whatever makes a terrain graph's water (Rivers, Lakes, or a blend of waters under a soft mask, as a desert going dry), the water written into the map now rests on the map's own ground: none stands over a lower dry column beside it, and a body of water drops, flat, to where it spills.


**Graph areas: a graph applied to part of the map, blended in**

The Terrain Generator can now work on part of the map only. In the menu beside Apply to map, make an area from the selection (a rectangle, an ellipse, a lasso or a painted mask) and pick it in Where: the graph is computed over the area alone, at full detail (a 2000-block mountain on a 30,000-block map is as fast as a 2000-block map), the viewer and Live show it, and Apply to area writes inside its outline only, fading into the map across a border whose width and falloff you set: heights without a step and, with Erode the border, valleys and rivers carved across it so that they go on from the area into the map instead of a soft ramp, terrains and biomes in patches rather than speckles, rivers joining the map's water, caves and villages kept inside. Nothing outside the outline changes. A map holds several areas, each with the map's graph or its own, moved and resized with handles on the World map; applying an area again blends into the map as it was before its first Apply, and the Map node reads that map, with new Area and Layer outputs. Protected areas keep every Apply, the whole map's too, out.


**Twelve more SatMap palettes, shown in colour in their list**

SatMap gets twelve palettes, each with its own colours and its own blocks for Apply: Ice, Ultra ice (blue ice, packed ice and snow even on the faces), Martian, Moon (grey regolith, dark rock, bright ejecta), Red rock canyon, Icelandic moss over basalt, Autumn forest, Savanna, Mossy rainforest, Chalk cliffs, Salt flats and Dolomites. In the Palette list each name follows five small squares of its main colours, the closed list shows the chosen palette's too, and pointing at a palette shows the same patch of mountains coloured by it, so that they can be compared before picking one. The palettes that were there look as they did.


**Mountain range: a whole range at once**

A new Mountain range node fills the terrain with a range of mountains: ridges and summits with gullies down every flank, rugged at every scale as if already worn a little. Like the Mountain node it takes only Scale, Height, a Style (Basic, Eroded, Stratified, Alpine), a Bulk (Low, Medium, High) and a Seed. Its new Edges setting eases the relief down before the terrain's edges (Fall off, the default) or runs it on to them (Walls). The node that follows a line drawn on the terrain is now called Drawn range; it gains Edges too, set to Walls so that existing graphs make the same terrain. In MassifScript, `MountainRange` now names the new node and `DrawnRange` the drawn one.


**No water left standing over a steep bank**

A lake or river written by Apply could still stand several blocks over a dry column of its bank where the bank was steep: the map's ground there was lower than the terrain graph's under the water. The water is now held against the ground as the map writes it, so it floods that column or drops to the bank's level.


**The Workshop: brushes, materials, node graphs and more made by the community, installed in one click**

The Workshop button at the top right, beside Versions (and File ▸ Workshop…), opens the Workshop, where the community's content is found and installed: brushes, trees, materials, node graphs, structures and complete maps (village and architecture packs come with 1.5), each with its pictures, its description, its author, its licence and what it depends on. Search it, filter it by category, and Install: Massif downloads it, checks that it is the very file the list names (its SHA-256) and everything in it, and puts it in place in one step, with the packs it needs. What is installed is used from the tools: brushes as a group of their own in the brushes panel, trees and materials in the Packs panel, node graphs' composite nodes in the Terrain Generator's Node Library (a pick copies one into the graph, which then works anywhere). Installed and Updates list what you have and what has a newer version; Remove takes it away (maps that used it keep what they hold). Without a network, the list read last is shown and what is installed keeps working. Creators submit their work by pull request to the Workshop's repository, where every submission is checked automatically and looked at by a maintainer; `massif-cli check-package` gives the same verdict at home. To start it: Winter Brushes (snow, ice, frost, conifers) and Winter Colours (three composite nodes that colour a relief for winter).


**Keep brushes away from blocks**

Brush options have a new filter, Keep away: list what the brush must stay clear of — any structure, every fence, wall or path, one block the map's structures set, water, a terrain or a layer — and a distance in blocks, and the brush does nothing that close, with an optional soft edge beyond. It works with every brush that follows the filters (trees and objects, ground covers, paint, raise and lower…), and the brush outline hatches the columns it leaves alone. Edit ▸ Populate whole map has the same setting, on Any structure at first, so that the villages it lays keep their fences and paths clear of trees; and the selection tools can grow the selection around such blocks, or take them out of it.


**Graph areas: an eroded border carves valleys all around**

With Erode the border on, a graph area's border is now carved by running water all the way round: the area's slopes drain out through the border towards the map's low ground in valleys that cross it on every side, instead of the faint gullies of before or a soft ramp. Only the valleys are kept, not the general wearing down, so no moat forms along the border, and the map outside the outline is still untouched. The Map node has a new Border output, 1 across an area's border.


**Eroded Massif: one main summit, large valleys and their rivers**

The Eroded Massif the library adds now reads as one mountain from afar, as in Gaea: a main summit standing on its ridge over lower mountains, a few large valleys with flat floors and rivers running in them, and gullies without the rows of small pits they had. Its Water and Rivers outputs fill the map's rivers, and a new Rivers setting says how many there are. Micro erosion and Rock slide have a version 2 that does this smoothing; maps and graphs made before keep their Eroded Massif, Micro erosion and Rock slide as they were.


**A shorter view distance lightens the 3D view again**

Lowering Settings ▸ Graphics ▸ View distance now makes the 3D views hold less land at every block: the tiles they had built at full detail for the longer distance are built again at the coarser level of their ring, as the setting asks, instead of staying at full detail. A view set to 512 blocks could otherwise keep more land at every block than one set to 1,024.


**A real place's great lakes have one even floor and one water level**

A new world or a relief made from a real place no longer shows its sea or great lakes in rectangles of different blues. The elevation tiles give the surface of a great lake as rectangles flat at slightly different heights (Lakes Michigan and Huron at 176.0, 176.8, 177.0 and 177.4 m around the Straits of Mackinac), and each rectangle was kept as a lake of its own, with its floor dug under its own height: on the 2D map, rectangles with hard straight edges, a block deeper or shallower than the water beside them, and at higher scales a step in the water's surface. Lakes that touch, a couple of metres apart at most, are now one water at the lowest of their levels, so that its surface and its floor go on across the rectangles' edges.


**Massif starts on cards that refuse a graphics API's window, and survives a driver reset**

On some Windows computers Massif stopped at every start with "The surface isn't supported by this adapter" (an AMD Radeon RX 9070 XT with Vulkan): the card was listed with an API it then refused to draw in the window with. Massif now picks a card and API that can draw in its window, leaving such a pair aside for the next one (DirectX 12 there); should the driver refuse it anyway, Massif sets that API aside on this computer and starts again with the next one at once. And when the graphics card's driver stops and is reset while you work, Massif backs your map up, tells you, and starts again, offering the copy back, rather than stopping on an error.


**Each Generator Graph panel has its own view**

With two Generator Graph panels open on the Terrain side (an area added with + or split), moving or zooming in one moved the other too: both showed the same part of the graph. Each panel now keeps its own place and zoom, its own Frame all and minimap, and the map keeps them for the next time it is opened, so that one panel can show the top of a graph while another shows its bottom. They still edit the same graph, with one selection: a node selected or changed in one is selected or changed in the other. A new Generator Graph panel opens where the first one is looking; a composite opened in one opens in all, each panel coming back to where it was when it is left.


**Wires stay on a folded group**

A folded group of the Map Output (Life, Underground, Masks…) still shows the inputs that are wired in it, under its title, so the wires from a Village Generator's Structures and Roads, say, end on their sockets instead of nowhere. The inputs with nothing connected stay hidden until the group is opened, and connecting or removing a wire updates it at once.


**The Generator Viewer at 16K and 32K**

The Generator Viewer's Resolution now goes to 16K and 32K. Past 8K the terrain is made region by region, its simulations run whole at 8K and refine their result region by region as Apply does, and it is shown at 8K: the 3D view at 8K, the 2D view finer only when zoomed in. It takes about the memory of 8K, but many times its time; the status line counts the regions. **Settings ▸ Experimental ▸ Larger terrain graphs** lets the Terrain Generator's terrain be up to 131,072 blocks a side, which Apply makes window by window.


**Compact mode docks its panels flush**

In compact mode the panels are square and touch each other and the window's edges, sharing one thin line between neighbours instead of each having its own rounded frame with a gap around it, as in a classic docked editor. More of the window goes to the map, the 3D view and the Terrain side's viewer and graph. Outside compact mode nothing changes.


**Rivers reach the map on Apply, and deserts stay bare.** A Terrain graph's rivers now end up as water on the World side when you Apply it, as the Generator Viewer shows them: before, only still water such as lakes was kept, and every river running down its bed was dropped (the Canyon country quick start lost all its streams, keeping only the canyon's lake). Edit ▸ Populate whole map no longer grows trees in deserts: land mostly of sand, red sand or terracotta gets dead bushes and cacti, as the game has it, whatever biome it was painted, including a canyon coloured by SatMap's Badlands palette whose climate came out as a savanna or a jungle by its river.


**The Generator Viewer no longer freezes Massif**

While the Generator Viewer computes a picture, even a heavy one at 4096 or 8192, the rest of Massif keeps answering: zooming and moving the view stay smooth, the last picture staying shown (in 2D where that part of the terrain now lies) until the new one comes, and going to the World side is immediate and stops the work under way. A large 3D relief now reaches the graphics card over several frames instead of holding one.


**The Generator Viewer says what it computed, and stays within the computer's memory**

The viewer's legend now says the resolution its picture was really made at, the one it is shown at and the simulations' own, for example "16K, shown at 8K · simulations 8K, refined". The Resolution greys out those that need more memory than the computer can give, counting the simulations in the graph: Eroded Massif takes about 5 GB at 4K and would take about 20 GB at 8K, which froze or stopped 16 GB computers, so there it now stops at 4K. A map that kept a resolution too heavy for the computer is shown at the finest one that fits. Each option says its memory and, once a picture is made, about how long it would take. 64K and 128K are gone from the viewer: they could not be made in any useful time.


**Workshop cards show the real thing**

Every card in the Workshop now has a cover on one pattern: a dark card in the category's colour, the name in large letters, who made it, two or three facts (how many brushes or composites it holds, the Minecraft or Massif version, the licence), and on the right what the package holds, rendered by Massif from the package itself: a brush as a topographic map whose contour lines grow more opaque towards its top, a map as a diorama of its own terrain and water, a tree or a structure block by block in three-quarter view, a textured block, the graph's nodes and wires. The renders are made once per package version and kept. Hovering a card a moment opens a popover beside it with the package's own first picture, its version, when it came out and its rating (the share of 👍 its rating issue on GitHub has, once five people have voted; the package's page links to it as Rate on GitHub). Browse sorts by Featured, Updated, New or Top rated, and can show only the packages rated 70 % or more. A card's Official mark and Install button sit inside the card, on its bottom row. Creators pick which brush, tree or file the card shows, and its facts, with `cover` in the manifest (see docs/packages.md); packages made before are drawn all the same.


**Every viewer resolution again, saying what it makes, and the Terrain size a click away**

The Generator Viewer offers every resolution again, whatever the terrain's size. A terrain is made at a sample a block at most, so its Terrain size is also its resolution, for the viewer and for the height maps saved for Blender and other tools: a level finer than the terrain now says what it makes, for example "8K asked · 2K made" over a terrain of 2,048 blocks, and a click on that line raises the Terrain size to 8,192 blocks. Levels that need more memory than the computer can give stay greyed out.


**The Workshop's first official packages, and everything installed is used at once**

The Workshop opens with one official package per category: Northern Woods (five layers of cold-climate trees), Winter Ground (five winter mixes and three ground covers), Winter Patterns (six grounds for the Pattern tool), Winter Outpost (six small snowbound structures), Winter Brushes, Winter Colours (redone: its three composites now colour a relief and lay snow, stone and frozen soil when applied), the Showcase A–Z graph and the Showcase A–Z map. Presets are a category of their own, listed in the Pattern tool; installed graphs appear in the Terrain Generator's Library under From the Workshop; a map's page opens a copy of it, and a structures package's page adds its structures to the open map. Village and architecture packs are no longer shown before 1.5.


**Apply covers the whole map**

A terrain graph applied to a map larger than its Terrain size wrote only a square in the middle of the map and left the rest as it was: an example drawn at 2,048 blocks, applied to a map of 4,096, changed a quarter of it. An example opened over a map now takes the map's size, and a graph whose Terrain size is smaller than the map says so on the viewer, "The terrain covers 2,048 of the map's 4,096 blocks · Fit to the map", one click making it cover all of it. Placing a graph in a part of the map stays the job of a graph area.


**Four official brush packs**

The Workshop's brushes are now four hand-made packs of six landforms each: Mesa & Badlands (buttes, a stepped mesa, a canyon plateau, hoodoos), Volcanic (a stratovolcano, a caldera, cinder and shield volcanoes, a maar), Winter (a horn peak, a drumlin, a moraine, sastrugi, a snow drift, a snowflake) and Mountains (a ridged peak, a range, hills, an eroded dome, a cliffed ridge, a massif), in 16-bit greyscale whose edges fade to nothing. They replace Winter Brushes.


**Render no longer stops after the map changes**

Going back to the Render side after changing the map, on the Terrain side for example, could stop Massif: the renderer, packing the map's blocks shorter than before, sent them to the graphics card over the range it had marked for the longer ones. It now sends the shorter scene whole.


**16-bit brushes paint at 16 bits**

16-bit greyscale brushes, as the official Mesa & Badlands, Volcanic, Winter and Mountains packs' landforms, now paint with their 16 bits, so that a tall landform stamped at full height rises smoothly, without steps.


**Streams, and water that fits layered terrain**

A new **Streams** tool in the Water group paints streams, brooks and ponds with profiles saved in palettes, the way brushes are: how far the bed cuts into the land, how deep it goes at most (a wide stream deeper than a narrow one), layers or waterlogged slabs and stairs on its bed and banks, a streambed terrain, and how far the water stands under the banks, in whole blocks or, with Smooth water, in eighths for a Water Levels extension. Over flat ground it makes a still pool, even one shallower than a block; its water never stands over the land at its edges; the right button gives the land back. The **River** tool can now **Draw only**, painting its course with a stream or a terrain without digging, and has a **Range**. **Flood** on smoothed ground now fills layers and slabs up to the water's line, the shallowest step included, and waterlogs them. Trees and other objects no longer turn the layered ground around them into full blocks in the 3D view.


**Interface polish**

In compact mode, workspace tabs that do not fit beside the map's title now fade out instead of ending in a cut word against it. Sliders end at the same place in a group whatever the length of their values (the Camera's Aperture and Focus no longer run shorter than Angle). The Terrain graph's settings show "Simulation resolution" whole, with Seed aligned on the sliders. The Terrain panel's search is as wide as the panel, as the Biomes panel's is. On a Workshop package's page the line under the title starts where the title does, the picture is as wide as the page, and the Install button stays clear of the scroll bar; the Workshop's sections no longer shift by a point between Browse and a page.


**Extensions, and Water Levels for Conquest Reforged and ArdaCraft**

The Workshop gains its Extensions category: code that adds to Massif, run in its sandbox without files or network. This first version adds steps to the Minecraft export, and the first extension is **Water Levels**, for Argent's Water Levels mod: the water of streams painted with Smooth water keeps its height to an eighth of a block in the exported world, which loads with the game's own water without the mod. **Settings ▸ Extensions** lists the extensions installed, each with a switch; one switched off is left out of exports.


**Real biomes and vegetation, and a Populate tuned biome by biome**

A real place now comes with its real biomes: the Relief of a Real Place (and a new world from one) reads the land cover of ESA WorldCover, downloading only the squares of the area and keeping them, and paints each piece of land the biome its cover and climate call for — a jungle on Hawaii's wet slopes, plains and stony peaks higher up Mauna Kea, a desert on bare hot land, forests, taigas, savannas, swamps and snowy slopes elsewhere — with sand in the deserts. It also paints a Vegetation layer (dense, open, grassland, sparse, none) that Populate follows, so trees grow where the real trees are and towns and bare land stay bare; turn it off with Real biomes and vegetation. Populate itself is much more precise: each family of biomes has its own trees, clumping, plants, flowers and bushes to tune in the dialog, and can grow one of your own tree layers, such as imported palms. Each family also grows vegetation groups, named sets of trees, your own schematics and plants with their shares, reused across biomes and kept with the map and among your own: Desert oasis (palms, dead bushes and cacti, by water only), Cherry grove, Birch copse, Spruce stand, Acacia scrub, Swamp willows and Jungle edge come with Massif. Deserts get dead bushes and cacti (30 % at first) and a Desert oasis by the water, never grass; badlands dead bushes and sparse acacias; savannas lone acacias in tall and dry grass; swamps willows thickest along the water; plains clumps of oak and birch with flower patches; meadows no trees. Land cover © ESA WorldCover project, contains modified Copernicus Sentinel data (2021), CC BY 4.0.


**What you install shows where you use it**

The Brushes panel now holds every brush: the built-in shapes and terrain stamps, each brush pack installed from the Workshop in a section under its name, then your own groups and WorldPainter's folders (the Custom Brushes panel is gone; a layout that had it opens Brushes). The Structure tool's list does the same for structures: the game's, each structures package from the Workshop (Winter Outpost's cabin, watchtower, ice-fishing hut, frozen ruin, cairn and wayside shrine) and your own schematics, added with **Add structures…**; pick one and click the map to place it like a game structure, turned and with the land levelled under it. A new **Asset Library** (Tools ▸ Asset Library, or Assets on the toolbar) lists everything you have, a tab per kind (brushes, structures, trees), each category with its items' pictures, sizes and source: drag a category's title or use its ⋯ menu to choose which comes first, hide it from the tools, or rename your own folders. The Brushes panel and the Structure tool's list follow it, and the order is kept. Installing a structures package is all it takes: the Workshop page no longer offers a button to add it to the map.


**Palette list fits its content**

The Palette list of a SatMap node is no wider than its list and preview: the description of a palette wraps under its picture instead of stretching the list. Only the list scrolls now, so the preview stays in view while you look through the palettes.


**SatMap palettes from the Workshop.** A node-graph package can now bring SatMap palettes, and once installed they are listed in the SatMap node's Palette list under From the Workshop, with their colours and their preview. Picking one sets the node to Custom with the palette's colours and the blocks it lays, and the list then shows its name. A new Blocks setting lets any Custom palette lay the blocks of one of Massif's palettes rather than those nearest to its colours. In the Node Library, a composite installed from the Workshop shows its package's picture when pointed at.


**Quieter select menus**

Every select of the app (the Generator Viewer's resolution, the export's version, the palettes…) has its label and chevron as far from the ends of its pill as from its top and bottom. In the list it opens, the row pointed at or chosen is shown with a faint grey fill and slightly rounded corners instead of a bright outlined pill.


**Nodes drop onto wires, a tidier Node Library, SatMap's true colours in 3D and one Underground slider**

A node dragged over a wire in the Generator Graph lights it up and, let go, goes onto it: what fed the wire feeds the node and the node feeds what the wire fed, one step to undo, as in Blender; Alt-drag takes a node out of its chain and joins its neighbours. The Node Library sorts nodes by what they do: Alpine Range and the other mountain composites stand with the Shapes, the Village Generator under Structures, colourings with the Colours, each marked with the composite icon, and your own composites and the Workshop's under Custom nodes. The Generator Viewer now shows the map in SatMap's colours, as its preview does, instead of the pale colours of the blocks they turn into (Volcanic Night's deep blues showed as snow and ice). On the World side, the map's Underground cut has one slider with its height, which you slide or type, instead of two sliders side by side.


**Custom nodes in the Node Library**

The composite nodes you install from the Workshop (Winter Colours, Caldera…) no longer hide among Massif's own: the Terrain side's Node Library lists them under **Custom nodes**, beside Composites, a section per pack with its picture and what each node makes, followed by the composites you made in the map. The Asset Library has a **Nodes** tab for them, where packs are ordered, hidden from the Node Library and renamed, and **Open** puts a node in the graph and opens it to edit what it holds.


**A reworked caldera, and palettes from the Workshop.** The Volcano gains Size, which scales every volcano, Erosion, which wears its flanks into deeper gullies and sharper ridges, and Lake, which fills its crater with water over its floor through a new Water output. A new Collapsed caldera kind has an irregular, notched rim, steep walls falling to a flat floor and gullied outer slopes, so it looks worn without an Erosion node. A node-graph package can now bring SatMap palettes, listed in SatMap's Palette list under From the Workshop.


**The Generator Viewer's 3D relief without its sides**

The Generator Viewer in 3D has a **Sides** button beside Clay. Pressed, as before, the relief is walled down to its base like a block; released, only the terrain's surface shows, as a sheet. Each viewer keeps its choice in the map.


**Sharper volcanoes, alpine ranges and canyons**

New Volcano nodes look worn with no Erosion after them: a stratovolcano with a lobed outline, ravines branching down every flank and gullies between them, young lava flows standing over them, a crater broken on one side and parasitic cones, and one fills the middle of the terrain when none is placed (new settings: Breach, Lava flows). The Alpine Range composite now raises knife-edge crests, horns and arêtes along its crest before its rivers and glaciers cut it, sized to fill a terrain of 1024 to 2048 blocks (new settings: Ruggedness, Peak size). In Canyon Lands the seed now changes the main canyon's course too, unless you draw one. Maps made before keep the old nodes and look exactly as they did.


**Layered slopes without bands**

Smoothing with layers (Conquest Reforged's grass and soil layers, snow layers) now follows the land's height to the nearest eighth on every slope. Before, a column next to a higher one got half a block of layers whatever its own height, which left flat bands and small jumps at regular heights; the surface now rises one eighth at a time. Where the side of a whole block would show beside lower land, that block is made a full block of layers, so the layers wrap each step as WorldPainter's smooth covers do and no grass or dirt side shows along the slope. With the Water Levels extension, layers on a bank under water of a part of a block are waterlogged, and that water is no longer taken away at the bank.


**Workshop palettes in the Node Library, and a clearer error on composites**

A node-graph package's SatMap palettes now show in the Node Library under their pack, as SatMap → Volcanic Night and so on: picking one adds a plain SatMap set to that palette (its colours, its blocks, and the Shift and rock slopes it is made for), as one step to undo, rather than a composite. A composite left without one of its required inputs, such as its Height, now says "needs its input Height" on its own node, instead of naming a node inside it that could not be evaluated.


**Export the Generator Viewer's view as a PNG in one click**

The Generator Viewer's Map menu (the arrow beside Apply to map) ends with View: Export as PNG, which saves the view as shown, in 2D at the resolution it was made and in 3D at the viewport's size, with no dialog, into Pictures/Massif under the map's name, the node viewed and the time, so that palettes or settings are quick to compare. The message after it shows the file in Finder. Settings ▸ Export ▸ Quick exports sends them to another folder, or asks every time.


**Conquest Reforged's trees stand on the layers.** On ground smoothed with layers, the foot of a Conquest Reforged trunk (a block that reaches down into the one under it) now stands on the layers, as in WorldPainter, instead of turning the ground under it into a whole block of grass or dirt. The game's own trunks still keep a whole block under them, so they never float, and a block of a tree sunk into the ground (Sink) still replaces the layers. The 3D view shows it the same way.


**A nearly flat map keeps its SatMap colours in the Generator Viewer**

A map whose relief spans less than six blocks, such as a strong Eroded noise combined with a coast that ends up between 121 and 127 blocks, showed in the Generator Viewer in green and white instead of the colours of the SatMap wired to its Albedo. The viewer now paints such a map with its Albedo, as it does any other.


**Raised trees land on the layers.** Trees raised by a block, as WorldPainter's Conquest Reforged trees are (an offset of 1, to stand over a cover's layer), now stand on ground smoothed with layers instead of floating a block over it, and a plant of a ground cover no longer sits under the foot of a trunk.


**The Workshop's popovers say what a package is, and show at once**

Hovering a card in the Workshop now shows the package's short description under its name, above its version, date and rating, in at most three lines. A brush pack's popover shows its brushes side by side, three a row. The popover is about as wide as its card, and its picture is read as soon as the card shows, then kept for the next start, so it no longer appears after a wait.


**The Generator Viewer remembers how you like it**

The Generator Viewer's choices of how to look are now kept by Massif from one start to the next, for every map: 2D or 3D, Clay, Sides, the relief, the mask, contour lines, the background, the preview's resolution, the sun, the clouds, the sea and the other render settings, and Live. Turn the sides or the sea off once and they stay off. The camera and the node pinned stay with each map. The Height limit of the water tool, the Render side's sections and the mods of a Minecraft instance also stay folded or open as you left them.


**A softer, grey look**

Settings ▸ Appearance ▸ Tone offers **Soft** beside **Deep**, the look so far. In Soft, the dark theme is dark grey rather than near black and the light theme light grey rather than white, and each panel's title bar is a shade apart from its body. Text stays as legible as before, and high contrast, when on, keeps its own colours.


**Studio light in the Generator Viewer**

The sun badge at the top left of the 3D viewer now offers a second light beside the sun: Studio, an even, neutral light with no sun disc in the sky or on the water, under a plain grey sky, for showing a relief as it is. Its shadows are optional. The sun light is unchanged, and the choice is kept from one start to the next with the viewer's other settings.


**Workshop, Assets and Versions in one group**

The three buttons at the right of the header are now one segmented group: a single pill with a fine line between Workshop, Assets and Versions, each part lit on its own under the pointer, all the same height.


**One camera button saves the view**

The camera at the foot of the Generator Viewer now saves the view at once, in 2D as in 3D: under a name of its own in Pictures/Massif, or the folder set for quick exports (or it asks, if set so). A short message says it was saved, offers to show the file, and goes by itself, rather than a line that stayed in the bar. Export as PNG leaves the Map menu, the camera doing the same.


**Palette cards show the palette**

In Asset Library ▸ Nodes, a SatMap palette's card shows the palette itself, a patch of mountains coloured by it, rather than the composites' icon.


**Structures shown as they are built**

In Asset Library ▸ Structures, each structure shows a picture of itself: seen from above at three quarters, every block with the game's textures, made from its own blocks (the game's structures assembled from your installed game, a pack's or your own from their schematics). The pictures are made in the background and kept for the next start; a card shows its icon until its picture is ready.


**SatMap colours that follow the ground**

SatMap has a new **Follow ground** setting, under Shape. At 0 (the default, so existing graphs look as before) the ground's colours depend on height alone, and the grass and snow meet along a level band round every mountain. Raised, they follow the ground's shape: grass climbs higher up the valleys, snow lies on flats and crests but slides off steep slopes and holds lower on north faces, the bare rock shows a little sooner on steep ground, and the edge between them wavers irregularly. Apply's blocks follow the same edge. In the Terrain Generator's 3D view, the small round tree crowns drawn over dark green ground are now finer and irregular, so that they no longer read as rows of little circles.

**Water seen from the side in the 3D view**

In the Terrain Generator's 3D view, water over the ground (rivers, lakes, and the sea when shown) now has sides at the relief's edges, from the ground up to its level. Seen from the side, a sea a few blocks deep stood as a thin sheet floating over the ground with the sky showing between them; it now stands on the ground.


**Workshop packages fold in the Node Library**

In the Node Library, each Workshop package is one fold under Custom nodes, closed until opened, with how many it holds: opened, its nodes and its SatMap palettes, each palette with its colours. The search still finds every palette, and opens its package; a node or palette is added by a click or a drag from inside the fold.


**Larger real places.** With **Settings ▸ Experimental ▸ Larger maps** on, a real place can be larger than 32,768 blocks a side: a new world from a real place, or a map resized by **Edit ▸ Relief of a Real Place ▸ Change it**, goes up to 262,144. Past 32,768, a line under the size says that it is experimental, that you should plan for more than 7 GB of memory, and what the map will take, in red when the computer cannot spare it.


**Salt flats shows the blocks it lays**

SatMap's Salt flats palette showed white salt and pale clay in the Generator Viewer while Apply laid pink white terracotta, sand and red-brown terracotta, so the 3D view and the Render side disagreed. Its colours are now those of its blocks, band for band: white calcite low down, pink-beige white terracotta above, then sand, and red-brown terracotta on the faces. Raise SatMap's Follow ground for bands that follow the relief rather than running level.


**Map Output groups stay still while you draw a wire.** Dragging a wire towards the Map Output no longer opens its folded groups by itself, so Rock over the void's twelve inputs no longer push the group you aimed at out of sight. A folded group opens only when the wire rests on its title for a moment, like a spring-loaded folder, and folds again if you move on; dropping the wire on a folded group's title plugs it into the group's first free input that takes it, or lists those inputs to pick one when they are all taken.


**Node cards show their family in pixels**

The thin coloured band across the top of a node is now two rows of small squares in the colour of the node's family, over a soft tint of it, with the family's icon before the node's name. On the selected node a light passes along the squares every two seconds; it stays still with Reduce motion on, and High contrast drops the tint. The band no longer shows past the card's right edge, and a composite's second card shows only below it.


**Glacial valleys: Depth reaches below the lowest ground, and troughs taper**

New Glacial valleys nodes are version 2. Depth now scours the troughs below the lowest ground there was, as fjords are: before, a trough's floor stopped at the relief's lowest point, so past a certain value Depth changed nothing. The troughs also narrow toward their heads as the ice thins, ending in a tapering valley instead of a round bowl. Graphs made before keep version 1 and look as they did.


**Seeds are typed, not slid.** Every Seed, in Node Properties (nodes and Workshop composites alike), in the graph's own settings, and for caves, Grow trees and Populate, is now a number you type, with a dice beside it that draws another seed, rather than a slider that suggested some seeds were bigger than others. Saved seeds keep their values.


**A slow recompute shows.** When a change in the Generator Graph takes more than a moment to compute (a Caldera's six seconds), each node being made again says **Computing…** over its picture, and so does the Generator Viewer beside its caption, until the new pictures come; with reduced motion on, the words stay still, without the turning mark.


**More of the game's structures**

The Structure tool and the Asset Library offer a ruined portal (on the land and in the Nether), a Nether fossil and buried treasure, laid as the game lays them from its own files; the Asset Library also shows the game's five villages in a Villages section, pictured like the rest.


**Structures the chosen game does not have are greyed out**

Trial Chambers came with Minecraft 1.21: with an older game chosen in Blocks (1.20.1, say), the Structure tool now shows them, like any structure that game does not have, greyed out, and says which game is chosen and which version brought the structure, rather than failing when they are placed.


**Controls sit evenly in their settings, and Auto paint shows its colours**

A control inside a settings row now keeps the same gap to the row's edge on every side, and its corners follow the row's, so drop-downs, fields and segmented buttons no longer look pinched or flush against the border. A Seed is one field with its dice inside the same border, behind a thin divider. In the Auto paint dialog, each style in the Style list and the description under it show a small square of every terrain the style lays, in that terrain's map colour.


**Cleaner node cards**

Node cards are square at the top and rounded below. Their two rows of coloured squares run the full width, at the same small distance from the top and the sides, over a tint of the family's colour that fades out just under them. A selected node is outlined in its family's colour, the outline growing outwards so nothing in the card moves when it is selected. A composite no longer shows a second card under it.


**Even edges on node cards**

The coloured squares across the top of a node card now sit exactly as far from the card's sides as from its top, at any card width: the room left over goes into the gaps between the squares instead of the side margins.


**Structures are picked from cards, and Shift R turns them**

Tool Settings ▸ Structures shows each structure as a card with its picture and name, in the same foldable sections as before, the villages, ruined portals, Nether fossil and buried treasure included; the one in hand is in the accent colour. While a structure is in hand, Shift R over the map turns it a quarter clockwise and Alt Shift R the other way: its outline turns at once, and Turn in Tool Settings follows. The Building tool turns the building selected with the same keys, and R keeps turning the map's light. Both keys can be changed in Settings ▸ Keys.


**A lighter Workshop, and a tree pack's trees on its page**

In the light theme the Workshop's cards are light too, with dark text and soft chips. A tree pack's page shows every tree it holds in a row of small cards, each with its name and its layer, slid with the arrows or scrolled. A package's README is shown in full on its page, and its tables are drawn as tables.


**Even squares on node cards**

The gaps between the coloured squares across the top of a node card are now all the same: the room left over across the card makes the squares a touch wider instead of making some gaps wider than others.


**Hide the spawn point and the player**

View ▸ Show Spawn Point and View ▸ Show Player, and two buttons beside the map's other overlays, hide the spawn point's pin (on the map and in 3D) and the 3D view's mark on the map. The pin still shows while the Spawn point tool is in hand, and both choices are remembered.


**A tighter title bar on macOS**

The editor's first buttons (New, Open, Save, Export) now follow the window's close, minimise and zoom buttons at a normal gap rather than after a wide empty space, on the same line as them.


**A tree pack's page shows its trees one by one**

A tree pack's page in the Workshop shows only the carousel of its trees, each with its name and layer, rather than the large sheet of every tree above it; the sheet stays the picture of its card in Browse.


**A place on the map as a node setting**

Nodes can now take a place on the map as a setting: a small square shows the map under it with a dot you click or drag, and X and Z fields beside it to type it. A composite can expose it like any other setting, and the graph saves it.


**Every structure keeps its picture**

The Structure tool and the Asset Library show a picture for each of the game's structures even when the game chosen in Blocks does not have it (Trial Chambers in 1.20.1, for instance): Massif ships a small picture of each, drawn from the newest game, and the card stays greyed out with the reason on hover.


**Workshop cards, polished**

The Workshop's covers follow the theme everywhere: an extension's code panel is light with dark ink in the light theme, and tree sheets sit on the card's own background rather than black. A brush pack's card shows a few of its actual brushes as small shaded tiles, a node graph's card a calm row of three nodes joined by straight wires, and the chips under a title wrap onto a second line instead of running off the card. The "Rated 70 %+" filter is now called "Well rated".


**A steadier minimap, a clearer palette list**

The graph's minimap no longer flickers away during small pans, fades to a quarter when it lies over a node and comes back in full under the pointer, and draws the view as a neutral frame with muted node colours in both themes. In SatMap's palette list, long names fit or are cut short instead of running under the preview, the scroll bar keeps its gap, and a palette from the Workshop says which pack it comes from.


**Transform puts a relief on a place**

The Transform node has a Centre, a place on the map where the relief's middle is put before Offset moves it on. Composites can expose it, which is how River Delta's Centre and Caldera's Eye let you choose where on the map they lie.


**The structure tool follows the chosen game**

Choosing another Minecraft version in File ▸ Game & mods now reads its structures again: the structures it adds, such as the Trial Chambers in 1.21, become available at once, and the hint names the version chosen instead of the first one read.


**Finder previews fill their square on Retina screens**

On a Mac with a Retina screen, a map's picture in the Finder and in Quick Look took only the bottom-left quarter of its square and left the rest white. It now fills the whole picture.

## New in 1.3.0

1.3 is the Terrain Generator's big step towards Gaea and World Machine: rivers and erosion that cut real valleys, Micro erosion, Rock slide, Glacial valleys, Canyon Lands and Eroded Massif, SatMap colours whose palettes lay real blocks, erosion by regions and Bake for large maps, and a Generator Viewer that stays smooth at 8K, with as many independent viewers as you like. On the World side, Edit ▸ Populate whole map… grows vegetation, ores and villages by biome, Auto paint asks which style to paint the whole map in, real places look natural up close, and larger maps and brushes are an experimental option. The interface is calmer and more precise throughout, and the manual is online in English, French, Spanish, German and Russian.

**Ores of a mod's blocks, a 512-block view distance with a soft edge, a lighter Mac app**

Edit ▸ Ores lays ores of any block, a mod's tin or silver ore as well as the game's: **+ ▸ Ore of any block…** searches the blocks of the game and of the mods and packs Game & mods… has read, finds its deepslate block as the game names its own (or keeps the same block), and lays it in veins like the game's ores, with its own bands, sizes and biomes; the cut, the amounts and the survival check count it, and it is saved with the map (maps without one export exactly as before). Settings ▸ Graphics offers a **View distance** of 512 blocks for slower computers, and with Fog on the land now fades into the haze toward the view distance instead of ending at an edge, in the 3D View and the player's view alike. The macOS download is about 48 MB lighter: Open Image Denoise, the Render side's denoiser, now ships for Apple silicon only; Macs with an Intel chip denoise with the Render side's own filter on the graphics card (or Blender's copy of Open Image Denoise, when Blender is installed).


**A tidier interface, and a survival check that sees the caves' lava**

The Survival check counts the lava (and water) of Caves layers, so a map with lava caves no longer says "No lava for a Nether portal"; its Relief chart shows the heights of dry land only, the share under water said under it instead of one spike at the sea; while it reads, its loader sits level with the title, and its button says Close. Compact mode is the first setting of Settings ▸ Appearance, with a line saying what it does, and View ▸ Compact mode turns it on and off. Every Settings page now has the same height, so the window no longer jumps or cuts a page short; Memory's values line up in a column; World Information shows the map, memory and file in aligned rows; the export dialog's Game and World border boxes are level, with their options at the start; the settings of the generator's nodes and of Edit ▸ Whole map have their names aligned left; buttons on one line share one height (Game & mods, the seed's dice); About closes from the bottom right like every dialog; and buttons read in sentence case (Start recording, Test export…, Copy summary).


**Snow on the high peaks, and travel rings that follow the land**

Auto paint with Follow biome paints the land over the peaks' height as the game's own peaks: snow, with stone only where it is too steep for snow, where it left stone and calcite stripes that read as diorite. Steep rock on the mountains is stone. The Travel range tool's rings can follow the land: turn on Follow the land on a ring on foot, on a horse or in a boat, and it shows how far one really gets in its time, slower uphill, stopped by cliffs, swimming across water, a boat keeping to the water. Each ring is laid out in its own box that fits the panel, and Distances shows distances in feet and miles and speeds in mph as well as in metres and km/h.


**A node editor easier to handle**

Frames fit their nodes as Blender's do: they follow them, grow and shrink as nodes are dragged in and out, move by their title or any empty place inside them, and resize by their edges, which keeps the size given until Shrink is turned on again. Blend takes A, B, C and as many inputs as are connected, each with its own mask and mode, so that one Blend stands for a chain of them; Mix colours, Terrain layers (no longer six layers at most), Merge cave layers and Combine volumes grow the same way, and graphs made before load and compute as they did. The Generator Viewer keeps Relief, the mask's opacity, the resolution and the contour lines at hand on its picture, and opens where it was looking when the map was saved. ⌘+ and ⌘− (Ctrl on Windows and Linux) size the whole interface from anywhere, the graph included, and ⌘0 puts it back; the size is set and kept in Settings ▸ Appearance.


**Smooth coasts from real places, tall worlds imported whole, biomes above the ground**
Relief of a real place no longer draws coasts, lake shores and beaches in square steps: the heights are read between the data's samples with a smooth curve and the coastline is rounded, by a new **Smooth coast** setting (50 % by default, 0 % for the data as it is). Import Minecraft World keeps the build limits of a world taller or deeper than the game's, read from its data packs (folders or zips) or its level.dat, so a world 2032 blocks high comes in whole rather than cut at −64 and 320. The Cave biome tool becomes **Biome by height**: it paints any biome of the Biomes panel, between two heights or **above the ground**, following it, for a forest in the tree tops over a desert; the guide says what follows which biome in the game (leaves and grass where they stand, the sky, fog and rain where the player is).


**WorldPainter import: one terrain a cover, blobs as blobs, and terrain settings**

Making a WorldPainter map's covers of layers the ground's own makes one terrain for each cover, never one for each cover and terrain it lies on: on Jack's Middle-earth map, 58 terrains for 59 covers where it made 807 named "… on …". Where two covers of layers were laid on the same blocks, the last laid makes the ground and neither is left beside it ("Mixed Upland Layers" no longer stays next to the terrain it made). Leaves, branches and wood laid as slabs or layers (an undergrowth's fallen cypress leaves) stay a cover rather than becoming full blocks sticking out of the ground. The ground made from covers is smoothed with half slabs on blocks that have no layers, so steep slopes of such blocks are far less stepped (on Jack's map, whole blocks on steep slopes went from 14 % to 3 %). WorldPainter's blob terrains import as blobs of WorldPainter's size, not as noise. Right-click any terrain in the Terrain panel ▸ Settings… (or double-click it) to edit it as WorldPainter's Custom Material dialog: name, map colour, Noise, Blobs (size, variation, roughness) or Layers (repeat, X and Z angles), its blocks with their counts, and a live preview. Custom annotation layers can be sorted by dragging them in their palette, or with Move up and Move down. A WorldPainter file cut short, as a download that stopped, now opens with what could be read, the import report saying what is missing.


**The whole map on the horizon: levels of detail in the 3D views**

Loading around the view (Settings ▸ Graphics ▸ Load), the 3D View and the player's view no longer stop at the view distance: they build every block within it and the rest of the map in rings of coarser detail out to its edge, a column every 2, 4, 8 up to 64 blocks as the distance doubles, as the Distant Horizons mod does in the game. Each ring costs about what the one inside it does, so a map of 108,000 tiles stands whole in some 12 seconds where it took a minute and more to load whole. What is built stays as you fly: a tile is made finer when the camera comes near and is never made coarser again, so nothing pops back, and it is built again only when the map changes there. With Fog on, the land past the view distance fades a little into the haze instead of ending. Every block near the camera is built first, nearest first, with nothing coarser shown in its place before; the rings come after. The Diorama shows every tile of the map beyond what it builds as a small image of its columns. The Render is unchanged: it renders the map as it is, within the view distance, and nothing coarser.


**Paint on the map reaches what was sculpted in 3D**

Matter you raised or pushed out in 3D Sculpt keeps the terrain it was made of, and painting the terrain on the 2D map used to leave it so: a shore raised out of sand stayed sand under the grass painted over it, in patches the brush seemed unable to reach. Paint terrain, the Gradient brush and Auto paint on the map now repaint the sculpted matter of the columns they paint, heeding the brush's filter and the selection, one step to undo, as painting in 3D already did. Patches left by an earlier stroke take the paint when painted again.


**Larger maps and brushes, as an experiment**
New maps may now be wider than 65,536 blocks: turn on **Settings ▸ Experimental ▸ Larger maps** and the home screen takes sizes up to 262,144 blocks a side. Under the size, it says how much memory the map will take (about 12 KB for every 128 × 128 blocks, so about 12 GB at 131,072 a side), in red when that is more than the computer can spare. Such maps open, save and export as any other, but take minutes to make and the editor is slower over them: making them fast comes later. Without the setting nothing changes. **Settings ▸ Experimental ▸ Larger brushes** does the same for brushes: up to 10,000 blocks in radius rather than 4,096, and Raise / Lower up to 2,000 blocks a second rather than 120. A brush that large changes hundreds of millions of blocks at each move, about a third of a second each and 1.7 GB of memory over a stroke, so it follows the pointer slowly.


**⌘+ and ⌘− size the interface on every keyboard, and − and + size the brush evenly**

⌘= works as ⌘+ (on a QWERTY keyboard + is Shift and =), with or without Shift, as do the keypad's + and −. On a Mac, ⌃ with +, − and 0 sizes the interface too, with Massif's keys and with WorldPainter's, where ⌘ keeps zooming the map: on a PC keyboard whose Ctrl acts as ⌘, that is its Windows key. − and + now size the brush by the same steps either way, a tenth at a time, and a block at a time with Shift for both (Shift + = used to grow it by a tenth while Shift + − took off a block); a step down undoes a step up at every size, up to Larger brushes' limit too, and the wheel takes the same steps.


**Gullies, scree and glacial troughs in the Terrain Generator**

Three new nodes finish an eroded relief the way Gaea's erosion does. Micro erosion cuts dense rills and gullies down every slope, joining as they go, their debris at the slopes' feet. Rock slide leaves steep faces bare and sharp, wears them back down their chutes and piles the rock below into aprons and cones of scree, with Scree and Rock masks to colour them. Glacial valleys turns the V valleys rivers cut into U troughs with broad floors, cut-off spurs and hanging side valleys, in a second or two instead of simulating the ice. The new Eroded Massif composite chains them after three mountains and Erosion into a worn massif of sharp crests and branching valleys, made whole at 2048 × 2048 blocks in about five seconds; the Alpine Range composite uses them too (maps made before keep the earlier version).


**SatMap: Gaea-like colours for the Terrain Generator**

The new SatMap node colours a relief as satellite pictures of mountains do, in one node: grass or soil on gentle slopes, rock on steep ones, snow on the summits, darker in hollows and along the gullies an Erosion node's Flow carves, sediment colours on its deposits, lighter on the crests. Ten palettes after real ranges (Alpine, Olive ridge, Ochre, Desert, Badlands, Highlands, Tundra, Volcanic, Stone, Tropical), or Custom with gradients of your own. Connect it to the Map Output's Albedo: the Generator Viewer shows it lit, and Apply paints the blocks nearest to its colours; its Rock mask feeds Terrain layers. It colours a 2048 × 2048 map in about 150 ms. The Generator Viewer's 3D view keeps the colour a graph gives its cliffs, so brown or red rock stays brown or red.


**Auto paint over the whole map asks the style**

Edit ▸ Auto paint: whole map… opens a small dialog that asks which style to paint the whole map in: Follow biome, Massif's styles from Temperate forest to Swamp, your own presets and Custom, set to the one the Auto paint tool has, with a line on what the style chosen paints. Paint paints the whole map in it as before, in the background and in one step to undo, and the Auto paint tool takes that style too, so that the brush goes on in it.


**The interface's size shows as its keys change it, and held keys stop cleanly at their limits**

⌘+, ⌘− and ⌘0 (⌃ too on a Mac) now show the size they set at the window's top right, "Interface size 110 %", with 100 % marked as the default; it fades out a moment and a half after the last press, or simply goes with Reduce motion on. Holding ⌘− or ⌘+ used to show the interface a step past its smallest or largest size for a frame before it jumped back: it now stops at 50 % and 300 % without a flicker. The graph's zoom, the map's zoom and the brush's size stay at their limits the same way while their keys are held.


**Progress bars of dots**

Progress bars look like the loader now: two rows of small dots that fill from the left in the accent colour, the few at the edge twinkling, with the share done written beside them rather than inside. When the end is not known, as a script starting, a soft wave runs along the dots. Every bar of the app has the new look: work over the whole map, Apply in the Terrain Generator, the survival check, renders, schematic export, scripts and the share pictures. With Reduce motion on they are a plain still fill.


**Winding valleys and a clearer massif**

Erosion has a version 3 whose large valleys wind and branch as rivers do, rather than running in straight lines along the simulation's coarse grid, for about a fifth more time; graphs made before keep the version they had. The Eroded Massif composite now reads as one massif: a main summit with its ridges, a few large valleys cut between them, then spurs, side valleys, glacial troughs, gullies and scree. Glacial valleys keep their floors broad and even instead of leaving the river's V at the bottom of each trough.


**SatMap follows every gully, and the Generator Viewer is sharp at its resolution**

SatMap takes a Rock slide's Scree and Rock (pale scree, bare faces), marks the finest rills and ribs a block or two across (Detail), and gives the rock beds and a fine grain and the colours warmer and cooler patches (Tones); its Ochre palette is the khaki ground and brown rock of dry ranges. When the Generator Viewer's Resolution is finer than the graph's Simulation resolution, erosion and the other simulations now run at the viewer's, up to the terrain's size, instead of being made coarser and stretched: the relief no longer looks smeared.


**Glacial troughs with uneven floors**

Glacial valleys no longer leave troughs as smooth as plastic: their floors keep the relief's bumps, carry low hummocks of moraine and give way to their walls over a broad, rounded shoulder, so Micro erosion and Rock slide texture them like the rest of the mountain.


**Canyon Lands: canyons cut by water**

A new Canyon Lands composite cuts a high plateau into canyons the way rivers do: winding gorges with side canyons reaching into flat tables, walls stepped by hard beds of rock over softer benches, and scree at the cliffs' feet, along a course you draw or as a network. Its Canyons, Talus, Scree and Rock masks are ready to colour. Next to a real landform (the Grand Canyon) it measures four times closer than the Canyon node alone.


**Large brushes keep the map fluid and lose none of their strength**
A brush whose work takes longer than a frame, as the larger brushes of Settings ▸ Experimental do, is now applied every few frames rather than at each, for all the time held since: the map stays fluid in between and the stroke raises, smooths, flattens or paints as much in a second as a small brush would. Before, a frame slower than a tenth of a second counted for a tenth only, so a 10,000-block Raise on a 20,480-block map gave half its height; it now gives it all, with nine frames in ten free. The same holds at any frame rate: a stroke does as much at 5 frames a second as at 60. Thanks to Deveris for the idea.


**The map's crosshair marks the middle of the map.** The crosshair chosen in Settings ▸ Appearance is drawn on the 2D map at the middle of the map itself (the middle of its extent, the origin on a map made around it), fixed to the map: it moves with the map when you pan or zoom, rather than staying at the middle of the window, and it is hidden while the middle of the map is out of the view.


**Faster covers to ground, and blobs as fine as WorldPainter's**

Making a WorldPainter map's covers of layers the ground's own works on all your processor's cores: on Jack's whole Middle-earth map (108,784 tiles, 410 million columns) it takes 21 seconds instead of 5 minutes. WorldPainter's blob terrains come in at the size WorldPainter really lays them, measured against WorldPainter's own code, a little finer than before.


**Canyon Lands with one main canyon**

Canyon Lands now cuts one main canyon along a course you can redraw, deep and wide in a broad basin, its side canyons narrowing and shallowing up into the plateau on either side, instead of a maze of equal channels. Every slope carries the erosion's rills, and Erosion no longer piles sediment into spikes where its rivers leave under the base level.


**Populate whole map, in the editor**

**Edit ▸ Populate whole map…** decorates the map as the game would — trees of each biome's species, grass, flowers, ferns, mushrooms, cacti, snow, seagrass, kelp, coral, sugar cane on the banks, the game's ores and, if you tick them, villages — but laid by Massif rather than left to Minecraft at export: everything it adds is an ordinary layer or structure you can see, repaint, erase, move or draw again. Each family has a switch and a density, it follows each column's biome, height, slope and water, works over the whole map or the selection, keeps what you painted unless Replace is on, takes a seed with its dice, shows a preview of what each family will add, and runs in the background as one step to undo. It is the answer to WorldPainter's Populate.


**Real places look natural up close**

Maps made from a real place no longer show the elevation data's grid up close. The heights were read straight-lined between the data's pixels, which left lattices of lone blocks a pixel apart over curved ground; they are now read with a smooth cubic. A slight grain, a third of a block at most and none near the water, makes the steps of even slopes wander as real ground does instead of climbing in even diagonal squares. And the automatic paint of a real place dithers its slope and height thresholds column by column, so the border between two terrains (coarse dirt and terracotta, grass and stone) is ragged patches rather than a line along the block steps.


**Erosion at full detail on large maps, and Bake**

On maps larger than the simulation resolution, Erosion, Micro erosion and Rock slide now refine their result where the map is made at full detail, region by region, blended so that no seam shows: a 16k map's valleys, gullies and scree keep their finest detail instead of being enlarged from a coarser run. Right-click a node ▸ Bake to make its result once and keep it in a file beside the map: a Baked node then stands in for it, giving the very same relief on every machine without computing it again.


**A tidier Generator Viewer**

The viewer's settings are each in one place: Relief, Mask and the resolution on the picture, the sun's height on its badge (click it), and the background (dark or sky) in the bar at the picture's foot, whose commands are now icons named on hover. The View popover, which repeated them, is gone, and Clay is one button, pressed to see the relief alone in one colour.


**Number fields and lists that are easier to edit**

The value of a slider now has a column of its own, and the track stops well short of it, so the thumb never touches the number, shown or being typed, at any panel width or interface size. Typing a number is freer: nothing is checked until Enter, Tab or a click elsewhere, when it is kept within range; Escape drops it; a comma works as the decimal point (12,5) and little sums are worked out (2*64). ⌘A or a double-click selects the whole number. On a Mac, Ctrl A, C, V, X and Z now select, copy, paste, cut and undo in any text field and in the MassifScript editor, as ⌘ does, and Edit ▸ Undo, Redo and Select All act on the text while you type instead of on the map. Entries of lists (points of a node, ores' bands, blocks, plants, rings, tree sizes…) are removed with a clear bin button that lights up red under the pointer, instead of a small ×.


**The Terrain Generator's messages at the bottom right**

What the Generator's commands say, such as the Script's Copy for AI, the graph made from a script, a height map saved or a node baked, now shows at the window's bottom right like the app's other messages, instead of over the middle of the graph; errors stay there until they are closed.


**Apply keeps the shape of maps longer than wide, and a showcase graph**: a terrain graph left at the map's own size covers a square as wide as the map's longer side; Apply now makes and writes only the part over the map, so a map of 2048 × 12288 blocks stays that size instead of growing into a square of 12288, its 24 windows made rather than 144. A new example graph, Showcase A–Z (in the examples beside the other graphs), makes such a strip as a journey through every kind of landscape: a sand sea, buttes and canyon country, a coast and an open sea with islands, green hills with rivers, an alpine range with glacial valleys, then taiga and a volcano, each blending into the next, its nodes gathered in a frame per zone.


**Colour palettes lay real blocks, in areas rather than a speckle**

SatMap's palettes now carry Minecraft blocks for each zone, and its new Terrain output lays them: Badlands gives red sand on the gentle ground and thin beds of orange, red, yellow, white and brown terracotta across the faces, Alpine grass, stone, gravel scree and snow, Desert sand and sandstone, and so on; the palettes and their colours are as they were. A graph that only connects SatMap's Colour to the Map Output's Albedo gets these blocks on Apply, no longer the block nearest to each column's colour, which scattered terracotta, sand and dark blocks one by one; terracotta and red sand also suggest the Badlands biome where the biome is left automatic. Other colourings still become the nearest blocks, but in patches with organic edges, without lone blocks. The Generator Viewer's Map view shows the blocks Apply will lay, colour nodes say in a line that their colours are the preview's, and Terrain layers find the world's terrains in a graph without a Map node (they all became the first terrain before).


**Progress bars that keep moving**

Progress bars no longer sit still and then jump. Apply in the Terrain Generator says how far it is all along, its heavy first part (erosion and the other simulations) included, where it used to stay at 0 % and then leap by quarters. Replace terrain counts the reading of the map, and a relief change no longer jumps to three quarters at once. Between two figures the bar glides on slowly and glints, never going back, and once a tenth is done the dialog says about how long is left. With Reduce motion on, the bar shows the figures themselves, without gliding.


**A smooth Generator Viewer at high resolutions**

The Generator Viewer turns smoothly at 8K: a new relief appears in a fifth of a second instead of five seconds with the interface frozen, and each frame takes about 30 ms instead of 140 ms, while the light keeps every sample's detail. Moving nodes, framing them, renaming them or anything else that only changes the graph's layout no longer makes the viewer and the thumbnails compute again, and the viewer's resolution stays as it was set.


**Cleaner corners, padding and buttons**

Corners inside corners now follow each other: a card in a dialog, a well in a popover, the buttons in a card and the Generator Viewer's picture in its card are rounded less than what holds them, by the gap between them. The buttons on one line are all the same height, the segmented controls (2D | 3D, the sizes of a new map) included, and the copy in "Restore unsaved changes?" has room around its name. Clay, in the Generator Viewer, looks like a button not pressed while it is off and clearly chosen while it is on, and the viewer's bar keeps the same gap between its commands and from the panel's edge. The node search (drag a wire into the graph, or Shift+A) is as tall as a dozen rows, opens above the pointer where there is more room there and keeps the row chosen with the arrow keys in view. Node Properties has a **Reset to defaults** icon that puts every setting of the node back as it was, in one step you can undo.


**Saving zones works again**

Paint terrain's save button for your own zones opened a small menu that closed as soon as you clicked into its name field, so zones could not be saved. The menu now stays open while you type, its field is ready to type into as it opens, Enter saves and Escape leaves. The same goes for the noise pattern's save menu and for the menus holding a search or a setting (adding a block, picking a slab or a band's terrain, the contour lines' settings): clicking into their field no longer closes them.


**Independent Generator Viewers**

Two Generator Viewers open side by side no longer show the same thing. Each has its own camera, 2D or 3D, Clay, relief, mask, resolution, sun, clouds and sea, kept in the map for each panel, and a new viewer starts as a copy of the one shown. The pin before **Viewing** keeps a viewer on its node whatever is selected, for example the Map Output in one and an erosion in the other, and the link icon makes two viewers turn and zoom together for comparisons. The nodes are computed once for all viewers, and a map saved before opens with its one viewer as it was.


**Clearer seas in the Render, no Nether blocks in the canyon**

The Render side's realistic water no longer shows as a pale veil over a map's sea, ending in a straight line where the sea around the map begins: the light under the surface now goes through the water's whole depth, deep water turns blue-green and shallows show their floor as they should, and the sea around the map takes the same colour as the map's own deep water, so the two meet without a seam. Applying a graph whose colours become blocks no longer lays Netherrack, Soul Sand or End Stone when the game's blocks are not installed: the blocks nearest to the colours are taken from the chosen block set, as they are with the game installed.


**No more water hanging in the air at lakes**

Rivers and lakes from the Terrain Generator no longer leave water standing in the air when a map is written: at a lake's rim or where the finer ground dips below it, the water now settles down to the ground instead of hanging over it in a wall.


**No more blue veil when zooming out**

The Generator Viewer's 3D view keeps the terrain clear as you zoom out: the haze now belongs to the land itself, so a relief seen from afar no longer turns flat and bluish.

## New in 1.2.5

**The Render view no longer falls apart when the camera turns**

Turning or moving the camera on the Render side no longer throws the scene away and builds it again in pieces floating over the sea: a map within the view distance is loaded whole once and stays, and on a larger map the part around where the camera went is built in the background while the land already there stays shown, taking its place once whole.


**Windows: Massif starts on a fresh Windows**

Massif no longer needs the Visual C++ Redistributable, which a freshly installed Windows does not have: on such a computer Massif could fail to open without a word. The app, massif-cli and the Explorer thumbnails now carry the C runtime inside them, and the few runtime files the denoiser needs come in the zip beside it. A crash before the window appears (in a graphics driver, say) is now said in a message box, with where the start's log is, instead of ending in silence.


**Brush height limits keep their numbers.** In Brush Settings, turning "At or above" or "At or below" off and on again brings back the height you typed, instead of resetting it to the sea level or 24 blocks above it.


**The Render view's left drag grabs the land, and Space flies up**

In the Render Viewport, a left drag grabs the land and moves the camera over it, as a map is dragged: the point under the pointer stays under it, whatever else is going on (walking with W A S D, the camera unlocked from the view, after a double-click or after looking around with the right button). The middle button, or Alt with the left, turns about the point under the pointer; Shift with them slides across the view; the right button looks around; the wheel comes toward the pointer, even while a walk key is held (it sets the walking speed only with the right button held). Moving the camera by hand stops a camera path playing, which used to take it straight back. Space goes up and C down, as flying in the game, beside E and Q; while a Timeline is shown, Space keeps playing and pausing. A key pressed with ⌘ (a shortcut such as ⌘S) no longer keeps the camera walking after it is let go.


**The Diorama no longer stands still, and Settings ▸ Keyboard is shorter**

The Diorama could stop drawing the map and stay on its old image, after Apply to map from the Terrain Generator or with a second Diorama, the 3D View or the Render side open: the scenes of these views were built in the same threads, and one of them could wait behind another's for good. Each now waits for its tiles outside those threads, and the Diorama draws the new land once Apply is done. Settings ▸ Keyboard lists the shortcuts in groups that fold, the tools grouped as in the Tools panel (Sculpt terrain, Paint, Select, Decor…), in as many columns as the window has room for; each group says how many of its actions have keys, **With keys only** hides the others, the search also finds a group by its name, and keys two actions share are in red, the other action named under the pointer.


**Massif starts on Windows PCs with an AMD card whose OpenGL driver crashed it.** On Windows Massif now draws with Direct3D 12 or Vulkan without looking at OpenGL first: AMD's OpenGL driver could crash Massif before its window opened. OpenGL can still be asked for with WGPU_BACKEND=gl.

## New in 1.2.4

Version 1.2.3 was tagged but never published (its Linux and Windows builds stopped while packaging); 1.2.4 is that release, with the packaging fixed.

**Render side: Blender's denoiser, smooth edges, quiet woods**

With Intel's Open Image Denoise (the denoiser of Blender's Cycles), the Render side denoises with it as the samples settle and denoises the images it saves: one sample through it is already nearer the finished image than four raw ones. The image is anti-aliased as Cycles filters its pixels, the textures are averaged where they are smaller than a pixel, and far leaves and glass add up to how solid they are, so that woods seen from afar settle smooth instead of flickering in a pattern of pixels.

**Open Image Denoise comes with Massif**

Massif's builds for macOS, Windows and Linux now carry Intel's Open Image Denoise 2.5.1, the denoiser Blender's Cycles uses, so the Render side denoises with it everywhere; its licence (Apache-2.0) and third-party notices are in the app's folder. Where it cannot load, the Render side keeps its own denoiser on the graphics card.

**A calmer Render side: denoised while moving, lighter, looks that hold**

While the view moves, the Render side draws at half the resolution and denoises every frame, so it never shows raw grain; on a Retina screen it draws a pixel a point, as Blender does by default, a quarter of the work, and it sends the graphics card one sample at a time and none while Massif is in the background, so the rest of the app no longer lags. A sky Look now sets everything it owns, the Night and the Blue hour exposed so they can be seen, and moves the camera path's keyframes to its hour instead of being undone by them; touching a setting afterwards shows Custom. Fog is set by how far one sees through it (40 to 4000 blocks), so it can no longer wash the whole image out white, and the Timeline's frames a second stay between 12 and 60.

**The Render side denoises, and shows edits made elsewhere**

The Render side's image no longer starts as black grain: Denoise, on at first in Render Output, smooths the noise of the first samples away while they add up, the textures and the edges of the blocks kept sharp, and fades as the image settles (one sample denoised is about as clean as four raw ones, seven as sixteen). Saving an image can denoise it too. A new Clamp indirect setting cuts down the rare bright specks of a bounce, so that the image settles sooner, and a sample gone wrong no longer leaves a black pixel until the view moves. Coming back to the Render side after the map was edited, or after it had to build its scene anew, the view shows the new image: it could stay frozen on the old one, whatever the camera did. A map grown on the World side is built again whole.

**Color Management as in Blender**

Render Output has Blender's Color Management: the View Transform (Standard, Khronos PBR Neutral, AgX by default, Filmic, Filmic Log, False Color, Raw), its Look (AgX's None, Punchy, Greyscale and contrasts from Very High to Very Low; Filmic's contrasts), the Exposure in stops and the Gamma. AgX and Filmic keep shadows soft and let bright colours whiten instead of burning to a hue; the stills, the videos and the denoised view all go through the same transform.

**Render the Timeline as a video**

Render Output has an Animation to save section: Render animation… draws the Timeline's camera path frame by frame, each frame denoised like a still, and saves it as an MP4 video (on macOS, through the system's own encoder) or as numbered PNG images, with the frames done, the time left and Cancel; PNG images asked again into the same folder go on from where they stopped. The Timeline also answers Blender's keys: Space plays, I or K keeps a keyframe, Alt+I removes it, the arrows step a frame or jump between keyframes, Shift with them goes to the start or the end, and Home frames the whole map.

**Walk through the Render view**

The Render Viewport walks as Blender's walk navigation does: hold the right button to look around from where the camera stands, W A S D to move where you look, Q and E to go down and up, Shift to go faster, and the wheel, while walking, to set the speed. The image stays denoised at reduced resolution while you move. Sliding the view moved to the middle button.

**The Render view moves as Blender's**

Dragging turns about the point under the pointer, Shift-drag slides it with the pointer, and the wheel comes closer to the point under the pointer, every speed by the distance to what is there, so that two blocks over the grass and two kilometres over the map are both easy to reach; double-click comes in close on a point, the numeric pad gives the front, side and top views, and W A S D go by their places on the keyboard. The Camera panel gives the eye's location in numbers, and Lock Camera to View with Align Camera to View keep the camera of stills, keyframes and the video apart from the view, as in Blender.

**Keyed settings and Blender's sections on the Render side**

The sun, the sky, the haze, the fog, the clouds, the hour, the exposure and the lens can be keyed over the Timeline as in Blender: click the diamond beside a setting, or press I over it, to keep its value at the playhead, Alt+I to take the key away; settings ease from key to key and the video draws them. The Render panels are arranged in Blender's sections (Sampling, Light Paths, Color Management, Grass, Output), each folded by a click on its title, with a Viewport samples setting where the view stops.

**Mist in the valleys**

The Render side's fog and mist now lie on the floor of the map's own valleys, measured from the scene, instead of a fixed height over the sea, so they look right on any map; Foggy morning is a thinner layer with clear air above, and a new Valley mist look lays a bright mist in the low ground at sunrise.

**Blades of grass on the Render side**

Render Output has a Grass setting: the game's Blocks, or Blades, a field of thin blades of grass over every grass block in the place of the short and tall grass and the ferns, each its own height and lean, in tufts, darker at the foot and lighter and yellower toward the tip, in the grass's own colours, shading each other and taking the sun's shadows, the flowers left as they are. Density and Height set how many blades a block and how tall. Far off the field thins out to the grass blocks under it. Blades take some twice as long to draw at the grass's height.

**More realistic blades of grass**

The Render side's Blades of grass look like a meadow: thinner and many more of them, each bent along a curve to a fine tip and rounded, darker and cooler at the foot and lighter and yellower toward the tip, a few dry ones among them, combed as by the wind and taller in patches, the sun shining through them from behind and the ground between them in the grass's shade rather than its pixels. Tall grass and large ferns become taller blades. The Grass setting now comes first in Render Output.

**A minimap in the Render view**

A map button at the top right of the Render view shows the whole map small in a corner, with the camera and what it sees and the Timeline's camera path, so you always know where you are; click on it to put the camera over that place, its height and direction kept, or drag to slide it. The choice is remembered.

**OpenEXR height maps and renders**

Massif reads and writes OpenEXR, the float image format of Gaea, World Machine, Houdini and Blender. A height map in EXR (half or 32-bit floats, its `Y` channel or the brightness of its colours) can make a new map, be painted with Edit ▸ Import mask… or feed the Terrain Generator's Heightmap and Image nodes, at full precision: the file's lowest and highest values are shown and black and white start at those heights, so heights in blocks come back where they were. File ▸ Export Height Map… and the Generator Viewer's Height map: Save… offer OpenEXR beside the 16-bit PNG, with each column's height in blocks. On the Render side, Save image… can write an OpenEXR of the light as traced, linear and before the view transform, brighter than white where the sun is, with depth, normals and albedo as layers of the same file for compositing.

**Shaders in the 3D View**

A Shaders button (the sun) in the 3D View's header gives the view the look of a Minecraft shader pack, without loading one: the sun casts shadows, the hills' over the whole map and the trees' and buildings' on the ground around them, blocks are shaded where others close in on them, the sunlight is warmer and the shade a little bluer, and the colours go through the Render side's AgX. It is off at first and stays as you leave it.

**Several Dioramas at once**

The Diorama can be open in several areas at once, as the 3D View can: each has its own place, zoom, turn and Surface or Caves, and the layout keeps what each shows, so you can watch the surface and the caves side by side.

**Apply to map twice as fast, and the Diorama follows it**

The Terrain Generator's Apply to map takes about half the time it did: a volcanic archipelago written over a map of 8192 × 8192 blocks went from 17.7 s to 7.5 s, of 4096 × 4096 from 6.4 s to 4.0 s, with the very same map as a result. The Archipelago node no longer works out the coast of islands too far away to matter, the Volcano node its relief away from the volcanoes, and the blocks the graph's colours pick are found in parallel. The Diorama, open while a graph is applied that makes the map another size, showed the old map's squares, some of them with the new map in them: it now draws the new map whole.

**Measure the map, and a tidier Info panel**

A Measure tool, in the Navigate row of the Tools panel, measures the map as a block is a metre. Drag a line, or click a path of points, and it tells the distance on the map and along the ground, the heights at its ends, the mean and steepest slopes in percent and degrees, with the profile of the land under it; point at the profile and the map marks the spot. Switch to Area and drag or click around a part of the map: its area in m² or km², its perimeter, its lowest, highest and mean heights, the blocks over and under its lowest ground, the sea level or a height you choose (what levelling it would take), the share under water, and the share of each terrain, biome and layer that covers it. It works in the 3D views too, Esc or a right-click clears it, and Keep on screen leaves it shown with the other tools; measures are never saved in the map. The Info panel is laid out anew in Position (now with the chunk and region file), Ground, Layers here and Measure, which shows the results of the measure.

**Travel times and the Travel range tool**

The Measure tool's label now says what its numbers are, "21.06 km · ↓54 blocks · slope 10 %", and tells how long the line takes to travel in Minecraft: point at the label, or look in the Info panel, for the time walking, sprinting, sprint-jumping, on a fast horse, by boat on water or ice, by minecart and with an elytra and rockets, in Minecraft days too once past one (a day is 20 minutes). A new Travel range tool, in the Navigate row, draws rings around the pointer on the map and on the land in the 3D views: how far players get in a time, each ring a time in minutes or Minecraft days and a way of going, set in Tool Settings (one and two days on foot at first). The rings are straight and flat, the farthest one gets; a click pins them, Esc lets them go.

**A Spawn point tool, as WorldPainter's**

The spawn point is now a point on the map rather than numbers in File ▸ World Information alone. The new **Spawn point** tool, in the Navigate group of the Tools panel, puts it on the ground where you click, on the 2D map or in a 3D view, as one step to undo; a pin marks it on the map and in the 3D views, and dragging the pin on the map moves it. With Pan or the Spawn point tool in hand, a right-click on the map offers **Set spawn here**. World Information still shows and sets its numbers.

**Auto paint styles, and Auto biome keeps deserts**

Auto paint has a Style at the top of its Tool Settings: Follow biome, as before, or Temperate forest, Jungle, Mountain, Desert, Badlands, Taiga, Snowy, Savanna, Coast and Swamp, which paint the land by its shape (shore, ground, hills, mountains, peaks, cliffs, under water) whatever its biomes, so that a desert can be painted as a jungle. Custom sets each part's terrain, Save as preset keeps it under a name of yours, Delete takes it out. Auto biome no longer turns a desert into plains: a column keeps the biome it has when its ground agrees with it (a desert on sand, as the Terrain Generator's climate paints it, badlands on red sand, a savanna, taiga or jungle on grass, snowy biomes on snow), and a map mostly of sand is a desert rather than plains. Its Tool Settings list what the preview's colours stand for: each biome the rules give, with the kinds of land that get it, and the hatching.

**Sort terrains by dragging, and choose their map colour**

In the Terrain panel, drag a terrain onto another to put it before or after it, as the Layers panel's layers: an accent line shows where it goes, it can land in another category that way, and each move is one step to undo. Right-click a terrain ▸ Map colour to choose the colour it is drawn in on the 2D map and in its swatches; Auto gives it back its own colour, from its blocks. Both are saved with the map, and neither changes the export.

**Massif says why part of a stroke shows no change**

When a brush stroke leaves part of the map looking as it was, a word at the foot of the window says how much of the stroke, and why: a ground cover of blocks lies over the terrain painted (as a WorldPainter map's custom ground covers of sand or gravel do, the terrain being painted under them), a level stands over the one painted, a layer is locked, the brush's filter leaves those columns, or the layer painted is hidden on the map. The Info panel says the same of the column under the cursor for the tool in hand.

**Smoothing a coast no longer raises the water**

Smoothing, lowering or flattening the land by the sea could leave patches of water above the sea level (at 65 by a sea at 63, with straight, blocky edges), most of all on maps from WorldPainter. Land lowered under the sea's level now holds the sea's water, never higher, and the water beside it fills it as before; lakes made with Flood keep their own level.

**The Generator Graph takes Blender's keys, and the Volcano loses its line.** Over the graph, the node editor's keys of Blender work as there, Ctrl as ⌘ on a Mac: Shift A adds a node at the pointer, Tab opens the composite selected and leaves it, ⌘A, Alt A and ⌘I select all, none or the others, B draws a box from the next press, L and Shift L add what feeds the selection or what it feeds, G moves the selection with the pointer and Shift D duplicates and moves (a click puts down, Esc puts back), ⌘X removes the selected nodes and wires what they fed from what fed them, M bypasses (it was B), H folds, ⌘G and ⌘⇧G (or ⌘⌥G) make and undo a composite, ⌘J frames, F shows the whole graph and the numpad's dot the selected nodes. The nodes' menus name their keys, and the help lists them all. The Volcano node no longer draws a straight line west of each volcano, where its gullies did not meet as they went round; its gullies fall in other places than before.

**A clearer Generator Viewer bar.** What you see and what is done to the map are apart now. The sliders beside 2D/3D and Clay/Colours open the View options, which never touch the map: relief, contour lines, mask opacity, sun height, background, and the resolution, now buttons from Auto to 8K, so that choosing one no longer closes the options. On the right, after a line, Live, Apply to map, and the arrow beside it with Keep the map's ground (formerly Apply over the map) and Height map Save…, each saying what it does to the map. Whether node thumbnails are in clay or in colours is a setting of the graph now, Node thumbnails, in Node Properties with no node selected.

**Mixed covers stay one terrain, mixes show mixed in 3D, steep slopes smoothed**

Making a WorldPainter map's covers of layers the ground's own (on import, or Edit ▸ Covers of Layers to Ground…) no longer splits a cover of several blocks into a terrain a block ("Mixed Upland Layer", "Mixed Upland Layer 2"… each of one block): it makes one terrain of the cover's blocks, mixed in its weights, over the terrain it lies on, and one more named "… on …" for each other terrain it covers; where the terrain's top already has all the cover's blocks it stays as it is. The 3D View draws the smoothed layers and slabs of a terrain of several blocks in the block each column has, as the export writes them: a mix such as WorldPainter's custom terrains no longer looks all of its first block with the others only along the steps. Smooth terrain fills the foot of steep slopes too, where the land beside is two blocks or more higher, with half a block of layers or a stair as at a step of one block (vertical slabs, where allowed, still stand against cliffs); gentle slopes are as before.

**Names of your exports**

Settings ▸ Export has a File names template for everything you export: worlds, schematics, height maps, render images and animations, and Share Image pictures. Build it from `{name}`, `{kind}`, `{date}`, `{time}`, `{timestamp}`, `{counter}`, `{size}` and `{version}`, or pick a ready one; the date can be ISO (2026-11-27), European or US and the time 24 h or 12 h, and a preview shows the name it makes. Characters Windows or macOS refuse are replaced, and the save dialog opens in the folder of your last export with a name that is free there, adding -2, -3 rather than offering to overwrite a file.

**Compact mode**

Settings ▸ Appearance ▸ Compact mode puts the top of the window on a single row, for small screens: New, Open, Save and Export, then the sides and the workspaces, then the map's title as a menu (World Information, Save Point, Versions, Save As) and Versions on the right. The favourite tools stay in the Tools panel and Undo and Redo in the Edit menu, the workspaces scroll sideways in a narrow window, and the panels sit closer together. In both modes the top bars lose the lines that doubled the edge under them.

**Show in Explorer opens the right folder on Windows**

After an export or a save, the message's button now opens the world's folder in Explorer with the world selected, where it left Explorer at This PC when the path came with forward slashes (as launchers such as CurseForge or Prism write them) or with Windows' long-path prefix. A path deleted since shows the nearest folder still there. The button says Show in Explorer on Windows and Show in folder on Linux, and Massif's brushes folder opens the same way.

## New in 1.2.2

**Erosion, rebuilt: real valleys in a fraction of a second**

The Terrain Generator's **Erosion** is new (Stream erosion's second version): rivers cut valleys that branch up every slope with sharp ridges between them, the slopes creep and slide, and what the water carries fills the valley floors and spreads into fans, worked out coarse to fine over the whole terrain so that Apply window by window leaves no seams. Its settings are Gaea's: Duration, Downcutting, Erosion scale, Sediment removal, Rock softness and Base level, with Flow, Wear, Deposition and Sediment masks for colours and layers. It is about a hundred times quicker than Stream erosion (0.66 s instead of 83 s for a simulation of 2048²), and on the relief bench its valleys come twice as close to Monte Perdido's and the Grand Canyon's. The Alpine Range composite uses it. Graphs made before keep Stream erosion and their results; in MassifScript a call now makes the latest version of a node, an older one being written `Erosion@1(…)` or `Transform@1(…)`.

**One terrain generator: the classic graph is converted**

The Terrain Generator is now Massif's only generator: the classic graph, with its Classic graph, Graph Viewport, Classic properties and Render Settings panels and its Graph and Render workspaces, is gone. A map made with it opens with its graph converted into the Terrain Generator's, node by node, with the same settings, links and places: what ran 1.2's own code (the classic Erosion, rivers, lakes, the sea, floating islands, overhangs, tectonic plates, Auto colour) and plain arithmetic (Constant, Levels, Clamp, Combine…) make the same terrain, and the nodes built on noise keep their shape and settings with the Terrain Generator's noises, so their relief is close rather than the same. A map that has a Terrain Generator graph of its own keeps it to drive the map, the converted nodes waiting below it, unwired, in a frame titled From the classic graph; a notice says once how many nodes were converted and which are close. A new map made from a template, and the samples of the home screen, get their template as a Terrain Generator graph, applied at once. Saved layouts that showed the classic panels open with the generator's in their place.

**The Generator Viewer takes over from the Graph Viewport**

The Generator Viewer opens in 3D under the sky, as the classic graph's viewport did, and shows a graph's whole result there: the water of its rivers and lakes and its layers of rock over the ground, such as floating islands and overhangs. A map made from a template, or a sample, is seen as its template is best seen, with its own sun, clouds, haze and sea. The viewer is taller in the Generator workspace. Its settings menu gains Apply over the map, where what the graph digs and raises goes into levels of their own and the map's ground stays as it was, and Height map: Save…, which saves the terrain as a 16-bit PNG height map without writing it into the map.

**Mountain, Transform and a Combine with as many inputs as you connect**

The Terrain Generator gains light pieces to build a landscape from, as in Gaea. **Mountain** makes one mountain from six settings (Scale, Height, Style, Bulk, Reduce details, Seed), at about half the cost of Alpine mountains. **Transform** now moves, turns, scales, stretches and deforms a relief at full detail instead of at the simulations' resolution (graphs made with the earlier Transform keep it and their results). **Combine** takes any number of reliefs: an empty input appears as soon as the last one is connected, each with a mask of its own, combined by one of eleven modes; in MassifScript it is `Mixer(a, b, c, mode: "max")`. A relief bench, `tools/relief_bench.sh`, measures the generator's shapes against real mountains, canyons, hills and a volcano.

**Grow your own trees.** Objects ▸ **Grow trees…** grows trees from a few settings instead of schematic files: start from an oak, spruce, birch, cherry, palm, willow, acacia, dead tree or one of two giants (a giant sequoia about a hundred blocks tall, a great oak), then change its height, trunk, limbs, how much they droop or reach for the sun, the shape of the crown, the leaves and the blocks. Trunks flare into roots smoothed with stairs and slabs, branches thin from logs to walls to fences into crowns with gaps, and leaves gather where the twigs end and never decay; **Survival friendly** keeps to logs and leaves. A picture shows the tree and the next seeds' beside it, and a click adds as many variants as you like to a new object layer or to the one picked, with their bushes and small trees for Tree sizes. Trees taller than the room left under the top of the world are no longer cut off there: they are left out.

**A part of the map as a schematic.** File ▸ Export Selection as Schematic… (or Export as Schematic… under the selection in a selection tool's settings) writes the selected columns as a WorldEdit `.schem` (Sponge version 3, or version 2 for WorldEdit 7.2) or a Litematica `.litematic`, with the blocks the export to Minecraft writes there: the ground, the water, the caves, the plants, the trees and the structures with their chests and signs, from a depth under the lowest ground (or the world's floor) to the highest block, biomes included. Before anything is saved, the dialog shows the box's size, the file's size, the materials it holds, the most first with their icons, and the trees of each object layer, and copies them as text. In an object layer's list, Export as .schem… writes the objects picked, a file each, and Grow trees… its trees.

**Share a picture of your map in one click.** File ▸ Share Image… draws pictures of the open map ready to post on Discord or Reddit, and shows them as a carousel: the map as a diorama block, a low-sun view of its most dramatic relief, the map from above with a scale and a north arrow, and the map beside its relief. A slim band gives the map's name, its size and the version of Minecraft, with Massif's mark; it can be light, dark or left out. Pick 16:9, square or 4K, then Copy the picture to paste it anywhere, or Save it as a PNG.

**WorldPainter worlds import with their mods and their layers made ground**

Importing a WorldPainter world first asks for the mods it uses (the game's version, the mods' jars or a modpack's instance, remembered for next time), whether to make its covers of layers the ground's own, and whether to smooth the terrain. With both on, as they are at first, a Conquest Reforged map opens with its grass layers and Forest Floors already part of the land at its own height, the whole map smoothed with layers and no seam where a cover ended, with nothing left to do in the import report. Edit ▸ Covers of Layers to Ground… still does it later.

**Covers of layers made ground leave no seam**

Making a WorldPainter map's covers of layers the ground's own (Conquest Reforged's grass layers, a Forest Floor) no longer raises the covered ground a block over the ground beside it. The layers take the place of the top of the land at its own precise height, and the whole map is smoothed with layers, the ground that had no cover too, so the two meet level as one layered terrain, with no step where a cover ended.

**Layers are sorted by dragging.** In the Layers panel, drag a layer onto another of its kind to put it above or below it, a line in the accent showing where it will go: in a palette, to put the layers a WorldPainter import brought in scattered back in order, or in a section. Dropped on a layer of another palette, it joins that palette at that place. Each move is one step to undo and is saved with the map; the order only changes the list, never the export. Move up and Move down in a layer's menu are steps to undo too.

**Annotation layers in palettes follow their palette.** An annotation layer sorted into a palette is listed there only, no longer among the Annotations' colours too, and the palette's eye shows or hides it even while all the annotations are hidden: a Placeholders palette shown draws its layers. The eye of all the annotations shows or hides the colours and the layers in no palette. As in WorldPainter, the layer you start painting with (a ground cover, trees, an annotation colour or layer) is made visible, whichever eye hid it. An annotation layer can now be removed from its menu, its marks with it, as one step to undo.

**Lua scripts make terrains, ground covers and object layers, and a busy graphics card no longer closes Massif.** A Lua script can now make the map's own terrains from strata of blocks (`map:add_terrain`), ground covers of the plants it names (`map:add_cover`) and object layers of the schematics in its folder (`map:add_objects`, which also retunes an existing layer, a tree pack's included, without its files), each redefined when its name is given again, and read or move the spawn with `map.spawn`; all of it is one step to undo, as anything else a script changes. When the graphics card is busy with another program and does not give the window its image in time, Massif skips that frame and sets the window up again on the next one, instead of closing; it writes this in its log.

**The 3D View keeps its colours when the graphics preset changes**

Picking another preset in Settings ▸ Graphics while a 3D View was open turned its land black, only the water and the outlines still drawn, until the map was opened again. The view now sends the blocks' colours and textures to the graphics card again whenever the preset makes it start its drawing anew.

**The map's crosshair marks the middle of the view.** The crosshair chosen in Settings ▸ Appearance is now drawn at the middle of the 2D map's view, as at the middle of the player's view, to show where the view is centred, instead of under the brush. The pointer keeps the system's crosshair with a white dot, which reads on dark land as on snow.

**Palette blocks can be removed, and a Noise preset is named at once**

In a block palette of your own (Edit palettes…, as when importing a world), the ✕ beside a block of a layer removes it again, as does Remove in its right-click menu; before, the click picked the layer instead, and the same went for the layer's own ✕ and its fields. Saving a Noise pattern as a preset now puts the cursor in its name field as soon as the menu opens, so you can type the name straight away; Enter saves it and Escape leaves without saving.

**Pictures in the manual, and a box gone from the Terrain Generator**

The manual now shows the app in 58 pictures where it named them, from the workspaces and tools to the Terrain Generator. In the Terrain Generator, a setting driven by a mask is listed among the node's inputs under its own name with its diamond socket, instead of a sign that showed as an empty box.

## New in 1.2.1

**The Generator Viewer's 3D looks like the Graph Viewport**

In 3D, the Terrain Generator's viewer now draws the generator's output with the same renderer as the classic Graph Viewport: a sky with soft light, clouds, the sea at the world's sea level, the sides of the terrain, and a camera you turn, move and zoom freely. Its bar at the foot opens the render settings (sun, clouds, haze, exposure), turns clouds and the sea on, frames the relief and saves the view as an image. Clay or colours, the dark background or the sky, the relief and the resolution keep working as before, and Shift + drag still turns the sun.

**A shorter Terrain panel list.** The panel chooser's Terrain section now lists the Terrain Generator's four panels alone: Generator Graph, Generator Viewer, Node Library and Node Properties. The classic graph's panels (Classic graph, Graph Viewport, Classic properties, Render Settings) move to a Classic generator section of their own, offered only for a map made with the classic graph or while one of them is open.

**Annotation layers paint in their own colour, and placeholders import as annotations.** The Annotations brush painted every colour of the map's own (the annotation layers, as WorldPainter's custom ones, imported or made in Massif) in black, the last of WorldPainter's fifteen colours; it now paints each in its own colour, as curves already did. And a WorldPainter layer set not to be exported, a placeholder marking where something goes, now imports as an annotation layer of its name, marked where it was painted, rather than as the plants or blocks it holds.

**Villages: walls round their houses, and a selected village no longer slows the app**

A village's walls (fences, hedges, palisade, ramparts…) now run round the buildings it actually has, a few blocks out from them with rounded corners and a gate wherever a road leaves, instead of a ring round its area that left houses outside and crossed empty land; they follow the village when it is moved, resized, of another theme or density, or when one of its buildings is moved with the Building tool. A village selected with the Structures tool no longer brings the app down to a few frames a second: the line saying how its land suits it was read again from the whole map on every frame, and is now read once each time the map changes.

**Smooth ground covers of WorldPainter follow slopes**

A custom ground cover set Smooth in WorldPainter (Conquest Reforged's grass layers, a Forest Floor mixing layers and small stones) used to come out of the export as whole blocks, a full step at every block on a slope, wherever it was not made the ground's own. It is now laid as WorldPainter lays it: as thick as it is over the ground's precise height, each block of layers in the mix ending in that height's eighths and the other blocks whole, the ground under it left whole, whether the cover lies alone or under other covers. Maps imported before keep their covers whole: import the world again to get it.

**A guide rewritten area by area.** The guide now has a page for each part of Massif, in the order you meet them: getting started (install, a first map, the samples), the window and its panel chooser, the map view, every tool, painting, layers, annotations and annotation layers, water, levels, caves, structures and villages with the Building tool, the 3D views, True Colour, mods and resource packs, importing, every option of the export dialog, working together, scripting and the command line. The Terrain graphs guide opens on the Terrain Generator's four panels, composites, the Map Output, Live and Apply and MassifScript, the classic graph of older maps after it, and the Lua scripting guide gains worked examples. The in-app help names the panels and workspaces as they are in 1.2.1.

**Resource packs over mods' blocks.** A resource pack now goes over every mod's own look in True Colour, the Blocks panel and the 3D views, as in the game, whatever the order its chip and the mods' were added in: a pack that retextures or recolours a mod's blocks (ArdaCraft's pack over Conquest Reforged's grasses and leaves) shows its textures, models and OptiFine colour maps rather than the mod's. Packs still read in their chips' order among themselves, the last one winning, which makes it easy to try a pack across a whole map.

**Annotation layers overlap, and sort into palettes, as in WorldPainter.** WorldPainter's fifteen annotation colours still take each other's place on a block, but each annotation layer (a named colour of the map's own, as WorldPainter's custom annotation layers) is now a layer of its own: several mark the same blocks, over the colours and over each other, so they work as masks for biomes, tree sizes, flow lines or the land's colours. The brush and curves paint the one picked over what is there and the right button rubs out that one alone; the map and the 3D view draw each in its colour and opacity, the Info panel lists every one on the block, and a filter's Only on finds each wherever it is. A WorldPainter map brings its custom annotation layers and its layers set not to be exported in this way, overlaps kept, each in the palette it was sorted into ("Colours", "Placeholders"), and the Layers panel shows them in their palettes with the other layers: the palette's eye and solo show and hide them too, and their menu moves them to another palette, finds them or shows them alone.

**Solo in the Terrain panel works as WorldPainter's.** The Terrain panel's **Solo** now shows only the ground: every ground cover, object and annotation layer is hidden on the map and in 3D, and they come back as they were when it ends. What Solo did before, fading every terrain but the one in hand to see where it is painted, is now **Isolate this terrain**, beside it.

**No more lines of land across the water of a real place**

The relief of a real place no longer draws thin straight lines of land or shallow water across its sea and lakes, nor rows of dots on the open water. The elevation tiles give the water's surface in rectangles of their sources, each flat at a slightly different height, and where two of them met, the strip read between them came out a hair above the water. That strip is now water at the level of the water beside it, so the sea stays sea all the way across.

**WorldPainter custom terrains keep their mix, and Only on asks for everything listed**

A WorldPainter custom terrain imports as one terrain that lays its blocks as WorldPainter does: a noise mix block by block, a blob mix in patches of about the blobs' size, and a layered mix by height in the world (repeating and sloping as it was set), where it used to become a plain mix of its blocks whatever its mode, so a terrain of layers showed every block everywhere. A brush's **Only on** now works as WorldPainter's: with a layer and a terrain listed (meadow fescue and dirt), it paints only where that layer lies on that terrain, rather than wherever either is; two terrains, two biomes or two covers, which cannot share a column, still mean either.

## New in 1.2.0

**The Terrain Generator: a new terrain generator, with composite nodes you can open (experimental)**

The Terrain side opens a new generator, the Terrain Generator (marked experimental; the graph editor you know stays in the area picker as Classic graph, and its graphs open in the new one migrated). Its graph ends in one Map Output with an input for each thing the map takes: height, water, the colour of the ground, terrains, biomes, climate, layers of rock, ground covers and objects, caves and cave biomes, volumes to carve or add, structures and roads, and masks. Its nodes are the shapes mountain maps are made of (ranges along a drawn crest, peaks, volcanoes, mesas, canyons, glacial valleys, dunes, karst, craters, islands, coasts), adjustments, simulations (stream and thermal erosion, water flow), climate, masks, colours, points scattered over the terrain and volumes. Composite nodes hold a graph of their own that a double click opens: Massif ships Alpine Range, Cave System and Village Generator, and any nodes can be gathered into a composite of your own, with the settings you choose to show. Previews are lit like a render and come back while you edit; Apply writes the result into the map window by window, so that maps of tens of thousands of blocks fit in memory, as one step to undo.

**The terrain graph editor, rebuilt for composites**

The new terrain generator's graph editor works with composites, as Gaea's and World Machine's do. Select nodes and press ⌘G to make a composite of them, one node that holds them; double-click it to open it, with a breadcrumb back out, its inputs and outputs as columns at the edges, and expose any setting inside so that every node of it shows it as its own. Massif's Mountain opens read only, and Edit a copy makes it the world's own. Frames take a title, a colour and a note, sit in other frames, fold to their title and move with what they hold. Nodes take a name of their own, can be bypassed (B), snap to the grid, line up and arrange themselves in columns, and copy and paste as JSON, between worlds too. Each kind of socket has its colour and shape, points, lines, footprints, instances and volumes included, and a wire an input cannot take says why and which node to put between them. Apply to map writes everything the Map Output carries in one step you can undo: the ground window by window, so that large maps never have to fit in memory whole, then caves, cave biomes and carved or added volumes, then the villages and their roads, replacing those an earlier Apply laid and keeping those placed by hand; a dialog shows how far it is and Cancel leaves the map as it was. Thumbnails show points, lines, footprints and buildings over the relief, and a volume as its cut. The 3D views gain Objects, which shows or hides the trees, bushes and rocks of the layers, and Density, which colours the land by how many objects its layers will place, with a scale, so that you see how thick each forest will be before exporting. The Terrain side now opens on the Generator workspace, the new Terrain Generator, marked Experimental, and the samples and templates of the home screen open there with their graph and its preview instead of jumping to the World side; the generator of earlier versions stays in the area picker as Classic graph, for older maps.

**The Terrain Generator in panels of its own**

The Terrain Generator is now four panels like the rest of Massif: the Node Library, the Generator Viewer, the Generator Graph (with its MassifScript pane) and Node Properties. Each can be moved, swapped, put in tabs, floated or closed, and they keep working together wherever they are: selecting a node shows its settings and its terrain, Live and Apply work from the viewer, and undo over any of them undoes the graph's last change. The Generator workspace lays them out as before, and a layout saved with the generator in one area opens split into the four. The classic graph's settings panel is now named Classic properties.

**MassifScript: the terrain graph as text, and a guide for any AI**

The Terrain Generator's graph can now be read and written as a script, in a small C-like language of its own: `base = FractalNoise(scale: 2400, height: 600);` makes a node, `eroded = StreamErosion(base);` feeds another, `group "Geology" { … }` frames them, `output height = eroded;` sends the relief to the map, and components, constants, conditions, loops and imports build more at once. The script button beside the graph shows it as a script that follows the graph; what you type is checked as you type, mistakes underlined with their line and column and the name you probably meant, and Apply makes the graph from it in one step you can undo, the nodes you had keeping their places. A script makes exactly the nodes, links, frames and composites the editor makes, and every graph can be written back as a script. Copy for AI copies a guide to paste into any AI chat (every node with its settings, examples and your graph), so that it can answer with a script to paste and apply. `.mscript` files open and save from the pane, and `massif-cli mscript guide`, `build`, `check` and `decompile` do the same from the command line.

**Zooming and moving around the terrain graph**

In the Terrain Generator, a mouse wheel or a pinch now zooms the graph around the pointer, from far enough out to see a large graph whole to close enough to read every node's settings; two fingers on a trackpad move it, ⌘+ and ⌘− zoom, ⌘0 goes back to full size, and F, the frame button or a double-click on the empty ground shows the whole graph. The minimap sits at the bottom left, outlines the part in view, moves the view where you click or drag, no longer jumps from side to side, and lets the wheel zoom the graph over it. The viewer's 3D camera keeps its distance as it turns instead of coming closer and going away, its background is plain dark by default (the sky is a choice in its menu), and its resolution can be raised to 2048, 4096 or 8192 samples a side, as the classic graph's preview can, with a word on the memory and time they take. In a node's settings the sliders all start at the same place and stay put as you drag them. While you draw a wire near the Map Output, its folded groups that can take it open by themselves and the inputs that take it glow, so that you find where caves or structures plug in; folded groups say how many inputs they hold. A graph without a Map Output says so, with a button that adds one. Delete removes a selected frame too, and ⌘X cuts nodes in one step you can undo.

**Caves as the game carves them, painted, with lakes, cave biomes and their decoration**

Caves are now a layer you paint: the Caves tool (in the new Underground group) paints where a cave layer carves its caves, and Edit ▸ Whole map ▸ Caves paints one over the whole map or the selection, after a picture of its caves (a plan at a height you pick and a cut through the land). A layer carves caves as Minecraft does since 1.18 — large chambers with pillars, long winding tunnels, thin noodles and ravines, each with its density, size and heights — under a roof of rock except where they open to the sky on dry land, and fills them with aquifers: water, and lava deep down, at levels of their own, walled off from each other by rock so that nothing runs once the game updates a block. Its settings change the caves wherever it is painted, at any time, and the caves take no room in the file. The Cave biome tool paints lush caves, dripstone caves and the deep dark between two heights; the export writes the game's cave biomes and decorates their caves as the game does: moss, azaleas, glow berries and dripleaves by clay pools; dripstone blocks with stalactites and stalagmites thick at their base; sculk, veins, sensors, shriekers and catalysts with their block entities; glow lichen in other caves. Underground on the 2D map cuts it through at a height, and X-ray in the 3D views shows the caves through the ground. The Ores window adds the game's large veins of copper in granite and iron in tuff. WorldPainter's Caverns, Chasms and Caves layers open as cave layers painted where they were.

**Caves in the terrain graph.** The new terrain generator makes caves: a Cave layer node holds the settings of a cave layer (chambers, tunnels, noodles, ravines, roof, surface entrances, sealed aquifers and a lava floor) and a mask of where its caves go, a Cave biome node paints lush caves, dripstone caves or the deep dark between two heights, and the Cave System composite puts the game's caves under a relief with lush caves under wet ground and the deep dark under the mountains, its densities, depths, water and lava as settings. Volume nodes carve what cave layers cannot: a tunnel along a drawn line, a great hall, cave noise kept to a band of rock, rock added for arches. Apply writes them into the map, keeping the caves painted by hand, and they export as painted caves do.

**Edit the map layer by layer.** The new Layer tool (Underground group) shows the 2D map cut at a height — PageUp and PageDown move it a layer, Shift eight — with rock, caves, water, lava and the blocks' colours, and its brush digs, fills with a block, pours water or lava or paints a cave biome on that layer or on the layers around it, as a ball with a round brush. Each stroke is one step to undo. Caves made by the terrain graph show there too, and what you fix by hand stays when the graph is applied again.

**One Structures tool for villages and the game's structures, no selection needed**

The village brush and the Structure tool are one tool now, **Structures**, in the Decor group. Pick a village theme (the game's, or a builder's pack) or one of the game's structures in its list, then click on the map to place it — a village of the size chosen (Small, Medium, Large), centred on the click — or drag a rectangle for a village over it; a selection can still be filled with **Fill the selection**. Click a village or a structure placed to select it: drag it to move it, drag a village's corners to resize it, change its houses, roads (dirt, gravel, stone), walls or draw, and it is built again; **Take it away** removes it and gives the land back as it was. Underground ones (a stronghold, an Ancient City, Trial Chambers) go at the height set. Village packs say more too: buildings sorted by size, farms with fields, market stalls, mills, lampposts and carts, road styles, and a check that lists what is wrong in a pack, file by file. `massif-cli village-pack-from-game` and `village-pack-from-world` make packs from the game's own villages or from a world where a builder laid out their builds, to try villages with. The village's settings say what it will build: a line such as "Medium village · 18 houses · 1 church · 2 farms · stone roads · walls", how many of each type of building (a pack's counts can be set: farms, forges, market stalls…), the pack's buildings with their sizes, how much flat, dry land it needs, and whether the land under a placed village holds the houses asked for.

**Structures and the village brush: the game's villages, Ancient Cities, Trial Chambers and more, one click each**

The new Structure tool (Decor group) places the game's own structures where you click, on the map or in the 3D view: the five villages, a pillager outpost, the desert and jungle temples, a witch hut, an igloo, shipwrecks, ocean ruins, an Ancient City with its warden, Trial Chambers, a stronghold with its End portal, trail ruins and bastion remnants. Massif reads them from your own Minecraft (and your mods') and assembles them the way the game does, piece by piece: their chests keep their loot tables, spawners their mobs, villages their villagers, and the Ancient City's sculk shriekers summon the warden. Its outline follows the pointer before you click, villages and temples sit on levelled ground, an Ancient City is carved into the deep dark at y −52, and each placement is one step to undo; a right-click takes one away. The village brush, beside it, fills a selection with a village sized by it — a hamlet, a village, or a town of several districts — with roads that follow the land, buildings facing them, villagers and, if you want them, walls with towers and gates; its themes are the game's villages or a builder's pack of schematics (the format is in the guide's Village packs page). `massif-cli structure` and `massif-cli village` do the same from the command line, and `tools/minecraft_check.py --structures` has the game itself confirm them.

**Villages: their size sets how close the houses stand, and a new theme rebuilds them at once**

A village's Size is now how close its houses stand: a small village has a few houses far apart, a large one many houses close together, and the number of houses follows its land. Dragging a village's corners keeps that density, adding houses over more land and taking some away over less; a number typed in Houses stays as typed until you let it follow the land again. Clicking another theme or pack in the list while a village is selected builds it again of that theme, in its place, without drawing it again. In the Tools panel, the names of the rows sit in a column as wide as the longest in your language, so every row's tools start at the same place.

**Villages: a fence, a hedge or a low wall round them rather than ramparts**

A village's Walls are now picked from a menu, each with a small picture: a wooden fence, a spruce fence, post and rail, a hedge, a flowering hedge, a low stone wall, a dry-stone wall, stone and fence, a palisade, or the ramparts with towers of before. Each is made of the game's own blocks with a little variety along its run (posts, lanterns, mossy stones, logs of different heights), and has a gate wherever a road crosses it: a fence gate across the road, an arch of leaves through a hedge, a beam over a palisade's. Villages placed before keep their ramparts. The terrain graph's Village walls node and the command line (`--enclosure`) offer the same styles.

**The Building tool: move, turn, swap or remove one building of a village**

A new Building tool, beside Structures, changes one building of a village placed from a pack. Click a building to select it, then drag it to move it (a path is laid from its door to the nearest road), press R to turn it about its middle, or Delete to take it away. Tool Settings puts another building of the pack in its place from a menu showing each one from above with its size, draws another building of its type, or puts it back as the village's draw placed it. Each change is one step to undo, and the village keeps it when it is built again: moved, resized, of another theme or with other walls, the same buildings are changed the same way.

**WorldPainter maps keep every layer of every block**

A WorldPainter world comes in with every layer of every block, each with its own intensity: a block painted with a forest at 50 %, bushes at 15 % and 8 % and three ground covers keeps all of them, rather than the one Massif kept before. Covers lie over each other as WorldPainter lays them (Conquest Reforged's grass layers on the ground, plants on them, frost on top) and the export places each one, and the Info panel lists them all. Ground covers of layer blocks (Conquest Reforged's `*_layer` blocks, snow layers, mixes of several) are now found even when Conquest Reforged is not read in the Blocks panel, and are offered first in the import report to become the ground's own; Edit ▸ Covers of Layers to Ground… offers them at any time. The import report is kept with the map and File ▸ Import Report… shows it again. Custom biomes come in as biomes of the map, exported by their ids, and any biome of the map that is not the game's can be renamed and recoloured (map, grass, leaves) with a right-click in the Biomes panel. WorldPainter objects of its own kind and custom annotation layers, which were dropped, come in too. A map of many imported objects no longer spends several milliseconds every frame checking whether its layers changed. Every custom layer keeps the colour WorldPainter shows it in, and a ground cover its opacity, rather than Massif's greens.

**Your mods' ground blocks in the Terrain panel, and WorldPainter worlds sorted by mod**

The Terrain panel now lists, under the map's terrains, the blocks of your game and mods that make ground, by mod and category: stone, soil, wood and building blocks, without the glass, lamps, furniture, doors, slabs and plants that only cluttered the list. Click one to paint with it; it becomes a terrain of the map in its category. Every block shows the rest, and the search finds any block. A WorldPainter world made of a mod's blocks now says so on import and offers to read the mod first, and its long Imported list is sorted by mod and kind in one click. Asked for by Jack (Fornad).

**Sort the Terrain panel your way**

The Terrain panel's categories are now yours, saved with the map: drag a terrain onto another category, or right-click it and choose Move to, to sort it there or into a new category; rename a category (double-click its title), move it up or down, fold it, hide its terrains or delete it, its terrains going to Other. Hide from the list takes a terrain you never use out of the lists without touching the map; it waits under Hidden at the end of the panel. A WorldPainter world's long Imported list can at last be sorted. Asked for by Jack (Fornad).

**Replace one terrain with another over the whole map**

Edit ▸ Replace terrain… paints every column of one terrain with another, over the whole map, or only in the selection when there is one, in one step to undo. Pick both terrains from lists sorted by category, with a search. It is the way to merge duplicates, such as a terrain a WorldPainter world brought as Imported and the same block read from a mod. Asked for by Jack (Fornad).

**Game & mods has a window of its own; Terrain and Blocks say what they are for**

The version of Minecraft, the mods, the modpack instances and the resource packs whose blocks you paint with are now set up in File ▸ Game & mods…, also opened by a button at the top of the Blocks panel, which keeps only the blocks to paint with and says which game and how many mods it read. The Terrain panel and the Blocks panel each open with a line saying what they are for: Terrain is the map's terrains, Blocks every block of your game and its mods, to paint with. Asked for by Jack (Fornad).

**Smooth terrain knows Conquest Reforged's block families**

Smooth terrain and Make them the ground's own now read which block each layer, slab and stair is cut from in the mods' own stonecutter recipes, so they find the shapes a mod names otherwise: with Conquest Reforged, the game's stone is smoothed by eighths with its limestone slab, terracottas with their hardened clay slabs, and blocks that only have a slab by eighths (brown moss, dark mud) use it as layers, where many areas stayed whole before. Covers of layers turned into ground rise as WorldPainter lays them, from the land's precise height by eighths, rather than a whole block over it (the forest floors stood a block above the land around), and covers of Conquest's `_slab` blocks can be turned into ground too. Painting a ground cover's plants on smoothed land no longer takes its layers away: the plants stand on them, in the 3D view and in the export.

**Plants sit on layers, and annotation layers have names**

Conquest Reforged's plants now sit on the layers under them wherever they grow: on the layers Smooth terrain lays, on a cover of layer blocks, or on a terrain whose top is a block of layers, each plant is written with the eighths of the block under it, with nothing to set up (no plant layers exported first or materials file as in WorldPainter). The game's plants, which cannot sit lower, keep a whole block under them rather than floating. Annotations can be layers of their own, as WorldPainter's custom annotation layers: + beside Annotations in the Layers panel makes one with its name and colour, listed there to paint with, rename, recolour and show or hide on its own; a WorldPainter world brings its custom annotation layers in as such, by name.

**Block states for ground covers, as WorldPainter's block picker**

A ground cover's blocks are edited with their states: click a row of Grows (or add a block) and each property of its block shows under the list — layers, facing, half, waterlogged, age… — with the values it allows, read from the game's and the mods' files (KubeJS blocks and WorldPainter block lists too). Default leaves a property to the game, the resulting id with its properties is written under them, and each row shows its properties after its name instead of hiding them in a tooltip. Random, beside facing, rotation, age and the like, grows the block every way: one row for each value, sharing the weight.

**A wide window for object layers of hundreds of schematics**

An object layer's Settings… now opens a wide window: on the left, the layer's objects in a tall list as high as the window, with a search and a sort (as imported, by name, by height, by frequency), each row with its picture, its measures, its tree size and its share; on the right, the layer's settings and, under them, those of the objects picked, with the same picking as before (click, Shift+Click, Shift+Arrows, ⌘/Ctrl+Click). Drag its corner to make it bigger: it opens again at that size. Tree sizes of your own are made where they are used: New size… at the end of an object's Tree size list adds one and gives it to the objects picked, and New size under Density of each size adds one to the map.

**Solo a layer, as in WorldPainter**

Alt-click a layer's eye in the Layers panel, or choose Solo in its menu, and that layer is the only cover or tree and object layer drawn on the 2D map and in the 3D views, the terrain still drawn; a combined layer shows the cover and trees it paints. The map's header shows Solo: and the layer's name. Alt-click the eye again, choose Show all layers, or click the chip in the map's header, and every layer comes back shown or hidden exactly as it was before. A palette's solo (Alt-click its eye) works the same way now, and a WorldPainter world whose palette was soloed opens soloed, ready to come back. Asked for by Jack (Fornad).

**Import a Minecraft world**

File ▸ Import Minecraft World… (and Import a Minecraft world… on the home screen) makes a map of a Minecraft Java world, as WorldPainter's Import ▸ Existing Minecraft map: pick its folder, or drop it, its level.dat or a region file on the window. A dialog asks for the dimension, the area (the whole world, or drawn on a map of its chunks), the heights, and what becomes of what stands above the ground: kept block for block as sculpted chunks, so buildings, trees and overhangs come back unchanged on export; trees made object layers of the world's own trees, by kind; or dropped. Each column gets its ground's height, its top block as a terrain (the map's own where one has that block on top, a new one otherwise, mods' blocks kept), its water or lava and its biome (custom biomes kept); plants, snow and carpets become ground covers, mixed grounds can become terrains that mix them, and caves can be kept too. Worlds of 1.12 and older to 26.x are read, large ones region by region with progress and cancel, and the import report lists what came in, the terrains made and the blocks left out.

**The views load around what they show**

On a huge map the 3D views, the Diorama and the Render no longer try to build the whole map before they rest. A 3D view builds the land within the view distance of its camera, the nearest first, and shows the rest at most as the quick first look the 2D map gives; the Diorama builds the tiles in view and a margin around them; the Render holds and builds only the part of the map within the view distance of the point its camera looks at, and makes it again around the new place once the camera has gone far. Once what they show is ready they stop, and the processor rests. Move, and they build the new place. The Diorama and the Render also open without their second-long pause on such a map. The 2D map draws close up a map with many object layers, as WorldPainter imports them, up to 150 times faster: each image of the map went through every spot of every object layer, painted there or not, and took up to a quarter of a second on Middle-earth; it now looks only where each layer is painted, and draws the very same trees. **Settings ▸ Graphics ▸ Load** chooses between **Around the view** (the default, with a view distance of 1,024 to 8,192 blocks) and **The whole map**, as before, for flying over all of it at length. Asked for by Jack on his Middle-earth of 53,888 × 43,008 blocks.

**Test Export starts at once on a huge map**

A Test Export of a few region files no longer sits at 0 % on a large map: before writing its first tile it worked out the water of the whole map, which took minutes on a map of Middle-earth's size and longer still with sculpted ground. It now works out the water of the tiles it writes and of those around them that their water depends on, and writes them exactly as a full export does: one region of a 16,384-block map is done in about a second instead of more than a minute. The progress counts that water too, so a full export's bar moves from the start, and Cancel stops it at any point.

**Great lakes from a real place are water all over.** Relief of a real place left most of a large lake dry, with water only in odd rectangles and pieces cut along straight lines: around the Straits of Mackinac, with the real height at the sea level set to the lakes' 176 m, Lakes Michigan and Huron came out as green land. The elevation data gives such a lake's surface in rectangles of its sources, each flat at a level of its own a little apart, and each was taken for a terrace rather than a lake. Those rectangles now make one lake, at one level, its floor dug under it and its water reaching its shore, in a new world as over an existing map; and a wide flat at the real height you put at the sea level is water, even where it meets the lake's charted depths or the edge of the area. Many more small inland lakes come out as water too, and a lake's water no longer stands a block over its shore.

**The window of a new version is sized to yours**

Clicking the notice of a new version, on the home screen or at the top right of the editor, opens its notes in a window sized to Massif's: wide, the notes filling its height and scrolling, with Open the release page, Later and Skip this version under them. Before, the notes sat in a small slot in the middle of the screen, the home screen's preview showing beside it. A build as new as the latest release, or newer, is never told of an older one.

## New in 1.1.1

**Show or hide a whole palette at once**

Each palette in the Layers panel has an eye on its title, as in WorldPainter: a click hides or shows every layer in it at once, ground covers and tree and object layers alike, on the 2D map and in the 3D views, just as each layer's own eye does. When some of its layers are hidden and others shown, the eye is drawn half, and a click shows them all. Alt-click the eye, or choose Show only this palette in its menu, to show that palette alone, as WorldPainter's solo; do it again and every layer comes back. A WorldPainter world keeps its palettes hidden or soloed as they were. Asked for by Jack (Fornad).


**The Eyedropper tool works as WorldPainter's**

The Eyedropper tool (⌥Y) now picks what you want to paint with. Click the 2D map or a 3D view and a small list by the pointer shows what is there: its terrain, its biome, and every layer painted there (ground cover, trees, under the trees, tree size, pockets, annotation, combined layer). Click one and its tool is chosen with it, ready to paint: Paint terrain, Paint biome or the layer's own tool. Where there is only a terrain, it is picked at once. Shift-click does what the Eyedropper did before: it takes the terrain, height and water at once and goes back to your tool. Alt-click while painting works as before. Asked for by Jack (Fornad).


**Smoother on maps of many imported objects**

A map holding many objects imported from WorldPainter (schematics with their own rules) no longer spends several milliseconds of every frame checking whether its layers changed: on Jack's ArdaCraft recording that was 5.8 ms a frame, a third of a frame's time at 60 fps, even with nothing moving.


**Paint terrain: pick the terrain in place, and paint by zones**

The terrain Paint terrain lays, at the top of its Tool Settings, is now a button: a click opens a list to search every terrain and block, the ones picked lately first, without going to the Blocks panel (the map's terrain under Right button picks the same way). A new way to paint, **Zones**, lays each column with the terrain its height, its slope and the water over it call for, from presets — Classic, Plains, Mountain (grass, gravel and stone on slopes, snow on the peaks), Mesa (red sand and bands of terracotta), Desert, Taiga, Coast — or from zones of your own, listed and edited in Tool Settings, kept with the map and saved under a name for other maps. The right button's By height paints the same zones. Grass, snow and the like are never painted under water any more, a lake above the sea included: sand, clay, dirt and gravel by depth, as in the game.


**The game is found beside your modpack's instance, whatever the launcher**

On a PC whose launcher keeps Minecraft somewhere Massif did not look, the Blocks panel listed the modpack's instances but said "No Minecraft installation was found", and Use read nothing. Massif now looks for the game beside each instance it finds and wherever the launchers keep it: the official launcher, CurseForge on any drive or folder, the Modrinth App (which keeps the game under the loader's name, such as 1.20.1-fabric-0.16.10), Prism, MultiMC, ATLauncher and GDLauncher. Use reads the instance over the version of the game it plays; when that version is not on the computer, the panel says which one to start once in the launcher or to choose with Choose…. Reported by Jack (Fornad).

## New in 1.1.0

**Work on one map together (beta)**

Several people can now work on the same map and join their work. The owner keeps the map; contributors start from one of its versions and send their changes back as a small `.massifpatch` file (Versions ▸ Export my changes…), only the tiles they changed: about 2 MB for 1,000 × 1,000 blocks reshaped on a real map. The owner brings it in (Import a contribution…) and reviews it on the map: the changed areas drawn over the 2D map, new, changed or in conflict where both changed the same land, each accepted or rejected, a conflict settled with mine, theirs or tile by tile, the settings of the map it changes switched on one by one. Applying it is one step to undo and a new version. A zone sent to World Machine or Gaea comes back the same way: Export Region keeps a version and writes zone.json beside the images, and the images brought back are compared with that version and reviewed before anything changes. A shared folder (Google Drive, Dropbox, iCloud, Git) can hold the published map and the contributions, so that nobody sends files by hand. Save points are now the map's versions: each shows who made it, the one the map stands on and the merges. A part of a big map can go to someone as a map of its own: File ▸ Export Region… as a Massif map writes the selection and a border of tiles around it, at its place, with the map's terrains, layers and versions; File ▸ Merge Massif Map… brings their work back, with the map shown before and after, the changed tiles outlined, conflicts marked, each area accepted or rejected, and the terrains and layers they made added to the map.

**Tools for WorldPainter terraformers**

The Info panel is now WorldPainter's inspector: it follows the cursor over the 2D map and the 3D view and shows the column's coordinates, height, water, terrain, biome (painted or automatic), whether it is selected, and every layer painted there — cover, trees, under the trees, tree size, pockets, smoothed steps, combined layers, annotation — with its intensity; the world's name, seed, sea level, spawn, blocks, size and memory moved to File ▸ World Information…. A stroke all outside the selection now says why nothing happens. Brush filters can be on layers too (ferns, tall grass, tree and object layers, pockets, annotations), their list is searchable and sorted with what the map holds first, by recent use or A–Z, and an eyedropper picks what the filter is on by clicking the map or the 3D view. Right-click a layer ▸ Find takes the map to the nearest place it is painted, then the next. The new Pencil (Brush Settings) draws an unbroken hard line that follows the mouse, one block wide and joined by the blocks' sides, with any tool. Alt and the wheel turn the brush, as in WorldPainter, and Ctrl and the wheel zoom. The map's grid shows the region files' borders (512 blocks) with their names, r.x.z.mca, for merging maps, and Test Export can pick whole regions on the map, or round any part out to them, listing the region files it writes.

**Palettes, every object setting of WorldPainter, and tree sizes of your own**

Layers sort into **palettes**, as in WorldPainter: named groups at the top of the Layers panel that fold, rename and move, holding layers of any kind; drag a layer onto one, or use Palette in its menu, and a palette deleted sends its layers back to their sections. Your brush groups work the same way: fold them, rename or delete them, drag a brush to another. A WorldPainter world or layer file keeps its palettes. An object layer now lists its objects in a compact list: click one to edit it, Shift+Click, Shift+Arrows or Cmd/Ctrl+Click to edit several at once, with each object's frequency, origin and, with Own rules, every attribute of WorldPainter's object dialog — turned and mirrored at random or fixed, raised and varied in height or at a fixed height, on land, on air, under or on water and lava, what it collides with and replaces underground, its leaves, waterlogging, joined fences and a block placed as air; WorldPainter's objects come in with all of them. **Tree sizes** are yours to define: add sizes such as Tiny, Forest or Open-grown, set each object's size by hand (Auto still guesses from its height), and give each size its own density in a layer's settings. Trees can now be spaced **by canopy**: Massif measures each tree's crown from its leaves (or takes the radius you set), and two neighbours stand as far apart as their crowns need, so that crowns touch without overlapping and narrow trees no longer stand as far apart as broad ones; a least gap keeps trunks apart. Layers of objects you import are spaced by canopy; older layers keep their grid until you switch them.

**True Colour view**

The 2D map and the 3D views have a new mode, True Colour, that shows the map as it will look in the game once exported rather than in Massif's editor colours: every block in its texture's colour, and grass, leaves, vines and water tinted by the biome they stand in, as the game does (a River biome no longer makes grass blue). Resource packs added in the Blocks panel change these colours in their order, the last one winning as in the game, including OptiFine's custom colour maps for grass, leaves and any block they name; mods' blocks show in their own textures' colours. The Render side tints its blocks with the same colour maps. Asked for by Jack (Fornad).

**KubeJS blocks and connected textures from modpacks.** Reading an instance (**Use** in the Blocks panel, or **Instance…**) now also reads the blocks its KubeJS scripts make, listed as a mod named KubeJS: the blocks its startup scripts register, with the names, shapes and textures the scripts give them, and the states, models and textures written in its `kubejs/assets` folder; a resource pack left as a folder, given to **Add mods…**, reads too. Connected textures made for Fusion or OptiFine (CTM, read by Continuity too) show as in the game: each block shows one tile at its real size in the Blocks panel (Fusion's sheets were drawn whole on each block, shrunk eight times), and in the True Colour view each top shows the tiles its neighbours give it. Thanks to nicolas-vinc, who wrote the reading of KubeJS's folder and of Fusion's sheets.

**Annotations in any colour, with their opacity, drawn as curves; sharper contour lines**

Annotations now show in the 3D views too, and an eye in the Annotations tool's settings (also the pen button in the map's header, and View ▸ Show Annotations) shows or hides them all at once; each colour has its own opacity in the tool's settings. Besides WorldPainter's fifteen colours, the Colour button picks any colour, which the map keeps with its own. The Annotations tool can also draw curves, as Axiom's Path tool: click points on the map, move them, add or take some off, and pick a smooth curve through every point, Bézier handles or straight lines, with a width at its start and another at its end; it shows as the ribbon it will paint until you press Enter, then becomes an annotation like any other. The contour lines are now WorldPainter's: a solid dark line every 10 blocks and a finer one halfway, readable at every zoom; the arrow beside their button sets the interval (5, 10, 20, 50 or any), their strength, black or white lines, crisp or smooth edges.

**World rules in the export: no more /gamerule after each export**

The export dialog has a Rules tab: the game mode, the difficulty, and the world's game rules, written into the world so that it opens as set. Pick a preset, Creative / Frozen (nothing spawns, spreads, grows or decays, no weather nor day going by, noon for good: to walk round a map as it was built), Survival safe (fire does not spread, mobs break no blocks) or Vanilla, or set each rule: mobs, pillager patrols, the wandering trader, phantoms, mobs changing blocks, fire spreading, random ticks, keeping one's inventory, the day and the weather going by, the time of day and the weather. Save a set of rules under your own name with Save as preset… (Settings ▸ Export lists them), and each map keeps the rules of its last export. They are written as each version of Minecraft names them, the new names of 1.21.11 and the file of their own of 26.1 included.

**Smoother brushes, and a performance recorder**

Painting and sculpting with a large brush no longer drags the whole window down when the Diorama or the Render side is open: those views now rebuild what a stroke changed a few times a second and on their own threads, instead of compressing the edited tiles and taking the brush's own processor time every frame, and raising land no longer looks for water to fill at each touch of the brush. On a 4,096-block map with a 100-block brush, a stroke took a third of the processor time it took before. When Massif still stutters, **Help ▸ Record Performance…** records it: start it, do what is slow, click the red dot at the top right to stop, and a `.zip` lands on your desktop with every frame and where its time went, your computer and settings, the map's size and what you did, never the map itself, to send us in #bug-reports.

**WorldPainter's overlay images come with the world.** Importing a `.world` brings the surface's overlay images (WorldPainter's View ▸ Overlays) as reference images of the map, at the same place, scale and opacity, shown or hidden as they were. Their files are looked for where WorldPainter had them, then by name beside the `.world`, so a world made on Windows finds its pictures on a Mac when they travel with it. One that is not found keeps its place and is named in the import report; **Find its file…**, in the reference image's settings, links it again.

**Layers laid over the land as WorldPainter ground covers can become the land itself.** A WorldPainter map made for Conquest Reforged often lays a block's layers over the land as a custom ground cover (`grass_block_layer` over grass, snow layers): imported, the land stood a block lower than it looked, and Massif's tools did not know its height. The import report now lists those covers, ticked; **Make them the ground's own** raises each column by its layers' eighths, puts the full block on top (keeping the terrain when it already is that block) and smooths it with layers on export, so the exported world looks as before while the map, the 3D view, the brushes and Smooth terrain follow the land's true height. Untick a cover to keep it a cover; it is one step to undo.

**Linked map sizes, snowfall, noise gradients**

The width and depth of a new map, of a new world from a real place and of a map resized are linked by a chain: typing one sets the other, until you click the chain to set them apart. Edit ▸ Whole map ▸ Snowfall… lays snow as the wind and the slopes leave it — drifts in the lee of ridges and in hollows, bare windward slopes, none on steep cliffs or over water —, in snow layers then snow blocks, within a band of heights, with a preview first and one step to undo. Noise painting has a Blend that turns its list into an ordered gradient (dirt, then coarse dirt, then grass, dithered between neighbours), and the same mix is the terrain graph's new Noise paint node, which shares its presets with the brush.

**Every typeface fits the smallest window.** In Inter, Geist, IBM Plex Sans or Manrope (Settings ▸ Typeface), a few things took more room than the narrowest sidebar or the smallest window gave them: the selection tools' Invert folded onto two lines in Russian, the links under a new map ran past the window's edge in French, and Export Region grew taller than a window of 640 points, its buttons scrolling out of view with the rest. The selection tools' buttons now go to the next line whole, the links take a second line when they need one, and Export Region's settings scroll under buttons that stay in view.

## New in 1.0.0

**The Gradient brush is easy to find.** It sat in the Paint row behind an icon of two circles that said little. It now has an icon of its own, a swatch fading from full to empty, marked with a dot until you first try it, and its card says it is new. Paint terrain's Tool Settings also offer it as a third way to paint, beside **One terrain** and **Noise**, and the Gradient brush shows the same choice to go back. The tour and the help point to it.

**Unpainting gives back the map's own terrain.** The right button of Paint terrain used to put back the terrain the height calls for, so on a map filled with rock, unpainting a high place turned it to snow. It now puts back the map's own terrain: the one a new map was filled with, or, on a map made before, the one covering nearly all of it. Tool Settings shows which under **Right button**, where **Change** picks another and **By height** brings back the old way, which maps made from their height keep. 3D Sculpt's Paint does the same.

**Frames a second without vsync, for developers.** **Settings ▸ Developer** now has **Frames a second**: **Vsync** keeps the window in step with the screen as before, while 60, 120, 144, 240 or **Unlimited** show each frame as soon as it is drawn, up to that number. **Draw every frame** keeps the window drawing even when nothing changes, so the Developer panel's charts show how many frames your computer makes. Both apply at once and only while developer mode is on.

**The right button no longer upsets the player's view.** In 3D Sculpt as the player, with the mouse held by the view, pressing the right button could let the hidden pointer go: it wandered off the view onto the panels around, or out of the window, and the view lost hold of the mouse. While the view holds the mouse, the pointer now stays at the crosshair whatever the system reports, so both buttons always use the tool there, and on macOS the pointer is never moved behind your back (which undid the lock).

**Speckled custom brushes draw a clean outline.** A custom brush made of many specks (THIJS BRUSHES, WorldPainter's noise and cracked earth…) drew its outline over the map as long straight lines shooting across it from the brush, in a tangle of pieces: its specks smaller than a pixel made loops that turned back on themselves, and the lines' corners shot far away. The outline is now traced at the size it is drawn: specks too small to see merge into the shapes they make, and a few hundred loops at most are drawn, in the 2D map as in the 3D views. Of 32 brushes tried (the 14 of THIJS BRUSHES, WorldPainter's 16 and the two it ships with), 18 drew stray lines at some size; none does now.

**A cleaner crosshair, and your choice of it.** The crosshair of the player's view is now a thin cross around an open middle, white in a soft dark outline, so it shows on snow as on deep water. **Settings ▸ Appearance ▸ Crosshair** offers a **Dot**, the **Cross**, a **Circle**, Minecraft's plus or **None**, with its size and opacity, beside a preview on light ground and dark.

**A calmer 3D view far off.** Far off, the small waves of the water made rings of moiré and the steps of grassy slopes turned into brown stair-stepped stripes. The waves now fade out where they get finer than a pixel and the sun's glint softens with them; the side of a block narrower than a pixel blends into the colour of the tops around it, as do the shading of block corners and the slight differences from block to block; and the game's textures are smoothed along faces seen edge-on. With **Smooth edges** on (Medium and High), once the view has been still for a moment, the ground is drawn once more with four rays a pixel, so the edges of its steps are smoothed as the water's already were. That one frame takes about twice as long (13 ms instead of 5 to 6 at 1,600 × 1,000 on an M4); a moving view and Low cost what they did.

**Auto biome shows what it leaves as it is.** Hovered over the map, Auto biome and Auto paint colour only the columns they would change, so a brush half over land that already had the biome it calls for (painted by an earlier stroke, say) seemed to paint only half of its outline, and in the map's Terrain mode the biomes painted do not show at all. The part of the brush left as it is is now hatched, and a bar under the map names what the columns become, with their colours, and how much of the brush already has what the land calls for; the tool's hint says that biomes show in the map's **Biome** mode. A custom brush turned toward 45° also showed the corners past its radius as left alone (up to 2 % of the brush) though a stroke changed them: the preview works them out too.

**The Gradient brush: terrains that blend instead of meeting on a line.** A new tool in the Paint tools, asked for by the Conquest Reforged and ArdaCraft terraformers. Paint the base terrains first — patches of rock in grass, a dark pit — then drag the Gradient brush over the edge: the rock gives way to a rim of other blocks, then to grass, as on a real hillside. A gradient is your terrains (or terrain mixes, or any block of the game or of your mods, Conquest Reforged's included) in bands of so many blocks, with between each two a hard cut, a ragged noise or blobs of every size going into each other, and a midpoint that sets how far each goes into the other. **Wander** makes a rim wide here and thin there instead of an even outline. Build and save your own in its editor, as in a picture editor's gradient: presets to start from, the bands with their real textures on a bar, stops to drag (a click adds one), diamonds for the midpoints, a marker for where the edge falls, each transition's kind, intensity and size, and a live preview of the result. It lays the gradient by distance to the edge between two terrains, or from the edge of the selection, or from the brush's centre for a patch with rings; it keeps to the selection, the filters, the intensity and soft edges, and a stroke is one step to undo. The map keeps the gradients it is painted with, and gradients are shared in `.massifpack` files with the terrains they need. Four built-in gradients are a start: Rock to grass, Pit to grass, Deciduous forest to grass and Shore.

**Waterfalls down steep slopes.** A river dug with the River tool or Edit ▸ Whole map ▸ Rivers used to go down a steep slope as a trench whose water stepped down a block every few blocks. Where the land is steep, it now falls from pool to pool: its water stays level in a pool dug into the slope, then falls two to five blocks into the next one (the steeper the slope, the higher the falls), with a plunge pool dug under each fall. On gentler ground it still steps down a block at a time, like rapids, and through a lake on its way it keeps the lake's level. In the game, each fall is a curtain of falling water that stays as it is.

**A real place brought into a map is painted from its own relief.** **Edit ▸ Relief of a Real Place…** into an existing map used to keep the old map's painted terrains: patches of sand from a map of waste ground lay at random spots on the new land. The land is now painted from the new relief, as a new world from a real place is (sand along the water only, rock on cliffs, snow above the snow line), and the biomes, ground covers and objects painted there are taken off, so the automatic biomes follow the new land. **Terrains ▸ Keep** in the dialog keeps your paint and writes only the heights and the water.

**The water tools work at any height.** Flood and the Water brush used to lay water only up to the water level of Tool Settings, the sea's (63) to begin with, so above the sea they did nothing, and Flood only said "Nothing to fill or drain here". Now they work wherever you use them. Flood fills the hollow you click up to the lowest point of its rim, where the water would spill, and the Water brush lays water as high as where each stroke starts: the surface of the water there, or a block over the ground. **From the click**, in Tool Settings, turns this off to use a level of your own. A limit is now an option, off by default: **Limit the water's height** keeps the water under a height of your choice, such as the sea's. When nothing fills, the message says why and how to change it.

**Choose the map's size when you bring in a real place.** **Edit ▸ Relief of a Real Place…** over the whole map replaces its land anyway, so the dialog now lets you change the map's size at the same time: keep it, or type a new width and depth (made whole tiles of 128 blocks, up to 32,768 a side). The map is cut or grown around its middle and the place fills all of it. The dialog says clearly that the land is replaced, what happens to your painted biomes, covers, objects, levels and sculptures (kept inside the new size, gone outside it), about how much memory the new size takes, and warns when it will be slow or may not fit in your computer's memory. It is all one step: undo brings the old map back, size and all.

**Water that stays where you put it in the game.** Minecraft leaves the water of an exported world still until a block next to it changes; then every step of a river runs over into the pool below, two sources side by side make new ones, and pool after pool rises until the water overflows its banks. On a WorldPainter map of 5,888 blocks a side with its rivers and lakes, nearly 400,000 blocks of water would appear that way, 157,000 of them over dry land. The export now writes the water as the game would leave it: a row of flowing water at the edge of each step, falling water where it drops, and, where a new source would form, flowing water instead of the sources beside it. Worked out with the game's own rules over every water block of that map, nothing moves any more once updated. Rivers dug with the River tool or Edit ▸ Whole map ▸ Rivers keep their water in their bed: a bank dug lower than the water beside it rises back to hold it, or the river's own water goes down to the bank, and water already on the map is never lowered. Blocks of objects standing in water (fences, slabs, leaves…) are written waterlogged. Water you painted over lower land, on a slope, now runs down it in the export, as it would in the game. The export of that map takes a second or two longer.

**A sharp 2D map, block by block.** Close up, the 2D map is shaded from each block's height as the game will build it, the way the game's own maps are: every step of a block is a crisp line one block wide, lit where it faces the light and in shadow at its foot, the contour lines follow the blocks, and the height of each block reads at a glance, as in WorldPainter. Before, the shading followed the smooth shape of the ground under the blocks, so a map imported from WorldPainter or shaped with soft brushes looked blurred and its steps disappeared. **Block steps**, a new button in the map's header next to the contour lines, turns back to the smooth shading if you prefer it. Zoomed out, the map is drawn as before, as quickly and with the same memory.

**A roomier node search.** The node library of the Terrain graph (Tab or right-click) is now a large picker that stays inside the window wherever it opens: a dozen results at once, grouped by family, with the chosen node's description under the list. Type part of a name in your language, in English or in any language Massif speaks, or just its letters in order (`thrml` finds Thermal erosion); ↑ and ↓ choose, Enter adds, Esc closes. With nothing typed, the nodes you added last come first.

**Worlds open in every version without being converted.** An export for Minecraft 1.19 to 26.3 now also writes the world's settings as that version does: the spawn point and the border as 1.21.9 keeps them, and for 26.1 and later the world's folders as 26.1 lays them out, with its generation, weather, time of day and border in files of their own. The game opens the world as it is, with no question about making a backup and nothing converted. Worlds exported for 26.3 also name their blocks as 26.3 reads them, where they used to come out wrong in that version. Worlds exported for 1.20 to 1.21.11 now carry the state of the fight with the Ender Dragon, as a new world of the game does, so the game no longer writes an error about it in its log each time it starts them.

**Blocks from mods: Conquest Reforged and others.** The Blocks panel has a new **Mods** row: **Add mods…** reads the jars of mods with blocks from the `mods` folder of your instance (Conquest Reforged, Chipped, Macaw's…, made for Forge, NeoForge, Fabric or Quilt). Their blocks appear beside the game's, in sections named after each mod, with their real textures and colours; you paint them, make terrains of them or grow them as covers like any other block, and the export writes them under their own names, ready for the game with the same mods installed. Massif remembers the mods you added, and a jar that cannot be read is named rather than stopping the others. Resource packs (`.zip`) go in the same list, after the mods, for those whose textures come apart, as Conquest Reforged's can: a pack's textures replace its mod's.

**Conquest Reforged, ready in one click.** Where Conquest Reforged is installed (CurseForge, Prism, Modrinth or the official launcher), the Blocks panel now offers it: **Use** reads its instance at once, over Minecraft 1.20.1, the version it plays. Its 17,020 blocks all show with their real textures and names, in its own 36 creative tabs (Cobble and Brick, Advanced Masonry, Columns, Roofing…), and **All shapes** adds each block's slabs, stairs, arches, capitals and other shapes after it. Massif also reads the list Conquest writes for WorldPainter users, `conquest_wp.csv`, from the instance or from WorldPainter's own folder, so you find the same palette: with it, the 79 files of the mod that are no blocks of the game are left out, and every block keeps the states the game gives it. Conquest's tall plants grow in their two halves, its plants grow on its own grass, moss, forest floors and soils, and objects made of its shaped blocks keep valid states when they are turned or mirrored. The export picks 1.20.1 and the instance's saves folder by itself when your map uses Conquest's blocks, and warns in red if you choose another version or if a mod's blocks are not read. A test map painted with 150 of its blocks, exported and read back with an independent reader, holds only block states that exist in the game. Reading the 222 MB mod takes about half a second, five times faster than before, with a third of the memory at its peak. **Instance…** reads any other modpack the same way. With both of Conquest's modpacks installed, Fabric and Forge, each is offered on its own row; Conquest Reforged 1.7.0 for Forge reads too, with its 18,249 blocks.

**Your WorldPainter layers come with your map.** Importing a `.world` used to keep only its land, terrains, water and biomes, and to list every layer as "not imported yet". Now the layers WorldPainter map makers paint most come along: forests (Deciduous, Pine, Jungle, Swamp) and the trees of WorldPainter Modernised's tree pack become object layers of the same trees, as dense as you painted them; your own custom object layers become object layers with their objects read from the world itself (Sponge and MCEdit schematics, structures, Bo2), keeping their offset, frequency and random turn; plant layers become ground covers with the same plants in the same shares; Frost, Lava, Void and Annotations come in too. On a WorldPainter map of 5,888 blocks a side, every layer now comes in (Grass and flowers, Big oaks, Birches, Cherry trees, Flowers, Tall grass, Dead trees, Firs, Tall spruces, Frost), in the same second the import took before. The import report says what became what, and lists the few layers left (caverns and chasms, tunnels, custom ground cover and combined layers).

**Frost, Lava and Annotations, as in WorldPainter.** Every new map has a **Frost** cover, which lays snow on the ground and turns the top of the water to ice, and a **Lava** cover, which turns the water where you paint it into lava; any cover can do the same (**The water**: As it is, Frozen or Lava, in its settings), and older maps find both in Packs. The new **Annotations** tool (Paint group, and fifteen colours at the bottom of the Layers panel) marks the map in colour to plan it, as WorldPainter's annotations do: drawn over the map, never exported, rubbed out with the right button, hidden with the pen button of the map's header.

**Clearer tool icons.** The tools have new icons, drawn in the style of the rest of the interface: one line weight, round ends, and the picture you would expect — a paintbrush to paint, a pipette to pick, a pickaxe and a shovel to sculpt and dig, a mound and an arrow to raise the land, a level pressed down to flatten it, a road, waves for rivers, a basin for flooding, a floating island for levels. They stay sharp at every size and on every screen. If you prefer the icons of the earlier versions, **Settings ▸ Appearance ▸ Tool icons** offers them as **Classic**.

**Massif in Spanish and Portuguese.** **Settings ▸ Appearance ▸ Language** now also offers Español and Português, and Massif picks them by itself on a Spanish or Portuguese system. The whole interface is translated, in the words Minecraft players use in those languages; the Portuguese is written for Brazil. The help and the online guide stay in English for now. A few choices in Settings that stayed in English in 0.6.0 (the theme's System, the sounds' Off, the notifications' Never, the memory's Automatic) are translated too, and the section titles of the Layers panel no longer run under their button in a narrow panel or a longer language.

**Your work is safer.** Saving never harms the file already there: Massif writes the new one beside it and puts it in place only once it is whole and on the disk, so a full disk, a folder that cannot be written, or a file that OneDrive, an antivirus or a backup tool is holding leaves the old file as it was, and the message says which it was and what to do. Exports, packs, height maps, images and Massif's own settings are written the same way. Should Massif run into an error while you work, it no longer closes: it writes a copy of your map at once and offers **Save As…**, **Carry On** or **Quit**, and a copy kept when you quit is offered back at the next start; an error in a task in the background only stops that task. Maps sculpted in 3D over thousands of chunks, or holding large libraries of objects, could be saved but not opened again: they open now. Damaged or hostile files (schematics, packs, height maps, GeoTIFFs, WorldPainter worlds, Massif maps) are refused with a message instead of closing Massif or filling its memory. Huge maps take half the memory to open (1.2 GB instead of 2.3 GB for a map of 44,544 × 33,536 blocks), and the steps to undo are kept within a gigabyte, the oldest let go first.

**A guided tour for your first map, and samples to explore.** The first time a map is open, a short tour of six steps shows the window: the World and Terrain sides, the tools, Brush Settings, the 2D map, the 3D view, and saving and exporting. Each step dims the window except for the part it talks about and says a few words beside it. **Next** and **Back** (or the arrow keys) move through it, and **Skip tour** or Esc ends it at any step. It does not come back on its own, and Massif shows no other tips or popups; **Help ▸ Take the tour** shows it again. If you used Massif before this version, it does not show by itself. The home screen also has **Samples**: Alpine range, Archipelago and Floating mountains, small maps of 768 blocks a side that open in one click. Each is made from a template of the terrain generator when you open it, in a few seconds, so Massif ships no extra files for them.

**Cleaner real places, up to 32,768 blocks.** A new world from a real place no longer ends in stretched stripes along its east and south edges: it is read to its last column from the data, the area rounded up to whole tiles. Lone spikes and pits a pixel wide, and the gaps of the data, are filled from the heights around them instead of standing up as needles or sinking as holes. The sea, which the data often gives as 0 m flat, is now water rather than dry ground level with it. The ground is painted from the real place, so the biomes follow the land: sand lies along the water only, not over every low field (which then read as deserts), and snow only above the snow line of the latitude, not on a hill that the scale makes tall. A new world can be up to 32,768 blocks a side (16,384 before): about two minutes and 600 MB of memory to make.

**Massif opens again when a recent map has a long name.** Since 0.3.1, which brought the home screen, a map in the list of recent maps whose name was too long for the home screen's side bar (more likely in a smaller window, or with Windows' display scaling at 125 or 150 %) froze Massif on its very first frame: the window stayed white and Windows called it "not responding". Long names are now cut with an ellipsis as they should be. Starting is also lighter on slower PCs: nothing Massif does as it starts waits on the disk, the network or Explorer any more, and the pictures of the home screen and the loads run below the window's priority, so that a computer with few cores still draws it. Should a frame ever keep Massif busy for more than five seconds, at the start or later, `startup.log` now says where.

**Exports in each version's own format.** A world exported for Minecraft 1.18.2 or later (1.19, 1.20, 1.21 up to 1.21.11, 26.1, 26.2 and 26.3, now in the list too) is written as that version writes its worlds itself, so the game no longer converts every chunk the first time it loads it: the world opens quicker and nothing can go wrong in a conversion. Massif knows every block and biome of every release since 1.18.2: one the version does not have yet becomes the closest it has (a cherry or pale oak log a birch or dark oak log, a cherry grove a meadow, a pale garden a dark forest), and a block renamed since takes the version's name (short grass is grass before 1.20.3, an iron chain a chain before 1.21.9), where the game would have dropped them or left holes. Objects one block wide, which the export left out, now stand in the world.

**Graphics presets: Massif runs well on modest PCs too.** A new **Settings ▸ Graphics** page offers **Low**, **Medium** and **High**, or **Custom** if you change any one setting yourself, and every change applies at once, without a restart. It sets the size the 3D views are drawn at (Low draws them at two thirds and takes about half the time), edge smoothing, fog, water reflections, the game's textures in the player's view, how much of a huge map the 3D view keeps on the graphics card (a larger map is drawn with a column every few blocks: all of it, coarser, and far faster), the light and clouds of the Terrain viewport (the clouds cost the most there; saved images keep them), the map view's images on the graphics card, and how often a window that is left alone keeps drawing. On its first start Massif picks a preset for your graphics card after drawing a few frames as a trial (Low on OpenGL and older integrated graphics, Medium on recent integrated graphics, High on a graphics card of its own) and never changes one you chose. If the 3D views stay slow while you move them, a quiet note offers the next lighter preset, once.

**Your own keyboard shortcuts.** **Settings ▸ Keyboard** lists every shortcut of Massif in columns (General, Tools, Brushes, Map, 3D view, Player), with a search. Click one and press the new keys; if another action already has them, Massif names it and asks whether to replace it. Start from Massif's keys or WorldPainter's (⌘Y to redo, ⌘ with +, − and 0 to zoom the map), put one action or all of them back, and export or import your keymap to take it to another computer. The menus, macOS's menu bar too, show your keys, and shortcuts wait while you type in a text field, but for those with ⌘ (Ctrl) such as Save. Your keys are kept through updates.

**A big brush held in place stays smooth and shows the land as it is.** With a large brush (a radius of 500, say) held still over the map, squares of the 2D map inside it could stay as the land was before, as if those parts reacted differently: each frame redrew only the parts nearest the middle of the view, and the others waited for as long as the brush was held. Now the parts waiting longest are redrawn first, so all of them keep up, and a frame always draws a little, however slow. The heights the brush writes were always the same on every tile. A held brush was also slow with the 3D view open: the 3D view copied the map and rebuilt the tiles under the brush on every core but two, over and over. It now rebuilds them once the brush is let go, and a frame takes a half to two thirds less of the processor's time (radius 506 on a map of 4,096 blocks a side: Raise 54–59 ms down to 18–30 ms, Smooth 70–72 ms down to 21–28 ms).

**Report a problem in one click.** **Help ▸ Report a Problem…** makes one `.zip` file to send us on Discord when Massif crashes or is slow, instead of digging for logs and screenshots. It holds what happened in your words, Massif's version, your computer and graphics card, the settings that change how Massif draws, the map's size, the last minute of frame times, memory and processor use, and the logs of the last two starts; the map itself only if you tick **Include the map**. You see every file before saving, and can open each one as it will be written: your home folder is written `~` and other accounts' names are left out, and nothing is sent from Massif. **Copy Summary** puts a few lines on the clipboard for your message. For slowness, **Start Recording**, do the slow thing, then **Stop**: the report then also has a timeline of every frame and of what took its time. After a crash, the dialog that offers your map back has **Report the Problem…** too.

**The 3D view shows the real blocks.** The 3D View and 3D Sculpt used to draw every block in one flat colour, so the blocks you painted, Conquest Reforged's purple tiles say, showed as plain squares. In the Terrain look each block now shows its own texture, from Minecraft and from the mods and resource packs read in the Blocks panel: grass, flowers and snow tint the top they grow on, trees show their bark and leaves, overhangs and caves are textured too, and the corners between blocks are shaded as the game's smooth light shades them. Far off, where a block is smaller than a pixel, it blends into the colour of its texture, so the land stays smooth without flicker. It is on in the Medium and High graphics presets; Low keeps the flat colours, and **Settings ▸ Graphics ▸ Game textures in the 3D views** turns it on or off in any preset (it also sets the player's view). Cherry and pale oak leaves are now pink and pale as in the game, where they used to come out green.


**Base trees, a sub-canopy and tree sizes, for forests as the Conquest Reforged team paints them.** A block has one base plant layer and one base tree layer: painting another over it takes its place, so two plants or two species never grow on one block. An object layer can now be a **sub-canopy** layer (Canopy ▸ Sub-canopy in its settings): it is painted beside the base trees instead of in their place, and its objects (hazel, holly, bushes) grow under their canopy, in the air the trees leave, never through a trunk or a crown; the Bushes and Azalea bushes of Packs are sub-canopy layers. The new **Tree sizes** tool (Decor group, and four swatches in the Layers panel) marks where bushes, small, medium or large trees grow: paint the sizes first, then one species over everything, and each spot takes that species' objects of the size marked, a layer's objects being split by height into four sizes. The rest of WorldPainter's layers also come with a `.world` now: caverns, chasms and caves are carved where they were painted, tunnel layers become levels, custom ground cover layers become terrains, and combined layers bring the layers they hold with their terrain and biome.


**Rivers meet the sea naturally, with sandy shallows.** A river dug with the River tool keeps gravel in the middle of its bed, but its shallows are now sand: the edges of the bed and the inside of each bend, where the current is slow, with a strip of beach at the foot of the bank there. At the sea it no longer ends against the coast: its channel goes on under the water, cut into the sea floor and down it, shallower and shallower until it fades into the floor, with sand on its floor and a fan of sand where it ends, the river's biome thinning out into the sea's. Its water meets the sea at its level (where it reached the sea over a beach as high as the water, its last stretch used to stand a block under the sea's surface), and the lakes and rivers it runs into keep their floor and water.


**One Layers panel, with a lock.** The Layers panel now lists every layer of the map by the slot of a block it paints: terrain mixes, ground covers (plants, Frost, Lava), trees and objects, the sub-canopy under the trees, then the tree sizes and the annotations, as the new page Layers of the guide explains. Each row has its eye and a lock: a locked ground cover or tree layer keeps its blocks, so painting another layer of its slot, or the right button, leaves them as they are until you unlock it — paint a new forest around the one you placed by hand without touching it. Its menu opens its settings in a dialog of their own (Settings…), and moves it up or down its section.


**Rivers shaped by the land.** A river dug with the River tool was the same channel everywhere: the same rounded bed, a width growing evenly from source to mouth, banks of one width. Now its shape follows the land: on gentle ground it is a little wider, over a flat bed with rounded sides and patches of clay where the water runs slowly; where the land is steep it is narrower and shallower, cut in a V. Its width wanders a little along its course, as a real river's does, and where it lies deep under the land around it, its banks open out into a valley sloping down to the water (up to 48 blocks wide) instead of the walls of a trench.


**Every block of a mod within reach.** The Blocks panel showed only a mod's whole blocks at first, and sorted many of its blocks under Other: a tester with Regions Unexplored found a couple of leaves and a few terrain blocks out of hundreds. A block whose name says nothing of its family is now sorted by how it is drawn (a mod's flowers and crops with the plants, its fences, doors and signs with the wood), a mod's whole blocks of ground (its grass blocks, dirts, muds, sands, ashes) go with the soils, plants show beside the whole blocks without ticking **All shapes**, and the search looks through every block and shape. With Regions Unexplored, 433 of its 835 blocks show at first instead of 214, and its 25 ground blocks are under Soil, sand and snow instead of none; with Biomes O' Plenty, 215 of 429 instead of 119; with Oh The Biomes We've Gone, 536 of 965 instead of 311. For a block nothing finds, type its id under the search, with its properties if it has any (`mod:block[axis=x]`), and paint it **As terrain** or grow it **As cover**: a block Massif has not read is written as typed and drawn in grey.


**One-block steps read on the 2D map further out.** With **Block steps** on (the default), the map showed each step of a block as a sharp line only close up, where a pixel is a block or less; a little further out it went back to a smooth shading where gentle slopes looked soft and their steps disappeared, as testers found. Where a pixel spans 2 × 2 or 4 × 4 blocks, the hillsides now keep their smooth light and each step draws its line over it, thinner and fainter the further out, as WorldPainter shows them. Turning **Block steps** off still gives the smooth look at every zoom.


**Underground pockets of gravel, clay or a mod's stone, painted with a brush.** The new **Underground pockets** tool (Decor group) lays blobs of other blocks in the rock under the ground, as WorldPainter's layer of that name: a pocket layer is made of blocks of your own, with their weights, and takes its share of the rock where it is painted, in pockets about its size across, between the heights you give it. The pockets stay in the rock: the grass and dirt of the ground over them, caves and water keep their blocks. **New pockets** offers gravel, dirt, clay, andesite, diorite, granite and tuff, or any full block of the game or a mod; the pockets show hatched over the map while the tool is in hand, and they have their own section in the Layers panel, with a lock. Ores grow in pockets of rock (andesite, granite, diorite, tuff) as in the rest of it, and the survival check and the Ores window count the pockets' blocks where the export lays them: a pocket of diamond blocks is caught as riches lying around. A `.world`'s underground pockets now come in as pocket layers of the same blocks, as frequent and as large, between the same heights.


**Rivers that wind like rivers.** The course of a river from the River tool could loop back on itself near its source, where its water had wandered round a shallow hollow before spilling out, and ran in straight lines and stairs along the map's grid where its way had been found from cell to cell. Its loops are now cut straight across (never over higher ground), its runs along the grid are smoothed, and on gentle ground it meanders gently, about half its width to either side over some ten times its width, without climbing out of its valley; the points you drag it through stay where they are, and the course shown before digging is the one dug. On "Continent and islands", a river that took 946 blocks to reach the sea, a hook of 400 blocks round a hollow near its source, now gets there in 483.


**Clearing and combining selections is easy to find.** Right-click the map or press Esc with a selection tool in hand to clear the selection, or press **Clear**, now right under the **New · Add · Subtract · Intersect** buttons of Tool Settings beside **All** and **Invert**. Shift or ⌘ (Ctrl on Windows and Linux) while dragging adds a shape, Alt or the right button takes it out, and the tool's hint and card say so. A click without dragging now really clears the selection in the New mode, where it used to select the block clicked. The keys that add and take out can be changed in Settings ▸ Keyboard.

**The tools' column is as wide in every workspace.** It was a little wider in Layout than in Sculpting and Painting, so the map's edge moved when switching between them. The three now give it the same share of the window, and a layout saved before is changed where its column was left as it came; one you resized by hand stays as it is.

**The map with Block steps is as bright as before.** Shaded block by block, the 2D map came out darker than the smooth shading of 0.6, the more so on hillsides: a step lit by the light was much fainter than a step in shadow was dark. A step of one block is now lit as much as it is shadowed, by the light of the slope it stands for, so the map keeps 0.6's brightness while every step still shows as a sharp line.


**The whole map's rivers, as natural as the River tool's.** Edit ▸ Whole map ▸ Rivers dug every river as the same channel, and painted gravel over its banks too, a grey band along both sides of every stream. Its rivers are now shaped as the River tool's: narrower and in a V down steep valleys, a little wider over a flat bed on gentle ground, their width wandering a little, their banks opening out into a valley where they lie deep under the land, and into the sea their channel goes on under the water, fading into the floor. Gravel and sand go only under the water (sand in the shallows and in the channels under the sea); the banks keep their grass.


**Combined layers: several layers in one stroke, as in WorldPainter.** The new **Combined layer** tool (Decor group, and the first section of the Layers panel) paints a forest's terrain, biome, ground cover and trees at once. Its settings name the layer of each slot it paints — terrain, biome, cover, trees, sub-canopy, tree size, underground pockets — and the share of the columns each takes, ferns over 60 % of them say, the same columns every time the brush goes over them. Each layer goes to its slot as its own tool paints it, locks included, so a block still holds one layer of each slot, and one stroke is one step to undo; the right button rubs out what it paints, the terrain put back as Paint terrain's right button does. A `.world`'s combined layers now come in as combined layers to keep painting with, with the layers they hold at their factors.


**Rivers on very large maps.** Edit ▸ Whole map ▸ Rivers drew no river at all on a very large map: a river needed half a percent of all the map's land to drain through it, and on a map of 44,544 × 33,536 blocks no valley gathers that much. On such a map a catchment of some 900 blocks a side is now enough (from 200 to 4,000 with the setting), and that map gets its rivers in about 80 seconds; maps of a few thousand blocks get the same rivers as before. Its export also no longer spends time settling water where there is none to see: on that map, whose water level lies under the ground almost everywhere, working out the water as the game would leave it took 27 seconds and now takes 3.


**WorldPainter's River layer comes in.** A WorldPainter map whose rivers were painted with its River layer lost them when opened in Massif: the layer was listed as not imported. It is now dug where it was painted, as WorldPainter's own export digs it: the water two blocks under the ground, the bed four to seven blocks under the water and shallower towards the edges, joining a lake or the sea nearby at its level. Exported, its ground and water match WorldPainter's own export to the block in 78 of 80 columns checked along a river (the other two a block apart). Its bed is Massif's rivers' (gravel, sand in the shallows, clay in patches) with the river biome.


**Clicking the Gradient brush again over the same edge paints the same thing.** A second click used to take the blocks the first one laid (moss, coarse dirt, the first terrain scattered past the edge) for a new boundary and spread the gradient further each time, eating a sand shore and painting the sea floor. The brush now finds the boundary between the gradient's first and last terrains only and paints only those two: its middle terrains are the transition it laid, a terrain it does not paint (a beach, a field) stays as it is, and so does the ground under water. It remembers the boundary it found, so clicking again over the same edge changes nothing, and a soft brush only fills in the rim its first click left half painted.


**The 3D view stays smooth on large maps.** On a large map with much water or many trees, each tile the 3D view drew in blocks cost the graphics card a call of its own, thousands of them a frame, and switching the 3D view between Terrain, Height, Slope, Biome and Relief rebuilt the map while the frames crawled: on a map of 16,384 blocks a side at the High preset, Massif 0.6 drew each frame of a switch in 21 to 29 ms on average, with stalls up to 70 ms, for 9 to 17 seconds. The 3D view now draws all those tiles in a few calls: the same frames take 2.7 to 4 ms (8 to 9 ms for the slowest twentieth), the whole map seen from afar draws in 11 ms instead of 22, and a map rebuilt for another colouring reads each of its tiles once instead of a dozen times, with a sixth less work for the processor. The Medium and Low presets, which keep a column every two blocks on maps that large, were smooth already and stay so.

**The map's sides show its section in 3D.** Seen whole from afar, the sides of a map in the 3D view took the colour of its tops, so a grassy map stood on tall green walls streaked with the colours of the grass above. They now show the land in section, as up close: the top block and the soil under it in a thin band, the rock down to y 0, the deepslate below, in flat colours or with the game's textures; a cliff seen from afar keeps its rock the same way. The small steps of a slope still blend into the grass far off, without stripes.


**WorldPainter layer files (experimental).** A custom layer exported from WorldPainter (Export in its menu, a `.layer` file) no longer has to be made again by hand: **Import WorldPainter layer…**, at the top of the Layers panel, reads several at once, and dropping them on the window does the same. Plant layers become ground covers with the same plants; custom object layers become object layers of their objects, Bo2 trees, schematics and structures read from the file, with their offset, frequency, random turn and density; ground covers become a ground cover of their blocks laid over the land, or a terrain of them where they take the place of the top of the land; underground pockets and combined layers (with the custom terrain written with them) become Massif's. A report says what each file became and what was not carried over: tunnel, floating and custom annotation layers, objects' collision, leaf decay and foundation settings, entities, a ground cover's edges and noise. Your map's own layers are never changed: a layer of the file with the name of one of yours comes in as a layer of its own. Also from `.world` files, old materials known only by their number (as in older custom terrains and ground covers) now come in as their block rather than as stone, and a custom object layer named like a tree of WorldPainter's tree pack keeps its own objects.


**Whole-map lakes and rivers that hold their water**

Edit ▸ Whole map ▸ Lakes no longer leaves its lakes a block above their shore with a wall of water around them: each lake fills its hollow exactly to its rim, block by block, in a bowl that deepens away from the shore, sand under its shallows and a sand beach where the shore is flat. Whole map ▸ Rivers no longer raises dams of land across its beds at the steps, leaves sand or gravel on dry banks, or one-block islands in its water; a lake it makes stands at most a block over the water beside it; its narrowest rivers are a quarter of the Width set, and the tributaries thinner than that are left out. The 3D views draw water as the game does: flowing water down each step of a river, its surface sloping, instead of a vertical wall.


**The 2D map shows where the 3D view is**

The small red cross in the map was only the world's origin (x 0, z 0) and did nothing, which looked like a broken marker. When a workspace shows the 3D view beside the map, the map now marks where the 3D view is, a dot in the theme's accent colour with a wedge the way it looks (ringed while walking as the player), following it as it moves; drag the dot to move the 3D view there. The origin stays as a small white plus in a dark outline, readable on any land and in every theme.


**A Massif menu on Windows and Linux**

Settings no longer hides in the View menu on Windows and Linux. A first menu, Massif, holds what the Mac's app menu does: About Massif, Settings… (Ctrl+,), a new Check for Updates… that asks GitHub at once and shows the answer, then Full Screen (F11, new too) and Quit (Ctrl+Q, which asks first when the map has unsaved changes). On a Mac, the app menu stays as it was.


**The map's brushes work again where you sculpted in 3D.** A stroke in 3D Sculpt, Smooth above all, made sculpted cubes of 16 blocks over the whole reach of its brush, most of them holding nothing of their own, and each kept its cube as it was: the ground changed there later by a brush on the map, or flattened over the whole map, did not show, and islands of the old land stood where no brush seemed to do anything. Strokes in 3D now keep only the cubes they change, a brush on the map that moves the ground under sculpted matter takes it along, and a map opened lets go of the cubes that hold nothing, saying how many (on a map smoothed in 3D for minutes, 9,643 of its 11,337).


**A stroke no longer stops Massif when something else changes the map under it.** Smoothing in 3D Sculpt for a while could end on "History::begin was not called": while a stroke was held, something else closed its step to undo (an undo, a selection made with Esc, ⌘A or ⌘D, a task's or the terrain graph's result put in place), and the stroke's next dab had no step to record into. A stroke now notices and records the rest of itself as a step of its own, tasks finishing during a stroke wait for it to end, and an edit with no step open is recorded in a new one rather than stopping the app. When a frame does stop on an error, the stroke it cut short is taken back, in the map and in the copy Massif keeps of it, so that neither holds half a stroke.

**The 3D views say why they show no textures**

Up close at High, the 3D views could turn into flat colours, a square a block, with nothing to say why: Massif had not found Minecraft to read its textures from, or the graphics card could not draw them. Massif now also looks for the game where Prism and the Modrinth App keep it on Windows, macOS and Linux; when it still finds none, or the graphics card fails, the views keep their flat colours and Settings ▸ Graphics says why under Game textures in the 3D views, as does startup.log.


**Rivers that widen where valleys join them**

A river dug with the River tool widened evenly from its source to its mouth, whatever the land around it. It now widens as the land draining into it grows, found the way water runs over the ground around its course: little along a stretch that gathers nothing, over some thirty blocks where a valley joins it, as wide as Flow sets at its mouth. A lake it fills now stands at or under the lowest point of its rim, never a block over it.


**Fly through the ground into caves with Ghost.** 3D Sculpt's Player has a third way to move beside Walking and Flying: **Ghost**, chosen at the bottom right of the view or with G (its key can be changed in Settings ▸ Keyboard), flies through everything, as the game's spectator mode does, to go into caves, under overhangs and along tunnels and sculpt or paint there. With your eyes in the ground the view sees through it, its edges darkened and **In the ground** said in the bar, to the air beyond and the walls and floor of the caves there, and the cursor and the brush work on the surface shown. The flight speed is Ghost's too; G again flies out, from the first air above if you are in the ground.

**3D Sculpt works with the tools of the Tools panel.** Its own Sculpt, Smooth and Paint buttons are gone: it uses the tool chosen in the Tools panel, with its Tool Settings and Brush Settings, exactly as the map does, and its workspace now shows those three panels beside the view. Raise / Lower sculpts in 3D at its own speed, into overhangs and caves; Smooth smooths exactly as on the map (the same heights from the same stroke, the brush's shape, a stamp too, only shaping its falloff), its outline laid on the land over exactly the columns it takes, where it used to mark a different, jagged shape and leave the slopes in steps; Paint terrain paints the columns and the matter sculpted there; the Gradient brush, Paint biome, covers, objects, the other layers and the height tools act on the columns where the cursor points, and the Eyedropper, Flood and Drain where you click. A tool of the map only, a selection shape say, says so at the top of the view, where the buttons then turn and move the view. The top of the view names the tool in hand and the bar along the bottom of the player's view lists what its buttons do. A 3D Sculpt workspace laid out before gets the new panels once, unless you had given it the Tools panel yourself.


**Block palettes: new maps of Conquest Reforged's blocks, or of your own.** A tester asked to generate a world straight away with Conquest Reforged's blocks rather than the game's. The New map settings now have **Blocks**, a palette for the terrains: **Vanilla**, **Conquest Reforged** (its grass blocks, loamy dirt, limestones, sands, gravels, pebbles, snow over icy limestone and glacier ice, several of each mixed in patches as Conquest's own terrain is, from the lists Conquest writes for WorldPainter), or one of your own. The surface the generator lays by height and slope follows it, and so do beaches, river and lake beds, snow and the other natural terrains. **Edit palettes…** makes your own: duplicate one, or make one from the open map, then give each terrain its layers and blocks with their weights, picked from the game's and the mods' blocks or typed by id, and set the rock where caves are carved and ores laid. **Blocks** in the Info panel makes a whole map of another palette at once, in one step to undo, and the map keeps its palette.


**A closed 3D view no longer slows the map down**

On a huge map, closing the 3D view left it building the tiles of the whole map in the background, on nearly every core, for a minute or more: the 2D map stayed slow after it. A 3D view out of sight now stops building at once, and after 20 seconds gives back the memory it holds on the graphics card; opening it again builds what it shows. Its building threads are also fewer on processors with many cores, and on Windows they run below the interface's priority.

**A map opened is always in view.** Opened from the home screen, the recent maps or a backup, a map could show as a black background: framed while the map view had no room yet, a few points high, it came out at 1 %, and a drag at that zoom took the view thousands of blocks away. The map is now framed once its view has room, and framed again when the view grows before you move it. **View ▸ Fit the whole map**, the Home key (in Settings ▸ Keyboard) and the button by the zoom bring the whole map back into view at any time.


**No more giant lakes over whole maps**

Edit ▸ Whole map ▸ Lakes and Rivers could flood a wide hollow of a generated map into a lake hundreds of blocks across. A lake now covers at most a 64th of the map's land (64 blocks a side at least; with Rivers, four times more or less with the Lakes setting): in a wider hollow, its water stands lower, a lake in the bottom of the hollow, still held by its rim. A hollow almost flat all over stays whole.


**Real coasts, lagoons and lakes come out right**

Edit ▸ Relief of a Real Place and New World from a Real Place made low coasts a wide sand plain dotted with square pools, left rectangles and straight seams in the sea and on some capes, and painted all the water as plains. The coastline now follows a smooth line through the elevation data (which swings either side of 0 m along a coast), the beach is a narrow strip, and the sea floor deepens from the shore with no rectangle of the data's sources showing; where fine data sits in rectangles over a coarse fill, as along Sweden's coast, the fill takes the fine data's coast. Lakes the data gives flat are water at their own level. The sea gets ocean biomes (deep where deep, warm or cold by latitude), lakes and rivers river, the sand beach. A tile the server does not send is asked for again, then made from coarser data with no seam, and the status bar and the log say how many.


**Rivers down a slope run in a valley, not down a staircase**

Down a moderate slope, a river dug with the River tool (or Whole map ▸ Rivers) stood in box-like pools from step to step, its banks a staircase of grass ledges on both sides. It now runs down in rapids, a block at a time, its banks sloping down to it as one smooth valley along the whole run. Pools and falls are kept for really steep ground (a grade of some 30 %), fewer and rounder, and the banks ramp down past each fall instead of stepping.


**Flood anywhere, warned first**

Clicked with the Flood tool on a spot that is not in a hollow (a slope, a hilltop, flat ground), Flood refused. It now asks: made to stay a block over the spot, the water would spread wherever the land lies lower, and the question says over how many columns and up to what level, with **Flood anyway** to do it (one step to undo, inside the selection when there is one). **Warn before flooding beyond a hollow**, in Tool Settings and on by default, can be turned off to flood at once.


**Every mod's blocks the same way.** The Blocks panel now finds the instances installed here with any mod that has blocks, not just Conquest Reforged, and lists those not read yet under "Mods with blocks in your Minecraft instances", each with its mods' names and the version it plays; Use reads it in one click. The Blocks menu (Info ▸ World, and the New map settings) lists Vanilla, the palettes of the mods read for this map, and your own: a mod's palette, such as Conquest Reforged's, is offered only once its blocks are read. Mod palettes are data files shipped with Massif: besides Conquest Reforged's, Biomes O' Plenty, Regions Unexplored and Oh The Biomes We've Gone now have one, and the guide says how to write one for any other mod. The Experimental badge beside "Import WorldPainter layer…" stays on one line in a narrow panel.


**Flood raises and lowers water a block at a time**

Clicked on a lake, Flood now raises it by one block, over the shore a block above it, and asks first when a block more would spill over the rim of its hollow. Its right button lowers the lake clicked by one block, leaving the shore it uncovers as the ground was, until the last layer goes, instead of draining the whole lake at once; Shift + right click drains it whole. Held down, either button keeps going at a steady pace, 6 blocks a second by default (**Hold speed** in Tool Settings), up to the rim or down to the bottom, with the 2D map and the 3D views following, and the whole press is one step to undo.


**The world's origin no longer looks like a pointer**

The small white plus at x 0, z 0 on the 2D map was taken for the pointer. It now shows only with the tile and chunk grid, smaller and fainter.


**The 3D view of a huge map shows at once, never black**

Opened on a very large map, the 3D view used to show a large flat black shape until its tiles were built, and took about ten seconds to show the whole map. It now shows all of the map within about two seconds, from what the 2D map has already read, then refines it from near to far; a part not built yet is never drawn black. The note suggesting a lighter graphics preset no longer appears while the tiles are being built, only when the 3D views stay slow; its button applies the preset and its × stops the suggestion for good.


**One clear choice for the water's height, and three water tools that look like what they do**

The Water brush and Flood each take the water's height from one choice in Tool Settings, **Water height**: **Where I start** (the brush fills to the height where each stroke starts; for Flood, **Where I click**: the hollow up to where it would spill), **Sea level**, or **Fixed**, with its level shown only in that mode, and a line under it saying in plain words what will happen. Over the map, a tag by the cursor says the level the tool fills to (**Fills to y 74**) or why the ground stays dry (**Dry here: the ground is at or above y 62.**). The fixed level is the water's level, not a limit: the only limit is **Height limit**, folded apart with its state in its title. Settings from before carry over (From the click on is Where I start, off is Fixed at the same level). The Drain tool is gone: Flood's right click lowers water a block and Shift + right click drains it whole, and a Drain saved in your settings becomes Flood. The Water group is now the Water brush, Flood and River, with new icons for the Water brush (a brush and a drop) and Flood (a hollow filling up).

**Massif's Discord**

Massif now has a community server on Discord. **Help ▸ Join the Discord…** opens it in your browser, to ask a question, show your maps or share ideas, and **Help ▸ Report a Problem…** links to its **#bug-reports** channel, beside GitHub's issues, as the place to send the report.


**Import mask**

Edit ▸ Import mask… paints an image onto the map, as WorldPainter's Import mask: the annotations (each colour of the image becomes the nearest of the 15, or one colour where it is drawn), any layer (ground covers, trees, under the trees, pockets, tree sizes), a terrain, a biome, water or the height (a heightmap with its offset and scale). The image lands at the world's origin or fitted to the map, with a scale and an offset, shown over the map small before importing; a grey is on from a threshold or a strength scattered over the columns, from black to white or the image's own range, inverted or not, black leaving the map as it is; Replace, Add, Max or Min say how it goes with what is painted. Locked layers keep their columns and the import is one step to undo. PNG, TIFF, BMP and JPEG, grey, colour or 16-bit, are read; large images stream through (16,384² in about 4 s). The image can stay on the 2D map as a guide to trace over, at an opacity, never saved nor exported.


**Every panel fits a narrow window, in every language.** In a small window, or with the sidebar dragged narrow, texts and controls ran past the right edge of their panel and were cut off: Info's name and seed fields, the River's bed, the Blocks panel's buttons, the level buttons, a ground cover's plants, the Road's lists, the render settings, and long titles in German, French, Spanish or Portuguese. Panel titles, settings names and lists now shorten with an ellipsis (whole on hover), buttons go to the next line, and the map's name in the top bar no longer runs over the toolbar's buttons.


**Regions out and back, several masks at once**

File ▸ Export Region… writes a part of the map (the selection, the whole map or blocks typed in) as images of 1 pixel a block: a 16-bit heightmap, an image for each terrain and layer found there, and on demand the biomes, the water and the annotations, with a region.txt that says where it lies. Edit ▸ Import Mask… takes several images at once, each with its own target, all in the same place and as one step to undo; given the images of a region, it puts them back where they came from and gives each the target its name says. A heightmap of a part of the map can fade into the land around it over a number of blocks, without a cliff at the seam.


**Flood stops at the top of the world.** Held down on water with no height limit set (and Warn before flooding beyond a hollow off), Flood raised the water a block at a time for as long as the button was held, on past the top of the world where the game can place no block. It now stops there, and a click on water already at the top says so.


**Dialogs fit a small window.** In a window under about 1,200 points wide or 700 high, the Ores window and Settings ▸ Keyboard ran past both sides of the screen, their Done button out of reach, and tall dialogs such as Real terrain lost their title and their buttons past the top and bottom. The Ores window and the keyboard's columns now take the room the window has, the keyboard's buttons go to a second line, an ore band's settings wrap, and a dialog taller than the window scrolls.


**Search fields keep their text inside.** In the Blocks panel and every other search field (Terrain, Biomes, Packs, a ground cover's or a palette's Add a block, Settings ▸ Keyboard, the help, the graph's node search, the ores' biomes), the start of a long text being typed slid under the field's rounded left edge, and the grey hint sat a little high. The magnifier is now drawn inside the field on its own, the text starts after it and is cut there as it scrolls, and the hint is centred top to bottom. Reported by Fenrir.


**Biomes of mods and data packs.** Once a mod is read in the Blocks panel, the Biomes panel lists the biomes the game, its mods and its data packs define (Regions Unexplored's 78, say, and the instance's data packs), grouped under each mod's name with their own colours, and Auto biome's rules offer them for each kind of land; in the 3D view, grass and leaves take each biome's colours. Any biome can be typed by its id (`terralith:moonlight_grove`) for a mod that is not read here. The export writes them by their ids, so the game shows them with the mod installed. A mod's profile can also give a terrain of one of its blocks a biome (Regions Unexplored's peat mud makes a bayou). The Blocks panel shows more of a mod's plants and ground at first: Regions Unexplored's duckweed, clover, leaf litter, ivy, tassels, dusktrap and hyacinths, and its paths and farmland, which were only found under All shapes.


**Fields and buttons read cleanly in narrow panels.** The Blocks panel's search now takes the panel's whole width, with more room after its magnifier, and the block-id field and its two buttons no longer run past the panel. Buttons such as Import WorldPainter layer…, New combined layer, New cover or Add mods… no longer fold their words onto two lines inside their outline: they keep one line, going under the button before or, in the narrowest panel, cut with an ellipsis (the whole name on hover). The text of every field now sits in its middle, top to bottom, where it sat a point and a half high.


**Ridges behind the home screen**

The home screen now shows, by default, ranges of mountains seen from afar in the colours of your theme instead of a picture: six jagged crests over dark land, one in front of the other, grey with sparks of the accent and white-hot near a large glow of the accent low on the right, as of a sun gone down, under a clean dark sky, all made of the same square dots as before. They drift slowly, the nearer faster, grow quieter where the settings are written, and stop when the window is behind another one. In high contrast only the crests are drawn. Settings ▸ Appearance ▸ **Animate the background** keeps them still, as Reduce motion does. Dropping the pictures makes the app about 18 MB smaller.


**The map's status line no longer runs under its zoom buttons.** In a narrow window, the line under the map saying where the pointer is (its height, terrain, water and biome) was drawn under the zoom slider and buttons at its right. It now stops before them, cut with an ellipsis, the whole line on hover.


**3D Sculpt uses the brush of the Brushes panel**

3D Sculpt no longer has a brush menu of its own: it shapes with the brush picked in the Brushes panel, at the size, intensity and rotation of Brush Settings, exactly as the map does, and a brush picked there is 3D Sculpt's at once. The top of the view shows the brush with its size and intensity; a click on it shows the Brushes panel, which the 3D Sculpt workspace now has under the map. A brush larger than 64 blocks of radius still shapes 64 in 3D, as before: the size shows in the accent, and Brush Settings says so under Size while 3D Sculpt is shown.

The brush also faces the way the land faces over its whole area rather than the face of the one block under the cursor: on a slope of one-block steps it no longer turns on its side when the cursor is over a step's riser. Raise / Lower works straight up on gentle slopes, on the same columns as on the map, and along the surface on cliffs and in caves; Paint terrain shows the columns it paints.


**Rivers keep to the way you give them.** A river laid out with the River tool could run far from the points it was dragged through: let go, its way was worked out again and could take another valley than the one shown, up to a hundred blocks off on steep land; between two points it could wander far from the line joining them; and the bed dug missed the points dragged by up to eleven blocks. Now it goes through every point dragged and ends where you clicked, keeps near the line between them, takes the valley shown while dragging, and digs what was shown.


**A real place in the blocks of your choice.** Edit ▸ Relief of a Real Place… and File ▸ New World from a Real Place… now have the Blocks menu of the New map dialog: Vanilla, your own palettes, and those of the mods whose blocks are loaded, such as Conquest Reforged. A new world from a real place is made of the palette chosen. Into an existing map the menu starts on the map's palette; picking another one switches the map's palette along with the relief, and one undo takes both back.

**The 3D View's wheel brings you right down to the land.** Turning the wheel in the 3D View came closer to the point the view turns about, which on a large map is high over the land: the view stopped tens or hundreds of blocks over the ground and could not come nearer. The wheel now flies toward the land under the cursor, down to a few blocks over it whatever the size of the map, slowing as it nears it, and the view then turns about that point; over the sea it stops at the water's surface instead of going under it. Alt + wheel comes closer around the point the view turns about, as the wheel alone did. Reported by Chonky cow cat.


**Flood raises the water you click, whatever the Water height**

A click with Flood on a lake, a river or the sea raises it a block, and holding the button keeps raising it, whatever Water height is chosen: Where I click, Sea level and Fixed now only set the level of a new fill on dry land. Before, with Fixed at y 63, a click on a lake at y 63 did nothing and told you to switch to Where I click, although the height limit was off. The tag by the cursor says what the click will do, "Fill to y 63" or "Raise this water to y 64", and the only stop is a real one: "Height limit y 80 reached" when the limit is on, or the rim of the hollow when the warning is on.


**Every block up close in the 3D views of huge maps.** On a map too large for the graphics card to hold every block, the 3D View and 3D Sculpt drew it with a column every 2, 4 or 8 blocks even up close, untextured blocks several wide where the player sees one. Once the eyes come low over the land, the views now draw every block, with the game's textures, over about 3 km around them, ready a second or so after you stop, and again as you move on; the rest of the map is drawn as before, and the first view of the whole map still comes within two seconds. Reported by Chonky cow cat.


**Even margins in the panels' headers, and messages that stay off the panels**

The commands in a panel's header sit on its middle line and follow the panel's rounded corner, their text lined up with the panel's content; the "…" menu stays inside the panel's corner even when the header is too narrow for everything, what does not fit fading out before it instead of pushing it over the edge. Messages now show over the bottom right of the map, above its footer, instead of over the Levels and Info panels. The names of settings beside sliders and menus (Speed, Size, Edit, Name…) start at the panel's edge like the rest, instead of floating in the middle of their column, and the map's name in Info ends where the other fields end. The tag by the cursor over the map folds a long note and keeps clear of the map's edges.


**Relief of a Real Place and Caves fit a low window.** In a window under about 760 points high, the bottom of the Relief of a Real Place dialog and of the Caves dialog, their Apply, Carve and Cancel buttons included, was below the window, to be scrolled to. The real place's map of tiles and preview now shrink to the room there is, and Caves lays its settings in two columns, so that both dialogs show whole, buttons included, down to a window 640 points high.


**Terrain, World, Render: the sides in the order of the work**

The switcher at the top left now reads Terrain, World, Render, in the order a map is made: its relief generated, then edited, then shown. Render, marked Beta, is the side where Massif 2.0 will make path-traced images of your map, with the game's textures under a real sky; until then it says what it will be. Each side still comes back on the workspace it was left on, and the layouts you saved are kept as they were.


**Choose the home screen's background**

Settings ▸ Appearance ▸ **Home background** offers four backgrounds, shown alive in a picture above their few settings: **Ridges** (the mountains under a glow, made of dots, still the default, now in five palettes, with their height, glow and number of ranges), **Waves** (smooth bands of colour that rise from the foot and melt into each other, as at sunset), **Pixel** (the same waves in large square pixels) and **Prism** (crisp columns of colour drawing a crest, a valley, a tide, a slant or a lens, that expand, gather or breathe). Waves and Pixel come in six palettes, among them one that follows your accent colour, and Prism in six of its own; each palette shows its colours beside its name. Waves can be broader or softer and rise from any side. In the light theme they turn to calm pastels, and over Waves, Pixel and Prism the new map's settings sit on a solid surface. They look right without touching anything, keep the words over them legible in the light theme, the dark one and high contrast, cost almost nothing, and stand still with Reduce motion.


**A river never runs into a lake that stands higher than it.** A river let go at a spring with the River tool fills the hollows on its way with lakes; dug wide and deep (a large width, flow, depth or erosion), its water lay several blocks under the land, so it reached a lake from below: the lake stood up to seven blocks over the river that fed it and spilled back into its channel, its water rising downstream. Above a lake it crosses, a river now stands at the lake's level at least. A branch, a river laid out from water already there, never stands over the river it leaves either.

**No more pit where a river runs off the edge of the map.** A river dug with the River tool that ran off the edge of the map took the land past the edge for the bottom of the world: its water dived over its last blocks and its bed was dug into a pit at the edge, down to y 14 for a narrow river on a plain. It now keeps the level of the land at the edge.

**Water stays still in the game along the edges between tiles.** The export works out the water of a map 128 blocks at a time; where a river or a lake crossed the edge between two such tiles, each side was worked out without what the other wrote, and the first block a player changed nearby set the water moving there: flowing water evened out, and sources appeared (up to 9,000 blocks on a plain crossed by a wide river). The tiles are now made to agree along their edges before the world is written.

**Lowering the shore of a lake widens it.** Lowering, flattening or smoothing the land beside a lake or a river under the level of its water left a dry hole beside it, which the game then filled with running water. The water now flows into the land lowered beside it, across everything the stroke lowered.

**WorldPainter's River layer keeps its water in its bed on a slope.** Painted across a hillside, the River layer's water stood over the lower bank and ran out over the land in the game; the bank now rises back to hold it, or the water goes down to what holds it.


**Smooth terrain.** Edit ▸ Smooth terrain… builds the top of the land in partial blocks when the map is exported, following its precise height instead of whole blocks: layers by eighths, slabs, stairs facing each step (inner and outer ones in the corners), vertical slabs at the foot of cliffs and corner pieces, each from the block painted there, of the game or a mod. One switch turns it on for the whole map, and the smoothing follows the terrain: repaint grass as sand and its pieces change with it, with no layer to keep in step by hand. The page sets the pieces each terrain may use; the defaults come from the game and from the mods' profiles, Conquest Reforged's giving its soils layers and its rock the whole range of its models. Pieces in water are waterlogged, and the 3D View shows them. The Smoothing brush turns it on or off in places, or lays a slab of your choice. Asked for by Jack, Fenrir and the builders of Conquest Reforged maps.


**The theme button is gone from the title bar**

The sun and moon button at the right end of the title bar is gone. The theme follows the system unless you choose Light or Dark in Settings ▸ Appearance or in the View menu, and a theme you had chosen with the button is kept. The right end of the bar stays free, for a button to come.


**Flood puts water where you click, and the River tool's points stay where you put them**

Flood's Where I click, now what Flood is set to until you pick another height, puts water wherever you click: in the hollow under the click, or, on a slope or a hilltop, in the hollow the water runs down into, shown by the cursor with a ring before you click; puddles of a few columns are run past, and where the water would run into the sea or off the map, it fills the nearest hollow around the click. With Fixed or Sea level under the land clicked, it fills that hollow instead of saying "Dry here", and says so. Only where no hollow is near does it still ask how far to flood. The River tool adds a point exactly where you click, at the end, and never moves the points already laid: before, a third click moved the end instead of adding a point. A click on the river puts a point between the two that stretch joins, the points are numbered, a click on a handle without dragging leaves it where it is, a right click takes a point away and the others stay, and a quick click on a slow frame is no longer lost. A click on Dig river or Cancel in the bar over the map digs or drops the river instead of going through to the map and adding a point behind it (Build road and Cancel too, and the 3D view's walk bar), and the messages at the map's corner stay above that bar, where they covered Cancel.


**WorldPainter's scripts run in Massif**

File ▸ Run Script… runs a WorldPainter JavaScript script on the open map as it is: its height maps and masks, layers (WorldPainter's own and `.layer` files), terrains and custom `.terrain` files, filters, and worlds made from height maps, saved and exported. The dialog asks for the script's parameters, shows what it prints and the line of an error, has a progress bar and Stop, and the whole run is one step to undo. On the command line, `massif-cli script my.js arguments…` runs one too. Scripts give the map WorldPainter gives, checked column by column against WorldPainter itself, and fast: 600 masks on a 4096 × 4096 map take 8 seconds, where WorldPainter takes 6 minutes. What Massif does not do yet stops the script with "… is not supported yet". A script may only use files in its folder or ones you give it, and has no network. See docs/scripting.md and "Coming from WorldPainter scripts".

**Scripts in Lua, Massif's own API**

Besides WorldPainter's scripts, File ▸ Run Script… and `massif-cli script` run scripts written for Massif itself, in Lua (Luau): the open map is `massif.map`, or open, create, save and export maps; read and write rectangles of columns at once (heights, water, terrains, biomes, layers, annotations); paint masks from images in Massif's own terms with `map:import_mask` (600 masks on a 4096 × 4096 map in under 3 seconds); run Edit ▸ Whole map's passes (erosion, rivers, lakes…) with `map:whole_map`. Lua scripts run in a sandbox: no files but those they may use, no network, no programs. It is the API Massif's plugins will be written with. See docs/scripting.md.


**Glass has its textures again with Minecraft 26.1 and later.** From 26.1 the game writes the texture of glass, stained glass, glass panes and a few other see-through blocks in a new form that Massif did not read: with 26.1 or 26.3 these blocks had no texture and showed grey. They are read again, and marked see-through; older versions of the game read exactly as before.


**The 3D views no longer crash or freeze on large edited maps.** On a map too large for every block, a tile wholly covered by a level or an overhang (none of its columns drawn by the ground's tracer) closed Massif as the 3D view built it ("index out of bounds"); such columns are now drawn as rock at that scale. And the 3D views no longer hold the window still for seconds after long editing: what they copy of the map to build from is prepared away from the window.


**Brush previews stop at the edge of the map**

With the pointer near the edge of the map, the hatching of Auto biome and Auto paint, the brush's strength, the colours of a noise and a selection's marching ants were drawn over the dark void round the map as well. They now stop cleanly at the map's edge, on maps of any shape; only the brush's outline goes on over the void, faintly, so that its whole size still shows.


**Massif in Russian.** **Settings ▸ Appearance ▸ Language** now also offers Русский, and Massif picks it by itself on a Russian system. The whole interface is translated, with the names Minecraft gives its blocks and biomes in Russian, and counts take Russian's own forms (1 блок, 2 блока, 5 блоков). Every panel, dialog and menu fits the smallest window in Russian too. The help and the online guide stay in English for now.


**At home from WorldPainter.** The first start asks "Coming from WorldPainter?". Yes lays Massif out as WorldPainter: a new WorldPainter workspace with the map big in the middle, the tools on the left and Terrain, Layers and Brushes on the right, WorldPainter's keyboard shortcuts (⌥M for Raise Mountain too), and a tour of eight steps, "Where are my WorldPainter tools?", that lights up where your .world files, height brushes, terrains, layers, water, selections and export are, then what Massif adds. The workspace is the last tab of the World side for everyone, the tour is in the Help menu, and each tool's card says what WorldPainter calls it. docs/coming-from-worldpainter.md and the help map every WorldPainter feature to its place in Massif.

**Render (Beta): the map path-traced, and saved as images**

The Render side now draws the open map path-traced on the graphics card: sunlight and skylight bounce off the land, shadows are soft, water mirrors the sky and shows the floor of the shallows, and glowing blocks (glowstone, lanterns, torches, lava…) light what is around them, with the game's textures and models of slabs, stairs, fences, plants and the rest. The map is built as an export would write it, nearest the view first, and the image grows clean while the view stays still. A look to start from (Clear noon, Golden hour, Foggy morning, Night…), the time of day and the season put the sun; haze, fog with shafts of light, clouds and a sea around the map set the air; a lens gives a depth of field (Shift-click to focus). **Save image…** draws the view at its own size, in HD, 4K or 8K, to the samples a pixel asked for, with its progress and Cancel, and writes a PNG.

**Each 3D View shows its own mode.** Several 3D View areas no longer all follow one another: each has its own mode (Terrain, Height, Slope, Biome or Relief), its own water switch and its own camera, so one view can show the land in Terrain while another shows its slopes and a third its biomes. Each area is remembered with the layout and opens again as it was left, a duplicated workspace keeps them, and a new 3D View opens in Terrain, looking where the first one does.


**A tidy list of your instances' mods**

The Blocks panel's **Mods with blocks in your Minecraft instances** shows each instance on one row, with its loader, the version of the game it plays, how many mods with blocks it has and **Use**, instead of every mod's file name in one long paragraph. Click a row to unfold its mods, one a line, by the names they give themselves (from `mods.toml`, `fabric.mod.json` or the `mcmod.info` of 1.12.2 mods), or their file names without versions and loader tags, with their ids and how many blocks they have; hover one for its jar's file name. A search finds instances and mods by name, id or file, and a modpack of hundreds of mods stays quick to scroll.


**The 2D map no longer shows black squares zoomed out, and shows the pointer**

Zoomed out on a large map, a square or two of the map could stay black until you zoomed in: a part of the map drawn while the tiles it needed were being dropped from memory was drawn with holes, and kept so. It is now always drawn whole, and a part not drawn yet shows the plain background rather than black. The pointer over the 2D map is now the crosshair you chose in Settings ▸ Appearance (dot, cross, circle or Minecraft's plus), white in a dark edge that reads on dark forest as on light sand, stronger in high contrast, in place of the system's thin black crosshair that was lost on dark land; with None, the system's crosshair stays.


**Maps taller than Minecraft's own height keep it in 26.1, 26.2 and 26.3**

A map exported for Minecraft 26.1 or later with build limits past Y -64 to 320 opened cut at 319, as if its height data pack were not there: the game refused the pack, whose overworld lacked a setting 26.1 made required, and offered to open the world without it. The pack now holds each version's own overworld with the map's limits (1.21.11's sky, fog, music and beds kept too), and Minecraft 26.3, 26.2, 26.1.2, 1.21.11 and 1.21.8 load it: blocks stand up to the map's top.


**Floating panels, and the Render side in panels with a timeline**

Any panel can float: **Float** in an area's **…** menu takes it out of the layout into a window of its own over the window, moved by its title and sized by its corner; **Dock back** puts it back, or drag its title with Shift onto an area to dock it there. Floating panels are kept with their workspace. The Render side (Beta) is now made of panels and workspaces like the other sides: **Render Viewport**, **Sun and Sky**, **Camera**, **Render Output** and **Timeline**, in the workspaces **Still** and **Animation**, each area swappable, splittable and floatable, and in a **Render** section of every area's chooser. The **Timeline** keeps keyframes of the camera and the hour, saved with the map: scrub it and the view follows a smooth path between them, or play it.


**Exports onto a USB drive from a Mac open as made**

On a drive formatted for Windows (exFAT or FAT, as most USB drives and SD cards come), macOS writes a hidden "._" file beside every file it writes. Minecraft read the one beside the height data pack's overworld as a part of the pack, failed on it, and opened the world without the pack, cut at its own height. The export now removes those files from the world it writes, and from the data packs it copies in: a world exported onto such a drive opens with its height.


**Ground covers show on the map as thick as they grow, at an opacity of their own.** Zoomed in, a cover at 100 % density took the colour of its plants, the green of grass over grass, and seemed gone, while at 0 % it stood as a solid colour. Its colour now shows in full wherever something grows and lighter where the ground stays bare, so the denser a cover, the more it shows, close up and from afar. Each cover has an **Opacity** beside its colour in its settings (50 % as before): how strongly that colour shows over the ground. The 3D view still shows every plant in its own colour.


**Shapes sculpted in 3D stay when the map's brushes move the land around them.** An overhang, an arch or a cave built in 3D Sculpt went at the lightest click of Raise, Lower or Smooth beside it on the map, and under Smooth in 3D Sculpt, which smooths as the map does. What was sculpted now keeps its shape and rides on the ground under it: it rises or sinks by the whole blocks the land moves there, and the land the brush moved shows all around it. Each stroke is still one step to undo.


**Reference images to trace over**

Pictures can be laid over or under the 2D map to trace over, as WorldPainter's overlay (Edit ▸ Add Reference Image…, or drop a picture (PNG, JPEG, WebP, BMP, TIFF or GIF) on the map). Each is moved, scaled and turned with handles on the map or typed in (its middle, blocks a pixel, rotation), faded, shown or hidden, locked, and set over the map or under it, the map then faded over it. There can be several; they are saved with the map, found again beside it when moved with it, and never exported. A large picture stays smooth at any zoom: it is kept on the graphics card with mipmaps.


**Diorama (Beta): the map from above, as the game shows it**

A new view, **Diorama**, in the **View** section of every area's chooser, shows the map from straight above block by block with the game's textures: the trees, plants, houses and other objects an export would place, the water over the shallows, and relief light and shadows so slopes, cliffs and valleys read. Drag to pan, scroll to zoom down to the blocks, **R** to turn the view, **Space** to recentre; **C** shows the caves under a height moved with **Page Up** and **Page Down**. It sits beside the 2D map, floats, and follows your edits as you paint.


**Import mask: placing the image is precise**

In Edit ▸ Import mask, the Offset sliders no longer jump tens of thousands of blocks at the slightest move: they span the map, from where the image just touches one edge to where it touches the other, a block a step, and any value typed in is kept exactly. Scale spreads in ratios around the scale that fits the map and a block a pixel, and keeps the image's middle where it is. The image can be dragged on the small map with the mouse, and nudged with the arrow keys, a block a press or 16 with Shift. The Offset row is named in full.


**Fixes from the fifth beta's reports**

New mix in the Layers panel makes a mix at once, listed and chosen, its name ready to change. Alt + click picks what is under the cursor, as WorldPainter's eyedropper does: the terrain, or the biome, ground cover or tree layer of the tool in hand, on the map and in the 3D view (Alt with the left button no longer does the tool's inverse: the right button does). In a layer's settings window, Base and Sub-canopy answer the click again while Tool Settings shows the same layer. The right button of a tree layer, a ground cover or a pocket layer rubs out that layer alone, no longer every one of its kind under the brush. On Windows, the game's jar is looked for on every drive and beside the mods chosen (a CurseForge instance on D: or E:), so that Add mods… and Instance… read their blocks. Picking Paint biome shows the map's biomes and Paint terrain its terrains, the view coming back after (Settings ▸ Appearance). Test Export… asks which part of the map to try: the selection, around the view, or blocks typed in.


**Floating panels in windows of their own**

**Float** in an area's **…** menu now opens the panel in a real window of your system: move it anywhere, onto another screen, and size it as any window; the map, the 3D View, the Render Viewport and every other panel work there as in the layout. **Dock back** in its **…** menu puts it back, and so does closing its window. Floating panels are kept with their workspace and open where you left them, on a screen there is if theirs was unplugged.


**Import mask keeps the image as a reference image**

Import mask now leaves the imported picture on the 2D map as a reference image, exactly where it landed, so you can see the source under what it painted. It is on by default, at the opacity you set, and can be turned off with "Keep the image as a reference image". It is kept with the map like any reference image, never exported, and the map's Reference images button shows, fades, moves or removes it. It replaces the guide that was shown only until the map was closed.


**The Render side is as bright on screen as the images it saves**

The Render Viewport showed its image much darker than the PNG that **Save image…** writes from the same camera: the sea nearly black, the land dull. It now shows the same colours as the saved image.


**A flood never stops halfway.** Flood changes up to 67,108,864 columns (a square of some 8,000 blocks a side), and it used to stop wherever it was once it reached them: on a large map, a flood that ran out over low land or the sea, a held raise past the rim of a lake, or a Shift + right click on a sea that large left the water it had laid standing cut off where it stopped, a box of water with sheer walls over the land and the sea. Now a flood, a raise, a lowering or a drain that would change more than that changes nothing, and the message says why.


**A WorldPainter world keeps its terrains and layers apart, with forests as dense as WorldPainter's, and is as quick right after its import as once reopened.** Custom ground covers came in baked into the terrains, a new terrain for every cover over every terrain ("Water Block on Overgrown Small Stones"), thousands on a large map. They now come in as ground covers of their blocks, as high as they are thick, painted where they were, over the map's own terrains. Tree and object layers stood far fewer trees than WorldPainter's export, a dense forest turning into open woodland: the import now plays WorldPainter's placement with the trees' own shapes and gives each layer the spacing and density that stand as many, at every strength painted, and overlapping tree layers all stand mixed rather than the strongest alone. A large world with ground covers or tunnels kept gigabytes of its map unpacked in memory after the import, and was slow until saved and reopened; it is now stored as a reopened map is.


**The 3D View no longer cuts pits in a deep sea.** Where the ocean floor of a map lies at the bottom of the world, at y -64, the part of the 3D View drawn block by block around the eyes showed a pit in the sea: no water over those columns, and sheer walls of water down to the floor of the sea around them. The rest of the map, drawn coarser, showed the sea whole, and the exported world was right. These columns hold their water in the 3D View again, over the floor of the world.


**Import mask: the mask window**

Import mask opens as a window of its own where there is room: the map large with the image over it, which you drag, zoom and pan. See the image over the map at the opacity you choose, the mask alone, what the map has now (its biomes, terrains, layer, water or heights), what the import will make of it, the two side by side with a line to drag, or only what changes, with how many columns change. A legend says what each grey or colour paints, and a histogram with black point, white point, midtones and blur adjusts the mask itself before it is imported. Import is still one step to undo; Smaller goes back to the dialog.


**Reference images stay out of the way of the tools**

A reference image no longer moves under a brush: clicks and strokes over it go to the tool in hand, as on the bare map. Its handles show only with the Pan tool, or after Edit placement in its menu, until Done or Esc.


**Biome colours of Minecraft 26.1 and later**

With the game's 26.1 or later read, swamps, badlands, warm oceans and the other biomes that name their own grass, leaf or water colours have them again in the 3D views and on the Biome map, rather than the colours of plains.

## New in 0.6.0

**Massif in French and German.** The whole interface (menus, panels, tools and their cards, tooltips, dialogs, the home screen, Settings and the macOS menu bar) is now also in French and in German, in the words Minecraft and WorldPainter players use. Massif follows the system's language by default; **Settings ▸ Appearance ▸ Language** picks another, and the change applies at once, without a restart. A text not yet translated shows in English rather than in pieces, and the help and the online guide stay in English for now. Names that belong to your map (layers, levels, workspaces you renamed) stay as you wrote them.

**Share packs with other Massif users.** **File ▸ Export Pack…** makes one `.massifpack` file of the map's layers: pick its object layers (with their trees and other objects), ground covers and terrain mixes, give it a name, your name as its author, a description and a picture (one is drawn from what it holds, or choose your own). Others add it to their packs with **File ▸ Import Pack…**, the **Import…** button of the Packs panel, by dropping the file on the window, or by opening it from the Finder or Explorer. The packs others made show at the top of the Packs panel, each with its picture and its author, and paint like Massif's own; their menu saves a copy to pass on, or removes them. If you already have a pack of that name, Massif asks whether to replace it or keep both under another name. A pack holds only blocks and settings, never anything that runs: Massif checks all of it before adding it, refuses files that are damaged, too large or not packs, and keeps its own copy of each in its folder.

**Numbers you type stay as you type them.** In the new map's size, its depth and the other number boxes, what you type is left alone until you press Enter, Tab or click elsewhere: no completion, no jump to the least or the most while you type. Only then does it become the nearest value allowed: a map side the nearest multiple of 128 blocks (1000 becomes 1024, 5000 becomes 4992), and a small note under the box says what it became and why. Enter in a number box only ends the typing; it no longer also creates the map.

**Dot-matrix loaders.** What shows that Massif is working is now a small grid of dots lighting in a pattern, in your accent colour, instead of a turning circle: on the home screen's previews, the map check, the terrain graph, the brushes and blocks being read, and the tasks in the background. **Settings ▸ Appearance ▸ Loader** offers eight patterns (Orbit, Ripple, Scan, Rain, Bars, Spiral, Sweep, Twinkle), each moving in its own tile so you can see it before you choose. With Reduce motion on, they hold still.

**Massif tells you when a new version is out.** Once a day at most, Massif asks GitHub which version is the latest, in the background and without slowing its start, and sends nothing about you or your maps. When a newer one is out, a small pill at the right of the top bar, and a line above Settings on the home screen, say so; a click shows what is new since your version, and **Open the release page** opens it in your browser to download it. Massif never downloads or installs anything itself. **Skip this version** stops telling of that one, and **Settings ▸ Updates** turns the check off. Offline, it says nothing.

**Selections: tools that act only where you want.** A new **Select** row in the Tools panel marks the part of the map the tools change: drag a **rectangle** or an **ellipse**, draw around an area with the **lasso**, or paint it with the **selection brush**. Shift adds to the selection, Alt takes out of it, both keep what the two hold; a click deselects. **Select by** picks a terrain, a band of heights or the slopes steeper or gentler than an angle over the whole map. **Feather** softens the edge over up to 64 blocks, and **Edit ▸ Select All, Deselect, Invert Selection** (⌘A, ⌘D, ⇧⌘I) do what they say. Once something is selected, every brush, the flood fill, Auto biome and Auto paint, noise painting and **Edit ▸ Whole map** act only inside it, fading along a feathered edge; nothing outside changes. The map outlines it with marching ants (still with Reduce motion). Every change of the selection is a step to undo, it is saved with the map (older versions open the file without it), and **Export** can write **Only the selection**, to try a part of a large map in the game.

**Caves, ravines and caverns.** **Edit ▸ Caves…** carves caves into the rock of the whole map, or of the selection: winding tunnels that branch, with now and then a wide chamber where pillars of rock stand, as in Minecraft; ravines, long, deep and narrow, some cut open to the sky; and large caverns, which can hold a lake of water or lava up to a height you choose. You set how many there are, how large, the heights they keep to (they keep a roof under the ground unless they open to the surface) and how many open to the surface; the same seed always carves the same caves. They are carved in the background as one step to undo, show in the 3D view and in 3D Sculpt, where you can dig them further or fill them, and are exported as real air, water and lava. A map of 8,192 blocks a side gets its caves in about half a second.

**Roads, graded into the land.** A new **Road** tool, among the sculpting tools, lays a road through points clicked on the map: a smooth curve through them that you edit before building it (drag a point to move it, drag the road to add one, right-click or Delete to take one off). **Build road** (or Enter) cuts through the hills and fills the hollows so that the road never climbs steeper than its **Steepest slope**, keeps it level across its **Width**, eases its **Banks** back into the land, and paves it with a trodden path, gravel, cobblestone, stone bricks, any terrain or the Paint tool's noise, clearing the plants and trees off it. Over water it crosses on a bridge, a deck of planks or stone a block over the water, with the water left under it; or, bridges off, it is built up out of the water. It keeps to the selection, the brush filters choose where it is paved, and it is one step to undo.

**Maps of real places.** **File ▸ New World from a Real Place…** (and **From a real place** on the home screen) makes a world of the relief of any place on the Earth, ocean floors included; **Edit ▸ Relief of a Real Place…** puts one into your map, into the selection or over the whole map, as one step to undo. Search the place by name, type its coordinates or its bounds, or drag a small map of the Earth's relief; choose how many blocks a metre, how much taller the relief stands, where the sea is, and whether mountains too tall for the world are squeezed into it or cut off. A picture shows the ground it makes before you apply it. The heights come from the free Terrain Tiles on Amazon's open data, about 30 m apart, downloaded in the background and kept on disk, so a place seen once works offline; a GeoTIFF, a 16-bit PNG or a raw file you downloaded works too. The sea fills what lies under its level, and the automatic paint paints the ground.

**Autosave: a crash no longer loses your work.** While the map has changes not saved, Massif now keeps a copy of it every few minutes, in a folder of its own (never over your file). Should Massif close without saving them, from a crash, a forced quit or a power cut, it offers the next time it starts to restore the copy: the map's name and when the copy was taken, then **Restore** or **Discard**. Saving the map, or closing it, removes its copy, and at most five are kept. The copy is written in the background and the map stays smooth while it is, even a map of 44,544 × 33,536 blocks. **Settings ▸ Autosave** turns it off or sets how often: every 1, 2, 5 (the default), 10 or 15 minutes.

**Save points: named versions of a map.** **File ▸ Save Point…** keeps the map as it is now under a name, such as "before the rivers" or "version 2". The new **Versions** panel lists them with a small picture and their date: **Restore** puts the map back as it was then, as one step to undo; **Compare** draws over the 2D map where the land is higher or lower than then, in the accent colour, and where it was painted differently, in grey, and counts the columns; a point's **…** menu opens it as a new map, as a copy to change or read-only to look at, renames it or deletes it. The points are kept in the map's own file, so they travel with it, and autosave keeps them too. They share every tile they have in common with the map and with each other, so a point costs only what changed since it was made: on a map of 8,192 blocks a side (50 MB), thirty points made between changes here and there added 4 MB, and saving took no longer. Older versions of Massif open such a file as the map alone (saving it from them drops the points).

**A huge map's 2D view: quicker to draw, a third of the memory.** Opening or zooming out on a very large map, the map view now draws the whole of it in less than half the time and work: a map of 44,544 × 33,536 blocks (91,176 tiles) is drawn whole in 1.6 seconds instead of 4.3, with 14 instead of 31 seconds of processor time. What the view keeps of the map to draw it from now takes 137 MB instead of about 450 on that map, and the Developer panel and Settings ▸ Memory count it as it is (they showed 160 MB), with the images on the graphics card beside it. The map looks the same; zoomed far out, a pixel may show a column a few blocks from the one it showed.

## New in 0.5.2

**Massif starts on slow computers.** On some Windows computers (an AMD Radeon RX 6400, for one) Massif 0.5.1 never showed its window, whatever graphics API it tried: it waited, before drawing its first picture, for the WorldPainter brushes and the game's textures to finish loading, which can take minutes on a slow computer with many brushes. It then blamed the graphics driver and set Vulkan, DirectX 12 and OpenGL aside one after the other. The home screen now comes at once: its picture, the new map's preview and the dates of the recent maps follow a moment later, and the loads no longer hold up the window. Massif sets a graphics API aside only when the graphics driver itself is stuck, and says so; the APIs 0.5.1 set aside by mistake are tried again on the next start. `startup.log` names the part of the window being laid out, should a start still be slow.

**Packs: trees, plants and mixes ready to paint.** As in WorldPainter Modernised, a **Packs** tab beside the Layers panel's list holds the sixteen kinds of trees of the tree pack (tall and slender spruces, firs, larches, giant redwoods, big and pale oaks, birches, cherries, acacias, willows, rainforest giants, palms, dead trees, bushes and azaleas, eight of each), twenty-two presets of flowers, plants and water plants, and thirty-nine mixes of blocks for grass, soil, stone, sand, snow and volcanic rock, with cliff strata laid in horizontal beds. A click adds one to the map and picks it to paint; a search finds one by name. Exports for older versions of the game turn the newer woods into the closest older ones, their leaves still persistent.

**A Layers panel.** WorldPainter's custom layers have been in Massif as ground covers (plants, flowers, any blocks), object layers (trees and rocks from schematics) and terrain mixes (noise painting), but their lists were tucked inside the settings of their tools. The new **Layers** panel, under Terrain, lists them all: click one to paint with it, double-click to rename it, click its eye to hide it on the map and in the 3D view (the export still writes it), right-click to duplicate or remove it, and add new ones from its sections. Layouts saved by earlier versions get the panel under their Terrain panel.

**The menus only in the Mac's menu bar.** On a Mac, File, Edit, View and Help are now only in the menu bar at the top of the screen, where 0.5.1 put them: the window's top bar no longer shows them a second time, and keeps its buttons (new, open, save, export, undo, redo and the tools). On Windows and Linux the menus stay in the window.

**Quitting from the Dock asks first.** On a Mac, **Quit** in Massif's menu in the Dock, Q in the app switcher (⌘Tab), and a logout, a restart or a shut-down no longer drop the changes to the map that are not saved: Massif comes to the front and asks first, as **Quit Massif** (⌘Q) does. A logout, a restart or a shut-down waits for the answer: Save or Don't Save, and it goes on once Massif has quit; Cancel, and it stops there. With nothing to save, Massif quits at once, as before.

**A faster export.** Exporting a map to a Minecraft world takes about a quarter less work: a map of 2,116 tiles that took 35 seconds of processor time now takes 25, and a little over 3 seconds instead of nearly 5 on a ten-core Mac. The world written is the same, byte for byte.

**Faster WorldPainter imports and map tiles.** Importing a `.world` takes less than half as long as before (a map of 5,888 blocks a side: 0.33 s instead of 0.88 s), and unpacking the map's tiles, which painting, drawing the map, the picture saved in the file and the export all do, a quarter less. Imported maps and saved files are exactly the same as before.

**A huge map's 3D view built twice as fast again.** On a very large map (tens of thousands of tiles), the 3D view takes half the work it took in 0.5.1 to build, and less than 0.5.0 did: a map of 44,544 × 33,536 blocks went from about 340 to 180 seconds of processor time, under a minute on a ten-core Mac, so the view gets sharp sooner and the rest of the app stays smooth while it builds. The 3D views no longer make their own look pay for the player's Minecraft look either, which weighed on some graphics cards (AMD among them) even when the player's view was off.

**Quicker brushes on large strokes.** Smooth takes about 30 % less work a dab with a large brush, and brushes limited by slope, by hollows and bumps, or by height take 55 %, 20 % and 10 % less; Raise, Lower and the paint brushes a little less too. What they write is exactly the same as before.

**Flatten one way or both, as in WorldPainter.** Flatten's settings now choose which way it moves the land: **Both ways** as before, **Only raise** to fill hollows up to the height and leave the hills, or **Only lower** to cut the hills down and leave the hollows. **Apply theme** repaints what it flattens with the terrain its new height calls for, sand by the sea, grass, rock and snow higher up.

## New in 0.5.1

**The player's view looks like Minecraft with Axiom.** With **Player** on in 3D Sculpt, the view shows the game's own blocks with their textures (read from the Minecraft installed on the computer), lit as the game lights them, corners shaded as its smooth lighting does, under its blue sky with the square sun, its clouds and its fog, deep water darker toward the floor. The blocks the brush takes are marked in Axiom's lavender and the block under the cursor is outlined. The cursor free, it works as Axiom's editor: left drag looks around, the right button uses the tool under the cursor (Alt: its inverse), the middle one picks the block for Paint, Ctrl turns about a point or moves the view, Ctrl + middle sizes the brush, and the wheel sets the flight speed, also shown in the bar along the bottom with what each button and key does. A click takes the mouse as in the game: the right button builds, the left one breaks. The keys are the game's: Shift sneaks and goes down, Ctrl sprints.

**Height limits you can read.** Brush Settings draws the map from the side, cut from west to east through its highest point, with the sea in blue and the heights on a scale beside it. The land at the heights the brush acts on is in the accent, only between the limits' lines, and each limit is a line across it with its height, dragged up or down (Shift: finely). The picture keeps to the heights of the map, so a limit beyond them waits at its edge instead of squeezing the land into a corner, and the picture and its settings make one group.

**File, Edit, View and Help in the Mac's menu bar.** On a Mac, Massif's menus are now in the menu bar at the top of the screen too, as in every Mac app: the same items as the window's menus, with their shortcuts, greyed out when they cannot be used, and kept in step with them. **About Massif**, **Settings…** (⌘,) and **Quit Massif** (⌘Q) are in the **Massif** menu, where Mac apps keep them, and Help has the system's search of the menus. ⌘Q now asks first when the map has changes that are not saved, as File ▸ Quit does, instead of quitting at once. The keys work as before, in the map and in text fields alike; the window's menus show the shortcuts of their items too.

**Fixed.** The terrain generator's viewport no longer turns the land black: looked at from high above, the mist over it came out as 0 × ∞, which the graphics card paints black. A number typed in (the size of a new map, a height, an ore band) counts once it is done, with Enter or by leaving it: typing 1024 no longer stopped at 1, jumped to the least value allowed, and grew from there into a map of tens of thousands of blocks. The menus of the top bar (File, Edit, View, Help) take a click over a hit as roomy as a system menu bar's, not just over their word.

**Ores: taken out with a key, kept to biomes.** In Edit ▸ Ores, Delete (Backspace on a Mac) takes the ore picked out of the map's ores, as the new **Remove** does, and ⌘Z (Ctrl+Z) puts it back; the **+** at the end of the ores adds back one taken out, as it was. The details under the cut are the picked ore's, its colour down their side: the band picked is ringed in the accent as its candle is, the band whose candle the pointer is over is lit, and pointing at a band there lights its candle. An ore can now be laid **only in** some biomes, or in every biome **except** some, ticked on and off in a menu with a search, as Brush Settings picks what a brush acts on: the export, the cut and the amounts follow, and a funnel marks the ore in the strip. Maps saved before keep their ores, and an export without a biome choice is the same as before.

**No more rows missing after a conversion.** Convert to voxels writes the terrain into the map it was started on. One that ended after another map was opened (a new one, say) used to put its tiles into that map, and the two never matched: black rows of missing land were left between them. It now stops and says so, and one started in another dimension waits until that dimension is shown again. Auto paint, Auto biome, Noise paint and the graph's filters over the whole map behave the same way. Saving no longer hands its file to a map opened before the save ended, so the next save of that map can't overwrite the first one.

**The 3D views with OpenGL.** On a graphics card that only OpenGL drives (an Intel HD Graphics 4600, for one), opening a 3D view, a template or a height map stopped Massif with "Downlevel flags VIEW_FORMATS are required". The 3D views, 3D Sculpt and the terrain generator's viewport now draw there, the same images as elsewhere, and saving the viewport's image no longer gives up while a slow card draws it.

**A start that gets past a stuck graphics driver.** On some Windows computers (an AMD Radeon card with Vulkan, for one) Massif stayed in the background with no window: the driver never finished its first picture. The window is now shown before that first picture, which some drivers need. If a start still stays stuck, Massif notices after 12 seconds, offers to start again right away with DirectX 12 (then OpenGL), and keeps to it on that computer; a start that died without a word is noticed by the next one. `startup.log` follows the first pictures step by step, writes down a crash with the file it came from, and says which graphics API was asked for; `WGPU_BACKEND` is read in quotes too. See *If Massif does not start* in the guide.

## New in 0.5.0

**Ores, as Minecraft lays them.** The export now lays ores in the rock — Minecraft adds none to the map's finished chunks — following the game's own veins and heights since 1.18, or those of older versions. **Edit ▸ Ores** shows the map cut through with the ores exactly where they will be and a candle for each band of each ore: drag its ends, its body or its side to move the heights where veins start, where they are the most common and how large they are; beside it, the ore expected at each height in blocks, on a log scale or as a share of the ground. Saved with the map; the export can leave them out.

**Survival check.** **Edit ▸ Analyse the map** counts every block of the map as the export writes it and reads it as a survival player would: in red what breaks survival (diamond blocks or ores lying around, bedrock above the floor, holes into the void, no wood), in amber what is missing (ores, with a way to Edit ▸ Ores; lava for a Nether portal, grass for animals, trees near the spawn), the way from wood to the Nether, what holds up, and how to fix it. Tabs for the relief (heights, steps a player walks, climbs or falls from, water), the blocks and ores, and the biomes; a spot shown on the map in a click; the report copied as Markdown. A few seconds for a map of 5,888 blocks a side, the ores counted where the export lays them.

**A truer terrain viewport.** Cliffs are rock — lumps, grain and beds drawn in the world's own space — instead of faceted, stretched stripes; each point sees as much of the sky as the relief around it leaves it; haze and a low mist give depth at any map size; forests show their crowns and grass its drier patches. While the view moves it is drawn at half the size, so it moves as smoothly as before. The karst towers (and the floating mountains' towers) have sheer fluted walls, rounded shoulders and broad green tops, where they used to end in a spire.

**Choosing what an area shows.** The icon before an area's title opens every editor on one page, in columns: the World side's views, tools and paint, then the Terrain side's generator. The line under them says what the one under the pointer is for, and whether another area shows it already. An empty area holds the same page.

**Fixed.** The height limits of the brush options are in whole blocks, as the game has the land: a column at 63.2 is at 63 (maps from WorldPainter keep fractions of blocks), and the height tools stop on a sharp limit — flattening toward 63.8 the land at or below 63 brings it to 63, no longer 63.1. A turned square or image brush acts on all of its shape, its corners too. The strength drawn under the brush is lighter, keeps to the outline block by block close up, no longer draws a diamond inside square brushes, and can be switched off (Brush Settings ▸ Strength on the map). The line under the map gives the height in whole blocks and the biome under the pointer.

**Height limits, redrawn.** Brush Settings shows the heights of the map itself, as bars from its lowest to its highest land with the sea marked, under the band the brush acts in: drag its ends, or set them in the fields below, between or outside them; it says how much of the map the band covers.

**Split from any corner.** Every corner of an area splits it when dragged into it, not only the top right one: the new area opens on that corner's side, and while dragging, the line of the split and the side it opens on show.

**A start that says what goes wrong.** Massif writes down every step of its start in `startup.log` (in `%LOCALAPPDATA%\Massif` on Windows, `~/Library/Logs/Massif` on macOS), with any error, the one before kept beside it, and nothing sent anywhere. When it cannot start or stops on an error, a message says so instead of the process staying in the background with no window; on Windows the window is shown after 3 seconds even when the graphics card is slow to draw its first picture. See *If Massif does not start* in the guide.

**A big map stays smooth.** The 3D view builds a whole map away from the frames, on threads of its own, and puts what it built on the graphics card a little at a time: on a map of 44,544 × 33,536 blocks, a frame went from 29 ms of work to 11 ms while it builds.

## New in 0.4.1

**The whole map at once.** **Edit ▸ Whole map** runs the terrain graph's filters over the whole map: erosion, thermal erosion, rivers (their beds in gravel), lakes, smoothing, sharpening, terraces, strata, and scaling the relief around the sea. Each opens with its settings and the map before and after, runs in the background with its progress, and is one step to undo; the map's paint, its levels and what was sculpted in 3D stay.

**Smoother.** The map glides on when a drag is let go, the zoom glides, and the views no longer stall while the map's images and the 3D tiles are made: on a map of 5,888 blocks, zooming went from 32 ms of work a frame to 6. The 3D view keeps going a little after a turn, flies softly, and draws itself smaller while it moves, sharp again when it stops.

**Faster.** Exporting a map takes about a fifth less work and writes the same files byte for byte; 3D sculpting with a large brush, and rebuilding the 3D view where it was sculpted, take less time; erosion in the terrain generator and in Edit ▸ Whole map takes about a quarter less work and makes the same terrain to the bit.

**Typefaces.** Settings ▸ Typeface sets the interface in the system's own typeface or in Inter, Geist, IBM Plex Sans or Manrope, built in, each shown in itself.

**Developer mode.** Settings ▸ Developer adds a Developer panel to every area's menu: frames a second, the time of each frame, the memory and the processor, in live charts, with what Massif keeps and why it draws again.

**Ten scenes behind the home screen**, and in the light theme each at dawn. The new map's preview stands beside its settings, as tall as they are, and what is written over the picture reads over any part of it; the links under the settings say what they open.

**Accessibility.** Settings ▸ Accessibility: high contrast (black or white text, stronger muted text, lines and edges, links underlined), reduced motion (views stop where they are let go, pictures and cards stay still) and the size of the whole interface, 100 to 150 %. On macOS the first two follow the system's own settings unless set otherwise.

## New in 0.4.0

**Walk your map as a player.** **Player**, in 3D Sculpt, comes down into the map where the view looks, with Minecraft's body, eyes and field of view: a drag or the arrow keys look around, a click lends it the mouse as in the game (Esc gives it back), W A S D walk, Space jumps — twice quickly, flies —, Q sneaks or goes down, Shift runs, and walking into a step of one block jumps onto it. Water slows you and lets you swim; under it the world turns blue and dim. The buttons sculpt at the crosshair.

**3D Sculpt, grown up.** Sculpt, Smooth and Paint share the brush of every tool (custom images too, as set in Brush Settings); a stroke adds a layer at a time and works toward the eye at cliffs and edges. Matter pushed out keeps the blocks it came from — a sand wall gives a sand ledge, the ground under it keeps its own —, Paint repaints sculpted matter, Smooth rounds the land off without wearing it down. Brushes sculpt up to 64 blocks around in 3D.

**Noise painting.** Paint lays several terrains or blocks at once, mixed by a noise, as Axiom's noise painter does: patches, veins, blobs, cells or stripes of simplex, Perlin or value noise, with their size, detail, stretch and direction; the blocks in order, each with its share of the ground; presets, patterns saved under a name, a preview under the brush, and **Paint the whole map** in the background.

**Ground covers and custom objects.** Grass, flowers, ferns, snow or any blocks of your own, painted and grown over the ground; trees, rocks and ruins from `.schem`, `.schematic`, `.bp`, `.litematic` and `.nbt` files, imported or dropped on the window, painted where they stand.

**Automatic biomes and paint that make sense.** Sand is a desert only where sand is all around, beaches are by the water, a WorldPainter map all of one terrain is read from the shape of its land. Over the whole map they run in the background with their progress; with a brush, the land is read once a tile and kept, so brushes of any size stay quick — and no longer crash.

**Settings in four sections**: the theme and the accent colour; sounds made by Massif as they play (off, essential, or all), which leave the speakers and headphones free when silent; the system's notifications when a long task ends; a memory limit, with what is in use.

**A quieter interface.** Neutral greys and one accent, grouped controls, pill buttons, slim sliders, tool icons drawn for what they do to the land, cards with short animations, messages at the bottom right, a help page (F1). The home screen shows night scenes, dithered in a palette of their own.

**The 3D view up close.** Rivers stepping down show their falls, every block reads by its own shade and edges, deep water reflects the sky; in Slope, Height and Biome, a column's walls take its colour.

**A new README**: a banner of the home screen's night scenes, animated figures, and a guide, a page on terrain graphs and one on how Massif works, in `docs/`.

**Files.** The map is a `.massif` file's icon in the Finder and in Windows Explorer; tall WorldPainter worlds keep their height; sculpted matter keeps its blocks in the file (older files still open).

## Earlier

- **0.3.1**: a home screen; maps up to 2032 blocks tall; rivers laid out from their source, finding their own way down; a 3D Sculpt editor; height maps in and out; the node graph handled as in Gaea or Blender; a new look.
- **0.3**: rivers by hand and a Rivers node that traces them in their valleys; a Map node that reads the map you have, with the **Paint this map** and **Rivers on this map** templates; climate (temperature, humidity, biomes) and tectonic plates in the generator; terrains of any size; conversion over the map; patterns of terrains; maps of 60,000 × 50,000 blocks.
- **0.2**: export for every version from 1.7.10 to 26.3; Auto biome and Auto paint; a brush option for the way slopes face; floating islands and overhangs from the generator.
- **0.1**: the map editor — levels of rock and pits, 3D sculpting, WorldPainter's brushes and controls, the game's real blocks, the whole map in 3D, `.world` import — and the node-based terrain generator.

## Downloads

| System | File |
|---|---|
| Windows 10/11 (64-bit) | `Massif-…-windows-x86_64.zip`: unzip, run `Massif.exe` |
| macOS 11+ (Apple silicon and Intel) | `Massif-…-macos.dmg` (or `.zip`): drag Massif to Applications |
| Linux (x86-64) | `Massif-…-linux-x86_64.tar.gz`: extract, run `massif` |

The command-line tool (`massif-cli`: new, info, verify, import, export) comes with the Windows and Linux builds, and separately for macOS.

These builds are not signed by Apple or Microsoft:

- **macOS**: the first time, right-click Massif → Open, then Open again (or run `xattr -dr com.apple.quarantine /Applications/Massif.app`).
- **Windows**: if SmartScreen stops it, choose More info → Run anyway.

The real Minecraft blocks are read from the game installed on the computer (official launcher, CurseForge, Prism); nothing from the game is included.
