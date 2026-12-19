//! Hand-made level layouts.
//!
//! Legend: `.` grass, `,` flowers, `:` path, `~` water, `=` bridge, `T` tree,
//! `b` bush, `o` rock, `%` cliff, `D` dungeon entrance, `?` sign, `C` chest,
//! `_` floor, `#` wall, `t` torch, `^` spikes, `L` locked door, `X` exit.
//! Spawns: `@` player, `N` sage, `s` slime, `v` bat, `k` knight, `B` boss,
//! `h` heart, `$` gem.

use crate::map::{Map, MapKind, Treasure};

pub const OVERWORLD: &[&str] = &[
    "TTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTT",
    "TTT.....,....TTTT......bbbb....TTTTT",
    "TT..........,..TT.....b$..b.....TTTT",
    "TT...@..N......T......bbbb.......TTT",
    "T.......::::.............,........TT",
    "T..?....:..:.....h.................T",
    "T..,....:..:::::::::::.....s.......T",
    "TT......:...........,.:......,.....T",
    "TTT..b..:.....TT......:............T",
    "TT..bbb.:....TTTT.....:......s.....T",
    "T...bCb.:.....TT......:............T",
    "T....b..:.............:.....oo.....T",
    "T~~.....:......s......:....ooo.....T",
    "T~~~~...:.............:............T",
    "T~~~~~~~=~~~~~~~~~~~~~=~~~~~~~~~~~~T",
    "T~~~~~~~=~~~~~~~~~~~~~=~~~~~~~~~~~~T",
    "T...~~..:.............:......v.....T",
    "T.......:.....v.......:............T",
    "TT..,...:::::::::::::::...........TT",
    "TTT.............:..........bbb.....T",
    "TT....oo........:....k.....bCb.....T",
    "T....ooo........:::::::::::::b.....T",
    "T.....%%%%%%%%%%%%%%%%%%%%%.:......T",
    "T.....%%%%%%%%%%%%%%%%%%%%%.:..s...T",
    "T.....%%%%%%%%%%D%%%%%%%%%%.:......T",
    "T.h.............:...........:..?...T",
    "T...k...........:::::::::::::......T",
    "TT.........,......................TT",
    "TTT.....TTTTT.......TTTTTT......TTTT",
    "TTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTTT",
];

pub const OVERWORLD_TREASURE: &[Treasure] = &[Treasure::HeartContainer, Treasure::Gems(20)];

pub const OVERWORLD_SIGNS: &[&str] = &[
    "THORNVALE. The old ruins lie to the south, past the river.",
    "THE SUNKEN RUINS. Turn back, traveler. The brambles have teeth.",
];

pub const DUNGEON: &[&str] = &[
    "##############################",
    "#t______t####t_____________t##",
    "#________####_______________##",
    "#__s__C__####_______________##",
    "#________####______B________##",
    "#_s______####_______________##",
    "#________####_______________##",
    "#t______t####_______________##",
    "####_########t_____________t##",
    "####_###############L#########",
    "####_###############_#########",
    "#t______t###t_______________t#",
    "#________###_______^^^_______#",
    "#__s_____###___v___^^^___v___#",
    "#________###_______^^^_______#",
    "#_________L____^^^^^^^^^_____#",
    "#________###_______^^^__k____#",
    "#________###___v___^^^_______#",
    "#___@____###_______^^^_______#",
    "#________###_C___________C___#",
    "#___X____###t_______________t#",
    "#t______t#####################",
    "##############################",
];

pub const DUNGEON_TREASURE: &[Treasure] = &[Treasure::Key, Treasure::Gems(25), Treasure::Key];

pub fn overworld() -> Map {
    Map::parse(
        MapKind::Overworld,
        OVERWORLD,
        OVERWORLD_TREASURE,
        OVERWORLD_SIGNS,
    )
    .expect("overworld map is valid")
}

pub fn dungeon() -> Map {
    Map::parse(MapKind::Dungeon, DUNGEON, DUNGEON_TREASURE, &[]).expect("dungeon map is valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{SpawnKind, Tile};
    use std::collections::VecDeque;

    /// Tiles reachable on foot from the start, treating bushes and locked
    /// doors as passable (they can be cut or unlocked).
    fn reachable(m: &Map) -> Vec<Vec<bool>> {
        let mut seen = vec![vec![false; m.w as usize]; m.h as usize];
        let (sx, sy) = crate::map::tile_at(m.start);
        let mut q = VecDeque::from([(sx, sy)]);
        seen[sy as usize][sx as usize] = true;
        while let Some((x, y)) = q.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if !m.in_bounds(nx, ny) || seen[ny as usize][nx as usize] {
                    continue;
                }
                let t = m.get(nx, ny);
                if t.is_solid() && t != Tile::Bush && t != Tile::DoorLocked {
                    continue;
                }
                seen[ny as usize][nx as usize] = true;
                q.push_back((nx, ny));
            }
        }
        seen
    }

    fn next_to_reachable(m: &Map, seen: &[Vec<bool>], x: i32, y: i32) -> bool {
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            m.in_bounds(nx, ny) && seen[ny as usize][nx as usize]
        })
    }

    #[test]
    fn maps_parse() {
        let o = overworld();
        let d = dungeon();
        assert!(o.find(Tile::Entrance).is_some());
        assert!(d.find(Tile::Exit).is_some());
        assert_eq!(
            d.spawns
                .iter()
                .filter(|s| s.kind == SpawnKind::Boss)
                .count(),
            1
        );
        assert_eq!(
            o.spawns
                .iter()
                .filter(|s| s.kind == SpawnKind::Sage)
                .count(),
            1
        );
    }

    #[test]
    fn overworld_is_completable() {
        let o = overworld();
        let seen = reachable(&o);
        let (ex, ey) = o.find(Tile::Entrance).unwrap();
        assert!(seen[ey as usize][ex as usize], "entrance unreachable");
        for ((x, y), _) in &o.chests {
            assert!(
                next_to_reachable(&o, &seen, *x, *y),
                "chest {x},{y} unreachable"
            );
        }
        for ((x, y), _) in &o.signs {
            assert!(
                next_to_reachable(&o, &seen, *x, *y),
                "sign {x},{y} unreachable"
            );
        }
    }

    #[test]
    fn dungeon_is_completable() {
        let d = dungeon();
        let seen = reachable(&d);
        let boss = d.spawns.iter().find(|s| s.kind == SpawnKind::Boss).unwrap();
        let (bx, by) = crate::map::tile_at(boss.pos);
        assert!(seen[by as usize][bx as usize], "boss unreachable");
        for ((x, y), _) in &d.chests {
            assert!(
                next_to_reachable(&d, &seen, *x, *y),
                "chest {x},{y} unreachable"
            );
        }
        let keys = d.chests.iter().filter(|(_, t)| *t == Treasure::Key).count();
        let mut doors = 0;
        for y in 0..d.h {
            for x in 0..d.w {
                if d.get(x, y) == Tile::DoorLocked {
                    doors += 1;
                }
            }
        }
        assert_eq!(keys, doors, "every locked door needs a key");
    }
}
