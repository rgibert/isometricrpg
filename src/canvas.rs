//! A small paletted canvas that sprites are drawn into one pixel at a time.
//!
//! Every sprite in the game follows one style, set here so no picture can
//! drift from it:
//!
//! > Chunky 16-bit pixel art in the ENDESGA 32 palette, lit from the top
//! > left, with hard-edged bands of 3 to 5 shades per material, shadows
//! > leaning green-teal and highlights leaning yellow, a one-pixel near-black
//! > outline, no anti-aliasing, no transparency and no text.
//!
//! Shapes are shaded by their surface direction against [`LIGHT`], picked
//! from a material ramp in a few hard bands, and finished with an outline.
//! Each frame of an animation is drawn afresh from its pose: nothing is made
//! by rotating, scaling or stretching an existing picture.

use crate::palette::{self, INK};
use macroquad::math::{Vec2, Vec3, vec2, vec3};

/// Where the light comes from: up and to the left, towards the viewer.
pub const LIGHT: Vec3 = Vec3::new(-0.55, -0.7, 0.45);

/// A paletted picture. `0` is see-through; otherwise colour `n - 1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
    /// Drawing size in percent around `pivot`. The shape tools (lines,
    /// blobs, limbs, polygons) place and size what they draw by it, so one
    /// set of measurements can be drawn smaller; each frame is still drawn
    /// afresh, and outlines and pixel details stay one pixel.
    pub size: u16,
    pub pivot: (i32, i32),
}

fn light() -> Vec3 {
    LIGHT.normalize()
}

/// Picks a ramp colour for how much a surface faces the light, in hard
/// bands. The lightest colour is kept for highlights.
pub fn shade(ramp: &[u8], facing: f32, bias: f32) -> u8 {
    let n = ramp.len() as f32;
    // -1..1 → 0..1, nudged so most of a lit shape sits in the middle tones.
    let t = ((facing + bias) * 0.5 + 0.5).clamp(0.0, 0.999);
    let top = if facing + bias > 0.92 { n } else { n - 1.0 };
    let i = (t * top) as usize;
    ramp[i.min(ramp.len() - 1)]
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas {
            w,
            h,
            px: vec![0; (w * h) as usize],
            size: 100,
            pivot: (0, 0),
        }
    }

    /// A blank canvas whose shapes are drawn at `size` percent around
    /// `pivot` (the character's feet).
    pub fn sized(w: i32, h: i32, size: u16, pivot: (i32, i32)) -> Canvas {
        Canvas {
            size,
            pivot,
            ..Canvas::new(w, h)
        }
    }

    /// A blank canvas drawn at the same size as this one.
    pub fn blank_like(&self) -> Canvas {
        Canvas::sized(self.w, self.h, self.size, self.pivot)
    }

    fn k(&self) -> f32 {
        self.size as f32 / 100.0
    }

    /// Where a point in the drawing's own measurements lands on the canvas.
    pub fn at(&self, v: Vec2) -> Vec2 {
        let p = vec2(self.pivot.0 as f32, self.pivot.1 as f32);
        p + (v - p) * self.k()
    }

    /// [`Canvas::at`], rounded down to a pixel.
    pub fn px_at(&self, v: Vec2) -> (i32, i32) {
        let v = self.at(v);
        (v.x.floor() as i32, v.y.floor() as i32)
    }

    /// A length in the drawing's own measurements, on the canvas; never
    /// thinner than a pixel.
    pub fn len(&self, r: f32) -> f32 {
        (r * self.k()).max(1.0)
    }

    pub fn get(&self, x: i32, y: i32) -> Option<u8> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        match self.px[(y * self.w + x) as usize] {
            0 => None,
            c => Some(c - 1),
        }
    }

    pub fn set(&mut self, x: i32, y: i32, c: u8) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        self.px[(y * self.w + x) as usize] = c + 1;
    }

    pub fn clear_px(&mut self, x: i32, y: i32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        self.px[(y * self.w + x) as usize] = 0;
    }

    pub fn filled(&self, x: i32, y: i32) -> bool {
        self.get(x, y).is_some()
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }

    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, c: u8) {
        for x in x0.min(x1)..=x0.max(x1) {
            self.set(x, y, c);
        }
    }

    /// A one-pixel line.
    pub fn line(&mut self, a: Vec2, b: Vec2, c: u8) {
        let (a, b) = (self.at(a), self.at(b));
        let (mut x0, mut y0) = (a.x.round() as i32, a.y.round() as i32);
        let (x1, y1) = (b.x.round() as i32, b.y.round() as i32);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.set(x0, y0, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// A rounded body: an ellipse shaded as if it bulged towards the viewer.
    /// `rim` draws its edge in the ramp's darkest colour, to part it from
    /// what it overlaps.
    pub fn blob(&mut self, c: Vec2, r: Vec2, ramp: &[u8], bias: f32, rim: bool) {
        let l = light();
        let (c, r) = (self.at(c), vec2(self.len(r.x), self.len(r.y)));
        let (x0, x1) = ((c.x - r.x).floor() as i32, (c.x + r.x).ceil() as i32);
        let (y0, y1) = ((c.y - r.y).floor() as i32, (c.y + r.y).ceil() as i32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - c.x) / r.x;
                let dy = (y as f32 + 0.5 - c.y) / r.y;
                let d2 = dx * dx + dy * dy;
                if d2 > 1.0 {
                    continue;
                }
                let n = vec3(dx, dy, (1.0 - d2).max(0.0).sqrt());
                let edge = {
                    let ex = (x as f32 + 0.5 - c.x).abs() + 1.0;
                    let ey = (y as f32 + 0.5 - c.y).abs() + 1.0;
                    let ox = ex / r.x;
                    let oy = ey / r.y;
                    ox * ox + dy * dy > 1.0 || dx * dx + oy * oy > 1.0
                };
                let col = if rim && edge {
                    ramp[0]
                } else {
                    shade(ramp, n.dot(l), bias)
                };
                self.set(x, y, col);
            }
        }
    }

    /// A limb or rod: a capsule from `a` to `b`, shaded like a cylinder.
    pub fn limb(&mut self, a: Vec2, b: Vec2, r: f32, ramp: &[u8], bias: f32, rim: bool) {
        let l = light();
        let (a, b, r) = (self.at(a), self.at(b), self.len(r));
        let lo = a.min(b) - Vec2::splat(r + 1.0);
        let hi = a.max(b) + Vec2::splat(r + 1.0);
        let ab = b - a;
        let len2 = ab.length_squared().max(1e-4);
        for y in lo.y.floor() as i32..=hi.y.ceil() as i32 {
            for x in lo.x.floor() as i32..=hi.x.ceil() as i32 {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
                let q = a + ab * t;
                let d = p - q;
                let dist = d.length();
                if dist > r {
                    continue;
                }
                let k = d / r;
                let n = vec3(k.x, k.y, (1.0 - k.length_squared()).max(0.0).sqrt());
                let col = if rim && dist > r - 1.0 && r >= 2.0 {
                    ramp[0]
                } else {
                    shade(ramp, n.dot(l), bias)
                };
                self.set(x, y, col);
            }
        }
    }

    /// A flat polygon facing `normal`, filled by scanline.
    pub fn poly(&mut self, pts: &[Vec2], ramp: &[u8], normal: Vec3, bias: f32) {
        let col = shade(ramp, normal.normalize().dot(light()), bias);
        self.poly_fill(pts, col);
    }

    pub fn poly_fill(&mut self, pts: &[Vec2], col: u8) {
        if pts.len() < 3 {
            return;
        }
        let pts: Vec<Vec2> = pts.iter().map(|&p| self.at(p)).collect();
        let y0 = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min).floor() as i32;
        let y1 = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max).ceil() as i32;
        for y in y0..=y1 {
            let fy = y as f32 + 0.5;
            let mut xs = Vec::new();
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.y <= fy && b.y > fy) || (b.y <= fy && a.y > fy) {
                    xs.push(a.x + (fy - a.y) / (b.y - a.y) * (b.x - a.x));
                }
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.chunks(2) {
                if let [l, r] = pair {
                    for x in (l - 0.5).ceil() as i32..=(r - 0.5).floor() as i32 {
                        self.set(x, y, col);
                    }
                }
            }
        }
    }

    /// Draws a one-pixel outline around everything drawn so far.
    pub fn outline(&mut self, c: u8) {
        let src = self.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                if src.filled(x, y) {
                    continue;
                }
                let n = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                if n.iter().any(|(dx, dy)| src.filled(x + dx, y + dy)) {
                    self.set(x, y, c);
                }
            }
        }
    }

    /// The standard finish: a near-black outline.
    pub fn finish(&mut self) {
        self.outline(INK);
    }

    /// Copies another canvas on top at an offset; see-through pixels skip.
    pub fn stamp(&mut self, other: &Canvas, ox: i32, oy: i32) {
        for y in 0..other.h {
            for x in 0..other.w {
                if let Some(c) = other.get(x, y) {
                    self.set(x + ox, y + oy, c);
                }
            }
        }
    }

    /// Every drawn pixel in one colour, for hit flashes and silhouettes.
    pub fn solid(&self, c: u8) -> Canvas {
        let mut out = self.clone();
        for p in &mut out.px {
            if *p != 0 {
                *p = c + 1;
            }
        }
        out
    }

    /// Only the edge of the shape, in one colour.
    pub fn edge(&self, c: u8) -> Canvas {
        let mut out = Canvas::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                if !self.filled(x, y) {
                    continue;
                }
                let n = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                if n.iter().any(|(dx, dy)| !self.filled(x + dx, y + dy)) {
                    out.set(x, y, c);
                }
            }
        }
        out
    }

    /// Every colour moved `steps` along the ramps.
    pub fn stepped(&self, steps: i32) -> Canvas {
        let mut out = self.clone();
        for p in &mut out.px {
            if *p != 0 {
                *p = palette::step(*p - 1, steps) + 1;
            }
        }
        out
    }

    /// RGBA bytes: palette colours, fully opaque or fully clear.
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for &p in &self.px {
            if p == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let [r, g, b] = palette::rgb8(p - 1);
                out.extend_from_slice(&[r, g, b, 255]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ramp;

    #[test]
    fn lit_side_is_top_left() {
        let mut c = Canvas::new(21, 21);
        c.blob(vec2(10.5, 10.5), vec2(9.0, 9.0), ramp::STONE, 0.0, false);
        let tl = c.get(5, 5).unwrap();
        let br = c.get(15, 15).unwrap();
        let pos = |i: u8| ramp::STONE.iter().position(|&x| x == i).unwrap();
        assert!(pos(tl) > pos(br));
    }

    #[test]
    fn outline_surrounds_shape() {
        let mut c = Canvas::new(5, 5);
        c.set(2, 2, 3);
        c.finish();
        assert_eq!(c.get(1, 2), Some(INK));
        assert_eq!(c.get(2, 1), Some(INK));
        assert_eq!(c.get(1, 1), None);
    }

    #[test]
    fn pixels_are_opaque_or_clear() {
        let mut c = Canvas::new(8, 8);
        c.limb(vec2(1.0, 1.0), vec2(6.0, 6.0), 2.0, ramp::WOOD, 0.0, true);
        for px in c.rgba().chunks(4) {
            assert!(px[3] == 0 || px[3] == 255);
        }
    }
}
