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

    // The shape `LLClientView.SendEstateExperiences` gives the estate reply, and
    // the values it writes. Recorded as its own case and not as a row of the
    // matrix below: the matrix fills every variable parameter with four sample
    // bytes and the method with raw ASCII, and the sender terminates both and
    // writes 16-byte ids. See `AddSenderShapedEstateReply`.
    const string SenderShape = "SendEstateExperiences";

    /// <summary>The estate id 6589 writes as a terminated decimal.</summary>
    const int SenderEstateId = 1234;

    /// <summary>The three stored lists' lengths, which 6592-6594 write: 251 ids, so 256 blocks.</summary>
    const int SenderBlocked = 3;
    const int SenderTrusted = 4;
    const int SenderAllowed = 244;

    /// <summary>
    /// The first id of each stored list. The pin's own come from the estate's
    /// stored lists and are not reproducible; these are the values
    /// `an_estate_reply_of_251_ids_leaves_as_four_datagrams` sends in
    /// `crates/ferroan-client/src/circuit_tests.rs`, so that the recording and
    /// the circuit's own output are the same packet.
    /// </summary>
    const int SenderBlockedFirst = 1000;
    const int SenderTrustedFirst = 2000;
    const int SenderAllowedFirst = 3000;

    /// <summary>
    /// The four header sentinels the recorded reply carries, as the 32
    /// hexadecimal digits `Uuid::from_u128` answers for them in Rust. 6570 fills
    /// the transaction id with `UUID.Random()`, which a fixture cannot, and the
    /// session id the circuit leaves at its default; the rest are the circuit
    /// test's own, so the recording and the circuit agree byte for byte.
    /// </summary>
    const string SenderAgentId = "00000000-0000-0000-0000-000000000051";
    const string SenderSessionId = "00000000-0000-0000-0000-000000000000";
    const string SenderTransactionId = "00000000-0000-0000-0000-000000000009";
    const string SenderInvoice = "00000000-0000-0000-0000-00000000004d";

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

        (int senderCases, int senderDatagrams) = AddSenderShapedEstateReply(list);
        cases += senderCases;
        datagrams += senderDatagrams;

        Console.WriteLine(
            "split: " + SplitMatrix.Length + " messages and the sender's estate reply, "
            + cases + " cases, " + datagrams + " datagrams");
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
            bool sender = name == "EstateOwnerMessage"
                && parms?["shape"]?.GetValue<string>() == SenderShape;
            bool vary = index >= 0
                && (info.FieldType == typeof(UUID)
                    || (info.FieldType == typeof(byte[]) && field.Type == "Variable"));
            if (sender && index >= 0 && spec.Name == "ParamList")
            {
                value = SenderParameter(index, parms);
            }
            else if (sender && info.FieldType == typeof(UUID) && SenderId(parms, field.Name, out UUID sentinel))
            {
                value = sentinel;
            }
            else if (sender && spec.Name == "MethodData" && field.Name == "Method")
            {
                // 6574: the one-argument `Utils.StringToBytes`, which terminates
                // the text, so `MethodData` is 31 bytes and not the matrix's 30.
                value = Utils.StringToBytes(parms["method"].GetValue<string>());
            }
            else if (vary)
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

    /// <summary>
    /// The 256-block estate reply the circuit sends, recorded from the pinned
    /// assembly (Q884).
    ///
    /// `LLClientView.SendEstateExperiences` (LLClientView.cs 6567-6619 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) does not write a bare list of
    /// ids, and the shape decides the split. 6574 puts `"setexperience"` through
    /// the one-argument `Utils.StringToBytes`, which terminates it
    /// (`UtilsConversions.cs` 1976-1988: `nbytes + 1` bytes with a NUL at the
    /// end), so `MethodData` is 31 bytes and not the 30 the matrix above
    /// records. 6582 then allocates `5 + numberIDs` blocks whose first five the
    /// sender fills itself — the estate id as a terminated decimal (6589),
    /// `"0"` for send-to-agent-only (6591) and the blocked, trusted and allowed
    /// counts as terminated decimals (6592-6594) — and only then writes the ids,
    /// blocked first (6598-6602), then trusted (6604-6608), then allowed
    /// (6610-6614), each `UUID.GetBytes()`: 16 bytes (`UUID.cs` 512-518).
    ///
    /// Three blocked, four trusted and 244 allowed are 251 ids and **256
    /// parameter blocks**, and the matrix above cannot record that layout: its
    /// parameters are four bytes each, so 256 of them sit under the 1400-byte
    /// trigger and write one datagram whose count byte wraps (TB455). At 17 bytes
    /// a block the same 256 are 4,377 bytes and far past the trigger, so
    /// `Packet.ToBytesMultiple`'s 1200-byte budget shares them 69, 65, 65 and 57
    /// — the four datagrams
    /// `crates/ferroan-client/src/circuit_tests.rs`
    /// `an_estate_reply_of_251_ids_leaves_as_four_datagrams` now compares
    /// against, byte for byte, instead of deriving their share from the rule
    /// other rows witness.
    ///
    /// The ids are the three stored lists in the order 6598, 6604 and 6610 write
    /// them, so a transposed list or a dropped id changes the bytes; each
    /// datagram goes through `SendPacketData` with its own zero-coding, as every
    /// row above does.
    /// </summary>
    static (int Cases, int Datagrams) AddSenderShapedEstateReply(List<Fixture> list)
    {
        Load();
        TemplateMessage message = template.Single(item => item.Name == "EstateOwnerMessage");
        const int blocks = 5 + SenderBlocked + SenderTrusted + SenderAllowed;

        byte[][] wire = SplitDatagrams("EstateOwnerMessage", blocks, SenderParms(message, 0, 1, blocks));
        if (wire.Length != 4)
        {
            throw new InvalidOperationException(
                "the sender's 256 blocks: expected 4 datagrams, ToBytesMultiple wrote "
                + wire.Length);
        }

        for (int i = 0; i < wire.Length; i++)
        {
            if (wire[i].Length < 7 || wire[i].Length > 1400)
            {
                throw new InvalidOperationException(
                    "the sender's estate reply: a datagram of " + wire[i].Length
                    + " bytes is outside 7..1400");
            }

            JsonObject parms = SenderParms(message, i, wire.Length, blocks);
            JsonObject decodedNode = Codec.Decode("split", "datagram", wire[i], parms);
            if (Codec.IsError(decodedNode))
            {
                throw new InvalidOperationException(
                    "the sender's estate reply did not decode: " + parms.ToJsonString()
                    + " " + decodedNode.ToJsonString());
            }

            list.Add(new Fixture
            {
                Id = "split/EstateOwnerMessage-" + blocks + "-" + i,
                Family = "split",
                Format = "datagram",
                File = "split/EstateOwnerMessage-" + blocks + "-" + i + ".bin",
                Payload = wire[i],
                Decoded = decodedNode,
                Params = parms,
                RoundTrip = Codec.RoundTrips("split", "datagram", wire[i], parms),
            });
        }

        return (wire.Length, wire.Length);
    }

    /// <summary>
    /// One recorded case's parameters, and a fresh node every call: a
    /// <see cref="JsonObject"/> takes one parent, and the four datagrams of this
    /// case are four fixtures. The shape keys are what
    /// <see cref="FillSplitBlock"/> reads to fill the packet, so the same node
    /// serves the recording and the re-encoding <see cref="Codec.RoundTrips"/>
    /// runs against it.
    /// </summary>
    static JsonObject SenderParms(TemplateMessage message, int index, int datagrams, int blocks)
    {
        return new JsonObject
        {
            ["name"] = "EstateOwnerMessage",
            ["shape"] = SenderShape,
            ["method"] = SetExperience,
            ["estate"] = SenderEstateId,
            ["blocked"] = SenderBlocked,
            ["trusted"] = SenderTrusted,
            ["allowed"] = SenderAllowed,
            ["AgentID"] = SenderAgentId,
            ["SessionID"] = SenderSessionId,
            ["TransactionID"] = SenderTransactionId,
            ["Invoice"] = SenderInvoice,
            ["frequency"] = message.Frequency,
            ["number"] = (int)message.Number,
            ["blocks"] = blocks,
            ["index"] = index,
            ["datagrams"] = datagrams,
            ["zerocoded"] = message.Zerocoded,
        };
    }

    /// <summary>
    /// One parameter block of the sender's reply: the five the sender fills
    /// itself (6589-6594), then the blocked, trusted and allowed ids in the
    /// order it writes them (6598-6614).
    /// </summary>
    static byte[] SenderParameter(int index, JsonObject parms)
    {
        int blocked = parms["blocked"].GetValue<int>();
        int trusted = parms["trusted"].GetValue<int>();
        if (index < 5)
        {
            string[] text =
            {
                parms["estate"].GetValue<int>().ToString(CultureInfo.InvariantCulture),
                "0",
                blocked.ToString(CultureInfo.InvariantCulture),
                trusted.ToString(CultureInfo.InvariantCulture),
                parms["allowed"].GetValue<int>().ToString(CultureInfo.InvariantCulture),
            };
            return Utils.StringToBytes(text[index]);
        }

        int offset = index - 5;
        if (offset < blocked)
        {
            return StoredId(SenderBlockedFirst + offset).GetBytes();
        }

        offset -= blocked;
        if (offset < trusted)
        {
            return StoredId(SenderTrustedFirst + offset).GetBytes();
        }

        return StoredId(SenderAllowedFirst + offset - trusted).GetBytes();
    }

    /// <summary>
    /// One stored id: the 16 bytes `UUID.GetBytes()` answers for the value
    /// `Uuid::from_u128` carries in Rust, written here as the same 32
    /// hexadecimal digits. The text order is the byte order, which the split
    /// family's `IndexedId` already witnesses through its recorded datagrams.
    /// </summary>
    static UUID StoredId(int value)
    {
        return UUID.Parse(((ulong)value).ToString("x16", CultureInfo.InvariantCulture)
            .PadLeft(32, '0'));
    }

    /// <summary>
    /// The sentinel a header block's UUID field carries in the sender's reply,
    /// keyed by the template's own field name, and null where the reply leaves
    /// the field to the standard fill.
    /// </summary>
    static bool SenderId(JsonObject parms, string field, out UUID sentinel)
    {
        sentinel = default;
        if (parms is null)
        {
            return false;
        }

        var node = parms[field];
        if (node is null)
        {
            return false;
        }

        sentinel = UUID.Parse(node.GetValue<string>());
        return true;
    }
}