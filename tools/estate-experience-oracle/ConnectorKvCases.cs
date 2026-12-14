// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The region client's seven key-value calls (Q642, P5.53): the pinned
// ExperienceServicesConnector's 317-519 methods run against the pinned
// experience service over MySQL, through the recording handler that sits in
// front of the service and forwards every form unchanged. Every case is one
// `METHOD=accesskvdatabase` post; the fixture keeps the wire form the
// connector posted, the service's reply bytes, and the connector's own return
// value, so the Rust client in ferroan-region compares against the pinned
// connector's output instead of values its own parse produced in the same
// run. The three experience tables are emptied before the run, as in
// ConnectorCases and ExperienceCases.
//
// This is a second capture and not more cases in `connector.json` on purpose:
// Q641's file, its thirty-two cases and its byte count are quoted in five
// documents, and regenerating them here would make those quotes stale. The
// two captures share one service, one store and one set of ids.
//
// No `experiences` row is seeded. `experience_kv` has no foreign key to
// `experiences` (Experience.migrations 33-38), so the calls below run against
// ids the grid never created, and cases `get missing`, `count empty`, `size
// empty`, `keys empty` and `keys other experience` record that. The walk then
// creates, reads, updates, counts, sizes, lists and deletes on `First`, and
// ends on the two answers the served handler cannot produce for a healthy
// store: a key the `latin1_bin` column refuses, which the handler's catch
// turns into the `Failure` document and the connector's `CreateKeyValue` and
// `DeleteKey` read as their result text, and a negative `START`, which the
// store's `LIMIT ?start, ?count` refuses the same way and `GetKeys` answers
// as the one-element list holding that text.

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

static class ConnectorKvCases
{
    // The same ids as ConnectorCases, ExperienceCases and ReplyCases, so the
    // captures describe one grid.
    const string First = "66666666-6666-4666-8666-666666666666";
    const string Second = "77777777-7777-4777-8777-777777777777";

    /// <summary>
    /// A key the store's `latin1_bin` column refuses: four Cyrillic letters,
    /// written from their code points so no non-ASCII literal appears in this
    /// source, as in ReplyCases.
    /// </summary>
    static string WideKey() => new string(new[] { (char)0x043A, (char)0x043B, (char)0x044E, (char)0x0447 });

    /// <summary>
    /// This row's own recorder, a copy of ConnectorCases' nested one rather
    /// than a shared class: the two captures are independent evidence and
    /// neither file is edited to serve the other. It keeps every form the
    /// connector posts and forwards it unchanged to the pinned service on
    /// <paramref name="targetPort"/>, and keeps the service's reply bytes.
    /// </summary>
    sealed class KvRecorder(uint targetPort) : BaseStreamHandler("POST", "/experience")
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
        uint wirePort = FreePort();
        var recorder = new KvRecorder(port);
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

            // The four reads over an experience the grid never created.
            Case("get missing", "getkeyvalue", Key(First, "alpha"),
                () => connector.GetKeyValue(Uuid(First), "alpha"));
            Case("count empty", "getkeycount", Experience(First),
                () => connector.GetKeyCount(Uuid(First)));
            Case("size empty", "getsize", Experience(First),
                () => connector.GetSize(Uuid(First)));
            Case("keys empty", "getkeys", Window(First, 0, 10),
                () => connector.GetKeys(Uuid(First), 0, 10));

            // The creates: a new key, the same key again, and a key the
            // store's `latin1_bin` column refuses.
            Case("create alpha", "createkeyvalue", Value(First, "alpha", "one"),
                () => connector.CreateKeyValue(Uuid(First), "alpha", "one"));
            Case("create alpha again", "createkeyvalue", Value(First, "alpha", "two"),
                () => connector.CreateKeyValue(Uuid(First), "alpha", "two"));
            Case("create wide key", "createkeyvalue", Value(First, WideKey(), "x"),
                () => connector.CreateKeyValue(Uuid(First), WideKey(), "x"));

            // The reads the creates leave: the value, the case the key column
            // does not fold, and the spaced value the form encodes as `+`.
            Case("get alpha", "getkeyvalue", Key(First, "alpha"),
                () => connector.GetKeyValue(Uuid(First), "alpha"));
            Case("get key case", "getkeyvalue", Key(First, "ALPHA"),
                () => connector.GetKeyValue(Uuid(First), "ALPHA"));
            Case("create beta spaced", "createkeyvalue", Value(First, "beta", "a b c"),
                () => connector.CreateKeyValue(Uuid(First), "beta", "a b c"));
            Case("get beta", "getkeyvalue", Key(First, "beta"),
                () => connector.GetKeyValue(Uuid(First), "beta"));

            // An empty value is a value: the store holds it, the handler
            // writes it and the connector answers the empty text, not null.
            Case("create gamma empty", "createkeyvalue", Value(First, "gamma", ""),
                () => connector.CreateKeyValue(Uuid(First), "gamma", ""));
            Case("get gamma empty", "getkeyvalue", Key(First, "gamma"),
                () => connector.GetKeyValue(Uuid(First), "gamma"));

            // The updates: the check off, the check on with the wrong original
            // and with the right one, a key that is not there, and the check
            // off with an original that is not empty.
            Case("update no check", "updatekeyvalue", Update(First, "alpha", "two", false, ""),
                () => connector.UpdateKeyValue(Uuid(First), "alpha", "two", false, ""));
            Case("get alpha after update", "getkeyvalue", Key(First, "alpha"),
                () => connector.GetKeyValue(Uuid(First), "alpha"));
            Case("update mismatch", "updatekeyvalue", Update(First, "alpha", "three", true, "one"),
                () => connector.UpdateKeyValue(Uuid(First), "alpha", "three", true, "one"));
            Case("update checked", "updatekeyvalue", Update(First, "alpha", "three", true, "two"),
                () => connector.UpdateKeyValue(Uuid(First), "alpha", "three", true, "two"));
            Case("update missing key", "updatekeyvalue", Update(First, "delta", "x", false, ""),
                () => connector.UpdateKeyValue(Uuid(First), "delta", "x", false, ""));
            // 385 blanks ORIGINAL when the check is off, and neither check-off
            // case above can tell that apart from forwarding the argument: both
            // pass an empty one, so the pin posts the bare key whatever it does
            // with the parameter. This case passes a stale original with the
            // check off, so its recorded form settles the reading. The value it
            // writes is the one the store already holds, which leaves the
            // aggregates below as the ones the walk above produces.
            Case("update check off stale original", "updatekeyvalue",
                Update(First, "alpha", "three", false, "one"),
                () => connector.UpdateKeyValue(Uuid(First), "alpha", "three", false, "one"));

            // The three aggregate reads over the three keys above.
            Case("count", "getkeycount", Experience(First),
                () => connector.GetKeyCount(Uuid(First)));
            Case("size", "getsize", Experience(First),
                () => connector.GetSize(Uuid(First)));
            Case("keys", "getkeys", Window(First, 0, 10),
                () => connector.GetKeys(Uuid(First), 0, 10));
            Case("keys window", "getkeys", Window(First, 1, 1),
                () => connector.GetKeys(Uuid(First), 1, 1));
            Case("keys past end", "getkeys", Window(First, 50, 10),
                () => connector.GetKeys(Uuid(First), 50, 10));

            // The two answers the failure document produces. `GetKeys` reads
            // every value of the reply and tests no `result`, so a refused
            // store answers the one-element list holding `Failure`; the other
            // six reads turn the same document into their own fallback.
            Case("keys negative", "getkeys", Window(First, -1, 1),
                () => connector.GetKeys(Uuid(First), -1, 1));
            Case("keys other experience", "getkeys", Window(Second, 0, 10),
                () => connector.GetKeys(Uuid(Second), 0, 10));

            // The deletes, and the aggregates after them.
            Case("delete alpha", "deletekey", Key(First, "alpha"),
                () => connector.DeleteKey(Uuid(First), "alpha"));
            Case("delete alpha again", "deletekey", Key(First, "alpha"),
                () => connector.DeleteKey(Uuid(First), "alpha"));
            Case("delete wide key", "deletekey", Key(First, WideKey()),
                () => connector.DeleteKey(Uuid(First), WideKey()));
            Case("count after", "getkeycount", Experience(First),
                () => connector.GetKeyCount(Uuid(First)));
            Case("size after", "getsize", Experience(First),
                () => connector.GetSize(Uuid(First)));
            Case("keys after", "getkeys", Window(First, 0, 10),
                () => connector.GetKeys(Uuid(First), 0, 10));

            var document = new JsonObject { ["pin"] = pin, ["backend"] = "mysql", ["cases"] = cases };
            return Steps.Finish(action, path, "experience-connector-kv", document, cases.Count, "mysql");
        }
        finally
        {
            wire.Stop(true);
            server.Stop(true);
        }
    }

    static UUID Uuid(string id) => UUID.Parse(id);

    static JsonObject Experience(string experience) => new() { ["experience"] = experience };

    static JsonObject Key(string experience, string key)
    {
        var input = Experience(experience);
        input["key"] = key;
        return input;
    }

    static JsonObject Value(string experience, string key, string value)
    {
        var input = Key(experience, key);
        input["value"] = value;
        return input;
    }

    static JsonObject Update(string experience, string key, string value, bool check, string original)
    {
        var input = Value(experience, key, value);
        input["check"] = check;
        input["original"] = original;
        return input;
    }

    static JsonObject Window(string experience, int start, int count)
    {
        var input = Experience(experience);
        input["start"] = start;
        input["count"] = count;
        return input;
    }

    /// <summary>
    /// The four answers the seven calls give. A null is the connector's own
    /// null from `GetKeyValue` 346, and a string is the service's result text
    /// or the stored value, never re-encoded here.
    /// </summary>
    static JsonNode Serialize(object value) => value switch
    {
        null => null,
        string[] keys => new JsonArray(keys.Select(key => (JsonNode)key).ToArray()),
        string text => text,
        int number => number,
        _ => throw new InvalidOperationException(
            "unrecorded connector answer " + value.GetType().FullName),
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