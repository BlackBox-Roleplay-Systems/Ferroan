// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Records what the pinned C# answers for the seeded groups store, so the
// Rust readers can be compared against it instead of hand-written
// expectations (Q745): the three seed agents' active-membership answers,
// Local through `GroupsService.GetAgentActiveMembership`, and Remote over the
// real `GETMEMBERSHIP` wire — request bytes, reply bytes and the parsed
// answer — with `GroupsServiceRemoteConnector` posting through a recording
// handler to the same `GroupsServicePostHandler` Robust would run.
//
// Q758 adds the row list one `ActivateGroup` (368) sends to the viewer as 389
// beside each agent's single membership: `GroupsService.GetAgentGroupMemberships`
// locally and `GroupsServiceRemoteConnector.GetMemberships` over the `ALL=true`
// wire, every one of the eighteen fields `MembershipRecord` carries, sorted into
// the canonical order `Canonical` states before it is written.

using System.Data.SQLite;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Servers;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Framework.ServiceAuth;
using OpenSim.Groups;

internal static class MembershipCases
{
    // The three seed agents of fixtures/group-memberships/seed.sql: the
    // member holds East's Everyone and Land roles, the owner holds the
    // Owners role, and the non-member has no principal row at all.
    private static readonly (string Agent, string Label)[] CaseAgents =
    {
        ("00000000-0000-0000-0000-000000000001", "member"),
        ("00000000-0000-0000-0000-000000000002", "owner"),
        ("00000000-0000-0000-0000-000000000003", "nonmember"),
    };

    public static int Run(string[] args)
    {
        if (args.Length != 4)
        {
            Console.Error.WriteLine("usage: GroupsOracle membership <generate|verify> <pin> <fixture.json>");
            return 2;
        }
        string action = args[1];
        string pin = args[2];
        string fixture = args[3];
        if ((action != "generate" && action != "verify") || pin.Length == 0)
        {
            Console.Error.WriteLine("membership expects generate or verify, and a non-empty pin");
            return 2;
        }
        string ado = Environment.GetEnvironmentVariable("FERROAN_GROUPS_ADO") ?? "";
        string seed = Environment.GetEnvironmentVariable("FERROAN_GROUPS_MEMBERSHIP_SEED") ?? "";
        if (ado.Length == 0 || seed.Length == 0)
        {
            Console.Error.WriteLine("FERROAN_GROUPS_ADO and FERROAN_GROUPS_MEMBERSHIP_SEED are required");
            return 2;
        }

        try
        {
            Run(action, pin, fixture, ado, seed);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(Scrub(error.ToString()));
            return 1;
        }
    }

    private static void Run(string action, string pin, string fixture, string ado, string seedPath)
    {
        Seed(seedPath, ado);

        // Two loopback ports: the connector posts to the wire port, the
        // recording handler forwards to the service port, where the same
        // `GroupsServicePostHandler` and `GroupsService` Robust would run
        // answer. Nothing leaves the machine.
        uint wirePort = FreePort();
        uint servicePort = FreePort();

        var config = new IniConfigSource();
        IConfig database = config.AddConfig("DatabaseService");
        // ServerUtils.LoadPlugin resolves the provider as a path, and the
        // oracle's per-project artifacts layout does not put
        // OpenSim.Data.SQLite.dll beside the executable, so name the assembly
        // the runtime already loaded through the project reference. The same
        // dll serves both plugins GroupsServiceBase loads (IGroupsData and
        // IGridUserData), as it does on a real grid.
        database.Set("StorageProvider", typeof(OpenSim.Data.SQLite.SQLiteGroupsData).Assembly.Location);
        database.Set("ConnectionString", ado);
        IConfig groups = config.AddConfig("Groups");
        groups.Set("GroupsServerURI", $"http://127.0.0.1:{wirePort}/");

        GroupsService service = new GroupsService(config);

        var serviceHttp = new BaseHttpServer(servicePort)
        {
            ListenIPAddress = IPAddress.Loopback
        };
        serviceHttp.AddStreamHandler(new GroupsServicePostHandler(service, ServiceAuth.Create(config, "Groups")));
        serviceHttp.Start(false, false);

        Recorder recorder = new Recorder(servicePort);
        var wire = new BaseHttpServer(wirePort)
        {
            ListenIPAddress = IPAddress.Loopback
        };
        wire.AddStreamHandler(recorder);
        wire.Start(false, false);

        try
        {
            GroupsServiceRemoteConnector connector = new GroupsServiceRemoteConnector(config);
            var agents = new JsonArray();
            foreach ((string agent, string label) in CaseAgents)
            {
                ExtendedGroupMembershipData local = service.GetAgentActiveMembership(agent, agent);
                ExtendedGroupMembershipData remote = connector.GetMembership(agent, agent, UUID.Zero);
                (string Body, string Reply) post = recorder.Last();

                // Q758: the row list beside the single membership. The local arm
                // is the local connector's pass-through
                // (`GroupsServiceLocalConnectorModule.cs` 298-301) to the
                // service method of the same name; the remote arm is the remote
                // module's reach to `GetMemberships`
                // (`GroupsServiceRemoteConnectorModule.cs` 247-253), which posts
                // `ALL=true` and reads the row list back over the real wire, so
                // the recorder's pair taken after it is that call's own.
                List<GroupMembershipData> localRows =
                    Canonical(service.GetAgentGroupMemberships(agent, agent));
                List<GroupMembershipData> remoteRows = Canonical(connector.GetMemberships(agent, agent));
                (string RowsBody, string RowsReply) rowsPost = recorder.Last();

                agents.Add(new JsonObject
                {
                    ["agent"] = agent,
                    ["label"] = label,
                    ["local"] = MembershipJson(local),
                    ["local_rows"] = RowsJson(localRows),
                    ["remote"] = new JsonObject
                    {
                        ["request"] = post.Body,
                        ["response"] = post.Reply,
                        ["parsed"] = MembershipJson(remote),
                    },
                    ["remote_rows"] = new JsonObject
                    {
                        ["request"] = rowsPost.RowsBody,
                        ["response"] = rowsPost.RowsReply,
                        ["rows"] = RowsJson(remoteRows),
                    },
                });
            }
            string json = JsonSerializer.Serialize(
                new { pin, agents },
                new JsonSerializerOptions { WriteIndented = true }) + "\n";
            Directory.CreateDirectory(Path.GetDirectoryName(fixture));
            if (action == "generate")
            {
                File.WriteAllText(fixture, json);
                Console.WriteLine($"groups: recorded {agents.Count} agents into {fixture}");
            }
            else
            {
                if (File.ReadAllText(fixture) != json)
                    throw new InvalidDataException("the recorded membership answers differ from the committed fixture");
                Console.WriteLine($"groups: membership fixture matches {fixture}");
            }
        }
        finally
        {
            wire.Stop(true);
            serviceHttp.Stop(true);
        }
    }

    // The recorded answer: the four fields the readers compare. A null
    // membership records JSON null, as the readers answer it.
    private static JsonNode MembershipJson(ExtendedGroupMembershipData membership)
    {
        if (membership == null)
            return null;
        return new JsonObject
        {
            ["group_id"] = membership.GroupID.ToString(),
            ["group_name"] = membership.GroupName,
            ["group_title"] = membership.GroupTitle,
            ["group_powers"] = membership.GroupPowers.ToString(),
        };
    }

    // The recorded row list: every one of the eighteen fields
    // `MembershipRecord` (`crates/ferroan-services/src/groups/service.rs`
    // 139-158) carries and `GroupMembershipKey`
    // (`xtask/src/owner_lookups.rs` 587-606) lists, in that order and no other
    // — four ids, four texts, three numbers and seven flags. The three numbers
    // are recorded as the decimal text the pin's own writer puts on the wire
    // (`GroupsDataUtils.GroupMembershipData` 207, 212, 216), because
    // `GroupPowers` reaches `u64::MAX` in the owner's row and a JSON number is
    // not exact for it; the seven flags are JSON booleans; and the four texts go
    // through the pin's own `Sanitize` (`GroupsExtendedData.cs` 103-106), which
    // is what the wire carries, so a null and an empty text are one recorded
    // value. The seed's three agents never reach that: every membership row's
    // selected role is among its group's roles, so `MembershipOf` 804-805 always
    // assigns a title.
    private static JsonArray RowsJson(List<GroupMembershipData> rows)
    {
        var array = new JsonArray();
        foreach (GroupMembershipData row in rows)
        {
            array.Add(new JsonObject
            {
                ["group_id"] = row.GroupID.ToString(),
                ["group_name"] = GroupsDataUtils.Sanitize(row.GroupName),
                ["group_powers"] = row.GroupPowers.ToString(),
                ["group_title"] = GroupsDataUtils.Sanitize(row.GroupTitle),
                ["accept_notices"] = row.AcceptNotices,
                ["access_token"] = AccessTokenOf(row),
                ["active"] = row.Active,
                ["active_role"] = row.ActiveRole.ToString(),
                ["allow_publish"] = row.AllowPublish,
                ["charter"] = GroupsDataUtils.Sanitize(row.Charter),
                ["contribution"] = row.Contribution.ToString(),
                ["founder_id"] = row.FounderID.ToString(),
                ["group_picture"] = row.GroupPicture.ToString(),
                ["list_in_profile"] = row.ListInProfile,
                ["mature_publish"] = row.MaturePublish,
                ["membership_fee"] = row.MembershipFee.ToString(),
                ["open_enrollment"] = row.OpenEnrollment,
                ["show_in_list"] = row.ShowInList,
            });
        }
        return array;
    }

    /// <summary>
    /// Sorts a row list into the canonical order the fixture records it in, and
    /// returns it.
    ///
    /// The pin fixes no order. `GetAgentGroupMemberships`' four statements
    /// (`GroupsService.cs` 824-834) carry no `ORDER BY`, so the list is the
    /// store's plan order. The same is measured of the pin's role statements:
    /// `fixtures/groups/README.md` records `RetrieveRoles` answering a created
    /// group's roles with no `ORDER BY` and "its order flipped in about one run
    /// in ten", and the `alike_lists` doc in `xtask/src/owner_lookups.rs`
    /// compares the two role lists after a sort for that reason. A fixture whose
    /// row order can flip is a fixture that fails verify at random, so the rows
    /// are sorted here the way the `notices` shape sorts its gathered bodies
    /// (`ChangeNoticeCases.cs` 759-779): field by field, in the order
    /// `GroupMembershipKey` states, each with its own type's natural order, so
    /// two runs write the same bytes whatever plan the store chose. The Rust
    /// reader sorts its own side the same way before it compares.
    /// </summary>
    private static List<GroupMembershipData> Canonical(List<GroupMembershipData> rows)
    {
        rows.Sort(CompareRows);
        return rows;
    }

    private static int CompareRows(GroupMembershipData left, GroupMembershipData right)
    {
        return FirstNonZero(
            Text(left.GroupID.ToString(), right.GroupID.ToString()),
            Text(GroupsDataUtils.Sanitize(left.GroupName), GroupsDataUtils.Sanitize(right.GroupName)),
            left.GroupPowers.CompareTo(right.GroupPowers),
            Text(GroupsDataUtils.Sanitize(left.GroupTitle), GroupsDataUtils.Sanitize(right.GroupTitle)),
            left.AcceptNotices.CompareTo(right.AcceptNotices),
            Text(AccessTokenOf(left), AccessTokenOf(right)),
            left.Active.CompareTo(right.Active),
            Text(left.ActiveRole.ToString(), right.ActiveRole.ToString()),
            left.AllowPublish.CompareTo(right.AllowPublish),
            Text(GroupsDataUtils.Sanitize(left.Charter), GroupsDataUtils.Sanitize(right.Charter)),
            left.Contribution.CompareTo(right.Contribution),
            Text(left.FounderID.ToString(), right.FounderID.ToString()),
            Text(left.GroupPicture.ToString(), right.GroupPicture.ToString()),
            left.ListInProfile.CompareTo(right.ListInProfile),
            left.MaturePublish.CompareTo(right.MaturePublish),
            left.MembershipFee.CompareTo(right.MembershipFee),
            left.OpenEnrollment.CompareTo(right.OpenEnrollment),
            left.ShowInList.CompareTo(right.ShowInList));
    }

    // `AccessToken` is the one of the eighteen the base type does not carry: it
    // is declared on `ExtendedGroupMembershipData`
    // (`GroupsExtendedData.cs` 48-51). Both arms do build the derived type —
    // `MembershipOf` 792-794 assigns the token from the membership row, and the
    // wire reader `GroupsDataUtils.GroupMembershipData` (223) returns it — but
    // both methods hand back `List<GroupMembershipData>`, so the token is read
    // through a pattern match. A row that is not the derived type records the
    // empty text `Sanitize` gives a null (103-106), which no row at this pin
    // reaches. The sort compares the sanitized text, so the canonical order is
    // the order of the values the fixture records and not of two the pin
    // distinguishes only before it writes them.
    private static string AccessTokenOf(GroupMembershipData row)
    {
        return row is ExtendedGroupMembershipData extended
            ? GroupsDataUtils.Sanitize(extended.AccessToken)
            : string.Empty;
    }

    // The first of the eighteen compares that is not a tie, or zero when every
    // one of them is.
    private static int FirstNonZero(params int[] orders)
    {
        foreach (int order in orders)
            if (order != 0)
                return order;
        return 0;
    }

    private static int Text(string left, string right) =>
        string.Compare(left, right, StringComparison.Ordinal);

    // Seeds the scratch store: whole-line comments go, then the remainder
    // splits on ';'. seed.sql has no embedded semicolons, so each fragment is
    // one statement.
    private static void Seed(string seedPath, string ado)
    {
        var text = new StringBuilder();
        foreach (string line in File.ReadAllLines(seedPath))
        {
            if (!line.TrimStart().StartsWith("--"))
                text.AppendLine(line);
        }
        using (var connection = new SQLiteConnection(ado))
        {
            connection.Open();
            foreach (string statement in text.ToString().Split(';'))
            {
                if (statement.Trim().Length == 0)
                    continue;
                using (var command = connection.CreateCommand())
                {
                    command.CommandText = statement;
                    command.ExecuteNonQuery();
                }
            }
        }
    }

    private static uint FreePort()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        int port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        return (uint)port;
    }

    private static string Scrub(string text)
    {
        return Regex.Replace(text, "(?i)(password\\s*=\\s*)([^;\\s'\"]+)", "$1***");
    }

    // The recording handler: takes the connector's POST body verbatim,
    // forwards it unchanged to the service port, and records the pair.
    private sealed class Recorder : BaseStreamHandler
    {
        private readonly string target;
        private readonly object gate = new object();
        private readonly List<(string Body, string Reply)> posts = new List<(string Body, string Reply)>();

        public Recorder(uint servicePort)
            : base("POST", "/groups")
        {
            target = $"http://127.0.0.1:{servicePort}/groups";
        }

        public (string Body, string Reply) Last()
        {
            lock (gate)
            {
                if (posts.Count == 0)
                    throw new InvalidOperationException("no request was recorded");
                return posts[posts.Count - 1];
            }
        }

        protected override byte[] ProcessRequest(string path, Stream requestData,
            IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            string body;
            using (StreamReader reader = new StreamReader(requestData))
                body = reader.ReadToEnd();

            byte[] reply;
            using (var client = new HttpClient(new SocketsHttpHandler { UseProxy = false })
            {
                Timeout = TimeSpan.FromSeconds(30)
            })
            {
                using (var request = new HttpRequestMessage(System.Net.Http.HttpMethod.Post, target))
                {
                    request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
                    using (HttpResponseMessage response = client.Send(request))
                        reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                }
            }

            lock (gate)
                posts.Add((body, Encoding.UTF8.GetString(reply)));
            return reply;
        }
    }
}