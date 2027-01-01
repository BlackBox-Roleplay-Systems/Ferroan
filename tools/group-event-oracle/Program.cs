// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The bytes the pin's caps event queue carries for one agent's group membership
// rows, recorded from the assembly that writes them.
//
// `LLClientView.SendAgentGroupDataUpdate` (`LLClientView.cs` 4216-4247 at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) asks the scene for `IEventQueue`
// (4221) and, while that is not null, hands the rows to
// `EventQueueGetHandlers.GroupMembershipData` (4224) and sends no packet; the
// 389 is its `else` (4228-4246), and the message template marks 389
// `UDPDeprecated`. The handler (307-349) builds its element with the
// `LLSDxmlEncode2` Add* family, in the `UtopiaSkye.OpenMetaverse.StructuredData`
// 1.2.9 package (assembly version 1.2.0.0) the pin's `Directory.Build.props` 32
// references. Two of its elements are not the packet's: `GroupPowers` is a C#
// `ulong` and its `AddElem` overload writes `<binary>` over eight big-endian
// bytes rather than an integer, and `GroupName` goes to `AddElem` whole where
// the packet branch cuts it through `Util.StringToBytes256` (4239). This oracle
// runs the assembly over the row shapes and writes each case's exact bytes to
// the fixture the ferroan-client tests read.
//
// It does not run Ferroan, builds no Tranquillity source and needs no pin
// checkout: the package version is the whole stack. What it transcribes is
// `EventQueueGetHandlers.cs`'s own Add* sequence — `StartEvent` (48-56),
// 311-313, the zero-row branch (315-318), the row loop (322-336), the
// `NewGroupData` loop (338-345) and `EndEventToBytes` (68-73) — and the element
// order, key names and branch test are read off that source, not off the
// assembly. Ordinary `cargo xtask check` does not run it.
//
// The same run writes a second recording, `avatar-groups-reply.txt`, for the one
// other place in the pin that puts these rows on the caps queue:
// `LLClientView.SendAvatarGroupsReply` (4176-4214 at the same pin), which
// `UserProfileModule.ProcessRequest` raises third for a resident's page
// (186-187, 198-199 and 210-211). It is **not** the handler above and not the
// (173) packet: the message is `AvatarGroupsReply`, `AgentData` carries two keys
// and not one, there is no `NewGroupData`, and the row map takes `GroupTitle`
// and drops `AcceptNotices` and `Contribution` — the pin's own comment at
// 4183-4184 says viewers ignore both. Its row order therefore differs from
// `events.txt`'s, and a recording of one cannot stand in for the other. What the
// two share is the assembly, so the `ulong` powers rule is measured twice and
// not reasoned about once.
using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenMetaverse.StructuredData;

string version = typeof(LLSDxmlEncode2).Assembly.GetName().Version?.ToString() ?? "?";
if (version != "1.2.0.0")
{
    Console.Error.WriteLine(
        $"structured-data {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse.StructuredData 1.2.9)");
    return 1;
}

if (args.Length < 1)
{
    Console.Error.WriteLine("usage: GroupEventOracle <output-directory>");
    return 1;
}

// The three seed agents and the two seeded groups of
// fixtures/group-memberships/seed.sql, so the row cases and the membership
// recording describe one store. `case no-rows` is the non-member's answer and
// takes the handler's zero-length branch (315-318); the other four are the
// shapes the event carries that the seeded rows do not reach — a powers value
// past 32 bits, a name carrying markup, a name that is empty.
UUID member = new("00000000-0000-0000-0000-000000000001");
UUID nonmember = new("00000000-0000-0000-0000-000000000003");
UUID east = new("00000000-0000-0000-0000-00000000000a");
UUID west = new("00000000-0000-0000-0000-00000000000b");
UUID insignia = new("00000000-0000-0000-0000-00000000000c");

(string Name, UUID Agent, Row[] Rows)[] cases =
{
    ("no-rows", nonmember, []),
    (
        "seeded-rows",
        member,
        [
            // The member's two rows exactly as fixtures/group-memberships/
            // active-membership.json records them: both insignia nil, both
            // contributions zero, West's powers zero. The empty title is the
            // seeded store's own — `active-membership.json` carries no role
            // name for either — and the handler above never writes it.
            new(east, 33554440UL, true, UUID.Zero, 0, "East", true, ""),
            new(west, 0UL, true, UUID.Zero, 0, "West", true, ""),
        ]
    ),
    (
        "wide-powers",
        member,
        [new(east, 0x1_0000_0000UL, true, insignia, 42, "Test Group", true, "")]
    ),
    (
        "markup-name",
        member,
        [new(west, 7UL, false, insignia, -42, "A & B <c> \"d\" 'e'", false, "")]
    ),
    ("empty-name", member, [new(west, 0UL, false, UUID.Zero, 0, "", false, "")]),
};

// The two viewers `SendAvatarGroupsReply` is called for. `member` is the
// recipient — the pin's `m_agentId`, the id the event is enqueued to (4213) and
// the `AgentData.AgentID` it writes (4187) — and `nonmember` is the avatar the
// page is about, the sender's `avatarID` argument (4176) and the
// `AgentData.AvatarID` beside it (4188). The two are different in three of the
// four cases and the same in one, which is the whole of `notSameAvatar` (4191).
UUID recipient = member;
UUID about = nonmember;

(string Name, UUID Recipient, UUID About, Row[] Rows)[] replyCases =
{
    // The viewer's own page: `avatarID == m_agentId`, so `notSameAvatar` (4191)
    // is false and the filter at 4199-4200 drops nothing. East lists in the
    // profile and West does not, so the two rows together are what the filter
    // costs: `others-page` feeds the same two rows to a viewer looking at this
    // one's page and only East survives.
    (
        "own-page",
        recipient,
        recipient,
        [
            new(east, 33554440UL, true, UUID.Zero, 0, "East", true, "Member"),
            new(west, 0UL, true, UUID.Zero, 0, "West", false, ""),
        ]
    ),
    (
        "others-page",
        recipient,
        about,
        [
            new(east, 33554440UL, true, UUID.Zero, 0, "East", true, "Member"),
            new(west, 0UL, true, UUID.Zero, 0, "West", false, ""),
        ]
    ),
    // 156-157's `GetMembershipData` answering an empty array rather than null:
    // the sender is called and takes 4192-4193's `AddEmptyArray`. A null answer
    // never reaches it, because 186-187, 198-199 and 210-211 all test
    // `agentGroups is not null` first.
    ("no-rows", recipient, about, []),
    // The two elements this event has that `events.txt` does not measure for the
    // same row: `GroupTitle` at 4202, and the powers past 32 bits at 4201 whose
    // carry lands in the fifth big-endian byte.
    (
        "wide-powers-title",
        recipient,
        about,
        [new(east, 0x1_0000_0000UL, true, insignia, 42, "Test Group", true, "Owner")]
    ),
};

Directory.CreateDirectory(args[0]);
string path = Path.Combine(args[0], "events.txt");
using (var writer = new StreamWriter(
           File.Open(path, FileMode.Create, FileAccess.Write, FileShare.Read),
           new UTF8Encoding(encoderShouldEmitUTF8Identifier: false)))
{
    // Explicit LF rather than WriteLine: Environment.NewLine is CRLF on Windows,
    // which a fixture regenerated there would carry into every line the client's
    // helper compares against the env-line prefix, as tools/alert-bytes-oracle
    // does for the same reason.
    writer.Write($"env structured-data={version}\n");
    foreach ((string name, UUID agent, Row[] rows) in cases)
    {
        byte[] bytes = Encode(agent, rows);
        string outHex = bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);
        writer.Write(
            $"case {name} in={Canonical(agent, rows)} out={outHex}\n"
        );
    }
}
Console.WriteLine($"wrote {path}: {cases.Length} cases, structured-data {version}");

string replyPath = Path.Combine(args[0], "avatar-groups-reply.txt");
using (var writer = new StreamWriter(
           File.Open(replyPath, FileMode.Create, FileAccess.Write, FileShare.Read),
           new UTF8Encoding(encoderShouldEmitUTF8Identifier: false)))
{
    writer.Write($"env structured-data={version}\n");
    foreach ((string name, UUID rcpt, UUID subj, Row[] rows) in replyCases)
    {
        byte[] bytes = EncodeAvatarGroupsReply(rcpt, subj, rows);
        string outHex = bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);
        writer.Write(
            $"case {name} in={CanonicalReply(rcpt, subj, rows)} out={outHex}\n"
        );
    }
}
Console.WriteLine(
    $"wrote {replyPath}: {replyCases.Length} cases, structured-data {version}"
);

return 0;

// `EventQueueGetHandlers.GroupMembershipData` (307-349) between `StartEvent`
// (48-56) and `EndEventToBytes` (68-73), transcribed call for call: the
// `AgentData` array and its one agent map, then either two empty arrays or the
// `GroupData` row loop and the `NewGroupData` flag loop.
static byte[] Encode(UUID agent, Row[] rows)
{
    osUTF8 sb = OSUTF8Cached.Acquire();
    // StartEvent (48-56).
    LLSDxmlEncode2.AddMap(sb);
    LLSDxmlEncode2.AddElem("message", "AgentGroupDataUpdate", sb);
    LLSDxmlEncode2.AddMap("body", sb);

    // 311-313.
    LLSDxmlEncode2.AddArrayAndMap("AgentData", sb);
    LLSDxmlEncode2.AddElem("AgentID", agent, sb);
    LLSDxmlEncode2.AddEndMapAndArray(sb);

    if (rows.Length == 0)
    {
        // 315-318.
        LLSDxmlEncode2.AddEmptyArray("GroupData", sb);
        LLSDxmlEncode2.AddEmptyArray("NewGroupData", sb);
    }
    else
    {
        // 322-336.
        List<bool> lstInProfiles = new List<bool>(rows.Length);
        LLSDxmlEncode2.AddArray("GroupData", sb);
        foreach (Row m in rows)
        {
            LLSDxmlEncode2.AddMap(sb);
            LLSDxmlEncode2.AddElem("GroupID", m.Group, sb);
            LLSDxmlEncode2.AddElem("GroupPowers", m.Powers, sb);
            LLSDxmlEncode2.AddElem("AcceptNotices", m.Accept, sb);
            LLSDxmlEncode2.AddElem("GroupInsigniaID", m.Insignia, sb);
            LLSDxmlEncode2.AddElem("Contribution", m.Contribution, sb);
            LLSDxmlEncode2.AddElem("GroupName", m.Name, sb);
            LLSDxmlEncode2.AddEndMap(sb);
            lstInProfiles.Add(m.ListInProfile);
        }
        LLSDxmlEncode2.AddEndArray(sb);

        // 338-345.
        LLSDxmlEncode2.AddArray("NewGroupData", sb);
        foreach (bool b in lstInProfiles)
        {
            LLSDxmlEncode2.AddMap(sb);
            LLSDxmlEncode2.AddElem("ListInProfile", b, sb);
            LLSDxmlEncode2.AddEndMap(sb);
        }
        LLSDxmlEncode2.AddEndArray(sb);
    }

    // EndEventToBytes (68-73).
    LLSDxmlEncode2.AddEndMap(sb); // close body
    LLSDxmlEncode2.AddEndMap(sb); // close event
    return OSUTF8Cached.GetArrayAndRelease(sb);
}

// `LLClientView.SendAvatarGroupsReply` (4176-4214) between `StartEvent`
// (48-56) and `EndEventToBytes` (68-73), transcribed call for call. The null
// `IEventQueue` test at 4177-4179 is the caller's and not the encoder's, so it
// is not here: Ferroan's equivalent is `State::send_avatar_groups_reply`
// returning before it asks the registry, and the client's test drives that arm
// with no registry of its own.
static byte[] EncodeAvatarGroupsReply(UUID recipient, UUID about, Row[] rows)
{
    osUTF8 sb = OSUTF8Cached.Acquire();
    // StartEvent (48-56), with 4185's message name.
    LLSDxmlEncode2.AddMap(sb);
    LLSDxmlEncode2.AddElem("message", "AvatarGroupsReply", sb);
    LLSDxmlEncode2.AddMap("body", sb);

    // 4187-4189: one agent map holding **two** keys, where the handler above
    // writes one. `m_agentId` is the recipient and `avatarID` the page's subject.
    LLSDxmlEncode2.AddArrayAndMap("AgentData", sb);
    LLSDxmlEncode2.AddElem("AgentID", recipient, sb);
    LLSDxmlEncode2.AddElem("AvatarID", about, sb);
    LLSDxmlEncode2.AddEndMapAndArray(sb);

    bool notSameAvatar = !about.Equals(recipient);
    if (rows.Length == 0)
    {
        // 4192-4193.
        LLSDxmlEncode2.AddEmptyArray("GroupData", sb);
    }
    else
    {
        // 4195-4210.
        LLSDxmlEncode2.AddArray("GroupData", sb);
        foreach (Row m in rows)
        {
            if (notSameAvatar && !m.ListInProfile)
            {
                continue;
            }
            LLSDxmlEncode2.AddMap(sb);
            LLSDxmlEncode2.AddElem("GroupPowers", m.Powers, sb);
            LLSDxmlEncode2.AddElem("GroupTitle", m.Title, sb);
            LLSDxmlEncode2.AddElem("GroupID", m.Group, sb);
            LLSDxmlEncode2.AddElem("GroupName", m.Name, sb);
            LLSDxmlEncode2.AddElem("GroupInsigniaID", m.Insignia, sb);
            LLSDxmlEncode2.AddEndMap(sb);
        }
        LLSDxmlEncode2.AddEndArray(sb);
    }

    // EndEventToBytes (68-73).
    LLSDxmlEncode2.AddEndMap(sb); // close body
    LLSDxmlEncode2.AddEndMap(sb); // close event
    return OSUTF8Cached.GetArrayAndRelease(sb);
}

// The case's input in the form the Rust tests rebuild, for the second recording:
// the recipient's 32 hex digits, a `|`, the avatar the page is about, a `|`, and
// then one `|`-separated row of **eight** comma-separated fields — the seven
// `Canonical` writes and the title's UTF-8 hex after them, `-` when the title is
// empty. Two ids and not one because 4191's `notSameAvatar` is the difference
// between the first two cases, and the title because 4202 is the element this
// event has that `events.txt`'s rows do not.
static string CanonicalReply(UUID recipient, UUID about, Row[] rows)
{
    var text = new StringBuilder();
    text.Append(Hex32(recipient)).Append('|').Append(Hex32(about));
    foreach (Row m in rows)
    {
        byte[] name = Encoding.UTF8.GetBytes(m.Name);
        byte[] title = Encoding.UTF8.GetBytes(m.Title);
        text.Append('|');
        text.Append(Hex32(m.Group)).Append(',');
        text.Append(m.Powers.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(m.Accept ? '1' : '0').Append(',');
        text.Append(Hex32(m.Insignia)).Append(',');
        text.Append(m.Contribution.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(name.Length == 0 ? "-" : Convert.ToHexString(name)).Append(',');
        text.Append(m.ListInProfile ? '1' : '0').Append(',');
        text.Append(title.Length == 0 ? "-" : Convert.ToHexString(title));
    }
    return text.ToString();
}

// The case's input in the form the Rust tests rebuild: the agent's 32 hex
// digits, then one `|`-separated row of seven comma-separated fields — group,
// powers, accept notices, insignia, contribution, the name's UTF-8 hex (`-`
// when the name is empty), list in profile. Every hex is uppercase and
// separator-free, as the output hex is, so the file is plain ASCII to git and
// grep. The tests compare this string against the rows they feed before
// comparing the bytes, so no case answers for a different input.
static string Canonical(UUID agent, Row[] rows)
{
    var text = new StringBuilder();
    text.Append(Hex32(agent));
    foreach (Row m in rows)
    {
        byte[] name = Encoding.UTF8.GetBytes(m.Name);
        text.Append('|');
        text.Append(Hex32(m.Group)).Append(',');
        text.Append(m.Powers.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(m.Accept ? '1' : '0').Append(',');
        text.Append(Hex32(m.Insignia)).Append(',');
        text.Append(m.Contribution.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(name.Length == 0 ? "-" : Convert.ToHexString(name)).Append(',');
        text.Append(m.ListInProfile ? '1' : '0');
    }
    return text.ToString();
}

// `UUID` takes no format string on `ToString`, so the separator-free 32 digits
// come from its dashed form with the dashes removed. The length is checked so a
// future assembly's own form fails here rather than recording a shorter input.
static string Hex32(UUID value)
{
    string hex = value.ToString().Replace("-", "");
    if (hex.Length != 32)
    {
        throw new FormatException($"UUID {value} printed {hex.Length} digits, not 32");
    }
    return hex.ToUpperInvariant();
}

// The record's field types are the handler's own parameter types at 307-349: a
// `ulong` for the powers (whose `AddElem` overload writes `<binary>`), an `int`
// for the contribution and a `string` for the name, which the packet branch
// would cut through `Util.StringToBytes256` (4239) and the event does not.
// `Title` is `GroupMembershipData.GroupTitle` (`GroupData.cs` 69), the one field
// the two recordings do not share: `Encode` never writes it, exactly as
// `EventQueueGetHandlers.GroupMembershipData` does not, and only
// `EncodeAvatarGroupsReply` does (4202). `events.txt`'s canonical form therefore
// carries seven fields and `avatar-groups-reply.txt`'s eight.
sealed record Row(
    UUID Group,
    ulong Powers,
    bool Accept,
    UUID Insignia,
    int Contribution,
    string Name,
    bool ListInProfile,
    string Title
);