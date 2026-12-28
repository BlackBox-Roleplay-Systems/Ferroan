// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The split family (Q884): one fixture per datagram the pin writes for a
// message it splits. LLUDPServer.SendPacket splits when
// packet.Length + 20 > MTU (1400) and the packet HasVariableBlocks, then
// sends each Packet.ToBytesMultiple datagram through SendPacketData on its
// own; at or below the trigger it sends the one Packet.ToBytes datagram the
// same way. SendPacketData zero-codes each datagram from its own flags byte.
// Every case here is recorded that way: the message's Variable block lists
// are filled with deterministic blocks that vary with their index, so a
// reordered, duplicated or dropped block changes the bytes.
//
//   OpenMetaverse/_Packets_.cs Packet.ToBytesMultiple, Header.ToBytes
//   OpenMetaverse/Helpers.cs ZeroEncode
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs SendPacket,
//     SendPacketData, ZeroEncode, MTU
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)

using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;

namespace Ferroan.ReferenceOracle;

internal static partial class PacketCases
{
    /// <summary>The estate method the recorded EstateOwnerMessage calls.</summary>
    const string SetExperience = "setexperience";

    const string SampleIdText = "00112233-4455-6677-8899-aabbccddeeff";

    /// <summary>
    /// The wire MTU <c>LLUDPServer.SendPacket</c> compares against:
    /// <c>LLUDPServer.MTU</c> at the pin. The pin splits a packet with
    /// variable blocks above <c>packet.Length + 20 &gt; MTU</c>, where
    /// <c>Length</c> is the whole encoded packet, and sends the one
    /// <c>Packet.ToBytes</c> datagram at or below it.
    /// </summary>
    const int WireMtu = 1400;

    /// <summary>The room <c>SendPacket</c> adds to <c>packet.Length</c>.</summary>
    const int TriggerMargin = 20;

    // name, block counts, and the datagram counts the pin writes for them.
    // Each message carries a count under its trigger and a count over it, the
    // 255 count byte and several hundred blocks. The counts per datagram come
    // from ToBytesMultiple's 1200-byte budget:
    //   OnlineNotification, OfflineNotification: Length 11 + 16 per block,
    //     the trigger at 86 blocks, 74 blocks per datagram.
    //   EstateOwnerMessage: Length 89 (header, number, 48-byte AgentData,
    //     30-byte MethodData with the 13-byte "setexperience", count byte)
    //     + 5 per block, the trigger at 259, 222 per datagram. Its 256 to 258
    //     counts are not recorded: under the trigger the pin writes one
    //     datagram whose count byte wraps — 258 blocks under a count of 2 —
    //     which is the reference bug in docs/tranquillity-bugs/, not a wire
    //     form to replay.
    //   AlertMessage: Length 15 (header, number, 4-byte AlertData, count
    //     byte) + 10 per block, the trigger at 137, 118 per datagram.
    //   BulkUpdateInventory: Length 44 (header, number, 32-byte AgentData,
    //     two count bytes) + 38 per folder and 150 per item, the folders
    //     taking the odd block, the trigger between 14 and 15 blocks, and one
    //     1200-byte budget shared by the two sections, FolderData first.
    //     Every datagram takes at least one block of each section it has not
    //     drained even past the budget — the first-block rule — so with
    //     38-byte and 150-byte blocks a datagram reaches 1334 bytes, under
    //     the 1400 wire MTU.
    static readonly (string Name, int[] Counts, int[] Datagrams)[] SplitMatrix =
    {
        ("OnlineNotification", new[] { 1, 2, 85, 86, 255, 256, 500 }, new[] { 1, 1, 1, 2, 4, 4, 7 }),
        ("OfflineNotification", new[] { 1, 2, 85, 86, 255, 256, 500 }, new[] { 1, 1, 1, 2, 4, 4, 7 }),
        ("EstateOwnerMessage", new[] { 1, 2, 255, 259, 500 }, new[] { 1, 1, 1, 2, 3 }),
        ("AlertMessage", new[] { 1, 2, 136, 137, 256 }, new[] { 1, 1, 1, 2, 3 }),
        ("BulkUpdateInventory", new[] { 1, 2, 14, 15, 64, 256 }, new[] { 1, 1, 1, 2, 6, 22 }),
    };

    internal static void AddSplits(List<Fixture> list)
    {
        Load();
        int cases = 0;
        int datagrams = 0;
        foreach ((string name, int[] counts, int[] datagramCounts) in SplitMatrix)
        {
            TemplateMessage message = template.Single(item => item.Name == name);
            for (int c = 0; c < counts.Length; c++)
            {
                byte[][] wire = SplitDatagrams(name, counts[c], null);
                if (wire.Length != datagramCounts[c])
                {
                    throw new InvalidOperationException(
                        name + " with " + counts[c] + " blocks: expected " + datagramCounts[c]
                        + " datagrams, ToBytesMultiple wrote " + wire.Length);
                }

                cases++;

                foreach (byte[] datagram in wire)
                {
                    if (datagram.Length < 7 || datagram.Length > 1400)
                    {
                        throw new InvalidOperationException(
                            name + ": a datagram of " + datagram.Length + " bytes is outside 7..1400");
                    }
                }

                for (int i = 0; i < wire.Length; i++)
                {
                    datagrams++;
                    var parms = new JsonObject
                    {
                        ["name"] = name,
                        ["frequency"] = message.Frequency,
                        ["number"] = (int)message.Number,
                        ["blocks"] = counts[c],
                        ["index"] = i,
                        ["datagrams"] = wire.Length,
                        ["zerocoded"] = message.Zerocoded,
                    };
                    if (name == "EstateOwnerMessage")
                    {
                        parms["method"] = SetExperience;
                    }

                    if (name == "BulkUpdateInventory")
                    {
                        parms["folders"] = (counts[c] + 1) / 2;
                        parms["items"] = counts[c] / 2;
                    }

                    JsonObject decodedNode = Codec.Decode("split", "datagram", wire[i], parms);
                    if (Codec.IsError(decodedNode))
                    {
                        throw new InvalidOperationException(
                            "split fixture did not decode: " + parms.ToJsonString()
                            + " " + decodedNode.ToJsonString());
                    }

                    list.Add(new Fixture
                    {
                        Id = "split/" + name + "-" + counts[c] + "-" + i,
                        Family = "split",
                        Format = "datagram",
                        File = "split/" + name + "-" + counts[c] + "-" + i + ".bin",
                        Payload = wire[i],
                        Decoded = decodedNode,
                        Params = parms,
                        RoundTrip = Codec.RoundTrips("split", "datagram", wire[i], parms),
                    });
                }
            }
        }

        Console.WriteLine(
            "split: " + SplitMatrix.Length + " messages, " + cases + " cases, " + datagrams + " datagrams");
    }

    /// <summary>
    /// The wire datagrams the pin writes for one recorded message, rebuilt
    /// deterministically from the name and block count.
    /// <see cref="Codec.RoundTrips"/> calls this to re-encode a recorded
    /// datagram.
    /// </summary>
    internal static byte[][] SplitDatagrams(string name, int blocks, JsonObject parms)
    {
        Load();
        if (blocks < 0)
        {
            throw new InvalidOperationException("negative block count for " + name);
        }

        Packet packet = BuildSplit(name, blocks, parms);
        // LLUDPServer.SendPacket: the packing runs above the trigger only, and
        // the pin sends the one ToBytes datagram at or below it.
        byte[][] datagrams = packet.HasVariableBlocks && packet.Length + TriggerMargin > WireMtu
            ? packet.ToBytesMultiple()
            : new[] { packet.ToBytes() };
        for (int i = 0; i < datagrams.Length; i++)
        {
            datagrams[i] = MaybeZero(datagrams[i]);
        }

        return datagrams;
    }

    static Packet BuildSplit(string name, int blocks, JsonObject parms)
    {
        Type type = typeof(Packet).Assembly.GetType("OpenMetaverse.Packets." + name + "Packet");
        if (type == null)
        {
            throw new InvalidOperationException("no OpenMetaverse class for " + name);
        }

        TemplateMessage message = template.Single(item => item.Name == name);
        var packet = (Packet)Activator.CreateInstance(type);
        foreach (TemplateBlock block in message.Blocks)
        {
            FieldInfo field = type.GetField(block.Name, Fields | BindingFlags.DeclaredOnly);
            if (field == null)
            {
                // Header collides with Packet.Header, so the generator names that block _Header.
                field = type.GetField("_" + block.Name, Fields | BindingFlags.DeclaredOnly);
            }

            if (field == null)
            {
                throw new InvalidOperationException(name + " has no block field " + block.Name);
            }

            if (block.Kind == "Single")
            {
                object value = Activator.CreateInstance(field.FieldType);
                FillSplitBlock(name, value, block, -1, parms);
                field.SetValue(packet, value);
            }
            else if (block.Kind == "Variable")
            {
                int count = SplitCount(name, block, blocks);
                Type element = field.FieldType.GetElementType();
                Array items = Array.CreateInstance(element, count);
                for (int i = 0; i < count; i++)
                {
                    object value = Activator.CreateInstance(element);
                    FillSplitBlock(name, value, block, i, parms);
                    items.SetValue(value, i);
                }

                field.SetValue(packet, items);
            }
            else
            {
                throw new InvalidOperationException(
                    name + " has a Multiple block " + block.Name + "; the split matrix has none");
            }
        }

        return packet;
    }

    /// <summary>How many blocks of one Variable section a case fills.</summary>
    static int SplitCount(string name, TemplateBlock block, int blocks)
    {
        if (name == "BulkUpdateInventory")
        {
            return block.Name == "FolderData" ? (blocks + 1) / 2 : blocks / 2;
        }

        return blocks;
    }

    // One block's fields. Single blocks (index -1) take the standard fill;
    // Variable blocks vary with their index so no two blocks are equal:
    // UUID fields take the index in their last two bytes, Variable 1 and
    // Variable 2 fields take it as [high, low, 0x22, 0x33]. The recorded
    // EstateOwnerMessage carries "setexperience" as its method.
    static void FillSplitBlock(string name, object block, TemplateBlock spec, int index, JsonObject parms)
    {
        Type type = block.GetType();
        foreach (TemplateField field in spec.Fields)
        {
            FieldInfo info = type.GetField(field.Name, Fields);
            if (info == null)
            {
                throw new InvalidOperationException(name + "." + spec.Name + " has no field " + field.Name);
            }

            object value;
            bool vary = index >= 0
                && (info.FieldType == typeof(UUID)
                    || (info.FieldType == typeof(byte[]) && field.Type == "Variable"));
            if (vary)
            {
                value = info.FieldType == typeof(UUID) ? IndexedId(index) : IndexedData(index);
            }
            else if (name == "EstateOwnerMessage" && spec.Name == "MethodData" && field.Name == "Method")
            {
                string method = parms?["method"]?.GetValue<string>() ?? SetExperience;
                value = Encoding.ASCII.GetBytes(method);
            }
            else
            {
                value = ValueFor(info.FieldType, field);
            }

            info.SetValue(block, value);
        }
    }

    /// <summary>The sample id with the block index in its last two bytes.</summary>
    static UUID IndexedId(int index)
    {
        return UUID.Parse(SampleIdText.Substring(0, 32) + index.ToString("x4", CultureInfo.InvariantCulture));
    }

    /// <summary>A Variable 1 or Variable 2 payload carrying the block index.</summary>
    static byte[] IndexedData(int index)
    {
        return new byte[] { (byte)(index >> 8), (byte)index, 0x22, 0x33 };
    }
}