//! Game state and rules. Nothing here draws or plays audio, so it can be
//! tested without a window: the update loop reports sounds as [`Sfx`]
//! events for the app to play.

use crate::iso;
use crate::levels;
use crate::map::{Map, MapKind, SpawnKind, Tile, Treasure, tile_at, tile_center};
use macroquad::math::{Vec2, vec2};

pub const PLAYER_RADIUS: f32 = 0.28;
pub const PLAYER_SPEED: f32 = 4.2;
pub const START_HP: i32 = 6;
const SWING_TIME: f32 = 0.26;
const SWING_ACTIVE: f32 = 0.16;
const SWORD_REACH: f32 = 0.8;
const SWORD_RADIUS: f32 = 0.75;
/// Tiles per second a pickup slides when pushed out of an unreachable spot.
const PICKUP_NUDGE_SPEED: f32 = 4.0;
pub const HURT_TIME: f32 = 1.0;
const INTERACT_REACH: f32 = 0.85;

/// Sounds the game asks the app to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    Swing,
    Hit,
    EnemyDie,
    Hurt,
    Gem,
    Heart,
    Cut,
    Door,
    Chest,
    Item,
    Text,
    BossRoar,
    Thorn,
    Victory,
    Stairs,
    Locked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Overworld,
    Dungeon,
}

/// Per-frame player intent, already in screen space.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Desired movement on screen; length up to 1.
    pub move_dir: Vec2,
    /// Sword / talk / open, pressed this frame.
    pub action: bool,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub pos: Vec2,
    /// Unit direction in world space.
    pub facing: Vec2,
    pub hp: i32,
    pub max_hp: i32,
    pub gems: u32,
    pub keys: u32,
    pub has_sword: bool,
    pub swing_t: f32,
    pub swing_id: u32,
    pub hurt_t: f32,
    pub knock: Vec2,
    pub walk_t: f32,
    pub moving: bool,
}

impl Player {
    fn new(pos: Vec2) -> Self {
        Player {
            pos,
            facing: iso::screen_dir_to_world(vec2(0.0, 1.0)),
            hp: START_HP,
            max_hp: START_HP,
            gems: 0,
            keys: 0,
            has_sword: false,
            swing_t: 0.0,
            swing_id: 0,
            hurt_t: 0.0,
            knock: Vec2::ZERO,
            walk_t: 0.0,
            moving: false,
        }
    }

    pub fn swinging(&self) -> bool {
        self.swing_t > 0.0
    }

    /// 0 at the start of a swing, 1 at the end.
    pub fn swing_progress(&self) -> f32 {
        1.0 - (self.swing_t / SWING_TIME).clamp(0.0, 1.0)
    }

    fn sword_point(&self) -> Vec2 {
        self.pos + self.facing * SWORD_REACH
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyKind {
    Slime,
    Bat,
    Knight,
    Boss,
}

impl EnemyKind {
    pub fn radius(self) -> f32 {
        match self {
            EnemyKind::Slime => 0.32,
            EnemyKind::Bat => 0.28,
            EnemyKind::Knight => 0.34,
            EnemyKind::Boss => 0.8,
        }
    }
    pub fn max_hp(self) -> i32 {
        match self {
            EnemyKind::Slime => 2,
            EnemyKind::Bat => 1,
            EnemyKind::Knight => 4,
            EnemyKind::Boss => 16,
        }
    }
    pub fn damage(self) -> i32 {
        match self {
            EnemyKind::Slime | EnemyKind::Bat => 1,
            EnemyKind::Knight | EnemyKind::Boss => 2,
        }
    }
    fn flying(self) -> bool {
        self == EnemyKind::Bat
    }
    fn knockback(self) -> f32 {
        match self {
            EnemyKind::Slime | EnemyKind::Bat => 9.0,
            EnemyKind::Knight => 5.0,
            EnemyKind::Boss => 0.0,
        }
    }
}

/// Boss behaviour phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BossPhase {
    Idle,
    Stalk,
    WindUp,
    Charge,
    Stunned,
    Volley,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub pos: Vec2,
    pub home: Vec2,
    pub hp: i32,
    pub vel: Vec2,
    pub knock: Vec2,
    pub hurt_t: f32,
    pub timer: f32,
    /// Height above the ground, in tiles (slime hops, bat flight).
    pub z: f32,
    pub anim: f32,
    pub last_swing: u32,
    pub phase: BossPhase,
    pub charge_dir: Vec2,
    pub volleys: u32,
    /// Seconds since a slime's current hop began.
    pub hop_t: f32,
}

impl Enemy {
    pub fn new(kind: EnemyKind, pos: Vec2) -> Self {
        Enemy {
            kind,
            pos,
            home: pos,
            hp: kind.max_hp(),
            vel: Vec2::ZERO,
            knock: Vec2::ZERO,
            hurt_t: 0.0,
            timer: 0.5,
            z: if kind == EnemyKind::Bat { 0.6 } else { 0.0 },
            anim: 0.0,
            last_swing: 0,
            phase: BossPhase::Idle,
            charge_dir: Vec2::ZERO,
            volleys: 0,
            hop_t: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickupKind {
    Heart,
    Gem,
    BigGem,
    Key,
    HeartContainer,
    /// The Thornheart, dropped by the boss. Collecting it wins the game.
    Thornheart,
}

#[derive(Clone, Debug)]
pub struct Pickup {
    pub kind: PickupKind,
    pub pos: Vec2,
    pub z: f32,
    pub vz: f32,
    pub age: f32,
}

#[derive(Clone, Debug)]
pub struct Projectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
}

/// What a particle is a bit of; the renderer picks its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bit {
    Blood,
    Wood,
    Leaf,
    Spark,
    Slime,
    Bat,
    Metal,
    Ember,
    Stone,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub pos: Vec2,
    pub z: f32,
    pub vel: Vec2,
    pub vz: f32,
    pub life: f32,
    pub max_life: f32,
    pub bit: Bit,
    /// Side of the square, in whole pixels.
    pub size: u8,
}

#[derive(Clone, Debug)]
pub struct Npc {
    pub pos: Vec2,
    pub talks: u32,
}

/// What happens when a dialog closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogEnd {
    None,
    GiveSword,
    Win,
}

#[derive(Clone, Debug)]
pub struct Dialog {
    pub lines: Vec<String>,
    pub line: usize,
    pub shown: f32,
    pub end: DialogEnd,
}

impl Dialog {
    pub fn current(&self) -> &str {
        &self.lines[self.line]
    }
    pub fn visible_chars(&self) -> usize {
        (self.shown as usize).min(self.current().chars().count())
    }
    pub fn line_done(&self) -> bool {
        self.visible_chars() >= self.current().chars().count()
    }
}

#[derive(Clone, Debug)]
pub enum Mode {
    Playing,
    Dialog(Dialog),
    /// Fading out of one level and into the other.
    Transition {
        t: f32,
        to: Level,
        swapped: bool,
    },
    GameOver {
        t: f32,
    },
    Victory {
        t: f32,
    },
}

/// One level's live state, kept when the player leaves so cut bushes and
/// opened doors stay that way.
#[derive(Clone, Debug)]
pub struct Stage {
    pub map: Map,
    pub enemies: Vec<Enemy>,
    pub pickups: Vec<Pickup>,
    pub projectiles: Vec<Projectile>,
    pub npcs: Vec<Npc>,
}

impl Stage {
    fn new(map: Map) -> Self {
        let mut s = Stage {
            map,
            enemies: Vec::new(),
            pickups: Vec::new(),
            projectiles: Vec::new(),
            npcs: Vec::new(),
        };
        for sp in s.map.spawns.clone() {
            match sp.kind {
                SpawnKind::Sage => s.npcs.push(Npc {
                    pos: sp.pos,
                    talks: 0,
                }),
                SpawnKind::Slime => s.enemies.push(Enemy::new(EnemyKind::Slime, sp.pos)),
                SpawnKind::Bat => s.enemies.push(Enemy::new(EnemyKind::Bat, sp.pos)),
                SpawnKind::Knight => s.enemies.push(Enemy::new(EnemyKind::Knight, sp.pos)),
                SpawnKind::Boss => s.enemies.push(Enemy::new(EnemyKind::Boss, sp.pos)),
                SpawnKind::Heart => s.pickups.push(Pickup::still(PickupKind::Heart, sp.pos)),
                SpawnKind::Gem => s.pickups.push(Pickup::still(PickupKind::BigGem, sp.pos)),
            }
        }
        s
    }
}

impl Pickup {
    pub(crate) fn still(kind: PickupKind, pos: Vec2) -> Self {
        Pickup {
            kind,
            pos,
            z: 0.0,
            vz: 0.0,
            age: 1.0,
        }
    }
    fn dropped(kind: PickupKind, pos: Vec2) -> Self {
        Pickup {
            kind,
            pos,
            z: 0.0,
            vz: 4.0,
            age: 0.0,
        }
    }
}

#[derive(Debug)]
pub struct World {
    pub level: Level,
    pub overworld: Stage,
    pub dungeon: Stage,
    pub player: Player,
    pub mode: Mode,
    pub particles: Vec<Particle>,
    pub events: Vec<Sfx>,
    pub shake: f32,
    pub time: f32,
    pub boss_defeated: bool,
    pub deaths: u32,
    /// Set when something worth auto-saving happens; the app clears it.
    pub checkpoint: bool,
    pub(crate) rng: u64,
}

impl World {
    pub fn new() -> Self {
        Self::with_seed(0x5eed_1234_abcd_ef01)
    }

    pub fn with_seed(seed: u64) -> Self {
        let overworld = Stage::new(levels::overworld());
        let dungeon = Stage::new(levels::dungeon());
        let player = Player::new(overworld.map.start);
        World {
            level: Level::Overworld,
            overworld,
            dungeon,
            player,
            mode: Mode::Playing,
            particles: Vec::new(),
            events: Vec::new(),
            shake: 0.0,
            time: 0.0,
            boss_defeated: false,
            deaths: 0,
            checkpoint: false,
            rng: seed | 1,
        }
    }

    pub fn stage(&self) -> &Stage {
        match self.level {
            Level::Overworld => &self.overworld,
            Level::Dungeon => &self.dungeon,
        }
    }

    pub fn stage_mut(&mut self) -> &mut Stage {
        match self.level {
            Level::Overworld => &mut self.overworld,
            Level::Dungeon => &mut self.dungeon,
        }
    }

    /// The boss, if it is alive and the player is in its arena.
    pub fn active_boss(&self) -> Option<&Enemy> {
        if self.level != Level::Dungeon {
            return None;
        }
        self.dungeon
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::Boss && e.phase != BossPhase::Idle)
    }

    fn rand(&mut self) -> f32 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        ((x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32) / (1u64 << 24) as f32
    }

    fn rand_range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rand()
    }

    fn rand_dir(&mut self) -> Vec2 {
        let a = self.rand_range(0.0, std::f32::consts::TAU);
        vec2(a.cos(), a.sin())
    }

    fn say(&mut self, lines: &[&str], end: DialogEnd) {
        self.events.push(Sfx::Text);
        self.mode = Mode::Dialog(Dialog {
            lines: lines.iter().map(|s| s.to_string()).collect(),
            line: 0,
            shown: 0.0,
            end,
        });
    }

    pub fn update(&mut self, dt: f32, input: &Input) {
        self.time += dt;
        self.shake = (self.shake - dt).max(0.0);
        self.update_particles(dt);
        match &mut self.mode {
            Mode::Playing => self.update_playing(dt, input),
            Mode::Dialog(_) => self.update_dialog(dt, input),
            Mode::Transition { t, to, swapped } => {
                *t += dt;
                let to = *to;
                if *t >= 0.35 && !*swapped {
                    *swapped = true;
                    self.enter_level(to);
                }
                if let Mode::Transition { t, .. } = self.mode
                    && t >= 0.7
                {
                    self.mode = Mode::Playing;
                }
            }
            Mode::GameOver { t } => {
                *t += dt;
                if *t > 1.2 && input.action {
                    self.respawn();
                }
            }
            Mode::Victory { t } => {
                *t += dt;
            }
        }
    }

    fn update_dialog(&mut self, dt: f32, input: &Input) {
        let Mode::Dialog(d) = &mut self.mode else {
            return;
        };
        let before = d.visible_chars();
        d.shown += dt * 45.0;
        if d.visible_chars() / 3 != before / 3 && !d.line_done() {
            self.events.push(Sfx::Text);
        }
        if !input.action {
            return;
        }
        let Mode::Dialog(d) = &mut self.mode else {
            return;
        };
        if !d.line_done() {
            d.shown = d.current().chars().count() as f32;
        } else if d.line + 1 < d.lines.len() {
            d.line += 1;
            d.shown = 0.0;
            self.events.push(Sfx::Text);
        } else {
            let end = d.end;
            self.mode = Mode::Playing;
            match end {
                DialogEnd::None => {}
                DialogEnd::GiveSword => {
                    self.player.has_sword = true;
                    self.checkpoint = true;
                    self.events.push(Sfx::Item);
                }
                DialogEnd::Win => {
                    self.events.push(Sfx::Victory);
                    self.mode = Mode::Victory { t: 0.0 };
                }
            }
        }
    }

    fn update_playing(&mut self, dt: f32, input: &Input) {
        self.update_player(dt, input);
        if !matches!(self.mode, Mode::Playing) {
            return;
        }
        self.update_enemies(dt);
        self.update_projectiles(dt);
        self.update_pickups(dt);
        self.check_tile_triggers();
        if self.player.hp <= 0 && matches!(self.mode, Mode::Playing) {
            self.player.hp = 0;
            self.deaths += 1;
            self.events.push(Sfx::Hurt);
            self.burst(self.player.pos, Bit::Blood, 24, 4.0);
            self.mode = Mode::GameOver { t: 0.0 };
        }
    }

    fn update_player(&mut self, dt: f32, input: &Input) {
        let p = &mut self.player;
        p.hurt_t = (p.hurt_t - dt).max(0.0);
        p.swing_t = (p.swing_t - dt).max(0.0);

        let dir = iso::screen_dir_to_world(input.move_dir);
        p.moving = dir.length_squared() > 0.01;
        if p.moving && !p.swinging() {
            p.facing = dir.normalize();
        }
        let speed = if p.swinging() { 0.35 } else { 1.0 } * PLAYER_SPEED;
        let delta = dir * speed * dt + p.knock * dt;
        p.knock *= (1.0 - 10.0 * dt).max(0.0);
        if p.moving {
            p.walk_t += dt * 10.0;
        }
        let (mut pos, _) = self
            .stage()
            .map
            .slide(self.player.pos, delta, PLAYER_RADIUS, false);
        // People are solid: step back out of anyone the hero walks into.
        for n in &self.stage().npcs {
            let d = pos - n.pos;
            let min = PLAYER_RADIUS + 0.3;
            if d.length() < min {
                let push = d.normalize_or(vec2(0.0, 1.0)) * min;
                let (out, _) =
                    self.stage()
                        .map
                        .slide(pos, n.pos + push - pos, PLAYER_RADIUS, false);
                pos = out;
            }
        }
        self.player.pos = pos;

        if input.action && !self.player.swinging() && !self.try_interact() && self.player.has_sword
        {
            let p = &mut self.player;
            p.swing_t = SWING_TIME;
            p.swing_id += 1;
            self.events.push(Sfx::Swing);
            self.cut_bushes();
        }
        if self.player.swinging() && SWING_TIME - self.player.swing_t <= SWING_ACTIVE {
            self.sword_hits();
        }
    }

    /// What the action button would do right now, for on-screen prompts.
    pub fn interaction_hint(&self) -> Option<&'static str> {
        if !matches!(self.mode, Mode::Playing) {
            return None;
        }
        let reach = self.player.pos + self.player.facing * INTERACT_REACH;
        if self
            .stage()
            .npcs
            .iter()
            .any(|n| n.pos.distance(reach) < 0.8 || n.pos.distance(self.player.pos) < 1.3)
        {
            return Some("Talk");
        }
        let (tx, ty) = tile_at(reach);
        match self.stage().map.get(tx, ty) {
            Tile::Sign => Some("Read"),
            Tile::Chest => Some("Open"),
            Tile::DoorLocked => Some("Unlock"),
            Tile::Torch => Some("Snuff"),
            Tile::TorchOut => Some("Light"),
            _ => None,
        }
    }

    /// Talks, reads, opens or unlocks whatever the player faces. Returns
    /// whether something was there.
    fn try_interact(&mut self) -> bool {
        let reach = self.player.pos + self.player.facing * INTERACT_REACH;
        // People first.
        let npc = self
            .stage()
            .npcs
            .iter()
            .position(|n| n.pos.distance(reach) < 0.8 || n.pos.distance(self.player.pos) < 1.3);
        if let Some(i) = npc {
            let talks = self.stage().npcs[i].talks;
            self.stage_mut().npcs[i].talks += 1;
            if !self.player.has_sword {
                self.say(
                    &[
                        "Ah, a traveler! You came at a dark hour.",
                        "The Thornheart sleeps in the Sunken Ruins to the south. Something has poisoned it.",
                        "Its brambles creep across Thornvale and wake the beasts of the wild.",
                        "Take my old blade. Cut through the brambles and bring the Thornheart home.",
                        "You got the SWORD! Use the action button to swing it.",
                    ],
                    DialogEnd::GiveSword,
                );
            } else if self.boss_defeated {
                self.say(&["You did it! Thornvale breathes again."], DialogEnd::None);
            } else {
                let hint: &[&str] = match talks % 3 {
                    0 => &["Bushes hide all sorts of things. Don't be shy with that sword."],
                    1 => &["Locked doors in the ruins need small keys. Search every chest."],
                    _ => &[
                        "The warden of the heart charges blindly. Let it hit a wall, then strike!",
                    ],
                };
                self.say(hint, DialogEnd::None);
            }
            return true;
        }

        let (tx, ty) = tile_at(reach);
        let tile = self.stage().map.get(tx, ty);
        match tile {
            Tile::Sign => {
                let text = self.stage().map.sign(tx, ty).unwrap_or("...");
                self.say(&[text], DialogEnd::None);
                true
            }
            Tile::Chest => {
                let treasure = self.stage().map.chest(tx, ty);
                self.stage_mut().map.set(tx, ty, Tile::ChestOpen);
                self.checkpoint = true;
                self.events.push(Sfx::Chest);
                match treasure {
                    Some(Treasure::Key) => {
                        self.player.keys += 1;
                        self.say(&["You found a SMALL KEY!"], DialogEnd::None);
                    }
                    Some(Treasure::Gems(n)) => {
                        self.player.gems += n;
                        let text = format!("You found {n} gems!");
                        self.say(&[text.as_str()], DialogEnd::None);
                    }
                    Some(Treasure::HeartContainer) => {
                        self.player.max_hp += 2;
                        self.player.hp = self.player.max_hp;
                        self.say(
                            &["You found a HEART CONTAINER! Your life grows."],
                            DialogEnd::None,
                        );
                    }
                    None => self.say(&["It's empty."], DialogEnd::None),
                }
                self.events.push(Sfx::Item);
                true
            }
            Tile::ChestOpen => {
                self.say(&["It's empty."], DialogEnd::None);
                true
            }
            Tile::Torch | Tile::TorchOut => {
                let lit = tile == Tile::TorchOut;
                let to = if lit { Tile::Torch } else { Tile::TorchOut };
                self.stage_mut().map.set(tx, ty, to);
                self.events.push(if lit { Sfx::Item } else { Sfx::Cut });
                self.burst(tile_center(tx, ty), Bit::Ember, 6, 1.5);
                true
            }
            Tile::DoorLocked => {
                if self.player.keys > 0 {
                    self.player.keys -= 1;
                    self.stage_mut().map.set(tx, ty, Tile::DoorOpen);
                    self.checkpoint = true;
                    self.events.push(Sfx::Door);
                    self.burst(tile_center(tx, ty), Bit::Wood, 12, 2.5);
                } else {
                    self.events.push(Sfx::Locked);
                    self.say(
                        &["It's locked. A small key would open it."],
                        DialogEnd::None,
                    );
                }
                true
            }
            _ => false,
        }
    }

    fn cut_bushes(&mut self) {
        let c = self.player.sword_point();
        let (cx, cy) = tile_at(c);
        let mut cut = Vec::new();
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                if self.stage().map.get(x, y) == Tile::Bush
                    && tile_center(x, y).distance(c) < SWORD_RADIUS + 0.45
                {
                    cut.push((x, y));
                }
            }
        }
        for (x, y) in cut {
            self.stage_mut().map.set(x, y, Tile::Grass);
            self.events.push(Sfx::Cut);
            let at = tile_center(x, y);
            self.burst(at, Bit::Leaf, 10, 2.5);
            self.maybe_drop(at, 0.4);
        }
    }

    fn sword_hits(&mut self) {
        let c = self.player.sword_point();
        let id = self.player.swing_id;
        let from = self.player.pos;
        let mut hits = Vec::new();
        for (i, e) in self.stage().enemies.iter().enumerate() {
            if e.last_swing != id && e.pos.distance(c) < SWORD_RADIUS + e.kind.radius() {
                hits.push(i);
            }
        }
        // A killing blow removes the enemy and shifts every later one down,
        // so work from the back to keep the remaining indices valid.
        for i in hits.into_iter().rev() {
            self.damage_enemy(i, from);
        }
        // The sword knocks thorns out of the air.
        let before = self.stage().projectiles.len();
        self.stage_mut()
            .projectiles
            .retain(|p| p.pos.distance(c) > SWORD_RADIUS);
        if self.stage().projectiles.len() != before {
            self.events.push(Sfx::Hit);
        }
    }

    fn damage_enemy(&mut self, i: usize, from: Vec2) {
        let id = self.player.swing_id;
        let e = &mut self.stage_mut().enemies[i];
        e.last_swing = id;
        let mut dmg = 1;
        if e.kind == EnemyKind::Boss {
            if e.phase == BossPhase::Idle {
                e.phase = BossPhase::Stalk;
                e.timer = 1.0;
            }
            // Its bark is armour; only a dazed warden can be hurt.
            dmg = if e.phase == BossPhase::Stunned { 2 } else { 0 };
        }
        if dmg == 0 {
            let pos = e.pos;
            self.events.push(Sfx::Locked);
            self.player.knock = (self.player.pos - pos).normalize_or_zero() * 6.0;
            self.burst(self.player.sword_point(), Bit::Spark, 4, 1.5);
            return;
        }
        let was_calm = e.kind == EnemyKind::Boss && e.hp > EnemyKind::Boss.max_hp() / 2;
        e.hp -= dmg;
        e.hurt_t = 0.3;
        let enraged_now = was_calm && e.hp <= EnemyKind::Boss.max_hp() / 2 && e.hp > 0;
        let away = (e.pos - from).normalize_or_zero();
        e.knock = away * e.kind.knockback();
        let (kind, pos, dead) = (e.kind, e.pos, e.hp <= 0);
        if enraged_now {
            self.snuff_torches(pos, 10.0);
        }
        self.events.push(Sfx::Hit);
        self.burst(pos, Bit::Spark, 5, 2.0);
        if dead {
            self.kill_enemy(i, kind, pos);
        }
    }

    fn kill_enemy(&mut self, i: usize, kind: EnemyKind, pos: Vec2) {
        self.stage_mut().enemies.remove(i);
        self.events.push(Sfx::EnemyDie);
        let color = match kind {
            EnemyKind::Slime => Bit::Slime,
            EnemyKind::Bat => Bit::Bat,
            EnemyKind::Knight => Bit::Metal,
            EnemyKind::Boss => Bit::Ember,
        };
        if kind == EnemyKind::Boss {
            self.burst(pos, color, 60, 6.0);
            self.shake = 0.6;
            self.boss_defeated = true;
            self.checkpoint = true;
            self.stage_mut().projectiles.clear();
            self.stage_mut()
                .pickups
                .push(Pickup::dropped(PickupKind::Thornheart, pos));
        } else {
            self.burst(pos, color, 14, 3.0);
            self.maybe_drop(pos, 0.55);
        }
    }

    /// The warden's fury blows out the torches around it: the room goes
    /// dark until the hero lights them again.
    fn snuff_torches(&mut self, at: Vec2, reach: f32) {
        let map = &mut self.stage_mut().map;
        let mut out = Vec::new();
        for y in 0..map.h {
            for x in 0..map.w {
                if map.get(x, y) == Tile::Torch && tile_center(x, y).distance(at) < reach {
                    map.set(x, y, Tile::TorchOut);
                    out.push(tile_center(x, y));
                }
            }
        }
        if !out.is_empty() {
            self.events.push(Sfx::BossRoar);
            self.shake = 0.5;
            for p in out {
                self.burst(p, Bit::Ember, 5, 1.5);
            }
        }
    }

    fn maybe_drop(&mut self, pos: Vec2, chance: f32) {
        if self.rand() > chance {
            return;
        }
        let hurt = self.player.hp < self.player.max_hp;
        let kind = if hurt && self.rand() < 0.5 {
            PickupKind::Heart
        } else if self.rand() < 0.15 {
            PickupKind::BigGem
        } else {
            PickupKind::Gem
        };
        self.stage_mut().pickups.push(Pickup::dropped(kind, pos));
    }

    fn hurt_player(&mut self, dmg: i32, from: Vec2) {
        if self.player.hurt_t > 0.0 || self.player.hp <= 0 {
            return;
        }
        self.player.hp -= dmg;
        self.player.hurt_t = HURT_TIME;
        let away = (self.player.pos - from).normalize_or_zero();
        self.player.knock = away * 9.0;
        self.shake = 0.25;
        self.events.push(Sfx::Hurt);
    }

    fn update_enemies(&mut self, dt: f32) {
        let ppos = self.player.pos;
        let mut n = 0;
        while n < self.stage().enemies.len() {
            let mut e = self.stage().enemies[n].clone();
            // Enemies far away stay asleep.
            if e.pos.distance(ppos) > 13.0 {
                n += 1;
                continue;
            }
            e.anim += dt;
            e.hurt_t = (e.hurt_t - dt).max(0.0);
            e.timer -= dt;
            let flying = e.kind.flying();
            let r = e.kind.radius();
            let to_player = ppos - e.pos;
            let dist = to_player.length();
            let mut want = Vec2::ZERO;
            match e.kind {
                EnemyKind::Slime => {
                    if e.timer <= 0.0 {
                        let dir = if dist < 6.0 {
                            (to_player.normalize_or_zero() + self.rand_dir() * 0.4)
                                .normalize_or_zero()
                        } else {
                            self.rand_dir()
                        };
                        e.vel = dir * 3.2;
                        e.timer = self.rand_range(0.9, 1.5);
                        e.hop_t = 0.0;
                    }
                    e.hop_t += dt;
                    let since = e.hop_t;
                    if since < 0.4 {
                        want = e.vel;
                        e.z = (since / 0.4 * std::f32::consts::PI).sin() * 0.35;
                    } else {
                        e.z = 0.0;
                    }
                }
                EnemyKind::Bat => {
                    let target = if dist < 7.0 { ppos } else { e.home };
                    let perp = vec2(-to_player.y, to_player.x).normalize_or_zero();
                    let wobble = perp * (e.anim * 5.0).sin() * 1.5;
                    let speed = if dist < 7.0 { 2.6 } else { 1.0 };
                    want = ((target - e.pos).normalize_or_zero() * speed + wobble)
                        .clamp_length_max(3.5);
                    e.z = 0.6 + (e.anim * 8.0).sin() * 0.08;
                }
                EnemyKind::Knight => {
                    if dist < 7.0 {
                        want = to_player.normalize_or_zero() * 1.9;
                    } else {
                        if e.timer <= 0.0 {
                            e.vel = self.rand_dir() * 1.0;
                            e.timer = self.rand_range(1.0, 2.5);
                        }
                        if e.pos.distance(e.home) > 3.0 {
                            e.vel = (e.home - e.pos).normalize_or_zero();
                        }
                        want = e.vel;
                    }
                }
                EnemyKind::Boss => {
                    want = self.boss_think(&mut e, dt, to_player, dist);
                }
            }
            let delta = (want + e.knock) * dt;
            e.knock *= (1.0 - 9.0 * dt).max(0.0);
            let (pos, blocked) = self.stage().map.slide(e.pos, delta, r, flying);
            e.pos = pos;
            if e.kind == EnemyKind::Boss && e.phase == BossPhase::Charge && blocked {
                e.phase = BossPhase::Stunned;
                e.timer = 1.6;
                self.shake = 0.4;
                self.events.push(Sfx::Door);
                self.burst(e.pos, Bit::Stone, 16, 3.0);
            }
            if e.kind == EnemyKind::Slime && blocked {
                e.vel = -e.vel;
            }
            // Touch damage, unless the enemy is reeling from a hit.
            let touching = e.pos.distance(ppos) < r + PLAYER_RADIUS && (e.z < 0.5 || flying);
            let stunned = e.kind == EnemyKind::Boss && e.phase == BossPhase::Stunned;
            let (kind, epos) = (e.kind, e.pos);
            if n < self.stage().enemies.len() {
                self.stage_mut().enemies[n] = e;
            }
            if touching && !stunned && self.stage().enemies[n].hurt_t <= 0.0 {
                self.hurt_player(kind.damage(), epos);
            }
            n += 1;
        }
    }

    fn boss_think(&mut self, e: &mut Enemy, _dt: f32, to_player: Vec2, dist: f32) -> Vec2 {
        let enraged = e.hp <= EnemyKind::Boss.max_hp() / 2;
        match e.phase {
            BossPhase::Idle => {
                if dist < 6.0 {
                    e.phase = BossPhase::Stalk;
                    e.timer = 1.5;
                    self.events.push(Sfx::BossRoar);
                    self.shake = 0.5;
                }
                Vec2::ZERO
            }
            BossPhase::Stalk => {
                if e.timer <= 0.0 {
                    e.volleys += 1;
                    if e.volleys.is_multiple_of(3) {
                        e.phase = BossPhase::Volley;
                        e.timer = 0.5;
                    } else {
                        e.phase = BossPhase::WindUp;
                        e.timer = if enraged { 0.45 } else { 0.7 };
                        e.charge_dir = to_player.normalize_or_zero();
                    }
                }
                to_player.normalize_or_zero() * if enraged { 1.6 } else { 1.1 }
            }
            BossPhase::WindUp => {
                e.charge_dir = to_player.normalize_or_zero();
                if e.timer <= 0.0 {
                    e.phase = BossPhase::Charge;
                    e.timer = 1.4;
                    self.events.push(Sfx::BossRoar);
                }
                Vec2::ZERO
            }
            BossPhase::Charge => {
                if e.timer <= 0.0 {
                    e.phase = BossPhase::Stalk;
                    e.timer = 1.5;
                }
                e.charge_dir * if enraged { 10.0 } else { 8.0 }
            }
            BossPhase::Stunned => {
                if e.timer <= 0.0 {
                    e.phase = BossPhase::Stalk;
                    e.timer = if enraged { 1.0 } else { 1.8 };
                }
                Vec2::ZERO
            }
            BossPhase::Volley => {
                if e.timer <= 0.0 {
                    let count = if enraged { 14 } else { 10 };
                    let offset = self.rand_range(0.0, 1.0);
                    for k in 0..count {
                        let a = (k as f32 + offset) / count as f32 * std::f32::consts::TAU;
                        let dir = vec2(a.cos(), a.sin());
                        self.stage_mut().projectiles.push(Projectile {
                            pos: e.pos + dir * 0.9,
                            vel: dir * 4.0,
                            life: 4.0,
                        });
                    }
                    self.events.push(Sfx::Thorn);
                    e.phase = BossPhase::Stalk;
                    e.timer = 1.6;
                }
                Vec2::ZERO
            }
        }
    }

    fn update_projectiles(&mut self, dt: f32) {
        let ppos = self.player.pos;
        let mut hit = None;
        let stage = self.stage_mut();
        for p in &mut stage.projectiles {
            p.pos += p.vel * dt;
            p.life -= dt;
            if stage.map.tile_at_pos(p.pos).blocks_flying() {
                p.life = 0.0;
            }
            if p.life > 0.0 && p.pos.distance(ppos) < PLAYER_RADIUS + 0.15 {
                hit = Some(p.pos - p.vel);
                p.life = 0.0;
            }
        }
        stage.projectiles.retain(|p| p.life > 0.0);
        if let Some(from) = hit {
            self.hurt_player(1, from);
        }
    }

    fn update_pickups(&mut self, dt: f32) {
        let ppos = self.player.pos;
        let mut got = Vec::new();
        let stage = self.stage_mut();
        let map = &stage.map;
        for (i, p) in stage.pickups.iter_mut().enumerate() {
            // A drop beside a rock, wall or water can land where the player
            // can't get close enough to grab it: nudge it to open ground.
            if map.collides(p.pos, PLAYER_RADIUS, false)
                && let Some(to) = map.nearest_open(p.pos, PLAYER_RADIUS, false, 3.0)
            {
                let gap = to - p.pos;
                let step = PICKUP_NUDGE_SPEED * dt;
                p.pos = if gap.length() <= step {
                    to
                } else {
                    p.pos + gap.normalize() * step
                };
            }
            p.age += dt;
            p.vz -= 18.0 * dt;
            p.z = (p.z + p.vz * dt).max(0.0);
            if p.z == 0.0 {
                p.vz = if p.vz < -2.0 { -p.vz * 0.4 } else { 0.0 };
            }
            if p.age > 0.35 && p.pos.distance(ppos) < 0.6 {
                got.push(i);
            }
        }
        for i in got.into_iter().rev() {
            let p = self.stage_mut().pickups.remove(i);
            self.collect(p.kind);
        }
    }

    fn collect(&mut self, kind: PickupKind) {
        let pl = &mut self.player;
        match kind {
            PickupKind::Heart => {
                pl.hp = (pl.hp + 2).min(pl.max_hp);
                self.events.push(Sfx::Heart);
            }
            PickupKind::Gem => {
                pl.gems += 1;
                self.events.push(Sfx::Gem);
            }
            PickupKind::BigGem => {
                pl.gems += 5;
                self.events.push(Sfx::Gem);
            }
            PickupKind::Key => {
                pl.keys += 1;
                self.checkpoint = true;
                self.events.push(Sfx::Item);
            }
            PickupKind::HeartContainer => {
                pl.max_hp += 2;
                pl.hp = pl.max_hp;
                self.checkpoint = true;
                self.events.push(Sfx::Item);
            }
            PickupKind::Thornheart => {
                pl.hp = pl.max_hp;
                self.events.push(Sfx::Item);
                self.say(
                    &[
                        "You got the THORNHEART!",
                        "Its poison fades in your hands. Far above, the brambles begin to wither.",
                        "Thornvale is safe once more.",
                    ],
                    DialogEnd::Win,
                );
            }
        }
    }

    fn check_tile_triggers(&mut self) {
        let tile = self.stage().map.tile_at_pos(self.player.pos);
        match tile {
            Tile::Entrance => {
                self.events.push(Sfx::Stairs);
                self.mode = Mode::Transition {
                    t: 0.0,
                    to: Level::Dungeon,
                    swapped: false,
                };
            }
            Tile::Exit => {
                self.events.push(Sfx::Stairs);
                self.mode = Mode::Transition {
                    t: 0.0,
                    to: Level::Overworld,
                    swapped: false,
                };
            }
            Tile::Spikes => {
                let back = self.player.pos - self.player.facing;
                self.hurt_player(1, back);
            }
            _ => {}
        }
    }

    fn enter_level(&mut self, to: Level) {
        self.level = to;
        self.checkpoint = true;
        self.stage_mut().projectiles.clear();
        let map = &self.stage().map;
        self.player.pos = match to {
            Level::Dungeon => map.start,
            Level::Overworld => {
                let (ex, ey) = map.find(Tile::Entrance).expect("overworld has an entrance");
                let (nx, ny) = map.open_neighbour(ex, ey).unwrap_or((ex, ey + 1));
                tile_center(nx, ny)
            }
        };
        self.player.knock = Vec2::ZERO;
        let away = match to {
            Level::Dungeon => vec2(0.0, -1.0),
            Level::Overworld => vec2(0.0, 1.0),
        };
        self.player.facing = iso::screen_dir_to_world(away);
    }

    fn respawn(&mut self) {
        let start = self.stage().map.start;
        self.player.pos = start;
        self.player.hp = self.player.max_hp;
        self.player.hurt_t = HURT_TIME;
        self.player.knock = Vec2::ZERO;
        self.player.swing_t = 0.0;
        // A fresh start against the boss, too.
        for e in &mut self.dungeon.enemies {
            if e.kind == EnemyKind::Boss {
                *e = Enemy::new(EnemyKind::Boss, e.home);
            }
        }
        self.stage_mut().projectiles.clear();
        self.mode = Mode::Playing;
    }

    fn burst(&mut self, pos: Vec2, bit: Bit, n: usize, speed: f32) {
        for _ in 0..n {
            let dir = self.rand_dir();
            let s = self.rand_range(0.3, 1.0) * speed;
            let life = self.rand_range(0.3, 0.7);
            let vz = self.rand_range(1.0, 4.0);
            let size = if self.rand() < 0.4 { 2 } else { 1 };
            self.particles.push(Particle {
                pos,
                z: 0.3,
                vel: dir * s,
                vz,
                life,
                max_life: life,
                bit,
                size,
            });
        }
    }

    fn update_particles(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.pos += p.vel * dt;
            p.vel *= (1.0 - 3.0 * dt).max(0.0);
            p.vz -= 14.0 * dt;
            p.z = (p.z + p.vz * dt).max(0.0);
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    pub fn map_kind(&self) -> MapKind {
        self.stage().map.kind
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn idle() -> Input {
        Input::default()
    }

    fn press() -> Input {
        Input {
            action: true,
            ..Default::default()
        }
    }

    fn step(w: &mut World, input: &Input, secs: f32) {
        let mut t = 0.0;
        let mut first = true;
        while t < secs {
            let i = if first {
                *input
            } else {
                Input {
                    action: false,
                    ..*input
                }
            };
            w.update(DT, &i);
            first = false;
            t += DT;
        }
    }

    /// Advances through any open dialog.
    fn finish_dialog(w: &mut World) {
        for _ in 0..50 {
            if !matches!(w.mode, Mode::Dialog(_)) {
                return;
            }
            w.update(DT, &press());
        }
        panic!("dialog did not close");
    }

    fn face(w: &mut World, world_dir: Vec2) {
        w.player.facing = world_dir.normalize();
    }

    fn clear_enemies(w: &mut World) {
        w.overworld.enemies.clear();
        w.dungeon.enemies.clear();
    }

    #[test]
    fn pickups_jammed_against_walls_slide_free() {
        let mut w = World::new();
        clear_enemies(&mut w);
        w.overworld.pickups.clear();
        // Right up against the tree line at x = 0, where the player can't reach.
        let y = w.player.pos.y;
        let jammed = vec2(1.05, y);
        assert!(w.overworld.map.collides(jammed, PLAYER_RADIUS, false));
        w.overworld
            .pickups
            .push(Pickup::dropped(PickupKind::Gem, jammed));
        w.player.pos = vec2(6.5, y);
        step(&mut w, &idle(), 1.0);
        let p = w.overworld.pickups[0].pos;
        assert!(!w.overworld.map.collides(p, PLAYER_RADIUS, false));
        assert!(p.x >= 1.0 + PLAYER_RADIUS - 0.01);
    }

    #[test]
    fn sage_gives_the_sword() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let sage = w.overworld.npcs[0].pos;
        w.player.pos = sage - vec2(1.0, 0.0);
        face(&mut w, vec2(1.0, 0.0));
        assert!(!w.player.has_sword);
        w.update(DT, &press());
        assert!(matches!(w.mode, Mode::Dialog(_)));
        finish_dialog(&mut w);
        assert!(w.player.has_sword);
        assert!(w.events.contains(&Sfx::Item));
    }

    #[test]
    fn walking_moves_up_screen() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let before = iso::to_screen(w.player.pos);
        let up = Input {
            move_dir: vec2(0.0, -1.0),
            action: false,
        };
        step(&mut w, &up, 0.3);
        let after = iso::to_screen(w.player.pos);
        assert!(after.y < before.y - 1.0);
        assert!((after.x - before.x).abs() < 0.5);
    }

    #[test]
    fn walls_stop_the_player() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let left = Input {
            move_dir: iso::world_dir_to_screen(vec2(-1.0, 0.0)),
            action: false,
        };
        step(&mut w, &left, 5.0);
        // The overworld's left edge is a tree line at x = 0.
        assert!(w.player.pos.x >= 1.0 + PLAYER_RADIUS - 0.01);
    }

    #[test]
    fn sword_kills_a_slime_and_cuts_bushes() {
        let mut w = World::new();
        clear_enemies(&mut w);
        w.player.has_sword = true;
        let p = w.player.pos;
        w.overworld
            .enemies
            .push(Enemy::new(EnemyKind::Slime, p + vec2(0.8, 0.0)));
        face(&mut w, vec2(1.0, 0.0));
        w.update(DT, &press());
        assert_eq!(w.overworld.enemies[0].hp, 1);
        // One swing hits once, however long it lasts.
        step(&mut w, &idle(), 0.3);
        assert_eq!(w.overworld.enemies[0].hp, 1);
        let e = &mut w.overworld.enemies[0];
        e.pos = w.player.pos + vec2(0.8, 0.0);
        e.knock = Vec2::ZERO;
        w.update(DT, &press());
        assert!(w.overworld.enemies.is_empty());
        assert!(w.events.contains(&Sfx::EnemyDie));

        // Bushes beside the hidden chest.
        let bush = (5, 8);
        assert_eq!(w.overworld.map.get(bush.0, bush.1), Tile::Bush);
        w.player.pos = tile_center(5, 7);
        face(&mut w, vec2(0.0, 1.0));
        step(&mut w, &idle(), 0.5);
        w.update(DT, &press());
        assert_eq!(w.overworld.map.get(bush.0, bush.1), Tile::Grass);
    }

    #[test]
    fn keys_open_locked_doors() {
        let mut w = World::new();
        clear_enemies(&mut w);
        w.level = Level::Dungeon;
        let (dx, dy) = w.dungeon.map.find(Tile::DoorLocked).unwrap();
        w.player.pos = tile_center(dx - 1, dy);
        face(&mut w, vec2(1.0, 0.0));
        w.update(DT, &press());
        assert_eq!(w.dungeon.map.get(dx, dy), Tile::DoorLocked);
        assert!(w.events.contains(&Sfx::Locked));
        finish_dialog(&mut w);
        w.player.keys = 1;
        w.update(DT, &press());
        assert_eq!(w.dungeon.map.get(dx, dy), Tile::DoorOpen);
        assert_eq!(w.player.keys, 0);
    }

    #[test]
    fn chests_give_treasure_once() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let ((cx, cy), treasure) = w.overworld.map.chests[1];
        assert_eq!(treasure, Treasure::Gems(20));
        w.player.pos = tile_center(cx, cy + 1);
        face(&mut w, vec2(0.0, -1.0));
        w.update(DT, &press());
        finish_dialog(&mut w);
        assert_eq!(w.player.gems, 20);
        assert_eq!(w.overworld.map.get(cx, cy), Tile::ChestOpen);
        w.update(DT, &press());
        finish_dialog(&mut w);
        assert_eq!(w.player.gems, 20);
    }

    #[test]
    fn enemies_hurt_with_invulnerability_frames() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let p = w.player.pos;
        w.overworld.enemies.push(Enemy::new(EnemyKind::Knight, p));
        w.update(DT, &idle());
        assert_eq!(w.player.hp, START_HP - 2);
        w.overworld.enemies[0].pos = w.player.pos;
        w.update(DT, &idle());
        assert_eq!(w.player.hp, START_HP - 2, "no damage while invulnerable");
    }

    #[test]
    fn one_swing_can_kill_several_enemies() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let c = w.player.sword_point();
        for _ in 0..5 {
            let mut e = Enemy::new(EnemyKind::Slime, c);
            e.hp = 1;
            w.overworld.enemies.push(e);
        }
        // Only the second and last are caught by the blade.
        for i in [0, 2, 3] {
            w.overworld.enemies[i].pos = c + vec2(20.0, 0.0);
        }
        w.player.swing_id += 1;
        w.sword_hits();
        assert_eq!(w.overworld.enemies.len(), 3);
        assert!(w.overworld.enemies.iter().all(|e| e.hp == 1));
    }

    #[test]
    fn dying_and_respawning() {
        let mut w = World::new();
        clear_enemies(&mut w);
        w.player.hp = 1;
        let p = w.player.pos;
        w.overworld.enemies.push(Enemy::new(EnemyKind::Knight, p));
        w.update(DT, &idle());
        assert!(matches!(w.mode, Mode::GameOver { .. }));
        step(&mut w, &idle(), 1.5);
        w.update(DT, &press());
        assert!(matches!(w.mode, Mode::Playing));
        assert_eq!(w.player.hp, w.player.max_hp);
        assert_eq!(w.deaths, 1);
    }

    #[test]
    fn entrance_and_exit_swap_levels() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let (ex, ey) = w.overworld.map.find(Tile::Entrance).unwrap();
        w.player.pos = tile_center(ex, ey);
        step(&mut w, &idle(), 1.0);
        assert_eq!(w.level, Level::Dungeon);
        assert_eq!(w.player.pos, w.dungeon.map.start);
        let (xx, xy) = w.dungeon.map.find(Tile::Exit).unwrap();
        w.player.pos = tile_center(xx, xy);
        step(&mut w, &idle(), 1.0);
        assert_eq!(w.level, Level::Overworld);
        assert_ne!(w.overworld.map.tile_at_pos(w.player.pos), Tile::Entrance);
    }

    #[test]
    fn boss_charges_into_walls_and_can_be_beaten() {
        let mut w = World::new();
        w.level = Level::Dungeon;
        w.dungeon.enemies.retain(|e| e.kind == EnemyKind::Boss);
        w.player.has_sword = true;
        w.player.max_hp = 1000;
        w.player.hp = 1000;
        let boss_home = w.dungeon.enemies[0].pos;
        w.player.pos = boss_home + vec2(3.0, 0.0);
        let mut saw_stun = false;
        let mut saw_volley = false;
        for _ in 0..(60 * 60) {
            if let Some(b) = w.dungeon.enemies.first() {
                saw_stun |= b.phase == BossPhase::Stunned;
                saw_volley |= !w.dungeon.projectiles.is_empty();
                // Chase and strike.
                let to = b.pos - w.player.pos;
                face(&mut w, to);
                let close = to.length() < 1.5;
                let input = Input {
                    action: close,
                    move_dir: if close {
                        Vec2::ZERO
                    } else {
                        iso::world_dir_to_screen(to)
                    },
                };
                w.update(DT, &input);
                if let Mode::Dialog(_) = w.mode {
                    finish_dialog(&mut w);
                }
            } else {
                break;
            }
        }
        assert!(saw_stun, "boss never got stunned");
        assert!(saw_volley, "boss never threw thorns");
        assert!(w.boss_defeated, "boss survived");
        assert!(
            w.dungeon
                .pickups
                .iter()
                .any(|p| p.kind == PickupKind::Thornheart)
        );
    }

    #[test]
    fn collecting_the_thornheart_wins() {
        let mut w = World::new();
        clear_enemies(&mut w);
        let p = w.player.pos;
        w.overworld
            .pickups
            .push(Pickup::still(PickupKind::Thornheart, p));
        w.update(DT, &idle());
        finish_dialog(&mut w);
        assert!(matches!(w.mode, Mode::Victory { .. }));
    }

    #[test]
    fn spikes_hurt() {
        let mut w = World::new();
        clear_enemies(&mut w);
        w.level = Level::Dungeon;
        let (sx, sy) = w.dungeon.map.find(Tile::Spikes).unwrap();
        w.player.pos = tile_center(sx, sy);
        w.update(DT, &idle());
        assert_eq!(w.player.hp, START_HP - 1);
    }

    #[test]
    fn rng_is_in_range() {
        let mut w = World::with_seed(42);
        for _ in 0..1000 {
            let r = w.rand();
            assert!((0.0..1.0).contains(&r));
        }
    }
}
