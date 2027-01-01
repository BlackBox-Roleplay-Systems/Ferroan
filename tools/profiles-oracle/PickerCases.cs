// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q920 (row P6.46): the datagrams the pinned `LLClientView.SendAvatarPickerReply`
// writes for a viewer's `AvatarPickerRequest` (26), and what the pinned inbound
// side makes of a `Data.Name` byte field.
//
// Every line number below is at the revision `docs/REFERENCES.md` records for
// `OpenSim-Tranquillity`; `MeasuredPin` reads that revision out of the checkout
// the assemblies were built from and refuses to record anything else.
//
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     3089-3094  `AvatarPickerReplyHeader`, the ten bytes every datagram opens with
//     3096-3160  `SendAvatarPickerReply`, the method under test
//     3098-3104  the buffer, the header copy, `m_agentId.ToBytes(data, 10)` and
//                `QueryID.ToBytes(data, 26)`, so the count byte at 42 sits directly
//                behind the query id and the record loop starts at 43
//     3106-3112  the zero-user arm: `data[42] = 0`, `DataLength` fixed at 43, one
//                send, return
//     3116-3135  one record: 16 id bytes, then `(byte)array.Length` and the array
//                for each name, the array copied whole only when its length is past
//                zero while `pos` advances by one for the length byte either way
//     3137-3152  the split: `pos >= LLUDPServer.MAXPAYLOAD - 120`, the count byte at
//                42, the send, and then — only while users remain — a fresh buffer
//                carrying nothing but the first 42 bytes
//     3154-3159  the trailing send, reached only when `count` is past zero
//     9527-9536  `HandleAvatarPickerRequest`, the inbound side, whose one statement
//                that matters is `Utils.BytesToString(querydata.Name)` at 9535
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs
//     238-239    `MTU = 1400` and `MAXPAYLOAD = 1200`, so the threshold at 3137 is
//                1080 and the split fires 320 bytes inside the MTU
//     896-910    the five-argument `SendUDPPacket`: `virtual`, and the only overload
//                with a `zerocode` parameter, which is what reaches `ZeroEncode`
//     912-922    the three-argument `SendUDPPacket` the picker calls: **not** virtual,
//                no `zerocode`, and the one that builds the `OutgoingPacket`, assigns
//                the resend delegate at 917-919 because the header is reliable, and
//                falls back to `SendPacketFinal` at 921
//     1077-1145  `SendPacketFinal`, `internal` and non-virtual: the only thing that
//                writes a socket, the only thing that writes a sequence number over
//                bytes 1-4, and the only thing that appends an ACK block
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs
//     60         `sealed`, which is why there is nothing to derive a capture from
//     66         `THROTTLE_CATEGORY_COUNT = 8`
//     91         `public readonly IPEndPoint RemoteEndPoint`
//     156        `private readonly DoubleLocklessQueue<OutgoingPacket>[] m_packetOutboxes`
//     226-236    the constructor that fills those outboxes, one queue per category
//     513-528    `EnqueueOutgoing`: queues when `(int)category` is inside the array,
//                answers false otherwise
//     802-828    `DoubleLocklessQueue<T>`, FIFO behind `LocklessQueue<T>`
//   Source/OpenSim.Region.ClientStack.LindenUDP/OpenSimUDPBase.cs
//     69-71      the buffer pool and its cursor, which starts at -1 and so hands out
//                nothing until a buffer is freed — which this route never frees
//     149-167    `GetNewUDPBuffer` and `PooledBufferSize`, the allocation `Data` is
//   Source/OpenSim.Region.ClientStack.LindenUDP/OutgoingPacket.cs
//     42-72      the seven public fields the queues hold
//   Source/OpenSim.Framework/IPeople.cs 32-44 (`UserData`, every field public and
//     settable), LocklessQueue.cs 29-95, ThrottleOutPacketType.cs 30-48 (`Task = 4`)
//   crates/ferroan-protocol/message_template.msg 559-575: `AvatarPickerReply Low 28
//     Trusted Unencoded` at 563, `AgentData Single` at 565-568 and `Data Variable`
//     at 569-574. `Unencoded` is why this fixture carries plain bytes only.
//
// The seam. `botprofile` overrides `LLUDPServer.SendPacket` (687-709), which is
// `virtual`. The picker does not go through it: it calls the three-argument
// `SendUDPPacket` (912-922), which is not virtual, and `LLUDPClient` is sealed
// (60), so no override exists on that path. What the three-argument method does
// instead is hand the buffer to `LLUDPClient.EnqueueOutgoing` (513-528) and call
// `SendPacketFinal` (1077) only when that answers false. `EnqueueOutgoing` queues
// whenever `(int)category` is inside `m_packetOutboxes` — a field the constructor
// fills at 231 and an instance made without one leaves null, which would throw at
// 517 — and the picker's category is `ThrottleOutPacketType.Task`, 4, inside the
// `THROTTLE_CATEGORY_COUNT` (66) the array is sized by. So the capture gives the
// client a real array of real `DoubleLocklessQueue<OutgoingPacket>`s, every
// datagram is queued in order and `SendPacketFinal` never runs: no socket is
// opened, no sequence number is written over bytes 1-4, no ACK block is appended,
// no buffer is freed and no `TickCount` is taken. The bytes recorded are the ones
// `SendUDPPacket` was handed, which is the same cut `BotProfileCases.Wire` (361)
// makes and the reason `sequence_number` is 0 on every datagram here rather than
// the client's own counter.
//
// `Drain` below is the same read `tools/compressed-split-oracle/Program.cs`
// 445-465 (`TaskDatagrams`) already makes of that field: reflect on
// `m_packetOutboxes`, take the `(int)ThrottleOutPacketType.Task` slot, `Dequeue`
// `OutgoingPacket`s off it and check `DataLength` against `Data.Length` before
// copying. That oracle is a different recording — `ProcessEntityUpdates`' stored
// boxes at Pin9 `41f18f983bb`, which never calls `SendAvatarPickerReply` — so the
// drain is borrowed from it and nothing else is. The two differences are that this
// one reads every category rather than only Task, and keeps the `OutgoingPacket`
// as well as the bytes, because the throttle type and the sequence number are part
// of what this recording is for.
//
// The client, the view and the server are all made without their constructors:
// `LLUDPServer`'s opens a listener and measures the clock twice, `LLUDPClient`'s
// needs a circuit code and a throttle client, and `LLClientView`'s needs a scene
// and a circuit manager. `SendAvatarPickerReply` reads `m_udpClient.RemoteEndPoint`
// (3098 and 3144), `m_agentId` (3103), `m_udpServer` (3110, 3141, 3158) and
// `m_udpClient` (the same three) and nothing else of the three, so those four are
// set and read back, and `SetField` names a field that has moved rather than
// letting a scenario fail later.
//
// The ids, the names and the endpoint are synthetic test values, per AGENTS.md
// section 4: the viewer is the nil-ish id `botprofile` uses, the query ids and the
// user ids are counter-filled placeholders that name nobody, and the endpoint is
// an RFC 5737 documentation address. Nothing here comes from a grid, and no
// captured traffic is involved — the bytes are built by the pinned method from
// values this file invents.
//
// `Utils.StringToBytes` and `Utils.BytesToString` are OpenMetaverse's, and the
// package carries no source in the pin, so as everywhere else in this README they
// are read only by running them. The `name_arrays` and `bytes_to_string` tables
// are that running: one row per shape the picker's own calls can be handed, each
// recording what came back and, for the rows that come back as an exception, the
// exception. The `overloads` table names which signature each call at 3121, 3128
// and 9535 binds to, because the package has more than one and the binding is not
// visible from the pin.

using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

// Q953: `System.Globalization` carries a `RegionInfo` of its own, which collides with the
// one the probe region is built from. The alias keeps the pin's type the simple name.
using RegionInfo = OpenSim.Framework.RegionInfo;

/// <summary>
/// The datagrams the pinned <c>LLClientView.SendAvatarPickerReply</c> writes for a
/// viewer's <c>AvatarPickerRequest</c> (26), measured at the revision
/// <c>docs/REFERENCES.md</c> records.
/// </summary>
public static class PickerCases
{
    /// <summary>The synthetic viewer whose id goes out at offset 10 (LLClientView.cs 3103).</summary>
    static readonly UUID Viewer = UUID.Parse("00000000-0000-0000-0000-0000000000aa");

    /// <summary>An RFC 5737 documentation address standing in for the viewer's endpoint.</summary>
    static readonly IPEndPoint Remote = new(IPAddress.Parse("192.0.2.7"), 54616);

    /// <summary>
    /// The ten bytes <c>AvatarPickerReplyHeader</c> (LLClientView.cs 3089-3094) holds,
    /// read out of the assembly rather than copied: flags, four zero sequence bytes,
    /// the extra byte and the id <c>ff ff 00 1c</c>.
    /// </summary>
    static readonly byte[] HeaderLiteral =
        (byte[])Field(typeof(LLClientView), "AvatarPickerReplyHeader", instance: false).GetValue(null);

    /// <summary>The viewer's id as <c>UUID.ToBytes</c> writes it, for the offset-10 check.</summary>
    static readonly byte[] ViewerBytes = ToBytes(Viewer);

    /// <summary>The first 42 bytes of a datagram: the header, the two ids and nothing else.</summary>
    const int Prefix = 42;

    /// <summary>Where the count byte sits, and where the first record starts (3108, 3114).</summary>
    const int CountOffset = 42;

    /// <summary>
    /// The sixteen cases: the zero-user arm, the ordinary record, the four name shapes
    /// whose arrays are not ordinary ASCII, the three split positions, the count byte
    /// over 300 users and the one name wider than the buffer.
    /// </summary>
    public static int Run()
    {
        // The recorded names carry code points outside ASCII and outside the BMP, so
        // stdout is UTF-8 whatever the locale says it is; the fixture is compared
        // byte for byte between runs and a console that re-encoded would not match.
        Console.OutputEncoding = new UTF8Encoding(false);

        string pin = MeasuredPin();

        var cases = new JsonArray
        {
            Case("zero-users",
                 "LLClientView.cs 3106-3112, the zero-user arm: `data[42] = 0` is written "
                 + "by hand at 3108, `buf.DataLength` is fixed at 43 at 3109 and the single "
                 + "send at 3110 is the arm's own, so the record loop at 3116-3153 and the "
                 + "trailing send at 3154-3159 never run.",
                 1, []),

            Case("one-user-ascii",
                 "LLClientView.cs 3114-3135 and 3154-3159, the ordinary path: one record of "
                 + "16 id bytes plus a length byte and the array for each name, the split test "
                 + "at 3137 false at pos 59, and the trailing send the `count > 0` test at 3154 "
                 + "reaches. The count byte at 42 is 1.",
                 2, [User(1, "Resident", "Example")]),

            Case("empty-first-name",
                 "LLClientView.cs 3121-3127 with `tmp.Length == 0`: the length byte at 3122 is "
                 + "0, the `if` at 3123 is false so the `BlockCopy` at 3125 does not run and "
                 + "`pos` still advances by one for the byte, and the second name's record at "
                 + "3128-3134 is untouched.",
                 3, [User(2, "", "Example")]),

            Case("empty-last-name",
                 "LLClientView.cs 3128-3134 with `tmp.Length == 0`, the same zero-length arm for "
                 + "the second name, with a first name that is not empty so the two halves of "
                 + "the record cannot be read for one another.",
                 4, [User(3, "Resident", "")]),

            Case("both-names-empty",
                 "LLClientView.cs 3122 and 3129 both writing 0, and 3123 and 3130 both false: "
                 + "the smallest record this method can write, 18 bytes, which is what decides "
                 + "how many users fit in one datagram before the split at 3137 fires.",
                 5, [User(4, "", "")]),

            Case("multi-byte-utf8-name",
                 "LLClientView.cs 3121 and 3128 through the package's UTF-8 encoder: `Éclair` "
                 + "is seven bytes and `日本語` is nine, so the length bytes at 3122 and 3129 are "
                 + "8 and 10 and the arrays copied at 3125 and 3132 are wider than the names are "
                 + "long in code units.",
                 6, [User(5, "Éclair", "日本語")]),

            Case("astral-name",
                 "LLClientView.cs 3121 with a code point outside the BMP: U+1F600 is two UTF-16 "
                 + "code units and four UTF-8 bytes, so the array at 3125 is five bytes including "
                 + "its terminator and the length byte at 3122 is 5, not the name's one code "
                 + "unit pair.",
                 7, [User(6, "\U0001F600", "x")]),

            Case("name-array-255",
                 "LLClientView.cs 3122 with `tmp.Length == 255`: `(byte)255` is 255, so the "
                 + "length byte is still the array's own length, the `BlockCopy` at 3125 copies "
                 + "all of it and the record is 273 bytes. This is the width the count byte can "
                 + "still represent.",
                 8, [User(7, Repeat('a', 254), "")]),

            Case("name-array-256-count-wraps",
                 "LLClientView.cs 3122 with `tmp.Length == 256`: `(byte)256` is 0, so the length "
                 + "byte says zero while `if (tmp.Length > 0)` at 3123 is true and the "
                 + "`BlockCopy` at 3125 still copies all 256 bytes and advances `pos` by 256. The "
                 + "datagram therefore carries a 256-byte name behind a length byte of 0 and is "
                 + "317 bytes long — 43 of header and ids, 16 of user id, 1 for this length byte, "
                 + "256 of name, and 1 for the empty last name's. Recorded as the pin writes it; "
                 + "nothing here repairs it.",
                 9, [User(8, Repeat('a', 255), "")]),

            Case("embedded-nul-name",
                 "LLClientView.cs 3121 with a name whose second code unit is U+0000: the encoder "
                 + "copies up to the NUL and drops the terminator into the last slot, so the array "
                 + "is `61 00 00 00`, the length byte at 3122 is 4 — four bytes for a one-letter "
                 + "name — and the `BlockCopy` at 3125 moves all four.",
                 10, [User(9, "a\0b", "")]),

            Case("trailing-nul-name",
                 "LLClientView.cs 3121 with a name ending in U+0000: the count takes the trailing "
                 + "NUL out of both the byte count and the source length, so the array is `61 00`, "
                 + "the length byte at 3122 is 2 and the `BlockCopy` at 3125 moves two bytes. The "
                 + "embedded-NUL case above is the other half of the same rule.",
                 11, [User(10, "a\0", "")]),

            Case("nul-only-name",
                 "LLClientView.cs 3121 with a name that is one NUL: the count comes back 0 and the "
                 + "encoder returns the shared empty array, so `if (tmp.Length > 0)` at 3123 is "
                 + "false and the record is 16 id bytes plus two zero length bytes, 18 in all — "
                 + "the size of `both-names-empty` from a name that is not empty at all.",
                 12, [User(11, "\0", "")]),

            Case("split-after-the-twenty-sixth-user",
                 "LLClientView.cs 3137-3152 with users left. Every record is 40 bytes, so `pos` "
                 + "reaches 1083 at the 26th user (index 25), past the `MAXPAYLOAD - 120` = 1080 "
                 + "threshold at 3137: the count byte at 42 is set to 26 at 3139, the datagram is "
                 + "1083 bytes at 3140-3141, `u < users.Count - 1` at 3142 is true so a fresh "
                 + "buffer is taken at 3144 and given nothing but the first 42 bytes at 3146, and "
                 + "the 27th user goes out alone at 3156-3158 as 83 bytes with a count of 1.",
                 13, Fixed(27)),

            Case("split-on-the-last-user",
                 "LLClientView.cs 3137-3152 with no users left. The same 26 records fill `pos` to "
                 + "1083 and the split fires at the last index, so `u < users.Count - 1` at 3142 "
                 + "is false, no fresh buffer is taken, `count` is reset to 0 at 3151 and the "
                 + "`count > 0` test at 3154 is false: one datagram of 1083 bytes and no second "
                 + "one, which is the shape the case above differs from.",
                 14, Fixed(26)),

            Case("three-hundred-users",
                 "LLClientView.cs 3137-3141 five times and 3154-3159 once, over 300 users whose "
                 + "two names are both empty and whose records are therefore the 18-byte minimum: "
                 + "the split fires at indices 57, 115, 173, 231 and 289, each datagram 1087 bytes "
                 + "with a count of 58, and the last ten users go out alone at 223 bytes with a "
                 + "count of 10. The largest count byte any datagram carries is 58, so `data[42] = "
                 + "(byte)count` at 3139 and 3156 cannot reach 256 through this route: 58 records "
                 + "already put `pos` past 1080, and the split always fires first.",
                 15, Empty(300)),

            Case("name-wider-than-the-buffer",
                 "LLClientView.cs 3121 and 3125 with a name of 4100 code units. The one-argument "
                 + "`StringToBytes` is uncapped, so the array is 4101 bytes, the length byte at "
                 + "3122 is `(byte)4101` = 5, and the `BlockCopy` at 3125 asks for 4101 bytes at "
                 + "offset 60 of a buffer whose `Data` is `OpenSimUDPBase.PooledBufferSize` long, "
                 + "the width `constants.pooled_buffer_size` records. 60 + 4101 is past it, and "
                 + "nothing between the viewer's request and this copy bounds the name: the flush "
                 + "test at 3137 runs only after a whole record, so it cannot catch a record that "
                 + "is itself too wide. This case records either the bytes the pin writes or the "
                 + "exception it raises; the mode catches it and carries on.",
                 16, [User(12, Repeat('a', 4100), "")]),
        };

        Console.WriteLine(new JsonObject
        {
            ["pin"] = pin,
            ["pin_source"] =
                "`git rev-parse HEAD` of the checkout the assembly's FerroanRef metadata names, "
                + "required to equal the revision docs/REFERENCES.md records for the "
                + "`OpenSim-Tranquillity` row and to be a clean checkout",
            ["runtime"] = RuntimeInformation.FrameworkDescription,
            ["openmetaverse"] = typeof(Utils).Assembly.GetName().Version?.ToString(),
            ["template"] = new JsonObject
            {
                ["packet"] = "AvatarPickerReply",
                ["id"] = 28,
                ["priority"] = "Low",
                ["trust"] = "Trusted",
                ["encoding"] = "Unencoded",
                ["reliability"] = "reliable",
                ["comment"] = "List of names to select a person",
                ["source"] = "crates/ferroan-protocol/message_template.msg 559-575",
                ["declaration"] = "message_template.msg 563: `AvatarPickerReply Low 28 Trusted Unencoded`",
                ["agent_data"] = "message_template.msg 565-568: Single, AgentID LLUUID, QueryID LLUUID",
                ["data"] = "message_template.msg 569-574: Variable, AvatarID LLUUID, FirstName Variable 1, LastName Variable 1",
                ["why_plain_bytes_only"] =
                    "`Unencoded` is why this fixture carries no zero-coded form. The picker calls "
                    + "the three-argument `LLUDPServer.SendUDPPacket` (912-922), which has no "
                    + "`zerocode` parameter and so never reaches `ZeroEncode`; only the "
                    + "five-argument overload at 896-910 does, at 900. The plain datagram is "
                    + "therefore the whole of what goes out, and `zerocoded` is false on every "
                    + "row below.",
            },
            ["sender"] = "LLClientView.SendAvatarPickerReply (LLClientView.cs 3096-3160)",
            ["header_literal"] = "LLClientView.cs 3089-3094 (AvatarPickerReplyHeader)",
            ["header_literal_hex"] = Hex(HeaderLiteral),
            ["inbound"] = "LLClientView.HandleAvatarPickerRequest (LLClientView.cs 9527-9536)",
            ["inbound_call"] = "LLClientView.cs 9535: `Utils.BytesToString(querydata.Name)`, handed to `OnAvatarPickerRequest` at 9534",
            ["seam"] =
                "LLClientView.cs 3110, 3141 and 3158 call the three-argument "
                + "`LLUDPServer.SendUDPPacket` (LLUDPServer.cs 912-922), which is not virtual, so "
                + "it cannot be overridden the way `botprofile` overrides `SendPacket` (687-709) "
                + "and `LLUDPClient` is sealed (60). The capture fills "
                + "`LLUDPClient.m_packetOutboxes` (156) the way the constructor does at 226-236, "
                + "so `EnqueueOutgoing` (513-528) answers true for `ThrottleOutPacketType.Task` "
                + "and `SendPacketFinal` (1077) never runs: no socket, no sequence number over "
                + "bytes 1-4, no ACK block, no buffer freed and no `TickCount` taken. Every "
                + "datagram below is what `SendUDPPacket` was handed, read back off the queues in "
                + "the order they were filled.",
            ["constants"] = new JsonObject
            {
                ["maxpayload"] = Constant(typeof(LLUDPServer), "MAXPAYLOAD"),
                ["mtu"] = Constant(typeof(LLUDPServer), "MTU"),
                ["split_margin"] = 120,
                ["split_threshold"] = Constant(typeof(LLUDPServer), "MAXPAYLOAD") - 120,
                ["split_threshold_source"] = "LLClientView.cs 3137: `pos >= LLUDPServer.MAXPAYLOAD - 120`",
                ["pooled_buffer_size"] = Constant(typeof(OpenSimUDPBase), "PooledBufferSize"),
                ["throttle_categories"] = (int)Field(typeof(LLUDPClient), "THROTTLE_CATEGORY_COUNT", instance: false).GetValue(null),
                ["category"] = ThrottleOutPacketType.Task.ToString(),
                ["category_value"] = (int)ThrottleOutPacketType.Task,
                ["header_bytes"] = HeaderLiteral.Length,
                ["agent_id_offset"] = 10,
                ["query_id_offset"] = 26,
                ["count_offset"] = CountOffset,
                ["record_start"] = CountOffset + 1,
            },
            ["viewer"] = Lower(Viewer),
            ["remote_end_point"] = Remote.ToString(),
            ["synthetic_values"] =
                "Every id, name and address in this fixture is invented by PickerCases.cs and "
                + "names nobody: the viewer is the nil-ish id `botprofile` uses, the query ids and "
                + "the user ids are counter-filled placeholders, and the endpoint is an RFC 5737 "
                + "documentation address. No captured traffic and no grid account is involved.",
            ["cases"] = cases,
            ["search"] = PeopleSearch(),
            ["name_arrays"] = NameArrays(),
            ["bytes_to_string"] = BytesToString(),
            ["overloads"] = new JsonObject
            {
                ["string_to_bytes"] = Overloads("StringToBytes"),
                ["bytes_to_string"] = Overloads("BytesToString"),
                ["bound_at_3121_and_3128"] = "Utils.StringToBytes(user.FirstName) and (user.LastName), LLClientView.cs 3121 and 3128",
                ["bound_at_9535"] = "Utils.BytesToString(querydata.Name), LLClientView.cs 9535",
            },
        }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));

        return 0;
    }

    /// <summary>
    /// One case, run end to end through the pinned method with the datagrams it queued
    /// read back off the client's outboxes.
    /// </summary>
    static JsonObject Case(string name, string why, int queryNumber, List<UserData> users)
    {
        // The client, made without its constructor (which needs a circuit code and a
        // throttle client) and then given the one field the send path reads: the
        // outbox array, filled the way LLUDPClient.cs 226-236 fills it.
        LLUDPClient client = (LLUDPClient)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPClient));
        FillOutboxes(client);
        SetField(client, "RemoteEndPoint", Remote);

        // The server is never called: `SendUDPPacket` is not virtual, and the instance
        // exists only so `m_udpServer` is not null when 3110, 3141 and 3158 read it.
        LLClientView view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetField(view, "m_agentId", Viewer);
        SetField(view, "m_udpServer", RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer)));
        SetField(view, "m_udpClient", client);

        UUID queryId = Query(queryNumber);
        string threw = null;
        try
        {
            view.SendAvatarPickerReply(queryId, users);
        }
        catch (Exception error)
        {
            // A case that crashes records the crash. `name-wider-than-the-buffer` is
            // the one expected to, and the mode carries on regardless.
            threw = error.GetType().Name + ": " + error.Message;
        }

        List<Queued> sent = Drain(client);
        string prefix = sent.Count > 0 ? PrefixHex(sent[0].Datagram) : null;

        var datagrams = new JsonArray();
        for (int index = 0; index < sent.Count; index++)
        {
            datagrams.Add(Row(index, sent[index], prefix, queryId));
        }

        var rows = new JsonArray();
        foreach (UserData user in users)
        {
            rows.Add(new JsonObject
            {
                ["id"] = Lower(user.Id),
                ["first"] = user.FirstName,
                ["last"] = user.LastName,
                ["first_hex"] = Hex(Encoding.UTF8.GetBytes(user.FirstName)),
                ["last_hex"] = Hex(Encoding.UTF8.GetBytes(user.LastName)),
            });
        }

        return new JsonObject
        {
            ["name"] = name,
            ["why"] = why,
            ["query_id"] = Lower(queryId),
            ["user_count"] = users.Count,
            ["users"] = rows,
            ["datagram_count"] = sent.Count,
            ["datagrams"] = datagrams,
            ["threw"] = threw,
        };
    }

    /// <summary>
    /// One queued datagram, field by field. The offsets are the ones
    /// <c>SendAvatarPickerReply</c> writes to: the header at 0-9, <c>m_agentId</c> at
    /// 10-25, <c>QueryID</c> at 26-41 and the count at 42.
    /// </summary>
    static JsonObject Row(int index, Queued queued, string firstPrefix, UUID queryId)
    {
        OutgoingPacket packet = queued.Packet;
        byte[] data = queued.Datagram;
        int length = data.Length;
        string prefix = PrefixHex(data);

        var row = new JsonObject
        {
            ["index"] = index,
            ["type"] = "AvatarPickerReply",
            ["type_id"] = ((uint)data[6] << 24) | ((uint)data[7] << 16) | ((uint)data[8] << 8) | data[9],
            ["type_id_hex"] = Hex(data, 6, 4),
            ["zerocoded"] = (data[0] & Helpers.MSG_ZEROCODED) != 0,
            ["hex"] = Hex(data, 0, length),
            ["len"] = length,
            ["data_capacity"] = packet.Buffer.Data.Length,
            ["flags"] = data[0],
            ["flags_reliable"] = (data[0] & Helpers.MSG_RELIABLE) != 0,
            ["flags_zerocoded"] = (data[0] & Helpers.MSG_ZEROCODED) != 0,
            ["sequence_hex"] = Hex(data, 1, 4),
            ["sequence_number"] = packet.SequenceNumber,
            ["extra"] = data[5],
            ["agent_id"] = Lower(Viewer),
            ["agent_id_hex"] = Hex(data, 10, 16),
            ["agent_id_matches"] = Hex(ViewerBytes) == Hex(data, 10, 16),
            ["query_id"] = Lower(queryId),
            ["query_id_hex"] = Hex(data, 26, 16),
            ["query_id_matches"] = Hex(ToBytes(queryId)) == Hex(data, 26, 16),
            ["count_offset"] = CountOffset,
            ["count"] = data[CountOffset],
            ["category"] = packet.Category.ToString(),
            ["category_value"] = (int)packet.Category,
            ["resend_count"] = packet.ResendCount,
            ["unacked_method_assigned"] = packet.UnackedMethod is not null,
            ["remote_end_point"] = packet.Buffer.RemoteEndPoint?.ToString() ?? "",
            ["prefix42_hex"] = prefix,
            ["header_literal_matches"] = prefix.StartsWith(Hex(HeaderLiteral), StringComparison.Ordinal),
        };

        // Only the datagrams after the first have anything to match, and a first
        // datagram "matching itself" would be a true statement carrying no evidence.
        if (index > 0)
        {
            row["prefix_matches_first"] = prefix == firstPrefix;
        }

        return row;
    }

    /// <summary>The first 42 bytes, or the whole datagram when it is shorter than that.</summary>
    static string PrefixHex(byte[] data) => Hex(data, 0, Math.Min(Prefix, data.Length));

    /// <summary>
    /// The name shapes the picker's own calls at 3121 and 3128 can be handed, each
    /// one run through <c>Utils.StringToBytes</c> on its own so the array the
    /// length byte at 3122 counts is visible apart from the datagram it lands in.
    /// </summary>
    static JsonArray NameArrays()
    {
        var rows = new JsonArray
        {
            NameArray("empty", "The name `empty-first-name` and `empty-last-name` use: the encoder answers its shared empty array, so the length byte at 3122 is 0 and the `if` at 3123 is false.", ""),
            NameArray("plain-ascii", "The name `one-user-ascii` uses for its first name: eight bytes, seven letters and a terminator.", "Example"),
            NameArray("multi-byte-utf8", "Two bytes to a code unit for the accented E: seven bytes and a terminator, against six code units.", "Éclair"),
            NameArray("multi-byte-utf8-cjk", "Three bytes to a code unit: nine bytes and a terminator against three code units.", "日本語"),
            NameArray("astral", "Two code units and four UTF-8 bytes for U+1F600, so five bytes and a terminator.", "\U0001F600"),
            NameArray("array-255", "The width at which `(byte)tmp.Length` at 3122 still reports the array's own length: 254 letters, 255 bytes.", Repeat('a', 254)),
            NameArray("array-256-count-wraps", "One byte past it: 255 letters, 256 bytes, and `(byte)256` is 0 — the length byte the picker writes for a name this wide says zero while the `BlockCopy` at 3125 still copies all 256.", Repeat('a', 255)),
            NameArray("array-2001-count-wraps", "A width between the two above: 2001 bytes, and `(byte)2001` is 209. The array is built without complaint at any width; what it is copied into is the question `name-wider-than-the-buffer` asks.", Repeat('a', 2000)),
            NameArray("embedded-nul", "A NUL in the middle: the encoder stops at it and the terminator lands in the last slot, so four bytes for one letter.", "a\0b"),
            NameArray("trailing-nul", "A NUL at the end: the count takes it out of both the byte count and the source length, so two bytes for one letter.", "a\0"),
            NameArray("nul-only", "A name that is one NUL: the count comes back 0 and the encoder returns the empty array, so a name that is not empty produces no bytes at all.", "\0"),
            NameArray("two-nuls", "Two NULs: only the trailing one is taken out of the count, so the array is one zero byte and its terminator.", "\0\0"),
            NameArray("lone-high-surrogate", "One unpaired high surrogate as the whole name. The count walks out of the loop with `nbytes` still 0 and `lastc` still 0, so the trailing-NUL rule at the end of `osUTF8GetBytesCount` (`UtilsConversions.cs` 2439-2443, the file `bytes_to_string`'s line numbers name) takes it to -1, `nbytes == 0` at 1982 is false and `new byte[nbytes + 1]` at 1984 is a zero-length array that `dstarray[nbytes]` at 1986 then indexes at -1.", "\uD800"),
            NameArray("text-then-lone-high-surrogate", "The same surrogate with a letter in front of it: `lastc` is no longer 0, so the count is not decremented, the copy loop stops at the surrogate and the array is the letter plus its terminator. The surrogate is dropped without a trace.", "a\uD800"),
        };

        return rows;
    }

    /// <summary>One row of <c>name_arrays</c>: the array, its length and the byte at 3122.</summary>
    static JsonObject NameArray(string name, string why, string text)
    {
        byte[] bytes = null;
        string threw = null;
        try
        {
            bytes = Utils.StringToBytes(text);
        }
        catch (Exception error)
        {
            threw = error.GetType().Name + ": " + error.Message;
        }

        // Every row carries the same three keys, and a row that threw carries null
        // in them rather than missing them, the way `BotProfileCases.cs` 286 leaves
        // `threw` on the five scenarios that did not throw.
        JsonNode outHex = null;
        JsonNode outLength = null;
        JsonNode countByte = null;
        if (bytes is not null)
        {
            outHex = Hex(bytes);
            outLength = bytes.Length;
            countByte = (byte)bytes.Length;
        }

        return new JsonObject
        {
            ["name"] = name,
            ["why"] = why,
            ["input_units"] = text.Length,
            ["input_bytes"] = Encoding.UTF8.GetByteCount(text),
            ["input_utf8_hex"] = Hex(Encoding.UTF8.GetBytes(text)),
            ["out_hex"] = outHex,
            ["out_len"] = outLength,
            ["count_byte"] = countByte,
            ["threw"] = threw,
        };
    }

    /// <summary>
    /// The inbound half: what <c>Utils.BytesToString</c> at LLClientView.cs 9535 makes
    /// of a <c>Data.Name</c> field, over the shapes a viewer can put in one. The row
    /// set is the outbound table's inverse plus the two the picker's own calls never
    /// produce, so the two directions can be read against each other.
    /// </summary>
    static JsonArray BytesToString()
    {
        return new JsonArray
        {
            Inbound("empty-array", "A zero-length field: the guard at `UtilsConversions.cs` 1896 answers `string.Empty` without looking at a byte. Every line number in this table is `OpenMetaverse.Types/UtilsConversions.cs` at the `libopenmetaverse` revision `docs/REFERENCES.md` records for the OpenMetaverse build Tranquillity ships, not `LLClientView.cs`.", []),
            Inbound("single-nul", "A field that is one NUL: the last byte is 0, so the test at 1898 is true and the decode at 1899 takes one byte, and the answer is empty.", [0x00]),
            Inbound("two-nuls", "Two NULs: one is stripped and one survives, so the answer is a single U+0000 — the strip is exactly one byte, not a terminator scan.", [0x00, 0x00]),
            Inbound("nul-terminated", "The ordinary form: `61 00` reads back as one letter.", [0x61, 0x00]),
            Inbound("unterminated", "No terminator at all: the test at 1898 is false, so the decode at 1901 takes the whole field, and a field the viewer did not terminate still reads.", [0x61, 0x62]),
            Inbound("embedded-nul", "A NUL in the middle: only the last byte is stripped, so the embedded one survives into the answer as U+0000 and the query the picker hands on carries it.", [0x61, 0x00, 0x62, 0x00]),
            Inbound("multi-byte-utf8", "The outbound table's `Éclair` read back: seven bytes and a terminator.", [0xC3, 0xA9, 0x63, 0x6C, 0x61, 0x69, 0x72, 0x00]),
            Inbound("astral", "The outbound table's U+1F600 read back: four bytes and a terminator.", [0xF0, 0x9F, 0x98, 0x80, 0x00]),
            Inbound("invalid-utf8", "Two bytes no UTF-8 decoder accepts: the `Encoding.UTF8.GetString` at 1899 replaces each with U+FFFD rather than throwing, so the query the picker hands on carries two replacement characters and no record of what was sent.", [0xFF, 0xFE, 0x00]),
            Inbound("truncated-sequence", "A lead byte followed by something that is not a continuation: one replacement character for the lead and the rest decoded on its own.", [0xC3, 0x28, 0x00]),
            Inbound("truncated-sequence-unterminated", "The same lead byte with no terminator: the test at 1898 is false and the decode at 1901 is the one taken, and the answer is still one replacement character.", [0xC3]),
            Inbound("the-255-byte-array", "The outbound `array-255` row read back: 254 letters behind a terminator, which is the widest field whose length byte the picker's cast at 3122 can still report.", Concat(Repeat('a', 254), [0x00])),
            Inbound("the-256-byte-array", "The outbound `array-256-count-wraps` row read back: 255 letters behind a terminator. The field is intact and decodes intact — it is the length byte the picker writes for it, not the bytes, that is wrong.", Concat(Repeat('a', 255), [0x00])),
        };
    }

    /// <summary>One row of <c>bytes_to_string</c>: the field, the string, and its bytes.</summary>
    static JsonObject Inbound(string name, string why, byte[] field)
    {
        string text = null;
        string threw = null;
        try
        {
            text = Utils.BytesToString(field);
        }
        catch (Exception error)
        {
            threw = error.GetType().Name + ": " + error.Message;
        }

        JsonNode units = null;
        JsonNode textHex = null;
        if (text is not null)
        {
            units = text.Length;
            textHex = Hex(Encoding.UTF8.GetBytes(text));
        }

        return new JsonObject
        {
            ["name"] = name,
            ["why"] = why,
            ["field_hex"] = Hex(field),
            ["field_len"] = field.Length,
            ["text"] = text,
            ["text_units"] = units,
            ["text_hex"] = textHex,
            ["threw"] = threw,
        };
    }

    /// <summary>
    /// Every public static overload the package declares under one name, sorted, so
    /// the fixture names the signature a call binds to and the order cannot move
    /// between runs.
    /// </summary>
    static JsonArray Overloads(string name)
    {
        var texts = new List<string>();
        foreach (MethodInfo method in typeof(Utils).GetMethods(BindingFlags.Public | BindingFlags.Static))
        {
            if (method.Name != name)
            {
                continue;
            }

            var parameters = new List<string>();
            foreach (ParameterInfo parameter in method.GetParameters())
            {
                parameters.Add(parameter.ParameterType.ToString());
            }

            texts.Add(method.ReturnType + " " + name + "(" + string.Join(", ", parameters) + ")");
        }

        texts.Sort(StringComparer.Ordinal);
        var found = new JsonArray();
        foreach (string text in texts)
        {
            found.Add(text);
        }

        return found;
    }

    /// <summary>Twenty-seven users of 40-byte records, for the split that has users left.</summary>
    static List<UserData> Fixed(int count) => Users(count, i => User(i, Repeat('a', 10), Repeat('b', 10)));

    /// <summary>Three hundred users of 18-byte records, for the count byte.</summary>
    static List<UserData> Empty(int count) => Users(count, i => User(i, "", ""));

    static List<UserData> Users(int count, Func<int, UserData> make)
    {
        var users = new List<UserData>(count);
        for (int index = 0; index < count; index++)
        {
            users.Add(make(index));
        }

        return users;
    }

    /// <summary>One synthetic user, with a synthetic id.</summary>
    static UserData User(int index, string first, string last) => new()
    {
        Id = Placeholder(2, index),
        FirstName = first,
        LastName = last,
    };

    /// <summary>The synthetic query id case <paramref name="number"/> asks with.</summary>
    static UUID Query(int number) => Placeholder(3, number);

    /// <summary>
    /// A counter-filled placeholder id: <paramref name="family"/> picks the block and
    /// <paramref name="number"/> the value inside it, so users, queries and the viewer
    /// cannot be mistaken for one another and no id names anybody.
    /// </summary>
    static UUID Placeholder(int family, int number)
    {
        char digit = "23456789"[family - 2];
        string text = new string(digit, 8) + "-" + new string(digit, 4) + "-" + new string(digit, 4) + "-"
            + new string(digit, 4) + "-" + number.ToString("x12", System.Globalization.CultureInfo.InvariantCulture);
        return UUID.Parse(text);
    }

    static byte[] ToBytes(UUID value)
    {
        byte[] bytes = new byte[16];
        value.ToBytes(bytes, 0);
        return bytes;
    }

    static byte[] Concat(string text, byte[] tail)
    {
        byte[] head = Encoding.UTF8.GetBytes(text);
        byte[] all = new byte[head.Length + tail.Length];
        Buffer.BlockCopy(head, 0, all, 0, head.Length);
        Buffer.BlockCopy(tail, 0, all, head.Length, tail.Length);
        return all;
    }

    /// <summary>
    /// Give a client made without its constructor the outbox array its own
    /// constructor fills at LLUDPClient.cs 226-236, so <c>EnqueueOutgoing</c> (513)
    /// queues the picker's datagrams and <c>SendPacketFinal</c> (921) is never
    /// reached. The array's length and element type are read off the field rather
    /// than assumed.
    /// </summary>
    static void FillOutboxes(LLUDPClient client)
    {
        FieldInfo outboxes = Field(typeof(LLUDPClient), "m_packetOutboxes", instance: true);
        int categories = (int)Field(typeof(LLUDPClient), "THROTTLE_CATEGORY_COUNT", instance: false).GetValue(null);

        Type element = outboxes.FieldType.GetElementType()
            ?? throw new InvalidOperationException("LLUDPClient.m_packetOutboxes is not an array");

        Array boxes = Array.CreateInstance(element, categories);
        for (int index = 0; index < categories; index++)
        {
            boxes.SetValue(Activator.CreateInstance(element), index);
        }

        outboxes.SetValue(client, boxes);
    }

    /// <summary>
    /// One datagram off a queue: the <c>OutgoingPacket</c> the pin built, and its bytes
    /// copied out of the buffer while the buffer is still the one that was sent. The
    /// copy is what <c>tools/compressed-split-oracle/Program.cs</c> 455-461 does, and
    /// the length check against <c>Data.Length</c> at 457-459 is the same one, so a
    /// <c>DataLength</c> the pin never set cannot turn into a slice past the end.
    /// </summary>
    /// <param name="Packet">The queued packet, for the category, the sequence number and the resend count.</param>
    /// <param name="Datagram">Its bytes, <c>0..DataLength</c>.</param>
    readonly record struct Queued(OutgoingPacket Packet, byte[] Datagram);

    /// <summary>
    /// Every datagram the client queued, in the order it queued them. The queues are
    /// read by category index, and a category that holds nothing contributes nothing,
    /// so the order is the send order for one category — which is all the picker
    /// writes to, every segment of it under <c>ThrottleOutPacketType.Task</c>.
    /// </summary>
    static List<Queued> Drain(LLUDPClient client)
    {
        Array boxes = (Array)Field(typeof(LLUDPClient), "m_packetOutboxes", instance: true).GetValue(client);
        var sent = new List<Queued>();

        foreach (object queue in boxes)
        {
            if (queue is null)
            {
                continue;
            }

            MethodInfo dequeue = queue.GetType().GetMethod("Dequeue");
            if (dequeue is null)
            {
                throw new InvalidOperationException($"{queue.GetType().FullName} has no Dequeue");
            }

            while (true)
            {
                object[] arguments = [null];
                if (!(bool)dequeue.Invoke(queue, arguments))
                {
                    break;
                }

                OutgoingPacket packet = (OutgoingPacket)arguments[0];
                UDPPacketBuffer buffer = packet.Buffer;
                int length = buffer.DataLength;
                if (length < 0 || length > buffer.Data.Length)
                {
                    throw new InvalidOperationException(
                        $"a queued datagram is {length} bytes in a {buffer.Data.Length}-byte buffer");
                }

                byte[] copy = new byte[length];
                Buffer.BlockCopy(buffer.Data, 0, copy, 0, length);
                sent.Add(new Queued(packet, copy));
            }
        }

        return sent;
    }

    /// <summary>
    /// The revision this run measured: the HEAD of the checkout the assemblies were
    /// built from, which must be the one <c>docs/REFERENCES.md</c> records and must
    /// be clean. A pin move, a dirty checkout or a build against the shared
    /// reference root all fail here rather than recording a revision they did not
    /// run against.
    /// </summary>
    static string MeasuredPin()
    {
        string want = ReferencePins.Revision("OpenSim-Tranquillity");

        string root = Assembly.GetEntryAssembly()?
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        if (string.IsNullOrEmpty(root))
        {
            throw new InvalidOperationException(
                "picker: the assembly carries no FerroanRef metadata; build it from tools/profiles-oracle/ProfilesOracle.csproj");
        }

        if (!Path.IsPathFullyQualified(root))
        {
            throw new InvalidOperationException("picker: the reference root " + root + " is not an absolute path");
        }

        string checkout = Path.Combine(root, "OpenSim-Tranquillity");
        string head = Git(checkout, "rev-parse", "HEAD");
        if (head != want)
        {
            throw new InvalidOperationException(
                $"pin mismatch: the assemblies were built against {checkout} at {head}, which is not the revision docs/REFERENCES.md records ({want})");
        }

        if (Git(checkout, "status", "--porcelain").Length != 0)
        {
            throw new InvalidOperationException($"the checkout the assemblies were built from is dirty: {checkout}");
        }

        return head;
    }

    static string Git(string path, params string[] arguments)
    {
        var start = new ProcessStartInfo("git")
        {
            WorkingDirectory = path,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        foreach (string argument in arguments)
        {
            start.ArgumentList.Add(argument);
        }

        using Process process = Process.Start(start);
        string output = process.StandardOutput.ReadToEnd();
        string error = process.StandardError.ReadToEnd();
        if (!process.WaitForExit(60_000))
        {
            process.Kill(entireProcessTree: true);
            throw new InvalidOperationException($"git {string.Join(' ', arguments)} in {path} did not finish");
        }

        if (process.ExitCode != 0)
        {
            throw new InvalidOperationException($"git {string.Join(' ', arguments)} in {path} failed: {error.Trim()}");
        }

        return output.Trim();
    }

    /// <summary>A constant or static readonly field, read rather than copied.</summary>
    static int Constant(Type type, string name) =>
        Convert.ToInt32(Field(type, name, instance: false).GetValue(null));

    static FieldInfo Field(Type type, string name, bool instance)
    {
        FieldInfo field = type.GetField(
            name,
            (instance ? BindingFlags.Instance : BindingFlags.Static) | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
        {
            throw new InvalidOperationException($"{type.FullName} has no field {name}");
        }

        return field;
    }

    /// <summary>
    /// Set one field of an instance made without its constructor, reading the value
    /// back so a field name that has moved fails here and not later — the discipline
    /// <c>BotProfileCases.cs</c> 456-475 uses, and the reason a pin rename shows up
    /// as one clear failure rather than a wrong byte.
    /// </summary>
    static void SetField(object target, string name, object value)
    {
        FieldInfo field = Field(target.GetType(), name, instance: true);
        field.SetValue(target, value);

        object stored = field.GetValue(target);
        if (!ReferenceEquals(stored, value) && !Equals(stored, value))
        {
            throw new InvalidOperationException($"{target.GetType().FullName}.{name} did not take the value given");
        }
    }

    static string Lower(UUID value) => value.ToString().ToLowerInvariant();

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    static string Hex(byte[] bytes, int offset, int length) => Convert.ToHexString(bytes, offset, length).ToLowerInvariant();

    static string Repeat(char value, int count) => new(value, count);

    // ---------------------------------------------------------------------------
    // Q953: the search behind the list
    // ---------------------------------------------------------------------------
    //
    // The sixteen cases above hand `SendAvatarPickerReply` a list and record the bytes.
    // Nothing above records where the list comes from. This section does: the same
    // capture, driven from the other end, by the pinned handler over accounts and a name
    // cache this file builds.
    //
    // What runs is the pin's own code and nothing else — `Initialise` (95-104),
    // `AddRegion` (121-136), `RegionLoaded` (150-163), `EventManager_OnNewClient`
    // (194-199), `HandleAvatarPickerRequest` (240-247), `GetUserData` (276-323) and, for
    // the hypergrid rows, `HGUserManagementModule.AddAdditionalUsers` (64-155). What the
    // probe supplies is the three things a region would: a scene, an account service and
    // the name cache, and the last of them is filled directly rather than through a
    // login, because a login needs a frame, a presence and an agent service.
    //
    // Two stubs are needed and both are named in the recording. `Init` (1344-1354) ends
    // in `RegisterConsoleCmds` (1356-1378), which writes through `MainConsole.Instance`,
    // a static the stock host installs and a fixture is not; `tools/set-home-oracle`
    // stubs the same override for the same reason and this file does the same. And the
    // account service is a recording stub, so the lookup the pin makes is a row rather
    // than a call to a grid.
    //
    // The handler is reached the way the region reaches it. `AddRegion` (134) subscribes
    // `EventManager_OnNewClient` to the scene's `OnNewClient`, that method (196) subscribes
    // `HandleAvatarPickerRequest` to the client's `OnAvatarPickerRequest`, and
    // `LLClientView.HandleAvatarPickerRequest` (9527-9536) invokes the latter at 9534. So
    // the probe raises `scene.EventManager.TriggerOnNewClient` (EventManager.cs 1317, which
    // is public and catches per delegate), reads the view's own delegate back, and invokes
    // it with the same four arguments 9534 passes. A module that never subscribed leaves
    // that delegate null and nothing is invoked: the silence is the absence of a call, not
    // an empty answer, and the recording says which of the two it saw.

    /// <summary>
    /// The scope the probe region carries. <c>RegionLoaded</c> (150-163) copies
    /// <c>s.RegionInfo.ScopeID</c> into the module's private <c>m_scopeID</c> (68) when it
    /// is not zero, and that is the scope the account lookup is given at 287.
    /// </summary>
    static readonly UUID Scope = Placeholder(4, 1);

    /// <summary>The probe region's own id, which the search never reads.</summary>
    static readonly UUID ProbeRegionId = Placeholder(4, 2);

    /// <summary>The id the loopback agent service answers a <c>get_uuid</c> call with.</summary>
    static readonly UUID AnsweredId = Placeholder(5, 1);

    /// <summary>
    /// The grid the probe region belongs to, handed to <c>GridInfo</c> as its
    /// <c>defaultURI</c> (372, used at 391-393). It has to be an address that resolves:
    /// <c>GridInfo</c>'s constructor tests <c>m_gateKeeperURL.IsResolvedHost</c> at 401-405
    /// and throws otherwise, so a documentation domain would end the run rather than seed a
    /// grid. It is not the loopback stub's address, so <c>GridInfo.IsLocalGrid</c>
    /// (633-642) answers 0 for it and <c>CheckUrl</c> (249-255) takes <c>AddUser</c>'s remote
    /// branch (1201-1209) rather than its local one.
    /// </summary>
    static readonly string GridHome = "http://127.0.0.1:8002/";

    /// <summary>
    /// How long the probe marks a URL bad for: <c>BADURLEXPIRE * 1000</c>, the figure
    /// <c>UserManagementModule.cs</c> 866 and 938 pass when a home URL fails, with
    /// <c>BADURLEXPIRE</c> itself <c>2 * 60</c> at 46. The gate at
    /// <c>HGUserManagementModule.cs</c> 128 reads only whether the key is present, so the
    /// length is not what the case measures.
    /// </summary>
    const int BADURL_EXPIRE_MS = 120000;

    /// <summary>
    /// The ports the three remote-leg cases bind, one each, fixed. The fixture is committed and
    /// two consecutive runs of it are compared whole, and the port is carried by the query, by the
    /// URL the leg builds, by the bad-URL key, by the last name of the entry the leg caches, by the
    /// request lines the stub keeps and by the bytes of the reply datagram — so a run that took an
    /// ephemeral port from the operating system would write a different file every time and a diff
    /// against the committed one would say nothing. A port already in use fails the run with the
    /// port named rather than being worked around: a fixture regenerated around a moving number is
    /// not the fixture the Rust side reads. The remedy is the constant below, and the range is
    /// away from the ports this host's other services hold.
    /// </summary>
    const int STUB_PORT_BAD_URL = 38081;

    /// <summary>The port of the case whose stub answers a UUID. See <see cref="STUB_PORT_BAD_URL"/>.</summary>
    const int STUB_PORT_ANSWERED = 38082;

    /// <summary>The port of the case whose stub answers a fault. See <see cref="STUB_PORT_BAD_URL"/>.</summary>
    const int STUB_PORT_FAULT = 38083;

    /// <summary>
    /// One entry the probe puts in the pin's name cache before the search runs.
    /// </summary>
    /// <param name="Id">The cache key, and the id the reply would carry.</param>
    /// <param name="First">The first name as seeded. The search lower-cases it at 317.</param>
    /// <param name="Last">The last name as seeded. A hypergrid resident's is <c>@domain</c>.</param>
    /// <param name="ExpiryMs">
    /// Handed to <c>ExpiringCacheOS.Add(key, val, expireMS)</c> (179-199) as it is. Zero
    /// takes the <c>else</c> at 187 and stamps the entry <c>int.MinValue</c>, which is what
    /// the pin's own <c>NOEXPIRE</c> (47) means and what <c>AddSystemUser</c> (1147),
    /// <c>AddNPCUser</c> (1162) and the unknown-creator path (1303) write; 1800000 is the
    /// literal the arrival paths pass (469, 514, 534 and seven more), a stamp thirty minutes
    /// ahead. Anything between is raised to the cache's own interval by the clamp at 184.
    /// </param>
    /// <param name="Unknown">Seeds <c>IsUnknownUser</c>, which 315 skips.</param>
    /// <param name="Local">Seeds <c>IsLocal</c>, which the search carries into the reply and does not test.</param>
    /// <param name="Expired">
    /// Rewrites the stamp <c>Add</c> just wrote so that it has already passed. The clamp at
    /// ExpiringCacheOS.cs 184 raises any positive <c>expireMS</c> to the cache's own interval,
    /// so on the module's 120000 ms cache no argument to <c>Add</c> can produce an entry whose
    /// deadline is behind it: the deadline is written into <c>m_expireControl</c> directly, a
    /// second before now, which is the state a real region reaches when its timer has not run
    /// for two minutes. <c>Purge</c> (117) collects such a key and <c>Values</c> (356-371) goes
    /// on returning it, so this is the expired-but-not-yet-purged entry the case file is asked
    /// for, and the only way to seed one. Both halves of 117 have to hold at once and a cache two
    /// milliseconds old cannot hold them together, so the write waits for the cache's own clock to
    /// pass a second first; see <c>ExpireBefore</c>.
    /// </param>
    sealed record Seed(UUID Id, string First, string Last, int ExpiryMs, bool Unknown = false, bool Local = true, bool Expired = false);

    /// <summary>One synthetic cache entry, with a synthetic id from its own block.</summary>
    static Seed Cached(int index, string first, string last, int expiryMs = 1800000, bool unknown = false, bool local = true, bool expired = false) =>
        new(Placeholder(8, index), first, last, expiryMs, unknown, local, expired);

    /// <summary>One account row the stub answers with, with a synthetic id.</summary>
    static UserAccount Account(int index, string first, string last, bool localToGrid = true) => new()
    {
        PrincipalID = Placeholder(7, index),
        FirstName = first,
        LastName = last,
        LocalToGrid = localToGrid,
    };

    /// <summary>
    /// One search case: the module class, the ini it is initialised from, what the account
    /// service answers, what the cache holds and the query the viewer sends.
    /// </summary>
    /// <param name="Module">`basic` or `hg`, for <c>UserManagementModule</c> and <c>HGUserManagementModule</c>.</param>
    /// <param name="Key">The value of the ini's <c>UserManagementModule</c> key, or null when the section carries no such key.</param>
    /// <param name="Section">Whether the ini carries a <c>[Modules]</c> section at all.</param>
    /// <param name="Initialise">
    /// Run <c>Initialise</c> for real, which is the only way <c>m_Enabled</c> is ever set
    /// and the only way the cache gains the two system users <c>Init</c> adds. The other
    /// rows write the field instead, so that a case's answer is about its own seeds alone.
    /// </param>
    /// <param name="NoScene">Skip <c>AddRegion</c>, leaving <c>m_Scenes</c> empty.</param>
    /// <param name="NoAccounts">Register no account service, so <c>RegionLoaded</c> leaves <c>m_userAccountService</c> null.</param>
    /// <param name="BadUrl">A URL to put in <c>WebUtil.GlobalExpiringBadURLs</c> before the run, and to take out after it.</param>
    /// <param name="Remote">Start the loopback agent service and substitute its port for <c>{port}</c> in the query.</param>
    /// <param name="StubPort">Which of the three fixed ports <see cref="STUB_PORT_BAD_URL"/> names the stub binds.</param>
    /// <param name="RemoteAnswers">What the stub answers; null makes it answer a fault instead.</param>
    /// <param name="PurgeAfter">
    /// Call <c>ExpiringCacheOS.Purge</c> once the answer and <c>cache_after</c> are recorded, and
    /// write what is left into <c>cache_after_purge</c>. The search has already been answered by
    /// then, so the sweep cannot change the row's witness; it says only what a sweep would do to
    /// the stamps the row carries. No case that does not set it pays for the call.
    /// </param>
    sealed record SearchCase(
        string Name,
        string Why,
        string Module = "basic",
        string Key = "BasicUserManagementModule",
        bool Section = true,
        bool Initialise = false,
        bool NoScene = false,
        bool NoAccounts = false,
        int QueryNumber = 1,
        string Query = "",
        List<UserAccount> Accounts = null,
        List<Seed> Cache = null,
        string BadUrl = null,
        bool Remote = false,
        string RemoteAnswers = null,
        bool PurgeAfter = false,
        int StubPort = 0);

    /// <summary>
    /// A recording <c>IUserAccountService</c>. The search's own call is written down with
    /// the scope and the query it was given; the other eight members are written down too
    /// and answer the neutral value, so a lookup the pin makes somewhere this file does
    /// not expect arrives as a row rather than as an absent one.
    /// </summary>
    sealed class ProbeAccounts : IUserAccountService
    {
        public ProbeAccounts(List<UserAccount> rows) => Rows = rows;

        /// <summary>What <c>GetUserAccounts(scopeID, query)</c> answers, which a case sets before it runs.</summary>
        public List<UserAccount> Rows { get; set; }

        /// <summary>Every <c>GetUserAccounts(scopeID, query)</c>, in order.</summary>
        public List<(string Scope, string Query)> Lookups { get; } = [];

        /// <summary>Every other member's call, in order.</summary>
        public List<string> Calls { get; } = [];

        public List<UserAccount> GetUserAccounts(UUID scopeID, string query)
        {
            Lookups.Add((Lower(scopeID), query));
            return Rows;
        }

        public List<UserAccount> GetUserAccounts(UUID scopeID, List<string> IDs)
        {
            Calls.Add($"GetUserAccounts(scope {Lower(scopeID)}, {IDs.Count} ids)");
            return [];
        }

        public List<UserAccount> GetUserAccountsWhere(UUID scopeID, string where)
        {
            Calls.Add($"GetUserAccountsWhere {Lower(scopeID)} {CodePoints(where)}");
            return [];
        }

        public UserAccount GetUserAccount(UUID scopeID, UUID userID)
        {
            Calls.Add($"GetUserAccount {Lower(scopeID)} {Lower(userID)}");
            return null;
        }

        public UserAccount GetUserAccount(UUID scopeID, string FirstName, string LastName)
        {
            Calls.Add($"GetUserAccount {Lower(scopeID)} {FirstName} {LastName}");
            return null;
        }

        public UserAccount GetUserAccount(UUID scopeID, string Email)
        {
            Calls.Add($"GetUserAccount {Lower(scopeID)} {Email}");
            return null;
        }

        public bool SetDisplayName(UUID agentID, string displayName)
        {
            Calls.Add($"SetDisplayName {Lower(agentID)} {displayName}");
            return false;
        }

        public bool StoreUserAccount(UserAccount data)
        {
            Calls.Add($"StoreUserAccount {Lower(data.PrincipalID)}");
            return false;
        }

        public void InvalidateCache(UUID userID) => Calls.Add($"InvalidateCache {Lower(userID)}");
    }

    /// <summary>
    /// The pin's module with only its console registration stubbed out, for the reason
    /// <c>Init</c> gives above and <c>tools/set-home-oracle/Program.cs</c> 104-110 records.
    /// <c>Name</c> is not overridden, so the gate at 97-98 still compares against the
    /// pin's own strings.
    /// </summary>
    sealed class ProbeModule : UserManagementModule
    {
        protected override void RegisterConsoleCmds() { }
    }

    /// <summary>The hypergrid module, stubbed the same way.</summary>
    sealed class ProbeHGModule : HGUserManagementModule
    {
        protected override void RegisterConsoleCmds() { }
    }

    /// <summary>
    /// The lightweight scene <c>Scene(RegionInfo)</c> (1243-1279) builds, which carries a
    /// real <c>EventManager</c> (1275) and a real module-interface table and nothing else:
    /// no frame, no presence, no physics, no map.
    /// </summary>
    sealed class ProbeScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// <summary>
    /// A loopback stand-in for another grid's agent service. The pin builds a
    /// <c>UserAgentServiceConnector</c> over <c>"http://" + words[1]</c>
    /// (HGUserManagementModule.cs 111-127) and posts a <c>get_uuid</c> call to it
    /// (UserAgentServiceConnector.cs 538-558, whose <c>CallServer</c> at 151-182 posts
    /// through <c>XmlRpcRequest.Send</c> with a ten-second timeout). This answers that call
    /// on the loopback interface and keeps every body it was sent, so the recording carries
    /// what the pin asks without a packet leaving the machine.
    /// <para>
    /// <c>HttpListener</c> will not take port zero, and the port is fixed rather than asked
    /// for, for the reason <see cref="STUB_PORT_BAD_URL"/> gives. A port already in use is a
    /// failure of the run and not something to route around.
    /// The serving thread is a background thread and is joined before the mode ends, so a
    /// listener that will not stop cannot hang the run.
    /// </para>
    /// </summary>
    sealed class AgentStub : IDisposable
    {
        readonly HttpListener listener = new();
        readonly Thread thread;
        readonly string answer;

        /// <summary>Every request body, in the order they arrived.</summary>
        public List<string> Bodies { get; } = [];

        /// <summary>Every request line, in the order they arrived.</summary>
        public List<string> Requests { get; } = [];

        /// <summary>The URL the pin was given, host and port included.</summary>
        public string Url { get; }

        public int Port { get; }

        /// <summary>What went wrong serving, if anything did. A stopped listener is not.</summary>
        public string Failure { get; private set; }

        /// <summary>Whether the serving thread had ended by the time <c>Dispose</c> returned.</summary>
        public bool Joined { get; private set; }

        /// <summary>
        /// Whether a request is still wanted. <c>Dispose</c> clears it before it stops the
        /// listener, because stopping makes <c>GetContext</c> throw and the exception reaches
        /// the thread after <c>IsListening</c> has already gone false: a filter that read the
        /// listener's own state would let that exception escape the thread and take the
        /// process with it.
        /// </summary>
        volatile bool listening = true;

        public AgentStub(int port, string answer)
        {
            this.answer = answer;
            Port = port;
            Url = $"http://127.0.0.1:{Port}/";
            listener.Prefixes.Add(Url);
            try
            {
                listener.Start();
            }
            catch (Exception error)
            {
                throw new InvalidOperationException(
                    $"the agent-service stub could not bind {Url}: {error.GetType().Name}: {error.Message}. "
                    + $"The port is one of the three fixed in PickerCases.cs (STUB_PORT_BAD_URL, STUB_PORT_ANSWERED, "
                    + $"STUB_PORT_FAULT); if something on this host holds it, change that constant and regenerate "
                    + $"the fixture, because the fixture is compared whole and cannot carry a moving port.",
                    error);
            }

            thread = new Thread(Serve) { IsBackground = true };
            thread.Start();
        }

        void Serve()
        {
            try
            {
                while (listening)
                {
                    HttpListenerContext context = listener.GetContext();
                    Bodies.Add(new StreamReader(context.Request.InputStream, Encoding.UTF8).ReadToEnd());
                    Requests.Add(context.Request.HttpMethod + " " + context.Request.Url);
                    byte[] reply = Encoding.UTF8.GetBytes(answer is null ? Fault() : Response(answer));
                    context.Response.ContentType = "text/xml";
                    context.Response.OutputStream.Write(reply, 0, reply.Length);
                    context.Response.Close();
                }
            }
            catch (Exception error)
            {
                // Only a failure while a request was still wanted is a failure of the stub;
                // the one `Dispose` provokes is how this thread is meant to end.
                if (listening)
                {
                    Failure = error.GetType().Name + ": " + error.Message;
                }
            }
        }

        /// <summary>A <c>methodResponse</c> carrying a struct with the one member <c>GetUUID</c> reads (546-556).</summary>
        static string Response(string uuid) =>
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value><struct>"
            + "<member><name>UUID</name><value><string>" + uuid + "</string></value></member>"
            + "</struct></value></param></params></methodResponse>";

        /// <summary>A <c>methodResponse</c> carrying a fault, which <c>CallServer</c> (171-173) turns into a throw.</summary>
        static string Fault() =>
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><fault><value><struct>"
            + "<member><name>faultCode</name><value><int>404</int></value></member>"
            + "<member><name>faultString</name><value><string>no such user</string></value></member>"
            + "</struct></value></fault></methodResponse>";

        public void Dispose()
        {
            // Cleared first: `Stop` makes `GetContext` throw on the serving thread, and that
            // thread has to read this flag rather than the listener's state to tell the end
            // of its life from a failure.
            listening = false;
            try
            {
                listener.Stop();
            }
            catch (Exception error)
            {
                Failure ??= error.GetType().Name + ": " + error.Message;
            }

            thread.Join(10000);
            Joined = !thread.IsAlive;
            if (!Joined)
            {
                // The thread is a background one, so the mode would still end; saying so here
                // is what keeps a listener that will not stop from passing as a clean run.
                Failure ??= "the serving thread was still alive after the join";
            }

            listener.Close();
        }
    }

    /// <summary>
    /// The ini the probe hands <c>Initialise</c>. Nini's <c>Configs[name]</c> answers null
    /// for a section the ini does not carry, which is TB427: the pin dereferences it at 97
    /// without testing it and tests the *result* at 98, so a region ini with no
    /// <c>[Modules]</c> section raises a <c>NullReferenceException</c> out of module
    /// loading rather than declining to load this one.
    /// </summary>
    static IConfigSource Config(bool section, string key)
    {
        var config = new IniConfigSource();
        if (section)
        {
            IConfig modules = config.AddConfig("Modules");
            if (key is not null)
            {
                modules.Set("UserManagementModule", key);
            }
        }

        return config;
    }

    /// <summary>
    /// The scene and the account service one case runs over.
    /// <para>
    /// <c>SceneGridInfo</c> is set because <c>AddRegion</c> (121-136) takes the module's
    /// <c>m_thisGridInfo</c> from it at 130-131 and <c>AddUser</c> (1165-1219) dereferences
    /// that field through <c>CheckUrl</c> (249-255) at 1190. A real region's full
    /// <c>Scene</c> constructor builds it at Scene.cs 948; the lightweight one at 1243 does
    /// not, so a probe that left it null would raise a <c>NullReferenceException</c> out of
    /// <c>AddUser</c> instead of measuring the branch it means to measure.
    /// </para>
    /// </summary>
    static (ProbeScene Scene, ProbeAccounts Accounts) Probe(IConfigSource config)
    {
        var info = new RegionInfo { RegionName = "Fixture", RegionID = ProbeRegionId, ScopeID = Scope };
        var scene = new ProbeScene(info, config) { SceneGridInfo = new GridInfo(config, GridHome) };
        return (scene, new ProbeAccounts([]));
    }

    /// <summary>
    /// The pin's own expiry constants, read off the fields rather than transcribed, because every
    /// <c>stamp_ms</c> in this block is one of them plus an elapsed figure and a bare number means
    /// nothing without the constant it came from.
    /// </summary>
    static JsonObject ExpiryConstants()
    {
        var rows = new JsonObject();
        foreach (string name in new[]
                 {
                     "NOEXPIRE", "BADURLEXPIRE", "LOCALEXPIRE", "HGEXPIRE", "BADEXPIRE", "BADHGEXPIRE",
                 })
        {
            rows[name] = Constant(typeof(UserManagementModule), name);
        }

        return rows;
    }

    /// <summary>The pin's name cache, read off the field rather than rebuilt.</summary>
    static ExpiringCacheOS<UUID, UserData> CacheOf(UserManagementModule module) =>
        (ExpiringCacheOS<UUID, UserData>)Field(typeof(UserManagementModule), "m_userCacheByID", instance: true).GetValue(module);

    /// <summary>The stamps <c>ExpiringCacheOS</c> holds, keyed by id.</summary>
    static JsonArray Stamps(ExpiringCacheOS<UUID, UserData> cache)
    {
        var control = (Dictionary<UUID, int>)
            Field(typeof(ExpiringCacheOS<UUID, UserData>), "m_expireControl", instance: true).GetValue(cache);
        var rows = new JsonArray();
        foreach (KeyValuePair<UUID, int> pair in control)
        {
            rows.Add(new JsonObject { ["id"] = Lower(pair.Key), ["stamp_ms"] = pair.Value });
        }

        return rows;
    }

    /// <summary>Whether the cache has armed its purge timer, which <c>CheckTimer</c> (65-68) does on the first add.</summary>
    static bool Armed(ExpiringCacheOS<UUID, UserData> cache) =>
        Field(typeof(ExpiringCacheOS<UUID, UserData>), "m_purgeTimer", instance: true).GetValue(cache) is not null;

    /// <summary>The cache's own interval, read off the field: 120000 for the module's (UserManagementModule.cs 65).</summary>
    static int Interval(ExpiringCacheOS<UUID, UserData> cache) =>
        (int)Field(typeof(ExpiringCacheOS<UUID, UserData>), "m_expire", instance: true).GetValue(cache);

    /// <summary>
    /// The counter a stamp is compared against: milliseconds since the cache was constructed
    /// (ExpiringCacheOS.cs 43 and 52, read the same way at 112 and 185), not the wall clock.
    /// </summary>
    static int ElapsedOf(ExpiringCacheOS<UUID, UserData> cache)
    {
        double start = (double)Field(typeof(ExpiringCacheOS<UUID, UserData>), "m_startTS", instance: true).GetValue(cache);
        return (int)(Util.GetTimeStampMS() - start);
    }

    /// <summary>
    /// The stamp the cache's control table holds for an id, or null when it holds none.
    /// </summary>
    static int? StampOf(ExpiringCacheOS<UUID, UserData> cache, UUID id)
    {
        var control = (Dictionary<UUID, int>)
            Field(typeof(ExpiringCacheOS<UUID, UserData>), "m_expireControl", instance: true).GetValue(cache);
        return control.TryGetValue(id, out int stamp) ? stamp : null;
    }

    /// <summary>
    /// Write one entry's stamp a millisecond behind the cache's clock, and return the stamp and
    /// the elapsed figure it was read against. This is the one place the probe writes the control
    /// table directly rather than going through <c>Add</c>.
    /// <para>
    /// It has to, because <c>Add</c>'s clamp at 184 raises any positive expiry to the cache's own
    /// interval: on the module's 120000 ms cache no argument produces a stamp already behind the
    /// run, and on a cache at the 500 ms floor the smallest positive deadline is the whole interval.
    /// A past-due positive stamp can therefore only be planted.
    /// </para>
    /// <para>
    /// Both halves of the condition at 117 have to hold at once — the stamp greater than zero
    /// *and* past it — and <c>now</c> is the elapsed figure, so a cache less than two milliseconds
    /// old cannot hold them: <c>now - 1</c> would be zero or negative, and 117's first half leaves
    /// both, however long the region runs. The wait is part of the measurement and not a
    /// convenience. It stops at two milliseconds and no further, which is what keeps it out of the
    /// way of a cache built at the floor: that cache's own timer fires at 500, so a wait of a
    /// second would let the timer take the entry before the row's explicit <c>Purge</c> was asked
    /// to. The bound is ten seconds of waiting and the wait throws rather than recording a
    /// figure the clock never reached.
    /// </para>
    /// </summary>
    static (int Stamp, int Now) ExpireBefore(ExpiringCacheOS<UUID, UserData> cache, UUID id)
    {
        const int StepMs = 1;
        const int BoundMs = 10_000;

        int now = ElapsedOf(cache);
        int waited = 0;
        while (now < 2)
        {
            if (waited >= BoundMs)
            {
                throw new InvalidOperationException(
                    $"the cache's clock reached {now} ms in {waited} ms of waiting, so no positive deadline can be "
                    + "behind it and the expired-entry figure would not be measured");
            }

            Thread.Sleep(StepMs);
            waited += StepMs;
            now = ElapsedOf(cache);
        }

        var control = (Dictionary<UUID, int>)
            Field(typeof(ExpiringCacheOS<UUID, UserData>), "m_expireControl", instance: true).GetValue(cache);
        control[id] = now - 1;
        return ((int)control[id], now);
    }

    /// <summary>Run the pin's own <c>Purge</c> (101-144), the way its timer does.</summary>
    static void Sweep(ExpiringCacheOS<UUID, UserData> cache)
    {
        MethodInfo purge = typeof(ExpiringCacheOS<UUID, UserData>)
            .GetMethod("Purge", BindingFlags.Instance | BindingFlags.NonPublic);
        purge.Invoke(cache, new object[] { null });
    }

    /// <summary>Whether the scene's <c>OnNewClient</c> has a subscriber, which is what <c>AddRegion</c> (134) leaves behind.</summary>
    static bool SceneSubscribed(ProbeScene scene) =>
        Field(typeof(EventManager), "OnNewClient", instance: true).GetValue(scene.EventManager) is not null;

    /// <summary>The module's scene list, for the guard at 278.</summary>
    static int ScenesOf(UserManagementModule module) =>
        ((List<Scene>)Field(typeof(UserManagementModule), "m_Scenes", instance: true).GetValue(module)).Count;

    /// <summary>The module's private scope, which <c>RegionLoaded</c> (161-162) sets from the scene.</summary>
    static UUID ScopeOf(UserManagementModule module) =>
        (UUID)Field(typeof(UserManagementModule), "m_scopeID", instance: true).GetValue(module);

    /// <summary>The string's code points, so two spellings of one letter are tellable apart.</summary>
    static string CodePoints(string text) =>
        string.Join(' ', text.EnumerateRunes().Select(rune => "U+" + rune.Value.ToString("X4")));

    /// <summary>
    /// One search case, run end to end: the module built, the scene and cache filled, the
    /// scene's <c>OnNewClient</c> raised, the view's <c>OnAvatarPickerRequest</c> read back
    /// and invoked if it has a subscriber, and the datagrams read off the same capture the
    /// sixteen cases above use.
    /// </summary>
    static JsonObject SearchRow(SearchCase c)
    {
        IConfigSource config = Config(c.Section, c.Key);
        (ProbeScene scene, ProbeAccounts accounts) = Probe(config);
        if (!c.NoAccounts)
        {
            scene.RegisterModuleInterface<IUserAccountService>(accounts);
        }

        UserManagementModule module = c.Module == "hg" ? new ProbeHGModule() : new ProbeModule();

        string threw = null;
        if (c.Initialise)
        {
            try
            {
                module.Initialise(config);
            }
            catch (Exception error)
            {
                threw = error.GetType().Name + ": " + error.Message;
            }
        }
        else
        {
            // Written rather than initialised, so the cache holds this case's seeds alone
            // and not the two system users `Init` (1346-1347) adds. `AddRegion` (122) and
            // `RegionLoaded` (152) both test this field, and the search itself does not.
            Field(typeof(UserManagementModule), "m_Enabled", instance: true).SetValue(module, true);
        }

        string addThrew = null;
        if (!c.NoScene)
        {
            try
            {
                module.AddRegion(scene);
            }
            catch (Exception error)
            {
                addThrew = error.GetType().Name + ": " + error.Message;
            }
        }

        module.RegionLoaded(scene);

        var cache = CacheOf(module);
        JsonArray expired = new();
        foreach (Seed seed in c.Cache ?? [])
        {
            cache.Add(seed.Id, new UserData
            {
                Id = seed.Id,
                FirstName = seed.First,
                LastName = seed.Last,
                IsLocal = seed.Local,
                IsUnknownUser = seed.Unknown,
                HasGridUserTried = true,
            }, seed.ExpiryMs);

            if (seed.Expired)
            {
                int given = StampOf(cache, seed.Id) ?? 0;
                (int written, int now) = ExpireBefore(cache, seed.Id);
                expired.Add(new JsonObject
                {
                    ["id"] = Lower(seed.Id),
                    ["first"] = seed.First,
                    ["expiry_ms_given"] = seed.ExpiryMs,
                    ["stamp_after_add"] = given,
                    ["stamp_written"] = written,
                    ["now_ms"] = now,
                    // The two halves of the condition at ExpiringCacheOS.cs 117, read off the
                    // figures this row carries rather than asserted.
                    ["stamp_is_positive"] = written > 0,
                    ["stamp_is_behind_now"] = written < now,
                });
            }
        }

        bool armedAfterSeed = Armed(cache);
        JsonArray stamps = Stamps(cache);

        AgentStub stub = null;
        string query = c.Query;
        if (c.Remote)
        {
            stub = new AgentStub(c.StubPort, c.RemoteAnswers);
            query = query.Replace("{port}", stub.Port.ToString(CultureInfo.InvariantCulture));
        }

        // Seeded after the stub, because the gate at HGUserManagementModule.cs 128 tests
        // the URL the remote leg would build — lower-cased at 127, and without the trailing
        // slash `setServiceURL` (UserAgentServiceConnector.cs 88-90) appends — so a case
        // that wants the gate to fire seeds the stub's own address through `{url}`.
        string badUrl = null;
        if (c.BadUrl is not null)
        {
            badUrl = (stub is null ? c.BadUrl : c.BadUrl.Replace("{url}", stub.Url.TrimEnd('/'))).ToLowerInvariant();
            WebUtil.GlobalExpiringBadURLs.Add(badUrl, BADURL_EXPIRE_MS);
        }

        JsonArray badUrlsBefore = null;
        if (badUrl is not null)
        {
            badUrlsBefore = new JsonArray { badUrl };
        }

        accounts.Rows = c.Accounts ?? [];
        UUID queryId = Query(c.QueryNumber);
        (LLUDPClient client, LLClientView view) = Capture();

        // The region's own chain: the scene raises `OnNewClient`, the module subscribes
        // the view's `OnAvatarPickerRequest`, and 9534 invokes it.
        scene.EventManager.TriggerOnNewClient(view);
        Delegate handler = (Delegate)Field(typeof(LLClientView), "OnAvatarPickerRequest", instance: true).GetValue(view);
        string chain = handler is null
            ? null
            : string.Join(" + ", handler.GetInvocationList()
                .Select(step => step.Method.DeclaringType?.Name + "." + step.Method.Name));

        string handleThrew = null;
        if (handler is not null)
        {
            try
            {
                handler.DynamicInvoke(view, Viewer, queryId, query);
            }
            catch (Exception error)
            {
                handleThrew = error.GetType().Name + ": " + error.Message;
            }
        }

        List<Queued> sent = Drain(client);
        int handlerLookups = accounts.Lookups.Count;

        // The same search a second time, over the same module, to read the answer the
        // reply was built from in full: the datagram carries an id and two names and
        // nothing else, while `GetUserData` also decides `IsLocal`, `IsUnknownUser` and
        // `HasGridUserTried` on the way. The second call's own lookups are counted apart
        // from the handler's, and for the hypergrid rows a second call can ask the other
        // world again, which is recorded rather than avoided. It is guarded because the
        // pin lets an exception out of it: `AddAdditionalUsers` runs inside `GetUserData`
        // at 321 and nothing between there and the handler catches.
        string answerThrew = null;
        List<UserData> answer = null;
        try
        {
            answer = module.GetUserData(query, 500, 1);
        }
        catch (Exception error)
        {
            answerThrew = error.GetType().Name + ": " + error.Message;
        }

        var datagrams = new JsonArray();
        string prefix = sent.Count > 0 ? PrefixHex(sent[0].Datagram) : null;
        for (int index = 0; index < sent.Count; index++)
        {
            datagrams.Add(Row(index, sent[index], prefix, queryId));
        }

        var accounts_out = new JsonArray();
        foreach (UserAccount account in c.Accounts ?? [])
        {
            accounts_out.Add(new JsonObject
            {
                ["id"] = Lower(account.PrincipalID),
                ["first"] = account.FirstName,
                ["last"] = account.LastName,
                ["local_to_grid"] = account.LocalToGrid,
            });
        }

        var seeds = new JsonArray();
        foreach (Seed seed in c.Cache ?? [])
        {
            seeds.Add(new JsonObject
            {
                ["id"] = Lower(seed.Id),
                ["first"] = seed.First,
                ["first_codepoints"] = CodePoints(seed.First),
                ["last"] = seed.Last,
                ["last_codepoints"] = CodePoints(seed.Last),
                ["expiry_ms"] = seed.ExpiryMs,
                ["unknown"] = seed.Unknown,
                ["local"] = seed.Local,
            });
        }

        var lookups = new JsonArray();
        for (int index = 0; index < accounts.Lookups.Count; index++)
        {
            (string scope, string text) = accounts.Lookups[index];
            lookups.Add(new JsonObject
            {
                ["index"] = index,
                ["call"] = index < handlerLookups ? "handler" : "direct",
                ["scope_id"] = scope,
                ["query"] = text,
                ["query_codepoints"] = CodePoints(text),
            });
        }

        var answerRows = new JsonArray();
        foreach (UserData user in answer ?? [])
        {
            answerRows.Add(new JsonObject
            {
                ["id"] = Lower(user.Id),
                ["first"] = user.FirstName,
                ["last"] = user.LastName,
                ["local"] = user.IsLocal,
                ["unknown"] = user.IsUnknownUser,
                ["tried"] = user.HasGridUserTried,
                ["home_url"] = user.HomeURL,
            });
        }

        var remote = new JsonObject { ["started"] = stub is not null };
        if (stub is not null)
        {
            // Disposed before the figures are read, because `Joined` and `Failure` are only
            // final once the serving thread has been given its chance to end.
            stub.Dispose();
            remote["url"] = stub.Url;
            remote["port"] = stub.Port;
            remote["answers"] = c.RemoteAnswers;
            remote["requests"] = Strings(stub.Requests);
            // The members of each body's struct in name order, for the reason `OrderMembers`
            // gives: the pinned serialiser's own order moves between processes.
            remote["bodies"] = Strings(stub.Bodies.Select(OrderMembers));
            remote["call_count"] = stub.Bodies.Count;
            remote["failure"] = stub.Failure;
            remote["joined"] = stub.Joined;
        }

        // Read before any sweep, so that `cache_after` is what the search left behind and
        // `cache_after_purge` is what the pin's own `Purge` would take from there.
        JsonArray cacheAfter = Stamps(cache);
        JsonArray cacheAfterPurge = null;
        if (c.PurgeAfter)
        {
            Sweep(cache);
            cacheAfterPurge = Stamps(cache);
        }

        JsonObject row = new()
        {
            ["name"] = c.Name,
            ["why"] = c.Why,
            ["module"] = module.Name,
            ["module_type"] = module.GetType().Name,
            ["config"] = new JsonObject
            {
                ["section"] = c.Section,
                ["key"] = c.Key,
                ["enabled_by"] = c.Initialise ? "Initialise" : "the probe's write of m_Enabled",
            },
            ["enabled"] = (bool)Field(typeof(UserManagementModule), "m_Enabled", instance: true).GetValue(module),
            ["initialise_threw"] = threw,
            ["add_region_threw"] = addThrew,
            ["scenes"] = ScenesOf(module),
            ["scene_subscribed"] = SceneSubscribed(scene),
            ["scope_id"] = Lower(ScopeOf(module)),
            ["account_service"] = Field(typeof(UserManagementModule), "m_userAccountService", instance: true).GetValue(module) is not null,
            ["query"] = query,
            ["query_codepoints"] = CodePoints(query),
            ["query_id"] = Lower(queryId),
            ["accounts"] = accounts_out,
            ["seeds"] = seeds,
            ["stamps_after_seed"] = stamps,
            ["expired_stamps"] = expired,
            ["timer_armed_after_seed"] = armedAfterSeed,
            ["purge_interval_ms"] = Interval(cache),
            ["bad_urls_before"] = badUrlsBefore,
            ["client_subscribed"] = handler is not null,
            ["client_handler_chain"] = chain,
            ["handle_threw"] = handleThrew,
            ["silence"] = handler is null
                ? "the view's OnAvatarPickerRequest has no subscriber, so nothing invoked the handler and nothing was queued"
                : null,
            ["lookups"] = lookups,
            ["other_account_calls"] = Strings(accounts.Calls),
            ["answer_count"] = answerThrew is null ? answer.Count : -1,
            ["answer_threw"] = answerThrew,
            ["answer"] = answerRows,
            ["answer_source"] =
                "UserManagementModule.GetUserData(query, 500, 1) called a second time over the same module, after the handler",
            ["cache_after"] = cacheAfter,
            ["cache_after_purge"] = cacheAfterPurge,
            ["remote"] = remote,
            ["datagram_count"] = sent.Count,
            ["datagrams"] = datagrams,
        };

        if (badUrl is not null)
        {
            // The key is process-wide, so a case that seeds one takes it out again whether
            // or not the run went as planned; anything thrown above has already ended the
            // mode rather than leaving a URL marked bad for the case after it.
            row["bad_url_removed"] = WebUtil.GlobalExpiringBadURLs.Remove(badUrl);
            row["bad_url_still_present"] = WebUtil.GlobalExpiringBadURLs.ContainsKey(badUrl);
        }

        module.Dispose();
        return row;
    }

    /// <summary>
    /// The client and the view the sixteen cases above build, factored out so that this
    /// section drives the same capture: a <c>LLUDPClient</c> made without its constructor
    /// and given the outbox array its own constructor fills, and an
    /// <c>LLClientView</c> made without its constructor and given the three fields the
    /// send path reads.
    /// </summary>
    static (LLUDPClient Client, LLClientView View) Capture()
    {
        LLUDPClient client = (LLUDPClient)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPClient));
        FillOutboxes(client);
        SetField(client, "RemoteEndPoint", Remote);

        LLClientView view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetField(view, "m_agentId", Viewer);
        SetField(view, "m_udpServer", RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer)));
        SetField(view, "m_udpClient", client);
        return (client, view);
    }

    /// <summary>
    /// The five shapes the gate at 97-98 decides, each run through both module classes.
    /// The fourth is the asymmetry the two <c>Initialise</c> overrides carry: the basic
    /// module defaults the key to its own <c>Name</c> and so enables itself on a section
    /// that does not name it, while the hypergrid module defaults it to <c>null</c> and so
    /// does not. The fifth is TB427.
    /// </summary>
    static JsonArray Gate()
    {
        var rows = new JsonArray();
        rows.Add(GateRow("the-key-names-this-module", true, "BasicUserManagementModule",
            "The shipped shape: `RegionServerDefaults.ini` carries the section, and a region that wants the basic module names it."));
        rows.Add(GateRow("the-key-names-the-hypergrid-module", true, "HGUserManagementModule",
            "The same section read by both classes. The basic module's default is its own `Name`, so a key naming the other module is a mismatch and leaves it disabled; the hypergrid module's default is `null`, so the same key enables it."));
        rows.Add(GateRow("the-key-names-something-else", true, "Disabled",
            "A key that names no module this class is. Neither enables, `AddRegion` subscribes nothing and the search's guard answers the empty list."));
        rows.Add(GateRow("the-section-without-the-key", true, null,
            "`GetString` at 97 answers its default: the basic module's is `Name` and so enables it, the hypergrid module's is `null` and so does not. The asymmetry is in the two overrides' default arguments, not in the comparison."));
        rows.Add(GateRow("no-modules-section-at-all", false, null,
            "TB427. `Configs[\"Modules\"]` answers null for a section the ini does not carry and 97 dereferences it without testing, so `Initialise` throws before it can decide anything; `m_Enabled` stays false and the module loads as nothing at all."));
        return rows;
    }

    /// <summary>One ini shape, run through both module classes.</summary>
    static JsonObject GateRow(string name, bool section, string key, string why) => new()
    {
        ["name"] = name,
        ["why"] = why,
        ["section"] = section,
        ["key"] = key,
        ["basic"] = GateOne(new ProbeModule(), section, key),
        ["hypergrid"] = GateOne(new ProbeHGModule(), section, key),
    };

    /// <summary>
    /// One module class against one ini shape: <c>Initialise</c> for real, then
    /// <c>AddRegion</c> over a scene with no account service, and the three figures the
    /// gate decides — the field, the scene list and the scene's subscription.
    /// </summary>
    static JsonObject GateOne(UserManagementModule module, bool section, string key)
    {
        IConfigSource config = Config(section, key);
        (ProbeScene scene, _) = Probe(config);

        string threw = null;
        try
        {
            module.Initialise(config);
        }
        catch (Exception error)
        {
            threw = error.GetType().Name + ": " + error.Message;
        }

        string addThrew = null;
        try
        {
            module.AddRegion(scene);
        }
        catch (Exception error)
        {
            addThrew = error.GetType().Name + ": " + error.Message;
        }

        var cache = CacheOf(module);
        var seeded = new JsonArray();
        foreach (UserData user in cache.Values)
        {
            seeded.Add(new JsonObject
            {
                ["id"] = Lower(user.Id),
                ["first"] = user.FirstName,
                ["last"] = user.LastName,
                ["local"] = user.IsLocal,
                ["unknown"] = user.IsUnknownUser,
            });
        }

        bool enabled = (bool)Field(typeof(UserManagementModule), "m_Enabled", instance: true).GetValue(module);

        JsonObject result = new()
        {
            ["name"] = module.Name,
            ["enabled"] = enabled,
            ["initialise_threw"] = threw,
            ["add_region_threw"] = addThrew,
            ["scenes"] = ScenesOf(module),
            ["scene_subscribed"] = SceneSubscribed(scene),
            ["cache_after_initialise"] = seeded,
            ["timer_armed_after_initialise"] = Armed(cache),
            ["purge_interval_ms"] = Interval(cache),
        };

        // `Init` (1344-1354) adds two system users at 1346-1347 before it reads any
        // config, and `AddSystemUser` (1135-1149) stamps them `NOEXPIRE` at 1147. The
        // stamp is read back off the cache's own control table rather than asserted, and
        // only for a module that enabled, because a disabled one never reaches `Init`.
        if (enabled)
        {
            result["stamps_after_initialise"] = Stamps(cache);
        }

        module.Dispose();
        return result;
    }

    /// <summary>
    /// The sweep itself, measured on two caches constructed at the floor rather than at the
    /// module's own 120000, so that a positive stamp can be made past due inside the run.
    /// <c>Purge</c> (101-144) collects a key at 117 only when its stamp is <c>&gt; 0</c> and past,
    /// and <c>Values</c> (356-371) tests no stamp at all; the space between those two is what makes
    /// an entry past due still searchable, and this row witnesses each half on a cache of its own
    /// rather than on one cache asked to show both at once.
    /// <para>
    /// <c>explicit</c> witnesses one call to <c>Purge</c> and keeps the cache's own timer out of
    /// it. Two entries go in, one stamped <c>int.MinValue</c> the way <c>AddSystemUser</c> stamps
    /// them and one planted a millisecond behind the clock by <c>ExpireBefore</c>; the row then
    /// reads, calls <c>Purge</c> reflectively and reads again, all within a few milliseconds. That
    /// is well inside the cache's 500 ms interval, so the timer has not fired and the sweep
    /// recorded is the one this row asked for. The planted entry goes and the <c>NOEXPIRE</c> one
    /// stays however many times the row runs.
    /// </para>
    /// <para>
    /// <c>self_sweep</c> witnesses that the cache sweeps itself, which is what makes "expired but
    /// not yet purged" a state a real region is in and not only an idea: the first <c>Add</c> arms
    /// a one-shot timer at the cache's interval (65-68) and every <c>Purge</c> re-arms it at 141.
    /// One positive entry goes in and the wait ends when <c>Values</c> has dropped to nothing,
    /// bounded and throwing rather than recording a sweep that did not happen.
    /// </para>
    /// <para>
    /// A fixed sleep is the shape this row carried before that wait and it was a coin flip.
    /// <c>Add</c>'s clamp at 184 makes the smallest positive deadline the cache's whole interval,
    /// and the timer is armed at that same interval, so the first fire lands on the deadline itself
    /// and <c>expire &lt; now</c> at 117 goes either way by the fraction of a millisecond the fire
    /// arrived late. Measured over twelve runs of that shape at this pin, with a 600 ms wait, the
    /// entry was gone after the wait in two runs and still there in ten — and the ten are the
    /// common case, because a fire that arrives exactly on the deadline does not satisfy a strict
    /// <c>&lt;</c>. The explicit half cannot be left on that schedule either: a wait long enough
    /// for the timer would let it take the planted entry first, which is why it does not wait.
    /// </para>
    /// <para>
    /// A module's cache is built at 120000 (UserManagementModule.cs 65), so on a real region the
    /// first self-sweep is two minutes out and an entry that is past due is searched for up to
    /// that long. <c>interval_ms</c> and <c>module_interval_ms</c> are the two figures that say
    /// so. The self-sweep's timer state after the drop is deliberately not recorded: <c>Purge</c>
    /// removes the key under the write lock and disarms the timer after leaving it (126-140), so
    /// <c>Values</c> can be empty a moment before the field is nulled and the figure would be a
    /// race of its own.
    /// </para>
    /// </summary>
    static JsonObject PurgeRow()
    {
        UUID noExpiry = Placeholder(8, 90);
        UUID due = Placeholder(8, 91);
        UUID selfSwept = Placeholder(8, 92);

        // The explicit half: no wait between the plant and the sweep, so the cache's own timer —
        // armed at 500 by the first `Add` — has not fired by the time the reflective call runs.
        var explicitCache = new ExpiringCacheOS<UUID, UserData>(500);
        explicitCache.Add(noExpiry, new UserData { Id = noExpiry, FirstName = "Never", LastName = "Swept", IsLocal = true, HasGridUserTried = true }, 0);
        explicitCache.Add(due, new UserData { Id = due, FirstName = "Due", LastName = "Swept", IsLocal = true, HasGridUserTried = true }, 500);
        int dueGiven = StampOf(explicitCache, due) ?? 0;
        (int dueWritten, int dueNow) = ExpireBefore(explicitCache, due);

        var before = Stamps(explicitCache);
        int valuesBefore = explicitCache.Values.Length;
        bool armedBefore = Armed(explicitCache);
        int interval = Interval(explicitCache);

        Sweep(explicitCache);

        var after = Stamps(explicitCache);
        int valuesAfter = explicitCache.Values.Length;
        bool armedAfter = Armed(explicitCache);

        HashSet<string> sweptByPurge = new(before.Select(row => row["id"]?.ToString()));
        foreach (string id in after.Select(row => row["id"]?.ToString()))
        {
            sweptByPurge.Remove(id);
        }

        explicitCache.Dispose();

        // The self-sweep half: one positive entry, and a wait that ends on the drop rather than on
        // a schedule. The bound counts the sleep asked for, which under-counts a stalled host rather
        // than over-counts it, so the throw below cannot fire on a timer that merely ran late.
        var selfCache = new ExpiringCacheOS<UUID, UserData>(500);
        selfCache.Add(selfSwept, new UserData { Id = selfSwept, FirstName = "Soon", LastName = "Swept", IsLocal = true, HasGridUserTried = true }, 500);
        int selfStamp = StampOf(selfCache, selfSwept) ?? 0;
        int selfValuesBefore = selfCache.Values.Length;
        bool selfArmedBefore = Armed(selfCache);
        int selfInterval = Interval(selfCache);

        const int StepMs = 25;
        const int BoundMs = 5000;
        int waited = 0;
        while (selfCache.Values.Length != 0)
        {
            if (waited >= BoundMs)
            {
                // The figures the row would have had to record, so a run that fails here says what
                // the cache was doing rather than only that it did not do it.
                int seenValues = selfCache.Values.Length;
                int? seenStamp = StampOf(selfCache, selfSwept);
                int seenElapsed = ElapsedOf(selfCache);
                bool seenArmed = Armed(selfCache);
                selfCache.Dispose();
                throw new InvalidOperationException(
                    $"the cache's own timer had not swept its one entry after {waited} ms of waiting, "
                    + $"so this row would record a self-sweep that did not happen: values {seenValues}, "
                    + $"stamp {seenStamp?.ToString(CultureInfo.InvariantCulture) ?? "none"}, elapsed "
                    + $"{seenElapsed.ToString(CultureInfo.InvariantCulture)} ms, timer armed {seenArmed}");
            }

            Thread.Sleep(StepMs);
            waited += StepMs;
        }

        var selfAfter = Stamps(selfCache);
        int selfValuesAfter = selfCache.Values.Length;
        selfCache.Dispose();

        return new JsonObject
        {
            ["why"] =
                "ExpiringCacheOS.cs 101-144 (Purge), 179-199 (Add with an expiry), 356-371 (Values), "
                + "65-68 (CheckTimer) and 71-78 (DisposeTimer). The module's own cache is "
                + "constructed with 120000 (UserManagementModule.cs 65) and the floor `MINEXPIRECHECK` is 500 "
                + "(ExpiringCacheOS.cs 36); both caches here are constructed at the floor so the run can get a "
                + "positive stamp past due inside it. `explicit` plants one by writing the control table "
                + "directly, because the clamp at 184 makes the smallest positive deadline the cache's whole "
                + "interval, and does not wait, so the sweep recorded is the one it asked for. `self_sweep` "
                + "waits for `Values` to drop rather than for a schedule, for the reason the summary gives.",
            ["constructed_with_ms"] = 500,
            ["interval_ms"] = interval,
            ["module_interval_ms"] = 120000,
            ["min_expire_check_ms"] = 500,
            ["explicit"] = new JsonObject
            {
                ["entries"] = new JsonArray
                {
                    new JsonObject { ["id"] = Lower(noExpiry), ["first"] = "Never", ["expiry_ms_given"] = 0, ["stamp_ms"] = int.MinValue },
                    new JsonObject
                    {
                        ["id"] = Lower(due),
                        ["first"] = "Due",
                        ["expiry_ms_given"] = 500,
                        ["stamp_after_add"] = dueGiven,
                        ["stamp_written"] = dueWritten,
                        ["now_ms"] = dueNow,
                        // The two halves of the condition at 117, read off the figures this entry
                        // carries rather than asserted.
                        ["stamp_is_positive"] = dueWritten > 0,
                        ["stamp_is_behind_now"] = dueWritten < dueNow,
                    },
                },
                ["stamps_before"] = before,
                ["values_before"] = valuesBefore,
                ["timer_armed_before"] = armedBefore,
                ["stamps_after_purge"] = after,
                ["values_after_purge"] = valuesAfter,
                ["timer_armed_after_purge"] = armedAfter,
                ["swept_by_purge"] = Strings(sweptByPurge),
            },
            ["self_sweep"] = new JsonObject
            {
                ["entries"] = new JsonArray
                {
                    new JsonObject { ["id"] = Lower(selfSwept), ["first"] = "Soon", ["expiry_ms_given"] = 500, ["stamp_ms"] = selfStamp },
                },
                ["interval_ms"] = selfInterval,
                ["values_before"] = selfValuesBefore,
                ["timer_armed_before"] = selfArmedBefore,
                ["wait_step_ms"] = StepMs,
                ["wait_bound_ms"] = BoundMs,
                ["values_after_self_sweep"] = selfValuesAfter,
                ["stamps_after_self_sweep"] = selfAfter,
            },
        };
    }

    /// <summary>
    /// One request body with the members of its single <c>&lt;struct&gt;</c> put into name order,
    /// and no other byte of the body touched.
    /// <para>
    /// The pinned connector builds the <c>get_uuid</c> argument as a <c>Hashtable</c>
    /// (UserAgentServiceConnector.cs 540-542) and the serialiser enumerates it in bucket order,
    /// which is not the same across processes: measured over six runs of this probe at this pin,
    /// the one <c>get_uuid</c> body came out <c>first,last</c> four times and <c>last,first</c>
    /// twice. An XML-RPC struct is a map a server reads by name, so the order carries nothing
    /// anything acts on; a fixture whose bytes move between two regenerations of itself is a
    /// fixture that cannot be compared whole, which is the compare this README promises. The
    /// body is therefore recorded with its members sorted and every other byte the pin's own: the
    /// declaration, the escaping, the member names and values, and the order inside each member.
    /// </para>
    /// <para>
    /// The scan expects one <c>&lt;struct&gt;</c> whose members are flat and adjacent, opening with
    /// their own <c>&lt;name&gt;</c>. A body that is not that shape throws rather than being
    /// reordered by a rule that would be a guess: a half-normalised body is a worse witness than a
    /// failed run, and a failed run is cheap to repeat.
    /// </para>
    /// </summary>
    static string OrderMembers(string body)
    {
        const string Struct = "<struct>";
        const string CloseStruct = "</struct>";
        const string Member = "<member>";
        const string CloseMember = "</member>";
        const string Name = "<name>";

        int open = body.IndexOf(Struct, StringComparison.Ordinal);
        int close = body.IndexOf(CloseStruct, StringComparison.Ordinal);
        if (open < 0 || close < open || body.IndexOf(Struct, open + Struct.Length, StringComparison.Ordinal) >= 0)
        {
            throw new InvalidOperationException($"the request body is not one struct, so its members cannot be ordered: {body}");
        }

        var spans = new List<(string Name, int Start, int End)>();
        int cursor = open + Struct.Length;
        while (true)
        {
            int start = body.IndexOf(Member, cursor, StringComparison.Ordinal);
            if (start < 0 || start >= close)
            {
                break;
            }

            int end = body.IndexOf(CloseMember, start + Member.Length, StringComparison.Ordinal);
            if (end < 0)
            {
                throw new InvalidOperationException($"the member at {start} of {body} is never closed");
            }

            end += CloseMember.Length;
            int nested = body.IndexOf(Member, start + Member.Length, StringComparison.Ordinal);
            if (nested >= 0 && nested < end)
            {
                throw new InvalidOperationException($"the member at {start} of {body} nests another member, so this ordering cannot say which belongs to which");
            }

            int nameStart = start + Member.Length;
            if (body.IndexOf(Name, nameStart, StringComparison.Ordinal) != nameStart)
            {
                throw new InvalidOperationException($"the member at {start} of {body} does not open with its name");
            }

            int nameEnd = body.IndexOf("</name>", nameStart, StringComparison.Ordinal);
            if (nameEnd < 0 || nameEnd >= end)
            {
                throw new InvalidOperationException($"the member at {start} of {body} carries no name of its own");
            }

            spans.Add((body.Substring(nameStart + Name.Length, nameEnd - nameStart - Name.Length), start, end));
            cursor = end;
        }

        // The pieces are moved, so text that lived between them would move with the wrong one.
        if (spans.Count == 0 || open + Struct.Length != spans[0].Start)
        {
            throw new InvalidOperationException($"the struct at {open} of {body} holds no members beside its own opening tag");
        }

        for (int i = 1; i < spans.Count; i++)
        {
            if (spans[i - 1].End != spans[i].Start)
            {
                throw new InvalidOperationException($"the struct of {body} holds text between two of its members");
            }
        }

        if (spans[^1].End != close)
        {
            throw new InvalidOperationException($"the struct of {body} holds text after its last member");
        }

        var orderedText = new StringBuilder();
        orderedText.Append(body, 0, spans[0].Start);
        foreach (int i in Enumerable.Range(0, spans.Count).OrderBy(i => spans[i].Name, StringComparer.Ordinal))
        {
            orderedText.Append(body, spans[i].Start, spans[i].End - spans[i].Start);
        }

        orderedText.Append(body, close, body.Length - close);
        return orderedText.ToString();
    }

    /// <summary>A JSON array of strings, built one at a time.</summary>
    static JsonArray Strings(IEnumerable<string> values)
    {
        var array = new JsonArray();
        foreach (string value in values)
        {
            array.Add(value);
        }

        return array;
    }

    /// <summary>
    /// The whole of Q953's first item: the handler given accounts and a name cache, and
    /// the lookup and the reply or silence it makes.
    /// </summary>
    static JsonObject PeopleSearch()
    {
        JsonObject culture = CultureRow();

        return new JsonObject
        {
            ["handler"] = "UserManagementModule.HandleAvatarPickerRequest (UserManagementModule.cs 240-247)",
            ["lookup"] = "UserManagementModule.GetUserData (UserManagementModule.cs 276-323)",
            ["hypergrid_override"] = "HGUserManagementModule.AddAdditionalUsers (HGUserManagementModule.cs 64-155)",
            ["gate"] = "UserManagementModule.Initialise (95-104), AddRegion (121-136), RegionLoaded (150-163)",
            ["subscription"] =
                "UserManagementModule.EventManager_OnNewClient (190-195) subscribes HandleAvatarPickerRequest to "
                + "IClientAPI.OnAvatarPickerRequest at 194, which LLClientView.HandleAvatarPickerRequest "
                + "(9527-9536) invokes at 9534; the probe raises EventManager.TriggerOnNewClient (EventManager.cs "
                + "1317-1336) and then invokes the view's own delegate with the same four arguments",
            ["cache"] =
                "ExpiringCacheOS<UUID, UserData>(120000) at UserManagementModule.cs 65. Values (ExpiringCacheOS.cs "
                + "356-371) copies the dictionary with no expiry test, so every entry is searched whatever its stamp; "
                + "Purge (101-144) collects a key only when its stamp is greater than zero and past (117), so an entry "
                + "stamped NOEXPIRE (47, int.MinValue) is never swept. The purge timer is armed by the first Add "
                + "(CheckTimer, 65-68) and disarmed by Clear or Dispose",
            ["expiry_constants"] = ExpiryConstants(),
            ["stamps"] =
                "Every stamp figure in this block is a deadline on the cache's own clock, not on the wall clock: "
                + "`ExpiringCacheOS` reads `(int)(Util.GetTimeStampMS() - m_startTS)` at 112 and 185, where "
                + "`m_startTS` is taken when the cache is constructed (43, 52, 60), and stores that plus the expiry "
                + "it was given. Four field names carry such a figure — `stamp_ms`, `stamp_after_add`, "
                + "`stamp_written` and `now_ms` — and how many of them move between two runs is a question of when "
                + "in the run the write landed, so it is measured here rather than assumed. Over thirty runs of "
                + "this program at this pin — three sets of ten, forty-five pairs each — exactly one path in the "
                + "whole file differed: `cases[21]/cache_after/1/stamp_ms`, the stamp `AddUser` writes for the "
                + "person the agent-service stub answered with. That one read `HGEXPIRE` plus a few tens of "
                + "milliseconds rather than `HGEXPIRE` itself, because the write lands tens of milliseconds after "
                + "construction and the offset is however much later in the run it fell; the three sets measured it "
                + "at plus 35 to 47 ms. `expiry_constants` is what makes the figure readable, and the other three "
                + "names never moved in any of those thirty runs. "
                + "The seeds are written in the same millisecond as the module's construction, so their elapsed "
                + "figure is zero and `stamp_after_add` comes out `expiry_ms_given` exactly; and "
                + "`an-expired-entry-is-still-searched-until-a-sweep-takes-it` waits for the cache's clock to pass "
                + "two milliseconds in one-millisecond steps and then writes a stamp a millisecond behind it, so "
                + "`stamp_written` and `now_ms` there read 1 and 2 on every run. A whole-file compare of two "
                + "consecutive runs therefore masks those four names and nothing else, which is wider than the one "
                + "path above needs and is what keeps the compare honest on a slower host, the way "
                + "`cargo xtask profiles service-verify` masks the classifieds stamps. The Rust side reads the ids "
                + "and the two booleans in `expired_stamps` and not these figures, for the same reason.",
            ["request_bodies"] =
                "The request bodies the pin sent the agent-service stub are recorded with the members of each "
                + "body's struct in name order and no other byte altered, because the pinned serialiser's own "
                + "order is not reproducible: `GetUUID` builds its argument as a `Hashtable` "
                + "(UserAgentServiceConnector.cs 540-542), the serialiser enumerates it in bucket order, and over "
                + "six runs of this program at this pin the one `get_uuid` body came out `first,last` four times "
                + "and `last,first` twice. An XML-RPC struct is a map read by name, so the order witnesses "
                + "nothing; the member names, the values and the method name witness the call. `OrderMembers` "
                + "throws on any body whose struct is nested, holds text between members or does not open with a "
                + "name, so a shape this ordering does not cover fails the run rather than being half-normalised.",
            ["passes"] =
                "Three, in this order: the account service at 285-306, which adds every row it is answered and adds "
                + "each id to `found` at 304; the cache at 309-319, which skips an id `found` holds (313), skips a "
                + "zero id and an unknown user (315), and otherwise tests "
                + "`FirstName.ToLower().StartsWith(q) || LastName.ToLower().StartsWith(q)` (317) against "
                + "`q = query.ToLower()` (310); and AddAdditionalUsers at 321, empty in the base class "
                + "(262-264) and the hypergrid module's override (64-156)",
            ["probe"] =
                "A lightweight Scene(RegionInfo) (Scene.cs 1243-1279) with a real EventManager (1275), a recording "
                + "IUserAccountService registered on it and a SceneGridInfo set from the same ini, because AddRegion "
                + "takes the module's grid from it at 130-131 and AddUser dereferences that grid through CheckUrl "
                + "(249-255) at 1190. The name cache is filled directly rather than through a login. The module's "
                + "console registration is stubbed, for the reason `Init` gives at 1348 and "
                + "tools/set-home-oracle/Program.cs 104-110 records. Rows that do not say otherwise write `m_Enabled` "
                + "rather than running `Initialise`, so their answer is about their own seeds and not about the two "
                + "system users `Init` (1346-1347) adds; the rows that run it for real are named in their own `why`",
            ["culture"] = culture,
            ["gate_rows"] = Gate(),
            ["cases"] = SearchRows(),
            ["purge"] = PurgeRow(),
        };
    }

    /// <summary>
    /// The search cases. Every one of them runs the same chain — config, module, scene,
    /// cache, the scene's <c>OnNewClient</c>, the view's <c>OnAvatarPickerRequest</c> — and
    /// differs only in what it is given.
    /// </summary>
    static JsonArray SearchRows()
    {
        var cases = new JsonArray
        {
            SearchRow(new SearchCase(
                "the-account-pass-takes-what-the-service-answers",
                "285-306: every row the service answers is added, whatever the query is, and each row's id goes into "
                + "`found`. The query here matches neither name, and both rows still come back. `LocalToGrid` becomes "
                + "`IsLocal` (300) and the reply carries it nowhere — the datagram is an id and two names — so it is "
                + "recorded on the answer and not on the wire.",
                Query: "zzz", QueryNumber: 21,
                Accounts: [Account(1, "Ada", "Example"), Account(2, "Bo", "Resident", localToGrid: false)])),

            SearchRow(new SearchCase(
                "the-query-is-given-to-the-account-service-as-it-came",
                "287 hands `query` to the service untouched — no trim and no lower-casing — while 310 lower-cases a "
                + "copy for the cache pass. The lookup row and the cache's `q` are therefore different strings from "
                + "one query, which is what the Rust side's `posted_field(body, \"query\")` assertion reads back.",
                Query: "  ReSidEnT  ", QueryNumber: 22,
                Cache: [Cached(1, "Resident", "Example")])),

            SearchRow(new SearchCase(
                "the-cache-pass-matches-a-prefix-of-either-name",
                "317-318: `data.FirstName.ToLower().StartsWith(q) || data.LastName.ToLower().StartsWith(q)`, with `q` "
                + "lower-cased once at 310. Two of the three seeds start with the query on one name or the other and "
                + "the third does not.",
                Query: "ada", QueryNumber: 23,
                Cache: [Cached(1, "Ada", "Lovelace"), Cached(2, "Ada", "Byron"), Cached(3, "Carol", "Danvers")])),

            SearchRow(new SearchCase(
                "the-cache-pass-matches-the-last-name-alone",
                "318's second disjunct on its own: no first name starts with the query and one last name does.",
                Query: "lovel", QueryNumber: 24,
                Cache: [Cached(1, "Ada", "Lovelace"), Cached(2, "Ada", "Byron")])),

            SearchRow(new SearchCase(
                "an-expired-entry-is-still-searched-until-a-sweep-takes-it",
                "The entry's deadline is a millisecond behind the run when the search reads it, which is the state a real "
                + "region is in for the whole interval between two of its purges. `Values` (ExpiringCacheOS.cs "
                + "356-371) tests no stamp, so 317 searches it and the answer carries it; `Purge` (117) collects it "
                + "as soon as it runs, and `cache_after_purge` is what is left after this row calls it. The stamp is "
                + "written into the control table directly rather than through `Add`, because the clamp at 184 raises "
                + "any positive expiry to the cache's own 120000 ms interval and so no argument to `Add` can produce a "
                + "stamp already behind the run. The probe waits for the cache's clock to pass two milliseconds before it "
                + "writes, because 117 wants both halves at once — a stamp greater than zero *and* past it — and a "
                + "cache less than two milliseconds old can only be given a zero or a negative one, which `Purge` "
                + "leaves as surely as an `int.MinValue` entry. `expired_stamps` carries the stamp `Add` wrote, the one written over "
                + "it, `now_ms` read the way 112 reads it — the elapsed figure the stamp was set a millisecond behind "
                + "— and the two halves of the condition at 117 as figures rather than as a claim.",
                Query: "expired", QueryNumber: 25,
                PurgeAfter: true,
                Cache: [Cached(1, "Expired", "Swept", expired: true)])),

            SearchRow(new SearchCase(
                "an-entry-stamped-never-to-expire-is-searched-and-never-swept",
                "The seed is added with `expireMS` 0, which takes the `else` at ExpiringCacheOS.cs 187 and stamps it "
                + "`int.MinValue` — the pin's own `NOEXPIRE` (47), and what `AddSystemUser` (1147), `AddNPCUser` (1162) "
                + "and the unknown-creator path (1303) write. `Values` (356-371) tests no stamp, so the entry is searched "
                + "like any other, and `Purge` (117) requires a stamp greater than zero, so the sweep this row calls "
                + "leaves it and `cache_after_purge` holds what `cache_after` holds. The stamp is read back off the "
                + "cache's control table in `stamps_after_seed`.",
                Query: "never", QueryNumber: 26,
                PurgeAfter: true,
                Cache: [Cached(1, "Never", "Swept", expiryMs: 0)])),

            SearchRow(new SearchCase(
                "an-entry-with-a-future-stamp-is-searched-like-any-other",
                "1800000 is the literal the pin's own arrival paths pass (UserManagementModule.cs 469, 514, 534 and "
                + "six more), so the stamp is thirty minutes ahead and the entry is one a real region would hold. The "
                + "search reads the same `Values` array whatever the stamp says.",
                Query: "soon", QueryNumber: 27,
                Cache: [Cached(1, "Soon", "Swept", expiryMs: 1800000)])),

            SearchRow(new SearchCase(
                "a-zero-id-entry-is-skipped",
                "315's first skip: `data.Id.IsZero()`. The name matches the query and the entry is passed over, which "
                + "is also why `AddSystemUser(UUID.Zero, \"Unknown\", \"User\")` (1346) puts nobody in the answers.",
                Query: "unknown", QueryNumber: 28,
                Cache: [new Seed(UUID.Zero, "Unknown", "User", 0)])),

            SearchRow(new SearchCase(
                "an-unknown-user-entry-is-skipped",
                "315's second skip: `data.IsUnknownUser`. The pin sets it in `AddCreatorUser` (1221-1304), in the "
                + "branch at 1294-1300 that gives an unresolvable creator a `UMMM1Unknown` last name and stamps it "
                + "`NOEXPIRE` at 1303, and the search passes such a row over however well it matches.",
                Query: "ghost", QueryNumber: 29,
                Cache: [Cached(1, "Ghost", "Unknown", unknown: true)])),

            SearchRow(new SearchCase(
                "an-entry-the-account-pass-returned-is-not-duplicated",
                "313-314: `if (found.Contains(data.Id)) continue;`. The account pass added the id at 304, so the cache "
                + "entry behind the same id is skipped and the answer carries the *service's* names, not the cache's. "
                + "Note that the cache pass does not add to `found`, which is what makes the domain form below list "
                + "each resident twice.",
                Query: "svc", QueryNumber: 30,
                Accounts: [Account(1, "Svc", "First")],
                Cache: [Cached(1, "Cache", "First")])),

            SearchRow(new SearchCase(
                "initialise-seeds-two-system-users-into-the-cache",
                "Run through `Initialise` for real, which is the only shape a region loads a module in. `Init` "
                + "(1344-1354) calls `AddSystemUser` twice (1346-1347) before it reads any config, and `AddSystemUser` "
                + "(1135-1149) stamps both `NOEXPIRE`. The empty query lower-cases to the empty string and every name "
                + "starts with it, so both are candidates; the one with the zero id is skipped at 315, and the answer "
                + "is `Mr Opensim` and this row's own seed. `stamps_after_seed` shows the three stamps, "
                + "`Constants.m_MrOpenSimID` being `11111111-1111-0000-0000-000100bba000` (Constants.cs 84-85).",
                Query: "", QueryNumber: 31, Initialise: true,
                Cache: [Cached(1, "Resident", "Example")])),

            SearchRow(new SearchCase(
                "no-scene-answers-the-empty-list-and-makes-no-lookup",
                "277-278: `if (m_Scenes.Count <= 0 || m_userAccountService == null) return new List<UserData>();`. "
                + "`AddRegion` was skipped, so the list is empty and the guard answers before either pass. The cache "
                + "holds a person the query matches and the answer is still empty, and the account service was never "
                + "called.",
                Query: "ada", QueryNumber: 32, NoScene: true,
                Cache: [Cached(1, "Ada", "Lovelace")])),

            SearchRow(new SearchCase(
                "no-account-service-answers-the-empty-list-over-a-matching-cache",
                "The other half of the same guard. No account service is registered on the scene, so `RegionLoaded` "
                + "(157) leaves `m_userAccountService` null and 277-278 answer the empty list even though the cache holds "
                + "a match. This is the shape a region without a `[UserAccountService]` section has, and it is why "
                + "Ferroan's own guard is an empty URI rather than a missing service.",
                Query: "ada", QueryNumber: 33, NoAccounts: true,
                Cache: [Cached(1, "Ada", "Lovelace")])),

            SearchRow(new SearchCase(
                "a-disabled-module-subscribes-nothing-and-is-never-asked",
                "The ini names a module this class is not, so 98 leaves `m_Enabled` false, `AddRegion` (122) does "
                + "nothing and the scene's `OnNewClient` has no subscriber. Raising it therefore subscribes nothing on "
                + "the view, `OnAvatarPickerRequest` stays null and the handler is never invoked: the silence is the "
                + "absence of a call, not an empty answer. `GetUserData` called directly would still answer the empty "
                + "list, because 277-278 see an empty scene list.",
                Key: "Disabled", Initialise: true, Query: "ada", QueryNumber: 34,
                Cache: [Cached(1, "Ada", "Lovelace")])),

            SearchRow(new SearchCase(
                "no-modules-section-raises-out-of-initialise",
                "TB427, end to end. `Configs[\"Modules\"]` answers null and 97 dereferences it, so `Initialise` "
                + "throws a `NullReferenceException` recorded in `initialise_threw`; `m_Enabled` is never set, "
                + "`AddRegion` adds no scene, nothing subscribes and no reply is queued. A region with a hand-trimmed "
                + "ini loads no user management at all and says so nowhere.",
                Section: false, Initialise: true, Query: "ada", QueryNumber: 35,
                Cache: [Cached(1, "Ada", "Lovelace")])),

            SearchRow(new SearchCase(
                "the-hypergrid-module-finds-a-cached-person-of-another-grid",
                "HGUserManagementModule.cs 75-77 trims `words[0]` and lower-cases it into `match0` at 92, trims and "
                + "lower-cases `words[1]` and prefixes the `@` the split removed into `match1` at 77, and the test at "
                + "99-100 adds an entry whose `LastName` equals `match1` and whose `FirstName` equals `match0` and "
                + "returns at 104. Both halves of that test are why the seed's first name is `Ada.Resident` and not "
                + "`Ada`: a hypergrid resident is cached with the qualified name and the domain, which is what the "
                + "remote leg writes inline at 143-147 and what `AddUser` writes at 1194-1195 "
                + "(`first.Replace(\" \", \".\") + \".\" + last.Replace(\" \", \".\")`, and `\"@\" + host.HostAndPort`). "
                + "Seeding `Ada` instead answers the empty list, because `\"ada\"` does not equal `\"ada.resident\"`; "
                + "the first recording of this case did exactly that and its own figures said so. The base pass at 317 "
                + "finds nobody either way, because no name starts with the whole query.",
                Module: "hg", Query: "Ada.Resident@grid.example", QueryNumber: 36,
                Cache: [Cached(1, "Ada.Resident", "@grid.example"), Cached(2, "Carol", "Danvers")])),

            SearchRow(new SearchCase(
                "the-domain-form-lists-every-resident-of-the-grid-twice",
                "HGUserManagementModule.cs 78-89: an empty head is the domain form, and it adds every entry whose "
                + "`LastName` starts with `@domain` without returning. The base pass at 317 has already added the same "
                + "entries — its second disjunct matches a last name of `@grid.example` against a query of "
                + "`@grid.example` — and it did not put them in `found`, which only the account pass does (304). So "
                + "each resident arrives twice, and a mixed-case seed is found because 76 lower-cases `words[1]` and "
                + "317 lower-cases the name.",
                Module: "hg", Query: "@grid.example", QueryNumber: 37,
                Cache: [Cached(1, "Ada", "@grid.example"), Cached(2, "Carol", "@GRID.example")])),

            SearchRow(new SearchCase(
                "the-qualified-form-under-the-basic-module-finds-nobody",
                "The same cache and the same query as `the-hypergrid-module-finds-a-cached-person-of-another-grid`, "
                + "under the base class. `AddAdditionalUsers` is empty at 262-264, so there is no qualified-name leg "
                + "and no remote call, and the base pass matches neither name.",
                Query: "Ada.Resident@grid.example", QueryNumber: 38,
                Cache: [Cached(1, "Ada", "@grid.example")])),

            SearchRow(new SearchCase(
                "an-address-that-is-not-two-parts-adds-nobody",
                "HGUserManagementModule.cs 68-72: splitting on `@` gives three parts, so the override returns before "
                + "either form runs. The contrast with the row above is the witness — the cache holds the same person "
                + "and the qualified form finds them there, and here nothing is found.",
                Module: "hg", Query: "Ada.Resident@grid.example@extra", QueryNumber: 39,
                Cache: [Cached(1, "Ada", "@grid.example")])),

            SearchRow(new SearchCase(
                "a-url-the-framework-rejects-is-asked-of-nobody",
                "HGUserManagementModule.cs 109-123: `words[0].Contains(\".\")` opens the remote leg, "
                + "`\"http://\" + words[1]` is built and `new Uri(uriStr)` is tried at 118. A space in the host makes "
                + "that throw a `UriFormatException`, which 120-123 catches, logs and returns on — so the leg adds "
                + "nobody and no connector is ever built. `Util.SplitDotArray` (Util.cs 167) is the `.` the head is "
                + "split on at 111, and `names.Length >= 2` at 112 is what a `First.Last` head satisfies.",
                Module: "hg", Query: "Ada.Resident@not a host", QueryNumber: 40,
                Cache: [Cached(1, "Ada", "@grid.example")])),

            SearchRow(new SearchCase(
                "a-url-already-marked-bad-is-not-asked-again",
                "HGUserManagementModule.cs 127-128: the built URL is lower-cased at 127 and tested against "
                + "`WebUtil.GlobalExpiringBadURLs`, a process-wide `ExpiringKey<string>` (WebUtil.cs 95, with "
                + "`Add(key, expireMS)` at ExpiringKey.cs 148) the pin fills when a home URL fails — "
                + "UserManagementModule.cs 866 and 938 put one in with `BADURLEXPIRE * 1000`, `BADURLEXPIRE` being "
                + "`2 * 60` at 46. The case starts the same loopback stub the next two cases use and marks the stub's "
                + "own address bad, so the witness is a stub that would answer and was never asked: "
                + "`remote.call_count` is 0 and `cache_after` holds no entry the run did not seed. Ferroan has no "
                + "equivalent of this cache. The seed here does not match the query, because a cache hit at "
                + "99-100 returns at 104 and the leg would never be reached.",
                Module: "hg", Remote: true, RemoteAnswers: Lower(AnsweredId), BadUrl: "{url}",
                StubPort: STUB_PORT_BAD_URL,
                Query: "Ada.Resident@127.0.0.1:{port}", QueryNumber: 41,
                Cache: [Cached(1, "Carol", "@other.example")])),

            SearchRow(new SearchCase(
                "an-uncached-person-is-asked-of-the-other-world",
                "The remote leg taken as far as it goes. HGUserManagementModule.cs 130-152: the connector is built "
                + "over the lower-cased URL and `GetUUID(names[0], names[1])` is called inside a `try`, and when it "
                + "answers a UUID that is not zero the pin builds `UserData { Id, FirstName = words[0], "
                + "LastName = \"@\" + words[1] }`, adds it and calls `AddUser(userID, names[0], names[1], uriStr)` "
                + "(1165-1219), which puts it in the cache — so `cache_after` holds an entry the search did not seed. "
                + "The call itself is answered on the loopback interface by this file's own stub, and the body it was "
                + "sent is recorded under `remote.bodies`; nothing left the machine. `UserAgentServiceConnector.cs` "
                + "538-558 posts a `get_uuid` call at 544 whose struct carries `first` and `last` (541-542) and reads "
                + "back a `UUID` member. `answer` is the second call's, over a cache the first one filled, and the two "
                + "need not "
                + "agree: the handler's own answer is the inline `UserData` at 143-147, whose `HomeURL` is null, while "
                + "the second finds the entry `AddUser` cached at 1194-1201, whose `HomeURL` is the resolved host. "
                + "Neither field is on the wire — the reply carries an id and two names — so `datagrams` is the only "
                + "witness of what the viewer was told, and it carries one row whose names agree with both.",
                Module: "hg", Remote: true, RemoteAnswers: Lower(AnsweredId), StubPort: STUB_PORT_ANSWERED,
                Query: "Ada.Resident@127.0.0.1:{port}", QueryNumber: 42,
                Cache: [Cached(1, "Carol", "Danvers")])),

            SearchRow(new SearchCase(
                "the-other-world-which-does-not-answer-adds-nobody",
                "The same leg with the stub answering a fault. `CallServer` (UserAgentServiceConnector.cs 151-182) "
                + "throws on a fault at 171-174, 135-137 catches it and logs it, and `userID` is still `UUID.Zero` at "
                + "141, so the `else` at 151-152 runs and nobody is added and nothing is cached. The posted body is "
                + "recorded the same way, so the recording shows the call was made and what came back. "
                + "`remote.call_count` is 2 and not 1, and the reason is the probe's own second call: a fault "
                + "caches nothing, so `GetUserData` run a second time over the same module takes the remote leg again. "
                + "The row above shows the other half — it answered, cached an entry, and its second call found that "
                + "entry at 99-100 and made no second request, so its count is 1. A search therefore asks the other "
                + "world once per search and never remembers a failure, which is what Q953's third item would have to "
                + "bound.",
                Module: "hg", Remote: true, RemoteAnswers: null, StubPort: STUB_PORT_FAULT,
                Query: "Ada.Resident@127.0.0.1:{port}", QueryNumber: 43,
                Cache: [Cached(1, "Carol", "Danvers")])),

            SearchRow(new SearchCase(
                "an-accented-name-in-one-spelling-under-a-query-in-the-other",
                "The pin's own test at 317-318 over two Unicode spellings of one letter: the seed carries U+00E9 and "
                + "the query carries U+0065 U+0301. Both are lower-cased first (310 and 317), which is itself "
                + "culture-sensitive. `culture.pairs` measures the same pair as a bare string test under every "
                + "comparison the framework offers; this row is the handler's answer to it.",
                Query: "josé", QueryNumber: 44,
                Cache: [Cached(1, "José", "One")])),

            SearchRow(new SearchCase(
                "an-accented-name-in-the-other-spelling-under-a-query-in-this-one",
                "The same pair the other way round: the seed carries U+0065 U+0301 and the query U+00E9, with a "
                + "capital that 310 lower-cases away.",
                Query: "José", QueryNumber: 45,
                Cache: [Cached(1, "josé", "Two")])),

            SearchRow(new SearchCase(
                "a-name-without-the-accent-under-an-accented-query",
                "The discriminating pair: the seed is `Jose` with no accent at all and the query carries U+0301. "
                + "Whether this matches is the whole of Q953's second item, and the answer here is the one the Rust "
                + "side has to reproduce.",
                Query: "josé", QueryNumber: 46,
                Cache: [Cached(1, "Jose", "Three")])),

            SearchRow(new SearchCase(
                "an-accented-name-under-a-query-without-the-accent",
                "And its mirror: the seed carries U+00E9 and the query does not.",
                Query: "jose", QueryNumber: 47,
                Cache: [Cached(1, "José", "Four")])),

            SearchRow(new SearchCase(
                "the-dotted-capital-I-is-found-by-a-plain-query",
                "The same dotted capital I the review checked, brought through the handler rather than measured as a "
                + "bare string test: a cached first name of `İpek` and a query of `ipek`. 310 lower-cases the query "
                + "and 317 lower-cases the name, both under en-US, and en-US gives U+0069 for U+0130 with no combining "
                + "mark behind it, so the pin answers true. A port that lower-cases with Unicode's full mapping gets "
                + "U+0069 U+0307 and answers false; `culture.pairs` holds that measurement and this row is the region's "
                + "own answer to it.",
                Query: "ipek", QueryNumber: 48,
                Cache: [Cached(1, "İpek", "One")])),

            SearchRow(new SearchCase(
                "a-join-control-in-a-cached-name-is-no-difference-to-a-query-without-it",
                "A cached first name written with its U+200C zero-width non-joiner and a query written without one. "
                + "The one-argument `StartsWith` at 317 weighs the join control as having no weight, so the pin answers "
                + "true; `culture.pairs` holds the same pair as a bare string test and `culture.ignorable` holds the "
                + "whole set the question covers. A prefix scan that compared code points would answer false, and one "
                + "that folded accents away would answer true for a pair the pin answers false.",
                Query: "مهسا", QueryNumber: 49,
                Cache: [Cached(1, "مه‌سا", "Two")])),

            SearchRow(new SearchCase(
                "the-domain-form-finds-a-resident-whose-domain-spells-the-accent-the-other-way",
                "HGUserManagementModule.cs 84 tests `d.LastName.ToLower().StartsWith(match1)`, the same "
                + "one-argument culture-sensitive prefix 317 uses, and `match1` at 77 is built from a `words[1]` that "
                + "76 already lower-cased. The cached last name carries the precomposed U+00E9 and the query carries "
                + "`e` plus U+0301, and the culture comparison decomposes both, so the base pass at 317 adds the "
                + "resident and this pass adds them again: two rows for one person. That is the multiplicity "
                + "`the-domain-form-lists-every-resident-of-the-grid-twice` shows for an ASCII domain, and it survives "
                + "a domain whose only non-ASCII character is spelled two ways. An ordinal comparison on the two "
                + "lower-cased strings answers the second pass false and the viewer is given one row.",
                Module: "hg", Query: "@cafe\u0301.example", QueryNumber: 50,
                Cache: [Cached(1, "Ada", "@caf\u00E9.example")])),
        };

        return cases;
    }

    /// <summary>
    /// The culture the search runs under, and the pairs that decide its rule. Named `CultureRow`
    /// rather than `Culture` because `OpenSim.Framework.Culture` is the type whose two setters it
    /// calls, and a method of the same name as a type in scope makes the call site ambiguous.
    ///
    /// Every field this row writes is a value the pin decides, because the fixture is compared
    /// whole and a field the host decides fails the compare on a host that differs. Three used
    /// to be recorded here and are not: `culture_before` and `default_thread_current_before`,
    /// which read `CultureInfo.CurrentCulture` and `DefaultThreadCurrentCulture` *before* the
    /// pin's two setters run and so carry the host's locale environment — measured, this oracle
    /// under `LANG=en_US.utf8` writing `en-US` where the committed file carries `""`, five bytes
    /// and one unmasked field — and `installed_cultures`, which is
    /// `CultureInfo.GetCultures(CultureTypes.AllCultures).Length`, a count over the runtime's own
    /// ICU culture data that nothing in the pin produces.
    ///
    /// `ignorable`, `mark` and `boundary` are the three fields added since, and they break the
    /// rule above on purpose. All three are a function of the runtime's collation data and not of
    /// the pin's C#, so a host with different ICU data would write different rows and fail the
    /// whole-file compare. They are recorded anyway because they are the measurements the Rust
    /// side's prefix rule rests on, because they are small — eighty-eight ranges for 962 code
    /// points, one hundred and sixty-three ranges for 678, and 956 rows, none of them a list of
    /// every code point — and because the top-level `runtime` field already names the machine they
    /// came from, so a reader who sees a compare fail on `search.culture.ignorable`, `.mark` or
    /// `.boundary` knows exactly which field to re-measure. `ignorable` is the code point the
    /// boundary rule answers true on when it is still holding the query —
    /// `pal_collation.c` 1116, `"o\u0000".StartsWith("o")` — and `mark` is the code point
    /// it answers false on, the one whose collation element weighs as nothing at the primary level
    /// and something at the secondary, which is what the boundary of a prefix turns on and which
    /// sits at 1118 with the comment `"ö".StartsWith("o")`. The two sets are
    /// disjoint and measured so. `boundary` is not a set: it is the rule's own answers, row for
    /// row, over an alphabet chosen so that every branch of the four at 1110-1122 is reached.
    /// docs/testing/oracles/avatar-picker-packets.md says the top-level field is the one that
    /// *names* the machine and that `ignorable` is the one field of the row the host decides;
    /// `mark` and `boundary` join it, and the top-level field is still the only one that *names*
    /// the machine.
    /// </summary>
    static JsonObject CultureRow()
    {
        // The pin's own two calls, not a copy of them: `Culture.cs` 99-102 sets the current
        // thread's and 104-107 the process default, and `ProcessSetupService.Apply`
        // (31-35) makes both at startup because both options default to true
        // (`ProcessSetupOptions.cs` 18-19).
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();

        var pairs = new JsonArray
        {
            Pair("nfc-name-under-an-nfd-query",
                "One code point for the accented E in the name, two in the query. The brief's first half.",
                "José", "josé"),
            Pair("nfd-name-under-an-nfc-query",
                "The other way round, with a capital in the query that 310 lower-cases away.",
                "josé", "José"),
            Pair("an-accented-name-under-a-query-without-the-accent",
                "The pair that decides whether the acute is a difference at all: en-US, an accented letter and its "
                + "base letter are not the same letter, and this is false under all eight comparisons. It is the pair "
                + "a Rust port that folds accents away — and one that compares at a collation strength where a "
                + "diacritic is ignorable — would answer true, so it is the constraint that rules both out.",
                "José", "jose"),
            Pair("a-name-without-the-accent-under-an-accented-query",
                "The mirror of the pair above.",
                "Jose", "josé"),
            Pair("a-capital-accented-name-under-a-lower-query",
                "Case alone, no accent. Both sides are lower-cased before any comparison is applied, so after 310 and "
                + "317 the two strings are byte-identical and every comparison — the two ordinal ones included — says "
                + "true. This is the row that shows the lower-casing doing the work here and not the comparison.",
                "Éclair", "éclair"),
            Pair("a-dotted-capital-I-under-a-plain-i",
                "U+0130 lower-cases under en-US to a single U+0069, and `ToLowerInvariant` leaves it alone. Rust's "
                + "`char::to_lowercase` follows Unicode's full mapping instead and gives U+0069 U+0307, a combining "
                + "dot above, so a port that lower-cases with `to_lowercase` and then compares ordinally answers "
                + "false where the pin answers true. The divergence is in the lower-casing and not in the "
                + "comparison: `current_culture` agrees with `pin_expression_317` on every row in this array. The "
                + "case mapping behind it is a property of the runtime the top-level `runtime` field names and not "
                + "of the culture data the collator carries, so the whole-range measurement of it is written out in "
                + "notice/q953-name-prefix-normalization.md and not held here; `ignorable` below is the other half "
                + "of the rule and this fixture does hold it. `lower_is_invariant` is false on this row and on the "
                + "two dotted-I rows below it and on no other.",
                "İstanbul", "istanbul"),
            Pair("a-sharp-s-against-two-s",
                "Whether the culture expands U+00DF. en-US does not; a Turkish or German rule would.",
                "straße", "strasse"),
            Pair("an-ae-ligature-against-two-letters",
                "Whether the culture expands U+00C6. en-US does not.",
                "Ægir", "aegir"),
            Pair("an-empty-query",
                "The empty query lower-cases to the empty string and every name starts with it, which is why an empty "
                + "search answers the whole cache and why `initialise-seeds-two-system-users-into-the-cache` has the "
                + "answer it has.",
                "Resident", ""),
            Pair("a-query-longer-than-the-name",
                "A prefix one code unit longer than the name it is tested against, in the NFD spelling.",
                "josé", "joséz"),
            Pair("a-plain-prefix-of-an-accented-name",
                "The ordinary case a viewer's typing produces: three ASCII letters of a four-letter accented name.",
                "Renée", "ren"),
            Pair("a-dotted-capital-I-pek",
                "The dotted capital I on the second name the review checked, `İpek` under `ipek`. The lower-cased "
                + "name here is four code points for a four-code-point name, with no combining dot above, which is "
                + "the whole of what the Rust side has to reproduce; `lower_is_invariant` is false for the same "
                + "reason it is false on `İstanbul`.",
                "İpek", "ipek"),
            Pair("a-dotted-capital-I-in-the-middle-of-a-name",
                "The dotted capital I is not only a first letter. 317 lower-cases the whole name before it compares "
                + "anything, so a capital in the middle goes through the same case mapping as one at the front, and "
                + "the query reaches it: `maile` is a prefix of `maile`.",
                "Maİle", "maile"),
            Pair("a-join-control-in-the-name-and-not-in-the-query",
                "A Persian name — م ه س ا, mahsa — entered with its U+200C zero-width non-joiner between the ه and "
                + "the س, and a query entered without it. The one-argument `StartsWith` at 317 weighs U+200C as "
                + "having no weight at all, so the name is found. `ignorable` below records the whole of that set "
                + "rather than this one character: every code point in U+0000..U+10FFFF asked this same question of "
                + "this same culture.",
                "مه‌سا", "مهسا"),
            Pair("a-join-control-in-the-query-and-not-in-the-name",
                "The mirror. Both sides are weighed by the same collation, so which side carries the join control "
                + "decides nothing; a port that strips it has to strip it from both.",
                "مهسا", "مه‌سا"),
            Pair("a-dotted-capital-I-in-the-query",
                "The dotted capital I on the query side rather than the name side, which is the side 310 keys once "
                + "per search. The pin lower-cases the query with the same `ToLower` and then compares, so `İstanbul` "
                + "as a query finds `istanbul` as a name; the two dotted-I rows above cover the name side.",
                "istanbul", "İstanbul"),
            Pair("a-combining-mark-separated-from-its-letter-by-a-join-control",
                "The pair that says a join control between a letter and its mark is weighed as nothing and that "
                + "the acute on the far side of it still meets the query's. The name is `e`, U+200C and U+0301 — a "
                + "letter, a join control, and the acute that would compose with that letter — and the query is "
                + "the precomposed U+00E9, which decomposes to `e` and U+0301. The pin weighs the control as "
                + "nothing and holds the query in place across it, so the name's acute meets the query's acute "
                + "and the answer is true. A port that decomposed both sides and then compared the two streams "
                + "ordinally, with no ignorable branch on either, reaches U+200C against U+0301 and answers "
                + "false. This row's first version argued the order of two steps instead, compose before dropping "
                + "against dropping before composing, and the rule no longer has either: nothing composes and "
                + "nothing is dropped, so both of those orders answer true here and the claim went with them. A "
                + "strip answers true here too — the name keys to `e` and U+0301, exactly as the query does — and "
                + "the pairs it reddens instead are `a-join-control-between-a-letter-and-its-mark` and "
                + "`a-join-control-then-a-mark-under-a-query-carrying-the-join-control`.",
                "e‌́", "é"),
            Pair("an-arabic-name-with-marks-under-its-first-letter",
                "The review's first case and the one that found the boundary rule. The ayn with its fathan, the"
                + "lam with its kasratan and the yeh with its shadda, queried under the ayn alone. The ayn weighs"
                + "as a primary weight and each of the three marks after it weighs as nothing at the primary level"
                + "and something at the secondary, so when the query's collation elements run out the name's next"
                + "element is a combining character with no primary weight of its own, and SimpleAffix_Iterators —"
                + "the routine GlobalizationNative_StartsWith reaches for CompareOptions.None, at pal_collation.c"
                + "1118 — answers false on exactly that test. The name is not found under the ayn, where a rule"
                + "that compared code points after decomposing found it: NFD leaves the fatha standing where it"
                + "is, because nothing composes with an ayn, and the code-point prefix then holds. The `mark` field"
                + "below is the whole of that set rather than these six code points, and 678 code points in 163"
                + "ranges of it is what the Rust table holds.",
                "عَلِيّ", "ع"),
            Pair("a-hebrew-name-with-marks-under-its-first-letter",
                "The same boundary in the second script the review named. The shin with its qamats and its shin"
                + "dot, then the lamed, the vav with its holam and the final mem, queried under the shin alone. The"
                + "shin dot is the reason this pair is not the same question as the one above: it is a mark the"
                + "name carries on a letter that has one throughout, so a rule that folded marks away would find"
                + "this name and a rule that compared only at the primary level would too, and the pin answers"
                + "neither. U+05C1 is in the `mark` set at 005B0..005BC and U+05B8 is in it at the same range, so"
                + "both the qamats and the dot are boundary characters and the first of them is the one that"
                + "decides.",
                "שָׁלוֹם", "ש"),
            Pair("an-arabic-letter-with-a-fatha-under-the-letter",
                "The minimal form of the pair above: one letter, one mark, one code point of query. It is here"
                + "because the review's two names each carry three marks and a reader could take the rule to need"
                + "more than one to see it. It answers false for the same reason and reddens the same assertion if"
                + "the boundary branch is dropped, and it is the pair that a port can carry in a unit test without"
                + "an Arabic keyboard: `ع` is U+0639 and its fathan is U+064E, and U+064E is the second code point"
                + "of the first `mark` range.",
                "عَ", "ع"),
            Pair("a-join-control-between-a-letter-and-its-mark",
                "The boundary rule read from the other direction, and the pair that keeps the rule from being a"
                + "patch on the two names above. The name is `a`, U+200C and U+0301 — a letter, a join control the"
                + "comparison weighs as nothing, and the acute that would compose with that letter — and the query"
                + "is `a`. The name's first element after the match is the join control and not the acute, and"
                + "pal_collation.c 1116 returns true on that branch before it ever reaches the combining-character"
                + "test at 1118. So the resident IS found, where a rule that looked only at whether a mark follows"
                + "the match would lose them. It is also the pair that says the control is an element the walk"
                + "skips rather than a code point a port drops: the acute sits one element further on, so a port"
                + "that dropped the control before comparing finds the acute immediately after the match, the"
                + "boundary branch turns it away and the resident is lost. A strip reddens this pair and"
                + "`a-join-control-then-a-mark-under-a-query-carrying-the-join-control` below it and no other of"
                + "the twenty-five.",
                "a‌́", "a"),
            Pair("a-mark-then-a-join-control-after-the-match",
                "The mirror of the pair above with the two swapped: `a`, U+0301 and U+200C. Now the name's first"
                + "element after the match is the acute and not the join control, so the combining-character test"
                + "at pal_collation.c 1118 fires and the answer is false. The two pairs together are the whole of"
                + "the boundary branch: which of the two code points comes first decides the answer, and no rule"
                + "that only asks whether a mark is present answers both. A port that scanned the name for marks"
                + "anywhere after the match would answer false here and true there, and would be wrong about one of"
                + "them whichever way it chose.",
                "á‌", "a"),
            Pair("a-join-control-then-a-mark-under-a-query-carrying-the-join-control",
                "The join control on both sides, with a mark after it on the name side only. The query keys to"
                + "`aa` — the control is weighed as nothing on that side too — and the name's first element after"
                + "the match is again the control, so the answer is true. It is the two-control case the Persian"
                + "pairs above do not reach: those carry the control between two letters and compare a"
                + "five-code-point name against a four, and here the control sits between the match and a mark that"
                + "does not compose with it, U+064E the fatha after two Latin `a`s. The name is found and the fatha"
                + "is simply not there to matter. It is also the one pair of the twenty-five whose answer turns on"
                + "the order of the two ignorable lookups: the query's control is skipped without the name moving,"
                + "so the element the boundary branch decides on is still the control and not the fatha, and a"
                + "port that skipped the name's control first moves that element on to the fatha, which weighs as"
                + "nothing at the primary level and something at the secondary one, and turns the answer to false."
                + "That is the order of the two lookups in `walks`, pal_collation.c 1127 before 1131, and reversing"
                + "them reddens this pair alone of the twenty-five.",
                "aa‌َ", "aa‌"),
            Pair("a-decomposed-name-under-a-composed-query",
                "The boundary at the end of the name rather than in the middle of it, and the pair that pins down"
                + "where a port has to look. The name is `jose` and U+0301 and the query is the precomposed U+00E9;"
                + "both sides key to the same content and the name runs out exactly where the query does, so there"
                + "is no next element and the answer is true. A port that located the boundary by counting code"
                + "points of the composed form rather than of the keyed form stops one code point early here — the"
                + "composed query has four and the decomposed name has five — finds U+0301 where nothing follows,"
                + "and loses the resident. The pair above it, `a-dotted-capital-I-under-a-plain-i`, is the same"
                + "question with the lower-casing in the way instead of the composition.",
                "josé", "josé"),
            Pair("a-spacing-mark-with-a-primary-weight-of-its-own",
                "The negative control for `mark`, and the pair that keeps it from being read as every combining"
                + "mark in Unicode. The name is three `a`s and the Devanagari vowel sign I, U+093F, which is a"
                + "spacing mark of category Mc and carries a primary weight of its own in this collation. The"
                + "boundary branch's test is primary zero and secondary not zero, and U+093F fails the first half"
                + "of it, so the name is found. Of the 934 code points Python's unicodedata gives a nonzero"
                + "canonical combining class, 458 are in `mark` and 476 are not, and U+093F is one of the 476; it"
                + "is the pair that says which half of the question it is in. The Devanagari pair"
                + "`a-dotted-capital-I-pek` does not cover this, because that one turns on the lower-casing of"
                + "U+0130 and not on a boundary at all.",
                "aaaि", "aaa"),
        };

        return new JsonObject
        {
            ["installed_by"] =
                "Culture.SetCurrentCulture() and Culture.SetDefaultCurrentCulture() (Culture.cs 99-107), the two "
                + "calls ProcessSetupService.Apply (ProcessSetupService.cs 31-35) makes at startup, both options "
                + "defaulting to true (ProcessSetupOptions.cs 18-19). The culture the pin's 310 and 317 read is "
                + "therefore the one this row installed, not the host's.",
            ["culture"] = CultureInfo.CurrentCulture.Name,
            ["default_thread_current"] = CultureInfo.DefaultThreadCurrentCulture?.Name,
            ["lcid"] = CultureInfo.CurrentCulture.LCID,
            ["expression_at_310_and_317"] =
                "string q = query.ToLower(); ... if (data.FirstName.ToLower().StartsWith(q) || "
                + "data.LastName.ToLower().StartsWith(q)) — the parameterless ToLower and the one-argument StartsWith, "
                + "both of which read the current culture",
            ["pairs"] = pairs,
            ["ignorable"] = IgnorableRow(),
            ["mark"] = MarkRow(),
            ["boundary"] = BoundaryRow(),
        };
    }

    /// <summary>
    /// One pair, measured as a bare string test and then under every comparison the
    /// framework offers, so that the rule 317 applies is the one the recording shows rather
    /// than the one assumed.
    /// </summary>
    static JsonObject Pair(string name, string why, string first, string query)
    {
        string lowerFirst = first.ToLower();
        string lowerQuery = query.ToLower();

        return new JsonObject
        {
            ["name"] = name,
            ["why"] = why,
            ["first"] = first,
            ["first_codepoints"] = CodePoints(first),
            ["query"] = query,
            ["query_codepoints"] = CodePoints(query),
            ["lower_first"] = lowerFirst,
            ["lower_first_codepoints"] = CodePoints(lowerFirst),
            ["lower_query"] = lowerQuery,
            ["lower_query_codepoints"] = CodePoints(lowerQuery),
            ["lower_invariant_first"] = first.ToLowerInvariant(),
            ["lower_is_invariant"] = lowerFirst == first.ToLowerInvariant(),
            ["pin_expression_317"] = lowerFirst.StartsWith(lowerQuery),
            ["current_culture"] = lowerFirst.StartsWith(lowerQuery, StringComparison.CurrentCulture),
            ["current_culture_ignore_case"] = lowerFirst.StartsWith(lowerQuery, StringComparison.CurrentCultureIgnoreCase),
            ["invariant_culture"] = lowerFirst.StartsWith(lowerQuery, StringComparison.InvariantCulture),
            ["invariant_culture_ignore_case"] = lowerFirst.StartsWith(lowerQuery, StringComparison.InvariantCultureIgnoreCase),
            ["ordinal"] = lowerFirst.StartsWith(lowerQuery, StringComparison.Ordinal),
            ["ordinal_ignore_case"] = lowerFirst.StartsWith(lowerQuery, StringComparison.OrdinalIgnoreCase),
            ["equals_current_culture"] = string.Equals(lowerFirst, lowerQuery, StringComparison.CurrentCulture),
            ["equals_ordinal"] = string.Equals(lowerFirst, lowerQuery, StringComparison.Ordinal),
        };
    }

    /// <summary>
    /// The code points the one-argument `StartsWith` at 317 weighs as having no weight at all,
    /// asked of every code point in U+0000..U+10FFFF rather than of the twenty-five pairs above,
    /// because a table taken from a sample of pairs is the shape Q860's three reviews each found
    /// another name wrong under.
    ///
    /// For each `c` the question is a pair's own question with `c` put between two ASCII letters:
    /// does `("Qa" + c + "Zb").ToLower()` begin with `"QaZb".ToLower()`? The letters are ASCII on
    /// purpose — they carry no accent to hide a difference behind and no second lower-cased form
    /// to compare with — and U+005A and U+007A are left out because `Z` and `z` both lower-case to
    /// `z`, which would make the prefix hold for a reason that has nothing to do with `c`. Neither
    /// appears in the result, which is the check that the exclusion was necessary and harmless.
    /// Surrogates cannot occur in a C# string and so cannot occur in a name.
    ///
    /// Each hit is written as an inclusive range over the code points it covers, in increasing
    /// order, with the count of the code points behind them so a reader can see the ranges are the
    /// whole of the set and not a list of the interesting ones. 111 of the 112 code points in
    /// U+0300..U+036F are *not* in it, U+034F the combining grapheme joiner being the one that is, and
    /// that is a result rather than an oversight: it is why `an-accented-name-under-a-query-without-
    /// the-accent` is false, and why a rule that folded accents away would answer true where the
    /// pin answers false.
    ///
    /// This is one of the three fields of `search.culture` whose value the host decides and not
    /// the pin, beside the top-level `runtime`; `mark` and `boundary` join it, and see the note on
    /// `CultureRow`, which names all three. The ranges are a function of the runtime's collation
    /// data, and `runtime` is the field that names it.
    /// </summary>
    static JsonObject IgnorableRow()
    {
        string lower = "QaZb".ToLower();
        var hits = new List<int>();
        var excluded = new List<int>();

        for (int codePoint = 0; codePoint <= 0x10FFFF; codePoint++)
        {
            if (codePoint is >= 0xD800 and <= 0xDFFF)
            {
                continue;
            }

            if (codePoint is 0x005A or 0x007A)
            {
                excluded.Add(codePoint);
                continue;
            }

            string probe = "Qa" + char.ConvertFromUtf32(codePoint) + "Zb";
            if (probe.ToLower().StartsWith(lower))
            {
                hits.Add(codePoint);
            }
        }

        var ranges = new JsonArray();
        for (int index = 0; index < hits.Count; )
        {
            int start = hits[index];
            int end = start;
            while (index + 1 < hits.Count && hits[index + 1] == end + 1)
            {
                index++;
                end = hits[index];
            }

            ranges.Add(new JsonArray { start, end });
            index++;
        }

        return new JsonObject
        {
            ["probe"] =
                "does (\"Qa\" + c + \"Zb\").ToLower() start with \"QaZb\".ToLower(), over every code point in "
                + "U+0000..U+10FFFF, under the culture this row installed",
            ["culture"] = CultureInfo.CurrentCulture.Name,
            ["scanned"] = 0x110000 - 2048 - excluded.Count,
            ["excluded"] = new JsonArray { 0x005A, 0x007A },
            ["count"] = hits.Count,
            ["range_count"] = ranges.Count,
            ["ranges"] = ranges,
        };
    }

    /// <summary>
    /// The code points whose collation element weighs as nothing at the primary level and as
    /// something at the secondary one — the marks the pinned culture turns away at the
    /// **boundary** of a prefix, asked of every code point in U+0000..U+10FFFF for the same
    /// reason <see cref="IgnorableRow"/> is asked of all of them.
    /// </summary>
    /// <remarks>
    /// The question is not <c>StartsWith</c>'s own but the one its last call answers. The
    /// one-argument <c>StartsWith</c> at <c>UserManagementModule.cs</c> 317 is
    /// <c>String.Comparison.cs</c> 1087's <c>CompareInfo.IsPrefix(this, value,
    /// CompareOptions.None)</c>, which <c>CompareInfo.Icu.cs</c> 314 sends to
    /// <c>GlobalizationNative_StartsWith</c>, which <c>pal_collation.c</c> 1225 sends to
    /// <c>SimpleAffix</c> and 1082 to <c>SimpleAffix_Iterators</c>. That routine walks the
    /// query's collation elements and the name's in lockstep, dropping the ignorable ones on
    /// both sides and comparing the rest at the collator's own strength; and when the query
    /// runs out it decides on the name's **next element alone**, at 1110-1122:
    ///
    /// <list type="bullet">
    ///   <item>the name ran out too — true</item>
    ///   <item>the name's next element is ignorable — true, and the comment beside it is
    ///        <c>"o\u0000".StartsWith("o")</c></item>
    ///   <item>its primary weight is zero and its secondary weight is not — <b>false</b>, and
    ///        the comment beside that is <c>"o\u0308".StartsWith("o")</c></item>
    ///   <item>anything else — true</item>
    /// </list>
    ///
    /// So the boundary needs one set and not two: the ignorable code points, which
    /// <see cref="IgnorableRow"/> already holds, and these. For each <c>c</c> the question is
    /// the third line's own, asked with <c>c</c> put between an ASCII letter and a second ASCII
    /// letter: does <c>("Qa" + c + "Zb").ToLower()</c> **not** begin with
    /// <c>"Qa".ToLower()</c>? The probe string is the ignorable row's with the tail taken off,
    /// so that a hit can only come from <c>c</c> and not from what follows it. No code point is
    /// excluded here as the ignorable row excludes U+005A and U+007A: the tail is gone, so
    /// <c>Z</c> and <c>z</c> lower-case to the same letter and neither can answer anything but
    /// true. Surrogates cannot occur in a C# string and so cannot occur in a name, and they are
    /// the only difference between this row's scan and the probe's own, which ran over all
    /// 1114112 code points and found no hit among them.
    ///
    /// Two counts beside the ranges say the branch looks at one element and no further, and
    /// each is the whole range asked a second question. <c>join_control_before</c> is the
    /// number of code points for which <c>("Qa" + U+200C + c + "Zb").ToLower()</c> does
    /// **not** begin with <c>"Qa".ToLower()</c>; the answer is zero for every code point,
    /// because a join control is ignorable and the ignorable branch returns true before the
    /// combining-character test is reached, whatever follows it. <c>join_control_after</c> is
    /// the number for which <c>("Qa" + c + U+200C + "Zb").ToLower()</c> does not; it equals
    /// <c>count</c> exactly, because a mark still answers false with a join control behind it
    /// and nothing else in the range does. Both were measured over the whole range by the
    /// probe in <c>.scratch/r4-probe5</c> before this row was written, and this row is the
    /// measurement the committed fixture carries.
    ///
    /// <c>nonstarter_count</c> and <c>nonstarter_in_mark</c> are the two figures the doc
    /// comment on <c>MARK</c> in <c>name_prefix.rs</c> quotes, and they are a Python
    /// measurement rather than a .NET one: <c>unicodedata.combining</c> over the same range
    /// gives 934 code points a nonzero canonical combining class, of which 458 are in this set
    /// and 476 are not. They are recorded here so the figure the Rust side quotes has a place
    /// in the file that carries the measurement, and so a reader can see the set is not the set
    /// of marks in the Unicode sense — <c>a-spacing-mark-with-a-primary-weight-of-its-own</c>
    /// is one of the 476, and it is why a port cannot gate an incremental composition on
    /// <c>!is_mark(code)</c> and expect to be right about every code point.
    /// </remarks>
    static JsonObject MarkRow()
    {
        string lower = "Qa".ToLower();
        string control = "\u200C";
        var hits = new List<int>();
        int beforeCount = 0;
        int afterCount = 0;

        for (int codePoint = 0; codePoint <= 0x10FFFF; codePoint++)
        {
            if (codePoint is >= 0xD800 and <= 0xDFFF)
            {
                continue;
            }

            string one = char.ConvertFromUtf32(codePoint);
            if (!("Qa" + one + "Zb").ToLower().StartsWith(lower))
            {
                hits.Add(codePoint);
            }

            if (!("Qa" + control + one + "Zb").ToLower().StartsWith(lower))
            {
                beforeCount++;
            }

            if (!("Qa" + one + control + "Zb").ToLower().StartsWith(lower))
            {
                afterCount++;
            }
        }

        var ranges = new JsonArray();
        for (int index = 0; index < hits.Count; )
        {
            int start = hits[index];
            int end = start;
            while (index + 1 < hits.Count && hits[index + 1] == end + 1)
            {
                index++;
                end = hits[index];
            }

            ranges.Add(new JsonArray { start, end });
            index++;
        }

        return new JsonObject
        {
            ["probe"] =
                "does (\"Qa\" + c + \"Zb\").ToLower() NOT begin with \"Qa\".ToLower(), over every code "
                + "point in U+0000..U+10FFFF under the culture this row installed, and the same "
                + "question asked with U+200C before and after c, which is what the two counts "
                + "below are for",
            ["rule"] =
                "pal_collation.c 1110-1122, SimpleAffix_Iterators: when the query's elements run "
                + "out the name's next element decides alone, and a combining character whose "
                + "primary weight is zero and whose secondary weight is not answers false",
            ["culture"] = CultureInfo.CurrentCulture.Name,
            ["scanned"] = 0x110000 - 2048,
            ["count"] = hits.Count,
            ["range_count"] = ranges.Count,
            ["ranges"] = ranges,
            ["join_control_before"] = beforeCount,
            ["join_control_after"] = afterCount,
            ["nonstarter_count"] = 934,
            ["nonstarter_in_mark"] = 458,
        };
    }

    /// <summary>
    /// The boundary rule's own corpus: every string of the recorded lengths over the recorded
    /// atoms, every prefix of each, and the answer the pin's expression gave for the pair.
    /// </summary>
    /// <remarks>
    /// The pairs beside this row say the rule answers the cases the review named. This one says
    /// it answers every case a boundary can be built from over an alphabet chosen for the
    /// question, and it is what lets the Rust side be checked against the pin over 956 rows
    /// rather than over eight.
    ///
    /// The twelve atoms are the ones a prefix boundary can turn on and nothing else: three
    /// Latin letters that differ at the primary level or not at all (<c>a</c>, <c>A</c> and
    /// <c>e</c>), one precomposed letter with the combining acute that composes onto it, the
    /// join control, an Arabic letter and its fatha, a Hebrew letter and its qamats, a
    /// Devanagari spacing mark that carries a primary weight of its own, and the dotted capital
    /// I that lower-cases to one code point. Those cover both halves of the boundary rule — the
    /// ignorable code point at <c>pal_collation.c</c> 1116 and the primary-zero code point at
    /// 1118 — plus U+093F, the mark outside the second set that separates the two, plus the
    /// composition case and the case-folding case the pin's own expression is sensitive to. The
    /// five atoms used at length three are the ones whose interaction at three code points is
    /// not decided by their interaction at two: <c>a</c>, U+00E9, U+0301, U+200C and U+064E.
    ///
    /// Every prefix of every string is a row, the empty prefix included, because the empty query
    /// is the boundary's other extreme and the pin answers it from <c>String.Comparison.cs</c>
    /// 1097's own short circuit rather than from any collation element. Rows are
    /// <c>[name, query, answer]</c> in that order, the answer being
    /// <c>name.ToLower().StartsWith(query.ToLower())</c> under the culture this row's caller
    /// installed.
    ///
    /// The enumeration spec — <c>atoms</c>, <c>triple_atoms</c> and <c>lengths</c> — is recorded
    /// beside the rows so a reader can see the corpus is the whole of what was asked and not a
    /// selection, and so the Rust test can check the row count against a spec rather than against
    /// a figure typed twice. <c>count</c> and <c>true_count</c> are the two the walk produced.
    ///
    /// Like <c>ignorable</c> and <c>mark</c> this is a function of the runtime's collation data
    /// and not of the pin's C#: an answer is whatever the collator says about these two strings,
    /// so a host with different ICU data could answer a row differently. It is recorded anyway
    /// for the same reason the other two are, and the top-level <c>runtime</c> field names the
    /// machine it came from.
    /// </remarks>
    static JsonObject BoundaryRow()
    {
        int[] atoms = [0x0061, 0x0041, 0x00E9, 0x0065, 0x0301, 0x200C, 0x0639, 0x064E,
                      0x05E9, 0x05B8, 0x093F, 0x0130];
        int[] tripleAtoms = [0x0061, 0x00E9, 0x0301, 0x200C, 0x064E];
        int[] lengths = [1, 2, 3];

        // The corpus is a char[] and every prefix of it is therefore a valid string, which is
        // what makes `new string(current)` and the substring below it well defined. A code
        // point above U+FFFF would need a surrogate pair and would not survive either, so the
        // bound is checked rather than assumed.
        if (atoms.Any(cp => cp is < 0 or > 0xFFFF) || tripleAtoms.Any(cp => cp is < 0 or > 0xFFFF))
        {
            throw new InvalidOperationException("a boundary atom is outside the BMP");
        }

        var rows = new JsonArray();
        int trueCount = 0;

        foreach (int length in lengths)
        {
            int[] alphabet = length == 3 ? tripleAtoms : atoms;
            Walk(alphabet, length, 0, new char[length], rows, ref trueCount);
        }

        return new JsonObject
        {
            ["atoms"] = new JsonArray(atoms.Select(cp => (JsonNode)cp).ToArray()),
            ["triple_atoms"] = new JsonArray(tripleAtoms.Select(cp => (JsonNode)cp).ToArray()),
            ["lengths"] = new JsonArray(lengths.Select(n => (JsonNode)n).ToArray()),
            ["probe"] =
                "name.ToLower().StartsWith(query.ToLower()) under the culture this row's caller "
                + "installed, over every prefix of every string of the recorded lengths over the "
                + "recorded atoms",
            ["row_shape"] = "[name, query, answer]",
            ["count"] = rows.Count,
            ["true_count"] = trueCount,
            ["rows"] = rows,
        };
    }

    /// One depth-first walk of the corpus: every string of `length` code points over `alphabet`,
    /// in increasing index order, and every prefix of each as a row.
    static void Walk(int[] alphabet, int length, int depth, char[] current, JsonArray rows,
        ref int trueCount)
    {
        if (depth == length)
        {
            string name = new string(current);
            for (int take = 0; take <= length; take++)
            {
                string query = name.Substring(0, take);
                bool answer = name.ToLower().StartsWith(query.ToLower());
                if (answer)
                {
                    trueCount++;
                }

                rows.Add(new JsonArray { name, query, answer });
            }

            return;
        }

        foreach (int codePoint in alphabet)
        {
            current[depth] = (char)codePoint;
            Walk(alphabet, length, depth + 1, current, rows, ref trueCount);
        }
    }
}
