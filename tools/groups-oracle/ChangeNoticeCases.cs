// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned change notices over HTTP (Q33f): what Robust's groups service
// tells the region servers after a change, and what the region's handler
// answers.
//
// Four shapes share the one run. The `groups` steps drive the pinned
// GroupsServicePostHandler with the key and a recorder notifier, and record
// each reply with the Changed calls the tell branch (GroupsServiceRobustConnector.cs
// 173-179) made; the `changed` steps drive the pinned GroupsChangedHandler over
// the same loopback server and read the effect through a real
// RemoteConnectorCacheWrapper, the pin's own test shape
// (GroupsChangeNoticeTests.cs 50-65): a fetch counter that moves when and only
// when a forget reaches the cache, plus the pin's own parse of the body
// (GroupsChangeNotice.Groups/Agents) as what the caches were told. The
// `notifier` steps drive the pinned GroupsChangeNotifier through the seams its
// constructor exposes for tests (207-215) and record the posts. The `wire`
// step drives the notifier's real Post against a raw loopback stub and records
// the request bytes, which is the wire `production_poster` mirrors.
//
// Every recorded body is deterministic: no UUID.Random() and no stamp enters
// any step, so the fixture needs none of the service shape's placeholders and
// the ids below are fixed (the ff01-ff08 range, which nothing else uses). The
// one body the pin does not fix is the gathered notice: its two fields' values
// come out of unordered ConcurrentDictionaries (201-202), so the recorded
// gathered bodies carry their values in sorted order — the comparison the
// pin's own tests make (GroupsChangeNoticeTests.cs 170) — and the verify
// compares that canonical form, not one run's enumeration.

using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Groups;

static class ChangeNoticeCases
{
    /// The key the pin's own tests use (GroupsChangeNoticeTests.cs 47).
    const string Key = "the groups key";

    // This fixture's ids, the ff range no other fixture file carries.
    const string ChGroup = "00000000-0000-4000-8000-ffff00000001";
    const string ChOther = "00000000-0000-4000-8000-ffff00000002";
    const string ChAgent = "00000000-0000-4000-8000-ffff00000003";
    const string ChReader = "00000000-0000-4000-8000-ffff00000004";
    const string NGroupA = "00000000-0000-4000-8000-ffff00000005";
    const string NGroupB = "00000000-0000-4000-8000-ffff00000006";
    const string NAgent = "00000000-0000-4000-8000-ffff00000007";
    const string NAgentUui = "00000000-0000-4000-8000-ffff00000008";
    const string Zero = "00000000-0000-0000-0000-000000000000";

    /// A hypergrid visitor's identifier, the shape the pin's test 114 caches.
    const string Visitor = ";http://elsewhere.example:8002/;Visiting Person";

    static readonly string Agent = ChAgent + Visitor;
    static readonly string AgentUpper = Agent.ToUpperInvariant();

    public static int Run(string action, string pin, uint port, string path)
    {
        string realm = GroupsServiceCases.Realm();
        string userRealm = GroupsServiceCases.UserRealm();
        string directory = Path.GetDirectoryName(Path.GetFullPath(path))!;
        JsonNode seed = JsonNode.Parse(File.ReadAllText(Path.Combine(directory, "seed.json")))
            ?? throw new InvalidOperationException("empty seed.json");

        // As in GroupsServiceCases.Run: temporary copies of the two committed
        // fixtures, removed when this returns or throws.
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

            var groups = new OpenSim.Data.SQLite.SQLiteGroupsData(ado, realm);
            var users = new OpenSim.Data.SQLite.SQLiteGridUserData(userAdo, userRealm);
            GroupsServiceCases.WriteSeed(groups, users, seed);

            List<JsonObject> steps = new();
            steps.AddRange(HttpSteps(port, ado, realm, userAdo, userRealm));
            steps.AddRange(NotifierSteps());
            steps.Add(WireStep());

            var document = new
            {
                pin,
                backend = "sqlite",
                key = Key,
                gather_ms_default = (int)GroupsChangeNotifier.Gather.TotalMilliseconds,
                steps
            };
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
                        "change-notice observations differ"
                        + GroupsServiceCases.FirstDifference(recorded, json));
            }
            Console.WriteLine($"groups: {steps.Count} change-notice steps match on sqlite");
            return 0;
        }
        finally
        {
            GroupsServiceCases.RemoveCopies(copies);
        }
    }

    // The HTTP half: one loopback server carries both pinned handlers, the
    // groups handler with the key and a recorder, and the region's changed
    // handler with the same key.

    /// <summary>The recorder the groups handler tells; its bag drains per step.</summary>
    sealed class Recorder : IGroupsChangeNotifier
    {
        public readonly ConcurrentBag<(string Group, string Agent)> Told = new();

        public void Changed(UUID groupID, string agentID = null)
            => Told.Add((groupID.ToString(), agentID));
    }

    static List<JsonObject> HttpSteps(uint port, string ado, string realm,
        string userAdo, string userRealm)
    {
        // As in GroupsServiceCases.Exchange: the plugin path is the built
        // assembly's own, because the pin's loader resolves it beside the
        // running assembly.
        string provider = typeof(OpenSim.Data.SQLite.SQLiteGroupsData).Assembly.Location;
        var config = new IniConfigSource();
        IConfig groupsSection = config.AddConfig("Groups");
        groupsSection.Set("StorageProvider", provider);
        groupsSection.Set("ConnectionString", ado);
        groupsSection.Set("Realm", realm);
        groupsSection.Set("SecretKey", Key);
        IConfig usersSection = config.AddConfig("GridUserService");
        usersSection.Set("StorageProvider", provider);
        usersSection.Set("ConnectionString", userAdo);
        usersSection.Set("Realm", userRealm);

        // The two-argument GroupsService is the one the pin's own store tests
        // use; the four-argument handler is the one the connector builds with
        // the key and the notifier (GroupsServiceRobustConnector.cs 79).
        var service = new GroupsService(config, "Groups");
        var recorder = new Recorder();
        var handler = new GroupsServicePostHandler(service, null!, Key, recorder);
        var changed = new GroupsChangedHandler(Key);

        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(handler);
        server.AddStreamHandler(changed);
        server.Start(false, false);

        using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false })
        {
            Timeout = TimeSpan.FromSeconds(20),
        };
        var steps = new List<JsonObject>();
        try
        {
            foreach ((string label, string body, string key) in GroupsCases())
                steps.Add(SendGroups(client, port, recorder, label, body, key));
            foreach (ChangedCase step in ChangedCases())
                steps.Add(SendChanged(client, port, step));
        }
        finally
        {
            server.Stop();
            client.Dispose();
        }
        return steps;
    }

    /// <summary>
    /// One POST /groups per step: a body that changes each of the nine methods
    /// the tell branch names, the exclusions (INVITE, a read), the three GroupID
    /// shapes the branch refuses, and the two key-gate refusals. The order is
    /// the state's: the self-join precedes the self-leave, the role add the
    /// role remove, and every mutation is answered by the pin and replayed the
    /// same way on the Rust side.
    /// </summary>
    static (string Label, string Body, string Key)[] GroupsCases() =>
    [
        // PUTGROUP (the no-perms update answers the unchanged record and
        // writes nothing).
        ("putgroup update no perms",
            "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + GroupsServiceCases.Other
            + "&GroupID=" + GroupsServiceCases.East + "&Charter=hacked&MembershipFee=1&OpenEnrollment=False",
            Key),
        // ADDAGENTTOGROUP: East is open in the seed, so the self-join goes
        // through, and REMOVEAGENTFROMGROUP leaves it as it was.
        ("addagent self open",
            "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + GroupsServiceCases.Stranger
            + "&AgentID=" + GroupsServiceCases.Stranger + "&GroupID=" + GroupsServiceCases.East
            + "&RoleID=" + GroupsServiceCases.Everyone,
            Key),
        ("removeagent self",
            "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + GroupsServiceCases.Stranger
            + "&AgentID=" + GroupsServiceCases.Stranger + "&GroupID=" + GroupsServiceCases.East,
            Key),
        // PUTROLE and REMOVEROLE on a role the seed does not carry.
        ("putrole add ejectors",
            "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&GroupID=" + GroupsServiceCases.East + "&RoleID=" + GroupsServiceCases.Ejectors
            + "&Name=Ejectors&Description=may%20eject&Title=Ejector&Powers=4",
            Key),
        ("removerole ejectors",
            "METHOD=REMOVEROLE&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&GroupID=" + GroupsServiceCases.East + "&RoleID=" + GroupsServiceCases.Ejectors,
            Key),
        // AGENTROLE add and delete on a seeded member.
        ("agentrole add",
            "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + GroupsServiceCases.East
            + "&RoleID=" + GroupsServiceCases.Land,
            Key),
        ("agentrole delete",
            "METHOD=AGENTROLE&OP=DELETE&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + GroupsServiceCases.East
            + "&RoleID=" + GroupsServiceCases.Land,
            Key),
        // SETACTIVE (the pin's own self-set shape).
        ("setactive group self",
            "METHOD=SETACTIVE&OP=GROUP&RequestingAgentID=" + GroupsServiceCases.Member
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + GroupsServiceCases.West,
            Key),
        // UPDATEMEMBERSHIP, twice: the plain member's own choice, and the
        // visitor's universal identifier as the AgentID, whose text the tell
        // branch carries verbatim while the dispatch reads its head.
        ("updatemembership self",
            "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + GroupsServiceCases.Member
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + GroupsServiceCases.East
            + "&AcceptNotices=False&ListInProfile=True",
            Key),
        ("updatemembership uui agent",
            "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + GroupsServiceCases.Member
            + "&AgentID=" + GroupsServiceCases.Member + Visitor.Replace(" ", "%20")
            + "&GroupID=" + GroupsServiceCases.East
            + "&AcceptNotices=True&ListInProfile=False",
            Key),
        // ADDNOTICE with an id the constructor refuses: the failure document,
        // and the tell still fires on the method and the group.
        ("addnotice refused id",
            "METHOD=ADDNOTICE&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&GroupID=" + GroupsServiceCases.East + "&NoticeID=nope",
            Key),
        // The exclusions: INVITE is not a cached change, and a read is not a
        // change at all.
        ("invite is not a change",
            "METHOD=INVITE&OP=ADD&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&InviteID=" + GroupsServiceCases.InviteOne + "&GroupID=" + GroupsServiceCases.East
            + "&RoleID=" + GroupsServiceCases.Land + "&AgentID=" + GroupsServiceCases.Other,
            Key),
        ("getgroup is not a change",
            "METHOD=GETGROUP&RequestingAgentID=" + GroupsServiceCases.Nobody
            + "&GroupID=" + GroupsServiceCases.East,
            Key),
        // The three GroupID refusals: the zero id, a text TryParse refuses,
        // and the tailed id the branch's TryParse (174) refuses while the
        // handlers' constructor accepts — the shape that tells the two parses
        // apart.
        ("membership zero group",
            "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + GroupsServiceCases.Member
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + Zero
            + "&AcceptNotices=True&ListInProfile=False",
            Key),
        ("putrole bad group",
            "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&GroupID=nope&RoleID=" + GroupsServiceCases.Land
            + "&Name=x&Description=x&Title=x&Powers=0",
            Key),
        ("putrole tailed group",
            "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&GroupID=" + GroupsServiceCases.East + "x&RoleID=" + GroupsServiceCases.Land
            + "&Name=x&Description=x&Title=x&Powers=0",
            Key),
        ("putrole no group id",
            "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + GroupsServiceCases.Owner
            + "&RoleID=" + GroupsServiceCases.Land
            + "&Name=x&Description=x&Title=x&Powers=0",
            Key),
        // The key gate (143-149): refused before the body is read, so these
        // answer 403 with nothing told.
        ("gate without the key",
            "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + GroupsServiceCases.Member
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + GroupsServiceCases.East
            + "&AcceptNotices=False&ListInProfile=True",
            null),
        ("gate with the wrong key",
            "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + GroupsServiceCases.Member
            + "&AgentID=" + GroupsServiceCases.Member + "&GroupID=" + GroupsServiceCases.East
            + "&AcceptNotices=False&ListInProfile=True",
            "not the key"),
    ];

    static JsonObject SendGroups(HttpClient client, uint port, Recorder recorder,
        string label, string body, string key)
    {
        while (recorder.Told.TryTake(out _))
        {
        }
        using var request = new HttpRequestMessage(HttpMethod.Post, "http://127.0.0.1:" + port + "/groups");
        if (key != null)
            request.Headers.TryAddWithoutValidation(GroupsSecretKey.Header, key);
        request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
        using var response = client.Send(request);
        byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
        var notified = new JsonArray();
        foreach ((string group, string agent) in recorder.Told.ToArray())
        {
            notified.Add(new JsonObject { ["group"] = group, ["agent"] = agent });
        }
        return new JsonObject
        {
            ["label"] = label,
            ["kind"] = "groups",
            ["method"] = "POST",
            ["target"] = "/groups",
            ["body"] = body,
            ["key"] = key,
            ["status"] = (int)response.StatusCode,
            ["contentType"] = response.Content.Headers.ContentType?.ToString() ?? "",
            ["reply"] = Convert.ToHexStringLower(reply),
            ["notified"] = notified,
        };
    }

    // The changed steps: one POST /groups-changed each, read through a real
    // cache wrapper whose fetch counter is what the pin's own tests observe.

    sealed class ChangedCase
    {
        public string Label = "";
        public string Body = "";
        public string Key;
        public bool AgentCache;
        public string Cached = "";
        public string Subject = "";
    }

    static ChangedCase[] ChangedCases() =>
    [
        new()
        {
            Label = "a region forgets a group it is told of",
            Body = GroupsChangeNotice.Body(new[] { UUID.Parse(ChGroup) }),
            Key = Key,
            Cached = ChGroup,
            Subject = ChGroup,
        },
        new()
        {
            Label = "a region takes no notice without the key",
            Body = GroupsChangeNotice.Body(new[] { UUID.Parse(ChGroup) }),
            Cached = ChGroup,
            Subject = ChGroup,
        },
        new()
        {
            Label = "a region takes no notice with the wrong key",
            Body = GroupsChangeNotice.Body(new[] { UUID.Parse(ChGroup) }),
            Key = "not the key",
            Cached = ChGroup,
            Subject = ChGroup,
        },
        new()
        {
            Label = "a change to one group keeps what is cached about another",
            Body = GroupsChangeNotice.Body(new[] { UUID.Parse(ChOther) }),
            Key = Key,
            Cached = ChGroup,
            Subject = ChGroup,
        },
        new()
        {
            Label = "an avatar's own groups are forgotten when they change",
            Body = GroupsChangeNotice.Body(new[] { UUID.Parse(ChOther) }, new[] { AgentUpper }),
            Key = Key,
            AgentCache = true,
            Cached = Agent,
            Subject = AgentUpper,
        },
        new()
        {
            Label = "an avatar not named keeps what is cached",
            Body = GroupsChangeNotice.Body(new[] { UUID.Parse(ChOther) }),
            Key = Key,
            AgentCache = true,
            Cached = Agent,
            Subject = Agent,
        },
        new()
        {
            Label = "a malformed group is left out and the good one forgotten",
            Body = "GroupIDs=" + ChGroup + ",not-a-uuid," + Zero + "&Other=" + ChOther,
            Key = Key,
            Cached = ChGroup,
            Subject = ChGroup,
        },
        new()
        {
            Label = "an empty body takes and forgets nothing",
            Body = "",
            Key = Key,
            Cached = ChGroup,
            Subject = ChGroup,
        },
    ];

    static JsonObject SendChanged(HttpClient client, uint port, ChangedCase step)
    {
        var cache = new RemoteConnectorCacheWrapper(null);
        int fetches = 0;
        void Read()
        {
            if (step.AgentCache)
                cache.GetAgentGroupMemberships(step.Cached,
                    () => { fetches++; return new List<GroupMembershipData>(); });
            else
                cache.GetGroupMembers(ChReader, UUID.Parse(step.Cached),
                    () => { fetches++; return new List<ExtendedGroupMembersData>(); });
        }

        Read();
        Read();
        if (fetches != 1)
            throw new InvalidOperationException(
                step.Label + ": the seed read fetched " + fetches + " times, not once");
        int before = fetches;

        using var request = new HttpRequestMessage(HttpMethod.Post,
            "http://127.0.0.1:" + port + GroupsChangeNotice.Path);
        if (step.Key != null)
            request.Headers.TryAddWithoutValidation(GroupsSecretKey.Header, step.Key);
        request.Content = new StringContent(step.Body, Encoding.UTF8, "application/x-www-form-urlencoded");
        using var response = client.Send(request);
        byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();

        Read();
        int after = fetches;

        // What the caches were told: the pin's own parse of the body, recorded
        // only for a notice the handler took, because a refusal reads nothing.
        var groups = new JsonArray();
        var agents = new JsonArray();
        if ((int)response.StatusCode == 200)
        {
            foreach (UUID group in GroupsChangeNotice.Groups(step.Body))
                groups.Add(group.ToString());
            foreach (string agent in GroupsChangeNotice.Agents(step.Body))
                agents.Add(agent);
        }

        return new JsonObject
        {
            ["label"] = step.Label,
            ["kind"] = "changed",
            ["method"] = "POST",
            ["target"] = GroupsChangeNotice.Path,
            ["body"] = step.Body,
            ["key"] = step.Key,
            ["status"] = (int)response.StatusCode,
            ["contentType"] = response.Content.Headers.ContentType?.ToString() ?? "",
            ["reply"] = Convert.ToHexStringLower(reply),
            ["subject"] = new JsonObject
            {
                ["kind"] = step.AgentCache ? "agent" : "group",
                ["value"] = step.Subject,
            },
            ["fetches_before"] = before,
            ["fetches_after"] = after,
            ["expect"] = new JsonObject { ["groups"] = groups, ["agents"] = agents },
        };
    }

    // The notifier steps: the pinned GroupsChangeNotifier through the seams
    // its constructor exposes for tests (207-215), each pinning one behaviour
    // of GroupsChangeNoticeTests.cs with fixed ids.

    static List<JsonObject> NotifierSteps() =>
    [
        GatherDedup(),
        Unreachable(),
        AgentsCarried(),
        ZeroGroup(),
        Disposed(),
        ListingFails(),
        EmptyListing(),
    ];

    /// The pin's test 152: four URIs over two servers, three changes, one post
    /// per server, the groups compared as a set because the pending dictionary
    /// is unordered at the pin (201-202) and sorted in its own tests (170).
    static JsonObject GatherDedup()
    {
        string[] servers =
        [
            "http://sim-a.example:9000/",
            "http://sim-a.example:9000",
            "http://SIM-A.example:9000/",
            "http://sim-b.example:9010/",
        ];
        var posts = new ConcurrentBag<(string Url, string Body, string Key)>();
        using var notifier = new GroupsChangeNotifier(() => servers, Key,
            (url, body, key) => { posts.Add((url, body, key)); return true; },
            TimeSpan.FromMilliseconds(100));
        notifier.Changed(UUID.Parse(NGroupA));
        notifier.Changed(UUID.Parse(NGroupB));
        notifier.Changed(UUID.Parse(NGroupA));
        Require(WaitFor(() => posts.Count >= 2, TimeSpan.FromSeconds(5)),
            "the gathered posts never arrived");
        Thread.Sleep(300);
        Require(posts.Count == 2, $"the gathered changes posted {posts.Count} times, not 2");
        string[] urls = posts.Select(p => p.Url).OrderBy(u => u, StringComparer.Ordinal).ToArray();
        Require(urls.SequenceEqual(new[]
            {
                "http://sim-a.example:9000" + GroupsChangeNotice.Path,
                "http://sim-b.example:9010" + GroupsChangeNotice.Path,
            }), "the gathered posts went to " + string.Join(",", urls));
        foreach ((_, string body, string key) in posts)
        {
            Require(key == Key, "a gathered post did not carry the key");
            string[] got = GroupsChangeNotice.Groups(body)
                .Select(g => g.ToString()).OrderBy(g => g, StringComparer.Ordinal).ToArray();
            Require(got.SequenceEqual(new[] { NGroupA, NGroupB }.OrderBy(g => g, StringComparer.Ordinal)),
                "a gathered body names " + body);
        }
        return NotifierRecord(
            "the gathered changes post once per distinct server",
            100, servers,
            [(NGroupA, null), (NGroupB, null), (NGroupA, null)],
            posts.OrderBy(p => p.Url, StringComparer.Ordinal)
                .Select(p => (p.Url, p.Body, p.Key)).ToArray(),
            failPrefix: null, reached: null, dispose: false, listingFails: false,
            waitMs: 5000, quietMs: 300);
    }

    /// The pin's test 174: one server's post throwing does not stop the other.
    static JsonObject Unreachable()
    {
        string[] servers = ["http://down.example/", "http://up.example/"];
        var reached = new ConcurrentBag<string>();
        using var notifier = new GroupsChangeNotifier(() => servers, Key,
            (url, body, key) =>
            {
                if (url.StartsWith("http://down", StringComparison.Ordinal))
                    throw new WebException("down");
                reached.Add(url);
                return true;
            },
            TimeSpan.FromMilliseconds(50));
        notifier.Changed(UUID.Parse(NGroupA));
        Require(WaitFor(() => reached.Count == 1, TimeSpan.FromSeconds(5)),
            "the reachable server was never told");
        Thread.Sleep(300);
        Require(reached.Count == 1, $"the unreachable server was told {reached.Count} more times");
        return NotifierRecord(
            "a region server that cannot be reached does not stop the others",
            50, servers,
            [(NGroupA, null)],
            [],
            failPrefix: "http://down",
            reached: reached.ToArray(),
            dispose: false, listingFails: false,
            waitMs: 5000, quietMs: 300);
    }

    /// Two changes carrying an agent each, one a visitor's universal
    /// identifier: the body names both groups and both avatars.
    static JsonObject AgentsCarried()
    {
        string[] servers = ["http://sim-c.example:9020/"];
        var posts = new ConcurrentBag<(string Url, string Body, string Key)>();
        using var notifier = new GroupsChangeNotifier(() => servers, Key,
            (url, body, key) => { posts.Add((url, body, key)); return true; },
            TimeSpan.FromMilliseconds(100));
        string uui = NAgentUui + Visitor;
        notifier.Changed(UUID.Parse(NGroupA), NAgent);
        notifier.Changed(UUID.Parse(NGroupB), uui);
        Require(WaitFor(() => posts.Count >= 1, TimeSpan.FromSeconds(5)),
            "the agents' post never arrived");
        Thread.Sleep(300);
        Require(posts.Count == 1, $"the gathered changes posted {posts.Count} times, not 1");
        foreach ((_, string body, string key) in posts)
        {
            Require(key == Key, "the post did not carry the key");
            string[] gotGroups = GroupsChangeNotice.Groups(body)
                .Select(g => g.ToString()).OrderBy(g => g, StringComparer.Ordinal).ToArray();
            string[] gotAgents = GroupsChangeNotice.Agents(body)
                .OrderBy(a => a, StringComparer.Ordinal).ToArray();
            Require(gotGroups.SequenceEqual(new[] { NGroupA, NGroupB }.OrderBy(g => g, StringComparer.Ordinal)),
                "the body's groups are " + body);
            Require(gotAgents.SequenceEqual(new[] { NAgent, uui }.OrderBy(a => a, StringComparer.Ordinal)),
                "the body's agents are " + body);
        }
        return NotifierRecord(
            "a notice carries its agents too",
            100, servers,
            [(NGroupA, NAgent), (NGroupB, uui)],
            posts.OrderBy(p => p.Url, StringComparer.Ordinal)
                .Select(p => (p.Url, p.Body, p.Key)).ToArray(),
            failPrefix: null, reached: null, dispose: false, listingFails: false,
            waitMs: 5000, quietMs: 300);
    }

    /// The zero group tells nothing (225), so nothing is ever scheduled.
    static JsonObject ZeroGroup()
    {
        string[] servers = ["http://sim-d.example:9030/"];
        var posts = new ConcurrentBag<(string Url, string Body, string Key)>();
        using var notifier = new GroupsChangeNotifier(() => servers, Key,
            (url, body, key) => { posts.Add((url, body, key)); return true; },
            TimeSpan.FromMilliseconds(50));
        notifier.Changed(UUID.Zero, NAgent);
        Thread.Sleep(1000);
        Require(posts.Count == 0, $"the zero group posted {posts.Count} times");
        return NotifierRecord(
            "a zero group tells nothing",
            50, servers,
            [(Zero, NAgent)],
            [],
            failPrefix: null, reached: null, dispose: false, listingFails: false,
            waitMs: 1000, quietMs: 300);
    }

    /// A disposed notifier tells nothing (225, 286).
    static JsonObject Disposed()
    {
        string[] servers = ["http://sim-e.example:9040/"];
        var posts = new ConcurrentBag<(string Url, string Body, string Key)>();
        var notifier = new GroupsChangeNotifier(() => servers, Key,
            (url, body, key) => { posts.Add((url, body, key)); return true; },
            TimeSpan.FromMilliseconds(50));
        notifier.Dispose();
        notifier.Changed(UUID.Parse(NGroupA));
        Thread.Sleep(1000);
        Require(posts.Count == 0, $"the disposed notifier posted {posts.Count} times");
        return NotifierRecord(
            "a disposed notifier tells nothing",
            50, servers,
            [(NGroupA, null)],
            [],
            failPrefix: null, reached: null, dispose: true, listingFails: false,
            waitMs: 1000, quietMs: 300);
    }

    /// A server listing that throws warns and returns (258-262): nothing posts.
    static JsonObject ListingFails()
    {
        string[] servers = ["http://sim-f.example:9050/"];
        var posts = new ConcurrentBag<(string Url, string Body, string Key)>();
        using var notifier = new GroupsChangeNotifier(
            () => throw new WebException("the grid is down"), Key,
            (url, body, key) => { posts.Add((url, body, key)); return true; },
            TimeSpan.FromMilliseconds(50));
        notifier.Changed(UUID.Parse(NGroupA));
        Thread.Sleep(1000);
        Require(posts.Count == 0, $"the failed listing posted {posts.Count} times");
        return NotifierRecord(
            "a failed server listing sends nothing",
            50, servers,
            [(NGroupA, null)],
            [],
            failPrefix: null, reached: null, dispose: false, listingFails: true,
            waitMs: 1000, quietMs: 300);
    }

    /// No servers online: the body is built and nothing posts (265-276 over an
    /// empty list).
    static JsonObject EmptyListing()
    {
        string[] servers = [];
        var posts = new ConcurrentBag<(string Url, string Body, string Key)>();
        using var notifier = new GroupsChangeNotifier(() => servers, Key,
            (url, body, key) => { posts.Add((url, body, key)); return true; },
            TimeSpan.FromMilliseconds(50));
        notifier.Changed(UUID.Parse(NGroupA));
        Thread.Sleep(1000);
        Require(posts.Count == 0, $"the empty listing posted {posts.Count} times");
        return NotifierRecord(
            "an empty server list sends nothing",
            50, servers,
            [(NGroupA, null)],
            [],
            failPrefix: null, reached: null, dispose: false, listingFails: false,
            waitMs: 1000, quietMs: 300);
    }

    /// <summary>
    /// One notifier step's record. The gather window is injected per step (as
    /// the pin's own tests inject it) because 250 ms buys nothing at this
    /// scale; the default the pin carries is the fixture's
    /// `gather_ms_default`, which the replay asserts against.
    /// </summary>
    static JsonObject NotifierRecord(string label, int gatherMs, string[] servers,
        (string Group, string Agent)[] changes, (string Url, string Body, string Key)[] posts,
        string failPrefix, string[] reached, bool dispose, bool listingFails,
        int waitMs, int quietMs)
    {
        var serverNodes = new JsonArray();
        foreach (string server in servers)
            serverNodes.Add(server);
        var changeNodes = new JsonArray();
        foreach ((string group, string agent) in changes)
            changeNodes.Add(new JsonObject { ["group"] = group, ["agent"] = agent });
        var postNodes = new JsonArray();
        foreach ((string url, string body, string key) in posts)
            postNodes.Add(new JsonObject
            {
                ["url"] = url,
                ["body"] = CanonicalNoticeBody(body),
                ["key"] = key,
            });
        var reachedNodes = new JsonArray();
        if (reached != null)
            foreach (string url in reached)
                reachedNodes.Add(url);
        var step = new JsonObject
        {
            ["label"] = label,
            ["kind"] = "notifier",
            ["gather_ms"] = gatherMs,
            ["servers"] = serverNodes,
            ["changes"] = changeNodes,
            ["posts"] = postNodes,
            ["wait_ms"] = waitMs,
            ["quiet_ms"] = quietMs,
        };
        if (failPrefix != null)
            step["fail_prefix"] = failPrefix;
        if (reached != null)
            step["reached"] = reachedNodes;
        if (dispose)
            step["dispose"] = true;
        if (listingFails)
            step["listing_fails"] = true;
        return step;
    }

    /// <summary>
    /// The gathered body with its two fields' values in sorted order. The
    /// pin's pending sets are unordered ConcurrentDictionaries (201-202) and
    /// its own tests compare gathered bodies as sorted sets
    /// (GroupsChangeNoticeTests.cs 170), so the enumeration order a run sees
    /// is not fixed and the recorded order is one arbitrary enumeration of
    /// them. The values go through the pin's own readers and body builder, so
    /// the canonical body is what the pin would send had its sets iterated in
    /// sorted order; a single-value body is unchanged by the sort, and the
    /// wire capture keeps the pin's literal bytes.
    /// </summary>
    static string CanonicalNoticeBody(string body)
    {
        List<UUID> groups = GroupsChangeNotice.Groups(body)
            .OrderBy(g => g.ToString(), StringComparer.Ordinal)
            .ToList();
        List<string> agents = GroupsChangeNotice.Agents(body)
            .OrderBy(agent => agent, StringComparer.Ordinal)
            .ToList();
        return GroupsChangeNotice.Body(groups, agents);
    }

    // The wire step: the notifier's real Post (post seam omitted, 279-284)
    // against a raw loopback stub, so the recorded request is the bytes
    // MakeRequest (WebUtil.cs 1227-1315) put on the wire.

    static JsonObject WireStep()
    {
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        int port = ((IPEndPoint)listener.LocalEndpoint).Port;
        var captured = new TaskCompletionSource<(string Line, List<string[]> Headers, byte[] Body)>();
        _ = Task.Run(() =>
        {
            try
            {
                using TcpClient client = listener.AcceptTcpClient();
                using NetworkStream stream = client.GetStream();
                var buffer = new List<byte>();
                while (true)
                {
                    int b = stream.ReadByte();
                    if (b < 0)
                        break;
                    buffer.Add((byte)b);
                    if (buffer.Count >= 4
                        && buffer[^4] == '\r' && buffer[^3] == '\n'
                        && buffer[^2] == '\r' && buffer[^1] == '\n')
                        break;
                }
                string head = Encoding.ASCII.GetString(buffer.ToArray());
                string[] lines = head.Split("\r\n", StringSplitOptions.RemoveEmptyEntries);
                var headers = new List<string[]>();
                long length = 0;
                bool expect = false;
                foreach (string line in lines.Skip(1))
                {
                    int colon = line.IndexOf(':');
                    if (colon < 0)
                        continue;
                    string name = line[..colon].Trim();
                    string value = line[(colon + 1)..].Trim();
                    // The stub listens on an ephemeral port, so the Host
                    // header names a port no two runs repeat. Record it as a
                    // placeholder; the Rust replay asserts the header is the
                    // loopback address and leaves the port to its own stub.
                    if (name.Equals("Host", StringComparison.OrdinalIgnoreCase))
                        value = "127.0.0.1:<port>";
                    headers.Add([name, value]);
                    if (name.Equals("Content-Length", StringComparison.OrdinalIgnoreCase))
                        length = long.Parse(value);
                    if (name.Equals("Expect", StringComparison.OrdinalIgnoreCase))
                        expect = true;
                }
                if (expect)
                {
                    // The stub answers the continue the request asked for, so
                    // the body follows without the 350 ms timeout.
                    stream.Write(Encoding.ASCII.GetBytes("HTTP/1.1 100 Continue\r\n\r\n"));
                }
                var body = new byte[length];
                int read = 0;
                while (read < length)
                {
                    int n = stream.Read(body, read, (int)(length - read));
                    if (n <= 0)
                        break;
                    read += n;
                }
                stream.Write(Encoding.ASCII.GetBytes(
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK"));
                captured.TrySetResult((lines[0], headers, body));
            }
            catch (Exception error)
            {
                captured.TrySetException(error);
            }
        });

        string agent = NAgentUui + Visitor;
        var notifier = new GroupsChangeNotifier(() => new[] { $"http://127.0.0.1:{port}/" }, Key);
        notifier.Changed(UUID.Parse(NGroupA), agent);
        if (!captured.Task.Wait(TimeSpan.FromSeconds(10)))
        {
            listener.Stop();
            notifier.Dispose();
            throw new InvalidOperationException("the stub never saw the notice");
        }
        listener.Stop();
        notifier.Dispose();
        var (line, headers, body) = captured.Task.Result;
        string expected = GroupsChangeNotice.Body(new[] { UUID.Parse(NGroupA) }, new[] { agent });
        if (Encoding.UTF8.GetString(body) != expected)
            throw new InvalidOperationException("the captured body is not the pin's notice body");

        var headerNodes = new JsonArray();
        foreach (string[] header in headers)
            headerNodes.Add(new JsonArray { header[0], header[1] });
        var changeNodes = new JsonArray
        {
            new JsonObject { ["group"] = NGroupA, ["agent"] = agent },
        };
        return new JsonObject
        {
            ["label"] = "the real post carries the wire the port mirrors",
            ["kind"] = "wire",
            ["changes"] = changeNodes,
            ["request_line"] = line,
            ["headers"] = headerNodes,
            ["body"] = Convert.ToHexStringLower(body),
            ["reply_status"] = 200,
            ["reply_body"] = "OK",
        };
    }

    static bool WaitFor(Func<bool> done, TimeSpan within)
    {
        var watch = System.Diagnostics.Stopwatch.StartNew();
        while (watch.Elapsed < within)
        {
            if (done())
                return true;
            Thread.Sleep(20);
        }
        return done();
    }

    static void Require(bool condition, string what)
    {
        if (!condition)
            throw new InvalidOperationException(what);
    }
}