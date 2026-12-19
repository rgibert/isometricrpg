//! The game's icon, drawn procedurally so it can be rendered at any size:
//! a sword planted in an isometric block of turf.

type Rgba = [f32; 4];

const CLEAR: Rgba = [0.0, 0.0, 0.0, 0.0];

fn hex(c: u32) -> Rgba {
    [
        ((c >> 16) & 0xff) as f32 / 255.0,
        ((c >> 8) & 0xff) as f32 / 255.0,
        (c & 0xff) as f32 / 255.0,
        1.0,
    ]
}

fn in_rounded_rect(u: f32, v: f32, r: f32) -> bool {
    let cx = u.clamp(r, 1.0 - r);
    let cy = v.clamp(r, 1.0 - r);
    (u - cx).powi(2) + (v - cy).powi(2) <= r * r
}

/// The art itself, in a unit square. `None` means transparent.
fn art(u: f32, v: f32) -> Option<Rgba> {
    // Sword, drawn over the block.
    let x = (u - 0.5).abs();
    if (0.115..=0.165).contains(&v) && x <= 0.045 {
        return Some(hex(0xe8b931)); // pommel
    }
    if (0.165..0.27).contains(&v) && x <= 0.03 {
        return Some(if ((v * 60.0) as i32) % 2 == 0 {
            hex(0x6b4226)
        } else {
            hex(0x8a5a35)
        });
    }
    if (0.27..0.315).contains(&v) && x <= 0.14 {
        if x <= 0.025 {
            return Some(hex(0xd83a4a)); // gem in the guard
        }
        return Some(hex(0xe8b931));
    }
    if (0.315..0.6).contains(&v) {
        let half = if v > 0.55 {
            0.04 * (0.62 - v) / 0.07
        } else {
            0.04
        };
        if x <= half {
            return Some(if u < 0.5 {
                hex(0xf2f6fa)
            } else {
                hex(0xaeb8c4)
            });
        }
    }
    // Isometric turf block.
    let (cx, cy, hw, hh, depth) = (0.5, 0.62, 0.34, 0.17, 0.13);
    let top = (u - cx).abs() / hw + (v - cy).abs() / hh;
    if top <= 1.0 {
        let checker = (((u - cx) / hw * 3.0 + (v - cy) / hh * 3.0).floor() as i32
            + ((v - cy) / hh * 3.0 - (u - cx) / hw * 3.0).floor() as i32)
            % 2
            == 0;
        return Some(if checker {
            hex(0x6cc35a)
        } else {
            hex(0x5aae4b)
        });
    }
    // Side faces: below the diamond's lower edges, down to `depth`.
    let edge_y = cy + hh * (1.0 - (u - cx).abs() / hw);
    if (u - cx).abs() <= hw && v > edge_y && v <= edge_y + depth {
        let grass_lip = v <= edge_y + 0.025;
        return Some(match (u < cx, grass_lip) {
            (true, true) => hex(0x4a9440),
            (false, true) => hex(0x3d7d35),
            (true, false) => hex(0x8a5a35),
            (false, false) => hex(0x6b4226),
        });
    }
    None
}

fn background(u: f32, v: f32) -> Rgba {
    if !in_rounded_rect(u, v, 0.18) {
        return CLEAR;
    }
    let top = hex(0x24515a);
    let bottom = hex(0x0f2a30);
    let mut c = [0.0; 4];
    for i in 0..3 {
        c[i] = top[i] + (bottom[i] - top[i]) * v;
    }
    c[3] = 1.0;
    // A soft glow behind the sword.
    let d = ((u - 0.5).powi(2) + (v - 0.4).powi(2)).sqrt();
    let glow = (1.0 - d / 0.4).max(0.0) * 0.25;
    for ch in c.iter_mut().take(3) {
        *ch = (*ch + glow).min(1.0);
    }
    c
}

/// Renders the icon as RGBA8 pixels. With `foreground_only`, the art is
/// drawn smaller on a transparent background, for Android adaptive icons.
pub fn render(size: u32, foreground_only: bool) -> Vec<u8> {
    const SS: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let v = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    let c = if foreground_only {
                        // Adaptive icons keep their content in the middle 66%.
                        let (au, av) = ((u - 0.5) / 0.62 + 0.5, (v - 0.5) / 0.62 + 0.5);
                        art(au, av).unwrap_or(CLEAR)
                    } else {
                        let (au, av) = ((u - 0.5) / 0.86 + 0.5, (v - 0.5) / 0.86 + 0.5);
                        match art(au, av) {
                            Some(c) if in_rounded_rect(u, v, 0.18) => c,
                            _ => background(u, v),
                        }
                    };
                    // Premultiply while averaging so edges blend cleanly.
                    for i in 0..3 {
                        acc[i] += c[i] * c[3];
                    }
                    acc[3] += c[3];
                }
            }
            let n = (SS * SS) as f32;
            let a = acc[3] / n;
            for &channel in acc.iter().take(3) {
                let v = if a > 0.0 { channel / n / a } else { 0.0 };
                out.push((v * 255.0).round() as u8);
            }
            out.push((a * 255.0).round() as u8);
        }
    }
    out
}

/// The window icon miniquad shows on Windows and Linux.
pub fn window_icon() -> macroquad::miniquad::conf::Icon {
    let mut icon = macroquad::miniquad::conf::Icon {
        small: [0; 16 * 16 * 4],
        medium: [0; 32 * 32 * 4],
        big: [0; 64 * 64 * 4],
    };
    icon.small.copy_from_slice(&render(16, false));
    icon.medium.copy_from_slice(&render(32, false));
    icon.big.copy_from_slice(&render(64, false));
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_expected_size_with_transparent_corners() {
        let px = render(32, false);
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(px[3], 0, "top-left corner is transparent");
        let centre = ((16 * 32 + 16) * 4 + 3) as usize;
        assert_eq!(px[centre], 255);
    }

    #[test]
    fn foreground_has_transparent_margin() {
        let px = render(64, true);
        assert_eq!(px[3], 0);
        assert!(px.chunks(4).any(|p| p[3] == 255));
    }
}
