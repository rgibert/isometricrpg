//! Drawing. The game is drawn on a small screen 640×360 pixels or a little
//! larger, then enlarged by a whole number to fill the window; any room left
//! over shows more of the world, never a stretched picture.
//!
//! The world is drawn as palette indices into one target and as light
//! levels into another. A shader then looks every pixel up in a table built
//! from the palette's ramps, so lighting, shadows, fades and hit flashes all
//! land on palette colours. The interface is drawn in palette colours on a
//! layer of its own. Both layers are pixel-exact; the world layer is moved
//! by whole window pixels between virtual pixels so the camera glides.

use crate::art::{self, Anim, Art, Id};
use crate::game::{
    Bit, BossPhase, Enemy, EnemyKind, Level, Mode, Pickup, PickupKind, Player, World,
};
use crate::input::{self, Controls};
use crate::iso;
use crate::map::{Map, MapKind, Tile, tile_at, tile_center};
use crate::palette::{
    self, AMBER, BROWN, CREAM, CRIMSON, DUSK, FLAME, INK, MIST, NIGHT, PINK, RED, STEEL, UMBER,
    YELLOW, ramp,
};
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};

/// The smallest virtual screen; larger windows show more world.
pub const BASE_W: f32 = 640.0;
pub const BASE_H: f32 = 360.0;
/// Pixels per tile of height above the ground (jumps, flight).
const Z_PX: f32 = 40.0;
/// Light added by one ring of a light, in the light target's red channel.
const STEP: f32 = 32.0 / 255.0;

/// How the window is filled: the whole-number enlargement and the virtual
/// screen size it gives.
pub fn view() -> (f32, f32, f32) {
    let (w, h) = (screen_width().max(1.0), screen_height().max(1.0));
    let scale = (w / BASE_W).floor().min((h / BASE_H).floor()).max(1.0);
    (scale, (w / scale).ceil(), (h / scale).ceil())
}

/// Text in the pixel font, at a whole-number scale, with its baseline at `y`.
pub fn text(s: &str, x: f32, y: f32, scale: f32, col: u8) {
    crate::font::draw(s, x.round(), y.round(), scale, palette::color(col));
}

pub fn text_width(s: &str, scale: f32) -> f32 {
    crate::font::width(s, scale)
}

/// Text with a one-pixel shadow down and to the right, away from the light.
pub fn text_shadow(s: &str, x: f32, y: f32, scale: f32, col: u8) {
    text(s, x + scale, y + scale, scale, INK);
    text(s, x, y, scale, col);
}

pub fn text_centered(s: &str, cx: f32, y: f32, scale: f32, col: u8) {
    text_shadow(s, (cx - text_width(s, scale) / 2.0).round(), y, scale, col);
}

pub fn wrap(s: &str, max_w: f32, scale: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if text_width(&candidate, scale) > max_w && !line.is_empty() {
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

fn rect(x: f32, y: f32, w: f32, h: f32, col: u8) {
    draw_rectangle(
        x.round(),
        y.round(),
        w.round(),
        h.round(),
        palette::color(col),
    );
}

fn frame_box(x: f32, y: f32, w: f32, h: f32) {
    rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, INK);
    rect(x, y, w, h, CREAM);
    rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, STEEL);
    rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, NIGHT);
}

const COMPOSITE_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
#ifdef GL_FRAGMENT_PRECISION_HIGH
varying highp vec2 uv;
#else
varying mediump vec2 uv;
#endif
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    uv = texcoord;
}"#;

const COMPOSITE_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 uv;
uniform sampler2D Texture;
uniform sampler2D Light;
uniform sampler2D Lut;
uniform float Dim;
void main() {
    vec4 s = texture2D(Texture, uv);
    vec4 l = texture2D(Light, uv);
    float idx = floor(s.r * 255.0 + 0.5);
    float level = floor(l.r * 255.0 / 32.0 + 0.5);
    float warm = l.g > 0.5 ? 1.0 : 0.0;
    if (s.g > 0.5) {
        level = max(level, 4.0);
        warm = 0.0;
    }
    if (s.b > 0.5) {
        idx = 19.0;
        level = 4.0;
        warm = 0.0;
    }
    level = clamp(min(level, 5.0) - Dim, 0.0, 7.0);
    gl_FragColor = texture2D(Lut, vec2((idx + 0.5) / 32.0, (level + warm * 8.0 + 0.5) / 16.0));
}"#;

/// Copies a texture as it is (added onto the light layer).
const COPY_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 uv;
uniform sampler2D Texture;
void main() {
    gl_FragColor = texture2D(Texture, uv);
}"#;

/// Turns a light mask (kept in blue) into a multiplier for every channel.
const MASK_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 uv;
uniform sampler2D Texture;
void main() {
    float m = texture2D(Texture, uv).b > 0.5 ? 1.0 : 0.0;
    gl_FragColor = vec4(m, m, m, 1.0);
}"#;

const PLAIN_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
}"#;

const PLAIN_FRAGMENT: &str = r#"#version 100
varying lowp vec4 color;
void main() {
    gl_FragColor = color;
}"#;

struct Lighting {
    composite: Material,
    add: Material,
    sub: Material,
    /// Adds a whole layer onto the light layer.
    add_layer: Material,
    /// Keeps a light's rings only where its mask is set.
    mask: Material,
    lut: Texture2D,
}

impl Lighting {
    fn new() -> Result<Lighting, String> {
        let composite = load_material(
            ShaderSource::Glsl {
                vertex: COMPOSITE_VERTEX,
                fragment: COMPOSITE_FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![UniformDesc::new("Dim", UniformType::Float1)],
                textures: vec!["Light".into(), "Lut".into()],
                ..Default::default()
            },
        )
        .map_err(|e| format!("composite shader: {e:?}"))?;
        let blend = |eq| {
            load_material(
                ShaderSource::Glsl {
                    vertex: PLAIN_VERTEX,
                    fragment: PLAIN_FRAGMENT,
                },
                MaterialParams {
                    pipeline_params: PipelineParams {
                        color_blend: Some(BlendState::new(eq, BlendFactor::One, BlendFactor::One)),
                        alpha_blend: Some(BlendState::new(
                            Equation::Add,
                            BlendFactor::Zero,
                            BlendFactor::One,
                        )),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .map_err(|e| format!("light shader: {e:?}"))
        };
        let add = blend(Equation::Add)?;
        let sub = blend(Equation::ReverseSubtract)?;
        let layer = |fragment, color: BlendState| {
            load_material(
                ShaderSource::Glsl {
                    vertex: COMPOSITE_VERTEX,
                    fragment,
                },
                MaterialParams {
                    pipeline_params: PipelineParams {
                        color_blend: Some(color),
                        alpha_blend: Some(BlendState::new(
                            Equation::Add,
                            BlendFactor::Zero,
                            BlendFactor::One,
                        )),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .map_err(|e| format!("light layer shader: {e:?}"))
        };
        let add_layer = layer(
            COPY_FRAGMENT,
            BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::One),
        )?;
        let mask = layer(
            MASK_FRAGMENT,
            BlendState::new(
                Equation::Add,
                BlendFactor::Zero,
                BlendFactor::Value(BlendValue::SourceColor),
            ),
        )?;
        let table = palette::light_table();
        let lut =
            Texture2D::from_rgba8(palette::COUNT as u16, (palette::LEVELS * 2) as u16, &table);
        lut.set_filter(FilterMode::Nearest);
        Ok(Lighting {
            composite,
            add,
            sub,
            add_layer,
            mask,
            lut,
        })
    }
}

/// A light: rings of growing size, each adding one step.
struct Light {
    at: Vec2,
    radii: &'static [f32],
    warm: usize,
    /// The map cell the light shines from. Walls between it and a spot
    /// keep the light off that spot.
    from: Option<(i32, i32)>,
}

/// Part of the scene as the light mask sees it, in drawing order.
enum Piece {
    /// A wall block: its top and two front faces.
    Block(i32, i32),
    /// A sprite standing in a cell: lit when that cell is.
    Sprite(Id, Vec2, (i32, i32)),
}

/// Which cells around `from` a light reaches, for `r` cells each way.
struct Reach {
    x0: i32,
    y0: i32,
    n: i32,
    seen: Vec<bool>,
}

impl Reach {
    fn new(map: &Map, from: (i32, i32), r: i32) -> Reach {
        let n = 2 * r + 1;
        let (x0, y0) = (from.0 - r, from.1 - r);
        let mut seen = vec![false; (n * n) as usize];
        let src = tile_center(from.0, from.1);
        let blocked = |x: i32, y: i32| (x, y) != from && map.get(x, y).blocks_light();
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (x0 + i, y0 + j);
                if !map.in_bounds(x, y) || map.get(x, y).blocks_light() {
                    continue;
                }
                let c = tile_center(x, y);
                // Any of five points in the cell seen from the source will do.
                let spots = [
                    c,
                    c + vec2(-0.3, -0.3),
                    c + vec2(0.3, -0.3),
                    c + vec2(-0.3, 0.3),
                    c + vec2(0.3, 0.3),
                ];
                seen[(j * n + i) as usize] = spots.iter().any(|&p| {
                    let d = p - src;
                    let steps = (d.length() * 8.0).ceil().max(1.0) as i32;
                    (1..steps).all(|k| {
                        let q = src + d * (k as f32 / steps as f32);
                        let (qx, qy) = tile_at(q);
                        (qx, qy) == (x, y) || !blocked(qx, qy)
                    })
                });
            }
        }
        Reach { x0, y0, n, seen }
    }

    fn lit(&self, x: i32, y: i32) -> bool {
        let (i, j) = (x - self.x0, y - self.y0);
        i >= 0 && j >= 0 && i < self.n && j < self.n && self.seen[(j * self.n + i) as usize]
    }
}

pub struct Renderer {
    art: Art,
    atlas_index: Texture2D,
    atlas_color: Texture2D,
    lighting: Option<Lighting>,
    /// Why lighting could not start, for the app to report.
    pub lighting_error: Option<String>,
    index_t: RenderTarget,
    light_t: RenderTarget,
    world_t: RenderTarget,
    ui_t: RenderTarget,
    pub scale: f32,
    pub vw: f32,
    pub vh: f32,
    /// Smoothed camera centre, in screen-plane pixels.
    cam: Vec2,
    /// Top-left of the world layer in screen-plane pixels, whole.
    origin: Vec2,
    /// What is left between `origin` and the true camera, 0..1.
    frac: Vec2,
    /// Steps to darken the world by this frame, for fades and menus.
    dim: f32,
    /// Drawing palette indices (true) or colours.
    indexed: bool,
    lights: Vec<Light>,
    shadows: Vec<(Vec2, f32, f32)>,
    /// One light's mask, and its rings before they are added in.
    mask_t: RenderTarget,
    beam_t: RenderTarget,
    /// Walls and standing sprites as drawn this frame, back to front.
    pieces: RefCell<Vec<Piece>>,
    /// The cell whose sprites are being drawn, while it is noted.
    owner: Cell<Option<(i32, i32)>>,
    banner: Option<(String, f32)>,
    last_level: Option<Level>,
    time: f32,
}

fn target(w: f32, h: f32) -> RenderTarget {
    let t = render_target(w as u32, h as u32);
    t.texture.set_filter(FilterMode::Nearest);
    t
}

fn camera_for(t: &RenderTarget, w: f32, h: f32) -> Camera2D {
    Camera2D {
        target: vec2(w / 2.0, h / 2.0),
        zoom: vec2(2.0 / w, 2.0 / h),
        render_target: Some(t.clone()),
        ..Default::default()
    }
}

/// Which of the four drawn facings a world direction looks like on screen.
fn facing_index(dir: Vec2) -> usize {
    let s = iso::to_screen(dir);
    let right = s.x >= 0.0;
    let front = s.y >= -0.05;
    match (front, right) {
        (true, true) => art::SE,
        (true, false) => art::SW,
        (false, true) => art::NE,
        (false, false) => art::NW,
    }
}

fn side_index(screen_dx: f32) -> usize {
    if screen_dx >= 0.0 { 0 } else { 1 }
}

fn bit_ramp(b: Bit) -> &'static [u8] {
    match b {
        Bit::Blood => &[UMBER, CRIMSON, RED, PINK],
        Bit::Wood => ramp::WOOD,
        Bit::Leaf => ramp::GRASS,
        Bit::Spark => &[FLAME, AMBER, YELLOW, palette::WHITE],
        Bit::Slime => ramp::SLIME,
        Bit::Bat => ramp::BAT,
        Bit::Metal => ramp::METAL,
        Bit::Ember => ramp::FIRE,
        Bit::Stone => ramp::STONE,
    }
}

impl Renderer {
    pub fn new() -> Self {
        let art = Art::build();
        let (w, h) = (art.sheet.w as u16, art.sheet.h as u16);
        let atlas_index = Texture2D::from_rgba8(w, h, &art.sheet.index);
        atlas_index.set_filter(FilterMode::Nearest);
        let atlas_color = Texture2D::from_rgba8(w, h, &art.sheet.color);
        atlas_color.set_filter(FilterMode::Nearest);
        let (lighting, lighting_error) = match Lighting::new() {
            Ok(l) => (Some(l), None),
            Err(e) => {
                eprintln!("lighting is off: {e}");
                (None, Some(format!("lighting is off: {e}")))
            }
        };
        let (scale, vw, vh) = view();
        Renderer {
            art,
            atlas_index,
            atlas_color,
            lighting,
            lighting_error,
            index_t: target(vw + 2.0, vh + 2.0),
            light_t: target(vw + 2.0, vh + 2.0),
            world_t: target(vw + 2.0, vh + 2.0),
            ui_t: target(vw, vh),
            scale,
            vw,
            vh,
            cam: Vec2::ZERO,
            origin: Vec2::ZERO,
            frac: Vec2::ZERO,
            dim: 0.0,
            indexed: false,
            lights: Vec::new(),
            shadows: Vec::new(),
            mask_t: target(vw + 2.0, vh + 2.0),
            beam_t: target(vw + 2.0, vh + 2.0),
            pieces: RefCell::new(Vec::new()),
            owner: Cell::new(None),
            banner: None,
            last_level: None,
            time: 0.0,
        }
    }

    pub fn lighting_on(&self) -> bool {
        self.lighting.is_some()
    }

    /// Starts a frame: resizes the layers to the window and readies the
    /// interface layer for drawing.
    pub fn begin(&mut self, dt: f32) {
        self.time += dt;
        self.dim = 0.0;
        let (scale, vw, vh) = view();
        if (vw, vh) != (self.vw, self.vh) {
            self.index_t = target(vw + 2.0, vh + 2.0);
            self.light_t = target(vw + 2.0, vh + 2.0);
            self.mask_t = target(vw + 2.0, vh + 2.0);
            self.beam_t = target(vw + 2.0, vh + 2.0);
            self.world_t = target(vw + 2.0, vh + 2.0);
            self.ui_t = target(vw, vh);
        }
        (self.scale, self.vw, self.vh) = (scale, vw, vh);
        // Nothing drawn this frame shows the last frame's world.
        set_camera(&camera_for(&self.world_t, vw + 2.0, vh + 2.0));
        clear_background(palette::color(INK));
        self.ui();
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
    }

    fn ui(&self) {
        set_camera(&camera_for(&self.ui_t, self.vw, self.vh));
    }

    /// Composites the world and puts both layers on the window.
    pub fn present(&self) {
        let ww = self.vw + 2.0;
        let wh = self.vh + 2.0;
        if let Some(l) = &self.lighting
            && self.indexed
        {
            set_camera(&camera_for(&self.world_t, ww, wh));
            l.composite
                .set_texture("Light", self.light_t.texture.clone());
            l.composite.set_texture("Lut", l.lut.clone());
            l.composite.set_uniform("Dim", self.dim);
            gl_use_material(&l.composite);
            draw_texture(&self.index_t.texture, 0.0, 0.0, WHITE);
            gl_use_default_material();
        }
        set_default_camera();
        clear_background(palette::color(INK));
        let s = self.scale;
        // The world layer has a pixel of margin all round; slide it by the
        // camera's leftover fraction in whole window pixels.
        let off = (vec2(1.0, 1.0) + self.frac) * s;
        draw_texture_ex(
            &self.world_t.texture,
            -off.x.round(),
            -off.y.round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(ww * s, wh * s)),
                ..Default::default()
            },
        );
        draw_texture_ex(
            &self.ui_t.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(self.vw * s, self.vh * s)),
                ..Default::default()
            },
        );
    }

    /// Converts a window position to virtual-screen pixels.
    pub fn to_virtual(&self, p: Vec2) -> Vec2 {
        (p / self.scale).floor()
    }

    /// Snaps the camera to a point, e.g. when a level starts.
    pub fn look_at(&mut self, p: Vec2) {
        self.cam = Self::cam_target(p);
    }

    fn cam_target(p: Vec2) -> Vec2 {
        iso::to_screen(p) - vec2(0.0, 18.0)
    }

    /// A world position on the world layer, in whole pixels.
    fn sp(&self, p: Vec2) -> Vec2 {
        (iso::to_screen(p) - self.origin).round()
    }

    // ---------------------------------------------------------- primitives

    /// Colour to draw a palette entry with on the current layer.
    fn ink(&self, i: u8) -> Color {
        if self.indexed {
            Color::new(i as f32 / 255.0, 0.0, 0.0, 1.0)
        } else {
            palette::color(i)
        }
    }

    fn spr(&self, id: Id, at: Vec2, flash: bool) {
        if let Some(cell) = self.owner.get() {
            self.pieces.borrow_mut().push(Piece::Sprite(id, at, cell));
        }
        let f = self.art.frame(id);
        let (tex, color) = if self.indexed {
            let c = if flash {
                Color::new(0.0, 1.0, 1.0, 1.0)
            } else {
                Color::new(1.0, 1.0, 0.0, 1.0)
            };
            (&self.atlas_index, c)
        } else {
            (&self.atlas_color, WHITE)
        };
        draw_texture_ex(
            tex,
            at.x + f.ox as f32,
            at.y + f.oy as f32,
            color,
            DrawTextureParams {
                source: Some(Rect::new(f.x as f32, f.y as f32, f.w as f32, f.h as f32)),
                ..Default::default()
            },
        );
    }

    /// A sprite on the interface layer, in its own colours.
    fn icon(&self, id: Id, at: Vec2) {
        let f = self.art.frame(id);
        draw_texture_ex(
            &self.atlas_color,
            (at.x + f.ox as f32).round(),
            (at.y + f.oy as f32).round(),
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(f.x as f32, f.y as f32, f.w as f32, f.h as f32)),
                ..Default::default()
            },
        );
    }

    fn sprite_rect(&self, id: Id, at: Vec2) -> Rect {
        let f = self.art.frame(id);
        Rect::new(
            at.x + f.ox as f32,
            at.y + f.oy as f32,
            f.w as f32,
            f.h as f32,
        )
    }

    /// Ellipse rows, for lights and shadows: whole pixels, hard edges.
    fn ellipse(c: Vec2, rx: f32, ry: f32, color: Color) {
        let ry = ry.max(1.0);
        let n = ry.ceil() as i32;
        for k in -n..n {
            let y = k as f32 + 0.5;
            let t = 1.0 - (y / ry).powi(2);
            if t <= 0.0 {
                continue;
            }
            let hw = (rx * t.sqrt()).round();
            draw_rectangle(
                c.x.round() - hw,
                c.y.round() + k as f32,
                hw * 2.0,
                1.0,
                color,
            );
        }
    }

    // ---------------------------------------------------------------- world

    /// The world without its hero or level banner, for the title screen.
    pub fn draw_world_backdrop(&mut self, w: &World, dt: f32) {
        self.last_level = None;
        self.draw_world_inner(w, dt, false);
        self.dim = self.dim.max(1.0);
    }

    pub fn draw_world(&mut self, w: &World, dt: f32) {
        self.draw_world_inner(w, dt, true);
        match &w.mode {
            Mode::Transition { t, .. } => {
                let k = 1.0 - ((t - 0.35).abs() / 0.35).min(1.0);
                self.dim = self.dim.max((k * 5.0).round());
            }
            Mode::GameOver { t } => self.dim = self.dim.max((t * 4.0).floor().min(3.0)),
            Mode::Victory { t } => self.dim = self.dim.max((t * 2.0).floor().min(3.0)),
            _ => {}
        }
    }

    fn draw_world_inner(&mut self, w: &World, dt: f32, with_player: bool) {
        if with_player && self.last_level != Some(w.level) {
            self.last_level = Some(w.level);
            self.cam = Self::cam_target(w.player.pos);
            let name = match w.level {
                Level::Overworld => "Thornvale",
                Level::Dungeon => "The Sunken Ruins",
            };
            self.banner = Some((name.to_string(), 0.0));
        }
        // Follow the hero smoothly, the same at any frame rate.
        let goal = Self::cam_target(w.player.pos);
        let k = 1.0 - (-dt * 9.0).exp();
        self.cam += (goal - self.cam) * k;
        if self.cam.distance(goal) > 400.0 {
            self.cam = goal;
        }
        // Keep the hero on whole pixels relative to the camera, so only the
        // world glides beneath and the hero never shivers.
        let cam = (self.cam - goal).round() + goal;
        let mut origin = cam - vec2(self.vw / 2.0, self.vh / 2.0) - vec2(1.0, 1.0);
        let whole = origin.floor();
        self.frac = origin - whole;
        origin = whole;
        if w.shake > 0.0 {
            let k = (w.shake * 12.0).ceil();
            origin += vec2(
                ((w.time * 47.0).sin() * k).round(),
                ((w.time * 31.0).cos() * k * 0.5).round(),
            );
        }
        self.origin = origin;

        self.indexed = self.lighting.is_some();
        let (ww, wh) = (self.vw + 2.0, self.vh + 2.0);
        let into = if self.indexed {
            &self.index_t
        } else {
            &self.world_t
        };
        set_camera(&camera_for(into, ww, wh));
        clear_background(self.ink(INK));

        let map = &w.stage().map;
        self.lights.clear();
        self.shadows.clear();
        let (x0, x1, y0, y1) = self.visible_range(map);
        let dungeon = map.kind == MapKind::Dungeon;
        let skip = |x: i32, y: i32| dungeon && !map.in_bounds(x, y);

        // Ground, two by two tiles per cell.
        for sy in y0 * 2..=y1 * 2 + 1 {
            for sx in x0 * 2..=x1 * 2 + 1 {
                let (cx, cy) = (sx.div_euclid(2), sy.div_euclid(2));
                if skip(cx, cy) {
                    continue;
                }
                self.draw_ground(map, sx, sy);
            }
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                if !skip(x, y) && map.get(x, y) == Tile::Exit {
                    self.spr(self.art.tiles.exit, self.sp(tile_center(x, y)), false);
                    self.lights.push(Light {
                        at: self.sp(tile_center(x, y)) - vec2(0.0, 10.0),
                        radii: &[70.0, 36.0],
                        warm: 0,
                        from: Some((x, y)),
                    });
                }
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
                if skip(x, y) {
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
            items.push((iso::depth(p.pos) + 0.01, Item::Thorn(p.pos, p.vel)));
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut hero: Option<(Id, Vec2, Rect)> = None;
        let mut hidden = false;
        self.pieces.borrow_mut().clear();
        for (_, item) in &items {
            // Note what is drawn, for the light masks.
            self.owner.set(match item {
                Item::Tile(x, y, t) if t.blocks_light() => {
                    self.pieces.borrow_mut().push(Piece::Block(*x, *y));
                    None
                }
                Item::Tile(x, y, _) => Some((*x, *y)),
                Item::Player(p) => Some(tile_at(p.pos)),
                Item::Enemy(e) => Some(tile_at(e.pos)),
                Item::Pickup(p) => Some(tile_at(p.pos)),
                Item::Sage(p) | Item::Thorn(p, _) => Some(tile_at(*p)),
            });
            match item {
                Item::Tile(x, y, t) => {
                    let r = self.draw_tall(map, *x, *y, *t, w.time);
                    if let (Some((_, _, hr)), Some(r)) = (&hero, r)
                        && r.overlaps(hr)
                        && matches!(
                            t,
                            Tile::Wall
                                | Tile::Cliff
                                | Tile::Tree
                                | Tile::DoorLocked
                                | Tile::Entrance
                        )
                    {
                        hidden = true;
                    }
                }
                Item::Player(p) => hero = self.draw_player(p, w),
                Item::Enemy(e) => self.draw_enemy(e, w),
                Item::Pickup(p) => self.draw_pickup(p),
                Item::Sage(p) => self.draw_sage(*p, w),
                Item::Thorn(p, v) => self.draw_thorn(*p, *v),
            }
        }
        self.owner.set(None);
        // The hero's outline shows through walls in front of them.
        if hidden
            && let Some((id, at, _)) = hero
            && let Some(edge) = self.art.hero.edge_of(id)
        {
            self.spr(edge, at, false);
        }
        // Particles: squares on whole pixels, a step darker as they age.
        for p in &w.particles {
            let s = self.sp(p.pos) - vec2(0.0, (p.z * Z_PX).round());
            let ramp = bit_ramp(p.bit);
            let k = (p.life / p.max_life).clamp(0.0, 0.999);
            let col = ramp[((k * ramp.len() as f32) as usize).min(ramp.len() - 1)];
            let sz = p.size as f32;
            draw_rectangle(s.x, s.y, sz, sz, self.ink(col));
        }

        if self.indexed {
            self.draw_light(w, map);
        }
    }

    fn draw_light(&mut self, w: &World, map: &Map) {
        let Some(l) = &self.lighting else {
            return;
        };
        let (ww, wh) = (self.vw + 2.0, self.vh + 2.0);
        set_camera(&camera_for(&self.light_t, ww, wh));
        let ambient = match map.kind {
            MapKind::Overworld => 4.0,
            MapKind::Dungeon => 1.0,
        };
        clear_background(Color::new(ambient * STEP, 0.0, 0.0, 1.0));
        // Shadows fall down and to the right, away from the light.
        gl_use_material(&l.sub);
        for &(at, rx, ry) in &self.shadows {
            Self::ellipse(at, rx, ry, Color::new(STEP, 0.0, 0.0, 1.0));
        }
        let mut lights: Vec<(Light, bool)> = Vec::new();
        if map.kind == MapKind::Dungeon
            && !w.player.has_sword
            && !matches!(w.mode, Mode::GameOver { .. })
        {
            // Without a torch the hero has a faint glow to find the way.
            lights.push((
                Light {
                    at: self.sp(w.player.pos) - vec2(0.0, 18.0),
                    radii: &[96.0, 52.0],
                    warm: 0,
                    from: Some(tile_at(w.player.pos)),
                },
                false,
            ));
        }
        // Lights flicker by whole steps, a few times a second.
        let tick = (self.time * 7.0) as i32;
        lights.extend(self.lights.drain(..).map(|l| (l, true)));
        for (i, (light, flicker)) in lights.iter().enumerate() {
            let jitter = if *flicker {
                (art::hash(i as i32, tick, 3) % 3) as f32 * 3.0
            } else {
                0.0
            };
            // Underground, walls stop the light: its rings are drawn on
            // their own, cut to what the light can reach, then added in.
            let masked = map.kind == MapKind::Dungeon && light.from.is_some();
            if masked {
                self.draw_light_mask(map, light, jitter);
                set_camera(&camera_for(&self.beam_t, ww, wh));
                clear_background(Color::new(0.0, 0.0, 0.0, 1.0));
            }
            let l = self.lighting.as_ref().expect("lighting is on");
            gl_use_material(&l.add);
            for (k, r) in light.radii.iter().enumerate() {
                // The innermost rings are firelight.
                let warm = if k + light.warm >= light.radii.len() {
                    0.5
                } else {
                    0.0
                };
                let r = r + jitter;
                Self::ellipse(light.at, r, r * 0.62, Color::new(STEP, warm, 0.0, 1.0));
            }
            if masked {
                gl_use_material(&l.mask);
                draw_texture(&self.mask_t.texture, 0.0, 0.0, WHITE);
                set_camera(&camera_for(&self.light_t, ww, wh));
                gl_use_material(&l.add_layer);
                draw_texture(&self.beam_t.texture, 0.0, 0.0, WHITE);
            }
        }
        gl_use_default_material();
    }

    /// Draws into `mask_t` where one light reaches: the floor it can see,
    /// the wall faces turned to it, and what stands in lit cells.
    fn draw_light_mask(&self, map: &Map, light: &Light, jitter: f32) {
        let (ww, wh) = (self.vw + 2.0, self.vh + 2.0);
        let Some(from) = light.from else {
            return;
        };
        let reach_px = light.radii.iter().fold(0.0f32, |a, &b| a.max(b)) + jitter;
        let r = (reach_px / 24.0).ceil() as i32 + 1;
        let reach = Reach::new(map, from, r);
        set_camera(&camera_for(&self.mask_t, ww, wh));
        gl_use_default_material();
        clear_background(Color::new(0.0, 0.0, 0.0, 1.0));
        let on = Color::new(0.0, 0.0, 1.0, 1.0);
        let off = Color::new(0.0, 0.0, 0.0, 1.0);
        let corner = |x: i32, y: i32, up: f32| self.sp(vec2(x as f32, y as f32)) - vec2(0.0, up);
        let quad = |a: Vec2, b: Vec2, c: Vec2, d: Vec2, col: Color| {
            draw_triangle(a, b, c, col);
            draw_triangle(a, c, d, col);
        };
        for y in from.1 - r..=from.1 + r {
            for x in from.0 - r..=from.0 + r {
                if reach.lit(x, y) {
                    quad(
                        corner(x, y, 0.0),
                        corner(x + 1, y, 0.0),
                        corner(x + 1, y + 1, 0.0),
                        corner(x, y + 1, 0.0),
                        on,
                    );
                }
            }
        }
        let h = art::BLOCK_H as f32;
        let near = |x: i32, y: i32| (x - from.0).abs() <= r + 2 && (y - from.1).abs() <= r + 2;
        for piece in self.pieces.borrow().iter() {
            match *piece {
                Piece::Block(x, y) => {
                    if !near(x, y) {
                        continue;
                    }
                    // A face is lit when the open cell in front of it is.
                    // A face onto nothing (the dungeon's outer edge) is lit
                    // when the light reaches its wall, up to two cells
                    // thick, from the other side.
                    let reached = (-2..=2)
                        .flat_map(|dy| (-2..=2).map(move |dx| (dx, dy)))
                        .any(|(dx, dy)| reach.lit(x + dx, y + dy));
                    let lit = |fx: i32, fy: i32| {
                        let open = map.in_bounds(fx, fy) && !map.get(fx, fy).blocks_light();
                        if (open && reach.lit(fx, fy)) || (!open && reached) {
                            on
                        } else {
                            off
                        }
                    };
                    quad(
                        corner(x + 1, y, 0.0),
                        corner(x + 1, y + 1, 0.0),
                        corner(x + 1, y + 1, h),
                        corner(x + 1, y, h),
                        lit(x + 1, y),
                    );
                    quad(
                        corner(x, y + 1, 0.0),
                        corner(x + 1, y + 1, 0.0),
                        corner(x + 1, y + 1, h),
                        corner(x, y + 1, h),
                        lit(x, y + 1),
                    );
                    quad(
                        corner(x, y, h),
                        corner(x + 1, y, h),
                        corner(x + 1, y + 1, h),
                        corner(x, y + 1, h),
                        off,
                    );
                }
                Piece::Sprite(id, at, (x, y)) => {
                    if !near(x, y) {
                        continue;
                    }
                    // The index atlas is blue wherever a sprite is solid.
                    let f = self.art.frame(id);
                    draw_texture_ex(
                        &self.atlas_index,
                        at.x + f.ox as f32,
                        at.y + f.oy as f32,
                        if reach.lit(x, y) { on } else { off },
                        DrawTextureParams {
                            source: Some(Rect::new(f.x as f32, f.y as f32, f.w as f32, f.h as f32)),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    fn visible_range(&self, map: &Map) -> (i32, i32, i32, i32) {
        let (ww, wh) = (self.vw + 2.0, self.vh + 2.0);
        let corners = [vec2(0.0, 0.0), vec2(ww, 0.0), vec2(0.0, wh), vec2(ww, wh)];
        let mut lo = vec2(f32::MAX, f32::MAX);
        let mut hi = vec2(f32::MIN, f32::MIN);
        for c in corners {
            let wp = iso::to_world(c + self.origin);
            lo = lo.min(wp);
            hi = hi.max(wp);
        }
        let margin = 2;
        let clamp_x = |v: i32| v.clamp(-12, map.w + 12);
        let clamp_y = |v: i32| v.clamp(-12, map.h + 12);
        (
            clamp_x(lo.x.floor() as i32 - margin),
            clamp_x(hi.x.ceil() as i32 + margin + 3),
            clamp_y(lo.y.floor() as i32 - margin),
            clamp_y(hi.y.ceil() as i32 + margin + 3),
        )
    }

    fn draw_ground(&self, map: &Map, sx: i32, sy: i32) {
        let cell = |sx: i32, sy: i32| map.get(sx.div_euclid(2), sy.div_euclid(2));
        let t = cell(sx, sy);
        // Top corner of this ground tile.
        let at = self.sp(vec2(sx as f32 / 2.0, sy as f32 / 2.0));
        let g = &self.art.tiles.ground;
        let h = art::hash(sx, sy, 77);
        let nbrs = [
            cell(sx, sy - 1),
            cell(sx + 1, sy),
            cell(sx, sy + 1),
            cell(sx - 1, sy),
        ];
        let mask = |f: &dyn Fn(Tile) -> bool| {
            nbrs.iter()
                .enumerate()
                .fold(0u8, |m, (i, &n)| if f(n) { m | (1 << i) } else { m })
        };
        let id = match t {
            Tile::Path | Tile::Entrance => {
                let m = mask(&|n| {
                    !matches!(n, Tile::Path | Tile::Bridge | Tile::Entrance | Tile::Cliff)
                });
                g.path[m as usize]
            }
            Tile::Water => {
                let land = |n: Tile| !matches!(n, Tile::Water | Tile::Bridge);
                let k = land(nbrs[0]) as usize | (land(nbrs[3]) as usize) << 1;
                g.water[k].at(self.time + (h % 4) as f32 * 0.0)
            }
            Tile::Bridge => {
                let (cx, cy) = (sx.div_euclid(2), sy.div_euclid(2));
                let along_y =
                    map.get(cx - 1, cy) == Tile::Water || map.get(cx + 1, cy) == Tile::Water;
                g.bridge[along_y as usize]
            }
            Tile::Flowers if !h.is_multiple_of(3) => {
                g.flowers[(h % 3) as usize].at(self.time + (h % 7) as f32 * 0.13)
            }
            Tile::Spikes => g.spikes,
            Tile::Cliff | Tile::Wall | Tile::DoorLocked => return,
            _ if map.kind == MapKind::Dungeon => g.floor[(h % 4) as usize],
            _ => g.grass[(h % 4) as usize],
        };
        self.spr(id, at, false);
    }

    /// Draws a standing tile; returns its rectangle for hiding checks.
    fn draw_tall(&mut self, map: &Map, x: i32, y: i32, t: Tile, time: f32) -> Option<Rect> {
        let c = self.sp(tile_center(x, y));
        let h = art::hash(x, y, 5);
        let ta = &self.art.tiles;
        let (id, shadow): (Id, Option<(Vec2, f32, f32)>) = match t {
            Tile::Tree => (
                ta.tree[(h % 2) as usize].at(time + (h % 11) as f32 * 0.17),
                Some((c + vec2(12.0, 4.0), 30.0, 12.0)),
            ),
            Tile::Bush => (
                ta.bush.at(time + (h % 9) as f32 * 0.21),
                Some((c + vec2(6.0, 3.0), 18.0, 7.0)),
            ),
            Tile::Rock => (
                ta.rock[(h % 2) as usize],
                Some((c + vec2(6.0, 3.0), 18.0, 7.0)),
            ),
            Tile::Cliff => (ta.cliff[(h % 2) as usize], None),
            Tile::Entrance => (ta.entrance, None),
            Tile::Sign => (ta.sign, Some((c + vec2(4.0, 2.0), 8.0, 3.0))),
            Tile::Wall => (ta.wall[(h % 3) as usize], None),
            Tile::Torch | Tile::TorchOut => {
                let lit = t == Tile::Torch;
                let base = if lit { ta.torch } else { ta.torch_out };
                self.spr(base, c, false);
                let flame_at = c + vec2(0.0, art::FLAME_Y as f32 + 3.0);
                if lit {
                    let f = ta.flame.at(time + (h % 5) as f32 * 0.07);
                    self.spr(f, flame_at, false);
                    self.lights.push(Light {
                        at: flame_at + vec2(0.0, -6.0),
                        radii: &[160.0, 104.0, 56.0],
                        warm: 1,
                        from: Some((x, y)),
                    });
                }
                self.shadows.push((c + vec2(6.0, 3.0), 12.0, 5.0));
                return Some(self.sprite_rect(base, c));
            }
            Tile::DoorLocked => {
                let left = map.get(x, y + 1).walkable_floor();
                (ta.door[(!left) as usize], None)
            }
            Tile::DoorOpen => {
                let left = map.get(x, y + 1).walkable_floor();
                (ta.doorway[(!left) as usize], None)
            }
            Tile::Chest => (ta.chest, Some((c + vec2(5.0, 3.0), 15.0, 5.0))),
            Tile::ChestOpen => (ta.chest_open, Some((c + vec2(5.0, 3.0), 15.0, 5.0))),
            _ => return None,
        };
        if let Some(s) = shadow {
            self.shadows.push(s);
        }
        self.spr(id, c, false);
        Some(self.sprite_rect(id, c))
    }

    fn draw_player(&mut self, p: &Player, w: &World) -> Option<(Id, Vec2, Rect)> {
        let at = self.sp(p.pos);
        self.shadows.push((at + vec2(2.0, 2.0), 9.0, 3.0));
        self.shadows.push((at + vec2(2.0, 2.0), 5.0, 2.0));
        let f = facing_index(p.facing);
        let hero = &self.art.hero;
        // Underground the hero carries a torch in the free hand.
        let torch = p.has_sword && w.stage().map.kind == MapKind::Dungeon;
        let set = if torch {
            &hero.lit
        } else if p.has_sword {
            &hero.armed
        } else {
            &hero.plain
        };
        let (attack, hurt_pose) = if torch {
            (&hero.lit_attack, &hero.lit_hurt)
        } else {
            (&hero.attack, &hero.hurt)
        };
        let hurt_for = crate::game::HURT_TIME - p.hurt_t;
        let hurt = p.hurt_t > 0.0
            && hurt_for < 0.25
            && p.hp < p.max_hp + 1
            && !matches!(w.mode, Mode::Dialog(_));
        let id = if p.swinging() {
            attack[f].once(p.swing_progress() * attack[f].total())
        } else if hurt && p.hurt_t > 0.0 && w.player.knock.length() > 0.5 {
            hurt_pose[f]
        } else if p.moving && matches!(w.mode, Mode::Playing) {
            set.walk[f].at(p.walk_t / 10.0)
        } else {
            set.idle[f].at(self.time)
        };
        // White for the first moments of a hit, then a blink while safe.
        let flash = p.hurt_t > 0.0 && hurt_for < 0.12 && w.player.knock.length() > 0.5;
        let blink_off =
            p.hurt_t > 0.0 && !flash && hurt_for > 0.12 && ((p.hurt_t * 14.0) as i32) % 2 == 1;
        if !blink_off {
            self.spr(id, at, flash);
        }
        if let Some(top) = hero.flame_of(id) {
            let flame = hero.flame.at(self.time);
            self.spr(flame, at + top + vec2(0.0, 1.0), false);
            self.lights.push(Light {
                at: at + top - vec2(0.0, 4.0),
                radii: &[128.0, 80.0, 40.0],
                warm: 1,
                from: Some(tile_at(p.pos)),
            });
        }
        Some((id, at, self.sprite_rect(id, at)))
    }

    fn draw_sage(&mut self, pos: Vec2, w: &World) {
        let at = self.sp(pos);
        self.shadows.push((at + vec2(2.0, 2.0), 10.0, 3.0));
        let dx = iso::to_screen(w.player.pos - pos).x;
        let id = self.art.sage[side_index(dx)].at(self.time);
        self.spr(id, at, false);
    }

    fn draw_enemy(&mut self, e: &Enemy, w: &World) {
        let at = self.sp(e.pos);
        let lift = vec2(0.0, (e.z * Z_PX).round());
        let to_player = iso::to_screen(w.player.pos - e.pos);
        let flash = e.hurt_t > 0.2;
        let a = &self.art;
        match e.kind {
            EnemyKind::Slime => {
                self.shadows
                    .push((at + vec2(2.0, 2.0), 9.0 - e.z * 8.0, 3.0));
                let side = side_index(iso::to_screen(e.vel).x);
                let id = if e.z > 0.03 {
                    a.slime.air[side]
                } else if e.hop_t < 0.06 || (e.timer < 0.12 && e.timer > 0.0) {
                    a.slime.crouch[side]
                } else {
                    a.slime.idle[side].at(e.anim)
                };
                self.spr(id, at - lift, flash);
            }
            EnemyKind::Bat => {
                self.shadows.push((at + vec2(2.0, 2.0), 6.0, 2.0));
                let id = a.bat.fly[side_index(to_player.x)].at(e.anim);
                self.spr(id, at - lift, flash);
            }
            EnemyKind::Knight => {
                self.shadows.push((at + vec2(2.0, 2.0), 9.0, 3.0));
                let chasing = e.pos.distance(w.player.pos) < 7.0;
                let dir = if chasing { w.player.pos - e.pos } else { e.vel };
                let moving = chasing || e.vel.length() > 0.1;
                let f = facing_index(if dir.length() > 0.01 {
                    dir
                } else {
                    vec2(0.0, 1.0)
                });
                let id = if moving {
                    a.knight.walk[f].at(e.anim)
                } else {
                    a.knight.idle[f].at(e.anim)
                };
                self.spr(id, at, flash);
            }
            EnemyKind::Boss => {
                self.shadows.push((at + vec2(6.0, 3.0), 33.0, 10.0));
                let dir = if e.phase == BossPhase::Charge || e.phase == BossPhase::WindUp {
                    iso::to_screen(e.charge_dir).x
                } else {
                    to_player.x
                };
                let side = side_index(dir);
                let b = &a.boss;
                let anim: &Anim = match e.phase {
                    BossPhase::Idle => &b.idle[side],
                    BossPhase::Stalk => &b.walk[side],
                    BossPhase::WindUp => &b.windup[side],
                    BossPhase::Charge => &b.charge[side],
                    BossPhase::Stunned => &b.stunned[side],
                    BossPhase::Volley => &b.volley[side],
                };
                let id = anim.at(e.anim);
                let glow = b.glow_of(id);
                self.spr(id, at, flash);
                if let Some(g) = glow
                    && !flash
                {
                    self.spr(g, at, false);
                }
                if e.phase != BossPhase::Idle {
                    self.lights.push(Light {
                        at: at - vec2(0.0, 52.0),
                        radii: &[60.0, 30.0],
                        warm: 2,
                        from: Some(tile_at(e.pos)),
                    });
                }
            }
        }
    }

    fn draw_pickup(&mut self, p: &Pickup) {
        let at = self.sp(p.pos);
        let bob = if p.z > 0.0 {
            0.0
        } else {
            ((p.age * 3.0).sin() * 1.5).round()
        };
        let lift = vec2(0.0, (p.z * Z_PX).round() + bob + 2.0);
        self.shadows.push((at + vec2(2.0, 1.0), 6.0, 2.0));
        let it = &self.art.items;
        let anim = match p.kind {
            PickupKind::Heart => &it.heart,
            PickupKind::Gem => &it.gem,
            PickupKind::BigGem => &it.big_gem,
            PickupKind::Key => &it.key,
            PickupKind::HeartContainer => &it.container,
            PickupKind::Thornheart => &it.thornheart,
        };
        let id = anim.at(p.age);
        // Fresh drops blink as they settle.
        self.spr(id, at - lift, false);
        if p.kind == PickupKind::Thornheart {
            self.lights.push(Light {
                at: at - lift - vec2(0.0, 12.0),
                radii: &[90.0, 50.0, 24.0],
                warm: 2,
                from: Some(tile_at(p.pos)),
            });
        }
    }

    fn draw_thorn(&mut self, pos: Vec2, vel: Vec2) {
        let at = self.sp(pos) - vec2(0.0, 16.0);
        let s = iso::to_screen(vel);
        let k = ((s.y.atan2(s.x) / (std::f32::consts::TAU / 8.0)).round() as i32).rem_euclid(8);
        self.shadows.push((self.sp(pos) + vec2(2.0, 1.0), 5.0, 2.0));
        self.spr(self.art.items.thorn[k as usize], at, false);
    }

    // ---------------------------------------------------------------- HUD

    pub fn draw_hud(&mut self, w: &World, dt: f32, show_prompts: bool) {
        self.ui();
        let p = &w.player;
        let ui = &self.art.ui;
        for i in 0..(p.max_hp / 2) {
            let at = vec2(8.0 + i as f32 * 11.0, 8.0);
            let filled = p.hp - i * 2;
            let id = if filled >= 2 {
                ui.heart_full
            } else if filled == 1 {
                ui.heart_half
            } else {
                ui.heart_empty
            };
            self.icon(id, at);
        }
        // Leave room for the touch pause button in the corner.
        let gx = self.vw - if show_prompts { 48.0 } else { 80.0 };
        self.icon(ui.gem, vec2(gx, 8.0));
        text_shadow(&format!("{:03}", p.gems), gx + 8.0, 15.0, 1.0, CREAM);
        if w.level == Level::Dungeon || p.keys > 0 {
            self.icon(ui.key, vec2(gx - 34.0, 9.0));
            text_shadow(&format!("{}", p.keys), gx - 20.0, 15.0, 1.0, CREAM);
        }

        if let Some(b) = w.active_boss() {
            let bw = (self.vw * 0.4).min(220.0).round();
            let x = ((self.vw - bw) / 2.0).round();
            let y = 30.0;
            text_centered("WARDEN OF THE HEART", self.vw / 2.0, y - 4.0, 1.0, AMBER);
            rect(x - 2.0, y - 2.0, bw + 4.0, 8.0, INK);
            rect(x - 1.0, y - 1.0, bw + 2.0, 6.0, CREAM);
            rect(x, y, bw, 4.0, NIGHT);
            let k = b.hp.max(0) as f32 / EnemyKind::Boss.max_hp() as f32;
            rect(x, y, (bw * k).round(), 4.0, RED);
            rect(x, y, (bw * k).round(), 1.0, PINK);
        }

        if let Some(hint) = w.interaction_hint().filter(|_| show_prompts) {
            let ps = self.sp(w.player.pos) - self.frac - vec2(1.0, 1.0) - vec2(0.0, 60.0);
            let tw = text_width(hint, 1.0);
            let bx = (ps.x - tw / 2.0 - 4.0).round();
            rect(bx - 1.0, ps.y - 10.0, tw + 10.0, 13.0, CREAM);
            rect(bx, ps.y - 9.0, tw + 8.0, 11.0, INK);
            text(hint, bx + 4.0, ps.y, 1.0, CREAM);
        }

        if let Some((name, t)) = &mut self.banner {
            *t += dt;
            let t = *t;
            // Fades in and out a palette step at a time.
            let steps = if t < 0.4 {
                ((0.4 - t) / 0.1).ceil() as i32
            } else {
                (((t - 2.6) / 0.1).ceil() as i32).max(0)
            };
            if steps < 5 {
                let y = (self.vh * 0.3).round();
                let col = palette::step(CREAM, -steps);
                let s = 2.0;
                let tw = text_width(name, s);
                text(
                    name,
                    (self.vw / 2.0 - tw / 2.0 + s).round(),
                    y + s,
                    s,
                    palette::step(INK, 0),
                );
                text(name, (self.vw / 2.0 - tw / 2.0).round(), y, s, col);
            } else if t > 1.0 {
                self.banner = None;
            }
        }

        match &w.mode {
            Mode::Dialog(d) => self.draw_dialog(d.current(), d.visible_chars(), d.line_done()),
            Mode::GameOver { t } => {
                text_centered(
                    "YOU FELL",
                    self.vw / 2.0,
                    (self.vh * 0.42).round(),
                    3.0,
                    PINK,
                );
                if *t > 1.2 {
                    text_centered(
                        "Press action to rise again",
                        self.vw / 2.0,
                        (self.vh * 0.58).round(),
                        1.0,
                        CREAM,
                    );
                }
            }
            _ => {}
        }
    }

    fn draw_dialog(&self, line: &str, shown: usize, done: bool) {
        let bw = (self.vw - 24.0).min(520.0).round();
        let h = 58.0;
        let x = ((self.vw - bw) / 2.0).round();
        let y = self.vh - h - 10.0;
        frame_box(x, y, bw, h);
        let full = wrap(line, bw - 24.0, 1.0);
        // Lay out the full line, then reveal it character by character, so
        // words never jump between lines as they appear.
        let mut left = line.chars().take(shown).count();
        for (i, l) in full.iter().enumerate().take(4) {
            let n = l.chars().count();
            let part: String = l.chars().take(left).collect();
            text(&part, x + 12.0, y + 16.0 + i as f32 * 12.0, 1.0, CREAM);
            left = left.saturating_sub(n + 1);
        }
        if done && (self.time * 3.0) as i32 % 2 == 0 {
            self.icon(self.art.ui.more, vec2(x + bw - 16.0, y + h - 10.0));
        }
    }

    // ---------------------------------------------------------------- screens

    /// The title screen. With saved games it offers `menu` in place of the
    /// "press to begin" prompt, and returns each item's rectangle.
    pub fn draw_title(&mut self, show_keys: bool, menu: Option<(&[String], usize)>) -> Vec<Rect> {
        self.ui();
        self.dim = self.dim.max(1.0);
        let cx = (self.vw / 2.0).round();
        let top = ((self.vh - 360.0) / 2.0).max(0.0).round() + 70.0;
        let bob = ((self.time * 1.5).sin() * 1.5).round();
        let s = 4.0;
        let title = "THORNVALE";
        let tx = (cx - text_width(title, s) / 2.0).round();
        text(title, tx + 4.0, top + bob + 4.0, s, INK);
        text(title, tx, top + bob + s, s, BROWN);
        text(title, tx, top + bob, s, YELLOW);
        text_centered("A tale of brambles and steel", cx, top + 26.0, 1.0, MIST);
        let mut rects = Vec::new();
        if let Some((items, selected)) = menu {
            let row = 16.0;
            let w = 140.0;
            for (i, item) in items.iter().enumerate() {
                let r = Rect::new(cx - w / 2.0, top + 60.0 + i as f32 * row, w, row - 2.0);
                let col = if i == selected {
                    rect(r.x, r.y, r.w, r.h, INK);
                    self.icon(self.art.ui.cursor, vec2(r.x + 6.0, r.y + 3.0));
                    YELLOW
                } else {
                    CREAM
                };
                text_centered(item, cx, r.y + 10.0, 1.0, col);
                rects.push(r);
            }
        } else if (self.time * 2.0) as i32 % 2 == 0 {
            let prompt = if show_keys {
                "Press Space to begin"
            } else {
                "Tap to begin"
            };
            text_centered(prompt, cx, top + 80.0, 1.0, CREAM);
        }
        if show_keys {
            let hint = "Move: WASD / arrows   Action: Space   Pause: Esc";
            let w = text_width(hint, 1.0) + 16.0;
            let y = self.vh - 32.0;
            rect(cx - w / 2.0, y - 10.0, w, 14.0, INK);
            text_centered(hint, cx, y, 1.0, CREAM);
        }
        let v = format!("v{}", crate::telemetry::version());
        text(&v, 4.0, self.vh - 4.0, 1.0, STEEL);
        rects
    }

    /// A short notice in the bottom corner, such as "Game saved". `alpha`
    /// from 1 to 0 darkens it a palette step at a time.
    pub fn draw_toast(&self, message: &str, alpha: f32) {
        if alpha <= 0.0 || message.is_empty() {
            return;
        }
        self.ui();
        let steps = ((1.0 - alpha) * 4.0).round() as i32;
        let tw = text_width(message, 1.0);
        let x = (self.vw - tw - 10.0).round();
        let y = self.vh - 10.0;
        rect(x - 4.0, y - 10.0, tw + 8.0, 14.0, INK);
        text(message, x, y, 1.0, palette::step(CREAM, -steps));
    }

    pub fn draw_victory(&mut self, w: &World, t: f32) {
        self.ui();
        if t < 0.8 {
            return;
        }
        let cx = (self.vw / 2.0).round();
        let top = ((self.vh - 360.0) / 2.0).max(0.0).round();
        text_centered("THORNVALE IS SAVED", cx, top + 90.0, 2.0, YELLOW);
        let secs = w.time as u32;
        let lines = [
            format!("Time       {}:{:02}", secs / 60, secs % 60),
            format!("Gems       {}", w.player.gems),
            format!("Hearts     {}", w.player.max_hp / 2),
            format!("Falls      {}", w.deaths),
        ];
        for (i, l) in lines.iter().enumerate() {
            text_shadow(l, cx - 54.0, top + 130.0 + i as f32 * 14.0, 1.0, CREAM);
        }
        if t > 2.5 && (self.time * 2.0) as i32 % 2 == 0 {
            text_centered(
                "Press action to return to the title",
                cx,
                self.vh - 30.0,
                1.0,
                CREAM,
            );
        }
    }

    /// Draws a menu and returns each item's rectangle in virtual pixels.
    pub fn draw_menu(&mut self, title: &str, items: &[String], selected: usize) -> Vec<Rect> {
        self.ui();
        self.dim = self.dim.max(2.0);
        let row = 16.0;
        let pw = 220.0f32.min(self.vw - 20.0).round();
        let ph = 36.0 + row * items.len() as f32;
        let px = ((self.vw - pw) / 2.0).round();
        let py = ((self.vh - ph) / 2.0).max(4.0).round();
        frame_box(px, py, pw, ph);
        text_centered(title, self.vw / 2.0, py + 20.0, 2.0, YELLOW);
        let mut rects = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let r = Rect::new(px + 6.0, py + 28.0 + i as f32 * row, pw - 12.0, row - 2.0);
            let col = if i == selected {
                rect(r.x, r.y, r.w, r.h, DUSK);
                self.icon(self.art.ui.cursor, vec2(r.x + 4.0, r.y + 3.0));
                YELLOW
            } else {
                CREAM
            };
            text(item, r.x + 14.0, r.y + 10.0, 1.0, col);
            rects.push(r);
        }
        rects
    }

    pub fn draw_fps(&self, fps: i32) {
        self.ui();
        text_shadow(&format!("{fps} fps"), 4.0, self.vh - 14.0, 1.0, YELLOW);
    }

    // ---------------------------------------------------------------- touch

    /// On-screen controls, drawn into the virtual screen like everything else.
    pub fn draw_touch_controls(&self, c: &Controls, action_label: &str, in_game: bool) {
        self.ui();
        let l = input::layout();
        let v = |p: Vec2| (p / self.scale).round();
        let ui = &self.art.ui;
        self.icon(ui.pause, v(l.pause));
        if !in_game {
            return;
        }
        let (base, knob) = c.stick().unwrap_or((l.stick_home, l.stick_home));
        self.icon(ui.stick_base, v(base));
        self.icon(ui.stick_knob, v(knob));
        let a = v(l.action);
        self.icon(
            if c.action_held() {
                ui.button_down
            } else {
                ui.button
            },
            a,
        );
        let tw = text_width(action_label, 1.0);
        text_shadow(
            action_label,
            (a.x - tw / 2.0).round(),
            a.y + 3.0,
            1.0,
            CREAM,
        );
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

trait FloorCheck {
    fn walkable_floor(self) -> bool;
}

impl FloorCheck for Tile {
    fn walkable_floor(self) -> bool {
        !self.is_solid()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_stop_the_light() {
        let map = Map::parse(
            MapKind::Dungeon,
            &[
                "#######", //
                "#t_#__#", //
                "#@_#__#", //
                "#__#__#", //
                "#######",
            ],
            &[],
            &[],
        )
        .expect("test map");
        let reach = Reach::new(&map, (1, 1), 6);
        for cell in [(2, 1), (1, 2), (2, 2), (1, 3), (2, 3)] {
            assert!(reach.lit(cell.0, cell.1), "{cell:?} should be lit");
        }
        for cell in [(4, 1), (5, 1), (4, 2), (5, 3), (3, 2), (0, 0)] {
            assert!(!reach.lit(cell.0, cell.1), "{cell:?} should be dark");
        }
    }

    #[test]
    fn facings_follow_the_screen() {
        assert_eq!(
            facing_index(iso::screen_dir_to_world(vec2(1.0, 1.0))),
            art::SE
        );
        assert_eq!(
            facing_index(iso::screen_dir_to_world(vec2(-1.0, 1.0))),
            art::SW
        );
        assert_eq!(
            facing_index(iso::screen_dir_to_world(vec2(1.0, -1.0))),
            art::NE
        );
        assert_eq!(
            facing_index(iso::screen_dir_to_world(vec2(-1.0, -1.0))),
            art::NW
        );
    }
}
