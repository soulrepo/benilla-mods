//! `C_NewItems` (`src/item/NewItems.cpp`), UI half: the seats the app found holding a new item
//! (`app/gear.rs`), and the clears it carries out on its next frame.

use std::sync::Mutex;

use mlua::Lua;

/// The `(bag, slot)` pairs holding a new item, as the bag functions number them.
pub static NEW_SEATS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

pub enum NewItemsRequest {
    Remove(i32, i32),
    ClearAll,
}

pub static NEW_REQUESTS: Mutex<Vec<NewItemsRequest>> = Mutex::new(Vec::new());

fn args(lua: &Lua, usage: &str, bag: mlua::Value, slot: mlua::Value) -> mlua::Result<(i32, i32)> {
    let num = |v: &mlua::Value| match v {
        mlua::Value::Integer(i) => Some(*i as f64),
        mlua::Value::Number(n) => Some(*n),
        mlua::Value::String(s) => s.to_str().ok()?.trim().parse().ok(),
        _ => None,
    };
    let _ = lua;
    match (num(&bag), num(&slot)) {
        (Some(b), Some(s)) => Ok((b as i32, s as i32)),
        _ => Err(mlua::Error::RuntimeError(usage.to_string())),
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let ns: mlua::Table = match g.get::<mlua::Value>("C_NewItems")? {
        mlua::Value::Table(t) => t,
        _ => {
            let t = lua.create_table()?;
            g.set("C_NewItems", t.clone())?;
            t
        }
    };
    ns.set(
        "IsNewItem",
        lua.create_function(|lua, (bag, slot): (mlua::Value, mlua::Value)| {
            let (b, s) = args(lua, "Usage: local isNew = C_NewItems.IsNewItem(containerIndex, slotIndex)", bag, slot)?;
            Ok(NEW_SEATS.lock().unwrap().contains(&(b, s)))
        })?,
    )?;
    ns.set(
        "RemoveNewItem",
        lua.create_function(|lua, (bag, slot): (mlua::Value, mlua::Value)| {
            let (b, s) = args(lua, "Usage: C_NewItems.RemoveNewItem(containerIndex, slotIndex)", bag, slot)?;
            NEW_SEATS.lock().unwrap().retain(|&p| p != (b, s));
            NEW_REQUESTS.lock().unwrap().push(NewItemsRequest::Remove(b, s));
            Ok(())
        })?,
    )?;
    ns.set(
        "ClearAll",
        lua.create_function(|_, ()| {
            NEW_SEATS.lock().unwrap().clear();
            NEW_REQUESTS.lock().unwrap().push(NewItemsRequest::ClearAll);
            Ok(())
        })?,
    )?;
    Ok(())
}
