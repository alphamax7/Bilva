//! The text atlas: the SDF rows, the font fit and the text item builder.

use super::*;

/// The text atlas: the SDF values of all TEXT_ROWS rows and the labels they
/// were built from, so a change redraws only the rows that changed. The first
/// upload is the whole atlas (`set_sdf`); after that each changed row goes in
/// on its own (`set_sdf_row`) — the clock tick used to re-SDF and re-upload
/// all 44 rows (20 MB) every minute.
pub(crate) struct TextAtlas {
    pub(crate) tw: usize,
    pub(crate) th: usize,
    pub(crate) values: Vec<f32>,
    pub(crate) labels: Vec<String>,
    pub(crate) built: bool,
}

impl TextAtlas {
    pub(crate) fn new(tw: usize, th: usize) -> Self {
        TextAtlas {
            tw,
            th,
            values: vec![0.0f32; tw * th * TEXT_ROWS],
            labels: vec![String::new(); TEXT_ROWS],
            built: false,
        }
    }

    /// Recompute the rows whose label changed and upload them; returns the
    /// number of rows redrawn (0 when nothing changed).
    pub(crate) fn update(&mut self, glass: &mut GlassRenderer, font: &[u8], labels: &[String]) -> usize {
        let mut changed: Vec<usize> = Vec::new();
        for (i, prev) in self.labels.iter().enumerate() {
            let new = labels.get(i).map(|s| s.as_str()).unwrap_or("");
            if new != prev.as_str() {
                changed.push(i);
            }
        }
        if changed.is_empty() {
            return 0;
        }
        let row_len = self.tw * self.th;
        for &i in &changed {
            let label = labels.get(i).map(|s| s.as_str()).unwrap_or("").to_string();
            self.labels[i] = label.clone();
            let start = i * row_len;
            if label.is_empty() {
                for v in self.values[start..start + row_len].iter_mut() {
                    *v = 0.0;
                }
            } else {
                // row 0 is the menu bar text in a 420x36 box: a short label
                // ("  13:04") would get a 96 px font and render ~79 px tall —
                // cap it at 40 px
                let max_px = if i == 0 { 40.0 } else { 96.0 };
                let values =
                    text_sdf(font, &label, fit_px(&label, self.tw, max_px), self.tw, self.th);
                if values.len() == row_len {
                    self.values[start..start + row_len].copy_from_slice(&values);
                }
            }
        }
        if !self.built {
            self.built = true;
            bilva::trace!("atlas: full upload {tw}x{}", self.th * TEXT_ROWS, tw = self.tw);
            glass.set_sdf(&self.values, self.tw as u32, (self.th * TEXT_ROWS) as u32);
        } else {
            for &i in &changed {
                let start = i * row_len;
                glass.set_sdf_row(
                    i,
                    &self.values[start..start + row_len],
                    self.tw as u32,
                    self.th as u32,
                );
            }
            bilva::trace!("atlas: {} row(s) redrawn", changed.len());
        }
        changed.len()
    }
}

/// A text item for one row of the atlas, centred at `centre`, `size` css px.
/// The SDF row is 512 x 128, so `size` must keep its 4:1 aspect (width = 4 x
/// height) or the glyphs stretch: every label box in the shell is 120 x 30.
pub(crate) fn atlas_text_item(
    glass_config: &bilva::config::GlassParams,
    window: [f32; 2],
    centre: [f32; 2],
    size: [f32; 2],
    row: usize,
) -> GlassParams {
    let mut t = GlassParams::from_config(glass_config, window, centre, size);
    t.i[0] = 2.0; // the text shape
    t.j[0] = (size[0] / 512.0).max(0.05); // css px per SDF px
    t.j[3] = row as f32; // the atlas row
    t
}

/// The font size that makes `text` fit the 512-wide SDF texture.
pub(crate) fn fit_px(text: &str, width: usize, max_px: f32) -> f32 {
    let chars = text.chars().count().max(1) as f32;
    // DejaVuSansMono advance is about 0.6 em
    (width as f32 * 0.95 / (chars * 0.62)).min(max_px).max(18.0)
}

/// Rasterise `text` with the embedded monospace font and turn the coverage
/// into a signed distance field (`bilva::sdf`), normalised to `SDF_RANGE`.
pub(crate) fn text_sdf(font_bytes: &[u8], text: &str, px: f32, w: usize, h: usize) -> Vec<f32> {
    let font = match FontRef::try_from_slice(font_bytes) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let scaled = font.as_scaled(px);
    // the glyph block is centred in the row, so a text box centred on a row
    // puts the label on the row's centre line
    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let baseline = ((h as f32 - (ascent - descent)) * 0.5).max(0.0) + ascent;
    let mut cov = vec![0u8; w * h];
    let mut pen = px * 0.1;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let glyph = id.with_scale_and_position(px, point(pen, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|x, y, c| {
                let gx = b.min.x as i32 + x as i32;
                let gy = b.min.y as i32 + y as i32;
                if gx >= 0 && gy >= 0 && (gx as usize) < w && (gy as usize) < h {
                    let idx = gy as usize * w + gx as usize;
                    let v = (c * 255.0).round().clamp(0.0, 255.0) as u8;
                    if v > cov[idx] {
                        cov[idx] = v;
                    }
                }
            });
        }
        pen += scaled.h_advance(id);
    }
    bilva::sdf::coverage_to_sdf(&cov, w, h)
        .into_iter()
        .map(|d| d / 512.0) // SDF_RANGE
        .collect()
}
