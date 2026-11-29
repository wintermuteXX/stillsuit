//! Room names as coordinates: `W0` is x = -1, `E0` is x = 0; `N0` is y = -1, `S0` is y = 0. So the room east of
//! `W0N0` is `E0N0`, and the room south of `W0N0` is `W0S0`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoomXY {
    pub x: i32,
    pub y: i32,
}

pub fn parse(room: &str) -> Option<RoomXY> {
    if !crate::profile::valid_room_name(room) {
        return None;
    }
    let b = room.as_bytes();
    let ns = room[1..].find(['N', 'S'])? + 1;
    let xn: i32 = room[1..ns].parse().ok()?;
    let yn: i32 = room[ns + 1..].parse().ok()?;
    let x = if b[0] == b'W' { -xn - 1 } else { xn };
    let y = if b[ns] == b'N' { -yn - 1 } else { yn };
    Some(RoomXY { x, y })
}

pub fn name(p: RoomXY) -> String {
    let (we, xn) = if p.x < 0 { ('W', -p.x - 1) } else { ('E', p.x) };
    let (ns, yn) = if p.y < 0 { ('N', -p.y - 1) } else { ('S', p.y) };
    format!("{we}{xn}{ns}{yn}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    North,
    East,
    South,
    West,
}

impl Dir {
    pub fn parse(s: &str) -> Option<Dir> {
        match s {
            "north" | "n" | "up" => Some(Dir::North),
            "east" | "e" | "right" => Some(Dir::East),
            "south" | "s" | "down" => Some(Dir::South),
            "west" | "w" | "left" => Some(Dir::West),
            _ => None,
        }
    }
}

pub fn neighbour(room: &str, dir: Dir) -> Option<String> {
    let mut p = parse(room)?;
    match dir {
        Dir::North => p.y -= 1,
        Dir::South => p.y += 1,
        Dir::East => p.x += 1,
        Dir::West => p.x -= 1,
    }
    Some(name(p))
}

/// Rooms in a square around `center`, row by row from north-west.
pub fn around(center: &str, radius: i32) -> Vec<String> {
    let Some(c) = parse(center) else { return vec![] };
    let mut out = Vec::new();
    for y in c.y - radius..=c.y + radius {
        for x in c.x - radius..=c.x + radius {
            out.push(name(RoomXY { x, y }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for r in ["W0N0", "E0N0", "W0S0", "E0S0", "W7N7", "E12S3", "W59N59"] {
            assert_eq!(name(parse(r).unwrap()), r);
        }
        assert_eq!(parse("W0N0"), Some(RoomXY { x: -1, y: -1 }));
        assert_eq!(parse("E0S0"), Some(RoomXY { x: 0, y: 0 }));
        assert!(parse("X1N1").is_none());
    }

    #[test]
    fn neighbours_cross_the_axes() {
        assert_eq!(neighbour("W0N0", Dir::East).unwrap(), "E0N0");
        assert_eq!(neighbour("W0N0", Dir::South).unwrap(), "W0S0");
        assert_eq!(neighbour("E0S0", Dir::West).unwrap(), "W0S0");
        assert_eq!(neighbour("E0S0", Dir::North).unwrap(), "E0N0");
        assert_eq!(neighbour("W7N7", Dir::North).unwrap(), "W7N8");
        assert_eq!(neighbour("W7N7", Dir::West).unwrap(), "W8N7");
    }

    #[test]
    fn square_around() {
        let r = around("W7N7", 1);
        assert_eq!(r, vec!["W8N8", "W7N8", "W6N8", "W8N7", "W7N7", "W6N7", "W8N6", "W7N6", "W6N6"]);
    }
}
