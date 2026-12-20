//! Thornvale: an isometric action adventure.

pub mod app;
pub mod art;
pub mod canvas;
pub mod font;
pub mod game;
pub mod icon;
pub mod input;
pub mod iso;
pub mod levels;
pub mod map;
pub mod palette;
pub mod pixelize;
pub mod render;
pub mod save;
pub mod settings;
pub mod synth;
pub mod telemetry;

use macroquad::window::Conf;

fn window_conf() -> Conf {
    Conf {
        window_title: "Thornvale".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        window_resizable: true,
        fullscreen: cfg!(any(target_os = "android", target_os = "ios")),
        icon: Some(icon::window_icon()),
        ..Default::default()
    }
}

/// Starts the game. Sentry is set up first so start-up failures are
/// reported too.
pub fn start() {
    let settings = settings::Settings::load();
    let telemetry = telemetry::Telemetry::init(&settings);
    macroquad::Window::from_config(window_conf(), app::run(telemetry, settings));
}

/// Android entry point, called by miniquad's Java activity.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn quad_main() {
    start();
}
