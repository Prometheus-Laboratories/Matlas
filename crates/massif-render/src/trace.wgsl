// Massif's path tracer: rays through the sparse tree of the scene's chunks
// (see scene.rs), a sample a pixel a dispatch, added up while the view
// stays still.
//
// Scene coordinates: blocks from the corner of the scene's first chunk and
// the bottom of the world, so every block of the scene is at x, y, z >= 0.


@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> grid: array<u32>;
@group(0) @binding(2) var<storage, read> records: array<u32>;
@group(0) @binding(3) var<storage, read> tree: array<u32>;
@group(0) @binding(4) var<storage, read> voxels: array<u32>;
@group(0) @binding(5) var<storage, read> pyramid: array<u32>;
@group(0) @binding(6) var<storage, read> materials: array<vec4<u32>>;
// Two entries a pixel: the samples' light added up (f32 bits) and their
// count; then what the eyes' rays first met, for the denoiser, a running
// mean over the samples: the albedo (r, g; b and the distance) as halves,
// the mean square of the light's luminance over the albedo (f32: the
// variance is its difference to the square of the mean, which halves
// would drown), the normal (octahedral).
@group(0) @binding(7) var<storage, read_write> accum: array<vec4<u32>>;
@group(0) @binding(8) var out_image: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(9) var atlas: texture_2d_array<f32>;
@group(0) @binding(10) var atlas_sampler: sampler;
@group(0) @binding(11) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(12) var multi_lut: texture_2d<f32>;
@group(0) @binding(13) var sky_view_lut: texture_2d<f32>;
@group(0) @binding(14) var lut_sampler: sampler;
// For every chunk, where its list of lights starts and how many: those of
// it and of the 8 chunks around; then the lists, [x, y, z, material] each.
@group(0) @binding(15) var<storage, read> lights: array<u32>;
// A resource pack's LabPBR maps, layer for layer with the atlas.
@group(0) @binding(16) var normal_maps: texture_2d_array<f32>;
@group(0) @binding(17) var specular_maps: texture_2d_array<f32>;
// The models' textures larger than the game's, 64 pixels a side.
@group(0) @binding(18) var fine_atlas: texture_2d_array<f32>;

const UNIFORM: u32 = 0x80000000u;
const CLASS_CUTOUT: u32 = 2u;
const CLASS_WATER: u32 = 3u;
const CLASS_SHAPED: u32 = 5u;
const CLASS_BLADES: u32 = 6u;
const MAX_STEPS: i32 = 1536;
const EPS: f32 = 0.004;
// How far a ray that leaves the scene goes through the fog.
const FAR: f32 = 30000.0;

// The sun's light at the scene (through the air), set once a pixel.
var<private> SUN_LIGHT: vec3<f32>;
// What the eyes' ray met first (see `guides`), once a pixel's sample.
var<private> G_SET: bool;
var<private> G_ALBEDO: vec3<f32>;
var<private> G_NORMAL: vec3<f32>;
var<private> G_DEPTH: f32;

fn guide(albedo: vec3<f32>, n: vec3<f32>, t: f32) {
    if (!G_SET) {
        G_SET = true;
        G_ALBEDO = albedo;
        G_NORMAL = n;
        G_DEPTH = t;
    }
}

// The light a bounce brings, at most the Clamp setting in its brightest
// channel (Cycles' "clamp indirect"): rare bright paths, the fireflies,
// cut down, a little light lost for an image that settles much sooner.
fn capped(c: vec3<f32>, bounce: u32) -> vec3<f32> {
    let most = P.wind.w;
    if (bounce == 0u || most <= 0.0) {
        return c;
    }
    let m = max(c.r, max(c.g, c.b));
    return c * min(1.0, most / max(m, 1e-9));
}

// Neither infinite nor not a number (by the bits: fast maths may drop isnan).
fn finite(c: vec3<f32>) -> bool {
    let b = bitcast<vec3<u32>>(c) & vec3<u32>(0x7f800000u);
    return all(b != vec3<u32>(0x7f800000u));
}

fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 1e-9);
    if (n.z < 0.0) {
        return (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    }
    return p;
}

struct Hit {
    found: bool,
    t: f32,
    mat: u32,
    // The face's axis on a cube; -1 on a shaped block, whose face is quad.
    axis: i32,
    quad: u32,
    // The cell of a shaped block hit.
    cell: vec3<i32>,
    // A shadow ray: how far it went before meeting water (-1: none).
    water: f32,
    // A blade of grass (axis -2): its normal, how far up it (0 to 1).
    normal: vec3<f32>,
    up: f32,
}

// ---- blades of grass ----------------------------------------------------------

// A random number for each sample, for the blades' level of detail.
var<private> LOD_U: f32;
// Whether the rays traced now are the eyes' (and their shadow rays): the
// bounces after go through the blades, to the ground under them.
var<private> SHARP: bool;

fn unit(h: u32) -> f32 {
    return f32(h & 0xffffu) / 65535.0;
}

// The ray (o: in the cell's space) against triangle a b c, past t0 and
// before t1: its distance, or -1.
fn triangle(o: vec3<f32>, rd: vec3<f32>, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, t0: f32, t1: f32) -> f32 {
    let e1 = b - a;
    let e2 = c - a;
    let pv = cross(rd, e2);
    let det = dot(e1, pv);
    if (abs(det) < 1e-10) {
        return -1.0;
    }
    let inv = 1.0 / det;
    let tv = o - a;
    let u = dot(tv, pv) * inv;
    if (u < 0.0 || u > 1.0) {
        return -1.0;
    }
    let qv = cross(tv, e1);
    let v = dot(rd, qv) * inv;
    if (v < 0.0 || u + v > 1.0) {
        return -1.0;
    }
    let t = dot(e2, qv) * inv;
    if (t <= max(t0, 1e-4) || t >= t1) {
        return -1.0;
    }
    return t;
}

// The level of a texture's detail on a surface `t` from where the ray
// started, seen at `facing` (the cosine between the ray and the normal):
// the texture's pixels about one a pixel of the image (the 16 of a block's
// side over its size on screen), coarser the more slanting, so that far
// land and leaves do not flicker; the finest up close, as crisp as the game.
fn texture_lod(t: f32, facing: f32) -> f32 {
    let size = t * P.up.w * 16.0 / sqrt(max(facing, 0.05));
    return clamp(log2(max(size, 1e-6)), 0.0, 4.0);
}

// The same for a texture of the fine atlas, 64 pixels a side.
fn fine_lod(t: f32, facing: f32) -> f32 {
    let size = t * P.up.w * 64.0 / sqrt(max(facing, 0.05));
    return clamp(log2(max(size, 1e-6)), 0.0, 6.0);
}

// Whether a texture of alpha `a` (filtered: the share of its pixels there
// that are not holes) stops this sample's ray in `cell`: as often as `a`
// says, a threshold of its own each sample and each cell, so that leaves
// far off add up to their coverage, not to a fixed pattern of holes.
fn covers(a: f32, cell: vec3<i32>) -> bool {
    return a > fract(LOD_U * 7.31 + hash3(cell));
}

// Blades of grass in `cell`, made up from its place (the same each
// sample): so many, as high (P.flags.y, P.flags.z; `tall`: the game's tall
// grass), in tufts of three from one root. The field is combed: the blades
// lean the way a broad noise of the place says, give or take, and grow
// higher or lower in patches. Each blade is a ribbon bent along a curve,
// in three segments narrowing to a fine tip (five triangles), its normal
// rounded across it. The first one the ray meets between t0 and t1, into
// `h` (its normal, how far up it, and its hash in `quad`).
fn blades_hit(cell: vec3<i32>, ro: vec3<f32>, rd: vec3<f32>, t0: f32, t1: f32, tall_grass: bool, detail: f32, h: ptr<function, Hit>) -> bool {
    let o = ro - vec3<f32>(cell);
    let height = bitcast<f32>(P.flags.z) * select(1.0, 1.25, tall_grass);
    // Over the blades all along: nothing to meet.
    if (min(o.y + rd.y * t0, o.y + rd.y * t1) > min(height * 1.3, 0.99)) {
        return false;
    }
    let world = vec3<f32>(cell);
    let comb = value_noise(vec3<f32>(world.x * 0.045, 3.7, world.z * 0.045)) * 12.566;
    let patchy = 0.6 + 0.8 * value_noise(vec3<f32>(world.x * 0.13, 9.1, world.z * 0.13));
    let seed = pcg(u32(cell.x) * 73856093u ^ u32(cell.y) * 19349663u ^ u32(cell.z) * 83492791u);
    let inv = 1.0 / select(rd, select(vec3<f32>(-1e-12), vec3<f32>(1e-12), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-12));
    var best = t1;
    var found = false;
    // Fewer blades (`detail` of them), as much wider: the field covers
    // as much, at a share of the cost.
    let tufts = max(u32(ceil(f32((P.flags.y + 2u) / 3u) * detail)), 1u);
    let wide = 1.0 / max(detail, 0.1);
    for (var c = 0u; c < tufts; c++) {
        let hc = pcg(seed + c * 0x9e3779b9u);
        let root = vec2<f32>(unit(hc), unit(hc >> 16u)) * 0.84 + 0.08;
        for (var k = 0u; k < 3u; k++) {
            let h1 = pcg(hc + k * 0x85ebca6bu);
            let h2 = pcg(h1);
            let base = root + (vec2<f32>(unit(h1), unit(h1 >> 16u)) - 0.5) * 0.1;
            let tall = min(height * patchy * (0.5 + 0.6 * unit(h2)), 0.98);
            // Combed, give or take; bent the more the taller.
            let lean_a = comb + (unit(h2 >> 16u) - 0.5) * 1.6;
            let bend = (0.25 + 0.45 * unit(h1 ^ h2)) * tall;
            let dir = vec2<f32>(cos(lean_a), sin(lean_a));
            let tip_xz = clamp(base + dir * bend, vec2<f32>(0.01), vec2<f32>(0.99));
            let w0 = (0.022 + 0.016 * unit(h2 >> 8u)) * wide;
            // The blade's box first: most rays pass by.
            let blo = vec3<f32>(min(base, tip_xz).x - w0, 0.0, min(base, tip_xz).y - w0);
            let bhi = vec3<f32>(max(base, tip_xz).x + w0, tall, max(base, tip_xz).y + w0);
            let ba = (blo - o) * inv;
            let bb = (bhi - o) * inv;
            let bnear = max(max(min(ba.x, bb.x), min(ba.y, bb.y)), min(ba.z, bb.z));
            let bfar = min(min(max(ba.x, bb.x), max(ba.y, bb.y)), max(ba.z, bb.z));
            if (bfar < max(bnear, t0) || bnear > best) {
                continue;
            }
            // Flat across its lean, a little turned.
            let face = lean_a + 1.5707963 + (unit(h1 >> 8u) - 0.5) * 0.7;
            let side = vec3<f32>(cos(face), 0.0, sin(face));
            let d = tip_xz - base;
            // Along the curve: the lean grows as the square of the way up,
            // the tip a little lower for it.
            var cs: array<vec3<f32>, 4>;
            var ws = array<f32, 4>(w0, w0 * 0.8, w0 * 0.5, 0.0);
            for (var j = 0; j < 4; j++) {
                let sj = f32(j) / 3.0;
                let xz = base + d * (sj * sj);
                cs[j] = vec3<f32>(xz.x, tall * sj * (1.0 - 0.18 * sj * bend / max(tall, 1e-3)), xz.y);
            }
            var hit_t = -1.0;
            var seg = 0;
            for (var j = 0; j < 3; j++) {
                let a0 = cs[j] - side * ws[j];
                let a1 = cs[j] + side * ws[j];
                let b0 = cs[j + 1] - side * ws[j + 1];
                let b1 = cs[j + 1] + side * ws[j + 1];
                var tt = triangle(o, rd, a0, a1, b1, t0, best);
                if (j < 2) {
                    let t2 = triangle(o, rd, a0, b1, b0, t0, best);
                    if (t2 > 0.0 && (tt < 0.0 || t2 < tt)) {
                        tt = t2;
                    }
                }
                if (tt > 0.0 && (hit_t < 0.0 || tt < hit_t)) {
                    hit_t = tt;
                    seg = j;
                }
            }
            if (hit_t > 0.0) {
                best = hit_t;
                found = true;
                let x = o + rd * hit_t;
                let c0 = cs[seg];
                let c1 = cs[seg + 1];
                let along = clamp((x.y - c0.y) / max(c1.y - c0.y, 1e-4), 0.0, 1.0);
                let centre = mix(c0, c1, along);
                let width = max(mix(ws[seg], ws[seg + 1], along), 1e-4);
                let u = clamp(dot(x - centre, side) / width, -1.0, 1.0);
                // The face's normal toward the eyes, rounded across.
                var nf = normalize(cross(side, c1 - c0));
                if (dot(nf, rd) > 0.0) {
                    nf = -nf;
                }
                (*h).normal = normalize(nf * sqrt(1.0 - u * u * 0.6) + side * (u * 0.75));
                (*h).up = clamp(x.y / tall, 0.0, 1.0);
                (*h).quad = h1;
            }
        }
    }
    if (found) {
        (*h).t = best;
    }
    return found;
}

// ---- shaped blocks ------------------------------------------------------------

struct Quad {
    origin: vec3<f32>,
    u: vec3<f32>,
    v: vec3<f32>,
    // The texture's coordinates at the corner, and how they go along u
    // (xy) and along v (zw).
    st: vec2<f32>,
    ds: vec4<f32>,
    layer: u32,
    tinted: bool,
    holes: bool,
    triangle: bool,
    // Its layer is in the fine atlas.
    fine: bool,
}

fn quad_at(i: u32) -> Quad {
    let at = u32(P.lens.z) + i * 4u;
    let a = materials[at];
    let b = materials[at + 1u];
    let c = materials[at + 2u];
    let d = materials[at + 3u];
    var q: Quad;
    q.origin = bitcast<vec3<f32>>(a.xyz);
    q.layer = a.w & 0xffffu;
    q.tinted = ((a.w >> 18u) & 1u) != 0u;
    q.holes = ((a.w >> 19u) & 1u) != 0u;
    q.triangle = ((a.w >> 20u) & 1u) != 0u;
    q.fine = ((a.w >> 21u) & 1u) != 0u;
    q.u = bitcast<vec3<f32>>(b.xyz);
    q.v = bitcast<vec3<f32>>(c.xyz);
    q.st = vec2<f32>(bitcast<f32>(b.w), bitcast<f32>(c.w));
    q.ds = bitcast<vec4<f32>>(d);
    return q;
}

// Where on a face the point h (the block's space) lies: (a, b) along its
// edges, which need not be square to each other.
fn quad_coords(q: Quad, h: vec3<f32>) -> vec2<f32> {
    let d = h - q.origin;
    let uu = dot(q.u, q.u);
    let uv = dot(q.u, q.v);
    let vv = dot(q.v, q.v);
    let du = dot(d, q.u);
    let dv = dot(d, q.v);
    return vec2<f32>(vv * du - uv * dv, uu * dv - uv * du) / max(uu * vv - uv * uv, 1e-20);
}

// Whether (a, b) is on the face: its parallelogram, or its triangle.
fn quad_inside(q: Quad, ab: vec2<f32>) -> bool {
    if (any(ab < vec2<f32>(0.0)) || any(ab > vec2<f32>(1.0))) {
        return false;
    }
    return !q.triangle || ab.x + ab.y <= 1.0;
}

// The texture's coordinates at (a, b) on a face.
fn quad_uv(q: Quad, ab: vec2<f32>) -> vec2<f32> {
    return q.st + ab.x * q.ds.xy + ab.y * q.ds.zw;
}

// A face's texture at uv, seen from t away.
fn quad_texel(q: Quad, uv: vec2<f32>, t: f32) -> vec4<f32> {
    if (q.fine) {
        return textureSampleLevel(fine_atlas, atlas_sampler, uv, i32(q.layer), fine_lod(t, 1.0));
    }
    return textureSampleLevel(atlas, atlas_sampler, uv, i32(q.layer), texture_lod(t, 1.0));
}

// The nearest of the `count` faces from `first` of the model of the block
// at `owner` that a ray from ro along rd crosses between t0 and t1 (holes
// in their texture let it through): (t, the face's number), or y < 0.
fn faces_hit(first: u32, count: u32, ro: vec3<f32>, rd: vec3<f32>, owner: vec3<i32>, t0: f32, t1: f32, cell: vec3<i32>) -> vec2<f32> {
    let o = ro - vec3<f32>(owner);
    var best = vec2<f32>(t1, -1.0);
    for (var k = 0u; k < count; k++) {
        let q = quad_at(first + k);
        let n = cross(q.u, q.v);
        let denom = dot(rd, n);
        if (abs(denom) < 1e-12) {
            continue;
        }
        let t = dot(q.origin - o, n) / denom;
        // A face on the side the ray came in by counts (t at t0).
        if (t <= 1e-5 || t < t0 - 1e-3 || t >= best.x) {
            continue;
        }
        let ab = quad_coords(q, o + rd * t);
        if (!quad_inside(q, ab)) {
            continue;
        }
        if (q.holes && !covers(quad_texel(q, quad_uv(q, ab), t).a, cell)) {
            continue;
        }
        best = vec2<f32>(t, f32(k));
    }
    return best;
}

// The face of a model met in a cell: how far, its number in the model
// (-1: none), the model's material and its block.
struct ShapedHit {
    t: f32,
    quad: i32,
    mat: u32,
    cell: vec3<i32>,
}

// The nearest face a ray from ro along rd crosses in the cell at `cell`,
// of material mat, between t0 and t1: of its own model, or of the models
// of the neighbours that reach into it.
fn shaped_hit(mat: u32, ro: vec3<f32>, rd: vec3<f32>, cell: vec3<i32>, t0: f32, t1: f32) -> ShapedHit {
    var best: ShapedHit;
    best.t = t1;
    best.quad = -1;
    best.mat = mat;
    best.cell = cell;
    let w = materials[mat * 3u + 1u];
    // The box around the model's faces first: most rays miss a carpet.
    let o = ro - vec3<f32>(cell);
    let b = w.w;
    let lo = vec3<f32>(f32(b & 31u), f32((b >> 5u) & 31u), f32((b >> 10u) & 31u)) / 16.0 - 1e-3;
    let hi = vec3<f32>(f32((b >> 15u) & 31u), f32((b >> 20u) & 31u), f32((b >> 25u) & 31u)) / 16.0 + 1e-3;
    let inv = 1.0 / select(rd, select(vec3<f32>(-1e-12), vec3<f32>(1e-12), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-12));
    let ta = (lo - o) * inv;
    let tb = (hi - o) * inv;
    let near = max(max(min(ta.x, tb.x), min(ta.y, tb.y)), min(ta.z, tb.z));
    let far = min(min(max(ta.x, tb.x), max(ta.y, tb.y)), max(ta.z, tb.z));
    if (w.z > 0u && far >= max(near, 0.0) && near <= t1) {
        let own = faces_hit(w.y, w.z, ro, rd, cell, t0, t1, cell);
        if (own.y >= 0.0) {
            best.t = own.x;
            best.quad = i32(own.y);
        }
    }
    var ghosts = materials[mat * 3u + 2u].w;
    while (ghosts != 0u) {
        let bit = firstTrailingBit(ghosts);
        ghosts &= ghosts - 1u;
        let n = cell + vec3<i32>(i32(bit % 3u) - 1, i32((bit / 3u) % 3u) - 1, i32(bit / 9u) - 1);
        let nm = material_at(n);
        if (nm == 0u || class_of(materials[nm * 3u]) != CLASS_SHAPED) {
            continue;
        }
        let nw = materials[nm * 3u + 1u];
        let g = faces_hit(nw.y, nw.z, ro, rd, n, t0, best.t, cell);
        if (g.y >= 0.0) {
            best.t = g.x;
            best.quad = i32(g.y);
            best.mat = nm;
            best.cell = n;
        }
    }
    return best;
}

fn level_offset(l: u32) -> u32 {
    return P.level_off[l >> 2u][l & 3u];
}

fn level_width(l: u32) -> u32 {
    return P.level_w[l >> 2u][l & 3u];
}

// One above the highest block a ray can reach in the square of 2^l chunks
// holding chunk (cx, cz), from the bottom of the scene.
fn top_at(l: u32, cx: i32, cz: i32) -> i32 {
    return i32(pyramid[level_offset(l) + u32(cz >> l) * level_width(l) + u32(cx >> l)]);
}

fn has_bit(lo: u32, hi: u32, i: u32) -> bool {
    if (i < 32u) {
        return ((lo >> i) & 1u) != 0u;
    }
    return ((hi >> (i - 32u)) & 1u) != 0u;
}

// The bits set below bit i.
fn rank(lo: u32, hi: u32, i: u32) -> u32 {
    if (i < 32u) {
        return countOneBits(lo & ((1u << i) - 1u));
    }
    return countOneBits(lo) + countOneBits(hi & ((1u << (i - 32u)) - 1u));
}

fn voxel_material(index: u32) -> u32 {
    let w = voxels[index >> 1u];
    return (w >> ((index & 1u) * 16u)) & 0xffffu;
}

// The material of the block at v (0: air, or nothing kept there).
fn material_at(v: vec3<i32>) -> u32 {
    let dims = vec3<i32>(P.grid.x * 16, P.grid.z, P.grid.y * 16);
    if (any(v < vec3<i32>(0)) || any(v >= dims)) {
        return 0u;
    }
    let cx = v.x >> 4u;
    let cz = v.z >> 4u;
    if (v.y >= top_at(0u, cx, cz)) {
        return 0u;
    }
    let slot = grid[u32(cz) * u32(P.grid.x) + u32(cx)];
    if (slot == 0u) {
        return 0u;
    }
    let rec = (slot - 1u) * P.info.x;
    let entry = records[rec + 4u + u32(v.y >> 4u)];
    if (entry == 0u) {
        return 0u;
    }
    if ((entry & UNIFORM) != 0u) {
        return entry & 0xffffu;
    }
    let base = records[rec + 1u];
    let root = base + entry - 1u;
    let b = (v & vec3<i32>(15)) >> vec3<u32>(2u);
    let bi = u32(b.x + b.z * 4 + b.y * 16);
    let mlo = tree[root];
    let mhi = tree[root + 1u];
    if (!has_bit(mlo, mhi, bi)) {
        return 0u;
    }
    let brick = base + tree[root + 2u] + rank(mlo, mhi, bi) * 3u;
    let w = v & vec3<i32>(3);
    let vi = u32(w.x + w.z * 4 + w.y * 16);
    let blo = tree[brick];
    let bhi = tree[brick + 1u];
    if (!has_bit(blo, bhi, vi)) {
        return 0u;
    }
    let data = tree[brick + 2u];
    if ((data & UNIFORM) != 0u) {
        return data & 0xffffu;
    }
    return voxel_material(records[rec + 2u] + data + rank(blo, bhi, vi));
}

fn class_of(m: vec4<u32>) -> u32 {
    return (m.y >> 16u) & 7u;
}

// The texture of the face of material m a ray going along rd entered at p
// through a face across `axis`: its coordinates and its layer.
fn face_uv(m: vec4<u32>, p: vec3<f32>, axis: i32, rd: vec3<f32>) -> vec3<f32> {
    let f = fract(p);
    var uv: vec2<f32>;
    var up = false;
    if (axis == 1) {
        up = rd.y < 0.0;
        uv = vec2<f32>(f.x, f.z);
    } else if (axis == 0) {
        // East (+x) when the ray goes west.
        uv = vec2<f32>(select(f.z, 1.0 - f.z, rd.x < 0.0), 1.0 - f.y);
    } else {
        // South (+z) when the ray goes north.
        uv = vec2<f32>(select(1.0 - f.x, f.x, rd.z < 0.0), 1.0 - f.y);
    }
    // A log's ends are across its axis: 0 y, 1 x, 2 z.
    let log_axis = (m.y >> 19u) & 3u;
    let ends = select(select(2, 0, log_axis == 1u), 1, log_axis == 0u);
    var layer: u32;
    if (axis == ends) {
        if (axis == 1 && !up) {
            layer = m.y & 0xffffu;
        } else {
            layer = m.x & 0xffffu;
        }
    } else {
        layer = m.x >> 16u;
        if (axis != 1 && log_axis != 0u) {
            // A log lying down: its bark runs along it.
            uv = vec2<f32>(uv.y, uv.x);
        }
    }
    return vec3<f32>(uv, f32(layer));
}

// The first block along a ray from ro (inside the scene or not) that stops
// it, up to tmax.
// Modes of trace: what the eyes and the bounces see (water stops them, at
// its surface), a shadow ray's (water lets it through; where it met water
// first is kept), and what a ray under water sees: the water around it
// keeps only the blocks of its surface layer (those beside air), so that
// one of them met through its side or its top is more of the same water,
// and only one met from below is its surface.
const SEE: u32 = 0u;
const SHADOW: u32 = 1u;
const UNDER_WATER: u32 = 2u;

fn trace(ro: vec3<f32>, rd: vec3<f32>, tmax: f32, mode: u32) -> Hit {
    var h: Hit;
    h.water = -1.0;
    h.found = false;
    h.t = tmax;
    h.mat = 0u;
    h.axis = 1;
    let dims = vec3<i32>(P.grid.x * 16, P.grid.z, P.grid.y * 16);
    let size = vec3<f32>(dims);
    let safe = select(rd, select(vec3<f32>(-1e-12), vec3<f32>(1e-12), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-12));
    let inv = 1.0 / safe;
    let t0s = -ro * inv;
    let t1s = (size - ro) * inv;
    let tlo = min(t0s, t1s);
    let thi = max(t0s, t1s);
    let t_in = max(max(tlo.x, tlo.y), tlo.z);
    let t_out = min(min(min(thi.x, thi.y), thi.z), tmax);
    var t = max(t_in, 0.0);
    if (t >= t_out) {
        return h;
    }
    var axis = -1;
    if (t_in > 0.0) {
        if (tlo.x >= tlo.y && tlo.x >= tlo.z) {
            axis = 0;
        } else if (tlo.y >= tlo.z) {
            axis = 1;
        } else {
            axis = 2;
        }
    }
    var v = clamp(vec3<i32>(floor(ro + rd * t)), vec3<i32>(0), dims - 1);
    for (var i = 0; i < MAX_STEPS; i++) {
        // The largest box around v with nothing to stop at, or a block.
        var lo = v;
        var hi = v + 1;
        var mat = 0u;
        let cx = v.x >> 4u;
        let cz = v.z >> 4u;
        let top0 = top_at(0u, cx, cz);
        if (v.y >= top0) {
            // Above everything there: the widest square of the pyramid
            // whose land is all below.
            var l = 0u;
            var top = top0;
            loop {
                if (l + 1u >= P.info.y) {
                    break;
                }
                let up = top_at(l + 1u, cx, cz);
                if (v.y < up) {
                    break;
                }
                l += 1u;
                top = up;
            }
            let cell = 16 << l;
            lo = vec3<i32>(((cx >> l) << l) * 16, top, ((cz >> l) << l) * 16);
            hi = vec3<i32>(lo.x + cell, dims.y, lo.z + cell);
        } else {
            let slot = grid[u32(cz) * u32(P.grid.x) + u32(cx)];
            let rec = (slot - 1u) * P.info.x;
            let entry = records[rec + 4u + u32(v.y >> 4u)];
            if (entry == 0u) {
                lo = v & vec3<i32>(-16);
                hi = lo + 16;
            } else if ((entry & UNIFORM) != 0u) {
                mat = entry & 0xffffu;
            } else {
                let base = records[rec + 1u];
                let root = base + entry - 1u;
                let b = (v & vec3<i32>(15)) >> vec3<u32>(2u);
                let bi = u32(b.x + b.z * 4 + b.y * 16);
                let mlo = tree[root];
                let mhi = tree[root + 1u];
                if (!has_bit(mlo, mhi, bi)) {
                    lo = v & vec3<i32>(-4);
                    hi = lo + 4;
                } else {
                    let brick = base + tree[root + 2u] + rank(mlo, mhi, bi) * 3u;
                    let w = v & vec3<i32>(3);
                    let vi = u32(w.x + w.z * 4 + w.y * 16);
                    let blo = tree[brick];
                    let bhi = tree[brick + 1u];
                    if (has_bit(blo, bhi, vi)) {
                        let data = tree[brick + 2u];
                        if ((data & UNIFORM) != 0u) {
                            mat = data & 0xffffu;
                        } else {
                            mat = voxel_material(records[rec + 2u] + data + rank(blo, bhi, vi));
                        }
                    }
                }
            }
        }
        if (mat != 0u && class_of(materials[mat * 3u]) == CLASS_BLADES) {
            // Blades of grass, fewer far off (where they are smaller than
            // a pixel: the ground under them shows their colours).
            let pixel = t * P.up.w;
            let keep = clamp((0.25 - pixel) / 0.15, 0.0, 1.0);
            if (P.flags.y > 0u && SHARP && LOD_U < keep) {
                let exit = (select(vec3<f32>(v), vec3<f32>(v + 1), rd > vec3<f32>(0.0)) - ro) * inv;
                let tall_grass = ((materials[mat * 3u].y >> 19u) & 3u) == 1u;
                // All the blades up close; past where a blade is some
                // 0.02 of a block a pixel, fewer and wider (a quarter at
                // most), half as many for a shadow.
                let detail = clamp(0.02 / max(pixel, 1e-6), 0.25, 1.0) * select(1.0, 0.5, mode == SHADOW);
                if (blades_hit(v, ro, rd, t, min(min(exit.x, exit.y), exit.z) + 1e-4, tall_grass, detail, &h)) {
                    h.found = true;
                    h.mat = mat;
                    h.axis = -2;
                    h.cell = v;
                    return h;
                }
            }
        } else if (mat != 0u && class_of(materials[mat * 3u]) == CLASS_SHAPED) {
            // A model's faces, inside the cell.
            let exit = (select(vec3<f32>(v), vec3<f32>(v + 1), rd > vec3<f32>(0.0)) - ro) * inv;
            let q = shaped_hit(mat, ro, rd, v, t, min(min(exit.x, exit.y), exit.z) + 1e-4);
            if (q.quad >= 0) {
                h.found = true;
                h.t = q.t;
                h.mat = q.mat;
                h.axis = -1;
                h.quad = u32(q.quad);
                h.cell = q.cell;
                return h;
            }
        } else if (mat != 0u && axis >= 0) {
            let m = materials[mat * 3u];
            var stops = true;
            if (class_of(m) == CLASS_WATER && P.water.w > 0.0 && mode == SHADOW) {
                stops = false;
                if (h.water < 0.0) {
                    h.water = t;
                }
            }
            if (class_of(m) == CLASS_WATER && mode == UNDER_WATER && !(axis == 1 && rd.y > 0.0)) {
                stops = false;
            }
            if (class_of(m) == CLASS_CUTOUT) {
                // Through the holes of leaves and glass.
                let uvl = face_uv(m, ro + rd * t, axis, rd);
                stops = covers(textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), texture_lod(t, abs(rd[axis]))).a, v);
            }
            if (stops) {
                h.found = true;
                h.t = t;
                h.mat = mat;
                h.axis = axis;
                return h;
            }
        }
        // Out of the box, into the next cell.
        let bound = select(vec3<f32>(lo), vec3<f32>(hi), rd > vec3<f32>(0.0));
        let tb = (bound - ro) * inv;
        var a = 0;
        var te = tb.x;
        if (tb.y < te) {
            a = 1;
            te = tb.y;
        }
        if (tb.z < te) {
            a = 2;
            te = tb.z;
        }
        t = max(t, te);
        if (t >= t_out) {
            break;
        }
        var nv = clamp(vec3<i32>(floor(ro + rd * t)), lo, hi - 1);
        if (a == 0) {
            nv.x = select(lo.x - 1, hi.x, rd.x > 0.0);
        } else if (a == 1) {
            nv.y = select(lo.y - 1, hi.y, rd.y > 0.0);
        } else {
            nv.z = select(lo.z - 1, hi.z, rd.z > 0.0);
        }
        if (any(nv < vec3<i32>(0)) || any(nv >= dims)) {
            break;
        }
        v = nv;
        axis = a;
    }
    return h;
}

// Random numbers (PCG).
fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rand(s: ptr<function, u32>) -> f32 {
    *s = pcg(*s);
    return f32(*s >> 8u) / 16777216.0;
}

fn basis(n: vec3<f32>) -> mat3x3<f32> {
    let a = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(n.x) > 0.5);
    let b = normalize(cross(n, a));
    let t = cross(b, n);
    return mat3x3<f32>(t, b, n);
}

fn cosine_sample(n: vec3<f32>, s: ptr<function, u32>) -> vec3<f32> {
    let r1 = rand(s);
    let r2 = rand(s);
    let phi = 2.0 * PI * r1;
    let r = sqrt(r2);
    return normalize(basis(n) * vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(1.0 - r2, 0.0))));
}

// A direction toward a point of the sun's disc.
fn sun_sample(s: ptr<function, u32>) -> vec3<f32> {
    let c = 1.0 - rand(s) * (1.0 - P.sun.w);
    let st = sqrt(max(1.0 - c * c, 0.0));
    let phi = 2.0 * PI * rand(s);
    return normalize(basis(P.sun.xyz) * vec3<f32>(st * cos(phi), st * sin(phi), c));
}

fn observer_r() -> f32 {
    return BOTTOM + max(P.air.w, 0.001);
}

// The sky's light along d (the sun's disc aside), from the sky-view table.
fn sky(d: vec3<f32>) -> vec3<f32> {
    let r = observer_r();
    var cos_az = 1.0;
    let ls = length(P.sun.xz);
    let ld = length(d.xz);
    if (ls > 1e-4 && ld > 1e-4) {
        cos_az = dot(P.sun.xz / ls, d.xz / ld);
    }
    let l = textureSampleLevel(sky_view_lut, lut_sampler, sky_view_uv(r, d.y, cos_az), 0.0).rgb;
    return l * P.sun_light.rgb * P.sun_light.w;
}

// The sun's illuminance once through the air, at the eyes' height.
fn sun_through_air() -> vec3<f32> {
    let r = observer_r();
    let mu = P.sun.y;
    if (hits_ground(r, mu)) {
        return vec3<f32>(0.0);
    }
    return P.sun_light.rgb * textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, mu), 0.0).rgb;
}

// Light the air scatters more than once, a unit of scattering (Hillaire's
// isotropic approximation), at the eyes' height.
fn multi_scattering() -> vec3<f32> {
    let uv = vec2<f32>(P.sun.y * 0.5 + 0.5, clamp(P.air.w / (TOP - BOTTOM), 0.0, 1.0));
    let st = (uv * (MULTI_SIZE - 1.0) + 0.5) / MULTI_SIZE;
    return textureSampleLevel(multi_lut, lut_sampler, st, 0.0).rgb * P.sun_light.rgb * P.sun_light.w;
}

// The media of the scene, each thinning exponentially with height: 0 the
// air, 1 the haze (aerosols), 2 the fog. Per block (a metre).
fn medium_base(k: i32) -> f32 {
    if (k == 2) {
        return P.fog.y;
    }
    return P.media.y;
}

fn medium_height(k: i32) -> f32 {
    if (k == 0) {
        return RAYLEIGH_HEIGHT * 1000.0;
    }
    if (k == 1) {
        return MIE_HEIGHT * 1000.0;
    }
    return P.fog.z;
}

fn medium_extinction(k: i32) -> vec3<f32> {
    if (k == 0) {
        return RAYLEIGH_SCATTERING * 0.001 * P.air.x;
    }
    if (k == 1) {
        return vec3<f32>(MIE_EXTINCTION * 0.001 * P.air.y);
    }
    return vec3<f32>(P.fog.x);
}

fn medium_scattering(k: i32) -> vec3<f32> {
    if (k == 1) {
        return vec3<f32>(MIE_SCATTERING * 0.001 * P.air.y);
    }
    return medium_extinction(k);
}

fn medium_phase(k: i32, c: f32) -> f32 {
    if (k == 0) {
        return rayleigh_phase(c);
    }
    if (k == 1) {
        return mie_phase(c, P.air.z);
    }
    return hg_phase(c, P.fog.w);
}

fn density(k: i32, y: f32) -> f32 {
    return exp(clamp(-(y - medium_base(k)) / medium_height(k), -40.0, 8.0));
}

// The integral of the density along a ray from height oy going up dy a
// block, over t blocks.
fn depth_along(k: i32, oy: f32, dy: f32, t: f32) -> f32 {
    let h = medium_height(k);
    let a = density(k, oy);
    if (abs(dy * t) < h * 1e-3) {
        return a * t;
    }
    let b = density(k, oy + dy * t);
    return h / dy * (a - b);
}

// The distance along the ray at which the integral of the density reaches
// `depth` (the inverse of depth_along).
fn distance_at(k: i32, oy: f32, dy: f32, depth: f32) -> f32 {
    let h = medium_height(k);
    let a = density(k, oy);
    if (abs(dy) < 1e-5) {
        return depth / max(a, 1e-30);
    }
    let inner = a - depth * dy / h;
    if (inner <= 0.0) {
        return 1e30;
    }
    return (medium_base(k) - oy - h * log(inner)) / dy;
}

fn medium_on(k: i32) -> bool {
    return dot(medium_extinction(k), vec3<f32>(1.0)) > 0.0;
}

// How much of the sun gets down to height y through the scene's media.
fn sun_through_media(y: f32) -> vec3<f32> {
    let dy = max(P.sun.y, 0.02);
    var depth = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        if (medium_on(k)) {
            depth += medium_extinction(k) * medium_height(k) / dy * density(k, y);
        }
    }
    return exp(-depth);
}

// The light the media scatter toward the eyes along a ray from ro, over
// t_end blocks (to what it hit, or out of the scene), and how much of what
// lies beyond gets through: one point of scattering, drawn in proportion
// to the media's density and transmittance (`first`: the air and the haze
// too; a ray out of the scene has them in the sky already).
struct Through {
    transmittance: vec3<f32>,
    light: vec3<f32>,
}

fn through_media(ro: vec3<f32>, rd: vec3<f32>, t_end: f32, all: bool, seed: ptr<function, u32>) -> Through {
    var out: Through;
    out.transmittance = vec3<f32>(1.0);
    out.light = vec3<f32>(0.0);
    var depth = vec3<f32>(0.0);
    var share = array<f32, 3>(0.0, 0.0, 0.0);
    var total = 0.0;
    for (var k = 0; k < 3; k++) {
        if (!medium_on(k) || (!all && k < 2)) {
            continue;
        }
        let d = depth_along(k, ro.y, rd.y, t_end);
        let tau = medium_extinction(k) * d;
        depth += tau;
        share[k] = (tau.x + tau.y + tau.z) / 3.0;
        total += share[k];
    }
    out.transmittance = exp(-depth);
    if (total < 1e-5) {
        return out;
    }
    // A medium in proportion to its depth, then a distance in it.
    let pick = rand(seed) * total;
    var k = 2;
    if (pick < share[0]) {
        k = 0;
    } else if (pick < share[0] + share[1]) {
        k = 1;
    }
    let sigma_k = (medium_extinction(k).x + medium_extinction(k).y + medium_extinction(k).z) / 3.0;
    let goal = -log(1.0 - rand(seed) * (1.0 - exp(-share[k])));
    let s = clamp(distance_at(k, ro.y, rd.y, goal / max(sigma_k, 1e-30)), 0.0, t_end);
    let x = ro + rd * s;
    // The probability of that distance, over the three ways to draw it.
    var pdf = 0.0;
    var depth_s = vec3<f32>(0.0);
    var scattering = vec3<f32>(0.0);
    var phased = vec3<f32>(0.0);
    let c = dot(rd, P.sun.xyz);
    for (var j = 0; j < 3; j++) {
        if (!medium_on(j) || (!all && j < 2)) {
            continue;
        }
        let rho = density(j, x.y);
        let dj = depth_along(j, ro.y, rd.y, s);
        depth_s += medium_extinction(j) * dj;
        let sj = (medium_extinction(j).x + medium_extinction(j).y + medium_extinction(j).z) / 3.0;
        if (share[j] > 0.0) {
            pdf += share[j] / total * sj * rho * exp(-sj * dj) / max(1.0 - exp(-share[j]), 1e-8);
        }
        scattering += medium_scattering(j) * rho;
        phased += medium_scattering(j) * rho * medium_phase(j, c);
    }
    if (pdf <= 0.0) {
        return out;
    }
    // The sun there, unless a block hides it (the shafts of light), as
    // much as the clouds let through.
    var sun = SUN_LIGHT * sun_through_media(x.y);
    if (P.media.x > 0.5 && P.sun.y > -0.02) {
        let shadow = trace(x, P.sun.xyz, 1e30, SHADOW);
        if (shadow.found) {
            sun = vec3<f32>(0.0);
        } else {
            sun *= cloud_shadow(x, seed);
        }
    }
    let inscatter = phased * sun + scattering * multi_scattering();
    out.light = exp(-depth_s) * inscatter / pdf;
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(c, vec3<f32>(2.2));
}

fn unpack_rgb(u: u32) -> vec3<f32> {
    return srgb_to_linear(vec3<f32>(f32(u & 255u), f32((u >> 8u) & 255u), f32((u >> 16u) & 255u)) / 255.0);
}

fn tonemap(c: vec3<f32>) -> vec3<f32> {
    return tone(c, P.forward.w);
}

// ---- clouds ---------------------------------------------------------------

fn hash3(p: vec3<i32>) -> f32 {
    let h = pcg(u32(p.x) * 73856093u ^ u32(p.y) * 19349663u ^ u32(p.z) * 83492791u);
    return f32(h >> 8u) / 16777216.0;
}

fn value_noise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash3(i), hash3(i + vec3<i32>(1, 0, 0)), u.x);
    let b = mix(hash3(i + vec3<i32>(0, 1, 0)), hash3(i + vec3<i32>(1, 1, 0)), u.x);
    let c = mix(hash3(i + vec3<i32>(0, 0, 1)), hash3(i + vec3<i32>(1, 0, 1)), u.x);
    let d = mix(hash3(i + vec3<i32>(0, 1, 1)), hash3(i + vec3<i32>(1, 1, 1)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

fn fbm(p: vec3<f32>, octaves: i32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    var q = p;
    for (var k = 0; k < octaves; k++) {
        sum += amp * value_noise(q);
        norm += amp;
        q = q * 2.03 + vec3<f32>(17.1, 3.7, 9.3);
        amp *= 0.5;
    }
    return sum / norm;
}

fn clouds_on() -> bool {
    return P.clouds.w > 0.0 && P.clouds.x > 0.0;
}

// The clouds' extinction at x: billows of noise, flat underneath and
// rounded on top, as many as the cover asks for.
fn cloud_density(x: vec3<f32>, octaves: i32) -> f32 {
    let h = (x.y - P.clouds.y) / P.clouds.z;
    if (h <= 0.0 || h >= 1.0) {
        return 0.0;
    }
    let profile = smoothstep(0.0, 0.12, h) * smoothstep(1.0, 0.35, h);
    let q = (x + vec3<f32>(P.wind.x, 0.0, P.wind.y)) * P.wind.z;
    let shape = fbm(vec3<f32>(q.x, q.y * 2.0, q.z), octaves);
    let cover = P.clouds.x;
    let d = clamp((shape * mix(0.6, 1.0, profile) - (1.0 - cover)) / max(cover, 0.05), 0.0, 1.0) * profile;
    return d * P.clouds.w;
}

// Where a ray from ro along rd is between the clouds' base and top.
fn cloud_span(ro: vec3<f32>, rd: vec3<f32>) -> vec2<f32> {
    let lo = P.clouds.y;
    let hi = P.clouds.y + P.clouds.z;
    if (abs(rd.y) < 1e-5) {
        if (ro.y > lo && ro.y < hi) {
            return vec2<f32>(0.0, FAR);
        }
        return vec2<f32>(1.0, 0.0);
    }
    let a = (lo - ro.y) / rd.y;
    let b = (hi - ro.y) / rd.y;
    return vec2<f32>(max(min(a, b), 0.0), min(max(a, b), FAR));
}

// How much of the sun gets through the clouds to x (a few steps toward it,
// their shapes coarser).
fn cloud_shadow(x: vec3<f32>, seed: ptr<function, u32>) -> f32 {
    if (!clouds_on() || P.sun.y <= 0.0) {
        return 1.0;
    }
    let span = cloud_span(x, P.sun.xyz);
    if (span.y <= span.x) {
        return 1.0;
    }
    let steps = 4;
    let dt = (span.y - span.x) / f32(steps);
    let j = rand(seed);
    var depth = 0.0;
    for (var k = 0; k < steps; k++) {
        depth += cloud_density(x + P.sun.xyz * (span.x + (f32(k) + j) * dt), 3) * dt;
    }
    return exp(-depth);
}

// A ray meeting the clouds before t_end: where, and the light they send
// back there (the sun through them, scattered many times as octaves of
// fading phases, and the sky's light); t < 0: it went through.
struct CloudHit {
    t: f32,
    light: vec3<f32>,
}

fn cloud_hit(ro: vec3<f32>, rd: vec3<f32>, t_end: f32, seed: ptr<function, u32>) -> CloudHit {
    var out: CloudHit;
    out.t = -1.0;
    out.light = vec3<f32>(0.0);
    if (!clouds_on()) {
        return out;
    }
    let span = cloud_span(ro, rd);
    let t1 = min(span.y, t_end);
    if (t1 <= span.x) {
        return out;
    }
    // Delta tracking: tentative collisions at the densest the clouds get,
    // each kept in proportion to the density there.
    let most = P.clouds.w;
    var t = span.x;
    for (var k = 0; k < 96; k++) {
        t += -log(1.0 - rand(seed)) / most;
        if (t >= t1) {
            return out;
        }
        let x = ro + rd * t;
        let d = cloud_density(x, 5);
        if (rand(seed) * most < d) {
            let c = dot(rd, P.sun.xyz);
            let through = cloud_shadow(x, seed);
            var sun = vec3<f32>(0.0);
            var a = 1.0;
            var b = 1.0;
            for (var o = 0; o < 4; o++) {
                let g = 0.8 * b;
                let phase = mix(hg_phase(c, g), hg_phase(c, -0.2 * b), 0.3);
                sun += a * phase * pow(through, b);
                a *= 0.5;
                b *= 0.5;
            }
            let h = clamp((x.y - P.clouds.y) / P.clouds.z, 0.0, 1.0);
            let sky_light = sky(vec3<f32>(0.0, 1.0, 0.0)) * mix(0.35, 1.0, h);
            out.t = t;
            out.light = 0.96 * (SUN_LIGHT * sun * 4.0 * PI * 0.25 + sky_light);
            return out;
        }
    }
    return out;
}

// ---- surfaces -------------------------------------------------------------

// What a surface is made of, where a ray met it: its colour, its
// reflectance head-on, how rough it is (alpha, GGX's), how much of it is
// diffuse.
struct Surface {
    albedo: vec3<f32>,
    f0: vec3<f32>,
    alpha: f32,
    diffuse: vec3<f32>,
}

fn schlick(f0: vec3<f32>, c: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - clamp(c, 0.0, 1.0), 5.0);
}

fn ggx_d(nh: f32, a2: f32) -> f32 {
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn smith_g1(nx: f32, a2: f32) -> f32 {
    return 2.0 * nx / (nx + sqrt(a2 + (1.0 - a2) * nx * nx));
}

// The light a surface sends toward v from light of irradiance e coming
// along l (both away from the surface).
fn brdf(s: Surface, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, e: vec3<f32>) -> vec3<f32> {
    let nl = dot(n, l);
    let nv = dot(n, v);
    if (nl <= 0.0 || nv <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let f = schlick(s.f0, dot(v, h));
    let a2 = max(s.alpha * s.alpha, 1e-6);
    let spec = f * ggx_d(max(dot(n, h), 0.0), a2) * smith_g1(nl, a2) * smith_g1(nv, a2) / (4.0 * nl * nv);
    let diff = s.diffuse * (vec3<f32>(1.0) - f) / PI;
    return (diff + spec) * e * nl;
}

// A microfacet normal seen from v (Heitz's sampling of the visible
// normals), in the frame of n.
fn sample_vndf(v: vec3<f32>, alpha: f32, u1: f32, u2: f32) -> vec3<f32> {
    let vh = normalize(vec3<f32>(alpha * v.x, alpha * v.y, v.z));
    let lensq = vh.x * vh.x + vh.y * vh.y;
    var t1 = vec3<f32>(1.0, 0.0, 0.0);
    if (lensq > 0.0) {
        t1 = vec3<f32>(-vh.y, vh.x, 0.0) / sqrt(lensq);
    }
    let t2 = cross(vh, t1);
    let r = sqrt(u1);
    let phi = 2.0 * PI * u2;
    let p1 = r * cos(phi);
    let s = 0.5 * (1.0 + vh.z);
    let p2 = (1.0 - s) * sqrt(max(1.0 - p1 * p1, 0.0)) + s * r * sin(phi);
    let nh = p1 * t1 + p2 * t2 + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * vh;
    return normalize(vec3<f32>(alpha * nh.x, alpha * nh.y, max(0.0, nh.z)));
}

// ---- water ------------------------------------------------------------------

fn wave_height(p: vec2<f32>) -> f32 {
    let q = p * P.water.y;
    let t = P.water.z;
    return value_noise(vec3<f32>(q.x + t * 0.3, t * 0.25, q.y)) * 0.65 + value_noise(vec3<f32>(q.x * 2.7 - t * 0.5, t * 0.4 + 7.0, q.y * 2.7 + 3.1)) * 0.35;
}

// The water's surface turned by its waves.
fn wave_normal(p: vec2<f32>) -> vec3<f32> {
    let e = 0.1 / P.water.y;
    let h = wave_height(p);
    let dx = (wave_height(p + vec2<f32>(e, 0.0)) - h) / e;
    let dz = (wave_height(p + vec2<f32>(0.0, e)) - h) / e;
    let k = P.water.x / P.water.y;
    return normalize(vec3<f32>(-dx * k, 1.0, -dz * k));
}

// How much of light gets through d blocks of water: red goes first.
fn water_through(d: f32) -> vec3<f32> {
    return exp(-vec3<f32>(0.45, 0.11, 0.075) * P.water.w * max(d, 0.0));
}

// The light water scatters toward the eyes over d blocks.
fn water_glow(d: f32) -> vec3<f32> {
    let lit = sky(vec3<f32>(0.0, 1.0, 0.0)) * 0.6 + SUN_LIGHT * max(P.sun.y, 0.0) * 0.08;
    return (vec3<f32>(1.0) - water_through(d)) * vec3<f32>(0.035, 0.13, 0.15) * lit;
}

// Fresnel's reflectance of a smooth surface between two media, eta the
// ratio of their indices (the first over the second).
fn fresnel(cos_i: f32, eta: f32) -> f32 {
    let sin_t2 = eta * eta * max(1.0 - cos_i * cos_i, 0.0);
    if (sin_t2 >= 1.0) {
        return 1.0;
    }
    let cos_t = sqrt(1.0 - sin_t2);
    let rs = (eta * cos_i - cos_t) / (eta * cos_i + cos_t);
    let rp = (cos_i - eta * cos_t) / (cos_i + eta * cos_t);
    return 0.5 * (rs * rs + rp * rp);
}

// ---- puddles ----------------------------------------------------------------

// Where water stands on flat ground: 0 dry, 1 a puddle.
fn puddle(p: vec3<f32>, n: vec3<f32>) -> f32 {
    if (P.wet.y <= 0.0 || n.y < 0.9) {
        return 0.0;
    }
    let q = p.xz * P.wet.z;
    let h = value_noise(vec3<f32>(q.x, 3.7, q.y)) * 0.65 + value_noise(vec3<f32>(q.x * 3.1, 8.3, q.y * 3.1)) * 0.35;
    return smoothstep(0.8 - P.wet.y * 0.5, 0.84 - P.wet.y * 0.5, h);
}

// ---- lights -----------------------------------------------------------------

// The light of one of the glowing blocks near p (those of its chunk and
// the 8 around), drawn at random among them: a point in the block, a
// shadow ray, and the falloff with distance.
fn block_light(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, s: Surface, seed: ptr<function, u32>) -> vec3<f32> {
    if (P.media.z <= 0.0) {
        return vec3<f32>(0.0);
    }
    let c = clamp(vec2<i32>(floor(p.xz / 16.0)), vec2<i32>(0), vec2<i32>(P.grid.x - 1, P.grid.y - 1));
    let cell = u32(c.y * P.grid.x + c.x) * 2u;
    let count = lights[cell + 1u];
    if (count == 0u) {
        return vec3<f32>(0.0);
    }
    let k = lights[cell] + min(u32(rand(seed) * f32(count)), count - 1u);
    let at = u32(P.grid.x * P.grid.y) * 2u + k * 4u;
    let jitter = vec3<f32>(rand(seed), rand(seed), rand(seed)) * 0.5 + 0.25;
    let q = vec3<f32>(f32(lights[at]), f32(lights[at + 1u]), f32(lights[at + 2u])) + jitter;
    let glow = materials[lights[at + 3u] * 3u + 1u].x;
    let to = q - p;
    let d2 = max(dot(to, to), 0.25);
    let d = sqrt(d2);
    let l = to / d;
    if (dot(n, l) <= 0.0) {
        return vec3<f32>(0.0);
    }
    // Up to the light's own block, which it lights from inside.
    let shadow = trace(p, l, max(d - 0.75, 0.0), SHADOW);
    if (shadow.found) {
        return vec3<f32>(0.0);
    }
    let level = f32(glow >> 24u) / 15.0;
    let intensity = level * level * 24.0 * P.media.z;
    return brdf(s, n, v, l, unpack_rgb(glow) * intensity / d2) * f32(count);
}

fn radiance(ro_in: vec3<f32>, rd_in: vec3<f32>, seed: ptr<function, u32>) -> vec3<f32> {
    var ro = ro_in;
    var rd = rd_in;
    var throughput = vec3<f32>(1.0);
    var sum = vec3<f32>(0.0);
    var last_chunk = vec2<i32>(-1000000);
    // Diffuse bounces made; whether the last turn was a mirror's (the eyes'
    // ray counts as one: the sun's disc shows in it); in water or not.
    var bounce = 0u;
    var mirror = true;
    var in_water = false;
    var first = true;
    let realistic = P.water.w > 0.0;
    for (var step = 0u; step < 16u; step++) {
        let hit = trace(ro, rd, 1e30, select(SEE, UNDER_WATER, in_water));
        // Out of the scene, down to the sea around the map.
        var sea_t = -1.0;
        if (!hit.found && !in_water && P.lens.y > 0.5 && rd.y < -1e-4) {
            let ts = (P.media.y - ro.y) / rd.y;
            if (ts > 0.0) {
                sea_t = ts;
            }
        }
        if (first) {
            first = false;
            var t_end = hit.t;
            if (sea_t > 0.0) {
                t_end = sea_t;
            } else if (!hit.found) {
                t_end = FAR;
            }
            // A cloud before what the eyes would see: its light ends the path.
            let cloud = cloud_hit(ro, rd, t_end, seed);
            if (cloud.t >= 0.0) {
                guide(vec3<f32>(1.0), vec3<f32>(0.0), FAR);
                let m = through_media(ro, rd, cloud.t, true, seed);
                return m.light + m.transmittance * cloud.light;
            }
            // The air, the haze and the fog between the eyes and what they see.
            let m = through_media(ro, rd, t_end, hit.found || sea_t > 0.0, seed);
            sum += m.light;
            throughput *= m.transmittance;
        }
        if (in_water) {
            // Through the water to what the ray meets.
            var d = hit.t;
            if (!hit.found) {
                d = 64.0;
            }
            sum += capped(throughput * water_glow(d), bounce);
            throughput *= water_through(d);
        }
        if (sea_t > 0.0) {
            // The sea: the sky mirrored as much as Fresnel says, under the
            // waves, its deep blue for the rest.
            let x = ro + rd * sea_t;
            var n = vec3<f32>(0.0, 1.0, 0.0);
            if (realistic) {
                n = wave_normal(x.xz);
            }
            let c = clamp(-dot(rd, n), 0.0, 1.0);
            let f = fresnel(c, 1.0 / 1.33);
            let r = reflect(rd, n);
            var mirrored = sky(r);
            if (dot(r, P.sun.xyz) > P.sun.w) {
                mirrored += SUN_LIGHT * 40.0;
            }
            // With realistic water, the colour the map's own deep water
            // takes, so that the sea goes on past the map's edge unbroken.
            var deep = vec3<f32>(0.012, 0.045, 0.075) * (sky(vec3<f32>(0.0, 1.0, 0.0)) + SUN_LIGHT * max(P.sun.y, 0.0) * 0.1);
            if (realistic) {
                deep = water_glow(1e4);
            }
            guide(vec3<f32>(1.0), n, sea_t);
            sum += capped(throughput * mix(deep, mirrored, f), bounce);
            break;
        }
        if (!hit.found) {
            var s = sky(rd);
            if (mirror && dot(rd, P.sun.xyz) > P.sun.w) {
                // The sun's disc, bright enough to bloom, not to stay a
                // firefly once added up.
                s += SUN_LIGHT * 40.0;
            }
            guide(vec3<f32>(1.0), vec3<f32>(0.0), FAR);
            sum += capped(throughput * s, bounce);
            break;
        }
        let m = materials[hit.mat * 3u];
        let glow = materials[hit.mat * 3u + 1u].x;
        let look = materials[hit.mat * 3u + 2u];
        let p = ro + rd * hit.t;
        var n = vec3<f32>(0.0);
        var uvl: vec3<f32>;
        var tint: vec3<f32>;
        // The texture's directions on the face, for a pack's normal maps.
        var tangent = vec3<f32>(1.0, 0.0, 0.0);
        var bitangent = vec3<f32>(0.0, 0.0, 1.0);
        var blade = 1.0;
        let is_blade = hit.axis == -2;
        // A model's face with a texture of the fine atlas.
        var fine = false;
        if (is_blade) {
            // A blade of grass, rounded across, toward the eyes: the grass
            // block's colour (its texture averaged, the biome's tint),
            // darker and cooler at its foot where the others shade it,
            // lighter and yellower to its tip; each blade a little its own
            // shade, a few dry ones among them.
            n = hit.normal;
            if (dot(n, rd) > -0.05) {
                n = normalize(n - rd * (dot(n, rd) + 0.05));
            }
            uvl = vec3<f32>(fract(p.xz), f32(m.x & 0xffffu));
            let up = hit.up;
            var col = unpack_rgb(m.z) * mix(vec3<f32>(0.5, 0.56, 0.52), vec3<f32>(1.35, 1.28, 0.78), up);
            col *= 0.82 + 0.36 * unit(pcg(hit.quad));
            col.r *= 0.9 + 0.2 * unit(pcg(hit.quad + 1u));
            if (unit(pcg(hit.quad ^ 0x5bd1e995u)) < 0.07) {
                col = mix(col, vec3<f32>(0.62, 0.52, 0.26) * (0.6 + 0.5 * up), 0.8);
            }
            tint = col;
        } else if (hit.axis >= 0) {
            n[hit.axis] = -sign(rd[hit.axis]);
            uvl = face_uv(m, p, hit.axis, rd);
            let top = hit.axis == 1 && rd.y < 0.0;
            tint = unpack_rgb(select(m.w, m.z, top));
            if (hit.axis == 0) {
                tangent = vec3<f32>(0.0, 0.0, select(1.0, -1.0, rd.x < 0.0));
                bitangent = vec3<f32>(0.0, -1.0, 0.0);
            } else if (hit.axis == 2) {
                tangent = vec3<f32>(select(-1.0, 1.0, rd.z < 0.0), 0.0, 0.0);
                bitangent = vec3<f32>(0.0, -1.0, 0.0);
            }
        } else {
            // A model's face: its own normal, toward the eyes (faces are
            // seen from both sides).
            let q = quad_at(materials[hit.mat * 3u + 1u].y + hit.quad);
            n = normalize(cross(q.u, q.v));
            if (dot(n, rd) > 0.0) {
                n = -n;
            }
            let ab = quad_coords(q, p - vec3<f32>(hit.cell));
            uvl = vec3<f32>(quad_uv(q, clamp(ab, vec2<f32>(0.0), vec2<f32>(1.0))), f32(q.layer));
            fine = q.fine;
            tint = select(vec3<f32>(1.0), unpack_rgb(m.z), q.tinted);
            tangent = normalize(q.u);
            bitangent = normalize(q.v);
        }
        if (realistic && class_of(m) == CLASS_WATER) {
            // Water's surface: a mirror or a window, as Fresnel says; its
            // waves on top.
            if (hit.axis == 1) {
                let w = wave_normal(p.xz);
                n = select(-w, w, n.y > 0.0);
            }
            guide(vec3<f32>(1.0), n, hit.t);
            let c = clamp(-dot(rd, n), 0.0, 1.0);
            let eta = select(1.0 / 1.33, 1.33, in_water);
            let f = fresnel(c, eta);
            let t = refract(rd, n, eta);
            let off = n * max(EPS, max(abs(p.x), max(abs(p.y), abs(p.z))) * 3e-7);
            if (rand(seed) < f || dot(t, t) == 0.0) {
                rd = reflect(rd, n);
                ro = p + off;
            } else {
                rd = normalize(t);
                ro = p - off;
                in_water = !in_water;
            }
            mirror = true;
            continue;
        }
        // Coarser textures the smaller a block is on screen.
        let lod = texture_lod(hit.t, abs(dot(n, rd)));
        // The ground under blades of grass: the grass's colour in their
        // shade, its texture averaged (between thin blades, its pixels
        // would show as a pattern).
        let under = hit.axis == 1 && rd.y < 0.0 && look.z == 1u;
        var tex: vec4<f32>;
        if (fine) {
            tex = textureSampleLevel(fine_atlas, atlas_sampler, uvl.xy, i32(uvl.z), fine_lod(hit.t, abs(dot(n, rd))));
        } else {
            tex = textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), select(lod, 4.0, is_blade || under));
        }
        if (under) {
            tint *= vec3<f32>(0.5, 0.56, 0.52);
        }
        var surf: Surface;
        surf.albedo = min(tex.rgb * tint * blade, vec3<f32>(1.0));
        var metal = bitcast<f32>(look.y);
        var rough = bitcast<f32>(look.x);
        // A pack's LabPBR maps: the normal (and its occlusion), the
        // smoothness, the reflectance or a metal, the emission.
        var ns = n;
        var occlusion = 1.0;
        var emission = 0.0;
        var f0 = 0.04;
        if (P.wet.w > 0.5 && !fine) {
            let nm = textureSampleLevel(normal_maps, atlas_sampler, uvl.xy, i32(uvl.z), lod);
            let xy = nm.rg * 2.0 - 1.0;
            let local = vec3<f32>(xy, sqrt(max(1.0 - dot(xy, xy), 0.0)));
            let bent = normalize(tangent * local.x + bitangent * local.y + n * local.z);
            if (dot(bent, -rd) > 0.02) {
                ns = bent;
            }
            occlusion = nm.b;
            let sp = textureSampleLevel(specular_maps, atlas_sampler, uvl.xy, i32(uvl.z), lod);
            if (sp.r + sp.g + sp.b + sp.a > 0.0) {
                rough = 1.0 - sp.r;
                if (sp.g > 229.5 / 255.0) {
                    metal = 1.0;
                } else {
                    f0 = sp.g;
                    metal = 0.0;
                }
                if (sp.a < 254.5 / 255.0) {
                    emission = sp.a * 255.0 / 254.0;
                }
            }
        }
        // Wet ground: darker and shinier; puddles a mirror of water.
        let wet = P.wet.x;
        let pud = puddle(p, n);
        if (wet > 0.0 || pud > 0.0) {
            surf.albedo *= mix(1.0, 0.55, max(wet, pud));
            rough = mix(rough, 0.3, wet);
            rough = mix(rough, 0.03, pud);
        }
        surf.alpha = max(rough * rough, 0.002);
        surf.f0 = mix(vec3<f32>(mix(f0, 0.02, pud)), surf.albedo, metal);
        surf.diffuse = surf.albedo * (1.0 - metal) * occlusion;
        guide(surf.albedo, ns, hit.t);
        if (emission > 0.0) {
            sum += capped(throughput * surf.albedo * emission * 4.0 * P.media.z, bounce);
        }
        if (((m.y >> 21u) & 1u) != 0u) {
            // A glowing block seen: by the eyes, or by a bounce from too far
            // for its light to be among those drawn there (block_light).
            let c = vec2<i32>(floor(p.xz / 16.0));
            if (bounce == 0u || any(abs(c - last_chunk) > vec2<i32>(1))) {
                // Its bright pixels glow (a torch's flame, not its stick).
                let level = f32(glow >> 24u) / 15.0;
                let bright = smoothstep(0.35, 0.7, max(tex.r, max(tex.g, tex.b)));
                sum += capped(throughput * surf.albedo * (8.0 * level * bright * P.media.z), bounce);
            }
        }
        let v = -rd;
        // Off the surface by more far from the scene's corner, where floats
        // are coarser.
        let pos = p + n * max(EPS, max(abs(p.x), max(abs(p.y), abs(p.z))) * 3e-7);
        // The glowing blocks around, one drawn among them.
        sum += capped(throughput * block_light(pos, ns, v, surf, seed), bounce);
        last_chunk = vec2<i32>(floor(pos.xz / 16.0));
        // The sun, straight (through water, if under it).
        let l = sun_sample(seed);
        if (dot(ns, l) > 0.0 && dot(n, l) > 0.0 && P.sun.y > -0.05) {
            let shadow = trace(pos, l, 1e30, SHADOW);
            if (!shadow.found) {
                // The clouds' shadows on what the eyes see (not on the bounces).
                var light = SUN_LIGHT * sun_through_media(pos.y);
                if (bounce == 0u) {
                    light *= cloud_shadow(pos, seed);
                }
                if (in_water && shadow.water >= 0.0) {
                    light *= water_through(shadow.water) * (1.0 - fresnel(max(P.sun.y, 0.05), 1.0 / 1.33));
                }
                sum += capped(throughput * brdf(surf, ns, v, l, light), bounce);
            }
        } else if (is_blade && P.sun.y > -0.05) {
            // The sun behind a blade: through it, its green glow (a thin
            // leaf lets some half of the light through, tinted by itself).
            let back = p - n * max(EPS, max(abs(p.x), max(abs(p.y), abs(p.z))) * 3e-7);
            let shadow = trace(back, l, 1e30, SHADOW);
            if (!shadow.found) {
                let light = SUN_LIGHT * sun_through_media(back.y);
                sum += capped(throughput * surf.albedo * surf.albedo * light * (0.5 * abs(dot(n, l)) / PI), bounce);
            }
        }
        if (bounce == P.info.z) {
            break;
        }
        // One bounce more: off the shine, or the diffuse light of the sky
        // and the land around.
        let f = schlick(surf.f0, max(dot(ns, v), 0.0));
        let p_spec = clamp((f.x + f.y + f.z) / 3.0 * (1.0 + (1.0 - rough) * 2.0), 0.02, 0.95);
        if (rand(seed) < p_spec) {
            let frame = basis(ns);
            let vl = transpose(frame) * v;
            let hm = frame * sample_vndf(vl, surf.alpha, rand(seed), rand(seed));
            let l2 = reflect(-v, hm);
            let nl = dot(ns, l2);
            if (nl <= 0.0 || dot(n, l2) <= 0.0) {
                break;
            }
            throughput *= schlick(surf.f0, dot(v, hm)) * smith_g1(nl, surf.alpha * surf.alpha) / p_spec;
            rd = l2;
            mirror = surf.alpha < 0.01;
        } else {
            throughput *= surf.diffuse * (vec3<f32>(1.0) - f) / (1.0 - p_spec);
            rd = cosine_sample(ns, seed);
            if (dot(rd, n) <= 0.0) {
                break;
            }
            mirror = false;
        }
        bounce += 1u;
        // Past a diffuse bounce, the blades are left out (see SHARP).
        SHARP = mirror;
        if (bounce >= 2u) {
            let q = clamp(max(throughput.r, max(throughput.g, throughput.b)), 0.05, 1.0);
            if (rand(seed) > q) {
                break;
            }
            throughput /= q;
        }
        ro = pos;
    }
    return sum;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let shift = P.info.w;
    let px = (gid.xy << vec2<u32>(shift)) + vec2<u32>(0u, u32(P.lens.w));
    let w = P.size.x;
    let h = P.size.y;
    if (px.x >= w || px.y >= h) {
        return;
    }
    var seed = pcg(gid.x * 1973u + gid.y * 9277u + P.size.z * 26699u) | 1u;
    SUN_LIGHT = sun_through_air();
    let block = f32(1u << shift);
    // Where in its pixel the ray goes: spread as a Gaussian of 0.5 pixel
    // (Box-Muller, cut at 1.5 pixels), so that the samples add up to the
    // pixel filtered as Cycles filters it, the edges smooth; a block's
    // corner while the view moves (shift 1).
    var jitter = vec2<f32>(rand(&seed), rand(&seed)) * block;
    if (shift == 0u) {
        let r = sqrt(-2.0 * log(max(rand(&seed), 1e-6))) * 0.5;
        let a = 6.2831853 * rand(&seed);
        jitter = vec2<f32>(0.5) + clamp(vec2<f32>(cos(a), sin(a)) * r, vec2<f32>(-1.5), vec2<f32>(1.5));
    }
    let ndc = (vec2<f32>(px) + jitter) / vec2<f32>(f32(w), f32(h)) * 2.0 - 1.0;
    var dir = normalize(P.forward.xyz + P.right.xyz * (ndc.x * P.eye.w * P.right.w) - P.up.xyz * (ndc.y * P.eye.w));
    var eye = P.eye.xyz;
    if (P.media.w > 0.0) {
        // A thin lens: the rays of a pixel cross at the distance in focus,
        // from points spread over the opening.
        let focus = eye + dir * (P.lens.x / max(dot(dir, P.forward.xyz), 1e-3));
        let r = sqrt(rand(&seed)) * P.media.w;
        let a = 2.0 * PI * rand(&seed);
        eye += P.right.xyz * (r * cos(a)) + P.up.xyz * (r * sin(a));
        dir = normalize(focus - eye);
    }
    // Fireflies of a rare path are clipped: the image settles sooner. A
    // sample gone infinite or not a number counts as dark: added up, it
    // would leave the pixel black (or white) until the view moves.
    LOD_U = rand(&seed);
    SHARP = true;
    G_SET = false;
    var l = min(radiance(eye, dir, &seed), vec3<f32>(32.0));
    if (!finite(l)) {
        l = vec3<f32>(0.0);
    }
    if (!G_SET) {
        guide(vec3<f32>(1.0), vec3<f32>(0.0), FAR);
    }
    let albedo = clamp(G_ALBEDO, vec3<f32>(0.0), vec3<f32>(1.0));
    let lum = luminance(l / max(albedo, vec3<f32>(0.02)));
    let gn = oct_encode(select(G_NORMAL, vec3<f32>(0.0, 0.0, 1.0), dot(G_NORMAL, G_NORMAL) < 0.5));
    let n = 1u << shift;
    for (var dy = 0u; dy < n; dy++) {
        for (var dx = 0u; dx < n; dx++) {
            let q = px + vec2<u32>(dx, dy);
            if (q.x >= w || q.y >= h) {
                continue;
            }
            let i = q.y * w + q.x;
            var a = vec4<f32>(l, 1.0);
            var g_albedo = albedo;
            var g_m2 = lum * lum;
            var g_depth = G_DEPTH;
            var g_normal = gn;
            if (P.size.w != 0u) {
                a += bitcast<vec4<f32>>(accum[i * 2u]);
                // Running means: the new sample's share is 1 / samples.
                let g = accum[i * 2u + 1u];
                let k = 1.0 / a.w;
                let bd = unpack2x16float(g.y);
                g_albedo = mix(vec3<f32>(unpack2x16float(g.x), bd.x), albedo, k);
                g_depth = mix(bd.y, G_DEPTH, k);
                g_m2 = mix(bitcast<f32>(g.z), g_m2, k);
                g_normal = mix(unpack2x16snorm(g.w), gn, k);
            }
            accum[i * 2u] = bitcast<vec4<u32>>(a);
            accum[i * 2u + 1u] = vec4<u32>(pack2x16float(g_albedo.rg), pack2x16float(vec2<f32>(g_albedo.b, min(g_depth, 60000.0))), bitcast<u32>(g_m2), pack2x16snorm(g_normal));
            if (P.flags.x == 0u) {
                textureStore(out_image, vec2<i32>(q), vec4<f32>(tonemap(a.rgb / a.w), 1.0));
            }
        }
    }
}
