// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Xml;
using Nini.Config;
using Nwc.XmlRpc;
using OpenMetaverse;
using OpenSim.ApplicationPlugins.RemoteController;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

/// <summary>
/// The remote-admin listener and auth fixtures for P5.74 (Q688), recorded from
/// the pinned C# and not from any Ferroan code.
///
/// Four recordings, all from the pin's checkout: the compiled assemblies from
/// the root the <c>FerroanRef</c> property names, the source readings from the
/// root the environment names, which <c>Main</c> verifies is a clean checkout
/// at the revision the fixtures record before any reading is lifted:
///
/// <c>auth.json</c> runs the plugin's own <c>InvokeXmlRpcMethod</c>
/// (<c>RemoteAdminPlugin.cs</c> 215-242), which is the only place the password
/// and the address list are tested (<c>FailIfRemoteAdminNotAllowed</c> 244-259,
/// <c>CheckStringParameters</c> 2431-2446). The plugin is never constructed:
/// its constructor needs a whole <c>IOpenSimBase</c>, and none of the three
/// methods reads one. Each case gets an uninitialised instance, the two private
/// fields the checks read, and the pinned reply serialized exactly as
/// <c>BaseHttpServer.HandleXmlRpcRequests</c> serializes it (1272-1283).
///
/// <c>http.json</c> starts the pinned <c>BaseHttpServer</c> on a loopback port,
/// registers a handler through <c>AddXmlRPCHandler</c> and posts real requests
/// to it, so the dispatch, the faults, the status codes, the content type and
/// the connection policy come from the pinned server and not from a reading of
/// it.
///
/// <c>methods.json</c> is the two-way cross-read of the registered name table:
/// the names are lifted out of the pinned <c>RemoteAdminPlugin.cs</c> source in
/// the order the plugin adds them, because the table is a local of
/// <c>Initialise</c> and cannot be read from a running instance.
///
/// <c>ini.json</c> reads the shipped <c>RegionServerDefaults.ini</c> with the
/// pin's own Nini, and probes Nini's <c>GetBoolean</c>, <c>GetInt</c> and
/// <c>GetString</c> so the config reader Ferroan writes is checked against the
/// reader the pin uses rather than against a guess. It also records the address
/// list <c>Initialise</c> builds at 102-115 from those <c>GetString</c> values,
/// through the pin's own <c>Util.SplitCommaArray</c>.
///
/// A reply's struct members are written in ordinal key order. A <c>Hashtable</c>
/// of strings enumerates in a per-process order because .NET randomises string
/// hashes, so the pin's own member order is not reproducible between runs;
/// <see cref="Ordered"/> makes the order the fixture records, as
/// <c>tools/login-oracle</c> does for the same reason. Ferroan writes ordinal
/// order to match.
/// </summary>
static class Program
{
    /// <summary>The method names the fixture registers, in the plugin's order.</summary>
    const string FixtureMethod = "admin_broadcast";

    static int Main(string[] args)
    {
        var writing = false;
        var revision = "";
        var fixtures = "";
        for (var i = 0; i < args.Length; i++)
        {
            if (args[i] == "generate")
                writing = true;
            else if (args[i] == "verify")
                writing = false;
            else if (args[i] == "--revision" && i + 1 < args.Length)
                revision = args[++i];
            else if (!args[i].StartsWith("--"))
                fixtures = args[i];
        }
        if (fixtures.Length == 0 || revision.Length == 0)
        {
            Console.Error.WriteLine("usage: RemoteAdminOracle generate|verify <dir> --revision <sha>");
            return 2;
        }
        if (!Directory.Exists(fixtures))
            Directory.CreateDirectory(fixtures);

        var root = ReferenceRoot();
        if (root.Length == 0)
        {
            Console.Error.WriteLine("remote-admin: pass the checkout root as FERROAN_REMOTE_ADMIN_REF");
            return 2;
        }

        // One revision for both halves of the fixture. The build compiles the
        // pin from the root the FerroanRef property names — the xtask passes
        // the scratch clone it prepared — while the name table and the shipped
        // ini below are lifted from the root the environment names. The two
        // need not be the same directory, but they must be at the same
        // revision, or a fixture would carry one revision's readings under
        // another revision's name with nothing to show it; this check is what
        // makes that mismatch impossible to record silently (Q688's
        // self-review, the root-resolution family ObjectSayOracle already
        // closed).
        var checkout = Path.Combine(root, "OpenSim-Tranquillity");
        var head = Git(checkout, "rev-parse", "HEAD");
        if (head is null)
        {
            Console.Error.WriteLine($"remote-admin: {checkout} is not a readable git checkout");
            return 1;
        }
        if (!string.Equals(head, revision, StringComparison.Ordinal))
        {
            Console.Error.WriteLine(
                $"remote-admin: {checkout} is at {head}, the fixtures record {revision} — point FERROAN_REMOTE_ADMIN_REF or FERROAN_REF at the pin the build used");
            return 1;
        }
        var status = Git(checkout, "status", "--porcelain");
        if (status is not null && status.Length != 0)
        {
            Console.Error.WriteLine(
                $"remote-admin: {checkout} is dirty, and the name table and the ini reading come from its files as they are");
            return 1;
        }

        var outputs = new SortedDictionary<string, byte[]>(StringComparer.Ordinal)
        {
            ["agents.json"] = Json(AgentCases(revision)),
            ["auth.json"] = Json(AuthCases(revision)),
            ["http.json"] = Json(HttpCases(revision)),
            ["methods.json"] = Json(MethodCases(root, revision)),
            ["ini.json"] = Json(InICases(root, revision)),
        };
        var failed = false;
        foreach (var (name, bytes) in outputs)
        {
            var path = Path.Combine(fixtures, name);
            if (writing)
            {
                File.WriteAllBytes(path, bytes);
                Console.WriteLine($"remote-admin: wrote {path}");
            }
            else if (!File.Exists(path) || !File.ReadAllBytes(path).AsSpan().SequenceEqual(bytes))
            {
                Console.Error.WriteLine($"remote-admin: {name} does not match the pinned C#");
                failed = true;
            }
        }
        return failed ? 1 : 0;
    }

    /// <summary>
    /// Where the pinned checkout is for the source readings: the environment
    /// variable, first <c>FERROAN_REMOTE_ADMIN_REF</c> then <c>FERROAN_REF</c>,
    /// naming a directory that holds <c>OpenSim-Tranquillity</c>. The build's
    /// root is the <c>FerroanRef</c> property, which the xtask sets to the
    /// scratch clone it prepared; <c>Main</c> requires the two roots to be at
    /// the same revision before any reading is recorded.
    /// </summary>
    static string ReferenceRoot()
    {
        foreach (var name in new[] { "FERROAN_REMOTE_ADMIN_REF", "FERROAN_REF" })
        {
            var value = Environment.GetEnvironmentVariable(name);
            if (!string.IsNullOrEmpty(value) && Directory.Exists(Path.Combine(value, "OpenSim-Tranquillity")))
                return Path.GetFullPath(value);
        }
        return "";
    }

    /// <summary>
    /// Runs git in the checkout and returns its trimmed stdout, or null when
    /// git failed — the failure's stderr reaches the console. The shape is
    /// <c>tools/event-queue-oracle</c>'s helper minus its exit: the caller
    /// decides the message and the code.
    /// </summary>
    static string Git(string checkout, params string[] gitArgs)
    {
        var start = new ProcessStartInfo("git")
        {
            WorkingDirectory = checkout,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        start.ArgumentList.Add("-C");
        start.ArgumentList.Add(checkout);
        foreach (string arg in gitArgs)
            start.ArgumentList.Add(arg);
        using Process process = Process.Start(start);
        string output = process.StandardOutput.ReadToEnd().Trim();
        process.WaitForExit();
        if (process.ExitCode != 0)
        {
            Console.Error.WriteLine(process.StandardError.ReadToEnd());
            return null;
        }
        return output;
    }

    static byte[] Json(JsonNode node) => Encoding.UTF8.GetBytes(node.ToJsonString(new System.Text.Json.JsonSerializerOptions { WriteIndented = true }) + "\n");

    // ---------------------------------------------------------------- auth

    /// <summary>One configured password, one address list, one request, one reply.</summary>
    sealed class AuthCase
    {
        public string Label;
        public string ConfiguredPassword;
        public string[] AccessIps;
        public string CallerAddress = "127.0.0.1";
        public byte[] Body;
    }

    static JsonNode AuthCases(string revision)
    {
        var root = new JsonObject { ["revision"] = revision };
        var cases = new JsonArray();
        foreach (var test in AuthCaseList())
        {
            var plugin = Plugin(test.ConfiguredPassword, test.AccessIps);
            var request = Parse(test.Body);
            // BaseHttpServer.HandleXmlRpcRequests 1216-1220 hands the handler the
            // caller, the URL and the forwarded-for header as Params 1 to 3.
            var caller = new IPEndPoint(IPAddress.Parse(test.CallerAddress), 50000);
            request.Params.Add(caller);
            request.Params.Add(new Uri("http://192.0.2.1:9000/"));
            request.Params.Add(null);

            var ran = new[] { false };
            var reply = Invoke(plugin, request, caller, ran);
            var bytes = Serialize(reply);

            var entry = new JsonObject
            {
                ["label"] = test.Label,
                ["configured_password"] = test.ConfiguredPassword,
                ["access_ip_addresses"] = new JsonArray(test.AccessIps.Select(ip => (JsonNode)ip).ToArray()),
                ["caller"] = test.CallerAddress,
                ["request"] = Encoding.UTF8.GetString(test.Body),
                ["body_ran"] = ran[0],
                ["reply_hex"] = Convert.ToHexStringLower(bytes),
                ["reply"] = Encoding.UTF8.GetString(bytes),
                ["reply_members"] = Members(reply),
            };
            cases.Add(entry);
        }
        root["cases"] = cases;
        return root;
    }

    static IEnumerable<AuthCase> AuthCaseList()
    {
        const string good = "s3cret-pass";

        yield return new AuthCase
        {
            Label = "password matches and no address list is configured",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = Call(FixtureMethod, ("password", good), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "wrong password",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = Call(FixtureMethod, ("password", "not-the-password"), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the caller is not in the address list",
            ConfiguredPassword = good,
            AccessIps = ["192.0.2.7"],
            Body = Call(FixtureMethod, ("password", good), ("message", "hello")),
        };
        yield return new AuthCase
        {
            // FailIfRemoteAdminNotAllowed tests the address list at 246 and the
            // password at 253, so a caller that fails both receives the address's
            // failure. No other case fails both, and one that checked the password
            // first would match every recording without it.
            Label = "the caller is not in the address list and the password is wrong too",
            ConfiguredPassword = good,
            AccessIps = ["192.0.2.7"],
            Body = Call(FixtureMethod, ("password", "not-the-password"), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the address list admits the caller and the password is wrong",
            ConfiguredPassword = good,
            AccessIps = ["127.0.0.1", "192.0.2.7"],
            Body = Call(FixtureMethod, ("password", "not-the-password"), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the address list is empty and the caller is refused by nothing",
            ConfiguredPassword = good,
            AccessIps = [],
            CallerAddress = "203.0.113.9",
            Body = Call(FixtureMethod, ("password", good), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the password key is missing",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = Call(FixtureMethod, ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the password is empty",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = Call(FixtureMethod, ("password", "")),
        };
        yield return new AuthCase
        {
            Label = "no password is configured and any non-empty one is accepted (TB226)",
            ConfiguredPassword = "",
            AccessIps = [],
            Body = Call(FixtureMethod, ("password", "anything-at-all"), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "no password is configured and the request carries none",
            ConfiguredPassword = "",
            AccessIps = [],
            Body = Call(FixtureMethod, ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the shipped password word is configured and the request carries it",
            ConfiguredPassword = "unknown",
            AccessIps = [],
            Body = Call(FixtureMethod, ("password", "unknown"), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the shipped password word is configured and the request carries another",
            ConfiguredPassword = "unknown",
            AccessIps = [],
            Body = Call(FixtureMethod, ("password", "s3cret-pass"), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the address list holds one entry and the caller matches it exactly",
            ConfiguredPassword = good,
            AccessIps = ["127.0.0.1"],
            Body = Call(FixtureMethod, ("password", good), ("message", "hello")),
        };
        // 228 compares `remoteClient.Address.ToString()`. The form .NET
        // prints for an IPv4-mapped IPv6 address is recorded, not read: a
        // probe against the oracle's own runtime prints `::ffff:127.0.0.1`
        // — the IPv6 form, `IsIPv4MappedToIPv6` notwithstanding — so the
        // IPv4-written list entry below misses and the not-authorized
        // rejection is the pin's answer. A comparison that mapped the caller
        // to IPv4 first would accept where the pin refuses.
        yield return new AuthCase
        {
            Label = "an IPv4-mapped IPv6 caller is compared as the pin's ToString prints it",
            ConfiguredPassword = good,
            AccessIps = ["127.0.0.1"],
            CallerAddress = "::ffff:127.0.0.1",
            Body = Call(FixtureMethod, ("password", good), ("message", "hello")),
        };
        // The membership check reads the field as written: with the entry
        // spaced and untrimmed — a state only a reflection-set field can
        // hold, because the construction at 102-115 trims every split part
        // and so does Ferroan's reader — the caller is refused. The case
        // records the check's boundary on a raw field, not a listener a
        // region can present; the reader side of the seam is covered by
        // `a_spaced_entry_reaches_the_listener_trimmed` in `config.rs`.
        yield return new AuthCase
        {
            Label = "the address list holds a raw spaced entry the membership check compares as written",
            ConfiguredPassword = good,
            AccessIps = [" 127.0.0.1 "],
            Body = Call(FixtureMethod, ("password", good), ("message", "hello")),
        };
        yield return new AuthCase
        {
            Label = "the password is an integer, not a string",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = IntCall(FixtureMethod, 7),
        };
        yield return new AuthCase
        {
            Label = "the request carries no parameter at all",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = "<methodCall><methodName>admin_broadcast</methodName></methodCall>"u8.ToArray(),
        };
        yield return new AuthCase
        {
            Label = "the first parameter is not a struct",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = "<methodCall><methodName>admin_broadcast</methodName><params><param><value><string>plain</string></value></param></params></methodCall>"u8.ToArray(),
        };

        // The cast at 224 succeeds on a null Hashtable, so the throw comes from
        // inside CheckStringParameters instead, and the reply carries only the
        // two members the catch at 232-239 writes.
        yield return new AuthCase
        {
            Label = "the first parameter is nil",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = "<methodCall><methodName>admin_broadcast</methodName><params><param><value><nil/></value></param></params></methodCall>"u8.ToArray(),
        };

        // What a `<nil/>` member becomes in the `Hashtable` the cast at 224
        // produces is decided by `XmlRpcRequestDeserializer`, which is in
        // `Library/xmlrpc.dll` and whose source is not in the checkout, so it is
        // recorded rather than read. `(string)null` does not throw at 228, and
        // `CheckStringParameters` tests `Contains` at 2435 before
        // `IsNullOrEmpty` at 2440, so the two readings of a nil member — a null
        // value under the key, or no key at all — give different messages.
        //
        // A repeated member name is deliberately not a case here. The pin's own
        // deserializer throws on it before `InvokeXmlRpcMethod` is reached, so
        // this method never answers it; the http cases below record what the
        // server answers instead.
        yield return new AuthCase
        {
            Label = "the password member is nil",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = RawCall(
                FixtureMethod,
                "<member><name>password</name><value><nil/></value></member>"
                + "<member><name>message</name><value><string>hello</string></value></member>"
            ),
        };

        // What a `<base64>` member becomes in the `Hashtable` the cast at 224
        // produces is decided by `XmlRpcRequestDeserializer`, whose source is
        // not in the checkout, so the recording says: the member arrives as the
        // decoded bytes of its text, and the cast at 2440 to `string` makes of
        // them what it makes of the integer member above. A reader that kept
        // the base64 text instead would answer `wrong password` here, a reply
        // no recording contains.
        yield return new AuthCase
        {
            Label = "the password member is base64, which the deserializer decodes to bytes",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = RawCall(
                FixtureMethod,
                "<member><name>password</name><value><base64>" + B64("not-the-password") + "</base64></value></member>"
                + "<member><name>message</name><value><string>hello</string></value></member>"
            ),
        };

        // The deserializer boxes a `<boolean>` member as a Boolean for 0 and 1
        // and keeps the raw text for every other integer, so a configured
        // password of " 2 " with its spaces is the member's own text and the
        // comparison passes. The word `true` is not this: the deserializer
        // throws on it, which `http.json` records.
        yield return new AuthCase
        {
            Label = "the password member is a boolean an integer other than 0 or 1, and its raw text is the password",
            ConfiguredPassword = " 2 ",
            AccessIps = [],
            Body = RawCall(
                FixtureMethod,
                "<member><name>password</name><value><boolean> 2 </boolean></value></member>"
                + "<member><name>message</name><value><string>hello</string></value></member>"
            ),
        };
    }

    /// <summary>
    /// A struct whose members are given as raw markup, for the cases a
    /// <c>(name, value)</c> pair cannot express: a member whose value is
    /// <c>&lt;nil/&gt;</c> rather than a string, and a member name that appears
    /// twice. <c>Call</c> writes <c>&lt;string&gt;</c> around every value and
    /// cannot produce either.
    /// </summary>
    static byte[] RawCall(string method, string members) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + method + "</methodName><params><param><value><struct>"
        + members + "</struct></value></param></params></methodCall>");

    /// <summary>The base64 text of <c>text</c>, which a <c>&lt;base64&gt;</c> member carries.</summary>
    static string B64(string text) => Convert.ToBase64String(Encoding.UTF8.GetBytes(text));

    /// <summary>
    /// An uninitialised plugin carrying the two fields the checks read. The
    /// constructor needs an <c>IOpenSimBase</c> and binds a server; neither is
    /// reachable here, and <c>InvokeXmlRpcMethod</c>,
    /// <c>FailIfRemoteAdminNotAllowed</c> and <c>CheckStringParameters</c> read
    /// only <c>m_requiredPassword</c>, <c>m_accessIP</c> and the static logger.
    /// </summary>
    static object Plugin(string password, string[] accessIps)
    {
        var type = typeof(RemoteAdminPlugin);
        var plugin = RuntimeHelpers.GetUninitializedObject(type);
        type.GetField("m_requiredPassword", BindingFlags.Instance | BindingFlags.NonPublic)
            .SetValue(plugin, password);
        type.GetField("m_accessIP", BindingFlags.Instance | BindingFlags.NonPublic)
            .SetValue(plugin, new HashSet<string>(accessIps));
        return plugin;
    }

    /// <summary>
    /// The bytes of the <c>faultString</c> member's text, which do not depend on
    /// the Hashtable order of the reply they sit in.
    /// </summary>
    static string FaultStringHex(byte[] reply)
    {
        const string marker = "<name>faultString</name><value><string>";
        string text = Encoding.UTF8.GetString(reply);
        int start = text.IndexOf(marker, StringComparison.Ordinal);
        if (start < 0)
            return "";
        start += marker.Length;
        int end = text.IndexOf("</string>", start, StringComparison.Ordinal);
        return end < 0 ? "" : Convert.ToHexStringLower(Encoding.UTF8.GetBytes(text.Substring(start, end - start)));
    }

    static XmlRpcRequest Parse(byte[] body)
    {
        using var reader = new StreamReader(new MemoryStream(body), Encoding.UTF8);
        return (XmlRpcRequest)new XmlRpcRequestDeserializer().Deserialize(reader);
    }

    /// <summary>
    /// <c>RemoteAdminPlugin.InvokeXmlRpcMethod</c> (215-242) with a body that
    /// records that it ran and adds one value, so a reply that reached the body
    /// is told from one that stopped at the checks.
    /// </summary>
    static XmlRpcResponse Invoke(object plugin, XmlRpcRequest request, IPEndPoint caller, bool[] ran)
    {
        var method = typeof(RemoteAdminPlugin).GetMethod(
            "InvokeXmlRpcMethod", BindingFlags.Instance | BindingFlags.NonPublic);
        if (method is null)
            throw new InvalidOperationException("InvokeXmlRpcMethod is not on RemoteAdminPlugin");
        Action<XmlRpcRequest, XmlRpcResponse, IPEndPoint> body = (_, response, _) =>
        {
            ran[0] = true;
            ((Hashtable)response.Value)["body_ran"] = true;
        };
        try
        {
            return (XmlRpcResponse)method.Invoke(plugin, [request, caller, body]);
        }
        catch (TargetInvocationException error) when (error.InnerException is not null)
        {
            // The method catches Exception around the checks, so anything that
            // reaches here is the logger or the cast itself. Record it as the
            // fixture's failure rather than guessing at a reply.
            throw error.InnerException;
        }
    }

    /// <summary>
    /// The reply's struct members as ordinal key/value pairs, in the order the
    /// serializer wrote them, for a recording that does not depend on the
    /// per-process hash order of a <c>Hashtable</c>.
    /// </summary>
    static JsonNode Members(XmlRpcResponse reply)
    {
        if (reply.IsFault)
        {
            var fault = new JsonArray();
            fault.Add(new JsonObject { ["fault"] = true, ["code"] = reply.FaultCode, ["string"] = reply.FaultString });
            return fault;
        }
        return reply.Value is IDictionary table ? MembersOf(table) : new JsonArray();
    }

    /// <summary>
    /// One member per entry, with the CLR type the plugin stored beside the
    /// value. The type is what decides the XML-RPC element the serializer
    /// writes, so a recording without it cannot say whether Ferroan wrote
    /// <c>boolean</c> or <c>i4</c> for the same answer.
    /// </summary>
    static JsonNode MembersOf(IDictionary table)
    {
        var node = new JsonArray();
        foreach (DictionaryEntry entry in table)
        {
            node.Add(new JsonObject
            {
                ["name"] = (string)entry.Key,
                ["type"] = entry.Value?.GetType().Name ?? "null",
                ["value"] = Value(entry.Value),
            });
        }
        return node;
    }

    static JsonNode Value(object value) => value switch
    {
        null => null,
        bool flag => flag ? 1 : 0,
        string text => text,
        int number => number,
        long number => number,
        double number => number,
        IDictionary table => MembersOf(table),
        ArrayList list => new JsonArray(list.Cast<object>().Select(Value).ToArray()),
        _ => value.ToString(),
    };

    // ---------------------------------------------------------------- http

    static JsonNode HttpCases(string revision)
    {
        var root = new JsonObject { ["revision"] = revision };
        var cases = new JsonArray();
        var port = FreePort();
        var plugin = Plugin("s3cret-pass", []);
        var server = new BaseHttpServer((uint)port) { ListenIPAddress = IPAddress.Loopback };
        // The plugin registers every method with keepAlive false (185, 192).
        server.AddXmlRPCHandler(FixtureMethod, (request, client) => Invoke(plugin, request, client, new[] { false }), false);
        server.Start(false, false);
        try
        {
            using var client = new HttpClient(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(10) };
            void Post(string label, string path, string contentType, byte[]? body, HttpMethod? method = null,
                string? contentEncoding = null, string encodingHeader = "Content-Encoding")
            {
                using var request = new HttpRequestMessage(method ?? HttpMethod.Post, "http://127.0.0.1:" + port + path);
                if (body is null)
                {
                    using var empty = client.Send(request);
                    byte[] bare = empty.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                    cases.Add(Record(label, (method ?? HttpMethod.Post).Method, path, contentType, [], empty, bare,
                        contentEncoding ?? "", encodingHeader));
                    return;
                }
                var content = new ByteArrayContent(body);
                if (contentType is not null)
                {
                    if (!content.Headers.TryAddWithoutValidation("Content-Type", contentType))
                        throw new InvalidOperationException("the client refused the Content-Type header");
                }
                // A content header belongs on the content: `HttpRequestHeaders`
                // refuses `Content-Encoding` and `TryAddWithoutValidation` then
                // returns false, which would silently record a request the pin
                // never saw the header on.
                if (contentEncoding is not null)
                {
                    if (!content.Headers.TryAddWithoutValidation(encodingHeader, contentEncoding))
                        throw new InvalidOperationException($"the client refused the {encodingHeader} header");
                }
                request.Content = content;
                using var response = client.Send(request);
                byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                // The reply's struct member order is the per-process hash order
                // of a Hashtable, so the raw bytes are not reproducible between
                // runs and are not recorded. What the dispatch decides is: the
                // status, the content type, the connection policy, the CORS
                // header, and the reply's contents read back as XML-RPC.
                cases.Add(Record(label, (method ?? HttpMethod.Post).Method, path, contentType, body, response, reply,
                    contentEncoding ?? "", encodingHeader));
            }

            // The reply's member order is the per-process hash order of a
            // Hashtable, so the whole reply is not reproducible. The fault
            // string is one member's own text and is: it carries the requested
            // method name, which a caller controls, so the writer's escaping of
            // it is the pin's escaping of caller-supplied text.
            JsonObject Record(string label, string method, string path, string contentType, byte[] body,
                HttpResponseMessage response, byte[] reply, string contentEncoding = "",
                string encodingHeader = "Content-Encoding") => new()
            {
                ["label"] = label,
                ["method"] = method,
                ["path"] = path,
                ["content_type"] = contentType ?? "",
                ["content_encoding"] = contentEncoding,
                ["encoding_header"] = contentEncoding.Length == 0 ? "" : encodingHeader,
                ["request_hex"] = Convert.ToHexStringLower(body),
                ["status"] = (int)response.StatusCode,
                ["reply_content_type"] = response.Content.Headers.ContentType?.ToString() ?? "",
                ["connection"] = string.Join(",", response.Headers.TryGetValues("Connection", out var values) ? values : []),
                ["access_control_allow_origin"] = string.Join(",", response.Headers.TryGetValues("Access-Control-Allow-Origin", out var origins) ? origins : []),
                ["reply_length"] = reply.Length,
                ["fault_string_hex"] = FaultStringHex(reply),
                ["reply"] = ParseReply(reply),
            };

            // HandleXmlRpcRequests 1155-1171 inflates a body whose Content-Encoding
            // says gzip before it deserializes, and answers 400 one the stream
            // refuses.
            byte[] Gzip(string text)
            {
                using var buffer = new MemoryStream();
                var bytes = Encoding.UTF8.GetBytes(text);
                using (var gzip = new System.IO.Compression.GZipStream(buffer,
                           System.IO.Compression.CompressionLevel.Optimal, true))
                {
                    gzip.Write(bytes, 0, bytes.Length);
                }
                return buffer.ToArray();
            }

            string Call(string password) =>
                "<methodCall><methodName>" + FixtureMethod + "</methodName><params><param><value><struct>"
                + "<member><name>password</name><value><string>" + password + "</string></value></member>"
                + "</struct></value></param></params></methodCall>";

            Post("a registered method with the right password", "/", "text/xml", Encoding.UTF8.GetBytes(Call("s3cret-pass")));
            Post("a registered method with the wrong password", "/", "text/xml", Encoding.UTF8.GetBytes(Call("nope")));
            Post("a method nobody registered", "/", "text/xml",
                Encoding.UTF8.GetBytes("<methodCall><methodName>admin_not_a_method</methodName><params><param><value><struct><member><name>password</name><value><string>s3cret-pass</string></value></member></struct></value></param></params></methodCall>"));
            Post("an empty body", "/", "text/xml", []);
            Post("a body that is not XML-RPC", "/", "text/xml", Encoding.UTF8.GetBytes("<html><body>no</body></html>"));
            Post("a body with no method name", "/", "text/xml", Encoding.UTF8.GetBytes("<methodCall><params/></methodCall>"));
            // The lookup at 1212 takes the deserializer's `MethodName` as it is,
            // and the fault at 1267 writes it back inside brackets, but the
            // deserializer is in `Library/xmlrpc.dll` and its source is not in
            // the checkout, so whether the name arrives trimmed is recorded
            // rather than read: a registered method posted padded answers the
            // body if it arrives trimmed and the not-found fault if it does
            // not, and the padded unregistered name carries the name's own
            // bytes in the fault string either way.
            Post("a registered method with a padded name", "/", "text/xml",
                RawCall(" " + FixtureMethod + " ",
                    "<member><name>password</name><value><string>s3cret-pass</string></value></member>"));
            Post("a method nobody registered with a padded name", "/", "text/xml",
                RawCall(" admin_not_a_method ",
                    "<member><name>password</name><value><string>s3cret-pass</string></value></member>"));
            // A repeated member name is not a value the pin keeps. Its own
            // deserializer builds the struct through `Hashtable.Insert` in add
            // mode and throws `ArgumentException: Item has already been added.
            // Key in dictionary: 'password'`, which the catch at 1176-1189 takes,
            // leaving the request null and the answer the 404 already set at 1137
            // — so `InvokeXmlRpcMethod` and the checks inside it are never
            // reached, which is why this is not an `auth.json` case. Both orders
            // are recorded because a caller cannot tell which member the server
            // would have kept, and a first-match scan and a last-match scan
            // disagree about one of them.
            Post("a struct with the password member twice, the right one first", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><string>s3cret-pass</string></value></member>"
                    + "<member><name>password</name><value><string>not-the-password</string></value></member>"));
            Post("a struct with the password member twice, the wrong one first", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><string>not-the-password</string></value></member>"
                    + "<member><name>password</name><value><string>s3cret-pass</string></value></member>"));
            // What a `<base64>` member becomes is decided by the pin's
            // deserializer, whose source is not in the checkout, so all four
            // outcomes are recorded rather than read: a member the deserializer
            // decodes reaches the plugin as bytes and takes the answer the cast
            // at 2440 and the catch at 232-239 write, one it refuses takes the
            // 404 path the repeated-member cases above record, and the
            // trailing-bits member separates a decoder that ignores non-zero
            // trailing bits from one that refuses them.
            Post("a base64 password member that decodes to bytes, not to text", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><base64>" + B64("not-the-password") + "</base64></value></member>"));
            Post("a base64 password member that is not base64", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><base64>not-valid!</base64></value></member>"));
            Post("a base64 password member with no padding", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><base64>aGk</base64></value></member>"));
            Post("a base64 password member whose trailing bits are not zero", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><base64>aGl=</base64></value></member>"));
            // The `<i4>`, `<boolean>` and `<double>` grammars decide the same
            // way: which texts the deserializer converts and which it refuses,
            // and what it boxes the converted member as. Its source is not in
            // the checkout, so all seven are recorded rather than read — a
            // member the deserializer refuses takes the 404 path above, and
            // one it converts reaches the cast at 2440, whose fault names the
            // type it boxed. The reader Ferroan writes is compared against
            // these, not against the XML-RPC spec's wording.
            Post("an i4 password member past the Int32 range", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><i4>2147483648</i4></value></member>"));
            Post("an i4 password member that is not a number", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><i4>abc</i4></value></member>"));
            Post("a boolean password member reading yes", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>yes</boolean></value></member>"));
            Post("a boolean password member reading 1", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>1</boolean></value></member>"));
            Post("a boolean password member reading true", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>true</boolean></value></member>"));
            Post("a double password member that overflows", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>1e999</double></value></member>"));
            Post("a double password member in range", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>7.5</double></value></member>"));
            // What the seven cases above leave open: whether the boolean rule
            // is the whole integer and not merely the word `1`, what a
            // `<double>` the deserializer cannot convert becomes, whether
            // `<int>` is a name the deserializer knows at all, and whether
            // whitespace around an `<i4>` survives — `Int32.Parse` allows it,
            // and a reader that trims and one that does not disagree.
            Post("a boolean password member reading 0", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>0</boolean></value></member>"));
            Post("a boolean password member reading 2", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>2</boolean></value></member>"));
            Post("a double password member that is not a number", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>abc</double></value></member>"));
            Post("an int password member under the alias name", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><int>7</int></value></member>"));
            Post("an i4 password member with whitespace around it", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><i4> 7 </i4></value></member>"));
            // The two word literals are the last of the grammar: the pinned
            // reader takes `NaN` and `Infinity` in any case and throws on the
            // abbreviation `inf`, so the abbreviation is a 404 here even
            // though a Rust float reader would take it as infinity.
            Post("a double password member written INFINITY", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>INFINITY</double></value></member>"));
            Post("a double password member written inf", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>inf</double></value></member>"));
            // The boolean width's edge: the pinned converter is an Int16 one,
            // so a member past it throws and answers the 404 even though a
            // wider parse would have taken the text.
            Post("a boolean password member past the Int16 range", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>32768</boolean></value></member>"));
            // The comma rule's three faces, measured against the dll and
            // recorded: a comma inside the integer part is stripped and the
            // member converts, while a leading comma and a comma after the
            // decimal point are both refused.
            Post("a double password member with a thousands separator", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>1,000</double></value></member>"));
            Post("a double password member whose comma leads", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>,100</double></value></member>"));
            Post("a double password member with a comma after the decimal point", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>1.000,5</double></value></member>"));
            // The underscore texts, recorded rather than argued. The self-review
            // claimed Rust's `FromStr` takes underscore digit separators where
            // the pinned parser throws, so an `<i4>1_0</i4>` member would reach
            // the cast fault here while the pin answers 404. Measured on the
            // toolchain this branch builds with, the claim's Rust half is
            // false: `"1_0".parse::<i32>()` and `"1_0".parse::<i16>()` answer
            // `InvalidDigit` and `"1_0.5".parse::<f64>()` answers `Invalid`, so
            // the three arms already refuse the text the claim said they wrongly
            // took, and there is no divergence to close. The gap the claim named
            // is still real: the deserializer is a dll whose source is not in
            // the checkout, and no recorded case carried an underscore, so what
            // the dll answers for these texts is the capture's to state. The
            // four cases below record the socket answer and `double_probes` the
            // boxing answer beside them.
            Post("an i4 password member written with an underscore", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><i4>1_0</i4></value></member>"));
            Post("an int password member written with an underscore", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><int>1_0</int></value></member>"));
            Post("a boolean password member written with an underscore", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><boolean>1_0</boolean></value></member>"));
            Post("a double password member written with an underscore", "/", "text/xml",
                RawCall(FixtureMethod,
                    "<member><name>password</name><value><double>1_0.5</double></value></member>"));
            Post("no content type at all", "/", null, Encoding.UTF8.GetBytes(Call("s3cret-pass")));
            Post("application/xml", "/", "application/xml", Encoding.UTF8.GetBytes(Call("s3cret-pass")));
            Post("text/html", "/", "text/html", Encoding.UTF8.GetBytes(Call("s3cret-pass")));
            Post("a path that is not the root", "/RPC_2", "text/xml", Encoding.UTF8.GetBytes(Call("s3cret-pass")));
            // HandleRequest tests the path at 639 and never the method, so a GET
            // at the root reaches HandleXmlRpcRequests like a POST does.
            Post("a GET at the root with a body", "/", "text/xml", Encoding.UTF8.GetBytes(Call("s3cret-pass")), HttpMethod.Get);
            Post("a GET at the root with no body", "/", "text/xml", null, HttpMethod.Get);
            // The OPTIONS test at 622 comes before the path test at 639.
            using (var optionsElsewhere = new HttpRequestMessage(HttpMethod.Options, "http://127.0.0.1:" + port + "/RPC_2"))
            {
                optionsElsewhere.Content = new ByteArrayContent([]);
                using var optionsResponse = client.Send(optionsElsewhere);
                byte[] optionsReply = optionsResponse.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                cases.Add(Record("OPTIONS on a path that is not the root", "OPTIONS", "/RPC_2", "", [], optionsResponse, optionsReply));
            }
            // The method name a caller controls is written back into the fault
            // (1262-1270). The request is XML, so `&`, `<` and `>` are escaped
            // here and the parser hands the writer the raw characters; a CR in
            // element text is normalised to LF before the writer sees it.
            string specials = "a&b<c>d\"e'f\tg\nh\ri é 中 \U0001F600";
            string escaped = specials.Replace("&", "&amp;").Replace("<", "&lt;").Replace(">", "&gt;");
            Post("a gzip body", "/", "text/xml", Gzip(Call("s3cret-pass")), null, "gzip");
            Post("a gzip body that is not gzip", "/", "text/xml", Encoding.UTF8.GetBytes("<html>no</html>"), null, "gzip");
            // 1158 reads either header, so the second one has a case of its own.
            Post("a gzip body sent as X-Content-Encoding", "/", "text/xml", Gzip(Call("s3cret-pass")), null, "gzip",
                "X-Content-Encoding");
            Post("a method name the writer must escape", "/", "text/xml",
                Encoding.UTF8.GetBytes("<methodCall><methodName>" + escaped + "</methodName><params><param><value><struct>"
                    + "<member><name>password</name><value><string>s3cret-pass</string></value></member>"
                    + "</struct></value></param></params></methodCall>"));
            var options = new HttpRequestMessage(HttpMethod.Options, "http://127.0.0.1:" + port + "/");
            using (options)
            {
                options.Content = new ByteArrayContent([]);
                using var response = client.Send(options);
                byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                cases.Add(Record("OPTIONS on the root", "OPTIONS", "/", "", [], response, reply));
            }
        }
        finally
        {
            server.Stop(true);
        }
        root["cases"] = cases;
            root["error_codes"] = ErrorCodes();
        return root;
    }


    /// <summary>
    /// Every code <c>Nwc.XmlRpc.XmlRpcErrorCodes</c> declares. The fault a
    /// server answers for a method nobody registered carries
    /// <c>SERVER_ERROR_METHOD</c> (BaseHttpServer 1265-1269), and the reply's
    /// member order is the per-process hash order, so the number is recorded
    /// here rather than read back out of a reply.
    /// </summary>
    static JsonObject ErrorCodes()
    {
        var node = new JsonObject();
        foreach (var field in typeof(XmlRpcErrorCodes).GetFields(BindingFlags.Public | BindingFlags.Static))
            node[field.Name] = field.GetValue(null)?.ToString() ?? "";
        return node;
    }
    /// <summary>A loopback port nothing is listening on, found by binding it.</summary>
    static int FreePort()
    {
        for (var port = 19400; port < 19600; port++)
        {
            try
            {
                using var probe = new TcpListener(IPAddress.Loopback, port);
                probe.Start();
                probe.Stop();
                return port;
            }
            catch (SocketException)
            {
                // Taken; try the next one.
            }
        }
        throw new InvalidOperationException("no free loopback port in 19400-19599");
    }

    /// <summary>
    /// A reply read back as XML-RPC. The struct members come out in ordinal key
    /// order, so the recording does not depend on the per-process hash order the
    /// server happened to write them in.
    /// </summary>
    static JsonNode ParseReply(byte[] body)
    {
        if (body.Length == 0)
            return new JsonObject { ["empty"] = true };
        XmlDocument document;
        try
        {
            document = new XmlDocument();
            document.LoadXml(Encoding.UTF8.GetString(body));
        }
        catch (Exception error)
        {
            return new JsonObject
            {
                ["unparseable"] = true,
                ["error"] = error.GetType().Name,
                ["message"] = error.Message,
            };
        }
        var root = document.DocumentElement;
        if (root is null)
            return new JsonObject { ["no_root"] = true };
        var node = new JsonObject { ["root"] = root.Name };
        var attributes = new JsonObject();
        foreach (XmlAttribute attribute in root.Attributes)
            attributes[attribute.Name] = attribute.Value;
        node["root_attributes"] = attributes;

        var fault = root["fault"];
        if (fault is not null)
        {
            node["fault"] = true;
            // The member names are the text of a <name> element, not element
            // names, so the struct is read the way a params struct is read.
            var value = Child(fault, "value");
            node["members"] = value is null ? new JsonArray() : XmlValue(value);
            return node;
        }
        var paramsNode = new JsonArray();
        var paramsElement = root["params"];
        if (paramsElement is not null)
        {
            foreach (XmlNode child in paramsElement.ChildNodes)
            {
                if (child is not XmlElement param || param.Name != "param")
                    continue;
                var value = param["value"];
                paramsNode.Add(value is null ? new JsonObject { ["none"] = true } : XmlValue(value));
            }
        }
        node["params"] = paramsNode;
        return node;
    }

    /// <summary>
    /// One <c>&lt;value&gt;</c> element read as JSON. The type is the name of
    /// its first child element, so a struct comes back with its members in
    /// ordinal key order and a reply's contents can be compared field by field
    /// rather than as one flattened string.
    /// </summary>
    static JsonNode XmlValue(XmlNode node)
    {
        if (node is not XmlElement element)
            return new JsonObject { ["type"] = "text", ["text"] = node?.InnerText ?? "" };
        var kind = FirstChild(element);
        if (kind is null)
            return new JsonObject { ["type"] = "bare", ["text"] = element.InnerText };
        switch (kind.Name)
        {
            case "array":
            {
                var items = new JsonArray();
                var data = Child(kind, "data");
                if (data is not null)
                {
                    foreach (XmlNode child in data.ChildNodes)
                        if (child is XmlElement value && value.Name == "value")
                            items.Add(XmlValue(value));
                }
                return new JsonObject { ["type"] = "array", ["items"] = items };
            }
            case "struct":
            {
                var entries = new List<(string Name, JsonNode Value)>();
                foreach (XmlNode child in kind.ChildNodes)
                {
                    if (child is not XmlElement member || member.Name != "member")
                        continue;
                    var name = Child(member, "name")?.InnerText ?? "";
                    var value = Child(member, "value");
                    entries.Add((name, value is null ? new JsonObject { ["none"] = true } : XmlValue(value)));
                }
                entries.Sort((left, right) => string.CompareOrdinal(left.Name, right.Name));
                var members = new JsonArray();
                foreach (var (name, value) in entries)
                    members.Add(new JsonObject { ["name"] = name, ["value"] = value });
                return new JsonObject { ["type"] = "struct", ["members"] = members };
            }
            case "nil":
                return new JsonObject { ["type"] = "nil" };
            default:
                return new JsonObject { ["type"] = kind.Name, ["text"] = kind.InnerText };
        }
    }

    static XmlElement FirstChild(XmlElement element)
    {
        foreach (XmlNode child in element.ChildNodes)
            if (child is XmlElement found)
                return found;
        return null;
    }

    static XmlElement Child(XmlElement element, string name)
    {
        foreach (XmlNode child in element.ChildNodes)
            if (child is XmlElement found && found.Name == name)
                return found;
        return null;
    }

    // ------------------------------------------------------------- methods

    /// <summary>
    /// The names the plugin puts in its <c>availableMethods</c> table, in source
    /// order, lifted from the pinned file. The table is a local of
    /// <c>Initialise</c> (123-177), so a running instance cannot be asked for
    /// it; this is the cross-read the row's whitelist behaviour is checked
    /// against.
    /// </summary>
    static JsonNode MethodCases(string root, string revision)
    {
        var path = Path.Combine(root, "OpenSim-Tranquillity/Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs");
        var text = File.ReadAllText(path);
        var node = new JsonObject { ["revision"] = revision, ["source"] = "RemoteAdminPlugin.cs" };
        var names = new JsonArray();
        var match = new Regex("availableMethods\\[\"([^\"]+)\"\\]\\s*=");
        foreach (Match found in match.Matches(text))
        {
            var line = text[..found.Index].CountNewlines() + 1;
            names.Add(new JsonObject { ["name"] = found.Groups[1].Value, ["line"] = line });
        }
        node["names"] = names;
        node["count"] = names.Count();

        // The two registration branches and the conditional console command.
        // `anchor_lines` records the text of each line beside its number, because
        // a number alone cannot show what the line says: 181 registers every name
        // for an empty key *and* for "all", and only the text separates that from
        // a reading of the needle the number was found by.
        var source = text.Replace("\r\n", "\n").Split('\n');
        var anchors = new JsonObject();
        var anchorLines = new JsonObject();
        foreach (var (key, needle) in new[]
        {
            ("enabled_methods_default", "GetString(\"enabled_methods\""),
            ("console_command_guard", "if (!String.IsNullOrEmpty(enabledMethods))"),
            ("all_branch", "enabledMethods.ToLower() == \"all\""),
            ("whitelist_branch", "enabledMethods.Split('|')"),
            ("add_handler_all", "AddXmlRPCHandler(method, availableMethods[method], false)"),
            ("add_handler_whitelist", "AddXmlRPCHandler(enabledMethod, availableMethods[enabledMethod], false)"),
            ("catch_null_reference", "catch (NullReferenceException)"),
        })
        {
            for (var i = 0; i < source.Length; i++)
            {
                if (source[i].Contains(needle))
                {
                    anchors[key] = i + 1;
                    anchorLines[key] = source[i].Trim();
                    break;
                }
            }
        }
        node["anchors"] = anchors;
        node["anchor_lines"] = anchorLines;
        return node;
    }

    // ----------------------------------------------------------------- ini

    /// <summary>
    /// What the pin's own Nini answers for the shipped file and for the probes
    /// below, so the config reader Ferroan writes is checked against Nini and
    /// not against a reading of its documentation.
    /// </summary>
    static JsonNode InICases(string root, string revision)
    {
        var path = Path.Combine(root, "OpenSim-Tranquillity/Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini");
        var node = new JsonObject { ["revision"] = revision, ["source"] = "RegionServerDefaults.ini" };

        var shipped = new IniConfigSource(path);
        var section = shipped.Configs["RemoteAdmin"];
        var values = new JsonObject { ["section_present"] = section is not null };
        if (section is not null)
        {
            foreach (var (key, def) in new (string, object)[]
                     {
                         ("enabled", false),
                         ("port", 0),
                         ("access_password", ""),
                         ("access_ip_addresses", ""),
                         ("bind_ip_address", ""),
                         ("enabled_methods", "all"),
                     })
            {
                values[key] = Read(section, key, def);
            }
            var keys = new JsonArray();
            foreach (string name in section.GetKeys())
                keys.Add(name);
            values["keys"] = keys;
        }
        node["shipped"] = values;

        // Nini's GetBoolean, GetInt and GetString on values an operator writes.
        var probes = new JsonArray();
        foreach (var text in new[] { "true", "false", "TRUE", "False", "True", "1", "0", "yes", "no", "on", "off", "", "ture", " true " })
            probes.Add(BooleanProbe(text));
        node["boolean_probes"] = probes;

        var integers = new JsonArray();
        foreach (var text in new[] { "0", "8080", "65535", "65536", "-1", "abc", "", " 9000 ", "9000.0" })
            integers.Add(IntProbe(text));
        node["int_probes"] = integers;

        var strings = new JsonArray();
        foreach (var text in new[] { "", "  spaced  ", "a,b , c", "unknown" })
            strings.Add(StringProbe(text));
        node["string_probes"] = strings;

        // The address list `Initialise` builds at 102-115 from the key the
        // probes above read. The recording runs the construction as written:
        // the empty guard that skips the split, the split on the pin's own
        // `Util.SplitCommaArray` (Util.cs 166), the trim per part and the
        // non-empty parts kept in split order. The pin adds what it keeps to a
        // `HashSet`, so a repeated address collapses to one membership; the
        // recorded entries keep the split order with repeats visible.
        var addressLists = new JsonArray();
        foreach (var text in new[]
                 {
                     "", "  spaced  ", "a,b , c", "unknown",
                     " 127.0.0.1 , 192.0.2.7 ,", "192.0.2.7",
                     ",,", " , , ", "127.0.0.1,,127.0.0.1", "192.0.2.7 , 127.0.0.1",
                 })
            addressLists.Add(AddressListProbe(text));
        node["address_list_probes"] = addressLists;

        // The values the pinned deserializer boxes for <double> member texts:
        // the comma rule's faces, the fraction spellings and the saturations,
        // recorded in the invariant culture so the capture does not depend on
        // the machine that runs it. A password member's reply is the cast
        // fault, which names the type and never the value, so the
        // deserializer's own boxing is the only place the converted number
        // can show.
        var doubles = new JsonArray();
        foreach (var text in new[]
                 {
                     "7.5", "0.5", "1.5", "1.000", ".5", "5.", "1.e2", "1.5e2",
                     "-.5", "+7.5", "1,000.5", "1,000", "1,000,", "1,,000",
                     "12,34,567", "1,000e2", "1e999", "-1e999",
                     ",100", "-,100", "+,100", "1.000,5", ".5,", "1 ,000", "1, 000",
                     // The underscore face of the same separator family the
                     // comma probes above cover: the recording carries no other
                     // underscore text, and the deserializer's answer for it is
                     // the capture's to state (the self-review's claim that
                     // Rust's `FromStr` takes it is measured false — see the
                     // four socket cases beside the comma rule's).
                     "1_0.5",
                 })
            doubles.Add(DoubleProbe(text));
        node["double_probes"] = doubles;

        // The acceptance boundary of <dateTime.iso8601> member texts. The
        // pinned deserializer parses with `DateTime.ParseExact` under the
        // format literal `yyyyMMdd\THH\:mm\:ss` carried in
        // `Library/xmlrpc.dll` (`strings -el` finds it): every recorded
        // answer matches that format's strictness — the surrounding-spaces
        // refusal among them, which the lenient `DateTime.Parse` would not
        // make, it trimming leading and trailing whitespace — while the
        // culture argument is not readable from the binary and the probe
        // runtime ran invariant globalization, so the boundary is recorded
        // under invariant semantics. The format is the compact date of the
        // spec's own example, `19980717T14:14:55`: a literal `T`, coloned
        // time, exactly 17 characters, a real calendar moment from year 1
        // up. Dashed ISO-8601, a fraction, a zone designator, a
        // lowercase `t`, short fields, out-of-range components, a year 0000
        // and empty text all throw rather than box, and the leap rule is
        // .NET's (1900 and 2000 sit on either side of the century exception).
        // The strictness probes place one non-conforming character at each
        // position that decides acceptance — an `X` where a colon belongs, a
        // non-digit year, a day of 0 — so every check the arm's validator
        // makes is pinned by a recorded refusal. `ini.json` records the
        // boundary, so Ferroan's arm validation is compared against the
        // capture and not against a reading of it.
        var dateTimes = new JsonArray();
        foreach (var text in new[]
                 {
                     "20261214T01:00:00", "19980717T14:14:55", "20240229T01:00:00",
                     "20261214T00:00:00", "99991231T23:59:59",
                     "19000229T12:00:00", "20000229T12:00:00", "00010101T00:00:00",
                     "2026-12-14T01:00:00", "20261214T010000", "20261214T01:00:00.000",
                     "20261214T01:00:00Z", " 20261214T01:00:00 ", "20261214t01:00:00",
                     "20261214T01:00", "2026121T01:00:00", "not a date", "",
                     "20261214T01X00:00", "20261214T01:00X00", "X0261214T01:00:00",
                     "20261314T01:00:00", "20260229T01:00:00", "20261214T24:00:00",
                     "20261214T01:60:00", "20261214T01:00:60", "20260100T01:00:00",
                     "00000101T00:00:00",
                 })
            dateTimes.Add(DateTimeProbe(text));
        node["dateTime_probes"] = dateTimes;
        return node;
    }

    static JsonNode Read(IConfig section, string key, object fallback)
    {
        try
        {
            object value = fallback switch
            {
                bool => section.GetBoolean(key, (bool)fallback),
                int => section.GetInt(key, (int)fallback),
                _ => section.GetString(key, (string)fallback),
            };
            return new JsonObject { ["ok"] = true, ["value"] = value?.ToString() ?? "" };
        }
        catch (Exception error)
        {
            return new JsonObject { ["ok"] = false, ["error"] = error.GetType().Name, ["message"] = error.Message };
        }
    }

    static JsonNode BooleanProbe(string text)
    {
        var config = new IniConfigSource();
        var section = config.AddConfig("RemoteAdmin");
        section.Set("enabled", text);
        var node = Read(section, "enabled", false);
        node["text"] = text;
        node["default_when_absent"] = new IniConfigSource().AddConfig("RemoteAdmin").GetBoolean("enabled", false);
        return node;
    }

    static JsonNode IntProbe(string text)
    {
        var config = new IniConfigSource();
        var section = config.AddConfig("RemoteAdmin");
        section.Set("port", text);
        var node = Read(section, "port", 0);
        node["text"] = text;
        return node;
    }

    static JsonNode StringProbe(string text)
    {
        var config = new IniConfigSource();
        var section = config.AddConfig("RemoteAdmin");
        section.Set("access_ip_addresses", text);
        var node = Read(section, "access_ip_addresses", "");
        node["text"] = text;
        return node;
    }

    /// <summary>
    /// One <c>access_ip_addresses</c> value through the construction at
    /// <c>RemoteAdminPlugin.Initialise</c> 102-115: <c>GetString</c> with the
    /// empty default, the <c>String.Empty</c> guard, the split on the pin's own
    /// <c>Util.SplitCommaArray</c>, a <c>Trim</c> per part and the non-empty
    /// parts kept in split order.
    /// </summary>
    static JsonNode AddressListProbe(string text)
    {
        var config = new IniConfigSource();
        var section = config.AddConfig("RemoteAdmin");
        section.Set("access_ip_addresses", text);
        string accessIP = section.GetString("access_ip_addresses", String.Empty);
        var node = new JsonObject { ["text"] = text };
        var split = new JsonArray();
        var entries = new JsonArray();
        string[] parts = [];
        if (accessIP != String.Empty)
            parts = accessIP.Split(OpenSim.Framework.Util.SplitCommaArray);
        foreach (string part in parts)
            split.Add(part);
        foreach (string part in parts)
        {
            string current = part.Trim();
            if (current != String.Empty)
                entries.Add(current);
        }
        node["split"] = split;
        node["entries"] = entries;
        return node;
    }

    /// <summary>
    /// One <c>&lt;double&gt;</c> member text through the pinned
    /// <c>XmlRpcRequestDeserializer</c>: the value it boxes, in the invariant
    /// culture, or the exception it throws. The deserializer's own boxing is
    /// recorded because the reply a password member earns is the cast fault,
    /// which names the type and never the value.
    /// </summary>
    static JsonNode DoubleProbe(string text)
    {
        var node = new JsonObject { ["text"] = text };
        try
        {
            var body = "<methodCall><methodName>m</methodName><params><param><value><struct>"
                + "<member><name>password</name><value><double>" + text + "</double></value></member>"
                + "</struct></value></param></params></methodCall>";
            var request = Parse(Encoding.UTF8.GetBytes(body));
            var table = (Hashtable)request.Params[0]!;
            var value = table["password"];
            node["boxed"] = value is null
                ? "<null>"
                : $"{value.GetType().Name} = [{Convert.ToString(value, CultureInfo.InvariantCulture)}]";
        }
        catch (Exception error)
        {
            node["throw"] = error.GetType().Name;
        }
        return node;
    }

    /// <summary>
    /// The value the pinned deserializer boxes for a <c>&lt;dateTime.iso8601&gt;</c>
    /// member text: the boxed <c>DateTime</c> in its round-trip spelling, or
    /// the exception the format parse throws. The arm validation in
    /// <c>remote_admin.rs</c> is compared against this capture.
    /// </summary>
    static JsonNode DateTimeProbe(string text)
    {
        var node = new JsonObject { ["text"] = text };
        try
        {
            var body = "<methodCall><methodName>m</methodName><params><param><value><struct>"
                + "<member><name>password</name><value><dateTime.iso8601>" + text + "</dateTime.iso8601></value></member>"
                + "</struct></value></param></params></methodCall>";
            var request = Parse(Encoding.UTF8.GetBytes(body));
            var table = (Hashtable)request.Params[0]!;
            var value = table["password"];
            node["boxed"] = value is null
                ? "<null>"
                : $"{value.GetType().Name} = [{((DateTime)value).ToString("O", CultureInfo.InvariantCulture)}]";
        }
        catch (Exception error)
        {
            node["throw"] = error.GetType().Name;
        }
        return node;
    }

    // ------------------------------------------------------------- helpers

    static byte[] Call(string method, params (string, string)[] members)
    {
        var builder = new StringBuilder();
        builder.Append("<methodCall><methodName>").Append(method).Append("</methodName><params><param><value><struct>");
        foreach (var (name, value) in members)
        {
            builder.Append("<member><name>").Append(name).Append("</name><value><string>")
                .Append(WebUtility.HtmlEncode(value)).Append("</string></value></member>");
        }
        builder.Append("</struct></value></param></params></methodCall>");
        return Encoding.UTF8.GetBytes(builder.ToString());
    }

    static byte[] IntCall(string method, int value) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + method + "</methodName><params><param><value><struct>"
        + "<member><name>password</name><value><i4>" + value + "</i4></value></member>"
        + "</struct></value></param></params></methodCall>");

    /// <summary>Serialize as BaseHttpServer does: UTF-8 without a BOM, no formatting.</summary>
    static byte[] Serialize(XmlRpcResponse response)
    {
        if (response.Value is Hashtable table)
            response.Value = Ordered(table);
        using var outs = new MemoryStream(64 * 1024);
        using (var writer = new XmlTextWriter(outs, new UTF8Encoding(false)))
        {
            writer.Formatting = Formatting.None;
            new XmlRpcResponseSerializer().Serialize(writer, response);
            writer.Flush();
        }
        return outs.ToArray();
    }

    /// <summary>
    /// The same contents with members in ordinal key order, because a
    /// <c>Hashtable</c> of strings enumerates in a per-process order.
    /// </summary>
    static object Ordered(object value)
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

    // ------------------------------------------------------------- agents

    /// <summary>
    /// The P5.76 recording (Q693): `XmlRpcGetAgentsMethod` 2145-2208 and
    /// `XmlRpcTeleportAgentMethod` 2210-2263, run through the plugin's own
    /// `InvokeXmlRpcMethod` against a real pinned `Scene` that holds presences,
    /// and serialized exactly as `BaseHttpServer.HandleXmlRpcRequests`
    /// serializes it.
    ///
    /// <para>
    /// Two regions. The first holds one root presence, the shape the row names,
    /// and carries the recording transfer module so the teleport's resolved
    /// handle, position, look and flags are observable rather than answered by
    /// the scene's null-module return at 5385-5389. The second holds a root and
    /// a child, because the `IsChildAgent` filter at 2166-2167 is one of the
    /// behaviors the row names and an all-root region cannot tell a filter that
    /// works from one that does not.
    /// </para>
    ///
    /// <para>
    /// Every id, name and circuit value is fixed, so the reply bytes are
    /// reproducible between the generate and the verify runs. The position, the
    /// look and the velocity are what the pinned scene gives the presence: they
    /// are recorded as the pin answers them, not as a Ferroan reading of them.
    /// </para>
    /// </summary>
    static JsonNode AgentCases(string revision)
    {
        // The pinned scene loads its services by bare assembly name, and that
        // name resolves against the process's current directory, not against the
        // directory the executable is in. `SceneHelpers.StartPresenceService`
        // (SceneHelpers.cs 311-329) hands
        // `OpenSim.Services.PresenceService.dll:PresenceService` to
        // `LocalPresenceServicesConnector.Initialise`, which reaches
        // `ServerUtils.LoadPlugin` and so `Assembly.LoadFrom(dllName)`
        // (ServerUtils.cs 240); a bare name the current directory does not hold
        // answers null there and the connector throws its
        // "Unable to proceed. Please make sure your ini files in config-include
        // are updated according to .example's" (LocalPresenceServiceConnector.cs
        // 78-83), which reads like a configuration fault and is not one. The
        // xtask runs the oracle with the repository root as its current directory
        // (xtask/src/http_oracle.rs 219), and the DLLs are beside the executable
        // under `.scratch/remote-admin-oracle/artifacts/bin/RemoteAdminOracle/
        // release`, so the directory is set here for the rest of the process.
        // Every path this program writes is absolute — the fixture directory
        // arrives as an argument and the checkout root comes from the
        // environment — so nothing else reads the current directory, and it is
        // left set rather than restored because a connector initialised later in
        // a scene's life would load the same bare names again.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TestHelpers.DisableLogging();
        FireAndForgetMethod previous = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        try
        {
            var root = new JsonObject
            {
                ["revision"] = revision,
                // The culture the grouped-number cases below were recorded under.
                // `ParseFloat` 2420 is the one-argument `float.TryParse`, which
                // carries `NumberStyles.Float | NumberStyles.AllowThousands` and
                // reads the group and the decimal separator off the *current*
                // culture, so `1,024` is 1024 under an invariant or an en-US
                // culture and 1.024 under a German one. The reply's own position
                // spellings and the teleport's recorded coordinates depend on the
                // same culture, so a run on a machine whose culture parts company
                // would produce a different fixture; recording the name here makes
                // that a loud difference in the bytes rather than a silent one.
                ["culture"] = CultureInfo.CurrentCulture.Name,
                ["group_separator"] = CultureInfo.CurrentCulture.NumberFormat
                    .NumberGroupSeparator,
                ["decimal_separator"] = CultureInfo.CurrentCulture.NumberFormat
                    .NumberDecimalSeparator,
            };
            var region = FixtureRegion(
                "Ferroan Agents", AgentRegion, "Admin", "Viewer", child: false);
            var second = FixtureRegion(
                "Ferroan Neighbour", ChildRegion, "Second", "Root", child: true);
            root["regions"] = new JsonArray
            {
                FixtureRegionNode(region),
                FixtureRegionNode(second),
            };
            var cases = new JsonArray();
            foreach (var test in AgentCaseList(region, second))
                cases.Add(AgentCaseNode(test));
            root["cases"] = cases;
            return root;
        }
        finally
        {
            Util.FireAndForgetMethod = previous;
        }
    }

    /// <summary>One recorded call: a method name, a request, and the reply.</summary>
    sealed class AgentCall
    {
        public string Label = "";
        public string Method = "";
        public byte[] Body = [];
        /// <summary>The pinned region the call runs against.</summary>
        public FixtureRegionOf Region = null!;
    }

    /// <summary>One pinned region and the presences seated on it.</summary>
    sealed class FixtureRegionOf
    {
        public Scene Scene = null!;
        public UUID Agent = UUID.Zero;
        public string First = "";
        public string Last = "";
        public UUID Child = UUID.Zero;
    }

    static readonly UUID AgentRegion = UUID.Parse("00000693-0000-4000-8000-000000000001");
    static readonly UUID ChildRegion = UUID.Parse("00000693-0000-4000-8000-000000000002");
    static readonly UUID AgentOne = UUID.Parse("00000693-0000-4000-8000-0000000000a1");
    static readonly UUID AgentTwo = UUID.Parse("00000693-0000-4000-8000-0000000000a2");
    static readonly UUID AgentChild = UUID.Parse("00000693-0000-4000-8000-0000000000c1");
    static readonly UUID Absent = UUID.Parse("00000693-0000-4000-8000-0000000000ff");

    /// <summary>
    /// The parcel this recording fixes, in place of the one the pin randomises.
    /// The root parcel's <c>LandData.GlobalID</c> is <c>UUID.Random()</c>
    /// (`LandManagementModule.cs` 1275) and a presence reads its parcel off the
    /// land object it overlaps (`ScenePresence.cs` 2431), so
    /// <c>current_parcel_id</c> — one of the sixteen members 2179 adds — would
    /// differ between two runs of this program and <c>agents.json</c> could
    /// never verify. The row does not test the parcel: what it tests is that the
    /// member carries the presence's current parcel as a uuid text. See
    /// <c>Seat</c> for what the recording changes and what it leaves alone.
    /// </summary>
    static readonly UUID ParcelFixed = UUID.Parse("00000693-0000-4000-8000-000000000b00");

    /// <summary>
    /// One pinned region with its presences seated, the way
    /// `tools/pin3-oracle` builds one: `SceneHelpers.SetupScene` for the scene
    /// and `SceneHelpers.AddScenePresence` for a root, which runs the login
    /// sequence and `CompleteMovement`, so the presence is a root by the time
    /// the method body reads it. The child is seated with `AddNewAgent` alone,
    /// which leaves `IsChildAgent` at the constructor's true
    /// (`ScenePresence.cs` 1185) and never promotes it.
    /// </summary>
    static FixtureRegionOf FixtureRegion(string name, UUID id, string first, string last, bool child)
    {
        var scene = new SceneHelpers().SetupScene(name, id, 1000, 1000);
        var transfers = DispatchProxy.Create<IEntityTransferModule, RecordingTransfer>();
        scene.RegisterModuleInterface(transfers);
        // No double for the grid service. `Scene.GridService` is read once while
        // the scene is built, exactly as `EntityTransferModule` is at Scene.cs
        // 1704, so registering one here does not reach the property: the fixture
        // records what the scene actually holds, `RegionGridServicesConnector`
        // (`RegionGridServiceConnector.cs` 296-304), and that is the service the
        // teleport's name resolution runs through. A stub would have replaced a
        // measurement of the pin with a measurement of the stub, and the three
        // cases that turn on it — a foreign name resolving, an absent and an
        // empty name throwing — would then have proved nothing about the pin.
        // Scene.cs 1704 reads the interface once while the scene is built, so
        // the property still holds null by the time a test registers one; the
        // property has a private setter and the body under test reads the
        // property, so it is set here and nowhere else.
        typeof(Scene).GetProperty(nameof(Scene.EntityTransferModule))!.SetValue(scene, transfers);
        var held = new FixtureRegionOf { Scene = scene, First = first, Last = last };
        held.Agent = Seat(scene, id == AgentRegion ? AgentOne : AgentTwo, first, last, root: true);
        if (child)
            held.Child = Seat(scene, AgentChild, "Second", "Child", root: false);
        return held;
    }

    static UUID Seat(Scene scene, UUID agent, string first, string last, bool root)
    {
        var circuit = SceneHelpers.GenerateAgentData(agent);
        circuit.firstname = first;
        circuit.lastname = last;
        var presence = SceneHelpers.AddScenePresence(scene, circuit);
        if (!root)
        {
            // `AddScenePresence`'s stage 3 promotes the presence, which is
            // `MakeRootAgent` clearing the constructor's `IsChildAgent = true`
            // (ScenePresence.cs 1185 and 1484). The filter at 2166-2167 and the
            // root lookups at SceneManager.cs 469-481 and 505-517 read that one
            // flag, so the recording puts it back rather than running the
            // demotion's event, heartbeat and packet legs;
            // docs/found/Q693.md records the choice and what it leaves out.
            presence.IsChildAgent = true;
        }
        // The parcel, fixed rather than randomised. The land object the presence
        // overlaps takes the constant through the property the pin's own
        // assignment uses (`LandManagementModule.cs` 1275 assigns
        // `GlobalID`), and the presence's stored copy is set to the same
        // constant the way 2431 sets it from that land object, so the two agree
        // and the presence genuinely reports a parcel that exists in its scene.
        // The field is set by reflection rather than through
        // `currentParcelUUID`'s public setter because the setter moves the old
        // value into `m_previusParcelUUID` and 226 then runs `ParcelCrossCheck`,
        // which is a login-sequence leg this recording does not ask for.
        // `docs/found/Q693.md` names this as the one value the recording fixes
        // and why.
        var land = scene.LandChannel.GetLandObject(
            presence.AbsolutePosition.X, presence.AbsolutePosition.Y);
        if (land?.LandData is not null)
            land.LandData.GlobalID = ParcelFixed;
        typeof(ScenePresence)
            .GetField("m_currentParcelUUID", BindingFlags.NonPublic | BindingFlags.Instance)
            ?.SetValue(presence, ParcelFixed);
        return agent;
    }

    static JsonNode FixtureRegionNode(FixtureRegionOf region) => new JsonObject
    {
        ["name"] = region.Scene.Name,
        ["id"] = region.Scene.RegionInfo.RegionID.ToString(),
        ["handle"] = region.Scene.RegionInfo.RegionHandle.ToString(),
        ["scope_id"] = region.Scene.RegionInfo.ScopeID.ToString(),
        ["root_agent"] = region.Agent.ToString(),
        ["root_name"] = $"{region.First} {region.Last}",
        ["child_agent"] = region.Child.ToString(),
        // The parcel every presence in this region reports as
        // `current_parcel_id`. Fixed, for the reason `ParcelFixed` carries.
        ["parcel"] = ParcelFixed.ToString(),
        // What the scene actually holds for the two services the teleport's
        // destination leg reads, and for the client the presence controls. The
        // reply cannot show these: `Scene.RequestTeleportLocation` answers a
        // null transfer module at 5385-5389 without a trace, and a foreign
        // region name reaching `Teleport` and answering `SendTeleportFailed`
        // both leave the same `success` true at 2262. Naming the three here is
        // what tells the two apart, and it says what the recording stands on —
        // one double and one of the pin's own — rather than leaving a reader to
        // assume both are doubles.
        ["grid_service"] = region.Scene.GridService?.GetType().FullName ?? "<null>",
        ["entity_transfer"] =
            region.Scene.EntityTransferModule?.GetType().FullName ?? "<null>",
        ["controlling_client"] = region.Scene.GetScenePresence(region.Agent)?.ControllingClient
                ?.GetType().FullName ?? "<null>",
    };

    static JsonNode AgentCaseNode(AgentCall test)
    {
        var plugin = AgentPlugin(test.Region);
        var request = Parse(test.Body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);
        RecordingTransfer.Calls.Clear();
        var reply = InvokeBody(plugin, request, caller, test.Method);
        var bytes = Serialize(reply);
        return new JsonObject
        {
            ["label"] = test.Label,
            ["method"] = test.Method,
            // Which pinned region the call ran against, by name. A Ferroan region
            // process hosts one scene, so a case that names the other region
            // answers this row's not-found text and not the recording's list;
            // the field is what lets a comparison tell the two apart instead of
            // reading a name out of the request text.
            ["region"] = test.Region.Scene.Name,
            ["request"] = Encoding.UTF8.GetString(test.Body),
            ["transfers"] = new JsonArray(
                RecordingTransfer.Calls.Select(line => (JsonNode)line).ToArray()),
            ["reply_hex"] = Convert.ToHexStringLower(bytes),
            ["reply"] = Encoding.UTF8.GetString(bytes),
            ["reply_members"] = Members(reply),
        };
    }

    static IEnumerable<AgentCall> AgentCaseList(FixtureRegionOf region, FixtureRegionOf second)
    {
        const string password = "s3cret-pass";
        byte[] Own(string name) => Call("admin_get_agents",
            ("password", password), ("region_name", name));

        // --- admin_get_agents: the region parameter (2156, 2475-2505) --------
        yield return new AgentCall
        {
            Label = "no region parameter at all",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            Body = Call("admin_get_agents", ("password", password)),
        };
        yield return new AgentCall
        {
            Label = "the region id names this region",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            Body = Call("admin_get_agents",
                ("password", password), ("region_id", region.Scene.RegionInfo.RegionID.ToString())),
        };
        yield return new AgentCall
        {
            Label = "the region name names this region",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            Body = Own(region.Scene.Name),
        };
        yield return new AgentCall
        {
            Label = "the region name differs only in case",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            // TryGetScene(string) is a dictionary hit (SceneManager.cs 363-366),
            // so the comparison is ordinal and a case that differs misses.
            Body = Own(region.Scene.Name.ToLowerInvariant()),
        };
        yield return new AgentCall
        {
            Label = "the region id names no region",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            Body = Call("admin_get_agents",
                ("password", password), ("region_id", Absent.ToString())),
        };
        yield return new AgentCall
        {
            Label = "the region id is not a uuid at all",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            // 2481's (UUID)(string) is OpenMetaverse's explicit operator, which
            // answers the nil uuid on text it refuses rather than throwing, so
            // the lookup is of the nil uuid and not a cast fault.
            Body = Call("admin_get_agents", ("password", password), ("region_id", "not-a-uuid")),
        };
        yield return new AgentCall
        {
            Label = "the region id is empty and the name names this region",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            // 2479's IsNullOrEmpty test fails on an empty value, so the branch
            // falls through to the name rather than answering a not-found.
            Body = Call("admin_get_agents",
                ("password", password),
                ("region_id", ""),
                ("region_name", region.Scene.Name)),
        };

        // --- admin_get_agents: the agent list (2160-2205) -------------------
        yield return new AgentCall
        {
            Label = "the one root presence is listed",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            Body = Own(region.Scene.Name),
        };

        // --- admin_get_agents: include_children (2151-2153, 2166-2167) ------
        foreach (var (label, value) in new[]
                 {
                     ("include_children is true", "true"),
                     ("include_children is TRUE", "TRUE"),
                     ("include_children is surrounded by white space", " true "),
                     ("include_children is a text that does not parse", "yes"),
                     ("include_children is empty", ""),
                 })
        {
            yield return new AgentCall
            {
                Label = $"the region with a child and {label}",
                Method = "XmlRpcGetAgentsMethod",
                Region = second,
                Body = Call("admin_get_agents",
                    ("password", password),
                    ("region_name", second.Scene.Name),
                    ("include_children", value)),
            };
        }
        yield return new AgentCall
        {
            Label = "the region with a child and no include_children key",
            Method = "XmlRpcGetAgentsMethod",
            Region = second,
            Body = Own(second.Scene.Name),
        };

        // --- admin_teleport_agent: the agent parameter (2219-2239) ----------
        yield return new AgentCall
        {
            Label = "no agent parameter at all",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent", ("password", password)),
        };
        yield return new AgentCall
        {
            Label = "the agent id is not a uuid",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password), ("agent_id", "not-a-uuid")),
        };
        yield return new AgentCall
        {
            Label = "the agent id names no presence in this simulator",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password), ("agent_id", Absent.ToString())),
        };
        yield return new AgentCall
        {
            Label = "the agent id names the root presence",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_id", region.Agent.ToString()),
                ("region_name", region.Scene.Name)),
        };
        yield return new AgentCall
        {
            Label = "the agent name matches",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_first_name", region.First),
                ("agent_last_name", region.Last),
                ("region_name", region.Scene.Name)),
        };
        yield return new AgentCall
        {
            Label = "the agent name differs in case",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            // SceneGraph.GetScenePresence(firstName, lastName) 1027-1037
            // compares with CurrentCultureIgnoreCase, so the case does not
            // matter here even though the region name's does.
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_first_name", region.First.ToUpperInvariant()),
                ("agent_last_name", region.Last.ToUpperInvariant()),
                ("region_name", region.Scene.Name)),
        };
        yield return new AgentCall
        {
            Label = "the agent name matches no presence",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_first_name", "Nobody"),
                ("agent_last_name", "Here"),
                ("region_name", region.Scene.Name)),
        };
        yield return new AgentCall
        {
            Label = "only the first name is given",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            // 2219 needs both keys; one alone falls to the id branch at 2231 and
            // then to the throw at 2238.
            Body = Call("admin_teleport_agent",
                ("password", password), ("agent_first_name", region.First)),
        };
        yield return new AgentCall
        {
            Label = "the child presence is not a root the teleport can take",
            Method = "XmlRpcTeleportAgentMethod",
            Region = second,
            // TryGetRootScenePresenceByName 505-517 requires !IsChildAgent, so a
            // child that matches the name is not the answer even where a root
            // would be.
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_first_name", "Second"),
                ("agent_last_name", "Child"),
                ("region_name", second.Scene.Name)),
        };

        // --- admin_teleport_agent: ParseFloat (2243-2249, 2413-2430) --------
        yield return new AgentCall
        {
            Label = "pos_x is not a float",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_id", region.Agent.ToString()),
                ("region_name", region.Scene.Name),
                ("pos_x", "abc")),
        };
        yield return new AgentCall
        {
            Label = "lookat_y is a grouped double",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            // float.TryParse takes NumberStyles.Float, which carries no thousands
            // separator, so the pin throws here where a grouped value would read.
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_id", region.Agent.ToString()),
                ("region_name", region.Scene.Name),
                ("lookat_y", "1,024")),
        };
        yield return new AgentCall
        {
            Label = "the position is given and the look is not",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            // 2243-2249 defaults each component the request does not name to the
            // presence's own value, so the recorded call carries the given x and
            // the presence's y and z.
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_id", region.Agent.ToString()),
                ("region_name", region.Scene.Name),
                ("pos_x", "10.5"),
                ("pos_y", "20.25"),
                ("pos_z", "30.125")),
        };

        // --- admin_teleport_agent: the destination (2240-2241, 5402-5416) ---
        yield return new AgentCall
        {
            Label = "no region name at all",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            // regionName stays null, which is not the region's own name, so
            // 5407 asks the grid service for a region named by a null text;
            // RegionURI(null) is invalid (RegionURI.cs 109-110), the handle stays
            // 0 and 5412 sends the viewer a TeleportFailed instead of teleporting.
            Body = Call("admin_teleport_agent",
                ("password", password), ("agent_id", region.Agent.ToString())),
        };
        yield return new AgentCall
        {
            Label = "the region name is another region's",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_id", region.Agent.ToString()),
                ("region_name", second.Scene.Name)),
        };
        yield return new AgentCall
        {
            Label = "the region name is empty",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            Body = Call("admin_teleport_agent",
                ("password", password),
                ("agent_id", region.Agent.ToString()),
                ("region_name", "")),
        };
    }

    /// <summary>
    /// The plugin with the region attached: allocated without a constructor, as
    /// `Plugin` does, with `m_application` set beside the two fields the checks
    /// read. `m_application` is what 2153, 2223 and 2233 reach through, and only
    /// its `SceneManager` is read by either body.
    /// </summary>
    static object AgentPlugin(FixtureRegionOf region)
    {
        var plugin = Plugin("s3cret-pass", []);
        var manager = new SceneManager();
        manager.Add(region.Scene);
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, new FixtureApplication(manager));
        return plugin;
    }

    /// <summary>
    /// `InvokeXmlRpcMethod` 215-242 with one of the two P5.76 bodies as its
    /// method, so the checks, the catch at 232-239 and the reply assembly are
    /// the plugin's own and the body inside them is the pinned one. A body that
    /// throws is rethrown unwrapped, because the reflection wrapper's own text
    /// would replace the exception message the reply records.
    /// </summary>
    static XmlRpcResponse InvokeBody(object plugin, XmlRpcRequest request, IPEndPoint caller, string name)
    {
        var outer = typeof(RemoteAdminPlugin).GetMethod(
            "InvokeXmlRpcMethod", BindingFlags.Instance | BindingFlags.NonPublic);
        var body = typeof(RemoteAdminPlugin).GetMethod(name, BindingFlags.Instance | BindingFlags.NonPublic);
        if (outer is null || body is null)
            throw new InvalidOperationException($"{name} is not on RemoteAdminPlugin");
        Action<XmlRpcRequest, XmlRpcResponse, IPEndPoint> action = (req, resp, ep) =>
        {
            try
            {
                body.Invoke(plugin, [req, resp, ep]);
            }
            catch (TargetInvocationException error) when (error.InnerException is not null)
            {
                throw error.InnerException;
            }
        };
        try
        {
            return (XmlRpcResponse)outer.Invoke(plugin, [request, caller, action]);
        }
        catch (TargetInvocationException error) when (error.InnerException is not null)
        {
            throw error.InnerException;
        }
    }
}

/// <summary>A Hashtable that enumerates its keys in ordinal order.</summary>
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

static class SourceExtensions
{
    public static int CountNewlines(this string text)
    {
        var count = 0;
        foreach (var c in text)
            if (c == '\n')
                count++;
        return count;
    }
}
/// <summary>
/// The <c>IOpenSimBase</c> the two P5.76 bodies read (Q693). Only
/// <c>SceneManager</c> is reached — <c>GetSceneFromRegionParams</c> 2475-2505
/// and the two root lookups at <c>SceneManager.cs</c> 469-481 and 505-517 — so
/// every other member throws, and a body that reached one of them is recorded
/// as a failure rather than guessed at. The plugin's own constructor needs a
/// whole application and binds an HTTP server; neither body reaches that half.
/// </summary>
sealed class FixtureApplication(SceneManager manager) : IOpenSimBase
{
    public IConfigSource ConfigSource => throw new NotSupportedException();
    public IRegistryCore ApplicationRegistry => throw new NotSupportedException();
    public IEstateDataService EstateDataService => throw new NotSupportedException();
    public SceneManager SceneManager => manager;
    public string GetVersionText() => throw new NotSupportedException();
    public void Shutdown() => throw new NotSupportedException();

    // `RegionInfo` is qualified because this file imports both
    // `OpenSim.Framework` and `System.Globalization`, and the two share the name.
    public void CreateRegion(
        OpenSim.Framework.RegionInfo regionInfo, bool portadd_flag, out IScene scene) =>
        throw new NotSupportedException();

    public void CreateRegion(
        OpenSim.Framework.RegionInfo regionInfo, out IScene scene) =>
        throw new NotSupportedException();

    public void RemoveRegion(Scene scene, bool cleanup) => throw new NotSupportedException();
    public void CloseRegion(Scene scene) => throw new NotSupportedException();

    public bool PopulateRegionEstateInfo(OpenSim.Framework.RegionInfo regInfo) =>
        throw new NotSupportedException();
}

/// <summary>
/// The transfer module the recording scene holds, so
/// <c>Scene.RequestTeleportLocation</c> 5417 reaches a module and the resolved
/// handle, the position, the look and the flags are recorded. Without one the
/// scene answers at 5385-5389 and none of the four is observable, which would
/// leave <c>ParseFloat</c>'s defaults and the region-name resolution unproven.
///
/// <para>
/// A dispatch proxy over the pinned interface, because the interface carries
/// twenty members and this row reaches one: <c>Teleport</c>. The calls land in a
/// static list because <c>DispatchProxy.Create</c> does not hand back the
/// instance it wrapped, and the oracle records one case at a time on one thread,
/// clearing the list before each.
/// </para>
///
/// <para>
/// Not sealed: <c>DispatchProxy.Create</c> derives from the proxy type it is
/// given, and a sealed one is rejected before the scene is reached —
/// "The base type 'RecordingTransfer' cannot be sealed".
/// </para>
/// </summary>
class RecordingTransfer : DispatchProxy
{
    public static readonly List<string> Calls = [];

    protected override object Invoke(MethodInfo targetMethod, object[] args)
    {
        if (targetMethod.Name != "Teleport")
            throw new NotSupportedException(targetMethod.Name);
        var agent = (ScenePresence)args[0]!;
        var handle = (ulong)args[1]!;
        var position = (Vector3)args[2]!;
        var lookAt = (Vector3)args[3]!;
        var flags = (uint)args[4]!;
        Calls.Add(string.Create(
            CultureInfo.InvariantCulture,
            $"Teleport {agent.UUID} {handle} {Text(position.X)} {Text(position.Y)} {Text(position.Z)} " +
            $"{Text(lookAt.X)} {Text(lookAt.Y)} {Text(lookAt.Z)} {flags}"));
        return null;
    }

    /// <summary>
    /// One coordinate as the pinned runtime's shortest round trip under the
    /// invariant culture, which is the spelling the reply's own position members
    /// carry, so a comparison between the two is exact rather than textual.
    /// </summary>
    static string Text(float value) => value.ToString(CultureInfo.InvariantCulture);
}

