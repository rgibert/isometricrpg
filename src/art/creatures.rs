//! Slimes, bats and the Warden of the Heart.

use super::{Anim, Builder, Id};
use crate::canvas::Canvas;
use crate::palette::{ramp, *};
use macroquad::math::{Vec2, vec2, vec3};
use std::f32::consts::TAU;

pub struct SlimeArt {
    pub idle: [Anim; 2],
    pub crouch: [Id; 2],
    pub air: [Id; 2],
}

pub struct BatArt {
    pub fly: [Anim; 2],
}

pub struct BossArt {
    pub idle: [Anim; 2],
    pub walk: [Anim; 2],
    pub windup: [Anim; 2],
    pub charge: [Anim; 2],
    pub stunned: [Anim; 2],
    pub volley: [Anim; 2],
    /// Each body frame's glowing heart and eyes, drawn over it.
    pub glow: Vec<(Id, Id)>,
}

impl BossArt {
    pub fn glow_of(&self, id: Id) -> Option<Id> {
        self.glow.iter().find(|(f, _)| *f == id).map(|(_, g)| *g)
    }
}

fn side_of(f: usize) -> f32 {
    if f == 0 { 1.0 } else { -1.0 }
}

// ------------------------------------------------------------------ slime

fn slime_frame(side: f32, rx: f32, ry: f32, eyes_open: bool) -> Canvas {
    let mut c = Canvas::new(48, 44);
    let (ax, ay) = (24.0, 40.0);
    let centre = vec2(ax, ay - ry);
    c.blob(centre, vec2(rx, ry), ramp::SLIME, 0.15, false);
    // Flat bottom where it sits.
    for x in (ax - rx + 2.0) as i32..(ax + rx - 1.0) as i32 {
        c.set(x, ay as i32 - 1, PLUM);
    }
    // A darker core and a glossy highlight.
    c.blob(
        centre + vec2(side * 2.0, ry * 0.3),
        vec2(rx * 0.35, ry * 0.3),
        &[PLUM, MAGENTA],
        0.0,
        false,
    );
    let hl = centre + vec2(-rx * 0.45, -ry * 0.5);
    c.rect(hl.x as i32, hl.y as i32, 3, 2, WHITE);
    c.set(hl.x as i32 + 4, hl.y as i32 + 1, CREAM);
    // Eyes, looking the way it faces.
    for ex in [-1.0, 4.5] {
        let e = centre + vec2(side * (ex + 1.5), -1.0);
        let (x, y) = (e.x as i32, e.y as i32);
        if eyes_open {
            c.rect(x, y, 2, 4, INK);
            c.set(x, y, NIGHT);
        } else {
            c.hline(x, x + 1, y + 2, INK);
        }
    }
    c.finish();
    c
}

pub fn slime(b: &mut Builder) -> SlimeArt {
    let (ax, ay) = (24, 40);
    let idle = std::array::from_fn(|f| {
        let s = side_of(f);
        let shapes = [
            (12.0, 10.0, true),
            (12.5, 9.5, true),
            (13.0, 9.0, true),
            (12.5, 9.5, true),
            (12.0, 10.0, false),
        ];
        let holds = vec![0.18, 0.14, 0.18, 0.14, 0.1];
        let frames = shapes
            .iter()
            .map(|&(rx, ry, o)| b.add(slime_frame(s, rx, ry, o), ax, ay))
            .collect();
        Anim::new(frames, holds)
    });
    let crouch = std::array::from_fn(|f| b.add(slime_frame(side_of(f), 14.5, 7.5, true), ax, ay));
    let air = std::array::from_fn(|f| b.add(slime_frame(side_of(f), 10.0, 12.5, true), ax, ay));
    SlimeArt { idle, crouch, air }
}

// ------------------------------------------------------------------ bat

fn bat_frame(side: f32, tip_y: f32) -> Canvas {
    let mut c = Canvas::new(64, 44);
    let (cx, cy) = (32.0, 22.0);
    for s in [-1.0f32, 1.0] {
        let fold = (tip_y - cy) * 0.5;
        let wing = [
            vec2(cx + s * 3.0, cy - 3.0),
            vec2(cx + s * 14.0, cy - 6.0 + fold * 0.6),
            vec2(cx + s * 27.0, tip_y),
            vec2(cx + s * 21.0, tip_y + 5.0),
            vec2(cx + s * 16.0, cy + 2.0 + fold * 0.5),
            vec2(cx + s * 10.0, cy + 5.0 + fold * 0.3),
            vec2(cx + s * 4.0, cy + 3.0),
        ];
        let n = vec3(-s * 0.3, -0.3 - (cy - tip_y) * 0.03, 1.0);
        c.poly(&wing, ramp::BAT, n, if s < 0.0 { 0.0 } else { -0.2 });
        // Finger bones.
        c.line(wing[0], wing[2], NIGHT);
        c.line(wing[1], wing[3], NIGHT);
    }
    c.blob(vec2(cx, cy), vec2(5.5, 6.0), ramp::BAT, 0.2, false);
    for s in [-1.0f32, 1.0] {
        let ear = [
            vec2(cx + s * 1.5, cy - 4.0),
            vec2(cx + s * 5.0, cy - 5.0),
            vec2(cx + s * 4.0, cy - 11.0),
        ];
        c.poly(&ear, ramp::BAT, vec3(-0.4, -0.4, 1.0), 0.1);
    }
    let e = vec2(cx + side * 1.5, cy - 1.0);
    c.set(e.x as i32 - 2, e.y as i32, RED);
    c.set(e.x as i32 + 1, e.y as i32, RED);
    c.set(e.x as i32 - 1, e.y as i32 + 3, CREAM);
    c.set(e.x as i32 + 1, e.y as i32 + 3, CREAM);
    c.finish();
    c
}

pub fn bat(b: &mut Builder) -> BatArt {
    let fly = std::array::from_fn(|f| {
        let s = side_of(f);
        let frames = [4.0, 14.0, 30.0, 18.0]
            .iter()
            .map(|&t| b.add(bat_frame(s, t), 32, 26))
            .collect();
        Anim::new(frames, vec![0.07, 0.05, 0.07, 0.05])
    });
    BatArt { fly }
}

// ------------------------------------------------------------------ boss

#[derive(Clone, Copy, Default)]
struct BossPose {
    crouch: f32,
    lean: f32,
    stride: f32,
    arm_near: Vec2,
    arm_far: Vec2,
    head_drop: f32,
    awake: bool,
    spread: f32,
    thorns: bool,
    stars: Option<f32>,
    shake: f32,
    pulse: bool,
}

const BW: i32 = 176;
const BH: i32 = 164;
const BAX: f32 = 88.0;
const BAY: f32 = 156.0;

const BARK: &[u8] = &[INK, UMBER, BROWN, CLAY, TAN];
const MOSS: &[u8] = ramp::FOLIAGE;

fn boss_frame(side: f32, p: &BossPose) -> (Canvas, Canvas) {
    let mut c = Canvas::new(BW, BH);
    let mut glow = Canvas::new(BW, BH);
    let at = |x: f32, y: f32| vec2(BAX + (x + p.shake) * side, BAY + y);
    let cr = p.crouch;
    let lean = p.lean;

    // Far arm and leg.
    let far_sh = at(20.0 + lean, -88.0 + cr);
    let far_hand = at(36.0 + lean + p.arm_far.x, -8.0 + p.arm_far.y);
    let far_el = (far_sh + far_hand) / 2.0 + vec2(side * 8.0, -4.0);
    c.limb(far_sh, far_el, 8.0, BARK, -0.4, true);
    c.limb(far_el, far_hand, 7.0, BARK, -0.4, true);
    c.blob(far_hand, vec2(10.0, 7.0), BARK, -0.4, true);
    c.limb(
        at(12.0 + lean * 0.5, -40.0 + cr),
        at(14.0 - p.stride, -6.0),
        9.0,
        BARK,
        -0.4,
        true,
    );
    c.blob(at(16.0 - p.stride, -5.0), vec2(13.0, 6.0), BARK, -0.4, true);
    // Near leg.
    c.limb(
        at(-12.0 + lean * 0.5, -40.0 + cr),
        at(-12.0 + p.stride, -6.0),
        9.5,
        BARK,
        0.0,
        true,
    );
    c.blob(at(-10.0 + p.stride, -5.0), vec2(14.0, 6.0), BARK, 0.0, true);

    // Thorns on the back when it fires them.
    if p.thorns {
        for k in 0..7 {
            let a = -2.6 + k as f32 * 0.32;
            let base = at(lean - 6.0 + a.cos() * 26.0, -70.0 + cr + a.sin() * 28.0);
            let tip = base + vec2(a.cos() * side, a.sin()) * (14.0 + (k % 2) as f32 * 6.0);
            c.limb(base, tip, 2.5, &[DEEP, PINE, GREEN], 0.0, false);
            c.set(tip.x as i32, tip.y as i32, CREAM);
        }
    }

    // Body: a barrel of bark plates.
    let body = at(lean, -68.0 + cr);
    c.blob(body, vec2(34.0, 32.0), BARK, 0.05, true);
    for k in -3..=3 {
        let x = k as f32 * 9.0;
        let mut prev = body + vec2(x * side, -26.0 + (k as f32).abs() * 3.0);
        for s in 1..=6 {
            let y = -26.0 + s as f32 * 9.0;
            let wob = ((k * 7 + s * 3) % 5) as f32 - 2.0;
            let next = body + vec2((x * (1.0 - (y / 40.0).powi(2) * 0.3) + wob * 0.6) * side, y);
            if c.filled(next.x as i32, next.y as i32) {
                c.line(prev, next, UMBER);
            }
            prev = next;
        }
    }
    // Moss on the shoulders.
    c.blob(
        at(-14.0 + lean, -94.0 + cr),
        vec2(14.0, 7.0),
        MOSS,
        0.2,
        true,
    );
    c.blob(
        at(14.0 + lean, -96.0 + cr),
        vec2(13.0, 6.0),
        MOSS,
        0.3,
        true,
    );
    for k in 0..6 {
        let d = at(-24.0 + lean + k as f32 * 9.0, -90.0 + cr);
        c.limb(
            d,
            d + vec2(0.0, 4.0 + (k % 3) as f32 * 3.0),
            1.2,
            MOSS,
            0.0,
            false,
        );
    }

    // The heart in a crack in its chest.
    let core = at(10.0 + lean, -66.0 + cr);
    let core_r = if p.pulse {
        vec2(7.0, 9.0)
    } else {
        vec2(6.0, 8.0)
    };
    c.blob(core, core_r + vec2(3.0, 3.0), &[INK, UMBER], 0.0, false);
    let mut core_c = Canvas::new(BW, BH);
    core_c.blob(
        core,
        core_r,
        &[CRIMSON, HOT, RED, FLAME, YELLOW],
        0.3,
        false,
    );
    glow.stamp(&core_c, 0, 0);

    // Head, thrust forward, with antlers.
    let head = at(30.0 + lean, -88.0 + cr + p.head_drop);
    for (dx, h) in [(-6.0, 30.0), (6.0, 24.0)] {
        let base = head + vec2(dx * side, -8.0);
        let top = base + vec2(-side * 8.0, -h);
        c.limb(base, top, 3.0, BARK, 0.2, false);
        let mid = (base + top) / 2.0;
        c.limb(mid, mid + vec2(side * 9.0, -8.0), 2.2, BARK, 0.2, false);
        c.limb(top, top + vec2(-side * 6.0, -4.0), 1.8, BARK, 0.2, false);
    }
    c.blob(head, vec2(15.0, 12.0), BARK, 0.1, true);
    c.blob(
        head + vec2(side * 2.0, -6.0),
        vec2(13.0, 4.0),
        BARK,
        0.35,
        false,
    );
    // Jaw line.
    for k in 0..9 {
        let m = head + vec2(side * (2.0 + k as f32 * 1.4), 5.0 + (k % 2) as f32);
        c.set(m.x as i32, m.y as i32, INK);
    }
    let eye_col: &[u8] = if p.awake {
        &[FLAME, AMBER, YELLOW]
    } else {
        &[UMBER, BROWN]
    };
    for dx in [4.0, 11.0] {
        let e = head + vec2(side * dx, -2.0);
        c.rect(e.x as i32 - 1, e.y as i32, 4, 2, INK);
        if p.awake {
            glow.rect(e.x as i32 - 1, e.y as i32, 3, 2, eye_col[1]);
            glow.set(e.x as i32, e.y as i32, eye_col[2]);
        } else {
            c.hline(e.x as i32 - 1, e.x as i32 + 1, e.y as i32 + 1, eye_col[0]);
        }
    }

    // Near arm, over the body.
    let sh = at(-20.0 + lean - p.spread, -86.0 + cr);
    let hand = at(
        -4.0 + lean + p.arm_near.x - p.spread * 1.5,
        -8.0 + p.arm_near.y,
    );
    let el = (sh + hand) / 2.0 + vec2(-side * 10.0, -2.0);
    c.limb(sh, el, 9.0, BARK, 0.1, true);
    c.limb(el, hand, 8.0, BARK, 0.1, true);
    c.blob(hand, vec2(11.0, 8.0), BARK, 0.1, true);
    for k in 0..3 {
        let base = hand + vec2(side * (4.0 + k as f32 * 3.5), 4.0);
        c.limb(
            base,
            base + vec2(side * 3.0, 4.0),
            1.6,
            &[INK, MIST, WHITE],
            0.3,
            false,
        );
    }

    c.finish();
    if let Some(t) = p.stars {
        for k in 0..3 {
            let a = t + k as f32 * TAU / 3.0;
            let s = head + vec2(a.cos() * 18.0, -20.0 + a.sin() * 6.0);
            let (x, y) = (s.x as i32, s.y as i32);
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                glow.set(
                    x + dx,
                    y + dy,
                    if dx == 0 && dy == 0 { WHITE } else { YELLOW },
                );
            }
        }
    }
    (c, glow)
}

pub fn boss(b: &mut Builder) -> BossArt {
    let mut glow = Vec::new();
    let mut add = |b: &mut Builder, s: f32, p: BossPose| -> Id {
        let (body, g) = boss_frame(s, &p);
        let id = b.add(body, BAX as i32, BAY as i32);
        let gid = b.add_glow(g, BAX as i32, BAY as i32);
        glow.push((id, gid));
        id
    };
    let mut anims = |b: &mut Builder, poses: &[(BossPose, f32)]| -> [Anim; 2] {
        std::array::from_fn(|f| {
            let s = side_of(f);
            let frames = poses.iter().map(|(p, _)| add(b, s, *p)).collect();
            Anim::new(frames, poses.iter().map(|(_, h)| *h).collect())
        })
    };
    let rest = BossPose {
        crouch: 10.0,
        head_drop: 8.0,
        ..BossPose::default()
    };
    let idle = anims(
        b,
        &[
            (rest, 0.9),
            (
                BossPose {
                    crouch: 11.0,
                    ..rest
                },
                0.7,
            ),
            (
                BossPose {
                    crouch: 11.0,
                    head_drop: 9.0,
                    ..rest
                },
                0.7,
            ),
        ],
    );
    let walk_poses: Vec<(BossPose, f32)> = (0..6)
        .map(|i| {
            let ph = i as f32 / 6.0 * TAU;
            (
                BossPose {
                    awake: true,
                    crouch: (ph.sin().abs() * 3.0).round(),
                    lean: 2.0,
                    stride: ph.sin() * 8.0,
                    arm_near: vec2(-ph.sin() * 7.0, -(ph.cos().max(0.0) * 6.0)),
                    arm_far: vec2(ph.sin() * 7.0, -((-ph.cos()).max(0.0) * 6.0)),
                    pulse: i % 3 == 0,
                    ..BossPose::default()
                },
                0.11,
            )
        })
        .collect();
    let walk = anims(b, &walk_poses);
    let wind = BossPose {
        awake: true,
        crouch: 9.0,
        lean: -4.0,
        arm_near: vec2(-12.0, -2.0),
        arm_far: vec2(-14.0, -2.0),
        pulse: true,
        ..BossPose::default()
    };
    let windup = anims(
        b,
        &[
            (wind, 0.06),
            (
                BossPose {
                    shake: 1.0,
                    pulse: false,
                    ..wind
                },
                0.06,
            ),
        ],
    );
    let lunge = BossPose {
        awake: true,
        crouch: 6.0,
        lean: 10.0,
        head_drop: 8.0,
        arm_near: vec2(-16.0, -10.0),
        arm_far: vec2(-14.0, -12.0),
        pulse: true,
        ..BossPose::default()
    };
    let charge = anims(
        b,
        &[
            (
                BossPose {
                    stride: 9.0,
                    ..lunge
                },
                0.08,
            ),
            (
                BossPose {
                    stride: -9.0,
                    pulse: false,
                    ..lunge
                },
                0.08,
            ),
        ],
    );
    let dazed = BossPose {
        crouch: 14.0,
        lean: -6.0,
        head_drop: 14.0,
        arm_near: vec2(-6.0, 0.0),
        arm_far: vec2(4.0, 0.0),
        pulse: true,
        ..BossPose::default()
    };
    let stunned = anims(
        b,
        &[
            (
                BossPose {
                    stars: Some(0.0),
                    ..dazed
                },
                0.12,
            ),
            (
                BossPose {
                    stars: Some(TAU / 9.0),
                    head_drop: 15.0,
                    ..dazed
                },
                0.12,
            ),
            (
                BossPose {
                    stars: Some(TAU * 2.0 / 9.0),
                    pulse: false,
                    ..dazed
                },
                0.12,
            ),
        ],
    );
    let rear = BossPose {
        awake: true,
        crouch: -4.0,
        lean: -3.0,
        spread: 8.0,
        arm_near: vec2(-6.0, -40.0),
        arm_far: vec2(4.0, -44.0),
        thorns: true,
        pulse: true,
        ..BossPose::default()
    };
    let volley = anims(
        b,
        &[
            (rear, 0.1),
            (
                BossPose {
                    crouch: -5.0,
                    pulse: false,
                    ..rear
                },
                0.1,
            ),
        ],
    );
    BossArt {
        idle,
        walk,
        windup,
        charge,
        stunned,
        volley,
        glow,
    }
}
