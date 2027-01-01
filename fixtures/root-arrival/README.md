# Root-arrival service reporting

These requests, replies and the online observations were captured from
Tranquillity Pin10 (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) on the local
test grid, with the Jolt physics module selected, so the region placed the
avatar through `JoltScene.CreateAvatar` and reported the centre it created the
character at. One run holds both logins. The file carries one pair of
observations per physics regime, so it is made from two runs and not from one
(Q833):

```sh
cargo xtask live build
cargo xtask live --port-base <a free base> run login grid --physics jolt
cargo xtask live --port-base <a free base> run login grid --physics basicphysics
cargo xtask live root-arrival-fixtures <the Jolt run's grid capture directory> \
    <the BasicPhysics run's grid capture directory>
```

Each directory's regime is read out of its own `home/config/RegionServer.ini`,
the key the harness wrote, and not taken from the command line: an extractor
that took it on trust could label a Jolt run's observations as a no-module
run's, after which the gate would compare a Ferroan run against numbers no C#
region produced. Two directories that selected the same regime are refused, and
so is one directory alone. So is one whose ini names no module: the gate looks a
pair up by `Physics::fixture_regime`, which answers Jolt or Basic and never
`Shipped`, so a run naming nothing would be filed under `_shipped`, a name no
gate reads, and the pair held there would be read by no run at all.
`Physics::fixture_suffix` still answers `"_shipped"` for `Shipped` to keep the
function total over the enum, and since Q924 no path reaches it.

A Ferroan run that named no module is not a region with no physics, and since
Q924 it does not answer the stand-in's number either. The harness spawns the
region with `--inidirectory` and no `--inimaster`, so `inimaster` falls back to
its default `RegionServerDefaults.ini`, the pin's copy of which carries a live,
uncommented `physics = ubODE` at 313, while the harness's own file is merged
after that master and names no key for this selection
(`ConfigurationLoader.LoadConfigSettings`, `ConfigurationLoader.cs` 82 for the
default and 159-172 for the merge; Ferroan's loader takes the same default and
merges in the same order). Q924 put `ubODE` among the values whose `AddAvatar`
builds a real character body, so a shipped run's effective `[Startup] physics`
is `ubODE` on both servers. Ferroan has no ubODE module to run — D110 runs Jolt
for the prims whatever the key says, and Q924 carries that to the avatar — so
the characters it runs are Jolt's, and `Physics::fixture_regime` maps the
shipped selection onto the Jolt pair: a shipped Ferroan run reads the
unsuffixed `online` and `online_second` blocks, the C# Jolt observations, and
holds no named difference and no tolerance on either leg. That selection's label
reads "the shipped default" and not "no physics module" for the same reason.

`PresenceDetector.DoOnMakeRootAgent` calls `ReportAgent(session, region)`.
`ActivityDetector.DoOnMakeRootAgent` calls `SetLastPosition(user, region,
position, look)`; its connector does not transmit the unused session argument.
Both run synchronously for this fresh login before
`ScenePresence.CompleteMovement` sends `AgentMovementComplete`. The capture
records Presence first (record 36), then GridUser (record 38). Form field order,
percent escaping, response status, content type and XML bytes are retained.
The test agent/region and generated session UUIDs use the same placeholders as
[the earlier region login fixtures](../region-login/README.md). The two
exchanges are the **first** login's, taken from the first directory: the relog
appends another `setposition` to the live capture, and the extractor selects the
first leg's out of it.

The online probe queries Robust before logging out and while continuing to
drive the bot's circuit. It requires the current user/session, Presence RegionID,
GridUser Online/LastRegionID, and exact horizontal coordinates on the received
arrival. A C# login run logs in twice, and the second login arrives at the row
the first one's logout left, so each run holds two observations and the fixture
carries both legs of both regimes: `online` and `online_second` for the run that
selected Jolt — the fixture's original names, which the blocks the earlier rows
recorded were read under — and `online_basic` and `online_second_basic` for the
run that selected BasicPhysics. Each leg is compared with its own and not with
the other's, in its own regime and not in another's, on all three axes, with no
tolerance added; the one coordinate the gate holds as a measured pair on both
sides is named under `online_basic` below. The Jolt blocks and the `services` block below agree in every
independent C# run of the same scenario at this pin, and so does the
BasicPhysics pair in every run that selected it. A C# run that selected no
module is a third case and is recorded below.

## What is read

- `online.last_position` and `online.arrival_position`, both
  `[128.0, 128.0, 26.059999465942383]` — the centre `ArrivalCentreZ`
  (`JoltScene.cs` 1214-1221) gives over the generated island's 25.0 m cell at
  (128, 128): terrain 25.0 + stand half 1.05 + feet offset 0.0 + the 0.01 lift.
  The widened decimal is the f32 the region measured, not a literal Ferroan
  derived, and it is the same number
  [the arrival-centre fixture](../arrival-centre/README.md) records.
- `online_second.last_position` and `online_second.arrival_position`, both
  `[128.00010681152344, 128.00010681152344, 26.059995651245117]` — the second
  login's centre. Its lateral coordinates are 7 ULP above `128.0` and its Z is
  two ULP, 3.8e-6 m, below the first leg's: `TerrainHeightAt` blends the four
  samples around the position rather than reading the cell the position falls
  in, so a position a hair off a cell corner reads the blend and not the cell.
  Both legs' look-at and handle equal the first leg's, and on both the stored
  row equals that leg's own observed arrival.
- `online_basic.last_position` and `online_basic.arrival_position`, both
  `[128.0, 128.0, 25.96000099182129]`, and `online_second_basic`'s, both
  `[128.0, 128.0, 27.100000381469727]` — the run that selected BasicPhysics.
  There the Jolt module is not loaded, so neither
  `CreateAvatar` nor `ArrivalCentreZ` runs and the stored height is the one
  `ScenePresence.MakeRootAgent` chose before any backend: the ground plus
  `0.01` plus half the avatar's height, that half `0.5 * Appearance.AvatarHeight`
  with an appearance and `0.8` without (`ScenePresence.cs` 1536-1550), which is
  what `JoltScene.cs` 1170-1174 means by "ScenePresence has already chosen the
  height". In f32 the two arms are those two numbers and nothing else:
  `25.0 + 0.01` is `41c8147b`, adding the half of `1.899999976158142` is C#'s
  `41cfae15`, and adding `0.8` is Ferroan's `41ce7ae1`, the
  `[128.0, 128.0, 25.809999465942383]` Ferroan measures on that leg at this pin.
  The height is not what is missing: the CreateAgent the C# grid captured for
  this bot carries `packed_appearance.height` `1.899999976158142` beside
  `start_pos` `<128, 128, 0>` ([the region-login fixture](../region-login/README.md),
  at a revision earlier than Pin10 and recorded byte-identical since), the
  harness's parity captures at this pin carry the same height, and the region
  parses that key into the accepted agent beside the `start_pos` the lift is
  handed. What differs is the reader: `terrain_login` takes no appearance and
  `movement_z` takes no height, so it answers `0.8` however the login is shaped.
  The gate holds that pair as one named difference and not as a tolerance, on
  that leg's Z alone and on both sides at once. The only number typed into
  `xtask/src/grid_probe.rs` is the pin's cross-check, and it is not a value any
  run answers: this file's `online_basic` block is refused once its Z has moved
  away from that literal, and the run's Z is compared against
  `ferroan-first-basic.json` below. A fixture regenerated from a C# run whose
  height moved reddens on the pin's own side first, and any other number on
  either side reddens. X and Y stay exact,
  every Jolt leg stays exact, no tolerance is added, and the pair belongs to
  Q196, which deletes the stand-in. Only a Ferroan run that selected
  BasicPhysics reaches both non-Jolt legs.
  Its second stores `[128.0, 128.0, 27.100000381469727]`, equal to C#'s, because
  the second login starts at the `GridUser` row the first one's logout left and
  that row is `27.1` on both servers in this selection, measured at each one's
  own logout: it sits above the lift on each side, so `MakeRootAgent`'s
  `groundHeight > pos.Z` arm (`ScenePresence.cs` 1548-1550) and Ferroan's
  `movement_z` both leave the start Z alone and each side stores what it was
  handed. The lift is the only place the two arms differ, and on this leg
  neither runs, which is why the second leg is exact where the first is not. No
  second named difference is owed. A run's `root-arrival-online.json` holds the
  leg its probe wrote last and both legs' `setposition` forms sit in that same
  run's `proxy-robust-private.cap`;
  [docs/found/Q833.md](../../docs/found/Q833.md) carries the pair, the
  mechanism and the item. A C# run whose own ini named no module reads the same
  first leg and a third second leg, `[128.0, 128.0, 26.0340576171875]` in one
  run and `[128.0, 128.0, 26.03327178955078]` in another of the same scenario at
  the same pin, so that leg is not bit-stable; no gate compares them, because no
  Ferroan run reaches them. The shipped selection reads the Jolt pair and the
  BasicPhysics selection reads the pair this bullet names, and the extractor
  refuses a run directory whose ini names no module rather than filing it under
  a name no gate reads.
- `services.griduser-setposition` — the form the region posted, whose `Position`
  carries the first centre as `26.06`, its f32 spelling.
- `ferroan-first-basic.json` — the one file in this directory whose `source` is
  not `csharp`, and the other half of the pair named above. It is a Ferroan
  run's own first-login online observation, `[128.0, 128.0, 25.809999465942383]`
  on that leg's Z, carrying the `source` and `revision` keys the probe wrote into
  it. The run selected BasicPhysics against a Ferroan region at Pin10, and that
  selection is the only one that reads it: a shipped Ferroan run holds no named
  difference and compares the Jolt pair, so no shipped run is ever measured
  against this file. Its own gate leg went red on that one axis before the pair
  was held, which is the divergence the entry names and not a fault in the
  capture.

Stored LookAt remains zero; the viewer arrival's fallback direction is distinct.
The fixture extractor verifies the pinned C# channel marker and, for each leg,
matching position/handle/look in that leg's UDP capture; it rejects ambiguous
HTTP pairings.

Rust checks the same online state and compares the captured C# region, handle,
look and all three coordinates of the stored row against the block its own leg
and its own regime select, exactly and with no tolerance; the one pair named
above is the whole of the exception, held on both sides and not waived: the run
answers the number in `ferroan-first-basic.json`, and this file's C# block is
cross-checked against the one literal the gate holds. A regime the fixture holds
no pair for is
refused by name rather than waived. The HTTP form comparison in
`xtask/src/grid_capture.rs` still retains every field and the exact field
ordering while waiving Z, which is pending P2.0e and is a different row; the
fixture form tests use the captured position to prove exact C# serialization. No
passwords, live session identities or raw captures are committed. Firestorm
remains pending.

## How the Ferroan capture is made

There is no extractor command for it because there is nothing to extract: the
harness writes the observation and the committed file is that observation.

```sh
cargo xtask live build
cargo xtask live --port-base <a free base> run login grid --region ferroan \
    --physics basicphysics
cp <the run's grid directory>/root-arrival-online-first.json \
    fixtures/root-arrival/ferroan-first-basic.json
```

The copy reads the run's `-first` snapshot and not its
`root-arrival-online.json`: a login run logs in twice and the live file holds
only the last leg to write it, so the second leg's `27.1` would be filed under
the first leg's name. The Ferroan arm copies both legs out
(`login_capture::snapshot_online_leg`), which is what makes the first leg's row
survive the run at all. Append the trailing newline the other files in this
directory carry; the run's own file has none.

The reader checks the copy and not its file name: `compare_arrival` refuses one
whose `source` is not `ferroan`, one whose named axis is missing or not numeric,
and one read for a leg holding no named difference. The revision inside it is
**not** checked against the current pin, because the capture is Ferroan's answer
and not the pin's and a pin move does not change what the stand-in answers; what
keeps it from going stale is the comparison, since a `--physics basicphysics`
run that answers any other number reddens against the file.

The capture belongs to that one selection. A run with no `--physics` flag reads
the Jolt pair for the reason above and never reads this file.