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
            // contributions zero, West's powers zero.
            new(east, 33554440UL, true, UUID.Zero, 0, "East", true),
            new(west, 0UL, true, UUID.Zero, 0, "West", true),
        ]
    ),
    (
        "wide-powers",
        member,
        [new(east, 0x1_0000_0000UL, true, insignia, 42, "Test Group", true)]
    ),
    (
        "markup-name",
        member,
        [new(west, 7UL, false, insignia, -42, "A & B <c> \"d\" 'e'", false)]
    ),
    ("empty-name", member, [new(west, 0UL, false, UUID.Zero, 0, "", false)]),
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
sealed record Row(
    UUID Group,
    ulong Powers,
    bool Accept,
    UUID Insignia,
    int Contribution,
    string Name,
    bool ListInProfile
);