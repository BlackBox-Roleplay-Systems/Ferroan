// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Text;
using System.Text.Json;
using Nini.Config;
using Npgsql;
using OpenMetaverse;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Framework.ServiceAuth;
using OpenSim.Server.Handlers.Presence;
using OpenSim.Server.Base;
using OpenSim.Services.PresenceService;

static class ServiceCases
{
    // Each invocation starts a fresh process (including the two static caches).
    public static int Run(string action, string pin, uint port, string path, bool postgres)
    {
        var config = new IniConfigSource();
        var section = config.AddConfig("PresenceService");
        section.Set("StorageProvider", postgres ? typeof(OpenSim.Data.PGSQL.PGSQLPresenceData).Assembly.Location
            : typeof(OpenSim.Data.Null.NullPresenceData).Assembly.Location);
        if (!postgres) section.Set("AllowDuplicatePresences", true);
        string realm = "presenceprobe" + Guid.NewGuid().ToString("N");
        string connection = Environment.GetEnvironmentVariable("FERROAN_PRESENCE_ADO_POSTGRES");
        using var db = postgres ? new NpgsqlConnection(connection) : null;
        if (postgres)
        {
            _ = new OpenSim.Data.PGSQL.PGSQLPresenceData(connection, "Presence");
            db.Open();
            using var create = new NpgsqlCommand($"CREATE TABLE {realm} (LIKE presence INCLUDING ALL)", db);
            create.ExecuteNonQuery();
            section.Set("ConnectionString", connection);
            section.Set("Realm", realm);
        }
        try
        {
            var steps = new List<object>();
            string Id(int n) => $"00000000-0000-4000-8000-{n:x12}";
            var user = Id(1); var s1 = Id(2); var s2 = Id(3); var region = Id(4);
            var secure = Id(5); var other = "visitor & guest"; var s3 = Id(7); var zero = UUID.Zero.ToString();
            var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
            var service = new ProbeService(config);
            server.AddStreamHandler(new PresenceServerPostHandler(service, ServiceAuth.Create(config, "PresenceService")));
            server.Start(false, false);
            try
            {
                using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(10) };
                (int status, string contentType, byte[] reply) Send(string body, bool shard = false)
                {
                    using var request = new HttpRequestMessage(HttpMethod.Post, $"http://127.0.0.1:{port}/presence");
                    request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
                    if (shard) request.Headers.Add("X-SecondLife-Shard", "fixture");
                    using var response = client.Send(request);
                    return ((int)response.StatusCode, response.Content.Headers.ContentType?.ToString(),
                        response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult());
                }
                void Post(string label, string body, bool shard = false)
                {
                    var (status, contentType, reply) = Send(body, shard);
                    steps.Add(new { label, body, shard, status, contentType, reply = Convert.ToHexStringLower(reply) });
                }
                void Login(string id, string session)
                {
                    bool result = service.LoginAgent(id, UUID.Parse(session), UUID.Parse(secure));
                    steps.Add(new { login = id, session, secure, result });
                }
                string Form(string method, string args) => $"VERSIONMIN={ProtocolVersions.ClientProtocolVersionMin}&VERSIONMAX={ProtocolVersions.ClientProtocolVersionMax}&METHOD={method}&{args}";
                void Get(string label, string session) => Post(label, Form("getagent", "SessionID=" + session));
                void Many(string label, params string[] ids) => Post(label, Form("getagents", string.Join("&", ids.Select(i => "uuids[]=" + Uri.EscapeDataString(i)))));
                Post("HTTP login refused", Form("login", $"UserID={user}&SessionID={s1}&SecureSessionID={secure}"));
                Get("absent session", s1);
                Post("missing method", $"SessionID={s1}"); Post("method list", "METHOD[]=getagent");
                Post("unknown method", "METHOD=LOGIN"); Post("getagents missing list", "METHOD=getagents");
                Post("getagents scalar", Form("getagents", $"uuids={user}"));
                Many("no known users", user);
                Post("malformed session", Form("logout", "SessionID=bad"));
                Post("report missing region", Form("report", $"SessionID={s1}"));
                Post("malformed region", Form("logoutregion", "RegionID=bad"));
                Post("script header", Form("getagent", $"SessionID={s1}"), true);
                Login(user, s1);
                Get("local login", s1);
                Post("zero region report", Form("report", $"SessionID={s1}&RegionID={zero}"));
                Post("move", Form("report", $"SessionID={s1}&RegionID={region}"));
                Many("online member after 1024 misses", Enumerable.Repeat("x", 1024).Append(user).ToArray());
                Get("moved", s1);
                Login(user, s2);
                Many("cached session for duplicate user", user);
                Get("previous session after second login", s1); Get("new session", s2);
                Login(other, s3);
                Many("requested order and repeats", other, Id(20), user, other);
                Post("move replacement", Form("report", $"SessionID={s2}&RegionID={region}"));
                Post("logout region", Form("logoutregion", $"RegionID={region}"));
                Many("region cleared", user, other);
                Post("empty region", Form("logoutregion", $"RegionID={region}"));
                Post("logout", Form("logout", $"SessionID={s3}"));
                Post("repeat logout", Form("logout", $"SessionID={s3}"));
                Get("after logout", s3);

                // Q974: the order the live grid's leftover row needs, forced.
                // `ReportAgent` (PresenceService.cs 145-183) reads the row and
                // then writes both static caches at 167-168; `LogoutAgent`
                // (102-121) deletes the row at 113 and removes both caches at
                // 116-118. A report whose read lands before that delete and
                // whose writes land after those removes leaves
                // `BySessionCache` and `ByUserCache` holding a row the store no
                // longer has. `GetAgents` answers from `ByUserCache` at 210 and
                // re-adds the entry at 212-213 with a fresh EXPIREMS, so every
                // read keeps the row alive and the next `LogoutAgent` for the
                // session answers Failure while removing it (TB409). The held
                // store below is that overlap, made one ordering instead of a
                // race; the last two steps are the same report strictly after
                // the logout, which leaves nothing.
                if (!postgres)
                {
                    var q974user = Id(22); var q974session = Id(23); var q974region = Id(24);
                    Login(q974user, q974session);
                    var held = new HeldReportStore(service.Store);
                    service.Store = held;
                    held.Hold = true;
                    int status = 0; string contentType = null; byte[] reply = null;
                    var worker = new Thread(() =>
                    {
                        (status, contentType, reply) = Send(
                            Form("report", $"SessionID={q974session}&RegionID={q974region}"));
                    });
                    worker.IsBackground = true;
                    worker.Start();
                    try
                    {
                        if (!held.Entered.Wait(TimeSpan.FromSeconds(20)))
                            throw new InvalidOperationException("the held report never reached the store");
                        steps.Add(new { label = "Q974 report held in the store",
                            session = q974session, region = q974region });
                        Post("Q974 logout under the held report", Form("logout", $"SessionID={q974session}"));
                    }
                    finally
                    {
                        // The hold ends and the worker is joined whatever the
                        // three statements above did. `Send` posts through the
                        // `using var client` at 50, which is disposed as this
                        // block unwinds, so a thread still parked in the hold
                        // wakes into a disposed client and turns a bounded
                        // fixture failure into an unhandled exception on a live
                        // thread. `Release` is a set event, so releasing before
                        // the worker reaches its wait does as much as after.
                        held.Release.Set();
                        worker.Join(TimeSpan.FromSeconds(20));
                    }
                    // Outside the `finally`, so a failure above propagates as
                    // itself instead of being masked by a second exception. The
                    // join has already accounted for the thread either way.
                    if (worker.IsAlive)
                        throw new InvalidOperationException("the held report never answered");
                    steps.Add(new { label = "Q974 held report answered",
                        status, contentType, reply = Convert.ToHexStringLower(reply) });
                    Many("Q974 row after the logout", q974user);
                    Many("Q974 row after another read", q974user);
                    Get("Q974 session after the logout", q974session);
                    Post("Q974 logout of the leftover", Form("logout", $"SessionID={q974session}"));
                    Many("Q974 after the refused logout", q974user);
                    Post("Q974 late report", Form("report", $"SessionID={q974session}&RegionID={q974region}"));
                    Many("Q974 after the late report", q974user);
                }
            }
            finally { server.Stop(); }
            // Compare the local service result separately from the HTTP observations.
            bool? refusedStoreLogin = null;
            if (postgres)
            {
                using var rule = new NpgsqlCommand($"CREATE RULE refuse_insert AS ON INSERT TO {realm} DO INSTEAD NOTHING", db);
                rule.ExecuteNonQuery();
                refusedStoreLogin = service.LoginAgent(Id(20), UUID.Parse(Id(21)), UUID.Parse(secure));
                using var count = new NpgsqlCommand($"SELECT count(*) FROM {realm} WHERE \"SessionID\"=@id", db);
                count.Parameters.AddWithValue("id", Guid.Parse(Id(21)));
                if ((long)count.ExecuteScalar() != 0) throw new InvalidOperationException("expected a refused insert");
            }
            var json = JsonSerializer.Serialize(new { pin, allowDuplicates = !postgres, refusedStoreLogin, steps }, new JsonSerializerOptions { WriteIndented = true }).ReplaceLineEndings("\n") + "\n";
            if (action == "generate") File.WriteAllText(path, json);
            else if (action != "verify" || File.ReadAllText(path).ReplaceLineEndings("\n") != json)
                throw new InvalidOperationException("Presence HTTP observations differ");
            Console.WriteLine($"presence: {steps.Count} steps match on {(postgres ? "PostgreSQL" : "Null")}");
            return 0;
        }
        finally
        {
            if (postgres)
            {
                using var drop = new NpgsqlCommand($"DROP TABLE {realm}", db);
                drop.ExecuteNonQuery();
            }
        }
    }

    /// Q974: the pinned service's store, reached through
    /// `PresenceServiceBase.m_Database` (`PresenceServiceBase.cs` 36), which a
    /// derived class may replace. The service under test is untouched: this
    /// only puts a decorator between it and the store it already loaded.
    sealed class ProbeService : PresenceService
    {
        public ProbeService(IConfigSource config) : base(config) { }

        public OpenSim.Data.IPresenceData Store
        {
            get => m_Database;
            set => m_Database = value;
        }
    }

    /// Q974: a store that holds one `ReportAgent` after the inner store has
    /// answered and before `PresenceService.ReportAgent` writes either cache
    /// (`PresenceService.cs` 165-169). It takes no lock while held, so the
    /// `LogoutAgent` running underneath reaches the store. `ReportAgent`
    /// swallows every exception and answers false (178-182), so the wait is
    /// bounded and simply proceeds when it expires rather than throwing: an
    /// expired hold changes the recorded rows, and the fixture compare is what
    /// fails.
    sealed class HeldReportStore : OpenSim.Data.IPresenceData
    {
        static readonly TimeSpan Bound = TimeSpan.FromSeconds(20);
        readonly OpenSim.Data.IPresenceData inner;

        public HeldReportStore(OpenSim.Data.IPresenceData inner) => this.inner = inner;

        public ManualResetEventSlim Entered { get; } = new(false);
        public ManualResetEventSlim Release { get; } = new(false);
        public bool Hold;

        public bool ReportAgent(UUID sessionID, UUID regionID)
        {
            bool success = inner.ReportAgent(sessionID, regionID);
            if (Hold && success)
            {
                Entered.Set();
                Release.Wait(Bound);
            }
            return success;
        }

        public bool Store(OpenSim.Data.PresenceData data) => inner.Store(data);
        public OpenSim.Data.PresenceData Get(UUID sessionID) => inner.Get(sessionID);
        public void LogoutRegionAgents(UUID regionID) => inner.LogoutRegionAgents(regionID);
        public OpenSim.Data.PresenceData[] Get(string field, string data) => inner.Get(field, data);
        public bool Delete(string field, string val) => inner.Delete(field, val);
        public bool VerifyAgent(UUID agentId, UUID secureSessionID) => inner.VerifyAgent(agentId, secureSessionID);
    }
}
