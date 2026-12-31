// The cell-resolution "light" image used for the glow halo:
//     light = mean(glyph coverage) / 255 * ink
// The per-glyph mean is precomputed on the CPU into glyph_mean[].

@group(0) @binding(2) var<storage, read> out_l: array<u32>;
@group(0) @binding(3) var<storage, read> out_ink: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> glyph_mean: array<f32>;
@group(0) @binding(5) var light_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let col = gid.x;
    let row = gid.y;
    if (col >= COLS || row >= ROWS) {
        return;
    }
    let i = row * COLS + col;
    let ink = out_ink[i].rgb;
    let light = glyph_mean[out_l[i]] * ink;
    textureStore(light_tex, vec2<i32>(i32(col), i32(row)), vec4<f32>(light, 1.0));
}
