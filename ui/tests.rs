use super::{parse, store};
use crate::script::{AddOnInfo, UiScript};

/// `ALL(t)` writes a table out whole, ids in order and each record's entries as `pairs` walks
/// them; `RUN` holds the plain table a script made, `KEPT` the store.
const DUMP: &str = r#"
    local function dump(v)
        if type(v) == 'number' then return string.format('%.17g', v) end
        if type(v) ~= 'table' then return type(v) .. ':' .. tostring(v) end
        local s = '{'
        for k, w in pairs(v) do s = s .. dump(k) .. '=' .. dump(w) .. ';' end
        return s .. '}'
    end
    function ALL(t)
        local ids, out = {}, {}
        for id in DataStore.pairs(t) do table.insert(ids, id) end
        table.sort(ids)
        for _, id in ipairs(ids) do table.insert(out, id .. ' ' .. dump(t[id])) end
        return table.concat(out, '\n')
    end
    function NEW() DB = { u = {}, o = {} } end
    NEW()
"#;

fn script() -> UiScript {
    let s = UiScript::new().unwrap();
    s.run(DUMP).unwrap();
    s
}

fn as_store(s: &UiScript, src: &str) {
    let file = parse::file(src.as_bytes()).unwrap();
    assert!(store::assign(s.lua(), file).unwrap());
}

fn all(s: &UiScript, table: &str) -> String {
    let whole: mlua::String = s.lua().load(format!("return ALL({table})")).eval().unwrap();
    // One character a byte, for a record's text need not be UTF-8.
    whole.as_bytes().iter().map(|&b| char::from(b)).collect()
}

const UNITS: &str = r#"-- a comment
DB["u"]["data"] = {
  [3] = { ["coords"] = { [1] = { 23.8, 39.2, 10, 300 }, [2] = { -0.5, .25, 1e3, 0.1234567 }, }, ["lvl"] = "24-25" },
  [4] = "_", [7] = {}, [9] = { ["fac"] = 'AH'; ["U"] = { [1046] = 0.02, [5] = 1, [12] = 3 }, ["on"] = true, ["off"] = false },
  [12] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, "ten", { 11 } }, -- the end
  [-5] = { ["lvl"] = "café" }, [7] = { ["again"] = 1 },
}
"#;

#[test]
fn a_store_reads_as_the_table_the_script_makes() {
    let s = script();
    s.run(UNITS).unwrap();
    s.run("RUN = DB.u.data").unwrap();
    let ran = all(&s, "RUN");
    assert!(ran.contains("23.8") && ran.lines().count() == 6, "{ran}");
    as_store(&s, UNITS);
    s.run("assert(DB.u.data ~= RUN and type(DB.u.data) == 'table' and next(DB.u.data) == nil)")
        .unwrap();
    assert_eq!(all(&s, "DB.u.data"), ran);
    s.run("assert(DB.u.data[99] == nil and DB.u.data.x == nil and DB.u.data[3.5] == nil and DB.u.data['3'] == nil)")
        .unwrap();
}

#[test]
fn anything_but_constants_is_refused() {
    for src in [
        "",
        "DB",
        "DB = 5",
        "DB = {",
        "DB = {} x = 1",
        "DB = {} os.exit()",
        "local DB = {}",
        "return {}",
        "f()",
        "DB = { [1] = f() }",
        "DB = { [1] = x }",
        "DB = { [1] = 1 + 1 }",
        "DB = { [1] = nil }",
        "DB = { [1] = function() end }",
        "DB = { [1] = \"a\" .. \"b\" }",
        "DB = { [1] = \"\\n\" }",
        "DB = { [1] = \"a\nb\" }",
        "DB = { [1] = [[a]] }",
        "DB = { [1] = 0x10 }",
        "DB = { [1] = 1e999 }",
        "DB = { [1] = 1.2.3 }",
        "DB = { [1] = - }",
        "DB = { [1] = -0 }",
        "DB = { [1] = -.0e3 }",
        "DB = { 1, 2 }",
        "DB = { [1] = { 1, [2] = 3 } }",
        "DB = { [\"a\"] = 1 }",
        "DB = { [1.5] = 1 }",
        "DB = { [1] = 2 [3] = 4 }",
        "DB = { [1] = { a = 1 } }",
        "DB = { [1] = {} } --[[ x ]]",
        "DB[x] = {}",
        "DB[1] = {}",
        "DB:f{}",
        "DB, x = {}",
        "DB = { [1] = \"open }",
        "DB = { [99999999999] = 1 }",
        "\0",
        "DB = {}\0",
    ] {
        assert!(parse::file(src.as_bytes()).is_err(), "taken: {src:?}");
    }
    let deep = |n: usize| format!("DB = {{ [1] = {}{} }}", "{".repeat(n), "}".repeat(n));
    assert!(parse::file(deep(16).as_bytes()).is_ok());
    assert!(parse::file(deep(17).as_bytes()).is_err());
    assert!(parse::file(deep(1_000_000).as_bytes()).is_err());
}

/// Each way to write a number gives the double the script gives.
#[test]
fn a_number_reads_as_the_script_reads_it() {
    let s = script();
    let mut texts: Vec<String> = [
        "0",
        "00",
        "007",
        "1.",
        ".5",
        "-.5",
        "- 5",
        "0.0001",
        "0.00001",
        "999999999",
        "1000000000",
        "2147483648",
        "99999.9999",
        "123456.7891",
        "1e3",
        "1E-3",
        "-2.5e+2",
        "0.1234567890123456789",
        "4.35",
        "1.005",
    ]
    .map(String::from)
    .to_vec();
    let mut n: i64 = 1;
    for i in 0..60_000 {
        n = (n * 48_271) % 2_147_483_647;
        let digits = (n % 10_i64.pow(1 + i % 9)).to_string();
        let digits = format!("{digits:0>5}");
        let point = digits.len() - (i as usize / 9) % 5;
        texts.push(format!("{}.{}", &digits[..point], &digits[point..]));
    }
    let list = texts.join(", ");
    s.run(&format!("RUN = {{ {list} }}")).unwrap();
    as_store(
        &s,
        &format!("DB[\"u\"][\"data\"] = {{ [1] = {{ {list} }} }}"),
    );
    s.run(
        "local l = DB.u.data[1] assert(table.getn(l) == table.getn(RUN) and table.getn(l) > 60000) \
         for i, v in ipairs(RUN) do if l[i] ~= v or 1 / l[i] ~= 1 / v then error(i .. ' ' .. 1 / v .. ' ' .. 1 / l[i]) end end",
    )
    .unwrap();
}

/// A sealed store holds the last records it built, and lets go of the ones before.
#[test]
fn a_sealed_store_holds_a_bounded_number_of_records() {
    let s = script();
    let mut src = String::from("DB[\"u\"][\"data\"] = {");
    for id in 1..=20_000 {
        src += &format!("[{id}] = {{ {} }},", "7, ".repeat(50));
    }
    as_store(&s, &(src + "}"));
    s.run(
        r#"
        local t = DB.u.data
        DataStore.seal(t)
        local seen = setmetatable({}, { __mode = 'k' })
        for id = 1, 20000 do assert(table.getn(t[id]) == 50) seen[t[id]] = id end
        collectgarbage()
        local n, low = 0, 20000
        for _, id in pairs(seen) do n = n + 1 low = math.min(low, id) end
        assert(n > 2000 and n < 6000 and low == 20001 - n, n .. ' from ' .. low)
        "#,
    )
    .unwrap();
}

/// Damaged files: none panics, and each that is still taken reads as the script would.
#[test]
fn a_damaged_file_is_refused_or_reads_as_the_script_does() {
    let s = script();
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let odd = b"{}[]=,;\"'-.0123456789eE _\\\n\0xXtf\xff";
    let (mut taken, mut refused) = (0, 0);
    for _ in 0..20_000 {
        let mut b = UNITS.as_bytes().to_vec();
        for _ in 0..1 + roll(3) {
            if b.is_empty() {
                break;
            }
            let at = roll(b.len());
            match roll(5) {
                0 => drop(b.remove(at)),
                1 => b.insert(at, odd[roll(odd.len())]),
                2 => b[at] = odd[roll(odd.len())],
                3 => {
                    let to = (at + roll(40)).min(b.len());
                    drop(b.drain(at..to));
                }
                _ if roll(8) == 0 => b.truncate(at.max(1)),
                _ => b[at] ^= 1 << roll(8),
            }
        }
        let Ok(file) = parse::file(&b) else {
            refused += 1;
            continue;
        };
        if file.path != [&b"DB"[..], b"u", b"data"] {
            continue;
        }
        taken += 1;
        s.run("NEW()").unwrap();
        crate::script::execute_buffer(s.lua(), &b, "@x", |_| {})
            .unwrap_or_else(|e| panic!("taken, but Lua says {e}: {}", String::from_utf8_lossy(&b)));
        let ran = all(&s, "DB.u.data");
        s.run("NEW()").unwrap();
        assert!(store::assign(s.lua(), file).unwrap());
        assert_eq!(all(&s, "DB.u.data"), ran, "{}", String::from_utf8_lossy(&b));
    }
    assert!(
        taken > 1000 && refused > 1000,
        "{taken} taken, {refused} refused"
    );
}

#[test]
fn a_store_keeps_what_is_written_and_forgets_what_is_only_read() {
    let s = script();
    as_store(&s, UNITS);
    s.run(
        r#"
        local t = DB.u.data
        t[3].lvl = '60'  t[4] = nil  t[100] = { new = 1 }  t.name = 'x'
        collectgarbage()
        assert(t[3].lvl == '60' and t[3] == t[3] and t[4] == nil and t[100].new == 1 and t.name == 'x')
        t[4] = 'back' assert(t[4] == 'back') t[4] = nil assert(t[4] == nil)
        t[100] = nil assert(t[100] == nil)
        DataStore.seal(t)
        assert(t[9] == t[9] and t[9].fac == 'AH')
        t[9] = { fac = 'H' } collectgarbage() assert(t[9].fac == 'H')
        assert(t[3].lvl == '60')
        assert(not pcall(function() t[nil] = 1 end))
        assert(getmetatable(t) == false and not pcall(setmetatable, t, {}))
        "#,
    )
    .unwrap();
}

const TURTLE: &str = r#"DB["u"]["turtle"] = { [3] = "_", [4] = { ["U"] = { [8] = 1 } }, [9] = { ["U"] = { [5] = 2 } }, [12] = { ["x"] = 1 }, [50] = { ["U"] = { [5] = 9 } }, [60] = "_" }"#;

/// `merge` leaves what the addon's own loop over plain tables leaves, whichever of the two is a
/// store, with changes made to either before it.
#[test]
fn a_merge_is_the_loop_over_two_tables() {
    let before = "local b, o = DB.u.data, DB.u.turtle \
        b[12].y = 5 b[7] = nil b[4] = nil b[200] = { a = 1 } \
        o[9].U[77] = 1 o[12] = nil o[7] = '_' o[50] = nil o[70] = { z = 1 } o[-5] = '_' o[4].q = 1";
    let after = "local b = DB.u.data b[50] = { late = 1 } b[9].z = 2 b[4] = nil";
    let plain = {
        let s = script();
        s.run(UNITS).unwrap();
        s.run(TURTLE).unwrap();
        s.run(before).unwrap();
        s.run("for k, v in pairs(DB.u.turtle) do if v == '_' then DB.u.data[k] = nil else DB.u.data[k] = v end end")
            .unwrap();
        let merged = all(&s, "DB.u.data");
        s.run(after).unwrap();
        (merged, all(&s, "DB.u.data"))
    };
    for (base, over) in [(true, true), (true, false), (false, true), (false, false)] {
        let s = script();
        for (store, src) in [(base, UNITS), (over, TURTLE)] {
            if store {
                as_store(&s, src);
            } else {
                s.run(src).unwrap();
            }
        }
        s.run(before).unwrap();
        s.run("DataStore.merge(DB.u.data, DB.u.turtle)").unwrap();
        // A table's own `pairs` order follows its history, so ids alone are ordered by `ALL`.
        assert_eq!(all(&s, "DB.u.data"), plain.0, "{base} {over}");
        s.run(after).unwrap();
        assert_eq!(all(&s, "DB.u.data"), plain.1, "{base} {over}");
        s.run("assert(not pcall(DataStore.merge, DB.u.data, DB.u.data))")
            .unwrap();
    }
}

#[test]
fn with_finds_the_records_a_loop_finds() {
    let s = script();
    as_store(&s, UNITS);
    as_store(&s, TURTLE);
    s.run(
        r#"
        DB.u.data[7] = { U = { [5] = 1 } }
        DataStore.merge(DB.u.data, DB.u.turtle)
        for _, key in ipairs({ 5, 8, 1046, 1, 99 }) do
            local loop = {}
            for id, r in DataStore.pairs(DB.u.data) do if type(r) == 'table' and r.U and r.U[key] then table.insert(loop, id) end end
            assert(table.concat(loop, ' ') == table.concat(DataStore.with(DB.u.data, 'U', key), ' '), key)
        end
        assert(table.concat(DataStore.with(DB.u.data, 'U', 5), ' ') == '7 9 50')
        assert(table.concat(DataStore.with(DB.u.data, 'U', { 1046, 5, 5, 'x' }), ' ') == '7 9 50')
        assert(table.concat(DataStore.with(DB.u.data, 'U', { 1, 5, 8 }), ' ') == '4 7 9 50')
        assert(table.getn(DataStore.with(DB.u.data, 'U', {})) == 0)
                assert(DataStore.with({}, 'U', 5) == nil and DataStore.ids({}) == nil)
        "#,
    )
    .unwrap();
}

/// Keys written in every way a number can be, and listed values.
#[test]
fn with_finds_a_key_however_it_is_written() {
    let s = script();
    as_store(
        &s,
        r#"DB["u"]["data"] = { [1] = { ["U"] = { [1e3] = 1 } }, [2] = { ["U"] = { [1000.0] = 1 } },
        [3] = { ["U"] = { [1000] = { 1, { 2 } }, ["1000"] = true } }, [4] = { ["U"] = { 7, 8, 9 } },
        [5] = { ["U"] = { [-3] = 1, [2.5] = false } }, [6] = { ["U"] = { ["2.5"] = 1 } },
        [7] = { ["U"] = 1000 }, [8] = "U", [9] = { [1000] = 1 }, [10] = { ["U"] = { [3000000000] = 1 } } }"#,
    );
    s.run(
        r#"
        local function has(k) return table.concat(DataStore.with(DB.u.data, 'U', k), ' ') end
        for _, t in ipairs({ { 1000, '1 2 3' }, { 3, '4' }, { 4, '' }, { 0, '' }, { -3, '5' }, { 2.5, '5' },
            { 3000000000, '10' }, { { 2.5, 2, 1000 }, '1 2 3 4 5' }, { 1 / 0, '' }, { 0 / 0, '' }, { '1000', '' } }) do
            assert(has(t[1]) == t[2], tostring(t[1]) .. ': ' .. has(t[1]))
        end
        "#,
    )
    .unwrap();
}

/// Only a file its own addon lists is taken, and a listed file with code in it runs.
#[test]
fn an_addon_opts_in_file_by_file() {
    let root = std::env::temp_dir().join(format!("benilla-datastore-{}", std::process::id()));
    let mut s = script();
    let mut rows = Vec::new();
    for (name, list) in [
        (
            "Listed",
            Some("db\\a.lua, DB/code.lua, ..\\Other\\db\\a.lua"),
        ),
        ("Other", None),
    ] {
        let dir = root.join(name).join("db");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.lua"), format!("{name}_a = {{ [1] = {{ 5 }} }}")).unwrap();
        std::fs::write(dir.join("b.lua"), format!("{name}_b = {{ [1] = {{ 5 }} }}")).unwrap();
        std::fs::write(
            dir.join("code.lua"),
            format!("{name}_code = {{ [1] = 2 + 3 }}"),
        )
        .unwrap();
        rows.push(AddOnInfo {
            name: name.into(),
            interface: 11200,
            enabled: true,
            load_on_demand: true,
            directives: list
                .map(|l| ("X-DataStore".to_owned(), l.to_owned()))
                .into_iter()
                .collect(),
            files: vec![
                "db\\a.lua".into(),
                "db\\b.lua".into(),
                "db\\code.lua".into(),
            ],
            ..Default::default()
        });
    }
    s.register_addons(rows, Some(root.clone()), None, None);
    s.run(
        "assert(LoadAddOn('Listed') and LoadAddOn('Other')) \
         assert(DataStore.ids(Listed_a) and Listed_a[1][1] == 5) \
         assert(not DataStore.ids(Listed_b) and Listed_b[1][1] == 5 and Listed_code[1] == 5) \
         assert(not DataStore.ids(Other_a) and Other_a[1][1] == 5)",
    )
    .unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

/// Every record of an installed pfQuest, alone and merged: `PFQUEST=<AddOns folder>`.
#[test]
#[ignore = "reads an installed pfQuest"]
fn pfquests_own_files_read_as_the_script_makes_them() {
    let root = std::path::PathBuf::from(std::env::var_os("PFQUEST").expect("PFQUEST"));
    for db in ["units", "objects", "items", "refloot"] {
        let (plain, stores) = (script(), script());
        for s in [&plain, &stores] {
            s.run("pfDB = { units = {}, objects = {}, items = {}, refloot = {} }")
                .unwrap();
        }
        let mut text = 0;
        for file in [
            format!("pfQuest/db/{db}.lua"),
            format!("pfQuest-turtle/db/{db}-turtle.lua"),
        ] {
            let src = std::fs::read(root.join(file)).unwrap();
            text += src.len();
            let at = std::time::Instant::now();
            crate::script::execute_buffer(plain.lua(), &src, "@x", |_| {}).unwrap();
            let ran = at.elapsed();
            let at = std::time::Instant::now();
            let file = parse::file(&src).unwrap();
            println!(
                "{db}: run {ran:?}, read {:?}, {} KB kept",
                at.elapsed(),
                file.blob.bytes() / 1024
            );
            assert!(store::assign(stores.lua(), file).unwrap());
        }
        for t in ["data", "data-turtle"] {
            let t = format!("pfDB['{db}']['{t}']");
            assert!(all(&plain, &t) == all(&stores, &t), "{t}");
        }
        for s in [&plain, &stores] {
            s.run(&format!(
                "DataStore.merge(pfDB['{db}'].data, pfDB['{db}']['data-turtle'])"
            ))
            .unwrap();
        }
        let t = format!("pfDB['{db}'].data");
        let merged = all(&plain, &t);
        assert!(merged == all(&stores, &t), "{t}");
        println!(
            "{db}: {} records the same, from {} KB of text",
            merged.lines().count(),
            text / 1024
        );
    }
}
