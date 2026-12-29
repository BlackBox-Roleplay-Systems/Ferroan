// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// url-respond.txt: P4.33b's round trip (Q844b), closing P4.F3.10 (Q374): the
// four calls that answer and read an inbound request - llHTTPResponse,
// llGetHTTPHeader, llSetContentType and osSetContentType - over one script and
// sixteen inbound requests, on one harness and one enabled UrlModule.
//
// The inbound requests reach the pin's real UrlModule.HttpRequestHandler
// (UrlModule.cs 691-822) through an oracle-local IHttpRequest double, because
// the module's own handler is public and takes the request object rather than a
// socket: nothing binds a port, and every line the recording carries - the
// stored headers, x-remote-ip, x-path-info, x-query-string and x-script-url,
// the http_request event the module posts, the stored response code, body and
// type - is the pin's code answering. The script reads eight headers - the four
// the handler writes, content-type under the two spellings a request may use,
// and one no request sends - answers each request once, and answers it twice
// more to show the second and third are ignored (UrlModule.cs 403). One
// request answers 501 rather than 200, so the stored code is the status the
// script chose (UrlModule.cs 420) and not one a replay could hard-code past.
//
// The owner's viewer address is the pin's IsFromOwnersViewerInRegion
// (LSLSystemAPI.cs 15381-15391): the object's owner is a root presence in the
// scene, its TestClient's RemoteAddress is 203.0.113.7, and the request's
// x-remote-ip is either that address (the HTML case stores text/html) or
// another (the same call stores text/plain). Both halves are in the recording,
// beside the MSIE wrap the pin applies to a text/plain answer
// (UrlModule.cs 407-415).
//
// Lines: pin, engine, script (the SHA-256 of url-respond.lsl), then the
// `respond` section. Inside it the module line, the owner line, the grant's own
// `said` line, and per request a `request` line naming what the double sent, the
// script's own `said` lines for that request in order, and a `stored` line
// reading back what the module now holds for it. The random URL code and the
// http port are tokens, as url.txt's are; every check below ran on the real
// values before the normalization. Then `queue` and `runstate`, and then three
// further sections.
//
// Those three are osSetContentType against three `Allow_osSetContentType`
// lines, each on a harness of its own because the gate caches the line it read
// per function (OsslGate.cs 137): the shipped `false`
// (osslDefaultEnable.ini 230), which the gate answers with "osSetContentType
// disabled in region configuration" and stops the script on - a parseable false
// leaves the control at zero, so the threat test is never reached
// (OsslGate.cs 141-152, 206-215); the calling part's own owner key, which the
// gate accepts because it compares the listing against the part the call comes
// from (217-219); and a stranger's key, which it refuses (240-241). None of the
// three registers an IUrlModule, which is the pin's own shape for a region whose
// URL module is absent - the gate runs first and the body's lookup is optional
// (LSLSystemAPI.cs 12683-12685) - so what they witness is the gate and the run
// after it, and the mime each call names is the probe's, so no section can be
// read as the `respond` section's `ossl` request. Each records the config line
// the gate read, the part's owner, the script's SHA-256, the asset the stop's
// shout carries, both says, the status and the queue. url-respond-gate.lsl is
// that script.
//
// url-respond.lsl is the script; url-respond.sha256 is the SHA-256 of
// url-respond.txt alone, which the tool writes for every set (Q432). The Rust
// compare in crates/ferroan-region/tests/url_respond.rs replays every request
// through the region's URL module and the scene's frame, and every gate section
// through the region's own gate.

using System.Collections.Specialized;
using System.IO;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.Scripting.LSLHttp;
using OSHttpServer;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class UrlRespondSet : RecordingSet
    {
        public override string Name => "url-respond";

        public override string Record(string revision, bool yengine) => RunUrlRespond(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("url-respond.lsl", UrlRespondScript),
                ("url-respond-gate.lsl", UrlRespondGateScript),
            };
    }
    // ── The URL answers (P4.33b, P4.F3.10, Q844b) ─────────────────────────────

    /// <summary>
    /// The one script the sixteen inbound requests reach. state_entry asks for a
    /// URL and says the key; the handler ignores the grant event, says the id and
    /// the body it was posted with, reads eight headers - the four the module
    /// writes, content-type under the two spellings a request may use, and one
    /// no request sends - then stores a content type and answers: once for real
    /// and twice more to show both are ignored. The body names what the handler does:
    /// `bad` presses the three calls with a key the module never held and with
    /// NULL_KEY, `html` stores CONTENT_TYPE_HTML (whose outcome the owner's
    /// viewer address decides), `ossl` goes through osSetContentType, `none` and
    /// `first` store nothing and leave the module's own default, any other body is
    /// read as the integer the handler stores, and `first` answers 501 rather than
    /// 200 so the stored code is the status the script chose and not one the
    /// module picked.
    /// </summary>
    private const string UrlRespondScript =
        "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        key k = llRequestURL();\n"
        + "        llSay(0, \"granted \" + (string)k);\n"
        + "    }\n"
        + "    http_request(key id, string method, string body)\n"
        + "    {\n"
        + "        if (method == \"URL_REQUEST_GRANTED\")\n"
        + "            return;\n"
        + "        llSay(0, \"hit \" + (string)id + \" [\" + body + \"]\");\n"
        + "        llSay(0, \"ua [\" + llGetHTTPHeader(id, \"user-agent\") + \"]\");\n"
        + "        llSay(0, \"ct [\" + llGetHTTPHeader(id, \"content-type\") + \"]\");\n"
        + "        llSay(0, \"ct-sent [\" + llGetHTTPHeader(id, \"Content-Type\") + \"]\");\n"
        + "        llSay(0, \"miss [\" + llGetHTTPHeader(id, \"x-not-sent\") + \"]\");\n"
        + "        llSay(0, \"remote [\" + llGetHTTPHeader(id, \"x-remote-ip\") + \"]\");\n"
        + "        llSay(0, \"query [\" + llGetHTTPHeader(id, \"x-query-string\") + \"]\");\n"
        + "        llSay(0, \"path [\" + llGetHTTPHeader(id, \"x-path-info\") + \"]\");\n"
        + "        llSay(0, \"url [\" + llGetHTTPHeader(id, \"x-script-url\") + \"]\");\n"
        + "        if (body == \"bad\")\n"
        + "        {\n"
        + "            llSay(0, \"bad-ua [\" + llGetHTTPHeader(NULL_KEY, \"user-agent\") + \"]\");\n"
        + "            llSetContentType(NULL_KEY, 5);\n"
        + "            llHTTPResponse(NULL_KEY, 200, \"bad\");\n"
        + "        }\n"
        + "        else if (body == \"html\")\n"
        + "            llSetContentType(id, 1);\n"
        + "        else if (body == \"ossl\")\n"
        + "            osSetContentType(id, \"" + UrlRespondProbeMime + "\");\n"
        + "        else if (body != \"none\" && body != \"first\")\n"
        + "            llSetContentType(id, (integer)body);\n"
        + "        llSay(0, \"answered \" + body);\n"
        + "        if (body == \"first\")\n"
        + "            llHTTPResponse(id, 501, \"body \" + body);\n"
        + "        else\n"
        + "            llHTTPResponse(id, 200, \"body \" + body);\n"
        + "        llHTTPResponse(id, 500, \"second\");\n"
        + "        llHTTPResponse(id, 503, \"third\");\n"
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The two ports the section names, as url.txt's are: a section hands the
    /// module unstarted BaseHttpServer instances, so nothing binds and nothing
    /// collides, and the recording replaces both with tokens.
    /// </summary>
    private const int UrlRespondHttpPort = 43733;
    private const int UrlRespondHttpsPort = 43734;

    /// <summary>The part this set's script runs in, and the owner who owns it.
    /// The owner is the avatar whose viewer address the HTML case turns on, so
    /// it is a presence of its own here rather than the shared harness part's.</summary>
    private static readonly UUID UrlRespondPart = new("00000000-0000-0000-0000-000000008441");
    private static readonly UUID UrlRespondOwner = new("00000000-0000-0000-0000-000000008442");

    /// <summary>The owner's viewer address, as the pin reads it: the
    /// TestClient's RemoteEndPoint's Address (TestClient.cs 473-479), which
    /// SceneHelpers.AddScenePresence's CompleteMovement leaves a root agent.</summary>
    private const string UrlRespondViewer = "203.0.113.7";

    /// <summary>The address a stranger's request carries, and the one the HTML
    /// case turns off with: x-remote-ip is the request's own remote endpoint
    /// (UrlModule.cs 764), so this is the double's, not the module's.</summary>
    private const string UrlRespondStranger = "203.0.113.8";

    /// <summary>The mime osSetContentType stores. The pin hands the string
    /// straight to HttpContentType, which stores it under the request and
    /// compares it against no table (OSSL_Api.cs 4561-4566, UrlModule.cs
    /// 378-391), so the recording holds a string no CONTENT_TYPE_* constant
    /// produces and the two calls cannot be read as the same one.</summary>
    private const string UrlRespondProbeMime = "application/x-ferroan-probe";

    /// <summary>
    /// The pin's UrlModule with the two maps the recording reads open to it
    /// (UrlModule.cs 83-84, protected): the URL the grant drew, and the request
    /// data the module now holds for one inbound request. A section hands it an
    /// unstarted BaseHttpServer on its own port before SetupSceneModules runs
    /// the module's Initialise and AddRegion, so AddRegion skips MainServer's
    /// real listener (UrlModule.cs 177-186) and binds nothing.
    /// </summary>
    private sealed class UrlRespondModule : UrlModule
    {
        public UrlRespondModule(IHttpServer http, IHttpServer https)
        {
            m_HttpServer = http;
            m_HttpsServer = https;
        }

        /// <summary>The module's own enabled flag and error string
        /// (UrlModule.cs 87-88, protected), so the run reads the state its
        /// Initialise reached rather than assuming it.</summary>
        public bool Enabled => m_enabled;
        public string Error => m_ErrorStr;

        /// <summary>The two ports off the servers the module holds, which is
        /// where the pin itself reads them for the URL key it builds
        /// (UrlModule.cs 241, 723-726) and for the stored URL's key. The run
        /// reads the same two, so a module that had taken MainServer's listener
        /// instead of the servers handed to it fails here rather than recording
        /// a URL no replay can rebuild.</summary>
        public uint? HttpPort => m_HttpServer?.Port;
        public uint? HttpsPort => m_HttpsServer?.Port;

        /// <summary>How many URLs the grant map holds.</summary>
        public int Urls => m_UrlMap.Count;

        /// <summary>The one URL the grant drew, or null when there is not one.</summary>
        public string GrantedUrl => Urls == 1 ? m_UrlMap.Keys.First() : null;

        /// <summary>What the module holds for one inbound request, or null.</summary>
        public RequestData Stored(UUID request)
            => m_RequestMap.TryGetValue(request, out UrlData url) && url != null
                && url.requests.TryGetValue(request, out RequestData data) ? data : null;
    }

    /// <summary>One inbound request the section sends: the body the script reads
    /// as its instruction, the path the URL is called at after the random code,
    /// the query string, the user agent and the one content-type header the
    /// request sends, and the remote endpoint x-remote-ip is taken from.</summary>
    private sealed record UrlRespondCase(
        string Body,
        string Suffix,
        string Query,
        string UserAgent,
        string SentContentType,
        string Remote);

    /// <summary>
    /// The sixteen requests, in the order the section sends them. The first
    /// presses the three calls with a key the module never held and with
    /// NULL_KEY; the next two are the HTML case with the owner's viewer address
    /// refused and accepted, and the two send content-type under the two
    /// spellings a request may use; the next one stores nothing and calls the
    /// URL with no path after the code; the ten after it walk the
    /// CONTENT_TYPE_* table - seven named mimes, HTML under a stranger's
    /// address, and the two values the table names no arm for; the next goes
    /// through osSetContentType; and the last stores nothing and answers 501 as
    /// its first answer, so the code the module stores is the one the script
    /// chose (UrlModule.cs 403-421) and one a replay that answers 200 always
    /// fails to reach.
    /// </summary>
    private static UrlRespondCase[] UrlRespondCases() => new[]
    {
        new UrlRespondCase("bad", "/probe", "", "SecondLife Viewer", null, UrlRespondStranger),
        new UrlRespondCase("html", "/html", "", MsieViewer, "Content-Type", UrlRespondStranger),
        new UrlRespondCase("html", "/html", "a=1&b=two", "SecondLife Viewer", "content-type", UrlRespondViewer),
        new UrlRespondCase("none", "", "", "SecondLife Viewer", null, UrlRespondViewer),
        new UrlRespondCase("2", "/t2", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("3", "/t3", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("4", "/t4", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("5", "/t5", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("6", "/t6", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("7", "/t7", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("8", "/t8", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("0", "/t0", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("99", "/t99", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("1", "/t1", "", MsieViewer, null, UrlRespondStranger),
        new UrlRespondCase("ossl", "/ossl", "", "SecondLife Viewer", null, UrlRespondViewer),
        new UrlRespondCase("first", "/first", "", "SecondLife Viewer", null, UrlRespondViewer),
    };

    /// <summary>A user agent that is the owner's viewer and an old IE at once,
    /// so the HTML case's own test and the pin's MSIE wrap are both in play and
    /// the recording tells the two apart.</summary>
    private const string MsieViewer = "Mozilla/4.0 (compatible; MSIE 6.0; SecondLife Viewer)";

    /// <summary>The request id each case is posted under. Fixed, so the
    /// recording names them, and distinct from every other set's ids; the
    /// module's map refuses a second request under one id, so each is used
    /// once and the run fails rather than recording a duplicate.</summary>
    private static UUID UrlRespondRequestId(int number)
        => new($"84400000-0000-4000-8000-0000000000{number:D2}");

    private static string RunUrlRespond(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(UrlRespondConfig, withYEngine: yengine);
        RequireEngines(h, yengine);
        RequireUrlRespond(h.Engine.Name == "InWorldz.Phlox", "the run engine is " + h.Engine.Name);
        var module = new UrlRespondModule(
            new BaseHttpServer(UrlRespondHttpPort), new BaseHttpServer(UrlRespondHttpsPort));
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, module);

        var part = new SceneObjectPart(UrlRespondOwner, PrimitiveBaseShape.Default,
            Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = UrlRespondPart,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        // The owner's viewer, as a root agent: the pin's owner test reads the
        // presence's child flag and its client's remote endpoint, and
        // SceneHelpers' CompleteMovement is what leaves it a root.
        var owner = SceneHelpers.AddScenePresence(h.Scene, UrlRespondOwner);
        RequireUrlRespond(owner.IsChildAgent == false, "the owner presence is a child agent");
        RequireUrlRespond(!owner.IsDeleted, "the owner presence is deleted");
        RequireUrlRespond(owner.UUID == UrlRespondOwner,
            "the presence is " + owner.UUID + ", not the owner " + UrlRespondOwner);
        var viewer = (TestClient)owner.ControllingClient;
        viewer.RemoteAddress = IPAddress.Parse(UrlRespondViewer);
        RequireUrlRespond(viewer.RemoteEndPoint.Address.ToString() == UrlRespondViewer,
            "the viewer's endpoint is " + viewer.RemoteEndPoint);

        UUID item = h.RezScriptInto(part, UrlRespondScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => ScriptLines(h).Length >= 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("url-respond did not finish the grant: " + h.Diagnose(item));

        string code = UrlRespondCode(h, module);
        RequireUrlRespond(module.Enabled && module.Error == "",
            "the module is " + (module.Enabled ? "enabled with error \"" + module.Error + "\"" : "disabled"));
        RequireUrlRespond(module.ExternalHostNameForLSL == "localhost",
            "the module host is \"" + module.ExternalHostNameForLSL + "\"");
        RequireUrlRespond(module.HttpPort == (uint)UrlRespondHttpPort,
            "the module http port is " + module.HttpPort);
        RequireUrlRespond(module.TotalUrls == 1000, "the module total is " + module.TotalUrls);

        var body = new StringBuilder();
        Line(body, "section respond");
        Line(body, "module enabled host " + module.ExternalHostNameForLSL
            + " http <http-port> https <https-port> total "
            + module.TotalUrls.ToString(CultureInfo.InvariantCulture));
        Line(body, "owner present " + UrlRespondOwner + " viewer " + UrlRespondViewer
            + " root true deleted false");
        // The grant's own say, read back off the script rather than written from
        // the code: UrlRespondCode has already required the two to agree, so this
        // is the line the replay compares against, not a restatement of it.
        Line(body, "said " + UrlRespondNormalize(ScriptLines(h)[0], code));

        UrlRespondCase[] cases = UrlRespondCases();
        int said = 1;
        for (int i = 0; i < cases.Length; i++)
        {
            UrlRespondCase c = cases[i];
            int before = ScriptLines(h).Length;
            RequireUrlRespond(before == said,
                "the script said " + before + " lines before request " + (i + 1) + ", not " + said);
            int after = said + UrlRespondSays(c);
            body.Append(UrlRespondSend(h, tap, module, item, c, code, UrlRespondRequestId(i + 1), before, after));
            said = after;
        }

        // A fixed window after the last request, as the default run takes, so
        // nothing later is left out, and the run must end where it began.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        RequireUrlRespond(h.RunStateOf(item) == "Waiting",
            "the script is " + h.RunStateOf(item) + " at the end of the run");
        RequireUrlRespond(tap.Queue().Count == 0,
            "the script is left with " + tap.Queue().Count + " queued events");
        RequireUrlRespond(ScriptLines(h).Length == said,
            "the script said " + ScriptLines(h).Length + " lines, not " + said);
        RequireUrlRespond(module.Urls == 1, "the module holds " + module.Urls + " URLs at the end");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(UrlRespondScript))));
        sb.Append(body);
        Line(sb, "queue " + tap.Queue().Count);
        Line(sb, "runstate " + h.RunStateOf(item));
        // The gate's three stances, after the run they gate: each is its own
        // harness, so nothing above them is read with a different line.
        sb.Append(UrlRespondGateSections(yengine));
        return sb.ToString();
    }

    /// <summary>How many lines one request's handler says: the hit, the eight
    /// header reads, and the answer - plus the bad key's own read on the first,
    /// which makes eleven there and ten everywhere else.</summary>
    private static int UrlRespondSays(UrlRespondCase c) => c.Body == "bad" ? 11 : 10;

    /// <summary>
    /// The URL code the module drew for the grant, read back from the map the
    /// grant wrote (UrlModule.cs 262) rather than parsed out of what the script
    /// said, so a wrong URL text fails the run instead of recording.
    /// </summary>
    private static string UrlRespondCode(SchedulerHarness h, UrlRespondModule module)
    {
        string granted = module.GrantedUrl;
        RequireUrlRespond(granted != null, "the module holds " + module.Urls + " URLs, not one");
        string[] said = ScriptLines(h);
        RequireUrlRespond(said.Length == 1 && said[0] == "granted " + UrlRespondKeyOf(granted),
            "the script said \"" + (said.Length == 1 ? said[0] : said.Length + " lines")
            + "\", not the grant's key");
        return UrlRespondKeyOf(granted);
    }

    /// <summary>The code of a URL text the module built: the last segment of
    /// the path, which is the random UUID RequestURL drew.</summary>
    private static string UrlRespondKeyOf(string url)
    {
        int mark = url.LastIndexOf('/');
        RequireUrlRespond(mark >= 0 && Guid.TryParse(url[(mark + 1)..], out _),
            "the URL \"" + url + "\" does not end in a key");
        return url[(mark + 1)..];
    }

    /// <summary>
    /// One inbound request through the pin's own handler: the double is built
    /// from the case, OSHttpRequest wraps it, and UrlModule.HttpRequestHandler
    /// stores it and posts the script's event (UrlModule.cs 691-822). The
    /// handler answers null on the path that stores (UrlModule.cs 809) and an
    /// error response on every path that does not, so a wrong URL key or a
    /// short path fails here rather than recording a request the module refused.
    /// The lines this returns are the request line, the handler's own read of
    /// what it stored, and the script's says for the request.
    /// </summary>
    private static string UrlRespondSend(
        SchedulerHarness h, EventTap tap, UrlRespondModule module, UUID item,
        UrlRespondCase c, string code, UUID request, int saidBefore, int saidAfter)
    {
        string path = "/lslhttp/" + code + c.Suffix;
        var headers = new NameValueCollection();
        if (c.SentContentType != null)
            headers[c.SentContentType] = UrlRespondSentValue(c.SentContentType);
        headers["user-agent"] = c.UserAgent;
        var sent = new UrlRespondRequest(
            new Uri("http://localhost" + path + (c.Query.Length == 0 ? "" : "?" + c.Query)),
            UrlRespondQuery(c.Query), headers, c.Body, IPAddress.Parse(c.Remote));

        // The pin's own handler: it stores the request under the id, writes the
        // four headers of its own, and posts the script's event.
        OSHttpResponse response = module.HttpRequestHandler(request, new OSHttpRequest(sent));
        RequireUrlRespond(response == null,
            "the handler refused the request with status "
            + (response == null ? "null" : response.StatusCode.ToString(CultureInfo.InvariantCulture)));

        // The handler's three answers land after its last say, so the run is
        // pumped to its end and not to the line count alone.
        RequireUrlRespond(tap.PumpUntil(
                () => ScriptLines(h).Length >= saidAfter && h.RunStateOf(item) == "Waiting", Cap),
            "the script did not finish request " + c.Body);

        RequestData stored = module.Stored(request);
        RequireUrlRespond(stored != null, "the module holds nothing for request " + c.Body);
        RequireUrlRespond(stored.headers.Count == UrlRespondHeaderCount(c),
            "the module stored " + stored.headers.Count + " headers for request " + c.Body
            + ", not " + UrlRespondHeaderCount(c));

        var sb = new StringBuilder();
        Line(sb, "request " + c.Body + " id " + request
            + " uri " + UrlRespondNormalize(path, code)
            + " query " + UrlRespondQuote(c.Query)
            + " ua " + UrlRespondQuote(c.UserAgent)
            + " sent " + UrlRespondQuote(c.SentContentType ?? "")
            + " remote " + UrlRespondQuote(c.Remote)
            + " body " + UrlRespondQuote(c.Body));
        string[] said = ScriptLines(h);
        for (int i = saidBefore; i < saidAfter; i++)
            Line(sb, "said " + UrlRespondNormalize(said[i], code));
        Line(sb, "stored " + c.Body + " type " + UrlRespondQuote(stored.responseType)
            + " code " + stored.responseCode.ToString(CultureInfo.InvariantCulture)
            + " body " + UrlRespondQuote(stored.responseBody ?? "")
            + " sent " + (stored.responseSent ? "true" : "false")
            + " done " + (stored.requestDone ? "true" : "false")
            + " headers " + stored.headers.Count.ToString(CultureInfo.InvariantCulture)
            + " ip " + UrlRespondQuote(UrlRespondHeader(stored, "x-remote-ip"))
            + " path " + UrlRespondQuote(UrlRespondHeader(stored, "x-path-info"))
            + " query " + UrlRespondQuote(UrlRespondHeader(stored, "x-query-string"))
            + " url " + UrlRespondNormalize(UrlRespondHeader(stored, "x-script-url"), code));
        return sb.ToString();
    }

    /// <summary>The value one header of the stored request holds, or the empty
    /// string when the module did not write it: the four of its own are always
    /// written (UrlModule.cs 774-783), and a missing one is the failure this
    /// reads.</summary>
    private static string UrlRespondHeader(RequestData stored, string name)
        => stored.headers.TryGetValue(name, out string value) ? value : "";

    /// <summary>The value the request sent under the one content-type header it
    /// carries. The two spellings differ on purpose: the module stores a header
    /// under the name the request sent (UrlModule.cs 751-757) and
    /// GetHttpHeader lowercases the name it looks up (UrlModule.cs 442), so a
    /// request that sent `Content-Type` is unreadable under either spelling,
    /// while one that sent `content-type` reads back under both.</summary>
    private static string UrlRespondSentValue(string sent)
        => sent == "Content-Type" ? "text/plain" : "text/xml";

    /// <summary>How many headers the module stores for one request: the ones
    /// the double sent, plus x-query-string, x-remote-ip, x-path-info and
    /// x-script-url (UrlModule.cs 749-783).</summary>
    private static int UrlRespondHeaderCount(UrlRespondCase c)
        => (c.SentContentType == null ? 0 : 1) + 1 + 4;

    /// <summary>The query string as a NameValueCollection, in the order the
    /// case names it: the module reads it by index and joins the pairs with
    /// `&` (UrlModule.cs 760-777), so the order it stores is the order sent.</summary>
    private static NameValueCollection UrlRespondQuery(string text)
    {
        var query = new NameValueCollection();
        if (text.Length == 0)
            return query;
        foreach (string pair in text.Split('&'))
        {
            int mark = pair.IndexOf('=');
            if (mark < 0)
                query.Add(pair, "");
            else
                query.Add(pair[..mark], pair[(mark + 1)..]);
        }
        return query;
    }

    /// <summary>
    /// The oracle's own IHttpRequest: what OSHttpRequest and the module read off
    /// a request and nothing else. The pin's own test double for this interface
    /// is commented out at its source (TestHttpRequest.cs 31-152) and its
    /// QueryString is a type the interface no longer names, so the section
    /// carries its own; the body is a stream the handler reads and disposes
    /// (UrlModule.cs 795-805), and the remote endpoint is what x-remote-ip is
    /// taken from (UrlModule.cs 781).
    /// </summary>
    private sealed class UrlRespondRequest : IHttpRequest
    {
        public UrlRespondRequest(Uri uri, NameValueCollection query, NameValueCollection headers,
            string body, IPAddress remote)
        {
            Uri = uri;
            QueryString = query;
            Headers = headers;
            UriPath = uri.AbsolutePath;
            Method = "GET";
            HttpVersion = "HTTP/1.1";
            Body = new MemoryStream(Encoding.UTF8.GetBytes(body));
            ContentLength = (int)Body.Length;
            RemoteIPEndPoint = new IPEndPoint(remote, 50600);
            LocalIPEndPoint = new IPEndPoint(IPAddress.Loopback, UrlRespondHttpPort);
        }

        public string[] AcceptTypes => Array.Empty<string>();
        public uint ID => 0;
        public Stream Body { get; set; }
        public ConnectionType Connection { get; set; }
        public IHttpClientContext Context => null;
        public int ContentLength { get; set; }
        public RequestCookies Cookies => null;
        public NameValueCollection Headers { get; }
        public string HttpVersion { get; set; }
        public bool IsAjax => false;
        public string Method { get; set; }
        public NameValueCollection QueryString { get; }
        public Uri Uri { get; set; }
        public string UriPath { get; set; }
        public void AddHeader(string name, string value) => Headers[name] = value;
        public int AddToBody(byte[] bytes, int offset, int length) => length;
        public void Clear() { }
        public void SetCookies(RequestCookies cookies) { }
        public IPEndPoint LocalIPEndPoint { get; }
        public IPEndPoint RemoteIPEndPoint { get; }
        public double ArrivalTS { get; set; }
    }

    // ── The gate's three stances ───────────────────────────────────────────────

    /// <summary>The asset the three gate sections rez with, pinned for the
    /// reason Ossl.cs pins one: the stop's shout carries it, so a random asset
    /// would make the section reproduce as a different line on every run.</summary>
    private static readonly UUID UrlRespondGateAsset = new("00000000-0000-0000-0000-000000008444");

    /// <summary>The key the stranger's stance lists: one no part of the run
    /// holds, so the listing refuses the part the call comes from and not the
    /// part it names.</summary>
    private static readonly UUID UrlRespondStrangerOwner = new("00000000-0000-0000-0000-000000008445");

    /// <summary>The key the gate script's call names, the next in this set's own
    /// block (UrlRespondRequestId). It parses, so the accepted stance reaches
    /// the body and not the parse refusal at LSLSystemAPI.cs 12684; no
    /// IUrlModule is registered on these three scenes, so the body's own
    /// optional lookup finds none and stores nothing, and what a section records
    /// is the gate and the run after it.</summary>
    private const string UrlRespondGateKey = "84400000-0000-4000-8000-000000000017";

    /// <summary>One gated call, said before and said after. The pair is the
    /// witness in both directions: a refusal is a missing second line and a
    /// stopped script, and the run going on is the accepted stance's only
    /// observation, since no module is registered for the body to store into.
    /// The mime is the probe's, so these three and the `respond` section's
    /// `ossl` request cannot be read as the same call.</summary>
    private const string UrlRespondGateScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osSetContentType(\"" + UrlRespondGateKey + "\", \"" + UrlRespondProbeMime + "\");\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    /// <summary>One gate stance: the name the recording gives its section, the
    /// `Allow_osSetContentType` line the gate reads, whether the pin's run stops
    /// the script, and the gate's own reason when it does.</summary>
    private sealed record UrlRespondGate(string Name, string Line, bool Refused, string Reason);

    /// <summary>The three stances, each with the OsslGate.cs line that answers
    /// it. A parseable `false` leaves the control at zero, which is answered
    /// before the threat test is reached (141-152, 206-215); a UUID listing sets
    /// OWNERUUID and is accepted only when it holds the *calling part's* owner
    /// (217-219), which is the read the review's first FIX changed on this side;
    /// a listing that holds no part of the run ends at the CREATORUUID test
    /// (240-241). The master switch is on in all three, so none of them can be
    /// read as the master switch's refusal.</summary>
    private static UrlRespondGate[] UrlRespondGates() => new[]
    {
        new UrlRespondGate("gate-shipped", "false", true,
            "osSetContentType disabled in region configuration"),
        new UrlRespondGate("gate-owner-listed", UrlRespondOwner.ToString(), false, null),
        new UrlRespondGate("gate-stranger", UrlRespondStrangerOwner.ToString(), true,
            "osSetContentType permission denied"),
    };

    /// <summary>One gate stance's config: the master switch on and the
    /// function's own line as the stance names it. Nothing else is needed,
    /// because no module is registered on these three scenes.</summary>
    private static Action<IConfigSource> UrlRespondGateConfig(string line) => cfg =>
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("AllowOSFunctions", "true");
        ossl.Set("Allow_osSetContentType", line);
    };

    /// <summary>The three gate sections, each on a harness of its own. The
    /// harness rez's into a prim of its own whose owner it draws at random, and
    /// the gate compares the listing against the owner of the part the call
    /// comes from, so the stance is the owner that prim is made to carry before
    /// the rez; the asset is pinned for the reason Ossl.cs pins one, and the
    /// replay starts its own script under that same asset, which is what lets it
    /// compare the stop's shout byte for byte.</summary>
    private static string UrlRespondGateSections(bool yengine)
    {
        var sb = new StringBuilder();
        foreach (UrlRespondGate gate in UrlRespondGates())
        {
            using var h = new SchedulerHarness(UrlRespondGateConfig(gate.Line), withYEngine: yengine);
            RequireEngines(h, yengine);
            RequireUrlRespond(h.Engine.Name == "InWorldz.Phlox", "the run engine is " + h.Engine.Name);
            h.Prim.OwnerID = UrlRespondOwner;

            UUID item = h.RezScript(UrlRespondGateScript, UrlRespondGateAsset);
            var tap = new EventTap(h, item);
            string state = gate.Refused ? "Killed" : "Waiting";
            // Both says in either stance: the second is the stop shout where the
            // gate refuses and `after` where it accepts, so the pump ends on the
            // observation the section is about rather than on the state alone.
            if (!tap.PumpUntil(() => h.RunStateOf(item) == state && h.SaidOn.Count == 2, Cap))
                throw new InvalidOperationException(gate.Name + " did not finish: " + h.Diagnose(item));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            RequireUrlRespond(h.RunStateOf(item) == state,
                gate.Name + " left the script " + h.RunStateOf(item));
            RequireUrlRespond(h.SaidOn.Count == 2,
                gate.Name + " said " + h.SaidOn.Count + " lines, not two");
            RequireUrlRespond(!h.IsOnRunQueue(item), gate.Name + " left the script on the run queue");
            RequireUrlRespond(h.SaidOn[0].Channel == 0 && h.SaidOn[0].Message == "before",
                gate.Name + " first said \"" + h.SaidOn[0].Message + "\" on channel " + h.SaidOn[0].Channel);

            (int channel, string message) second = h.SaidOn[1];
            if (gate.Refused)
            {
                RequireUrlRespond(second.channel == global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL,
                    gate.Name + " stop shout is on channel " + second.channel);
                RequireUrlRespond(
                    second.message.Contains(UrlRespondGateAsset.ToString(), StringComparison.Ordinal),
                    gate.Name + " stop shout does not carry the asset: " + second.message);
                RequireUrlRespond(
                    second.message.EndsWith("OSSL Permission Error: " + gate.Reason, StringComparison.Ordinal),
                    gate.Name + " stop shout ends \"" + second.message + "\"");
            }
            else
            {
                RequireUrlRespond(second.channel == 0 && second.message == "after",
                    gate.Name + " second said \"" + second.message + "\" on channel " + second.channel);
            }

            string status = h.StatusOf(item);
            if (gate.Refused)
            {
                RequireUrlRespond(status.Contains("RunState=Killed", StringComparison.Ordinal)
                    && status.Contains("GeneralEnable=False", StringComparison.Ordinal)
                    && status.Contains("terminated=OSSL Permission Error: " + gate.Reason, StringComparison.Ordinal),
                    gate.Name + " status is " + status);
            }
            else
            {
                RequireUrlRespond(status.Contains("RunState=Waiting", StringComparison.Ordinal),
                    gate.Name + " status is " + status);
            }

            Line(sb, "section " + gate.Name);
            Line(sb, "config AllowOSFunctions true Allow_osSetContentType " + gate.Line);
            Line(sb, "part " + UrlRespondOwner);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(UrlRespondGateScript))));
            Line(sb, "asset " + UrlRespondGateAsset);
            foreach (var (sayChannel, message) in h.SaidOn)
                Line(sb, "said " + sayChannel + " " + message);
            Line(sb, "status " + status);
            Line(sb, "on-run-queue false");
        }
        return sb.ToString();
    }

    /// <summary>The [Network], [LL-Functions] and [OSSL] sections the run
    /// names: the host localhost, the run's two ports, a total of 1000 URLs, and
    /// the OSSL master switch on with osSetContentType's own line true, which
    /// the `ossl` request needs in order to reach the module. The harness does
    /// not load the shipped osslDefaultEnable.ini, whose line 230 sets that line
    /// false, so this section says what it means; the three gate sections below
    /// carry the shipped line and the two listings, and are what witness the
    /// refusals the shipped file makes.</summary>
    private static Action<IConfigSource> UrlRespondConfig => cfg =>
    {
        var network = cfg.AddConfig("Network");
        network.Set("ExternalHostNameForLSL", "localhost");
        network.Set("http_listener_port", UrlRespondHttpPort.ToString(CultureInfo.InvariantCulture));
        network.Set("https_listener", "true");
        network.Set("https_port", UrlRespondHttpsPort.ToString(CultureInfo.InvariantCulture));
        cfg.AddConfig("LL-Functions").Set("max_external_urls_per_simulator", "1000");
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("AllowOSFunctions", "true");
        ossl.Set("Allow_osSetContentType", "true");
    };

    /// <summary>
    /// The recorded text with the values that do not reproduce replaced by
    /// tokens: the module's random URL code becomes &lt;code&gt; everywhere it
    /// appears - the grant's key, the path the requests were sent to and the
    /// x-script-url header - and the http port becomes its token. Every check
    /// above ran on the real values before this ran.
    /// </summary>
    private static string UrlRespondNormalize(string text, string code) => text
        .Replace(code, "<code>")
        .Replace("localhost:" + UrlRespondHttpPort.ToString(CultureInfo.InvariantCulture) + "/",
            "localhost:<http-port>/");

    /// <summary>A recorded string value, quoted, with the two characters that
    /// would end it escaped: the response bodies carry the pin's own HTML
    /// escaping and the probe mime carries neither.</summary>
    private static string UrlRespondQuote(string value)
        => "\"" + value.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";

    private static void RequireUrlRespond(bool ok, string problem)
    {
        if (!ok) throw new InvalidOperationException("script oracle url-respond: " + problem);
    }
}