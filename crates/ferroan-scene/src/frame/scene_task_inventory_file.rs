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
// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The texts are licenses/OpenSimulator-BSD-3-Clause.txt,
// licenses/OpenMetaverse-BSD-3-Clause.txt and licenses/MPL-2.0.txt.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (RequestInventoryFile 1521-1680, which the gate, the build pass and the
//      cache follow, and InventoryStringBuilder 1711-1771, which the text
//      builder follows)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (RequestTaskInventory 1882-1890, the null-part refusal and the hand-off
//      to the part's inventory and the region's XferManager)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (CanEditObjectInventory 512-524, the empty event loop the gate runs
//      through and answers true when nothing is subscribed)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditObjectByIDs 1333-1346 and CanEditObjectInventory 1390-1403, whose
//      bodies are the same and which ObjectAction::EditById already ports)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendTaskInventory 2964-2988 and its header 2964-2969, and
//      HandleRequestTaskInventory 10592-10596, the door)
//   Source/OpenSim.Framework/TaskInventoryItem.cs (the item's own fields)
//   Source/OpenSim.Framework/Util.cs (StringToBytes256 2880-2883)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   and, for the script bits the `flags` line and the runtime metadata line
//   carry,
//   Source/OpenSim.Framework/ScriptCompileTarget.cs
//     (SubtypeMask 42, Luau 24, LslOnLuauFlag 50, ForViewer 58, ViewerRuntime
//      69, RegionOnlyFlags 75, FromFlags 148-152 and ScriptEngineChoices.Mask
//      190)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   and, for the two name tables and the two byte helpers, which are not in that
//   tree but in the UtopiaSkye.OpenMetaverse.Types 1.2.9 package its
//   Directory.Build.props references,
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//     (AssetTypeToString, InventoryTypeToString, UIntToHexString, StringToBytes
//      and Int16ToBytes, read by running the package's own functions over every
//      code rather than out of a decompilation)
// The build pass, the text builder, the cache and the gate remain available
// under BSD-3-Clause. The script-flag decode remains available under MPL-2.0.
// Both form part of Ferroan's MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MPL-2.0 AND BSD-3-Clause

//! The task-inventory file's frame half (Q856, P5.103): the post
//! `TerrainFrame::request_task_inventory` pushes reaches this file's
//! `Scene::apply_request_task_inventory`, which runs
//! `SceneObjectPartInventory.RequestInventoryFile`
//! (`SceneObjectPartInventory.cs` 1521-1680) over one prim's stored task
//! inventory and answers it with the `ReplyTaskInventory` (290)
//! `SendTaskInventory` (`LLClientView.cs` 2971-2988) writes. `frame.rs`
//! carries the `mod` line, the push wrapper, `part_uuids_of_group` and the
//! two retains at the group-removal paths, `frame/inbound.rs` the post and
//! its arm, and this file the text builder, the two string tables, the part's
//! file cache and the permission gate, per the row's busy-file rule.
//!
//! ## The door
//!
//! The packet is the viewer's `RequestTaskInventory` (289). Its handler
//! (`LLClientView.cs` 10592-10596) casts the packet and invokes
//! `OnRequestTaskInventory` with the client and `InventoryData.LocalID`, and
//! reads nothing else; `Scene.cs` 3686 wires that event to
//! `Scene.RequestTaskInventory` (`Scene.Inventory.cs` 1882-1890), which takes
//! the part by local id, returns on a null part, and hands the part's inventory
//! and the region's `XferManager` to `RequestInventoryFile`. The frame's half
//! is that last call: the file, its registration with the Q735 download engine
//! and the one reply packet.
//!
//! **The permission check comes before any answer, and it changes the answer
//! rather than refusing it.** `RequestInventoryFile` asks
//! `Scene.Permissions.CanEditObjectInventory` (`PermissionsModule.cs`
//! 1390-1403) for the part's UUID and the client's agent id and keeps the result
//! in `includeAssets`: a viewer who may edit the object's inventory is told the
//! real `asset_id` of every item and a privileged mask of 1, a viewer who may
//! not is told `UUID.ZeroString` for each asset the item type does not already
//! expose and a mask of 0, and a viewer-god (`ScenePresence.IsViewerUIGod`) is
//! told every asset id and a mask of 3. The method turns no request down and so
//! nothing here does either: the reply goes out to whoever asked, and the two
//! figures the gate set are the ones the file is built from. Ferroan reaches
//! that gate
//! through [`ObjectAction::EditById`], the port of `CanEditObjectByIDs`
//! (`PermissionsModule.cs` 1333-1346), whose body is character for character the
//! body of `CanEditObjectInventory` — the same bypass return, the same
//! `GetSceneObjectGroup` null refusal and the same
//! `GetObjectPermissions(userID, sog, true) & Modify` — so the row adds no
//! permission code.
//!
//! ## The file
//!
//! The text is `InventoryStringBuilder` (`SceneObjectPartInventory.cs`
//! 1711-1771): an `inv_object` header naming the part and a nil parent, then one
//! `inv_item` block per task item, each with a `permissions` section of five
//! masks written as eight-digit hexadecimal, the owner and creator ids, an
//! `asset_id` the gate above decides, the asset and inventory type names, the
//! flags a viewer is told, an LSL item's runtime metadata line, a
//! `sale_info` section that always reads `not` and `0`, the name and description
//! each with a trailing `|`, and the creation date. `Utils.StringToBytes` at 1667
//! terminates the text with a zero byte, so the registered file is one byte longer
//! than the builder's string. The two name tables are `Utils.AssetTypeToString`
//! and `Utils.InventoryTypeToString`, which are not in the pin's source tree but
//! in the `UtopiaSkye.OpenMetaverse.Types` 1.2.9 package the pin's
//! `Directory.Build.props` references — libopenmetaverse
//! `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, BSD-3-Clause, the revision
//! [REFERENCES.md](../../../../docs/REFERENCES.md) lists for that package. Both
//! were read by running the package's own functions over every code rather than
//! by reading a table out of a decompilation, so the empty string an unnamed code
//! answers and the throw past the array's end are both witnessed; the
//! `inventory_cases` array in `fixtures/xfer/observations.json` checks the whole
//! text, both tables and the reply's bytes against the pin's own output.
//!
//! ## The cache
//!
//! The pin keeps five fields on the inventory object — `m_inventoryFileData`,
//! `m_inventoryFileName`, `m_inventoryFileNameBytes`, `m_inventoryFileNameSerial`
//! and `m_inventoryPrivileged` (44-48 and 62; the lock at 49 belongs to a frame
//! thread this crate has one of) — and a second request for an
//! unchanged prim answers from them instead of rebuilding. Ferroan keeps the
//! same five as one [`InventoryFileCache`] per part that has built a file, in
//! [`Scene::task_inventory_files`], keyed by the part's UUID. The serial itself
//! is `ObjectPart::inventory_serial`, which the load and every edit already
//! keep; the cache holds the pin's *shadow* of it, `m_inventoryFileNameSerial`,
//! which is what the reply carries and what the mismatch test at 1543 compares.
//!
//! Two things the pin does here are reproduced rather than corrected, and both
//! are recorded in [docs/found/Q856.md](../../../../docs/found/Q856.md). The
//! rebuild names the file with a fresh `UUID.Random()` (1671) while the serial
//! it sends is the one 1545 last set, so a prim whose serial and whose
//! privileged mask agree but whose cached bytes are missing answers a *new* file
//! under the *old* serial; and the item order is the order the part's items are
//! in, which at the pin is a `Dictionary<UUID, TaskInventoryItem>`'s enumeration
//! order and here is the stored order the load and the edits keep.

use super::*;

use ferroan_protocol::msgs;

use crate::objects::InventoryItem;

/// `ScriptCompileTargets.SubtypeMask` (`ScriptCompileTarget.cs` 42): the bits of
/// an item's flags that hold the script subtype.
const SUBTYPE_MASK: u32 = 0xff;
/// `ScriptCompileTarget.Luau` (24), the subtype value a Lua script keeps.
const TARGET_LUAU: u32 = 1;
/// `ScriptCompileTargets.LslOnLuauFlag` (50): the bit the region keeps to
/// remember a script is LSL on Lua. No viewer defines it.
const LSL_ON_LUAU_FLAG: u32 = 0x0100_0000;
/// `ScriptEngineChoices.Mask` (190): bits 25 to 27, the saved engine choice.
const ENGINE_MASK: u32 = 0x0E00_0000;
/// `ScriptCompileTargets.RegionOnlyFlags` (75): the two bits above.
const REGION_ONLY_FLAGS: u32 = LSL_ON_LUAU_FLAG | ENGINE_MASK;
/// `InventoryType.LSL` (10), the one item type whose metadata line carries a
/// runtime.
const INV_TYPE_LSL: i32 = 10;
/// `InventoryType.Notecard` (7).
const INV_TYPE_NOTECARD: i32 = 7;
/// `InventoryType.Settings` (25).
const INV_TYPE_SETTINGS: i32 = 25;
/// `InventoryType.Material` (26).
const INV_TYPE_MATERIAL: i32 = 26;
/// `(uint)(PermissionMask.Modify | PermissionMask.Copy)`, the pair the four
/// asset-id cases at 1627-1635 ask of `CurrentPermissions`.
const MODIFY_COPY: u32 = ferroan_types::PERM_MODIFY | ferroan_types::PERM_COPY;
/// The diagnostics route the file name's byte cut is charged under. The bound
/// is the Xfer engine's own `xfer.name-bytes`, whose entry already names this
/// caller (`SceneObjectPartInventory.cs` 1671), so the row opens no second id.
const TASK_INVENTORY_ROUTE: &str = "task-inventory";
/// The name's prefix and suffix, the pin's literal at 1671.
const FILE_NAME_PREFIX: &str = "inventory_";
const FILE_NAME_SUFFIX: &str = ".tmp";

/// `Utils.UIntToHexString`: eight lower-case hexadecimal digits, zero padded and
/// with no prefix. Read out of OpenMetaverse 1.2.9, which is where the pin's
/// `Utils` comes from and which is not in the pin's source tree.
fn uint_to_hex_string(value: u32) -> String {
    format!("{value:08x}")
}

/// `Utils.AssetTypeToString` over the `AssetType` table `OpenMetaverse.Types`
/// 1.2.9 carries: the lower-case name a viewer reads on an item's `type` line.
/// The package's table is an array the code indexes, so a code inside it that
/// names nothing — `MarketplaceFolder` 26 among them, and 9, 14 to 16, 23 and
/// 27 to 55 besides — answers the empty string there, and answers empty here.
///
/// Past the array's end the package throws an `IndexOutOfRangeException`:
/// `GLTF` 58, `GLTF_bin` 59 and the two negative OpenSimulator codes. Ferroan
/// does not throw, and answers the empty string for those too rather than a
/// decimal that is no name the package would ever give; a task inventory holds
/// no GLTF item in practice, so the divergence needs a stored object crafted to
/// carry one, and [docs/found/Q856.md](../../../../docs/found/Q856.md) records
/// it. The match below is on the whole `i32` the item carries and not on its low
/// byte: the pin casts `item.Type`, declared `int` at `TaskInventoryItem.cs`
/// 105, to the package's `AssetType` at 1643 and hands the enum to the array, so
/// a stored 263 is 263 there and throws, while a match on the low byte would
/// answer `notecard` — 7's name, and not a name the package gives for 263.
/// `Utils.UIntToHexString` and `StringToBytes` beside it are the package's too,
/// read at the same revision.
fn asset_type_to_string(asset_type: i32) -> String {
    match asset_type {
        0 => "texture".to_owned(),
        1 => "sound".to_owned(),
        2 => "callcard".to_owned(),
        3 => "landmark".to_owned(),
        4 => "script".to_owned(),
        5 => "clothing".to_owned(),
        6 => "object".to_owned(),
        7 => "notecard".to_owned(),
        8 => "category".to_owned(),
        10 => "lsltext".to_owned(),
        11 => "lslbyte".to_owned(),
        12 => "txtr_tga".to_owned(),
        13 => "bodypart".to_owned(),
        17 => "snd_wav".to_owned(),
        18 => "img_tga".to_owned(),
        19 => "jpeg".to_owned(),
        20 => "animatn".to_owned(),
        21 => "gesture".to_owned(),
        22 => "simstate".to_owned(),
        24 => "link".to_owned(),
        25 => "link_f".to_owned(),
        49 => "mesh".to_owned(),
        56 => "settings".to_owned(),
        57 => "material".to_owned(),
        _ => String::new(),
    }
}

/// `Utils.InventoryTypeToString` over the `InventoryType` table the same package
/// carries: the lower-case name a viewer reads on an item's `inv_type` line. The
/// same shape as above — 4, 5, 11 to 14, 16, 21, 23 and 24 answer empty there
/// because the table names nothing at them, and `GLTF` 27, `GLTF_bin` 28 and
/// `Unknown` −1 throw past its end. The match is on the whole `i32` for the
/// reason above: `item.InvType` is an `int` at 106 and the pin casts it to the
/// package's `InventoryType` at 1644, so a code past the table's end throws
/// there and answers empty here and not the name of whatever its low byte is.
fn inventory_type_to_string(inv_type: i32) -> String {
    match inv_type {
        0 => "texture".to_owned(),
        1 => "sound".to_owned(),
        2 => "callcard".to_owned(),
        3 => "landmark".to_owned(),
        6 => "object".to_owned(),
        7 => "notecard".to_owned(),
        8 => "category".to_owned(),
        9 => "root".to_owned(),
        10 => "script".to_owned(),
        15 => "snapshot".to_owned(),
        17 => "attach".to_owned(),
        18 => "wearable".to_owned(),
        19 => "animation".to_owned(),
        20 => "gesture".to_owned(),
        22 => "mesh".to_owned(),
        25 => "settings".to_owned(),
        26 => "material".to_owned(),
        _ => String::new(),
    }
}

/// `ScriptCompileTargets.ForViewer` (`ScriptCompileTarget.cs` 58): the flags a
/// viewer is told. The "LSL on Lua" bit and the saved engine are the region's own
/// record and never leave it; every other bit, the script subtype in the low byte
/// among them, is sent as it is.
fn for_viewer(flags: u32) -> u32 {
    flags & !REGION_ONLY_FLAGS
}

/// `ScriptCompileTargets.ViewerRuntime` (69) through `FromFlags` (148-152): the
/// runtime name a viewer reads for a script item, `None` when the item carries no
/// Lua target. `luau` is sent for either the Lua subtype or the "LSL on Lua" bit,
/// which [`for_viewer`] takes out of the flags the same item's `flags` line
/// carries; the caller asks only for an LSL item (1648).
fn viewer_runtime(flags: u32) -> Option<&'static str> {
    if (flags & SUBTYPE_MASK) == TARGET_LUAU || (flags & LSL_ON_LUAU_FLAG) != 0 {
        Some("luau")
    } else {
        None
    }
}

/// One `AddNameValueLine` (1754-1761): two tabs, the name, a tab, the value and a
/// newline.
fn name_value(out: &mut String, name: &str, value: &str) {
    out.push_str("\t\t");
    out.push_str(name);
    out.push('\t');
    out.push_str(value);
    out.push('\n');
}

/// `RequestInventoryFile`'s build pass (1582-1663) over an
/// [`InventoryStringBuilder`] (1711-1771): the whole text of one prim's
/// inventory file.
///
/// `include_assets` and `is_vgod` are the two readings the permission gate gave,
/// passed in so this stays a pure function of the part and the gate. The order of
/// `items` is the order the lines come out in.
fn inventory_file_text(
    part_uuid: Uuid,
    items: &[InventoryItem],
    include_assets: bool,
    is_vgod: bool,
) -> String {
    // 1582 and 1717-1722: the header. The builder takes the part's UUID as its
    // folder id and a nil parent, and its fourth line's value ends in the closing
    // brace of the object block, so the header is five lines and no more.
    let mut out = String::with_capacity(1024);
    out.push_str("\tinv_object\t0\n\t{\n");
    name_value(&mut out, "obj_id", &part_uuid.to_string());
    name_value(&mut out, "parent_id", &Uuid::nil().to_string());
    name_value(&mut out, "type", "category");
    name_value(&mut out, "name", "Contents|\n\t}");

    for item in items {
        // 1588 and 1725-1728.
        out.push_str("\tinv_item\t0\n\t{\n");
        name_value(&mut out, "item_id", &item.item_id.to_string());
        // 1590: the parent of every task item is the part that holds it.
        name_value(&mut out, "parent_id", &part_uuid.to_string());

        // 1592 and 1730-1733: the permissions section. Note the pin's own
        // mislabelling at 1595, which this reproduces: the line named
        // `owner_mask` carries `CurrentPermissions` and `next_owner_mask`
        // carries `NextPermissions`.
        out.push_str("\tpermissions 0\n\t{\n");
        name_value(
            &mut out,
            "base_mask",
            &uint_to_hex_string(item.base_permissions),
        );
        name_value(
            &mut out,
            "owner_mask",
            &uint_to_hex_string(item.current_permissions),
        );
        name_value(
            &mut out,
            "group_mask",
            &uint_to_hex_string(item.group_permissions),
        );
        name_value(
            &mut out,
            "everyone_mask",
            &uint_to_hex_string(item.everyone_permissions),
        );
        name_value(
            &mut out,
            "next_owner_mask",
            &uint_to_hex_string(item.next_permissions),
        );

        name_value(&mut out, "creator_id", &item.creator_id);
        name_value(&mut out, "last_owner_id", &item.last_owner_id.to_string());
        name_value(&mut out, "group_id", &item.group_id.to_string());
        // 1605-1614: a deeded object's owner is the group, and the file says so
        // with a nil owner and a `group_owned` of 1.
        if !item.group_id.is_nil() && item.owner_id == item.group_id {
            name_value(&mut out, "owner_id", &Uuid::nil().to_string());
            name_value(&mut out, "group_owned", "1");
        } else {
            name_value(&mut out, "owner_id", &item.owner_id.to_string());
            name_value(&mut out, "group_owned", "0");
        }
        // 1616.
        out.push_str("\t}\n");

        // 1618-1642: the asset id the gate decided. A viewer-god is told every
        // one; a viewer who may edit the inventory is told the ones its item type
        // exposes; a viewer who may not is told none.
        if include_assets {
            if is_vgod {
                name_value(&mut out, "asset_id", &item.asset_id.to_string());
            } else {
                // 1624-1637. The three commented-out arms in the pin's switch are
                // commented out there too: Sound, Animation and Gesture fall to
                // the `_ => true` arm and are told their asset id.
                let allow = match item.inv_type {
                    INV_TYPE_NOTECARD => item.current_permissions & MODIFY_COPY != 0,
                    INV_TYPE_LSL | INV_TYPE_SETTINGS | INV_TYPE_MATERIAL => {
                        item.current_permissions & MODIFY_COPY == MODIFY_COPY
                    }
                    _ => true,
                };
                name_value(
                    &mut out,
                    "asset_id",
                    &if allow {
                        item.asset_id.to_string()
                    } else {
                        Uuid::nil().to_string()
                    },
                );
            }
        } else {
            name_value(&mut out, "asset_id", &Uuid::nil().to_string());
        }

        name_value(&mut out, "type", &asset_type_to_string(item.asset_type));
        name_value(
            &mut out,
            "inv_type",
            &inventory_type_to_string(item.inv_type),
        );
        name_value(
            &mut out,
            "flags",
            &uint_to_hex_string(for_viewer(item.flags)),
        );
        // 1646-1651: the runtime as Second Life's viewer reads it from an item's
        // metadata line — LLSD XML on one line. The pin hands `AddNameValueLine`
        // the whole value in one piece, so the terminator comes once and after the
        // closing `</llsd>` and not between `<string>` and the runtime.
        if item.inv_type == INV_TYPE_LSL
            && let Some(runtime) = viewer_runtime(item.flags)
        {
            let mut value =
                String::from("<llsd><map><key>script</key><map><key>runtime</key><string>");
            value.push_str(runtime);
            value.push_str("</string></map></map></llsd>");
            name_value(&mut out, "metadata", &value);
        }

        // 1653-1656 and 1735-1738: the sale section. The pin always writes it and
        // always writes `not` and `0` here, whatever the item's own sale fields
        // hold, because a task item carries none.
        out.push_str("\tsale_info\t0\n\t{\n");
        name_value(&mut out, "sale_type", "not");
        name_value(&mut out, "sale_price", "0");
        out.push_str("\t}\n");

        // 1658-1662: the name and the description each end in a `|`, which is how
        // the viewer's own stream reader tells an empty value from a missing one.
        let name = format!("{}|", item.name);
        name_value(&mut out, "name", &name);
        let description = format!("{}|", item.description);
        name_value(&mut out, "desc", &description);
        name_value(&mut out, "creation_date", &item.creation_date.to_string());
        // 1662: the item block closes.
        out.push_str("\t}\n");
    }
    out
}

/// The five cache fields the pin keeps on the inventory object
/// (`SceneObjectPartInventory.cs` 44-49 and 62), as one entry per part.
///
/// `Default` is the state of a part that has never been asked: an empty file, no
/// name, serial 0 and privileged mask 0, which is what makes the first request
/// take the rebuild path at 1572.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct InventoryFileCache {
    /// `m_inventoryFileData` (46): the text of the last file built, as UTF-8
    /// bytes. `Utils.StringToBytes` at 1667.
    pub data: Vec<u8>,
    /// `m_inventoryFileName` (47): the name the last file was registered under.
    pub file_name: String,
    /// `m_inventoryFileNameBytes` (48): that name's transport bytes,
    /// `Util.StringToBytes256` (1672).
    pub file_name_bytes: Vec<u8>,
    /// `m_inventoryFileNameSerial` (62): the serial the last registered file was
    /// built for. A `uint` at the pin and the `(short)` cast at 1575 and 1674 is
    /// what goes on the wire.
    pub file_name_serial: u32,
    /// `m_inventoryPrivileged` (49): the privileged mask the cached file was
    /// built for, so a change in what the asker may see rebuilds it.
    pub privileged: i32,
}

/// `Util.StringToBytes256` (`Util.cs` 2880-2883, `Utils.StringToBytes(str, 255)`):
/// the name's UTF-8 bytes stopped at [`crate::xfer::MAX_NAME_BYTES`] and
/// terminated with a zero byte. The recording shows the terminator: a 50-byte
/// name comes back 51 bytes long, the last of them `00`, and that is the length
/// `SendTaskInventory` (`LLClientView.cs` 2981) puts in the packet's name field
/// and copies from 29 (`2983`), so the 51st byte travels. The name is built here
/// — `inventory_` plus a UUID plus `.tmp`, 50 bytes — so the stop is a guard on a
/// length this module owns and never cuts in practice; it reports the bound the
/// Xfer engine already charges a registered name under, so a name that somehow
/// grew past it leaves a readout instead of a panicking cast or a truncated
/// length byte.
fn file_name_bytes(file_name: &str) -> Vec<u8> {
    let max = crate::xfer::MAX_NAME_BYTES;
    let bytes = file_name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len().min(max) + 1);
    if bytes.len() <= max {
        out.extend_from_slice(bytes);
    } else {
        let mut room = max;
        while !file_name.is_char_boundary(room) {
            room -= 1;
        }
        ferroan_diag::drop_bound(
            ferroan_diag::XFER_NAME_BYTES,
            ferroan_diag::Kind::Hard,
            max as u64,
            bytes.len() as u64,
            TASK_INVENTORY_ROUTE,
        );
        out.extend_from_slice(&bytes[..room]);
    }
    out.push(0);
    out
}

/// What one `RequestInventoryFile` call decided: the three arguments
/// `SendTaskInventory` takes, the file to register with the download engine when
/// the pin registers one, and the cache the part keeps for its next request.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct InventoryFileRequest {
    /// `SendTaskInventory`'s `serial`: 0 for the two "no inventory" answers and
    /// for a build that produced nothing, `(short)m_inventoryFileNameSerial`
    /// otherwise.
    pub serial: i16,
    /// `SendTaskInventory`'s `fileName`: empty for those same answers, the
    /// registered name's bytes otherwise.
    pub file_name: Vec<u8>,
    /// `xferManager.AddNewFile(m_inventoryFileName, m_inventoryFileData)` (1574
    /// and 1673), which the pin calls on the cached path and on a rebuild that
    /// produced bytes, and not at all otherwise.
    pub registered: Option<(String, Vec<u8>)>,
    /// The cache to keep. The two "no inventory" answers and the empty build
    /// leave it as it was, except for the serial shadow 1545 set, which the pin
    /// has already written by then.
    pub cache: InventoryFileCache,
}

/// `RequestInventoryFile`'s decisions (1523-1679) without the part, the client
/// and the Xfer manager: the serial, the item list, the cache the part keeps and
/// the two gate readings. The caller registers the file and sends the reply, so
/// this stays a function and the recording can drive it directly.
///
/// `serial` is `ObjectPart::inventory_serial`, the pin's `m_inventorySerial`
/// (62); `None` reads as 0, which is the "no inventory" answer at 1529.
pub(super) fn request_inventory_file(
    part_uuid: Uuid,
    serial: Option<u32>,
    items: &[InventoryItem],
    cache: Option<&InventoryFileCache>,
    is_vgod: bool,
    include_assets: bool,
) -> InventoryFileRequest {
    let mut cache = cache.cloned().unwrap_or_default();
    let serial = serial.unwrap_or(0);

    // 1529-1541: no serial and no items are the same answer, `SendTaskInventory`
    // with serial 0 and no name, and neither touches the cache.
    if serial == 0 || items.is_empty() {
        return InventoryFileRequest {
            serial: 0,
            file_name: Vec::new(),
            registered: None,
            cache,
        };
    }

    let mut changed = false;
    // 1543-1547: the shadow serial. Note that the pin writes it here, before it
    // knows whether the file it is about to build will be worth registering.
    if cache.file_name_serial != serial {
        cache.file_name_serial = serial;
        changed = true;
    }
    // 1551-1552.
    if cache.data.len() < 2 {
        changed = true;
    }

    // 1554-1567: the gate's two readings. A viewer-god is told everything and is
    // privileged; anyone else is privileged only if they may edit the inventory,
    // and is told only what their item type exposes when they may.
    let privileged = if is_vgod {
        3
    } else if include_assets {
        1
    } else {
        0
    };
    let include_assets = include_assets || is_vgod;

    // 1569-1570.
    if cache.privileged != privileged {
        changed = true;
    }

    // 1572-1578: an unchanged prim answers from the cache, and registers the
    // cached bytes again — `AddNewFile` on a name already registered only
    // raises its reference count (`XferModule.cs` 162), which is what keeps a
    // second viewer's download of the same file alive.
    if !changed {
        return InventoryFileRequest {
            serial: cache.file_name_serial as i16,
            file_name: cache.file_name_bytes.clone(),
            registered: Some((cache.file_name.clone(), cache.data.clone())),
            cache,
        };
    }

    // 1580 and 1667: the rebuild. `Utils.StringToBytes(invString.GetString())`
    // terminates the text with a zero byte, which the recording shows on every
    // case: the builder's last line is `\t}\n` and the registered file is one
    // byte longer, ending `0a 00`. Those bytes are what the viewer downloads, so
    // the terminator travels with them.
    cache.privileged = privileged;
    let mut data = inventory_file_text(part_uuid, items, include_assets, is_vgod).into_bytes();
    data.push(0);
    cache.data = data;

    // 1669-1676: a build that produced bytes gets a fresh name and is
    // registered. The serial sent is the shadow 1543-1547 last set, which is the
    // current serial on the first rebuild and an older one when only the
    // privileged mask or the missing bytes made this rebuild happen.
    if cache.data.len() > 2 {
        cache.file_name = format!("{FILE_NAME_PREFIX}{}{FILE_NAME_SUFFIX}", Uuid::new_v4());
        cache.file_name_bytes = file_name_bytes(&cache.file_name);
        return InventoryFileRequest {
            serial: cache.file_name_serial as i16,
            file_name: cache.file_name_bytes.clone(),
            registered: Some((cache.file_name.clone(), cache.data.clone())),
            cache,
        };
    }

    // 1678: the build produced nothing, so the answer is the empty one and the
    // name and its serial stay as they were.
    InventoryFileRequest {
        serial: 0,
        file_name: Vec::new(),
        registered: None,
        cache,
    }
}

impl Scene {
    /// `Scene.RequestTaskInventory` (`Scene.Inventory.cs` 1882-1890) over one
    /// prim: take the part by local id, return when there is none, and hand the
    /// part's inventory and the region's download engine to
    /// `RequestInventoryFile`. One post, no answer of its own: the reply is the
    /// `ReplyTaskInventory` the handler writes, and the file rides the Q735
    /// engine's chunks on the same viewer feed.
    ///
    /// The part is `self.objects.view(local_id)`, the same lookup
    /// `GetSceneObjectPart` answers (1884), and its items are the stored task
    /// inventory the load and the edits keep (1889's `part.Inventory`).
    pub(super) fn apply_request_task_inventory(&mut self, agent: Uuid, local_id: u32) {
        // 1884-1885: a local id no part answers is dropped, and nothing goes out.
        let Some(view) = self.objects.view(local_id) else {
            return;
        };
        let part = view.part;

        // 1556: `client.SceneAgent is ScenePresence sp && sp.IsViewerUIGod`.
        let is_vgod = self.viewer_is_god(agent);
        // 1564: `Scene.Permissions.CanEditObjectInventory(m_part.UUID,
        // client.AgentId)`, through the by-id edit gate the two methods share a
        // body with. The part's local id is in hand, which is the same object the
        // UUID resolves to, so no second lookup runs.
        let include_assets = self.can_edit_object_inventory(agent, local_id);

        // 1521-1680, with the part's own cache.
        let cached = self.task_inventory_files.get(&part.uuid).cloned();
        let requested = request_inventory_file(
            part.uuid,
            part.inventory_serial,
            &part.items,
            cached.as_ref(),
            is_vgod,
            include_assets,
        );
        // The cache is kept whether or not a file was registered: the pin writes
        // its five fields before it decides what to send (1545, 1580, 1667,
        // 1671-1672), while the two "no inventory" answers at 1532 and 1539
        // return ahead of 1543 and leave all five as they were. Storing the
        // returned cache reproduces both, the second as a write of the value it
        // already held.
        self.task_inventory_files.insert(part.uuid, requested.cache);

        // 1574 and 1673: `xferManager.AddNewFile`. The pin ignores the boolean
        // and so does this — a Ferroan bound refusal reports inside the module
        // and the reply still goes out, as the pin's does. The registration is
        // inline and before the send, for the reason Q737's terrain download
        // records: deferring it would open a window where the viewer's
        // `RequestXfer`, which this reply prompts, finds no file.
        if let Some((file_name, data)) = requested.registered {
            self.xfer.add_new_file(&file_name, data, scene_now_ms());
        }

        // 1532, 1539, 1575, 1674 and 1678: `client.SendTaskInventory` with the
        // part's UUID as the task id, the decided serial and the decided name.
        let mut packet = msgs::ReplyTaskInventory::default();
        packet.inventory_data.task_id = part.uuid;
        packet.inventory_data.serial = requested.serial;
        packet.inventory_data.filename = requested.file_name;
        self.send(&agent, AvatarPacket::ReplyTaskInventory(Box::new(packet)));
    }

    /// `PermissionsModule.CanEditObjectInventory` (1390-1403), which is
    /// `CanEditObjectByIDs` (1333-1346) to the character: the bypass return, the
    /// group lookup's null refusal and
    /// `GetObjectPermissions(userID, sog, true) & PermissionMask.Modify`.
    /// [`ObjectAction::EditById`] is that port, so the gate runs through the
    /// same [`ActionPermissions`] the frame's other edit checks build
    /// (`allows_edit`), with the one difference the by-id overload carries: the
    /// privileged actor is the administrator, not a god, and the lock is honoured
    /// because `denyOnLocked` is true.
    ///
    /// Ferroan keeps the pin's two bypass fields as one stored boolean, so the
    /// mode and the forced answer are that boolean: bypass on answers the stored
    /// value and runs nothing else, and bypass off enforces.
    fn can_edit_object_inventory(&self, agent: Uuid, local_id: u32) -> bool {
        let groups = self.login_groups(agent);
        let presence = self.presence_state(agent);
        let administrator = self.is_administrator(agent);
        let bypass = self.objects.bypass_permissions();
        self.with_target(local_id, |target| {
            let actor = ActionPermissions {
                agent,
                is_god: false,
                mode: if bypass {
                    PermissionMode::Bypass
                } else {
                    PermissionMode::Enforce
                },
                // The by-id overload reads the group service, not the client's
                // own membership cache, so `membership` stays empty and
                // `service_group_powers` carries the login-groups map.
                membership: None,
                presence,
                administrator,
                bypass_value: bypass,
                service_group_powers: &|group| groups.get(&group).copied(),
                friend_grant: &no_friend_grant,
            };
            actor.allows(ObjectAction::EditById, Some(target))
        })
        .unwrap_or(false)
    }
}
