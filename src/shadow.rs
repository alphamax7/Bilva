//! The centre-sampled shadow mask — Impossible OS's `gfx_cached_shadow`: for a
//! big shadow only the edge bands and one centre sample are stored, so a
//! screen-sized window needs O(radius) rows instead of a screen-sized mask.
//!
//! Bilva's shader computes its shadows analytically; this is the cached-mask
//! version for any future CPU-side shadow (the elevation table lives in
//! `bilva::tokens::Elevation`).

/// The index of `pos` in the stored rows of a mask with `extent` rows and
/// `band` stored rows at each end plus one centre sample.
pub fn mask_index(pos: u32, extent: u32, band: u32) -> usize {
    let band = band.min(extent / 2);
    if pos < band {
        return pos as usize;
    }
    if pos + band >= extent {
        // the bottom band, after the top band and the centre sample
        return (band + 1 + (pos - (extent - band))) as usize;
    }
    band as usize // one centre sample stands for every middle row
}

/// A mask stored the centre-sampled way.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowMask {
    pub extent: u32,
    pub band: u32,
    /// `band` top rows, one centre row, `band` bottom rows.
    rows: Vec<f32>,
}

impl ShadowMask {
    /// Build from a full `extent`-row profile.
    pub fn new(profile: &[f32], band: u32) -> Self {
        let extent = profile.len() as u32;
        let band = band.min(extent / 2);
        let mut rows = Vec::with_capacity((band * 2 + 1) as usize);
        rows.extend_from_slice(&profile[..band as usize]);
        rows.push(profile[(extent / 2) as usize]);
        rows.extend_from_slice(&profile[(extent - band) as usize..]);
        Self { extent, band, rows }
    }

    /// The stored row count.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The value at row `pos` (the edge rows are exact, the middle is the
    /// centre sample).
    pub fn sample(&self, pos: u32) -> f32 {
        if pos >= self.extent || self.rows.is_empty() {
            return 0.0;
        }
        self.rows[mask_index(pos, self.extent, self.band)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_are_exact_and_the_middle_is_one_sample() {
        let profile: Vec<f32> = (0..100).map(|i| i as f32).collect();
        let m = ShadowMask::new(&profile, 8);
        assert_eq!(m.len(), 17); // 8 + 1 + 8
        for i in 0..8 {
            assert_eq!(m.sample(i), profile[i as usize]);
            assert_eq!(m.sample(99 - i), profile[(99 - i) as usize]);
        }
        // any middle row gives the centre sample
        for i in 8..92 {
            assert_eq!(m.sample(i), profile[50]);
        }
    }

    #[test]
    fn a_band_wider_than_the_mask_is_clamped() {
        let profile = vec![1.0f32; 4];
        let m = ShadowMask::new(&profile, 10);
        assert_eq!(m.band, 2);
        assert_eq!(m.len(), 5);
    }

    #[test]
    fn out_of_range_samples_are_zero() {
        let m = ShadowMask::new(&[1.0, 2.0, 3.0, 4.0], 1);
        assert_eq!(m.sample(4), 0.0);
    }

    #[test]
    fn the_index_mapping_is_monotonic() {
        let mut last = 0usize;
        for i in 0..100u32 {
            let idx = mask_index(i, 100, 8);
            assert!(idx >= last);
            assert!(idx < 17);
            last = idx;
        }
    }
}
