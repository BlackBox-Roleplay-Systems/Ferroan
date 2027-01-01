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

                // Q974: the order the live grid's leftover row needs, forced and
                // asserted. `ReportAgent` (PresenceService.cs 145-183) reads the
                // row and then writes both static caches at 167-168; `LogoutAgent`
                // (102-121) deletes the row at 113 and removes both caches at
                // 116-118. A report whose read lands before that delete and whose
                // writes land after those removes leaves `BySessionCache` and
                // `ByUserCache` holding a row the store no longer has. `GetAgents`
                // answers from `ByUserCache` at 210 and re-adds the entry at
                // 212-213 with a fresh EXPIREMS, so every read keeps the row alive
                // and the next `LogoutAgent` for the session answers Failure while
                // removing it (TB409). The held store below is that overlap, made
                // one ordering instead of a race.
                //
                // The overlap is forced twice, once per lookup, because neither
                // read can witness both caches on its own. `GetAgents` re-adds
                // the session entry on a user-cache hit (212-213) and `GetAgent`
                // re-adds the user entry (193-194), so whichever read runs first
                // restores the other's entry and the second one's answer would
                // say nothing about what the held report wrote: removing only
                // the session entry before the first lookup leaves every claim
                // below still passing. After the logout under the hold the store
                // holds no row -- that is the delete at 113 -- so a read that
                // answers with the region is reading a cache, and only the
                // *first* read after the logout is reading the cache the held
                // report restored. The user-cache run reads `getagents` first and
                // witnesses `ByUserCache`; the session-cache run reads `getagent`
                // first and witnesses `BySessionCache`. Between them each cache
                // has exactly one witness that no earlier read repaired.
                //
                // These sixteen observations are asserted here and deliberately
                // kept out of `steps`. That array is a match claim, not a
                // transcript: `null_presence_http_matches_pin8` replays every
                // step through Ferroan's own presence service and compares the
                // status, the content type and all body bytes, and Ferroan's
                // `logout_agent` forgets its cache under the same lock that
                // deletes the row, so it answers null where the pin leaves the
                // row. Recording TB482 in the fixture would fail the match on
                // the pin's bug and would hide the one difference the row asks
                // about. The transcript is in docs/tranquillity-bugs/ and these
                // claims are what make it a check rather than a quotation:
                // `service-generate` and `service-verify` both run this block, so
                // a pin that stops leaving the row fails the oracle.
                if (!postgres)
                {
                    void Claim(string what, string observed, string expected)
                    {
                        if (observed.Contains(expected))
                            return;
                        // Written before the throw, because the task that runs
                        // this reports a failure as an exception type and not as
                        // a message: without this line the log of a failed run
                        // says `InvalidOperationException` and nothing about
                        // which of the claims stopped holding. The ids are the
                        // fixture's own synthetic ones, already in Git.
                        Console.Error.WriteLine(
                            $"TB482 did not reproduce: {what} answered <{observed}>, "
                            + $"which does not carry <{expected}>");
                        throw new InvalidOperationException(
                            $"TB482 did not reproduce: {what} answered <{observed}>, "
                            + $"which does not carry <{expected}>");
                    }

                    // One POST answered as text, and deliberately not recorded:
                    // `Post` appends to `steps`, and `steps` is the match claim
                    // against `fixtures/presence/service.json` that these
                    // observations must not join, for the reason given below.
                    string Reply(string method, string args)
                    {
                        var (_, _, bytes) = Send(Form(method, args));
                        return Encoding.UTF8.GetString(bytes);
                    }

                    // One forced interleaving for one run's three ids.
                    // `sessionFirst` decides which lookup is the un-repaired
                    // witness, and the claim labels name the run so a failure
                    // says which of the two lost the row.
                    void Interleaved(string label, string who, string session,
                        string region, bool sessionFirst)
                    {
                        if (!service.LoginAgent(who, UUID.Parse(session), UUID.Parse(secure)))
                            throw new InvalidOperationException($"the {label} session did not log in");
                        var inner = service.Store;
                        var held = new HeldReportStore(inner);
                        service.Store = held;
                        held.Hold = true;
                        string report = null;
                        Exception workerFailure = null;
                        var worker = new Thread(() =>
                        {
                            // The client's timeout is ten seconds and the hold
                            // allows twenty, so a logout delayed under the hold
                            // can outlive the request this thread is parked in.
                            // An exception that leaves a thread is unhandled and
                            // aborts the process -- exit 134, with no claim
                            // reported and no line saying which one stopped
                            // holding -- so the worker carries its own failure
                            // back and the calling thread throws it after the
                            // join, where the ordinary handler can report it.
                            try
                            {
                                report = Reply("report", $"SessionID={session}&RegionID={region}");
                            }
                            catch (Exception failure)
                            {
                                workerFailure = failure;
                            }
                        });
                        worker.IsBackground = true;
                        worker.Start();
                        // Empty means the logout under the hold never ran, and
                        // the first Claim below is what says so.
                        string underTheHold = "";
                        try
                        {
                            if (!held.Entered.Wait(TimeSpan.FromSeconds(20)))
                                throw new InvalidOperationException(
                                    $"the {label} held report never reached the store");
                            underTheHold = Reply("logout", $"SessionID={session}");
                        }
                        finally
                        {
                            // The hold ends and the worker is joined whatever
                            // the two statements above did, and the store goes
                            // back before the next run can wrap a wrapper.
                            // `Send` posts through the `using var client`, which
                            // is disposed as this block unwinds, so a thread
                            // still parked in the hold wakes into a disposed
                            // client and turns a bounded oracle failure into an
                            // unhandled exception on a live thread. `Release` is
                            // a set event, so releasing before the worker reaches
                            // its wait does as much as after.
                            held.Release.Set();
                            worker.Join(TimeSpan.FromSeconds(20));
                            service.Store = inner;
                        }
                        // Outside the `finally`, so a failure above propagates as
                        // itself instead of being masked by a second exception.
                        // The join has already accounted for the thread either
                        // way.
                        if (worker.IsAlive)
                            throw new InvalidOperationException(
                                $"the {label} held report never answered");
                        if (workerFailure is not null)
                        {
                            Console.Error.WriteLine(
                                $"TB482 did not reproduce: the {label} held report failed "
                                + $"on its own thread: {workerFailure.GetType().Name}: "
                                + $"{workerFailure.Message}");
                            throw new InvalidOperationException(
                                $"the {label} held report failed on its own thread: "
                                + $"{workerFailure.GetType().Name}: {workerFailure.Message}",
                                workerFailure);
                        }
                        // Read only after the join: the row is left by the held
                        // report's own cache writes, which the release lets
                        // happen. Both reads answer from a cache, because the
                        // store holds no row, and the first of them is the one
                        // whose cache the held report wrote.
                        string firstRead;
                        string secondRead;
                        if (sessionFirst)
                        {
                            firstRead = Reply("getagent", $"SessionID={session}");
                            secondRead = Reply("getagents", $"uuids[]={who}");
                        }
                        else
                        {
                            firstRead = Reply("getagents", $"uuids[]={who}");
                            secondRead = Reply("getagent", $"SessionID={session}");
                        }
                        string refused = Reply("logout", $"SessionID={session}");
                        string afterRefusal = Reply("getagents", $"uuids[]={who}");
                        string late = Reply("report", $"SessionID={session}&RegionID={region}");
                        string afterLate = Reply("getagents", $"uuids[]={who}");
                        Claim($"the {label} logout posted under the held report", underTheHold,
                            "<result>Success</result>");
                        Claim($"the {label} held report itself", report,
                            "<result>Success</result>");
                        Claim($"the {label} first read after that logout", firstRead,
                            $"<UserID>{who}</UserID><RegionID>{region}</RegionID>");
                        Claim($"the {label} second read after that logout", secondRead,
                            $"<RegionID>{region}</RegionID>");
                        Claim($"the {label} next logout for that session", refused,
                            "<result>Failure</result>");
                        Claim($"the {label} row after the refused logout", afterRefusal,
                            "<result>null</result>");
                        Claim($"the {label} report posted strictly after the logout", late,
                            "<result>Failure</result>");
                        Claim($"the {label} row after the late report", afterLate,
                            "<result>null</result>");
                    }

                    Interleaved("user-cache-first run", Id(22), Id(23), Id(24), sessionFirst: false);
                    Interleaved("session-cache-first run", Id(25), Id(26), Id(27), sessionFirst: true);
                    Console.WriteLine("presence: TB482's held-report order reproduced twice -- the "
                        + "logout underneath answered Success in both runs, the row stayed readable "
                        + "with the region the held report named when the user-cache run read first "
                        + "and when the session-cache run read first, the next logout answered "
                        + "Failure and cleared it in both, and the control report posted strictly "
                        + "after answered Failure and left nothing in both");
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
    /// expired hold changes what the block observes, and the eight Claims each
    /// run makes are what fail. A decorator that threw instead would be swallowed at
    /// 178-182 and answer false, so the hold would look like a refusal.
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
