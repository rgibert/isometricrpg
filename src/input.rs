//! Keyboard and touch input, turned into game intents. On touch screens the
//! left side is a floating stick and the right side is the action button.

use crate::game;
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub game: game::Input,
    pub pause: bool,
    pub up: bool,
    pub down: bool,
    pub confirm: bool,
    /// A touch or click that started this frame, in screen pixels.
    pub tap: Option<Vec2>,
}

pub struct Controls {
    stick_touch: Option<u64>,
    stick_origin: Vec2,
    stick_pos: Vec2,
    action_touch: Option<u64>,
    /// Set once a touch has been seen, to show the on-screen controls.
    pub touch_seen: bool,
}

pub struct Layout {
    pub stick_home: Vec2,
    pub stick_radius: f32,
    pub action: Vec2,
    pub action_radius: f32,
    pub pause: Vec2,
    pub pause_radius: f32,
}

/// Where the on-screen controls sit, in window pixels. They are laid out on
/// the game's virtual screen, so they line up with the pixels drawn there.
pub fn layout() -> Layout {
    let (k, vw, vh) = crate::render::view();
    Layout {
        stick_home: vec2(64.0, vh - 64.0) * k,
        stick_radius: 34.0 * k,
        action: vec2(vw - 60.0, vh - 64.0) * k,
        action_radius: 28.0 * k,
        pause: vec2(vw - 20.0, 20.0) * k,
        pause_radius: 12.0 * k,
    }
}

impl Default for Controls {
    fn default() -> Self {
        Self::new()
    }
}

impl Controls {
    pub fn new() -> Self {
        Controls {
            stick_touch: None,
            stick_origin: Vec2::ZERO,
            stick_pos: Vec2::ZERO,
            action_touch: None,
            touch_seen: cfg!(target_os = "android")
                || cfg!(target_os = "ios")
                || std::env::var_os("THORNVALE_TOUCH").is_some(),
        }
    }

    /// The stick's base and knob positions, when it is held.
    pub fn stick(&self) -> Option<(Vec2, Vec2)> {
        self.stick_touch
            .map(|_| (self.stick_origin, self.stick_pos))
    }

    pub fn action_held(&self) -> bool {
        self.action_touch.is_some()
    }

    pub fn poll(&mut self) -> Frame {
        let mut f = Frame::default();
        let l = layout();

        // Keyboard.
        let mut dir = Vec2::ZERO;
        if is_key_down(KeyCode::Left) || is_key_down(KeyCode::A) {
            dir.x -= 1.0;
        }
        if is_key_down(KeyCode::Right) || is_key_down(KeyCode::D) {
            dir.x += 1.0;
        }
        if is_key_down(KeyCode::Up) || is_key_down(KeyCode::W) {
            dir.y -= 1.0;
        }
        if is_key_down(KeyCode::Down) || is_key_down(KeyCode::S) {
            dir.y += 1.0;
        }
        let action_keys = [KeyCode::Space, KeyCode::J, KeyCode::Z, KeyCode::Enter];
        f.game.action = action_keys.iter().any(|&k| is_key_pressed(k));
        f.confirm = f.game.action;
        f.pause = [KeyCode::Escape, KeyCode::P, KeyCode::Back]
            .iter()
            .any(|&k| is_key_pressed(k));
        f.up = is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W);
        f.down = is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S);

        // Mouse clicks count as taps on desktop.
        if is_mouse_button_pressed(MouseButton::Left) {
            let (x, y) = mouse_position();
            f.tap = Some(vec2(x, y));
        }

        // Touch.
        for t in touches() {
            self.touch_seen = true;
            match t.phase {
                TouchPhase::Started => {
                    f.tap = Some(t.position);
                    if t.position.distance(l.pause) < l.pause_radius * 1.4 {
                        f.pause = true;
                    } else if t.position.x < screen_width() * 0.45 {
                        if self.stick_touch.is_none() {
                            self.stick_touch = Some(t.id);
                            self.stick_origin = t.position;
                            self.stick_pos = t.position;
                        }
                    } else {
                        self.action_touch = Some(t.id);
                        f.game.action = true;
                    }
                }
                TouchPhase::Moved | TouchPhase::Stationary => {
                    if self.stick_touch == Some(t.id) {
                        self.stick_pos = t.position;
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if self.stick_touch == Some(t.id) {
                        self.stick_touch = None;
                    }
                    if self.action_touch == Some(t.id) {
                        self.action_touch = None;
                    }
                }
            }
        }
        if self.stick_touch.is_some() {
            let mut offset = self.stick_pos - self.stick_origin;
            // The base follows a finger that drags far, like a floating stick.
            if offset.length() > l.stick_radius {
                self.stick_origin = self.stick_pos - offset.normalize() * l.stick_radius;
                offset = self.stick_pos - self.stick_origin;
            }
            let v = offset / l.stick_radius;
            if v.length() > 0.2 {
                dir = v;
            }
        }
        f.game.move_dir = dir.clamp_length_max(1.0);
        f
    }
}
