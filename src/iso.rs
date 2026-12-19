//! Isometric projection helpers.
//!
//! World space is measured in tiles: `x` runs down-right on screen and `y`
//! runs down-left. Screen space is in virtual pixels with `y` pointing down.

use macroquad::math::{Vec2, vec2};

/// Width of a tile's diamond in virtual pixels.
pub const TILE_W: f32 = 32.0;
/// Height of a tile's diamond in virtual pixels.
pub const TILE_H: f32 = 16.0;
/// Height of a full wall block in virtual pixels.
pub const BLOCK_H: f32 = 16.0;

/// Projects a world position onto the screen plane (ground level).
pub fn to_screen(p: Vec2) -> Vec2 {
    vec2((p.x - p.y) * TILE_W * 0.5, (p.x + p.y) * TILE_H * 0.5)
}

/// Inverse of [`to_screen`]: the ground position under a screen point.
pub fn to_world(s: Vec2) -> Vec2 {
    let a = s.x / (TILE_W * 0.5);
    let b = s.y / (TILE_H * 0.5);
    vec2((a + b) * 0.5, (b - a) * 0.5)
}

/// Converts a direction the player pushes on screen (stick or keys) into a
/// unit direction in world space, so "up" walks up the screen.
pub fn screen_dir_to_world(d: Vec2) -> Vec2 {
    if d.length_squared() < 1e-6 {
        return Vec2::ZERO;
    }
    let w = to_world(d);
    w.normalize_or_zero() * d.length().min(1.0)
}

/// The on-screen direction of a world direction, normalised.
pub fn world_dir_to_screen(d: Vec2) -> Vec2 {
    to_screen(d).normalize_or_zero()
}

/// Painter's-algorithm depth: larger values are closer to the viewer.
pub fn depth(p: Vec2) -> f32 {
    p.x + p.y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn round_trips() {
        for p in [vec2(0.0, 0.0), vec2(3.5, -2.0), vec2(10.25, 7.75)] {
            assert!(close(to_world(to_screen(p)), p));
        }
    }

    #[test]
    fn tile_corners_form_a_diamond() {
        assert!(close(
            to_screen(vec2(1.0, 0.0)),
            vec2(TILE_W / 2.0, TILE_H / 2.0)
        ));
        assert!(close(
            to_screen(vec2(0.0, 1.0)),
            vec2(-TILE_W / 2.0, TILE_H / 2.0)
        ));
        assert!(close(to_screen(vec2(1.0, 1.0)), vec2(0.0, TILE_H)));
    }

    #[test]
    fn screen_up_walks_up_the_screen() {
        let w = screen_dir_to_world(vec2(0.0, -1.0));
        assert!((w.length() - 1.0).abs() < 1e-4);
        let s = to_screen(w);
        assert!(s.x.abs() < 1e-4 && s.y < 0.0);
    }

    #[test]
    fn screen_right_walks_right() {
        let w = screen_dir_to_world(vec2(1.0, 0.0));
        let s = to_screen(w);
        assert!(s.y.abs() < 1e-4 && s.x > 0.0);
    }

    #[test]
    fn partial_stick_keeps_magnitude() {
        let w = screen_dir_to_world(vec2(0.5, 0.0));
        assert!((w.length() - 0.5).abs() < 1e-4);
        assert_eq!(screen_dir_to_world(Vec2::ZERO), Vec2::ZERO);
    }
}
