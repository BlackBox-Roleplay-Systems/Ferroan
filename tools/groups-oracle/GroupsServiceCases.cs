// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned Groups V2 connector over HTTP, on one SQLite store: the reads of
// Q33d and the writes of Q33e.
//
// The seed rows are written through IGroupsData and IGridUserData before the
// server starts, so the Rust side seeds the same database through its own
// production write path and the two agree because Q33a's cross-read proved
// those agree, not because both were hand-fed the same numbers.
//
// Every step is one POST /groups exchange. The reply is kept as hex so the
// bytes are exact, and the status and content type with it.
//
// A write step also records the dump: every row of the eight `os_groups_Store`
// tables after the step, each column cast to text so the two sides read the
// same strings out of the same engine. Three values a write leaves are the
// run's own clock or the run's own randomness, and neither can be recorded:
// the notices' and bans' stamp cells, the invitations' `CURRENT_TIMESTAMP`
// cell, and the three ids `UUID.Random()` draws for a created group. Both
// sides replace those with the same placeholders — a stamp cell inside the
// run's window becomes `<stamp>`, and the three ids the reply itself names
// (plus the one role of the new group that is neither) become `<group>`,
// `<owner-role>` and `<officers>` — so what the fixture holds is the write's
// shape and not either run's clock or dice, and the rows are sorted after
// substitution so the random ids' positions carry nothing. A recorded body
// may name the new group as `<group>` too; each side substitutes its own id
// when it sends, so the fixture holds the request shape and neither run's id.

using System.Globalization;
using System.Linq;
using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Groups;

static class GroupsServiceCases
{
    // Synthetic identifiers, as fixtures/group-memberships/seed.sql uses.
    internal const string East = "00000000-0000-4000-8000-00000000000a";
    internal const string West = "00000000-0000-4000-8000-00000000000b";
    const string Proxy = "00000000-0000-4000-8000-00000000000c";
    const string Bare = "00000000-0000-4000-8000-00000000000d";
    const string Unlisted = "00000000-0000-4000-8000-00000000000e";
    const string Wildcard = "00000000-0000-4000-8000-00000000000f";
    // The Everyone role is the zero UUID in every group, and a group with no
    // owners role names the zero UUID too. OpenMetaverse's `UUID.IsZero` is a
    // byte comparison, so a `4000-8000` spelling of zero is not zero: the first
    // recording of this fixture gave Proxy, Hidden and Sale an owner role of
    // that spelling, `GroupRules.PowersOf` matched the Everyone role against it
    // and answered `AllPowers` for all three.
    internal const string Everyone = "00000000-0000-0000-0000-000000000000";
    internal const string Land = "00000000-0000-4000-8000-000000000010";
    const string Owners = "00000000-0000-4000-8000-000000000020";
    const string Public = "00000000-0000-4000-8000-000000000030";
    /// <summary>East's ban role, whose `Powers` is exactly
    /// `GroupPowers.GroupBanAccess` and nothing else.</summary>
    const string Bans = "00000000-0000-4000-8000-000000000040";
    /// <summary>What `GetGroupMembers` reads as "do not check visibility" (328).</summary>
    const string ZeroAgent = "00000000-0000-0000-0000-000000000000";
    internal const string Member = "00000000-0000-4000-8000-000000000001";
    internal const string Owner = "00000000-0000-4000-8000-000000000002";
    const string Offline = "00000000-0000-4000-8000-000000000003";
    /// <summary>East's fourth member, who holds the Everyone role alone: the
    /// refused side of the `GETBANS` pair that pins `GroupBanAccess`.</summary>
    const string PlainMember = "00000000-0000-4000-8000-000000000004";
    const string Banned = "00000000-0000-4000-8000-000000000005";
    const string BannedToo = "00000000-0000-4000-8000-000000000006";
    /// <summary>East's fifth member, who holds Everyone and the ban role, so
    /// the ban role's bit is the only ability past Everyone the holder has.</summary>
    const string BanHolder = "00000000-0000-4000-8000-000000000007";
    internal const string Stranger = "00000000-0000-4000-8000-000000009999";
    internal const string Nobody = "00000000-0000-4000-8000-ffffffffffff";
    const string NoticeOne = "00000000-0000-4000-8000-0000000000a1";
    const string NoticeTwo = "00000000-0000-4000-8000-0000000000a2";
    const string NoticeWest = "00000000-0000-4000-8000-0000000000b1";
    const string Insignia = "00000000-0000-4000-8000-0000000000b2";
    const string Founder = "00000000-0000-4000-8000-000000000002";

    /// OpenMetaverse `GroupPowers.MemberVisible`, bit 47, read out of the
    /// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly Tranquillity ships.
    const string MemberVisible = "140737488355328";

    /// OpenMetaverse `GroupPowers.GroupBanAccess`, bit 51, read out of the same
    /// assembly; the seed's Bans role carries exactly this value, and the pair
    /// of `GETBANS` steps below is answered only by a build whose bit is 51.
    const string GroupBanAccess = "2251799813685248";

    public static int Run(string action, string pin, uint port, string path)
    {
        string realm = Realm();
        string userRealm = UserRealm();

        string directory = Path.GetDirectoryName(Path.GetFullPath(path))!;
        JsonNode seed = JsonNode.Parse(File.ReadAllText(Path.Combine(directory, "seed.json")))
            ?? throw new InvalidOperationException("empty seed.json");

        // A temporary copy of each committed fixture, as the estate and
        // Experience oracle makes its own, and removed when this returns or
        // throws: the run that fails its comparison is the one most likely to
        // leave the copies behind, and 22 of them had accumulated in
        // .scratch/tmp before this. An environment variable overrides one with
        // a whole connection string, for a run against a database prepared
        // elsewhere, and an override names no file to remove.
        var copies = new List<string>();
        // Both connections are opened inside the `try`: `Connection`
        // records a copy's path and then copies it, and throws when the
        // fixture is missing or the copy fails, so a throw from the second
        // call would leave the first call's copy in `$TMPDIR` with no
        // cleanup entered to remove it.
        try
        {
            string ado = Connection(
                Environment.GetEnvironmentVariable("FERROAN_GROUPS_ADO"),
                Path.Combine(directory, "..", "db", "sqlite", "os_groups_Store.db"),
                copies);
            string userAdo = Connection(
                Environment.GetEnvironmentVariable("FERROAN_GROUPS_GRIDUSER_ADO"),
                Path.Combine(directory, "..", "db", "sqlite", "GridUserStore.db"),
                copies);

            var groups = new OpenSim.Data.SQLite.SQLiteGroupsData(ado, realm);
            var users = new OpenSim.Data.SQLite.SQLiteGridUserData(userAdo, userRealm);
            WriteSeed(groups, users, seed);

            List<JsonObject> steps = Exchange(port, ado, realm, userAdo, userRealm, Cases());

            var document = new { pin, backend = "sqlite", steps };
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
                        "groups HTTP observations differ" + FirstDifference(recorded, json));
            }
            Console.WriteLine($"groups: {steps.Count} steps match on sqlite");
            return 0;
        }
        finally
        {
            RemoveCopies(copies);
        }
    }

    /// <summary>
    /// The three <c>GETMEMBERSHIP</c> bodies <c>fixtures/group-memberships</c>
    /// holds, regenerated at the pin (Q33d).
    /// </summary>
    /// <remarks>
    /// The request bytes are the ones <c>xtask/src/group_memberships.rs</c>
    /// checks the region sends, and the store is that harness's
    /// <c>seed.sql</c> applied to a copy of the committed
    /// <c>os_groups_Store</c> fixture after the plugin's own migration has run,
    /// so these are the pinned handler's replies to the same three requests the
    /// live comparison makes.
    /// </remarks>
    public static int RunMemberships(string action, string pin, uint port, string directory)
    {
        // The argument is the fixture directory itself, not a file in it, so
        // GetDirectoryName is not applied.
        string fixture = Directory.Exists(directory)
            ? Path.GetFullPath(directory)
            : Path.GetDirectoryName(Path.GetFullPath(directory))!;
        string sql = File.ReadAllText(Path.Combine(fixture, "seed.sql"));
        // As in Run: the copies are removed whether the bodies match or not,
        // and a mismatch throws out of the loop below.
        var copies = new List<string>();
        // Both connections are opened inside the `try`: `Connection`
        // records a copy's path and then copies it, and throws when the
        // fixture is missing or the copy fails, so a throw from the second
        // call would leave the first call's copy in `$TMPDIR` with no
        // cleanup entered to remove it.
        try
        {
            string ado = Connection(
                Environment.GetEnvironmentVariable("FERROAN_GROUPS_ADO"),
                Path.Combine(fixture, "..", "db", "sqlite", "os_groups_Store.db"),
                copies);
            string userAdo = Connection(
                Environment.GetEnvironmentVariable("FERROAN_GROUPS_GRIDUSER_ADO"),
                Path.Combine(fixture, "..", "db", "sqlite", "GridUserStore.db"),
                copies);

            // The constructor runs the os_groups_Store migration, which on the
            // committed fixture is a no-op. The seed lands after it and the
            // version must still read 2 on either side, so a column seed.sql
            // names that the migration dropped or renamed fails here rather
            // than quietly changing a body.
            _ = new OpenSim.Data.SQLite.SQLiteGroupsData(ado, Realm());
            RequireVersion(ado);
            Execute(ado, sql);
            RequireVersion(ado);
            _ = new OpenSim.Data.SQLite.SQLiteGridUserData(userAdo, UserRealm());

            List<JsonObject> steps = Exchange(
                port, ado, Realm(), userAdo, UserRealm(), MembershipCases());
            string[] names = ["member", "nonmember", "owner"];
            for (int i = 0; i < names.Length; i++)
            {
                byte[] reply = Convert.FromHexString(steps[i]["reply"].GetValue<string>());
                string file = Path.Combine(fixture, names[i] + ".xml");
                if (action == "generate")
                    File.WriteAllBytes(file, reply);
                else if (!File.ReadAllBytes(file).AsSpan().SequenceEqual(reply))
                    throw new InvalidOperationException(names[i] + ".xml differs from the pin");
            }
            Console.WriteLine($"groups: {names.Length} membership bodies match on sqlite at {pin}");
            return 0;
        }
        finally
        {
            RemoveCopies(copies);
        }
    }

    /// <summary>Start the pinned handler on a loopback server and send each case.</summary>
    static List<JsonObject> Exchange(uint port, string ado, string realm,
        string userAdo, string userRealm, (string Label, string Body, bool Dump)[] cases)
    {
        // GroupsServiceBase resolves StorageProvider through the pin's plugin
        // loader, which looks for the file beside the running assembly, so it
        // takes the built SQLite plugin's own path, as the estate oracle's does.
        string provider = typeof(OpenSim.Data.SQLite.SQLiteGroupsData).Assembly.Location;
        var config = new IniConfigSource();
        IConfig groupsSection = config.AddConfig("Groups");
        groupsSection.Set("StorageProvider", provider);
        groupsSection.Set("ConnectionString", ado);
        groupsSection.Set("Realm", realm);
        IConfig usersSection = config.AddConfig("GridUserService");
        usersSection.Set("StorageProvider", provider);
        usersSection.Set("ConnectionString", userAdo);
        usersSection.Set("Realm", userRealm);

        // The two-argument constructor is the one the pin's own store tests use:
        // the one-argument one starts a 24 hour cleanup timer.
        var service = new GroupsService(config, "Groups");
        var handler = new GroupsServicePostHandler(service, null!);

        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(handler);
        server.Start(false, false);

        using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false })
        {
            Timeout = TimeSpan.FromSeconds(20),
        };
        var steps = new List<JsonObject>();
        // The window the stamps are judged against: every step's dump is taken
        // and normalized against `now`, and a stamp below the start is a seed's
        // and stays. The Rust replay runs the same window over its own run.
        var state = new RunState { StartUtc = DateTime.UtcNow };
        try
        {
            foreach ((string label, string body, bool dump) in cases)
            {
                string sent = SubstituteBody(body, state);
                JsonObject step = Send(client, port, label, sent);
                // The recorded body is the case's own text, placeholders and
                // all: what the run sent carried this run's ids, which the
                // fixture must not hold.
                step["body"] = body;
                string reply = Encoding.UTF8.GetString(Convert.FromHexString(step["reply"].GetValue<string>()));
                if (dump
                    && body.Contains("METHOD=PUTGROUP", StringComparison.Ordinal)
                    && body.Contains("OP=ADD", StringComparison.Ordinal))
                    DiscoverRandoms(ado, reply, state);
                DateTime nowUtc = DateTime.UtcNow;
                step["reply"] = Convert.ToHexStringLower(
                    Encoding.UTF8.GetBytes(NormalizeReply(reply, state, nowUtc)));
                if (dump)
                    step["dump"] = DumpTables(ado, state, nowUtc);
                steps.Add(step);
            }
        }
        finally
        {
            server.Stop();
            client.Dispose();
        }
        return steps;
    }

    /// <summary>
    /// The first line on which the recorded document and this run's differ,
    /// named so a mismatch says which step moved instead of only that one did.
    /// The documents are one JSON object per step with the same key order on
    /// both sides, so the first differing line is inside the first step that
    /// moved.
    /// </summary>
    internal static string FirstDifference(string recorded, string built)
    {
        string[] a = recorded.Split('\n');
        string[] b = built.Split('\n');
        for (int i = 0; i < Math.Min(a.Length, b.Length); i++)
            if (a[i] != b[i])
                return $": line {i + 1}, the file reads {Trim(a[i])} but this run built {Trim(b[i])}";
        return $": the file has {a.Length} lines and this run built {b.Length}";
    }

    static string Trim(string line) => line.Length <= 200 ? line : line.Substring(0, 200) + "...";

    internal static string Realm()
    {
        string realm = Environment.GetEnvironmentVariable("FERROAN_GROUPS_REALM");
        return string.IsNullOrEmpty(realm) ? "os_groups" : realm;
    }

    internal static string UserRealm()
    {
        string realm = Environment.GetEnvironmentVariable("FERROAN_GROUPS_GRIDUSER_REALM");
        return string.IsNullOrEmpty(realm) ? "GridUser" : realm;
    }

    /// <summary>The `os_groups_Store` version the committed fixture carries.</summary>
    const int GroupsStoreVersion = 2;

    static void RequireVersion(string ado)
    {
        using var connection = new System.Data.SQLite.SQLiteConnection(ado);
        connection.Open();
        using var command = connection.CreateCommand();
        command.CommandText = "select version from migrations where name = 'os_groups_Store'";
        object version = command.ExecuteScalar()
            ?? throw new InvalidOperationException("no os_groups_Store migration row");
        if (Convert.ToInt32(version) != GroupsStoreVersion)
            throw new InvalidOperationException(
                $"os_groups_Store is at version {version}, not {GroupsStoreVersion}");
    }

    /// <summary>
    /// `seed.sql`'s statements in order. The file holds no semicolon inside a
    /// literal and no comment but whole lines, so splitting on `;` is exact.
    /// </summary>
    static void Execute(string ado, string sql)
    {
        using var connection = new System.Data.SQLite.SQLiteConnection(ado);
        connection.Open();
        foreach (string chunk in sql.Split(';'))
        {
            var lines = new List<string>();
            foreach (string line in chunk.Split('\n'))
                if (!line.TrimStart().StartsWith("--"))
                    lines.Add(line);
            string statement = string.Join('\n', lines).Trim();
            if (statement.Length == 0)
                continue;
            using var command = connection.CreateCommand();
            command.CommandText = statement;
            command.ExecuteNonQuery();
        }
    }

    // The three agents fixtures/group-memberships/seed.sql seeds, in the order
    // xtask/src/group_memberships.rs names its cases. These are the all-zero
    // spelling Uuid::from_u128 gives, not the addon's 4000-8000 ids above.
    const string SeedMember = "00000000-0000-0000-0000-000000000001";
    const string SeedNonmember = "00000000-0000-0000-0000-000000000003";
    const string SeedOwner = "00000000-0000-0000-0000-000000000002";

    static (string, string, bool)[] MembershipCases() =>
    [
        ("member", MembershipForm(SeedMember), false),
        ("nonmember", MembershipForm(SeedNonmember), false),
        ("owner", MembershipForm(SeedOwner), false),
    ];

    /// <summary>
    /// The form the region's remote connector sends, which
    /// `xtask/src/group_memberships.rs` compares byte for byte.
    /// </summary>
    static string MembershipForm(string agent) =>
        $"AgentID={agent}&ALL=true&RequestingAgentID={ZeroAgent}&METHOD=GETMEMBERSHIP";

    static JsonObject Send(HttpClient client, uint port, string label, string body)
    {
        using var request = new HttpRequestMessage(HttpMethod.Post, "http://127.0.0.1:" + port + "/groups");
        request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
        using var response = client.Send(request);
        byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
        return new JsonObject
        {
            ["label"] = label,
            ["method"] = "POST",
            ["target"] = "/groups",
            ["body"] = body,
            ["status"] = (int)response.StatusCode,
            ["contentType"] = response.Content.Headers.ContentType?.ToString() ?? "",
            ["reply"] = Convert.ToHexStringLower(reply),
        };
    }

    /// One POST /groups body per step: the reads of Q33d, then the writes of
    /// Q33e and the reads that check what they left.
    static (string, string, bool)[] Cases() =>
        ReadCases()
            .Select(read => (read.Item1, read.Item2, false))
            .Concat(WriteCases())
            .ToArray();

    /// <summary>
    /// Every read the connector answers, each with its hit and its miss, and
    /// the dispatcher's own paths (Q33d, unchanged).
    /// </summary>
    static (string, string)[] ReadCases() =>
    [
        // The dispatcher (GroupsServiceRobustConnector.cs 141-189, 196-251).
        ("no method", ""),
        ("empty body", "&"),
        ("unknown method", "METHOD=NOSUCHMETHOD&RequestingAgentID=" + Nobody),
        ("method a list", "METHOD[]=GETGROUP&RequestingAgentID=" + Nobody),
        ("method not first", "RequestingAgentID=" + Nobody + "&METHOD=GETGROUP&GroupID=" + East),
        // GETGROUP (297-328).
        ("getgroup by id", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + East),
        ("getgroup by name", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&Name=East"),
        ("getgroup by name wildcard", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&Name=Sale%20100%25"),
        ("getgroup id wins over name", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + West + "&Name=East"),
        ("getgroup missing", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + Nobody),
        ("getgroup name missing", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&Name=NoSuchGroup"),
        ("getgroup neither key", "METHOD=GETGROUP&RequestingAgentID=" + Nobody),
        ("getgroup no requester", "METHOD=GETGROUP&GroupID=" + East),
        ("getgroup bad id", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=not-a-uuid"),
        ("getgroup braced id", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID={" + East + "}"),
        ("getgroup id a list", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID[]=" + East),
        // GETMEMBERSHIP (389-444).
        ("membership one", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Member + "&GroupID=" + East),
        ("membership active", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Member),
        ("membership active zero group", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Member + "&GroupID=" + Nobody),
        ("membership all", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Member + "&ALL=true"),
        ("membership all empty value", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Member + "&ALL="),
        ("membership all none", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Stranger + "&ALL=true"),
        ("membership none", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Stranger + "&GroupID=" + East),
        ("membership no agent", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody),
        ("membership no requester", "METHOD=GETMEMBERSHIP&AgentID=" + Member),
        ("membership bad group", "METHOD=GETMEMBERSHIP&RequestingAgentID=" + Nobody + "&AgentID=" + Member + "&GroupID=nope"),
        // GETGROUPMEMBERS (446-479).
        ("members zero requester", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Nobody + "&GroupID=" + East),
        ("members member requester", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Member + "&GroupID=" + East),
        ("members outsider", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Stranger + "&GroupID=" + East),
        // The zero requester is the pin's "do not check visibility", so it sees
        // every title although it is in no role.
        ("members zero agent", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + ZeroAgent + "&GroupID=" + East),
        ("members empty group", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Nobody + "&GroupID=" + Bare),
        ("members missing group", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Nobody + "&GroupID=" + Nobody),
        ("members no group", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Nobody),
        // GETBANS (533-559).
        ("bans owner", "METHOD=GETBANS&RequestingAgentID=" + Owner + "&GroupID=" + East),
        ("bans member denied", "METHOD=GETBANS&RequestingAgentID=" + Member + "&GroupID=" + East),
        ("bans outsider denied", "METHOD=GETBANS&RequestingAgentID=" + Stranger + "&GroupID=" + East),
        ("bans empty group", "METHOD=GETBANS&RequestingAgentID=" + Owner + "&GroupID=" + West),
        ("bans missing group", "METHOD=GETBANS&RequestingAgentID=" + Owner + "&GroupID=" + Nobody),
        ("bans no group", "METHOD=GETBANS&RequestingAgentID=" + Owner),
        // The pair that pins `GroupPowers.GroupBanAccess` (bit 51) from both
        // sides: BanHolder holds East's Everyone and Bans roles and is answered
        // the ban list, PlainMember holds Everyone alone and is refused. The
        // holder is not the group's owners role, which answers AllPowers over
        // every bit, so a mirror whose bit is any other answers it the refusal
        // document; a mirror whose bit is 3 answers PlainMember the list.
        ("bans holder allowed", "METHOD=GETBANS&RequestingAgentID=" + BanHolder + "&GroupID=" + East),
        ("bans plain member denied", "METHOD=GETBANS&RequestingAgentID=" + PlainMember + "&GroupID=" + East),
        // GETGROUPROLES (580-611) and GETROLEMEMBERS (613-644).
        ("roles", "METHOD=GETGROUPROLES&RequestingAgentID=" + Nobody + "&GroupID=" + East),
        ("roles empty group", "METHOD=GETGROUPROLES&RequestingAgentID=" + Nobody + "&GroupID=" + Bare),
        ("roles missing group", "METHOD=GETGROUPROLES&RequestingAgentID=" + Nobody + "&GroupID=" + Nobody),
        ("roles no group", "METHOD=GETGROUPROLES&RequestingAgentID=" + Nobody),
        ("role members member", "METHOD=GETROLEMEMBERS&RequestingAgentID=" + Member + "&GroupID=" + East),
        ("role members outsider", "METHOD=GETROLEMEMBERS&RequestingAgentID=" + Stranger + "&GroupID=" + East),
        ("role members empty group", "METHOD=GETROLEMEMBERS&RequestingAgentID=" + Nobody + "&GroupID=" + Bare),
        ("role members missing group", "METHOD=GETROLEMEMBERS&RequestingAgentID=" + Nobody + "&GroupID=" + Nobody),
        // GETAGENTROLES (676-708).
        ("agent roles", "METHOD=GETAGENTROLES&RequestingAgentID=" + Nobody + "&GroupID=" + East + "&AgentID=" + Member),
        ("agent roles owner", "METHOD=GETAGENTROLES&RequestingAgentID=" + Nobody + "&GroupID=" + East + "&AgentID=" + Owner),
        ("agent roles none", "METHOD=GETAGENTROLES&RequestingAgentID=" + Nobody + "&GroupID=" + East + "&AgentID=" + Stranger),
        ("agent roles no agent", "METHOD=GETAGENTROLES&RequestingAgentID=" + Nobody + "&GroupID=" + East),
        ("agent roles bad group", "METHOD=GETAGENTROLES&RequestingAgentID=" + Nobody + "&GroupID=nope&AgentID=" + Member),
        // GETNOTICES (861-900).
        ("notices one", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&NoticeID=" + NoticeOne),
        ("notices one with attachment", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&NoticeID=" + NoticeTwo),
        ("notices one missing", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&NoticeID=" + Nobody),
        ("notices group", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&GroupID=" + East),
        ("notices group empty", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&GroupID=" + Bare),
        ("notices id wins over group", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&NoticeID=" + NoticeOne + "&GroupID=" + East),
        ("notices neither", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody),
        ("notices no requester", "METHOD=GETNOTICES&GroupID=" + East),
        ("notices bad id", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&NoticeID=nope"),
        // FINDGROUPS (902-926), including the pin's missing else at 907.
        ("find groups by name", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query=East"),
        ("find groups case", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query=east"),
        ("find groups wildcard text", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query=100%25"),
        ("find groups underscore", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query=_off"),
        ("find groups quote", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query=%27%20OR%20%271%27%3D%271"),
        ("find groups no hits", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query=NoSuchGroup"),
        ("find groups empty query", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query="),
        ("find groups no query", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody),
        ("find groups no requester", "METHOD=FINDGROUPS&Query=East"),
        ("find groups neither", "METHOD=FINDGROUPS"),
        ("find groups query a list", "METHOD=FINDGROUPS&RequestingAgentID=" + Nobody + "&Query[]=East"),
        // The `UUID(string)` constructor's acceptance, which `UUID.TryParse`
        // does not have. The pin builds every request id with `new UUID`
        // (GroupsServiceRobustConnector.cs 309, 400, 454, 541, 588, 621, 684,
        // 870 and 880), and the constructor reads a leading id out of a longer
        // text and ignores the rest, so each of these answers the record where
        // a strict parse answers the failure document. The last one is the
        // control: a leading tab is not U+0020, the constructor throws, and the
        // pin answers the failure document, so the rule these steps pin is not
        // "accept any text that contains an id".
        ("getgroup id trailing char", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + East + "x"),
        ("getgroup id trailing newline", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + East + "%0A"),
        ("getgroup id trailing crlf", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + East + "%0D%0A"),
        ("getgroup id uui form", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=" + East + ";http://grid.example/;East"),
        ("getgroup id leading space", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=%20" + East),
        ("getgroup id compact with tail", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=0000000000004000800000000000000ax"),
        ("getgroup id leading tab refused", "METHOD=GETGROUP&RequestingAgentID=" + Nobody + "&GroupID=%09" + East),
        ("notices id trailing char", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&NoticeID=" + NoticeOne + "x"),
        ("members id uui form", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Member + "&GroupID=" + East + ";http://grid.example/;East"),
        ("bans id trailing newline", "METHOD=GETBANS&RequestingAgentID=" + Owner + "&GroupID=" + East + "%0A"),
    ];

    // ------------------------------------------------------- the write cases

    // The write cases' own agents, roles, invitations and notices. None is a
    // seed row, and none collides with one: the agents run …00c1 to …00ca, the
    // roles …00d1 to …00d9, the invitations …00e1 to …00e9, the notices …00f1
    // to …00f5, and the second insignia …00b3 beside the seed's …00b2.
    const string Newbie = "00000000-0000-4000-8000-0000000000c1";
    internal const string Other = "00000000-0000-4000-8000-0000000000c2";
    const string Officer = "00000000-0000-4000-8000-0000000000c3";
    const string CaseAgent = "00000000-0000-4000-8000-0000000000c4";
    const string CaseAgentUpper = "00000000-0000-4000-8000-0000000000C4";
    const string SpaceAgent = "00000000-0000-4000-8000-0000000000c5";
    const string BanInvitee = "00000000-0000-4000-8000-0000000000c6";
    const string UuiBanned = "00000000-0000-4000-8000-0000000000c7";
    const string NeverMember = "00000000-0000-4000-8000-0000000000c9";
    const string WestInvitee = "00000000-0000-4000-8000-0000000000c8";
    const string UuiInvitee = "00000000-0000-4000-8000-0000000000ca";
    /// <summary>The hypergrid spelling of the ban case's agent: the pin bans by
    /// UUID and the visitor joins by universal identifier, and
    /// `IsBanned` (1345-1353) tries the bare UUID when the text carries one.</summary>
    const string UuiBannedText = UuiBanned + ";http://grid.example/;C7";
    const string UuiInviteText = UuiInvitee + ";http://grid.example/;CA";
    const string PowerActor = "00000000-0000-4000-8000-0000000000cc";
    const string PowersInvitee = "00000000-0000-4000-8000-0000000000cd";
    const string PowersAddTarget = "00000000-0000-4000-8000-0000000000ce";
    const string SpareRole = "00000000-0000-4000-8000-0000000000d3";
    // Invite, CreateRole, DeleteRole, AssignMember, RemoveMember,
    // ChangeActions, ChangeIdentity and SendNotices, and nothing else.
    const string PowersRolePowers = "4398046514994";
    const string PowersRole = "00000000-0000-4000-8000-0000000000d5";
    const string RetryInvitee = "00000000-0000-4000-8000-0000000000cb";
    const string RetryInviteeText = RetryInvitee + ";http://grid.example/;CB";
    internal const string Ejectors = "00000000-0000-4000-8000-0000000000d1";
    /// <summary>`GroupPowers.RoleProperties` (bit 6) and
    /// `AssignMemberLimited` (bit 7): the role the Officer holds, so a PUTROLE
    /// UPDATE by the Officer changes the name and keeps the powers.</summary>
    const string Mentor = "00000000-0000-4000-8000-0000000000d4";
    const string NopeRole = "00000000-0000-4000-8000-0000000000d2";
    const string MissingRole = "00000000-0000-4000-8000-0000000000d9";
    internal const string InviteOne = "00000000-0000-4000-8000-0000000000e1";
    const string InviteBanned = "00000000-0000-4000-8000-0000000000e3";
    const string InviteMember = "00000000-0000-4000-8000-0000000000e4";
    const string InviteDenied = "00000000-0000-4000-8000-0000000000e5";
    const string InviteTwo = "00000000-0000-4000-8000-0000000000e6";
    const string InviteWest = "00000000-0000-4000-8000-0000000000e7";
    const string InviteWithdrawn = "00000000-0000-4000-8000-0000000000e8";
    const string InviteMissing = "00000000-0000-4000-8000-0000000000e9";
    const string InvitePowers = "00000000-0000-4000-8000-0000000000ec";
    const string InviteUui = "00000000-0000-4000-8000-0000000000ea";
    const string InviteRetry = "00000000-0000-4000-8000-0000000000eb";
    const string NoticePlain = "00000000-0000-4000-8000-0000000000f1";
    const string NoticeAttach = "00000000-0000-4000-8000-0000000000f2";
    const string NoticeDenied = "00000000-0000-4000-8000-0000000000f3";
    const string NoticePowers = "00000000-0000-4000-8000-0000000000f6";
    const string NoticeBadType = "00000000-0000-4000-8000-0000000000f4";
    const string NoticeDefaults = "00000000-0000-4000-8000-0000000000f5";
    const string InsigniaTwo = "00000000-0000-4000-8000-0000000000b3";
    /// <summary>The new group's id, as a recorded body names it: the run
    /// substitutes its own discovered id when it sends, so the fixture holds
    /// this text and neither run's random value.</summary>
    const string NewGroup = "<group>";

    /// <summary>
    /// The writes (Q33e, P1.10e): every method the connector answers for a
    /// change, in the order the state they leave is built on. The steps run in
    /// one session over one store, so a later step reads what an earlier one
    /// wrote, and every write step records the eight-table dump behind it.
    /// </summary>
    static (string, string, bool)[] WriteCases() =>
    [
        // PUTGROUP (GroupsServiceRobustConnector.cs 253-295). `GroupRecord`
        // parses before the two key tests, so the bad-record steps answer the
        // failure document and not "Bad network data".
        ("putgroup add", "METHOD=PUTGROUP&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupName=New%20Group&Charter=The%20new%20charter&ShownInList=True&InsigniaID=" + Insignia
            + "&MembershipFee=250&OpenEnrollment=True&AllowPublish=False&MaturePublish=False&FounderID=" + Owner, true),
        ("putgroup add duplicate name", "METHOD=PUTGROUP&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupName=New%20Group&Charter=The%20new%20charter&ShownInList=True&InsigniaID=" + Insignia
            + "&MembershipFee=250&OpenEnrollment=True&AllowPublish=False&MaturePublish=False&FounderID=" + Owner, true),
        ("putgroup add bad fee", "METHOD=PUTGROUP&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupName=Bad%20Fee&MembershipFee=abc", true),
        ("putgroup add bad bool", "METHOD=PUTGROUP&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupName=Bad%20Bool&OpenEnrollment=1", true),
        ("putgroup bad record no requester", "METHOD=PUTGROUP&OP=ADD&GroupName=Bad%20Record&MembershipFee=abc", true),
        ("putgroup no requester", "METHOD=PUTGROUP&OP=ADD&GroupName=No%20Requester&MembershipFee=0", true),
        ("putgroup no op", "METHOD=PUTGROUP&RequestingAgentID=" + Owner + "&GroupName=No%20Op&MembershipFee=0", true),
        ("putgroup op unknown with id", "METHOD=PUTGROUP&OP=FETCH&RequestingAgentID=" + Owner + "&GroupID=" + East, true),
        ("putgroup op unknown no id", "METHOD=PUTGROUP&OP=FETCH&RequestingAgentID=" + Owner, true),
        ("putgroup update missing group", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Owner + "&GroupID=" + Nobody, true),
        ("putgroup update no groupid", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Owner + "&Charter=x", true),
        // The non-member with no powers: both halves of `MayChangeGroup` false,
        // the call returns before the write and the record answers unchanged.
        ("putgroup update no perms", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Other
            + "&GroupID=" + East + "&Charter=hacked&MembershipFee=1&OpenEnrollment=False", true),
        // ADDAGENTTOGROUP (330-365): East is still open here, so the self-join
        // goes through and the closed group refuses.
        ("addagent self open", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Stranger
            + "&AgentID=" + Stranger + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("addagent self closed", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Stranger
            + "&AgentID=" + Stranger + "&GroupID=" + West + "&RoleID=" + Everyone, true),
        ("addagent role no perms", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Member
            + "&AgentID=" + Other + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("addagent owner adds newbie with role and token", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Newbie + "&GroupID=" + East + "&RoleID=" + Land
            + "&AccessToken=00000000-0000-4000-8000-0000000000bb", true),
        ("addagent banned", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Banned + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("addagent no such group", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Other + "&GroupID=" + Nobody + "&RoleID=" + Everyone, true),
        ("addagent no such role", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Other + "&GroupID=" + East + "&RoleID=" + MissingRole, true),
        // The existing member: `_AddAgentToGroup` returns before any row, so
        // the answer is the membership record and the dump is the last one's.
        ("addagent existing member unchanged", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Member + "&GroupID=" + East + "&RoleID=" + Bans, true),
        // PUTGROUP UPDATE (253-295 over GroupsService.cs 216-248): the owner
        // changes both halves; then the Everyone-only member changes the
        // enrollment half and the identity half is kept.
        ("putgroup update identity and enrollment", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&Charter=East%20charter%20v2&ShownInList=False&InsigniaID=" + InsigniaTwo
            + "&MembershipFee=750&OpenEnrollment=False&AllowPublish=True&MaturePublish=True", true),
        ("putgroup update enrollment only", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + PlainMember
            + "&GroupID=" + East + "&Charter=hacked&ShownInList=True&InsigniaID=" + InsigniaTwo
            + "&MembershipFee=999&OpenEnrollment=True&AllowPublish=False&MaturePublish=False", true),
        // The record's field defaults (GroupData.cs 37-38, 43; the parse
        // overwrites a flag only when the key is present, GroupsExtendedData.cs
        // 140, 167, 173): an ADD and an UPDATE that carry no flag key store
        // the C# defaults — the three flags 1, ShowInList 0 — and the record
        // read back on the success path answers them. The second group the ADD
        // draws is discovered as `<group2>` and friends.
        ("putgroup add defaults", "METHOD=PUTGROUP&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupName=Defaults%20Group&Charter=No%20flag%20keys&InsigniaID=" + Insignia
            + "&MembershipFee=0&FounderID=" + Owner, true),
        ("putgroup update defaults", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&Charter=East%20charter%20v3&InsigniaID=" + Insignia
            + "&MembershipFee=500", true),
        // The record's four ids are UUID.Parse (GroupsExtendedData.cs 148, 156,
        // 164 and 176), and the pin's own assembly answers Parse with the
        // constructor's acceptance — a leading id with any tail constructs, the
        // tail ignored, probed over thirty-eight spellings beside TryParse on
        // UtopiaSkye.OpenMetaverse.Types 1.2.9 (docs/found/Q33e.md) — so this
        // step applies: East takes the new charter, the tailed InsigniaID
        // stores its parsed head, and the missing keys store the record's
        // defaults. Every tailed id exercises one of the four parse sites, so
        // a group_request that refused tails at any one of them would answer
        // the failure document and write nothing instead.
        ("putgroup update ids with tails accepted", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "x&FounderID=" + Owner + "x&InsigniaID=" + InsigniaTwo + "x"
            + "&OwnerRoleID=" + Owners + "x&Charter=tails%20accepted", true),
        // REMOVEAGENTFROMGROUP (367-387): the self leave, the owner's eject of
        // a member in no role but Everyone's peer, and the refusal the
        // power-less ejector earns.
        ("removeagent self", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Stranger
            + "&AgentID=" + Stranger + "&GroupID=" + East, true),
        ("removeagent owner ejects offline", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Offline + "&GroupID=" + East, true),
        ("removeagent needs eject power", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Member
            + "&AgentID=" + PlainMember + "&GroupID=" + East, true),
        // PUTROLE (481-513): the create, the exists refusal, the no-permission
        // refusal and the `UInt64.Parse` throw.
        ("putrole add ejectors", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Ejectors + "&Name=Ejectors&Description=may%20eject&Title=Ejector&Powers=4", true),
        ("putrole add exists", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Ejectors + "&Name=Ejectors&Description=may%20eject&Title=Ejector&Powers=4", true),
        ("putrole add no perms", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + BanHolder
            + "&GroupID=" + East + "&RoleID=" + NopeRole + "&Name=Nope&Description=n&Title=n&Powers=0", true),
        ("putrole add bad powers", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + NopeRole + "&Name=Bad&Description=n&Title=n&Powers=abc", true),
        // The mentor carries RoleProperties and AssignMemberLimited, so the
        // holder can rename it and assign it to a role they hold.
        ("putrole add mentor", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Mentor + "&Name=Mentor&Description=assigns%20the%20limited%20role&Title=Mentor&Powers=192", true),
        // AGENTROLE (646-674) over GroupsService.cs 632-698. The officer joins
        // by self (East is open again), then the owner assigns the roles the
        // cases below turn on.
        ("addagent officer self join", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + Officer
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("agentrole add by owner", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("agentrole add ejectors", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Ejectors, true),
        ("agentrole add nonmember", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&AgentID=" + Stranger + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("agentrole add missing role", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + MissingRole, true),
        ("agentrole add no assign", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + BanHolder
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("agentrole owner adds officer to mentor", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Mentor, true),
        // The limited holder assigns the role they hold, the allow half of
        // `CanAssign`'s AssignMemberLimited arm, and is refused a role they do
        // not hold, its `Holds(roleID)` half: the Officer's powers carry
        // AssignMemberLimited (128) and no AssignMember (256), and beside
        // Everyone it holds Land, Ejectors and Mentor but not Public. The
        // permission gate (GroupsService.cs 638) answers before the
        // membership gate (645), and the target is the member Newbie, who
        // does not yet hold Public: a port that dropped the `Holds` half
        // would pass both gates, store the row and answer true, where this
        // case records the pin's refusal over the unchanged dump.
        ("agentrole limited assigns held role", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Officer
            + "&AgentID=" + Newbie + "&GroupID=" + East + "&RoleID=" + Mentor, true),
        ("agentrole limited refuses role it does not hold", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Officer
            + "&AgentID=" + Newbie + "&GroupID=" + East + "&RoleID=" + Public, true),
        ("agentrole delete self no power", "METHOD=AGENTROLE&OP=DELETE&RequestingAgentID=" + Officer
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("agentrole delete everyone refused", "METHOD=AGENTROLE&OP=DELETE&RequestingAgentID=" + Officer
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        // `CanEject`'s three arms from the officer's side: a member in no role
        // but Everyone goes, a role holder does not, an owner never.
        ("removeagent officer ejects plain member", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Officer
            + "&AgentID=" + PlainMember + "&GroupID=" + East, true),
        ("removeagent officer ejects role holder", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Officer
            + "&AgentID=" + BanHolder + "&GroupID=" + East, true),
        ("removeagent officer cannot eject owner", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Officer
            + "&AgentID=" + Owner + "&GroupID=" + East, true),
        ("removeagent owner ejects never member", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + NeverMember + "&GroupID=" + East, true),
        // PUTROLE UPDATE (481-513 over GroupsService.cs 400-432): the partial
        // permissions of the mentor holder, the owners role's kept name and
        // powers, and the Everyone role's kept name.
        ("putrole update partial perms", "METHOD=PUTROLE&OP=UPDATE&RequestingAgentID=" + Officer
            + "&GroupID=" + East + "&RoleID=" + Mentor + "&Name=Mentors&Description=mentor%20desc&Title=Mentor%20title&Powers=999", true),
        ("putrole update owners role", "METHOD=PUTROLE&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Owners + "&Name=NotOwners&Description=x&Title=x&Powers=999", true),
        ("putrole update everyone role", "METHOD=PUTROLE&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Everyone + "&Name=NotEveryone&Description=everyone%20desc&Title=everyone%20title&Powers=16", true),
        ("putrole update missing role", "METHOD=PUTROLE&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + MissingRole + "&Name=x&Description=x&Title=x&Powers=0", true),
        ("putrole op unknown", "METHOD=PUTROLE&OP=FETCH&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Ejectors + "&Name=x&Description=x&Title=x&Powers=0", true),
        // REMOVEROLE (515-531 over GroupsService.cs 434-464): the two refused
        // roles, the delete that leaves the role memberships behind, the
        // refusal the handler still answers "true" for, and the throw.
        ("removerole everyone refused", "METHOD=REMOVEROLE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("removerole owners refused", "METHOD=REMOVEROLE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Owners, true),
        ("removerole delete orphans memberships", "METHOD=REMOVEROLE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + Mentor, true),
        ("removerole no perms still true", "METHOD=REMOVEROLE&RequestingAgentID=" + BanHolder
            + "&GroupID=" + East + "&RoleID=" + Ejectors, true),
        ("removerole missing group", "METHOD=REMOVEROLE&RequestingAgentID=" + Owner
            + "&GroupID=" + Nobody + "&RoleID=" + Ejectors, true),
        ("removerole bad id", "METHOD=REMOVEROLE&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=nope", true),
        // SETACTIVE (710-751 over GroupsService.cs 726-745 and 700-720): the
        // group by another, the group by self, the zero group, the group the
        // agent is not in, and the role arms. The last two answer the document
        // with no RESULT key at all.
        ("setactive group by other", "METHOD=SETACTIVE&OP=GROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + Member + "&GroupID=" + West, true),
        ("setactive group self", "METHOD=SETACTIVE&OP=GROUP&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + West, true),
        ("setactive group none", "METHOD=SETACTIVE&OP=GROUP&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + Everyone, true),
        ("setactive group not member", "METHOD=SETACTIVE&OP=GROUP&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + Bare, true),
        ("setactive role held", "METHOD=SETACTIVE&OP=ROLE&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East + "&RoleID=" + Public, true),
        ("setactive role not held", "METHOD=SETACTIVE&OP=ROLE&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East + "&RoleID=" + Bans, true),
        ("setactive role zero", "METHOD=SETACTIVE&OP=ROLE&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("setactive role by other", "METHOD=SETACTIVE&OP=ROLE&RequestingAgentID=" + Owner
            + "&AgentID=" + Member + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("setactive role no key", "METHOD=SETACTIVE&OP=ROLE&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East, true),
        ("setactive op unknown", "METHOD=SETACTIVE&OP=FETCH&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East, true),
        ("setactive no keys", "METHOD=SETACTIVE&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East, true),
        // The officer selects the role the last AGENTROLE DELETE below removes
        // from under them, so the re-select has something to re-select.
        ("setactive officer role", "METHOD=SETACTIVE&OP=ROLE&RequestingAgentID=" + Officer
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Land, true),
        // UPDATEMEMBERSHIP (753-771 over GroupsService.cs 722-741): the member's
        // own choice, the refusal the void call still answers "true" for, and
        // the `bool.Parse` throw.
        ("updatemembership self", "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East + "&AcceptNotices=False&ListInProfile=True", true),
        ("updatemembership other refused", "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + Owner
            + "&AgentID=" + Member + "&GroupID=" + East + "&AcceptNotices=True&ListInProfile=False", true),
        ("updatemembership nonmember", "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + Owner
            + "&AgentID=" + Stranger + "&GroupID=" + East + "&AcceptNotices=True&ListInProfile=False", true),
        ("updatemembership bad bool", "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East + "&AcceptNotices=1&ListInProfile=True", true),
        ("updatemembership missing keys", "METHOD=UPDATEMEMBERSHIP&RequestingAgentID=" + Member
            + "&AgentID=" + Member + "&GroupID=" + East + "&AcceptNotices=True", true),
        // INVITE (773-820 over GroupsService.cs 558-629): the add, the three
        // refusals, the replace, the closed group's invitation the joiner
        // answers, the get, the delete arms and the op arms.
        ("invite add by owner", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteOne + "&GroupID=" + East + "&RoleID=" + Land + "&AgentID=" + Other, true),
        ("invite add banned", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteBanned + "&GroupID=" + East + "&RoleID=" + Land + "&AgentID=" + Banned, true),
        ("invite add existing member", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteMember + "&GroupID=" + East + "&RoleID=" + Land + "&AgentID=" + Member, true),
        ("invite add no perms", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + BanHolder
            + "&InviteID=" + InviteDenied + "&GroupID=" + East + "&RoleID=" + Land + "&AgentID=" + Other, true),
        ("invite add replaces pending", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteTwo + "&GroupID=" + East + "&RoleID=" + Public + "&AgentID=" + Other, true),
        ("invite west add", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteWest + "&GroupID=" + West + "&RoleID=" + Everyone + "&AgentID=" + WestInvitee, true),
        ("invite west join closed group", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + WestInvitee
            + "&AgentID=" + WestInvitee + "&GroupID=" + West + "&RoleID=" + Everyone, true),
        ("invite get", "METHOD=INVITE&OP=GET&RequestingAgentID=" + Owner + "&InviteID=" + InviteTwo, true),
        ("invite get missing", "METHOD=INVITE&OP=GET&RequestingAgentID=" + Owner + "&InviteID=" + InviteMissing, true),
        ("invite delete by other refused", "METHOD=INVITE&OP=DELETE&RequestingAgentID=" + Stranger
            + "&InviteID=" + InviteTwo, true),
        ("invite delete by invitee", "METHOD=INVITE&OP=DELETE&RequestingAgentID=" + Other
            + "&InviteID=" + InviteTwo, true),
        ("invite no inviteid", "METHOD=INVITE&OP=GET&RequestingAgentID=" + Owner, true),
        ("invite no op", "METHOD=INVITE&RequestingAgentID=" + Owner + "&InviteID=" + InviteWest, true),
        ("invite bad op", "METHOD=INVITE&OP=NOPE&RequestingAgentID=" + Owner + "&InviteID=" + InviteWest, true),
        ("invite add without keys", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner + "&InviteID=" + InviteWest, true),
        // The hypergrid invitee: stored by the universal identifier, joins by
        // it, is ejected by the bare UUID `MemberPrincipal` resolves, and
        // withdraws the invite by the bare UUID.
        ("invite uui add", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteUui + "&GroupID=" + East + "&RoleID=" + Land + "&AgentID=" + UuiInviteText, true),
        ("invite uui join", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + UuiInviteText
            + "&AgentID=" + UuiInviteText + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("removeagent uui by bare id", "METHOD=REMOVEAGENTFROMGROUP&RequestingAgentID=" + Owner
            + "&AgentID=" + UuiInvitee + "&GroupID=" + East, true),
        // The withdrawal's other identity (`RemoveAgentToGroupInvite`, 607-620):
        // the invite stands under the universal identifier and the withdrawer
        // names the bare UUID, so only `SameInvitee`'s second disjunct (623-629)
        // lets it through. The connector answers "true" for every OP=DELETE
        // (797-800), so the dump is the observation: the invites row is gone
        // under the port and stands under one that dropped the comparison —
        // UuiInvitee holds Land and Everyone, no Invite power to fall back on.
        ("invite uui delete by bare id", "METHOD=INVITE&OP=DELETE&RequestingAgentID=" + UuiInvitee
            + "&InviteID=" + InviteUui, true),
        // The closed group's hypergrid invitee: the invite is stored by the
        // bare UUID and the join arrives by the universal identifier, so only
        // `FindInvitation`'s retry (GroupsService.cs 1234-1236) finds it.
        // Without the retry the join answers "This group is not open to
        // enrollment" and leaves no rows; with it the invitee joins West.
        ("invite uui retry west add", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteRetry + "&GroupID=" + West + "&RoleID=" + Everyone + "&AgentID=" + RetryInvitee, true),
        ("invite uui retry west join", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + RetryInviteeText
            + "&AgentID=" + RetryInviteeText + "&GroupID=" + West + "&RoleID=" + Everyone, true),
        // BAN (561-578 over GroupsService.cs 1284-1339): the self and owner
        // skips, the already-banned skip, the case fold, the trim, the two
        // refusals, the invite withdrawal, the UUI ban and the UUI join the
        // ban catches, and the unban arms.
        ("ban self", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East + "&AgentIDs=" + Owner, true),
        ("ban owner target", "METHOD=BAN&OP=ADD&RequestingAgentID=" + BanHolder + "&GroupID=" + East + "&AgentIDs=" + Owner, true),
        ("ban already banned", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East + "&AgentIDs=" + Banned, true),
        ("ban case distinct", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&AgentIDs=" + CaseAgent + "," + CaseAgentUpper, true),
        ("ban whitespace entries", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&AgentIDs=,%20" + SpaceAgent + "%20,", true),
        ("ban no perms", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Member + "&GroupID=" + East + "&AgentIDs=" + BanInvitee, true),
        ("ban missing group", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + Nobody + "&AgentIDs=" + BanInvitee, true),
        ("invite for ban withdraw target", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + Owner
            + "&InviteID=" + InviteWithdrawn + "&GroupID=" + East + "&RoleID=" + Land + "&AgentID=" + BanInvitee, true),
        ("ban withdraws invite", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East + "&AgentIDs=" + BanInvitee, true),
        ("ban uui bare", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East + "&AgentIDs=" + UuiBanned, true),
        ("ban uui join refused", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + UuiBannedText
            + "&AgentID=" + UuiBannedText + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("ban op unknown unbans", "METHOD=BAN&OP=REMOVE&RequestingAgentID=" + Owner + "&GroupID=" + East + "&AgentIDs=" + Banned, true),
        ("ban unban no perms", "METHOD=BAN&OP=REMOVE&RequestingAgentID=" + Member + "&GroupID=" + East + "&AgentIDs=" + BannedToo, true),
        ("ban no agentids", "METHOD=BAN&OP=ADD&RequestingAgentID=" + Owner + "&GroupID=" + East, true),
        // ADDNOTICE (822-859 over GroupsService.cs 1140-1161): the plain notice
        // with an encoded newline in the message, the attachment, the three
        // refusals and the attachment defaults a true with no keys leaves.
        ("addnotice plain", "METHOD=ADDNOTICE&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&NoticeID=" + NoticePlain + "&FromName=Ann&Subject=New%20notice&Message=first%20line%0Asecond&HasAttachment=False", true),
        ("addnotice attachment", "METHOD=ADDNOTICE&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&NoticeID=" + NoticeAttach + "&FromName=Bob&Subject=With%20a%20file&Message=see%20attached&HasAttachment=True"
            + "&AttachmentType=3&AttachmentName=notes.txt&AttachmentItemID=" + Insignia + "&AttachmentOwnerID=" + Member, true),
        ("addnotice no perms", "METHOD=ADDNOTICE&RequestingAgentID=" + Member + "&GroupID=" + East
            + "&NoticeID=" + NoticeDenied + "&FromName=Eve&Subject=x&Message=x&HasAttachment=False", true),
        ("addnotice bad attachment type", "METHOD=ADDNOTICE&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&NoticeID=" + NoticeBadType + "&FromName=Eve&Subject=x&Message=x&HasAttachment=True&AttachmentType=999", true),
        ("addnotice numeric has attachment", "METHOD=ADDNOTICE&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&NoticeID=" + NoticeDenied + "&FromName=Eve&Subject=x&Message=x&HasAttachment=1", true),
        ("addnotice missing keys", "METHOD=ADDNOTICE&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&NoticeID=" + NoticeDenied + "&FromName=Eve&Subject=x&HasAttachment=False", true),
        ("addnotice attachment defaults", "METHOD=ADDNOTICE&RequestingAgentID=" + Owner + "&GroupID=" + East
            + "&NoticeID=" + NoticeDefaults + "&FromName=Dee&Subject=Defaults&Message=none&HasAttachment=True", true),
        // The reads that check what the writes left: the notice and ban lists
        // carry the run's stamps as `<stamp>` and the seed's as themselves, and
        // the new group's record and members name it as `<group>`.
        //
        // The new group's roles are not read back here, and `docs/found/Q33e.md`
        // records why: the pin's `RetrieveRoles` (`SQLiteGroupsData.cs` 111)
        // carries no `ORDER BY`, so the order of a created group's three role
        // blocks in the reply is the order its store answers two random role
        // ids in — one run in ten answered the officers and owners blocks the
        // other way, measured over ten generate runs. The fixture cannot hold
        // a reply order the pin does not hold, so the three powers constants of
        // a created group are pinned by the sorted dump behind `putgroup add`
        // (the stored `Powers` column of each role), by the `roles` step of
        // Q33d (the wire rendering of a stored mask), and by the Rust replay's
        // order-independent assertion on a group it creates itself.
        ("readback notices group", "METHOD=GETNOTICES&RequestingAgentID=" + Nobody + "&GroupID=" + East, false),
        ("readback bans", "METHOD=GETBANS&RequestingAgentID=" + Owner + "&GroupID=" + East, false),
        ("readback new group record", "METHOD=GETGROUP&RequestingAgentID=" + Owner + "&GroupID=" + NewGroup, false),
        ("readback new group members", "METHOD=GETGROUPMEMBERS&RequestingAgentID=" + Owner + "&GroupID=" + NewGroup, false),
        ("putgroup update new group", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + Owner
            + "&GroupID=" + NewGroup + "&Charter=Updated%20charter&ShownInList=True&InsigniaID=" + Insignia
            + "&MembershipFee=100&OpenEnrollment=True&AllowPublish=False&MaturePublish=False", true),
        // The eight bits the write paths' permission tests name that no earlier
        // case turns on for a non-owner: Invite, CreateRole, DeleteRole,
        // AssignMember, RemoveMember, ChangeActions, ChangeIdentity and
        // SendNotices. One actor holds one role whose Powers carry exactly
        // those bits, and one success answers each of them, so a one-bit
        // mutation of any takes the power away and turns its step's answer or
        // a stored row red. The one mutation this cannot see is a swap of two
        // of the eight bits, as the mentor's 192 cannot see its own swap.
        ("powers actor self join", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + PowerActor
            + "&AgentID=" + PowerActor + "&GroupID=" + East + "&RoleID=" + Everyone, true),
        ("powers actor role", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&GroupID=" + East + "&RoleID=" + PowersRole + "&Name=Powers&Description=every%20bit%20the%20writes%20name&Title=Powers&Powers="
            + PowersRolePowers, true),
        ("powers actor joins role", "METHOD=AGENTROLE&OP=ADD&RequestingAgentID=" + Owner
            + "&AgentID=" + PowerActor + "&GroupID=" + East + "&RoleID=" + PowersRole, true),
        ("invite by powers actor", "METHOD=INVITE&OP=ADD&RequestingAgentID=" + PowerActor
            + "&InviteID=" + InvitePowers + "&GroupID=" + East + "&RoleID=" + Everyone
            + "&AgentID=" + PowersInvitee, true),
        // The withdrawal's permission arm (`RemoveAgentToGroupInvite`, 607-620):
        // the withdrawer is not the invitee, so `SameInvitee` (623-629) fails
        // both disjuncts and only the `Has(GroupPowers.Invite)` half (614) lets
        // it through — the Invite bit the add above exercised, and
        // `invite delete by other refused` pins the conjunct's false side. The
        // connector answers "true" for every OP=DELETE (797-800), so
        // the dump is the observation: the row is gone under the port and
        // stands under one that dropped the arm.
        ("invite delete by powers actor", "METHOD=INVITE&OP=DELETE&RequestingAgentID=" + PowerActor
            + "&InviteID=" + InvitePowers, true),
        ("putrole add by powers actor", "METHOD=PUTROLE&OP=ADD&RequestingAgentID=" + PowerActor
            + "&GroupID=" + East + "&RoleID=" + SpareRole + "&Name=Spare&Description=x&Title=x&Powers=0", true),
        // The actor holds ChangeActions and not RoleProperties, so the name,
        // description and title come back the stored ones and only the powers
        // move — the stored row says which half each was.
        ("putrole update powers by powers actor", "METHOD=PUTROLE&OP=UPDATE&RequestingAgentID=" + PowerActor
            + "&GroupID=" + East + "&RoleID=" + SpareRole + "&Name=NotSpare&Description=x&Title=x&Powers=4096", true),
        ("removerole by powers actor", "METHOD=REMOVEROLE&RequestingAgentID=" + PowerActor
            + "&GroupID=" + East + "&RoleID=" + SpareRole, true),
        ("addagent by powers actor", "METHOD=ADDAGENTTOGROUP&RequestingAgentID=" + PowerActor
            + "&AgentID=" + PowersAddTarget + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("addnotice by powers actor", "METHOD=ADDNOTICE&RequestingAgentID=" + PowerActor + "&GroupID=" + East
            + "&NoticeID=" + NoticePowers + "&FromName=Pa&Subject=s&Message=m&HasAttachment=False", true),
        // The actor holds ChangeIdentity and not ChangeOptions, so the identity
        // half moves and the enrollment half the two earlier updates left stays.
        ("putgroup update identity by powers actor", "METHOD=PUTGROUP&OP=UPDATE&RequestingAgentID=" + PowerActor
            + "&GroupID=" + East + "&Charter=identity%20only&ShownInList=True&InsigniaID=" + Insignia
            + "&MembershipFee=1&OpenEnrollment=False&AllowPublish=True&MaturePublish=False", true),
        ("agentrole remove by powers actor", "METHOD=AGENTROLE&OP=DELETE&RequestingAgentID=" + PowerActor
            + "&AgentID=" + PowersAddTarget + "&GroupID=" + East + "&RoleID=" + Land, true),
        // The last two: the owner's delete of the officer's selected role
        // re-selects the first role they still hold — the orphan of the deleted
        // mentor included, because `DeleteRole` does not cascade — and the
        // owner's own leave of the owners role, which no case may run after
        // because the owner answers no permission from then on.
        ("agentrole delete reselects", "METHOD=AGENTROLE&OP=DELETE&RequestingAgentID=" + Owner
            + "&AgentID=" + Officer + "&GroupID=" + East + "&RoleID=" + Land, true),
        ("agentrole owner leaves owners role", "METHOD=AGENTROLE&OP=DELETE&RequestingAgentID=" + Owner
            + "&AgentID=" + Owner + "&GroupID=" + East + "&RoleID=" + Owners, true),
    ];

    // ------------------------------------------------ the dump and its shapes

    /// <summary>
    /// What a run carries that the fixture cannot: the window its stamps are
    /// judged against, and the ids its created groups drew, each as the
    /// placeholder it is recorded under.
    /// </summary>
    sealed class RunState
    {
        public DateTime StartUtc;
        public List<(string Placeholder, string Id)> Randoms = new();
        public int GroupsCreated;
    }

    /// <summary>
    /// The eight `os_groups_Store` tables in dump order, each as one query
    /// whose columns are cast to text: an integer column answers its decimal
    /// text and a text column itself, so the two sides read the same strings
    /// out of the same engine and no per-type conversion rule lives in either.
    /// The column lists are the migration's, in the migration's order; a schema
    /// change fails the run on the query itself rather than quietly dumping
    /// fewer columns.
    /// </summary>
    static readonly (string Table, string Sql)[] DumpQueries =
    [
        ("os_groups_bans",
            "select cast(GroupID as text), cast(PrincipalID as text), cast(BanTime as text) from os_groups_bans"),
        ("os_groups_groups",
            "select cast(GroupID as text), cast(Location as text), cast(Name as text), cast(Charter as text), "
            + "cast(InsigniaID as text), cast(FounderID as text), cast(MembershipFee as text), "
            + "cast(OpenEnrollment as text), cast(ShowInList as text), cast(AllowPublish as text), "
            + "cast(MaturePublish as text), cast(OwnerRoleID as text) from os_groups_groups"),
        ("os_groups_invites",
            "select cast(InviteID as text), cast(GroupID as text), cast(RoleID as text), cast(PrincipalID as text), "
            + "cast(TMStamp as text) from os_groups_invites"),
        ("os_groups_membership",
            "select cast(GroupID as text), cast(PrincipalID as text), cast(SelectedRoleID as text), "
            + "cast(Contribution as text), cast(ListInProfile as text), cast(AcceptNotices as text), "
            + "cast(AccessToken as text) from os_groups_membership"),
        ("os_groups_notices",
            "select cast(GroupID as text), cast(NoticeID as text), cast(TMStamp as text), cast(FromName as text), "
            + "cast(Subject as text), cast(Message as text), cast(HasAttachment as text), cast(AttachmentType as text), "
            + "cast(AttachmentName as text), cast(AttachmentItemID as text), cast(AttachmentOwnerID as text) "
            + "from os_groups_notices"),
        ("os_groups_principals",
            "select cast(PrincipalID as text), cast(ActiveGroupID as text) from os_groups_principals"),
        ("os_groups_roles",
            "select cast(GroupID as text), cast(RoleID as text), cast(Name as text), cast(Description as text), "
            + "cast(Title as text), cast(Powers as text) from os_groups_roles"),
        ("os_groups_rolemembership",
            "select cast(GroupID as text), cast(RoleID as text), cast(PrincipalID as text) from os_groups_rolemembership"),
    ];

    /// <summary>
    /// Every row of the eight tables after one step, the run's own ids and
    /// stamps replaced and the rows sorted after that replacement. The sort is
    /// what the random ids force: a created group's rows order by ids neither
    /// run can record, and once they are placeholders the tuple order is the
    /// same for both. The case texts stay inside the BMP, where ordinal UTF-16
    /// order and the Rust side's UTF-8 byte order agree.
    /// </summary>
    static JsonNode DumpTables(string ado, RunState state, DateTime nowUtc)
    {
        var dump = new JsonArray();
        using var connection = new System.Data.SQLite.SQLiteConnection(ado);
        connection.Open();
        foreach ((string table, string sql) in DumpQueries)
        {
            var rows = new List<string[]>();
            using (var command = connection.CreateCommand())
            {
                command.CommandText = sql;
                using var reader = command.ExecuteReader();
                int width = reader.FieldCount;
                while (reader.Read())
                {
                    var row = new string[width];
                    for (int i = 0; i < width; i++)
                    {
                        if (reader.IsDBNull(i))
                            throw new InvalidOperationException(table + " holds a null cell");
                        row[i] = reader.GetValue(i).ToString();
                    }
                    SubstituteRow(table, row, state, nowUtc);
                    rows.Add(row);
                }
            }
            rows.Sort(CompareRows);
            var tableNode = new JsonArray { JsonValue.Create(table) };
            var rowsNode = new JsonArray();
            foreach (string[] row in rows)
            {
                var rowNode = new JsonArray();
                foreach (string cell in row)
                    rowNode.Add(JsonValue.Create(cell));
                rowsNode.Add(rowNode);
            }
            tableNode.Add(rowsNode);
            dump.Add(tableNode);
        }
        return dump;
    }

    static void SubstituteRow(string table, string[] row, RunState state, DateTime nowUtc)
    {
        for (int i = 0; i < row.Length; i++)
        {
            string cell = row[i];
            foreach ((string placeholder, string id) in state.Randoms)
                cell = cell.Replace(id, placeholder);
            row[i] = cell;
        }
        SubstituteStampCell(table, row, state, nowUtc);
    }

    /// <summary>
    /// The volatile cells: the notices' and bans' stamp columns are integer
    /// seconds of the write, the invitations' `TMStamp` is the column's
    /// `CURRENT_TIMESTAMP` text. A cell inside the run window is the write's
    /// own clock and becomes `<stamp>`; a seed cell (1700000000 and the like)
    /// is outside every window and stays, so the recorded dump carries the
    /// seed's values and the run's stamps nowhere.
    /// </summary>
    static void SubstituteStampCell(string table, string[] row, RunState state, DateTime nowUtc)
    {
        int index = table switch
        {
            "os_groups_notices" => 2, // TMStamp
            "os_groups_bans" => 2,    // BanTime
            "os_groups_invites" => 4, // TMStamp
            _ => -1,
        };
        if (index < 0 || index >= row.Length)
            return;
        string value = row[index];
        if (table == "os_groups_invites")
        {
            // SQLite writes `CURRENT_TIMESTAMP` as "yyyy-MM-dd HH:mm:ss" UTC,
            // a fixed format that orders as text.
            string start = state.StartUtc.AddSeconds(-StampMarginSeconds)
                .ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture);
            string now = nowUtc.AddSeconds(StampMarginSeconds)
                .ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture);
            if (string.CompareOrdinal(value, start) >= 0 && string.CompareOrdinal(value, now) <= 0)
                row[index] = "<stamp>";
        }
        else if (InWindowSeconds(value, state, nowUtc))
        {
            row[index] = "<stamp>";
        }
    }

    /// <summary>Ordinal row order after substitution (see `DumpTables`).</summary>
    static int CompareRows(string[] a, string[] b)
    {
        for (int i = 0; i < Math.Min(a.Length, b.Length); i++)
        {
            int compare = string.CompareOrdinal(a[i], b[i]);
            if (compare != 0)
                return compare;
        }
        return a.Length.CompareTo(b.Length);
    }

    /// <summary>
    /// The reply's own volatile values: the three discovered ids, and the
    /// `<Timestamp>` and `<BanTime>` elements the notice and ban records
    /// carry. A seed notice's stamp is outside the window and stays, so the
    /// recorded read steps of Q33d do not move.
    /// </summary>
    static string NormalizeReply(string text, RunState state, DateTime nowUtc)
    {
        foreach ((string placeholder, string id) in state.Randoms)
            text = text.Replace(id, placeholder);
        text = NormalizeStampElement(text, "Timestamp", state, nowUtc);
        text = NormalizeStampElement(text, "BanTime", state, nowUtc);
        return text;
    }

    static string NormalizeStampElement(string text, string element, RunState state, DateTime nowUtc)
    {
        string open = "<" + element + ">";
        string close = "</" + element + ">";
        int at = 0;
        while ((at = text.IndexOf(open, at, StringComparison.Ordinal)) >= 0)
        {
            int start = at + open.Length;
            int end = text.IndexOf(close, start, StringComparison.Ordinal);
            if (end < 0)
                break;
            string value = text.Substring(start, end - start);
            string replacement = InWindowSeconds(value, state, nowUtc) ? "<stamp>" : null;
            if (replacement != null)
                text = text.Substring(0, start) + replacement + text.Substring(end);
            at = start + (replacement ?? value).Length;
        }
        return text;
    }

    /// <summary>
    /// The seconds a stamp may fall outside the run's own window and still be
    /// the run's: the margin absorbs an NTP step or a loaded-host pause
    /// between the write and the dump, and the seed stamps — 1700000000 and
    /// the like, some 95 million seconds back — are outside any margin that
    /// keeps the window honest. The Rust replay carries the same margin, and
    /// a stamp written from a wrong clock stays literal on one side and
    /// `<stamp>` on the other, which is the failure the comparison exists
    /// for.
    /// </summary>
    const int StampMarginSeconds = 300;

    static bool InWindowSeconds(string value, RunState state, DateTime nowUtc)
    {
        long low = new DateTimeOffset(state.StartUtc).ToUnixTimeSeconds() - StampMarginSeconds;
        long high = new DateTimeOffset(nowUtc).ToUnixTimeSeconds() + StampMarginSeconds;
        return long.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out long seconds)
            && seconds >= low && seconds <= high;
    }

    /// <summary>
    /// The three ids a successful `PUTGROUP` `ADD` draws: the group's, its
    /// owners-role's and its officers-role's, each a `UUID.Random()` (Groups
    /// Service.cs 183, 192 and 197). Both sides discover them the same way —
    /// the reply's own `GroupID` and `OwnerRoleID` elements, and the one role
    /// of the new group that is neither — and every occurrence becomes the
    /// placeholder, so the recorded reply and dump carry neither run's
    /// randomness. A refused add answers no record and discovers nothing.
    /// Every successful add discovers its own three; a second group's ids
    /// carry the numeric suffix the same way (`<group2>`, `<owner-role2>`,
    /// `<officers2>`), which no recorded body names.
    /// </summary>
    static void DiscoverRandoms(string ado, string replyText, RunState state)
    {
        string groupId = Element(replyText, "GroupID");
        string ownerRoleId = Element(replyText, "OwnerRoleID");
        if (groupId.Length == 0 || ownerRoleId.Length == 0)
            return;
        string officersRoleId = "";
        using (var connection = new System.Data.SQLite.SQLiteConnection(ado))
        {
            connection.Open();
            using var command = connection.CreateCommand();
            command.CommandText =
                "select RoleID from os_groups_roles where GroupID = @g and RoleID <> @o "
                + "and RoleID <> '00000000-0000-0000-0000-000000000000'";
            command.Parameters.AddWithValue("@g", groupId);
            command.Parameters.AddWithValue("@o", ownerRoleId);
            using var reader = command.ExecuteReader();
            if (reader.Read())
                officersRoleId = reader.IsDBNull(0) ? "" : reader.GetValue(0).ToString();
            if (reader.Read())
                throw new InvalidOperationException("the new group holds more than one role past Everyone and Owners");
        }
        if (officersRoleId.Length == 0)
            throw new InvalidOperationException("the new group holds no Officers role");
        string suffix = state.GroupsCreated == 0
            ? ""
            : (state.GroupsCreated + 1).ToString(CultureInfo.InvariantCulture);
        state.Randoms.Add(("<group" + suffix + ">", groupId));
        state.Randoms.Add(("<owner-role" + suffix + ">", ownerRoleId));
        state.Randoms.Add(("<officers" + suffix + ">", officersRoleId));
        state.GroupsCreated++;
    }

    /// <summary>The text between `<c>&lt;name&gt;</c>` and its close, or empty.</summary>
    static string Element(string text, string name)
    {
        string open = "<" + name + ">";
        string close = "</" + name + ">";
        int at = text.IndexOf(open, StringComparison.Ordinal);
        if (at < 0)
            return "";
        int start = at + open.Length;
        int end = text.IndexOf(close, start, StringComparison.Ordinal);
        return end < 0 ? "" : text.Substring(start, end - start);
    }

    /// <summary>
    /// The recorded body's placeholders stand for the run's own ids; each side
    /// substitutes its own before sending, so the fixture holds the request
    /// shape and neither run's random values.
    /// </summary>
    static string SubstituteBody(string body, RunState state)
    {
        foreach ((string placeholder, string id) in state.Randoms)
            body = body.Replace(placeholder, id);
        return body;
    }

    // ------------------------------------------------------------ the seed

    internal static void WriteSeed(IGroupsData groups, IGridUserData users, JsonNode seed)
    {
        foreach (JsonNode row in Array(seed["groups"]))
        {
            groups.StoreGroup(new GroupData
            {
                GroupID = UUID.Parse(Text(row, "group_id")),
                Data = Dict(row["data"]),
            });
        }
        foreach (JsonNode row in Array(seed["roles"]))
        {
            groups.StoreRole(new RoleData
            {
                GroupID = UUID.Parse(Text(row, "group_id")),
                RoleID = UUID.Parse(Text(row, "role_id")),
                Data = Dict(row["data"]),
            });
        }
        foreach (JsonNode row in Array(seed["membership"]))
        {
            groups.StoreMember(new MembershipData
            {
                GroupID = UUID.Parse(Text(row, "group_id")),
                PrincipalID = Text(row, "principal_id"),
                Data = Dict(row["data"]),
            });
        }
        foreach (JsonNode row in Array(seed["rolemembership"]))
        {
            groups.StoreRoleMember(new RoleMembershipData
            {
                GroupID = UUID.Parse(Text(row, "group_id")),
                RoleID = UUID.Parse(Text(row, "role_id")),
                PrincipalID = Text(row, "principal_id"),
            });
        }
        foreach (JsonNode row in Array(seed["principals"]))
        {
            groups.StorePrincipal(new PrincipalData
            {
                PrincipalID = Text(row, "principal_id"),
                ActiveGroupID = UUID.Parse(Text(row, "active_group_id")),
            });
        }
        foreach (JsonNode row in Array(seed["notices"]))
        {
            groups.StoreNotice(new NoticeData
            {
                GroupID = UUID.Parse(Text(row, "group_id")),
                NoticeID = UUID.Parse(Text(row, "notice_id")),
                Data = Dict(row["data"]),
            });
        }
        foreach (JsonNode row in Array(seed["bans"]))
        {
            groups.StoreBan(new BanData
            {
                GroupID = UUID.Parse(Text(row, "group_id")),
                PrincipalID = Text(row, "principal_id"),
                Data = Dict(row["data"]),
            });
        }
        foreach (JsonNode row in Array(seed["griduser"]))
        {
            users.Store(new GridUserData
            {
                UserID = Text(row, "user_id"),
                Data = Dict(row["data"]),
            });
        }
    }

    /// The connection string an override names, or a temporary copy of the
    /// committed fixture. The copy is never the fixture itself: the seed writes
    /// through it, and the fixture stays as it shipped. Every copy is recorded
    /// in `copies` so the caller can remove it; the path is recorded before the
    /// copy is made, so a `File.Copy` that fails still leaves nothing behind.
    internal static string Connection(string connection, string source, List<string> copies)
    {
        if (!string.IsNullOrEmpty(connection))
            return connection;
        if (!File.Exists(source))
            throw new InvalidOperationException("missing fixture " + source);
        string file = Path.GetTempFileName();
        copies.Add(file);
        File.Copy(source, file, true);
        return $"Data Source={file};Version=3;Pooling=False;";
    }

    /// Remove the temporary copies a run made. The idiom is the estate and
    /// Experience oracle's, which delete the one copy they make the same way:
    /// a file another process still holds must not turn a run that has already
    /// made its comparison into a failing one, so an `IOException` is dropped.
    /// On Linux an unlinked file a store has not closed yet is gone from the
    /// directory either way, which is what the run leaves behind to check.
    internal static void RemoveCopies(List<string> copies)
    {
        foreach (string file in copies)
        {
            try { File.Delete(file); } catch (IOException) { }
        }
        copies.Clear();
    }

    static JsonArray Array(JsonNode node) => node as JsonArray ?? [];

    static string Text(JsonNode node, string name) => node[name]!.GetValue<string>();

    static Dictionary<string, string> Dict(JsonNode node)
    {
        var dict = new Dictionary<string, string>();
        if (node is JsonObject fields)
        {
            foreach (KeyValuePair<string, JsonNode> pair in fields)
                dict[pair.Key] = pair.Value?.GetValue<string>() ?? "";
        }
        return dict;
    }
}
