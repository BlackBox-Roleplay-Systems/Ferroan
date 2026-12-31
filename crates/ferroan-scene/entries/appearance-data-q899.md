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
and fills the second run at `i + wears.Count` (983–990): the order the pin's own
`Pack` wrote them out and not the type index they came from.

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
`Unpack` resize would allocate (983–990) and the length of the attachment append
loop (1047–1059). Every other refusal is a value the pin's one `try` (960–1063)
would throw on and its catch would take for the constructor appearance — a
document that is LLSD and not a map, an array key holding something else, a
`serial` that is not a number — and `AppearanceDataError` carries all of them so
the caller lands on the constructor appearance the way `SpawnBot` does and not on
a refusal of the bot.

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