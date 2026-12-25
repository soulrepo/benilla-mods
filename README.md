# benilla-classicapi

[ClassicAPI](https://github.com/brues-code/ClassicAPI) for benilla-octo. ClassicAPI brings the
later clients' API back to 1.12. That's thousands of names, so this mod grows by what your own
addons call (`octo/octo survey` ranks them), not by porting the whole DLL.

| Surface | State |
|---|---|
| `C_Timer.After`, `NewTimer`, `NewTicker` | done (Lua) |
| `UnitGUID`, `UnitClassBase`, `UnitRaceBase` | done |
| `Frame:SetAttribute`, `SetAttributeNoHandler`, `ClearAttribute`, `GetAttribute`, with the `type*` click dispatch (target, assist, focus, spell, item, macro, action, pet, click, menu) and the `unit` hover as mouseover | done |
| `GetSpellInfo`, `GetSpellLink`, `IsPassiveSpell`, `FindSpellBookSlotByID` (an id, a link, a book name, or a book slot) | done, as v1.23.9's `spell/Info.cpp`: 10 values, the caster's cost, cast time and range (live from the app, core patch 0032), the weapon or made item's icon |
| String methods `("x"):match()` (VM patch 0002), `select`, `string.match`, `string.gmatch` | done |
| Lua 5.1 syntax (`#`, `...`, `%`) | done (parser patches 0001, 0003; `...` in a file is the addon name and a private table) |
| Script handlers called as `handler(self, ...)` (OnEvent: `self, event, ...`); `HookScript` | done |
| Tooltip scripts `OnTooltipSetItem/Unit/Spell`; `GameTooltip:GetItem()`, `GetUnit()` | done (emulated over the 1.12 setters) |
| `C_CreatureInfo`, `LOCALIZED_CLASS_NAMES_*`, `C_DateAndTime`, `C_Spell` (info table, names, both icons, links, ranks) | done |
| Mixins, `EventRegistry`, `CallbackRegistryMixin`, `hooksecurefunc`, `strsplit`/`strjoin`/`strtrim`, `IsLoggedIn`, `IsInRaid` | done |
| Frame `SetSize`, `SetResizeBounds`, `RegisterUnitEvent`/`RegisterGUIDEvent` (unfiltered) | done |
| Later-client XML (core patch), ScrollBox lists, scroll bars, menus and dropdowns, search box, Cooldown, animation groups: pfUI's config window | done (untested in-game) |
| Bar fills as ClassicAPI lays them out (a region on the bar texture rides the fill): `SetReverseFill`, `SetRotatesTexture`, `SetFillStyle`, atlas bars, and their XML attributes | done |
| Position animations that move the draw: Translation, Scale, Rotation, Path; `VertexColor`, `FlipBook`, texture coordinates; `Restart`, `SetPlaying`, speed multiplier | done |
| `SetClipsChildren`, `SetAlphaGradient`, `SetHorizTile`/`SetVertTile`, `SetClampRectInsets`, `SetMaxLines`, `GetUTF8CursorPosition` | done |
| `SetMouseClickEnabled`, `SetMouseMotionEnabled`, `SetPassThroughButtons` | done; `SetPropagateMouseClicks` todo |
| `SetIgnoreParentAlpha`, `SetIgnoreParentScale`, `SetPropagateKeyboardInput` | accepted, no effect |
| Structured combat log (`CombatLog*`, `COMBAT_LOG_EVENT(_UNFILTERED)`, filters, `C_DeathRecap`, the Classic Era log file), pfUI's combat log module | done: every line the server reports, interrupts, drains, extra attacks, summons, resurrections, durability loss and insta-kills included; `CombatLogGet/SetRetentionTime` |
| Encounters: `boss1`-`boss5` (core patch), `INSTANCE_ENCOUNTER_ENGAGE_UNIT`, `ENCOUNTER_START`/`END` log lines, `C_InstanceEncounter` boss list | done: a boss is a world boss or a listed creature, as upstream |
| `C_FriendList`, with friend notes (`friendlist/`; one notes file per character); `C_Container.GetContainerItemID` | done (`ui/friends.rs`, `app/friends.rs`) |
| `C_Spell.GetSpellEffectInfo`, `C_SpellBook.GetPlayerSpellsByAura`, `GetSpellBonusHealing`, `C_Item.GetStackCount`, `GameTooltip:GetSpell`, `C_ChatBubbles.GetAllChatBubbles` | done |
| `FACTION_STANDING_CHANGED`, `PLAYER_LEVEL_CHANGED` | done |
| `SetRotation`, `GetRotation`, `IsMouseOver` on textures and strings; `PlayerModel:SetDisplayInfo` | done; the XML rotation attributes todo |
| `UpdateAddOnMemoryUsage`, `GetAddOnMemoryUsage` | done (`ui/memory.rs`): charged by the code that runs, so what the stock UI makes for an addon isn't counted as the addon's |
| `C_Map`: zone reads, overlays, the map tree, art, area triggers, `GetBestMapForUnit`, positions, the user waypoint | done |
| `C_Reputation` by faction ID, `FactionData` tables, `GetFactionIDByIndex`, `GetFactionInfoByID`, `GetFactionParentID` | done |
| `C_UnitAuras` (its `UnitAura`, `UnitBuff`, `UnitDebuff` included): real durations and casters, the aura data tables, filling a caller's table, duration rules (with `requiredSpellID`) | done, as upstream's aura layer |
| `## LoadSavedVariablesFirst` (core patch) | done |
| `C_Item`, `C_NamePlate`, `C_LossOfControl` | partial / todo |
| Bindings: `SetBindingClick`, `SetBindingSpell`, `SetBindingItem`, `SetBindingMacro`, mouse wheel and extra buttons, `AnyUp`/`AnyDown` clicks | done |
| Modified clicks: `IsModifiedClick`, `GetModifiedClick`, `SetModifiedClick` | done; a changed one lasts for the session (not saved) |
| Profession links: `GetTradeSkillListLink`, `GetCraftListLink`, `IsTradeSkillLinked`, `IsCraftLinked`, and `trade:` links opening the linker's recipes | done |
| Record loads (`cache/QueryLoad.cpp`): `C_Item.RequestLoadItemData(ByID)`, `C_CreatureInfo.RequestLoadCreatureByID`, `C_GameObjectInfo.RequestLoadGameObjectByID`, `C_Spell.RequestLoadSpellData`, with their `*_DATA_LOAD_RESULT` events and `GET_ITEM_INFO_RECEIVED` | done (`app/loads.rs`, `ui/loads.rs`) |
| Event callbacks (`RegisterEventCallback` and the unit and frame forms), `C_FunctionContainers` | done (`ui/lua/calls.lua`) |
| `GROUP_JOINED`, `GROUP_FORMED`, `GROUP_LEFT`, `GROUP_ROSTER_UPDATE` (`group/Membership.cpp`, `group/RosterUpdate.cpp`) | done (`ui/lua/group.lua`) |
| `C_Spell.GetSpellDescription`, `DoesSpellExist`; `C_MountJournal`; `C_PlayerInfo.GetDisplayID`; `C_CVar.Get/SetCVarBitfield`; `TargetNearestEnemyPlayer`/`FriendPlayer`; `CancelSpellByName`; `GetFramesRegisteredForEvent`, `GetCurrentKeyBoardFocus`, `GetCursorDelta`, `GetSheathState` | done |

## In-game tests

`tests/ingame/` runs ClassicAPI's functions in a logged-in client and checks them against
upstream v1.23.9: `GetSpellInfo`'s 10 values and argument shapes, `C_Spell`, units, containers,
the Lua 5.1 layer and `C_Timer`, mixins and registries, attributes and the click dispatch, frame
scripts and tooltips. `surface.lua` counts how many of upstream's 947 functions the port answers
and lists the rest. The aura readers' gaps are reported, not checked. Run them from the octo tools
with `octo/ingame/run classicapi`. One session holds about 120 KB of tests and
the whole suite is past that, so name the files in three runs, such as `octo/ingame/run classicapi
units v1245 addonneeds`.

## pfUI

OctoWoW's pfUI (brues-code's fork) is built on ClassicAPI. Its plain `pfUI.toc` only loads a
"ClassicAPI is missing" notice, and the real addon loads from `pfUI_Turtle.toc` through the
DLL's TOC redirect (core patch). That puts most of ClassicAPI's Lua layer on pfUI's load path.
This mod ports it from grom's `classic_api/lua/*.lua` (MIT OR Apache-2.0) and fixes pfUI's load
errors one by one with `octo/octo survey --probe pfUI`.

## ClassicAPI's own Lua (embed/AddOns/!!!ClassicAPI)

ClassicAPI (GPLv3, https://github.com/brues-code/ClassicAPI) ships its Util, FrameXML, Menu,
Settings and AddOn list code as an embedded addon. A copy is in `embed/AddOns/!!!ClassicAPI`,
loaded before the player's addons (core patch: mods may ship addons). The C functions it calls
are answered by this mod's Rust and Lua (`ui/lua/capi_*.lua` are generated from ClassicAPI's C++
data). Local edits to the copy, to redo when updating it:
- `Menu/Compositor.lua`: the original metatable's `__index` may be a table here.
- `Options/Panel.lua`: AddKeybinding skips an action this client has no binding for.
- `Bindings.xml` (new): FOCUSTARGET, TARGETFOCUS, INTERACTTARGET, INTERACTMOUSEOVER and AOELOOT, which the DLL splices into the engine's bindings.
- `Textures/`: ClassicAPI's embedded textures, served ahead of the install. The three with a
  1024-texel side (Options, 128RedButton, UI-Background-Rock) are halved to TGA: 1.12's texture
  path makes no texture of 1024 or more.
- `ClassicAPI_DamageMeter` (the DLL's load-on-demand meter window), with `Dependencies: !!!ClassicAPI`
  added to its TOC. Its data, `C_DamageMeter`, is counted in Lua (`ui/lua/damagemeter.lua`).
- `ModelScene` and its actors are engine work here: `ui/modelscene.rs`, `ui/lua/modelscene.lua` and
  the core's `portrait/octo_scene.rs`. The replay engine's calls (terrain, water, movers, decals,
  overhead names, positional sounds) check their arguments and do nothing.
- `ClassicAPI_DebugTools` and `ClassicAPI_EventTrace` (the load-on-demand tools `/dump`, `/fstack`,
  `/profiler` and `/etrace` load), with `Dependencies: !!!ClassicAPI` added to their TOCs. The
  profiler's CPU counts read 0: the DLL times calls through Lua's debug hook, which this port does
  not have (`ui/lua/apis.lua`). `GameTooltip:SetFrameStack` is Lua (`ui/lua/compat.lua`), without
  the SOURCE lines. `ClassicAPI_Replay` (`/replay`, the 3D combat-log playback), its
  `C_CombatLogReplay` and the movement log it reads are not ported.
- `C_APIDocumentation` answers from `ui/apidoc.txt`, written by `tools/apidoc.py` from ClassicAPI's
  source; run it again when updating. `tests/ingame/surfaceall.lua` checks every name in it.
- Speech (`ui/tts.rs`) needs `espeak-ng` or `espeak`. The gamepad functions answer as with no
  gamepad connected. `C_Login` keeps no saved logins.
- The action camera (`test_camera*`, `CameraFollow*`) is settings only: the camera does not use them.
- `Util/EquipmentSets.lua` (new): `C_EquipmentSet`, kept in the SavedVariablesPerCharacter
  `ClassicAPI_EquipmentSets` (the DLL writes its own WTF file); listed in the TOC.

## Licence

GPL v3 or later, as ClassicAPI is: see `LICENSE`.
