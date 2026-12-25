# benilla-nampower

[nampower](https://github.com/Emyrk/nampower)'s Lua surface for benilla-octo, built in the order
the installed addons call it (`octo/octo survey`).

| Surface | State |
|---|---|
| `GetUnitField(unit, "aura" / "auraApplications" / "health" / "maxHealth")` | done |
| `GetSpellRecField`, `GetSpellRec` (name, rank, manaCost, powerType, rangeIndex, stackAmount, spellFamily*, ...) | done (no `spellIconID` yet) |
| `GetSpellNameAndRankForId`, `GetSpellIdForName`, `GetSpellSlotTypeIdForName` | done |
| `GetNampowerVersion` (4.6.3, the version ported against) | done |
| The 48 `NP_*` settings as CVars (README defaults) | done; the queue windows and options (`app/queue.rs`), the two prevent-right-click options and the pet autocast one (`app/pet.rs`) act as the DLL's do |
| `NP_EnableEnhancedTooltips`: an item spell's cooldown, a proc's chance and its internal cooldown, added to spell text the tooltip expands | done (`app/tooltip.rs`) |
| `BUFF/DEBUFF_ADDED/REMOVED_SELF/OTHER` (aura slot diff each frame) | done (app half), untested in-game |
| `SPELL_START_*`, `SPELL_GO_*`, `SPELL_FAILED_OTHER`, `SPELL_DELAYED_*` | done (app half), untested in-game |
| `AURA_CAST_ON_SELF/OTHER` (base duration, cap status 0) | done (app half), untested in-game |
| Every SCRIPTS.md function (queue run when not casting and off the GCD; no network-timed queue) | done |

## Licence

MIT, see `LICENSE`. It is a port of nampower, whose own licence is in `LICENSE-nampower`.
