// One invocation per cell: run the shoreline, the beach and the sea, and
// write both branches out. The sea branch is kept separate because the spray
// particles stamp into it before the two are merged.

@group(0) @binding(2) var<storage, read_write> beach_l: array<u32>;
@group(0) @binding(3) var<storage, read_write> beach_rgb: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> sea_l: array<u32>;
@group(0) @binding(5) var<storage, read_write> sea_rgb: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> sea_raw_g: array<f32>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let col = gid.x;
    let row = gid.y;
    if (col >= COLS || row >= ROWS) {
        return;
    }
    let i = row * COLS + col;

    let st = statics_of(col, row);
    let t = globals.t;
    let shore = shoreline(st, t);

    let beach = beach_cell(st, t, shore.edge);
    let sea = sea_cell(st, t, shore.edge, shore.rush);

    beach_l[i] = beach.letters;
    beach_rgb[i] = vec4<f32>(beach.rgb, 0.0);
    sea_l[i] = sea.letters;
    sea_rgb[i] = vec4<f32>(sea.rgb, 0.0);
    sea_raw_g[i] = sea.raw_g;
}
