# benilla-unitxp

UnitXP_SP3 for benilla-octo: `UnitXP(command, ...)` over the stock `UnitXP(unit)`.

- `distanceBetween(u1, u2 [, meter])` with the mod's meters (ranged default, `meleeAutoAttack`,
  `AoE`, `chains`, `Gaussian`), `behind(u1, u2)`, `inSight(u1, u2)` (a ray through the world's
  collision), `unitPosition`, `cameraPosition`.
- `target` modes: `nearestEnemy`, `mostHP`, `worldBoss`, next/previous enemy in a cycle,
  considering distance, marked enemies, plus `rangeCone` / `farRange`.
- `version`, `nop`, `behindThreshold`, `timer` (arm, disarm, size: a global function called by
  name), `onEvent`, `notify`, `screenshot`, `weatherAlwaysClear`, `FPScap`/`backgroundFPScap`.
- The mod's other switches and numbers (camera, nameplates, combat text) answer as the mod does,
  with its defaults and bounds, but change nothing yet.
- `gameLocale` answers the client's locale index. `behind` turns a fighting creature to face its
  target when the two see each other, measured by the same chest-high ray as the player's sight.
  `version additionalInformation` answers "benilla port". `inSight` measures any two units at the
  call (the app's live read, core patch 0002), each pair kept 0.1 s as the mod's cache does.
- Not ported: `performanceProfile` (timings of the DLL's own hooks) and `debug` (a socket to an
  external Lua debugger).  `unitPosition` and `cameraPosition` are benilla's, not the mod's.

The app half (`app/mod.rs`) publishes every nearby unit's position, facing, reach and line of
sight each frame; the UI half (`ui/mod.rs`, `ui/lua/unitxp.lua`) answers from that board.
Semantics follow grom's benilla-octo port (MIT OR Apache-2.0), `compat/unitxp.rs`.

## In-game tests

`tests/ingame/` checks the commands against upstream's `dllmain.cpp` (values, bounds, defaults,
how many values each gives) and the world commands against a live wolf: distances and their
meters, `behind`, `inSight`, and the target modes. Run them from the octo tools with
`octo/ingame/run unitxp`.

## Licence

MIT, see `LICENSE`.
