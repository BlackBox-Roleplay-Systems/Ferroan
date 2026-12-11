// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// remote-data.txt: the P4.G5.1 remote-data row's recording (the row's Oracle
// spec in docs/plans/PHASE4-FUNCTIONS-STAGE2.md: "the harness scene registers
// the pin's XMLRPCModule; it opens a channel, posts an inbound request at the
// module, and records the event, the reply body and the close. A run with no
// module records the return value with the module absent."), two sections on
// one script, one harness each:
//
// - module: the pin's real XMLRPCModule (XMLRPCModule.cs at Pin10
//   7dbaf74dd6) registered on the scene by Initialise + AddRegion only —
//   never PostInitialise (127-140), which would start a real HTTP server on
//   the port through MainServer and leak it across sets. The port value is
//   inert without PostInitialise; IsEnabled (189-192) gates AddRegion (142-153),
//   so the config carries XmlRpcPort 9100. The script's state_entry opens a
//   channel (LSLSystemAPI.cs 15484-15510), shouts the deprecation (10527-10530,
//   ShoutError 658-663, DEBUG_CHANNEL SlConst.cs 77), sends to a loopback
//   destination (15511-15534) and calls reply and close with NULL_KEY (the
//   return values with a module present but no matching entry). The tool then
//   posts an inbound request at the module — XmlRpcRemoteData (456-515) on a
//   helper thread, as the call blocks up to RemoteReplyScriptTimeout 9000 ms
//   (95-96, 485-489) while the wait loop polls every 300 ms — and the pump
//   thread (AsyncCommandManager.cs 61-62, 154-169, 203-227;
//   XmlRequest.cs 55-112) delivers it as the remote_data event (2). The
//   script answers with llRemoteDataReply (15535-15549; the module's match at
//   279-308) and closes the channel (15550-15564; 317-321), and the helper
//   thread's XmlRpcRemoteData answers the reply body (490-500). A second
//   inbound request at the closed channel records the close's effect: the
//   fault the module answers (508-511, -1 "Invalid channel").
// - nomodule: the same script with no module registered. The open returns
//   without posting or sleeping (15490), the send answers the all-zeros key
//   text (15517), the reply and the close skip the module and sleep (15540-15541,
//   15556-15557) — the script survives all of them, which the last marker line
//   records — and no remote_data event ever arrives, which the strict count
//   after the settle window proves.
//
// The recording's lines: `pin <sha>`, then one block per section —
// `section module` / `section nomodule`, `engine <name>`, `script <sha-256>`
// (the one script's hash, tying both sections to remote-data.lsl),
// `world-module yes|no` (the scene's RequestModuleInterface<IXMLRPC> answer),
// every channel-0 marker as `said 0 <hex>` in chat order, the one
// deprecation shout as `error <hex>`, and — the module section only — the
// channel's `chan-shape yes|no` and the two inbound outcomes: `first <outcome>`
// and `second <outcome>`, each either `fault=none string=<s> int=<i>` (the
// answered reply's two fields, 490-500) or `fault=<code> <text>` (the
// module's fault, SetFault's Hashtable). The channel-7 channel line is the
// tool's and not the recording's: RunSaidCases throws on any non-zero
// channel (Program.cs 347-351), so the set splits SaidOn the way the
// lone-surrogate death run does.
//
// What the recording does NOT carry: the channel and the inbound message id.
// The module generates both (UUID.Random, XMLRPCModule.cs 538; the open's
// channel at 237-238) and the scene's LocalIds are random per process
// (TestScene.cs 38-45), so neither is a run-invariant text. The channel rides
// one channel-7 say for the tool to read and post the inbound request with;
// the fixture records its UUID shape ("chan-shape") and nothing else. The
// inbound message id's shape is the script's own "msg-shape" check (the
// hyphens and the length of the UUID the module generated).
//
// The send is recorded as the filter refusal both sections share: the module's
// own outbound filter (385-389, OutboundUrlFilter.cs 145's default blacklist
// covers 127.0.0.0/8) answers UUID.Zero for the loopback destination and
// queues nothing, so no type-3 event can be produced in a run with no HTTP
// listener — and the listener mount belongs to Q568's transport row. The
// type-3 flow (XmlRequest.cs 91-111) is covered by the Rust replay
// (crates/ferroan-region/tests/remote_data_replay.rs) over an inline transport
// instead; the script carries no type-3 branch, so a type-3 event that ever
// arrived in a pin run would say nothing and the strict counts would catch it.
//
// The delivery of the events is the pin's own pump: the process-wide
// PhloxAsyncCmdHandlerThread polls CheckXMLRPCRequests every 100 ms, and the
// tool only pumps the schedulers (PumpUntil, the harness's "wait for the
// result" shape) and waits for the script to settle between steps. The set
// uses no EventTap: a post delivered from the pump thread while the tool
// pumps bypasses the tap's wrap (Sensors.cs 224-231's hazard), and the strict
// counts and the settle windows below carry the same proof. Each section
// releases the module's channels and sends on every exit path it can (the
// harness's Dispose does not unregister the engine from the pump,
// SchedulerHarness.cs 709-720, PhloxEngine.cs 772), though the flow leaves
// nothing behind: the close removed the channel and the matched reply removed
// its entry.

using System.Threading;
using Nwc.XmlRpc;
using OpenSim.Region.CoreModules.Scripting.XMLRPC;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class RemoteDataSet : RecordingSet
    {
        public override string Name => "remote-data";

        public override string Record(string revision, bool yengine) => RunRemoteData(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("remote-data.lsl", RemoteDataScript) };
    }

    // ── The script (Q443, the P4.G5.1 remote-data row) ────────────────────────

    /// <summary>
    /// The one script both sections run. state_entry walks the five functions
    /// in the pin's order of effect — open (which posts the type-1 event and
    /// sleeps a second, LSLSystemAPI.cs 15503, 15509), the deprecation shout
    /// (10529, no sleep), the loopback send (15521-15527: the module's filter
    /// refuses it and answers the all-zeros key, 385-389; the body sleeps
    /// three seconds either way, 15523), then the reply and the close with
    /// NULL_KEY (the module parses both zeros, finds no entry, logs its
    /// warning and answers nothing, 279-308 and 317-321) — and ends with the
    /// marker line that proves every call returned. The remote_data handler
    /// records the event's arguments: the type-1 branch passes the module's
    /// channel to the tool on channel 7 and says the deterministic facts
    /// (the event's type, the NULL_KEY message id, the empty sender, the zero
    /// idata and sdata the open's resobj carries, 15502); the type-2 branch
    /// says the inbound request's own facts (the tool chose the idata and the
    /// sdata), checks the event's channel against the open's and the message
    /// id's UUID shape, answers "pong"/99 through llRemoteDataReply and closes
    /// the channel. Every call sleeps (15509, 15523, 15548, 15563), so each
    /// handler runs after the statements that follow it, as the pin's
    /// scheduler runs them (PhloxExecutionScheduler.cs 1847-1869).
    /// </summary>
    private const string RemoteDataScript = """
key g_open_channel;

default
{
    state_entry()
    {
        llSay(0, "entered");
        llOpenRemoteDataChannel();
        llRemoteDataSetRegion();
        key sent = llSendRemoteData("sendchan", "http://127.0.0.1:9100/x", 5, "hello");
        llSay(0, "send " + (string)sent);
        llRemoteDataReply(NULL_KEY, NULL_KEY, "x", 0);
        llCloseRemoteDataChannel(NULL_KEY);
        llSay(0, "tail");
    }

    remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata)
    {
        if (event_type == 1)
        {
            g_open_channel = channel;
            llSay(7, "chan " + (string)channel);
            llSay(0, "open " + (string)event_type + " " + (string)message_id + " [" + sender + "] " + (string)idata + " [" + sdata + "]");
        }
        else if (event_type == 2)
        {
            llSay(0, "inbound " + (string)event_type + " " + (string)idata + " [" + sdata + "] [" + sender + "]");
            // No ternary in LSL: the pin's lexer takes no '?' token (the first
            // draft of this script died on exactly that), so the two probes are
            // if/else with a local.
            string chanMatch = "no";
            if ((string)channel == (string)g_open_channel)
            {
                chanMatch = "yes";
            }
            llSay(0, "chan-match " + chanMatch);
            string msgShape = "no";
            if (llGetSubString((string)message_id, 8, 8) == "-" && llGetSubString((string)message_id, 13, 13) == "-" && llGetSubString((string)message_id, 35, 35) != "")
            {
                msgShape = "yes";
            }
            llSay(0, "msg-shape " + msgShape);
            llRemoteDataReply(channel, message_id, "pong", 99);
            llCloseRemoteDataChannel(channel);
        }
    }
}
""";

    /// <summary>The event signature the handler declares (SupportedEventList.cs 251-257).</summary>
    private const string RemoteDataEventSignature =
        "remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata)";

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The two sections, one harness each: the module section with the pin's
    /// XMLRPCModule registered and an inbound request driven through it, and
    /// the no-module section with the world's answer to
    /// `RequestModuleInterface<IXMLRPC>` null (LSLSystemAPI.cs 15489, 15516,
    /// 15540, 15555).
    /// </summary>
    private static string RunRemoteData(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(RemoteDataScript)));
        Require(RemoteDataScript.Contains(RemoteDataEventSignature, StringComparison.Ordinal),
            "the script's handler no longer declares the pin's event signature");

        // ── module: the real module, an open channel, an inbound request, the reply body, the close ──
        {
            using var h = RemoteDataHarness(yengine);
            var module = RegisterRemoteDataModule(h, "9100");
            SceneObjectPart part = RemoteDataPlacedPrim(h);
            UUID item = h.RezScriptInto(part, RemoteDataScript);

            // The open event: the channel line for the tool, the four marker
            // lines (entered, send, tail, open) and the script waiting again.
            Require(h.PumpUntil(
                () => RemoteDataChanLine(h) != null && RemoteDataMarkers(h) == 4 && h.RunStateOf(item) == "Waiting",
                Cap), "the module section did not reach its open event: " + h.Diagnose(item));
            string channel = RemoteDataChanLine(h)!.Substring("chan ".Length);
            Require(RemoteDataIsUuid(channel), "the open event's channel is not a UUID: " + channel);

            // The first inbound request: XmlRpcRemoteData blocks on its helper
            // thread until the script answers (485-489), while the pump thread
            // delivers the event and the tool pumps the schedulers.
            RemoteDataCall first = RemoteDataStartInbound(module, channel, 7, "ping");
            Require(h.PumpUntil(() => !first.Thread.IsAlive, Cap),
                "the first inbound call did not return: " + h.Diagnose(item));
            Require(first.Thrown == null, "the first inbound threw: " + first.Thrown);
            string firstOutcome = RemoteDataOutcome(first);

            // The close: the script answers and closes inside the handler, and
            // the script waits again — the reply's and the close's sleeps
            // (15548, 15563) run before it does.
            Require(h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
                "the section script did not finish its reply and close: " + h.Diagnose(item));

            // The close's effect: the same request at the closed channel
            // answers the module's fault (508-511) without queueing anything.
            RemoteDataCall second = RemoteDataStartInbound(module, channel, 7, "second");
            Require(h.PumpUntil(() => !second.Thread.IsAlive, Cap),
                "the second inbound call did not return");
            Require(second.Thrown == null, "the second inbound threw: " + second.Thrown);
            string secondOutcome = RemoteDataOutcome(second);

            // The settle window and the strict counts: seven marker lines, the
            // one deprecation shout and the one channel-7 channel line, and
            // nothing more — a late event would say something.
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            Require(h.RunStateOf(item) == "Waiting", "the module section script woke: " + h.RunStateOf(item));
            Require(RemoteDataMarkers(h) == 7, $"the module section said {RemoteDataMarkers(h)} marker lines, not 7");
            Require(RemoteDataErrors(h).Length == 1, $"the module section shouted {RemoteDataErrors(h).Length} errors, not 1");
            Require(RemoteDataCh7(h).Count == 1, $"the module section carried {RemoteDataCh7(h).Count} channel-7 lines, not 1");

            // The release the pump's poll would otherwise keep finding (the
            // harness's Dispose does not unregister the engine, Sensors.cs
            // 107-113's hazard); the flow left nothing behind, so both answer
            // with nothing removed.
            module.DeleteChannels(item);
            module.CancelSRDRequests(item);

            Line(sb, "section module");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "world-module yes");
            WriteRemoteDataSaid(sb, h);
            Line(sb, "chan-shape yes");
            Line(sb, "first " + firstOutcome);
            Line(sb, "second " + secondOutcome);
        }

        // ── nomodule: the same script with the world's module answer null ──
        {
            using var h = RemoteDataHarness(yengine);
            Require(h.Scene.RequestModuleInterface<IXMLRPC>() == null,
                "the no-module section resolves an IXMLRPC");
            SceneObjectPart part = RemoteDataPlacedPrim(h);
            UUID item = h.RezScriptInto(part, RemoteDataScript);

            Require(h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
                "the no-module script did not settle: " + h.Diagnose(item));
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            Require(h.RunStateOf(item) == "Waiting", "the no-module script woke: " + h.RunStateOf(item));
            Require(RemoteDataMarkers(h) == 3, $"the no-module section said {RemoteDataMarkers(h)} marker lines, not 3");
            Require(RemoteDataErrors(h).Length == 1, $"the no-module section shouted {RemoteDataErrors(h).Length} errors, not 1");
            Require(RemoteDataCh7(h).Count == 0, $"the no-module section carried {RemoteDataCh7(h).Count} channel-7 lines, not 0");

            Line(sb, "section nomodule");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "world-module no");
            WriteRemoteDataSaid(sb, h);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the remote-data sections: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay (the same
    /// shape the scale sections run, Scale.cs).
    /// </summary>
    private static SchedulerHarness RemoteDataHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// The pin's real module on the scene: Initialise over a private config
    /// carrying the port (111-116, the gate for IsEnabled 189-192 and for
    /// AddRegion's registration 142-153), then AddRegion. PostInitialise never
    /// runs — it would start a real HTTP server on the port through MainServer
    /// (127-140) and leak it across the sets of one process. The private
    /// config keeps the harness's own untouched; the outbound filter it builds
    /// (124) carries the pin's defaults, whose blacklist covers the loopback
    /// destination the script sends to (OutboundUrlFilter.cs 145).
    /// </summary>
    private static XMLRPCModule RegisterRemoteDataModule(SchedulerHarness h, string port)
    {
        var config = new IniConfigSource();
        config.AddConfig("XMLRPC").Set("XmlRpcPort", port);
        var module = new XMLRPCModule();
        module.Initialise(config);
        Require(module.IsEnabled(), "the module is not enabled at the port");
        module.AddRegion(h.Scene);
        Require(h.Scene.RequestModuleInterface<IXMLRPC>() != null,
            "the scene does not resolve the IXMLRPC the module registered");
        return module;
    }

    /// <summary>The placed prim every section rezzes into (the scale sections' shape).</summary>
    private static SceneObjectPart RemoteDataPlacedPrim(SchedulerHarness h)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero,
                       Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        return part;
    }

    // ── The inbound request ───────────────────────────────────────────────────

    /// <summary>One inbound call and what its thread carried back.</summary>
    private sealed class RemoteDataCall
    {
        public Thread Thread = null!;
        public XmlRpcResponse? Response;
        public Exception? Thrown;
    }

    /// <summary>
    /// One inbound request at the module, on a helper thread: XmlRpcRemoteData
    /// blocks in its wait loop (485-489) until the script answers or the
    /// timeout faults, so the call runs off the tool thread while the tool
    /// pumps — the shape the sibling xmlrpc oracle's Handler uses. The request
    /// is the document BaseHttpServer's XML-RPC path builds: the struct with
    /// the three members the module reads (460-471), then the caller endpoint,
    /// the server Uri and the empty forwarded-for (XmlRequest's own request
    /// shape, per the sibling oracle's Param comments).
    /// </summary>
    private static RemoteDataCall RemoteDataStartInbound(XMLRPCModule module, string channel, int intValue, string stringValue)
    {
        var caller = new IPEndPoint(IPAddress.Parse("192.0.2.10"), 50000);
        var request = RemoteDataDeserialize(RemoteDataRequestBody(channel, intValue.ToString(), stringValue));
        request.Params.Add(caller);
        request.Params.Add(new Uri("http://192.0.2.1:9100/"));
        request.Params.Add(null);

        var call = new RemoteDataCall();
        call.Thread = new Thread(() =>
        {
            try
            {
                call.Response = module.XmlRpcRemoteData(request, caller);
            }
            catch (Exception ex)
            {
                call.Thrown = ex;
            }
        })
        { IsBackground = true };
        call.Thread.Start();
        return call;
    }

    private static XmlRpcRequest RemoteDataDeserialize(string body)
    {
        using var stream = new MemoryStream(Encoding.UTF8.GetBytes(body));
        using var reader = new StreamReader(stream);
        return (XmlRpcRequest)new XmlRpcRequestDeserializer().Deserialize(reader);
    }

    private static string RemoteDataRequestBody(string channel, string intValue, string stringValue) =>
        RemoteDataCallBody(
            RemoteDataMember("Channel", "string", channel)
            + RemoteDataMember("IntValue", "i4", intValue)
            + RemoteDataMember("StringValue", "string", stringValue));

    private static string RemoteDataCallBody(string members) =>
        "<?xml version=\"1.0\"?><methodCall><methodName>llRemoteData</methodName><params><param><value><struct>"
        + members + "</struct></value></param></params></methodCall>";

    private static string RemoteDataMember(string name, string type, string value) =>
        "<member><name>" + name + "</name><value><" + type + ">" + value + "</" + type + "></value></member>";

    /// <summary>
    /// The outcome line the recording carries: the answered reply's two fields
    /// (490-500 — the pin answers an ArrayList holding the one struct), the
    /// module's fault as code and text (SetFault's Hashtable), or the empty
    /// response a struct missing a key leaves (461-462).
    /// </summary>
    private static string RemoteDataOutcome(RemoteDataCall call)
    {
        Require(call.Response != null, "the inbound call carried no response");
        object? value = call.Response!.Value;
        if (value is Hashtable fault)
        {
            string code = fault.Contains("faultCode") ? Convert.ToString(fault["faultCode"]) ?? "" : "";
            string text = fault.Contains("faultString") ? Convert.ToString(fault["faultString"]) ?? "" : "";
            return $"fault={code} {text}";
        }
        if (value is ArrayList parameters && parameters.Count == 1 && parameters[0] is Hashtable members)
        {
            string str = members.Contains("StringValue") ? Convert.ToString(members["StringValue"]) ?? "" : "";
            string integer = members.Contains("IntValue") ? Convert.ToString(members["IntValue"]) ?? "" : "";
            return $"fault=none string={str} int={integer}";
        }
        return "fault=none empty";
    }

    // ── The recording's reads ─────────────────────────────────────────────────

    /// <summary>The one channel-7 line, or null: the script's own say of the open event's channel.</summary>
    private static string? RemoteDataChanLine(SchedulerHarness h)
    {
        var lines = RemoteDataCh7(h);
        Require(lines.Count <= 1, $"the script carried {lines.Count} channel-7 lines, not 1");
        return lines.Count == 0 ? null : lines[0];
    }

    private static List<string> RemoteDataCh7(SchedulerHarness h) =>
        h.SaidOn.Where(s => s.Channel == 7).Select(s => s.Message).ToList();

    private static int RemoteDataMarkers(SchedulerHarness h) => h.SaidOn.Count(s => s.Channel == 0);

    private static (int Channel, string Message)[] RemoteDataErrors(SchedulerHarness h) =>
        h.SaidOn.Where(s => s.Channel == DebugChannel).ToArray();

    /// <summary>
    /// The section's said lines: every channel-0 marker and the one deprecation
    /// shout, each as hex. RunSaidCases throws on any non-zero channel
    /// (Program.cs 347-351), so the set splits the way the lone-surrogate run
    /// does (384-397): the markers and the shout are recorded, and the
    /// channel-7 channel line is the tool's, not the recording's.
    /// </summary>
    private static void WriteRemoteDataSaid(StringBuilder sb, SchedulerHarness h)
    {
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel == 7) continue;
            Require(channel is 0 or DebugChannel, "the script said on channel " + channel);
            Line(sb, (channel == 0 ? "said 0 " : "error ") + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// The UUID shape the module's generated texts carry (UUID.Random,
    /// XMLRPCModule.cs 538): 36 characters, the hyphens at 8, 13, 18 and 23,
    /// hex elsewhere.
    /// </summary>
    private static bool RemoteDataIsUuid(string text)
    {
        if (text.Length != 36) return false;
        for (int i = 0; i < text.Length; i++)
        {
            if (i is 8 or 13 or 18 or 23)
            {
                if (text[i] != '-') return false;
            }
            else if (!Uri.IsHexDigit(text[i]))
            {
                return false;
            }
        }
        return true;
    }
}