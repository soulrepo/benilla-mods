//! Profession links, `|Htrade:<spell>:<rank>:<max>:<guid>:<bits>|h` (`tradeskill/Link.cpp`,
//! `tradeskill/Window.cpp`): the player's own link off the open window, and a clicked link, which
//! opens the profession window on the linker's recipes. The host half is the core patch's
//! `ui_tradeskill.rs` and this mod's `app/tradelinks.rs`.

use mlua::{Lua, MultiValue, Value};

use crate::script::{OctoTradeLink, ScriptCall, TradeSkillCall};

/// The player's link for the open window: `false` the TradeSkill one, `true` the Craft one.
pub struct TradeLinkNow(pub bool);

impl crate::script::live::LiveQuery for TradeLinkNow {
    type Answer = Option<String>;
}

/// Whose link the window (`true` the Craft one) shows: the guid and the name, if held.
pub struct TradeLinkedNow(pub bool);

impl crate::script::live::LiveQuery for TradeLinkedNow {
    type Answer = Option<(u64, Option<String>)>;
}

/// A linker's `(race, class)` off the name cache, the player's own fields or a unit in view.
pub struct TradeLinkerNow(pub u64);

impl crate::script::live::LiveQuery for TradeLinkerNow {
    type Answer = Option<(u8, u8)>;
}

/// `strtol` in `radix` at `s`: the value (0 with no digits) and the rest.
fn number(s: &str, radix: u32) -> (i128, &str) {
    let t = s.trim_start();
    let (neg, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = t.find(|c: char| !c.is_digit(radix)).unwrap_or(t.len());
    if end == 0 {
        return (0, s);
    }
    let v = i128::from_str_radix(&t[..end], radix).unwrap_or(0);
    (if neg { -v } else { v }, &t[end..])
}

/// `Link::Open`'s read of what follows `trade:`; a field after a malformed one stays 0, and no
/// spell or no linker reads nothing.
pub fn parse(data: &str) -> Option<OctoTradeLink> {
    let (spell, _) = number(data, 10);
    let spell_id = u32::try_from(spell).ok().filter(|&s| s != 0)?;
    let fields = &data[data.find(':')? + 1..];
    let (rank, rest) = number(fields, 10);
    let (mut max_rank, mut guid) = (0, 0);
    if let Some(rest) = rest.strip_prefix(':') {
        let (m, rest) = number(rest, 10);
        max_rank = m;
        if let Some(rest) = rest.strip_prefix(':') {
            guid = number(rest, 16).0;
        }
    }
    let guid = u64::try_from(guid).ok().filter(|&g| g != 0)?;
    let bits = &fields[fields.rfind(':')? + 1..];
    Some(OctoTradeLink {
        spell_id,
        guid,
        race: 0,
        class: 0,
        rank: rank as i32,
        max_rank: max_rank as i32,
        bits: bits.to_string(),
    })
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    for (name, craft) in [("GetTradeSkillListLink", false), ("GetCraftListLink", true)] {
        g.set(
            name,
            lua.create_function(move |lua, _: MultiValue| {
                match crate::script::live::ask(lua, &TradeLinkNow(craft)).flatten() {
                    Some(link) => Ok(Value::String(lua.create_string(&link)?)),
                    None => Ok(Value::Nil),
                }
            })?,
        )?;
    }
    for (name, craft) in [("IsTradeSkillLinked", false), ("IsCraftLinked", true)] {
        g.set(
            name,
            lua.create_function(move |lua, _: MultiValue| {
                let Some((_, name)) = crate::script::live::ask(lua, &TradeLinkedNow(craft)).flatten()
                else {
                    return Ok((Value::Nil, Value::Nil));
                };
                let name = match name {
                    Some(n) => Value::String(lua.create_string(&n)?),
                    None => Value::Nil,
                };
                Ok((Value::Integer(1), name))
            })?,
        )?;
    }
    // __classicapi_trade_link(data): opens the link in the profession window; the linker's guid
    // string when the client does not hold their race and class yet, so `tradelinks.lua` asks the
    // server and opens it on the answer.
    g.set(
        "__classicapi_trade_link",
        lua.create_function(|lua, data: String| {
            let Some(mut link) = parse(&data) else { return Ok(None) };
            let linker = crate::script::live::ask(lua, &TradeLinkerNow(link.guid)).flatten();
            let Some((race, class)) = linker else {
                return Ok(Some(format!("0x{:016X}", link.guid)));
            };
            (link.race, link.class) = (race, class);
            crate::script::calls::submit(lua, ScriptCall::TradeSkill(TradeSkillCall::OctoLink(link)))?;
            Ok(None)
        })?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_reads_as_the_later_clients_read_it() {
        let l = parse("2018:225:300:1A2B:AB/+c").expect("a link");
        assert_eq!((l.spell_id, l.rank, l.max_rank, l.guid), (2018, 225, 300, 0x1A2B));
        assert_eq!(l.bits, "AB/+c");
        assert_eq!(parse("2018:225:300:0:AB"), None, "no linker");
        assert_eq!(parse("x:225:300:1:AB"), None, "no spell");
        assert_eq!(parse("2018:225"), None, "no guid");
    }
}
