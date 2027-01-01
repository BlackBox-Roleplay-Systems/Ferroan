# A physical linkset on the region border reads its post-step spin as zero or as its own value

## Location

**Not yet traced to a line.** Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`, in the Jolt module the physics oracles run ([REFERENCES.md](../REFERENCES.md), the `OpenSim-Tranquillity-jolt` row). What is measured is under *The observation*; the C# statement that writes the zeros is not witnessed and this entry does not claim one.

The candidate sites, each read in the pinned tree, none of them shown to be the writer:

- `JoltPrim.cs` 701-702 — the step drain's guard, `if (_away != Away.None || !_body.IsValid) return;`, which returns before any of the three writers below.
- `JoltPrim.cs` 721 — `_rotationalVelocity = newAngVel;`, the in-region branch of the same drain.
- `JoltPrim.cs` 776-792 — `KeepAtBorder`: clamps X and Y into `[BorderKeepMargin, RegionSize - BorderKeepMargin]`, `BorderKeepMargin` being 0.5 at 776, zeroes a velocity component that points back across the clamp, writes `_rotationalVelocity` at 790 and queues a border pin at 791.
- `JoltPrim.cs` 795-805 — `FinishBorderPin`, the second half, run later from `JoltScene.cs` 3074 `FlushBorderPins()`: `SetBodyTransform(…, activate: true)` at 801 and `SetBodyLinearVelocity` at 802, and **no** angular velocity.
- `JoltPrim.cs` 807-819 — `LeaveAcrossEdge`: clamps past the edge, writes `_rotationalVelocity` at 817 and calls `Park()` at 818. `Park` (823 onward) sets `_away = Away.Crossing` and invalidates the body, so the next drain returns at 701-702 and writes nothing.
- `JoltPhysicsBackend.cs` 853 and 861-862 — `AutoMaxThreadsPerPool = 4` and `ResolveAutoThreadsPerPool`, the pool's share of `ProcessorCount - 1` capped at 4. This is why the worker count follows the host's core count and not the case.

## The observation

A two-part linkset, both parts a plain box, made physical, given a spin and stepped once: on some runs **all three of the row's spin figures — `cache`, `part` and `actor` — read exact zeros**, and on others `cache` holds the step's own rate and `part` and `actor` hold the drained spin the recording keeps as its reference. `body 1` is the same on both sides, so the row still records a physical part on the runs where all three read zero.

How it was seen: the Jolt config oracle's complexity recording, through `cargo xtask jolt record-verify`, whose `ComplexityText()` captures the whole recording twice in one process and refuses if the two differ. The check had never fired before the `root-spin` case arrived in #1234 (Q889), because every other line of that recording is a count, a flag or a value the case itself stored. The failing figure was line 241 of `fixtures/jolt-record/complexity.txt`, that case's post-step row.

The case built its linkset through the oracle's own `Group`/`Add`/`Physics` calls, and every part of a group is constructed at `Vector3.Zero` — so the linkset stood at **X=0, Y=0, which is the region's border**. A position witness taken through those same calls reads:

| | after `Add` | after `Physics` | after the step |
| --- | --- | --- | --- |
| at the border, X=0 Y=0 | `(0, 0, 0)` | `(0, 0, 25.005)` | `(0.5, 0.5, 25.205)` |
| in the interior, X=128 Y=128 | `(128, 128, 28)` | `(128, 128, 28)` | `(128, 128, 27.956446)` |

At the border the engine lifts the prim onto the terrain (z 25.005 on a map whose ground is 25) and then moves it to X=0.5, Y=0.5 — which is `BorderKeepMargin`, the value `KeepAtBorder`'s clamp at 782-783 produces from X=0, Y=0. So a prim that begins exactly on the border goes through the border handling on every step, and the oracle's read is taken after `Jolt.Simulate` returns, which is after both the body drain and the `FlushBorderPins` that follows it. In the interior nothing lifts the prim, it free-falls 4.4 cm and stays about 3 m clear of the ground, no contact, and its drained spin's horizontal components are zero by construction.

How often it fires depends on the host, not on the case. Ten captures per process, one process per core count, on a 64-core linux-x64 host, measured on the unfixed tip: **1 differing consecutive pair at 1, 2 and 64 cores, 5 at 4 and 8, 3 at 16**, and the cold first capture in a process reads zeros at every count. Four cores is what a CI runner is given, and `ResolveAutoThreadsPerPool` (861-862) makes the worker count a function of the machine rather than of the case — `Max(1, ProcessorCount - 1)` over the job pools, clamped to 1..4 — so the thread count the step runs on moves with the host. That is why the recording verified green on a 64-core workstation, where 240 unaided `generate` runs all came back equal, and red in the merge queue.

## Impact

- A recorded figure for a physical body that begins on the region border is not reproducible: it is a function of the run and of the worker count, not of the case's inputs. One figure is measured here and the generalisation is an inference from the clamp at 782-783, but it is the one a reader should carry: a physical prim whose position after the step falls outside `[BorderKeepMargin, RegionSize - BorderKeepMargin]` goes through the border handling, and a fixture, oracle or test that places one there captures a value it may not be able to reproduce.
- The failure is silent in the other direction too: at the worker counts where it does not fire, a recording taken at the border looks correct and is kept as a reference.
- What the border handling means for a prim that stays at the border is not established here, and this entry claims nothing about it. `FinishBorderPin` reactivates the body and sets its transform and its linear velocity and no angular velocity, so whether a prim held at the border carries a spin the backend was never told about is open; no measurement in this entry answers it.

## Ferroan's approach

Ferroan does not copy the placement. The oracle's `root-spin` case now asks `Group` for a position in the region's interior and no other case moves; `Group`'s parameter is optional and defaults to the construction zero, so every case that stood at the border before still does and still records what it recorded. The moved figure is one line of one fixture and the change is a construction input, not a repair of the engine: nothing in `crates/ferroan-physics` changed, no bound, limit id or gated code arises, and the two-reads check still compares two captures and still refuses. The reason the case stands where it does is recorded in [found/Q975.md](../found/Q975.md) and in the case's own comment, so the next reader does not move it back to zero and rediscover this.

Nothing here asks Ferroan to change the border handling, and this entry does not propose that it should. What the entry records is narrower, and is the reason it exists: a figure taken from a physical prim standing exactly on the region border is not a figure a test can hold, and a harness that wants a reproducible spin should not stand its prim there.

## Upstream fix

None proposed, because the writer of the zeros is not witnessed and a fix written against a guess would be a second bug. What an upstream investigation needs first is the one thing this entry does not have: which of the sites above leaves `_rotationalVelocity` at zero for a body the border handling has just clamped, queued and reactivated. A recording harness that places the same linkset at X=0.5 and at X=0 and prints the drain's `newAngVel` alongside `FinishBorderPin`'s `SetBodyTransform` would separate `KeepAtBorder` from the reactivation in one run. Until then the observation stands on its own: the figure is not reproducible at the border, and a harness that wants a reproducible spin should not stand its prim there.