# benilla-nampower

[nampower](https://github.com/Emyrk/nampower)'s Lua surface for benilla-octo, built in the order
the installed addons call it (`octo/octo survey`).

| Surface | State |
|---|---|
| `GetUnitField(unit, "aura" / "auraApplications" / "health" / "maxHealth")` | done |
| `GetSpellRecField`, `GetSpellRec` (name, rank, manaCost, powerType, rangeIndex, stackAmount, spellFamily*, ...) | done (no `spellIconID` yet) |
| `GetSpellNameAndRankForId`, `GetSpellIdForName`, `GetSpellSlotTypeIdForName` | done |
| `GetNampowerVersion` | held back: addons switch on features (pfUI debuff tracking, DoiteAuras) by version, so it waits for the events and the spell queue |
| Spell queue, cast and aura events, `IsSpellInRange`, `QueueSpellByName` | todo |
