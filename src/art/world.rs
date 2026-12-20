//! Ground tiles and the things that stand on them.
//!
//! A ground tile is 32×32: a 32×16 diamond on top and 16 pixels of earth
//! below. A map cell is two by two ground tiles. Blocks (walls, cliffs) are
//! a 64×32 diamond top with their faces below: the left face catches the
//! light from the top left, the right face is in shade.

use super::{Anim, Builder, Id, hash, hashf};
use crate::canvas::Canvas;
use crate::palette::{ramp, *};
use macroquad::math::{vec2, vec3};

/// Height of walls and cliffs in pixels.
pub const BLOCK_H: i32 = 48;
/// Where a torch's flame sits above its cell's centre.
pub const FLAME_Y: i32 = -44;

/// Ground edge bits: which neighbours differ, by diamond edge.
pub const NE: u8 = 1;
pub const SE: u8 = 2;
pub const SW: u8 = 4;
pub const NW: u8 = 8;

pub struct Ground {
    pub grass: [Id; 4],
    pub flowers: [Anim; 3],
    /// Dirt path, by which edges meet grass.
    pub path: [Id; 16],
    /// Water, four frames each, by which back edges meet land: none, NE,
    /// NW, both.
    pub water: [Anim; 4],
    /// Bridge planks running along world x, then along world y.
    pub bridge: [Id; 2],
    pub floor: [Id; 4],
    pub spikes: Id,
}

pub struct TileArt {
    pub ground: Ground,
    pub tree: [Anim; 2],
    pub bush: Anim,
    pub rock: [Id; 2],
    pub cliff: [Id; 2],
    pub entrance: Id,
    pub sign: Id,
    pub wall: [Id; 3],
    pub torch: Id,
    pub torch_out: Id,
    pub flame: Anim,
    /// Door on the left (south-west) face, then on the right.
    pub door: [Id; 2],
    pub chest: Id,
    pub chest_open: Id,
    /// Stairs up out of the ruins, one cell.
    pub exit: Id,
    /// A doorway left open, one cell.
    pub doorway: [Id; 2],
}

/// Half-width of a `w`×`h` diamond's row `y`, so neighbouring diamonds tile
/// with no gaps or overlaps.
fn half_width(y: i32, h: i32) -> i32 {
    if y < h / 2 {
        2 * y + 2
    } else {
        2 * (h - 1) - 2 * y
    }
}

pub fn in_diamond(x: i32, y: i32, w: i32, h: i32) -> bool {
    if y < 0 || y >= h {
        return false;
    }
    let hw = half_width(y, h);
    x >= w / 2 - hw && x < w / 2 + hw
}

/// Distance from each edge (NE, SE, SW, NW) as 0 at the edge, 1 at the
/// far corner.
fn edge_dist(x: i32, y: i32, w: i32, h: i32) -> [f32; 4] {
    let u = (x as f32 + 0.5 - w as f32 / 2.0) / (w as f32 / 2.0);
    let v = (y as f32 + 0.5 - h as f32 / 2.0) / (h as f32 / 2.0);
    [
        (1.0 - u + v) / 2.0,
        (1.0 - u - v) / 2.0,
        (1.0 + u - v) / 2.0,
        (1.0 + u + v) / 2.0,
    ]
}

/// The lowest row of a diamond's column, for hanging faces under it.
fn bottom_of(x: i32, w: i32, h: i32) -> i32 {
    (0..h)
        .rev()
        .find(|&y| in_diamond(x, y, w, h))
        .unwrap_or(h / 2)
}

/// Earth below a ground tile, lit on the left.
fn earth(c: &mut Canvas) {
    for x in 0..32 {
        let b = bottom_of(x, 32, 16);
        for y in b + 1..b + 17 {
            let lit = x < 16;
            let n = hashf(x, y, 9);
            let col = if y == b + 1 {
                if lit { PINE } else { DEEP }
            } else if lit {
                if n < 0.2 { CLAY } else { BROWN }
            } else if n < 0.2 {
                BROWN
            } else {
                UMBER
            };
            c.set(x, y, col);
        }
    }
}

/// Grass: a calm green with short darker strokes, laid along the ground.
fn grass_px(x: i32, y: i32, salt: u32) -> u8 {
    // Strokes three pixels long, one in fourteen.
    let stroke = hashf((x + y * 2).div_euclid(3), y, salt) < 0.07;
    if stroke { PINE } else { GREEN }
}

fn grass_tile(salt: u32) -> Canvas {
    let mut c = Canvas::new(32, 32);
    earth(&mut c);
    for y in 0..16 {
        for x in 0..32 {
            if in_diamond(x, y, 32, 16) {
                c.set(x, y, grass_px(x, y, salt));
            }
        }
    }
    // Tufts: two-pixel blades, dark at the root, lit at the tip.
    for k in 0..2 {
        let x = 5 + (hash(k, 1, salt) % 22) as i32;
        let y = 4 + (hash(k, 2, salt) % 8) as i32;
        if in_diamond(x, y, 32, 16) && in_diamond(x + 2, y - 1, 32, 16) {
            c.set(x, y, PINE);
            c.set(x, y - 1, LEAF);
            c.set(x + 2, y, PINE);
            c.set(x + 2, y - 1, if k % 2 == 0 { YELLOW } else { LEAF });
            c.set(x + 1, y, PINE);
        }
    }
    c
}

fn flower_tile(salt: u32, frame: i32) -> Canvas {
    let mut c = grass_tile(salt);
    let petals = [PINK, YELLOW, WHITE, CYAN];
    for k in 0..5 {
        let x = 4 + (hash(k, 5, salt) % 24) as i32;
        let y = 3 + (hash(k, 6, salt) % 10) as i32;
        if !in_diamond(x, y, 32, 16) || !in_diamond(x, y - 3, 32, 16) {
            continue;
        }
        let sway = if (k + frame) % 2 == 0 { 0 } else { 1 };
        c.set(x, y, PINE);
        c.set(x, y - 1, PINE);
        let col = petals[(hash(k, 7, salt) % 4) as usize];
        let (fx, fy) = (x + sway - 1, y - 3);
        c.set(fx, fy, col);
        c.set(fx + 2, fy, col);
        c.set(fx + 1, fy - 1, col);
        c.set(fx + 1, fy + 1, col);
        c.set(fx + 1, fy, AMBER);
    }
    c
}

fn path_tile(mask: u8) -> Canvas {
    let mut c = Canvas::new(32, 32);
    earth(&mut c);
    for y in 0..16 {
        for x in 0..32 {
            if !in_diamond(x, y, 32, 16) {
                continue;
            }
            let d = edge_dist(x, y, 32, 16);
            let mut grassy = false;
            for (bit, dist) in [NE, SE, SW, NW].iter().zip(d) {
                if mask & bit != 0 && dist < 0.1 + hashf(x / 2, y, 31 + *bit as u32) * 0.14 {
                    grassy = true;
                }
            }
            let n = hashf((x + y * 2).div_euclid(3), y, 21 + mask as u32);
            let col = if grassy {
                grass_px(x, y, 3)
            } else if n < 0.08 {
                CLAY
            } else {
                TAN
            };
            c.set(x, y, col);
        }
    }
    // Pebbles with a lit top-left and shaded foot.
    for k in 0..3 {
        let x = 6 + (hash(k, 4, mask as u32) % 20) as i32;
        let y = 5 + (hash(k, 8, mask as u32) % 6) as i32;
        if c.get(x, y) == Some(TAN) && c.get(x + 1, y + 1) == Some(TAN) {
            c.set(x, y, CREAM);
            c.set(x + 1, y, CLAY);
            c.set(x + 1, y + 1, BROWN);
        }
    }
    c
}

fn water_tile(mask: u8, frame: i32) -> Canvas {
    let mut c = Canvas::new(32, 32);
    for y in 0..16 {
        for x in 0..32 {
            if !in_diamond(x, y, 32, 16) {
                continue;
            }
            let d = edge_dist(x, y, 32, 16);
            let bank_ne = mask & NE != 0 && d[0] < 0.16;
            let bank_nw = mask & NW != 0 && d[3] < 0.16;
            let col = if bank_ne || bank_nw {
                let dd = if bank_ne { d[0] } else { d[3] };
                if dd < 0.05 {
                    PINE
                } else if dd < 0.1 {
                    BROWN
                } else {
                    UMBER
                }
            } else {
                // Ripples drift down-right a pixel per frame.
                // Ripples: short dashes along the current, drifting a
                // pixel at a time.
                let rx = x - frame;
                let n = hashf((rx + y * 2).div_euclid(4), y, 44);
                if n < 0.05 {
                    CYAN
                } else if n > 0.9 {
                    NAVY
                } else {
                    BLUE
                }
            };
            c.set(x, y, col);
        }
    }
    for x in 0..32 {
        let b = bottom_of(x, 32, 16);
        for y in b + 1..b + 17 {
            c.set(x, y, if y < b + 3 { NAVY } else { DEEP });
        }
    }
    // A glint that comes and goes.
    let g = [(9, 6), (20, 9), (14, 4), (23, 7)][frame as usize % 4];
    if c.get(g.0, g.1) == Some(BLUE) {
        c.set(g.0, g.1, WHITE);
        c.set(g.0 + 1, g.1, CYAN);
    }
    c
}

fn bridge_tile(along_y: bool) -> Canvas {
    let mut c = Canvas::new(32, 32);
    for y in 0..16 {
        for x in 0..32 {
            if !in_diamond(x, y, 32, 16) {
                continue;
            }
            let d = edge_dist(x, y, 32, 16);
            // Plank joints run across the bridge.
            let across = if along_y { d[0] } else { d[3] };
            let joint = ((across * 16.0) as i32) % 4 == 0;
            let n = hashf(x, y, 12);
            let col = if joint {
                UMBER
            } else if n < 0.15 {
                TAN
            } else if n > 0.9 {
                BROWN
            } else {
                CLAY
            };
            c.set(x, y, col);
        }
    }
    for x in 0..32 {
        let b = bottom_of(x, 32, 16);
        for y in b + 1..b + 5 {
            c.set(x, y, if x < 16 { BROWN } else { UMBER });
        }
    }
    c
}

fn floor_tile(salt: u32) -> Canvas {
    let mut c = Canvas::new(32, 32);
    for y in 0..16 {
        for x in 0..32 {
            if !in_diamond(x, y, 32, 16) {
                continue;
            }
            let d = edge_dist(x, y, 32, 16);
            let seam = d[0] < 0.05 || d[3] < 0.05;
            let lit_seam = d[1] < 0.05 || d[2] < 0.05;
            let col = if seam {
                NIGHT
            } else if lit_seam {
                SLATE
            } else {
                DUSK
            };
            c.set(x, y, col);
        }
    }
    if salt % 2 == 1 {
        // A crack.
        let mut p = vec2(8.0 + (salt % 5) as f32 * 2.0, 6.0);
        for k in 0..6 {
            let q = p + vec2(2.0, if k % 2 == 0 { 1.0 } else { 0.0 });
            if in_diamond(q.x as i32, q.y as i32, 32, 16) {
                c.line(p, q, NIGHT);
            }
            p = q;
        }
    }
    for x in 0..32 {
        let b = bottom_of(x, 32, 16);
        for y in b + 1..b + 17 {
            c.set(x, y, if x < 16 { NIGHT } else { INK });
        }
    }
    c
}

fn spikes_tile() -> Canvas {
    let mut c = floor_tile(2);
    for (sx, sy) in [(10, 6), (16, 9), (22, 6), (16, 3)] {
        c.rect(sx - 2, sy, 5, 1, INK);
        c.set(sx - 1, sy - 1, DUSK);
        c.set(sx, sy - 1, STEEL);
        c.set(sx, sy - 2, MIST);
        c.set(sx, sy - 3, WHITE);
        c.set(sx + 1, sy - 1, SLATE);
    }
    c
}

/// A block: a 64×32 top and faces `h` tall. `paint` gets the face (0 top,
/// 1 left, 2 right), the column across the face and the row down it.
fn block(h: i32, paint: impl Fn(u8, i32, i32) -> Option<u8>) -> Canvas {
    let mut c = Canvas::new(64, 32 + h);
    for y in 0..32 {
        for x in 0..64 {
            if in_diamond(x, y, 64, 32)
                && let Some(col) = paint(0, x, y)
            {
                c.set(x, y, col);
            }
        }
    }
    for x in 0..64 {
        let b = bottom_of(x, 64, 32);
        for k in 0..h {
            let face = if x < 32 { 1 } else { 2 };
            let u = if x < 32 { x } else { x - 32 };
            if let Some(col) = paint(face, u, k) {
                c.set(x, b + 1 + k, col);
            }
        }
    }
    c
}

fn wall(variant: u32) -> Canvas {
    let mut c = block(BLOCK_H, |face, u, v| {
        Some(match face {
            0 => {
                // Wall tops are the dark bulk of the ruins, so rooms read
                // as the open spaces between them.
                let _ = (u, v);
                INK
            }
            _ => {
                // Bricks, eight rows deep, joints staggered.
                let lit = face == 1;
                let slope = if lit { u / 2 } else { (32 - u) / 2 };
                let row = (v + slope) / 8;
                let in_row = (v + slope) % 8;
                let joint_x = (u + row * 8) % 16;
                let mortar = in_row == 0 || joint_x == 0;
                let brick = (u + row * 8).div_euclid(16);
                let n = hashf(brick, row, variant + 3 + face as u32);
                if mortar {
                    if lit { DUSK } else { INK }
                } else if lit {
                    if in_row == 1 {
                        STEEL
                    } else if n < 0.25 {
                        DUSK
                    } else {
                        SLATE
                    }
                } else if in_row == 1 {
                    SLATE
                } else if n < 0.3 {
                    NIGHT
                } else {
                    DUSK
                }
            }
        })
    });
    if variant == 2 {
        // Moss creeping over the top edge.
        for x in 4..30 {
            let b = bottom_of(x, 64, 32);
            let len = (hash(x / 2, 0, 5) % 5) as i32;
            for k in 0..len {
                c.set(x, b + 1 + k, if k == 0 { GREEN } else { PINE });
            }
        }
    }
    c
}

fn cliff(variant: u32) -> Canvas {
    block(BLOCK_H, |face, u, v| {
        Some(match face {
            0 => {
                let d = edge_dist(u, v, 64, 32);
                if d[1] < 0.03 || d[2] < 0.03 {
                    LEAF
                } else {
                    grass_px(u, v, 11 + variant)
                }
            }
            _ => {
                let lit = face == 1;
                // A grassy lip, then layered rock.
                let lip = 2 + (hash(u / 2, 1, variant) % 3) as i32;
                if v < lip {
                    return Some(if v == 0 { GREEN } else { PINE });
                }
                let slope = if lit { u / 2 } else { (32 - u) / 2 };
                let layer = (v + slope + (hash(u / 6, 0, variant) % 3) as i32) % 10;
                let n = hashf((u + v * 2).div_euclid(5), (v + slope) / 10, 40 + variant);
                if layer == 0 {
                    if lit { DUSK } else { INK }
                } else if lit {
                    if layer == 1 {
                        STEEL
                    } else if n < 0.2 {
                        DUSK
                    } else {
                        SLATE
                    }
                } else if layer == 1 {
                    SLATE
                } else if n < 0.25 {
                    NIGHT
                } else {
                    DUSK
                }
            }
        })
    })
}

fn entrance() -> Canvas {
    let mut c = cliff(0);
    // A stone arch on the lit face, dark inside, steps going down.
    for x in 6..26 {
        let b = bottom_of(x, 64, 32);
        let mid = 16.0;
        let rise = ((x as f32 + 0.5 - mid).abs() / 10.0).powi(2) * 8.0;
        let top = b + 14 + rise as i32;
        for y in top..b + 1 + BLOCK_H {
            let edge = x == 6 || x == 25 || y == top;
            let col = if edge {
                STEEL
            } else {
                let step = (b + 1 + BLOCK_H - y) / 5;
                if (b + 1 + BLOCK_H - y) % 5 == 0 && step < 3 {
                    NIGHT
                } else {
                    INK
                }
            };
            c.set(x, y, col);
        }
        c.set(x, top - 1, MIST);
    }
    c
}

fn tree(variant: u32, frame: i32) -> Canvas {
    let mut c = Canvas::new(96, 128);
    let (ax, ay) = (48.0, 118.0);
    // Roots and trunk.
    c.limb(
        vec2(ax, ay - 2.0),
        vec2(ax, ay - 38.0),
        6.5,
        ramp::WOOD,
        -0.1,
        true,
    );
    c.limb(
        vec2(ax - 3.0, ay - 2.0),
        vec2(ax - 11.0, ay + 1.0),
        3.0,
        ramp::WOOD,
        -0.1,
        false,
    );
    c.limb(
        vec2(ax + 3.0, ay - 2.0),
        vec2(ax + 10.0, ay + 1.0),
        3.0,
        ramp::WOOD,
        -0.3,
        false,
    );
    for y in (ay as i32 - 34)..(ay as i32 - 4) {
        if y % 6 == 0 {
            c.set(ax as i32 + 2, y, UMBER);
            c.set(ax as i32 + 2, y + 1, UMBER);
        }
    }
    // Canopy: clusters of leaves, the upper ones swaying further.
    let sway =
        [0.0, 1.0, 1.0, 0.0][frame as usize % 4] - [0.0, 0.0, 1.0, 1.0][frame as usize % 4] * 0.0;
    let clusters: &[(f32, f32, f32, f32)] = if variant == 0 {
        &[
            (0.0, -48.0, 30.0, 18.0),
            (-16.0, -62.0, 20.0, 15.0),
            (16.0, -60.0, 20.0, 15.0),
            (0.0, -76.0, 22.0, 16.0),
            (-6.0, -92.0, 14.0, 11.0),
        ]
    } else {
        &[
            (0.0, -50.0, 28.0, 16.0),
            (-14.0, -66.0, 19.0, 15.0),
            (14.0, -68.0, 18.0, 14.0),
            (2.0, -84.0, 19.0, 14.0),
        ]
    };
    for (k, &(x, y, rx, ry)) in clusters.iter().enumerate() {
        let s = sway * (k as f32 / clusters.len() as f32 * 2.0).round();
        c.blob(
            vec2(ax + x + s, ay + y),
            vec2(rx, ry),
            ramp::FOLIAGE,
            0.25,
            false,
        );
    }
    // Leaf texture: little lit crescents on the sunny side.
    for k in 0..40 {
        let x = (hash(k, 1, variant) % 80) as i32 + 8;
        let y = (hash(k, 2, variant) % 80) as i32 + 10;
        if let Some(col) = c.get(x, y)
            && col != UMBER
            && col != BROWN
            && col != CLAY
            && col != TAN
        {
            let lit = col == LEAF || col == GREEN;
            c.set(x, y, if lit { LEAF } else { PINE });
            c.set(x + 1, y, if lit { YELLOW } else { GREEN });
            c.set(x - 1, y + 1, if lit { GREEN } else { DEEP });
        }
    }
    c.finish();
    c
}

fn bush(frame: i32) -> Canvas {
    let mut c = Canvas::new(56, 48);
    let (ax, ay) = (28.0, 40.0);
    let s = [0.0, 1.0, 0.0][frame as usize % 3];
    c.blob(
        vec2(ax, ay - 9.0),
        vec2(19.0, 10.0),
        ramp::FOLIAGE,
        0.1,
        false,
    );
    c.blob(
        vec2(ax - 8.0 + s * 0.5, ay - 16.0),
        vec2(11.0, 9.0),
        ramp::FOLIAGE,
        0.2,
        false,
    );
    c.blob(
        vec2(ax + 8.0 + s, ay - 18.0),
        vec2(10.0, 8.0),
        ramp::FOLIAGE,
        0.25,
        false,
    );
    // Thorny canes poking out.
    for k in 0..7 {
        let a = -2.8 + k as f32 * 0.42;
        let base = vec2(ax + a.cos() * 10.0, ay - 12.0 + a.sin() * 6.0);
        let tip = base + vec2(a.cos() * 10.0 + s, a.sin() * 8.0 - 2.0);
        c.line(base, tip, PINE);
        c.set(tip.x as i32, tip.y as i32, CREAM);
        let mid = (base + tip) / 2.0;
        c.set(mid.x as i32, mid.y as i32 - 1, TAN);
    }
    for (bx, by) in [(-10.0, -10.0), (4.0, -6.0), (12.0, -14.0), (-3.0, -19.0)] {
        let p = vec2(ax + bx + s * 0.5, ay + by);
        c.rect(p.x as i32, p.y as i32, 2, 2, RED);
        c.set(p.x as i32, p.y as i32, PINK);
        c.set(p.x as i32 + 1, p.y as i32 + 1, CRIMSON);
    }
    c.finish();
    c
}

fn rock(variant: u32) -> Canvas {
    let mut c = Canvas::new(56, 40);
    let (ax, ay) = (28.0, 34.0);
    let (rx, ry) = if variant == 0 {
        (18.0, 13.0)
    } else {
        (15.0, 15.0)
    };
    c.blob(
        vec2(ax, ay - ry * 0.8),
        vec2(rx, ry),
        ramp::STONE,
        0.0,
        false,
    );
    c.blob(
        vec2(ax + 6.0, ay - 4.0),
        vec2(9.0, 6.0),
        ramp::STONE,
        -0.2,
        false,
    );
    let mut p = vec2(ax - 2.0, ay - ry * 1.4);
    for k in 0..5 {
        let q = p + vec2(if k % 2 == 0 { 2.0 } else { -1.0 }, 2.0);
        c.line(p, q, DUSK);
        p = q;
    }
    // Moss on the shaded side.
    for x in -6..6 {
        let y = (ay - ry * 1.5) as i32 + (x * x) / 9;
        c.set(ax as i32 + x - 4, y, if x < 0 { GREEN } else { PINE });
    }
    c.finish();
    c
}

fn sign() -> Canvas {
    let mut c = Canvas::new(40, 48);
    let (ax, ay) = (20.0, 42.0);
    c.limb(
        vec2(ax, ay),
        vec2(ax, ay - 20.0),
        2.2,
        ramp::WOOD,
        0.0,
        true,
    );
    let board = [
        vec2(ax - 15.0, ay - 34.0),
        vec2(ax + 15.0, ay - 30.0),
        vec2(ax + 15.0, ay - 18.0),
        vec2(ax - 15.0, ay - 22.0),
    ];
    c.poly(&board, ramp::WOOD, vec3(-0.4, -0.3, 1.0), 0.1);
    // Carved marks and a nail, not letters.
    for (y, x0, x1) in [(-28.0, -11.0, 6.0), (-24.0, -11.0, 10.0)] {
        c.line(
            vec2(ax + x0, ay + y + (x0 + 15.0) / 7.5),
            vec2(ax + x1, ay + y + (x1 + 15.0) / 7.5),
            BROWN,
        );
    }
    c.set(ax as i32 - 13, ay as i32 - 31, STEEL);
    c.set(ax as i32 + 13, ay as i32 - 27, STEEL);
    c.finish();
    c
}

fn torch(lit: bool) -> Canvas {
    let mut c = Canvas::new(40, 64);
    let (ax, ay) = (20.0, 56.0);
    c.blob(
        vec2(ax, ay - 3.0),
        vec2(11.0, 5.0),
        ramp::DUNGEON,
        0.0,
        true,
    );
    c.limb(
        vec2(ax, ay - 6.0),
        vec2(ax, ay + FLAME_Y as f32 + 10.0),
        6.0,
        ramp::DUNGEON,
        0.1,
        true,
    );
    c.blob(
        vec2(ax, ay + FLAME_Y as f32 + 6.0),
        vec2(9.0, 4.0),
        &[INK, NIGHT, DUSK, STEEL],
        0.1,
        true,
    );
    c.blob(
        vec2(ax, ay + FLAME_Y as f32 + 4.0),
        vec2(7.0, 2.0),
        &[INK, UMBER],
        0.0,
        false,
    );
    if !lit {
        for (dx, col) in [(-3, CRIMSON), (1, UMBER), (3, CRIMSON)] {
            c.set(ax as i32 + dx, (ay + FLAME_Y as f32 + 4.0) as i32, col);
        }
    }
    c.finish();
    c
}

fn flame(frame: i32) -> Canvas {
    let mut c = Canvas::new(24, 32);
    let (ax, ay) = (12.0, 28.0);
    let lean = [0.0, 1.0, 0.0, -1.0][frame as usize % 4];
    let h = [14.0, 16.0, 13.0, 15.0][frame as usize % 4];
    let outer = [
        vec2(ax - 6.0, ay),
        vec2(ax + 6.0, ay),
        vec2(ax + 4.0, ay - h * 0.5),
        vec2(ax + lean * 2.0, ay - h),
        vec2(ax - 4.0, ay - h * 0.55),
    ];
    c.poly_fill(&outer, RED);
    let mid = [
        vec2(ax - 4.0, ay),
        vec2(ax + 4.0, ay),
        vec2(ax + lean, ay - h * 0.65),
        vec2(ax - 2.0, ay - h * 0.4),
    ];
    c.poly_fill(&mid, FLAME);
    c.poly_fill(
        &[
            vec2(ax - 2.0, ay),
            vec2(ax + 3.0, ay),
            vec2(ax + lean * 0.5, ay - h * 0.4),
        ],
        AMBER,
    );
    c.rect(ax as i32 - 1, ay as i32 - 3, 2, 2, YELLOW);
    c.outline(CRIMSON);
    // An ember above the tip.
    c.set(
        (ax + lean * 3.0) as i32,
        (ay - h - 3.0 - (frame % 2) as f32) as i32,
        AMBER,
    );
    c
}

fn door(on_left: bool) -> Canvas {
    let mut c = wall(1);
    for x in 0..64 {
        let face_x = if on_left { x } else { x - 32 };
        if !(8..24).contains(&face_x) {
            continue;
        }
        let b = bottom_of(x, 64, 32);
        let top = b + 10 + ((face_x as f32 - 15.5).abs() as i32).max(4) - 4;
        for y in top..b + 1 + BLOCK_H {
            let frame = face_x == 8 || face_x == 23 || y == top;
            let plank = (face_x - 8) % 5 == 0;
            let col = if frame {
                STEEL
            } else if plank {
                UMBER
            } else if on_left {
                CLAY
            } else {
                BROWN
            };
            c.set(x, y, col);
        }
        // Iron bands.
        for band in [18, 34] {
            c.set(
                x,
                b + band,
                if face_x == 8 || face_x == 23 {
                    STEEL
                } else {
                    DUSK
                },
            );
        }
        if face_x == 15 || face_x == 16 {
            let y = b + 26;
            c.rect(x, y, 1, 4, if face_x == 15 { AMBER } else { BROWN });
            c.set(x, y + 2, INK);
        }
    }
    c
}

fn doorway(on_left: bool) -> Canvas {
    // Just the frame posts of an opened door, standing on the floor.
    let mut c = Canvas::new(64, 32 + BLOCK_H);
    let post = |c: &mut Canvas, x: f32, y: f32| {
        c.limb(
            vec2(x, y),
            vec2(x, y - BLOCK_H as f32 + 4.0),
            2.5,
            ramp::DUNGEON,
            0.0,
            true,
        );
    };
    let base_y = 16.0 + BLOCK_H as f32;
    if on_left {
        post(&mut c, 18.0, base_y - 8.0);
        post(&mut c, 46.0, base_y + 6.0);
    } else {
        post(&mut c, 18.0, base_y + 6.0);
        post(&mut c, 46.0, base_y - 8.0);
    }
    c
}

fn chest(open: bool) -> Canvas {
    let mut c = Canvas::new(48, 48);
    let (ax, ay) = (24.0, 40.0);
    // A small block: lit left face, shaded right face, top.
    let w = 15.0;
    let h = 12.0;
    let left = [
        vec2(ax - w, ay - 8.0),
        vec2(ax, ay),
        vec2(ax, ay - h),
        vec2(ax - w, ay - 8.0 - h),
    ];
    let right = [
        vec2(ax, ay),
        vec2(ax + w, ay - 8.0),
        vec2(ax + w, ay - 8.0 - h),
        vec2(ax, ay - h),
    ];
    c.poly(&left, ramp::WOOD, vec3(-1.0, 0.0, 0.6), 0.0);
    c.poly(&right, ramp::WOOD, vec3(1.0, 0.0, 0.4), 0.0);
    let top_y = ay - h;
    if open {
        let inside = [
            vec2(ax - w, top_y - 8.0),
            vec2(ax, top_y),
            vec2(ax + w, top_y - 8.0),
            vec2(ax, top_y - 16.0),
        ];
        c.poly_fill(&inside, INK);
        let lid = [
            vec2(ax - w, top_y - 8.0),
            vec2(ax, top_y - 16.0),
            vec2(ax, top_y - 28.0),
            vec2(ax - w, top_y - 20.0),
        ];
        c.poly(&lid, ramp::WOOD, vec3(-0.6, -0.4, 0.6), 0.1);
        let lid2 = [
            vec2(ax, top_y - 16.0),
            vec2(ax + w, top_y - 8.0),
            vec2(ax + w, top_y - 20.0),
            vec2(ax, top_y - 28.0),
        ];
        c.poly(&lid2, ramp::WOOD, vec3(0.3, -0.5, 0.6), 0.0);
    } else {
        let top = [
            vec2(ax - w, top_y - 8.0),
            vec2(ax, top_y),
            vec2(ax + w, top_y - 8.0),
            vec2(ax, top_y - 16.0),
        ];
        c.poly(&top, ramp::WOOD, vec3(-0.3, -1.0, 0.8), 0.2);
    }
    // Gold bands down each face, and the lock.
    for t in [0.25f32, 0.75] {
        let a = vec2(ax - w + w * t, ay - 8.0 + 8.0 * t);
        c.line(a, a - vec2(0.0, h), AMBER);
        let b = vec2(ax + w * t, ay - 8.0 * t);
        c.line(b, b - vec2(0.0, h), ORANGE);
    }
    if !open {
        c.rect(ax as i32 - 2, (ay - h) as i32 + 2, 3, 4, YELLOW);
        c.set(ax as i32 - 1, (ay - h) as i32 + 4, INK);
    }
    c.finish();
    c
}

fn exit_stairs() -> Canvas {
    // Four stone slabs, each smaller and higher, climbing to the back.
    let mut c = Canvas::new(64, 64);
    for k in 0..4 {
        let w = 64 - k * 14;
        let h = w / 2;
        let (ox, oy) = (k * 7, 16 + k * 3 - k * 8);
        for y in 0..h {
            for x in 0..w {
                if in_diamond(x, y, w, h) {
                    let col = if y < 2 {
                        MIST
                    } else if k == 3 {
                        CREAM
                    } else {
                        STEEL
                    };
                    c.set(ox + x, oy + y, col);
                }
            }
        }
        for x in 0..w {
            let b = bottom_of(x, w, h);
            for t in 1..=5 {
                let col = if x < w / 2 { SLATE } else { DUSK };
                c.set(ox + x, oy + b + t, col);
            }
        }
    }
    c.finish();
    c
}

pub fn tiles(b: &mut Builder) -> TileArt {
    // Ground tiles are anchored at their diamond's top corner.
    let g = |b: &mut Builder, c: Canvas| b.add(c, 16, 0);
    let grass = std::array::from_fn(|i| g(b, grass_tile(i as u32 * 17 + 1)));
    let flowers = std::array::from_fn(|i| {
        let frames = (0..2)
            .map(|f| g(b, flower_tile(i as u32 * 13 + 5, f)))
            .collect();
        Anim::even(frames, 0.6)
    });
    let path = std::array::from_fn(|m| g(b, path_tile(m as u8)));
    let water = std::array::from_fn(|i| {
        let mask = [0, NE, NW, NE | NW][i];
        let frames = (0..4).map(|f| g(b, water_tile(mask, f))).collect();
        Anim::even(frames, 0.25)
    });
    let bridge = [g(b, bridge_tile(false)), g(b, bridge_tile(true))];
    let floor = std::array::from_fn(|i| g(b, floor_tile(i as u32 + 1)));
    let spikes = g(b, spikes_tile());
    let ground = Ground {
        grass,
        flowers,
        path,
        water,
        bridge,
        floor,
        spikes,
    };
    // Blocks and cells are anchored at their cell's centre on the ground.
    let blk = |b: &mut Builder, c: Canvas| b.add(c, 32, 16 + BLOCK_H);
    let tree = std::array::from_fn(|v| {
        let frames = (0..4).map(|f| b.add(tree(v as u32, f), 48, 118)).collect();
        Anim::new(frames, vec![0.7, 0.5, 0.7, 0.5])
    });
    let bush_frames = (0..3).map(|f| b.add(bush(f), 28, 40)).collect();
    TileArt {
        ground,
        tree,
        bush: Anim::new(bush_frames, vec![0.6, 0.4, 0.6]),
        rock: [b.add(rock(0), 28, 34), b.add(rock(1), 28, 34)],
        cliff: [blk(b, cliff(0)), blk(b, cliff(1))],
        entrance: blk(b, entrance()),
        sign: b.add(sign(), 20, 42),
        wall: std::array::from_fn(|v| blk(b, wall(v as u32))),
        torch: b.add(torch(true), 20, 56),
        torch_out: b.add(torch(false), 20, 56),
        flame: {
            let frames = (0..4).map(|f| b.add_glow(flame(f), 12, 28)).collect();
            Anim::new(frames, vec![0.1, 0.08, 0.11, 0.09])
        },
        door: [blk(b, door(true)), blk(b, door(false))],
        chest: b.add(chest(false), 24, 40),
        chest_open: b.add(chest(true), 24, 40),
        exit: b.add(exit_stairs(), 32, 32),
        doorway: [blk(b, doorway(true)), blk(b, doorway(false))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diamonds_tile_without_gaps_or_overlaps() {
        // Count how many diamonds cover each pixel of a patch.
        let mut cover = vec![0u8; 96 * 64];
        for j in -4..8 {
            for i in -4..8 {
                let (ox, oy) = (i * 16 - j * 16, i * 8 + j * 8);
                for y in 0..16 {
                    for x in 0..32 {
                        let (px, py) = (ox + x, oy + y);
                        if in_diamond(x, y, 32, 16)
                            && (0..96).contains(&px)
                            && (0..64).contains(&py)
                        {
                            cover[(py * 96 + px) as usize] += 1;
                        }
                    }
                }
            }
        }
        for y in 16..48 {
            for x in 16..80 {
                assert_eq!(cover[(y * 96 + x) as usize], 1, "{x},{y}");
            }
        }
    }
}
