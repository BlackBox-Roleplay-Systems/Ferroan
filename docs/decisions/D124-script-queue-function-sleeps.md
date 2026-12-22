# D124

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D124 | Script queue, function sleeps, and the `iw*` surface | Phlox is the reference. One queue of 64; `on_rez`, `state_entry`, `state_exit` and `timer` may pass it; `llMinEventDelay` queues; 15 ms after every throttled say, and the rest of Phlox's sleep table. Stage 2 includes the 85 `iw*` functions, on the SLua `iw` table. This amends D10 | YEngine's per-event queues, its say window and its sleeps are recorded and are not reproduced. Settled by the maintainer on 26 November 2026. P4.2, P4.10, P4.23 and P4.S27. [PHASE4-SCRIPTING.md](../plans/PHASE4-SCRIPTING.md) section 6, Q1, Q2 and Q6 |
