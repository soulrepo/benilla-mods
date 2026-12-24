//! The tables an addon sees in place of its data files, and the `DataStore` functions over them.
//!
//! A store's table is always empty itself, so every read and write comes here. A record is built
//! when asked for and then kept, so a change to it stays, until the addon seals the store: from
//! then on a newly built record lives as long as the addon holds it. What the addon writes is
//! kept as it is, sealed or not.

use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;

use mlua::benilla_lua::value::TableRef;
use mlua::benilla_lua::{Value as Raw, Vm};
use mlua::{Error, Function, Lua, Table, Value};

use super::blob::Blob;
use super::id_of;

/// The value that deletes a record in a file merged over another.
const DELETED: &[u8] = b"_";

#[derive(Clone)]
struct Layer {
    blob: Rc<Blob>,
    /// Merged over the layers under it: a [`DELETED`] record hides theirs.
    patch: bool,
    /// Records deleted from it before it was merged, which leaves the ones under it showing.
    hide: HashSet<i32>,
}

struct Store {
    /// The table's metatable, by which it is known; rooted, as the next two are.
    meta: TableRef,
    /// What the addon wrote, and what it read before the seal.
    kept: TableRef,
    /// What it read since, held weakly.
    recent: TableRef,
    layers: Vec<Layer>,
    gone: HashSet<i32>,
    sealed: bool,
}

#[derive(Default)]
pub struct Stores {
    all: Vec<Store>,
    /// The file being assigned, for `adopt`.
    pending: Option<Blob>,
}

impl Store {
    /// The layer and place record `id` is read from.
    fn find(&self, id: i32) -> Option<(&Blob, usize)> {
        if self.gone.contains(&id) {
            return None;
        }
        let (layer, at) = self
            .layers
            .iter()
            .rev()
            .filter(|l| !l.hide.contains(&id))
            .find_map(|l| Some((l, l.blob.find(id)?)))?;
        (!layer.patch || !layer.blob.is_string(at, DELETED)).then_some((&layer.blob, at))
    }

    fn ids(&self) -> BTreeSet<i32> {
        let mut ids: BTreeSet<i32> = self.layers.iter().flat_map(|l| l.blob.ids()).collect();
        ids.retain(|&id| self.find(id).is_some());
        ids
    }

    fn get(&self, vm: &mut Vm, key: Raw) -> Raw {
        let kept = vm.heap.table(self.kept).get(key);
        if !kept.is_nil() {
            return kept;
        }
        let Some((blob, at)) = id_of(key).and_then(|id| self.find(id)) else {
            return Raw::Nil;
        };
        let recent = vm.heap.table(self.recent).get(key);
        if !recent.is_nil() {
            return recent;
        }
        let v = blob.build(&mut vm.heap, at);
        if v.as_table().is_some() {
            let into = if self.sealed { self.recent } else { self.kept };
            // The key found a record, so it is a number.
            let _ = vm.heap.table_mut(into).set(key, v);
        }
        v
    }

    fn set(&mut self, vm: &mut Vm, key: Raw, v: Raw) -> mlua::Result<()> {
        let id = id_of(key);
        if v.is_nil() {
            self.gone.extend(id);
            if vm.heap.table(self.kept).get(key).is_nil() {
                return Ok(());
            }
        }
        put(vm, self.kept, key, v)
    }
}

fn put(vm: &mut Vm, t: TableRef, key: Raw, v: Raw) -> mlua::Result<()> {
    vm.heap
        .table_mut(t)
        .set(key, v)
        .map_err(|e| Error::runtime(e.message()))
}

/// The raw pairs of `t`.
fn pairs_of(vm: &Vm, t: TableRef) -> Vec<(Raw, Raw)> {
    let (mut out, mut key) = (Vec::new(), Raw::Nil);
    while let Ok(Some((k, v))) = vm.heap.table(t).next(key) {
        out.push((k, v));
        key = k;
    }
    out
}

fn is_deleted(vm: &Vm, v: Raw) -> bool {
    v.as_str().is_some_and(|s| vm.heap.str(s) == DELETED)
}

impl Stores {
    fn at(&self, vm: &Vm, t: TableRef) -> Option<usize> {
        let meta = vm.heap.table(t).meta?;
        self.all.iter().position(|s| s.meta == meta)
    }

    /// The store `t` is, for its own metamethods.
    fn own(&mut self, vm: &Vm, nargs: usize) -> mlua::Result<&mut Store> {
        let at = vm.arg(nargs, 0).as_table().and_then(|t| self.at(vm, t));
        match at {
            Some(i) => Ok(&mut self.all[i]),
            None => Err(Error::runtime("not a data store")),
        }
    }

    /// `over` merged into `base`, either a store or a table: its records replace base's, and one
    /// that is `"_"` deletes it.
    fn merge(&mut self, vm: &mut Vm, base: TableRef, over: TableRef) -> mlua::Result<()> {
        let (b, o) = (self.at(vm, base), self.at(vm, over));
        if base == over || (b.is_some() && b == o) {
            return Err(Error::runtime("a store merged into itself"));
        }
        let mut written = over;
        if let Some(o) = o {
            written = self.all[o].kept;
            if let Some(b) = b {
                let mut layers = self.all[o].layers.clone();
                for l in &mut layers {
                    l.patch = true;
                    l.hide.extend(&self.all[o].gone);
                }
                let store = &mut self.all[b];
                let lands = |id: i32| {
                    layers
                        .iter()
                        .any(|l| !l.hide.contains(&id) && l.blob.find(id).is_some())
                };
                store.gone.retain(|&id| !lands(id));
                for (k, _) in pairs_of(vm, store.kept) {
                    if id_of(k).is_some_and(lands) {
                        put(vm, store.kept, k, Raw::Nil)?;
                    }
                }
                store.layers.extend(layers);
                for (k, _) in pairs_of(vm, store.recent) {
                    put(vm, store.recent, k, Raw::Nil)?;
                }
            } else {
                for id in self.all[o].ids() {
                    let key = Raw::Num(f64::from(id));
                    let v = self.all[o].get(vm, key);
                    let v = if is_deleted(vm, v) { Raw::Nil } else { v };
                    put(vm, base, key, v)?;
                }
            }
        }
        for (k, v) in pairs_of(vm, written) {
            let v = if is_deleted(vm, v) { Raw::Nil } else { v };
            match b {
                Some(b) => self.all[b].set(vm, k, v)?,
                None => put(vm, base, k, v)?,
            }
        }
        Ok(())
    }

    /// The ids of the records that hold `key` in their table `field`.
    fn with(&self, vm: &mut Vm, store: usize, field: &[u8], key: Raw) -> BTreeSet<i32> {
        let store = &self.all[store];
        let name = vm.str(field);
        let mut found = BTreeSet::new();
        if let Some(n) = key.as_num() {
            for (i, l) in store.layers.iter().enumerate() {
                for id in l.blob.ids() {
                    let Some(at) = l.blob.find(id).filter(|&at| l.blob.has(at, field, n)) else {
                        continue;
                    };
                    let covered = store.layers[i + 1..]
                        .iter()
                        .any(|u| !u.hide.contains(&id) && u.blob.find(id).is_some());
                    if !covered && store.find(id).is_some_and(|(_, seen)| seen == at) {
                        found.insert(id);
                    }
                }
            }
        }
        for (k, v) in pairs_of(vm, store.kept) {
            let Some(id) = id_of(k) else { continue };
            let t = v
                .as_table()
                .and_then(|r| vm.heap.table(r).get(name).as_table());
            if t.is_some_and(|t| !vm.heap.table(t).get(key).is_nil()) {
                found.insert(id);
            } else {
                found.remove(&id);
            }
        }
        found
    }
}

fn table_arg(vm: &Vm, nargs: usize, i: usize) -> mlua::Result<TableRef> {
    vm.arg(nargs, i)
        .as_table()
        .ok_or_else(|| Error::runtime(format!("bad argument #{} (table expected)", i + 1)))
}

fn push_list(vm: &mut Vm, items: impl Iterator<Item = Raw>) -> mlua::Result<usize> {
    let list = vm.heap.new_table(0, 0);
    for (i, v) in items.enumerate() {
        put(vm, list, Raw::Num((i + 1) as f64), v)?;
    }
    vm.push(Raw::Table(list));
    Ok(1)
}

const ADOPT: &str = "datastore.adopt";
const INDEX: &str = "datastore.index";
const NEWINDEX: &str = "datastore.newindex";

pub fn install(lua: &Lua, api: &Table) -> mlua::Result<()> {
    lua.set_named_registry_value(
        INDEX,
        lua.create_app_function_mut::<Stores, _>("DataStore.index", |stores, vm, nargs| {
            let v = stores.own(vm, nargs)?.get(vm, vm.arg(nargs, 1));
            vm.push(v);
            Ok(1)
        })?,
    )?;
    lua.set_named_registry_value(
        NEWINDEX,
        lua.create_app_function_mut::<Stores, _>("DataStore.newindex", |stores, vm, nargs| {
            let (k, v) = (vm.arg(nargs, 1), vm.arg(nargs, 2));
            stores.own(vm, nargs)?.set(vm, k, v)?;
            Ok(0)
        })?,
    )?;
    lua.set_named_registry_value(
        ADOPT,
        lua.create_app_function_mut::<Stores, _>("DataStore.adopt", |stores, vm, nargs| {
            let blob = stores
                .pending
                .take()
                .ok_or_else(|| Error::runtime("no data"))?;
            let [meta, kept, recent] = [
                table_arg(vm, nargs, 0)?,
                table_arg(vm, nargs, 1)?,
                table_arg(vm, nargs, 2)?,
            ];
            for t in [meta, kept, recent] {
                vm.root(Raw::Table(t));
            }
            stores.all.push(Store {
                meta,
                kept,
                recent,
                layers: vec![Layer {
                    blob: Rc::new(blob),
                    patch: false,
                    hide: HashSet::new(),
                }],
                gone: HashSet::new(),
                sealed: false,
            });
            Ok(0)
        })?,
    )?;

    // ids(t): the keys of a store in id order, nil for any other table.
    api.raw_set(
        "ids",
        lua.create_app_function_mut::<Stores, _>("DataStore.ids", |stores, vm, nargs| {
            let t = table_arg(vm, nargs, 0)?;
            let Some(i) = stores.at(vm, t) else {
                vm.push(Raw::Nil);
                return Ok(1);
            };
            let mut ids = stores.all[i].ids();
            let mut others = Vec::new();
            for (k, _) in pairs_of(vm, stores.all[i].kept) {
                match id_of(k) {
                    Some(id) => {
                        ids.insert(id);
                    }
                    None => others.push(k),
                }
            }
            push_list(
                vm,
                ids.into_iter()
                    .map(|id| Raw::Num(f64::from(id)))
                    .chain(others),
            )
        })?,
    )?;
    // merge(base, over): over's records replace base's, a "_" deletes one.
    api.raw_set(
        "merge",
        lua.create_app_function_mut::<Stores, _>("DataStore.merge", |stores, vm, nargs| {
            let (base, over) = (table_arg(vm, nargs, 0)?, table_arg(vm, nargs, 1)?);
            stores.merge(vm, base, over)?;
            Ok(0)
        })?,
    )?;
    // seal(t): a record read from here on is no longer kept for its changes.
    api.raw_set(
        "seal",
        lua.create_app_function_mut::<Stores, _>("DataStore.seal", |stores, vm, nargs| {
            let t = table_arg(vm, nargs, 0)?;
            if let Some(i) = stores.at(vm, t) {
                stores.all[i].sealed = true;
            }
            Ok(0)
        })?,
    )?;
    // with(t, field, key): the ids of a store's records where record[field][key] is set, in
    // order; nil for any other table.
    api.raw_set(
        "with",
        lua.create_app_function_mut::<Stores, _>("DataStore.with", |stores, vm, nargs| {
            let t = table_arg(vm, nargs, 0)?;
            let Some(i) = stores.at(vm, t) else {
                vm.push(Raw::Nil);
                return Ok(1);
            };
            let field = vm
                .arg(nargs, 1)
                .as_str()
                .map(|s| vm.heap.str(s).to_vec())
                .ok_or_else(|| Error::runtime("bad argument #2 (string expected)"))?;
            let ids = stores.with(vm, i, &field, vm.arg(nargs, 2));
            push_list(vm, ids.into_iter().map(|id| Raw::Num(f64::from(id))))
        })?,
    )?;
    // usage(): the files held, and the kilobytes they take outside Lua.
    api.raw_set(
        "usage",
        lua.create_app_function_mut::<Stores, _>("DataStore.usage", |stores, vm, _| {
            let mut blobs: Vec<&Rc<Blob>> = Vec::new();
            for l in stores.all.iter().flat_map(|s| &s.layers) {
                if !blobs.iter().any(|b| Rc::ptr_eq(b, &l.blob)) {
                    blobs.push(&l.blob);
                }
            }
            let bytes: usize = blobs.iter().map(|b| b.bytes()).sum();
            vm.push(Raw::Num(blobs.len() as f64));
            vm.push(Raw::Num((bytes / 1024) as f64));
            Ok(2)
        })?,
    )?;
    Ok(())
}

/// Assign a store over `blob` to the variable `path` names; `false`, nothing done, when a table on
/// the way to it is not there.
pub fn assign(lua: &Lua, path: &[Vec<u8>], blob: Blob) -> mlua::Result<bool> {
    let Some((last, way)) = path.split_last() else {
        return Ok(false);
    };
    let mut into = lua.globals();
    for key in way {
        match into.get::<Value>(lua.create_string(key)?)? {
            Value::Table(t) => into = t,
            _ => return Ok(false),
        }
    }
    let (table, meta) = (lua.create_table()?, lua.create_table()?);
    let (kept, recent, weak) = (
        lua.create_table()?,
        lua.create_table()?,
        lua.create_table()?,
    );
    weak.raw_set("__mode", "v")?;
    recent.set_metatable(Some(weak))?;
    meta.raw_set("__index", lua.named_registry_value::<Function>(INDEX)?)?;
    meta.raw_set(
        "__newindex",
        lua.named_registry_value::<Function>(NEWINDEX)?,
    )?;
    meta.raw_set("__metatable", false)?;
    lua.app_data_mut::<Stores>()
        .ok_or_else(|| Error::runtime("no data stores"))?
        .pending = Some(blob);
    lua.named_registry_value::<Function>(ADOPT)?
        .call::<()>((meta.clone(), kept, recent))?;
    table.set_metatable(Some(meta))?;
    into.set(lua.create_string(last)?, table)?;
    Ok(true)
}
