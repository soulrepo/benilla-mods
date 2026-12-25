# benilla-mods

Mods for [benilla](https://github.com/samwhosung/benilla), a WoW 1.12.1 client in Rust, that let it play on OctoWoW with the addons made for it. Each mod is on its own branch, with its own README.

| Branch | What it is |
|---|---|
| `superwow` | [SuperWoW](https://github.com/balakethelock/SuperWoW)'s Lua functions |
| `nampower` | [nampower](https://github.com/Emyrk/nampower)'s Lua functions and events |
| `unitxp` | UnitXP_SP3's Lua functions |
| `classicapi` | ClassicAPI's Lua functions, frames and templates |
| `auctionquerythrottle` | AuctionQueryThrottle |
| `octorealm` | the OctoWoW client's own API changes |
| `errorlog` | a log of every Lua error with its stack |
| `datastore` | addon databases kept outside Lua memory, for the [pfQuest](https://github.com/soulrepo/pfQuest) and [pfQuest-turtle](https://github.com/soulrepo/pfQuest-turtle) forks; [DataStore](https://github.com/soulrepo/DataStore) is the same for the original client |
| `tweaks` | changes that leave 1.12.1 behaviour, all off by default |

The mods are ports: they contain no DLL. The `embed` folder of `classicapi` holds files of ClassicAPI, under its GPL-3.0 licence (`embed/LICENSE`).

## Licence

Each branch has its own `LICENSE`: MIT, except `classicapi` and `auctionquerythrottle`, which are GPL v3 or later as the originals are. `nampower` also carries the licence of the original.
