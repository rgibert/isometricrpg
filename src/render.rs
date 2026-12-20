//! Drawing. The world is drawn into a low-resolution render target and
//! scaled up with nearest filtering for a crisp pixel look; touch controls
//! are drawn on top at full resolution.

use crate::game::{BossPhase, Enemy, EnemyKind, Level, Mode, Pickup, PickupKind, Player, World};
use crate::input::{self, Controls};
use crate::iso::{self, BLOCK_H, TILE_H, TILE_W};
use crate::map::{Map, MapKind, Tile, tile_center};
use macroquad::prelude::*;

/// Virtual screen height in pixels; the width follows the window's shape.
pub const VH: f32 = 240.0;
pub const FONT: u16 = 16;

const INK: Color = Color::new(0.06, 0.06, 0.1, 1.0);

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}

fn shade(c: Color, k: f32) -> Color {
    Color::new(
        (c.r * k).min(1.0),
        (c.g * k).min(1.0),
        (c.b * k).min(1.0),
        c.a,
    )
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn hash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

fn hashf(x: i32, y: i32, salt: u32) -> f32 {
    (hash(x.wrapping_add(salt as i32 * 7919), y) % 1000) as f32 / 1000.0
}

fn quad(a: Vec2, b: Vec2, c: Vec2, d: Vec2, color: Color) {
    draw_triangle(a, b, c, color);
    draw_triangle(a, c, d, color);
}

/// Whole-number scale of the pixel font that stands in for a requested
/// size, so text of every size stays on the pixel grid.
fn text_scale(size: u16) -> f32 {
    match size {
        0..=17 => 1.0,
        18..=39 => 2.0,
        _ => 4.0,
    }
}

/// Text in the pixel font, with its baseline at `y`.
pub fn text(s: &str, x: f32, y: f32, size: u16, color: Color) {
    crate::font::draw(s, x.round(), y.round(), text_scale(size), color);
}

pub fn text_width(s: &str, size: u16) -> f32 {
    crate::font::width(s, text_scale(size))
}

/// Text with a drop shadow one font pixel deep.
pub fn text_shadow(s: &str, x: f32, y: f32, size: u16, color: Color) {
    let d = text_scale(size);
    text(s, x + d, y + d, size, INK);
    text(s, x, y, size, color);
}

pub fn text_centered(s: &str, cx: f32, y: f32, size: u16, color: Color) {
    text_shadow(s, cx - text_width(s, size) / 2.0, y, size, color);
}

pub fn wrap(s: &str, max_w: f32, size: u16) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if text_width(&candidate, size) > max_w && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

pub struct Renderer {
    target: RenderTarget,
    pub vw: f32,
    cam: Vec2,
    origin: Vec2,
    vignette: Texture2D,
    banner: Option<(String, f32)>,
    last_level: Option<Level>,
    time: f32,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Self {
        let vw = Self::virtual_width();
        let target = Self::make_target(vw);
        Renderer {
            target,
            vw,
            cam: Vec2::ZERO,
            origin: Vec2::ZERO,
            vignette: make_vignette(),
            banner: None,
            last_level: None,
            time: 0.0,
        }
    }

    fn virtual_width() -> f32 {
        let aspect = screen_width() / screen_height().max(1.0);
        (VH * aspect).round().clamp(240.0, 640.0)
    }

    fn make_target(vw: f32) -> RenderTarget {
        let t = render_target(vw as u32, VH as u32);
        t.texture.set_filter(FilterMode::Nearest);
        t
    }

    /// Starts drawing into the virtual screen.
    pub fn begin(&mut self, dt: f32) {
        self.time += dt;
        let vw = Self::virtual_width();
        if vw != self.vw {
            self.vw = vw;
            self.target = Self::make_target(vw);
        }
        set_camera(&Camera2D {
            target: vec2(self.vw / 2.0, VH / 2.0),
            zoom: vec2(2.0 / self.vw, 2.0 / VH),
            render_target: Some(self.target.clone()),
            ..Default::default()
        });
        clear_background(BLACK);
    }

    /// Scales the virtual screen up to the window.
    pub fn present(&self) {
        set_default_camera();
        clear_background(BLACK);
        draw_texture_ex(
            &self.target.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                ..Default::default()
            },
        );
    }

    /// Converts a window position to virtual-screen pixels.
    pub fn to_virtual(&self, p: Vec2) -> Vec2 {
        vec2(p.x / screen_width() * self.vw, p.y / screen_height() * VH)
    }

    /// Snaps the camera to a point, e.g. when a level starts.
    pub fn look_at(&mut self, p: Vec2) {
        self.cam = p;
    }

    fn sp(&self, p: Vec2) -> Vec2 {
        let s = iso::to_screen(p) - self.origin;
        vec2(s.x.round(), s.y.round())
    }

    // ---------------------------------------------------------------- world

    /// The world without its hero or level banner, for the title screen.
    pub fn draw_world_backdrop(&mut self, w: &World, dt: f32) {
        self.last_level = None;
        self.draw_world_inner(w, dt, false);
    }

    pub fn draw_world(&mut self, w: &World, dt: f32) {
        self.draw_world_inner(w, dt, true);
    }

    fn draw_world_inner(&mut self, w: &World, dt: f32, with_player: bool) {
        if with_player && self.last_level != Some(w.level) {
            self.last_level = Some(w.level);
            self.cam = w.player.pos;
            let name = match w.level {
                Level::Overworld => "Thornvale",
                Level::Dungeon => "The Sunken Ruins",
            };
            self.banner = Some((name.to_string(), 0.0));
        }
        let follow = (dt * 8.0).min(1.0);
        self.cam += (w.player.pos - self.cam) * follow;
        let mut shake = Vec2::ZERO;
        if w.shake > 0.0 {
            let k = w.shake * 10.0;
            shake = vec2((w.time * 71.0).sin() * k, (w.time * 53.0).cos() * k * 0.6);
        }
        self.origin = iso::to_screen(self.cam) - vec2(self.vw / 2.0, VH / 2.0 + 8.0) + shake;
        self.origin = self.origin.round();

        let map = &w.stage().map;
        let bg = match map.kind {
            MapKind::Overworld => rgb(24, 52, 34),
            MapKind::Dungeon => rgb(8, 8, 14),
        };
        clear_background(bg);

        let (x0, x1, y0, y1) = self.visible_range(map);
        // Ground.
        for y in y0..=y1 {
            for x in x0..=x1 {
                if map.kind == MapKind::Dungeon && !map.in_bounds(x, y) {
                    continue;
                }
                self.draw_ground(map, x, y);
            }
        }

        // Tall things and actors, back to front.
        enum Item<'a> {
            Tile(i32, i32, Tile),
            Player(&'a Player),
            Enemy(&'a Enemy),
            Pickup(&'a Pickup),
            Sage(Vec2),
            Thorn(Vec2, Vec2),
        }
        let mut items: Vec<(f32, Item)> = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                if map.kind == MapKind::Dungeon && !map.in_bounds(x, y) {
                    continue;
                }
                let t = map.get(x, y);
                if t.is_tall() {
                    items.push((x as f32 + y as f32 + 1.0, Item::Tile(x, y, t)));
                }
            }
        }
        let stage = w.stage();
        let show_player = with_player && !matches!(w.mode, Mode::GameOver { .. });
        if show_player {
            items.push((iso::depth(w.player.pos), Item::Player(&w.player)));
        }
        for e in &stage.enemies {
            items.push((iso::depth(e.pos), Item::Enemy(e)));
        }
        for p in &stage.pickups {
            items.push((iso::depth(p.pos), Item::Pickup(p)));
        }
        for n in &stage.npcs {
            items.push((iso::depth(n.pos), Item::Sage(n.pos)));
        }
        for p in &stage.projectiles {
            items.push((iso::depth(p.pos), Item::Thorn(p.pos, p.vel)));
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Shadows go down first so nothing casts onto a wall in front.
        for (_, item) in &items {
            match item {
                Item::Player(p) => self.shadow(p.pos, 5.0),
                Item::Enemy(e) => {
                    let r = if e.kind == EnemyKind::Boss { 18.0 } else { 5.0 };
                    self.shadow(e.pos, r * (1.0 - e.z * 0.5).max(0.4));
                }
                Item::Pickup(p) => self.shadow(p.pos, 3.0),
                Item::Sage(p) => self.shadow(*p, 5.0),
                _ => {}
            }
        }
        for (_, item) in &items {
            match item {
                Item::Tile(x, y, t) => self.draw_tall(map, *x, *y, *t),
                Item::Player(p) => self.draw_player(p, 1.0),
                Item::Enemy(e) => self.draw_enemy(e),
                Item::Pickup(p) => self.draw_pickup(p),
                Item::Sage(p) => self.draw_sage(*p, w),
                Item::Thorn(p, v) => self.draw_thorn(*p, *v),
            }
        }
        // A faint silhouette shows the hero through walls in front of them.
        if show_player {
            self.draw_player(&w.player, 0.3);
        }
        for p in &w.particles {
            let s = self.sp(p.pos) - vec2(0.0, p.z * 16.0);
            let a = (p.life / p.max_life).clamp(0.0, 1.0);
            draw_rectangle(s.x, s.y, p.size, p.size, with_alpha(p.color, a));
        }

        // Lighting.
        let ps = self.sp(w.player.pos) - vec2(0.0, 8.0);
        let (size, alpha) = match map.kind {
            MapKind::Overworld => (self.vw * 2.6, 0.55),
            MapKind::Dungeon => (self.vw * 1.25, 1.0),
        };
        draw_texture_ex(
            &self.vignette,
            ps.x - size / 2.0,
            ps.y - size / 2.0,
            Color::new(1.0, 1.0, 1.0, alpha),
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                ..Default::default()
            },
        );
        // Past the texture's edge it is fully dark.
        let edge = Color::new(0.0, 0.0, 0.03, 0.92 * alpha);
        let (lx, ty) = (ps.x - size / 2.0, ps.y - size / 2.0);
        let (rx, by) = (lx + size, ty + size);
        draw_rectangle(0.0, 0.0, self.vw, ty.max(0.0), edge);
        draw_rectangle(0.0, by, self.vw, (VH - by).max(0.0), edge);
        draw_rectangle(0.0, ty, lx.max(0.0), size, edge);
        draw_rectangle(rx, ty, (self.vw - rx).max(0.0), size, edge);
        if map.kind == MapKind::Dungeon {
            self.draw_torch_light(map, x0, x1, y0, y1);
        }
    }

    fn visible_range(&self, map: &Map) -> (i32, i32, i32, i32) {
        let corners = [
            vec2(0.0, 0.0),
            vec2(self.vw, 0.0),
            vec2(0.0, VH),
            vec2(self.vw, VH),
        ];
        let mut lo = vec2(f32::MAX, f32::MAX);
        let mut hi = vec2(f32::MIN, f32::MIN);
        for c in corners {
            let wp = iso::to_world(c + self.origin);
            lo = lo.min(wp);
            hi = hi.max(wp);
        }
        let margin = 3;
        let clamp_x = |v: i32| v.clamp(-12, map.w + 12);
        let clamp_y = |v: i32| v.clamp(-12, map.h + 12);
        (
            clamp_x(lo.x.floor() as i32 - margin),
            clamp_x(hi.x.ceil() as i32 + margin),
            clamp_y(lo.y.floor() as i32 - margin),
            clamp_y(hi.y.ceil() as i32 + margin + 2),
        )
    }

    fn corners(&self, x: i32, y: i32, lift: f32) -> [Vec2; 4] {
        let (fx, fy) = (x as f32, y as f32);
        let up = vec2(0.0, lift);
        [
            self.sp(vec2(fx, fy)) - up,
            self.sp(vec2(fx + 1.0, fy)) - up,
            self.sp(vec2(fx + 1.0, fy + 1.0)) - up,
            self.sp(vec2(fx, fy + 1.0)) - up,
        ]
    }

    fn diamond(&self, x: i32, y: i32, lift: f32, color: Color) {
        let [t, r, b, l] = self.corners(x, y, lift);
        quad(t, r, b, l, color);
    }

    /// A smaller diamond inside the tile, `k` of the full size.
    fn inner_diamond(&self, x: i32, y: i32, k: f32, lift: f32, color: Color) {
        let c = self.sp(tile_center(x, y)) - vec2(0.0, lift);
        let hw = TILE_W / 2.0 * k;
        let hh = TILE_H / 2.0 * k;
        quad(
            c + vec2(0.0, -hh),
            c + vec2(hw, 0.0),
            c + vec2(0.0, hh),
            c + vec2(-hw, 0.0),
            color,
        );
    }

    fn grass_color(&self, x: i32, y: i32) -> Color {
        let v = hashf(x, y, 1) * 0.08 - 0.04;
        Color::new(0.36 + v, 0.64 + v * 1.4, 0.29 + v, 1.0)
    }

    fn floor_color(&self, x: i32, y: i32) -> Color {
        let v = hashf(x, y, 2) * 0.04;
        let base = if (x + y) % 2 == 0 { 0.36 } else { 0.33 };
        Color::new(base + v, base - 0.03 + v, base - 0.06 + v, 1.0)
    }

    fn draw_ground(&self, map: &Map, x: i32, y: i32) {
        let t = map.get(x, y);
        let dungeon = map.kind == MapKind::Dungeon;
        let water = |x: i32, y: i32| matches!(map.get(x, y), Tile::Water | Tile::Bridge);
        match t {
            Tile::Grass | Tile::Tree | Tile::Bush | Tile::Rock | Tile::Sign => {
                self.diamond(x, y, 0.0, self.grass_color(x, y));
                if hash(x, y).is_multiple_of(3) {
                    let c = self.sp(tile_center(x, y));
                    let dark = shade(self.grass_color(x, y), 0.78);
                    let ox = hashf(x, y, 3) * 12.0 - 6.0;
                    draw_line(c.x + ox, c.y, c.x + ox - 1.0, c.y - 3.0, 1.0, dark);
                    draw_line(c.x + ox + 2.0, c.y, c.x + ox + 3.0, c.y - 3.0, 1.0, dark);
                }
            }
            Tile::Flowers => {
                self.diamond(x, y, 0.0, self.grass_color(x, y));
                let c = self.sp(tile_center(x, y));
                let colors = [rgb(250, 230, 90), rgb(240, 110, 130), WHITE];
                for i in 0..4 {
                    let ox = hashf(x, y, 10 + i) * 16.0 - 8.0;
                    let oy = hashf(x, y, 20 + i) * 6.0 - 3.0;
                    let col = colors[(hash(x + i as i32, y) % 3) as usize];
                    draw_rectangle(c.x + ox, c.y + oy, 2.0, 2.0, col);
                }
            }
            Tile::Path => {
                let v = hashf(x, y, 4) * 0.05;
                self.diamond(x, y, 0.0, Color::new(0.78 + v, 0.66 + v, 0.45 + v, 1.0));
                let c = self.sp(tile_center(x, y));
                let ox = hashf(x, y, 5) * 14.0 - 7.0;
                draw_rectangle(c.x + ox, c.y, 2.0, 1.0, rgb(160, 130, 90));
            }
            Tile::Water | Tile::Bridge => {
                let wave = ((self.time * 1.6 + x as f32 * 0.7 + y as f32 * 0.4).sin() + 1.0) * 0.5;
                let col = mix(rgb(40, 100, 180), rgb(56, 124, 200), wave);
                self.diamond(x, y, 0.0, col);
                let [top, right, _, left] = self.corners(x, y, 0.0);
                let foam = Color::new(0.85, 0.95, 1.0, 0.7);
                if !water(x, y - 1) {
                    draw_line(top.x, top.y + 1.0, right.x, right.y + 1.0, 2.0, foam);
                }
                if !water(x - 1, y) {
                    draw_line(top.x, top.y + 1.0, left.x, left.y + 1.0, 2.0, foam);
                }
                if hash(x, y).is_multiple_of(4) {
                    let c = self.sp(tile_center(x, y));
                    let k = ((self.time * 2.0 + hashf(x, y, 6) * 6.0).sin() * 3.0).round();
                    draw_line(
                        c.x - 3.0 + k,
                        c.y,
                        c.x + 2.0 + k,
                        c.y,
                        1.0,
                        with_alpha(WHITE, 0.5),
                    );
                }
                if t == Tile::Bridge {
                    self.inner_diamond(x, y, 0.92, -1.0, rgb(150, 100, 60));
                    let [t2, r2, b2, l2] = self.corners(x, y, 1.0);
                    for i in 1..4 {
                        let k = i as f32 / 4.0;
                        let a = t2.lerp(l2, k);
                        let b = r2.lerp(b2, k);
                        draw_line(a.x, a.y, b.x, b.y, 1.0, rgb(110, 70, 40));
                    }
                }
            }
            Tile::Floor | Tile::DoorOpen | Tile::Chest | Tile::ChestOpen if dungeon => {
                self.diamond(x, y, 0.0, self.floor_color(x, y));
                if hash(x, y).is_multiple_of(7) {
                    let c = self.sp(tile_center(x, y));
                    draw_line(
                        c.x - 4.0,
                        c.y - 1.0,
                        c.x + 2.0,
                        c.y + 2.0,
                        1.0,
                        rgb(50, 50, 62),
                    );
                }
            }
            Tile::Chest | Tile::ChestOpen => self.diamond(x, y, 0.0, self.grass_color(x, y)),
            Tile::Spikes => {
                self.diamond(x, y, 0.0, self.floor_color(x, y));
                let c = self.sp(tile_center(x, y));
                for (dx, dy) in [(-6.0, 0.0), (6.0, 0.0), (0.0, -3.0), (0.0, 3.0), (0.0, 0.0)] {
                    let p = c + vec2(dx, dy);
                    draw_triangle(
                        p + vec2(-2.0, 1.0),
                        p + vec2(2.0, 1.0),
                        p + vec2(0.0, -4.0),
                        rgb(190, 195, 210),
                    );
                    draw_line(
                        p.x,
                        p.y - 4.0,
                        p.x + 2.0,
                        p.y + 1.0,
                        1.0,
                        rgb(120, 120, 140),
                    );
                }
            }
            Tile::Exit => {
                let rim = if dungeon {
                    rgb(90, 90, 110)
                } else {
                    rgb(130, 120, 110)
                };
                self.diamond(x, y, 0.0, rim);
                for i in 0..4 {
                    let k = 0.85 - i as f32 * 0.18;
                    let c = shade(rgb(70, 60, 60), 1.0 - i as f32 * 0.22);
                    self.inner_diamond(x, y, k, -(i as f32) * 2.0, c);
                }
                let glow = ((self.time * 3.0).sin() + 1.0) * 0.5;
                self.inner_diamond(
                    x,
                    y,
                    0.3,
                    -7.0,
                    Color::new(1.0, 0.85, 0.4, 0.15 + glow * 0.2),
                );
            }
            Tile::Cliff | Tile::Wall | Tile::Torch | Tile::DoorLocked | Tile::Entrance => {}
            Tile::Floor | Tile::DoorOpen => self.diamond(x, y, 0.0, self.floor_color(x, y)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn block(&self, map: &Map, x: i32, y: i32, h: f32, top: Color, left: Color, right: Color) {
        let [t, r, b, l] = self.corners(x, y, 0.0);
        let up = vec2(0.0, h);
        let full = |t: Tile| {
            matches!(
                t,
                Tile::Cliff | Tile::Wall | Tile::Torch | Tile::DoorLocked | Tile::Entrance
            )
        };
        if !full(map.get(x, y + 1)) {
            quad(l - up, b - up, b, l, left);
        }
        if !full(map.get(x + 1, y)) {
            quad(b - up, r - up, r, b, right);
        }
        quad(t - up, r - up, b - up, l - up, top);
        let edge = shade(top, 0.75);
        if !full(map.get(x, y + 1)) {
            draw_line(l.x, l.y - h, b.x, b.y - h, 1.0, edge);
        }
        if !full(map.get(x + 1, y)) {
            draw_line(b.x, b.y - h, r.x, r.y - h, 1.0, edge);
        }
    }

    /// Mortar lines on a block's visible faces.
    fn bricks(&self, map: &Map, x: i32, y: i32, mortar: Color) {
        let [_, r, b, l] = self.corners(x, y, 0.0);
        let full = |t: Tile| {
            matches!(
                t,
                Tile::Cliff | Tile::Wall | Tile::Torch | Tile::DoorLocked | Tile::Entrance
            )
        };
        let faces = [
            (!full(map.get(x, y + 1)), l, b),
            (!full(map.get(x + 1, y)), b, r),
        ];
        for (visible, a, c) in faces {
            if !visible {
                continue;
            }
            for row in 1..3 {
                let h = BLOCK_H * row as f32 / 3.0;
                draw_line(a.x, a.y - h, c.x, c.y - h, 1.0, mortar);
                let off = if row % 2 == 0 { 0.25 } else { 0.5 };
                for k in [off, off + 0.5] {
                    if k >= 1.0 {
                        continue;
                    }
                    let p = a.lerp(c, k);
                    draw_line(p.x, p.y - h, p.x, p.y - h + BLOCK_H / 3.0, 1.0, mortar);
                }
            }
        }
    }

    fn draw_tall(&self, map: &Map, x: i32, y: i32, t: Tile) {
        let c = self.sp(tile_center(x, y));
        match t {
            Tile::Tree => {
                let s = hashf(x, y, 7);
                let h = 20.0 + s * 6.0;
                draw_rectangle(c.x - 2.0, c.y - 9.0, 4.0, 9.0, rgb(105, 70, 40));
                draw_rectangle(c.x, c.y - 9.0, 2.0, 9.0, rgb(80, 52, 30));
                let dark = rgb(34, 96, 50);
                let mid = rgb(46, 124, 60);
                let light = rgb(76, 156, 76);
                draw_circle(c.x, c.y - h + 2.0, 11.0, dark);
                draw_circle(c.x - 4.0, c.y - h - 1.0, 8.0, mid);
                draw_circle(c.x + 4.0, c.y - h + 1.0, 7.0, mid);
                draw_circle(c.x - 1.0, c.y - h - 6.0, 6.0, light);
                draw_rectangle(c.x - 5.0, c.y - h - 7.0, 2.0, 2.0, rgb(130, 200, 120));
            }
            Tile::Bush => {
                draw_circle(c.x, c.y - 4.0, 7.0, rgb(40, 110, 48));
                draw_circle(c.x - 3.0, c.y - 6.0, 4.5, rgb(64, 146, 62));
                draw_circle(c.x + 3.0, c.y - 5.0, 4.0, rgb(56, 132, 56));
                draw_rectangle(c.x - 1.0, c.y - 9.0, 2.0, 2.0, rgb(120, 190, 100));
                // Thorns, since these are brambles.
                draw_rectangle(c.x + 4.0, c.y - 2.0, 1.0, 1.0, rgb(200, 60, 70));
                draw_rectangle(c.x - 5.0, c.y - 4.0, 1.0, 1.0, rgb(200, 60, 70));
            }
            Tile::Rock => {
                draw_ellipse(c.x, c.y - 4.0, 9.0, 6.5, 0.0, rgb(120, 120, 128));
                draw_ellipse(c.x - 2.0, c.y - 6.0, 5.0, 3.0, 0.0, rgb(160, 160, 168));
                draw_line(
                    c.x + 1.0,
                    c.y - 5.0,
                    c.x + 5.0,
                    c.y - 2.0,
                    1.0,
                    rgb(90, 90, 98),
                );
            }
            Tile::Sign => {
                draw_rectangle(c.x - 1.0, c.y - 8.0, 2.0, 8.0, rgb(100, 66, 38));
                draw_rectangle(c.x - 7.0, c.y - 15.0, 14.0, 8.0, rgb(170, 120, 70));
                draw_rectangle_lines(c.x - 7.0, c.y - 15.0, 14.0, 8.0, 1.0, rgb(100, 66, 38));
                draw_line(
                    c.x - 4.0,
                    c.y - 12.0,
                    c.x + 4.0,
                    c.y - 12.0,
                    1.0,
                    rgb(90, 60, 30),
                );
                draw_line(
                    c.x - 4.0,
                    c.y - 10.0,
                    c.x + 2.0,
                    c.y - 10.0,
                    1.0,
                    rgb(90, 60, 30),
                );
            }
            Tile::Cliff | Tile::Entrance => {
                let v = hashf(x, y, 8) * 0.06;
                self.block(
                    map,
                    x,
                    y,
                    BLOCK_H,
                    Color::new(0.40 + v, 0.62 + v, 0.33 + v, 1.0),
                    Color::new(0.52 + v, 0.44 + v, 0.36 + v, 1.0),
                    Color::new(0.40 + v, 0.33 + v, 0.27 + v, 1.0),
                );
                if t == Tile::Entrance {
                    // A cave mouth in the face toward the viewer.
                    let [_, _, b, l] = self.corners(x, y, 0.0);
                    let a0 = l.lerp(b, 0.18);
                    let a1 = l.lerp(b, 0.82);
                    let h = BLOCK_H * 0.8;
                    quad(
                        a0 - vec2(0.0, h),
                        a1 - vec2(0.0, h),
                        a1,
                        a0,
                        rgb(18, 14, 16),
                    );
                    let mid = a0.lerp(a1, 0.5) - vec2(0.0, h);
                    draw_triangle(
                        a0 - vec2(0.0, h),
                        a1 - vec2(0.0, h),
                        mid - vec2(0.0, 4.0),
                        rgb(18, 14, 16),
                    );
                    let frame = rgb(150, 140, 125);
                    draw_line(a0.x, a0.y, a0.x, a0.y - h, 2.0, frame);
                    draw_line(a1.x, a1.y, a1.x, a1.y - h, 2.0, frame);
                    let s0 = a0 - vec2(0.0, h);
                    let s1 = a1 - vec2(0.0, h);
                    let peak = mid - vec2(0.0, 4.0);
                    draw_line(s0.x, s0.y, peak.x, peak.y, 2.0, frame);
                    draw_line(peak.x, peak.y, s1.x, s1.y, 2.0, frame);
                }
            }
            Tile::Wall | Tile::Torch => {
                let v = hashf(x, y, 9) * 0.03;
                self.block(
                    map,
                    x,
                    y,
                    BLOCK_H,
                    Color::new(0.13 + v, 0.13 + v, 0.19 + v, 1.0),
                    Color::new(0.40 + v, 0.40 + v, 0.52 + v, 1.0),
                    Color::new(0.28 + v, 0.28 + v, 0.38 + v, 1.0),
                );
                self.bricks(map, x, y, Color::new(0.2, 0.2, 0.28, 1.0));
                if t == Tile::Torch {
                    let top = c - vec2(0.0, BLOCK_H + 2.0);
                    let flick = (self.time * 17.0 + x as f32).sin();
                    draw_rectangle(top.x - 1.0, top.y - 1.0, 2.0, 4.0, rgb(90, 60, 40));
                    draw_circle(top.x, top.y - 3.0, 3.5 + flick * 0.6, rgb(240, 120, 40));
                    draw_circle(top.x, top.y - 4.0, 2.0 + flick * 0.4, rgb(255, 220, 110));
                }
            }
            Tile::DoorLocked => {
                self.block(
                    map,
                    x,
                    y,
                    BLOCK_H,
                    rgb(120, 80, 45),
                    rgb(150, 100, 55),
                    rgb(115, 75, 40),
                );
                let [_, r, b, l] = self.corners(x, y, 0.0);
                for k in [0.3, 0.7] {
                    let a = l.lerp(b, k) - vec2(0.0, BLOCK_H);
                    draw_line(a.x, a.y, a.x, a.y + BLOCK_H, 1.0, rgb(70, 70, 80));
                    let a = b.lerp(r, k) - vec2(0.0, BLOCK_H);
                    draw_line(a.x, a.y, a.x, a.y + BLOCK_H, 1.0, rgb(70, 70, 80));
                }
                let kc = c - vec2(0.0, BLOCK_H);
                draw_circle(kc.x, kc.y, 3.0, rgb(240, 200, 60));
                draw_rectangle(kc.x - 0.5, kc.y - 1.0, 1.0, 3.0, INK);
            }
            Tile::Chest | Tile::ChestOpen => {
                let s = 0.5;
                let [t, r, b, l] = [
                    c + vec2(0.0, -TILE_H / 2.0 * s),
                    c + vec2(TILE_W / 2.0 * s, 0.0),
                    c + vec2(0.0, TILE_H / 2.0 * s),
                    c + vec2(-TILE_W / 2.0 * s, 0.0),
                ];
                let h = 8.0;
                let up = vec2(0.0, h);
                quad(l - up, b - up, b, l, rgb(160, 100, 50));
                quad(b - up, r - up, r, b, rgb(125, 75, 38));
                if matches!(map.get(x, y), Tile::Chest) {
                    quad(t - up, r - up, b - up, l - up, rgb(190, 125, 60));
                    let band = l.lerp(b, 0.5) - up;
                    let band2 = b.lerp(r, 0.5) - up;
                    draw_line(band.x, band.y, band.x, band.y + h, 2.0, rgb(240, 200, 60));
                    draw_line(
                        band2.x,
                        band2.y,
                        band2.x,
                        band2.y + h,
                        2.0,
                        rgb(220, 180, 50),
                    );
                    draw_rectangle(b.x - 1.0, b.y - h + 2.0, 2.0, 3.0, rgb(240, 200, 60));
                } else {
                    quad(t - up, r - up, b - up, l - up, rgb(40, 24, 16));
                    // The lid leans back.
                    quad(
                        l - up,
                        t - up,
                        t - up - vec2(0.0, 6.0),
                        l - up - vec2(0.0, 6.0),
                        rgb(175, 112, 55),
                    );
                    quad(
                        t - up,
                        r - up,
                        r - up - vec2(0.0, 6.0),
                        t - up - vec2(0.0, 6.0),
                        rgb(150, 95, 45),
                    );
                }
            }
            _ => {}
        }
    }

    fn draw_torch_light(&self, map: &Map, x0: i32, x1: i32, y0: i32, y1: i32) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                if map.get(x, y) == Tile::Torch && map.in_bounds(x, y) {
                    let c = self.sp(tile_center(x, y)) - vec2(0.0, BLOCK_H + 5.0);
                    let flick = (self.time * 9.0 + y as f32).sin() * 2.0;
                    draw_circle(c.x, c.y, 26.0 + flick, Color::new(1.0, 0.6, 0.2, 0.06));
                    draw_circle(c.x, c.y, 14.0 + flick, Color::new(1.0, 0.7, 0.3, 0.08));
                    draw_circle(c.x, c.y + 1.0, 3.0, rgb(240, 120, 40));
                    draw_circle(c.x, c.y, 1.8, rgb(255, 230, 140));
                }
            }
        }
    }

    fn shadow(&self, p: Vec2, r: f32) {
        let s = self.sp(p);
        draw_ellipse(s.x, s.y, r, r * 0.45, 0.0, Color::new(0.0, 0.0, 0.0, 0.28));
    }

    // ---------------------------------------------------------------- actors

    pub fn draw_player(&self, p: &Player, alpha: f32) {
        if p.hurt_t > 0.0 && ((p.hurt_t * 14.0) as i32) % 2 == 0 && alpha >= 1.0 {
            return;
        }
        let s = self.sp(p.pos);
        let fd = iso::world_dir_to_screen(p.facing);
        let bob = if p.moving {
            (p.walk_t).sin().abs() * 1.5
        } else {
            0.0
        };
        let a = |c: Color| with_alpha(c, alpha);
        let tunic = if p.hurt_t > 0.0 {
            rgb(200, 90, 80)
        } else {
            rgb(60, 150, 70)
        };
        let back = fd.y < -0.3;
        let side = if fd.x < 0.0 { -1.0 } else { 1.0 };

        if p.swinging() && back {
            self.draw_sword(p, s, alpha);
        }
        // Legs.
        let step = if p.moving {
            (p.walk_t).sin() * 2.0
        } else {
            0.0
        };
        draw_rectangle(
            s.x - 3.0,
            s.y - 4.0 + step.max(0.0) * 0.5,
            2.0,
            4.0,
            a(rgb(90, 60, 40)),
        );
        draw_rectangle(
            s.x + 1.0,
            s.y - 4.0 - step.min(0.0) * 0.5,
            2.0,
            4.0,
            a(rgb(90, 60, 40)),
        );
        // Body.
        let by = s.y - 12.0 - bob;
        draw_rectangle(s.x - 4.0, by, 8.0, 8.0, a(tunic));
        draw_rectangle(s.x - 4.0, by + 5.0, 8.0, 1.0, a(rgb(110, 70, 40)));
        if p.has_sword && !p.swinging() {
            // Sword on the back.
            let hx = s.x - side * 3.0;
            draw_line(
                hx,
                by - 3.0,
                hx - side * 2.0,
                by + 7.0,
                1.0,
                a(rgb(200, 210, 220)),
            );
            draw_rectangle(hx - 1.0, by - 4.0, 2.0, 2.0, a(rgb(240, 200, 60)));
        }
        // Head.
        let hy = by - 4.0;
        draw_circle(s.x, hy, 4.0, a(rgb(240, 200, 160)));
        // Cap, flopping away from where the hero looks.
        let cap = rgb(50, 130, 60);
        draw_triangle(
            vec2(s.x - 4.5, hy - 1.0),
            vec2(s.x + 4.5, hy - 1.0),
            vec2(s.x - side * 7.0, hy - 6.0),
            a(cap),
        );
        draw_rectangle(s.x - 4.0, hy - 3.0, 8.0, 2.0, a(cap));
        if !back {
            let ex = s.x + fd.x * 1.5;
            draw_rectangle(ex - 2.0, hy, 1.0, 2.0, a(INK));
            draw_rectangle(ex + 1.0, hy, 1.0, 2.0, a(INK));
        } else {
            draw_rectangle(s.x - 3.0, hy - 1.0, 6.0, 3.0, a(rgb(200, 150, 70)));
        }
        if p.swinging() && !back {
            self.draw_sword(p, s, alpha);
        }
    }

    fn draw_sword(&self, p: &Player, s: Vec2, alpha: f32) {
        let fd = iso::world_dir_to_screen(p.facing);
        let centre = s - vec2(0.0, 8.0);
        let base = fd.y.atan2(fd.x);
        let k = p.swing_progress();
        let sweep = 2.4;
        let angle = base - sweep / 2.0 + sweep * k.powf(0.6);
        // Trail.
        let steps = 6;
        for i in 0..steps {
            let a0 = base - sweep / 2.0 + sweep * (k.powf(0.6) * i as f32 / steps as f32);
            let a1 = base - sweep / 2.0 + sweep * (k.powf(0.6) * (i + 1) as f32 / steps as f32);
            let p0 = centre + vec2(a0.cos(), a0.sin() * 0.7) * 16.0;
            let p1 = centre + vec2(a1.cos(), a1.sin() * 0.7) * 16.0;
            let fade = (i as f32 / steps as f32) * 0.5 * (1.0 - k);
            draw_triangle(centre, p0, p1, Color::new(1.0, 1.0, 0.9, fade * alpha));
        }
        let dir = vec2(angle.cos(), angle.sin() * 0.7);
        let hilt = centre + dir * 4.0;
        let tip = centre + dir * 16.0;
        draw_line(
            hilt.x,
            hilt.y,
            tip.x,
            tip.y,
            2.0,
            with_alpha(rgb(230, 236, 245), alpha),
        );
        let guard = vec2(-dir.y, dir.x) * 3.0;
        draw_line(
            hilt.x - guard.x,
            hilt.y - guard.y,
            hilt.x + guard.x,
            hilt.y + guard.y,
            2.0,
            with_alpha(rgb(240, 200, 60), alpha),
        );
    }

    fn draw_sage(&self, pos: Vec2, w: &World) {
        let s = self.sp(pos);
        let sway = (self.time * 1.5).sin();
        draw_triangle(
            vec2(s.x - 6.0, s.y),
            vec2(s.x + 6.0, s.y),
            vec2(s.x, s.y - 16.0),
            rgb(110, 70, 150),
        );
        draw_rectangle(s.x - 4.0, s.y - 10.0, 8.0, 10.0, rgb(110, 70, 150));
        draw_circle(s.x, s.y - 15.0, 4.0, rgb(235, 195, 160));
        draw_triangle(
            vec2(s.x - 3.5, s.y - 13.0),
            vec2(s.x + 3.5, s.y - 13.0),
            vec2(s.x, s.y - 6.0),
            rgb(235, 235, 240),
        );
        draw_triangle(
            vec2(s.x - 6.0, s.y - 16.0),
            vec2(s.x + 6.0, s.y - 16.0),
            vec2(s.x + 1.0, s.y - 27.0),
            rgb(80, 50, 120),
        );
        // Staff.
        draw_line(
            s.x + 7.0,
            s.y,
            s.x + 7.0 + sway * 0.5,
            s.y - 20.0,
            1.5,
            rgb(130, 90, 50),
        );
        draw_circle(s.x + 7.0 + sway * 0.5, s.y - 21.0, 2.0, rgb(120, 200, 255));
        if w.player.pos.distance(pos) < 2.5 && matches!(w.mode, Mode::Playing) {
            let b = vec2(s.x, s.y - 36.0 + (self.time * 4.0).sin());
            draw_rectangle(b.x - 5.0, b.y - 6.0, 10.0, 10.0, WHITE);
            draw_triangle(
                b + vec2(-2.0, 4.0),
                b + vec2(2.0, 4.0),
                b + vec2(0.0, 7.0),
                WHITE,
            );
            let mark = if w.player.has_sword { "?" } else { "!" };
            text(mark, b.x - 2.0, b.y + 3.0, 12, INK);
        }
    }

    fn draw_enemy(&self, e: &Enemy) {
        let s = self.sp(e.pos);
        let flash = e.hurt_t > 0.0 && ((e.hurt_t * 20.0) as i32) % 2 == 0;
        let tint = |c: Color| if flash { mix(c, WHITE, 0.8) } else { c };
        let lift = e.z * 16.0;
        match e.kind {
            EnemyKind::Slime => {
                let squash = if e.z > 0.01 {
                    0.8
                } else {
                    1.0 + (e.anim * 6.0).sin() * 0.06
                };
                let w = 7.0 / squash.sqrt();
                let h = 5.5 * squash;
                let c = vec2(s.x, s.y - lift - h);
                draw_ellipse(c.x, c.y, w, h, 0.0, tint(rgb(70, 180, 120)));
                draw_ellipse(
                    c.x - 2.0,
                    c.y - 2.0,
                    2.5,
                    1.5,
                    0.0,
                    tint(rgb(170, 240, 200)),
                );
                draw_rectangle(c.x - 3.0, c.y, 1.0, 2.0, INK);
                draw_rectangle(c.x + 2.0, c.y, 1.0, 2.0, INK);
            }
            EnemyKind::Bat => {
                let c = vec2(s.x, s.y - lift - 10.0);
                let flap = (e.anim * 22.0).sin() * 4.0;
                let wing = tint(rgb(90, 60, 120));
                draw_triangle(c, c + vec2(-9.0, -2.0 - flap), c + vec2(-5.0, 3.0), wing);
                draw_triangle(c, c + vec2(9.0, -2.0 - flap), c + vec2(5.0, 3.0), wing);
                draw_circle(c.x, c.y, 3.5, tint(rgb(120, 80, 150)));
                draw_rectangle(c.x - 2.0, c.y - 1.0, 1.0, 1.0, rgb(255, 80, 80));
                draw_rectangle(c.x + 1.0, c.y - 1.0, 1.0, 1.0, rgb(255, 80, 80));
            }
            EnemyKind::Knight => {
                let bob = (e.anim * 8.0).sin().abs();
                let by = s.y - 13.0 - bob;
                draw_rectangle(s.x - 3.0, s.y - 4.0, 2.0, 4.0, tint(rgb(80, 80, 90)));
                draw_rectangle(s.x + 1.0, s.y - 4.0, 2.0, 4.0, tint(rgb(80, 80, 90)));
                draw_rectangle(s.x - 5.0, by, 10.0, 9.0, tint(rgb(150, 155, 170)));
                draw_rectangle(s.x - 5.0, by, 3.0, 9.0, tint(rgb(180, 185, 200)));
                draw_circle(s.x, by - 3.0, 4.5, tint(rgb(160, 165, 180)));
                draw_rectangle(s.x - 3.0, by - 3.0, 6.0, 1.0, INK);
                draw_triangle(
                    vec2(s.x - 1.0, by - 7.0),
                    vec2(s.x + 1.0, by - 7.0),
                    vec2(s.x - 4.0, by - 13.0),
                    tint(rgb(200, 50, 60)),
                );
                draw_circle(s.x - 6.0, by + 4.0, 3.5, tint(rgb(120, 60, 50)));
                draw_line(
                    s.x + 6.0,
                    by + 9.0,
                    s.x + 6.0,
                    by - 9.0,
                    1.0,
                    rgb(130, 90, 50),
                );
                draw_triangle(
                    vec2(s.x + 4.5, by - 9.0),
                    vec2(s.x + 7.5, by - 9.0),
                    vec2(s.x + 6.0, by - 13.0),
                    rgb(210, 215, 225),
                );
            }
            EnemyKind::Boss => self.draw_boss(e, s, flash),
        }
    }

    fn draw_boss(&self, e: &Enemy, s: Vec2, flash: bool) {
        let mut c = vec2(s.x, s.y - 20.0);
        if e.phase == BossPhase::WindUp {
            c.x += (self.time * 60.0).sin() * 2.0;
        }
        let tint = |col: Color| if flash { mix(col, WHITE, 0.8) } else { col };
        let spin = self.time
            * if e.phase == BossPhase::Charge {
                8.0
            } else {
                1.0
            };
        for i in 0..14 {
            let a = spin + i as f32 / 14.0 * std::f32::consts::TAU;
            let d = vec2(a.cos(), a.sin() * 0.8);
            let p = vec2(-d.y, d.x);
            draw_triangle(
                c + d * 15.0 + p * 3.0,
                c + d * 15.0 - p * 3.0,
                c + d * 23.0,
                tint(rgb(120, 90, 50)),
            );
        }
        draw_circle(c.x, c.y, 17.0, tint(rgb(40, 90, 45)));
        draw_circle(c.x - 5.0, c.y - 5.0, 9.0, tint(rgb(56, 116, 58)));
        for i in 0..6 {
            let a = -spin * 0.5 + i as f32;
            let p = c + vec2(a.cos(), a.sin() * 0.7) * 11.0;
            draw_line(c.x, c.y, p.x, p.y, 2.0, tint(rgb(30, 70, 35)));
        }
        let pulse = ((self.time * 5.0).sin() + 1.0) * 0.5;
        let core = if e.phase == BossPhase::Stunned {
            rgb(250, 230, 120)
        } else {
            mix(rgb(170, 20, 40), rgb(240, 60, 80), pulse)
        };
        draw_circle(c.x, c.y + 3.0, 6.0 + pulse, Color::new(1.0, 0.2, 0.3, 0.25));
        draw_circle(c.x, c.y + 3.0, 4.5, tint(core));
        let eye = if e.phase == BossPhase::WindUp || e.phase == BossPhase::Charge {
            rgb(255, 80, 60)
        } else {
            rgb(250, 220, 80)
        };
        draw_rectangle(c.x - 8.0, c.y - 6.0, 4.0, 2.0, eye);
        draw_rectangle(c.x + 4.0, c.y - 6.0, 4.0, 2.0, eye);
        if e.phase == BossPhase::Stunned {
            for i in 0..3 {
                let a = self.time * 5.0 + i as f32 * 2.1;
                let p = c + vec2(a.cos() * 12.0, -22.0 + a.sin() * 3.0);
                draw_rectangle(p.x - 1.0, p.y - 1.0, 3.0, 3.0, rgb(255, 240, 120));
            }
        }
    }

    fn draw_pickup(&self, p: &Pickup) {
        let s = self.sp(p.pos);
        let float = if p.z == 0.0 {
            (self.time * 4.0 + p.pos.x).sin() * 1.0
        } else {
            0.0
        };
        let c = vec2(s.x, s.y - 5.0 - p.z * 16.0 + float);
        match p.kind {
            PickupKind::Heart => heart(c, 1.0, rgb(230, 50, 70)),
            PickupKind::Gem => gem(c, 4.0, rgb(80, 220, 120)),
            PickupKind::BigGem => gem(c, 5.5, rgb(90, 150, 250)),
            PickupKind::Key => key(c),
            PickupKind::HeartContainer => {
                heart(c, 1.6, rgb(240, 200, 60));
                heart(c, 1.2, rgb(230, 50, 70));
            }
            PickupKind::Thornheart => {
                let pulse = ((self.time * 4.0).sin() + 1.0) * 0.5;
                let c = c - vec2(0.0, 6.0);
                draw_circle(c.x, c.y, 12.0 + pulse * 3.0, Color::new(1.0, 0.3, 0.4, 0.2));
                heart(c, 2.0, rgb(220, 40, 70));
                heart(c - vec2(1.0, 1.0), 0.8, rgb(255, 160, 170));
                for i in 0..4 {
                    let a = self.time * 2.0 + i as f32 * 1.57;
                    let q = c + vec2(a.cos() * 13.0, a.sin() * 6.0);
                    draw_rectangle(q.x, q.y, 2.0, 2.0, rgb(255, 240, 200));
                }
            }
        }
    }

    fn draw_thorn(&self, pos: Vec2, vel: Vec2) {
        let s = self.sp(pos) - vec2(0.0, 10.0);
        let d = iso::world_dir_to_screen(vel);
        let p = vec2(-d.y, d.x);
        draw_triangle(
            s + d * 5.0,
            s - d * 3.0 + p * 2.0,
            s - d * 3.0 - p * 2.0,
            rgb(150, 200, 80),
        );
        draw_triangle(
            s + d * 4.0,
            s - d * 2.0 + p,
            s - d * 2.0 - p,
            rgb(90, 140, 40),
        );
    }

    // ---------------------------------------------------------------- HUD

    pub fn draw_hud(&mut self, w: &World, dt: f32, show_prompts: bool) {
        let p = &w.player;
        for i in 0..(p.max_hp / 2) {
            let c = vec2(12.0 + i as f32 * 12.0, 12.0);
            heart(c + vec2(1.0, 1.0), 1.0, INK);
            heart(c, 1.0, rgb(70, 40, 50));
            let filled = p.hp - i * 2;
            if filled >= 2 {
                heart(c, 1.0, rgb(230, 50, 70));
            } else if filled == 1 {
                half_heart(c, rgb(230, 50, 70));
            }
        }
        // Leave room for the touch pause button in the corner.
        let gx = self.vw - if show_prompts { 52.0 } else { 92.0 };
        gem(vec2(gx, 12.0), 4.0, rgb(80, 220, 120));
        text_shadow(&format!("{:03}", p.gems), gx + 8.0, 17.0, FONT, WHITE);
        if w.level == Level::Dungeon || p.keys > 0 {
            key(vec2(gx - 32.0, 12.0));
            text_shadow(&format!("{}", p.keys), gx - 24.0, 17.0, FONT, WHITE);
        }

        if let Some(b) = w.active_boss() {
            let bw = (self.vw * 0.5).min(200.0);
            let x = (self.vw - bw) / 2.0;
            let y = 30.0;
            text_centered(
                "WARDEN OF THE HEART",
                self.vw / 2.0,
                y - 3.0,
                12,
                rgb(240, 200, 120),
            );
            draw_rectangle(x - 1.0, y - 1.0, bw + 2.0, 6.0, INK);
            let k = b.hp.max(0) as f32 / EnemyKind::Boss.max_hp() as f32;
            draw_rectangle(x, y, bw * k, 4.0, rgb(200, 40, 60));
        }

        if let Some(hint) = w.interaction_hint().filter(|_| show_prompts) {
            let label = hint.to_string();
            let ps = self.sp(w.player.pos) - vec2(0.0, 34.0);
            let tw = text_width(&label, 12);
            draw_rectangle(
                ps.x - tw / 2.0 - 3.0,
                ps.y - 9.0,
                tw + 6.0,
                12.0,
                with_alpha(INK, 0.75),
            );
            text(&label, ps.x - tw / 2.0, ps.y, 12, WHITE);
        }

        if let Some((name, t)) = &mut self.banner {
            *t += dt;
            let a = if *t < 0.4 {
                *t / 0.4
            } else {
                (3.0 - *t).clamp(0.0, 1.0)
            };
            if a > 0.0 {
                let y = VH * 0.3;
                draw_rectangle(
                    0.0,
                    y - 16.0,
                    self.vw,
                    24.0,
                    Color::new(0.0, 0.0, 0.0, 0.45 * a),
                );
                text_centered(
                    name,
                    self.vw / 2.0,
                    y + 1.0,
                    20,
                    with_alpha(rgb(250, 235, 200), a),
                );
            } else {
                self.banner = None;
            }
        }

        match &w.mode {
            Mode::Dialog(d) => self.draw_dialog(d.current(), d.visible_chars(), d.line_done()),
            Mode::Transition { t, .. } => {
                let a = 1.0 - ((t - 0.35).abs() / 0.35).min(1.0);
                draw_rectangle(0.0, 0.0, self.vw, VH, Color::new(0.0, 0.0, 0.0, a));
            }
            Mode::GameOver { t } => {
                let a = (t / 1.0).min(0.75);
                draw_rectangle(0.0, 0.0, self.vw, VH, Color::new(0.25, 0.0, 0.02, a));
                text_centered("YOU FELL", self.vw / 2.0, VH * 0.42, 32, rgb(240, 200, 200));
                if *t > 1.2 {
                    text_centered(
                        "Press action to rise again",
                        self.vw / 2.0,
                        VH * 0.58,
                        FONT,
                        WHITE,
                    );
                }
            }
            _ => {}
        }
    }

    fn draw_dialog(&self, line: &str, shown: usize, done: bool) {
        let margin = 8.0;
        let h = 62.0;
        let x = margin;
        let y = VH - h - margin;
        let bw = self.vw - margin * 2.0;
        draw_rectangle(x, y, bw, h, Color::new(0.06, 0.08, 0.18, 0.94));
        draw_rectangle_lines(x, y, bw, h, 2.0, rgb(230, 220, 190));
        draw_rectangle_lines(x + 3.0, y + 3.0, bw - 6.0, h - 6.0, 1.0, rgb(110, 100, 90));
        let visible: String = line.chars().take(shown).collect();
        let full = wrap(line, bw - 20.0, FONT);
        // Lay out the full line, then reveal it character by character, so
        // words never jump between lines as they appear.
        let mut left = visible.chars().count();
        for (i, l) in full.iter().enumerate().take(3) {
            let n = l.chars().count();
            let part: String = l.chars().take(left).collect();
            text(&part, x + 10.0, y + 19.0 + i as f32 * 16.0, FONT, WHITE);
            left = left.saturating_sub(n + 1);
        }
        if done && (self.time * 3.0) as i32 % 2 == 0 {
            let c = vec2(x + bw - 14.0, y + h - 10.0);
            draw_triangle(c, c + vec2(6.0, 0.0), c + vec2(3.0, 4.0), WHITE);
        }
    }

    // ---------------------------------------------------------------- screens

    /// The title screen. With saved games it offers `menu` in place of the
    /// "press to begin" prompt, and returns each item's rectangle.
    pub fn draw_title(&self, show_keys: bool, menu: Option<(&[String], usize)>) -> Vec<Rect> {
        let cx = self.vw / 2.0;
        draw_rectangle(0.0, 0.0, self.vw, VH, Color::new(0.0, 0.02, 0.05, 0.35));
        let bob = (self.time * 1.5).sin() * 2.0;
        text_centered("THORNVALE", cx + 2.0, 82.0 + bob + 2.0, 48, rgb(30, 60, 30));
        text_centered("THORNVALE", cx, 82.0 + bob, 48, rgb(240, 225, 160));
        text_centered(
            "A tale of brambles and steel",
            cx,
            104.0,
            FONT,
            rgb(200, 230, 200),
        );
        let mut rects = Vec::new();
        if let Some((items, selected)) = menu {
            let row = 18.0;
            let w = 150.0;
            for (i, item) in items.iter().enumerate() {
                let r = Rect::new(cx - w / 2.0, 134.0 + i as f32 * row, w, row - 2.0);
                let color = if i == selected {
                    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.35));
                    let m = vec2(r.x + 8.0, r.y + r.h / 2.0);
                    draw_triangle(
                        m + vec2(0.0, -4.0),
                        m + vec2(0.0, 4.0),
                        m + vec2(5.0, 0.0),
                        rgb(250, 230, 150),
                    );
                    rgb(250, 230, 150)
                } else {
                    WHITE
                };
                text_centered(item, cx, r.y + 13.0, FONT, color);
                rects.push(r);
            }
        } else if (self.time * 2.0) as i32 % 2 == 0 {
            let prompt = if show_keys {
                "Press Space to begin"
            } else {
                "Tap to begin"
            };
            text_centered(prompt, cx, 160.0, FONT, WHITE);
        }
        if show_keys {
            let hint = "Move: WASD / arrows   Action: Space   Pause: Esc";
            let w = text_width(hint, FONT) + 16.0;
            draw_rectangle(cx - w / 2.0, VH - 38.0, w, 17.0, with_alpha(INK, 0.6));
            text_centered(hint, cx, VH - 26.0, FONT, rgb(245, 240, 225));
        }
        let v = format!("v{}", crate::telemetry::version());
        text(&v, 4.0, VH - 4.0, 12, rgb(150, 150, 160));
        rects
    }

    /// A short notice in the bottom corner, such as "Game saved".
    pub fn draw_toast(&self, message: &str, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let tw = text_width(message, 12);
        let x = self.vw - tw - 10.0;
        let y = VH - 10.0;
        draw_rectangle(
            x - 4.0,
            y - 10.0,
            tw + 8.0,
            14.0,
            with_alpha(INK, 0.75 * alpha),
        );
        text(message, x, y, 12, with_alpha(rgb(250, 235, 200), alpha));
    }

    pub fn draw_victory(&self, w: &World, t: f32) {
        let a = (t / 1.5).min(0.8);
        draw_rectangle(0.0, 0.0, self.vw, VH, Color::new(0.02, 0.05, 0.02, a));
        if t < 0.8 {
            return;
        }
        let cx = self.vw / 2.0;
        text_centered("THORNVALE IS SAVED", cx, 70.0, 28, rgb(250, 230, 150));
        let secs = w.time as u32;
        let lines = [
            format!("Time       {}:{:02}", secs / 60, secs % 60),
            format!("Gems       {}", w.player.gems),
            format!("Hearts     {}", w.player.max_hp / 2),
            format!("Falls      {}", w.deaths),
        ];
        for (i, l) in lines.iter().enumerate() {
            text_shadow(l, cx - 60.0, 110.0 + i as f32 * 18.0, FONT, WHITE);
        }
        if t > 2.5 && (self.time * 2.0) as i32 % 2 == 0 {
            text_centered(
                "Press action to return to the title",
                cx,
                VH - 24.0,
                FONT,
                WHITE,
            );
        }
    }

    /// Draws a menu and returns each item's rectangle in virtual pixels.
    pub fn draw_menu(&self, title: &str, items: &[String], selected: usize) -> Vec<Rect> {
        draw_rectangle(0.0, 0.0, self.vw, VH, Color::new(0.0, 0.0, 0.05, 0.6));
        let row = 20.0;
        let pw = 230.0f32.min(self.vw - 20.0);
        let ph = 40.0 + row * items.len() as f32;
        let px = (self.vw - pw) / 2.0;
        let py = ((VH - ph) / 2.0).max(4.0);
        draw_rectangle(px, py, pw, ph, Color::new(0.06, 0.08, 0.18, 0.95));
        draw_rectangle_lines(px, py, pw, ph, 2.0, rgb(230, 220, 190));
        text_centered(title, self.vw / 2.0, py + 20.0, 20, rgb(250, 230, 150));
        let mut rects = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let r = Rect::new(px + 8.0, py + 30.0 + i as f32 * row, pw - 16.0, row - 2.0);
            if i == selected {
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1.0, 1.0, 1.0, 0.12));
                let m = vec2(r.x + 6.0, r.y + r.h / 2.0);
                draw_triangle(
                    m + vec2(0.0, -4.0),
                    m + vec2(0.0, 4.0),
                    m + vec2(5.0, 0.0),
                    rgb(250, 230, 150),
                );
            }
            text(item, r.x + 18.0, r.y + 14.0, FONT, WHITE);
            rects.push(r);
        }
        rects
    }

    // ---------------------------------------------------------------- touch

    /// On-screen controls, in window pixels.
    pub fn draw_touch_controls(&self, c: &Controls, action_label: &str, in_game: bool) {
        let l = input::layout();
        let faint = Color::new(1.0, 1.0, 1.0, 0.18);
        let strong = Color::new(1.0, 1.0, 1.0, 0.45);
        // Pause.
        draw_circle(l.pause.x, l.pause.y, l.pause_radius, faint);
        let bw = l.pause_radius * 0.22;
        let bh = l.pause_radius * 0.8;
        draw_rectangle(l.pause.x - bw * 1.7, l.pause.y - bh / 2.0, bw, bh, strong);
        draw_rectangle(l.pause.x + bw * 0.7, l.pause.y - bh / 2.0, bw, bh, strong);
        if !in_game {
            return;
        }
        // Stick.
        let (base, knob) = c.stick().unwrap_or((l.stick_home, l.stick_home));
        draw_circle(base.x, base.y, l.stick_radius, faint);
        draw_circle_lines(base.x, base.y, l.stick_radius, 2.0, strong);
        draw_circle(knob.x, knob.y, l.stick_radius * 0.45, strong);
        // Action.
        let a = if c.action_held() { strong } else { faint };
        draw_circle(l.action.x, l.action.y, l.action_radius, a);
        draw_circle_lines(l.action.x, l.action.y, l.action_radius, 2.0, strong);
        let size = (l.action_radius * 0.45) as u16;
        let tw = measure_text(action_label, None, size, 1.0).width;
        draw_text(
            action_label,
            l.action.x - tw / 2.0,
            l.action.y + size as f32 * 0.3,
            size as f32,
            Color::new(1.0, 1.0, 1.0, 0.85),
        );
    }
}

fn heart(c: Vec2, k: f32, col: Color) {
    let r = 2.6 * k;
    draw_circle(c.x - r * 0.9, c.y - r * 0.3, r, col);
    draw_circle(c.x + r * 0.9, c.y - r * 0.3, r, col);
    draw_triangle(
        vec2(c.x - r * 1.85, c.y),
        vec2(c.x + r * 1.85, c.y),
        vec2(c.x, c.y + r * 2.2),
        col,
    );
}

fn half_heart(c: Vec2, col: Color) {
    let r = 2.6;
    draw_circle(c.x - r * 0.9, c.y - r * 0.3, r, col);
    draw_triangle(
        vec2(c.x - r * 1.85, c.y),
        vec2(c.x, c.y - r * 0.3),
        vec2(c.x, c.y + r * 2.2),
        col,
    );
}

fn gem(c: Vec2, r: f32, col: Color) {
    quad(
        c + vec2(0.0, -r * 1.3),
        c + vec2(r, 0.0),
        c + vec2(0.0, r * 1.3),
        c + vec2(-r, 0.0),
        col,
    );
    draw_triangle(
        c + vec2(0.0, -r * 1.3),
        c + vec2(-r, 0.0),
        c,
        mix(col, WHITE, 0.5),
    );
}

fn key(c: Vec2) {
    let gold = rgb(240, 200, 60);
    draw_circle(c.x - 3.0, c.y, 3.0, gold);
    draw_circle(c.x - 3.0, c.y, 1.2, INK);
    draw_rectangle(c.x - 1.0, c.y - 1.0, 7.0, 2.0, gold);
    draw_rectangle(c.x + 3.0, c.y + 1.0, 1.0, 2.0, gold);
    draw_rectangle(c.x + 5.0, c.y + 1.0, 1.0, 2.0, gold);
}

fn make_vignette() -> Texture2D {
    let n = 128u16;
    let mut img = Image::gen_image_color(n, n, Color::new(0.0, 0.0, 0.0, 0.0));
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 - 0.5;
            let dy = ((y as f32 + 0.5) / n as f32 - 0.5) * 1.15;
            let d = (dx * dx + dy * dy).sqrt();
            let t = ((d - 0.12) / 0.36).clamp(0.0, 1.0);
            let a = t * t * (3.0 - 2.0 * t) * 0.92;
            img.set_pixel(x as u32, y as u32, Color::new(0.0, 0.0, 0.03, a));
        }
    }
    let tex = Texture2D::from_image(&img);
    tex.set_filter(FilterMode::Linear);
    tex
}
