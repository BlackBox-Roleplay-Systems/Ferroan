// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The module's two HTTP surfaces and its four configuration keys, from the
// pinned code:
//   WorldMapModule.MapLayerRequest (WorldMapModule.cs 284-295) and
//     GetOSDMapLayerResponse (301-311), the MapLayer capability,
//   WorldMapModule.Initialise (138-154), the four ["Map", "Startup"] keys,
//   WorldMapModule.AddHandlers (227-235) and IsJpeg (1242-1245), the
//     regionImage method name and the JPEG gate.
//
// MapLayerRequest runs here for real. It touches no scene and no asset service,
// so a bare WorldMapModule answers it, and the request and the response are the
// pin's own: an OSHttpServer.HttpRequest under an OSHttpRequest, and an
// OSHttpResponse over the pin's own OSHttpServer.HttpResponse, which is what
// OSHttpResponse(OSHttpRequest) builds at 265-268 and what BaseHttpServer
// builds at 565 and 591. The request's client context is null because nothing
// on this path reads it: MapLayerRequest (284-295) reads only
// request.HttpMethod, and OSHttpRequest's constructor (230-257) reads only its
// three headers.
//
// The body recorded is the byte array the pin's
// LLSDHelpers.SerialiseLLSDReply wrote into response.RawBuffer, read back off
// the response object and not rebuilt here, so the field order, the element
// names and the UUID's spelling are the pin's own.
//
// OnHTTPGetMapImage (1152-1237) does not run. It reads m_scene.RegionInfo,
// m_scene.RegionInfo.RegionSettings and m_scene.AssetService, and standing up a
// Scene is not this recording's subject. What it decides from is recorded here —
// the method name AddHandlers registers, the IsJpeg gate that chooses between
// sending the stored bytes and decoding a JPEG 2000 tile, and the query strings
// IndexPHPHandler dispatches on — and its control flow is cited by line in the
// notes each case carries. The dispatcher's own reads run: QueryAsDictionary,
// QueryFlags and QueryString are the pin's, over the pin's NameValueCollection.
//
// Initialise runs for real over Nini's own reader, which is what the pin's
// GetConfigVarFromSections (Util.cs 2154-2174) reads through. The four values
// are read back off the module's own fields after the call, as every other
// member this oracle sets is read back after it is set.

using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework.Capabilities;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.World.WorldMap;

namespace Ferroan.WorldMapOracle;

/// The MapLayer capability, the four configuration keys, and the two pieces of
/// `OnHTTPGetMapImage` this recording can reach.
static class LayerCases
{
    public static object Run(string revision) => new
    {
        revision,
        sources = new[]
        {
            "Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs",
            "Source/OpenSim.Capabilities/LLSDMapLayerResponse.cs",
            "Source/OpenSim.Capabilities/LLSDMapLayer.cs",
            "Source/OpenSim.Capabilities/LLSDMapRequest.cs",
            "Source/OpenSim.Capabilities/LLSDHelpers.cs",
            "Source/OpenSim.Capabilities/LLSD.cs",
            "Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs",
            "Source/OpenSim.Framework/Util.cs",
            "Source/OpenSim.Services.HypergridService/GatekeeperService.cs",
        },
        map_layer = MapLayer(),
        config = Config(),
        region_image = RegionImage(),
    };

    // ------------------------------------------------------------- MapLayer ----

    /// One verb driven through the pinned handler. A verb other than POST is the
    /// 404 with no body (286-290); POST is the 200 with the serialized layer
    /// (291-294). The content type is never set by the handler, so what the pin
    /// writes beside the body is `HttpResponse.DefaultContentType` (10, used at
    /// 262) and `ContentType` stays null on the response it writes.
    static object Verb(WorldMapModule module, string verb, string note)
    {
        // The pin's own request and response objects. The context is null
        // because nothing on this path reads it: the handler reads only
        // HttpMethod, and OSHttpResponse(OSHttpRequest) at 265-268 reads only
        // HttpVersion, Context, Connection, ID and ArrivalTS (HttpResponse.cs
        // 34-47), and stores the null context without dereferencing it.
        var request = new OSHttpServer.HttpRequest(null)
        {
            Method = verb,
            HttpVersion = "HTTP/1.1",
        };
        var httpRequest = new OSHttpRequest(request);
        var httpResponse = new OSHttpResponse(httpRequest);
        module.MapLayerRequest(httpRequest, httpResponse);
        byte[] body = httpResponse.RawBuffer;
        return new
        {
            verb,
            status = httpResponse.StatusCode,
            body = body is null ? null : Encoding.UTF8.GetString(body),
            body_bytes = body?.Length ?? 0,
            body_sha256 = body is null ? null : Hex(SHA256.HashData(body)),
            content_type_set = ((OSHttpServer.HttpResponse)Inner(httpResponse)).ContentType,
            default_content_type = DefaultContentType(),
            note,
        };
    }

    static object MapLayer()
    {
        var module = new WorldMapModule();
        var verbs = new List<object>
        {
            Verb(module, "POST",
                "The one verb the handler answers (286). The body is LLSDHelpers.SerialiseLLSDReply of the response 292-298 builds."),
            Verb(module, "GET", "Any other verb is the 404 with no body (286-290)."),
            Verb(module, "PUT", "Any other verb is the 404 with no body (286-290)."),
            Verb(module, "HEAD", "Any other verb is the 404 with no body (286-290)."),
            Verb(module, "OPTIONS", "Any other verb is the 404 with no body (286-290)."),
            Verb(module, "post", "The comparison at 286 is ordinal and case-sensitive, so a lower-case verb is the 404."),
            Verb(module, "", "An empty verb is the 404."),
            Verb(module, null, "A request that carries no verb at all is the 404."),
        };

        // The layer the handler answers with, read off the pinned static rather
        // than out of the body alone, so a field the serializer drops is still
        // visible here.
        var layer = GetOSDMapLayerResponse();
        return new
        {
            cap_name = "MapLayer",
            cap_path = "OnRegisterCaps (272) registers \"/\" + UUID.Random(); the recorded shape is what a UUID path looks like.",
            random_path = RandomPath(),
            verbs,
            layer = new
            {
                left = Read(layer, "Left"),
                right = Read(layer, "Right"),
                top = Read(layer, "Top"),
                bottom = Read(layer, "Bottom"),
                image_id = Read(layer, "ImageID").ToString(),
                note = "GetOSDMapLayerResponse (301-311): right and top are the fixed 30000 and the image the fixed id; left and bottom are OSDMapLayer's field initial 0 (LLSDMapLayer.cs 35-39).",
            },
            agent_data = new
            {
                flags = Read(new LLSDMapRequest(), "Flags"),
                note = "LLSDMapLayerResponse.AgentData is a fresh LLSDMapRequest (LLSDMapLayerResponse.cs 33), whose only field is Flags at its initial 0 (LLSDMapRequest.cs 33).",
            },
            serialiser = "LLSDHelpers.SerialiseLLSDReply (39-53): XmlTextWriter at Formatting.None, no XML declaration, <llsd> around SerializeOSDType.",
        };
    }

    /// `"/" + UUID.Random()` (272), as the pin's own UUID writes it. The path is
    /// not recorded — it is a fresh UUID per agent and would move the digest on
    /// every run — but its shape is, so a reader can see what a granted path
    /// looks like and that the handler holds no state that depends on it.
    static object RandomPath()
    {
        string path = "/" + UUID.Random();
        return new
        {
            leading_slash = path.StartsWith('/'),
            length = path.Length,
            tail_is_a_uuid = UUID.TryParse(path[1..], out _),
            note = "Recorded as its shape only: the value is a fresh UUID per agent.",
        };
    }

    static object GetOSDMapLayerResponse()
    {
        MethodInfo method = typeof(WorldMapModule).GetMethod(
            "GetOSDMapLayerResponse", BindingFlags.Static | BindingFlags.NonPublic);
        if (method is null)
            throw new InvalidOperationException("GetOSDMapLayerResponse was not found");
        return method.Invoke(null, null)
            ?? throw new InvalidOperationException("GetOSDMapLayerResponse answered null");
    }

    static object Read(object value, string name)
    {
        FieldInfo field = value.GetType().GetField(name,
            BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException(name + " was not found");
        return field.GetValue(value) ?? string.Empty;
    }

    static object Inner(OSHttpResponse response)
    {
        FieldInfo field = typeof(OSHttpResponse).GetField("_httpResponse",
            BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
            throw new InvalidOperationException("_httpResponse was not found");
        return field.GetValue(response)
            ?? throw new InvalidOperationException("_httpResponse was null");
    }

    /// `HttpResponse.DefaultContentType` (10), the private const the writer
    /// falls back to at 262 when the handler sets no content type.
    static string DefaultContentType()
    {
        FieldInfo field = typeof(OSHttpServer.HttpResponse).GetField("DefaultContentType",
            BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
            throw new InvalidOperationException("DefaultContentType was not found");
        return (string)field.GetValue(null)!;
    }

    // --------------------------------------------------------------- config ----

    /// One Nini configuration driven through the pinned `Initialise`. The four
    /// fields are read back after the call; a value Nini refuses throws out of
    /// `Initialise` and nothing in the pin catches it, so the throw is recorded
    /// as the case's answer.
    static object Config(string name, string ini, string note)
    {
        var module = new WorldMapModule();
        string thrown;
        try
        {
            module.Initialise(new IniConfigSource(new StringReader(ini)));
            thrown = null;
        }
        catch (Exception error)
        {
            thrown = error.GetType().Name;
        }
        return new
        {
            name,
            ini,
            thrown,
            blacklist_timeout_ms = thrown is null ? Field(module, "expireBlackListTime") : null,
            export_map_add_scale = thrown is null ? Field(module, "m_exportPrintScale") : null,
            export_map_add_region_name = thrown is null ? Field(module, "m_exportPrintRegionName") : null,
            local_v1_map_assets = thrown is null ? Field(module, "m_localV1MapAssets") : null,
            note,
        };
    }

    static object Field(WorldMapModule module, string name)
    {
        FieldInfo field = typeof(WorldMapModule).GetField(name,
            BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
            throw new InvalidOperationException(name + " was not found");
        return field.GetValue(module);
    }

    static object Config()
    {
        var cases = new List<object>
        {
            Config("no-map-section", "",
                "Neither section exists, so GetConfigVarFromSections visits nothing and every key keeps its argument default (146-153)."),
            Config("defaults", "[Map]\n",
                "The shipped [Map] with every one of the four commented out: 600 seconds times 1000, and the three flags false."),
            Config("map-set", "[Map]\nBlacklistTimeout = 30\nExportMapAddScale = true\nExportMapAddRegionName = true\nLocalV1MapAssets = true\n",
                "All four read from [Map]. The timeout is stored as milliseconds (147)."),
            Config("startup-overrides-map", "[Map]\nBlacklistTimeout = 30\nExportMapAddScale = false\n[Startup]\nExportMapAddScale = true\nBlacklistTimeout = 90\n",
                "GetConfigVarFromSections visits Map then Startup and the later section overwrites the value the earlier one found (Util.cs 2154-2174)."),
            Config("startup-alone", "[Startup]\nLocalV1MapAssets = true\n",
                "A section that carries the key reads it with no [Map] present."),
            Config("empty-startup-value", "[Map]\nExportMapAddScale = true\n[Startup]\nExportMapAddScale =\n",
                "An explicitly empty value in the later section is a value it carries, so it overwrites Map's and Nini then refuses it."),
            Config("yes-is-not-a-bool", "[Map]\nExportMapAddScale = yes\n",
                "Nini's GetBoolean answers only the two words and throws ArgumentException on anything else, which ends the region's startup at the pin."),
            Config("one-is-not-a-bool", "[Map]\nLocalV1MapAssets = 1\n",
                "The same throw for a numeric spelling."),
            Config("timeout-not-a-number", "[Map]\nBlacklistTimeout = soon\n",
                "Nini's GetInt throws FormatException on text Int32.Parse refuses."),
            Config("timeout-past-the-int-range", "[Map]\nBlacklistTimeout = 99999999999\n",
                "GetInt's OverflowException is the same throw out of Initialise."),
            Config("timeout-negative", "[Map]\nBlacklistTimeout = -5\n",
                "A negative seconds value reads and then wraps at 147, which multiplies an int field by 1000 under C#'s unchecked default."),
            Config("timeout-wraps", "[Map]\nBlacklistTimeout = 2147484\n",
                "2147484 times 1000 is past Int32.MaxValue, so the field wraps to a negative millisecond count. The port reproduces the wrap."),
            Config("lower-case-section", "[map]\nExportMapAddScale = true\n",
                "Nini's section names are case-sensitive, so a lower-case [map] is not the section Configs[\"Map\"] finds."),
            Config("lower-case-key", "[Map]\nexportMapAddScale = true\n",
                "Nini's key names are case-sensitive too, so the key misses its read and the flag keeps its default."),
            // The next eight measure the two readers' spelling tolerance rather
            // than assume it: the port trims and lower-cases a boolean and
            // trims an integer, and each of those is a claim about Nini that
            // the fourteen cases above do not settle. Every answer below is the
            // measured one.
            Config("upper-case-true", "[Map]\nExportMapAddScale = TRUE\n",
                "Measured: TRUE reads true, so GetBoolean's word test is case-insensitive and the port's lower-case comparison is the pin's."),
            Config("padded-true", "[Map]\nExportMapAddScale =   true  \n",
                "Measured: the value reads true with white space either side, so GetBoolean trims and the port's trim is the pin's."),
            Config("explicit-false-wins", "[Map]\nExportMapAddScale = true\n[Startup]\nExportMapAddScale = false\n",
                "The later section's false is a value it carries, so the flag ends false rather than keeping Map's true."),
            Config("padded-number", "[Map]\nBlacklistTimeout =   30  \n",
                "Measured: 30 with white space either side reads as 30, so GetInt trims too."),
            Config("plus-number", "[Map]\nBlacklistTimeout = +30\n",
                "Measured: +30 reads as 30, so the leading sign Int32.Parse accepts is Nini's, as the port's integer parse is."),
            Config("grouped-number", "[Map]\nBlacklistTimeout = 1,000\n",
                "Measured: FormatException. A thousands separator does not read, which a locale-aware parse would accept and Int32.Parse does not."),
            Config("hex-number", "[Map]\nBlacklistTimeout = 0x10\n",
                "Measured: FormatException. A hexadecimal spelling does not read either."),
            Config("zero-timeout", "[Map]\nBlacklistTimeout = 0\n",
                "Measured: 0. A zero seconds value reads as zero milliseconds, which is a blacklist entry that has already expired."),
            // GetConfigVarFromSections reassigns its accumulator inside the loop
            // (Util.cs 2156-2172), so the earlier section's value is read and
            // can throw before the later one overwrites it. These two measure
            // that: a good [Startup] value does not rescue a refused [Map] one.
            Config("bad-map-good-startup", "[Map]\nExportMapAddScale = yes\n[Startup]\nExportMapAddScale = true\n",
                "Measured: ArgumentException. Map is visited first, so its throw ends Initialise before Startup's true is read."),
            Config("bad-map-timeout-good-startup", "[Map]\nBlacklistTimeout = soon\n[Startup]\nBlacklistTimeout = 30\n",
                "Measured: FormatException, the same for GetInt, on the one key read before the three flags (146)."),
        };
        return cases;
    }

    // ---------------------------------------------------------- regionImage ----

    /// The method name `AddHandlers` (231-233) registers, computed with the
    /// pin's own `UUID.ToString()` and `String.Replace`. The linking grid builds
    /// the same name to fetch a region's image
    /// (`GatekeeperService.cs` 277-279).
    static object MethodName(UUID id, string note)
    {
        string regionimage = "regionImage" + id.ToString();
        regionimage = regionimage.Replace("-", "");
        return new
        {
            id = id.ToString(),
            method = regionimage,
            note,
        };
    }

    /// `IsJpeg` (1242-1245), by reflection. True only for a buffer longer than
    /// three bytes whose first three are FF D8 FF.
    static object JpegGate(byte[] data, string note)
    {
        MethodInfo method = typeof(WorldMapModule).GetMethod(
            "IsJpeg", BindingFlags.Static | BindingFlags.NonPublic);
        if (method is null)
            throw new InvalidOperationException("IsJpeg was not found");
        bool answer = (bool)method.Invoke(null, [data])!;
        return new
        {
            bytes = Convert.ToHexString(data),
            is_jpeg = answer,
            note,
        };
    }

    static object RegionImage()
    {
        UUID letters = new("a1b2c3d4-e5f6-0718-293a-4b5c6d7e8f90");
        UUID upper = UUID.Parse("A1B2C3D4-E5F6-0718-293A-4B5C6D7E8F90");
        var names = new List<object>
        {
            MethodName(letters,
                "A region id whose hex carries letters: UUID.ToString() is lower-case, so the registered name is lower-case and a reader that upper-cases it asks for a method nobody registered."),
            MethodName(upper,
                "The same id parsed from an upper-case spelling, which reads back lower-case: the name does not depend on how the id was written."),
            MethodName(UUID.Zero,
                "The zero id still registers a name; OnHTTPGetMapImage answers the 404 from the zero TerrainImageID at 1155-1159, not from the name."),
        };
        var gates = new List<object>
        {
            JpegGate([0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00],
                "A JPEG start-of-image marker followed by a JFIF header: the stored bytes are sent as they are (1180-1184)."),
            JpegGate([0xFF, 0xD8, 0xFF],
                "Exactly three bytes: the length test at 1244 is `> 3`, so a bare marker is not a JPEG and the tile is decoded instead."),
            JpegGate([0xFF, 0xD8],
                "Two bytes, the same refusal."),
            JpegGate([],
                "An empty buffer, the same refusal."),
            JpegGate([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
                "A PNG signature: not a JPEG, so the pin takes the decode branch at 1185-1209 and Ferroan answers the 404. The decode's outcome is not recorded here: it needs CoreJ2K and a scene."),
            JpegGate([0xFF, 0x4F, 0xFF, 0x51, 0x00, 0x2C],
                "A JPEG 2000 codestream start, six bytes of it: not a JPEG, the same branch, and not a codestream the decoder can finish."),
        };
        return new
        {
            handler = "OnHTTPGetMapImage (1152-1237), registered by AddHandlers (235) on index.php?method=",
            gate = "A non-GET request or a zero TerrainImageID (1155-1159), an asset the service does not hold or one with null or empty data (1172-1176), an exception out of the fetch (1211-1216) and a decode that leaves jpeg null (1227-1231) are all the 404; the JPEG is sent as image/jpeg with status 200 (1233-1236). None of those arms runs here, because each needs the scene and the asset service.",
            method_names = names,
            jpeg_gate = gates,
            dispatch = Dispatch(),
        };
    }

    // ------------------------------------------------------------- dispatch ----

    /// One query string read the way `IndexPHPHandler.ProcessRequest` reads it
    /// (BaseHttpServer.cs 2296-2345): `QueryString.Count` for the empty-query
    /// redirect at 2305-2309, `QueryFlags.Contains("about")` for the wiki
    /// redirect at 2310-2314, and `QueryAsDictionary.TryGetValue("method", …)`
    /// at 2315 for the name. The name is then cut at the first comma past the
    /// first character (2321-2323) and looked up in a `ConcurrentDictionary`
    /// (108), whose string comparer is ordinal, so the *value's* case decides
    /// the lookup and the *key's* case decides whether the read finds it at all.
    /// Ferroan's `ferroan_http::parse_query_string` is an `IndexMap<String, _>`,
    /// which is ordinal on both, so what is recorded here is whether the two
    /// agree about the key.
    static object Query(string query, string note)
    {
        var request = new OSHttpServer.HttpRequest(null)
        {
            Method = "GET",
            HttpVersion = "HTTP/1.1",
            Uri = new Uri("http://localhost/index.php" + query),
        };
        var httpRequest = new OSHttpRequest(request);
        bool hasMethod = httpRequest.QueryAsDictionary.TryGetValue("method", out string method);
        bool hasUpperKey = httpRequest.QueryAsDictionary.ContainsKey("Method");
        return new
        {
            query,
            uri_query = request.Uri.Query,
            query_string_count = httpRequest.QueryString.Count,
            has_about_flag = httpRequest.QueryFlags.Contains("about"),
            query_flags = httpRequest.QueryFlags.ToArray(),
            has_method = hasMethod,
            method = hasMethod ? method : null,
            method_found_under_upper_key = hasUpperKey,
            cut_at_comma = hasMethod && method is not null ? Cut(method) : null,
            note,
        };
    }

    /// 2321-2323: `method.IndexOf(',')`, cut when the index is past zero.
    static string Cut(string method)
    {
        int index = method.IndexOf(',');
        return index > 0 ? method[..index] : method;
    }

    static object Dispatch()
    {
        string name = "regionImagea1b2c3d4e5f60718293a4b5c6d7e8f90";
        var cases = new List<object>
        {
            Query("", "No query at all: Uri.Query is empty, so QueryString.Count is 0 and 2305-2309 redirects. Ferroan answers the 404."),
            Query("?", "A query marker with nothing after it, which is the same empty query as far as the parser is concerned."),
            Query("?about", "The wiki redirect's flag. Recorded as whatever QueryFlags holds, because 2310-2314 reads the flags and not the dictionary."),
            Query("?method=" + name, "The registered name, which 2331-2336 finds in the ordinal dictionary."),
            Query("?Method=" + name, "The same name under an upper-case key: whether the read finds it decides if Ferroan's ordinal map is the pin's."),
            Query("?METHOD=" + name, "The same again, all upper case."),
            Query("?method=" + name.ToUpperInvariant(), "A name whose value is upper case, which the ordinal dictionary does not hold."),
            Query("?method=", "An empty name, which 2325-2329 refuses."),
            Query("?method", "A key with no value."),
            Query("?method=%20", "A name that is only a space, which 2325-2329 refuses after the percent decode."),
            Query("?method=" + name + ",extra", "A name carrying a tail, which 2321-2323 cuts."),
            Query("?method=," + name, "A comma at index 0, which the cut leaves alone and 2331-2336 then refuses."),
            Query("?method=" + name + "&method=other", "The key twice: which value the collection keeps."),
        };
        return cases;
    }

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();
}