# benilla-superwow

[SuperWoW](https://github.com/balakethelock/SuperWoW)'s Lua surface, built into
[benilla-octo](../../benilla) as a mod. benilla has no `WoW.exe`, so it can't load
`SuperWoWhook.dll`. This mod rewrites what addons call instead.

- `ui/` is compiled into benilla-ui's script host (`crate::script::octo_mods::superwow`).
- `app/` (when present) is compiled into benilla-app.
- `patches/` holds the small hooks this mod needs in benilla's own files. `octo assemble` applies
  them, and `octo save-patches superwow` writes them back here after you edit them.
- `dll-snapshot.json` records the DLL this code was last ported against (`octo scan --accept`).

grom's [benilla-octo](https://octowow.st/git/grom/benilla-octo), `script/compat/superwow.rs`,
is the reference.

## Status

| Surface | State |
|---|---|
| `SUPERWOW_VERSION`, `SUPERWOW_STRING` (also on the login screens) | done |
| `SetAutoloot` (over autoLootDefault) | done |
| `Clickthrough` | stored only (the world pick ignores it yet) |
| `ImportFile`, `ExportFile` (in `benilla-config/Imports`, never the install) | done |
| `GetQuestIDForLogIndex`, `GetQuestLinkForLogIndex`, `GetQuestLinkForID` | done (log only) |
| GUID unit tokens (`0x...` in any unit function), `UnitExists` guid return | done (core patch 0001) |
| Unit ids `mark1`–`mark8` (core patch 0002) | done |
| Unit id `owner` | todo |
| `SpellInfo` | done (any spell in Spell.dbc) |
| `SetMouseoverUnit` (core patch 0003) | done |
| `CastSpellByName(spell, unit)` (cast on a unit or guid; Puppeteer) | done (clear target, cast, target the unit, restore) |
| GUID tokens with `target` hops (core patch 0004) | done |
| `UnitPosition` | partial (players only, z = 0) |
| `CursorPosition`, ... | todo |
| `UNIT_CASTEVENT` (START, CAST, FAIL, CHANNEL; not yet MAINHAND/OFFHAND swings) | done (app half), untested in-game |
| `RAW_COMBATLOG`, `CREATE_CHATBUBBLE` | todo |
