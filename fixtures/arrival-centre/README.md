# The arrival centre at the pin

These requests, replies and the online observation were captured from
Tranquillity Pin10 (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) on the local
test grid, with the Jolt physics module and the shipped step rate, so the region
placed the avatar through `JoltScene.CreateAvatar` and reported the centre it
created the character at. This is the capture Q829 owed:
[the root-arrival fixture](../root-arrival/README.md) then sat at
`f67db54399c027fd74e5aefcb2193905b4dc1646` over a 24.9 m terrain cell, and
neither it nor [the arrival fixture](../arrival/README.md) recorded an
`ArrivalCentreZ` result. Q833 regenerated root-arrival at this pin with both
logins of one run and with one pair of observations per physics regime, so the
two files still agree on their `services` block and on their `online` block, and
root-arrival additionally carries the second login's and the BasicPhysics
run's observations, which this file does not.

```sh
cargo xtask live build
cargo xtask live --port-base <a free base> run login grid --physics jolt
cargo xtask live --port-base <a free base> run login grid --physics basicphysics
cargo xtask live root-arrival-fixtures <the Jolt run's grid capture directory> \
    <the BasicPhysics run's grid capture directory>
```

`root-arrival-fixtures` writes `fixtures/root-arrival/exchanges.json` and nothing
else, so this file is not re-derived by that command: it is the copy of the Jolt
run's first leg taken before root-arrival grew a second login and a second
regime, and it stays that copy, because both readers below index
`online.arrival_position` and no reader of this file reads a block root-arrival
carries beyond it. Re-deriving it means copying that one block and the `services`
block out of the regenerated file. The extractor is offline over the stopped
run: it checks each observation's revision against the pin, verifies the login
position against the private proxy capture, decodes the UDP
`AgentMovementComplete` and checks the pinned channel marker, and requires the
marker's `arrival_position`, `arrival_look_at` and `arrival_handle` to equal that
leg's online observation. The agent, region and session UUIDs are the harness
placeholders and no raw capture is committed.

## What is read

- `online.arrival_position` and `online.last_position`, both
  `[128.0, 128.0, 26.059999465942383]` — the centre `ArrivalCentreZ`
  (`JoltScene.cs` 1214-1221) gives over the generated island's 25.0 m cell at
  (128, 128): terrain 25.0 + stand half 1.05 + feet offset 0.0 + the 0.01 lift,
  and 0.25 m above the `movement_z` seat. The widened decimal is the f32 the
  region measured, not a literal Ferroan derived.
- `services.griduser-setposition` — the form the region posted, whose `Position`
  carries that same centre as `26.06`, its f32 spelling.

Every assertion that anchors the centre reads `online.arrival_position`
from this file and nothing else from it.
`crates/ferroan-scene/src/frame/tests/character.rs` anchors the frame's
arrival answer and the centre it answers back at itself, on a region whose
ini says `physics = Jolt` — the regime this capture was taken in, and the
only one Q829 lifts on; `crates/ferroan-region/src/main.rs` anchors the
`Position` the region posts to GridUser through a frame opened with the same
key. No assertion reads `online.last_position`, which is recorded because
the C# run stored the settled pose and the centre together.

`xtask/src/script_teleport_capture.rs` read this file until Q829's gate
moved to the pose owner. That leg runs without `--physics`, so its Ferroan
home is a region the stand-in owns and its spawn is the `movement_z` seat,
0.25 m below the centre captured here; the constant and the assertion that
compared it to this file went back together.
