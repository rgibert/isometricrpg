//! People: the hero, the knights and the sage. Each frame is drawn from a
//! pose, limb by limb, in the facing it is for.

use super::{Anim, Builder, Id, facing_parts};
use crate::canvas::Canvas;
use crate::palette::{ramp, *};
use macroquad::math::{Vec2, vec2, vec3};
use std::f32::consts::TAU;

const CW: i32 = 112;
const CH: i32 = 96;
const AX: f32 = 56.0;
const AY: f32 = 88.0;
/// People are drawn at three quarters of the measurements below, which keeps
/// them in proportion with the 32-pixel ground tiles.
pub const SIZE: u16 = 75;

/// Idle and walk loops for the four facings.
pub struct Walker {
    pub idle: [Anim; 4],
    pub walk: [Anim; 4],
}

pub struct HeroArt {
    /// Before the sage hands over the sword.
    pub plain: Walker,
    /// With the sword on the back.
    pub armed: Walker,
    /// The swing, played over the game's swing time.
    pub attack: [Anim; 4],
    pub hurt: [Id; 4],
    /// Carrying a torch underground: the armed walker, swing and hurt pose
    /// with a torch raised in the free hand.
    pub lit: Walker,
    pub lit_attack: [Anim; 4],
    pub lit_hurt: [Id; 4],
    /// The carried torch's flame, drawn over the torch top.
    pub flame: Anim,
    /// Where each torch-carrying frame's flame goes, from the feet.
    pub flames: Vec<(Id, (i32, i32))>,
    /// The outline alone of every hero frame, shown through walls; indexed
    /// by frame id, see [`HeroArt::edge_of`].
    pub edges: Vec<(Id, Id)>,
}

impl HeroArt {
    /// Where the carried torch's flame sits in a frame, from the feet.
    pub fn flame_of(&self, id: Id) -> Option<Vec2> {
        self.flames
            .iter()
            .find(|(f, _)| *f == id)
            .map(|(_, (x, y))| vec2(*x as f32, *y as f32))
    }

    pub fn edge_of(&self, id: Id) -> Option<Id> {
        self.edges.iter().find(|(f, _)| *f == id).map(|(_, e)| *e)
    }
}

#[derive(Clone, Copy, Default)]
struct Pose {
    bob: f32,
    breath: f32,
    lean: f32,
    /// Feet: forward stride and lift, near then far.
    feet: [(f32, f32); 2],
    /// Hands: forward and down offsets from hanging at the side.
    hands: [Vec2; 2],
    blink: bool,
    squint: bool,
    /// Sword angle in the swing, 0 forward, negative up.
    sword: Option<f32>,
    /// The sweep drawn behind the blade, from and to.
    arc: Option<(f32, f32)>,
    /// Scarf and plume flutter.
    wave: f32,
    /// A torch raised in the far hand.
    torch: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Who {
    Hero { armed: bool },
    Knight,
    Sage,
}

/// Maps the character's own coordinates (x towards where they face, y
/// up from the feet negative) to canvas pixels.
struct Rig {
    side: f32,
    front: bool,
}

impl Rig {
    fn p(&self, x: f32, y: f32) -> Vec2 {
        vec2(AX + x * self.side, AY + y)
    }
    /// Which side the near (sword) arm is on.
    fn near(&self) -> f32 {
        if self.front { -1.0 } else { 1.0 }
    }
    /// A forward step on screen in the character's coordinates.
    fn fwd(&self, d: f32) -> Vec2 {
        vec2(d, d * if self.front { 0.3 } else { -0.3 })
    }
}

/// Fills a shape, then shades it like a rounded cone across each row.
fn robe(c: &mut Canvas, pts: &[Vec2], ramp: &[u8], bias: f32) {
    let mut tmp = c.blank_like();
    tmp.poly_fill(pts, 0);
    let l = crate::canvas::LIGHT.normalize();
    for y in 0..tmp.h {
        let xs: Vec<i32> = (0..tmp.w).filter(|&x| tmp.filled(x, y)).collect();
        let (Some(&x0), Some(&x1)) = (xs.first(), xs.last()) else {
            continue;
        };
        let cx = (x0 + x1) as f32 / 2.0 + 0.5;
        let hw = ((x1 - x0) as f32 / 2.0 + 0.5).max(1.0);
        for x in x0..=x1 {
            let nx = ((x as f32 + 0.5 - cx) / hw).clamp(-1.0, 1.0);
            let n = vec3(nx * 0.9, 0.15, (1.0 - nx * nx).max(0.0).sqrt());
            let col = if x == x0 || x == x1 {
                ramp[0]
            } else {
                crate::canvas::shade(ramp, n.dot(l), bias)
            };
            c.set(x, y, col);
        }
    }
}

/// A drawn frame: the body, effects stamped over it, and where the top of
/// a carried torch is (canvas pixels), for the flame.
type Drawn = (Canvas, Canvas, Option<(i32, i32)>);

fn draw(who: Who, facing: usize, pose: &Pose) -> Drawn {
    let (side, front) = facing_parts(facing);
    let r = Rig { side, front };
    let mut c = Canvas::sized(CW, CH, SIZE, (AX as i32, AY as i32));
    let mut fx = c.blank_like();
    let near = r.near();
    let up = pose.bob - pose.breath;
    let lean = pose.lean;

    type Ramps<'a> = (&'a [u8], &'a [u8], &'a [u8], &'a [u8], &'a [u8]);
    let (skin, tunic, legs, boots, hair): Ramps = match who {
        Who::Hero { .. } => (
            ramp::SKIN_R,
            ramp::CLOTH_BLUE,
            &[INK, NIGHT, DUSK, SLATE],
            &[INK, UMBER, BROWN, CLAY],
            ramp::HAIR,
        ),
        Who::Knight => (
            ramp::SKIN_R,
            ramp::METAL,
            &[DEEP, DUSK, STEEL, MIST],
            &[INK, NIGHT, DUSK, SLATE],
            ramp::METAL,
        ),
        Who::Sage => (
            ramp::SKIN_R,
            ramp::ROBE,
            ramp::ROBE,
            ramp::ROBE,
            ramp::BEARD,
        ),
    };

    let shoulder_y = -37.0 + up;
    let hip_y = -20.0 + pose.bob;
    let shoulder = |s: f32| r.p(s * 7.0 + lean, shoulder_y);
    let arm = |c: &mut Canvas, s: f32, hand: Vec2, bias: f32| {
        let sh = shoulder(s);
        let h = r.p(s * 8.0 + lean * 0.5 + hand.x, -23.0 + up + hand.y);
        let elbow = (sh + h) / 2.0 + vec2(s * side * 1.5, 0.0);
        let sleeve: &[u8] = if who == Who::Knight {
            ramp::METAL
        } else {
            tunic
        };
        c.limb(sh, elbow, 2.8, sleeve, bias, true);
        c.limb(
            elbow,
            h,
            2.4,
            if who == Who::Knight {
                ramp::METAL
            } else {
                sleeve
            },
            bias,
            true,
        );
        let glove: &[u8] = if who == Who::Knight {
            &[INK, NIGHT, DUSK, SLATE]
        } else {
            skin
        };
        c.blob(h, vec2(2.6, 2.6), glove, bias, false);
        h
    };
    let leg = |c: &mut Canvas, s: f32, foot: (f32, f32), bias: f32| {
        let hip = r.p(s * 3.5 + lean * 0.3, hip_y);
        let f = r.p(s * 3.5, -2.5) + r.fwd(foot.0) * vec2(side, 1.0) - vec2(0.0, foot.1);
        let knee = (hip + f) / 2.0 + vec2(side * (1.0 + foot.1 * 0.5), -foot.1 * 0.3);
        c.limb(hip, knee, 3.2, legs, bias, true);
        c.limb(knee, f, 3.0, legs, bias, true);
        c.blob(
            f + vec2(side * 1.0, 0.5),
            vec2(4.2, 3.0),
            boots,
            bias,
            false,
        );
    };

    // The sheathed sword, behind the body when facing the viewer.
    let sheath = |c: &mut Canvas| {
        let a = r.p(-8.0 + lean, -46.0 + up);
        let b = r.p(7.0, -21.0 + up);
        c.limb(a, b, 2.0, &[INK, UMBER, BROWN, CLAY], 0.0, false);
        c.limb(
            a,
            a + (a - b).normalize() * 4.0,
            1.6,
            ramp::GOLD,
            0.0,
            false,
        );
    };
    if let Who::Hero { armed: true } = who
        && pose.sword.is_none()
        && front
    {
        sheath(&mut c);
    }
    // The sage's staff stands on the near side.
    if who == Who::Sage && !front {
        let top = r.p(near * 13.0, -70.0 + up);
        c.limb(r.p(near * 13.0, 0.0), top, 1.8, ramp::WOOD, 0.0, false);
    }

    // Far limbs, a shade darker.
    let mut torch_top = None;
    if who != Who::Sage {
        if pose.torch {
            // Held up and forward, swinging a little with the walk.
            let h = arm(
                &mut c,
                -near,
                pose.hands[1] * 0.3 + vec2(-near * 5.0, -10.0),
                -0.35,
            );
            let top = h + vec2(-near * side * 2.0, -13.0);
            c.limb(h + vec2(0.0, 3.0), top, 1.4, ramp::WOOD, 0.0, false);
            c.blob(top, vec2(2.4, 1.8), &[INK, UMBER, BROWN], 0.0, false);
            torch_top = Some(c.px_at(top));
        } else {
            arm(&mut c, -near, pose.hands[1], -0.35);
        }
        leg(&mut c, -near, pose.feet[1], -0.35);
        leg(&mut c, near, pose.feet[0], 0.0);
    }

    // Body.
    match who {
        Who::Hero { .. } => {
            c.blob(
                r.p(lean * 0.8, -30.0 + up),
                vec2(8.5, 9.5),
                tunic,
                0.1,
                true,
            );
            let skirt = [
                r.p(-9.0 + lean * 0.5, -26.0 + up),
                r.p(9.0 + lean * 0.5, -26.0 + up),
                r.p(10.5, -16.0 + pose.bob),
                r.p(-10.5, -16.0 + pose.bob),
            ];
            robe(&mut c, &skirt, tunic, 0.1);
            for x in -9..=9 {
                let (px, py) = c.px_at(r.p(x as f32 + lean * 0.5, -26.0 + up));
                c.set(px, py, UMBER);
                c.set(px, py + 1, BROWN);
            }
            if front {
                let (bx, by) = c.px_at(r.p(2.0 + lean * 0.5, -26.0 + up));
                c.rect(bx - 1, by, 3, 2, AMBER);
            }
        }
        Who::Knight => {
            c.blob(
                r.p(lean * 0.8, -30.0 + up),
                vec2(9.5, 10.0),
                ramp::METAL,
                0.0,
                true,
            );
            if front {
                let tabard = [
                    r.p(-4.0 + lean * 0.6, -33.0 + up),
                    r.p(4.0 + lean * 0.6, -33.0 + up),
                    r.p(5.0, -14.0 + pose.bob),
                    r.p(-5.0, -14.0 + pose.bob),
                ];
                robe(&mut c, &tabard, ramp::SCARF, 0.0);
            }
            let belt = r.p(lean * 0.5, -22.0 + up);
            c.blob(belt, vec2(9.0, 2.0), &[UMBER, BROWN, CLAY], 0.0, false);
        }
        Who::Sage => {
            let body = [
                r.p(-8.0 + lean, -40.0 + up),
                r.p(8.0 + lean, -40.0 + up),
                r.p(14.0, -1.0),
                r.p(-13.0, -1.0),
            ];
            robe(&mut c, &body, ramp::ROBE, 0.15);
            // Hem and sash.
            for x in -12..=13 {
                let (px, py) = c.px_at(r.p(x as f32, -2.0));
                c.set(px, py, PLUM);
            }
            c.blob(
                r.p(lean, -25.0 + up),
                vec2(9.5, 1.6),
                ramp::GOLD,
                0.0,
                false,
            );
            arm(&mut c, -near, pose.hands[1], -0.35);
        }
    }

    if let Who::Hero { armed: true } = who
        && pose.sword.is_none()
        && !front
    {
        sheath(&mut c);
    }

    // Neck and head.
    let head = r.p(0.5 + lean, -50.0 + up);
    let (nx, ny) = c.px_at(head + vec2(-2.0, 7.0));
    c.rect(
        nx,
        ny,
        3,
        2,
        if who == Who::Knight { DUSK } else { SKIN_MID },
    );
    let face_x = 2.5;
    let face = r.p(face_x + lean, -48.0 + up);
    let eyes = |c: &mut Canvas| {
        if !front {
            return;
        }
        for ex in [0.0, 5.0] {
            let e = c.at(r.p(ex + lean, -49.0 + up));
            let (x, y) = (e.x.round() as i32, e.y.round() as i32);
            if pose.blink || pose.squint {
                c.hline(x, x + 1, y + 1, UMBER);
            } else {
                c.rect(x, y, 2, 2, INK);
                c.set(x, y, NIGHT);
            }
        }
    };
    match who {
        Who::Hero { .. } => {
            c.blob(head, vec2(8.5, 9.0), hair, 0.0, true);
            if front {
                c.blob(face, vec2(6.8, 7.2), skin, 0.25, false);
                // Fringe over the brow.
                c.blob(
                    r.p(1.5 + lean, -55.5 + up),
                    vec2(7.5, 3.4),
                    hair,
                    0.1,
                    false,
                );
                c.blob(
                    r.p(-5.0 + lean, -50.0 + up),
                    vec2(3.0, 5.5),
                    hair,
                    -0.2,
                    false,
                );
                eyes(&mut c);
                let (mx, my) = c.px_at(r.p(3.5 + lean, -44.5 + up));
                c.set(mx, my, if pose.squint { UMBER } else { BROWN });
            } else {
                c.blob(r.p(lean, -46.0 + up), vec2(6.5, 3.5), hair, -0.2, false);
            }
            // Tufts on top.
            for (tx, th) in [(-4.0, 3.0), (0.0, 4.5), (4.0, 3.0)] {
                let a = r.p(tx + lean, -57.0 + up);
                c.limb(a, a + vec2(side * -1.5, -th), 1.3, hair, 0.2, false);
            }
            // Scarf, its tail streaming behind.
            c.blob(
                r.p(lean, -41.0 + up),
                vec2(8.0, 3.0),
                ramp::SCARF,
                0.1,
                true,
            );
            let root = r.p(-5.0 + lean, -40.0 + up);
            let tip = r.p(-12.0 + lean - pose.wave * 0.5, -34.0 + up + pose.wave);
            c.limb(
                root,
                (root + tip) / 2.0 + vec2(0.0, -1.0),
                2.0,
                ramp::SCARF,
                0.0,
                false,
            );
            c.limb(
                (root + tip) / 2.0 + vec2(0.0, -1.0),
                tip,
                1.6,
                ramp::SCARF,
                -0.2,
                false,
            );
        }
        Who::Knight => {
            c.blob(head, vec2(9.0, 9.5), ramp::METAL, 0.05, true);
            if front {
                // Visor slit and breathing holes.
                for dx in -2..=6 {
                    let (vx, vy) = c.px_at(r.p(dx as f32 + lean, -50.0 + up));
                    c.set(vx, vy, INK);
                }
                let (vx, vy) = c.px_at(r.p(2.0 + lean, -49.0 + up));
                c.rect(vx, vy, 1, 3, INK);
            } else {
                let v = r.p(lean, -56.0 + up);
                c.limb(v, r.p(lean, -44.0 + up), 1.0, &[DUSK, SLATE], 0.0, false);
            }
            // Plume.
            let base = r.p(-1.0 + lean, -58.0 + up);
            let tip = r.p(-10.0 + lean - pose.wave, -54.0 + up + pose.wave * 0.5);
            c.limb(
                base,
                (base + tip) / 2.0 + vec2(0.0, -4.0),
                2.6,
                ramp::SCARF,
                0.2,
                false,
            );
            c.limb(
                (base + tip) / 2.0 + vec2(0.0, -4.0),
                tip,
                2.0,
                ramp::SCARF,
                0.0,
                false,
            );
        }
        Who::Sage => {
            c.blob(head, vec2(8.0, 8.5), skin, 0.2, true);
            if front {
                eyes(&mut c);
                // Beard down to the chest.
                c.blob(
                    r.p(2.0 + lean, -40.0 + up),
                    vec2(6.5, 9.0),
                    ramp::BEARD,
                    0.2,
                    true,
                );
                c.blob(
                    r.p(2.0 + lean, -45.5 + up),
                    vec2(7.5, 2.5),
                    ramp::BEARD,
                    0.3,
                    false,
                );
                let (nx, ny) = c.px_at(r.p(3.5 + lean, -46.5 + up));
                c.set(nx, ny, SKIN_MID);
            } else {
                c.blob(
                    r.p(lean, -45.0 + up),
                    vec2(7.5, 5.0),
                    ramp::BEARD,
                    0.0,
                    false,
                );
            }
            // A tall hat with a drooping tip.
            c.blob(
                r.p(lean, -55.0 + up),
                vec2(12.5, 3.0),
                ramp::CLOTH_BLUE,
                0.0,
                true,
            );
            let hat = [
                r.p(-8.0 + lean, -56.0 + up),
                r.p(8.0 + lean, -56.0 + up),
                r.p(-3.0 + lean - pose.wave * 0.3, -76.0 + up),
            ];
            robe(&mut c, &hat, ramp::CLOTH_BLUE, 0.1);
            let tip = r.p(-3.0 + lean - pose.wave * 0.3, -76.0 + up);
            c.limb(
                tip,
                tip + vec2(-side * 4.0, 3.0),
                1.4,
                ramp::CLOTH_BLUE,
                0.0,
                false,
            );
            c.blob(
                tip + vec2(-side * 5.0, 4.0),
                vec2(1.6, 1.6),
                ramp::GOLD,
                0.5,
                false,
            );
        }
    }

    // Knight's shield on the arm towards where it faces.
    if who == Who::Knight {
        let s = r.p(9.0 + lean, -28.0 + up + pose.hands[1].y * 0.3);
        c.blob(s, vec2(6.0, 8.0), ramp::WOOD, -0.1, true);
        c.blob(s + vec2(0.0, -0.5), vec2(2.5, 3.5), ramp::GOLD, 0.2, false);
    }

    // Near arm, with whatever it holds.
    match who {
        Who::Hero { .. } => {
            let hand = if let Some(angle) = pose.sword {
                let h = r.p(pose.hands[0].x, pose.hands[0].y);
                let sh = shoulder(near);
                let elbow = (sh + h) / 2.0 + vec2(0.0, 2.0);
                c.limb(sh, elbow, 2.8, tunic, 0.0, true);
                c.limb(elbow, h, 2.4, tunic, 0.0, true);
                let a = if front { angle } else { angle - 0.5 };
                let dir = vec2(a.cos() * side, a.sin());
                let tip = h + dir * 24.0;
                c.limb(h + dir * 3.0, tip, 1.6, ramp::METAL, 0.2, false);
                c.line(h + dir * 4.0, tip - dir * 2.0, WHITE);
                let guard = vec2(-dir.y, dir.x) * 4.0;
                c.limb(
                    h + dir * 3.0 - guard,
                    h + dir * 3.0 + guard,
                    1.3,
                    ramp::GOLD,
                    0.0,
                    false,
                );
                c.limb(
                    h - dir * 3.0,
                    h + dir * 2.0,
                    1.4,
                    &[UMBER, BROWN, CLAY],
                    0.0,
                    false,
                );
                c.blob(h, vec2(2.6, 2.6), skin, 0.0, false);
                if let Some((from, to)) = pose.arc {
                    slash(&mut fx, &r, from, to, front);
                }
                h
            } else {
                arm(&mut c, near, pose.hands[0], 0.05)
            };
            let _ = hand;
        }
        Who::Knight => {
            let h = arm(&mut c, near, pose.hands[0], 0.05);
            let top = h + vec2(side * 1.0, -34.0);
            c.limb(
                vec2(h.x - side, h.y + 16.0),
                top,
                1.4,
                ramp::WOOD,
                0.0,
                false,
            );
            let tip = [
                top + vec2(-3.0, 1.0),
                top + vec2(3.0, 1.0),
                top + vec2(0.0, -8.0),
            ];
            c.poly(&tip, ramp::METAL, vec3(-0.5, -0.5, 1.0), 0.0);
        }
        Who::Sage => {
            let h = arm(&mut c, near, pose.hands[0] + vec2(4.0, -4.0), 0.05);
            if front {
                let top = vec2(h.x, AY - 70.0 + up);
                c.limb(vec2(h.x, AY), top, 1.8, ramp::WOOD, 0.0, false);
                c.blob(h, vec2(2.6, 2.6), skin, 0.0, false);
            }
        }
    }
    if who == Who::Sage {
        let x = if front {
            r.p(near * 4.0 + 4.0, 0.0).x
        } else {
            r.p(near * 13.0, 0.0).x
        };
        let x = if front {
            // The staff is held in the near hand.
            let h = r.p(near * 8.0 + 4.0, -27.0 + up);
            h.x
        } else {
            x
        };
        let orb = vec2(x, AY - 73.0 + up);
        c.blob(orb, vec2(3.6, 3.6), ramp::WATER, 0.1, false);
    }

    c.finish();
    if who == Who::Sage {
        // The orb's sparkle, drawn after the outline.
        let x = if front {
            r.p(near * 8.0 + 4.0, 0.0).x
        } else {
            r.p(near * 13.0, 0.0).x
        };
        let (ox, oy) = fx.px_at(vec2(x, AY - 73.0 + up));
        let k = pose.wave.round() as i32;
        if k >= 1 {
            fx.set(ox - 1, oy - 2, WHITE);
            fx.set(ox + 2, oy - 4, if k == 2 { WHITE } else { CYAN });
        }
    }
    (c, fx, torch_top)
}

/// The sweep of the blade: hard bands, brightest at the leading edge.
fn slash(fx: &mut Canvas, r: &Rig, from: f32, to: f32, front: bool) {
    let off = if front { 0.0 } else { -0.5 };
    let centre = fx.at(r.p(1.0, -36.0));
    let k = fx.len(100.0) / 100.0;
    for y in 0..fx.h {
        for x in 0..fx.w {
            let d = vec2(x as f32 + 0.5, y as f32 + 0.5) - centre;
            let dist = d.length() / k;
            if !(17.0..=29.0).contains(&dist) {
                continue;
            }
            let a = (d.y).atan2(d.x * r.side) - off;
            if a < from || a > to {
                continue;
            }
            let t = (a - from) / (to - from).max(1e-3);
            let thick = 17.0 + 12.0 * t;
            if dist > thick {
                continue;
            }
            let col = if t > 0.75 {
                WHITE
            } else if t > 0.45 {
                MIST
            } else if dist > 21.0 {
                STEEL
            } else {
                continue;
            };
            fx.set(x, y, col);
        }
    }
}

fn add(b: &mut Builder, drawn: Drawn) -> Id {
    let (mut c, fx, _) = drawn;
    c.stamp(&fx, 0, 0);
    b.add(c, AX as i32, AY as i32)
}

/// Where each torch-carrying frame's flame sits, from the feet.
type Flames = Vec<(Id, (i32, i32))>;

/// Adds a frame, noting where its torch flame goes if it carries one.
fn put(b: &mut Builder, drawn: Drawn, flames: &mut Flames) -> Id {
    let top = drawn.2;
    let id = add(b, drawn);
    if let Some((x, y)) = top {
        flames.push((id, (x - AX as i32, y - AY as i32)));
    }
    id
}

/// The small flame of a carried torch: four frames, drawn one by one.
fn hand_flame(frame: usize) -> Canvas {
    let mut c = Canvas::new(14, 18);
    let (ax, ay) = (7.0, 15.0);
    let lean = [0.0, 1.0, 0.0, -1.0][frame % 4];
    let h = [9.0, 11.0, 8.0, 10.0][frame % 4];
    c.poly_fill(
        &[
            vec2(ax - 3.5, ay),
            vec2(ax + 3.5, ay),
            vec2(ax + 2.5, ay - h * 0.5),
            vec2(ax + lean * 1.5, ay - h),
            vec2(ax - 2.5, ay - h * 0.55),
        ],
        RED,
    );
    c.poly_fill(
        &[
            vec2(ax - 2.0, ay),
            vec2(ax + 2.5, ay),
            vec2(ax + lean, ay - h * 0.6),
        ],
        FLAME,
    );
    c.rect(ax as i32 - 1, ay as i32 - 3, 2, 2, YELLOW);
    c.outline(CRIMSON);
    if frame % 2 == 1 {
        c.set((ax + lean * 2.0) as i32, (ay - h - 2.0) as i32, AMBER);
    }
    c
}

fn idle_poses(wave_amp: f32) -> Vec<(Pose, f32)> {
    let base = Pose::default();
    let breathe = Pose {
        breath: 1.0,
        wave: wave_amp,
        ..base
    };
    let blink = Pose {
        blink: true,
        wave: wave_amp * 0.5,
        ..base
    };
    let mid = Pose {
        wave: wave_amp * 0.5,
        ..base
    };
    vec![
        (base, 0.45),
        (breathe, 0.5),
        (mid, 0.45),
        (breathe, 0.5),
        (base, 0.35),
        (blink, 0.12),
        (mid, 0.3),
    ]
}

fn walk_pose(i: usize, n: usize, stride: f32, lift: f32, lean: f32) -> Pose {
    let ph = i as f32 / n as f32 * TAU;
    let s = ph.sin();
    let lift_near = ph.cos().max(0.0) * lift;
    let lift_far = (-ph.cos()).max(0.0) * lift;
    Pose {
        bob: (s.abs() * 1.6).round(),
        lean,
        feet: [(s * stride, lift_near), (-s * stride, lift_far)],
        hands: [vec2(-s * stride * 0.7, -1.0), vec2(s * stride * 0.6, -1.0)],
        wave: (ph * 2.0).sin() * 1.5 + 1.0,
        ..Pose::default()
    }
}

fn walker(b: &mut Builder, who: Who, stride: f32, lift: f32, lean: f32, hold: f32) -> Walker {
    walker_with(b, who, (stride, lift, lean, hold), false, &mut Vec::new())
}

fn walker_with(
    b: &mut Builder,
    who: Who,
    (stride, lift, lean, hold): (f32, f32, f32, f32),
    torch: bool,
    flames: &mut Flames,
) -> Walker {
    let mut idle: [Anim; 4] = Default::default();
    let mut walk: [Anim; 4] = Default::default();
    for f in 0..4 {
        let mut frames = Vec::new();
        let mut holds = Vec::new();
        for (pose, h) in idle_poses(1.5) {
            let pose = Pose { torch, ..pose };
            frames.push(put(b, draw(who, f, &pose), flames));
            holds.push(h);
        }
        idle[f] = Anim::new(frames, holds);
        let n = 8;
        let frames = (0..n)
            .map(|i| {
                let pose = Pose {
                    torch,
                    ..walk_pose(i, n, stride, lift, lean)
                };
                put(b, draw(who, f, &pose), flames)
            })
            .collect();
        walk[f] = Anim::even(frames, hold);
    }
    Walker { idle, walk }
}

/// The swing: wind-up, two sweeping frames, the strike held a beat longer,
/// then recovery. Holds add up to the game's swing time.
fn swing(b: &mut Builder, f: usize, torch: bool, flames: &mut Flames) -> Anim {
    type Swing = (f32, Vec2, f32, Option<(f32, f32)>, f32);
    let poses: [Swing; 5] = [
        (-2.5, vec2(-3.0, -45.0), -1.5, None, 0.035),
        (-1.5, vec2(3.0, -46.0), 0.0, Some((-2.4, -1.5)), 0.035),
        (-0.4, vec2(10.0, -38.0), 2.0, Some((-2.2, -0.4)), 0.045),
        (0.7, vec2(11.0, -30.0), 3.0, Some((-1.2, 0.7)), 0.095),
        (1.2, vec2(8.0, -27.0), 1.0, None, 0.05),
    ];
    let mut frames = Vec::new();
    let mut holds = Vec::new();
    for (k, (angle, hand, lean, arc, hold)) in poses.into_iter().enumerate() {
        let pose = Pose {
            lean,
            bob: if k >= 2 { 1.0 } else { 0.0 },
            feet: [(3.0, 0.0), (-3.0, 0.0)],
            hands: [hand, vec2(-4.0, -2.0)],
            sword: Some(angle),
            arc,
            wave: 1.0 + k as f32 * 0.5,
            torch,
            ..Pose::default()
        };
        frames.push(put(b, draw(Who::Hero { armed: true }, f, &pose), flames));
        holds.push(hold);
    }
    Anim::new(frames, holds)
}

pub fn hero(b: &mut Builder) -> HeroArt {
    let gait = (7.0, 4.0, 1.5, 0.0625);
    let mut flames = Vec::new();
    let plain = walker_with(b, Who::Hero { armed: false }, gait, false, &mut flames);
    let armed = walker_with(b, Who::Hero { armed: true }, gait, false, &mut flames);
    let lit = walker_with(b, Who::Hero { armed: true }, gait, true, &mut flames);
    let attack: [Anim; 4] = std::array::from_fn(|f| swing(b, f, false, &mut flames));
    let lit_attack: [Anim; 4] = std::array::from_fn(|f| swing(b, f, true, &mut flames));
    let mut hurt_with = |torch: bool| -> [Id; 4] {
        std::array::from_fn(|f| {
            let pose = Pose {
                lean: -3.0,
                bob: 1.0,
                squint: true,
                feet: [(-2.0, 0.0), (2.0, 1.0)],
                hands: [vec2(-3.0, -9.0), vec2(-2.0, -8.0)],
                wave: 3.0,
                torch,
                ..Pose::default()
            };
            put(b, draw(Who::Hero { armed: true }, f, &pose), &mut flames)
        })
    };
    let hurt = hurt_with(false);
    let lit_hurt = hurt_with(true);
    let flame_frames = (0..4).map(|k| b.add_glow(hand_flame(k), 7, 15)).collect();
    let flame = Anim::even(flame_frames, 0.09);
    // Outlines for seeing the hero behind walls.
    let mut ids: Vec<Id> = Vec::new();
    for w in [&plain, &armed, &lit] {
        for f in 0..4 {
            ids.extend(&w.idle[f].frames);
            ids.extend(&w.walk[f].frames);
        }
    }
    for f in 0..4 {
        ids.extend(&attack[f].frames);
        ids.extend(&lit_attack[f].frames);
        ids.push(hurt[f]);
        ids.push(lit_hurt[f]);
    }
    ids.sort();
    ids.dedup();
    let edges = ids
        .into_iter()
        .map(|id| {
            let e = b.canvas(id).edge(MIST);
            (id, b.add(e, AX as i32, AY as i32))
        })
        .collect();
    HeroArt {
        plain,
        armed,
        attack,
        hurt,
        lit,
        lit_attack,
        lit_hurt,
        flame,
        flames,
        edges,
    }
}

pub fn knight(b: &mut Builder) -> Walker {
    walker(b, Who::Knight, 5.0, 2.5, 0.5, 0.1)
}

/// The sage faces right or left; idles with breath, blinks and a
/// twinkling staff.
pub fn sage(b: &mut Builder) -> [Anim; 2] {
    std::array::from_fn(|f| {
        let mut frames = Vec::new();
        let mut holds = Vec::new();
        for (k, (mut pose, h)) in idle_poses(0.0).into_iter().enumerate() {
            pose.wave = [0.0, 1.0, 2.0, 1.0, 0.0, 0.0, 1.0][k];
            frames.push(add(b, draw(Who::Sage, f, &pose)));
            holds.push(h * 1.3);
        }
        Anim::new(frames, holds)
    })
}
