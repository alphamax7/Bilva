// Full-resolution pass: stamp each cell's glyph tile, then screen the halo on
// top exactly like the Python's print_art():
//     paper = floor((coverage * ink + 127) / 255)
//     out   = 255 - (255 - paper) * (255 - halo) / 255
// The halo is sampled bilinearly at (px + 0.5) / width, which is what
// F.interpolate(align_corners=False) does.

@group(0) @binding(1) var<storage, read> out_l: array<u32>;
@group(0) @binding(2) var<storage, read> out_ink: array<vec4<f32>>;
@group(0) @binding(3) var atlas: texture_2d<f32>;
@group(0) @binding(4) var halo: texture_2d<f32>;
@group(0) @binding(5) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return vec4<f32>(pts[vi], 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = u32(pos.x);
    let py = u32(pos.y);

    let col = min(px / 8u, COLS - 1u);
    let row = min(py / 12u, ROWS - 1u);
    let i = row * COLS + col;

    let glyph = out_l[i];
    let ink = out_ink[i].rgb;

    let cov = textureLoad(
        atlas,
        vec2<i32>(i32(glyph) * 8 + i32(px % 8u), i32(py % 12u)),
        0,
    ).r * 255.0;

    let paper = floor((cov * ink + 127.0) / 255.0);
    let h = textureSample(halo, samp, pos.xy / vec2<f32>(f32(WIDTH), f32(HEIGHT))).rgb;
    let outv = 255.0 - ((255.0 - paper) * (255.0 - h)) / 255.0;

    return vec4<f32>(clamp(outv, vec3<f32>(0.0), vec3<f32>(255.0)) / 255.0, 1.0);
}
