// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The pinned OfflineIMServiceRobustConnector on a real loopback BaseHttpServer,
// over the pinned SQLite, MySQL and PostgreSQL im_offline stores. Every reply is
// recorded as its raw bytes. TMStamp is a database clock and is not recorded; the
// row set and the stored Message text are.

using System.Data.SQLite;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Xml;
using System.Xml.Serialization;
using MySqlConnector;
using Nini.Config;
using Npgsql;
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
    const string Twice = "f0f0f0f0-f0f0-4f0f-8f0f-f0f0f0f0f0f0";
    const string Angled = "a2a2a2a2-a2a2-4a2a-8a2a-a2a2a2a2a2a2";
    const string UnknownAxis = "d4d4d4d4-d4d4-4d4d-8d4d-d4d4d4d4d4d4";

    // Every principal a step seeds or stores to, so a reader can reproduce the
    // row snapshots: `Snapshot` walks this list for both identifier columns.
    static readonly string[] Principals =
    {
        Sender, Recipient, Other, Third, Capped, Bucketed, OddHex, OddLength, Placed,
        Wrapping, Grouped, Offered, Inventory, Object, Reordered, Unknown, Doubled, Sparse,
        Twice, Angled, UnknownAxis,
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

    public static int Run(string action, string pin, uint port, string path, string mode)
    {
        string backend = mode == "service-mysql" ? "mysql" : mode == "service-postgres" ? "postgres" : "sqlite";
        string file = Path.GetTempFileName();
        string ado = backend switch
        {
            "sqlite" => "Data Source=" + file + ";Version=3;Pooling=False;",
            "mysql" => Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_ADO_MYSQL") ?? "",
            "postgres" => Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_ADO_POSTGRES") ?? "",
            _ => "",
        };
        if (ado.Length == 0)
            throw new InvalidOperationException("missing ADO connection for " + backend);
        if (backend != "sqlite")
            Clear(backend, ado);

        int cap = 3;
        var steps = new List<JsonObject>();

        // A store on this database, for the seeds, the counts and the expiry.
        IOfflineIMData plugin = Open(backend, ado, "im_offline");

        var ini = new IniConfigSource();
        var database = ini.AddConfig("DatabaseService");
        database.Set("StorageProvider", Provider(backend));
        // The connection the service opens. SQLiteGenericTableHandler keeps one
        // static connection per process and the plugin above already opened it,
        // so on SQLite this string is read and not used; MySQL and PostgreSQL
        // open their own and an absent one is a constructor failure the
        // connector's plugin load turns into "no storage interface".
        database.Set("ConnectionString", ado);
        ini.AddConfig("Messaging").Set("MaxOfflineIMs", cap.ToString());
        Record(ini, port, steps, plugin, backend, ado);

        // The default cap on a second listener. MaxOfflineIMs is read from
        // [Messaging] alone, so 25 is the pin's default when the key is absent.
        var plain = new IniConfigSource();
        var plainDatabase = plain.AddConfig("DatabaseService");
        plainDatabase.Set("StorageProvider", Provider(backend));
        plainDatabase.Set("ConnectionString", ado);
        const int defaultCap = 25;
        var results = new JsonArray();
        var bodies = new JsonArray();
        var replies = new JsonArray();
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
                replies.Add(Convert.ToHexStringLower(reply.Bytes));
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
            // The bodies and the replies, so a reader can send the same 26
            // stores to its own default-cap service and compare every byte.
            ["bodies"] = bodies,
            ["replies"] = replies,
            ["results"] = results,
            ["stored"] = stored,
            ["reason"] = reason,
            ["count"] = plugin.GetCount("PrincipalID", Capped),
            ["rows"] = Snapshot(plugin),
        });

        // `principals` is the set the row snapshots query, so the Rust replay of
        // this fixture asks the same questions in the same order. `messages` is
        // the text every row's `message` index refers to.
        var messages = new JsonArray();
        foreach (string text in StoredTexts)
            messages.Add(text);
        var json = JsonSerializer.Serialize(
            new
            {
                pin,
                backend,
                realm = "im_offline",
                cap,
                default_cap = defaultCap,
                principals = Principals,
                messages,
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
        if (backend == "sqlite")
            TryDelete(file);
        Console.WriteLine("offlineim: " + steps.Count + " steps match on " + backend);
        return 0;
    }

    static void Record(
        IConfigSource config,
        uint port,
        List<JsonObject> steps,
        IOfflineIMData plugin,
        string backend,
        string ado)
    {
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        new OpenSim.OfflineIM.OfflineIMServiceRobustConnector(config, server, string.Empty);
        server.Start(false, false);
        try
        {
            using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(10) };

            // A step whose row set did not move adds a copy of every stored
            // message without adding an observation, so it records nothing and
            // the reader sees only the steps where the set changed.
            JsonArray seen = null;
            JsonArray Changed()
            {
                JsonArray now = Snapshot(plugin);
                if (seen != null && JsonNode.DeepEquals(seen, now))
                    return null;
                seen = now;
                return now;
            }

            void Rows(JsonObject step, JsonArray snapshot)
            {
                if (snapshot != null)
                    step["rows"] = snapshot;
            }

            void Post(string label, string body, bool shard = false, string to = "/offlineim", bool watch = false)
            {
                Trace("post " + label);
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
                    Rows(step, Changed());
                steps.Add(step);
            }

            // `days` is the age of the row's TMStamp, recorded instead of the
            // stamp itself: both sides compute their own "now", and the expiry
            // compares the two at fourteen days.
            void Seed(string label, string principal, string from, string message, int? days)
            {
                Trace("seed " + label);
                var data = new Dictionary<string, string> { ["Message"] = message };
                bool stored = plugin.Store(new OfflineIMData
                {
                    PrincipalID = UUID.Parse(principal),
                    FromID = UUID.Parse(from),
                    Data = data,
                });
                // The age is set after the store and not through the data
                // dictionary: `PGSQLManager.CreateParameterValue` casts a
                // `timestamp` column's value to `DateTime`, and
                // `OfflineIMData.Data` is a `Dictionary<string, string>`, so a
                // stamp written through `Store` throws on PostgreSQL. The
                // statement is the one the Rust replay runs, on every backend,
                // so both sides age the row the same way.
                if (days is int age)
                    Age(backend, ado, principal, from, message, age);
                var step = new JsonObject
                {
                    ["op"] = "seed",
                    ["label"] = label,
                    // What was written, so a reader can seed the same row into
                    // its own store and compare the snapshots below.
                    ["principal"] = principal,
                    ["from"] = from,
                    ["message"] = message,
                    ["stored"] = stored,
                };
                if (days is int recorded)
                    step["days"] = recorded;
                Rows(step, Changed());
                steps.Add(step);
            }

            void Count(string label, string principal)
            {
                Trace("count " + label);
                var step = new JsonObject
                {
                    ["op"] = "count",
                    ["label"] = label,
                    ["principal"] = principal,
                    ["count"] = plugin.GetCount("PrincipalID", principal),
                };
                Rows(step, Changed());
                steps.Add(step);
            }

            void DeleteOld(string label)
            {
                Trace("deleteold " + label);
                plugin.DeleteOld();
                var step = new JsonObject
                {
                    ["op"] = "deleteold",
                    ["label"] = label,
                };
                Rows(step, Changed());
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
            // The same sender twice to one recipient. MySQL's and SQLite's
            // migration keys ID alone, so REPLACE INTO adds a second row; only
            // PostgreSQL's update-then-insert collapses the pair (TB260).
            Post("store same sender first", Store(Sender, "Sender", Twice, MessageFromAgent, false, "once", "", "0,0,0"), watch: true);
            Post("store same sender again", Store(Sender, "Sender", Twice, MessageFromAgent, false, "twice", "", "0,0,0"), watch: true);
            Count("count same sender", Twice);
            // The position form a C# region really sends: Vector3.ToString(),
            // which is not the comma form a hand-built request uses.
            Post("store angled position", Store(Other, "Sender", Angled, MessageFromAgent, false, "angled", "", "<1.5, -2.25, 3>"), watch: true);
            Post("get angled", "METHOD=GET&PrincipalID=" + Angled, watch: true);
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

            // What the pinned deserializer accepts in a stored Message: another
            // element order, an element it does not know, a field twice, and a
            // document that names only one field.
            Seed("seed reordered", Reordered, Sender, ReorderedXml(), null);
            Post("get reordered", "METHOD=GET&PrincipalID=" + Reordered, watch: true);
            Seed("seed unknown element", Unknown, Sender, UnknownXml(), null);
            Post("get unknown element", "METHOD=GET&PrincipalID=" + Unknown, watch: true);
            Seed("seed unknown axis", UnknownAxis, Sender, UnknownAxisXml(), null);
            Post("get unknown axis", "METHOD=GET&PrincipalID=" + UnknownAxis, watch: true);
            Seed("seed doubled element", Doubled, Sender, DoubledXml(), null);
            Post("get doubled element", "METHOD=GET&PrincipalID=" + Doubled, watch: true);
            Seed("seed sparse element", Sparse, Sender, SparseXml(), null);
            Post("get sparse element", "METHOD=GET&PrincipalID=" + Sparse, watch: true);

            // A stored Message the serializer cannot read, and the two-week expiry.
            Seed("seed unreadable message", Other, Sender, "<GridInstantMessage", null);
            Post("get unreadable", "METHOD=GET&PrincipalID=" + Other, watch: true);
            // The aged row's sender is the one the two below do not use. On
            // PostgreSQL an update matches the two identifiers alone (TB260), so a
            // seed that shares both with another collapses into it and the expiry
            // would have no aged row left to remove there. The other two keep one
            // recipient and one sender between them, which is the collapse the
            // store records, and each carries an age of its own: the three share a
            // recipient, so an update that matched the identifiers alone would age
            // all three and leave none past the fourteen days.
            Seed("seed old row", Third, Twice, "old", 15);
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

            // The connector is registered on one path, `base("POST", "/offlineim")`
            // at OfflineIMServiceRobustConnector.cs 73, and BaseHttpServer reaches
            // it through `BaseRequestHandler.CheckParam`, which is
            // `path.StartsWith(Path)` (BaseRequestHandler.cs 86). Ferroan's router
            // serves the connector's own path and the paths under it, and matches
            // an unrelated path exactly as every other Ferroan route is matched;
            // the three steps that measured the server's string-prefix match for
            // `/offlineimfoo` and its default answer for `/noface` and `/` are not
            // part of this row and are recorded in docs/found/Q32.md instead.
            Post("trailing slash", Store(Other, "Sender", Third, MessageFromAgent, false, "slash", "", "0,0,0"), to: "/offlineim/", watch: true);
            Post("sub path", Store(Other, "Sender", Third, MessageFromAgent, false, "sub", "", "0,0,0"), to: "/offlineim/extra", watch: true);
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

    static string Written(XmlDocument xml)
    {
        using var stream = new MemoryStream();
        using (XmlWriter writer = Writer(stream))
        {
            xml.Save(writer);
            writer.Flush();
        }
        return OpenSim.Framework.Util.UTF8NoBomEncoding.GetString(stream.ToArray());
    }

    // Each builder below edits a parsed document in place and saves it again: an
    // XmlDocument refuses a node from another document, so re-parenting a root
    // into a fresh one is not available.
    static XmlDocument Load(string document)
    {
        var xml = new XmlDocument();
        xml.LoadXml(document);
        return xml;
    }

    /// The serializer's elements in the reverse of the order it writes them.
    static string ReorderedXml()
    {
        XmlDocument xml = Load(Serialize("reordered"));
        XmlElement root = xml.DocumentElement;
        var children = root.ChildNodes.Cast<XmlNode>().ToList();
        foreach (XmlNode child in children)
            root.RemoveChild(child);
        for (int i = children.Count - 1; i >= 0; i--)
            root.AppendChild(children[i]);
        return Written(xml);
    }

    /// An element the pinned class has no member for.
    static string UnknownXml()
    {
        XmlDocument xml = Load(Serialize("unknown"));
        XmlElement root = xml.DocumentElement;
        XmlElement extra = xml.CreateElement("Extra");
        extra.InnerText = "not a member";
        root.AppendChild(extra);
        return Written(xml);
    }

    /// An element inside `Position` that the pinned struct has no member for.
    /// The rule for a top-level unknown element does not cover it: the
    /// serializer reads `Position` as one complex type with three known
    /// children, and what it does with a fourth is recorded rather than assumed.
    static string UnknownAxisXml()
    {
        XmlDocument xml = Load(Serialize("unknown axis"));
        XmlElement root = xml.DocumentElement;
        XmlElement position = null;
        foreach (XmlNode child in root.ChildNodes)
        {
            if (child is XmlElement element && element.Name == "Position")
            {
                position = element;
                break;
            }
        }
        if (position == null)
            throw new InvalidOperationException("the serialized document has no Position element");
        XmlElement extra = xml.CreateElement("Extra");
        extra.InnerText = "not an axis";
        position.AppendChild(extra);
        return Written(xml);
    }

    /// One member twice, the second with a different value, so which one wins
    /// is recorded rather than assumed.
    static string DoubledXml()
    {
        XmlDocument xml = Load(Serialize("doubled"));
        XmlElement root = xml.DocumentElement;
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
        return Written(xml);
    }

    /// One member and nothing else.
    static string SparseXml() =>
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>"
        + "<GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\""
        + " xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">"
        + "<message>sparse</message>"
        + "</GridInstantMessage>";

    static void Trace(string text)
    {
        Console.Error.WriteLine(text);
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

    // The stored texts the row snapshots refer to, written once at the top of
    // the fixture. A row carries the index, so a message that several steps
    // observe is recorded once and the fixture stays a digest plus the literal
    // cases rather than a dump of the same XML on every step.
    static readonly List<string> StoredTexts = new();
    static readonly Dictionary<string, int> StoredAt = new();

    static int StoredIndexOf(string message)
    {
        if (StoredAt.TryGetValue(message, out int at))
            return at;
        StoredAt[message] = StoredTexts.Count;
        StoredTexts.Add(message);
        return StoredTexts.Count - 1;
    }

    static JsonArray Snapshot(IOfflineIMData plugin)
    {
        var seen = new List<string[]>();
        foreach (string field in new[] { "PrincipalID", "FromID" })
        {
            foreach (string principal in Principals)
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
                ["message"] = StoredIndexOf(entry[3]),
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

    /// Age one stored row's `TMStamp` by `days`, in each dialect. These are the
    /// three statements the Rust replay runs, so a row is old by the same amount
    /// on both sides and the fixture records the age and not the stamp: each side
    /// compares its own now against the two-week expiry. The stored text is part
    /// of the match as well as the two identifiers, so an update ages the one row
    /// its seed wrote and not a later row that shares its recipient and sender.
    static void Age(string backend, string ado, string principal, string from, string message, int days)
    {
        switch (backend)
        {
            case "mysql":
            {
                using var db = new MySqlConnection(ado);
                db.Open();
                using var sql = new MySqlCommand(
                    "UPDATE im_offline SET TMStamp = DATE_SUB(NOW(), INTERVAL @d DAY) " +
                    "WHERE PrincipalID = @p AND FromID = @f AND Message = @m",
                    db);
                sql.Parameters.AddWithValue("d", days);
                sql.Parameters.AddWithValue("p", principal);
                sql.Parameters.AddWithValue("f", from);
                sql.Parameters.AddWithValue("m", message);
                sql.ExecuteNonQuery();
                return;
            }
            case "postgres":
            {
                using var pg = new NpgsqlConnection(ado);
                pg.Open();
                using var sql = new NpgsqlCommand(
                    "UPDATE im_offline SET \"TMStamp\" = CURRENT_TIMESTAMP - make_interval(days => @d) " +
                    "WHERE \"PrincipalID\" = @p AND \"FromID\" = @f AND \"Message\" = @m",
                    pg);
                sql.Parameters.AddWithValue("d", days);
                sql.Parameters.AddWithValue("p", Guid.Parse(principal));
                sql.Parameters.AddWithValue("f", Guid.Parse(from));
                sql.Parameters.AddWithValue("m", message);
                sql.ExecuteNonQuery();
                return;
            }
        }
        using var lite = new SQLiteConnection(ado);
        lite.Open();
        using var text = new SQLiteCommand(
            "UPDATE im_offline SET TMStamp = datetime('now', @d) " +
            "WHERE PrincipalID = @p AND FromID = @f AND Message = @m",
            lite);
        text.Parameters.AddWithValue("d", "-" + days.ToString() + " days");
        text.Parameters.AddWithValue("p", principal);
        text.Parameters.AddWithValue("f", from);
        text.Parameters.AddWithValue("m", message);
        text.ExecuteNonQuery();
    }

    static ushort FreePort()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        int port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        return (ushort)port;
    }

    static string Provider(string backend) => backend switch
    {
        "sqlite" => typeof(OpenSim.Data.SQLite.SQLiteOfflineIMData).Assembly.Location,
        "mysql" => typeof(OpenSim.Data.MySQL.MySQLOfflineIMData).Assembly.Location,
        _ => typeof(OpenSim.Data.PGSQL.PGSQLOfflineIMData).Assembly.Location,
    };

    static IOfflineIMData Open(string backend, string ado, string realm) => backend switch
    {
        "sqlite" => new OpenSim.Data.SQLite.SQLiteOfflineIMData(ado, realm),
        "mysql" => new OpenSim.Data.MySQL.MySQLOfflineIMData(ado, realm),
        _ => new OpenSim.Data.PGSQL.PGSQLOfflineIMData(ado, realm),
    };

    static void Clear(string backend, string ado)
    {
        if (backend == "mysql")
        {
            using var db = new MySqlConnection(ado);
            db.Open();
            var names = new List<string>();
            using var cmd = new MySqlCommand("", db);
            for (int i = 0; i < Principals.Length; i++)
            {
                names.Add("@p" + i.ToString());
                cmd.Parameters.AddWithValue("p" + i.ToString(), Principals[i]);
            }
            string list = string.Join(",", names);
            cmd.CommandText =
                "DELETE FROM im_offline WHERE PrincipalID IN (" + list + ") OR FromID IN (" + list + ")";
            try { cmd.ExecuteNonQuery(); } catch (MySqlException) { }
            return;
        }
        using var pg = new NpgsqlConnection(ado);
        pg.Open();
        using var drop = new NpgsqlCommand(
            "DELETE FROM im_offline WHERE \"PrincipalID\" = ANY(@p) OR \"FromID\" = ANY(@p)", pg);
        drop.Parameters.AddWithValue("p", Principals.Select(Guid.Parse).ToArray());
        try { drop.ExecuteNonQuery(); } catch (PostgresException) { }
    }

    static void TryDelete(string file)
    {
        try { File.Delete(file); } catch (IOException) { }
    }
}