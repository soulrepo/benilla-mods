//! `C_UnitAuras.*` and `CancelUnitBuff`, as upstream's `src/aura/Api.cpp` (v1.23.9) registers
//! them. Each getter asks the app's aura book once ([`AurasNow`]): the book reads the unit's
//! descriptor, its instance IDs and the caster cache (`app/auras.rs`, upstream's `Data.cpp`,
//! `Instance.cpp` and `Source.cpp`), and hands back the resolved auras, which this side only
//! pushes. Filters are parsed here (`Aura::Data::ParseFilter`).

use mlua::{Lua, MultiValue, Table, Value};

use crate::script::Model;

// ── What the book is asked and answers ───────────────────────────────────────────────────────

/// `PLAYER` / `!PLAYER`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CasterMode {
    #[default]
    Any,
    PlayerOnly,
    NotPlayer,
}

/// A two-sided filter dimension: `Any`, only those that have it, only those that don't.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tri {
    #[default]
    Any,
    Only,
    Not,
}

impl Tri {
    pub fn passes(self, has: bool) -> bool {
        match self {
            Tri::Any => true,
            Tri::Only => has,
            Tri::Not => !has,
        }
    }
}

/// `Aura::Data::Match`: a parsed filter's per-aura predicates beyond the range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Match {
    pub caster: CasterMode,
    /// `DISPELLABLE` / `!DISPELLABLE`.
    pub dispel: Tri,
    /// `CROWD_CONTROL` / `!CROWD_CONTROL`.
    pub cc: Tri,
    /// `CANCELABLE` / `NOT_CANCELABLE`.
    pub cancel: Tri,
    /// `RAID`.
    pub raid: bool,
}

/// `Aura::Data::ParsedFilter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParsedFilter {
    pub helpful: bool,
    pub harmful: bool,
    pub m: Match,
}

impl ParsedFilter {
    pub fn names_range(&self) -> bool {
        self.helpful || self.harmful
    }
    /// The one range a single-range getter walks: HARMFUL alone, else HELPFUL.
    pub fn harmful_range(&self) -> bool {
        self.harmful && !self.helpful
    }
    /// The listing reading: neither token accepts both.
    pub fn accepts(&self, harmful: bool) -> bool {
        !self.names_range() || if harmful { self.harmful } else { self.helpful }
    }
}

/// `ParseFilter`: tokens split on `|`, space and tab, each optionally `!`-negated, compared
/// ignoring case, whole tokens only; unknown tokens are ignored.
pub fn parse_filter(filter: Option<&str>) -> ParsedFilter {
    let mut out = ParsedFilter::default();
    let Some(filter) = filter else { return out };
    for raw in filter.split(['|', ' ', '\t']).filter(|t| !t.is_empty()) {
        let (negate, tok) = match raw.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, raw),
        };
        // `tok[64]`: a token is cut at 63 bytes.
        let tok = &tok[..tok.len().min(63)];
        let is = |w: &str| tok.eq_ignore_ascii_case(w);
        let m = &mut out.m;
        if is("HELPFUL") {
            out.helpful = true;
        } else if is("HARMFUL") {
            out.harmful = true;
        } else if is("PLAYER") {
            m.caster = if negate { CasterMode::NotPlayer } else { CasterMode::PlayerOnly };
        } else if is("RAID") {
            m.raid = !negate;
        } else if is("CANCELABLE") {
            m.cancel = if negate { Tri::Not } else { Tri::Only };
        } else if is("NOT_CANCELABLE") {
            m.cancel = if negate { Tri::Only } else { Tri::Not };
        } else if is("DISPELLABLE") {
            m.dispel = if negate { Tri::Not } else { Tri::Only };
        } else if is("CROWD_CONTROL") {
            m.cc = if negate { Tri::Not } else { Tri::Only };
        }
    }
    out
}

/// What one getter asks the book about one unit.
#[derive(Clone, Debug, PartialEq)]
pub enum AuraReq {
    /// The `index`-th (1-based) aura of one range passing `m`: `FindNthSlot`, else the cache
    /// fallback, else (out of range) the group array.
    Nth { harmful: bool, m: Match, index: u32 },
    /// The opaque slot ids of one range passing `m`, each with its spell, in walk order
    /// (`CollectSlots`).
    Slots { harmful: bool, m: Match },
    /// The aura an opaque slot id names (`PushBySlot`).
    BySlot(i64),
    /// The aura with instance ID `id` (`SlotForID`).
    ByInstance(u32),
    /// The first aura with the spell ID, storage order, either range.
    BySpellId(u32),
    /// The first aura whose spell name is `name`, exactly; `harmful` `None` = both ranges.
    ByName { name: String, harmful: Option<bool>, m: Match },
    /// GetUnitAuras / GetUnitAuraInstanceIDs: buffs then debuffs per `filter`, sorted by `rule`,
    /// reversed when `reverse`.
    List { filter: ParsedFilter, rule: u8, reverse: bool },
    /// IsAuraFilteredOutByInstanceID: the answer in [`AurasLive::flag`].
    FilteredOut { id: u32, filter: ParsedFilter },
    /// CancelUnitBuff on the player: the spell of the `index`-th aura and whether it may be
    /// cancelled, in [`AurasLive::cancel`].
    CancelNth { harmful: bool, m: Match, index: u32 },
}

/// The question: `req` about the unit `guid` (0 when the token names nobody).
#[derive(Clone, Debug, PartialEq)]
pub struct AurasNow {
    pub guid: u64,
    pub req: AuraReq,
}

/// One aura as the getters push it (`Aura::Data::PushEnriched`'s resolved values).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AuraOut {
    /// The opaque slot id (`Data::OPAQUE_STRIDE` encoding).
    pub slot_id: i64,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub applications: u32,
    pub spell_id: u32,
    pub dispel_name: Option<String>,
    pub helpful: bool,
    /// Seconds; 0 whenever `expiration` is 0.
    pub duration: f64,
    /// `GetTime()` seconds; 0 = no end or not known.
    pub expiration: f64,
    /// 0 when not known.
    pub caster: u64,
    /// 0 = none.
    pub instance_id: u32,
    pub cast_by_player: bool,
    pub from_player_or_pet: bool,
    pub can_apply: bool,
    pub is_raid: bool,
    pub can_dispel: bool,
    pub stealable: bool,
}

/// The book's answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AurasLive {
    pub auras: Vec<AuraOut>,
    /// FilteredOut's answer.
    pub flag: bool,
    /// CancelNth's `(spellID, cancelable)`.
    pub cancel: Option<(u32, bool)>,
}

impl crate::script::live::LiveQuery for AurasNow {
    type Answer = AurasLive;
}

fn ask(lua: &Lua, guid: u64, req: AuraReq) -> AurasLive {
    crate::script::live::ask(lua, &AurasNow { guid, req }).unwrap_or_default()
}

// ── Arguments ────────────────────────────────────────────────────────────────────────────────

/// `IsString`: a string or a number.
fn arg_str(lua: &Lua, v: Option<&Value>) -> Option<String> {
    crate::script::binding_abi::optional_string(lua, v?)
}

/// `IsNumber`: a number or a string that reads as one.
fn arg_num(lua: &Lua, v: Option<&Value>) -> Option<f64> {
    crate::script::binding_abi::is_number(lua, v?.clone())
}

/// `ArgInt`: 0 for a non-number.
fn arg_int(lua: &Lua, v: Option<&Value>) -> i64 {
    arg_num(lua, v).map_or(0, |n| n as i64)
}

/// The guid a token names, through the engine's resolver (which raises on a malformed token);
/// 0 for nobody.
fn guid_for(lua: &Lua, token: &str) -> mlua::Result<u64> {
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    Ok(crate::script::unit::guid_of(lua, &model, token)?.unwrap_or(0))
}

// ── Pushing ──────────────────────────────────────────────────────────────────────────────────

/// `Unit::Identity::TokenFromGUID`: the first token naming `guid`, in 3.80.2's order with the
/// tokens 1.12 lacks skipped.
pub fn token_from_guid(lua: &Lua, guid: u64) -> Option<String> {
    if guid == 0 {
        return None;
    }
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    let check = |t: &str| model.unit_guids.resolve(t).ok().flatten() == Some(guid);
    for t in ["player", "pet"] {
        if check(t) {
            return Some(t.to_string());
        }
    }
    for (prefix, n) in [("party", 4), ("partypet", 4), ("raid", 40), ("raidpet", 40)] {
        for i in 1..=n {
            let t = format!("{prefix}{i}");
            if check(&t) {
                return Some(t);
            }
        }
    }
    for t in ["target", "focus", "npc", "mouseover", "softenemy", "softfriend", "softinteract"] {
        if check(t) {
            return Some(t.to_string());
        }
    }
    None
}

/// `0x` and the guid's 16 upper-case hex digits.
pub fn guid_string(guid: u64) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(18);
    out.push_str("0x");
    out.extend((0..16).map(|i| char::from(HEX[(guid >> (60 - i * 4)) as usize & 0xF])));
    out
}

/// `BuildTable`: the AuraData table, new or written into `fill` (clearing the optional fields
/// this aura lacks).
fn aura_table(lua: &Lua, a: &AuraOut, fill: Option<Table>) -> mlua::Result<Table> {
    let t = match fill {
        Some(t) => t,
        None => lua.create_table()?,
    };
    let filled = |t: &Table, k: &str| t.set(k, Value::Nil);
    t.set("name", a.name.as_deref().unwrap_or(""))?;
    t.set("icon", a.icon.as_deref().unwrap_or(""))?;
    t.set("applications", a.applications)?;
    t.set("spellId", a.spell_id)?;
    t.set("dispelName", a.dispel_name.as_deref().unwrap_or(""))?;
    t.set("isHelpful", a.helpful)?;
    t.set("isHarmful", !a.helpful)?;
    t.set("duration", a.duration)?;
    t.set("expirationTime", a.expiration)?;
    if a.caster != 0 {
        match token_from_guid(lua, a.caster) {
            Some(tok) => t.set("sourceUnit", tok)?,
            None => filled(&t, "sourceUnit")?,
        }
        t.set("sourceGUID", guid_string(a.caster))?;
    } else {
        filled(&t, "sourceUnit")?;
        filled(&t, "sourceGUID")?;
    }
    if a.instance_id != 0 {
        t.set("auraInstanceID", a.instance_id)?;
    } else {
        filled(&t, "auraInstanceID")?;
    }
    t.set("timeMod", 1)?;
    t.set("isFromPlayerOrPlayerPet", a.from_player_or_pet)?;
    t.set("canApplyAura", a.can_apply)?;
    t.set("isRaid", a.is_raid)?;
    t.set("canActivePlayerDispel", a.can_dispel)?;
    t.set("isStealable", a.stealable)?;
    t.set("isBossAura", false)?;
    t.set("isNameplateOnly", false)?;
    t.set("nameplateShowAll", false)?;
    t.set("nameplateShowPersonal", false)?;
    Ok(t)
}

/// `PushPositional`: Classic Era's 15 `UnitAura` values, then `auraInstanceID`.
fn aura_values(lua: &Lua, a: &AuraOut) -> mlua::Result<MultiValue> {
    let s = |v: &str| -> mlua::Result<Value> { Ok(Value::String(lua.create_string(v)?)) };
    let source = match token_from_guid(lua, a.caster) {
        Some(t) => s(&t)?,
        None => Value::Nil,
    };
    Ok(MultiValue::from_vec(vec![
        s(a.name.as_deref().unwrap_or(""))?,
        s(a.icon.as_deref().unwrap_or(""))?,
        Value::Number(f64::from(a.applications)),
        s(a.dispel_name.as_deref().unwrap_or(""))?,
        Value::Number(a.duration),
        Value::Number(a.expiration),
        source,
        Value::Boolean(a.stealable),
        Value::Boolean(false),
        Value::Number(f64::from(a.spell_id)),
        Value::Boolean(a.can_apply),
        Value::Boolean(false),
        Value::Boolean(a.cast_by_player),
        Value::Boolean(false),
        Value::Number(1.0),
        if a.instance_id != 0 { Value::Number(f64::from(a.instance_id)) } else { Value::Nil },
    ]))
}

/// `BeginOut`: the caller's table at `a[i]`, which a hit is written into and returned (a
/// ClassicAPI extension; a miss leaves it untouched).
fn buf(a: &[Value], i: usize) -> Option<Table> {
    match a.get(i) {
        Some(Value::Table(t)) => Some(t.clone()),
        _ => None,
    }
}

fn one_table(lua: &Lua, live: AurasLive, fill: Option<Table>) -> mlua::Result<Value> {
    match live.auras.first() {
        Some(a) => Ok(Value::Table(aura_table(lua, a, fill)?)),
        None => Ok(Value::Nil),
    }
}

fn one_values(lua: &Lua, live: AurasLive) -> mlua::Result<MultiValue> {
    match live.auras.first() {
        Some(a) => aura_values(lua, a),
        None => Ok(MultiValue::from_vec(vec![Value::Nil])),
    }
}

/// `ClearArrayFrom`: nil out `t[from..]` up to the first hole.
fn clear_from(t: &Table, from: usize) -> mlua::Result<()> {
    let mut k = from;
    while !t.raw_get::<Value>(k)?.is_nil() {
        t.raw_set(k, Value::Nil)?;
        k += 1;
    }
    Ok(())
}

fn nil1() -> MultiValue {
    MultiValue::from_vec(vec![Value::Nil])
}

// ── The bindings ─────────────────────────────────────────────────────────────────────────────

/// `(unit, index, filter)` of the by-index getters: `None` (answer nil) for a non-string unit or
/// an index below 1.
fn index_args(lua: &Lua, a: &[Value]) -> mlua::Result<Option<(u64, u32, ParsedFilter)>> {
    let Some(unit) = arg_str(lua, a.first()) else { return Ok(None) };
    let index = arg_int(lua, a.get(1));
    if index < 1 {
        return Ok(None);
    }
    let pf = parse_filter(arg_str(lua, a.get(2)).as_deref());
    Ok(Some((guid_for(lua, &unit)?, index as u32, pf)))
}

/// `harmful`: `None` reads the filter's range, else the getter's locked one.
fn by_index(lua: &Lua, args: MultiValue, harmful: Option<bool>, positional: bool) -> mlua::Result<MultiValue> {
    let a: Vec<Value> = args.into_iter().collect();
    let Some((guid, index, pf)) = index_args(lua, &a)? else { return Ok(nil1()) };
    let harmful = harmful.unwrap_or(pf.harmful_range());
    let live = ask(lua, guid, AuraReq::Nth { harmful, m: pf.m, index });
    if positional {
        one_values(lua, live)
    } else {
        Ok(MultiValue::from_vec(vec![one_table(lua, live, buf(&a, 3))?]))
    }
}

const LIST_USAGE: &str =
    "Usage: local auras = C_UnitAuras.GetUnitAuras(unit, filter [, maxCount, sortRule, sortDirection])";
const IDS_USAGE: &str = "Usage: local auraInstanceIDs = C_UnitAuras.GetUnitAuraInstanceIDs(unit, filter [, maxCount, sortRule, sortDirection])";

/// `OptEnumArg`: absent or nil is the default; else a number in `0..count`.
fn opt_enum(v: Option<&Value>, count: i64, default: i64) -> Option<i64> {
    match v {
        None | Some(Value::Nil) => Some(default),
        Some(Value::Integer(i)) if (0..count).contains(i) => Some(*i),
        Some(Value::Number(n)) if (0..count).contains(&(*n as i64)) => Some(*n as i64),
        _ => None,
    }
}

/// `CollectListed`: the listed auras, filtered, sorted, reversed and cut.
fn listed(lua: &Lua, a: &[Value], usage: &str) -> mlua::Result<Vec<AuraOut>> {
    let (Some(rule), Some(direction)) = (opt_enum(a.get(3), 7, 0), opt_enum(a.get(4), 2, 0)) else {
        return Err(mlua::Error::runtime(usage));
    };
    let mut out = match arg_str(lua, a.first()) {
        Some(unit) => {
            let guid = guid_for(lua, &unit)?;
            let filter = parse_filter(arg_str(lua, a.get(1)).as_deref());
            if guid == 0 {
                Vec::new()
            } else {
                ask(lua, guid, AuraReq::List { filter, rule: rule as u8, reverse: direction == 1 }).auras
            }
        }
        None => Vec::new(),
    };
    if let Some(max) = arg_num(lua, a.get(2)) {
        out.truncate((max as i64).max(0) as usize);
    }
    Ok(out)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let ns: Table = match lua.globals().get::<Value>("C_UnitAuras")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    ns.set(
        "GetAuraDataByIndex",
        lua.create_function(|lua, args: MultiValue| by_index(lua, args, None, false))?,
    )?;
    // __classicapi_harmful_spells(unit) -> id, ...: the spells of GetAuraDataByIndex(unit, 1..,
    // "HARMFUL"), in its order.
    lua.globals().set(
        "__classicapi_harmful_spells",
        lua.create_function(|lua, unit: String| {
            let req = AuraReq::Slots { harmful: true, m: Match::default() };
            let live = ask(lua, guid_for(lua, &unit)?, req);
            Ok(live.auras.iter().map(|a| Value::Integer(i64::from(a.spell_id))).collect::<MultiValue>())
        })?,
    )?;
    ns.set(
        "GetBuffDataByIndex",
        lua.create_function(|lua, args: MultiValue| by_index(lua, args, Some(false), false))?,
    )?;
    ns.set(
        "GetDebuffDataByIndex",
        lua.create_function(|lua, args: MultiValue| by_index(lua, args, Some(true), false))?,
    )?;
    ns.set("UnitAura", lua.create_function(|lua, args: MultiValue| by_index(lua, args, None, true))?)?;
    ns.set("UnitBuff", lua.create_function(|lua, args: MultiValue| by_index(lua, args, Some(false), true))?)?;
    ns.set("UnitDebuff", lua.create_function(|lua, args: MultiValue| by_index(lua, args, Some(true), true))?)?;

    // GetUnitAuraBySpellID(unit, spellID): the first aura with the id, either range.
    ns.set(
        "GetUnitAuraBySpellID",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let Some(unit) = arg_str(lua, a.first()) else { return Ok(Value::Nil) };
            let id = arg_int(lua, a.get(1));
            if id <= 0 {
                return Ok(Value::Nil);
            }
            let guid = guid_for(lua, &unit)?;
            one_table(lua, ask(lua, guid, AuraReq::BySpellId(id as u32)), buf(&a, 2))
        })?,
    )?;
    ns.set(
        "GetAuraDataBySpellName",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(unit), Some(name)) = (arg_str(lua, a.first()), arg_str(lua, a.get(1))) else {
                return Ok(Value::Nil);
            };
            if name.is_empty() {
                return Ok(Value::Nil);
            }
            let pf = parse_filter(arg_str(lua, a.get(2)).as_deref());
            let harmful = pf.names_range().then(|| pf.harmful_range());
            let guid = guid_for(lua, &unit)?;
            one_table(lua, ask(lua, guid, AuraReq::ByName { name, harmful, m: pf.m }), buf(&a, 3))
        })?,
    )?;
    ns.set(
        "GetPlayerAuraBySpellID",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let id = arg_int(lua, a.first());
            if id <= 0 {
                return Ok(Value::Nil);
            }
            let guid = guid_for(lua, "player")?;
            one_table(lua, ask(lua, guid, AuraReq::BySpellId(id as u32)), buf(&a, 1))
        })?,
    )?;

    // GetAuraSlots(unit [, filter [, maxSlots [, continuationToken [, buf]]]]).
    ns.set(
        "GetAuraSlots",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let max = arg_int(lua, a.get(2));
            let token = arg_int(lua, a.get(3));
            let slots: Vec<i64> = match arg_str(lua, a.first()) {
                Some(unit) => {
                    let guid = guid_for(lua, &unit)?;
                    let pf = parse_filter(arg_str(lua, a.get(1)).as_deref());
                    ask(lua, guid, AuraReq::Slots { harmful: pf.harmful_range(), m: pf.m })
                        .auras
                        .iter()
                        .map(|x| x.slot_id)
                        .collect()
                }
                None => Vec::new(),
            };
            let total = slots.len() as i64;
            let start = if token > 0 { token - 1 } else { 0 }.min(total);
            let mut n = total - start;
            if max > 0 && n > max {
                n = max;
            }
            let more = start + n < total;
            let next = if more { Value::Number((start + n + 1) as f64) } else { Value::Nil };
            let batch = &slots[start as usize..(start + n) as usize];
            if let Some(Value::Table(buf)) = a.get(4) {
                for (i, s) in batch.iter().enumerate() {
                    buf.raw_set(i + 1, *s as f64)?;
                }
                let mut k = batch.len() + 1;
                while !buf.raw_get::<Value>(k)?.is_nil() {
                    buf.raw_set(k, Value::Nil)?;
                    k += 1;
                }
                buf.raw_set("n", n as f64)?;
                return Ok(MultiValue::from_vec(vec![next, Value::Number(n as f64)]));
            }
            let mut out = vec![next];
            out.extend(batch.iter().map(|s| Value::Number(*s as f64)));
            Ok(MultiValue::from_vec(out))
        })?,
    )?;
    ns.set(
        "GetAuraDataBySlot",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(unit), Some(slot)) = (arg_str(lua, a.first()), arg_num(lua, a.get(1))) else {
                return Ok(Value::Nil);
            };
            let guid = guid_for(lua, &unit)?;
            one_table(lua, ask(lua, guid, AuraReq::BySlot(slot as i64)), buf(&a, 2))
        })?,
    )?;
    ns.set(
        "UnitAuraBySlot",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(unit), Some(slot)) = (arg_str(lua, a.first()), arg_num(lua, a.get(1))) else {
                return Ok(nil1());
            };
            let guid = guid_for(lua, &unit)?;
            one_values(lua, ask(lua, guid, AuraReq::BySlot(slot as i64)))
        })?,
    )?;
    // GetAuraDataByAuraInstanceID(unit, auraInstanceID [, buf]).
    ns.set(
        "GetAuraDataByAuraInstanceID",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(unit), Some(id)) = (arg_str(lua, a.first()), arg_num(lua, a.get(1))) else {
                return Ok(Value::Nil);
            };
            let guid = guid_for(lua, &unit)?;
            let live = ask(lua, guid, AuraReq::ByInstance(id as u32));
            let Some(aura) = live.auras.first() else { return Ok(Value::Nil) };
            let fill = match a.get(2) {
                Some(Value::Table(t)) => Some(t.clone()),
                _ => None,
            };
            Ok(Value::Table(aura_table(lua, aura, fill)?))
        })?,
    )?;
    ns.set(
        "GetUnitAuras",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let list = listed(lua, &a, LIST_USAGE)?;
            // `BeginList`: the caller's list at arg 6, each entry that holds a table refilled.
            let t = match buf(&a, 5) {
                Some(t) => t,
                None => lua.create_table()?,
            };
            for (i, aura) in list.iter().enumerate() {
                let fill = match t.raw_get::<Value>(i + 1)? {
                    Value::Table(e) => Some(e),
                    _ => None,
                };
                t.raw_set(i + 1, aura_table(lua, aura, fill)?)?;
            }
            clear_from(&t, list.len() + 1)?;
            Ok(t)
        })?,
    )?;
    ns.set(
        "GetUnitAuraInstanceIDs",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let list = listed(lua, &a, IDS_USAGE)?;
            let t = match buf(&a, 5) {
                Some(t) => t,
                None => lua.create_table()?,
            };
            let mut n = 0;
            for id in list.iter().map(|x| x.instance_id).filter(|id| *id != 0) {
                n += 1;
                t.raw_set(n, f64::from(id))?;
            }
            clear_from(&t, n + 1)?;
            Ok(t)
        })?,
    )?;
    ns.set(
        "IsAuraFilteredOutByInstanceID",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(unit), Some(id)) = (arg_str(lua, a.first()), arg_num(lua, a.get(1))) else {
                return Ok(true);
            };
            let guid = guid_for(lua, &unit)?;
            let filter = parse_filter(arg_str(lua, a.get(2)).as_deref());
            let live = crate::script::live::ask(lua, &AurasNow { guid, req: AuraReq::FilteredOut { id: id as u32, filter } });
            Ok(live.is_none_or(|l| l.flag))
        })?,
    )?;
    // GetAuraDispelTypeColor(dispelName): `DEBUFF_TYPE_<NAME>_COLOR`, else the none colour.
    ns.set(
        "GetAuraDispelTypeColor",
        lua.create_function(|lua, kind: Value| {
            let tag = match arg_str(lua, Some(&kind)).filter(|s| !s.is_empty()) {
                Some(k) => format!("DEBUFF_TYPE_{}_COLOR", k.to_ascii_uppercase()),
                None => "DEBUFF_TYPE_NONE_COLOR".to_string(),
            };
            let g = lua.globals();
            if let Value::Table(t) = g.raw_get::<Value>(tag.as_str())? {
                return Ok(Value::Table(t));
            }
            for tag in [tag.as_str(), "DEBUFF_TYPE_NONE_COLOR"] {
                if let Some(t) = plain_color(lua, tag)? {
                    return Ok(Value::Table(t));
                }
            }
            Ok(Value::Nil)
        })?,
    )?;
    lua.globals().set("C_UnitAuras", ns)?;

    // CancelUnitBuff("unit", index [, "filter"]): the player's own aura, by the getters' index.
    lua.globals().set(
        "CancelUnitBuff",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(unit), Some(index)) = (arg_str(lua, a.first()), arg_num(lua, a.get(1))) else {
                return Err(mlua::Error::runtime("Usage: CancelUnitBuff(\"unit\", index[, \"filter\"])"));
            };
            let me = lua.app_data_ref::<Model>().expect("model app_data").unit_guids.player;
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                model.unit_guids.resolve(&unit).ok().flatten().unwrap_or(0)
            };
            if me == 0 || guid != me {
                return Ok(());
            }
            let pf = parse_filter(arg_str(lua, a.get(2)).as_deref());
            let live = ask(lua, me, AuraReq::CancelNth { harmful: pf.harmful_range(), m: pf.m, index: index as i64 as u32 });
            if let Some((spell, true)) = live.cancel {
                crate::script::aura::cancel_aura(lua, spell)?;
            }
            Ok(())
        })?,
    )?;

    // Enum.UnitAuraSortRule (UnitAuraSortDirection comes with the generated enums).
    let enums: Table = match lua.globals().get::<Value>("Enum")? {
        Value::Table(t) => t,
        _ => {
            let t = lua.create_table()?;
            lua.globals().set("Enum", t.clone())?;
            t
        }
    };
    let rule = lua.create_table()?;
    for (k, v) in [
        ("Unsorted", 0), ("Default", 1), ("BigDefensive", 2), ("Expiration", 3),
        ("ExpirationOnly", 4), ("Name", 5), ("NameOnly", 6),
    ] {
        rule.set(k, v)?;
    }
    enums.set("UnitAuraSortRule", rule)?;
    let dir = lua.create_table()?;
    dir.set("Normal", 0)?;
    dir.set("Reverse", 1)?;
    enums.set("UnitAuraSortDirection", dir)?;
    Ok(())
}

/// The fallback of GetAuraDispelTypeColor before `!!!ClassicAPI/Util/Color.lua` ran: a plain
/// `{r, g, b, a}` from ClassicAPI's colour data.
fn plain_color(lua: &Lua, tag: &str) -> mlua::Result<Option<Table>> {
    let Some((r, g, b, a)) = DISPEL_COLORS.iter().find(|c| c.0 == tag).map(|c| c.1) else {
        return Ok(None);
    };
    let t = lua.create_table()?;
    t.set("r", f64::from(r) / 255.0)?;
    t.set("g", f64::from(g) / 255.0)?;
    t.set("b", f64::from(b) / 255.0)?;
    t.set("a", f64::from(a) / 255.0)?;
    Ok(Some(t))
}

/// `UI::ColorData`'s `DEBUFF_TYPE_*` rows (r, g, b, a), as `capi_data.lua` carries them.
const DISPEL_COLORS: &[(&str, (u8, u8, u8, u8))] = &[
    ("DEBUFF_TYPE_MAGIC_COLOR", (0, 129, 255, 255)),
    ("DEBUFF_TYPE_POISON_COLOR", (123, 199, 0, 255)),
    ("DEBUFF_TYPE_CURSE_COLOR", (159, 6, 228, 255)),
    ("DEBUFF_TYPE_BLEED_COLOR", (184, 0, 15, 255)),
    ("DEBUFF_TYPE_DISEASE_COLOR", (241, 106, 9, 255)),
    ("DEBUFF_TYPE_NONE_COLOR", (204, 0, 0, 255)),
    ("DEBUFF_TYPE_ENRAGE_COLOR", (255, 140, 0, 255)),
];

// ── UNIT_AURA_DELTA ──────────────────────────────────────────────────────────────────────────

/// The registry names of the delta's reused tables (`Delta.cpp`'s `g_infoRef` and the lists').
const DELTA_INFO: &str = "classicapi.aura_delta.info";
const DELTA_LISTS: [(&str, &str); 3] = [
    ("addedAuraInstanceIDs", "classicapi.aura_delta.added"),
    ("updatedAuraInstanceIDs", "classicapi.aura_delta.updated"),
    ("removedAuraInstanceIDs", "classicapi.aura_delta.removed"),
];

/// `Unit::Signal::HasListeners(UNIT_AURA_DELTA)`: whether any frame is registered for it.
pub fn delta_listening(lua: &Lua) -> bool {
    lua.app_data_ref::<Model>()
        .is_some_and(|m| !m.event_to_frames.of("UNIT_AURA_DELTA").is_empty())
}

/// The registry table under `key`, made on first use.
fn reused(lua: &Lua, key: &str) -> mlua::Result<Table> {
    match lua.named_registry_value::<Value>(key)? {
        Value::Table(t) => Ok(t),
        _ => {
            let t = lua.create_table()?;
            lua.set_named_registry_value(key, t.clone())?;
            Ok(t)
        }
    }
}

/// `Delta.cpp`'s `Fire`: `UNIT_AURA_DELTA(unit, updateInfo)` through each token naming the unit,
/// the info table and its lists reused across fires and refilled for each (a handler may have
/// changed them), a list nil when empty and cleared past its new end.
pub fn fire_delta(lua: &Lua, guid: u64, tokens: &[String], full: bool, lists: [&[u32]; 3]) -> mlua::Result<()> {
    // The tokens', then the frames' that registered the event by GUID.
    let by_guid = super::units2::guid_watched(lua, guid);
    for token in tokens.iter().map(Some).chain(by_guid.then_some(None)) {
        let info = reused(lua, DELTA_INFO)?;
        info.raw_set("isFullUpdate", full)?;
        for ((field, key), ids) in DELTA_LISTS.iter().zip(lists) {
            if ids.is_empty() {
                info.raw_set(*field, Value::Nil)?;
                continue;
            }
            let t = reused(lua, key)?;
            for (i, id) in ids.iter().enumerate() {
                t.raw_set(i + 1, f64::from(*id))?;
            }
            let mut i = ids.len() + 1;
            while !matches!(t.raw_get::<Value>(i)?, Value::Nil) {
                t.raw_set(i, Value::Nil)?;
                i += 1;
            }
            info.raw_set(*field, t)?;
        }
        let Some(token) = token else {
            let deliver: mlua::Function = lua.globals().get("__classicapi_guid_fire")?;
            deliver.call::<()>(("UNIT_AURA_DELTA", format!("0x{guid:016X}"), info))?;
            continue;
        };
        crate::script::tick::fire_event_into(
            lua,
            "UNIT_AURA_DELTA",
            vec![crate::script::ScriptValue::Str(token.clone()), crate::script::ScriptValue::Registry(DELTA_INFO)],
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_callers_table_is_refilled_and_a_miss_leaves_it_alone() {
        let s = crate::script::UiScript::new().unwrap();
        s.run(
            "local mine = { name = 'kept' } \
             assert(C_UnitAuras.GetAuraDataByIndex('player', 1, 'HELPFUL', mine) == nil and mine.name == 'kept') \
             assert(C_UnitAuras.GetPlayerAuraBySpellID(1459, mine) == nil and mine.name == 'kept') \
             local list = { {}, {}, 7 } \
             assert(C_UnitAuras.GetUnitAuras('player', 'HELPFUL', nil, nil, nil, list) == list) \
             assert(list[1] == nil and list[3] == nil) \
             local ids = { 4, 5 } \
             assert(C_UnitAuras.GetUnitAuraInstanceIDs('player', 'HARMFUL', nil, nil, nil, ids) == ids and ids[1] == nil)",
        )
        .unwrap();
    }

    #[test]
    fn a_trigger_rule_keeps_the_spell_it_needs() {
        let s = crate::script::UiScript::new().unwrap();
        let ok: bool = s
            .eval("return C_UnitAuras.RegisterAuraDurationModifierByTrigger(6, 5, 6, 8, 0, 'REFRESH', nil, 15332)")
            .unwrap();
        assert!(ok);
        let mods = super::super::aura_rules::DURATION_MODS.lock().unwrap();
        assert!(mods.iter().any(|m| m.trigger_family == 6 && m.gate_spell == 15332));
    }
}
