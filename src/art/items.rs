//! Pickups, thorns and the interface's own pictures. The small ones are
//! drawn pixel by pixel from maps in this file.

use super::{Anim, Builder, Id};
use crate::canvas::Canvas;
use crate::palette::{ramp, *};
use macroquad::math::{vec2, vec3};
use std::f32::consts::TAU;

pub struct ItemArt {
    pub heart: Anim,
    pub gem: Anim,
    pub big_gem: Anim,
    pub key: Anim,
    pub container: Anim,
    pub thornheart: Anim,
    /// A thorn flying in each of eight screen directions, starting right
    /// and turning clockwise.
    pub thorn: [Id; 8],
    /// Hit spark: four frames, each smaller and darker.
    pub spark: Anim,
}

pub struct UiArt {
    pub heart_full: Id,
    pub heart_half: Id,
    pub heart_empty: Id,
    pub gem: Id,
    pub key: Id,
    pub cursor: Id,
    pub more: Id,
    pub stick_base: Id,
    pub stick_knob: Id,
    pub button: Id,
    pub button_down: Id,
    pub pause: Id,
}

/// Draws a picture from rows of characters, each standing for a colour.
fn bitmap(rows: &[&str], key: &[(char, u8)]) -> Canvas {
    let h = rows.len() as i32;
    let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0) as i32;
    let mut c = Canvas::new(w, h);
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if let Some(&(_, col)) = key.iter().find(|(k, _)| *k == ch) {
                c.set(x as i32, y as i32, col);
            }
        }
    }
    c
}

const HEART: &[&str] = &[
    ".oo...oo.",
    "orrr.rwro",
    "orrrrrrwo",
    "orrrrrrro",
    "odrrrrrro",
    ".odrrrro.",
    "..odrro..",
    "...odo...",
    "....o....",
];

fn heart_icon(fill: u8, half: bool) -> Canvas {
    let mut c = bitmap(
        HEART,
        &[
            ('o', INK),
            ('r', fill),
            ('w', if fill == RED { PINK } else { fill }),
            ('d', if fill == RED { CRIMSON } else { fill }),
        ],
    );
    if half {
        for y in 0..c.h {
            for x in 5..c.w {
                if c.get(x, y).is_some_and(|p| p != INK) {
                    c.set(x, y, NIGHT);
                }
            }
        }
    }
    c
}

fn gem_frame(big: bool, frame: i32) -> Canvas {
    let s = if big { 1.5 } else { 1.0 };
    let mut c = Canvas::new(24, 28);
    let (cx, cy) = (12.0, 13.0);
    let (w, h) = (5.0 * s, 8.0 * s);
    // Four facets, lit from the top left.
    let top = vec2(cx, cy - h);
    let bottom = vec2(cx, cy + h);
    let left = vec2(cx - w, cy);
    let right = vec2(cx + w, cy);
    let mid = vec2(cx, cy);
    let gem: &[u8] = if big {
        &[NAVY, BLUE, CYAN, WHITE]
    } else {
        ramp::GEM
    };
    c.poly(&[top, mid, left], gem, vec3(-1.0, -1.0, 0.8), 0.0);
    c.poly(&[top, right, mid], gem, vec3(0.5, -1.0, 0.8), 0.0);
    c.poly(&[left, mid, bottom], gem, vec3(-0.5, 1.0, 0.8), 0.0);
    c.poly(&[mid, right, bottom], gem, vec3(1.0, 1.0, 0.6), 0.0);
    c.finish();
    // A glint that runs down the left edge.
    let t = frame as f32 / 4.0;
    let g = top + (left - top) * t;
    if frame < 3 {
        c.set(g.x as i32 + 1, g.y as i32 + 1, WHITE);
        c.set(g.x as i32 + 2, g.y as i32 + 1, WHITE);
    }
    c
}

fn key_pic() -> Canvas {
    bitmap(
        &[
            ".ooo.......",
            "oyyyo......",
            "oy.wyooooo.",
            "oy..yyyyyyo",
            "oyyyoooyoyo",
            ".ooo...o.o.",
        ],
        &[('o', INK), ('y', AMBER), ('w', YELLOW)],
    )
}

const BIG_HEART: &[&str] = &[
    "..oooo...oooo..",
    ".orrrro.orrwro.",
    "orrwwrrorrrrwro",
    "orwwrrrrrrrrrro",
    "orrrrrrrrrrrrro",
    "orrrrrrrrrrrrro",
    "odrrrrrrrrrrrro",
    ".odrrrrrrrrrro.",
    "..odrrrrrrrro..",
    "...oddrrrrro...",
    "....oddrrro....",
    ".....oddro.....",
    "......odo......",
    ".......o.......",
];

fn container_frame(frame: i32) -> Canvas {
    let mut c = Canvas::new(28, 26);
    let heart = bitmap(
        BIG_HEART,
        &[('o', INK), ('r', RED), ('w', PINK), ('d', CRIMSON)],
    );
    c.stamp(&heart, 6, 6);
    // A gold rim marks it as a container.
    for y in 0..heart.h {
        for x in 0..heart.w {
            if heart.get(x, y) == Some(INK) && y < 3 {
                c.set(x + 6, y + 6, AMBER);
            }
        }
    }
    let sparkle = [(3, 3), (24, 6), (21, 22)][frame as usize % 3];
    c.set(sparkle.0, sparkle.1, WHITE);
    c.set(sparkle.0 - 1, sparkle.1, YELLOW);
    c.set(sparkle.0 + 1, sparkle.1, YELLOW);
    c.set(sparkle.0, sparkle.1 - 1, YELLOW);
    c.set(sparkle.0, sparkle.1 + 1, YELLOW);
    c
}

fn thornheart_frame(frame: i32) -> Canvas {
    let mut c = Canvas::new(40, 40);
    let (cx, cy) = (20.0, 20.0);
    let r = [9.0, 10.0, 9.0][frame as usize % 3];
    // Briars curling round the heart.
    for k in 0..6 {
        let a = k as f32 / 6.0 * TAU + frame as f32 * 0.1;
        let p = vec2(cx + a.cos() * (r + 5.0), cy + a.sin() * (r + 5.0));
        let q = vec2(
            cx + (a + 0.7).cos() * (r + 3.0),
            cy + (a + 0.7).sin() * (r + 3.0),
        );
        c.limb(p, q, 1.3, &[DEEP, PINE, GREEN], 0.0, false);
        c.set(p.x as i32, p.y as i32 - 1, CREAM);
    }
    c.blob(
        vec2(cx, cy),
        vec2(r * 0.8, r),
        &[CRIMSON, HOT, RED, FLAME, YELLOW],
        0.3,
        false,
    );
    c.finish();
    c
}

fn thorn(dir: usize) -> Canvas {
    let mut c = Canvas::new(24, 24);
    let a = dir as f32 / 8.0 * TAU;
    let d = vec2(a.cos(), a.sin() * 0.7);
    let centre = vec2(12.0, 12.0);
    let tip = centre + d * 8.0;
    let tail = centre - d * 7.0;
    let side = vec2(-d.y, d.x) * 2.5;
    c.poly(
        &[tail + side, tip, tail - side],
        &[DEEP, PINE, GREEN, LEAF],
        vec3(-0.5, -0.8, 1.0),
        0.0,
    );
    c.line(centre, tip, CREAM);
    c.finish();
    c
}

fn spark(frame: i32) -> Canvas {
    let mut c = Canvas::new(16, 16);
    let len = [6, 5, 3, 2][frame as usize % 4];
    let cols = [WHITE, YELLOW, AMBER, FLAME];
    let col = cols[frame as usize % 4];
    for k in 0..len {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            c.set(8 + dx * k, 8 + dy * k, if k == 0 { WHITE } else { col });
        }
        if k < len / 2 {
            for (dx, dy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                c.set(8 + dx * k, 8 + dy * k, col);
            }
        }
    }
    c
}

pub fn items(b: &mut Builder) -> ItemArt {
    let small = |b: &mut Builder, c: Canvas| {
        let (w, h) = (c.w, c.h);
        b.add(c, w / 2, h)
    };
    let heart = {
        let mut a = heart_icon(RED, false);
        a.outline(INK);
        let mut glint = a.clone();
        glint.set(6, 1, WHITE);
        let f = vec![small(b, a), small(b, glint)];
        Anim::new(f, vec![0.8, 0.2])
    };
    let gem = Anim::even(
        (0..4).map(|f| b.add(gem_frame(false, f), 12, 22)).collect(),
        0.15,
    );
    let big_gem = Anim::even(
        (0..4).map(|f| b.add(gem_frame(true, f), 12, 26)).collect(),
        0.15,
    );
    let key = Anim::even(vec![small(b, key_pic())], 1.0);
    let container = Anim::even((0..3).map(|f| small(b, container_frame(f))).collect(), 0.2);
    let thornheart = Anim::new(
        (0..3)
            .map(|f| b.add_glow(thornheart_frame(f), 20, 32))
            .collect(),
        vec![0.3, 0.15, 0.3],
    );
    let thorn = std::array::from_fn(|d| b.add(thorn(d), 12, 12));
    let spark = Anim::new(
        (0..4).map(|f| b.add_glow(spark(f), 8, 8)).collect(),
        vec![0.04, 0.05, 0.05, 0.06],
    );
    ItemArt {
        heart,
        gem,
        big_gem,
        key,
        container,
        thornheart,
        thorn,
        spark,
    }
}

fn ring(r: f32, thick: f32, col: u8, fill: Option<u8>) -> Canvas {
    let size = (r * 2.0 + 4.0) as i32;
    let mut c = Canvas::new(size, size);
    let centre = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let d = vec2(x as f32 + 0.5 - centre, y as f32 + 0.5 - centre).length();
            if d <= r && d > r - thick {
                c.set(x, y, col);
            } else if d <= r - thick
                && let Some(f) = fill
            {
                c.set(x, y, f);
            }
        }
    }
    c.outline(INK);
    c
}

pub fn ui(b: &mut Builder) -> UiArt {
    let tl = |b: &mut Builder, c: Canvas| b.add(c, 0, 0);
    let mid = |b: &mut Builder, c: Canvas| {
        let (w, h) = (c.w, c.h);
        b.add(c, w / 2, h / 2)
    };
    let gem = {
        bitmap(
            &[
                "..o..", ".owlo", "owllo", "olllo", "oldlo", ".odo.", "..o..",
            ],
            &[('o', INK), ('w', YELLOW), ('l', LEAF), ('d', PINE)],
        )
    };
    let cursor = bitmap(
        &[
            "o....", "oyo..", "oyyo.", "oyyyo", "oyyo.", "oyo..", "o....",
        ],
        &[('o', INK), ('y', YELLOW)],
    );
    let more = bitmap(
        &["ooooooo", "owwwwwo", ".owwwo.", "..owo..", "...o..."],
        &[('o', INK), ('w', CREAM)],
    );
    let pause = {
        let mut c = ring(12.0, 2.0, MIST, None);
        c.rect(10, 9, 3, 10, MIST);
        c.rect(15, 9, 3, 10, MIST);
        c.outline(INK);
        c
    };
    UiArt {
        heart_full: tl(b, heart_icon(RED, false)),
        heart_half: tl(b, heart_icon(RED, true)),
        heart_empty: tl(b, heart_icon(NIGHT, false)),
        gem: tl(b, gem),
        key: tl(b, key_pic()),
        cursor: tl(b, cursor),
        more: tl(b, more),
        stick_base: mid(b, ring(34.0, 2.0, STEEL, None)),
        stick_knob: mid(b, ring(14.0, 2.0, MIST, Some(SLATE))),
        button: mid(b, ring(28.0, 2.0, STEEL, None)),
        button_down: mid(b, ring(28.0, 3.0, MIST, Some(DUSK))),
        pause: mid(b, pause),
    }
}
