# Root-arrival service reporting

These requests, replies and the two online observations were captured from
Tranquillity Pin10 (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) on the local
test grid, with the Jolt physics module selected, so the region placed the
avatar through `JoltScene.CreateAvatar` and reported the centre it created the
character at. One run holds both logins.

```sh
cargo xtask live build
cargo xtask live --port-base <a free base> run login grid --physics jolt
cargo xtask live root-arrival-fixtures <the run's grid capture directory>
```

`PresenceDetector.DoOnMakeRootAgent` calls `ReportAgent(session, region)`.
`ActivityDetector.DoOnMakeRootAgent` calls `SetLastPosition(user, region,
position, look)`; its connector does not transmit the unused session argument.
Both run synchronously for this fresh login before
`ScenePresence.CompleteMovement` sends `AgentMovementComplete`. The capture
records Presence first (record 36), then GridUser (record 38). Form field order,
percent escaping, response status, content type and XML bytes are retained.
The test agent/region and generated session UUIDs use the same placeholders as
[the earlier region login fixtures](../region-login/README.md). The two
exchanges are the **first** login's: the relog appends another `setposition` to
the live capture, and the extractor selects the first leg's out of it.

The online probe queries Robust before logging out and while continuing to
drive the bot's circuit. It requires the current user/session, Presence RegionID,
GridUser Online/LastRegionID, and exact horizontal coordinates on the received
arrival. A C# login run logs in twice, and the second login arrives at the row
the first one's logout left, so the run holds two observations and the fixture
carries both: `online` for the first and `online_second` for the second. Each
leg is compared with its own and not with the other's, on all three axes, with
no tolerance added. Two independent runs of the same scenario extracted this
file byte for byte.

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
- `services.griduser-setposition` — the form the region posted, whose `Position`
  carries the first centre as `26.06`, its f32 spelling.

Stored LookAt remains zero; the viewer arrival's fallback direction is distinct.
The fixture extractor verifies the pinned C# channel marker and, for each leg,
matching position/handle/look in that leg's UDP capture; it rejects ambiguous
HTTP pairings.

Rust checks the same online state and compares the captured C# region, handle,
look and — on a run that selected Jolt, the regime this capture was taken in —
all three coordinates of the stored row, exactly and with no tolerance. A run
that selected no physics module compares no coordinate: the lateral pair above
is the Jolt character's settle offset, which neither side produces without the
module, and its Z is the asked Z on both sides, so all three of the fixture's
numbers are outside what this capture describes. The HTTP form comparison in
`xtask/src/grid_capture.rs` still retains every field and the exact field
ordering while waiving Z, which is pending P2.0e and is a different row; the
fixture form tests use the captured position to prove exact C# serialization.
No passwords, live session identities or raw captures are committed. Firestorm
remains pending.