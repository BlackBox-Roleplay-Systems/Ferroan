// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Collections.Specialized;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Messages.Linden;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Framework.Console;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

namespace Ferroan.ParcelPropsCapOracle;

/// <summary>
/// Observations of the pinned <c>ParcelPropertiesUpdate</c> cap: the HTTP
/// statuses <c>LandManagementModule.ProcessPropertiesUpdate</c> (2093-2191)
/// answers, the <c>LandData</c> each body stores, the <c>see_avs</c> triad
/// rule, the <c>obscure_moap</c> key, the per-key answers of the generated
/// <c>ParcelPropertiesUpdateMessage.Deserialize</c>, and the cap
/// registration <c>EventManagerOnRegisterCaps</c> (2083-2091) leaves on the
/// listener.
/// </summary>
/// <remarks>
/// The program runs the pin's own module over a real test scene: the request
/// rows drive the handler the pin registered for the cap — found through
/// <c>TriggerOnRegisterCaps</c> and the listener's own handler table — with
/// the LLSD XML body the pin's own encoder wrote, the land list and the
/// client manager filled by reflection so <c>TryGetClient</c> and
/// <c>m_landList.TryGetValue</c> read what a running region holds, and the
/// stored row is the <c>LandData</c> the module's <c>UpdateLandObject</c>
/// (252-276) left on the injected land object. The conversion rows run the
/// pin's <c>Deserialize</c> over the map the pin's XML parser read back from
/// the same encoder, the exact order <c>ProcessPropertiesUpdate</c> runs
/// (2109-2121). Nothing here is a transcription of the C#.
/// </remarks>
public static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID RegionId = new("00000000-0000-0000-0000-000000000076");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Scope = Id("5c0c");

    const int RegionSize = 256;

    /// <summary>
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64), as the Q647
    /// parcel oracle sets them: every row stores them, so the recorded flags
    /// show the delta arithmetic and not the zero a default-flags parcel
    /// produces under a full-delta save.
    /// </summary>
    const uint BaseFlags = 0x2800_204b;

    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    static readonly FieldInfo LandListField =
        typeof(LandManagementModule).GetField("m_landList", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("LandManagementModule has no m_landList");

    static readonly FieldInfo LandGlobalIdsField =
        typeof(LandManagementModule).GetField("m_landGlobalIDs", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("LandManagementModule has no m_landGlobalIDs");

    static readonly FieldInfo LandIdListField =
        typeof(LandManagementModule).GetField("m_landIDList", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("LandManagementModule has no m_landIDList");

    static readonly FieldInfo ClientManagerField =
        typeof(SceneBase).GetField("m_clientManager", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SceneBase has no m_clientManager");

    /// <summary>
    /// <c>OSHttpServer.HttpResponse.DefaultContentType</c> (10), the content
    /// type the pin's own HTTP layer writes when a handler leaves the
    /// response unset — which <c>ProcessPropertiesUpdate</c> does on every
    /// path. Read from the pinned assembly rather than transcribed, as the
    /// estate-access and object-media oracles read it.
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
                "usage: ParcelPropsCapOracle generate|verify <fixtures/parcel-props-cap> --revision <sha>");
            return 2;
        }
        // The pin's own en-US pinning, as the Q647 parcel oracle does: the
        // string conversions (Vector3.Parse, the integer string arms) read
        // the current culture, and nothing in the recording may move with
        // the host.
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        // The date arms' host zone: the pin's XML parser reads a Z date
        // into local wall clock and Utils.DateTimeToUnixTime subtracts a
        // naive epoch, so a recorded date moves with the host's zone (the
        // first recording held 1734510000 for 13:20Z on an EST host, five
        // hours off true UTC). Pin UTC before the first timezone read, as
        // the culture pin pins en-US, and the recording moves with nothing.
        Environment.SetEnvironmentVariable("TZ", "UTC");
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        string revision = Revision(args);
        string directory = args[1];
        Directory.CreateDirectory(directory);
        // AddRegion (152-183) registers the console commands, which reads
        // MainConsole.Instance (2700); the pin's own console class stands in
        // for the region's, and the previous one goes back afterwards.
        ICommandConsole previous = MainConsole.Instance;
        MainConsole.Instance = new LocalConsole("parcel-props-cap-oracle");
        JsonObject document;
        try
        {
            document = new JsonObject
            {
                ["registration"] = Registration(),
                ["conversions"] = Conversions(),
                ["requests"] = Requests(),
            };
        }
        finally
        {
            MainConsole.Instance = previous;
        }
        string text = document.ToJsonString(Json) + "\n";
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
            .ToLowerInvariant();
        if (args[0] == "generate")
        {
            File.WriteAllText(Path.Combine(directory, "cases.json"), text, new UTF8Encoding(false));
            File.WriteAllText(Path.Combine(directory, "digest.txt"), digest + "\n");
            File.WriteAllText(Path.Combine(directory, "revision.txt"), revision + "\n");
            Console.WriteLine(
                $"parcel-props-cap: {document["registration"]!.AsArray().Count} registrations, "
                + $"{document["conversions"]!.AsArray().Count} conversions, "
                + $"{document["requests"]!.AsArray().Count} requests, digest {digest}");
            return 0;
        }
        string stored = File.ReadAllText(Path.Combine(directory, "cases.json"));
        string storedDigest = File.ReadAllText(Path.Combine(directory, "digest.txt")).Trim();
        if (stored != text || storedDigest != digest)
        {
            Console.Error.WriteLine("parcel-props-cap: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(Path.Combine(directory, "revision.txt"))
            ? File.ReadAllText(Path.Combine(directory, "revision.txt")).Trim()
            : "";
        if (storedRevision != revision)
        {
            Console.Error.WriteLine("parcel-props-cap: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"parcel-props-cap: fixture matches at {revision}");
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

    // ------------------------------------------------------------- registration

    /// <summary>
    /// <c>EventManagerOnRegisterCaps</c> (2083-2092) registers both caps on
    /// every agent's cap set. The literal paths are never recorded: the pin
    /// mints them with <c>UUID.Random()</c>, so no two runs agree.
    /// </summary>
    static JsonArray Registration()
    {
        var world = new World();
        var server = new OracleServer();
        var caps = new OpenSim.Framework.Capabilities.Caps(
            server, "127.0.0.1", 9000, "/CAPS/oracle/", ParcelOwner, "Oracle");
        world.Scene.EventManager.TriggerOnRegisterCaps(ParcelOwner, caps);
        IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
        var rows = new JsonArray();
        foreach (string name in new[] { "RemoteParcelRequest", "ParcelPropertiesUpdate" })
        {
            string path = paths.Contains(name) ? (string)paths[name] : null;
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["registered"] = path != null,
                ["path_is_uuid"] = path != null && path.Length == 37 && path[0] == '/'
                    && UUID.TryParse(path.Substring(1), out _),
                ["listener_has_path"] = path != null && server.Find(path) != null,
            });
        }
        return rows;
    }

    // -------------------------------------------------------------- conversions

    /// <summary>
    /// One key family per row: the map the row sends, the pin's XML round
    /// trip (2113), and every public property of the message the pin's
    /// <c>Deserialize</c> filled — or the exception type it threw, which for
    /// a string <c>Vector3.Parse</c> refuses is the 400 the handler's first
    /// catch answers.
    /// </summary>
    static JsonArray Conversions()
    {
        var rows = new JsonArray();
        rows.Add(Conversion("empty-map", Map()));
        rows.Add(Conversion("int-strings", Map(
            ("category", "300"),
            ("local_id", "7"),
            ("media_width", "-2.7"),
            ("media_height", "abc"))));
        rows.Add(Conversion("int-reals-ties", Map(
            ("category", 2.5),
            ("local_id", 1.5),
            ("media_width", 0.5),
            ("media_height", -0.5))));
        rows.Add(Conversion("int-reals-clamps", Map(
            ("category", 3e9),
            ("local_id", -3e9),
            ("media_width", double.NaN),
            ("media_height", 0.0))));
        rows.Add(Conversion("int-date", Map(
            ("local_id", new DateTime(2024, 12, 18, 13, 20, 0, DateTimeKind.Utc)))));
        rows.Add(Conversion("uint-strings", Map(
            ("sale_price", "3000000000"),
            ("pass_price", "5000000000"),
            ("parcel_flags", "-1"),
            ("landing_type", "abc"))));
        rows.Add(Conversion("uint-reals", Map(
            ("sale_price", 2.5),
            ("pass_price", 3.5),
            ("parcel_flags", 4294967296.0),
            ("landing_type", double.NaN))));
        rows.Add(Conversion("uint-date", Map(
            ("sale_price", new DateTime(2024, 12, 18, 13, 20, 0, DateTimeKind.Utc)))));
        // The string arms' remaining questions, settled on the runtime the
        // pin builds against: the floor versus a round for a fractional
        // string, the cast's answer past the type's end, the exponent and
        // the NaN special a double parse may or may not read, and the date
        // arm's cast below zero.
        rows.Add(Conversion("int-string-arms", Map(
            ("local_id", "2.7"),
            ("category", "3000000000"),
            ("media_width", "3000000000"),
            ("media_height", "1e3"),
            ("pass_hours", "NaN"))));
        rows.Add(Conversion("uint-string-arms", Map(
            ("sale_price", "2.7"),
            ("parcel_flags", "4294967297"),
            ("landing_type", "1e3"),
            ("pass_price", new DateTime(1969, 1, 1, 0, 0, 0, DateTimeKind.Utc)))));
        // The specials a double parse reads but the casts may refuse or
        // saturate: NaN and Infinity under the integer and real arms, a
        // space-padded int, and the date arm's (int) of Unix seconds past
        // 2038, where the uint no longer fits the int.
        rows.Add(Conversion("string-specials", Map(
            ("local_id", "NaN"),
            ("category", " 7 "),
            ("media_height", "Infinity"),
            ("parcel_flags", "NaN"),
            ("sale_price", "Infinity"),
            ("pass_hours", "Infinity"))));
        rows.Add(Conversion("date-arms", Map(
            ("local_id", new DateTime(2040, 1, 1, 0, 0, 0, DateTimeKind.Utc)))));
        // The parse policy's last corners: the culture's infinity symbol
        // under the real arm, a hex float under the integer arm, and the
        // component policy under Vector3.Parse's own float parse — which
        // the en-US probe refuses, so the row records the throw, not a
        // message the JSON writer could not carry.
        rows.Add(Conversion("parse-policy", Map(
            ("pass_hours", "∞"),
            ("media_width", "0x1p3"))));
        rows.Add(Conversion("vector-special", Map(
            ("user_location", "1,Infinity,3"))));
        rows.Add(Conversion("bool-strings", Map(
            ("auto_scale", "TRUE"),
            ("media_loop", "0"),
            ("see_avs", ""),
            ("any_av_sounds", "false"),
            ("group_av_sounds", " true "))));
        rows.Add(Conversion("bool-numerics", Map(
            ("auto_scale", 0),
            ("media_loop", 1),
            ("see_avs", 2),
            ("any_av_sounds", 1.5),
            ("group_av_sounds", 0.0))));
        rows.Add(Conversion("bool-content", Map(
            ("auto_scale", Map()),
            ("media_loop", Map(("k", 1))),
            ("see_avs", Arr()),
            ("any_av_sounds", Arr(1, 2)),
            ("group_av_sounds", UUID.Zero))));
        rows.Add(Conversion("bool-content-ii", Map(
            ("auto_scale", Id("f7")),
            ("media_loop", new Uri("https://example.test/x")),
            ("see_avs", new byte[] { 1, 2 }),
            ("any_av_sounds", new DateTime(2024, 12, 18, 13, 20, 0, DateTimeKind.Utc)))));
        rows.Add(Conversion("triad-absent", Map(
            ("name", "No triad"))));
        rows.Add(Conversion("triad-present", Map(
            ("see_avs", false),
            ("any_av_sounds", true),
            ("group_av_sounds", false))));
        rows.Add(Conversion("triad-partial", Map(
            ("see_avs", true))));
        rows.Add(Conversion("uuid-forms", Map(
            ("group_id", "00000000-0000-4000-8000-0000000000f1"),
            ("media_id", "000000000000400080000000000000f2"),
            ("auth_buyer_id", " 00000000-0000-4000-8000-0000000000e1"),
            ("snapshot_id", "{00000000-0000-4000-8000-0000000000f3}"))));
        rows.Add(Conversion("uuid-osd-element", Map(
            ("group_id", Id("f4")),
            ("media_id", "not a uuid"))));
        rows.Add(Conversion("vector3-strings", Map(
            ("user_location", "1,2,3"),
            ("user_look_at", "<1.5,2,3>"))));
        rows.Add(Conversion("vector3-trailing-space", Map(
            ("user_location", "1,2,3 "))));
        rows.Add(Conversion("vector3-array", Map(
            ("user_location", Arr(1, 2, 3)),
            ("user_look_at", Arr(4.5, 5, 6)))));
        rows.Add(Conversion("vector3-throw-four", Map(
            ("user_location", "1,2,3,4"))));
        rows.Add(Conversion("vector3-throw-bound", Map(
            ("user_location", "12,34"))));
        rows.Add(Conversion("float-string", Map(
            ("pass_hours", "2.7"))));
        rows.Add(Conversion("strings", Map(
            ("name", "Café & Land"),
            ("description", "a < b & c > d"),
            ("media_desc", ""),
            ("media_type", "text/html"),
            ("media_url", "https://example.test/a&b"),
            ("music_url", "https://example.test/m"))));
        rows.Add(Conversion("full-message", Map(
            ("auth_buyer_id", "00000000-0000-4000-8000-0000000000e1"),
            ("auto_scale", true),
            ("category", 3),
            ("description", "The full body"),
            ("group_id", "00000000-0000-4000-8000-0000000000f1"),
            ("landing_type", 2),
            ("local_id", 1),
            ("media_desc", "A media description"),
            ("media_height", 256),
            ("media_id", "00000000-0000-4000-8000-0000000000f5"),
            ("media_loop", true),
            ("media_type", "audio/mpeg"),
            ("media_url", "https://example.test/full"),
            ("media_width", 512),
            ("music_url", "https://example.test/full-music"),
            ("name", "Full Save"),
            ("obscure_moap", true),
            ("parcel_flags", 336723974),
            ("pass_hours", 1.5),
            ("pass_price", 25),
            ("privacy", true),
            ("sale_price", 1000),
            ("snapshot_id", "00000000-0000-4000-8000-0000000000f6"),
            ("user_location", "128,128,25"),
            ("user_look_at", "<1,0,0>"))));
        return rows;
    }

    static JsonObject Conversion(string label, OSDMap map)
    {
        // The exact order ProcessPropertiesUpdate runs (2109-2121): the
        // encoder writes the body, the XML parser reads it back, and the
        // message deserializes the map the parser produced.
        string xml;
        OSD parsed;
        try
        {
            xml = OSDParser.SerializeLLSDXmlString(map);
            parsed = OSDParser.DeserializeLLSDXml(new MemoryStream(Encoding.UTF8.GetBytes(xml)));
        }
        catch (Exception ex)
        {
            // A NaN real may not survive the pin's own encoder; the row
            // records what the pin did to the body, not what I meant.
            return new JsonObject
            {
                ["label"] = label,
                ["xml"] = null,
                ["message"] = null,
                ["threw"] = ex.GetType().FullName,
            };
        }
        if (parsed is not OSDMap parsedMap)
            return Thrown(label, xml, new InvalidCastException("the parse is not a map"));
        var message = new ParcelPropertiesUpdateMessage();
        try
        {
            message.Deserialize(parsedMap);
        }
        catch (Exception ex)
        {
            return Thrown(label, xml, ex);
        }
        return new JsonObject
        {
            ["label"] = label,
            ["xml"] = xml,
            ["message"] = DumpMessage(message),
            ["threw"] = null,
        };
    }

    static JsonObject Thrown(string label, string xml, Exception ex) => new()
    {
        ["label"] = label,
        ["xml"] = xml,
        ["message"] = null,
        ["threw"] = ex.GetType().FullName,
    };

    /// <summary>
    /// Every public instance property and field of the generated message, by
    /// its own name: the conversions are read off the class the pin links, not
    /// transcribed from it. The message exposes its keys as public fields, so
    /// both shapes are read and a template that moves a key between them
    /// cannot empty the row. A non-finite float records as its name, because
    /// the JSON writer refuses NaN.
    /// </summary>
    static JsonObject DumpMessage(object message)
    {
        var row = new JsonObject();
        foreach (PropertyInfo property in message.GetType().GetProperties())
        {
            if (property.GetIndexParameters().Length != 0)
                continue;
            row[property.Name] = JsonValueOf(property.GetValue(message));
        }
        foreach (FieldInfo field in message.GetType().GetFields())
        {
            if (!field.IsPublic || field.IsStatic)
                continue;
            row[field.Name] = JsonValueOf(field.GetValue(message));
        }
        return row;
    }

    static JsonNode JsonValueOf(object value) => value switch
    {
        null => null,
        string text => text,
        bool flag => flag,
        UUID id => id.ToString(),
        Vector3 at => JsonSerializer.SerializeToNode(new[] { at.X, at.Y, at.Z }),
        Enum enumeration => JsonValueOf(Convert.ChangeType(enumeration, Enum.GetUnderlyingType(enumeration.GetType()))),
        float single when float.IsNaN(single) || float.IsInfinity(single) => single.ToString(),
        double real when double.IsNaN(real) || double.IsInfinity(real) => real.ToString(),
        float single => single,
        double real => real,
        int number => number,
        long number => number,
        uint number => number,
        ulong number => number,
        short number => number,
        ushort number => number,
        sbyte number => number,
        byte number => number,
        _ => JsonSerializer.SerializeToNode(value),
    };

    // ----------------------------------------------------------------- requests

    static JsonArray Requests()
    {
        var rows = new JsonArray();
        // The method gate (2096-2100) reads before the client lookup.
        rows.Add(Drive("get", "GET", ParcelOwner, client: true, Stored(), Xml(Map(
            ("local_id", 1), ("name", "Never stored"))), presence: false, echo: false));
        rows.Add(Drive("head", "HEAD", ParcelOwner, client: true, Stored(), Xml(Map(
            ("local_id", 1))), presence: false, echo: false));
        // The client lookup (2102-2107) reads before the parse: an agent the
        // scene does not hold is 410 whatever the body carries.
        rows.Add(Drive("absent-agent", "POST", Stranger, client: false, Stored(), Xml(Map(
            ("local_id", 1), ("name", "Nobody stores this"))), presence: false, echo: false));
        rows.Add(Drive("absent-agent-bad-body", "POST", Stranger, client: false, Stored(),
            "not llsd at all", presence: false, echo: false));
        // The first catch (2109-2121): a body that is not LLSD XML, not a
        // map, or whose Vector3 string the parse refuses.
        rows.Add(Drive("bad-xml", "POST", ParcelOwner, client: true, Stored(),
            "not llsd at all", presence: false, echo: false));
        rows.Add(Drive("not-a-map", "POST", ParcelOwner, client: true, Stored(),
            "<llsd><array><integer>1</integer></array></llsd>", presence: false, echo: false));
        rows.Add(Drive("vector3-throw", "POST", ParcelOwner, client: true, Stored(), Xml(Map(
            ("local_id", 1), ("user_location", "1,2,3,4"))), presence: false, echo: false));
        // The parse reads before the land-list lookup (2125-2136), so the
        // throw answers 400 for a parcel that would not be found anyway.
        rows.Add(Drive("vector3-throw-unknown-parcel", "POST", ParcelOwner, client: true, Stored(),
            Xml(Map(("local_id", 999), ("user_location", "1,2,3,4"))),
            presence: false, echo: false));
        // The land-list miss (2131-2136).
        rows.Add(Drive("unknown-parcel", "POST", ParcelOwner, client: true, Stored(), Xml(Map(
            ("local_id", 999), ("name", "No such parcel"))), presence: false, echo: false));
        rows.Add(Drive("empty-map", "POST", ParcelOwner, client: true, Stored(), Xml(Map()),
            presence: false, echo: false));
        // The triad (2168-2180): absent sets all three true; present writes
        // the three keys, each missing one the OSD default of false.
        rows.Add(Drive("triad-absent", "POST", ParcelOwner, client: true,
            Stored(seeAvs: false), Xml(Map(
                ("local_id", 1), ("name", "Triad absent"))), presence: false, echo: false));
        rows.Add(Drive("triad-present-false", "POST", ParcelOwner, client: true,
            Stored(seeAvs: true), Xml(Map(
                ("local_id", 1),
                ("see_avs", false),
                ("any_av_sounds", false),
                ("group_av_sounds", false))), presence: false, echo: false));
        rows.Add(Drive("triad-partial", "POST", ParcelOwner, client: true,
            Stored(seeAvs: false), Xml(Map(
                ("local_id", 1), ("see_avs", true))), presence: false, echo: false));
        // The module's own obscure_moap key (2166-2167): present true stores
        // true; present false and absent both store false, because the
        // LandUpdateArgs default is false and the write at 649-652 runs with
        // it.
        rows.Add(Drive("obscure-moap-true", "POST", ParcelOwner, client: true,
            Stored(obscureMedia: false), Xml(Map(
                ("local_id", 1), ("obscure_moap", true))), presence: false, echo: false));
        rows.Add(Drive("obscure-moap-false", "POST", ParcelOwner, client: true,
            Stored(obscureMedia: true), Xml(Map(
                ("local_id", 1), ("obscure_moap", false))), presence: false, echo: false));
        rows.Add(Drive("obscure-moap-absent", "POST", ParcelOwner, client: true,
            Stored(obscureMedia: true), Xml(Map(
                ("local_id", 1), ("name", "No moap key"))), presence: false, echo: false));
        // A stranger's edit answers the 200 (2191 is unconditional) and
        // stores nothing: every CanEditParcelProperties gate fails and the
        // update returns false (LandObject.cs 700-722).
        rows.Add(Drive("stranger", "POST", Stranger, client: true,
            Stored(seeAvs: true), Xml(Map(
                ("local_id", 1), ("name", "Stranger never stores"))),
            presence: false, echo: false));
        // The full save: every message key the module maps, and the stored
        // row it leaves.
        rows.Add(Drive("full-save", "POST", ParcelOwner, client: true,
            Stored(seeAvs: true, obscureMedia: true), Xml(FullBody()),
            presence: false, echo: false));
        // The same edit with a stamped presence: the wrapper's walk (1653-
        // 1678) sends the overlay and the edited parcel's properties to the
        // recording client, the echo the cap's stored fields travel back in.
        rows.Add(Drive("media-echo", "POST", ParcelOwner, client: true,
            Stored(seeAvs: true), Xml(FullBody()), presence: true, echo: true));
        return rows;
    }

    static OSDMap FullBody() => Map(
        ("auth_buyer_id", "00000000-0000-4000-8000-0000000000e1"),
        ("auto_scale", true),
        ("category", 3),
        ("description", "The full body"),
        ("group_id", "00000000-0000-4000-8000-0000000000f1"),
        ("landing_type", 2),
        ("local_id", 1),
        ("media_desc", "A media description"),
        ("media_height", 256),
        ("media_id", "00000000-0000-4000-8000-0000000000f5"),
        ("media_loop", true),
        ("media_type", "audio/mpeg"),
        ("media_url", "https://example.test/full"),
        ("media_width", 512),
        ("music_url", "https://example.test/full-music"),
        ("name", "Full Save"),
        ("obscure_moap", true),
        ("parcel_flags", 336723974),
        ("pass_hours", 1.5),
        ("pass_price", 25),
        ("sale_price", 1000),
        ("snapshot_id", "00000000-0000-4000-8000-0000000000f6"),
        ("see_avs", true),
        ("any_av_sounds", true),
        ("group_av_sounds", true),
        ("user_location", "128,128,25"),
        ("user_look_at", "<1,0,0>"));

    /// <summary>
    /// One request row: the world, the handler the pin registered for the
    /// cap, the body through the pin's own encoder, and the stored
    /// <c>LandData</c> before and after. The land goes in first, then the
    /// presence joins over it and the recording client takes the seat, so
    /// the walk's sends at request time are the row's recorded sends.
    /// </summary>
    static JsonObject Drive(
        string label, string method, UUID acting, bool client, LandData stored,
        string body, bool presence, bool echo)
    {
        var world = new World();
        var sends = new List<JsonObject>();
        IClientAPI recording = RecordingClient(acting, echo ? sends : null);
        // The land goes in first: the harness's CompleteMovement runs the
        // region's TestLandRestrictions (Scene.cs 6653-6660), which denies an
        // agent with no parcel to stand on, so a presence cannot join over an
        // empty land list. The join's own sends reach the harness's test
        // client, which takes the seat after the swap below and records none
        // of them; the walk at request time reaches the recording client.
        var land = world.AddLand(stored);
        if (presence)
        {
            SceneHelpers.AddScenePresence(world.Scene, acting);
            world.Scene.GetScenePresence(acting).ControllingClient = recording;
        }
        if (client)
            world.AddClient(recording);
        JsonObject before = Record(land.LandData);

        var server = new OracleServer();
        var caps = new OpenSim.Framework.Capabilities.Caps(
            server, "127.0.0.1", 9000, "/CAPS/oracle/", acting, "Oracle");
        world.Scene.EventManager.TriggerOnRegisterCaps(acting, caps);
        IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
        string path = paths.Contains("ParcelPropertiesUpdate")
            ? (string)paths["ParcelPropertiesUpdate"]
            : throw new InvalidOperationException(label + ": the pin registered no ParcelPropertiesUpdate path");
        ISimpleStreamHandler handler = server.Find(path)
            ?? throw new InvalidOperationException(label + ": the ParcelPropertiesUpdate path is not on the listener");

        var response = new TestOSHttpResponse();
        handler.Handle(
            new PostedBody(method, path, IPAddress.Loopback,
                new MemoryStream(Encoding.UTF8.GetBytes(body))),
            response);

        return new JsonObject
        {
            ["label"] = label,
            // The body the row posted, so a replay drives the same bytes the
            // pin answered.
            ["body"] = body,
            ["method"] = method,
            ["acting"] = acting.ToString(),
            ["presence"] = presence,
            ["in_client_manager"] = client,
            ["status"] = response.StatusCode,
            // The content type the pin's response carries on the wire: the
            // handler sets none on any path, so this is the layer's default,
            // read from the pinned assembly.
            ["content_type"] = response.ContentType
                ?? (string)DefaultContentTypeField.GetValue(null),
            ["body_length"] = response.RawBuffer?.Length ?? 0,
            ["before"] = before,
            ["after"] = Record(land.LandData),
            ["sends"] = echo ? new JsonArray(sends.ToArray()) : null,
        };
    }

    static LandData Stored(bool seeAvs = false, bool obscureMedia = false) => new()
    {
        GlobalID = Id("c1"),
        LocalID = 1,
        Name = "Your Parcel",
        Description = "",
        OwnerID = ParcelOwner,
        GroupID = UUID.Zero,
        IsGroupOwned = false,
        Flags = BaseFlags,
        MediaURL = "https://example.test/stored",
        MusicURL = "https://example.test/stored-music",
        MediaType = "none/none",
        SalePrice = 0,
        PassPrice = 0,
        PassHours = 0,
        SeeAVs = seeAvs,
        AnyAVSounds = seeAvs,
        GroupAVSounds = seeAvs,
        ObscureMusic = false,
        ObscureMedia = obscureMedia,
    };

    /// <summary>
    /// The acting client: the agent id the permission checks read, a scene
    /// agent whose invulnerable setter and root presence type the overlay and
    /// the property send read, and — for the echo row — the two sends the
    /// walk makes, recorded.
    /// </summary>
    static IClientAPI RecordingClient(UUID acting, List<JsonObject> sends)
    {
        ISceneAgent agent = InputProxy.For<ISceneAgent>((m, a) => m switch
        {
            "set_Invulnerable" => null,
            "get_PresenceType" => PresenceType.User,
            _ => throw Unexpected(m),
        });
        return InputProxy.For<IClientAPI>((m, a) =>
        {
            switch (m)
            {
                case "get_AgentId":
                    return acting;
                case "get_RemoteEndPoint":
                    return new IPEndPoint(IPAddress.Loopback, 9);
                case "get_SceneAgent":
                    return agent;
                case "IsGroupMember":
                    return false;
                case "SendLandProperties" when sends != null:
                    sends.Add(new JsonObject
                    {
                        ["kind"] = "land-properties",
                        ["sequence"] = (int)a[0],
                        ["snap"] = (bool)a[1],
                        ["request_result"] = (int)a[2],
                    });
                    return null;
                case "SendLandParcelOverlay" when sends != null:
                    sends.Add(new JsonObject
                    {
                        ["kind"] = "overlay",
                        ["sequence"] = (int)a[1],
                        ["bytes"] = ((byte[])a[0]).Length,
                    });
                    return null;
                default:
                    throw Unexpected(m);
            }
        });
    }

    /// <summary>
    /// The stored row: the fields the cap writes, in the order
    /// <c>ProcessPropertiesUpdate</c> maps them, as the Q647 parcel oracle
    /// records them.
    /// </summary>
    static JsonObject Record(LandData land) => new()
    {
        ["localId"] = land.LocalID,
        ["globalId"] = land.GlobalID.ToString(),
        ["name"] = land.Name,
        ["description"] = land.Description,
        ["ownerId"] = land.OwnerID.ToString(),
        ["groupId"] = land.GroupID.ToString(),
        ["isGroupOwned"] = land.IsGroupOwned,
        ["flags"] = land.Flags,
        // ParcelCategory's backing is sbyte (OpenMetaverse 1.2.9), so
        // (sbyte) is the stored value and (int) sign-extends it.
        ["category"] = (int)(sbyte)land.Category,
        ["salePrice"] = land.SalePrice,
        ["authBuyerId"] = land.AuthBuyerID.ToString(),
        ["landingType"] = land.LandingType,
        ["userLocation"] = JsonValueOf(land.UserLocation),
        ["userLookAt"] = JsonValueOf(land.UserLookAt),
        ["musicUrl"] = land.MusicURL,
        ["mediaUrl"] = land.MediaURL,
        ["mediaId"] = land.MediaID.ToString(),
        ["mediaAutoScale"] = land.MediaAutoScale,
        ["passPrice"] = land.PassPrice,
        ["passHours"] = land.PassHours,
        ["snapshotId"] = land.SnapshotID.ToString(),
        ["seeAvs"] = land.SeeAVs,
        ["anyAvSounds"] = land.AnyAVSounds,
        ["groupAvSounds"] = land.GroupAVSounds,
        ["mediaType"] = land.MediaType,
        ["mediaDescription"] = land.MediaDescription,
        ["mediaWidth"] = land.MediaWidth,
        ["mediaHeight"] = land.MediaHeight,
        ["mediaLoop"] = land.MediaLoop,
        ["obscureMedia"] = land.ObscureMedia,
        ["obscureMusic"] = land.ObscureMusic,
    };

    static OSDMap Map(params (string Key, OSD Value)[] pairs)
    {
        var map = new OSDMap();
        foreach ((string key, OSD value) in pairs)
            map[key] = value;
        return map;
    }

    static OSDArray Arr(params OSD[] items)
    {
        var array = new OSDArray();
        foreach (OSD item in items)
            array.Add(item);
        return array;
    }

    static string Xml(OSDMap map) => OSDParser.SerializeLLSDXmlString(map);

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    // ------------------------------------------------------------------ harness

    /// <summary>
    /// One region with the real land management module behind the cap's
    /// registration and the real permissions module behind
    /// <c>CanEditParcelProperties</c>. The account and group services answer
    /// the way the Q647 parcel oracle's do: a grid level of zero and no
    /// memberships, so the stranger row's permission gates all fail and the
    /// owner's pass on ownership alone.
    /// </summary>
    sealed class World
    {
        public Scene Scene { get; }
        public LandManagementModule Module { get; }
        public LandObject Land { get; private set; }

        public World()
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("ParcelPropsCapFixture", RegionId, 1000, 1000);
            if (Scene.RegionInfo.EstateSettings == null)
                throw new InvalidOperationException("the test scene has no estate settings");

            var permissions = new DefaultPermissionsModule();
            permissions.Initialise(new IniConfigSource());
            permissions.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");

            Scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
                m == "GetUserAccount"
                    ? new UserAccount { UserLevel = 0 }
                    : throw Unexpected(m)));
            Scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
                m switch
                {
                    "GetMembershipData" => null,
                    // The join's arrival path reads the group title
                    // (ScenePresence.cs 2394-2396) and an unknown active
                    // group pushes a data update (5477-5479); an agent with
                    // no membership answers null and the update drops.
                    "GetGroupTitle" => null,
                    "SendAgentGroupDataUpdate" => null,
                    _ => throw Unexpected(m),
                }));

            Module = new LandManagementModule();
            Module.Initialise(new IniConfigSource());
            // AddRegion (152-183) makes the module the land channel,
            // subscribes EventManagerOnRegisterCaps (179) and registers the
            // console commands, which read MainConsole.Instance (2700).
            Module.AddRegion(Scene);
        }

        /// <summary>
        /// The land list the cap reads (2125-2129): one parcel over the whole
        /// region, its local id in every cell so the walk's position lookup
        /// and the overlay's cell walk find it, and the global-id index
        /// <c>UpdateLandObject</c> (252-276) keeps beside it.
        /// </summary>
        public LandObject AddLand(LandData data)
        {
            int side = (int)Scene.RegionInfo.RegionSizeX / Constants.LandUnit;
            var land = new LandObject(data, Scene)
            {
                LandBitmap = new bool[side, side],
            };
            for (int x = 0; x < land.LandBitmap.GetLength(0); x++)
                for (int y = 0; y < land.LandBitmap.GetLength(1); y++)
                    land.LandBitmap[x, y] = true;
            var list = (IDictionary)LandListField.GetValue(Module);
            list[data.LocalID] = land;
            var globals = (IDictionary)LandGlobalIdsField.GetValue(Module);
            globals[data.GlobalID] = data.LocalID;
            var cells = (int[,])LandIdListField.GetValue(Module);
            for (int x = 0; x < cells.GetLength(0); x++)
                for (int y = 0; y < cells.GetLength(1); y++)
                    cells[x, y] = data.LocalID;
            Land = land;
            return land;
        }

        /// <summary>
        /// The client manager <c>TryGetClient</c> (Scene.cs 5969-5972) reads:
        /// the protected field SceneBase holds, as the Q647 harness reads the
        /// module's private land list.
        /// </summary>
        public void AddClient(IClientAPI client)
        {
            var manager = (ClientManager)ClientManagerField.GetValue(Scene);
            manager.Add(client);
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
        public string ContentType { get; } = "application/llsd+xml";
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
        public string UserAgent { get; } = "parcel-props-cap-oracle";
        public double ArrivalTS => 0;
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}