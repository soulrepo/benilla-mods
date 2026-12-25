//! What a texture is drawn as beside its plain quad: a line (`texture/Line.cpp`), masks
//! (`texture/Mask.cpp`), nine slices (`texture/Slice.cpp`), radial progress (`texture/Radial.cpp`)
//! and moved corners (`texture/Transform.cpp`). `lua/shapes.lua` checks the arguments; the core
//! draws them (`script/octo_draw.rs`).

use mlua::{Lua, ObjectLike, Table, Value};

use crate::order::ZTarget;
use crate::script::object::frame_handle_of;
use crate::script::octo_draw::{self, LineEnd, Radial, RegionShape, Slice};
use crate::script::region::region_handle_of;
use crate::script::Model;

/// Change the shape of a texture and draw it again.
fn change(lua: &Lua, t: &Table, f: impl FnOnce(&mut RegionShape)) -> mlua::Result<()> {
    let rh = region_handle_of(lua, t)?;
    let mut model = lua.app_data_mut::<Model>().expect("model app_data");
    let was = model.octo_shapes.get(&rh).cloned().unwrap_or_default();
    let mut now = was.clone();
    f(&mut now);
    if now == was {
        return Ok(());
    }
    for m in &was.masks {
        if !now.masks.contains(m) {
            if let Some(users) = model.octo_mask_users.get_mut(m) {
                users.retain(|u| *u != rh);
            }
        }
    }
    for m in &now.masks {
        let users = model.octo_mask_users.entry(*m).or_default();
        if !users.contains(&rh) {
            users.push(rh);
        }
    }
    if now == RegionShape::default() {
        model.octo_shapes.remove(&rh);
    } else {
        model.octo_shapes.insert(rh, now);
    }
    model.paint_dirty_regions.push(rh);
    Ok(())
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_slice(texture, left, top, right, bottom, tiled) | (texture)
    g.set(
        "__classicapi_slice",
        lua.create_function(
            |lua, (t, l, top, r, b, tiled): (Table, Option<f32>, Option<f32>, Option<f32>, Option<f32>, Option<bool>)| {
                let margins = [l, top, r, b].map(|m| m.unwrap_or(0.0));
                change(lua, &t, |s| {
                    s.slice = l.map(|_| Slice { margins, tiled: tiled.unwrap_or(false) });
                })
            },
        )?,
    )?;
    // __classicapi_radial(texture, percent, start, end, feather, reverse) | (texture)
    g.set(
        "__classicapi_radial",
        lua.create_function(
            |lua, (t, percent, start, end, feather, reverse): (Table, Option<f32>, Option<f32>, Option<f32>, Option<f32>, Option<bool>)| {
                change(lua, &t, |s| {
                    s.radial = percent.map(|percent| Radial {
                        percent,
                        start: start.unwrap_or(0.0),
                        end: end.unwrap_or(0.0),
                        feather: feather.unwrap_or(0.0),
                        reverse: reverse.unwrap_or(false),
                    });
                })
            },
        )?,
    )?;
    // __classicapi_sweep(texture, from, to) | (texture)
    g.set(
        "__classicapi_sweep",
        lua.create_function(|lua, (t, from, to): (Table, Option<f32>, Option<f32>)| {
            change(lua, &t, |s| s.sweep = from.zip(to).map(|(a, b)| [a, b]))
        })?,
    )?;
    // __classicapi_vertex_offsets(texture, { 8 numbers } | nil)
    g.set(
        "__classicapi_vertex_offsets",
        lua.create_function(|lua, (t, o): (Table, Option<Vec<f32>>)| {
            change(lua, &t, |s| {
                s.offsets = o
                    .filter(|o| o.len() == 8 && o.iter().any(|v| *v != 0.0))
                    .map(|o| std::array::from_fn(|i| [o[i * 2], o[i * 2 + 1]]));
            })
        })?,
    )?;
    // __classicapi_make_mask(texture)
    g.set(
        "__classicapi_make_mask",
        lua.create_function(|lua, t: Table| change(lua, &t, |s| s.is_mask = true))?,
    )?;
    // __classicapi_file_mask(texture, path | nil) -> whether the file loads
    g.set(
        "__classicapi_file_mask",
        lua.create_function(|lua, (t, path): (Table, Option<String>)| {
            change(lua, &t, |s| s.file_mask = path)
        })?,
    )?;
    // __classicapi_masks(texture, { mask textures })
    g.set(
        "__classicapi_masks",
        lua.create_function(|lua, (t, masks): (Table, Vec<Table>)| {
            let masks = masks
                .iter()
                .map(|m| region_handle_of(lua, m))
                .collect::<mlua::Result<Vec<_>>>()?;
            change(lua, &t, |s| s.masks = masks)
        })?,
    )?;
    // __classicapi_line(line, thickness)
    g.set(
        "__classicapi_line",
        lua.create_function(|lua, (t, thickness): (Table, f32)| {
            change(lua, &t, |s| s.line.get_or_insert(([None; 2], 4.0)).1 = thickness)
        })?,
    )?;
    // __classicapi_line_end(line, 1 start | 2 end, point | nil, relative | nil (the screen), x, y)
    g.set(
        "__classicapi_line_end",
        lua.create_function(
            |lua, (t, which, point, to, x, y): (Table, usize, Option<String>, Option<Table>, Option<f32>, Option<f32>)| {
                let to = match &to {
                    None => None,
                    Some(o) => Some(match region_handle_of(lua, o) {
                        Ok(rh) => ZTarget::Region(rh),
                        Err(_) => ZTarget::Frame(frame_handle_of(lua, o)?),
                    }),
                };
                let end = point
                    .and_then(|p| crate::script::object::point_from_str(&p))
                    .map(|point| LineEnd { to, point, offset: [x.unwrap_or(0.0), y.unwrap_or(0.0)] });
                change(lua, &t, |s| {
                    s.line.get_or_insert(([None; 2], 4.0)).0[usize::from(which == 2)] = end;
                })
            },
        )?,
    )?;
    // __classicapi_text_gradient(fontString[, true]) → start, length; -1, 0 unset; `true` clears it.
    g.set(
        "__classicapi_text_gradient",
        lua.create_function(|lua, (t, clear): (Table, Option<bool>)| {
            let rh = region_handle_of(lua, &t)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            let Some(d) = model.region_data.get_mut(&rh) else {
                return Ok((-1.0, 0.0));
            };
            let was = d.alpha_gradient;
            if clear == Some(true) && was.is_some() {
                d.alpha_gradient = None;
                model.paint_dirty_regions.push(rh);
            }
            Ok(was.unwrap_or((-1.0, 0.0)))
        })?,
    )?;
    // __classicapi_wrapped_width(fontString) → the widest line it is laid out in.
    g.set(
        "__classicapi_wrapped_width",
        lua.create_function(|lua, t: Table| {
            t.call_method::<Value>("GetStringWidth", ())?; // measures a stale one
            let rh = region_handle_of(lua, &t)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let d = model.region_data.get(&rh);
            Ok(d.filter(|d| d.text.as_deref().is_some_and(|t| !t.is_empty()))
                .and_then(|d| d.measured)
                .map_or(0.0, |m| m.w))
        })?,
    )?;
    // __classicapi_line_template(line, names)
    g.set(
        "__classicapi_line_template",
        lua.create_function(|lua, (t, name): (Table, String)| {
            crate::loader::octo_xml::line_template(lua, &name, &t);
            Ok(())
        })?,
    )?;
    // __classicapi_template(name) -> a virtual element as a table, or nil
    g.set(
        "__classicapi_template",
        lua.create_function(|lua, name: String| crate::loader::octo_xml::template_node(lua, &name))?,
    )?;
    // __classicapi_line_ends(line) -> x1, y1, x2, y2, the line's scale: on the screen, or nothing
    g.set(
        "__classicapi_line_ends",
        lua.create_function(|lua, t: Table| {
            let rh = region_handle_of(lua, &t)?;
            crate::script::object::settle_region(lua, rh);
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(match octo_draw::line_ends(&model, rh) {
                Some([a, b]) => {
                    let s = octo_draw::region_scale(&model, rh);
                    mlua::MultiValue::from_vec(
                        [a[0], a[1], b[0], b[1], s].map(|v| Value::Number(v.into())).to_vec(),
                    )
                }
                None => mlua::MultiValue::new(),
            })
        })?,
    )?;
    Ok(())
}
