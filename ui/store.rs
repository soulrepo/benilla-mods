//! The tables an addon sees in place of its data files, and the `DataStore` functions over them.
//!
//! A store's table is always empty itself, so every read and write comes here. A record is built
//! when asked for and then kept, so a change to it stays, until the addon seals the store: from
//! then on a newly built record lives as long as the addon holds it or it is among the last built.
//! What the addon writes is kept as it is, sealed or not.

use std::collections::BTreeSet;
use std::rc::Rc;

use mlua::benilla_lua::value::TableRef;
use mlua::benilla_lua::{Value as Raw, Vm};
use mlua::{Error, Function, Lua, Table, Value};

use super::blob::Blob;
use super::{id_of, parse};

/// The value that deletes a record in a file merged over another.
const DELETED: &[u8] = b"_";

/// The records a sealed store holds on to: the last built, one to two times this much as encoded,
/// some six times that in Lua.
const HELD: usize = 256 << 10;

/// Where a record is read from.
#[derive(Clone, Copy)]
struct Place {
    id: i32,
    blob: u32,
    at: u32,
}

struct Store {
    /// The table's metatable, by which it is known; rooted, as the next three are.
    meta: TableRef,
    /// What the addon wrote, and what it read before the seal.
    kept: TableRef,
    /// What it read since, held weakly.
    recent: TableRef,
    /// Two lists of what it read last, the newer first, which hold it strongly.
    held: TableRef,
    /// Records in the newer list, and their size as encoded.
    newer: (usize, usize),
    /// The files' records in id order, without those the addon has written or deleted.
    places: Vec<Place>,
    blobs: Vec<Rc<Blob>>,
    sealed: bool,
}

#[derive(Default)]
pub struct Stores {
    all: Vec<Store>,
    /// The file being assigned, for `adopt`.
    pending: Option<parse::File>,
}

impl Store {
    fn place(&self, id: i32) -> Result<usize, usize> {
        self.places.binary_search_by_key(&id, |p| p.id)
    }

    fn get(&mut self, vm: &mut Vm, key: Raw) -> mlua::Result<Raw> {
        for t in [self.kept, self.recent] {
            let had = vm.heap.table(t).get(key);
            if !had.is_nil() {
                return Ok(had);
            }
        }
        let Some(Ok(i)) = id_of(key).map(|id| self.place(id)) else {
            return Ok(Raw::Nil);
        };
        let p = self.places[i];
        let (v, size) = self.blobs[p.blob as usize].build(&mut vm.heap, p.at as usize);
        if v.as_table().is_none() {
            return Ok(v);
        }
        if !self.sealed {
            put(vm, self.kept, key, v)?;
            return Ok(v);
        }
        put(vm, self.recent, key, v)?;
        let (one, two) = (Raw::Num(1.0), Raw::Num(2.0));
        let mut newer = vm.heap.table(self.held).get(one);
        if self.newer.1 > HELD || newer.is_nil() {
            put(vm, self.held, two, newer)?;
            newer = Raw::Table(vm.heap.new_table(0, 0));
            put(vm, self.held, one, newer)?;
            self.newer = (0, 0);
        }
        self.newer = (self.newer.0 + 1, self.newer.1 + size);
        if let Some(list) = newer.as_table() {
            put(vm, list, Raw::Num(self.newer.0 as f64), v)?;
        }
        Ok(v)
    }

    fn set(&mut self, vm: &mut Vm, key: Raw, v: Raw) -> mlua::Result<()> {
        if let Some(Ok(i)) = id_of(key).map(|id| self.place(id)) {
            self.places.remove(i);
        }
        for (t, v) in [(self.recent, Raw::Nil), (self.kept, v)] {
            if !v.is_nil() || !vm.heap.table(t).get(key).is_nil() {
                put(vm, t, key, v)?;
            }
        }
        Ok(())
    }

    fn is_deleted(&self, p: Place) -> bool {
        self.blobs[p.blob as usize].is_string(p.at as usize, DELETED)
    }

    /// The files' records of `over` in place of this one's.
    fn lay_over(&mut self, vm: &mut Vm, over: &[Place], blobs: &[Rc<Blob>]) -> mlua::Result<()> {
        for t in [self.kept, self.recent] {
            for (k, _) in pairs_of(vm, t) {
                let covered =
                    id_of(k).is_some_and(|id| over.binary_search_by_key(&id, |p| p.id).is_ok());
                if covered {
                    put(vm, t, k, Raw::Nil)?;
                }
            }
        }
        let first = self.blobs.len() as u32;
        self.blobs.extend_from_slice(blobs);
        let mut all: Vec<Place> = over
            .iter()
            .map(|p| Place {
                blob: p.blob + first,
                ..*p
            })
            .collect();
        all.append(&mut self.places);
        // Stable: of two with one id, over's comes first and stays.
        all.sort_by_key(|p| p.id);
        all.dedup_by_key(|p| p.id);
        all.retain(|&p| p.blob < first || !self.is_deleted(p));
        all.shrink_to_fit();
        self.places = all;
        Ok(())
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
            let places = self.all[o].places.clone();
            if let Some(b) = b {
                let blobs = self.all[o].blobs.clone();
                self.all[b].lay_over(vm, &places, &blobs)?;
            } else {
                for p in places {
                    let key = Raw::Num(f64::from(p.id));
                    let v = match self.all[o].is_deleted(p) {
                        true => Raw::Nil,
                        false => self.all[o].get(vm, key)?,
                    };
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

    /// The ids of the records that hold one of `keys`, which are in order, in their table `field`.
    fn with(&self, vm: &mut Vm, store: usize, field: &[u8], keys: &[f64]) -> BTreeSet<i32> {
        let store = &self.all[store];
        let names: Vec<Option<u32>> = store.blobs.iter().map(|b| b.string(field)).collect();
        let mut found: BTreeSet<i32> = store
            .places
            .iter()
            .filter(|p| {
                names[p.blob as usize]
                    .is_some_and(|name| store.blobs[p.blob as usize].has(p.at as usize, name, keys))
            })
            .map(|p| p.id)
            .collect();
        let name = vm.str(field);
        for (k, v) in pairs_of(vm, store.kept) {
            let Some(id) = id_of(k) else { continue };
            let t = v
                .as_table()
                .and_then(|r| vm.heap.table(r).get(name).as_table());
            let has = |t| {
                keys.iter()
                    .any(|&n| !vm.heap.table(t).get(Raw::Num(n)).is_nil())
            };
            if t.is_some_and(has) {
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
            let v = stores.own(vm, nargs)?.get(vm, vm.arg(nargs, 1))?;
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
            let file = stores
                .pending
                .take()
                .ok_or_else(|| Error::runtime("no data"))?;
            let [meta, kept, recent, held] = [
                table_arg(vm, nargs, 0)?,
                table_arg(vm, nargs, 1)?,
                table_arg(vm, nargs, 2)?,
                table_arg(vm, nargs, 3)?,
            ];
            for t in [meta, kept, recent, held] {
                vm.root(Raw::Table(t));
            }
            stores.all.push(Store {
                meta,
                kept,
                recent,
                held,
                newer: (0, 0),
                places: file
                    .records
                    .iter()
                    .map(|&(id, at)| Place { id, blob: 0, at })
                    .collect(),
                blobs: vec![Rc::new(file.blob)],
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
            let mut ids: BTreeSet<i32> = stores.all[i].places.iter().map(|p| p.id).collect();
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
    // with(t, field, key): the ids of a store's records where record[field][key] is set, for one
    // key or any of a list, in order; nil for any other table.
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
            let key = vm.arg(nargs, 2);
            let mut keys: Vec<f64> = match key.as_table() {
                Some(t) => pairs_of(vm, t)
                    .iter()
                    .filter_map(|(_, v)| v.as_num())
                    .collect(),
                None => key.as_num().into_iter().collect(),
            };
            keys.retain(|k| !k.is_nan());
            // No -0, which equals 0 and sorts before it.
            keys.iter_mut().for_each(|k| *k += 0.0);
            keys.sort_by(f64::total_cmp);
            let ids = stores.with(vm, i, &field, &keys);
            push_list(vm, ids.into_iter().map(|id| Raw::Num(f64::from(id))))
        })?,
    )?;
    // usage(): the files held, and the kilobytes they take outside Lua.
    api.raw_set(
        "usage",
        lua.create_app_function_mut::<Stores, _>("DataStore.usage", |stores, vm, _| {
            let mut blobs: Vec<&Rc<Blob>> = Vec::new();
            for l in stores.all.iter().flat_map(|s| &s.blobs) {
                if !blobs.iter().any(|b| Rc::ptr_eq(b, l)) {
                    blobs.push(l);
                }
            }
            let places: usize = stores.all.iter().map(|s| s.places.capacity()).sum();
            let bytes =
                places * size_of::<Place>() + blobs.iter().map(|b| b.bytes()).sum::<usize>();
            vm.push(Raw::Num(blobs.len() as f64));
            vm.push(Raw::Num((bytes / 1024) as f64));
            Ok(2)
        })?,
    )?;
    Ok(())
}

/// Assign a store over the file's records to the variable it names; `false`, nothing done, when a table on
/// the way to it is not there.
pub fn assign(lua: &Lua, file: parse::File) -> mlua::Result<bool> {
    let Some((last, way)) = file.path.split_last() else {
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
    let (kept, recent) = (lua.create_table()?, lua.create_table()?);
    let (weak, held) = (lua.create_table()?, lua.create_table()?);
    weak.raw_set("__mode", "v")?;
    recent.set_metatable(Some(weak))?;
    meta.raw_set("__index", lua.named_registry_value::<Function>(INDEX)?)?;
    meta.raw_set(
        "__newindex",
        lua.named_registry_value::<Function>(NEWINDEX)?,
    )?;
    meta.raw_set("__metatable", false)?;
    let last = lua.create_string(last)?;
    lua.app_data_mut::<Stores>()
        .ok_or_else(|| Error::runtime("no data stores"))?
        .pending = Some(file);
    lua.named_registry_value::<Function>(ADOPT)?
        .call::<()>((meta.clone(), kept, recent, held))?;
    table.set_metatable(Some(meta))?;
    into.set(last, table)?;
    Ok(true)
}
