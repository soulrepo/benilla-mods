# benilla-datastore

A benilla-octo mod that lets an addon keep a large, constant database out of Lua memory. No
client or DLL mod has it: it is our own.

Link it into a checkout with `octo/octo mod-add <this folder>`. `WOW_DATASTORE=0` turns it off for
one run: every file is then a script again.

## For an addon

List the data files in the `.toc`, by their path in the addon's folder:

    ## X-DataStore: db\units.lua, db\items.lua

and load them as before. Each must be one assignment of constants, with a number for each record:

    pfDB["units"]["data"] = { [3] = { ["lvl"] = "24-25", ["coords"] = { { 23.8, 39.2, 10, 300 } } }, ... }

The client then reads the file as data and runs none of it. `pfDB["units"]["data"][3]` gives the
same table as ever, built when it is asked for. Other clients do not know the line and run the
file, so an addon that checks for `DataStore` works in both.

What differs from a plain table: `pairs(t)`, `next(t)` and `rawget` see an empty one.

| Function | |
|---|---|
| `DataStore.ids(t)` | a list of the ids, in order; nil when `t` is not a store |
| `DataStore.pairs(t)` | every id and record; `pairs(t)` for any other table |
| `DataStore.with(t, field, key)` | the ids of the records where `record[field][key]` is set, in order; `key` may be a list, any of which will do; nil when `t` is not a store |
| `DataStore.merge(base, over)` | puts the records of `over` in `base`; one that is `"_"` deletes base's |
| `DataStore.seal(t)` | the addon has changed all it will: of the records read from now on only the last few thousand are held on to |
| `DataStore.usage()` | the number of files held and their size in KB, outside Lua |
| `DataStore.version` | 1 |

Writing works: `t[3] = {...}` and `t[3] = nil` always, and a change inside a record (`t[3].lvl =
"60"`) until `seal`. After it, write the whole record back to keep such a change. After a merge, `base` and
`over` share no record: change `base`. Nothing is saved to disk.

## Safety

- An addon can only have its own files read, those in its own `.toc`, and only as they load. No
  function takes a file name, and none writes a file.
- A listed file is never run while it is read as data. The reader takes numbers, strings, `true`,
  `false`, tables and comments. Anything else (a name, a call, an operator, an escape in a string, `-0`)
  and the file is no data file: it runs as a script, as without the mod, and the log says why.
- Files over 64 MiB and tables nested deeper than 16 are left to Lua too.
- There is no cache on disk that another program could change.

The tests hold it to Lua's own result: each file taken must give the same records, with their
entries in the same `pairs` order, 20,000 damaged files included. For an installed pfQuest:

    PFQUEST=<AddOns folder> cargo test -p benilla-ui --lib datastore -- --include-ignored

## Licence

MIT, see `LICENSE`.
