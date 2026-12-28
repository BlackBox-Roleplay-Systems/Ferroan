# Lure acceptance fixture

Two files holding **one exchange**, recorded at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in a single run by
[tools/lure-acceptance-oracle](../../tools/lure-acceptance-oracle/README.md):

- **`request.bin`** — the 62 bytes packet 71 carries, written by the pinned
  `UtopiaSkye.OpenMetaverse` 1.2.9 encoder for a lure the reference viewer
  accepts. This is the half the reference client sends
  (`OpenMetaverse/AgentManager.cs` 2986–2993, at the 1.2.9 library
  [docs/REFERENCES.md](../../docs/REFERENCES.md) names).
- **`answer.txt`** — the ordered `TeleportStart` and `TeleportLocal` the pin's
  own region answered *those bytes* with, beside the rig's premises and the
  figures the exchange was taken over. The program decodes `request.bin` again
  with the pinned decoder — the read
  `LLClientView.HandleTeleportLureRequest` (`LLClientView.cs` 12280–12287) makes
  — and drives `LureModule.OnTeleportLureRequest` from what it read, so the two
  files cannot drift apart: the answer is an answer to this request.

`cargo xtask lure-acceptance verify` re-runs the rig and holds both files against
a fresh run, so a pin move fails until someone re-runs `generate` and confirms
the figures. Nothing here runs Ferroan and no Ferroan round trip is a fixture
(D150); the consumer
(`a_recorded_lure_acceptance_lands_the_viewer_where_the_pin_landed_it` in
[crates/ferroan-region/src/scene_call.rs](../../crates/ferroan-region/src/scene_call.rs))
sends `request.bin` over the region's own `CircuitServer` unedited and reads
every expectation out of `answer.txt`.

## `request.bin`

| bytes | field | value here |
| --- | --- | --- |
| 0–9 | the encoder's own header | `40 00 00 00 00 00 ff ff 00 47`, the last two bytes packet 71 little-endian — byte-identical to [oracle/packet/TeleportLureRequest.bin](../oracle/packet/TeleportLureRequest.bin)'s |
| 10–25 | `AgentID`, big-endian | `00000000-0000-0000-0000-000008630001`, the circuit's own agent |
| 26–41 | `SessionID` | `00000000-0000-0000-0000-000008630002`, the session `Viewer::open` seats |
| 42–57 | `LureID` | `00e90300-00e8-0300-2800-1e00c8000000` |
| 58–61 | `TeleportFlags`, little-endian | `04 00 00 00` = **4** = `ViaLure` |

The committed template packet differs in exactly those two places: it repeats
`00112233-4455-6677-8899-aabbccddeeff` three times and carries the flag word
`04 03 02 01` (`0x01020304`), which is why replaying it answers `TeleportFailed`
and why this fixture exists.

The `LureID` is `Util.BuildFakeParcelID`'s four-argument layout
(`Source/OpenSim.Framework/Util.cs` 2497–2507), and its **z-before-y** order is
Q863's own finding:

| bytes | slot | value |
| --- | --- | --- |
| 0–7 | region handle, little-endian | `00 e9 03 00 00 e8 03 00` = `(256000 << 32) \| 256256` |
| 8–9 | x, little-endian | `28 00` = 40 |
| 10–11 | **z**, little-endian | `1e 00` = 30 |
| 12–13 | **y**, little-endian | `c8 00` = 200 |
| 14–15 | zero | `00 00` |

The handle's high and low words are the region's *world* location, not its map
tile: `RegionInfo.RegionHandle` is `Util.UIntsToLong(WorldLocX, WorldLocY)`
(`RegionInfo.cs` 426–430) and `RegionLocX` is that figure divided by
`Constants.RegionSize` (397–401). A lure whose high word is not this region's is
a cross-region request, which is the template packet's case.

## `answer.txt`

Every line is `key value…` under `#` comments, and the header names the pin
revision.

| line | value | what it is |
| --- | --- | --- |
| `agent`, `session` | `…08630001`, `…08630002` | the circuit's own ids, so the recorded packet is the packet that circuit is logged in as |
| `region-tile-x`, `region-tile-y` | 1000, 1001 | the map tile `SceneHelpers.SetupScene` was handed |
| `region-world-x`, `region-world-y` | 256000, 256256 | the tile scaled by 256, which is where the rig's region sits |
| `region-size-x`, `region-size-y` | 256, 256 | a 256 m square, so (40, 200) is inside it |
| `region-handle` | 1099511628032256 | the pin's own `RegionInfo.RegionHandle` |
| `handle` | 1099511628032256 | the same figure the program packed the lure from — the two lines agreeing is the witness that the rig and the request name one region |
| `lure` | `00e90300-…` | the id above, as `UUID.ToString()` prints it |
| `request-bytes` | 62 | the length of `request.bin` |
| `request-flags`, `request-flag-name` | 4, `ViaLure` | the flag word written into the packet, and its name in the pin's enum |
| `decoded-agent`, `decoded-session`, `decoded-lure`, `decoded-flags`, `decoded-flag-name` | the same values | what the pinned decoder read back off those bytes, the read the client stack makes |
| `event 1` | `TeleportStart flags 4` | the first packet the region sent |
| `event 2` | `TeleportLocal flags 4 position 40 200 30 look 1 0 0` | the second, and the subject of the fixture |
| `sent-other` | `-` | nothing else reached the viewer, so those two rows are the whole answer |
| `flying`, `grid-god`, `allow-movement` | 0, 0, 1 | a walking normal resident with movement allowed |
| `presence-position` | 40 200 30 | where the pin's leg left the presence |

**`look` is (1, 0, 0) and not (0, 0, 0).** The handler passes `Vector3.Zero` as
the look direction (`LureModule.cs` 200) and `TeleportAgentWithinRegion`
rewrites a near-zero pair to `(1, 0, 0)` (`EntityTransferModule.cs` 753–759).
That rewrite is the pin's, and a port that forwarded the zero would land the
viewer facing nothing in particular and pass every other assertion here.

**The three premises are part of the recording, not decoration.** With no
`OnIsGridGod` handler registered `IsGridGod` answers true
(`Scene.Permissions.cs` 897–910) and `Teleport` folds `Godlike` (512) into the
flags (`EntityTransferModule.cs` 626–629); a flying presence folds `IsFlying`
(8192) at 746–747; and `Teleport` refuses a frozen agent at 656–661. Each would
change `event 2`'s flag word or turn the acceptance into a `TeleportFailed`, and
a fixture that did not record which rig produced it could not be told from a
different exchange. `grid-god 0` and `flying 0` are also what make the next
assertion true.

## What the consumer holds

The Rust test reads the fixture and asserts, in this order: the recorded agent
and session are the circuit's; `region-handle` and `handle` are the handle the
circuit installs, and `region-tile-x` is that world figure over 256; the lure
parses (`Util.ParseFakeParcelID`'s five-argument body, 2521–2528) to this
region's handle and to (40, 200, 30), and Ferroan's own
`land_id::build_fake_parcel_id_z` rebuilds the recorded id from them byte for
byte; `request-bytes` is `request.bin`'s length and `request-flags` is
`VIA_LURE` with the name `ViaLure` beside it; the `decoded-*` lines repeat the
encoded ones; `sent-other` is `-`; the three premises hold; the two event rows
are numbered 1 and 2 and named `TeleportStart` then `TeleportLocal`; the two
recorded flag words are equal to each other and to the request's; and the
recorded position is (40, 200, 30).

Then the wire: the bytes go out unedited, and the viewer reads **one**
`TeleportStart` and **one** `TeleportLocal`, the start first, **no**
`TeleportFailed`, the start carrying the recorded flag word, the local naming
the circuit's own agent with location id 2 (`LLClientView.cs` 2299–2306), and
its position, look direction and flag word equal to the recorded ones.

What the fixture cannot carry, and why the two earlier tests stay: the
cross-region refusal (the template packet's), the LSL `llTeleportAgent` leg that
carries `ViaLocation`
([script-teleport/neighbour.cap](../script-teleport/README.md)), and the
acceptance's effect on the frame beyond the two packets — `presence-position`
records that the pin's leg moved the presence to (40, 200, 30) and nothing here
replays that move.