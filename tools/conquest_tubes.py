#!/usr/bin/env python3
"""Write the shapes of Conquest Reforged's tree pieces, `tools/conquest_tubes.json`,
from their models as measured by the app's `conquest_tree_block_shapes` test
(`cr-shapes.tsv`):

    MASSIF_CR_SHAPES=1 MASSIF_SNAPSHOT_DIR=<dir> MASSIF_CONQUEST_JAR=<jar> cargo test -p massif-app -- conquest_tree_block_shapes
    python3 -I tools/conquest_tubes.py <dir>/cr-shapes.tsv > tools/conquest_tubes.json

`tools/conquest_trees.py` then writes them into the Conquest Trees block set
for each wood the mod has them for. The oak's are measured; the mod's woods
share their models' shapes. Each piece of limb is the tube its model draws
through its block (two ends and a radius, about the principal axis of its
points); pieces that reach into the next block, and the forks, are left out.
The model's space is x east, y up, z south; the generator's x east, y south,
z up.
"""

import json
import re
import sys

rows = []
for line in open(sys.argv[1]).read().splitlines()[1:]:
    block, state, _, lo, hi, a, b, r = line.split("\t")
    if not block.startswith("conquest:oak_") and not block.startswith("conquest:diagonal_oak_") and not block.startswith("conquest:thick_diagonal_oak_"):
        continue
    v = lambda s: [float(x) for x in s.split(",")]
    rows.append((block[len("conquest:"):], dict(kv.split("=") for kv in state.split(",")), v(lo), v(hi), v(a), v(b), float(r)))


def tree(p):
    return [round(p[0], 3), round(p[2], 3), round(p[1], 3)]


out = {"pieces": [], "tips": [], "pillars": [], "quarters": [], "feet": []}
seen = set()
for name, st, lo, hi, a, b, r in rows:
    family = name.replace("oak", "{w}", 1)
    key = (family, tuple(sorted(st.items())))
    if re.fullmatch(r"(thick_)?diagonal_oak_branch_(22|45|67)(_corner)?|oak_branch_flat", name):
        # One tube, through this block only.
        if r > 0.3 or min(lo) < -0.3 or max(hi) > 1.35 or st["down"] == "true":
            continue
        out["pieces"].append({"family": family, "state": st, "a": tree(a), "b": tree(b), "r": round(r, 3)})
    elif re.fullmatch(r"oak_branch_tip(_2)?(_45)?", name):
        if st["down"] == "true":
            continue
        reach = [round((lo[0] + hi[0]) / 2 - 0.5, 3), round((lo[2] + hi[2]) / 2 - 0.5, 3)]
        out["tips"].append({"family": family, "state": st, "reach": reach})
    elif name == "oak_log_pillar":
        out["pillars"].append({"family": family, "state": st, "half": round((hi[0] - lo[0]) / 2, 3)})
    elif name == "oak_log_vertical_quarter" and st["down"] == "false":
        corner = [1 if lo[0] > 0.01 else -1, 1 if lo[2] > 0.01 else -1]
        out["quarters"].append({"family": family, "state": st, "corner": corner, "half": round(hi[0] - lo[0], 3)})
    elif name == "oak_log_stump" and st["down"] == "false":
        out["feet"].append({"family": family, "state": st, "half": round((hi[0] - lo[0]) / 2, 3)})
for k in ("pillars", "feet"):
    out[k].sort(key=lambda c: c["half"])
json.dump(out, sys.stdout, indent=1, sort_keys=True)
print()
print(", ".join(f"{len(v)} {k}" for k, v in out.items()), file=sys.stderr)
