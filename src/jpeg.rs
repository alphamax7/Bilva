//! A small baseline JPEG encoder with no crates: 8-bit, sequential, 4:4:4
//! (no chroma subsampling), the standard quantisation tables scaled by
//! quality, and Huffman tables built from the image's own symbol counts
//! (so the big standard tables are not needed).
//!
//! ```text
//! let jpg = bilva::jpeg::encode_rgba(&rgba, 1920, 1080, 88);
//! std::fs::write("screenshot.jpg", jpg)?;
//! ```

/// The zigzag order: index k in the scan is `ZIGZAG[k]` in the 8x8 block.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
    20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58,
    59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The standard luminance quantisation table (natural order).
const LUMA_Q: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
    56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81,
    104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// The standard chrominance quantisation table (natural order).
const CHROMA_Q: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
    99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Scale a base table by a quality (1..100), as in the JPEG examples.
fn scale_table(base: &[u16; 64], quality: u8) -> [u16; 64] {
    let q = quality.clamp(1, 100) as u32;
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut out = [1u16; 64];
    for i in 0..64 {
        let v = (base[i] as u32 * scale + 50) / 100;
        out[i] = v.clamp(1, 255) as u16;
    }
    out
}

/// The 1D cosine table: `c[u][x] = C(u)/2 * cos((2x+1)u*pi/16)`.
fn cosine_table() -> [[f32; 8]; 8] {
    let mut c = [[0f32; 8]; 8];
    for (u, row) in c.iter_mut().enumerate() {
        let cu = if u == 0 {
            1.0 / 2f32.sqrt()
        } else {
            1.0
        };
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = 0.5
                * cu
                * (((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI) / 16.0).cos();
        }
    }
    c
}

/// The 2D FDCT of one 8x8 block (row-major), separable.
fn fdct(block: &[f32; 64], c: &[[f32; 8]; 8]) -> [f32; 64] {
    let mut tmp = [0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0.0;
            for x in 0..8 {
                s += block[y * 8 + x] * c[u][x];
            }
            tmp[y * 8 + u] = s;
        }
    }
    let mut out = [0f32; 64];
    for x in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for y in 0..8 {
                s += tmp[y * 8 + x] * c[v][y];
            }
            out[v * 8 + x] = s;
        }
    }
    out
}

/// A canonical Huffman table: code lengths per symbol and the codes.
struct Huffman {
    bits: [u8; 16],
    values: Vec<u8>,
    codes: [u16; 256],
    lengths: [u8; 256],
}

/// Code lengths from symbol frequencies: a simple merge tree. The lengths can
/// exceed 16 for a skewed distribution — `limit_lengths` brings them down.
fn derive_lengths(freq: &[u32; 256]) -> [u8; 256] {
    let mut syms: Vec<(u32, usize)> = Vec::new();
    for (s, &f) in freq.iter().enumerate() {
        if f > 0 {
            syms.push((f, s));
        }
    }
    if syms.is_empty() {
        syms.push((1, 0));
    }
    let mut lengths = [0u8; 256];
    let mut nodes: Vec<(u64, Vec<usize>)> = syms
        .iter()
        .map(|&(f, s)| (f as u64, vec![s]))
        .collect();
    while nodes.len() > 1 {
        nodes.sort_by_key(|a| std::cmp::Reverse(a.0)); // heaviest first
        let (wa, sa) = nodes.pop().unwrap();
        let (wb, sb) = nodes.pop().unwrap();
        for s in sa.iter().chain(sb.iter()) {
            lengths[*s] = lengths[*s].saturating_add(1);
        }
        let mut merged = sa;
        merged.extend(sb);
        nodes.push((wa + wb, merged));
    }
    if syms.len() == 1 {
        // one symbol: a code length of 1 (a length of 0 is not a code)
        lengths[syms[0].1] = 1;
    }
    lengths
}

/// Limit the code lengths to 16 (JPEG Annex K.3): the counts per length are
/// shifted up until no code is longer than 16, then the lengths are handed
/// out again — the longest to the least frequent symbols. The code stays
/// complete (Kraft sum 1).
fn limit_lengths(lengths: &mut [u8; 256], freq: &[u32; 256]) {
    let mut bits = [0i32; 257];
    for &l in lengths.iter() {
        if l > 0 {
            bits[l as usize] += 1;
        }
    }
    for i in (17..=256usize).rev() {
        while bits[i] > 0 {
            let mut j = i - 2;
            while j > 0 && bits[j] == 0 {
                j -= 1;
            }
            if j == 0 {
                break;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
    }
    // the used symbols, least frequent first: the longest codes go to them
    let mut syms: Vec<usize> = (0..256).filter(|&s| lengths[s] > 0).collect();
    syms.sort_by_key(|&s| (freq[s], s));
    let mut idx = 0usize;
    for len in (1..=32usize).rev() {
        for _ in 0..bits[len].max(0) as usize {
            if idx < syms.len() {
                lengths[syms[idx]] = len as u8;
                idx += 1;
            }
        }
    }
}

/// Canonical codes from lengths: fills `bits`, `values` and `codes`, and
/// returns true when some symbol got the all-ones code (the decoders reserve
/// it for markers, so that symbol's length must grow by one).
fn assign_codes(lengths: &[u8; 256]) -> (Huffman, Option<usize>) {
    let mut bits = [0u8; 16];
    for &l in lengths.iter() {
        if l > 0 {
            bits[(l - 1) as usize] = bits[(l - 1) as usize].saturating_add(1);
        }
    }
    let mut values = Vec::new();
    for len in 1..=16u8 {
        for (s, &l) in lengths.iter().enumerate() {
            if l == len {
                values.push(s as u8);
            }
        }
    }
    let mut codes = [0u16; 256];
    let mut code = 0u32;
    let mut k = 0usize;
    let mut all_ones = None;
    for len in 1..=16u8 {
        for _ in 0..bits[(len - 1) as usize] {
            let s = values[k] as usize;
            codes[s] = code as u16;
            if code == (1u32 << len) - 1 {
                all_ones = Some(s);
            }
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    (
        Huffman {
            bits,
            values,
            codes,
            lengths: *lengths,
        },
        all_ones,
    )
}

/// Build a canonical Huffman table from symbol frequencies. The all-ones code
/// is reserved by the decoders (a marker), so if the tree assigns it, that
/// symbol's length grows by one and the codes are rebuilt.
fn build_huffman(freq: &[u32; 256]) -> Huffman {
    let mut lengths = derive_lengths(freq);
    limit_lengths(&mut lengths, freq);
    for _ in 0..64 {
        let (h, all_ones) = assign_codes(&lengths);
        let s = match all_ones {
            Some(s) => s,
            None => return h,
        };
        if lengths[s] < 16 {
            // one code shorter in the space than the tree fills: legal (the
            // standard tables are short by a code too) and the all-ones code
            // is no longer assigned
            lengths[s] += 1;
        } else {
            // the all-ones code sits at the maximum length and cannot grow:
            // move the longest code below 16 down to 16, which leaves the
            // code space short by one 16-bit code
            let mut victim: Option<usize> = None;
            let mut best = 0u8;
            for (t, &l) in lengths.iter().enumerate() {
                if l > 0 && l < 16 && l > best {
                    best = l;
                    victim = Some(t);
                }
            }
            match victim {
                Some(t) => lengths[t] = 16,
                None => return h,
            }
        }
    }
    assign_codes(&lengths).0
}

/// Bit writer with the JPEG 0xFF byte stuffing.
struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter {
            out: Vec::new(),
            acc: 0,
            n: 0,
        }
    }
    fn bits(&mut self, value: u32, count: u32) {
        if count == 0 {
            return;
        }
        self.acc = (self.acc << count) | (value & ((1u32 << count) - 1));
        self.n += count;
        while self.n >= 8 {
            self.n -= 8;
            let b = ((self.acc >> self.n) & 0xff) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0x00);
            }
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.bits(0, 8 - self.n);
        }
        self.out
    }
}

/// The number of bits a value needs (its JPEG "category"), 0 for 0.
fn category(v: i32) -> u32 {
    let a = v.unsigned_abs();
    if a == 0 {
        0
    } else {
        32 - a.leading_zeros()
    }
}

/// The bits that follow a category: `v` when positive, `v - 1 + (1<<cat)`
/// otherwise (the JPEG sign convention).
fn magnitude(v: i32, cat: u32) -> u32 {
    if v >= 0 {
        v as u32
    } else {
        (v + (1 << cat) - 1) as u32
    }
}

/// One quantised block, in zigzag order.
fn quantise(block: &[f32; 64], q: &[u16; 64], c: &[[f32; 8]; 8]) -> [i32; 64] {
    let d = fdct(block, c);
    let mut out = [0i32; 64];
    for k in 0..64 {
        let i = ZIGZAG[k];
        let v = d[i] / q[i] as f32;
        out[k] = if v >= 0.0 {
            (v + 0.5) as i32
        } else {
            (v - 0.5) as i32
        };
    }
    out
}

/// Count the symbols of a block (DC category and the AC run/size symbols) for
/// the two-pass Huffman build.
fn count_symbols(blocks: &[[i32; 64]], dc: &mut [u32; 256], ac: &mut [u32; 256]) {
    let mut prev = 0i32;
    for b in blocks {
        let diff = b[0] - prev;
        prev = b[0];
        dc[category(diff) as usize] += 1;
        let mut run = 0u32;
        for &v in b.iter().skip(1) {
            if v == 0 {
                run += 1;
                continue;
            }
            while run > 15 {
                ac[0xf0] += 1;
                run -= 16;
            }
            let size = category(v);
            ac[((run << 4) | size) as usize] += 1;
            run = 0;
        }
        if run > 0 {
            ac[0x00] += 1; // EOB
        }
    }
}

/// Write one entropy-coded block; `prev` is the component's last DC value.
fn encode_block(
    b: &[i32; 64],
    prev: &mut i32,
    dc: &Huffman,
    ac: &Huffman,
    w: &mut BitWriter,
) {
    let diff = b[0] - *prev;
    *prev = b[0];
    let cat = category(diff);
    let s = cat as usize;
    w.bits(dc.codes[s] as u32, dc.lengths[s] as u32);
    w.bits(magnitude(diff, cat), cat);
    let mut run = 0u32;
    for &v in b.iter().skip(1) {
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            w.bits(ac.codes[0xf0] as u32, ac.lengths[0xf0] as u32);
            run -= 16;
        }
        let size = category(v);
        let sym = ((run << 4) | size) as usize;
        w.bits(ac.codes[sym] as u32, ac.lengths[sym] as u32);
        w.bits(magnitude(v, size), size);
        run = 0;
    }
    if run > 0 {
        w.bits(ac.codes[0] as u32, ac.lengths[0] as u32); // EOB
    }
}

/// Encode RGBA pixels (width x height, 4 bytes each) to a JPEG.
pub fn encode_rgba(rgba: &[u8], width: usize, height: usize, quality: u8) -> Vec<u8> {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return Vec::new();
    }
    let c = cosine_table();
    let qy = scale_table(&LUMA_Q, quality);
    let qc = scale_table(&CHROMA_Q, quality);
    let mw = (width + 7) / 8;
    let mh = (height + 7) / 8;

    // the three planes, one f32 per pixel (edge pixels repeated for padding)
    let mut y_blocks: Vec<[i32; 64]> = Vec::with_capacity(mw * mh);
    let mut cb_blocks: Vec<[i32; 64]> = Vec::with_capacity(mw * mh);
    let mut cr_blocks: Vec<[i32; 64]> = Vec::with_capacity(mw * mh);
    let mut yb = [0f32; 64];
    let mut cbb = [0f32; 64];
    let mut crb = [0f32; 64];
    for by in 0..mh {
        for bx in 0..mw {
            for py in 0..8 {
                let sy = (by * 8 + py).min(height - 1);
                for px in 0..8 {
                    let sx = (bx * 8 + px).min(width - 1);
                    let i = (sy * width + sx) * 4;
                    let r = rgba[i] as f32;
                    let g = rgba[i + 1] as f32;
                    let b = rgba[i + 2] as f32;
                    let y = 0.299 * r + 0.587 * g + 0.114 * b;
                    let cb = -0.168736 * r - 0.331264 * g + 0.5 * b + 128.0;
                    let cr = 0.5 * r - 0.418688 * g - 0.081312 * b + 128.0;
                    let k = py * 8 + px;
                    yb[k] = y - 128.0;
                    cbb[k] = cb - 128.0;
                    crb[k] = cr - 128.0;
                }
            }
            y_blocks.push(quantise(&yb, &qy, &c));
            cb_blocks.push(quantise(&cbb, &qc, &c));
            cr_blocks.push(quantise(&crb, &qc, &c));
        }
    }

    // the Huffman tables, from this image's own symbol counts
    let mut dc_y = [0u32; 256];
    let mut ac_y = [0u32; 256];
    let mut dc_c = [0u32; 256];
    let mut ac_c = [0u32; 256];
    count_symbols(&y_blocks, &mut dc_y, &mut ac_y);
    count_symbols(&cb_blocks, &mut dc_c, &mut ac_c);
    count_symbols(&cr_blocks, &mut dc_c, &mut ac_c);
    let h_dc_y = build_huffman(&dc_y);
    let h_ac_y = build_huffman(&ac_y);
    let h_dc_c = build_huffman(&dc_c);
    let h_ac_c = build_huffman(&ac_c);

    // the entropy-coded scan: every block in MCU order (Y, Cb, Cr)
    let mut w = BitWriter::new();
    let (mut prev_y, mut prev_cb, mut prev_cr) = (0i32, 0i32, 0i32);
    for i in 0..y_blocks.len() {
        encode_block(&y_blocks[i], &mut prev_y, &h_dc_y, &h_ac_y, &mut w);
        encode_block(&cb_blocks[i], &mut prev_cb, &h_dc_c, &h_ac_c, &mut w);
        encode_block(&cr_blocks[i], &mut prev_cr, &h_dc_c, &h_ac_c, &mut w);
    }
    let scan = w.finish();

    // the file
    let mut out: Vec<u8> = Vec::with_capacity(scan.len() + 1024);
    out.extend_from_slice(&[0xff, 0xd8]); // SOI
    // APP0 JFIF
    out.extend_from_slice(&[0xff, 0xe0, 0x00, 0x10]);
    out.extend_from_slice(b"JFIF\0");
    out.extend_from_slice(&[0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00]);
    // DQT: the two tables, in zigzag order
    let mut dqt: Vec<u8> = Vec::new();
    for (tq, q) in [&qy, &qc].iter().enumerate() {
        dqt.push(0xff);
        dqt.push(0xdb);
        dqt.extend_from_slice(&[0x00, 67]);
        dqt.push(tq as u8); // Pq = 0 (8 bit), Tq = 0 or 1
        for k in 0..64 {
            dqt.push(q[ZIGZAG[k]] as u8);
        }
    }
    out.extend_from_slice(&dqt);
    // SOF0
    out.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08]);
    out.extend_from_slice(&(height as u16).to_be_bytes());
    out.extend_from_slice(&(width as u16).to_be_bytes());
    out.push(3);
    out.extend_from_slice(&[1, 0x11, 0]); // Y, 1x1 sampling, table 0
    out.extend_from_slice(&[2, 0x11, 1]); // Cb
    out.extend_from_slice(&[3, 0x11, 1]); // Cr
    // DHT: four tables
    for (tc_th, h) in [
        (0x00u8, &h_dc_y),
        (0x10u8, &h_ac_y),
        (0x01u8, &h_dc_c),
        (0x11u8, &h_ac_c),
    ] {
        out.extend_from_slice(&[0xff, 0xc4]);
        let len = 2 + 1 + 16 + h.values.len();
        out.extend_from_slice(&(len as u16).to_be_bytes());
        out.push(tc_th);
        out.extend_from_slice(&h.bits);
        out.extend_from_slice(&h.values);
    }
    // SOS
    out.extend_from_slice(&[0xff, 0xda, 0x00, 0x0c, 0x03]);
    out.extend_from_slice(&[1, 0x00]); // Y: DC 0, AC 0
    out.extend_from_slice(&[2, 0x11]); // Cb: DC 1, AC 1
    out.extend_from_slice(&[3, 0x11]); // Cr
    out.extend_from_slice(&[0x00, 0x3f, 0x00]); // Ss, Se, Ah/Al
    out.extend_from_slice(&scan);
    out.extend_from_slice(&[0xff, 0xd9]); // EOI
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: usize, h: usize) -> Vec<u8> {
        let mut v = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                v[i] = (x * 255 / w.max(1)) as u8;
                v[i + 1] = (y * 255 / h.max(1)) as u8;
                v[i + 2] = 128;
                v[i + 3] = 255;
            }
        }
        v
    }

    #[test]
    fn the_jpeg_has_the_markers_of_a_baseline_file() {
        let rgba = gradient(32, 24);
        let jpg = encode_rgba(&rgba, 32, 24, 90);
        assert_eq!(&jpg[..2], &[0xff, 0xd8], "SOI");
        assert_eq!(&jpg[jpg.len() - 2..], &[0xff, 0xd9], "EOI");
        // SOF0 carries the size
        let pos = jpg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        assert_eq!(u16::from_be_bytes([jpg[pos + 5], jpg[pos + 6]]), 24);
        assert_eq!(u16::from_be_bytes([jpg[pos + 7], jpg[pos + 8]]), 32);
        // no 0xFF may be followed by a byte other than a stuffed 0x00 inside
        // the scan other than a marker: the scan ends at EOI
        let sos = jpg.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
        let mut i = sos + 14;
        while i < jpg.len() - 2 {
            if jpg[i] == 0xff {
                assert_eq!(jpg[i + 1], 0x00, "byte stuffing at {i}");
                i += 2;
            } else {
                i += 1;
            }
        }
    }

    #[test]
    fn the_huffman_tables_never_use_the_all_ones_code() {
        // a skewed distribution: one very common symbol, many rare ones — the
        // case that gave the tree a depth over 16 (and used to produce a
        // table with the reserved all-ones code, which decoders reject)
        let mut freq = [0u32; 256];
        freq[0] = 100_000;
        for (s, f) in freq.iter_mut().enumerate().take(80).skip(1) {
            *f = 1 + (s as u32 % 7);
        }
        let h = build_huffman(&freq);
        let mut kraft = 0f64;
        for s in 0..256 {
            let l = h.lengths[s];
            if l == 0 {
                continue;
            }
            assert!(l <= 16, "code length {l} > 16");
            assert!(
                h.codes[s] as u32 != (1u32 << l) - 1,
                "symbol {s} got the all-ones code"
            );
            kraft += 2f64.powi(-(l as i32));
        }
        assert!(kraft <= 1.0 + 1e-9, "kraft {kraft} — over-subscribed");
        assert!(kraft > 0.9, "kraft {kraft} — the table is far from complete");
    }

    #[test]
    fn an_empty_image_is_an_empty_vec() {
        assert!(encode_rgba(&[], 0, 0, 90).is_empty());
        assert!(encode_rgba(&[0u8; 4], 4, 4, 90).is_empty());
    }

    #[test]
    fn a_flat_image_is_small() {
        let rgba = vec![200u8; 64 * 64 * 4];
        let jpg = encode_rgba(&rgba, 64, 64, 90);
        assert!(jpg.len() < 3000, "flat jpeg is {} bytes", jpg.len());
    }

    #[test]
    fn the_quality_changes_the_size() {
        let rgba = gradient(64, 64);
        let low = encode_rgba(&rgba, 64, 64, 20).len();
        let high = encode_rgba(&rgba, 64, 64, 95).len();
        assert!(low < high, "q20 {low} bytes vs q95 {high}");
    }
}
