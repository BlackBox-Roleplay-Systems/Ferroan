// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// url.txt: P4.F3.9's URL-call recording (Q373): the four ll* URL calls
// (llGetFreeURLs, llRequestURL, llRequestSecureURL and llReleaseURL) in one
// script over six sections, each a fresh harness and a fresh module state — no
// module at all, the module disabled with [Network] missing and with the host
// name unset, enabled with localhost and both listeners, at the cap of one
// URL, and enabled without the https listener. Every section records the free
// count before and after the two requests and an unknown release, the key each
// request returned, and each http_request event's three arguments as the
// script said them. The tool checks the keys, the grant URLs and the denial
// bodies against the values the pin really produced, then writes the random
// keys and the two ports as tokens, so the recording reproduces. url.lsl is
// the script; url.sha256 is the SHA-256 of url.txt alone, which the tool
// writes for every set (Q432). The Rust compare in
// crates/ferroan-region/tests/url_calls.rs replays every section through the
// region's URL host bridge, and crates/ferroan-scripting/tests/url_bounds.rs
// presses the queue depth, the answer caps, the state change's clear and the
// release argument with a bridge host of the test's choosing.

using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.Scripting.LSLHttp;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class UrlSet : RecordingSet
    {
        public override string Name => "url";

        public override string Record(string revision, bool yengine) => RunUrl(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("url.lsl", UrlScript) };
    }
    // ── The URL calls (P4.F3.9, Q373) ─────────────────────────────────────────

    /// <summary>
    /// The one script the six URL sections rez. state_entry reads the free
    /// count, makes both requests and reads the count twice more around an
    /// unknown release; the http_request handler records each event's three
    /// arguments and, on a grant, releases the posted URL twice and reads the
    /// free count after each release. The free counts, the keys and the event
    /// bodies the script says are the recorded evidence; the tool checks them
    /// against the values the pin really produced before it normalizes the
    /// random ones.
    /// </summary>
    private const string UrlScript =
        "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"free0 \" + (string)llGetFreeURLs());\n"
        + "        key k1 = llRequestURL();\n"
        + "        llSay(0, \"req \" + (string)k1);\n"
        + "        key k2 = llRequestSecureURL();\n"
        + "        llSay(0, \"sec \" + (string)k2);\n"
        + "        llSay(0, \"free1 \" + (string)llGetFreeURLs());\n"
        + "        llReleaseURL(\"http://localhost:9/lslhttp/00000000-0000-0000-0000-000000000000/\");\n"
        + "        llSay(0, \"free2 \" + (string)llGetFreeURLs());\n"
        + "    }\n"
        + "    http_request(key id, string status, string body)\n"
        + "    {\n"
        + "        llSay(0, \"event \" + status + \" \" + (string)id + \" [\" + body + \"]\");\n"
        + "        if (status == \"URL_REQUEST_GRANTED\")\n"
        + "        {\n"
        + "            llReleaseURL(body);\n"
        + "            llSay(0, \"released \" + body + \" free \" + (string)llGetFreeURLs());\n"
        + "            llReleaseURL(body);\n"
        + "            llSay(0, \"released-again \" + body + \" free \" + (string)llGetFreeURLs());\n"
        + "        }\n"
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The two ports the enabled-family sections name. The recording never
    /// starts a listener - a section hands the module an unstarted
    /// BaseHttpServer, whose port is the number the URL text carries - so
    /// these bind nothing, collide with nothing and are replaced by tokens in
    /// the recording; no probe is needed.
    /// </summary>
    private const int UrlHttpPort = 43731;
    private const int UrlHttpsPort = 43732;

    // The pin's own literals, quoted here only to be checked against what the
    // module posts (UrlModule.cs 127, 134, 141, 237 and 310).
    private const string UrlNetworkMissingError = "[Network] configuration missing, HTTP listener for LSL disabled";
    private const string UrlHostUnsetError = "ExternalHostNameForLSL not defined in configuration, HTTP listener for LSL disabled";
    private const string UrlTooManyError = "Too many URLs already open";

    /// <summary>
    /// The pin's UrlModule with its two server fields open to the recorder
    /// (UrlModule.cs 88-89, protected) and its enabled flag, error string and
    /// server ports readable. A section hands it servers it built itself - an
    /// unstarted BaseHttpServer on the section's port - before
    /// SetupSceneModules runs the module's own Initialise and AddRegion:
    /// AddRegion then skips MainServer's real listener (UrlModule.cs 181-186,
    /// which would bind a socket and start threads the recording never uses),
    /// and everything the recording reads - the URL text, the free counts,
    /// the denials, the poll handler add and remove - runs the pin's code.
    /// </summary>
    private sealed class RecordingUrlModule : UrlModule
    {
        public RecordingUrlModule(IHttpServer http, IHttpServer https)
        {
            m_HttpServer = http;
            m_HttpsServer = https;
        }

        public bool Enabled => m_enabled;
        public string Error => m_ErrorStr;
        public uint? HttpPort => m_HttpServer?.Port;
        public uint? HttpsPort => m_HttpsServer?.Port;
    }

    /// <summary>
    /// What one section expects: the three free counts the script reads, the
    /// say total, and the section's own events in delivery order. The tap's
    /// state_entry line is the one event every section has besides these.
    /// </summary>
    private sealed record UrlPlan(int Free0, int Free1, int Free2, int Says, UrlEvent[] Events);

    /// <summary>
    /// One http_request event: a grant - its scheme, and the free count after
    /// each of the handler's two releases of the posted URL - or a denial with
    /// the exact body the pin posts.
    /// </summary>
    private sealed record UrlEvent(bool Granted, bool Secure, string DeniedBody, int FreeAfterRelease, int FreeAfterReleaseAgain);

    /// <summary>
    /// The six URL sections, each on a fresh harness: no module at all, the
    /// module disabled with [Network] missing and with the host name unset,
    /// the module enabled with localhost and both listeners, at the cap, and
    /// enabled without the https listener. The free count with no module is
    /// the engine's own 0 (LSLSystemAPI.cs 15419-15421), not the module's.
    /// </summary>
    private static string RunUrl(string revision, bool yengine)
    {
        Section[] sections =
        {
            UrlNoModuleSection(yengine),
            UrlNetworkMissingSection(yengine),
            UrlHostUnsetSection(yengine),
            UrlEnabledSection(yengine),
            UrlAtCapSection(yengine),
            UrlSecureOffSection(yengine),
        };
        string engine = sections[0].Engine;
        foreach (Section section in sections)
            RequireUrl(section.Engine == engine, "all", "the url sections ran on different engines");
        RequireUrl(engine == "InWorldz.Phlox", "all", "the url run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(UrlScript))));
        foreach (Section section in sections) sb.Append(section.Body);
        return sb.ToString();
    }

    private static Section UrlNoModuleSection(bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        return new Section(h.Engine.Name, RunUrlSection(h, "no-module", null,
            new UrlPlan(0, 0, 0, 5, Array.Empty<UrlEvent>())));
    }

    private static Section UrlNetworkMissingSection(bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        var module = new RecordingUrlModule(null, null);
        string body = RunUrlSection(h, "network-missing", module,
            new UrlPlan(0, 0, 0, 7, new[]
            {
                new UrlEvent(false, false, UrlNetworkMissingError, 0, 0),
                new UrlEvent(false, false, UrlNetworkMissingError, 0, 0),
            }));
        RequireUrlModuleDisabled(module, UrlNetworkMissingError, "network-missing");
        return new Section(h.Engine.Name, body);
    }

    private static Section UrlHostUnsetSection(bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Network"), withYEngine: yengine);
        RequireEngines(h, yengine);
        var module = new RecordingUrlModule(null, null);
        string body = RunUrlSection(h, "host-unset", module,
            new UrlPlan(0, 0, 0, 7, new[]
            {
                new UrlEvent(false, false, UrlHostUnsetError, 0, 0),
                new UrlEvent(false, false, UrlHostUnsetError, 0, 0),
            }));
        RequireUrlModuleDisabled(module, UrlHostUnsetError, "host-unset");
        return new Section(h.Engine.Name, body);
    }

    private static Section UrlEnabledSection(bool yengine)
    {
        using var h = new SchedulerHarness(UrlConfig(true, 1000), withYEngine: yengine);
        RequireEngines(h, yengine);
        var module = new RecordingUrlModule(new BaseHttpServer(UrlHttpPort), new BaseHttpServer(UrlHttpsPort));
        string body = RunUrlSection(h, "enabled", module,
            new UrlPlan(1000, 998, 998, 11, new[]
            {
                new UrlEvent(true, false, null, 999, 999),
                new UrlEvent(true, true, null, 1000, 1000),
            }));
        RequireUrlModule(module, true, 1000, "enabled");
        return new Section(h.Engine.Name, body);
    }

    private static Section UrlAtCapSection(bool yengine)
    {
        using var h = new SchedulerHarness(UrlConfig(true, 1), withYEngine: yengine);
        RequireEngines(h, yengine);
        var module = new RecordingUrlModule(new BaseHttpServer(UrlHttpPort), new BaseHttpServer(UrlHttpsPort));
        string body = RunUrlSection(h, "at-cap", module,
            new UrlPlan(1, 0, 0, 9, new[]
            {
                new UrlEvent(true, false, null, 1, 1),
                new UrlEvent(false, false, UrlTooManyError, 0, 0),
            }));
        RequireUrlModule(module, true, 1, "at-cap");
        return new Section(h.Engine.Name, body);
    }

    private static Section UrlSecureOffSection(bool yengine)
    {
        using var h = new SchedulerHarness(UrlConfig(false, 1000), withYEngine: yengine);
        RequireEngines(h, yengine);
        var module = new RecordingUrlModule(new BaseHttpServer(UrlHttpPort), null);
        string body = RunUrlSection(h, "secure-off", module,
            new UrlPlan(1000, 999, 999, 9, new[]
            {
                new UrlEvent(true, false, null, 1000, 1000),
                new UrlEvent(false, false, "", 0, 0),
            }));
        // The section records no https listener: the module holds no https
        // server, and the secure request denies with the empty body.
        RequireUrlModule(module, false, 1000, "secure-off");
        return new Section(h.Engine.Name, body);
    }

    /// <summary>The [Network] and [LL-Functions] sections the enabled-family
    /// sections name: the host localhost, the run's two ports, https on or
    /// off, and the total the module reads.</summary>
    private static Action<IConfigSource> UrlConfig(bool https, int total) => cfg =>
    {
        var network = cfg.AddConfig("Network");
        network.Set("ExternalHostNameForLSL", "localhost");
        network.Set("http_listener_port", UrlHttpPort.ToString(CultureInfo.InvariantCulture));
        network.Set("https_listener", https ? "true" : "false");
        if (https)
            network.Set("https_port", UrlHttpsPort.ToString(CultureInfo.InvariantCulture));
        cfg.AddConfig("LL-Functions").Set("max_external_urls_per_simulator", total.ToString(CultureInfo.InvariantCulture));
    };

    /// <summary>
    /// One section on a live harness: the module registered when the section
    /// has one, the one script rez'd into a fresh prim, pumped to its end.
    /// The common shape is checked here - the five state_entry lines in
    /// order, every event ran, the empty queue and the waiting run state -
    /// and each event line against the plan, with the grant URL built from
    /// the key and port the pin really used, so a wrong URL, a swapped pair
    /// or a dropped event fails the run instead of recording. The body then
    /// carries the normalized text.
    /// </summary>
    private static string RunUrlSection(SchedulerHarness h, string name, RecordingUrlModule module, UrlPlan plan)
    {
        if (module != null)
            SceneHelpers.SetupSceneModules(h.Scene, h.Config, module);

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        UUID item = h.RezScriptInto(part, UrlScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => ScriptLines(h).Length >= plan.Says && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the url section " + name + " did not finish: " + h.Diagnose(item));
        // A fixed window after it, as the default run takes, so nothing later is left out.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        RequireUrl(h.RunStateOf(item) == "Waiting", name, "the script is " + h.RunStateOf(item));

        string[] said = ScriptLines(h);
        RequireUrl(said.Length == plan.Says, name, "the script said " + said.Length + " lines, not " + plan.Says);
        RequireUrl(h.SaidOn.All(s => s.Channel == 0), name, "a line was said off channel 0");
        string[] log = tap.Log.ToArray();
        // The tap saw the rez's state_entry plus the section's own events.
        RequireUrl(log.Length == plan.Events.Length + 1, name,
            "the tap saw " + log.Length + " events, not " + (plan.Events.Length + 1));
        RequireUrl(log.All(e => e.EndsWith(" ran", StringComparison.Ordinal)), name,
            "an event was dropped: " + string.Join(", ", log));
        RequireUrl(tap.Queue().Count == 0, name, "the script is left with " + tap.Queue().Count + " queued events");

        RequireUrl(said[0] == "free0 " + plan.Free0.ToString(CultureInfo.InvariantCulture), name,
            "the first free count is \"" + said[0] + "\"");
        string k1 = UrlKeyOf(said[1], "req ", name);
        string k2 = UrlKeyOf(said[2], "sec ", name);
        RequireUrl(said[3] == "free1 " + plan.Free1.ToString(CultureInfo.InvariantCulture), name,
            "the second free count is \"" + said[3] + "\"");
        RequireUrl(said[4] == "free2 " + plan.Free2.ToString(CultureInfo.InvariantCulture), name,
            "the third free count is \"" + said[4] + "\"");

        int cursor = 5;
        for (int i = 0; i < plan.Events.Length; i++)
        {
            UrlEvent e = plan.Events[i];
            RequireUrl(cursor < said.Length, name, "the script ran out of lines at event " + i);
            // The requests post in order, so event i belongs to request i.
            string key = i == 0 ? k1 : k2;
            string body = e.Granted
                ? (e.Secure
                    ? "https://localhost:" + UrlHttpsPort.ToString(CultureInfo.InvariantCulture) + "/lslhttps/" + key + "/"
                    : "http://localhost:" + UrlHttpPort.ToString(CultureInfo.InvariantCulture) + "/lslhttp/" + key + "/")
                : e.DeniedBody;
            string status = e.Granted ? "URL_REQUEST_GRANTED" : "URL_REQUEST_DENIED";
            RequireUrl(said[cursor] == "event " + status + " " + key + " [" + body + "]",
                name, "event line " + i + " is \"" + said[cursor] + "\"");
            cursor++;
            if (e.Granted)
            {
                RequireUrl(cursor < said.Length, name, "the grant at event " + i + " left no release line");
                RequireUrl(said[cursor] == "released " + body + " free " + e.FreeAfterRelease.ToString(CultureInfo.InvariantCulture),
                    name, "the release line is \"" + said[cursor] + "\"");
                cursor++;
                RequireUrl(cursor < said.Length, name, "the grant at event " + i + " left no second release line");
                RequireUrl(said[cursor] == "released-again " + body + " free " + e.FreeAfterReleaseAgain.ToString(CultureInfo.InvariantCulture),
                    name, "the second release line is \"" + said[cursor] + "\"");
                cursor++;
            }
        }
        RequireUrl(cursor == said.Length, name, (said.Length - cursor) + " recorded lines are unaccounted for");

        var sb = new StringBuilder();
        Line(sb, "section " + name);
        Line(sb, UrlModuleLine(module));
        foreach (string e in log) Line(sb, "event " + e);
        foreach (string s in said) Line(sb, "said " + NormalizeUrlText(s, k1, k2, module != null));
        Line(sb, "queue " + tap.Queue().Count);
        Line(sb, "runstate " + h.RunStateOf(item));
        return sb.ToString();
    }

    /// <summary>The module line of a section, from the module's own observed
    /// state: absent, disabled with its total, or enabled with the host, the
    /// listener ports it holds and the total it reads.</summary>
    private static string UrlModuleLine(RecordingUrlModule module)
    {
        if (module == null) return "module absent";
        if (!module.Enabled)
            return "module disabled host - total " + module.TotalUrls.ToString(CultureInfo.InvariantCulture);
        string line = "module enabled host " + module.ExternalHostNameForLSL + " http <http-port>";
        if (module.HttpsPort != null) line += " https <https-port>";
        return line + " total " + module.TotalUrls.ToString(CultureInfo.InvariantCulture);
    }

    /// <summary>
    /// The recorded text with the values that do not reproduce replaced by
    /// tokens: the two random keys the module drew become &lt;code1&gt; and
    /// &lt;code2&gt; in the order the script first said them, and the two
    /// ports become their tokens. The no-module section keeps its literal
    /// NULL_KEY - that constant is the evidence there, not a random draw -
    /// and every check above ran on the real values before this ran.
    /// </summary>
    private static string NormalizeUrlText(string text, string k1, string k2, bool withModule)
    {
        if (withModule)
            text = text.Replace(k1, "<code1>").Replace(k2, "<code2>");
        return text
            .Replace("localhost:" + UrlHttpPort.ToString(CultureInfo.InvariantCulture) + "/", "localhost:<http-port>/")
            .Replace("localhost:" + UrlHttpsPort.ToString(CultureInfo.InvariantCulture) + "/", "localhost:<https-port>/");
    }

    private static string UrlKeyOf(string line, string prefix, string section)
    {
        RequireUrl(line.StartsWith(prefix, StringComparison.Ordinal), section,
            "the line \"" + line + "\" is not a " + prefix.TrimEnd() + " line");
        string key = line[prefix.Length..];
        RequireUrl(Guid.TryParse(key, out _), section, "the key \"" + key + "\" is not a key");
        return key;
    }

    private static void RequireUrlModule(RecordingUrlModule module, bool https, int total, string section)
    {
        RequireUrl(module.Enabled, section, "the module is not enabled");
        RequireUrl(module.Error == "", section, "the module error is \"" + module.Error + "\"");
        RequireUrl(module.TotalUrls == total, section, "the module total is " + module.TotalUrls);
        RequireUrl(module.ExternalHostNameForLSL == "localhost", section,
            "the module host is \"" + module.ExternalHostNameForLSL + "\"");
        RequireUrl(module.HttpPort == (uint)UrlHttpPort, section, "the module http port is " + module.HttpPort);
        RequireUrl(module.HttpsPort == (https ? (uint?)UrlHttpsPort : null), section,
            "the module https port is " + module.HttpsPort);
    }

    private static void RequireUrlModuleDisabled(RecordingUrlModule module, string error, string section)
    {
        RequireUrl(!module.Enabled, section, "the module is enabled");
        RequireUrl(module.Error == error, section, "the module error is \"" + module.Error + "\"");
        RequireUrl(module.TotalUrls == 0, section, "the module total is " + module.TotalUrls);
        RequireUrl(module.ExternalHostNameForLSL == null, section,
            "the module host is \"" + module.ExternalHostNameForLSL + "\"");
        RequireUrl(module.HttpPort == null && module.HttpsPort == null, section, "the module built a server");
    }

    private static void RequireUrl(bool ok, string section, string problem)
    {
        if (!ok) throw new InvalidOperationException("script oracle url section " + section + ": " + problem);
    }
}
