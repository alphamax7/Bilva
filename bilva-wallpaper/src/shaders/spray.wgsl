// One invocation per particle. Each live particle tests the cell it lands on
// and, when it wins, atomically publishes (brightness, wave, particle) for the
// resolve pass.

@group(0) @binding(2) var<storage, read> particles: array<Particle>;
@group(0) @binding(3) var<storage, read_write> sea_l: array<u32>;
@group(0) @binding(4) var<storage, read_write> sea_rgb: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> spray_prio: array<atomic<u32>>;
@group(0) @binding(6) var<storage, read> sea_raw_g: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let pid = gid.x;
    if (pid >= arrayLength(&particles)) {
        return;
    }
    let p = particles[pid];

    for (var wave = 0u; wave < 2u; wave = wave + 1u) {
        let s = spray_of(p, wave, globals.t);
        if (!s.ok) {
            continue;
        }
        // Python: keep when the brightest spray channel beats
        // max(33, green), where green is the water colour before page().
        let green = sea_raw_g[s.cell];
        if (s.level > max(33.0, green)) {
            // Python walks the particles in order, so the last stamp on a
            // cell wins: order by particle index, wave as the low bit.
            let packed = (pid << 1u) | wave;
            atomicMax(&spray_prio[s.cell], packed);
        }
    }
}
