## The stored appearance row and the two halves it carries

`src/appearance_data.rs` (Q899, part 4) is the form of the `appearance_data`
column of `persistent_bots`. The pin writes it as the UTF-8 bytes of
`SerializeLLSDXmlString(sp.Appearance.Pack(new EntityTransferContext()))`
(`BotPersistenceManager.cs` 294–310 at Pin10 `7dbaf74dd6`, and the same pair on
the dirty row's UPDATE at 710–731) and reads it back in `SpawnBot` as
`DeserializeLLSDXml` into a `new AvatarAppearance()` whose `Unpack` fills it
(1074–1091, `AvatarAppearance.Unpack` 939–1068). `Pack` is the wide form: beside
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

Three divergences were the module's own and are named in its code. Q899's
second-pass review closed the first and FIX 5 closed the other two. `Unpack`
starts from the constructor appearance and overwrites what the map holds
(941–943), so a key the row lacks leaves `SetDefaultWearables`' fifteen slots,
`SetDefaultTexture`'s entry, `SetDefaultParams`' parameters and the constructor's
1.9 height behind; `unpack` now answers those four for the absent keys and not an
empty vector and a zero (FIX 6). The
height is the one of the four no row in the module's tests carried: every case
that unpacked a row without the key checked its outfit, its cache or its
binaries, so `real_or`'s absent arm could answer zero and leave all 5705 of this
crate's lib tests green. The case that holds it,
`a_row_carrying_layers_replaces_the_defaults_and_an_empty_one_does_not`, unpacks
a row carrying neither float and requires 1.9 and the hover's zero, the second
being `real`'s own and not a constructor's: 955–956 writes
`AvatarPreferencesHoverZ` inside its `TryGetValue` as 957–958 does `SetSize`,
and 178 declares the property with no initializer, 250 and 343 setting it to
zero beside the size. The ground that justified the empty answer — this
crate's look has no default to fall back to, `crate::bot::empty_appearance`, Q631 —
holds for a look this crate *builds* and not for a row the pin *wrote*, and a
valid short row that read back as a resident wearing nothing was the bug. The
defaults are witnessed and not asserted here: `fixtures/outfit/outfits.txt`'s
`default_layers` and `default_bakes` header figures and the `te8` and
`visualparams` its recorded rows carry, and `fixtures/avatar/appearance.json`'s
`constructor` read, are compared against them in
`the_defaults_a_short_row_restores_are_the_bytes_the_pin_recorded`, and neither
file was written by this module. The defaults are installed *after* the layer
bound below and not before, because 978 replaces the constructor's fifteen
wholesale rather than adding to them and charging them against `avatar.rows`
would refuse a row the pin reads.

The other two were one divergence and not two, because both fields live in the
same place: `AvatarLook` carries no serial and no baked cache, so `pack` always
wrote the zero an appearance Ferroan built never set (785) and dropped
`bakedcache` and `bc8`, which the pin writes when `m_cacheitems` is not null
(845–853) and omits when it is. A row read out of the column and saved again lost
both — the serial it had just read at 953–955 and the cache the same read took at
1010–1035 — although the pin's wide copy carries each across a save (256 for
`m_serial`, 278–281 for `m_cacheitems` under `copyBaked`). `Imported` is the pair
now, held beside the look by a caller that loaded a row and hands it to `pack`,
and `Stored::imported` is what `unpack` fills. It is not two fields of the look:
134 `AvatarLook` literals across this crate and `ferroan-region` would each have
to name two fields one stored row carries, and an appearance Ferroan *builds* has
neither — `m_serial` starts at zero (184) and the parameterless constructor never
touches `m_cacheitems` (70) — so `Imported::default` is that appearance and
`pack` over it writes the zero serial and neither cache key, which is the shape
every recorded row has.

The cache read carries the pin's nesting and not a flat one: `bc8` is read only
*inside* the `bakedcache` branch (1023), so a row carrying `bc8` and no
`bakedcache` leaves `m_cacheitems` null and both keys dropped together, and a
`bakedcache` that is not an array takes the branch past (1007) rather than
answering `Value` — the one place in this reader where a wrong-typed key is not an
error, because 1007 type-tests before it casts. Both loops start from
`WearableCacheItem.GetDefaultCacheItem`'s forty-five entries (1010) and overwrite
by `textureindex`, skipping an index outside `0..TEXTURE_COUNT` (1016, 1029) and
nulling `TextureAsset` on every record they touch (1020, 1033), which is why
`BakedCacheRecord` has no such field. On the write, `BAKE_INDICES` (63) is the
slot each of the eleven records stands for and not its position, so `bakedcache`
names slots 8, 9, 10, 11, 19 and 20 and `bc8` names 40 through 44.

The review's round named a fourth divergence inside that cache half, and it is a
format one and not a field one (Q899's review FIX 5).
`WearableCacheItem.BakedToOSD` (147) writes the record's `textureindex` with
`OSD.FromUInteger(item.TextureIndex)` over a `uint` field (36), and in the pinned
libopenmetaverse that constructs an `OSDBinary`: four bytes big endian
(`OpenMetaverse.StructuredData/StructuredData.cs` 812). The review serialized
index 8 with that library and obtained `<binary>AAAACA==</binary>`, which read
back as 8; the same element in a baked-cache row made this module answer
`AppearanceDataError::Value` at 594, because `number` took an integer and a real
and refused everything else. Ferroan's writer emitted an integer and its reader
refused a binary, so the two directions were broken in opposite places and a round
trip through Ferroan witnessed neither: a row Ferroan wrote read back fine at the
pin, because the same coercion answers an `OSDInteger` itself
(`fixtures/region-write/cases/coerce.txt` 32, `Integer:42 -> 42`), and only a row
the pin wrote failed here. Both sides go through `Llsd::uint` and the `Binary` arm
now, and the arm reads the override's own rule — `OSDBinary.AsInteger`
(1727–1730) is the big-endian first four bytes with no length guard, the base's
`< 4` guard at 168–171 being dead code behind it — which `coerce.txt` 85–88
measures from the assemblies the pin links: `Binary:00010000 -> 65536`,
`Binary:FFFFFFFF -> -1`, and a binary under four bytes throwing
`IndexOutOfRangeException`. This reader has no throw channel to carry, so a short
binary is a refused value and not a zero, and the same coercion's four-byte
`OSDArray` form (`coerce.txt` 94) is refused here too, because no key the pin
writes carries an array. The witness is the review's own capture:
`a_pinned_four_byte_texture_index_survives_load_and_save` hardcodes the two
`<binary>` elements it recorded, loads a row carrying them at slots 8 and 9 with
populated uuids, asserts both indices, re-packs the row and reads it again, and
`an_imported_serial_and_cache_survive_the_load_and_the_save` requires the writer's
output to hold `<key>textureindex</key><binary>AAAACA==</binary>` — the integer
form that test's `cache_element` helper used to emit is what the row carried
before, and the helper now writes the binary through `index_osd`.

Three bounds the pin does not have, all under `avatar.rows`' 4,096 and reported
through `ferroan_diag::refuse` on route `bot.load-persistent`: the layer count an
`Unpack` resize would allocate (978), the length of the attachment append loop
(1053–1056) and the element count of either cache array (1013–1021, 1026–1034).
The first buys an allocation and the last two do not — `GetDefaultCacheItem`'s
forty-five entries stand whatever the array holds — but AGENTS §6 asks for the
bound whichever of the two it buys, and the two cache counts are charged apart
and not against one another because, unlike the layers, neither is an allocation
the other shares. Every other refusal is a value the pin's one `try` (960–1063)
would throw on and its catch would take for the constructor appearance — a
document that is LLSD and not a map, an array key holding something else, a
wearable **layer** that is not an array (981, 985), a `serial` that is not a
number — and `AppearanceDataError` carries all of them so the caller lands on the
constructor appearance the way `SpawnBot` does and not on a refusal of the bot.

The layer's own cast is the first of the five element casts in the rows this
module reads that the pin makes with no type test of its own, and Q899's
first-pass review named it. `Unpack` type-tests each of the five keys — `wrbls8`
at 967 and 969, `wearables` at 973 and 975, `bakedcache` at 1007, `bc8` at 1023
and `attachments` at 1050 and 1052 — and then casts every element with no test of
its own: 981 and 985 for a layer, 1013 and 1026 for a cache record, 1055 for an
attachment record. The catch at 1064–1067 logs "unpack failed badly" and returns,
so a row whose `wearables` array holds one element that is not an array leaves
`m_wearables` resized at 978 and holding nulls past the element that threw — an
appearance whose layer count is right and whose contents no caller can read,
recorded in
[docs/tranquillity-bugs/avatar-appearance-unpack-leaves-null-layers.md](../../../docs/tranquillity-bugs/avatar-appearance-unpack-leaves-null-layers.md).
Ferroan does not reproduce the swallow. `Llsd::as_array` answers the empty slice
for anything that is not an array rather than `None`, so reading a layer through
it unguarded pushed an empty layer and a corrupt row read back as a resident
wearing nothing at that type; `unpack` now tests the element with `is_array` and
answers `AppearanceDataError::Value`, which the key's own cast and the attachment
element's cast already answered, and the two cache loops answer the same on an
element that is not a map. What the pin's catch leaves behind in a cache is a
forty-five-entry array built partly and holding the nil pairs 1010 filled, which
no caller can tell from one built whole. AGENTS §1 reproduces a reference bug only
where something depends on it, and what depends on the pin's half-built
appearance is a null dereference — at 266 in the wide copy, at 528 in
`SetWearable` — and not a value any viewer or server reads.

The store is the codec's caller now, and neither function is in production yet
(Q899 FIX 4). The write side takes a **cell** and not the column's bytes:
`bot_persistence::AppearanceCell` is the look beside the `Imported` the row
carries, because 294–310 and 716–720 pack off the presence and so the store and
not its caller owns the column's form. `set_persistent` packs with `pack` on the
insert, `save_all_positions` does the same on the dirty row's UPDATE, both charge
`region.bot-appearance-bytes` over what the codec wrote and not over the caller's
look, and both bind those bytes. The charge sits after the capacity test, which a
refused bot must not pay a pack for, and before the two names, the order the two
reports were read in while the appearance was still the caller's own.

The read side keeps the column's bytes and not a `Stored`, because
`load_persistent_bots`' `substr` fetch charges what a file carried — which may be
the pin's, an OAR's or a seeded file's and not necessarily this codec's — and
`PersistentBotRecord::stored_appearance` is the door that unpacks one:
`SpawnBot`'s `Unpack` at 1074–1091, answering `AppearanceDataError` to its caller
rather than degrading to the constructor appearance, because which of the two a
caller wants is the spawn row's decision and not the store's. Everything above
that door is still Q633's deferred row
([docs/decisions/D-Q633-bot-persistence-wiring-deferred.md](../../../docs/decisions/D-Q633-bot-persistence-wiring-deferred.md)),
so `set_persistent` has no production caller and the column has no producer
outside a test. A real stored row is exercised in both directions by
`a_row_the_store_wrote_restores_the_look_it_packed`, which writes a look carrying
a non-empty `visualparams` and `te8` and reads the outfit, the two floats, the two
byte fields and the imported pair back off the row; default-carrying bytes would
compare equal whether the codec wrote the two keys or dropped them and let
`unpack`'s absent-key defaults answer, which is FIX 6's own divergence.

What this module adds is the form and the bounds, so the door that lands writes
through one and the read that lands reads with one.

The form is witnessed rather than asserted. [tools/outfit-oracle](../../../tools/outfit-oracle/README.md)
runs the pin's own `Pack` and `Unpack` over four outfits — two that differ in
one wearable layer and one attachment record, a third whose attachment records
answer 8, 4, 6 in the pin's enumeration order and not in a numeric one, and a
fourth that wears `UNIVERSAL` at layer 16 so its copy is seventeen layers long —
and records the row each writes beside the ids each reads back out of it, and
`crates/ferroan-scene/tests/outfit_recording.rs` holds `unpack` against the pin's
serialized row and `pack` against its key order, its two binaries and its ids.
The key order the recording shows is the one this module writes: `serial`,
`height`, `aphz`, `wearables`, `te8`, `visualparams`, `attachments`, with no
`textures`, no `bakedcache`, and no `wrbls8` in the four cases that carry fifteen
layers. The fifth is past `MAXWEARABLE_PV7` and its document carries `wrbls8`
after `aphz` and before `wearables`, which is where 817 and 828 put it and where
`pack`'s 336–346 write it: sixteen layers under `wearables`, which is
`MAXWEARABLE_PV7` and the count 818 sets `count` back to, and the one layer past
15 under `wrbls8`. `unpack` reads the two keys back in that order and answers
seventeen layers, so the split is witnessed against the pin's own document and
not only against a Rust round trip. It is witnessed on the write's own side too,
and one key at a time: the review of 1 January 21:02 changed `PV7_WEARABLES` (111)
from 16 to 15 and found all six recording tests green, because the join `Unpack`
answers carries the same seventeen ids in the same order under either boundary and
the two counts above are read out of the pin's document and not out of `pack`'s.
`outfit_recording.rs` holds the writer's two arrays against the pin's one key at a
time beside that join, so the boundary is compared on both sides. Every recorded
case has `serial 0` and a null
`m_cacheitems`, so the recording witnesses the shape a row without an imported
pair has and not the shape one with it has. The
two cache keys land between the `te8` and the `visualparams`, where 835, 845–853
and 856–857 write them, and
`an_imported_serial_and_cache_survive_the_load_and_the_save` in the module's own
tests is what witnesses that order, because no recorded row reaches it.