// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.Materials;

namespace Ferroan.MaterialsCapOracle;

/// <summary>
/// Observations of the pinned <c>RenderMaterials</c> capability: the status and
/// the body <c>MaterialsModule.preprocess</c> (245-263) answers for each verb,
/// the two reply encodings (<c>SerializeLLSDXmlToBytes</c> at 778 and
/// <c>SerializeLLSDXmlString</c> at 546), the thirty-second GET cache (746-782),
/// the zip pair (796-813) and <c>FaceMaterial</c>'s two float encodings
/// (<c>SOPMaterial.cs</c> 254-285 and 287-333), with the range those two
/// encodings' casts saturate over (260-271 and 300-311).
/// </summary>
/// <remarks>
/// The program runs the pin's own module over no scene at all.
/// <c>MaterialsModule</c> is a plain class (47) and neither handler the older
/// materials cap answers takes a scene — <c>RenderMaterialsGetCap</c> (750-782) takes
/// no agent id and never reads its request, and <c>RenderMaterialsPostCap</c>
/// (473-551) reads the request, the module's public <c>m_Materials</c> (61) and
/// the two public static zip helpers — so <c>AddRegion</c> (91-102) is never run
/// and <c>OnRegisterCaps</c> (230-243) is invoked directly through reflection, which
/// is what the scene's <c>EventManager</c> would have invoked. The rows drive the
/// <see cref="SimpleStreamHandler"/> the pin built for the name, found on a
/// listener that never binds by the path <c>UUID.Random()</c> minted at 233, so
/// the try/catch at 91-101 that turns an escaping throw into a 500 and the status
/// 262 writes after the switch are both the pin's own and not the oracle's.
/// Nothing here is a transcription of the C#.
/// </remarks>
public static class Program
{
    static readonly UUID Agent = new("92392392-3923-9239-2392-392392392392");
    static readonly UUID Stranger = new("00000000-0000-4000-8000-000000000b11");

    const string CapName = "RenderMaterials";
    const string PbrCapName = "ModifyMaterialParams";
    const string CapPath = "/CAPS/q923oracle/";

    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    /// <summary>
    /// <c>CacheGetTime</c> (748), the private field the thirty-second window
    /// reads, and <c>CacheGet</c> (746), the document the window serves. Both are
    /// reached by reflection so the row that witnesses the far side of the window
    /// does not sleep for half a minute and so the recording can say the rebuild
    /// replaced the cache and not merely answered.
    /// </summary>
    static readonly FieldInfo CacheGetTime =
        typeof(MaterialsModule).GetField("CacheGetTime", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("MaterialsModule has no CacheGetTime");

    static readonly FieldInfo CacheGet =
        typeof(MaterialsModule).GetField("CacheGet", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("MaterialsModule has no CacheGet");

    /// <summary>
    /// <c>OSHttpServer.HttpResponse.DefaultContentType</c> (10), the content type
    /// the pin's own HTTP layer writes when a handler leaves the response unset —
    /// which both materials handlers do on every path. Read from the pinned
    /// assembly rather than transcribed, as the estate-access and parcel-props
    /// oracles read it.
    /// </summary>
    static readonly FieldInfo DefaultContentType =
        typeof(OSHttpServer.HttpResponse)
            .GetField("DefaultContentType", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("OSHttpServer.HttpResponse has no DefaultContentType");

    public static int Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: MaterialsCapOracle generate|verify <fixtures/materials-cap> --revision <sha>");
            return 2;
        }
        // The pin's own en-US pinning, as the other cap oracles do it: nothing in
        // a recorded reply may move with the host.
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        // Util.GetTimeStamp (3678) is the GET cache's clock and reads no zone, but
        // the pin's XML parser reads a Z date into local wall clock, so the zone
        // is pinned before the first read and the recording moves with nothing.
        Environment.SetEnvironmentVariable("TZ", "UTC");
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        string revision = Revision(args);
        string directory = args[1];
        Directory.CreateDirectory(directory);

        var faces = Faces();
        JsonObject document = new()
        {
            ["revision"] = revision,
            ["registration"] = Registration(),
            ["materials"] = MaterialRows(faces),
            ["empty_response"] = EmptyResponse(),
            ["verbs"] = VerbRows(faces),
            ["handler_status"] = HandlerStatusRows(faces),
            ["cache"] = CacheRows(faces),
            ["zip"] = ZipRows(faces),
            ["encodings"] = EncodingRows(faces),
            ["casts"] = CastRows(),
            ["zipped_element"] = ZippedElementRows(),
            ["legacy"] = LegacyRows(faces),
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
                $"materials-cap: {document["registration"]!.AsArray().Count} registrations, "
                + $"{document["materials"]!.AsArray().Count} materials, "
                + $"{document["verbs"]!.AsArray().Count} verbs, "
                + $"{document["handler_status"]!.AsArray().Count} handler statuses, "
                + $"{document["zip"]!.AsArray().Count} zip rows, "
                + $"{document["casts"]!.AsArray().Count} cast rows, "
                + $"{document["zipped_element"]!.AsArray().Count} zipped elements, "
                + $"{document["legacy"]!.AsArray().Count} legacy rows, digest {digest}");
            return 0;
        }

        string stored = File.ReadAllText(Path.Combine(directory, "cases.json"));
        string storedDigest = File.ReadAllText(Path.Combine(directory, "digest.txt")).Trim();
        if (stored != text || storedDigest != digest)
        {
            Console.Error.WriteLine("materials-cap: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(Path.Combine(directory, "revision.txt"))
            ? File.ReadAllText(Path.Combine(directory, "revision.txt")).Trim()
            : "";
        if (storedRevision != revision)
        {
            Console.Error.WriteLine("materials-cap: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"materials-cap: fixture matches at {revision}");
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
    /// <c>OnRegisterCaps</c> (230-243) registers both names on every agent's cap
    /// set, each at a path <c>UUID.Random()</c> mints. The literal paths are never
    /// recorded: no two runs agree.
    /// </summary>
    static JsonArray Registration()
    {
        var rows = new JsonArray();
        var rig = new Rig(Agent, CapPath);
        Dictionary<string, string> paths = rig.Caps.CapsHandlers.GetCapsLocalPaths();
        foreach (string name in new[] { CapName, PbrCapName })
        {
            bool registered = paths.ContainsKey(name);
            string path = registered ? paths[name] : null;
            ISimpleStreamHandler handler = registered ? rig.Handler(name) : null;
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["registered"] = registered,
                ["path_is_uuid"] = path != null && path.Length == 37 && path[0] == '/'
                    && UUID.TryParse(path.Substring(1), out _),
                ["listener_has_path"] = handler != null,
                ["handler_is_simple_stream"] = handler is SimpleStreamHandler,
            });
        }
        return rows;
    }

    // ---------------------------------------------------------------- materials

    /// <summary>
    /// The faces the rows hold. Each is given its maps before <c>genID()</c>
    /// (195-200) runs, because a face with alpha mode 1 and neither map is the
    /// pin's no-op (413-420) and the store refuses to hold it.
    /// </summary>
    static List<(string Name, FaceMaterial Face)> Faces()
    {
        var plain = new FaceMaterial
        {
            NormalMapID = new UUID("11111111-1111-4111-8111-111111111111"),
            SpecularMapID = new UUID("22222222-2222-4222-8222-222222222222"),
        };
        plain.genID();

        var two = new FaceMaterial
        {
            NormalMapID = new UUID("33333333-3333-4333-8333-333333333333"),
            SpecularMapID = UUID.Zero,
            NormalOffsetX = -1.2f,
            NormalRepeatX = 2.5f,
            SpecularLightExponent = 7,
            DiffuseAlphaMode = 0,
            EnvironmentIntensity = 30,
            AlphaMaskCutoff = 128,
            SpecularLightColorR = 10,
            SpecularLightColorG = 20,
            SpecularLightColorB = 30,
        };
        two.genID();

        var negative = new FaceMaterial
        {
            NormalMapID = new UUID("44444444-4444-4444-8444-444444444444"),
            NormalOffsetX = -1.2f,
            NormalOffsetY = -0.00005f,
            NormalRepeatY = 0.00015f,
            SpecularRotation = -0.7f,
        };
        negative.genID();

        return
        [
            ("plain", plain),
            ("two", two),
            ("negative", negative),
        ];
    }

    /// <summary>
    /// One row per face: its id, its asset bytes (<c>toLLSDxml</c>, 287-333, the
    /// bytes <c>MakeAsset</c> 735-744 puts in an <c>osmaterial</c> asset's
    /// <c>Data</c>) and its <c>toOSD</c> map (254-285), which is what the two cap
    /// replies carry. The Rust side holds the same material by storing these asset
    /// bytes and not by rebuilding the face field by field.
    /// <para>
    /// The three <c>stored_*</c> fields are the same three read off the face the
    /// module actually holds, <see cref="Stored"/>: the decoded map, the map the
    /// cap answers with for it, and the asset a second round trip would write. The
    /// last is not the first -- the codec does not round trip -- and recording both
    /// is what lets the Rust side show that its <c>decode_asset</c> loses the same
    /// bytes the pin's does rather than fewer.
    /// </para>
    /// </summary>
    static JsonArray MaterialRows(List<(string Name, FaceMaterial Face)> faces)
    {
        var rows = new JsonArray();
        foreach ((string name, FaceMaterial face) in faces)
        {
            byte[] asset = face.toLLSDxml();
            FaceMaterial stored = Stored(face);
            byte[] reencoded = stored.toLLSDxml();
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["id"] = face.ID.ToString(),
                ["asset"] = Convert.ToBase64String(asset),
                ["asset_sha256"] = Sha(asset),
                ["osd"] = Text(face.toOSD()),
                ["stored_osd"] = Text(stored.toOSD()),
                ["stored_asset"] = Convert.ToBase64String(reencoded),
                ["stored_asset_sha256"] = Sha(reencoded),
                ["round_trip_is_lossy"] = !reencoded.AsSpan().SequenceEqual(asset),
            });
        }
        return rows;
    }

    /// <summary>
    /// The face the module holds for a material whose asset is <paramref name="face"/>'s
    /// <c>toLLSDxml()</c>: <c>GetStoredMaterialInFace</c>'s own steps, decode at
    /// 404, construct at 412, assign the id at 422. The oracle has no asset
    /// service, so the bytes 392 would have fetched are the ones this face writes.
    /// </summary>
    static FaceMaterial Stored(FaceMaterial face)
    {
        FaceMaterial stored = new((OSDMap)OSDParser.DeserializeLLSDXml(face.toLLSDxml()));
        stored.ID = face.ID;
        if (stored.DiffuseAlphaMode == 1
            && stored.NormalMapID.IsZero()
            && stored.SpecularMapID.IsZero())
        {
            throw new InvalidOperationException($"no-op at 413-420, the store would refuse it");
        }
        return stored;
    }

    /// <summary>
    /// <c>GetPutEmptyResponseBytes</c> (68), read from the pinned assembly. The
    /// rows show whether the document a first GET on an empty store answers is
    /// this constant: 756 rebuilds whenever the cache is null and 778 stores what
    /// it built, so 780's <c>??</c> has nothing to fall back to on that path and
    /// the constant is the PUT's own answer (732) rather than the GET's.
    /// </summary>
    static JsonArray EmptyResponse()
    {
        byte[] bytes = (byte[])Rig.EmptyResponse.GetValue(null);
        return
        [
            new JsonObject
            {
                ["name"] = "get-put-empty-response-bytes",
                ["body"] = Encoding.UTF8.GetString(bytes),
                ["body_bytes"] = Convert.ToBase64String(bytes),
                ["body_sha256"] = Sha(bytes),
                ["length"] = bytes.Length,
            },
        ];
    }

    // -------------------------------------------------------------------- verbs

    /// <summary>
    /// The rows a viewer's request produces, driven through the handler the pin
    /// registered. Each carries the request bytes and the reply bytes both, so the
    /// Rust side replays the request and compares the reply rather than rebuilding
    /// either half.
    /// </summary>
    static JsonArray VerbRows(List<(string Name, FaceMaterial Face)> faces)
    {
        UUID plain = faces[0].Face.ID;
        UUID two = faces[1].Face.ID;
        var rows = new JsonArray();

        rows.Add(Dispatch("empty-get", "GET", [], Array.Empty<byte>(),
            "An empty store. 756 rebuilds, 778 stores what it built and 780 answers it, so the "
            + "reply is the computed document and not GetPutEmptyResponseBytes (68)."));

        rows.Add(Dispatch("held-get-one", "GET", ["plain"], Array.Empty<byte>(),
            "One held material: the row is ID and Material, 764-769."));

        rows.Add(Dispatch("held-get-two", "GET", ["plain", "two"], Array.Empty<byte>(),
            "Two held materials. The order is the pin's Dictionary's and not fixed; Ferroan sorts "
            + "by id and says so, so this row is compared with its rows sorted."));

        rows.Add(Dispatch("post-ordered", "POST", ["plain", "two"], ZippedBody([plain, two]),
            "505-531 appends one row per element in the request's own order."));

        rows.Add(Dispatch("post-repeat", "POST", ["plain", "two"], ZippedBody([two, plain, two]),
            "A repeat of one id twice appends twice (511-521): the order is the viewer's."));

        rows.Add(Dispatch("post-uuid-id", "POST", ["plain"], ZippedBodyUuids([plain]),
            "The same request with the held id spelled as an LLSD <uuid> element instead of a "
            + "binary. 502 reads every element through elem.AsBinary() and not through a binary "
            + "test, and AsBinary answers the uuid's sixteen bytes (zipped_element), so the pin "
            + "appends one row here exactly as it does for post-ordered's binary element. "
            + "Ferroan dropped this element before the uuid arm was ported, which answered 200 "
            + "with an empty array."));

        rows.Add(Dispatch("post-element-is-a-map", "POST", ["plain"], ZippedBodyMapFirst(plain),
            "A <map> element inside the request's array, first, with one held id behind it. 502 "
            + "reads every element through elem.AsBinary(), and a map is the one element type that "
            + "call throws on (zipped_element's map row, InvalidCastException); what differs from "
            + "post-zipped-is-a-map is where the call sits. 502 is inside the loop's own try at "
            + "500, whose catch at 526-530 logs and continues, so the element is skipped and the "
            + "walk reaches the id behind it: 200 with that one row, and not the 500 the same read "
            + "reaches at 491. The map is first on purpose, so a walk that stopped where the read "
            + "threw answers no rows and this row tells it from one that carried on."));

        rows.Add(Dispatch("post-unknown", "POST", ["plain"], ZippedBody([Stranger]),
            "An id the store does not hold is logged and skipped (515-523), so the reply goes out "
            + "empty and the status is still 200."));

        rows.Add(Dispatch("post-absent-zipped", "POST", [],
            Body("<llsd><map><key>Other</key><integer>1</integer></map></llsd>"),
            "488's TryGetValue falls through and 542 answers the empty array."));

        rows.Add(Dispatch("post-not-a-map", "POST", [],
            Body("<llsd><array><integer>1</integer></array></llsd>"),
            "478 casts to OSDMap and the InvalidCastException is caught at 480, which sets 400; "
            + "262 then overwrites it with 200 and RawBuffer was never set. TB467."));

        rows.Add(Dispatch("post-bad-deflate", "POST", [], ZippedBodyRaw("not-a-deflate-stream"),
            "534's catch sets 400 and 262 overwrites it with 200. TB467."));

        rows.Add(Dispatch("post-zipped-not-binary", "POST", [],
            Body("<llsd><map><key>Zipped</key><integer>7</integer></map></llsd>"),
            "The element is present and is not a binary, and the reply is 200 with no body — "
            + "the same signature as the two rows above, and not the 500 an escaping throw "
            + "would reach. `zipped_element` records what 491's AsBinary does on each type "
            + "and `handler_status` what the handler left, so the mechanism is measured."));

        rows.Add(Dispatch("post-zipped-is-a-map", "POST", [],
            Body("<llsd><map><key>Zipped</key><map><key>a</key><integer>1</integer>"
                + "</map></map></llsd>"),
            "The one element type whose AsBinary throws rather than answering bytes "
            + "(zipped_element), and 491 sits outside the try at 493, so the throw "
            + "escapes the handler and SimpleStreamHandler.Handle 98-101 answers 500. "
            + "This is the one row where the pin's status is not the overwrite's."));

        rows.Add(Dispatch("unlisted-verb", "DELETE", [], Array.Empty<byte>(),
            "258's default arm answers 404 and returns before 262, so this is the one verb the "
            + "overwrite does not reach."));

        rows.Add(Dispatch("put-unparseable", "PUT", [], Body("not xml at all"),
            "252 routes a PUT to RenderMaterialsPutCap (553), whose parse fails at 558 and whose "
            + "catch answers 400 at 562 — before any scene is reached. 262 overwrites it. TB467."));

        return rows;
    }

    /// <summary>
    /// One row: a fresh module, the named faces in its store, the request driven
    /// through the handler the pin registered, and everything the handler left.
    /// </summary>
    static JsonObject Dispatch(string name, string verb, string[] store, byte[] request, string note)
    {
        var faces = Faces();
        var rig = new Rig(Agent, CapPath);
        Seed(rig, faces, store);
        (int status, byte[] body, CapResponse response) = Drive(rig, verb, request);
        byte[] payload = body ?? Array.Empty<byte>();
        byte[] inflated = payload.Length == 0 ? null : Inflated(payload);
        var held = new JsonArray();
        foreach (string entry in store)
            held.Add(entry);
        return new JsonObject
        {
            ["name"] = name,
            ["verb"] = verb,
            ["cap"] = CapName,
            ["store"] = held,
            ["request"] = Convert.ToBase64String(request),
            ["request_sha256"] = Sha(request),
            ["status"] = status,
            ["body"] = Encoding.UTF8.GetString(payload),
            ["body_bytes"] = Convert.ToBase64String(payload),
            ["body_sha256"] = Sha(payload),
            ["body_length"] = payload.Length,
            ["inflated_sha256"] = inflated is null ? null : Sha(inflated),
            ["inflated_length"] = inflated?.Length ?? -1,
            ["content_type_set"] = response.ContentTypeSet,
            ["content_type_default"] = (string)DefaultContentType.GetValue(null),
            ["note"] = note,
        };
    }

    /// <summary>
    /// The status the handler alone leaves beside the status the dispatcher
    /// answers. <c>RenderMaterialsPostCap</c> (473) and <c>RenderMaterialsPutCap</c>
    /// (553) are both public, so the first half of each pair is the pin's own
    /// handler called directly and the second is the same body through the handler
    /// <c>OnRegisterCaps</c> registered. The pair is the evidence for TB467: 262
    /// writes OK after every arm but the default, so a 400 a handler sets never
    /// reaches the wire.
    /// </summary>
    static JsonArray HandlerStatusRows(List<(string Name, FaceMaterial Face)> faces)
    {
        var rows = new JsonArray();
        foreach ((string name, string verb, byte[] body) in new[]
        {
            ("post-not-a-map", "POST", Body("<llsd><array><integer>1</integer></array></llsd>")),
            ("post-bad-deflate", "POST", ZippedBodyRaw("not-a-deflate-stream")),
            ("post-zipped-not-binary", "POST",
                Body("<llsd><map><key>Zipped</key><integer>7</integer></map></llsd>")),
            ("put-unparseable", "PUT", Body("not xml at all")),
        })
        {
            var direct = new Rig(Agent, CapPath);
            var response = new CapResponse();
            // The handler is called bare, so a throw that escapes it is recorded
            // rather than lost: 491 sits outside the `try` at 493, and whether it
            // throws here is what decides between the 500 `SimpleStreamHandler.Handle`
            // 98-101 would answer and the 400 the `catch` at 534 sets.
            string threw = null;
            try
            {
                if (verb == "POST")
                    direct.Module.RenderMaterialsPostCap(new CapRequest(verb, CapPath, body), response, Agent);
                else
                    direct.Module.RenderMaterialsPutCap(new CapRequest(verb, CapPath, body), response, Agent);
            }
            catch (Exception error)
            {
                threw = error.GetType().Name;
            }

            var dispatched = new Rig(Agent, CapPath);
            (int status, byte[] answered, _) = Drive(dispatched, verb, body);
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["verb"] = verb,
                ["handler_status"] = response.StatusCode,
                ["handler_body_set"] = response.RawBuffer != null,
                ["handler_threw"] = threw,
                ["dispatched_status"] = status,
                ["dispatched_body_set"] = answered != null,
                ["note"] = "the handler's own status beside what the dispatcher answers for it",
            });
        }
        return rows;
    }

    /// <summary>
    /// What 491's <c>tmpOSD.AsBinary()</c> does when the <c>Zipped</c> element is
    /// not a binary. The verbs row answers 200 with no body, which is the signature
    /// of a 400 overwritten at 262 and not of the 500 an escaping throw reaches, so
    /// this says which of the two the pin's code produces: a throw here escapes the
    /// handler and <c>SimpleStreamHandler.Handle</c> 98-101 answers 500, while a
    /// null reaches <c>ZDecompressBytesToOsd</c> inside the try at 493 and is caught
    /// at 534 as a 400. The absent row is the key <c>TryGetValue</c> at 488 does not
    /// find, which never reaches 491 at all. The map is the one type that throws, so
    /// the <c>post-zipped-is-a-map</c> verb row carries the 500 it reaches.
    /// <para>
    /// The same call reads the elements of the array 502 walks, and the three rows
    /// that name an element type rather than the <c>Zipped</c> element itself are
    /// for that loop: <c>uuid</c> is the spelling the <c>post-uuid-id</c> verb row
    /// posts, <c>long-string</c> is a string past the sixteen bytes
    /// <c>new(UUID, byte[], 0)</c> needs, and <c>map</c> is the element
    /// <c>post-element-is-a-map</c> posts inside the request's array ahead of a
    /// held id. The first two answer bytes and neither throws, so both reach the
    /// read and name an id. The map's is the one that throws, and the verb row is
    /// what measures where the throw lands: inside the loop's own <c>try</c> at 500,
    /// whose <c>catch</c> at 526-530 logs and continues and the ids behind the
    /// element are answered, and not at 491 outside any <c>try</c>.
    /// </para>
    /// <para>
    /// <c>id_from_bytes</c> is what 502's own <c>new(elem.AsBinary(), 0)</c> answers
    /// on the bytes measured above, in the hyphenated form the rest of this fixture
    /// records a <c>UUID</c> as, and <c>id_threw</c> names that construction's
    /// exception or is null where it answered. Both are null on the <c>absent</c>
    /// row, which never reaches 502, and on the <c>map</c> row, whose
    /// <c>AsBinary</c> threw at 491.
    /// </para>
    /// <para>
    /// What the two together measure is that the construction throws on nothing: it
    /// reads the array in order and zero-fills to sixteen, so the integer names
    /// <c>00000007-0000-0000-0000-000000000000</c>, the five-byte string
    /// <c>73657665-6e00-0000-0000-000000000000</c>, the empty array the nil id, the
    /// three-byte binary <c>01020300-0000-0000-0000-000000000000</c> and the
    /// twenty-character string the id of its first sixteen characters. Every
    /// element but a map and the absent key therefore names an id, and 515-523
    /// skips the ones the store does not hold. That is the measurement the port's
    /// element conversion rests on, and it is not what <c>AsBinary</c>'s lengths
    /// alone say: read as a requirement of sixteen bytes, those lengths describe a
    /// throw that does not happen.
    /// </para>
    /// </summary>
    static JsonArray ZippedElementRows()
    {
        var rows = new JsonArray();
        foreach ((string type, OSD value) in new[]
        {
            ("integer", OSD.FromInteger(7)),
            ("string", OSD.FromString("seven")),
            ("array", new OSDArray()),
            ("map", new OSDMap()),
            ("binary", OSD.FromBinary([1, 2, 3])),
            ("uuid", OSD.FromUUID(new("92392392-3923-9239-2392-392392392393"))),
            ("long-string", OSD.FromString("0123456789abcdefghij")),
            ("absent", null),
        })
        {
            string threw = null;
            byte[] bytes = null;
            if (value is not null)
            {
                try
                {
                    bytes = value.AsBinary();
                }
                catch (Exception error)
                {
                    threw = error.GetType().Name;
                }
            }
            // 502's construction, on the bytes the call above answered. This is the
            // half the probe used to leave to the port: whether the read tolerates an
            // array that is not exactly sixteen bytes, and what it makes of one that
            // is not a uuid at all.
            string id = null;
            string idThrew = null;
            if (bytes is not null)
            {
                try
                {
                    id = new UUID(bytes, 0).ToString();
                }
                catch (Exception error)
                {
                    idThrew = error.GetType().Name;
                }
            }
            rows.Add(new JsonObject
            {
                ["type"] = type,
                ["as_binary_is_null"] = bytes is null,
                ["as_binary_length"] = bytes?.Length ?? 0,
                ["threw"] = threw,
                ["id_from_bytes"] = id,
                ["id_threw"] = idThrew,
            });
        }
        return rows;
    }

    // -------------------------------------------------------------------- casts

    /// <summary>
    /// The scale both encodings multiply by: <c>float scale = 10000f</c> at 257 in
    /// <c>toOSD</c> and <c>const float scale = 10000f</c> at 289 in
    /// <c>toLLSDxml</c>. Two declarations of the same number, and the only
    /// difference between the two encodings is the <c>+ 0.5f</c> the second adds.
    /// </summary>
    const float CastScale = 10000f;

    /// <summary>
    /// What the two casts answer when the float they are given is outside the
    /// range an <c>int</c> holds: <c>(int)(scale * value)</c> at 260-271 and
    /// <c>(int)(scale * value + 0.5f)</c> at 300-311.
    ///
    /// Every input arrives through <c>float.Parse</c> and not as a literal, so
    /// that nothing is folded at compile time and the row records what the
    /// runtime's cast answers. Both answers are then read back out of the pin's
    /// own encoding — the <c>OSDMap</c> <c>toOSD</c> built and the document
    /// <c>toLLSDxml</c> wrote — and not recomputed here, so what is recorded is
    /// the value the pin stores and a viewer or an asset carries.
    ///
    /// The reach is a stored asset and not a wire map. The pin's own
    /// <c>FaceMaterial(OSDMap)</c> (165-193) reads a float field as
    /// <c>LOAD_SCALE * (float)value.AsReal()</c> (171-182, the scale at 169), and
    /// <c>AsReal</c> of a <c>&lt;real&gt;</c> is that real, so an
    /// <c>osmaterial</c> a grid wrote can carry a float of any size into the
    /// field and the field can then be written back out by either encoding.
    ///
    /// The inputs separate the three ways the range is exceeded, and the
    /// <c>product</c> field is what tells them apart. <c>1e6</c> and <c>1e30</c>
    /// have a product that is a finite float and simply too large for an
    /// <c>int</c> — <c>1E+10</c> and <c>1.00000004E+34</c>, the second already
    /// carrying the float's own rounding. <c>1e35</c> is finite and representable
    /// while its product is past the largest float, so the multiplication becomes
    /// an infinity before the cast ever sees it. <c>Infinity</c> starts as an
    /// infinity and stays one. <c>NaN</c> is not an overflow at all: its product is
    /// NaN and both casts answer 0.
    ///
    /// Rust's <c>as i32</c> saturates the same way — <c>i32::MAX</c> above the
    /// range, <c>i32::MIN</c> below it and 0 for NaN — which is what
    /// <c>an_out_of_range_float_saturates_alike</c> in
    /// <c>crates/ferroan-scene/src/materials.rs</c> reads out of the fixture and
    /// asserts of every row below. Before this section existed those expectations
    /// were transcribed from a probe run by hand, and a pin bump could have moved
    /// them with nothing reddening.
    /// </summary>
    static JsonArray CastRows()
    {
        var rows = new JsonArray();
        foreach (string input in new[]
        {
            "1.2", "-1.2", "1e6", "-1e6", "1e30", "-1e30", "1e35", "-1e35", "Infinity",
            "-Infinity", "NaN",
        })
        {
            float value = float.Parse(input, System.Globalization.CultureInfo.InvariantCulture);
            var face = new FaceMaterial { NormalOffsetX = value };
            OSDMap osd = face.toOSD();
            OSDMap fromAsset = (OSDMap)OSDParser.DeserializeLLSDXml(face.toLLSDxml());
            rows.Add(new JsonObject
            {
                ["input"] = input,
                ["field"] = "NormOffsetX",
                ["parsed"] = Shown(value),
                ["product"] = Shown(CastScale * value),
                ["to_osd"] = Text(osd["NormOffsetX"]),
                ["asset"] = Text(fromAsset["NormOffsetX"]),
            });
        }
        return rows;
    }

    /// <summary>
    /// A float as a string that does not move with the host, for the two fields
    /// of every row that record the input and its product rather than an answer.
    /// <c>R</c> is the round-trip format, so <c>1e30</c> reads back as
    /// <c>1E+30</c>, its product as <c>1.00000004E+34</c> and the infinities and
    /// the NaN as themselves.
    /// </summary>
    static string Shown(float value) =>
        value.ToString("R", System.Globalization.CultureInfo.InvariantCulture);

    // ------------------------------------------------------------------- cache

    /// <summary>
    /// The thirty-second window (746-758): a second GET inside it is served from
    /// <c>CacheGet</c> and does not read <c>m_Materials</c> again, and a GET past
    /// it rebuilds. <c>CacheGetTime</c> is written by reflection so the far side
    /// of the window does not cost half a minute of wall clock.
    /// </summary>
    static JsonArray CacheRows(List<(string Name, FaceMaterial Face)> faces)
    {
        var rig = new Rig(Agent, CapPath);
        Seed(rig, faces, ["plain"]);

        byte[] first = Get(rig);
        byte[] second = Get(rig);
        bool cached = first.SequenceEqual(second);

        // The far side: put a second material in the store, then move the stamp
        // past the window and read again.
        Seed(rig, faces, ["two"]);
        CacheGetTime.SetValue(rig.Module, Util.GetTimeStamp() - 31);
        byte[] past = Get(rig);
        byte[] rebuilt = (byte[])CacheGet.GetValue(rig.Module);

        return
        [
            new JsonObject
            {
                ["name"] = "get-cache-window",
                ["window_seconds"] = 30,
                ["inside_window_same"] = cached,
                ["first_sha256"] = Sha(first),
                ["second_sha256"] = Sha(second),
                ["after_window_differs"] = !past.SequenceEqual(second),
                ["after_window_sha256"] = Sha(past),
                ["after_window_rows"] = RowCount(past),
                // The three documents, after inflation and before compression, so
                // that the Rust side can show the cache moved and the stream did
                // not decide it.
                ["first_inflated_sha256"] = Sha(Inflated(first)),
                ["second_inflated_sha256"] = Sha(Inflated(second)),
                ["after_window_inflated_sha256"] = Sha(Inflated(past)),
                ["after_window_inflated_length"] = Inflated(past).Length,
                ["cache_get_equals_last_reply"] = rebuilt != null && rebuilt.SequenceEqual(past),
                ["note"] = "756 rebuilds when the cache is null or older than 30, 758 stamps before "
                    + "the rebuild, and 780 answers CacheGet",
            },
        ];
    }

    // --------------------------------------------------------------------- zip

    /// <summary>
    /// The pin's own zip pair (796-813) over the documents the cap answers with:
    /// an empty array, which is what a first GET on an empty store zips, and two
    /// faces' <c>toOSD</c> maps. The inflated bytes are recorded because the LLSD
    /// binary inside is what the Rust side parses, and the raw
    /// <c>SerializeLLSDBinary</c> (798) because that is the document Ferroan's own
    /// binary writer has to agree with. The compressed bytes are recorded as a
    /// **measurement and not a requirement**: <c>DeflateStream</c> and flate2's
    /// <c>Compression::best</c> agree on the empty array's twelve bytes, which is
    /// why <c>GetPutEmptyResponseBytes</c> (68) is a constant the Rust side can
    /// answer byte for byte, and disagree on the two larger documents, which no
    /// viewer can tell because it inflates before it reads.
    /// </summary>
    static JsonArray ZipRows(List<(string Name, FaceMaterial Face)> faces)
    {
        var rows = new JsonArray();
        foreach ((string name, OSD value) in new (string, OSD)[]
        {
            ("empty-array", new OSDArray()),
            ("face-osd", faces[0].Face.toOSD()),
            ("face-asset-osd", faces[1].Face.toOSD()),
        })
        {
            OSD zipped = MaterialsModule.ZCompressOSD(value, false);
            byte[] compressed = zipped.AsBinary();
            byte[] raw = OSDParser.SerializeLLSDBinary(value, false);
            OSD back = MaterialsModule.ZDecompressBytesToOsd(compressed);
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["value"] = Text(value),
                ["binary"] = Convert.ToHexString(raw).ToLowerInvariant(),
                ["compressed"] = Convert.ToBase64String(compressed),
                ["compressed_sha256"] = Sha(compressed),
                ["compressed_length"] = compressed.Length,
                ["inflated"] = Convert.ToHexString(Inflate(compressed)).ToLowerInvariant(),
                ["round_trip"] = Text(back),
                ["use_header"] = false,
            });
        }
        return rows;
    }

    // -------------------------------------------------------------- encodings

    /// <summary>
    /// <c>FaceMaterial</c>'s two encodings of the same floats, which disagree:
    /// <c>toOSD</c> (254-285) writes <c>(int)(scale * value)</c> and truncates
    /// toward zero, and <c>toLLSDxml</c> (287-333) writes
    /// <c>(int)(scale * value + 0.5f)</c> and rounds. A viewer reads the first off
    /// the cap and the second off the stored asset, so both are recorded and the
    /// disagreement is measured rather than described.
    /// </summary>
    static JsonArray EncodingRows(List<(string Name, FaceMaterial Face)> faces)
    {
        var rows = new JsonArray();
        foreach ((string name, FaceMaterial face) in faces)
        {
            OSDMap osd = face.toOSD();
            byte[] asset = face.toLLSDxml();
            OSDMap fromAsset = (OSDMap)OSDParser.DeserializeLLSDXml(asset);
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["id"] = face.ID.ToString(),
                ["to_osd"] = Text(osd),
                ["asset"] = Convert.ToBase64String(asset),
                ["asset_sha256"] = Sha(asset),
                ["asset_round_trip"] = Text(fromAsset),
                ["agree"] = Agreement(osd, fromAsset),
                ["fields"] = Fields(osd, fromAsset),
            });
        }
        return rows;
    }

    /// <summary>The seventeen keys <c>toOSD</c> (254-285) writes, in its own
    /// order. Both encodings write the same list, so the comparison walks the
    /// list and never a map's own enumeration.</summary>
    static readonly string[] Keys =
    [
        "NormMap", "NormOffsetX", "NormOffsetY", "NormRepeatX", "NormRepeatY", "NormRotation",
        "SpecMap", "SpecOffsetX", "SpecOffsetY", "SpecRepeatX", "SpecRepeatY", "SpecRotation",
        "SpecColor", "SpecExp", "EnvIntensity", "DiffuseAlphaMode", "AlphaMaskCutoff",
    ];

    static JsonArray Fields(OSDMap osd, OSDMap fromAsset)
    {
        var rows = new JsonArray();
        foreach (string key in Keys)
        {
            string left = Try(osd, key);
            string right = Try(fromAsset, key);
            rows.Add(new JsonObject
            {
                ["key"] = key,
                ["to_osd"] = left,
                ["asset"] = right,
                ["agree"] = left != null && right != null && left == right,
            });
        }
        return rows;
    }

    static string Try(OSDMap map, string key) =>
        map.TryGetValue(key, out OSD value) ? Text(value) : null;

    static bool Agreement(OSDMap osd, OSDMap fromAsset) =>
        Keys.All(key => Try(osd, key) == Try(fromAsset, key));

    // ---------------------------------------------------------- legacy attribute

    /// <summary>
    /// <c>GetLegacyStoredMaterialsInPart</c> (269-334), the half of the module's
    /// first fill that reads the materials out of a part's own
    /// <c>OpenSim</c>/<c>Materials</c> dictionary attribute instead of fetching an
    /// asset. <c>GetStoredMaterialsInPart</c> runs it at 348, before the first
    /// face at 352, so an id the attribute carries is in the collection by the
    /// time 386 asks about it and 392 never fetches that asset.
    /// </summary>
    /// <remarks>
    /// The method reads nothing but <c>part.DynAttrs</c>, the module's two public
    /// dictionaries (61-62) and the private <c>materialslock</c> (59), so it runs
    /// on a part built by the no-argument constructor (<c>SceneObjectPart.cs</c>
    /// 457, whose own comment calls it "region restore db code") with no scene
    /// attached, as the rest of this oracle does. Each row builds a fresh module,
    /// so the dictionaries start empty and one row's adoption cannot reach the
    /// next. <c>m_Materials</c> is a <c>Dictionary</c> whose enumeration order no
    /// two runs agree on, as the <c>held-get-two</c> row says, so every row sorts
    /// its ids; the order the walk adopted them in is not observable from outside.
    /// <para>
    /// No writer of the attribute exists anywhere in the pinned tree — the only
    /// readers are 282 and <c>UuidGatherer.cs</c> 719 — so the shape these rows
    /// build is the shape the older module wrote and the shape an archive or a
    /// database column can still carry today. <c>OSDID.AsUUID()</c> at 310 lives
    /// in <c>UtopiaSkye.OpenMetaverse.StructuredData</c>, a package and not
    /// source in this tree, so which spellings of <c>ID</c> it accepts is measured
    /// here rather than read. The measurement is the port's expectation source:
    /// <c>legacy_entry_id</c> takes its answer from <c>Llsd::as_uuid</c>, which
    /// agrees with it for a uuid, for a string, for an integer and for a map, and
    /// differs on one spelling — a 16-byte binary, where the pin answers
    /// <c>UUID.Zero</c> and <c>as_uuid</c> reads the bytes. That difference is
    /// recorded against <c>as_uuid</c> itself and not restated here. What the port
    /// does not follow at all is the nil: 311-323 adopt an element whose id names
    /// no uuid under <c>UUID.Zero</c>, and Ferroan skips it
    /// (<c>docs/found/Q923.md</c>).
    /// </para>
    /// <para>
    /// <c>store_removed</c> is the row's witness of 287-288: the pin takes the
    /// store out of the part's attribute and marks it changed, which is why its
    /// next start finds nothing to migrate. Ferroan reads the same attribute and
    /// adopts the same pairs but cannot write the part back, so the attribute
    /// stays; adoption is idempotent for that reason, 311-312 skipping an id the
    /// collection already holds.
    /// </para>
    /// </remarks>
    static JsonArray LegacyRows(List<(string Name, FaceMaterial Face)> faces)
    {
        OSDMap plainMap = (OSDMap)faces[0].Face.toOSD();
        UUID plain = faces[0].Face.ID;
        var rows = new JsonArray();

        rows.Add(Legacy("no-dyn-attrs", null, null,
            "271-272: a part with no DynAttrs returns false before the attribute is read."));
        rows.Add(Legacy("no-store", new DAMap(), null,
            "280: ContainsStore is false, so nothing is read, nothing is removed and partchanged stays false."));
        rows.Add(Legacy("namespace-is-not-a-map", NamespaceNotAMap(), null,
            "280 reaches ContainsStore, which casts the namespace to OSDMap and throws; that throw sits outside the try at 306, so it escapes 348 and the part contributes nothing."));
        rows.Add(Legacy("store-without-materials", AttributeStore(new OSDMap()), null,
            "282-288: the store exists and holds no Materials key, so OSMaterials stays null, RemoveStore runs, partchanged is true, and 291 returns it."));
        rows.Add(Legacy("materials-is-a-map", AttributeStore(new OSDMap { ["Materials"] = new OSDMap() }), null,
            "291: an OSDMap is not an OSDArray, so the walk is skipped and the store is still removed."));
        rows.Add(Legacy("one-plain-element", Attribute(Element(OSD.FromUUID(plain), plainMap)), null,
            "306-323: one element adopts one material at a refcount of 0, and the map the module holds is the one the asset path decodes from the same document."));
        rows.Add(Legacy("id-is-a-string", Attribute(Element(OSD.FromString(plain.ToString()), plainMap)), null,
            "310 over an ID spelled as a string: it is the canonical form UUID.ToString() writes, AsUUID parses it, and the element adopts the id the asset path holds for the same face."));
        rows.Add(Legacy("id-is-bytes", Attribute(Element(OSD.FromBinary(plain.GetBytes()), plainMap)), null,
            "310 over an ID spelled as an LLSD binary, the spelling ZippedBody writes for the POST cap: AsUUID answers the nil uuid for it rather than reading the sixteen bytes, so the element adopts under UUID.Zero and the material the bytes name is not in the store under its own id."));
        rows.Add(Legacy("id-is-an-integer", Attribute(Element(OSD.FromInteger(7), plainMap)), null,
            "310 over an ID that names no uuid: AsUUID answers the nil uuid and does not throw, so 311-323 adopt the element under UUID.Zero and the count is 1 and not 0. The catch at 326 is not what this row measures."));
        rows.Add(Legacy("id-is-a-map", Attribute(Element(new OSDMap(), plainMap)), null,
            "310 over an ID spelled as a map: the nil uuid again, and 311-323 adopt the element under it, so the count is 1 and the id is not the one the face names."));
        rows.Add(Legacy("id-absent", Attribute(Element(null, plainMap)), null,
            "303: TryGetValue(\"ID\") is false, so the element is skipped and the material is not read."));
        rows.Add(Legacy("material-absent", Attribute(Element(OSD.FromUUID(plain), null)), null,
            "303: TryGetValue(\"Material\") is false, so the element is skipped."));
        rows.Add(Legacy("material-is-a-string", Attribute(Element(OSD.FromUUID(plain), OSD.FromString("seven"))), null,
            "304: OSDMaterial is OSDMap is false, so the element is skipped."));
        rows.Add(Legacy("element-is-not-a-map", Attribute(OSD.FromInteger(7)), null,
            "301: elemOsd is OSDMap matMap is false, so the element is skipped."));
        rows.Add(Legacy("noop-material", Attribute(
            Element(OSD.FromUUID(plain), new OSDMap { ["DiffuseAlphaMode"] = OSD.FromInteger(1) }), null), null,
            "316-319: alpha mode 1 with neither map is the no-op, the copy constructor's own test, so the element is skipped, 322 never runs and the count is 0."));
        rows.Add(Legacy("empty-material-map", Attribute(Element(OSD.FromUUID(plain), new OSDMap())), null,
            "316-319 over an empty material map: DiffuseAlphaMode copies as 0, the no-op test asks for 1, so the test is false and the element adopts at a refcount of 0. An empty map is not a no-op here, which is the figure Ferroan's is_noop has to answer the same way."));
        rows.Add(Legacy("repeated-id", Attribute(
            Element(OSD.FromUUID(plain), plainMap),
            Element(OSD.FromUUID(plain), plainMap)), null,
            "311-312: the second element finds the id the first one just stored and continues, so the refcount stays at 0 rather than rising as 388 would raise it."));
        rows.Add(Legacy("already-held", Attribute(Element(OSD.FromUUID(plain), plainMap)),
            module =>
            {
                FaceMaterial held = Stored(faces[0].Face);
                module.m_Materials[held.ID] = held;
                module.m_MaterialsRefCount[held.ID] = 7;
            },
            "311-312 over an id the collection already holds: the element is skipped and neither the stored material nor the count of 7 is touched."));
        rows.Add(Legacy("bad-element-first", Attribute(
            Element(OSD.FromInteger(7), plainMap),
            Element(OSD.FromUUID(plain), plainMap)), null,
            "310 over an integer id adopts under the nil uuid and 311-323's ContainsKey test does not stop the walk, so the element after it adopts its own id and the row holds [nil, the real one]. The catch at 326 is not what keeps the walk going here, because AsUUID does not throw; this row is the measurement that says so."));
        {
            var many = new OSDArray();
            for (int index = 1; index <= 70; index++)
                many.Add(Element(OSD.FromUUID(LegacyId(index)), plainMap));
            rows.Add(Legacy("seventy-elements", AttributeStore(new OSDMap { ["Materials"] = many }), null,
                "299: the pin's foreach walks all seventy and stores all seventy, which is the count Ferroan's MAX_LEGACY_ENTRIES_PER_PART cuts at and the figure that cut is measured against."));
        }

        return rows;
    }

    /// <summary>
    /// One row: a fresh module, a part carrying <paramref name="attrs"/>, the
    /// method invoked once through reflection and whatever the call left behind.
    /// A throw the pin's own code raises is recorded as its type and not let
    /// through, because 280's cast is outside the <c>try</c> at 306 and the row
    /// that measures it has to say so.
    /// </summary>
    static JsonObject Legacy(string name, DAMap attrs, Action<MaterialsModule> seed, string note)
    {
        var module = new MaterialsModule();
        seed?.Invoke(module);
        var part = new SceneObjectPart { DynAttrs = attrs };

        string threw = null;
        bool? partchanged = null;
        try
        {
            partchanged = (bool)LegacyAdopt.Invoke(module, new object[] { part });
        }
        catch (TargetInvocationException error) when (error.InnerException is not null)
        {
            threw = error.InnerException.GetType().Name;
        }

        // 268 answers ContainsStore by casting the namespace to OSDMap, so a
        // part whose `OpenSim` value is not a map throws here too and the row
        // cannot say whether the store went: it records null, which means
        // "not measured" and covers a part with no DynAttrs at all. The throw
        // the *module* raises is `threw` above and is the measurement.
        bool? removed = null;
        if (attrs is not null)
        {
            try
            {
                removed = !attrs.ContainsStore("OpenSim", "Materials");
            }
            catch (InvalidCastException)
            {
                removed = null;
            }
        }
        var ids = new JsonArray();
        var refcounts = new JsonArray();
        var materials = new JsonArray();
        foreach (KeyValuePair<UUID, FaceMaterial> pair in
                 module.m_Materials.OrderBy(pair => pair.Key.ToString(), StringComparer.Ordinal))
        {
            ids.Add(pair.Key.ToString());
            refcounts.Add(
                module.m_MaterialsRefCount.TryGetValue(pair.Key, out int count) ? count : -1);
            materials.Add(Text(pair.Value.toOSD()));
        }

        return new JsonObject
        {
            ["name"] = name,
            ["note"] = note,
            ["partchanged"] = partchanged.HasValue
                ? JsonValue.Create(partchanged.Value)
                : null,
            ["threw"] = threw,
            ["store_removed"] = removed,
            ["count"] = ids.Count,
            ["ids"] = ids,
            ["refcounts"] = refcounts,
            ["materials"] = materials,
        };
    }

    /// <summary>
    /// <c>GetLegacyStoredMaterialsInPart</c> (269), private and reached by
    /// reflection as <c>OnRegisterCaps</c> is.
    /// </summary>
    static readonly MethodInfo LegacyAdopt =
        typeof(MaterialsModule).GetMethod(
            "GetLegacyStoredMaterialsInPart", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException(
            "MaterialsModule has no GetLegacyStoredMaterialsInPart");

    /// <summary>A <c>DAMap</c> whose <c>OpenSim</c> namespace holds the store.</summary>
    static DAMap AttributeStore(OSDMap store)
    {
        var attrs = new DAMap();
        attrs.SetStore("OpenSim", "Materials", store);
        return attrs;
    }

    /// <summary>A <c>DAMap</c> whose store holds an array of elements.</summary>
    static DAMap Attribute(params OSD[] elements)
    {
        var array = new OSDArray();
        foreach (OSD element in elements)
            array.Add(element);
        return AttributeStore(new OSDMap { ["Materials"] = array });
    }

    /// <summary>One element of the array: 303-304's two keys, each optional.</summary>
    static OSDMap Element(OSD id, OSD material)
    {
        var map = new OSDMap();
        if (id is not null)
            map["ID"] = id;
        if (material is not null)
            map["Material"] = material;
        return map;
    }

    /// <summary>A namespace that is not a map, for the cast 280 makes.</summary>
    static DAMap NamespaceNotAMap()
    {
        var attrs = new DAMap();
        attrs.TopLevelMap["OpenSim"] = OSD.FromInteger(1);
        return attrs;
    }

    /// <summary>A distinct id per index, for the row that counts the walk.</summary>
    static UUID LegacyId(int index)
    {
        var bytes = new byte[16];
        bytes[15] = (byte)((index >> 8) & 0xFF);
        bytes[14] = (byte)(index & 0xFF);
        return new UUID(bytes, 0);
    }

    // ----------------------------------------------------------------- harness

    /// <summary>
    /// Drive the handler <c>OnRegisterCaps</c> registered for the name and return
    /// what it left. A throw that escapes the handler is caught by
    /// <c>SimpleStreamHandler.Handle</c> (98-101), which answers 500, so nothing
    /// here can escape either.
    /// </summary>
    static (int status, byte[] body, CapResponse response) Drive(Rig rig, string verb, byte[] request)
    {
        ISimpleStreamHandler handler = rig.Handler(CapName);
        if (handler == null)
            throw new InvalidOperationException($"the pin registered no handler for {CapName}");
        var response = new CapResponse();
        handler.Handle(new CapRequest(verb, CapPath, request), response);
        return (response.StatusCode, response.RawBuffer, response);
    }

    /// <summary>
    /// Put the named materials in the module's own <c>m_Materials</c> (61) the way
    /// <c>GetStoredMaterialInFace</c> (377-435) fills it when a prim carrying a
    /// material reference enters the scene, through <see cref="Stored"/>, at
    /// refcount 1 as 431 sets it.
    /// <para>
    /// What this stores is the <b>decoded</b> face and not the face <c>genID()</c>
    /// (195-200) was called on. A region a viewer logs into holds the decoded
    /// face, and the Rust side reaches the same face through
    /// <c>MaterialsStore::decode_asset</c>, so this is the seed the reply rows are
    /// recorded against. Seeding the un-decoded face -- which the PUT path does at
    /// 689-690 -- would record a reply the Rust side cannot reproduce, because the
    /// difference is the codec's and not the port's.
    /// </para>
    /// </summary>
    static void Seed(Rig rig, List<(string Name, FaceMaterial Face)> faces, string[] names)
    {
        foreach (string name in names)
        {
            FaceMaterial face = null;
            foreach ((string entry, FaceMaterial candidate) in faces)
            {
                if (entry == name)
                {
                    face = candidate;
                    break;
                }
            }
            if (face is null)
                throw new InvalidOperationException($"no face named {name}");

            FaceMaterial stored = Stored(face);
            rig.Module.m_Materials[stored.ID] = stored;
            rig.Module.m_MaterialsRefCount[stored.ID] = 1;
        }
    }

    static byte[] Get(Rig rig)
    {
        var response = new CapResponse();
        rig.Module.RenderMaterialsGetCap(new CapRequest("GET", CapPath, Array.Empty<byte>()), response);
        return response.RawBuffer ?? Array.Empty<byte>();
    }

    /// <summary>
    /// The viewer's request document: a <c>Zipped</c> element holding the deflate
    /// stream of an LLSD array of the ids asked for, written by the pin's own
    /// compressor (796-803) and the pin's own XML encoder. This is the shape
    /// 488-497 reads.
    /// </summary>
    static byte[] ZippedBody(UUID[] ids)
    {
        var array = new OSDArray();
        foreach (UUID id in ids)
            array.Add(OSD.FromBinary(id.GetBytes()));
        return Encapsulate(MaterialsModule.ZCompressOSD(array, false));
    }

    /// <summary>
    /// The same request with each id spelled as an LLSD <c>&lt;uuid&gt;</c> element
    /// rather than as a binary. 502 reads every element through
    /// <c>elem.AsBinary()</c> and not through a binary test, so the two spellings
    /// reach the same <c>new(UUID, byte[], 0)</c>; <c>zipped_element</c> measures
    /// what that call answers for the uuid type.
    /// </summary>
    static byte[] ZippedBodyUuids(UUID[] ids)
    {
        var array = new OSDArray();
        foreach (UUID id in ids)
            array.Add(OSD.FromUUID(id));
        return Encapsulate(MaterialsModule.ZCompressOSD(array, false));
    }

    /// <summary>
    /// The viewer's request document with a <c>&lt;map&gt;</c> element first and one
    /// held id's binary second. 502 reads every element through
    /// <c>elem.AsBinary()</c>, and a map is the one element type that call throws
    /// on — <c>zipped_element</c>'s <c>map</c> row measures the
    /// <c>InvalidCastException</c> — but unlike the read at 491 this one sits inside
    /// the loop's own <c>try</c> at 500, whose <c>catch</c> at 526-530 logs and
    /// <c>continue</c>s. The map goes first, so the row measures the walk carrying
    /// on past the element it skipped and not merely the element's absence.
    /// </summary>
    static byte[] ZippedBodyMapFirst(UUID id)
    {
        var array = new OSDArray();
        array.Add(new OSDMap { ["a"] = OSD.FromInteger(1) });
        array.Add(OSD.FromBinary(id.GetBytes()));
        return Encapsulate(MaterialsModule.ZCompressOSD(array, false));
    }

    /// <summary>A <c>Zipped</c> element whose bytes are not a deflate stream.</summary>
    static byte[] ZippedBodyRaw(string text) =>
        Encapsulate(OSD.FromBinary(Encoding.UTF8.GetBytes(text)));

    static byte[] Encapsulate(OSD zipped)
    {
        var map = new OSDMap { ["Zipped"] = zipped };
        return Encoding.UTF8.GetBytes(OSDParser.SerializeLLSDXmlString(map));
    }

    static byte[] Body(string xml) => Encoding.UTF8.GetBytes(xml);

    static string Text(OSD value) => OSDParser.SerializeLLSDXmlString(value);

    /// <summary>
    /// The rows one reply carries, inflated out of its <c>Zipped</c> element with
    /// the pin's own decompressor (805-813), or -1 when the reply carries no
    /// readable <c>Zipped</c> element.
    /// </summary>
    static int RowCount(byte[] reply)
    {
        try
        {
            OSDMap map = (OSDMap)OSDParser.DeserializeLLSDXml(reply);
            if (!map.TryGetValue("Zipped", out OSD zipped))
                return -1;
            return ((OSDArray)MaterialsModule.ZDecompressBytesToOsd(zipped.AsBinary())).Count;
        }
        catch (Exception)
        {
            return -1;
        }
    }

    /// <summary>
    /// The document one reply carries, after inflation: the <c>Zipped</c> element's
    /// bytes read with the pin's own decompressor (805-813) and re-serialised with
    /// the raw <c>SerializeLLSDBinary</c> (798) that <c>ZCompressOSD</c> compressed.
    /// Null on a reply that carries no readable <c>Zipped</c> element.
    /// <para>
    /// This is the half of a reply a viewer reads, and the half two deflate
    /// implementations can be compared on. The whole-body digest beside it is not:
    /// <c>DeflateStream</c> and flate2's <c>Compression::best</c> are different
    /// programs, and on a document this small neither is wrong.
    /// </para>
    /// </summary>
    static byte[] Inflated(byte[] reply)
    {
        OSDMap map = (OSDMap)OSDParser.DeserializeLLSDXml(reply);
        if (!map.TryGetValue("Zipped", out OSD zipped))
            return null;
        OSD osd = MaterialsModule.ZDecompressBytesToOsd(zipped.AsBinary());
        return OSDParser.SerializeLLSDBinary(osd, false);
    }

    /// <summary>
    /// The bytes inside one <c>Zipped</c> element, inflated with the same
    /// <c>ZLibStream</c> the pin's decompressor opens at 808.
    /// </summary>
    static byte[] Inflate(byte[] compressed)
    {
        using var input = new MemoryStream(compressed);
        using var zlib = new ZLibStream(input, CompressionMode.Decompress);
        using var output = new MemoryStream();
        zlib.CopyTo(output);
        return output.ToArray();
    }

    static string Sha(byte[] bytes) =>
        Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
}