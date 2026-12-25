//! The later clients' widget state the core acts on: StatusBar fill modes, clipping and fading
//! frames, clamp insets, the click and motion halves of the mouse, position animations, tiled
//! textures and the edit box caret. The Lua halves (`ref_widgets_flags.lua`, `ref_animation.lua`,
//! `capi_natives.lua`) check the arguments and keep what the getters answer.

use mlua::{Lua, Table, Value};

use crate::layout::Point;
use crate::order::ZTarget;
use crate::script::object::frame_handle_of;
use crate::script::octo_draw::AnimOp;
use crate::script::region::region_handle_of;
use crate::script::{statusbar, Model};
use crate::widget::{FrameHandle, KindState};

fn model_mut(lua: &Lua) -> mlua::AppDataRefMut<'_, Model> {
    lua.app_data_mut::<Model>().expect("model app_data")
}

/// Every region at or below `target` draws again.
fn repaint(model: &mut Model, target: ZTarget) {
    match target {
        ZTarget::Region(rh) => model.paint_dirty_regions.push(rh),
        ZTarget::Frame(h) => {
            let mut stack = vec![h];
            let mut regions = Vec::new();
            while let Some(h) = stack.pop() {
                let Some(f) = model.arena.frame(h) else { continue };
                regions.extend(f.regions.iter().copied());
                stack.extend(f.children.iter().copied());
            }
            model.paint_dirty_regions.extend(regions);
        }
    }
}

/// `ops` as `ref_animation.lua` writes them, flat: 1, x, y; 2, point, x, y, scale x, scale y;
/// 3, point, x, y, radians; 4 and 5 are 1 and 2 along a line. Parses into a stack buffer for the common `<= 8` ops case, avoiding
/// heap allocation when the pose is unchanged.
fn read_ops_into(flat: &[f32], stack: &mut [AnimOp; 8], spill: &mut Vec<AnimOp>) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let point = |v: f32| Point::from_id(v as u8).unwrap_or(Point::Center);
    let mut len = 0usize;
    let mut spilled = false;
    let mut at = flat;
    loop {
        let op = match *at {
            [k, x, y, ref rest @ ..] if k == 1.0 => {
                at = rest;
                AnimOp::Move(x, y)
            }
            [k, p, x, y, sx, sy, ref rest @ ..] if k == 2.0 => {
                at = rest;
                AnimOp::Scale(point(p), [x, y], [sx, sy])
            }
            [k, p, x, y, radians, ref rest @ ..] if k == 3.0 => {
                at = rest;
                AnimOp::Turn(point(p), [x, y], radians)
            }
            [k, x, y, ref rest @ ..] if k == 4.0 => {
                at = rest;
                AnimOp::LineMove(x, y)
            }
            [k, p, x, y, sx, sy, ref rest @ ..] if k == 5.0 => {
                at = rest;
                AnimOp::LineScale(point(p), [x, y], [sx, sy])
            }
            _ => return len,
        };
        if !spilled && len < stack.len() {
            stack[len] = op;
        } else {
            if !spilled {
                spilled = true;
                spill.extend_from_slice(&stack[..len]);
            }
            spill.push(op);
        }
        len += 1;
    }
}

/// Evaluate `IsMouseOver([top, bottom, left, right])` directly against a settled `Model`.
fn is_mouse_over_settled(
    model: &Model,
    id: u32,
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
) -> bool {
    let units = model.layout_units();
    let (rect, layout_s, eff_s) = if let Some(&h) = model.id_to_frame.get(&id) {
        let Some(r) = model.frame_rects.get(&h) else {
            return false;
        };
        (
            r,
            crate::script::object::layout_scale(model, h),
            crate::script::object::eff_scale(model, h),
        )
    } else if let Some(&rh) = model.id_to_region.get(&id) {
        let Some(r) = model.region_rects.get(&rh) else {
            return false;
        };
        let owner = model.arena.region(rh).map(|rg| rg.owner);
        let ls = owner.map_or(1.0, |h| crate::script::object::layout_scale(model, h));
        let es = owner.map_or(1.0, |h| crate::script::object::eff_scale(model, h));
        (r, ls, es)
    } else {
        return false;
    };
    let l = units.edge(rect.left, layout_s);
    let r = units.edge(rect.right, layout_s);
    let t = units.edge(rect.top, layout_s);
    let b = units.edge(rect.bottom, layout_s);
    let (cx, cy) = model.layout_space().cursor(model.cursor_pos.0, model.cursor_pos.1);
    let s = f64::from(eff_s);
    let (x, y) = (cx / s, cy / s);
    x > l + left && x < r + right && y > b + bottom && y < t + top
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    // With ClassicAPI on, every bar's fill moves its texture (statusbar/Fill.cpp).
    model_mut(lua).octo_bar_fill.get_or_insert_with(Default::default);
    let g = lua.globals();
    // __classicapi_string_height(fs) (fontstring/Metrics.cpp GetStringHeight): the text's laid-out
    // height, wrapped in its width, lines of the font's height with the spacing between; 0 for no
    // text or before the host measures it. The same measure GetStringWidth reads.
    g.set(
        "__classicapi_string_height",
        lua.create_function(|lua, this: Table| {
            let rh = region_handle_of(lua, &this)?;
            crate::script::measure::ensure_measured(lua, rh);
            let model = lua.app_data_ref::<Model>().expect("model");
            let Some(d) = model.region_data.get(&rh) else { return Ok(0.0) };
            if d.text.as_deref().is_none_or(str::is_empty) {
                return Ok(0.0);
            }
            let scale = (model.arena.region(rh))
                .and_then(|r| model.arena.frame(r.owner))
                .map_or(1.0, |f| f.effective_scale);
            let units = model.layout_units();
            let h = d.measured.filter(|m| m.key == d.measure_key(scale, units)).map_or(0.0, |m| m.h);
            Ok(units.load(units.store(h)))
        })?,
    )?;
    // __classicapi_tooltip_anchor(tip, name, x, y) (tooltip/Layout.cpp SetAnchorType): re-anchor
    // a tooltip that has an owner, an unknown name meaning ANCHOR_LEFT as SetOwner reads it.
    g.set(
        "__classicapi_tooltip_anchor",
        lua.create_function(|lua, (tip, name, x, y): (Table, String, Option<f64>, Option<f64>)| {
            use crate::widget::TooltipAnchor as A;
            let h = frame_handle_of(lua, &tip)?;
            let anchor = match name.to_ascii_uppercase().as_str() {
                "ANCHOR_RIGHT" => A::Right,
                "ANCHOR_BOTTOMLEFT" => A::BottomLeft,
                "ANCHOR_BOTTOMRIGHT" => A::BottomRight,
                "ANCHOR_TOPLEFT" => A::TopLeft,
                "ANCHOR_TOPRIGHT" => A::TopRight,
                "ANCHOR_CURSOR" => A::Cursor,
                "ANCHOR_NONE" => A::None,
                "ANCHOR_PRESERVE" => A::Preserve,
                "ANCHOR_TOP" => A::Top,
                "ANCHOR_BOTTOM" => A::Bottom,
                _ => A::Left,
            };
            crate::script::tooltip::reanchor(lua, h, anchor, x.unwrap_or(0.0) as f32, y.unwrap_or(0.0) as f32);
            Ok(())
        })?,
    )?;
    // __classicapi_bar_mode(bar, "reverse"|"rotates"|"style", value)
    g.set(
        "__classicapi_bar_mode",
        lua.create_function(|lua, (bar, mode, value): (Table, String, u8)| {
            let h = frame_handle_of(lua, &bar)?;
            let mut model = model_mut(lua);
            let mut changed = false;
            statusbar::octo_set_mode(&mut model, h, |m| match mode.as_str() {
                "reverse" => {
                    let v = value != 0;
                    if m.reverse != v {
                        m.reverse = v;
                        changed = true;
                    }
                }
                "rotates" => {
                    let v = value != 0;
                    if m.rotates != v {
                        m.rotates = v;
                        changed = true;
                    }
                }
                _ => {
                    if m.style != value {
                        m.style = value;
                        changed = true;
                    }
                }
            });
            if changed {
                model.paint_full_dirty = true;
            }
            Ok(())
        })?,
    )?;
    // __classicapi_clips_children(frame, on) (frame/ClipChildren.cpp): also the mouse's clip.
    g.set(
        "__classicapi_clips_children",
        lua.create_function(|lua, (frame, on): (Table, bool)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = model_mut(lua);
            let changed = if on {
                model.octo_clip_children.insert(h)
            } else {
                model.octo_clip_children.remove(&h)
            };
            if changed {
                model.hover_cache = None;
                model.paint_full_dirty = true;
            }
            Ok(())
        })?,
    )?;
    // __classicapi_alpha_gradient(frame [, left, top, right, bottom]): no lengths clear it.
    g.set(
        "__classicapi_alpha_gradient",
        lua.create_function(
            |lua, (frame, l, t, r, b): (Table, Option<f32>, Option<f32>, Option<f32>, Option<f32>)| {
                let h = frame_handle_of(lua, &frame)?;
                let mut model = model_mut(lua);
                let changed = match (l, t, r, b) {
                    (Some(l), Some(t), Some(r), Some(b)) => {
                        let next = [l, t, r, b];
                        model.octo_alpha_gradients.insert(h, next) != Some(next)
                    }
                    _ => model.octo_alpha_gradients.remove(&h).is_some(),
                };
                if changed {
                    model.paint_full_dirty = true;
                }
                Ok(())
            },
        )?,
    )?;
    // __classicapi_clamp_insets(frame, left, right, top, bottom) (frame/ClampRectInsets.cpp)
    g.set(
        "__classicapi_clamp_insets",
        lua.create_function(|lua, (frame, l, r, t, b): (Table, f32, f32, f32, f32)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = model_mut(lua);
            let input = model.layout_inputs.entry(h).or_default();
            let insets = [l, r, t, b];
            let changed = input.clamp_insets != insets;
            input.clamp_insets = insets;
            model.invalidate_frame(h, changed);
            Ok(())
        })?,
    )?;
    // __classicapi_mouse_halves(frame) -> takes clicks, takes motion: the mouse bit and its halves.
    g.set(
        "__classicapi_mouse_halves",
        lua.create_function(|lua, frame: Table| {
            let h = frame_handle_of(lua, &frame)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let bit = model.arena.is_mouse_enabled(h);
            Ok((
                bit && !model.octo_click_off.contains(&h),
                bit && !model.octo_motion_off.contains(&h),
            ))
        })?,
    )?;
    // __classicapi_set_mouse_halves(frame, click, motion): SetHalves past the mouse bit, which Lua
    // has set. A frame that loses its clicks leaves the press it holds.
    g.set(
        "__classicapi_set_mouse_halves",
        lua.create_function(|lua, (frame, click, motion): (Table, bool, bool)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = model_mut(lua);
            let set = |s: &mut std::collections::HashSet<FrameHandle>, off: bool| {
                if off {
                    s.insert(h)
                } else {
                    s.remove(&h)
                }
            };
            let bit = click || motion;
            let lost_click = set(&mut model.octo_click_off, bit && !click) && bit && !click;
            set(&mut model.octo_motion_off, bit && !motion);
            if lost_click {
                if model.mouse_capture == Some(h) {
                    model.mouse_capture = None;
                }
                for pressed in model.mouse_down_on.values_mut() {
                    if *pressed == Some(h) {
                        *pressed = None;
                    }
                }
            }
            model.hover_cache = None;
            Ok(())
        })?,
    )?;
    // __classicapi_pass_buttons(frame, names): the buttons it lets through; none clears the list.
    g.set(
        "__classicapi_pass_buttons",
        lua.create_function(|lua, (frame, names): (Table, Vec<String>)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = model_mut(lua);
            if names.is_empty() {
                model.octo_pass_buttons.remove(&h);
            } else {
                model.octo_pass_buttons.insert(h, names);
            }
            Ok(())
        })?,
    )?;
    // __classicapi_anim_pose(object, ops): what the playing position animations do to its draw.
    g.set(
        "__classicapi_anim_pose",
        lua.create_app_function_mut::<Model, _>("__classicapi_anim_pose", |model, vm, nargs| {
            let id = match Lua::receiver_of(vm, nargs) {
                mlua::Receiver::Object(p) => p as u32,
                _ => return Ok(0),
            };
            let target = if let Some(&h) = model.id_to_frame.get(&id) {
                ZTarget::Frame(h)
            } else if let Some(&rh) = model.id_to_region.get(&id) {
                ZTarget::Region(rh)
            } else {
                return Ok(0);
            };
            let mut flat = [0.0f32; 32];
            let mut flat_vec = Vec::new();
            let slice: &[f32] = if nargs >= 2 {
                if let Some(tid) = vm.arg(nargs, 1).as_table() {
                    let tbl = vm.heap.table(tid);
                    let mut n = 0usize;
                    let mut spill = false;
                    loop {
                        let v = tbl.get_int((n + 1) as i32);
                        let Some(f) = v.as_num() else { break };
                        let f = f as f32;
                        if !spill && n < flat.len() {
                            flat[n] = f;
                        } else {
                            if !spill {
                                spill = true;
                                flat_vec.extend_from_slice(&flat[..n]);
                            }
                            flat_vec.push(f);
                        }
                        n += 1;
                    }
                    if spill { &flat_vec } else { &flat[..n] }
                } else {
                    &[]
                }
            } else {
                &[]
            };
            let mut ops_stack = [AnimOp::Move(0.0, 0.0); 8];
            let mut ops_spill = Vec::new();
            let ops_len = read_ops_into(slice, &mut ops_stack, &mut ops_spill);
            let ops_slice: &[AnimOp] = if ops_spill.is_empty() {
                &ops_stack[..ops_len]
            } else {
                &ops_spill
            };
            if model.octo_anim_poses.get(&target).map_or(&[][..], |v| v) == ops_slice {
                return Ok(0);
            }
            if ops_slice.is_empty() {
                model.octo_anim_poses.remove(&target);
            } else if ops_spill.is_empty() {
                model.octo_anim_poses.insert(target, ops_slice.to_vec());
            } else {
                model.octo_anim_poses.insert(target, ops_spill);
            }
            repaint(model, target);
            Ok(0)
        })?,
    )?;
    // __classicapi_is_mouse_over(self [, top, bottom, left, right]) -> bool: single raw C-call
    // replacing 6 separate Lua->Rust calls (`GetLeft/Right/Top/Bottom`, `GetCursorPosition`,
    // `GetEffectiveScale`) on every hover check.
    g.set(
        "__classicapi_is_mouse_over",
        lua.create_fast_fallback::<Model, _, _>(
            "__classicapi_is_mouse_over",
            |model, vm, nargs| {
                let id = match Lua::receiver_of(vm, nargs) {
                    mlua::Receiver::Object(p) => p as u32,
                    _ => {
                        vm.push(mlua::benilla_lua::Value::Bool(false));
                        return Ok(Some(1));
                    }
                };
                if model.node_pending(id) {
                    return Ok(None);
                }
                crate::script::UiScript::resolve_for_read(model, id);
                let args = vm.args(nargs);
                let num = |i: usize| args.get(i).and_then(|&v| v.as_num().or_else(|| vm.tonumber(v))).unwrap_or(0.0);
                let hit = is_mouse_over_settled(model, id, num(1), num(2), num(3), num(4));
                vm.push(mlua::benilla_lua::Value::Bool(hit));
                Ok(Some(1))
            },
            |lua, args| {
                let mut it = args.into_iter();
                let Some(Value::Table(this)) = it.next() else {
                    return Ok(mlua::MultiValue::from_vec(vec![Value::Boolean(false)]));
                };
                let Ok(id) = crate::script::object::decode_id(&this) else {
                    return Ok(mlua::MultiValue::from_vec(vec![Value::Boolean(false)]));
                };
                let (frame, region) = {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    (
                        model.id_to_frame.get(&id).copied(),
                        model.id_to_region.get(&id).copied(),
                    )
                };
                if let Some(h) = frame {
                    crate::script::object::settle_frame(lua, h);
                } else if let Some(rh) = region {
                    crate::script::object::settle_region(lua, rh);
                } else {
                    return Ok(mlua::MultiValue::from_vec(vec![Value::Boolean(false)]));
                }
                let next_num = |v: Option<Value>| {
                    v.and_then(|v| lua.coerce_number(v).ok().flatten())
                        .unwrap_or(0.0)
                };
                let top = next_num(it.next());
                let bottom = next_num(it.next());
                let left = next_num(it.next());
                let right = next_num(it.next());
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let hit = is_mouse_over_settled(&model, id, top, bottom, left, right);
                Ok(mlua::MultiValue::from_vec(vec![Value::Boolean(hit)]))
            },
        )?,
    )?;
    // __classicapi_tile(texture, x, y) (texture/Tile.cpp): ExtractedQuad::tile.
    g.set(
        "__classicapi_tile",
        lua.create_function(|lua, (tex, x, y): (Table, f32, f32)| {
            let rh = region_handle_of(lua, &tex)?;
            let mut model = model_mut(lua);
            let changed = if x == 0.0 && y == 0.0 {
                model.octo_tiles.remove(&rh).is_some()
            } else {
                model.octo_tiles.insert(rh, [x, y]) != Some([x, y])
            };
            if changed {
                repaint(&mut model, ZTarget::Region(rh));
            }
            Ok(())
        })?,
    )?;
    // __classicapi_show_display(pane, displayID) (model/DisplayInfo.cpp): the creature display on a
    // character pane, as the pet stable puts one there.
    g.set(
        "__classicapi_show_display",
        lua.create_function(|lua, (pane, display): (Table, u32)| {
            let h = frame_handle_of(lua, &pane)?;
            model_mut(lua).set_pane_display(h, display);
            Ok(())
        })?,
    )?;
    // __classicapi_turn(region, angle, cx, cy) (texture/Transform.cpp): a texture's or a string's
    // rotation about its pivot; an angle of 0 about the middle is none.
    g.set(
        "__classicapi_turn",
        lua.create_function(|lua, (region, angle, cx, cy): (Table, f32, f32, f32)| {
            let rh = region_handle_of(lua, &region)?;
            let mut model = model_mut(lua);
            let changed = if angle == 0.0 {
                model.octo_turns.remove(&rh).is_some()
            } else {
                model.octo_turns.insert(rh, [angle, cx, cy]) != Some([angle, cx, cy])
            };
            if changed {
                repaint(&mut model, ZTarget::Region(rh));
            }
            Ok(())
        })?,
    )?;
    // __classicapi_atlas(texture, left, right, top, bottom) (texture/Atlas.cpp): the part of the
    // file it shows now that its atlas is, for the fill of a bar texture.
    g.set(
        "__classicapi_atlas",
        lua.create_function(|lua, (tex, l, r, t, b): (Table, f32, f32, f32, f32)| {
            let rh = region_handle_of(lua, &tex)?;
            let mut model = model_mut(lua);
            let file = model
                .region_data
                .get(&rh)
                .and_then(|d| d.tex.path().clone());
            match file {
                Some(file) => drop(model.octo_atlas_parts.insert(rh, ([l, r, t, b], file))),
                None => drop(model.octo_atlas_parts.remove(&rh)),
            }
            Ok(())
        })?,
    )?;
    // __classicapi_max_lines(string, count): the engine's own line cap, which 1.12 only reads from
    // XML; 0 is none.
    g.set(
        "__classicapi_max_lines",
        lua.create_function(|lua, (string, count): (Table, u32)| {
            crate::script::region::apply_wrap_attrs(lua, &string, None, Some(count))
        })?,
    )?;
    // __classicapi_caret(box [, byte]) -> byte offset, characters before it (editbox/Methods.cpp).
    // A byte offset moves the caret there and drops the selection.
    g.set(
        "__classicapi_caret",
        lua.create_function(|lua, (frame, to): (Table, Option<f64>)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = model_mut(lua);
            let Some(KindState::EditBox(eb)) = model.arena.frame_mut(h).map(|f| &mut f.kind_state)
            else {
                return Ok((Value::Nil, Value::Nil));
            };
            if let Some(to) = to {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                eb.move_caret_to(to.max(0.0) as usize, false);
                eb.dirty |= crate::widget::EditBoxState::DIRTY_CURSOR;
            }
            #[allow(clippy::cast_precision_loss)]
            let num = |n: usize| Value::Number(n as f64);
            let at = eb.cursor.min(eb.text.len());
            Ok((num(at), num(eb.text[..at].chars().count())))
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every op of a flat list, in order.
    fn read_ops(flat: &[f32]) -> Vec<AnimOp> {
        let mut stack = [AnimOp::Move(0.0, 0.0); 8];
        let mut spill = Vec::new();
        let len = read_ops_into(flat, &mut stack, &mut spill);
        if spill.is_empty() { stack[..len].to_vec() } else { spill }
    }

    #[test]
    fn ops_read_back_in_order() {
        let ops = read_ops(&[1.0, 2.0, 3.0, 2.0, 7.0, 0.0, 0.0, 1.5, 1.5, 3.0, 4.0, 1.0, 0.0, 0.5]);
        assert_eq!(
            ops,
            [
                AnimOp::Move(2.0, 3.0),
                AnimOp::Scale(Point::Bottom, [0.0; 2], [1.5, 1.5]),
                AnimOp::Turn(Point::Center, [1.0, 0.0], 0.5),
            ]
        );
        assert!(read_ops(&[]).is_empty());
    }

    use crate::script::{PointerTarget, QuadContent, UiScript};

    fn vm(lua: &str) -> UiScript {
        let mut s = UiScript::new().unwrap();
        s.set_screen_size(1024.0, 768.0);
        s.run(lua).unwrap();
        s.tick(0.0);
        s.resolve();
        s
    }

    /// The drawn quad of the texture with file `path`, rounded: left, right, bottom, top.
    fn quad(s: &mut UiScript, path: &str) -> crate::script::ExtractedQuad {
        s.resolve();
        s.extract()
            .into_iter()
            .find(|q| matches!(&q.content, QuadContent::Texture { path: Some(p), .. } if p.contains(path)))
            .expect("the texture draws")
    }

    fn edges(q: &crate::script::ExtractedQuad) -> [f32; 4] {
        let r = q.rect.unwrap();
        [r.left, r.right, r.bottom, r.top].map(|v| (v * 100.0).round() / 100.0)
    }

    const BAR: &str = r#"
        bar = CreateFrame("StatusBar", nil, UIParent)
        bar:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 100, 100)
        bar:SetWidth(200) bar:SetHeight(20)
        bar:SetStatusBarTexture("Interface\\TargetingFrame\\UI-StatusBar")
        bar:SetMinMaxValues(0, 100) bar:SetValue(25)
        mark = bar:CreateTexture(nil, "OVERLAY")
        mark:SetTexture("Interface\\Icons\\Spark")
        mark:SetPoint("LEFT", bar:GetStatusBarTexture(), "RIGHT", 0, 0)
        mark:SetWidth(10) mark:SetHeight(10)
    "#;

    #[test]
    fn a_region_on_the_bar_texture_rides_the_fill() {
        let mut s = vm(BAR);
        assert_eq!(edges(&quad(&mut s, "Spark")), [150.0, 160.0, 105.0, 115.0]);
        s.run("bar:SetValue(75)").unwrap();
        s.tick(0.0);
        assert_eq!(edges(&quad(&mut s, "Spark")), [250.0, 260.0, 105.0, 115.0]);
        s.run("bar:SetReverseFill(true)").unwrap();
        s.tick(0.0);
        assert_eq!(edges(&quad(&mut s, "UI-StatusBar")), [150.0, 300.0, 100.0, 120.0]);
        s.run("bar:SetReverseFill(false) bar:SetFillStyle('CENTER')").unwrap();
        s.tick(0.0);
        assert_eq!(edges(&quad(&mut s, "UI-StatusBar")), [125.0, 275.0, 100.0, 120.0]);
        s.run("bar:SetFillStyle('STANDARD') bar:SetWidth(100)").unwrap();
        s.tick(0.0);
        assert_eq!(edges(&quad(&mut s, "Spark"))[0], 175.0, "a new size lays it out again");
    }

    /// Every unit event of the original's list registers by GUID, INCOMING_RESURRECT_CHANGED among
    /// them, and a unit no token names is watched and heard once per fire.
    #[test]
    fn a_unit_event_by_guid_takes_the_whole_list_and_needs_no_token() {
        let mut s = vm(
            r#"
            GOT = {}
            f = CreateFrame("Frame")
            f:SetScript("OnEvent", function() table.insert(GOT, event .. " " .. arg1 .. " " .. tostring(arg2)) end)
            for _, name in { "INCOMING_RESURRECT_CHANGED", "UNIT_COMBAT", "PARTY_MEMBER_ENABLE" } do
                assert(f:RegisterGUIDEvent(name, "0xF130000001000001") == true)
            end
            BAD = pcall(f.RegisterGUIDEvent, f, "PLAYER_ENTERING_WORLD", "0xF130000001000001")
            "#,
        );
        const FAR: u64 = 0xF130_0000_0100_0001;
        assert!(!s.eval::<bool>("return BAD").unwrap());
        assert!(s.unit_has_field_watchers(FAR));
        let hit = [crate::script::ScriptValue::Str("WOUND".into())];
        s.octo_guid_event("UNIT_COMBAT", FAR, &hit);
        s.octo_guid_event("UNIT_COMBAT", FAR, &hit);
        s.octo_guid_event("UNIT_HEALTH", FAR, &[]);
        assert_eq!(
            s.eval::<Vec<String>>("return GOT").unwrap(),
            ["UNIT_COMBAT 0xF130000001000001 WOUND"; 2]
        );
        s.run("f:UnregisterAllEvents()").unwrap();
        assert!(!s.unit_has_field_watchers(FAR));
    }

    /// `SetColorFill` gives a bar without a bar texture one, in that colour. pfUI's bars draw the
    /// missing part with it, on a second bar filled from the right.
    #[test]
    fn a_colour_fill_draws_on_a_bar_without_a_texture() {
        let mut s = vm(r#"
            bar = CreateFrame("StatusBar", nil, UIParent)
            bar:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 100, 100)
            bar:SetWidth(200) bar:SetHeight(20)
            bar:SetReverseFill(true)
            bar:SetMinMaxValues(0, 1) bar:SetValue(1)
            bar:SetColorFill(.5, .2, .2, 1)
        "#);
        let width = |s: &mut UiScript| -> f64 {
            s.tick(0.0);
            s.resolve();
            s.eval("local t = bar:GetStatusBarTexture() return t:GetRight() - t:GetLeft()").unwrap()
        };
        assert!((width(&mut s) - 200.0).abs() < 0.01, "the whole bar at its full value");
        s.run("bar:SetValue(0)").unwrap();
        assert!(width(&mut s).abs() < 0.01, "nothing at 0");
        s.run("bar:SetValue(.25)").unwrap();
        assert!((width(&mut s) - 50.0).abs() < 0.01);
        assert!(
            s.extract().iter().any(|q| q.rect.is_some_and(|r| {
                (r.left - 250.0).abs() < 0.01 && (r.right - 300.0).abs() < 0.01
            })),
            "the colour draws over the filled part"
        );
    }

    /// An atlas is one sprite of a sheet, and the fill crops inside the sprite until the texture
    /// shows another file.
    #[test]
    fn an_atlas_bar_fills_inside_its_sprite() {
        let mut s = vm(BAR);
        s.run(
            r#"C_Texture.RegisterAtlas("octo-test-bar", "Interface\\Octo\\Sheet", 64, 16, 0.5, 1, 0.25, 0.5)
            bar:GetStatusBarTexture():SetAtlas("octo-test-bar") bar:SetValue(50)"#,
        )
        .unwrap();
        s.tick(0.0);
        let coords = |s: &mut UiScript, file: &str| match quad(s, file).content {
            QuadContent::Texture { tex_coords, .. } => tex_coords.unwrap().edges(),
            _ => unreachable!(),
        };
        assert_eq!(coords(&mut s, "Sheet"), [0.5, 0.75, 0.25, 0.5]);
        s.run(r#"bar:SetStatusBarTexture("Interface\\Octo\\Plain") bar:SetValue(25)"#).unwrap();
        s.tick(0.0);
        assert_eq!(coords(&mut s, "Plain"), [0.0, 0.25, 0.0, 1.0]);
    }

    #[test]
    fn a_clipping_frame_cuts_the_draw_and_the_mouse() {
        let mut s = vm(
            r#"
            clip = CreateFrame("Frame", nil, UIParent)
            clip:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 0, 0)
            clip:SetWidth(100) clip:SetHeight(100)
            clip:SetClipsChildren(true)
            clip:SetAlphaGradient(0, { x = 40, y = 0 })
            inner = CreateFrame("Button", "Inner", clip)
            inner:SetPoint("BOTTOMLEFT", clip, "BOTTOMLEFT", 50, 0)
            inner:SetWidth(100) inner:SetHeight(100)
            local t = inner:CreateTexture(nil, "ARTWORK")
            t:SetTexture("Interface\\Icons\\Cut") t:SetAllPoints(inner)
        "#,
        );
        let q = quad(&mut s, "Cut");
        let c = q.clip.expect("clipped");
        assert_eq!(
            [c.left, c.right, c.bottom, c.top].map(f32::round),
            [0.0, 100.0, 0.0, 100.0]
        );
        let f = q.fade.expect("faded");
        assert_eq!(f.rect.right.round(), 100.0);
        assert_eq!(f.lengths.map(f32::round), [40.0, 0.0, 0.0, 0.0]);
        assert_eq!(s.hit_test_name(75.0, 50.0).as_deref(), Some("Inner"));
        assert_eq!(s.hit_test_name(125.0, 50.0), None, "outside the clip");
        s.run("clip:SetClipsChildren(false) clip:ClearAlphaGradient()").unwrap();
        let q = quad(&mut s, "Cut");
        assert!(q.clip.is_none() && q.fade.is_none());
        assert_eq!(s.hit_test_name(125.0, 50.0).as_deref(), Some("Inner"));
    }

    #[test]
    fn a_press_goes_past_the_buttons_a_frame_lets_through() {
        let mut s = vm(
            r#"
            got = {}
            local function button(name, parent)
                local b = CreateFrame("Button", name, parent)
                b:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 0, 0)
                b:SetWidth(100) b:SetHeight(100)
                b:RegisterForClicks("LeftButtonUp", "RightButtonUp")
                b:SetScript("OnClick", function() table.insert(got, name .. arg1) end)
                b:SetScript("OnEnter", function() table.insert(got, name .. "Enter") end)
                return b
            end
            under = button("Under", UIParent)
            icon = button("Icon", under)
            icon:SetPassThroughButtons("LeftButton")
        "#,
        );
        s.mouse_move(50.0, 50.0);
        for b in ["LeftButton", "RightButton"] {
            s.mouse_button_to(50.0, 50.0, b, true);
            s.mouse_button_to(50.0, 50.0, b, false);
        }
        let got = |s: &mut UiScript| s.eval::<String>("local t = table.concat(got, ' ') got = {} return t").unwrap();
        assert_eq!(got(&mut s), "IconEnter UnderLeftButton IconRightButton");

        // Clicks off, motion on: it has the hover and no press.
        s.run("icon:SetPassThroughButtons() icon:SetMouseClickEnabled(false)").unwrap();
        assert_eq!(s.eval::<bool>("return icon:IsMouseMotionEnabled() and not icon:IsMouseClickEnabled() and icon:IsMouseEnabled() == nil").unwrap(), true);
        s.mouse_button_to(50.0, 50.0, "RightButton", true);
        s.mouse_button_to(50.0, 50.0, "RightButton", false);
        assert_eq!(got(&mut s), "UnderRightButton");
        // Motion off too: the mouse is off, and the hover moves on.
        s.run("icon:SetMouseMotionEnabled(false)").unwrap();
        s.mouse_move(51.0, 50.0);
        assert_eq!(got(&mut s), "UnderEnter");
        // EnableMouse turns both on again.
        s.run("icon:EnableMouse(true)").unwrap();
        s.mouse_move(50.0, 50.0);
        assert_eq!(
            s.mouse_button_to(50.0, 50.0, "LeftButton", true),
            PointerTarget::Ui
        );
        s.mouse_button_to(50.0, 50.0, "LeftButton", false);
        assert_eq!(got(&mut s), "IconEnter IconLeftButton");
    }

    #[test]
    fn a_scale_animation_moves_the_draw_and_not_the_rect() {
        let mut s = vm(
            r#"
            f = CreateFrame("Frame", nil, UIParent)
            f:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 100, 100)
            f:SetWidth(40) f:SetHeight(40)
            t = f:CreateTexture(nil, "ARTWORK")
            t:SetTexture("Interface\\Icons\\Zoom") t:SetAllPoints(f)
            g = t:CreateAnimationGroup()
            local a = g:CreateAnimation("Scale")
            a:SetDuration(1) a:SetScale(2, 2)
            g:SetIgnoreFramerateThrottle(true)
            g:Play(false, 0.5)
        "#,
        );
        assert_eq!(edges(&quad(&mut s, "Zoom")), [90.0, 150.0, 90.0, 150.0]);
        assert_eq!(s.eval::<f64>("return t:GetWidth()").unwrap().round(), 40.0);
        s.run("g:Stop()").unwrap();
        assert_eq!(edges(&quad(&mut s, "Zoom")), [100.0, 140.0, 100.0, 140.0]);
        // A group on the frame moves everything below it.
        s.run(
            r#"g = f:CreateAnimationGroup()
            local a = g:CreateAnimation("Translation") a:SetDuration(2) a:SetOffset(0, 20)
            g:Play(false, 1)"#,
        )
        .unwrap();
        assert_eq!(edges(&quad(&mut s, "Zoom")), [100.0, 140.0, 110.0, 150.0]);
    }

    #[test]
    fn a_vertex_colour_loop_restarts_at_an_offset() {
        let s = vm(
            r#"
            f = CreateFrame("Frame", nil, UIParent)
            t = f:CreateTexture(nil, "ARTWORK")
            g = t:CreateAnimationGroup()
            local function step(order, from, to)
                local a = g:CreateAnimation("VertexColor")
                a:SetOrder(order) a:SetDuration(1)
                a:SetStartColor(CreateColor(from, 0, 0, 1)) a:SetEndColor(CreateColor(to, 0, 0, 1))
            end
            step(1, 0, 1) step(2, 1, 0)
            g:SetLooping("REPEAT")
            g:Restart(false, 2.5)
            elapsed = g:GetElapsed()
            r = t:GetVertexColor()
            g:RemoveAnimations()
            left = { g:GetAnimations() }
        "#,
        );
        assert!((s.eval::<f64>("return elapsed").unwrap() - 0.5).abs() < 1e-6);
        assert!((s.eval::<f64>("return r").unwrap() - 0.5).abs() < 0.01);
        assert!(s.eval::<bool>("return table.getn(left) == 0 and not g:IsPlaying()").unwrap());
    }

    #[test]
    fn the_caret_reads_in_bytes_and_characters() {
        let s = vm(
            r#"e = CreateFrame("EditBox", nil, UIParent) e:SetText("h\195\169llo") e:SetCursorPosition(3)"#,
        );
        assert!(s
            .eval::<bool>("return e:GetCursorPosition() == 3 and e:GetUTF8CursorPosition() == 2")
            .unwrap());
    }

    #[test]
    fn a_clamped_frame_keeps_its_insets_on_the_screen() {
        let mut s = vm(
            r#"
            f = CreateFrame("Frame", nil, UIParent)
            f:SetWidth(100) f:SetHeight(50)
            f:SetPoint("TOP", nil, "TOP", 0, 10)
            f:SetClampedToScreen(true)
            f:SetClampRectInsets(0, 0, 16, 0)
        "#,
        );
        s.resolve();
        assert_eq!(s.eval::<f64>("return math.floor(f:GetTop() + 0.5)").unwrap(), 752.0);
    }

    #[test]
    fn the_xml_attributes_reach_the_widgets() {
        let s = vm("");
        let doc = crate::framexml::parse(
            r#"<Ui>
              <StatusBar name="XmlBar" rotatesTexture="true" reverseFill="true" fillStyle="CENTER"/>
              <Frame name="XmlClip" clipChildren="true" enableMouseMotion="true" passThroughButtons="LeftButton, RightButton">
                <Layers><Layer>
                  <FontString name="XmlOne" wordwrap="false"/>
                  <Texture name="XmlTile" horizTile="true"/>
                </Layer></Layers>
              </Frame>
            </Ui>"#,
        )
        .unwrap();
        let report = crate::loader::load_in(&s, &doc, "Test.xml", &|_: &str| None);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        for lua in [
            "XmlBar:GetRotatesTexture() and XmlBar:GetReverseFill() and XmlBar:GetFillStyle() == 2",
            "XmlClip:DoesClipChildren()",
            "XmlClip:IsMouseMotionEnabled() and not XmlClip:IsMouseClickEnabled()",
            "XmlOne:CanWordWrap() == nil",
            "XmlTile:GetHorizTile() and not XmlTile:GetVertTile()",
        ] {
            assert!(s.eval::<bool>(&format!("return ({lua}) and true or false")).unwrap(), "{lua}");
        }
    }
}
