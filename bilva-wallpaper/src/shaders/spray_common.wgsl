// The spray particle system shared by the spray and resolve passes.
//
// Python keeps 940 particles with fixed (pos, col, by, emission, life, kicks,
// cross, spark) attributes and, every frame, walks them in order, moving each
// one along the wave and stamping its cell when it is brighter than the water
// already there. On the GPU the same maths runs per particle; conflicting
// stamps on one cell are resolved by "brightest wins" instead of by order.

struct Particle {
    pos: f32,
    col: u32,
    by: u32,
    emission: f32,
    life: f32,
    kicks: f32,
    cross: f32,
    spark: f32,
};

struct Spray {
    ok: bool,
    cell: u32,
    color: vec3<f32>,
    mark: u32,
    level: f32,
};

fn spray_of(p: Particle, wave: u32, t: f32) -> Spray {
    var o: Spray;
    o.ok = false;
    o.cell = 0u;
    o.color = vec3<f32>(0.0);
    o.mark = 32u;
    o.level = 0.0;

    let start = select(-0.84, 5.62, wave == 1u);
    let top = select(2.0 + 17.0, 47.0 + 17.0, wave == 1u);
    let span = select(3.02, 3.13, wave == 1u);

    let age = pmod(t - start - p.emission + 3.0, PERIOD) - 3.0;
    if (age <= 0.0 || age >= p.life) {
        return o;
    }

    let a = age;
    let u = p.emission;
    let across0 = p.pos;

    let st = statics_of(p.col, p.by);
    let location = u + st.phase;
    let theta = 2.0 * PI * (location + start) / PERIOD;

    let flow = stepv(-0.25, 0.22, location / span);
    let run = -17.0 + top * flow
        * (1.0 - pow(max(1.0 - location / span, 0.0), 1.72));
    let head = run
        + st.bevel
        + 2.5 * sin(0.23 * across0 + 2.0 * theta)
        + 1.2 * sin(0.59 * across0 - 4.0 * theta)
        + 1.6 * st.coarse;

    let speed = top * 1.72 * pow(max(1.0 - location / span, 0.0), 0.72) / span;
    let stretch = a / p.life;
    let d = head + a * (speed * 0.80 + p.kicks) * (1.0 - 0.36 * stretch);
    let across = across0 + a * p.cross;

    let xf = round(0.607 * across + 0.795 * d + 119.5);
    let yf = round((-0.795 * across + 0.607 * d - 27.0 * a * (p.life - a)) / 1.5 + 44.5);

    if (xf < 0.0 || xf >= f32(COLS) || yf < 0.0 || yf >= f32(ROWS)) {
        return o;
    }

    let factor = stepv(0.0, 0.14, stretch) * stepv(1.0, 0.46, stretch);
    let color = tint(vec3<f32>(121.0, 219.0, 245.0),
                     vec3<f32>(245.0, 255.0, 255.0),
                     p.spark) * factor;

    o.ok = true;
    o.cell = u32(yf) * COLS + u32(xf);
    o.color = color;
    o.mark = pick_spray(p.spark);
    o.level = max(color.r, max(color.g, color.b));
    return o;
}
