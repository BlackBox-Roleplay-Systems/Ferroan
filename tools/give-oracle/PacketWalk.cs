// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Services.Interfaces;

namespace Ferroan.GiveOracle;

/// <summary>
/// The folder bulk-update walk <c>LLClientView.SendBulkUpdateInventoryFolder</c>
/// makes of one folder (Q626, <c>LLClientView.cs</c> 2693-2776): the packets it
/// sends, each serialized by the pinned OpenMetaverse
/// <c>BulkUpdateInventoryPacket.ToBytes()</c> so the recorded bytes are the
/// pinned ones and not a Ferroan round trip.
///
/// This mirrors <c>tools/iar-oracle/Program.cs</c>'s <c>PacketWalk</c>, the
/// transcription Q683 (P5.67a) validated byte-for-byte against
/// <c>crates/ferroan-scene/src/iar/push.rs</c>'s <c>folder_packets</c>; the two
/// oracles are independent evidence tools, each compiling the pin separately, so
/// the walk is transcribed here rather than shared. The give's folder branch
/// sends this walk over the copies <c>Scene.GiveInventoryFolder</c> stored, and
/// the Rust replay reproduces it with <c>folder_packets</c> over the recorded
/// tree, so a walk that drifted from the pin fails the comparison.
///
/// The transaction is the caller's: the pin draws <c>UUID.Random()</c> when the
/// module passes none (2696), so the rig supplies a fixed sentinel and the
/// recorded packets are deterministic across runs.
/// </summary>
static class PacketWalk
{
    const int MaxItemsPerPacket = 5;

    public static JsonArray Walk(UUID agentId, UUID transaction, InventoryFolderBase root,
        IInventoryService inv)
    {
        var packets = new JsonArray();
        List<BulkUpdateInventoryPacket.FolderDataBlock> blocks = new();
        Recursive(agentId, transaction, root, inv, ref blocks, packets);
        if (blocks.Count > 0)
        {
            // The pin's final flush: empty folders at the end of the list leave
            // blocks unsent until here, one packet with empty item data.
            packets.Add(PacketJson(NewPacket(agentId, transaction, blocks.ToArray(),
                Array.Empty<BulkUpdateInventoryPacket.ItemDataBlock>())));
        }
        return packets;
    }

    static void Recursive(UUID agentId, UUID transaction, InventoryFolderBase folder,
        IInventoryService inv, ref List<BulkUpdateInventoryPacket.FolderDataBlock> blocks,
        JsonArray packets)
    {
        blocks.Add(FolderBlock(folder));

        InventoryCollection contents = inv.GetFolderContent(agentId, folder.ID);
        List<InventoryItemBase> items = contents.Items;

        while (items.Count > 0)
        {
            BulkUpdateInventoryPacket packet = NewPacket(agentId, transaction, blocks.ToArray(), null);

            int itemsToSend = items.Count > MaxItemsPerPacket ? MaxItemsPerPacket : items.Count;
            packet.ItemData = new BulkUpdateInventoryPacket.ItemDataBlock[itemsToSend];

            for (int i = 0; i < itemsToSend; i++)
            {
                // Remove from the end of the list, as the pin does.
                packet.ItemData[i] = ItemBlock(items[^1]);
                items.RemoveAt(items.Count - 1);
            }

            packets.Add(PacketJson(packet));

            blocks = new List<BulkUpdateInventoryPacket.FolderDataBlock>();

            // If another items packet follows it carries just this folder.
            if (items.Count > 0)
                blocks.Add(FolderBlock(folder));
        }

        List<InventoryFolderBase> subFolders = contents.Folders;
        for (int indx = 0; indx < subFolders.Count; ++indx)
        {
            Recursive(agentId, transaction, subFolders[indx], inv, ref blocks, packets);
        }
    }

    static BulkUpdateInventoryPacket NewPacket(UUID agentId, UUID transaction,
        BulkUpdateInventoryPacket.FolderDataBlock[] folders,
        BulkUpdateInventoryPacket.ItemDataBlock[] items)
    {
        BulkUpdateInventoryPacket packet = new();
        packet.Header.Zerocoded = true;
        packet.AgentData.AgentID = agentId;
        packet.AgentData.TransactionID = transaction;
        packet.FolderData = folders;
        if (items != null)
            packet.ItemData = items;
        return packet;
    }

    static BulkUpdateInventoryPacket.FolderDataBlock FolderBlock(InventoryFolderBase folder) => new()
    {
        FolderID = folder.ID,
        ParentID = folder.ParentID,
        Type = (sbyte)folder.Type,
        Name = Util.StringToBytes256(folder.Name),
    };

    static BulkUpdateInventoryPacket.ItemDataBlock ItemBlock(InventoryItemBase item)
    {
        BulkUpdateInventoryPacket.ItemDataBlock block = new()
        {
            ItemID = item.ID,
            AssetID = item.AssetID,
            CreatorID = item.CreatorIdAsUuid,
            BaseMask = item.BasePermissions,
            Description = Util.StringToBytes256(item.Description),
            EveryoneMask = item.EveryOnePermissions,
            FolderID = item.Folder,
            InvType = (sbyte)item.InvType,
            Name = Util.StringToBytes256(item.Name),
            NextOwnerMask = item.NextPermissions,
            OwnerID = item.Owner,
            OwnerMask = item.CurrentPermissions,
            Type = (sbyte)item.AssetType,
            GroupID = item.GroupID,
            GroupOwned = item.GroupOwned,
            GroupMask = item.GroupPermissions,
            Flags = item.Flags & 0x2000ff,
            SalePrice = item.SalePrice,
            SaleType = item.SaleType,
            CreationDate = item.CreationDate,
        };

        block.CRC = Helpers.InventoryCRC(
            1000, 0, block.InvType,
            block.Type, block.AssetID,
            block.GroupID, 100,
            block.OwnerID, block.CreatorID,
            block.ItemID, block.FolderID,
            (uint)OpenSim.Framework.PermissionMask.All, 1,
            (uint)OpenSim.Framework.PermissionMask.All, (uint)OpenSim.Framework.PermissionMask.All,
            (uint)OpenSim.Framework.PermissionMask.All);

        return block;
    }

    static JsonObject PacketJson(BulkUpdateInventoryPacket packet)
    {
        var folderRows = new JsonArray();
        foreach (BulkUpdateInventoryPacket.FolderDataBlock block in packet.FolderData)
        {
            folderRows.Add(new JsonObject
            {
                ["id"] = block.FolderID.ToString(),
                ["parent"] = block.ParentID.ToString(),
                ["type"] = (int)block.Type,
                ["name"] = Convert.ToBase64String(block.Name),
                ["name_len"] = block.Name?.Length ?? 0,
            });
        }
        var itemRows = new JsonArray();
        foreach (BulkUpdateInventoryPacket.ItemDataBlock block in packet.ItemData)
        {
            itemRows.Add(new JsonObject
            {
                ["item_id"] = block.ItemID.ToString(),
                ["asset_id"] = block.AssetID.ToString(),
                ["creator_id"] = block.CreatorID.ToString(),
                ["folder"] = block.FolderID.ToString(),
                ["owner"] = block.OwnerID.ToString(),
                ["group_id"] = block.GroupID.ToString(),
                ["group_owned"] = block.GroupOwned,
                ["name"] = Convert.ToBase64String(block.Name),
                ["name_len"] = block.Name?.Length ?? 0,
                ["description"] = Convert.ToBase64String(block.Description),
                ["description_len"] = block.Description?.Length ?? 0,
                ["inv_type"] = (int)block.InvType,
                ["asset_type"] = (int)block.Type,
                ["sale_type"] = (int)block.SaleType,
                ["sale_price"] = block.SalePrice,
                ["base_mask"] = block.BaseMask,
                ["owner_mask"] = block.OwnerMask,
                ["everyone_mask"] = block.EveryoneMask,
                ["next_mask"] = block.NextOwnerMask,
                ["group_mask"] = block.GroupMask,
                ["flags"] = block.Flags,
                ["creation_date"] = block.CreationDate,
                ["crc"] = block.CRC,
            });
        }
        return new JsonObject
        {
            ["agent"] = packet.AgentData.AgentID.ToString(),
            ["transaction"] = packet.AgentData.TransactionID.ToString(),
            ["folders"] = folderRows,
            ["items"] = itemRows,
            ["b64"] = Convert.ToBase64String(packet.ToBytes()),
        };
    }
}