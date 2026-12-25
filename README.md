# benilla-errorlog

A benilla-octo mod that logs every Lua error the interface raises, including on the login screens.

- It appends to `benilla-config/Logs/lua-errors.log`, with the error, its stack and a repeat count.
  Each launch starts with a `==== benilla started ====` line.
- It also prints one line per error to the client's output, so the error lands in
  `octo/out/logs/errors.log` as well (`octo/octo logs`).
- Repeats are counted. A repeated error is only written again at the 10th, 100th and so on.
- It always passes the error on to the handler that was there before, so Benilla's in-game
  script log and the stock error dialog keep working.

## Licence

MIT, see `LICENSE`.
