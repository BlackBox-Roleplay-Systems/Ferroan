# The recording replays the machine, and the machine has no door

Q931 (row P5.121) is **not complete**, and nothing on its branch is a part a
viewer can use. A viewer saving an edited shirt, skin or body shape still loses
the edit on this branch exactly as it does on `origin/main`: the
`AssetUploadRequest` (333) the viewer sends has no decode arm in
`crates/ferroan-client/src/circuit.rs`, so it clears `valid_packet_ids` — the
template marks it `NotTrusted` and carries no `AgentData`, so `id_check` answers
`None` and no id check runs — is acknowledged, and is then dropped by a dispatch
with no arm for it. The `SendXferPacket` (18) that would carry the pieces *does*
reach the scene, but only through the terrain door: `Inbound::XferUploadPacket`
goes to `scene.apply_xfer_upload_packet`, which returns at its first `else` when
the region holds no terrain upload and answers nothing when the id is not the
one it holds (`XferUploadReply::Foreign`). So neither packet is followed and the
transaction id is never named.

**Two rows carry the missing half**, split out of this one by the manager's
ruling of 1 January 2027 10:45: **Q984**, row P5.123, the region's door for the
upload, and **Q985**, the transaction-bearing inventory create and update — the
three operations the pin dispatches at `AssetXferUploader.cs` 257-267, reached
from `RequestCreateInventoryItem` (305) and `RequestUpdateInventoryItem` (341),
and the completion's store, item write and transaction-bearing reply at
433-441. The ruling transfers the 1 January 06:09 review's first two findings to
those two rows and leaves its third and fourth, the refused chunk and the
restored notice, here, so neither absence named below is a finding against this
branch. Neither row is linked because Q985 stacks on Q984's branch and neither
exists on this one.

What the branch does carry is witnessed, and witnessed against the pin and not
against Ferroan's own reading of it. `fixtures/xfer-upload/asset-upload.json`
records eight cases at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` through
`tools/xfer-upload-oracle`, and `crates/ferroan-scene/tests/asset_upload_fixture.rs`
replays them against `crates/ferroan-scene/src/asset_xfer.rs` field by field,
datagram by datagram and state by state. That replay is the strongest evidence
the branch has and it is also the narrowest: it drives the state machine
directly, through the same calls the frame would make, and **not** through a
running region. Every byte it compares came out of the C# recording; two figures
the recording holds are deliberately not reproduced and are named in the test's
module doc — `stored_asset` is null in every case because each asks
`storeLocal`, and `old_data_bytes` is 0 throughout. `validate_assets_returned`
is reproduced at the pin's own 2147483647 and not at a number Ferroan chose.

Three witnesses the branch does **not** have, recorded as pending and not as
passed, as [AGENTS.md](../../../../AGENTS.md) §7 requires:

* **No viewer has saved a wearable on this branch.** The brief's own test — edit
  a shirt, save it, log out, log in, and find the new asset on the item — has not
  been run, and cannot be until the door is wired.
* **No live grid and no two-server compare.** Nothing here has run beside a C#
  region, so none of the divergences the item records is measured against a
  real peer, and the first a live grid would settle is the salt: the pin salts
  the derived asset id with the viewer's *secure* session (`LLClientView.cs`
  533 and 10340) and Ferroan's circuit carries no session secret at all, so
  the machine salts with the avatar id instead. A viewer never computes the
  value, so no byte on the wire changes, but a C# region beside this one would
  derive a different id for the same transaction. The finding, the two records
  that hold the secret and the reason threading it to the frame is not a
  change to this item, are in [docs/found/Q931.md](../../../found/Q931.md).
* **The eight sites the receiving half needs are surveyed and not built.** They
  are named with their anchors in the same file so the next lane starts from a
  map and not from a re-walk, and the two rows that build them are Q984 for the
  door and Q985 for the inventory save. The brief's rule — a door counts only
  when it is reached in the running region, and a door that only a unit test
  reaches is not done — is why this branch hands in the machine and not a
  claimed part.