//! Turns any picture into real pixel art for the game: snaps it to a grid
//! with one colour per cell, reduces it to the palette, and leaves only
//! fully opaque or fully clear pixels.
//!
//! The game's own sprites are drawn in palette colours to begin with; this
//! is the gate for pictures from anywhere else (an image generator, a paint
//! program, a scan), and [`check`] is the test every picture must pass.

use crate::canvas::Canvas;
use crate::palette;
use std::collections::HashMap;

/// Shrinks an RGBA picture `w`×`h` to `out_w`×`out_h` cells. Each cell
/// takes the palette colour most of its opaque pixels are nearest to, or
/// stays clear if fewer than half its pixels are opaque.
pub fn pixelize(rgba: &[u8], w: usize, h: usize, out_w: usize, out_h: usize) -> Canvas {
    assert_eq!(rgba.len(), w * h * 4, "picture size does not match");
    let mut out = Canvas::new(out_w as i32, out_h as i32);
    let mut cache: HashMap<[u8; 3], u8> = HashMap::new();
    for cy in 0..out_h {
        for cx in 0..out_w {
            let (x0, x1) = (
                cx * w / out_w,
                ((cx + 1) * w / out_w).max(cx * w / out_w + 1),
            );
            let (y0, y1) = (
                cy * h / out_h,
                ((cy + 1) * h / out_h).max(cy * h / out_h + 1),
            );
            let mut votes = [0u32; palette::COUNT];
            let mut total = 0;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    total += 1;
                    let i = (y * w + x) * 4;
                    if rgba[i + 3] < 128 {
                        continue;
                    }
                    let rgb = [rgba[i], rgba[i + 1], rgba[i + 2]];
                    let idx = *cache.entry(rgb).or_insert_with(|| palette::nearest(rgb));
                    votes[idx as usize] += 1;
                }
            }
            let opaque: u32 = votes.iter().sum();
            if opaque * 2 < total {
                continue;
            }
            let best = (0..palette::COUNT).max_by_key(|&i| votes[i]).unwrap_or(0);
            out.set(cx as i32, cy as i32, best as u8);
        }
    }
    out
}

/// Why a picture is not ready for the game.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    SeeThrough { x: usize, y: usize },
    OffPalette { x: usize, y: usize },
}

/// Checks that every pixel is fully opaque or fully clear, and every opaque
/// pixel is a palette colour.
pub fn check(rgba: &[u8], w: usize) -> Result<(), Problem> {
    for (i, px) in rgba.chunks(4).enumerate() {
        let (x, y) = (i % w, i / w);
        match px[3] {
            0 => {}
            255 => {
                let rgb = [px[0], px[1], px[2]];
                if palette::rgb8(palette::nearest(rgb)) != rgb {
                    return Err(Problem::OffPalette { x, y });
                }
            }
            _ => return Err(Problem::SeeThrough { x, y }),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_picture_becomes_hard_palette_pixels() {
        // A 40x40 gradient with a soft-edged alpha disc.
        let (w, h) = (40, 40);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let d = (((x as f32 - 20.0).powi(2) + (y as f32 - 20.0).powi(2)).sqrt() / 20.0)
                    .min(1.0);
                rgba.extend_from_slice(&[
                    (x * 6) as u8,
                    (y * 6) as u8,
                    90,
                    ((1.0 - d) * 400.0).min(255.0) as u8,
                ]);
            }
        }
        assert!(check(&rgba, w).is_err());
        let c = pixelize(&rgba, w, h, 10, 10);
        assert_eq!((c.w, c.h), (10, 10));
        assert!(check(&c.rgba(), 10).is_ok());
        assert!(c.filled(5, 5));
        assert!(!c.filled(0, 0));
    }
}
