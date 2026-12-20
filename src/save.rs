//! Saved games: three slots the player fills from the pause menu, plus an
//! auto-save the game writes at checkpoints and every so often.
//!
//! A save is a small text file of `key=value` lines. Levels are stored as
//! the tiles that differ from their hand-made layout, plus the enemies,
//! pickups and people still in them, so a save survives tweaks to unrelated
//! parts of a map.

use crate::game::{Enemy, EnemyKind, Level, Mode, Pickup, PickupKind, Stage, World};
use crate::map::Tile;
use macroquad::math::{Vec2, vec2};
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

const MAGIC: &str = "thornvale-save";
const VERSION: u32 = 1;

/// Number of slots the player can save to by hand.
pub const MANUAL_SLOTS: u8 = 3;

/// Where a game is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Auto,
    /// Numbered from 1.
    Manual(u8),
}

impl Slot {
    pub fn manual() -> impl Iterator<Item = Slot> {
        (1..=MANUAL_SLOTS).map(Slot::Manual)
    }

    /// The auto-save first, then the manual slots.
    pub fn all() -> impl Iterator<Item = Slot> {
        std::iter::once(Slot::Auto).chain(Slot::manual())
    }

    fn file_name(self) -> String {
        match self {
            Slot::Auto => "autosave.txt".into(),
            Slot::Manual(n) => format!("slot{n}.txt"),
        }
    }

    pub fn name(self) -> String {
        match self {
            Slot::Auto => "Auto-save".into(),
            Slot::Manual(n) => format!("Slot {n}"),
        }
    }
}

/// What a menu shows about a save without loading it.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub level: Level,
    pub hearts: i32,
    pub gems: u32,
    /// Seconds played.
    pub playtime: f32,
    /// Seconds since the Unix epoch when the game was saved.
    pub saved_at: u64,
}

impl Summary {
    /// A short line for a menu, such as `Ruins 12:34`.
    pub fn describe(&self) -> String {
        let place = match self.level {
            Level::Overworld => "Vale",
            Level::Dungeon => "Ruins",
        };
        let secs = self.playtime as u64;
        let time = if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
        } else {
            format!("{}:{:02}", secs / 60, secs % 60)
        };
        format!("{place} {time}")
    }
}

#[derive(Debug, PartialEq)]
pub enum LoadError {
    /// No save in this slot.
    Missing,
    Io(String),
    NotASave,
    /// Written by a newer version of the game.
    Version(u32),
    Bad {
        line: usize,
        why: String,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Missing => write!(f, "no saved game"),
            LoadError::Io(e) => write!(f, "could not read save: {e}"),
            LoadError::NotASave => write!(f, "not a Thornvale save"),
            LoadError::Version(v) => write!(f, "save version {v} is newer than this game"),
            LoadError::Bad { line, why } => write!(f, "bad save at line {line}: {why}"),
        }
    }
}

impl std::error::Error for LoadError {}

fn tile_code(t: Tile) -> char {
    match t {
        Tile::Grass => '.',
        Tile::Flowers => ',',
        Tile::Path => ':',
        Tile::Water => '~',
        Tile::Bridge => '=',
        Tile::Tree => 'T',
        Tile::Bush => 'b',
        Tile::Rock => 'o',
        Tile::Cliff => '%',
        Tile::Sign => '?',
        Tile::Entrance => 'D',
        Tile::Floor => '_',
        Tile::Wall => '#',
        Tile::Torch => 't',
        Tile::TorchOut => 'u',
        Tile::Spikes => '^',
        Tile::DoorLocked => 'L',
        Tile::DoorOpen => 'l',
        Tile::Exit => 'X',
        Tile::Chest => 'C',
        Tile::ChestOpen => 'c',
    }
}

fn tile_from_code(c: char) -> Option<Tile> {
    Some(match c {
        '.' => Tile::Grass,
        ',' => Tile::Flowers,
        ':' => Tile::Path,
        '~' => Tile::Water,
        '=' => Tile::Bridge,
        'T' => Tile::Tree,
        'b' => Tile::Bush,
        'o' => Tile::Rock,
        '%' => Tile::Cliff,
        '?' => Tile::Sign,
        'D' => Tile::Entrance,
        '_' => Tile::Floor,
        '#' => Tile::Wall,
        't' => Tile::Torch,
        'u' => Tile::TorchOut,
        '^' => Tile::Spikes,
        'L' => Tile::DoorLocked,
        'l' => Tile::DoorOpen,
        'X' => Tile::Exit,
        'C' => Tile::Chest,
        'c' => Tile::ChestOpen,
        _ => return None,
    })
}

fn enemy_name(k: EnemyKind) -> &'static str {
    match k {
        EnemyKind::Slime => "slime",
        EnemyKind::Bat => "bat",
        EnemyKind::Knight => "knight",
        EnemyKind::Boss => "boss",
    }
}

fn enemy_from_name(s: &str) -> Option<EnemyKind> {
    Some(match s {
        "slime" => EnemyKind::Slime,
        "bat" => EnemyKind::Bat,
        "knight" => EnemyKind::Knight,
        "boss" => EnemyKind::Boss,
        _ => return None,
    })
}

fn pickup_name(k: PickupKind) -> &'static str {
    match k {
        PickupKind::Heart => "heart",
        PickupKind::Gem => "gem",
        PickupKind::BigGem => "big_gem",
        PickupKind::Key => "key",
        PickupKind::HeartContainer => "heart_container",
        PickupKind::Thornheart => "thornheart",
    }
}

fn pickup_from_name(s: &str) -> Option<PickupKind> {
    Some(match s {
        "heart" => PickupKind::Heart,
        "gem" => PickupKind::Gem,
        "big_gem" => PickupKind::BigGem,
        "key" => PickupKind::Key,
        "heart_container" => PickupKind::HeartContainer,
        "thornheart" => PickupKind::Thornheart,
        _ => return None,
    })
}

fn level_name(l: Level) -> &'static str {
    match l {
        Level::Overworld => "overworld",
        Level::Dungeon => "dungeon",
    }
}

fn level_from_name(s: &str) -> Option<Level> {
    match s {
        "overworld" => Some(Level::Overworld),
        "dungeon" => Some(Level::Dungeon),
        _ => None,
    }
}

/// Whether the game is in a state worth saving: not mid-fall, mid-stairs or
/// on the victory screen.
pub fn can_save(w: &World) -> bool {
    matches!(w.mode, Mode::Playing | Mode::Dialog(_))
}

/// Writes the world as save text.
pub fn serialize(w: &World, saved_at: u64) -> String {
    let p = &w.player;
    let mut s = String::new();
    // Writing to a String cannot fail.
    let _ = writeln!(s, "{MAGIC} {VERSION}");
    let _ = writeln!(s, "saved_at={saved_at}");
    let _ = writeln!(s, "playtime={}", w.time);
    let _ = writeln!(s, "level={}", level_name(w.level));
    let _ = writeln!(s, "pos={},{}", p.pos.x, p.pos.y);
    let _ = writeln!(s, "facing={},{}", p.facing.x, p.facing.y);
    let _ = writeln!(s, "hp={}", p.hp);
    let _ = writeln!(s, "max_hp={}", p.max_hp);
    let _ = writeln!(s, "gems={}", p.gems);
    let _ = writeln!(s, "keys={}", p.keys);
    let _ = writeln!(s, "sword={}", p.has_sword);
    let _ = writeln!(s, "boss_defeated={}", w.boss_defeated);
    let _ = writeln!(s, "deaths={}", w.deaths);
    let _ = writeln!(s, "rng={}", w.rng);
    let fresh = World::with_seed(1);
    for (level, stage, base) in [
        (Level::Overworld, &w.overworld, &fresh.overworld),
        (Level::Dungeon, &w.dungeon, &fresh.dungeon),
    ] {
        write_stage(&mut s, level, stage, base);
    }
    s
}

fn write_stage(s: &mut String, level: Level, stage: &Stage, base: &Stage) {
    let _ = writeln!(s, "[{}]", level_name(level));
    for y in 0..stage.map.h {
        for x in 0..stage.map.w {
            let t = stage.map.get(x, y);
            if t != base.map.get(x, y) {
                let _ = writeln!(s, "tile={x},{y},{}", tile_code(t));
            }
        }
    }
    for e in &stage.enemies {
        // A boss always waits at home with full health, as after a fall.
        let (pos, hp) = if e.kind == EnemyKind::Boss {
            (e.home, e.kind.max_hp())
        } else {
            (e.pos, e.hp)
        };
        let _ = writeln!(
            s,
            "enemy={},{},{},{},{},{}",
            enemy_name(e.kind),
            pos.x,
            pos.y,
            e.home.x,
            e.home.y,
            hp
        );
    }
    for p in &stage.pickups {
        let _ = writeln!(s, "pickup={},{},{}", pickup_name(p.kind), p.pos.x, p.pos.y);
    }
    for n in &stage.npcs {
        let _ = writeln!(s, "npc={}", n.talks);
    }
}

/// What a menu shows about save text. The whole save is checked, so a
/// damaged file is never offered.
pub fn summarize(text: &str) -> Result<Summary, LoadError> {
    let w = deserialize(text)?;
    let saved_at = text
        .lines()
        .find_map(|l| l.strip_prefix("saved_at="))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    Ok(Summary {
        level: w.level,
        hearts: w.player.max_hp / 2,
        gems: w.player.gems,
        playtime: w.time,
        saved_at,
    })
}

/// Rebuilds a world from save text.
pub fn deserialize(text: &str) -> Result<World, LoadError> {
    let mut lines = text.lines().enumerate();
    let (_, header) = lines.next().ok_or(LoadError::NotASave)?;
    let mut head = header.split_whitespace();
    if head.next() != Some(MAGIC) {
        return Err(LoadError::NotASave);
    }
    let version: u32 = head
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(LoadError::NotASave)?;
    if version > VERSION {
        return Err(LoadError::Version(version));
    }

    let mut w = World::new();
    let mut section: Option<Level> = None;
    let mut npc_index = [0usize; 2];
    for (i, raw) in lines {
        let line_no = i + 1;
        let bad = |why: &str| LoadError::Bad {
            line: line_no,
            why: why.to_string(),
        };
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let level = level_from_name(name).ok_or_else(|| bad("unknown level"))?;
            section = Some(level);
            let stage = stage_mut(&mut w, level);
            stage.enemies.clear();
            stage.pickups.clear();
            stage.projectiles.clear();
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| bad("expected key=value"))?;
        let (key, value) = (key.trim(), value.trim());
        match section {
            None => read_global(&mut w, key, value).map_err(|why| bad(&why))?,
            Some(level) => {
                let idx = &mut npc_index[level as usize];
                read_stage(stage_mut(&mut w, level), key, value, idx).map_err(|why| bad(&why))?
            }
        }
    }
    // Never come back already fallen.
    w.player.max_hp = w.player.max_hp.max(2);
    w.player.hp = w.player.hp.clamp(1, w.player.max_hp);
    let len = w.player.facing.length();
    if len < 1e-3 {
        w.player.facing = vec2(0.0, 1.0);
    } else if (len - 1.0).abs() > 1e-3 {
        w.player.facing /= len;
    }
    Ok(w)
}

fn stage_mut(w: &mut World, level: Level) -> &mut Stage {
    match level {
        Level::Overworld => &mut w.overworld,
        Level::Dungeon => &mut w.dungeon,
    }
}

fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.trim().parse().map_err(|_| format!("bad number {s:?}"))
}

fn finite(s: &str) -> Result<f32, String> {
    let v: f32 = num(s)?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("bad number {s:?}"))
    }
}

fn point(s: &str) -> Result<Vec2, String> {
    let (x, y) = s.split_once(',').ok_or("expected x,y")?;
    Ok(vec2(finite(x)?, finite(y)?))
}

fn flag(s: &str) -> Result<bool, String> {
    match s {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("bad flag {s:?}")),
    }
}

fn read_global(w: &mut World, key: &str, value: &str) -> Result<(), String> {
    let p = &mut w.player;
    match key {
        "saved_at" => {}
        "playtime" => w.time = finite(value)?.max(0.0),
        "level" => w.level = level_from_name(value).ok_or("unknown level")?,
        "pos" => p.pos = point(value)?,
        "facing" => p.facing = point(value)?,
        "hp" => p.hp = num(value)?,
        "max_hp" => p.max_hp = num(value)?,
        "gems" => p.gems = num(value)?,
        "keys" => p.keys = num(value)?,
        "sword" => p.has_sword = flag(value)?,
        "boss_defeated" => w.boss_defeated = flag(value)?,
        "deaths" => w.deaths = num(value)?,
        // The generator must never be zero.
        "rng" => w.rng = num::<u64>(value)? | 1,
        // Keys from newer versions are skipped.
        _ => {}
    }
    Ok(())
}

fn read_stage(stage: &mut Stage, key: &str, value: &str, npc: &mut usize) -> Result<(), String> {
    let parts: Vec<&str> = value.split(',').collect();
    match key {
        "tile" => {
            let [x, y, c] = parts[..] else {
                return Err("expected x,y,tile".into());
            };
            let (x, y): (i32, i32) = (num(x)?, num(y)?);
            if !stage.map.in_bounds(x, y) {
                return Err("tile outside the map".into());
            }
            let mut chars = c.chars();
            let t = match (chars.next(), chars.next()) {
                (Some(ch), None) => tile_from_code(ch),
                _ => None,
            }
            .ok_or("unknown tile")?;
            stage.map.set(x, y, t);
        }
        "enemy" => {
            let [kind, x, y, hx, hy, hp] = parts[..] else {
                return Err("expected kind,x,y,home_x,home_y,hp".into());
            };
            let kind = enemy_from_name(kind).ok_or("unknown enemy")?;
            let home = vec2(finite(hx)?, finite(hy)?);
            let mut e = Enemy::new(kind, home);
            e.pos = vec2(finite(x)?, finite(y)?);
            e.hp = num::<i32>(hp)?.clamp(1, kind.max_hp());
            stage.enemies.push(e);
        }
        "pickup" => {
            let [kind, x, y] = parts[..] else {
                return Err("expected kind,x,y".into());
            };
            let kind = pickup_from_name(kind).ok_or("unknown pickup")?;
            stage
                .pickups
                .push(Pickup::still(kind, vec2(finite(x)?, finite(y)?)));
        }
        "npc" => {
            if let Some(n) = stage.npcs.get_mut(*npc) {
                n.talks = num(value)?;
            }
            *npc += 1;
        }
        _ => {}
    }
    Ok(())
}

/// The folder of save files.
pub struct Store {
    dir: Option<PathBuf>,
}

impl Store {
    /// Saves in the game's data folder, if the platform has one.
    pub fn new() -> Store {
        Store {
            dir: crate::settings::data_dir().map(|d| d.join("saves")),
        }
    }

    pub fn at(dir: impl Into<PathBuf>) -> Store {
        Store {
            dir: Some(dir.into()),
        }
    }

    fn path(&self, slot: Slot) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(slot.file_name()))
    }

    /// Writes a save, replacing the slot only once the new file is complete.
    pub fn save(&self, slot: Slot, w: &World) -> std::io::Result<()> {
        let path = self
            .path(slot)
            .ok_or_else(|| std::io::Error::other("no folder for saved games"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serialize(w, now()))?;
        std::fs::rename(&tmp, &path)
    }

    fn read(&self, slot: Slot) -> Result<String, LoadError> {
        let path = self.path(slot).ok_or(LoadError::Missing)?;
        read_file(&path)
    }

    pub fn load(&self, slot: Slot) -> Result<World, LoadError> {
        deserialize(&self.read(slot)?)
    }

    pub fn summary(&self, slot: Slot) -> Result<Summary, LoadError> {
        summarize(&self.read(slot)?)
    }

    /// The most recently written save, for "Continue".
    pub fn latest(&self) -> Option<Slot> {
        Slot::all()
            .filter_map(|s| self.summary(s).ok().map(|sum| (s, sum.saved_at)))
            .max_by_key(|&(_, at)| at)
            .map(|(s, _)| s)
    }
}

impl Default for Store {
    fn default() -> Self {
        Store::new()
    }
}

fn read_file(path: &Path) -> Result<String, LoadError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(LoadError::Missing),
        Err(e) => Err(LoadError::Io(e.to_string())),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Decides when to write the auto-save: soon after a checkpoint (a new
/// item, an opened door, a change of level) and at least once a minute of
/// play.
#[derive(Debug)]
pub struct AutoSave {
    last: f32,
    pending: bool,
}

/// Seconds of play between periodic auto-saves.
pub const AUTOSAVE_INTERVAL: f32 = 60.0;

impl Default for AutoSave {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoSave {
    pub fn new() -> Self {
        AutoSave {
            last: 0.0,
            pending: false,
        }
    }

    /// Starts counting from a freshly started or loaded game.
    pub fn reset(&mut self, w: &World) {
        self.last = w.time;
        self.pending = false;
    }

    /// Asks for a save at the next quiet moment.
    pub fn checkpoint(&mut self) {
        self.pending = true;
    }

    /// Whether to save now. Saves wait until the hero is back in control,
    /// so a chest's message or the stairs' fade is never cut short.
    pub fn due(&mut self, w: &World) -> bool {
        if !matches!(w.mode, Mode::Playing) {
            return false;
        }
        if self.pending || w.time - self.last >= AUTOSAVE_INTERVAL {
            self.pending = false;
            self.last = w.time;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::tile_center;

    fn played() -> World {
        let mut w = World::new();
        w.player.has_sword = true;
        w.player.gems = 42;
        w.player.keys = 1;
        w.player.max_hp = 8;
        w.player.hp = 5;
        w.player.pos = vec2(10.25, 7.75);
        w.time = 754.5;
        w.deaths = 2;
        w.overworld.map.set(5, 8, Tile::Grass);
        let ((cx, cy), _) = w.overworld.map.chests[0];
        w.overworld.map.set(cx, cy, Tile::ChestOpen);
        w.overworld.enemies.remove(0);
        w.overworld.enemies[0].hp = 1;
        w.overworld.enemies[0].pos += vec2(0.3, -0.2);
        w.overworld
            .pickups
            .push(Pickup::still(PickupKind::Gem, tile_center(3, 3)));
        w.overworld.npcs[0].talks = 4;
        let (dx, dy) = w.dungeon.map.find(Tile::DoorLocked).unwrap();
        w.dungeon.map.set(dx, dy, Tile::DoorOpen);
        w.level = Level::Dungeon;
        w
    }

    #[test]
    fn round_trips_progress() {
        let w = played();
        let text = serialize(&w, 1234);
        let back = deserialize(&text).unwrap();
        assert_eq!(back.level, Level::Dungeon);
        assert_eq!(back.player.pos, w.player.pos);
        assert_eq!(back.player.hp, 5);
        assert_eq!(back.player.max_hp, 8);
        assert_eq!(back.player.gems, 42);
        assert_eq!(back.player.keys, 1);
        assert!(back.player.has_sword);
        assert_eq!(back.deaths, 2);
        assert_eq!(back.time, 754.5);
        assert_eq!(back.rng, w.rng);
        assert_eq!(back.overworld.map.get(5, 8), Tile::Grass);
        let ((cx, cy), _) = w.overworld.map.chests[0];
        assert_eq!(back.overworld.map.get(cx, cy), Tile::ChestOpen);
        assert_eq!(back.overworld.enemies.len(), w.overworld.enemies.len());
        assert_eq!(back.overworld.enemies[0].hp, 1);
        assert_eq!(back.overworld.enemies[0].pos, w.overworld.enemies[0].pos);
        assert_eq!(back.overworld.enemies[0].home, w.overworld.enemies[0].home);
        assert_eq!(back.overworld.pickups.len(), w.overworld.pickups.len());
        assert_eq!(back.overworld.npcs[0].talks, 4);
        let (dx, dy) = World::new().dungeon.map.find(Tile::DoorLocked).unwrap();
        assert_eq!(back.dungeon.map.get(dx, dy), Tile::DoorOpen);
        // Saving the loaded game gives the same file.
        assert_eq!(serialize(&back, 1234), text);
    }

    #[test]
    fn a_fresh_game_stores_no_tiles() {
        let text = serialize(&World::new(), 0);
        assert!(!text.contains("tile="));
    }

    #[test]
    fn killed_enemies_stay_dead() {
        let mut w = World::new();
        w.dungeon.enemies.clear();
        let back = deserialize(&serialize(&w, 0)).unwrap();
        assert!(back.dungeon.enemies.is_empty());
        assert!(!back.overworld.enemies.is_empty());
    }

    #[test]
    fn the_boss_waits_at_home() {
        let mut w = World::new();
        let boss = w
            .dungeon
            .enemies
            .iter_mut()
            .find(|e| e.kind == EnemyKind::Boss)
            .unwrap();
        boss.hp = 3;
        boss.pos += vec2(2.0, 1.0);
        let home = boss.home;
        let back = deserialize(&serialize(&w, 0)).unwrap();
        let boss = back
            .dungeon
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::Boss)
            .unwrap();
        assert_eq!(boss.pos, home);
        assert_eq!(boss.hp, EnemyKind::Boss.max_hp());
    }

    #[test]
    fn never_loads_fallen() {
        let mut w = World::new();
        w.player.hp = 0;
        let back = deserialize(&serialize(&w, 0)).unwrap();
        assert_eq!(back.player.hp, 1);
    }

    #[test]
    fn rejects_bad_saves() {
        assert_eq!(deserialize("").unwrap_err(), LoadError::NotASave);
        assert_eq!(deserialize("hello\n").unwrap_err(), LoadError::NotASave);
        assert_eq!(
            deserialize("thornvale-save 99\n").unwrap_err(),
            LoadError::Version(99)
        );
        assert!(matches!(
            deserialize("thornvale-save 1\nhp=lots\n").unwrap_err(),
            LoadError::Bad { line: 2, .. }
        ));
        assert!(matches!(
            deserialize("thornvale-save 1\n[overworld]\ntile=999,0,.\n").unwrap_err(),
            LoadError::Bad { line: 3, .. }
        ));
        assert!(matches!(
            deserialize("thornvale-save 1\n[overworld]\nenemy=dragon,1,1,1,1,1\n").unwrap_err(),
            LoadError::Bad { .. }
        ));
        assert!(matches!(
            deserialize("thornvale-save 1\npos=NaN,1\n").unwrap_err(),
            LoadError::Bad { .. }
        ));
    }

    #[test]
    fn unknown_keys_are_skipped() {
        let w = deserialize("thornvale-save 1\nfuture=thing\ngems=7\n").unwrap();
        assert_eq!(w.player.gems, 7);
    }

    #[test]
    fn summary_describes_the_save() {
        let s = summarize(&serialize(&played(), 99)).unwrap();
        assert_eq!(s.level, Level::Dungeon);
        assert_eq!(s.hearts, 4);
        assert_eq!(s.gems, 42);
        assert_eq!(s.saved_at, 99);
        assert_eq!(s.describe(), "Ruins 12:34");
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "thornvale-test-{name}-{}-{}",
            std::process::id(),
            now()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn store_saves_loads_and_finds_the_latest() {
        let dir = temp_dir("store");
        let store = Store::at(&dir);
        assert_eq!(store.load(Slot::Auto).unwrap_err(), LoadError::Missing);
        assert_eq!(store.latest(), None);

        let w = played();
        store.save(Slot::Manual(2), &w).unwrap();
        assert_eq!(store.latest(), Some(Slot::Manual(2)));
        let back = store.load(Slot::Manual(2)).unwrap();
        assert_eq!(back.player.gems, 42);
        assert!(!dir.join("slot2.tmp").exists());

        // A newer auto-save wins "Continue".
        let mut text = serialize(&World::new(), now() + 100);
        std::fs::write(dir.join("autosave.txt"), &text).unwrap();
        assert_eq!(store.latest(), Some(Slot::Auto));
        // A damaged file is ignored rather than offered.
        text.truncate(5);
        std::fs::write(dir.join("autosave.txt"), &text).unwrap();
        assert_eq!(store.latest(), Some(Slot::Manual(2)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn autosave_waits_for_checkpoints_and_quiet_moments() {
        let mut w = World::new();
        let mut a = AutoSave::new();
        a.reset(&w);
        assert!(!a.due(&w));
        a.checkpoint();
        w.mode = Mode::GameOver { t: 0.0 };
        assert!(!a.due(&w), "never while fallen");
        w.mode = Mode::Playing;
        assert!(a.due(&w));
        assert!(!a.due(&w), "once per checkpoint");
        w.time += AUTOSAVE_INTERVAL;
        assert!(a.due(&w));
        assert!(!a.due(&w));
    }

    #[test]
    fn every_tile_has_a_code() {
        let all = [
            Tile::Grass,
            Tile::Flowers,
            Tile::Path,
            Tile::Water,
            Tile::Bridge,
            Tile::Tree,
            Tile::Bush,
            Tile::Rock,
            Tile::Cliff,
            Tile::Sign,
            Tile::Entrance,
            Tile::Floor,
            Tile::Wall,
            Tile::Torch,
            Tile::TorchOut,
            Tile::Spikes,
            Tile::DoorLocked,
            Tile::DoorOpen,
            Tile::Exit,
            Tile::Chest,
            Tile::ChestOpen,
        ];
        for t in all {
            assert_eq!(tile_from_code(tile_code(t)), Some(t));
        }
    }
}
