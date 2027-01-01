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
four bounds Ferroan adds where the pin has none.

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

Its witnesses are `src/asset_xfer.rs`'s own twenty-one tests,
`tests/asset_upload_fixture.rs`, which replays
`fixtures/xfer-upload/asset-upload.json` — eight cases recorded at the pin by
`tools/xfer-upload-oracle`, field by field, datagram by datagram and state by
state, and the document's `uuid_spellings` block beside them — and
`a_fed_asset_upload_complete_is_the_captured_datagram` in
`crates/ferroan-client/src/circuit_tests.rs`, which compares the outbound
datagram against the recording's own bytes. The four bounds are
[`asset-xfer.upload-bytes`](../../../docs/limits/asset-xfer.upload-bytes.md)
(6,000,000 bytes, taken from the parity route's `viewer_bakes.rs` 58 and not
invented), [`asset-xfer.open`](../../../docs/limits/asset-xfer.open.md) (32
uploads per agent),
[`asset-xfer.idle-ms`](../../../docs/limits/asset-xfer.idle-ms.md)
(120,000 ms, the terrain route's `TerrainUploadIdle` reused on this route so the
two age the same way) and
[`asset-xfer.old-textures`](../../../docs/limits/asset-xfer.old-textures.md)
(256 pairs one old asset's text contributes to the wearable's permission check,
fifteen times the pin's own `AvatarWearable.MAX_WEARABLES`). Each reports through
`ferroan_diag` on the `scene` route.

The wearable fork's two deviations from the pin were closed here and are no longer
divergences. 598's `continue` jumps over the `textures--` at 627, so a line that
passes as a default id, as the zero id or as the old asset's own leaves the count
where it was; this module decremented there and so accepted wearables the pin
refuses. And 685's `result[id] = tx` replaces whatever a repeated index already
held, so 596 compares the *last* pair an old text read at an index, where a scan of
the pairs would answer "any pair at this index". `validate_assets` now builds the
pin's dictionary as a `HashMap<i32, Uuid>` — last wins — which is also what makes
each line O(1) rather than a scan of the whole collection. The scan was Ferroan's
own and not the pin's: `ContainsKey` and `[id]` at 596 are O(1) on a
`Dictionary<int, UUID>`, so what `asset-xfer.old-textures` bounds is the size of
the collection an old text contributes and not the cost of reading it.
`a_line_that_passes_without_asking_does_not_spend_the_count`
holds the first and `the_old_textures_are_matched_at_the_index_the_last_pair_held`
the second.

Two divergences are the item's and are recorded rather than closed. The first is
the salt. The pin salts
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

The second is the uuid field. 592 and 683 read it with `new UUID(parts[1])`,
OpenMetaverse's constructor and not `UUID.TryParse`, and the two do not take the
same text: the constructor trims ASCII spaces and then takes the first 36
characters when they are dashed and the first 32 when they are compact hex,
over-length fields included. Ferroan reads it through `objects::omv_uuid_parsed`,
the port of `TryParse` that `ferroan-scene`, `ferroan-region` and `ferroan-services`
read wire and database uuid text through, and that accepts only a field of exactly
32 or 36 characters, so the two disagree on three of the twenty-one spellings the
oracle measures — a trailing tab and the two over-length fields — and Ferroan skips
the line where the pin reads it. The measurement is the document's `uuid_spellings` block and
`the_uuid_spellings_are_read_as_the_pins_constructor_reads_them` compares the port
against it, taking the disagreement set from the block rather than writing it down
twice. Closing the divergence means a parse that truncates, which would widen what
every other reader of the helper accepts; a viewer does not send an over-length
field, so the decision stands and the test says which spellings it rests on.