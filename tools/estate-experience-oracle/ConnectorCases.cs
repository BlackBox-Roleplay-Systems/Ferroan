// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The region client's forms, replies and parsed answers (Q641, P5.51a): the
// pinned ExperienceServicesConnector runs every read the row names and both
// in-range writes against the pinned experience service over MySQL, through a
// recording handler that sits in front of the service and forwards every form
// unchanged. The fixture keeps the wire bytes the connector posted, the
// service's reply bytes, and the connector's own return value for each case,
// so the Rust client in ferroan-region compares against the pinned
// connector's output instead of values its own parse produced in the same
// run. The three experience tables are emptied before the run, as in
// ExperienceCases; the seed and the reads then follow the service capture's
// order, including the row its partial update creates and the empty group
// list the connector's UUID.Parse throws on.

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json.Nodes;
using MySqlConnector;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Framework.ServiceAuth;
using OpenSim.Server.Handlers.Experience;
using OpenSim.Services.Connectors;
using OpenSim.Services.ExperienceService;
using OpenSim.Services.Interfaces;

static class ConnectorCases
{
    // The same ids as ExperienceCases, so the two captures describe one grid.
    const string AgentA = "11111111-1111-4111-8111-111111111111";
    const string AgentB = "22222222-2222-4222-8222-222222222222";
    const string AgentMissing = "99999999-9999-4999-8999-999999999999";
    const string GroupA = "33333333-3333-4333-8333-333333333333";
    const string GroupB = "44444444-4444-4444-8444-444444444444";
    const string GroupMissing = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    const string Logo = "55555555-5555-4555-8555-555555555555";
    const string First = "66666666-6666-4666-8666-666666666666";
    const string Second = "77777777-7777-4777-8777-777777777777";
    const string Third = "88888888-8888-4888-8888-888888888888";
    const string Missing = "99999999-9999-4999-8999-999999999999";

    /// <summary>
    /// Records every form the connector posts, forwards it unchanged to the
    /// pinned service on <paramref name="targetPort"/>, and keeps the
    /// service's reply bytes.
    /// </summary>
    sealed class Recorder(uint targetPort) : BaseStreamHandler("POST", "/experience")
    {
        public readonly List<(string Body, byte[] Reply)> Posts = new();
        readonly string target = $"http://127.0.0.1:{targetPort}/experience";

        protected override byte[] ProcessRequest(string path, Stream requestData,
                IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            string body = new StreamReader(requestData).ReadToEnd();
            byte[] reply;
            using (var client = new HttpClient(new SocketsHttpHandler { UseProxy = false })
                       { Timeout = TimeSpan.FromSeconds(10) })
            {
                // `BaseRequestHandler` has a virtual `HttpMethod` string
                // property, so the type needs its full name here.
                using var request = new HttpRequestMessage(System.Net.Http.HttpMethod.Post, target);
                request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
                using var response = client.Send(request);
                reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
            }
            lock (Posts)
            {
                Posts.Add((body, reply));
            }
            return reply;
        }
    }

    public static int Run(string action, string pin, uint port, string path)
    {
        string ado = Environment.GetEnvironmentVariable("FERROAN_EXPERIENCE_ADO_MYSQL") ?? "";
        if (ado.Length == 0)
            throw new InvalidOperationException("missing ADO connection for mysql");

        var config = new IniConfigSource();
        var section = config.AddConfig("ExperienceService");
        section.Set("LocalServiceModule", "OpenSim.Services.ExperienceService.dll:ExperienceService");
        section.Set("StorageProvider", typeof(OpenSim.Data.MySQL.MySqlExperienceData).Assembly.Location);
        section.Set("ConnectionString", ado);
        // The store constructor runs the Experience migration.
        var service = new ExperienceService(config);
        using (var db = new MySqlConnection(ado))
        {
            db.Open();
            foreach (var table in new[] { "experiences", "experience_permissions", "experience_kv" })
            {
                using var cmd = new MySqlCommand("DELETE FROM " + table, db);
                cmd.ExecuteNonQuery();
            }
        }

        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(new ExperienceServerPostHandler(service, ServiceAuth.Create(config, "ExperienceService")));
        server.Start(false, false);
        // The connector talks to the recorder, and the recorder forwards to
        // the real service, so every form below is the wire bytes the pinned
        // connector actually posted.
        uint wirePort = FreePort();
        var recorder = new Recorder(port);
        var wire = new BaseHttpServer(wirePort) { ListenIPAddress = IPAddress.Loopback };
        wire.AddStreamHandler(recorder);
        wire.Start(false, false);
        try
        {
            var connector = new ExperienceServicesConnector($"http://127.0.0.1:{wirePort}");
            var cases = new JsonArray();

            void Case(string label, string call, JsonObject input, Func<object> invoke)
            {
                lock (recorder.Posts) recorder.Posts.Clear();
                JsonNode result;
                bool threw = false;
                string threwType = "";
                try
                {
                    result = Serialize(invoke());
                }
                catch (Exception e)
                {
                    threw = true;
                    threwType = e.GetType().Name;
                    result = null;
                }
                string body;
                byte[] reply;
                lock (recorder.Posts)
                {
                    if (recorder.Posts.Count != 1)
                        throw new InvalidOperationException(label + ": the connector posted "
                                + recorder.Posts.Count + " forms");
                    (body, reply) = recorder.Posts[0];
                }
                cases.Add(new JsonObject
                {
                    ["label"] = label,
                    ["call"] = call,
                    ["input"] = input,
                    ["form"] = body,
                    ["reply"] = Convert.ToHexStringLower(reply),
                    ["result"] = result,
                    ["threw"] = threw,
                    ["threw_type"] = threwType,
                });
            }

            // The reads the service answers before any row exists: the empty
            // id list is the store's SQL error and the `Failure` document,
            // which the connector reads as no infos; the missing id answers
            // the `null` result, which is not a dictionary either.
            Case("infos none", "getexperienceinfos", Ids(),
                () => connector.GetExperienceInfos([]));
            Case("infos missing", "getexperienceinfos", Ids(Missing),
                () => connector.GetExperienceInfos([Uuid(Missing)]));

            // The seed, through the connector's own write: `replace into`
            // creates or replaces, and the service reads the row back.
            Case("update first", "updateexperienceinfo", InfoInput(Info(First, AgentA, GroupA, "Fixture Quest", 13, 4)),
                () => connector.UpdateExperienceInfo(Info(First, AgentA, GroupA, "Fixture Quest", 13, 4)));
            Case("update second", "updateexperienceinfo", InfoInput(Info(Second, AgentA, GroupB, "Other Quest", 13, 4)),
                () => connector.UpdateExperienceInfo(Info(Second, AgentA, GroupB, "Other Quest", 13, 4)));
            Case("update third", "updateexperienceinfo", InfoInput(Info(Third, AgentB, GroupA, "Third Trail", 21, 64)),
                () => connector.UpdateExperienceInfo(Info(Third, AgentB, GroupA, "Third Trail", 21, 64)));
            // The service capture's partial update, as the connector posts
            // it: every field the constructor writes, the id absent from the
            // table, and the read-back of the row this creates. The fields
            // the capture's form leaves out read as the constructor's
            // defaults, so this info carries them.
            Case("update missing row", "updateexperienceinfo",
                InfoInput(new ExperienceInfo { public_id = Uuid(Missing) }),
                () => connector.UpdateExperienceInfo(new ExperienceInfo { public_id = Uuid(Missing) }));
            // A name past the 42-character column: the store's error answers
            // the `Failure` document, and the connector's constructor reads it
            // as a default info, not the null.
            Case("update long name", "updateexperienceinfo",
                InfoInput(Info(Missing, AgentA, GroupA, new string('n', 43), 13, 4)),
                () => connector.UpdateExperienceInfo(Info(Missing, AgentA, GroupA, new string('n', 43), 13, 4)));

            // The permissions the reads below follow: allow, block, then
            // forget, each through the connector's own write.
            Case("allow first", "updatepermission", PermInput(AgentA, First, "Allowed"),
                () => connector.UpdateExperiencePermissions(Uuid(AgentA), Uuid(First), ExperiencePermission.Allowed));
            Case("block second", "updatepermission", PermInput(AgentA, Second, "Blocked"),
                () => connector.UpdateExperiencePermissions(Uuid(AgentA), Uuid(Second), ExperiencePermission.Blocked));
            // A forget with nothing to delete: the store's `LIMIT 1` delete
            // changes no row, the service answers the `Failure` document, and
            // `doSimplePost` reads false — the write's other answer.
            Case("forget missing", "updatepermission", PermInput(AgentB, First, "None"),
                () => connector.UpdateExperiencePermissions(Uuid(AgentB), Uuid(First), ExperiencePermission.None));
            Case("permissions", "getpermissions", AgentInput(AgentA),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions none", "getpermissions", AgentInput(AgentB),
                () => connector.FetchExperiencePermissions(Uuid(AgentB)));
            Case("permissions missing", "getpermissions", AgentInput(AgentMissing),
                () => connector.FetchExperiencePermissions(Uuid(AgentMissing)));
            Case("forget second", "updatepermission", PermInput(AgentA, Second, "None"),
                () => connector.UpdateExperiencePermissions(Uuid(AgentA), Uuid(Second), ExperiencePermission.None));
            Case("permissions after forget", "getpermissions", AgentInput(AgentA),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // The reads over the seeded grid, in the service capture's order.
            Case("infos two", "getexperienceinfos", Ids(First, Second),
                () => connector.GetExperienceInfos([Uuid(First), Uuid(Second)]));
            Case("infos missing row", "getexperienceinfos", Ids(Missing),
                () => connector.GetExperienceInfos([Uuid(Missing)]));
            Case("find quest", "findexperiences", Search("Quest"),
                () => connector.FindExperiencesByName("Quest"));
            Case("find case", "findexperiences", Search("quest"),
                () => connector.FindExperiencesByName("quest"));
            Case("find wildcard", "findexperiences", Search("%"),
                () => connector.FindExperiencesByName("%"));
            Case("find underscore", "findexperiences", Search("Fixture_Quest"),
                () => connector.FindExperiencesByName("Fixture_Quest"));
            Case("find empty", "findexperiences", Search(""),
                () => connector.FindExperiencesByName(""));
            Case("find none", "findexperiences", Search("zzz"),
                () => connector.FindExperiencesByName("zzz"));
            Case("agent experiences", "getagentexperiences", AgentInput(AgentA),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent experiences b", "getagentexperiences", AgentInput(AgentB),
                () => connector.GetAgentExperiences(Uuid(AgentB)));
            Case("agent experiences missing", "getagentexperiences", AgentInput(AgentMissing),
                () => connector.GetAgentExperiences(Uuid(AgentMissing)));
            Case("group experiences", "getgroupexperiences", GroupInput(GroupA),
                () => connector.GetGroupExperiences(Uuid(GroupA)));
            Case("group experiences b", "getgroupexperiences", GroupInput(GroupB),
                () => connector.GetGroupExperiences(Uuid(GroupB)));
            Case("group experiences missing", "getgroupexperiences", GroupInput(GroupMissing),
                () => connector.GetGroupExperiences(Uuid(GroupMissing)));
            Case("groups", "getexperiencesforgroups", Groups(GroupA, GroupB),
                () => connector.GetExperiencesForGroups([Uuid(GroupA), Uuid(GroupB)]));
            Case("groups missing", "getexperiencesforgroups", Groups(GroupMissing),
                () => connector.GetExperiencesForGroups([Uuid(GroupMissing)]));
            // The empty group list: the service answers the `Failure`
            // document, and the connector's `UUID.Parse` throws on it — the
            // pin's own behaviour, recorded rather than smoothed over.
            Case("groups none", "getexperiencesforgroups", Groups(),
                () => connector.GetExperiencesForGroups([]));

            var document = new JsonObject { ["pin"] = pin, ["backend"] = "mysql", ["cases"] = cases };
            return Steps.Finish(action, path, "experience-connector", document, cases.Count, "mysql");
        }
        finally
        {
            wire.Stop(true);
            server.Stop(true);
        }
    }

    static ExperienceInfo Info(string id, string owner, string group, string name, int maturity, int properties) => new()
    {
        public_id = Uuid(id),
        owner_id = owner is null ? UUID.Zero : Uuid(owner),
        group_id = group is null ? UUID.Zero : Uuid(group),
        name = name,
        description = "A fixture",
        logo = Uuid(Logo),
        marketplace = "",
        slurl = "secondlife://grid/region",
        properties = properties,
        maturity = maturity,
    };

    static JsonObject InfoInput(ExperienceInfo info) => new()
    {
        ["public_id"] = info.public_id.ToString(),
        ["owner_id"] = info.owner_id.ToString(),
        ["group_id"] = info.group_id.ToString(),
        ["name"] = info.name,
        ["description"] = info.description,
        ["logo"] = info.logo.ToString(),
        ["marketplace"] = info.marketplace,
        ["slurl"] = info.slurl,
        ["properties"] = info.properties,
        ["maturity"] = info.maturity,
    };

    static JsonObject AgentInput(string agent) => new() { ["agent_id"] = agent };

    static JsonObject PermInput(string agent, string experience, string permission) => new()
    {
        ["agent_id"] = agent,
        ["experience"] = experience,
        ["permission"] = permission,
    };

    static JsonObject Search(string search) => new() { ["search"] = search };

    static JsonObject GroupInput(string group) => new() { ["group_id"] = group };

    static JsonObject Ids(params string[] ids) => new() { ["experiences"] = new JsonArray(ids.Select(id => (JsonNode)id).ToArray()) };

    static JsonObject Groups(params string[] groups) => new() { ["groups"] = new JsonArray(groups.Select(id => (JsonNode)id).ToArray()) };

    static UUID Uuid(string id) => UUID.Parse(id);

    static JsonNode Serialize(object value) => value switch
    {
        null => null,
        Dictionary<UUID, bool> perms => new JsonArray(perms
            .Select(pair => (JsonNode)new JsonArray { pair.Key.ToString(), pair.Value })
            .ToArray()),
        ExperienceInfo[] infos => new JsonArray(infos
            .Select(info => (JsonNode)InfoJson(info))
            .ToArray()),
        ExperienceInfo info => InfoJson(info),
        UUID[] ids => new JsonArray(ids.Select(id => (JsonNode)id.ToString()).ToArray()),
        bool answer => answer,
        _ => throw new InvalidOperationException(
            "unrecorded connector answer " + value.GetType().FullName),
    };

    static JsonObject InfoJson(ExperienceInfo info) => new()
    {
        ["public_id"] = info.public_id.ToString(),
        ["owner_id"] = info.owner_id.ToString(),
        ["group_id"] = info.group_id.ToString(),
        ["name"] = info.name,
        ["description"] = info.description,
        ["logo"] = info.logo.ToString(),
        ["marketplace"] = info.marketplace,
        ["slurl"] = info.slurl,
        ["properties"] = info.properties,
        ["maturity"] = info.maturity,
    };

    static uint FreePort()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        int port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        return (uint)port;
    }
}