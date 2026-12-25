# benilla-tweaks

A benilla-octo mod for our own changes to the client: the ones that leave what the 1.12.1 client
does, and so have no place in Benilla itself. Each has a CVar, and is off until it is set: without
it the client behaves as 1.12.1.

Link it into a checkout with `octo/octo mod-add <this folder>`.

## tweakPacketBudget

How many milliseconds of a frame the server's packets may take, addon events included. 0, the
default, is without limit, as in 1.12.1.

    /console tweakPacketBudget 2

In a raid the server's updates come in bursts, and 1.12.1 handles all that has arrived before it
draws the next frame, so a burst is a long frame. With a budget, what does not fit runs in the
next frames.

- Everything still runs, once, and in the order the server sent it.
- Nothing waits longer than 0.1 s, however busy it gets: a burst the budget cannot keep up with is
  spread evenly over that time.
- Your own casts, channels, knockbacks, teleports and speed changes never wait, nor does anything
  ahead of them in the queue.
- Logging out, a disconnect and a change of map run the whole queue at once.
- A big update about many units' health, auras and so on is handled four units at a time, as if
  the server had sent several small ones.

Measured in a 40-player Molten Core fight, three runs of a minute each, off against 2:

| | off | 2 |
|---|---|---|
| frames of 20 ms or longer | 3.6 to 4.9 % | 1.3 to 3.3 % |
| frames of 33 ms or longer, a minute | 22 to 35 | 8 to 12 |
| 99th percentile frame | 27 to 30 ms | 21 to 24 ms |
| mean frame | 11.8 to 12.7 ms | 11.7 to 13.2 ms |

About a fifth of the frames then leave something over, which waits 16 ms as a rule, 60 ms at the
95th percentile and 86 ms at most. It does not raise the mean frame rate: the same work is spread.

What you may notice: in a burst, another player's health bar, cast or combat log line can show a
few frames later than it would have.

`WOW_PACKET_BUDGET=<ms>` sets it for one run. A span trace (`WOW_SPAN_TRACE`) then counts
`packets held` and `packets held ms`, the events left over by each frame and the age of the oldest.

## Licence

MIT, see `LICENSE`.
