//! The combat log file's UI half (docs/API.md "Combat log file"): `combatlog.lua` hands each
//! entry, as a Classic Era log line, to `__classicapi_clog_line` while combat logging is on and
//! `classicCombatLogging` is 1; `__classicapi_clog_start` starts a new file. The app half
//! (`app/combatfile.rs`) writes them.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::Lua;

pub static START: AtomicBool = AtomicBool::new(false);
pub static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "__classicapi_clog_start",
        lua.create_function(|_, ()| {
            START.store(true, Relaxed);
            Ok(())
        })?,
    )?;
    g.set(
        "__classicapi_clog_line",
        lua.create_function(|_, line: String| {
            if let Ok(mut l) = LINES.lock() {
                if l.len() < 100_000 {
                    l.push(line);
                }
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::script::unit::UnitGuids;
    use crate::script::{ScriptValue as V, UiScript, UnitState};

    const ME: &str = "0x000000000000000A";
    const ALLY: &str = "0x000000000000000B";
    const MOB: &str = "0xF13000C5EE000001";
    const NOBODY: &str = "0x0000000000000000";

    fn unit(guid: u64, name: &str, is_player: bool) -> UnitState {
        UnitState {
            exists: true,
            has_object: true,
            is_connected: true,
            guid,
            name: Some(name.to_string()),
            is_player,
            ..Default::default()
        }
    }

    fn vm() -> UiScript {
        let mut s = UiScript::new().expect("a VM");
        s.set_unit_guids(&UnitGuids {
            player: 0xA,
            target: 0xF130_00C5_EE00_0001,
            party: [0xB, 0, 0, 0],
            ..Default::default()
        });
        let mob = UnitState { raid_target: 8, ..unit(0xF130_00C5_EE00_0001, "Mob", false) };
        for (token, state) in [
            ("player", unit(0xA, "Me", true)),
            (ME, unit(0xA, "Me", true)),
            ("party1", unit(0xB, "Ally", true)),
            (ALLY, unit(0xB, "Ally", true)),
            ("target", mob.clone()),
            (MOB, mob),
        ] {
            s.set_unit(token, Some(state));
        }
        s
    }

    fn raw(s: &mut UiScript, sub: &str, src: &str, dst: &str, rest: &[V]) {
        let mut row: Vec<V> = [sub, src, dst].iter().map(|x| V::Str((*x).to_string())).collect();
        row.extend_from_slice(rest);
        s.fire_event("CLASSICAPI_COMBAT_LOG_RAW", row);
    }

    fn spell(id: i64, rest: &[V]) -> Vec<V> {
        let mut out = vec![V::Int(id), V::Str("Frostbolt".into()), V::Int(16)];
        out.extend_from_slice(rest);
        out
    }

    /// What the log answers its listeners, call by call.
    #[test]
    fn the_combat_log_reads_as_written_down() {
        let mut s = vm();
        s.run(
            r#"
            out = {}
            function say(what, ...)
                local parts = { what }
                for i = 1, arg.n do
                    local v = arg[i]
                    parts[i + 1] = type(v) == "number" and string.format("%.14g", v) or tostring(v)
                end
                table.insert(out, table.concat(parts, " "))
            end
            local f = CreateFrame("Frame", "ClogTest")
            f:RegisterEvent("COMBAT_LOG_EVENT_UNFILTERED")
            f:RegisterEvent("COMBAT_LOG_EVENT")
            f:RegisterEvent("PLAYER_SWING")
            f:RegisterEvent("INSTANCE_ENCOUNTER_ENGAGE_UNIT")
            f:SetScript("OnEvent", function()
                say(event, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13,
                    arg14, arg15, arg16, arg17, arg18, arg19, arg20, arg21, arg22, arg23, arg24)
                if event == "COMBAT_LOG_EVENT_UNFILTERED" then
                    say("  current", CombatLogGetCurrentEventInfo())
                    if hook then hook() end
                end
            end)
            "#,
        )
        .expect("the listener");
        s.tick(1.5);
        let hit = [V::Int(120), V::Int(0), V::Int(16), V::Int(10), V::Nil, V::Int(5), V::Bool(true), V::Bool(false)];
        raw(&mut s, "SWING_DAMAGE", ME, MOB, &[V::Int(50), V::Int(0), V::Int(1), V::Nil, V::Nil, V::Nil, V::Bool(false), V::Bool(false), V::Bool(false), V::Bool(true)]);
        raw(&mut s, "SPELL_DAMAGE", ALLY, MOB, &spell(116, &hit));
        raw(&mut s, "SPELL_DAMAGE", MOB, ME, &spell(25304, &hit));
        raw(&mut s, "SPELL_MISSED", MOB, ALLY, &spell(116, &[V::Str("RESIST".into())]));
        raw(&mut s, "SPELL_AURA_APPLIED", "0xF13000FFFF000009", ME, &spell(116, &[V::Str("DEBUFF".into())]));
        raw(&mut s, "SPELL_CAST_FAILED", ME, NOBODY, &spell(116, &[V::Str("Out of range.".into())]));
        raw(&mut s, "SPELL_HEAL", ME, ALLY, &[V::Int(2054), V::Str("Größe".into()), V::Int(2), V::Number(1.5), V::Int(1), V::Int(2), V::Int(3), V::Int(4), V::Int(5), V::Int(6), V::Int(7), V::Int(8), V::Int(9)]);

        s.tick(1.0);
        s.run("CombatLogResetFilter() CombatLogAddFilter('SPELL_DAMAGE, UNIT_DIED', 0x1, nil) CombatLogAddFilter(nil, nil, 0x1)")
            .expect("filters");
        raw(&mut s, "SPELL_DAMAGE", ALLY, MOB, &spell(116, &hit));
        raw(&mut s, "SPELL_DAMAGE", ME, MOB, &spell(116, &hit));
        raw(&mut s, "SPELL_HEAL", ALLY, ME, &spell(2054, &[V::Int(33)]));
        s.run(
            r#"
            say("entries", CombatLogGetNumEntries(), CombatLogGetNumEntries(true))
            say("set", CombatLogSetCurrentEntry(-1)) say("at", CombatLogGetCurrentEntry())
            say("raw at", CombatLogGetCurrentEntry(true)) say("info", CombatLogGetCurrentEventInfo())
            say("step", CombatLogAdvanceEntry(-1)) say("at", CombatLogGetCurrentEntry())
            say("past", CombatLogAdvanceEntry(9)) say("at", CombatLogGetCurrentEntry(true))
            CombatLogResetFilter()
            "#,
        )
        .expect("the entry cursor");

        // A handler that raises an entry of its own, and one that reads the entry after it.
        s.run(
            r#"hook = function()
                hook = nil
                __classicapi_fire("CLASSICAPI_COMBAT_LOG_RAW", "PARTY_KILL", arg4, arg8,
                    nil, nil, nil, nil, nil, nil, nil, nil, nil, nil, nil, nil, nil)
                say("  after nested", CombatLogGetCurrentEventInfo())
            end"#,
        )
        .expect("the hook");
        raw(&mut s, "SPELL_INSTAKILL", MOB, ME, &spell(1, &[]));
        raw(&mut s, "UNIT_DIED", NOBODY, ME, &[]);
        raw(&mut s, "UNIT_DIED", NOBODY, ME, &[]);
        raw(&mut s, "UNIT_DIED", NOBODY, MOB, &[]);
        s.run(
            r#"
            local list = C_DeathRecap.GetRecapEvents()
            for i, e in ipairs(list) do say("recap", i, e.timestamp, e.event, e.sourceName, e.destName, e.spellId,
                e.amount, e.overkill, e.absorbed, e.critical, e.currentHP) end
            "#,
        )
        .expect("the recap");

        // The oldest entry goes with each new one once it is the retention time old.
        s.tick(5.0);
        s.run("CombatLogSetRetentionTime(5)").expect("retention");
        raw(&mut s, "SWING_MISSED", MOB, ME, &[V::Str("DODGE".into())]);
        raw(&mut s, "SWING_MISSED", MOB, ME, &[V::Str("DODGE".into())]);
        s.run("say('kept', CombatLogGetNumEntries(true)) CombatLogClearEntries() say('kept', CombatLogGetNumEntries(true), CombatLogGetCurrentEventInfo())")
            .expect("clear");

        // The file.
        s.keep_calls();
        super::LINES.lock().expect("lines").clear();
        s.run("LoggingCombat(1)").expect("logging");
        raw(&mut s, "SPELL_DAMAGE", ME, MOB, &spell(116, &hit));
        raw(&mut s, "SWING_DAMAGE", MOB, ME, &[V::Int(9)]);
        s.run("LoggingCombat(nil)").expect("logging off");
        raw(&mut s, "SWING_DAMAGE", MOB, ME, &[V::Int(9)]);

        // An encounter with a listed boss the group fights.
        s.run("C_InstanceEncounter.AddBossCreatureID(50670)").expect("a boss");
        raw(&mut s, "SWING_DAMAGE", ME, MOB, &[V::Int(9)]);
        raw(&mut s, "UNIT_DIED", NOBODY, MOB, &[]);

        let mut got: Vec<String> = s.eval("return out").expect("the transcript");
        got.extend(super::LINES.lock().expect("lines").iter().map(|l| format!("file {l}")));
        got.extend(s.errors().iter().map(|e| format!("error {e:?}")));
        let got = got.join("\n") + "\n";
        if std::env::var_os("CLOG_WRITE").is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods/classicapi/ui/lua/combatlog_test.txt");
            std::fs::write(path, &got).expect("the transcript is written");
            return;
        }
        for (n, (a, b)) in got.lines().zip(include_str!("lua/combatlog_test.txt").lines()).enumerate() {
            assert_eq!(a, b, "line {}", n + 1);
        }
        assert_eq!(got, include_str!("lua/combatlog_test.txt"));
    }

    /// Run: `cargo test --release -p benilla-ui --lib -- --ignored --nocapture combat_log_bench`.
    #[test]
    #[ignore = "bench — run explicitly with --release --nocapture"]
    fn combat_log_bench() {
        let mut s = vm();
        for listeners in ["no listener", "one of each"] {
            if listeners != "no listener" {
                s.run(
                    "for _, e in ipairs({ 'COMBAT_LOG_EVENT_UNFILTERED', 'COMBAT_LOG_EVENT' }) do \
                         local f = CreateFrame('Frame') f:RegisterEvent(e) f:SetScript('OnEvent', function() end) \
                     end",
                )
                .expect("listeners");
            }
            let mut best = f64::INFINITY;
            for _ in 0..7 {
                let t = std::time::Instant::now();
                for i in 0..20_000 {
                    let hit = [V::Int(i), V::Int(0), V::Int(16), V::Int(10), V::Nil, V::Int(5), V::Bool(true)];
                    raw(&mut s, "SPELL_DAMAGE", ALLY, MOB, &spell(116, &hit));
                }
                best = best.min(t.elapsed().as_secs_f64() * 1e6 / 20_000.0);
                s.run("CombatLogClearEntries()").expect("cleared");
            }
            println!("[clog] {listeners}: {best:.2} us an entry");
        }
    }
}
