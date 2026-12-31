// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// SimulatorFeatures oracle for Q918 (the phase 6 plan's P6.47).
//
// Runs the pinned SimulatorFeaturesModule, Caps and HttpServer on .NET 10 and
// records what a shipped region answers: the default feature set the
// constructor fills, the four shapes of [SimulatorFeatures] Initialise reads,
// the extras a module publishes on top of them, the names RegisterCaps
// registers, and the bytes the cap's GET answers for a viewer with and without
// the TPBR flag. Nothing here is a transcription of the C#: every row is read
// out of the pin's own objects after the pin's own code ran.
//
// The module needs no Scene for any of this. Initialise reads the config and
// fills the defaults; RegisterCaps registers a simple handler on a Caps; the
// handler deep-copies the map, adds the two PBR keys under the viewer's flag,
// rewrites destination-guide-url for the agent and serialises. RegionLoaded is
// never called, so GetGridExtraFeatures and AddScriptEngines do not run and the
// recording carries no key from either.
//
// ReadScriptSyntax (450-493) looks for a file named ScriptSyntax.xml in the
// working directory and caches the UUID it reads in a static field, so the one
// row that turns it on -- script-syntax-file-present, the last default set --
// runs last and every row before it sees a process that has never read the
// file. The recorded shape is the small synthetic one this oracle writes, not
// the 352 KB file the region server's AppData ships, and the 60 the row records
// under syntax_xml_bytes is the length of the byte array the pin's static held,
// read out of the assembly and not off that file.
//
// It writes fixtures/simulator-features/. Ordinary `cargo xtask check` does not
// run it. See README.md.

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
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenCaps;
using Caps = OpenSim.Framework.Capabilities.Caps;

namespace Ferroan.SimulatorFeaturesOracle;

/// <summary>
/// Observations of the pinned <c>SimulatorFeaturesModule</c>: the default
/// feature set, the configuration, the extras modules publish, the cap names
/// <c>RegisterCaps</c> registers and the bytes the <c>SimulatorFeatures</c> GET
/// answers.
/// </summary>
public static class Program
{
    /// <summary>
    /// The agent whose id the handler writes into <c>destination-guide-url</c>.
    /// A fixture key, not a capture: no viewer id appears anywhere in this
    /// recording.
    /// </summary>
    static readonly UUID Agent = new("00000000-0000-0000-0000-000000000918");

    /// <summary>The UUID the synthetic <c>ScriptSyntax.xml</c> carries on its first line.</summary>
    static readonly UUID SyntaxId = new("3c5411df-387f-39c3-345f-4e1b7c7e7c45");

    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    /// <summary>
    /// <c>OSHttpServer.HttpResponse.DefaultContentType</c>, the content type the
    /// pin's own HTTP layer writes when a handler leaves the response unset —
    /// which <c>HandleSimulatorFeaturesRequest</c> does on every path. Read from
    /// the pinned assembly rather than transcribed, as the estate-access oracle
    /// reads it.
    /// </summary>
    static readonly FieldInfo DefaultContentTypeField =
        typeof(OSHttpServer.HttpResponse)
            .GetField("DefaultContentType", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("OSHttpServer.HttpResponse has no DefaultContentType");

    static readonly FieldInfo FeaturesField =
        typeof(SimulatorFeaturesModule).GetField("m_features", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SimulatorFeaturesModule has no m_features");

    static readonly MethodInfo DeepCopyMethod =
        typeof(SimulatorFeaturesModule).GetMethod("DeepCopy", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SimulatorFeaturesModule has no DeepCopy");

    /// <summary>
    /// The two static fields <c>ReadScriptSyntax</c> caches into (73-74). They
    /// are process-wide, so a row that reads the file changes what every later
    /// row sees; the recording names their state before each row that can
    /// change them.
    /// </summary>
    static readonly FieldInfo SyntaxIdField =
        typeof(SimulatorFeaturesModule).GetField("m_scriptSyntaxID", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("SimulatorFeaturesModule has no m_scriptSyntaxID");

    static readonly FieldInfo SyntaxXmlField =
        typeof(SimulatorFeaturesModule).GetField("m_scriptSyntaxXML", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("SimulatorFeaturesModule has no m_scriptSyntaxXML");

    public static int Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: SimulatorFeaturesOracle generate|verify <fixtures/simulator-features> --revision <sha>");
            return 2;
        }
        // The LLSD reals render under the invariant culture the serialiser
        // passes; the run pins en-US like the other oracles so nothing else in
        // the recording can move with the host.
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        // ReadScriptSyntax looks for ScriptSyntax.xml in the working directory,
        // and the row that turns it on writes one there.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        string revision = Revision(args);
        string directory = args[1];
        Directory.CreateDirectory(directory);
        JsonObject document = new()
        {
            ["revision"] = revision,
            ["registration"] = Registration(),
            ["requests"] = Requests(),
            ["store"] = Store(),
            ["defaults"] = Defaults(),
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
                $"simulator-features: {document["registration"]!.AsArray().Count} registrations, "
                + $"{document["requests"]!.AsArray().Count} requests, "
                + $"{document["store"]!.AsArray().Count} store rows, "
                + $"{document["defaults"]!.AsArray().Count} default sets, digest {digest}");
            return 0;
        }
        string stored = File.ReadAllText(Path.Combine(directory, "cases.json"));
        string storedDigest = File.ReadAllText(Path.Combine(directory, "digest.txt")).Trim();
        if (stored != text || storedDigest != digest)
        {
            Console.Error.WriteLine("simulator-features: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(Path.Combine(directory, "revision.txt"))
            ? File.ReadAllText(Path.Combine(directory, "revision.txt")).Trim()
            : "";
        if (storedRevision != revision)
        {
            Console.Error.WriteLine("simulator-features: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"simulator-features: fixture matches at {revision}");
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

    /// <summary>
    /// <c>RegisterCaps</c> (232-246) for a module that has been initialised and
    /// for one that has not. Neither row runs with a <c>ScriptSyntax.xml</c> in
    /// the working directory, and both record that rather than assuming it:
    /// <c>ReadScriptSyntax</c> caches into <c>static</c> fields, so the one row
    /// that turns the leg on is the last default set and a registration row
    /// placed after it would record a cache no fresh process ever holds. The
    /// path each handler is minted is a <c>UUID.Random()</c>, so it is recorded
    /// as a shape and not as a value.
    /// </summary>
    static JsonArray Registration()
    {
        var rows = new JsonArray();
        rows.Add(RegistrationRow("initialised-no-syntax-file", true));
        rows.Add(RegistrationRow("uninitialised", false));
        return rows;
    }

    /// <summary>
    /// One registration row. <c>syntax_file_present</c> is measured at the row
    /// rather than passed in: it was a parameter once, and both callers passed
    /// <c>false</c>, so the write-and-delete branch behind it was dead and no
    /// registration row had ever run with the cache warm. The field stays
    /// because the fixture records it and the digest covers it, and because a
    /// registration row that did find the file would record a different
    /// <c>syntax_id_before</c> -- which is the state the last default set
    /// measures, not this one.
    /// </summary>
    static JsonObject RegistrationRow(string name, bool initialised)
    {
        string syntaxPath = Path.Combine(AppContext.BaseDirectory, "ScriptSyntax.xml");
        SimulatorFeaturesModule module = New(initialised ? Shipped() : null);
        OracleServer server = new();
        Caps caps = new(server, "127.0.0.1", 9000, "/CAPS/oracle/", Agent, "Oracle");
        module.RegisterCaps(Agent, caps);
        var names = new JsonArray();
        foreach (string cap in caps.CapsHandlers.Caps)
            names.Add(cap);
        var paths = caps.CapsHandlers.GetCapsLocalPaths();
        bool pathIsUuid = true;
        int pathLength = -1;
        foreach (KeyValuePair<string, string> pair in paths)
        {
            pathLength = pair.Value.Length;
            if (!pair.Value.StartsWith("/", StringComparison.Ordinal)
                || !UUID.TryParse(pair.Value.Substring(1), out _))
            {
                pathIsUuid = false;
            }
        }
        var registered = new JsonObject();
        foreach (KeyValuePair<string, string> pair in paths)
        {
            // The path is minted by `UUID.Random()` (235), so its literal
            // value differs on every run and would move the digest: two runs
            // of the same revision would not verify against each other. What
            // is recorded is the shape every name's path has, and
            // `path_is_uuid_shape` and `path_length` measure it for the whole
            // map beside this.
            string value = pair.Value;
            registered[pair.Key] = value.StartsWith("/", StringComparison.Ordinal)
                && UUID.TryParse(value.Substring(1), out _)
                    ? "/<uuid>"
                    : "<not-a-uuid>";
        }
        return new JsonObject
        {
            ["name"] = name,
            ["initialised"] = initialised,
            ["syntax_file_present"] = File.Exists(syntaxPath),
            ["syntax_id_before"] = SyntaxIdField.GetValue(null) is UUID id ? id.ToString() : "null",
            ["syntax_xml_before"] = SyntaxXmlField.GetValue(null) is null ? "null" : "set",
            ["caps"] = names,
            ["paths"] = registered,
            ["path_is_uuid_shape"] = pathIsUuid,
            ["path_length"] = pathLength,
            ["listener_has_every_path"] = paths.Values.All(
                path => server.Find(path) is not null),
        };
    }

    /// <summary>
    /// The cap's answer for each shape of request the pin's handler branches
    /// on: a GET without the TPBR flag, the same GET with it, a POST, and a GET
    /// over a map that already carries a <c>destination-guide-url</c> with the
    /// <c>[USERID]</c> placeholder in it.
    /// </summary>
    static JsonArray Requests()
    {
        var rows = new JsonArray();
        rows.Add(RequestRow("get-no-tpbr", "GET", false, null));
        rows.Add(RequestRow("get-tpbr", "GET", true, null));
        rows.Add(RequestRow("post-is-404", "POST", false, null));
        rows.Add(RequestRow("destination-guide", "GET", false,
            "http://guide.example/map?uuid=[USERID]&x=1"));
        rows.Add(RequestRow("destination-guide-no-placeholder", "GET", false,
            "http://guide.example/map"));
        rows.Add(RequestRow("destination-guide-empty", "GET", false, ""));
        // The two rows over a store nothing has filled: the module's own map at 66,
        // before `AddDefaultFeatures` (172-230) writes into it. They are the rows a
        // viewer's bytes can be compared against literally, because every key both
        // sides state is in them and the keys Ferroan omits are not.
        rows.Add(RequestRow("get-over-an-uninitialised-store", "GET", false, null,
            initialised: false));
        rows.Add(RequestRow("get-tpbr-over-an-uninitialised-store", "GET", true, null,
            initialised: false));
        // The one row whose `OpenSimExtras` is an array and not a map, which is the
        // state the untested casts at 337-343 meet. The pin's answer is measured and
        // not assumed: whatever the handler's catch turns it into is recorded beside
        // the status and the body.
        rows.Add(RequestRow("get-with-extras-that-are-not-a-map", "GET", false, null,
            extrasAreArray: true));
        return rows;
    }

    static JsonObject RequestRow(
        string name,
        string method,
        bool tpbr,
        string destinationGuide,
        bool initialised = true,
        bool extrasAreArray = false)
    {
        SimulatorFeaturesModule module = New(initialised ? Shipped() : null);
        if (destinationGuide is not null)
        {
            module.AddOpenSimExtraFeature("destination-guide-url",
                Value("<string>" + Escape(destinationGuide) + "</string>"));
        }
        if (extrasAreArray)
        {
            module.AddFeature("OpenSimExtras", Value("<array><integer>1</integer></array>"));
        }
        OracleServer server = new();
        Caps caps = new(server, "127.0.0.1", 9000, "/CAPS/oracle/", Agent, "Oracle");
        module.RegisterCaps(Agent, caps);
        string path = caps.CapsHandlers.GetCapsLocalPaths()["SimulatorFeatures"];
        ISimpleStreamHandler handler = server.Find(path)
            ?? throw new InvalidOperationException("SimulatorFeatures registered no handler");
        if (tpbr)
            caps.Flags |= Caps.CapsFlags.TPBR;
        StubResponse response = new();
        handler.Handle(new PostedBody(method, path), response);
        byte[] body = response.RawBuffer ?? Array.Empty<byte>();
        var keys = new JsonArray();
        var entries = new JsonArray();
        var extrasKeys = new JsonArray();
        var extrasEntries = new JsonArray();
        if (response.StatusCode == 200)
        {
            OSD copy = OSDParser.DeserializeLLSDXml(body);
            DescribeInto(copy as OSDMap, keys, entries, extrasKeys, extrasEntries);
        }
        var headers = new JsonObject();
        foreach (KeyValuePair<string, string> header in response.Headers)
            headers[header.Key] = header.Value;
        return new JsonObject
        {
            ["name"] = name,
            ["method"] = method,
            ["tpbr"] = tpbr,
            ["destination_guide"] = destinationGuide,
            ["status"] = response.StatusCode,
            ["content_type"] = response.ContentType
                ?? (string)DefaultContentTypeField.GetValue(null),
            ["headers"] = headers,
            ["body"] = Encoding.UTF8.GetString(body),
            ["body_bytes"] = body.Length,
            ["body_sha256"] = Convert.ToHexString(SHA256.HashData(body)).ToLowerInvariant(),
            ["keys"] = keys,
            ["entries"] = entries,
            ["extras_keys"] = extrasKeys,
            ["extras_entries"] = extrasEntries,
        };
    }

    /// <summary>
    /// The seven methods of <c>ISimulatorFeaturesModule</c> the store exposes
    /// (248-306) and the private <c>DeepCopy</c> beside them (308-316), each
    /// over a state the pin's own guards choose: a fresh module with no
    /// defaults, a module with them, a map whose <c>OpenSimExtras</c> is not a
    /// map, and a miss.
    /// </summary>
    static JsonArray Store()
    {
        var rows = new JsonArray();
        // AddFeature on a store nothing has filled: the pin's
        // AddOpenSimExtraFeature (254-268) takes the else branch and creates the
        // map, while AddFeature (248-252) writes the key where it stands.
        rows.Add(StoreRow("add-feature-on-an-empty-store", filled: false, publish: false));
        rows.Add(StoreRow("add-extra-on-an-empty-store", filled: false, publish: true));
        rows.Add(StoreRow("add-feature-over-a-filled-store", filled: true, publish: false));
        rows.Add(StoreRow("add-extra-over-a-filled-store", filled: true, publish: true));
        rows.Add(StoreRow("extras-that-are-not-a-map", filled: true, publish: true, overwriteExtras: true));
        rows.Add(StoreRow("rewrite-keeps-the-position", filled: true, publish: false, rewrite: true));
        rows.Add(StoreRow("remove-and-miss", filled: true, publish: false, remove: true));
        rows.Add(StoreRow("deep-copy-is-independent", filled: true, publish: false, deepCopy: true));
        return rows;
    }

    /// <summary>
    /// One <c>AddOpenSimExtraFeature</c> (254-268), and what it did. The pin's
    /// own <c>extrasMap = extra as OSDMap</c> at 260 answers null when
    /// <c>OpenSimExtras</c> holds something that is not a map, and 266 then
    /// writes through that null and throws, so on the one row that puts an array
    /// there the call does not publish. The exception type is recorded and the
    /// row carries on, because the three readers below are the pin's
    /// pattern-matched ones (287, 296) and answer false on that state rather
    /// than throwing too: what is measured is the writer's fault and not the
    /// readers'.
    /// </summary>
    static void ExtrasCall(
        JsonObject row,
        string field,
        SimulatorFeaturesModule module,
        string name,
        string valueXml)
    {
        try
        {
            module.AddOpenSimExtraFeature(name, Value(valueXml));
            row[field] = "published";
        }
        catch (Exception error)
        {
            row[field] = "threw " + error.GetType().FullName;
        }
    }

    /// <summary>
    /// A value parsed the way a publishing module parses one. <c>OSDParser.
    /// DeserializeLLSDXml</c> reads a whole LLSD document and answers <c>OSD.
    /// Null()</c> for a fragment, so a bare <c>&lt;string&gt;stored&lt;
    /// /string&gt;</c> stores an undef and every row below would record a value
    /// the writer never wrote; the wrapper is what makes the recorded value the
    /// one the module was asked to store.
    /// </summary>
    static OSD Value(string xml) => OSDParser.DeserializeLLSDXml(
        Encoding.UTF8.GetBytes("<llsd>" + xml + "</llsd>"));

    static JsonObject StoreRow(
        string name,
        bool filled,
        bool publish,
        bool overwriteExtras = false,
        bool rewrite = false,
        bool remove = false,
        bool deepCopy = false)
    {
        SimulatorFeaturesModule module = New(filled ? Shipped() : null);
        var row = new JsonObject { ["name"] = name, ["filled"] = filled };
        if (overwriteExtras)
            module.AddFeature("OpenSimExtras", Value("<array><integer>1</integer></array>"));
        if (publish)
            ExtrasCall(row, "published_extra", module, "probe-extra", "<string>published</string>");
        else if (!overwriteExtras)
            module.AddFeature("probe-feature", Value("<string>stored</string>"));
        if (rewrite)
        {
            module.AddFeature("MaxAgentGroups", Value("<integer>61</integer>"));
            ExtrasCall(row, "rewritten_extra", module, "MaxSimHeight", "<real>50001</real>");
        }
        if (remove)
            row["removed_present"] = module.RemoveFeature("MaxAgentGroups");
        row["removed_absent"] = module.RemoveFeature("no-such-feature");

        OSD lookedUp;
        row["try_get_present"] = module.TryGetFeature("MaxAgentGroups", out lookedUp)
            ? Describe(lookedUp)
            : Null();
        OSD missing;
        row["try_get_absent"] = module.TryGetFeature("no-such-feature", out missing)
            ? Describe(missing)
            : Null();
        row["try_get_absent_left_the_out_null"] = missing is null;
        OSD extra;
        row["try_get_extra_present"] = module.TryGetOpenSimExtraFeature("MaxSimHeight", out extra)
            ? Describe(extra)
            : Null();
        row["try_get_extra_absent"] = module.TryGetOpenSimExtraFeature("no-such-extra", out extra);
        row["contains_present"] = module.OpenSimExtraFeatureContains("MaxSimHeight");
        row["contains_absent"] = module.OpenSimExtraFeatureContains("no-such-extra");
        row["contains_a_top_level_key"] = module.OpenSimExtraFeatureContains("MaxAgentGroups");

        if (deepCopy)
        {
            // The handler's own copy: mutate it and read the store back through
            // the two readers that take `m_features` themselves, so a shallow copy
            // cannot pass for a deep one. `GetFeatures` is measured beside them and
            // beside the field itself, because the three readers of one map are not
            // the same witness and the row should say which answers what.
            OSDMap copy = (OSDMap)DeepCopyMethod.Invoke(module, null);
            copy["probe-copy"] = true;
            if (copy.TryGetValue("OpenSimExtras", out OSD oe) && oe is OSDMap exm)
                exm["probe-copy-extra"] = true;
            row["copy_keys"] = CountOf(copy);
            row["copy_took_the_key"] = copy.ContainsKey("probe-copy");
            row["copy_took_the_extra"] = copy.TryGetValue("OpenSimExtras", out OSD copiedExtras)
                && copiedExtras is OSDMap copiedExtrasMap
                && copiedExtrasMap.ContainsKey("probe-copy-extra");
            row["store_took_the_key"] = module.TryGetFeature("probe-copy", out _);
            row["store_took_the_extra"] = module.TryGetOpenSimExtraFeature("probe-copy-extra", out _);
            row["store_still_holds_the_original"] = module.TryGetFeature("MaxAgentGroups", out _);
            row["get_features_keys"] = CountOf(module.GetFeatures());
            row["get_features_took_the_key"] = module.GetFeatures().ContainsKey("probe-copy");
            row["get_features_holds_the_original"] =
                module.GetFeatures().ContainsKey("MaxAgentGroups");
            row["m_features_holds_the_original"] =
                ((OSDMap)FeaturesField.GetValue(module)).ContainsKey("MaxAgentGroups");
        }

        OSDMap features = (OSDMap)FeaturesField.GetValue(module);
        row["keys"] = KeyList(features);
        row["entries"] = EntryList(features);
        row["extras_keys"] = ExtrasKeyList(features);
        row["extras_entries"] = ExtrasEntryList(features);
        byte[] xml = OSDParser.SerializeLLSDXmlToBytes(features);
        row["body"] = Encoding.UTF8.GetString(xml);
        row["body_bytes"] = xml.Length;
        row["body_sha256"] = Convert.ToHexString(SHA256.HashData(xml)).ToLowerInvariant();
        return row;
    }

    /// <summary>
    /// The default set <c>AddDefaultFeatures</c> (172-230) fills, for each shape
    /// of <c>[SimulatorFeatures]</c> <c>Initialise</c> (78-89) reads. The last
    /// row runs after a <c>ScriptSyntax.xml</c> has been written into the working
    /// directory, which is the state the region server's AppData puts the process
    /// in; it is last because the UUID <c>ReadScriptSyntax</c> reads is cached in
    /// a static field.
    /// </summary>
    static JsonArray Defaults()
    {
        var rows = new JsonArray();
        rows.Add(DefaultRow("no-section", "[Startup]\n"));
        rows.Add(DefaultRow("section-without-the-key", "[SimulatorFeatures]\nOther = true\n"));
        rows.Add(DefaultRow("export-supported-true", "[SimulatorFeatures]\nExportSupported = true\n"));
        rows.Add(DefaultRow("export-supported-false", "[SimulatorFeatures]\nExportSupported = false\n"));
        rows.Add(DefaultRow("script-syntax-false", "[SimulatorFeatures]\nScriptSyntax = false\n"));
        rows.Add(ExportGarbage());
        rows.Add(SyntaxFile());
        return rows;
    }

    static JsonObject DefaultRow(string name, string config)
    {
        SimulatorFeaturesModule module = New(LoadIni(config));
        var row = new JsonObject { ["name"] = name, ["config"] = config };
        FillBody(row, module);
        return row;
    }

    /// <summary>
    /// <c>config.GetBoolean</c> over a value that is neither <c>true</c> nor
    /// <c>false</c>. Nini throws out of <c>Initialise</c>, so the module never
    /// fills its defaults and the region never starts: the row records the
    /// exception type and the empty store rather than a body.
    /// </summary>
    static JsonObject ExportGarbage()
    {
        var row = new JsonObject
        {
            ["name"] = "export-supported-not-a-boolean",
            ["config"] = "[SimulatorFeatures]\nExportSupported = maybe\n",
        };
        try
        {
            SimulatorFeaturesModule module = New(LoadIni(
                "[SimulatorFeatures]\nExportSupported = maybe\n"));
            row["initialised"] = true;
            FillBody(row, module);
        }
        catch (Exception error)
        {
            row["initialised"] = false;
            row["exception"] = error.GetType().FullName;
        }
        return row;
    }

    /// <summary>
    /// The one row that turns the script-syntax leg on: a <c>ScriptSyntax.xml</c>
    /// in the working directory whose first line is a UUID. <c>ReadScriptSyntax</c>
    /// (450-493) caches that UUID and the rest of the file in static fields, so
    /// this row also records what a later module in the same process would see.
    /// </summary>
    static JsonObject SyntaxFile()
    {
        string syntaxPath = Path.Combine(AppContext.BaseDirectory, "ScriptSyntax.xml");
        File.WriteAllText(syntaxPath, SyntaxId.ToString() + "\n<llsd><map><key>probe</key><integer>2</integer></map></llsd>\n");
        try
        {
            var row = new JsonObject
            {
                ["name"] = "script-syntax-file-present",
                ["config"] = "[Startup]\n",
                ["syntax_file_sha256"] = Convert.ToHexString(
                    SHA256.HashData(File.ReadAllBytes(syntaxPath))).ToLowerInvariant(),
            };
            SimulatorFeaturesModule module = New(Shipped());
            row["syntax_id_after"] = SyntaxIdField.GetValue(null) is UUID id ? id.ToString() : "null";
            row["syntax_xml_bytes"] = SyntaxXmlField.GetValue(null) is byte[] xml ? xml.Length : -1;
            OracleServer server = new();
            Caps caps = new(server, "127.0.0.1", 9000, "/CAPS/oracle/", Agent, "Oracle");
            module.RegisterCaps(Agent, caps);
            var names = new JsonArray();
            foreach (string cap in caps.CapsHandlers.Caps)
                names.Add(cap);
            row["caps"] = names;
            FillBody(row, module);
            return row;
        }
        finally
        {
            File.Delete(syntaxPath);
        }
    }

    static void FillBody(JsonObject row, SimulatorFeaturesModule module)
    {
        OSDMap features = (OSDMap)FeaturesField.GetValue(module);
        row["keys"] = KeyList(features);
        row["entries"] = EntryList(features);
        row["extras_keys"] = ExtrasKeyList(features);
        row["extras_entries"] = ExtrasEntryList(features);
        byte[] xml = OSDParser.SerializeLLSDXmlToBytes(features);
        row["body"] = Encoding.UTF8.GetString(xml);
        row["body_bytes"] = xml.Length;
        row["body_sha256"] = Convert.ToHexString(SHA256.HashData(xml)).ToLowerInvariant();
    }

    // ------------------------------------------------------------- rendering

    /// <summary>The number of entries one <c>OSDMap</c> holds, counted by
    /// enumeration so the row does not depend on which member of the interface
    /// the package exposes.</summary>
    static int CountOf(OSDMap map)
    {
        int count = 0;
        foreach (KeyValuePair<string, OSD> pair in map)
            count++;
        return count;
    }

    static JsonArray KeyList(OSDMap map)
    {
        var array = new JsonArray();
        foreach (KeyValuePair<string, OSD> pair in map)
            array.Add(pair.Key);
        return array;
    }

    static JsonArray EntryList(OSDMap map)
    {
        var array = new JsonArray();
        foreach (KeyValuePair<string, OSD> pair in map)
            array.Add(new JsonObject { ["key"] = pair.Key, ["value"] = Describe(pair.Value) });
        return array;
    }

    static JsonArray ExtrasKeyList(OSDMap map)
    {
        var array = new JsonArray();
        if (map.TryGetValue("OpenSimExtras", out OSD extras) && extras is OSDMap extrasMap)
        {
            foreach (KeyValuePair<string, OSD> pair in extrasMap)
                array.Add(pair.Key);
        }
        return array;
    }

    static JsonArray ExtrasEntryList(OSDMap map)
    {
        var array = new JsonArray();
        if (map.TryGetValue("OpenSimExtras", out OSD extras) && extras is OSDMap extrasMap)
        {
            foreach (KeyValuePair<string, OSD> pair in extrasMap)
                array.Add(new JsonObject { ["key"] = pair.Key, ["value"] = Describe(pair.Value) });
        }
        return array;
    }

    /// <summary>
    /// The structure of one stored value: its runtime type and, for the two
    /// container types, its children in the order the pin's dictionary holds
    /// them. A scalar's own text is not read here — the whole document's XML is
    /// recorded beside it, so the value is compared as bytes the pin's
    /// serialiser wrote and not through a guess at the OSD subclass.
    /// </summary>
    static JsonObject Describe(OSD value)
    {
        var node = new JsonObject { ["type"] = value is null ? "null" : value.GetType().Name };
        switch (value)
        {
            case OSDMap map:
            {
                var entries = new JsonArray();
                foreach (KeyValuePair<string, OSD> pair in map)
                {
                    entries.Add(new JsonObject { ["key"] = pair.Key, ["value"] = Describe(pair.Value) });
                }
                node["entries"] = entries;
                break;
            }
            case OSDArray array:
            {
                var items = new JsonArray();
                foreach (OSD item in array)
                    items.Add(Describe(item));
                node["items"] = items;
                break;
            }
        }
        return node;
    }

    static void DescribeInto(
        OSDMap map,
        JsonArray keys,
        JsonArray entries,
        JsonArray extrasKeys,
        JsonArray extrasExtras)
    {
        if (map is null)
            return;
        foreach (KeyValuePair<string, OSD> pair in map)
        {
            keys.Add(pair.Key);
            entries.Add(new JsonObject { ["key"] = pair.Key, ["value"] = Describe(pair.Value) });
        }
        if (map.TryGetValue("OpenSimExtras", out OSD extras) && extras is OSDMap extrasMap)
        {
            foreach (KeyValuePair<string, OSD> pair in extrasMap)
            {
                extrasKeys.Add(pair.Key);
                extrasExtras.Add(new JsonObject { ["key"] = pair.Key, ["value"] = Describe(pair.Value) });
            }
        }
    }

    static JsonObject Null() => new() { ["type"] = "null" };

    // ------------------------------------------------------------- harness

    /// <summary>
    /// A module with <c>Initialise</c> run over the shipped defaults, or — for
    /// the <c>initialised: false</c> registration row — one never initialised,
    /// whose store is therefore empty.
    /// </summary>
    static SimulatorFeaturesModule New(IConfigSource source)
    {
        var module = new SimulatorFeaturesModule();
        if (source is not null)
            module.Initialise(source);
        return module;
    }

    static IConfigSource Shipped() => LoadIni("[Startup]\n");

    /// <summary>
    /// The pin reads its sections from files; the same reader takes the text
    /// through a temp file rather than a stream constructor whose load timing
    /// this oracle should not depend on, as the money oracle does.
    /// </summary>
    static IConfigSource LoadIni(string text)
    {
        string dir = Path.Combine(Path.GetTempPath(),
            "ferroan-simulator-features-oracle-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        string path = Path.Combine(dir, "simulator-features.ini");
        File.WriteAllText(path, text);
        return new IniConfigSource(path);
    }

    static string Escape(string text) => text
        .Replace("&", "&amp;", StringComparison.Ordinal)
        .Replace("<", "&lt;", StringComparison.Ordinal)
        .Replace(">", "&gt;", StringComparison.Ordinal);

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
        public PostedBody(string method, string path)
        {
            HttpMethod = method;
            RawUrl = path;
            UriPath = path;
            Url = new Uri("http://127.0.0.1:9000" + path);
            RemoteIPEndPoint = new IPEndPoint(IPAddress.Loopback, 9);
        }

        public string[] AcceptTypes { get; } = Array.Empty<string>();
        public Encoding ContentEncoding { get; } = Encoding.UTF8;
        public long ContentLength => 0;
        public long ContentLength64 => 0;
        public string ContentType { get; } = "text/html";
        public bool HasEntityBody => false;
        public NameValueCollection Headers { get; } = new NameValueCollection();
        public string HttpMethod { get; }
        public Stream InputStream { get; } = new MemoryStream();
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
        public string UserAgent { get; } = "simulator-features-oracle";
        public double ArrivalTS => 0;
    }

    /// <summary>
    /// Enough of <see cref="IOSHttpResponse"/> for the capability handler, which
    /// writes only <c>RawBuffer</c> and <c>StatusCode</c>. The pin's own
    /// <c>OSHttpResponse</c> delegates to an inner response its parameterless
    /// constructor leaves null, so the stub is the honest double here.
    /// </summary>
    sealed class StubResponse : IOSHttpResponse
    {
        public readonly Dictionary<string, string> Headers = new(StringComparer.Ordinal);

        public string ContentType { get; set; }
        public long ContentLength { get; set; }
        public long ContentLength64 { get; set; }
        public Encoding ContentEncoding { get; set; }
        public bool KeepAlive { get; set; }
        public int KeepAliveTimeout { get; set; }
        public Stream OutputStream => null;
        public string ProtocolVersion { get; set; }
        public int Priority { get; set; }
        public byte[] RawBuffer { get; set; }
        public int RawBufferStart { get; set; }
        public int RawBufferLen { get; set; }
        public Stream Body => null;
        public bool SendChunked { get; set; }
        public int StatusCode { get; set; }
        public string StatusDescription { get; set; }
        public double RequestTS => 0;

        public void Redirect(string url, HttpStatusCode redirStatusCode = HttpStatusCode.Redirect)
        {
            throw new NotSupportedException("the capability handler does not redirect");
        }

        public void AddHeader(string key, string value) => Headers[key] = value;
    }
}