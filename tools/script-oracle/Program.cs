// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The script oracle (P4.19). A real Phlox engine on a Tranquillity test scene,
// through the pin's Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs, with DoWork
// pumped by hand. It records three runs:
//
//   default.txt  Constants.DefaultScriptText rezzed in one prim: the events
//                the script ran, what it said, the chat each viewer got from
//                the pin's ChatModule, and the datagram the pin's
//                LLClientView.SendChatMessage makes of each of those calls.
//   flood.txt    A script asleep in state_entry, then 70 posts (touch_start
//                mixed with timer and on_rez): which posts were queued, which
//                were dropped, and the queue the script is left with.
//   detect.txt   P4.5's detect script (P4.19a): a touch through the scene's own
//                grab path and the script's own link message, and the detect
//                record each posted event carries, beside what the script's
//                llDetected* getters read of it.
//   listens.txt  P4.19c's listen recording: the filter chain Phlox applies in
//                order (channel, then distance, then name, key and message) -
//                its order shown by the timeout probes, since the checks'
//                deliveries alone are the same under any order: one probe
//                orders the distance check against the two regex checks, and
//                three order the name, key and message checks against each
//                other - a prim not hearing itself, the 64, 1000 and 20 caps,
//                a refused 65th listen kept as its own return, a speaker
//                exactly at the range not heard, and - beside the Phlox run -
//                an actual YEngine listener registered through the core
//                WorldComm module hearing the just-inside say and missing the
//                say at exactly the range.
//
// digest.txt is SHA-256 of default.txt, flood.txt, detect.txt and listens.txt joined.
// --yengine stands YEngine up first, as a region running both engines does; the
// files must not change.

using System.Collections;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using InWorldz.Phlox.Tests;
using InWorldz.Phlox.Types;
using InWorldz.Phlox.VM;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Chat;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using Phlox.ScriptEngine;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.ScriptOracle;

internal static class Program
{
    // The fields the Rust compare places its prim and viewers with.
    private static readonly UUID Source = new("00000000-0000-0000-0000-000000001111");
    private static readonly UUID Owner = new("00000000-0000-0000-0000-000000002222");
    private static readonly UUID NearId = new("00000000-0000-0000-0000-000000003333");
    private static readonly UUID FarId = new("00000000-0000-0000-0000-000000004444");
    private const string PrimName = "Prim";
    private static readonly Vector3 PrimAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 NearAt = new(12.5f, 50f, 23f);
    private static readonly Vector3 FarAt = new(100f, 200f, 23f);

    // The detect run's toucher (P4.19a): a presence the scene knows, so the touch
    // record's key and owner are its agent id and its name and group are the
    // presence's (Helpers.cs Populate, PhloxEngine.cs BuildTouchDetectParams).
    private static readonly UUID ToucherId = new("00000000-0000-0000-0000-000000005555");
    private static readonly Vector3 ToucherAt = new(12.5f, 45f, 23f);

    private const string FloodScript =
        "default\n{\n    state_entry()\n    {\n        llSleep(600.0);\n    }\n"
        + "    touch_start(integer n)\n    {\n    }\n"
        + "    timer()\n    {\n    }\n"
        + "    on_rez(integer p)\n    {\n    }\n}\n";

    // P4.5's detect script (P4.19a): what a touch carries and what a link message
    // carries. touch_start reads index 0 of the one record the touch posted; the
    // script then messages itself, and link_message reads index 0 of the empty
    // array the message posted, which is out of range (GetDetect, LSLSystemAPI.cs
    // 5196-5211, answers TOUCH_INVALID_FACE and TOUCH_INVALID_TEXCOORD there).
    private const string DetectScript =
        "// P4.5's detect script: what a touch carries and what a link message carries.\n"
        + "default\n{\n"
        + "    touch_start(integer num_detected)\n    {\n"
        + "        llSay(0, \"touch key \" + llDetectedKey(0));\n"
        + "        llSay(0, \"touch owner \" + llDetectedOwner(0));\n"
        + "        llSay(0, \"touch linknum \" + (string)llDetectedLinkNumber(0));\n"
        + "        llSay(0, \"touch face \" + (string)llDetectedTouchFace(0));\n"
        + "        llSay(0, \"touch st \" + (string)llDetectedTouchST(0));\n"
        + "        llSay(0, \"touch uv \" + (string)llDetectedTouchUV(0));\n"
        + "        llMessageLinked(LINK_SET, 257, \"detect\", NULL_KEY);\n"
        + "    }\n"
        + "    link_message(integer sender_num, integer num, string str, key id)\n    {\n"
        + "        llSay(0, \"link face \" + (string)llDetectedTouchFace(0));\n"
        + "        llSay(0, \"link st \" + (string)llDetectedTouchST(0));\n"
        + "        llSay(0, \"link uv \" + (string)llDetectedTouchUV(0));\n"
        + "        llSay(0, \"link key \" + llDetectedKey(0));\n"
        + "        llSay(0, \"link owner \" + llDetectedOwner(0));\n"
        + "        llSay(0, \"link linknum \" + (string)llDetectedLinkNumber(0));\n"
        + "    }\n"
        + "}\n";

    // ── The listens run (P4.19c) ──────────────────────────────────────────────

    // The listener prim and the speakers. Every speaker is a scene object the
    // listen manager can measure range from (DeliverChat re-reads the speaker's
    // and the listener's positions from the scene), and the positions put the
    // speakers at the distances the row names: Named and Other 5 m from the
    // listener, Inside 19 m, Edge exactly the 20 m of the say range.
    private static readonly UUID ListenerId = new("00000000-0000-0000-0000-000000006666");
    private static readonly UUID NamedId = new("00000000-0000-0000-0000-000000007777");
    private static readonly UUID OtherId = new("00000000-0000-0000-0000-000000008888");
    private static readonly UUID InsideId = new("00000000-0000-0000-0000-000000009999");
    private static readonly UUID EdgeId = new("00000000-0000-0000-0000-00000000aaaa");
    private static readonly UUID RateeId = new("00000000-0000-0000-0000-00000000bbbb");
    private static readonly UUID BurstId = new("00000000-0000-0000-0000-00000000cccc");
    private const string ListenerName = "Listener";
    private static readonly Vector3 ListenerAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 NamedAt = new(12.5f, 45f, 23f);
    private static readonly Vector3 OtherAt = new(17.5f, 40f, 23f);
    private static readonly Vector3 InsideAt = new(12.5f, 59f, 23f);
    private static readonly Vector3 EdgeAt = new(12.5f, 60f, 23f);
    private static readonly Vector3 RateeAt = new(100f, 200f, 23f);
    private static readonly Vector3 BurstAt = new(100f, 205f, 23f);

    // The YEngine listener run: an actual YEngine listener, registered
    // through the core WorldComm module the harness puts on the scene, and
    // the two YEngine speakers. The listener stands where the Phlox run's
    // listener stands; YInside is just inside the 20 m say range (19 m) and
    // YEdge exactly at it — the geometry the row's exact-range case turns
    // on, on both engines.
    private static readonly UUID YListenerId = new("00000000-0000-0000-0000-00000000dddd");
    private static readonly UUID YInsideId = new("00000000-0000-0000-0000-00000000eeee");
    private static readonly UUID YEdgeId = new("00000000-0000-0000-0000-00000000ffff");
    private const string YListenerName = "YListener";
    private const int YListenChannel = 41;

    // The rate window the manager's own test seam pins to (PhloxListenManager
    // .CurrentSecond, "a test sets its own"), so the 25-say burst meets one
    // second however long the run takes and the recording cannot straddle a
    // wall-clock boundary. The file carries the pinned value (the rate-window
    // line), so the replay reads the window from the recording instead of a
    // test-local constant.
    private const long RateWindowSecond = 1764806400;
    private const int BurstMessages = 25;

    // The listener script (P4.19c): four listens, one filter each over the
    // plain channel, and the script's own say on its own channel - the self
    // case. The key filter carries the Named speaker's key as a literal, so
    // the script hash ties the file to the registered filters.
    private static string ListenerScript() =>
        "// P4.19c's listen script: the filter chain Phlox applies, in order -\n"
        + "// channel, then distance, then name, key and message. Each listen\n"
        + "// adds one filter over the plain channel 11; the script's own say on\n"
        + "// its own channel is the self case.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llListen(11, \"\", NULL_KEY, \"\");\n"
        + "        llListen(12, \"Named\", NULL_KEY, \"\");\n"
        + "        llListen(13, \"\", \"" + NamedId + "\", \"\");\n"
        + "        llListen(14, \"\", NULL_KEY, \"exact words\");\n"
        + "        llSay(11, \"myself\");\n"
        + "    }\n"
        + "    listen(integer channel, string name, key id, string message)\n    {\n    }\n"
        + "}\n";

    // The speakers, one at a time, each in its own prim. Named speaks six
    // lines: one per filter case (a heard plain line, a wrong channel, a heard
    // name, key and message line, and two refusals). Other speaks the two
    // lines only its own identity can answer for. Inside is the speaker just
    // inside the range; Edge is the speaker exactly at it.
    private const string NamedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(11, \"hello there\");\n"
        + "        llSay(21, \"wrong channel\");\n"
        + "        llSay(12, \"hi\");\n"
        + "        llSay(13, \"keyed\");\n"
        + "        llSay(14, \"exact words\");\n"
        + "        llSay(14, \"almost exact\");\n"
        + "    }\n}\n";

    private const string OtherScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(12, \"hi\");\n"
        + "        llSay(13, \"keyed\");\n"
        + "    }\n}\n";

    private const string InsideScript =
        "default\n{\n    state_entry()\n    {\n        llSay(11, \"nearby\");\n    }\n}\n";

    private const string EdgeScript =
        "default\n{\n    state_entry()\n    {\n        llSay(11, \"at the edge\");\n    }\n}\n";

    // The YEngine listener: one open listen on the YEngine channel. The listen
    // handler relays the four arguments it was given on channel 0,
    // pipe-separated, and the run records them in the file's own form. A
    // speaker exactly at the say range is not heard: WorldCommModule
    // .TryEnqueueMessage fires only when maxDistanceSQ is strictly greater than
    // the squared distance (WorldCommModule.cs 737).
    private static string YListenerScript() =>
        "// P4.19c's YEngine listen script: the delivery predicate\n"
        + "// WorldCommModule applies to a YEngine listener. The listen\n"
        + "// handler relays the four arguments on channel 0, pipe-\n"
        + "// separated; the run records them in the file's own form.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llListen(41, \"\", NULL_KEY, \"\");\n"
        + "    }\n"
        + "    listen(integer channel, string name, key id, string message)\n    {\n"
        + "        llSay(0, \"y \" + (string)channel + \"|\" + name + \"|\" + id + \"|\" + message);\n"
        + "    }\n"
        + "}\n";

    // The YEngine speakers, one just inside the range (19 m) and one exactly at
    // it (20 m). Their say is on the YEngine listen channel.
    private const string YInsideScript =
        "default\n{\n    state_entry()\n    {\n        llSay(41, \"just inside\");\n    }\n}\n";

    private const string YEdgeScript =
        "default\n{\n    state_entry()\n    {\n        llSay(41, \"at the edge\");\n    }\n}\n";

    // The rate cap: a second listener on channel 31, and a burst of 25 says at
    // it from 5 m away. The first 20 are delivered, the rest refused (the
    // manager's 20-per-second cap, PhloxListenManager.IsRateLimited).
    private const string RateeScript =
        "default\n{\n    state_entry()\n    {\n        llListen(31, \"\", NULL_KEY, \"\");\n    }\n"
        + "    listen(integer channel, string name, key id, string message)\n    {\n    }\n}\n";

    private static string BurstScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        for (int i = 1; i <= BurstMessages; i++)
            sb.Append("        llSay(31, \"burst " + i + "\");\n");
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // The distance probe (P4.19c): the checks in DeliverChat are pure
    // predicates and delivery is their conjunction, so every permutation of
    // channel, distance, name, key and message predicts the same deliveries -
    // the recording's five heard lines cannot show the order. The name and
    // message checks do leave a side effect when their osListenRegex times
    // out: RegexMatches switches the listener off and the owner is told once
    // (PhloxListenManager 619-642). So this probe holds the pin's own timing
    // case (ListenRegexTimeoutTests' Evil pattern and its 30-a Victim input)
    // as a message regex and a name regex, and speaks it from one speaker
    // beyond the say range and one inside it: the far speaker's lines refused
    // at the distance check leave both probe listeners active and unshouted -
    // the distance check ran before them - and the near speaker's lines time
    // both regexes out. The speakers are named with the input and say it, so
    // either check that runs times out on them. That orders the distance
    // check against the two regex checks; the three order probes below order
    // the name, key and message checks against each other.
    private const string ProbeEvil = "(a+)+$";
    private static readonly string ProbeInput = new string('a', 30) + "!";
    private const int ProbeMessageChannel = 41;
    private const int ProbeNameChannel = 42;
    private const int DebugChannel = 0x7FFFFFFF;

    private static readonly UUID ProbeListenerId = new("00000000-0000-0000-0000-00000000dddd");
    private static readonly UUID ProbeFarId = new("00000000-0000-0000-0000-00000000eeee");
    private static readonly UUID ProbeNearId = new("00000000-0000-0000-0000-00000000ffff");
    private static readonly Vector3 ProbeFarAt = new(12.5f, 65f, 23f);
    private static readonly Vector3 ProbeNearAt = new(12.5f, 45f, 23f);

    // The probe listener's script: a message regex on 41 and a name regex on
    // 42, and the handles it reports. The probe speakers - one beyond the say
    // range, one inside it - are each named with the input and say it on both
    // channels.
    private static string ProbeScript() =>
        "// P4.19c's order probe: the name and message regexes that time out.\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        integer m = osListenRegex(" + ProbeMessageChannel + ", \"\", NULL_KEY, \"" + ProbeEvil + "\", OS_LISTEN_REGEX_MESSAGE);\n"
        + "        integer n = osListenRegex(" + ProbeNameChannel + ", \"" + ProbeEvil + "\", NULL_KEY, \"\", OS_LISTEN_REGEX_NAME);\n"
        + "        llSay(0, \"probe m=\" + (string)m + \" n=\" + (string)n);\n"
        + "    }\n"
        + "    listen(integer channel, string name, key id, string message)\n    {\n    }\n"
        + "}\n";

    private static string ProbeSpeakerScript() =>
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(" + ProbeMessageChannel + ", \"" + ProbeInput + "\");\n"
        + "        llSay(" + ProbeNameChannel + ", \"" + ProbeInput + "\");\n"
        + "    }\n"
        + "}\n";

    // The name, key and message order probes (P4.19c). The key check and the
    // exact name and message comparisons are pure, so a delivery alone cannot
    // order them - but RegexMatches leaves a side effect when a regex times
    // out, and ordering any regex check against a pure check is observable
    // through that side effect. At the pin the order is name (PhloxListenManager
    // 563), key (568), then message (572), and each probe below pairs a check
    // that refuses with a later regex that times out, so that order is the only
    // one that leaves the recorded states:
    //
    //   name before key: an evil name regex behind a key no speaker carries,
    //     spoken to by a speaker named with the input. The name runs first and
    //     times out, which switches the listener off and shouts the pin's
    //     notice; a key first would refuse and leave the listener active with
    //     nothing shouted.
    //   key before message: a key no speaker carries ahead of an evil message
    //     regex. The key refuses first, so the listener stays active and
    //     nothing is shouted; a message first would time out and disable it.
    //   name before message: an exact name no speaker carries ahead of an evil
    //     message regex. The name refuses first and the listener stays active;
    //     a message first would time out and disable it.
    //
    // The three speakers stand inside the say range, so the distance check
    // (557) lets each line through and the probe's own checks are reached;
    // the distance check against the two regex checks is the probe above.
    private const int OrderNameKeyChannel = 43;
    private const int OrderKeyMessageChannel = 44;
    private const int OrderNameMessageChannel = 45;

    // The exact name the third probe's listener holds. No speaker carries it,
    // so that check refuses before the message regex can run.
    private const string OrderExactName = "NotTheSpeaker";

    private static readonly UUID OrderListenerId = new("00000000-0000-0000-0000-00000000a001");
    private static readonly UUID OrderNameKeySpeakerId = new("00000000-0000-0000-0000-00000000a002");
    private static readonly UUID OrderKeyMessageSpeakerId = new("00000000-0000-0000-0000-00000000a003");
    private static readonly UUID OrderNameMessageSpeakerId = new("00000000-0000-0000-0000-00000000a004");

    // A key no speaker carries: the first two probes' key filter.
    private static readonly UUID OrderWrongKey = new("00000000-0000-0000-0000-00000000a005");
    private static readonly Vector3 OrderListenerAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 OrderNameKeyAt = new(12.5f, 45f, 23f);
    private static readonly Vector3 OrderKeyMessageAt = new(12.5f, 46f, 23f);
    private static readonly Vector3 OrderNameMessageAt = new(12.5f, 47f, 23f);

    // The order probe listener: one listen per pair, each pairing a check that
    // refuses with a later regex that times out, and the three registrations'
    // own returns.
    private static string OrderScript() =>
        "// P4.19c's name/key/message order probes: each listen pairs a check\n"
        + "// that refuses with a later regex that times out.\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        integer a = osListenRegex(" + OrderNameKeyChannel + ", \"" + ProbeEvil + "\", \"" + OrderWrongKey + "\", \"\", OS_LISTEN_REGEX_NAME);\n"
        + "        integer b = osListenRegex(" + OrderKeyMessageChannel + ", \"\", \"" + OrderWrongKey + "\", \"" + ProbeEvil + "\", OS_LISTEN_REGEX_MESSAGE);\n"
        + "        integer c = osListenRegex(" + OrderNameMessageChannel + ", \"" + OrderExactName + "\", NULL_KEY, \"" + ProbeEvil + "\", OS_LISTEN_REGEX_MESSAGE);\n"
        + "        llSay(0, \"order a=\" + (string)a + \" b=\" + (string)b + \" c=\" + (string)c);\n"
        + "    }\n"
        + "    listen(integer channel, string name, key id, string message)\n    {\n    }\n"
        + "}\n";

    // One speaker per probe, each named with the input and saying it on the
    // channel its probe holds, so whichever of the two regex checks runs first
    // runs on the pin's own timing input.
    private static string OrderSpeakerScript(int channel) =>
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(" + channel + ", \"" + ProbeInput + "\");\n"
        + "    }\n"
        + "}\n";

    // The cap fill: 64 llListen calls, one over the 64 the shipped ini sets,
    // then a 65th whose own return the file keeps. Scripts 1 to 15 take all
    // 64 and are refused the 65th by the per-script cap; the 16th meets the
    // region cap first, starting at the 960 the first fifteen hold and ending
    // at 1000. The shape is the pin's own: ListenCapConfigTests'
    // AConfigured64GivesAScript64ListensAndThe65thReturnsMinusOne fills 64,
    // then makes the call over the cap separately and checks its return is
    // -1, and ListenLimitTests' fill declares the loop and handle variables
    // at the top of the block, assigns the declared i in the for clause and
    // pre-increments the counts. Keeping the 65th's return apart keeps a
    // refusal that came earlier, and a 65th that succeeded, out of the totals.
    private const string FillScript =
        "// P4.19c's cap fill: 64 llListen calls, then one over the cap, its return kept.\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        integer i;\n        integer h;\n"
        + "        integer accepted = 0;\n        integer refused = 0;\n"
        + "        for (i = 1; i <= 64; ++i)\n        {\n"
        + "            h = llListen(2000 + i, \"\", NULL_KEY, \"\");\n"
        + "            if (h > 0) ++accepted;\n"
        + "            if (h <= 0) ++refused;\n        }\n"
        + "        integer over = llListen(2065, \"\", NULL_KEY, \"\");\n"
        + "        llSay(0, (string)accepted + \" \" + (string)refused + \" \" + (string)over);\n    }\n}\n";

    // The flood: 70 posts while the script sleeps. 63 touch_start and one
    // timer fill the queue to 64. The next touch_start meets a queue of
    // exactly 64; then on_rez, touch_start and timer go on past it.
    private static readonly (SupportedEventList.Events Type, int Count)[] FloodPosts =
    {
        (SupportedEventList.Events.TOUCH_START, 30),
        (SupportedEventList.Events.TIMER, 1),
        (SupportedEventList.Events.TOUCH_START, 33),
        (SupportedEventList.Events.TOUCH_START, 1),
        (SupportedEventList.Events.ON_REZ, 1),
        (SupportedEventList.Events.TOUCH_START, 2),
        (SupportedEventList.Events.TIMER, 1),
        (SupportedEventList.Events.TOUCH_START, 1),
    };

    private static readonly TimeSpan Cap = TimeSpan.FromSeconds(120);

    private static int Main(string[] args)
    {
        bool yengine = args.Contains("--yengine");
        string[] rest = args.Where(a => a != "--yengine").ToArray();
        if (rest.Length != 4 || (rest[0] != "generate" && rest[0] != "verify") || rest[2] != "--revision")
        {
            Console.Error.WriteLine("usage: ScriptOracle generate|verify <directory> --revision <sha> [--yengine]");
            return 2;
        }
        string action = rest[0];
        string directory = Path.GetFullPath(rest[1]);
        string revision = rest[3];
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        // SceneHelpers loads the simulator service assemblies relative to the working directory.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        string defaults;
        string flood;
        string detect;
        string listens;
        try
        {
            defaults = RunDefault(revision, yengine);
            flood = RunFlood(revision, yengine);
            detect = RunDetect(revision, yengine);
            listens = RunListens(revision, yengine);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e);
            return 1;
        }

        var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
        byte[] defaultBytes = utf8.GetBytes(defaults);
        byte[] floodBytes = utf8.GetBytes(flood);
        byte[] detectBytes = utf8.GetBytes(detect);
        byte[] listensBytes = utf8.GetBytes(listens);
        string digest = Hex(SHA256.HashData(
            defaultBytes.Concat(floodBytes).Concat(detectBytes).Concat(listensBytes).ToArray())) + "\n";
        var files = new (string Name, byte[] Bytes)[]
        {
            ("default.txt", defaultBytes),
            ("flood.txt", floodBytes),
            ("flood.lsl", utf8.GetBytes(FloodScript)),
            ("detect.txt", detectBytes),
            ("detect.lsl", utf8.GetBytes(DetectScript)),
            ("listens.txt", listensBytes),
            ("listens.lsl", utf8.GetBytes(ListenerScript())),
            ("ylistens.lsl", utf8.GetBytes(YListenerScript())),
            ("digest.txt", utf8.GetBytes(digest)),
        };

        if (action == "generate")
        {
            Directory.CreateDirectory(directory);
            foreach (var (name, bytes) in files) File.WriteAllBytes(Path.Combine(directory, name), bytes);
            Console.WriteLine($"script oracle: wrote {directory} ({digest.Trim()})");
            return 0;
        }
        int failures = 0;
        foreach (var (name, bytes) in files)
        {
            string path = Path.Combine(directory, name);
            if (!SameBytes(path, bytes))
            {
                Console.Error.WriteLine($"script oracle: {name} differs from this run");
                failures++;
            }
        }
        if (failures != 0) return 1;
        Console.WriteLine($"script oracle: {directory} matches ({digest.Trim()})");
        return 0;
    }

    /// <summary>
    /// Whether the file at <paramref name="path"/> holds exactly <paramref name="want"/>. It reads at most one byte
    /// more than <paramref name="want"/>, so an oversized file is a mismatch and is never read whole.
    /// </summary>
    private static bool SameBytes(string path, byte[] want)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            byte[] got = new byte[want.Length + 1];
            int filled = 0;
            while (filled < got.Length)
            {
                int n = file.Read(got, filled, got.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            return filled == want.Length && got.AsSpan(0, filled).SequenceEqual(want);
        }
        catch (IOException)
        {
            return false;
        }
        catch (UnauthorizedAccessException)
        {
            return false;
        }
    }

    // ── The default script ────────────────────────────────────────────────────

    private static string RunDefault(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        var near = Viewer(h, NearId, NearAt);
        var far = Viewer(h, FarId, FarAt);
        var nearChat = new List<ChatCall>();
        var farChat = new List<ChatCall>();
        near.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) => { lock (nearChat) nearChat.Add(new ChatCall(m, t, p, n, f, o, s, a)); };
        far.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) => { lock (farChat) farChat.Add(new ChatCall(m, t, p, n, f, o, s, a)); };

        string source = Constants.DefaultScriptText;
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.Said.Count > 0, Cap))
            throw new InvalidOperationException("the default script did not finish state_entry: " + h.Diagnose(item));
        // A fixed window after it, so an event or a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the default script is " + h.RunStateOf(item));

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "prim " + PrimName + " " + Source + " owner " + Owner + " at " + V(PrimAt));
        Line(sb, "viewer near " + NearId + " at " + V(NearAt));
        Line(sb, "viewer far " + FarId + " at " + V(FarAt));
        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (var (channel, message) in h.SaidOn) Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        ChatCall[] nearCalls;
        ChatCall[] farCalls;
        lock (nearChat) nearCalls = nearChat.ToArray();
        lock (farChat) farCalls = farChat.ToArray();
        foreach (ChatCall c in nearCalls) Line(sb, "chat near " + c.Fields());
        foreach (ChatCall c in farCalls) Line(sb, "chat far " + c.Fields());
        // TestClient takes SendChatMessage's arguments before any bytes are made. Each call is handed to the pin's
        // own LLClientView.SendChatMessage on a fresh circuit, and the datagram it puts on the socket is recorded.
        foreach (ChatCall c in nearCalls) Line(sb, "packet near " + Hex(c.Datagram()));
        foreach (ChatCall c in farCalls) Line(sb, "packet far " + Hex(c.Datagram()));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    private static TestClient Viewer(SchedulerHarness h, UUID id, Vector3 at)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, id);
        sp.AbsolutePosition = at;
        if (Vector3.Distance(sp.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException("viewer " + id + " is at " + sp.AbsolutePosition + ", not " + at);
        return (TestClient)sp.ControllingClient;
    }

    /// <summary>One SendChatMessage call a viewer's TestClient received, with the arguments as passed.</summary>
    private sealed record ChatCall(
        string Message, byte Type, Vector3 From, string Name, UUID Source, UUID Owner, byte SourceType, byte Audible)
    {
        public string Fields()
            => "type " + Type + " source " + SourceType + " audible " + Audible
               + " from " + Source + " owner " + Owner + " at " + V(From)
               + " name " + Hex(Encoding.UTF8.GetBytes(Name ?? string.Empty))
               + " message " + Hex(Encoding.UTF8.GetBytes(Message ?? string.Empty));

        /// <summary>
        /// The datagram the pin's LLClientView.SendChatMessage sends for this call: the first reliable packet of a
        /// fresh LLUDPClient, sent through LLUDPServer to a loopback socket and read back from it.
        /// </summary>
        public byte[] Datagram()
        {
            using var listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            var remote = (IPEndPoint)listener.Client.LocalEndPoint!;
            using var serverSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            var server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", serverSocket);
            var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            var parent = new TokenBucket(null, rates.Total, rates.Total);
            var client = new LLUDPClient(server, rates, parent, 1, UUID.Zero, remote, 0, 0);
            if (!client.IsConnected)
                throw new InvalidOperationException("the capture circuit is not connected");
            var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(view, "m_udpServer", server);
            SetMember(view, "m_udpClient", client);
            view.SendChatMessage(Message, Type, From, Name, Source, Owner, SourceType, Audible);
            listener.Client.ReceiveTimeout = 2000;
            IPEndPoint from = new(IPAddress.Any, 0);
            byte[] got = listener.Receive(ref from);
            if (got.Length < 10 || got[0] != 0x40 || got[1] != 0 || got[2] != 0 || got[3] != 0 || got[4] != 1
                || got[6] != 0xff || got[7] != 0xff || got[8] != 0 || got[9] != 139)
                throw new InvalidOperationException(
                    "the chat datagram is not the first reliable ChatFromSimulator "
                    + Convert.ToHexString(got.AsSpan(0, Math.Min(10, got.Length))));
            if (client.CurrentSequence != 1)
                throw new InvalidOperationException("the capture circuit is at sequence " + client.CurrentSequence);
            listener.Client.ReceiveTimeout = 200;
            try
            {
                listener.Receive(ref from);
                throw new InvalidOperationException("SendChatMessage sent more than one datagram");
            }
            catch (SocketException e) when (e.SocketErrorCode == SocketError.TimedOut)
            {
            }
            return got;
        }
    }

    private static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
        }
        throw new InvalidOperationException(name + " was not found");
    }

    // ── The flood ─────────────────────────────────────────────────────────────

    private static string RunFlood(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID item = h.RezScript(FloodScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the flood script did not reach llSleep: " + h.Diagnose(item));
        if (tap.Queue().Count != 0)
            throw new InvalidOperationException("the flood script's queue is not empty before the flood");

        var exe = h.Engine.GetType().GetField("m_ExeScheduler", BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(h.Engine)!;
        var post = exe.GetType().GetMethod("PostEvent")!;
        var posts = new List<(SupportedEventList.Events Type, PostedEvent Evt, Ref<bool> Completed)>();
        foreach (var (type, count) in FloodPosts)
        {
            for (int i = 0; i < count; i++)
            {
                var done = new Ref<bool>();
                var evt = new PostedEvent
                {
                    EventType = type,
                    Args = type switch
                    {
                        SupportedEventList.Events.TOUCH_START => new object[] { 1 },
                        SupportedEventList.Events.ON_REZ => new object[] { 0 },
                        _ => Array.Empty<object>(),
                    },
                    Completed = () => done.Value = true,
                };
                posts.Add((type, evt, done));
                post.Invoke(exe, new object[] { item, evt });
            }
        }
        // One pass of the execution scheduler takes the posts in; the script sleeps through it.
        tap.ExePass();
        if (h.RunStateOf(item) != "Sleeping")
            throw new InvalidOperationException("the flood script woke: " + h.RunStateOf(item));
        var exePending = exe.GetType().GetProperty("PendingEventCount", BindingFlags.NonPublic | BindingFlags.Instance)!;
        if ((int)exePending.GetValue(exe)! != 0)
            throw new InvalidOperationException("posts are still pending after the pass");

        List<PostedEvent> queue = tap.Queue();
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(FloodScript))));
        Line(sb, "busy " + h.RunStateOf(item));
        int dropped = 0;
        for (int i = 0; i < posts.Count; i++)
        {
            var (type, evt, completed) = posts[i];
            bool queued = queue.Any(q => ReferenceEquals(q, evt));
            if (queued == completed.Value)
                throw new InvalidOperationException($"post {i + 1} is {(queued ? "queued and completed" : "neither queued nor completed")}");
            if (!queued) dropped++;
            Line(sb, $"post {i + 1} {type} {(queued ? "queued" : "dropped")}");
        }
        Line(sb, "posted " + posts.Count);
        Line(sb, "dropped " + dropped);
        Line(sb, "queued " + queue.Count);
        foreach (var evt in queue)
        {
            int index = posts.FindIndex(p => ReferenceEquals(p.Evt, evt));
            if (index < 0) throw new InvalidOperationException("the queue holds an event the flood did not post: " + evt.EventType);
            Line(sb, $"queue {index + 1} {evt.EventType}");
        }
        return sb.ToString();
    }

    // ── The detect record ─────────────────────────────────────────────────────

    // P4.19a: the P4.5 detect script on Phlox. A touch goes through the scene's own
    // grab path, so the engine builds the detect record itself (BuildTouchDetectParams
    // and ConvertDetectParams, PhloxEngine.cs 1168-1189 and 2477-2510); the script's
    // llMessageLinked posts the link_message with the empty detect array the engine
    // gives it (LSLSystemAPI.cs 3076-3089). The file carries both layers: what each
    // posted event holds, and what the script's getters read of it.
    private static string RunDetect(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        // A presence the scene knows, so BuildTouchDetectParams takes the Populate path:
        // the record's key and owner are the toucher's agent id, and its name, group and
        // position come from the presence (Helpers.cs Populate).
        var presence = SceneHelpers.AddScenePresence(h.Scene, ToucherId);
        presence.AbsolutePosition = ToucherAt;
        if (Vector3.Distance(presence.AbsolutePosition, ToucherAt) > 0.01f)
            throw new InvalidOperationException("toucher " + ToucherId + " is at " + presence.AbsolutePosition + ", not " + ToucherAt);
        var toucher = (TestClient)presence.ControllingClient;

        // The surface data a viewer's touch carries: the region reads it from the grab's
        // SurfaceTouchEventArgs, and DetectParams' write-only setter copies it into the
        // record (Helpers.cs). Null would leave the TOUCH_INVALID defaults; the run gives
        // real values so the record shows the copy, and the out-of-range link_message reads
        // show the defaults the row names.
        var surface = new SurfaceTouchEventArgs
        {
            FaceIndex = 2,
            STCoord = new Vector3(0.25f, 0.75f, 0f),
            UVCoord = new Vector3(0.5f, 0.25f, 0f),
        };

        string source = DetectScript;
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the detect script did not finish state_entry: " + h.Diagnose(item));

        // The scene's own touch path: EventManager.TriggerObjectGrab into the engine's
        // OnObjectGrab (PhloxEngine.cs 1115-1127). PostObjectEvent delivers on a pool
        // lane, so the run waits for the post to land before any DoWork: the tap then
        // wraps the event before the scheduler runs it.
        h.Scene.EventManager.TriggerObjectGrab(part.LocalId, part.LocalId, Vector3.Zero, toucher, surface);
        if (!tap.PumpUntilPosted(SupportedEventList.Events.TOUCH_START, Cap))
            throw new InvalidOperationException("the touch was not posted to the script");
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.TOUCH_START) && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the touch did not finish: " + h.Diagnose(item));

        // The script's own llMessageLinked posts link_message with an empty detect array;
        // it arrives on the same pool lane while the touch is still running or just after.
        if (!tap.PumpUntilPosted(SupportedEventList.Events.LINK_MESSAGE, Cap))
            throw new InvalidOperationException("the link message was not posted to the script");
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.LINK_MESSAGE) && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the link message did not finish: " + h.Diagnose(item));
        // A fixed window after it, so an event that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the detect script is " + h.RunStateOf(item));

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "prim " + PrimName + " " + Source + " owner " + Owner + " at " + V(PrimAt));
        Line(sb, "toucher " + ToucherId + " at " + V(ToucherAt));
        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (PostedEvent evt in tap.Seen())
        {
            if (evt.EventType != SupportedEventList.Events.TOUCH_START
                && evt.EventType != SupportedEventList.Events.LINK_MESSAGE) continue;
            DetectVariables[] vars = evt.DetectVars ?? Array.Empty<DetectVariables>();
            Line(sb, "detect " + evt.EventType + " " + vars.Length);
            for (int i = 0; i < vars.Length; i++)
            {
                DetectVariables d = vars[i];
                Line(sb, "detect " + evt.EventType + " " + i
                     + " key " + (d.Key ?? "(null)")
                     + " owner " + (d.Owner ?? "(null)")
                     + " group " + (d.Group ?? "(null)")
                     + " linknum " + d.LinkNumber
                     + " face " + d.TouchFace
                     + " st " + V3(d.TouchST)
                     + " uv " + V3(d.TouchUV));
            }
        }
        foreach (var (channel, message) in h.SaidOn) Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    // ── The listens ───────────────────────────────────────────────────────────

    // P4.19c: Phlox's listen delivery, PhloxListenManager.DeliverChat
    // (485-583): an active listen, then the channel, then the speaker's prim,
    // then the distance when the chat is ranged, then the name, key and message
    // filters, then the rate cap, and only then the post (PostListenEvent,
    // 751-778). One equality is the row's: the range test is `>=` on the
    // squared distance (557), so a speaker exactly at the range is not heard.
    //
    // The run carries the shipped caps: [LL-Functions] max_listens_per_script
    // 64 and max_listens_per_region 1000 (RegionServerDefaults.ini 2180 and
    // 2184); the rate key ships commented (2568), so the code default of 20
    // per second stands (PhloxListenManager 69-77). The [Chat] distances ship
    // at the code defaults (whisper 10, say 20, shout 100), so the harness
    // leaves that section out and the run reads the effective numbers back.
    //
    // Four harnesses. The first: the listener prim holds four listens, one
    // filter each over the plain channel; four speaker prims speak at it in
    // turn (the listener's own say on its own channel is the self case); then
    // the rate cap, with the manager's own test seam pinning the rate window.
    // The second is the distance probe: a listener holding the pin's timing
    // case as regexes on the name and message checks, a speaker beyond the say
    // range whose lines the distance check refuses before them, and one inside
    // the range whose lines time them out. The third is the name, key and
    // message order probe: three listeners, each pairing a check that refuses
    // with a later regex that times out, and one speaker per listener inside
    // the range. The fourth fills the region cap: sixteen scripts of 64
    // llListen calls plus one over the cap, the last starting at the 960 the
    // first fifteen hold and ending at 1000, and each script's report carries
    // the 65th call's own return.
    private static string RunListens(string revision, bool yengine)
    {
        string engine;
        string source;
        int perScript;
        int perRegion;
        int rate;
        int whisper;
        int say;
        int shout;
        int queue;
        int delivered;
        long dropped;
        var chats = new List<(string Speaker, int Channel, string Message)>();
        var listenLines = new List<string>();

        // The filter chain, the self case, the range and the rate cap, on one
        // harness. With YEngine registered first, this harness holds the
        // process-wide YEngine gate, so it is disposed before the fill harness
        // below is made.
        using (var h = new SchedulerHarness(ShippedListenCaps, withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            var listen = h.Engine.ListenManager;
            RequireShippedCaps(listen);
            engine = h.Engine.Name;
            source = ListenerScript();
            perScript = listen.MaxListensPerScript;
            perRegion = listen.MaxListensPerRegion;
            rate = listen.MaxListenEventsPerSecond;
            // The ranges the engine enforces, read back so the file carries
            // the numbers the run used rather than the ones the ini names.
            whisper = Distance(h.Engine, "m_WhisperDistance");
            say = Distance(h.Engine, "m_SayDistance");
            shout = Distance(h.Engine, "m_ShoutDistance");

            // The listener prim and its script. Its own say on its own channel
            // is the self case: a prim never hears its own chat (538).
            var listenerPart = AddPrim(h, ListenerName, ListenerId, ListenerAt);
            UUID item = h.RezScriptInto(listenerPart, source);
            var tap = new EventTap(h, item);
            if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException("the listen script did not finish state_entry: " + h.Diagnose(item));
            if (listen.ListenCount != 4)
                throw new InvalidOperationException("the listener holds " + listen.ListenCount + " listens, not 4");
            foreach (var (channel, message) in h.SaidOn) chats.Add((ListenerName, channel, message));

            // Each speaker in turn, with the number of listens it must bring
            // the listener to: Named answers the plain, name, key and message
            // filters, Inside is just inside the range, Edge is exactly at it
            // and Other is refused by the name and key filters.
            Speak(h, tap, chats, "Named", NamedId, NamedAt, NamedScript, 4);
            Speak(h, tap, chats, "Inside", InsideId, InsideAt, InsideScript, 5);
            Speak(h, tap, chats, "Edge", EdgeId, EdgeAt, EdgeScript, 5);
            Speak(h, tap, chats, "Other", OtherId, OtherAt, OtherScript, 5);

            if (!tap.PumpUntil(() => tap.Log.Count(e => e == "LISTEN ran") == 5
                    && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException("the listener did not run the five listens it heard");
            if (SeenListens(tap) != 5)
                throw new InvalidOperationException("the listener heard " + SeenListens(tap) + " listens, not 5");
            if (tap.Queue().Count != 0)
                throw new InvalidOperationException("the listener's queue is not empty");

            // The rate cap: a second listener on channel 31, and the burst of
            // 25 says at it. The manager's seam pins the window, so the burst
            // meets one second however long the run takes.
            listen.CurrentSecond = () => RateWindowSecond;
            var rateePart = AddPrim(h, "Ratee", RateeId, RateeAt);
            UUID rateeItem = h.RezScriptInto(rateePart, RateeScript);
            var rateeTap = new EventTap(h, rateeItem);
            if (!rateeTap.PumpUntil(() => rateeTap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && h.RunStateOf(rateeItem) == "Waiting" && listen.ListenCount == 5, Cap))
                throw new InvalidOperationException("the rate listener did not finish state_entry: " + h.Diagnose(rateeItem));
            long droppedBefore = listen.DroppedListenEvents;
            var burstPart = AddPrim(h, "Burst", BurstId, BurstAt);
            UUID burstItem = h.RezScriptInto(burstPart, BurstScript());
            if (!rateeTap.PumpUntil(() => h.RunStateOf(burstItem) == "Waiting", Cap))
                throw new InvalidOperationException("the burst did not finish state_entry: " + h.Diagnose(burstItem));
            if (!rateeTap.PumpUntil(() => rateeTap.Log.Count(e => e == "LISTEN ran")
                    == rate && h.RunStateOf(rateeItem) == "Waiting", Cap))
                throw new InvalidOperationException("the burst did not fill the rate window");
            // A fixed window: the refused says must stay refused. The number
            // the file carries is the delivery the engine observed, checked
            // against the cap read back from it, not the code's constant.
            rateeTap.PumpFor(TimeSpan.FromMilliseconds(250));
            delivered = SeenListens(rateeTap);
            if (delivered != rate)
                throw new InvalidOperationException("the rate listener heard " + delivered
                    + " listens, not the cap's " + rate);
            if (rateeTap.Queue().Count != 0)
                throw new InvalidOperationException("the rate listener's queue is not empty");
            dropped = listen.DroppedListenEvents - droppedBefore;
            if (BurstMessages != delivered + dropped)
                throw new InvalidOperationException("the burst's " + BurstMessages
                    + " says are not " + delivered + " delivered and " + dropped + " refused");
            queue = tap.Queue().Count;
            foreach (PostedEvent evt in tap.Seen())
            {
                if (evt.EventType != SupportedEventList.Events.LISTEN) continue;
                object[] args = evt.Args;
                if (args.Length != 4 || args[0] is not int channel || args[1] is not string speakerName
                    || args[2] is not string speakerKey || args[3] is not string text)
                    throw new InvalidOperationException("the listen event does not carry channel, name, key and message");
                listenLines.Add("listen " + channel + " " + speakerName + " " + speakerKey
                                + " " + Hex(Encoding.UTF8.GetBytes(text)));
            }
        }

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "caps per-script " + perScript + " per-region " + perRegion + " rate " + rate);
        // The window the rate phase pinned the manager's seam to, so the replay
        // reads the value the harness used rather than choosing its own.
        Line(sb, "rate-window " + RateWindowSecond);
        Line(sb, "ranges whisper " + whisper + " say " + say + " shout " + shout);
        Line(sb, "listener " + ListenerName + " " + ListenerId + " owner " + Owner + " at " + V(ListenerAt));
        Line(sb, "speaker Named " + NamedId + " at " + V(NamedAt));
        Line(sb, "speaker Inside " + InsideId + " at " + V(InsideAt));
        Line(sb, "speaker Edge " + EdgeId + " at " + V(EdgeAt));
        Line(sb, "speaker Other " + OtherId + " at " + V(OtherAt));
        Line(sb, "ratee Ratee " + RateeId + " at " + V(RateeAt));
        Line(sb, "burst Burst " + BurstId + " at " + V(BurstAt));
        foreach (var (speaker, channel, message) in chats)
            Line(sb, "chat " + speaker + " " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        foreach (string line in listenLines) Line(sb, line);
        Line(sb, "rate " + BurstMessages + " " + delivered + " " + dropped);

        // The order probe, on a harness of its own: the listener holds the
        // pin's own timing case as a message regex on 41 and a name regex on
        // 42, the far speaker is beyond the say range and the near speaker
        // inside it, and both are named with the input and say it. The
        // delivery is synchronous on the speaking thread, so each listener's
        // state is final when its speaker waits: if the engine reached the
        // name or message check before the distance check, the far speaker's
        // lines would time a regex out.
        var probeLines = new List<string>();
        using (var probe = new SchedulerHarness(ProbeListenCaps, withYEngine: yengine))
        {
            RequireEngines(probe, yengine);
            var probeListen = probe.Engine.ListenManager;
            var probePart = AddPrim(probe, "Regexe", ProbeListenerId, ListenerAt);
            UUID probeItem = probe.RezScriptInto(probePart, ProbeScript());
            var probeTap = new EventTap(probe, probeItem);
            if (!probeTap.PumpUntil(() => probeTap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && probe.RunStateOf(probeItem) == "Waiting", Cap))
                throw new InvalidOperationException("the probe script did not finish state_entry: " + probe.Diagnose(probeItem));
            if (probeListen.ListenCount != 2)
                throw new InvalidOperationException("the probe holds " + probeListen.ListenCount + " listens, not 2");
            // The handles the probe script reports, kept as they come.
            string report = null;
            foreach (var said in probe.SaidOn)
                if (said.Channel == 0 && said.Message != null && said.Message.StartsWith("probe m="))
                {
                    report = said.Message;
                    break;
                }
            int probeMessageHandle;
            int probeNameHandle;
            string[] handles = report?.Split(' ') ?? Array.Empty<string>();
            if (handles.Length != 3 || !handles[1].StartsWith("m=") || !handles[2].StartsWith("n=")
                || !int.TryParse(handles[1].Substring(2), out probeMessageHandle)
                || !int.TryParse(handles[2].Substring(2), out probeNameHandle)
                || probeMessageHandle <= 0 || probeNameHandle <= 0)
                throw new InvalidOperationException("the probe script reported '" + (report ?? "nothing") + "'");

            probeLines.Add("probe listener Regexe " + ProbeListenerId + " at " + V(ListenerAt));
            probeLines.Add("probe speaker far " + ProbeFarId + " at " + V(ProbeFarAt));
            probeLines.Add("probe speaker near " + ProbeNearId + " at " + V(ProbeNearAt));
            probeLines.Add("probe evil " + Hex(Encoding.UTF8.GetBytes(ProbeEvil)));
            probeLines.Add("probe input " + Hex(Encoding.UTF8.GetBytes(ProbeInput)));
            probeLines.Add("probe handles " + probeMessageHandle + " " + probeNameHandle);

            // The far speaker, beyond the say range: if the distance check runs
            // first, neither regex runs, both listeners stay active and nothing
            // is shouted.
            int farMark = probe.SaidOn.Count;
            var farPart = AddPrim(probe, ProbeInput, ProbeFarId, ProbeFarAt);
            UUID farItem = probe.RezScriptInto(farPart, ProbeSpeakerScript());
            if (!probeTap.PumpUntil(() => probe.RunStateOf(farItem) == "Waiting", Cap))
                throw new InvalidOperationException("the far speaker did not finish: " + probe.Diagnose(farItem));
            // A fixed window: a refused far line stays refused and unshouted.
            probeTap.PumpFor(TimeSpan.FromMilliseconds(250));
            // The far speaker's says, observed from the scene.
            foreach (var said in probe.SaidOn.Skip(farMark).Where(s => s.Channel != DebugChannel))
                probeLines.Add("probe chat far " + said.Channel + " " + Hex(Encoding.UTF8.GetBytes(said.Message ?? string.Empty)));
            int farNotices = probe.SaidOn.Skip(farMark).Count(s => s.Channel == DebugChannel);
            probeLines.Add("probe far " + probeMessageHandle + " " + ProbeState(probeListen.IsActive(probeItem, probeMessageHandle))
                + " " + probeNameHandle + " " + ProbeState(probeListen.IsActive(probeItem, probeNameHandle))
                + " notices " + farNotices);

            // The near speaker, inside the say range: both regexes run and time
            // out, each switch off its listener and shout the pin's notice.
            int nearMark = probe.SaidOn.Count;
            var nearPart = AddPrim(probe, ProbeInput, ProbeNearId, ProbeNearAt);
            UUID nearItem = probe.RezScriptInto(nearPart, ProbeSpeakerScript());
            if (!probeTap.PumpUntil(() => probe.RunStateOf(nearItem) == "Waiting", Cap))
                throw new InvalidOperationException("the near speaker did not finish: " + probe.Diagnose(nearItem));
            probeTap.PumpFor(TimeSpan.FromMilliseconds(250));
            // The near speaker's says, observed from the scene.
            foreach (var said in probe.SaidOn.Skip(nearMark).Where(s => s.Channel != DebugChannel))
                probeLines.Add("probe chat near " + said.Channel + " " + Hex(Encoding.UTF8.GetBytes(said.Message ?? string.Empty)));
            var notices = probe.SaidOn.Skip(nearMark).Where(s => s.Channel == DebugChannel).Select(s => s.Message).ToArray();
            probeLines.Add("probe near " + probeMessageHandle + " " + ProbeState(probeListen.IsActive(probeItem, probeMessageHandle))
                + " " + probeNameHandle + " " + ProbeState(probeListen.IsActive(probeItem, probeNameHandle))
                + " notices " + notices.Length);
            foreach (string notice in notices)
                probeLines.Add("probe notice " + Hex(Encoding.UTF8.GetBytes(notice ?? string.Empty)));
        }
        foreach (string line in probeLines) Line(sb, line);

        // The name, key and message order probe, on a harness of its own: three
        // listeners, each pairing a check that refuses with a later regex that
        // times out, and one speaker per listener inside the say range. The
        // pin's order - name, then key, then message - is the only order that
        // leaves the first listener switched off and the other two active: a
        // key ahead of the name leaves all three active, and a message ahead of
        // either check switches a second or a third one off as well.
        var orderLines = new List<string>();
        using (var ordered = new SchedulerHarness(ProbeListenCaps, withYEngine: yengine))
        {
            RequireEngines(ordered, yengine);
            var orderListen = ordered.Engine.ListenManager;
            var orderPart = AddPrim(ordered, "Orderly", OrderListenerId, OrderListenerAt);
            UUID orderItem = ordered.RezScriptInto(orderPart, OrderScript());
            var orderTap = new EventTap(ordered, orderItem);
            if (!orderTap.PumpUntil(() => orderTap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && ordered.RunStateOf(orderItem) == "Waiting", Cap))
                throw new InvalidOperationException("the order probe did not finish state_entry: " + ordered.Diagnose(orderItem));
            if (orderListen.ListenCount != 3)
                throw new InvalidOperationException("the order probe holds " + orderListen.ListenCount + " listens, not 3");
            // The three registrations' own returns, kept as they come. One
            // script numbers its own listens from 1, so the three handles are
            // distinct; two of them equal would mean two of the three probes
            // described the same listener and the recording would prove less.
            string report = null;
            foreach (var said in ordered.SaidOn)
                if (said.Channel == 0 && said.Message != null && said.Message.StartsWith("order a="))
                {
                    report = said.Message;
                    break;
                }
            int nameKeyHandle;
            int keyMessageHandle;
            int nameMessageHandle;
            // The report reads "order a=<handle> b=<handle> c=<handle>", so the
            // prefix takes the first word.
            string[] handles = report?.Split(' ') ?? Array.Empty<string>();
            if (handles.Length != 4 || !handles[1].StartsWith("a=") || !handles[2].StartsWith("b=")
                || !handles[3].StartsWith("c=")
                || !int.TryParse(handles[1].Substring(2), out nameKeyHandle)
                || !int.TryParse(handles[2].Substring(2), out keyMessageHandle)
                || !int.TryParse(handles[3].Substring(2), out nameMessageHandle)
                || nameKeyHandle <= 0 || keyMessageHandle <= 0 || nameMessageHandle <= 0
                || nameKeyHandle == keyMessageHandle || keyMessageHandle == nameMessageHandle
                || nameKeyHandle == nameMessageHandle)
                throw new InvalidOperationException("the order probe reported '" + (report ?? "nothing") + "'");

            orderLines.Add("order listener Orderly " + OrderListenerId + " at " + V(OrderListenerAt));
            orderLines.Add("order exact " + Hex(Encoding.UTF8.GetBytes(OrderExactName)));
            orderLines.Add("order evil " + Hex(Encoding.UTF8.GetBytes(ProbeEvil)));
            orderLines.Add("order input " + Hex(Encoding.UTF8.GetBytes(ProbeInput)));

            // One speaker per probe, each its own stage so the notices it
            // counted are its own: the delivery is synchronous on the speaking
            // thread, so the listener's state is final when its speaker waits.
            // The state of each probe's listener is read after its own stage,
            // while only that stage could have changed it. Every speaker is
            // named with the input and says it, so the name check of the first
            // probe and the message check of the other two run on the pin's own
            // timing input, and the third probe's exact name matches none.
            var allNotices = new List<string>();
            (string Role, UUID Id, Vector3 At, int Channel, int Handle)[] stages =
            {
                ("name-key", OrderNameKeySpeakerId, OrderNameKeyAt, OrderNameKeyChannel, nameKeyHandle),
                ("key-msg", OrderKeyMessageSpeakerId, OrderKeyMessageAt, OrderKeyMessageChannel, keyMessageHandle),
                ("name-msg", OrderNameMessageSpeakerId, OrderNameMessageAt, OrderNameMessageChannel, nameMessageHandle),
            };
            foreach (var (role, id, at, _, _) in stages)
                orderLines.Add("order speaker " + role + " " + id + " at " + V(at)
                    + " name " + Hex(Encoding.UTF8.GetBytes(ProbeInput)));
            foreach (var (role, id, at, channel, handle) in stages)
            {
                // The registration the engine holds, read back out of the
                // manager rather than written from this tool's constants: the
                // channel, the name and message filters, the key filter and the
                // osListenRegex bitfield the entry carries, beside the handle
                // the call returned. A probe that held its pattern on the other
                // filter, or that held no key filter at all, records a
                // different line here.
                var (heldChannel, name, key, msg, bits) = HeldListen(orderListen, orderItem, handle);
                if (heldChannel != channel)
                    throw new InvalidOperationException("the " + role + " probe's listen is on channel "
                        + heldChannel + ", not " + channel);
                orderLines.Add("order listen " + role + " " + heldChannel + " name " + Hex(Encoding.UTF8.GetBytes(name))
                    + " key " + key + " msg " + Hex(Encoding.UTF8.GetBytes(msg)) + " bits " + bits
                    + " handle " + handle);
                var (stageChats, stageNotices) = OrderStage(ordered, orderTap, role, ProbeInput, id, at, channel);
                orderLines.AddRange(stageChats);
                orderLines.Add("order " + role + " " + handle + " "
                    + ProbeState(orderListen.IsActive(orderItem, handle)) + " notices " + stageNotices.Length);
                allNotices.AddRange(stageNotices);
            }
            foreach (string notice in allNotices)
                orderLines.Add("order notice " + Hex(Encoding.UTF8.GetBytes(notice ?? string.Empty)));
            foreach (string line in orderLines) Line(sb, line);
        }

        // The YEngine listener run: an actual YEngine listener registered through
        // the core WorldComm module hears the just-inside say and misses the say
        // at exactly the range. This is the delivery predicate
        // WorldCommModule.TryEnqueueMessage applies (WorldCommModule.cs 687-743):
        // the listen is active, not the speaker's own prim, the key, name and
        // message filters match, the host part is in the scene, and the say is
        // heard only when maxDistanceSQ is strictly greater than the squared
        // distance (737) - so a speaker exactly at the range is not heard, as
        // the Phlox run's Edge case shows for the other engine.
        foreach (string line in RunYEngineListens())
            Line(sb, line);

        // The region cap, on a harness of its own: sixteen scripts of 64
        // llListen calls plus one over the cap, the region already holding
        // nothing.
        using (var filled = new SchedulerHarness(ShippedListenCaps, withYEngine: yengine))
        {
            RequireEngines(filled, yengine);
            var fillListen = filled.Engine.ListenManager;
            RequireShippedCaps(fillListen);
            for (int k = 1; k <= FillScripts; k++)
            {
                int mark = filled.SaidOn.Count;
                UUID fillItem = filled.RezScript(FillScript);
                if (!filled.PumpUntil(() => filled.RunStateOf(fillItem) == "Waiting" && filled.SaidOn.Count > mark, Cap))
                    throw new InvalidOperationException($"fill script {k} did not finish: " + filled.Diagnose(fillItem));
                var (channel, message) = filled.SaidOn[mark];
                string[] parts = message.Split(' ');
                // The 65th call's own return is recorded as it comes: a broken
                // engine that refuses earlier and takes the 65th still reports
                // 64 in total, and the file must carry the difference.
                if (channel != 0 || parts.Length != 3
                    || !int.TryParse(parts[0], out int accepted) || !int.TryParse(parts[1], out int refused)
                    || !int.TryParse(parts[2], out int over)
                    || accepted + refused != 64)
                    throw new InvalidOperationException($"fill script {k} reported '{message}'");
                Line(sb, $"fill {k} {accepted} {refused} {over}");
            }
            if (fillListen.ListenCount != 1000)
                throw new InvalidOperationException("the region holds " + fillListen.ListenCount + " listens, not 1000");
            Line(sb, "listens " + fillListen.ListenCount);
        }
        Line(sb, "queue " + queue);
        return sb.ToString();
    }

    /// <summary>
    /// The YEngine listener run (the review's FIX 5): an actual YEngine listener,
    /// registered through the core WorldComm module the harness puts on the scene,
    /// hears a say just inside the 20 m say range and misses the say at exactly
    /// it. The speakers are YEngine scripts: a YEngine llSay delivers to WorldComm
    /// directly (LSL_Api.cs 1307-1328), the path an object say takes to a YEngine
    /// listener, and the scene carries the say as the listener's relay shows. The
    /// listener's listen handler relays the four arguments it was given on channel
    /// 0, pipe-separated, and the run records them in the file's own form.
    /// </summary>
    private static List<string> RunYEngineListens()
    {
        var lines = new List<string>();
        // YEngine holds the process-wide gate, so this harness is made after the
        // chain harness is disposed and before the fill harness.
        using var h = new SchedulerHarness(ShippedListenCaps, withYEngine: true);
        RequireEngines(h, true);

        // The listener prim and its YEngine script.
        var listenerPart = AddPrim(h, YListenerName, YListenerId, ListenerAt);
        UUID listenerItem = RezOnYEngine(h, listenerPart, YListenerScript(), "ylistens");
        WaitUntil(h, () => h.WorldComm.ListenerCount == 1,
            "the YEngine listener did not register its listen", listenerItem);

        lines.Add("yscript " + Hex(System.Security.Cryptography.SHA256.HashData(Encoding.UTF8.GetBytes(YListenerScript()))));
        lines.Add("ylistener " + YListenerName + " " + YListenerId + " owner " + Owner + " at " + V(ListenerAt));
        lines.Add("yspeaker YInside " + YInsideId + " at " + V(InsideAt));
        lines.Add("yspeaker YEdge " + YEdgeId + " at " + V(EdgeAt));

        // The speaker just inside the range: 19 m, as the Phlox run's Inside.
        // Its say crosses to WorldComm, the listener hears it and relays the
        // four arguments on channel 0.
        int mark = h.SaidOn.Count;
        var insidePart = AddPrim(h, "YInside", YInsideId, InsideAt);
        UUID insideItem = RezOnYEngine(h, insidePart, YInsideScript, "yinside");
        WaitUntil(h, () => Relays(h).Count >= 1, "the YEngine listener did not hear the just-inside say", insideItem);
        // The scene carried the say: record it.
        foreach (var (channel, message) in h.SaidOn.Skip(mark).Where(s => s.Channel == YListenChannel))
            lines.Add("ychat YInside " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));

        // The speaker exactly at the range: 20 m, as the Phlox run's Edge. Wait
        // for the scene to carry the say, then a fixed window: the listener must
        // stay refusing it.
        mark = h.SaidOn.Count;
        int relaysBefore = Relays(h).Count;
        var edgePart = AddPrim(h, "YEdge", YEdgeId, EdgeAt);
        UUID edgeItem = RezOnYEngine(h, edgePart, YEdgeScript, "yedge");
        WaitUntil(h, () => h.SaidOn.Skip(mark).Any(s => s.Channel == YListenChannel), "the YEdge say did not cross the scene", edgeItem);
        Thread.Sleep(500);
        if (Relays(h).Count != relaysBefore)
            throw new InvalidOperationException("the YEngine listener heard the say at exactly the range");
        foreach (var (channel, message) in h.SaidOn.Skip(mark).Where(s => s.Channel == YListenChannel))
            lines.Add("ychat YEdge " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));

        // What the listener heard, in the file's listen-line form.
        foreach (string relay in Relays(h))
        {
            // "y <channel>|<name>|<key>|<message>"
            string[] parts = relay.Split('|');
            if (parts.Length != 4 || !parts[0].StartsWith("y "))
                throw new InvalidOperationException("the YEngine relay is not the four arguments: " + relay);
            int channel = int.Parse(parts[0].Substring(2), CultureInfo.InvariantCulture);
            lines.Add("yheard " + channel + " " + parts[1] + " " + parts[2] + " " + Hex(Encoding.UTF8.GetBytes(parts[3])));
        }
        return lines;
    }

    /// <summary>The channel-0 relays the YEngine listener said, in order.</summary>
    private static List<string> Relays(SchedulerHarness h)
        => h.SaidOn.Where(s => s.Channel == 0 && s.Message.StartsWith("y ")).Select(s => s.Message).ToList();

    private const int FillScripts = 16;

    /// <summary>The config the shipped ini gives the caps: the rate key stays out, as commented there.</summary>
    private static void ShippedListenCaps(IConfigSource config)
    {
        var ll = config.AddConfig("LL-Functions");
        ll.Set("max_listens_per_region", "1000");
        ll.Set("max_listens_per_script", "64");
    }

    /// <summary>The shipped caps, plus the OSSL level the probe's osListenRegex
    /// needs: it is a Low-threat function and the shipped gate (VeryLow) refuses
    /// it, which the pin's own ListenRegexTimeoutTests raises the level for.</summary>
    private static void ProbeListenCaps(IConfigSource config)
    {
        ShippedListenCaps(config);
        config.AddConfig("OSSL").Set("OSFunctionThreatLevel", "Severe");
    }

    private static void RequireShippedCaps(PhloxListenManager listen)
    {
        if (listen.MaxListensPerScript != 64 || listen.MaxListensPerRegion != 1000
            || listen.MaxListenEventsPerSecond != PhloxListenManager.DefaultMaxListenEventsPerSecond)
            throw new InvalidOperationException("the engine's listen caps are not the shipped 64, 1000 and 20");
    }

    /// <summary>What the manager says a probe listen is: active, switched off, or gone.</summary>
    private static string ProbeState(bool? active)
        => active == null ? "gone" : active.Value ? "active" : "disabled";

    /// <summary>
    /// The listen the manager holds for a handle, read back out of it under its
    /// own lock: the channel, the name and message filters, the key filter and
    /// the osListenRegex bitfield the entry carries (<c>ListenEntry</c>, which
    /// the engine opens to this assembly name). The recording carries what the
    /// engine registered, not what this tool asked for.
    /// </summary>
    private static (int Channel, string Name, UUID Key, string Msg, int Bits) HeldListen(
        PhloxListenManager listen, UUID item, int handle)
    {
        var gate = typeof(PhloxListenManager)
            .GetField("m_Lock", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(listen)!;
        lock (gate)
        {
            var byItem = (Dictionary<UUID, Dictionary<int, ListenEntry>>)typeof(PhloxListenManager)
                .GetField("m_ByItem", BindingFlags.NonPublic | BindingFlags.Instance)!
                .GetValue(listen)!;
            if (!byItem.TryGetValue(item, out var held) || !held.TryGetValue(handle, out var entry))
                throw new InvalidOperationException("the engine holds no listen " + handle + " of that script");
            return (entry.Channel, entry.FilterName, entry.FilterKey, entry.FilterMsg, entry.RegexBitfield);
        }
    }

    /// <summary>
    /// One order-probe stage: rez a speaker prim, let its line cross the scene,
    /// and report what the scene carried and what the probe listener shouted.
    /// The delivery is synchronous on the speaking thread, so once the speaker
    /// is waiting every check its line met has already run. The fixed window
    /// after it: a line the checks refuse stays refused and unshouted.
    /// </summary>
    private static (List<string> Chats, string[] Notices) OrderStage(SchedulerHarness h, EventTap tap,
                                                                     string role, string primName, UUID id, Vector3 at, int channel)
    {
        int mark = h.SaidOn.Count;
        var part = AddPrim(h, primName, id, at);
        UUID item = h.RezScriptInto(part, OrderSpeakerScript(channel));
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(role + " speaker did not finish state_entry: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(250));
        var said = h.SaidOn.Skip(mark).ToArray();
        var chats = new List<string>();
        foreach (var (saidChannel, message) in said.Where(s => s.Channel != DebugChannel))
            chats.Add("order chat " + role + " " + saidChannel + " " + Hex(Encoding.UTF8.GetBytes(message ?? string.Empty)));
        return (chats, said.Where(s => s.Channel == DebugChannel).Select(s => s.Message).ToArray());
    }

    private static int Distance(PhloxEngine engine, string field)
        => (int)engine.GetType().GetField(field, BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(engine)!;

    private static SceneObjectPart AddPrim(SchedulerHarness h, string name, UUID id, Vector3 at)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = id,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        if (Vector3.Distance(part.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException(name + " is at " + part.AbsolutePosition + ", not " + at);
        return part;
    }

    /// <summary>
    /// Rez one speaker prim and wait for its says to cross the scene. The says
    /// deliver synchronously (llSay -> Scene.SimChat -> OnChatFromWorld ->
    /// DeliverChat posts on the calling thread), so once the speaker is waiting
    /// every listen its lines earned is already posted; the count after the
    /// fixed window is the one the file carries. The speaker's chat lines are
    /// attributed to it and appended to <paramref name="chats"/>.
    /// </summary>
    private static void Speak(SchedulerHarness h, EventTap tap, List<(string Speaker, int Channel, string Message)> chats,
                              string name, UUID id, Vector3 at, string script, int expectedHeard)
    {
        int mark = h.SaidOn.Count;
        var part = AddPrim(h, name, id, at);
        UUID item = h.RezScriptInto(part, script);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(name + " did not finish state_entry: " + h.Diagnose(item));
        // The last say can post its listen in the same pass that finished the
        // speaker, and the tap wraps a post on the pass after it, so wait for
        // the count the speaker earned before the silence window below.
        if (expectedHeard > SeenListens(tap)
            && !tap.PumpUntil(() => SeenListens(tap) >= expectedHeard, Cap))
            throw new InvalidOperationException(name + " brought the listener to only " + SeenListens(tap) + " listens, not " + expectedHeard);
        // A fixed window: a speaker the filters refuse must stay refused.
        tap.PumpFor(TimeSpan.FromMilliseconds(250));
        if (SeenListens(tap) != expectedHeard)
            throw new InvalidOperationException(name + " left the listener with " + SeenListens(tap) + " listens, not " + expectedHeard);
        foreach (var (channel, message) in h.SaidOn.Skip(mark).ToArray())
            chats.Add((name, channel, message));
    }

    private static int SeenListens(EventTap tap)
        => tap.Seen().Count(e => e.EventType == SupportedEventList.Events.LISTEN);

    // ── YEngine listener helpers ────────────────────────────────────────────

    /// <summary>
    /// Rez one script on YEngine, as the pin's cross-engine tests do: the item
    /// is real, the instance is created with YEngine as its engine, and the
    /// region resumes the object's scripts. YEngine compiles and runs on its own
    /// threads, so the run waits for the effect and checks the engine's compile
    /// errors when a wait times out.
    /// </summary>
    private static UUID RezOnYEngine(SchedulerHarness h, SceneObjectPart part, string source, string name)
    {
        var item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, UUID.Random(), UUID.Random(), name, source);
        if (!part.Inventory.CreateScriptInstance(item.ItemID, 0, false, h.YEngine.ScriptEngineName, 1))
            throw new InvalidOperationException("the YEngine script instance was not created");
        part.ParentGroup.ResumeScripts();
        return item.ItemID;
    }

    /// <summary>YEngine's compile errors for the item, if any landed yet.</summary>
    private static string YEngineErrors(SchedulerHarness h, UUID item)
    {
        var errors = h.YEngine.GetScriptErrors(item);
        return errors.Count == 0 ? string.Empty : string.Join(" | ", errors.Cast<object>());
    }

    /// <summary>
    /// Poll until the condition holds or the cap passes. YEngine's worker
    /// threads run the scripts, so a YEngine run waits on the wall clock the
    /// way the pin's cross-engine tests do; the file carries the outcomes, not
    /// the timing.
    /// </summary>
    private static void WaitUntil(SchedulerHarness h, Func<bool> condition, string what, UUID? compileItem = null)
    {
        var until = DateTime.UtcNow + Cap;
        while (!condition())
        {
            if (DateTime.UtcNow >= until)
            {
                string errors = compileItem is { } item ? YEngineErrors(h, item) : string.Empty;
                throw new InvalidOperationException(what + (errors.Length > 0 ? "; YEngine: " + errors : string.Empty));
            }
            Thread.Sleep(5);
        }
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    private static void RequireEngines(SchedulerHarness h, bool yengine)
    {
        if (yengine != (h.YEngine != null))
            throw new InvalidOperationException("YEngine is " + (h.YEngine != null ? "up" : "not up") + " on the scene");
        if (yengine) Console.WriteLine("script oracle: YEngine is on the scene, registered before Phlox");
    }

    private static void Line(StringBuilder sb, string line) => sb.Append(line).Append('\n');

    private static string V(Vector3 v) => F(v.X) + " " + F(v.Y) + " " + F(v.Z);

    /// <summary>A vector as one comma-separated token, so a detect line's fields stay unambiguous.</summary>
    private static string V3(Vector3 v) => F(v.X) + "," + F(v.Y) + "," + F(v.Z);

    private static string F(float f) => f.ToString("R", CultureInfo.InvariantCulture);

    private static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    private sealed class Ref<T> { public T Value; }
}

/// <summary>
/// Pumps the harness's two schedulers by hand and sees every event posted to one script. After the loader's DoWork
/// (which posts a fresh script's state_entry, PhloxExecutionScheduler.FinishedLoading) and before the execution
/// scheduler's, the pending posts are read and each one's Completed is wrapped. The scheduler calls Completed once,
/// when the handler finished (the event is then the script's RunningEvent, TransitionToWait) or when the event was
/// dropped. After every pass the running event is checked against what was seen, so an event that bypassed the tap
/// stops the run.
/// </summary>
internal sealed class EventTap
{
    private readonly SchedulerHarness m_h;
    private readonly UUID m_item;
    private readonly object m_loader;
    private readonly object m_exe;
    private readonly MethodInfo m_loaderWork;
    private readonly MethodInfo m_exeWork;
    private readonly FieldInfo m_pending;
    private readonly HashSet<PostedEvent> m_seen = new(ReferenceEqualityComparer.Instance);
    private readonly List<PostedEvent> m_order = new();
    private readonly List<(SupportedEventList.Events Type, bool Ran)> m_done = new();

    public EventTap(SchedulerHarness h, UUID item)
    {
        m_h = h;
        m_item = item;
        m_loader = Field(h.Engine, "m_ScriptLoader");
        m_exe = Field(h.Engine, "m_ExeScheduler");
        m_loaderWork = m_loader.GetType().GetMethod("DoWork")!;
        m_exeWork = m_exe.GetType().GetMethod("DoWork")!;
        m_pending = m_exe.GetType().GetField("m_PendingEvents", BindingFlags.NonPublic | BindingFlags.Instance)!;
    }

    /// <summary>Completed events in order: the type, and "ran" or "dropped".</summary>
    public IEnumerable<string> Log
    {
        get { lock (m_done) return m_done.Select(d => d.Type + (d.Ran ? " ran" : " dropped")).ToArray(); }
    }

    public bool Finished(SupportedEventList.Events type)
    {
        lock (m_done) return m_done.Any(d => d.Type == type);
    }

    /// <summary>The events the tap saw, in the order they arrived.</summary>
    public IReadOnlyList<PostedEvent> Seen()
    {
        lock (m_order) return m_order.ToArray();
    }

    /// <summary>
    /// Waits until an event of <paramref name="type"/> for the tapped script has landed on the
    /// scheduler's pending queue, or the tap has already seen it, without running any DoWork.
    /// A post that arrives while the pump is idle must be waited for before the next pass: the
    /// tap wraps every pending event just before the scheduler's DoWork, and an event the
    /// scheduler ran without the tap would never be logged as finished.
    /// </summary>
    public bool PumpUntilPosted(SupportedEventList.Events type, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (!Posted(type))
        {
            if (DateTime.UtcNow >= until) return false;
            Thread.Sleep(1);
        }
        return true;
    }

    private bool Posted(SupportedEventList.Events type)
    {
        lock (m_order)
        {
            foreach (PostedEvent evt in m_order)
                if (evt.EventType == type) return true;
        }
        object queue = m_pending.GetValue(m_exe)!;
        lock (queue)
        {
            foreach (object pe in (IEnumerable)queue)
            {
                var item = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                if (item != m_item) continue;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe)!;
                if (evt.EventType == type) return true;
            }
        }
        return false;
    }

    public bool PumpUntil(Func<bool> done, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!PumpOnce()) Thread.Sleep(1);
        }
        return true;
    }

    public void PumpFor(TimeSpan how)
    {
        var until = DateTime.UtcNow + how;
        while (DateTime.UtcNow < until)
            if (!PumpOnce()) Thread.Sleep(1);
    }

    /// <summary>One DoWork of the execution scheduler alone.</summary>
    public void ExePass()
    {
        m_exeWork.Invoke(m_exe, null);
        CheckRunning();
    }

    private bool PumpOnce()
    {
        object l = m_loaderWork.Invoke(m_loader, null);
        Tap();
        object e = m_exeWork.Invoke(m_exe, null);
        CheckRunning();
        return Pending(l) || Pending(e);
    }

    private void Tap()
    {
        object queue = m_pending.GetValue(m_exe)!;
        lock (queue)
        {
            foreach (object pe in (IEnumerable)queue)
            {
                var item = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe)!;
                if (item != m_item || !m_seen.Add(evt)) continue;
                lock (m_order) m_order.Add(evt);
                Action earlier = evt.Completed;
                evt.Completed = () =>
                {
                    bool ran = ReferenceEquals(RunningEvent(), evt);
                    lock (m_done) m_done.Add((evt.EventType, ran));
                    earlier?.Invoke();
                };
            }
        }
    }

    private void CheckRunning()
    {
        PostedEvent running = RunningEvent();
        if (running != null && !m_seen.Contains(running))
            throw new InvalidOperationException("an event ran that the tap did not see: " + running.EventType);
    }

    private object State()
    {
        object interp = m_h.InterpreterFor(m_item);
        return interp?.GetType().GetProperty("ScriptState")?.GetValue(interp);
    }

    private PostedEvent RunningEvent()
    {
        object state = State();
        return state == null ? null : (PostedEvent)state.GetType().GetField("RunningEvent")!.GetValue(state);
    }

    /// <summary>The script's own queue (RuntimeState.EventQueue), front first.</summary>
    public List<PostedEvent> Queue()
    {
        object state = State() ?? throw new InvalidOperationException("no interpreter");
        object lockObj = state.GetType().GetField("EventQueueLock")!.GetValue(state)!;
        var queue = (IEnumerable)state.GetType().GetField("EventQueue")!.GetValue(state)!;
        lock (lockObj) return queue.Cast<PostedEvent>().ToList();
    }

    private static object Field(object o, string name)
        => o.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(o)!;

    private static bool Pending(object status)
        => (bool)(status.GetType().GetField("WorkIsPending")?.GetValue(status)
                  ?? status.GetType().GetProperty("WorkIsPending")?.GetValue(status)
                  ?? false);
}
