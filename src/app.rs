//! The main loop: scenes, menus, audio playback and telemetry.

use crate::game::{Level, Mode, Sfx, World};
use crate::input::Controls;
use crate::render::Renderer;
use crate::save::{self, AutoSave, Slot, Store};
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

/// The game advances in steps no longer than this, however fast or slow the
/// screen refreshes, so it plays at the same speed at 60 Hz and 120 Hz.
const STEP: f32 = 1.0 / 240.0;

/// Splits a frame's time into equal steps of at most [`STEP`].
fn steps(dt: f32) -> (usize, f32) {
    let n = (dt / STEP).ceil().max(1.0) as usize;
    (n, dt / n as f32)
}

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
    SaveGame,
    Music,
    Sound,
    AutoSave,
    CrashReports,
    Performance,
    Title,
    Quit,
}

fn menu_items() -> Vec<MenuItem> {
    let mut v = vec![
        MenuItem::Resume,
        MenuItem::SaveGame,
        MenuItem::Music,
        MenuItem::Sound,
        MenuItem::AutoSave,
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
        MenuItem::SaveGame => "Save game".into(),
        MenuItem::Music => format!("Music: {}", on_off(s.music)),
        MenuItem::Sound => format!("Sound effects: {}", on_off(s.sound)),
        MenuItem::AutoSave => format!("Auto-save: {}", on_off(s.autosave)),
        MenuItem::CrashReports => format!("Crash reports: {}", on_off(s.crash_reports)),
        MenuItem::Performance => format!("Performance data: {}", on_off(s.performance)),
        MenuItem::Title => "Quit to title".into(),
        MenuItem::Quit => "Quit game".into(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TitleItem {
    Continue,
    NewGame,
    LoadGame,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TitlePage {
    Main,
    Load,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PausePage {
    Main,
    Save,
}

enum Scene {
    Title {
        page: TitlePage,
        selected: usize,
    },
    Playing {
        menu: Option<PausePage>,
        selected: usize,
    },
}

impl Scene {
    fn title() -> Scene {
        Scene::Title {
            page: TitlePage::Main,
            selected: 0,
        }
    }
}

/// What the menus know about each save slot, read when they open rather
/// than every frame.
struct SaveIndex {
    slots: Vec<(Slot, Result<save::Summary, save::LoadError>)>,
}

impl SaveIndex {
    fn read(store: &Store) -> SaveIndex {
        SaveIndex {
            slots: Slot::all().map(|s| (s, store.summary(s))).collect(),
        }
    }

    fn get(&self, slot: Slot) -> Option<&Result<save::Summary, save::LoadError>> {
        self.slots.iter().find(|(s, _)| *s == slot).map(|(_, r)| r)
    }

    /// The most recently written save, for "Continue".
    fn latest(&self) -> Option<Slot> {
        self.slots
            .iter()
            .filter_map(|(s, r)| r.as_ref().ok().map(|sum| (*s, sum.saved_at)))
            .max_by_key(|&(_, at)| at)
            .map(|(s, _)| s)
    }

    fn label(&self, slot: Slot) -> String {
        let what = match self.get(slot) {
            Some(Ok(sum)) => sum.describe(),
            Some(Err(save::LoadError::Missing)) | None => "Empty".into(),
            Some(Err(_)) => "Damaged".into(),
        };
        format!("{}: {what}", slot.name())
    }

    fn title_items(&self) -> Vec<TitleItem> {
        if self.latest().is_some() {
            vec![TitleItem::Continue, TitleItem::NewGame, TitleItem::LoadGame]
        } else {
            Vec::new()
        }
    }
}

fn title_label(item: TitleItem) -> String {
    match item {
        TitleItem::Continue => "Continue",
        TitleItem::NewGame => "New game",
        TitleItem::LoadGame => "Load game",
    }
    .into()
}

/// Slots offered when saving: the manual ones, then Back.
fn save_slots() -> Vec<Slot> {
    Slot::manual().collect()
}

/// Slots offered when loading: the auto-save and the manual ones, then Back.
fn load_slots() -> Vec<Slot> {
    Slot::all().collect()
}

/// A short notice, such as "Game saved", that fades away.
#[derive(Default)]
struct Toast {
    message: String,
    t: f32,
}

impl Toast {
    const LIFE: f32 = 2.0;

    fn show(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.t = Self::LIFE;
    }

    fn alpha(&self) -> f32 {
        (self.t / 0.5).min(1.0)
    }
}

/// Moves a menu's selection with the keys and returns the item chosen by
/// the keys or by a tap on last frame's layout.
fn navigate(
    f: &crate::input::Frame,
    selected: &mut usize,
    n: usize,
    rects: &[Rect],
    renderer: &Renderer,
) -> Option<usize> {
    if n == 0 {
        return None;
    }
    *selected = (*selected).min(n - 1);
    if f.up {
        *selected = (*selected + n - 1) % n;
    }
    if f.down {
        *selected = (*selected + 1) % n;
    }
    let mut chosen = f.confirm.then_some(*selected);
    if let Some(tap) = f.tap {
        let v = renderer.to_virtual(tap);
        if let Some(i) = rects.iter().take(n).position(|r| r.contains(v)) {
            *selected = i;
            chosen = Some(i);
        }
    }
    chosen
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Overworld => "overworld",
        Level::Dungeon => "dungeon",
    }
}

/// Writes a save and says how it went.
fn write_save(
    store: &Store,
    slot: Slot,
    world: &World,
    telemetry: &Telemetry,
    toast: &mut Toast,
) -> bool {
    let tx = telemetry.transaction("save", "game.save");
    let result = store.save(slot, world);
    if let Some(t) = tx {
        t.finish();
    }
    match result {
        Ok(()) => {
            telemetry.breadcrumb("save", &format!("saved {}", slot.name()));
            toast.show(match slot {
                Slot::Auto => "Auto-saved".to_string(),
                Slot::Manual(_) => format!("Saved to {}", slot.name()),
            });
            true
        }
        Err(err) => {
            eprintln!("could not save {}: {err}", slot.name());
            telemetry.error(&format!("could not save {}: {err}", slot.name()));
            toast.show("Could not save");
            false
        }
    }
}

/// Reads a save, reporting files that exist but cannot be read.
fn read_save(store: &Store, slot: Slot, telemetry: &Telemetry, toast: &mut Toast) -> Option<World> {
    let tx = telemetry.transaction("load", "game.load");
    let result = store.load(slot);
    if let Some(t) = tx {
        t.finish();
    }
    match result {
        Ok(w) => {
            telemetry.breadcrumb("save", &format!("loaded {}", slot.name()));
            Some(w)
        }
        Err(save::LoadError::Missing) => None,
        Err(err) => {
            eprintln!("could not load {}: {err}", slot.name());
            telemetry.error(&format!("could not load {}: {err}", slot.name()));
            toast.show(format!("Could not load {}", slot.name()));
            None
        }
    }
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
        .map(|t| t.start_child("art.draw", "sprites, tiles and lighting"));
    let mut renderer = Renderer::new();
    if let Some(err) = &renderer.lighting_error {
        telemetry.error(err);
    }
    if let Some(s) = span {
        s.finish();
    }
    let span = startup
        .as_ref()
        .map(|t| t.start_child("world.build", "levels"));
    let mut controls = Controls::new();
    let mut world = World::new();
    // The title screen drifts over the overworld.
    let mut backdrop = World::new();
    let store = Store::new();
    let mut saves = SaveIndex::read(&store);
    if let Some(s) = span {
        s.finish();
    }
    if let Some(t) = startup {
        t.finish();
    }

    let mut scene = Scene::title();
    let mut title_t = 0.0f32;
    let mut show_fps = std::env::var_os("THORNVALE_FPS").is_some();
    let mut autosave = AutoSave::new();
    let mut toast = Toast::default();
    // Where last frame's menu items were drawn, for hit-testing taps.
    let mut menu_rects: Vec<Rect> = Vec::new();

    loop {
        let in_game = matches!(scene, Scene::Playing { .. });
        if is_quit_requested() {
            if in_game && settings.autosave && save::can_save(&world) {
                write_save(&store, Slot::Auto, &world, &telemetry, &mut toast);
            }
            settings.save();
            telemetry.flush();
            break;
        }
        macroquad::input::utils::repeat_all_miniquad_input(&mut lifecycle, lifecycle_id);
        let dt = get_frame_time().min(1.0 / 20.0);
        toast.t = (toast.t - dt).max(0.0);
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
            // The system may close a backgrounded app without warning.
            if in_game && settings.autosave && save::can_save(&world) {
                write_save(&store, Slot::Auto, &world, &telemetry, &mut toast);
            }
            settings.save();
            telemetry.flush();
            if let Scene::Playing { menu, selected } = &mut scene
                && menu.is_none()
            {
                *menu = Some(PausePage::Main);
                *selected = 0;
            }
        }

        // A game to start from the title screen, and whether it was loaded.
        let mut start: Option<(World, bool)> = None;
        match &mut scene {
            Scene::Title { page, selected } => {
                title_t += dt;
                audio.music(Some(Level::Overworld), &settings);
                let path = vec2(
                    18.0 + (title_t * 0.11).sin() * 9.0,
                    9.0 + (title_t * 0.07).cos() * 5.0,
                );
                backdrop.player.pos = path;
                match *page {
                    TitlePage::Main => {
                        let items = saves.title_items();
                        if items.is_empty() {
                            if f.confirm || f.tap.is_some() {
                                start = Some((World::new(), false));
                            }
                        } else if let Some(i) =
                            navigate(&f, selected, items.len(), &menu_rects, &renderer)
                        {
                            match items[i] {
                                TitleItem::Continue => {
                                    if let Some(slot) = saves.latest() {
                                        start = read_save(&store, slot, &telemetry, &mut toast)
                                            .map(|w| (w, true));
                                    }
                                    if start.is_none() {
                                        audio.play(Sfx::Locked, &settings);
                                        saves = SaveIndex::read(&store);
                                    }
                                }
                                TitleItem::NewGame => start = Some((World::new(), false)),
                                TitleItem::LoadGame => {
                                    audio.play(Sfx::Text, &settings);
                                    saves = SaveIndex::read(&store);
                                    *page = TitlePage::Load;
                                    *selected = 0;
                                }
                            }
                        }
                    }
                    TitlePage::Load => {
                        let slots = load_slots();
                        if f.pause {
                            audio.play(Sfx::Text, &settings);
                            *page = TitlePage::Main;
                            *selected = 0;
                        } else if let Some(i) =
                            navigate(&f, selected, slots.len() + 1, &menu_rects, &renderer)
                        {
                            if i == slots.len() {
                                audio.play(Sfx::Text, &settings);
                                *page = TitlePage::Main;
                                *selected = 0;
                            } else {
                                start = read_save(&store, slots[i], &telemetry, &mut toast)
                                    .map(|w| (w, true));
                                if start.is_none() {
                                    audio.play(Sfx::Locked, &settings);
                                    saves = SaveIndex::read(&store);
                                }
                            }
                        }
                    }
                }
            }
            Scene::Playing { menu, selected } => {
                match *menu {
                    Some(PausePage::Main) => {
                        let items = menu_items();
                        if f.pause {
                            *menu = None;
                        } else if let Some(i) =
                            navigate(&f, selected, items.len(), &menu_rects, &renderer)
                        {
                            audio.play(Sfx::Text, &settings);
                            match items[i] {
                                MenuItem::Resume => *menu = None,
                                MenuItem::SaveGame => {
                                    if save::can_save(&world) {
                                        saves = SaveIndex::read(&store);
                                        *menu = Some(PausePage::Save);
                                        *selected = 0;
                                    } else {
                                        toast.show("Can't save right now");
                                    }
                                }
                                MenuItem::Music => settings.music = !settings.music,
                                MenuItem::Sound => settings.sound = !settings.sound,
                                MenuItem::AutoSave => settings.autosave = !settings.autosave,
                                MenuItem::CrashReports => {
                                    settings.crash_reports = !settings.crash_reports
                                }
                                MenuItem::Performance => {
                                    settings.performance = !settings.performance
                                }
                                MenuItem::Title => {
                                    if settings.autosave && save::can_save(&world) {
                                        write_save(
                                            &store,
                                            Slot::Auto,
                                            &world,
                                            &telemetry,
                                            &mut toast,
                                        );
                                    }
                                    saves = SaveIndex::read(&store);
                                    scene = Scene::title();
                                    title_t = 0.0;
                                }
                                MenuItem::Quit => {
                                    if settings.autosave && save::can_save(&world) {
                                        write_save(
                                            &store,
                                            Slot::Auto,
                                            &world,
                                            &telemetry,
                                            &mut toast,
                                        );
                                    }
                                    settings.save();
                                    telemetry.flush();
                                    break;
                                }
                            }
                            settings.save();
                            telemetry.apply(&settings);
                        }
                    }
                    Some(PausePage::Save) => {
                        let slots = save_slots();
                        if f.pause {
                            audio.play(Sfx::Text, &settings);
                            *menu = Some(PausePage::Main);
                            *selected = 1;
                        } else if let Some(i) =
                            navigate(&f, selected, slots.len() + 1, &menu_rects, &renderer)
                        {
                            if i < slots.len()
                                && write_save(&store, slots[i], &world, &telemetry, &mut toast)
                            {
                                audio.play(Sfx::Item, &settings);
                                saves = SaveIndex::read(&store);
                            } else {
                                audio.play(Sfx::Text, &settings);
                            }
                            *menu = Some(PausePage::Main);
                            *selected = 1;
                        }
                    }
                    None if f.pause => {
                        *menu = Some(PausePage::Main);
                        *selected = 0;
                        audio.play(Sfx::Text, &settings);
                    }
                    None => {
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
                            saves = SaveIndex::read(&store);
                            scene = Scene::title();
                            title_t = 0.0;
                        } else {
                            let before = world.level;
                            let (n, step) = steps(dt);
                            for i in 0..n {
                                // A press counts once, in the first step.
                                let mut input = f.game;
                                input.action &= i == 0;
                                world.update(step, &input);
                            }
                            for s in world.events.drain(..) {
                                audio.play(s, &settings);
                            }
                            if world.level != before {
                                let name = level_name(world.level);
                                telemetry.breadcrumb("level", name);
                                telemetry.set_tag("level", name);
                            }
                            if std::mem::take(&mut world.checkpoint) {
                                autosave.checkpoint();
                            }
                            if settings.autosave && autosave.due(&world) {
                                write_save(&store, Slot::Auto, &world, &telemetry, &mut toast);
                            }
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
        if let Some((new, loaded)) = start {
            world = new;
            #[cfg(debug_assertions)]
            if !loaded {
                debug_warp(&mut world);
            }
            world.checkpoint = false;
            autosave.reset(&world);
            renderer.look_at(world.player.pos);
            scene = Scene::Playing {
                menu: None,
                selected: 0,
            };
            audio.play(Sfx::Item, &settings);
            telemetry.breadcrumb("game", if loaded { "load game" } else { "new game" });
            telemetry.set_tag("level", level_name(world.level));
        }
        if matches!(scene, Scene::Title { .. }) {
            audio.music(Some(Level::Overworld), &settings);
        }

        // ------------------------------------------------------------ draw
        if let Some(t) = trace.as_mut() {
            t.phase("render");
        }
        renderer.begin(dt);
        let mut in_game = false;
        let mut action_label = "Act";
        menu_rects.clear();
        match &scene {
            Scene::Title { page, selected } => {
                renderer.draw_world_backdrop(&backdrop, dt);
                match page {
                    TitlePage::Main => {
                        let items = saves.title_items();
                        let labels: Vec<String> = items.iter().map(|&i| title_label(i)).collect();
                        let menu = (!labels.is_empty()).then_some((labels.as_slice(), *selected));
                        menu_rects = renderer.draw_title(show_keys, menu);
                    }
                    TitlePage::Load => {
                        renderer.draw_title(show_keys, Some((&[], 0)));
                        let mut labels: Vec<String> =
                            load_slots().into_iter().map(|s| saves.label(s)).collect();
                        labels.push("Back".into());
                        menu_rects = renderer.draw_menu("LOAD GAME", &labels, *selected);
                    }
                }
            }
            Scene::Playing { menu, selected } => {
                renderer.draw_world(&world, dt);
                if let Mode::Victory { t } = world.mode {
                    renderer.draw_victory(&world, t);
                } else {
                    let hud_dt = if menu.is_some() { 0.0 } else { dt };
                    renderer.draw_hud(&world, hud_dt, show_keys);
                }
                match menu {
                    Some(PausePage::Main) => {
                        let labels: Vec<String> =
                            menu_items().iter().map(|&i| label(i, &settings)).collect();
                        menu_rects = renderer.draw_menu("PAUSED", &labels, *selected);
                    }
                    Some(PausePage::Save) => {
                        let mut labels: Vec<String> =
                            save_slots().into_iter().map(|s| saves.label(s)).collect();
                        labels.push("Back".into());
                        menu_rects = renderer.draw_menu("SAVE GAME", &labels, *selected);
                    }
                    None => {
                        in_game = matches!(world.mode, Mode::Playing);
                        action_label =
                            world
                                .interaction_hint()
                                .unwrap_or(if world.player.has_sword {
                                    "Sword"
                                } else {
                                    "Act"
                                });
                    }
                }
            }
        }
        renderer.draw_toast(&toast.message, toast.alpha());
        if controls.touch_seen && matches!(scene, Scene::Playing { .. }) {
            renderer.draw_touch_controls(&controls, action_label, in_game);
        }
        if show_fps {
            renderer.draw_fps(get_fps());
        }
        renderer.present();

        if let Some(t) = trace.take() {
            let entities = world.stage().enemies.len() + world.particles.len();
            t.finish(get_fps(), entities, level_name(world.level));
        }
        next_frame().await;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_short_and_add_up() {
        for dt in [1.0 / 60.0, 1.0 / 120.0, 1.0 / 144.0, 1.0 / 20.0] {
            let (n, step) = steps(dt);
            assert!(step <= STEP + 1e-6);
            assert!((n as f32 * step - dt).abs() < 1e-6);
        }
    }

    #[test]
    fn sixty_and_one_twenty_hertz_play_alike() {
        let run = |hz: f32| {
            let mut w = World::new();
            w.player.has_sword = true;
            let input = crate::game::Input {
                move_dir: vec2(1.0, 0.3),
                action: false,
            };
            let frames = (3.0 * hz) as usize;
            for _ in 0..frames {
                let (n, step) = steps(1.0 / hz);
                for _ in 0..n {
                    w.update(step, &input);
                }
            }
            w.player.pos
        };
        let (a, b) = (run(60.0), run(120.0));
        assert!(a.distance(b) < 0.02, "{a} vs {b}");
    }
}
