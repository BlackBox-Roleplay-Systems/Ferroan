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
//   Source/OpenSim.Framework/AvatarAttachment.cs (33-51, the record below)
//   Source/OpenSim.Framework/AvatarAppearance.cs
//     (the wide copy 259-275 and 291-294, GetAttachments 568-580,
//      AppendAttachment 582-605, SetAttachment 634-688, the clear row 645-646)
//   Source/OpenSim.Framework/AvatarWearable.cs (Add 151-165)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// `AttachmentRecord` and the documentation above it moved here from
// `crate::frame::scene_detach`, which carried this notice before the move and
// whose own porting footer names the same three files. The rest of this file is
// Ferroan's own.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q899 (P5.47c1): the two halves of `AvatarAppearance` an appearance carries
//! beside the four fields the viewer packets read — the wearable layers and
//! the attachment records.
//!
//! The pin's wide copy is `AvatarAppearance(AvatarAppearance, bool, bool)`
//! (`Source/OpenSim.Framework/AvatarAppearance.cs` 238–300 at Pin10
//! `7dbaf74dd6`). Two of its legs are data the four fields the packets read
//! do not reach: 259–275 copies `m_wearables` layer by layer through
//! `AvatarWearable.Add` when `copyWearables` is set and clears them when it is
//! not, and 291–294 copies `m_attachments` through `GetAttachments` (568–580)
//! and `AppendAttachment` (582–605) **whatever `copyWearables` is**. The four
//! wide-copy doors the row names — `BotManager.cs` 507–514, the two
//! save-appearance doors (1610, 1638) and create from an outfit (494–505) — all
//! pass `true`, so on every one of them both legs ride; the asymmetry between
//! them has no caller here and is named rather than ported.
//!
//! Neither half gets a second Rust type here. The pin's `WearableItem` is
//! `ferroan_services::avatar::AppearanceItem` already and its
//! `AvatarWearable.Add` (`AvatarWearable.cs` 151–165) is
//! [`WearableLayers::add`] already, so [`Outfit::wearables`] is a list of
//! those layers and [`wearable_layers`] builds one through the method the
//! avatar service's own reader uses. The attachment record was this crate's
//! `frame::scene_detach::AttachmentRecord` before Q899 moved it here, so the
//! appearance a look carries and the presence's live model
//! ([`crate::frame`]`::AppearanceAttachments`) stay one Rust type for the
//! pin's one `AvatarAttachment` (`Source/OpenSim.Framework/AvatarAttachment.cs`
//! 33–51). No line of C# code is copied into this file.

// The pin's `WearableItem` and its `AvatarWearable` layer are the avatar
// service's two types already; re-exported here so a reader of the scene's
// appearance forms names one type and not a second copy of it.
pub use ferroan_services::avatar::{AppearanceItem, WearableLayers};
use uuid::Uuid;

/// One `AvatarAttachment` (`Source/OpenSim.Framework/AvatarAttachment.cs`
/// 33–51 at Pin10 `7dbaf74dd6`): the point, the item and the asset. The
/// pin's copy constructor (39–44) carries all three and `GetAttachments`
/// (568–580) copies every entry into a new list, so the model hands out
/// copies and not references; the asset is the baked id the inventory form
/// rewrites (`UpdateKnownItem` 1096) and the ground form drops with the
/// record, and it is carried here because
/// [`crate::frame`]`::AppearanceAttachments::set_attachment`'s already-attached
/// refusal (661–665) reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachmentRecord {
    /// The point the record was appended or replaced at: the stripped point
    /// on an append (678–679) and the point as given on a replace (683),
    /// which carries no `0x80` bit, so both are the map's key.
    pub point: i32,
    /// `AvatarAttachment.ItemID`, the inventory item the attachment is.
    pub item: Uuid,
    /// `AvatarAttachment.AssetID`, the baked asset id. Zero on a record the
    /// service's stored row produced, which is why the refusal at 661 tests
    /// it and not the record alone.
    pub asset: Uuid,
}

impl AttachmentRecord {
    pub(crate) fn new(point: i32, item: Uuid, asset: Uuid) -> Self {
        Self { point, item, asset }
    }
}

/// The two halves of `AvatarAppearance` an outfit carries beside the four
/// fields the viewer packets read (`AvatarAppearance.cs` 259–275 and
/// 291–294). [`Outfit::default`] is the empty pair, which is what a look built
/// without an arrival read carries and what `AvatarWearable`'s own default
/// constructor does not: the pin's default appearance fills the six default
/// slots (`SetDefaultWearables` 327–330), and Ferroan's stands in for it with
/// nothing, as `crate::bot::empty_appearance` already records
/// (docs/found/Q631.md).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outfit {
    /// `AvatarAppearance.m_wearables`, one layer per wearable type in the
    /// type's own order, each a list in `AvatarWearable`'s insertion order.
    pub wearables: Vec<WearableLayers>,
    /// `AvatarAppearance.m_attachments` read the way `GetAttachments` (568–580)
    /// reads it: point by point in key order and insertion order inside a
    /// point, which is the order the pin's copy re-appends them in.
    pub attachments: Vec<AttachmentRecord>,
}

/// [`Outfit::wearables`] built from one layer per wearable type, every item of
/// every layer through [`WearableLayers::add`] — the pin's `AvatarWearable.Add`
/// (`AvatarWearable.cs` 151–165), which the wide copy at `AvatarAppearance.cs`
/// 259–275 also goes through, so a nil item is dropped, a repeated item keeps
/// its first place and takes the last asset, and a layer holds five.
pub fn wearable_layers(layers: &[Vec<AppearanceItem>]) -> Vec<WearableLayers> {
    layers
        .iter()
        .map(|items| {
            let mut layer = WearableLayers::default();
            for item in items {
                layer.add(*item);
            }
            layer
        })
        .collect()
}

/// The attachment records a set of stored `_ap_` rows leaves an appearance
/// wearing, read through the presence's own model
/// ([`crate::frame::scene_detach::AppearanceAttachments::load`]) so the clear
/// rule — every key's clear row ahead of the appends its own ids parse to, and
/// a later key at the same raw point lifting an earlier key's appends
/// (`AvatarAppearance.cs` 645–646) — has one implementation and not a second
/// one beside it (Q571e). An arrival hands the answer to the look it builds
/// ([`crate::avatars::AvatarLook`]'s `outfit`) beside posting the same rows to
/// the presence.
pub fn worn_attachments(rows: &[crate::attachments::StoredAttachment]) -> Vec<AttachmentRecord> {
    let mut model = crate::frame::scene_detach::AppearanceAttachments::default();
    model.load(rows);
    model.get_attachments()
}

impl Outfit {
    /// The bytes [`crate::npc::appearance_within_bound`] and
    /// [`crate::bot::outfit_look_within_bound`] charge: the two ids of every
    /// worn item and the three of every attachment record, each id counted at
    /// its own 16. The pin reads no cap on either half, so the charge is
    /// Ferroan's and the two bounds' own files name it.
    pub(crate) fn bytes(&self) -> u64 {
        let wears = u64::try_from(
            self.wearables
                .iter()
                .map(|layer| layer.items().len())
                .sum::<usize>(),
        )
        .unwrap_or(u64::MAX)
        .saturating_mul(32);
        let attaches = u64::try_from(self.attachments.len())
            .unwrap_or(u64::MAX)
            .saturating_mul(48);
        wears.saturating_add(attaches)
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

    /// The charge counts two ids per worn item and three per attachment
    /// record, and saturates rather than wrapping at a length no `Vec` holds.
    #[test]
    fn the_outfit_charges_two_ids_per_wearable_and_three_per_attachment() {
        let empty = Outfit::default();
        assert_eq!(empty.bytes(), 0);
        let worn = Outfit {
            wearables: wearable_layers(&[vec![item(1), item(2), item(3)]]),
            attachments: Vec::new(),
        };
        assert_eq!(worn.bytes(), 96);
        let attached = Outfit {
            wearables: Vec::new(),
            attachments: vec![AttachmentRecord::new(4, id(1), id(2)); 2],
        };
        assert_eq!(attached.bytes(), 96);
    }

    /// A layer is built through `AvatarWearable.Add`, so a repeated item keeps
    /// its first place and takes the last asset written for it, and the item
    /// past a layer's five is dropped.
    #[test]
    fn a_built_layer_adds_the_way_the_pins_own_copy_does() {
        let repeat = AppearanceItem {
            item: id(1),
            asset: id(20),
        };
        let layers = wearable_layers(&[vec![
            item(1),
            item(2),
            repeat,
            item(3),
            item(4),
            item(5),
            item(6),
        ]]);
        let items: Vec<AppearanceItem> = layers[0].items().to_vec();
        assert_eq!(items.len(), 5, "the layer holds five");
        assert_eq!(
            items[0], repeat,
            "a repeated item keeps its first place and takes the last asset"
        );
        assert_eq!(items[4], item(5), "and the seventh item is dropped");
    }
}
