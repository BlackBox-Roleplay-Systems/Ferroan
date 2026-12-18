# Script teleport capture

The source is Tranquillity Pin10 (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`). Both regions of `cargo xtask live run script-teleport grid --physics basicphysics` are the pinned C# server: the home region runs the capture patch's `ScriptTeleportProbeModule` with `[ScriptTeleportProbe] Mode = home`, the neighbour with `Mode = away` and `CrossHandle` on the home handle. The probe mirrors the pin's LSL bodies — `llTeleportAgentHome` (`LSLSystemAPI.cs` 4452-4473: `SendTeleportStart(DisableCancel)`, then `Scene.TeleportClientHome`), the empty-landmark leg of `llTeleportAgent` (4599-4611: `RequestTeleportLocation` with the region's own handle and `ViaLocation`, and no pre-start), and `llTeleportAgentGlobalCoords` (4638-4652: the pre-start, then `RequestTeleportLocation` with the cross handle) — and fires each leg once the first settled root agent appears. The bot seeds its home to the neighbour (`sethome` before the login), rides the three legs as it rides a viewer-initiated teleport, and checks each arrival.

The home leg lands on the seeded home at (128, 128, 30). The within and cross-back legs both target (40, 200, 30) looking (1, 0, 0); the default neighbour terrain peaks at 25 m, below the 30 m request, so the pin's raise-only ground clamp (`EntityTransferModule.TeleportAgentWithinRegion` 703-770) never moves the target and both sides send the same positions.

The neighbour's leg-1 arrival carries the C# region's own landing sampling: `MakeRootAgent` adds the child's physics actor before the arrival's `AbsolutePosition` sample, so the child falls during the two synchronous Robust calls in between — measured 30 on a fast sample (this fixture and the first Ferroan run) and 27.1 on a loaded host (about 0.77 s of fall, resting on the 25 m island ground with the child's capsule half height 2.1). The compare takes X and Y exactly and bounds Z between the island ground and the landing: the child never rises, because 2.9 m of air rules out ground contact. The ground is derived from the C# terrain row itself, not transcribed: the stored `pinhead-island` cell under (128, 128) in [fixtures/walk/terrain.bin](../walk/README.md) — the default generation the fresh-store neighbour runs — and `the_leg_one_ground_is_the_csharp_terrain_rows_cell` holds the row's 25 at that cell. The row deliberately does not seed the neighbour's landing floor the way Q18a's does — that floor (28.9 m) is tuned for the 1.9 m viewer avatar's capsule (half height 1.05), and seeding it pushed the child's arrival up to 31.0 (28.9 + 2.1).

## Reproduce

Build the pinned server with `cargo xtask live build`; `FERROAN_REF` names a root whose `OpenSim-Tranquillity` is a clean full-history checkout of the pin (a shallow clone fails Nerdbank.GitVersioning's version-height calculation — [docs/found/Q482c.md](../../docs/found/Q482c.md)). From the worktree, run `cargo xtask live run script-teleport grid --physics basicphysics` under the shared live lock with a free port base, `FERROAN_REF` set, and `TMPDIR` and `CARGO_TARGET_DIR` under the worktree's `.scratch/`.

The last report line names the extracted directory. To repeat extraction from the same stopped grid, use `cargo xtask live script-teleport-fixtures <grid-capture-directory>`. Raw proxy and UDP captures stay in scratch.

To install a new capture, copy from the extracted directory. From the worktree root:

```sh
cp "$capture_dir/home.cap" "$capture_dir/neighbour.cap" fixtures/script-teleport/
(cd fixtures/script-teleport && sha256sum home.cap neighbour.cap > SHA256SUMS)
```

## Files and replay

- `home.cap` — the home region's outgoing whitelisted datagrams: the spawn arrival at (128, 128, 25.960001) — the ground snap's measured f32, one ULP above decimal 25.96 — the login ground snap on the committed home store, the home leg's `TeleportStart` pair (2048, then 34 = `SetLastToTarget | ViaHome`), the return circuit's `RegionHandshake`, and the cross-back arrival at (40, 200, 30).
- `neighbour.cap` — the neighbour region's: the home leg's arrival at (128, 128, 30), the within pair (`TeleportStart` 16, then `TeleportLocal` location 2), and the cross leg's `TeleportStart` pair (2048, then 16).
- `SHA256SUMS` — both files, in that order.

The whitelisted messages are `TeleportStart`, `TeleportLocal`, `TeleportFailed`, `RegionHandshake` and `AgentMovementComplete`. Extraction refuses a capture whose leg failed (`TeleportFailed` carries its reason), that names another agent, whose arrivals carry no session, or whose datagram does not re-encode byte for byte through the pin's encoder, and every arrival must name the pinned C# channel. The harness owner and the session ids become the login fixtures' placeholders (`00000000-0000-4000-8000-000000000001` and `00000000-0000-4000-8000-000000000004`). Redelivered copies carry the `RESENT` packet flag; the scan skips them, so each leg's shape counts every packet once whatever the viewer's ack timing.

`cargo test -p xtask replay_pin10_script_teleport_legs` reads both files, verifies them against `SHA256SUMS` and re-runs the leg assertions. `cargo xtask live run script-teleport grid --region ferroan` asserts the same constants on the Ferroan run's own captures, with two documented differences: the Ferroan home leg sends `TeleportStart` 34 with no `DisableCancel` pre-start until Q482b binds the LSL bodies, and the spawn arrival carries Ferroan's own login lift — `movement_z`'s no-appearance 0.8, so (128, 128, 25.81) against the pin's (128, 128, 25.960001) — the gap [docs/found/Q82.md](../../docs/found/Q82.md) records. The GridUser home reads are not captured: they reach the grid Robust's in-process GridUserService, not a region proxy. Notes from this capture are in [docs/found/Q482c.md](../../docs/found/Q482c.md).