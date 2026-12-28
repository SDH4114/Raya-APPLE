//! The front window as a picture, for what can't be read in any other way. Small on purpose: models see enough in it, and it
//! stays in memory only.

use anyhow::{Result, bail};
use jpeg_encoder::{ColorType, Encoder};
use raya_core::screen::Rect;

/// More points make the 4B model slower and no surer (docs/benchmarks.md).
pub(crate) const WIDTH: usize = 768;
const QUALITY: u8 = 70;
/// The picture's own mark: so many squares across and down, each as light as it is on average.
const SQUARES: usize = 24;

#[derive(Clone)]
pub struct Picture {
    pub jpeg: Vec<u8>,
    /// Which part of the screen it shows, as the mouse counts.
    pub area: Rect,
    marks: Vec<u8>,
}

impl Picture {
    /// From rows of blue, green, red and one more byte, as all three systems give them. `row`: how many bytes a row takes.
    pub(crate) fn new(pixels: &[u8], width: usize, height: usize, row: usize, area: Rect) -> Result<Self> {
        if width == 0 || height == 0 || row < width * 4 || pixels.len() < row * (height - 1) + width * 4 {
            bail!("The window can't be seen.");
        }
        let (w, h) = if width > WIDTH { (WIDTH, (height * WIDTH / width).max(1)) } else { (width, height) };
        // A very tall one would become no picture at all.
        let (w, h) = if h > WIDTH * 2 { ((w * WIDTH * 2 / h).max(1), WIDTH * 2) } else { (w, h) };
        let small = shrink(pixels, width, height, row, w, h);
        // Without the permission some systems give black instead of an error.
        if small.iter().all(|p| *p == 0) {
            bail!("The window can't be seen.");
        }
        let mut jpeg = Vec::with_capacity(48 << 10);
        Encoder::new(&mut jpeg, QUALITY).encode(&small, w as u16, h as u16, ColorType::Rgb)?;
        Ok(Self { jpeg, area, marks: marks(&small, w, h) })
    }

    /// Whether nothing worth a look differs: a clock or a cursor doesn't count.
    pub fn is_like(&self, other: &Self) -> bool {
        self.marks.len() == other.marks.len() && self.marks.iter().zip(&other.marks).all(|(a, b)| a.abs_diff(*b) <= 5)
    }

    /// Where a point given in thousandths of the picture is on the screen.
    pub fn place(&self, x: u16, y: u16) -> (f64, f64) {
        let part = |n: u16| f64::from(n.min(1000)) / 1000.0;
        (self.area.x + self.area.w * part(x), self.area.y + self.area.h * part(y))
    }
}

/// Raya's own window is in front of the others. What lies under it can't be clicked, so it's shown as plain grey.
#[cfg(any(windows, target_os = "linux", test))]
pub(crate) fn cover(pixels: &mut [u8], row: usize, area: Rect, own: Rect) {
    let from = |own: f64, start: f64, most: f64| (own - start).clamp(0.0, most) as usize;
    let (left, right) = (from(own.x, area.x, area.w), from(own.x + own.w, area.x, area.w));
    for y in from(own.y, area.y, area.h)..from(own.y + own.h, area.y, area.h) {
        if let Some(line) = pixels.get_mut(y * row + left * 4..y * row + right * 4) {
            line.fill(128);
        }
    }
}

/// Each new point is the average of those it stands for: letters stay readable.
fn shrink(pixels: &[u8], width: usize, height: usize, row: usize, w: usize, h: usize) -> Vec<u8> {
    let mut small = Vec::with_capacity(w * h * 3);
    let mut sums = vec![[0u32; 4]; w];
    for y in 0..h {
        sums.fill([0; 4]);
        for line in y * height / h..((y + 1) * height / h).max(y * height / h + 1) {
            let line = &pixels[line * row..][..width * 4];
            for (x, sum) in sums.iter_mut().enumerate() {
                let from = x * width / w;
                for point in line[from * 4..((x + 1) * width / w).max(from + 1) * 4].as_chunks::<4>().0 {
                    *sum = [sum[0] + u32::from(point[2]), sum[1] + u32::from(point[1]), sum[2] + u32::from(point[0]), sum[3] + 1];
                }
            }
        }
        small.extend(sums.iter().flat_map(|[r, g, b, n]| [(r / n) as u8, (g / n) as u8, (b / n) as u8]));
    }
    small
}

fn marks(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut sums = vec![(0u32, 0u32); SQUARES * SQUARES];
    for (at, point) in rgb.as_chunks::<3>().0.iter().enumerate() {
        let sum = &mut sums[at / w * SQUARES / h * SQUARES + at % w * SQUARES / w];
        *sum = (sum.0 + (u32::from(point[0]) * 3 + u32::from(point[1]) * 6 + u32::from(point[2])) / 10, sum.1 + 1);
    }
    sums.iter().map(|(sum, n)| (sum / (*n).max(1)) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 100.0, y: 50.0, w: 800.0, h: 400.0 };

    /// White, with a dark square somewhere. Rows are longer than they need to be, as they come from the system.
    fn window(at: (usize, usize)) -> Picture {
        let (w, h, row) = (1600, 800, 1600 * 4 + 64);
        let mut pixels = vec![255; row * h];
        for y in at.1..at.1 + 100 {
            pixels[y * row + at.0 * 4..][..400].fill(20);
        }
        Picture::new(&pixels, w, h, row, AREA).unwrap()
    }

    #[test]
    fn small_and_still_the_same_place() {
        let picture = window((0, 0));
        assert!(picture.jpeg.starts_with(&[0xff, 0xd8]) && picture.jpeg.len() < 30_000, "{}", picture.jpeg.len());
        assert_eq!(
            (picture.place(0, 0), picture.place(500, 500), picture.place(1000, 2000)),
            ((100.0, 50.0), (500.0, 250.0), (900.0, 450.0))
        );
    }

    #[test]
    fn what_counts_as_a_change() {
        assert!(window((300, 300)).is_like(&window((300, 300))));
        assert!(!window((300, 300)).is_like(&window((700, 300))));
    }

    #[test]
    fn nothing_to_see() {
        assert!(Picture::new(&[0; 400], 10, 10, 40, AREA).is_err(), "black");
        assert!(Picture::new(&[1; 399], 10, 10, 40, AREA).is_err() && Picture::new(&[], 0, 0, 0, AREA).is_err());
        assert!(Picture::new(&[9; 400], 10, 10, 40, AREA).is_ok(), "smaller than need be");
    }

    #[test]
    fn her_own_window_is_left_out() {
        let mut pixels = vec![9; 10 * 10 * 4];
        let area = Rect { x: 100.0, y: 100.0, w: 10.0, h: 10.0 };
        cover(&mut pixels, 40, area, Rect { x: 107.0, y: 95.0, w: 50.0, h: 7.0 });
        assert_eq!(pixels.iter().filter(|p| **p == 128).count(), 3 * 2 * 4);
        assert!(pixels[28] == 128 && pixels[27] == 9);
        cover(&mut pixels, 40, area, Rect { x: 500.0, y: 500.0, w: 5.0, h: 5.0 });
        assert_eq!(pixels.iter().filter(|p| **p == 128).count(), 24, "elsewhere");
    }

    #[test]
    fn colours_stay() {
        // One blue point, as the systems write it.
        assert_eq!(shrink(&[200, 100, 50, 255], 1, 1, 4, 1, 1), [50, 100, 200]);
        assert_eq!(shrink(&[0, 0, 0, 0, 200, 100, 50, 0], 2, 1, 8, 1, 1), [25, 50, 100]);
    }
}
