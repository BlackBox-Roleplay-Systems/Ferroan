// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/AvatarAppearance.cs
//     (Pack 781-869, Unpack 939-1068, SetDefaultWearables 327-330,
//      SetDefaultParams 352-355, SetDefaultTexture 366-369, the wide copy
//      238-295, Serial 77, WearableCacheItems 172-176, TEXTURE_COUNT 57,
//      MAXWEARABLE_PV7 60, BAKE_INDICES 63, TEXTURE_COUNT_PV7 58,
//      BAKES_COUNT_PV7 59)
//   Source/OpenSim.Framework/WearableCacheItem.cs
//     (the record 33-39, GetDefaultCacheItem 42-49, BakedToOSD 129-153,
//      BakedFromOSD 155-172)
//   Source/OpenSim.Framework/AvatarWearable.cs (Add 151-165, Pack 119-132)
//   Source/OpenSim.Framework/AvatarAttachment.cs (Pack 58-66)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q899 (P5.47c1), part 4: the `appearance_data` column of `persistent_bots`,
//! and the two halves of an `AvatarAppearance` it has to carry.
//!
//! The pin writes the column as the UTF-8 bytes of
//! `SerializeLLSDXmlString(sp.Appearance.Pack(new EntityTransferContext()))`
//! (`BotPersistenceManager.cs` 294–310 at Pin10 `7dbaf74dd6`, and the same pair
//! again on the dirty row's UPDATE at 710–731), and reads it back in `SpawnBot`
//! as `DeserializeLLSDXml` into a `new AvatarAppearance()` whose `Unpack` fills
//! it (1074–1091, `AvatarAppearance.Unpack` 939–1068). `Pack` is the wide form:
//! beside the serial, the height and the hover it writes `wearables` layer by
//! layer through `AvatarWearable.Pack` (`AvatarWearable.cs` 119–132),
//! `attachments` through `AvatarAttachment.Pack` (`AvatarAttachment.cs` 58–66)
//! and the baked texture cache under `bakedcache` and `bc8` when `m_cacheitems`
//! is not null (845–853), so a bot's stored look carries what it wears, what it
//! has on and what its skins were baked from. A column Ferroan writes has to
//! carry them too, and a column the pin wrote has to read back into them.
//!
//! Two of those fields are in [`Stored`] and not in [`crate::avatars::AvatarLook`],
//! which holds the four the viewer packets read and the two halves [`crate::outfit`]
//! carries and nothing else. [`Imported`] is the pair a caller that loaded a row
//! and then re-saves it holds beside the look and hands to [`pack`], so a serial
//! and a cache survive the round trip the way the pin's wide copy (256, 278–281)
//! carries them across a save (Q899 FIX 5).
//!
//! The context the pin builds is the one that decides the shape:
//! `new EntityTransferContext()` takes `OutboundVersion =
//! VersionInfo.SimulationServiceVersionSupportedMax`, 0.8
//! (`EntityTransferContext.cs` 34–40, `VersionInfo.cs` 79), so `Pack` takes its
//! `sendPV8` branch — `te8` rather than the `textures` face list, and `wrbls8`
//! for the layers past `MAXWEARABLE_PV7` (781–845). A row this region writes is
//! therefore always the PV8 shape, and [`unpack`] reads that shape and nothing
//! else: a `textures` array is a face list this crate's look has no room for,
//! since [`crate::avatars::AvatarLook::texture`] holds the bake bytes and not
//! the faces they were baked from.
//!
//! [`crate::bot_persistence`] is the caller and neither function is in production
//! yet (Q899 FIX 4). The store packs the look and the [`Imported`] a
//! [`crate::bot_persistence::AppearanceCell`] carries into the column on the
//! insert and on the dirty row's UPDATE, charges `region.bot-appearance-bytes`
//! over what [`pack`] wrote and not over the caller's look, and hands the bytes
//! back through
//! [`crate::bot_persistence::PersistentBotRecord::stored_appearance`], which is
//! `SpawnBot`'s `Unpack` at 1074–1091 and answers the error rather than the
//! constructor appearance. What is still absent is the frame above it: the
//! pin's writer is `BotPersistenceManager`, whose Rust side is that store, and
//! the store has no production caller, so the column has no producer outside a
//! test. What this module adds is the form and the bounds, so the door
//! that lands writes through one and the read that lands reads with one, and so
//! the two halves the row carries are decided here rather than at whichever
//! caller arrives first.
//!
//! `crates/ferroan-region/src/simulation_client.rs` ports the same LLSD map for
//! the child-agent crossing (`pack_appearance`, 1311). It reaches this crate only
//! backwards — the region depends on the scene and not the other way — so it is
//! not moved here and the two are separate implementations of one format. The
//! fixture both read is the pin's own, and [`crate::outfit`] names what the two
//! halves are.

use ferroan_diag::Kind;
use ferroan_llsd::{Llsd, LlsdError, Map, from_xml, to_xml_spaced};
use uuid::Uuid;

use crate::outfit::{AppearanceItem, AttachmentRecord, Outfit, WearableLayers};
use ferroan_services::avatar::DEFAULT_ITEMS;

/// `AvatarAppearance.MAXWEARABLE_PV7` (`AvatarAppearance.cs` 60 at Pin10
/// `7dbaf74dd6`), the layer count `Pack` splits `wrbls8` off at once the
/// outbound version takes the PV8 branch (809–822). The constant lives on
/// `AvatarAppearance`, not on the `AvatarWearable` whose `Pack` it counts.
const PV7_WEARABLES: usize = 16;

/// `AvatarWearable.LEGACY_VERSION_MAX_WEARABLES` (`AvatarWearable.cs` 68 at
/// Pin10 `7dbaf74dd6`), the length of the array `DefaultWearables` builds (226–
/// 230) and so of the fifteen slots `SetDefaultWearables`
/// (`AvatarAppearance.cs` 327–330) installs before `Unpack` reads a row (941).
/// The pin's own comment there is the reason: "We use the legacy count here
/// because this is just a fallback anyway".
const DEFAULT_LAYER_SLOTS: usize = 15;

/// `AvatarAppearance.cs` 189's `SetSize(new Vector3(0.45f, 0.6f, 1.9f))` in the
/// parameterless constructor, and so the height a row without a `height` key
/// leaves standing: `Unpack` 958–959 writes `SetSize` only inside its
/// `TryGetValue`, and the constructor had already run. `SetSize` clamps each
/// axis to 0.1..=32 (488–503) and 1.9 is inside that band, so the default needs
/// no clamping of its own; a row's own height is not clamped here either, which
/// `Stored::height` records.
const DEFAULT_HEIGHT: f32 = 1.9;

/// `AvatarAppearance.TEXTURE_COUNT` (`AvatarAppearance.cs` 57 at Pin10), the
/// length of the array `WearableCacheItem.GetDefaultCacheItem()` builds
/// (`WearableCacheItem.cs` 42–49) and the bound `Unpack` skips an
/// out-of-range `textureindex` against (1016, 1029). The pin's is a `readonly
/// static int` and not a `const`, so it is a value a loaded assembly could
/// carry; this repository reads the pinned one.
const TEXTURE_COUNT: i32 = 45;

/// `AvatarAppearance.BAKES_COUNT_PV7` (`AvatarAppearance.cs` 59), where `Pack`
/// splits the cache between `bakedcache` and `bc8` (847, 850) and the `end` both
/// of its two `BakedToOSD` calls use — the second passes `-1`, which
/// `WearableCacheItem.cs` 134–135 takes for the whole index list.
const BAKES_COUNT_PV7: usize = 6;

/// `AvatarAppearance.BAKE_INDICES` (`AvatarAppearance.cs` 63): the cache slot
/// each of the eleven records `Pack` can write stands for, in the order it
/// writes them. The pin's is a `byte[]`, so the values are widened rather than
/// converted and no length is lost.
const BAKE_INDICES: [u8; 11] = [8, 9, 10, 11, 19, 20, 40, 41, 42, 43, 44];

/// The `avatar.rows` bound (`docs/limits/avatar.rows.md`) as a count: 4,096, the
/// number the avatar service puts on the `Wearable <type>:<index>` key it writes
/// and on a read's row count. `ferroan-http` is not a dependency of this crate,
/// so the value is named here and the id is the diagnostic crate's, which is
/// what the readout carries.
const MAX_ROWS: u64 = 4096;

/// The route this module's refusals report under: the column's own load route.
/// A refused row lands where the pin's catch lands it, on the constructor
/// appearance, and not on a refusal of the bot (`SpawnBot` 1084–1092).
const ROUTE: &str = "bot.load-persistent";

/// An LLSD value in place of a key the row does not hold, which is what
/// `OSDMap`'s indexer answers for a missing key and what every `As*` call then
/// reads as the type's own zero or nil.
static NOTHING: Llsd = Llsd::Undef;

/// Why a stored `appearance_data` could not be read.
///
/// Every variant lands the same place at the pin: `SpawnBot` catches, logs and
/// falls back to `new AvatarAppearance()` (1074–1092), so the caller's answer
/// for any of them is the constructor appearance and not a refusal of the bot.
#[derive(Debug, thiserror::Error)]
pub enum AppearanceDataError {
    /// The bytes are not an LLSD XML document [`from_xml`] can read.
    #[error("appearance_data is not LLSD XML: {0}")]
    Xml(#[from] LlsdError),
    /// The document is LLSD and not a map, which `SpawnBot`'s cast at 1080 would
    /// throw on and its catch would take for this.
    #[error("appearance_data is not an LLSD map")]
    NotAMap,
    /// The document carries past [`MAX_ROWS`] wearable layers, attachment
    /// records or baked-cache entries. The pin's `Unpack` bounds none of the
    /// three — it resizes to `wears.Count + wears8Count` (978), appends every
    /// element of the attachments array (1053–1056) and walks every element of
    /// both cache arrays (1013–1021, 1026–1034) — so this is Ferroan's bound and
    /// it reports through `avatar.rows`.
    #[error("the stored appearance carries past its bound")]
    Bound,
    /// A key holds a value the pin's `Unpack` would not read: a `serial` that is
    /// not a number, a `height` or an `aphz` that is not a real, a wearable
    /// *layer* that is not an array (981, 985), an element inside one that is
    /// not a map of two uuids, an attachment that is not a map of a point and
    /// two uuids, a `bakedcache` or `bc8` element that is not a map of an index
    /// and two uuids (1013, 1026). The pin throws inside its one `try`
    /// (960–1063) and the catch leaves the appearance half unpacked, which is
    /// not an answer this crate can hand back as a look, so it is an error here.
    #[error("a stored appearance key holds a value the pin would not read")]
    Value,
}

/// One `WearableCacheItem` (`WearableCacheItem.cs` 33–39 at Pin10) as a row
/// carries it: the three fields `BakedToOSD` writes (147–149) and `Unpack`
/// reads back (1018–1019, 1031–1032). The record's fourth field,
/// `TextureAsset`, is not here because no row can carry one and no read can
/// leave one — `BakedToOSD` never writes it, and `Unpack` sets it to null on
/// every record it touches (1020, 1033), the way `BakedFromOSD` does (168).
///
/// `TextureIndex` is a `uint` in C# (36) and [`Imported::baked_cache`] holds it
/// as an [`i32`], because Ferroan's LLSD carries one signed integer
/// ([`ferroan_llsd::Llsd::Integer`]) and every value the pin produces is a slot
/// index under [`TEXTURE_COUNT`]. A row whose `textureindex` overflows that read
/// answers a negative number and is skipped at 1016 and 1029 exactly as an
/// out-of-range unsigned one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BakedCacheRecord {
    /// The cache slot the record stands for: `WearableCacheItem.TextureIndex`
    /// (36), the value `GetDefaultCacheItem` sets to its own index (47) and
    /// `BakedToOSD` writes first (147).
    pub texture_index: i32,
    /// `WearableCacheItem.CacheId` (37), the baked asset the entry names, and
    /// what `Unpack` writes at 1018 and 1031.
    pub cache_id: Uuid,
    /// `WearableCacheItem.TextureID` (38), the face the bake was baked from, and
    /// what `Unpack` writes at 1019 and 1032.
    pub texture_id: Uuid,
}

/// The two `AvatarAppearance` fields a row carries and [`crate::avatars::AvatarLook`]
/// does not: `m_serial` and `m_cacheitems` (Q899 FIX 5).
///
/// The look holds the four fields the viewer packets read — the name, the two
/// binaries, the height and the hover — and the two halves [`crate::outfit`]
/// carries. The pin's row carries two more, and it reads and writes both: `Serial`
/// (77) at 785 and 953–955, and `WearableCacheItems` (172–176) under
/// `bakedcache` and `bc8` at 845–853 and 1007–1036. The wide copy carries them
/// too — 256 for the serial, and 278–281 for the cache under `copyBaked` — so a
/// save that copied an appearance and rewrote it lost both unless something
/// carried them between the read and the write.
///
/// They are not fields of the look: 134 `AvatarLook` literals across the crate
/// and the region would each have to name two fields one stored row carries, and
/// a look Ferroan *built* has neither — `m_serial` starts at zero (184) and
/// `m_cacheitems` is left null by the parameterless constructor, which never
/// touches it (70). [`Default`] is therefore that appearance, and [`pack`] over
/// it writes what the pin writes for one: the zero serial and neither cache key.
///
/// A caller that loaded a row hands [`pack`] the [`Stored::imported`] it read,
/// which is the pin's own three legs in Rust: `Unpack` fills both (953–955,
/// 1010–1035), the wide copy carries both across (256, 278–281) and `Pack`
/// writes both back (785, 845–853).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// `AvatarAppearance.Serial`, `m_serial` (65) through the `Serial` property
    /// (77): `Pack` writes it first (785) and `Unpack` reads it outside the `try`
    /// at 953–955, so a row whose `serial` is not a number throws before the
    /// appearance is half unpacked. The zero an appearance Ferroan built has is
    /// the constructor's own (184).
    pub serial: i32,
    /// `AvatarAppearance.WearableCacheItems`, `m_cacheitems` (70): the
    /// [`TEXTURE_COUNT`] entries `GetDefaultCacheItem` builds
    /// (`WearableCacheItem.cs` 42–49) with the two ids each row's `bakedcache`
    /// and `bc8` overwrite, and `None` for the null the field declaration leaves
    /// and the parameterless constructor never fills. `Pack` omits both keys
    /// when it is null (845) and writes each only when its own array is not
    /// empty (848, 851).
    pub baked_cache: Option<Vec<BakedCacheRecord>>,
}

/// What one stored `appearance_data` row holds, read back.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    /// The two fields the row carries and [`crate::avatars::AvatarLook`] does not,
    /// read whole so a caller that re-saves hands them back to [`pack`] and does
    /// not have to name them (Q899 FIX 5). Before this the row's `serial` was a
    /// field of its own that `pack` always wrote as the zero an appearance Ferroan
    /// built never set, so rewriting an imported appearance lost the serial and
    /// dropped the baked cache the same read had taken.
    pub imported: Imported,
    /// `AvatarAppearance.AvatarHeight`, the Z of `AvatarSize`
    /// (`AvatarAppearance.cs` 958–959, through `SetSize`). A row without the key
    /// answers [`DEFAULT_HEIGHT`], the constructor's own 1.9 (189), and not the
    /// zero `AsReal` on an undef gives. `SetSize`'s 0.1..=32 clamp (488–503) is
    /// not applied to a row's own value here even though the pin applies it;
    /// that divergence predates this field and is recorded beside it in
    /// `crates/ferroan-scene/entries/appearance-data-q899.md`.
    pub height: f32,
    /// `AvatarPreferencesHoverZ` (956–957). The auto-property starts at zero and
    /// the absent key leaves it there, so this one is the zero `AsReal` gives.
    pub hover: f32,
    /// `AvatarAppearance.VisualParams`, the `visualparams` binary (1038–1044).
    /// A row without the key answers [`ferroan_types::DEFAULT_VISUAL_PARAMS`],
    /// which is `SetDefaultParams`' 218 bytes (352–355) and not the empty
    /// vector: the pin's `else` at 1045 only logs.
    pub visual_params: Vec<u8>,
    /// `TextureEntry.GetBakesBytes`, the `te8` binary (993–998). A row without
    /// the key answers [`default_texture`], `SetDefaultTexture`' entry (366–
    /// 369) read the way `Pack` reads it, and not the empty vector: 990–995
    /// leaves the constructor's entry standing.
    pub texture: Vec<u8>,
    /// The two halves the row carries beside those fields: `m_wearables` from
    /// `wearables` and `wrbls8` (963–991) and `m_attachments` from
    /// `attachments` (1047–1059).
    pub outfit: Outfit,
}

/// `AvatarAppearance.Pack(new EntityTransferContext())` (781–869) serialised the
/// way `BotPersistenceManager` serialises it (300–302): `SerializeLLSDXmlString`,
/// which is [`ferroan_llsd::to_xml_spaced`], and then the UTF-8 bytes of it.
///
/// The three keys `Pack` writes before its texture test come first and in the
/// pin's order, and an empty [`crate::avatars::AvatarLook::texture`] takes the
/// early return at 789–790 — Ferroan's look has no null texture, so the empty
/// vector stands in for the one the pin's `m_texture` can be. Past it the PV8
/// branch writes `wrbls8` for the layers past [`PV7_WEARABLES`] and then
/// `wearables` for the first sixteen, `te8` for the bake bytes, `bakedcache` and
/// `bc8` for the cache and then `visualparams` and `attachments`, which is the
/// order the pin writes them in (835, 845–853, 856–857).
///
/// The serial and the cache come from [`Imported`] and not from the look: 785
/// writes `m_serial` and 845–853 writes `m_cacheitems`, and neither is a field of
/// [`crate::avatars::AvatarLook`]. A caller holding only a look passes
/// [`Imported::default`], which is the appearance the parameterless constructor
/// builds — the zero serial (184) and the null cache (70) — and the row then
/// carries the zero and neither cache key, exactly as the pin's own does for one
/// of those appearances. A caller that loaded a row passes what it read, which
/// is what makes the round trip lose nothing (Q899 FIX 5).
pub fn pack(look: &crate::avatars::AvatarLook, imported: &Imported) -> Vec<u8> {
    let mut entries = Map::new();
    entries.insert("serial".to_owned(), Llsd::Integer(imported.serial));
    entries.insert("height".to_owned(), Llsd::Real(f64::from(look.height)));
    entries.insert("aphz".to_owned(), Llsd::Real(f64::from(look.hover)));
    if look.texture.is_empty() {
        return to_xml_spaced(&Llsd::Map(entries));
    }
    let layers = &look.outfit.wearables;
    if layers.len() > PV7_WEARABLES {
        entries.insert(
            "wrbls8".to_owned(),
            Llsd::Array(layers[PV7_WEARABLES..].iter().map(pack_layer).collect()),
        );
    }
    let head = layers.len().min(PV7_WEARABLES);
    entries.insert(
        "wearables".to_owned(),
        Llsd::Array(layers[..head].iter().map(pack_layer).collect()),
    );
    entries.insert("te8".to_owned(), Llsd::Binary(look.texture.clone()));
    // 845-853, between the `te8` and the `visualparams` as the pin writes them:
    // both keys only when `m_cacheitems` is not null, and each only when its own
    // array is not empty. The `filter` is the second half of 848's and 851's
    // `baked != null && baked.Count > 0` and the `Some` is the first half, because
    // `BakedToOSD` answers an empty array and not a null there (131-152): the
    // count is the caller's test and not [`baked_to_osd`]'s. `Imported::default`
    // has no cache, so a look built here writes neither and the row is the shape
    // `fixtures/outfit` recorded.
    if let Some(cache) = &imported.baked_cache {
        if let Some(rows) = baked_to_osd(cache, 0, BAKES_COUNT_PV7).filter(|rows| !rows.is_empty())
        {
            entries.insert("bakedcache".to_owned(), Llsd::Array(rows));
        }
        if let Some(rows) =
            baked_to_osd(cache, BAKES_COUNT_PV7, BAKE_INDICES.len()).filter(|rows| !rows.is_empty())
        {
            entries.insert("bc8".to_owned(), Llsd::Array(rows));
        }
    }
    entries.insert(
        "visualparams".to_owned(),
        Llsd::Binary(look.visual_params.clone()),
    );
    entries.insert(
        "attachments".to_owned(),
        Llsd::Array(
            look.outfit
                .attachments
                .iter()
                .map(pack_attachment)
                .collect(),
        ),
    );
    to_xml_spaced(&Llsd::Map(entries))
}

/// One `AvatarWearable.Pack()` (119–132): an array of one map per item, each
/// with the item id first and the asset id second, in `m_ids`' order — the order
/// `Add` appended them in, which is [`WearableLayers::items`]' order.
fn pack_layer(layer: &WearableLayers) -> Llsd {
    Llsd::Array(
        layer
            .items()
            .iter()
            .map(|item| {
                let mut worn = Map::new();
                worn.insert("item".to_owned(), Llsd::Uuid(item.item));
                worn.insert("asset".to_owned(), Llsd::Uuid(item.asset));
                Llsd::Map(worn)
            })
            .collect(),
    )
}

/// One `AvatarAttachment.Pack()` (58–66): `point`, `item`, `asset`, in that
/// order, the map `Unpack`'s `AvatarAttachment(OSDMap)` (68–80) reads back.
fn pack_attachment(record: &AttachmentRecord) -> Llsd {
    let mut attached = Map::new();
    attached.insert("point".to_owned(), Llsd::Integer(record.point));
    attached.insert("item".to_owned(), Llsd::Uuid(record.item));
    attached.insert("asset".to_owned(), Llsd::Uuid(record.asset));
    Llsd::Map(attached)
}

/// `WearableCacheItem.BakedToOSD(pcacheItems, start, end)`
/// (`WearableCacheItem.cs` 129–153): one map per cache slot the range names,
/// each with `textureindex`, `cacheid` and `textureid` in that order (147–149),
/// and `None` for the one answer the pin gives instead of an array — `start >
/// end` (136–137), which [`pack`] omits the key on at 848 and 851.
///
/// The range is over [`BAKE_INDICES`] and not over the cache, which is the point
/// of the function: `BAKE_INDICES[i]` is the slot the *i*-th written record
/// stands for (141), so the six records `Pack` puts under `bakedcache` are the
/// cache's slots 8, 9, 10, 11, 19 and 20 and not its first six. An empty run is
/// `Some` and not `None`, because the pin's own test is `baked.Count > 0` and
/// not "the array came back" (848, 851), and the caller makes that test.
fn baked_to_osd(cache: &[BakedCacheRecord], start: usize, end: usize) -> Option<Vec<Llsd>> {
    // 132-137: `start` below zero is zero and an `end` at or past the index
    // list is the list's end, which is what `Pack`'s second call's `-1` (850)
    // becomes. Both are usize here, so the first leg is unreachable and the
    // second is the `.min`.
    let start = start.min(BAKE_INDICES.len());
    let end = end.min(BAKE_INDICES.len());
    if start > end {
        return None;
    }
    let mut rows = Vec::new();
    for index in &BAKE_INDICES[start..end] {
        // 142-144: a slot past the cache is skipped and not refused. Every
        // value in `BAKE_INDICES` is under `TEXTURE_COUNT`, so this fires only
        // on a cache a caller built shorter than the pin's own forty-five.
        let Some(record) = cache.get(usize::from(*index)) else {
            continue;
        };
        let mut itemmap = Map::new();
        // 147 writes `OSD.FromUInteger(item.TextureIndex)` over a `uint` field
        // (36), and in the pinned dependency that constructs a **binary** value
        // (`OpenMetaverse.StructuredData/StructuredData.cs` 812): four bytes big
        // endian, the review's capture of index 8 being `<binary>AAAACA==</binary>`
        // and `fixtures/region-write/cases/coerce.txt` 85–86 measuring the same
        // conversion from the assemblies the pin links. `Llsd::uint` is that
        // conversion, and the `as u32` is the pin's own field type — a negative
        // index never reaches here, because the reader at 594 skips one and
        // `BakedFromOSD` (155–172) skips one too.
        itemmap.insert(
            "textureindex".to_owned(),
            Llsd::uint(record.texture_index as u32),
        );
        itemmap.insert("cacheid".to_owned(), Llsd::Uuid(record.cache_id));
        itemmap.insert("textureid".to_owned(), Llsd::Uuid(record.texture_id));
        rows.push(Llsd::Map(itemmap));
    }
    Some(rows)
}

/// `SpawnBot`'s read of one row (1074–1091): the LLSD XML back to the appearance
/// it came from, through `Unpack`'s own keys and order.
///
/// `Unpack` starts from the constructor appearance and then overwrites what the
/// map holds (940–959), so a key the row lacks leaves the default and a row with
/// nothing in it answers the default appearance. [`Stored`] answers that default
/// appearance and not the empty one this crate's look carries:
/// [`default_wearables`] for the fifteen slots, [`default_texture`] and
/// [`ferroan_types::DEFAULT_VISUAL_PARAMS`] for the two binaries,
/// [`DEFAULT_HEIGHT`] for the height, and the zero the parameterless
/// constructor's `m_serial` and `AvatarPreferencesHoverZ` already hold
/// (Q899 FIX 6). [`Imported::baked_cache`] is the one field with no default to
/// fall back to: neither 941–944 nor the parameterless constructor (180–191)
/// touches `m_cacheitems`, so a row without `bakedcache` reads back the null the
/// field declaration leaves (70) and `Pack` writes neither cache key on it
/// (845). Before this the read answered an empty vector and a zero where
/// the pin would leave `SetDefaultTexture`'s entry and `SetDefaultParams`'
/// parameters, on the ground that [`crate::bot::empty_appearance`] records the
/// divergence (Q631, docs/found/Q631.md); that ground holds for a look this
/// crate *builds* and not for a row the pin *wrote*, and a valid short row read
/// back as a resident wearing nothing is the bug the FIX names.
///
/// The wearable layers are `wearables` followed by `wrbls8`, concatenated and
/// not interleaved: `Unpack` allocates `wears.Count + wears8Count` layers (978)
/// and fills the second run at `i + wears.Count` (984–985), which is the order
/// the pin's own `Pack` wrote them out and not the type index they came from. The
/// items of every layer go through [`WearableLayers::add`] as they arrive, the
/// pin's `Add` (151-165), so a nil item is dropped and a layer holds five on the
/// read as it does on the write; [`crate::outfit::wearable_layers`] is the same
/// rule over a layer collected first and has other callers. The layer count is
/// refused against `avatar.rows` before either key's array is resized to it.
pub fn unpack(bytes: &[u8]) -> Result<Stored, AppearanceDataError> {
    let document = from_xml(bytes)?;
    let Some(map) = document.as_map() else {
        return Err(AppearanceDataError::NotAMap);
    };
    let mut layers: Vec<WearableLayers> = Vec::new();
    for key in ["wearables", "wrbls8"] {
        let array = array_of(map, key)?;
        // `array.len()` is an outside count and the resize below is an
        // allocation made from it, so it is refused against the rows still free
        // *before* anything is sized to it. The check that used to sit inside
        // the loop only ever fired once the loop had reached the cap, and a
        // document asking for a million layers was sized to a million first.
        let free = MAX_ROWS.saturating_sub(layers.len() as u64);
        if array.len() as u64 > free {
            return refuse(layers.len() + array.len());
        }
        layers.reserve(array.len());
        for element in array {
            // The element's own cast, guarded as `array_of` guards the key's and
            // as the attachment loop below guards its elements': the pin casts
            // every element at 981 and 985 inside the one `try` at 960, so a
            // layer that is not an array throws there and the catch at
            // 1064-1067 logs "unpack failed badly" and leaves `m_wearables`
            // holding the nulls the resize at 978 allocated — a half-built
            // appearance no caller can read, recorded at
            // `docs/tranquillity-bugs/avatar-appearance-unpack-leaves-null-layers.md`.
            // `Llsd::as_array` answers the empty slice for anything that is not
            // an array rather than `None`, so an unguarded read here pushed an
            // empty layer and a corrupt row read as a resident wearing nothing
            // rather than as a row this crate refuses. The test is therefore
            // `is_array` and not a pattern on what the read answers.
            if !element.is_array() {
                return Err(AppearanceDataError::Value);
            }
            // One layer is built through `WearableLayers::add`, the pin's `Add`
            // (`AvatarWearable.cs` 151-165), as its elements arrive and not by
            // collecting the layer and cutting it after: `Add` drops a nil item
            // at 153-154 *before* the count test at 160-161, so a layer that
            // collected first and kept five would keep a different five than
            // the pin's whenever a nil sits among the early ones, and a layer
            // of a million items would have been held in full to be cut to
            // five. `add` holds five, so the per-layer count is bounded by the
            // pin's own rule and no outside count reaches an allocation.
            let mut layer = WearableLayers::default();
            for worn in element.as_array() {
                let Some(worn) = worn.as_map() else {
                    return Err(AppearanceDataError::Value);
                };
                layer.add(AppearanceItem {
                    item: uuid_of(cell(worn, "item"))?,
                    asset: uuid_of(cell(worn, "asset"))?,
                });
            }
            layers.push(layer);
        }
    }
    // 978 replaces the constructor's `m_wearables` wholesale and only when the
    // row carries a layer at all — `if (wears.Count + wears8Count > 0)` — so a
    // row whose two arrays are both absent or both empty leaves
    // `SetDefaultWearables`' fifteen standing (Q899 FIX 6). The defaults are
    // installed *here* and not before the loop above: the bound there counts
    // the rows the document asks for against `avatar.rows`, and the pin's own
    // resize discards the constructor's fifteen rather than adding to them, so
    // charging them against the bound would refuse a row the pin reads and move
    // the free count a document's own length depends on.
    if layers.is_empty() {
        layers = default_wearables();
    }
    // 1007-1036, and the pin's nesting is the part worth carrying: `bc8` is read
    // only *inside* the `bakedcache` branch, so a row carrying `bc8` and no
    // `bakedcache` leaves `m_cacheitems` null and both keys are dropped together
    // rather than the second one populating a cache of its own. Both loops start
    // from `GetDefaultCacheItem()`'s forty-five entries (1010) and overwrite by
    // `textureindex`, skipping an index outside `0..TEXTURE_COUNT` (1016, 1029)
    // rather than refusing it — the pin's `continue` — and nulling `TextureAsset`
    // on every record they touch (1020, 1033), which is why `BakedCacheRecord`
    // carries no such field. `BakedFromOSD` (155-172) is the pin's own second
    // copy of the same loop over one array.
    let baked_cache = match map.get("bakedcache") {
        Some(value) if value.is_array() => {
            let mut cache = default_cache();
            for key in ["bakedcache", "bc8"] {
                let Some(value) = map.get(key) else {
                    continue;
                };
                // 1007 and 1023 type-test the key before either loop casts it, so
                // a `bakedcache` that is not an array takes the whole branch past
                // and a `bc8` that is not one is skipped and not refused.
                if !value.is_array() {
                    continue;
                }
                let array = value.as_array();
                // The bound is on the element count the loop walks, which the pin
                // walks with nothing to stop it (1013, 1026). Nothing here sizes
                // an allocation — `cache` holds forty-five entries whatever the
                // array carries — so unlike the layers above this bound buys the
                // walk and not the memory, and it is charged under the same id
                // for the same reason AGENTS §6 gives: an outside count the pin
                // reads without one is a count a document can set.
                if array.len() as u64 > MAX_ROWS {
                    return refuse(array.len());
                }
                for element in array {
                    let Some(item) = element.as_map() else {
                        return Err(AppearanceDataError::Value);
                    };
                    let index = number(cell(item, "textureindex"))?;
                    if !(0..TEXTURE_COUNT).contains(&index) {
                        continue;
                    }
                    let slot = &mut cache[index as usize];
                    slot.cache_id = uuid_of(cell(item, "cacheid"))?;
                    slot.texture_id = uuid_of(cell(item, "textureid"))?;
                }
            }
            Some(cache)
        }
        _ => None,
    };
    let mut attachments = Vec::new();
    for element in array_of(map, "attachments")? {
        if attachments.len() as u64 >= MAX_ROWS {
            return refuse(attachments.len() + 1);
        }
        let Some(attached) = element.as_map() else {
            return Err(AppearanceDataError::Value);
        };
        attachments.push(AttachmentRecord {
            point: number(cell(attached, "point"))?,
            item: uuid_of(cell(attached, "item"))?,
            asset: uuid_of(cell(attached, "asset"))?,
        });
    }
    Ok(Stored {
        imported: Imported {
            serial: number(cell(map, "serial"))?,
            baked_cache,
        },
        height: real_or(cell(map, "height"), DEFAULT_HEIGHT)?,
        hover: real(cell(map, "aphz"))?,
        visual_params: bytes_of(cell(map, "visualparams"))?
            .unwrap_or_else(|| ferroan_types::DEFAULT_VISUAL_PARAMS.to_vec()),
        texture: bytes_of(cell(map, "te8"))?.unwrap_or_else(default_texture),
        outfit: Outfit {
            wearables: layers,
            attachments,
        },
    })
}

/// `map[key]` as a value rather than an `Option`, the way `OSDMap`'s indexer
/// answers: an absent key is undef and not a miss the caller has to branch on.
fn cell<'a>(map: &'a Map, key: &str) -> &'a Llsd {
    map.get(key).unwrap_or(&NOTHING)
}

/// `map[key]` read as an array, the `(OSDArray)` cast `Unpack` makes for each of
/// the three keys this reader takes: `wrbls8` at 969, `wearables` at 975 and
/// `attachments` at 1052. Absent is the empty run; a key holding something else
/// is the cast throwing inside the pin's `try` (960–1063).
fn array_of<'a>(map: &'a Map, key: &str) -> Result<&'a [Llsd], AppearanceDataError> {
    match map.get(key) {
        None => Ok(&[]),
        Some(value) if value.is_array() => Ok(value.as_array()),
        Some(_) => Err(AppearanceDataError::Value),
    }
}

/// One bound refusal, counted and logged under `avatar.rows` before the error
/// reaches the caller.
fn refuse(observed: usize) -> Result<Stored, AppearanceDataError> {
    ferroan_diag::refuse(
        ferroan_diag::AVATAR_ROWS,
        Kind::Hard,
        MAX_ROWS,
        observed as u64,
        ROUTE,
    );
    Err(AppearanceDataError::Bound)
}

/// `tmpOSD.AsUUID()` (953, 977, 1055): a uuid element reads as itself and an
/// undef — the absent key — reads as the nil uuid OpenMetaverse answers for it,
/// which `Add` then drops (153–154) and which `AppendAttachment` stores as no
/// item at all. Anything else throws inside the pin's `try`.
fn uuid_of(value: &Llsd) -> Result<Uuid, AppearanceDataError> {
    match value {
        Llsd::Uuid(uuid) => Ok(*uuid),
        Llsd::Undef => Ok(Uuid::nil()),
        _ => Err(AppearanceDataError::Value),
    }
}

/// `tmpOSD.AsInteger()` (954) and `AsReal()` (957, 959): a number reads as the
/// number and an undef as the zero those calls answer for a missing key.
///
/// A binary reads as the four bytes big endian, because that is what
/// `OSDBinary.AsInteger`'s override answers (`StructuredData.cs` 1727–1730) and
/// the three keys below are the three the pin writes through
/// `OSD.FromUInteger`/`FromInteger` and reads back through the same coercion:
/// `fixtures/region-write/cases/coerce.txt` 85–88 measures it from the
/// assemblies the pin links — `Binary:00010000 -> 65536`, `Binary:FFFFFFFF ->
/// -1`, and a binary under four bytes throwing `IndexOutOfRangeException`. This
/// reader has no throw channel to carry, so a short binary is refused as a value
/// rather than escaping the row, which is what every other wrong-typed key here
/// already does. Q899's review FIX 5 is the arm: `textureindex` arrived as a
/// binary from a row the pin wrote and answered `Value` at 594.
///
/// The same coercion answers a four-byte `OSDArray` in the same big-endian order
/// (`coerce.txt` 94, `Array4:00010010 -> 65552`), and this reader still refuses
/// one: no key the pin writes carries an array — `BakedToOSD` (147) writes a
/// binary and the three `Unpack` keys write `FromInteger` — so the arm above is
/// the whole of the representation the reference produces, and an array here is
/// a hand-written row and not one of those.
fn number(value: &Llsd) -> Result<i32, AppearanceDataError> {
    match value {
        Llsd::Undef => Ok(0),
        Llsd::Integer(n) => Ok(*n),
        Llsd::Real(r) => Ok(*r as i32),
        Llsd::Binary(bytes) => match bytes.first_chunk::<4>() {
            Some(four) => Ok(i32::from_be_bytes(*four)),
            None => Err(AppearanceDataError::Value),
        },
        _ => Err(AppearanceDataError::Value),
    }
}

fn real(value: &Llsd) -> Result<f32, AppearanceDataError> {
    match value {
        Llsd::Undef => Ok(0.0),
        Llsd::Real(r) => Ok(*r as f32),
        Llsd::Integer(n) => Ok(*n as f32),
        _ => Err(AppearanceDataError::Value),
    }
}

/// `tmpOSD.AsBinary()` (1041) for `visualparams` (1038–1044) and `te8`
/// (993–998), which `Unpack` takes only under its `OSDBinary` or `OSDArray`
/// test and logs past otherwise (1045). `None` is the absent key, and the
/// caller answers the constructor's value with it: 1038–1044 keeps
/// `SetDefaultParams`' parameters and 990–995 keeps `SetDefaultTexture`'s
/// entry, so neither binary falls back to the empty vector `AsBinary` on an
/// undef would give (Q899 FIX 6).
fn bytes_of(value: &Llsd) -> Result<Option<Vec<u8>>, AppearanceDataError> {
    match value {
        Llsd::Undef => Ok(None),
        Llsd::Binary(bytes) => Ok(Some(bytes.clone())),
        _ => Err(AppearanceDataError::Value),
    }
}

/// [`real`] with the constructor's own value standing in for an absent key.
/// `Unpack` 958–959 writes `SetSize` only inside its `TryGetValue`, so a row
/// without `height` keeps the 1.9 the parameterless constructor set (189);
/// `aphz` has no such leg and keeps [`real`]'s zero for it.
fn real_or(value: &Llsd, absent: f32) -> Result<f32, AppearanceDataError> {
    match value {
        Llsd::Undef => Ok(absent),
        _ => real(value),
    }
}

/// `SetDefaultWearables` (`AvatarAppearance.cs` 327–330) read the way `Unpack`
/// 941 installs it: [`DEFAULT_LAYER_SLOTS`] slots holding the six
/// [`DEFAULT_ITEMS`] in `AvatarWearable`'s own slot order and nothing in the
/// rest (`AvatarWearable.cs` 226–264). `fixtures/avatar/appearance.json`'s
/// `constructor` read is the pin's own capture of the same fifteen slots, and
/// the test below compares against it rather than against this function.
fn default_wearables() -> Vec<WearableLayers> {
    let mut layers = vec![WearableLayers::default(); DEFAULT_LAYER_SLOTS];
    for (slot, item) in layers.iter_mut().zip(DEFAULT_ITEMS) {
        slot.add(item);
    }
    layers
}

/// `SetDefaultTexture` (`AvatarAppearance.cs` 366–369) read the way `Pack`
/// reads it: `TextureEntry.GetBakesBytes` of an entry whose only face is
/// `AppearanceManager.DEFAULT_AVATAR_TEXTURE`, which
/// [`crate::set_appearance::DEFAULT_AVATAR_TEXTURE`] already is. 64 bytes, the
/// figure `fixtures/outfit/outfits.txt` records as `default_bakes 64`, and the
/// `te8` every row that fixture carries is byte for byte this — the recorded
/// rows were packed from an appearance the oracle never re-baked, so the pin's
/// own capture witnesses the value and not only this function does.
fn default_texture() -> Vec<u8> {
    ferroan_types::TextureEntry::new(crate::set_appearance::DEFAULT_AVATAR_TEXTURE).to_bakes_bytes()
}

/// `WearableCacheItem.GetDefaultCacheItem()` (`WearableCacheItem.cs` 42–49):
/// [`TEXTURE_COUNT`] entries, each the nil pair of ids and its own slot as
/// `TextureIndex` (47), which is `UUID.Zero` for both ids. `Unpack` 1010
/// installs it before it reads a row's first cache key and the loop at
/// 1013–1021 overwrites only the slots a record names, so a row carrying one
/// entry answers forty-five records with forty-four of them the nil pair. That
/// is what makes [`Imported::baked_cache`]'s `None` and a `Some` of this differ
/// and not one answer written two ways: `Pack` omits both keys on the null
/// (845) and writes forty-five slots' worth of them on the array.
fn default_cache() -> Vec<BakedCacheRecord> {
    (0..TEXTURE_COUNT)
        .map(|index| BakedCacheRecord {
            texture_index: index,
            cache_id: Uuid::nil(),
            texture_id: Uuid::nil(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: u8) -> Uuid {
        Uuid::from_bytes([byte; 16])
    }

    fn item(byte: u8) -> AppearanceItem {
        AppearanceItem {
            item: id(byte),
            asset: id(byte.wrapping_add(1)),
        }
    }

    fn look() -> crate::avatars::AvatarLook {
        crate::avatars::AvatarLook {
            first_name: "Bot".to_owned(),
            last_name: "One".to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![9, 8, 7],
            height: 1.8125,
            hover: 0.25,
            outfit: Outfit {
                wearables: crate::outfit::wearable_layers(&[
                    vec![item(1), item(2)],
                    Vec::new(),
                    vec![item(3)],
                ]),
                attachments: vec![
                    AttachmentRecord {
                        point: 4,
                        item: id(4),
                        asset: id(5),
                    },
                    AttachmentRecord {
                        point: 6,
                        item: id(6),
                        asset: id(7),
                    },
                ],
            },
        }
    }

    /// One `bakedcache` or `bc8` element: the map `BakedToOSD` writes
    /// (`WearableCacheItem.cs` 147–149) and `Unpack` reads at 1015–1019.
    ///
    /// The index is a `<binary>` and not an `<integer>`, because the pin writes
    /// it with `OSD.FromUInteger` (147) and `TextureIndex` is a `uint` (36), and
    /// in the pinned dependency that constructs a four-byte big-endian binary
    /// (`OpenMetaverse.StructuredData/StructuredData.cs` 812). Q899's review FIX
    /// 5 is the round: this module's writer emitted an integer, its reader took
    /// one, and a row the pin wrote refused with `AppearanceDataError::Value` at
    /// 594.
    fn cache_element(index: i32, cache: u8, texture: u8) -> String {
        format!(
            "<map><key>textureindex</key>{}\
             <key>cacheid</key><uuid>{}</uuid>\
             <key>textureid</key><uuid>{}</uuid></map>",
            index_osd(index),
            id(cache),
            id(texture)
        )
    }

    /// The `<binary>` element `OSD.FromUInteger` gives one index, as base64.
    ///
    /// The strings are the review's own capture and not this module's encoder run
    /// over the same values: it serialized index 8 with the pinned library and
    /// obtained `AAAACA==`, which it read back as 8. The other five are that
    /// capture's own arithmetic — four bytes big endian of the `uint` — written
    /// out for the indices this module's tests name, and
    /// [`a_pinned_four_byte_texture_index_survives_load_and_save`] is the case
    /// that reads the capture's element back.
    fn index_osd(index: i32) -> String {
        let text = match index {
            -1 => "/////w==",
            0 => "AAAAAA==",
            8 => "AAAACA==",
            9 => "AAAACQ==",
            40 => "AAAAKA==",
            44 => "AAAALA==",
            45 => "AAAALQ==",
            other => panic!(
                "the table above covers every index this module's cases name and \
                 {other} is not in it"
            ),
        };
        format!("<binary>{text}</binary>")
    }

    /// The look a caller that loaded a row and then re-saved it builds: the
    /// seven fields [`crate::avatars::AvatarLook`] carries come off the read and
    /// the two the look cannot carry stay in [`Imported`], which is the split
    /// Q899 FIX 5 made explicit.
    fn look_from(read: &Stored) -> crate::avatars::AvatarLook {
        crate::avatars::AvatarLook {
            first_name: "Bot".to_owned(),
            last_name: "One".to_owned(),
            title: String::new(),
            visual_params: read.visual_params.clone(),
            texture: read.texture.clone(),
            height: read.height,
            hover: read.hover,
            outfit: read.outfit.clone(),
        }
    }

    /// A document's top-level keys in the order they were written. [`Map`] keeps
    /// insertion order and [`from_xml`] keeps document order, so this reads back
    /// what the writer wrote and not a sorted view of it: the same reading
    /// `the_key_order_ferroan_packs_is_the_one_the_pin_writes` makes of the
    /// recording in `tests/outfit_recording.rs`, which compares two documents and
    /// so needs no list of its own.
    fn key_order(bytes: &[u8]) -> Vec<String> {
        from_xml(bytes)
            .expect("a document this module wrote")
            .as_map()
            .expect("and a map at its top")
            .keys()
            .cloned()
            .collect()
    }

    /// A packed look reads back as the look it came from: every wearable item
    /// and asset and every attachment record, in the order the pin's own `Pack`
    /// writes them and the order `Unpack` reads them. This is the round trip
    /// part 4 exists for — a row this region writes carries the outfit.
    #[test]
    fn a_packed_look_reads_back_as_the_look_it_came_from() {
        let original = look();
        let read =
            unpack(&pack(&original, &Imported::default())).expect("the row this module wrote");

        assert_eq!(read.height, original.height);
        assert_eq!(read.hover, original.hover);
        assert_eq!(read.visual_params, original.visual_params);
        assert_eq!(read.texture, original.texture);
        assert_eq!(
            read.imported,
            Imported::default(),
            "the pair an appearance Ferroan built carries: the zero `m_serial` \
             (184) and the null `m_cacheitems` (70), so `pack` writes the zero \
             serial and neither cache key"
        );
        assert_eq!(
            read.outfit.attachments, original.outfit.attachments,
            "point, item and asset, in the order `GetAttachments` answers them"
        );
        assert_eq!(read.outfit.wearables.len(), 3);
        assert_eq!(
            read.outfit.wearables[0].items(),
            &[item(1), item(2)],
            "a layer keeps the order `Add` appended it in"
        );
        assert!(
            read.outfit.wearables[1].items().is_empty(),
            "an empty layer stays empty and is not filled with a default"
        );
        assert_eq!(read.outfit.wearables[2].items(), &[item(3)]);
    }

    /// The shape the pin's own writer produces at outbound version 0.8: the
    /// layer run split at [`PV7_WEARABLES`] with the tail under `wrbls8`, and
    /// `te8` rather than the `textures` face list. Eighteen layers, so the split
    /// fires, and the read concatenates the two runs back the way `Unpack` does
    /// (983–990) rather than placing them at the type index they came from.
    #[test]
    fn a_packed_look_splits_the_layers_the_way_the_pins_pv8_branch_does() {
        let mut original = look();
        let many: Vec<Vec<AppearanceItem>> = (0..18u8)
            .map(|index| vec![item(index.wrapping_mul(3).wrapping_add(1))])
            .collect();
        original.outfit.wearables = crate::outfit::wearable_layers(&many);

        let xml =
            String::from_utf8(pack(&original, &Imported::default())).expect("the pin writes UTF-8");
        assert!(xml.contains("wrbls8"), "the tail is under its own key");
        assert!(xml.contains("te8"), "the bake bytes, not a face list");
        assert!(
            !xml.contains("<textures>"),
            "and not the PV7 face array, which the look cannot hold"
        );

        let read =
            unpack(&pack(&original, &Imported::default())).expect("the row this module wrote");
        assert_eq!(read.outfit.wearables.len(), 18);
        assert_eq!(
            read.outfit.wearables[16].items(),
            &[item(49)],
            "the tail lands after the head, which is the order the pin wrote it"
        );
    }

    /// A row the pin wrote for a presence with no texture takes `Pack`'s early
    /// return (789–790): the three keys and nothing else. A read of it answers
    /// the constructor appearance and not an empty one, because all three keys
    /// that would carry a layer, a `te8` or a `visualparams` are absent and
    /// `Unpack` 941–943 installed their defaults before it read anything (Q899
    /// FIX 6). This is the row the FIX names: it is LLSD XML this module's own
    /// encoder wrote and the pin's `SpawnBot` would read, and before the FIX it
    /// restored a resident wearing nothing.
    #[test]
    fn a_row_with_no_texture_carries_the_three_keys_only() {
        let mut bare = look();
        bare.texture = Vec::new();
        bare.outfit = Outfit::default();

        let xml =
            String::from_utf8(pack(&bare, &Imported::default())).expect("the pin writes UTF-8");
        assert!(
            !xml.contains("wearables"),
            "the early return writes no layer"
        );
        assert!(!xml.contains("attachments"));

        let read = unpack(&pack(&bare, &Imported::default())).expect("three keys are a row");
        assert_eq!(read.imported, Imported::default());
        assert_eq!(read.height, bare.height, "the row carries its own height");
        assert_eq!(read.texture, default_texture(), "SetDefaultTexture stands");
        assert_eq!(
            read.visual_params,
            ferroan_types::DEFAULT_VISUAL_PARAMS,
            "SetDefaultParams stands"
        );
        assert_eq!(
            read.outfit.wearables,
            default_wearables(),
            "SetDefaultWearables stands, so a short row does not restore an empty outfit"
        );
        assert!(read.outfit.attachments.is_empty());
    }

    /// The other half of 978's rule: an array the row *does* carry replaces the
    /// constructor's fifteen wholesale, and an array it carries but leaves empty
    /// does not, because the pin's test is `wears.Count + wears8Count > 0` and
    /// not "the key is there". A row whose `wearables` is an empty array and
    /// whose `wrbls8` is absent therefore keeps the defaults, and a row carrying
    /// one empty layer answers that one layer and not sixteen. Its row carries
    /// neither float either, so the two the constructor stands in for are read
    /// back here and not only out of the capture.
    #[test]
    fn a_row_carrying_layers_replaces_the_defaults_and_an_empty_one_does_not() {
        let empty = "<llsd><map><key>wearables</key><array></array></map></llsd>";
        let read = unpack(empty.as_bytes()).expect("an empty array is a row");
        assert_eq!(
            read.outfit.wearables,
            default_wearables(),
            "zero layers across the two keys, so the constructor's stand"
        );
        // The two floats the row carries nothing of, and the reason they are
        // asserted here and not only beside the capture: `Unpack` writes `SetSize`
        // inside its `TryGetValue` alone (957–958) and `AvatarPreferencesHoverZ`
        // the same way (955–956), so a row without either leaves the constructor
        // standing. The height is the one of FIX 6's four defaults no case above
        // reads back through `unpack`, and the mutation the review of 2 January
        // drove is the reason: `real_or`'s absent arm answering `0.0` left all
        // 5705 of this crate's lib tests green. 1.9 is 189's own `SetSize` figure
        // and the capture's constructor read; the hover has no figure of its own to
        // keep, 178 declaring the property with no initializer and 250 and 343
        // setting it to zero beside the size.
        assert_eq!(
            read.height, DEFAULT_HEIGHT,
            "the row carries no `height`, so 957–958's `TryGetValue` leaves the \
             constructor's 1.9 (189) standing and `unpack` answers it"
        );
        assert_eq!(
            read.hover, 0.0,
            "and `aphz` is the sibling leg with no constructor figure of its own: \
             955–956 writes the property only inside its `TryGetValue`, so `real`'s \
             zero is what the row leaves"
        );

        let one = "<llsd><map><key>wearables</key>\
                   <array><array></array></array></map></llsd>";
        let read = unpack(one.as_bytes()).expect("one empty layer is a row");
        assert_eq!(read.outfit.wearables.len(), 1);
        assert!(
            read.outfit.wearables[0].items().is_empty(),
            "and the one layer replaces the fifteen rather than joining them"
        );

        // `wrbls8` alone counts: 978 sums the two before it tests, and 984–985
        // fills the second run at `i + wears.Count` with `wears.Count` zero.
        let tail = "<llsd><map><key>wrbls8</key>\
                    <array><array><map><key>item</key>\
                    <uuid>66c41e39-38f9-f75a-024e-585989bfaba9</uuid>\
                    <key>asset</key>\
                    <uuid>66c41e39-38f9-f75a-024e-585989bfab73</uuid></map>\
                    </array></array></map></llsd>";
        let read = unpack(tail.as_bytes()).expect("a tail alone is a row");
        assert_eq!(read.outfit.wearables.len(), 1);
        assert_eq!(
            read.outfit.wearables[0].items(),
            &[DEFAULT_ITEMS[0]],
            "at index zero, which is where `wears8[0]` lands when `wears.Count` is zero"
        );
    }

    /// Q899 FIX 5, and the three legs the FIX names in one test: `Unpack` reads
    /// the serial at 953–955 and both cache arrays at 1007–1036, the wide copy
    /// carries them across a save (256, 278–281), and `Pack` writes them back
    /// (785, 845–853). Before the FIX `pack` took the look alone and wrote the
    /// zero an appearance Ferroan built never set, so a row read out of the
    /// column and saved again lost the serial it had just read and dropped the
    /// cache with it.
    #[test]
    fn an_imported_serial_and_cache_survive_the_load_and_the_save() {
        let row = format!(
            "<llsd><map>\
             <key>serial</key><integer>7</integer>\
             <key>bakedcache</key><array>{}{}</array>\
             <key>bc8</key><array>{}</array>\
             </map></llsd>",
            cache_element(8, 0xaa, 0xbb),
            cache_element(9, 0xcc, 0xdd),
            cache_element(40, 0xee, 0xff),
        );
        let read = unpack(row.as_bytes()).expect("the row this module reads");
        assert_eq!(read.imported.serial, 7, "953–955 reads the serial");

        // 1010 builds `GetDefaultCacheItem`'s forty-five entries and 1013–1034
        // overwrite the three slots the two arrays name, so a read that answered
        // only the records it found and one that answered forty-five nil pairs
        // would each be wrong and this is neither.
        let cache = read
            .imported
            .baked_cache
            .clone()
            .expect("the row carries one");
        assert_eq!(cache.len(), TEXTURE_COUNT as usize);
        assert_eq!(
            cache[8],
            BakedCacheRecord {
                texture_index: 8,
                cache_id: id(0xaa),
                texture_id: id(0xbb),
            },
            "the first half's record lands at the slot it names"
        );
        assert_eq!(
            cache[40].cache_id,
            id(0xee),
            "and `bc8`'s record at its own, 1031"
        );
        assert_eq!(
            cache[0],
            BakedCacheRecord {
                texture_index: 0,
                cache_id: Uuid::nil(),
                texture_id: Uuid::nil(),
            },
            "and a slot no record names keeps the nil pair 47 built"
        );

        // The save. The look comes off the read and the pair comes beside it,
        // which is the whole of the FIX: `AvatarLook` has no field for either.
        let look = look_from(&read);
        let saved = pack(&look, &read.imported);
        let reread = unpack(&saved).expect("the row this module wrote reads");
        assert_eq!(
            reread.imported, read.imported,
            "the pair survives the round trip"
        );
        assert_eq!(reread.outfit, read.outfit, "and so does the look beside it");
        assert!(
            String::from_utf8_lossy(&saved)
                .contains("<key>textureindex</key><binary>AAAACA==</binary>"),
            "and the writer emits the pinned four-byte form the capture holds and \
             not the integer it used to: a row this region writes is a row the \
             pin's `BakedFromOSD` (155–172) reads"
        );

        // The two cache keys' *position*, which every assertion above reads by
        // name and so cannot see: a `pack` that wrote `bakedcache` before `te8`,
        // or after `visualparams`, carries the same nine keys under the same nine
        // names and the same values and passes all of them. The pin writes
        // `serial` 785, `height` 786, `aphz` 787, `wearables` 828, `te8` 835,
        // `bakedcache` 849, `bc8` 852, `visualparams` 857 and `attachments` 865,
        // and this look carries no layer past `MAXWEARABLE_PV7` (60), so 817's
        // `wrbls8` is not among the nine. No recorded row reaches the pair, which
        // is why the position is witnessed here and not by the fixture: all five
        // cases carry `serial 0` and a null `m_cacheitems`, so `key_order` over a
        // recorded document answers this list less `bakedcache` and `bc8` — seven
        // keys for the four, and eight for `universal`, which adds `wrbls8`.
        assert_eq!(
            key_order(&saved),
            [
                "serial",
                "height",
                "aphz",
                "wearables",
                "te8",
                "bakedcache",
                "bc8",
                "visualparams",
                "attachments",
            ],
            "the two cache keys land between the `te8` and the `visualparams`, \
             where 835, 845–853 and 856–857 write them"
        );
    }

    /// Q899's review FIX 5, on the row the review itself captured. Pin10 writes
    /// the texture index with `OSD.FromUInteger` (`WearableCacheItem.cs` 147)
    /// over a `uint` field (36), and in the pinned dependency that constructs a
    /// binary value (`OpenMetaverse.StructuredData/StructuredData.cs` 812): the
    /// review serialized index 8 with the pinned library, obtained
    /// `<binary>AAAACA==</binary>`, and read it back as 8. The same element in a
    /// baked-cache row refused here with `AppearanceDataError::Value` at 594,
    /// because [`number`] took an integer and a real and answered `Value` for
    /// anything else — and the writer at 445 emitted the integer form the test
    /// helper above supplied, so the round trip agreed with itself and disagreed
    /// with the pin.
    ///
    /// The row is the capture's element with populated cache ids, read through
    /// [`unpack`] and written back through [`pack`], which is the load-and-save
    /// the review asks for.
    #[test]
    fn a_pinned_four_byte_texture_index_survives_load_and_save() {
        let row = format!(
            "<llsd><map>\
             <key>serial</key><integer>7</integer>\
             <key>bakedcache</key><array>\
             <map><key>textureindex</key><binary>AAAACA==</binary>\
             <key>cacheid</key><uuid>{}</uuid>\
             <key>textureid</key><uuid>{}</uuid></map>\
             <map><key>textureindex</key><binary>AAAACQ==</binary>\
             <key>cacheid</key><uuid>{}</uuid>\
             <key>textureid</key><uuid>{}</uuid></map>\
             </array></map></llsd>",
            id(0xaa),
            id(0xbb),
            id(0xcc),
            id(0xdd),
        );

        let read = unpack(row.as_bytes()).expect("the row the pinned library wrote");
        let cache = read
            .imported
            .baked_cache
            .clone()
            .expect("the row carries one");
        assert_eq!(
            cache[8],
            BakedCacheRecord {
                texture_index: 8,
                cache_id: id(0xaa),
                texture_id: id(0xbb),
            },
            "the capture's element lands at the slot its four bytes name, with the \
             ids beside it and not the nil pair 47 built"
        );
        assert_eq!(cache[9].cache_id, id(0xcc));

        let saved = pack(&look_from(&read), &read.imported);
        let written = String::from_utf8(saved.clone()).expect("the pin writes UTF-8");
        assert!(
            written.contains("<binary>AAAACA==</binary>"),
            "the save writes the same four bytes the pin wrote"
        );
        assert!(
            written.contains("<binary>AAAACQ==</binary>"),
            "and the second slot's, so the writer is not reading one record's form"
        );
        assert_eq!(
            unpack(&saved)
                .expect("the row this module wrote reads")
                .imported,
            read.imported,
            "and the round trip carries both slots back"
        );
    }

    /// 848's and 851's test is `baked != null && baked.Count > 0`, and the two
    /// halves are not the same: `BakedToOSD` answers a null only for `start >
    /// end` (136–137) and an **empty array** for a run whose slots the cache does
    /// not hold (142–143), so a row this module writes refuses the key on the
    /// count and not on the null. `Imported::baked_cache`'s own doc and the
    /// comment at 845–853 both promise it and `pack` did not do it until this
    /// case: a cache holding none of `BAKE_INDICES`' eleven slots answered two
    /// empty runs and wrote `<array></array>` under each key, which is a shape
    /// the pin never wrote.
    ///
    /// The cache is eight nil pairs and not `GetDefaultCacheItem`'s forty-five,
    /// because 1010 always allocates the forty-five and no row `unpack` reads can
    /// be short of them; the shape is the one a caller that built an `Imported`
    /// by hand reaches, and 142–143's skip is the pin's own leg for it.
    #[test]
    fn a_cache_holding_none_of_the_bake_slots_writes_neither_cache_key() {
        let short: Vec<BakedCacheRecord> = (0..8)
            .map(|index| BakedCacheRecord {
                texture_index: index,
                cache_id: Uuid::nil(),
                texture_id: Uuid::nil(),
            })
            .collect();
        let saved = pack(
            &look(),
            &Imported {
                serial: 0,
                baked_cache: Some(short),
            },
        );
        let written = String::from_utf8_lossy(&saved);
        assert!(
            !written.contains("<key>bakedcache</key>"),
            "848 refuses the empty run the six slots 8, 9, 10, 11, 19 and 20 answer"
        );
        assert!(
            !written.contains("<key>bc8</key>"),
            "and 851 does the same for the five slots 40 through 44"
        );
        assert!(
            written.contains("<key>te8</key>") && written.contains("<key>visualparams</key>"),
            "while the two keys 845–853 sits between are still written, so the row is \
             not short of keys for some other reason"
        );
        let reread = unpack(&saved).expect("the row this module wrote reads");
        assert!(
            reread.imported.baked_cache.is_none(),
            "and the read answers the null 1007's branch leaves, because `bc8` is read \
             only inside it (1023) and neither key came back"
        );
    }

    /// The three rules the cache read has that a flat reader would get wrong, all
    /// of them the pin's and none of them a refusal: `bc8` is read only *inside*
    /// the `bakedcache` branch (1023), so a row carrying `bc8` and no
    /// `bakedcache` leaves `m_cacheitems` null and both keys dropped together; an
    /// index outside `0..TEXTURE_COUNT` is skipped (1016, 1029) and not refused;
    /// and a `bakedcache` that is not an array takes the whole branch past (1007)
    /// rather than answering `Value`, which is the one place in this reader where
    /// a wrong-typed key is not an error.
    #[test]
    fn the_cache_read_follows_the_pins_nesting_and_skips_what_is_out_of_range() {
        let alone = format!(
            "<llsd><map><key>bc8</key><array>{}</array></map></llsd>",
            cache_element(40, 0xee, 0xff)
        );
        let read = unpack(alone.as_bytes()).expect("a row is a row");
        assert_eq!(
            read.imported.baked_cache, None,
            "the pin never reaches 1023 without 1007's test"
        );

        let wrong = format!(
            "<llsd><map><key>bakedcache</key><integer>3</integer>\
             <key>bc8</key><array>{}</array></map></llsd>",
            cache_element(40, 0xee, 0xff)
        );
        assert_eq!(
            unpack(wrong.as_bytes())
                .expect("a wrong-typed key is not an error")
                .imported
                .baked_cache,
            None,
            "and a `bakedcache` that is not an array takes `bc8` with it"
        );

        let mixed = format!(
            "<llsd><map><key>bakedcache</key><array>{}{}{}</array></map></llsd>",
            cache_element(TEXTURE_COUNT, 0xaa, 0xbb),
            cache_element(-1, 0xcc, 0xdd),
            cache_element(TEXTURE_COUNT - 1, 0xee, 0xff),
        );
        let read = unpack(mixed.as_bytes()).expect("an out-of-range index is skipped");
        let cache = read.imported.baked_cache.expect("the in-range one is read");
        assert_eq!(cache.len(), TEXTURE_COUNT as usize);
        assert_eq!(cache[44].cache_id, id(0xee), "slot 44, the last one");
        assert_eq!(
            cache
                .iter()
                .filter(|record| record.cache_id != Uuid::nil())
                .count(),
            1,
            "and 45 and -1 leave their slots at the nil pair"
        );
    }

    /// The three defaults the tests above compare against are the pin's own and
    /// not this module's arithmetic: `fixtures/outfit/outfits.txt` records
    /// `default_layers` and `default_bakes` off the bare constructor and
    /// serializes a `Pack` of an appearance the oracle never re-baked, and
    /// `fixtures/avatar/appearance.json`'s `constructor` read is the pin's own
    /// capture of the fifteen slots. Neither file was written by this module.
    #[test]
    fn the_defaults_a_short_row_restores_are_the_bytes_the_pin_recorded() {
        let fixture = include_str!("../../../fixtures/outfit/outfits.txt");
        let header = |key: &str| -> Option<usize> {
            fixture.lines().find_map(|line| {
                let mut words = line.split_whitespace();
                if words.next()? != key {
                    return None;
                }
                words.next()?.parse().ok()
            })
        };
        let default_layers = header("default_layers").expect("the fixture names its layers");
        let default_bakes = header("default_bakes").expect("the fixture names its bakes");
        assert_eq!(
            default_wearables().len(),
            default_layers,
            "the fifteen slots `SetDefaultWearables` installs"
        );
        assert_eq!(
            default_texture().len(),
            default_bakes,
            "and 64 is not zero, so the pin's early return is a branch the fixture never takes"
        );

        let mut rows = 0;
        for line in fixture.lines() {
            let Some(rest) = line.strip_prefix("xml ") else {
                continue;
            };
            let read = unpack(rest.as_bytes()).expect("the row the C# server serialized");
            rows += 1;
            assert_eq!(
                read.texture,
                default_texture(),
                "case {}: the pin's own `te8` is the default entry's bakes",
                rows
            );
            assert_eq!(
                read.visual_params,
                ferroan_types::DEFAULT_VISUAL_PARAMS,
                "case {}: the pin's own `visualparams` is `SetDefaultParams`' 218 bytes",
                rows
            );
        }
        assert!(
            rows >= 3,
            "the fixture carries at least three cases, found {rows}"
        );

        // The fifteen slots, against the capture rather than against
        // `DEFAULT_ITEMS`: `ferroan-region`'s own read of the same file holds
        // the same figures, and a second reader of it here is what makes the
        // constants above witnessed rather than asserted.
        let captured: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/avatar/appearance.json"))
                .expect("the captured appearance reads");
        assert_eq!(
            captured["pin"].as_str(),
            Some(ferroan_diag::TRANQUILLITY_PIN),
            "the capture was taken against another revision of the reference"
        );
        let constructor = captured["reads"]
            .as_array()
            .expect("the fixture carries reads")
            .iter()
            .find(|read| read["name"].as_str() == Some("constructor"))
            .expect("the fixture carries the constructor read");
        assert_eq!(
            constructor["appearance"]["serial"].as_i64(),
            Some(0),
            "and `m_serial` starts at zero, which is what `Imported::serial` \
             answers for a row without the key"
        );
        // The capture writes an `f32` in the `R` format, which reads `1.9` where
        // the same value widened to an `f64` reads 1.899999976158142 — the two
        // precisions `fixtures/outfit/README.md` names — so the comparison is at
        // `f32` and not at the capture's own digits.
        assert_eq!(
            constructor["appearance"]["height"]
                .as_f64()
                .map(|height| height as f32),
            Some(DEFAULT_HEIGHT),
            "the height the constructor's `SetSize` sets"
        );
        let slots = constructor["appearance"]["wearables"]
            .as_array()
            .expect("the constructor read carries its slots");
        assert_eq!(slots.len(), default_wearables().len());
        for (index, slot) in slots.iter().enumerate() {
            let expected: Vec<AppearanceItem> = slot
                .as_array()
                .expect("a recorded slot is an array")
                .iter()
                .map(|pair| AppearanceItem {
                    item: Uuid::parse_str(pair[0].as_str().expect("the item is a uuid"))
                        .expect("the capture holds a uuid"),
                    asset: Uuid::parse_str(pair[1].as_str().expect("the asset is a uuid"))
                        .expect("the capture holds a uuid"),
                })
                .collect();
            assert_eq!(
                default_wearables()[index].items(),
                expected.as_slice(),
                "slot {index}, as the pin recorded it"
            );
        }
    }

    /// A row this module did not write: LLSD XML built by hand in the pin's key
    /// names, which is what a column seeded by the C# server holds. The wearable
    /// element is a map of two uuids and the attachment is a map of a point and
    /// two, and the read takes both.
    #[test]
    fn a_row_in_the_pins_own_keys_reads_back() {
        let row = "<llsd><map>\
             <key>serial</key><integer>7</integer>\
             <key>height</key><real>1.9</real>\
             <key>aphz</key><real>0.5</real>\
             <key>wearables</key><array><array>\
               <map><key>item</key>\
               <uuid>66c41e39-38f9-f75a-024e-585989bfaba9</uuid>\
               <key>asset</key>\
               <uuid>66c41e39-38f9-f75a-024e-585989bfab73</uuid></map>\
             </array></array>\
             <key>visualparams</key><binary>AQID</binary>\
             <key>attachments</key><array>\
               <map><key>point</key><integer>4</integer>\
               <key>item</key>\
               <uuid>11111111-1111-1111-1111-111111111111</uuid>\
               <key>asset</key>\
               <uuid>22222222-2222-2222-2222-222222222222</uuid></map>\
             </array>\
             </map></llsd>";

        let read = unpack(row.as_bytes()).expect("the pin's own form");
        assert_eq!(read.imported.serial, 7);
        assert_eq!(read.height, 1.9);
        assert_eq!(read.hover, 0.5);
        assert_eq!(read.visual_params, vec![1, 2, 3]);
        assert_eq!(
            read.texture,
            default_texture(),
            "the row carries no `te8`, so `SetDefaultTexture`' entry stands (990–995)"
        );
        assert_eq!(read.outfit.wearables.len(), 1);
        assert_eq!(
            read.outfit.wearables[0].items(),
            &[AppearanceItem {
                item: Uuid::parse_str("66c41e39-38f9-f75a-024e-585989bfaba9").unwrap(),
                asset: Uuid::parse_str("66c41e39-38f9-f75a-024e-585989bfab73").unwrap(),
            }],
            "the row's own ids, at the layer the array holds them in"
        );
        assert_eq!(
            read.outfit.attachments,
            vec![AttachmentRecord {
                point: 4,
                item: Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap(),
                asset: Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap(),
            }]
        );
    }

    /// A layer holding more items than `Add` caps at (160–161) is cut on the read
    /// as it is on the write, and the first place is the first item and not the
    /// last, so a row the pin did not write through `AvatarWearable` still
    /// answers a layer [`Outfit::bytes`] charges and the packet builder can hold.
    #[test]
    fn a_row_with_too_many_items_in_one_layer_is_cut_on_the_read() {
        let layers: Vec<String> = (0..7u8)
            .map(|index| {
                let item = id(index + 1);
                let asset = id(index + 101);
                format!(
                    "<map><key>item</key><uuid>{item}</uuid>\
                     <key>asset</key><uuid>{asset}</uuid></map>"
                )
            })
            .collect();
        let row = format!(
            "<llsd><map><key>wearables</key><array><array>{}</array></array></map></llsd>",
            layers.concat()
        );

        let read = unpack(row.as_bytes()).expect("seven items in one layer");
        assert_eq!(read.outfit.wearables.len(), 1);
        assert_eq!(
            read.outfit.wearables[0].items().len(),
            5,
            "`Add` holds five and the sixth and seventh are dropped"
        );
        assert_eq!(
            read.outfit.wearables[0].items()[0].item,
            id(1),
            "and the first place is the first item"
        );
    }

    /// A nil item does not spend one of the five slots. `Add` returns at
    /// 153-154 before the count test at 160-161, so a layer whose first three
    /// elements are nils still takes five real ones; a read that collected the
    /// layer and cut it at five would answer two. The nils are the pin's own
    /// `tmpOSDA.AsUUID()` on an absent key (977), which `Add` drops.
    #[test]
    fn a_nil_item_does_not_spend_one_of_the_five_slots() {
        let nil = "<map><key>item</key><uuid>00000000-0000-0000-0000-000000000000</uuid>\
                  <key>asset</key><uuid>00000000-0000-0000-0000-000000000000</uuid></map>";
        let mut worn = String::new();
        for _ in 0..3 {
            worn.push_str(nil);
        }
        for index in 1..=7u8 {
            let item = id(index);
            let asset = id(index + 101);
            worn.push_str(&format!(
                "<map><key>item</key><uuid>{item}</uuid>\
                 <key>asset</key><uuid>{asset}</uuid></map>"
            ));
        }
        let row = format!(
            "<llsd><map><key>wearables</key><array><array>{worn}</array></array></map></llsd>"
        );

        let read = unpack(row.as_bytes()).expect("three nils and seven real items");
        let layer = &read.outfit.wearables[0];
        assert_eq!(
            layer.items().len(),
            5,
            "the nils cost no slot, so all five real ones fit"
        );
        assert_eq!(
            layer
                .items()
                .iter()
                .map(|worn| worn.item)
                .collect::<Vec<_>>(),
            vec![id(1), id(2), id(3), id(4), id(5)],
            "and the five are the first five real items, in the order they arrived"
        );
    }

    /// A document asking for more layers than `avatar.rows` leaves is refused and
    /// not sized to. The pin's `Unpack` resizes to `wears.Count + wears8Count`
    /// (978) with no bound of its own, so the count comes off the wire and
    /// Ferroan's bound has to land before the resize; the refusal is the
    /// observable half of that, and the resize it avoids was measured separately
    /// rather than asserted here.
    ///
    /// The read holds `crate::parcels::limits_lock` for its whole body, which it
    /// did not when this pair was first written and which the attachment test
    /// below then reddened for. Its two refusals move the same process-global
    /// counter that test reads across, and `avatar.rows` is refused at one site
    /// in this crate and no other, so these two tests are the only things that
    /// can move it: run together in one binary without this lock they interleave
    /// and the other's exact delta reads two hits too many. The figure says so —
    /// the whole `ferroan-scene --lib` run reddened the attachment test at
    /// `left: 3, right: 1`, and 3 is this test's two refusals plus its one. A
    /// filtered run does not show it, because the two tests then do not share a
    /// process, which is why the pair needed the full binary and not a name.
    #[test]
    fn a_row_asking_for_more_layers_than_the_bound_is_refused() {
        let _lock = crate::parcels::limits_lock();
        // A filler that is a layer the pin would read: an empty array, which is
        // what a resident wearing nothing at that type stores. It was an
        // `<integer>` until Q899's first-pass review named the unguarded element
        // cast, and an integer element is not a layer at all — the pin throws on
        // it at 981 — so once `unpack` refuses one this document is a wrong-typed
        // row and not an over-long one, and the second half below stopped
        // reaching `wrbls8`'s count. The count is this test's subject and the
        // element's type is the other's.
        let element = "<array></array>";
        let row = format!(
            "<llsd><map><key>wearables</key><array>{}</array></map></llsd>",
            element.repeat(MAX_ROWS as usize + 1)
        );
        assert!(
            matches!(unpack(row.as_bytes()), Err(AppearanceDataError::Bound)),
            "one layer past the bound is refused"
        );

        // The two keys share one count: `wearables` filling the bound leaves
        // nothing for `wrbls8`, which `Unpack` concatenates into the one resize
        // at 978 and fills at 984–985 rather than replacing, and a row that
        // carries both is refused on the second.
        let both = format!(
            "<llsd><map><key>wearables</key><array>{}</array>\
             <key>wrbls8</key><array>{element}</array></map></llsd>",
            element.repeat(MAX_ROWS as usize)
        );
        assert!(
            matches!(unpack(both.as_bytes()), Err(AppearanceDataError::Bound)),
            "the bound is the rows left, and `wrbls8` asks for one more"
        );
    }

    /// The other of the two array counts `avatar.rows` bounds. `Unpack` appends
    /// every element of the attachments array and bounds nothing (1053–1056), so
    /// a stored row's attachment count comes off the wire exactly as its layer
    /// count does, and the read reports the refusal once under `avatar.rows` and
    /// the route `bot.load-persistent` names.
    #[test]
    fn a_row_asking_for_more_attachments_than_the_bound_is_refused() {
        // The counter is process-global and every other door in this crate that
        // refuses under the same id moves it, so the before/after readings hold
        // the lock every counter-reading test takes.
        let _lock = crate::parcels::limits_lock();
        let element = "<map><key>point</key><integer>4</integer>\
                       <key>item</key><uuid>11111111-1111-1111-1111-111111111111</uuid>\
                       <key>asset</key><uuid>22222222-2222-2222-2222-222222222222</uuid></map>";
        let row = format!(
            "<llsd><map><key>attachments</key><array>{}</array></map></llsd>",
            element.repeat(MAX_ROWS as usize + 1)
        );
        let before = crate::parcels::limit_hits(ferroan_diag::AVATAR_ROWS, "refuse");
        assert!(
            matches!(unpack(row.as_bytes()), Err(AppearanceDataError::Bound)),
            "one attachment past the bound is refused"
        );
        assert_eq!(
            crate::parcels::limit_hits(ferroan_diag::AVATAR_ROWS, "refuse"),
            before + 1,
            "and the refusal reports once"
        );

        // At the bound the read answers, so the refusal is past the count and not
        // at it: 4,096 records are read and nothing is reported for them.
        let at = format!(
            "<llsd><map><key>attachments</key><array>{}</array></map></llsd>",
            element.repeat(MAX_ROWS as usize)
        );
        let read = unpack(at.as_bytes()).expect("the bound itself is admitted");
        assert_eq!(
            read.outfit.attachments.len(),
            MAX_ROWS as usize,
            "every record the bound allows is read, in the order it arrived"
        );
        assert_eq!(
            crate::parcels::limit_hits(ferroan_diag::AVATAR_ROWS, "refuse"),
            before + 1,
            "and an admitted read is silent"
        );
    }

    /// The third of the array counts `avatar.rows` bounds, and the one that buys
    /// the walk and not the memory: neither cache loop sizes an allocation,
    /// because `GetDefaultCacheItem`'s forty-five entries stand whatever the
    /// array holds (1010), so the count a document sets bounds only how long the
    /// loop runs. The pin bounds none of the three and walks all three (978,
    /// 1053–1056, 1013–1021, 1026–1034); AGENTS §6 asks for the bound whichever
    /// of the two it buys, and the two arrays are counted apart and not against
    /// one another because — unlike the layers, which 978 concatenates into the
    /// one resize — neither count is an allocation the other shares.
    #[test]
    fn a_row_asking_for_more_cache_entries_than_the_bound_is_refused() {
        let _lock = crate::parcels::limits_lock();
        let row = format!(
            "<llsd><map><key>bakedcache</key><array>{}</array></map></llsd>",
            cache_element(0, 0xaa, 0xbb).repeat(MAX_ROWS as usize + 1)
        );
        let before = crate::parcels::limit_hits(ferroan_diag::AVATAR_ROWS, "refuse");
        assert!(
            matches!(unpack(row.as_bytes()), Err(AppearanceDataError::Bound)),
            "one cache entry past the bound is refused"
        );
        assert_eq!(
            crate::parcels::limit_hits(ferroan_diag::AVATAR_ROWS, "refuse"),
            before + 1,
            "and the refusal reports once"
        );

        // Each array at the bound is admitted, and the second overwrites the
        // first's slot rather than joining it: both loops write into the same
        // forty-five entries, which is why `bc8` nests inside `bakedcache`'s
        // branch and not beside it.
        let both = format!(
            "<llsd><map><key>bakedcache</key><array>{}</array>\
             <key>bc8</key><array>{}</array></map></llsd>",
            cache_element(0, 0xaa, 0xbb).repeat(MAX_ROWS as usize),
            cache_element(0, 0xcc, 0xdd).repeat(MAX_ROWS as usize),
        );
        let read = unpack(both.as_bytes()).expect("each array at the bound is admitted");
        let cache = read.imported.baked_cache.expect("and both are read");
        assert_eq!(cache.len(), TEXTURE_COUNT as usize);
        assert_eq!(
            cache[0].texture_id,
            id(0xdd),
            "so `bc8`'s last record is the one that stands"
        );
        assert_eq!(
            crate::parcels::limit_hits(ferroan_diag::AVATAR_ROWS, "refuse"),
            before + 1,
            "and an admitted read is silent"
        );
    }

    /// A document that is LLSD and not a map, and a key holding a value the pin
    /// would not read, are both errors and neither is a panic: `SpawnBot`'s cast
    /// at 1080 and its `AsUUID` and `AsInteger` calls throw inside the pin's one
    /// `try`, and the catch takes either for the constructor appearance.
    #[test]
    fn a_row_that_is_not_the_pins_form_is_an_error_and_not_a_panic() {
        assert!(matches!(
            unpack(b"<llsd><integer>1</integer></llsd>"),
            Err(AppearanceDataError::NotAMap)
        ));
        assert!(matches!(
            unpack(b"<llsd><map><key>serial</key><string>seven</string></map></llsd>"),
            Err(AppearanceDataError::Value)
        ));
        assert!(matches!(
            unpack(b"<llsd><map><key>wearables</key><integer>3</integer></map></llsd>"),
            Err(AppearanceDataError::Value)
        ));
        // The element-level cast `array_of` cannot see: a layer that is not an
        // array, beside the key that is. The pin casts every element at 981 and
        // 985 inside the one `try` at 960, and the attachment element's own cast
        // at 1055 is answered with the same error as this one's.
        assert!(matches!(
            unpack(
                b"<llsd><map><key>wearables</key>\
                  <array><integer>1</integer></array></map></llsd>"
            ),
            Err(AppearanceDataError::Value)
        ));
        assert!(matches!(
            unpack(
                b"<llsd><map><key>attachments</key>\
                  <array><integer>1</integer></array></map></llsd>"
            ),
            Err(AppearanceDataError::Value)
        ));
    }
}
