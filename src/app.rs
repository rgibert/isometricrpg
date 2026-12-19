//! The main loop: scenes, menus, audio playback and telemetry.

use crate::game::{Level, Mode, Sfx, World};
use crate::input::Controls;
use crate::render::Renderer;
use crate::settings::Settings;
use crate::synth;
use crate::telemetry::Telemetry;
use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};
use macroquad::miniquad;
use macroquad::prelude::*;

const ALL_SFX: [Sfx; 16] = [
    Sfx::Swing,
    Sfx::Hit,
    Sfx::EnemyDie,
    Sfx::Hurt,
    Sfx::Gem,
    Sfx::Heart,
    Sfx::Cut,
    Sfx::Door,
    Sfx::Chest,
    Sfx::Item,
    Sfx::Text,
    Sfx::BossRoar,
    Sfx::Thorn,
    Sfx::Victory,
    Sfx::Stairs,
    Sfx::Locked,
];

const MUSIC_VOLUME: f32 = 0.55;

struct Audio {
    sfx: Vec<(Sfx, Sound)>,
    overworld: Option<Sound>,
    dungeon: Option<Sound>,
    playing: Option<Level>,
}

impl Audio {
    async fn load() -> Audio {
        let mut sfx = Vec::new();
        for s in ALL_SFX {
            match load_sound_from_bytes(&synth::wav(&synth::sfx(s))).await {
                Ok(sound) => sfx.push((s, sound)),
                Err(err) => eprintln!("could not load sound {s:?}: {err}"),
            }
        }
        let overworld = load_sound_from_bytes(&synth::wav(&synth::overworld_music()))
            .await
            .ok();
        let dungeon = load_sound_from_bytes(&synth::wav(&synth::dungeon_music()))
            .await
            .ok();
        Audio {
            sfx,
            overworld,
            dungeon,
            playing: None,
        }
    }

    fn play(&self, s: Sfx, settings: &Settings) {
        if !settings.sound {
            return;
        }
        if let Some((_, sound)) = self.sfx.iter().find(|(k, _)| *k == s) {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: 0.8,
                },
            );
        }
    }

    fn track(&self, level: Level) -> Option<&Sound> {
        match level {
            Level::Overworld => self.overworld.as_ref(),
            Level::Dungeon => self.dungeon.as_ref(),
        }
    }

    /// Starts or stops the background loop to match `want`.
    fn music(&mut self, want: Option<Level>, settings: &Settings) {
        let want = want.filter(|_| settings.music);
        if want == self.playing {
            return;
        }
        if let Some(t) = self.playing.and_then(|l| self.track(l)) {
            stop_sound(t);
        }
        if let Some(t) = want.and_then(|l| self.track(l)) {
            play_sound(
                t,
                PlaySoundParams {
                    looped: true,
                    volume: MUSIC_VOLUME,
                },
            );
        }
        self.playing = want;
    }
}

/// Notices when the app goes to the background, to pause the game.
#[derive(Default)]
struct Lifecycle {
    minimized: bool,
}

impl miniquad::EventHandler for Lifecycle {
    fn update(&mut self) {}
    fn draw(&mut self) {}
    fn window_minimized_event(&mut self) {
        self.minimized = true;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuItem {
    Resume,
    Music,
    Sound,
    CrashReports,
    Performance,
    Title,
    Quit,
}

fn menu_items() -> Vec<MenuItem> {
    let mut v = vec![
        MenuItem::Resume,
        MenuItem::Music,
        MenuItem::Sound,
        MenuItem::CrashReports,
        MenuItem::Performance,
        MenuItem::Title,
    ];
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        v.push(MenuItem::Quit);
    }
    v
}

fn on_off(b: bool) -> &'static str {
    if b { "On" } else { "Off" }
}

fn label(item: MenuItem, s: &Settings) -> String {
    match item {
        MenuItem::Resume => "Resume".into(),
        MenuItem::Music => format!("Music: {}", on_off(s.music)),
        MenuItem::Sound => format!("Sound effects: {}", on_off(s.sound)),
        MenuItem::CrashReports => format!("Crash reports: {}", on_off(s.crash_reports)),
        MenuItem::Performance => format!("Performance data: {}", on_off(s.performance)),
        MenuItem::Title => "Quit to title".into(),
        MenuItem::Quit => "Quit game".into(),
    }
}

enum Scene {
    Title,
    Playing { paused: bool, selected: usize },
}

pub async fn run(mut telemetry: Telemetry, mut settings: Settings) {
    simulate_mouse_with_touch(false);
    prevent_quit();
    let lifecycle_id = macroquad::input::utils::register_input_subscriber();
    let mut lifecycle = Lifecycle::default();

    let startup = telemetry.transaction("startup", "app.start");
    let span = startup
        .as_ref()
        .map(|t| t.start_child("audio.synthesize", "sounds and music"));
    let mut audio = Audio::load().await;
    if let Some(s) = span {
        s.finish();
    }
    let span = startup
        .as_ref()
        .map(|t| t.start_child("world.build", "levels"));
    let mut renderer = Renderer::new();
    let mut controls = Controls::new();
    let mut world = World::new();
    // The title screen drifts over the overworld.
    let mut backdrop = World::new();
    if let Some(s) = span {
        s.finish();
    }
    if let Some(t) = startup {
        t.finish();
    }

    let mut scene = Scene::Title;
    let mut title_t = 0.0f32;
    let mut show_fps = std::env::var_os("THORNVALE_FPS").is_some();

    loop {
        if is_quit_requested() {
            settings.save();
            telemetry.flush();
            break;
        }
        macroquad::input::utils::repeat_all_miniquad_input(&mut lifecycle, lifecycle_id);
        let dt = get_frame_time().min(1.0 / 20.0);
        let mut trace = telemetry.sample_frame(get_time());
        if let Some(t) = trace.as_mut() {
            t.phase("update");
        }

        let mut f = controls.poll();
        if show_fps && (f.game.action || f.pause || f.tap.is_some()) {
            eprintln!(
                "t={:.2} action={} pause={} tap={:?} pos={:?} mode={}",
                get_time(),
                f.game.action,
                f.pause,
                f.tap,
                world.player.pos,
                match world.mode {
                    Mode::Playing => "playing",
                    Mode::Dialog(_) => "dialog",
                    _ => "other",
                }
            );
        }
        if is_key_pressed(KeyCode::F3) {
            show_fps = !show_fps;
        }
        let show_keys = !controls.touch_seen;

        if std::mem::take(&mut lifecycle.minimized) {
            settings.save();
            telemetry.flush();
            if let Scene::Playing { paused, .. } = &mut scene {
                *paused = true;
            }
        }

        match &mut scene {
            Scene::Title => {
                title_t += dt;
                audio.music(Some(Level::Overworld), &settings);
                let path = vec2(
                    18.0 + (title_t * 0.11).sin() * 9.0,
                    9.0 + (title_t * 0.07).cos() * 5.0,
                );
                backdrop.player.pos = path;
                if f.confirm || f.tap.is_some() {
                    world = World::new();
                    #[cfg(debug_assertions)]
                    debug_warp(&mut world);
                    renderer.look_at(world.player.pos);
                    scene = Scene::Playing {
                        paused: false,
                        selected: 0,
                    };
                    audio.play(Sfx::Item, &settings);
                    telemetry.breadcrumb("game", "new game");
                }
            }
            Scene::Playing { paused, selected } => {
                let items = menu_items();
                if *paused {
                    if f.pause {
                        *paused = false;
                    }
                    if f.up {
                        *selected = (*selected + items.len() - 1) % items.len();
                    }
                    if f.down {
                        *selected = (*selected + 1) % items.len();
                    }
                    // Taps are hit-tested against last frame's menu layout.
                    let mut chosen = f.confirm.then_some(*selected);
                    if let Some(tap) = f.tap {
                        let v = renderer.to_virtual(tap);
                        let rects = menu_rects(renderer.vw, items.len());
                        if let Some(i) = rects.iter().position(|r| r.contains(v)) {
                            *selected = i;
                            chosen = Some(i);
                        }
                    }
                    if let Some(i) = chosen {
                        audio.play(Sfx::Text, &settings);
                        match items[i] {
                            MenuItem::Resume => *paused = false,
                            MenuItem::Music => settings.music = !settings.music,
                            MenuItem::Sound => settings.sound = !settings.sound,
                            MenuItem::CrashReports => {
                                settings.crash_reports = !settings.crash_reports
                            }
                            MenuItem::Performance => settings.performance = !settings.performance,
                            MenuItem::Title => {
                                scene = Scene::Title;
                                title_t = 0.0;
                            }
                            MenuItem::Quit => {
                                settings.save();
                                telemetry.flush();
                                break;
                            }
                        }
                        settings.save();
                        telemetry.apply(&settings);
                    }
                } else if f.pause {
                    *paused = true;
                    *selected = 0;
                    audio.play(Sfx::Text, &settings);
                } else {
                    // Any tap moves dialogs and screens along.
                    let waiting = matches!(
                        world.mode,
                        Mode::Dialog(_) | Mode::GameOver { .. } | Mode::Victory { .. }
                    );
                    if waiting && f.tap.is_some() {
                        f.game.action = true;
                    }
                    if let Mode::Victory { t } = world.mode
                        && t > 2.5
                        && f.game.action
                    {
                        scene = Scene::Title;
                        title_t = 0.0;
                    } else {
                        let before = world.level;
                        world.update(dt, &f.game);
                        for s in world.events.drain(..) {
                            audio.play(s, &settings);
                        }
                        if world.level != before {
                            let name = match world.level {
                                Level::Overworld => "overworld",
                                Level::Dungeon => "dungeon",
                            };
                            telemetry.breadcrumb("level", name);
                            telemetry.set_tag("level", name);
                        }
                    }
                }
                let track = match world.mode {
                    Mode::Victory { .. } | Mode::GameOver { .. } => None,
                    _ => Some(world.level),
                };
                audio.music(track, &settings);
            }
        }
        if matches!(scene, Scene::Title) {
            audio.music(Some(Level::Overworld), &settings);
        }

        // ------------------------------------------------------------ draw
        if let Some(t) = trace.as_mut() {
            t.phase("render");
        }
        renderer.begin(dt);
        let mut in_game = false;
        let mut action_label = "Act";
        match &scene {
            Scene::Title => {
                renderer.draw_world_backdrop(&backdrop, dt);
                renderer.draw_title(show_keys);
            }
            Scene::Playing { paused, selected } => {
                renderer.draw_world(&world, dt);
                if let Mode::Victory { t } = world.mode {
                    renderer.draw_victory(&world, t);
                } else {
                    renderer.draw_hud(&world, if *paused { 0.0 } else { dt }, show_keys);
                }
                if *paused {
                    let items = menu_items();
                    let labels: Vec<String> = items.iter().map(|&i| label(i, &settings)).collect();
                    renderer.draw_menu("PAUSED", &labels, *selected);
                } else {
                    in_game = matches!(world.mode, Mode::Playing);
                    action_label = world
                        .interaction_hint()
                        .unwrap_or(if world.player.has_sword {
                            "Sword"
                        } else {
                            "Act"
                        });
                }
            }
        }
        renderer.present();
        if show_fps {
            draw_text(
                format!("{} fps", get_fps()),
                10.0,
                screen_height() - 10.0,
                24.0,
                YELLOW,
            );
        }
        if controls.touch_seen {
            let show_pause = matches!(scene, Scene::Playing { .. });
            if show_pause {
                renderer.draw_touch_controls(&controls, action_label, in_game);
            }
        }

        if let Some(t) = trace.take() {
            let entities = world.stage().enemies.len() + world.particles.len();
            let level = match world.level {
                Level::Overworld => "overworld",
                Level::Dungeon => "dungeon",
            };
            t.finish(get_fps(), entities, level);
        }
        next_frame().await;
    }
}

/// The same layout [`Renderer::draw_menu`] uses, for hit-testing taps.
fn menu_rects(vw: f32, n: usize) -> Vec<Rect> {
    let row = 20.0;
    let pw = 230.0f32.min(vw - 20.0);
    let ph = 40.0 + row * n as f32;
    let px = (vw - pw) / 2.0;
    let py = ((crate::render::VH - ph) / 2.0).max(4.0);
    (0..n)
        .map(|i| Rect::new(px + 8.0, py + 30.0 + i as f32 * row, pw - 16.0, row - 2.0))
        .collect()
}

/// Debug builds can start elsewhere: `THORNVALE_WARP=dungeon` or `boss`.
#[cfg(debug_assertions)]
fn debug_warp(world: &mut World) {
    let Ok(to) = std::env::var("THORNVALE_WARP") else {
        return;
    };
    world.player.has_sword = true;
    if to == "victory" {
        world.mode = Mode::Victory { t: 3.0 };
        return;
    }
    if to == "entrance" {
        if let Some((x, y)) = world.overworld.map.find(crate::map::Tile::Entrance) {
            world.player.pos = crate::map::tile_center(x, y - 3);
        }
        return;
    }
    world.level = Level::Dungeon;
    world.player.pos = world.dungeon.map.start;
    if to == "boss"
        && let Some(b) = world
            .dungeon
            .enemies
            .iter()
            .find(|e| e.kind == crate::game::EnemyKind::Boss)
    {
        world.player.pos = b.pos + vec2(3.0, 2.0);
    }
}
