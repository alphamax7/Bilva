// Bilva glass shader — WGSL port of BubuOS shader/glass.hlsl (MIT licence,
// https://github.com/Hellomyfriend19/BubuOS), written for Spike F.
//
// One pass draws one glass item into a transparent, premultiplied,
// monitor-sized layer. `gDesktop` is what is behind the item (the desktop
// capture + everything already drawn), with mip maps for the wide blur.
//
// Ported: sdRoundRect (squircle), BubbleSd, Cdf, the exponential lens
// refraction, the "spine" rim reflection, the chromatic split, the mip blur
// with Vogel taps (20 and 8), the press light, the grain, the hairline edge,
// the drop shadow and the premultiplied "over".
//
// Ported since: the kit layer stack (KitFill, KitInner, KitShadow, KitFlow —
// u.k.z), the text shape (uI.x = 2), the plain colour item (shape 4, BubuOS's
// uK.x = 10), four tail directions (uJ.z), the liquid merge (FlowSd / FlowOwn,
// binding 5), the overview thumbnails (binding 6) and the magnifier (shape 5).
// The pull gesture (PSPull) is shape 7 (Melt + Thread, shadow only).
// NOT ported: PSFrame (frames on other apps' windows — DWM rounds those).

struct Params {
    a: vec4<f32>, // xy window size (px)        zw glass centre in window (px)
    b: vec4<f32>, // xy glass size (px)         zw window origin in capture (px)
    c: vec4<f32>, // xy capture size (px)       z dpr    w time (s)
    d: vec4<f32>, // x refraction  y edgeThickness  z chromaticAberration  w frostedOpacity
    e: vec4<f32>, // x grainOpacity  y cornerRadius  z shadowOpacity  w shadowSoftness
    f: vec4<f32>, // rgb glassTint  w overall opacity
    g: vec4<f32>, // clip rect (left, top, right, bottom) in window px
    h: vec4<f32>, // xy shadow offset (css px)  z shadow edge-fade distance (px)  w rim bend
    i: vec4<f32>, // x shape: 0 rounded rect, 1 pill, 2 text, 3 speech bubble,
                  //   4 plain colour (tint only, no glass)
                  // y capture scale (0.5..1)   z blur radius (css px)   w refraction (pill)
    j: vec4<f32>, // rounded rect: x press light (0..1)  yz its centre  w its radius
                  // bubble: x tail x  y tail height  z 1 down, -1 up, 2 right, -2 left
                  // text: x css px per SDF px  w the atlas row (0..19)
    k: vec4<f32>, // x wallpaper (Spike H)  y thumbnail layer + 1  z kit layer (0 off, 1 dock .. 2 menu ..)  w performance mode (>0.5: 8 taps)
};

@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var gDesktop: texture_2d<f32>;
@group(0) @binding(2) var gLinear: sampler;
// text only (shape 2): x = distance, y = smoothed distance, in units of SDF_RANGE
@group(0) @binding(3) var gSdf: texture_2d<f32>;
// the live wallpaper (Spike H): used instead of gDesktop when u.k.x > 0.5
@group(0) @binding(4) var gWallpaper: texture_2d<f32>;
// the liquid merge (FlowSd / FlowOwn): up to 12 neighbours that flow into this
// item's shape — n.x = count (0 = alone), n.y = softness k (css px),
// n.z = this piece's place in the order
struct Flow {
    n: vec4<f32>,
    a: array<vec4<f32>, 12>,
    b: array<vec4<f32>, 12>,
};
@group(0) @binding(5) var<uniform> flow: Flow;
// overview thumbnails: 8 layers of 512x288, u.k.y = layer + 1 (0 = none)
@group(0) @binding(6) var gThumbs: texture_2d_array<f32>;

/// Distance in SDF px that a stored value of 1.0 stands for (glass.hlsl).
const SDF_RANGE: f32 = 512.0;

/// The texture the glass refracts: the captured desktop, or the live
/// wallpaper when the item asks for it (u.k.x > 0.5, Spike H).
fn sample_src(uv: vec2<f32>, lod: f32) -> vec3<f32> {
    if (u.k.x > 0.5) {
        return textureSampleLevel(gWallpaper, gLinear, uv, lod).rgb;
    }
    return textureSampleLevel(gDesktop, gLinear, uv, lod).rgb;
}

/// A pixel-exact read of the capture, for the magnifier at high zoom: the
/// mip chain would blur what the lens is trying to show (BubuOS switches
/// SampleLevel to Load above zoom 3).
fn sample_src_load(px: vec2<f32>) -> vec3<f32> {
    let coord = vec2<i32>(clamp(px, vec2<f32>(0.0), u.c.xy - vec2<f32>(1.0)));
    return textureLoad(gDesktop, coord, 0).rgb;
}

fn sat(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn sat3(x: vec3<f32>) -> vec3<f32> {
    return clamp(x, vec3<f32>(0.0), vec3<f32>(1.0));
}

// One oversized triangle covering the whole window. No vertex buffer needed.
@vertex
fn vs_main(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let t = vec2<f32>(f32((id << 1u) & 2u), f32(id & 2u));
    return vec4<f32>(t * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

// Continuous corners ("squircle"): they start earlier and bend softer than a
// circle. Circles and pills have no straight edge to start from and stay round.
fn sd_round_rect(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let k = sat((min(b.x, b.y) / max(r, 0.01) - 1.0) / 0.4);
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

// Speech bubble: the capsule and a small rounded wedge flow into each other.
// u.j.z: 1 tail below, -1 above, 2 right, -2 left (BubuOS's encoding — a side
// tail swaps the axes and halves its reach).
fn bubble_sd(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    var q0 = p;
    var h = b;
    var up = u.j.z;
    if (abs(up) > 1.5) {
        q0 = p.yx;
        h = b.yx;
        up *= 0.5;
    }
    let t = max(u.j.y, 0.01);
    let bb = t * 1.12;
    let tip = t * 0.16;
    let len = sqrt(t * t + bb * bb);
    let body = sd_round_rect(q0, h, r);
    let q = vec2<f32>(abs(q0.x - u.j.x), q0.y * up - (h.y + t - tip));
    let side = dot(q, vec2<f32>(t, bb) / len);
    let along = dot(q, vec2<f32>(bb, -t) / len);
    let near = select(side, length(q), along < 0.0);
    let wedge = max(near - tip, h.y - 3.0 - q0.y * up);
    let k = t * 0.55;
    let m = max(k - abs(body - wedge), 0.0) / k;
    return min(body, wedge) - m * m * k * 0.25;
}

// TextSd in glass.hlsl: the SDF texture covers the item box; outside it the
// distance is the plain distance to the box.
// The SDF is an atlas of TEXT_ROWS rows of 128 px: u.j.w picks the row.
const TEXT_ROWS: f32 = 40.0;

fn text_sd(p: vec2<f32>, half_size: vec2<f32>) -> vec2<f32> {
    let q = clamp(p, -half_size, half_size);
    var uv = q / (2.0 * half_size) + vec2<f32>(0.5);
    uv.y = (uv.y + u.j.w) / TEXT_ROWS;
    let s = textureSampleLevel(gSdf, gLinear, uv, 0.0).xy;
    return s * SDF_RANGE * u.j.x + vec2<f32>(length(p - q));
}

// FlowSd: the exponential smooth-min over this shape and its neighbours.
fn flow_sd(p: vec2<f32>, h: vec2<f32>, r: f32) -> f32 {
    let d0 = sd_round_rect(p, h, r);
    let n = min(i32(flow.n.x), 12);
    if (n <= 0) {
        return d0;
    }
    let k = max(flow.n.y, 0.05);
    var d: array<f32, 12>;
    var m = d0;
    for (var i: i32 = 0; i < n; i = i + 1) {
        d[i] = sd_round_rect(p - flow.a[i].xy, flow.a[i].zw, flow.b[i].x);
        m = min(m, d[i]);
    }
    var s = exp((m - d0) / k);
    for (var i: i32 = 0; i < n; i = i + 1) {
        s += exp((m - d[i]) / k);
    }
    return m - k * log(s);
}

// FlowOwn: is this pixel's nearest piece this one (ties to the lower order)?
fn flow_own(p: vec2<f32>, h: vec2<f32>, r: f32) -> bool {
    let d0 = sd_round_rect(p, h, r);
    let n = min(i32(flow.n.x), 12);
    for (var i: i32 = 0; i < n; i = i + 1) {
        let di = sd_round_rect(p - flow.a[i].xy, flow.a[i].zw, flow.b[i].x);
        if (di < d0 || (di == d0 && flow.b[i].z < flow.n.z)) {
            return false;
        }
    }
    return true;
}

fn shape_sd(p: vec2<f32>, half_size: vec2<f32>, corner_radius: f32) -> f32 {
    // shape 5: the magnifier — a circle
    if (u.i.x > 4.5) {
        return length(p) - half_size.x;
    }
    // the merge applies to rounded rects and pills (u.i.x < 1.5)
    if (u.i.x < 1.5 && flow.n.x > 0.5) {
        return flow_sd(p, half_size, corner_radius);
    }
    if (u.i.x > 2.5) {
        return bubble_sd(p, half_size, corner_radius);
    }
    if (u.i.x > 1.5) {
        return text_sd(p, half_size).x;
    }
    return sd_round_rect(p, half_size, corner_radius);
}

// The Gaussian CDF approximation the drop shadow is built from.
fn cdf(z: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.2316419 * abs(z));
    let q = 0.3989423 * exp(-0.5 * z * z) * t
        * (0.3193815 + t * (-0.3565638 + t * (1.781478 + t * (-1.821256 + t * 1.330274))));
    return select(q, 1.0 - q, z > 0.0);
}

// ---- the Apple-design-kit layer stack (BubuOS's uK.x) ----------------------
// u.k.z: 0 off, 1 dock (dark) .. 1.3 dock light, 2 menu .. 2.3 menu light,
// 3 dark window, 4 light window, 6 light button, 7 dark button, 8 dock
// inner shadows only, 9 name label, 10 plain colour (shape 4).
fn lum3(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.59, 0.11));
}

fn set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    let d = l - lum3(c);
    return c + vec3<f32>(d);
}

fn dock_day(k: f32) -> f32 {
    if (k < 1.5) {
        return sat((k - 1.0) / 0.3);
    }
    if (k > 7.5 && k < 8.5) {
        return sat((k - 8.0) / 0.3);
    }
    return 0.0;
}

fn menu_day(k: f32) -> f32 {
    if (k > 1.5 && k < 2.5) {
        return sat((k - 2.0) / 0.3);
    }
    return 0.0;
}

/// Light-mode tint for menus and panels: the dock's tint, lifted so black
/// text stays readable on any wallpaper (BubuOS's PanelFill).
fn panel_fill(c: vec3<f32>) -> vec3<f32> {
    let l = lum3(c);
    return sat3(l * 0.27 + 0.69 + (c - l) * 0.65);
}

/// The kit fill: what a layer's glass does to the colour behind it.
fn kit_fill(c: vec3<f32>, k: f32) -> vec3<f32> {
    if (k > 7.5) {
        return mix(c, panel_fill(c), dock_day(k));
    }
    if (k < 1.5) {
        // dock: lift the dark, hardly touch the light (measured on a real Mac)
        let l0 = lum3(c);
        let day = sat3(l0 * 0.726 + 0.160 + (c - l0) * 1.25);
        var d = mix(c, set_lum(c, 0.271), 0.5);
        d = mix(d, max(d + 0.102 - 1.0, vec3<f32>(0.0)), 0.1);
        return mix(max(d, vec3<f32>(0.08)), day, dock_day(k));
    }
    if (k > 6.5) {
        return mix(c, vec3<f32>(0.27, 0.27, 0.285), 0.62); // buttons
    }
    if (k > 5.5) {
        return mix(c, vec3<f32>(1.0), 0.72) - 0.018;
    }
    if (k > 2.5) {
        // windows: nearly solid, a hint of the colours behind them
        let l = select(0.99, 0.226, k < 3.5);
        return mix(c, mix(vec3<f32>(l), set_lum(c, l), select(0.5, 0.30, k < 3.5)), select(0.992, 0.95, k < 3.5));
    }
    // menu
    let o = vec3<f32>(
        select(1.0, 2.0 * c.r, c.r < 0.5),
        select(1.0, 2.0 * c.g, c.g < 0.5),
        select(1.0, 2.0 * c.b, c.b < 0.5),
    );
    let day = panel_fill(c);
    let m = mix(c, o, 0.2);
    return mix(mix(m, set_lum(m, 0.25), 0.8), day, menu_day(k));
}

/// An inner shadow: how much of it lies on p (BubuOS's `Inner`).
fn inner_sd(p: vec2<f32>, h: vec2<f32>, r: f32, off: vec2<f32>, spread: f32, blur: f32) -> f32 {
    let b = h - vec2<f32>(spread);
    return cdf(sd_round_rect(p - off, b, max(r - spread, 0.0)) / max(blur * 0.5, 0.05));
}

/// `KitInner`: the highlights of a kit layer, all "linear dodge" = added.
/// The glow size is 1 (BubuOS's uK.y default; Bilva has no free field for it).
fn kit_inner(p: vec2<f32>, h: vec2<f32>, r: f32, k: f32) -> vec3<f32> {
    if (k < 1.5 || k > 7.5) {
        // dock: the inner shadows only (8) or the dock's own glass
        return vec3<f32>(0.086)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -16.0), -16.0, 16.0)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 16.0), -16.0, 16.0))
             + vec3<f32>(mix(0.502, 0.86, dock_day(k)))
                * (inner_sd(p, h, r, vec2<f32>(0.0, -2.5), -2.5, 1.5)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 2.5), -2.5, 1.5));
    }
    if (k > 6.5) {
        // dark buttons
        return vec3<f32>(0.40)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -2.0), -2.0, 1.4)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 2.0), -2.0, 1.4))
             + vec3<f32>(0.10)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -9.0), -9.0, 9.0)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 9.0), -9.0, 9.0))
             + vec3<f32>(0.10) * inner_sd(p, h, r, vec2<f32>(0.0), 0.5, 0.6);
    }
    if (k > 5.5) {
        // light buttons: a grey hairline, a bright lip top and bottom, faint shade
        return vec3<f32>(-0.115) * inner_sd(p, h, r, vec2<f32>(0.0), 0.4, 0.7)
             + vec3<f32>(0.085)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -2.2), -2.2, 1.6)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 2.2), -2.2, 1.6))
             - vec3<f32>(0.022)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -10.0), -10.0, 10.0)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 10.0), -10.0, 10.0));
    }
    if (k > 3.5) {
        // light window
        return vec3<f32>(-0.045) * exp(sd_round_rect(p, h, r) / 7.0)
             - vec3<f32>(0.05) * inner_sd(p, h, r, vec2<f32>(0.0), 0.5, 0.5)
             + vec3<f32>(0.04) * inner_sd(p, h, r, vec2<f32>(0.0, 2.5), -2.5, 1.5);
    }
    if (k > 2.5) {
        // dark window: a thin line all round, much brighter top and bottom
        return vec3<f32>(0.23) * inner_sd(p, h, r, vec2<f32>(0.0), 0.5, 0.5)
             + vec3<f32>(0.72)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -2.5), -2.5, 1.5)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 2.5), -2.5, 1.5))
             + vec3<f32>(0.035)
                * (inner_sd(p, h, r, vec2<f32>(0.0, -16.0), -16.0, 16.0)
                   + inner_sd(p, h, r, vec2<f32>(0.0, 16.0), -16.0, 16.0))
             + vec3<f32>(0.03) * inner_sd(p, h, r, vec2<f32>(16.0, 0.0), -16.0, 18.0);
    }
    // menu
    return vec3<f32>(mix(0.25, 0.55, menu_day(k))) * inner_sd(p, h, r, vec2<f32>(0.0), 0.5, 0.5)
         + vec3<f32>(0.051)
            * (inner_sd(p, h, r, vec2<f32>(0.0, -40.0), -40.0, 10.0)
               + inner_sd(p, h, r, vec2<f32>(0.0, 40.0), -40.0, 10.0));
}

/// `KitFlow`: the same highlights on the joint shape of pieces that flow
/// together (the dock pills). One loop, so the shader stays small.
fn kit_flow(p: vec2<f32>, h: vec2<f32>, r: f32, sd: f32, k: f32) -> vec3<f32> {
    let menu = k > 1.5 && k < 2.5;
    var v = 0.0;
    if (menu) {
        v = mix(0.25, 0.55, menu_day(k)) * cdf((sd + 0.5) / 0.25);
    }
    let first: i32 = select(0, 2, menu);
    for (var i: i32 = first; i < 4; i = i + 1) {
        let far = select(select(16.0, 40.0, menu), 2.5, i < 2);
        let blur = select(select(16.0, 10.0, menu), 1.5, i < 2);
        let w = select(select(0.086, 0.051, menu), mix(0.502, 0.86, dock_day(k)), i < 2);
        let off = select(-far, far, (i & 1) == 1);
        v += w * cdf((flow_sd(p + vec2<f32>(0.0, off), h, r) - far) / max(blur * 0.5, 0.05));
    }
    return vec3<f32>(v);
}

/// `KitShadow`: what darkens the outside of a kit layer (0..1, black).
fn kit_shadow(p: vec2<f32>, h: vec2<f32>, r: f32, sd: f32, dpr: f32, k: f32) -> f32 {
    let line0 = sat(0.5 - (sd - 0.5) * dpr); // a half-pixel outline
    if (k < 1.5) {
        return 0.25 * line0;
    }
    if (k > 5.5) {
        let a = select(0.085, 0.30, k > 6.5);
        let b = select(0.03, 0.25, k > 6.5);
        return a * cdf(-sd_round_rect(p - vec2<f32>(0.0, 2.0), h, r) / 4.5) + b * line0;
    }
    let side = max(
        sat(0.5 - sd_round_rect(p - vec2<f32>(1.25, 0.0), h - vec2<f32>(0.75), r) * dpr),
        sat(0.5 - sd_round_rect(p + vec2<f32>(1.25, 0.0), h - vec2<f32>(0.75), r) * dpr),
    );
    let md = 1.0 - 0.45 * menu_day(k);
    let wide = 0.45 * md * cdf(-sd_round_rect(p - vec2<f32>(0.0, 8.0), h, r) / 24.0);
    return 1.0 - (1.0 - wide) * (1.0 - 0.45 * md * line0) * (1.0 - 0.35 * md * side);
}

/// The pull gesture's capsule (BubuOS's `Thread`).
fn thread_sd(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, ra: f32, rb: f32) -> f32 {
    let d = b - a;
    let h = sat(dot(p - a, d) / max(dot(d, d), 0.01));
    return length(p - a - d * h) - mix(ra, rb, h);
}

/// The cubic smooth-min that melts two shapes into one (BubuOS's `Melt`).
fn melt_sd(a: f32, b: f32, k: f32) -> f32 {
    let kk = max(k, 0.01);
    let h = sat(1.0 - abs(a - b) / kk);
    return min(a, b) - h * h * h * kk / 6.0;
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    let d = dot(q, q + vec2<f32>(45.32));
    q += vec2<f32>(d);
    return fract(q.x * q.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dpr = u.c.z;
    let time = u.c.w;
    let refraction_strength = u.d.x;
    let edge_thickness = u.d.y;
    let chromatic = u.d.z;
    let frosted_opacity = u.d.w;
    let grain_opacity = u.e.x;
    let corner_radius = u.e.y;
    let shadow_opacity = u.e.z;
    let shadow_softness = u.e.w;
    let tint = u.f.rgb;

    // All geometry is in "css px" (device px / dpr) so the numbers keep their
    // meaning at any display scale.
    let px = pos.xy;
    let pixel = px / dpr;
    let centre = u.a.zw / dpr;
    let half_size = u.b.xy * 0.5 / dpr;

    let p = pixel - centre;
    let sd = shape_sd(p, half_size, corner_radius);

    // anti-aliased coverage: one device pixel of transition at the edge
    let cov = sat(0.5 - sd * dpr);

    // the liquid merge: a pixel that belongs to a neighbour is left to it
    if (u.i.x < 1.5 && flow.n.x > 0.5 && !flow_own(p, half_size, corner_radius)) {
        return vec4<f32>(0.0);
    }

    // shape 7: the pull gesture (BubuOS's PSPull) — the panel pulled out of
    // the bubble: a thread melted into the panel's bottom edge, drawn as a
    // black shadow shape only (no glass). u.j.x = the thread's x, u.j.y = the
    // pull distance, u.i.w = the melt radius
    if (u.i.x > 6.5) {
        let on = sat(u.j.y / 8.0);
        let low = half_size.y - 8.0;
        var psd = sd_round_rect(p, half_size, corner_radius);
        if (on > 0.0) {
            psd = melt_sd(
                psd,
                thread_sd(
                    p,
                    vec2<f32>(u.j.x, low),
                    vec2<f32>(u.j.x, low + u.j.y),
                    7.5 * on,
                    7.5 * on,
                ),
                u.i.w * on,
            );
        }
        let black = sat(0.5 - psd * dpr);
        let shade = 0.18 * exp(-max(psd, 0.0) / 9.0) * sat(u.j.y / 16.0);
        return vec4<f32>(0.0, 0.0, 0.0, max(shade * (1.0 - black), 0.0) + black) * u.f.w;
    }

    // shape 4: a plain colour item — BubuOS's uK.x = 10, "not glass at all:
    // one plain colour". No refraction, no shadow: just the tint over the
    // shape, with the coverage and the overall opacity.
    if (u.i.x > 3.5) {
        return vec4<f32>(tint, 1.0) * cov * u.f.w;
    }

    // drop shadow, only where the glass does not cover it
    var shadow_a = 0.0;
    if (cov < 1.0) {
        if (u.k.z > 0.5) {
            shadow_a = kit_shadow(p, half_size, corner_radius, sd, dpr, u.k.z);
        } else {
            shadow_a = shadow_opacity
                * exp(-max(shape_sd(p - u.h.xy, half_size, corner_radius), 0.0) / shadow_softness);
        }
        shadow_a *= smoothstep(
            0.0,
            u.h.z * dpr,
            min(min(px.x - u.g.x, u.g.z - px.x), min(px.y - u.g.y, u.g.w - px.y)),
        );
    }

    var glass_rgb = vec3<f32>(0.0);

    if (sd < 1.0 / dpr) {
        let d_edge = max(-sd, 0.0);

        // exponential "lens" profile: strongest bend right at the rim
        let slope = exp(-d_edge / edge_thickness) / edge_thickness;

        var normal2d = vec2<f32>(0.0);
        if (u.i.x > 0.5 || d_edge < 4.0 || slope * refraction_strength * 120.0 * dpr > 0.03) {
            // surface normal from the SDF gradient
            let eps = 1.0;
            let sd_dx = shape_sd(p + vec2<f32>(eps, 0.0), half_size, corner_radius);
            let sd_dy = shape_sd(p + vec2<f32>(0.0, eps), half_size, corner_radius);
            let grad = vec2<f32>(sd_dx - sd, sd_dy - sd) / eps;
            let n_dir = select(
                vec2<f32>(0.0),
                normalize(grad),
                length(grad) > 0.001,
            );

            let border_rim = select(0.0, (4.0 - d_edge) * 0.12, d_edge < 4.0);
            normal2d = -n_dir * (slope * refraction_strength * 120.0 + border_rim * 25.0 * u.h.w);

            // The outermost line is a reflection. It looks at the "spine" of
            // the glass, a rectangle as far inside as the rim can see, instead
            // of straight inwards — so what the short side reflects runs on
            // around the corner.
            if (u.i.x < 0.5 && u.h.w > 0.001) {
                let reach = refraction_strength * 120.0 / edge_thickness + 12.0 * u.h.w;
                let spine = max(half_size - vec2<f32>(max(reach, corner_radius)), vec2<f32>(0.0));
                let to = clamp(p, -spine, spine) - p;
                let len = length(to);
                let far = select(
                    1.0,
                    clamp((len + d_edge) / max(reach, 0.01), 1.0, 1.4),
                    reach >= corner_radius,
                );
                let w = (1.0 - smoothstep(1.2, 3.4, d_edge)) * step(0.5, len);
                let aim = to / max(len, 0.5) * far;
                let bend = slope * refraction_strength * 120.0 + border_rim * 25.0 * u.h.w;
                normal2d = mix(
                    normal2d,
                    aim * bend,
                    exp(-d_edge * d_edge / (2.0 * 7.0 * 7.0)) * step(0.5, len),
                );
                normal2d = mix(normal2d, aim * reach, w);
            }
            // where a bubble's tail begins the edges would bend the picture
            // against each other: calm there
            if (u.i.x > 2.5) {
                normal2d *= mix(
                    0.08,
                    1.0,
                    smoothstep(
                        u.j.y * 0.9,
                        u.j.y * 2.6,
                        length(p - vec2<f32>(u.j.x, half_size.y * u.j.z)),
                    ),
                );
            }
        }

        // pixel offset (device px) -> uv offset in the capture texture
        let inv_size = 1.0 / u.c.xy;
        let uv_base = px * inv_size;
        let uv_offset = normal2d * dpr * inv_size;

        let lo = 0.5 * inv_size;
        let hi = 1.0 - lo;
        let uv_r = clamp(uv_base + uv_offset * (1.0 + chromatic * 4.0), lo, hi);
        let uv_g = clamp(uv_base + uv_offset, lo, hi);
        let uv_b = clamp(uv_base + uv_offset * (1.0 - chromatic * 4.0), lo, hi);

        var refracted = vec3<f32>(0.0);
        let blur_radius = u.i.z;

        if (u.i.x < 0.5 || u.i.x > 1.5) {
            if (blur_radius > 0.05) {
                // the mip map does most of the blur, the taps smooth it
                let lod = max(log2(max(blur_radius * dpr * u.i.y / 2.2, 1.0)), 0.0);
                let rad = blur_radius * dpr * inv_size;
                let split = uv_offset * chromatic * 4.0 * u.c.xy;

                if (u.k.w > 0.5) {
                    // performance mode: fewer taps from a smaller copy
                    var acc = vec3<f32>(0.0);
                    for (var k: i32 = 0; k < 8; k = k + 1) {
                        let ang = f32(k) * 2.39996323;
                        let off = vec2<f32>(cos(ang), sin(ang))
                            * sqrt((f32(k) + 0.5) / 8.0) * rad;
                        acc += sample_src(clamp(uv_g + off, lo, hi), lod + 0.5);
                    }
                    refracted = acc / 8.0;
                } else if (dot(split, split) < 0.0225) {
                    // away from the edges the colours do not split
                    var acc = vec3<f32>(0.0);
                    for (var k: i32 = 0; k < 20; k = k + 1) {
                        let ang = f32(k) * 2.39996323;
                        let off = vec2<f32>(cos(ang), sin(ang))
                            * sqrt((f32(k) + 0.5) / 20.0) * rad;
                        acc += sample_src(clamp(uv_g + off, lo, hi), lod);
                    }
                    refracted = acc / 20.0;
                } else {
                    var acc = vec3<f32>(0.0);
                    for (var k: i32 = 0; k < 20; k = k + 1) {
                        let ang = f32(k) * 2.39996323;
                        let b = vec2<f32>(cos(ang), sin(ang))
                            * sqrt((f32(k) + 0.5) / 20.0) * rad;
                        acc.r += sample_src(clamp(uv_r + b, lo, hi), lod).r;
                        acc.g += sample_src(clamp(uv_g + b, lo, hi), lod).g;
                        acc.b += sample_src(clamp(uv_b + b, lo, hi), lod).b;
                    }
                    refracted = acc / 20.0;
                }
            } else {
                refracted = vec3<f32>(
                    sample_src(uv_r, 0.0).r,
                    sample_src(uv_g, 0.0).g,
                    sample_src(uv_b, 0.0).b,
                );
            }
        } else {
            refracted = vec3<f32>(
                sample_src(uv_r, 0.0).r,
                sample_src(uv_g, 0.0).g,
                sample_src(uv_b, 0.0).b,
            );
        }

        // the magnifier (shape 5): a real lens — calm in the middle, bent
        // towards the rim, chromatic split at the rim (BubuOS's PSLoupe).
        // u.i.w = the zoom (2.5 by default)
        if (u.i.x > 4.5) {
            let R = half_size.x;
            let d = length(p);
            let rim = sat(1.0 - max(R - d, 0.0) / 22.0);
            let bend = smoothstep(0.30, 0.96, rim);
            let zoom = max(u.i.w, 1.0);
            let n = p / max(d, 0.001);
            let flat_ = p / zoom;
            let around = n * (R + (R - d) * 1.6);
            let at = mix(flat_, around, bend);
            let uv_at = (u.a.zw + at) * inv_size;
            let split = n * bend * 2.2 * dpr * inv_size;
            if (zoom > 3.0 && u.k.x < 0.5) {
                // high zoom: read the pixels, not the mips
                let split_px = n * bend * 2.2 * dpr;
                let at_px = u.a.zw + at;
                refracted = vec3<f32>(
                    sample_src_load(at_px + split_px).r,
                    sample_src_load(at_px).g,
                    sample_src_load(at_px - split_px).b,
                );
            } else {
                refracted = vec3<f32>(
                    sample_src(clamp(uv_at + split, lo, hi), 0.0).r,
                    sample_src(clamp(uv_at, lo, hi), 0.0).g,
                    sample_src(clamp(uv_at - split, lo, hi), 0.0).b,
                );
            }
        }

        // an overview tile shows its thumbnail instead of the backdrop
        if (u.k.y > 0.5) {
            let layer = i32(u.k.y) - 1;
            let uv = clamp(p / (2.0 * half_size) + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
            refracted = textureSampleLevel(gThumbs, gLinear, uv, layer, 0.0).rgb;
        }

        var g = mix(refracted, tint, frosted_opacity);

        // the kit layer: a dock, a menu or a window does more than tint
        if (u.k.z > 0.5) {
            g = kit_fill(g, u.k.z);
            // the joint highlights when the pieces flow together, the
            // per-layer ones otherwise (BubuOS: if vN.x > 0.5 KitFlow else KitInner)
            if (flow.n.x > 0.5) {
                g += kit_flow(p, half_size, corner_radius, sd, u.k.z);
            } else {
                g += kit_inner(p, half_size, corner_radius, u.k.z);
            }
        }

        // gMelt: how much of the shape at this pixel comes from the neighbours
        // — where two pieces have flowed together there is no rectangle to
        // look at (BubuOS drops the press light and the hairline there)
        var mine = 1.0;
        if (u.i.x < 1.5 && flow.n.x > 0.5) {
            let own_sd = sd_round_rect(p, half_size, corner_radius);
            let melt = max(own_sd - sd, 0.0);
            mine = 1.0 - smoothstep(0.02, 0.6, melt);
        }

        // press light: a white radial gradient, "overlay" blended
        if (u.i.x < 0.5 && u.j.x > 0.001) {
            let q = sat(length(p - u.j.yz) / max(u.j.w, 1.0));
            let a = u.j.x * mine * (1.0 - smoothstep(0.0, 1.0, q));
            let ov = sat3(2.0 * g);
            g = mix(g, ov, 0.55 * a) + vec3<f32>(0.08 * a);
        }

        let grain = (noise(px + vec2<f32>(time * 12.0, 0.0)) - 0.5) * grain_opacity;
        g += vec3<f32>(grain);

        let hairline = (1.0 - smoothstep(0.0, 1.5, abs(sd))) * mine;
        g += vec3<f32>(0.25 * hairline);

        glass_rgb = sat3(g);
    }

    // Premultiplied "over": glass on top of shadow
    let glass = vec4<f32>(glass_rgb, 1.0) * cov;
    let shadow = vec4<f32>(0.0, 0.0, 0.0, shadow_a);
    return (glass + shadow * (1.0 - cov)) * u.f.w;
}
