//! UnitXP_SP3's UI half: the board of nearby units the app publishes each frame, and the
//! geometric commands answered off it. `UnitXP` itself, its dispatch over the stock
//! `UnitXP(unit)` and the targeting modes are in `lua/unitxp.lua`.

use std::collections::HashMap;
use std::sync::RwLock;

use mlua::{Lua, MultiValue, Value};

use crate::script::Model;

/// One unit as the app sees it this frame.
#[derive(Clone, Debug, Default)]
pub struct UnitGeo {
    /// WoW world coordinates (x north, y west, z up), yards.
    pub pos: [f32; 3],
    /// Heading in radians, 0 north, counter-clockwise.
    pub facing: f32,
    pub combat_reach: f32,
    pub bounding_radius: f32,
    pub is_player: bool,
    /// Nothing solid between the player's and this unit's chest; `None` when not measured
    /// (too far, or the world is not loaded there).
    pub in_sight: Option<bool>,
    /// Whether this unit and the unit it targets see each other; `None` when not measured (it is
    /// not a creature fighting, or too far).
    pub target_in_sight: Option<bool>,
    /// Radians between the camera's forward and the direction to the unit.
    pub view_angle: f32,
    /// What the unit targets (0 none), whether it is fighting, whether it moved this frame.
    pub target: u64,
    pub in_combat: bool,
    pub moving: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Board {
    pub me: u64,
    pub units: HashMap<u64, UnitGeo>,
    /// The camera's position in WoW coordinates.
    pub camera: [f32; 3],
    /// The camera's unit forward vector in WoW coordinates, for lazy `view_angle` computation.
    pub cam_fwd: Option<[f32; 3]>,
}

/// `inSight` between two units neither of which is the player: whether nothing solid lies between
/// them, measured by the app at the call; `None` when either is not held.
pub struct UnitsInSight(pub u64, pub u64);
impl crate::script::live::LiveQuery for UnitsInSight {
    type Answer = bool;
}

static BOARD: RwLock<Option<Board>> = RwLock::new(None);

/// UnitXP's `FPScap` and `backgroundFPScap`, 0 for none; the app half sleeps the frame to them.
pub static FPS_CAP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static BACKGROUND_FPS_CAP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// `weatherAlwaysClear`'s switches: bit 1 rain, 2 snow, 4 sandstorm cleared; the app half hands
/// them to the core's weather.
pub static WEATHER_CLEAR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The app's per-frame publish.
pub fn set_board(board: Board) {
    if let Ok(mut b) = BOARD.write() {
        *b = Some(board);
    }
}

/// Update the board in place so the app reuses its `HashMap` capacity across frames.
pub fn with_board_mut(f: impl FnOnce(&mut Board)) {
    if let Ok(mut b) = BOARD.write() {
        f(b.get_or_insert_with(Board::default));
    }
}

fn read<T>(f: impl FnOnce(&Board) -> T) -> Option<T> {
    BOARD.read().ok()?.as_ref().map(f)
}

fn word(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => s.to_str().ok().map(|s| s.to_string()),
        _ => None,
    }
}

/// The guid a token names, the player's own included.
fn guid_of(lua: &Lua, token: &str) -> Option<u64> {
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    crate::script::unit::guid_of(lua, &model, token).ok().flatten().filter(|g| *g != 0)
}

fn geo(lua: &Lua, token: &str) -> Option<(u64, UnitGeo)> {
    let guid = guid_of(lua, token)?;
    read(|b| b.units.get(&guid).cloned())?.map(|g| (guid, g))
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d = |i: usize| f64::from(a[i] - b[i]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// Angle in radians between the camera's forward vector and the direction from camera to `pos`
/// (all in WoW coordinates), computed lazily on demand in `__unitxp_units`.
fn view_angle(cam_pos: [f32; 3], cam_fwd: Option<[f32; 3]>, pos: [f32; 3]) -> f32 {
    let Some(fwd) = cam_fwd else {
        return 0.0;
    };
    let dx = pos[0] - cam_pos[0];
    let dy = pos[1] - cam_pos[1];
    let dz = pos[2] - cam_pos[2];
    let len_sq = dx * dx + dy * dy + dz * dz;
    if len_sq == 0.0 {
        return 0.0;
    }
    let inv = len_sq.sqrt().recip();
    ((fwd[0] * dx + fwd[1] * dy + fwd[2] * dz) * inv)
        .clamp(-1.0, 1.0)
        .acos()
}

/// `distanceBetween`'s meters, as the mod defines them.
fn metered(a: &UnitGeo, b: &UnitGeo, meter: &str) -> f64 {
    let d3 = dist(a.pos, b.pos);
    let d2 = dist([a.pos[0], a.pos[1], 0.0], [b.pos[0], b.pos[1], 0.0]);
    let dz = f64::from(a.pos[2] - b.pos[2]);
    let (ra, rb) = (f64::from(a.combat_reach), f64::from(b.combat_reach));
    match meter {
        "meleeAutoAttack" if dz.abs() < 6.0 => {
            (d2 - (ra.max(1.5) + rb.max(1.5) + 4.0 / 3.0).max(5.0)).max(0.0)
        }
        "meleeAutoAttack" | "Gaussian" => d3,
        "AoE" => {
            let reach = if !b.is_player {
                rb
            } else if !a.is_player {
                ra
            } else {
                0.0
            };
            (d3 - reach).max(0.0)
        }
        "chains" => {
            (d3 - f64::from(a.bounding_radius) - f64::from(b.bounding_radius)).max(0.0)
        }
        _ => (d3 - ra - rb).max(0.0),
    }
}

/// The flat angle between `subject`'s forward and the direction to `other`: 0 dead ahead. As the
/// mod does, a creature fighting in place faces its target when the two see each other, whatever
/// its facing field says (the server does not update it mid-fight).
fn rear_angle(subject: &UnitGeo, other: &UnitGeo, board: &Board) -> f32 {
    let (dx, dy) = (other.pos[0] - subject.pos[0], other.pos[1] - subject.pos[1]);
    if dx == 0.0 && dy == 0.0 {
        return 0.0;
    }
    let mut forward = subject.facing;
    if !subject.is_player
        && subject.in_combat
        && !subject.moving
        && subject.target != 0
        && subject.target_in_sight == Some(true)
    {
        if let Some(t) = board.units.get(&subject.target) {
            let (tx, ty) = (t.pos[0] - subject.pos[0], t.pos[1] - subject.pos[1]);
            if tx != 0.0 || ty != 0.0 {
                forward = ty.atan2(tx);
            }
        }
    }
    let to = dy.atan2(dx);
    let mut d = (to - forward).rem_euclid(std::f32::consts::TAU);
    if d > std::f32::consts::PI {
        d = std::f32::consts::TAU - d;
    }
    d
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();

    // __unitxp_distance(u1, u2 [, meter]) -> yards, nil when either is not on the board.
    g.set(
        "__unitxp_distance",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(t1), Some(t2)) = (word(a.first()), word(a.get(1))) else {
                return Ok(None);
            };
            let meter = word(a.get(2)).unwrap_or_default();
            let (Some((g1, a1)), Some((g2, b1))) = (geo(lua, &t1), geo(lua, &t2)) else {
                return Ok(None);
            };
            if g1 == g2 {
                return Ok(Some(0.0));
            }
            Ok(Some(metered(&a1, &b1, &meter)))
        })?,
    )?;

    // __unitxp_behind(u1, u2 [, threshold]) -> u1 is at least `threshold` radians (behindThreshold,
    // a quarter turn by default) off u2's forward; nil when either is not on the board.
    g.set(
        "__unitxp_behind",
        lua.create_function(|lua, (t1, t2, threshold): (String, String, Option<f32>)| {
            let (Some((g1, a)), Some((g2, mut b))) = (geo(lua, &t1), geo(lua, &t2)) else {
                return Ok(None);
            };
            if g1 == g2 {
                return Ok(None);
            }
            if !b.is_player
                && b.in_combat
                && !b.moving
                && b.target != 0
                && b.target_in_sight.is_none()
            {
                b.target_in_sight = crate::script::live::ask(lua, &UnitsInSight(g2, b.target));
            }
            let threshold = threshold.unwrap_or(std::f32::consts::FRAC_PI_2);
            Ok(read(|board| rear_angle(&b, &a, board) >= threshold))
        })?,
    )?;

    // __unitxp_insight(u1, u2) -> no wall between them; nil when either is no unit held. A pair
    // with the player reads the board's sight; any other pair, or one the board did not measure,
    // asks the app at the call.
    g.set(
        "__unitxp_insight",
        lua.create_function(|lua, (t1, t2): (String, String)| {
            let (Some(g1), Some(g2)) = (guid_of(lua, &t1), guid_of(lua, &t2)) else {
                return Ok(None);
            };
            if g1 == g2 {
                return Ok(Some(true));
            }
            let board = read(|b| {
                let other = if g1 == b.me { g2 } else if g2 == b.me { g1 } else { return None };
                b.units.get(&other).and_then(|u| u.in_sight)
            })
            .flatten();
            Ok(board.or_else(|| crate::script::live::ask(lua, &UnitsInSight(g1, g2))))
        })?,
    )?;

    // __unitxp_position(u) -> x, y, z
    g.set(
        "__unitxp_position",
        lua.create_function(|lua, t: String| {
            Ok(match geo(lua, &t) {
                Some((_, u)) => MultiValue::from_vec(
                    u.pos.iter().map(|v| Value::Number(f64::from(*v))).collect(),
                ),
                None => MultiValue::new(),
            })
        })?,
    )?;
    g.set(
        "__unitxp_camera",
        lua.create_function(|_, ()| {
            Ok(match read(|b| b.camera) {
                Some(c) => {
                    MultiValue::from_vec(c.iter().map(|v| Value::Number(f64::from(*v))).collect())
                }
                None => MultiValue::new(),
            })
        })?,
    )?;

    // __unitxp_units() -> { { guid = "0x…", distance, melee, inSight, view, isPlayer } } for every
    // unit on the board but the player, the targeting modes' pool.
    g.set(
        "__unitxp_units",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            let Some((me, camera, cam_fwd, units)) =
                read(|b| (b.me, b.camera, b.cam_fwd, b.units.clone()))
            else {
                return Ok(out);
            };
            let Some(player) = units.get(&me).cloned() else { return Ok(out) };
            let mut i = 0;
            for (guid, u) in &units {
                if *guid == me {
                    continue;
                }
                let center = metered(&player, u, "Gaussian");
                let in_sight = u.in_sight.unwrap_or_else(|| {
                    center <= 60.0
                        && crate::script::live::ask(lua, &UnitsInSight(me, *guid)).unwrap_or(false)
                });
                let t = lua.create_table()?;
                t.set("guid", format!("0x{guid:016X}"))?;
                t.set("distance", metered(&player, u, ""))?;
                t.set("center", center)?;
                t.set("melee", metered(&player, u, "meleeAutoAttack"))?;
                t.set("inSight", in_sight)?;
                t.set("view", view_angle(camera, cam_fwd, u.pos))?;
                t.set("isPlayer", u.is_player)?;
                i += 1;
                out.raw_set(i, t)?;
            }
            Ok(out)
        })?,
    )?;

    // __unitxp_locale() -> the client's locale index (`[0xc0e080]`), UnitXP's gameLocale.
    g.set(
        "__unitxp_locale",
        lua.create_function(|lua, ()| Ok(lua.app_data_ref::<Model>().map_or(0, |m| m.locale) as f64))?,
    )?;
    // __unitxp_fps(foreground, background): the frame caps, 0 for none.
    g.set(
        "__unitxp_fps",
        lua.create_function(|_, (fg, bg): (f64, f64)| {
            use std::sync::atomic::Ordering::Relaxed;
            FPS_CAP.store(fg.max(0.0) as u32, Relaxed);
            BACKGROUND_FPS_CAP.store(bg.max(0.0) as u32, Relaxed);
            Ok(())
        })?,
    )?;

    // __unitxp_weather(bits): the cleared weather kinds.
    g.set(
        "__unitxp_weather",
        lua.create_function(|_, bits: u8| {
            WEATHER_CLEAR.store(bits, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        })?,
    )?;

    lua.load(include_str!("lua/unitxp.lua")).set_name("@UnitXP_SP3\\unitxp.lua").exec()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A creature fighting in place faces its target only when the two see each other
    /// (inSight.cpp's `UnitXP_behind`); otherwise its facing field stands.
    #[test]
    fn a_fighting_creature_faces_its_target_only_in_sight() {
        const MOB: u64 = 0xF130_0000_0000_0001;
        const TANK: u64 = 0x2;
        let mut board = Board::default();
        // The mob faces north (+x); its target stands south of it, I stand north of it.
        let tank = UnitGeo { pos: [-3.0, 0.0, 0.0], is_player: true, ..Default::default() };
        let me = UnitGeo { pos: [3.0, 0.0, 0.0], is_player: true, ..Default::default() };
        board.units.insert(TANK, tank);
        let mut mob = UnitGeo { in_combat: true, target: TANK, ..Default::default() };
        mob.target_in_sight = Some(true);
        let behind = |mob: &UnitGeo| rear_angle(mob, &me, &board) >= std::f32::consts::FRAC_PI_2;
        assert!(behind(&mob), "facing the tank, I am at its back");
        mob.target_in_sight = Some(false);
        assert!(!behind(&mob), "not seeing the tank, its facing field stands: I am before it");
        mob.target_in_sight = None;
        assert!(!behind(&mob), "not measured: the facing field");
    }
}
