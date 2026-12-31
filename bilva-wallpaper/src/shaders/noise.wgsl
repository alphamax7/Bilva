// Value noise over the 256x256 random field, wrapping at the field edges.
// Python:
//     x = x + 512; y = y + 512
//     i, j = int(x), int(y); a, b = x - i, y - j
//     a, b = a*a*(3-2a), b*b*(3-2b)
//     bilinear over field[(i,j),(i+1,j),(i,j+1),(i+1,j+1)] with & 255 wrap

@group(0) @binding(1) var<storage, read> field: array<f32>;

fn noise2(x: f32, y: f32) -> f32 {
    let xo = x + 512.0;
    let yo = y + 512.0;

    let fi = floor(xo);
    let fj = floor(yo);

    let a0 = xo - fi;
    let b0 = yo - fj;
    let a = a0 * a0 * (3.0 - 2.0 * a0);
    let b = b0 * b0 * (3.0 - 2.0 * b0);

    let ii = i32(fi);
    let jj = i32(fj);
    let i0 = u32(ii & 255);
    let i1 = u32((ii + 1) & 255);
    let j0 = u32(jj & 255);
    let j1 = u32((jj + 1) & 255);

    let v00 = field[j0 * 256u + i0];
    let v01 = field[j0 * 256u + i1];
    let v10 = field[j1 * 256u + i0];
    let v11 = field[j1 * 256u + i1];

    return ((1.0 - a) * v00 + a * v01) * (1.0 - b)
         + ((1.0 - a) * v10 + a * v11) * b;
}
