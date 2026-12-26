## Agent information

The frame's six scene handlers (ids 48300-48305) answer Q483's (P4.G9.9) calls.
`llGetAgentInfo` assembles the pin's flag word in the pin's order
(`LSLSystemAPI.cs` 4188-4251): always-run, attachments, the two stale control
literals the pin's comments misname (0x00400000 and 0x00020000 — TB358),
typing from the viewer state byte, the animator's BUSY and movement animations,
the ground-sit implicit default and the object seat for sitting, and flying or
in-air only when not sitting. `llGetAgentSize` answers the fixed footprint
`<0.45, 0.6, h>` with the look's height and the 1.8 fallback (4261-4268).
`llGetAgentLanguage` answers the empty text on every path, as the pin's body
does (4252-4259). `llGetAgentList` (11657-11672, `AgentListScope`
11680-11704) answers the scope's list — `INVALID_SCOPE` for a scope the pin
does not know, child and deleted presences filtered, the NPC filtered under
OpenSim's 0x4000000 flag, a god presence in its own place as the zero key, the
parcel scopes comparing the land under the calling part's root against the land
under each presence, and the list capped at 100 entries after the add — walked
sorted by agent id, the deterministic order Ferroan's unordered presence map
answers in, where the pin walks its dictionary in insertion order
(docs/found/Q483.md records the divergence a live region with out-of-order
arrivals would show). `llIsFriend` answers 0 on every path: the pin's body
answers 0 when the region holds no `IFriendsModule`, Ferroan registers none,
and the stage-2 plan's module rule makes that the row's answer until a Phase 5
row supplies one. `llGetVisualParams` (5048-5066) answers the look's bytes at
the converted indices and -1 out of range, reading no child state where the
other two presence reads refuse a child. The presence reads refuse on the
frame's `is_child()` — the child flag, or no actor yet — so a login or a hop
that has not had its arrival's `CompleteMovement` sample answers what the
pin's `IsChildAgent` answers over that interval: 0, `Vector3.Zero`, skipped
(`docs/found/Q483.md` records the interval and the two tests that drive it).
The recording
(`fixtures/script-oracle/agentinfo.txt`, two sections — the pin's
`FriendsModule` registered and not — 32 identical lines) is replayed by
`frame/tests/agent_info_replay.rs` through the region-start entry: the replay
seats the fifteen presences and the two prims, drives the flag cases through
Ferroan's own paths — the state byte and control flags on an agent update, the
animation add, the walk integration and heartbeat the pin's harness never
runs, and the sit request onto a plain part — waits frames for the ground snap
and the animator heartbeats before the script starts, and ties Ferroan's
animation table to the pin's through the recording's `busy-animation` line.
`docs/found/Q483.md` records the stale literals, the flags neither side's
harness can raise, the list order, the byte-boxed visual parameters the
recording reads with `llList2String`, the harness's ground-contact seam, and
the `CastToInt` hex divergence.
