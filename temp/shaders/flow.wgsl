// Bilva liquid merge — WGSL port of FlowSd / FlowOwn from BubuOS docs/glass.js
// (MIT licence). Spike G.
//
// Up to 12 neighbouring glass shapes are merged with one exponential
// smooth-minimum (log-sum-exp), so two panes that touch read as one liquid
// shape: the SDF has no seam and the refraction has nothing to catch on.

struct Flow {
    n: f32,       // neighbours in use, 0..12
    k: f32,       // blend radius (px)
    own: f32,     // spare: the caller's index
    spare: f32,
    a: array<vec4<f32>, 12>, // xy = neighbour centre, zw = neighbour half size
};

@group(0) @binding(3) var<uniform> flow: Flow;

fn sd_round_rect(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let k = clamp((min(b.x, b.y) / max(r, 0.01) - 1.0) / 0.4, 0.0, 1.0);
    if (k > 0.001 && r > 0.5) {
        let big_r = r * (1.0 + 0.4 * k);
        let n = 2.0 + 0.96 * k;
        let q = abs(p) - b + vec2<f32>(big_r);
        var d1 = max(q.x, q.y);
        if (min(q.x, q.y) > 0.0) {
            d1 = pow(pow(abs(q.x), n) + pow(abs(q.y), n), 1.0 / n);
        }
        return d1 - big_r;
    }
    let d = abs(p) - b + vec2<f32>(r);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - r;
}

fn neighbour_sd(p: vec2<f32>, r: f32, i: i32) -> f32 {
    let nb = flow.a[i];
    return sd_round_rect(p - nb.xy, nb.zw, r);
}

/// The merged distance of this shape and its neighbours.
fn flow_sd(p: vec2<f32>, h: vec2<f32>, r: f32) -> f32 {
    let d0 = sd_round_rect(p, h, r);
    let n = min(i32(flow.n), 12);
    if (n <= 0) {
        return d0;
    }
    let k = max(flow.k, 0.05);

    var d: array<f32, 12>;
    var m = d0;
    for (var i: i32 = 0; i < n; i = i + 1) {
        d[i] = neighbour_sd(p, r, i);
        m = min(m, d[i]);
    }

    var s = exp((m - d0) / k);
    for (var i: i32 = 0; i < n; i = i + 1) {
        s += exp((m - d[i]) / k);
    }
    return m - k * log(s);
}

/// How much of the pixel belongs to this shape (FlowOwn's weight): its share
/// of the blend, 0..1. With no neighbours it is 1.
fn flow_weight(p: vec2<f32>, h: vec2<f32>, r: f32) -> f32 {
    let d0 = sd_round_rect(p, h, r);
    let n = min(i32(flow.n), 12);
    if (n <= 0) {
        return 1.0;
    }
    let k = max(flow.k, 0.05);

    var d: array<f32, 12>;
    var m = d0;
    for (var i: i32 = 0; i < n; i = i + 1) {
        d[i] = neighbour_sd(p, r, i);
        m = min(m, d[i]);
    }

    var s = exp((m - d0) / k);
    for (var i: i32 = 0; i < n; i = i + 1) {
        s += exp((m - d[i]) / k);
    }
    return exp((m - d0) / k) / s;
}

/// True when this shape is the nearest one at this pixel (ties go to the
/// lower index — the caller's own shape first).
fn flow_own(p: vec2<f32>, h: vec2<f32>, r: f32) -> bool {
    let d0 = sd_round_rect(p, h, r);
    let n = min(i32(flow.n), 12);
    for (var i: i32 = 0; i < n; i = i + 1) {
        if (neighbour_sd(p, r, i) < d0) {
            return false;
        }
    }
    return true;
}

/// The blended opacity at this pixel: each shape's opacity weighted by its
/// share of the blend (FlowOwn's second component).
fn flow_opacity(p: vec2<f32>, h: vec2<f32>, r: f32, own_opacity: f32, neighbour_opacity: f32) -> f32 {
    let w = flow_weight(p, h, r);
    return w * own_opacity + (1.0 - w) * neighbour_opacity;
}
