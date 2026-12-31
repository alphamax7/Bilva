// One invocation per cell: if any particle won this cell, stamp its glyph and
// colour over the sea.

@group(0) @binding(2) var<storage, read> particles: array<Particle>;
@group(0) @binding(3) var<storage, read_write> sea_l: array<u32>;
@group(0) @binding(4) var<storage, read_write> sea_rgb: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> spray_prio: array<atomic<u32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let col = gid.x;
    let row = gid.y;
    if (col >= COLS || row >= ROWS) {
        return;
    }
    let i = row * COLS + col;

    let packed = atomicLoad(&spray_prio[i]);
    if (packed == 0u) {
        return;
    }

    let pid = packed >> 1u;
    let wave = packed & 1u;
    if (pid >= arrayLength(&particles)) {
        return;
    }

    let s = spray_of(particles[pid], wave, globals.t);
    if (s.ok && s.cell == i) {
        sea_l[i] = s.mark;
        sea_rgb[i] = vec4<f32>(s.color, 0.0);
    }
}
