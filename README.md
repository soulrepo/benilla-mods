# benilla-auctionquerythrottle

A benilla-octo port of [AuctionQueryThrottle](https://github.com/brues-code/AuctionQueryThrottle)
(v1.2.0), which makes auction house searches fast.

The 1.12.1 client allows one browse query (`QueryAuctionItems`) every 5 seconds. Like the DLL,
this mod opens that throttle the moment the server's answer (`SMSG_AUCTION_LIST_RESULT`)
arrives, before the list fills. A query still arms the 5 seconds when it is sent, so no second
query leaves while one is out, and a lost answer still times out. Scanners page at round-trip
speed, with nothing to tune and no addon needed.

It has no Lua or app code of its own: the whole port is one core patch to the auction
list-result handler in `benilla-app` (`patches/`), with a test.

As the DLL's README says, servers that throttle auction queries themselves (Kronos, Capybara,
Ravencraft) still rate-limit; it helps on servers that leave the pacing to the client, such as
Octo.

GPL v3 or later, as the DLL is: see `LICENSE`.
