# `src/asset_xfer.rs` — the pin's UDP asset upload as a pure state machine

Q931 (row P5.121) adds `src/asset_xfer.rs` at the crate root, beside
`src/xfer_upload.rs` and not under `src/frame/`: the pin's
`AssetXferUploader` (`Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AssetXferUploader.cs`
37-697 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), its per-agent
`AgentAssetTransactions` (42-207) as `Uploaders`, and that module's per-agent
collection (`AssetTransactionModule.cs` 108-139) as `AgentUploads`. Like
`xfer_upload.rs` it holds no clock, sends nothing and routes nothing: it answers
with the messages the caller sends and the work the caller posts, so the whole
upload is testable without a region. The module's own `//!` header carries the
pin's line ranges, the two differences from the terrain machine that are the
pin's own — no packet ordering, and the confirm outside every branch — and the
three bounds Ferroan adds where the pin has none.

**No production door reaches it.** The receiving half of Q931 — the (333) decode
arm in `crates/ferroan-client/src/circuit.rs`, the `SceneCall` and `Inbound`
variants, the frame module that owns the per-agent collection, the region worker
that stores the assembled asset and the departure arm that ends an upload with
its circuit — is not built, and the eight sites it needs are surveyed with their
anchors in [docs/found/Q931.md](../../../docs/found/Q931.md) so the next lane
does not re-walk them. On this branch a viewer saving an edited shirt still
loses the edit, exactly as on `origin/main`. What the module has is the machine,
the recording that witnesses it, and the outbound datagram: `AssetUploadComplete`
is encoded in `crates/ferroan-client/src/entity_feed.rs` and routed on the
`Asset` bucket by both of `crates/ferroan-client/src/circuit.rs`'s
`avatar_bucket` and `crates/ferroan-scene/src/avatars.rs`'s `PacketCategory::of`,
which is where the pin writes it (`LLClientView.cs` 6044) and so a row no
classifier had to record as a deviation.

Its witnesses are `src/asset_xfer.rs`'s own seventeen tests,
`tests/asset_upload_fixture.rs`, which replays
`fixtures/xfer-upload/asset-upload.json` — eight cases recorded at the pin by
`tools/xfer-upload-oracle`, field by field, datagram by datagram and state by
state — and `a_fed_asset_upload_complete_is_the_captured_datagram` in
`crates/ferroan-client/src/circuit_tests.rs`, which compares the outbound
datagram against the recording's own bytes. The three bounds are
[`asset-xfer.upload-bytes`](../../../docs/limits/asset-xfer.upload-bytes.md)
(6,000,000 bytes, taken from the parity route's `viewer_bakes.rs` 58 and not
invented), [`asset-xfer.open`](../../../docs/limits/asset-xfer.open.md) (32
uploads per agent) and
[`asset-xfer.idle-ms`](../../../docs/limits/asset-xfer.idle-ms.md)
(120,000 ms, the terrain route's `TerrainUploadIdle` reused on this route so the
two age the same way). Each reports through `ferroan_diag` on the `scene` route.

One divergence is the item's and is recorded rather than closed. The pin salts
the derived asset id with the viewer's **secure** session
(`LLClientView.cs` 533 sets `m_secureSessionId` from
`sessionInfo.LoginInfo.SecureSession`, a different value from the `m_sessionId`
at 532, and 10340 combines with the first), and Ferroan's circuit carries
neither: `CircuitExpect` holds no session secret and the frame's `ViewerLink`
holds none, across some sixty and 142 construction sites respectively. The
machine therefore salts with the transaction id and the avatar id the packet
arrived on. A viewer never computes the value — it reads the id off
`AssetUploadComplete`'s `UUID` and off the repointed item — so nothing on the
wire changes, but the id itself differs from one a C# region beside this one
would derive for the same transaction, which on a mixed grid is a cache-key
disagreement and not a broken save. The fix when it comes is one field on
`CircuitExpect` set at the region's admission.