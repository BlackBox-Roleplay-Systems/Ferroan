// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The recording itself: the pin's inbound script address listener started in a
// process of ours, the cases written over a loopback socket, and every answer
// kept byte for byte.

using System.Net.Security;
using System.Reflection;
using System.Security.Authentication;
using System.Security.Cryptography.X509Certificates;

namespace Ferroan.UrlListenerOracle;

/// <summary>
/// Starts the pin's listener and records what it answers.
///
/// <para>
/// The listener is the pin's own: <c>BaseHttpServer</c> bound to the loopback
/// address, with the pin's <c>UrlModule</c> seated on a real test scene and real
/// Phlox engine beside it, and one LSL script rez'd into a real prim. The module
/// takes its two servers by injection rather than from <c>MainServer</c>:
/// <c>AddRegion</c> only reaches for the simulator's own listener when
/// <c>m_HttpServer</c> is null (UrlModule.cs 177-187), so handing it servers
/// built here leaves every byte of every answer coming from the pin's code on a
/// socket of ours, on a port the runner allocated for this run.
/// </para>
///
/// <para>
/// Nothing here changes the pin. The cases are written by the recorder and read
/// back over a raw socket, so what is recorded is what the listener put on the
/// wire and not what a client library made of it.
/// </para>
/// </summary>
internal sealed class Recorder : IDisposable
{
    /// <summary>The prim the script lives in, and the avatar that owns it. Both fixed.</summary>
    private static readonly UUID Source = new("00000000-0000-0000-0000-000000001111");

    private static readonly UUID Owner = new("00000000-0000-0000-0000-000000002222");

    private static readonly Vector3 PrimAt = new(12.5f, 40f, 23f);

    /// <summary>
    /// The second prim's fixed key and where it stands. Both are made for the last
    /// two cases alone, and <see cref="Cases"/> says why.
    ///
    /// <para>
    /// Its key and its name reach the fixture in the answers' own
    /// <c>X-SecondLife-Object-Key</c> and <c>X-SecondLife-Object-Name</c> headers,
    /// and its position in <c>X-SecondLife-Local-Position</c>, so a reader can tell
    /// which of the two objects answered without reading the run's logs: the last
    /// two cases name this one. That is a fact the recording carries and not only
    /// the run, which is the point of giving the at-limit upload a prim of its own
    /// rather than a second script in the first prim's inventory.
    /// </para>
    /// </summary>
    private static readonly UUID LimitSource = new("00000000-0000-0000-0000-000000003333");

    private static readonly Vector3 LimitAt = new(42.5f, 40f, 23f);

    /// <summary>
    /// The bound <c>HttpRequestParser.OnHeader</c> puts on a request body, written
    /// as the pin writes it and not as a number: the check is
    /// <c>m_bodyBytesLeft &gt; 64 * 1024 * 1204</c>, so this many bytes are the
    /// last ones allowed and one more is refused.
    /// </summary>
    private const int BodyBound = 64 * 1024 * 1204;

    /// <summary>
    /// The bound <c>HttpRequest.MAXCONTENTLENGTH</c> puts on the same body, and
    /// the one the recording shows is never reached: the parser's smaller bound
    /// fires on the header first, so the 413 branch below it is dead.
    /// </summary>
    private const int RequestBound = 250 * 1024 * 1024;

    /// <summary>
    /// The bound <c>HttpRequestParser.OnFirstLine</c> puts on a request URI: it
    /// throws once the URI runs past this many characters.
    /// </summary>
    private const int UriBound = 4196;

    /// <summary>
    /// The ceiling on a body the script can be handed at all, and the second of
    /// the two bounds a body runs into. <c>MemoryInfo.MAX_MEMORY</c> is
    /// <c>0x20000</c> — 131,072 bytes for one script, a constant with no
    /// configuration behind it (MemoryInfo.cs 26) — and the VM accounts a string
    /// as <c>4 + length × 2</c> bytes (MemoryCalc.cs 45-46), so a body of 65,536
    /// characters is 131,076 accounted bytes and is over the ceiling before the
    /// script's own state is counted. That arithmetic is the constant's whole
    /// justification and no more: it puts 65,536 over the ceiling and says
    /// nothing about a string limit, since <c>4 + 65,535 × 2</c> is 131,074 and
    /// over it too, so the largest string it allows is 65,534. The pin holds no
    /// limit of its own to cite instead — the Phlox tree's one <c>65535</c> is
    /// <c>OS_ATTACH_MSG_ALL</c>'s <c>-65535</c> (DefaultConstants.cs 998), and
    /// MMRScriptTokenize.cs 66's <c>MAX_STRING_LEN</c> is 4096, the tokeniser's
    /// bound on a literal and not a runtime one — so this names the body the
    /// case sends and stops there.
    /// </summary>
    private const int BodyOverScriptMemory = 64 * 1024;

    /// <summary>An address in the shape the pin dispatches on that no script was ever granted.</summary>
    private const string UnknownCode = "00000000-0000-0000-0000-000000009999";

    private const string Agent = "ferroan-url-listener";

    private const string EndEof = "eof";
    private const string EndCap = "cap";
    private const string EndReset = "reset";
    private const string EndTls = "tls";

    /// <summary>A read that must finish quickly, for an answer the pin gives at once.</summary>
    private static readonly TimeSpan Quick = TimeSpan.FromSeconds(20);

    /// <summary>A read that must outlast the pin's own script time limit.</summary>
    private static readonly TimeSpan Long = TimeSpan.FromSeconds(120);

    /// <summary>
    /// The most bytes one answer may accumulate in the recorder's buffer. The
    /// <c>TimeSpan</c> a caller passes bounds how long a read may take; this
    /// bounds how much it may hold, because a poll loop with a deadline and no
    /// byte limit grows for as long as the peer keeps talking. The longest of the
    /// thirty-eight recorded answers is 625 characters of escaped text, and an escape
    /// is never shorter than the byte it stands for, so no answer in the recording
    /// is more than 625 bytes and a megabyte is over a thousand times that: the
    /// bound cannot truncate a case the pin answers. If a
    /// later pin ever did answer more, the read would stop with the recorder's cap
    /// and <c>verify</c> would say so, rather than the recording carrying a
    /// fragment of an answer as though it were the whole of one.
    /// </summary>
    private const int AnswerBound = 1024 * 1024;

    /// <summary>
    /// The script the recording is answered by, and it is rez'd <em>twice</em>: once
    /// into the prim the constructor makes, and once more into the second prim the
    /// last two cases are answered from, because the case before those stops the
    /// first script and a stopped script stays stopped until it is reset
    /// (<c>PhloxExecutionScheduler.cs</c> 3452-3477). The source is one constant and
    /// not two so that the lines the second script says are the lines every other
    /// case records, and the two are read against each other.
    ///
    /// <para>
    /// It asks for three addresses, keeps
    /// them, and answers whatever reaches it — except on the thirteen paths whose
    /// whole point is that it does not answer, that it answers with a status or a
    /// content type of its own choosing, or that it releases an address instead of
    /// answering one.
    /// </para>
    ///
    /// <para>
    /// The three addresses are learned from the <c>URL_REQUEST_GRANTED</c> events
    /// and not from the three calls: <c>llRequestURL</c> answers with the request's
    /// code and not with the address (LSLSystemAPI.cs 15393, UrlModule.cs 223-284,
    /// which returns the code and puts the address in the event's body), so a script
    /// that said what the call returned would record a code where the recording
    /// needs an address. The events carry <c>url + "/"</c> and arrive in the order
    /// the calls were made, so the two plain addresses are told apart by value and
    /// not by position.
    /// </para>
    ///
    /// <para>
    /// The script releases the plain address the request did <em>not</em> arrive
    /// on, and tells which that is by comparing the request's own
    /// <c>x-script-url</c> against the first and the third address it was granted.
    /// Releasing the address a request arrived on loses that request's answer — a
    /// run that tried it recorded no answer and a cap, and every case after it a
    /// 404. Letting the recorder choose instead made the recording differ between
    /// runs, because which of the two plain addresses is granted first is a fact
    /// about two random UUIDs and not about the script; deciding it here, from the
    /// address the request came in on, makes both the request and the address
    /// released the same in every run.
    /// </para>
    ///
    /// <para>
    /// The list is declared above <c>default</c> and not inside it: the pin's
    /// grammar takes a declaration only among the top-level statements and takes
    /// nothing but event definitions inside a state block (LSL.g4 34-55,
    /// <c>stateBlockContent : eventDef</c>), so a list declared inside the block is
    /// two syntax errors and the script never runs at all.
    /// </para>
    ///
    /// <para>
    /// The release target is chosen with an <c>if</c> and not with the conditional
    /// operator, which the pinned grammar does not have: its expression chain runs
    /// from <c>expression</c> down to <c>primary</c> in fifteen rules and none of
    /// them is a conditional, and no rule anywhere in the grammar uses <c>?</c> or
    /// <c>:</c> as a token, so ANTLR has no token to recognise (LSL.g4 128-204). A
    /// script that wrote <c>(a == here) ? third : first</c> failed to compile with
    /// <c>token recognition error at: '?'</c>, the same for <c>':'</c>, and a
    /// <c>no viable alternative</c> over the whole statement, so no address was
    /// granted and the recording died before its first case. That is a gap in the
    /// pin and not in LSL, where the operator is ordinary; it is recorded in
    /// <c>docs/found/Q925.md</c>.
    /// </para>
    ///
    /// <para>
    /// Every request that reaches the script produces two lines and not one. The
    /// first is what the module put into the request's own <c>x-</c> headers; the
    /// second reads back the seven fields a listener has to expose for the script
    /// to be of any use to a viewer, and the point of it is that the pin does not
    /// treat those seven alike. <c>HttpRequest.AddHeader</c> (303-408) consumes
    /// <c>accept</c>, <c>content-length</c> and <c>host</c> into its own
    /// properties and adds nothing to <c>m_headers</c>, so
    /// <c>llGetHTTPHeader</c> answers <c>string.Empty</c> for all three
    /// (UrlModule.cs 435-451 tries the lower-cased name and falls back to empty);
    /// <c>user-agent</c> falls to the <c>default</c> arm, because its own case sits
    /// inside the comment block at 392-403, and is stored; and <c>remote_addr</c>
    /// and <c>remote_port</c> are added by <c>HttpClientContext.OnRequestLine</c>
    /// (185-192) from the endpoint of the peer that connected — the field is named
    /// <c>LocalIPEndPoint</c> and holds the client's, as the constructor's
    /// documentation of its parameter says (97-109) — so they are stored too. A
    /// listener that exposed <c>Host</c> and <c>Accept</c> and lost the two
    /// endpoint fields would answer the first line exactly as one that lost
    /// nothing does, which is why the second line exists.
    /// </para>
    ///
    /// <para>
    /// Both lines are bounded, and that is not decoration. The pin caps a chat
    /// message at 1,024 bytes (<c>llSay</c>'s <c>CapChatBytes</c>,
    /// LSLSystemAPI.cs 1541 and 1563-1570)
    /// before the recorder ever sees it, so a line that runs past the cap is
    /// recorded as its first 1,024 bytes and everything after them is gone. The
    /// first version echoed <c>x-path-info</c> whole, and the at-limit URI case
    /// carries a 4,151-character path: the cut landed inside the run of <c>a</c>
    /// that follows the granted address, so the run's count depended on how many
    /// digits the listener's port had, and the fixture changed between a four-digit
    /// and a five-digit port with nothing in the recording having altered. Every
    /// variable-length field is now echoed as at most 64 characters with its length
    /// beside it, which puts the longest line near 350 characters and leaves no
    /// case within a factor of three of the cap.
    /// </para>
    ///
    /// <para>
    /// The eight <c>llSetContentType</c> cases are the eight constants of
    /// <c>SlConst.cs</c> 48-55 and no more, because that call takes an integer and
    /// its switch has no image arm (LSLSystemAPI.cs 15354-15374). HTML is recorded
    /// too and comes back <c>text/plain</c>: the pin serves text and html only to
    /// the object's own owner in the region, and the gate that checks it needs an
    /// owner present whose viewer sent the request (LSLSystemAPI.cs 15381-15390),
    /// which a recording over a raw socket cannot have.
    /// </para>
    ///
    /// <para>
    /// <c>image/png</c> is reachable after all, and recorded — not through that
    /// enum but through <c>osSetContentType</c> (LSLSystemAPI.cs 12681-12686),
    /// which takes the MIME string verbatim and hands it to
    /// <c>UrlModule.HttpContentType</c> (UrlModule.cs 378-391) with no table
    /// behind it. The earlier version of this comment concluded from the missing
    /// enum constant that no script could serve an image, which conflated the two
    /// calls; the enum bounds <c>llSetContentType</c> and nothing else.
    /// </para>
    ///
    /// <para>
    /// That call is gated, though: <c>OsslCheck(TlSevere, "osSetContentType")</c>
    /// against a gate whose default threat level is <c>VeryLow</c> (OsslGate.cs
    /// 96-108), which would refuse it. So the recorder grants the one function in
    /// the <c>[OSSL]</c> section — <c>Allow_osSetContentType = true</c> sets
    /// <c>AllowedControlFlags.ALL</c> and the gate then permits it whatever the
    /// threat level (OsslGate.cs 138-149 and 214) — and adding that section is
    /// what the harness's <c>configure</c> hook is documented for
    /// (SchedulerHarness.cs 52). A content type holding <c>image</c> sends the
    /// answer down the binary arm (PollServiceHttpRequest.cs 160-171), which
    /// base64-decodes the script's reply, so the case answers <c>AQID</c> and the
    /// wire carries the three bytes <c>01 02 03</c> and a length of 3.
    /// </para>
    /// </summary>
    private const string Script =
        "list mine = [];\n"
        + "\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llRequestURL();\n"
        + "        llRequestSecureURL();\n"
        + "        llRequestURL();\n"
        + "    }\n"
        + "    http_request(key id, string status, string body)\n"
        + "    {\n"
        + "        if (status == \"URL_REQUEST_GRANTED\")\n"
        + "        {\n"
        + "            mine += [body];\n"
        + "            llSay(0, \"granted [\" + body + \"]\");\n"
        + "            return;\n"
        + "        }\n"
        + "        if (status == \"URL_REQUEST_DENIED\")\n"
        + "        {\n"
        + "            llSay(0, \"denied [\" + body + \"]\");\n"
        + "            return;\n"
        + "        }\n"
        + "        string here = llGetHTTPHeader((string)id, \"x-script-url\");\n"
        + "        string path = llGetHTTPHeader((string)id, \"x-path-info\");\n"
        + "        string query = llGetHTTPHeader((string)id, \"x-query-string\");\n"
        + "        string from = llGetHTTPHeader((string)id, \"x-remote-ip\");\n"
        + "        llSay(0, \"saw \" + status + \" \" + (string)id + \" at \" + here + \" pathlen \" + (string)llStringLength(path) + \" path [\" + llGetSubString(path, 0, 63) + \"] querylen \" + (string)llStringLength(query) + \" query [\" + llGetSubString(query, 0, 63) + \"] from \" + from + \" bytes \" + (string)llStringLength(body) + \" body [\" + llGetSubString(body, 0, 63) + \"]\");\n"
        + "        llSay(0, \"hdr host [\" + llGetHTTPHeader((string)id, \"host\") + \"] accept [\" + llGetHTTPHeader((string)id, \"accept\") + \"] clen [\" + llGetHTTPHeader((string)id, \"content-length\") + \"] ua [\" + llGetHTTPHeader((string)id, \"user-agent\") + \"] raddr [\" + llGetHTTPHeader((string)id, \"remote_addr\") + \"] rport [\" + llGetHTTPHeader((string)id, \"remote_port\") + \"] xferroan [\" + llGetHTTPHeader((string)id, \"x-ferroan-case\") + \"]\");\n"
        + "        if (path == \"/silent\")\n"
        + "            return;\n"
        + "        if (path == \"/release-other\")\n"
        + "        {\n"
        + "            string first = llList2String(mine, 0);\n"
        + "            string third = llList2String(mine, 2);\n"
        + "            string target = first;\n"
        + "            if (llGetSubString(first, 0, llStringLength(first) - 2) == here)\n"
        + "                target = third;\n"
        + "            llReleaseURL(target);\n"
        + "            llSay(0, \"released \" + target);\n"
        + "            llHTTPResponse((string)id, 200, \"released\");\n"
        + "            return;\n"
        + "        }\n"
        + "        if (path == \"/json\") { llSetContentType((string)id, 5); llHTTPResponse((string)id, 200, \"json=1\"); return; }\n"
        + "        if (path == \"/xml\") { llSetContentType((string)id, 2); llHTTPResponse((string)id, 200, \"<xml>1</xml>\"); return; }\n"
        + "        if (path == \"/xhtml\") { llSetContentType((string)id, 3); llHTTPResponse((string)id, 200, \"xhtml=1\"); return; }\n"
        + "        if (path == \"/atom\") { llSetContentType((string)id, 4); llHTTPResponse((string)id, 200, \"atom=1\"); return; }\n"
        + "        if (path == \"/llsd\") { llSetContentType((string)id, 6); llHTTPResponse((string)id, 200, \"llsd=1\"); return; }\n"
        + "        if (path == \"/form\") { llSetContentType((string)id, 7); llHTTPResponse((string)id, 200, \"form=1\"); return; }\n"
        + "        if (path == \"/rss\") { llSetContentType((string)id, 8); llHTTPResponse((string)id, 200, \"rss=1\"); return; }\n"
        + "        if (path == \"/html\") { llSetContentType((string)id, 1); llHTTPResponse((string)id, 200, \"<html>1</html>\"); return; }\n"
        + "        if (path == \"/binary\") { osSetContentType((string)id, \"image/png\"); llHTTPResponse((string)id, 200, \"AQID\"); return; }\n"
        + "        if (path == \"/moved\") { llHTTPResponse((string)id, 301, \"moved by the script\"); return; }\n"
        + "        if (path == \"/boom\") { llHTTPResponse((string)id, 500, \"the script failed\"); return; }\n"
        + "        llHTTPResponse((string)id, 200, \"hello from the script\");\n"
        + "    }\n"
        + "}\n";

    private readonly int httpPort;
    private readonly int httpsPort;
    private readonly SchedulerHarness harness;
    private readonly BaseHttpServer http;
    private readonly BaseHttpServer https;
    private readonly Certificate.Issue certificate;
    private readonly UUID scriptItem;
    private readonly List<Entry> entries = new();

    /// <summary>The two plain addresses, ordered by value so the grant order cannot matter.</summary>
    private string plainA = string.Empty;

    private string plainB = string.Empty;

    private string secure = string.Empty;

    /// <summary>The address the script released, learned from what the script said.</summary>
    private string released = string.Empty;

    /// <summary>The prim the script was rez'd into, kept for a failed run's inventory check.</summary>
    private SceneObjectPart rezPart;

    /// <summary>
    /// The second prim, the second script and the one plain address that script was
    /// granted, all three made for the last two cases. <see cref="Cases"/> says why
    /// they exist and <see cref="RezLimitScript"/> how.
    /// </summary>
    private SceneObjectPart limitPart;

    private UUID limitScript;

    private string limitCode = string.Empty;

    public Recorder(int httpPort, int httpsPort)
    {
        this.httpPort = httpPort;
        this.httpsPort = httpsPort;
        certificate = Certificate.Make();
        try
        {
            Action<IConfigSource> configure = config =>
            {
                var network = config.AddConfig("Network");
                network.Set("ExternalHostNameForLSL", Certificate.HostName);
                network.Set("http_listener_port", httpPort.ToString(CultureInfo.InvariantCulture));
                network.Set("https_listener", "true");
                network.Set("https_port", httpsPort.ToString(CultureInfo.InvariantCulture));
                config.AddConfig("LL-Functions")
                    .Set("max_external_urls_per_simulator", "100");

                // The one OSSL function the script calls. osSetContentType is
                // TlSevere (LSLSystemAPI.cs 12683) and the gate's default threat
                // level is VeryLow (OsslGate.cs 96-108), so without a grant of its
                // own the call is refused and the script stops where the recording
                // needs it to answer; Allow_<function> = true sets
                // AllowedControlFlags.ALL and the gate then permits it whatever the
                // level (OsslGate.cs 138-149 and 214). Adding an [OSSL] section
                // is what this hook is documented for (SchedulerHarness.cs 52), and
                // on the Phlox path nothing else reads it: OsslGate.cs 93 is the
                // only reader, and the engine's own section is the fallback it uses
                // when the section is absent.
                config.AddConfig("OSSL").Set("Allow_osSetContentType", "true");
            };

            // keepMasterThread leaves the region's own scheduler thread running,
            // as in a region, so the script runs while this thread holds a socket.
            harness = new SchedulerHarness(configure, withYEngine: false, keepMasterThread: true);
            http = new BaseHttpServer((uint)httpPort) { ListenIPAddress = IPAddress.Loopback };
            https = new BaseHttpServer(
                (uint)httpsPort, true, Certificate.HostName, certificate.Path, Certificate.Password)
            {
                ListenIPAddress = IPAddress.Loopback,
            };

            SceneHelpers.SetupSceneModules(harness.Scene, harness.Config, new ListenerUrlModule(http, https));
            http.Start();
            https.Start();

            var part = new SceneObjectPart(
                Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = "Prim",
                UUID = Source,
                Scale = Vector3.One,
            };
            var group = new SceneObjectGroup(part);
            if (!harness.Scene.AddNewSceneObject(group, false))
                throw new InvalidOperationException(
                    "the scene refused the prim the script would live in (localId " + part.LocalId + ")");

            group.AbsolutePosition = PrimAt;
            rezPart = part;
            scriptItem = harness.RezScriptInto(part, Script);

            // The engine finds the script's prim by its local id and the asset its
            // text came from in that prim's inventory (PhloxEngine.cs 798-830), and
            // reports neither when it is missing: a load with no item behind it is
            // published as "script item not found" and the script never runs, leaving
            // a recording in which every answer is absent. Checked here, where the ids
            // are still this run's, rather than 180 s later as an empty said list.
            if (harness.Scene.GetSceneObjectPart(part.LocalId) is null)
                throw new InvalidOperationException(
                    "the scene does not know the prim the script was rez'd into (localId " + part.LocalId + ")");

            if (part.Inventory?.GetInventoryItem(scriptItem) is null)
                throw new InvalidOperationException(
                    "the script item " + scriptItem + " is not in the prim's inventory, so the engine has no asset to read its text from");

            Grants grants = CollectGrants(scriptItem, rezPart);
            plainA = grants.PlainA;
            plainB = grants.PlainB;
            secure = grants.Secure;

            // The second script, and after the first collection rather than beside
            // it: both ask for their addresses at the same moment, `Said` is one
            // list for the whole harness, and a grant counted for the wrong script
            // would put the second script's prim on the front of every earlier
            // case. The last two cases are answered from it alone, and `Cases` says
            // why it has to exist.
            limitScript = RezLimitScript();
            limitCode = CollectGrants(limitScript, limitPart).PlainA;
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    /// <summary>
    /// Run every case and write the fixture. The text carries the addresses as
    /// the pin made them; <see cref="Tokens.Apply"/> is what turns them into the
    /// recording's tokens, and it runs once over the finished text.
    /// </summary>
    public string Fixture(string revision)
    {
        var text = new StringBuilder();
        text.Append(Header);
        text.Append("env pin=").Append(revision)
            .Append(" runtime=").Append(Environment.Version.Major).Append('.').Append(Environment.Version.Minor)
            .Append(" culture=en-US tz=Europe/Berlin bind=127.0.0.1\n");
        text.Append("setup codes plain-a=").Append(plainA)
            .Append(" plain-b=").Append(plainB)
            .Append(" secure=").Append(secure)
            .Append(" at-limit=").Append(limitCode).Append('\n');

        Cases();
        foreach (Entry entry in entries)
        {
            text.Append("case ").Append(entry.Name).Append('\n');
            text.Append("port ").Append(entry.Port).Append('\n');
            text.Append("req ").Append(entry.Request).Append('\n');
            text.Append("body ").Append(entry.Body).Append('\n');
            text.Append("ans ").Append(entry.Answer).Append('\n');
            text.Append("end ").Append(entry.End).Append('\n');
            text.Append("said ").Append(entry.Said).Append('\n');
        }

        return text.ToString();
    }

    /// <summary>
    /// The pin's <c>UrlModule</c> with its two server fields open to the recorder
    /// (UrlModule.cs 91-92, protected). The fields are filled before
    /// <c>SetupSceneModules</c> runs <c>Initialise</c> and <c>AddRegion</c>, so
    /// <c>AddRegion</c> leaves them alone and the simulator's own sockets are
    /// never bound.
    /// </summary>
    private sealed class ListenerUrlModule : UrlModule
    {
        public ListenerUrlModule(IHttpServer http, IHttpServer https)
        {
            m_HttpServer = http;
            m_HttpsServer = https;
        }
    }

    /// <summary>One recorded case: what went out, what came back, and what the script said.</summary>
    private sealed record Entry(
        string Name, string Port, string Request, string Body, string Answer, string End, string Said);

    /// <summary>
    /// The bytes that came back, how the stream ended, and the ephemeral port this
    /// recorder's own socket was bound to — the value the pin reports to the script
    /// as <c>remote_port</c> and that no two runs share.
    /// </summary>
    private sealed record Answer(byte[] Bytes, string End, int ClientPort);

    /// <summary>The three addresses one script's three requests were granted.</summary>
    private sealed record Grants(string PlainA, string PlainB, string Secure);

    /// <summary>
    /// Wait for the three addresses a script asked for, then order them by
    /// value. The order the grants arrive in is the order the script asked, and
    /// the script's source is fixed, so it is the same every run — but ordering
    /// by value means the recording does not depend on that being true, and a
    /// swap would show as a different fixture rather than as a lucky match.
    ///
    /// <para>
    /// What has been said is cleared before the waiting starts, and that is not
    /// tidiness. <c>Said</c> is one list for the whole harness and
    /// <c>ClearSaid</c> empties all of it whatever item it is handed
    /// (<c>SchedulerHarness.cs</c> 653-660), so a second script granted addresses
    /// while the first was still asking for its own would have its grants counted
    /// as the first's — and <c>plain-a</c> could name an address the *second*
    /// script owns, an address whose prim answers every earlier case with that
    /// prim's key, name and position in the answer's headers. Clearing here, and
    /// rez'ing the second script only after the first collection has returned, are
    /// the two halves of one guard.
    /// </para>
    /// </summary>
    private Grants CollectGrants(UUID script, SceneObjectPart part)
    {
        harness.ClearSaid(script);
        var granted = new List<string>();
        var seen = new HashSet<string>(StringComparer.Ordinal);
        var until = DateTime.UtcNow + TimeSpan.FromSeconds(180);
        while (granted.Count < 3 && DateTime.UtcNow < until)
        {
            foreach (string line in harness.Said)
                if (line.StartsWith("granted [", StringComparison.Ordinal) && seen.Add(line))
                    granted.Add(line["granted [".Length..^1]);
            Thread.Sleep(20);
        }

        if (granted.Count != 3)
            throw new InvalidOperationException(
                "the script " + script + " asked for three addresses and was granted " + granted.Count
                + "; it said [" + string.Join(" | ", harness.Said) + "]; " + WhySilent(part, script));

        var plain = new List<string>();
        string secureGrant = string.Empty;
        foreach (string url in granted)
        {
            int cut = url.IndexOf("/lslhttps/", StringComparison.Ordinal);
            if (cut >= 0)
            {
                secureGrant = Code(url, cut + "/lslhttps/".Length);
                continue;
            }

            cut = url.IndexOf("/lslhttp/", StringComparison.Ordinal);
            if (cut < 0)
                throw new InvalidOperationException("the granted address is neither http nor https: " + url);
            plain.Add(Code(url, cut + "/lslhttp/".Length));
        }

        if (secureGrant.Length == 0 || plain.Count != 2)
            throw new InvalidOperationException(
                "the three grants were not two plain and one secure: " + string.Join(" | ", granted));

        plain.Sort(StringComparer.Ordinal);
        return new Grants(plain[0], plain[1], secureGrant);
    }

    /// <summary>
    /// Rez the second script into a prim of its own and return its item. The
    /// prim, not a second script in the first prim's inventory, because the object
    /// a URL belongs to is what the pin writes into the answer's
    /// <c>X-SecondLife-Object-*</c> headers: a second script sharing the first
    /// prim would answer the last two cases with the first prim's key and name and
    /// the recording would carry nothing that says which script spoke.
    ///
    /// <para>
    /// The source is <see cref="Script"/> again and not a variant of it, so the
    /// lines this script says are the lines every other case records. It asks for
    /// three addresses of its own and only the first plain one is used; the other
    /// two are granted, said and left, and nothing requests them.
    /// </para>
    /// </summary>
    private UUID RezLimitScript()
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "LimitPrim",
            UUID = LimitSource,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        if (!harness.Scene.AddNewSceneObject(group, false))
            throw new InvalidOperationException(
                "the scene refused the prim the at-limit script would live in (localId " + part.LocalId + ")");

        group.AbsolutePosition = LimitAt;
        limitPart = part;
        UUID item = harness.RezScriptInto(part, Script);

        // The same two checks the constructor makes for the first script, for the
        // same reason and at the same moment: the engine finds the script's prim by
        // its local id and the asset its text came from in that prim's inventory
        // (PhloxEngine.cs 798-830), and reports neither when it is missing, so a
        // load with no item behind it is published as "script item not found" and
        // the script never runs.
        if (harness.Scene.GetSceneObjectPart(part.LocalId) is null)
            throw new InvalidOperationException(
                "the scene does not know the prim the at-limit script was rez'd into (localId "
                + part.LocalId + ")");

        if (part.Inventory?.GetInventoryItem(item) is null)
            throw new InvalidOperationException(
                "the at-limit script item " + item
                + " is not in its prim's inventory, so the engine has no asset to read its text from");

        return item;
    }

    /// <summary>
    /// Everything a run in which a script said nothing has to answer about why:
    /// whether the two threads that run a script were alive, what the engine and the
    /// loader kept of the item, what the prim's inventory held, and the compile
    /// outcome the loader published for it. The outcome is the one place the engine
    /// says out loud that a load did not start, and it is read the way the script
    /// oracle reads it (<c>tools/script-oracle/Program.cs</c> 921-939); the queues
    /// and the status the way the harness reports its own two schedulers
    /// (<c>SchedulerHarness.cs</c> 347-352 and 365-382).
    ///
    /// <para>
    /// Both scripts are passed in and not read off the fields, because there are
    /// two of them and the failure is about one. One clause of the diagnosis is
    /// about the harness prim whatever is passed: <c>Diagnose</c> reads
    /// <c>Prim.Inventory</c> for its <c>invItem</c> clause
    /// (<c>SchedulerHarness.cs</c> 365-382), so it says <c>MISSING</c> for the
    /// second script even when that script's own prim holds it. The
    /// <c>inventory item=</c> clause above it is the one that reads the part it was
    /// given, and the two together are what a reader should weigh.
    /// </para>
    /// </summary>
    private string WhySilent(SceneObjectPart part, UUID item)
    {
        object master = Private(harness.Engine, "m_MasterScheduler");
        Thread region = master is null ? null : Private(master, "m_Thread") as Thread;
        Thread compile = Private(harness.Loader, "m_CompileThread") as Thread;
        TaskInventoryItem found = part?.Inventory?.GetInventoryItem(item);

        var wait = harness.Loader.GetType()
            .GetMethod("WaitForCompileErrors", BindingFlags.NonPublic | BindingFlags.Instance);
        object outcome = wait?.Invoke(harness.Loader, new object[] { item, TimeSpan.FromSeconds(3) });

        return "region thread=" + (region?.ThreadState.ToString() ?? "none")
            + " compile thread=" + (compile?.ThreadState.ToString() ?? "none")
            + " inventory item=" + (found is null ? "MISSING" : "present")
            + "; " + harness.Diagnose(item)
            + "; " + harness.StatusOf(item)
            + "; loader pending=" + Count(harness.Loader, "m_PendingLoads")
            + " compileQueue=" + Count(harness.Loader, "m_CompileQueue")
            + " outstanding=" + Number(harness.Loader, "m_CompilesOutstanding")
            + " inFlight=" + Count(harness.Loader, "m_InFlight")
            + "; outcome=" + (outcome is null
                ? "null"
                : outcome is IEnumerable<string> errors ? "[" + string.Join("; ", errors) + "]" : outcome.ToString());
    }

    /// <summary>A private field of an object, read the way the harness reads its own.</summary>
    private static object Private(object owner, string name)
        => owner?.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)?.GetValue(owner);

    /// <summary>How many entries a private collection field holds, or -1 when it is not one.</summary>
    private static int Count(object owner, string name)
        => Private(owner, name) is System.Collections.ICollection collection ? collection.Count : -1;

    /// <summary>A private integer field, or -1 when it is not one.</summary>
    private static int Number(object owner, string name)
        => Private(owner, name) is int value ? value : -1;

    /// <summary>The address code at an offset into a granted URL.</summary>
    private static string Code(string url, int from)
    {
        string rest = url[from..];
        int slash = rest.IndexOf('/');
        return slash < 0 ? rest : rest[..slash];
    }

    /// <summary>
    /// Every case, in the order the fixture records them. The address the script
    /// releases is taken from what it says rather than from which grant it was,
    /// so the case that follows can ask for exactly that address; it runs after
    /// every case that uses the recorder's own plain address, because releasing
    /// one of them would answer 404 from then on.
    /// </summary>
    private void Cases()
    {
        string a = "/lslhttp/" + plainA;
        string s = "/lslhttps/" + secure;

        Record("hit", "h", Head("GET", a + "/"), null, "saw ", Quick);
        Record("method-post", "h", WithLength(Head("POST", a + "/"), 6), Ascii("posted"), "saw ", Quick);
        Record("method-put", "h", WithLength(Head("PUT", a + "/"), 6), Ascii("put in"), "saw ", Quick);
        Record("method-delete", "h", Head("DELETE", a + "/"), null, "saw ", Quick);
        Record("method-unusual", "h", Head("brew", a + "/"), null, "saw ", Quick);
        Record("path-and-query", "h", Head("GET", a + "/echo?a=1&b=two%20c&flag"), null, "saw ", Quick);

        byte[] bom = [0xEF, 0xBB, 0xBF, ..Ascii("bom test")];
        Record("body-with-bom", "h", WithLength(Head("POST", a + "/"), bom.Length), bom, "saw ", Quick);

        Record("content-type-json", "h", Head("GET", a + "/json"), null, "saw ", Quick);
        Record("content-type-xml", "h", Head("GET", a + "/xml"), null, "saw ", Quick);
        Record("content-type-xhtml", "h", Head("GET", a + "/xhtml"), null, "saw ", Quick);
        Record("content-type-atom", "h", Head("GET", a + "/atom"), null, "saw ", Quick);
        Record("content-type-llsd", "h", Head("GET", a + "/llsd"), null, "saw ", Quick);
        Record("content-type-form", "h", Head("GET", a + "/form"), null, "saw ", Quick);
        Record("content-type-rss", "h", Head("GET", a + "/rss"), null, "saw ", Quick);
        Record("content-type-html", "h", Head("GET", a + "/html"), null, "saw ", Quick);

        // The binary arm, which the integer call cannot reach and the string one
        // can: the script answers the base64 of three bytes and the wire carries
        // those three bytes and a length of three (PollServiceHttpRequest.cs
        // 160-171, UrlModule.cs 378-391).
        Record("content-type-binary", "h", Head("GET", a + "/binary"), null, "saw ", Quick);
        Record("status-301", "h", Head("GET", a + "/moved"), null, "saw ", Quick);
        Record("status-500", "h", Head("GET", a + "/boom"), null, "saw ", Quick);

        Record("uri-at-bound", "h", Head("GET", a + "/" + new string('a', UriBound - a.Length - 1)), null, "saw ", Quick);
        Record("uri-one-over-bound", "h", Head("GET", a + "/" + new string('a', UriBound - a.Length)), null, null, Quick);

        Record("body-one-over-bound", "h", WithLength(Head("POST", a + "/"), BodyBound + 1), null, null, Quick);
        Record("body-over-content-length-ceiling", "h", WithLength(Head("POST", a + "/"), RequestBound), null, null, Quick);

        // The accepted side of the same bound, witnessed from the header alone:
        // the check reads Content-Length and nothing else (HttpRequestParser.cs
        // 172-173), so the body behind it decides nothing about the refusal. The
        // bytes are not sent because the pin reads them whole into one string
        // before the script sees a byte of it (UrlModule.cs 796-803) and a run
        // that sent them ran the script out of its memory; the last case records
        // that bound instead, at the size where it actually bites. This is the
        // one case that ends the write side, so what is recorded is the pin
        // disconnecting on a body that never arrived rather than the recorder's
        // cap running out on a pin still waiting for it.
        Record("body-at-bound", "h", WithLength(Head("POST", a + "/"), BodyBound), null, null, Quick, endRequest: true);

        // The pin's own time limit: the script says it saw the request and
        // answers nothing, so the module's 25 seconds run out and the listener
        // answers for it with a 500 of its own and none of the script's headers.
        // The limit is the literal 25000 at UrlModule.cs 272, 340, 539, 574 and
        // 617 and not a configuration value, so there is no shorter way to reach
        // it: the brief's "shortened only through its configuration" has no
        // configuration to shorten at this pin, and the recording waits it out.
        Record("script-timeout", "h", Head("GET", a + "/silent"), null, "saw ", Long);

        Record("two-requests-one-connection", "h",
            Concat(Head("GET", a + "/first"), Head("GET", a + "/second")), null, "saw ", Quick);

        // The script releases the plain address this request did not arrive on,
        // so the case always arrives on plain-a and always releases plain-b.
        Record("release", "h", Head("GET", a + "/release-other"), null, "released ", Quick);
        released = ReleasedCode();
        if (released == plainA)
            throw new InvalidOperationException(
                "the script released the address this case arrived on, so the answer it owed was lost with it; it said "
                + string.Join(" | ", harness.Said));

        Record("released", "h", Head("GET", "/lslhttp/" + released + "/"), null, null, Quick);

        // The two methods the ordinary dispatcher treats differently once the
        // address is gone. OnRequest looks for a poll-service handler first and,
        // finding none on a released path, hands the request to HandleRequest
        // (BaseHttpServer.cs 573 and 591), which answers OPTIONS with 200 and the
        // three CORS headers and none of the module's (622-637); a POST is not
        // answered there, and falls to the same 404 the GET above records. Both are
        // here because the release case above only ever sent a GET, so neither of
        // the two decisions the dispatcher makes on an unregistered path was
        // witnessed.
        Record("released-options", "h", Head("OPTIONS", "/lslhttp/" + released + "/"), null, null, Quick);
        Record("released-post", "h", WithLength(Head("POST", "/lslhttp/" + released + "/"), 6), Ascii("posted"), null, Quick);

        Record("unknown-code", "h", Head("GET", "/lslhttp/" + UnknownCode + "/"), null, null, Quick);

        Record("tls-hit", "s", Head("GET", s + "/"), null, "saw ", Quick, tls: true);
        Record("plain-on-tls-port", "s", Head("GET", s + "/"), null, null, Quick);
        Record("tls-on-plain-port", "h", ClientHello(), null, null, Quick);

        // The right transport on the wrong address, which is what the three above
        // are not: they put the wrong bytes on a socket, these put a well-formed
        // request for the other family's path on the right socket. The two
        // registrations are separate — the plain listener is handed a
        // poll-service handler for /lslhttp/ codes only and the TLS listener one
        // for /lslhttps/ codes only (UrlModule.cs 274 and 341) — so a request for
        // the other family's path finds no handler on the listener that received
        // it and goes to the ordinary dispatcher instead of to UrlModule. What is
        // witnessed is therefore the listener's 404 and a script that said nothing,
        // and not the module's own 404, which a released code does get, and not an
        // answer from the script.
        Record("plain-port-secure-path", "h", Head("GET", "/lslhttps/" + secure + "/"), null, null, Quick);
        Record("tls-port-plain-path", "s", Head("GET", a + "/"), null, null, Quick, tls: true);

        // The case that stops the first script, and the reason the last two cases
        // have a second one. A body over the VM's ceiling is accounted into a script
        // that has 131,072 bytes to its name (MemoryInfo.cs 26, 39-45) and one that
        // runs over is stopped (PhloxExecutionScheduler.cs 3452-3477), after which
        // nothing on *that* script has an answer left to give. It arrives on
        // plain-a, which the release case leaves alone: an address that was released
        // is answered 404 and would record that instead of the bound.
        byte[] tooBig = new byte[BodyOverScriptMemory];
        Array.Fill(tooBig, (byte)'b');
        Record("body-over-script-memory", "h", WithLength(Head("POST", a + "/"), tooBig.Length), tooBig, null, Long);

        // The at-limit upload, complete, and the largest thing the run does:
        // 78,905,344 bytes go out on the wire and the pin reads them whole before the
        // script sees one of them (UrlModule.cs 796-803). The case above records the
        // same mechanism at the size where the VM's ceiling bites; this one records
        // the bound the wire actually hits, at the size the parser allows and not one
        // byte under it. One byte more is refused on the header alone and the
        // recording carries that 400 (body-one-over-bound), so what this case has to
        // show is the other side: a complete upload of exactly the bound is accepted,
        // completed and read, and what comes back is not a refusal.
        //
        // It goes to the second script, and the case above is the reason. That one
        // stops the first, a stopped script stays stopped until it is reset
        // (PhloxExecutionScheduler.cs 3457-3461), and the pin posts the decoded body
        // to whichever script owns the address the request arrived on
        // (UrlModule.cs 807). Sent to the first, an upload this large would record
        // the same silence a listener that never posted the body at all records, and
        // the fixture could not tell the two apart — which is the whole of the
        // finding this answers. Sent to a script that is running, the silence is a
        // fact about the body and not about the listener: the script is handed
        // 78,905,344 bytes, accounts them past its ceiling and is stopped, and says
        // so. Its own `said` is then the witness that the body arrived, and `ans`
        // the witness that the pin waited its 25 s for an answer that could not
        // come.
        //
        // The case before the upload is the confirmation that the script is running.
        // A small request on the same address, and the recorder refuses the recording
        // when the answer does not come: a second script that never compiled reddens
        // the run instead of quietly recording the ambiguity this pair exists to
        // remove. What it records besides is the second object, because the pin
        // writes the object a URL belongs to into the answer's own
        // X-SecondLife-Object-Key and -Object-Name and -Local-Position headers, and
        // those name LimitPrim here and not Prim.
        Record("at-limit-script-answer", "h", Head("GET", "/lslhttp/" + limitCode + "/"), null, "saw ", Quick);

        byte[] atLimit = new byte[BodyBound];
        Array.Fill(atLimit, (byte)'a');
        Record(
            "body-at-limit-upload", "h",
            WithLength(Head("POST", "/lslhttp/" + limitCode + "/"), atLimit.Length), atLimit, null, Long);
    }

    /// <summary>
    /// One case: clear what the script said, write the request over a socket,
    /// read the answer to its end, then take the script's own lines. A case the
    /// pin refuses before the script sees it waits for nothing and records an
    /// empty witness, which is the witness.
    ///
    /// <para>
    /// <paramref name="endRequest"/> ends the recorder's write side after the
    /// request and is off for every case but one. The pin's read loop disconnects
    /// the moment the peer ends the stream (HttpClientContext.cs 354-356), and a
    /// script's answer is written later than the request is read, so ending the
    /// write side everywhere would cut off every answer the script gives and
    /// leave the recording with nothing but the pin's own refusals.
    /// </para>
    /// </summary>
    private void Record(
        string name, string port, byte[] request, byte[] body, string saidPrefix, TimeSpan cap,
        bool tls = false, bool endRequest = false)
    {
        harness.ClearSaid(scriptItem);
        Answer answer = Exchange(request, body, port, tls, cap, endRequest);
        if (saidPrefix is not null && !WaitForSaid(saidPrefix, Quick))
            throw new InvalidOperationException(
                "case " + name + ": the script never said a line beginning \"" + saidPrefix + "\"; it said "
                + (harness.Said.Count == 0 ? "nothing" : string.Join(" | ", harness.Said)));

        string said = SaidText();
        CheckReportedPort(name, said, answer.ClientPort);

        entries.Add(new Entry(
            name,
            port,
            Bytes.Escape(request),
            body is null ? "-" : Bytes.Escape(body),
            Bytes.Escape(OrderHeaders(answer.Bytes)),
            answer.End,
            said));
    }

    /// <summary>
    /// The label the script writes the pin's reported <c>remote_port</c> under. The
    /// script is a string constant and cannot name this one, so the two are kept
    /// together by the check below, which fails the run when the label is there and
    /// holds no digits: a rename on either side reddens the recording rather than
    /// leaving a port in it that no rule replaces.
    /// </summary>
    private const string ReportedPort = "rport [";

    /// <summary>
    /// Check the port the pin reported against the port this recorder's own socket
    /// was bound to, and fail the run when they are not the same.
    ///
    /// <para>
    /// <c>remote_port</c> is the one recorded value that differs on every run: the
    /// ephemeral port the operating system chose for this connection.
    /// <see cref="Tokens"/> replaces it, but only after it has been checked, because
    /// a token standing for "the port the pin read from this connection" is a claim
    /// and the claim is what makes the witness worth anything — a listener that
    /// reported the port of its own socket, or of some other connection, would
    /// otherwise be masked by the very token meant to hide it. The check is the
    /// report against the socket and not against a second reading of the pin.
    /// </para>
    ///
    /// <para>
    /// A case the pin refuses before the script sees it says nothing at all and so
    /// reports no port; those carry no label and pass without one.
    /// </para>
    /// </summary>
    private static void CheckReportedPort(string name, string said, int clientPort)
    {
        int at = said.IndexOf(ReportedPort, StringComparison.Ordinal);
        if (at < 0)
            return;

        int open = at + ReportedPort.Length;
        int close = said.IndexOf(']', open);
        string reported = close < 0 ? string.Empty : said[open..close];
        string socket = clientPort.ToString(CultureInfo.InvariantCulture);
        if (reported != socket)
            throw new InvalidOperationException(
                "case " + name + ": the pin reported remote_port \"" + reported
                + "\" and this recorder's own socket was bound to \"" + socket
                + "\"; the port the fixture would carry is not the one the pin read from this connection");
    }

    /// <summary>
    /// Put an answer's header lines back into an order, because the pin does not
    /// have one to give.
    ///
    /// <para>
    /// The pin builds part of every answer's headers from a single
    /// <c>Hashtable</c> — the eight <c>X-SecondLife-*</c> headers of the object
    /// and its region, the shard's <c>User-Agent</c>, and the TLS listener's
    /// <c>Accept-CH</c> (UrlModule.cs 639-665) — and writes the block by
    /// enumerating it. A <c>Hashtable</c>'s enumeration order follows the bucket
    /// order, which follows <c>string.GetHashCode()</c>, and .NET seeds string
    /// hashing differently in every process: two recordings of the same pin on
    /// the same host came back with the same eight headers in two different
    /// orders, and nothing else in either file differed.
    /// </para>
    ///
    /// <para>
    /// So the order of that group is a fact about the process and not about the
    /// pin, and a fixture that carried one run's order would fail the next. The
    /// group is therefore sorted ordinally among the positions it occupied, and
    /// every other header line keeps the position and the order the pin wrote it
    /// in: those are the pin's, they are the same in every run, and a fixture
    /// that dropped them would be recording less than the listener put on the
    /// wire. The status line, the blank line that ends the headers and the body
    /// keep their bytes and their places, so a change in any of them still
    /// reddens <c>verify</c>, and a header added to or dropped from the group
    /// changes its sorted form and reddens it too.
    /// </para>
    /// </summary>
    private static byte[] OrderHeaders(byte[] answer)
    {
        if (answer.Length == 0)
            return answer;

        // Latin-1 maps every byte to one character and back, so the bytes that go
        // in and come out are the same bytes and no header value's high half is
        // decoded as anything but itself.
        string text = Encoding.Latin1.GetString(answer);

        // The first blank line is where the headers stop. A body may hold another
        // one, and the body is not touched.
        int blank = text.IndexOf("\r\n\r\n", StringComparison.Ordinal);
        if (blank < 0)
            return answer;

        string[] lines = text[..blank].Split("\r\n", StringSplitOptions.None);
        if (lines.Length <= 1)
            return answer;

        string[] group = lines[1..].Where(FromHashtable).OrderBy(line => line, StringComparer.Ordinal).ToArray();
        var ordered = new string[lines.Length - 1];
        int next = 0;
        for (int i = 1; i < lines.Length; i++)
            ordered[i - 1] = FromHashtable(lines[i]) ? group[next++] : lines[i];

        string fixedUp = lines[0] + "\r\n" + string.Join("\r\n", ordered) + text[blank..];
        return Encoding.Latin1.GetBytes(fixedUp);
    }

    /// <summary>
    /// Whether one header line came from the <c>Hashtable</c> the pin enumerates,
    /// and so whether its position in the answer is the pin's or the process's.
    /// The names are the whole set UrlModule.cs 650-665 writes.
    /// </summary>
    private static bool FromHashtable(string headerLine)
    {
        int colon = headerLine.IndexOf(':');
        if (colon < 0)
            return false;

        string name = headerLine[..colon];
        return name.StartsWith("X-SecondLife-", StringComparison.Ordinal)
            || name.Equals("User-Agent", StringComparison.Ordinal)
            || name.Equals("Accept-CH", StringComparison.Ordinal);
    }

    /// <summary>
    /// The address the script released, read off the line it said. The script
    /// releases the third address it was granted, which is one of the two plain
    /// ones, and which of them is a fact about the run and not about the
    /// recorder's ordering.
    /// </summary>
    private string ReleasedCode()
    {
        foreach (string line in harness.Said)
        {
            if (!line.StartsWith("released http://", StringComparison.Ordinal))
                continue;

            string url = line["released ".Length..];
            int cut = url.IndexOf("/lslhttp/", StringComparison.Ordinal);
            if (cut >= 0)
                return Code(url, cut + "/lslhttp/".Length);
        }

        throw new InvalidOperationException(
            "the script said it released an address and never said which; it said "
            + string.Join(" | ", harness.Said));
    }

    /// <summary>
    /// Write one request and read every byte that comes back. The end of the
    /// stream is part of the recording: the pin answers almost everything with
    /// <c>keepalive</c> false and closes (UrlModule.cs 673), so a reader that
    /// stopped at the first read would record a fraction of an answer, and a
    /// reader that only looked for a complete HTTP message would record nothing
    /// at all for the answers that are not one.
    /// </summary>
    private Answer Exchange(byte[] head, byte[] body, string port, bool tls, TimeSpan cap, bool endRequest)
    {
        using var client = new TcpClient { NoDelay = true };
        client.Connect(IPAddress.Loopback, port == "s" ? httpsPort : httpPort);
        client.SendTimeout = (int)cap.TotalMilliseconds;
        client.ReceiveTimeout = 5000;
        NetworkStream raw = client.GetStream();

        // The endpoint of the peer that connected, and the peer here is this
        // recorder's own socket. The pin hands that endpoint to the script as
        // remote_addr and remote_port (HttpClientContext.cs 190-191, from a field
        // named LocalIPEndPoint that the constructor fills with the parameter its
        // own documentation calls the client), so remote_port is a number this run
        // chose and no other run will choose it. Record checks what the pin
        // reported against it, and Tokens replaces it.
        int clientPort = (client.Client.LocalEndPoint as IPEndPoint)?.Port ?? 0;

        if (tls)
        {
            using SslStream secure = new(raw, false, TrustPeer, null);
            try
            {
                secure.AuthenticateAsClient(Certificate.HostName);
            }
            catch (Exception error) when (error is AuthenticationException or IOException or SocketException)
            {
                return new Answer([], EndTls, clientPort);
            }

            try
            {
                secure.Write(head, 0, head.Length);
                if (body is not null)
                    secure.Write(body, 0, body.Length);
                secure.Flush();
            }
            catch (Exception error) when (error is IOException or SocketException or ObjectDisposedException)
            {
                return new Answer([], EndReset, clientPort);
            }

            if (endRequest)
                EndRequest(client);

            return Read(client, secure, cap);
        }

        try
        {
            raw.Write(head, 0, head.Length);
            if (body is not null)
                raw.Write(body, 0, body.Length);
            raw.Flush();
        }
        catch (Exception error) when (error is IOException or SocketException or ObjectDisposedException)
        {
            return new Answer([], EndReset, clientPort);
        }

        if (endRequest)
            EndRequest(client);

        return Read(client, raw, cap);
    }

    /// <summary>
    /// Tell the pin the request is over without closing the read side, so that
    /// "the pin disconnected on a body that never came" is a fact in the fixture
    /// and not the recorder's cap running out. The pin reads until the peer ends
    /// the stream and then disconnects without answering
    /// (HttpClientContext.cs 354-356).
    ///
    /// <para>
    /// Only the send direction is closed and no TLS close-notify is sent. That is
    /// still not enough to be safe for a case the script answers: the disconnect
    /// happens as soon as the FIN arrives, which is before the script has run, so
    /// <see cref="Record"/> ends the write side for one case only.
    /// </para>
    /// </summary>
    private static void EndRequest(TcpClient client)
    {
        try
        {
            client.Client.Shutdown(SocketShutdown.Send);
        }
        catch (Exception error) when (error is SocketException or ObjectDisposedException)
        {
            // The read that follows records whatever the peer makes of it.
        }
    }

    /// <summary>
    /// Read until the peer ends the stream, breaks it, or the recorder's cap runs
    /// out — its time or its bytes. The socket is polled rather than read blind so
    /// that a cap can end a read that would otherwise block, and so that "the peer
    /// closed" and "the recorder gave up" stay two different words in the fixture.
    ///
    /// <para>
    /// The byte cap is honoured exactly and not approximately: each read asks for
    /// the space the answer has left and no more. Appending a full buffer and
    /// testing afterwards lets a short earlier read put the recorded answer up to
    /// 16,383 bytes above the ceiling the constant states, which is the difference
    /// between a bound that is a bound and a bound that is a hint.
    /// </para>
    /// </summary>
    private static Answer Read(TcpClient client, Stream wire, TimeSpan cap)
    {
        var answer = new MemoryStream();
        var buffer = new byte[16384];
        var until = DateTime.UtcNow + cap;
        string end = EndCap;
        int clientPort = (client.Client.LocalEndPoint as IPEndPoint)?.Port ?? 0;
        while (DateTime.UtcNow < until)
        {
            if (!client.Client.Poll(50000, SelectMode.SelectRead))
                continue;

            int space = AnswerBound - (int)answer.Length;
            if (space <= 0)
                break;

            int read;
            try
            {
                read = wire.Read(buffer, 0, Math.Min(buffer.Length, space));
            }
            catch (Exception error) when (error is IOException or SocketException or AuthenticationException)
            {
                return new Answer(answer.ToArray(), EndReset, clientPort);
            }

            if (read <= 0)
            {
                end = EndEof;
                break;
            }

            answer.Write(buffer, 0, read);

            // Both ways out of this loop that are not "the peer ended it" leave
            // `end` at its initial value, which is the recorder's cap: running out
            // of time and running out of buffer are the same fact in the fixture.
            if (answer.Length >= AnswerBound)
                break;
        }

        return new Answer(answer.ToArray(), end, clientPort);
    }

    /// <summary>
    /// Accept the peer's certificate only when it is the one this recorder made
    /// and wrote to the pin's listener. The handshake is to a loopback listener
    /// in this process, so the check is not about trust; it is so the recording
    /// cannot come from anything but the certificate the pin was started with.
    /// </summary>
    private bool TrustPeer(object sender, X509Certificate presented, X509Chain chain, SslPolicyErrors errors)
    {
        if (presented is null)
            return false;

        return presented.GetRawCertData().AsSpan().SequenceEqual(certificate.Certificate.GetRawCertData());
    }

    /// <summary>Wait for a line the script said, or give up at the cap.</summary>
    private bool WaitForSaid(string prefix, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (DateTime.UtcNow < until)
        {
            foreach (string line in harness.Said)
                if (line.StartsWith(prefix, StringComparison.Ordinal))
                    return true;

            Thread.Sleep(20);
        }

        return false;
    }

    /// <summary>
    /// The script's lines, each escaped, joined with " | ". The list is waited
    /// on until it sits still rather than taken when the answer ends: a script
    /// line can land after the listener has already written its answer, and a
    /// witness that depends on which of the two happened first is not a witness.
    ///
    /// <para>
    /// Each line goes through the same byte encoding as every other escaped field
    /// here, its UTF-8 bytes as input, rather than a text escaping of its own: a
    /// said line can carry the body the script was handed, and a body carrying a
    /// byte order mark must be recorded as those three bytes and not normalised
    /// away on the way into the fixture.
    /// </para>
    /// </summary>
    private string SaidText()
    {
        int last = -1;
        // Both comparisons below are intervals on one clock and neither is a wall
        // time, so the clock stays the tick count rather than the `DateTime.UtcNow`
        // the file's other three waits use — and it has to be the 64-bit one,
        // because `Environment.TickCount` is the wrapping counter and a deadline
        // made by adding 5000 to it is unchecked arithmetic that goes negative in
        // the 5 s before each rollover. There the loop never runs once and returns
        // the list as it stood at that instant: a said field truncated by the clock
        // and not by the script, in a file `verify` byte-compares. `TickCount64` is
        // the same clock in the same units with no rollover, so the 5000 and the
        // 700 mean what they meant on every other run. The interval was already
        // safe as a difference of two readings, and stays a difference.
        long quiet = Environment.TickCount64;
        long until = quiet + 5000;
        while (Environment.TickCount64 < until)
        {
            int count = harness.Said.Count;
            if (count != last)
            {
                last = count;
                quiet = Environment.TickCount64;
            }
            else if (Environment.TickCount64 - quiet >= 700)
            {
                break;
            }

            Thread.Sleep(20);
        }

        if (harness.Said.Count == 0)
            return "-";

        return string.Join(" | ", harness.Said.Select(line => Bytes.Escape(Encoding.UTF8.GetBytes(line))));
    }

    /// <summary>
    /// A request head, with the headers every case carries.
    ///
    /// <para>
    /// Four of them are sent with values this recorder chose — <c>Host</c>,
    /// <c>Accept</c>, <c>User-Agent</c> and <c>X-Ferroan-Case</c>, the last a name
    /// no part of the pin knows — and all four are read back by the script's second
    /// line. They are explicit rather than absent because the witness is the
    /// difference between the three the pin consumes and the four it stores, and an
    /// absent header answers the same empty string as a consumed one: only a value
    /// on the wire can tell the two apart. <c>Content-Length</c> is the fifth and
    /// is added by <see cref="WithLength"/> on the cases that carry a body.
    /// </para>
    /// </summary>
    private static byte[] Head(string method, string target, string extra = "")
    {
        string text = method + " " + target + " HTTP/1.1\r\n"
            + "Host: localhost\r\n"
            + "Accept: application/ferroan\r\n"
            + "User-Agent: " + Agent + "\r\n"
            + "X-Ferroan-Case: sent-explicitly\r\n"
            + extra
            + "\r\n";
        return Encoding.ASCII.GetBytes(text);
    }

    /// <summary>A head with a content length put into it, for a case that sends a body.</summary>
    private static byte[] WithLength(byte[] head, int length)
    {
        string text = Encoding.ASCII.GetString(head);
        string withoutEnd = text[..(text.Length - 2)];
        return Encoding.ASCII.GetBytes(
            withoutEnd + "Content-Length: " + length.ToString(CultureInfo.InvariantCulture) + "\r\n\r\n");
    }

    private static byte[] Ascii(string text) => Encoding.ASCII.GetBytes(text);

    private static byte[] Concat(byte[] first, byte[] second)
    {
        var all = new byte[first.Length + second.Length];
        first.CopyTo(all, 0);
        second.CopyTo(all, first.Length);
        return all;
    }

    /// <summary>
    /// A TLS 1.2 client hello, written out byte by byte with a fixed random
    /// rather than taken from a real handshake. The case is what the pin's plain
    /// listener makes of TLS bytes on its socket, and the first byte decides it:
    /// 0x16 is neither a letter nor a digit nor a line break, so the parser
    /// throws before it echoes anything. A fixed random keeps the request the
    /// same on every run, which a handshake's own random would not.
    /// </summary>
    private static byte[] ClientHello()
    {
        var hello = new byte[54];
        int i = 0;
        hello[i++] = 0x16;
        hello[i++] = 0x03;
        hello[i++] = 0x01;
        hello[i++] = 0x00;
        hello[i++] = 0x31;
        hello[i++] = 0x01;
        hello[i++] = 0x00;
        hello[i++] = 0x00;
        hello[i++] = 0x2d;
        hello[i++] = 0x03;
        hello[i++] = 0x03;
        for (int n = 0; n < 32; n++)
            hello[i++] = (byte)(n * 7 + 3);
        hello[i++] = 0x00;
        hello[i++] = 0x00;
        hello[i++] = 0x06;
        foreach (byte b in new byte[] { 0x00, 0x2f, 0x00, 0x35, 0x00, 0x0a })
            hello[i++] = b;
        hello[i++] = 0x01;
        hello[i++] = 0x00;
        return hello;
    }

    /// <summary>The fixture's own front matter: what it is, and the one rule of its tokens.</summary>
    private const string Header =
        "# The inbound script address listener, recorded over a real socket from the pin's own\n"
        + "# listener: BaseHttpServer bound to 127.0.0.1 with the pin's UrlModule and two rez'd\n"
        + "# LSL scripts beside it, the second made for the last two cases. Every answer below is\n"
        + "# the bytes the listener put on the wire, with the one normalisation named below.\n"
        + "#\n"
        + "# Regenerate: cargo xtask url-listener generate\n"
        + "# Check:      cargo xtask url-listener verify\n"
        + "#\n"
        + "# A case is seven lines. `port h` is the pin's plain HTTP socket and `s` its TLS\n"
        + "# socket; `req` is the request head, `body` the payload after it, `ans` the answer;\n"
        + "# `end` is how the answer's stream ended (eof the peer closed it, cap the recorder's\n"
        + "# read cap ran out, reset the peer broke the connection, tls the handshake failed);\n"
        + "# `said` is what the script said, its lines joined with \" | \". A `-` is nothing at all.\n"
        + "#\n"
        + "# Placeholders, by the one rule in tools/url-listener-oracle/Tokens.cs:\n"
        + "#   <CODEn>   a UUID the pin made at random, numbered by first appearance in this file\n"
        + "#   <DATE>    the Date header of an answer\n"
        + "#   <PORT-H>  the plain listener's port, <PORT-S> the TLS listener's\n"
        + "#   <CLIENT-PORT>  the ephemeral port of the recorder's own socket, which the pin\n"
        + "#             reports to the script as remote_port. Recorder.CheckReportedPort checks\n"
        + "#             it against that socket before the rule replaces it\n"
        + "#\n"
        + "# One more thing the rule does, in Recorder.OrderHeaders: an answer's X-SecondLife-*\n"
        + "# headers, its User-Agent and its Accept-CH are sorted ordinally among the positions\n"
        + "# they occupy. The pin writes that group from one Hashtable and .NET seeds string\n"
        + "# hashing per process, so two runs of the same pin on one host put the same eight\n"
        + "# headers in two different orders; their order is a fact about the process and not\n"
        + "# about the pin. Every other header line keeps the order the pin wrote it in.\n"
        + "#\n"
        + "# Everything else is literal, so a one-byte change in an answer reddens verify.\n";

    /// <summary>
    /// Release what the constructor took, and release it whether or not the
    /// constructor got far enough to take all of it.
    /// </summary>
    public void Dispose()
    {
        // Every step below is independent and null-tolerant, because the
        // constructor's `catch` calls this before `http`, `https` or `harness` has
        // necessarily been assigned: `harness` is built first and the two servers
        // after it. A `Dispose` that assumed all four were there threw a
        // NullReferenceException over the failure it was reporting — which is the
        // one thing a cleanup must not do, since the reader then chases the
        // cleanup's fault instead of the run's — skipped `harness.Dispose()`, and
        // so left the region's own scheduler thread running, because this recorder
        // asks the harness for `keepMasterThread: true`; and skipped the
        // certificate's deletion, leaving a PKCS#12 file in the temporary directory
        // that the class above says is thrown away with the run. The paths that are
        // expected have the same shape: if `https.Start()` throws, `https.Stop()`
        // runs on a server that never started, and if that throws the harness and
        // the file go with it.
        //
        // Found by the self-review of 1 January 2027 on `92d33fad8c`, and not by a
        // run: no run of this oracle has reached the constructor's catch, which is
        // why thirteen clean builds and thirty-one recorded cases did not show it.
        // Nothing here is on the path that writes the fixture — `Fixture` runs
        // before any disposal — so the recording cannot change with it, and `verify`
        // was re-run to say so rather than assumed to.
        Release("the plain listener", () => http?.Stop());
        Release("the TLS listener", () => https?.Stop());
        Release("the scene harness", () => harness?.Dispose());
        Release("the certificate in memory", () => certificate?.Certificate?.Dispose());
        Release(
            "the certificate's file",
            () =>
            {
                if (certificate is not null)
                    File.Delete(certificate.Path);
            });
    }

    /// <summary>
    /// One release step. A failure here is reported and not thrown: this runs while
    /// another exception is on its way out of the constructor's `catch`, and a
    /// second one leaving this method would replace the first, so the run would end
    /// on the cleanup's own fault rather than on the reason the recording failed.
    /// </summary>
    private static void Release(string what, Action step)
    {
        try
        {
            step();
        }
        catch (Exception e)
        {
            Console.Error.WriteLine(
                "url listener oracle: could not release " + what + ": " + e.GetType().Name + ": " + e.Message);
        }
    }
}