# Attach comparison

`attach.json` is built from one `cargo xtask live run attach grid --physics basicphysics` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (run `20480-1553544`), on a scratch build with the capture patch. The run printed `attach: fixture in <run>/grid/attach, 6 inbound packet(s) of the module's six and 25 object-update packet(s) behind them`, and its capture check printed `214 udp, 12 http, check passed, redact passed, replay passed`. Only the document is stored. The raw captures are not.

**This file is a sample of the pin's output, not an invariant of it.** Eight runs at the pin on this scenario were measured: four wrote these bytes (`20480-1292286`, `-1553544`, `-2735091`, `-2845822`) and four did not (`-2746053`, `-2809272`, `-2827589`, `-2839829`), each of the four differing only in the `12` or the `16` group — one with a third kill of a local id the pin kills twice by design, and three with a `12` group one to two datagrams longer or shorter than this one, repeats among them byte-identical to a datagram the same run had already sent 91 ms earlier under a different sequence number. [docs/found/Q571g.md](../../docs/found/Q571g.md) records all four with their sizes. A C# run against a second C# run is therefore green on four of eight, and a verdict on the `12` and `16` counts has to be read against that.

The harness owner (`ESTATE_OWNER` in `xtask/src/live.rs`, a test account on the local test grid) logs in and then `tools/bot/src/scenario/attach.rs` drives ten numbered steps:

1. Two boxes on the ground, at two positions.
2. A copy of each into the Objects folder, by take.
3. `395` `RezSingleAttachmentFromInv`: wear the first copy at `AttachmentPoint.LeftHand`.
4. `113` `ObjectDetach`: take it back off into the inventory.
5. `396` `RezMultipleAttachmentsFromInv`: wear both copies at once, one at LeftHand and one at Chest.
6. `397` `DetachAttachmentIntoInv`: take the second one back into the inventory by its item id.
7. `114` `ObjectDrop`: drop the first one.
8. `112` `ObjectAttach`: wear the dropped object again, now that it is on the ground.
9. Take the two ground boxes away, which closes the window.
10. Let the queued appearance save reach the avatar service.

Then the bot logs out, logs in again and waits for the arrival walk: the ground boxes are gone, so exactly one object comes back, the one step 8 left worn. The pass line is `attach: pass (the second arrival walk rezzed 1 object, the one the 112 left worn)`. On failure the scenario puts its objects away and logs out before it reports, so a red run leaves nothing worn behind, and the line it reports carries what the cleanup did — the handles it sent and the ones the region refused — rather than an `ok` it cannot witness. The put-away list belongs to one circuit and is emptied and re-keyed at the second login, because each circuit hands out its own local ids; a list that is not the open session's is refused rather than used on it. Both walks that watch the region note into it each object they scan rather than returning one at the end, so an object the region reported is in the list whether the step it arrived with went on, came up short of its count, or was refused; each is told what it is waiting for, since a box on the ground and an attachment on the avatar both arrive as a prim object update and only the delete takes a box away.

**The window.** It opens at the bot's first `395` and closes at its first `291` `DeRezObject` after that, so the login's own traffic and the tail after step 9 are both outside. The tail is outside because it is not repeatable: one C# run's tail held a `12` the other's did not. Inside it, `20480-1553544` ran from 2444 ms to 5886 ms and `20480-1773094` from 2058 ms to 5501 ms, both counted in milliseconds from the first record of that run's own `capture-udp.cap`.

**What is read.** The bot's six — `395`, `113`, `396`, `397`, `114`, `112` — and the region's seven: `12` ObjectUpdate, `15` ImprovedTerseObjectUpdate, `16` KillObject, `135` AgentAlertMessage, `160` ClearFollowCamProperties, `267` UpdateCreateInventoryItem and `270` RemoveInventoryItem. `13` ObjectUpdateCompressed and `14` ObjectUpdateCached are refused rather than skipped, because a run that produced one is not a run this comparison read. That is a guard, not a description of a setting: the pin defaults `SupportViewerObjectsCache` to true (`LLUDPServer.cs` 361, read from `[ClientStack.LindenUDP]` at 424), and the harness writes a key only for a stored scene or a prim capture (`xtask/src/grid.rs` 370–383), which this scenario is neither — its home store is `Standard`. The run's own region config, `config/RegionServer.ini` under the home region's directory, therefore carries a `[ClientStack.LindenUDP]` section holding only `CaptureFile`, and no `SupportViewerObjectsCache` key appears anywhere in the run directory, so the region carries the pin's default. None of the nine windows measured produced a `13` or a `14`. Every other datagram inside the window is left out, the `PacketAck` (`65531`) traffic among them — 20 to 23 across the nine windows measured, eight C# runs and one Ferroan run. `135` and `15` are read and are zero in this recording: the scenario refuses no alert and the region sent no terse update.

**Why grouped by type.** The document lists each type's datagrams in capture order and compares the lists, not the interleaving. The pin does not fix that interleaving: at step 6 its own two runs put the same three packets in opposite orders, `16`, `16`, `267` in one and `16`, `267`, `16` in the other, the `267` 15 ms from the `16` it steps over. Ferroan sends the `270` ahead of the `160` at step 7 where the pin sends them together. A comparison that read the order would be red between two runs of the same server.

**What is masked, and why.** Every datagram is re-encoded from its decoded message before an id is replaced, so one that does not re-encode byte for byte is refused rather than compared, and retransmissions are skipped as each circuit's own.

- **Ids and local ids** become their order of first appearance, `…a771…` and `0x1c0d…` bases; the account becomes `…0064`; a nil id stays nil. The item ids differ per run, because step 2's take copies make new inventory items.
- **The `AttachItemID` name value** is scanned in both forms the wire carries it: the sixteen binary bytes and the thirty-six hyphenated characters, the same replacement as for a structured field.
- **The region handle and the time dilation** are the region's own and follow each side's start.
- **`CreationDate`** in a `267` is a wall clock.
- **The two CRCs.** An `ObjectUpdate` block's CRC is the part's `PseudoCRC`, seeded from `DateTime.UtcNow.Ticks` and incremented on every mutation (`SceneObjectPart.cs` 463, written into the block at `LLClientView.cs` 7717). A `267` block's CRC is a checksum of the ids in that same block (`LLClientView.cs` 2908–2915). Neither carries anything the ids and the clock do not.
- **The avatar's own blocks.** An avatar's `ObjectUpdate` block and terse block carry its position and velocity, which follow each side's frame timing. `PCode.Avatar` is read once, over the whole capture, and every block whose local id it registered is dropped from the window's lists; a packet left without a block goes with them.
- **The sequence number and the ack bits.** A header's flags are masked to the reliable bit, and the sequence is the circuit's own.

Everything else is compared byte for byte. A body of at most 64 masked bytes is published as its hex and a larger one as its SHA-256, which keeps the file a digest plus representative literal cases rather than a dump. In this recording four of the six sent bodies are literals and so are the `16`s, the `160`s and the `270`; every `12` and every `267` is a digest, each of them over 64 bytes. No name, password, session id or address is in the file.

`cargo xtask live run attach grid --region ferroan --physics basicphysics` builds the same document from the Ferroan run's own capture and requires it to equal this file (`xtask/src/attach_capture.rs`, reached from `xtask/src/grid.rs`). A run that differs leaves its document at `<run>/grid/attach-ferroan.json` and names the first line the two differ on.

To record it again, under the live lock with a free port base:

```
UseSharedCompilation=false FERROAN_LIVE_PORT_BASE=20480 cargo xtask live run attach grid --physics basicphysics
cp .scratch/live/runs/<base>-<pid>/grid/attach/attach.json fixtures/attach/attach.json
```

Read the file before committing it.