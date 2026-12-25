# benilla-octorealm

The Lua API changes OctoWoW's own client makes (its `WoW.exe` is Turtle's 1.18-based build),
which its interface files call. These aren't from any DLL mod. They're the client itself.

| Change | State |
|---|---|
| `GetAuctionSellItemInfo` returns `maxStack` and `link` as 7th and 8th values | done (the slot item's link and its record's maxStack) |

## Licence

MIT, see `LICENSE`.
