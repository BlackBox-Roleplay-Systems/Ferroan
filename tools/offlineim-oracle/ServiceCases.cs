// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned OfflineIMServiceRobustConnector on a real loopback BaseHttpServer,
// over the pinned SQLite im_offline store. Every reply is recorded as its raw
// bytes. TMStamp is a database clock and is not recorded; the row set and the
// stored Message text are. The MySQL and PostgreSQL stores are reached by the
// get, store, count and deleteold modes below, which is what the cross-read runs.

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Xml;
using System.Xml.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;

static class ServiceCases
{
    // Fixed test principals. A test grid's own accounts never reach a fixture.
    const string Sender = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const string Recipient = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    const string Other = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    const string Third = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
    const string Capped = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
    // One recipient per field case, so the cap on the cases above cannot hide
    // the stored XML the case below is there to record.
    const string Bucketed = "11111111-1111-4111-8111-111111111111";
    const string OddHex = "22222222-2222-4222-8222-222222222222";
    const string OddLength = "33333333-3333-4333-8333-333333333333";
    const string Placed = "44444444-4444-4444-8444-444444444444";
    const string Wrapping = "55555555-5555-4555-8555-555555555555";
    const string Grouped = "66666666-6666-4666-8666-666666666666";
    const string Offered = "77777777-7777-4777-8777-777777777777";
    const string Inventory = "88888888-8888-4888-8888-888888888888";
    const string Object = "89898989-8989-4989-8989-898989898989";
    const string Reordered = "99999999-9999-4999-8999-999999999999";
    const string Unknown = "a1a1a1a1-a1a1-4a1a-8a1a-a1a1a1a1a1a1";
    const string Doubled = "b2b2b2b2-b2b2-4b2b-8b2b-b2b2b2b2b2b2";
    const string Sparse = "c3c3c3c3-c3c3-4c3c-8c3c-c3c3c3c3c3c3";
    const string Control = "d4d4d4d4-d4d4-4d4d-8d4d-d4d4d4d4d4d4";
    const string Carriage = "d5d5d5d5-d5d5-4d5d-8d5d-d5d5d5d5d5d5";
    const string Infinite = "e6e6e6e6-e6e6-4e6e-8e6e-e6e6e6e6e6e6";
    const string Nan = "f7f7f7f7-f7f7-4f7f-8f7f-f7f7f7f7f7f7";
    // One recipient per id-grammar case and per stored-form case below, so
    // the cap and the other cases cannot hide what each one records.
    const string Braced = "1a1a1a1a-1a1a-4a1a-8a1a-1a1a1a1a1a1a";
    const string Parens = "1b1b1b1b-1b1b-4b1b-8b1b-1b1b1b1b1b1b";
    const string Plain = "1c1c1c1c-1c1c-4c1c-8c1c-1c1c1c1c1c1c";
    const string Padded = "1d1d1d1d-1d1d-4d1d-8d1d-1d1d1d1d1d1d";
    const string GuidBraced = "1e1e1e1e-1e1e-4e1e-8e1e-1e1e1e1e1e1e";
    const string GuidParens = "1f1f1f1f-1f1f-4f1f-8f1f-1f1f1f1f1f1f";
    const string GuidUrn = "2a2a2a2a-2a2a-4a2a-8a2a-2a2a2a2a2a2a";
    // One recipient for the integer-padder cases below, which store a row the
    // existing parse-failure recipient must not gain: `Third` is counted twice
    // further down, so a row added there would move those counts.
    const string PaddedNum = "3b3b3b3b-3b3b-4b3b-8b3b-3b3b3b3b3b3b";
    // One recipient per case at the end of the list below, and one sender for
    // each of the two that pad `FromAgentID`. The first listener's
    // `MaxOfflineIMs` is 3, so a case that succeeds and shares a recipient with
    // another hides the next one behind `Number of offline IMs has maxed out` -
    // which is the cap's refusal and not the parser's, and would record the
    // wrong verdict for the case after it. All fifteen identifiers below are
    // outside `Principals` and recorded last, so no snapshot a later step
    // depends on can move.
    const string PadPosNbsp = "3c3c3c3c-3c3c-4c3c-8c3c-3c3c3c3c3c3c";
    const string PadPosNul = "3d3d3d3d-3d3d-4d3d-8d3d-3d3d3d3d3d3d";
    const string PadPosSpace = "3e3e3e3e-3e3e-4e3e-8e3e-3e3e3e3e3e3e";
    const string PadGroupNbsp = "4a4a4a4a-4a4a-4a4a-8a4a-4a4a4a4a4a4a";
    const string PadGroupNul = "4b4b4b4b-4b4b-4b4b-8b4b-4b4b4b4b4b4b";
    const string PadGroupSpace = "4c4c4c4c-4c4c-4c4c-8c4c-4c4c4c4c4c4c";
    // One recipient for each of the two `FromGroup` case cases at the end of
    // the list below, for the same reason: each of them succeeds, so two on one
    // recipient would put the second behind the cap's refusal.
    const string CaseGroupMixed = "4f4f4f4f-4f4f-4f4f-8f4f-4f4f4f4f4f4f";
    const string CaseGroupLongS = "5f5f5f5f-5f5f-4f5f-8f5f-5f5f5f5f5f5f";
    const string CaseGroupNulPrefix = "6a6a6a6a-6a6a-4a6a-8a6a-6a6a6a6a6a6a";
    // Two more for the leading-NUL rule the first of those exposed: one that the
    // same spelling must answer for `false`, and one interior control that a rule
    // stripping NUL everywhere would pass and the pin does not.
    const string CaseGroupNulFalse = "6b6b6b6b-6b6b-4b6b-8b6b-6b6b6b6b6b6b";
    const string CaseGroupNulInterior = "6c6c6c6c-6c6c-4c6c-8c6c-6c6c6c6c6c6c";
    const string PadAgentNbsp = "5a5a5a5a-5a5a-4a5a-8a5a-5a5a5a5a5a5a";
    const string PadAgentNul = "5b5b5b5b-5b5b-4b5b-8b5b-5b5b5b5b5b5b";
    const string PadAgentNbspSender = "5d5d5d5d-5d5d-4d5d-8d5d-5d5d5d5d5d5d";
    const string PadAgentNulSender = "5e5e5e5e-5e5e-4e5e-8e5e-5e5e5e5e5e5e";
    // A store with no FromAgentID writes a nil sender, and the snapshot has to
    // name it or that row is invisible to a reader scoped by principal.
    const string Nil = "00000000-0000-0000-0000-000000000000";

    static readonly string[] Principals =
    {
        Sender, Recipient, Other, Third, Capped, Bucketed, OddHex, OddLength, Placed,
        Wrapping, Grouped, Offered, Inventory, Object, Reordered, Doubled, Sparse,
        Control, Carriage, Infinite, Nan, Nil, Braced, Parens, Plain, Padded,
        GuidBraced, GuidParens, GuidUrn, PaddedNum,
    };

    const byte MessageFromAgent = (byte)InstantMessageDialog.MessageFromAgent;
    const byte MessageFromObject = (byte)InstantMessageDialog.MessageFromObject;
    const byte GroupNotice = (byte)InstantMessageDialog.GroupNotice;
    const byte GroupInvitation = (byte)InstantMessageDialog.GroupInvitation;
    const byte InventoryOffered = (byte)InstantMessageDialog.InventoryOffered;

    readonly record struct Reply(int Status, string ContentType, byte[] Bytes)
    {
        public string Text => Encoding.UTF8.GetString(Bytes);
    }

    public static int Run(string action, string pin, uint port, string path)
    {
        // The SQLite run only. The forms and the stored XML are the same
        // connector, service and serializer on every backend, and what differs
        // is the store, which the plugin modes below compare with the Rust one
        // by alternating writes between the two implementations.
        const string backend = "sqlite";
        string file = Path.GetTempFileName();
        string ado = "Data Source=" + file + ";Version=3;Pooling=False;";
        string provider = typeof(OpenSim.Data.SQLite.SQLiteOfflineIMData).Assembly.Location;

        int cap = 3;
        var steps = new List<JsonObject>();

        // A store on this database, for the seeds, the counts and the expiry.
        IOfflineIMData plugin = new OpenSim.Data.SQLite.SQLiteOfflineIMData(ado, "im_offline");

        var ini = new IniConfigSource();
        ini.AddConfig("DatabaseService").Set("StorageProvider", provider);
        ini.AddConfig("Messaging").Set("MaxOfflineIMs", cap.ToString());
        Record(ini, port, steps, plugin);

        // The default cap on a second listener. MaxOfflineIMs is read from
        // [Messaging] alone, so 25 is the pin's default when the key is absent.
        var plain = new IniConfigSource();
        plain.AddConfig("DatabaseService").Set("StorageProvider", provider);
        const int defaultCap = 25;
        var results = new JsonArray();
        var bodies = new JsonArray();
        string reason = "";
        int stored = 0;
        ushort second = FreePort();
        var server = new BaseHttpServer(second) { ListenIPAddress = IPAddress.Loopback };
        new OpenSim.OfflineIM.OfflineIMServiceRobustConnector(plain, server, string.Empty);
        server.Start(false, false);
        try
        {
            using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(10) };
            for (int i = 0; i <= defaultCap; i++)
            {
                string body = Store(Sender, "Sender", Capped, MessageFromAgent, false, "m" + i.ToString(), "", "0,0,0");
                bodies.Add(body);
                Reply reply = Send(client, second, "/offlineim", body, false);
                bool ok = reply.Text.Contains("<RESULT>True</RESULT>", StringComparison.Ordinal);
                results.Add(ok);
                if (ok)
                    stored++;
                else
                    reason = Reason(reply.Text);
            }
        }
        finally
        {
            server.Stop();
        }

        steps.Add(new JsonObject
        {
            ["op"] = "default-cap",
            ["label"] = "the 25 stored messages and the 26th refusal",
            ["principal"] = Capped,
            ["max"] = defaultCap,
            ["bodies"] = bodies,
            ["results"] = results,
            ["stored"] = stored,
            ["reason"] = reason,
            ["count"] = plugin.GetCount("PrincipalID", Capped),
        });

        var json = JsonSerializer.Serialize(
            new
            {
                pin,
                backend,
                realm = "im_offline",
                cap,
                default_cap = defaultCap,
                principals = Principals,
                steps,
            },
            new JsonSerializerOptions { WriteIndented = true }).ReplaceLineEndings("\n") + "\n";
        if (action == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else if (action != "verify" || File.ReadAllText(path).ReplaceLineEndings("\n") != json)
            throw new InvalidOperationException("offline IM HTTP observations differ");
        TryDelete(file);
        Console.WriteLine("offlineim: " + steps.Count + " steps match on " + backend);
        return 0;
    }

    static void Record(IConfigSource config, uint port, List<JsonObject> steps, IOfflineIMData plugin)
    {
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        new OpenSim.OfflineIM.OfflineIMServiceRobustConnector(config, server, string.Empty);
        server.Start(false, false);
        try
        {
            using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(10) };

            // A snapshot is scoped to the principals a step is about, and a step
            // whose scoped set did not move adds a copy of every stored message
            // without adding an observation, so it records nothing. The reader
            // sees only the steps where the set moved.
            string seenScope = null;
            JsonArray seenRows = null;
            JsonArray Changed(string[] scope)
            {
                JsonArray now = Snapshot(plugin, scope);
                string key = scope == null ? "*" : string.Join(",", scope);
                if (key == seenScope && seenRows != null && JsonNode.DeepEquals(seenRows, now))
                    return null;
                seenScope = key;
                seenRows = now;
                return now;
            }

            // The scope the snapshot was read at, recorded so a reader can
            // reproduce it without parsing the form again. "*" is the table.
            void Rows(JsonObject step, JsonArray snapshot, string[] scope)
            {
                if (snapshot == null)
                    return;
                step["rows"] = snapshot;
                step["scope"] = scope == null ? "*" : string.Join(",", scope);
            }

            void Post(string label, string body, bool shard = false, string to = "/offlineim", bool watch = false)
            {
                Reply reply = Send(client, port, to, body, shard);
                var step = new JsonObject
                {
                    ["op"] = "post",
                    ["label"] = label,
                    ["path"] = to,
                    ["body"] = body,
                    ["shard"] = shard,
                    ["status"] = reply.Status,
                    ["contentType"] = reply.ContentType,
                    ["reply"] = Convert.ToHexStringLower(reply.Bytes),
                };
                if (watch)
                {
                    string[] scope = About(body);
                    Rows(step, Changed(scope), scope);
                }
                steps.Add(step);
            }

            /// `days` is how far in the past the row's `TMStamp` is, not the
            /// stamp itself: the expiry step is only reproducible if the age is
            /// relative to the run, so the absolute time stays out of the
            /// fixture and only the age it was seeded with is recorded.
            void Seed(string label, string principal, string from, string message, int? days)
            {
                var data = new Dictionary<string, string> { ["Message"] = message };
                if (days is int age)
                    data["TMStamp"] = Aged(age);
                bool stored = plugin.Store(new OfflineIMData
                {
                    PrincipalID = UUID.Parse(principal),
                    FromID = UUID.Parse(from),
                    Data = data,
                });
                var step = new JsonObject
                {
                    ["op"] = "seed",
                    ["label"] = label,
                    ["principal"] = principal,
                    ["from"] = from,
                    ["message"] = message,
                    ["stored"] = stored,
                };
                if (days is int recorded)
                    step["days"] = recorded;
                string[] scope = new[] { principal };
                Rows(step, Changed(scope), scope);
                steps.Add(step);
            }

            void Count(string label, string principal)
            {
                var step = new JsonObject
                {
                    ["op"] = "count",
                    ["label"] = label,
                    ["principal"] = principal,
                    ["count"] = plugin.GetCount("PrincipalID", principal),
                };
                string[] scope = new[] { principal };
                Rows(step, Changed(scope), scope);
                steps.Add(step);
            }

            void DeleteOld(string label)
            {
                plugin.DeleteOld();
                var step = new JsonObject
                {
                    ["op"] = "deleteold",
                    ["label"] = label,
                };
                // Expiry reaches every principal, so this is the one step that
                // snapshots the whole table.
                Rows(step, Changed(null), null);
                steps.Add(step);
            }

            // The form, the refusal paths and the auth check.
            Post("no method", "PrincipalID=" + Recipient);
            Post("unknown method", "METHOD=nope&PrincipalID=" + Recipient);
            Post("lower case method", "METHOD=get&PrincipalID=" + Recipient);
            Post("empty body", "");
            Post("shard refused", "METHOD=GET&PrincipalID=" + Recipient, true);
            Post("get without principal", "METHOD=GET");
            Post("get bad principal", "METHOD=GET&PrincipalID=not-a-uuid");
            // A `PrincipalID[]` term parses to a `List<string>`, so the key is
            // present: `HandleGet` reaches
            // `new UUID(request["PrincipalID"].ToString())`, a list's
            // `ToString()` is the type name and not a UUID, the constructor
            // throws into the handler's catch, and the failure result is the
            // answer. Only the absent key above answers the NULL document.
            // The step throws before `GetMessages`, so it deletes no row and
            // moves no snapshot below it.
            Post("get list principal", "METHOD=GET&PrincipalID[]=" + Recipient);
            Post("get braced principal", "METHOD=GET&PrincipalID={" + Recipient + "}");
            Post("get uppercase principal", "METHOD=GET&PrincipalID=" + Recipient.ToUpperInvariant(), watch: true);
            Post("get empty", "METHOD=GET&PrincipalID=" + Recipient, watch: true);

            // Three messages to one recipient, then the cap, then delivery.
            Post("store first", Store(Sender, "Sender", Recipient, MessageFromAgent, false, "first", "", "0,0,0"), watch: true);
            Post("store text with markup", Store(Sender, "Sender", Recipient, MessageFromAgent, false, "second <&> é & \"quote\"", "", "0,0,0"), watch: true);
            Post("store other sender", Store(Other, "Sender", Recipient, MessageFromAgent, false, "third", "", "0,0,0"), watch: true);
            Post("store over cap", Store(Sender, "Sender", Recipient, MessageFromAgent, false, "one too many", "", "0,0,0"), watch: true);
            Post("store other recipient", Store(Sender, "Sender", Other, MessageFromAgent, false, "still room", "", "0,0,0"), watch: true);
            Count("count recipient at cap", Recipient);
            Post("get after stores", "METHOD=GET&PrincipalID=" + Recipient, watch: true);
            Post("get after delivery", "METHOD=GET&PrincipalID=" + Recipient, watch: true);
            Post("store after delivery", Store(Sender, "Sender", Recipient, MessageFromAgent, false, "after delivery", "", "0,0,0"), watch: true);

            // One recipient per field case, so the cap above cannot hide the
            // stored XML each case is there to record.
            Post("store minimal", "METHOD=STORE&ToAgentID=" + Third, watch: true);
            Post("store group notice", Store(Other, "Sender", Grouped, GroupNotice, true, "notice", "", "0,0,0"), watch: true);
            Post("store group invitation", Store(Other, "Sender", Offered, GroupInvitation, true, "invite", "", "0,0,0"), watch: true);
            Post("store inventory offered", Store(Other, "Sender", Inventory, InventoryOffered, false, "offered", "", "0,0,0"), watch: true);
            Post("store object message", Store(Other, "Sender", Object, MessageFromObject, false, "object", "", "0,0,0"), watch: true);
            Post("store bucket", Store(Other, "Sender", Bucketed, MessageFromAgent, false, "bucket", "0a0b0c", "0,0,0"), watch: true);
            Post("store odd bucket", Store(Other, "Sender", OddHex, MessageFromAgent, false, "odd", "zz", "0,0,0"), watch: true);
            Post("store odd bucket length", Store(Other, "Sender", OddLength, MessageFromAgent, false, "odd", "abc", "0,0,0"), watch: true);
            Post("store placed", Store(Other, "Sender", Placed, MessageFromAgent, false, "placed", "", "1.5,-2.25,3"), watch: true);
            Post("store wrapping text", Store(Other, "Sender", Wrapping, MessageFromAgent, false, "line\nand\ttab", "", "0,0,0"), watch: true);
            // The two characters XML treats awkwardly: a carriage return the
            // writer has to escape to survive a round trip, and a control
            // character XML 1.0 does not allow at all.
            Post("store carriage return", Store(Other, "Sender", Carriage, MessageFromAgent, false, "a\rb", "", "0,0,0"), watch: true);
            Post("store control character", Store(Other, "Sender", Control, MessageFromAgent, false, "a\u0001b", "", "0,0,0"), watch: true);
            // The two positions the pinned parser reaches past an ordinary
            // number: an overflow it turns into an infinity, and the word NaN.
            Post("store infinite position", Store(Other, "Sender", Infinite, MessageFromAgent, false, "far", "", "1e40,0,0"), watch: true);
            Post("store nan position", Store(Other, "Sender", Nan, MessageFromAgent, false, "nan", "", "NaN,0,0"), watch: true);
            Post("get third", "METHOD=GET&PrincipalID=" + Third, watch: true);

            // Parse failures on the store form. Each is the uncaught parse the
            // handler's catch turns into FailureResult.
            Post("store bad dialog", With(Third, "Dialog", "999"));
            Post("store negative dialog", With(Third, "Dialog", "-1"));
            Post("store bad fromgroup", With(Third, "FromGroup", "yes"));
            Post("store bad offline", With(Third, "Offline", "x"));
            Post("store bad estate", With(Third, "EstateID", "-1"));
            Post("store fractional timestamp", With(Third, "Timestamp", "1.5"));
            Post("store short position", With(Third, "Position", "1,2"));
            Post("store bad from agent id", "METHOD=STORE&FromAgentID=not-a-uuid&ToAgentID=" + Third);
            Post("store bad to agent id", "METHOD=STORE&ToAgentID=not-a-uuid");
            Post("store bad session id", With(Third, "SessionID", "nope"));
            Post("store bad region id", With(Third, "RegionID", "nope"));
            Post("store list field", "METHOD=STORE&ToAgentID=" + Third + "&Dialog[]=0&Dialog[]=1");

            // The pinned integer parsers' padding, recorded rather than argued.
            // `byte.Parse` and `UInt32.Parse` run with the runtime's white-space
            // set, which is U+0009 through U+000D and U+0020 and nothing else,
            // while a Rust `str::trim` takes every Unicode white space and so
            // accepts U+00A0 the pinned parsers refuse. `docs/found/Q28c.md`
            // records the same rule for `int.TryParse` and `short.TryParse`
            // over 72 runs, and `crates/ferroan-http/src/xmlrpc.rs` already
            // trims with it; these three steps record it for the two parsers
            // this handler reaches. The space-padded form is the control that
            // shows the rule is about which characters are padding and not
            // about padding failing.
            Post("store nbsp-padded dialog", With(PaddedNum, "Dialog", "5\u00a0"), watch: true);
            Post("store nbsp-padded estate", With(PaddedNum, "EstateID", "5\u00a0"), watch: true);
            Post("store space-padded dialog", With(PaddedNum, "Dialog", " 5 "), watch: true);

            // The identifier grammars `OfflineIMDataUtils.GridInstantMessage`
            // reaches: `new Guid(string)` takes the hyphenated, the 32-hex,
            // `{...}` and `(...)` forms and trims the runtime's white space
            // around them, and throws a FormatException on `urn:uuid:...`,
            // which the handler's catch answers with the failure result and
            // stores nothing. The port replays every verdict, and the row
            // snapshots show what each accepted form stored.
            Post("store braced to agent id", "METHOD=STORE&ToAgentID={" + Braced + "}", watch: true);
            Post("store parenthesised to agent id", "METHOD=STORE&ToAgentID=(" + Parens + ")", watch: true);
            Post("store plain to agent id", "METHOD=STORE&ToAgentID=" + Plain.Replace("-", ""), watch: true);
            Post("store padded to agent id", "METHOD=STORE&ToAgentID=%20" + Padded + "%20");
            // The GET path's own reader: `new UUID(string)` answers the same
            // padding, so the step sends it padded and the verdict is recorded
            // rather than argued from the store path's grammar.
            Post("get padded principal", "METHOD=GET&PrincipalID=%20" + Padded + "%20", watch: true);
            // The constructor's tail, which `UUID.TryParse` has and it does not.
            // `new UUID(string)` (libopenmetaverse `OpenMetaverse.Types/UUID.cs`
            // 88-92 at a3596616c1) reads the hyphenated body through position 34
            // (237) and the plain body through position 30 (277), then returns:
            // there is no test past either, so a tail it cannot use is ignored.
            // Measured against the DLL this oracle builds, both spellings below
            // answer the same id the bare form does. `UUID.TryParse` (851)
            // carries the tail test in both branches — `while (--len > 35)` at
            // 878 and `while (--len > 31)` at 1008 — and it is the parser the
            // SQLite cell reader runs, so the two readers of one principal
            // differ and each records its own verdict.
            // The two replies differ in size for a reason worth recording:
            // `GetMessages` deletes the rows it returns (OfflineIMService.cs
            // 116-117, "Then, delete them"), and `get padded principal` above
            // already read this principal's one row, so the hyphenated step
            // answers the success shape over an empty set while the plain step —
            // whose principal nothing has read yet — answers its row. Either
            // reply is the success shape and neither is the failure document the
            // pre-fix reader answered, which is what these two record.
            Post(
                "get principal with a trailing tail",
                "METHOD=GET&PrincipalID=" + Padded + "junk",
                watch: true
            );
            Post(
                "get plain principal with a trailing tail",
                "METHOD=GET&PrincipalID=" + Plain.Replace("-", "") + "junk",
                watch: true
            );
            Post("store urn to agent id", "METHOD=STORE&ToAgentID=urn:uuid:" + Recipient);

            // What the pinned deserializer accepts in a stored Message: another
            // element order, an element it does not know, a field twice, and a
            // document that names only one field.
            Seed("seed reordered", Reordered, Sender, ReorderedXml(), null);
            Post("get reordered", "METHOD=GET&PrincipalID=" + Reordered, watch: true);
            Seed("seed unknown element", Unknown, Sender, UnknownXml(), null);
            Post("get unknown element", "METHOD=GET&PrincipalID=" + Unknown, watch: true);
            Seed("seed doubled element", Doubled, Sender, DoubledXml(), null);
            Post("get doubled element", "METHOD=GET&PrincipalID=" + Doubled, watch: true);
            Seed("seed sparse element", Sparse, Sender, SparseXml(), null);
            Post("get sparse element", "METHOD=GET&PrincipalID=" + Sparse, watch: true);

            // The deserializer's side of the same grammars: a stored document
            // whose `fromAgentID` element carries each form, so the GET
            // answer to each is recorded rather than argued. A form the
            // serializer refuses leaves the rows in place, the unreadable
            // message's own answer below.
            Seed("seed braced from agent id", GuidBraced, Sender, GuidFieldXml("fromAgentID", "{" + Recipient + "}"), null);
            Post("get braced from agent id", "METHOD=GET&PrincipalID=" + GuidBraced, watch: true);
            Seed("seed parenthesised from agent id", GuidParens, Sender, GuidFieldXml("fromAgentID", "(" + Recipient + ")"), null);
            Post("get parenthesised from agent id", "METHOD=GET&PrincipalID=" + GuidParens, watch: true);
            Seed("seed urn from agent id", GuidUrn, Sender, GuidFieldXml("fromAgentID", "urn:uuid:" + Recipient), null);
            Post("get urn from agent id", "METHOD=GET&PrincipalID=" + GuidUrn, watch: true);

            // A stored Message the serializer cannot read, and the two-week expiry.
            Seed("seed unreadable message", Other, Sender, "<GridInstantMessage", null);
            Post("get unreadable", "METHOD=GET&PrincipalID=" + Other, watch: true);
            Seed("seed old row", Third, Sender, "old", 15);
            Seed("seed recent row", Third, Sender, "recent", 13);
            Seed("seed undated row", Third, Sender, "new", null);
            Count("count before expiry", Third);
            DeleteOld("delete old");

            // Delete removes the messages to and from a user, and nothing else.
            Post("delete without user", "METHOD=DELETE");
            Post("delete bad user", "METHOD=DELETE&UserID=not-a-uuid");
            Post("delete recipient", "METHOD=DELETE&UserID=" + Recipient, watch: true);
            Post("get recipient after delete", "METHOD=GET&PrincipalID=" + Recipient, watch: true);
            Post("delete sender", "METHOD=DELETE&UserID=" + Sender, watch: true);
            Post("get other after delete", "METHOD=GET&PrincipalID=" + Other, watch: true);
            Count("count third after delete", Third);

            // The connector is registered on one path. BaseHttpServer trims a
            // trailing slash, so both of these reach the handler.
            Post("trailing slash", Store(Other, "Sender", Third, MessageFromAgent, false, "slash", "", "0,0,0"), to: "/offlineim/", watch: true);
            Post("sub path", Store(Other, "Sender", Third, MessageFromAgent, false, "sub", "", "0,0,0"), to: "/offlineim/extra", watch: true);
            // Three more paths were probed and are not recorded. BaseHttpServer
            // prefix-matches the handler key, so `/offlineimfoo` reaches the
            // handler, and an unmatched path answers `200 text/html` with an
            // empty body (`/noface`) or `404 text/html` (`/`). A Ferroan router
            // serves every service on one listener and answers an unmatched path
            // with its own 404, so neither is reproduced; the divergence is
            // recorded in fixtures/offlineim/README.md.

            // The three parsers `OfflineIMDataUtils.GridInstantMessage` reaches
            // that the port still pads with `str::trim`: `new Guid(string)` for
            // the four identifier fields (IOfflineIMService.cs 59, 70, 87, 93),
            // `bool.Parse` for `FromGroup` (67) and `Vector3.Parse` for
            // `Position` (84). Each is recorded on the two spellings that decide
            // its rule - U+00A0, which is Unicode white space a Rust `str::trim`
            // takes and the pinned runtime's number rule does not, and U+0000,
            // which is the other way round - against a space-padded control,
            // because the question is which characters are padding and not
            // whether padding fails. These steps come last and unwatched, on
            // recipients of their own, for the reasons the constants above carry.
            // Every non-ASCII code point is written as an escape: a literal
            // U+00A0 in a source file is indistinguishable from an ordinary space
            // once written.
            Post("store nbsp-padded position", With(PadPosNbsp, "Position", "5\u00a0,6,7"));
            Post("store nul-padded position", With(PadPosNul, "Position", "5\0,6,7"));
            Post("store space-padded position", With(PadPosSpace, "Position", " 5 , 6 , 7 "));
            Post("store nbsp-padded fromgroup", With(PadGroupNbsp, "FromGroup", "True\u00a0"));
            Post("store nul-padded fromgroup", With(PadGroupNul, "FromGroup", "True\0"));
            Post("store space-padded fromgroup", With(PadGroupSpace, "FromGroup", " True "));
            // The case question: .NET's boolean converters compare with
            // OrdinalIgnoreCase, and the port matched six exact spellings. The
            // second case asks how far that reach goes - whether a non-ASCII
            // letter that uppercases to an ASCII one is read as it - because
            // the port's answer folds ASCII only and would otherwise be argued
            // rather than measured. Each case is on a recipient of its own.
            Post("store mixed-case fromgroup", With(CaseGroupMixed, "FromGroup", "tRuE"));
            Post("store long-s fromgroup", With(CaseGroupLongS, "FromGroup", "tru\u017f"));
            // The leading NUL is the one padding shape `bool.Parse` has no capture
            // for: the number parsers' leading-NUL refusal is measured and committed
            // in `tools/inventory-oracle`'s parse operation, but `bool.Parse` takes
            // U+00A0 where they do not, so the shape cannot be borrowed from them.
            Post("store nul-prefixed fromgroup", With(CaseGroupNulPrefix, "FromGroup", "\0True"));
            Post("store nul-prefixed false fromgroup", With(CaseGroupNulFalse, "FromGroup", "\0false"));
            Post("store interior-nul fromgroup", With(CaseGroupNulInterior, "FromGroup", "Tr\0ue"));
            Post("store nbsp-padded from agent id", With(PadAgentNbsp, "FromAgentID", PadAgentNbspSender + "\u00a0"));
            Post("store nul-padded from agent id", With(PadAgentNul, "FromAgentID", PadAgentNulSender + "\0"));
        }
        finally
        {
            server.Stop();
        }

        static string With(string to, string name, string value) =>
            "METHOD=STORE&ToAgentID=" + to + "&" + name + "=" + Uri.EscapeDataString(value);
    }

    /// One `METHOD=STORE` form with every field `OfflineIMDataUtils` reads.
    static string Store(string from, string fromName, string to, byte dialog, bool fromGroup,
            string message, string bucket, string position) =>
        Form(
            ("FromAgentID", from),
            ("FromAgentName", fromName),
            ("ToAgentID", to),
            ("Dialog", dialog.ToString()),
            ("FromGroup", fromGroup ? "True" : "False"),
            ("Message", message),
            ("SessionID", from),
            ("Offline", "0"),
            ("EstateID", "0"),
            ("Position", position),
            ("RegionID", from),
            ("Timestamp", "1700000000"),
            ("BinaryBucket", bucket));

    // The four deserializer seeds. Each starts from the document the pinned
    // serializer writes and changes exactly one thing, so a refusal means the
    // change and not a hand-written root that the pin would never have made.

    /// The document the pinned serializer writes for one message text, which
    /// the `xml` probe in `Program.cs` reads.
    public static string Xml(string message) => Serialize(message);

    /// The document the pinned serializer writes for an all-default
    /// `GridInstantMessage`, which the `xml-default` probe in `Program.cs`
    /// reads. No store step reaches it — a store always names its recipient —
    /// so the port's default encoder is checked against this capture rather
    /// than against a hand-written literal.
    public static string XmlAllDefault()
    {
        using var stream = new MemoryStream();
        using (XmlWriter writer = Writer(stream))
        {
            new XmlSerializer(typeof(GridInstantMessage))
                .Serialize(writer, new GridInstantMessage());
            writer.Flush();
        }
        return OpenSim.Framework.Util.UTF8NoBomEncoding.GetString(stream.ToArray());
    }

    static string Serialize(string message)
    {
        var im = new GridInstantMessage
        {
            fromAgentID = Guid.Parse(Sender),
            fromAgentName = "Sender",
            toAgentID = Guid.Parse(Recipient),
            dialog = MessageFromAgent,
            fromGroup = false,
            message = message,
            imSessionID = Guid.Parse(Sender),
            offline = 0,
            Position = new Vector3(1.25f, -2.5f, 3f),
            binaryBucket = new byte[] { 1, 2, 3 },
            ParentEstateID = 0,
            RegionID = Guid.Parse(Sender),
            timestamp = 1700000000,
        };
        using var stream = new MemoryStream();
        using (XmlWriter writer = Writer(stream))
        {
            new XmlSerializer(typeof(GridInstantMessage)).Serialize(writer, im);
            writer.Flush();
        }
        return OpenSim.Framework.Util.UTF8NoBomEncoding.GetString(stream.ToArray());
    }

    static XmlWriter Writer(Stream stream) =>
        XmlWriter.Create(stream, new XmlWriterSettings
        {
            Encoding = OpenSim.Framework.Util.UTF8NoBomEncoding,
            Indent = false,
        });

    /// Writes a root back out with the declaration the serializer puts on it.
    /// The root belongs to the document `Root` parsed, so it is imported into a
    /// new one before it is saved.
    static string Written(XmlElement root)
    {
        var xml = new XmlDocument();
        xml.AppendChild(xml.ImportNode(root, true));
        using var stream = new MemoryStream();
        using (XmlWriter writer = Writer(stream))
        {
            xml.Save(writer);
            writer.Flush();
        }
        return OpenSim.Framework.Util.UTF8NoBomEncoding.GetString(stream.ToArray());
    }

    static XmlElement Root(string document)
    {
        var xml = new XmlDocument();
        xml.LoadXml(document);
        return xml.DocumentElement;
    }

    /// The serializer's elements in the reverse of the order it writes them.
    static string ReorderedXml()
    {
        XmlElement root = Root(Serialize("reordered"));
        var children = root.ChildNodes.Cast<XmlNode>().ToList();
        foreach (XmlNode child in children)
            root.RemoveChild(child);
        for (int i = children.Count - 1; i >= 0; i--)
            root.AppendChild(children[i]);
        return Written(root);
    }

    /// An element the pinned class has no member for.
    static string UnknownXml()
    {
        XmlElement root = Root(Serialize("unknown"));
        XmlElement extra = root.OwnerDocument.CreateElement("Extra");
        extra.InnerText = "not a member";
        root.AppendChild(extra);
        return Written(root);
    }

    /// One member twice, the second with a different value, so which one wins
    /// is recorded rather than assumed.
    static string DoubledXml()
    {
        XmlElement root = Root(Serialize("doubled"));
        XmlElement first = null;
        foreach (XmlNode child in root.ChildNodes)
        {
            if (child is XmlElement element && element.Name == "message")
            {
                first = element;
                break;
            }
        }
        if (first == null)
            throw new InvalidOperationException("the serialized document has no message element");
        XmlElement second = (XmlElement)first.CloneNode(true);
        second.InnerText = "second value";
        root.InsertAfter(second, first);
        return Written(root);
    }

    /// One member and nothing else.
    static string SparseXml() =>
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>"
        + "<GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\""
        + " xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">"
        + "<message>sparse</message>"
        + "</GridInstantMessage>";

    /// The serializer's document with one identifier element rewritten to a
    /// text the pinned `new Guid(string)` takes or refuses, so the
    /// deserializer's answer to each form is recorded rather than argued.
    static string GuidFieldXml(string field, string text)
    {
        XmlElement root = Root(Serialize("guid form"));
        XmlElement element = null;
        foreach (XmlNode child in root.ChildNodes)
        {
            if (child is XmlElement candidate && candidate.Name == field)
            {
                element = candidate;
                break;
            }
        }
        if (element == null)
            throw new InvalidOperationException("the serialized document has no " + field + " element");
        element.InnerText = text;
        return Written(root);
    }

    static Reply Send(HttpClient client, uint port, string to, string body, bool shard)
    {
        using var request = new HttpRequestMessage(HttpMethod.Post, "http://127.0.0.1:" + port + to);
        request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
        if (shard)
            request.Headers.TryAddWithoutValidation("X-SecondLife-Shard", "fixture");
        using var response = client.Send(request);
        byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
        return new Reply((int)response.StatusCode, response.Content.Headers.ContentType?.ToString() ?? "", reply);
    }

    /// The principals a request is about, read from its form so a snapshot can
    /// be scoped to them instead of copying the whole table into every step. An
    /// empty result means the step names no principal and records no rows.
    static string[] About(string body)
    {
        foreach (string name in new[] { "ToAgentID", "PrincipalID", "UserID" })
        {
            foreach (string pair in body.Split('&'))
            {
                int at = pair.IndexOf('=');
                // String comparison in C# is ordinal, which is what the form
                // keys are.
                if (at < 0 || pair[..at] != name)
                    continue;
                string value = Uri.UnescapeDataString(pair[(at + 1)..]);
                return Guid.TryParse(value, out Guid id) ? new[] { id.ToString() } : Array.Empty<string>();
            }
        }
        return Array.Empty<string>();
    }

    /// `scope` is null for the whole table, otherwise the principals to read.
    static JsonArray Snapshot(IOfflineIMData plugin, string[] scope)
    {
        var seen = new List<string[]>();
        foreach (string field in new[] { "PrincipalID", "FromID" })
        {
            foreach (string principal in scope ?? Principals)
            {
                OfflineIMData[] rows = plugin.Get(field, principal);
                if (rows == null)
                    continue;
                foreach (OfflineIMData row in rows)
                {
                    string message = null;
                    if (row.Data != null)
                        row.Data.TryGetValue("Message", out message);
                    seen.Add(new[] { field, row.PrincipalID.ToString(), row.FromID.ToString(), message ?? "" });
                }
            }
        }
        var ordered = seen.Distinct()
            .OrderBy(entry => entry[0], StringComparer.Ordinal)
            .ThenBy(entry => entry[1], StringComparer.Ordinal)
            .ThenBy(entry => entry[2], StringComparer.Ordinal)
            .ThenBy(entry => entry[3], StringComparer.Ordinal);
        var array = new JsonArray();
        foreach (string[] entry in ordered)
        {
            array.Add(new JsonObject
            {
                ["field"] = entry[0],
                ["principal"] = entry[1],
                ["from"] = entry[2],
                ["message"] = entry[3],
            });
        }
        return array;
    }

    static string Form(params (string Name, string Value)[] fields)
    {
        var builder = new StringBuilder("METHOD=STORE");
        foreach ((string name, string value) in fields)
            builder.Append('&').Append(name).Append('=').Append(Uri.EscapeDataString(value));
        return builder.ToString();
    }

    static string Reason(string xml)
    {
        int at = xml.IndexOf("<REASON>", StringComparison.Ordinal);
        if (at < 0)
            return "";
        int end = xml.IndexOf("</REASON>", at, StringComparison.Ordinal);
        return end < 0 ? "" : xml[(at + "<REASON>".Length)..end];
    }

    static string Aged(int days) =>
        DateTime.UtcNow.AddDays(-days).ToString("yyyy-MM-dd HH:mm:ss");

    static ushort FreePort()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        int port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        return (ushort)port;
    }

    static void TryDelete(string file)
    {
        try { File.Delete(file); } catch (IOException) { }
    }
}