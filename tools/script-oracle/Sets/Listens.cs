// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// listens.txt: P4.19c's listen recording. The filter chain Phlox applies, in
// its own order (PhloxListenManager.DeliverChat 485-583: an active listen, the
// channel, the speaker's prim, the distance when the chat is ranged, then the
// name, key and message filters, then the rate cap, and only then the post,
// PostListenEvent 751-778), from both sides. The order is what the file is for,
// since every check but the two regexes is a pure predicate and the deliveries
// alone are the same under any permutation: RegexMatches leaves a side effect
// when its pattern times out (619-642), so one probe orders the distance check
// against the two regex checks through it and three order the name, key and
// message checks against each other. Beside them the file carries a prim not
// hearing its own say, the speaker exactly at the 20 m say range not heard, the
// shipped 64, 1000 and 20 caps, a refused 65th listen kept as its own return,
// and the region filled at 1000.
//
// How the lines read. `pin`, `engine` and `script` name the revision, the
// engine and the SHA-256 of listens.lsl, so the script's hash ties the file to
// the filters it registered. `caps` are the three caps the engine reports and
// `ranges` the three chat ranges read back out of it, so the file carries the
// numbers the run used rather than the ones the ini names. `rate-window` is
// the second the run pinned that window to, so the replay reads the value
// from the file. `listener`,
// `speaker`, `ratee` and `burst` give each prim's name, id and position.
// `chat` is every line the scene carried, with its speaker, channel and message
// bytes in hex; `listen` is every listen the engine posted to the listener, in
// delivery order - channel, speaker name, speaker key and message bytes in hex,
// the four arguments the VM hands the handler. A `chat` no `listen` answers is a
// refusal, and the four matches and the 19 m speaker are heard. `rate` is the
// burst's sent, delivered and refused counts, the delivery read back from the
// engine and checked against the cap. The `probe` lines are the distance probe:
// its listener and its two speakers, the pin's pattern and input, the two
// handles the registrations returned, and each stage - far and near - with both
// handles' states (active, disabled or gone), the notice count, and then the
// notices themselves. The `order` lines are the three name, key and message
// probes: the listener, the exact name, the pattern and the input; each speaker
// with its id, position and name; each registration as the engine holds it -
// the channel, the name and message filters in hex, the key filter, the
// osListenRegex bitfield and the handle - read back out of PhloxListenManager
// under its own lock rather than written from this tool's constants; the line
// the scene carried; the listener that probe left, with the notices its own
// stage shouted; and the notices. `fill` is each of the sixteen cap scripts'
// own report - the listens its 64 calls took, the refusals among them, and the
// return the call over the cap gave on its own - and `listens` is what the
// region stands at. `queue` is what was left on the listener's queue.
//
// The YEngine observation is another harness, made after the Phlox harnesses
// are disposed and before the fill harness because YEngine holds the
// process-wide gate: an actual YEngine listener registered through the core
// WorldComm module the harness puts on the scene - one YEngine script holding
// a listen on channel 41 and relaying the four arguments it hears on channel
// 0 pipe-separated - and two YEngine speakers, one just inside the 20 m say
// range (19 m) and one exactly at it (20 m). The listener hears the
// just-inside say and misses the say at exactly the range, showing that
// WorldCommModule.TryEnqueueMessage applies the strict distance test at :737
// (heard only when maxDistanceSQ is strictly greater than the squared
// distance) and that both engines agree a speaker exactly at the range is not
// heard. The `yscript` line is the SHA-256 of ylistens.lsl, `ylistener` and
// `yspeaker` give each prim's name, id and position, each `ychat` line is a
// say the scene carried and `yheard` is what the listener actually heard, in
// the file's listen-line form. The three ids are the distance probe's: that
// probe's harness is disposed before this run is made, so the two never hold
// the same scene.
//
// listens.lsl is the listener script: four listens, one filter each over the
// plain channel, and the script's own say on its own channel. The Rust compare
// in crates/ferroan-scripting/src/listens.rs matches the file. ylistens.lsl
// is the YEngine listener script: one open listen on channel 41, whose
// handler relays the four arguments it hears on channel 0 pipe-separated.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ListenSet : RecordingSet
    {
        public override string Name => "listens";

        public override string Record(string revision, bool yengine) => RunListens(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("listens.lsl", ListenerScript()), ("ylistens.lsl", YListenerScript()) };
    }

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
    // The channel the probes' timeout notices shout on, and the one the far
    // and near stages filter out, is Program.cs's DebugChannel (SlConst.cs
    // 77) - the same 0x7FFFFFFF - so every file of this partial class shares
    // the one definition.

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
}
