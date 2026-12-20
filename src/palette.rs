//! The game's one palette: ENDESGA 32 by Endesga, from Lospec
//! (<https://lospec.com/palette-list/endesga-32>). Every pixel on screen is
//! one of these 32 colours: sprites are drawn with them, lighting and fades
//! move between them along hand-made ramps, and the final picture is looked
//! up in a table of them rather than mixed.
//!
//! Each material uses a ramp of four to six colours from dark to light. The
//! ramps shift hue as they go: shadows lean green-teal and highlights lean
//! yellow, rather than one colour made darker and lighter.

use macroquad::color::Color;

/// The palette, as `0xRRGGBB`.
pub const COLORS: [u32; 32] = [
    0xbe4a2f, 0xd77643, 0xead4aa, 0xe4a672, 0xb86f50, 0x733e39, 0x3e2731, 0xa22633, 0xe43b44,
    0xf77622, 0xfeae34, 0xfee761, 0x63c74d, 0x3e8948, 0x265c42, 0x193c3e, 0x124e89, 0x0099db,
    0x2ce8f5, 0xffffff, 0xc0cbdc, 0x8b9bb4, 0x5a6988, 0x3a4466, 0x262b44, 0x181425, 0xff0044,
    0x68386c, 0xb55088, 0xf6757a, 0xe8b796, 0xc28569,
];

pub const COUNT: usize = 32;

// Names for the colours, so sprite code reads as materials, not numbers.
pub const BRICK: u8 = 0;
pub const ORANGE: u8 = 1;
pub const CREAM: u8 = 2;
pub const TAN: u8 = 3;
pub const CLAY: u8 = 4;
pub const BROWN: u8 = 5;
pub const UMBER: u8 = 6;
pub const CRIMSON: u8 = 7;
pub const RED: u8 = 8;
pub const FLAME: u8 = 9;
pub const AMBER: u8 = 10;
pub const YELLOW: u8 = 11;
pub const LEAF: u8 = 12;
pub const GREEN: u8 = 13;
pub const PINE: u8 = 14;
pub const DEEP: u8 = 15;
pub const NAVY: u8 = 16;
pub const BLUE: u8 = 17;
pub const CYAN: u8 = 18;
pub const WHITE: u8 = 19;
pub const MIST: u8 = 20;
pub const STEEL: u8 = 21;
pub const SLATE: u8 = 22;
pub const DUSK: u8 = 23;
pub const NIGHT: u8 = 24;
pub const INK: u8 = 25;
pub const HOT: u8 = 26;
pub const PLUM: u8 = 27;
pub const MAGENTA: u8 = 28;
pub const PINK: u8 = 29;
pub const SKIN: u8 = 30;
pub const SKIN_MID: u8 = 31;

/// Material ramps, dark to light.
pub mod ramp {
    use super::*;
    pub const GRASS: &[u8] = &[DEEP, PINE, GREEN, LEAF, YELLOW];
    pub const FOLIAGE: &[u8] = &[INK, DEEP, PINE, GREEN, LEAF];
    pub const SKIN_R: &[u8] = &[UMBER, BROWN, SKIN_MID, SKIN, CREAM];
    pub const WOOD: &[u8] = &[UMBER, BROWN, CLAY, TAN, CREAM];
    pub const STONE: &[u8] = &[DEEP, DUSK, SLATE, STEEL, MIST, CREAM];
    pub const DUNGEON: &[u8] = &[INK, NIGHT, DUSK, SLATE, STEEL];
    pub const METAL: &[u8] = &[DEEP, DUSK, STEEL, MIST, WHITE];
    pub const CLOTH_BLUE: &[u8] = &[DEEP, NAVY, BLUE, CYAN];
    pub const WATER: &[u8] = &[DEEP, NAVY, BLUE, CYAN, WHITE];
    pub const FIRE: &[u8] = &[CRIMSON, RED, FLAME, AMBER, YELLOW];
    pub const SCARF: &[u8] = &[UMBER, CRIMSON, RED, FLAME, AMBER];
    pub const GOLD: &[u8] = &[UMBER, BROWN, ORANGE, AMBER, YELLOW];
    pub const ROBE: &[u8] = &[INK, PLUM, MAGENTA, PINK, SKIN];
    pub const BAT: &[u8] = &[INK, NIGHT, PLUM, MAGENTA];
    pub const SLIME: &[u8] = &[PLUM, MAGENTA, PINK, SKIN, CREAM];
    pub const HAIR: &[u8] = &[UMBER, BROWN, CLAY, ORANGE];
    pub const BEARD: &[u8] = &[DUSK, STEEL, MIST, WHITE];
    pub const DIRT: &[u8] = &[UMBER, BROWN, CLAY, TAN, CREAM];
    pub const HEART: &[u8] = &[UMBER, CRIMSON, RED, PINK, CREAM];
    pub const GEM: &[u8] = &[DEEP, PINE, GREEN, LEAF, YELLOW, WHITE];
}

/// One step darker along each colour's ramp, leaning green-teal.
pub const DARKER: [u8; 32] = [
    CRIMSON, BRICK, TAN, CLAY, BROWN, UMBER, INK, UMBER, CRIMSON, BRICK, FLAME, AMBER, GREEN, PINE,
    DEEP, INK, DEEP, NAVY, BLUE, MIST, STEEL, SLATE, DUSK, NIGHT, INK, INK, CRIMSON, UMBER, PLUM,
    MAGENTA, SKIN_MID, BROWN,
];

/// One step lighter along each colour's ramp, leaning yellow.
pub const LIGHTER: [u8; 32] = [
    ORANGE, AMBER, WHITE, CREAM, TAN, CLAY, BROWN, RED, FLAME, AMBER, YELLOW, WHITE, YELLOW, LEAF,
    GREEN, PINE, BLUE, CYAN, WHITE, WHITE, CREAM, MIST, STEEL, SLATE, DUSK, NIGHT, FLAME, MAGENTA,
    PINK, SKIN, CREAM, SKIN,
];

/// The same colour under firelight: cool greys and purples turn to their
/// brown and tan neighbours.
pub const WARM: [u8; 32] = [
    BRICK, ORANGE, CREAM, TAN, CLAY, BROWN, UMBER, CRIMSON, RED, FLAME, AMBER, YELLOW, YELLOW,
    LEAF, GREEN, PINE, PLUM, BLUE, CYAN, CREAM, CREAM, TAN, CLAY, BROWN, UMBER, UMBER, HOT, BROWN,
    PINK, SKIN, SKIN, SKIN_MID,
];

/// Light levels the lighting works in. `NEUTRAL` shows colours as drawn.
pub const LEVELS: usize = 8;
pub const NEUTRAL: usize = 4;

pub fn rgb8(i: u8) -> [u8; 3] {
    let c = COLORS[i as usize % COUNT];
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

pub fn color(i: u8) -> Color {
    let [r, g, b] = rgb8(i);
    Color::from_rgba(r, g, b, 255)
}

/// Walks `steps` along the ramps: negative is darker, positive lighter.
pub fn step(mut i: u8, steps: i32) -> u8 {
    for _ in 0..steps.unsigned_abs() {
        i = if steps < 0 {
            DARKER[i as usize]
        } else {
            LIGHTER[i as usize]
        };
    }
    i
}

/// Ramp steps for each light level: darkness falls off quickly, so an
/// unlit room is black rather than dim.
const LEVEL_STEPS: [i32; LEVELS] = [-8, -4, -2, -1, 0, 1, 1, 2];

/// The colour a pixel of colour `i` shows at a light level, warm or not.
pub fn lit(i: u8, level: usize, warm: bool) -> u8 {
    let base = if warm { WARM[i as usize] } else { i };
    step(base, LEVEL_STEPS[level.min(LEVELS - 1)])
}

/// The lighting table as RGBA rows: row `warm * LEVELS + level`, column
/// colour index.
pub fn light_table() -> Vec<u8> {
    let mut out = Vec::with_capacity(COUNT * LEVELS * 2 * 4);
    for warm in [false, true] {
        for level in 0..LEVELS {
            for i in 0..COUNT as u8 {
                let [r, g, b] = rgb8(lit(i, level, warm));
                out.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
    out
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// OKLab, for perceptual colour matching.
pub fn oklab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(srgb_to_linear);
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// The palette colour closest to `rgb` by eye.
pub fn nearest(rgb: [u8; 3]) -> u8 {
    let p = oklab(rgb);
    let mut best = (f32::MAX, 0u8);
    for i in 0..COUNT as u8 {
        let q = oklab(rgb8(i));
        let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lightness(i: u8) -> f32 {
        oklab(rgb8(i))[0]
    }

    #[test]
    fn palette_has_32_distinct_colours() {
        let mut v = COLORS.to_vec();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), 32);
    }

    #[test]
    fn ramps_run_dark_to_light_with_four_to_six_colours() {
        use ramp::*;
        for r in [
            GRASS, FOLIAGE, SKIN_R, WOOD, STONE, DUNGEON, METAL, CLOTH_BLUE, WATER, FIRE, SCARF,
            GOLD, ROBE, BAT, SLIME, HAIR, BEARD, DIRT, HEART, GEM,
        ] {
            assert!((4..=6).contains(&r.len()), "{r:?}");
            for w in r.windows(2) {
                assert!(lightness(w[0]) < lightness(w[1]), "{r:?}");
            }
        }
    }

    #[test]
    fn darker_and_lighter_never_go_the_wrong_way() {
        for i in 0..32u8 {
            assert!(lightness(DARKER[i as usize]) <= lightness(i) + 1e-4, "{i}");
            assert!(lightness(LIGHTER[i as usize]) >= lightness(i) - 1e-4, "{i}");
        }
    }

    #[test]
    fn darkness_ends_at_ink() {
        for i in 0..32u8 {
            assert_eq!(step(i, -12), INK, "{i}");
        }
    }

    #[test]
    fn neutral_light_changes_nothing() {
        for i in 0..32u8 {
            assert_eq!(lit(i, NEUTRAL, false), i);
        }
    }

    #[test]
    fn nearest_finds_exact_colours() {
        for i in 0..32u8 {
            assert_eq!(nearest(rgb8(i)), i);
        }
    }
}
