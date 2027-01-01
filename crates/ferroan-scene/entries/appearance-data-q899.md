## The stored appearance row and the two halves it carries

`src/appearance_data.rs` (Q899, part 4) is the form of the `appearance_data`
column of `persistent_bots`. The pin writes it as the UTF-8 bytes of
`SerializeLLSDXmlString(sp.Appearance.Pack(new EntityTransferContext()))`
(`BotPersistenceManager.cs` 294–310 at Pin10 `7dbaf74dd6`, and the same pair on
the dirty row's UPDATE at 710–731) and reads it back in `SpawnBot` as
`DeserializeLLSDXml` into a `new AvatarAppearance()` whose `Unpack` fills it
(1074–1091, `AvatarAppearance.Unpack` 939–1069). `Pack` is the wide form: beside
the serial, the height and the hover it writes `wearables` layer by layer through
`AvatarWearable.Pack` (`AvatarWearable.cs` 119–132) and `attachments` through
`AvatarAttachment.Pack` (`AvatarAttachment.cs` 58–66), so a bot's stored look
carries what it wears and what it has on.

The context decides the shape and the module fixes it. `new
EntityTransferContext()` takes `OutboundVersion =
VersionInfo.SimulationServiceVersionSupportedMax`, 0.8 (`EntityTransferContext.cs`
34–40, `VersionInfo.cs` 79), so `Pack` takes its `sendPV8` branch — `te8` rather
than the `textures` face list, and `wrbls8` for the layers past
`MAXWEARABLE_PV7` (781–845) — and a row this region writes is always the PV8
shape. `unpack` reads that shape and nothing else: a `textures` array is a face
list `AvatarLook::texture` has no room for, since that field holds the bake bytes
and not the faces they were baked from, so a row carrying only it answers no
texture rather than a face list rebuilt into bytes nobody asked for. The
wearable layers come back as `wearables` followed by `wrbls8`, **concatenated and
not interleaved**, because `Unpack` allocates `wears.Count + wears8Count` layers
(978) and fills the second run at `i + wears.Count` (984–985): the order the pin's
own `Pack` wrote them out and not the type index they came from.

Three divergences are the module's own and are named in its code. `Unpack` starts
from the constructor appearance and overwrites what the map holds, so a key the
row lacks leaves `SetDefaultTexture`'s entry and `SetDefaultParams`' parameters
behind; `Stored` answers what the row **held** instead — an empty vector and a
zero — because this crate's look has no default to fall back to
(`crate::bot::empty_appearance`, Q631) and inventing one would put a value in a
row that never carried it. `AvatarLook` carries no serial, so `pack` writes the
zero an appearance Ferroan built never set and `Stored::serial` reports what the
row held. `bakedcache` and `bc8` are left out because the look carries no
`m_cacheitems` and the pin omits both when that is null (847–855).

Two bounds the pin does not have, both under `avatar.rows`' 4,096 and reported
through `ferroan_diag::refuse` on route `bot.load-persistent`: the layer count an
`Unpack` resize would allocate (978) and the length of the attachment append loop
(1053–1056). Every other refusal is a value the pin's one `try` (960–1063) would
throw on and its catch would take for the constructor appearance — a document that
is LLSD and not a map, an array key holding something else, a wearable **layer**
that is not an array (981, 985), a `serial` that is not a number — and
`AppearanceDataError` carries all of them so the caller lands on the constructor
appearance the way `SpawnBot` does and not on a refusal of the bot.

The layer's own cast is the last of the three element casts in the rows this
module reads that the pin makes with no type test of its own, and Q899's
first-pass review named it. `Unpack` type-tests each of the three keys — `wrbls8`
at 967 and 969, `wearables` at 973 and 975, `attachments` at 1050 and 1052 — and
then casts every element with no test of its own: 981 and 985 for a layer, 1055
for an attachment record. (The `bakedcache` and `bc8` loops at 1013 and 1026 do
the same, and this module reads neither.) The catch at 1064–1067 logs "unpack failed
badly" and returns, so a row whose `wearables` array holds one element that is
not an array leaves `m_wearables` resized at 978 and holding nulls past the
element that threw — an appearance whose layer count is right and whose contents
no caller can read, recorded in
[docs/tranquillity-bugs/avatar-appearance-unpack-leaves-null-layers.md](../../../docs/tranquillity-bugs/avatar-appearance-unpack-leaves-null-layers.md).
Ferroan does not reproduce the swallow. `Llsd::as_array` answers the empty slice
for anything that is not an array rather than `None`, so reading a layer through
it unguarded pushed an empty layer and a corrupt row read back as a resident
wearing nothing at that type; `unpack` now tests the element with `is_array` and
answers `AppearanceDataError::Value`, which the key's own cast and the attachment
element's cast already answered. AGENTS §1 reproduces a reference bug only where
something depends on it, and what depends on the pin's half-built appearance is a
null dereference — at 266 in the wide copy, at 528 in `SetWearable` — and not a
value any viewer or server reads.

Nothing calls `pack` or `unpack` from production yet. The column has no producer:
`crate::bot_persistence::PersistentBotWrite::appearance` is opaque bytes a test
fills. What this module adds is the form and the bounds, so the door that lands
writes through one and the read that lands reads with one.

The form is witnessed rather than asserted. [tools/outfit-oracle](../../../tools/outfit-oracle/README.md)
runs the pin's own `Pack` and `Unpack` over two outfits that differ in one
wearable layer and one attachment record and records the row each writes beside
the ids each reads back out of it, and
`crates/ferroan-scene/tests/outfit_recording.rs` holds `unpack` against the pin's
serialized row and `pack` against its key order, its two binaries and its ids.
The key order the recording shows is the one this module writes: `serial`,
`height`, `aphz`, `wearables`, `te8`, `visualparams`, `attachments`, with no
`textures`, no `wrbls8` at fifteen layers and no `bakedcache`.