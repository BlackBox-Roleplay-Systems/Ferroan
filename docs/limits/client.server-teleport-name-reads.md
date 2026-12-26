# `client.server-teleport-name-reads`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `client.server-teleport-name-reads` | 16 name reads in flight per viewer circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | No matching cap: the pin's `Scene.RequestTeleportLocation` name overload runs `GridService.GetRegionByName(RegionInfo.ScopeID, regionName)` synchronously on the caller's thread (`Scene.cs` 5402-5409 at Pin10 `7dbaf74dd6`), and the `osTeleportAgent` and `osTeleportOwner` region-name bodies reach that thread from `Util.FireAndForget`, not from the script's (`LSLSystemAPI.cs` 4531-4534 and 13150), so only the agent's racing scripts can be reading at once — the same shape as `client.server-teleport-home-reads`, one leg further along the path. Ferroan's seat queue (`client.server-teleport-queue`) bounds queued commands, but a command drained into a read leaves the queue while the read runs, so the circuit counts its in-flight name reads like the 386 bridges do (`client.group-updates`) and drops a command past sixteen with a readout and no packet, the shape the pin's connector exception already has: C# lets `GetRegionByName`'s exception out of the fire-and-forget thread and sends no `TeleportFailed` (`Scene.cs` 5407 has no catch), and the circuit drops the same way. The readout's observed value is the cap plus one. |

The name itself carries no bound of its own. It crosses the bridge in a scene
text slot, so `script.chunk-bytes` bounds it before the frame copies it, as
every `s` argument does; the pin caps no region name either, and the grid store
reads it as a LIKE pattern (`NullRegionData.Get` 84-133 at Pin10). What the two
bounds fix together is 16 names of at most `script.chunk-bytes` each per viewer
circuit, and no product check guards that figure: a product bound equal to it
could never fire before the count bound, since no name passes the chunk cap, and
any tighter one would refuse names the count bound allows. The product is named
here rather than refused, the `region.animation-overrides` row's posture, and
docs/found/Q511.md records the measurement.