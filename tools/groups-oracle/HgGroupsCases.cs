// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Pin10 hypergrid groups service and the connector that calls it, on one
// SQLite store (Q37f1).
//
// Two halves in one document, run one after the other on the one port.
//
// `steps` drives the real HGGroupsService over the real
// HGGroupsServicePostHandler and the real ControlPlaneAccess on a loopback
// BaseHttpServer: the proxy takeover refusal ffbe10d008 added, the access
// tokens the four reads check, and every refusal the service makes. The seed is
// fixtures/groups/hg-seed.json, written through IGroupsData and IGridUserData
// by the same GroupsServiceCases.WriteSeed the Q33 shapes use, so the rows land
// through the same code. One agent is named by its own UUID in the reads and by
// a universal user identifier in the proxy calls, because that is the pair the
// pin's caller side sends (GroupsServiceHGConnectorModule.cs 619-626, 644-661)
// and the only pair the service can resolve.
//
// `forms` drives the real GroupsServiceHGConnector against a recording stub on
// that same port once the first server has stopped, so what is recorded is the
// bytes the connector puts on the wire - its method, path, headers and form
// body - the reply the stub answered with, and the answer the call read back
// out of it. The replies are the ones the first half recorded, so the parse is
// pinned against bytes the pin's own service wrote and not against hand-written
// XML, and recording each one beside its case is what lets the Rust replay of
// this half stand the same stub up without guessing what it was fed.
//
// The two services the hypergrid class needs but this grid does not run are
// stubs beside it. IOfflineIMService records every message the invitation path
// stores; IUserAccountService answers the universal identifiers the four reads
// convert to. NoticeIsFromOrigin is the pin's own test seam (HGGroupsService.cs
// 58-63, "Replaced in tests"), so the origin check is answered by a lambda that
// records what it was asked and answers what each case needs; nothing leaves
// the machine.
//
// Two writes leave rows no handler reads back, so each one records them beside
// the reply: a POSTGROUP step records the os_groups_invites row its group and
// agent hold and the messages the stub took, with the random InviteID replaced
// by <invite> on both sides and the row's CURRENT_TIMESTAMP stamp cell by
// <stamp>, and an ADDNOTICE step records the notice row. The two placeholders
// witness each other - the run compares the invitation's id with the message's
// imSessionID and throws when they are not the same value - so a mirror that
// drew its own dice twice throws instead of matching, and the notice row is
// what shows what the connector's AttachmentType-into-attName defect
// (HGGroupsServiceRobustConnector.cs 381) stored.

using System.Globalization;
using System.Linq;
using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Groups;
using OpenSim.Server.Base;
using OpenSim.Server.Handlers.Base;
using OpenSim.Services.Interfaces;

static class HgGroupsCases
{
    // The two seeded groups: Local has an empty Location and so is the
    // non-proxy group the proxy paths must refuse; Proxy names another grid and
    // so is the proxy the takeover check reads.
    internal const string Local = "00000000-0000-4000-8000-0000000000a1";
    internal const string Proxy = "00000000-0000-4000-8000-0000000000a2";
    // The groups the POSTGROUP cases create. They are not seeded: a created row
    // is the evidence, so the call under test writes it.
    internal const string Fresh = "00000000-0000-4000-8000-0000000000a3";
    internal const string NoAuthority = "00000000-0000-4000-8000-0000000000a4";
    internal const string NoIdentifier = "00000000-0000-4000-8000-0000000000a5";
    // The agents. Member and ProxyMember hold the access tokens the token
    // checks read; Remaining is the ProxyMember of Proxy that the removal case
    // leaves, so that case records a member list with one row in it rather than
    // the empty list a failed token check also answers; Newcomer is the agent
    // the proxy cases invite, so it is a member of nothing the seed holds.
    internal const string Member = "00000000-0000-4000-8000-000000000001";
    internal const string Owner = "00000000-0000-4000-8000-000000000002";
    internal const string ProxyMember = "00000000-0000-4000-8000-000000000003";
    internal const string Newcomer = "00000000-0000-4000-8000-000000000004";
    internal const string Founder = "00000000-0000-4000-8000-000000000005";
    internal const string Remaining = "00000000-0000-4000-8000-000000000006";
    internal const string AttachmentOwner = "00000000-0000-4000-8000-000000000009";
    internal const string Nobody = "00000000-0000-4000-8000-ffffffffffff";
    // The seeded notices: the first is a proxy group's and the second is this
    // grid's, so the first witnesses the group check and the second the fact
    // that a notice id is looked up across every group.
    internal const string NoticeOne = "00000000-0000-4000-8000-0000000000c1";
    internal const string NoticeTwo = "00000000-0000-4000-8000-0000000000c2";
    // The notices the ADDNOTICE cases write. They are not seeded: the duplicate
    // check reads every group's notices (GroupsService.cs 897-905), so an id the
    // seed holds is already a duplicate and never reaches the origin check.
    internal const string NewNotice = "00000000-0000-4000-8000-0000000000c3";
    internal const string AttachedNotice = "00000000-0000-4000-8000-0000000000c4";
    /// An id no case writes, so the unknown-notice case stays unknown.
    internal const string UnknownNotice = "00000000-0000-4000-8000-0000000000c9";
    internal const string AttachmentItem = "00000000-0000-4000-8000-0000000000d1";

    const string OtherLocation = "http://other.example:8002/";
    const string EastLocation = "http://east.example:8002/";
    /// `[Startup] HomeURI`, which the universal identifiers are built against.
    const string HomeUri = "http://home.example/";
    /// The spelling a universal user identifier takes on the wire: the agent's
    /// own id, a semicolon, the home URI and a semicolon, and the name
    /// (Util.cs 4484-4505, reached from GroupsServiceHGConnectorModule.cs 636
    /// and 660 through ProduceUserUniversalIdentifier at 4468-4474). The caller
    /// side builds it for a foreign agent and sends the bare UUID for one of
    /// this grid's own (619-626, 644-661), and `VerifyToken` resolves the read
    /// half by principal id (HGGroupsService.cs 368-383), so the two halves of
    /// this shape are driven with the two spellings and the recorded answers say
    /// which is which. `CreateGroupProxy` is the one method that parses it
    /// (HGGroupsService.cs 127-128).
    const string RequestingAgentUui = Member + ";" + HomeUri + ";Resident One";
    /// The spelling a universal user identifier does not take, and the one a
    /// port that reads the doc comment on `Util.UniversalName` (4507-4513)
    /// would send: 24 characters, so `ParseUniversalUserIdentifier` refuses it
    /// at Util.cs 3940-3947 with every part empty and `UUID.Zero` out, and the
    /// inviter's name comes out ".@" at HGGroupsService.cs 128.
    const string NotAUui = "Resident.One@home.example";
    const string ProxyToken = "proxy-token";
    const string LocalToken = "local-token";
    /// The header `ControlPlaneAccess.Authorize` refuses on sight
    /// (ControlPlaneAccess.cs 100-107, ScriptRequestEndPoint.cs 40).
    const string MarkerHeader = "X-SecondLife-Shard";

    public static int Run(string action, string pin, uint port, string path)
    {
        string directory = Path.GetDirectoryName(Path.GetFullPath(path))!;
        JsonNode seed = JsonNode.Parse(File.ReadAllText(Path.Combine(directory, "hg-seed.json")))
            ?? throw new InvalidOperationException("empty hg-seed.json");

        var copies = new List<string>();
        try
        {
            string ado = GroupsServiceCases.Connection(
                Environment.GetEnvironmentVariable("FERROAN_GROUPS_ADO"),
                Path.Combine(directory, "..", "db", "sqlite", "os_groups_Store.db"),
                copies);
            string userAdo = GroupsServiceCases.Connection(
                Environment.GetEnvironmentVariable("FERROAN_GROUPS_GRIDUSER_ADO"),
                Path.Combine(directory, "..", "db", "sqlite", "GridUserStore.db"),
                copies);

            var groups = new OpenSim.Data.SQLite.SQLiteGroupsData(ado, GroupsServiceCases.Realm());
            var users = new OpenSim.Data.SQLite.SQLiteGridUserData(userAdo, GroupsServiceCases.UserRealm());
            GroupsServiceCases.WriteSeed(groups, users, seed);

            var im = new RecordingOfflineIm();
            // One id per agent and not two. The groups service asks for an account
            // by the id the membership row holds and builds the universal
            // identifier from the answer (HGGroupsService.cs 203, 232 and 363),
            // and the real service looks that id up in the `PrincipalID` column
            // and returns the row it found (UserAccountService.cs 285-308,
            // 204-260), so the id asked for is the id rendered. A stub holding a
            // second id per agent would record identifiers the pin never produces
            // and no port can reproduce.
            var accounts = new StubUserAccounts();
            accounts.Add(Member, "Resident", "One");
            accounts.Add(Owner, "Owner", "Oflocal");
            accounts.Add(ProxyMember, "Proxy", "Member");
            accounts.Add(Newcomer, "New", "comer");
            // The proxy's founder is a foreigner: `Util.UniversalIdentifier`
            // tests the last name for an '@' and, when the first name splits into
            // exactly two parts, joins them with a space and drops the last name
            // whole (Util.cs 4490-4500). The recorded FounderUUI of the proxy is
            // the branch's own output, and the local group's founder is the
            // ordinary branch beside it, so a port that takes one branch for both
            // differs on one of the two records.
            accounts.Add(Founder, "Resident.One", "Of@local");
            accounts.Add(Remaining, "Remain", "Inproxy");

            var origin = new NoticeOrigin();
            var config = Config(ado, userAdo);
            var service = new HGGroupsService(config, im, accounts, HomeUri);
            service.NoticeIsFromOrigin = origin.Ask;

            List<JsonObject> steps = Server(port, ado, config, service, origin, im, Cases());

            // The second half feeds the connector the replies the first half
            // recorded, so the parse is pinned against the pin's own bytes.
            List<JsonObject> forms = Connector(port, steps);

            var document = new { pin, backend = "sqlite", steps, forms };
            string json = JsonSerializer.Serialize(document, new JsonSerializerOptions { WriteIndented = true })
                .ReplaceLineEndings("\n") + "\n";
            if (action == "generate")
            {
                Directory.CreateDirectory(directory);
                File.WriteAllText(path, json);
            }
            else
            {
                string recorded = File.ReadAllText(path).ReplaceLineEndings("\n");
                if (recorded != json)
                    throw new InvalidOperationException(
                        "hypergrid groups observations differ" + GroupsServiceCases.FirstDifference(recorded, json));
            }
            Console.WriteLine(
                $"groups: {steps.Count} hypergrid steps and {forms.Count} connector forms match on sqlite at {pin}");
            return 0;
        }
        finally
        {
            GroupsServiceCases.RemoveCopies(copies);
        }
    }

    /// <summary>
    /// The ini the hypergrid service reads: `[Groups]` for the store, as the
    /// Q33 shapes build it, `[Startup]` for the home URI the connector throws
    /// without, and nothing else. `[Network]` is deliberately absent, so
    /// `ControlPlaneAccess` performs no name look-up: loopback is trusted
    /// unconditionally (ControlPlaneAccess.cs 62-63, 139) and the refusal below
    /// comes from the marker header, not from an address.
    /// </summary>
    static IniConfigSource Config(string ado, string userAdo)
    {
        string provider = typeof(OpenSim.Data.SQLite.SQLiteGroupsData).Assembly.Location;
        var config = new IniConfigSource();
        IConfig groupsSection = config.AddConfig("Groups");
        groupsSection.Set("StorageProvider", provider);
        groupsSection.Set("ConnectionString", ado);
        groupsSection.Set("Realm", GroupsServiceCases.Realm());
        IConfig usersSection = config.AddConfig("GridUserService");
        usersSection.Set("StorageProvider", provider);
        usersSection.Set("ConnectionString", userAdo);
        usersSection.Set("Realm", GroupsServiceCases.UserRealm());
        config.AddConfig("Startup").Set("HomeURI", HomeUri);
        return config;
    }

    /// One POST /hg-groups body per step: the dispatcher's own paths, the
    /// proxy paths and their refusals, the four token-checked reads, the removal
    /// and the notice paths. The order is load bearing. A case that writes a
    /// row stands before the cases that read it, and the removal stands after
    /// every read that needs the seeded membership it takes away.
    static (string Label, string Body, string Marker)[] Cases() =>
    [
        // The dispatcher (HGGroupsServiceRobustConnector.cs 113-168, the switch at 136).
        ("no method", "", null),
        ("a bare ampersand", "&", null),
        ("unknown method", "METHOD=NOSUCHMETHOD&RequestingAgentID=" + Nobody, null),

        // POSTGROUP, one of the two methods the control plane gates (138-141),
        // and the refusals of the service (HGGroupsService.cs 72-148).
        ("POSTGROUP marker header", ProxyGroup(Newcomer, OtherLocation, "Taken Over", Proxy), MarkerHeader),
        ("POSTGROUP bad network data", "METHOD=POSTGROUP&RequestingAgentID=" + RequestingAgentUui
            + "&GroupID=" + Fresh + "&AgentID=" + Newcomer + "&Location=" + EastLocation + "&Name=Fresh Users", null),
        ("POSTGROUP bad location", ProxyGroup(Newcomer, "not a uri", "Fresh Users", Fresh), null),
        // A location with no scheme and a name that looks like a host: what the
        // name becomes is what `uri.Authority` gives, and the case exists to
        // record which of the two the pin's own `Uri` reads it as rather than to
        // assume either.
        ("POSTGROUP a location that is not a host", ProxyGroup(Newcomer, "west.example:8002", "No Authority", NoAuthority), null),
        ("POSTGROUP takeover refused", ProxyGroup(Newcomer, OtherLocation, "Taken Over", Proxy), null),
        // The takeover check compares the two locations without case or a
        // trailing slash (HGGroupsService.cs 65-67), so this one names the same
        // proxy the seed holds and is not refused: it invites and stores
        // `Newcomer` into the proxy, which is why the read after the removal
        // returns two members and not one.
        ("POSTGROUP the same location in another case", ProxyGroup(Newcomer, "http://WEST.example:8002", "West Users", Proxy), null),
        ("POSTGROUP a non-proxy group", ProxyGroup(Newcomer, EastLocation, "Local Users", Local), null),
        ("POSTGROUP a new proxy", ProxyGroup(Newcomer, EastLocation, "East Users", Fresh), null),
        // The pin refuses to invite an agent who is already a member of the group
        // (HGGroupsService.cs 339-359, the check at 342-344), so this case writes
        // no invitation row and no message and stores the membership again. Its
        // `invite` witness is therefore the row the case above left, read back by
        // the same group and agent, and the empty `messages` list is the evidence
        // of this one and not of the case above.
        ("POSTGROUP the invited agent is already a member", ProxyGroup(Newcomer, EastLocation, "East Users", Fresh), null),
        // The inviter is named as a `first.last@host` string, which is what
        // `Util.UniversalName` builds and what a port would send if it read the
        // two doc comments as one identifier. The service does not refuse it:
        // the parse fails, every part comes out empty and the invitation it
        // stores names the inviter ".@", so the case records the name and not a
        // refusal (HGGroupsService.cs 126-131, Util.cs 3940-3947).
        ("POSTGROUP a requesting agent that is not an identifier",
            ProxyGroup(Newcomer, EastLocation, "Foreign Users", NoIdentifier, NotAUui), null),

        // GETGROUP, ungated (144-145), and the token check plus the founder's
        // universal identifier (HGGroupsService.cs 173-189, 361-366). The token
        // is looked up against the RequestingAgentID, so a name-only read has no
        // group to look it up in and answers "Group not found" whatever it
        // carries, and a group that does not exist answers it through the same
        // check, which is the first thing the method does.
        ("GETGROUP bad network data", "METHOD=GETGROUP&GroupID=" + Proxy, null),
        ("GETGROUP an empty token", "METHOD=GETGROUP&GroupID=" + Proxy + "&RequestingAgentID=" + ProxyMember
            + "&AccessToken=", null),
        ("GETGROUP the wrong token", "METHOD=GETGROUP&GroupID=" + Proxy + "&RequestingAgentID=" + ProxyMember
            + "&AccessToken=wrong-token", null),
        ("GETGROUP with the token", "METHOD=GETGROUP&GroupID=" + Proxy + "&RequestingAgentID=" + ProxyMember
            + "&AccessToken=" + ProxyToken, null),
        ("GETGROUP by name", "METHOD=GETGROUP&Name=West Users @ west.example:8002&RequestingAgentID=" + ProxyMember
            + "&AccessToken=" + ProxyToken, null),
        ("GETGROUP a local group", "METHOD=GETGROUP&GroupID=" + Local + "&RequestingAgentID=" + Member
            + "&AccessToken=" + LocalToken, null),
        ("GETGROUP a group that does not exist", "METHOD=GETGROUP&GroupID=" + Nobody
            + "&RequestingAgentID=" + Nobody + "&AccessToken=", null),

        // GETGROUPMEMBERS, ungated (152-153), and the universal identifier
        // conversion over every member (HGGroupsService.cs 191-210, the
        // conversion at 203-206). A failed
        // token answers an empty list, which the handler writes as "No members"
        // and not as a refusal.
        ("GETGROUPMEMBERS bad network data", "METHOD=GETGROUPMEMBERS&GroupID=" + Proxy, null),
        ("GETGROUPMEMBERS no members without a token", MembersBody(Local, Nobody, ""), null),
        ("GETGROUPMEMBERS with the token", MembersBody(Local, Member, LocalToken), null),
        ("GETGROUPMEMBERS the created group", MembersBody(Fresh, Newcomer, ProxyToken), null),

        // GETGROUPROLES, ungated (154-155): no conversion, so the answer is the
        // store's own (HGGroupsService.cs 212-218), and the handler keys the
        // rows `r-` (HGGroupsServiceRobustConnector.cs 315) and not the members'
        // `m-` (280).
        ("GETGROUPROLES bad network data", "METHOD=GETGROUPROLES&GroupID=" + Proxy, null),
        ("GETGROUPROLES no members without a token", "METHOD=GETGROUPROLES&GroupID=" + Local
            + "&RequestingAgentID=" + Nobody + "&AccessToken=", null),
        ("GETGROUPROLES with the token", "METHOD=GETGROUPROLES&GroupID=" + Local
            + "&RequestingAgentID=" + Member + "&AccessToken=" + LocalToken, null),

        // GETROLEMEMBERS, ungated (156-157), and the conversion
        // (HGGroupsService.cs 220-239, the conversion at 232-235).
        ("GETROLEMEMBERS bad network data", "METHOD=GETROLEMEMBERS&GroupID=" + Proxy, null),
        ("GETROLEMEMBERS no members without a token", "METHOD=GETROLEMEMBERS&GroupID=" + Local
            + "&RequestingAgentID=" + Nobody + "&AccessToken=", null),
        ("GETROLEMEMBERS with the token", "METHOD=GETROLEMEMBERS&GroupID=" + Local
            + "&RequestingAgentID=" + Member + "&AccessToken=" + LocalToken, null),

        // REMOVEAGENTFROMGROUP, ungated (142-143), and the token the service
        // checks against the AgentID it was handed (HGGroupsService.cs
        // 150-171). The handler passes the AgentID as both the requesting agent
        // and the agent, so the two refusals below are the membership check and
        // the token check, in that order, and both answer "Internal error".
        ("REMOVEAGENTFROMGROUP bad network data", "METHOD=REMOVEAGENTFROMGROUP&AgentID=" + ProxyMember
            + "&GroupID=" + Proxy, null),
        ("REMOVEAGENTFROMGROUP no membership", "METHOD=REMOVEAGENTFROMGROUP&AgentID=" + Owner
            + "&GroupID=" + Proxy + "&AccessToken=" + LocalToken, null),
        ("REMOVEAGENTFROMGROUP empty token", "METHOD=REMOVEAGENTFROMGROUP&AgentID=" + ProxyMember
            + "&GroupID=" + Proxy + "&AccessToken=", null),
        ("REMOVEAGENTFROMGROUP the wrong token", "METHOD=REMOVEAGENTFROMGROUP&AgentID=" + ProxyMember
            + "&GroupID=" + Proxy + "&AccessToken=wrong-token", null),
        ("REMOVEAGENTFROMGROUP the right token", "METHOD=REMOVEAGENTFROMGROUP&AgentID=" + ProxyMember
            + "&GroupID=" + Proxy + "&AccessToken=" + ProxyToken, null),
        // Read by the member the removal left, and not by the one it took: the
        // removed member's own read answers the same "No members" a failed token
        // check answers, so it witnesses nothing about the removal. What this one
        // returns is the seeded `Remaining` beside the `Newcomer` the
        // same-location case stored into the proxy, and the evidence of the
        // removal is that `ProxyMember` is not among them
        // (HGGroupsService.cs 191-210, the conversion at 203-206).
        ("GETGROUPMEMBERS after the removal", MembersBody(Proxy, Remaining, ProxyToken), null),

        // ADDNOTICE, the other gated method (146-149), and the three refusals
        // before the origin check (HGGroupsService.cs 241-288). The origin check
        // is asked in the order the cases reach it, so the answers below are
        // "no", then a throw the service turns into a refusal of its own
        // (270-284), then "yes" twice. A case that reaches it is recorded with
        // what it was asked, and the seven that do not are recorded with
        // nothing.
        ("ADDNOTICE marker header", AddNotice(Proxy, NewNotice, false), MarkerHeader),
        ("ADDNOTICE bad network data", "METHOD=ADDNOTICE&GroupID=" + Proxy + "&NoticeID=" + NewNotice, null),
        ("ADDNOTICE a group that does not exist", AddNotice(Nobody, NewNotice, false), null),
        ("ADDNOTICE a local group", AddNotice(Local, NewNotice, false), null),
        ("ADDNOTICE a notice the origin did not send", AddNotice(Proxy, NewNotice, false), null),
        ("ADDNOTICE the origin could not be asked", AddNotice(Proxy, NewNotice, false), null),
        ("ADDNOTICE from the origin", AddNotice(Proxy, NewNotice, false), null),
        ("ADDNOTICE the same notice id twice", AddNotice(Proxy, NewNotice, false), null),
        // The duplicate check reads every group's notices and not only the
        // proxy's (GroupsService.cs 897-905), so an id this grid already holds
        // for a local group refuses the same way.
        ("ADDNOTICE an id another group holds", AddNotice(Proxy, NoticeTwo, false), null),
        ("ADDNOTICE with an attachment", AddNotice(Proxy, AttachedNotice, true), null),
        // The connector's guard at 380 admits `AttachmentName` and the read at
        // 381 asks for `AttachmentType`, so this shape throws a
        // `KeyNotFoundException` inside the handler's own branch, which the
        // catch at 162-165 logs and the fall-through at 167 answers as the
        // failure document. Nothing is stored, the
        // duplicate check is not reached — the notice id the case sends is the
        // one an earlier case already stored — and the origin check is not
        // reached either, because the connector parses the four attachment keys
        // before it calls the service (374-389). TB425 records the defect
        // behind the guard.
        ("ADDNOTICE an attachment name with no type", AddNotice(Proxy, NewNotice, true, true), null),

        // VERIFYNOTICE, ungated (150-151), and the two comparisons
        // (HGGroupsService.cs 290-301). The notice id is looked up across every
        // group, so the group check is what refuses a notice this grid holds.
        ("VERIFYNOTICE the notice of another group", VerifyBody(NoticeOne, Local), null),
        ("VERIFYNOTICE an unknown notice", VerifyBody(UnknownNotice, Proxy), null),
        ("VERIFYNOTICE the notice this grid holds", VerifyBody(NoticeOne, Proxy), null),
        ("VERIFYNOTICE the notice the case added", VerifyBody(NewNotice, Proxy), null),
        ("VERIFYNOTICE the notice with the attachment", VerifyBody(AttachedNotice, Proxy), null),
    ];

    /// <summary>
    /// A POSTGROUP body. `RequestingAgentID` is the identifier the service
    /// parses the inviter out of, and the keys go out in the order the pin's own
    /// connector writes them (GroupsServiceHGConnector.cs 53-64), so the body
    /// this half records is the body the other half sends. `METHOD` goes first
    /// as the other shapes put it; the handler removes it before it dispatches,
    /// so its position cannot change an answer. `requestingAgent` takes the
    /// other spelling for the one case that sends it.
    /// </summary>
    static string ProxyGroup(string agent, string location, string name, string group,
        string requestingAgent = RequestingAgentUui) =>
        "METHOD=POSTGROUP&RequestingAgentID=" + requestingAgent
        + "&AgentID=" + agent + "&AccessToken=" + ProxyToken
        + "&GroupID=" + group + "&Location=" + location + "&Name=" + name;

    static string MembersBody(string group, string agent, string token) =>
        "METHOD=GETGROUPMEMBERS&GroupID=" + group + "&RequestingAgentID=" + agent + "&AccessToken=" + token;

    /// <summary>
    /// An ADDNOTICE body. Every value is percent-encoded because the pin's own
    /// parser splits the body on '&' and on '=' before it decodes anything
    /// (ServerUtils.cs 295, 305, 313), so a raw space, ampersand or angle
    /// bracket ends the term and the value that arrives is not the value sent:
    /// `Subject=Welcome &amp; &lt;bye&gt;` would arrive as `Welcome` and a stray
    /// `amp;`. `HasAttachment` is the string `bool.Parse` reads at
    /// HGGroupsServiceRobustConnector.cs 373, and the four attachment keys go out
    /// only when it is true, as GroupsServiceHGConnector.cs 211-217 gates them. `RequestingAgentID` is the
    /// seed's first member: the two lookups this method makes before the origin
    /// check ignore it, so what it is cannot change an answer, and sending a
    /// member is what tells a reader that it was considered. The keys go out in
    /// the order the pin's own connector writes them, `RequestingAgentID` last
    /// and the four attachment keys only when the notice has one
    /// (GroupsServiceHGConnector.cs 201-219), so the body this half records is
    /// the body the other half sends. `nameWithoutType` breaks that set on
    /// purpose: it keeps `AttachmentName` and drops `AttachmentType`, which is
    /// the shape the handler's guard at 380 admits and its read at 381 cannot,
    /// and no caller of the pin's own connector ever sends — the connector
    /// writes all four together (211-217), so the case is another grid's.
    /// </summary>
    static string AddNotice(string group, string notice, bool attachment,
        bool nameWithoutType = false)
    {
        var body = new StringBuilder("METHOD=ADDNOTICE&GroupID=")
            .Append(group)
            .Append("&NoticeID=").Append(notice)
            .Append("&FromName=").Append(Encode("Origin Grid"))
            .Append("&Subject=").Append(Encode("Welcome & <bye>"))
            .Append("&Message=").Append(Encode("first line\nsecond line"))
            .Append("&HasAttachment=").Append(attachment ? "true" : "false");
        if (attachment)
        {
            if (!nameWithoutType)
            {
                body.Append("&AttachmentType=3");
            }
            body.Append("&AttachmentName=").Append(Encode("icon.tga"))
                .Append("&AttachmentItemID=").Append(AttachmentItem)
                .Append("&AttachmentOwnerID=").Append(AttachmentOwner);
        }
        return body.Append("&RequestingAgentID=").Append(Member).ToString();
    }

    /// <summary>
    /// What `Uri.EscapeDataString` writes, which is what the pin's
    /// `HttpUtility.UrlDecode` reads back. A space becomes `%20`, an ampersand
    /// `%26`, a newline `%0A`, `<` `%3C` and `>` `%3E`.
    /// </summary>
    static string Encode(string value) => Uri.EscapeDataString(value);

    static string VerifyBody(string notice, string group) =>
        "METHOD=VERIFYNOTICE&NoticeID=" + notice + "&GroupID=" + group;

    /// <summary>
    /// The pin's `NoticeIsFromOrigin` seam, replaced as its own comment invites.
    /// It records what it was asked - the location the group's proxy names, the
    /// notice and the group - because that is the evidence of where a notice
    /// call came from, and answers "no", then throws, then "yes", in the order
    /// the cases reach it.
    /// </summary>
    sealed class NoticeOrigin
    {
        readonly List<string> asked = new();
        readonly Queue<string> answers = new(["no", "throw", "yes", "yes"]);

        public IReadOnlyList<string> Asked => asked;

        public bool Ask(string location, UUID noticeID, UUID groupID)
        {
            asked.Add(location + " " + noticeID + " " + groupID);
            string answer = answers.Count > 0 ? answers.Dequeue() : "yes";
            return answer switch
            {
                "yes" => true,
                "throw" => throw new InvalidOperationException("the origin grid did not answer"),
                _ => false,
            };
        }
    }

    /// <summary>Start the pinned handler on a loopback server and send each case.</summary>
    static List<JsonObject> Server(uint port, string ado, IniConfigSource config,
        HGGroupsService service, NoticeOrigin origin, RecordingOfflineIm im,
        (string Label, string Body, string Marker)[] cases)
    {
        var handler = new HGGroupsServicePostHandler(service, new ControlPlaneAccess(config));
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(handler);
        server.Start(false, false);

        using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false })
        {
            Timeout = TimeSpan.FromSeconds(20),
        };
        var steps = new List<JsonObject>();
        var started = DateTime.UtcNow;
        try
        {
            foreach ((string label, string body, string marker) in cases)
            {
                int told = im.Messages.Count;
                int asked = origin.Asked.Count;
                JsonObject step = Send(client, port, label, body, marker);
                step["origin"] = origin.Asked.Count == asked
                    ? null
                    : JsonValue.Create(string.Join("; ", origin.Asked.Skip(asked)));
                if (body.Contains("METHOD=POSTGROUP", StringComparison.Ordinal))
                {
                    JsonNode invite = Invitation(ado, body, started, out Guid inviteId);
                    List<GridInstantMessage> messages = im.Messages.Skip(told).ToList();
                    step["invite"] = invite;
                    step["messages"] = Messages(messages, started);
                    // The pin stores the invitation's own random id as the
                    // message's session id (HGGroupsService.cs 308-316), so the
                    // two witnesses are one value — and the placeholder both are
                    // recorded under is not what proves it, because a port that
                    // drew its own dice twice would still record two
                    // `<invite>`s. This comparison is the check, and it runs on
                    // the messages this step stored, so the case that stores none
                    // because its agent is already a member compares nothing.
                    if (invite is not null)
                    {
                        foreach (GridInstantMessage message in messages)
                        {
                            if (message.imSessionID != inviteId)
                                throw new InvalidOperationException(label
                                    + ": the message's session id is " + message.imSessionID
                                    + " and the invitation row holds " + inviteId);
                        }
                    }
                }
                else if (body.Contains("METHOD=ADDNOTICE", StringComparison.Ordinal))
                    step["notice"] = Notice(ado, body, started);
                steps.Add(step);
            }
            return steps;
        }
        finally
        {
            server.Stop();
        }
    }

    static JsonObject Send(HttpClient client, uint port, string label, string body, string marker)
    {
        using var request = new HttpRequestMessage(HttpMethod.Post, "http://127.0.0.1:" + port + "/hg-groups");
        request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
        if (marker != null)
            request.Headers.TryAddWithoutValidation(marker, "a script's own grid");
        using var response = client.Send(request);
        byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
        return new JsonObject
        {
            ["label"] = label,
            ["method"] = "POST",
            ["target"] = "/hg-groups",
            ["body"] = body,
            ["status"] = (int)response.StatusCode,
            ["contentType"] = response.Content.Headers.ContentType?.ToString() ?? "",
            ["reply"] = Convert.ToHexStringLower(reply),
            // The header the step carried, or null. `ControlPlaneAccess` asks
            // whether the marker is present and never reads its value
            // (ControlPlaneAccess.cs 261-263), so the name is all the refusal
            // turns on; the value a caller writes is not observable and is not
            // recorded.
            ["marker"] = marker == null ? null : JsonValue.Create(marker),
        };
    }

    /// <summary>
    /// The os_groups_invitation row the step left, read through the store the
    /// service writes it with, and the id it drew. `InviteID` is `UUID.Random()`
    /// and the row's stamp cell is the wall clock, so both become placeholders
    /// in the row recorded; the id is also returned, because the placeholder is
    /// not what witnesses that the message took it (the caller compares).
    /// </summary>
    static JsonNode Invitation(string ado, string body, DateTime started, out Guid inviteId)
    {
        Dictionary<string, object> request = ServerUtils.ParseQueryString(body);
        if (!request.TryGetValue("GroupID", out object group) || !request.TryGetValue("AgentID", out object agent))
            throw new InvalidOperationException("a POSTGROUP body with no GroupID or AgentID");
        InvitationData row = Store(ado).RetrieveInvitation(UUID.Parse(group.ToString()), agent.ToString());
        if (row == null)
        {
            inviteId = Guid.Empty;
            return null;
        }
        inviteId = row.InviteID.Guid;
        return new JsonObject
        {
            ["invite_id"] = "<invite>",
            ["group_id"] = row.GroupID.ToString(),
            ["role_id"] = row.RoleID.ToString(),
            ["principal_id"] = row.PrincipalID,
            ["data"] = Data(row.Data, started),
        };
    }

    /// <summary>
    /// The os_groups_notices row the step left. This is where the connector's
    /// defect shows: `HandleAddNotice` reads `AttachmentName` out of the
    /// `AttachmentType` key (HGGroupsServiceRobustConnector.cs 381), so a case
    /// that sends both stores the type under the name and the name is lost.
    /// </summary>
    static JsonNode Notice(string ado, string body, DateTime started)
    {
        Dictionary<string, object> request = ServerUtils.ParseQueryString(body);
        if (!request.TryGetValue("NoticeID", out object notice))
            return null;
        NoticeData row = Store(ado).RetrieveNotice(UUID.Parse(notice.ToString()));
        if (row == null)
            return null;
        return new JsonObject
        {
            ["group_id"] = row.GroupID.ToString(),
            ["notice_id"] = row.NoticeID.ToString(),
            ["data"] = Data(row.Data, started),
        };
    }

    static OpenSim.Data.SQLite.SQLiteGroupsData Store(string ado) =>
        new(ado, GroupsServiceCases.Realm());

    static JsonObject Data(Dictionary<string, string> data, DateTime started)
    {
        var fields = new JsonObject();
        if (data != null)
        {
            foreach (KeyValuePair<string, string> pair in data)
                fields[pair.Key] = JsonValue.Create(Stamp(pair.Value, started));
        }
        return fields;
    }

    /// <summary>
    /// Every message the invitation path stored, in the order they were stored.
    /// `imSessionID` is the invitation's random id, so it becomes the same
    /// `<invite>` placeholder and the row above must agree with it; the check
    /// is what makes the two witnesses one witness.
    /// </summary>
    static JsonNode Messages(List<GridInstantMessage> messages, DateTime started)
    {
        var array = new JsonArray();
        foreach (GridInstantMessage message in messages)
        {
            array.Add(new JsonObject
            {
                ["imSessionID"] = "<invite>",
                ["fromAgentID"] = message.fromAgentID.ToString(),
                ["toAgentID"] = message.toAgentID.ToString(),
                ["timestamp"] = JsonValue.Create((long)message.timestamp),
                ["fromAgentName"] = message.fromAgentName,
                ["message"] = message.message,
                ["dialog"] = JsonValue.Create((int)message.dialog),
                ["fromGroup"] = JsonValue.Create(message.fromGroup),
                ["offline"] = JsonValue.Create((int)message.offline),
                ["ParentEstateID"] = JsonValue.Create((long)message.ParentEstateID),
                // The invitation stores `Vector3.Zero`, and three whole zeros
                // render the same in every culture, so this needs no format
                // argument and carries no locale of this run into the fixture.
                ["position"] = message.Position.ToString(),
                ["regionID"] = message.RegionID.ToString(),
                ["binaryBucket"] = Convert.ToHexStringLower(message.binaryBucket),
            });
        }
        return array;
    }

    /// The window a run's own clock falls inside, in seconds either side of it,
    /// as the Q33e dump's does.
    const long StampMargin = 300;

    /// A value that is this run's own clock becomes `<stamp>`; the seed's are
    /// years back and stay as themselves.
    ///
    /// Two spellings reach it. A notice's stamp cell is the integer seconds the
    /// service wrote, because os_groups_notices declares TMStamp an `int`. An
    /// invitation's is the column's own `CURRENT_TIMESTAMP` default, and
    /// os_groups_invites declares that column a `timestamp`, so the ADO driver
    /// hands it back as a `DateTime` and the store's row reader
    /// (SQLiteGenericTableHandler.cs 212-224) stringifies it in the running
    /// culture instead of in the "yyyy-MM-dd HH:mm:ss" SQLite wrote. Both are
    /// tested against the same window, and a parsed one under
    /// both the UTC and the local reading, so a host whose clock is not UTC
    /// records the same placeholder as one whose clock is.
    static string Stamp(string value, DateTime started)
    {
        long low = Seconds(started) - StampMargin;
        long high = Seconds(DateTime.UtcNow) + StampMargin;
        if (uint.TryParse(value, out uint seconds) && seconds >= low && seconds <= high)
            return "<stamp>";
        foreach (CultureInfo culture in new[] { CultureInfo.CurrentCulture, CultureInfo.InvariantCulture })
        {
            if (!DateTime.TryParse(value, culture, DateTimeStyles.None, out DateTime parsed))
                continue;
            foreach (DateTime reading in new[]
            {
                DateTime.SpecifyKind(parsed, DateTimeKind.Utc),
                DateTime.SpecifyKind(parsed, DateTimeKind.Local),
            })
            {
                long at = Seconds(reading);
                if (at >= low && at <= high)
                    return "<stamp>";
            }
        }
        return value;
    }

    /// `DateTime` to unix seconds. A `DateTimeOffset` built from an unspecified
    /// reading takes the host's offset, so the kind is set before it is built.
    static long Seconds(DateTime value) => new DateTimeOffset(value).ToUnixTimeSeconds();

    // The connector half.

    /// <summary>
    /// The real `GroupsServiceHGConnector` against a recording stub, once the
    /// server above has stopped and the port is free again. Every case queues
    /// the reply it wants and records the request the connector put on the wire
    /// beside the answer the call returned.
    /// </summary>
    static List<JsonObject> Connector(uint port, List<JsonObject> steps)
    {
        var stub = new RecordingStub();
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(stub);
        server.Start(false, false);
        var forms = new List<JsonObject>();
        try
        {
            // One request through the connector's own path before any case.
            // `MakeRequest` swallows every exception its HTTP call raises
            // (GroupsServiceHGConnector.cs 266-275), so a stub that cannot be
            // reached or a reply the handler cannot write looks from a case like
            // a refusal; this makes the same call without the swallow and
            // reports what it hit, and it reads the stub's own record of the
            // request so a stub that could not parse it is refused here and not
            // recorded as twenty-one wire captures of an error. It answers the
            // stub's default reply, so nothing is queued and no case is spent on
            // it.
            Probe(port, stub);

            var connector = new GroupsServiceHGConnector("http://127.0.0.1:" + port + "/");

            // The replies the pin's own service wrote, taken from the first half
            // rather than written by hand, so the parse is pinned against bytes
            // the pin's service produced and not against XML this file invented.
            // Each case is fed the reply of the step whose answer it stands for:
            // a refusal for a refusal, a NULL for a NULL, a record for a record.
            string created = Reply(steps, "POSTGROUP a new proxy");
            string refused = Reply(steps, "POSTGROUP takeover refused");
            string unknown = Reply(steps, "unknown method");
            string record = Reply(steps, "GETGROUP with the token");
            string missing = Reply(steps, "GETGROUP a group that does not exist");
            string members = Reply(steps, "GETGROUPMEMBERS with the token");
            string roles = Reply(steps, "GETGROUPROLES with the token");
            string roleMembers = Reply(steps, "GETROLEMEMBERS with the token");
            string yes = Reply(steps, "VERIFYNOTICE the notice this grid holds");
            string no = Reply(steps, "VERIFYNOTICE the notice of another group");

            Form(forms, stub, "create proxy", created, () => CreateProxy(connector));
            Form(forms, stub, "create proxy refused", refused, () => CreateProxy(connector));
            Form(forms, stub, "create proxy a NULL result", unknown, () => CreateProxy(connector));
            Form(forms, stub, "remove agent", yes, () =>
            {
                connector.RemoveAgentFromGroup(Newcomer, UUID.Parse(Fresh), ProxyToken);
                return null;
            });
            Form(forms, stub, "get group record by id", record, () =>
                Answer(connector.GetGroupRecord(RequestingAgentUui, UUID.Parse(Fresh), "", ProxyToken)));
            Form(forms, stub, "get group record by name", record, () =>
                Answer(connector.GetGroupRecord(RequestingAgentUui, UUID.Zero, "East Users", ProxyToken)));
            // Neither id nor name: the connector returns before it makes a
            // request (GroupsServiceHGConnector.cs 93-94), so nothing goes on
            // the wire and the answer is null.
            Form(forms, stub, "get group record with neither", record, () =>
                Answer(connector.GetGroupRecord(RequestingAgentUui, UUID.Zero, "", ProxyToken)), false);
            Form(forms, stub, "get group record null", missing, () =>
                Answer(connector.GetGroupRecord(RequestingAgentUui, UUID.Parse(Fresh), "", ProxyToken)));
            Form(forms, stub, "get group members", members, () =>
                Answers(connector.GetGroupMembers(RequestingAgentUui, UUID.Parse(Fresh), ProxyToken)));
            Form(forms, stub, "get group members a NULL result", unknown, () =>
                Answers(connector.GetGroupMembers(RequestingAgentUui, UUID.Parse(Fresh), ProxyToken)));
            Form(forms, stub, "get group roles", roles, () =>
                Answers(connector.GetGroupRoles(RequestingAgentUui, UUID.Parse(Fresh), ProxyToken)));
            Form(forms, stub, "get group roles a NULL result", unknown, () =>
                Answers(connector.GetGroupRoles(RequestingAgentUui, UUID.Parse(Fresh), ProxyToken)));
            Form(forms, stub, "get role members", roleMembers, () =>
                Answers(connector.GetGroupRoleMembers(RequestingAgentUui, UUID.Parse(Fresh), ProxyToken)));
            Form(forms, stub, "get role members a NULL result", unknown, () =>
                Answers(connector.GetGroupRoleMembers(RequestingAgentUui, UUID.Parse(Fresh), ProxyToken)));
            Form(forms, stub, "add notice without an attachment", yes, () =>
                Text(connector.AddNotice(RequestingAgentUui, UUID.Parse(Fresh), UUID.Parse(NewNotice),
                    "Origin Grid", "Welcome", "first line\nsecond line", false, 0, "", UUID.Zero, "")));
            Form(forms, stub, "add notice with an attachment", yes, () =>
                Text(connector.AddNotice(RequestingAgentUui, UUID.Parse(Fresh), UUID.Parse(NewNotice),
                    "Origin Grid", "Welcome", "first line\nsecond line", true, 3, "icon.tga",
                    UUID.Parse(AttachmentItem), AttachmentOwner)));
            Form(forms, stub, "add notice refused", no, () =>
                Text(connector.AddNotice(RequestingAgentUui, UUID.Parse(Fresh), UUID.Parse(NewNotice),
                    "Origin Grid", "Welcome", "first line\nsecond line", false, 0, "", UUID.Zero, "")));
            Form(forms, stub, "verify notice true", yes, () =>
                Text(connector.VerifyNotice(UUID.Parse(NewNotice), UUID.Parse(Fresh))));
            Form(forms, stub, "verify notice false", no, () =>
                Text(connector.VerifyNotice(UUID.Parse(NewNotice), UUID.Parse(Fresh))));
            Form(forms, stub, "verify notice an empty reply", "", () =>
                Text(connector.VerifyNotice(UUID.Parse(NewNotice), UUID.Parse(Fresh))));
            Form(forms, stub, "verify notice a reply that is not XML", "this is not XML", () =>
                Text(connector.VerifyNotice(UUID.Parse(NewNotice), UUID.Parse(Fresh))));
            return forms;
        }
        finally
        {
            server.Stop();
        }
    }

    static JsonObject CreateProxy(GroupsServiceHGConnector connector)
    {
        string reason;
        bool result = connector.CreateProxy(RequestingAgentUui, Newcomer, ProxyToken,
            UUID.Parse(Fresh), EastLocation, "East Users", out reason);
        return new JsonObject { ["result"] = Text(result), ["reason"] = reason };
    }

    /// A `bool` as the pin writes it, so the recorded answer carries the same
    /// text the wire does and the Rust side compares text with text.
    static JsonNode Text(bool value) => JsonValue.Create(value ? "True" : "False");

    /// <summary>
    /// One request through the connector's own path, made before any case.
    /// `MakeRequest` swallows every exception its HTTP call raises
    /// (GroupsServiceHGConnector.cs 266-275), so this makes the same call
    /// without the swallow: a stub that cannot be answered, or a reply the
    /// handler cannot write, is reported here with its own exception instead of
    /// arriving at a case as a refusal that looks like the pin's.
    ///
    /// The stub's own record of the request is read too, and a request it could
    /// not parse is refused here. Its reply check alone does not reach that: the
    /// stub answers a default reply when it has nothing queued, and that reply
    /// carries a RESULT, so a stub that threw while reading the request still
    /// answers something a case can parse and records an error in place of every
    /// wire capture of the half.
    /// </summary>
    static void Probe(uint port, RecordingStub stub)
    {
        string body = ServerUtils.BuildQueryString(new Dictionary<string, object>
        {
            ["METHOD"] = "VERIFYNOTICE",
            ["NoticeID"] = UnknownNotice,
            ["GroupID"] = Proxy,
        });
        string reply = SynchronousRestFormsRequester.MakeRequest(
            "POST", "http://127.0.0.1:" + port + "/hg-groups", body);
        if (stub.Requests.Count != 1)
            throw new InvalidOperationException("the stub took " + stub.Requests.Count
                + " requests through the connector's own path, and one was expected");
        JsonNode error = stub.Requests[0]["error"];
        if (error is not null)
            throw new InvalidOperationException("the stub could not read the request: "
                + error.GetValue<string>());
        if (!reply.Contains("<RESULT>", StringComparison.Ordinal))
            throw new InvalidOperationException("the stub answered " + reply);
    }

    /// One connector call: queue the reply, run the call, record the request
    /// the stub took and the answer the call returned. A call that throws is
    /// recorded as the exception's type, which is what the connector's own
    /// `MakeRequest` lets out of the method: its `try` wraps the HTTP call and
    /// `ParseXmlResponse` sits outside it (266-283).
    ///
    /// `request` is false for the one case that makes no request at all, so the
    /// count below still proves something: that the early return happened and
    /// not that the call failed on the way to the wire. Such a case queues
    /// nothing, because the stub's reply queue runs across the whole half and is
    /// served in order: a reply queued and never served would answer the next
    /// case and every case after it, and each label would then name a reply it
    /// did not get. The count of what is left unserved is asserted below for the
    /// same reason.
    static void Form(List<JsonObject> forms, RecordingStub stub, string label, string reply,
        Func<JsonNode> call, bool request = true)
    {
        if (request)
            stub.Queue(reply);
        int before = stub.Requests.Count;
        JsonNode answer;
        try
        {
            answer = call();
        }
        catch (Exception error)
        {
            answer = new JsonObject { ["threw"] = error.GetType().Name };
        }
        int made = stub.Requests.Count - before;
        if (made != (request ? 1 : 0))
            throw new InvalidOperationException(label + ": the connector made "
                + made + " requests, and " + (request ? "one" : "none") + " was expected");
        if (stub.Pending != 0)
            throw new InvalidOperationException(label + ": " + stub.Pending
                + " queued replies were left unserved, so the case after it would be answered with this one");
        forms.Add(new JsonObject
        {
            ["label"] = label,
            ["request"] = made == 0 ? null : stub.Requests[^1],
            // The reply the case fed, recorded beside the request and the answer
            // so that a replay of this half does not have to guess it: the Rust
            // side stands the same stub up, queues this text and compares the
            // bytes its own connector put on the wire and the answer its own
            // call returned. The one case that makes no request has no reply.
            ["reply"] = request ? JsonValue.Create(reply) : null,
            ["answer"] = answer,
        });
    }

    /// The reply a step of the first half recorded, decoded.
    static string Reply(List<JsonObject> steps, string label)
    {
        JsonObject step = steps.FirstOrDefault(entry => entry["label"]?.GetValue<string>() == label)
            ?? throw new InvalidOperationException("no step named " + label);
        return Encoding.UTF8.GetString(Convert.FromHexString(step["reply"]!.GetValue<string>()));
    }

    /// What the connector took out of a record reply. A null reply, a reply with
    /// no RESULT and a reply whose RESULT is NULL all answer null, as the
    /// connector's four early returns do (GroupsServiceHGConnector.cs 93-114).
    static JsonNode Answer(ExtendedGroupRecord record) => record == null
        ? null
        : JsonNode.Parse(JsonSerializer.Serialize(GroupsDataUtils.GroupRecord(record)));

    static JsonNode Answers(List<ExtendedGroupMembersData> members) => Rows(
        members.Select(member => JsonSerializer.Serialize(GroupsDataUtils.GroupMembersData(member))));

    static JsonNode Answers(List<GroupRolesData> roles) => Rows(
        roles.Select(role => JsonSerializer.Serialize(GroupsDataUtils.GroupRolesData(role))));

    static JsonNode Answers(List<ExtendedGroupRoleMembersData> members) => Rows(
        members.Select(member => JsonSerializer.Serialize(GroupsDataUtils.GroupRoleMembersData(member))));

    /// Each record written back through the pin's own `GroupsDataUtils`, so the
    /// recorded answer is the dictionary the connector holds and not a
    /// hand-picked field list. `JsonSerializer` writes a `Dictionary<string,
    /// object>` in its enumeration order, which is the order the dictionary was
    /// built in, and the four builders only add, so the order is the pin's own.
    static JsonNode Rows(IEnumerable<string> records) => new JsonArray(
        records.Select(record => JsonNode.Parse(record)).ToArray());

    /// <summary>
    /// A stub standing where the grid's offline IM service stands. The
    /// invitation path stores one message per invite and nothing reads it back,
    /// so the list is the whole evidence: it says whether an invite was sent,
    /// who it was from and to, and what it said.
    /// </summary>
    sealed class RecordingOfflineIm : IOfflineIMService
    {
        public readonly List<GridInstantMessage> Messages = new();

        public List<GridInstantMessage> GetMessages(UUID principalID) =>
            throw new NotImplementedException("the hypergrid service never reads messages back");

        public bool StoreMessage(GridInstantMessage im, out string reason)
        {
            Messages.Add(im);
            reason = string.Empty;
            return true;
        }

        public void DeleteMessages(UUID userID) =>
            throw new NotImplementedException("the hypergrid service never deletes messages");
    }

    /// <summary>
    /// A stub standing where the grid's account service stands. The hypergrid
    /// class reads exactly one method of it, by agent id, to build the
    /// universal identifiers the four reads answer with; the other eight members
    /// throw, so a call the port does not make cannot pass unnoticed.
    /// </summary>
    sealed class StubUserAccounts : IUserAccountService
    {
        readonly Dictionary<string, UserAccount> accounts = new(StringComparer.Ordinal);

        /// <summary>
        /// Stores one account under one id: the key it is looked up by and the
        /// <c>PrincipalID</c> the caller renders out of it are the same value,
        /// which is what the real service does because it looks the row up in
        /// that column and returns it (UserAccountService.cs 285-308,
        /// 204-260). An avatar's principal id is its agent id, so the two are one
        /// id here too.
        /// </summary>
        public void Add(string agentID, string firstName, string lastName) =>
            accounts[agentID] = new UserAccount(UUID.Parse(agentID))
            {
                FirstName = firstName,
                LastName = lastName,
            };

        public UserAccount GetUserAccount(UUID scopeID, UUID userID) =>
            accounts.TryGetValue(userID.ToString(), out UserAccount account) ? account : null;

        public UserAccount GetUserAccount(UUID scopeID, string FirstName, string LastName) =>
            throw new NotImplementedException();

        public UserAccount GetUserAccount(UUID scopeID, string Email) =>
            throw new NotImplementedException();

        public bool SetDisplayName(UUID agentID, string displayName) =>
            throw new NotImplementedException();

        public List<UserAccount> GetUserAccounts(UUID scopeID, string query) =>
            throw new NotImplementedException();

        public List<UserAccount> GetUserAccountsWhere(UUID scopeID, string where) =>
            throw new NotImplementedException();

        public List<UserAccount> GetUserAccounts(UUID scopeID, List<string> IDs) =>
            throw new NotImplementedException();

        public bool StoreUserAccount(UserAccount data) =>
            throw new NotImplementedException();

        public void InvalidateCache(UUID userID) =>
            throw new NotImplementedException();
    }

    /// <summary>
    /// A recording stub standing where another grid's hypergrid groups service
    /// stands: it keeps the bytes the connector sent and answers the reply the
    /// case queued. `Host` names an ephemeral port no two runs repeat, so it is
    /// recorded as a placeholder, as the notices shape's wire capture does.
    /// </summary>
    sealed class RecordingStub : BaseStreamHandler
    {
        readonly List<JsonObject> requests = new();
        readonly Queue<string> replies = new();

        public IReadOnlyList<JsonObject> Requests => requests;

        /// How many replies are queued and not yet served. The queue runs across
        /// the whole half and not per form, so a form that leaves one behind
        /// shifts every answer after it by one.
        public int Pending => replies.Count;

        public RecordingStub() : base("POST", "/hg-groups") { }

        public void Queue(string reply) => replies.Enqueue(reply);

        protected override byte[] ProcessRequest(string path, Stream request,
            IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            // The request is recorded before anything that can throw, and a
            // failure to read it is recorded beside it: the connector's
            // `MakeRequest` swallows every exception its call raises, so a
            // handler that could not read its own bytes would otherwise arrive
            // at a case as a refusal that looks like the pin's own.
            var recorded = new JsonObject();
            requests.Add(recorded);
            try
            {
                using var reader = new StreamReader(request);
                string body = reader.ReadToEnd();
                // `IOSHttpRequest.Headers` is a `NameValueCollection`
                // (IOSHttpRequest.cs 43), so it enumerates its keys and not
                // pairs; a cast to a pair is an `InvalidCastException` the catch
                // below would record in place of the request.
                //
                // What the set holds is the pin's own HTTP stack's and not the
                // connector's: `remote_addr` and `remote_port` are the peer the
                // server saw, `keep-alive` is Mono's, and `content-type` is the
                // one the connector's own request sets. There is no `Host` among
                // them. Only the source port varies between two runs of the same
                // code, so it is the one value replaced. The Rust replay of this
                // fixture compares the method, the path, the body and its length
                // and not this list, because the two HTTP stacks do not send the
                // same headers and a list one of them invented is not a contract.
                var headers = new JsonArray();
                foreach (string key in httpRequest.Headers)
                {
                    string value = httpRequest.Headers[key] ?? "";
                    if (key.Equals("remote_port", StringComparison.OrdinalIgnoreCase))
                        value = "<remote-port>";
                    headers.Add(new JsonArray { JsonValue.Create(key), JsonValue.Create(value) });
                }
                recorded["method"] = httpRequest.HttpMethod;
                recorded["path"] = httpRequest.UriPath;
                recorded["headers"] = headers;
                recorded["body"] = body;
                recorded["bodyLength"] = Encoding.UTF8.GetByteCount(body);
            }
            catch (Exception error)
            {
                recorded["error"] = error.GetType().Name + ": " + error.Message;
            }
            // Unreachable once `Form` queues one reply per request and asserts
            // the queue is drained: it is here so that a request nobody queued
            // for answers with text that says so, and not with a plausible NULL.
            string reply = replies.Count > 0
                ? replies.Dequeue()
                : "<ServerResponse><REASON>no reply was queued for this request"
                    + "</REASON><RESULT>NULL</RESULT></ServerResponse>";
            httpResponse.StatusCode = 200;
            httpResponse.ContentType = "application/xml";
            return Encoding.UTF8.GetBytes(reply);
        }
    }
}
