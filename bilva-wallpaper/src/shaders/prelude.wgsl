// Shared constants, the per-frame uniform block, and small helpers.
// This file is concatenated in front of every shader in the project, so the
// binding at @group(0) @binding(0) is always the frame uniform.
//
// The geometry constants (WIDTH, HEIGHT, COLS, ROWS, PERIOD) are NOT here:
// build.rs generates them from bilva::geometry into $OUT_DIR/geometry.wgsl
// and the renderer prepends that file first — one source of truth.

const PI: f32 = 3.141592653589793;

struct Globals {
    t: f32,
    mouse: vec2<f32>,
    prev: vec2<f32>,
    flags: vec2<u32>, // x = cursor is on the desktop, y = a previous sample exists
};

@group(0) @binding(0) var<uniform> globals: Globals;

// Python: v = clamp(v,0,1); v*v*(3-2v)
fn smooth1(v: f32) -> f32 {
    let c = clamp(v, 0.0, 1.0);
    return c * c * (3.0 - 2.0 * c);
}

// Python: smooth((v - a) / (b - a)) -- note the edges may be reversed.
fn stepv(a: f32, b: f32, v: f32) -> f32 {
    return smooth1((v - a) / (b - a));
}

fn bell(x: f32) -> f32 {
    return exp(-x * x);
}

// Positive modulo, matching Python's `%` for a positive modulus.
fn pmod(x: f32, m: f32) -> f32 {
    return x - m * floor(x / m);
}

fn tint(a: vec3<f32>, b: vec3<f32>, v: f32) -> vec3<f32> {
    return a + (b - a) * clamp(v, 0.0, 1.0);
}

// Deterministic integer hash (PCG-XSH-RR style) used for the per-cell and
// per-particle random fields.
fn pcg(v: u32) -> u32 {
    var state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rnd(s: u32) -> f32 {
    return f32(pcg(s)) * (1.0 / 4294967296.0);
}
