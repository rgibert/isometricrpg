//! Writes the sprite atlas and a line-up of the characters at game size.
//!
//! `cargo run --example art_sheet -- <out dir> [scale]` writes `atlas.png`,
//! `lineup.png` (1×, as the game draws them) and `lineup-<scale>x.png`
//! (each pixel a whole-number block, for looking at closely), plus
//! `frames-<scale>x.png` and `torch-<scale>x.png` for checking animations.

use std::fs::File;
use std::io::BufWriter;
use thornvale::art::{self, Art, Id};
use thornvale::palette;

fn write_png(path: &str, w: usize, h: usize, rgba: &[u8]) {
    let file = BufWriter::new(File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut wr| wr.write_image_data(rgba))
        .expect("write png");
}

struct Strip {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Strip {
    fn new(w: usize, h: usize) -> Strip {
        let mut px = Vec::with_capacity(w * h * 4);
        let [r, g, b] = palette::rgb8(palette::DUSK);
        for _ in 0..w * h {
            px.extend_from_slice(&[r, g, b, 255]);
        }
        Strip { w, h, px }
    }

    /// Draws a frame with its anchor at `(x, y)`.
    fn put(&mut self, art: &Art, id: Id, x: i32, y: i32) {
        let f = art.frame(id);
        let (w, h, rgba) = art.picture(id);
        for yy in 0..h {
            for xx in 0..w {
                let s = (yy * w + xx) * 4;
                if rgba[s + 3] == 0 {
                    continue;
                }
                let (dx, dy) = (x + f.ox as i32 + xx as i32, y + f.oy as i32 + yy as i32);
                if dx < 0 || dy < 0 || dx as usize >= self.w || dy as usize >= self.h {
                    continue;
                }
                let d = (dy as usize * self.w + dx as usize) * 4;
                self.px[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
            }
        }
    }

    fn scaled(&self, k: usize) -> Vec<u8> {
        let mut out = vec![0u8; self.w * k * self.h * k * 4];
        for y in 0..self.h * k {
            for x in 0..self.w * k {
                let s = ((y / k) * self.w + x / k) * 4;
                let d = (y * self.w * k + x) * 4;
                out[d..d + 4].copy_from_slice(&self.px[s..s + 4]);
            }
        }
        out
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| ".".into());
    let scale: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(3);
    let art = Art::build();
    write_png(
        &format!("{out}/atlas.png"),
        art.sheet.w,
        art.sheet.h,
        &art.sheet.color,
    );

    // The cast side by side, feet on one line, at game size.
    let mut s = Strip::new(640, 180);
    let ground = 150;
    let mut x = 28;
    for f in [art::SE, art::SW, art::NE, art::NW] {
        s.put(&art, art.hero.armed.idle[f].first(), x, ground);
        x += 40;
    }
    x += 6;
    s.put(&art, art.sage[0].first(), x, ground);
    x += 46;
    for f in [art::SE, art::NW] {
        s.put(&art, art.knight.idle[f].first(), x, ground);
        x += 44;
    }
    s.put(&art, art.slime.idle[0].first(), x, ground);
    x += 36;
    s.put(&art, art.bat.fly[1].frames[1], x + 6, ground - 34);
    x += 56;
    s.put(&art, art.boss.walk[1].first(), x + 60, ground);
    if let Some(g) = art.boss.glow_of(art.boss.walk[1].first()) {
        s.put(&art, g, x + 60, ground);
    }
    write_png(&format!("{out}/lineup.png"), s.w, s.h, &s.px);
    write_png(
        &format!("{out}/lineup-{scale}x.png"),
        s.w * scale,
        s.h * scale,
        &s.scaled(scale),
    );

    // The hero carrying a torch: four facings, a walk and a swing.
    let mut t = Strip::new(640, 230);
    let hero = &art.hero;
    let with_flame = |t: &mut Strip, id: Id, x: i32, y: i32| {
        t.put(&art, id, x, y);
        if let Some(top) = hero.flame_of(id) {
            let flame = hero.flame.frames[(x as usize / 40) % hero.flame.frames.len()];
            t.put(&art, flame, x + top.x as i32, y + top.y as i32 + 1);
        }
    };
    for (i, f) in [art::SE, art::SW, art::NE, art::NW].into_iter().enumerate() {
        with_flame(&mut t, hero.lit.idle[f].first(), 30 + i as i32 * 44, 64);
    }
    for (i, &id) in hero.lit.walk[art::SE].frames.iter().enumerate() {
        with_flame(&mut t, id, 30 + i as i32 * 44, 138);
    }
    for (i, &id) in hero.lit_attack[art::SW].frames.iter().enumerate() {
        with_flame(&mut t, id, 30 + i as i32 * 64, 214);
    }
    write_png(
        &format!("{out}/torch-{scale}x.png"),
        t.w * scale,
        t.h * scale,
        &t.scaled(scale),
    );

    // Every hero animation, one row each, for checking frames.
    let mut a = Strip::new(640, 420);
    let rows: Vec<&art::Anim> = vec![
        &art.hero.armed.idle[art::SE],
        &art.hero.armed.walk[art::SE],
        &art.hero.armed.walk[art::NW],
        &art.hero.attack[art::SE],
        &art.hero.attack[art::NE],
        &art.knight.walk[art::SW],
    ];
    for (r, anim) in rows.iter().enumerate() {
        for (i, &id) in anim.frames.iter().enumerate() {
            a.put(&art, id, 40 + i as i32 * 70, 70 + r as i32 * 68);
        }
    }
    write_png(
        &format!("{out}/frames-{scale}x.png"),
        a.w * scale,
        a.h * scale,
        &a.scaled(scale),
    );
}
