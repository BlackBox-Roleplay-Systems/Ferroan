# Seeded sit-target capture

The source is Tranquillity Pin10 (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`). The home region runs in a C# process with BasicPhysics and loads a fresh copy of the [prim-updates fixture](../prim-updates/README.md) extended by [sit.sql](sit.sql), which seeds one prim (`65000000-0000-4000-8000-00000000000d`, "sit target") with an `llSitTarget` offset and rotation. The committed prim-updates store stays at eight parts; the extension is applied to a disposable copy and the compressed capture does not apply it. The rider sends an explicit `AgentRequestSit` for that prim.

`llSitTarget` assigns `SitTargetPosition` and `SitTargetOrientation` only (`LSL_Api.cs` 8547-8548); `SitTargetActive` stays null, so `IsSitTargetSet` derives true from the non-zero offset (`SceneObjectPart.cs` 159-172). `sit.sql` seeds exactly that post-`llSitTarget` state: offset (0.75, -1.5, 2.25), rotation (0.5, 0.5, 0.5, 0.5), camera eye (0.125, 0.25, -0.5) and at (-0.125, -0.25, 0.5) offsets, mouselook on, and a zero sit-active range so the distance check stays out.

On `AgentRequestSit`, `HandleAgentRequestSit` finds the target (`ScenePresence.cs` 3438) and `SendSitResponse` (3483) takes the explicit-target branch (3503-3506): because `IsSitTargetSet` and `SitTargetAvatar` is zero, the response carries `part.SitTargetPosition` and `part.SitTargetOrientation`, and the request's own offset is discarded. It then sends `ControllingClient.SendSitResponse` (3556) with the prim's camera offsets and mouselook flag, records `m_requestedSitTargetID`, and calls `HandleAgentSit` inline (3560-3561).

The fixture keeps the rider's circuit: the seeded prim's own update at its stored site (142, 128, 40), the `AgentRequestSit` carrying the bot's distinct offset (1.5, -2.25, 3.125), the `AvatarSitResponse` carrying the seeded sit target (0.75, -1.5, 2.25), the seeded rotation, the seeded camera eye and at offsets and the true mouselook flag, the seated avatar block parented to the prim, and the `AgentSit` confirmation. The response's sit position is the seeded target, not the request offset, which is what tells the explicit branch apart from the engine branch.

The ObjectUpdate `OwnerID` is the looped-sound muting hack and carries an owner only for a non-null sound; this prim's sound is the nil UUID, so the fixture holds a nil owner and no owner UUID. The rider's identifiers are replaced by an alias and the session by nil.

## Reproduce

Build the pinned server with `cargo xtask live build`. From the worktree, run `cargo xtask live run seeded-sit grid --physics basicphysics` under the shared live lock with a free port base and `UseSharedCompilation=false`. Set `FERROAN_LIVE_PORT_BASE` to that base, `FERROAN_REF` to the reference root, and keep `TMPDIR` and `CARGO_TARGET_DIR` under the worktree's `.scratch/`.

The last report line names the extracted directory. To repeat extraction from the same stopped grid, use `cargo xtask live seeded-sit-fixtures <grid-capture-directory>`. Raw proxy and UDP captures stay in scratch.

To install a new capture, set `capture_dir` to the extracted directory. From the worktree root:

```sh
cp "$capture_dir/rider-sit.cap" fixtures/seeded-sit/rider-sit.cap
(cd fixtures/seeded-sit && sha256sum rider-sit.cap > SHA256SUMS)
```

## Files and replay

The viewer file uses the repository's FERROCAP1 format. Extraction checks that each decoded datagram to be filtered or redacted re-encodes to the original bytes before removing unrelated blocks or replacing identifiers. It requires one login `QUERYACCESS` with `viaTeleport` true for the rider on the home region, a pinned arrival channel naming the revision, and exactly one sit request, response, confirmation and seated block, in that order. A fresh capture can have different packet sequences, local IDs and timing.

`cargo test -p xtask replay_pin10_seeded_sit_target_exchange` reads the viewer stream, verifies it against SHA256SUMS and replays the exchange. `one_byte_in_the_sit_datagram_fails_reencode` changes one byte of the sit request and requires the extractor to reject it. The comparison test in `crates/ferroan-scene` reads the same fixture and checks the Ferroan sit response and seated block against it. Notes from this capture are in [docs/found/Q198b.md](../../docs/found/Q198b.md).