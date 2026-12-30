// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Xml;
using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Logging.Abstractions;
using Nini.Config;
using Nwc.XmlRpc;
using OpenMetaverse;
using OpenSim.ApplicationPlugins.RemoteController;
using OpenSim.Framework;
using OpenSim.Framework.Servers;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.Avatar.Dialog;
using OpenSim.Region.CoreModules.ServiceConnectorsOut.Grid;
using OpenSim.Region.CoreModules.ServiceConnectorsOut.UserAccounts;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Serialiser;
using OpenSim.Region.CoreModules.World.Terrain;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.Framework.Scenes.Serialization;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
// System.Globalization also carries a RegionInfo; the fixture means the pin's.
using RegionInfo = OpenSim.Framework.RegionInfo;
// OpenMetaverse carries a GridRegion of its own, and both namespaces are
// imported; the row `GetRegionByPosition` and `GetDefaultRegions` answer with is
// the pin's, the one `IGridService` declares.
using GridRegion = OpenSim.Services.Interfaces.GridRegion;
// The case seeds are locals of Program; the stubs below take them by name.
using AccountSeed = Program.AccountSeed;
using CreateSpec = Program.CreateSpec;
using EstateRow = Program.EstateRow;
using EstateSeed = Program.EstateSeed;
using ParcelSeed = Program.ParcelSeed;
using SceneSeed = Program.SceneSeed;

/// <summary>
/// The remote-admin listener, auth and create-region fixtures for P5.74 (Q688)
/// and P5.75 (Q689), with the five P5.75b method body fixtures for Q691 and
/// the reset-land method body fixture for Q696, recorded from the pinned C#
/// and not from any Ferroan code.
///
/// Twelve recordings, all from the pin's checkout: the compiled assemblies from
/// the root the <c>FerroanRef</c> property names, the source readings from the
/// root the environment names, which <c>Main</c> verifies is a clean checkout
/// at the revision the fixtures record before any reading is lifted. The
/// paragraphs below describe nine of them; <c>agents.json</c>,
/// <c>regions.json</c> and <c>user-exists.json</c> describe themselves at their
/// own sections:
///
/// <c>acl.json</c> (Q698) runs the seven bodies P5.77b ports — the four estate
/// access-list bodies, the estate reload and the two refresh bodies
/// (<c>RemoteAdminPlugin.cs</c> 1977-2143 and 2310-2363) — through the same
/// <c>InvokeXmlRpcMethod</c> path against a real pinned <c>Scene</c> whose
/// estate the case seeds and whose account and estate services are stubs, so
/// the reply, the log lines, the stored estate and the module calls all come
/// from the pin. See <see cref="AclCases"/>.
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
/// <c>auth-service.json</c> (Q694b) is the region's own client rather than the
/// plugin's: it runs the compiled <c>AuthenticationServicesConnector</c> at the
/// pin, so the section and key a region reads, the form it posts to the private
/// service and the answer each reply shape gives all come from the connector
/// and not from a reading of it. The wire cases stand the pinned
/// <c>BaseHttpServer</c> on a loopback port with a recorder at
/// <c>/auth/plain</c>, as <c>http.json</c> does for the listener side.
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
/// <c>create-region.json</c> runs the plugin's own
/// <c>XmlRpcCreateRegionMethod</c> (696-939) through the same
/// <c>InvokeXmlRpcMethod</c> path against a real <c>SceneManager</c> seeded
/// per case, a real <c>Scene</c> and <c>LandManagementModule</c> for the
/// created region, and stub estate and account services, so the create flow's
/// order, messages, estate and account calls, region-file bytes, log lines and
/// parcels come from the pin. Each case records its reply, log, stub call
/// logs, created <c>RegionInfo</c>, the file written under the case's regions
/// directory, the parcels of the created scene, and the shape of the generated
/// id: a generated id is random per run, so the recording normalizes it to
/// <c>&lt;uuid&gt;</c> and keeps its version and variant nibbles.
///
/// <c>messages.json</c> (Q691) runs the plugin's own <c>InvokeXmlRpcMethod</c>
/// over the five P5.75b bodies — <c>XmlRpcAlertUserMethod</c> 401-432,
/// <c>XmlRpcAlertMethod</c> 434-456, <c>XmlRpcDialogMethod</c> 458-481,
/// <c>XmlRpcGetOpenSimVersion</c> 2365-2375 and <c>XmlRpcGetAgentCount</c>
/// 2377-2400 — against three real pinned scenes that hold seated root and
/// child presences. Every delivery is recorded per agent off the pinned
/// <c>TestClient</c>'s own receive events, so who an alert or a dialog reached
/// is the pin's answer and not a reading of it; the version case answers what
/// <c>ServerBase.GetVersionText</c> answers on the build machine.
///
/// <c>reset-land.json</c> (Q696) runs the plugin's own
/// <c>XmlRpcResetLand</c> (<c>RemoteAdminPlugin.cs</c> 2265-2309) through the
/// same <c>InvokeXmlRpcMethod</c> path against a real pinned <c>Scene</c> whose
/// <c>LandChannel</c> is a pinned <c>LandManagementModule</c> holding three
/// seeded parcels, so the reply, the two log lines and the written store all
/// come from the pin. Each case records the reply's bytes and members, the log
/// lines the pin's logger emitted and every parcel's state after the call,
/// under the fixed <c>en-US</c> culture the file carries; the file also records
/// the two parsers' probe spellings at its root.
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
        // The Q734 direction-A readings: the pin's own remote-admin bodies
        // against a file the Rust side wrote. They answer one JSON object on
        // stdout and never touch the fixtures, so they dispatch before the
        // generate/verify grammar below — the shape tools/oar-save-oracle's
        // `load-terrain` has.
        if (args.Length == 4 && args[0] == "load-heightmap"
            && args[2] == "--revision" && args[3].Length == 40 && args[3].All(Uri.IsHexDigit))
            return LoadHeightmapMode(args[1], args[3]);
        if (args.Length == 5 && args[0] == "load-xml"
            && (args[2] == "1" || args[2] == "2")
            && args[3] == "--revision" && args[4].Length == 40 && args[4].All(Uri.IsHexDigit))
            return LoadXmlMode(args[1], args[2], args[4]);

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
            Console.Error.WriteLine("       RemoteAdminOracle load-heightmap <file> --revision <sha>");
            Console.Error.WriteLine("       RemoteAdminOracle load-xml <file> <1|2> --revision <sha>");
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
            // Beside `auth.json` and ahead of it in ordinal key order: this is
            // the region's client of the authentication service, that is the
            // plugin's own password check, and the two must not be read as one.
            ["auth-service.json"] = Json(AuthServiceCases(revision)),
            ["auth.json"] = Json(AuthCases(revision)),
            ["http.json"] = Json(HttpCases(revision)),
            ["methods.json"] = Json(MethodCases(root, revision)),
            ["ini.json"] = Json(InICases(root, revision)),
            ["create-region.json"] = Json(CreateRegionCases(revision)),
            // Beside `create-region.json` and after it in ordinal key order:
            // both bodies write, and neither reaches a service the other does —
            // the region's go to the estate service and the scene's parcels, the
            // user's to the five the scene carries — so the two fixtures stand
            // side by side without sharing a stub.
            ["create-user.json"] = Json(CreateUserCases(revision)),
            // Beside `create-user.json` and after it in ordinal key order: the two
            // bodies are the create and the modify of one account, and both stop at
            // `UpdateUserAppearance` (1215 and 1442), which Q695 owns. Recorded
            // before `messages.json` (Q691), which records the ambient culture, as
            // this section pins the culture and restores it.
            ["update-user.json"] = Json(UpdateUserCases(revision)),
            ["messages.json"] = Json(MessageCases(revision)),
            ["reset-land.json"] = Json(ResetLandCases(revision)),
            ["regions.json"] = Json(RegionCases(revision)),
            ["user-exists.json"] = Json(UserExistsCases(revision)),
            // Second to last: it pins the culture and restores it in a finally,
            // and every section above it records what the ambient culture writes.
            ["xml-heightmap.json"] = Json(XmlHeightmapCases(revision)),
            // Recorded last although its key sorts first, and for the same
            // reason: the section takes a log factory, the pin's regression
            // fire-and-forget hook and a dispatch proxy of its own. The hook is
            // what makes the order matter — the path it selects fixes this
            // thread's culture at Util.cs 3385 — and the proxy takes the next
            // generated type's name, which `agents.json` and the two region
            // sections record. The section restores the first two and cannot
            // undo the third, so nothing is recorded after it.
            ["acl.json"] = Json(AclCases(revision)),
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
                if (File.Exists(path))
                    FirstDifference(path, bytes);
                failed = true;
            }
        }
        return failed ? 1 : 0;
    }

    /// <summary>
    /// On a mismatch, the first line the recorded file and this run's bytes
    /// differ on, both printed with their line numbers. The byte comparison
    /// can only name the file; the run that differs by one log line or one
    /// reply member is chased from that line. Splitting both sides the same
    /// way keeps the two readings comparable down to a trailing newline.
    /// </summary>
    static void FirstDifference(string path, byte[] found)
    {
        List<string> expected = SplitLines(File.ReadAllBytes(path), out bool expectedEnds);
        List<string> actual = SplitLines(found, out bool actualEnds);
        var name = Path.GetFileName(path);
        var shared = Math.Min(expected.Count, actual.Count);
        for (var i = 0; i < shared; i++)
        {
            if (string.Equals(expected[i], actual[i], StringComparison.Ordinal))
                continue;
            Console.Error.WriteLine($"remote-admin: {name} first differs at line {i + 1}");
            Console.Error.WriteLine($"  expected {path}, line {i + 1}: {expected[i]}");
            Console.Error.WriteLine($"  found this run, line {i + 1}: {actual[i]}");
            return;
        }
        if (expected.Count != shared || actual.Count != shared)
        {
            var longer = expected.Count > actual.Count ? expected : actual;
            var side = expected.Count > actual.Count ? "expected" : "found";
            Console.Error.WriteLine(
                $"remote-admin: {name} first differs at line {shared + 1}: the {side} has {longer.Count} lines, the other has {shared}");
            Console.Error.WriteLine($"  {side} line {shared + 1}: {longer[shared]}");
            return;
        }
        if (expectedEnds != actualEnds)
            Console.Error.WriteLine(
                $"remote-admin: {name} differs only in its trailing newline (expected ends with one: {expectedEnds})");
    }

    /// <summary>
    /// One entry per line of <paramref name="bytes"/> as UTF-8 text, split on
    /// <c>\n</c> with any <c>\r</c> before it dropped, so a file written on one
    /// platform reads the same as one written on another. <paramref name="endsWithNewline"/>
    /// reports whether the text ended with a line break.
    /// </summary>
    static List<string> SplitLines(byte[] bytes, out bool endsWithNewline)
    {
        var text = Encoding.UTF8.GetString(bytes);
        var lines = new List<string>();
        var start = 0;
        for (var i = 0; i < text.Length; i++)
        {
            if (text[i] != '\n')
                continue;
            var line = text.Substring(start, i - start);
            if (line.Length != 0 && line[line.Length - 1] == '\r')
                line = line[..(line.Length - 1)];
            lines.Add(line);
            start = i + 1;
        }
        if (start < text.Length)
            lines.Add(text[start..]);
        endsWithNewline = text.Length != 0 && text[text.Length - 1] == '\n';
        return lines;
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

        // The rule above the empty member is the deserializer's and not the
        // method's: it captures no text node for a `<string>` whose text is
        // empty or made only of characters XML calls whitespace, the `</value>`
        // arm then assigns the null `_text` still holds, and the member boxes
        // as null. `reset-land.json` records that face for the reset's `music`
        // member — case "the music member is a single space", where the pin
        // logs `musicURL=unchanged` and writes no parcel — so the password
        // check, which reads the same `Hashtable` the same deserializer filled,
        // reads the same null: `CheckStringParameters`' `Contains` at 2435 is
        // true, `(string)null` does not throw at 228, and `String.IsNullOrEmpty`
        // at 2440 answers "parameter password is empty". A reader that kept the
        // space as the member's text would reach the comparison at 253 and
        // answer "wrong password" instead, a reply no recording contains.
        yield return new AuthCase
        {
            Label = "the password member is a single space, which the deserializer captures no text for",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = RawCall(
                FixtureMethod,
                "<member><name>password</name><value><string> </string></value></member>"
                + "<member><name>message</name><value><string>hello</string></value></member>"
            ),
        };

        // A non-breaking space is not a character XML calls whitespace, so the
        // reader captures it and the member boxes as the string itself: the
        // password check compares it, fails, and answers "wrong password".
        // This is the case that tells the pin's rule apart from a Rust
        // `char::is_whitespace` trim, which would call U+00A0 whitespace and
        // box the member as null — answering the empty member's message for a
        // password the pin compares. `reset-land.json` records the same face
        // for `music`, where the pin writes the character it captured. The
        // request carries it as a character reference, the spelling
        // `reset-land.json`'s own case uses, so the recording also settles
        // that the reference decodes to the character before the rule reads
        // it.
        yield return new AuthCase
        {
            Label = "the password member is a non-breaking space, which the deserializer captures",
            ConfiguredPassword = good,
            AccessIps = [],
            Body = RawCall(
                FixtureMethod,
                "<member><name>password</name><value><string>&#160;</string></value></member>"
                + "<member><name>message</name><value><string>hello</string></value></member>"
            ),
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
    static int FreePort() => FreePortFrom(19400);

    /// <summary>
    /// <see cref="FreePort"/> over the part of the range at or above <c>from</c>.
    /// The caller that needs two servers in one run never to share a number asks
    /// with a floor it moves on; see <see cref="NextFreePort"/>.
    /// </summary>
    static int FreePortFrom(int from)
    {
        for (var port = from; port < 19600; port++)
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
        throw new InvalidOperationException($"no free loopback port in {from}-19599");
    }

    /// <summary>
    /// The lowest port the next server of a run that starts its own servers per
    /// case may take, and the floor that moves past it.
    /// </summary>
    /// <remarks>
    /// A case that disposes its server before the next case asks hands
    /// <see cref="FreePort"/> the same number back, and the process still holds
    /// the keep-alive connection <see cref="OpenSim.Framework.Servers.HttpServer"/>
    /// pooled to it: <c>SynchronousRestFormsRequester.MakeRequest</c> writes the
    /// next POST down that dead connection and the new listener never sees it, so
    /// <c>UserAccountServicesConnector.SendAndGetReply</c> 379-384 catches the
    /// failure and answers null. The recording then carries a case whose lookup
    /// missed with no post behind it, which reads as a behaviour and is not one.
    /// That is what the first recording of <c>update-user.json</c> carried on its
    /// second case, and a moving floor is what stops it.
    /// </remarks>
    static int NextFreePort()
    {
        s_freePortFloor = FreePortFrom(s_freePortFloor) + 1;
        return s_freePortFloor - 1;
    }

    /// <summary>The floor <see cref="NextFreePort"/> moves; see its remarks.</summary>
    static int s_freePortFloor = 19400;

    /// <summary>
    /// Waits up to five seconds for a loopback <paramref name="port"/> to accept a
    /// connection, and throws when it never does. A server whose <c>Start</c>
    /// swallowed a bind failure would otherwise record a case against nothing at
    /// all, and the recording would read as the server's behaviour.
    /// </summary>
    static void WaitListening(int port)
    {
        for (var attempt = 0; attempt < 500; attempt++)
        {
            try
            {
                using var probe = new TcpClient();
                probe.Connect(IPAddress.Loopback, port);
                return;
            }
            catch (SocketException)
            {
                // Not listening yet.
            }
            Thread.Sleep(10);
        }
        throw new InvalidOperationException(
            $"the loopback server never listened on port {port}");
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
                         // The create row's four keys (Q689), each read with
                         // the default the pinned method carries: the two
                         // flags and the template the shipped file writes,
                         // and the limit it leaves commented out, whose
                         // recorded answer is therefore the code default
                         // (RemoteAdminPlugin.cs 705–707 and 813).
                         ("create_region_enable_voice", false),
                         ("create_region_public", true),
                         ("region_file_template", "{0}x{1}-{2}.ini"),
                         ("region_limit", 0),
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
        // The last four are the trailing-NUL faces of the integer rule the
        // probe rounds measured: Nini's GetInt takes "21\0" and "5 \0" and
        // refuses "5\0 " and a leading NUL with the runtime's own text — the
        // strip being the leading whitespaces, then the trailing NULs, then
        // the trailing whitespaces, with no loop (Q33d round 8 recorded the
        // same rule for the stored-cell reads).
        foreach (var text in new[] { "0", "8080", "65535", "65536", "-1", "abc", "", " 9000 ", "9000.0", "21\0", "5 \0", "5\0 ", "\021" })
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

        // The `IPAddress.Parse` the create method runs at 765 over the
        // `listen_ip` texts, and the `UUID` string constructor the cast at
        // 727 runs over the `region_id` texts: the pin's own answers, so the
        // port's parse is compared against the capture and not against
        // literals transcribed from a probe round. The texts are exactly the
        // ones the port's unit tests drive: the legacy IPv4 faces (the
        // one-, two-, three- and four-part forms, the hex and octal bases,
        // the final part's width, the `+` and trailing-space refusals), the
        // IPv6 forms with the scope suffix and the IPv4-mapped spellings,
        // and the UUID constructor's trim, its two branches, the low-byte
        // hex rule and the refusals around them. Each records the parsed
        // address's `ToString` or the exception's type and message, the
        // message the method's catch writes into the reply's error field.
        // The scope suffix names an interface no host has (`nosuchif0`):
        // `IPAddress.Parse` resolves a named scope against the machine's
        // interfaces, so a resolvable name records the host's own interface
        // index rather than the pin's answer. The recording host had no
        // `eth0` and answered `fe80::1`; the queue run reddened `ini.json`
        // on this one field, and a container whose `eth0` sits at index 2
        // reproduces the difference exactly, answering `fe80::1%2` (Q689,
        // the merge-queue run of 2026-12-19). An unresolvable name drops
        // the scope on every host — the face the port's rule ("%scope
        // suffix accepted and dropped") reproduces; a numeric scope would
        // keep its index in `ToString`, diverging from that rule, so none
        // is recorded.
        var ips = new JsonArray();
        foreach (var text in new[]
                 {
                     "127.0.0.5", "127.1", "1.2", "1.2.3", "10",
                     "16777216", "4294967295", "077.1.1.1", "0x10.1.1.1",
                     "0x1.2.3.4", "1.2.3.04", "1.300", "1.65536",
                     "127.000.000.001", "0.0.0.0",
                     "306.1.1.1", "256.1.1.1", "127.0.0.256", "1.16777216",
                     "4294967296", "1.2.3.4.5", "1..2", "+1.2.3.4",
                     "127.0.0.5 ", "", "not-an-ip", "1.2.3.4%x",
                     "::1", "::", "fe80::1%nosuchif0", "::ffff:127.0.0.1",
                     "::ffff:1.2.3.4",
                 })
            ips.Add(IpProbe(text));
        node["ip_probes"] = ips;

        // The `UUID` string constructor's faces, in the same capture. The
        // canonical id, the ids past its 36 characters, the space-wrapped
        // form, the uppercase and simple-form spellings, the low-byte hex
        // rule's Arabic-Indic and U+0643 texts and the refusals around them
        // — the tab- and NBSP-wrapped texts, the short run, the shifted
        // dash groups and the non-hex tails the two branches read differently.
        var canonical = "11111111-2222-4333-8444-555555555555";
        var uuids = new JsonArray();
        foreach (var text in new[]
                 {
                     canonical,
                     canonical + "5555",
                     " " + canonical + " ",
                     "AABBCCDD-EEFF-4333-8444-555555555555",
                     "11111111222243338444555555555555",
                     "11111111222243338444555555555555zz",
                     // The code points are written as escapes, not typed:
                     // a character that arrives corrupted records the
                     // opposite answer, and U+06AA and U+0683 each stood
                     // in for U+0643 once in this block's editing. The
                     // low bytes decide: U+0663/4/5 are c/d/e, U+0643 is
                     // C, and U+06AA/U+0683 are none of them hex.
                     new string('\u0663', 8) + "-" + new string('\u0663', 4) + "-"
                         + new string('\u0663', 4) + "-" + new string('\u0664', 4) + "-"
                         + new string('\u0665', 12),
                     new string('\u0643', 8) + "-" + new string('\u0643', 4) + "-"
                         + new string('\u0643', 4) + "-" + new string('\u0643', 4) + "-"
                         + new string('\u0643', 12),
                     canonical + "zz",
                     "1111111122224333844455555555555",
                     "11111111-2222-4333-8444-55555555555x",
                     "\t" + canonical + "\n",
                     "--------",
                     "1111111122224333844455555555555-",
                     "1-11111112-2222-4333-8444-55555555555",
                     "11111111-2222-4333-844455555555555555",
                     "1111111-1222-2433-3844-4555555555555",
                     "",
                     new string('\u0663', 32),
                     "11111111\u012d" + new string('1', 27),
                     "\u00a0" + canonical,
                 })
            uuids.Add(UuidProbe(text));
        node["uuid_probes"] = uuids;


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
    /// One <c>listen_ip</c> text through the <c>IPAddress.Parse</c> the
    /// create method runs at 765: the parsed address's <c>ToString</c>, or
    /// the exception's type name and message — the message the method's
    /// catch writes into the reply's <c>error</c> field. The port's
    /// <c>parse_pin_ip</c> and its legacy IPv4 rules are compared against
    /// this capture and not against literals transcribed from a probe round.
    /// </summary>
    static JsonNode IpProbe(string text)
    {
        var node = new JsonObject { ["text"] = text };
        try
        {
            node["ok"] = true;
            node["value"] = IPAddress.Parse(text).ToString();
        }
        catch (Exception error)
        {
            node["ok"] = false;
            node["error"] = error.GetType().Name;
            node["message"] = error.Message;
        }
        return node;
    }

    /// <summary>
    /// One <c>region_id</c> text through the explicit <c>(UUID)(string)</c>
    /// cast the method runs at 727 — OpenMetaverse's string constructor: the
    /// constructed id's <c>ToString</c>, or the exception's type name and
    /// message the method's catch writes into the reply. The port's
    /// <c>parse_pin_uuid</c> is compared against this capture and not against
    /// literals transcribed from a probe round.
    /// </summary>
    static JsonNode UuidProbe(string text)
    {
        var node = new JsonObject { ["text"] = text };
        try
        {
            UUID id = (UUID)text;
            node["ok"] = true;
            node["value"] = id.ToString();
        }
        catch (Exception error)
        {
            node["ok"] = false;
            node["error"] = error.GetType().Name;
            node["message"] = error.Message;
        }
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

    // ------------------------------------------------------------ messages

    /// <summary>
    /// The P5.75b recording (Q691): the five method bodies of
    /// <c>RemoteAdminPlugin.cs</c> — <c>XmlRpcAlertUserMethod</c> 401-432,
    /// <c>XmlRpcAlertMethod</c> 434-456, <c>XmlRpcDialogMethod</c> 458-481,
    /// <c>XmlRpcGetOpenSimVersion</c> 2365-2375 and <c>XmlRpcGetAgentCount</c>
    /// 2377-2400 — run through the plugin's own <c>InvokeXmlRpcMethod</c>
    /// (215-242), so the checks, the catch at 232-239 and the reply assembly
    /// are the pin's and the body inside them is the pinned one.
    ///
    /// <para>
    /// Four hosts. Three regions are seated — the first with two roots and a
    /// child, the second with a root and a child, the third with nobody — and
    /// every case names the host it runs against: one scene, which is what a
    /// region process holds and what a Ferroan region process answers for, or
    /// all three, which records the <c>ForEachScene</c> walk the pin runs over
    /// a multi-region host and the single-region Ferroan projects onto its own
    /// scene. The child seats never promote (<c>AddChildScenePresence</c>
    /// runs stages 1-2 alone), so the root count and the child filters read
    /// the seat's own <c>IsChildAgent</c> and not a reflection's.
    /// </para>
    ///
    /// <para>
    /// Every delivery is recorded per agent off the pinned <c>TestClient</c>'s
    /// own receive events (<c>OnReceivedAlertMessage</c>,
    /// <c>OnReceivedAgentAlertMessage</c>), which is what the bodies call into:
    /// who an alert or a dialog reached is the pin's answer. The recorded text
    /// is the raw string the body passed — the 255-byte cut and the agent
    /// alert's "/" are <c>LLClientView</c>'s packet legs, which a
    /// <c>TestClient</c> does not run, and <c>messages.json</c> carries one
    /// long-message case that says so in its label.
    /// </para>
    ///
    /// <para>
    /// Every id and name is fixed, and the version text comes from
    /// <c>ServerBase.GetVersionText</c> on this build with the working
    /// directory set below, so the reply bytes are reproducible between the
    /// generate and the verify runs.
    /// </para>
    /// </summary>
    static JsonNode MessageCases(string revision)
    {
        // The pinned scene loads its services by bare assembly name, and that
        // name resolves against the process's current directory, not against
        // the directory the executable is in. `SceneHelpers.SetupScene`
        // starts the presence service, which reaches `ServerUtils.LoadPlugin`
        // and so `Assembly.LoadFrom(dllName)` (ServerUtils.cs 240); a bare
        // name the current directory does not hold answers null there and the
        // connector throws its configuration text. The xtask runs the oracle
        // with the repository root as its current directory, and the DLLs are
        // beside the executable under
        // `.scratch/remote-admin-oracle/artifacts/bin/RemoteAdminOracle/release`,
        // so the directory is set here for the rest of the process. Every
        // path this program writes is absolute — the fixture directory arrives
        // as an argument and the checkout root comes from the environment — so
        // nothing else reads the current directory, and it is left set rather
        // than restored because a connector initialised later would load the
        // same bare names again.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TestHelpers.DisableLogging();
        FireAndForgetMethod previous = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        try
        {
            var root = new JsonObject
            {
                ["revision"] = revision,
                // The culture the version text was recorded under:
                // `GetVersionText` (ServerBase.cs 766-769) interpolates the
                // two SIM floats with the current culture, so a machine whose
                // culture parts company would answer `0,3` and `0,8` where
                // this records `0.3` and `0.8`. The name here makes that a
                // loud difference in the bytes rather than a silent one.
                ["culture"] = CultureInfo.CurrentCulture.Name,
            };
            var first = MessageRegion(
                "Ferroan Messages",
                RegionOne,
                (RootOne, "Admin", "One", true),
                (RootTwo, "Admin", "Two", true),
                (ChildOne, "Admin", "Child", false));
            var second = MessageRegion(
                "Ferroan Neighbour",
                RegionTwo,
                (RootThree, "Second", "Root", true),
                (ChildTwo, "Second", "Child", false));
            var empty = MessageRegion("Ferroan Empty", RegionEmpty);
            // The version text the pin's own `ServerBase.GetVersionText`
            // answers on this build. The plugin's `Initialise` sets
            // `m_openSimVersion` from `openSim.GetVersionText()` (86), and the
            // region server's chain (OpenSimBase, RegionApplicationBase,
            // BaseOpenSimServer) overrides nothing, so the text is
            // `ServerBase`'s. The working directory set above holds no
            // `.version` file and no `../.git`, so
            // `EnhanceVersionInformation` adds nothing and the text is
            // `VersionInfo.Version` padded to 48 — deterministic for the
            // revision the fixture records.
            var version = new ServerBase().GetVersionText();
            root["version"] = version;
            root["regions"] = new JsonArray
            {
                RegionNode(first),
                RegionNode(second),
                RegionNode(empty),
            };
            var cases = new JsonArray();
            foreach (var test in MessageCaseList(first, second, empty))
                cases.Add(MessageCaseNode(test, version));
            root["cases"] = cases;
            return root;
        }
        finally
        {
            Util.FireAndForgetMethod = previous;
        }
    }

    /// <summary>One recorded call: a method name, a request, the reply, and the host it ran against.</summary>
    sealed class MessageCall
    {
        public string Label = "";
        public string Method = "";
        public byte[] Body = [];
        /// <summary>The scenes the call's manager holds — one host, or all three.</summary>
        public FixtureRegionOf[] Host = [];
    }

    /// <summary>One pinned region and the presences seated on it.</summary>
    sealed class FixtureRegionOf
    {
        public Scene Scene = null!;
        public string Name = "";
        public UUID Id = UUID.Zero;
        public readonly List<WatchedAgent> Agents = [];
    }

    /// <summary>One seated presence and the deliveries its viewer client saw.</summary>
    sealed class WatchedAgent
    {
        public UUID Id;
        public string First = "";
        public string Last = "";
        public bool Child;
        public readonly List<string?> Alerts = [];
        public readonly List<(string? Text, bool Modal)> AgentAlerts = [];
    }

    static readonly UUID RegionOne = UUID.Parse("00000691-0000-4000-8000-000000000001");
    static readonly UUID RegionTwo = UUID.Parse("00000691-0000-4000-8000-000000000002");
    static readonly UUID RegionEmpty = UUID.Parse("00000691-0000-4000-8000-000000000003");
    static readonly UUID RootOne = UUID.Parse("00000691-0000-4000-8000-0000000000a1");
    static readonly UUID RootTwo = UUID.Parse("00000691-0000-4000-8000-0000000000a2");
    static readonly UUID RootThree = UUID.Parse("00000691-0000-4000-8000-0000000000a3");
    static readonly UUID ChildOne = UUID.Parse("00000691-0000-4000-8000-0000000000c1");
    static readonly UUID ChildTwo = UUID.Parse("00000691-0000-4000-8000-0000000000c2");
    static readonly UUID Absent = UUID.Parse("00000691-0000-4000-8000-0000000000ff");

    /// <summary>
    /// One pinned region with its presences seated and its viewers watched:
    /// `SceneHelpers.SetupScene` for the scene, `AddScenePresence` for a root
    /// (which runs the login sequence and `CompleteMovement`, so the presence
    /// is a root by the time a body reads it) and `AddChildScenePresence` for
    /// a child (which seats stages 1-2 alone and never promotes, so the
    /// counter and the filters read the seat's own flag). The dialog module
    /// the two walk bodies reach through `RequestModuleInterface` is
    /// registered the way the module service registers it.
    /// </summary>
    static FixtureRegionOf MessageRegion(
        string name,
        UUID id,
        params (UUID Agent, string First, string Last, bool Root)[] seats)
    {
        var region = new FixtureRegionOf { Name = name, Id = id };
        var scene = new SceneHelpers().SetupScene(name, id, 1000, 1000);
        region.Scene = scene;
        var dialog = new DialogModule();
        dialog.Initialise(new IniConfigSource());
        dialog.AddRegion(scene);
        foreach (var (agent, first, last, root) in seats)
        {
            var circuit = SceneHelpers.GenerateAgentData(agent);
            circuit.firstname = first;
            circuit.lastname = last;
            var presence = root
                ? SceneHelpers.AddScenePresence(scene, circuit)
                : SceneHelpers.AddChildScenePresence(scene, circuit);
            var watched = new WatchedAgent
            {
                Id = agent,
                First = first,
                Last = last,
                Child = !root,
            };
            region.Agents.Add(watched);
            Watch(watched, presence);
        }
        return region;
    }

    /// <summary>
    /// Subscribes one seated presence's viewer client to the two receive
    /// events the bodies' packets are sent through
    /// (<c>TestClient.cs</c> 916-923), so every delivery lands in the watched
    /// agent's own lists.
    /// </summary>
    static void Watch(WatchedAgent watched, ScenePresence presence)
    {
        var client = presence.ControllingClient as TestClient
            ?? throw new InvalidOperationException(
                $"{presence.ControllingClient?.GetType().FullName} is not a TestClient");
        client.OnReceivedAlertMessage += message => watched.Alerts.Add(message);
        client.OnReceivedAgentAlertMessage += (message, modal) =>
            watched.AgentAlerts.Add((message, modal));
    }

    static void Clear(IEnumerable<WatchedAgent> agents)
    {
        foreach (var agent in agents)
        {
            agent.Alerts.Clear();
            agent.AgentAlerts.Clear();
        }
    }

    /// <summary>
    /// The plugin with the host attached: allocated without a constructor, as
    /// <see cref="Plugin"/> does, with `m_application` set to the scene
    /// manager the call runs against and `m_openSimVersion` set to the text
    /// `Initialise` sets at 86. Both are what the five bodies read and nothing
    /// else of the application is: the version body reads its field, the count
    /// body the manager's dictionaries, and the three walk bodies the manager's
    /// scenes.
    /// </summary>
    static object MessagePlugin(FixtureRegionOf[] host, string versionText)
    {
        var manager = new SceneManager();
        foreach (var region in host)
            manager.Add(region.Scene);
        var plugin = Plugin("s3cret-pass", []);
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, new FixtureApplication(manager));
        typeof(RemoteAdminPlugin)
            .GetField("m_openSimVersion", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, versionText);
        return plugin;
    }

    /// <summary>
    /// `InvokeXmlRpcMethod` 215-242 with one of the five P5.75b bodies as its
    /// method, so the checks, the catch at 232-239 and the reply assembly are
    /// the plugin's own and the body inside them is the pinned one. A body
    /// that throws is rethrown unwrapped, because the reflection wrapper's own
    /// text would replace the exception message the reply records.
    /// </summary>
    static XmlRpcResponse InvokeBody(
        object plugin,
        XmlRpcRequest request,
        IPEndPoint caller,
        string name)
    {
        var outer = typeof(RemoteAdminPlugin).GetMethod(
            "InvokeXmlRpcMethod", BindingFlags.Instance | BindingFlags.NonPublic);
        // `XmlRpcDialogMethod` 458 is public and the other four are private,
        // so the lookup carries both flags.
        var body = typeof(RemoteAdminPlugin).GetMethod(
            name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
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

    /// <summary>
    /// One request body: the password every case carries, then the case's own
    /// members as the raw XML fragments <see cref="Str"/> and <see cref="Raw"/>
    /// build.
    /// </summary>
    static byte[] MsgCall(string method, params string[] members) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + method + "</methodName><params><param><value><struct>"
        + "<member><name>password</name><value><string>s3cret-pass</string></value></member>"
        + string.Concat(members)
        + "</struct></value></param></params></methodCall>");

    /// <summary>One string member, encoded the way <see cref="Call"/> encodes one.</summary>
    static string Str(string name, string value) =>
        "<member><name>" + name + "</name><value><string>"
        + WebUtility.HtmlEncode(value) + "</string></value></member>";

    /// <summary>
    /// One member whose value is the raw XML the case names — `<nil/>` and
    /// `<i4>` among them, the faces `auth.json` records for the password.
    /// </summary>
    static string Raw(string name, string xml) =>
        "<member><name>" + name + "</name><value>" + xml + "</value></member>";

    static JsonNode RegionNode(FixtureRegionOf region) => new JsonObject
    {
        ["name"] = region.Scene.Name,
        ["id"] = region.Scene.RegionInfo.RegionID.ToString(),
        ["handle"] = region.Scene.RegionInfo.RegionHandle.ToString(),
        ["scope_id"] = region.Scene.RegionInfo.ScopeID.ToString(),
        // The module the two walk bodies reach through
        // `RequestModuleInterface<IDialogModule>` (447-453, 473-478), named so
        // the recording says what the scenes hold rather than leaving a reader
        // to assume it.
        ["dialog_module"] =
            region.Scene.RequestModuleInterface<IDialogModule>()?.GetType().FullName ?? "<null>",
        ["presences"] = new JsonArray(region.Agents.Select(agent => (JsonNode)new JsonObject
        {
            ["agent"] = agent.Id.ToString(),
            ["name"] = $"{agent.First} {agent.Last}",
            // `IsChildAgent` as the seated presence holds it: the root seats
            // promoted and the child seats never promoted, so the flag the
            // filters and the counter read is the seat's own and not a
            // reflection's.
            ["is_child_agent"] = region.Scene.GetScenePresence(agent.Id)?.IsChildAgent ?? false,
        }).ToArray()),
    };

    static JsonNode MessageCaseNode(MessageCall test, string versionText)
    {
        Clear(test.Host.SelectMany(region => region.Agents));
        var plugin = MessagePlugin(test.Host, versionText);
        var request = Parse(test.Body);
        // BaseHttpServer.HandleXmlRpcRequests 1216-1220 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);
        var reply = InvokeBody(plugin, request, caller, test.Method);
        var bytes = Serialize(reply);
        return new JsonObject
        {
            ["label"] = test.Label,
            ["method"] = test.Method,
            // The host the call ran against, by scene name: one scene is a
            // region process and what a Ferroan region process answers for,
            // three is the multi-region host the pin's walk spans.
            ["host"] = new JsonArray(test.Host.Select(region => (JsonNode)region.Name).ToArray()),
            ["request"] = Encoding.UTF8.GetString(test.Body),
            ["reply_hex"] = Convert.ToHexStringLower(bytes),
            ["reply"] = Encoding.UTF8.GetString(bytes),
            ["reply_members"] = Members(reply),
            ["deliveries"] = new JsonArray(test.Host.SelectMany(DeliveryNodes).ToArray()),
        };
    }

    static IEnumerable<JsonNode> DeliveryNodes(FixtureRegionOf region)
    {
        foreach (var agent in region.Agents)
        {
            yield return new JsonObject
            {
                ["region"] = region.Name,
                ["agent"] = agent.Id.ToString(),
                ["child"] = agent.Child,
                ["alerts"] = new JsonArray(agent.Alerts
                    .Select(text => text is null ? null : (JsonNode)text)
                    .ToArray()),
                ["agent_alerts"] = new JsonArray(agent.AgentAlerts
                    .Select(delivery => (JsonNode)new JsonObject
                    {
                        ["text"] = delivery.Text is null ? null : (JsonNode)delivery.Text,
                        ["modal"] = delivery.Modal,
                    })
                    .ToArray()),
            };
        }
    }

    /// <summary>
    /// The recorded calls, in the five bodies' order of registration. Every
    /// case carries the password the checks admit; the member faces the cases
    /// turn on are the ones <c>auth.json</c> already records for the password
    /// — absent, `<nil/>`, `<i4>` — plus the texts these bodies answer.
    /// </summary>
    static IEnumerable<MessageCall> MessageCaseList(
        FixtureRegionOf first,
        FixtureRegionOf second,
        FixtureRegionOf empty)
    {
        FixtureRegionOf[] Host(FixtureRegionOf region) => [region];
        FixtureRegionOf[] All() => [first, second, empty];
        string One = RootOne.ToString();
        string Three = RootThree.ToString();

        // --- admin_alert_user (401-432) --------------------------
        yield return new MessageCall
        {
            Label = "the id names a root in the host",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user", Str("agent_id", One), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the host holds a second root and it answers too",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user",
                Str("agent_id", RootTwo.ToString()), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the id names a root the host does not hold",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // The second region's root is no presence this host knows: the
            // lookup walks the manager's scenes, and a region process holds
            // one. This is the face a Ferroan region answers for an agent of
            // another region.
            Body = MsgCall("admin_alert_user", Str("agent_id", Three), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the id names a child presence",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // TryGetRootScenePresence (SceneManager.cs 469-481) requires
            // !IsChildAgent through TryGetSceneRootPresence (SceneGraph.cs
            // 1091-1102), so the child the host holds is not the answer.
            Body = MsgCall("admin_alert_user",
                Str("agent_id", ChildOne.ToString()), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the id names no presence",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user",
                Str("agent_id", Absent.ToString()), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the id is the nil uuid",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // The parse at 413 accepts the nil spelling and the lookup then
            // misses: the reply is the not-found face, not the parse face.
            Body = MsgCall("admin_alert_user",
                Str("agent_id", UUID.Zero.ToString()), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the id is not a uuid",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user",
                Str("agent_id", "not-a-uuid"), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the id is empty",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user", Str("agent_id", ""), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the agent_id member is nil",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // `(string)null` reads at 408 and `UUID.TryParse(null, …)` decides
            // the answer: the recording carries what the pinned runtime does
            // with the null, which is what Ferroan's reading has to match.
            Body = MsgCall("admin_alert_user",
                Raw("agent_id", "<nil/>"), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the agent_id member is an integer",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user",
                Raw("agent_id", "<i4>5</i4>"), Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the agent_id key is missing",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // The indexer's null reads at 408 — an absent key does not throw
            // — and the flag at 411 is already set when the parse at 413
            // refuses the empty text: the recorded reply is the parse face,
            // `Invalid agent_id`, with `accepted` 1.
            Body = MsgCall("admin_alert_user", Str("message", "hello")),
        };
        yield return new MessageCall
        {
            Label = "the message key is missing",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user", Str("agent_id", One)),
        };
        yield return new MessageCall
        {
            Label = "the message member is an integer",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            Body = MsgCall("admin_alert_user",
                Str("agent_id", One), Raw("message", "<i4>7</i4>")),
        };
        yield return new MessageCall
        {
            Label = "the message member is nil",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // `(string)null` at 409 reads and the send at 423 runs with it:
            // the recording carries what the pinned client sees, which for the
            // wire is what `StringToBytes256(null)` answers.
            Body = MsgCall("admin_alert_user",
                Str("agent_id", One), Raw("message", "<nil/>")),
        };
        yield return new MessageCall
        {
            Label = "the message is longer than the wire field",
            Method = "XmlRpcAlertUserMethod",
            Host = Host(first),
            // The body passes the text whole; the 255-byte cut is
            // `LLClientView.SendAlertMessage`'s packet leg (3186-3192), which
            // the `TestClient` the fixture seats does not run. The recorded
            // delivery is the raw text, and Ferroan's bound is its own, cut at
            // the body before the walk and re-applied by the wire builder.
            Body = MsgCall("admin_alert_user",
                Str("agent_id", One),
                Str("message", new string('x', 300))),
        };

        // --- admin_alert_user across the multi-region host (421) -------------
        yield return new MessageCall
        {
            Label = "the id names a root of another scene on a multi-region host",
            Method = "XmlRpcAlertUserMethod",
            Host = All(),
            // The lookup walks every scene the manager holds (469-481), so on
            // a multi-region host the second region's root answers. A
            // Ferroan region process holds one scene and answers the
            // not-found face above for this id; the case records what the
            // walk spans, which is why `AdminRegion` holds one frame.
            Body = MsgCall("admin_alert_user", Str("agent_id", Three), Str("message", "hello")),
        };

        // --- admin_broadcast (434-456) ---------------------------------------
        yield return new MessageCall
        {
            Label = "the broadcast reaches every root of the host",
            Method = "XmlRpcAlertMethod",
            Host = Host(first),
            Body = MsgCall("admin_broadcast", Str("message", "to everyone")),
        };
        yield return new MessageCall
        {
            Label = "the broadcast reaches every root of a multi-region host",
            Method = "XmlRpcAlertMethod",
            Host = All(),
            // `ForEachScene` (519-524) walks every scene and each scene's
            // `SendGeneralAlert` (DialogModule.cs 112-118) walks its roots:
            // all three roots receive, and neither child does.
            Body = MsgCall("admin_broadcast", Str("message", "to everyone")),
        };
        yield return new MessageCall
        {
            Label = "the broadcast over an empty host still answers accepted",
            Method = "XmlRpcAlertMethod",
            Host = Host(empty),
            // The flag is set before the walk (444-445) and the walk of a
            // scene with no presences answers nothing, so the reply is the
            // passing reply and the walk left no trace.
            Body = MsgCall("admin_broadcast", Str("message", "to nobody")),
        };
        yield return new MessageCall
        {
            Label = "the message member is nil",
            Method = "XmlRpcAlertMethod",
            Host = Host(first),
            Body = MsgCall("admin_broadcast", Raw("message", "<nil/>")),
        };
        yield return new MessageCall
        {
            Label = "the message key is missing",
            Method = "XmlRpcAlertMethod",
            Host = Host(first),
            // The indexer's null reads at 441 as the empty text — an absent
            // key does not throw — and the flags at 444-445 are set before
            // the walk, so the reply carries both flags; the delivery the
            // recording carries is the null the pinned TestClient fires,
            // which the production leg reads as the empty field.
            Body = MsgCall("admin_broadcast"),
        };
        yield return new MessageCall
        {
            Label = "the message member is an integer",
            Method = "XmlRpcAlertMethod",
            Host = Host(first),
            Body = MsgCall("admin_broadcast", Raw("message", "<i4>7</i4>")),
        };
        yield return new MessageCall
        {
            Label = "the message is the empty text",
            Method = "XmlRpcAlertMethod",
            Host = Host(first),
            // The empty `<string>` element is the null member, not the empty
            // text: the pinned deserializer boxes it as null — its `_text` is
            // reset at every `<value>` start and assigned only when a text
            // node set it — so 441 reads the null and the walk at 447-453
            // carries it. The delivery the recording carries is the null the
            // pinned TestClient fires, and the production leg's
            // `StringToBytes256(null)` reads as the empty field. The case
            // records that face on the broadcast path; the dialog case below
            // is the one whose delivery turns on the boxing.
            Body = MsgCall("admin_broadcast", Str("message", "")),
        };

        // --- admin_dialog (458-481) ------------------------------------------
        yield return new MessageCall
        {
            Label = "the dialog reaches every root of the host",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            Body = MsgCall("admin_dialog",
                Str("message", "to everyone"), Str("from", Absent.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the dialog reaches every root of a multi-region host",
            Method = "XmlRpcDialogMethod",
            Host = All(),
            Body = MsgCall("admin_dialog",
                Str("message", "to everyone"), Str("from", Absent.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the from member is nil and the deliveries do not change",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            // `SendNotificationToUsersInRegion` (DialogModule.cs 189-195)
            // takes the name and never reads it: the walk sends the message
            // with the modal flag false whatever the `from` says.
            Body = MsgCall("admin_dialog",
                Str("message", "to everyone"), Raw("from", "<nil/>")),
        };
        yield return new MessageCall
        {
            Label = "the from key is missing",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            // 466-467 read both keys before the flag at 470-471.
            Body = MsgCall("admin_dialog", Str("message", "to everyone")),
        };
        yield return new MessageCall
        {
            Label = "the from member is an integer",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            Body = MsgCall("admin_dialog",
                Str("message", "to everyone"), Raw("from", "<i4>3</i4>")),
        };
        yield return new MessageCall
        {
            Label = "the message member is nil",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            // The recording shows the body-to-client contract: the pinned
            // `TestClient.SendAgentAlertMessage` (921-923) fires with the
            // null it is handed. The production `LLClientView`
            // (3232-3244) dereferences the null at 3237 and the
            // per-presence catch (SceneGraph.cs 1457-1464) swallows it, so
            // what a viewer sees is no delivery at all — TB395 records the
            // dereference, and the replay maps the recorded null to the
            // walk Ferroan skips for it.
            Body = MsgCall("admin_dialog",
                Raw("message", "<nil/>"), Str("from", Absent.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the message key is missing",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            // The indexer's null reads as the `<nil/>` member above: the
            // walk swallows the same dereference and the reply keeps both
            // flags.
            Body = MsgCall("admin_dialog", Str("from", Absent.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the message is the empty text",
            Method = "XmlRpcDialogMethod",
            Host = Host(first),
            // The empty `<string>` element is the null member, not the empty
            // text: the pinned deserializer boxes it as null, so the walk at
            // 473-478 carries the null into `SendNotificationToUsersInRegion`
            // and its `SendAgentAlertMessage`, whose production leg
            // dereferences the null at 3237 and the per-presence catch
            // swallows (TB395) — the delivery the recording carries is the
            // null the pinned TestClient fires, and what a viewer sees is
            // nothing. This is the case whose delivery turns on the boxing:
            // an empty text boxed as a string would deliver here and still
            // pass every case above.
            Body = MsgCall("admin_dialog",
                Str("message", ""), Str("from", Absent.ToString())),
        };

        // --- admin_get_opensim_version (2365-2375) ----------------------------
        yield return new MessageCall
        {
            Label = "the version is the build's own",
            Method = "XmlRpcGetOpenSimVersion",
            Host = Host(first),
            Body = MsgCall("admin_get_opensim_version"),
        };
        yield return new MessageCall
        {
            Label = "the version body reads nothing the request carries",
            Method = "XmlRpcGetOpenSimVersion",
            Host = Host(first),
            // The reply is byte-identical to the case above: 2365-2375 reads
            // no request member at all, not even one it ignores.
            Body = MsgCall("admin_get_opensim_version", Str("message", "ignored")),
        };

        // --- admin_get_agent_count (2377-2400) --------------------------------
        yield return new MessageCall
        {
            Label = "the region id names the host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // Two roots count and the child does not: `GetRootAgentCount`
            // (Scene.cs 5703-5705) reads the `m_numRootAgents` counter, which
            // `MakeRootAgent` raised for the two seats and never raised for
            // the child that was never promoted.
            Body = MsgCall("admin_get_agent_count", Str("region_id", RegionOne.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the region name names the host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            Body = MsgCall("admin_get_agent_count", Str("region_name", "Ferroan Messages")),
        };
        yield return new MessageCall
        {
            Label = "the region id names the one-root host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(second),
            Body = MsgCall("admin_get_agent_count", Str("region_id", RegionTwo.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the region id names the empty host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(empty),
            // Zero answers `success` true: the count is the scene's and the
            // scene is there.
            Body = MsgCall("admin_get_agent_count", Str("region_id", RegionEmpty.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the region id names no region",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            Body = MsgCall("admin_get_agent_count", Str("region_id", Absent.ToString())),
        };
        yield return new MessageCall
        {
            Label = "the region name names no region",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            Body = MsgCall("admin_get_agent_count", Str("region_name", "Ferroan Nowhere")),
        };
        yield return new MessageCall
        {
            Label = "the region name differs only in case",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // TryGetScene(string) is a dictionary hit (SceneManager.cs
            // 363-366), so the comparison is ordinal and a case that differs
            // misses.
            Body = MsgCall("admin_get_agent_count", Str("region_name", "ferroan messages")),
        };
        yield return new MessageCall
        {
            Label = "the region id is not a uuid",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // 2482's (UUID)(string) is OpenMetaverse's explicit operator,
            // which throws "Invalid UUID" on text the parse refuses rather
            // than reading the nil uuid; the catch writes the throw's text,
            // so the reply carries the error and no `accepted`.
            Body = MsgCall("admin_get_agent_count", Str("region_id", "not-a-uuid")),
        };
        yield return new MessageCall
        {
            Label = "the region id is an uppercase spelling",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // `(UUID)(string)` at 2482 is case-insensitive — the probe in
            // `fixtures/xmlrpc/literals.json` carries the uppercase spelling
            // through `new UUID` — so the text reaches the miss, and
            // `String.Format` at 2483-2484 writes the *parsed* UUID's own
            // `ToString`, which OpenMetaverse documents as "lowercase and
            // with hyphens", not the caller's text. The case pins both
            // halves: the spelling is accepted, and the miss text is the
            // canonical form — the face an implementation that echoed the
            // caller's string would answer differently.
            Body = MsgCall("admin_get_agent_count",
                Str("region_id", "00000691-0000-4000-8000-0000000000FF")),
        };
        yield return new MessageCall
        {
            Label = "the region id carries trailing junk and names the host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // `(UUID)(string)` at 2482 is OpenMetaverse's constructor, not
            // `TryParse`: the `uuid-constructor-spellings` probe records it
            // reading the head and ignoring the tail — `long`, `simple-33`
            // and `hyphenated-38-junk` are each accepted where `TryParse`
            // answers false — so a canonical spelling plus a trailing
            // non-space still names the host and the reply carries the
            // count. The first-pass review's check 7: the acceptance face
            // at this call site, measured end to end through the plugin's
            // own dispatch rather than read off the type's other call
            // sites.
            Body = MsgCall("admin_get_agent_count",
                Str("region_id", RegionOne.ToString() + "x")),
        };
        yield return new MessageCall
        {
            Label = "the region id carries trailing junk and names no region",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // The same acceptance on the miss face: the head parses to the
            // absent region's uuid, the manager misses, and 2483-2484
            // writes the parsed UUID's canonical form — the tail is not in
            // the text.
            Body = MsgCall("admin_get_agent_count",
                Str("region_id", Absent.ToString() + "x")),
        };
        yield return new MessageCall
        {
            Label = "the flat region id carries trailing junk and names the host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // The flat spelling's tail is the one face the nineteen
            // spellings left unmeasured: `simple-33` carries a hex tail,
            // this one carries a non-hex tail, which the hyphenated face
            // accepts (`hyphenated-38-junk` ends in `z`). The head is
            // RegionOne's own flat form, derived from its spelling rather
            // than typed as a literal (`UUID` carries no
            // `ToString(format)` overload), so the reply carries the count.
            Body = MsgCall("admin_get_agent_count",
                Str("region_id", RegionOne.ToString().Replace("-", "") + "x")),
        };
        yield return new MessageCall
        {
            Label = "no region parameter at all",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // `CheckRegionParams` (2460-2473) sets `accepted` false before it
            // throws, and the catch at 232-239 does not clear it: the one
            // pre-throw member of the five bodies.
            Body = MsgCall("admin_get_agent_count"),
        };
        yield return new MessageCall
        {
            Label = "the region id member is an integer",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // The cast inside the condition at 2463 throws before `accepted`
            // exists, so the reply carries the cast fault and no flag.
            Body = MsgCall("admin_get_agent_count", Raw("region_id", "<i4>5</i4>")),
        };
        yield return new MessageCall
        {
            Label = "the region id is empty and the name names the empty host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(empty),
            // 2480's IsNullOrEmpty test fails on an empty value, so the
            // branch falls through to the name rather than answering a miss.
            Body = MsgCall("admin_get_agent_count",
                Str("region_id", ""), Str("region_name", "Ferroan Empty")),
        };
        yield return new MessageCall
        {
            Label = "the id and the name name different regions and the id wins",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            // 2479 tests `region_id` first; the name is read only when the id
            // is absent or empty, so the count is the id's region's — two —
            // and not the name's — one.
            Body = MsgCall("admin_get_agent_count",
                Str("region_id", RegionOne.ToString()), Str("region_name", "Ferroan Neighbour")),
        };
        yield return new MessageCall
        {
            Label = "the region id member is nil and the name names the host",
            Method = "XmlRpcGetAgentCount",
            Host = Host(first),
            Body = MsgCall("admin_get_agent_count",
                Raw("region_id", "<nil/>"), Str("region_name", "Ferroan Messages")),
        };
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

    // ---------------------------------------------------------------- reset land

    /// <summary>The password every reset case carries, as the checks require.</summary>
    const string ResetPassword = "s3cret-pass";

    /// <summary>The group every writing case writes: distinct from the three seeds.</summary>
    const string ResetGroup = "00000000-0000-4000-8000-0000000000c1";

    /// <summary>The music URL every writing case writes.</summary>
    const string ResetMusic = "http://reset.test/stream";

    /// <summary>The flags value every writing case writes, 0xDEADBEEF.</summary>
    const string ResetFlags = "3735928559";

    /// <summary>The log lines the fixture captures, installed before the cases run.</summary>
    static readonly CapturingLoggerFactory s_resetLogs = new();

    /// <summary>
    /// <c>reset-land.json</c>: <c>XmlRpcResetLand</c>
    /// (<c>RemoteAdminPlugin.cs</c> 2265-2309) run through the plugin's own
    /// <c>InvokeXmlRpcMethod</c> against a real pinned <c>Scene</c> whose
    /// <c>LandChannel</c> is a pinned <c>LandManagementModule</c> holding three
    /// seeded parcels, so the reply, the two log lines and the written store
    /// all come from the pinned code and not from a reading of it. Each case
    /// builds a fresh world, posts one request struct and records the reply's
    /// bytes and members, the captured log lines, and every parcel's state
    /// after the call — the fields the method writes and the identity of each
    /// <c>LandData</c>, which <c>UpdateLandObject</c> (LandManagementModule.cs
    /// 252-275) swaps for a copy.
    ///
    /// The two culture-shaped outputs — a <c>DateTime</c> member's
    /// <c>ToString()</c> and a <c>UInt32.TryParse</c> — are recorded under
    /// en-US, fixed here so the recording is the same on every host. The pin
    /// in production reads the machine's culture; Ferroan matches the fixed one
    /// and docs/found/Q696.md records the choice.
    /// </summary>
    static JsonNode ResetLandCases(string revision)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        LoggerProvider.LoggerFactory = s_resetLogs;

        var root = new JsonObject
        {
            ["revision"] = revision,
            ["culture"] = "en-US",
        };
        root["world"] = new JsonObject
        {
            ["region_size_metres"] = 16,
            ["parcels"] = WorldSeed(),
        };
        var cases = new JsonArray();
        foreach (var (label, members, secondParam) in ResetCaseList())
        {
            var world = BuildResetWorld();
            var plugin = Plugin(ResetPassword, []);
            // The real method writes through `m_application.SceneManager.ForEachScene`
            // (2291), and the uninitialised plugin carries null there: the stub
            // below answers that one read with a scene holding the fixture's world.
            InstallSceneApplication(plugin, world.Scene);
            var body = secondParam ? ResetCallWithSecond(members) : ResetCall(members);
            var request = Parse(body);
            var caller = new IPEndPoint(IPAddress.Loopback, 50000);
            // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler
            // the caller, the URL and the forwarded-for header as Params 1 to 3.
            request.Params.Add(caller);
            request.Params.Add(new Uri("http://192.0.2.1:9000/"));
            request.Params.Add(null);
            // The LandData references before the call: UpdateLandObject swaps
            // each for a copy (265), so the swap shows as a changed reference.
            var before = world.Land.AllParcels().ToDictionary(land => land, land => land.LandData);
            s_resetLogs.Lines.Clear();
            var ran = new[] { false };
            var reply = InvokeReset(plugin, request, caller, ran);
            var bytes = Serialize(reply);
            cases.Add(new JsonObject
            {
                ["label"] = label,
                ["request"] = Encoding.UTF8.GetString(body),
                ["body_ran"] = ran[0],
                ["reply_hex"] = Convert.ToHexStringLower(bytes),
                ["reply"] = Encoding.UTF8.GetString(bytes),
                ["reply_members"] = Members(reply),
                ["logs"] = new JsonArray(s_resetLogs.Lines.Select(line => (JsonNode)line.Text).ToArray()),
                ["parcels"] = ParcelStates(world.Land, before),
            });
        }
        root["cases"] = cases;
        root["uuid_probes"] = UuidProbes();
        root["u32_probes"] = U32Probes();
        return root;
    }

    /// <summary>One request struct per case: the members beyond the password.</summary>
    static IEnumerable<(string Label, string Members, bool SecondParam)> ResetCaseList()
    {
        yield return ("all three members are written",
            Str("group", ResetGroup) + Str("music", ResetMusic) + Str("flags", ResetFlags), false);
        yield return ("only the group member is written", Str("group", ResetGroup), false);
        yield return ("only the music member is written", Str("music", ResetMusic), false);
        yield return ("only the flags member is written", Str("flags", ResetFlags), false);
        yield return ("no member beyond the password is written", "", false);

        // The group's parse: a failure leaves the flag false and the parcel
        // untouched (2274-2275), which the zero-uuid case tells apart from a
        // write of zero.
        yield return ("the group text is not a uuid", Str("group", "not-a-uuid"), false);
        yield return ("the group is the zero uuid", Str("group", "00000000-0000-0000-0000-000000000000"), false);
        yield return ("the group is the dashed spelling in upper case", Str("group", ResetGroup.ToUpperInvariant()), false);
        yield return ("the group is the compact spelling", Str("group", "000000000000400080000000000000c1"), false);
        yield return ("the group carries a trailing space", Str("group", ResetGroup + " "), false);
        yield return ("the group carries a leading space", Str("group", " " + ResetGroup), false);
        yield return ("the group carries a trailing tab", Str("group", ResetGroup + "\t"), false);
        yield return ("the group is a compact id with a tail", Str("group", "000000000000400080000000000000c10"), false);
        yield return ("the group is braced", Str("group", "{" + ResetGroup + "}"), false);
        yield return ("the group member is empty", Str("group", ""), false);
        yield return ("the group is an integer member", Raw("group", "<i4>5</i4>"), false);
        yield return ("the group is a boolean member", Raw("group", "<boolean>1</boolean>"), false);
        yield return ("the group member is nil", Raw("group", "<nil/>"), false);

        // The flags' parse: UInt32.TryParse (2283-2284), the NUL and Unicode
        // faces the shared rule carries, and the width edges.
        yield return ("the flags are the uint32 maximum", Str("flags", "4294967295"), false);
        yield return ("the flags are past the uint32 maximum", Str("flags", "4294967296"), false);
        yield return ("the flags are negative", Str("flags", "-1"), false);
        yield return ("the flags are minus zero", Str("flags", "-0"), false);
        yield return ("the flags carry a leading plus", Str("flags", "+305419896"), false);
        yield return ("the flags carry surrounding spaces", Str("flags", " 305419896 "), false);
        yield return ("the flags are decimal text", Str("flags", "5.5"), false);
        yield return ("the flags are hex text", Str("flags", "0x10"), false);
        yield return ("the flags member is empty", Str("flags", ""), false);
        yield return ("the flags are an integer member", Raw("flags", "<i4>305419896</i4>"), false);
        yield return ("the flags are a boolean member", Raw("flags", "<boolean>1</boolean>"), false);
        yield return ("the flags member is nil", Raw("flags", "<nil/>"), false);
        yield return ("the flags are a whole double member", Raw("flags", "<double>7</double>"), false);
        yield return ("the flags are a double member with a fraction", Raw("flags", "<double>305419896.75</double>"), false);
        // A NUL travels as a character reference: the wire refuses the literal
        // character, and the pinned reader decodes the reference to it (the
        // login fixture records the same grammar on <i4> text).
        yield return ("the flags carry a trailing NUL", Raw("flags", "<string>305419896&#0;</string>"), false);
        yield return ("the flags carry an interior NUL", Raw("flags", "<string>305&#0;19896</string>"), false);
        yield return ("the flags are Unicode digits", Str("flags", "١٢٣"), false);

        // The music's faces: any member that is present and not null is a
        // write (2276-2281), its text however the deserializer boxed it — and
        // the empty element above is not one, the deserializer boxing it as
        // the null the guard skips (docs/found/Q696.md).
        yield return ("the music member is empty", Str("music", ""), false);
        yield return ("the music member is nil", Raw("music", "<nil/>"), false);
        // The whitespace faces beside the empty ones: the deserializer
        // captures text only from Text nodes, and the recording shows the
        // pinned reader capturing none for whitespace-only content — these
        // members box null exactly as the empty one does. The
        // non-breaking-space face pins the whitespace set (a character XML
        // does not call whitespace is captured, and the member is a write of
        // it), and the padded face pins the capture as verbatim.
        yield return ("the music member is a single space", Str("music", " "), false);
        yield return ("the music member is whitespace bare value",
            Raw("music", "  "), false);
        yield return ("the music member is a non-breaking space",
            Str("music", "\u00a0"), false);
        yield return ("the music member is space-padded text", Str("music", " x "), false);
        yield return ("the music is a boolean member", Raw("music", "<boolean>0</boolean>"), false);
        yield return ("the music is an integer member", Raw("music", "<i4>5</i4>"), false);
        yield return ("the music is a double member", Raw("music", "<double>2.5</double>"), false);
        yield return ("the music is a dateTime member", Raw("music", "<dateTime.iso8601>20261215T10:30:00</dateTime.iso8601>"), false);
        yield return ("the music is a base64 member", Raw("music", "<base64>aGVsbG8=</base64>"), false);
        yield return ("the music is an array member",
            Raw("music", "<array><data><value><string>x</string></value></data></array>"), false);
        yield return ("the music is a struct member",
            Raw("music", "<struct><member><name>a</name><value><string>b</string></value></member></struct>"), false);

        yield return ("a second parameter is ignored", Str("group", ResetGroup), true);
    }

    /// <summary>One reset request: the password first, then the case's members.</summary>
    static byte[] ResetCall(string members) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>admin_reset_land</methodName><params><param><value><struct>"
        + Str("password", ResetPassword) + members
        + "</struct></value></param></params></methodCall>");

    /// <summary>The same struct with a second parameter, which Params[0] ignores.</summary>
    static byte[] ResetCallWithSecond(string members) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>admin_reset_land</methodName><params>"
        + "<param><value><struct>" + Str("password", ResetPassword) + members + "</struct></value></param>"
        + "<param><value><string>ignored</string></value></param>"
        + "</params></methodCall>");

    /// <summary>
    /// <c>InvokeXmlRpcMethod</c> with the plugin's own <c>XmlRpcResetLand</c>
    /// as the body, so the reply is what the server answers and a throw inside
    /// the method lands in the pin's catch (232-239) rather than in the fixture.
    /// </summary>
    static XmlRpcResponse InvokeReset(object plugin, XmlRpcRequest request, IPEndPoint caller, bool[] ran) =>
        InvokeTrackedBody(plugin, request, caller, ran, "XmlRpcResetLand");

    /// <summary>
    /// <c>InvokeXmlRpcMethod</c> (215-242) with a named body of the plugin as
    /// the method, so the reply is what the server answers and a throw inside
    /// the body lands in the pin's catch (232-239) rather than in the fixture.
    /// <paramref name="ran"/> says whether the body was reached at all, which is
    /// how a reply that stopped at the checks is told from one that ran to its
    /// last line. The four-argument <c>InvokeBody</c> above is the P5.75b rows'
    /// own copy of the same door without that flag, and looks its body up as
    /// public or private because <c>XmlRpcDialogMethod</c> 458 is public; this
    /// one is named apart from it rather than folded into it, because folding
    /// would change how two other rows' fixtures are recorded.
    /// </summary>
    static XmlRpcResponse InvokeTrackedBody(
        object plugin, XmlRpcRequest request, IPEndPoint caller, bool[] ran, string bodyName)
    {
        var invoke = typeof(RemoteAdminPlugin).GetMethod(
            "InvokeXmlRpcMethod", BindingFlags.Instance | BindingFlags.NonPublic);
        if (invoke is null)
            throw new InvalidOperationException("InvokeXmlRpcMethod is not on RemoteAdminPlugin");
        var body = typeof(RemoteAdminPlugin).GetMethod(
            bodyName, BindingFlags.Instance | BindingFlags.NonPublic);
        if (body is null)
            throw new InvalidOperationException($"{bodyName} is not on RemoteAdminPlugin");
        Action<XmlRpcRequest, XmlRpcResponse, IPEndPoint> bodyCall = (req, resp, ep) =>
        {
            ran[0] = true;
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
            return (XmlRpcResponse)invoke.Invoke(plugin, [request, caller, bodyCall]);
        }
        catch (TargetInvocationException error) when (error.InnerException is not null)
        {
            throw error.InnerException;
        }
    }

    /// <summary>Every parcel's state after the call, in local-id order.</summary>
    static JsonArray ParcelStates(LandManagementModule world, Dictionary<ILandObject, LandData> before)
    {
        var array = new JsonArray();
        foreach (var land in world.AllParcels().OrderBy(p => p.LandData.LocalID))
        {
            array.Add(new JsonObject
            {
                ["local_id"] = land.LandData.LocalID,
                ["name"] = land.LandData.Name,
                ["owner"] = land.LandData.OwnerID.ToString(),
                ["group"] = land.LandData.GroupID.ToString(),
                ["music_url"] = land.LandData.MusicURL,
                ["flags"] = (long)land.LandData.Flags,
                ["is_group_owned"] = land.LandData.IsGroupOwned,
                ["landdata_replaced"] = !ReferenceEquals(before.GetValueOrDefault(land), land.LandData),
            });
        }
        return array;
    }

    /// <summary>The three seeded parcels, as the world is built and as the fixture records them.</summary>
    static JsonArray WorldSeed()
    {
        var array = new JsonArray();
        var localId = 1;
        foreach (var spec in ResetSeeds())
        {
            array.Add(new JsonObject
            {
                ["local_id"] = localId++,
                ["name"] = spec.Name,
                ["owner"] = spec.Owner.ToString(),
                ["group"] = spec.Group.ToString(),
                ["music_url"] = spec.Music,
                ["flags"] = (int)spec.Flags,
                ["is_group_owned"] = false,
            });
        }
        return array;
    }

    /// <summary>
    /// The fixture's world: a 16 m region — four cells per side at the four-metre
    /// land unit — and three parcels in X bands, each with its own owner, group,
    /// music and flags so a write to any one field of any one parcel is
    /// observable. The East band seeds the empty music URL, so a music write and
    /// a music clear are both distinguishable from every other seed.
    /// </summary>
    static FixtureWorld BuildResetWorld()
    {
        // `RegionInfo` is qualified: `System.Globalization` — in scope for the
        // fixed culture — carries a type of the same name.
        var info = new OpenSim.Framework.RegionInfo();
        info.RegionName = "ResetLandFixture";
        info.RegionSizeX = 16;
        info.RegionSizeY = 16;
        var scene = new Scene(info);
        var land = new LandManagementModule();
        // AddRegion's last call registers the two land console commands through
        // MainConsole.Instance; the stock host installs it at startup and the
        // fixture is not the host, so a stub stands in. Nothing the reset
        // touches reads the commands back.
        MainConsole.Instance = new StubConsole();
        land.AddRegion(scene);
        var parcels = new List<ILandObject>();
        foreach (var spec in ResetSeeds())
        {
            var parcel = new LandObject(spec.Owner, false, scene);
            parcel.LandData.Name = spec.Name;
            parcel.LandData.GroupID = spec.Group;
            parcel.LandData.MusicURL = spec.Music;
            parcel.LandData.Flags = spec.Flags;
            var bitmap = new bool[4, 4];
            for (var x = spec.FirstColumn; x < spec.LastColumnExclusive; x++)
                for (var y = 0; y < 4; y++)
                    bitmap[x, y] = true;
            parcel.SetLandBitmap(bitmap);
            land.AddLandObject(parcel);
            parcels.Add(parcel);
        }
        return new FixtureWorld { Scene = scene, Land = land, Parcels = parcels };
    }

    /// <summary>The seeds, in the order AddLandObject gives them local ids 1 to 3.</summary>
    static ResetSeed[] ResetSeeds() =>
    [
        new()
        {
            Name = "West Band",
            Owner = new UUID("00000000-0000-4000-8000-0000000000a1"),
            Group = new UUID("00000000-0000-4000-8000-0000000000b1"),
            Music = "http://west.test/stream",
            Flags = 0x101,
            FirstColumn = 0,
            LastColumnExclusive = 1,
        },
        new()
        {
            Name = "Middle Band",
            Owner = new UUID("00000000-0000-4000-8000-0000000000a2"),
            Group = new UUID("00000000-0000-4000-8000-0000000000b2"),
            Music = "http://middle.test/stream",
            Flags = 0x202,
            FirstColumn = 1,
            LastColumnExclusive = 2,
        },
        new()
        {
            Name = "East Band",
            Owner = new UUID("00000000-0000-4000-8000-0000000000a3"),
            Group = new UUID("00000000-0000-4000-8000-0000000000b3"),
            Music = "",
            Flags = 0x404,
            FirstColumn = 2,
            LastColumnExclusive = 4,
        },
    ];

    /// <summary>
    /// Installs the stub <c>m_application</c> the cases whose body reaches the
    /// scene need: the field is null on an uninitialised plugin, and
    /// <c>XmlRpcResetLand</c> writes through
    /// <c>m_application.SceneManager.ForEachScene</c> (2291) while
    /// <c>XmlRpcUserExistsMethod</c> reads
    /// <c>CurrentOrFirstScene</c> three times (1280, 1282, 1291). A real
    /// <c>SceneManager</c> holding the fixture's scene answers both — the same
    /// class the region's own host installs — and a proxy for the interface
    /// answers the one property they read; any other member throws, so an
    /// unnoticed dependency cannot pass silently.
    /// </summary>
    static void InstallSceneApplication(object plugin, Scene scene)
    {
        var manager = new SceneManager();
        manager.Add(scene);
        var application = SceneProxy.For<OpenSim.Region.Framework.Interfaces.IOpenSimBase>(
            (method, args) => method switch
            {
                "get_SceneManager" => manager,
                _ => throw new NotSupportedException(
                    $"IOpenSimBase.{method} is not part of the reset fixture"),
            });
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)
            .SetValue(plugin, application);
    }

    /// <summary>
    /// <c>UUID.TryParse</c>'s acceptance over the spellings the reset cases and
    /// Ferroan's port meet, recorded from the pinned
    /// <c>UtopiaSkye.OpenMetaverse</c> 1.2.9 itself: the text, whether it
    /// parsed, and the parsed id's <c>ToString()</c>.
    /// </summary>
    static JsonArray UuidProbes()
    {
        var array = new JsonArray();
        foreach (var text in new[]
        {
            ResetGroup,
            ResetGroup.ToUpperInvariant(),
            "000000000000400080000000000000c1",
            " " + ResetGroup + " ",
            ResetGroup + " ",
            ResetGroup + "\t",
            "\t" + ResetGroup,
            ResetGroup + "x",
            "000000000000400080000000000000c10",
            "{" + ResetGroup + "}",
            "urn:uuid:" + ResetGroup,
            "",
            " ",
            "not-a-uuid",
            "00000000-0000-4000-8000-0000000000c",
            "0000000-0000-4000-8000-0000000000c1",
            "zzzzzzzz-zzzz-4zzz-8zzz-zzzzzzzzzzzz",
            "00000000-0000-0000-0000-000000000000",
        })
        {
            var entry = new JsonObject { ["text"] = text };
            if (UUID.TryParse(text, out var id))
            {
                entry["parsed"] = true;
                entry["value"] = id.ToString();
            }
            else
            {
                entry["parsed"] = false;
            }
            array.Add(entry);
        }
        return array;
    }

    /// <summary>
    /// <c>UInt32.TryParse</c>'s acceptance over the same faces, under the fixed
    /// en-US culture: the text, whether it parsed, and the value.
    /// </summary>
    static JsonArray U32Probes()
    {
        var array = new JsonArray();
        foreach (var text in new[]
        {
            "0",
            "5",
            "+5",
            "-0",
            "-00",
            "-1",
            " 5 ",
            "5 ",
            " 5",
            "5\0",
            "5 \0",
            "\05",
            "5\0 ",
            "5.5",
            ".5",
            "5.",
            "0x10",
            "1,024",
            "4294967295",
            "4294967296",
            "99999999999999999999",
            "\u0661\u0662\u0663",
            "\uff11\uff12\uff13",
            "",
            " ",
            "+",
            "-",
            "1e3",
            "1_0",
            "\u00a05",
            "5\u00a0",
        })
        {
            var entry = new JsonObject { ["text"] = text };
            if (uint.TryParse(text, out var value))
            {
                entry["parsed"] = true;
                entry["value"] = (long)value;
            }
            else
            {
                entry["parsed"] = false;
            }
            array.Add(entry);
        }
        return array;
    }

    // ---------------------------------------------------------------- user exists

    // Public, not private: `UserExistsSeed` below is a namespace-level type and
    // reads the password default through `Program.`.

    /// <summary>The password every user-exists case carries, as the checks require.</summary>
    public const string UserExistsPassword = "s3cret-pass";

    /// <summary>The password the one failing-auth case carries.</summary>
    public const string UserExistsWrongPassword = "not-the-password";

    /// <summary>
    /// The scope id the fixture scene carries. <c>XmlRpcUserExistsMethod</c>
    /// reads it at 1280 and hands it to the account lookup at 1282, so a
    /// recording that names it says which scope the answer came from.
    /// </summary>
    public const string UserExistsScope = "00000000-0000-4000-8000-000000000d01";

    /// <summary>The log lines the user-exists cases capture.</summary>
    static readonly CapturingLoggerFactory s_userExistsLogs = new();

    /// <summary>
    /// <c>user-exists.json</c>: <c>XmlRpcUserExistsMethod</c>
    /// (<c>RemoteAdminPlugin.cs</c> 1264-1301, registered as
    /// <c>admin_exists_user</c> at 146) run through the plugin's own
    /// <c>InvokeXmlRpcMethod</c> (215-242), so every reply here is what the
    /// server answers and a throw inside the body lands in the pin's catch
    /// (232-239) rather than in the fixture. Each case builds a fresh scene
    /// carrying the case's own two services, posts one request struct and
    /// records the reply's bytes and members, the <c>[RADMIN]:</c> lines the
    /// method and its two guards wrote, and the calls its services took.
    ///
    /// <c>Login</c> is a <c>DateTime</c> on the service boundary (1291-1293)
    /// and a <c>ToString()</c> cell on the wire between the grid-user service
    /// and the region (IGridUserService.cs 72-73, 95), so every case that
    /// reaches a row also records the cell that row carries: the text Ferroan
    /// parses to answer <c>lastlogin</c>, and not an integer the fixture chose.
    ///
    /// The culture is fixed to en-US for the run and the previous one restored
    /// after it, because the cell is a <c>DateTime.ToString()</c>. A section
    /// that pins a culture and leaves it pinned changes what the next section
    /// in <c>Main</c>'s initializer records.
    /// </summary>
    static JsonNode UserExistsCases(string revision)
    {
        var culture = CultureInfo.CurrentCulture;
        var uiCulture = CultureInfo.CurrentUICulture;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            LoggerProvider.LoggerFactory = s_userExistsLogs;

            var root = new JsonObject
            {
                ["revision"] = revision,
                ["culture"] = "en-US",
                ["scope_id"] = UserExistsScope,
            };
            var cases = new JsonArray();
            foreach (var spec in UserExistsSeeds())
                cases.Add(UserExistsCase(spec));
            root["cases"] = cases;
            root["login"] = LoginProbes();
            return root;
        }
        finally
        {
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = uiCulture;
        }
    }

    /// <summary>One case: a fresh scene, one request, and what came back.</summary>
    static JsonObject UserExistsCase(UserExistsSeed spec)
    {
        var region = new RegionInfo();
        region.RegionName = "UserExistsFixture";
        region.ScopeID = new UUID(UserExistsScope);
        var scene = new Scene(region);

        var accounts = new StubAccountService();
        if (spec.Account is { } account)
            accounts.ByName[(account.First, account.Last)] = account.Principal;

        var gridUsers = new StubGridUserService();
        if (spec.Row is { } row)
            gridUsers.ById[row.UserID] = row;

        // The case that names a service which does not answer swaps the stub for
        // the pin's own connector, whose failure path is the one a region meets
        // in production: an empty server URI leaves the POST's target relative,
        // the connector's catch takes whatever comes of it
        // (UserAccountServicesConnector.cs 382-385), and SendAndGetReply hands
        // the method a null account at 398 — the answer a service that does not
        // answer gives, and byte-identical to a name the service holds no row
        // for. Nothing here reaches the network.
        object accountService = spec.SilentAccounts
            ? new OpenSim.Services.Connectors.UserAccountServicesConnector(string.Empty)
            : accounts;

        SetField(scene, "m_UserAccountService", accountService);
        SetField(scene, "m_GridUserService", gridUsers);

        // The plugin is configured with the good password in every case,
        // including the two the request fails on: the guard at 253 compares the
        // member against `m_requiredPassword`, so configuring the plugin with
        // the case's own password would make the wrong-password case pass.
        var plugin = Plugin(UserExistsPassword, []);
        InstallSceneApplication(plugin, scene);

        var body = UserExistsCall(spec.Password, spec.Members);
        var request = Parse(body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);

        s_userExistsLogs.Lines.Clear();
        var ran = new[] { false };
        var reply = InvokeTrackedBody(plugin, request, caller, ran, "XmlRpcUserExistsMethod");
        var bytes = Serialize(reply);
        // The catch at 232-239 writes `e.Message` into the reply's `error`
        // member and into the log line beside the stack trace, so the reply is
        // what proves the cut below took the message and not part of the trace
        // or none of it.
        var error = (reply.Value as Hashtable)?["error"] as string;

        var calls = new JsonArray();
        foreach (var line in accounts.Calls)
            calls.Add(line);
        foreach (var line in gridUsers.Calls)
            calls.Add(line);

        return new JsonObject
        {
            ["label"] = spec.Label,
            ["request"] = Encoding.UTF8.GetString(body),
            ["body_ran"] = ran[0],
            ["reply_hex"] = Convert.ToHexStringLower(bytes),
            ["reply"] = Encoding.UTF8.GetString(bytes),
            ["reply_members"] = Members(reply),
            ["logs"] = RadminLines(s_userExistsLogs, "admin_exists_user", error),
            ["account_service"] = spec.SilentAccounts
                ? "UserAccountServicesConnector with an empty server URI"
                : "StubAccountService",
            ["service_calls"] = calls,
            // The two cells the method reads off the wire on its way to the
            // answer: the account's PrincipalID (1282, read by
            // `UUID.TryParse` at IUserAccountService.cs 133-134) and the grid
            // user's Login (1291-1293, a `ToString()` cell at
            // IGridUserService.cs 95). A replay serves both and compares the
            // reply, so the recording names the input rather than the answer.
            ["principal"] = spec.Account is { } seeded ? seeded.Principal.ToString() : null,
            ["login_cell"] = spec.Row is { } loginRow ? StubGridUserService.LoginCell(loginRow) : null,
        };
    }

    /// <summary>
    /// The captured lines that belong to the method under test. A service the
    /// case reaches through the pin's own connector writes debug lines of its
    /// own, and one of them carries the host's URI or socket text rather than
    /// the pin's, so the fixture keeps the <c>[RADMIN]:</c> lines the body and
    /// its two guards write (1266, 1300, 234-235, 248, 255) and nothing else.
    ///
    /// A failure line's trace half is cut by <see cref="RadminLine"/>, as Q688
    /// recorded it, and Q839 extended the cut to every recording that holds a
    /// failure line, which is why none of them records a frame now.
    /// </summary>
    static JsonArray RadminLines(
        CapturingLoggerFactory logs, string method, string? error)
    {
        const string prefix = "[RADMIN]: ";
        var array = new JsonArray();
        foreach (var (level, text) in logs.Lines)
        {
            if (!text.StartsWith(prefix, StringComparison.Ordinal))
                continue;
            array.Add(RadminLine(text, method, error));
        }
        return array;
    }

    /// <summary>
    /// One captured line for a recording that also holds the reply: the
    /// method's failure line with its trace half cut, every other line exactly
    /// as captured.
    ///
    /// A line from the pin's catch at 234-235 carries the exception's stack
    /// trace after its message, and the trace names this file's own line
    /// numbers and the compiler's closure numbering: it moves when code
    /// anywhere above it moves, it is not reproducible between builds, and it
    /// is not in a reply. Ferroan logs the message alone, as Q688 recorded it,
    /// so the trace half is cut here. Q839 measured the trace moving between
    /// runs as well: under load the runtime dropped this tool's own frame out
    /// of the exception's materialized trace, so two recordings of the same
    /// answer differed by those frames alone (docs/found/Q839.md).
    ///
    /// The cut is checked against the reply's own <c>error</c> member rather
    /// than trusted, so a message carrying the trace's own leading spaces — or
    /// a cut that took too much of one — throws in the recording instead of
    /// reddening a replay that would read it as an agreement.
    /// </summary>
    static string RadminLine(string text, string method, string? error)
    {
        var failed = $"[RADMIN]: Method {method} failed.  Exception ";
        if (!text.StartsWith(failed, StringComparison.Ordinal))
            return text;
        var message = text[failed.Length..];
        // .NET frames each stack line with three spaces and the word `at`.
        var trace = message.IndexOf("   at ", StringComparison.Ordinal);
        if (trace >= 0)
            message = message[..trace];
        if (!string.Equals(message, error, StringComparison.Ordinal))
            throw new InvalidOperationException(
                $"the catch line's message half is {message.Length} characters "
                + $"and the reply's error member is {error?.Length.ToString() ?? "absent"}");
        return failed + message;
    }

    /// <summary>One request struct for the method, with or without the password.</summary>
    static byte[] UserExistsCall(string password, string members)
    {
        var lead = password is null ? "" : Str("password", password);
        return Encoding.UTF8.GetBytes(
            "<methodCall><methodName>admin_exists_user</methodName><params>"
            + "<param><value><struct>" + lead + members + "</struct></value></param>"
            + "<param><value><string>ignored</string></value></param>"
            + "</params></methodCall>");
    }

    /// <summary>
    /// The cases, in the order the fixture records them: the answers the body
    /// gives for each thing the account lookup can return, the service that does
    /// not answer, and the ways the request fails the checks before the body
    /// reads a name.
    /// </summary>
    static UserExistsSeed[] UserExistsSeeds()
    {
        var taken = new UUID("00000000-0000-4000-8000-000000000e01");
        var ghost = new UUID("00000000-0000-4000-8000-000000000e02");
        var silent = new UUID("00000000-0000-4000-8000-000000000e03");
        return
        [
            new()
            {
                Label = "a name the account service holds and the grid user has a login for",
                Members = Str("user_firstname", "Alpha") + Str("user_lastname", "Avatar"),
                Account = ("Alpha", "Avatar", taken),
                Row = new GridUserInfo
                {
                    UserID = taken.ToString(),
                    Login = Util.ToDateTime(1_700_000_000),
                },
            },
            new()
            {
                Label = "a user who has never logged in",
                Members = Str("user_firstname", "Gamma") + Str("user_lastname", "Ghost"),
                Account = ("Gamma", "Ghost", ghost),
                // The epoch is what the grid user's own rule answers for a row
                // whose stored Login is not an integer: GridUserService.ToInfo
                // leaves it at Util.UnixEpoch (GridUserService.cs 200-203).
                Row = new GridUserInfo { UserID = ghost.ToString(), Login = Util.UnixEpoch },
            },
            new()
            {
                Label = "a name no account holds",
                Members = Str("user_firstname", "Nobody") + Str("user_lastname", "Here"),
            },
            new()
            {
                Label = "an account whose grid-user row is missing",
                Members = Str("user_firstname", "Beta") + Str("user_lastname", "User"),
                Account = ("Beta", "User", taken),
            },
            new()
            {
                Label = "an account service that does not answer",
                Members = Str("user_firstname", "Zeta") + Str("user_lastname", "Silent"),
                Account = ("Zeta", "Silent", silent),
                SilentAccounts = true,
            },
            new()
            {
                Label = "the first name is missing",
                Members = Str("user_lastname", "Avatar"),
            },
            new()
            {
                Label = "the last name is missing",
                Members = Str("user_firstname", "Alpha"),
            },
            new()
            {
                Label = "the first name is empty",
                Members = Raw("user_firstname", "<string></string>") + Str("user_lastname", "Avatar"),
            },
            new()
            {
                Label = "the last name is nil",
                Members = Str("user_firstname", "Alpha") + Raw("user_lastname", "<nil/>"),
            },
            new()
            {
                Label = "the password is wrong",
                Password = UserExistsWrongPassword,
                Members = Str("user_firstname", "Alpha") + Str("user_lastname", "Avatar"),
            },
            new()
            {
                Label = "the password is missing",
                Password = null,
                Members = Str("user_firstname", "Alpha") + Str("user_lastname", "Avatar"),
            },
        ];
    }

    /// <summary>
    /// D37's two spellings, measured from the pinned runtime rather than written
    /// down: the instant, the text <c>DateTime.ToString()</c> writes under en-US
    /// and under the invariant culture, and whether <c>DateTime.TryParse</c>
    /// reads each back to the same ticks. A region parses either
    /// (IGridUserService.cs 72-73), so these are the texts Ferroan's parser has
    /// to accept, and the read-back is the proof that both spellings name the
    /// instant the cell came from.
    ///
    /// The read-back is compared in ticks and not through <c>Util.ToUnixTime</c>:
    /// the text carries no zone, so <c>TryParse</c> gives
    /// <c>DateTimeKind.Unspecified</c> and <c>ToUniversalTime</c> would shift it
    /// by the host's own offset.
    /// </summary>
    static JsonNode LoginProbes()
    {
        var spellings = new JsonArray();
        foreach (var seconds in new long[] { 0, 1, -1, 1_700_000_000, int.MaxValue })
        {
            var stamp = Util.ToDateTime((int)seconds);
            var enUs = stamp.ToString(CultureInfo.GetCultureInfo("en-US"));
            var invariant = stamp.ToString(CultureInfo.InvariantCulture);
            spellings.Add(new JsonObject
            {
                ["unix"] = seconds,
                ["en_us"] = enUs,
                ["invariant"] = invariant,
                ["en_us_reads_back"] = ReadsBackAs(enUs, stamp.Ticks),
                ["invariant_reads_back"] = ReadsBackAs(invariant, stamp.Ticks),
            });
        }
        return new JsonObject
        {
            ["spellings"] = spellings,
            ["epoch_unix"] = Util.ToUnixTime(Util.UnixEpoch),
        };
    }

    /// <summary>Whether <c>DateTime.TryParse</c> reads <paramref name="text"/> back to the given ticks.</summary>
    static bool ReadsBackAs(string text, long ticks) =>
        DateTime.TryParse(text, CultureInfo.InvariantCulture, DateTimeStyles.None, out var parsed)
        && parsed.Ticks == ticks;

    // ---------------------------------------------------------------- create user

    /// <summary>
    /// The scope the create-user fixture scene carries. <c>XmlRpcCreateUserMethod</c>
    /// reads it off the scene at 1197 and hands it to the account lookup (2570)
    /// and the position lookup (1201), so a recording that names it says which
    /// scope both answered for. The default-region lookup is the one call that
    /// does not carry it: <c>CreateUser</c> 2599 asks
    /// <c>GetDefaultRegions(UUID.Zero)</c>, and the recording says so.
    /// </summary>
    public const string CreateUserScope = "00000000-0000-4000-8000-000000000d02";

    /// <summary>
    /// The scope the fixture's grid regions carry. The pin never compares it —
    /// it reads the region's id off whichever row comes back — so this is the
    /// shape a real grid's rows have, and recording it says what the stub
    /// handed over rather than leaving a reader to assume.
    /// </summary>
    const string CreateUserRegionScope = "00000000-0000-4000-8000-000000000d03";

    /// <summary>The name the fixture scene carries.</summary>
    const string CreateUserSceneName = "CreateUserFixture";

    /// <summary>
    /// The fixture scene's own region id, the last link of the home fallback:
    /// <c>CreateUser</c> 2603-2604 takes it when neither the region at the
    /// request's position nor the grid's default list names a home.
    /// </summary>
    const string CreateUserSceneRegion = "22222222-3333-4444-8555-666666666666";

    /// <summary>The region <c>GetRegionByPosition</c> answers for the cases that seed one.</summary>
    const string CreateUserHomeRegion = "33333333-4444-4555-8666-777777777777";

    /// <summary>The region the grid's default list answers for the cases that seed one.</summary>
    const string CreateUserDefaultRegion = "66666666-7777-4666-8888-999999999999";

    /// <summary>The principal the account service already holds for a taken name.</summary>
    const string CreateUserTakenPrincipal = "00000000-0000-4000-8000-000000000e04";

    /// <summary>
    /// The region coordinates the default request names, in region units.
    /// <c>Util.RegionToWorldLoc</c> (Util.cs 450) is <c>regionCoord &lt;&lt; 8</c>,
    /// so the position lookup at 1201-1202 is asked for 256000, 256000.
    /// </summary>
    const int CreateUserRegionX = 1000;
    const int CreateUserRegionY = 1000;

    /// <summary>The log lines the create-user cases capture.</summary>
    static readonly CapturingLoggerFactory s_createUserLogs = new();

    /// <summary>
    /// The two <c>Debug</c> lines <c>UpdateUserAppearance</c> writes before it
    /// decides no appearance was requested (2710 and 2750). One pair of consts
    /// serves both the cut in <see cref="CreateUserLines"/> and the fixture's
    /// own <c>appearance.cut</c>, so the two cannot drift: a line named there
    /// and not cut here, or cut here and not named there, leaves the recording
    /// asserting a cut it does not make.
    /// </summary>
    const string CreateUserAppearanceEntry = "[RADMIN]: updateUserAppearance";
    const string CreateUserAppearanceAbsent = "[RADMIN]: Appearance update not requested";

    /// <summary>
    /// <c>create-user.json</c>: <c>XmlRpcCreateUserMethod</c>
    /// (<c>RemoteAdminPlugin.cs</c> 1165-1230, registered as
    /// <c>admin_create_user</c> at 144 and as <c>admin_create_user_email</c> at
    /// 145, both names reaching this one body) run through the plugin's own
    /// <c>InvokeXmlRpcMethod</c> (215-242) against a real pinned <c>Scene</c>
    /// whose five services are recording stubs, so the reply, the check order,
    /// the home resolution and the log lines come from the pin and not from a
    /// reading of it.
    ///
    /// <para>
    /// The five services are the ones <c>CreateUser</c> (2564-2568) reads off
    /// the scene. <c>UserAccountService</c> and <c>GridUserService</c> are the
    /// two recording stubs the user-exists cases already carry, with the store
    /// at 2582 and the home write at 2606 implemented for this flow;
    /// <c>GridService</c>, <c>AuthenticationService</c> and <c>InventoryService</c>
    /// are dispatch proxies over the pinned interfaces that answer the one member
    /// each reaches and throw on every other, so an unnoticed dependency cannot
    /// pass silently. All five write into the case's single call list, because
    /// the flow interleaves them — the position lookup at 1201 precedes the
    /// account lookup at 2570, and the default-region lookup at 2599 falls
    /// between the password and the home — and a per-service list concatenated
    /// afterwards would report an order the pin never used.
    /// </para>
    ///
    /// <para>
    /// Two values are not reproducible between runs. The principal
    /// <c>UUID.Random()</c> generates at 2573 is random, so every place a
    /// recording carries it — the reply's bytes and members, the log lines and
    /// the call records — spells it <c>&lt;uuid&gt;</c> through
    /// <see cref="Normalize"/>, the same call <c>create-region.json</c> makes for
    /// a generated region id, and the reply is normalized before it is
    /// hex-encoded so <c>reply_hex</c> holds the same text <c>reply</c> does. A
    /// replay substitutes the principal it generated the same way and compares
    /// the bytes; the case's <c>principal_shape</c> carries the version and
    /// variant nibbles the substitution stands in for. The account's
    /// <c>Created</c> is a wall-clock second
    /// (<c>Util.UnixTimeSinceEpoch()</c>, IUserAccountService.cs 81) that no
    /// reply member, log line or later call reads, so the store's call record
    /// omits it rather than carry a timestamp into the fixture or a number the
    /// pin never chose in its place.
    /// </para>
    ///
    /// <para>
    /// The two <c>Debug</c> lines <c>UpdateUserAppearance</c> writes on the
    /// no-gender, no-model path (2710 and 2750) are cut, because this row does
    /// not port that method: Q695 (P5.76c) owns it. The cut is checked and not
    /// trusted. A case whose body reached 1215 must carry both lines exactly
    /// once and a case that threw before it must carry neither, so a change to
    /// <c>UpdateUserAppearance</c> reddens the recording instead of slipping
    /// into a reply a port then agrees with. No case here supplies a
    /// <c>gender</c> or a <c>model</c> member, so no case reaches the
    /// appearance's later half at 2754-2781.
    /// </para>
    ///
    /// <para>
    /// A request's method name reaches the body only as far as the catch at
    /// 232-238, which logs it and writes <c>success</c> and <c>error</c>; the
    /// body itself reads no name. The registration that maps both names to this
    /// one body is a local of the <c>Initialise(IOpenSimBase)</c> overload at 84
    /// and cannot be read off a running instance, so <c>methods.json</c>
    /// cross-reads it from the pin's source at 144-145, and the one alias case
    /// here records that the body answers the same under either name.
    /// </para>
    ///
    /// The culture is fixed to en-US for the run and the previous one restored
    /// after it, as the create-region and user-exists sections do: the outputs
    /// initializer runs its sections in source order, this one above
    /// <c>messages.json</c> (Q691), which records the ambient
    /// <c>CurrentCulture</c> as the culture the version text formatted under.
    /// </summary>
    static JsonNode CreateUserCases(string revision)
    {
        var culture = CultureInfo.CurrentCulture;
        var uiCulture = CultureInfo.CurrentUICulture;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            LoggerProvider.LoggerFactory = s_createUserLogs;

            var cut = new JsonArray();
            cut.Add(CreateUserAppearanceEntry);
            cut.Add(CreateUserAppearanceAbsent);

            var root = new JsonObject
            {
                ["revision"] = revision,
                ["culture"] = "en-US",
                ["scope_id"] = CreateUserScope,
                ["scene"] = new JsonObject
                {
                    ["region_name"] = CreateUserSceneName,
                    ["region_id"] = CreateUserSceneRegion,
                },
                // What the `logs` of every case below is missing and why, so a
                // reader of the fixture does not take the two absent Debug lines
                // for lines the pin never wrote.
                ["appearance"] = new JsonObject
                {
                    ["owned_by"] = "Q695 (P5.76c) ports UpdateUserAppearance; this row does not",
                    ["cut"] = cut,
                    ["cut_asserted"] = true,
                },
            };
            var cases = new JsonArray();
            foreach (var spec in CreateUserSeeds())
                cases.Add(CreateUserCase(spec));
            root["cases"] = cases;
            return root;
        }
        finally
        {
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = uiCulture;
        }
    }

    /// <summary>One case: a fresh scene carrying the case's five services.</summary>
    static JsonObject CreateUserCase(CreateUserSeed spec)
    {
        // One list for all five services, so the recorded order is the order the
        // pin made the calls and not the order the stubs were asked in.
        var calls = new List<string>();

        var region = new RegionInfo();
        region.RegionName = CreateUserSceneName;
        region.RegionID = new UUID(CreateUserSceneRegion);
        region.ScopeID = new UUID(CreateUserScope);
        var scene = new Scene(region);

        var accounts = new StubAccountService { Calls = calls, StoreResult = spec.StoreResult };
        if (spec.Taken is { } taken)
            accounts.ByName[(taken.First, taken.Last)] = taken.Principal;

        var gridUsers = new StubGridUserService { Calls = calls, HomeResult = spec.HomeResult };

        var gridService = SceneProxy.For<IGridService>((method, args) => method switch
        {
            "GetRegionByPosition" => GridRegionAt(calls, spec.Home, args),
            "GetDefaultRegions" => GridDefaults(calls, spec.DefaultRegions, args),
            _ => throw new NotSupportedException(
                $"IGridService.{method} is not part of the create-user fixture"),
        });
        var authentication = SceneProxy.For<IAuthenticationService>((method, args) => method switch
        {
            // The region's authentication service is the pin's remote
            // AuthenticationServicesConnector, whose SetPassword (155-159) is a
            // bare `false` under the comment "nope, we don't do this" and opens no
            // socket — the Q694b auth oracle in this same file (6326-6345) runs
            // the compiled connector and records the same false answer and zero
            // posts. So the stub answers false and records no service call: the
            // password step posts nothing, and the pin's CreateUser warns on the
            // false answer (2588-2590), which is what the fixture's logs carry.
            // The password itself (args[1]) is never read, never recorded.
            "SetPassword" => (object)false,
            _ => throw new NotSupportedException(
                $"IAuthenticationService.{method} is not part of the create-user fixture"),
        });
        var inventory = SceneProxy.For<IInventoryService>((method, args) => method switch
        {
            "CreateUserInventory" => CreateUserInventory(calls, spec, args),
            _ => throw new NotSupportedException(
                $"IInventoryService.{method} is not part of the create-user fixture"),
        });

        // `Scene.GridService` and `Scene.InventoryService` throw when the field
        // is null (Scene.cs 664 and 646, the two getters at 654-670 and
        // 636-652) rather than answering null, so all five are seeded;
        // `CreateUser` 2564-2568 reads all five unconditionally and then guards
        // three of them against null at 2585, 2606 and 2610. The guard at 2610 is
        // the one that never runs: the read at 2568 throws first, so the case
        // whose seed names no inventory module leaves `m_InventoryService` unset
        // and records that throw. `SceneBase.ModuleInterfaces` is a field
        // initializer (SceneBase.cs 79), so the getter's own
        // `RequestModuleInterface` answers null on a scene no module was
        // registered on and the throw is the pin's text and not a null
        // reference.
        SetField(scene, "m_UserAccountService", accounts);
        SetField(scene, "m_GridUserService", gridUsers);
        SetField(scene, "m_GridService", gridService);
        SetField(scene, "m_AuthenticationService", authentication);
        if (!spec.NoInventoryService)
            SetField(scene, "m_InventoryService", inventory);

        // `UpdateUserAppearance` reads three keys off `m_config` (2712-2714)
        // before it decides no appearance was requested, so the plugin carries a
        // [RemoteAdmin] section that names none of them and the pin's own
        // defaults answer. The section is empty and no case reads it back.
        var configSource = new IniConfigSource();
        var plugin = Plugin(UserExistsPassword, []);
        InstallSceneApplication(plugin, scene);
        SetField(plugin, "m_config", configSource.AddConfig("RemoteAdmin"));

        var body = CreateUserCall(spec.Method, spec.Members);
        var request = Parse(body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);

        s_createUserLogs.Lines.Clear();
        var ran = new[] { false };
        var reply = InvokeTrackedBody(plugin, request, caller, ran, "XmlRpcCreateUserMethod");
        var bytes = Serialize(reply);
        // The catch at 232-238 writes `e.Message` into the reply's `error`
        // member and into the log line beside the stack trace, so the reply is
        // what proves the cut below took the message and not part of the trace.
        var error = (reply.Value as Hashtable)?["error"] as string;

        // The principal the pin generated, read off the account the store took:
        // a case whose name was already taken never reached the store, and a
        // case that stopped at the checks never reached it either, so both leave
        // the reply's `avatar_uuid` cell at `UUID.Zero` (1224) and nothing to
        // substitute.
        var generated = accounts.Stored?.PrincipalID;
        var generatedText = generated is { } id && id != UUID.Zero ? id.ToString() : null;
        // Whether the body reached 1215. Derived from what the store took and
        // what it answered, and cross-checked against the two Debug lines below:
        // if the two disagree the recording throws rather than write a cut that
        // is not the one the pin ran. A case whose inventory post threw never
        // returned from `CreateUser`, so however far it got it did not reach 1215.
        var reachesAppearance =
            accounts.Stored is not null && spec.StoreResult && !spec.InventoryThrows;

        var replyText = Normalize(Encoding.UTF8.GetString(bytes), generatedText, "");
        if (spec.InventoryThrows)
            replyText = replyText.Replace(CreateUserInventoryFailure, CreateUserErrorMask);
        var serviceCalls = new JsonArray();
        foreach (var line in calls)
            serviceCalls.Add(Normalize(line, generatedText, ""));

        var recorded = new JsonObject
        {
            ["label"] = spec.Label,
            ["method"] = spec.Method,
            ["request"] = Encoding.UTF8.GetString(body),
            ["body_ran"] = ran[0],
            // Whether the scene carried an inventory module at all. False on the one
            // case whose seed leaves `m_InventoryService` unset, which is the
            // reading the replay needs to build no inventory client: the pin's
            // `Scene.InventoryService` throws on that scene at 2568, before the
            // account lookup at 2570, and its guard at 2610 never runs.
            ["inventory_module"] = !spec.NoInventoryService,
            ["reply_hex"] = Convert.ToHexStringLower(Encoding.UTF8.GetBytes(replyText)),
            ["reply"] = replyText,
            // Why one case's error cell is a token and not a text. Null on every
            // other case, whose error text is the pin's own.
            ["error_text"] = spec.InventoryThrows ? CreateUserErrorNote : null,
            // The empty regions directory switches `Normalize`'s directory
            // rewrite off; the two path rewrites beside it cannot match a reply
            // member, whose strings are the principal, the error text and the
            // booleans the method writes.
            ["reply_members"] = MaskCreateUserError(
                NormalizeMembers(Members(reply), generatedText, ""), spec.InventoryThrows),
            ["logs"] = MaskCreateUserError(
                CreateUserLines(
                    s_createUserLogs, spec.Method, error, generatedText, reachesAppearance),
                spec.InventoryThrows),
            ["service_calls"] = serviceCalls,
            // The cells the pin's account connector would post for this case's
            // stored account, so the replay compares what Ferroan puts on the
            // wire against the pin's own `ToKeyValuePairs` rather than against a
            // reading of it. Null when the case never reached the store, which
            // is the record that no `setaccount` call was made.
            ["account_cells"] = AccountCells(accounts.StoredCells, generatedText),
            // What the reply's `avatar_uuid` cell (1218) holds in the cases that
            // reached it: the generated principal, spelled as the substitution
            // spells it, and the shape that substitution stands in for. A case
            // that threw before 1218 holds `UUID.Zero` instead, which is
            // deterministic and stays as written.
            ["generated_principal"] = generatedText is null ? null : "<uuid>",
            ["principal_shape"] = generated is { } principal ? UuidShape(principal) : null,
        };
        return recorded;
    }

    /// <summary>
    /// The case's stored account's wire cells as <c>[name, value]</c> pairs, each
    /// value normalized the way the call lines are so the generated principal
    /// reads <c>&lt;uuid&gt;</c> wherever a cell carries it. Null when the case
    /// never reached <see cref="StubAccountService.StoreUserAccount"/>, which is
    /// the record that no <c>setaccount</c> call was made; the order is the
    /// ordinal one <c>StubAccountService.WireCells</c> sorted them into,
    /// and not the connector's dictionary order, which is per-process and is not
    /// a contract the replay compares against.
    /// </summary>
    static JsonNode AccountCells(
        List<KeyValuePair<string, string>> cells, string? generated)
    {
        if (cells is null)
            return null;
        var array = new JsonArray();
        foreach (var (name, value) in cells)
        {
            var pair = new JsonArray();
            pair.Add(name);
            pair.Add(Normalize(value, generated, ""));
            array.Add(pair);
        }
        return array;
    }

    /// <summary>
    /// The captured lines that belong to the method under test, with the two
    /// <c>UpdateUserAppearance</c> debug lines cut.
    ///
    /// <para>
    /// The stack-trace half of the catch's line is cut exactly as
    /// <see cref="RadminLines"/> cuts it — at the first <c>"   at "</c>, checked
    /// against the reply's own <c>error</c> member rather than trusted — because
    /// the trace names this file's line numbers and the compiler's closure
    /// numbering, moves when code above it moves, and is not in a reply.
    /// </para>
    ///
    /// <para>
    /// The appearance cut is counted over the whole capture before anything is
    /// removed, and the count is asserted against the case: a body that reached
    /// 1215 carries both lines once each, and a body that threw before it carries
    /// neither. An <c>UpdateUserAppearance</c> that starts writing another line,
    /// or that stops writing one of these, therefore fails the recording instead
    /// of leaving a fixture whose cut is silently the wrong size.
    /// </para>
    /// </summary>
    static JsonArray CreateUserLines(
        CapturingLoggerFactory logs, string method, string? error,
        string? principal, bool reachesAppearance)
    {
        const string prefix = "[RADMIN]: ";
        // Not a `const`: `RadminLines` builds the same prefix from its `method`
        // parameter for the same reason, and a `const` cannot read one. The two
        // appearance lines are the section's consts, so the cut below and the
        // fixture's `appearance.cut` name one pair of strings.
        var failed = prefix + "Method " + method + " failed.  Exception ";

        var entries = 0;
        var skipped = 0;
        foreach (var (_, text) in logs.Lines)
        {
            if (text == CreateUserAppearanceEntry)
                entries++;
            else if (text == CreateUserAppearanceAbsent)
                skipped++;
        }
        if (entries != (reachesAppearance ? 1 : 0) || skipped != (reachesAppearance ? 1 : 0))
        {
            throw new InvalidOperationException(
                $"a body that {(reachesAppearance ? "reached" : "did not reach")} 1215 owes "
                + $"{(reachesAppearance ? 1 : 0)} appearance lines and the capture holds "
                + $"{entries} updateUserAppearance and {skipped} Appearance update not requested");
        }

        var array = new JsonArray();
        foreach (var (_, text) in logs.Lines)
        {
            if (!text.StartsWith(prefix, StringComparison.Ordinal))
                continue;
            if (text == CreateUserAppearanceEntry || text == CreateUserAppearanceAbsent)
                continue;
            if (!text.StartsWith(failed, StringComparison.Ordinal))
            {
                array.Add(Normalize(text, principal, ""));
                continue;
            }
            var message = text[failed.Length..];
            // .NET frames each stack line with three spaces and the word `at`.
            var trace = message.IndexOf("   at ", StringComparison.Ordinal);
            if (trace >= 0)
                message = message[..trace];
            if (!string.Equals(message, error, StringComparison.Ordinal))
            {
                throw new InvalidOperationException(
                    $"the catch line's message half is {message.Length} characters "
                    + $"and the reply's error member is {error?.Length.ToString() ?? "absent"}");
            }
            array.Add(Normalize(failed + message, principal, ""));
        }
        return array;
    }

    /// <summary><c>IGridService.GetRegionByPosition</c> (IGridService.cs 72).</summary>
    static object GridRegionAt(List<string> calls, GridRegion home, object[] args)
    {
        var scope = (UUID)args[0];
        var x = (int)args[1];
        var y = (int)args[2];
        calls.Add(home is null
            ? $"GetRegionByPosition scope={scope} x={x} y={y} -> none"
            : $"GetRegionByPosition scope={scope} x={x} y={y} -> region {home.RegionID} "
              + $"{home.RegionName} at ({home.RegionLocX}, {home.RegionLocY})");
        return home;
    }

    /// <summary><c>IGridService.GetDefaultRegions</c> (IGridService.cs 104).</summary>
    static object GridDefaults(List<string> calls, List<GridRegion> defaults, object[] args)
    {
        var scope = (UUID)args[0];
        calls.Add(defaults.Count == 0
            ? $"GetDefaultRegions scope={scope} -> none"
            : $"GetDefaultRegions scope={scope} -> "
              + string.Join(", ", defaults.Select(region => region.RegionID.ToString())));
        return defaults;
    }

    /// <summary>
    /// The message the throwing seed's stub raises, and the token the fixture puts
    /// in its place. On this face the pin's own message is its HTTP client's —
    /// <c>MakePostDicRequest</c> rethrows whatever <c>EnsureSuccessStatusCode</c>
    /// or the send raised (XInventoryServicesConnector.cs 835-847) — and no port
    /// can spell it, so the recording witnesses that the fault path is taken, that
    /// the account was already stored and that <c>avatar_uuid</c> is the zero id,
    /// and not the text. The stub's message is recorded only as far as this
    /// constant; every place the fixture would carry it carries the token instead.
    /// </summary>
    const string CreateUserInventoryFailure = "stub inventory post failure";
    const string CreateUserErrorMask = "<error-text>";

    /// <summary>
    /// What the fixture says about the one case whose error cell is a token, so a
    /// reader does not take the token for a text the pin wrote.
    /// </summary>
    const string CreateUserErrorNote =
        "The pin's error text on this face is its HTTP client's own: MakePostDicRequest "
        + "rethrows what EnsureSuccessStatusCode or the send raised "
        + "(XInventoryServicesConnector.cs 835-847), and CreateUser does not catch it. "
        + "No port can spell that message, so the cell is recorded as <error-text> and "
        + "the replay compares every other byte of the reply, the calls and the log "
        + "lines, and requires an error member of its own there.";

    /// <summary><c>IInventoryService.CreateUserInventory</c> (IInventoryService.cs 46).</summary>
    static object CreateUserInventory(List<string> calls, CreateUserSeed spec, object[] args)
    {
        var user = (UUID)args[0];
        if (spec.InventoryThrows)
        {
            // The rethrow the connector's post makes, which `CreateUser` does not
            // catch: the account is already stored at 2582 and the home already
            // written at 2606 when it escapes, so the recording carries both calls
            // and the method still fails.
            calls.Add($"CreateUserInventory user={user} -> {CreateUserInventoryFailure}");
            throw new InvalidOperationException(CreateUserInventoryFailure);
        }
        calls.Add($"CreateUserInventory user={user} -> {spec.InventoryResult}");
        return spec.InventoryResult;
    }

    /// <summary>
    /// Replaces the stub's message with the token in every string a recorded node
    /// holds, so the fixture never carries a text that reads like the pin's and is
    /// not. A node with nothing to replace round-trips unchanged, and a node that
    /// is not a string or a container is left alone.
    /// </summary>
    static JsonNode MaskCreateUserError(JsonNode node, bool mask)
    {
        if (!mask)
            return node;
        switch (node)
        {
            case JsonArray array:
                var list = new JsonArray();
                foreach (var item in array)
                    list.Add(MaskCreateUserError(item, mask));
                return list;
            case JsonObject table:
                var obj = new JsonObject();
                foreach (var (key, value) in table)
                    obj[key] = MaskCreateUserError(value, mask);
                return obj;
            case JsonValue value when value.TryGetValue<string>(out string? text):
                return text.Replace(CreateUserInventoryFailure, CreateUserErrorMask);
            default:
                return JsonNode.Parse(node.ToJsonString());
        }
    }

    /// <summary>One create-user request: the password first, then the case's members.</summary>
    static byte[] CreateUserCall(string method, string members) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + method + "</methodName><params><param><value><struct>"
        + Str("password", UserExistsPassword) + members
        + "</struct></value></param></params></methodCall>");

    /// <summary>The request's base members, every check satisfied.</summary>
    static string CreateUserBase() =>
        Str("user_firstname", "Alpha")
        + Str("user_lastname", "Avatar")
        + Str("user_password", UserExistsPassword)
        + I4("start_region_x", CreateUserRegionX)
        + I4("start_region_y", CreateUserRegionY);

    /// <summary>
    /// The region the grid service answers at the default position. Its world
    /// coordinates are the request's own, which is what makes it the region the
    /// position lookup at 1201-1202 should have found; the pin never compares
    /// them, it reads the row's id, so the case is one the stub answers rather
    /// than one the pin resolves.
    /// </summary>
    static GridRegion CreateUserHome()
    {
        var home = new GridRegion();
        home.RegionID = new UUID(CreateUserHomeRegion);
        home.ScopeID = new UUID(CreateUserRegionScope);
        home.RegionName = "HomeRegion";
        home.RegionLocX = CreateUserRegionX * 256;
        home.RegionLocY = CreateUserRegionY * 256;
        return home;
    }

    /// <summary>The region the grid's default list answers.</summary>
    static GridRegion CreateUserDefaultRegionRow()
    {
        var region = new GridRegion();
        region.RegionID = new UUID(CreateUserDefaultRegion);
        region.ScopeID = new UUID(CreateUserRegionScope);
        region.RegionName = "DefaultRegion";
        region.RegionLocX = CreateUserRegionX * 256;
        region.RegionLocY = CreateUserRegionY * 256;
        return region;
    }

    /// <summary>
    /// The cases, in the order the fixture records them: the minimal request
    /// that creates the account, the three shapes of the email member, the alias
    /// method name, the position the grid holds no region for and the position
    /// that asks for none, the ways the two check helpers refuse the request,
    /// the three ways a service answers false, and the two member types the
    /// <c>(string)</c> cast at 1194 refuses. Those last two are appended rather
    /// than set beside the other email shapes so the positions the earlier cases
    /// hold — which the found record cites — do not move.
    /// </summary>
    static IEnumerable<CreateUserSeed> CreateUserSeeds()
    {
        var baseMembers = CreateUserBase();
        var home = CreateUserHome();
        var defaults = new List<GridRegion> { CreateUserDefaultRegionRow() };
        var taken = ("Alpha", "Avatar", new UUID(CreateUserTakenPrincipal));

        yield return new CreateUserSeed
        {
            Label = "the minimal request creates the account, homes it on the region at its position and fills its inventory",
            Members = baseMembers,
            Home = home,
        };
        yield return new CreateUserSeed
        {
            Label = "the email member is carried into the new account",
            Members = baseMembers + Str("user_email", "alpha.avatar@example.test"),
            Home = home,
        };
        // `requestData.Contains("user_email")` at 1193 is a presence test, so the
        // empty member takes the assignment; the deserializer boxes an empty
        // `<string></string>` as the null a `<nil/>` boxes as, so the account's
        // email is null and its cell is skipped, where the absent keeps its `""`.
        yield return new CreateUserSeed
        {
            Label = "the email member present and empty boxes as a null, not as an empty string",
            Members = baseMembers + Str("user_email", ""),
            Home = home,
        };
        yield return new CreateUserSeed
        {
            Label = "the email member nil casts to a null email",
            Members = baseMembers + Raw("user_email", "<nil/>"),
            Home = home,
        };
        yield return new CreateUserSeed
        {
            Label = "the alias method name reaches the same body and answers the same",
            Method = "admin_create_user_email",
            Members = baseMembers,
            Home = home,
        };
        // The conversion at 1189-1190 is `Convert.ToUInt32(object)`, so a string
        // member converts and an integer member casts; the two spellings reach
        // `GetRegionByPosition` as the same position. `create-region.json` and
        // `ini.json` carry the converter's other faces.
        yield return new CreateUserSeed
        {
            Label = "the region coordinates as string members convert to the same position",
            Members = baseMembers
                .Replace(I4("start_region_x", CreateUserRegionX), "")
                .Replace(I4("start_region_y", CreateUserRegionY), "")
                + Str("start_region_x", CreateUserRegionX.ToString(CultureInfo.InvariantCulture))
                + Str("start_region_y", CreateUserRegionY.ToString(CultureInfo.InvariantCulture)),
            Home = home,
        };
        yield return new CreateUserSeed
        {
            Label = "a name the account service already holds is refused and the method throws",
            Members = baseMembers,
            Home = home,
            Taken = taken,
        };
        yield return new CreateUserSeed
        {
            Label = "no region at the position warns and the grid's default region becomes the home",
            Members = baseMembers,
            DefaultRegions = defaults,
        };
        // The last link of the home fallback. 0, 0 is the one position the pin
        // treats as "no region asked for" and so warns about nothing (1203), and
        // an empty default list leaves `homeRegionID` zero at 2600, so 2603-2604
        // take the scene's own region id. `GetDefaultRegions` is still called:
        // the guard at 2597 tests the resolved id, not the request's position.
        yield return new CreateUserSeed
        {
            Label = "the zero position warns of nothing, and with no default region either the scene's own region becomes the home",
            Members = baseMembers
                .Replace(I4("start_region_x", CreateUserRegionX), I4("start_region_x", 0))
                .Replace(I4("start_region_y", CreateUserRegionY), I4("start_region_y", 0)),
        };
        yield return new CreateUserSeed
        {
            Label = "the first name is missing",
            Members = baseMembers.Replace(Str("user_firstname", "Alpha"), ""),
        };
        yield return new CreateUserSeed
        {
            Label = "the last name is missing",
            Members = baseMembers.Replace(Str("user_lastname", "Avatar"), ""),
        };
        yield return new CreateUserSeed
        {
            Label = "the password is missing",
            Members = baseMembers.Replace(Str("user_password", UserExistsPassword), ""),
        };
        yield return new CreateUserSeed
        {
            Label = "the first name is empty",
            Members = baseMembers.Replace(Str("user_firstname", "Alpha"), Str("user_firstname", "")),
        };
        yield return new CreateUserSeed
        {
            Label = "the start region x is missing",
            Members = baseMembers.Replace(I4("start_region_x", CreateUserRegionX), ""),
        };
        yield return new CreateUserSeed
        {
            Label = "the account store refuses the new account",
            Members = baseMembers,
            Home = home,
            StoreResult = false,
        };
        yield return new CreateUserSeed
        {
            Label = "the home the grid user service refuses is warned about",
            Members = baseMembers,
            Home = home,
            HomeResult = false,
        };
        yield return new CreateUserSeed
        {
            Label = "the inventory the inventory service refuses to create is warned about",
            Members = baseMembers,
            Home = home,
            InventoryResult = false,
        };
        // The `(string)` cast at 1194 casts the boxed member directly, so a member
        // the deserializer boxes as anything but a string or a null throws the
        // runtime's own cast fault — before the scene is read at 1196 and the home
        // looked up at 1201, which is why both cases record no service call. Two
        // types are recorded and not one because the fault text names the boxed
        // type: a second face is what tells a port that derives that text from the
        // value it was given from one that spells a single type's text for every
        // case. The empty and nil faces above are the two the cast accepts.
        yield return new CreateUserSeed
        {
            Label = "the email member a boolean boxes is refused by the string cast",
            Members = baseMembers + Raw("user_email", "<boolean>1</boolean>"),
        };
        yield return new CreateUserSeed
        {
            Label = "the email member an integer boxes is refused by the string cast",
            Members = baseMembers + Raw("user_email", "<i4>5</i4>"),
        };
        // The two faces of an inventory step that cannot answer. Appended for the
        // same reason as the cast faults above: the positions the earlier cases
        // hold, which the found record cites, do not move.
        //
        // The first is the scene, not the service. `CreateUser` reads all five
        // services at 2564-2568 before it looks a name up at 2570, and
        // `Scene.InventoryService` throws when no module registered one
        // (Scene.cs 636-651) rather than answering null, so the guard at 2610
        // never runs: the create fails before the lookup, stores no account row,
        // and a name that is already taken fails the same way. The position
        // lookup at 1201 still runs, so the recording carries that one call and
        // no account call.
        yield return new CreateUserSeed
        {
            Label = "a scene with no inventory module fails the create before the account lookup",
            Members = baseMembers,
            Home = home,
            NoInventoryService = true,
        };
        // The second is the post. `CreateUserInventory` reaches
        // `MakePostDicRequest`, which rethrows after a transport failure or a
        // non-success status (XInventoryServicesConnector.cs 835-847) and which
        // `CreateUser` does not catch, so the account is already stored and the
        // home already written when the method fails. `CheckReturn` false (132-146)
        // is the other face and is the case above it: it warns and the method
        // still succeeds.
        yield return new CreateUserSeed
        {
            Label = "the inventory post failing at the transport fails the method after the account is stored",
            Members = baseMembers,
            Home = home,
            InventoryThrows = true,
        };
    }

    /// <summary>
    /// One create-user case: the request it posts and the answers the scene's
    /// services give. <see cref="CreateUserSeeds"/> builds them.
    /// </summary>
    public sealed class CreateUserSeed
    {
        public string Label = "";

        /// <summary>
        /// The registered method name the request carries. Both
        /// <c>admin_create_user</c> (144) and <c>admin_create_user_email</c>
        /// (145) reach <c>XmlRpcCreateUserMethod</c>, and the body reads no
        /// name, so one case carries the second.
        /// </summary>
        public string Method = "admin_create_user";

        /// <summary>The members beyond the password.</summary>
        public string Members = "";

        /// <summary>The region <c>GetRegionByPosition</c> answers, or null for none.</summary>
        public GridRegion Home;

        /// <summary>The list <c>GetDefaultRegions</c> answers.</summary>
        public List<GridRegion> DefaultRegions = new();

        /// <summary>The name the account service already holds, and the principal it gives.</summary>
        public (string First, string Last, UUID Principal)? Taken;

        /// <summary>What <c>StoreUserAccount</c> answers (2582).</summary>
        public bool StoreResult = true;

        /// <summary>What <c>SetHome</c> answers (2606).</summary>
        public bool HomeResult = true;

        /// <summary>What <c>CreateUserInventory</c> answers (2612).</summary>
        public bool InventoryResult = true;

        /// <summary>
        /// Leaves <c>m_InventoryService</c> unset, so the scene's own getter throws
        /// at <c>CreateUser</c> 2568 — the read that precedes the account lookup at
        /// 2570 and the store at 2582 — instead of answering the proxy. This is the
        /// scene Ferroan's empty <c>[InventoryService] InventoryServerURI</c> is:
        /// the key is optional and no client is built for it.
        /// </summary>
        public bool NoInventoryService;

        /// <summary>
        /// What <c>CreateUserInventory</c> raises in place of an answer: the
        /// rethrow <c>MakePostDicRequest</c> makes after a transport failure or a
        /// non-success status (XInventoryServicesConnector.cs 835-847), which
        /// <c>CreateUser</c> does not catch.
        /// </summary>
        public bool InventoryThrows;
    }

    // ---------------------------------------------------------- update user

    /// <summary>
    /// The scope the update-user scene carries, and the three fixed ids the
    /// fixture's grid region and the account it already holds carry.
    /// </summary>
    /// <remarks>
    /// Nothing in this section is generated. <c>XmlRpcUpdateUserAccountMethod</c>
    /// 1404 looks a name up and 1445 writes back the principal the service answered,
    /// so every case seeds the row it updates and the recording carries the real id:
    /// no <c>&lt;uuid&gt;</c> placeholder, no substitution in the replay, and the
    /// reply's bytes are the pin's own. <c>create-user.json</c> needs the placeholder
    /// because 2573 mints the principal with <c>UUID.Random()</c>; this body mints
    /// nothing.
    /// </remarks>
    const string UpdateUserScope = "00000000-0000-4000-8000-000000000d04";

    /// <summary>The scope the fixture's grid region carries.</summary>
    const string UpdateUserRegionScope = "00000000-0000-4000-8000-000000000d05";

    /// <summary>The name the fixture scene carries.</summary>
    const string UpdateUserSceneName = "UpdateUserFixture";

    /// <summary>The fixture scene's own region id.</summary>
    const string UpdateUserSceneRegion = "44444444-5555-4666-8777-888888888888";

    /// <summary>The region <c>GetRegionByPosition</c> answers for the cases that seed one.</summary>
    const string UpdateUserHomeRegion = "55555555-6666-4777-8888-999999999999";

    /// <summary>The principal the seeded account carries, and so the reply's <c>avatar_uuid</c>.</summary>
    const string UpdateUserAvatar = "00000000-0000-4000-8000-000000000f06";

    /// <summary>The name every case updates.</summary>
    const string UpdateUserFirst = "Alpha";
    const string UpdateUserLast = "Avatar";

    /// <summary>
    /// The new password the update changes. It reaches <c>SetPassword</c> at 2648
    /// and no further, and the recording carries it in two places: in the
    /// <c>request</c> body, which it has to be because the replay posts that
    /// body, and in the <c>service_calls</c> line <c>UpdateUserSetPassword</c>
    /// writes, which carries the principal 2643's lookup returned and this
    /// password as 2648 hands it over. It is in no log line, no reply member
    /// and no socket post: the pin's two lines in <c>ChangeUserPassword</c>
    /// name the account and not the password (2652-2653, 2660), and the
    /// connector's <c>SetPassword</c> 155-159 answers a bare false under
    /// "nope, we don't do this", so the proxy answers the same false and
    /// nothing goes out.
    /// </summary>
    const string UpdateUserPassword = "alpha-avatar-new-pass";

    /// <summary>The one method name the pin registers for this body (147).</summary>
    const string UpdateUserMethod = "admin_update_user";

    /// <summary>
    /// The region coordinates the cases that name a position use, in region units.
    /// <c>Util.RegionToWorldLoc</c> (Util.cs 450-453) is <c>regionCoord &lt;&lt; 8</c>,
    /// so 1430-1431 asks the grid for 256000 and 256256.
    /// </summary>
    const int UpdateUserRegionX = 1000;
    const int UpdateUserRegionY = 1001;

    /// <summary>
    /// Where the fixture scene itself sits, in region units, and the one position
    /// the cases ask for that is the scene's own (Q694d FIX 1).
    ///
    /// <para>
    /// Every case's scene carries it as <c>WorldLocX</c>/<c>WorldLocY</c>
    /// (<c>RegionInfo.cs</c> 67-68), which is what
    /// <c>RegionInfo.RegionHandle</c> 427-429 packs into the number
    /// <c>RegionGridServicesConnector.AddRegion</c> 152-153 caches the running
    /// region under and what <c>RegionInfoCache.TryGet</c> 422-424 rebuilds from a
    /// requested position. Nothing else in the body reads it — 1402 reads the
    /// scene's <c>ScopeID</c> and nothing else off its <c>RegionInfo</c> — so the
    /// twenty-two cases recorded against a stub grid service record the same lines
    /// they always did, and what the recording gains is the one fact FIX 1's
    /// lookup needs and the fixture never carried: which region the process under
    /// test hosts.
    /// </para>
    ///
    /// <para>
    /// Distinct from <see cref="UpdateUserRegionX"/>/<see cref="UpdateUserRegionY"/>
    /// on purpose. A position the cases already ask for would make the cached entry
    /// answer them too, and <c>RegionInfoCache</c>'s five dictionaries are
    /// <c>static</c> (47-52), so one case's entry would reach every later case in
    /// the process.
    /// </para>
    /// </summary>
    const int UpdateUserSceneX = 2000;
    const int UpdateUserSceneY = 2001;

    /// <summary>The scene's own world position, in metres.</summary>
    static uint UpdateUserSceneWorldX => (uint)(UpdateUserSceneX * 256);
    static uint UpdateUserSceneWorldY => (uint)(UpdateUserSceneY * 256);

    /// <summary>
    /// The number the pin caches the running region under, as the fixture records
    /// it: <c>Util.UIntsToLong(WorldLocX, WorldLocY)</c> (Util.cs 445-448), which
    /// is the same packing <c>RegionInfo.RegionHandle</c> 427-429 answers and
    /// Ferroan's <c>RegionConfig::handle()</c> computes from
    /// <c>[RegionInfo] Location</c>. Recorded as a decimal string because it is a
    /// 64-bit number and a JSON integer reader is not obliged to hold one.
    /// </summary>
    static string UpdateUserSceneHandle() => Util
        .UIntsToLong(UpdateUserSceneWorldX, UpdateUserSceneWorldY)
        .ToString(CultureInfo.InvariantCulture);

    /// <summary>The log lines the update-user cases capture.</summary>
    static readonly CapturingLoggerFactory s_updateUserLogs = new();

    /// <summary>
    /// `update-user.json`: <c>XmlRpcUpdateUserAccountMethod</c>
    /// (<c>RemoteAdminPlugin.cs</c> 1345-1459, registered as
    /// <c>admin_update_user</c> at 147) run through the plugin's own
    /// <c>InvokeXmlRpcMethod</c> (215-242) against a real pinned <c>Scene</c> whose
    /// four services are recording stubs or dispatch proxies, so the reply, the
    /// check order, the password step, the home move and the log lines come from the
    /// pin and not from a reading of it.
    ///
    /// <para>
    /// The four services are the ones 1402-1435 reads off the scene, and the two the
    /// <c>ChangeUserPassword</c> helper (2637-2663) re-reads through the same two
    /// getters at 2640-2641. <c>GridUserService</c> is the recording stub the create
    /// and user-exists cases already carry, with the home write implemented;
    /// <c>GridService</c> and <c>AuthenticationService</c> are dispatch proxies over
    /// the pinned interfaces that answer the one member each reaches and throw on
    /// every other, so an unnoticed dependency cannot pass silently. All four write
    /// into the case's single call list, because the body interleaves them — the
    /// password step's second lookup at 2643 falls between the account lookup at 1404
    /// and the position lookup at 1430 — and a per-service list concatenated
    /// afterwards would report an order the pin never used.
    /// </para>
    ///
    /// <para>
    /// <c>UserAccountService</c> is none of those and gets a paragraph of its own: it
    /// is the connector <c>Grid.ini</c> 19 ships and not a stub (Q694d FIX 2),
    /// <c>RemoteUserAccountServicesConnector</c> standing over a loopback accounts
    /// server. Its <c>m_Cache</c> is an instance field, the by-name override
    /// 145-158 consults it and returns on a hit at 149-151 without reaching the wire,
    /// and <c>UserAccountCache.Cache</c> stores a hit under <c>Name</c> lowercased
    /// (86-95) while a null goes only to <c>m_UUIDCache</c>. So 1404's scoped lookup
    /// and 2643's zero-scope one are two interface calls and one POST, and no stub
    /// can witness that: a stub either posts twice or caches with no wire behind it.
    /// A subclass records the interface call and whether it posted, and the stream
    /// behind the connector records the path and the form, so a port that posted the
    /// zero scope or a second form for the cached lookup is read against the bytes
    /// the pin put on the wire and not against a count of calls. One connector per
    /// case and not one for the section: the cache is per connector.
    /// </para>
    ///
    /// <para>
    /// The password step's <c>SetPassword</c> is recorded as a service call carrying
    /// the two arguments 2648 passes — the principal the lookup at 2643 returned and
    /// the password the request carried — and the answer (Q694d FIX 3). The answer is
    /// the bare <c>false</c> the pin's own connector gives (155-159, "nope, we don't
    /// do this") and the proxy answers the same, so no socket opens and the count of
    /// outgoing authentication requests stays zero. Recording the invocation is what
    /// makes those two arguments observable: with the call replaced by a constant
    /// false every case and the socket comparison still passed, which is the mutation
    /// the review ran. The two lines the step writes are recorded beside it, as they
    /// always were: the debug at 1411 and the warning at 2652 the connector's false
    /// draws.
    /// </para>
    ///
    /// <para>
    /// The two <c>Debug</c> lines <c>UpdateUserAppearance</c> writes on the
    /// no-gender, no-model path (2710 and 2750) are cut by
    /// <see cref="UpdateUserLines"/>, for the reason the create section gives and
    /// with the same two strings: 1442 calls the method 1215 calls, Q695 (P5.76c)
    /// owns it, and it writes no reply member. The cut is counted over the whole
    /// capture before anything is removed and asserted against the case, so a change
    /// to <c>UpdateUserAppearance</c> reddens the recording instead of slipping into a
    /// reply a port then agrees with. No case here supplies a <c>gender</c> or a
    /// <c>model</c> member, so none reaches the appearance's later half at
    /// 2754-2781.
    /// </para>
    ///
    /// <para>
    /// The culture is fixed to en-US for the run and the previous one restored after
    /// it, and the log factory is saved and restored as well — the acl section does
    /// the second and the create section does not, which is why this one can be
    /// recorded between the two without moving what follows it. The culture matters
    /// here because five cases carry a conversion or a cast fault whose text is a
    /// .NET resource string.
    /// </para>
    /// </summary>
    static JsonNode UpdateUserCases(string revision)
    {
        var culture = CultureInfo.CurrentCulture;
        var uiCulture = CultureInfo.CurrentUICulture;
        var logger = LoggerProvider.LoggerFactory;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            LoggerProvider.LoggerFactory = s_updateUserLogs;

            var cut = new JsonArray();
            cut.Add(CreateUserAppearanceEntry);
            cut.Add(CreateUserAppearanceAbsent);

            var root = new JsonObject
            {
                ["revision"] = revision,
                ["culture"] = "en-US",
                ["scope_id"] = UpdateUserScope,
                ["scene"] = new JsonObject
                {
                    ["region_name"] = UpdateUserSceneName,
                    ["region_id"] = UpdateUserSceneRegion,
                    // The handle the region under test is cached under (Q694d FIX
                    // 1): `Util.UIntsToLong(WorldLocX, WorldLocY)` over the scene's
                    // own position, which is the number
                    // `RegionGridServicesConnector.AddRegion` 152 stores and
                    // `RegionInfoCache.TryGet` 422-424 rebuilds from a requested
                    // position, and the same packing Ferroan's
                    // `RegionConfig::handle()` computes from `[RegionInfo] Location`.
                    // A decimal string because it is a 64-bit number.
                    ["region_handle"] = UpdateUserSceneHandle(),
                },
                // The row every case updates, and the principal it carries: what the
                // reply's `avatar_uuid` (1445) holds and what the home write (1435)
                // names, recorded so a reader can see that neither is generated.
                ["avatar"] = new JsonObject
                {
                    ["first"] = UpdateUserFirst,
                    ["last"] = UpdateUserLast,
                    ["principal"] = UpdateUserAvatar,
                },
                // What the `logs` of every case below is missing and why, so a reader
                // of the fixture does not take the two absent Debug lines for lines
                // the pin never wrote.
                ["appearance"] = new JsonObject
                {
                    ["owned_by"] = "Q695 (P5.76c) ports UpdateUserAppearance; this row does not",
                    ["cut"] = cut,
                    ["cut_asserted"] = true,
                },
            };
            var cases = new JsonArray();
            foreach (var spec in UpdateUserSeeds())
                cases.Add(UpdateUserCase(spec));
            root["cases"] = cases;
            return root;
        }
        finally
        {
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = uiCulture;
            LoggerProvider.LoggerFactory = logger;
        }
    }

    /// <summary>One case: a fresh scene carrying the case's four services.</summary>
    static JsonObject UpdateUserCase(UpdateUserSeed spec)
    {
        // One list for all four services, so the recorded order is the order the pin
        // made the calls and not the order the stubs were asked in.
        var calls = new List<string>();

        var region = new RegionInfo();
        region.RegionName = UpdateUserSceneName;
        region.RegionID = new UUID(UpdateUserSceneRegion);
        region.ScopeID = new UUID(UpdateUserScope);
        // Where the region under test sits (Q694d FIX 1). Nothing below reads it —
        // 1402 takes the scene's `ScopeID` and no other cell of its `RegionInfo` —
        // so no case recorded against a stub grid service moves, and what the
        // recording gains is the number the fixture now carries beside the scene's
        // name and id.
        region.WorldLocX = UpdateUserSceneWorldX;
        region.WorldLocY = UpdateUserSceneWorldY;
        var scene = new Scene(region);

        // The shipped connector and not a stub (Q694d FIX 2). `Grid.ini` 19
        // selects `RemoteUserAccountServicesConnector`, whose by-name override
        // 145-158 consults `m_Cache` and returns on a hit without reaching the
        // wire, so 1404's scoped lookup and 2643's zero-scope one are two
        // interface calls and one POST. The subclass below records the interface
        // call and whether it posted; the stream below is the accounts server
        // behind it, on a loopback port nothing else binds.
        var accounts = new UpdateUserAccounts(NextFreePort(), calls, !spec.AccountMissing);
        using var accountsLease = accounts;

        var gridUsers = new StubGridUserService { Calls = calls, HomeResult = spec.HomeResult };

        var gridService = SceneProxy.For<IGridService>((method, args) => method switch
        {
            "GetRegionByPosition" => GridRegionAt(calls, spec.Home, args),
            _ => throw new NotSupportedException(
                $"IGridService.{method} is not part of the update-user fixture"),
        });
        // The one case whose destination the region under test hosts itself
        // (Q694d FIX 1): the pin's own connector, enabled standalone and holding the
        // scene, so 1430's `GetRegionByPosition` is answered by the entry
        // `AddRegion` 152-153 cached at 263-265 and reaches no service at all. Every
        // other case keeps the proxy above, whose cache is empty because no
        // connector stands in front of it.
        var localGrid = spec.LocalHome ? UpdateUserLocalGrid() : null;
        var authentication = SceneProxy.For<IAuthenticationService>((method, args) => method switch
        {
            // The region's authentication service is the pin's remote
            // AuthenticationServicesConnector, whose SetPassword (155-159) is a bare
            // `false` under the comment "nope, we don't do this" and opens no socket,
            // so the proxy answers the same false and the password step still posts
            // nothing. What it now records is the invocation itself — the principal
            // 2643's lookup returned and the password the request carried, the two
            // arguments 2648 passes (Q694d FIX 3). Both discarding the answer is why
            // the call had no witness at all: a port could answer a constant false
            // and every case still pass. The password is this file's own synthetic
            // constant, already in the recorded request, and not a credential.
            "SetPassword" => UpdateUserSetPassword(calls, args),
            _ => throw new NotSupportedException(
                $"IAuthenticationService.{method} is not part of the update-user fixture"),
        });

        // `Scene.GridService` throws when the field is null (Scene.cs 654-670) rather
        // than answering null, so the grid service, the two stubs and the connector
        // are always seeded. `ChangeUserPassword` 2639-2641 re-reads the scene and its
        // two services through the same getters, which is what makes the second name
        // lookup at 2643 the zero-scope one.
        SetField(scene, "m_UserAccountService", accounts.Connector);
        SetField(scene, "m_GridUserService", gridUsers);
        SetField(scene, "m_GridService", localGrid is null ? gridService : localGrid);
        // After the field, so the registration 150 makes is the scene's own and the
        // cached entry is the one 263-265 reads back.
        localGrid?.AddRegion(scene);
        // `Scene.AuthenticationService` is the `??=` getter (Scene.cs 713-718), which
        // answers null on a scene no module registered one rather than throwing, so
        // the one case whose seed names none leaves the field unset and records the
        // null `ChangeUserPassword` 2647 guards against. That is the scene Ferroan's
        // absent `[AuthenticationService] AuthenticationServerURI` is:
        // `AdminServices::auth` is an `Option` and nothing is built for it.
        if (!spec.NoAuthService)
            SetField(scene, "m_AuthenticationService", authentication);

        // `UpdateUserAppearance` reads three keys off `m_config` (2712-2714) before
        // it decides no appearance was requested, so the plugin carries a
        // [RemoteAdmin] section that names none of them and the pin's own defaults
        // answer. The section is empty and no case reads it back.
        var configSource = new IniConfigSource();
        var plugin = Plugin(UserExistsPassword, []);
        InstallSceneApplication(plugin, scene);
        SetField(plugin, "m_config", configSource.AddConfig("RemoteAdmin"));

        var body = UpdateUserCall(spec.Members, !spec.NoPassword);
        var request = Parse(body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);

        s_updateUserLogs.Lines.Clear();
        var ran = new[] { false };
        var reply = InvokeTrackedBody(
            plugin, request, caller, ran, "XmlRpcUpdateUserAccountMethod");
        var bytes = Serialize(reply);
        // The catch at 232-238 writes `e.Message` into the reply's `error` member and
        // into the log line beside the stack trace, so the reply is what proves the
        // cut below took the message and not part of the trace. It is also what says
        // whether the body reached 1442: on this body every throw leaves an `error`
        // behind and every case that carries none ran all the way, and
        // `UpdateUserLines` checks the two appearance lines against that reading
        // rather than trusting it.
        var error = (reply.Value as Hashtable)?["error"] as string;

        var serviceCalls = new JsonArray();
        foreach (var line in calls)
            serviceCalls.Add(line);

        return new JsonObject
        {
            ["label"] = spec.Label,
            ["method"] = UpdateUserMethod,
            ["request"] = Encoding.UTF8.GetString(body),
            ["body_ran"] = ran[0],
            // Whether the scene carried an authentication module at all. False on
            // the one case whose seed leaves `m_AuthenticationService` unset, which
            // is the reading the replay needs to build no authentication client:
            // `ChangeUserPassword` 2641 reads the null and 2647 skips the
            // `SetPassword`, and `success` stays false at 2646 so the warning at
            // 2652 is drawn either way.
            ["auth_module"] = !spec.NoAuthService,
            // The pin's own bytes: nothing here is generated, so there is nothing to
            // substitute and `reply_hex` is the hex of `reply` as written.
            ["reply_hex"] = Convert.ToHexStringLower(bytes),
            ["reply"] = Encoding.UTF8.GetString(bytes),
            ["reply_members"] = NormalizeMembers(Members(reply), null, ""),
            ["logs"] = UpdateUserLines(
                s_updateUserLogs, UpdateUserMethod, error, error is null),
            ["service_calls"] = serviceCalls,
            // How many forms the connector posted for this case (Q694d FIX 2). The
            // two `GetUserAccount` lines above are the two interface calls 1404 and
            // 2643 make; this is how many of them reached the wire, and the shipped
            // connector's name cache makes it one wherever the body gets that far.
            // A port that posts per call reddens this and not only the log.
            ["account_posts"] = accounts.Posts,
        };
    }

    /// <summary>
    /// The captured lines that belong to the method under test, with the two
    /// <c>UpdateUserAppearance</c> debug lines cut and the failure line's
    /// stack-trace half cut, exactly as <see cref="CreateUserLines"/> cuts them for
    /// the create section and for the reason Q688 and Q839 recorded: the trace names
    /// this file's line numbers and the compiler's closure numbering, moves when code
    /// above it moves, and is not in a reply.
    ///
    /// <para>
    /// Not folded into <see cref="CreateUserLines"/> although the two bodies are the
    /// same shape, for the reason this file names at <c>InvokeTrackedBody</c>:
    /// folding would move the create section's own code and regenerate
    /// `create-user.json`, and the anchor each reports in its own failure is the
    /// other's — 1215 against 1442.
    /// </para>
    ///
    /// <para>
    /// The appearance cut is counted over the whole capture before anything is
    /// removed, and the count is asserted against the case: a body that reached 1442
    /// carries both lines once each, and a body that threw before it carries neither.
    /// An <c>UpdateUserAppearance</c> that starts writing another line, or that stops
    /// writing one of these, therefore fails the recording instead of leaving a
    /// fixture whose cut is silently the wrong size.
    /// </para>
    ///
    /// <para>
    /// No line here is normalized: no principal is generated, no path reaches a
    /// message, and the culture is pinned, so every text below is the pin's and not
    /// the host's.
    /// </para>
    /// </summary>
    static JsonArray UpdateUserLines(
        CapturingLoggerFactory logs, string method, string? error, bool reachesAppearance)
    {
        const string prefix = "[RADMIN]: ";
        // Not a `const`: the prefix is built from the `method` parameter, and a
        // `const` cannot read one. The two appearance lines are the create section's
        // consts, so the cut below and the fixture's `appearance.cut` name one pair
        // of strings and neither section can name a line the other does not cut.
        var failed = prefix + "Method " + method + " failed.  Exception ";

        var entries = 0;
        var skipped = 0;
        foreach (var (_, text) in logs.Lines)
        {
            if (text == CreateUserAppearanceEntry)
                entries++;
            else if (text == CreateUserAppearanceAbsent)
                skipped++;
        }
        if (entries != (reachesAppearance ? 1 : 0) || skipped != (reachesAppearance ? 1 : 0))
        {
            throw new InvalidOperationException(
                $"a body that {(reachesAppearance ? "reached" : "did not reach")} 1442 owes "
                + $"{(reachesAppearance ? 1 : 0)} appearance lines and the capture holds "
                + $"{entries} updateUserAppearance and {skipped} Appearance update not requested");
        }

        var array = new JsonArray();
        foreach (var (_, text) in logs.Lines)
        {
            if (!text.StartsWith(prefix, StringComparison.Ordinal))
                continue;
            if (text == CreateUserAppearanceEntry || text == CreateUserAppearanceAbsent)
                continue;
            if (!text.StartsWith(failed, StringComparison.Ordinal))
            {
                array.Add(text);
                continue;
            }
            var message = text[failed.Length..];
            // .NET frames each stack line with three spaces and the word `at`.
            var trace = message.IndexOf("   at ", StringComparison.Ordinal);
            if (trace >= 0)
                message = message[..trace];
            if (!string.Equals(message, error, StringComparison.Ordinal))
            {
                throw new InvalidOperationException(
                    $"the catch line's message half is {message.Length} characters "
                    + $"and the reply's error member is {error?.Length.ToString() ?? "absent"}");
            }
            array.Add(failed + message);
        }
        return array;
    }

    /// <summary>One update-user request: the plugin's password first, then the case's members.</summary>
    static byte[] UpdateUserCall(string members, bool withPassword) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + UpdateUserMethod + "</methodName><params><param><value><struct>"
        + (withPassword ? Str("password", UserExistsPassword) : "") + members
        + "</struct></value></param></params></methodCall>");

    /// <summary>
    /// The request's base members: the two names 1358-1360 checks, and no more.
    /// <c>user_password</c> and the two coordinates are presence tests at
    /// 1378-1382 and not checks, so they are not in the base and a case that omits
    /// them is not refused.
    /// </summary>
    static string UpdateUserBase() =>
        Str("user_firstname", UpdateUserFirst)
        + Str("user_lastname", UpdateUserLast);

    /// <summary>
    /// The region the grid service answers at the default position. Its world
    /// coordinates are the request's own, which is what makes it the region the
    /// position lookup at 1430-1431 should have found; the pin never compares them,
    /// it reads the row's id, so the case is one the stub answers rather than one
    /// the pin resolves.
    /// </summary>
    static GridRegion UpdateUserHome()
    {
        var home = new GridRegion();
        home.RegionID = new UUID(UpdateUserHomeRegion);
        home.ScopeID = new UUID(UpdateUserRegionScope);
        home.RegionName = "HomeRegion";
        home.RegionLocX = UpdateUserRegionX * 256;
        home.RegionLocY = UpdateUserRegionY * 256;
        return home;
    }

    /// <summary>
    /// The cases, in the order the fixture records them: the two names alone, the
    /// five faces of the password step and of the member that runs it, the two the
    /// cast at 1378 refuses, the four shapes of the position, the three the
    /// conversion at 1379-1382 refuses, the account that is not there, the two names
    /// the check at 1358-1360 refuses, the plugin's own password check, and the
    /// <c>SetHome</c> answer the body does not read.
    /// </summary>
    static IEnumerable<UpdateUserSeed> UpdateUserSeeds()
    {
        var baseMembers = UpdateUserBase();
        var home = UpdateUserHome();
        var named = baseMembers
            + I4("start_region_x", UpdateUserRegionX)
            + I4("start_region_y", UpdateUserRegionY);
        var withPassword = baseMembers + Str("user_password", UpdateUserPassword);

        yield return new UpdateUserSeed
        {
            Label = "the two names alone answer success and write nothing else",
            Members = baseMembers,
        };
        // 1409-1413 runs the step and 1412 discards what it answers, so the
        // connector's false draws the warning at 2652 and the reply still says
        // success at 1444. Q694b recorded this and Q694c's create carries the same
        // warning; this is the reading of it on the modify body.
        yield return new UpdateUserSeed
        {
            Label = "the password member is set through the authentication service, which refuses it, and the reply still says success",
            Members = withPassword,
        };
        // The second lookup still runs — 2643 precedes the guard at 2647 — so the
        // recording carries that one call and the warning the null draws. The
        // create body's step at 2585-2591 answers this scene with no warning at all,
        // so the two bodies do not agree and only this one has a case for it.
        yield return new UpdateUserSeed
        {
            Label = "a scene with no authentication service warns of the password it did not set and still answers success",
            Members = withPassword,
            NoAuthService = true,
        };
        // `String.IsNullOrEmpty(password)` at 1409 is the guard and both faces read
        // as empty: the member is present, so 1378 casts it, and the cast of a nil
        // boxes as null. Neither reaches 2637.
        yield return new UpdateUserSeed
        {
            Label = "an empty password member skips the password step",
            Members = baseMembers + Str("user_password", ""),
        };
        yield return new UpdateUserSeed
        {
            Label = "a nil password member skips the password step",
            Members = baseMembers + Raw("user_password", "<nil/>"),
        };
        // The `(string)` cast at 1378 casts the boxed member directly, so a member
        // the deserializer boxes as anything but a string or a null throws the
        // runtime's own cast fault — before the scene is read at 1402 and the account
        // looked up at 1404, which is why both cases record no service call. Two
        // types are recorded and not one because the fault text names the boxed type.
        yield return new UpdateUserSeed
        {
            Label = "a boolean password member is refused by the string cast",
            Members = baseMembers + Raw("user_password", "<boolean>1</boolean>"),
        };
        yield return new UpdateUserSeed
        {
            Label = "an integer password member is refused by the string cast",
            Members = baseMembers + Raw("user_password", "<i4>5</i4>"),
        };
        yield return new UpdateUserSeed
        {
            Label = "the position the grid holds a region for homes the account on it",
            Members = named,
            Home = home,
        };
        // Q694d FIX 1: the destination the region under test hosts itself. Its own
        // connector cached the scene at `AddRegion` 152-153, so 1430's lookup is
        // answered from the cache at 263-265 and reaches no service — no
        // `GetRegionByPosition` line at all — and the `SetHome` at 1435 names the
        // scene's own region rather than one a grid answered. No password member, so
        // the replay's one password-carrying home case stays the one case.
        yield return new UpdateUserSeed
        {
            Label = "the destination the region hosts itself is answered from its own cache and no grid service is asked",
            Members = baseMembers
                + I4("start_region_x", UpdateUserSceneX)
                + I4("start_region_y", UpdateUserSceneY),
            LocalHome = true,
        };
        // 1432-1433 is the whole of the null face here: a warning and no home. The
        // create body falls back to the grid's default regions and then to the
        // scene's own (1203-1205, 2596-2604); this body does not, and
        // `GetDefaultRegions` is never called.
        yield return new UpdateUserSeed
        {
            Label = "no region at the position warns and no home is written",
            Members = named,
        };
        // 1428 asks for both halves, so one alone asks the grid for nothing.
        yield return new UpdateUserSeed
        {
            Label = "the x member alone asks for no position lookup",
            Members = baseMembers + I4("start_region_x", UpdateUserRegionX),
        };
        yield return new UpdateUserSeed
        {
            Label = "the y member alone asks for no position lookup",
            Members = baseMembers + I4("start_region_y", UpdateUserRegionY),
        };
        // `Convert.ToUInt32(object)` at 1379-1382 converts a string member and casts
        // an integer member, so the two spellings reach `GetRegionByPosition` as the
        // same position.
        yield return new UpdateUserSeed
        {
            Label = "the coordinates as string members convert to the same position",
            Members = baseMembers
                + Str("start_region_x", UpdateUserRegionX.ToString(CultureInfo.InvariantCulture))
                + Str("start_region_y", UpdateUserRegionY.ToString(CultureInfo.InvariantCulture)),
            Home = home,
        };
        // 0, 0 is the one position the create body treats as "no region asked for"
        // and warns about nothing (1203). This body has no such test: it asks the
        // grid at the world origin and takes the same warning as any other miss.
        yield return new UpdateUserSeed
        {
            Label = "the zero position is looked up like any other and warns when no region is there",
            Members = baseMembers + I4("start_region_x", 0) + I4("start_region_y", 0),
        };
        // The three faces the conversion refuses. Each is a throw the catch at
        // 1451-1455 answers with the zero avatar, and each is refused before the
        // scene is read at 1402, so no case records a service call.
        yield return new UpdateUserSeed
        {
            Label = "a negative coordinate is refused by the uint32 conversion",
            Members = baseMembers + I4("start_region_x", -1) + I4("start_region_y", UpdateUserRegionY),
        };
        yield return new UpdateUserSeed
        {
            Label = "a coordinate that is not a number is refused by the uint32 conversion",
            Members = baseMembers + Str("start_region_x", "north") + I4("start_region_y", UpdateUserRegionY),
        };
        yield return new UpdateUserSeed
        {
            Label = "a coordinate beyond the uint32 range is refused by the uint32 conversion",
            Members = baseMembers + Str("start_region_x", "4294967296") + I4("start_region_y", UpdateUserRegionY),
        };
        // 1404 answers null for a name no row holds and 1406-1407 throws, so the
        // modify body has no "the name is taken" face: the create's is the opposite
        // one. The catch writes the zero avatar and the reply carries it.
        yield return new UpdateUserSeed
        {
            Label = "the account the name lookup does not find throws and the reply carries the zero id",
            Members = baseMembers,
            AccountMissing = true,
        };
        // 1358-1360 checks the two names and no more. There is no
        // `CheckIntegerParams` call in this body at all, which is why the four cases
        // above omit a coordinate or a password instead of being refused for it.
        yield return new UpdateUserSeed
        {
            Label = "the first name is missing",
            Members = baseMembers.Replace(Str("user_firstname", UpdateUserFirst), ""),
        };
        yield return new UpdateUserSeed
        {
            Label = "the last name is missing",
            Members = baseMembers.Replace(Str("user_lastname", UpdateUserLast), ""),
        };
        yield return new UpdateUserSeed
        {
            Label = "the first name is empty",
            Members = baseMembers.Replace(
                Str("user_firstname", UpdateUserFirst), Str("user_firstname", "")),
        };
        // The one face 227's check refuses before the body runs, so the request line
        // at 1347 and the warning at 1348 are both absent and `body_ran` is false.
        yield return new UpdateUserSeed
        {
            Label = "the plugin's own password check refuses before the body runs",
            Members = baseMembers,
            NoPassword = true,
        };
        // 1435 discards what `SetHome` answers. The create body warns on a false
        // (2606-2609); this one records the call and its answer and answers success
        // either way, which is the reading the case carries.
        yield return new UpdateUserSeed
        {
            Label = "the home the grid user service refuses is recorded and the method still answers success",
            Members = withPassword + I4("start_region_x", UpdateUserRegionX) + I4("start_region_y", UpdateUserRegionY),
            Home = home,
            HomeResult = false,
        };
    }

    /// <summary>
    /// One update-user case: the request it posts and the answers the scene's
    /// services give. <see cref="UpdateUserSeeds"/> builds them.
    /// </summary>
    public sealed class UpdateUserSeed
    {
        public string Label = "";

        /// <summary>The members beyond the two names.</summary>
        public string Members = "";

        /// <summary>The region <c>GetRegionByPosition</c> answers, or null for none.</summary>
        public GridRegion Home;

        /// <summary>The accounts service holds no row for the name at all (1404).</summary>
        public bool AccountMissing;

        /// <summary>
        /// The scene's grid service is the pin's own
        /// <c>RegionGridServicesConnector</c>, enabled standalone and holding the
        /// scene, so the position lookup at 1430 is answered from the entry
        /// <c>AddRegion</c> 152-153 cached (Q694d FIX 1). Every other case keeps a
        /// dispatch proxy with an empty cache.
        /// </summary>
        public bool LocalHome;

        /// <summary>
        /// Leaves <c>m_AuthenticationService</c> unset, so the scene's own getter
        /// answers null at <c>ChangeUserPassword</c> 2641 and 2647 skips the
        /// <c>SetPassword</c>. <c>success</c> stays false at 2646 and the warning at
        /// 2652 is drawn either way, which is the face this seed records: the pin's
        /// create body guards the same step the other way round (2585-2591 warns only
        /// inside the null check), so the two bodies do not answer the same scene the
        /// same way and only this one has a case for it.
        /// </summary>
        public bool NoAuthService;

        /// <summary>What <c>SetHome</c> answers (1435), which the body does not read.</summary>
        public bool HomeResult = true;

        /// <summary>
        /// Omits the plugin's own password member, the one face 227's check refuses
        /// before the body runs.
        /// </summary>
        public bool NoPassword;
    }

    // ------------------------------------------- the update-user's own connectors

    /// <summary>
    /// The accounts service behind the update-user cases (Q694d FIX 2): the
    /// connector `Grid.ini` 19 selects, enabled over a loopback accounts server on a
    /// port nothing else binds, writing into the case's one shared call list.
    ///
    /// <para>
    /// A recording subclass and not a stub. <c>StubAccountService</c> answers the
    /// interface and nothing else, so it cannot say whether a lookup reached the
    /// wire, and the claim FIX 2 turns on is that the two interface calls 1404 and
    /// 2643 make are one POST. Only the shipped connector's own
    /// <c>UserAccountCache</c> can produce that, so the cache is the pin's and not
    /// this file's.
    /// </para>
    ///
    /// <para>
    /// One connector per case and not one for the section: the cache is per
    /// connector, and a section-wide one would answer the second case's lookup with
    /// the first case's row and leave <c>account_posts</c> at zero for every case
    /// after the first. Disposed with the case, which stops the server.
    /// </para>
    /// </summary>
    sealed class UpdateUserAccounts : IDisposable
    {
        private readonly BaseHttpServer server;
        private readonly AccountStream recorder;

        /// <summary>The connector the scene carries.</summary>
        public RecordingAccountConnector Connector { get; }

        /// <summary>How many forms the connector posted for the case.</summary>
        public int Posts => recorder.Count();

        public UpdateUserAccounts(int port, List<string> calls, bool seeded)
        {
            recorder = new AccountStream();
            server = new BaseHttpServer((uint)port) { ListenIPAddress = IPAddress.Loopback };
            server.AddStreamHandler(recorder);
            server.Start(false, false);
            // `Start` 1987-2034 catches every exception a bind raises into a log
            // line, so a server that never listened would leave the connector's
            // POST to be refused and caught by `SendAndGetReply` 379-384 as a
            // null: a wrong fixture and not an error. Wait for the port to accept
            // and fail the recording if it never does.
            WaitListening(port);

            var source = new IniConfigSource();
            source.AddConfig("Modules");
            source.AddConfig("UserAccountService");
            source.Configs["Modules"].Set(
                "UserAccountServices", "RemoteUserAccountServicesConnector");
            source.Configs["UserAccountService"].Set(
                "UserAccountServerURI", $"http://127.0.0.1:{port}");

            Connector = new RecordingAccountConnector { Calls = calls, Recorder = recorder };
            Connector.Initialise(source);

            // The reply every form is answered with, written by the pin's own
            // `ServerUtils.BuildXmlResponse` (417-432) and not by hand: it is the
            // shape `UserAccountServicesConnector.SendAndGetReply` 388-397 reads
            // back, and a case whose seed holds no row is answered with an empty
            // response, which `ParseXmlResponse` 509-526 scans to an empty
            // dictionary and the connector's `ContainsKey("result")` then answers
            // null for.
            recorder.NextReply = Encoding.UTF8.GetBytes(
                seeded ? UpdateUserAccountRow() : UpdateUserNoRow());
        }

        public void Dispose() => server.Stop(true);
    }

    /// <summary>
    /// The row the loopback accounts server answers a seeded case with. The three
    /// cells are the ones the connector's own read needs: <c>UserAccount</c>'s
    /// dictionary constructor (125-170) makes every cell optional,
    /// <c>PrincipalID</c> is what 1435 and the reply's <c>avatar_uuid</c> carry,
    /// and <c>FirstName</c>/<c>LastName</c> are what <c>Name</c> 102-105 spells —
    /// the key <c>UserAccountCache.Cache</c> 86-95 stores a hit under and
    /// <c>Get(string)</c> 112-124 looks up, lowercasing at 116. A row without them
    /// would cache under a single space and the second lookup would miss it, which is
    /// the one thing this fixture exists to witness does not happen.
    /// </summary>
    static string UpdateUserAccountRow() => OpenSim.Server.Base.ServerUtils.BuildXmlResponse(
        new Dictionary<string, object>
        {
            ["result"] = new Dictionary<string, object>
            {
                ["PrincipalID"] = UpdateUserAvatar,
                ["FirstName"] = UpdateUserFirst,
                ["LastName"] = UpdateUserLast,
            },
        });

    /// <summary>The answer a case whose seed holds no row for the name gets.</summary>
    static string UpdateUserNoRow() =>
        OpenSim.Server.Base.ServerUtils.BuildXmlResponse(new Dictionary<string, object>());

    /// <summary>
    /// The loopback accounts server's stream handler: takes the POST at
    /// <c>/accounts</c> — the path <c>UserAccountServicesConnector.SendAndGetReply</c>
    /// 369 builds from the configured URI — keeps the body it was given and answers
    /// with the reply the case named. The shape <c>AuthRecorder</c> carries and for
    /// the same reason: the count is the witness FIX 2 turns on, and the body is what
    /// says which scope the form asked at.
    /// </summary>
    sealed class AccountStream : BaseStreamHandler
    {
        public readonly List<(string Path, string ContentType, string Body)> Posts = new();

        /// <summary>The bytes every request is answered with.</summary>
        public byte[] NextReply = [];

        public AccountStream()
            : base("POST", "/accounts")
        {
        }

        protected override byte[] ProcessRequest(string path, Stream requestData,
                IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            string body = new StreamReader(requestData, Encoding.UTF8).ReadToEnd();
            lock (Posts)
                Posts.Add((path, httpRequest.ContentType, body));
            return NextReply;
        }

        public int Count()
        {
            lock (Posts)
                return Posts.Count;
        }
    }

    /// <summary>
    /// The shipped connector with the interface call recorded (Q694d FIX 2). The
    /// override writes one line and decides nothing: the cache check, the post and
    /// the parse are <c>RemoteUserAccountServicesConnector</c>'s own 145-158 over
    /// <c>UserAccountServicesConnector</c>'s 89-102, and this subclass adds no cell
    /// to either.
    /// </summary>
    sealed class RecordingAccountConnector : RemoteUserAccountServicesConnector
    {
        /// <summary>The case's one shared call list.</summary>
        public List<string> Calls = new();

        /// <summary>The server behind the connector, for the post count.</summary>
        public AccountStream Recorder;

        public override UserAccount GetUserAccount(UUID scopeID, string firstName, string lastName)
        {
            int before = Recorder.Count();
            var found = base.GetUserAccount(scopeID, firstName, lastName);
            // Counted rather than assumed. A hit in `m_Cache` returns at 149-151
            // without reaching `SendAndGetReply`, so no form is posted and the line
            // says so; the two interface calls the fixture carries and the one post
            // it counts beside them are two witnesses and not one.
            var posted = Recorder.Count() > before;
            Calls.Add(
                $"GetUserAccount name={firstName} {lastName} scope={scopeID} -> "
                + (found is null ? "missing" : "found principal " + found.PrincipalID)
                + (posted ? "" : " (cached)"));
            return found;
        }
    }

    /// <summary>
    /// The grid service the one local-home case carries (Q694d FIX 1): the pin's own
    /// connector, initialised standalone and never given a remote service.
    /// </summary>
    static RegionGridServicesConnector UpdateUserLocalGrid()
    {
        // The ini `SceneHelpers.StartGridService` (SceneHelpers.cs 270-284) uses and
        // the agents section's scenes already run on: the connector enabled through
        // `[Modules] GridServices`, which its own `Initialise` 82 compares against
        // `Name` 72-75; a local service loaded from `[GridService] LocalServiceModule`
        // 104-112 against the null data store; and no `NetworkConnector`, so
        // `m_RemoteGridService` stays null and `Initialise` 87 logs the standalone
        // mode. That is the state FIX 1 names — the destination hosted locally with
        // its remote grid lookup unavailable.
        //
        // The loaded service is never reached on this case, because the cache answers
        // at 263-265. It is what makes `InitialiseServices` 95-133 return true and so
        // `m_Enabled` true, without which `AddRegion` 145-147 caches nothing; and a
        // case whose position were not cached would fall through to it and find
        // nothing in the null store rather than answer quietly.
        var source = new IniConfigSource();
        source.AddConfig("Modules");
        source.AddConfig("GridService");
        source.Configs["Modules"].Set("GridServices", "RegionGridServicesConnector");
        source.Configs["GridService"].Set("StorageProvider", "OpenSim.Data.Null.dll:NullRegionData");
        source.Configs["GridService"].Set(
            "LocalServiceModule", "OpenSim.Services.GridService.dll:GridService");
        source.Configs["GridService"].Set("ConnectionString", "!static");
        var connector = new RegionGridServicesConnector();
        connector.Initialise(source);
        return connector;
    }

    /// <summary>
    /// The invocation FIX 3 asks the fixture to carry (Q694d): 2648's
    /// <c>SetPassword</c>, its two arguments and the answer. The answer is the bare
    /// false the pin's own connector gives (155-159, "nope, we don't do this") and
    /// the proxy answers the same, so neither opens a socket and the count of
    /// outgoing authentication requests stays zero. What the line adds is the two
    /// arguments — the principal 2643's lookup returned and the password the request
    /// carried — which no earlier witness read, and which is why a port could answer
    /// a constant false with every case still passing. The password is this file's
    /// own synthetic constant and already in the recorded request; it is not a
    /// credential.
    /// </summary>
    static object UpdateUserSetPassword(List<string> calls, object[] args)
    {
        calls.Add($"SetPassword principal={args[0]} password={args[1]} -> False");
        return false;
    }

    // -------------------------------------------------------------------- acl

    /// <summary>The password every access-list case carries, as the checks require.</summary>
    public const string AclPassword = "s3cret-pass";

    /// <summary>
    /// The scope id the fixture scenes carry. <c>XmlRpcAccessListAdd</c> reads
    /// <c>scene.RegionInfo.ScopeID</c> at 2015,
    /// <c>XmlRpcAccessListRemove</c> at 2064 and
    /// <c>XmlRpcAccessListList</c> at 2115 and hands it to the account lookup,
    /// so a recording that names it says which scope the answer came from.
    /// </summary>
    public const string AclScope = "00000000-0000-4000-8000-000000000d02";

    /// <summary>The fixture region's id.</summary>
    public const string AclRegionId = "00000698-0000-4000-8000-000000000001";

    /// <summary>The second region the reload walk reaches.</summary>
    public const string AclSecondId = "00000698-0000-4000-8000-000000000002";

    /// <summary>The fixture region's name.</summary>
    public const string AclRegionName = "Acl Fixture";

    /// <summary>The second region's name.</summary>
    public const string AclSecondName = "Acl Fixture Two";

    /// <summary>The log lines the access-list cases capture.</summary>
    static readonly CapturingLoggerFactory s_aclLogs = new();

    /// <summary>The three principals the cases act with.</summary>
    static readonly UUID AclAlpha = UUID.Parse("00000000-0000-4000-8000-000000000a01");

    static readonly UUID AclBeta = UUID.Parse("00000000-0000-4000-8000-000000000a02");

    static readonly UUID AclGamma = UUID.Parse("00000000-0000-4000-8000-000000000a03");

    /// <summary>
    /// <c>acl.json</c> (Q698): the seven bodies P5.77b ports —
    /// <c>XmlRpcAccessListClear</c> (1977-1997, registered as
    /// <c>admin_acl_clear</c> at 157), <c>XmlRpcAccessListAdd</c> (1999-2046,
    /// 158), <c>XmlRpcAccessListRemove</c> (2048-2096, 159),
    /// <c>XmlRpcAccessListList</c> (2098-2127, 160), <c>XmlRpcEstateReload</c>
    /// (2129-2143, 161), <c>XmlRpcRefreshSearch</c> (2310-2334, 164) and
    /// <c>XmlRpcRefreshMap</c> (2336-2363, 165) — each run through the
    /// plugin's own <c>InvokeXmlRpcMethod</c> (215-242) over a real pinned
    /// <c>Scene</c>, so every reply here is what the server answers and a throw
    /// inside the body lands in the pin's catch (232-239) rather than in the
    /// fixture. Each case records the reply's bytes and members, the log lines,
    /// the calls its services took, the estate every scene in the manager holds
    /// afterwards, and whether a module the body asks the scene for was there.
    ///
    /// <para>
    /// What the recording normalises, each because the pin's own order is not
    /// reproducible between runs. <c>XmlRpcAccessListAdd</c> 2019 and
    /// <c>XmlRpcAccessListRemove</c> 2069 walk
    /// <c>((Hashtable)requestData["users"]).Values</c>, and a
    /// <c>Hashtable</c> enumerates in an order this fixture cannot fix, so the
    /// service calls and the <c>LogDebug</c> line at 2026 are recorded sorted
    /// into arrays of their own, the ordered log array carries the Information
    /// lines and the catch's line alone, and the two cases that make a lookup
    /// throw name one user only. <c>XmlRpcRefreshMap</c> 2351 hands the upload
    /// to <c>Util.FireAndForget</c>, so the run sets the pin's own
    /// <c>RegressionTest</c> hook (Util.cs 104 and 3379-3387), which fires the
    /// call on this thread and, on the way, fixes the thread's culture to en-US;
    /// the case reads the module's calls after the reply rather than whenever a
    /// pool thread gets to them, and this method puts the culture back with the
    /// other two. <c>XmlRpcAccessListList</c> 2111-2124 builds its <c>users</c>
    /// reply as a <c>Hashtable</c>, which <see cref="Serialize"/>'s
    /// <see cref="Ordered"/> already puts into ordinal key order.
    /// </para>
    /// </summary>
    static JsonNode AclCases(string revision)
    {
        var logger = LoggerProvider.LoggerFactory;
        var fire = Util.FireAndForgetMethod;
        // The regression hook does not leave the thread as it found it: the path
        // it selects at Util.cs 3379-3387 wraps the posted call in
        // `Culture.SetCurrentCulture()`, which fixes this thread's culture to
        // en-US and keeps it. A section recorded after this one reads the ambient
        // culture and would write a name of its own into its fixture, so the
        // culture goes back with the other two.
        var culture = CultureInfo.CurrentCulture;
        try
        {
            LoggerProvider.LoggerFactory = s_aclLogs;
            // The enum, not the field of the same name inside `Util`: the pin's
            // own hook, which runs the posted call on this thread instead of a
            // pool thread, so the recorded reply already carries the upload.
            Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
            var root = new JsonObject
            {
                ["revision"] = revision,
                ["scope_id"] = AclScope,
                ["region_id"] = AclRegionId,
                ["region_name"] = AclRegionName,
                ["fire_and_forget"] = "RegressionTest",
            };
            var cases = new JsonArray();
            foreach (var spec in AclSeeds())
                cases.Add(AclCase(spec));
            root["cases"] = cases;
            return root;
        }
        finally
        {
            LoggerProvider.LoggerFactory = logger;
            Util.FireAndForgetMethod = fire;
            CultureInfo.CurrentCulture = culture;
        }
    }

    /// <summary>One case: a fresh scene, one request, and what came back.</summary>
    static JsonObject AclCase(AclSeed spec)
    {
        var region = new RegionInfo
        {
            RegionName = AclRegionName,
            RegionID = new UUID(AclRegionId),
            ScopeID = new UUID(AclScope),
        };
        region.Persistent = spec.Persistent;
        var scene = new Scene(region);
        if (spec.Seeded.Length > 0)
            scene.RegionInfo.EstateSettings.EstateAccess = spec.Seeded;

        var accounts = new AclAccountService();
        foreach (var (first, last, principal) in spec.Accounts)
            accounts.ByName[(first, last)] = principal;
        foreach (var (principal, first, last) in spec.ById)
            accounts.ById[principal] = (first, last);
        // The case whose account service does not answer swaps the stub for the
        // pin's own connector, whose failure path is the one a region meets in
        // production; see <see cref="AclSeed.SilentAccounts"/>.
        object accountService = spec.SilentAccounts
            ? new OpenSim.Services.Connectors.UserAccountServicesConnector(string.Empty)
            : accounts;
        if (spec.HasAccountService)
            SetField(scene, "m_UserAccountService", accountService);

        // The two modules the refresh bodies ask the scene for. The search one
        // carries a single member and is a class of its own; the map one is a
        // dispatch proxy over the pinned interface, because its second overload
        // takes an `SKBitmap` this file has no reason to name.
        var search = new AclSearchModule();
        if (spec.SearchModule)
            // The type argument is spelled out because the generic infers its key
            // from the static type: a concrete variable would register under
            // `AclSearchModule`, and the pin's request for `ISearchModule` would
            // then find nothing and answer `success=false`.
            scene.RegisterModuleInterface<ISearchModule>(search);

        var mapCalls = new List<string>();
        if (spec.MapModule)
        {
            var recorded = mapCalls;
            scene.RegisterModuleInterface(SceneProxy.For<IMapImageUploadModule>((method, args) =>
            {
                if (method == "UploadMapTile" && args.Length == 1)
                {
                    var target = args[0] as IScene;
                    recorded.Add(
                        $"UploadMapTile {target?.RegionInfo?.RegionName} {target?.RegionInfo?.RegionID}");
                    return null;
                }

                throw new NotSupportedException(
                    $"IMapImageUploadModule.{method} is not part of the access-list fixture");
            }));
        }

        // Every scene the manager holds, in the order the case seeded them, with
        // the estate object each one carried before the call: the reload walk
        // replaces the object, the access-list bodies act on the one they hold.
        // `Seed` is that object's allow list read here, before the call, and
        // recorded beside the after-state: the bodies assign onto this very
        // object, so a reader cannot recover the seed from `access` alone, and a
        // case that adds or removes counts from a list it did not name.
        var scene_seed = Ids(scene.RegionInfo.EstateSettings.EstateAccess);
        var scenes = new List<(string Label, Scene Scene, EstateSettings Before, JsonNode Seed)>
        {
            (AclRegionName, scene, scene.RegionInfo.EstateSettings, scene_seed),
        };
        var estates = new StubEstateService { ThrowsOnStore = spec.ThrowsOnStore };
        if (spec.Stored is not null)
            estates.ByRegion[region.RegionID] = spec.Stored;
        foreach (var (id, name, stored) in spec.Others)
        {
            var other = new RegionInfo
            {
                RegionName = name,
                RegionID = id,
                ScopeID = new UUID(AclScope),
            };
            var otherScene = new Scene(other);
            if (stored is not null)
                otherScene.RegionInfo.EstateSettings.EstateAccess = stored.EstateAccess;
            var other_seed = Ids(otherScene.RegionInfo.EstateSettings.EstateAccess);
            scenes.Add((name, otherScene, otherScene.RegionInfo.EstateSettings, other_seed));
            if (stored is not null)
                estates.ByRegion[id] = stored;
        }

        var manager = new SceneManager();
        foreach (var (_, one, _, _) in scenes)
            manager.Add(one);
        var plugin = Plugin(AclPassword, []);
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, new FixtureApplication(manager, spec.HasEstateService ? estates : null));

        var body = Encoding.UTF8.GetBytes(
            "<methodCall><methodName>" + spec.Method + "</methodName><params>"
            + "<param><value><struct>" + Str("password", AclPassword) + spec.Members
            + "</struct></value></param>"
            + "<param><value><string>ignored</string></value></param>"
            + "</params></methodCall>");
        var request = Parse(body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);

        s_aclLogs.Lines.Clear();
        accounts.Calls.Clear();
        estates.Calls.Clear();
        mapCalls.Clear();
        var ran = new[] { false };
        var reply = InvokeTrackedBody(plugin, request, caller, ran, spec.Body);
        var bytes = Serialize(reply);
        var error = (reply.Value as Hashtable)?["error"] as string;

        var after = new JsonArray();
        foreach (var (label, one, before, seed) in scenes)
        {
            after.Add(new JsonObject
            {
                ["label"] = label,
                ["estate_id"] = (long)one.RegionInfo.EstateSettings.EstateID,
                ["estate_name"] = one.RegionInfo.EstateSettings.EstateName,
                ["seeded"] = seed,
                ["access"] = Ids(one.RegionInfo.EstateSettings.EstateAccess),
                ["swapped"] = !ReferenceEquals(before, one.RegionInfo.EstateSettings),
            });
        }

        return new JsonObject
        {
            ["label"] = spec.Label,
            ["method"] = spec.Method,
            ["body"] = spec.Body,
            ["request"] = Encoding.UTF8.GetString(body),
            ["body_ran"] = ran[0],
            ["reply_hex"] = Convert.ToHexStringLower(bytes),
            ["reply"] = Encoding.UTF8.GetString(bytes),
            ["reply_members"] = Members(reply),
            ["logs"] = AclLines(s_aclLogs, error),
            ["adding"] = AclAdding(s_aclLogs),
            ["account_service"] = !spec.HasAccountService
                ? "none"
                : spec.SilentAccounts
                    ? "UserAccountServicesConnector with an empty server URI"
                    : "AclAccountService",
            ["service_calls"] = Sorted(accounts.Calls),
            ["estate_service_calls"] = Sorted(estates.Calls),
            ["scenes"] = after,
            ["search_refreshes"] = search.Refreshes,
            ["map_calls"] = Sorted(mapCalls),
            ["persistent"] = spec.Persistent,
        };
    }

    /// <summary>
    /// The log lines in the pin's order, minus the <c>LogDebug</c> ones, which
    /// come from a <c>Hashtable</c> walk whose order is not reproducible and are
    /// recorded sorted into <see cref="AclAdding"/> instead. Each entry carries
    /// its level, because the port answers a level of its own and the recording
    /// says which line the pin wrote at which level.
    ///
    /// The catch's line (234-235) carries the exception's stack trace after its
    /// message, and the trace names this file's own line numbers and the
    /// compiler's closure numbering, so it is cut here exactly as
    /// <see cref="RadminLines"/> cuts it — against the reply's own
    /// <c>error</c> member rather than trusted, so a cut that took too much of
    /// one throws in the recording instead of reddening a replay that would read
    /// it as an agreement.
    /// </summary>
    static JsonArray AclLines(CapturingLoggerFactory logs, string? error)
    {
        const string prefix = "[RADMIN]: ";
        const string marker = " failed.  Exception ";
        var array = new JsonArray();
        foreach (var (level, line) in logs.Lines)
        {
            if (!line.StartsWith(prefix, StringComparison.Ordinal) || level == "Debug")
                continue;
            var text = line;
            var cut = text.IndexOf(marker, StringComparison.Ordinal);
            if (cut >= 0)
            {
                var message = text[(cut + marker.Length)..];
                // .NET frames each stack line with three spaces and the word `at`.
                var trace = message.IndexOf("   at ", StringComparison.Ordinal);
                if (trace >= 0)
                    message = message[..trace];
                if (!string.Equals(message, error, StringComparison.Ordinal))
                    throw new InvalidOperationException(
                        $"the catch line's message half is {message.Length} characters "
                        + $"and the reply's error member is {error?.Length.ToString() ?? "absent"}");
                text = text[..cut] + marker + message;
            }

            array.Add(new JsonObject { ["level"] = level, ["text"] = text });
        }

        return array;
    }

    /// <summary>
    /// The <c>LogDebug</c> lines <c>XmlRpcAccessListAdd</c> 2026 writes for each
    /// name it resolved, sorted ordinal-ly: the body walks a
    /// <c>Hashtable</c>'s <c>Values</c>, whose order is this process's and not
    /// the next one's, and the line's own text carries the name and the region
    /// so the sorted array says which names resolved without claiming an order.
    /// </summary>
    static JsonArray AclAdding(CapturingLoggerFactory logs)
    {
        const string prefix = "[RADMIN]: adding ";
        var lines = new List<string>();
        foreach (var (level, text) in logs.Lines)
        {
            if (level == "Debug" && text.StartsWith(prefix, StringComparison.Ordinal))
                lines.Add(text);
        }

        lines.Sort(StringComparer.Ordinal);
        var array = new JsonArray();
        foreach (var line in lines)
            array.Add(line);
        return array;
    }

    /// <summary>One recorded call list, sorted ordinal-ly for the reason above.</summary>
    static JsonArray Sorted(List<string> calls)
    {
        var ordered = new List<string>(calls);
        ordered.Sort(StringComparer.Ordinal);
        var array = new JsonArray();
        foreach (var line in ordered)
            array.Add(line);
        return array;
    }

    /// <summary>One uuid per entry, in the order the pin's own array holds it.</summary>
    static JsonArray Ids(UUID[] ids)
    {
        var array = new JsonArray();
        foreach (var id in ids)
            array.Add(id.ToString());
        return array;
    }

    /// <summary>
    /// The <c>users</c> member <c>XmlRpcAccessListAdd</c> tests at 2013 and casts
    /// at 2017, and <c>XmlRpcAccessListRemove</c> at 2062 and 2067:
    /// a struct the body casts to a <c>Hashtable</c> and walks by
    /// <c>Values</c> alone, so the keys are the deserializer's own index strings
    /// and carry nothing. No names gives the empty struct, which takes the
    /// <c>Contains("users")</c> branch and adds or removes nothing.
    /// </summary>
    static string Users(params string[] names)
    {
        var builder = new StringBuilder("<member><name>users</name><value><struct>");
        for (var index = 0; index < names.Length; index++)
        {
            builder.Append("<member><name>").Append(index)
                .Append("</name><value><string>")
                .Append(WebUtility.HtmlEncode(names[index]))
                .Append("</string></value></member>");
        }

        return builder.Append("</struct></value></member>").ToString();
    }

    /// <summary>
    /// One estate row for the service to answer, named so a recording can tell
    /// the row it stored from the one the scene already held.
    /// </summary>
    static EstateSettings AclEstateRow(string name, uint id, params UUID[] access)
    {
        var settings = new EstateSettings { EstateName = name, EstateID = id };
        if (access.Length > 0)
            settings.EstateAccess = access;
        return settings;
    }

    /// <summary>
    /// The cases, in the order the fixture records them: the four list bodies
    /// first, each with its answers and then its refusals, then the reload walk,
    /// then the two refresh bodies. A refusal carries the members the pin set
    /// before it threw, which is why <c>admin_acl_clear</c>'s three answer
    /// <c>success</c> true and not false: 1984 sets it before
    /// <c>CheckRegionParams</c> at 1986 and the catch at 237 adds
    /// <c>success</c> false and <c>error</c> beside it, and a
    /// <c>Hashtable</c> keeps one key, so the last write wins.
    /// </summary>
    static AclSeed[] AclSeeds()
    {
        var byName = Str("region_name", AclRegionName);
        var byId = Str("region_id", AclRegionId);
        var unknownId = Str("region_id", "00000698-0000-4000-8000-0000000000ff");
        var unknownName = Str("region_name", "No Such Region");
        const string alpha = "Alpha Avatar";
        const string beta = "Beta Body";
        const string gamma = "Gamma Ghost";
        return
        [
            // ------------------------------------------------- admin_acl_clear
            new()
            {
                Label = "clear empties a seeded list and stores it",
                Method = "admin_acl_clear",
                Body = "XmlRpcAccessListClear",
                Members = byName,
                Seeded = [AclAlpha, AclBeta],
            },
            new()
            {
                Label = "clear of an empty list still stores",
                Method = "admin_acl_clear",
                Body = "XmlRpcAccessListClear",
                Members = byId,
            },
            new()
            {
                Label = "clear of a region whose estate is not persistent empties and stores nothing",
                Method = "admin_acl_clear",
                Body = "XmlRpcAccessListClear",
                Members = byName,
                Seeded = [AclAlpha],
                Persistent = false,
            },
            new()
            {
                Label = "clear with no region parameter",
                Method = "admin_acl_clear",
                Body = "XmlRpcAccessListClear",
                Members = "",
                Seeded = [AclAlpha],
            },
            new()
            {
                Label = "clear with a region id the manager does not hold",
                Method = "admin_acl_clear",
                Body = "XmlRpcAccessListClear",
                Members = unknownId,
                Seeded = [AclAlpha],
            },
            new()
            {
                Label = "clear with a region name the manager does not hold",
                Method = "admin_acl_clear",
                Body = "XmlRpcAccessListClear",
                Members = unknownName,
                Seeded = [AclAlpha],
            },

            // --------------------------------------------------- admin_acl_add
            new()
            {
                Label = "add one name the account service holds",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(alpha),
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "add two names and the service holds one",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(alpha, beta),
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "add a user who is on the list already",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(alpha),
                Seeded = [AclAlpha],
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "add with no users member",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName,
                Seeded = [AclAlpha],
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "add an empty users struct",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(),
                Seeded = [AclAlpha],
            },
            new()
            {
                Label = "add a name that is one word",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                // One word, so the split yields a single part and the pin reads
                // the second one out of range before it asks the service
                // anything: no account is needed for the case to mean what it says.
                Members = byName + Users("Cherub"),
            },
            new()
            {
                Label = "add a name with two spaces between its halves",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                // 2021's `name.Split()` takes no argument, so it splits on the
                // character set `char.IsWhiteSpace` reads and **keeps the empty
                // parts** — measured against the pinned runtime, not read off the
                // docs. Two spaces therefore yield three parts, the pin reads the
                // first two and asks for a last name that is empty, the account
                // the service does hold is never found, and the add answers 0 with
                // no error (TB450). The name below is the one the service holds, so
                // the case records the miss and not a service that lacks the row.
                Members = byName + Users("Dee  Deep"),
                Accounts = [("Dee", "Deep", AclGamma)],
            },
            new()
            {
                Label = "add a name whose halves are separated by a tab",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                // The same split, and the other face of it: a tab is whitespace, so
                // the two halves do resolve and the add succeeds. Together the two
                // cases fix the separator set rather than one character.
                Members = byName + Users("Eve\tEvette"),
                Accounts = [("Eve", "Evette", AclGamma)],
            },
            new()
            {
                Label = "add a name with an empty first half",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                // A leading space yields an empty first part and the same miss as
                // two spaces between, from the other end.
                Members = byName + Users(" Frank"),
                Accounts = [("Frank", "Field", AclGamma)],
            },
            new()
            {
                Label = "add where the account service does not answer",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(gamma),
                Seeded = [AclBeta],
                SilentAccounts = true,
            },
            new()
            {
                Label = "add where the estate service throws on the store, after the list changed",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(alpha),
                Seeded = [AclBeta],
                Accounts = [("Alpha", "Avatar", AclAlpha)],
                ThrowsOnStore = true,
            },
            new()
            {
                Label = "add on a scene that carries no account service",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(alpha),
                HasAccountService = false,
            },
            new()
            {
                Label = "add with the region's estate not persistent",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = byName + Users(alpha),
                Accounts = [("Alpha", "Avatar", AclAlpha)],
                Persistent = false,
            },
            new()
            {
                Label = "add with no region parameter",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = "",
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "add with a region name the manager does not hold",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                Members = unknownName,
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },

            // ------------------------------------------------ admin_acl_remove
            new()
            {
                Label = "remove one name that is on the list",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = byName + Users(alpha),
                Seeded = [AclAlpha, AclBeta],
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "remove a name that is not on the list",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = byName + Users(beta),
                Seeded = [AclAlpha],
                Accounts = [("Beta", "Body", AclBeta)],
            },
            new()
            {
                Label = "remove the same name twice",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = byName + Users(alpha, alpha),
                Seeded = [AclAlpha, AclBeta],
                Accounts = [("Alpha", "Avatar", AclAlpha)],
            },
            new()
            {
                Label = "remove with no users member",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = byName,
                Seeded = [AclAlpha],
            },
            new()
            {
                Label = "remove where the account service does not answer",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = byName + Users(gamma),
                Seeded = [AclAlpha, AclBeta],
                SilentAccounts = true,
            },
            new()
            {
                Label = "remove where the estate service throws on the store, after the list changed",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = byName + Users(alpha),
                Seeded = [AclAlpha, AclBeta],
                Accounts = [("Alpha", "Avatar", AclAlpha)],
                ThrowsOnStore = true,
            },
            new()
            {
                Label = "remove with no region parameter",
                Method = "admin_acl_remove",
                Body = "XmlRpcAccessListRemove",
                Members = "",
                Seeded = [AclAlpha],
            },

            // -------------------------------------------------- admin_acl_list
            new()
            {
                Label = "list a seeded list whose rows the service holds",
                Method = "admin_acl_list",
                Body = "XmlRpcAccessListList",
                Members = byName,
                Seeded = [AclAlpha, AclBeta],
                ById = [(AclAlpha, "Alpha", "Avatar"), (AclBeta, "Beta", "Body")],
            },
            new()
            {
                Label = "list a seeded list whose ids the service holds no row for",
                Method = "admin_acl_list",
                Body = "XmlRpcAccessListList",
                Members = byName,
                Seeded = [AclGamma],
            },
            new()
            {
                Label = "list an empty list",
                Method = "admin_acl_list",
                Body = "XmlRpcAccessListList",
                Members = byName,
            },
            new()
            {
                Label = "list on a scene that carries no account service",
                Method = "admin_acl_list",
                Body = "XmlRpcAccessListList",
                Members = byName,
                Seeded = [AclAlpha],
                HasAccountService = false,
            },
            new()
            {
                Label = "list with no region parameter",
                Method = "admin_acl_list",
                Body = "XmlRpcAccessListList",
                Members = "",
                Seeded = [AclAlpha],
                ById = [(AclAlpha, "Alpha", "Avatar")],
            },

            // ---------------------------------------------- admin_estate_reload
            new()
            {
                Label = "reload replaces every scene's estate from the service",
                Method = "admin_estate_reload",
                Body = "XmlRpcEstateReload",
                Members = byName,
                Seeded = [AclAlpha],
                Stored = AclEstateRow("Reloaded", 431, AclBeta),
                Others = [(new UUID(AclSecondId), AclSecondName, AclEstateRow("Second", 432, AclGamma))],
            },
            new()
            {
                Label = "reload of a region the service holds no row for installs a fresh estate",
                Method = "admin_estate_reload",
                Body = "XmlRpcEstateReload",
                Members = byName,
                Seeded = [AclAlpha],
                Others = [(new UUID(AclSecondId), AclSecondName, null)],
            },
            new()
            {
                Label = "reload with no estate service on the application",
                Method = "admin_estate_reload",
                Body = "XmlRpcEstateReload",
                Members = byName,
                HasEstateService = false,
            },
            new()
            {
                Label = "reload never reads the request, so an unknown region still reloads",
                Method = "admin_estate_reload",
                Body = "XmlRpcEstateReload",
                Members = unknownId,
                Seeded = [AclAlpha],
                Stored = AclEstateRow("Reloaded", 431, AclBeta),
            },

            // --------------------------------------------- admin_refresh_search
            new()
            {
                Label = "refresh search on a scene that holds no module",
                Method = "admin_refresh_search",
                Body = "XmlRpcRefreshSearch",
                Members = byName,
            },
            new()
            {
                Label = "refresh search on a scene that holds a module",
                Method = "admin_refresh_search",
                Body = "XmlRpcRefreshSearch",
                Members = byId,
                SearchModule = true,
            },
            new()
            {
                Label = "refresh search with no region parameter",
                Method = "admin_refresh_search",
                Body = "XmlRpcRefreshSearch",
                Members = "",
            },
            new()
            {
                Label = "refresh search with a region id the manager does not hold",
                Method = "admin_refresh_search",
                Body = "XmlRpcRefreshSearch",
                Members = unknownId,
            },

            // ------------------------------------------------- admin_refresh_map
            new()
            {
                Label = "refresh map on a scene that holds no module",
                Method = "admin_refresh_map",
                Body = "XmlRpcRefreshMap",
                Members = byName,
            },
            new()
            {
                Label = "refresh map on a scene that holds a module",
                Method = "admin_refresh_map",
                Body = "XmlRpcRefreshMap",
                Members = byId,
                MapModule = true,
            },
            new()
            {
                Label = "refresh map with no region parameter",
                Method = "admin_refresh_map",
                Body = "XmlRpcRefreshMap",
                Members = "",
            },
            new()
            {
                Label = "refresh map with a region name the manager does not hold",
                Method = "admin_refresh_map",
                Body = "XmlRpcRefreshMap",
                Members = unknownName,
            },

            // The split's separator set, appended last rather than placed with
            // the other `admin_acl_add` cases so the indices the crate entry,
            // this README and the replay's skip list cite do not move.
            new()
            {
                Label = "add a name whose halves are separated by a non-breaking space",
                Method = "admin_acl_add",
                Body = "XmlRpcAccessListAdd",
                // 2021's split reads the set `char.IsWhiteSpace` reads and
                // U+00A0 is in it, so the two halves resolve and the add
                // succeeds; a reader that took the character as an ordinary one
                // would leave a single part and answer case 11's out-of-range
                // error. Measured at the pin: the deserializer boxes the name
                // and splits on it, and `Users`' own `HtmlEncode` writes the
                // character as the reference `&#160;`, which the deserializer
                // decodes back. A body carrying U+001C never reaches the body at
                // all — the deserializer refuses it — so that face is recorded
                // in the crate entry and not as a case.
                Members = byName + Users("Hank\u00A0Handset"),
                Accounts = [("Hank", "Handset", AclAlpha)],
            },
        ];
    }

    /// <summary>
    /// One access-list case: the request it posts and the scene and services it
    /// runs against. <see cref="AclSeeds"/> builds them.
    /// </summary>
    public sealed class AclSeed
    {
        public required string Label { get; init; }

        /// <summary>The registered name, which the request's own method name carries.</summary>
        public required string Method { get; init; }

        /// <summary>The private body's name, which <see cref="InvokeTrackedBody"/> looks up.</summary>
        public required string Body { get; init; }

        /// <summary>The members beyond the password, as raw markup.</summary>
        public required string Members { get; init; }

        /// <summary>The estate access list the fixture region carries before the call.</summary>
        public UUID[] Seeded { get; init; } = [];

        /// <summary>
        /// The accounts the service answers by name and the principal each gives.
        /// A name it holds no row for is a miss, which is the answer a real
        /// service gives for a stranger.
        /// </summary>
        public (string First, string Last, UUID Principal)[] Accounts { get; init; } = [];

        /// <summary>
        /// The accounts the service answers by principal id, each with the two
        /// name halves <c>XmlRpcAccessListList</c> 2119 writes into its
        /// reply.
        /// </summary>
        public (UUID Principal, string First, string Last)[] ById { get; init; } = [];

        /// <summary>
        /// True to swap the stub for the pin's own
        /// <c>UserAccountServicesConnector</c> at an empty server URI, as the
        /// user-exists fixture's silent case does: an empty URI leaves the POST's
        /// target relative, the connector's catch takes whatever comes of it
        /// (<c>UserAccountServicesConnector.cs</c> 382-385), and
        /// <c>SendAndGetReply</c> hands the method a null account at 398. That
        /// null is what a production region meets when the account service does
        /// not answer, and it is byte-identical to a name the service holds no row
        /// for, so the case records what the bodies do with it — the skip at
        /// 2023-2027 and 2073-2076 — and not a throw. A stub that threw would
        /// record the catch at 232-239 answering a method the production
        /// connector cannot fail. Nothing here reaches the network.
        /// </summary>
        public bool SilentAccounts { get; init; }

        /// <summary>
        /// True to make the estate service throw on the store. The four list
        /// bodies assign the estate's list and only then store it, so this is the
        /// one place where a request that fails leaves a change behind: the scene
        /// holds the new list and the database never saw it.
        /// </summary>
        public bool ThrowsOnStore { get; init; }

        /// <summary>False to leave the scene without an account service at all.</summary>
        public bool HasAccountService { get; init; } = true;

        /// <summary>False to leave the region's <c>Persistent</c> false.</summary>
        public bool Persistent { get; init; } = true;

        /// <summary>True to register an <c>ISearchModule</c> on the scene.</summary>
        public bool SearchModule { get; init; }

        /// <summary>True to register an <c>IMapImageUploadModule</c> on the scene.</summary>
        public bool MapModule { get; init; }

        /// <summary>False to leave the application without an estate service.</summary>
        public bool HasEstateService { get; init; } = true;

        /// <summary>
        /// The estate row the service answers for the fixture region, or null
        /// when it holds none and answers a fresh <c>EstateSettings</c>.
        /// </summary>
        public EstateSettings Stored { get; init; }

        /// <summary>
        /// The other scenes the manager holds, each with the row the service
        /// answers for it. <c>XmlRpcEstateReload</c> 2136-2138 walks every scene
        /// in the manager and reads no region parameter, so a case that carries
        /// one shows what the walk did to all of them.
        /// </summary>
        public (UUID Id, string Name, EstateSettings Stored)[] Others { get; init; } = [];
    }

    // ---------------------------------------------------------------- create region

    /// <summary>The password every create case carries, as the checks require.</summary>
    const string CreatePassword = "s3cret-pass";

    /// <summary>
    /// The one XML-RPC method the create cases call. <c>CreateCall</c> names it
    /// in every request body and the pin logs its failures under it.
    /// </summary>
    const string CreateMethod = "admin_create_region";

    /// <summary>
    /// The region id the cases that pin one carry. Its shape is a version-4
    /// UUID with an RFC 4122 variant, so a recording that holds it and one
    /// that holds <c>&lt;uuid&gt;</c> for the generated id describe the same
    /// member.
    /// </summary>
    const string FixedRegionId = "11111111-2222-4333-8444-555555555555";

    /// <summary>The scene every collision case runs against.</summary>
    const string SeededName = "ExistingRegion";
    const string SeededId = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
    const string SeededOwner = "00000000-0000-4000-8000-0000000000a1";
    const string SeededPrincipal = "00000000-0000-4000-8000-0000000000f1";
    const string NamedPrincipal = "00000000-0000-4000-8000-0000000000f2";
    const string SeededScope = "00000000-0000-4000-8000-0000000000c0";
    const uint SeededLocX = 100;
    const uint SeededLocY = 200;
    const string SeededEndpoint = "10.0.0.1:9000";

    /// <summary>The log factory the create cases install, as the reset cases do.</summary>
    static readonly CapturingLoggerFactory s_createLogs = new();

    /// <summary>
    /// <c>create-region.json</c>: <c>XmlRpcCreateRegionMethod</c>
    /// (<c>RemoteAdminPlugin.cs</c> 696-939) run through the plugin's own
    /// <c>InvokeXmlRpcMethod</c> against a stub <c>IOpenSimBase</c>, for P5.75
    /// (Q689). The stub answers the four members the method reads —
    /// <c>ConfigSource</c>, <c>SceneManager</c>, <c>EstateDataService</c> and
    /// <c>CreateRegion</c> — and throws on every other member, so an unnoticed
    /// dependency cannot pass silently. The <c>SceneManager</c> is the pin's
    /// own class holding the case's seeded scenes, and <c>CreateRegion</c>
    /// builds a pin <c>Scene</c> from the <c>RegionInfo</c> the method hands
    /// it, adds it to the manager as <c>OpenSimBase.CreateRegion</c> does at
    /// 540, and records it. The estate and account services are recording
    /// stubs over seeded state; the method's own logic — the check order, the
    /// messages, the template, the estate flow, the flags — is the pin's and
    /// not the fixture's.
    ///
    /// What the stub stands in for is the region server's host half: the real
    /// <c>OpenSimBase.CreateRegion</c> loads modules, prims and land from
    /// storage and registers with the grid, and its console loop at 486 asks
    /// for an estate owner the request did not provide. None of that is the
    /// method's contract and none of it runs here; the cases seed the scene
    /// state the method then reads (the parcels the voice loop walks, the
    /// estate the links resolve). <c>Scene.Start</c> is overridden on the
    /// fixture scene to record the call without starting the heartbeat thread,
    /// because the method's contract ends at the call and a live thread would
    /// outlive the case.
    ///
    /// Two values are not reproducible between runs and are normalized: the
    /// random region id the <c>UUID.Random()</c> branch generates, which every
    /// recording replaces with <c>&lt;uuid&gt;</c> and answers with its shape,
    /// and the per-case regions directory, which every recording replaces with
    /// <c>&lt;regions&gt;</c>. Stack frames carry the build's own paths; the
    /// scratch clone and the NuGet cache are rewritten to <c>&lt;scratch&gt;</c>
    /// and <c>&lt;nuget&gt;</c>, and a frame's file and line stay, because they
    /// name the throw site at the pin.
    /// </summary>
    static JsonNode CreateRegionCases(string revision)
    {
        // The create cases format floats through the pin's own converters in
        // the current culture, so the recording runs under en-US and says so
        // in its own `culture` node. The ambient culture goes back before the
        // method returns: an ordinal outputs order runs create-region.json
        // before messages.json (Q691), and the messages recording captures
        // `CurrentCulture` as the culture the version text formatted under —
        // the ambient one, not this section's.
        var ambientCulture = CultureInfo.CurrentCulture;
        var ambientUICulture = CultureInfo.CurrentUICulture;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            LoggerProvider.LoggerFactory = s_createLogs;

            var root = new JsonObject
            {
                ["revision"] = revision,
                ["culture"] = "en-US",
            };
            var cases = new JsonArray();
            foreach (var spec in CreateCaseList())
                cases.Add(RunCreateCase(spec));
            root["cases"] = cases;
            return root;
        }
        finally
        {
            CultureInfo.CurrentCulture = ambientCulture;
            CultureInfo.CurrentUICulture = ambientUICulture;
        }
    }

    // --------------------------------------------------------- xml heightmap

    /// <summary>The password every xml-heightmap case carries, the one <see cref="MsgCall"/> embeds.</summary>
    const string HeightmapPassword = "s3cret-pass";

    /// <summary>The log lines the xml-heightmap cases capture, installed before the first host builds.</summary>
    static readonly CapturingLoggerFactory s_heightmapLogs = new();

    /// <summary>
    /// The x coordinate the next scene is set up at. Every scene registers with
    /// the grid service its <c>SceneHelpers</c> carries and two regions at one
    /// loc overlap, so each scene gets its own x, as
    /// <c>tools/terrain-formats-oracle</c> gives each of its scenes one; the
    /// counter resets at the start of the section, and the region handle a
    /// saved document carries comes from it. <c>SetupScene</c> takes the pair
    /// as <c>uint</c>, so the counter is one too.
    /// </summary>
    static uint s_heightmapSceneX = 1000;

    /// <summary>The kitted host's region name; the request's region member names it.</summary>
    const string KittedRegion = "Q734 Terrain";

    /// <summary>The bare host's region name: a scene no module was installed on.</summary>
    const string BareRegion = "Q734 Bare";

    /// <summary>The served host's region name, from which the two served documents are written.</summary>
    const string ServedRegion = "Q734 Server";

    /// <summary>The owner every seeded group belongs to.</summary>
    const string SeedOwner = "00000000-0000-0000-0000-0000000000aa";

    /// <summary>
    /// The CreationDate every seeded part carries. The constructor
    /// <c>SceneHelpers</c> builds its parts with stamps it from the wall clock
    /// (SceneObjectPart.cs 485) and both serializers write it
    /// (SceneObjectSerializer.cs 1712), so without the pin every saved
    /// document carries the minute the fixture ran and no two runs agree.
    /// 1735689600 is 2025-01-01T00:00:00Z.
    /// </summary>
    const int SeedCreationDate = 1735689600;

    /// <summary>
    /// The group and part uuids the seeds carry, exactly: the tails
    /// <c>SceneHelpers.CreateSceneObject</c> builds them from (718-735). A
    /// recorded group whose root is one of these is a seed or a v2 load of a
    /// served or a Ferroan-written document; any other root is a regenerated
    /// id, and the recording tokenizes it the way the create recording
    /// tokenizes a generated region id.
    /// </summary>
    static readonly string[] SeededGroupIds =
    [
        "00000000-0000-0000-0000-000000000010",
        "00000000-0000-0000-0000-000000000011",
        "00000000-0000-0000-0000-000000000020",
        "00000000-0000-0000-0000-000000000021",
        "00000000-0000-0000-0000-000000000030",
    ];

    /// <summary>The region id the two "unknown region" cases name: a valid form, no scene behind it.</summary>
    const string AbsentRegionId = "00000691-0000-4000-8000-0000000000ee";

    /// <summary>One case's world: the scene, the plugin the call runs against, and the terrain module the kitted host installed.</summary>
    sealed class HeightmapHost
    {
        public Scene Scene;
        public object Plugin;
        public TerrainModule Terrain;
    }

    /// <summary>
    /// One case: its label, the registered method it posts and the plugin body
    /// that body reaches, the host kind it runs on, the input files written
    /// under the case's directory before the call, the channel prefilled onto
    /// the scene, the save the call is measured against, and the request
    /// members built from the case's directory and its scene.
    /// </summary>
    sealed class HeightmapCase
    {
        public string Label = "";
        public string Method = "";
        public string Body = "";
        public string Host = "kitted";
        public string[] Inputs = [];
        public string Prefill = "";
        public string PreStep = "";
        public Func<string, Scene, string> Members = (_, _) => "";
    }

    /// <summary>
    /// <c>xml-heightmap.json</c>: the four P5.77a bodies —
    /// <c>XmlRpcLoadHeightmapMethod</c> (<c>RemoteAdminPlugin.cs</c> 483-519),
    /// <c>XmlRpcSaveHeightmapMethod</c> (521-556), <c>XmlRpcLoadXMLMethod</c>
    /// (1829-1881) and <c>XmlRpcSaveXMLMethod</c> (1883-1932) — run through the
    /// plugin's own <c>InvokeXmlRpcMethod</c> (215-242) against real pinned
    /// scenes, so the heightmap load and save the terrain module answers
    /// (TerrainModule.cs 355-428 and 434-478, through its loaders and
    /// <c>WebUtil.OpenHttpStream</c> 402-423 for a URL) and the two document
    /// loads and saves the serialiser reaches (SceneXmlLoader.cs 44-240) all
    /// come from the pin. Each case builds a fresh world, posts one request
    /// struct and records the reply's bytes and members, the log lines the pin
    /// wrote, the channel or the groups the scene holds afterwards, and every
    /// file the call wrote under the case's directory.
    ///
    /// <para>
    /// The URL cases fetch from a loopback file server this section runs, so
    /// the fetch and its failure texts — the 404, the empty body, the query
    /// string kept in the file type — are the pin's own <c>WebUtil</c>'s and
    /// not a reading of it, and every target it saw is recorded at the root.
    /// The bounds Ferroan's fetch copies are the pin's: the 250 MiB response
    /// buffer and the 100 s timeout <c>WebUtil</c> sets on its client.
    /// </para>
    ///
    /// <para>
    /// The run is under the fixed en-US culture the file carries and restores
    /// in a finally, and every seeded part's CreationDate is pinned, so a
    /// saved document is the same bytes on every run. A group's root uuid is a
    /// seeded tail exactly when it is one of the seeded set and
    /// <c>&lt;uuid&gt;</c> with its version nibble only otherwise, because a
    /// v1 load regenerates every id (<c>ResetIDs</c>) and a v2 load keeps the
    /// ids its document carries; the variant nibble of a regenerated uuid is
    /// random over 8, 9, a and b, so recording it would make two runs of the
    /// same pin disagree.
    /// </para>
    /// </summary>
    static JsonNode XmlHeightmapCases(string revision)
    {
        var ambientCulture = CultureInfo.CurrentCulture;
        var ambientUICulture = CultureInfo.CurrentUICulture;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            LoggerProvider.LoggerFactory = s_heightmapLogs;

            // ServerUtils.LoadPlugin resolves the bare assembly names against
            // the process directory — the same call
            // tools/terrain-formats-oracle carries before it builds a
            // SceneHelpers — and the fixtures path Main was given is absolute,
            // so this is safe before the first host builds.
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            s_heightmapSceneX = 1000;

            var root = new JsonObject
            {
                ["revision"] = revision,
                ["culture"] = "en-US",
            };
            var runDir = Path.Combine(Path.GetTempPath(), "ferroan-q734-" + Path.GetRandomFileName());
            Directory.CreateDirectory(runDir);

            // The served documents, from the pin's own writers over one seeded
            // scene: v1 the way SavePrimsToXml writes it, and v2 the group text
            // SaveGroupToXml2 answers per group — the same serializer call
            // SavePrimListToXml2 makes at 210 — inside the shell
            // SavePrimsToXml2 writes around them; case 22 measures the pin's
            // own save writing that complete document.
            var served = BuildHost("served");
            SeedGroups(served.Scene, "Q734C", 0x30);
            byte[] servedV1 = SaveV1Document(served.Scene, runDir);
            byte[] servedV2 = SaveV2Document(served.Scene);

            var inputs = new (string Name, byte[] Bytes)[]
            {
                ("pattern.r32", PatternBody(256)),
                ("big.r32", PatternBody(512)),
                ("pattern.xyz", PatternBody(256)),
                ("scene-v1.xml", servedV1),
                ("scene-v2.xml", servedV2),
                ("v2-as-v1.xml", servedV2),
                ("v1-as-v2.xml", servedV1),
                ("broken.xml", Encoding.UTF8.GetBytes("<scene>\n<SceneObjectGroup>\n")),
                ("zero.xml", []),
            };
            var inputNodes = new JsonObject();
            foreach (var (name, bytes) in inputs)
            {
                var node = new JsonObject
                {
                    ["bytes"] = bytes.Length,
                    ["sha256"] = Convert.ToHexStringLower(SHA256.HashData(bytes)),
                };
                if (name.EndsWith(".xml", StringComparison.Ordinal))
                    node["text"] = Encoding.UTF8.GetString(bytes);
                inputNodes[name] = node;
            }
            root["inputs"] = inputNodes;

            using var server = new Q734FileServer(FreePort(), new Dictionary<string, byte[]>
            {
                ["/body.r32"] = PatternBody(256),
                ["/big.r32"] = PatternBody(512),
                ["/empty.r32"] = [],
                ["/scene-v1.xml"] = servedV1,
                ["/scene-v2.xml"] = servedV2,
            });
            server.Start();

            var caseNodes = new JsonArray();
            var index = 0;
            foreach (var spec in HeightmapCaseList(server.BaseUrl))
            {
                index++;
                caseNodes.Add(RunHeightmapCase(runDir, index, inputs, spec));
            }
            root["cases"] = caseNodes;

            var targets = new JsonArray();
            foreach (string target in server.Targets)
                targets.Add(target);
            root["http_targets"] = targets;
            return root;
        }
        finally
        {
            CultureInfo.CurrentCulture = ambientCulture;
            CultureInfo.CurrentUICulture = ambientUICulture;
        }
    }

    /// <summary>One case: the registered name, the body it reaches, and its host, inputs and members.</summary>
    static HeightmapCase Case(string method, string label, string host, Func<string, Scene, string> members,
        string[] inputs = null, string prefill = "", string preStep = "") => new()
    {
        Method = method,
        Body = method switch
        {
            "admin_load_heightmap" => "XmlRpcLoadHeightmapMethod",
            "admin_save_heightmap" => "XmlRpcSaveHeightmapMethod",
            "admin_load_xml" => "XmlRpcLoadXMLMethod",
            "admin_save_xml" => "XmlRpcSaveXMLMethod",
            _ => throw new InvalidOperationException($"{method} is not one of the four P5.77a bodies"),
        },
        Label = label,
        Host = host,
        Members = members,
        Inputs = inputs ?? [],
        Prefill = prefill,
        PreStep = preStep,
    };

    /// <summary>
    /// The 48 cases, in the order they run: the 16 heightmap loads (a file
    /// against every face the load body and the terrain module answer, a URL
    /// against the pin's own fetch, the bare scene, and the checks), the five
    /// heightmap saves, the six document saves and the 21 document loads (the
    /// pin's own saved documents, the served documents over http and file, the
    /// cross-format pairs, the malformed and the empty documents, the bare
    /// scene, and the checks). The cases that stop at a check carry no inputs:
    /// the file is never read.
    /// </summary>
    static IEnumerable<HeightmapCase> HeightmapCaseList(string baseUrl)
    {
        // The heightmap load: a file path replaces the channel and a URL loads
        // through the same module — LoadHeightmap (2665-2698) decides which by
        // the shape of the caller's string — but the pin's URL stream cannot be
        // sized: WebUtil's HttpResponseStream.Length throws NotSupportedException
        // (WebUtil.cs 457), RAW32.LoadStream reads s.Length before any cell
        // (RAW32.cs 122-152), and the loader dispatch catches only
        // NotImplementedException (TerrainModule.cs 461-465). So the two RAW32
        // URL cases answer that fault rather than a merge, whatever the body's
        // length, and the query-string case answers the no-loader text of the
        // same dispatch.
        yield return Case("admin_load_heightmap", "a matching file replaces the channel", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "pattern.r32")) + Str("region_name", KittedRegion),
            ["pattern.r32"]);
        yield return Case("admin_load_heightmap", "a wrong-size file is refused by the size gate", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "big.r32")) + Str("region_name", KittedRegion),
            ["big.r32"]);
        yield return Case("admin_load_heightmap", "a missing file is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "no-such.r32")) + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "an extension no loader holds is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "pattern.xyz")) + Str("region_name", KittedRegion),
            ["pattern.xyz"]);
        yield return Case("admin_load_heightmap", "a url raw32 load answers the stream's own fault", "kitted",
            (_, _) => Str("filename", baseUrl + "/body.r32") + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "a url that answers 404 is refused", "kitted",
            (_, _) => Str("filename", baseUrl + "/missing.r32") + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "a url that answers an empty body is refused", "kitted",
            (_, _) => Str("filename", baseUrl + "/empty.r32") + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "a url query string is part of the file type", "kitted",
            (_, _) => Str("filename", baseUrl + "/body.r32?x=1") + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "a url bigger than the region answers the same fault", "kitted",
            (_, _) => Str("filename", baseUrl + "/big.r32") + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "a scene without a terrain module refuses the load", "bare",
            (dir, _) => Str("filename", Path.Combine(dir, "pattern.r32")) + Str("region_name", BareRegion),
            ["pattern.r32"]);
        yield return Case("admin_load_heightmap", "a missing filename is refused", "kitted",
            (_, _) => Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "an empty filename is refused", "kitted",
            (_, _) => Str("filename", "") + Str("region_name", KittedRegion));
        yield return Case("admin_load_heightmap", "no region member is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "pattern.r32")));
        yield return Case("admin_load_heightmap", "an unknown region id is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "pattern.r32")) + Str("region_id", AbsentRegionId));
        yield return Case("admin_load_heightmap", "an unknown region name is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "pattern.r32")) + Str("region_name", "No Such Region"));
        yield return Case("admin_load_heightmap", "the region id arm resolves the same scene", "kitted",
            (dir, scene) => Str("filename", Path.Combine(dir, "pattern.r32"))
                + Str("region_id", scene.RegionInfo.RegionID.ToString()),
            ["pattern.r32"]);

        // The heightmap save: the channel as it stands goes out under the
        // caller's file name, and the extension no saver holds and the
        // directory that does not exist both answer success with the pin's own
        // error lines — TerrainModule.SaveToFile (406-428) swallows the
        // IOException and falls through to the extension list.
        yield return Case("admin_save_heightmap", "a prefilled channel saves as raw32", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out.r32")) + Str("region_name", KittedRegion),
            prefill: "pattern");
        yield return Case("admin_save_heightmap", "an extension no saver holds answers success and logs the list", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out.xyz")) + Str("region_name", KittedRegion));
        yield return Case("admin_save_heightmap", "a directory that does not exist is logged and answered success", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "no-dir", "out.r32")) + Str("region_name", KittedRegion));
        yield return Case("admin_save_heightmap", "a scene without a terrain module refuses the save", "bare",
            (dir, _) => Str("filename", Path.Combine(dir, "out.r32")) + Str("region_name", BareRegion));
        yield return Case("admin_save_heightmap", "a missing filename is refused", "kitted",
            (_, _) => Str("region_name", KittedRegion));

        // The document save: version 1 is the default and writes the full
        // document; version 2 writes the full document too — the
        // XmlTextWriter over the stream (190) is never disposed, but it writes
        // through, so the groups reach the file and run together inside the
        // shell; an unknown version, an integer version and a nil version each
        // answer their own fault.
        yield return Case("admin_save_xml", "version one is the default and writes the full document", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out-v1.xml")) + Str("region_name", KittedRegion));
        yield return Case("admin_save_xml", "version two writes the full document with its groups run together", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out-v2.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion));
        yield return Case("admin_save_xml", "an unknown version is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out.xml"))
                + Str("xml_version", "3") + Str("region_name", KittedRegion));
        yield return Case("admin_save_xml", "an integer version is a cast fault", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out.xml"))
                + Raw("xml_version", "<i4>2</i4>") + Str("region_name", KittedRegion));
        yield return Case("admin_save_xml", "a nil version is the unknown format", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out.xml"))
                + Raw("xml_version", "<nil/>") + Str("region_name", KittedRegion));
        yield return Case("admin_save_xml", "a missing filename is refused", "kitted",
            (_, _) => Str("xml_version", "1") + Str("region_name", KittedRegion));

        // The document load: the pin's own saved documents reload — v1
        // regenerating every id, v2 keeping the ones the document carries, so
        // v2's reload meets the ids the scene already holds and refuses both
        // groups as duplicates while still answering loaded; a missing file
        // answers its own text per version; the served documents load over
        // http, v1 through the gate at SceneXmlLoader.cs 47 that an "https:"
        // name does not match and v2 through XmlTextReader's own uri handling;
        // a file:// url loads under v2; the cross-format pairs answer their
        // readers' own shapes — v1 demands the RootPart wrapper a v2 document
        // lacks and the load dies on the null its reader answers, v2 gathers
        // SceneObjectPart nodes at any depth (SceneObjectSerializer.cs 287) and
        // loads a v1 document whole; the malformed and the empty documents each
        // answer what the pin's own parsers answer.
        yield return Case("admin_load_xml", "version one reloads the saved document with fresh ids", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out-v1.xml"))
                + Str("xml_version", "1") + Str("region_name", KittedRegion),
            preStep: "save-v1");
        yield return Case("admin_load_xml", "version two reloads its own document and the scene refuses the duplicates", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "out-v2.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion),
            preStep: "save-v2");
        yield return Case("admin_load_xml", "a missing file is refused for version one", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "no-such-v1.xml"))
                + Str("xml_version", "1") + Str("region_name", KittedRegion));
        yield return Case("admin_load_xml", "a missing file is refused for version two", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "no-such-v2.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion));
        yield return Case("admin_load_xml", "version one fetches an http url", "kitted",
            (_, _) => Str("filename", baseUrl + "/scene-v1.xml")
                + Str("xml_version", "1") + Str("region_name", KittedRegion));
        yield return Case("admin_load_xml", "version one refuses an https url", "kitted",
            (_, _) => Str("filename", baseUrl.Replace("http://", "https://") + "/scene-v1.xml")
                + Str("xml_version", "1") + Str("region_name", KittedRegion));
        yield return Case("admin_load_xml", "version two fetches an http url", "kitted",
            (_, _) => Str("filename", baseUrl + "/scene-v2.xml")
                + Str("xml_version", "2") + Str("region_name", KittedRegion));
        yield return Case("admin_load_xml", "version two loads a file url scheme", "kitted",
            (dir, _) => Str("filename", "file://" + Path.Combine(dir, "scene-v2.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion),
            ["scene-v2.xml"]);
        yield return Case("admin_load_xml", "version one of a version two document is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "v2-as-v1.xml"))
                + Str("xml_version", "1") + Str("region_name", KittedRegion),
            ["v2-as-v1.xml"]);
        yield return Case("admin_load_xml", "version two of a version one document is loaded and placed", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "v1-as-v2.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion),
            ["v1-as-v2.xml"]);
        yield return Case("admin_load_xml", "a malformed document is refused for version one", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "broken.xml"))
                + Str("xml_version", "1") + Str("region_name", KittedRegion),
            ["broken.xml"]);
        yield return Case("admin_load_xml", "a malformed document is refused for version two", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "broken.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion),
            ["broken.xml"]);
        yield return Case("admin_load_xml", "a zero-byte document is refused for version one", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "zero.xml"))
                + Str("xml_version", "1") + Str("region_name", KittedRegion),
            ["zero.xml"]);
        yield return Case("admin_load_xml", "a zero-byte document is refused for version two", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "zero.xml"))
                + Str("xml_version", "2") + Str("region_name", KittedRegion),
            ["zero.xml"]);
        yield return Case("admin_load_xml", "a scene without a serialiser loads nothing and answers true", "bare",
            (dir, _) => Str("filename", Path.Combine(dir, "scene-v1.xml"))
                + Str("xml_version", "1") + Str("region_name", BareRegion),
            ["scene-v1.xml"]);
        yield return Case("admin_save_xml", "a scene without a serialiser saves nothing and answers true", "bare",
            (dir, _) => Str("filename", Path.Combine(dir, "out-v1.xml"))
                + Str("xml_version", "1") + Str("region_name", BareRegion));
        yield return Case("admin_load_xml", "a missing filename is refused", "kitted",
            (_, _) => Str("region_name", KittedRegion));
        yield return Case("admin_load_xml", "no region member is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "scene-v1.xml")));
        yield return Case("admin_load_xml", "an unknown region id is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "scene-v1.xml")) + Str("region_id", AbsentRegionId));
        yield return Case("admin_load_xml", "an unknown region name is refused", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "scene-v1.xml")) + Str("region_name", "No Such Region"));
        yield return Case("admin_load_xml", "a non-uuid region id is a cast fault", "kitted",
            (dir, _) => Str("filename", Path.Combine(dir, "scene-v1.xml")) + Str("region_id", "not-a-uuid"));
    }

    /// <summary>
    /// One case: the world, the inputs, the prefill and the pre-step, one
    /// request through the plugin's own dispatch, and the reply, the logs, the
    /// channel or the groups, and the files the call wrote.
    /// </summary>
    static JsonObject RunHeightmapCase(
        string runDir, int index,
        (string Name, byte[] Bytes)[] inputs, HeightmapCase spec)
    {
        var dir = Path.Combine(runDir, index.ToString("00") + "-" + Slug(spec.Label));
        Directory.CreateDirectory(dir);
        var host = BuildHost(spec.Host);
        var scene = host.Scene;

        var inputMap = inputs.ToDictionary(input => input.Name, input => input.Bytes);
        foreach (string name in spec.Inputs)
            File.WriteAllBytes(Path.Combine(dir, name), inputMap[name]);
        if (spec.Prefill == "pattern")
        {
            ITerrainChannel channel = scene.Heightmap;
            for (var x = 0; x < channel.Width; x++)
                for (var y = 0; y < channel.Height; y++)
                    channel[x, y] = (y * channel.Width + x) / 65536f;
        }

        string preStepName = spec.PreStep switch
        {
            "save-v1" => "out-v1.xml",
            "save-v2" => "out-v2.xml",
            _ => null,
        };
        JsonNode preSaved = null;
        if (preStepName is not null)
        {
            string path = Path.Combine(dir, preStepName);
            if (spec.PreStep == "save-v1")
                SceneXmlLoader.SavePrimsToXml(scene, path);
            else
                SceneXmlLoader.SavePrimsToXml2(scene, path);
            byte[] preBytes = File.ReadAllBytes(path);
            preSaved = new JsonObject
            {
                ["name"] = preStepName,
                ["bytes"] = preBytes.Length,
                ["sha256"] = Convert.ToHexStringLower(SHA256.HashData(preBytes)),
                ["text"] = Encoding.UTF8.GetString(preBytes),
            };
        }

        byte[] body = MsgCall(spec.Method, spec.Members(dir, scene));
        var request = Parse(body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);
        s_heightmapLogs.Lines.Clear();
        var reply = InvokeBody(host.Plugin, request, caller, spec.Body);
        // The catch at 232-239 writes `e.Message` into the reply's `error`
        // member beside the log line's trace, so the reply is what proves
        // the cut in NormalizedLogNode took the message and not part of the
        // trace or none of it.
        var replyError = (reply.Value as Hashtable)?["error"] as string;
        var bytes = Serialize(reply);
        string sceneId = scene.RegionInfo.RegionID.ToString();
        string normText = NormalizeCaseText(Encoding.UTF8.GetString(bytes), dir, sceneId);

        var node = new JsonObject
        {
            ["label"] = spec.Label,
            ["method"] = spec.Method,
            ["host"] = spec.Host,
            ["request"] = NormalizeCaseText(Encoding.UTF8.GetString(body), dir, sceneId),
            ["reply_hex"] = Convert.ToHexStringLower(Encoding.UTF8.GetBytes(normText)),
            ["reply"] = normText,
            ["reply_members"] = NormalizeCaseNode(Members(reply), dir, sceneId),
            ["logs"] = NormalizedLogNode(s_heightmapLogs, dir, sceneId, spec.Method, replyError),
        };
        if (spec.Method.Contains("heightmap", StringComparison.Ordinal))
            node["channel"] = ChannelNode(scene);
        if (spec.Method.EndsWith("_xml", StringComparison.Ordinal))
            node["groups"] = GroupNodes(scene);
        if (spec.Method == "admin_save_heightmap" || spec.Method == "admin_save_xml")
            node["files"] = SavedFiles(spec, dir, preStepName);
        if (preSaved is not null)
            node["pre_saved"] = preSaved;
        return node;
    }

    /// <summary>
    /// One case's world. The kitted host is the tools/terrain-formats-oracle
    /// construction: a SceneHelpers scene carrying the pinned TerrainModule and
    /// SerialiserModule through SetupSceneModules, so the plugin's bodies reach
    /// the same module interfaces the region host registers, and the scene's
    /// channel is the pinhead island `Scene.LoadWorldMap` builds from the
    /// `[Terrain]` default before any module is installed — deterministic, a
    /// pure formula (TerrainChannel.cs 553-570) — which `AddRegion` adopts.
    /// The bare host is the same scene with no module at all — the face the
    /// pin's "terrain module not available" and its serialiser-less no-ops
    /// answer on. The served host carries only the scene the two served
    /// documents are written from.
    ///
    /// <para>
    /// Every host builds its own <c>SceneHelpers</c>: the grid registry the
    /// setup registers the region with belongs to the helper, and a second
    /// scene of one name under one helper is the "Duplicate region name"
    /// <c>RegisterRegionWithGrid</c> throws — the messages section's two
    /// "Ferroan Neighbour" scenes coexist only because each carries its own
    /// helper. The x the scene takes comes from the counter above for the same
    /// reason the messages section varies it: the region handle a saved
    /// document carries.
    /// </para>
    /// </summary>
    static HeightmapHost BuildHost(string kind)
    {
        var helpers = new SceneHelpers();
        var name = kind switch
        {
            "kitted" => KittedRegion,
            "bare" => BareRegion,
            _ => ServedRegion,
        };
        var scene = helpers.SetupScene(name, UUID.Random(), s_heightmapSceneX++, 1000);
        var host = new HeightmapHost { Scene = scene };
        if (kind == "served")
            return host;
        // The two groups every case host carries, at the tails
        // SeededGroupIds lists: the XML cases round-trip content rather than an
        // empty skeleton, and the heightmap cases carry groups they never look
        // at. The served host takes its own group at the call site instead.
        SeedGroups(scene, "Q734A", 0x10);
        SeedGroups(scene, "Q734B", 0x20);
        var manager = new SceneManager();
        manager.Add(scene);
        var plugin = Plugin(HeightmapPassword, []);
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, new FixtureApplication(manager));
        host.Plugin = plugin;
        if (kind == "kitted")
        {
            host.Terrain = new TerrainModule();
            SceneHelpers.SetupSceneModules(scene, host.Terrain, new SerialiserModule());
        }
        return host;
    }

    /// <summary>
    /// One seeded group of two parts, and the two pins every part needs for
    /// the saved documents to agree between runs: the CreationDate the
    /// constructor stamps from the wall clock (SceneObjectPart.cs 485), and
    /// the local ids — the scene's allocator is seeded from Random.Shared at
    /// construction (Scene.cs 870), so AttachToScene (2385-2404) hands the
    /// parts different ids every run, and both serializers write LocalId and
    /// the children's ParentID off them. Each part takes the scene's uuid
    /// tail plus its link number, which the pin counts from 1, and each child
    /// takes the root's id as its parent while the root's own parent stands
    /// at 0, as an unattached root's does.
    /// </summary>
    static void SeedGroups(Scene scene, string prefix, int uuidTail)
    {
        var group = SceneHelpers.AddSceneObject(scene, 2, new UUID(SeedOwner), prefix, uuidTail);
        SceneObjectPart root = group.RootPart;
        foreach (SceneObjectPart part in group.Parts)
        {
            part.CreationDate = SeedCreationDate;
            part.LocalId = (uint)(uuidTail + part.LinkNum);
        }
        foreach (SceneObjectPart part in group.Parts)
            if (!ReferenceEquals(part, root))
                part.ParentID = root.LocalId;
    }

    /// <summary>The pin's own v1 writer over the scene, as its bytes.</summary>
    static byte[] SaveV1Document(Scene scene, string runDir)
    {
        string path = Path.Combine(runDir, "scene-v1.xml");
        SceneXmlLoader.SavePrimsToXml(scene, path);
        return File.ReadAllBytes(path);
    }

    /// <summary>
    /// The full-fidelity v2 text: SaveGroupToXml2 flushes its writer and
    /// answers the group's XML (SceneXmlLoader.cs 108-125) — the same
    /// serializer call SavePrimListToXml2 makes per group (210) — concatenated
    /// inside the document shell SavePrimsToXml2 writes around them. Case 22
    /// measures the pin's own save writing this complete document: its
    /// XmlTextWriter (190) is never disposed, but it writes through to the
    /// stream.
    /// </summary>
    static byte[] SaveV2Document(Scene scene)
    {
        var text = new StringBuilder();
        text.Append("<scene>\n");
        foreach (SceneObjectGroup group in scene.GetSceneObjectGroups())
            text.Append(SceneXmlLoader.SaveGroupToXml2(group, new Dictionary<string, object>()));
        text.Append("</scene>\n");
        return Encoding.UTF8.GetBytes(text.ToString());
    }

    /// <summary>
    /// A RAW32 body of `side * side` cells whose cell at file order i is
    /// `i / 65536f` — every value exact in binary, so the bytes the pin writes,
    /// the bytes the prefill fills and the bytes the Rust side rebuilds from
    /// the same rule are one array under three names, and the recorded digest
    /// ties them together without the fixture carrying a megabyte of base64.
    /// </summary>
    static byte[] PatternBody(int side)
    {
        int cells = side * side;
        var bytes = new byte[cells * 4];
        for (var i = 0; i < cells; i++)
            BitConverter.GetBytes(i / 65536f).CopyTo(bytes, i * 4);
        return bytes;
    }

    /// <summary>
    /// The twelve probe cells every recorded channel answers, across the
    /// island and the pattern alike and at the corners, so a load that wrote
    /// one cell too few or a merge that clipped at the wrong edge moves a
    /// recorded cell.
    /// </summary>
    static readonly (int X, int Y)[] ProbeCells =
    [
        (0, 0), (255, 0), (0, 255), (255, 255), (128, 64), (1, 1),
        (64, 128), (127, 127), (200, 55), (55, 200), (3, 250), (250, 3),
    ];

    /// <summary>
    /// The scene's channel after the call, or null when the scene has none:
    /// its dimensions, the digest of every cell in y-major order as its float
    /// bits — the order ferroan_scene::Heightmap keeps — and the probe cells'
    /// bits, which are machine- and culture-independent where a float's text
    /// is not.
    /// </summary>
    static JsonNode ChannelNode(Scene scene)
    {
        ITerrainChannel channel = scene.Heightmap;
        if (channel is null)
            return null;
        using var buffer = new MemoryStream();
        for (var y = 0; y < channel.Height; y++)
            for (var x = 0; x < channel.Width; x++)
                buffer.Write(BitConverter.GetBytes(channel[x, y]));
        var node = new JsonObject
        {
            ["width"] = channel.Width,
            ["height"] = channel.Height,
            ["digest"] = Convert.ToHexStringLower(SHA256.HashData(buffer.ToArray())),
        };
        var cells = new JsonArray();
        foreach ((int x, int y) in ProbeCells)
        {
            if (x >= channel.Width || y >= channel.Height)
                continue;
            cells.Add(new JsonObject
            {
                ["x"] = x,
                ["y"] = y,
                ["bits"] = BitConverter.SingleToUInt32Bits(channel[x, y]),
            });
        }
        node["cells"] = cells;
        return node;
    }

    /// <summary>
    /// The 16 m patches the scene's channel carries as tainted, read the way
    /// the pin's own terrain check reads them: every bit of
    /// <c>Heightmap.GetTerrainData().GetTaints()</c>
    /// (TerrainData.cs 213-215, whose array is
    /// <c>m_taintSizeX * m_taintSizeY</c> long at 478), plus the
    /// <c>TaitedCount()</c> the check's <c>IsTainted()</c> and the tick's flag
    /// are guarded by (TerrainTaintsArray.cs 74-77). Every file loader writes
    /// its samples through <c>TerrainChannel</c>'s indexer
    /// (TerrainChannel.cs 143-155), which drops a non-finite value and
    /// otherwise reaches <c>TerrainData</c>'s indexer (105-109) — that taints
    /// the patch only when the stored cell differs, over a
    /// <c>ClearLand(0f)</c> base (238-242) written straight to the heightfield
    /// with the bits left clear, so "differs" is exactly "is not zero". The
    /// patch index is <c>x / 16 + (y / 16) * m_taintSizeX</c> (TerrainData.cs
    /// 108-109). What the bits are for: the next check sends each tainted patch
    /// to the connected viewers and raises the save flag (TerrainModule.cs
    /// 907-942), and the next tick stores the live terrain row (949-971).
    /// Null when the scene has no channel.
    ///
    /// A direction-A reading only, and not part of <c>ChannelNode</c>: the
    /// recording's channel node is read off the live frame map, whose taints
    /// the frame's terrain check has spent by the time a replay reads them.
    /// This one is read the moment the call returns, with no frame loop behind
    /// it, so it is what the loaders left. <c>count</c> and the length of
    /// <c>patches</c> are both recorded because they are read separately on
    /// the pin's side, and a drift between them is its own finding.
    /// </summary>
    static JsonNode TaintedPatches(Scene scene)
    {
        ITerrainChannel channel = scene.Heightmap;
        if (channel is null)
            return null;
        TerrainTaintsArray taints = channel.GetTerrainData().GetTaints();
        var patches = new JsonArray();
        for (var bit = 0; bit < taints.Length; bit++)
        {
            if (taints.Get(bit))
                patches.Add(bit);
        }
        return new JsonObject
        {
            ["length"] = taints.Length,
            ["count"] = taints.TaitedCount(),
            ["patches"] = patches,
        };
    }

    /// <summary>The scene's groups in recording order: name, then root uuid, both ordinal.</summary>
    static IEnumerable<SceneObjectGroup> SortedGroups(Scene scene) => scene
        .GetSceneObjectGroups()
        .OrderBy(group => group.Name, StringComparer.Ordinal)
        .ThenBy(group => group.RootPart.UUID.ToString(), StringComparer.Ordinal);

    /// <summary>
    /// The scene's groups after the call: name, part count, and the root —
    /// the seeded tails exactly, a regenerated one as <c>&lt;uuid&gt;</c> with
    /// its version nibble only. The variant nibble stays out: both
    /// <c>UUID.Random</c> (the package the pin's UUID comes from) and the Rust
    /// side's <c>Uuid::new_v4</c> answer a version-4 uuid, whose version nibble
    /// is the constant 4 but whose variant nibble is random over 8, 9, a and b,
    /// so recording it would make the fixture differ between two runs of the
    /// same pin.
    /// </summary>
    static JsonNode GroupNodes(Scene scene)
    {
        var node = new JsonArray();
        foreach (var group in SortedGroups(scene))
        {
            string root = group.RootPart.UUID.ToString();
            var entry = new JsonObject { ["name"] = group.Name, ["parts"] = group.Parts.Length };
            if (SeededGroupIds.Contains(root))
                entry["root"] = root;
            else
            {
                entry["root"] = "<uuid>";
                entry["version"] = root[14].ToString();
            }
            node.Add(entry);
        }
        return node;
    }

    /// <summary>
    /// The scene's groups with every root exact, for the two direction-A
    /// readings, where the groups come from a file the Rust side wrote and its
    /// own test knows every uuid in it.
    /// </summary>
    static JsonNode ExactGroups(Scene scene) => new JsonArray(SortedGroups(scene)
        .Select(group => (JsonNode)new JsonObject
        {
            ["name"] = group.Name,
            ["parts"] = group.Parts.Length,
            ["root"] = group.RootPart.UUID.ToString(),
        }).ToArray());

    /// <summary>
    /// Every file the case's directory holds that the call itself wrote: the
    /// inputs are excluded, and so is the pre-step's document, which the case's
    /// own pre_saved node carries.
    /// </summary>
    static JsonNode SavedFiles(HeightmapCase spec, string dir, string preStepName)
    {
        var files = new JsonArray();
        foreach (string name in Directory.GetFiles(dir)
                     .Select(Path.GetFileName)
                     .Where(name => !spec.Inputs.Contains(name) && name != preStepName)
                     .OrderBy(name => name, StringComparer.Ordinal))
            files.Add(FileNode(name, Path.Combine(dir, name)));
        return files;
    }

    /// <summary>
    /// One recorded file: its name, the case-relative path, whether it exists,
    /// and — when it does — its length, its digest and, for a document and
    /// never a heightmap body, its text.
    /// </summary>
    static JsonObject FileNode(string name, string path)
    {
        var node = new JsonObject { ["name"] = name, ["path"] = "<case>/" + name };
        if (File.Exists(path))
        {
            byte[] bytes = File.ReadAllBytes(path);
            node["exists"] = true;
            node["bytes"] = bytes.Length;
            node["sha256"] = Convert.ToHexStringLower(SHA256.HashData(bytes));
            if (name.EndsWith(".xml", StringComparison.Ordinal))
                node["text"] = Encoding.UTF8.GetString(bytes);
        }
        else
        {
            node["exists"] = false;
        }
        return node;
    }

    /// <summary>
    /// One case's recorded text through the case's normalizations: the case's
    /// own directory becomes <c>&lt;case&gt;</c>, the file server's port
    /// becomes <c>&lt;port&gt;</c>, the case scene's random id becomes
    /// <c>&lt;scene-id&gt;</c>, and the build's own source paths become
    /// <c>&lt;scratch&gt;</c> and <c>&lt;nuget&gt;</c>, the last two the same
    /// rewrites the create recording uses.
    /// </summary>
    static string NormalizeCaseText(string text, string caseDir, string sceneId)
    {
        if (caseDir.Length > 0)
            text = text.Replace(caseDir, "<case>");
        // The bare host:port, so a message that carries the server's address
        // without a scheme — a socket exception's "Connection refused
        // (127.0.0.1:<port>)", say — normalizes like a URL's does.
        text = Regex.Replace(text, @"(127\.0\.0\.1:)\d+", "$1<port>");
        if (sceneId.Length > 0)
            text = text.Replace(sceneId, "<scene-id>");
        text = Regex.Replace(text, @"[^\s()]*\.scratch/oracle-sources", "<scratch>");
        text = Regex.Replace(text, @"[^\s()]*\.nuget/packages", "<nuget>");
        return text;
    }

    /// <summary>The same normalization over every string a recorded node carries.</summary>
    static JsonNode NormalizeCaseNode(JsonNode node, string caseDir, string sceneId)
    {
        switch (node)
        {
            case null:
                return null;
            case JsonArray array:
                var items = new JsonArray();
                foreach (JsonNode value in array)
                    items.Add(NormalizeCaseNode(value, caseDir, sceneId));
                return items;
            case JsonObject obj:
                var result = new JsonObject();
                foreach ((string key, JsonNode value) in obj)
                    result[key] = NormalizeCaseNode(value, caseDir, sceneId);
                return result;
            case JsonValue value when value.TryGetValue<string>(out var text):
                return JsonValue.Create(NormalizeCaseText(text, caseDir, sceneId));
            default:
                // A detached copy: the original is still parented and the
                // caller assigns the result into a fresh object. JsonNode has
                // no Clone, so a non-string value round-trips through its text.
                return JsonNode.Parse(node.ToJsonString());
        }
    }

    /// <summary>The captured log lines as level and text pairs.</summary>
    static JsonNode LogNode(CapturingLoggerFactory logs)
    {
        var node = new JsonArray();
        foreach ((string level, string text) in logs.Lines)
            node.Add(new JsonObject { ["level"] = level, ["text"] = text });
        return node;
    }

    /// <summary>
    /// The captured log lines through the case's normalization. A failure
    /// line carries its message half alone, as Q688 recorded it and Q839
    /// extended to every recording: the cut is <see cref="RadminLine"/>'s,
    /// checked against the reply's own error member.
    /// </summary>
    static JsonNode NormalizedLogNode(
        CapturingLoggerFactory logs, string caseDir, string sceneId,
        string method, string? error)
    {
        var node = new JsonArray();
        foreach ((string level, string text) in logs.Lines)
            node.Add(new JsonObject
            {
                ["level"] = level,
                ["text"] = NormalizeCaseText(RadminLine(text, method, error), caseDir, sceneId),
            });
        return node;
    }

    /// <summary>
    /// The case's directory name: its label lower-cased with every run of
    /// non-alphanumerics one dash, so the directory says which case it is.
    /// </summary>
    static string Slug(string label)
    {
        var text = new StringBuilder();
        var dash = false;
        foreach (char c in label)
        {
            if (char.IsLetterOrDigit(c))
            {
                text.Append(char.ToLowerInvariant(c));
                dash = false;
            }
            else if (!dash && text.Length > 0)
            {
                text.Append('-');
                dash = true;
            }
        }
        return text.ToString();
    }

    /// <summary>
    /// The loopback file server the URL cases fetch from: one route per path,
    /// every other path a 404, an explicit zero-length body for the empty
    /// route, and every request's target recorded. It is the Rust replay's mock
    /// server's twin — the same routes and the same <c>&lt;port&gt;</c>
    /// normalization — so a recorded URL fetch is a fetch the pin's own
    /// <c>WebUtil.OpenHttpStream</c> (402-423) made.
    /// </summary>
    sealed class Q734FileServer : IDisposable
    {
        readonly HttpListener m_listener;
        readonly Thread m_thread;
        readonly Dictionary<string, byte[]> m_routes;
        readonly List<string> m_targets = [];

        public int Port { get; }

        public string BaseUrl => $"http://127.0.0.1:{Port}";

        public IReadOnlyList<string> Targets
        {
            get { lock (m_targets) return m_targets.ToArray(); }
        }

        public Q734FileServer(int port, Dictionary<string, byte[]> routes)
        {
            Port = port;
            m_routes = routes;
            m_listener = new HttpListener();
            m_listener.Prefixes.Add($"http://127.0.0.1:{port}/");
            m_thread = new Thread(Loop) { IsBackground = true };
        }

        /// <summary>
        /// Starts the listener, then the serving thread. The listener first:
        /// <c>GetContext</c> on a listener that has not been started throws, and
        /// the loop's catch would end the thread with nothing bound to the port,
        /// so every fetch the cases make would answer connection refused.
        /// </summary>
        public void Start()
        {
            m_listener.Start();
            m_thread.Start();
        }

        void Loop()
        {
            while (m_listener.IsListening)
            {
                HttpListenerContext context;
                try
                {
                    context = m_listener.GetContext();
                }
                catch (Exception)
                {
                    return; // Dispose stopped the listener
                }
                try
                {
                    Serve(context);
                }
                catch (Exception)
                {
                    // A client that hung up mid-reply: the case's own fetch
                    // answers whatever the server managed to send.
                }
            }
        }

        void Serve(HttpListenerContext context)
        {
            lock (m_targets)
                m_targets.Add(context.Request.RawUrl);
            string path = context.Request.Url.AbsolutePath;
            if (m_routes.TryGetValue(path, out byte[] body))
            {
                context.Response.StatusCode = 200;
                context.Response.ContentType = path.EndsWith(".xml", StringComparison.Ordinal)
                    ? "text/xml"
                    : "application/octet-stream";
                context.Response.ContentLength64 = body.Length;
                context.Response.OutputStream.Write(body, 0, body.Length);
            }
            else
            {
                context.Response.StatusCode = 404;
                context.Response.ContentLength64 = 0;
            }
            context.Response.Close();
        }

        public void Dispose()
        {
            m_listener.Stop();
            m_listener.Close();
            if (!m_thread.Join(TimeSpan.FromSeconds(10)))
                throw new InvalidOperationException("the xml-heightmap file server thread did not stop");
        }
    }

    /// <summary>
    /// Why the revision the caller named is not the one these observations were
    /// built from, or <see langword="null"/> when it is. The root is the one
    /// baked into this assembly at build time — the csproj carries it as
    /// metadata because the xtask passes its prepared scratch clone as the
    /// build's root — and it, the pin <c>docs/REFERENCES.md</c> records for
    /// OpenSim-Tranquillity, and that checkout's own <c>HEAD</c> must agree,
    /// the guard tools/oar-save-oracle's readings carry.
    /// </summary>
    static string ReferenceMismatch(string revision)
    {
        string root = typeof(Program).Assembly
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        if (string.IsNullOrEmpty(root))
            return "the assembly carries no FerroanRef metadata; build it from the project, not a copied output";
        if (!Path.IsPathFullyQualified(root))
            return $"the reference root {root} is not an absolute path";
        string pin;
        try
        {
            pin = ReferencePins.Revision("OpenSim-Tranquillity");
        }
        catch (Exception error)
        {
            return error.Message;
        }
        if (revision != pin)
            return $"--revision {revision} is not the pin docs/REFERENCES.md records for OpenSim-Tranquillity, {pin}";
        string checkout = Path.Combine(root, "OpenSim-Tranquillity");
        if (!Directory.Exists(checkout))
            return $"the reference root names no OpenSim-Tranquillity checkout at {checkout}";
        string head = Git(checkout, "rev-parse", "HEAD");
        if (head is null)
            return $"could not read the revision of {checkout}";
        return head == pin
            ? null
            : $"{checkout} is at {head}, so the sources compiled are not the pin {pin} this reading would be labelled with";
    }

    /// <summary>
    /// The Q734 direction-A reading for a heightmap: the pin's own
    /// <c>XmlRpcLoadHeightmapMethod</c> (483-519) through
    /// <c>InvokeXmlRpcMethod</c> against a kitted host — a SceneHelpers scene
    /// carrying the pinned TerrainModule — loading the file the Rust side
    /// wrote. One JSON object on stdout: the reply's bytes and members, the
    /// channel the scene holds afterwards, the 16 m patches its taints mark,
    /// and the log lines the pin wrote.
    /// </summary>
    static int LoadHeightmapMode(string file, string revision)
    {
        string mismatch = ReferenceMismatch(revision);
        if (mismatch is not null)
        {
            Console.Error.WriteLine("remote-admin: " + mismatch);
            return 2;
        }
        if (!File.Exists(file))
        {
            Console.Error.WriteLine($"remote-admin: missing heightmap {file}");
            return 2;
        }
        var culture = CultureInfo.CurrentCulture;
        var uiCulture = CultureInfo.CurrentUICulture;
        var realOut = Console.Out;
        // The pinned test stack writes its setup lines to stdout, and the
        // reading's contract is one JSON object on stdout alone, so the scene
        // build and the body call run with stdout discarded and the reading is
        // written once it is restored.
        Console.SetOut(TextWriter.Null);
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            var logs = new CapturingLoggerFactory();
            LoggerProvider.LoggerFactory = logs;
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            var scene = new SceneHelpers().SetupScene(KittedRegion, UUID.Random(), 1000, 1000);
            SceneHelpers.SetupSceneModules(scene, new TerrainModule());
            var manager = new SceneManager();
            manager.Add(scene);
            var plugin = Plugin(HeightmapPassword, []);
            typeof(RemoteAdminPlugin)
                .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
                .SetValue(plugin, new FixtureApplication(manager));
            var request = Parse(MsgCall(
                "admin_load_heightmap",
                Str("filename", file),
                Str("region_name", KittedRegion)));
            var caller = new IPEndPoint(IPAddress.Loopback, 50000);
            request.Params.Add(caller);
            request.Params.Add(new Uri("http://192.0.2.1:9000/"));
            request.Params.Add(null);
            var reply = InvokeBody(plugin, request, caller, "XmlRpcLoadHeightmapMethod");
            var bytes = Serialize(reply);
            var result = new JsonObject
            {
                ["file"] = Path.GetFullPath(file),
                ["reply_hex"] = Convert.ToHexStringLower(bytes),
                ["reply_members"] = Members(reply),
                ["channel"] = ChannelNode(scene),
                ["tainted_patches"] = TaintedPatches(scene),
                ["logs"] = LogNode(logs),
            };
            Console.SetOut(realOut);
            Console.WriteLine(result.ToJsonString());
            return 0;
        }
        finally
        {
            Console.SetOut(realOut);
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = uiCulture;
        }
    }

    /// <summary>
    /// The Q734 direction-A reading for a scene document: the pin's own
    /// <c>XmlRpcLoadXMLMethod</c> (1829-1881) through <c>InvokeXmlRpcMethod</c>
    /// against a kitted host carrying the pinned SerialiserModule, loading the
    /// file the Rust side wrote under <c>xml_version</c>. One JSON object on
    /// stdout: the reply's bytes and members, the groups the scene holds
    /// afterwards — every root exact, because the document is the Rust side's
    /// own and its test knows every uuid in it — and the log lines.
    /// </summary>
    static int LoadXmlMode(string file, string version, string revision)
    {
        string mismatch = ReferenceMismatch(revision);
        if (mismatch is not null)
        {
            Console.Error.WriteLine("remote-admin: " + mismatch);
            return 2;
        }
        if (!File.Exists(file))
        {
            Console.Error.WriteLine($"remote-admin: missing document {file}");
            return 2;
        }
        var culture = CultureInfo.CurrentCulture;
        var uiCulture = CultureInfo.CurrentUICulture;
        var realOut = Console.Out;
        // The pinned test stack writes its setup lines to stdout, and the
        // reading's contract is one JSON object on stdout alone, so the scene
        // build and the body call run with stdout discarded and the reading is
        // written once it is restored.
        Console.SetOut(TextWriter.Null);
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("en-US");
            CultureInfo.CurrentUICulture = new CultureInfo("en-US");
            var logs = new CapturingLoggerFactory();
            LoggerProvider.LoggerFactory = logs;
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            var scene = new SceneHelpers().SetupScene(KittedRegion, UUID.Random(), 1000, 1000);
            SceneHelpers.SetupSceneModules(scene, new SerialiserModule());
            var manager = new SceneManager();
            manager.Add(scene);
            var plugin = Plugin(HeightmapPassword, []);
            typeof(RemoteAdminPlugin)
                .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
                .SetValue(plugin, new FixtureApplication(manager));
            var request = Parse(MsgCall(
                "admin_load_xml",
                Str("filename", file),
                Str("xml_version", version),
                Str("region_name", KittedRegion)));
            var caller = new IPEndPoint(IPAddress.Loopback, 50000);
            request.Params.Add(caller);
            request.Params.Add(new Uri("http://192.0.2.1:9000/"));
            request.Params.Add(null);
            var reply = InvokeBody(plugin, request, caller, "XmlRpcLoadXMLMethod");
            var bytes = Serialize(reply);
            var result = new JsonObject
            {
                ["file"] = Path.GetFullPath(file),
                ["version"] = version,
                ["reply_hex"] = Convert.ToHexStringLower(bytes),
                ["reply_members"] = Members(reply),
                ["groups"] = ExactGroups(scene),
                ["logs"] = LogNode(logs),
            };
            Console.SetOut(realOut);
            Console.WriteLine(result.ToJsonString());
            return 0;
        }
        finally
        {
            Console.SetOut(realOut);
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = uiCulture;
        }
    }

    /// <summary>One seeded scene in the manager before the call.</summary>
    public sealed class SceneSeed
    {
        public string Name = SeededName;
        public string Id = SeededId;
        public uint LocX = SeededLocX;
        public uint LocY = SeededLocY;
        public string Endpoint = SeededEndpoint;
    }

    /// <summary>One seeded estate row.</summary>
    public sealed class EstateRow
    {
        public uint Id;
        public string Name = "";
        public string Owner = SeededOwner;
    }

    /// <summary>The estate store's seeded state for one case.</summary>
    public sealed class EstateSeed
    {
        public Dictionary<string, int[]> ByName = new();
        public List<EstateRow> ById = new();
        public List<(UUID Region, EstateRow Row)> ByRegion = new();
        public bool LinkResult = true;
        public uint NextId = 101;
    }

    /// <summary>The account service's seeded state for one case.</summary>
    public sealed class AccountSeed
    {
        public Dictionary<UUID, UUID> ById = new();
        public Dictionary<(string, string), UUID> ByName = new();
    }

    /// <summary>One parcel seeded onto the scene <c>CreateRegion</c> builds.</summary>
    public sealed class ParcelSeed
    {
        public string Owner = SeededOwner;
        public string Name = "Parcel";
        public uint Flags = 0x101;
    }

    /// <summary>One recorded case: the config, the world, the request.</summary>
    public sealed class CreateSpec
    {
        public string Label = "";
        public string Members = "";
        public string[] RemoteAdmin = Array.Empty<string>();
        public List<SceneSeed> Manager = new();
        public EstateSeed Estates = new();
        public AccountSeed Accounts = new();
        public List<ParcelSeed> CreatedParcels = new();
        /// <summary>Create the sibling directory the <c>{sibling_file}</c> token points into.</summary>
        public bool Sibling = false;
        /// <summary>A file the regions directory already holds when the call runs.</summary>
        public (string Name, string Content)? ExistingFile = null;
    }

    /// <summary>The base estate seed: one named estate, linked to nothing.</summary>
    static EstateSeed BaseEstates()
    {
        var seed = new EstateSeed();
        seed.ByName["TestEstate"] = [777];
        seed.ById.Add(new EstateRow { Id = 777, Name = "TestEstate", Owner = SeededOwner });
        return seed;
    }

    /// <summary>The base account seed: the owner and one named resident.</summary>
    static AccountSeed BaseAccounts()
    {
        var seed = new AccountSeed();
        seed.ById[new UUID(SeededOwner)] = new UUID(SeededPrincipal);
        seed.ByName[("Resident", "One")] = new UUID(NamedPrincipal);
        return seed;
    }

    /// <summary>The request's base members, every check satisfied.</summary>
    static string BaseMembers() =>
        Str("region_name", "NewRegion")
        + Str("listen_ip", "127.0.0.5")
        + Str("external_address", "new.example.test")
        + Str("estate_name", "TestEstate")
        + I4("region_x", 1000)
        + I4("region_y", 1000)
        + I4("listen_port", 9002);

    /// <summary>The shipped config's create keys: both flags false.</summary>
    static readonly string[] ShippedCreateConfig =
    [
        "create_region_public=false",
        "create_region_enable_voice=false",
    ];

    /// <summary>One spec per recorded case, in the order the file holds them.</summary>
    static IEnumerable<CreateSpec> CreateCaseList()
    {
        CreateSpec Spec(string label, string members, string[] config = null,
            Action<CreateSpec> world = null)
        {
            var spec = new CreateSpec
            {
                Label = label,
                Members = members,
                RemoteAdmin = config ?? ShippedCreateConfig,
                Estates = BaseEstates(),
                Accounts = BaseAccounts(),
            };
            world?.Invoke(spec);
            return spec;
        }

        // The success path and its file.
        yield return Spec("the minimal request creates the region and links the named estate",
            BaseMembers());
        yield return Spec("create_region_public absent reads the code default true",
            BaseMembers(),
            ["create_region_enable_voice=false"]);
        yield return Spec("persist writes the region file under the default template",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true"),
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("the template's five arguments format in order",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true"),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_file_template={4}-{3}-{2}-{1}-{0}.ini"],
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("the name's spaces, colons and slashes map to underscores",
            Str("region_name", "My Region:Test/Region")
            + Str("listen_ip", "127.0.0.5")
            + Str("external_address", "new.example.test")
            + Str("estate_name", "TestEstate")
            + I4("region_x", 1000) + I4("region_y", 1000) + I4("listen_port", 9002)
            + Str("region_id", FixedRegionId) + Str("persist", "true"),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_file_template={4}.ini"],
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("the random id lands in the template",
            BaseMembers() + Str("persist", "true"));
        yield return Spec("the region file parameter names a file in the directory",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "extra.ini"),
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("the region file parameter may be absolute inside the directory",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "{regions_dir}/absolute.ini"),
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("the region file parameter escaping the directory is refused",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "../evil.ini"));
        yield return Spec("a template that does not end in .ini is refused",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true"),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_file_template={0}.txt"],
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("the region file parameter that does not end in .ini is refused",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "extra.txt"));
        yield return Spec("persist true as a boolean member persists",
            BaseMembers() + Str("region_id", FixedRegionId)
            + Raw("persist", "<boolean>1</boolean>"),
            world: spec => spec.Manager.Add(new SceneSeed { Endpoint = "127.0.0.9:9001" }));
        yield return Spec("persist nil is volatile",
            BaseMembers() + Str("region_id", FixedRegionId) + Raw("persist", "<nil/>"));
        yield return Spec("persist yes throws the converter's format error",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "yes"));

        // The limit.
        yield return Spec("the limit refuses when the scene count reaches it",
            BaseMembers(),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_limit=1"],
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the limit of two passes with one scene",
            BaseMembers(),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_limit=2"],
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the limit of zero disables the check",
            BaseMembers(),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_limit=0"],
            world: spec =>
            {
                spec.Manager.Add(new SceneSeed
                {
                    Name = "FirstRegion",
                    Id = "aaaaaaaa-bbb1-4ccc-8ddd-eeeeeeeeeeee",
                    Endpoint = "127.0.0.7:9001",
                });
                spec.Manager.Add(new SceneSeed
                {
                    Name = "SecondRegion",
                    Id = "aaaaaaaa-bbb2-4ccc-8ddd-eeeeeeeeeeee",
                    Endpoint = "127.0.0.8:9001",
                });
            });
        // The pin's predicate is `!= 0`, not "above 0": a negative limit
        // refuses every create, the zero scene count included.
        yield return Spec("a negative limit refuses every create",
            BaseMembers(),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_limit=-1"]);
        yield return Spec("the limit is read before the name collision",
            BaseMembers().Replace(Str("region_name", "NewRegion"), "")
            + Str("region_name", SeededName),
            ["create_region_public=false", "create_region_enable_voice=false",
             "region_limit=1"],
            world: spec => spec.Manager.Add(new SceneSeed()));

        // The collisions.
        yield return Spec("the name collision names the region in use",
            BaseMembers().Replace(Str("region_name", "NewRegion"), "")
            + Str("region_name", SeededName),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the region id in use names the region",
            BaseMembers() + Str("region_id", SeededId),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the empty region id takes the random branch",
            BaseMembers() + Str("region_id", ""));
        yield return Spec("the location collision names the region",
            BaseMembers().Replace(I4("region_x", 1000), "")
                .Replace(I4("region_y", 1000), "")
            + I4("region_x", (int)SeededLocX) + I4("region_y", (int)SeededLocY),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the duplicate endpoint does not collide",
            Str("region_name", "NewRegion")
            + Str("listen_ip", "10.0.0.1")
            + Str("external_address", "new.example.test")
            + Str("estate_name", "TestEstate")
            + I4("region_x", 1000) + I4("region_y", 1000) + I4("listen_port", 9000),
            world: spec => spec.Manager.Add(new SceneSeed()));

        // The parameter checks and conversions.
        yield return Spec("the zero listen port is refused",
            BaseMembers().Replace(I4("listen_port", 9002), "") + I4("listen_port", 0));
        yield return Spec("the bad listen ip throws the parser's format error",
            BaseMembers().Replace("127.0.0.5", "not-an-ip"));
        yield return Spec("the bad region id throws the uuid constructor error",
            BaseMembers() + Str("region_id", "not-a-uuid"));
        // The two hex alphabets of the constructor, which the probe rounds
        // measured: the hyphenated form reads each character's low byte, so
        // Arabic-Indic three, four and five — low bytes 0x63, 0x64 and 0x65 —
        // parse as c, d and e; the simple form is ASCII alone and refuses the
        // same characters.
        yield return Spec("the region id the constructor reads by its low byte",
            BaseMembers() + Str("region_id",
                "٣٣٣٣٣٣٣٣-٣٣٣٣-٣٣٣٣-٤٤٤٤-٥٥٥٥٥٥٥٥٥٥٥٥"));
        yield return Spec("the simple region id the constructor reads as ascii alone",
            BaseMembers() + Str("region_id", new string('٣', 32)));
        // The integer parser's trim set, which the probe rounds measured: the
        // six ASCII whitespaces trim and the Unicode ones refuse, with their
        // own text inside the error — here as a listen_port string member and
        // as the region_limit the config read goes through Nini's GetInt with.
        yield return Spec("the listen port the parser will not trim",
            BaseMembers().Replace(I4("listen_port", 9002), "")
                + Str("listen_port", " 9000 "));
        yield return Spec("the region limit the reader will not trim",
            BaseMembers(),
            ["create_region_public=false", "create_region_enable_voice=false",
                "region_limit= 1"]);
        yield return Spec("the negative region x throws the conversion overflow",
            BaseMembers().Replace(I4("region_x", 1000), "") + I4("region_x", -1));
        yield return Spec("the missing region name is refused",
            BaseMembers().Replace(Str("region_name", "NewRegion"), ""));
        yield return Spec("the empty estate name is refused",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", ""));
        yield return Spec("the missing listen ip is refused",
            BaseMembers().Replace(Str("listen_ip", "127.0.0.5"), ""));
        yield return Spec("the empty external address is refused",
            BaseMembers().Replace(Str("external_address", "new.example.test"), "")
            + Str("external_address", ""));
        yield return Spec("the missing region x is refused",
            BaseMembers().Replace(I4("region_x", 1000), ""));
        yield return Spec("the missing region y is refused",
            BaseMembers().Replace(I4("region_y", 1000), ""));
        yield return Spec("the missing listen port is refused",
            BaseMembers().Replace(I4("listen_port", 9002), ""));
        yield return Spec("the string check runs before the integer check",
            BaseMembers().Replace(Str("region_name", "NewRegion"), "")
                .Replace(I4("region_x", 1000), ""));
        yield return Spec("the string parameter as an integer member is a cast fault",
            BaseMembers().Replace(Str("region_name", "NewRegion"), "")
            + Raw("region_name", "<i4>5</i4>"));
        yield return Spec("the integer parameter as a string is converted",
            BaseMembers().Replace(I4("region_x", 1000), "")
            + Str("region_x", "1001"));
        // The trailing-NUL half of the integer rule, which the first port
        // dropped: the deserializer decodes `&#0;` into the member text and
        // .NET's integer parsers take a trailing NUL after the leading
        // whitespace — "21\0" is 21 and "5 \0" is 5, while "5\0 " and a
        // leading NUL throw (Q33d round 8's probe, and this round's over
        // Convert.ToUInt32 and Nini's GetInt, whose faces the int probes in
        // `ini.json` carry beside this one).
        yield return Spec("the region x string the parser takes with its trailing NUL",
            BaseMembers().Replace(I4("region_x", 1000), "")
            + Raw("region_x", "<string>21&#0;</string>"));
        yield return Spec("the nil region x converts to zero",
            BaseMembers().Replace(I4("region_x", 1000), "")
            + Raw("region_x", "<nil/>"));
        yield return Spec("the decimal region x rounds half to even",
            BaseMembers().Replace(I4("region_x", 1000), "")
            + Raw("region_x", "<double>4.5</double>"));

        // The estate flow. The cases that resolve an owner read the manager's
        // current or first scene for the account service, so every one of
        // them carries the seeded scene; the requests' name, location,
        // endpoint and id all miss it, so it collides with nothing.
        yield return Spec("the new estate takes the owner uuid as its id",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate") + Str("estate_owner_uuid", SeededOwner),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the new estate takes the named owner's principal",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate")
            + Str("estate_owner_first", "Resident") + Str("estate_owner_last", "One"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the unknown owner uuid is refused",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate")
            + Str("estate_owner_uuid", "00000000-0000-4000-8000-0000000000de"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the unknown named owner is refused",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate")
            + Str("estate_owner_first", "Nobody") + Str("estate_owner_last", "Here"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("no owner details are refused",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("only the first name is not owner details",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate") + Str("estate_owner_first", "Resident"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the owner uuid wins over the names",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate")
            + Str("estate_owner_uuid", SeededOwner)
            + Str("estate_owner_first", "Resident") + Str("estate_owner_last", "One"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the bad owner uuid throws the constructor error",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate")
            + Str("estate_owner_uuid", "not-a-uuid"),
            world: spec => spec.Manager.Add(new SceneSeed()));
        yield return Spec("the failed link is refused after the estate is stored",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate") + Str("estate_owner_uuid", SeededOwner),
            world: spec =>
            {
                spec.Manager.Add(new SceneSeed());
                spec.Estates.LinkResult = false;
            });
        yield return Spec("the first of several estate ids is used",
            BaseMembers(),
            world: spec => spec.Estates.ByName["TestEstate"] = [777, 888]);
        yield return Spec("the linked estate is reloaded and relinked when it differs",
            BaseMembers() + Str("region_id", FixedRegionId),
            world: spec =>
            {
                spec.Estates.ByRegion.Add((new UUID(FixedRegionId),
                    new EstateRow { Id = 555, Name = "OldEstate", Owner = SeededOwner }));
            });
        yield return Spec("the estate already linked is kept without a relink",
            BaseMembers() + Str("region_id", FixedRegionId),
            world: spec =>
            {
                spec.Estates.ByRegion.Add((new UUID(FixedRegionId),
                    new EstateRow { Id = 777, Name = "TestEstate", Owner = SeededOwner }));
            });

        // The flags.
        yield return Spec("public true overrides the shipped false",
            BaseMembers() + Str("public", "true"));
        yield return Spec("the public word t reads true",
            BaseMembers() + Str("public", "t"));
        yield return Spec("the unknown public word reads the code default",
            BaseMembers() + Str("public", "MAYBE"),
            ["create_region_enable_voice=false"]);
        yield return Spec("the public zero reads false",
            BaseMembers() + Str("public", "0"));
        yield return Spec("the public integer member is a cast fault",
            BaseMembers() + Raw("public", "<i4>1</i4>"));
        yield return Spec("the voice flag sets the parcel bits",
            BaseMembers() + Str("enable_voice", "true"),
            world: spec =>
            {
                spec.CreatedParcels.Add(new ParcelSeed { Name = "West", Flags = 0x101 });
                spec.CreatedParcels.Add(new ParcelSeed { Name = "East", Flags = 0x202 });
            });
        yield return Spec("the config voice flag runs the loop without the member",
            BaseMembers(),
            ["create_region_public=false", "create_region_enable_voice=true"],
            world: spec => spec.CreatedParcels.Add(new ParcelSeed { Flags = 0x101 }));
        yield return Spec("the voice loop over no parcels is silent",
            BaseMembers() + Str("enable_voice", "true"));

        // The heightmap and the order it proves.
        yield return Spec("the heightmap file meets the moduleless created scene",
            BaseMembers() + Str("heightmap_file", "terrain.raw"));
        yield return Spec("the voice runs before the heightmap",
            BaseMembers() + Str("enable_voice", "true") + Str("heightmap_file", "terrain.raw"),
            world: spec => spec.CreatedParcels.Add(new ParcelSeed { Flags = 0x101 }));
        yield return Spec("persist runs before the estate",
            BaseMembers().Replace(Str("estate_name", "TestEstate"), "")
            + Str("estate_name", "BrandNewEstate") + Str("persist", "yes"));

        // The conversion and the two path cases the earlier cases do not
        // reach. The endpoint case above is a collision that does not happen:
        // the pin's endpoint check compares an IPEndPoint with an IPAddress
        // and never matches, so a duplicate endpoint creates (see
        // docs/tranquillity-bugs).
        yield return Spec("the integer parameter as an unreadable string throws the converter's format error",
            BaseMembers().Replace(I4("region_x", 1000), "") + Str("region_x", "abc"));
        yield return Spec("the region file in a sibling directory passes the prefix check",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "{sibling_file}"),
            world: spec => spec.Sibling = true);
        yield return Spec("the region file over an existing file keeps the other sections",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "other.ini"),
            world: spec => spec.ExistingFile = ("other.ini",
                "[OldRegion]\r\nRegionUUID = 99999999-8888-4777-a666-555555555555\r\nLocation = 7,7\r\n; a comment\r\n"));
        yield return Spec("the region section the file already holds is replaced in place",
            BaseMembers() + Str("region_id", FixedRegionId) + Str("persist", "true")
            + Str("region_file", "other.ini"),
            world: spec => spec.ExistingFile = ("other.ini",
                "[NewRegion]\r\nOldKey = 1\r\n[OldRegion]\r\nX = 2\r\n"));
    }

    /// <summary>
    /// One case: build the world, run the pin's method through
    /// <c>InvokeXmlRpcMethod</c>, and record the reply, the log, the stub's
    /// call log, the created <c>RegionInfo</c>, the file and the parcels.
    /// </summary>
    static JsonObject RunCreateCase(CreateSpec spec)
    {
        var regionsDir = Path.Combine(Path.GetTempPath(), "q689-create-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(regionsDir);
        // The sibling directory the `{sibling_file}` token names: its name is
        // the regions directory's name plus a suffix, which is what the
        // prefix check below is about.
        var siblingDir = regionsDir + "-evil";
        if (spec.Sibling)
            Directory.CreateDirectory(siblingDir);
        if (spec.ExistingFile is { } existing)
            File.WriteAllText(Path.Combine(regionsDir, existing.Name), existing.Content);
        try
        {
            var configSource = new IniConfigSource();
            var remote = configSource.AddConfig("RemoteAdmin");
            foreach (var key in spec.RemoteAdmin)
            {
                var split = key.Split('=', 2);
                remote.Set(split[0], split[1]);
            }
            var startup = configSource.AddConfig("Startup");
            startup.Set("regionload_regionsdir", regionsDir);

            var manager = new SceneManager();
            foreach (var seed in spec.Manager)
                manager.Add(BuildSeededScene(seed));

            var estates = new StubEstateService();
            foreach (var (name, ids) in spec.Estates.ByName)
                estates.ByName[name] = ids;
            foreach (var row in spec.Estates.ById)
                estates.ById[row.Id] = Materialize(row);
            foreach (var (region, row) in spec.Estates.ByRegion)
                estates.ByRegion[region] = Materialize(row);
            // The name index and the region map must agree with the settings
            // rows a real store would hold: every id they name has a row, or
            // the fixture's seed and a database would answer GetEstates and
            // the loads differently. No recorded case loads one of the added
            // rows — the flow loads ids[0], the region map's row and the
            // estate it creates — so the addition changes no answer; it makes
            // the recorded seed buildable as a database.
            foreach (var (name, ids) in estates.ByName)
                foreach (var id in ids)
                    if (!estates.ById.ContainsKey((uint)id))
                        estates.ById[(uint)id] = Materialize(new EstateRow { Id = (uint)id, Name = name });
            foreach (var (_, row) in spec.Estates.ByRegion)
                if (!estates.ById.ContainsKey(row.Id))
                    estates.ById[row.Id] = Materialize(row);
            estates.LinkResult = spec.Estates.LinkResult;

            var accounts = new StubAccountService();
            foreach (var (id, principal) in spec.Accounts.ById)
                accounts.ById[id] = principal;
            foreach (var (name, principal) in spec.Accounts.ByName)
                accounts.ByName[name] = principal;

            // The estate-owner branch reads the current or first scene's
            // account service, and the fixture scene carries none of its own,
            // so every seeded scene gets the case's stub.
            foreach (var scene in manager.GetScenes())
                SetField(scene, "m_UserAccountService", accounts);

            var application = new StubApplication(
                configSource, manager, estates, spec, regionsDir, accounts);
            var plugin = Plugin(CreatePassword, []);
            SetField(plugin, "m_config", configSource.Configs["RemoteAdmin"]);
            SetField(plugin, "m_configSource", configSource);
            SetField(plugin, "m_application", application);

            var body = CreateCall(spec.Members
                .Replace("{regions_dir}", regionsDir)
                .Replace("{sibling_file}", "../" + Path.GetFileName(regionsDir) + "-evil/inside.ini"));
            var request = Parse(body);
            var caller = new IPEndPoint(IPAddress.Loopback, 50000);
            request.Params.Add(caller);
            request.Params.Add(new Uri("http://192.0.2.1:9000/"));
            request.Params.Add(null);

            s_createLogs.Lines.Clear();
            var ran = new[] { false };
            var reply = InvokeCreate(plugin, request, caller, ran);
            // The catch at 232-239 writes `e.Message` into the reply's `error`
            // member beside the log line's trace, so the reply is what proves
            // the cut in LogNodes took the message and not part of the trace
            // or none of it.
            var replyError = (reply.Value as Hashtable)?["error"] as string;
            // Only the random branch's id is normalized: a fixed id the
            // request named is deterministic and stays as written, so the
            // recording compares byte for byte against a port that echoes
            // it. The random branch logs its id before anything a case can
            // fail on, so a case that throws before CreateRegion still leaves
            // the id in that one line, and the log is the capture that covers
            // every random-branch case.
            var generatedText = (string?)null;
            UUID? randomId = null;
            foreach (var (_, text) in s_createLogs.Lines)
            {
                const string marker = "new region UUID ";
                var at = text.IndexOf(marker, StringComparison.Ordinal);
                if (at < 0)
                    continue;
                var tail = text[(at + marker.Length)..].Trim();
                if (UUID.TryParse(tail, out var parsed) && parsed != UUID.Zero)
                {
                    randomId = parsed;
                    generatedText = parsed.ToString();
                    break;
                }
            }

            var recorded = new JsonObject
            {
                ["label"] = spec.Label,
                ["config"] = ConfigNode(spec.RemoteAdmin),
                ["request"] = Normalize(Encoding.UTF8.GetString(body), generatedText, regionsDir),
                ["manager_scenes"] = SceneNodes(spec.Manager),
                ["body_ran"] = ran[0],
            };
            var replyText = Normalize(Encoding.UTF8.GetString(Serialize(reply)), generatedText, regionsDir);
            recorded["reply_hex"] = Convert.ToHexStringLower(Encoding.UTF8.GetBytes(replyText));
            recorded["reply"] = replyText;
            recorded["reply_members"] = NormalizeMembers(Members(reply), generatedText, regionsDir);
            recorded["logs"] = LogNodes(generatedText, regionsDir, replyError);
            recorded["estate_calls"] = CallNodes(estates.Calls, generatedText, regionsDir);
            recorded["account_calls"] = CallNodes(accounts.Calls, generatedText, regionsDir);
            recorded["created"] = CreatedNode(application, generatedText, regionsDir);
            recorded["parcels"] = ParcelNodes(application);
            recorded["estate_seed"] = EstateSeedNode(estates);
            recorded["account_seed"] = AccountSeedNode(spec.Accounts);
            // The file a merge case wrote over, as it stood before the call:
            // the recording's final bytes do not settle the pre-state, because
            // a replaced section leaves no trace of what it held.
            if (spec.ExistingFile is { } existingFile)
            {
                recorded["existing_file"] = new JsonObject
                {
                    ["name"] = existingFile.Name,
                    ["bytes_hex"] = Convert.ToHexStringLower(
                        Encoding.UTF8.GetBytes(existingFile.Content)),
                };
            }
            if (randomId is { } rid)
                recorded["random_uuid"] = UuidShape(rid);
            return recorded;
        }
        finally
        {
            try
            {
                Directory.Delete(regionsDir, true);
            }
            catch (IOException)
            {
                // A file a case left open would land here; the recording is
                // already taken and the next case builds its own directory.
            }
            if (spec.Sibling)
            {
                try
                {
                    Directory.Delete(siblingDir, true);
                }
                catch (IOException)
                {
                    // The same reasoning as the regions directory above.
                }
            }
        }
    }

    /// <summary>The [RemoteAdmin] keys the case set, as an object.</summary>
    static JsonNode ConfigNode(string[] keys)
    {
        var node = new JsonObject();
        foreach (var key in keys)
        {
            var split = key.Split('=', 2);
            node[split[0]] = split[1];
        }
        return node;
    }

    /// <summary>
    /// The estate store's seeded state, in the shape a database holds it: the
    /// settings rows by id, the name index and the region map the store answers
    /// from. The runner keeps the three consistent (every id the name index or
    /// the map names has a settings row), so a test that seeds a real store
    /// from this node sees what the stub answered.
    /// </summary>
    static JsonNode EstateSeedNode(StubEstateService estates)
    {
        var byId = new JsonArray();
        foreach (var (id, estate) in estates.ById)
        {
            byId.Add(new JsonObject
            {
                ["id"] = (long)id,
                ["name"] = estate.EstateName ?? "",
                ["owner"] = estate.EstateOwner.ToString(),
            });
        }
        var byName = new JsonObject();
        foreach (var (name, ids) in estates.ByName)
            byName[name] = new JsonArray(ids.Select(id => (JsonNode)(long)id).ToArray());
        var byRegion = new JsonArray();
        foreach (var (region, estate) in estates.ByRegion)
        {
            byRegion.Add(new JsonObject
            {
                ["region"] = region.ToString(),
                ["id"] = (long)estate.EstateID,
                ["name"] = estate.EstateName ?? "",
                ["owner"] = estate.EstateOwner.ToString(),
            });
        }
        return new JsonObject
        {
            ["by_id"] = byId,
            ["by_name"] = byName,
            ["by_region"] = byRegion,
            ["link_result"] = estates.LinkResult,
        };
    }

    /// <summary>The account service's seeded state: principals by id and by name.</summary>
    static JsonNode AccountSeedNode(AccountSeed seed)
    {
        var byId = new JsonArray();
        foreach (var (id, principal) in seed.ById)
        {
            byId.Add(new JsonObject
            {
                ["id"] = id.ToString(),
                ["principal"] = principal.ToString(),
            });
        }
        var byName = new JsonArray();
        foreach (var ((first, last), principal) in seed.ByName)
        {
            byName.Add(new JsonObject
            {
                ["first"] = first,
                ["last"] = last,
                ["principal"] = principal.ToString(),
            });
        }
        return new JsonObject { ["by_id"] = byId, ["by_name"] = byName };
    }

    /// <summary>The seeded scenes, as the recording holds them.</summary>
    static JsonArray SceneNodes(List<SceneSeed> seeds)
    {
        var array = new JsonArray();
        foreach (var seed in seeds)
        {
            array.Add(new JsonObject
            {
                ["name"] = seed.Name,
                ["id"] = seed.Id,
                ["loc_x"] = (int)seed.LocX,
                ["loc_y"] = (int)seed.LocY,
                ["endpoint"] = seed.Endpoint,
                ["scope_id"] = new UUID(SeededScope).ToString(),
            });
        }
        return array;
    }

    /// <summary>
    /// The captured log lines, normalized, with their levels. A failure line
    /// carries its message half alone, as Q688 recorded it and Q839 extended
    /// to every recording: the cut is <see cref="RadminLine"/>'s, checked
    /// against the reply's own error member.
    /// </summary>
    static JsonArray LogNodes(string? generated, string regionsDir, string? error)
    {
        var array = new JsonArray();
        foreach (var (level, text) in s_createLogs.Lines)
        {
            array.Add(new JsonObject
            {
                ["level"] = level,
                ["text"] = Normalize(RadminLine(text, CreateMethod, error), generated, regionsDir),
            });
        }
        return array;
    }

    /// <summary>The stub's recorded calls, normalized.</summary>
    static JsonArray CallNodes(List<string> calls, string? generated, string regionsDir)
    {
        var array = new JsonArray();
        foreach (var call in calls)
            array.Add(Normalize(call, generated, regionsDir));
        return array;
    }

    /// <summary>
    /// What <c>CreateRegion</c> received and what it built: the call's
    /// presence, the <c>Start</c> call, the <c>RegionInfo</c>'s fields, the
    /// estate it carried, and the file the persist branch wrote, if any.
    /// </summary>
    static JsonNode CreatedNode(StubApplication application, string? generated, string regionsDir)
    {
        var node = new JsonObject
        {
            ["called"] = application.Created is not null,
            ["start_called"] = application.CreatedScene?.Started ?? false,
        };
        if (application.Created is RegionInfo info)
        {
            var estate = info.EstateSettings;
            node["region_info"] = new JsonObject
            {
                ["name"] = Normalize(info.RegionName ?? "", generated, regionsDir),
                ["id"] = Normalize(info.RegionID.ToString(), generated, regionsDir),
                ["origin_region_id"] = Normalize(info.originRegionID.ToString(), generated, regionsDir),
                ["loc_x"] = (int)info.RegionLocX,
                ["loc_y"] = (int)info.RegionLocY,
                ["internal_address"] = info.InternalEndPoint.Address.ToString(),
                ["internal_port"] = info.InternalEndPoint.Port,
                ["external_host_name"] = Normalize(info.ExternalHostName ?? "", generated, regionsDir),
                ["persistent"] = info.Persistent,
                ["estate"] = new JsonObject
                {
                    ["id"] = (int)estate.EstateID,
                    ["name"] = Normalize(estate.EstateName ?? "", generated, regionsDir),
                    ["owner"] = Normalize(estate.EstateOwner.ToString(), generated, regionsDir),
                    ["public_access"] = estate.PublicAccess,
                },
            };
        }
        List<string> files = Directory.Exists(application.RegionsDir)
            ? Directory.GetFiles(application.RegionsDir, "*", SearchOption.AllDirectories)
                  .Select(file => Path.GetRelativePath(application.RegionsDir, file).Replace('\\', '/'))
                  .OrderBy(name => name, StringComparer.Ordinal)
                  .ToList()
            : [];
        node["files_in_dir"] = new JsonArray(
            files.Select(name => (JsonNode)Normalize(name, generated, regionsDir)).ToArray());
        // The persist branch writes through the pin's own
        // `RegionInfo.SaveRegionToFile`, which the stub never sees, so the
        // file is read back from the directory the case pointed at. A case
        // that wrote nothing has no file; a case that wrote more than one is
        // a recording defect and throws here rather than picking one.
        if (files.Count == 1)
        {
            var path = Directory.GetFiles(application.RegionsDir, "*", SearchOption.AllDirectories).Single();
            var text = File.ReadAllText(path);
            node["file"] = new JsonObject
            {
                ["name"] = Normalize(files[0], generated, regionsDir),
                ["bytes_hex"] = Convert.ToHexStringLower(
                    Encoding.UTF8.GetBytes(Normalize(text, generated, regionsDir))),
            };
        }
        else if (files.Count > 1)
        {
            throw new InvalidOperationException(
                $"the case {application.RegionsDir} wrote {files.Count} files");
        }
        else
        {
            node["file"] = null;
        }
        // The sibling directory only exists for the case that targets it. The
        // prefix check the pin runs is a string comparison, so a directory
        // whose name is the regions directory's name plus a suffix passes it
        // and the file lands there instead; this records what landed.
        var siblingDir = application.RegionsDir + "-evil";
        if (Directory.Exists(siblingDir))
        {
            List<string> siblingFiles = Directory.GetFiles(siblingDir, "*", SearchOption.AllDirectories)
                .Select(file => Path.GetRelativePath(siblingDir, file).Replace('\\', '/'))
                .OrderBy(name => name, StringComparer.Ordinal)
                .ToList();
            node["sibling_files"] = new JsonArray(
                siblingFiles.Select(name => (JsonNode)Normalize(name, generated, regionsDir)).ToArray());
            if (siblingFiles.Count == 1)
            {
                var path = Directory.GetFiles(siblingDir, "*", SearchOption.AllDirectories).Single();
                var text = File.ReadAllText(path);
                node["sibling_file"] = new JsonObject
                {
                    ["name"] = Normalize(siblingFiles[0], generated, regionsDir),
                    ["bytes_hex"] = Convert.ToHexStringLower(
                        Encoding.UTF8.GetBytes(Normalize(text, generated, regionsDir))),
                };
            }
            else
            {
                node["sibling_file"] = null;
            }
        }
        return node;
    }

    /// <summary>The created scene's parcels after the call, in local-id order.</summary>
    static JsonArray ParcelNodes(StubApplication application)
    {
        var array = new JsonArray();
        var land = application.CreatedScene?.LandChannel;
        if (land is null)
            return array;
        foreach (var parcel in land.AllParcels().OrderBy(p => p.LandData.LocalID))
        {
            array.Add(new JsonObject
            {
                ["local_id"] = parcel.LandData.LocalID,
                ["name"] = parcel.LandData.Name,
                ["owner"] = parcel.LandData.OwnerID.ToString(),
                ["flags"] = (long)parcel.LandData.Flags,
            });
        }
        return array;
    }

    /// <summary>
    /// The generated id's shape: the version nibble, whether the variant
    /// nibble is an RFC 4122 one, and the length. The variant nibble itself
    /// is not stable between runs — <c>UUID.Random</c> picks among 8, 9, a
    /// and b — so the recording holds the property the test can assert, not
    /// the nibble, and a generated id stays told from a fixed one without
    /// holding the id itself.
    /// </summary>
    static JsonNode UuidShape(UUID value)
    {
        var text = value.ToString();
        var variant = text.Substring(19, 1);
        return new JsonObject
        {
            ["version"] = int.Parse(text.Substring(14, 1), NumberStyles.HexNumber),
            ["variant_rfc4122"] = variant is "8" or "9" or "a" or "b",
            ["length"] = text.Length,
        };
    }

    /// <summary>The reply's members with their string values normalized.</summary>
    static JsonNode NormalizeMembers(JsonNode node, string? generated, string regionsDir)
    {
        switch (node)
        {
            case null:
                return null;
            case JsonArray array:
                var list = new JsonArray();
                foreach (var item in array)
                    list.Add(NormalizeMembers(item, generated, regionsDir));
                return list;
            case JsonObject table:
                var obj = new JsonObject();
                foreach (var (key, value) in table)
                    obj[key] = NormalizeMembers(value, generated, regionsDir);
                return obj;
            case JsonValue value when value.TryGetValue<string>(out string? text):
                return Normalize(text, generated, regionsDir);
            default:
                // A detached copy: the original is still parented and the
                // caller assigns the result into a fresh object. JsonNode has
                // no Clone, so a non-string value round-trips through its text.
                return JsonNode.Parse(node.ToJsonString());
        }
    }

    /// <summary>
    /// The recording's one normalization: the generated region id becomes
    /// <c>&lt;uuid&gt;</c>, the per-case regions directory becomes
    /// <c>&lt;regions&gt;</c>, and the build's own source paths become
    /// <c>&lt;scratch&gt;</c> and <c>&lt;nuget&gt;</c>, so the bytes are the
    /// same on every host and every run.
    /// </summary>
    static string Normalize(string text, string? generated, string regionsDir)
    {
        if (generated is not null)
            text = text.Replace(generated, "<uuid>");
        if (regionsDir.Length > 0)
        {
            // The sibling case's directory carries the same random base name
            // as the regions directory, so its "-evil" spelling is replaced
            // before the directory path itself; the log's combined
            // `<regions>/../<sibling>/...` and the request's `../<sibling>/...`
            // both come out stable.
            var name = Path.GetFileName(regionsDir);
            if (name.Length > 0)
                text = text.Replace(name + "-evil", "<sibling>");
            text = text.Replace(regionsDir, "<regions>");
        }
        text = Regex.Replace(text, @"[^\s()]*\.scratch/oracle-sources", "<scratch>");
        text = Regex.Replace(text, @"[^\s()]*\.nuget/packages", "<nuget>");
        return text;
    }

    /// <summary>A seeded scene: the pin's <c>Scene</c> over a <c>RegionInfo</c>.</summary>
    static Scene BuildSeededScene(SceneSeed seed)
    {
        var info = new RegionInfo();
        info.RegionName = seed.Name;
        info.RegionID = new UUID(seed.Id);
        info.RegionLocX = seed.LocX;
        info.RegionLocY = seed.LocY;
        var endpoint = seed.Endpoint.Split(':');
        info.InternalEndPoint = new IPEndPoint(IPAddress.Parse(endpoint[0]), int.Parse(endpoint[1]));
        info.ScopeID = new UUID(SeededScope);
        return new Scene(info);
    }

    /// <summary>An estate row materialized as the pin's <c>EstateSettings</c>.</summary>
    static EstateSettings Materialize(EstateRow row)
    {
        var settings = new EstateSettings();
        settings.EstateID = row.Id;
        settings.EstateName = row.Name;
        settings.EstateOwner = new UUID(row.Owner);
        return settings;
    }

    /// <summary>
    /// One create request: the password first, then the case's members.
    /// </summary>
    static byte[] CreateCall(string members) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + CreateMethod + "</methodName><params><param><value><struct>"
        + Str("password", CreatePassword) + members
        + "</struct></value></param></params></methodCall>");

    /// <summary>An <c>&lt;i4&gt;</c> member.</summary>
    static string I4(string name, int value) =>
        "<member><name>" + name + "</name><value><i4>" + value + "</i4></value></member>";

    /// <summary>Set one non-public instance field.</summary>
    static void SetField(object target, string name, object value)
    {
        var field = target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException($"{name} is not a non-public instance field of {target.GetType()}");
        field.SetValue(target, value);
    }

    /// <summary>
    /// <c>InvokeXmlRpcMethod</c> with the plugin's own
    /// <c>XmlRpcCreateRegionMethod</c> as the body, so the reply is what the
    /// server answers and a throw inside the method lands in the pin's catch
    /// (232-239) rather than in the fixture.
    /// </summary>
    static XmlRpcResponse InvokeCreate(object plugin, XmlRpcRequest request, IPEndPoint caller, bool[] ran)
    {
        var invoke = typeof(RemoteAdminPlugin).GetMethod(
            "InvokeXmlRpcMethod", BindingFlags.Instance | BindingFlags.NonPublic);
        if (invoke is null)
            throw new InvalidOperationException("InvokeXmlRpcMethod is not on RemoteAdminPlugin");
        var create = typeof(RemoteAdminPlugin).GetMethod(
            "XmlRpcCreateRegionMethod", BindingFlags.Instance | BindingFlags.NonPublic);
        if (create is null)
            throw new InvalidOperationException("XmlRpcCreateRegionMethod is not on RemoteAdminPlugin");
        Action<XmlRpcRequest, XmlRpcResponse, IPEndPoint> body = (req, resp, ep) =>
        {
            ran[0] = true;
            try
            {
                create.Invoke(plugin, [req, resp, ep]);
            }
            catch (TargetInvocationException error) when (error.InnerException is not null)
            {
                throw error.InnerException;
            }
        };
        try
        {
            return (XmlRpcResponse)invoke.Invoke(plugin, [request, caller, body]);
        }
        catch (TargetInvocationException error) when (error.InnerException is not null)
        {
            throw error.InnerException;
        }
    }


    // ------------------------------------------------------------- agents

    /// <summary>
    /// The culture <c>agents.json</c> is recorded under, fixed here so the
    /// recording is the same on every host.
    ///
    /// <para>
    /// It is the invariant culture and not en-US, which is what the two other
    /// pinned sections in this file choose, and the difference is the row's own
    /// evidence. <c>ParseFloat</c> 2420 is the one-argument <c>float.TryParse</c>,
    /// which reads the culture's symbol words, and the two candidates answer
    /// opposite ways on them: measured on this host's .NET 10.0.15 over
    /// <c>NumberStyles.Float | NumberStyles.AllowThousands</c>, the invariant
    /// culture's <c>PositiveInfinitySymbol</c> is the ASCII word
    /// <c>Infinity</c>, so it takes <c>Infinity</c>, <c>infinity</c>,
    /// <c>INFInity</c>, <c>+Infinity</c> and <c>-Infinity</c> and refuses
    /// U+221E and <c>-U+221E</c>, while en-US's is U+221E and its
    /// <c>NegativeInfinitySymbol</c> <c>-U+221E</c>, so it refuses every ASCII
    /// word and takes both symbols. Ferroan's
    /// <c>region_info_write::parse_double_en_us</c> is on the en-US side of that
    /// pair, so under the invariant culture the recording and the port diverge on
    /// exactly those four texts and under en-US they would agree — the fixture
    /// would stop witnessing the divergence
    /// <c>docs/decisions/D-Q693-the-teleport-floats-keep-the-en-us-symbol-words.md</c>
    /// records, the crate entry's sentence about the symbol words, and
    /// <c>the_two_symbol_faces_diverge_and_this_pins_what_ships</c> in
    /// <c>remote_admin.rs</c>. The group and the decimal separator are the same
    /// under both, so the recorded <c>1,024</c> case does not turn on the choice.
    /// </para>
    /// </summary>
    static readonly CultureInfo s_agentCulture = CultureInfo.InvariantCulture;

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
    /// a child, because the `IsChildAgent` filter at 2172-2173 is one of the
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
        // The culture is pinned for the length of this recording and the ambient
        // one goes back before the method returns. `MessageCases` runs after this
        // one in the same outputs initializer and captures `CurrentCulture` as the
        // culture the version text formatted under — the ambient one, not this
        // section's — so leaving the pinned culture set here would rewrite
        // messages.json's `culture` member as a side effect of this row, the way
        // `CreateRegionCases` restores its own for the same reason. Measured: with
        // the pin in place and the locale forced to en-US, messages.json comes out
        // byte-identical to the committed file (docs/found/Q693.md).
        var ambientCulture = CultureInfo.CurrentCulture;
        var ambientUICulture = CultureInfo.CurrentUICulture;
        CultureInfo.CurrentCulture = s_agentCulture;
        CultureInfo.CurrentUICulture = s_agentCulture;
        TestHelpers.DisableLogging();
        FireAndForgetMethod previous = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        try
        {
            var root = new JsonObject
            {
                ["revision"] = revision,
                // The culture the grouped-number cases below were recorded under,
                // read off the pinned culture and not off the ambient one, so the
                // three members cannot drift from what the cases ran under.
                // `ParseFloat` 2420 is the one-argument `float.TryParse`, which
                // carries `NumberStyles.Float | NumberStyles.AllowThousands` and
                // reads the group and the decimal separator off the *current*
                // culture, so `1,024` is 1024 under an invariant or an en-US
                // culture and 1.024 under a German one. The reply's own position
                // spellings and the teleport's recorded coordinates depend on the
                // same culture, and `cargo xtask remote-admin verify` compares the
                // whole file byte for byte, so a run on a machine whose culture
                // parts company would fail the verify leg on bytes this row never
                // chose. Why the pinned culture is the invariant one and not en-US
                // is on `s_agentCulture`.
                ["culture"] = s_agentCulture.Name,
                ["group_separator"] = s_agentCulture.NumberFormat
                    .NumberGroupSeparator,
                ["decimal_separator"] = s_agentCulture.NumberFormat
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
            CultureInfo.CurrentCulture = ambientCulture;
            CultureInfo.CurrentUICulture = ambientUICulture;
        }
    }

    /// <summary>One recorded call: a method name, a request, and the reply.</summary>
    sealed class AgentCall
    {
        public string Label = "";
        public string Method = "";
        public byte[] Body = [];
        /// <summary>The pinned region the call runs against.</summary>
        public AgentHost Region = null!;
    }

    /// <summary>One pinned region and the presences seated on it.</summary>
    sealed class AgentHost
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
    static readonly UUID AgentAbsent = UUID.Parse("00000693-0000-4000-8000-0000000000ff");

    /// <summary>
    /// The parcel this recording fixes for its roots, in place of the one the
    /// pin randomises. The root parcel's <c>LandData.GlobalID</c> is
    /// <c>UUID.Random()</c> (`LandManagementModule.cs` 1275) and a presence
    /// reads its parcel off the land object it overlaps
    /// (`ScenePresence.cs` 2431), so <c>current_parcel_id</c> — one of the
    /// sixteen members 2179 adds — would differ between two runs of this
    /// program and <c>agents.json</c> could never verify. Fixing it was the
    /// parent row's business and not a test of it: Q693 recorded that the row
    /// shows the member carries the presence's current parcel as a uuid text.
    /// Q693a's replay is not what guards that value: its frame's parcel map
    /// comes out of the recorded block's own <c>parcel</c>, so both operands
    /// are one fixture and a drifted constant reddens nothing here. The
    /// replay guards Ferroan's stamping wiring; <c>verify</c> guards the
    /// value, and <c>SeatRoot</c>'s two legs throw rather than record a parcel
    /// no land object holds. A child reports nil, per <c>SeatChild</c>.
    /// </summary>
    static readonly UUID ParcelFixed = UUID.Parse("00000693-0000-4000-8000-000000000b00");

    /// <summary>
    /// One pinned region with its presences seated, the way
    /// `tools/pin3-oracle` builds one: `SceneHelpers.SetupScene` for the scene,
    /// `SceneHelpers.AddScenePresence` for a root, which runs the login sequence
    /// and `CompleteMovement`, so the presence is a root by the time the method
    /// body reads it, and `SceneHelpers.AddChildScenePresence` for a child,
    /// which runs stages 1-2 alone and never promotes it. The two doors are
    /// `SeatRoot` and `SeatChild`; the child's own carries why it is not the
    /// root login with the flag put back.
    /// </summary>
    static AgentHost FixtureRegion(string name, UUID id, string first, string last, bool child)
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
        var held = new AgentHost { Scene = scene, First = first, Last = last };
        held.Agent = SeatRoot(scene, id == AgentRegion ? AgentOne : AgentTwo, first, last);
        if (child)
            held.Child = SeatChild(scene, AgentChild, "Second", "Child");
        return held;
    }

    /// <summary>
    /// Seats one root presence through the four-stage login, whose stage 3
    /// promotes it, and then fixes the parcel it landed on.
    /// </summary>
    static UUID SeatRoot(Scene scene, UUID agent, string first, string last)
    {
        var circuit = SceneHelpers.GenerateAgentData(agent);
        circuit.firstname = first;
        circuit.lastname = last;
        var presence = SceneHelpers.AddScenePresence(scene, circuit);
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
        // Both legs below throw rather than fall through, because
        // `AgentPresenceNodes` records the root's `parcel` as this constant and
        // nothing else: a leg that misses would put in the fixture a parcel
        // the seated presence never reported and no land object holds, and
        // `verify` could not catch it, regenerating the same bytes from the same
        // code. A throw makes the assumption a witness instead — `generate` and
        // `verify` both staying green is the proof that neither leg misses at
        // this revision, and a pin move that renames the field or leaves the
        // seated position outside the land fails the run loudly.
        var land = scene.LandChannel.GetLandObject(
            presence.AbsolutePosition.X, presence.AbsolutePosition.Y);
        if (land?.LandData is null)
            throw new InvalidOperationException(
                $"the presence seated at {presence.AbsolutePosition} overlaps no land object "
                + $"with land data, so the parcel {ParcelFixed} the fixture records is not one "
                + "the scene holds");
        land.LandData.GlobalID = ParcelFixed;
        var parcel = typeof(ScenePresence).GetField(
                         "m_currentParcelUUID", BindingFlags.NonPublic | BindingFlags.Instance)
                     ?? throw new InvalidOperationException(
                         "ScenePresence has no non-public m_currentParcelUUID field at this "
                         + "revision, so the parcel the fixture records is not the one the "
                         + "presence reports");
        parcel.SetValue(presence, ParcelFixed);
        return agent;
    }

    /// <summary>
    /// Seats one child presence through the pin's own child door,
    /// `SceneHelpers.AddChildScenePresence` (591-598), which sets `acd.child`
    /// and runs stages 1-2 alone — `NewUserConnection` and `AddNewAgent`, never
    /// stage 3's `CompleteMovement`. The presence is therefore flagged a child
    /// by the seat itself and not by a reflection putting a flag back, and it
    /// holds the parcel a child really holds.
    ///
    /// **Why not the root login with the flag put back.** This recording seated
    /// its child that way until Q693a, and the state it recorded was not one the
    /// pin's child code produces. `AddScenePresence` runs `CompleteMovement`,
    /// which stamps `m_currentParcelUUID` from the land object the presence
    /// overlaps (2431); `MakeChildAgent` then zeroes that field (1800), and a
    /// child never runs `CompleteMovement` again, so the parcel a real child
    /// holds is the field initial's nil uuid (197). Putting the flag back after
    /// a root login recorded a child that keeps a parcel, and the reflective
    /// write of `m_currentParcelUUID` had to put the constant there as well for
    /// the two legs to agree.
    ///
    /// That matters beyond fidelity, because it is the one member of the
    /// sixteen a Ferroan child cannot answer. Ferroan's child door
    /// (`TerrainFrame::seat_view_child`) inserts a fresh avatar with no parcel
    /// stamp, and its demotion (`Request::MakeChild`) sets `avatar.parcel =
    /// None` on the pin's own authority — `MakeChildAgent`'s "we dont have land
    /// information for child" at 1796, the four zeroing assignments at
    /// 1797-1800 — so a byte-exact replay of the
    /// child's row needs the child to report nil, which is what the pin's child
    /// door records and what the root login did not.
    ///
    /// `MessageRegion` in this same file has seated its children this way since
    /// Q691, and its comment names the reason: "the counter and the filters read
    /// the seat's own flag". `FixtureRegion`'s own summary already claimed it
    /// here — "seated with `AddNewAgent` alone, which leaves `IsChildAgent` at
    /// the constructor's true … and never promotes it" — and the code did not
    /// do it; this makes the three agree. docs/found/Q693a.md carries the
    /// measurement and the bytes the change moves.
    /// </summary>
    static UUID SeatChild(Scene scene, UUID agent, string first, string last)
    {
        var circuit = SceneHelpers.GenerateAgentData(agent);
        circuit.firstname = first;
        circuit.lastname = last;
        SceneHelpers.AddChildScenePresence(scene, circuit);
        return agent;
    }

    static JsonNode FixtureRegionNode(AgentHost region) => new JsonObject
    {
        ["name"] = region.Scene.Name,
        ["id"] = region.Scene.RegionInfo.RegionID.ToString(),
        ["handle"] = region.Scene.RegionInfo.RegionHandle.ToString(),
        ["scope_id"] = region.Scene.RegionInfo.ScopeID.ToString(),
        ["root_agent"] = region.Agent.ToString(),
        ["root_name"] = $"{region.First} {region.Last}",
        ["child_agent"] = region.Child.ToString(),
        // The seated presences and everything the agent list echoes off them.
        // `messages.json`'s block of the same name carries `agent`, `name` and
        // `is_child_agent` and no more, because Q691's five bodies never echo a
        // pose; this one has to carry the rest. The nine float members 2176-2198
        // adds, the three flags and the type are readable nowhere else but the
        // replies and the transfer lines a replay is compared against, so
        // seating a mirror off those would make every one of them
        // self-confirming. `parcel` moved here from the region for the same
        // reason and no other: with the child seated through the pin's own
        // child door the two presences no longer report one parcel, so a region
        // level constant would have been a claim about the child that the
        // child's own row contradicts. See `SeatChild` and `AgentPresenceNodes`.
        ["presences"] = new JsonArray(AgentPresenceNodes(region).ToArray()),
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

    /// <summary>
    /// One recorded presence per seated agent, the root first, each read off the
    /// `ScenePresence` the scene holds and not off anything the oracle set: the
    /// block is the measurement a replay seats from, so a value the seat did not
    /// produce cannot enter it. Every member here is a field of that presence:
    /// the sixteen the body reads at 2176-2198, and `IsChildAgent`, the filter's
    /// own flag at 2172 — save the two name parts, which no body reads: `Name` is
    /// their format (1200-1202), and a replay seats the parts and lets Ferroan
    /// make the text, so the parts are what the block has to carry.
    ///
    /// This runs while the scene still holds its seated state: `AgentCases`
    /// builds `regions` before it drives a single case, so the block records the
    /// positions the teleports move *from* and the replay seats those.
    /// </summary>
    static IEnumerable<JsonNode> AgentPresenceNodes(AgentHost region)
    {
        foreach (var agent in new[] { region.Agent, region.Child })
        {
            if (agent == UUID.Zero)
            {
                // `AgentHost.Child` starts at the nil uuid and a region with no
                // child never assigns it, so this is that region and not a seat
                // that failed.
                continue;
            }
            var presence = region.Scene.GetScenePresence(agent)
                ?? throw new InvalidOperationException(
                    $"the scene {region.Scene.Name} holds no presence for {agent}, so the "
                    + "presences block would record an agent the region does not seat");
            yield return new JsonObject
            {
                // The three `messages.json` carries, under its own names and in
                // its own order, so the two blocks of the same name read alike.
                ["agent"] = presence.UUID.ToString(),
                ["name"] = presence.Name,
                // The two parts `Name` formats, beside it. `ScenePresence.cs`
                // 1200-1202 reads them off the controlling client and formats
                // the third, so the two are the fields the presence holds and
                // the third is derived from them. A replay seats a presence
                // through its viewer's look and Ferroan re-formats the two into
                // the row's name, so the parts are what a seat reads; taking
                // them back out of `Name` would compare the format against
                // itself and prove nothing about either part.
                ["first_name"] = presence.Firstname,
                ["last_name"] = presence.Lastname,
                ["is_child_agent"] = presence.IsChildAgent,
                // The eight that carry the other fourteen members of the
                // sixteen: the three vectors are three each, and `agent` and
                // `name` above carry the id and the name themselves.
                // `presence_type` is the row's `type` and `parcel` its
                // `current_parcel_id`.
                ["presence_type"] = presence.PresenceType.ToString(),
                ["parcel"] = presence.currentParcelUUID.ToString(),
                ["position"] = Vector3Node(presence.AbsolutePosition),
                ["look_at"] = Vector3Node(presence.Lookat),
                ["velocity"] = Vector3Node(presence.Velocity),
                ["flying"] = presence.Flying,
                ["sit_on_ground"] = presence.SitGround,
                ["sit_on_object"] = presence.IsSatOnObject,
            };
        }
    }

    /// <summary>
    /// One `Vector3` as the three JSON numbers of the pin's own floats.
    /// </summary>
    static JsonNode Vector3Node(Vector3 vector) =>
        new JsonArray(Num(vector.X), Num(vector.Y), Num(vector.Z));

    /// <summary>
    /// One float as a JSON number, written as the shortest round-trip text of
    /// the `double` the `Single` is exactly equal to.
    ///
    /// The widening is what keeps the text exact in both directions. `25.960001f`
    /// is `25.96000099182129` as a `double`, and that text reads back as the
    /// same `Single` and no other; the `Single`'s own shortest spelling
    /// `25.960001` is a different `double` and would have to be rounded twice to
    /// reach a `Single`, which is the rounding this recording does not need and
    /// cannot afford, since the reply's `pos_z` is compared byte for byte.
    /// `fixtures/arrival/manifest.json` carries a recorded arrival position the
    /// same way, at `25.96000099182129`.
    /// </summary>
    static JsonNode Num(float value) =>
        JsonNode.Parse(((double)value).ToString("R", CultureInfo.InvariantCulture))!;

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

    static IEnumerable<AgentCall> AgentCaseList(AgentHost region, AgentHost second)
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
                ("password", password), ("region_id", AgentAbsent.ToString())),
        };
        yield return new AgentCall
        {
            Label = "the region id is not a uuid at all",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            // 2482's (UUID)(string) is OpenMetaverse's explicit operator, which
            // answers the nil uuid on text it refuses rather than throwing, so
            // the lookup is of the nil uuid and not a cast fault.
            Body = Call("admin_get_agents", ("password", password), ("region_id", "not-a-uuid")),
        };
        yield return new AgentCall
        {
            Label = "the region id is empty and the name names this region",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            // 2479-2480's IsNullOrEmpty test fails on an empty value, so the branch
            // falls through to the name rather than answering a not-found.
            Body = Call("admin_get_agents",
                ("password", password),
                ("region_id", ""),
                ("region_name", region.Scene.Name)),
        };

        // --- admin_get_agents: the agent list (2158-2206) -------------------
        yield return new AgentCall
        {
            Label = "the one root presence is listed",
            Method = "XmlRpcGetAgentsMethod",
            Region = region,
            Body = Own(region.Scene.Name),
        };

        // --- admin_get_agents: include_children (2150-2153, 2172-2173) ------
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

        // --- admin_teleport_agent: the agent parameter (2220-2245) ----------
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
                ("password", password), ("agent_id", AgentAbsent.ToString())),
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
            // 2220 needs both keys; one alone falls to the id branch at 2231 and
            // then to the throw at 2245.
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

        // --- admin_teleport_agent: ParseFloat (2248-2256, 2413-2429) -------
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
            // 2420 is the one-argument `float.TryParse`, which carries
            // `NumberStyles.Float | NumberStyles.AllowThousands` and reads the
            // group and the decimal separator off the current culture the top
            // level records, so `1,024` reaches `EntityTransferModule.Teleport`
            // as 1024 and this case records the grouped reading and not a throw.
            // The group size of three the invariant `NumberFormatInfo` carries is
            // not in the recording, and docs/found/Q693.md names it as a reading
            // of the styles rather than a measurement.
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
            // 2251-2256 defaults each component the request does not name to the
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

        // --- admin_teleport_agent: the destination (2258-2259, 5403-5416) ---
        yield return new AgentCall
        {
            Label = "no region name at all",
            Method = "XmlRpcTeleportAgentMethod",
            Region = region,
            // The recording does not agree with the reading this case was written
            // from, and docs/found/Q693.md records both halves. The reply is the
            // plugin's catch at 232-239 writing `Object reference not set to an
            // instance of an object.` with `success` false and no transfer, so the
            // throw is inside the name resolution at 5406-5410 and not in the
            // `TeleportFailed` leg at 5412-5416 a null text was read to reach:
            // `RegionURI(null)` is invalid (RegionURI.cs 109-110), but the null
            // reference leaves the body before 5412. Which line inside the
            // resolution throws the recording does not say, and this case does not
            // claim it.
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
    /// read. `m_application` is what 2156, 2224 and 2238 reach through, and only
    /// its `SceneManager` is read by either body.
    /// </summary>
    static object AgentPlugin(AgentHost region)
    {
        var plugin = Plugin("s3cret-pass", []);
        var manager = new SceneManager();
        manager.Add(region.Scene);
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, new FixtureApplication(manager));
        return plugin;
    }
    // ------------------------------------------------------ auth-service cases

    /// <summary>The ini section the region's authentication client reads.</summary>
    public const string AuthServiceSection = "AuthenticationService";

    /// <summary>The one key in that section the client reads.</summary>
    public const string AuthServiceKey = "AuthenticationServerURI";

    /// <summary>
    /// The principal, the lifetime and the password the posted-form cases carry.
    /// All three are fixture literals, the kind <c>auth.json</c> already carries
    /// for the plugin's own check. The Rust replay of P5.76a2 posts them out of
    /// this file rather than out of its own copy, so a field the client renames,
    /// reorders or drops reddens the recording instead of agreeing with itself.
    /// </summary>
    public const string AuthServicePrincipal = "00000694-0000-4000-8000-0000000000b1";

    /// <summary>The lifetime the posted-form cases send, in seconds.</summary>
    public const int AuthServiceLifetime = 30;

    /// <summary>
    /// The password the posted-form cases send. It is a fixture literal and
    /// nothing else: the replay asserts that no log line the pin wrote during
    /// these cases carries it, and <c>WebUtil.DebugLevel</c> is left at its
    /// default 0 here, so the outgoing-form dump at <c>WebUtil.cs</c> 1269-1270
    /// — which would put this string in a log line at level 5 — does not run.
    /// </summary>
    public const string AuthServicePassword = "s3cret-pass-not-in-any-log";

    static readonly CapturingLoggerFactory s_authServiceLogs = new();

    /// <summary>
    /// The region's own authentication client (P5.76a2, Q694b): the section and
    /// key a region reads, the form its client posts to the private
    /// authentication service, and the answer each reply shape gives.
    ///
    /// Every case runs the compiled <c>AuthenticationServicesConnector</c> at
    /// the pin, never a reading of it. The config cases build one from an
    /// <c>IniConfigSource</c> and read <c>m_ServerURI</c> back by reflection,
    /// because the two constructors disagree about a trailing slash and the
    /// region's path is the one that does not trim. The wire cases stand the
    /// pinned <c>BaseHttpServer</c> on a loopback port with a recorder at
    /// <c>/auth/plain</c>, so the path, the content type and the body bytes are
    /// what the connector put on the wire; the recorder answers each case with
    /// the reply the case names, and the answer beside it is the connector's.
    ///
    /// No port number reaches the file. The recorder's port is a run input, and
    /// a fixture that carried it would fail <c>verify</c> on the next run.
    /// </summary>
    static JsonNode AuthServiceCases(string revision)
    {
        LoggerProvider.LoggerFactory = s_authServiceLogs;
        var root = new JsonObject
        {
            ["revision"] = revision,
            ["section"] = AuthServiceSection,
            ["key"] = AuthServiceKey,
            ["principal"] = AuthServicePrincipal,
            ["lifetime"] = AuthServiceLifetime,
            ["password"] = AuthServicePassword,
            ["config"] = AuthServiceConfig(),
            ["config_from_file"] = AuthServiceConfigFromFile(),
            ["string_constructor"] = AuthServiceStringConstructor(),
        };
        root["wire"] = AuthServiceWire();
        return root;
    }

    /// <summary>One ini the config cases read: a section, or none, and the
    /// cells to put in it.</summary>
    sealed class AuthServiceIni
    {
        public string Label;
        public string Section;
        public (string Key, string Value)[] Cells = [];
    }

    /// <summary>
    /// The section and key the pin reads, and the three ways it refuses. The
    /// refusal is the pin's own: <c>Initialise</c> 61-81 logs one line and
    /// throws <c>Exception("Authentication connector init error")</c>, so a
    /// region whose ini has no <c>[AuthenticationService]</c> section does not
    /// start with a client — which is why the Ferroan client is built only when
    /// the shipped ini names a URI, and why a stock ini that omits the section
    /// is not a refusal of startup.
    /// </summary>
    static JsonNode AuthServiceConfig()
    {
        var cases = new JsonArray();
        foreach (var seed in AuthServiceInis())
        {
            s_authServiceLogs.Lines.Clear();
            var built = true;
            string serverUri = null;
            string error = null;
            try
            {
                var source = new IniConfigSource();
                if (seed.Section is not null)
                {
                    var section = source.AddConfig(seed.Section);
                    foreach (var (key, value) in seed.Cells)
                        section.Set(key, value);
                }
                serverUri = ConnectorUri(
                    new OpenSim.Services.Connectors.AuthenticationServicesConnector(source));
            }
            catch (Exception exception)
            {
                built = false;
                error = exception.GetType().FullName + ": " + exception.Message;
            }

            var cells = new JsonArray();
            foreach (var (key, value) in seed.Cells)
                cells.Add(new JsonArray { key, value });

            cases.Add(new JsonObject
            {
                ["label"] = seed.Label,
                ["section"] = seed.Section,
                ["cells"] = cells,
                ["built"] = built,
                ["server_uri"] = serverUri,
                ["error"] = error,
                ["logs"] = AuthLogs(),
            });
        }
        return cases;
    }

    /// <summary>
    /// The same cell read the way a grid owner's file is read: written to a real
    /// ini and loaded through <c>new IniConfigSource(path)</c>, the route
    /// <c>ConfigurationLoader.cs</c> 307 takes, rather than through <c>Set</c>.
    /// <c>AuthServiceConfig</c>'s whitespace seed bypasses the parser, so it
    /// cannot tell whether a value in a file keeps its surrounding spaces; this
    /// can, and it is the answer Ferroan's <c>optional_uri</c> trim has to agree
    /// with; the trailing-slash value rides the same route, because that is the
    /// one place the pin's own URI constructor would have trimmed and
    /// <c>Initialise</c> does not. The file is written under <c>TMPDIR</c> and
    /// deleted either way.
    /// </summary>
    static JsonNode AuthServiceConfigFromFile()
    {
        var cases = new JsonArray();
        var values = new (string Label, string Value)[]
        {
            ("no surrounding whitespace", "http://127.0.0.1:9000"),
            ("surrounding whitespace", "  http://127.0.0.1:9000  "),
            ("a trailing slash", "http://127.0.0.1:9000/"),
        };
        for (var index = 0; index < values.Length; index++)
        {
            var (label, value) = values[index];
            s_authServiceLogs.Lines.Clear();
            var text = $"[{AuthServiceSection}]\n    {AuthServiceKey} = {value}\n";
            var path = System.IO.Path.Combine(System.IO.Path.GetTempPath(), $"ferroan-q694b-auth-{index}.ini");
            System.IO.File.WriteAllText(path, text);
            var built = true;
            string serverUri = null;
            string error = null;
            try
            {
                serverUri = ConnectorUri(
                    new OpenSim.Services.Connectors.AuthenticationServicesConnector(new IniConfigSource(path)));
            }
            catch (Exception exception)
            {
                built = false;
                error = exception.GetType().FullName + ": " + exception.Message;
            }
            finally
            {
                System.IO.File.Delete(path);
            }

            cases.Add(new JsonObject
            {
                ["label"] = label,
                ["file"] = text,
                ["built"] = built,
                ["server_uri"] = serverUri,
                ["error"] = error,
                ["logs"] = AuthLogs(),
            });
        }
        return cases;
    }

    static IEnumerable<AuthServiceIni> AuthServiceInis()
    {
        yield return new AuthServiceIni
        {
            Label = "the section and the key a region reads",
            Section = AuthServiceSection,
            Cells = [(AuthServiceKey, "http://127.0.0.1:9000")],
        };
        yield return new AuthServiceIni
        {
            Label = "a trailing slash is kept, because Initialise assigns the cell verbatim",
            Section = AuthServiceSection,
            Cells = [(AuthServiceKey, "http://127.0.0.1:9000/")],
        };
        yield return new AuthServiceIni
        {
            Label = "the cell set through Nini's Set, which bypasses the ini parser, keeps its surrounding spaces; the route a grid owner uses is config_from_file",
            Section = AuthServiceSection,
            Cells = [(AuthServiceKey, "  http://127.0.0.1:9000  ")],
        };
        yield return new AuthServiceIni
        {
            Label = "the section is missing",
            Section = null,
        };
        yield return new AuthServiceIni
        {
            Label = "the key is missing from the section",
            Section = AuthServiceSection,
        };
        yield return new AuthServiceIni
        {
            Label = "the key is empty",
            Section = AuthServiceSection,
            Cells = [(AuthServiceKey, "")],
        };
    }

    /// <summary>
    /// The other constructor, recorded so the file says which one a region
    /// takes: <c>AuthenticationServicesConnector(string)</c> 50-53 trims the
    /// trailing slash and <c>Initialise</c> 78 assigns the cell verbatim, so
    /// the two routes to the same field disagree and the region's route is the
    /// one that keeps whatever the ini says.
    /// </summary>
    static JsonNode AuthServiceStringConstructor()
    {
        var connector = new OpenSim.Services.Connectors.AuthenticationServicesConnector(
            "http://127.0.0.1:9000/");
        return new JsonObject
        {
            ["uri"] = "http://127.0.0.1:9000/",
            ["server_uri"] = ConnectorUri(connector),
        };
    }

    /// <summary>The private <c>m_ServerURI</c> a connector ended up with.</summary>
    static string ConnectorUri(object connector)
    {
        var field = connector.GetType()
            .GetField("m_ServerURI", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("the connector has no m_ServerURI field");
        return (string)field.GetValue(connector);
    }

    /// <summary>
    /// The form the connector posts and the answer each reply shape gives, from
    /// the compiled connector against the pinned server below.
    /// </summary>
    static JsonNode AuthServiceWire()
    {
        int port = FreePort();
        var recorder = new AuthRecorder();
        var server = new BaseHttpServer((uint)port) { ListenIPAddress = IPAddress.Loopback };
        server.AddStreamHandler(recorder);
        server.Start(false, false);
        try
        {
            var source = new IniConfigSource();
            source.AddConfig(AuthServiceSection).Set(AuthServiceKey, $"http://127.0.0.1:{port}");
            var connector = new OpenSim.Services.Connectors.AuthenticationServicesConnector(source);
            var principal = new UUID(AuthServicePrincipal);

            // SetPassword first, while the recorder is empty. The pin's answer
            // at 155-159 is a bare `false` with the comment "nope, we don't do
            // this", and it opens no socket, so a post counted here would be one
            // the client made for some other reason.
            s_authServiceLogs.Lines.Clear();
            var set = connector.SetPassword(principal, AuthServicePassword);
            var setPassword = new JsonObject
            {
                ["answer"] = set,
                ["posts"] = recorder.Count(),
                ["logs"] = AuthLogs(),
            };
            if (set)
                throw new InvalidOperationException("the pin's SetPassword answered true");
            if (recorder.Count() != 0)
                throw new InvalidOperationException(
                    "SetPassword posted " + recorder.Count() + " forms, expected none");

            var answers = new JsonArray();
            string path = null;
            string contentType = null;
            string body = null;
            foreach (var (label, xml) in AuthServiceReplies())
            {
                recorder.NextReply = Encoding.UTF8.GetBytes(xml);
                int before = recorder.Count();
                s_authServiceLogs.Lines.Clear();
                string answer = null;
                string thrown = null;
                try
                {
                    answer = connector.Authenticate(
                        principal, AuthServicePassword, AuthServiceLifetime);
                }
                catch (Exception exception)
                {
                    thrown = exception.GetType().FullName;
                }
                int posted = recorder.Count() - before;
                if (posted != 1)
                    throw new InvalidOperationException(
                        label + ": the connector posted " + posted + " forms, expected one");
                var (postedPath, postedType, postedBody) = recorder.Last();
                if (path is null)
                {
                    path = postedPath;
                    contentType = postedType;
                    body = postedBody;
                }
                else if (postedPath != path || postedType != contentType || postedBody != body)
                    throw new InvalidOperationException(
                        label + ": the posted form differs from the first case's");

                answers.Add(new JsonObject
                {
                    ["label"] = label,
                    ["reply"] = xml,
                    ["reply_hex"] = Convert.ToHexStringLower(Encoding.UTF8.GetBytes(xml)),
                    ["posts"] = posted,
                    ["answer"] = answer,
                    ["throws"] = thrown,
                    ["logs"] = AuthLogs(),
                });
            }

            return new JsonObject
            {
                ["path"] = path,
                ["content_type"] = contentType,
                ["body"] = body,
                ["set_password"] = setPassword,
                ["answers"] = answers,
            };
        }
        finally
        {
            server.Stop(true);
        }
    }

    /// <summary>
    /// The replies the recorder answers with. The first three are the shapes the
    /// pinned server's own handler writes: <c>AuthenticationServerPostHandler.cs</c>
    /// 285-309 for the <c>authenticate</c> success its case at 133 returns,
    /// 263-282 for a refusal and the parameterless 193-213 for a success
    /// carrying no token cell; the last two are what a service that is not the
    /// service answers, and both reach the same place:
    /// <c>ServerUtils.ParseXmlResponse</c> 509-526 returns an empty dictionary
    /// for either, and the connector's <c>replyData["Result"]</c> at 106 then
    /// throws rather than answering.
    /// </summary>
    static IEnumerable<(string Label, string Xml)> AuthServiceReplies()
    {
        const string success =
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Success</Result>\n" +
            "  <Token>00000694-0000-4000-8000-0000000000c2</Token>\n</ServerResponse>\n";
        const string refusal =
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Failure</Result>\n</ServerResponse>\n";
        const string noToken =
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <Result>Success</Result>\n</ServerResponse>\n";
        yield return ("a success with a token", success);
        yield return ("a refusal", refusal);
        yield return ("a success with no token cell", noToken);
        yield return ("a reply with no ServerResponse element", "<html><body>not a service</body></html>");
        yield return ("a reply that is not well-formed XML", "<ServerResponse><Result>Success</Result>");
    }

    /// <summary>Every line the capturing factory took, with its level.</summary>
    static JsonArray AuthLogs()
    {
        var logs = new JsonArray();
        foreach (var (level, text) in s_authServiceLogs.Lines)
            logs.Add(new JsonObject { ["level"] = level, ["text"] = text });
        return logs;
    }

    /// <summary>
    /// The recorder the wire cases stand behind: it takes the POST at
    /// <c>/auth/plain</c>, keeps the path, the content type and the body it was
    /// given, and answers with the reply the case named.
    /// </summary>
    sealed class AuthRecorder : BaseStreamHandler
    {
        public readonly List<(string Path, string ContentType, string Body)> Posts = new();

        /// <summary>The bytes the next request is answered with.</summary>
        public byte[] NextReply = [];

        public AuthRecorder()
            : base("POST", "/auth/plain")
        {
        }

        protected override byte[] ProcessRequest(string path, Stream requestData,
                IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            string body = new StreamReader(requestData, Encoding.UTF8).ReadToEnd();
            lock (Posts)
                Posts.Add((path, httpRequest.ContentType, body));
            return NextReply;
        }

        public int Count()
        {
            lock (Posts)
                return Posts.Count;
        }

        public (string Path, string ContentType, string Body) Last()
        {
            lock (Posts)
                return Posts[^1];
        }
    }

    // ------------------------------------------------------- region lifecycle (Q690)

    /// <summary>The password the region cases carry, the text <see cref="MsgCall"/> embeds.</summary>
    static readonly string RegionPassword = "s3cret-pass";

    /// <summary>One recorded <c>admin_delete_region</c>, <c>admin_close_region</c>,
    /// <c>admin_modify_region</c> or <c>admin_region_query</c> call.</summary>
    sealed class RegionCall
    {
        public string Label = "";
        public string Method = "";
        /// <summary>The members beyond the password.</summary>
        public string Members = "";
        public string Name = LifecycleRegion;
        public UUID Id = LifecycleId;
        /// <summary>The password the request carries, which the wrong-password case changes.</summary>
        public string Password = RegionPassword;
        /// <summary>Seats seated on the scene, as <see cref="MessageRegion"/> takes them.</summary>
        public (UUID Agent, string First, string Last, bool Root)[] Seats = [];
        /// <summary><c>RegionInfo.Persistent</c>, which is what gates the estate write.</summary>
        public bool Persistent = true;
        /// <summary>The region file the delete's cleanup half reaches, or empty.</summary>
        public RegionFileSpec? File = null;
        /// <summary>Run the same call a second time, as a second admin asking to stop a
        /// region the first call already stopped.</summary>
        public bool Twice = false;

        /// <summary>The plugin's private body the registered name dispatches to,
        /// which <see cref="InvokeBody"/> reflects. The four registrations at
        /// 127-130 each name one; <see cref="MessageCall"/> and <see cref="AgentCall"/>
        /// carry the body's name as their <c>Method</c>, while a region case carries
        /// the registered name in its request, so the pair is read off the name.</summary>
        public string Handler => Method switch
        {
            "admin_delete_region" => "XmlRpcDeleteRegionMethod",
            "admin_close_region" => "XmlRpcCloseRegionMethod",
            "admin_modify_region" => "XmlRpcModifyRegionMethod",
            "admin_region_query" => "XmlRpcRegionQueryMethod",
            _ => throw new InvalidOperationException($"{Method} has no region body"),
        };
    }

    /// <summary>One region file a delete case leaves on disk for the cleanup to reach.</summary>
    sealed class RegionFileSpec
    {
        /// <summary>The file's name inside the scratch directory.</summary>
        public string Name = "";
        /// <summary>The file's whole text before the call.</summary>
        public string Text = "";
    }

    /// <summary>One case's world: the scene, its land channel and the recordings.</summary>
    sealed class RegionFixture
    {
        public Scene Scene { get; set; } = null!;
        public LandManagementModule Land { get; set; } = null!;
        public SceneManager Manager { get; } = new();
        public StubEstateService Estates { get; } = new();
        /// <summary>Every call the application stub made, in order.</summary>
        public List<string> Application { get; } = [];
        /// <summary>Each seated presence's client, in seat order, for the kick readings.</summary>
        public List<KickingClient> Clients { get; } = [];
        /// <summary>The parcels' <c>LandData</c> references before the call.</summary>
        public Dictionary<ILandObject, LandData> Before { get; } = [];
        /// <summary>The scene's object-group count before the call.</summary>
        public int ObjectsBefore { get; set; }
        /// <summary>Where the case's region file lives, or null.</summary>
        public string? RegionFilePath { get; set; }
    }

    /// <summary>
    /// A seated presence's client that records what <c>Scene.Close</c> 1559-1636 sends
    /// it. The stock <c>TestClient.Kick</c> 590 is empty, so without this override the
    /// pin's kick half is not observable at all and "a region with an avatar in it"
    /// would record nothing about the avatar. <c>SendShutdownConnectionNotice</c> 1015
    /// is not virtual and its stock body is empty, so it stays unrecorded; the kick is
    /// the half the reply's reader can be held to.
    /// </summary>
    sealed class KickingClient : TestClient
    {
        public List<string> Kicks { get; } = [];

        public KickingClient(AgentCircuitData agentData, Scene scene) : base(agentData, scene)
        {
        }

        public override void Kick(string message) => Kicks.Add(message ?? "");
    }

    /// <summary>
    /// The four cases, in the order the brief names them: each method by name and by
    /// id, an unknown region, missing parameters, a wrong password, a region with an
    /// avatar in it, and a call during the stop.
    /// </summary>
    static IEnumerable<RegionCall> RegionCallList()
    {
        foreach (var method in new[]
        {
            "admin_delete_region", "admin_close_region", "admin_modify_region",
            "admin_region_query",
        })
        {
            yield return new RegionCall
            {
                Label = $"{method} by name", Method = method,
                Members = Str("region_name", LifecycleRegion),
            };
            yield return new RegionCall
            {
                Label = $"{method} by id", Method = method,
                Members = Str("region_id", LifecycleId.ToString()),
            };
            yield return new RegionCall
            {
                Label = $"{method} by id and by name, the id winning", Method = method,
                Members = Str("region_id", LifecycleId.ToString()) + Str("region_name", LifecycleRegion),
            };
            yield return new RegionCall
            {
                Label = $"{method} on a name the manager holds no scene for", Method = method,
                Members = Str("region_name", "NoSuchRegion"),
            };
            yield return new RegionCall
            {
                Label = $"{method} on an id the manager holds no scene for", Method = method,
                Members = Str("region_id", LifecycleAbsent.ToString()),
            };
            yield return new RegionCall
            {
                Label = $"{method} with no region member at all", Method = method,
            };
            yield return new RegionCall
            {
                Label = $"{method} with an empty region_name and no id", Method = method,
                Members = Str("region_name", ""),
            };
            yield return new RegionCall
            {
                Label = $"{method} with a wrong password", Method = method,
                Password = "not-the-password", Members = Str("region_name", LifecycleRegion),
            };
        }

        // A region with an avatar in it. A root and a child, because `Scene.Close`
        // 1583-1598 kicks only the root and sends every presence the shutdown notice.
        foreach (var method in new[] { "admin_delete_region", "admin_close_region" })
        {
            yield return new RegionCall
            {
                Label = $"{method} on a region with a root and a child avatar", Method = method,
                Members = Str("region_name", LifecycleRegion),
                Seats =
                [
                    (LifecycleRoot, "Root", "Avatar", true),
                    (LifecycleChild, "Child", "Avatar", false),
                ],
            };
        }
        foreach (var method in new[] { "admin_modify_region", "admin_region_query" })
        {
            yield return new RegionCall
            {
                Label = $"{method} on a region with a root avatar", Method = method,
                Members = Str("region_name", LifecycleRegion),
                Seats = [(LifecycleRoot, "Root", "Avatar", true)],
            };
        }

        // A call during the stop: the second admin's call, after the first has
        // answered and closed the scene.
        foreach (var method in new[] { "admin_delete_region", "admin_close_region" })
        {
            yield return new RegionCall
            {
                Label = $"{method} called twice on the same region", Method = method,
                Members = Str("region_name", LifecycleRegion), Twice = true,
            };
        }

        // The modify body's two writes, each with the member the pin gates it on.
        yield return new RegionCall
        {
            Label = "admin_modify_region with public true", Method = "admin_modify_region",
            Members = Str("region_name", LifecycleRegion) + Str("public", "true"),
        };
        yield return new RegionCall
        {
            Label = "admin_modify_region with public false", Method = "admin_modify_region",
            Members = Str("region_name", LifecycleRegion) + Str("public", "false"),
        };
        yield return new RegionCall
        {
            Label = "admin_modify_region with public absent, the estate keeping its value",
            Method = "admin_modify_region", Members = Str("region_name", LifecycleRegion),
        };
        foreach (var text in new[] { "t", "1", "f", "0", "yes", "TRUE", "False", "" })
        {
            yield return new RegionCall
            {
                Label = $"admin_modify_region with public {(text.Length == 0 ? "<empty>" : text)}",
                Method = "admin_modify_region",
                Members = Str("region_name", LifecycleRegion) + Str("public", text),
            };
        }
        foreach (var text in new[] { "true", "false", "1", "0" })
        {
            yield return new RegionCall
            {
                Label = $"admin_modify_region with enable_voice {text}", Method = "admin_modify_region",
                Members = Str("region_name", LifecycleRegion) + Str("enable_voice", text),
            };
        }
        yield return new RegionCall
        {
            Label = "admin_modify_region on a region that is not persistent",
            Method = "admin_modify_region", Persistent = false,
            Members = Str("region_name", LifecycleRegion) + Str("public", "true"),
        };

        // The delete's cleanup half, over the three region-file shapes the pin
        // branches on at `OpenSimBase.cs` 712-741.
        yield return new RegionCall
        {
            Label = "admin_delete_region with an .ini region file holding one section",
            Method = "admin_delete_region", Members = Str("region_name", LifecycleRegion),
            File = new RegionFileSpec
            {
                Name = "one-section.ini",
                Text = "[LifecycleRegion]\nregion_start_x = 1000\nregion_start_y = 1000\n",
            },
        };
        yield return new RegionCall
        {
            Label = "admin_delete_region with an .ini region file holding two sections",
            Method = "admin_delete_region", Members = Str("region_name", LifecycleRegion),
            File = new RegionFileSpec
            {
                Name = "two-sections.ini",
                Text = "[LifecycleRegion]\nregion_start_x = 1000\n" +
                       "[OtherRegion]\nregion_start_x = 2000\n",
            },
        };
        yield return new RegionCall
        {
            Label = "admin_delete_region with an .xml region file",
            Method = "admin_delete_region", Members = Str("region_name", LifecycleRegion),
            File = new RegionFileSpec { Name = "region.xml", Text = "<RegionInfo/>\n" },
        };
    }

    static readonly string LifecycleRegion = "LifecycleRegion";
    static readonly UUID LifecycleId = UUID.Parse("00000690-0000-4000-8000-000000000001");
    static readonly UUID LifecycleAbsent = UUID.Parse("00000690-0000-4000-8000-0000000000ff");
    static readonly UUID LifecycleRoot = UUID.Parse("00000690-0000-4000-8000-0000000000a1");
    static readonly UUID LifecycleChild = UUID.Parse("00000690-0000-4000-8000-0000000000c1");
    static readonly uint LifecycleEstateId = 690;
    static readonly UUID LifecycleEstateOwner = UUID.Parse("00000690-0000-4000-8000-0000000000e1");
    // The pin's test helper draws a fresh session id for every circuit it generates
    // (`SceneHelpers.GenerateCommonAgentData` 458-473, whose `acd.SessionID =
    // UUID.Random()` at 463 carries the comment asking for uniqueness so one
    // presence cannot overwrite another in the null presence data), and the close
    // hands a seated presence's own id to `PresenceService.LogoutAgent`, which logs
    // it at 102-108. The destructive cases seat avatars, so the draw lands in a
    // recorded log line and the next run cannot reproduce the fixture. The oracle
    // fixes the two ids instead, distinct from each other and from the agent ids,
    // which is the uniqueness the pin's own comment asks for.
    static readonly UUID LifecycleRootSession = UUID.Parse("00000690-0000-4000-8000-0000000000b1");
    static readonly UUID LifecycleChildSession = UUID.Parse("00000690-0000-4000-8000-0000000000b2");

    /// <summary>
    /// The region lifecycle's recording: one world per case, because delete and close
    /// are destructive and a case must not read what the case before it tore down.
    /// </summary>
    static JsonNode RegionCases(string revision)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        LoggerProvider.LoggerFactory = s_regionLogs;
        var directory = Directory.CreateTempSubdirectory("ferroan-q690-region-");

        var root = new JsonObject
        {
            ["revision"] = revision,
            ["culture"] = "en-US",
            ["region"] = new JsonObject
            {
                ["name"] = LifecycleRegion,
                ["id"] = LifecycleId.ToString(),
                ["estate_id"] = LifecycleEstateId,
                ["estate_owner"] = LifecycleEstateOwner.ToString(),
                ["public_access"] = false,
                ["persistent"] = true,
                // The three seeded parcels, by the flags each carries: nothing set,
                // everything set, and an unrelated mask. The two voice bits are not
                // named here on purpose — the recording carries the numbers the pinned
                // body writes, so a port reads the bits off the fixture instead of
                // guessing them.
                ["parcels"] = new JsonArray(LifecycleSeeds().Select((spec, index) => (JsonNode)new JsonObject
                {
                    ["local_id"] = index + 1,
                    ["name"] = spec.Name,
                    ["owner"] = spec.Owner.ToString(),
                    ["group"] = spec.Group.ToString(),
                    ["flags"] = (long)spec.Flags,
                }).ToArray()),
            },
        };
        var cases = new JsonArray();
        foreach (var call in RegionCallList())
        {
            // One world per case, and one world for a twice case: the second call
            // has to meet what the first left, which is the whole reading of the
            // pair. A second `BuildRegionFixture` would seat a fresh scene under
            // the same name and the pair would record two first calls.
            var fixture = BuildRegionFixture(call, directory);
            cases.Add(RegionCaseNode(call, fixture, null));
            if (call.Twice)
                cases.Add(RegionCaseNode(call, fixture, "second call"));
        }
        root["cases"] = cases;
        directory.Delete(recursive: true);
        return root;
    }

    /// <summary>The three seeded parcels: nothing set, everything set, and an
    /// unrelated mask. The two voice bits are not named, because the assembly that
    /// declares <c>ParcelFlags</c> is not in the pin's tree; the flags the modify
    /// cases leave behind are what names them.</summary>
    static LifecycleSeed[] LifecycleSeeds() =>
    [
        new() { Name = "Nothing Set", Owner = LifecycleSeedOwner(1), Group = LifecycleSeedGroup(1), Flags = 0x0000_0000, FirstColumn = 0, LastColumnExclusive = 1 },
        new() { Name = "Everything Set", Owner = LifecycleSeedOwner(2), Group = LifecycleSeedGroup(2), Flags = 0xFFFF_FFFF, FirstColumn = 1, LastColumnExclusive = 2 },
        new() { Name = "Unrelated Mask", Owner = LifecycleSeedOwner(3), Group = LifecycleSeedGroup(3), Flags = 0x0000_0101, FirstColumn = 2, LastColumnExclusive = 4 },
    ];

    static UUID LifecycleSeedOwner(int index) =>
        UUID.Parse($"00000690-0000-4000-8000-0000000000b{index}");

    static UUID LifecycleSeedGroup(int index) =>
        UUID.Parse($"00000690-0000-4000-8000-0000000000d{index}");

    /// <summary>One seeded parcel of the region lifecycle's world.</summary>
    sealed class LifecycleSeed
    {
        public string Name { get; init; } = "";
        public UUID Owner { get; init; }
        public UUID Group { get; init; }
        public uint Flags { get; init; }
        /// <summary>First four-metre cell column the parcel covers.</summary>
        public int FirstColumn { get; init; }
        /// <summary>One past the last cell column it covers.</summary>
        public int LastColumnExclusive { get; init; }
    }

    static readonly CapturingLoggerFactory s_regionLogs = new();

    /// <summary>One recorded case, labelled again when a second call follows the first.</summary>
    static JsonNode RegionCaseNode(RegionCall call, RegionFixture fixture, string? again = null)
    {
        var plugin = Plugin(RegionPassword, []);
        InstallRegionApplication(plugin, fixture);
        var body = RegionBody(call);
        var request = Parse(body);
        var caller = new IPEndPoint(IPAddress.Loopback, 50000);
        // BaseHttpServer.HandleXmlRpcRequests 1220-1233 hands the handler the
        // caller, the URL and the forwarded-for header as Params 1 to 3.
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9000/"));
        request.Params.Add(null);
        s_regionLogs.Lines.Clear();
        string? threw = null;
        string? replyError = null;
        JsonObject? reply = null;
        try
        {
            var response = InvokeBody(plugin, request, caller, call.Handler);
            // The catch at 232-239 writes `e.Message` into the reply's `error`
            // member beside the log line's trace, so the reply is what proves
            // the cut in the logs below took the message and not part of the
            // trace or none of it.
            replyError = (response.Value as Hashtable)?["error"] as string;
            var bytes = Serialize(response);
            reply = new JsonObject
            {
                ["reply_hex"] = Convert.ToHexStringLower(bytes),
                ["reply"] = Encoding.UTF8.GetString(bytes),
                ["reply_members"] = Members(response),
            };
        }
        catch (Exception error)
        {
            // A body that throws past `InvokeXmlRpcMethod`'s catch at 232-239 lands
            // here. The recording says so rather than stopping the run, because the
            // fixture's own scene is what a real region's scene is not.
            threw = $"{error.GetType().FullName}: {error.Message}";
        }
        var node = new JsonObject
        {
            ["label"] = again is null ? call.Label : $"{call.Label} ({again})",
            ["method"] = call.Method,
            ["request"] = Encoding.UTF8.GetString(body),
            ["threw"] = threw is null ? null : (JsonNode)threw,
            ["logs"] = new JsonArray(
                s_regionLogs.Lines
                    .Select(line => (JsonNode)RadminLine(line.Text, call.Method, replyError))
                    .ToArray()),
        };
        if (reply is not null)
        {
            foreach (var (key, value) in reply.AsObject())
                node[key] = value?.DeepClone();
        }
        node["state"] = RegionStateNode(fixture);
        return node;
    }

    /// <summary>One request body: the password the case carries, then its own members.</summary>
    static byte[] RegionBody(RegionCall call) => Encoding.UTF8.GetBytes(
        "<methodCall><methodName>" + call.Method + "</methodName><params><param><value><struct>"
        + "<member><name>password</name><value><string>" + call.Password + "</string></value></member>"
        + call.Members
        + "</struct></value></param></params></methodCall>");

    /// <summary>
    /// The world one case runs against: a pinned <c>Scene</c> from the test stack, its
    /// land channel and three seeded parcels, the estate settings the modify body
    /// writes, an optional region file, optional seats, and the manager the two
    /// destructive bodies close the scene out of.
    /// </summary>
    static RegionFixture BuildRegionFixture(RegionCall call, DirectoryInfo directory)
    {
        var fixture = new RegionFixture();
        var scene = new SceneHelpers().SetupScene(
            call.Name, call.Id, 1000, 1000, 16, 16, new IniConfigSource());
        fixture.Scene = scene;
        scene.RegionInfo.Persistent = call.Persistent;
        // `SetupScene` gives the scene a random estate owner, which would make the
        // recorded `StoreEstateSettings` line differ between a generate and a verify,
        // so every field the body reads or records is pinned here.
        scene.RegionInfo.EstateSettings.EstateID = LifecycleEstateId;
        scene.RegionInfo.EstateSettings.EstateName = "Lifecycle Estate";
        scene.RegionInfo.EstateSettings.EstateOwner = LifecycleEstateOwner;
        scene.RegionInfo.EstateSettings.PublicAccess = false;
        if (call.File is { } file)
        {
            var path = Path.Combine(directory.FullName, file.Name);
            File.WriteAllText(path, file.Text);
            scene.RegionInfo.RegionFile = path;
            fixture.RegionFilePath = path;
        }
        var land = new LandManagementModule();
        // `AddRegion`'s last call registers the two land console commands through
        // `MainConsole.Instance`, as in `BuildResetWorld`.
        MainConsole.Instance = new StubConsole();
        land.AddRegion(scene);
        // `SceneBase.LandChannel` 156 is a public field and the modify body reads it
        // through `((Scene)scene).LandChannel` (1108), so the module is installed the
        // way the region's own host installs it.
        scene.LandChannel = land;
        fixture.Land = land;
        foreach (var spec in LifecycleSeeds())
        {
            var parcel = new LandObject(spec.Owner, false, scene);
            parcel.LandData.Name = spec.Name;
            parcel.LandData.GroupID = spec.Group;
            parcel.LandData.Flags = spec.Flags;
            var bitmap = new bool[4, 4];
            for (var x = spec.FirstColumn; x < spec.LastColumnExclusive; x++)
                for (var y = 0; y < 4; y++)
                    bitmap[x, y] = true;
            parcel.SetLandBitmap(bitmap);
            land.AddLandObject(parcel);
        }
        fixture.Manager.Add(scene);
        foreach (var (agent, first, last, root) in call.Seats)
        {
            var circuit = SceneHelpers.GenerateAgentData(agent);
            circuit.firstname = first;
            circuit.lastname = last;
            // The one input here the recording cannot reproduce: the helper drew a
            // fresh session id, and the close logs the seated presence's own.
            circuit.SessionID = root ? LifecycleRootSession : LifecycleChildSession;
            if (root)
            {
                var client = new KickingClient(circuit, scene);
                fixture.Clients.Add(client);
                SceneHelpers.AddScenePresence(scene, client, circuit);
            }
            else
            {
                SceneHelpers.AddChildScenePresence(scene, circuit);
            }
        }
        fixture.ObjectsBefore = ObjectGroups(scene);
        foreach (var parcel in fixture.Land.AllParcels())
            fixture.Before[parcel] = parcel.LandData;
        return fixture;
    }

    /// <summary>
    /// Installs the <c>m_application</c> the four bodies read. A real
    /// <c>SceneManager</c> holding the case's scene answers the lookup and the close,
    /// the recording <c>IEstateDataService</c> answers the estate write, and the two
    /// destructive members run the wrapper the pin runs — see <see cref="RemoveRegion"/>.
    /// Every other member throws, so an unnoticed dependency cannot pass silently.
    /// </summary>
    static void InstallRegionApplication(object plugin, RegionFixture fixture)
    {
        var application = SceneProxy.For<IOpenSimBase>((method, args) => method switch
        {
            "get_SceneManager" => fixture.Manager,
            "get_EstateDataService" => fixture.Estates,
            "RemoveRegion" => RemoveRegion(fixture, (Scene)args[0]!, (bool)args[1]!),
            "CloseRegion" => CloseRegion(fixture, (Scene)args[0]!),
            _ => throw new NotSupportedException(
                $"IOpenSimBase.{method} is not part of the region fixture"),
        });
        typeof(RemoteAdminPlugin)
            .GetField("m_application", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(plugin, application);
    }

    /// <summary>
    /// <c>OpenSimBase.RemoveRegion</c> 695-743, in the pin's order and with its early
    /// return. The region server is not on the oracle's build graph — adding it would
    /// put the whole server, its database and its grid services into a fixture build —
    /// so the wrapper's own lines run here and every call it makes runs pinned code:
    /// <c>SceneManager.TrySetCurrentScene</c>, <c>Scene.DeleteAllSceneObjects</c>
    /// 2877-2913 and <c>SceneManager.CloseScene</c> 482-488. The region-file cleanup
    /// 712-741 is the pin's own text over <c>File</c> and Nini.
    /// </summary>
    static object? RemoveRegion(RegionFixture fixture, Scene scene, bool cleanup)
    {
        var manager = fixture.Manager;
        if (CurrentSceneIs(manager, scene))
        {
            manager.TrySetCurrentScene("..");
            fixture.Application.Add("TrySetCurrentScene ..");
        }
        fixture.Application.Add($"DeleteAllSceneObjects before={ObjectGroups(scene)}");
        scene.DeleteAllSceneObjects();
        fixture.Application.Add($"DeleteAllSceneObjects after={ObjectGroups(scene)}");
        manager.CloseScene(scene);
        fixture.Application.Add($"CloseScene {scene.RegionInfo.RegionName}");
        if (!cleanup)
            return null;
        RemoveRegionFile(fixture, scene);
        return null;
    }

    /// <summary><c>OpenSimBase.CloseRegion</c> 757-769: the current-scene guard and the close.</summary>
    static object? CloseRegion(RegionFixture fixture, Scene scene)
    {
        var manager = fixture.Manager;
        if (CurrentSceneIs(manager, scene))
        {
            manager.TrySetCurrentScene("..");
            fixture.Application.Add("TrySetCurrentScene ..");
        }
        manager.CloseScene(scene);
        fixture.Application.Add($"CloseScene {scene.RegionInfo.RegionName}");
        return null;
    }

    /// <summary>Whether the manager's current scene is the one the call names.</summary>
    static bool CurrentSceneIs(SceneManager manager, Scene scene) =>
        manager.CurrentScene is { } current &&
        current.RegionInfo.RegionID == scene.RegionInfo.RegionID;

    /// <summary>
    /// The cleanup half of <c>RemoveRegion</c> 712-741: an <c>.xml</c> is deleted whole
    /// and logged, an <c>.ini</c> loses its region section and is deleted only when no
    /// section is left, and the whole branch sits in the pin's swallowing catch.
    /// </summary>
    static void RemoveRegionFile(RegionFixture fixture, Scene scene)
    {
        var path = scene.RegionInfo.RegionFile;
        if (string.IsNullOrEmpty(path))
        {
            fixture.Application.Add("region-file=<empty>");
            return;
        }
        if (path.ToLowerInvariant().EndsWith(".xml"))
        {
            File.Delete(path);
            fixture.Application.Add($"delete-region-file {Path.GetFileName(path)}");
            return;
        }
        if (!path.ToLowerInvariant().EndsWith(".ini"))
        {
            fixture.Application.Add($"region-file=<unhandled suffix {Path.GetExtension(path)}>");
            return;
        }
        try
        {
            var source = new IniConfigSource(path);
            if (source.Configs[scene.RegionInfo.RegionName] is not null)
            {
                source.Configs.Remove(scene.RegionInfo.RegionName);
                if (source.Configs.Count == 0)
                {
                    File.Delete(path);
                    fixture.Application.Add("strip-region-file deleted");
                }
                else
                {
                    source.Save(path);
                    fixture.Application.Add(
                        $"strip-region-file saved remaining={source.Configs.Count}");
                }
            }
            else
            {
                fixture.Application.Add("strip-region-file no section");
            }
        }
        catch (Exception error)
        {
            // The pin's own catch is bare (`OpenSimBase.cs` 738-740), so its
            // silence is not its reading. The exception's name and message are
            // recorded; its trace is not, because a trace carries this build's
            // line numbers and would move the recording on every edit above it.
            fixture.Application.Add(
                $"strip-region-file swallowed {error.GetType().Name}: {error.Message}");
        }
    }

    /// <summary>The scene's object-group count, or null when the closed scene refuses to answer.</summary>
    static int ObjectGroups(Scene scene)
    {
        try
        {
            return scene.GetSceneObjectGroups().Count;
        }
        catch (Exception)
        {
            return -1;
        }
    }

    /// <summary>
    /// What the world holds after the call: the scene's place in the manager, the flag
    /// <c>Scene.Close</c> 1602 sets and never clears, the presences left on it and what
    /// each seated client was sent, the parcels' flags, the estate the data service was
    /// asked to store, the object count, the region file and the application's own
    /// call trace.
    /// </summary>
    static JsonNode RegionStateNode(RegionFixture fixture)
    {
        var scene = fixture.Scene;
        var manager = fixture.Manager;
        manager.TryGetScene(scene.RegionInfo.RegionID, out var byId);
        manager.TryGetScene(scene.RegionInfo.RegionName, out var byName);
        var presences = new JsonArray();
        foreach (var agent in new[] { LifecycleRoot, LifecycleChild })
        {
            var presence = scene.GetScenePresence(agent);
            presences.Add(new JsonObject
            {
                ["agent"] = agent.ToString(),
                ["on_scene"] = presence is not null,
                ["is_child_agent"] = presence?.IsChildAgent ?? false,
            });
        }
        var file = new JsonObject { ["name"] = null, ["exists"] = false, ["text"] = null };
        if (fixture.RegionFilePath is { } path)
        {
            file["name"] = Path.GetFileName(path);
            file["exists"] = File.Exists(path);
            file["text"] = File.Exists(path) ? File.ReadAllText(path) : null;
        }
        return new JsonObject
        {
            ["in_manager_by_id"] = byId is not null,
            ["in_manager_by_name"] = byName is not null,
            ["shutting_down"] = scene.ShuttingDown,
            ["persistent"] = scene.RegionInfo.Persistent,
            ["objects_before"] = fixture.ObjectsBefore,
            ["objects_after"] = ObjectGroups(scene),
            ["presences"] = presences,
            ["kicks"] = new JsonArray(
                fixture.Clients.SelectMany(client => client.Kicks.Select(kick => (JsonNode)kick)).ToArray()),
            ["parcels"] = ParcelStates(fixture.Land, fixture.Before),
            ["public_access"] = scene.RegionInfo.EstateSettings.PublicAccess,
            ["estate_calls"] = new JsonArray(
                fixture.Estates.Calls.Select(call => (JsonNode)call).ToArray()),
            ["region_file"] = file,
            ["application"] = new JsonArray(
                fixture.Application.Select(line => (JsonNode)line).ToArray()),
        };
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
/// The fixture world: the pinned scene, the pinned land module its
/// <c>LandChannel</c> answers with, and the three seeded parcels.
/// </summary>
sealed class FixtureWorld
{
    public Scene Scene { get; init; }
    public LandManagementModule Land { get; init; }
    public List<ILandObject> Parcels { get; init; }
}

/// <summary>One seeded parcel: the fields the world gives it and the cells it covers.</summary>
sealed class ResetSeed
{
    public string Name { get; init; }
    public UUID Owner { get; init; }
    public UUID Group { get; init; }
    public string Music { get; init; }
    public uint Flags { get; init; }
    /// <summary>First four-metre cell column the parcel covers.</summary>
    public int FirstColumn { get; init; }
    /// <summary>One past the last cell column it covers.</summary>
    public int LastColumnExclusive { get; init; }
}

/// <summary>
/// One user-exists case: the request it posts and the two services the scene
/// carries. <see cref="Program.UserExistsSeeds"/> builds them.
/// </summary>
sealed class UserExistsSeed
{
    public required string Label { get; init; }

    /// <summary>
    /// The password the member carries, or null to leave the member out. The
    /// default is <c>Program</c>'s own constant, read through the type: this
    /// seed type is namespace-level, and a file that declares its types after
    /// the entry point cannot carry a namespace-level field of its own.
    /// </summary>
    public string Password { get; init; } = Program.UserExistsPassword;

    /// <summary>The members beyond the password.</summary>
    public required string Members { get; init; }

    /// <summary>The name the account service answers and the principal it gives.</summary>
    public (string First, string Last, UUID Principal)? Account { get; init; }

    /// <summary>The grid-user row that principal finds, when the case seeds one.</summary>
    public GridUserInfo Row { get; init; }

    /// <summary>True to hand the scene the pin's own connector instead of the stub.</summary>
    public bool SilentAccounts { get; init; }
}

/// <summary>
/// The minimal <c>DispatchProxy</c> the reset fixture's <c>m_application</c>
/// stands on: the members the code under test reads answer by name, everything
/// else throws, so an unnoticed dependency cannot pass silently. Not sealed —
/// <c>DispatchProxy.Create</c> generates a subclass of this type at runtime,
/// and a sealed type is refused with an <c>ArgumentException</c> on the first
/// call.
/// </summary>
public class SceneProxy : DispatchProxy
{
    private Func<string, object[], object> m_read;

    /// <summary>Builds the proxy; <paramref name="read"/> answers each member by name.</summary>
    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        var proxy = Create<T, SceneProxy>();
        ((SceneProxy)(object)proxy).m_read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => m_read(method.Name, args);
}

// ------------------------------------------------------- create-region stubs

/// <summary>
/// The log factory the create and reset cases install through
/// <c>LoggerProvider.LoggerFactory</c>. The plugin's static <c>m_log</c> is a
/// <c>DeferredLogger</c>, which rebinds whenever the factory is swapped, so
/// installing this before the cases run captures the lines the method writes
/// and nothing before. Each entry carries the level beside the text, because
/// the port answers a level of its own and the recording says which line the
/// pin wrote at which level.
/// </summary>
sealed class CapturingLoggerFactory : ILoggerFactory
{
    public List<(string Level, string Text)> Lines { get; } = new();

    public ILogger CreateLogger(string categoryName) => new CapturingLogger(this);

    public void AddProvider(ILoggerProvider provider) { }

    public void Dispose() { }
}

/// <summary>One capturing logger: every rendered line lands in the factory's list.</summary>
sealed class CapturingLogger : ILogger
{
    private readonly CapturingLoggerFactory m_factory;

    public CapturingLogger(CapturingLoggerFactory factory)
    {
        m_factory = factory;
    }

    public IDisposable BeginScope<TState>(TState state) where TState : notnull => new NoScope();

    // `LogLevel` is qualified: the referenced xmlrpc.dll carries a
    // `Nwc.XmlRpc.LogLevel` of its own, and the bare name is ambiguous between
    // the two.
    public bool IsEnabled(Microsoft.Extensions.Logging.LogLevel logLevel) => true;

    public void Log<TState>(
        Microsoft.Extensions.Logging.LogLevel logLevel,
        EventId eventId,
        TState state,
        Exception exception,
        Func<TState, Exception, string> formatter)
    {
        m_factory.Lines.Add((logLevel.ToString(), formatter(state, exception)));
    }

    private sealed class NoScope : IDisposable
    {
        public void Dispose() { }
    }
}

/// <summary>
/// The <c>IOpenSimBase</c> the create cases stand on: the four members
/// <c>XmlRpcCreateRegionMethod</c> reads answer, and every other member throws
/// <c>NotSupportedException</c>, so an unnoticed dependency cannot pass
/// silently. <c>CreateRegion</c> is the host half the method delegates: it
/// records the <c>RegionInfo</c>, builds the fixture scene the case seeds,
/// adds it to the manager as <c>OpenSimBase.CreateRegion</c> does at 540, and
/// hands it back.
/// </summary>
sealed class StubApplication : IOpenSimBase
{
    private readonly SceneManager m_manager;
    private readonly StubEstateService m_estates;
    private readonly CreateSpec m_spec;

    public StubApplication(
        IConfigSource configSource,
        SceneManager manager,
        StubEstateService estates,
        CreateSpec spec,
        string regionsDir,
        IUserAccountService accounts)
    {
        ConfigSource = configSource;
        m_manager = manager;
        m_estates = estates;
        m_spec = spec;
        RegionsDir = regionsDir;
        Accounts = accounts;
    }

    public IConfigSource ConfigSource { get; }

    public string RegionsDir { get; }

    public IUserAccountService Accounts { get; }

    public IRegistryCore ApplicationRegistry =>
        throw new NotSupportedException("IOpenSimBase.ApplicationRegistry is not part of the create fixture");

    public IEstateDataService EstateDataService => m_estates;

    public SceneManager SceneManager => m_manager;

    /// <summary>The <c>RegionInfo</c> the last <c>CreateRegion</c> received.</summary>
    public RegionInfo? Created { get; private set; }

    /// <summary>The scene the last <c>CreateRegion</c> built, or null.</summary>
    public FixtureScene? CreatedScene { get; private set; }

    public string GetVersionText() =>
        throw new NotSupportedException("IOpenSimBase.GetVersionText is not part of the create fixture");

    public void Shutdown() =>
        throw new NotSupportedException("IOpenSimBase.Shutdown is not part of the create fixture");

    public void CreateRegion(RegionInfo regionInfo, bool portadd_flag, out IScene scene)
    {
        scene = null;
        throw new NotSupportedException(
            "the three-argument CreateRegion is not the one XmlRpcCreateRegionMethod calls");
    }

    public void CreateRegion(RegionInfo regionInfo, out IScene scene)
    {
        Created = regionInfo;
        var created = new FixtureScene(regionInfo);
        // The land module the voice loop walks, as the stock config loads it.
        // AddRegion sets LandChannel and needs the console stub for its two
        // commands; nothing the method reads comes back from it.
        MainConsole.Instance ??= new StubConsole();
        var land = new LandManagementModule();
        land.AddRegion(created);
        foreach (var seed in m_spec.CreatedParcels)
        {
            var parcel = new LandObject(new UUID(seed.Owner), false, created);
            parcel.LandData.Name = seed.Name;
            parcel.LandData.Flags = seed.Flags;
            // The created region is the default 256 m, so the land map is
            // 64 x 64 at the four-metre unit; the bitmap must be that size or
            // AddLandObject logs the mismatch.
            var bitmap = new bool[created.RegionInfo.RegionSizeX / 4, created.RegionInfo.RegionSizeY / 4];
            bitmap[0, 0] = true;
            parcel.SetLandBitmap(bitmap);
            land.AddLandObject(parcel);
        }
        CreatedScene = created;
        m_manager.Add(created);
        scene = created;
    }

    public void RemoveRegion(Scene scene, bool cleanup) =>
        throw new NotSupportedException("IOpenSimBase.RemoveRegion is not part of the create fixture");

    public void CloseRegion(Scene scene) =>
        throw new NotSupportedException("IOpenSimBase.CloseRegion is not part of the create fixture");

    public bool PopulateRegionEstateInfo(RegionInfo regInfo) =>
        throw new NotSupportedException("IOpenSimBase.PopulateRegionEstateInfo is not part of the create fixture");
}

/// <summary>
/// The fixture scene: the pin's <c>Scene</c> with <c>Start</c> overridden to
/// record the call. The method's contract ends at the call, and the real
/// <c>Start</c> would start the heartbeat thread and the script pass, which
/// would outlive the case; the recording says the call happened.
/// </summary>
sealed class FixtureScene : Scene
{
    public FixtureScene(RegionInfo regionInfo)
        : base(regionInfo)
    {
    }

    public bool Started { get; private set; }

    public override void Start()
    {
        Started = true;
    }
}

/// <summary>
/// The recording <c>IEstateDataService</c>. Every call lands in the log with
/// its arguments and the answer it gave, and the answers come from the case's
/// seeded state: the name index for <c>GetEstates</c>, the id rows for
/// <c>LoadEstateSettings</c>, the region links for the same, and the
/// <c>CreateNewEstate</c> id follows <c>SQLiteEstateData.DoCreate</c>'s rule —
/// the table's maximum plus one, the floor at 100 making an empty table
/// answer 101.
/// </summary>
sealed class StubEstateService : IEstateDataService
{
    public List<string> Calls { get; } = new();

    public Dictionary<string, int[]> ByName { get; } = new(StringComparer.Ordinal);

    public Dictionary<uint, EstateSettings> ById { get; } = new();

    public Dictionary<UUID, EstateSettings> ByRegion { get; } = new();

    public bool LinkResult { get; set; } = true;

    public List<int> GetEstates(string search)
    {
        ByName.TryGetValue(search, out var ids);
        Calls.Add($"GetEstates {search} -> [{(ids is null ? "" : string.Join(", ", ids))}]");
        return ids is null ? new List<int>() : new List<int>(ids);
    }

    public EstateSettings CreateNewEstate(int estateID)
    {
        uint assigned;
        if (estateID != 0)
        {
            assigned = (uint)estateID;
        }
        else
        {
            uint max = 0;
            foreach (var id in ById.Keys)
                max = Math.Max(max, id);
            if (max < 100)
                max = 100;
            assigned = max + 1;
        }
        var settings = new EstateSettings();
        settings.EstateID = assigned;
        Calls.Add($"CreateNewEstate {estateID} -> {assigned}");
        return settings;
    }

    public List<EstateSettings> LoadEstateSettingsAll() =>
        throw new NotSupportedException("LoadEstateSettingsAll is not part of the create fixture");

    /// <summary>
    /// Set by the access-list fixture's store cases. The clear, add and remove
    /// bodies assign the estate's list and only then store it, so a store that
    /// throws leaves the scene holding a list the database never saw — the only
    /// place in those bodies where half a request leaves a change behind.
    /// </summary>
    public bool ThrowsOnStore { get; set; }

    public void StoreEstateSettings(EstateSettings es)
    {
        ById[es.EstateID] = es;
        var line =
            $"StoreEstateSettings id={es.EstateID} name={es.EstateName} owner={es.EstateOwner} public={es.PublicAccess}";
        Calls.Add(ThrowsOnStore ? line + " -> threw" : line);
        if (ThrowsOnStore)
            throw new InvalidOperationException("the estate service is unreachable");
    }

    public List<int> GetEstatesByOwner(UUID ownerID) =>
        throw new NotSupportedException("GetEstatesByOwner is not part of the create fixture");

    public List<int> GetEstatesAll() =>
        throw new NotSupportedException("GetEstatesAll is not part of the create fixture");

    public bool LinkRegion(UUID regionID, int estateID)
    {
        Calls.Add($"LinkRegion {regionID} {estateID} -> {LinkResult}");
        return LinkResult;
    }

    public List<UUID> GetRegions(int estateID) =>
        throw new NotSupportedException("GetRegions is not part of the create fixture");

    public bool DeleteEstate(int estateID) =>
        throw new NotSupportedException("DeleteEstate is not part of the create fixture");

    public EstateSettings LoadEstateSettings(UUID regionID, bool create)
    {
        ByRegion.TryGetValue(regionID, out var settings);
        settings ??= new EstateSettings();
        Calls.Add(
            $"LoadEstateSettings region={regionID} create={create} -> id={settings.EstateID} name={settings.EstateName}");
        return settings;
    }

    public EstateSettings LoadEstateSettings(int estateID)
    {
        ById.TryGetValue((uint)estateID, out var settings);
        settings ??= new EstateSettings();
        Calls.Add(
            $"LoadEstateSettings id={estateID} -> id={settings.EstateID} name={settings.EstateName} owner={settings.EstateOwner}");
        return settings;
    }
}

/// <summary>
/// The recording <c>IUserAccountService</c>: the two lookups the estate-owner
/// branch makes and the one store <c>CreateUser</c> (2582) makes answer from
/// the case's seeded state, and everything else throws, so an unnoticed
/// dependency cannot pass silently.
/// </summary>
sealed class StubAccountService : IUserAccountService
{
    /// <summary>
    /// Where the calls land. Settable so a case whose body reaches several
    /// services can hand every one of them the same list and record the order
    /// the pin made them in; <c>CreateUser</c> (2561-2629) interleaves the
    /// account, authentication, grid and inventory services, so a per-stub list
    /// concatenated after the call would report an order the pin never used.
    /// </summary>
    public List<string> Calls { get; set; } = new();

    public Dictionary<UUID, UUID> ById { get; } = new();

    public Dictionary<(string, string), UUID> ByName { get; } = new();

    /// <summary>What the next <c>StoreUserAccount</c> answers.</summary>
    public bool StoreResult { get; set; } = true;

    /// <summary>The account the last <c>StoreUserAccount</c> received, or null.</summary>
    public UserAccount Stored { get; private set; }

    /// <summary>
    /// The cells the last <c>StoreUserAccount</c> put on the wire, in ordinal
    /// name order, or null when no case reached the store. See
    /// <c>WireCells</c> for what is recorded and in what fixed form.
    /// </summary>
    public List<KeyValuePair<string, string>> StoredCells { get; private set; }

    public UserAccount GetUserAccount(UUID scopeID, UUID userID)
    {
        var found = ById.TryGetValue(userID, out var principal);
        Calls.Add($"GetUserAccount id={userID} scope={scopeID} -> {(found ? "found" : "missing")}");
        return found ? new UserAccount(principal) : null;
    }

    public UserAccount GetUserAccount(UUID scopeID, string FirstName, string LastName)
    {
        var found = ByName.TryGetValue((FirstName, LastName), out var principal);
        Calls.Add(
            $"GetUserAccount name={FirstName} {LastName} scope={scopeID} -> {(found ? "found principal " + principal : "missing")}");
        return found ? new UserAccount(principal) : null;
    }

    public UserAccount GetUserAccount(UUID scopeID, string Email) =>
        throw new NotSupportedException("the email lookup is not part of the create fixture");

    public bool SetDisplayName(UUID agentID, string displayName) =>
        throw new NotSupportedException("SetDisplayName is not part of the create fixture");

    public List<UserAccount> GetUserAccounts(UUID scopeID, string query) =>
        throw new NotSupportedException("GetUserAccounts is not part of the create fixture");

    public List<UserAccount> GetUserAccountsWhere(UUID scopeID, string where) =>
        throw new NotSupportedException("GetUserAccountsWhere is not part of the create fixture");

    public List<UserAccount> GetUserAccounts(UUID scopeID, List<string> IDs) =>
        throw new NotSupportedException("GetUserAccounts is not part of the create fixture");

    public bool StoreUserAccount(UserAccount data)
    {
        Stored = data;
        // The account's own fields, and not the password: `UserAccount` carries
        // none (IUserAccountService.cs 84-97), and the password reaches this
        // flow only through `IAuthenticationService.SetPassword`, whose stub
        // records the principal and nothing else.
        StoredCells = WireCells(data);
        // The call and its answer only. The cells it put on the wire are not
        // spelled into this line: a line is space separated, and a cell's text
        // is the account's own and is not. `CreateUserCase` writes them beside
        // the case as `account_cells`.
        Calls.Add($"StoreUserAccount -> {StoreResult}");
        return StoreResult;
    }

    /// <summary>
    /// The placeholder <c>Created</c>'s wall-clock second is recorded as.
    /// </summary>
    public const string CreatedCell = "<created>";

    /// <summary>
    /// The cells <c>UserAccountServicesConnector.StoreUserAccount</c>
    /// (UserAccountServicesConnector.cs 311-335) posts for <paramref name="data"/>:
    /// every cell of <c>data.ToKeyValuePairs()</c> the connector does not skip,
    /// each as the <c>kvp.Value.ToString()</c> of 328. A null value is skipped
    /// with the connector's own debug log and never posted (323-327), so a fresh
    /// account's <c>UserTitle</c>, <c>UserCountry</c> and <c>DisplayName</c> —
    /// the three field defaults that are null (IUserAccountService.cs 91, 92, 99) —
    /// are absent, and <c>Email</c> is absent exactly when the request's
    /// <c>user_email</c> was nil. The connector's three protocol fields
    /// (315-317) are the envelope every service call here carries and are not
    /// account cells; the replay names them as such.
    ///
    /// <para>
    /// Two cells are recorded in a fixed form rather than as drawn.
    /// <c>Created</c> is the wall-clock second <c>Util.UnixTimeSinceEpoch()</c>
    /// (Util.cs 1143-1147) sets at the overload <c>CreateUser</c> 2573 uses, and
    /// is spelled <see cref="CreatedCell"/>: recording the drawn second would
    /// put a timestamp into the file and normalizing it would put a number the
    /// pin never chose there instead, while the cell's name and its presence on
    /// the wire are pin facts and are recorded. <c>ServiceURLs</c> keeps the
    /// pin's own <c>key*value;</c> spelling with its entries re-ordered into
    /// ordinal key order, a <c>Dictionary&lt;string, object&gt;</c> of strings
    /// enumerating in a per-process order as the reply's own <c>Hashtable</c>
    /// does.
    /// </para>
    /// </summary>
    static List<KeyValuePair<string, string>> WireCells(UserAccount data)
    {
        var cells = new List<KeyValuePair<string, string>>();
        foreach (var kvp in data.ToKeyValuePairs())
        {
            if (kvp.Value is null)
                continue;
            var value = kvp.Value.ToString();
            if (kvp.Key == "Created")
                value = CreatedCell;
            else if (kvp.Key == "ServiceURLs")
                value = ServiceUrlsCell(value);
            cells.Add(new KeyValuePair<string, string>(kvp.Key, value));
        }
        cells.Sort((left, right) => string.CompareOrdinal(left.Key, right.Key));
        return cells;
    }

    /// <summary>
    /// The <c>ServiceURLs</c> cell's entries — the pin writes each as
    /// <c>key*value;</c>, the value empty when its dictionary held none
    /// (IUserAccountService.cs 189-194) — re-ordered into ordinal key order, so
    /// the file is stable between runs while the spelling the cell witnesses,
    /// the <c>*</c> and the <c>;</c>, stays the pin's. An entry carrying other
    /// than exactly one <c>*</c> is not a cell the pin writes and throws.
    /// </summary>
    static string ServiceUrlsCell(string cell)
    {
        var entries = cell
            .Split(';', StringSplitOptions.RemoveEmptyEntries)
            .Select(entry =>
            {
                var parts = entry.Split('*');
                if (parts.Length != 2)
                    throw new InvalidOperationException(
                        $"a ServiceURLs entry the pin does not spell: {entry}");
                return parts;
            })
            .OrderBy(parts => parts[0], StringComparer.Ordinal)
            .Select(parts => parts[0] + "*" + parts[1] + ";");
        return string.Concat(entries);
    }

    public void InvalidateCache(UUID userID) =>
        throw new NotSupportedException("InvalidateCache is not part of the create fixture");
}

/// <summary>
/// The recording <c>IUserAccountService</c> the access-list cases stand on
/// (Q698): the three lookups <c>XmlRpcAccessListAdd</c> 2022,
/// <c>XmlRpcAccessListRemove</c> 2072 and <c>XmlRpcAccessListList</c> 2116 make
/// answer from the case's seeded rows, and the by-id one carries the two name
/// halves because the list body writes
/// <c>account.FirstName + " " + account.LastName</c> (2119) into its reply.
/// Every other member throws, so an unnoticed dependency cannot pass silently.
/// The one case whose account service does not answer swaps this stub for the
/// pin's own connector, as <see cref="AclSeed.SilentAccounts"/> says; the store's
/// throw is on <see cref="StubEstateService"/>.
///
/// <para>
/// Not the create and user-exists fixtures' own <see cref="StubAccountService"/>,
/// which answers a principal and no name: giving that stub a name would change
/// what two recordings already on disk answer, and the access-list rows need the
/// name on the wire.
/// </para>
/// </summary>
sealed class AclAccountService : IUserAccountService
{
    public List<string> Calls { get; } = new();

    public Dictionary<(string First, string Last), UUID> ByName { get; } = new();

    public Dictionary<UUID, (string First, string Last)> ById { get; } = new();

    public UserAccount GetUserAccount(UUID scopeID, UUID userID)
    {
        var found = ById.TryGetValue(userID, out var name);
        Calls.Add($"GetUserAccount id={userID} scope={scopeID} -> {(found ? "found" : "missing")}");
        return found ? Account(userID, name.First, name.Last) : null;
    }

    public UserAccount GetUserAccount(UUID scopeID, string FirstName, string LastName)
    {
        var found = ByName.TryGetValue((FirstName, LastName), out var principal);
        Calls.Add(
            $"GetUserAccount name={FirstName} {LastName} scope={scopeID} -> "
            + (found ? "found principal " + principal : "missing"));
        return found ? Account(principal, FirstName, LastName) : null;
    }

    public UserAccount GetUserAccount(UUID scopeID, string Email) =>
        throw new NotSupportedException("the email lookup is not part of the access-list fixture");

    public bool SetDisplayName(UUID agentID, string displayName) =>
        throw new NotSupportedException("SetDisplayName is not part of the access-list fixture");

    public List<UserAccount> GetUserAccounts(UUID scopeID, string query) =>
        throw new NotSupportedException("GetUserAccounts is not part of the access-list fixture");

    public List<UserAccount> GetUserAccountsWhere(UUID scopeID, string where) =>
        throw new NotSupportedException("GetUserAccountsWhere is not part of the access-list fixture");

    public List<UserAccount> GetUserAccounts(UUID scopeID, List<string> IDs) =>
        throw new NotSupportedException("GetUserAccounts is not part of the access-list fixture");

    public bool StoreUserAccount(UserAccount data) =>
        throw new NotSupportedException("StoreUserAccount is not part of the access-list fixture");

    public void InvalidateCache(UUID userID) =>
        throw new NotSupportedException("InvalidateCache is not part of the access-list fixture");

    /// <summary>
    /// One account carrying its principal and its two name halves. The pin's own
    /// service answers a row it read from the database, and
    /// <c>XmlRpcAccessListList</c> 2119 reads both halves off it.
    /// </summary>
    static UserAccount Account(UUID principal, string first, string last) =>
        new(principal) { FirstName = first, LastName = last };
}

/// <summary>
/// The recording <c>ISearchModule</c> (Q698): <c>XmlRpcRefreshSearch</c> 2322
/// asks the scene for one and calls <c>Refresh()</c> at 2325 when it finds one,
/// and the interface carries that single member, so the stub counts the calls
/// and nothing else. A scene the case registered none on answers
/// <c>success</c> false at 2330.
/// </summary>
sealed class AclSearchModule : ISearchModule
{
    public int Refreshes { get; private set; }

    public void Refresh() => Refreshes++;
}

/// <summary>
/// The recording <c>IGridUserService</c>: the one lookup
/// <c>XmlRpcUserExistsMethod</c> makes (1291) answers from the case's seeded
/// rows, the one write <c>CreateUser</c> makes (2606) answers from the case's
/// own flag, and every other member throws, so an unnoticed dependency cannot
/// pass silently. <c>GetGridUserInfo(string)</c> hands back the row the case
/// seeded and records the call; the wire cell that row would carry is
/// <see cref="LoginCell"/>, which is what the fixture records beside each case.
/// </summary>
sealed class StubGridUserService : IGridUserService
{
    /// <summary>Where the calls land; see <see cref="StubAccountService.Calls"/>.</summary>
    public List<string> Calls { get; set; } = new();

    public Dictionary<string, GridUserInfo> ById { get; } = new(StringComparer.Ordinal);

    /// <summary>What the next <c>SetHome</c> answers.</summary>
    public bool HomeResult { get; set; } = true;

    /// <summary>
    /// The cell the pinned wire carries for a row:
    /// <c>GridUserInfo.ToKeyValuePairs</c>'s <c>Login</c> (IGridUserService.cs
    /// 95), a <c>DateTime.ToString()</c> under the running culture and not an
    /// integer. <c>GridUserServicesConnector.Create</c> hands that dictionary to
    /// <c>new GridUserInfo(kvp)</c>, which reads the cell back with
    /// <c>DateTime.TryParse</c> (72-73) — D37's two spellings.
    /// </summary>
    public static string LoginCell(GridUserInfo info) => info.ToKeyValuePairs()["Login"].ToString();

    public GridUserInfo LoggedIn(string userID) =>
        throw new NotSupportedException("LoggedIn is not part of the user-exists fixture");

    public bool LoggedOut(string userID, UUID sessionID, UUID regionID, Vector3 lastPosition, Vector3 lastLookAt) =>
        throw new NotSupportedException("LoggedOut is not part of the user-exists fixture");

    public bool LoggedOutRegion(UUID regionID) =>
        throw new NotSupportedException("LoggedOutRegion is not part of the user-exists fixture");

    public bool SetHome(string userID, UUID homeID, Vector3 homePosition, Vector3 homeLookAt)
    {
        // `CreateUser` 2606-2609 passes the principal's text form, the region id
        // it resolved and the two fixed vectors, and warns when this answers
        // false. All four are recorded; none of them is a secret.
        Calls.Add(
            $"SetHome userID={userID} home={homeID} "
            + $"position=({Text(homePosition.X)}, {Text(homePosition.Y)}, {Text(homePosition.Z)}) "
            + $"lookAt=({Text(homeLookAt.X)}, {Text(homeLookAt.Y)}, {Text(homeLookAt.Z)}) "
            + $"-> {HomeResult}");
        return HomeResult;
    }

    /// <summary>
    /// One coordinate as the invariant culture's shortest round trip, the
    /// spelling <see cref="RecordingTransfer"/> gives the teleport cases for the
    /// same reason: the fixture's bytes must not move with the host's culture.
    /// </summary>
    static string Text(float value) => value.ToString(CultureInfo.InvariantCulture);

    public bool SetLastPosition(string userID, UUID sessionID, UUID regionID, Vector3 lastPosition, Vector3 lastLookAt) =>
        throw new NotSupportedException("SetLastPosition is not part of the user-exists fixture");

    public GridUserInfo GetGridUserInfo(string userID)
    {
        var found = ById.TryGetValue(userID, out var info);
        Calls.Add(
            $"GetGridUserInfo id={userID} -> {(found ? "row, Login cell " + LoginCell(info) : "missing")}");
        return found ? info : null;
    }

    public GridUserInfo[] GetGridUserInfo(string[] userID) =>
        throw new NotSupportedException("the array lookup is not part of the user-exists fixture");
}

/// <summary>
/// The minimal <c>ICommands</c> the console stub carries: the land module's
/// <c>AddRegion</c> registers its two commands through the console and nothing
/// the fixture reads reads them back, so every member is a no-op or a default.
/// </summary>
sealed class StubCommands : ICommands
{
    public void FromXml(XmlElement root, CommandDelegate fn) => throw new NotSupportedException("the fixture never reads command XML");
    public List<string> GetHelp(string[] cmd) => new();
    public void AddCommand(string module, bool shared, string command, string help, string longhelp, CommandDelegate fn) { }
    public void AddCommand(string module, bool shared, string command, string help, string longhelp, string descriptivehelp, CommandDelegate fn) { }
    public bool HasCommand(string command) => false;
    public string[] FindNextOption(string[] command, bool term) => new string[0];
    public string[] Resolve(string[] command) => command;
    public XmlElement GetXml(XmlDocument doc) => throw new NotSupportedException("the fixture never writes command XML");
}

/// <summary>The <c>ICommandConsole</c> half of the console stub.</summary>
sealed class StubConsole : ICommandConsole
{
    private readonly StubCommands m_commands = new();

    public event OnOutputDelegate OnOutput;
    public ICommands Commands => m_commands;
    public string DefaultPrompt { get; set; } = "> ";
    public IScene ConsoleScene { get; set; }
    public void Output(string format) { }
    public void Output(string format, params object[] components) { }
    public string Prompt(string p) => "";
    public string Prompt(string p, string def) => def;
    public string Prompt(string p, List<char> excludedCharacters) => "";
    public string Prompt(string p, string def, List<char> excludedCharacters, bool echo = true) => def;
    public string Prompt(string prompt, string defaultresponse, List<string> options) => defaultresponse;
    public void Prompt() { }
    public void RunCommand(string cmd) { }
    public string ReadLine(string p, bool isCommand, bool e) => "";
    public void WriteLine(string s) { }
    public void ReadConfig(IConfigSource configSource) { }
    public void SetCntrCHandler(OnCntrCCelegate handler) { }
}
/// <summary>
/// The <c>IOpenSimBase</c> the P5.75b, P5.76 and P5.77b bodies read (Q691,
/// Q693, Q698). <c>SceneManager</c> is reached by all of them — the root lookups
/// at <c>SceneManager.cs</c> 469-480 and 505-517, the scene walk at 519-524
/// behind the two broadcast bodies, the reload walk at 2136-2138 and
/// <c>GetSceneFromRegionParams</c> 2475-2505, which the agent list reads too —
/// and <c>EstateDataService</c> by the create cases' host and, since Q698, by
/// <c>XmlRpcEstateReload</c> and by the three list bodies' store at 1994, 2040
/// and 2089. Every other member throws, and a body that reached one is recorded
/// as a failure rather than guessed at. The plugin's own constructor needs a
/// whole application and binds an HTTP server; none of these bodies reaches that
/// half, and the version body answers the <c>m_openSimVersion</c> field
/// <c>Initialise</c> set from <c>openSim.GetVersionText()</c> (86) rather than
/// calling through this interface.
///
/// <para>
/// <paramref name="estate"/> is the second primary-constructor parameter Q698
/// added, and it defaults to null so both call sites written before this row
/// answer as they did: <c>MessagePlugin</c> and <c>AgentPlugin</c> pass no
/// service and reach no estate member. <see cref="EstateDataService"/> is the
/// one member that answers the null rather than throwing, so the acl case that
/// gives none records the null reference the pin throws for a null service.
/// </para>
/// </summary>
sealed class FixtureApplication(SceneManager manager, IEstateDataService estate = null) : IOpenSimBase
{
    public IConfigSource ConfigSource => throw new NotSupportedException();
    public IRegistryCore ApplicationRegistry => throw new NotSupportedException();

    /// The estate service, or null when the case gave none.
    public IEstateDataService EstateDataService => estate;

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
/// <c>Scene.RequestTeleportLocation</c> 5418 reaches a module and the resolved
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
