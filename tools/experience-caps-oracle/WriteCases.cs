// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q669 capture: the write half of `ExperienceModule.RegisterCaps`
// (131-165) — `AgentExperiences` GET and POST (141-145, 278-337) over
// `CanAcquireExperience` (342-351), `ExperiencePreferences` PUT and DELETE
// (169-188, 190-211, 240-271) over `SetExperiencePermissions` (367-387) and
// `ForgetExperiencePermissions` (389-404), `UpdateExperience` (150,
// 1021-1133) and `GetMetadata` (151, 950-1019).
//
// A row is one cap's story over one module, with the case data around it: the
// service's holdings, the scene's part and item for `GetMetadata`, the acquire
// policy with the two permission answers `CanAcquireExperience` asks, and the
// steps in order — a PUT then the GET that reads it, a create then the owned
// list the viewer diffs, a delete then the cache it left. So the recorded
// answer carries the effect and not only the shape.
//
// Two wirings produce the two kinds of answer, and every step says which it is
// through its `via`:
//
//   `registered` — `AgentExperiences` and `ExperiencePreferences` are the two
//   names `RegisterCaps` 141-145 and 161-165 register through
//   `RegisterSimpleHandler`. The run finds the `SimpleStreamHandler` the pin's
//   own registration produced, through the scene's caps event and the
//   listener's handler table as the preferences rows do, and calls its
//   `Handle`. The 405 of the dispatch default and the 500 of
//   `SimpleStreamHandler.Handle`'s catch (91-101) are that code's own.
//
//   `served` — `UpdateExperience` and `GetMetadata` are `base("POST", path)`
//   handlers over a real loopback `BaseHttpServer`, posted to over HTTP.
//   `BaseStreamHandler.Handle` 54-76 catches nothing, so a throw inside them —
//   the cast at 1046 and 979, the null dereference at 1112, the `Deserialize`
//   throw at 1045 — reaches `BaseHttpServer.HandleRequest`'s catch
//   (869-880), which sets the 500 and sends the buffer the handler never wrote.
//   That answer is the wire's, and it is what a port's 500 has to match, so it
//   is recorded and not transcribed.
//
// The wire halves are the pin's too: a `wire` step records the form the pinned
// connector posts and the bytes the pinned served post handler answers for it
// over the step's data, so the Rust side is served the pin's bytes and posts the
// pin's form.
//
// Three values are `UUID.Random()` per run and cannot be transcribed: the
// created experience's `public_id` (293), the fixture part's UUID and its
// inventory item's. The `GetMetadata` request bodies carry the two ids as the
// `{object_id}` and `{item_id}` tokens and the created id is recorded as the
// `{created_public_id}` token beside the facts of its shape (`created_count`,
// `created_id_versions`) rather than as a value, so the replay
// substitutes its own ids and compares the answer — which is what the row is
// about.

using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using System.Web;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Connectors;
using OpenSim.Services.Interfaces;

namespace Ferroan.ExperienceCapsOracle;

/// <summary>
/// The coercions the write handlers make and Q616's table does not cover:
/// `OSD.AsString()` and `OSD.AsUUID()` on every variant the pin's parsers can
/// produce, `HttpUtility.HtmlDecode` and `HtmlEncode` over the entity forms the
/// update handler's round trip turns on, and what `OSDMap`'s indexer answers for
/// a key the map does not hold, called directly on the assemblies the pin links.
/// `HandlePutExperiencePreferences` 255 compares `AsString()` with `"Allow"`,
/// `UpdateExperiencePostHandler` 1047-1054 reads three keys through `AsUUID()`,
/// four through `AsString()` and two through `AsInteger()`, 1060 and 1129 run
/// `HttpUtility` over the extended metadata, and `GetMetadataPostHandler` 986
/// and 992 read two through `AsUUID()`. Ferroan's `osd_as_string`,
/// `osd_as_uuid`, `html_decode` and the reply's encoder mirror these lines.
/// `AsInteger()` is Q616's `fixtures/region-write/cases/coerce.txt` table
/// (`coerce int` lines, which measure `String:abc -> 0` and the rest), which
/// this document repeats only for the two base-class undefs that table does not
/// reach.
/// </summary>
static class WriteCoercions
{
    public static JsonArray Rows()
    {
        var rows = new JsonArray();
        foreach ((string accessor, string label, OSD value) in Cases())
        {
            // The input the answer was measured on, as the LLSD XML a request
            // body would carry it in, and whether reparsing that XML answers the
            // accessor the same as the value did. The Rust replay reads the XML
            // and compares its own reading with `answer`; a row whose XML does
            // not carry the value is named and skipped there rather than
            // compared and wrong. LLSD XML has no type of its own for a URI, a
            // date or a binary, so those rows are the ones expected to land on
            // the other side of `carries`, and which of them do is measured here
            // and not assumed.
            string xml;
            try
            {
                xml = OSDParser.SerializeLLSDXmlString(value);
            }
            catch (Exception error)
            {
                xml = "EX:" + error.GetType().Name;
            }
            rows.Add(new JsonObject
            {
                ["accessor"] = accessor,
                ["label"] = label,
                ["answer"] = Measure(accessor, value),
                ["xml"] = xml,
                ["carries"] = Carries(accessor, value, xml),
            });
        }
        return rows;
    }

    /// Whether reparsing `xml` answers `accessor` the same as `value` did, which
    /// is the only sense in which the XML carries the row: the replay compares
    /// an accessor's answer and nothing else, so a value the XML changes for
    /// that accessor is a value the XML does not carry.
    static bool Carries(string accessor, OSD value, string xml)
    {
        if (xml.StartsWith("EX:"))
        {
            return false;
        }
        try
        {
            OSD back = OSDParser.DeserializeLLSDXml(Encoding.UTF8.GetBytes(xml));
            return Measure(accessor, value) == Measure(accessor, back);
        }
        catch
        {
            return false;
        }
    }

    static (string Accessor, string Label, OSD Value)[] Cases()
    {
        var dashed = UUID.Parse("a3794f65-d89a-493e-935f-a84d4cb62320");
        var epoch = new DateTime(2020, 1, 1, 5, 0, 0, DateTimeKind.Utc);
        var oneEntryMap = new OSDMap();
        oneEntryMap["a"] = OSD.FromInteger(1);
        var fourBytes = new byte[] { 1, 2, 3, 4 };

        // Each value carries the label its factory gives it, so the record
        // reads as the row it came from and no variant class's internals are
        // reached for.
        (string Label, OSD Value)[] values =
        {
            ("String:Allow", OSD.FromString("Allow")),
            ("String:Block", OSD.FromString("Block")),
            ("String:last", OSD.FromString("last")),
            ("String:empty", OSD.FromString("")),
            ("String:spaced-Allow", OSD.FromString("  Allow  ")),
            ("String:dashed-uuid", OSD.FromString("a3794f65-d89a-493e-935f-a84d4cb62320")),
            ("String:compact-uuid", OSD.FromString("66666666666646668666666666666666")),
            ("String:uuid-with-tail", OSD.FromString("a3794f65-d89a-493e-935f-a84d4cb62320tail")),
            ("String:not-a-uuid", OSD.FromString("not-a-uuid")),
            ("String:42", OSD.FromString("42")),
            ("String:2.5", OSD.FromString("2.5")),
            ("String:nel", OSD.FromString("a\nb")),
            ("Integer:42", OSD.FromInteger(42)),
            ("Integer:-7", OSD.FromInteger(-7)),
            ("Long:max", OSD.FromLong(long.MaxValue)),
            ("Real:2.5", OSD.FromReal(2.5)),
            ("Real:NaN", OSD.FromReal(double.NaN)),
            ("Boolean:true", OSD.FromBoolean(true)),
            ("Boolean:false", OSD.FromBoolean(false)),
            ("UUID:non-nil", OSD.FromUUID(dashed)),
            ("UUID:nil", OSD.FromUUID(UUID.Zero)),
            ("Date", OSD.FromDate(epoch)),
            ("Binary:four", OSD.FromBinary(fourBytes)),
            ("Binary:empty", OSD.FromBinary(new byte[0])),
            ("URI", OSD.FromUri(new Uri("http://x/"))),
            // The undef the parsers produce, as `tools/login-oracle` records
            // it: `new OSD()`, which `<undef/>` deserialises to.
            ("Undef", new OSD()),
            ("Map:empty", new OSDMap()),
            ("Map:one", oneEntryMap),
            ("Array:empty", new OSDArray()),
        };

        var cases = new List<(string, string, OSD)>();
        foreach ((string label, OSD value) in values)
        {
            cases.Add(("AsString", label, value));
            cases.Add(("AsUUID", label, value));
        }
        // The string forms `AsUUID()` tells apart. The three above answer the
        // dashed and the compact id and Zero for a tail, so the parse is not
        // the static `UUID.Parse` the URL reads go through (which ignores a
        // tail, `ExperienceModule.cs` 223 and 249); these nine rows pin what
        // it is instead — a leading and a trailing space, the upper-case
        // spelling, two one-short spellings, a compact id whose last character
        // is not hex, the brace form and a trailing newline.
        foreach ((string label, OSD value) in new[]
        {
            ("String:leading-space", OSD.FromString(" a3794f65-d89a-493e-935f-a84d4cb62320")),
            ("String:trailing-space", OSD.FromString("a3794f65-d89a-493e-935f-a84d4cb62320 ")),
            ("String:upper", OSD.FromString("A3794F65-D89A-493E-935F-A84D4CB62320")),
            ("String:dashed-35", OSD.FromString("a3794f65-d89a-493e-935f-a84d4cb6232")),
            ("String:dashed-37", OSD.FromString("a3794f65-d89a-493e-935f-a84d4cb62320-")),
            ("String:compact-bad-hex", OSD.FromString("6666666666664666866666666666666g")),
            ("String:compact-31", OSD.FromString("6666666666664666866666666666666")),
            ("String:braced", OSD.FromString("{a3794f65-d89a-493e-935f-a84d4cb62320}")),
            ("String:trailing-nel", OSD.FromString("a3794f65-d89a-493e-935f-a84d4cb62320\n")),
        })
        {
            cases.Add(("AsUUID", label, value));
        }

        // The indexer a handler's `map["key"]` reaches for a key the map does
        // not hold. `tools/login-oracle` records it answering an OSD whose
        // `AsString()` is ""; what `AsUUID()` answers it does not record, and
        // `UpdateExperiencePostHandler` 1047-1048 reads two ids that way.
        var missing = new OSDMap();
        OSD absent = missing["no-such-key"];
        cases.Add(("AsString", "Map:missing-key", absent));
        cases.Add(("AsUUID", "Map:missing-key", absent));
        // `AsInteger` on the two Q616's table does not reach: the undef the
        // indexer answers and the undef `new OSD()` is. Q616 measured the
        // variants' overrides; these two are the base class's own, which is
        // what a body missing `maturity` or `properties` (1053-1054) reads.
        cases.Add(("AsInteger", "Undef", new OSD()));
        cases.Add(("AsInteger", "Map:missing-key", absent));
        cases.Add(("type", "Map:missing-key", absent));
        cases.Add(("type", "Undef", new OSD()));
        cases.Add(("type", "String:Allow", OSD.FromString("Allow")));
        cases.Add(("type", "Integer:42", OSD.FromInteger(42)));

        // The HTML entity round trip 1060 and 1129 make. The pin calls
        // `HttpUtility.HtmlDecode` on the body's `extended_metadata` and
        // `HttpUtility.HtmlEncode` on the document it writes back, so the rows
        // each way are what Ferroan's `html_decode` and the reply's encoder
        // have to match — including the forms a hand-written port gets wrong:
        // the double-encoded `&amp;lt;`, the numeric and hex entities, an
        // entity `HttpUtility` does not know and the bare ampersand.
        foreach ((string label, string text) in new[]
        {
            ("plain", "<llsd><map/></llsd>"),
            ("lt-gt", "&lt;llsd&gt;&lt;map/&gt;&lt;/llsd&gt;"),
            ("amp", "a &amp; b"),
            ("amp-lt", "&amp;lt;"),
            ("quot", "&quot;x&quot;"),
            ("apos-numeric", "&#39;x&#39;"),
            ("lt-numeric", "&#60;llsd&#62;"),
            ("lt-hex-numeric", "&#x3C;llsd&#x3E;"),
            ("unknown", "&nosuch;"),
            ("nbsp", "&nbsp;"),
            ("bare-amp", "a & b"),
            ("empty", string.Empty),
        })
        {
            cases.Add(("HtmlDecode", label, OSD.FromString(text)));
            cases.Add(("HtmlEncode", label, OSD.FromString(text)));
        }

        // The nested-entity shapes the pin's own scan answers: the pin cuts an
        // entity candidate at the next `&` before its `;`, so `&&amp;` answers
        // `&&` and `&` + a run of fillers + `&amp;` answers the run as text
        // with the nested entity decoded at every filler. A probe measured
        // these off the same `System.Web.HttpUtility` the oracle resolves at
        // runtime, with the twelve rows above as its controls
        // (docs/found/Q669.md names its command and carries its record); the
        // rows are recorded here so the committed fixture, not the scratch
        // run, is what the Rust fidelity test reads. Decode-only: the encode
        // direction adds nothing these shapes do not already cover, the
        // `bare-amp` row above witnessing the `&` escaping they would make.
        foreach ((string label, string text) in new[]
        {
            ("nested-double-amp", "&&amp;"),
            ("nested-cut-unknown", "&amp&nosuch;"),
            ("nested-unknown-first", "&nosuch;&amp;"),
            ("nested-tail", "&" + new string('x', 40) + "&amp;b"),
            ("nested-filler-1", "&" + new string('x', 1) + "&amp;"),
            ("nested-filler-2", "&" + new string('x', 2) + "&amp;"),
            ("nested-filler-3", "&" + new string('x', 3) + "&amp;"),
            ("nested-filler-5", "&" + new string('x', 5) + "&amp;"),
            ("nested-filler-10", "&" + new string('x', 10) + "&amp;"),
            ("nested-filler-15", "&" + new string('x', 15) + "&amp;"),
            ("nested-filler-20", "&" + new string('x', 20) + "&amp;"),
            ("nested-filler-27", "&" + new string('x', 27) + "&amp;"),
            ("nested-filler-28", "&" + new string('x', 28) + "&amp;"),
            ("nested-filler-31", "&" + new string('x', 31) + "&amp;"),
            ("nested-filler-32", "&" + new string('x', 32) + "&amp;"),
            ("nested-filler-33", "&" + new string('x', 33) + "&amp;"),
            ("nested-filler-40", "&" + new string('x', 40) + "&amp;"),
        })
        {
            cases.Add(("HtmlDecode", label, OSD.FromString(text)));
        }
        return [.. cases];
    }

    static string Shown(string text) => text
        .Replace("\\", "\\\\")
        .Replace("\n", "<nel>")
        .Replace("\r", "<car>")
        .Replace("\t", "<vtab>");

    static string Measure(string accessor, OSD value)
    {
        try
        {
            return accessor switch
            {
                "AsString" => Shown(value.AsString() ?? "<null>"),
                "AsUUID" => $"uuid {value.AsUUID()}",
                "AsInteger" => value
                    .AsInteger()
                    .ToString(System.Globalization.CultureInfo.InvariantCulture),
                "HtmlDecode" => Shown(HttpUtility.HtmlDecode(value.AsString() ?? string.Empty)),
                "HtmlEncode" => Shown(HttpUtility.HtmlEncode(value.AsString() ?? string.Empty)),
                "type" => value.GetType().FullName,
                _ => throw new InvalidOperationException(accessor),
            };
        }
        catch (Exception error)
        {
            return $"EX:{error.GetType().Name}";
        }
    }
}

/// <summary>
/// One step of a write row: one request over the row's cap, one observation of
/// what the module and the service hold, or one service call through the pin's
/// connector over its served post handler.
/// </summary>
sealed class WriteStep
{
    /// <summary>`cap`, `cache`, `owned` or `written`.</summary>
    public string Kind = "cap";

    /// <summary>The method a `cap` step sends.</summary>
    public string Method = "GET";

    /// <summary>The raw query a `cap` step sends, tokens as written.</summary>
    public string Query = "";

    /// <summary>The request body a `cap` step sends, tokens as written.</summary>
    public string Body = "";

    /// <summary>What the body is, for the record.</summary>
    public string BodyNote = "";

    /// <summary>What the service's update answers, which 370 and 395 branch on.</summary>
    public bool UpdateResult = true;

    /// <summary>
    /// Whether this step's answer is the 500 the row means to record. The runner
    /// refuses a step whose status is not the one the row declared, so a body a
    /// builder mis-assembled fails the run instead of recording a 500 the row
    /// does not claim — the four `GetMetadata` rows that caught it are why the
    /// flag exists.
    /// </summary>
    public bool Expect500 = false;
}

/// <summary>One recorded row: one cap's story over one module.</summary>
sealed class WriteRow
{
    public string Label = "";
    public string Note = "";

    /// <summary>The cap the row runs: one of the four write names.</summary>
    public string Cap = "";
    public UUID Agent = Rows.AgentA;

    /// <summary>
    /// The `[Experience] ExperienceCreators` value (61), or null to leave the
    /// key out and the pin's default stand.
    /// </summary>
    public string Policy = null;

    /// <summary>
    /// Whether the two permission handlers `CanAcquireExperience` 342-351 asks
    /// are subscribed. `Scene.Permissions` 867-879 and 911-923 answer `true`
    /// with none, so a row that unsubscribes records the default a grid that
    /// never wired them runs.
    /// </summary>
    public bool SubscribePermissions = true;
    public bool EstateAllowed = true;
    public bool AdminAllowed = true;
    public Dictionary<UUID, ulong> Powers = new();

    /// <summary>Whether the scene holds a presence for the agent (592, 618).</summary>
    public bool Presence = false;

    /// <summary>
    /// Whether `OnNewClient` 113-116 filled the permission cache, which the
    /// row's permissions are. Null leaves the cache cold.
    /// </summary>
    public Dictionary<UUID, bool> Permissions = null;
    public bool FillCache = false;
    public ExperienceInfo[] Infos = [];
    public UUID[] Owned = [];

    /// <summary>What `UpdateExperienceInfo` answers: `echo`, `null` or `other`.</summary>
    public string UpdateInfoAnswer = "echo";
    public ExperienceInfo UpdateInfoOther;

    /// <summary>Whether a written row joins `Owned`, as a storing service does.</summary>
    public bool RememberCreated = false;

    /// <summary>
    /// Whether the scene holds a part with one task-inventory item, and the
    /// `ExperienceID` that item carries — the two reads
    /// `GetMetadataPostHandler` 996-1002 makes.
    /// </summary>
    public bool HasPart = false;
    public UUID PartExperience = UUID.Zero;

    public List<WriteStep> Steps = [];
}

/// <summary>The rows, in the order the four caps' stories run.</summary>
static class WriteRows
{
    /// <summary>The three policy names 342-351 switches on.</summary>
    public const string Default = "EstateManagersAndRegionOwners";
    public const string Anyone = "Anyone";
    public const string AdminsOnly = "AdminsOnly";

    public static List<WriteRow> All()
    {
        var rows = new List<WriteRow>();

        // ---- ExperiencePreferences PUT (240-271) ----

        rows.Add(Row("put allow stores the row", "ExperiencePreferences",
            "The body's one key is the experience and its `permission` is "
            + "`Allow`, so 255's ordinal compare is true: the service is written "
            + "with `Allowed`, the cache takes the row (372-375) and the answer "
            + "carries the id under `experiences` and `<undef />` under "
            + "`blocked` (259-263) — built from what the body asked and not from "
            + "the cache.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("PUT", body: Put(Rows.Second, Permission("Allow"))),
                Cache(),
            ]));

        rows.Add(Row("put block replaces the held row in place", "ExperiencePreferences",
            "`Block` is not `Allow`, so the compare is false and the write is "
            + "`Blocked`: the indexer set at 375 keeps the row's place, and the "
            + "answer carries the id under `blocked`.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true, [Rows.Second] = false },
            steps:
            [
                Cap("PUT", body: Put(Rows.First, Permission("Block"))),
                Cache(),
            ]));

        rows.Add(Row("put an ordinal compare that is not Allow blocks", "ExperiencePreferences",
            "255 compares ordinally, so the lower-case spelling is not `Allow` "
            + "and the row is stored blocked. A port that compared "
            + "case-insensitively answers the allowed shape here.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("PUT", body: Put(Rows.First, Permission("allow"))), Cache()]));

        rows.Add(Row("put a wrong-typed permission reads as not allowed", "ExperiencePreferences",
            "`AsString()` throws nothing (this document's `coercions`), so an "
            + "integer `permission` reads as its text and not as `Allow`: the row "
            + "is stored blocked rather than the request failing.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("PUT", body: Put(Rows.First,
                    "<map><key>permission</key><integer>1</integer></map>")),
                Cache(),
            ]));

        rows.Add(Row("put a body whose key count is not one writes nothing", "ExperiencePreferences",
            "246 counts the map's keys and writes only on one: two keys take the "
            + "empty answer at 269-270, with no service call and no cache write.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("PUT", body:
                    "<llsd><map>"
                    + PutEntry(Rows.First, Permission("Allow"))
                    + PutEntry(Rows.Second, Permission("Allow"))
                    + "</map></llsd>"),
                Cache(),
            ]));

        rows.Add(Row("put a body with no permission key writes nothing", "ExperiencePreferences",
            "253's `ContainsKey` is false, so the handler writes nothing at all: "
            + "the empty 200 and no service call. The map is still a map of one, "
            + "which is what tells this row apart from the two-keys row.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("PUT", body: Put(Rows.First, "<map></map>")), Cache()]));

        rows.Add(Row("put a malformed key is the handler's 500", "ExperiencePreferences",
            "249's static `UUID.Parse` throws on the text and "
            + "`SimpleStreamHandler.Handle`'s catch 98-101 answers the 500 with no "
            + "body — the registered handler's own answer and not the layer's.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("PUT", body: PutText("not-a-uuid", Permission("Allow")), expect500: true)]));

        rows.Add(Row("put a value that is not a map is the handler's 500", "ExperiencePreferences",
            "251 casts the value to `OSDMap` and a string is not one, so the cast "
            + "throws into the same catch.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("PUT",
                    body: $"<llsd><map><key>{Rows.First}</key><string>Allow</string></map></llsd>",
                    expect500: true),
            ]));

        rows.Add(Row("put a body that is not LLSD XML is the handler's 500", "ExperiencePreferences",
            "242 reads through `OSDParser.DeserializeLLSDXml`, the XML reader and "
            + "not the sniffing `Deserialize` the update handler uses, so a JSON "
            + "body throws here where it parses there.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("PUT", body: "{\"a\":1}", expect500: true)]))
        ;

        rows.Add(Row("put with an empty body is the handler's 500", "ExperiencePreferences",
            "Nothing to read: the parse throws and the catch answers the 500.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("PUT", body: string.Empty, expect500: true)]));

        rows.Add(Row("put a refused write still answers the shape the body asked for",
            "ExperiencePreferences",
            "The service's `false` at 370 skips the whole cache write, and "
            + "259-263 builds the answer from the body's `allowed` and not from "
            + "the cache: the allowed shape over a cache that did not move. A port "
            + "that read the answer back from the cache answers the cold shape "
            + "here.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("PUT", body: Put(Rows.Second, Permission("Allow")), updateResult: false),
                Cache(),
            ]));

        rows.Add(Row("put over a cold cache creates the entry", "ExperiencePreferences",
            "372-373: an accepted write for an agent the cache never saw creates "
            + "the entry with the one row, and the answer is the shape the body "
            + "asked for.",
            policy: Anyone,
            steps:
            [
                Cap("PUT", body: Put(Rows.First, Permission("Allow"))),
                Cache(),
            ]));

        rows.Add(Row("put then get reads the stored row", "ExperiencePreferences",
            "The history row: a PUT of `Block` followed by the GET the viewer "
            + "sends next answers the blocked shape, because the GET reads the "
            + "cache the PUT wrote (213-238 over 367-387).",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("PUT", body: Put(Rows.Second, Permission("Block"))),
                Cap("GET", query: Rows.Second.ToString()),
                Cache(),
            ]));

        // ---- ExperiencePreferences DELETE (190-211) ----

        rows.Add(Row("delete forgets a held row", "ExperiencePreferences",
            "`ForgetExperiencePermissions` 389-404: the cache read is the gate, so "
            + "a held row posts `None` — the connector's `forget` (105) — and "
            + "leaves the row only on that write's `true` (396-399). The answer is "
            + "the fixed document at 204 either way, both arrays `<undef />`.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true, [Rows.Second] = false },
            steps:
            [
                Cap("DELETE", query: Rows.First.ToString()),
                Cache(),
            ]));

        rows.Add(Row("delete an id the entry does not hold posts nothing", "ExperiencePreferences",
            "391-394: the entry does not hold the row, so nothing is posted and "
            + "`false` comes back — the same document at 204 over a cache that did "
            + "not move. A port that posted unconditionally records the call this "
            + "row does not have.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("DELETE", query: Rows.Second.ToString()), Cache()]));

        rows.Add(Row("delete over a cold cache posts nothing", "ExperiencePreferences",
            "The agent's entry does not exist at all, which is the same gate on "
            + "the outer `ContainsKey`.",
            policy: Anyone,
            steps: [Cap("DELETE", query: Rows.First.ToString()), Cache()]));

        rows.Add(Row("delete a query carrying the path writes nothing", "ExperiencePreferences",
            "194-196 splits the URL on the registered path: the path occurring "
            + "twice makes three parts, the `if` is false and the handler writes "
            + "nothing — the empty 200 at 209-210, and no service call.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("DELETE", query: "{registered_path}?" + Rows.First),
                Cache(),
            ]));

        rows.Add(Row("delete a malformed id is the handler's 500", "ExperiencePreferences",
            "200's static `UUID.Parse` throws on the text and the registered "
            + "handler's catch answers the 500 with no body.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps: [Cap("DELETE", query: "not-a-uuid", expect500: true)]));

        rows.Add(Row("delete a refused forget leaves the row", "ExperiencePreferences",
            "395-399: the service's `false` leaves the row in the cache, and the "
            + "answer is still the fixed document at 204 — the handler writes it "
            + "without looking at the return.",
            policy: Anyone,
            permissions: new() { [Rows.First] = true },
            steps:
            [
                Cap("DELETE", query: Rows.First.ToString(), updateResult: false),
                Cache(),
            ]));

        // ---- AgentExperiences (278-337) over CanAcquireExperience (342-351) ----

        rows.Add(Row("get lists the owned experiences", "AgentExperiences",
            "The Owned tab's answer: `GetAgentExperiences` 440-443 — the "
            + "experiences the agent owns — as an `<array>` of `<uuid>` in the "
            + "service's order, and the `purchase` key for a permitted agent "
            + "(330-331), whose presence is what enables the viewer's Acquire "
            + "button.",
            policy: Anyone,
            owned: [Rows.First, Rows.Second],
            steps: [Cap("GET"), OwnedStep()]));

        rows.Add(Row("get over no owned experiences answers undef", "AgentExperiences",
            "318-325: the empty list is `<undef />` and not an empty array, which "
            + "is the one shape difference between the two branches.",
            policy: Anyone,
            owned: [],
            steps: [Cap("GET")]));

        rows.Add(Row("post creates and the owned list carries the new id", "AgentExperiences",
            "The Acquire button's answer: 284-305 creates a fresh row — a random "
            + "`public_id`, the agent as owner, the empty name and "
            + "`ExperienceFlags.Grid` — writes it through `UpdateExperienceInfo` "
            + "514-522 and then answers the owned list, which a storing service "
            + "now carries the new id in. The created id is `UUID.Random()` per "
            + "run, so the record carries its shape and not its value, and two "
            + "creates in one row are not recorded: the token that stands for the "
            + "id is one per row, so a second create's id would record as the "
            + "first's. The guard the comment at 285-288 names — uniqueness is on "
            + "the key and not the name, so two acquirers never collide — is why "
            + "every create asks for a fresh one.",
            policy: Anyone,
            remember: true,
            owned: [Rows.First],
            steps: [Cap("POST"), Written(), OwnedStep()]));

        rows.Add(Row("post over a non-permitted agent creates nothing", "AgentExperiences",
            "306-312's defensive branch: the estate gate refuses, so nothing is "
            + "created, nothing is posted to the service and the answer carries no "
            + "`purchase` key — the viewer's button stays disabled — over the owned "
            + "list it has.",
            policy: Default,
            estateAllowed: false,
            owned: [Rows.First],
            steps: [Cap("POST"), Written(), OwnedStep()]));

        rows.Add(Row("get over a non-permitted agent carries no purchase", "AgentExperiences",
            "The same refusal on the GET: `CanAcquireExperience` runs for every "
            + "method (280) and its answer decides the key's presence (330-331), so "
            + "the owned list is the only content.",
            policy: Default,
            estateAllowed: false,
            owned: [Rows.First],
            steps: [Cap("GET")]));

        rows.Add(Row("adminsonly permits an administrator", "AgentExperiences",
            "346: the `AdminsOnly` policy asks `IsAdministrator` and not the estate "
            + "gate, so an agent the estate gate would refuse is permitted here and "
            + "the create runs.",
            policy: AdminsOnly,
            adminAllowed: true,
            estateAllowed: false,
            remember: true,
            owned: [],
            steps: [Cap("POST"), Written()]));

        rows.Add(Row("adminsonly refuses a non-administrator", "AgentExperiences",
            "The same policy with the administrator gate refusing: no create and no "
            + "`purchase` key, which is what tells the two policies apart from the "
            + "estate one.",
            policy: AdminsOnly,
            adminAllowed: false,
            owned: [],
            steps: [Cap("POST"), Written()]));

        rows.Add(Row("the default policy with no handler subscribed permits", "AgentExperiences",
            "`CanAcquireExperience`'s default arm (348-350) asks "
            + "`CanIssueEstateCommand`, and `Scene.Permissions` 867-879 answers "
            + "`true` when no handler is subscribed. A region that never wired the "
            + "event therefore permits every agent, which is the fact this row "
            + "records and the one a port's own default has to match.",
            policy: null,
            subscribe: false,
            remember: true,
            owned: [],
            steps: [Cap("POST"), Written()]));

        rows.Add(Row("post with a null service reply logs and continues", "AgentExperiences",
            "298-304: the service answered nothing, so the handler logs the failed "
            + "persist and carries on to the owned list, which does not carry the "
            + "new id because nothing was stored.",
            policy: Anyone,
            updateInfoAnswer: "null",
            owned: [Rows.First],
            steps: [Cap("POST"), Written(), OwnedStep()]));

        rows.Add(Row("get after a create reads the stored row", "AgentExperiences",
            "The viewer's snapshot-and-diff (273-277, 246-264): the POST creates, "
            + "the GET that follows lists the created id beside the one the row "
            + "started with, and the diff is what opens the profile.",
            policy: Anyone,
            remember: true,
            owned: [Rows.First],
            steps: [Cap("POST"), Cap("GET"), OwnedStep()]));

        // ---- UpdateExperience (1021-1133) ----

        rows.Add(Row("update as the owner writes every field", "UpdateExperience",
            "The owner's write: the name, description, group, slurl, marketplace, "
            + "logo and maturity are the body's (1075-1094), the `Disabled` bit is "
            + "cleared from `properties` while every other bit keeps what the "
            + "stored info held (1096-1103), and the reply is the one-map document "
            + "at 1112-1131. The `calls` column is the pin's two service reads — "
            + "1067's cache-first `GetExperienceInfo(public_id)` and 1072's "
            + "`IsExperienceAdmin` resolving the same id again through `fetch: true` "
            + "(582) — which Ferroan coalesces into one, deviation 4 in "
            + "docs/found/Q643.md.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, Rows.GroupA, "new name", "new description",
                    "/new/128/128/0", Encode(Extended(Rows.Logo, "the shop")), 42, 0)),
                Written(),
            ]));

        rows.Add(Row("update as an admin who is not the owner keeps the group", "UpdateExperience",
            "1079-1087's owner-only rule: the agent holds `ExperienceAdmin` on the "
            + "info's group — which `IsExperienceAdmin` 592-600 reads through the "
            + "presence's client — so the gate is open, but the group in the body is "
            + "not the owner's to change and the stored group stays.",
            presence: true,
            powers: new() { [Rows.GroupA] = Rows.Admin },
            infos: [Info(Rows.First, Rows.AgentB, group: Rows.GroupA)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, Rows.GroupB, "admin name", "admin description",
                    "/admin/128/128/0", Encode(Extended(Rows.Logo, "admin shop")), 13, 0)),
                Written(),
            ]));

        rows.Add(Row("update as a non-admin echoes the unchanged info", "UpdateExperience",
            "1069-1073's gate: an agent who is neither the owner nor a group admin "
            + "does not edit, the update block is skipped and the stored info is "
            + "echoed back as the rejection — no write call, and the reply's every "
            + "field is the stored one.",
            infos: [Info(Rows.First, Rows.AgentB, group: Rows.GroupA)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, Rows.GroupA, "stranger", "stranger",
                    "/stranger/128/128/0", Encode(Extended(Rows.Logo, "stranger shop")), 42, 64)),
                Written(),
            ]));

        rows.Add(Row("update an unresolved id is the 500", "UpdateExperience",
            "The service does not resolve the id, so 1067's info is null. The gate "
            + "at 1072 is false for an unresolved id (585-586), the block is skipped "
            + "and 1112 formats the null: the pin's null dereference, which "
            + "`BaseHttpServer.HandleRequest`'s catch 869-880 answers with the 500 "
            + "and no buffer.",
            infos: [],
            steps:
            [
                Cap("POST",
                    body: Update(Rows.First, Rows.GroupA, "nobody", "nobody",
                        "/nobody/128/128/0", Encode(Extended(Rows.Logo, "shop")), 42, 0),
                    expect500: true),
            ]));

        rows.Add(Row("the maturity clamp reads 42 adult", "UpdateExperience",
            "1056-1058 keeps 42 and 13 and reads every other value as 21. This row "
            + "is the 42 arm; the stored info starts at 13 so the reply's value is "
            + "the write's and not the stored one.",
            infos: [Info(Rows.First, Rows.AgentA, maturity: 13)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "shop")), 42, 0)),
                Written(),
            ]));

        rows.Add(Row("the maturity clamp reads 13 general", "UpdateExperience",
            "The 13 arm of the same clamp, over a stored info that says 42.",
            infos: [Info(Rows.First, Rows.AgentA, maturity: 42)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "shop")), 13, 0)),
                Written(),
            ]));

        rows.Add(Row("the maturity clamp reads every other value mature", "UpdateExperience",
            "The default arm, twice over: 0 and 43 both read as 21, so a port that "
            + "clamped only the high side or passed the value through answers a "
            + "different row.",
            infos: [Info(Rows.First, Rows.AgentA, maturity: 21)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "shop")), 0, 0)),
                Written(),
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "shop")), 43, 0)),
                Written(),
            ]));

        rows.Add(Row("the Disabled bit is set from the body's properties", "UpdateExperience",
            "1096-1099: the body's `properties` carries bit 6, so the stored info's "
            + "`Disabled` is set and every other bit it held stays — the stored 16 "
            + "(Grid) plus 64.",
            infos: [Info(Rows.First, Rows.AgentA, properties: 16)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "shop")), 13, 64)),
                Written(),
            ]));

        rows.Add(Row("the Disabled bit is cleared and every other bit kept", "UpdateExperience",
            "1100-1103: the body's `properties` does not carry bit 6, so the stored "
            + "`Disabled` is cleared and the stored Grid bit stays — the stored 80 "
            + "becomes 16. A port that replaced `properties` wholesale answers the "
            + "body's 16 without the stored bits and one that only ever sets answers "
            + "80 here.",
            infos: [Info(Rows.First, Rows.AgentA, properties: 80)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "shop")), 13, 16)),
                Written(),
            ]));

        rows.Add(Row("slurl last keeps the stored slurl", "UpdateExperience",
            "1089-1090: the viewer sends the literal `last` to mean \"leave it\", so "
            + "the stored slurl survives the write while every other field is the "
            + "body's.",
            infos: [Info(Rows.First, Rows.AgentA, slurl: "/old/128/128/0")],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "last", Encode(Extended(Rows.Logo, "shop")), 13, 0)),
                Written(),
            ]));

        rows.Add(Row("the extended metadata is the document the reply encodes", "UpdateExperience",
            "1060-1065 decodes the body's `extended_metadata` and parses it, so the "
            + "document the server's own reply wrote at 1129 — HTML-encoded so it "
            + "can sit inside an element — comes back read for its `logo` and "
            + "`marketplace`. Here the body carries it once-encoded, which is what "
            + "the XML parser leaves as raw LLSD and the decode passes through.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0", Encode(Extended(Rows.Logo, "the shop")), 13, 0)),
                Written(),
            ]));

        rows.Add(Row("the extended metadata is decoded before it is parsed", "UpdateExperience",
            "The row that tells the decode apart from no decode: the body carries "
            + "the document encoded twice over, so what the XML parser leaves is "
            + "still entity text and only 1060's `HtmlDecode` turns it back into "
            + "LLSD. A port that parsed the raw text answers the 500 here.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "name", "description",
                    "/slurl/128/128/0",
                    Encode(Encode(Extended(Rows.Logo, "the shop"))), 13, 0)),
                Written(),
            ]));

        rows.Add(Row("an extended metadata that is not LLSD is the 500", "UpdateExperience",
            "1062's parse of the decoded text throws on text that is not a "
            + "document, and the throw reaches the layer's catch.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST",
                    body: Update(Rows.First, UUID.Zero, "name", "description",
                        "/slurl/128/128/0", "not a document", 13, 0),
                    expect500: true),
            ]));

        rows.Add(Row("a body with no extended_metadata key is the 500", "UpdateExperience",
            "1052's indexer answers a key the map does not hold with the base "
            + "`OSD`, whose `AsString()` is the empty text (this document's "
            + "`coercions`), and 1062 parses that: the row records what the pin "
            + "answers for a viewer that sends no metadata at all.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST", body: UpdateWithout(Rows.First, "extended_metadata"), expect500: true),
            ]));

        rows.Add(Row("the write's answer replaces the info", "UpdateExperience",
            "1105-1109: the info the reply formats is the service's answer when it "
            + "is not null, so a service that normalised the row on write answers "
            + "its own fields and not the ones the body carried.",
            updateInfoAnswer: "other",
            updateInfoOther: Info(Rows.First, Rows.AgentA, name: "from the service",
                description: "from the service", slurl: "/service/128/128/0",
                marketplace: "service shop", logo: Rows.Logo, maturity: 13, properties: 16),
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST", body: Update(Rows.First, UUID.Zero, "from the body", "from the body",
                    "/body/128/128/0", Encode(Extended(Rows.Logo, "body shop")), 42, 0)),
                Written(),
            ]));

        rows.Add(Row("a body that is not a map is the 500", "UpdateExperience",
            "1046 casts the parsed document to `OSDMap` and an array is not one, so "
            + "the cast throws into the layer's catch.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps: [Cap("POST", body: "<llsd><array><integer>1</integer></array></llsd>",
                expect500: true)]));

        rows.Add(Row("a JSON body is the pin's LitJson fallback", "UpdateExperience",
            "1045 reads through `OSDParser.Deserialize`, which sniffs the format and "
            + "falls back to LitJson for a JSON body — so unlike the PUT at 242 this "
            + "handler parses JSON, and Q616 recorded the same sniff against "
            + "Ferroan's JSON refusal (docs/found/Q616.md). The row records what the "
            + "pin answers so the deviation is measured and not asserted.",
            infos: [Info(Rows.First, Rows.AgentA)],
            steps:
            [
                Cap("POST",
                    body: "{\"public_id\":\"" + Rows.First + "\",\"group_id\":\"" + UUID.Zero
                        + "\",\"name\":\"json name\",\"description\":\"json description\","
                        + "\"slurl\":\"/json/128/128/0\",\"extended_metadata\":\""
                        + Encode(Extended(Rows.Logo, "json shop"))
                        + "\",\"maturity\":13,\"properties\":0}",
                    bodyNote: "a JSON body, which 1045's sniff hands to LitJson"),
            ]));

        rows.Add(Row("a wrong-typed maturity reads as the clamped value", "UpdateExperience",
            "1053's `AsInteger()` on a string that is not a number answers 0 (Q616's "
            + "`coerce int String:abc -> 0`), and 0 is not 42 or 13, so the clamp "
            + "reads it as 21 rather than the request failing.",
            infos: [Info(Rows.First, Rows.AgentA, maturity: 13)],
            steps:
            [
                Cap("POST", body: UpdateText(Rows.First,
                    "<key>maturity</key><string>adult</string>")),
                Written(),
            ]));

        // ---- GetMetadata (950-1019) ----

        rows.Add(Row("get metadata answers the item's experience", "GetMetadata",
            "996-1010: the part the body names, the item the part's inventory holds "
            + "and the item's `ExperienceID` not being the zero UUID give the "
            + "one-key map. The part's UUID and the item's are `UUID.Random()` per "
            + "run, so the body carries them as the `{object_id}` and `{item_id}` "
            + "tokens and the replay substitutes its own — the answer is what the "
            + "row records.",
            hasPart: true,
            partExperience: Rows.First,
            steps:
            [
                Cap("POST", body: Metadata("{object_id}", "{item_id}"),
                    bodyNote: "the two ids as the run placed them"),
            ]));

        rows.Add(Row("get metadata answers the empty map for an item with no experience",
            "GetMetadata",
            "1005-1010: an item whose `ExperienceID` is the zero UUID answers the "
            + "empty `<llsd><map>` and not the undef — the two absent cases and the "
            + "empty-item case are three different documents.",
            hasPart: true,
            partExperience: UUID.Zero,
            steps: [Cap("POST", body: Metadata("{object_id}", "{item_id}"))]));

        rows.Add(Row("get metadata answers undef for an unknown object", "GetMetadata",
            "996-998: the scene holds no part under the id the body names, so the "
            + "handler answers the undef at 1017 without reading any inventory.",
            hasPart: true,
            partExperience: Rows.First,
            steps:
            [
                Cap("POST", body: Metadata("11111111-1111-4111-8111-111111111111", "{item_id}")),
            ]));

        rows.Add(Row("get metadata answers undef for an unknown item", "GetMetadata",
            "1000-1002: the part resolves and the item under it does not, which is "
            + "the same document as the absent part.",
            hasPart: true,
            partExperience: Rows.First,
            steps:
            [
                Cap("POST", body: Metadata("{object_id}", "22222222-2222-4222-8222-222222222222")),
            ]));

        rows.Add(Row("get metadata with a missing object-id key is the undef", "GetMetadata",
            "984-988 reads the id through `TryGetValue`, so a body with no "
            + "`object-id` leaves the zero UUID and the lookup finds nothing: the "
            + "undef, and no throw.",
            hasPart: true,
            partExperience: Rows.First,
            steps:
            [
                Cap("POST", body:
                    "<llsd><map><key>item-id</key><uuid>{item_id}</uuid></map></llsd>"),
            ]));

        rows.Add(Row("get metadata with a string object-id parses it", "GetMetadata",
            "986's `AsUUID()` on a string holding the id parses it (this document's "
            + "`coercions`), so a viewer that sent the id as text reaches the same "
            + "part as one that sent it as a uuid.",
            hasPart: true,
            partExperience: Rows.First,
            steps:
            [
                Cap("POST", body:
                    "<llsd><map><key>object-id</key><string>{object_id}</string>"
                    + "<key>item-id</key><uuid>{item_id}</uuid></map></llsd>"),
            ]));

        rows.Add(Row("get metadata with a wrong-typed object-id is the undef", "GetMetadata",
            "986's `AsUUID()` on an integer answers the zero UUID, which the scene "
            + "holds no part under: the undef rather than a throw.",
            hasPart: true,
            partExperience: Rows.First,
            steps:
            [
                Cap("POST", body:
                    "<llsd><map><key>object-id</key><integer>1</integer>"
                    + "<key>item-id</key><uuid>{item_id}</uuid></map></llsd>"),
            ]));

        rows.Add(Row("get metadata a JSON body is the 500", "GetMetadata",
            "978 reads through `OSDParser.DeserializeLLSDXml`, the XML reader and "
            + "not the sniffing `Deserialize` the update handler uses, so a JSON "
            + "body throws here where it parses there — the two handlers' body reads "
            + "differ and this row is the difference.",
            hasPart: true,
            partExperience: Rows.First,
            steps: [Cap("POST", body: "{\"object-id\":\"11111111-1111-4111-8111-111111111111\"}",
                expect500: true)]));

        rows.Add(Row("get metadata a non-map body is the 500", "GetMetadata",
            "978 casts the parsed document to `OSDMap` and an array is not one, so "
            + "the cast throws into the layer's catch.",
            hasPart: true,
            partExperience: Rows.First,
            steps: [Cap("POST", body: "<llsd><array><integer>1</integer></array></llsd>",
                expect500: true)]));

        return rows;
    }

    // ---- the row builders ----

    private static WriteRow Row(string label, string cap, string note,
        string policy = Anyone, bool remember = false, bool subscribe = true,
        bool estateAllowed = true, bool adminAllowed = true, bool presence = false,
        Dictionary<UUID, bool> permissions = null,
        Dictionary<UUID, ulong> powers = null,
        ExperienceInfo[] infos = null, UUID[] owned = null,
        string updateInfoAnswer = "echo", ExperienceInfo updateInfoOther = null,
        bool hasPart = false, UUID? partExperience = null,
        WriteStep[] steps = null) => new()
    {
        Label = label,
        Cap = cap,
        Note = note,
        Policy = policy,
        RememberCreated = remember,
        SubscribePermissions = subscribe,
        EstateAllowed = estateAllowed,
        AdminAllowed = adminAllowed,
        Presence = presence,
        // A row that declares permissions fills the cache with them, which is
        // what `OnNewClient` 113-116 stores; a row that declares none is cold,
        // and the two are the difference the DELETE and PUT rows turn on.
        Permissions = permissions,
        FillCache = permissions is not null,
        Powers = powers ?? [],
        Infos = infos ?? [],
        Owned = owned ?? [],
        UpdateInfoAnswer = updateInfoAnswer,
        UpdateInfoOther = updateInfoOther,
        HasPart = hasPart,
        PartExperience = partExperience ?? UUID.Zero,
        Steps = [.. steps ?? []],
    };

    private static WriteStep Cap(string method, string query = "", string body = "",
        bool updateResult = true, string bodyNote = "", bool expect500 = false) => new()
    {
        Kind = "cap",
        Method = method,
        Query = query,
        Body = body,
        BodyNote = bodyNote,
        UpdateResult = updateResult,
        Expect500 = expect500,
    };

    private static WriteStep Cache() => new() { Kind = "cache" };

    private static WriteStep OwnedStep() => new() { Kind = "owned" };

    private static WriteStep Written() => new() { Kind = "written" };

    /// <summary>The `permission` element a PUT body carries.</summary>
    private static string Permission(string text) =>
        $"<map><key>permission</key><string>{text}</string></map>";

    /// <summary>One entry of a PUT body's map.</summary>
    private static string PutEntry(UUID experience, string value) =>
        $"<key>{experience}</key>{value}";

    /// <summary>A PUT body over one id and its value element.</summary>
    private static string Put(UUID experience, string value) =>
        $"<llsd><map>{PutEntry(experience, value)}</map></llsd>";

    /// <summary>A PUT body whose key text the row writes itself, so it can be malformed.</summary>
    private static string PutText(string key, string value) =>
        $"<llsd><map><key>{key}</key>{value}</map></llsd>";

    /// <summary>
    /// A `GetMetadata` body over the two ids, each carried as the element the row
    /// names: a bare id is wrapped as a `<uuid>` and an explicit element — the
    /// string and the integer the two coercion rows send — is passed through.
    /// </summary>
    private static string Metadata(string objectElement, string itemElement) =>
        $"<llsd><map><key>object-id</key>{Element(objectElement)}"
        + $"<key>item-id</key>{Element(itemElement)}</map></llsd>";

    private static string Element(string text) =>
        text.StartsWith('<') ? text : $"<uuid>{text}</uuid>";

    /// <summary>
    /// An `UpdateExperience` body: the eight keys 1047-1054 reads, the metadata
    /// carried as the text the XML parser will leave.
    /// </summary>
    private static string Update(UUID publicId, UUID groupId, string name, string description,
        string slurl, string metadata, int maturity, int properties) =>
        "<llsd><map>"
        + $"<key>public_id</key><uuid>{publicId}</uuid>"
        + $"<key>group_id</key><uuid>{groupId}</uuid>"
        + $"<key>name</key><string>{name}</string>"
        + $"<key>description</key><string>{description}</string>"
        + $"<key>slurl</key><string>{slurl}</string>"
        + $"<key>extended_metadata</key><string>{metadata}</string>"
        + $"<key>maturity</key><integer>{maturity}</integer>"
        + $"<key>properties</key><integer>{properties}</integer>"
        + "</map></llsd>";

    /// <summary>
    /// The same body with one key's element replaced by the row's own text, for
    /// the two rows that send a key the handler reads through a coercion this
    /// document measures.
    /// </summary>
    private static string UpdateWithout(UUID publicId, string omittedKey)
    {
        string body = Update(publicId, UUID.Zero, "name", "description", "/slurl/128/128/0",
            Encode(Extended(Rows.Logo, "shop")), 13, 0);
        string key = $"<key>{omittedKey}</key><string>{Encode(Extended(Rows.Logo, "shop"))}</string>";
        if (!body.Contains(key, StringComparison.Ordinal))
        {
            throw new InvalidOperationException("the body does not carry " + omittedKey);
        }
        return body.Replace(key, string.Empty, StringComparison.Ordinal);
    }

    /// <summary>
    /// The same body with one element replaced, for a row that sends a value the
    /// coercions measure rather than the one the builder writes.
    /// </summary>
    private static string UpdateText(UUID publicId, string replacement)
    {
        string body = Update(publicId, UUID.Zero, "name", "description", "/slurl/128/128/0",
            Encode(Extended(Rows.Logo, "shop")), 13, 0);
        const string key = "<key>maturity</key><integer>13</integer>";
        if (!body.Contains(key, StringComparison.Ordinal))
        {
            throw new InvalidOperationException("the body does not carry the maturity key");
        }
        return body.Replace(key, replacement, StringComparison.Ordinal);
    }

    /// <summary>
    /// The extended-metadata document the pin's own reply writes (1129) and the
    /// handler decodes (1060).
    /// </summary>
    private static string Extended(UUID logo, string marketplace) =>
        $"<llsd><map><key>logo</key><uuid>{logo}</uuid>"
        + $"<key>marketplace</key><string>{marketplace}</string></map></llsd>";

    /// <summary>The HTML encoding 1129 writes and 1060 undoes.</summary>
    private static string Encode(string document) => HttpUtility.HtmlEncode(document);

    /// <summary>One stored experience row, as the service holds it.</summary>
    private static ExperienceInfo Info(UUID id, UUID owner, UUID? group = null,
        string name = "old name", string description = "old description",
        UUID? logo = null, string marketplace = "old shop",
        string slurl = "/old/128/128/0", int maturity = 13, int properties = 16) => new()
    {
        public_id = id,
        owner_id = owner,
        group_id = group ?? UUID.Zero,
        name = name,
        description = description,
        logo = logo ?? UUID.Zero,
        marketplace = marketplace,
        slurl = slurl,
        maturity = maturity,
        properties = properties,
    };
}

/// <summary>
/// Runs the write rows: one module per row over the cap's own wiring, one served
/// loopback for the whole run and the connector beside them. Every answer
/// recorded here is the pin's own — the module's, the registered handler's, the
/// POST handler's or the served post handler's — over the stub service holding
/// the row's data.
/// </summary>
static class WriteRunner
{
    static readonly FieldInfo PermissionsField =
        typeof(ExperienceModule).GetField("m_ExperiencePermissions",
            BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("ExperienceModule has no m_ExperiencePermissions");

    /// <summary>Everything one row's steps run against.</summary>
    sealed class Context
    {
        public WriteRow Row;
        public StubService Service;
        public Served Served;
        public ExperienceServicesConnector Connector;
        public PostServer Posts;
        public ExperienceModule Module;
        public FixtureScene Scene;
        public ISimpleStreamHandler Simple;
        public string CapPath;
        public bool Registered;
        public UUID ObjectId;
        public UUID ItemId;
        public int Index;

        /// <summary>
        /// Every call the row's module made on the service, in order, across all
        /// of the row's steps. The wire halves are derived from this list and not
        /// declared by the rows: a row that declares its own wire can name a call
        /// its cap never made, and one that forgets a call the replay needs is
        /// silent, where this list is what the pin actually asked for.
        /// </summary>
        public List<string> Calls = [];
    }

    public static JsonArray Run(StubService service, Served served,
        ExperienceServicesConnector connector)
    {
        var cases = new JsonArray();
        using var posts = new PostServer();
        int index = 0;
        foreach (WriteRow row in WriteRows.All())
        {
            cases.Add(RunOne(row, service, served, connector, posts, index++));
        }
        return cases;
    }

    static JsonObject RunOne(WriteRow row, StubService service, Served served,
        ExperienceServicesConnector connector, PostServer posts, int index)
    {
        service.Permissions = row.Permissions ?? [];
        service.Owned = row.Owned;
        service.Infos = row.Infos;
        service.UpdateResult = true;
        service.FetchThrows = false;
        service.UpdateInfoAnswer = row.UpdateInfoAnswer;
        service.UpdateInfoOther = row.UpdateInfoOther;
        service.RememberCreated = row.RememberCreated;
        service.LastWritten = null;
        service.TakeCalls();

        FixtureScene scene = Harness.NewScene(new Case());
        ExperienceModule module = Harness.NewModule(scene, service, enabled: true, row.Policy);

        // `CanAcquireExperience` 342-351's two questions. `Scene.Permissions`
        // 867-879 and 911-923 answer true with no handler subscribed, so a row
        // that unsubscribes records the default a region that never wired the
        // events runs and one that subscribes records the gate's own answer.
        if (row.SubscribePermissions)
        {
            scene.Permissions.OnIssueEstateCommand += (user, ownerCommand) => row.EstateAllowed;
            scene.Permissions.OnIsAdministrator += user => row.AdminAllowed;
        }
        if (row.Presence)
        {
            Harness.AddPresence(scene, row.Agent, row.Powers);
        }
        if (row.FillCache)
        {
            Harness.NewClient(scene, row.Agent, row.Powers);
        }

        UUID objectId = UUID.Zero;
        UUID itemId = UUID.Zero;
        if (row.HasPart)
        {
            itemId = UUID.Random();
            (SceneObjectPart part, _) = Harness.AddPart(scene, row.Agent, itemId, row.PartExperience);
            objectId = part.UUID;
        }

        var context = new Context
        {
            Row = row,
            Service = service,
            Served = served,
            Connector = connector,
            Posts = posts,
            Module = module,
            Scene = scene,
            ObjectId = objectId,
            ItemId = itemId,
            Index = index,
        };

        bool registered = row.Cap is "AgentExperiences" or "ExperiencePreferences";
        string capPath = null;
        if (registered)
        {
            // The pin's own registration: `RegisterCaps` 141-145 and 161-165
            // register the name with `RegisterSimpleHandler` at a
            // `UUID.Random()` path, the scene's caps event hands the module the
            // `Caps`, and the listener's handler table hands the run back the
            // `SimpleStreamHandler` a real request would reach.
            var server = new OracleServer();
            var caps = new OpenSim.Framework.Capabilities.Caps(
                server, "127.0.0.1", 9000, "/CAPS/oracle/", row.Agent, "Oracle");
            scene.EventManager.TriggerOnRegisterCaps(row.Agent, caps);
            System.Collections.IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
            capPath = paths.Contains(row.Cap) ? (string)paths[row.Cap] : null;
            context.Simple = capPath is null ? null : server.Find(capPath);
            if (context.Simple is null)
            {
                throw new InvalidOperationException($"the listener holds no {row.Cap} handler");
            }
        }
        context.CapPath = capPath;
        context.Registered = registered;

        // The fill's wire half is recorded here and not beside the rest at the
        // end of the row: `OnNewClient` 113-116 stores the service's dictionary
        // by reference, and a step's write mutates it — `SetExperiencePermissions`
        // 375 assigns into it and `ForgetExperiencePermissions` 398 removes from
        // it — so a fetch posted after the steps answers what the steps left and
        // not what the row declared.
        var wires = new List<JsonObject>();
        if (row.FillCache)
        {
            UUID agent = row.Agent;
            wires.Add(RecordWire(context, c => c.FetchExperiencePermissions(agent), []));
        }

        var steps = new JsonArray();
        var created = new List<UUID>();
        int stepIndex = 0;
        foreach (WriteStep step in row.Steps)
        {
            steps.Add(RunStep(context, step, stepIndex++, created));
        }

        foreach (JsonObject wire in WireHalves(context, created))
        {
            wires.Add(wire);
        }
        var wireArray = new JsonArray([.. wires]);

        var obj = new JsonObject
        {
            ["label"] = row.Label,
            ["note"] = row.Note,
            ["cap"] = row.Cap,
            ["agent"] = row.Agent.ToString(),
            ["policy"] = row.Policy,
            ["permissions_subscribed"] = row.SubscribePermissions,
            ["estate_allowed"] = row.EstateAllowed,
            ["admin_allowed"] = row.AdminAllowed,
            ["presence"] = row.Presence,
            ["cache_filled"] = row.FillCache,
            // The scene's holdings for `GetMetadataPostHandler` 996-1002's two
            // reads: whether the row placed a part at all, and the experience id
            // the placed task inventory item carries. The replay's stand-in is
            // built from these two and not from the recorded answer, so it
            // answers the placed pair and `Missing` for every other one — which
            // is what makes the nine rows show the handler asked for the ids the
            // request named and not only that it formatted what it was given.
            ["has_part"] = row.HasPart,
            ["part_experience"] = row.PartExperience.ToString(),
            // The group powers the row's presence answers, which is what
            // `IsExperienceAdmin` 592-600 reads through the presence's client
            // and what the replay's groups service serves.
            ["powers"] = new JsonObject(
                [.. row.Powers.Select(pair =>
                    new KeyValuePair<string, JsonNode>(
                        pair.Key.ToString(), pair.Value))]),
            // The created id is `UUID.Random()` per run (293) and lands in the
            // step's calls, its owned list and its answer, so the record carries
            // it as the `{created_public_id}` token — the way the preferences
            // document carries the registered path — and beside it the facts a
            // replay can check: how many were created, and the version nibble
            // each id carries at the position a dashed uuid puts it, which is
            // what says whether a Rust `new_v4()` is the same shape.
            ["created_count"] = created.Count,
            ["created_id_versions"] = new JsonArray(
                [.. created.Select(id => (JsonNode)id.ToString()[14].ToString())]),
            ["step_count"] = steps.Count,
            ["steps"] = steps,
            // The service calls this row's cap made, each with the form the
            // pinned connector posts and the bytes the pinned served post handler
            // answers for it, so the replay is served the pin's bytes and posts
            // the pin's form. De-duplicated by form: `UpdateExperiencePostHandler`
            // 1067 and 1072 resolve the same id twice — once through the cache
            // default and once through `fetch: true` (582) — and the two posts
            // are one form, which is also the one read Ferroan makes (deviation
            // 4 in docs/found/Q643.md).
            ["wire"] = wireArray,
        };
        if (registered)
        {
            obj["path_is_caps_uuid"] = capPath.StartsWith("/caps/")
                && UUID.TryParse(capPath["/caps/".Length..], out _);
        }
        return obj;
    }

    static JsonObject RunStep(Context ctx, WriteStep step, int stepIndex, List<UUID> created)
    {
        JsonObject obj = new() { ["kind"] = step.Kind };
        switch (step.Kind)
        {
            case "cap":
                RunCap(ctx, step, stepIndex, obj, created);
                break;
            case "cache":
                AddCache(obj, ctx.Module, ctx.Row.Agent);
                break;
            case "owned":
                obj["owned"] = Owned(ctx);
                break;
            case "written":
                obj["written"] = Written(ctx.Service.LastWritten);
                break;
            default:
                throw new InvalidOperationException("unknown step kind " + step.Kind);
        }
        Normalise(obj, created);
        return obj;
    }

    /// <summary>
    /// Replaces every id the row's creates produced with the
    /// `{created_public_id}` token, in every string the step recorded, and then
    /// re-measures the two fields that describe the body.
    ///
    /// The token is what makes the document reproducible: `UUID.Random()` 293
    /// builds a fresh id per run, and it lands in the step's `calls`, its owned
    /// list and its answer, so a fixture that carried the value could never be
    /// verified byte for byte against another run. The preferences document
    /// carries the registered path — also `UUID.Random()` — the same way, as its
    /// `{registered_path}` token. What is lost is the value and nothing else:
    /// the row records `created_count` and `created_id_versions` beside it, the
    /// replay normalises its own answer the same way before it compares, and it
    /// asserts those two facts against the ids its own client posted.
    /// </summary>
    static void Normalise(JsonObject obj, List<UUID> created)
    {
        if (created.Count == 0)
        {
            return;
        }
        Tokenise(obj, created);
        if (obj["body"] is JsonValue value && value.TryGetValue<string>(out string text))
        {
            obj["body_length"] = Encoding.UTF8.GetByteCount(text);
            obj["body_sha256"] = Convert
                .ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
                .ToLowerInvariant();
        }
    }

    /// <summary>
    /// Walks the tree in place, replacing every string that carries one of the
    /// row's created ids with the token. Every container is walked: the id lands
    /// in the step's `calls` and `body` as text inside a string, in `owned` as an
    /// array element and in `written` as a nested property, and a walk that only
    /// reached the top level left the last two carrying a value no other run
    /// produces.
    /// </summary>
    static void Tokenise(JsonNode node, List<UUID> created)
    {
        switch (node)
        {
            case JsonObject obj:
                foreach ((string key, JsonNode value) in obj)
                {
                    if (value is JsonValue leaf && leaf.TryGetValue<string>(out string text))
                    {
                        string token = Token(text, created);
                        if (token != text)
                        {
                            obj[key] = token;
                        }
                    }
                    else
                    {
                        Tokenise(value, created);
                    }
                }
                break;
            case JsonArray array:
                for (int i = 0; i < array.Count; i++)
                {
                    if (array[i] is JsonValue leaf && leaf.TryGetValue<string>(out string text))
                    {
                        string token = Token(text, created);
                        if (token != text)
                        {
                            array[i] = token;
                        }
                    }
                    else
                    {
                        Tokenise(array[i], created);
                    }
                }
                break;
        }
    }

    static string Token(string text, List<UUID> created)
    {
        foreach (UUID id in created)
        {
            text = text.Replace(id.ToString(), "{created_public_id}", StringComparison.Ordinal);
        }
        return text;
    }

    static void RunCap(Context ctx, WriteStep step, int stepIndex, JsonObject obj,
        List<UUID> created)
    {
        ctx.Service.UpdateResult = step.UpdateResult;
        ctx.Service.TakeCalls();
        string query = Substitute(step.Query, ctx);
        string body = Substitute(step.Body, ctx);
        byte[] bodyBytes = Encoding.UTF8.GetBytes(body);

        obj["method"] = step.Method;
        obj["query"] = step.Query;
        obj["request_body"] = step.Body;
        if (step.BodyNote.Length != 0)
        {
            obj["body_note"] = step.BodyNote;
        }

        if (ctx.Registered)
        {
            // The registered `SimpleStreamHandler`, whose own catch 91-101
            // answers the 500: the catching code is inside the run.
            var request = new Request(step.Method, ctx.CapPath, query, bodyBytes);
            var response = new Response();
            ctx.Simple.Handle(request, response);
            obj["via"] = "registered";
            obj["status"] = response.StatusCode;
            obj["status_set_by_handler"] = response.StatusSet;
            obj["content_type"] = response.ContentType
                ?? (string)Harness.DefaultContentTypeField.GetValue(null);
            obj["content_type_set_by_handler"] = response.ContentTypeSet;
            // A null body is one the handler never wrote — the 405 default and
            // the catch's 500 — and an empty one is the handler's own empty
            // write. The wire carries both as no bytes; the record keeps the
            // difference, as the preferences document does.
            obj["body"] = response.RawBuffer == null
                ? null
                : Encoding.UTF8.GetString(response.RawBuffer);
            obj["body_length"] = response.RawBuffer?.Length ?? 0;
            obj["body_sha256"] = response.RawBuffer is null
                ? null
                : Convert.ToHexString(SHA256.HashData(response.RawBuffer)).ToLowerInvariant();
        }
        else
        {
            // The POST handler over a real loopback server, posted to over HTTP:
            // `BaseStreamHandler.Handle` 54-76 catches nothing, so the 500 of a
            // throw is `BaseHttpServer`'s own and not the handler's.
            string path = $"/caps/write/{ctx.Index}/{stepIndex}";
            BaseStreamHandler handler = ctx.Row.Cap == "UpdateExperience"
                ? new UpdateExperiencePostHandler(path, ctx.Row.Agent, ctx.Module)
                : new GetMetadataPostHandler(path, ctx.Row.Agent, ctx.Module, ctx.Scene);
            ctx.Posts.Add(handler);
            JsonObject http = ctx.Posts.Post(path, bodyBytes);
            obj["via"] = "served";
            obj["status"] = http["status"] is null ? null : (int?)http["status"].GetValue<int>();
            obj["content_type"] = http["content_type"]?.GetValue<string>();
            obj["body"] = http["body"]?.GetValue<string>();
            obj["body_length"] = http["body_length"]?.GetValue<int>() ?? 0;
            obj["body_sha256"] = http["body_sha256"]?.GetValue<string>();
        }

        if (step.Method == "POST" && ctx.Row.Cap == "AgentExperiences"
                && ctx.Service.LastWritten is not null)
        {
            created.Add(ctx.Service.LastWritten.public_id);
        }

        int status = obj["status"].GetValue<int>();
        if ((status == 500) != step.Expect500)
        {
            throw new InvalidOperationException(
                $"{ctx.Row.Label} ({step.Method}): the pin answered {status} and the row "
                + $"declared {(step.Expect500 ? "500" : "an answer")}");
        }

        List<string> calls = ctx.Service.TakeCalls();
        ctx.Calls.AddRange(calls);
        obj["calls"] = string.Join(";", calls);
        AddCache(obj, ctx.Module, ctx.Row.Agent);
        obj["owned"] = Owned(ctx);
        if (ctx.Service.LastWritten is not null)
        {
            obj["written"] = Written(ctx.Service.LastWritten);
        }
    }

    static JsonArray Owned(Context ctx) =>
        [.. ctx.Service.Owned.Select(id => (JsonNode)id.ToString())];

    static string Substitute(string text, Context ctx) => text
        .Replace("{registered_path}", ctx.CapPath ?? string.Empty, StringComparison.Ordinal)
        .Replace("{object_id}", ctx.ObjectId.ToString(), StringComparison.Ordinal)
        .Replace("{item_id}", ctx.ItemId.ToString(), StringComparison.Ordinal);

    /// <summary>One stored info's fields, as the row records what was written.</summary>
    static JsonObject Written(ExperienceInfo info) => info is null
        ? null
        : new JsonObject
        {
            ["public_id"] = info.public_id.ToString(),
            ["owner_id"] = info.owner_id.ToString(),
            ["group_id"] = info.group_id.ToString(),
            ["name"] = info.name,
            ["description"] = info.description,
            ["logo"] = info.logo.ToString(),
            ["marketplace"] = info.marketplace,
            ["slurl"] = info.slurl,
            ["maturity"] = info.maturity,
            ["properties"] = info.properties,
        };

    /// <summary>
    /// The wire halves of one row, derived from the calls its module made.
    ///
    /// Each call becomes the pinned connector posting the same call to the
    /// pinned served post handler, so the form is the connector's own output and
    /// the reply is the served handler's own for the row's data — the two halves
    /// the Rust side is served and posts. A call the capture does not know throws
    /// rather than answering something invented: the write caps reach five of the
    /// service's members and a row that reached a sixth is a row this capture
    /// does not describe.
    ///
    /// De-duplicated by the call's text, which is what makes the
    /// `UpdateExperiencePostHandler` pair of reads at 1067 and 1072 one entry:
    /// both resolve the same id through the same connector call, the two posts
    /// are one form, and that form is also the one read Ferroan makes where the
    /// pin makes two (deviation 4 in docs/found/Q643.md). The `calls` column
    /// beside it still shows the pair, so the difference stays visible.
    ///
    /// The created id is `UUID.Random()` per run (293) and lands in the
    /// `updateexperienceinfo` form and in the owned list the
    /// `getagentexperiences` reply carries, so both are tokenised the way the
    /// step's own strings are: the replay matches the form on the token and
    /// serves the reply with the id it posted in the token's place, which is what
    /// a service that stored the create does.
    /// </summary>
    static IEnumerable<JsonObject> WireHalves(Context ctx, List<UUID> created)
    {
        var seen = new HashSet<string>();
        // The recording replays the row's calls through the served handler, and
        // the served handler calls the same stub service the cap did. The stub's
        // append is therefore off for it: the cap step already stored the create,
        // and a second append would list the created id twice in the owned list
        // this row's `getagentexperiences` reply carries.
        bool remember = ctx.Service.RememberCreated;
        ctx.Service.RememberCreated = false;
        try
        {
            foreach (JsonObject wire in Record(ctx, created, seen))
            {
                yield return wire;
            }
        }
        finally
        {
            ctx.Service.RememberCreated = remember;
        }
    }

    static IEnumerable<JsonObject> Record(Context ctx, List<UUID> created, HashSet<string> seen)
    {
        foreach (string call in ctx.Calls)
        {
            string[] parts = call.Split(' ');
            Action<ExperienceServicesConnector> post;
            string key = call;
            switch (parts[0])
            {
                case "updatepermission" when parts.Length == 4:
                {
                    UUID agent = UUID.Parse(parts[1]);
                    UUID experience = UUID.Parse(parts[2]);
                    ExperiencePermission permission = Enum.Parse<ExperiencePermission>(parts[3]);
                    post = c => c.UpdateExperiencePermissions(agent, experience, permission);
                    break;
                }
                case "getexperienceinfos":
                {
                    UUID[] ids = parts.Length > 1 && parts[1].Length > 0
                        ? [.. parts[1].Split(',').Select(UUID.Parse)]
                        : [];
                    post = c => c.GetExperienceInfos(ids);
                    break;
                }
                case "getagentexperiences" when parts.Length == 2:
                {
                    UUID agent = UUID.Parse(parts[1]);
                    post = c => c.GetAgentExperiences(agent);
                    break;
                }
                case "updateexperienceinfo":
                {
                    ExperienceInfo info = ctx.Service.LastWritten;
                    post = c => c.UpdateExperienceInfo(info);
                    break;
                }
                default:
                    throw new InvalidOperationException(
                        $"the row's cap made a service call this capture does not know: {call}");
            }
            if (!seen.Add(key))
            {
                continue;
            }
            yield return RecordWire(ctx, post, created);
        }
    }

    static JsonObject RecordWire(Context ctx, Action<ExperienceServicesConnector> post,
        List<UUID> created)
    {
        ctx.Served.TakePosts();
        bool threw = false;
        string threwType = string.Empty;
        try
        {
            post(ctx.Connector);
        }
        catch (Exception error)
        {
            threw = true;
            threwType = error.GetType().Name;
        }
        List<(string Form, byte[] Reply)> posts = ctx.Served.TakePosts();
        if (posts.Count != 1)
        {
            throw new InvalidOperationException(
                $"the connector posted {posts.Count} forms for one call");
        }
        return new JsonObject
        {
            ["form"] = Token(posts[0].Form, created),
            ["reply"] = Convert.ToHexStringLower(TokenBytes(posts[0].Reply, created)),
            ["posts"] = posts.Count,
            ["threw"] = threw,
            ["threw_type"] = threwType,
            // Every one of them is a call the pin's own module makes. The one
            // shape the read caps record besides this — `coalesced`, the single
            // read the Rust side makes where the pin makes one per id — has no
            // row here: the write caps read one id, however many times they read
            // it.
            ["shape"] = "pin",
        };
    }

    /// <summary>The same tokenisation over the reply's bytes.</summary>
    static byte[] TokenBytes(byte[] reply, List<UUID> created)
    {
        if (created.Count == 0 || reply is null)
        {
            return reply;
        }
        string text = Encoding.UTF8.GetString(reply);
        return Encoding.UTF8.GetBytes(Token(text, created));
    }

    /// <summary>
    /// The cache after a step: the two lists the caps' `foreach` enumerates, in
    /// the pin's insertion order, and the dictionary itself read through the
    /// field the module's own methods read.
    /// </summary>
    static void AddCache(JsonObject obj, ExperienceModule module, UUID agent)
    {
        obj["allowed"] = new JsonArray(
            [.. module.GetAllowedExperiences(agent).Select(id => (JsonNode)id.ToString())]);
        obj["blocked"] = new JsonArray(
            [.. module.GetBlockedExperiences(agent).Select(id => (JsonNode)id.ToString())]);
        var cache = (Dictionary<UUID, Dictionary<UUID, bool>>)PermissionsField.GetValue(module);
        var after = new JsonObject();
        if (cache is not null && cache.TryGetValue(agent, out Dictionary<UUID, bool> entry)
                && entry is not null)
        {
            foreach ((UUID experience, bool allow) in entry)
            {
                after[experience.ToString()] = allow;
            }
        }
        obj["cache_after"] = after;
    }
}