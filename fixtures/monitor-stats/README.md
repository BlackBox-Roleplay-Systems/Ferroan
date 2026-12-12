# Monitor and managed stats

`tools/monitor-stats-oracle` runs the pinned `MonitorModule`'s own static monitors and its `StatsManager` region statistics on .NET 10.0.14, culture en-US, and records what each name resolves to. The revision is the one [docs/REFERENCES.md](../../docs/REFERENCES.md) records for the `OpenSim-Tranquillity` row — Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, which P5.79 cites and [D157](../../docs/DECISIONS.md) puts at every oracle but the Jolt ones. The oracle reads that revision from the table through `tools/oracle-pins/ReferencePins.cs` instead of a literal, and binds the reference root it was built from into the assembly, so a run refuses a tree it was not built at and refuses one the caller's `FERROAN_REF` disagrees with.

It records three things the Rust side cannot derive:

- **`monitors`** — each static monitor's name, `GetFriendlyName()`, the number it resolved to, the `GetValue()` text and `GetFriendlyValue()` text. These are `MonitorModule.AddMonitors` (`MonitorModule.cs` 138–311 at Pin10) running against a real `Scene`.
- **`managed`** — the nineteen region statistics `RegisterStatsManagerRegionStatistics` (`MonitorModule.cs` 404–426) registers, plus the `SlowFrames` stat the reporter registers (`SimStatsReporter.cs` 202–214), each with the value `Stat.Value` held when it was pulled.
- **`registration_order`** — the array the closures captured at registration beside the array a heartbeat assigned in its place, and the values served before and after that assignment. This is the record of [TB338](../../docs/TRANQUILLITY_BUGS.md).

`extra` records `StatsManager.GetExtraSimStats` per case. It is empty in all four: the pin appends its extra sim stats to the monitor page only when a physics scene exists (`SimStatsReporter.cs` 415–421), and a short scene has none, which is why Ferroan's document and `monitor report` carry no extra lines.

`stats_index` is the pin's own `StatsIndex` enum (`SimStats.cs` 104–161), all fifty members reflected from the compiled binary by name. The four cases cannot pin a `VIEWER_SLOT_*` constant on their own: 23 of the 41 viewer slots are 0 in every case and seven of those are slots a constant names, so a constant pointing at the wrong one still reads 0 and every figure still matches. One slot, `PendingUploads`, can never be made nonzero by any recording, because the pin never fills it (`m_pendingUploads`, `SimStatsReporter.cs` 150). Like `registration_order` and `formats` this key sits outside `canonical`, so the digest is the one the cases produce.
## Regenerating

The reference root must be a **full** clone. The pin's projects run Nerdbank.GitVersioning, which refuses a shallow one, and the shared `~/Git/reference` checkout is shallow at depth 1. Build the pin's projects one at a time — building the oracle alone lets MSBuild take them in parallel and two compilers then fight over `OpenSim.Framework.pdb` — then run the assembly on the runtime the fixture records:

```sh
REF="$PWD/.scratch/oracle-sources"        # the parent of a full clone named OpenSim-Tranquillity
ART="$PWD/.scratch/monitor-stats-oracle/artifacts"
export MSBUILDDISABLENODEREUSE=1 FERROAN_REF="$REF" LANG=en_US.utf8 LC_ALL=en_US.utf8
PROPS=(-c Release -p:FerroanRef="$REF" -p:UseArtifactsOutput=true -p:ArtifactsPath="$ART"
       -p:GeneratePackageOnBuild=false -p:ContinuousIntegrationBuild=true
       -p:DirectoryBuildTargetsPath="$PWD/tools/script-stats-oracle/Oracle.Build.targets")
PIN="$REF/OpenSim-Tranquillity/Source"
for p in OpenSim.Framework OpenSim.Region.Framework OpenSim.Region.ClientStack.LindenUDP OpenSim.Region.CoreModules; do
  dotnet build "$PIN/$p/$p.csproj" "${PROPS[@]}"
done
dotnet build tools/monitor-stats-oracle/MonitorStatsOracle.csproj "${PROPS[@]}"
dotnet exec --fx-version 10.0.14 "$ART/bin/MonitorStatsOracle/release/MonitorStatsOracle.dll" \
  fixtures/monitor-stats/cases.json fixtures/monitor-stats/figures.json
```

`--fx-version 10.0.14` is needed on a host whose default 10.0.x runtime is newer, and `LANG` for the culture check; the oracle refuses any other runtime and any culture but en-US. `ArtifactsPath` keeps every assembly out of the clone and out of the repository, and the run names that assembly rather than `dotnet run --project`, which would rebuild it into `tools/monitor-stats-oracle/bin` inside the worktree for no gain. The command is not part of `cargo xtask check`.

Two runs in a row produced byte-identical files and the same `digest`. Two things had to be pinned down to get there, and both are in the oracle:

- Four monitors read the process rather than the scene — `GCMemoryMonitor`, `PWSMemoryMonitor`, `ThreadCountMonitor` and `LastFrameTimeMonitor` — so their values differ run to run. They are named in `volatile_monitors` and left out of every case and of the digest. Ferroan still publishes all four, at the constant. Their two static parts are recorded under `volatile_friendly`: `GetFriendlyName`, a literal in each class, and `format`, the literal suffix `GetFriendlyValue` appends to the value. That lets a test check all thirty-one friendly names and the four printed formats against the compiled pin without recording a number that moves between runs, which is what made the exclusion necessary.
- `SlowFramesStat.Value` accumulates across the oracle's own bounded correction loop, which re-feeds a case's events and frames until the floats land in their recorded bins. The loop now zeroes it at the top of every attempt, so the recorded count is the case's, not the loop's.

## What the recording holds

Every number is written as its IEEE-754 bit pattern in hex, sixteen digits for a double and eight for a float — not as the host's bytes, so the recording reads the same on every machine. `the_monitor_figures_match_the_pinned_recording` decodes both with `from_bits` and compares.

Each case also records the 41-slot `array` the reporter published and the `counts` the scene graph held, so a Ferroan test can build a `StatsSnapshot` from pinned data and let only the mapping from a name to its source and the friendly formats come from Ferroan. The values are not Ferroan's own output read back. `cases.json` is the oracle's input and writes its floats the same way: `dilation_bits`, `update_bits` and `physics_fps_bits` are IEEE-754 bit patterns as eight hex digits, which `Program.cs`'s `TryBits` reads back with `BitConverter.UInt32BitsToSingle`.

- `idle` — an empty scene and no frames. Every figure is 0, which is the constant P0.12 emits and the page a region with no scene publishes.
- `region-live` — one root agent, two children, three NPCs, five objects, four physical prims, two active scripts, three agent updates, two events, 204800 unacked bytes, a 0.5 time dilation and two frames of 2 ms and 1 ms.
- `counts` — two roots, three children, four NPCs, twelve objects, seven physical prims, eleven active scripts, nine agent updates, five events, a 0.75 dilation and one 12.5 ms frame. Every count differs from `region-live`'s, so a monitor wired to the wrong source changes. Its 0.75 dilation is also the one figure that tells `ToString("0.#")` from the general format: the recording holds the text `0.75` beside the friendly value `0.8`, and a mutant that gave `TimeDilationMonitor` the plain format is red. Every other monitor in the `Tenth` format is whole in all four cases and cannot tell the two apart.
- `distinct` — the `counts` scene beside a value of its own in every slot the case can feed: 0.5 dilation, 3 FPS, 0.800000011920929 physics FPS, 9 agent updates, 7 active objects, 11 active scripts, 5 events per second, 204800 unacked bytes, a 7 ms frame, 4 ms of physics, 3 ms of agents, 5 ms of other, 6 ms of sleep and three 8 ms frames. It is not distinct in every slot a monitor reads, and the reason is structural rather than an oversight: `SimStatsReporter.AddFrameStats` (`SimStatsReporter.cs` 459–461) takes eight floats, so seven of the eighteen slots the monitors read — `ImageMS`, `NetMS`, `InPacketsPerSecond`, `OutPacketsPerSecond`, `PendingDownloads`, `PendingUploads` and `SimSpareMs` — cannot be fed from a case at all and stay at 0 here and in the other three, and three groups collide on the value the scene or the frame rate happens to produce: `SimFPS`, `AgentMS` and the `ChildAgents` count at 3, `ActivePrim` and `FrameMS` at 7, `OtherMS` and `ScriptEps` at 5. A transposed slot inside one of those three groups, or a monitor wired to any of the seven, still matches this recording; a swap or a drop anywhere else does not. Three of the four groups are breakable by `cases.json` inputs alone (`agent_ms`, `frame_ms_input`, `other_ms`); the seven would need the pin's packet counters driven, which is a later row's fixture work. It is also the one case where the pin counts slow frames: three, because the oracle builds its scene with `new Scene(new RegionInfo())` and that constructor leaves `Scene.FrameTime` at 0, so the threshold at `SimStatsReporter.cs` 200 is 0 and every frame with a positive `_frameMS` counts. A real region sets `FrameTime = 0.0908f` (`Scene.cs` 864) and its threshold is 109 ms, so this recording does not exercise the 120% rule. Ferroan counts none, because its frame loop measures no per-frame duration. [docs/found/Q700.md](../../docs/found/Q700.md) records the gap.

`formats` is the runtime's own answer to the six forms the monitors print through, over twelve probes including two ties. `ToString("0.#")` and `ToString("0.")` round **half away from zero** — 1.25 prints `1.3` and 2.5 prints `3`, where Rust's `{:.1}` and `{:.0}` round a tie to even and would print `1.2` and `2` — and `(int)` truncates toward zero, so −3.7 prints `-3`. `the_recorded_formats_are_the_ones_ferroan_reproduces` compares `dot_net_fixed` and `truncated` against all of it.

## What the tests compare

`cargo test -p ferroan-region --lib status::` runs sixteen tests; six read this file, among them `the_monitor_report_command_answers_through_the_console_router`, which issues `monitor report` through the real console router for a region with no scene and checks the served line against the `idle` case's recorded friendly names and values. A seventh, `the_monitor_page_answers_through_the_real_route`, drives `/monitorstats/<id>` through the real router with no frame behind it and checks that the document lists every element in order and closes each one. It reads no figure from here.

- `the_monitor_figures_match_the_pinned_recording` builds a snapshot from each case's `array` and `counts`, then checks the name order against the recording, walks the document in that order, and checks every monitor's figure, text, friendly name and friendly value, that each figure appears in the monitor document and its line in `monitor report`, that the four process-reading monitors publish the constant, that all nineteen managed names resolve to the recorded values and appear in the managed body, and that `extra` is empty.
- `the_pinned_managed_stats_keep_the_array_they_captured` checks [TB338](../../docs/TRANQUILLITY_BUGS.md) against the recording: nothing served moves when the array is replaced, and `TimeDilation` and `SimFPS` serve 0 while the live array holds 0.75 and 45.0.
- `the_recorded_formats_are_the_ones_ferroan_reproduces` checks the six formats over the twelve probes.
- `the_four_the_recording_leaves_out_keep_the_pins_names_and_formats` checks the four the cases leave out: each one's friendly name against the pin's own literal, that its source is `Unmeasured` so the figure is the constant 0, and that its `monitor report` line is that 0 followed by the recorded `format`. It also asserts that `volatile_monitors` and `volatile_friendly` together name all thirty-one monitors, so none of them is certified only by a script the tree does not carry.

A Firestorm check is pending: no viewer has read this page or run `monitor report` against a Ferroan region.