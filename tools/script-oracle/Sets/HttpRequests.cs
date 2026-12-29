// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// http-requests.txt: Q372's llHTTPRequest recording (the P4.F3.8 row). Nine
// sections, one harness each, over the pin's real HttpRequestModule and a raw
// loopback HTTP server in the shape the pin's own HTTP tests run (the module's
// filter refuses 127.0.0.1 by default — OutboundUrlFilter.cs 135-136's blacklist
// covers it — and the pin's Rig allows its listener through an
// OutboundDisallowForUserScriptsExcept line, PhloxHttpHeaderTests.cs 122-133;
// this set does the same). What the sections carry:
//
//   normal     one POST through the whole path — the option loop's method,
//              media type, custom header and pragma options, the nine
//              X-SecondLife-* headers as the server saw them (simulator values
//              winning over a forged x-secondlife custom header, the owner name
//              empty with no account service behind it, OwnerNameLookup,
//              LSLSystemAPI.cs 15330-15335), the response event's four
//              arguments (the id matching the returned key, the empty metadata
//              list, the body with its \r removed, HttpRequestModule.cs 672-680)
//              and the body's length.
//   refusals   the five refusals that never reach the wire: the odd options
//              list, the float flag, the valueless custom header, the
//              Content-Type custom header's runtime error, and the outbound
//              filter's refusal (the lowercase-r "llHttpRequest" text, the 1 s
//              sleep, the empty string). Each shout's exact text rides an
//              `error` line.
//   headers    the custom-header rules the server can see: a kept header, a
//              duplicate merged with ", " under one spelling, the dropped
//              x-secondlife / bad-token / non-fatal-forbidden headers, the
//              ninth header's excess error with the request still sent carrying
//              eight, and the two empty-string refusals (the proxy- prefix and
//              the 253-unit name+value cut), each with its shout.
//   mimetype   the media-type gate: a bare word refused (the shout, the empty
//              string, the 1 s sleep), a valid one sent, and the no-body
//              request that carries no Content-Type line at all (the content
//              headers ride datalen > 0, HttpRequestModule.cs 631-637).
//   bodylen    the response read cap: a 3000-byte response read as 2048 by
//              default, as all 3000 with HTTP_BODY_MAXLENGTH 5000, and as 64
//              with HTTP_BODY_MAXLENGTH 10 clamped up (HttpRequestModule.cs
//              386-395, 668-670). The three requests chain through the
//              response handler, so their completion order is the script's.
//   failure    a port nothing listens on: the connect fails, the module shapes
//              the completion as 499 with the exception's message as the body
//              (HttpRequestModule.cs 684-692, 764-771) and the response event
//              still arrives. Only the status is recorded: the message text is
//              .NET's own and not run-invariant.
//   redirect   the redirect machine (HttpRequestModule.cs 697-762): a 302
//              followed to a 200, a self-loop refused at the tenth hop with
//              the module's own text, a 302 with no location and a 302 to a
//              blacklisted address refused the same way, each text recorded.
//   cap        the per-object in-flight cap (the plugin's 10,
//              AsyncCommand/Plugins/HttpRequest.cs 172): ten requests to a
//              server that holds every response, the eleventh answered with the
//              all-zeros key and the 80 ms sleep read off the frozen engine
//              clock (LSLSystemAPI.cs 15171-15180, HTTP_CAPPED_DELAY 282). The
//              held responses are released after the marks, and the section
//              waits for all ten to be answered before it ends.
//   nomodule   the scene's IHttpRequestModule answer null: the all-zeros key
//              with no shout and no sleep (LSLSystemAPI.cs 15052-15054).
//
// What the recording does NOT carry, and why:
//
//   - The request keys themselves. The module generates each with UUID.Random
//     (HttpRequestModule.cs 357) and they differ every run, so every key fact
//     rides a shape or equality verdict the script computes ("req-shape yes",
//     "match yes", "c10 zero") and never the key's text. The all-zeros key is
//     the one exception: it is a constant, and recording it is the point of the
//     refusal and cap sections.
//   - The per-region cap (200, the plugin's MaxInFlightPerRegion): filling it
//     needs twenty prims of ten outstanding requests each, and the row's
//     recording does not carry it. The Rust door's unit test
//     (crates/ferroan-region/src/script_http_door.rs,
//     the_caps_refuse_the_eleventh_and_the_two_hundred_and_first) covers both
//     caps gate-free, and docs/found/Q372.md records the gap.
//   - MaxPoolThreads is never set. The module's statics — the job engine, the
//     two HttpClients and the outbound filter — are built by the first
//     Initialise per process and torn down by the last Close (HttpRequestModule.cs
//     93-222, 243-258), so a set that left them altered would hand its pool to
//     the sleeps set that runs after it ("http-requests" sorts before
//     "sleeps"). Every section here Initialises with its own config and Closes
//     before it ends, which is the pin's own Rig shape (PhloxHttpHeaderTests.cs
//     160-166), and the sleeps set rebuilds its statics from its own config as
//     it always has. The rate keys are the opposite of the sleeps set's: every
//     call the sections make must pass the throttle (CheckThrottle,
//     HttpRequestModule.cs 287-352) so what a section records is its own
//     behaviour and not a rate refusal.
//   - The exception-message body text on the failure section, for the reason
//     above the status line.
//
// The runs execute under the server's culture (en-US) and the engine clock is
// frozen for the cap section alone (the sleeps set's shape, Sleeps.cs 133-169),
// restored before the section's last line. The server is a raw TcpListener
// because the redirect cases need status lines and header sets HttpListener
// would second-guess. Ports are fixed (45371-45377, 45399) so the scripts —
// and their hashes — are run-invariant; the failure section requires its port
// closed before it runs.
//
// http-requests.lsl holds the nine scripts behind the same "// == <name> =="
// marker lines. The Rust compare is
// crates/ferroan-region/tests/http_request_replay.rs.

using System.Collections.Concurrent;
using OpenSim.Region.CoreModules.Scripting.HttpRequest;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class HttpRequestsSet : RecordingSet
    {
        public override string Name => "http-requests";

        // The set binds six fixed loopback ports and probes an eighth closed
        // (the constants below), so two runs on one computer must take turns
        // over it: the tool holds the one whole-host lock for the whole of
        // Record, from before the first bind until the last listener is closed
        // (Q840).
        public override bool NeedsHostLock => true;

        public override string Record(string revision, bool yengine)
        {
            // This set raises the module's four rate fields so no section's call
            // is rate-throttled. They are static and process-wide, and the
            // sleeps set that runs after this one sets the rate to zero and
            // leaves the burst alone, reading the pin's default three
            // (Sleeps.cs 216, 578-588), so the set puts the four back exactly
            // as it found them whatever its sections answer.
            var rates = SaveRates();
            try
            {
                return RunHttpRequests(revision, yengine);
            }
            finally
            {
                RestoreRates(rates);
            }
        }

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("http-requests.lsl", CombinedScripts()) };
    }

    // ── The ports ─────────────────────────────────────────────────────────────

    // Fixed, so the scripts and their hashes are run-invariant. Nothing else in
    // the tree binds this range; the failure section requires its port closed
    // before it runs, and every other port is bound by the section's own server.
    private const int NormalPort = 45371;
    private const int RefusalsPort = 45372;   // never bound: every call is refused before the wire
    private const int HeadersPort = 45373;
    private const int MimetypePort = 45374;
    private const int BodylenPort = 45375;
    private const int RedirectPort = 45376;
    private const int CapPort = 45377;
    private const int FailurePort = 45399;    // probed closed at the section's start

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunHttpRequests(string revision, bool yengine)
    {
        string engine = null;
        var bodies = new List<string>();

        (string, string) section = RunNormalSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunRefusalsSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunHeadersSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunMimetypeSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunBodylenSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunFailureSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunRedirectSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunCapSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);
        section = RunNomoduleSection(yengine);
        engine = RequireEngine(engine, section.Item1);
        bodies.Add(section.Item2);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        foreach ((string Name, string Source) in Scripts())
            Line(sb, "script " + Name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(Source))));
        foreach (string body in bodies) sb.Append(body);
        return sb.ToString();
    }

    private static string RequireEngine(string engine, string sectionEngine)
    {
        Require(engine == null || sectionEngine == engine, "the http sections ran on different engines");
        Require(sectionEngine == "InWorldz.Phlox", "the http run engine is " + sectionEngine);
        return sectionEngine;
    }

    /// <summary>The nine scripts, in the sections' order, behind their marker names.</summary>
    private static (string Name, string Source)[] Scripts() => new[]
    {
        ("normal", NormalScript()),
        ("refusals", RefusalsScript()),
        ("headers", HeadersScript()),
        ("mimetype", MimetypeScript()),
        ("bodylen", BodylenScript()),
        ("failure", FailureScript()),
        ("redirect", RedirectScript()),
        ("cap", CapScript()),
        ("nomodule", NomoduleScript()),
    };

    private static string CombinedScripts()
    {
        var sb = new StringBuilder();
        foreach ((string Name, string Source) in Scripts())
        {
            Line(sb, "// == " + Name + " ==");
            // A raw string literal's value stops at its closing delimiter, so
            // the source's own last byte is not a newline and the next marker
            // would land on the same line as it. The separator is the writer's:
            // one newline after every source, and the replay's parser rejoins a
            // script's body lines with no newline of its own, so the bytes it
            // hands the engine are the bytes the `script` line hashed.
            sb.Append(Source).Append('\n');
        }
        return sb.ToString();
    }

    // ── The harness and the module ────────────────────────────────────────────

    /// <summary>
    /// A harness for an http section: the module's config the sleeps set runs
    /// ([Network] present, the rate keys) with the section's two changes. The
    /// loopback listener sits on 127.0.0.1, which the pin's default outbound
    /// blacklist covers (OutboundUrlFilter.cs 135-136), so the exception line
    /// allows the section's own port the way the pin's Rig allows its listener
    /// (PhloxHttpHeaderTests.cs 122-133). The rate keys run the other way from
    /// the sleeps set's zero: every call the sections makes must pass the
    /// throttle so the recording carries the option loop, the filter, the
    /// module and the caps' behaviour and not a rate refusal. Burst 50 covers
    /// the cap section's eleven calls in one drive, prim and owner bucket
    /// alike; the owner bucket opens at the prim's burst (HttpRequestModule.cs
    /// 344-349), so the two settings have to move together.
    /// </summary>
    private static SchedulerHarness HttpRequestHarness(bool yengine, int port)
    {
        var h = new SchedulerHarness(cfg =>
        {
            var n = cfg.AddConfig("Network");
            n.Set("OutboundDisallowForUserScriptsExcept",
                "127.0.0.1:" + port.ToString(CultureInfo.InvariantCulture));
            var s = cfg.AddConfig("ScriptsHttpRequestModule");
            s.Set("PrimRequestsPerSec", "1000");
            s.Set("PrimRequestsBurst", "50");
            s.Set("PrimOwnerRequestsPerSec", "1000");
            s.Set("PrimOwnerRequestsBurst", "50");
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>
    /// The pin's real module on the scene: Initialise over the harness config
    /// (the statics are built here — 93-222 — and the filter reads the
    /// exception line), then AddRegion. The section Closes before it ends
    /// (243-258), which tears the statics down for the next section and for
    /// the sleeps set after it.
    /// </summary>
    private static HttpRequestModule RegisterModule(SchedulerHarness h)
    {
        var module = new HttpRequestModule();
        module.Initialise(h.Config);
        module.AddRegion(h.Scene);
        Require(h.Scene.RequestModuleInterface<IHttpRequestModule>() != null,
            "the scene does not resolve the IHttpRequestModule the module registered");
        return module;
    }

    /// <summary>
    /// The module's four rate fields. They are `private static float`
    /// (HttpRequestModule.cs 74-77), every Initialise that finds
    /// `[ScriptsHttpRequestModule]` re-reads them into the fields (126-131),
    /// and Close tears the job engine and the clients down without touching
    /// them (243-258) — so a set that raises them hands its numbers to every
    /// set the process runs after it. Saved here and put back by the set's
    /// Record, read and written through the fields themselves so the values
    /// restored are the ones this process actually found.
    /// </summary>
    private static readonly string[] RateFields =
    {
        "m_primPerSec", "m_primBurst", "m_primOwnerPerSec", "m_primOwnerBurst",
    };

    private static Dictionary<string, float> SaveRates()
    {
        var saved = new Dictionary<string, float>(StringComparer.Ordinal);
        foreach (string name in RateFields)
        {
            object raw = RateField(name).GetValue(null);
            saved[name] = raw is float value ? value : 0f;
        }
        return saved;
    }

    private static void RestoreRates(Dictionary<string, float> saved)
    {
        foreach ((string name, float value) in saved) RateField(name).SetValue(null, value);
    }

    private static FieldInfo RateField(string name)
    {
        FieldInfo field = typeof(HttpRequestModule).GetField(name,
            BindingFlags.NonPublic | BindingFlags.Static);
        Require(field != null, "the module's rate field " + name + " is gone; the set cannot put it back");
        return field;
    }

    /// <summary>
    /// Rez a section's script into the placed prim and wait for its marks: the
    /// given number of channel-0 lines and error shouts and the given run
    /// state. Then the settle window, the lane wait and the strict counts.
    ///
    /// The two gates the engine runs before a load are checked here first, so
    /// a script that never reaches the loader says why instead of leaving every
    /// count at zero: the compiler's own verdict, and the prim the scene
    /// resolves at the local id the rez carries (`PhloxEngine.cs` 798-812, whose
    /// two refusals leave the marks untouched — one logs through a logger the
    /// tool does not capture and one is silent).
    /// </summary>
    private static UUID RunSectionMarks(SchedulerHarness h, string source, int said, int errors, string state)
    {
        PhloxCompiler compiled = PhloxCompiler.Compile(source);
        Require(!compiled.HasErrors(), "the section script does not compile: " + compiled.Report);
        SceneObjectPart part = RemoteDataPlacedPrim(h);
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the placed prim is not in the scene at local id " + part.LocalId);
        UUID item = h.RezScriptInto(part, source);
        Require(h.PumpUntil(
            () => HttpSaidCount(h) == said && HttpErrorCount(h) == errors && h.RunStateOf(item) == state,
            Cap), "the section did not reach its marks: " + h.Diagnose(item));
        return item;
    }

    /// <summary>The settle: a fixed window, the prim lane's wait, and the strict counts.</summary>
    private static void SettleSection(SchedulerHarness h, UUID item, string name, int said, int errors)
    {
        h.PumpFor(TimeSpan.FromMilliseconds(500));
        LanesDrained(h.Engine);
        Require(h.RunStateOf(item) == "Waiting", $"the {name} section script woke: " + h.RunStateOf(item));
        Require(HttpSaidCount(h) == said && HttpErrorCount(h) == errors && h.SaidOn.Count == said + errors,
            $"the {name} section said {HttpSaidCount(h)} marks and {HttpErrorCount(h)} errors, not {said} and {errors}");
    }

    private static int HttpSaidCount(SchedulerHarness h) => h.SaidOn.Count(s => s.Channel == 0);

    private static int HttpErrorCount(SchedulerHarness h) => h.SaidOn.Count(s => s.Channel == DebugChannel);

    /// <summary>
    /// The section's said lines in chat order: the channel-0 marks as
    /// `said 0 <hex>` and the DEBUG_CHANNEL shouts as `error <hex>`, the
    /// lone-surrogate run's split (Program.cs). Any other channel throws —
    /// the run's own lines and not the recording's.
    /// </summary>
    private static void WriteHttpRequestSaid(StringBuilder sb, SchedulerHarness h)
    {
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel == 0) Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
            else if (channel == DebugChannel) Line(sb, "error " + Hex(Encoding.UTF8.GetBytes(message)));
            else throw new InvalidOperationException("the http script said on channel " + channel);
        }
    }

    // ── The sections ──────────────────────────────────────────────────────────

    private static (string Engine, string Body) RunNormalSection(bool yengine)
    {
        var sb = new StringBuilder();
        using var server = new HttpServer(NormalPort, path => path == "/normal"
            ? Canned(200, "OK", "line1\r\nline2", ("Content-Type", "text/plain"))
            : Canned(404, "Not Found", ""));
        using var h = HttpRequestHarness(yengine, NormalPort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            UUID item = RunSectionMarks(h, NormalScript(), 6, 0, "Waiting");
            SettleSection(h, item, "normal", 6, 0);
            Require(server.Captured.Count == 1, $"the normal section reached the server {server.Captured.Count} times, not 1");

            Line(sb, "section normal");
            Line(sb, "requests 1");
            WriteHttpRequestSaid(sb, h);
            foreach (CapturedRequest request in server.Captured) WriteRequestDump(sb, request, DumpMode.Full);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunRefusalsSection(bool yengine)
    {
        var sb = new StringBuilder();
        using var h = HttpRequestHarness(yengine, RefusalsPort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            // Six marks and five shouts, and nothing on the wire: the server
            // for this port never starts, and every call is refused before it.
            UUID item = RunSectionMarks(h, RefusalsScript(), 6, 5, "Waiting");
            SettleSection(h, item, "refusals", 6, 5);

            Line(sb, "section refusals");
            Line(sb, "requests 0");
            WriteHttpRequestSaid(sb, h);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunHeadersSection(bool yengine)
    {
        var sb = new StringBuilder();
        using var server = new HttpServer(HeadersPort, path => path == "/headers"
            ? Canned(200, "OK", "ok")
            : Canned(404, "Not Found", ""));
        using var h = HttpRequestHarness(yengine, HeadersPort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            UUID item = RunSectionMarks(h, HeadersScript(), 7, 3, "Waiting");
            SettleSection(h, item, "headers", 7, 3);
            Require(server.Captured.Count == 2, $"the headers section reached the server {server.Captured.Count} times, not 2");

            Line(sb, "section headers");
            Line(sb, "requests 2");
            WriteHttpRequestSaid(sb, h);
            foreach (CapturedRequest request in server.Captured) WriteRequestDump(sb, request, DumpMode.Custom);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunMimetypeSection(bool yengine)
    {
        var sb = new StringBuilder();
        using var server = new HttpServer(MimetypePort, path => path == "/mime"
            ? Canned(200, "OK", "ok")
            : Canned(404, "Not Found", ""));
        using var h = HttpRequestHarness(yengine, MimetypePort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            UUID item = RunSectionMarks(h, MimetypeScript(), 5, 1, "Waiting");
            SettleSection(h, item, "mimetype", 5, 1);
            Require(server.Captured.Count == 2, $"the mimetype section reached the server {server.Captured.Count} times, not 2");

            Line(sb, "section mimetype");
            Line(sb, "requests 2");
            WriteHttpRequestSaid(sb, h);
            foreach (CapturedRequest request in server.Captured) WriteRequestDump(sb, request, DumpMode.ContentType);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunBodylenSection(bool yengine)
    {
        var sb = new StringBuilder();
        using var server = new HttpServer(BodylenPort, path => path == "/body3000"
            ? Canned(200, "OK", new string('x', 3000))
            : Canned(404, "Not Found", ""));
        using var h = HttpRequestHarness(yengine, BodylenPort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            UUID item = RunSectionMarks(h, BodylenScript(), 4, 0, "Waiting");
            SettleSection(h, item, "bodylen", 4, 0);
            Require(server.Captured.Count == 3, $"the bodylen section reached the server {server.Captured.Count} times, not 3");

            Line(sb, "section bodylen");
            Line(sb, "requests 3");
            WriteHttpRequestSaid(sb, h);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunFailureSection(bool yengine)
    {
        var sb = new StringBuilder();
        RequirePortClosed(FailurePort);
        using var h = HttpRequestHarness(yengine, FailurePort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            UUID item = RunSectionMarks(h, FailureScript(), 2, 0, "Waiting");
            SettleSection(h, item, "failure", 2, 0);

            Line(sb, "section failure");
            Line(sb, "requests 0");
            WriteHttpRequestSaid(sb, h);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunRedirectSection(bool yengine)
    {
        var sb = new StringBuilder();
        using var server = new HttpServer(RedirectPort, path => path switch
        {
            "/r302" => Canned(302, "Found", "", ("Location", "http://127.0.0.1:" + RedirectPort.ToString(CultureInfo.InvariantCulture) + "/rtarget")),
            "/rtarget" => Canned(200, "OK", "redirected"),
            "/rloop" => Canned(302, "Found", "", ("Location", "http://127.0.0.1:" + RedirectPort.ToString(CultureInfo.InvariantCulture) + "/rloop")),
            "/rnoloc" => Canned(302, "Found", ""),
            "/rblocked" => Canned(302, "Found", "", ("Location", "http://10.0.0.1/")),
            _ => Canned(404, "Not Found", ""),
        });
        using var h = HttpRequestHarness(yengine, RedirectPort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            UUID item = RunSectionMarks(h, RedirectScript(), 5, 0, "Waiting");
            SettleSection(h, item, "redirect", 5, 0);
            Require(server.Captured.Count == 15, $"the redirect section reached the server {server.Captured.Count} times, not 15");

            Line(sb, "section redirect");
            Line(sb, "requests 15");
            WriteHttpRequestSaid(sb, h);
            foreach (string path in new[] { "/r302", "/rblocked", "/rnoloc", "/rloop", "/rtarget" })
                Line(sb, "hits " + path + " " + server.Captured.Count(c => c.Path == path));
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunCapSection(bool yengine)
    {
        var sb = new StringBuilder();
        // The frozen engine clock the sleeps set runs (Sleeps.cs 133-169), for
        // this section alone: the capped call's 80 ms is read back exactly, and
        // the script stays asleep while the tool releases the held responses.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        // The server is disposed by hand, before the module closes: on a failure
        // path a held response would otherwise leave a job blocked on a socket
        // the engine's stop waits for.
        var server = new HttpServer(CapPort, path => path == "/cap" ? Held() : Canned(404, "Not Found", ""));
        using var h = HttpRequestHarness(yengine, CapPort);
        HttpRequestModule module = null;
        try
        {
            module = RegisterModule(h);
            // The mark is nothing said and the script asleep: the capped call's
            // sleep is inside llHTTPRequest (LSLSystemAPI.cs 15179) and the
            // script says its twelve lines only after the loop, so every one of
            // them is still ahead of the parked call.
            UUID item = RunSectionMarks(h, CapScript(), 0, 0, "Sleeping");
            (string Wake, string State) = SleepRead(h, item);
            Require(Wake == "80" && State == "Sleeping",
                "the capped call left wake " + Wake + " state " + State + ", not 80 Sleeping");

            // Release: the held responses go out, the jobs still queued connect
            // and are answered as they arrive, and the section waits for all ten
            // before it counts. How many the server held at the mark is not a
            // fact: the eight pool threads and the two queued jobs race the
            // drive, and the tracking the cap reads happens at the start call,
            // before any of them touches the wire.
            server.Release();
            Require(h.PumpUntil(() => server.Responded == 10, Cap),
                "the held responses did not all release");
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            LanesDrained(h.Engine);
            Require(server.Captured.Count == 10, $"the cap section reached the server {server.Captured.Count} times, not 10");
            // Still nothing said with the clock frozen: the release completes the
            // ten, and a script with no http_response handler says nothing when
            // they arrive. Any line here would mean the sleep let go.
            Require(HttpSaidCount(h) == 0 && h.SaidOn.Count == 0,
                $"the capped call woke while the clock was frozen: {h.SaidOn.Count} lines said");

            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
            Require(h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
                "the capped script did not wake: " + h.Diagnose(item));
            Require(HttpSaidCount(h) == 12 && h.SaidOn.Count == 12,
                $"the cap section said {h.SaidOn.Count} lines, not 12");

            Line(sb, "section cap");
            Line(sb, "requests 10");
            WriteHttpRequestSaid(sb, h);
            Line(sb, "wake " + Wake);
            Line(sb, "cap-state " + State);
            Line(sb, "released " + server.Responded);
            Line(sb, "state Waiting");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            // The server first, so a held connection cannot hang the engine's
            // stop; then the clock, so a section that throws mid-hold leaves no
            // frozen clock running under the next one; then the module.
            server.Dispose();
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
            if (module != null)
            {
                module.RemoveRegion(h.Scene);
                module.Close();
            }
        }
    }

    private static (string Engine, string Body) RunNomoduleSection(bool yengine)
    {
        var sb = new StringBuilder();
        // No module and no server: the scene never registers an
        // IHttpRequestModule, so there is nothing to release.
        using var h = HttpRequestHarness(yengine, RefusalsPort);
        Require(h.Scene.RequestModuleInterface<IHttpRequestModule>() == null,
            "the nomodule section resolves an IHttpRequestModule");
        UUID item = RunSectionMarks(h, NomoduleScript(), 2, 0, "Waiting");
        SettleSection(h, item, "nomodule", 2, 0);

        Line(sb, "section nomodule");
        Line(sb, "requests 0");
        WriteHttpRequestSaid(sb, h);
        Line(sb, "state Waiting");
        return (h.Engine.Name, sb.ToString());
    }

    // ── The server ────────────────────────────────────────────────────────────

    /// <summary>What one captured request carried, as sent.</summary>
    private sealed class CapturedRequest
    {
        public int Index;
        public string Method = "";
        public string Path = "";
        public readonly List<(string Name, string Value)> Headers = new();
        public string Body = "";
    }

    /// <summary>One planned response: the status line, the extra headers and the body.</summary>
    private sealed class CannedResponse
    {
        public int Status;
        public string Reason = "OK";
        public readonly List<(string Name, string Value)> Headers = new();
        public byte[] Body = Array.Empty<byte>();
        public bool Hold;
    }

    private static CannedResponse Canned(int status, string reason, string body,
        params (string Name, string Value)[] headers)
    {
        var plan = new CannedResponse { Status = status, Reason = reason, Body = Encoding.UTF8.GetBytes(body) };
        foreach ((string Name, string Value) in headers) plan.Headers.Add((Name, Value));
        return plan;
    }

    /// <summary>The cap section's plan: a 200 the server holds until released.</summary>
    private static CannedResponse Held()
    {
        var plan = Canned(200, "OK", "late");
        plan.Hold = true;
        return plan;
    }

    /// <summary>
    /// The loopback HTTP server a section's script talks to: a raw TcpListener
    /// in the shape the pin's own HTTP tests run (PhloxHttpHeaderTests.cs
    /// 45-104's Listener), because the redirect and the no-location cases
    /// need status lines and header sets HttpListener would second-guess.
    /// Every request is captured as sent; the plan function answers it by
    /// path. A planned response may be held — the accept loop parks it and
    /// Release() answers the parked and the arriving alike — which is how the
    /// cap section keeps ten requests in flight while the script makes its
    /// eleventh call.
    /// </summary>
    private sealed class HttpServer : IDisposable
    {
        private readonly TcpListener m_listener;
        private readonly Thread m_thread;
        private readonly Func<string, CannedResponse> m_plan;
        private readonly ConcurrentQueue<CapturedRequest> m_captured = new();
        private readonly ConcurrentQueue<Hold> m_holds = new();
        private volatile bool m_stop;
        private volatile bool m_release;
        private int m_responded;
        private int m_index;

        public IReadOnlyList<CapturedRequest> Captured => m_captured.ToArray();
        public int Responded => Volatile.Read(ref m_responded);

        public HttpServer(int port, Func<string, CannedResponse> plan)
        {
            m_plan = plan;
            m_listener = new TcpListener(IPAddress.Loopback, port);
            try
            {
                m_listener.Start();
            }
            catch (SocketException e) when (e.SocketErrorCode == SocketError.AddressAlreadyInUse)
            {
                // The set holds the whole-host lock while it runs (Q840), so a
                // fixed port held now is held by a foreign program, not by
                // another oracle run. The listener never started, so it holds no
                // socket and nothing of this run needs closing; the stop names
                // the port and is not a difference to the recording.
                throw new HostContentionException(
                    $"TCP port {port} is already in use on this host, so the section's listener could not start; the run stopped before recording anything — this is host contention, not a difference to the recording");
            }
            m_thread = new Thread(AcceptLoop) { IsBackground = true, Name = "oracle-http-" + port };
            m_thread.Start();
        }

        private sealed class Hold
        {
            public TcpClient Client = null!;
            public NetworkStream Stream = null!;
            public CannedResponse Plan = null!;
        }

        private void AcceptLoop()
        {
            while (!m_stop)
            {
                TcpClient client;
                try { client = m_listener.AcceptTcpClient(); }
                catch { return; }
                try
                {
                    client.ReceiveTimeout = 10000;
                    client.SendTimeout = 10000;
                    NetworkStream stream = client.GetStream();
                    string? head = ReadHead(stream);
                    CapturedRequest? captured = head == null ? null : ParseRequest(head, stream);
                    if (captured == null)
                    {
                        // A head past its cap, a peer gone away, or a body past
                        // the cap: nothing is captured and the client goes, so
                        // the section's own count assertion is what fails rather
                        // than an allocation.
                        client.Close();
                        continue;
                    }
                    captured.Index = Interlocked.Increment(ref m_index) - 1;
                    m_captured.Enqueue(captured);
                    CannedResponse plan = m_plan(captured.Path);
                    if (plan.Hold && !m_release)
                    {
                        m_holds.Enqueue(new Hold { Client = client, Stream = stream, Plan = plan });
                        continue;
                    }
                    Respond(stream, client, plan);
                }
                catch
                {
                    try { client.Close(); } catch { }
                }
            }
        }

        /// <summary>
        /// Lift the hold: the flag first, so every arriving connection is
        /// answered inline, then the parked holds, with a quiet period after
        /// the last one so a hold racing the flag is answered too.
        /// </summary>
        public void Release()
        {
            m_release = true;
            int quiet = 0;
            while (quiet < 40)
            {
                if (m_holds.TryDequeue(out Hold? hold))
                {
                    Respond(hold.Stream, hold.Client, hold.Plan);
                    quiet = 0;
                }
                else
                {
                    Thread.Sleep(25);
                    quiet++;
                }
            }
        }

        public void Dispose()
        {
            m_stop = true;
            m_release = true;
            try { m_listener.Stop(); } catch { }
            while (m_holds.TryDequeue(out Hold? hold))
            {
                try { hold.Client.Close(); } catch { }
            }
            try { if (!m_thread.Join(2000)) m_thread.Interrupt(); } catch { }
        }

        private void Respond(NetworkStream stream, TcpClient client, CannedResponse plan)
        {
            try
            {
                var sb = new StringBuilder();
                sb.Append("HTTP/1.1 ").Append(plan.Status.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(plan.Reason).Append("\r\n");
                foreach ((string Name, string Value) in plan.Headers)
                    sb.Append(Name).Append(": ").Append(Value).Append("\r\n");
                sb.Append("Content-Length: ").Append(plan.Body.Length.ToString(CultureInfo.InvariantCulture)).Append("\r\n");
                sb.Append("Connection: close\r\n\r\n");
                byte[] head = Encoding.ASCII.GetBytes(sb.ToString());
                stream.Write(head, 0, head.Length);
                if (plan.Body.Length > 0) stream.Write(plan.Body, 0, plan.Body.Length);
                stream.Flush();
            }
            catch
            {
                // A client that went away mid-answer: the section's own waits fail loudly.
            }
            finally
            {
                try { client.Close(); } catch { }
                Interlocked.Increment(ref m_responded);
            }
        }

        /// <summary>
        /// The ceiling both halves of the reader allocate under: the request
        /// head up to its blank line, and the body a `Content-Length` claims.
        /// The peer is the engine running this set's own scripts on the
        /// loopback ports, and nothing it sends comes near the figure — the
        /// recording's `sent-body` lengths run to 12 bytes — so a claim
        /// past it comes from a stray or mis-sized peer rather than from a
        /// section, and the request is refused rather than allocated for.
        /// </summary>
        private const int ReaderBytesCap = 65536;

        /// <summary>The request head up to its blank line, or null when the peer went away.</summary>
        private static string? ReadHead(NetworkStream stream)
        {
            var bytes = new List<byte>();
            var one = new byte[1];
            while (true)
            {
                int got;
                try { got = stream.Read(one, 0, 1); }
                catch (IOException) { return null; }
                if (got == 0) return null;
                bytes.Add(one[0]);
                int n = bytes.Count;
                if (n >= 4 && bytes[n - 4] == '\r' && bytes[n - 3] == '\n' && bytes[n - 2] == '\r' && bytes[n - 1] == '\n')
                    break;
                if (n > ReaderBytesCap) return null;
            }
            return Encoding.UTF8.GetString(bytes.ToArray(), 0, bytes.Count - 4);
        }

        /// <summary>
        /// One captured request as sent, or null when the peer claimed a body
        /// past <see cref="ReaderBytesCap"/> and the reader refused it.
        /// </summary>
        private static CapturedRequest? ParseRequest(string head, NetworkStream stream)
        {
            var request = new CapturedRequest();
            string[] lines = head.Split("\r\n");
            string[] first = lines[0].Split(' ');
            if (first.Length > 0) request.Method = first[0];
            if (first.Length > 1) request.Path = first[1];
            int contentLength = 0;
            for (int i = 1; i < lines.Length; i++)
            {
                int c = lines[i].IndexOf(':');
                if (c < 0) continue;
                string name = lines[i][..c];
                string value = lines[i][(c + 1)..].Trim();
                request.Headers.Add((name, value));
                if (name.Equals("Content-Length", StringComparison.OrdinalIgnoreCase)
                    && int.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out int parsed))
                    contentLength = parsed;
            }
            if (contentLength > ReaderBytesCap) return null;
            if (contentLength > 0)
            {
                var buf = new byte[contentLength];
                int filled = 0;
                while (filled < contentLength)
                {
                    int got;
                    try { got = stream.Read(buf, filled, contentLength - filled); }
                    catch (IOException) { break; }
                    if (got == 0) break;
                    filled += got;
                }
                request.Body = Encoding.UTF8.GetString(buf, 0, filled);
            }
            return request;
        }
    }

    /// <summary>
    /// The failure section's port must be closed when the run reaches it, or
    /// the recorded 499 would be somebody else's answer: a port something
    /// already holds fails the run here rather than recording a flake. The
    /// probe binds and stops — a listener that never took a connection leaves
    /// the port free again at once, so nothing of this run's own is left
    /// behind for the section's connect to meet.
    /// </summary>
    private static void RequirePortClosed(int port)
    {
        var probe = new TcpListener(IPAddress.Loopback, port);
        try
        {
            probe.Start();
        }
        catch (SocketException e) when (e.SocketErrorCode == SocketError.AddressAlreadyInUse)
        {
            // A foreign program holds the probed port: the stop names it, and
            // the runner classifies the code as host contention rather than a
            // difference to the recording (Q840).
            throw new HostContentionException(
                "the failure section's port " + port + " is held by another program on this host; the recording would not repeat, and the run stopped before recording anything — this is host contention, not a difference to the recording");
        }
        catch (SocketException)
        {
            throw new InvalidOperationException(
                "the failure section's port " + port + " is in use; the recording would not repeat");
        }
        probe.Stop();
    }

    // ── The recording's reads ─────────────────────────────────────────────────

    /// <summary>What one request's dump carries: the whole allow list, the custom headers only, or the content type.</summary>
    private enum DumpMode
    {
        /// <summary>The nine simulator headers, Content-Type, Pragma, the X-* customs and the sent body.</summary>
        Full,
        /// <summary>The X-* customs only, sorted.</summary>
        Custom,
        /// <summary>Content-Type and the sent body.</summary>
        ContentType,
    }

    /// <summary>
    /// The nine X-SecondLife-* names in the order AddSimulatorHeaders writes
    /// them (LSLSystemAPI.cs 15303-15328).
    /// </summary>
    private static readonly string[] SimulatorHeaderNames =
    {
        "X-SecondLife-Shard", "X-SecondLife-Object-Name", "X-SecondLife-Object-Key", "X-SecondLife-Region",
        "X-SecondLife-Local-Position", "X-SecondLife-Local-Velocity", "X-SecondLife-Local-Rotation",
        "X-SecondLife-Owner-Name", "X-SecondLife-Owner-Key",
    };

    private static void WriteRequestDump(StringBuilder sb, CapturedRequest request, DumpMode mode)
    {
        Line(sb, "request " + request.Index.ToString(CultureInfo.InvariantCulture) + " " + request.Method + " " + request.Path);
        if (mode == DumpMode.Full)
        {
            foreach (string name in SimulatorHeaderNames) WriteHeaderLine(sb, request, name);
            WriteHeaderLine(sb, request, "Content-Type");
            WriteHeaderLine(sb, request, "Pragma");
        }
        if (mode == DumpMode.Custom || mode == DumpMode.Full)
        {
            var customs = new List<(string Name, string Value)>();
            foreach ((string Name, string Value) in request.Headers)
            {
                if (!Name.StartsWith("X-", StringComparison.OrdinalIgnoreCase)) continue;
                // The nine simulator headers start with X- too, and the allow
                // list above (or the section's own point) already carries them.
                if (Array.Exists(SimulatorHeaderNames, s => string.Equals(s, Name, StringComparison.OrdinalIgnoreCase)))
                    continue;
                if (customs.All(c => !string.Equals(c.Name, Name, StringComparison.OrdinalIgnoreCase)))
                    customs.Add((Name, Value));
            }
            customs.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));
            foreach ((string Name, string Value) in customs)
                Line(sb, "rheader " + Name + "=" + Hex(Encoding.UTF8.GetBytes(Value)));
        }
        if (mode == DumpMode.ContentType) WriteHeaderLine(sb, request, "Content-Type");
        if (mode != DumpMode.Custom)
        {
            byte[] sent = Encoding.UTF8.GetBytes(request.Body);
            string hex = Hex(sent);
            Line(sb, hex.Length > 0
                ? "sent-body " + sent.Length.ToString(CultureInfo.InvariantCulture) + " " + hex
                : "sent-body " + sent.Length.ToString(CultureInfo.InvariantCulture));
        }
    }

    /// <summary>One allow-listed header as `rheader <name>=<hex>`, or nothing when it is not there.</summary>
    private static void WriteHeaderLine(StringBuilder sb, CapturedRequest request, string name)
    {
        foreach ((string CapturedName, string Value) in request.Headers)
        {
            if (!string.Equals(CapturedName, name, StringComparison.OrdinalIgnoreCase)) continue;
            Line(sb, "rheader " + name + "=" + Hex(Encoding.UTF8.GetBytes(Value)));
            return;
        }
    }

    // ── The scripts ───────────────────────────────────────────────────────────
    //
    // The port rides an @PORT@ token so the braces of the LSL need no doubling
    // and every script is a constant text per port: the hashes above are
    // run-invariant. The shape helpers keep the random request keys out of the
    // recording (see the header): a key is never said, only its shape, its
    // equality with what the event carried, or the all-zeros verdict.
    //
    // The length function is the pin's own name for it, `llStringLength`
    // (LSLSystemAPI.cs 15568, "Number of characters in str" in funcs.xml 517-520):
    // the compiler has no `llGetStringLength` and says so at the call, which is
    // what the shape check now reads. A function the nine scripts call and the
    // compiler does not know fails the section's first gate with its own report.

    private const string ShapeHelper = """
string Shape(key k)
{
    string s = (string)k;
    if (llStringLength(s) == 36 && llGetSubString(s, 8, 8) == "-" && llGetSubString(s, 13, 13) == "-" && llGetSubString(s, 18, 18) == "-" && llGetSubString(s, 23, 23) == "-")
    {
        return "yes";
    }
    return "no";
}

""";

    private static string WithPort(string source, int port) =>
        source.Replace("@PORT@", port.ToString(CultureInfo.InvariantCulture));

    private static string NormalScript() => WithPort("""
key g_req;

""" + ShapeHelper + """
default
{
    state_entry()
    {
        // The whole path in one call: the method, media type, custom header and
        // pragma options (LSLSystemAPI.cs 15049-15162), a forged x-secondlife
        // custom header the rule drops (15286-15295), and a body the server sees.
        g_req = llHTTPRequest("http://127.0.0.1:@PORT@/normal",
            [HTTP_METHOD, "POST", HTTP_MIMETYPE, "application/json",
             HTTP_CUSTOM_HEADER, "X-Test-Header", "test-value",
             HTTP_CUSTOM_HEADER, "X-SecondLife-Shard", "forged",
             HTTP_PRAGMA_NO_CACHE, 1],
            "body-payload");
        llSay(0, "req-shape " + Shape(g_req));
    }

    http_response(key id, integer status, list metadata, string body)
    {
        // The event's four arguments (AsyncCommand/Plugins/HttpRequest.cs 58-118):
        // the id matching the key the call returned, the status, the empty
        // metadata list, and the body with its \r removed (HttpRequestModule.cs 672-680).
        llSay(0, "status " + (string)status);
        llSay(0, "meta " + (string)llGetListLength(metadata));
        string match = "no";
        if ((string)id == (string)g_req)
        {
            match = "yes";
        }
        llSay(0, "match " + match);
        llSay(0, "body [" + body + "]");
        llSay(0, "bodylen " + (string)llStringLength(body));
    }
}
""", NormalPort);

    private static string RefusalsScript() => WithPort("""
default
{
    state_entry()
    {
        // The odd list: a flag with no value (LSLSystemAPI.cs 15084-15088).
        key k1 = llHTTPRequest("http://127.0.0.1:@PORT@/refusals", [1], "");
        llSay(0, "r1 " + (string)k1);
        // The float flag: the list writes 1.0 as "1.000000" (GetLSLStringItem),
        // which does not parse as an integer (15090-15096).
        key k2 = llHTTPRequest("http://127.0.0.1:@PORT@/refusals", [1.0, "x"], "");
        llSay(0, "r2 " + (string)k2);
        // HTTP_CUSTOM_HEADER without its value (15099-15104).
        key k3 = llHTTPRequest("http://127.0.0.1:@PORT@/refusals", [5, "X-A"], "");
        llSay(0, "r3 " + (string)k3);
        // Content-Type as a custom header: the runtime error (15114-15118).
        key k4 = llHTTPRequest("http://127.0.0.1:@PORT@/refusals", [5, "Content-Type", "text/plain"], "");
        llSay(0, "r4 " + (string)k4);
        // The outbound filter's refusal (15069-15072, 15193-15203): the shout
        // with its lowercase-r command name, the 1 s sleep, the empty string.
        string s5 = llHTTPRequest("http://10.1.2.3/x", [], "");
        llSay(0, "r5 [" + s5 + "]");
        llSay(0, "tail");
    }
}
""", RefusalsPort);

    private static string HeadersScript() => WithPort("""
key g_a;
key g_b;

""" + ShapeHelper + """
default
{
    state_entry()
    {
        // A kept header, a duplicate merged with ", " under one spelling, and
        // the three drops: the reserved prefix, the bad token, the non-fatal
        // forbidden name (the rule 15286-15295, the loop 15106-15147).
        g_a = llHTTPRequest("http://127.0.0.1:@PORT@/headers",
            [HTTP_CUSTOM_HEADER, "X-Keep", "one",
             HTTP_CUSTOM_HEADER, "X-Dup", "a",
             HTTP_CUSTOM_HEADER, "X-Dup", "b",
             HTTP_CUSTOM_HEADER, "X-SecondLife-Owner-Key", "forged",
             HTTP_CUSTOM_HEADER, "X Bad", "v",
             HTTP_CUSTOM_HEADER, "Accept-Encoding", "gzip"],
            "");
        llSay(0, "a-shape " + Shape(g_a));
        // The proxy- prefix: the shout with the name's parameter index and the
        // empty string, nothing sent (15129-15135).
        string c = llHTTPRequest("http://127.0.0.1:@PORT@/headers",
            [HTTP_METHOD, "GET", HTTP_CUSTOM_HEADER, "proxy-x", "v"], "");
        llSay(0, "c [" + c + "]");
        // A name and value past 253 units together: the shout and the empty
        // string, nothing sent (15137-15141).
        string d = llHTTPRequest("http://127.0.0.1:@PORT@/headers",
            [HTTP_CUSTOM_HEADER, "X-Long", "@LONG@"], "");
        llSay(0, "d [" + d + "]");
        llSay(0, "tail");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        if ((string)id == (string)g_a)
        {
            llSay(0, "resp-a " + (string)status);
            // Nine custom headers: the ninth meets the excess rule, which
            // shouts and continues, so the request goes out with eight
            // (15124-15128). Chained through the handler so the server sees a
            // then b in that order.
            g_b = llHTTPRequest("http://127.0.0.1:@PORT@/headers",
                [HTTP_CUSTOM_HEADER, "X-1", "v", HTTP_CUSTOM_HEADER, "X-2", "v",
                 HTTP_CUSTOM_HEADER, "X-3", "v", HTTP_CUSTOM_HEADER, "X-4", "v",
                 HTTP_CUSTOM_HEADER, "X-5", "v", HTTP_CUSTOM_HEADER, "X-6", "v",
                 HTTP_CUSTOM_HEADER, "X-7", "v", HTTP_CUSTOM_HEADER, "X-8", "v",
                 HTTP_CUSTOM_HEADER, "X-9", "v"],
                "");
            llSay(0, "b-shape " + Shape(g_b));
        }
        else
        {
            llSay(0, "resp-b " + (string)status);
        }
    }
}
""".Replace("@LONG@", new string('x', 250)), HeadersPort);

    private static string MimetypeScript() => WithPort("""
key g_ok;

""" + ShapeHelper + """
default
{
    state_entry()
    {
        // A bare word is not a media type (HttpRequestMimeType.IsValid,
        // IHttpRequests.cs 47-52): the shout, the empty string and the 1 s
        // sleep, nothing sent (LSLSystemAPI.cs 15148-15159).
        string m = llHTTPRequest("http://127.0.0.1:@PORT@/mime", [HTTP_MIMETYPE, "json"], "x");
        llSay(0, "m [" + m + "]");
        g_ok = llHTTPRequest("http://127.0.0.1:@PORT@/mime", [HTTP_MIMETYPE, "application/json"], "x");
        llSay(0, "ok-shape " + Shape(g_ok));
        llSay(0, "tail");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        if ((string)id == (string)g_ok)
        {
            llSay(0, "resp-a " + (string)status);
            // The no-body request: a valid media type with an empty body sends
            // no Content-Type line at all — the content headers ride datalen > 0
            // (HttpRequestModule.cs 618-637). Chained so the server sees it second.
            llHTTPRequest("http://127.0.0.1:@PORT@/mime", [HTTP_MIMETYPE, "text/plain"], "");
        }
        else
        {
            llSay(0, "resp-b " + (string)status);
        }
    }
}
""", MimetypePort);

    private static string BodylenScript() => WithPort("""
integer g_step;

// The function before the state block, the exact-text helpers' order: the
// chain through the response handler fires the next request, so the three
// completions land in the script's own order.
Fire()
{
    string url = "http://127.0.0.1:@PORT@/body3000";
    if (g_step == 1)
    {
        llHTTPRequest(url, [], "");
    }
    else if (g_step == 2)
    {
        llHTTPRequest(url, [HTTP_BODY_MAXLENGTH, "5000"], "");
    }
    else if (g_step == 3)
    {
        llHTTPRequest(url, [HTTP_BODY_MAXLENGTH, "10"], "");
    }
}

default
{
    state_entry()
    {
        g_step = 1;
        Fire();
        llSay(0, "armed");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        // The read cap the module applied: the default 2048, the explicit 5000
        // and the 10 clamped up to 64 (HttpRequestModule.cs 386-395, 668-670).
        llSay(0, "b" + (string)g_step + " " + (string)status + " " + (string)llStringLength(body));
        g_step = g_step + 1;
        Fire();
    }
}
""", BodylenPort);

    private static string FailureScript() => WithPort("""
key g_f;

""" + ShapeHelper + """
default
{
    state_entry()
    {
        // A port nothing listens on: the connect fails, the module shapes the
        // completion as 499 with the exception's message as the body
        // (HttpRequestModule.cs 684-692, 764-771) and the response event
        // still arrives. The message text is .NET's own and not recorded;
        // the status is.
        g_f = llHTTPRequest("http://127.0.0.1:@PORT@/x", [], "");
        llSay(0, "f " + Shape(g_f));
    }

    http_response(key id, integer status, list metadata, string body)
    {
        string match = "no";
        if ((string)id == (string)g_f)
        {
            match = "yes";
        }
        llSay(0, "fstatus " + (string)status + " match " + match);
    }
}
""", FailurePort);

    private static string RedirectScript() => WithPort("""
integer g_step;

// The function before the state block, the exact-text helpers' order.
Fire()
{
    string url = "http://127.0.0.1:@PORT@";
    if (g_step == 1)
    {
        llHTTPRequest(url + "/r302", [], "");
    }
    else if (g_step == 2)
    {
        llHTTPRequest(url + "/rloop", [], "");
    }
    else if (g_step == 3)
    {
        llHTTPRequest(url + "/rnoloc", [], "");
    }
    else if (g_step == 4)
    {
        llHTTPRequest(url + "/rblocked", [], "");
    }
}

default
{
    state_entry()
    {
        g_step = 1;
        Fire();
        llSay(0, "armed");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        // The four redirect outcomes (HttpRequestModule.cs 697-762): the 302
        // followed to a 200, the self-loop refused at the tenth hop, the 302
        // with no location and the 302 to a blacklisted address, the last
        // three with the module's own text as the body. Chained so the hops
        // and the completions stay in order.
        llSay(0, "r" + (string)g_step + " " + (string)status + " [" + body + "]");
        g_step = g_step + 1;
        Fire();
    }
}
""", RedirectPort);

    private static string CapScript() => WithPort("""
string Zero(key k)
{
    if ((string)k == "00000000-0000-0000-0000-000000000000")
    {
        return "zero";
    }
    return "key";
}

default
{
    state_entry()
    {
        // Eleven calls in one drive at a server that holds every response: ten
        // stay in flight (tracked at the start, AsyncCommand/Plugins/HttpRequest.cs
        // 182-194) and the eleventh meets the per-object cap of ten (172): the
        // all-zeros key with no shout, and the 80 ms sleep behind it
        // (LSLSystemAPI.cs 15171-15180, HTTP_CAPPED_DELAY 282). No
        // http_response handler: the held responses post to a queue nobody
        // reads, and the strict counts below are the twelve marks and nothing else.
        //
        // The verdicts are collected and said after the loop rather than as each
        // call returns. The section reads the cap's sleep under a frozen engine
        // clock, and every llSay takes the chat's own pause - ChatSleep's 15 ms
        // (258-260), called after the send (1675) - which a frozen clock never
        // lets expire. A say inside the loop would park the script at the first
        // one, before the eleventh call ever ran.
        list verdicts = [];
        integer i = 0;
        for (; i < 11; i++)
        {
            key k = llHTTPRequest("http://127.0.0.1:@PORT@/cap", [], "");
            verdicts = verdicts + [Zero(k)];
        }
        for (i = 0; i < 11; i++)
        {
            llSay(0, "c" + (string)i + " " + llList2String(verdicts, i));
        }
        llSay(0, "tail");
    }
}
""", CapPort);

    private static string NomoduleScript() => """
default
{
    state_entry()
    {
        // No IHttpRequestModule on the scene: the call answers the all-zeros
        // key before the throttle or the filter (LSLSystemAPI.cs 15052-15054),
        // with no sleep and no shout. Port 9 is never contacted.
        key k = llHTTPRequest("http://127.0.0.1:9/x", [], "");
        llSay(0, "k " + (string)k);
        llSay(0, "tail");
    }
}
""";
}