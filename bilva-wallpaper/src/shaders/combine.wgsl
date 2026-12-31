// Merge the beach and the sea the way the Python does (the sea wins wherever
// it wrote a glyph), then apply the cursor glow to the cell colour.

@group(0) @binding(2) var<storage, read> beach_l: array<u32>;
@group(0) @binding(3) var<storage, read> beach_rgb: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> sea_l: array<u32>;
@group(0) @binding(5) var<storage, read> sea_rgb: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> out_l: array<u32>;
@group(0) @binding(7) var<storage, read_write> out_ink: array<vec4<f32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let col = gid.x;
    let row = gid.y;
    if (col >= COLS || row >= ROWS) {
        return;
    }
    let i = row * COLS + col;

    var letters = beach_l[i];
    var rgb = beach_rgb[i].rgb;
    if (sea_l[i] != 32u) {
        letters = sea_l[i];
        // page() stores 8-bit values; the spray pass writes floats, so
        // truncate here to match what the Python glow sees.
        rgb = trunc(sea_rgb[i].rgb);
    }

    // A soft red pool around the cursor plus a short tapered motion streak.
    // Evaluated at cell centres, exactly like the Python.
    var amount = 0.0;
    if (globals.flags.x == 1u) {
        let cx = f32(col) * 8.0 + 4.0;
        let cy = f32(row) * 12.0 + 6.0;
        let dx = cx - globals.mouse.x;
        let dy = cy - globals.mouse.y;
        let radius = 48.0;
        let glow = exp(-(dx * dx + dy * dy) / (2.0 * radius * radius)) * 0.72;

        var streak = 0.0;
        if (globals.flags.y == 1u) {
            let vx = globals.mouse.x - globals.prev.x;
            let vy = globals.mouse.y - globals.prev.y;
            let len2 = vx * vx + vy * vy;
            let denom = max(len2, 9.0);
            let u = clamp(((cx - globals.prev.x) * vx
                         + (cy - globals.prev.y) * vy) / denom, 0.0, 1.0);
            let sx = globals.prev.x + u * vx;
            let sy = globals.prev.y + u * vy;
            let dist2 = (cx - sx) * (cx - sx) + (cy - sy) * (cy - sy);
            let moving = select(0.0, 1.0, len2 > 9.0);
            streak = exp(-dist2 / (2.0 * 11.0 * 11.0)) * (0.42 * u * moving);
        }
        amount = clamp(glow + streak, 0.0, 0.88);
    }

    let red = vec3<f32>(255.0, 38.0, 48.0);
    rgb = rgb * (1.0 - amount) + red * amount;

    out_l[i] = letters;
    out_ink[i] = vec4<f32>(trunc(clamp(rgb, vec3<f32>(0.0), vec3<f32>(255.0))), 0.0);
}
