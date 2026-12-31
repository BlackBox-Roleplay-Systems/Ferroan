// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q762 (P5.24b): group members, recorded from the pin's own two doors.
//
// The first is the viewer's. A `GroupMembersRequestPacket` (366) enters through
// `LLClientView.ProcessInPacket` (12990), which is public, dispatches through
// `ProcessPacketMethod` (777-810) onto the client's own JobEngine because the
// registration at 8683 marks the handler async, runs
// `HandleGroupMembersRequest` (11941-11985), which asks the region's
// `IGroupsModule.GroupMembersRequest` (11948) and then walks the answer in blocks
// of 25 (`if (blockCount > 25) blockCount = 25;`), building one
// `GroupMembersReplyPacket` (367) per block and sending each on
// `ThrottleOutPacketType.Task`. What comes out is read from
// `TestLLUDPServer.PacketsSent` and `CategoriesSent` (45-67) — the overrides that
// record the packet and its category and do not call the base — and serialised by
// `Harness.Wire`, the pin's own `ZeroEncode` taken through the send path's two
// rules, the same derivation `presence-module-oracle` records its (322) and (323)
// with.
//
// The second is the service's. `BunchOfCaps.GroupMemberData` (2167-2321) is called
// directly on an instance carrying the two fields it reads, with a fake request
// and a fake response, and the answer recorded is the status, the two flags that
// say whether the handler set the status or a content type at all, and the
// `RawBuffer` bytes the pin wrote with `Util.UTF8NBGetbytes(OSDParser.Serialize
// LLSDXmlString(resp))` (2305, 2319).
//
// What is stood in, and why it cannot move a byte either door records:
//
//   - The groups module. `LLClientView` reads it once, in its constructor (529),
//     into a readonly field (335), and asks it one method (11948); the cap asks
//     it two (2215, 2219). Neither reads anything else through it, and what the
//     real `GroupsModule` answers those two from is an `IGroupsServicesConnector`
//     (`GroupsModule.cs` 50, 139, 834, 861, 870) over the pin's store plugin,
//     which `tools/groups-oracle` records against the pin itself. This row's
//     question is what the pin *does* with the rows it is handed: the
//     block size, the total repeated in every packet, the truncation of the two
//     256-byte string fields, the title index, the powers tally and every refusal
//     either door has. The stub records every call it receives, so a case that
//     reached a member it did not mean to says so in the fixture.
//   - The scene, the presence and the client. The cap reads
//     `RequestModuleInterface<IGroupsModule>` (2180), `TryGetScenePresence`
//     (2184), four flags off the presence (2185, 2188) and `ActiveGroupId` off
//     the controlling client it holds (2191, 2210), and `m_Scene`/`m_AgentID` off
//     itself (2180, 2184, 2298). Nothing else in the method touches the scene.
//   - The HTTP request and response. The handler reads `HttpMethod` (2169) and
//     `InputStream` (2196) and writes `StatusCode` (2171, 2200, 2306, 2320),
//     `RawBuffer` (2305, 2319) and no content type at all.
//
// Three findings the recording settles and a reading of the source does not:
//
//   - A group with no members answers **no packet at all**. The `while` loop at
//     11952 never runs, so there is no 367 carrying a zero `MemberCount`. The
//     cap is the opposite: it answers 200 with an empty document (2310-2320).
//   - `MemberCount` (11967) is the **total**, written into every packet, and not
//     the size of the block that packet carries.
//   - `roles.Sort(CompareRolesByMembersDesc)` (2229) is .NET's unstable
//     introsort over `-(x.Members.CompareTo(y.Members))` (2085-2088), so two
//     roles with an equal member count come out in an order the comparator does
//     not decide. The `titles-tie` case measures it rather than arguing about it,
//     and Ferroan's port must reproduce the measured order and not a guessed one.
//   - `titles.Count == 0` (2253) is unreachable: every role either has a null
//     title, which adds the `string.Empty` key, or adds its own, so a non-empty
//     role list always adds at least one. The port keeps the test and records why
//     it cannot fire.
//
// The UDP handler has no permission test of any kind. Its only refusal is the
// null module (11943-11944): any agent who can reach the circuit and name a group
// id reads that group's whole member list, titles and powers included, whether or
// not it belongs to the group. The cap's refusals are the eight `break`s inside
// its loop — 2182, 2186, 2189, 2206, 2213, 2217, 2221 and the unreachable 2254 —
// and every one of them answers 200 with an empty document rather than refusing.
// `docs/found/Q762.md` records both, and the tests name them.
//
// Q763 (P5.25) adds the two read doors beside the first, from the same build and
// the same stub: a `GroupRoleDataRequestPacket` (371) enters `ProcessInPacket` and
// runs `HandleGroupRoleDataRequest` (11987-12022), which asks
// `IGroupsModule.GroupRoleDataRequest` (12000-12001) and writes **one**
// `GroupRoleDataReplyPacket` (372) carrying the whole list; a
// `GroupRoleMembersRequestPacket` (373) runs `HandleGroupRoleMembersRequest`
// (12024-12068), which asks `GroupRoleMembersRequest` (12031-12032) and cuts the
// answer into blocks of 32 (12039-12040), one `GroupRoleMembersReplyPacket` (374)
// per block with `TotalPairs` as the whole list's length in every one (12049).
// Both are registered async beside the (366) at 8684 and 8685, so both take the
// client's job engine and the sentinel below.
//
// generate writes fixtures/group-members/observations.json and
// fixtures/group-roles/roles.json; verify recomputes each and compares.
// `cargo xtask group-members members-generate|members-verify` and
// `cargo xtask group-roles roles-generate|roles-verify`.

using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

namespace Ferroan.GroupMembersOracle;

public static class Program
{
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000762");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-000000000763");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000764");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    /// The group every case names, and the second one the zero-id fallback reads.
    static readonly UUID Group = UUID.Parse("00000000-0000-4000-8000-000000000765");
    static readonly UUID Active = UUID.Parse("00000000-0000-4000-8000-000000000766");

    /// One agent id per row, from 0x7700 upward, so a recorded list reads as a
    /// list of names and no case collides with another's ids.
    static UUID Id(int index) => UUID.Parse($"00000000-0000-4000-8000-{(0x7700 + index):x12}");

    /// A role id, in the same run `MemberRole` (and `Id` for a member) uses, so a
    /// pair's role and member are never the same uuid and a reply that swapped the
    /// two fields still differs.
    static UUID RoleId(int index) => UUID.Parse($"00000000-0000-4000-8000-{(0x7800 + index):x12}");

    /// One member row with every field the two doors carry set to something that
    /// is not its default, so a reply that dropped one field still differs.
    static Member Rich(UUID agent) => Member.Row(
        agent, contribution: 1536, status: "12/31/2026", powers: 0x0000_00FF_FFFF_FFFFUL,
        title: "Founder", owner: true);

    /// `count` members with distinct agent ids, distinct contributions and, with
    /// `widePowers`, powers that differ from row to row.
    static Member[] Crowd(int count, bool widePowers = false)
    {
        var rows = new Member[count];
        for (int i = 0; i < count; i++)
        {
            rows[i] = Member.Row(
                Id(i),
                contribution: i * 7,
                status: i % 3 == 0 ? "unknown" : $"1{i:D2}/2{i:D2}/202{i:D2}",
                powers: widePowers ? (ulong)(0x1000 + i) : (ulong)(0x10 + i),
                title: i % 2 == 0 ? "Member" : null,
                owner: i == count - 1);
        }
        return rows;
    }

    /// `count` roles with distinct role ids, distinct names and member counts
    /// that differ from row to row, so a reply that carried the wrong index
    /// still differs. Odd rows carry a null `Title`, which 12013 substitutes an
    /// empty array for.
    /// `count` roles whose rows are short enough that the whole list leaves as
    /// **one** (372), which is the claim this case makes: 12021 sits outside the
    /// loop, so a role list has no block size and no handler cuts one. The rows
    /// stay under the MTU the way the pin's own split rule measures it —
    /// `packet.Length + 20 <= LLUDPServer.MTU` (1400) — and
    /// `TestLLUDPServer.SendPacket`'s override records the packet without
    /// splitting it, so every byte this case records is a byte the pin would
    /// really have put on the wire and not a message the pin would have cut in
    /// two on its way there. Thirty rows of a six-character name, a title on the
    /// even ones and no description at all come to 1,308 bytes, 1,328 with the
    /// twenty it adds; the same thirty carrying the fourteen-character
    /// description the other role cases use would come to 1,758 and leave as two
    /// datagrams, which is the one shape of answer this tool cannot record.
    static Role[] RoleThrong(int count)
    {
        var rows = new Role[count];
        for (int i = 0; i < count; i++)
        {
            rows[i] = MemberRole(
                i, $"Role{i:D2}", i % 2 == 0 ? "Member" : null,
                powers: (ulong)(0x10 + i), members: i, description: "");
        }
        return rows;
    }

    /// `count` (role, member) pairs over five distinct role ids, so the block
    /// seam at 32 is crossed by a change of role and not only of member.
    static Pair[] PairCrowd(int count)
    {
        var rows = new Pair[count];
        for (int i = 0; i < count; i++)
            rows[i] = Pair.Row(RoleId(i % 5), Id(i));
        return rows;
    }

    public static int Main(string[] args)
    {
        if (args.Length is not (4 or 6) || args[0] is not ("generate" or "verify")
            || args[2] != "--revision" || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit)
            || (args.Length == 6 && args[4] != "--doc"))
        {
            Console.Error.WriteLine(
                "usage: GroupMembersOracle generate|verify <directory> --revision <40 hex>"
                + " [--doc members|roles]");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        // Which recording this run writes or checks. One build takes both, as the
        // experience tool's `caps`/`preferences`/`write` do: `members` is Q762's
        // `observations.json` and `roles` is Q763's `roles.json`, and each takes
        // the cases of its own doors and no others.
        string doc = args.Length == 6 ? args[5] : "members";
        if (doc is not ("members" or "roles"))
        {
            Console.Error.WriteLine("GroupMembersOracle: unknown --doc " + doc);
            return 2;
        }
        // The scene's service connectors load plugin dlls by bare name, which
        // LoadFrom resolves from the working directory: this one. The fixture path
        // is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TextWriter report = Console.Out;
        try
        {
            Console.SetOut(TextWriter.Null);
            JsonObject document = Capture(doc);
            Console.SetOut(report);
            document["revision"] = args[3];
            string json = document.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n";
            Directory.CreateDirectory(directory);
            string name = doc == "roles" ? "roles.json" : "observations.json";
            Publish(Path.Combine(directory, name), json, args[0]);
            Console.WriteLine("group-members oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine(
                "group-members oracle failed: " + error.GetType().Name
                + "; details in scratch oracle-error.log");
            return 1;
        }
        finally
        {
            Console.SetOut(report);
        }
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
            File.WriteAllText(path, text, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != text)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
    }

    /// One recording. `members` is Q762's document and carries the (366)/(367)
    /// packet cases and the cap's LLSD cases; `roles` is Q763's and carries the
    /// two read doors' cases and nothing else. One build takes both, and the two
    /// never share a case: the cap cases read the scene's presence and the
    /// controlling client, which neither packet handler does, and the packet cases
    /// read neither.
    static JsonObject Capture(string doc)
    {
        string version = typeof(Utils).Assembly.GetName().Version?.ToString() ?? "?";
        if (version != "1.2.0.0")
            throw new InvalidOperationException(
                $"openmetaverse {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse 1.2.9)");

        var document = new JsonObject
        {
            ["tool"] = "tools/group-members-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs",
                "Source/OpenSim.Region.Framework/Interfaces/IGroupsModule.cs",
                "Source/OpenSim.Framework/GroupData.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Addons/OpenSim.Addons.Groups/GroupsModule.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestLLUDPServer.cs"),
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["group"] = Group.ToString(),
        };
        if (doc == "roles")
        {
            // The two handlers ask the module one method each and read nothing off
            // the scene or the controlling client, so the document carries no
            // `active_group`: that key is the cap's presence seed (2191, 2210).
            document["role_cases"] = RoleCases();
            return document;
        }
        document["active_group"] = Active.ToString();
        document["packet_cases"] = PacketCases();
        document["cap_cases"] = CapCases();
        return document;
    }

    #region The (366)/(367), (371)/(372) and (373)/(374) exchanges

    static JsonArray PacketCases()
    {
        var cases = new JsonArray();
        // The handler's only refusal: `m_GroupsModule is null` (11943). No packet,
        // and no call, because the module was never registered on the scene and so
        // LLClientView's constructor (529) left the field null.
        cases.Add(PacketCase("no-module", withModule: false, members: [], group: Group));
        // `members.Count` is zero, so `while (indx < memberCount)` (11952) never
        // runs and nothing is sent: there is no 367 carrying a zero MemberCount.
        cases.Add(PacketCase("no-members", withModule: true, members: [], group: Group));
        cases.Add(PacketCase("one-member", withModule: true, members: [Rich(Id(0))], group: Group));
        // The boundary the row closes on, on both sides of it.
        cases.Add(PacketCase("exactly-25", withModule: true, members: Crowd(25), group: Group));
        cases.Add(PacketCase("twenty-six", withModule: true, members: Crowd(26), group: Group));
        cases.Add(PacketCase("fifty-one", withModule: true, members: Crowd(51), group: Group));
        // The two text fields, both through `Util.StringToBytes256`'s live
        // overload (`Util.cs` 2880-2883; its `params` neighbour at 2866 sits
        // inside a block comment at 2864-2870 and is not compiled) and so through
        // the OpenMetaverse package's `Utils.StringToBytes(str, 255)` at 2882,
        // across the four spellings a member's two fields carry: no value at all,
        // an empty one, a bare NUL and one past the cap. A null title never
        // reaches the call — 11979 substitutes an empty array — but a null status
        // does. The null, empty and NUL rows leave byte-identical 94-byte
        // datagrams, and `one-member`, whose two fields carry ten and seven
        // characters, leaves a 113-byte one; the reason is measured one layer
        // down, where Q661 called the package's own `Utils.StringToBytes` and
        // `empty` and `nul-only` both came back at zero bytes
        // (`fixtures/alert-bytes/str2bytes.txt`). A bare NUL is an empty field,
        // which is what the wrapper's own doc comments at 2875 and 2876 deny.
        cases.Add(PacketCase(
            "null-title-and-status", withModule: true,
            members: [Member.Row(Id(0), title: null, status: null)], group: Group));
        cases.Add(PacketCase(
            "empty-title-and-status", withModule: true,
            members: [Member.Row(Id(0), title: "", status: "")], group: Group));
        cases.Add(PacketCase(
            "nul-title", withModule: true,
            members: [Member.Row(Id(0), title: "\0", status: "\0")], group: Group));
        cases.Add(PacketCase(
            "long-title", withModule: true,
            members: [Member.Row(Id(0), title: new string('x', 300), status: new string('y', 300))],
            group: Group));
        // A wide powers value and the owner flag, which is a `BOOL` field and not
        // a byte the packet's own zerocoding touches.
        cases.Add(PacketCase(
            "owner-and-wide-powers", withModule: true,
            members:
            [
                Member.Row(Id(0), powers: ulong.MaxValue, owner: true),
                Member.Row(Id(1), powers: (1UL << 40) | 0x2A, owner: false),
                Member.Row(Id(2), powers: 0, owner: true),
            ],
            group: Group));
        // What the service writes into `OnlineStatus`
        // (`Addons/OpenSim.Addons.Groups/Service/GroupsService.cs` 363, 369):
        // `Online` for an online agent, the word `unknown` for a zero login and
        // `Util.ToDateTime(unixtime).ToString("MM/dd/yyyy")` otherwise. The packet's
        // field is 256 bytes and not a date, so the three rows carry `unknown`, a
        // `MM/dd/yyyy` date and a longer date-with-time string; `Online` needs a
        // grid-user row and is the one spelling not carried.
        cases.Add(PacketCase(
            "date-and-unknown-status", withModule: true,
            members:
            [
                Member.Row(Id(0), status: "unknown"),
                Member.Row(Id(1), status: "12/31/2026"),
                Member.Row(Id(2), status: "01/02/2003 11:04:05"),
            ],
            group: Group));
        // A zero group id in the request is answered like any other: the handler
        // passes it straight to the module (11948) and tests nothing.
        cases.Add(PacketCase("zero-group-request", withModule: true, members: [Rich(Id(0))], group: UUID.Zero));
        // The request's own ids: `AgentData.AgentID` is the *client's* (11964), not
        // any member's, and `GroupData.RequestID` is the request's echoed back
        // (11966). A distinct request id proves the echo and not a constant.
        cases.Add(PacketCase(
            "echoed-request-id", withModule: true, members: [Rich(Id(0))], group: Group,
            requestId: UUID.Parse("00000000-0000-4000-8000-000000000767")));
        // A powers value that differs across a block boundary, so the U64 field's
        // encoding is recorded at the seam the loop cuts.
        cases.Add(PacketCase(
            "powers-across-the-seam", withModule: true, members: Crowd(26, widePowers: true), group: Group));
        return cases;
    }

    static JsonObject PacketCase(
        string name, bool withModule, Member[] members, UUID group, UUID? requestId = null)
    {
        using var world = World.Open(withModule, members);
        world.Clear();
        UUID request = requestId ?? UUID.Parse("00000000-0000-4000-8000-000000000768");
        world.Send(new GroupMembersRequestPacket
        {
            AgentData = new GroupMembersRequestPacket.AgentDataBlock
            {
                AgentID = Agent,
                SessionID = Session,
            },
            GroupData = new GroupMembersRequestPacket.GroupDataBlock
            {
                GroupID = group,
                RequestID = request,
            },
        });

        var rows = new JsonArray();
        foreach (Member member in members)
            rows.Add(member.Describe());

        return new JsonObject
        {
            ["case"] = name,
            ["module"] = withModule,
            ["in"] = world.LastInput,
            ["members"] = rows,
            ["calls"] = Calls(world.Groups),
            ["sent"] = world.Sent(),
        };
    }

    static JsonArray Calls(StubGroups groups)
    {
        var calls = new JsonArray();
        if (groups is null)
            return calls;
        foreach (string call in groups.TakeCalls())
            calls.Add(call);
        return calls;
    }

    /// Q763's two read doors, recorded in the same form as the (366)/(367) cases
    /// above: each case's incoming packet in wire hex, the rows the stub module
    /// answered with, the calls it made, and every reply that went out with its
    /// throttle category and its bytes.
    ///
    /// Three things these two doors do that the (366) does not, and that only a
    /// recording witnesses:
    ///
    ///   - An empty role list **still sends a packet**. 12021's `OutPacket` sits
    ///     outside the `foreach` at 12006 and runs unconditionally, so the (372)
    ///     carries a `RoleCount` of zero. The (367) is the opposite (11952's
    ///     `while` never runs) and so is the (374) (12036's `while` never runs).
    ///     `no-roles` and `no-pairs` are the pair of cases that say so, and they
    ///     answer differently on purpose.
    ///   - The (372) has no block size: `RoleCount` (12003) is the whole list's
    ///     length and the one packet carries the whole list. The (374) is the
    ///     other shape — it cuts at 32 (12039-12040) and repeats `TotalPairs` as
    ///     the **whole** list's length in every packet (12049) — which is the same
    ///     claim `MemberCount` makes on the (367) and the one a block count cannot.
    ///   - `Members = (uint)d.Members` (12016) takes a C# `int` and reinterprets
    ///     it, so a negative member count leaves as a huge unsigned one and not as
    ///     an error or a clamp. `negative-members` measures it rather than
    ///     arguing that the service never produces one.
    ///
    /// The two replies are also declared `Unencoded` in the message template where
    /// the (367) is `Zerocoded`, so `Harness.Wire`'s first branch is the one these
    /// take and a recorded packet's `length` is its datagram's size.
    static JsonArray RoleCases()
    {
        var cases = new JsonArray();
        // The handler's only refusal, the same one the (366) has (11989-11990):
        // no packet and no call, because LLClientView's constructor (529) left the
        // field null and no later registration reaches it.
        cases.Add(RoleDataCase("no-module-roles", withModule: false, roles: [], group: Group));
        cases.Add(RoleMembersCase("no-module-pairs", withModule: false, pairs: [], group: Group));
        // 12003's RoleCount is zero and 12021 sends anyway.
        cases.Add(RoleDataCase("no-roles", withModule: true, roles: [], group: Group));
        // 12036's `while (mappings.Count > 0)` never runs, so nothing is sent.
        cases.Add(RoleMembersCase("no-pairs", withModule: true, pairs: [], group: Group));
        cases.Add(RoleDataCase("one-role", withModule: true, roles: [MemberRole(0)], group: Group));
        // The three text fields across the spellings each one carries. `Name` goes
        // through `StringToBytes256` (12012) with no test before it, `Title`
        // through the same call with 12013 substituting an empty array for a null,
        // and `Description` through `StringToBytes1024` (12014) with no test at
        // all. A null name or a null description is therefore not a case of this
        // row: the pin's own module answers neither, because `_GetGroupRoles`
        // (GroupsService.cs 1074-1097) reads both off its store row, and a null
        // would reach `Utils.StringToBytes` as a null string.
        cases.Add(RoleDataCase("null-title", withModule: true,
            roles: [MemberRole(0, title: null)], group: Group));
        cases.Add(RoleDataCase("empty-title", withModule: true,
            roles: [MemberRole(0, title: "")], group: Group));
        cases.Add(RoleDataCase("nul-title", withModule: true,
            roles: [MemberRole(0, title: "\0")], group: Group));
        // 300 characters against the 255 the 256-byte field holds, and the same
        // over on the name, which has no null branch to hide behind. The name case
        // gives its description of its own and short, because the one it would
        // otherwise derive — `name + " description"` — runs to 312 bytes, and a
        // description that long is not a case this tool can hold, for the reason
        // the `wide-description` comment below gives.
        cases.Add(RoleDataCase("long-title", withModule: true,
            roles: [MemberRole(0, title: new string('x', 300))], group: Group));
        cases.Add(RoleDataCase("long-name", withModule: true,
            roles: [MemberRole(0, name: new string('n', 300),
                description: "a name too long for the field")], group: Group));
        // 254 bytes, which is the most `Description`'s one length byte carries:
        // the pin writes those 254 and the NUL 12014's helper appends under a
        // length of 255, and `Writer::var1` writes the same 255. Past it the two
        // part company. `Util.StringToBytes1024` (`Util.cs` 2913-2916) admits 1023
        // characters, so a 255-byte description leaves the pin as 256 bytes under
        // a length byte of 0 and a 312-byte one as 313 under 57 — both measured by
        // this tool's own first recording of the row, at 1134 and 669 bytes, and
        // both dropped because `TestLLUDPServer` records without splitting and
        // Ferroan's replay of these two doors is a byte-for-byte compare that a
        // packet whose length byte does not describe its payload cannot pass. The
        // 1024 cap is therefore read off `Util.cs` and not captured here, which is
        // the honest form TB394 gives its own uncaptured reading.
        cases.Add(RoleDataCase("wide-description", withModule: true,
            roles: [MemberRole(0, description: new string('d', 254))], group: Group));
        // `Powers` is the packet's U64 and the row's `ulong`, so the whole width
        // crosses; `Members` is the packet's U32 and the row's `int`.
        cases.Add(RoleDataCase("wide-powers", withModule: true,
            roles:
            [
                MemberRole(0, powers: ulong.MaxValue),
                MemberRole(1, powers: (1UL << 40) | 0x2A),
                MemberRole(2, powers: 0),
            ],
            group: Group));
        cases.Add(RoleDataCase("negative-members", withModule: true,
            roles: [MemberRole(0, members: -1), MemberRole(1, members: int.MinValue)],
            group: Group));
        // A zero group id in the request is answered like any other: 11998 passes
        // it to the module (12000-12001) and tests nothing.
        cases.Add(RoleDataCase("zero-group-roles", withModule: true,
            roles: [MemberRole(0)], group: UUID.Zero));
        // The request's own ids: `AgentData.AgentID` is the *client's* (11995),
        // not any role's, and `GroupData.RequestID` is the request's echoed back
        // (11999). The id is one no other case on this door carries, because the
        // door's own default is `...0769` and a case that passed the default
        // would be `one-role` again byte for byte: a circuit echoing a constant
        // would then answer every recorded case correctly and the recording could
        // not tell the echo from the constant. `...0771` witnesses the echo alone.
        cases.Add(RoleDataCase("echoed-request-id-roles", withModule: true, roles: [MemberRole(0)],
            group: Group, requestId: UUID.Parse("00000000-0000-4000-8000-000000000771")));
        // No block size on this door, so thirty roles — more than the (367)'s
        // block of 25 — cross in one packet and `RoleCount` reads thirty. Odd
        // rows carry a null title, so 12013's two branches cross inside the one
        // packet. The rows are the short ones `RoleThrong` builds, for the reason
        // its own comment gives.
        cases.Add(RoleDataCase("thirty-roles", withModule: true, roles: RoleThrong(30), group: Group));
        // The (374)'s boundary, on both sides of it, and the total repeated in
        // every packet of the two-packet cases.
        cases.Add(RoleMembersCase("one-pair", withModule: true,
            pairs: [Pair.Row(RoleId(0), Id(0))], group: Group));
        cases.Add(RoleMembersCase("exactly-32", withModule: true, pairs: PairCrowd(32), group: Group));
        cases.Add(RoleMembersCase("thirty-three", withModule: true, pairs: PairCrowd(33), group: Group));
        cases.Add(RoleMembersCase("sixty-four", withModule: true, pairs: PairCrowd(64), group: Group));
        cases.Add(RoleMembersCase("sixty-five", withModule: true, pairs: PairCrowd(65), group: Group));
        // 100 pairs cut to four packets -- 32, 32, 32 and 4 -- over five distinct
        // role ids, so the seam crosses a change of role and not only of member.
        cases.Add(RoleMembersCase("one-hundred-pairs", withModule: true,
            pairs: PairCrowd(100), group: Group));
        cases.Add(RoleMembersCase("zero-group-pairs", withModule: true,
            pairs: [Pair.Row(RoleId(0), Id(0))], group: UUID.Zero));
        cases.Add(RoleMembersCase("echoed-request-id-pairs", withModule: true,
            pairs: [Pair.Row(RoleId(0), Id(0))], group: Group,
            requestId: UUID.Parse("00000000-0000-4000-8000-000000000772")));
        // The nil member uuid, which is what the pin's importer leaves when it
        // cannot parse a stored member text
        // (`ForeignImporter.ConvertGroupRoleMembersData`, 59-70, keeps only the
        // parsed uuid) and what `ferroan_region::groups::member_agent_id` answers
        // for a text it refuses. The (374) carries it like any other uuid.
        cases.Add(RoleMembersCase("nil-member", withModule: true,
            pairs: [Pair.Row(RoleId(0), UUID.Zero)], group: Group));
        return cases;
    }

    static JsonObject RoleDataCase(
        string name, bool withModule, Role[] roles, UUID group, UUID? requestId = null)
    {
        using var world = World.Open(withModule, [], roles);
        world.Clear();
        UUID request = requestId ?? UUID.Parse("00000000-0000-4000-8000-000000000769");
        world.Send(new GroupRoleDataRequestPacket
        {
            AgentData = new GroupRoleDataRequestPacket.AgentDataBlock
            {
                AgentID = Agent,
                SessionID = Session,
            },
            GroupData = new GroupRoleDataRequestPacket.GroupDataBlock
            {
                GroupID = group,
                RequestID = request,
            },
        });

        var rows = new JsonArray();
        foreach (Role role in roles)
            rows.Add(role.Describe());

        return new JsonObject
        {
            ["case"] = name,
            ["module"] = withModule,
            ["in"] = world.LastInput,
            ["roles"] = rows,
            ["calls"] = Calls(world.Groups),
            ["sent"] = world.Sent(),
        };
    }

    static JsonObject RoleMembersCase(
        string name, bool withModule, Pair[] pairs, UUID group, UUID? requestId = null)
    {
        using var world = World.Open(withModule, [], pairs: pairs);
        world.Clear();
        UUID request = requestId ?? UUID.Parse("00000000-0000-4000-8000-000000000770");
        world.Send(new GroupRoleMembersRequestPacket
        {
            AgentData = new GroupRoleMembersRequestPacket.AgentDataBlock
            {
                AgentID = Agent,
                SessionID = Session,
            },
            GroupData = new GroupRoleMembersRequestPacket.GroupDataBlock
            {
                GroupID = group,
                RequestID = request,
            },
        });

        var rows = new JsonArray();
        foreach (Pair pair in pairs)
            rows.Add(pair.Describe());

        return new JsonObject
        {
            ["case"] = name,
            ["module"] = withModule,
            ["in"] = world.LastInput,
            ["pairs"] = rows,
            ["calls"] = Calls(world.Groups),
            ["sent"] = world.Sent(),
        };
    }

    /// The member rows the stub answers, in the fixture's own form. A replay of a
    /// cap row feeds the handler what the pin's handler was fed, and these are the
    /// half of that input the reply alone does not carry: which row produced which
    /// key, and in what order the service answered them.
    static JsonArray MemberRows(Member[] members)
    {
        var rows = new JsonArray();
        if (members is not null)
            foreach (Member member in members)
                rows.Add(member.Describe());
        return rows;
    }

    /// The role rows, for the same reason: the sort at 2229 and the tally at
    /// 2231-2251 read the roles' order and not the reply's.
    static JsonArray RoleRows(Role[] roles)
    {
        var rows = new JsonArray();
        if (roles is not null)
            foreach (Role role in roles)
                rows.Add(role.Describe());
        return rows;
    }

    #endregion

    #region The GroupMemberData cap

    static JsonArray CapCases()
    {
        var cases = new JsonArray();

        // The one refusal that is a refusal: a non-POST answers 404 and returns
        // before the loop (2169-2173), so no body is read and no document written.
        cases.Add(CapCase("get-is-404", "GET", Llsd.GroupId(Group), withModule: true, withPresence: true));
        cases.Add(CapCase("put-is-404", "PUT", Llsd.GroupId(Group), withModule: true, withPresence: true));
        cases.Add(CapCase("delete-is-404", "DELETE", null, withModule: true, withPresence: true));

        // The only `return` inside the loop (2198-2202): the body is not LLSD XML.
        cases.Add(CapCase(
            "bad-llsd-is-400", "POST", Encoding.ASCII.GetBytes("this is not llsd at all"),
            withModule: true, withPresence: true));
        cases.Add(CapCase(
            "empty-body-is-400", "POST", Array.Empty<byte>(), withModule: true, withPresence: true));

        // The five breaks before the group id is read, whose document therefore
        // carries `UUID.Zero` for `group_id` (2176, 2312): no module, no presence,
        // a child agent, a deleted one, and one in transit that is not in local
        // transit. The last of the three flags is the one that does *not* break:
        // `sp.IsInTransit && !sp.IsInLocalTransit` (2188) is false when both are
        // set, so a local crossing is answered like a seated agent.
        cases.Add(CapCase("no-module", "POST", Llsd.GroupId(Group), withModule: false, withPresence: false));
        cases.Add(CapCase("no-presence", "POST", Llsd.GroupId(Group), withModule: true, withPresence: false));
        cases.Add(CapCase(
            "child-agent", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true, child: true));
        cases.Add(CapCase(
            "deleted-presence", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true, deleted: true));
        cases.Add(CapCase(
            "in-transit", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true, inTransit: true));
        cases.Add(CapCase(
            "local-transit-is-answered", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true,
            inTransit: true, inLocalTransit: true, members: [Rich(Id(0))], roles: [MemberRole(0)]));

        // The three breaks after `group_id` is read but before it is resolved, and
        // the one that resolves it. A missing key and a non-UUID value both leave
        // `groupID` at zero (2205-2206); a zero id falls back to the presence's
        // active group (2209-2210) and breaks only when that is zero too.
        cases.Add(CapCase("group-id-missing", "POST", Llsd.Empty(), withModule: true, withPresence: true));
        cases.Add(CapCase(
            "group-id-not-a-uuid", "POST", Llsd.GroupIdString("not-a-uuid"),
            withModule: true, withPresence: true));
        cases.Add(CapCase(
            "group-id-zero-and-no-active", "POST", Llsd.GroupId(UUID.Zero),
            withModule: true, withPresence: true, activeGroup: UUID.Zero,
            members: [Rich(Id(0))], roles: [MemberRole(0)]));
        cases.Add(CapCase(
            "group-id-zero-and-active", "POST", Llsd.GroupId(UUID.Zero),
            withModule: true, withPresence: true, activeGroup: Active,
            members: [Rich(Id(0))], roles: [MemberRole(0)]));

        // The four breaks on the two reads, whose document carries the resolved
        // group id because `groupID` was assigned at 2208 before either read.
        cases.Add(CapCase(
            "roles-null", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true,
            rolesNull: true, members: [Rich(Id(0))]));
        cases.Add(CapCase(
            "roles-empty", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true,
            roles: [], members: [Rich(Id(0))]));
        cases.Add(CapCase(
            "members-null", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true,
            roles: [MemberRole(0)], membersNull: true));
        cases.Add(CapCase(
            "members-empty", "POST", Llsd.GroupId(Group), withModule: true, withPresence: true,
            roles: [MemberRole(0)], members: []));

        // "titles in members-desc order" (the row): three roles with 3, 1 and 2
        // members, and a distinct title each, so the array's order and the indices
        // both move together.
        cases.Add(CapCase(
            "titles-in-members-desc-order", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 1, 3),
                    MemberRole(1, "Officer", "Officer", 2, 1),
                    MemberRole(2, "Founder", "Founder", 4, 2)],
            members: [Member.Row(Id(0), title: "Founder", owner: true),
                      Member.Row(Id(1), title: "Officer"),
                      Member.Row(Id(2), title: "Member")]));

        // The comparator does not decide a tie (2085-2088 over .NET's unstable
        // `List.Sort`), so this measures the order the pin actually produces for
        // three roles of equal member count.
        cases.Add(CapCase(
            "titles-tie", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Zeta", "Z", 1, 2),
                    MemberRole(1, "Alpha", "A", 2, 2),
                    MemberRole(2, "Middle", "M", 4, 2)],
            members: [Member.Row(Id(0), title: "Z"),
                      Member.Row(Id(1), title: "A"),
                      Member.Row(Id(2), title: "M")]));

        // The same three roles with one count changed, so the sort has a role
        // above the tie and not only a tie: `titles-tie` cannot tell a stable
        // sort from the pin's, because every element is equal and both keep the
        // input order. Here the pin's introsort puts Middle first and then
        // swaps the two tied roles, which a stable sort leaves as Z, A. The
        // case exists to tell the two orders apart.
        cases.Add(CapCase(
            "titles-mixed-tie", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Zeta", "Z", 1, 2),
                    MemberRole(1, "Alpha", "A", 2, 2),
                    MemberRole(2, "Middle", "M", 4, 3)],
            members: [Member.Row(Id(0), title: "Z"),
                      Member.Row(Id(1), title: "A"),
                      Member.Row(Id(2), title: "M")]));

        // A null title and an empty one fold onto the same `string.Empty` key
        // (2238-2250), so two roles contribute one array entry and one index.
        cases.Add(CapCase(
            "null-and-empty-title-fold", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", null, 1, 5),
                    MemberRole(1, "Other", "", 2, 1)],
            members: [Member.Row(Id(0), title: null),
                      Member.Row(Id(1), title: ""),
                      Member.Row(Id(2), title: "Other")]));

        // `value != 0` (2277, 2280): the member holding the array's first title
        // carries no `title` key at all, and the one holding the second carries 1.
        cases.Add(CapCase(
            "title-index-zero-is-omitted", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 1, 9),
                    MemberRole(1, "Founder", "Founder", 2, 1)],
            members: [Member.Row(Id(0), title: "Member"),
                      Member.Row(Id(1), title: "Founder")]));

        // "powers deduplicated" (the row): the tally at 2235-2236 counts roles and
        // not members, and here two roles of one powers value tie two of another —
        // 2260's strict `>` keeps the one the sorted roles reached first, `0x2A` —
        // so the four members answer two spellings of one rule: two carry `powers`
        // "1" and two carry no key at all (2273-2274). Their titles land on indices
        // 3, 2, 1 and 0, so the array's first entry, whose index the `value != 0`
        // test at 2277 drops, is measured beside the three it keeps.
        cases.Add(CapCase(
            "powers-deduplicated", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 1, 1),
                    MemberRole(1, "Initiate", "Initiate", 1, 2),
                    MemberRole(2, "Officer", "Officer", 0x2A, 3),
                    MemberRole(3, "Founder", "Founder", 0x2A, 4)],
            members: [Member.Row(Id(0), powers: 1, title: "Member"),
                      Member.Row(Id(1), powers: 1, title: "Initiate"),
                      Member.Row(Id(2), powers: 0x2A, title: "Officer"),
                      Member.Row(Id(3), powers: 0x2A, title: "Founder")]));

        // Two powers values with an equal count: the loop's test is a strict `>`
        // (2260), so the first one inserted wins the tie and `default_powers` is
        // it. The insertion order is the sorted-roles order, which is why this
        // case also fixes the tie.
        cases.Add(CapCase(
            "default-powers-tie", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 0xAA, 1),
                    MemberRole(1, "Officer", "Officer", 0x55, 1)],
            members: [Member.Row(Id(0), powers: 0xAA),
                      Member.Row(Id(1), powers: 0x55)]));

        // `ToString("X")` (2274, 2292): uppercase, no padding and no `0x`, across a
        // member whose powers are zero and written "0", the default `1F`, and a
        // member whose powers are the full 64 bits, `FFFFFFFFFFFFFFFF`. The default
        // is 31 and not 0 because the three roles each carry a distinct value and
        // 2260's strict `>` keeps the first inserted, which is the sorted order's.
        cases.Add(CapCase(
            "powers-hex-form", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 0, 1),
                    MemberRole(1, "One", "One", 1, 2),
                    MemberRole(2, "Wide", "Wide", 31, 3)],
            members: [Member.Row(Id(0), powers: 0),
                      Member.Row(Id(1), powers: 1),
                      Member.Row(Id(2), powers: 31),
                      Member.Row(Id(3), powers: 0xFFFF_FFFF_FFFF_FFFFUL)]));

        // The three conditional keys this case varies -- `last_login` 2271-2272
        // off a non-empty `OnlineStatus`, `owner` 2282-2283 off `IsOwner`,
        // `donated_square_meters` 2284-2285 off a non-zero contribution -- each
        // present and each absent. `powers` (2273-2274) is in all four rows because
        // none of them carries the default `2`, and `title` (2275-2281) is in the
        // first two only: the two Founder rows hold the array's first title, whose
        // index is zero and which 2277 drops.
        cases.Add(CapCase(
            "conditional-keys", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 1, 1),
                    MemberRole(1, "Founder", "Founder", 2, 2)],
            members: [Member.Row(Id(0), contribution: 0, status: "", title: "Member", owner: false),
                      Member.Row(Id(1), contribution: 0, status: null, title: "Member", owner: false),
                      Member.Row(Id(2), contribution: 500, status: "unknown", title: "Founder", owner: true),
                      Member.Row(Id(3), contribution: -25, status: "12/31/2026", title: "Founder",
                                owner: true)]));

        // A member whose every conditional key is absent — `powers` equal to the
        // default (2273-2274), `title` at index zero (2275-2281), an empty
        // `OnlineStatus` (2271-2272), not the owner (2282-2283) and no contribution
        // (2284-2285) — carries an empty map that is still keyed by the agent id
        // (2287): the key, not the value, is what the viewer reads it back by. The
        // role carries powers 0 so the member's zero is the default and 2274 drops
        // it, and `default_powers` is then written "0" rather than omitted (2292).
        cases.Add(CapCase(
            "empty-member-map", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 0, 1)],
            members: [Member.Row(Id(0), contribution: 0, status: "", title: "Member", owner: false)]));

        // `member_count` is the member list's length (2223, 2299) and not the
        // number of titles or of keys in the reply.
        cases.Add(CapCase(
            "member-count-is-the-list", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 1, 1)],
            members: Crowd(30)));

        // The reply map is keyed by `gmd.AgentID.ToString()` (2287), and the
        // members are handed over in an order that is neither sorted nor the order
        // the roles came in. What the bytes show is whether `OSDMap` serializes in
        // insertion order or in its own, which decides whether Ferroan must sort
        // the member keys before writing them.
        cases.Add(CapCase(
            "member-key-order", "POST", Llsd.GroupId(Group),
            withModule: true, withPresence: true,
            roles: [MemberRole(0, "Everyone", "Member", 1, 3)],
            members: [Member.Row(Id(9), title: "Member"),
                      Member.Row(Id(2), title: "Member"),
                      Member.Row(Id(7), title: "Member")]));

        return cases;
    }

    static Role MemberRole(int index, string name = "Everyone", string title = "Member",
        ulong powers = 1, int members = 1, string description = null) => new()
    {
        RoleID = RoleId(index),
        Name = name,
        Title = title,
        // The cap cases leave this derived from the name; the (372) cases need a
        // description of their own length, because 12014 narrows it through
        // `StringToBytes1024` and not through the 256 the other two take.
        Description = description ?? name + " description",
        Powers = powers,
        Members = members,
    };

    static JsonObject CapCase(
        string name, string method, byte[] body, bool withModule, bool withPresence,
        UUID activeGroup = default, bool child = false, bool deleted = false,
        bool inTransit = false, bool inLocalTransit = false,
        Member[] members = null, Role[] roles = null, bool membersNull = false, bool rolesNull = false)
    {
        var scene = Harness.NewScene();
        var groups = new StubGroups { MembersNull = membersNull, RolesNull = rolesNull };
        // The stub answers the pin's own row types and the cases are written in
        // the fixture's, so each side goes through the same narrowing
        // `World.Open` (732-733) applies to the (366)'s members.
        if (members is not null)
            foreach (Member member in members)
                groups.Members.Add(member.ToData());
        if (roles is not null)
            foreach (Role role in roles)
                groups.Roles.Add(role.ToData());
        if (withModule)
            scene.RegisterModuleInterface<IGroupsModule>(groups);
        if (withPresence)
            Harness.AddPresence(scene, Agent, activeGroup, child, deleted, inTransit, inLocalTransit);

        var caps = Harness.NewCaps(scene, Agent);
        var request = new Request(method, "/GroupMemberData", "", body);
        var response = new Response();
        caps.GroupMemberData(request, response);

        string defaultType = Convert.ToString(Harness.DefaultContentTypeField.GetValue(null));
        byte[] raw = response.RawBuffer;
        return new JsonObject
        {
            ["case"] = name,
            ["method"] = method,
            ["module"] = withModule,
            ["presence"] = withPresence ? new JsonObject
            {
                ["child"] = child,
                ["deleted"] = deleted,
                ["in_transit"] = inTransit,
                ["in_local_transit"] = inLocalTransit,
                ["active_group"] = activeGroup.ToString(),
            } : null,
            ["body"] = body is null ? "-" : Convert.ToHexString(body),
            // The two reads the handler makes through the module (2215, 2219), as
            // the stub was configured. A null and an empty list are different
            // inputs, and 2216 and 2220 each refuse both, so the flag is recorded
            // beside the rows and not read off them.
            ["members"] = MemberRows(members),
            ["roles"] = RoleRows(roles),
            ["members_null"] = membersNull,
            ["roles_null"] = rolesNull,
            ["status"] = response.StatusCode,
            ["status_set"] = response.StatusSet,
            ["content_type_set"] = response.ContentTypeSet,
            ["content_type"] = response.ContentType,
            ["default_content_type"] = defaultType,
            ["raw_buffer"] = raw is null ? "-" : Convert.ToHexString(raw),
            ["raw_text"] = raw is null ? "-" : Encoding.UTF8.GetString(raw),
            ["calls"] = Calls(groups),
        };
    }

    #endregion

    #region The rows the module answers with

    /// One `GroupMembersData` (GroupData.cs 99-109) and the JSON form the fixture
    /// records it in, so a Rust test rebuilds the same row rather than trusting
    /// the reply alone. `null` is a value the service really produces — a member
    /// whose selected role is not a visible one carries a null `Title`, and one
    /// whose grid-user row is missing carries a null `OnlineStatus` — so the two
    /// are spelled as distinct rows and not as the empty string.
    sealed class Member
    {
        public UUID AgentID;
        public int Contribution;
        public string OnlineStatus;
        public ulong AgentPowers;
        public string Title;
        public bool IsOwner;

        public static Member Row(
            UUID agent, int contribution = 0, string status = null, ulong powers = 0,
            string title = null, bool owner = false) => new()
        {
            AgentID = agent,
            Contribution = contribution,
            OnlineStatus = status,
            AgentPowers = powers,
            Title = title,
            IsOwner = owner,
        };

        public GroupMembersData ToData() => new()
        {
            AgentID = AgentID,
            Contribution = Contribution,
            OnlineStatus = OnlineStatus,
            AgentPowers = AgentPowers,
            Title = Title,
            IsOwner = IsOwner,
            ListInProfile = true,
            AcceptNotices = true,
        };

        public JsonObject Describe() => new()
        {
            ["agent_id"] = AgentID.ToString(),
            ["contribution"] = Contribution,
            ["online_status"] = OnlineStatus is null ? null : OnlineStatus,
            ["agent_powers"] = AgentPowers.ToString(),
            ["title"] = Title is null ? null : Title,
            ["is_owner"] = IsOwner,
        };
    }

    /// One `GroupRolesData` (GroupData.cs 111-119) in the fixture's own form.
    sealed class Role
    {
        public UUID RoleID;
        public string Name;
        public string Title;
        public string Description;
        public ulong Powers;
        public int Members;

        public GroupRolesData ToData() => new()
        {
            RoleID = RoleID,
            Name = Name,
            Title = Title,
            Description = Description,
            Powers = Powers,
            Members = Members,
        };

        public JsonObject Describe() => new()
        {
            ["role_id"] = RoleID.ToString(),
            ["name"] = Name,
            ["title"] = Title,
            ["description"] = Description,
            ["powers"] = Powers.ToString(),
            ["members"] = Members,
        };
    }

    /// One `GroupRoleMembersData` (GroupData.cs 121-125): the (374)'s only row,
    /// two uuids and nothing else, so there is no text field to narrow and no flag
    /// to lose. The pin's importer (`Addons/OpenSim.Addons.Groups/ForeignImporter.cs`
    /// 59-70) narrows a stored member text through
    /// `Util.ParseUniversalUserIdentifier` and keeps only its uuid, which is the
    /// narrowing `ferroan_region::groups::member_agent_id` repeats; both doors of
    /// this row are handed uuids already, so the fixture records the pairs as the
    /// stub was seeded and not as a text.
    sealed class Pair
    {
        public UUID RoleID;
        public UUID MemberID;

        public static Pair Row(UUID role, UUID member) => new()
        {
            RoleID = role,
            MemberID = member,
        };

        public GroupRoleMembersData ToData() => new()
        {
            RoleID = RoleID,
            MemberID = MemberID,
        };

        public JsonObject Describe() => new()
        {
            ["role_id"] = RoleID.ToString(),
            ["member_id"] = MemberID.ToString(),
        };
    }

    #endregion

    #region The LLSD bodies the viewer posts

    static class Llsd
    {
        /// `{group_id: <uuid>}`, the shape the viewer's `LLGroupMgr` posts.
        public static byte[] GroupId(UUID group) =>
            OSDParser.SerializeLLSDXmlBytes(new OSDMap { ["group_id"] = new OSDUUID(group) });

        /// A `group_id` that is text and not a uuid, which 2205's `is not OSDUUID`
        /// test rejects.
        public static byte[] GroupIdString(string text) =>
            OSDParser.SerializeLLSDXmlBytes(new OSDMap { ["group_id"] = new OSDString(text) });

        /// An empty map: the key is missing, which is 2205's other half.
        public static byte[] Empty() => OSDParser.SerializeLLSDXmlBytes(new OSDMap());
    }

    #endregion

    #region The world the (366) enters through

    /// One region's group-members door on the pin's own client stack: the
    /// presence-oracle wiring, and a stub groups module registered on the scene
    /// before the view is built, because `LLClientView` reads it once in its
    /// constructor (529) into a readonly field (335) and no later registration can
    /// reach it. One world per case, so no case inherits another's registrations,
    /// packets or service answers.
    sealed class World : IDisposable
    {
        public readonly TestLLUDPServer Udp;
        public readonly LLClientView View;
        public readonly StubGroups Groups;

        /// The datagram the request went out as, written by `Harness.Wire` from the
        /// packet the case built. The fixture's input is these bytes and not the
        /// ids the case passed: a replay that built its own input from the ids
        /// would prove only that Ferroan's encoder and decoder agree with each
        /// other.
        public string LastInput = "";

        /// One world per case, seeded with whatever the case's door reads: the
        /// (366) reads `Members`, the (371) reads `Roles` and the (373) reads
        /// `RoleMembers`. The three lists are independent and a case passes only
        /// the one its door asks for, so a reply that carried another door's rows
        /// would differ rather than pass.
        public static World Open(
            bool withModule, Member[] members, Role[] roles = null, Pair[] pairs = null)
        {
            Scene scene = new SceneHelpers().SetupScene("GroupMembersOracle", Region, 1000, 1000);
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, Remote, 0, 0);
            var session = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            StubGroups groups = null;
            if (withModule)
            {
                groups = new StubGroups();
                foreach (Member member in members)
                    groups.Members.Add(member.ToData());
                if (roles is not null)
                    foreach (Role role in roles)
                        groups.Roles.Add(role.ToData());
                if (pairs is not null)
                    foreach (Pair pair in pairs)
                        groups.RoleMembers.Add(pair.ToData());
                scene.RegisterModuleInterface<IGroupsModule>(groups);
            }
            var view = new LLClientView(scene, udp, client, session, Agent, Session, 1);
            // The engine the packet's job is queued on. Start() only sets the flag
            // and the cancellation source (JobEngine.cs 83-94); the worker comes
            // from QueueJob's own spawn (193-197). Without it QueueJob returns
            // false and drops the job (184-185), which ProcessPacketMethod
            // discards (786) and the case would record as an empty answer.
            view.m_asyncPacketProcess.Start();
            return new World(udp, client, view, groups);
        }

        World(TestLLUDPServer udp, LLUDPClient client, LLClientView view, StubGroups groups)
        {
            Udp = udp;
            View = view;
            Groups = groups;
        }

        public void Dispose()
        {
            try
            {
                View.m_asyncPacketProcess.Stop();
                // The recorded packets are already taken; closing stops whatever
                // the client view started, as the presence oracle's World does.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        public void Clear()
        {
            Udp.PacketsSent.Clear();
            Udp.CategoriesSent.Clear();
            Groups?.Calls.Clear();
            LastInput = "";
        }

        /// One viewer request through `ProcessInPacket` (12990) and the client's
        /// own job engine, then the sentinel that proves the job ran.
        public void Send(Packet packet)
        {
            LastInput = Harness.Wire(packet);
            View.ProcessInPacket(packet);
            Wait();
        }

        /// The job the packet was queued on, then a sentinel. One worker takes the
        /// queue in order (JobEngine.cs 218-261), so the sentinel firing proves the
        /// packet's job ran to completion and was not dropped. The handler is
        /// registered async (8683), so without this the case would read the outbox
        /// before the loop had written to it.
        void Wait()
        {
            using var done = new ManualResetEventSlim(false);
            if (!View.m_asyncPacketProcess.QueueJob("group-members-oracle-sentinel", () => done.Set()))
                throw new InvalidOperationException("the client's job engine refused the sentinel job");
            if (!done.Wait(TimeSpan.FromSeconds(30)))
                throw new TimeoutException("the sentinel job never ran");
        }

        /// The packets that went out, each as the datagram the send path would have
        /// put on the wire, with the throttle category the handler asked for
        /// (`ThrottleOutPacketType.Task`, 11983) beside it. The (367) is declared
        /// `Zerocoded` in the template, so `Wire`'s second branch is the one these
        /// take.
        public JsonArray Sent()
        {
            var sent = new JsonArray();
            for (int index = 0; index < Udp.PacketsSent.Count; index++)
            {
                Packet packet = Udp.PacketsSent[index];
                sent.Add(new JsonObject
                {
                    ["type"] = (int)packet.Type,
                    ["name"] = packet.Type.ToString(),
                    ["category"] = (int)Udp.CategoriesSent[index],
                    ["length"] = packet.Length,
                    ["mtu"] = LLUDPServer.MTU,
                    ["bytes"] = Harness.Wire(packet),
                });
            }
            return sent;
        }
    }

    #endregion
}