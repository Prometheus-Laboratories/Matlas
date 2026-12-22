# Villages and buildings (preview)

Massif 1.6 brings villages and buildings you place yourself on World's map:
a village drawn on the map, its districts, its buildings one by one, walls
along a line, all of them selected and edited afterwards. This first
version is a **preview**: the tools, the selection, the Building Designer
and saving are in place, but the blocks a building is made of are a
placeholder — plain walls, floors, windows, a door and a roof per cell —
until the Architecture Packs' generators come. The interface says
**Preview** wherever that is so.

The direction behind it is `docs/villages-design.md`.

## The three tools

The **Villages** group of the Tools panel has the **Village** and
**Building** tools; **Selection** sits in the **Navigate** group, by the
hand. Tool Settings shows the settings of the tool in hand, or of what is
selected.

### Village

- **Draw: Village** and drag on the map: a rectangle becomes a village.
  **Area: Lasso** draws its outline freehand instead, the button held.
- **Draw: District** and drag inside a village: a district of it (of the
  village selected, or of the one it is drawn in).
- **Pack** is the Village Pack it is made with: the game's villages
  (Plains, Desert, Savanna, Taiga, Snowy) and the Village Packs installed
  from the Workshop.
- Click a village to select it. Tool Settings lists the map's villages as
  a tree — village, its districts, their buildings, the buildings and
  walls of the village in no district, then those on their own — and a
  click on a row selects it (Shift or ⌘ adds it).
- **Fill with buildings** places buildings of the Preview pack on a grid
  inside the village, round those already there, none overlapping.
- **Delete** takes the village away; its buildings and walls stay, on
  their own.

### Building

- **Place: Building**. The footprint follows the pointer, its cells drawn
  on it, red where it would stand on another building; **R** (or
  **Shift R**) turns it a quarter. A click places it on the land.
- **Pack**: Massif Preview (the placeholder Architecture Pack), the
  Architecture Packs installed, or a Structure package.
- **Type: One** places the type chosen (House, Farmhouse, Tower, Chapel,
  Workshop, Market stall); **Random** draws each building's type from the
  types ticked.
- **Across**, **Deep** and **Floors** give its size in cells (a cell is
  5 × 5 × 5 blocks), **Wealth** its materials.
- A building placed inside a village joins it, and the district it stands
  in. **Leave the village** (Selection) makes it one on its own.
- **Place: Wall**: click the wall's points along its line; click the last
  point again, right-click or press **Enter** to lay it, **Escape** to drop
  it. **Height** and **Thickness** in Tool Settings. Each block of the wall
  stands on the land under it.

### Selection

- Click a building, a wall, a district or a village to select it;
  **Shift**-click adds or takes one out; a drag on free land picks every
  building and wall in its box.
- The **transform box** round the selection: drag inside it to move what
  is selected, drag a corner to **spread** the buildings apart from its
  middle (or gather them towards it), drag the round handle over it to
  **turn** them by quarter turns about their middle. Each lands on the
  land where it ends up.
- **R** turns the selection a quarter; **⌘C** / **⌘V** copy and paste it
  (the copy centred on the pointer); **Delete** deletes it; **Escape**
  lets it go.
- With one building selected, Tool Settings shows its name, type, Wealth,
  seed (**Reroll** draws another), **Locked**, and **Building Designer…**.
  With several, what they share: their type ("Mixed" if they differ),
  **Turn**, **Spread**, **Gather**, **Lock all**, **Unlock all**.
- A locked building, wall or village is not moved, turned, changed or
  deleted.

Every change is one step of World's history: **⌘Z** takes it back.

## The Building Designer

**Building Designer…** opens a window on one building. On the left, the
building's cells floor by floor: pick a **Floor** and a kind of cell
(**Room**, **Canopy**, **Arch**, **Garden**, **Terrace**), click an empty
square to add one, a cell to take it away; the squares under which a
cell stands below are shaded. Under them its **Wealth** and **Seed**. On
the right, the building's blocks on a plate of grass, seen from above at an
angle. **Undo** takes back the window's last change; **Apply to the
building** puts it on the map as one step of World's history; **Close**
leaves the map as it was.

## On the map and in 3D

The 2D map draws each village's outline and name, its districts dashed,
each building's footprint with a dot at its door, and the walls. Each
building and wall is built into blocks — a structure of its own — which
the 2D map, the 3D view and the export show like any structure, and which
follow it whenever it changes.

## Apply

Applying a terrain graph leaves placed buildings alone: the land under each
building and wall is kept, with a fade of 6 blocks round it so that no step
shows at its edge. A **locked** village keeps its whole area, the land
between its houses too; an unlocked one keeps only what is built.

## The Asset Library

The Asset Library's **Villages** tab lists what these tools use: the
Village Packs (the game's, and those installed), the Architecture Packs
(Massif Preview, and those installed) and the Structures installed.

## Saving

Villages, districts, buildings and walls are saved in the `.massif` file
with the map. A map saved before keeps opening as it was; a map with
villages opens in an older version without them.
