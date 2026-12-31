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
using System.Net;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;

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
}