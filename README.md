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
| `SetAutoloot` (its own switch, ORed into the loot byte as the DLL does) | done |
| `Clickthrough` (the world pick skips dead creatures with nothing to loot or skin) | done |
| `ImportFile`, `ExportFile` (in `benilla-config/Imports`, never the install) | done |
| `GetQuestIDForLogIndex`, `GetQuestLinkForLogIndex`, `GetQuestLinkForID` | done (log only) |
| GUID unit tokens (`0x...` in any unit function), `UnitExists` guid return | done (core patch 0001) |
| Unit ids `mark1`–`mark8` (core patch 0002) | done |
| Unit id suffix `owner` (`targetowner`, `0x…owner`) and `0x…pet` | done (core patch) |
| `SpellInfo` | done (any spell in Spell.dbc) |
| `SetMouseoverUnit` (core patch 0003) | done |
| `CastSpellByName(spell, unit)` (a unit or guid, `"1"`, `"0"`, `"click"`) | done (cast at the guid, target untouched) |
| GUID tokens with `target` hops (core patch 0004) | done |
| `UnitPosition` (any unit you can assist, real z) | done |
| `CursorPosition`, `GetMapBoundaries`, `GetMapPositionWorldLoc` (ground z) | done |
| `CanLootUnit`, `GetSpeed`, `GetWeaponEnchantID([unit])`, `UnitNameplate`, `TrackUnit`/`UntrackUnit` | done |
| `CombatLogAdd` (WoWCombatLog.txt / WoWRawCombatLog.txt in benilla-config/Logs) | done |
| Hooked stock functions: `UnitBuff`/`UnitDebuff` spell id (core patch), `UnitMana`/`UnitManaMax` druid mana, `GetSpellName` id, `GetActionText` kinds, `LootSlot(slot, force)`, `GetWeaponEnchantInfo(unit)`, `GetTradeSkillItemLink(i, 1)` | done |
| `SetRaidTarget(unit, i, local)`, `frame:GetName(1)` | done |
| `GetSoundDevices`, `GetNumSoundDrivers`, `GetLoadedSoundDriver`, `GetSoundDriverName` (the output devices) | done |
| CVars `LootSparkle`, `HealingText`, `SelectionCircleStyle`, `NameplateMotion`, `BackgroundSound` | done |
| `UNIT_CASTEVENT` (START, CAST, CHANNEL at the go, FAIL, MAINHAND/OFFHAND swings; target "" unless held) | done, tested in-game |
| `RAW_COMBATLOG` (and combat lines naming a pet or guardian "Name (Owner)"), `CREATE_CHATBUBBLE` | done (core patch) |

## In-game tests

`tests/ingame/` holds the in-game tests: a headless client logs in to a local vmangos and checks
the functions, unit tokens, events and CVars above against a live world. Run them from the octo
tools with `octo/ingame/run superwow` (see `octo/ingame/README.md` there).

## Licence

MIT, see `LICENSE`.
