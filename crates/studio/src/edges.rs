//! A camera's box snapped to the overlay's own edges. The box comes from an LLM's look or a
//! person's drawing, a few pixels off: a sliver of the game shows beside the face. The overlay's
//! edge is where the picture breaks the same way in every frame, so the box moves onto it.

/// Gray frames of one region of the video, row after row, all the same size.
pub struct Region {
    pub width: usize,
    pub height: usize,
    pub frames: Vec<Vec<u8>>,
}

/// An edge is taken only when it stands out this much above the others nearby: a camera with
/// no clear border keeps the box it was given.
const STANDS_OUT: f64 = 2.0;
/// Nor when its break is this faint (0 to 255 between two neighbours, averaged).
const FAINT: f64 = 6.0;
/// Pixels taken off inside the found edge: a soft border line stays out of the crop.
pub const INSET: usize = 2;

impl Region {
    fn at(&self, f: usize, x: usize, y: usize) -> f64 {
        f64::from(self.frames[f][y * self.width + x])
    }

    /// How much the picture breaks between column `c - 1` and `c`, along rows `rows`.
    fn column_break(&self, c: usize, rows: (usize, usize)) -> f64 {
        let mut sum = 0.0;
        let mut n = 0.0;
        for f in 0..self.frames.len() {
            for y in rows.0..rows.1 {
                sum += (self.at(f, c, y) - self.at(f, c - 1, y)).abs();
                n += 1.0;
            }
        }
        if n == 0.0 { 0.0 } else { sum / n }
    }

    fn row_break(&self, r: usize, cols: (usize, usize)) -> f64 {
        let mut sum = 0.0;
        let mut n = 0.0;
        for f in 0..self.frames.len() {
            for x in cols.0..cols.1 {
                sum += (self.at(f, x, r) - self.at(f, x, r - 1)).abs();
                n += 1.0;
            }
        }
        if n == 0.0 { 0.0 } else { sum / n }
    }
}

/// The strongest break among `candidates`, when it clearly stands out.
fn strongest(candidates: impl Iterator<Item = (usize, f64)>) -> Option<usize> {
    let all: Vec<(usize, f64)> = candidates.collect();
    if all.len() < 3 {
        return None;
    }
    let mut values: Vec<f64> = all.iter().map(|(_, v)| *v).collect();
    values.sort_by(f64::total_cmp);
    let median = values[values.len() / 2];
    let (at, best) = all.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (best >= FAINT && best >= STANDS_OUT * median.max(1.0)).then_some(at)
}

/// The box `[x0, y0, x1, y1)` in the region's pixels, each side moved onto the overlay's edge
/// within `reach` pixels when one stands out, then `INSET` inside it. A side with no clear edge
/// stays where it was.
pub fn snap(r: &Region, b: [usize; 4], reach: usize) -> [usize; 4] {
    let [x0, y0, x1, y1] = b;
    if r.frames.is_empty() || x1 <= x0 + 8 || y1 <= y0 + 8 {
        return b;
    }
    // read the breaks along the middle of each side, away from the corners
    let rows = (y0 + (y1 - y0) / 8, y1 - (y1 - y0) / 8);
    let cols = (x0 + (x1 - x0) / 8, x1 - (x1 - x0) / 8);
    let span =
        |c: usize, lo: usize, hi: usize| (c.saturating_sub(reach).max(lo))..=((c + reach).min(hi));
    let left = strongest(span(x0, 1, r.width - 1).map(|c| (c, r.column_break(c, rows))))
        .map_or(x0, |c| c + INSET);
    let right = strongest(span(x1, 1, r.width - 1).map(|c| (c, r.column_break(c, rows))))
        .map_or(x1, |c| c.saturating_sub(INSET));
    let top = strongest(span(y0, 1, r.height - 1).map(|y| (y, r.row_break(y, cols))))
        .map_or(y0, |y| y + INSET);
    let bottom = strongest(span(y1, 1, r.height - 1).map(|y| (y, r.row_break(y, cols))))
        .map_or(y1, |y| y.saturating_sub(INSET));
    if right <= left + 8 || bottom <= top + 8 {
        return b;
    }
    [left, top, right, bottom]
}

#[cfg(test)]
mod tests {
    use super::{INSET, Region, snap};

    /// A picture whose camera, at x 40..140 and y 30..110, changes from frame to frame like a
    /// face would, over a game that changes too.
    fn stream(frames: usize) -> Region {
        let (w, h) = (200, 160);
        let mut out = Vec::new();
        for f in 0..frames {
            let mut px = vec![0u8; w * h];
            for y in 0..h {
                for x in 0..w {
                    let cam = (40..140).contains(&x) && (30..110).contains(&y);
                    px[y * w + x] = if cam {
                        (20 + (x * 3 + y + f * 7) % 30) as u8
                    } else {
                        (150 + (x + y * 2 + f * 11) % 60) as u8
                    };
                }
            }
            out.push(px);
        }
        Region {
            width: w,
            height: h,
            frames: out,
        }
    }

    #[test]
    fn a_box_a_few_pixels_off_lands_on_the_cameras_edges() {
        let r = stream(4);
        assert_eq!(
            snap(&r, [36, 27, 144, 114], 10),
            [40 + INSET, 30 + INSET, 140 - INSET, 110 - INSET]
        );
    }

    #[test]
    fn with_no_edge_to_find_the_box_stays() {
        let flat = Region {
            width: 100,
            height: 100,
            frames: vec![vec![90; 100 * 100]; 3],
        };
        assert_eq!(snap(&flat, [20, 20, 80, 80], 8), [20, 20, 80, 80]);
    }
}
