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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendBulkUpdateInventory 2843-2853,
//      SendBulkUpdateInventoryFolder 2692-2719,
//      SendBulkUpdateInventoryFolderRecursive 2726-2780,
//      GenerateBulkUpdateFolderDataBlock 2785-2797,
//      GenerateBulkUpdateItemDataBlock 2804-2841)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/
//     EventQueueGetHandlers.cs (SendBulkUpdateInventoryItem 466-516)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `UpdateClientWithLoadedNodes`' payloads (Q683, row P5.67a): the
//! bulk-update packets and events a loaded folder's walk and its items put
//! on the wire for a logged-in owner.
//!
//! The pin's folder path (`SendBulkUpdateInventoryFolder` and its
//! recursion) adds the folder's own block first, reads
//! `GetFolderContent(m_agentId, folder.ID)`, and while items remain sends
//! packets of five items each taken from the END of the list, resetting the
//! accumulated folder blocks after every items packet and re-adding this
//! folder's block when items follow. Subfolders recurse in list order, and
//! whatever blocks the recursion leaves unflushed go out as one final
//! packet with empty item data. Every packet of one folder's walk carries
//! the same agent and the same transaction; the pin draws
//! `UUID.Random()` per node when the caller passes none.
//!
//! The item path is not a packet at all: `SendBulkUpdateInventoryItem`
//! hands the item to the event queue, whose module builds one LLSD XML
//! event — the `0x7ffffff`-masked CRC and the `osUTF8` 255-byte name cut
//! included. The event writer below reproduces the recorded bytes; the
//! packet encoder is the template-generated one the circuit already proves
//! against the captured `BulkUpdateInventory` datagram.
//!
//! Two bounds are Ferroan's, where the pin has none: the fetched-body
//! ceiling lives in [`super::source`], and the text fields the packets cut
//! report `object.bulk-update-text` the way the create-update packet's
//! report their own — same 255-byte `StringToBytes256` cut, its own id.

use ferroan_protocol::msgs;
use uuid::Uuid;

use crate::create_update::{CreateUpdateItem, inventory_crc, text_field_with};

/// The pin's `MAX_ITEMS_PER_PACKET` (LLClientView.cs 2734).
const MAX_ITEMS_PER_PACKET: usize = 5;

/// The event path's `FULL_MASK_PERMISSIONS` (`EventQueueGetHandlers.cs`
/// 468): `0x7ffffff`, seven digits — one digit short of the create-update
/// packet's `0x7fffffff`, and a different constant again from the packet
/// path's `(uint)PermissionMask.All`. The three masks are the pin's own;
/// the fixture's CRC bytes separate all three.
const EVENT_MASK_PERMISSIONS: u32 = 0x07ff_ffff;

/// `(uint)PermissionMask.All` — `Util.cs` 54–88's folded permission bits
/// without Export, `0x8e000`. The bulk-update packet's CRC carries it in
/// the four permission slots (`LLClientView.cs` 2834–2838); the
/// create-update packet's `0x7fffffff` is a different constant at a
/// different site.
const PACKET_MASK_PERMISSIONS: u32 = 0x0008_e000;

/// One item's fields, as both bulk-update paths read them off the
/// `InventoryItemBase`: [`CreateUpdateItem`] already carries exactly the
/// set `GenerateBulkUpdateItemDataBlock` and `SendBulkUpdateInventoryItem`
/// consume, down to the `(sbyte)` casts and the pre-mask flags.
pub type PushItem = CreateUpdateItem;

/// One folder the walk carries: the fields
/// `GenerateBulkUpdateFolderDataBlock` reads off the `InventoryFolderBase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushFolder {
    pub id: Uuid,
    pub parent: Uuid,
    /// `(sbyte)folder.Type`.
    pub type_: i8,
    pub name: String,
}

/// `InventoryCollection` for one folder: `GetFolderContent`'s items and
/// subfolders, in the storage order the walk takes them from. The walk
/// mutates the item list as it sends, so the read hands its items over.
#[derive(Clone, Debug, Default)]
pub struct FolderContents {
    pub items: Vec<PushItem>,
    pub folders: Vec<PushFolder>,
}

/// `IInventoryService.GetFolderContent(m_agentId, folder.ID)` — the walk's
/// only inventory read.
pub trait IarFolderContents {
    fn folder_content(&mut self, agent: Uuid, folder: Uuid) -> FolderContents;
}

/// `SendBulkUpdateInventoryFolder` (2692–2719) for one loaded folder: the
/// packets its walk sends, in the pin's order — the walk first, then
/// whatever blocks it left unflushed as one final packet with empty item
/// data. `transaction` is the one every packet carries; the pin draws
/// `UUID.Random()` per node when the console command passes none.
pub fn folder_packets(
    agent: Uuid,
    root: &PushFolder,
    contents: &mut impl IarFolderContents,
    transaction: Uuid,
) -> Vec<msgs::BulkUpdateInventory> {
    let mut packets = Vec::new();
    let mut blocks: Vec<msgs::bulk_update_inventory::FolderData> = Vec::new();
    walk(
        agent,
        transaction,
        root,
        contents,
        &mut blocks,
        &mut packets,
    );
    if !blocks.is_empty() {
        // The pin's comment: empty folders at the end of the list leave
        // blocks unsent until here.
        packets.push(packet(agent, transaction, blocks, Vec::new()));
    }
    packets
}

/// `SendBulkUpdateInventoryFolderRecursive` (2726–2780)'s visit order and
/// block rules, on an explicit stack. The pin recurses natively; the folder
/// chain it walks can be as deep as `iar.load-folders` allows — 65,536
/// folders — and a recursion that deep overflows the drive's task stack, so
/// the port visits the same folders in the same order — depth-first,
/// subfolders in storage order, items taken from the END — without the
/// native depth. A collection that names a folder already read ends the
/// walk where the cycle closes: the drive's collections are read once
/// (`WalkTree`'s remove-on-read), and the repeat read finds none, where the
/// pin's recursion stack-overflows.
fn walk(
    agent: Uuid,
    transaction: Uuid,
    root: &PushFolder,
    contents: &mut impl IarFolderContents,
    blocks: &mut Vec<msgs::bulk_update_inventory::FolderData>,
    packets: &mut Vec<msgs::BulkUpdateInventory>,
) {
    let mut stack = vec![root.clone()];
    while let Some(folder) = stack.pop() {
        blocks.push(folder_block(&folder));

        let got = contents.folder_content(agent, folder.id);
        let mut items = got.items;

        while !items.is_empty() {
            let send = items.len().min(MAX_ITEMS_PER_PACKET);
            // The pin removes from the end of the list, so the first block of
            // the packet is the last item.
            let taken: Vec<_> = items.iter().rev().take(send).map(item_block).collect();
            packets.push(packet(agent, transaction, std::mem::take(blocks), taken));
            items.truncate(items.len() - send);
            // The next items packet, if any, carries just this folder.
            if !items.is_empty() {
                blocks.push(folder_block(&folder));
            }
        }

        // Depth-first in the pin's order: the reversed push leaves the first
        // subfolder on top, and its whole subtree is visited before the next.
        for subfolder in got.folders.into_iter().rev() {
            stack.push(subfolder);
        }
    }
}

fn packet(
    agent: Uuid,
    transaction: Uuid,
    folders: Vec<msgs::bulk_update_inventory::FolderData>,
    items: Vec<msgs::bulk_update_inventory::ItemData>,
) -> msgs::BulkUpdateInventory {
    msgs::BulkUpdateInventory {
        agent_data: msgs::bulk_update_inventory::AgentData {
            agent_id: agent,
            transaction_id: transaction,
        },
        folder_data: folders,
        item_data: items,
        // The pin writes every block of every packet, the final flush's
        // empty `ItemData` array included; whether the recorded bytes show
        // its zero count or an omitted block, the replay test pins it.
        omitted_trailing_blocks: 0,
    }
}

/// `GenerateBulkUpdateFolderDataBlock` (2785–2797).
fn folder_block(folder: &PushFolder) -> msgs::bulk_update_inventory::FolderData {
    msgs::bulk_update_inventory::FolderData {
        folder_id: folder.id,
        parent_id: folder.parent,
        type_: folder.type_,
        name: bulk_text(&folder.name),
    }
}

/// `GenerateBulkUpdateItemDataBlock` (2804–2841). The packet's CRC call
/// passes `(uint)PermissionMask.All` — `0x8e000`, not the create-update
/// site's `0x7fffffff` — four times; the event's own mask differs again
/// and lives in [`item_event`].
fn item_block(item: &PushItem) -> msgs::bulk_update_inventory::ItemData {
    msgs::bulk_update_inventory::ItemData {
        item_id: item.item_id,
        // The pin's block leaves `CallbackID` at its default.
        callback_id: 0,
        folder_id: item.folder,
        creator_id: item.creator_id,
        owner_id: item.owner_id,
        group_id: item.group_id,
        base_mask: item.base_mask,
        owner_mask: item.owner_mask,
        group_mask: item.group_mask,
        everyone_mask: item.everyone_mask,
        next_owner_mask: item.next_owner_mask,
        group_owned: item.group_owned,
        asset_id: item.asset_id,
        type_: item.asset_type,
        inv_type: item.inv_type,
        flags: item.flags & crate::create_update::WIRE_FLAGS_MASK,
        sale_type: item.sale_type,
        sale_price: item.sale_price,
        name: bulk_text(&item.name),
        description: bulk_text(&item.description),
        creation_date: item.creation_date,
        crc: inventory_crc(
            item.inv_type,
            item.asset_type,
            item.asset_id,
            item.group_id,
            item.owner_id,
            item.creator_id,
            item.item_id,
            item.folder,
            PACKET_MASK_PERMISSIONS,
        ),
    }
}

/// `Util.StringToBytes256` for the bulk-update packet: the same conversion
/// the create-update packet's text fields make, reported under this
/// packet's own limit id.
fn bulk_text(text: &str) -> Vec<u8> {
    text_field_with(
        text,
        ferroan_diag::OBJECT_BULK_UPDATE_TEXT,
        "iar-bulk-update",
    )
}

/// The pin's zero `FolderData` block, verbatim: the `AddRawElem` literal at
/// `EventQueueGetHandlers.cs` 477. The odd spacing — `</uuid >`, `<key >`,
/// `</map >` — is in the source string, and the recording carries it, so
/// the writer emits the constant byte for byte instead of encoding the
/// fields it names.
const FOLDER_DATA_RAW: &str = concat!(
    "<key>FolderData</key><array><map><key>FolderID</key>",
    "<uuid>00000000-0000-0000-0000-000000000000</uuid><key>Name</key>",
    "<string></string><key>ParentID</key>",
    "<uuid>00000000-0000-0000-0000-000000000000</uuid >",
    "<key>Type</key >",
    "<integer>-1</integer></map ></array>"
);

/// `SendBulkUpdateInventoryItem` (`EventQueueGetHandlers.cs` 466–516) for
/// one loaded item: the LLSD XML event the caps module enqueues for the
/// owner's event queue, in the recorded bytes' shape. `transaction` is what
/// the pin passes as `transationID`; with none the pin draws
/// `UUID.Random()` per item (474), so the drive draws one per node too.
///
/// The element shapes are the compiled `LLSDxmlEncode2`'s, recorded by the
/// fixture rather than read from source — the package is not in the pin
/// tree: a uuid or an integer that is zero and a string that is empty write
/// a self-closing tag (`<uuid />`, `<integer />`, `<string />`), a `uint`
/// writes four big-endian bytes base64'd into `<binary>` even at zero
/// (`<binary>AAAAAA==</binary>`), and a bool writes `<boolean>0</boolean>`
/// or `<boolean>1</boolean>`. Text cuts through `new osUTF8(text, 255)`
/// (478–479): the longest prefix of at most 255 UTF-8 bytes ending on a
/// character boundary, with no NUL — a different rule from the packet's
/// 254-byte `StringToBytes256` cut plus terminator.
pub fn item_event(agent: Uuid, item: &PushItem, transaction: Uuid) -> Vec<u8> {
    let mut out = String::with_capacity(1024);
    // StartEvent (48–56): AddMap, the message element, AddMap("body").
    out.push_str("<map><key>message</key><string>BulkUpdateInventory</string><key>body</key><map>");
    // The AgentData array (471–475).
    out.push_str("<key>AgentData</key><array><map>");
    uuid_elem(&mut out, "AgentID", agent);
    uuid_elem(&mut out, "TransactionID", transaction);
    out.push_str("</map></array>");
    // The zero FolderData block, verbatim (477).
    out.push_str(FOLDER_DATA_RAW);
    // The ItemData array (481–514), the 22 elements in the source's order.
    out.push_str("<key>ItemData</key><array><map>");
    uuid_elem(&mut out, "ItemID", item.item_id);
    uuid_elem(&mut out, "AssetID", item.asset_id);
    uuid_elem(&mut out, "CreatorID", item.creator_id);
    binary_elem(&mut out, "BaseMask", item.base_mask);
    integer_elem(&mut out, "CreationDate", i64::from(item.creation_date));
    string_elem(&mut out, "Description", osutf8_cut(&item.description));
    binary_elem(&mut out, "EveryoneMask", item.everyone_mask);
    uuid_elem(&mut out, "FolderID", item.folder);
    integer_elem(&mut out, "InvType", i64::from(item.inv_type));
    string_elem(&mut out, "Name", osutf8_cut(&item.name));
    binary_elem(&mut out, "NextOwnerMask", item.next_owner_mask);
    uuid_elem(&mut out, "GroupID", item.group_id);
    binary_elem(&mut out, "GroupMask", item.group_mask);
    boolean_elem(&mut out, "GroupOwned", item.group_owned);
    uuid_elem(&mut out, "OwnerID", item.owner_id);
    binary_elem(&mut out, "OwnerMask", item.owner_mask);
    integer_elem(&mut out, "SalePrice", i64::from(item.sale_price));
    integer_elem(&mut out, "SaleType", i64::from(item.sale_type));
    integer_elem(&mut out, "Type", i64::from(item.asset_type));
    binary_elem(&mut out, "CallbackID", 0);
    binary_elem(
        &mut out,
        "Flags",
        item.flags & crate::create_update::WIRE_FLAGS_MASK,
    );
    // The event's CRC call (505–513): the packet's 16 arguments with the
    // event's own seven-digit mask in the four permission slots.
    binary_elem(
        &mut out,
        "CRC",
        inventory_crc(
            item.inv_type,
            item.asset_type,
            item.asset_id,
            item.group_id,
            item.owner_id,
            item.creator_id,
            item.item_id,
            item.folder,
            EVENT_MASK_PERMISSIONS,
        ),
    );
    out.push_str("</map></array>");
    // EndEventToBytes (68–73): the two AddEndMap calls close body and event.
    out.push_str("</map></map>");
    out.into_bytes()
}

/// `new osUTF8(text, 255)` (478–479): the longest prefix of at most 255
/// UTF-8 bytes that ends on a character boundary. The recorded 300-byte
/// name keeps 255 bytes and the 254-`a`-plus-`é` name keeps 254, so the
/// cut counts bytes and drops a character that does not fit whole; no NUL
/// is appended, unlike `StringToBytes256`.
fn osutf8_cut(text: &str) -> &str {
    let mut end = text.len().min(255);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `LLSDxmlEncode2.AddElem(string, UUID, osUTF8)`: the uuid element, a
/// self-closing tag at `UUID.Zero` (the recorded zero `GroupID` writes
/// `<uuid />`).
fn uuid_elem(out: &mut String, key: &str, value: Uuid) {
    out.push_str("<key>");
    out.push_str(key);
    if value.is_nil() {
        out.push_str("</key><uuid />");
    } else {
        out.push_str("</key><uuid>");
        // `Uuid`'s Display is the pin's lowercase 8-4-4-4-12 form.
        out.push_str(&value.to_string());
        out.push_str("</uuid>");
    }
}

/// `LLSDxmlEncode2.AddElem(string, uint, osUTF8)`: four big-endian bytes
/// base64'd. Zero still writes the element (the recorded zero masks and
/// `CallbackID` write `<binary>AAAAAA==</binary>`, never a self-closing
/// tag).
fn binary_elem(out: &mut String, key: &str, value: u32) {
    use base64::Engine as _;
    out.push_str("<key>");
    out.push_str(key);
    out.push_str("</key><binary>");
    out.push_str(&base64::engine::general_purpose::STANDARD.encode(value.to_be_bytes()));
    out.push_str("</binary>");
}

/// `LLSDxmlEncode2.AddElem(string, int/sbyte, osUTF8)`: the signed integer
/// element, self-closing at zero (the recorded zero `SalePrice`,
/// `SaleType` and epoch `CreationDate` all write `<integer />`). The
/// negative sbyte cast records as `<integer>-56</integer>`.
fn integer_elem(out: &mut String, key: &str, value: i64) {
    out.push_str("<key>");
    out.push_str(key);
    out.push_str("</key>");
    if value == 0 {
        out.push_str("<integer />");
    } else {
        out.push_str("<integer>");
        out.push_str(&value.to_string());
        out.push_str("</integer>");
    }
}

/// `LLSDxmlEncode2.AddElem(string, osUTF8, osUTF8)`: the text element,
/// self-closing when empty (the recorded empty Name and Description write
/// `<string />`), with the five XML entities escaped — `&`, `<`, `>`, `"`
/// and `'` — and every other byte passed through as UTF-8.
fn string_elem(out: &mut String, key: &str, text: &str) {
    out.push_str("<key>");
    out.push_str(key);
    out.push_str("</key>");
    if text.is_empty() {
        out.push_str("<string />");
        return;
    }
    out.push_str("<string>");
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out.push_str("</string>");
}

/// `LLSDxmlEncode2.AddElem(string, bool, osUTF8)`: the recorded
/// `GroupOwned` writes `<boolean>0</boolean>` and `<boolean>1</boolean>`.
fn boolean_elem(out: &mut String, key: &str, value: bool) {
    out.push_str("<key>");
    out.push_str(key);
    out.push_str("</key><boolean>");
    out.push_str(if value { "1" } else { "0" });
    out.push_str("</boolean>");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The walk over a hand-built tree: seven items under the root send a
    /// five-item packet and a two-item packet, both carrying the root
    /// block, items taken from the end of the list; the empty subfolder
    /// after them leaves its block for the final flush packet, which
    /// carries no items.
    #[test]
    fn the_walk_sends_five_from_the_end_and_flushes_what_is_left() {
        let root = PushFolder {
            id: Uuid::from_u128(1),
            parent: Uuid::nil(),
            type_: -1,
            name: "Root".to_owned(),
        };
        let empty = PushFolder {
            id: Uuid::from_u128(2),
            parent: Uuid::from_u128(1),
            type_: -1,
            name: "Empty".to_owned(),
        };
        struct Tree {
            empty: PushFolder,
        }
        impl IarFolderContents for Tree {
            fn folder_content(&mut self, _agent: Uuid, folder: Uuid) -> FolderContents {
                if folder == Uuid::from_u128(1) {
                    FolderContents {
                        items: (0..7u128)
                            .map(|n| PushItem {
                                item_id: Uuid::from_u128(100 + n),
                                ..item_template()
                            })
                            .collect(),
                        folders: vec![self.empty.clone()],
                    }
                } else {
                    FolderContents::default()
                }
            }
        }
        let agent = Uuid::from_u128(9);
        let transaction = Uuid::from_u128(77);
        let packets = folder_packets(
            agent,
            &root,
            &mut Tree {
                empty: empty.clone(),
            },
            transaction,
        );
        assert_eq!(packets.len(), 3, "two items packets and the flush");
        assert_eq!(
            packets[0]
                .item_data
                .iter()
                .map(|block| block.item_id)
                .collect::<Vec<_>>(),
            vec![
                Uuid::from_u128(106),
                Uuid::from_u128(105),
                Uuid::from_u128(104),
                Uuid::from_u128(103),
                Uuid::from_u128(102),
            ],
            "the first packet takes five from the end"
        );
        assert_eq!(
            packets[1]
                .item_data
                .iter()
                .map(|block| block.item_id)
                .collect::<Vec<_>>(),
            vec![Uuid::from_u128(101), Uuid::from_u128(100)],
            "the second packet carries the rest"
        );
        for packet in &packets {
            assert_eq!(packet.agent_data.agent_id, agent);
            assert_eq!(packet.agent_data.transaction_id, transaction);
        }
        assert_eq!(packets[0].folder_data.len(), 1);
        assert_eq!(packets[0].folder_data[0].folder_id, root.id);
        assert_eq!(packets[1].folder_data.len(), 1);
        assert_eq!(packets[1].folder_data[0].folder_id, root.id);
        assert!(packets[2].item_data.is_empty(), "the flush carries none");
        assert_eq!(
            packets[2]
                .folder_data
                .iter()
                .map(|b| b.folder_id)
                .collect::<Vec<_>>(),
            vec![empty.id],
            "the empty folder's block waits for the flush"
        );
    }

    /// The pin recurses natively; a chain as deep as `iar.load-folders`
    /// allows — 65,536 folders — would overflow the drive's task stack
    /// there. The explicit stack walks the same tree: depth-first, no items
    /// anywhere to take, so one flush packet carries every level's block,
    /// deepest last.
    #[test]
    fn a_chain_as_deep_as_the_load_cap_walks_without_overflowing() {
        const DEPTH: u128 = 65_536;
        struct Chain;
        impl IarFolderContents for Chain {
            fn folder_content(&mut self, _agent: Uuid, folder: Uuid) -> FolderContents {
                let level = folder.as_u128();
                if level >= DEPTH {
                    return FolderContents::default();
                }
                FolderContents {
                    items: Vec::new(),
                    folders: vec![PushFolder {
                        id: Uuid::from_u128(level + 1),
                        parent: folder,
                        type_: -1,
                        name: "Level".to_owned(),
                    }],
                }
            }
        }
        let root = PushFolder {
            id: Uuid::from_u128(1),
            parent: Uuid::nil(),
            type_: -1,
            name: "Root".to_owned(),
        };
        let packets = folder_packets(Uuid::from_u128(9), &root, &mut Chain, Uuid::from_u128(77));
        assert_eq!(packets.len(), 1, "no items anywhere: one flush packet");
        assert_eq!(
            packets[0].folder_data.len(),
            DEPTH as usize,
            "every level's block waits for the flush"
        );
        assert_eq!(packets[0].folder_data[0].folder_id, root.id);
        assert_eq!(
            packets[0].folder_data[DEPTH as usize - 1].folder_id,
            Uuid::from_u128(DEPTH),
            "the deepest level's block is last"
        );
    }

    fn item_template() -> PushItem {
        PushItem {
            item_id: Uuid::nil(),
            asset_id: Uuid::nil(),
            folder: Uuid::nil(),
            creator_id: Uuid::nil(),
            owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            group_owned: false,
            base_mask: 0,
            owner_mask: 0,
            group_mask: 0,
            everyone_mask: 0,
            next_owner_mask: 0,
            asset_type: 1,
            inv_type: 1,
            flags: 0,
            sale_type: 0,
            sale_price: 0,
            name: String::new(),
            description: String::new(),
            creation_date: 0,
            // A bulk-update block carries no callback id; only the 267 a create
            // answers with does (Q911).
            callback_id: 0,
        }
    }
}
