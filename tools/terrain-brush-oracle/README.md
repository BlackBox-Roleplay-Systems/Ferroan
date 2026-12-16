# Terrain brush oracle

Runs the pinned terrain point brush — `client_OnModifyTerrain`
(`TerrainModule.cs` 1365-1543 at Pin10 `7dbaf74dd6`) over a real `Scene`, a
real `TerrainModule` and a real `DefaultPermissionsModule`, with the six
`PaintEffect` brushes, `CanTerraformLand` (`PermissionsModule.cs` 2029-2072),
`EnforceEstateLimits` (1052-1071), `LimitChannelChanges` (1078-1114), the
20 ms cooldown (1369-1370, 1537-1541) and the terrain check's patch send
(`EventManager_TerrainCheckUpdatesAsync` 907-943 through the legacy
`SendToClients` 1126-1165) — and records every verdict in
`fixtures/terrain-brush/observations.json`. It does not run Ferroan and does
not start a region. Ordinary `cargo xtask check` does not run it.

```sh
cargo xtask terrain-brush generate   # write the fixture from the pin
cargo xtask terrain-brush verify     # rebuild and require the same bytes
```

The task resolves the pin through `FERROAN_REF` (Pin10) and builds under
`.scratch/terrain-brush-oracle/artifacts`, so the reference tree stays
untouched. The revision argument is checked against the pin's SHA; the fixture
records it, and `verify` compares the rebuilt fixture byte for byte.

## How the brush reaches the handler

The viewer's `ModifyLand` packet is decoded by `HandlerModifyLand`
(`LLClientView.cs` 9283-9307), which fires `OnModifyTerrain` once per parcel
block. The oracle replays that fire without an `LLClientView`: it joins a
recording `IClientAPI` proxy to the scene through
`EventManager.TriggerOnNewClient`, takes the delegate the module subscribed on
`EventManager_OnNewClient` (`TerrainModule.cs` 1000-1006), and invokes it in
the pin's argument order (`IClientAPI.cs` 61-62). The proxy also records every
`SendLayerData` call the check walk makes, and joins the scene's client
manager the way `Scene` adds a viewer (`Scene.cs` 3433, `ClientManager.Add`
reads `AgentId` and `RemoteEndPoint`, `ClientManager.cs` 75-85).

`HandlerModifyLand`'s brush-size rule — the extended list's value when it
reaches the block, else the old viewer's index through
`1 << min(index, 2)` (`LLClientView.cs` 9296-9300) — is transcribed in the
oracle with its citation; Ferroan's circuit applies the same rule to real
packets, and its own decode test proves it. Every case fires point brushes
only (`north == south && east == west`, the point branch at 1380); the flood
branch (1433-1534) is P5.18l (Q728) and is out of this row's scope.

The run sets `Util.FireAndForgetMethod` to `RegressionTest` (`Util.cs`
3379-3388), the mode OpenSim's own test harness uses: the check's
thread-pool hand-off runs its callback inline and a walk that throws fails
the run instead of vanishing into the log. The wiring case's public trigger
then completes synchronously; the walk body it reaches is the same one the
synchronous cases invoke.

## What the fixture records

- The case's inputs: the named map generator (`flat`, `slope`, `bump`) with
  its base height, the baked baseline, the parcels (rectangle, owner, group,
  flags), the actor and its permissions wiring (grid level, group membership
  and powers, estate managers, `BlockTerraform`, the bypass startup key, the
  missing permissions module), the two estate limits, and the brushes with
  any millisecond waits before them.
- The pin's own `IsGod` answer for the case's actor, as `isGod`:
  `m_scene.Permissions.IsGod(user)` (`TerrainModule.cs` 1378), the flag
  `if (!god) EnforceEstateLimits(...)` (1424-1425) reads. It is the facade's
  answer recorded, not the administrator rule restated — true when
  `OnIsAdministrator` has no handler (`Scene.Permissions.cs` 883-895), which
  is a region with no `DefaultPermissionsModule` (`PermissionsModule.cs`
  150-151 returns before 257 subscribes it), and the module's
  `IsAdministrator` (617-631) when it does, whose bypass key answers
  `m_bypassPermissionsValue` (640-643, true at 82). The replay reads it
  straight into the brush's world, so the two configurations the rule answers
  differently are recorded rather than derived.
- Per brush step: every changed cell as `(x, y,` the new value's exact `f32
  bits in hex`)` in raster order, and the SHA-256 digest of the whole map's
  bits after the step, so the Rust replay proves the unchanged cells as well
  as the changed ones. The map's digest before the first brush is recorded
  once, which also proves the generators.
- The patches the check walk sent, as `(px, py)` pairs in the walk's order,
  the layer type `SendLayerData` computes (`LLClientView.cs` 1800-1801), and
  each patch's body: the pinned `OpenSimTerrainCompressor
  .CreatePatchFromTerrainData` output for that patch, the same call the pin
  makes per patch (1826), with its bit position. The walk itself runs through
  the module's own async body invoked synchronously, so the recorded order is
  the pin's order; one case (`wiring-public-trigger`) runs the public
  `TriggerTerrainCheckUpdates` and waits for `OnTerrainTainted` (932-935),
  proving the wiring the synchronous cases reach directly.
- The unknown action's captured debug line: the pin's
  `m_log.LogDebug("Unknown terrain brush type " + action)` (1430) recorded
  through the ambient log factory the module's static logger rebinds to
  (`DeferredLogger.cs` 24-50).
- The cooldown verdicts: a multi-block packet paints its first block alone, a
  brush inside the 20 ms window changes nothing, and one 30 ms later paints.

## What it does not cover

The `ModifyLand` packet's own decoding (the circuit's, proved against the
captured template packet and synthetic blocks in Ferroan's circuit tests),
the flood branch (Q728), and `SendTerrainUpdatesByViewDistance` — the pin's
view-distance branch of `SendToClients` (1128-1147) reads a `[Terrain]` key
whose field defaults to false (`TerrainModule.cs` 87, read at 232), so the
legacy branch recorded here is the pin's default path.