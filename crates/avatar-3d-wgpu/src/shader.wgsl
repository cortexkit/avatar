// The small robots' shading model and the ground shadow.
//
// Every solid is shaded the same way: a wrapped key light fixed to the
// camera blends from a dark tone of the surface's own colour to its base
// colour, so a surface facing the viewer stays close to the 2D colour and
// shade never turns grey. A soft sky term, a weak fill light, a darkening
// at grazing angles that keeps silhouettes crisp at icon size, and a
// highlight whose strength, sharpness and tint the finish sets complete
// it. There is no tone mapping. Colours are linear here; the target's
// sRGB format encodes them on write.
//
// Textures are 2D drawings projected along the depth axis: each vertex
// carries its rest-local 2D position (the projection coordinate) and each
// texture a binding that maps it to uv. The upload stores every texel as
// linear colour premultiplied by alpha, sRGB-encoded, so sampling returns
// linear premultiplied colour and blending is `t + under · (1 − t.a)`.
// On one surface the order is paint, the shaded layer (marks, shaded like
// the paint), then the face (unlit, at the brightness the 2D drawing bakes
// in). Where the rest surface turns away from the direction a drawing was
// projected along, it would stretch across the surface, so a texture fades
// out as that direction's share of the rest normal falls from 0.42 to
// 0.12: the rest normal's z for the face and for a layer drawn on the
// front, and its -z for a layer drawn on the back. A drawing that runs
// straight through a part is meant to stretch along its depth: it never
// fades, and takes the shaded layer's place as far as that one has faded.
//
// A part a builder draws with the pixel finish is not lit at all. Each
// face takes its material's flat colour for the direction it faced at
// rest, whatever the pose turns it to; its textures are read
// nearest-neighbour, so texels keep their square edges; and a line in the
// outline colour, a set width in voxels, runs along each of its quad's
// edges that the builder marks as a step between faces of different
// directions. Each vertex carries its distance in voxels from its quad's
// four edges, so the interpolated distances say how far a fragment lies
// from each edge.
//
// A knitted part (its vertices carry knit coordinates) is shaded as any
// other, but its colour is each row's plain yarn colour from its
// material's row table, and the rows' grooves and the stitches are drawn
// over it, as the Knitted toys 3D prototype draws them and with its
// constants:
// a stitch is a V of two round yarn legs 0.54 rows thick from its foot on
// this row up to the row before, the left leg in the yarn's lit tone, the
// right in its shaded tone and the gaps between in its gap tone, pulled
// 38% toward the plain yarn colour; each leg bends the normal as a round
// yarn does, and the gaps take a little less light. How much shows
// follows the 2D's detail tiers, by the creature's knit detail size:
// plain yarn under 56 px, the rows as grooves from 56, and the stitches
// too from 100. Where the rows are under 2.5 px on screen the part shows
// plain yarn whatever the tier; the stitches fade in over 2.5 to 5 px
// rows and the grooves over 2.5 to 2.8 px. The prototype's grooves start at
// 1.3 px rows; here they start at 2.5 px as the stitches do, so a part
// whose rows are too small for stitches is exactly its plain yarn.
// Each vertex carries its angle round its round in turns, its row and
// its round's perimeter in rows.
//
// The border round a creature, the dark line its 2D drawing strokes round
// each part, is the creature drawn a second time, every vertex moved
// outward and only the triangles that face away from the viewer kept, in
// each part's one flat colour. The copy counts as deep as the part's
// middle, so what shows of it is what sticks out past the part's edge.
// The line has one width in pixels all over the creature, so it reads as
// ink and not as a tube round the part.
//
// The ground shadow is the drawing's ellipse as a disc on the floor. The
// 2D mixes it with the page in sRGB, and blending here mixes in linear
// light, so over a known background the shader works out the colour and
// the opacity that give the 2D's mix.

// Lights in view space, fixed to the camera: the key from above right in
// front, the fill from the left.
const KEY = vec3<f32>(0.36, 0.5, 0.79);
const FILL = vec3<f32>(-0.7, 0.1, 0.5);
// How far the key light wraps round the shadow side.
const WRAP: f32 = 0.45;
// How much each channel of a colour counts toward how light it looks.
const LUMINANCE = vec3<f32>(0.3, 0.59, 0.11);
// The rest normal z over which a projected texture fades out.
const FADE = vec2<f32>(0.12, 0.42);

// Per-vertex flags.
const FLAG_TEXTURED_FRONT: u32 = 1u;
const FLAG_FACING_FRONT: u32 = 2u;
// The vertex's shaded layer is drawn on the back, projected along -z.
const FLAG_BACK_LAYER: u32 = 4u;
// The vertex is drawn with the pixel finish. Its flags then hold its rest
// direction's index (front, top, right, left, back, underside) in three
// bits from DIRECTION_SHIFT, and in four bits from STEPS_SHIFT which of
// its quad's edges are steps, in the order of its edge distances.
const FLAG_PIXEL: u32 = 8u;
const DIRECTION_SHIFT: u32 = 4u;
const STEPS_SHIFT: u32 = 8u;
const NO_TEXTURE: u32 = 0xffffffffu;
// The vertex is knitted: it carries knit coordinates, and its material a
// yarn in `yarns`.
const FLAG_KNIT: u32 = 4096u;
// From this bit up, one more than the index of the drawing that runs
// straight through the vertex's part, or 0 when none does.
const THROUGH_SHIFT: u32 = 16u;

// The knit detail sizes, in pixels, from which the grooves and the
// stitches show.
const GROOVES_FROM: f32 = 56.0;
const STITCHES_FROM: f32 = 100.0;
// The rows' size on screen, in pixels, over which the stitches and the
// grooves fade in.
const STITCH_FADE = vec2<f32>(2.5, 5.0);
const GROOVE_FADE = vec2<f32>(2.5, 2.8);
// A stitch leg's radius, in rows.
const LEG_RADIUS: f32 = 0.27;
// How much of a stitch's tones show over the plain yarn colour.
const CONTRAST: f32 = 0.62;
// The entries of a yarn's tones in `yarns`.
const TONE_BASE: u32 = 0u;
const TONE_MID: u32 = 1u;
const TONE_LIT: u32 = 2u;
const TONE_GAP: u32 = 3u;
const TONE_DARK: u32 = 4u;
const TONES: u32 = 5u;
const PI: f32 = 3.14159265;

// The furthest a vertex moves outward for the border, in border widths:
// what a full share of the way outward it carries stands for.
const FARTHEST_PUSH: f32 = 1.75;

// How a ground shadow's opacity runs to its rim: hard, or falling in
// proportion to the radius (soft), or the curve of the spot under a
// creature whose drawing has no shadow.
const EDGE_SOFT: f32 = 1.0;
const EDGE_SPOT: f32 = 2.0;

struct Frame {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
    // The page's sRGB colour with 1 in w, or zeros over nothing.
    background: vec4<f32>,
};

struct RobotUniform {
    // Where the robot stands in the scene.
    model: mat4x4<f32>,
    // The texture shown in each face slot this frame, or -1: slot 1 is the
    // head's face, slots 2 and 3 the left and right stalk eyes.
    faces: vec4<i32>,
    // In x, the creature's knit detail size in pixels; in y, how far its
    // border reaches out for each unit of distance ahead of the camera; in
    // z, the half thickness a full share of one stands for, in model units.
    sizes: vec4<f32>,
};

struct Joint {
    // Pose matrix times the inverse rest matrix: rest model space to posed
    // model space.
    skin: mat4x4<f32>,
    // The inverse transpose of the skin matrix's upper 3×3, for normals.
    normal: mat4x4<f32>,
};

struct Material {
    // Linear base colour, and in w how much it shows unlit (its emission).
    base: vec4<f32>,
    // The dark tone as a ratio of the base colour, per channel.
    dark: vec4<f32>,
    // Highlight strength, highlight sharpness, edge darkening, metal tint.
    finish: vec4<f32>,
};

struct PixelColours {
    // Linear colour for each rest direction: front, top, right, left, back,
    // underside.
    faces: array<vec4<f32>, 6>,
    // The step lines' linear colour, and in w their width in voxels.
    line: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;

@group(1) @binding(0) var<uniform> robot: RobotUniform;
@group(1) @binding(1) var<storage, read> joints: array<Joint>;
@group(1) @binding(2) var<storage, read> materials: array<Material>;
// Per texture: canvas origin x, origin y and edge, in projection units,
// then the layer of `layers` that holds it, or -1 when none does.
@group(1) @binding(3) var<storage, read> bindings: array<vec4<f32>>;
@group(1) @binding(4) var layers: texture_2d_array<f32>;
@group(1) @binding(5) var layer_sampler: sampler;
// Per material, its colours under the pixel finish.
@group(1) @binding(6) var<storage, read> pixel_colours: array<PixelColours>;
// The nearest-neighbour sampler of the pixel finish's textures.
@group(1) @binding(7) var texel_sampler: sampler;
// The knitted materials' yarns, in entries of four words. First two
// entries per material: where its yarns' tones and its row table start,
// its row count and its full rounds' column count (0 for a flat circle's
// six wedges); then its drift, in columns a round, as f32 bits. Then the
// tones, TONES entries a yarn (base, mid, lit and gap linear colours and
// the ratio of the base's dark tone to it, as f32 bits), and the row
// tables, four rows an entry, each its yarn's index in the low 16 bits
// and its column divisor (1, 2 or 4) above.
@group(1) @binding(8) var<storage, read> yarns: array<vec4<u32>>;
// Per material, the linear colour of the border round its parts, and in w
// whether they have one.
@group(1) @binding(9) var<storage, read> inks: array<vec4<f32>>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) projection: vec2<f32>,
    @location(3) joints: vec4<u32>,
    @location(4) weights: vec4<f32>,
    // Material, flags, face slot (0 for none) and the shaded layer drawn
    // like the paint (marks or a chest drawing), or NO_TEXTURE.
    @location(5) info: vec4<u32>,
    // On a pixel-finish vertex, its distance in voxels from each of its
    // quad's four edges; zeros elsewhere.
    @location(6) edges: vec4<u32>,
    // On a knitted vertex, its angle round its round in turns, its row and
    // its round's perimeter in rows; zeros elsewhere.
    @location(7) knit: vec3<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) view_normal: vec3<f32>,
    @location(2) projection: vec2<f32>,
    @location(3) @interpolate(flat) info: vec4<u32>,
    // The rest normal's z, which projected textures fade by.
    @location(4) rest_nz: f32,
    // The distances in voxels from the quad's four edges.
    @location(5) edges: vec4<f32>,
    // The place in the knitting.
    @location(6) knit: vec3<f32>,
};

@vertex
fn vs_robot(v: VertexIn) -> VertexOut {
    var p = vec3<f32>(0.0);
    var n = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let w = v.weights[i];
        if (w > 0.0) {
            let j = joints[v.joints[i]];
            p += w * (j.skin * vec4<f32>(v.position, 1.0)).xyz;
            n += w * (j.normal * vec4<f32>(v.normal, 0.0)).xyz;
        }
    }
    let view = frame.view * robot.model * vec4<f32>(p, 1.0);
    var out: VertexOut;
    out.clip = frame.projection * view;
    out.view_position = view.xyz;
    out.view_normal = (frame.view * robot.model * vec4<f32>(n, 0.0)).xyz;
    out.projection = v.projection;
    out.info = v.info;
    out.rest_nz = v.normal.z;
    out.edges = vec4<f32>(v.edges);
    out.knit = v.knit;
    return out;
}

// Texture `index` at projection coordinate `p`, or nothing outside its
// canvas or when no layer holds it. The gradients are taken before any
// branch, so this may run in non-uniform control flow.
fn layer_sample(index: u32, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let b = bindings[index];
    let layer = i32(b.w);
    let uv = (p - b.xy) / b.z;
    if (layer < 0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    return textureSampleGrad(layers, layer_sampler, uv, layer, dx / b.z, dy / b.z);
}

// `layer_sample` read nearest-neighbour, for the pixel finish.
fn texel_sample(index: u32, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let b = bindings[index];
    let layer = i32(b.w);
    let uv = (p - b.xy) / b.z;
    if (layer < 0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    return textureSampleGrad(layers, texel_sampler, uv, layer, dx / b.z, dy / b.z);
}

// The distance in voxels to the nearest of a quad's edges that `steps`
// marks, or a distance past any line's width when none is marked.
fn step_distance(edges: vec4<f32>, steps: u32) -> f32 {
    var d = 1e30;
    if ((steps & 1u) != 0u) {
        d = min(d, edges.x);
    }
    if ((steps & 2u) != 0u) {
        d = min(d, edges.y);
    }
    if ((steps & 4u) != 0u) {
        d = min(d, edges.z);
    }
    if ((steps & 8u) != 0u) {
        d = min(d, edges.w);
    }
    return d;
}

// A pixel-finish fragment's colour: the flat colour of its rest direction,
// the shaded layer and then the face over it, unlit, and the step line
// over everything.
fn pixel_finish(in: VertexOut, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let flags = in.info.y;
    let material = in.info.x;
    var col = pixel_colours[material].faces[(flags >> DIRECTION_SHIFT) & 7u].rgb;
    let fade = smoothstep(FADE.x, FADE.y, in.rest_nz);
    if (in.info.w != NO_TEXTURE) {
        var layer_fade = fade;
        if ((flags & FLAG_BACK_LAYER) != 0u) {
            layer_fade = smoothstep(FADE.x, FADE.y, -in.rest_nz);
        }
        let t = texel_sample(in.info.w, in.projection, dx, dy) * layer_fade;
        col = t.rgb + col * (1.0 - t.a);
    }
    let slot = in.info.z;
    if ((flags & FLAG_TEXTURED_FRONT) != 0u && slot > 0u) {
        let face = robot.faces[slot];
        if (face >= 0) {
            let t = texel_sample(u32(face), in.projection, dx, dy) * fade;
            col = t.rgb + col * (1.0 - t.a);
        }
    }
    let line = pixel_colours[material].line;
    if (step_distance(in.edges, (flags >> STEPS_SHIFT) & 15u) < line.w) {
        col = line.rgb;
    }
    return col;
}

// A knitted fragment's yarn colour and dark tone, its normal bent over the
// stitch's legs, how much the stitches show and how much light it keeps.
struct Knit {
    colour: vec3<f32>,
    dark: vec3<f32>,
    normal: vec3<f32>,
    stitch: f32,
    cavity: f32,
};

// Row `r`'s entry in a material's row table, whose header is `head`: the
// first row's before the table, the last's past its end.
fn knit_row(head: vec4<u32>, r: i32) -> u32 {
    let k = u32(clamp(r, 0, i32(head.z) - 1));
    return yarns[head.y + k / 4u][k % 4u];
}

// Tone `tone` of the yarn a row entry names.
fn knit_tone(head: vec4<u32>, row: u32, tone: u32) -> vec3<f32> {
    return bitcast<vec3<f32>>(yarns[head.x + (row & 0xffffu) * TONES + tone].xyz);
}

// A fixed hash of a stitch's place, 0 to 1.
fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Smooth value noise, 0 to 1, for the yarn's fibres.
fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let low = mix(hash12(i), hash12(i + vec2<f32>(1.0, 0.0)), f.x);
    let high = mix(hash12(i + vec2<f32>(0.0, 1.0)), hash12(i + vec2<f32>(1.0, 1.0)), f.x);
    return mix(low, high, f.y);
}

// The topmost stitch leg of row `r`, whose row table entry is `entry`, at
// angle `u`, row place `v` and round perimeter `perimeter`: its height (0
// for none), which leg (-1 left, +1 right) and the height's gradient in
// row heights. The Knitted toys
// 3D prototype looks at the legs of the fragment's column and of both its
// neighbours; this looks only where a leg can reach the fragment, which
// finds the same leg with less work.
fn stitch_row(
    head: vec4<u32>,
    drift: f32,
    r: i32,
    entry: u32,
    u: f32,
    v: f32,
    perimeter: f32,
) -> vec4<f32> {
    // A row's legs reach from a leg's radius above their tops (0.07 rows
    // into the row) to a radius below their feet (at its end), and no
    // further, so a fragment beyond that, a hair's margin past rounding,
    // has none of the row's legs.
    let reach = LEG_RADIUS + 1e-4;
    let y = v - f32(r);
    if (r < 0 || y < 0.07 - reach || y > 1.0 + reach) {
        return vec4<f32>(0.0);
    }
    let level = f32(entry >> 16u);
    var count = 6.0 * f32(r + 1);
    var shift = 0.0;
    if (head.w > 0u) {
        count = max(2.0, floor(f32(head.w) / level + 0.5));
        shift = f32(r) * drift / level;
    }
    let cu = u * count + shift;
    let cw = max(perimeter / count, 0.06);
    let p = vec2<f32>(cu * cw, y);
    let c0 = floor(cu);
    // A column's legs lie between 0.063 and 0.937 of the way across it and
    // reach a radius beyond, so only the fragment's own column and its
    // nearer neighbour hold legs that reach it, unless the columns are
    // under 0.48 rows wide, when the farther neighbour's may too.
    var side = 1.0;
    if (cu - c0 < 0.5) {
        side = -1.0;
    }
    var best = stitch_column(c0, count, cw, p, r, vec4<f32>(0.0));
    best = stitch_column(c0 + side, count, cw, p, r, best);
    if (cw < 0.5) {
        best = stitch_column(c0 - side, count, cw, p, r, best);
    }
    return best;
}

// `best`, or the leg of column `column` of row `r` at `p` (across the row
// and down it, in row heights) where it stands higher, for a row of
// `count` columns `cw` rows wide.
fn stitch_column(column: f32, count: f32, cw: f32, p: vec2<f32>, r: i32, best: vec4<f32>) -> vec4<f32> {
    let reach = LEG_RADIUS + 1e-4;
    if (p.x < (column + 0.063) * cw - reach || p.x > (column + 0.937) * cw + reach) {
        return best;
    }
    // Each foot is pulled a little off its column by a fixed hash of its
    // place.
    let wrapped = column - count * floor(column / count);
    let jitter = (hash12(vec2<f32>(wrapped, f32(r))) - 0.5) * 0.1;
    let foot = vec2<f32>((column + 0.5 + jitter) * cw, 1.0);
    // Of the V's two legs, the one on the fragment's side of the V's
    // middle line, from between the legs' tops to the foot, lies nearer it
    // and so stands higher there.
    let middle = (column + 0.5 + jitter * (p.y - 0.07) / 0.93) * cw;
    var top = vec2<f32>((column + 0.063) * cw, 0.07);
    var leg = -1.0;
    if (p.x >= middle) {
        top = vec2<f32>((column + 0.937) * cw, 0.07);
        leg = 1.0;
    }
    let ab = foot - top;
    let ap = p - top;
    let t = clamp(dot(ap, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
    let q = ap - ab * t;
    let d2 = dot(q, q);
    let r2 = LEG_RADIUS * LEG_RADIUS;
    if (d2 >= r2) {
        return best;
    }
    let e = sqrt(1.0 - d2 / r2);
    let h = e * (0.82 + 0.18 * sin(PI * t));
    if (h <= best.x) {
        return best;
    }
    let g = -q / r2 / max(e, 0.22);
    return vec4<f32>(h, leg, g);
}

// A knitted fragment: its row's plain yarn colour, the rows' grooves and
// the stitches over it as far as the creature's knit detail size and the
// rows' size on screen allow. `n` is its unit view-space normal, turned
// to the viewer on a back face; `kdx` and `kdy` are the knit coordinates'
// rates across the screen, `pdx` and `pdy` the view position's.
fn knit_surface(
    in: VertexOut,
    n: vec3<f32>,
    kdx: vec3<f32>,
    kdy_down: vec3<f32>,
    pdx: vec3<f32>,
    pdy_down: vec3<f32>,
) -> Knit {
    // The prototype's tangent frame takes its rates along a window y that runs
    // up; WGSL's runs down.
    let kdy = -kdy_down;
    let pdy = -pdy_down;
    let head = yarns[2u * in.info.x];
    let drift = bitcast<f32>(yarns[2u * in.info.x + 1u].x);
    let u = in.knit.x;
    let v = max(in.knit.y, 0.0);
    let perimeter = max(in.knit.z, 0.01);
    let r = i32(floor(v));
    let fv = v - floor(v);
    let px_per_row = 1.0 / max(length(vec2<f32>(kdx.y, kdy.y)), 1e-4);
    let size = robot.sizes.x;
    var stitch = 0.0;
    if (size >= STITCHES_FROM) {
        stitch = smoothstep(STITCH_FADE.x, STITCH_FADE.y, px_per_row);
        if (stitch <= 0.001) {
            stitch = 0.0;
        }
    }
    let row = knit_row(head, r);
    var out: Knit;
    out.colour = knit_tone(head, row, TONE_BASE);
    out.dark = knit_tone(head, row, TONE_DARK);
    out.normal = vec3<f32>(0.0);
    out.stitch = stitch;
    out.cavity = 1.0;
    if (size >= GROOVES_FROM) {
        let groove = (1.0 - smoothstep(0.0, 0.22, min(fv, 1.0 - fv)))
            * smoothstep(GROOVE_FADE.x, GROOVE_FADE.y, px_per_row) * (1.0 - stitch);
        if (groove > 0.0) {
            out.colour = mix(out.colour, knit_tone(head, row, TONE_GAP), groove * 0.42);
        }
    }
    if (stitch > 0.0) {
        // The topmost leg of this row's stitches and of the nearer
        // neighbouring row's: the next row's legs reach 0.2 rows into this
        // one and the last row's 0.27, so the farther row's never do.
        var st = stitch_row(head, drift, r, row, u, v, perimeter);
        var leg_row = row;
        if (fv >= 0.8 - 1e-4 || fv <= 0.27 + 1e-4) {
            var near = r - 1;
            if (fv >= 0.5) {
                near = r + 1;
            }
            let near_row = knit_row(head, near);
            let other = stitch_row(head, drift, near, near_row, u, v, perimeter);
            if (other.x > st.x) {
                st = other;
                leg_row = near_row;
            }
        }
        // A leg shows its lit (left) or shaded (right) tone, and a gap
        // this row's gap tone, each pulled toward its row's plain colour.
        var kind = TONE_GAP;
        if (st.x > 0.0) {
            kind = TONE_MID;
            if (st.y < 0.0) {
                kind = TONE_LIT;
            }
        }
        let tone_row = select(row, leg_row, st.x > 0.0);
        var tone = mix(
            knit_tone(head, tone_row, TONE_BASE),
            knit_tone(head, tone_row, kind),
            CONTRAST,
        );
        // The yarn's fibres, at close range.
        let fibre = smoothstep(9.0, 22.0, px_per_row);
        if (fibre > 0.0 && st.x > 0.0) {
            tone *= 1.0 + (value_noise(vec2<f32>(u * perimeter, v) * 26.0) - 0.5) * 0.14 * fibre;
        }
        // The surface's directions of rising angle (in row heights along
        // the round) and rising row, from the screen-space rates.
        let d1 = vec2<f32>(kdx.x * perimeter, kdx.y);
        let d2 = vec2<f32>(kdy.x * perimeter, kdy.y);
        let q2 = cross(pdy, n);
        let q1 = cross(n, pdx);
        var tm = q2 * d1.x + q1 * d2.x;
        var bm = q2 * d1.y + q1 * d2.y;
        let scale = inverseSqrt(max(max(dot(tm, tm), dot(bm, bm)), 1e-20));
        tm *= scale;
        bm *= scale;
        let g = st.zw * 0.17;
        out.normal = normalize(n - (g.x * tm + g.y * bm) * stitch);
        out.cavity = mix(1.0, 0.88 + 0.12 * st.x, stitch);
        out.colour = mix(out.colour, tone, stitch);
    }
    return out;
}

// A shaded fragment: `paint` with its material's shaded layer over it,
// lit by the shading model with the normal `n`, the light kept scaled by
// `cavity`, and the face, unlit, over everything. The paint's dark tone is
// `paint` times `dark_ratio`, channel by channel.
fn shade(
    in: VertexOut,
    m: Material,
    paint: vec3<f32>,
    dark_ratio: vec3<f32>,
    n: vec3<f32>,
    cavity: f32,
    dx: vec2<f32>,
    dy: vec2<f32>,
) -> vec4<f32> {
    let flags = in.info.y;
    let fade = smoothstep(FADE.x, FADE.y, in.rest_nz);

    // Paint, then the shaded layer over it, shaded together. The vertex
    // carries a layer only on triangles its binding admits. A layer drawn
    // on the back fades as the rest normal turns away from -z.
    var layer_fade = fade;
    if ((flags & FLAG_BACK_LAYER) != 0u) {
        layer_fade = smoothstep(FADE.x, FADE.y, -in.rest_nz);
    }
    var base = paint;
    var over = vec4<f32>(0.0);
    if (in.info.w != NO_TEXTURE) {
        over = layer_sample(in.info.w, in.projection, dx, dy) * layer_fade;
    } else {
        layer_fade = 0.0;
    }
    let through = flags >> THROUGH_SHIFT;
    if (through != 0u) {
        over += layer_sample(through - 1u, in.projection, dx, dy) * (1.0 - layer_fade);
    }
    let under = 1.0 - over.a;
    base = over.rgb + base * under;

    let v = normalize(-in.view_position);
    let key = normalize(KEY);
    // The paint's ratio belongs to the paint alone. Where a saturated paint
    // has next to nothing in a channel, its dark tone has many times as
    // much there, and that ratio would turn a pink belly on a red body lime
    // in the shade. So the layer loses the same share of all its light as
    // the paint does, which keeps its hue, and never gains any.
    let paint_dark = paint * dark_ratio;
    let dimmed = min(dot(paint_dark, LUMINANCE) / max(dot(paint, LUMINANCE), 1e-4), 1.0);
    let dark = over.rgb * dimmed + paint_dark * under;
    var d = clamp((dot(n, key) + WRAP) / (1.0 + WRAP), 0.0, 1.0);
    d = d * d * (3.0 - 2.0 * d);
    var col = mix(dark, base, min(d / 0.86, 1.0)) + base * 0.03 * max(d - 0.9, 0.0) / 0.1;
    col *= 0.97 + 0.06 * (0.5 + 0.5 * n.y);
    col += base * 0.03 * max(dot(n, normalize(FILL)), 0.0);
    let graze = 1.0 - max(dot(n, v), 0.0);
    col = mix(col, dark * 0.82, graze * graze * graze * m.finish.z);
    col *= cavity;
    // Lamps and flames show their own colour whatever the light.
    col = mix(col, base, m.base.a);
    let h = normalize(key + v);
    var highlight = pow(max(dot(n, h), 1e-6), m.finish.y) * m.finish.x * (0.35 + 0.65 * d);
    // A white highlight washes out dark paint, so it is held back on dark
    // colours, though not on metal.
    let luminance = dot(base, LUMINANCE);
    highlight *= mix(mix(0.3, 1.0, sqrt(clamp(luminance, 0.0, 1.0))), 1.0, m.finish.w);
    col += mix(vec3<f32>(1.0), base * 1.6, m.finish.w) * highlight;

    // The face, unlit, over everything.
    let slot = in.info.z;
    if ((flags & FLAG_TEXTURED_FRONT) != 0u && slot > 0u) {
        let face = robot.faces[slot];
        if (face >= 0) {
            let t = layer_sample(u32(face), in.projection, dx, dy) * fade;
            col = t.rgb + col * (1.0 - t.a);
        }
    }
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_robot(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let dx = dpdx(in.projection);
    let dy = dpdy(in.projection);
    // The knit's rates across the screen, taken here, where every fragment
    // of a quad still runs, as derivatives must be.
    let knit_dx = dpdx(in.knit);
    let knit_dy = dpdy(in.knit);
    let place_dx = dpdx(in.view_position);
    let place_dy = dpdy(in.view_position);
    if ((in.info.y & FLAG_PIXEL) != 0u) {
        return vec4<f32>(pixel_finish(in, dx, dy), 1.0);
    }
    let m = materials[in.info.x];
    var n = normalize(in.view_normal);
    if (!front) {
        n = -n;
    }
    // A knitted part's paint is its yarn: each row's plain colour, with
    // the grooves and stitches over it.
    if ((in.info.y & FLAG_KNIT) != 0u) {
        let knit = knit_surface(in, n, knit_dx, knit_dy, place_dx, place_dy);
        if (knit.stitch > 0.0) {
            n = knit.normal;
        }
        return shade(in, m, knit.colour, knit.dark, n, knit.cavity, dx, dy);
    }
    return shade(in, m, m.base.rgb, m.dark.rgb, n, 1.0, dx, dy);
}

struct BorderIn {
    @location(0) position: vec3<f32>,
    @location(3) joints: vec4<u32>,
    @location(4) weights: vec4<f32>,
    @location(5) info: vec4<u32>,
    // The way outward for a border one unit wide, as shares of
    // FARTHEST_PUSH, and half the part's thickness there, as a share of the
    // creature's `sizes.z`.
    @location(8) push: vec4<f32>,
};

struct BorderOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) ink: vec3<f32>,
};

@vertex
fn vs_border(v: BorderIn) -> BorderOut {
    var out: BorderOut;
    let ink = inks[v.info.x];
    out.ink = ink.rgb;
    if (ink.w == 0.0) {
        // A part with no border: every corner at one point past the frame.
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    var p = vec3<f32>(0.0);
    var n = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let w = v.weights[i];
        if (w > 0.0) {
            let j = joints[v.joints[i]];
            p += w * (j.skin * vec4<f32>(v.position, 1.0)).xyz;
            n += w * (j.normal * vec4<f32>(v.push.xyz, 0.0)).xyz;
        }
    }
    var view = (frame.view * robot.model * vec4<f32>(p, 1.0)).xyz;
    let ahead = max(-view.z, 0.0);
    // The way outward turns with the skin, as a normal does, and keeps its
    // length however the skin stretches.
    let way = (frame.view * robot.model * vec4<f32>(n, 0.0)).xyz;
    let far = length(way);
    var depth = ahead;
    if (far > 1e-6) {
        let out_way = way / far;
        view += out_way * FARTHEST_PUSH * length(v.push.xyz) * robot.sizes.y * ahead;
        // The copy counts as deep as the part's own middle: the depth of
        // the vertex before it moved, half the part's thickness nearer
        // where it faces straight away.
        depth -= max(v.push.w, 0.0) * robot.sizes.z * max(-out_way.z, 0.0);
    }
    // Where one part stands in another, as a leg does in its foot, the copy
    // of the buried end reaches out through the outer part's surface by up
    // to the border's width, and would draw a stray line on it. Taken as
    // that much further off, it stays hidden.
    depth += robot.sizes.y * ahead;
    out.clip = frame.projection * vec4<f32>(view, 1.0);
    let deep = frame.projection * vec4<f32>(view.xy, -depth, 1.0);
    out.clip.z = deep.z / deep.w * out.clip.w;
    return out;
}

@fragment
fn fs_border(in: BorderOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.ink, 1.0);
}

struct ShadowIn {
    // The disc's middle, and the vectors from it to its rim that span it.
    @location(0) middle: vec3<f32>,
    @location(1) across: vec3<f32>,
    @location(2) down: vec3<f32>,
    // Its colour, in sRGB (linear for the spot), and its opacity.
    @location(3) colour: vec4<f32>,
    // How its opacity runs to the rim (EDGE_SOFT, EDGE_SPOT, or 0 for a
    // hard rim), and how far past the rim it is drawn, over the radius.
    @location(4) edge: vec2<f32>,
};

struct ShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) colour: vec4<f32>,
    @location(2) @interpolate(flat) edge: f32,
};

@vertex
fn vs_shadow(@builtin(vertex_index) i: u32, s: ShadowIn) -> ShadowOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, 1.0),
    );
    let c = corners[i] * (1.0 + s.edge.y);
    let world = vec4<f32>(s.middle + c.x * s.across + c.y * s.down, 1.0);
    var out: ShadowOut;
    out.clip = frame.projection * frame.view * world;
    out.offset = c;
    out.colour = s.colour;
    out.edge = s.edge.x;
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_shadow(in: ShadowOut) -> @location(0) vec4<f32> {
    let r = length(in.offset);
    // The share of the radius a pixel takes, over which a hard rim runs
    // out.
    let pixel = max(fwidth(r), 1e-6);
    if (in.edge == EDGE_SPOT) {
        let a = 1.0 - smoothstep(0.0, 1.0, r);
        return vec4<f32>(in.colour.rgb, a * a * in.colour.a);
    }
    var a = in.colour.a;
    if (in.edge == EDGE_SOFT) {
        a *= max(1.0 - r, 0.0);
    } else {
        a *= clamp(0.5 + (1.0 - r) / pixel, 0.0, 1.0);
    }
    if (frame.background.w == 0.0) {
        return vec4<f32>(to_linear(in.colour.rgb), a);
    }
    // What the 2D's mix over the page looks like, in linear light, and the
    // least opacity at which some colour blended over the page gives it.
    let page = to_linear(frame.background.rgb);
    let mixed = to_linear(mix(frame.background.rgb, in.colour.rgb, a));
    let darker = (page - mixed) / max(page, vec3<f32>(1e-6));
    let lighter = (mixed - page) / max(1.0 - page, vec3<f32>(1e-6));
    let each = max(darker, lighter);
    let cover = clamp(max(each.x, max(each.y, each.z)), 0.0, 1.0);
    if (cover <= 0.0) {
        return vec4<f32>(0.0);
    }
    let colour = clamp(page + (mixed - page) / cover, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(colour, cover);
}
