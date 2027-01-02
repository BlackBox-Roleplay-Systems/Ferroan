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
five bounds Ferroan adds where the pin has none.

**No production door reaches it.** The receiving half of Q931 — the (333) decode
arm in `crates/ferroan-client/src/circuit.rs`, the `SceneCall` and `Inbound`
variants, the frame module that owns the per-agent collection, the region worker
that stores the assembled asset and the departure arm that ends an upload with
its circuit — is not built, and the eight sites it needs are surveyed with their
anchors in [docs/found/Q931.md](../../../docs/found/Q931.md) so the next lane
does not re-walk them. On this branch a viewer saving an edited shirt still
loses the edit, exactly as on `origin/main`. **Two rows carry the half that is
missing**, split out of this one by the manager's ruling of 1 January 2027
10:45. **Q984**, row P5.123, is the region's door for the upload: the (333) arm
and its chunks, the frame module, the store worker, the (334) back and the
departure arm, over the eight sites surveyed above. **Q985** is the
transaction-bearing inventory create and update: the three operations the pin
dispatches at `AssetXferUploader.cs` 257-267 — `CompleteCreateItem` (471),
`CompleteItemUpdate` (417) and `CompleteTaskItemUpdate` (451), reached from
`RequestCreateInventoryItem` (305) and `RequestUpdateInventoryItem` (341) and
held until the upload is complete — and the completion's store, item write and
transaction-bearing reply at 433-441. The ruling transfers the 1 January 06:09
review's first two findings to those two rows and leaves its third and fourth,
the refused chunk and the restored notice, here. Neither row is linked because
neither one's entry file exists on this branch. What the module has is the
machine, the recording that witnesses it, and the outbound datagram:
`AssetUploadComplete` is encoded in `crates/ferroan-client/src/entity_feed.rs`
and routed on the `Asset` bucket by both of `crates/ferroan-client/src/circuit.rs`'s
`avatar_bucket` and `crates/ferroan-scene/src/avatars.rs`'s `PacketCategory::of`,
which is where the pin writes it (`LLClientView.cs` 6044) and so a row no
classifier had to record as a deviation.

Its witnesses are `src/asset_xfer.rs`'s own twenty-seven tests,
`tests/asset_upload_fixture.rs`, which replays
`fixtures/xfer-upload/asset-upload.json` — eight cases recorded at the pin by
`tools/xfer-upload-oracle`, field by field, datagram by datagram and state by
state, and the document's `uuid_spellings` block beside them — and
`a_fed_asset_upload_complete_is_the_captured_datagram` in
`crates/ferroan-client/src/circuit_tests.rs`, which compares the outbound
datagram against the recording's own bytes. The five bounds are
[`asset-xfer.upload-bytes`](../../../docs/limits/asset-xfer.upload-bytes.md)
(6,000,000 bytes, taken from the parity route's `viewer_bakes.rs` 58 and not
invented), [`asset-xfer.open`](../../../docs/limits/asset-xfer.open.md) (32
uploads per agent),
[`asset-xfer.idle-ms`](../../../docs/limits/asset-xfer.idle-ms.md)
(120,000 ms, the terrain route's `TerrainUploadIdle` reused on this route so the
two age the same way),
[`asset-xfer.old-textures`](../../../docs/limits/asset-xfer.old-textures.md)
(256 pairs one old asset's text contributes to the wearable's permission check,
fifteen times the pin's own `AvatarWearable.MAX_WEARABLES`) and
[`asset-xfer.old-text-bytes`](../../../docs/limits/asset-xfer.old-text-bytes.md)
(the 6,000,000 bytes of that text the parse reads at all, which is
`asset-xfer.upload-bytes`'s figure and not a new one). Each reports through
`ferroan_diag` on the `scene` route.

The byte ceiling has a second face, and the round of 1 January 2027 that applied
the review's findings added it. A refusal drops the datagram's bytes and nothing
stopped a smaller final datagram carrying the last-packet bit from completing the
transfer anyway and handing back an asset short by exactly what was refused:
6,001,024 bytes fed in ordinary 1,024-byte datagrams, the 5,860th refused, and
5,999,996 completed. The transaction is poisoned instead. `refused` is set both on
the datagram that crossed the ceiling and on [`MAX_UPLOAD_BYTES`]'s second door —
`StartUpload`'s own `AssetData`, which 227-234 completes inside the request itself
and so never reaches a datagram, and which bounding only the first would leave
open — and from then on [`AssetXferUploader::refused`] answers true, every later
datagram is answered `PacketReply::Refused` without being appended,
[`request_update_item`] answers [`Held::Poisoned`] and writes nothing under an id
whose bytes were never accepted, and [`send_complete_message`] answers `None` and
leaves the state at `Uploading`. The pin has no counterpart to any of the four,
because it grows the buffer without end and so cannot leave bytes out. The readout
still fires once, on the crossing datagram and not on the ones after it:
`ferroan_diag::refuse` logs every call and throttles only re-entrancy, so a viewer
streaming past the ceiling would otherwise turn one refusal into one log line per
datagram. Three tests hold it —
`an_over_limit_inline_asset_is_refused_before_it_is_copied`, which checks the
length before any copy so the refusal cannot be bought with a 6 MB allocation;
`a_refused_chunk_makes_the_transaction_unable_to_complete`, which holds the
sequence above and measures the unfixed code's answer against it; and
[`a_held_update_writes_now_waits_completes_or_stores_nothing`]'s fourth case, which
holds [`Held::Poisoned`].

The same round restored the file's licence notice. `AssetXferUploader.cs` 2-25 is
the OpenSimulator BSD-3-Clause notice, and `docs/PORTING.md`'s BSD-3-Clause row
allows that licence for a ported file on the condition that the header keeps "the
original copyright lines and the BSD notice"; the file named its sources and its
revision, labelled Ferroan's changes with an MIT line and reproduced neither. The
ported part stays under the BSD notice and only Ferroan's changes are MIT. [The
attribution entry](../../../notice/q931-crates-ferroan-scene-src-asset-xfer.md)
already said the file retained the notice; before the fix it was describing the
rule and not the file.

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
the collection an old text contributes and not the cost of reading it — which is
the figure [`asset-xfer.old-text-bytes`](../../../docs/limits/asset-xfer.old-text-bytes.md)
now carries.
`a_line_that_passes_without_asking_does_not_spend_the_count`
holds the first and `the_old_textures_are_matched_at_the_index_the_last_pair_held`
the second.

Both of those bounds cost the mapping's completeness and not only its size, and
the 1 January 2027 review's first FIX is that. 685 replaces whatever an index
already held, so the last pair an old text read at an index is the one 596 must
compare against — which holds only while the walk reached the end of the text.
[`MAX_OLD_TEXT_BYTES`] can stop it inside a field and [`MAX_OLD_TEXTURES`] after
a whole pair, and either way an index the text assigns again past the stop is
left keyed at the pair the text went on to replace: a superseded texture that 596
exempts and the inventory service never hears about.

So `extract_textures_from_old_data` and [`AssetXferUploader::old_textures`]
answer an [`OldTextures`] carrying the pairs and an `established` figure, false
when either stop fired, and `validate_assets` keys its map only while that
figure is true. An unestablished mapping is 663-665's empty dictionary as far as
596 is concerned, so every texture the wearable names is asked at 602 and the
exemption degrades to the check it exists to skip rather than the port of 596
becoming a second rule; the pairs, the retention, both bounds' diagnostics and
their observed figures are unchanged. `None` old data is established and empty,
663-665's answer over `null` and not a cut, there being no old asset to have a
mapping of. Each bound's coverage of the repeated index sits in that bound's own
test after its readout assertion, for the ring reason the fifth bound's paragraph
below gives.

Three divergences are the item's and are recorded rather than closed. The first is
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

The third is the whitespace split, and the review's own follow-up rather than a
finding of the first round. 590 and 681 read a texture line with the
parameterless `line.Split()`, and .NET's parameterless `Split()` **preserves empty
fields**, while both of this module's reads go through `split_whitespace`, which
does not. A leading space therefore shifts every field one place along, so 592's
`new UUID(parts[1])` reads the index text and throws, and a run of separators
between the two figures puts `""` in `parts[1]` itself, where `new UUID("")`
throws; 630-633's per-line `catch` swallows either and skips the whole line without
decrementing `textures`. The port reads the two real ones instead, which makes it
the *more* permissive of the two rather than the stricter: a padded line costs it a
permission lookup, a `textures--` and possibly the `return 0` at 619-620, none of
which the pin reaches, and in `extract_textures_from_old_data` the same split costs
the old asset one pair in `allowed` that the port keeps. A trailing space alone is
harmless on both sides. Recorded rather than closed: the pin's face is read from
590-594 and 681-685 and **not measured**, because the oracle's probe invokes
`ValidateAssets` over the fixture's own texts and a padded case would mean
regenerating a 77,715-byte, eight-case document the reviewer matched byte for byte.
`a_padded_texture_line_is_read_where_the_pin_skips_it` holds the port's face over a
leading space, a run of separators and the unpadded control, and says which figure
each side answers.

The fourth is the integer strip, and it is the self-review's finding rather than
the review's. 586 and 677 read the `textures N` count with `Convert.ToInt32` and
593 and 684 read the index field with the same call, and all four of this
module's reads went through `str::trim` or `str::parse`. The two strips are not
the same: .NET's `NumberStyles.Integer` allows U+0009 through U+000D and U+0020
and nothing else, while `str::trim` strips every character `char::is_whitespace`
counts and `str::parse` strips nothing at all. Of the twenty spellings
[fixtures/friends/dotnet-parse.json](../../../fixtures/friends/dotnet-parse.json)
records at the pin, **seven** answered differently — `nbsp-leading`,
`nbsp-trailing`, `nel-leading` and `figure-space-trailing` were taken here and
refused at the pin, and `trailing-nul`, `double-nul` and `space-then-nul` were
refused here and taken at the pin. All four reads now go through
`ferroan_services::parse_i32`, the port of `Int32.TryParse` the permission read
already moved to, and that port's own record names the probe which settles which
characters belong: `int.TryParse`, `uint.TryParse` and `Convert.ToInt32` were
each asked on the .NET 10 the pin ships. **Closed rather than recorded**, unlike
the three above, because closing it costs nothing — no fixture is regenerated, no
viewer-visible behaviour moves, because a wearable's own text is machine-written
and what moves is only noncanonical text, which moves towards the pin — and the
measurement was already in the repository.
`a_texture_count_is_read_as_the_pins_integer_parser_reads_it` drives the twenty
through both count reads under both cultures, observable as the pairs the
old-texture read keeps and as the mask `validate_assets` answers, and
`a_texture_index_is_read_as_the_pins_integer_parser_reads_it` drives the six
spellings that carry no whitespace at all through both index reads. Measured at
both ends: 26 tests green with the port, and with the four reads put back the
same build reddens exactly those two and nothing else, the first divergence
landing at `nbsp-leading`.
The fifth bound came from the self-review rather than the review, and it is the
one figure the four above left open. `asset-xfer.old-textures` bounds what an old
asset's text **contributes** and nothing bounded what it **costs to read**:
`extract_textures_from_old_data` hands the whole of `m_oldData` to a decode and
walks every line of it, and `m_oldData` is the stored asset's length and not the
upload's — `AgentAssetsTransactions.cs` 200-202 fetches the asset the item
pointed at, and neither `asset.remote-body` (16 MiB, a hypergrid hop) nor
`http.asset-body` (50,000,000, a bake read) is on this route. The pin is the same
there: `Encoding.ASCII.GetString(m_oldData)` at 666 and a walk of every line, so
the row's own arithmetic — 171,428 pairs from a 6 MB text — was the outside value
running unbounded through a decode and a loop. [`MAX_OLD_TEXT_BYTES`] now cuts the
bytes at 6,000,000 before they are decoded, reports under `asset-xfer.old-text-bytes`
with the text's true length, and parses the slice, so the retention bound's
observed value for a longer text is the pairs in the part that was read. The
figure is `asset-xfer.upload-bytes`'s and not a new one, because it answers the
same question — the largest asset this route handles — and an old asset bigger
than the largest asset the route will upload is not one this route replaces; that
also makes 171,428 the worst case the parse can now reach, which is what the
retention cap's margin was always measured against.
`an_old_text_past_the_byte_ceiling_is_cut_and_the_cut_is_reported` holds the
boundary and what the cut costs, in pairs and not in figures: a control text one
filler line shorter than the ceiling yields every pair it names, and the same text
one filler longer has its last tail cut where the ceiling falls, so the uuid field
loses characters, 683's read refuses it and the pair the text named is gone, while
the byte bound reports the text's true length and not the ceiling. Both texts name
fewer pairs than the retention cap's 256, and that is deliberate: `ferroan_diag`
pushes one ring line per limit id per `RATE_INTERVAL` — sixty seconds — and
suppresses the rest, so two tests of this module reporting one id would leave the
second reading the first's line out of the readout, and the retention bound's
figure belongs to
`the_old_textures_past_the_cap_are_dropped_and_the_total_is_reported` alone.

That test's second half is the review's own coverage, a repeated index spanning
the cut: index 0 assigned twice with the second assignment past the ceiling, so
the pair the parse retains at index 0 is the one 685 replaced. Two texts a filler
line apart — 60,605 filler lines under the ceiling and 60,606 over it — are then
put through `validate_assets` three ways: the cut text's own single pair refuses
the wearable that names it, the same pair keyed as established exempts it and
answers the full mask, and the control's mapping exempts the texture 685 kept.
The flag is the one figure between the first two.
`the_old_textures_past_the_cap_are_dropped_and_the_total_is_reported` holds the
same three calls with 256 pairs, which is the cap and is established, and with
257, whose dropped pair is the one 685 applied.

Every figure in the test is derived from the ceiling rather than written down
twice, so moving the ceiling moves the test's boundary with it.

Writing that bound turned up a fifth divergence, and it is recorded rather than
closed. Both of the pin's decodes are `Encoding.ASCII` — 573 for the new asset's
`m_asset.Data` inside `ValidateAssets`, 666 for `m_oldData` — and ASCII maps every
byte at or above 0x80 to `?`, one character per byte. Both of this module's reads
go through `String::from_utf8_lossy`, which maps a valid multi-byte sequence to
one `U+FFFD`-or-better character and each malformed byte to one `U+FFFD`. The two
agree on every byte below 0x80 and so on every line of a wearable's own
machine-written text, and they part on a body carrying high bytes: a field of 32
hex characters followed by a two-byte sequence is 33 characters at the pin and 32
here, which is the difference between the over-length truncation `new UUID`
performs and the exactly-32 rule `omv_uuid_parsed` performs — the divergence the
second one above already records, reached by a different route. Not measured and
not closed: the oracle's probe would have to feed both decodes a non-ASCII body
and compare, which means regenerating the eight-case document, and the route has
no production caller yet (see **No production door reaches it** above) for the
disagreement to reach a viewer through. Closing it is a helper that substitutes
`?` for every byte at or above 0x80, and the round that wires the receiving half
is the one to close it in, beside the salt and the uuid field. The cut's own seam
— a ceiling in bytes landing inside a multi-byte character — is only reachable in
that same non-ASCII text, and the lossy decode answers it with one `U+FFFD` at the
seam rather than a panic.
