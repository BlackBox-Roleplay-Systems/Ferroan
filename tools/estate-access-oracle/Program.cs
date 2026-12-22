// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Collections.Specialized;
using System.Globalization;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.EstateAccessOracle;

/// <summary>
/// Observations of the pinned <c>EstateAccessCapModule</c>: which
/// capabilities it registers for each shape of <c>Cap_EstateAccess</c>, the
/// bytes its <c>EstateAccess</c> GET answers for the four estate lists, the
/// <c>AddBan</c> fold the load leaves the ban list under, and the 404, 410
/// and 401 answers.
/// </summary>
/// <remarks>
/// The program runs the pin's own module, estate settings, permissions module
/// and scene test harness; nothing here is a transcription of the C#. The
/// ban rows go through <c>EstateSettings.AddBan</c> one row at a time, the
/// call <c>LoadBanList</c> makes per row at load
/// (<c>SQLiteEstateData.cs</c> 272-297), with the settings'
/// <c>DoDeny*</c> fields at their initialisers — the state the load-time fold
/// runs in, because <c>EstateManagementModule.RegionLoaded</c>, which folds
/// the config ignores into those fields, runs after the scene constructor
/// loaded the settings and is never called here.
/// </remarks>
public static class Program
{
    static readonly UUID RegionId = new("00000000-0000-0000-0000-000000000075");
    static readonly UUID Owner = new("00000000-0000-0000-0000-000000000210");
    static readonly UUID Manager = new("00000000-0000-0000-0000-000000000211");
    static readonly UUID Stranger = new("00000000-0000-0000-0000-000000000212");
    static readonly UUID AllowedA = new("00000000-0000-0000-0000-000000000301");
    static readonly UUID AllowedB = new("00000000-0000-0000-0000-000000000302");
    static readonly UUID GroupA = new("00000000-0000-0000-0000-000000000401");
    static readonly UUID BannedA = new("00000000-0000-0000-0000-000000000501");
    static readonly UUID BannedB = new("00000000-0000-0000-0000-000000000502");
    static readonly UUID BannedC = new("00000000-0000-0000-0000-000000000503");
    static readonly UUID BannerA = new("00000000-0000-0000-0000-000000000601");
    static readonly UUID BannerB = new("00000000-0000-0000-0000-000000000602");
    static readonly UUID Absent = new("99999999-8888-7777-6666-555555555555");

    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    static readonly FieldInfo EnabledField =
        typeof(EstateAccessCapModule).GetField("m_Enabled", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("EstateAccessCapModule has no m_Enabled");

    static readonly FieldInfo SceneField =
        typeof(EstateAccessCapModule).GetField("m_scene", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("EstateAccessCapModule has no m_scene");

    /// <summary>
    /// <c>OSHttpServer.HttpResponse.DefaultContentType</c> (10), the content
    /// type the pin's own HTTP layer writes when a handler leaves the
    /// response unset — which <c>ProcessRequest</c> does on every path. Read
    /// from the pinned assembly rather than transcribed, as the object-media
    /// oracle reads it.
    /// </summary>
    static readonly FieldInfo DefaultContentTypeField =
        typeof(OSHttpServer.HttpResponse)
            .GetField("DefaultContentType", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("OSHttpServer.HttpResponse has no DefaultContentType");

    public static int Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: EstateAccessOracle generate|verify <fixtures/estate-access> --revision <sha>");
            return 2;
        }
        // The ban date renders under the invariant culture the cap passes;
        // the run pins en-US like the region-write oracle so nothing else in
        // the recording can move with the host.
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        string revision = Revision(args);
        string directory = args[1];
        Directory.CreateDirectory(directory);
        JsonObject document = new()
        {
            ["registration"] = Registration(),
            ["requests"] = Requests(),
        };
        string text = document.ToJsonString(Json) + "\n";
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
            .ToLowerInvariant();
        if (args[0] == "generate")
        {
            File.WriteAllText(Path.Combine(directory, "cases.json"), text, new UTF8Encoding(false));
            File.WriteAllText(Path.Combine(directory, "digest.txt"), digest + "\n");
            File.WriteAllText(Path.Combine(directory, "revision.txt"), revision + "\n");
            Console.WriteLine(
                $"estate-access: {document["registration"]!.AsArray().Count} registrations, "
                + $"{document["requests"]!.AsArray().Count} requests, digest {digest}");
            return 0;
        }
        string stored = File.ReadAllText(Path.Combine(directory, "cases.json"));
        string storedDigest = File.ReadAllText(Path.Combine(directory, "digest.txt")).Trim();
        if (stored != text || storedDigest != digest)
        {
            Console.Error.WriteLine("estate-access: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(Path.Combine(directory, "revision.txt"))
            ? File.ReadAllText(Path.Combine(directory, "revision.txt")).Trim()
            : "";
        if (storedRevision != revision)
        {
            Console.Error.WriteLine("estate-access: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"estate-access: fixture matches at {revision}");
        return 0;
    }

    static string Revision(string[] args)
    {
        for (int i = 0; i < args.Length - 1; i++)
        {
            if (args[i] == "--revision")
                return args[i + 1];
        }
        throw new InvalidOperationException("no --revision argument");
    }

    // ---------------------------------------------------------------- rows

    /// <summary>One ban row as the fixture carries it.</summary>
    sealed record BanRow(UUID Banned, UUID Banner, int Time);

    /// <summary>
    /// <c>EstateAccessCapModule.Initialise</c>, <c>AddRegion</c>,
    /// <c>RegionLoaded</c> and <c>OnRegisterCaps</c> for each shape of
    /// <c>Cap_EstateAccess</c> the module reads, plus the shipped
    /// <c>RegionServerDefaults.ini</c>, plus the no-estate-module shape whose
    /// <c>RegionLoaded</c> stands the subscription down (90-109).
    /// </summary>
    static JsonArray Registration()
    {
        var rows = new JsonArray();
        rows.Add(RegistrationShape("shipped-defaults", null, estateModule: true));
        rows.Add(RegistrationShape("localhost", "localhost", estateModule: true));
        rows.Add(RegistrationShape("missing-key", null, missingKey: true, estateModule: true));
        rows.Add(RegistrationShape("missing-section", null, missingSection: true, estateModule: true));
        rows.Add(RegistrationShape("empty", "", estateModule: true));
        rows.Add(RegistrationShape("false", "false", estateModule: true));
        rows.Add(RegistrationShape("FALSE", "FALSE", estateModule: true));
        rows.Add(RegistrationShape("zero", "0", estateModule: true));
        rows.Add(RegistrationShape("true", "true", estateModule: true));
        rows.Add(RegistrationShape("external", "http://grid.example/estateaccess", estateModule: true));
        rows.Add(RegistrationShape("padded-localhost", " localhost", estateModule: true));
        rows.Add(RegistrationShape("no-estate-module", "localhost", estateModule: false));
        return rows;
    }

    static JsonObject RegistrationShape(
        string label, string value, bool missingKey = false, bool missingSection = false,
        bool estateModule = true)
    {
        IniConfigSource source;
        string described;
        if (missingSection)
        {
            source = new IniConfigSource();
            source.AddConfig("Startup");
            described = "no [ClientStack.LindenCaps] section";
        }
        else if (value is null && !missingKey)
        {
            // The shipped defaults, read by Nini from the file copied into
            // the build: RegionServerDefaults.ini 924.
            source = new IniConfigSource();
            source.Load("data/RegionServerDefaults.ini");
            described = "data/RegionServerDefaults.ini [ClientStack.LindenCaps]";
        }
        else if (missingKey)
        {
            source = new IniConfigSource();
            source.AddConfig("ClientStack.LindenCaps").Set("OtherCap", "localhost");
            described = "[ClientStack.LindenCaps] without Cap_EstateAccess";
        }
        else
        {
            source = new IniConfigSource();
            source.AddConfig("ClientStack.LindenCaps").Set("Cap_EstateAccess", value);
            described = $"[ClientStack.LindenCaps] Cap_EstateAccess = \"{value}\"";
        }

        var module = new EstateAccessCapModule();
        string threw = null;
        string message = null;
        try
        {
            module.Initialise(source);
        }
        catch (Exception ex)
        {
            // Nothing between Initialise and the region's load catches a
            // throw here at the pin (RegionModulesControllerPlugin.cs 401,
            // OpenSimBase.cs 457, LoadRegionsPlugin.cs 131); record the type
            // rather than filter it.
            threw = ex.GetType().FullName;
            message = ex.Message;
        }
        if (threw != null)
        {
            return new JsonObject
            {
                ["label"] = label,
                ["config"] = described,
                ["initialise_threw"] = true,
                ["exception"] = threw,
                ["message"] = message,
                ["module_enabled"] = null,
                ["scene_attached"] = null,
                ["granted"] = null,
            };
        }

        var world = new World(estateModule);
        module.AddRegion(world.Scene);
        bool attached = SceneField.GetValue(module) != null;
        module.RegionLoaded(world.Scene);
        // RegionLoaded stands the module down when the scene has no estate
        // module (101-106); the recorded enablement is the one after it.
        bool enabledAfterRegionLoaded = (bool)EnabledField.GetValue(module);

        var server = new OracleServer();
        var caps = new OpenSim.Framework.Capabilities.Caps(
            server, "127.0.0.1", 9000, "/CAPS/oracle/", Owner, "Oracle");
        world.Scene.EventManager.TriggerOnRegisterCaps(Owner, caps);
        IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
        object granted = paths.Contains("EstateAccess") ? paths["EstateAccess"] : null;
        string path = granted as string;
        var grantedRow = new JsonObject
        {
            // The literal path is not recorded: OnRegisterCaps builds it from
            // UUID.Random() (130), so no two runs agree. Its shape, its
            // listener registration are.
            ["name"] = "EstateAccess",
            ["path_is_uuid"] = path != null && path.Length == 37 && path[0] == '/'
                && UUID.TryParse(path.Substring(1), out _),
            ["listener_has_path"] = path != null && server.Find(path) != null,
        };
        var grantedList = new JsonArray();
        if (paths.Contains("EstateAccess"))
            grantedList.Add(grantedRow);

        string settingRead = source.Configs["ClientStack.LindenCaps"]?
            .GetString("Cap_EstateAccess", string.Empty);

        return new JsonObject
        {
            ["label"] = label,
            ["config"] = described,
            ["setting_read"] = settingRead,
            ["initialise_threw"] = false,
            ["exception"] = null,
            ["message"] = null,
            ["module_enabled"] = (bool)EnabledField.GetValue(module),
            ["module_enabled_after_region_loaded"] = enabledAfterRegionLoaded,
            ["scene_attached"] = attached,
            ["estate_module"] = estateModule,
            ["granted"] = grantedList,
        };
    }

    /// <summary>
    /// The cap's answers: one row per request, each through the handler the
    /// pin registered on a fresh scene, with the estate lists the row carries
    /// installed on <c>EstateSettings</c> and the ban rows put through
    /// <c>AddBan</c> one at a time, the way <c>LoadBanList</c> does at load.
    /// </summary>
    static JsonArray Requests()
    {
        var rows = new JsonArray();
        rows.Add(Request("full", "GET", Owner, present: true,
            allowed: [AllowedA, AllowedB], groups: [GroupA],
            bans: [new BanRow(BannedA, BannerA, 1734528000)], managers: [Manager],
            denyAnonymous: false));
        rows.Add(Request("empty-lists", "GET", Owner, present: true,
            allowed: [], groups: [], bans: [], managers: [], denyAnonymous: false));
        rows.Add(Request("zero-ids", "GET", Owner, present: true,
            allowed: [UUID.Zero, AllowedA], groups: [UUID.Zero, UUID.Zero],
            bans: [new BanRow(UUID.Zero, BannerA, 1), new BanRow(BannedB, BannerB, 2)],
            managers: [UUID.Zero, Manager], denyAnonymous: false));
        rows.Add(Request("zero-only-allowed", "GET", Owner, present: true,
            allowed: [UUID.Zero], groups: [], bans: [], managers: [], denyAnonymous: false));
        rows.Add(Request("duplicate-entries", "GET", Owner, present: true,
            allowed: [AllowedA, AllowedA], groups: [GroupA, GroupA],
            bans: [], managers: [Manager, Manager], denyAnonymous: false));
        rows.Add(Request("ban-time-zero", "GET", Owner, present: true,
            allowed: [], groups: [], bans: [new BanRow(BannedA, BannerA, 0)],
            managers: [], denyAnonymous: false));
        rows.Add(Request("ban-time-negative", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: [new BanRow(BannedA, BannerA, -1), new BanRow(BannedB, BannerB, -86400)],
            managers: [], denyAnonymous: false));
        rows.Add(Request("ban-time-max", "GET", Owner, present: true,
            allowed: [], groups: [], bans: [new BanRow(BannedA, BannerA, int.MaxValue)],
            managers: [], denyAnonymous: false));
        rows.Add(Request("ban-banned-nil-banning-nil", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: [new BanRow(UUID.Zero, UUID.Zero, 1734528000)],
            managers: [], denyAnonymous: false));
        rows.Add(Request("manager-acts", "GET", Manager, present: true,
            allowed: [AllowedA], groups: [], bans: [], managers: [Manager],
            denyAnonymous: false));
        rows.Add(Request("stranger", "GET", Stranger, present: true,
            allowed: [AllowedA], groups: [], bans: [], managers: [Manager],
            denyAnonymous: false));
        rows.Add(Request("absent-agent", "GET", Absent, present: false,
            allowed: [AllowedA], groups: [], bans: [], managers: [Manager],
            denyAnonymous: false));
        rows.Add(Request("post", "POST", Owner, present: true,
            allowed: [AllowedA], groups: [], bans: [], managers: [Manager],
            denyAnonymous: false));
        rows.Add(Request("head", "HEAD", Owner, present: true,
            allowed: [AllowedA], groups: [], bans: [], managers: [Manager],
            denyAnonymous: false));
        rows.Add(Request("addban-dedup", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: [new BanRow(BannedA, BannerA, 1), new BanRow(BannedA, BannerB, 2)],
            managers: [], denyAnonymous: false));
        rows.Add(Request("addban-owner-short-circuit", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: [new BanRow(Owner, BannerA, 1), new BanRow(Owner, BannerB, 2)],
            managers: [], denyAnonymous: true));
        rows.Add(Request("addban-anonymous-skips-others", "GET", Owner, present: true,
            allowed: [AllowedA], groups: [],
            bans: [new BanRow(BannedA, BannerA, 1), new BanRow(AllowedA, BannerB, 2)],
            managers: [], denyAnonymous: true));
        // The manager list is empty when the fold runs, so a row for a
        // manager is skipped under the deny bit exactly like any other
        // non-owner row — and kept without it.
        rows.Add(Request("addban-manager-skipped-under-anon", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: [new BanRow(Manager, BannerA, 1)],
            managers: [Manager], denyAnonymous: true));
        rows.Add(Request("addban-manager-kept-without-anon", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: [new BanRow(Manager, BannerA, 1)],
            managers: [Manager], denyAnonymous: false));
        rows.Add(Request("addban-cap", "GET", Owner, present: true,
            allowed: [], groups: [],
            bans: CapRows(),
            managers: [], denyAnonymous: false));
        return rows;
    }

    /// <summary>501 distinct rows: the fold keeps the first 500.</summary>
    static BanRow[] CapRows()
    {
        var rows = new BanRow[501];
        for (int i = 0; i < rows.Length; i++)
        {
            // Distinct ids so the duplicate check never fires and the count
            // is the cap's alone.
            rows[i] = new BanRow(
                new UUID($"00000000-0000-0000-0000-0000{i:X08}"),
                BannerA,
                i + 1);
        }
        return rows;
    }

    static JsonObject Request(
        string label, string method, UUID acting, bool present,
        UUID[] allowed, UUID[] groups, BanRow[] bans, UUID[] managers,
        bool denyAnonymous)
    {
        var world = new World(estateModule: true);
        if (present)
            SceneHelpers.AddScenePresence(world.Scene, acting);

        // The order DoLoad runs (SQLiteEstateData.cs 123-158, the same in
        // the MySQL and PostgreSQL stores): the settings-row fields first —
        // the owner and the deny bit — then LoadBanList's AddBan per row,
        // then the UUID lists. The fold therefore runs against empty manager
        // and access lists, and that is what it records here.
        var settings = world.Scene.RegionInfo.EstateSettings;
        settings.EstateOwner = Owner;
        settings.DenyAnonymous = denyAnonymous;
        settings.ClearBans();
        foreach (BanRow row in bans)
        {
            settings.AddBan(new EstateBan
            {
                BannedUserID = row.Banned,
                BanningUserID = row.Banner,
                BanTime = row.Time,
            });
        }
        settings.EstateManagers = managers;
        settings.EstateAccess = allowed;
        settings.EstateGroups = groups;

        var source = new IniConfigSource();
        source.AddConfig("ClientStack.LindenCaps").Set("Cap_EstateAccess", "localhost");
        var module = new EstateAccessCapModule();
        module.Initialise(source);
        module.AddRegion(world.Scene);
        module.RegionLoaded(world.Scene);
        var server = new OracleServer();
        var caps = new OpenSim.Framework.Capabilities.Caps(
            server, "127.0.0.1", 9000, "/CAPS/oracle/", acting, "Oracle");
        world.Scene.EventManager.TriggerOnRegisterCaps(acting, caps);
        IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
        string path = paths.Contains("EstateAccess") ? (string)paths["EstateAccess"] : null;
        ISimpleStreamHandler handler = path != null
            ? server.Find(path)
            : throw new InvalidOperationException(label + ": the pin registered no EstateAccess path");
        if (handler == null)
            throw new InvalidOperationException(label + ": the EstateAccess path is not on the listener");

        var response = new TestOSHttpResponse();
        handler.Handle(
            new PostedBody(method, path, IPAddress.Loopback, new MemoryStream()),
            response);

        // The fold rows carry the full input and output lists; the 501-row
        // cap row carries the count and its two ends, which pin the
        // reconstruction the Rust side makes from the same formula.
        JsonObject Row(UUID banned, UUID banner, int time) => new()
        {
            ["banned"] = banned.ToString(),
            ["banning"] = banner.ToString(),
            ["time"] = time,
        };
        JsonArray BanRows(BanRow[] rows, bool full)
        {
            var array = new JsonArray();
            if (full)
            {
                foreach (BanRow row in rows)
                    array.Add(Row(row.Banned, row.Banner, row.Time));
            }
            return array;
        }

        return new JsonObject
        {
            ["label"] = label,
            ["method"] = method,
            ["acting"] = acting.ToString(),
            ["present"] = present,
            ["owner"] = Owner.ToString(),
            ["managers"] = Ids(managers),
            ["allowed"] = Ids(allowed),
            ["groups"] = Ids(groups),
            ["deny_anonymous"] = denyAnonymous,
            ["ban_rows"] = BanRows(bans, bans.Length <= 64),
            ["ban_rows_count"] = bans.Length,
            ["ban_rows_first"] = bans.Length > 0 ? Row(bans[0].Banned, bans[0].Banner, bans[0].Time) : null,
            ["ban_rows_last"] = bans.Length > 0
                ? Row(bans[^1].Banned, bans[^1].Banner, bans[^1].Time)
                : null,
            // The fold's output, beside the body it feeds: the processed
            // list as EstateSettings holds it after the AddBan calls.
            ["bans_kept"] = bans.Length <= 64 ? KeptBans(settings) : new JsonArray(),
            ["bans_kept_count"] = settings.EstateBans.Length,
            ["bans_kept_first"] = settings.EstateBans.Length > 0
                ? Row(
                    settings.EstateBans[0].BannedUserID,
                    settings.EstateBans[0].BanningUserID,
                    settings.EstateBans[0].BanTime)
                : null,
            ["bans_kept_last"] = settings.EstateBans.Length > 0
                ? Row(
                    settings.EstateBans[^1].BannedUserID,
                    settings.EstateBans[^1].BanningUserID,
                    settings.EstateBans[^1].BanTime)
                : null,
            ["module_enabled"] = (bool)EnabledField.GetValue(module),
            ["status"] = response.StatusCode,
            // The content type the pin's response carries on the wire: the
            // module sets none on any path, so this is the layer's default,
            // read from the pinned assembly.
            ["content_type"] = response.ContentType
                ?? (string)DefaultContentTypeField.GetValue(null),
            // The body text for the small rows; the 500-entry cap row keeps
            // only its length and digest, which the Rust side reproduces
            // from the recorded ends and the formula both programs carry.
            ["body"] = response.RawBuffer is { Length: <= 4096 }
                ? Encoding.UTF8.GetString(response.RawBuffer)
                : null,
            ["body_length"] = response.RawBuffer?.Length,
            ["body_sha256"] = response.RawBuffer == null
                ? null
                : Convert.ToHexString(SHA256.HashData(response.RawBuffer)).ToLowerInvariant(),
        };
    }

    static JsonArray Ids(UUID[] ids)
    {
        var array = new JsonArray();
        foreach (UUID id in ids)
            array.Add(id.ToString());
        return array;
    }

    static JsonArray KeptBans(EstateSettings settings)
    {
        var array = new JsonArray();
        foreach (EstateBan ban in settings.EstateBans)
        {
            array.Add(new JsonObject
            {
                ["banned"] = ban.BannedUserID.ToString(),
                ["banning"] = ban.BanningUserID.ToString(),
                ["time"] = ban.BanTime,
            });
        }
        return array;
    }

    // ------------------------------------------------------------- harness

    /// <summary>
    /// One region, the real estate module behind the cap's
    /// <c>RegionLoaded</c> gate and the real permissions module behind
    /// <c>CanIssueEstateCommand</c>. <c>EstateManagementModule.RegionLoaded</c>
    /// is never called: it folds the config ignore flags into
    /// <c>DoDenyMinors</c>/<c>DoDenyAnonymous</c> (118-124), and the load-time
    /// ban fold this oracle reproduces runs before that fold, with the fields
    /// at their <c>true</c> initialisers (EstateSettings.cs 308).
    /// </summary>
    sealed class World
    {
        public Scene Scene { get; }

        public World(bool estateModule)
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("EstateAccessFixture", RegionId, 1000, 1000);
            if (Scene.RegionInfo.EstateSettings == null)
                throw new InvalidOperationException("the test scene has no estate settings");

            var permissions = new DefaultPermissionsModule();
            permissions.Initialise(new IniConfigSource());
            permissions.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");

            if (estateModule)
            {
                var estate = new EstateManagementModule();
                estate.Initialise(new IniConfigSource());
                estate.AddRegion(Scene);
                if (Scene.RequestModuleInterface<IEstateModule>() is not EstateManagementModule)
                    throw new InvalidOperationException("EstateManagementModule did not register");
            }
        }
    }

    /// <summary>A listener that never binds. It exposes its simple handlers by path.</summary>
    sealed class OracleServer : BaseHttpServer
    {
        public OracleServer()
            : base(9000) { }

        public ISimpleStreamHandler Find(string path)
        {
            return m_simpleStreamHandlers.TryGetValue(path, out ISimpleStreamHandler handler) ? handler : null;
        }
    }

    /// <summary>Enough of <see cref="IOSHttpRequest"/> for the capability handler.</summary>
    sealed class PostedBody : IOSHttpRequest
    {
        public PostedBody(string method, string path, IPAddress from, Stream body)
        {
            HttpMethod = method;
            InputStream = body;
            RawUrl = path;
            UriPath = path;
            Url = new Uri("http://127.0.0.1:9000" + path);
            RemoteIPEndPoint = new IPEndPoint(from, 9);
        }

        public string[] AcceptTypes { get; } = Array.Empty<string>();
        public Encoding ContentEncoding { get; } = Encoding.UTF8;
        public long ContentLength => InputStream?.Length ?? 0;
        public long ContentLength64 => ContentLength;
        public string ContentType { get; } = "text/html";
        public bool HasEntityBody => ContentLength > 0;
        public NameValueCollection Headers { get; } = new NameValueCollection();
        public string HttpMethod { get; }
        public Stream InputStream { get; }
        public bool IsSecured => false;
        public bool KeepAlive => false;
        public NameValueCollection QueryString { get; } = new NameValueCollection();
        public Hashtable Query { get; } = new Hashtable();
        public HashSet<string> QueryFlags { get; } = new HashSet<string>();
        public Dictionary<string, string> QueryAsDictionary { get; } = new Dictionary<string, string>();
        public string RawUrl { get; }
        public IPEndPoint RemoteIPEndPoint { get; }
        public IPEndPoint LocalIPEndPoint { get; } = new IPEndPoint(IPAddress.Loopback, 9000);
        public Uri Url { get; }
        public string UriPath { get; }
        public string UserAgent { get; } = "estate-access-oracle";
        public double ArrivalTS => 0;
    }
}