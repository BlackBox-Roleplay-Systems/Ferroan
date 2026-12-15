// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The grid service suite: the pinned `GridService`, `GridServerPostHandler`
// and `GridInfoHandlers` on a loopback BaseHttpServer over the Null provider
// or MySQL. Every observation is what the pin answers, including where the two
// providers disagree — a hand-built row the Null provider keeps and MySQL
// refuses, and the read-back each provider's cells then answer — so a port
// that answers one provider's shape fails here.
//
// The methods this build serves are the only ones recorded; the `uri` steps
// are not handler observations: each one records the pinned `RegionURI` parse
// of a `NAME` form field by field, because over the wire a name the parser
// refuses and one it accepts with no matching row answer the same
// `result = "null"` document. The clock never reaches a reply: `last_seen` is
// a stored cell the wire does not show, so no step needs the friends suite's
// stamp normalisation.
//
// Q29e added three surfaces to this run. The region lists, the flags and the
// extra features post to `/grid` like every method and land in the per-backend
// fixtures. The six console commands register onto the capturing console
// installed before the service (`CaptureConsole.cs`), and their steps land in
// the per-backend fixtures too — a row the Null provider keeps and MySQL
// refuses throws inside a pin handler there and not here. The grid info
// surface (`/get_grid_info`, `/json_grid_info`, `/get_grid_stats` and the
// root XML-RPC `get_grid_info`) reads config only and answers the same on both
// providers, so its steps land in the backend-independent `gridinfo.json`
// beside them, and both runs write it with the same bytes.

#nullable enable

using System.Collections;
using System.Globalization;
using System.IO.Compression;
using System.Net;
using System.Net.Http.Headers;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Xml;
using MySqlConnector;
using Nini.Config;
using Nwc.XmlRpc;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Framework.ServiceAuth;
using OpenSim.Server.Handlers.Grid;
using OpenSim.Services.Interfaces;

/// One POST per step, and the reply the pin gave.
delegate void PostStep(string label, string body, bool shard = false);

/// One console command line, invoked through the delegate the pinned service
/// registered and recorded as the `Output` calls it wrote.
delegate void ConsoleStep(string label, string[] cmd);

/// One request to the grid info surface (`GridInfoServerInConnector.cs`
/// 44–56's routes), recorded as the pin's server answered it.
delegate void HttpStep(string label, string method, string path);

/// One XML-RPC call posted to the root, recorded canonically: the live
/// server's struct member order changes every process, so the reply is
/// recorded with its members in ordinal key order, the canonicalization
/// `tools/xmlrpc-oracle` and `tools/login-oracle` carry. The body travels as
/// bytes because the gzip steps compress one.
delegate void XmlRpcStep(string label, byte[] body, string contentType, bool gzip);

/// One row the fixture seeds through the store the service holds. The register
/// flow cannot write these rows: a flags cell that is missing or not an
/// integer, a row without an endpoint, a hyperlink.
delegate void SeedStep(string label, RegionData row);

/// One statement the MySQL fixture seeds behind the store, so a replay clears
/// and shapes the same table.
delegate void SqlStep(string label, string statement);

/// One `RegionURI` the recording parses, so a replay compares the port's parse
/// of the same text field by field. This is the parser's own answer rather than
/// a handler's: a `NAME` the parser refuses and one it accepts with no matching
/// row both answer the `result = "null"` document over the wire, and the row
/// asks for cases over each form the parser accepts and refuses.
delegate void UriStep(string label, string name);

static class ServiceMode
{
    /// The realm the MySQL fixture uses. The pin's migration names `regions`,
    /// so the fixture's table follows it once and the run then touches only
    /// its own, leaving the shared `regions` table of the cross-read alone.
    const string Realm = "grid_service";

    /// The nil UUID, and it has to be the real one: `GridService.cs` 283
    /// compares a reservation's `PrincipalID` cell against `UUID.ZeroString`,
    /// and `MySQLRegionData` appends `and ScopeID = ?scopeID` only for a
    /// non-zero scope (63–81 for the name search, 147–164 for the id read,
    /// 166–215 for the overlap box), while `NullRegionData`'s overlap box
    /// (196–214) takes a scope and never filters on it, the file's only other
    /// mention of `ScopeID` being the commented-out debug log at 222. Every
    /// seed row is stored under `UUID.Zero` (the `Row` helper's `ScopeID`), so
    /// a registration carrying any other scope sees none of them on MySQL and
    /// sees all of them on Null. A placeholder here would silently drop the
    /// reservation, authenticate, NoMove and LockedOut branches from the MySQL
    /// recording, and leave the two providers agreeing for the wrong reason.
    const string Nil = "00000000-0000-0000-0000-000000000000";
    const string Scope = "dddddddd-dddd-4000-8000-0000000000f1";
    const string OtherScope = "dddddddd-dddd-4000-8000-0000000000f2";

    /// The estate owner every registration and seed row carries. One constant
    /// because the tailed-owner step splices a tail onto this text: a second
    /// copy of the literal in the step would drift from `Register` and the
    /// splice would match nothing.
    const string Owner = "00000000-0000-4000-8000-0000000000ff";

    static UUID Id(int suffix) => UUID.Parse($"dddddddd-dddd-4000-8000-{suffix:x12}");

    public static int Run(string mode, string action, string pin, uint port, string path)
    {
        // The pin's `ServiceBase.LoadPlugin` resolves the `StorageProvider`
        // with `Assembly.LoadFrom`, which reads a bare name against the
        // current directory; a real server runs from its own bin directory,
        // so this one does too. The fixture path the caller passes is absolute.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        // The providers lower-case names and format integers through the
        // process culture.
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        bool mysql = mode == "service-mysql";
        string ado = "";

        var config = new IniConfigSource();
        IConfig section = config.AddConfig("GridService");
        section.Set("LocalServiceModule", "OpenSim.Services.GridService.dll:GridService");
        section.Set("StorageProvider", mysql ? "OpenSim.Data.MySQL.dll" : "OpenSim.Data.Null.dll");
        if (mysql)
        {
            ado = Environment.GetEnvironmentVariable("FERROAN_REGIONS_ADO_MYSQL") ?? "";
            if (ado.Length == 0)
                throw new InvalidOperationException("missing ADO connection for MySQL (FERROAN_REGIONS_ADO_MYSQL)");
            section.Set("ConnectionString", ado);
            section.Set("Realm", Realm);
        }
        else
        {
            // "!static" keeps this process's own map, so the recording does not
            // depend on what an earlier run in the same process stored.
            section.Set("ConnectionString", "!static");
            // The Null realm needs no isolation of its own, unlike the MySQL
            // run's `grid_service` table above. `NullRegionData` keeps its rows
            // in the instance's own `Dictionary<UUID, RegionData>` and its
            // constructor never reads the realm it is handed — the only other
            // mention of `realm` in the file is the commented-out log at 52 —
            // so naming it `regions`, the value `GridServiceBase.cs` 43 already
            // defaults to, writes no table anywhere. Nothing else can observe
            // it either: `"!static"` sets `m_useStaticInstance = false`
            // (NullRegionData.cs 59–60), so this instance never delegates to
            // the static `Instance`, and the MySQL cross-read is a different
            // provider over a different invocation (Program.cs 12–30 dispatches
            // one mode per run). The Rust replay builds its own map the same
            // way (`NullRegionData::local()`, tests/grid_service.rs 87).
            section.Set("Realm", "regions");
        }
        // The flag composition runs on every registration: a default line,
        // one by region name, and — when the name has no line of its own —
        // one by region id (GridService.cs 375–376). A bad spec would throw
        // inside the pin's `ParseFlags` catch with a null `MainConsole`, an
        // artifact of the oracle rather than of the service, so every line is
        // well formed.
        section.Set("DefaultRegionFlags", "DefaultRegion");
        section.Set("Region_Ferroan", "FallbackRegion");
        // The by-id line the "Id Spec" registration below composes from: that
        // name has no line, so the pin falls through to this one.
        section.Set("Region_" + Id(31).ToString(), "FallbackRegion");

        // The Q29e sections. `SetExtraServiceURLs` (GridService.cs 144–231)
        // reads them at construction into the static extra-features dictionary
        // the `get_grid_extra_features` step answers, and `GridInfoHandlers`
        // reads `[GridInfoService]`, `[Startup]` and `[Hypergrid]` the same way
        // (GridInfoHandlers.cs 92–186). The two runs differ in two places so
        // each fixture records one arm of a two-arm read: `ExportSupported` is
        // set empty here and left absent on MySQL (the pin's `"true"` default),
        // and `[GatekeeperService]`'s alias line exists only on MySQL (the
        // later section overwrites the Hypergrid one). Everything the
        // backend-independent `gridinfo.json` carries is identical across the
        // two.
        //
        // The key order inside each section is the recording's: Nini keeps
        // insertion order, `[GridInfoService]`'s keys enumerate into the grid
        // info document in it, and the ini dump travels in it. The values stay
        // ASCII and quote-free — Nini's own quoting rules are not what these
        // steps measure — but they do carry the characters the REST reply's
        // `SecurityElement.Escape` has a rule for: `<`, `>`, `&`, `"` and `'`.
        IConfig login = config.AddConfig("LoginService");
        login.Set("SearchURL", "http://search.example.com/viewer/search");
        // No trailing slash: the pin trims and appends one (158–166).
        login.Set("MapTileURL", "http://map.example.com/tiles");
        login.Set("DestinationGuide", "http://guide.example.com/");
        login.Set("SRV_HomeURI", "http://login-home.example.com/");

        IConfig startup = config.AddConfig("Startup");
        // Overwritten by the Hypergrid line below: the later section wins.
        startup.Set("GatekeeperURI", "http://startup-gate.example.com:8001/");

        IConfig hypergrid = config.AddConfig("Hypergrid");
        hypergrid.Set("GatekeeperURI", "http://hypergate.example.com:8002/");
        // Three entries: a bare host (port 80), a host with a port, and one
        // `Uri.CheckHostName` refuses (the space makes it Unknown). The split
        // carries no trimming, so an entry with a space reaches the host check
        // as it stands.
        hypergrid.Set("GatekeeperURIAlias", "gate-one.example.com,gate-two.example.com:8080,bad host");
        hypergrid.Set("HomeURI", "http://hg-home.example.com/");
        // The later section wins over the Const line below. The GridNick
        // fall-through needs no Const line, so only GridName carries the first
        // read of the two.
        hypergrid.Set("GridName", "Hypergrid Grid Name");

        IConfig consts = config.AddConfig("Const");
        consts.Set("GridName", "Const Grid Name");

        IConfig gridInfoSection = config.AddConfig("GridInfo");
        // Overwritten by the GridInfoService line below.
        gridInfoSection.Set("gridnick", "Info Grid Nick");
        gridInfoSection.Set("GridStatus", "http://info.example.com/status");

        IConfig gridInfoService = config.AddConfig("GridInfoService");
        // No `DisableStatsEndpoint`: the stats path runs, finds no
        // `[DatabaseService]` section, warns and stays unavailable, which is
        // the 405 `/get_grid_stats` records and the reason the connector still
        // registers the route.
        gridInfoService.Set("login", "http://127.0.0.1:9014/");
        gridInfoService.Set("gridname", "Ferroan <Test> & \"Grid\"");
        gridInfoService.Set("gridnick", "Ferroan's Nick");
        gridInfoService.Set("GridStatus", "http://service.example.com/status");
        gridInfoService.Set("GridStatusRSS", "http://service.example.com/rss");

        if (mysql)
        {
            // The last section of the alias read wins over the Hypergrid one.
            IConfig gatekeeper = config.AddConfig("GatekeeperService");
            gatekeeper.Set("GatekeeperURIAlias", "kg-alias.example.com");
            // The empty `ExportSupported` writes the empty value: this key has
            // no IsNullOrEmpty test above it (203).
            section.Set("ExportSupported", "");
        }

        // The capturing console the pin's constructor registers onto
        // (GridService.cs 92–135), installed before the service so the six
        // commands register into it. `MainConsole.Instance` is a static
        // property defaulting to null, and the registration is gated on it.
        var console = new CaptureConsole();
        MainConsole.Instance = console;

        var service = new ProbeService(config);
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(new GridServerPostHandler(service, ServiceAuth.Create(config, "GridService")));

        // The grid info connector's own registrations
        // (GridInfoServerInConnector.cs 44–56), on the same server: the three
        // REST routes and the XML-RPC method the root dispatch finds.
        // `GridInfoHandlers` is built after the service above, so the second
        // `GridService` its stats path LoadPlugins sees `m_RootInstance` set
        // and registers nothing twice; whether that LoadPlugin resolves the
        // simple type name or answers null, the stats stay unavailable and the
        // recordings below are the same.
        var gridInfo = new GridInfoHandlers(config);
        bool statsDisabled = config.Configs["GridInfoService"].GetBoolean("DisableStatsEndpoint", false);
        server.AddSimpleStreamHandler(new SimpleStreamHandler("/get_grid_info", gridInfo.RestGetGridInfoMethod));
        server.AddSimpleStreamHandler(new SimpleStreamHandler("/json_grid_info", gridInfo.JsonGetGridInfoMethod));
        server.AddXmlRPCHandler("get_grid_info", gridInfo.XmlRpcGridInfoMethod, false);
        if (!statsDisabled)
            server.AddSimpleStreamHandler(new SimpleStreamHandler("/get_grid_stats", gridInfo.RestGridStatsHandler));

        var steps = new List<JsonObject>();
        var gridSteps = new List<JsonObject>();
        using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(10) };

        void Post(string label, string body, bool shard = false)
        {
            using var request = new HttpRequestMessage(HttpMethod.Post, "http://127.0.0.1:" + port + "/grid");
            request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
            if (shard)
                request.Headers.TryAddWithoutValidation("X-SecondLife-Shard", "fixture");
            using var response = client.Send(request);
            byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
            steps.Add(new JsonObject
            {
                ["label"] = label,
                ["kind"] = "post",
                ["route"] = "/grid",
                ["body"] = body,
                ["shard"] = shard,
                ["status"] = (int)response.StatusCode,
                ["contentType"] = response.Content.Headers.ContentType?.ToString() ?? "",
                ["reply"] = Convert.ToHexStringLower(reply),
            });
        }

        void Seed(string label, RegionData row)
        {
            // Every cell the suite writes is a string; the replay reads them
            // back as strings, so a cell that is not one would fail there.
            var data = new JsonObject();
            foreach (var (key, value) in row.Data)
                data[key] = JsonValue.Create(value);
            var step = new JsonObject
            {
                ["label"] = label,
                ["kind"] = "seed",
                ["id"] = row.RegionID.ToString(),
                ["scope"] = row.ScopeID.ToString(),
                ["name"] = row.RegionName,
                ["x"] = row.posX,
                ["y"] = row.posY,
                ["sizeX"] = row.sizeX,
                ["sizeY"] = row.sizeY,
                ["data"] = data,
            };
            try
            {
                step["result"] = service.Regions.Store(row);
            }
            catch (Exception e)
            {
                step["result"] = e.GetType().Name;
            }
            steps.Add(step);
        }

        void Sql(string label, string statement)
        {
            steps.Add(new JsonObject { ["label"] = label, ["kind"] = "sql", ["sql"] = statement });
        }

        void Form(string label, string name)
        {
            var step = new JsonObject { ["label"] = label, ["kind"] = "uri", ["name"] = name };
            try
            {
                var uri = new RegionURI(name);
                step["valid"] = uri.IsValid;
                step["flags"] = (int)uri.Flags;
                step["schema"] = uri.Schema;
                step["host"] = uri.Host;
                step["port"] = uri.Port;
                step["regionName"] = uri.RegionName;
                // The username and not the password. `HasUserPass` is a bit of
                // `flags`, so the parse is recorded without a credential in the
                // fixture: AGENTS.md section 4 keeps passwords and grid
                // credentials out of Git, and a synthetic one in a committed
                // fixture is the shape that rule is about.
                step["username"] = uri.Username;
                step["x"] = uri.X;
                step["y"] = uri.Y;
                step["z"] = uri.Z;
                step["hostUrl"] = uri.HostUrl;
                step["regionHostPortSpaceName"] = uri.RegionHostPortSpaceName;
                step["isLocalGrid"] = uri.IsLocalGrid;
            }
            catch (Exception error)
            {
                step["threw"] = error.GetType().Name;
            }
            steps.Add(step);
        }

        void ConsoleCmd(string label, string[] cmd)
        {
            int before = console.Outputs.Count;
            string? threw = null;
            try
            {
                console.Invoke(cmd);
            }
            catch (Exception error)
            {
                // The pin's dispatcher does not catch a handler's exception
                // (CommandConsole.cs 489–493, RemoteConsole.cs 317): it escapes
                // to the HTTP layer. The recording names it and keeps the
                // output written before it — Ferroan's console closure cannot
                // throw, and answers exactly those rows (docs/found/Q29e.md).
                threw = error.GetType().Name;
            }
            var step = new JsonObject
            {
                ["label"] = label,
                ["kind"] = "console",
                ["cmd"] = new JsonArray(cmd.Select(word => JsonValue.Create(word)).ToArray()),
            };
            step["outputs"] = new JsonArray(
                console.Outputs.Skip(before).Select(text => JsonValue.Create(text)).ToArray());
            if (threw != null)
                step["threw"] = threw;
            steps.Add(step);
        }

        // The grid info surface records over a raw socket, not `HttpClient`: a
        // .NET client re-renders every header it parses, and
        // `MediaTypeHeaderValue.ToString()` writes `text/html; charset=UTF-8`
        // with a space the server never sent. The pin's own server writes
        // `Content-Type: {m_contentType ?? DefaultContentType}`
        // (`OSHttpServer/HttpResponse.cs` 262) with `DefaultContentType` of
        // `text/html;charset=UTF-8` (10), no space, and the replay in
        // `crates/ferroan-robust/tests/grid_info.rs` exchanges over a raw
        // socket too, so both sides of the comparison carry the wire bytes.
        // Every response here carries `Connection: close` — the REST handlers
        // set `KeepAlive = false` (`GridInfoHandlers.cs` 208, 252, 332) and
        // the root dispatch answers the same — so the exchange ends at end of
        // stream, with the receive timeout as the guard if one ever does not.
        (int status, string contentType, string connection, string cors, byte[] body) RawExchange(
            string method, string path, (string Name, string Value)[] requestHeaders, byte[] requestBody)
        {
            var request = new StringBuilder();
            request.Append(method).Append(' ').Append(path).Append(" HTTP/1.1\r\n");
            request.Append("Host: 127.0.0.1:").Append(port).Append("\r\n");
            request.Append("Connection: close\r\n");
            foreach (var (name, value) in requestHeaders)
                request.Append(name).Append(": ").Append(value).Append("\r\n");
            if (requestBody.Length > 0)
                request.Append("Content-Length: ").Append(requestBody.Length).Append("\r\n");
            request.Append("\r\n");

            using var socket = new TcpClient();
            socket.SendTimeout = 15000;
            socket.ReceiveTimeout = 15000;
            socket.Connect("127.0.0.1", (int)port);
            using var stream = socket.GetStream();
            stream.Write(Encoding.UTF8.GetBytes(request.ToString()));
            if (requestBody.Length > 0)
                stream.Write(requestBody);
            using var raw = new MemoryStream();
            stream.CopyTo(raw);

            // Split the head from the body and read the headers the fixture
            // carries, each value trimmed the way the replay trims it.
            byte[] buffer = raw.GetBuffer();
            int length = (int)raw.Length;
            int split = -1;
            for (var i = 0; i + 3 < length; i++)
            {
                if (buffer[i] == (byte)'\r' && buffer[i + 1] == (byte)'\n'
                    && buffer[i + 2] == (byte)'\r' && buffer[i + 3] == (byte)'\n')
                {
                    split = i;
                    break;
                }
            }
            if (split < 0)
                throw new InvalidDataException("the reply carried no head");
            string head = Encoding.ASCII.GetString(buffer, 0, split);
            byte[] body = buffer[(split + 4)..length];
            string[] lines = head.Split("\r\n");
            string[] statusLine = lines[0].Split(' ');
            if (statusLine.Length < 2 || !int.TryParse(statusLine[1], out int status))
                throw new InvalidDataException("the reply carried no status line: " + lines[0]);
            string Header(string name) => lines
                .Skip(1)
                .Select(line => line.Split(':', 2))
                .Where(parts => parts.Length == 2
                    && string.Equals(parts[0].Trim(), name, StringComparison.OrdinalIgnoreCase))
                .Select(parts => parts[1].Trim())
                .FirstOrDefault() ?? "";
            return (status, Header("Content-Type"), Header("Connection"),
                Header("Access-Control-Allow-Origin"), body);
        }

        void Http(string label, string method, string path)
        {
            var (status, contentType, connection, _, reply) =
                RawExchange(method, path, Array.Empty<(string, string)>(), Array.Empty<byte>());
            gridSteps.Add(new JsonObject
            {
                ["label"] = label,
                ["kind"] = "http",
                ["method"] = method,
                ["path"] = path,
                ["status"] = status,
                ["contentType"] = contentType,
                ["connection"] = connection,
                ["reply"] = Convert.ToHexStringLower(reply),
            });
        }

        void XmlRpc(string label, byte[] body, string contentType, bool gzip)
        {
            var requestHeaders = new List<(string, string)> { ("Content-Type", contentType) };
            if (gzip)
                requestHeaders.Add(("Content-Encoding", "gzip"));
            var (status, responseContentType, connection, cors, reply) =
                RawExchange("POST", "/", requestHeaders.ToArray(), body);
            var step = new JsonObject
            {
                ["label"] = label,
                ["kind"] = "xmlrpc",
                ["path"] = "/",
                ["body"] = Convert.ToHexStringLower(body),
                ["requestContentType"] = contentType,
                ["gzip"] = gzip,
                ["status"] = status,
                ["contentType"] = responseContentType,
                ["connection"] = connection,
                ["cors"] = cors,
            };
            // The reply's struct members arrive in the runtime's per-process
            // order, so what the fixture carries is the canonicalization:
            // members in ordinal key order through the pin's own serializer.
            // A body that does not deserialize — the 404s — is recorded as
            // sent, and the step says which of the two it carries.
            step["normalized"] = false;
            byte[] recorded = reply;
            try
            {
                recorded = CanonicalResponse(reply);
                step["normalized"] = true;
            }
            catch (Exception)
            {
                // left raw
            }
            step["reply"] = Convert.ToHexStringLower(recorded);
            gridSteps.Add(step);
        }

        if (mysql)
        {
            // The service constructor above ran the pin's `GridStore`
            // migration, which created and upgraded `regions`; the fixture's
            // table follows it once and is empty before the steps seed it.
            // The pin's `Store` swallows a failed statement and answers false,
            // so a seed against a table that does not exist would record false
            // for every row. A replay runs the same two statements, so it
            // starts from the same empty table.
            var create = "CREATE TABLE IF NOT EXISTS `" + Realm + "` LIKE `regions`";
            var clear = "DELETE FROM `" + Realm + "`";
            using (var connection = new MySqlConnection(ado))
            {
                connection.Open();
                foreach (var statement in new[] { create, clear })
                {
                    using var command = new MySqlCommand(statement, connection);
                    command.ExecuteNonQuery();
                }
            }
            Sql("create the realm table", create);
            Sql("clear the realm table", clear);
        }

        server.Start(false, false);
        try
        {
            Steps(Post, Seed, Form, ConsoleCmd, service);
            GridInfoSteps(Http, XmlRpc);
        }
        finally
        {
            server.Stop();
        }

        // The realm and the behavior keys the Rust replay reads back, so the
        // replay builds the same settings the pin ran with and a change to the
        // ini here fails the replay instead of drifting beside it. The flag
        // lines travel as one dictionary: the replay collects every top-level
        // `Region_` key, and a by-id line's key is not a C# identifier.
        var configLines = new Dictionary<string, string>
        {
            ["DeleteOnUnregister"] = section.Get("DeleteOnUnregister", "true"),
            ["AllowDuplicateNames"] = section.Get("AllowDuplicateNames", "false"),
            ["DefaultRegionFlags"] = section.Get("DefaultRegionFlags", ""),
            ["Region_Ferroan"] = section.Get("Region_Ferroan", ""),
            ["Region_" + Id(31).ToString()] = section.Get("Region_" + Id(31).ToString(), ""),
        };
        // Every (section, key, value) the run read, in Nini's insertion order,
        // so the replay builds the same `Config` the extra-features builder ran
        // on. The connection string stays out: it carries the MySQL password,
        // and no fixture may (AGENTS.md section 4). Nothing the replay builds
        // from the dump reads it.
        var ini = DumpIni(config, null);
        // The six console registrations the pin's constructor made
        // (GridService.cs 92–135), in registration order: the words, the
        // module, the shared flag and the three help strings. The replay
        // compares the build's command table against these rather than
        // against a copy of itself, and the help XML it rebuilds from them
        // is the shape CommandConsole.ProcessTreeLevel renders.
        var consoleCommands = new List<JsonObject>();
        foreach (CaptureCommand registration in console.Registrations)
        {
            consoleCommands.Add(new JsonObject
            {
                ["module"] = registration.Module,
                ["shared"] = registration.Shared,
                ["command"] = registration.Command,
                ["help"] = registration.Help,
                ["longHelp"] = registration.LongHelp,
                ["description"] = registration.DescriptiveHelp,
            });
        }
        var json = JsonSerializer.Serialize(
            new
            {
                pin,
                backend = mysql ? "mysql" : "null",
                suite = "grid",
                realm = mysql ? Realm : "regions",
                config = configLines,
                ini,
                consoleCommands,
                steps,
            },
            new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" }) + "\n";
        if (action == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else if (File.ReadAllText(path) != json)
        {
            Console.Error.WriteLine("grid service observations differ");
            return 1;
        }

        // The grid info fixture: backend-independent, so both runs write the
        // same bytes and either one's verify compares against the other's
        // generation. Its ini dump carries the three sections the surface
        // reads — the mode-dependent sections would make the two files differ.
        var gridInfoPath = Path.Combine(Path.GetDirectoryName(path)!, "gridinfo.json");
        var gridInfoJson = JsonSerializer.Serialize(
            new
            {
                pin,
                suite = "grid-info",
                ini = DumpIni(config, ["GridInfoService", "Startup", "Hypergrid"]),
                steps = gridSteps,
            },
            new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" }) + "\n";
        if (action == "generate")
        {
            File.WriteAllText(gridInfoPath, gridInfoJson);
        }
        else if (File.ReadAllText(gridInfoPath) != gridInfoJson)
        {
            Console.Error.WriteLine("grid info observations differ");
            return 1;
        }

        Console.WriteLine("grid service: " + steps.Count + " steps recorded on " + (mysql ? "MySQL" : "Null")
            + ", grid info: " + gridSteps.Count + " steps");
        return 0;
    }

    /// Every (section, key, value) triple of the config in Nini's insertion
    /// order, as JSON arrays of three strings, or — when `only` names sections
    /// — only those, in the order `only` lists them.
    static JsonArray DumpIni(IConfigSource config, string[]? only)
    {
        var ini = new JsonArray();
        var sections = only is null
            ? config.Configs.Cast<IConfig>().ToList()
            : only.Select(name => config.Configs[name]).Where(cfg => cfg is not null).Cast<IConfig>().ToList();
        foreach (IConfig cfg in sections)
        {
            foreach (string key in cfg.GetKeys())
            {
                if (key == "ConnectionString")
                    continue;
                ini.Add(new JsonArray
                {
                    JsonValue.Create(cfg.Name),
                    JsonValue.Create(key),
                    JsonValue.Create(cfg.Get(key, "")),
                });
            }
        }
        return ini;
    }

    static void Steps(PostStep post, SeedStep seed, UriStep form, ConsoleStep console, ProbeService service)
    {
        var ferroan = Id(1);
        var east = Id(2);
        var north = Id(3);
        var plain = Id(8);
        var probe = Id(19);

        // The rows the register flow cannot write. On Null every seed is kept;
        // on MySQL the two malformed flags rows are refused by the int column
        // and the row without an endpoint keeps a NULL cell, so the steps below
        // record each provider's own answer.
        seed("seed the reserved row", Row(Id(11), "Reserved Zone", 4352, 4608, "128",
            ("PrincipalID", Nil)));
        seed("seed the auth reservation", Row(Id(12), "Auth Hold", 4352, 4864, "128",
            ("PrincipalID", "6ba7b810-9dad-11d1-80b4-00c04fd430c8")));
        seed("seed the authenticate row", Row(Id(13), "Authenticate", 4352, 5120, "256"));
        seed("seed the persistent row", Row(Id(14), "Persistent Keep", 4352, 5376, "20"));
        seed("seed the row without a flags cell", Row(Id(15), "No Flags Cell", 16640, 16384, null));
        seed("seed the row with bad flags", Row(Id(16), "Bad Flags", 16384, 16640, "abc"));
        seed("seed the hyperlink", Row(Id(17), "West Link", 7936, 7936, "512"));
        seed("seed the NoMove row", Row(Id(21), "No Move", 36864, 8192, "64"));
        seed("seed the LockedOut row", Row(Id(22), "Locked Out", 36864, 8448, "32"));
        seed("seed the row without a server port", Row(Id(23), "No Endpoint", 40960, 12288, "4",
            ("serverPort", null)));

        // The lookups first, while the table holds only the seeds.
        post("neighbours of nobody", "METHOD=get_neighbours&REGIONID=" + Id(240));
        post("no method", "uuid=" + ferroan);
        post("unknown method", "METHOD=nope&REGIONID=" + ferroan);
        post("a list where the method belongs", "METHOD[]=" + "register");

        // The registrations, in the order the fixtures read them back.
        post("register Ferroan", Register(ferroan, "Ferroan", 8192, 8192));
        post("read back Ferroan", "METHOD=get_region_by_uuid&REGIONID=" + ferroan);
        post("register Ferroan East", Register(east, "Ferroan East", 8448, 8192));
        post("register Ferroan North", Register(north, "Ferroan North", 8192, 8448));
        post("read back Ferroan East", "METHOD=get_region_by_uuid&REGIONID=" + east);
        post("read a braced region id", "METHOD=get_region_by_uuid&REGIONID={" + ferroan + "}");
        post("read an uppercase region id", "METHOD=get_region_by_uuid&REGIONID=" + east.ToString().ToUpperInvariant());
        post("register Plain Zone", Register(plain, "Plain Zone", 12288, 12288));
        post("position lookup inside Plain Zone", "METHOD=get_region_by_position&X=12300&Y=12300");
        post("position lookup on the corner", "METHOD=get_region_by_position&X=12288&Y=12288");
        post("position lookup outside", "METHOD=get_region_by_position&X=12032&Y=12032");
        post("position lookup with junk", "METHOD=get_region_by_position&X=abc&Y=99999");
        post("register Probe", Register(probe, "Probe", 16384, 16384));

        // The neighbours of the probe: on Null the malformed rows sit in the
        // box and the pin's `Convert.ToInt32` throws for the whole answer; on
        // MySQL neither row exists and the box answers null.
        post("neighbours of Probe", "METHOD=get_neighbours&REGIONID=" + probe);
        post("neighbours of Ferroan", "METHOD=get_neighbours&REGIONID=" + ferroan);

        // The version check: the ranges overlap only at 1.
        post("register with no versions", Register(Id(4), "No Versions", 20480, 8192, versions: ""));
        post("register versions 0 to 2", Register(Id(4), "No Versions", 20480, 8192, versions: "VERSIONMIN=0&VERSIONMAX=2"));
        post("register versions -1 to 9", Register(Id(5), "Wide Versions", 20480, 8448, versions: "VERSIONMIN=-1&VERSIONMAX=9"));
        post("register versions 2 to 2", Register(Id(6), "Future Versions", 20480, 8704, versions: "VERSIONMIN=2&VERSIONMAX=2"));
        post("register versions 0 to 0", Register(Id(7), "Old Versions", 20480, 8960, versions: "VERSIONMIN=0&VERSIONMAX=0"));
        post("register versions 1 to 0", Register(Id(9), "Reversed Versions", 20480, 9216, versions: "VERSIONMIN=1&VERSIONMAX=0"));
        post("register versions x to x", Register(Id(10), "Junk Versions", 20480, 9472, versions: "VERSIONMIN=x&VERSIONMAX=x"));

        // The refusals, in the pin's order.
        post("register the zero uuid", Register(UUID.Zero, "Zero", 24576, 8192));
        post("register at the reserved Y", Register(Id(241), "Reserved Y", 24576, 4096));
        post("register over an existing region", Register(Id(242), "Overlap", 8192, 8192));
        post("register a duplicate name", Register(Id(243), "Ferroan", 45056, 8192));
        post("register a NoMove row elsewhere", Register(Id(21), "No Move", 37120, 8192));
        post("register a LockedOut row elsewhere", Register(Id(22), "Locked Out", 37120, 8448));
        post("register the reserved row's own id", Register(Id(11), "Reserved Zone", 4352, 4608));
        post("register the auth reservation's own id", Register(Id(12), "Auth Hold", 4352, 4864));
        post("register the authenticate row's own id", Register(Id(13), "Authenticate", 4352, 5120));

        // The constructor's refusals answer the communication failure; the
        // endpoint's null answers the bare document past it.
        var braced = Id(140);
        post("register a braced uuid", Splice(Register(braced, "Braced", 28672, 8192), "uuid=" + braced, "uuid={" + braced + "}"));
        post("register a comma locX", Splice(Register(Id(141), "Comma", 28672, 8192), "locX=28672", "locX=1,024"));
        post("register an overflowing locX", Splice(Register(Id(142), "Overflow", 28672, 8192), "locX=28672", "locX=9999999999"));
        post("register an out-of-range access", Splice(Register(Id(143), "Access", 28672, 8192), "access=13", "access=256"));
        post("register without a uuid key", Splice(Register(Id(144), "No Id", 28672, 8192), "uuid=" + Id(144) + "&", ""));
        post("register without a server port", Splice(Register(Id(244), "No Port", 45056, 8448), "&serverPort=8002", ""));

        // The constructor's tail, the other half of the rule above. `new UUID`
        // (IGridService.cs 329, 397) reads nothing past the 36- or 32-character
        // body, so a tab after a valid uuid constructs it and the stored row
        // carries the body alone; `UUID.TryParse`, which the two texture keys
        // use (387–391) and which a wrong port would use here, answers false for
        // the same text and the registration would then answer the communication
        // failure. The read-backs are what pin the tail as dropped rather than
        // stored. Neither position nor name reaches a later step's overlap box,
        // name search or move read.
        var tailed = Id(150);
        post("register a tailed uuid",
            Splice(Register(tailed, "Tail Id", 28672, 8704), "uuid=" + tailed,
                "uuid=" + tailed + "%09"));
        post("read back the tailed uuid", "METHOD=get_region_by_uuid&REGIONID=" + tailed);
        post("register a tailed owner uuid",
            Splice(Register(Id(151), "Tail Owner", 28672, 8960), "owner_uuid=" + Owner,
                "owner_uuid=" + Owner + "%09"));
        post("read back the tailed owner uuid", "METHOD=get_region_by_uuid&REGIONID=" + Id(151));

        // The `sizeY` else-branch (TB303): the request's sizeX is dropped and
        // sizeY stays zero.
        post("register without a sizeY", Splice(Splice(Register(Id(49), "No Size Y", 40960, 8192), "&sizeY=256", ""), "sizeX=256", "sizeX=512"));
        post("read back the TB303 region", "METHOD=get_region_by_uuid&REGIONID=" + Id(49));

        // A Token with no value reads as the empty string, as the pin's
        // parser writes it.
        post("register with an empty Token", Register(Id(50), "Empty Token", 40960, 8448, token: "Token"));
        post("read back the empty Token", "METHOD=get_region_by_uuid&REGIONID=" + Id(50));

        // The by-id flag line (GridService.cs 375–376): "Id Spec" has no
        // `Region_<name>` line, so the composition falls through to the
        // `Region_<id>` line the ini sets and composes 1 | 2 | 4 = 7. No step
        // after this one reads the position or enumerates the table, so the
        // row cannot perturb them.
        post("register the by-id spec", Register(Id(31), "Id Spec", 28672, 12288));
        post("read back the by-id spec", "METHOD=get_region_by_uuid&REGIONID=" + Id(31));

        // The move: the same id elsewhere deletes the old row and stores the
        // new one with the composed flags.
        post("move Ferroan elsewhere", Register(ferroan, "Ferroan", 32768, 8192));
        post("read back the moved region", "METHOD=get_region_by_uuid&REGIONID=" + ferroan);
        post("position lookup after the move", "METHOD=get_region_by_position&X=32800&Y=8300");

        // A scope the zero scope reads and another scope does not.
        post("register under a scope", Register(Id(65), "Scoped", 45056, 8704, scope: Scope));
        post("read the scoped region under the zero scope", "METHOD=get_region_by_uuid&REGIONID=" + Id(65));
        post("read the scoped region under another scope", "METHOD=get_region_by_uuid&REGIONID=" + Id(65) + "&SCOPEID=" + OtherScope);
        post("deregister the scoped region", "METHOD=deregister&REGIONID=" + Id(65));
        post("read back the deregistered region", "METHOD=get_region_by_uuid&REGIONID=" + Id(65));

        // The same position as a seed row, taken under a scope the seed row is
        // not stored in. `NullRegionData`'s overlap search never reads the scope
        // (196–214) and so refuses the take; `MySQLRegionData` appends
        // `and ScopeID = ?scopeID` for a non-zero scope (166–215), sees no row,
        // and registers. The two answers are each provider's own and the
        // recording keeps both, which is what makes the scope clause observable
        // on MySQL instead of assumed from it: with every registration carrying
        // the zero scope, as the fixtures above do, a store that dropped the
        // clause would record the same answers. The row this writes on MySQL is
        // read under both scopes and reaches no later step's box, name search or
        // move read.
        post("register over a zero-scope row under a scope", Register(Id(66), "Scoped Take", 4352, 5376, scope: Scope));
        post("read the scoped take under the zero scope", "METHOD=get_region_by_uuid&REGIONID=" + Id(66));
        post("read the scoped take under another scope", "METHOD=get_region_by_uuid&REGIONID=" + Id(66) + "&SCOPEID=" + OtherScope);

        // The deregistrations.
        post("deregister nobody", "METHOD=deregister&REGIONID=" + Id(240));
        post("deregister with no region id", "METHOD=deregister");
        post("deregister the row without a flags cell", "METHOD=deregister&REGIONID=" + Id(15));
        post("deregister the persistent row", "METHOD=deregister&REGIONID=" + Id(14));
        post("read back the persistent row", "METHOD=get_region_by_uuid&REGIONID=" + Id(14));
        post("deregister Ferroan North", "METHOD=deregister&REGIONID=" + north);
        post("read back Ferroan North", "METHOD=get_region_by_uuid&REGIONID=" + north);

        // The rows whose read-back differs by provider: the one without a
        // flags cell throws on Null where MySQL refused the row, and the one
        // without an endpoint keeps a null cell MySQL's reader carries as null
        // — a stored NULL reads as zero there, where Null's missing key leaves
        // the endpoint null and the document throws.
        post("read the row without a flags cell", "METHOD=get_region_by_uuid&REGIONID=" + Id(15));
        post("read the row with bad flags", "METHOD=get_region_by_uuid&REGIONID=" + Id(16));
        post("read the row without a server port", "METHOD=get_region_by_uuid&REGIONID=" + Id(23));

        // The `RegionURI` forms (P1.6d). Each one is the parser's own answer,
        // recorded field by field, because over the wire a `NAME` the parser
        // refuses and one it accepts with no matching row both answer the
        // `result = "null"` document. The table covers the schema words
        // `RegionURI.cs` 143–160 accepts and its `default: return`, the
        // alternate separators at 34–40, the port cap at 193–194, the
        // coordinates at 271 and 278, the escapes at 225, 245 and 284 and the
        // forbidden characters at 296, and the four early returns at 110, 118,
        // 124 and 128.
        //
        // Two of them end in the schema separator (`http://` and `probe://`),
        // which is where `osUTF8Slice.IndexOf(byte[])` misses its own match:
        // the loop runs `i < m_len - otherlen` and not `<=`, so a separator at
        // the very end of the text is never compared (TB343). Those two cannot
        // tell the miss from a correct scan, because the guard at 131 answers
        // the same cleared flags either way; `://` and `probe|!!` below do.
        //
        // No form carries a password. `HasUserPass` is a bit of `flags`, so the
        // parse is recorded from the user-only and empty-password forms; a
        // credential's text stays out of a committed fixture (AGENTS.md §4).
        form("an empty name", "");
        form("a whitespace name", "   ");
        form("a name starting with a dot", ".Ferroan");
        form("a bare schema separator", "http://");
        form("a name ending in a separator", "probe://");
        form("an https name ending in a separator", "https://");
        // The two forms that tell `IndexOf(byte[])`'s short-by-one scan
        // (`OSUTF8Slice.cs` 1143, `i < m_len - otherlen`) from a correct one. A
        // name ending in `://` cannot: the guard at 131 answers the same
        // cleared flags either way, because the separator is then three bytes
        // from the end and `input.Length < indx + 4` holds. These two do not.
        // `://` alone finds no separator, reads `:` as a region name — a
        // forbidden character in the *first* position is allowed (296) — and is
        // then cleared by the zero-length coordinate run at 322; a scan that
        // finds it answers `indx == 0` at 123 and leaves the name empty.
        // `probe|!!` finds no alternate separator, keeps `|!!` as a region name
        // and answers valid; a scan that finds it is cleared at 131.
        form("a name that is only a schema separator", "://");
        form("a name ending in the alternate schema separator", "probe|!!");
        form("an unknown schema", "ftp://probe.example.com/Ferroan");
        form("a schema word alone", "http");
        form("a forbidden character in the name", "probe.example.com/Fer,roan");
        form("a port past the cap", "probe.example.com:70000/Ferroan");
        // The port accumulator (180-195) is an unchecked C# `int` and the pin
        // sets no `CheckForOverflowUnderflow`, so a digit run long enough wraps.
        // The wrapped value is what the `tmpport > 64 * 1024` test at 193 then
        // answers against, so the wrap is observable in the recorded `port`:
        // 4294967297 is 2^32 + 1, which accumulates to 1 and passes the cap
        // rather than being refused by it. `a port past the cap` above cannot
        // see this — five digits never leave the range — and neither can any
        // other recorded form.
        form("a port whose digit run wraps", "probe.example.com:4294967297/Ferroan");
        form("a bare region name", "Ferroan");
        form("a bare region name in lower case", "ferroan");
        form("a bare region name with a space", "Ferroan East");
        form("a bare region name with an underscore", "Ferroan_East");
        form("a bare region name with a percent escape", "Ferroan%20East");
        form("a bare region name with a plus", "Ferroan+East");
        form("a bare region name with coordinates", "Ferroan/128/128/2");
        form("a bare region name with parenthesised coordinates", "Ferroan(128)(128)(2)");
        // The coordinate accumulators wrap the same way — 310-327 for the `/`
        // grammar and 398-412 for the `(,)` one — and Z's `sig * tmp` (379 and
        // 468) overflows on its own: -2147483648 accumulates to `int.MinValue`,
        // and multiplying that by the sign the scan already read answers
        // `int.MinValue` again rather than the positive value a checked build
        // would raise on. These three record what the pin answers for each, so a
        // checked accumulator fails the replay instead of wrapping silently: the
        // X form kills the shared digit walk, and the two Z forms kill the sign
        // multiply in each of the two grammars. The parenthesised form is one
        // `(x,y,z)` group and not three — the window ends at the first `)` (388)
        // — which is why `a bare region name with parenthesised coordinates`
        // above records `x` 128 with `y` and `z` left at their 127 and 2.
        form("an x coordinate whose digit run wraps", "Ferroan/4294967297/128/2");
        form("a z coordinate whose sign multiply overflows", "Ferroan/128/128/-2147483648");
        form(
            "a parenthesised z coordinate whose sign multiply overflows",
            "Ferroan(128,128,-2147483648)"
        );
        // The two forms that run the Z scan's sign read (360 and 449) off the
        // end of the window. `osUTF8Slice`'s indexer clamps rather than throwing
        // (`OSUTF8Slice.cs` 127–149), so the read answers the byte before the
        // window — a digit of `Y` here, never `-` — and the zero-length run then
        // takes the `indx2 == 0` refusal at 374 and 463, which clears the flags
        // word the region name was recorded under.
        form("a trailing slash after the coordinates", "Ferroan/128/128/");
        form("a trailing comma after the coordinates", "Ferroan(128,128,)");
        form("a host with no region name", "probe.example.com");
        form("a host and a name", "probe.example.com/Ferroan");
        form("an http host and a name", "http://probe.example.com/Ferroan");
        form("an https host and a name", "https://probe.example.com/Ferroan");
        form("an uppercase schema", "HTTP://probe.example.com/Ferroan");
        // The pin lower-cases twice, and each read needs a form that changes
        // something or the recording cannot see it dropped. `an uppercase
        // schema` above covers the schema read at 136: without it the slice
        // still reads `HTTP`, the switch at 144 falls to `default`, and the
        // parse answers invalid. The host read at 252 had no form, because every
        // other recorded host is already lower case. The runtime does not refuse
        // an upper-case host either — these two record `valid` true and flags 34
        // — so the recorded `host` text is the one observable difference, and
        // that is all these two carry: each answers the same document as
        // `a host and a name` and `an http host and a name` above.
        form("a host in upper case", "PROBE.EXAMPLE.COM/Ferroan");
        form("an upper-case schema and an upper-case host", "HTTP://PROBE.EXAMPLE.COM/Ferroan");
        form("an hg schema", "hg://probe.example.com/Ferroan");
        form("a hop schema", "hop://probe.example.com/Ferroan");
        form("a surl schema", "surl://probe.example.com/Ferroan");
        form("an x-grid-info schema", "x-grid-info://probe.example.com/Ferroan");
        form("a host with a port", "http://probe.example.com:8080/Ferroan");
        form("a host with port 80", "http://probe.example.com:80/Ferroan");
        form("an IPv4 host", "http://127.0.0.1/Ferroan");
        form("an IPv6 host", "http://[::1]/Ferroan");
        // The host the wire steps below use: `ResolveDNS` refuses it
        // without a DNS query (Util.cs 1783–1788), so the reply is the
        // same on every machine.
        form("a host that never resolves", "http://0.0.0.0/Ferroan");
        form("a host only", "http://probe.example.com");
        form("a host and coordinates", "http://probe.example.com/Ferroan/128/128/2");
        form("a host and parenthesised coordinates", "http://probe.example.com/Ferroan(128)(128)(2)");
        form("a host with a user name", "http://probe@probe.example.com/Ferroan");
        form("a host with an empty password", "http://probe:@probe.example.com/Ferroan");
        form("the alternate schema separator", "probe.example.com|!!Ferroan");
        form("the alternate name separator with a plus", "probe.example.com:+Ferroan");
        form("the alternate port separator", "probe.example.com:|Ferroan");
        form("an escaped region name", "http://probe.example.com/Ferr%6fan");
        form("a region name with a plus escape", "http://probe.example.com/Ferroan+East");
        // The escapes that do not decode. `Uri.UnescapeDataString` runs in
        // `UnescapeAll` mode — "just unescape everything, leave bad escaped
        // sequences as is" (`UriEnumTypes.cs` 92 at dotnet/runtime `v10.0.15`)
        // — so a run whose bytes are not valid UTF-8 stays the text that wrote
        // it (`PercentEncodingHelper.cs` 12 decodes the run through
        // `Rune.DecodeFromUtf8` and appends the original escapes for the bytes
        // it cannot), and a `%` whose hex digits are not stays too
        // (`UriHelper.cs` 380, via `UriExt.cs` 574). An escape that decodes to
        // a reserved character is decoded like any other and then meets the
        // `Replace('+', ' ')` at 245–251 and 284–290, so `%2B` answers a space
        // and `%25` answers the character itself. These eight forms record that
        // answer from the pin's own runtime instead of from a hand-written
        // table, on all three unescape sites — the region name (284), the host
        // (245) and the user name (225) — so a port that replaced the invalid
        // bytes with U+FFFD, that dropped them, or that kept a legacy mode's
        // reserved set escaped fails the replay.
        form("a region name with an undecodable escape run", "Ferr%FFoan");
        form("a region name with a valid run and an invalid escape", "%C3%A9%zz");
        form("a region name with a code point split at the end", "Ferroan%E0%A4%A");
        form("a region name mixing a valid and an undecodable escape", "caf%C3%A9%FF");
        form("a region name with a reserved-character escape", "Ferroan%25East");
        form("a region name with an escaped plus", "Ferroan%2BEast");
        form("a host with an undecodable escape run", "http://probe%FF.example.com/Ferroan");
        form("a user name with an undecodable escape run", "http://us%FFer@probe.example.com/Ferroan");

        // The three handlers (GridServerPostHandler.cs 323–412) over the same
        // rows the registrations above left. `get_region_by_name` and
        // `get_localregion_by_name` read `NAME` with a type test, so the
        // repeated-key step answers `result = "null"` rather than reaching the
        // service with the list's type name; `get_regions_by_name` reads it
        // with `ToString()`, so the same body reaches the service as that text.
        // A host-bearing `NAME` answers as C# answers a non-local host with
        // hypergrid map search off: null from the two single lookups and an
        // empty list from the third (GridService.cs 566, 603 and 688).
        //
        // The host is `0.0.0.0` and not a name or an address that resolves.
        // The pin calls `uri.ResolveDNS()` first (543, 601 and 642), which is
        // `Util.GetHostFromDNS` (`Util.cs` 1774–1800): a name it cannot resolve
        // answers null and the lookup above is the answer, but an address it can
        // resolve reaches `m_HypergridLinker.IsLocalGrid`, and what that answers
        // here is a property of this oracle's incomplete hypergrid setup rather
        // than of the pin — `127.0.0.1` recorded the bare Failure document on
        // this host. `0.0.0.0` is the one address `GetHostFromDNS` refuses
        // without a DNS query at all (1783–1788), so the step records the same
        // answer on every machine. A resolvable host stays in the `uri` steps,
        // which construct the URI and perform no lookup.
        post("region by a bare name", "METHOD=get_region_by_name&NAME=Ferroan");
        post("region by a bare name in another case", "METHOD=get_region_by_name&NAME=ferroan");
        post("region by a name with a host", "METHOD=get_region_by_name&NAME=http://0.0.0.0/Ferroan");
        post("region by a local form", "METHOD=get_localregion_by_name&NAME=Ferroan");
        post("local region by a name with a host", "METHOD=get_localregion_by_name&NAME=http://0.0.0.0/Ferroan");
        post("region by a refused name", "METHOD=get_region_by_name&NAME=.Ferroan");
        post("region by a name that matches nothing", "METHOD=get_region_by_name&NAME=Nobody Here");
        post("region by no name", "METHOD=get_region_by_name");
        post("region by a name that is not a string", "METHOD=get_region_by_name&NAME[]=Ferroan&NAME[]=Probe");
        post("region by an empty name", "METHOD=get_region_by_name&NAME=");
        post("regions by a bare name", "METHOD=get_regions_by_name&NAME=Ferroan&MAX=5");
        post("regions by a bare name with no max", "METHOD=get_regions_by_name&NAME=Ferroan");
        post("regions by a name with a host", "METHOD=get_regions_by_name&NAME=http://0.0.0.0/Ferroan&MAX=5");
        post("regions by a name with a space", "METHOD=get_regions_by_name&NAME=Ferroan%20East&MAX=5");
        post("regions by a pattern name", "METHOD=get_regions_by_name&NAME=o&MAX=3");
        post("regions by a name with a max of zero", "METHOD=get_regions_by_name&NAME=Ferroan&MAX=0");
        post("regions by a name with a negative max", "METHOD=get_regions_by_name&NAME=Ferroan&MAX=-1");
        // No step carries a `MAX` past `grid.search-max` or a `NAME` past
        // `grid.name-bytes`. The pin answers both — `MAX=1025` recorded a row
        // here — and Ferroan refuses them on purpose (D201, docs/LIMITS.md), so
        // a step would compare a recording against an answer this build does not
        // give. `the_name_and_max_bounds_refuse_and_report` in
        // `crates/ferroan-services/tests/grid_service.rs` covers the two
        // refusals and their readouts instead, the way the body bound's test
        // does.
        post("regions by an unparsable max", "METHOD=get_regions_by_name&NAME=Ferroan&MAX=x");
        post("regions by no name", "METHOD=get_regions_by_name");
        post("regions by a refused name", "METHOD=get_regions_by_name&NAME=.Ferroan&MAX=5");
        post("regions by a name that is not a string", "METHOD=get_regions_by_name&NAME[]=Ferroan&NAME[]=Probe&MAX=5");

        // The shard header the pin's `ServiceAuth.Create` refuses.
        post("shard refused", Register(east, "Ferroan East", 8448, 8192), shard: true);

        // An empty body.
        post("empty body", "");

        // ---- Q29e: the region lists, the flags and the extra features ----
        //
        // The list estate, seeded so every read below has rows the register
        // flow cannot write: each flag combination the lists filter on, and
        // distinct positions along one axis so no two rows tie on distance
        // from the query point — the pin sorts with .NET's unstable
        // `List.Sort` and a tie's order is undefined there
        // (docs/found/Q29e.md). The names are single words because the console
        // steps below pass word arrays: a name with a space is two words, and
        // the syntax line is the pin's answer for those.
        seed("seed the list default online", Row(Id(32), "ListDefault", 1024, 1024, "5"));
        seed("seed the list default offline", Row(Id(33), "ListDefaultOff", 1280, 1024, "1"));
        seed("seed the list hypergrid default", Row(Id(34), "ListHgDefault", 1536, 1024, "1028"));
        seed("seed the list hypergrid default offline", Row(Id(35), "ListHgOff", 1792, 1024, "1024"));
        seed("seed the list fallback near", Row(Id(36), "ListFallbackNear", 2048, 1024, "6"));
        seed("seed the list fallback far", Row(Id(37), "ListFallbackFar", 8192, 1024, "6"));
        seed("seed the list fallback offline", Row(Id(38), "ListFallbackOff", 2304, 1024, "2"));
        seed("seed the list fallback hyperlink", Row(Id(39), "ListFallbackLink", 2560, 1024, "514"));
        seed("seed the list hyperlink", Row(Id(40), "ListHyperlink", 2816, 1024, "516"));
        seed("seed the list online one", Row(Id(41), "ListOnlineOne", 3072, 1024, "4"));
        seed("seed the list online two", Row(Id(42), "ListOnlineTwo", 3328, 1024, "4"));
        // The detail-row exception: a row whose `serverURI` cell is missing on
        // Null and NULL on MySQL, so `OutputRegionToConsole`'s
        // `AddRow("URI", ...)` throws on both providers for different reasons
        // (KeyNotFoundException, then NullReferenceException in the value).
        seed("seed the row without a server URI", Row(Id(44), "Uriless", 3584, 1024, "4", ("serverURI", null)));

        // The range read: the box over the list estate, the same box reached
        // through unaligned coordinates (the snap at GridService.cs 728–731
        // truncates toward zero), a negative corner (the snap of -300 is
        // -256), junk coordinates (a refused parse leaves the zero), an
        // inverted box and no fields at all. No step carries a box past the
        // area bound Ferroan refuses (`grid.range-area`, docs/LIMITS.md): the
        // pin answers those, and the refusal test in
        // `crates/ferroan-services/tests/grid_service.rs` covers it the way
        // the `MAX`/`NAME` bound test does.
        post("the region range of the list estate", "METHOD=get_region_range&SCOPEID=" + Nil + "&XMIN=0&XMAX=4096&YMIN=0&YMAX=2048");
        post("the region range snapped", "METHOD=get_region_range&SCOPEID=" + Nil + "&XMIN=100&XMAX=4100&YMIN=50&YMAX=2100");
        post("the region range from a negative corner", "METHOD=get_region_range&SCOPEID=" + Nil + "&XMIN=-300&XMAX=4096&YMIN=-1&YMAX=2048");
        post("the region range with junk coordinates", "METHOD=get_region_range&SCOPEID=" + Nil + "&XMIN=abc&XMAX=99999999999&YMIN=&YMAX=2048");
        post("the region range inverted", "METHOD=get_region_range&SCOPEID=" + Nil + "&XMIN=4096&XMAX=0&YMIN=2048&YMAX=0");
        post("the region range with no fields", "METHOD=get_region_range");

        // The default lists: `DefaultRegion` rows with `RegionOnline`, and the
        // hypergrid list with the simple defaults appended behind it. The
        // other-scope step records what the providers do with a scope the
        // zero scope reads and another does not: Null's flag lists never read
        // the scope, MySQL appends `and ScopeID = ?` for a non-zero one.
        post("the default regions", "METHOD=get_default_regions&SCOPEID=" + Nil);
        post("the default regions under another scope", "METHOD=get_default_regions&SCOPEID=" + OtherScope);
        post("the default hypergrid regions", "METHOD=get_default_hypergrid_regions&SCOPEID=" + Nil);

        // The fallback and online lists: sorted by distance ahead of the
        // filter, Hyperlink rows skipped, the online list cut at `MC`. The
        // far-side queries answer a different order from the near ones, so a
        // port that dropped the sort fails here.
        post("the fallback regions near the list estate", "METHOD=get_fallback_regions&SCOPEID=" + Nil + "&X=1024&Y=1024");
        post("the fallback regions from the far side", "METHOD=get_fallback_regions&SCOPEID=" + Nil + "&X=8192&Y=1024");
        post("the fallback regions with junk coordinates", "METHOD=get_fallback_regions&SCOPEID=" + Nil + "&X=abc&Y=99999999999");
        post("the online regions", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024&MC=100");
        post("the online regions cut at three", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024&MC=3");
        post("the online regions cut at one", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024&MC=1");
        post("the online regions from the far side", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=32768&Y=8192&MC=3");
        // The handler calls the service only above zero (589–590); the rest
        // answer the `result = "null"` document without reaching the store.
        post("the online regions with no max", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024");
        post("the online regions with a zero max", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024&MC=0");
        post("the online regions with a negative max", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024&MC=-5");
        post("the online regions with a junk max", "METHOD=get_online_regions&SCOPEID=" + Nil + "&X=1024&Y=1024&MC=x");

        post("the hyperlinks", "METHOD=get_hyperlinks&SCOPEID=" + Nil);
        post("the hyperlinks under another scope", "METHOD=get_hyperlinks&SCOPEID=" + OtherScope);

        // The flags scalar, and the two rows whose `flags` cell the pin's
        // `Convert.ToInt32` refuses: on Null the rows exist and the handler
        // answers the communication failure past the throw; on MySQL the seed
        // steps above were refused by the int column and the rows answer -1.
        post("the region flags of the list default", "METHOD=get_region_flags&SCOPEID=" + Nil + "&REGIONID=" + Id(32));
        post("the region flags of a row the store does not have", "METHOD=get_region_flags&SCOPEID=" + Nil + "&REGIONID=" + Id(245));
        post("the region flags with no region id", "METHOD=get_region_flags&SCOPEID=" + Nil);
        post("the region flags of the row without a flags cell", "METHOD=get_region_flags&SCOPEID=" + Nil + "&REGIONID=" + Id(15));
        post("the region flags of the row with bad flags", "METHOD=get_region_flags&SCOPEID=" + Nil + "&REGIONID=" + Id(16));

        // The extra features: the dictionary `SetExtraServiceURLs` built at
        // construction, copied key for key. The handler reads no field, so the
        // second step carries fields anyway to record that.
        post("the grid extra features", "METHOD=get_grid_extra_features");
        post("the grid extra features with fields", "METHOD=get_grid_extra_features&SCOPEID=" + Nil + "&X=1&REGIONID=" + Id(32));

        // The six commands as the pin's constructor registered them, invoked
        // through the captured delegates with the whole word array the way
        // `CommandConsole.Resolve` passes it (CommandConsole.cs 489–493). Reads
        // first, then the mutations, then the reads again: the tables and the
        // size answer different bytes before and after, so a port that dropped
        // a filter or sorted wrong cannot hide between two identical
        // recordings. A step whose handler throws records the exception's type
        // and the output written before it; Ferroan's closure cannot throw and
        // answers exactly those rows.
        console("show regions before the mutations", new[] { "show", "regions" });
        console("show regions with a trailing word", new[] { "show", "regions", "extra" });
        console("show grid size before the mutations", new[] { "show", "grid", "size" });
        console("show region name Ferroan", new[] { "show", "region", "name", "Ferroan" });
        console("show region name with two words", new[] { "show", "region", "name", "Nobody", "Here" });
        console("show region name nobody", new[] { "show", "region", "name", "NoSuchRegion" });
        console("show region name with no name", new[] { "show", "region", "name" });
        console("show region name of the row without a URI", new[] { "show", "region", "name", "Uriless" });
        console("show region at the list default", new[] { "show", "region", "at", "4", "4" });
        console("show region at nobody", new[] { "show", "region", "at", "200", "200" });
        console("show region at a junk x", new[] { "show", "region", "at", "x", "4" });
        console("show region at a junk y", new[] { "show", "region", "at", "4", "y" });
        console("show region at a negative x", new[] { "show", "region", "at", "-1", "4" });
        console("show region at with no coordinates", new[] { "show", "region", "at" });
        // `RegionToWorldLoc` shifts left by eight as a `uint` (Util.cs 450):
        // 2^24 wraps to zero, and the position read answers the zero corner.
        console("show region at a wrapping x", new[] { "show", "region", "at", "16777216", "4" });
        // The flag spec walks (GridService.cs 1074–1112): a sign parses
        // case-insensitively and a bare name does not, a bad part writes its
        // own line ahead of the row's, and an empty spec leaves the value.
        console("set region flags adds a bit", new[] { "set", "region", "flags", "ListDefault", "+NoMove" });
        console("show region name after the add", new[] { "show", "region", "name", "ListDefault" });
        console("set region flags clears a bit", new[] { "set", "region", "flags", "ListDefault", "-DefaultRegion" });
        console("set region flags sets a bare name", new[] { "set", "region", "flags", "ListDefault", "Persistent" });
        console("set region flags sets a bare number", new[] { "set", "region", "flags", "ListDefault", "1024" });
        console("set region flags a lower-case bare name", new[] { "set", "region", "flags", "ListDefault", "persistent" });
        console("set region flags a lower-case signed name", new[] { "set", "region", "flags", "ListDefault", "+lockedout" });
        console("set region flags an unknown bit", new[] { "set", "region", "flags", "ListDefault", "+NoSuchBit" });
        console("set region flags two parts one bad", new[] { "set", "region", "flags", "ListDefault", "+LockedOut, bogus" });
        console("set region flags with an empty spec", new[] { "set", "region", "flags", "ListDefault", "" });
        console("set region flags with no spec", new[] { "set", "region", "flags", "ListDefault" });
        console("set region flags a name nobody has", new[] { "set", "region", "flags", "NoSuchRegion", "Persistent" });
        // The wire sees what the console stored: the flags cell of the row the
        // steps above mutated.
        post("read back the console-set flags", "METHOD=get_region_by_uuid&REGIONID=" + Id(32));
        console("deregister with no region id", new[] { "deregister", "region", "id" });
        console("deregister a junk uuid", new[] { "deregister", "region", "id", "not-a-uuid" });
        console("deregister a uuid nobody has", new[] { "deregister", "region", "id", "dddddddd-dddd-4000-8000-0000000000f9" });
        // The persistent row takes the clear-and-store branch (426–441) the
        // delete branch does not; its `last_seen` rewrite stays off the wire.
        console("deregister the persistent row", new[] { "deregister", "region", "id", Id(14).ToString() });
        console("deregister the hyperlink", new[] { "deregister", "region", "id", Id(17).ToString() });
        console("deregister two regions", new[] { "deregister", "region", "id", Id(41).ToString(), Id(42).ToString() });
        console("deregister a uuid already deregistered", new[] { "deregister", "region", "id", Id(41).ToString() });
        post("read back a console-deregistered region", "METHOD=get_region_by_uuid&REGIONID=" + Id(41));
        console("show regions after the mutations", new[] { "show", "regions" });
        console("show grid size after the mutations", new[] { "show", "grid", "size" });
        // The undefined-bit arm of the [Flags] rendering — the first-pass
        // review's FIX: .NET's Enum.ToString() drops every member name when
        // the value carries a bit no member defines, so the rendered line
        // carries the whole number on all three console paths — the
        // `Set region ... to ...` format (GridService.cs 1136), the display
        // list's Flags row (1040) and the summary table (1068). The bare
        // number ORs onto the row's accumulated value (ParseFlags
        // 1074–1112), and 66560's 65536 bit is one no member defines.
        console("set region flags a number with an undefined bit", new[] { "set", "region", "flags", "ListDefault", "66560" });
        console("show region name after the undefined bit", new[] { "show", "region", "name", "ListDefault" });
        console("show regions after the undefined bit", new[] { "show", "regions" });
    }

    /// The grid info surface's steps: the three REST routes on both methods
    /// and the root XML-RPC dispatch. The surface reads config only, so both
    /// providers answer the same bytes and both runs record these into the
    /// same `gridinfo.json`.
    static void GridInfoSteps(HttpStep http, XmlRpcStep xmlRpc)
    {
        http("get the grid info", "GET", "/get_grid_info");
        http("post the grid info route", "POST", "/get_grid_info");
        http("get the grid json", "GET", "/json_grid_info");
        http("post the grid json route", "POST", "/json_grid_info");
        http("get the grid stats", "GET", "/get_grid_stats");
        http("post the grid stats route", "POST", "/get_grid_stats");

        byte[] call = Encoding.UTF8.GetBytes(MethodCall("get_grid_info"));
        xmlRpc("the grid info call", call, "text/xml", false);
        xmlRpc("an unknown method", Encoding.UTF8.GetBytes(MethodCall("no_such_method")), "text/xml", false);
        xmlRpc("an empty body", Array.Empty<byte>(), "text/xml", false);
        xmlRpc("a body that is not xml rpc", Encoding.UTF8.GetBytes("<not-a-methodCall>"), "text/xml", false);
        xmlRpc(
            "a blank method name",
            Encoding.UTF8.GetBytes(
                "<?xml version=\"1.0\"?><methodCall><methodName>   </methodName><params></params></methodCall>"),
            "text/xml",
            false);
        // The gzip branch of the dispatch (BaseHttpServer.cs 1156–1173): a
        // compressed call answers like the plain one, and a body the decoder
        // cannot read is the logged 404 the plain decode failure answers.
        xmlRpc("a gzipped grid info call", Gzip(call), "text/xml", true);
        xmlRpc("a gzip body that is not gzip", Encoding.UTF8.GetBytes("<not-gzip>"), "text/xml", true);
    }

    /// The body under a `Content-Encoding: gzip` header.
    static byte[] Gzip(byte[] body)
    {
        using var outs = new MemoryStream();
        using (var gzip = new GZipStream(outs, CompressionMode.Compress, true))
            gzip.Write(body, 0, body.Length);
        return outs.ToArray();
    }

    /// The `methodCall` text a real client sends for one method, serialized
    /// with the pin's own `XmlRpcRequestSerializer`.
    static string MethodCall(string method)
    {
        var request = new XmlRpcRequest(method, new ArrayList());
        using var outs = new MemoryStream();
        using (var writer = new XmlTextWriter(outs, new UTF8Encoding(false)))
        {
            writer.Formatting = Formatting.None;
            new XmlRpcRequestSerializer().Serialize(writer, request);
            writer.Flush();
        }
        return Encoding.UTF8.GetString(outs.ToArray());
    }

    /// The recorded reply: deserialized and re-serialized with the struct's
    /// members in ordinal key order — the canonicalization
    /// `tools/xmlrpc-oracle/Program.cs` (1148–1183) carries, because the live
    /// server's member order changes every process (.NET randomizes string
    /// hashes). A body that does not deserialize throws here and the step
    /// records it raw.
    static byte[] CanonicalResponse(byte[] body)
    {
        XmlRpcResponse response;
        using (var stream = new MemoryStream(body))
        using (var reader = new StreamReader(stream, Encoding.UTF8))
            response = (XmlRpcResponse)new XmlRpcResponseDeserializer().Deserialize(reader);
        response.Value = Ordered(response.Value);
        using var outs = new MemoryStream(64 * 1024);
        using (var writer = new XmlTextWriter(outs, new UTF8Encoding(false)))
        {
            writer.Formatting = Formatting.None;
            new XmlRpcResponseSerializer().Serialize(writer, response);
            writer.Flush();
        }
        return outs.ToArray();
    }

    /// A value with every hashtable inside it replaced by an
    /// [`OrderedTable`], which enumerates its keys in ordinal order.
    static object? Ordered(object? value)
    {
        switch (value)
        {
            case Hashtable table:
                var ordered = new OrderedTable();
                foreach (DictionaryEntry entry in table)
                    ordered[entry.Key] = Ordered(entry.Value);
                return ordered;
            case ArrayList list:
                var copy = new ArrayList();
                foreach (var item in list)
                    copy.Add(Ordered(item));
                return copy;
            default:
                return value;
        }
    }

    /// Splice one spelling into a registration body, and refuse the splice when
    /// the text is not there. A `Replace` that matches nothing records a step
    /// that proves nothing — the pin answers the plain registration and the
    /// replay posts the same plain body — so the run fails here instead of
    /// writing a fixture whose new case is a duplicate of an old one. Every
    /// step in `Steps` that alters a body comes through here, the `sizeY` step
    /// through two nested calls, so no step can quietly post the body above it.
    static string Splice(string body, string from, string to)
    {
        if (!body.Contains(from))
            throw new InvalidOperationException("the registration body carries no " + from);
        return body.Replace(from, to);
    }

    /// One registration form: the fields a viewer's handshake carries, minus
    /// whatever the step drops. The field order carries no meaning; the pin's
    /// parser keys every field.
    static string Register(UUID id, string name, int x, int y, string versions = "VERSIONMIN=1&VERSIONMAX=1",
        string scope = Nil, string token = "Token=register-token")
        => "SCOPEID=" + scope + (versions.Length == 0 ? "" : "&" + versions) + "&METHOD=register&uuid=" + id +
           "&locX=" + x + "&locY=" + y + "&sizeX=256&sizeY=256&regionName=" + Uri.EscapeDataString(name) +
           "&serverIP=192.0.2.10&serverHttpPort=9000&serverURI=" + Uri.EscapeDataString("http://192.0.2.10:9000/") +
           "&serverPort=8002&regionMapTexture=" + Nil + "&parcelMapTexture=" + Nil +
           "&access=13&regionSecret=register-secret&owner_uuid=" + Owner + "&" + token;

    static RegionData Row(UUID id, string name, int x, int y, string? flags,
        params (string, string?)[] extra)
    {
        var data = new Dictionary<string, object>
        {
            ["uuid"] = id.ToString(),
            ["locX"] = x.ToString(),
            ["locY"] = y.ToString(),
            ["sizeX"] = "256",
            ["sizeY"] = "256",
            ["regionName"] = name,
            ["serverIP"] = "10.1.0.1",
            ["serverHttpPort"] = "9000",
            ["serverURI"] = "http://10.1.0.1:9000/",
            ["serverPort"] = "8002",
            ["regionMapTexture"] = Nil,
            ["parcelMapTexture"] = Nil,
            ["access"] = "13",
            ["regionSecret"] = "seed-secret",
            ["owner_uuid"] = Owner,
            ["Token"] = "token-" + name.Replace(' ', '-'),
            ["regionHandle"] = (((ulong)(uint)x) << 32 | (uint)y).ToString(),
            ["last_seen"] = "1700000000",
        };
        if (flags != null)
            data["flags"] = flags;
        foreach (var (key, value) in extra)
        {
            if (value == null)
                data.Remove(key);
            else
                data[key] = value;
        }
        return new RegionData
        {
            RegionID = id,
            ScopeID = UUID.Zero,
            RegionName = name,
            posX = x,
            posY = y,
            sizeX = 256,
            sizeY = 256,
            Data = data,
        };
    }

    /// The service with its store exposed, so the fixture can seed the rows
    /// the register flow cannot write.
    sealed class ProbeService : OpenSim.Services.GridService.GridService
    {
        public ProbeService(IConfigSource config)
            : base(config) { }

        public IRegionData Regions => m_Database;
    }
}

/// A Hashtable that enumerates its keys in ordinal order, so a reply's
/// recorded member order does not depend on the runtime's per-process string
/// hashing. Carried from `tools/xmlrpc-oracle/Program.cs` (1195–1231), which
/// carries it from `tools/login-oracle`.
sealed class OrderedTable : Hashtable
{
    List<DictionaryEntry> Entries()
    {
        var entries = new List<DictionaryEntry>();
        var keys = new List<string>();
        foreach (var key in base.Keys)
            keys.Add((string)key);
        keys.Sort(StringComparer.Ordinal);
        foreach (var key in keys)
            entries.Add(new DictionaryEntry(key, base[key]));
        return entries;
    }

    public override ICollection Keys => Entries().Select(entry => entry.Key).ToList();

    public override ICollection Values => Entries().Select(entry => entry.Value).ToList();

    public override IDictionaryEnumerator GetEnumerator() => new Enumerator(Entries());

    sealed class Enumerator : IDictionaryEnumerator
    {
        readonly List<DictionaryEntry> m_entries;
        int m_index = -1;

        public Enumerator(List<DictionaryEntry> entries) => m_entries = entries;

        public DictionaryEntry Entry => m_entries[m_index];
        public object Key => Entry.Key;
        public object Value => Entry.Value;
        public object Current => Entry;
        public bool MoveNext() => ++m_index < m_entries.Count;
        public void Reset() => m_index = -1;
    }
}
