// The two gaussian blurs the Python applies to the cell-resolution light
// image, combined into the low-resolution halo:
//     halo_low = clamp(0.42 * near + 1.07 * far, 0, 255)
// with near = blur(light, sigma 0.76 x 1.14) and far = blur(light^2 / 255,
// sigma 2.7 x 4.05). Kernel radii are round(3 * sigma) and the kernels are
// zero-padded, so taps outside the grid contribute nothing.

@group(0) @binding(2) var light_tex: texture_2d<f32>;
@group(0) @binding(3) var halo_tex: texture_storage_2d<rgba16float, write>;

fn gauss(d: f32, sigma: f32) -> f32 {
    return exp(-(d * d) / (2.0 * sigma * sigma));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let col = i32(gid.x);
    let row = i32(gid.y);
    if (col >= i32(COLS) || row >= i32(ROWS)) {
        return;
    }

    let sy_near = 0.76;
    let sx_near = 1.14;
    let sy_far = 2.7;
    let sx_far = 4.05;

    // Full kernel sums (constant per pass, including the taps that fall
    // outside the grid).
    var sum_near = 0.0;
    var sum_far = 0.0;
    for (var j = -8; j <= 8; j = j + 1) {
        for (var i = -12; i <= 12; i = i + 1) {
            let wy = gauss(f32(j), sy_far);
            let wx = gauss(f32(i), sx_far);
            if (j >= -2 && j <= 2 && i >= -3 && i <= 3) {
                sum_near = sum_near + gauss(f32(j), sy_near) * gauss(f32(i), sx_near);
            }
            sum_far = sum_far + wy * wx;
        }
    }

    var near = vec3<f32>(0.0);
    var far = vec3<f32>(0.0);

    for (var j = -8; j <= 8; j = j + 1) {
        let y = row + j;
        if (y < 0 || y >= i32(ROWS)) {
            continue;
        }
        let wy_far = gauss(f32(j), sy_far);
        let wy_near = gauss(f32(j), sy_near);
        let use_near_row = j >= -2 && j <= 2;

        for (var i = -12; i <= 12; i = i + 1) {
            let x = col + i;
            if (x < 0 || x >= i32(COLS)) {
                continue;
            }
            let l = textureLoad(light_tex, vec2<i32>(x, y), 0).rgb;

            far = far + (wy_far * gauss(f32(i), sx_far) / sum_far) * (l * l / 255.0);

            if (use_near_row && i >= -3 && i <= 3) {
                near = near + (wy_near * gauss(f32(i), sx_near) / sum_near) * l;
            }
        }
    }

    let halo = clamp(0.42 * near + 1.07 * far, vec3<f32>(0.0), vec3<f32>(255.0));
    textureStore(halo_tex, vec2<i32>(col, row), vec4<f32>(halo, 1.0));
}
