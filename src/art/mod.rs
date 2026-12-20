//! Every picture in the game, drawn at start-up into one paletted atlas.
//!
//! Sprites are made for a 640×360 screen: ground tiles are 32×32 (a 32×16
//! diamond with 16 pixels of earth below), a map cell is two by two of
//! them, and the hero stands about 48 pixels tall. Animations are lists of
//! separately drawn frames with their own hold times.

mod creatures;
mod humans;
mod items;
mod world;

use crate::canvas::Canvas;

pub use creatures::{BatArt, BossArt, SlimeArt};
pub use humans::{HeroArt, Walker};
pub use items::{ItemArt, UiArt};
pub use world::{BLOCK_H, FLAME_Y, Ground, TileArt};

/// A frame in the atlas.
pub type Id = u16;

/// The four ways a character can face on screen.
pub const SE: usize = 0;
pub const SW: usize = 1;
pub const NE: usize = 2;
pub const NW: usize = 3;

/// Whether a facing looks right on screen, and towards the viewer.
pub fn facing_parts(f: usize) -> (f32, bool) {
    let side = if f == SE || f == NE { 1.0 } else { -1.0 };
    (side, f < 2)
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Place in the atlas.
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    /// Top-left corner relative to the sprite's anchor (usually its feet).
    pub ox: i16,
    pub oy: i16,
    /// Shines on its own: lighting does not darken it.
    pub glow: bool,
}

/// Frames with how long each is held, in seconds.
#[derive(Clone, Debug, Default)]
pub struct Anim {
    pub frames: Vec<Id>,
    pub holds: Vec<f32>,
}

impl Anim {
    pub fn new(frames: Vec<Id>, holds: Vec<f32>) -> Anim {
        assert_eq!(frames.len(), holds.len());
        Anim { frames, holds }
    }

    pub fn even(frames: Vec<Id>, hold: f32) -> Anim {
        let holds = vec![hold; frames.len()];
        Anim { frames, holds }
    }

    pub fn total(&self) -> f32 {
        self.holds.iter().sum()
    }

    /// The frame at time `t`, looping.
    pub fn at(&self, t: f32) -> Id {
        let total = self.total();
        let mut t = t.rem_euclid(total.max(1e-3));
        for (f, h) in self.frames.iter().zip(&self.holds) {
            if t < *h {
                return *f;
            }
            t -= h;
        }
        *self.frames.last().unwrap()
    }

    /// The frame at time `t`, stopping on the last one.
    pub fn once(&self, t: f32) -> Id {
        if t >= self.total() {
            return *self.frames.last().unwrap();
        }
        self.at(t)
    }

    pub fn first(&self) -> Id {
        self.frames[0]
    }
}

struct Piece {
    canvas: Canvas,
    ax: i32,
    ay: i32,
    glow: bool,
}

/// Collects drawn pictures, then packs them into the atlas.
#[derive(Default)]
pub struct Builder {
    pieces: Vec<Piece>,
}

impl Builder {
    /// Adds a picture whose anchor is at `(ax, ay)` inside it.
    pub fn add(&mut self, canvas: Canvas, ax: i32, ay: i32) -> Id {
        self.push(canvas, ax, ay, false)
    }

    pub fn add_glow(&mut self, canvas: Canvas, ax: i32, ay: i32) -> Id {
        self.push(canvas, ax, ay, true)
    }

    fn push(&mut self, canvas: Canvas, ax: i32, ay: i32, glow: bool) -> Id {
        self.pieces.push(Piece {
            canvas,
            ax,
            ay,
            glow,
        });
        (self.pieces.len() - 1) as Id
    }

    pub fn canvas(&self, id: Id) -> &Canvas {
        &self.pieces[id as usize].canvas
    }

    fn pack(self) -> Sheet {
        const W: usize = 2048;
        // Trim each picture to what it draws.
        let mut trimmed: Vec<(Canvas, i32, i32, bool)> = Vec::new();
        for p in self.pieces {
            let c = &p.canvas;
            let (mut x0, mut y0, mut x1, mut y1) = (c.w, c.h, -1, -1);
            for y in 0..c.h {
                for x in 0..c.w {
                    if c.filled(x, y) {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x);
                        y1 = y1.max(y);
                    }
                }
            }
            if x1 < 0 {
                (x0, y0, x1, y1) = (0, 0, 0, 0);
            }
            let mut t = Canvas::new(x1 - x0 + 1, y1 - y0 + 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if let Some(col) = c.get(x, y) {
                        t.set(x - x0, y - y0, col);
                    }
                }
            }
            trimmed.push((t, x0 - p.ax, y0 - p.ay, p.glow));
        }
        // Shelf packing, tallest first, one pixel apart.
        let mut order: Vec<usize> = (0..trimmed.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(trimmed[i].0.h));
        let mut frames = vec![
            Frame {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                ox: 0,
                oy: 0,
                glow: false
            };
            trimmed.len()
        ];
        let (mut x, mut y, mut shelf) = (0usize, 0usize, 0usize);
        for &i in &order {
            let (c, ox, oy, glow) = &trimmed[i];
            let (w, h) = (c.w as usize, c.h as usize);
            if x + w > W {
                x = 0;
                y += shelf + 1;
                shelf = 0;
            }
            frames[i] = Frame {
                x: x as u16,
                y: y as u16,
                w: w as u16,
                h: h as u16,
                ox: *ox as i16,
                oy: *oy as i16,
                glow: *glow,
            };
            x += w + 1;
            shelf = shelf.max(h);
        }
        let height = (y + shelf + 1).next_power_of_two().max(64);
        assert!(height <= 4096, "sprite atlas is too tall: {height}");
        let mut color = vec![0u8; W * height * 4];
        let mut index = vec![0u8; W * height * 4];
        for (i, (c, ..)) in trimmed.iter().enumerate() {
            let f = frames[i];
            for yy in 0..c.h {
                for xx in 0..c.w {
                    if let Some(col) = c.get(xx, yy) {
                        let o = ((f.y as usize + yy as usize) * W + f.x as usize + xx as usize) * 4;
                        let [r, g, b] = crate::palette::rgb8(col);
                        color[o..o + 4].copy_from_slice(&[r, g, b, 255]);
                        index[o..o + 4].copy_from_slice(&[
                            col,
                            if f.glow { 255 } else { 0 },
                            255,
                            255,
                        ]);
                    }
                }
            }
        }
        Sheet {
            frames,
            w: W,
            h: height,
            color,
            index,
        }
    }
}

/// The packed atlas: palette colours for direct drawing, and palette
/// indices for the lit world: red is the index, green marks glowing pixels,
/// blue is set on every pixel so a draw can turn it into a hit flash.
pub struct Sheet {
    pub frames: Vec<Frame>,
    pub w: usize,
    pub h: usize,
    pub color: Vec<u8>,
    pub index: Vec<u8>,
}

/// All the game's pictures.
pub struct Art {
    pub sheet: Sheet,
    pub hero: HeroArt,
    pub knight: Walker,
    pub sage: [Anim; 2],
    pub slime: SlimeArt,
    pub bat: BatArt,
    pub boss: BossArt,
    pub tiles: TileArt,
    pub items: ItemArt,
    pub ui: UiArt,
}

impl Art {
    pub fn build() -> Art {
        let mut b = Builder::default();
        let hero = humans::hero(&mut b);
        let knight = humans::knight(&mut b);
        let sage = humans::sage(&mut b);
        let slime = creatures::slime(&mut b);
        let bat = creatures::bat(&mut b);
        let boss = creatures::boss(&mut b);
        let tiles = world::tiles(&mut b);
        let items = items::items(&mut b);
        let ui = items::ui(&mut b);
        Art {
            sheet: b.pack(),
            hero,
            knight,
            sage,
            slime,
            bat,
            boss,
            tiles,
            items,
            ui,
        }
    }

    pub fn frame(&self, id: Id) -> Frame {
        self.sheet.frames[id as usize]
    }

    /// One frame as a standalone RGBA picture with its anchor, for tests and
    /// for exporting.
    pub fn picture(&self, id: Id) -> (usize, usize, Vec<u8>) {
        let f = self.frame(id);
        let (w, h) = (f.w as usize, f.h as usize);
        let mut out = vec![0u8; w * h * 4];
        for y in 0..h {
            let src = ((f.y as usize + y) * self.sheet.w + f.x as usize) * 4;
            out[y * w * 4..(y + 1) * w * 4].copy_from_slice(&self.sheet.color[src..src + w * 4]);
        }
        (w, h, out)
    }
}

/// Small deterministic noise for drawing.
pub fn hash(x: i32, y: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ salt.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

pub fn hashf(x: i32, y: i32, salt: u32) -> f32 {
    (hash(x, y, salt) % 10_000) as f32 / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_is_clean_pixel_art() {
        let art = Art::build();
        assert!(crate::pixelize::check(&art.sheet.color, art.sheet.w).is_ok());
        for px in art.sheet.index.chunks(4) {
            assert!(px[3] == 0 || px[3] == 255);
            assert!((px[0] as usize) < crate::palette::COUNT);
        }
    }

    #[test]
    fn hero_is_about_48_pixels_tall() {
        let art = Art::build();
        for f in 0..4 {
            let h = art.frame(art.hero.armed.idle[f].first()).h;
            assert!((44..=52).contains(&h), "facing {f}: {h}");
        }
    }

    #[test]
    fn walks_have_six_to_eight_frames() {
        let art = Art::build();
        for f in 0..4 {
            for a in [
                &art.hero.armed.walk[f],
                &art.hero.plain.walk[f],
                &art.hero.lit.walk[f],
                &art.knight.walk[f],
            ] {
                assert!((6..=8).contains(&a.frames.len()));
            }
        }
    }

    #[test]
    fn the_carried_torch_has_a_flame_in_every_frame() {
        let art = Art::build();
        let h = &art.hero;
        for f in 0..4 {
            let frames = h.lit.idle[f]
                .frames
                .iter()
                .chain(&h.lit.walk[f].frames)
                .chain(&h.lit_attack[f].frames)
                .chain([&h.lit_hurt[f]]);
            for &id in frames {
                let top = h.flame_of(id).expect("torch frame has a flame");
                // Held about shoulder high, beside the body.
                assert!((-44.0..=-24.0).contains(&top.y), "{top}");
            }
            for &id in &h.armed.idle[f].frames {
                assert!(h.flame_of(id).is_none());
            }
        }
    }

    #[test]
    fn ground_tiles_are_32_by_32() {
        let mut b = Builder::default();
        let t = world::tiles(&mut b);
        let c = b.canvas(t.ground.grass[0]);
        assert_eq!((c.w, c.h), (32, 32));
    }

    #[test]
    fn sword_swing_holds_its_end_pose() {
        let art = Art::build();
        let a = &art.hero.attack[SE];
        let longest = a.holds.iter().cloned().fold(0.0, f32::max);
        assert_eq!(a.holds[a.holds.len() - 2], longest);
    }
}
