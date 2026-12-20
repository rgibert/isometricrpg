//! Tile maps: parsing from ASCII art, tile properties and collision.

use macroquad::math::{Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Grass,
    Flowers,
    Path,
    Water,
    Bridge,
    Tree,
    Bush,
    Rock,
    Cliff,
    Sign,
    Entrance,
    Floor,
    Wall,
    Torch,
    /// A torch that has been put out.
    TorchOut,
    Spikes,
    DoorLocked,
    DoorOpen,
    Exit,
    Chest,
    ChestOpen,
}

impl Tile {
    /// Whether walkers (the player and ground enemies) are blocked.
    pub fn is_solid(self) -> bool {
        matches!(
            self,
            Tile::Water
                | Tile::Tree
                | Tile::Bush
                | Tile::Rock
                | Tile::Cliff
                | Tile::Sign
                | Tile::Wall
                | Tile::Torch
                | Tile::TorchOut
                | Tile::DoorLocked
                | Tile::Chest
                | Tile::ChestOpen
        )
    }

    /// Whether flyers (bats, thorns) are blocked. They pass over water,
    /// bushes and other low obstacles.
    pub fn blocks_flying(self) -> bool {
        matches!(
            self,
            Tile::Tree | Tile::Cliff | Tile::Wall | Tile::Torch | Tile::TorchOut | Tile::DoorLocked
        )
    }

    /// Whether light stops here: walls, wall torches and locked doors.
    pub fn blocks_light(self) -> bool {
        matches!(
            self,
            Tile::Wall | Tile::Torch | Tile::TorchOut | Tile::DoorLocked
        )
    }

    /// Tiles drawn as raised objects, sorted together with entities.
    pub fn is_tall(self) -> bool {
        matches!(
            self,
            Tile::Tree
                | Tile::Bush
                | Tile::Rock
                | Tile::Cliff
                | Tile::Sign
                | Tile::Entrance
                | Tile::Wall
                | Tile::Torch
                | Tile::TorchOut
                | Tile::DoorLocked
                | Tile::DoorOpen
                | Tile::Chest
                | Tile::ChestOpen
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapKind {
    Overworld,
    Dungeon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnKind {
    Sage,
    Slime,
    Bat,
    Knight,
    Boss,
    Heart,
    Gem,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spawn {
    pub kind: SpawnKind,
    pub pos: Vec2,
}

/// What a chest holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Treasure {
    Gems(u32),
    Key,
    HeartContainer,
}

#[derive(Clone, Debug)]
pub struct Map {
    pub kind: MapKind,
    pub w: i32,
    pub h: i32,
    tiles: Vec<Tile>,
    pub start: Vec2,
    pub spawns: Vec<Spawn>,
    /// Chest contents, keyed by tile coordinate.
    pub chests: Vec<((i32, i32), Treasure)>,
    /// Sign texts, keyed by tile coordinate.
    pub signs: Vec<((i32, i32), &'static str)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    Ragged { row: usize },
    UnknownChar { ch: char, row: usize, col: usize },
    NoStart,
    ChestCount { chests: usize, treasures: usize },
    SignCount { signs: usize, texts: usize },
}

/// Centre of a tile in world space.
pub fn tile_center(x: i32, y: i32) -> Vec2 {
    vec2(x as f32 + 0.5, y as f32 + 0.5)
}

/// The tile containing a world position.
pub fn tile_at(p: Vec2) -> (i32, i32) {
    (p.x.floor() as i32, p.y.floor() as i32)
}

impl Map {
    /// Parses a map. Chests and signs are matched with `treasures` and
    /// `signs` in reading order (left to right, top to bottom).
    pub fn parse(
        kind: MapKind,
        rows: &[&str],
        treasures: &[Treasure],
        signs: &[&'static str],
    ) -> Result<Map, ParseError> {
        let h = rows.len();
        if h == 0 {
            return Err(ParseError::Empty);
        }
        let w = rows[0].chars().count();
        let base = match kind {
            MapKind::Overworld => Tile::Grass,
            MapKind::Dungeon => Tile::Floor,
        };
        let mut map = Map {
            kind,
            w: w as i32,
            h: h as i32,
            tiles: Vec::with_capacity(w * h),
            start: Vec2::ZERO,
            spawns: Vec::new(),
            chests: Vec::new(),
            signs: Vec::new(),
        };
        let mut start = None;
        let mut chest_coords = Vec::new();
        let mut sign_coords = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            if row.chars().count() != w {
                return Err(ParseError::Ragged { row: y });
            }
            for (x, ch) in row.chars().enumerate() {
                let (xi, yi) = (x as i32, y as i32);
                let pos = tile_center(xi, yi);
                let mut spawn = |k| map.spawns.push(Spawn { kind: k, pos });
                let tile = match ch {
                    '.' => Tile::Grass,
                    ',' => Tile::Flowers,
                    ':' => Tile::Path,
                    '~' => Tile::Water,
                    '=' => Tile::Bridge,
                    'T' => Tile::Tree,
                    'b' => Tile::Bush,
                    'o' => Tile::Rock,
                    '%' => Tile::Cliff,
                    'D' => Tile::Entrance,
                    '_' => Tile::Floor,
                    '#' => Tile::Wall,
                    't' => Tile::Torch,
                    '^' => Tile::Spikes,
                    'L' => Tile::DoorLocked,
                    'X' => Tile::Exit,
                    '?' => {
                        sign_coords.push((xi, yi));
                        Tile::Sign
                    }
                    'C' => {
                        chest_coords.push((xi, yi));
                        Tile::Chest
                    }
                    '@' => {
                        start = Some(pos);
                        base
                    }
                    'N' => {
                        spawn(SpawnKind::Sage);
                        base
                    }
                    's' => {
                        spawn(SpawnKind::Slime);
                        base
                    }
                    'v' => {
                        spawn(SpawnKind::Bat);
                        base
                    }
                    'k' => {
                        spawn(SpawnKind::Knight);
                        base
                    }
                    'B' => {
                        spawn(SpawnKind::Boss);
                        base
                    }
                    'h' => {
                        spawn(SpawnKind::Heart);
                        base
                    }
                    '$' => {
                        spawn(SpawnKind::Gem);
                        base
                    }
                    other => {
                        return Err(ParseError::UnknownChar {
                            ch: other,
                            row: y,
                            col: x,
                        });
                    }
                };
                map.tiles.push(tile);
            }
        }
        if chest_coords.len() != treasures.len() {
            return Err(ParseError::ChestCount {
                chests: chest_coords.len(),
                treasures: treasures.len(),
            });
        }
        if sign_coords.len() != signs.len() {
            return Err(ParseError::SignCount {
                signs: sign_coords.len(),
                texts: signs.len(),
            });
        }
        map.chests = chest_coords
            .into_iter()
            .zip(treasures.iter().copied())
            .collect();
        map.signs = sign_coords.into_iter().zip(signs.iter().copied()).collect();
        map.start = start.ok_or(ParseError::NoStart)?;
        Ok(map)
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    /// The tile at a coordinate. Outside the map is treated as solid.
    pub fn get(&self, x: i32, y: i32) -> Tile {
        if self.in_bounds(x, y) {
            self.tiles[(y * self.w + x) as usize]
        } else {
            match self.kind {
                MapKind::Overworld => Tile::Tree,
                MapKind::Dungeon => Tile::Wall,
            }
        }
    }

    pub fn set(&mut self, x: i32, y: i32, t: Tile) {
        if self.in_bounds(x, y) {
            let w = self.w;
            self.tiles[(y * w + x) as usize] = t;
        }
    }

    pub fn tile_at_pos(&self, p: Vec2) -> Tile {
        let (x, y) = tile_at(p);
        self.get(x, y)
    }

    pub fn find(&self, t: Tile) -> Option<(i32, i32)> {
        let i = self.tiles.iter().position(|&x| x == t)?;
        Some((i as i32 % self.w, i as i32 / self.w))
    }

    pub fn chest(&self, x: i32, y: i32) -> Option<Treasure> {
        self.chests
            .iter()
            .find(|(c, _)| *c == (x, y))
            .map(|(_, t)| *t)
    }

    pub fn sign(&self, x: i32, y: i32) -> Option<&'static str> {
        self.signs
            .iter()
            .find(|(c, _)| *c == (x, y))
            .map(|(_, t)| *t)
    }

    /// Whether a square of half-size `r` centred at `p` overlaps a tile that
    /// blocks this kind of mover.
    pub fn collides(&self, p: Vec2, r: f32, flying: bool) -> bool {
        let x0 = (p.x - r).floor() as i32;
        let x1 = (p.x + r - 1e-4).floor() as i32;
        let y0 = (p.y - r).floor() as i32;
        let y1 = (p.y + r - 1e-4).floor() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let t = self.get(x, y);
                let blocked = if flying {
                    t.blocks_flying()
                } else {
                    t.is_solid()
                };
                if blocked {
                    return true;
                }
            }
        }
        false
    }

    /// Moves `p` by `delta`, sliding along walls one axis at a time.
    /// Returns the new position and whether movement was blocked.
    pub fn slide(&self, p: Vec2, delta: Vec2, r: f32, flying: bool) -> (Vec2, bool) {
        let mut out = p;
        let mut blocked = false;
        // Sub-step large moves so fast movers cannot tunnel through a tile.
        let steps = ((delta.abs().max_element() / 0.25).ceil() as i32).max(1);
        let step = delta / steps as f32;
        for _ in 0..steps {
            let nx = vec2(out.x + step.x, out.y);
            if !self.collides(nx, r, flying) {
                out = nx;
            } else if step.x != 0.0 {
                blocked = true;
            }
            let ny = vec2(out.x, out.y + step.y);
            if !self.collides(ny, r, flying) {
                out = ny;
            } else if step.y != 0.0 {
                blocked = true;
            }
        }
        (out, blocked)
    }

    /// The closest point to `p` where a square of half-size `r` fits without
    /// colliding, searched in rings out to `max_dist`. Returns `p` itself if
    /// it is already clear.
    pub fn nearest_open(&self, p: Vec2, r: f32, flying: bool, max_dist: f32) -> Option<Vec2> {
        if !self.collides(p, r, flying) {
            return Some(p);
        }
        const STEP: f32 = 0.05;
        let rings = (max_dist / STEP).ceil() as i32;
        for ring in 1..=rings {
            let d = ring as f32 * STEP;
            // Enough samples that neighbours on the ring are about STEP apart.
            let n = ((std::f32::consts::TAU * d / STEP).ceil() as i32).max(8);
            let mut best: Option<Vec2> = None;
            for i in 0..n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let c = p + vec2(a.cos(), a.sin()) * d;
                if !self.collides(c, r, flying) {
                    // Prefer spots near a tile centre so the result is stable.
                    let score = |v: Vec2| v.distance(tile_center(tile_at(v).0, tile_at(v).1));
                    if best.is_none_or(|b| score(c) < score(b)) {
                        best = Some(c);
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    /// A walkable tile next to `(x, y)`, preferring the side facing the
    /// viewer, used to place the player beside doorways.
    pub fn open_neighbour(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        [(0, 1), (1, 0), (-1, 0), (0, -1)]
            .into_iter()
            .map(|(dx, dy)| (x + dx, y + dy))
            .find(|&(nx, ny)| self.in_bounds(nx, ny) && !self.get(nx, ny).is_solid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Map {
        Map::parse(
            MapKind::Overworld,
            &["TTTTT", "T@.bT", "T.~?T", "TC..T", "TTTTT"],
            &[Treasure::Key],
            &["hello"],
        )
        .unwrap()
    }

    #[test]
    fn parses_tiles_and_metadata() {
        let m = tiny();
        assert_eq!((m.w, m.h), (5, 5));
        assert_eq!(m.start, tile_center(1, 1));
        assert_eq!(m.get(1, 1), Tile::Grass);
        assert_eq!(m.get(3, 1), Tile::Bush);
        assert_eq!(m.chest(1, 3), Some(Treasure::Key));
        assert_eq!(m.sign(3, 2), Some("hello"));
        assert_eq!(m.get(-1, 0), Tile::Tree);
    }

    #[test]
    fn rejects_bad_maps() {
        assert_eq!(
            Map::parse(MapKind::Dungeon, &["#_#", "#_"], &[], &[]).unwrap_err(),
            ParseError::Ragged { row: 1 }
        );
        assert_eq!(
            Map::parse(MapKind::Dungeon, &["#_#"], &[], &[]).unwrap_err(),
            ParseError::NoStart
        );
        assert!(matches!(
            Map::parse(MapKind::Dungeon, &["#@Q"], &[], &[]).unwrap_err(),
            ParseError::UnknownChar { ch: 'Q', .. }
        ));
        assert!(matches!(
            Map::parse(MapKind::Dungeon, &["#@C"], &[], &[]).unwrap_err(),
            ParseError::ChestCount { .. }
        ));
    }

    #[test]
    fn slides_along_walls() {
        let m = tiny();
        // Push diagonally into the top wall: x movement should survive.
        let (p, blocked) = m.slide(vec2(1.5, 1.4), vec2(0.5, -0.5), 0.3, false);
        assert!(blocked);
        assert!(p.x > 1.9);
        assert!(p.y >= 1.3 - 1e-4);
    }

    #[test]
    fn water_blocks_walkers_not_flyers() {
        let m = tiny();
        let over_water = tile_center(2, 2);
        assert!(m.collides(over_water, 0.3, false));
        assert!(!m.collides(over_water, 0.3, true));
    }

    #[test]
    fn fast_moves_do_not_tunnel() {
        let m = Map::parse(MapKind::Dungeon, &["#####", "#@#_#", "#####"], &[], &[]).unwrap();
        let (p, blocked) = m.slide(tile_center(1, 1), vec2(2.0, 0.0), 0.3, false);
        assert!(blocked);
        assert!(p.x < 2.0);
    }

    #[test]
    fn nearest_open_pushes_out_of_walls() {
        let m = tiny();
        // Hugging the bush at (3, 1): too close for the player to stand.
        let p = vec2(2.9, 1.5);
        assert!(m.collides(p, 0.28, false));
        let q = m.nearest_open(p, 0.28, false, 2.0).unwrap();
        assert!(!m.collides(q, 0.28, false));
        assert!(q.distance(p) < 0.5);
        // In the middle of the water tile it still finds dry land.
        let q = m.nearest_open(tile_center(2, 2), 0.28, false, 2.0).unwrap();
        assert!(!m.collides(q, 0.28, false));
        // Already clear: unchanged.
        let c = tile_center(1, 1);
        assert_eq!(m.nearest_open(c, 0.28, false, 2.0), Some(c));
    }

    #[test]
    fn finds_open_neighbour() {
        let m = tiny();
        assert_eq!(m.open_neighbour(1, 1), Some((1, 2)));
    }
}
