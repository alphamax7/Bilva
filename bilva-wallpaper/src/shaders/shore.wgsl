// The artwork itself: per-cell statics, the shoreline pulses, the beach and
// the sea. This is a direct port of the NumPy/PyTorch design.
//
// Every function here is evaluated once per character cell (240x90).

// ---------------------------------------------------------------- glyph picks
// Python's `pick(text, level)` returns text[int(clamp(level*len, 0, len-1))].
// Each table is kept at its exact length so the level scaling matches.

var<private> TBL_BED: array<u32, 12> = array<u32, 12>(
    32u, 46u, 46u, 46u, 39u, 46u, 44u, 46u, 58u, 59u, 43u, 120u); // " ...'.,.:;+x"
var<private> TBL_BED_PLUS: array<u32, 4> = array<u32, 4>(
    43u, 58u, 111u, 42u); // "+:o*"
var<private> TBL_MARKS: array<u32, 12> = array<u32, 12>(
    32u, 32u, 46u, 39u, 46u, 45u, 126u, 61u, 58u, 43u, 105u, 120u); // "  .'.-~=:+ix"
var<private> TBL_FOAM: array<u32, 11> = array<u32, 11>(
    32u, 46u, 58u, 126u, 43u, 111u, 120u, 79u, 48u, 56u, 64u); // " .:~+oxO08@"
var<private> TBL_SPARK: array<u32, 7> = array<u32, 7>(
    111u, 79u, 56u, 64u, 37u, 35u, 42u); // "oO8@%#*"
var<private> TBL_DASH: array<u32, 3> = array<u32, 3>(
    45u, 61u, 126u); // "-=~"
var<private> TBL_MOTES: array<u32, 5> = array<u32, 5>(
    46u, 58u, 43u, 42u, 111u); // ".:+*o"
var<private> TBL_FILM: array<u32, 4> = array<u32, 4>(
    46u, 58u, 111u, 43u); // ".:o+"
var<private> TBL_SPRAY: array<u32, 6> = array<u32, 6>(
    46u, 46u, 58u, 43u, 42u, 111u); // "..:+*o"

fn pick_bed(level: f32) -> u32 { return TBL_BED[u32(clamp(level * 12.0, 0.0, 11.0))]; }
fn pick_bed_plus(level: f32) -> u32 { return TBL_BED_PLUS[u32(clamp(level * 4.0, 0.0, 3.0))]; }
fn pick_marks(level: f32) -> u32 { return TBL_MARKS[u32(clamp(level * 12.0, 0.0, 11.0))]; }
fn pick_foam(level: f32) -> u32 { return TBL_FOAM[u32(clamp(level * 11.0, 0.0, 10.0))]; }
fn pick_spark(level: f32) -> u32 { return TBL_SPARK[u32(clamp(level * 7.0, 0.0, 6.0))]; }
fn pick_dash(level: f32) -> u32 { return TBL_DASH[u32(clamp(level * 3.0, 0.0, 2.0))]; }
fn pick_motes(level: f32) -> u32 { return TBL_MOTES[u32(clamp(level * 5.0, 0.0, 4.0))]; }
fn pick_film(level: f32) -> u32 { return TBL_FILM[u32(clamp(level * 4.0, 0.0, 3.0))]; }
fn pick_spray(level: f32) -> u32 { return TBL_SPRAY[u32(clamp(level * 6.0, 0.0, 5.0))]; }

// ------------------------------------------------------------------- structs

struct Cell {
    letters: u32,
    rgb: vec3<f32>,
};

// The sea keeps the green channel of the water *before* page() blanks the
// colour of space cells: the Python's spray particles test against that.
struct SeaCell {
    letters: u32,
    rgb: vec3<f32>,
    raw_g: f32,
};

struct Statics {
    x: f32,
    y: f32,
    s: f32,
    d: f32,
    seed: f32,
    grain: f32,
    glint: f32,
    lit: f32,
    frag: f32,
    bevel: f32,
    phase: f32,
    coarse: f32,
    dune: f32,
    sandshine: f32,
    fringe: f32,
    bed: u32,
};

// ------------------------------------------------------------------- statics
// Everything in the design that does not change with time.

fn statics_of(col: u32, row: u32) -> Statics {
    var st: Statics;
    let idx = row * COLS + col;

    st.x = f32(col) - 119.5;             // (COLS - 1) / 2
    st.y = (f32(row) - 44.5) * 1.5;      // (ROWS - 1) / 2
    st.s = 0.607 * st.x - 0.795 * st.y;
    st.d = 0.795 * st.x + 0.607 * st.y;

    st.seed = rnd(idx * 5u + 1u);
    st.grain = rnd(idx * 5u + 2u);
    st.glint = rnd(idx * 5u + 3u);
    st.lit = rnd(idx * 5u + 4u);
    st.frag = rnd(idx * 5u + 5u);

    st.bevel = 3.8 * sin(0.083 * st.s + 0.6)
             + 2.7 * sin(0.141 * st.s - 1.7)
             + 2.3 * noise2(st.s / 14.0, 4.1);

    st.phase = 0.0049 * st.s + 0.16 * sin(st.s * 0.056 + 1.7) + 0.033 * sin(st.s * 0.3);
    st.coarse = noise2(st.s / 6.0, 2.3);

    let ripples = noise2(0.064 * st.s, 0.28 * st.d + 0.85 * sin(st.s * 0.093));
    st.dune = noise2(0.046 * st.s, 0.075 * st.d)
            + 0.41 * ripples
            + 0.2 * noise2(st.s * 0.15, st.d * 0.58);
    st.sandshine = 0.39 + 0.42 * st.grain + 0.18 * st.dune + 0.13 * st.lit;
    st.fringe = stepv(80.0, 31.0, st.d + 4.0 * st.dune + 7.0 * st.grain)
              * stepv(114.0, 80.0, abs(st.s));
    st.bed = pick_bed(0.08 + 0.65 * st.glint + 0.13 * st.dune);
    return st;
}

// ------------------------------------------------------------------ shoreline

struct Shore {
    edge: f32,
    rush: f32,
};

// Returns (reach, gate) packed as vec2.
fn pulse(t: f32, top: f32, start: f32, span: f32, retreat: f32) -> vec2<f32> {
    let u = (t - start) / span;
    let flow = stepv(-0.25, 0.22, u);
    let up = 1.0 - pow(max(1.0 - u, 0.0), 1.72);
    let v = (t - start - span) / retreat;
    let fall = stepv(0.0, 1.1, v);
    let reach = -17.0 + (top + 17.0) * flow * (up - fall);
    return vec2<f32>(reach, flow * stepv(0.23, -0.12, v));
}

fn shoreline(st: Statics, t: f32) -> Shore {
    let tt = t + st.phase;

    let a = pulse(pmod(tt + 3.0, PERIOD) - 3.0, 2.0, -0.84, 3.02, 3.42);
    let b = pulse(pmod(tt + 0.55, PERIOD) - 0.55, 47.0, 5.62, 3.13, 4.15);

    let reach = max(a.x, b.x);
    let theta = 2.0 * PI * tt / PERIOD;
    let arc = st.bevel
            + 2.5 * sin(0.23 * st.s + 2.0 * theta)
            + 1.2 * sin(0.59 * st.s - 4.0 * theta);
    let lip = noise2(st.s * 0.83, 3.0 * sin(theta) + st.s * 0.09 + reach * 0.14);

    var o: Shore;
    o.edge = reach + arc + 1.5 * lip + 1.6 * st.coarse;
    o.rush = max(a.y, b.y);
    return o;
}

// ---------------------------------------------------------------------- page
// Python's page(): blank out the colour of any space so the halo pass sees
// only real glyph ink, and truncate the colour to 8-bit like the uint8 cast.

fn page_of(letters: u32, rgb: vec3<f32>) -> Cell {
    var c: Cell;
    c.letters = letters;
    let clamped = clamp(rgb, vec3<f32>(0.0), vec3<f32>(255.0));
    c.rgb = select(vec3<f32>(0.0), trunc(clamped), letters != 32u);
    return c;
}

// --------------------------------------------------------------------- beach

fn beach_cell(st: Statics, t: f32, edge: f32) -> Cell {
    let z = st.d - edge;
    let w = (2.0 * PI * t) / PERIOD;
    let high = pmod(t - 7.29 + st.phase, PERIOD);
    let low = pmod(t - 1.12 + st.phase, PERIOD);

    var wet = stepv(0.2, 1.19, high)
            * stepv(8.4, 1.0, high)
            * stepv(52.0, 41.0, st.d - st.bevel);
    wet = max(wet, stepv(7.0, -1.0, st.d - st.bevel)
                   * stepv(0.05, 0.84, low)
                   * stepv(5.6, 1.0, low));
    wet = max(wet, 0.8 * stepv(13.0, 0.0, z));

    let light = st.fringe * st.sandshine * (0.91 + 0.23 * bell((st.d - 19.0) / 23.0));
    let gain = light * (1.0 - 0.53 * wet);

    var label = select(st.bed, pick_bed_plus(st.lit), st.grain > 0.93);
    if (gain < 0.115 || st.seed > st.fringe) {
        label = 32u;
    }

    var color = tint(vec3<f32>(129.0, 62.0, 34.0),
                     vec3<f32>(255.0, 184.0, 90.0),
                     st.grain * 0.85 + 0.25 * st.dune);
    color = tint(color, vec3<f32>(189.0, 104.0, 61.0), wet * 0.49);
    var rgb = color * gain * 1.42;

    if (z <= 0.0) {
        label = 32u;
    }

    let reflected = wet
        * (0.6 + 0.37 * sin(st.s * 0.13 - st.d * 0.33 + 4.0 * w))
        * stepv(29.0, 2.0, z);
    rgb = rgb + tint(vec3<f32>(44.0, 95.0, 138.0),
                     vec3<f32>(111.0, 226.0, 230.0),
                     st.grain) * reflected;

    return page_of(label, rgb);
}

// ----------------------------------------------------------------------- sea

fn sea_cell(st: Statics, t: f32, edge: f32, rush: f32) -> SeaCell {
    let w = (2.0 * PI * t) / PERIOD;
    let z = edge - st.d;

    let q = st.s
        + 0.85 * sin(0.47 * st.d - 4.0 * w)
        + 1.93 * sin(st.d * 0.21 + 2.0 * w + st.s * 0.16);
    let advect = stepv(-52.0, -7.0, st.d) * 0.74 + 0.12;
    let v = st.d - advect * edge + 0.065 * st.d * sin(st.s * 0.069 + 2.0 * w);

    let dx = noise2(q * 0.124 + 1.12 * cos(2.0 * w), v * 0.103 + 1.07 * sin(2.0 * w));
    let dy = noise2(q * 0.084 - 1.7 * sin(w), v * 0.137 + 1.2 * cos(w));

    let p = q + dx * 4.0;
    let r = v + dy * 3.6;
    let eddy = noise2(0.25 * p + sin(w), r * 0.27 - cos(2.0 * w));
    let fines = noise2(p * 0.59 + cos(3.0 * w), r * 0.54 + sin(2.0 * w));
    let lace = abs(eddy + 0.24 * fines + 0.37 * dx);
    let net = stepv(0.27, 0.015, lace);

    let swell_field = st.d
        + 0.9 * sin(st.s * 0.51 - 3.0 * w)
        + 2.4 * sin(0.094 * st.s + 3.0 * w)
        + 1.08 * st.coarse;
    let satin = noise2(st.s / 8.0 + 0.64 * sin(3.0 * w),
                       swell_field * 0.55 + 3.0 * cos(2.0 * w));
    let streak = sin(0.81 * swell_field - 16.0 * w + 2.4 * satin);
    let ray = bell((st.s + 11.0 + 13.0 * sin(0.068 * st.d + 2.0 * w)) / 23.0);
    let offshore = stepv(-84.0, -26.0, st.d + 7.0 * dx) * stepv(122.0, 88.0, abs(st.s));
    let shallow = stepv(-40.0, 8.0, st.d - st.bevel);
    let wave = stepv(0.39, 1.0, streak) * stepv(0.04, 0.86, satin + 0.53 * st.glint);

    var water = 0.16
        + 0.26 * shallow
        + 0.31 * (dy + 0.55)
        + 0.095 * fines
        + wave * (0.59 + 0.48 * ray);

    let glints = stepv(0.31, 0.96, cos(0.36 * swell_field - 8.0 * w + dy + dx * 0.83))
        * stepv(-0.56, 0.76, dx + 0.43 * eddy);
    water = water + glints * (0.49 + 0.38 * ray);
    water = water * (0.89 + 0.21 * sin(0.22 * swell_field - 6.0 * w + 1.1 * dx));

    var trail = 0.0;
    var lip = 0.0;
    var glimmer = 0.0;
    for (var j = 0u; j < 2u; j = j + 1u) {
        let start = select(-0.84, 5.62, j == 1u);
        let speed = select(16.0, 19.0, j == 1u);
        let a = pmod(t + st.phase - start + 8.0, PERIOD) - 8.0;
        let center = -17.0
            + speed * a
            + st.bevel * 0.75
            + 2.3 * sin(st.s * 0.15 - 3.0 * w + f32(j))
            + 1.5 * st.coarse;
        let dz = center - st.d + eddy * 1.7 + fines * 0.7;
        let rising = stepv(-4.2, -1.0, a) * stepv(0.76, -0.04, a);
        let wake = stepv(0.08, -0.2, a) * stepv(-5.0, -0.5, a);
        trail = trail + wake * (0.45 * bell((dz + 3.0) / 7.0)
                              + 0.31 * bell((dz + 19.0) / 3.7));
        let bright = stepv(-1.15, -0.84, a - abs(st.s + 16.0) * 0.007);
        lip = lip + rising * bell(dz / (1.8 + 3.2 * bright)) * (0.39 + 1.12 * bright);
        glimmer = glimmer
            + stepv(-0.34, 0.03, a - abs(st.s + 16.0) * 0.008)
            * stepv(2.44, 0.77, a);
    }

    let arrival = 5.68 + 0.0077 * abs(st.s + 13.0) + 0.062 * sin(st.s * 0.19);
    let flash = stepv(-0.08, 0.17, t - arrival) * stepv(2.37, 0.32, t - arrival);
    let energy = (0.26 + 0.74 * rush) * (0.70 + 0.60 * glimmer) + 0.59 * flash;

    let band = bell((z - 1.2) / 2.35);
    let bubbly = stepv(-0.5, 2.0, z) * bell((z - 5.0) / (7.0 + 9.0 * rush + 5.0 * dy));
    let veil = bell((z - 11.0 - 4.0 * dx - 2.0 * dy) / (13.0 + 6.0 * rush));
    let pocket = stepv(0.18, 0.73, lace - 0.28 * fines);
    let tidepool = stepv(-0.72, 0.34, dy + 0.43 * dx + 0.13 * eddy);
    let cord = bell((z - 17.0 - 7.0 * dx - 3.0 * eddy) / (2.0 + 1.6 * dy));

    var white = band * (0.71 + 0.43 * energy + 0.22 * st.grain)
        + bubbly * (0.34 + 0.60 * energy) * (1.0 - 0.88 * pocket);
    white = white + veil * (0.35 + 0.42 * energy)
        * (1.08 * net + 0.48 * eddy + 0.44 * dy);
    white = white + (cord * tidepool * (0.29 + 0.45 * rush)
        + lip
        + 0.22 * stepv(0.86, 1.5, water));
    white = white * clamp(0.76 + 0.52 * eddy + 0.33 * fines + 0.42 * net + 0.34 * st.glint,
                          0.12, 1.44);
    white = white + flash * bell((z - 6.0) / 11.0) * (0.59 * net + 0.18 + 0.25 * eddy);
    white = max(white, 0.0);

    var blue = water
        + 0.86 * trail
        + bell((z - 5.0) / 19.0) * (0.35 + 0.21 * energy)
        + lip * 0.31;
    blue = blue * (1.0 - 0.57 * pocket * veil);

    let turquoise = stepv(0.09, 1.2, 0.16 + 0.21 * dy + blue * 0.74);
    var rgb = tint(vec3<f32>(20.0, 35.0, 102.0),
                   vec3<f32>(14.0, 147.0, 217.0), turquoise);
    rgb = tint(rgb, vec3<f32>(29.0, 231.0, 224.0),
               stepv(0.1, 0.66, white + 0.29 * tidepool));
    rgb = tint(rgb, vec3<f32>(117.0, 236.0, 255.0),
               stepv(0.14, 0.92, flash) * bell((z - 12.0) / 26.0) * 0.52);
    rgb = tint(rgb, vec3<f32>(240.0, 253.0, 255.0), stepv(0.36, 1.04, white));

    let power = clamp(0.78 * blue + white, 0.0, 1.17) * offshore;
    rgb = rgb * power;

    var marks = pick_marks(0.03 + 0.56 * blue + 0.23 * st.lit);
    let fluff = pick_foam(0.07 + white * 0.61 + 0.24 * st.lit + 0.11 * fines);
    if (white > 0.21) {
        marks = fluff;
    }
    if (white > 0.87 && st.frag < 0.51) {
        marks = pick_spark(st.glint);
    }
    if (white < 0.11 && streak > 0.37 && blue > 0.48) {
        marks = pick_dash(st.frag);
    }
    if (z < 0.0 || power < 0.083) {
        marks = 32u;
    }

    // Spray motes thrown past the waterline.
    let spray = stepv(0.0, -1.0, z)
        * stepv(-3.4 - 10.0 * energy, -0.6, z)
        * (0.14 + 0.38 * energy)
        * (0.9 + 0.63 * eddy);
    let mote = st.frag < spray && z < 0.0;
    if (mote) {
        marks = pick_motes(st.grain);
        rgb = tint(vec3<f32>(37.0, 141.0, 187.0),
                   vec3<f32>(231.0, 255.0, 253.0),
                   st.grain) * stepv(-0.01, 0.09, spray - st.frag);
    }

    // Thin film left behind by the retreating wave.
    let film = stepv(0.05, 1.8, -z) * stepv(13.0, 2.0, -z) * stepv(0.5, 0.03, rush);
    let fleck = film * stepv(0.80, 1.0, st.grain)
        * stepv(-0.39, 0.69, dy + 0.35 * eddy);
    if (fleck > 0.18 && !mote) {
        marks = pick_film(st.lit);
        rgb = tint(vec3<f32>(61.0, 127.0, 158.0),
                   vec3<f32>(167.0, 236.0, 255.0), fleck);
    }

    let raw_g = rgb.g;
    let paged = page_of(marks, rgb);

    var out: SeaCell;
    out.letters = paged.letters;
    out.rgb = paged.rgb;
    out.raw_g = raw_g;
    return out;
}
