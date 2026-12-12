// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The connector's own parse acceptance over hand-made replies (Q641, P5.51a).
// The pinned ExperienceServicesConnector answers a loopback server that
// replies with one fixed document per case instead of forwarding to the
// service, so the replies the pinned service cannot produce reach the pin's
// three parse entry points and their answers are recorded:
// ExperienceServicesConnector.cs 81 `UUID.TryParse` and 83 `bool.Parse` in
// the permission scan, and 203, 281 and 310 `UUID.Parse` in the three id
// reads. The id reads take a different rule from the scan — `UUID.Parse`
// skips leading U+0020 and reads the first 36 or 32 characters, ignoring any
// tail, while `UUID.TryParse` requires the whole text — and `bool.Parse`
// trims every whitespace character before its case-insensitive compare.
// Neither difference is observable through the pinned service, which writes
// bare ids and `True` and `False`, so both are pinned here against the
// connector's own answers. No store is involved: the documents are hand-made
// and the service is never started, so this mode runs without
// `FERROAN_EXPERIENCE_ADO_MYSQL`.

using System.Net;
using System.Text;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Services.Connectors;
using OpenSim.Services.Interfaces;

static class ReplyCases
{
    // The same ids as ConnectorCases and ExperienceCases, so the two captures
    // describe one grid.
    const string AgentA = "11111111-1111-4111-8111-111111111111";
    const string GroupA = "33333333-3333-4333-8333-333333333333";
    const string First = "66666666-6666-4666-8666-666666666666";
    const string Second = "77777777-7777-4777-8777-777777777777";
    const string Third = "88888888-8888-4888-8888-888888888888";
    const string Logo = "55555555-5555-4555-8555-555555555555";

    /// <summary>
    /// A loopback `/experience` handler that answers every call with the one
    /// document the run set, and keeps the form it was posted.
    /// </summary>
    sealed class Canned : BaseStreamHandler
    {
        readonly List<string> m_posts = new();
        byte[] m_reply = [];

        public Canned()
            : base("POST", "/experience")
        {
        }

        public void Set(string document)
        {
            byte[] reply = Encoding.UTF8.GetBytes(document);
            lock (m_posts)
            {
                m_posts.Clear();
                m_reply = reply;
            }
        }

        protected override byte[] ProcessRequest(string path, Stream requestData,
                IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            string body = new StreamReader(requestData).ReadToEnd();
            byte[] reply;
            lock (m_posts)
            {
                m_posts.Add(body);
                reply = m_reply;
            }
            return reply;
        }

        /// <summary>
        /// The one form the connector posted and the bytes this handler
        /// answered it with, so the fixture keeps what went over the wire
        /// rather than a re-encoding of the document.
        /// </summary>
        public (string Form, byte[] Reply) Take()
        {
            lock (m_posts)
            {
                if (m_posts.Count != 1)
                    throw new InvalidOperationException("the connector posted "
                            + m_posts.Count + " forms");
                return (m_posts[0], m_reply);
            }
        }
    }

    public static int Run(string action, string pin, uint port, string path)
    {
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        var canned = new Canned();
        server.AddStreamHandler(canned);
        server.Start(false, false);
        try
        {
            var connector = new ExperienceServicesConnector($"http://127.0.0.1:{port}");
            var cases = new JsonArray();

            void Case(string label, string call, JsonObject input, string document, Func<object> invoke)
            {
                canned.Set(document);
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
                (string form, byte[] reply) = canned.Take();
                cases.Add(new JsonObject
                {
                    ["label"] = label,
                    ["call"] = call,
                    ["input"] = input,
                    ["form"] = form,
                    ["reply"] = Convert.ToHexStringLower(reply),
                    ["result"] = result,
                    ["threw"] = threw,
                    ["threw_type"] = threwType,
                });
            }

            // The permission scan (55-97): `UUID.TryParse` at 81 skips a pair
            // whose id does not parse and the scan continues, and `bool.Parse`
            // at 83 throws on a permission text it does not accept.
            Case("permissions plain", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // A tab, a newline and a no-break space are not U+0020: the pin's
            // `UUID.TryParse` refuses all three, so the pair is skipped and
            // the scan answers no permission. A reply id padded with anything
            // else is the case the service cannot produce, and the scan's
            // acceptance turns on it.
            Case("permissions tab id", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", "\t" + First), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions newline id", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First + "\n"), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions nbsp id", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", "\u00a0" + First), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions space id", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", " " + First + " "), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // The two shapes the scan's length test turns on, and the only two
            // in this file that are not a dashed 36. The pin was measured over
            // thirteen spellings of `UUID.TryParse` directly against the
            // `OpenMetaverse.Types` assembly this oracle builds from the pin
            // (`.scratch/parse-probe/src8`, log `.scratch/fix1r2-probe8-ext.log`):
            // it takes a compact 32-digit body and a dashed 36, skips U+0020 at
            // either end, and refuses a 31 or a 33 body, a leading tab and an
            // interior space — and refuses both wrapped shapes Rust's own
            // `Uuid::parse_str` takes, `{...}` at 38 and `urn:uuid:` at 45,
            // throwing `FormatException` in `UUID.Parse` for each. No case
            // above carries either, so neither half of `omv_try_parse_id`'s
            // gate was recorded: dropping the 32 alternative, or the test
            // altogether, left this file green while Ferroan answered an id
            // the pin does not take.
            Case("permissions compact id", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", Compact(First)), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions braced id", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", "{" + First + "}"), ("perm_0", "True")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // The second pair of the same reply proves the scan continues past
            // a skipped id rather than stopping at it.
            Case("permissions skip then take", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", "\t" + First), ("perm_0", "True"),
                    ("uuid_1", Second), ("perm_1", "False")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // `bool.Parse` trims every whitespace character before its
            // case-insensitive compare, so a padded permission parses; it does
            // not accept the digits, which is the other half of the rule.
            Case("permissions padded bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", " True ")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions tab bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", "\tFalse\n")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions nbsp bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", "\u00a0False\u00a0")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions upper bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", "TRUE")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions digit bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", "1")),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // A control character the XML 1.0 `Char` production refuses (2.2:
            // #x9 | #xA | #xD | [#x20-#xD7FF] | [#xE000-#xFFFD] |
            // [#x10000-#x10FFFF]), so the pin's reader throws on the whole
            // document, `ParseXmlResponse`'s catch (520-523) logs at Debug and
            // 525 answers `[]`, and the scan finds no `uuid_0`: no permission
            // and no throw. This is the reader's answer and not
            // `bool.Parse`'s — U+001C–U+001F are not whitespace to
            // `char.IsWhiteSpace` either, and `bool.Parse` throws
            // `FormatException` on a U+001C-padded `True`, both measured over
            // every code point U+0000..U+FFFF under .NET 10.0.15 — so no
            // padding of those characters reaches 83 through a reply at all.
            // Q583 records the same characters answering `{}` for the shared
            // reader (`fixtures/http/xml-control-text.json`).
            Case("permissions control bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", Control(0x1c) + "True" + Control(0x1c))),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // The two padding characters the XML 1.0 `Char` production allows and
            // a trim might be tempted to fold: U+200B ZERO WIDTH SPACE and U+FEFF
            // ZERO WIDTH NO-BREAK SPACE. Each is inside one of the production's
            // two BMP character ranges and outside the other, and the ranges are
            // easy to miscompare, so the bounds are written out: U+200B is 8203,
            // inside [#x20-#xD7FF] (32..55295); U+FEFF is 65279, inside
            // [#xE000-#xFFFD] (57344..65533), below that range's upper bound by
            // 254. The production's remaining characters are #x9, #xA, #xD and
            // the supplementary planes, and the two it stops short of near here
            // are U+FFFE and U+FFFF. Both characters are therefore legal document
            // characters, the reader accepts them, and each reaches 83, where
            // `bool.Parse` throws `FormatException` because `char.IsWhiteSpace`
            // calls either False (`fixtures/experience/whitespace.json` records
            // the answer). The case is the end-to-end half of that record: the
            // reader accepts the document, the connector throws, and the throw is
            // the pin's and not the harness's, which `threw_type` keeps separate.
            Case("permissions zero width bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", Control(0x200b) + "True" + Control(0x200b))),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));
            Case("permissions bom bool", "getpermissions", AgentInput(AgentA),
                Document(("uuid_0", First), ("perm_0", Control(0xfeff) + "False" + Control(0xfeff))),
                () => connector.FetchExperiencePermissions(Uuid(AgentA)));

            // The three id reads (203, 281, 310) take `UUID.Parse`, which
            // skips leading U+0020 and ignores whatever follows the first 36
            // or 32 characters: the Hypergrid UUI tail and a bare tail both
            // parse, and a leading tab does not. The `Failure` document is the
            // positive control — the harness can record a throw.
            Case("agent tail", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", First), ("id_1", Second + ";http://grid/;Name")),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent tail x", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", First + "x"), ("id_1", Third + "\n")),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent leading space", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", "  " + First), ("id_1", " " + Compact(Second))),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent leading tab", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", "\t" + First)),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent compact", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", Compact(First))),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent failure document", "getagentexperiences", AgentInput(AgentA),
                "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Failure</result>\n</ServerResponse>",
                () => connector.GetAgentExperiences(Uuid(AgentA)));

            // An interior U+0020 is not skipped and not trimmed: the pin reads
            // the first 36 or 32 characters of the text as it stands, so a
            // space inside the body fails the shape test and throws. Probed
            // over twenty-four spellings of the three entry points
            // (`UUID.Parse`, `UUID.TryParse` and the `UUID(string)`
            // constructor), every interior space throwing in the first and
            // the constructor and refusing in the second; these are the five a
            // reply can carry, and they are what tells the rule apart from one
            // that collected the first 36 non-space characters wherever they
            // sat.
            Case("agent interior space", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", Insert(First, 8))),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent interior space compact", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", Insert(Compact(First), 16))),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent interior tab", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", Insert(First, 8, '\t'))),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            Case("agent space for a digit", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", Replace(First, 4, ' '))),
                () => connector.GetAgentExperiences(Uuid(AgentA)));
            // The space after a full compact body is a tail and not an
            // interior: the pin reads the first 32 characters and ignores the
            // rest, space and hex alike.
            Case("agent tail space hex", "getagentexperiences", AgentInput(AgentA),
                Document(("id_0", Compact(First) + " 0000")),
                () => connector.GetAgentExperiences(Uuid(AgentA)));

            // The same rule on the other two reads, so a change to one of the
            // three cannot pass on the other two.
            Case("group tail", "getgroupexperiences", GroupInput(GroupA),
                Document(("id_0", First), ("id_1", Second + " ")),
                () => connector.GetGroupExperiences(Uuid(GroupA)));
            Case("group interior space", "getgroupexperiences", GroupInput(GroupA),
                Document(("id_0", Insert(Second, 13))),
                () => connector.GetGroupExperiences(Uuid(GroupA)));
            Case("groups tail", "getexperiencesforgroups", GroupsInput(GroupA),
                Document(("id_0", Third + "\t"), ("id_1", First)),
                () => connector.GetExperiencesForGroups([Uuid(GroupA)]));

            // The two info reads take the same constructor rule, through
            // ExperienceInfo's dictionary constructor (IExperienceService.cs
            // 71, 73, 75 and 81), which the pin's served handler also calls on
            // a request dictionary (ExperienceServerPostHandler.cs 281). A
            // tail in an id field is read through here as it is in the three
            // id reads, and the fields the document leaves out keep the
            // constructor's defaults on both sides.
            Case("infos tail", "getexperienceinfos", Ids(First),
                InfosDocument((First + ";http://grid/;Name", "Tailed")),
                () => connector.GetExperienceInfos([Uuid(First)]));
            Case("info write tail", "updateexperienceinfo", InfoJson(Info(First)),
                InfoReplyDocument(Second + "\n"),
                () => connector.UpdateExperienceInfo(Info(First)));

            var document = new JsonObject { ["pin"] = pin, ["backend"] = "loopback", ["cases"] = cases };
            return Steps.Finish(action, path, "experience-reply", document, cases.Count, "loopback");
        }
        finally
        {
            server.Stop(true);
        }
    }

    /// <summary>The compact spelling of an id: its thirty-two hex digits.</summary>
    static string Compact(string id) => id.Replace("-", "");

    /// <summary>
    /// One character built from its code point, so no control or non-ASCII
    /// literal appears in this source. The reply cases need it for the padding
    /// characters XML 1.0 forbids, which cannot be written as a literal here
    /// and would be invisible if they were.
    /// </summary>
    static string Control(int code) => ((char)code).ToString();

    /// <summary>The text with one character inserted at <paramref name="at"/>.</summary>
    static string Insert(string text, int at, char with = ' ') =>
        text.Insert(at, with.ToString());

    /// <summary>The text with the character at <paramref name="at"/> replaced.</summary>
    static string Replace(string text, int at, char with) => text[..at] + with + text[(at + 1)..];

    static string Document(params (string Key, string Value)[] fields)
    {
        var builder = new StringBuilder("<?xml version=\"1.0\"?><ServerResponse>");
        foreach ((string key, string value) in fields)
            builder.Append('<').Append(key).Append('>').Append(value).Append("</").Append(key).Append('>');
        return builder.Append("</ServerResponse>").ToString();
    }

    /// <summary>
    /// A `getexperienceinfos` reply: one `type="List"` element per info, the
    /// shape `ServerUtils.ScanXmlResponse` reads as a nested dictionary
    /// (460–493) and the shape the pinned service writes.
    /// </summary>
    static string InfosDocument(params (string PublicId, string Name)[] entries)
    {
        var builder = new StringBuilder("<?xml version=\"1.0\"?><ServerResponse>");
        for (int index = 0; index < entries.Length; index++)
        {
            builder.Append("<experience_").Append(index).Append(" type=\"List\">");
            builder.Append("<public_id>").Append(entries[index].PublicId).Append("</public_id>");
            builder.Append("<name>").Append(entries[index].Name).Append("</name>");
            builder.Append("</experience_").Append(index).Append('>');
        }
        return builder.Append("</ServerResponse>").ToString();
    }

    /// <summary>
    /// An `updateexperienceinfo` reply: the whole document is the info
    /// (ExperienceServicesConnector.cs 226), so it is flat.
    /// </summary>
    static string InfoReplyDocument(string publicId) =>
        "<?xml version=\"1.0\"?><ServerResponse>"
        + "<public_id>" + publicId + "</public_id>"
        + "<name>Tailed</name>"
        + "<properties>4</properties>"
        + "<maturity>13</maturity>"
        + "</ServerResponse>";

    static ExperienceInfo Info(string id) => new()
    {
        public_id = Uuid(id),
        owner_id = Uuid(AgentA),
        group_id = Uuid(GroupA),
        name = "Fixture Quest",
        description = "A fixture",
        logo = Uuid(Logo),
        marketplace = "",
        slurl = "secondlife://grid/region",
        properties = 4,
        maturity = 13,
    };

    /// <summary>The info's own ten fields, as its input and its answer both read.</summary>
    static JsonObject InfoJson(ExperienceInfo info) => new()
    {
        ["public_id"] = info.public_id.ToString(),
        ["owner_id"] = info.owner_id.ToString(),
        ["group_id"] = info.group_id.ToString(),
        ["name"] = info.name,
        ["description"] = info.description,
        ["logo"] = info.logo.ToString(),
        ["marketplace"] = info.marketplace,
        ["slurl"] = info.slurl,
        ["properties"] = info.properties,
        ["maturity"] = info.maturity,
    };

    static JsonObject Ids(params string[] ids) =>
        new() { ["experiences"] = new JsonArray(ids.Select(id => (JsonNode)id).ToArray()) };

    static JsonObject AgentInput(string agent) => new() { ["agent_id"] = agent };

    static JsonObject GroupInput(string group) => new() { ["group_id"] = group };

    static JsonObject GroupsInput(string group) => new() { ["groups"] = new JsonArray { group } };

    static UUID Uuid(string id) => UUID.Parse(id);

    static JsonNode Serialize(object value) => value switch
    {
        null => null,
        Dictionary<UUID, bool> perms => new JsonArray(perms
            .Select(pair => (JsonNode)new JsonArray { pair.Key.ToString(), pair.Value })
            .ToArray()),
        UUID[] ids => new JsonArray(ids.Select(id => (JsonNode)id.ToString()).ToArray()),
        ExperienceInfo[] infos => new JsonArray(infos
            .Select(info => (JsonNode)InfoJson(info))
            .ToArray()),
        ExperienceInfo info => InfoJson(info),
        bool answer => answer,
        _ => throw new InvalidOperationException(
            "unrecorded connector answer " + value.GetType().FullName),
    };
}