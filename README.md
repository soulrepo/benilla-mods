# benilla-unitxp

UnitXP_SP3 for benilla-octo: `UnitXP(command, ...)` over the stock `UnitXP(unit)`.

- `distanceBetween(u1, u2 [, meter])` with the mod's meters (ranged default, `meleeAutoAttack`,
  `AoE`, `chains`, `Gaussian`), `behind(u1, u2)`, `inSight(u1, u2)` (a ray through the world's
  collision, against the player), `unitPosition`, `cameraPosition`.
- `target` modes: `nearestEnemy`, `mostHP`, `worldBoss`, next/previous enemy in a cycle,
  considering distance, marked enemies, plus `rangeCone` / `farRange`.
- `version`, `nop`; the mod's other switches (FPS cap, camera, nameplates, combat text) are
  remembered and answered but change nothing yet.

The app half (`app/mod.rs`) publishes every nearby unit's position, facing, reach and line of
sight each frame; the UI half (`ui/mod.rs`, `ui/lua/unitxp.lua`) answers from that board.
Semantics follow grom's benilla-octo port (MIT OR Apache-2.0), `compat/unitxp.rs`.
