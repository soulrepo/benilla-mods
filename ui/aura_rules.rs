//! The caster cache's rule tables (upstream v1.23.9 `src/aura/Source.cpp`'s duration modifiers,
//! triggered applications and tick compressions, `src/aura/ComboDuration.cpp`'s combo overrides):
//! filled by the Lua registrars here (`C_UnitAuras.RegisterAuraDurationModifierByTrigger`,
//! `C_UnitAuras.RegisterComboDuration`) and by the app's Turtle modules, read by the app's cache
//! (`app/auras/source.rs`). The tables live on this side because the Lua calls answer from them.

use std::sync::Mutex;

use mlua::{Lua, MultiValue, Table, Value};

/// `ModOp`.
pub const MOD_REFRESH: i32 = 0;
pub const MOD_REDUCE: i32 = 1;
pub const MOD_SET: i32 = 2;
pub const MOD_REMOVE: i32 = 3;

/// `DurationMod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurationMod {
    /// The exact trigger; 0 matches by family and school.
    pub trigger_spell: u32,
    pub trigger_family: u32,
    /// The trigger's school index; below 0 any.
    pub trigger_school: i32,
    pub affected_family: u32,
    pub affected_mask: u64,
    /// 0 any; else the affected aura's SpellIconID.
    pub affected_icon: u32,
    pub op: i32,
    pub value_ms: i32,
    /// Live only while the player knows it; 0 always.
    pub gate_spell: u32,
}

/// `TriggeredApplication`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggeredApplication {
    /// The exact trigger; 0 matches by family and flags.
    pub trigger_spell: u32,
    pub trigger_family: u32,
    pub trigger_mask: u64,
    /// Live only while the player knows it; 0 always.
    pub gate_spell: u32,
    pub affected_family: u32,
    pub affected_mask: u64,
    pub duration_pct: i32,
}

/// `TickCompression`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickCompression {
    pub trigger_family: u32,
    pub trigger_mask: u64,
    pub affected_family: u32,
    pub affected_mask: u64,
    pub pct: i32,
}

/// `ComboDuration`'s `Override`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboOverride {
    pub spell: u32,
    pub base_ms: i32,
    pub max_ms: i32,
}

/// `kMaxMods`, `kTrigAppMax`, `kCompressionMax`, `kMaxOverrides`.
const MAX_MODS: usize = 128;
const MAX_TRIG_APPS: usize = 32;
const MAX_COMPRESSIONS: usize = 4;
const MAX_OVERRIDES: usize = 64;

pub static DURATION_MODS: Mutex<Vec<DurationMod>> = Mutex::new(Vec::new());
pub static TRIGGERED_APPLICATIONS: Mutex<Vec<TriggeredApplication>> = Mutex::new(Vec::new());
pub static TICK_COMPRESSIONS: Mutex<Vec<TickCompression>> = Mutex::new(Vec::new());
pub static COMBO_OVERRIDES: Mutex<Vec<ComboOverride>> = Mutex::new(Vec::new());

/// `RegisterDurationMod`: a trigger named one way or the other, an affected aura with a flag
/// overlap or an icon; an identical rule is replaced.
pub fn register_duration_mod(m: DurationMod) -> bool {
    if (m.trigger_spell == 0 && m.trigger_family == 0)
        || (m.affected_mask == 0 && m.affected_icon == 0)
        || !(MOD_REFRESH..=MOD_REMOVE).contains(&m.op)
    {
        return false;
    }
    let Ok(mut mods) = DURATION_MODS.lock() else { return false };
    if let Some(r) = mods.iter_mut().find(|r| {
        r.trigger_spell == m.trigger_spell
            && r.trigger_family == m.trigger_family
            && r.trigger_school == m.trigger_school
            && r.affected_family == m.affected_family
            && r.affected_mask == m.affected_mask
            && r.affected_icon == m.affected_icon
    }) {
        r.op = m.op;
        r.value_ms = m.value_ms;
        r.gate_spell = m.gate_spell;
        return true;
    }
    if mods.len() >= MAX_MODS {
        return false;
    }
    mods.push(m);
    true
}

/// `AddDurationMod`: the exact-spell form.
pub fn add_duration_mod(trigger: u32, family: u32, mask: u64, icon: u32, op: i32, value_ms: i32) -> bool {
    register_duration_mod(DurationMod {
        trigger_spell: trigger,
        trigger_family: 0,
        trigger_school: -1,
        affected_family: family,
        affected_mask: mask,
        affected_icon: icon,
        op,
        value_ms,
        gate_spell: 0,
    })
}

/// `RegisterTriggeredApplication`.
pub fn register_triggered_application(r: TriggeredApplication) -> bool {
    if (r.trigger_spell == 0 && (r.trigger_family == 0 || r.trigger_mask == 0))
        || r.affected_mask == 0
        || r.duration_pct <= 0
    {
        return false;
    }
    let Ok(mut rules) = TRIGGERED_APPLICATIONS.lock() else { return false };
    if let Some(x) = rules.iter_mut().find(|x| {
        x.trigger_spell == r.trigger_spell
            && x.trigger_family == r.trigger_family
            && x.trigger_mask == r.trigger_mask
            && x.gate_spell == r.gate_spell
            && x.affected_family == r.affected_family
            && x.affected_mask == r.affected_mask
    }) {
        x.duration_pct = r.duration_pct;
        return true;
    }
    if rules.len() >= MAX_TRIG_APPS {
        return false;
    }
    rules.push(r);
    true
}

/// `AddTickCompression`.
pub fn add_tick_compression(c: TickCompression) -> bool {
    if c.trigger_family == 0 || c.trigger_mask == 0 || c.affected_mask == 0 || c.pct <= 0 || c.pct > 100 {
        return false;
    }
    let Ok(mut rules) = TICK_COMPRESSIONS.lock() else { return false };
    if let Some(x) = rules.iter_mut().find(|x| {
        x.trigger_family == c.trigger_family
            && x.trigger_mask == c.trigger_mask
            && x.affected_family == c.affected_family
            && x.affected_mask == c.affected_mask
    }) {
        x.pct = c.pct;
        return true;
    }
    if rules.len() >= MAX_COMPRESSIONS {
        return false;
    }
    rules.push(c);
    true
}

/// `OpFromString`.
fn op_from_string(s: &str) -> Option<i32> {
    match s.to_ascii_lowercase().as_str() {
        "refresh" => Some(MOD_REFRESH),
        "reduce" => Some(MOD_REDUCE),
        "set" => Some(MOD_SET),
        "remove" => Some(MOD_REMOVE),
        _ => None,
    }
}

fn num(lua: &Lua, v: Option<&Value>) -> Option<f64> {
    crate::script::binding_abi::is_number(lua, v?.clone())
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let ns: Table = match lua.globals().get::<Value>("C_UnitAuras")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    // RegisterAuraDurationModifierByTrigger(triggerFamily, triggerSchool, affectedFamily,
    // affectedFamilyFlags, affectedIcon, op[, valueSeconds[, requiredSpellID]]) -> bool
    ns.set(
        "RegisterAuraDurationModifierByTrigger",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let n: Vec<Option<f64>> = (0..5).map(|i| num(lua, a.get(i))).collect();
            let op = a.get(5).and_then(|v| crate::script::binding_abi::optional_string(lua, v));
            if n.iter().any(Option::is_none) || op.is_none() {
                return Err(mlua::Error::runtime(
                    "Usage: C_UnitAuras.RegisterAuraDurationModifierByTrigger(triggerFamily, triggerSchool, \
                     affectedFamily, affectedFamilyFlags, affectedIcon, op[, valueSeconds[, requiredSpellID]])",
                ));
            }
            let n: Vec<f64> = n.into_iter().flatten().collect();
            let value_ms = num(lua, a.get(6)).map_or(0, |v| (v * 1000.0) as i32);
            let gate_spell = num(lua, a.get(7)).map_or(0, |v| v as u32);
            let Some(op) = op.as_deref().and_then(op_from_string) else { return Ok(false) };
            let family = n[0] as u32;
            if family == 0 {
                return Ok(false);
            }
            Ok(register_duration_mod(DurationMod {
                trigger_spell: 0,
                trigger_family: family,
                trigger_school: n[1] as i32,
                affected_family: n[2] as u32,
                affected_mask: n[3] as u64,
                affected_icon: n[4] as u32,
                op,
                value_ms,
                gate_spell,
            }))
        })?,
    )?;
    // RegisterComboDuration(spellID, baseSeconds, maxSeconds) -> bool
    ns.set(
        "RegisterComboDuration",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(spell), Some(base), Some(max)) = (num(lua, a.first()), num(lua, a.get(1)), num(lua, a.get(2)))
            else {
                return Err(mlua::Error::runtime(
                    "Usage: C_UnitAuras.RegisterComboDuration(spellID, baseSeconds, maxSeconds)",
                ));
            };
            let o = ComboOverride { spell: spell as u32, base_ms: (base * 1000.0) as i32, max_ms: (max * 1000.0) as i32 };
            if o.spell == 0 || o.base_ms < 0 || o.max_ms <= 0 {
                return Ok(false);
            }
            let Ok(mut all) = COMBO_OVERRIDES.lock() else { return Ok(false) };
            if let Some(x) = all.iter_mut().find(|x| x.spell == o.spell) {
                *x = o;
                return Ok(true);
            }
            if all.len() >= MAX_OVERRIDES {
                return Ok(false);
            }
            all.push(o);
            Ok(true)
        })?,
    )?;
    lua.globals().set("C_UnitAuras", ns)?;
    Ok(())
}
