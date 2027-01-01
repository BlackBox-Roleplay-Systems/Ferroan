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
//     (Pack 781-869, Unpack 939-1069, SetDefaultWearables 327-330,
//      SetDefaultParams 352-355, SetDefaultTexture 366-369, MAXWEARABLE_PV7 60,
//      BAKE_INDICES 63, TEXTURE_COUNT_PV7 58, BAKES_COUNT_PV7 59)
//   Source/OpenSim.Framework/WearableCacheItem.cs
//     (GetDefaultCacheItem 42-51, BakedToOSD 129-154, BakedFromOSD 155-172)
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
//! it (1074–1091, `AvatarAppearance.Unpack` 939–1069). `Pack` is the wide form:
//! beside the serial, the height and the hover it writes `wearables` layer by
//! layer through `AvatarWearable.Pack` (`AvatarWearable.cs` 119–132) and
//! `attachments` through `AvatarAttachment.Pack` (`AvatarAttachment.cs` 58–66),
//! so a bot's stored look carries what it wears and what it has on. A column
//! Ferroan writes has to carry them too, and a column the pin wrote has to read
//! back into them.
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
//! Nothing here is called from production yet. The column has no producer: the
//! pin's writer is `BotPersistenceManager`, whose Rust side is
//! [`crate::bot_persistence`], and
//! [`crate::bot_persistence::PersistentBotWrite::appearance`] is opaque bytes a
//! test fills. What this module adds is the form and the bounds, so the door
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

/// `AvatarAppearance.MAXWEARABLE_PV7` (`AvatarAppearance.cs` 60 at Pin10
/// `7dbaf74dd6`), the layer count `Pack` splits `wrbls8` off at once the
/// outbound version takes the PV8 branch (809–822). The constant lives on
/// `AvatarAppearance`, not on the `AvatarWearable` whose `Pack` it counts.
const PV7_WEARABLES: usize = 16;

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
    /// The document carries past [`MAX_ROWS`] wearable layers or attachment
    /// records. The pin's `Unpack` bounds neither — it resizes to
    /// `wears.Count + wears8Count` (978) and appends every element of the
    /// attachments array (1053–1056) — so this is Ferroan's bound and it
    /// reports through `avatar.rows`.
    #[error("the stored appearance carries past its bound")]
    Bound,
    /// A key holds a value the pin's `Unpack` would not read: a `serial` that is
    /// not a number, a `height` or an `aphz` that is not a real, a wearable
    /// *layer* that is not an array (981, 985), an element inside one that is
    /// not a map of two uuids, an attachment that is not a map of a point and
    /// two uuids. The pin throws inside its one `try` (960–1063) and the catch
    /// leaves the appearance half unpacked, which is not an answer this crate
    /// can hand back as a look, so it is an error here.
    #[error("a stored appearance key holds a value the pin would not read")]
    Value,
}

/// What one stored `appearance_data` row holds, read back.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    /// `AvatarAppearance.Serial`, which `Pack` writes at 785 and `Unpack` reads
    /// at 953–955. [`crate::avatars::AvatarLook`] carries no serial, so a look
    /// this crate packs writes the zero an appearance it built never set and
    /// reading one back gives nothing to put on a look; the field is here
    /// because the pin's row has it and a row written elsewhere may carry it.
    pub serial: i32,
    /// `AvatarAppearance.AvatarHeight`, the Z of `AvatarSize`
    /// (`AvatarAppearance.cs` 958–959, through `SetSize`).
    pub height: f32,
    /// `AvatarPreferencesHoverZ` (956–957).
    pub hover: f32,
    /// `AvatarAppearance.VisualParams`, the `visualparams` binary (1038–1044).
    pub visual_params: Vec<u8>,
    /// `TextureEntry.GetBakesBytes`, the `te8` binary (993–998). Empty where the
    /// row carries no `te8`, which is what `Unpack`'s `SetDefaultTexture` (941)
    /// starts from and the absent branch leaves alone.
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
/// early return at 788–789 — Ferroan's look has no null texture, so the empty
/// vector stands in for the one the pin's `m_texture` can be. Past it the PV8
/// branch writes `wrbls8` for the layers past [`PV7_WEARABLES`] and then
/// `wearables` for the first sixteen, `te8` for the bake bytes, `visualparams`
/// and `attachments`. `bakedcache` and `bc8` are left out because the look
/// carries no `m_cacheitems` and the pin omits both when that is null
/// (847–855).
pub fn pack(look: &crate::avatars::AvatarLook) -> Vec<u8> {
    let mut entries = Map::new();
    // Ferroan's look carries no serial to write; see `Stored::serial`.
    entries.insert("serial".to_owned(), Llsd::Integer(0));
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

/// `SpawnBot`'s read of one row (1074–1091): the LLSD XML back to the appearance
/// it came from, through `Unpack`'s own keys and order.
///
/// `Unpack` starts from the constructor appearance and then overwrites what the
/// map holds (940–959), so a key the row lacks leaves the default and a row with
/// nothing in it answers the default appearance. [`Stored`] answers what the row
/// held instead: an empty vector and a zero where the pin would leave
/// `SetDefaultTexture`'s entry and `SetDefaultParams`' parameters, because this
/// crate's look has no default of its own to fall back to
/// ([`crate::bot::empty_appearance`], Q631, docs/found/Q631.md) and inventing one
/// here would put a value in a row that never carried it.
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
        serial: number(cell(map, "serial"))?,
        height: real(cell(map, "height"))?,
        hover: real(cell(map, "aphz"))?,
        visual_params: bytes_of(cell(map, "visualparams"))?,
        texture: bytes_of(cell(map, "te8"))?,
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
fn number(value: &Llsd) -> Result<i32, AppearanceDataError> {
    match value {
        Llsd::Undef => Ok(0),
        Llsd::Integer(n) => Ok(*n),
        Llsd::Real(r) => Ok(*r as i32),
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
/// test and logs past otherwise (1045). An absent key is the empty vector, which
/// is what `SetDefaultTexture` (941) and `SetDefaultParams` (942) leave.
fn bytes_of(value: &Llsd) -> Result<Vec<u8>, AppearanceDataError> {
    match value {
        Llsd::Undef => Ok(Vec::new()),
        Llsd::Binary(bytes) => Ok(bytes.clone()),
        _ => Err(AppearanceDataError::Value),
    }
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

    /// A packed look reads back as the look it came from: every wearable item
    /// and asset and every attachment record, in the order the pin's own `Pack`
    /// writes them and the order `Unpack` reads them. This is the round trip
    /// part 4 exists for — a row this region writes carries the outfit.
    #[test]
    fn a_packed_look_reads_back_as_the_look_it_came_from() {
        let original = look();
        let read = unpack(&pack(&original)).expect("the row this module wrote");

        assert_eq!(read.height, original.height);
        assert_eq!(read.hover, original.hover);
        assert_eq!(read.visual_params, original.visual_params);
        assert_eq!(read.texture, original.texture);
        assert_eq!(read.serial, 0, "the look carries no serial to write");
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

        let xml = String::from_utf8(pack(&original)).expect("the pin writes UTF-8");
        assert!(xml.contains("wrbls8"), "the tail is under its own key");
        assert!(xml.contains("te8"), "the bake bytes, not a face list");
        assert!(
            !xml.contains("<textures>"),
            "and not the PV7 face array, which the look cannot hold"
        );

        let read = unpack(&pack(&original)).expect("the row this module wrote");
        assert_eq!(read.outfit.wearables.len(), 18);
        assert_eq!(
            read.outfit.wearables[16].items(),
            &[item(49)],
            "the tail lands after the head, which is the order the pin wrote it"
        );
    }

    /// A row the pin wrote for a presence with no texture takes `Pack`'s early
    /// return (788–789): the three keys and nothing else, and a read of it
    /// answers no texture rather than a refusal.
    #[test]
    fn a_row_with_no_texture_carries_the_three_keys_only() {
        let mut bare = look();
        bare.texture = Vec::new();
        bare.outfit = Outfit::default();

        let xml = String::from_utf8(pack(&bare)).expect("the pin writes UTF-8");
        assert!(
            !xml.contains("wearables"),
            "the early return writes no layer"
        );
        assert!(!xml.contains("attachments"));

        let read = unpack(&pack(&bare)).expect("three keys are a row");
        assert_eq!(read.serial, 0);
        assert_eq!(read.height, bare.height);
        assert!(read.texture.is_empty());
        assert!(read.outfit.wearables.is_empty());
        assert!(read.outfit.attachments.is_empty());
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
        assert_eq!(read.serial, 7);
        assert_eq!(read.height, 1.9);
        assert_eq!(read.hover, 0.5);
        assert_eq!(read.visual_params, vec![1, 2, 3]);
        assert!(read.texture.is_empty(), "the row carries no `te8`");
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
