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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (ChangePlacement 674-688, and the one call that reaches it, 661)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendRemoveInventoryItems 13561-13586,
//      SendBulkUpdateInventory(InventoryFolderBase[], InventoryItemBase[])
//      13618-13700)
//   Source/OpenSim.Framework/Util.cs (PermissionMask.All 54-90)
//   Source/OpenSim.Framework/ScriptCompileTarget.cs
//     (ScriptCompileTargets.ForViewer 58, RegionOnlyFlags 75, LslOnLuauFlag 50
//      and ScriptEngineChoices.Mask 190)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The C# source is not copied. The two writers are rebuilt over the LLSD-XML
// helpers `inventory_transfer.rs` carries for the pin's own
// `EventQueueGetHandlers.cs` element (466-516), which the recording pins byte
// for byte, and over `create_update::inventory_crc`, which is the port of the
// pin library's `Helpers.InventoryCRC`.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `Scene.ChangePlacement`'s three viewer messages (Q941, P5.120).
//!
//! `Scene.AddInventoryItem`'s fallback (614-672) puts an item the service
//! refused in a folder it chose, and when the folder the packet named was not
//! zero it tells the viewer where the item went before the caller's own reply:
//! 661 calls [`change_placement`]'s port, which reads the parent (680), sends
//! the removal (681), the bulk update (682) and the alert naming both folders
//! (686). Ferroan logged the line instead of sending any of the three until
//! this module and the sink `ferroan-region`'s shared add feeds.
//!
//! The two elements are **event-queue** writes and the alert is a **packet**,
//! and the split is the pin's own: `SendRemoveInventoryItems` and
//! `SendBulkUpdateInventory` both end in `eq.Enqueue(eq.EndEventToBytes(sb),
//! m_agentId)` (13585 and 13699), so they are queued on the agent's event
//! queue and resolved by agent id, while `SendAgentAlertMessage` (3232-3243)
//! ends in `OutPacket(alertPack, ThrottleOutPacketType.Task)` (12970) and rides
//! the client's own connection. Ferroan delivers them the same two ways and to
//! the same one viewer: the elements through the region-installed sink behind
//! `Scene::emit_event`, the alert through that viewer's own `ViewerFeed`, which
//! is where its session comes from too. Neither rides the circuit Q912 FIX 6
//! captures for the reply — 676 and 679 re-resolve the presence and the client
//! where `ChangePlacement` runs, and they run **before** 680's read, so the
//! posting worker resolves the seat first (`TerrainFrame::placement_seat`,
//! `frame/scene_placement.rs`) and this notice carries the seat's
//! [`ViewerFeed`] to the frame, which writes on the seat it holds rather than
//! on whichever one the owner holds when the element is written.
//!
//! Both writers are transcriptions of the pin's source, and since Q941's FIX 4
//! and FIX 6 they are checked against recordings of it. The rig's
//! `WriterHarness` (`tools/give-oracle/Program.cs`) drives a real `LLClientView`
//! over the scene's own event queue for the three cases that walk 661's
//! fallback — the link's, the copy's and the create's — so 13585 and 13699
//! really enqueue and the recording keeps what they wrote as `placementBodies`,
//! the four varying fields tokenised and everything else literal. The link's and
//! the copy's are replayed against them in `ferroan-region`'s
//! `inventory_ops_drive.rs`, which rebuilds both elements off the same notice
//! with the arguments `Scene::write_placement` passes and compares them field
//! for field; the create's recording waits on Q911's create road, which is
//! unmerged. An empty description spelled the other way, a swapped order, a nil
//! seat or a field the pin's writer does not carry reddens that comparison. The
//! one form no Ferroan writer had produced before the recording is the empty
//! `FolderData` array at 13637, written here the way the pin's own
//! `OpenSim.Framework` encoder writes an empty array (`LLSDxmlEncode.cs`
//! 419-424, `<key>NAME</key><array />`), the sibling of
//! `LLSDxmlEncode2.AddEmptyArray` the pin's 13637 calls — and which the
//! recording now carries literally.

use std::sync::Arc;

use uuid::Uuid;

use crate::create_update::CreateUpdateItem;
use crate::inventory_transfer::{
    binary_element, boolean_element, escaped, integer_element, uuid_element,
};
use crate::terse::ViewerFeed;

/// `PermissionMask.All` (`Util.cs` 86), whose own value is `0x8e000`:
/// `Transfer` (1 << 13, `0x02000`) | `Modify` (1 << 14, `0x04000`) | `Copy`
/// (1 << 15, `0x08000`) | `Move` (1 << 19, `0x80000`).
///
/// 84-85's comment is the reason this is not `AllAndExport` (`0x9e000`, 87):
/// "All does not contain Export, which is special and must be explicitly
/// given". So the mask names four bits and skips `Export` (1 << 16) and
/// `Damage` (1 << 20), and 88's `AllEffective` is the same `0x9e000` as
/// `AllAndExport` and not this.
///
/// The third mask set the placement bulk update's CRC is built over
/// (`LLClientView.cs` 13685-13692, which passes `(uint)PermissionMask.All` at
/// all four permission arguments). It is neither of the two
/// [`create_update`](crate::create_update) already carries: the create reply's
/// `0x7fff_ffff` (2869) and the give's `0x07ff_ffff`
/// (`EventQueueGetHandlers.cs` 468). `inventory_crc` takes one mask for all
/// four arguments, so this is the whole of what the third set needs.
pub const PLACEMENT_CRC_MASK: u32 = 0x0008_e000;

/// `Scene.ChangePlacement`'s 683-685 alert text: the folder the item landed
/// in, and the parent's name behind " under " when the parent read answered.
///
/// The "/" `SendAgentAlertMessage` (3237-3238) prepends to a non-modal message
/// that is not one of the four special formats is **not** written here. It is
/// the packet encoder's rule, and
/// [`agent_alert`](ferroan_client::entity_feed::agent_alert) carries it for
/// every alert this frame raises, `CREATE_FAILED_ALERT` included.
///
/// `f.Name` and `parent.Name` are the folders' own names as the service holds
/// them. Neither is cut: 683-685 builds a `string` and 3239 hands it to
/// `Util.StringToBytes256`, which cuts the *packet field* to 255 bytes
/// (`Util.cs` 2851-2868, probed in `ferroan-client`'s `entity_feed.rs`), so a
/// long folder name loses its tail on the wire and nowhere else.
pub fn placement_alert(folder: &str, parent: Option<&str>) -> String {
    match parent {
        Some(parent) => format!("The item was placed in folder {folder} under {parent}"),
        None => format!("The item was placed in folder {folder}"),
    }
}

/// The pin's **string** encoder overload (`LLSDxmlEncode.cs` 671-684): an empty
/// text writes `<key>NAME</key><string />` and any other text its escaped form
/// between closed tags. 13683 and 13688-13689 hand `item.Name` and
/// `item.Description` over as plain strings, so this is the overload they
/// reach — not the osUTF8 one the give's element writes with
/// (`EventQueueGetHandlers.cs` 466-516), which has no empty form and records
/// `<string></string>` instead. The escaping is the same five entities in both
/// overloads ([`escaped`](crate::inventory_transfer::escaped)).
fn text_element(name: &str, text: &str) -> String {
    if text.is_empty() {
        format!("<key>{name}</key><string />")
    } else {
        format!("<key>{name}</key><string>{}</string>", escaped(text))
    }
}

/// The item and the two folder names `ChangePlacement` tells the viewer about.
///
/// One value rather than three arguments because the three messages are one
/// method's and travel together: the frame seats them in the pin's order
/// (681, 682, 686) from one delivery that holds one job's place, as Q912 FIX 5
/// requires.
///
/// The item is the one `CreateUpdateItem` already carries — the same fields
/// 13662-13693 reads off `item`, in the same order the pin writes them, under
/// the two names that differ (`CreatorIdAsUuid` is `creator_id`, and
/// `CurrentPermissions` is the wire `OwnerMask`). The create reply's own packet
/// is built from this same value at 1777, so one item cannot be told to the
/// viewer two different ways by one add.
#[derive(Clone, Debug)]
pub struct PlacementNotice {
    /// The added item as the service holds it after the add, which is the
    /// folder the fallback put it in and not the one the packet named.
    pub item: CreateUpdateItem,
    /// `f.Name` (683), the folder the fallback resolved.
    pub folder: String,
    /// `parent.Name` (684-685), when 680's read answered a folder.
    pub parent: Option<String>,
    /// 679's `sp.ControllingClient` as the seat that held the item owner
    /// **before** 680's read ran: `TerrainFrame::placement_seat` answers it off
    /// `Scene::viewers` and the notice carries the `Arc` until the frame writes
    /// 681, 682 and 686 on it. A reconnection during the read replaces the
    /// frame's entry but not this value, which is why the session 13574 writes
    /// is the seat's and not the replacement's (Q941 FIX 3).
    pub seat: Arc<ViewerFeed>,
}

impl PlacementNotice {
    /// 683-685's text, for the alert at 686.
    pub fn alert(&self) -> String {
        placement_alert(&self.folder, self.parent.as_deref())
    }

    /// `LLClientView.SendRemoveInventoryItems` (13561-13586) over the one item
    /// 681 names, as a `RemoveInventoryItem` event on `agent`'s queue.
    ///
    /// `session` is `LLClientView.SessionId` (404), written at 13574, and the
    /// caller passes it off [`PlacementNotice::seat`]: the feed 679's
    /// `ControllingClient` belongs to, resolved **before** 680's read — 676-679
    /// run before 680 in `ChangePlacement` — and carried here on the notice.
    /// The feed stamps the session of the circuit that opened the seat
    /// (`circuit_dispatch.rs`'s attach site), so a viewer that reconnects while
    /// the read is in flight leaves this element on the seat's session, which
    /// is the one the pin's saved client holds (Q941 FIX 3).
    ///
    /// 681 passes a one-element array, so the loop at 13578-13583 runs once and
    /// this writes one map. The element is `AgentData` — an array holding one
    /// map, `AddArrayAndMap` at 13571 — and `InventoryData`, a plain array of
    /// maps (13576 and 13579-13582).
    ///
    /// The pin's 13563-13568 returns before writing when the scene has no
    /// `IEventQueue`, logging "[LLCLIENT]: Null event queue". Ferroan has no
    /// module registry to ask: the region installs the sink at startup
    /// (`crates/ferroan-region/src/startup.rs`), and a frame with no sink
    /// reports the drop through `Scene::emit_event`'s own warning instead,
    /// which names the element's length and the agent and says what was lost.
    pub fn remove_element(&self, agent: Uuid, session: Uuid) -> String {
        let mut element = String::new();
        element.push_str("<map><key>message</key><string>RemoveInventoryItem</string>");
        element.push_str("<key>body</key><map>");
        element.push_str("<key>AgentData</key><array><map>");
        element.push_str(&uuid_element("AgentID", agent));
        element.push_str(&uuid_element("SessionID", session));
        element.push_str("</map></array>");
        element.push_str("<key>InventoryData</key><array>");
        element.push_str("<map>");
        element.push_str(&uuid_element("ItemID", self.item.item_id));
        element.push_str("</map>");
        element.push_str("</array>");
        element.push_str("</map></map>");
        element
    }

    /// `LLClientView.SendBulkUpdateInventory(InventoryFolderBase[],
    /// InventoryItemBase[])` (13618-13700) over the one item 682 names and the
    /// **empty** folder array 682 passes, as a `BulkUpdateInventory` element on
    /// `agent`'s queue.
    ///
    /// This is not the element `EventQueueGetHandlers.cs` 466-516 writes and
    /// [`bulk_update_element`](crate::inventory_transfer::bulk_update_element)
    /// carries. The two share a name and an envelope and differ in three ways
    /// that are all on the wire: the field order (13662-13693 writes
    /// `ItemID`, `CallbackID`, `FolderID`, `CreatorID`, `OwnerID`, `GroupID`,
    /// the five masks, `GroupOwned`, `AssetID`, `Type`, `InvType`, `Flags`,
    /// `SaleType`, `SalePrice`, `Name`, `Description`, `CreationDate`, `CRC`,
    /// where 477-512 sorts differently and appends a literal folder block),
    /// the `Flags` (13679 is
    /// [`for_viewer`](crate::script_compile_target::for_viewer), 503 is
    /// `& 0x2000ff`) and the CRC's mask
    /// ([`PLACEMENT_CRC_MASK`](crate::placement::PLACEMENT_CRC_MASK) where the
    /// give's is `0x07ff_ffff`). `FolderData` is 13637's empty array and not
    /// 477's literal.
    ///
    /// The two text fields are **not** cut here. 13688-13689 hand `item.Name`
    /// and `item.Description` to the encoder as they are; the `new osUTF8(text,
    /// 255)` holders that cut the give's element are 478-479's and have no
    /// counterpart in this method. Both are plain strings, so they go through
    /// the string overload at `LLSDxmlEncode.cs` 671-684
    /// ([`text_element`](crate::placement::text_element)) — escaped, and an
    /// empty one written `<string />` as the recording of
    /// `link-the-first-add-is-refused` holds — and not through the osUTF8
    /// overload the give's element uses, which has no empty form.
    ///
    /// `transaction` is 13632's `UUID.Random()`, drawn per element and not
    /// carried by the item; the frame draws one when it seats the delivery, as
    /// the `Bulk` arm does.
    pub fn bulk_element(&self, agent: Uuid, transaction: Uuid) -> String {
        let item = &self.item;
        let crc = crate::create_update::inventory_crc(
            item.inv_type,
            item.asset_type,
            item.asset_id,
            item.group_id,
            item.owner_id,
            item.creator_id,
            item.item_id,
            item.folder,
            PLACEMENT_CRC_MASK,
        );
        let mut element = String::new();
        element.push_str("<map><key>message</key><string>BulkUpdateInventory</string>");
        element.push_str("<key>body</key><map>");
        element.push_str("<key>AgentData</key><array><map>");
        element.push_str(&uuid_element("AgentID", agent));
        element.push_str(&uuid_element("TransactionID", transaction));
        element.push_str("</map></array>");
        // 13635-13638: `folders.Length == 0`, so the empty-array form and not
        // the loop's four-field map.
        element.push_str("<key>FolderData</key><array />");
        element.push_str("<key>ItemData</key><array>");
        element.push_str("<map>");
        element.push_str(&uuid_element("ItemID", item.item_id));
        element.push_str(&binary_element("CallbackID", 0));
        element.push_str(&uuid_element("FolderID", item.folder));
        element.push_str(&uuid_element("CreatorID", item.creator_id));
        element.push_str(&uuid_element("OwnerID", item.owner_id));
        element.push_str(&uuid_element("GroupID", item.group_id));
        element.push_str(&binary_element("BaseMask", item.base_mask));
        element.push_str(&binary_element("OwnerMask", item.owner_mask));
        element.push_str(&binary_element("GroupMask", item.group_mask));
        element.push_str(&binary_element("EveryoneMask", item.everyone_mask));
        element.push_str(&binary_element("NextOwnerMask", item.next_owner_mask));
        element.push_str(&boolean_element("GroupOwned", item.group_owned));
        element.push_str(&uuid_element("AssetID", item.asset_id));
        element.push_str(&integer_element("Type", i64::from(item.asset_type)));
        element.push_str(&integer_element("InvType", i64::from(item.inv_type)));
        element.push_str(&binary_element(
            "Flags",
            crate::script_compile_target::for_viewer(item.flags),
        ));
        element.push_str(&integer_element("SaleType", i64::from(item.sale_type)));
        element.push_str(&integer_element("SalePrice", i64::from(item.sale_price)));
        element.push_str(&text_element("Name", &item.name));
        element.push_str(&text_element("Description", &item.description));
        element.push_str(&integer_element(
            "CreationDate",
            i64::from(item.creation_date),
        ));
        element.push_str(&binary_element("CRC", crc));
        element.push_str("</map>");
        element.push_str("</array>");
        element.push_str("</map></map>");
        element
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The item's flags for the two tests that read them: an engine bit at
    /// `0x0100_0000`, which [`for_viewer`] and the wire mask both clear; bit
    /// 21, which both keep; and bits 8 and 16, which [`for_viewer`] keeps and
    /// the wire mask's `& 0x2000ff` drops. That last pair is the point — an
    /// engine bit or bit 21 alone leaves the two masks answering the same
    /// number, so neither separates them.
    const ITEM_FLAGS: u32 = 0x0121_0101;

    /// One item, the fields the two elements differ over set to values that
    /// tell the three differences apart: the flags carry an engine bit
    /// (`0x0100_0000`, which both masks clear), bit 21 (which both keep) and
    /// bits 8 and 16 (`0x0000_0100 | 0x0001_0000`, which [`for_viewer`] keeps
    /// and the wire mask's `& 0x2000ff` drops — the pair that tells the two
    /// masks apart, since neither mask alone separates on an engine bit or on
    /// bit 21); and the
    /// masks are the pin's own `PermissionMask` values, `AllAndExport`
    /// (`0x9e000`) at four of the five and `All` (`0x8e000`) at the fifth, so
    /// the CRC's four mask terms move.
    fn notice() -> PlacementNotice {
        PlacementNotice {
            item: CreateUpdateItem {
                item_id: Uuid::from_u128(0x1111),
                asset_id: Uuid::from_u128(0x2222),
                folder: Uuid::from_u128(0x3333),
                creator_id: Uuid::from_u128(0x4444),
                owner_id: Uuid::from_u128(0x5555),
                group_id: Uuid::nil(),
                group_owned: false,
                base_mask: 647_168,
                owner_mask: 647_168,
                group_mask: 647_168,
                everyone_mask: 581_632,
                next_owner_mask: 647_168,
                asset_type: 24,
                inv_type: 6,
                flags: ITEM_FLAGS,
                sale_type: 0,
                sale_price: 0,
                name: "Jacket".to_owned(),
                description: String::new(),
                creation_date: 1_600_000_000,
            },
            folder: "root".to_owned(),
            parent: Some("the root's parent".to_owned()),
            // Inert for these two elements, which take the agent and the
            // session as arguments; the notice only carries the seat to the
            // frame, and the frame reads its session off it.
            seat: Arc::new(ViewerFeed::new(crate::terse::AvatarBoard::default())),
        }
    }

    /// 683-685's two roads, and the recorded alert text of
    /// `link-the-first-add-is-refused` (`fixtures/give/cases.json`), which the
    /// rig's `EditGetFolder` (`tools/give-oracle/Program.cs` 2404-2412) answers
    /// with the names this test uses.
    #[test]
    fn the_alert_names_both_folders_and_drops_the_clause_without_a_parent() {
        assert_eq!(
            notice().alert(),
            "The item was placed in folder root under the root's parent"
        );
        let mut without = notice();
        without.parent = None;
        assert_eq!(
            without.alert(),
            "The item was placed in folder root",
            "684-685 appends the clause only when 680's read answered a folder"
        );
    }

    /// 13571-13583's shape: `AgentData` an array holding one map of two ids,
    /// `InventoryData` a plain array of one-item maps. The session is 13574's
    /// `SessionId` and is written beside the agent id and not in place of it.
    #[test]
    fn the_removal_element_carries_the_agent_and_the_session() {
        let element = notice().remove_element(Uuid::from_u128(0x6666), Uuid::from_u128(0x7777));
        assert!(
            element.starts_with(
                "<map><key>message</key><string>RemoveInventoryItem</string><key>body</key><map>"
            ),
            "StartEvent (13570) and EndEventToBytes (13585) are two closed maps: {element}"
        );
        assert!(
            element.contains(
                "<key>AgentData</key><array><map><key>AgentID</key><uuid>00000000-0000-0000-0000-000000006666</uuid>"
            ),
            "13573's AgentID is the client's own agent — the argument, which \
             `deliver_placement` fills with the item owner because 676 reads the \
             owner's presence — and not a field of the item: {element}"
        );
        assert!(
            !element.contains("00000000-0000-0000-0000-000000005555")
                && !element.contains("00000000-0000-0000-0000-000000002222"),
            "and neither the item's owner nor its asset id stands in for it: {element}"
        );
        assert!(
            element
                .contains("<key>SessionID</key><uuid>00000000-0000-0000-0000-000000007777</uuid>"),
            "13574's SessionID is the client's own session, beside the agent id and \
             not in place of it: {element}"
        );
        assert!(
            element.ends_with(
                "<key>InventoryData</key><array><map><key>ItemID</key><uuid>\
                 00000000-0000-0000-0000-000000001111</uuid></map></array></map></map>"
            ),
            "13576-13583's InventoryData, and the envelope closed at 13585: {element}"
        );
    }

    /// 13635-13638's empty `FolderData` and 13662-13693's field order, which is
    /// the give element's order nowhere. The two `Flags` masks and the CRC's
    /// third mask set are the three differences from
    /// [`bulk_update_element`](crate::inventory_transfer::bulk_update_element)
    /// and each is asserted where it lands.
    #[test]
    fn the_placement_bulk_element_is_the_two_array_form_and_not_the_gives() {
        let element = notice().bulk_element(Uuid::from_u128(0x6666), Uuid::from_u128(0x8888));
        assert!(
            element.contains("<key>FolderData</key><array />"),
            "13637's AddEmptyArray, and not 477's literal folder block: {element}"
        );
        assert!(
            element.contains("<key>AgentID</key><uuid>00000000-0000-0000-0000-000000006666</uuid>"),
            "13631's AgentID is the same client's own agent 13573 writes: {element}"
        );
        assert!(
            element.contains(
                "<key>TransactionID</key><uuid>00000000-0000-0000-0000-000000008888</uuid>"
            ),
            "13632 draws the transaction per element, so the caller hands one in and \
             the item does not carry it: {element}"
        );
        let order: Vec<&str> = element
            .split("<key>")
            .skip(1)
            .map(|rest| rest.split_once("</").map_or("", |(key, _)| key))
            .filter(|key| !key.is_empty())
            .collect();
        assert_eq!(
            order.as_slice(),
            &[
                "message",
                "body",
                "AgentData",
                "AgentID",
                "TransactionID",
                "FolderData",
                "ItemData",
                "ItemID",
                "CallbackID",
                "FolderID",
                "CreatorID",
                "OwnerID",
                "GroupID",
                "BaseMask",
                "OwnerMask",
                "GroupMask",
                "EveryoneMask",
                "NextOwnerMask",
                "GroupOwned",
                "AssetID",
                "Type",
                "InvType",
                "Flags",
                "SaleType",
                "SalePrice",
                "Name",
                "Description",
                "CreationDate",
                "CRC",
            ][..],
            "13630-13694 writes the keys in this order and no other"
        );
        // 13679: `ForViewer`, and not the item's own word and not the wire
        // mask the create reply writes into the same field.
        assert!(
            element.contains("<key>Flags</key><binary>"),
            "13679's Flags is a uint and so four bytes in base64: {element}"
        );
        let flags = crate::script_compile_target::for_viewer(ITEM_FLAGS);
        assert_eq!(
            flags, 0x0021_0101,
            "the engine bit at 0x0100_0000 and the saved engine's 0x0e00_0000 are region-only (ScriptCompileTarget.cs 58, 75)"
        );
        assert_ne!(
            flags,
            ITEM_FLAGS & crate::create_update::WIRE_FLAGS_MASK,
            "the two masks answer differently over this item, or the assertion below proves nothing"
        );
        assert!(
            element.contains(&binary_element("Flags", flags)),
            "the element carries ForViewer's word and not the item's or the wire mask's: {element}"
        );
        assert!(
            !element.contains(&binary_element("Flags", ITEM_FLAGS))
                && !element.contains(&binary_element(
                    "Flags",
                    ITEM_FLAGS & crate::create_update::WIRE_FLAGS_MASK
                )),
            "neither of the two words the other elements write is in this one: {element}"
        );
        // 13685-13692: the CRC is over PermissionMask.All at all four
        // permission arguments, which is neither of the two masks the create
        // reply and the give element use.
        let crc = crate::create_update::inventory_crc(
            6,
            24,
            Uuid::from_u128(0x2222),
            Uuid::nil(),
            Uuid::from_u128(0x5555),
            Uuid::from_u128(0x4444),
            Uuid::from_u128(0x1111),
            Uuid::from_u128(0x3333),
            PLACEMENT_CRC_MASK,
        );
        assert!(
            element.contains(&binary_element("CRC", crc)),
            "the element carries the CRC over 0x0008_e000: {element}"
        );
        assert_ne!(
            crc,
            crate::create_update::inventory_crc(
                6,
                24,
                Uuid::from_u128(0x2222),
                Uuid::nil(),
                Uuid::from_u128(0x5555),
                Uuid::from_u128(0x4444),
                Uuid::from_u128(0x1111),
                Uuid::from_u128(0x3333),
                crate::create_update::BULK_FULL_MASK_PERMISSIONS,
            ),
            "and the third mask set is not the give's, or the assertion above proves nothing"
        );
    }

    /// 13688-13689's two text fields are written as the item holds them, with
    /// no `osUTF8(text, 255)` holder in front of them: a name past 255 bytes
    /// reaches this element whole and is cut only by `StringToBytes256` on the
    /// alert's own packet field. The give's element cuts at 478-479 and this
    /// one must not.
    #[test]
    fn the_bulk_element_does_not_cut_the_two_text_fields() {
        let mut long = notice();
        long.item.name = "n".repeat(300);
        long.item.description = "d".repeat(300);
        let element = long.bulk_element(Uuid::nil(), Uuid::nil());
        assert!(
            element.contains(&"n".repeat(300)),
            "13688 writes item.Name as it is"
        );
        assert!(
            element.contains(&"d".repeat(300)),
            "13689 writes item.Description as it is"
        );
    }

    /// The two text fields go through the pin's **string** encoder overload
    /// (`LLSDxmlEncode.cs` 671-684), which writes `<string />` for an empty
    /// text — not the osUTF8 overload's `<string></string>` that the give's
    /// element carries. 13683 and 13688-13689 pass `item.Name` and
    /// `item.Description` as plain strings, and the recording of
    /// `link-the-first-add-is-refused` holds `<key>Description</key><string />`.
    #[test]
    fn the_bulk_element_writes_an_empty_text_as_the_string_overload_does() {
        let element = notice().bulk_element(Uuid::nil(), Uuid::nil());
        assert!(
            element.contains("<key>Description</key><string />"),
            "671-684's empty form for the description the notice leaves empty: {element}"
        );
        assert!(
            element.contains("<key>Name</key><string>Jacket</string>"),
            "and the non-empty name keeps the closed form: {element}"
        );
        assert!(
            !element.contains("<string></string>"),
            "the give encoder's empty form belongs to the other overload and is \
             not written here: {element}"
        );
        let mut escaped_desc = notice();
        escaped_desc.item.description = "<d & 'e'>".to_owned();
        let element = escaped_desc.bulk_element(Uuid::nil(), Uuid::nil());
        assert!(
            element
                .contains("<key>Description</key><string>&lt;d &amp; &apos;e&apos;&gt;</string>"),
            "the non-empty text is escaped by the same rule 671-684's non-empty \
             branch applies: {element}"
        );
    }
}
