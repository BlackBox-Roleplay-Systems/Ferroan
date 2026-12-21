// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// sleeps.txt: P4.19o's nine function-sleep runs and Q372's llHTTPRequest
// refusal pauses, on the same frozen engine clock the reset and touch runs move
// by hand, with the engine's shipped anti-abuse defaults left on — every
// throttle on and NotecardPause at sl — so every sleep is the throttle's own:
// the 15 ms after a throttled say and none with the chat throttle off, the
// 200 ms of llSetPos, llSetRot and llSetLocalRot, email's 20 s, an IM's 2 s,
// the 50 ms link back-pressure beside an empty receiver's control, the notecard
// count and line pauses, the reset storm's 5 s, and the llHTTPRequest sleeps —
// 80 ms on the core throttle's refusal and none with the in-flight throttle
// off, the queue-pressure sleep at 48, 1 and none ms, and the refusal pauses:
// a second on the outbound-filter and media-type refusals with the chat
// throttle either way, 15 ms on the three parameter refusals with it on and
// none with it off, and none on the three custom-header refusals the pin
// answers without a ChatSleep — the Content-Type runtime error, the proxy-
// prefix name and the 253-unit cut — with the throttle either way.
// sleeps.lsl holds the twenty-two scripts behind the same "// == <name> =="
// marker lines. Every observation is a sleep the engine read back: the wake
// the call left on the frozen clock and the run state it left.
// The Rust compare in
// crates/ferroan-scripting/src/sleeps.rs checks this file's recording side.

using OpenSim.Region.CoreModules.Scripting.HttpRequest;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SleepsSet : RecordingSet
    {
        public override string Name => "sleeps";

        public override string Record(string revision, bool yengine) => RunSleeps(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("sleeps.lsl", SleepLsl()) };
    }

    // ── Function sleeps (P4.19o) ──────────────────────────────────────────────

    // The URL the HTTP sections request: a reserved TLD no resolver answers, so
    // the pin's outbound filter lets the call through on the DNS error (it cannot
    // stop the script for a name it cannot resolve), the request starts on the
    // job engine and fails there, and nothing leaves the machine. A loopback URL
    // would not do: the filter's default blacklist refuses it, and that refusal
    // sleeps a second of its own over the sleep the section means to read.
    private const string SleepHttpUrl = "http://oracle.invalid/sleeps";

    // The URL the refusal-pause section's filter case requests: a private IPv4
    // the filter's default blacklist refuses with no DNS lookup — the same URL
    // the http-requests recording's r5 case proves refused (`HttpRequests.cs`
    // 1138), and that refusal's second is what the section reads.
    private const string SleepHttpRefusedUrl = "http://10.1.2.3/x";

    // The notecard the notecard section reads.
    private const string SleepNotecardText = "alpha\nbeta\ngamma\n";

    // The scripts the sleeps run drives, in order. Each is compiled on its own;
    // sleeps.lsl holds them one after another behind a "// == <name> ==" marker
    // line. The measured call is the last statement of state_entry or of the
    // handler, so the sleep it leaves is the sleep the section reads back.
    private static readonly (string Name, string Source)[] SleepScripts =
    {
        ("say",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"say\");\n    }\n"
            + "}\n"),
        ("owner",
            "default {\n"
            + "    state_entry() {\n        llOwnerSay(\"owner\");\n    }\n"
            + "}\n"),
        ("pos",
            "default {\n"
            + "    state_entry() {\n        llSetPos(llGetPos() + <0.5, 0, 0>);\n    }\n"
            + "}\n"),
        ("rot",
            "default {\n"
            + "    state_entry() {\n        llSetRot(<0, 0, 0.7071068, 0.7071068>);\n    }\n"
            + "}\n"),
        ("lrot",
            "default {\n"
            + "    state_entry() {\n        llSetLocalRot(<0, 0, 0.7071068, 0.7071068>);\n    }\n"
            + "}\n"),
        ("email",
            "default {\n"
            + "    state_entry() {\n        llEmail(\"sleeps@example.invalid\", \"sub\", \"body\");\n    }\n"
            + "}\n"),
        ("im",
            "default {\n"
            + "    state_entry() {\n        llInstantMessage(\"00000000-0000-0000-0000-000000002222\", \"hi\");\n    }\n"
            + "}\n"),
        ("sender",
            "default {\n"
            + "    touch_start(integer n) {\n        llMessageLinked(LINK_SET, 1, \"ping\", \"\");\n    }\n"
            + "}\n"),
        ("receiver",
            "default {\n"
            + "    state_entry() {\n        llSleep(600.0);\n    }\n"
            // An empty touch_start, so the link section's touches queue on the sleeping
            // receiver: ProcessEventQueue drops an event whose FindEventHandler is null
            // before it ever reaches the queue, so a handler-less script cannot fill one.
            + "    touch_start(integer n) {\n    }\n"
            + "}\n"),
        ("count",
            "default {\n"
            + "    state_entry() {\n        llGetNumberOfNotecardLines(\"card\");\n    }\n"
            + "}\n"),
        ("line",
            "default {\n"
            + "    state_entry() {\n        llGetNotecardLine(\"card\", 0);\n    }\n"
            + "}\n"),
        ("storm",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llResetScript();\n    }\n"
            + "}\n"),
        ("http",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [], \"\");\n    }\n"
            + "}\n"),
        ("pressure",
            "integer gDone;\n"
            + "default {\n"
            + "    state_entry() {\n        gDone = 0;\n        llSleep(600.0);\n    }\n"
            + "    touch_start(integer n) {\n"
            + "        if (gDone == 0) {\n            gDone = 1;\n"
            + "            llHTTPRequest(\"" + SleepHttpUrl + "\", [], \"\");\n        }\n"
            + "    }\n"
            + "}\n"),
        // The five refusal cases Q372's pause section reads, each the http-requests
        // recording's own call shape: r5's filtered URL (1138), the mimetype
        // section's invalid media type (1216), and r1, r2 and r3's odd options,
        // invalid flag and valueless custom header (1124, 1128, 1131). The four
        // option-loop cases request the reserved TLD, which the filter lets
        // through so each reaches its own refusal and no other. The three after
        // them are the custom-header refusals the pin answers without a
        // ChatSleep, all three in `LSLSystemAPI.cs`'s option loop: the
        // Content-Type runtime error (15114-15118, the plain `ShoutError` that
        // does not pause, 658-663), the proxy- prefix name (15129-15134) and the
        // 253-unit cut (15137-15140), both YEngine's error (15212-15219) and both
        // `string.Empty` — which are the section's negative controls: a handler
        // that added the 15 ms where the pin adds none reads a wake here where
        // the recording reads none.
        ("http-filter",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpRefusedUrl + "\", [], \"\");\n    }\n"
            + "}\n"),
        ("http-mime",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [HTTP_MIMETYPE, \"json\"], \"\");\n    }\n"
            + "}\n"),
        ("http-odd",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [1], \"\");\n    }\n"
            + "}\n"),
        ("http-flag",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [1.0, \"x\"], \"\");\n    }\n"
            + "}\n"),
        ("http-cheader",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [5, \"X-A\"], \"\");\n    }\n"
            + "}\n"),
        // The three custom-header refusals the pin answers without a ChatSleep:
        // the Content-Type runtime error, the proxy- prefix name and the
        // 253-unit cut. The cut's name and value are 130 characters each, 260
        // together, so the pair is over the cut and under every other bound the
        // loop reads before it.
        ("http-ctype",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [5, \"Content-Type\", \"text/plain\"], \"\");\n    }\n"
            + "}\n"),
        ("http-proxy",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [5, \"Proxy-Connection\", \"keep-alive\"], \"\");\n    }\n"
            + "}\n"),
        ("http-cut",
            "default {\n"
            + "    touch_start(integer n) {\n        llHTTPRequest(\"" + SleepHttpUrl + "\", [5, \""
            + new string('a', 130) + "\", \"" + new string('b', 130) + "\"], \"\");\n    }\n"
            + "}\n"),
    };

    /// <summary>
    /// P4.19o's recording. The engine clock is the pin's test seam
    /// (Clock.SetSourceForTesting), frozen and moved by hand as the reset and
    /// touch runs move it, so every sleep is read back exactly. The engine runs
    /// its shipped anti-abuse defaults for this run — every throttle on,
    /// NotecardPause at sl — because those are the numbers a region runs; the
    /// sections whose control needs a throttle off say so in their harness and
    /// in the recording. Every section asserts the behavior the row names before
    /// it records what the engine left: the wake the call put on the frozen
    /// clock and the run state it left the script in.
    /// </summary>
    private static string RunSleeps(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunSaySection(yengine),
                RunMoveSection(yengine),
                RunEmailSection(yengine),
                RunImSection(yengine),
                RunLinkSection(yengine),
                RunNotecardSection(yengine),
                RunStormSection(yengine, ref now),
                RunHttpCappedSection(yengine),
                RunHttpPressureSection(yengine, ref now),
                RunHttpRefusalsSection(yengine),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the sleep sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the sleeps run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in SleepScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>sleeps.lsl: the scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string SleepLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in SleepScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// A harness for a sleeps section: the engine's shipped anti-abuse defaults,
    /// with the section's own settings added by <paramref name="configure"/>
    /// before the engine reads them. The listen rate cap is off as the reset run
    /// turns it off, so no driving post is refused whatever the frozen clock
    /// does to a rate window.
    /// </summary>
    private static SchedulerHarness SleepHarness(bool yengine, Action<IConfigSource> configure = null)
    {
        var h = new SchedulerHarness(cfg => configure?.Invoke(cfg), withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>
    /// A harness for an HTTP section: the module's rate stopped and the pin's
    /// HttpRequestModule on the scene, so llHTTPRequest finds one and its bucket
    /// empties at the call the section means it to empty at. The bucket refills
    /// on the wall clock (Util.GetTimeStamp), which the frozen engine clock
    /// cannot stop, so PrimRequestsPerSec goes to 0; the burst stays the pin's
    /// default 3. The statics the module reads at its first Initialise per
    /// process are the same for every HTTP section, so the order cannot change
    /// them. <paramref name="inFlightThrottle"/> false is the capped section's
    /// control's setting and <paramref name="chatThrottle"/> false the refusal
    /// section's, both through the engine's own key
    /// (<c>PhloxEngine.cs</c> 304, 311).
    /// </summary>
    private static SchedulerHarness HttpHarness(
        bool yengine,
        bool inFlightThrottle = true,
        bool chatThrottle = true)
    {
        var h = SleepHarness(yengine, cfg =>
        {
            // The harness config carries [InWorldz.Phlox], [Startup] and [YEngine] only. The
            // module's Initialise reads Configs["Network"].GetInt with no null check (the
            // outbound filter null-checks it), so an empty [Network] gives both their defaults.
            cfg.AddConfig("Network");
            cfg.AddConfig("ScriptsHttpRequestModule").Set("PrimRequestsPerSec", "0");
            if (!inFlightThrottle)
                cfg.Configs["InWorldz.Phlox"].Set("HttpInFlightThrottle", "false");
            if (!chatThrottle)
                cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
        });
        var module = new HttpRequestModule();
        module.Initialise(h.Config);
        module.AddRegion(h.Scene);
        return h;
    }

    /// <summary>
    /// The sleep a call left on the frozen clock: the milliseconds from now to
    /// the script's NextWakeup and its run state. "none" is the control's
    /// reading — the script is not Sleeping, so no sleep was left.
    /// </summary>
    private static (string Wake, string State) SleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item);
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture), state);
    }

    /// <summary>How many events of one type the tap saw run.</summary>
    private static int Ran(EventTap tap, SupportedEventList.Events type)
        => tap.Dones.Count(d => d.Type == type && d.Ran);

    /// <summary>One touch_start post, as the reset and touch runs drive handlers.</summary>
    private static void PostTouch(PhloxExecutionScheduler exe, UUID item)
        => exe.PostEvent(item, new PostedEvent
        {
            EventType = SupportedEventList.Events.TOUCH_START,
            Args = new object[] { 1 },
        });

    /// <summary>
    /// The throttled say (LSLSystemAPI.ChatSleep at the end of llSay and of
    /// llOwnerSay, PhloxEngine.ChatThrottle default true): 15 ms after each
    /// while the throttle is on, and none with it off — the control the row's
    /// word "throttled" rests on. Both measured calls are state_entry's last
    /// statement, so the two scripts of the first harness are read back
    /// together; the control rez's the same say script with the throttle off.
    /// </summary>
    private static Section RunSaySection(bool yengine)
    {
        // The two harnesses are scoped one after the other: YEngine keeps process-wide
        // state and the harness gate lets only one up at a time, so the first is disposed
        // before its control comes up. What the recording needs is read off the first
        // harness inside its scope.
        string engine;
        string sayWake, sayState, ownerWake, ownerState;
        string[] said;
        {
            using var h = SleepHarness(yengine);
            engine = h.Engine.Name;
            UUID say = h.RezScript(SleepScripts[0].Source);
            UUID owner = h.RezScript(SleepScripts[1].Source);
            var tapSay = new EventTap(h, say);
            var tapOwner = new EventTap(h, owner);
            // Both handlers end in ChatSleep, so each is suspended mid-handler and its
            // Completed never fires (TransitionToWait runs only for a handler that finished);
            // the pump waits for the run state the sleep leaves, not for the finished event.
            if (!tapSay.PumpUntil(() => h.RunStateOf(say) == "Sleeping", Cap))
                throw new InvalidOperationException("the say script never slept: " + h.Diagnose(say));
            if (!tapOwner.PumpUntil(() => h.RunStateOf(owner) == "Sleeping", Cap))
                throw new InvalidOperationException("the owner-say script never slept: " + h.Diagnose(owner));
            (sayWake, sayState) = SleepRead(h, say);
            (ownerWake, ownerState) = SleepRead(h, owner);
            Require(sayWake == "15" && sayState == "Sleeping",
                "the throttled say left wake " + sayWake + " state " + sayState + ", not 15 Sleeping");
            Require(ownerWake == "15" && ownerState == "Sleeping",
                "the throttled owner say left wake " + ownerWake + " state " + ownerState + ", not 15 Sleeping");
            said = ScriptLines(h);
            Require(said.SequenceEqual(new[] { "say" }),
                "the harness heard [" + string.Join(",", said) + "]");
        }

        string offWake, offState;
        {
            using var off = SleepHarness(yengine,
                cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"));
            UUID plain = off.RezScript(SleepScripts[0].Source);
            var tapPlain = new EventTap(off, plain);
            if (!tapPlain.PumpUntil(() => tapPlain.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && off.RunStateOf(plain) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the chat-throttle-off say did not finish waiting: " + off.Diagnose(plain));
            (offWake, offState) = SleepRead(off, plain);
            Require(offWake == "none" && offState == "Waiting",
                "the chat throttle off still slept: wake " + offWake + " state " + offState);
        }

        var sb = new StringBuilder();
        Line(sb, "section say");
        Line(sb, "chat-throttle true");
        Line(sb, "say wake " + sayWake);
        Line(sb, "say state " + sayState);
        Line(sb, "owner-say wake " + ownerWake);
        Line(sb, "owner-say state " + ownerState);
        foreach (string s in said) Line(sb, "said " + s);
        Line(sb, "chat-throttle false");
        Line(sb, "say-off wake " + offWake);
        Line(sb, "say-off state " + offState);
        return new Section(engine, sb.ToString());
    }

    /// <summary>
    /// The 200 ms move sleeps (LSLSystemAPI.llSetPos, llSetRot and
    /// llSetLocalRot: ScriptSleep(200) after each move): three scripts, one per
    /// call, on the harness prim, read back on the same frozen clock.
    /// </summary>
    private static Section RunMoveSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID pos = h.RezScript(SleepScripts[2].Source);
        UUID rot = h.RezScript(SleepScripts[3].Source);
        UUID lrot = h.RezScript(SleepScripts[4].Source);
        var tapPos = new EventTap(h, pos);
        var tapRot = new EventTap(h, rot);
        var tapLrot = new EventTap(h, lrot);
        // Each handler ends in its move's ScriptSleep, so it is suspended and Completed
        // never fires; the pump waits for the run state.
        if (!tapPos.PumpUntil(() => h.RunStateOf(pos) == "Sleeping", Cap))
            throw new InvalidOperationException("llSetPos never slept: " + h.Diagnose(pos));
        if (!tapRot.PumpUntil(() => h.RunStateOf(rot) == "Sleeping", Cap))
            throw new InvalidOperationException("llSetRot never slept: " + h.Diagnose(rot));
        if (!tapLrot.PumpUntil(() => h.RunStateOf(lrot) == "Sleeping", Cap))
            throw new InvalidOperationException("llSetLocalRot never slept: " + h.Diagnose(lrot));
        (string posWake, string posState) = SleepRead(h, pos);
        (string rotWake, string rotState) = SleepRead(h, rot);
        (string lrotWake, string lrotState) = SleepRead(h, lrot);
        Require(posWake == "200" && rotWake == "200" && lrotWake == "200",
            "the move sleeps are " + posWake + "/" + rotWake + "/" + lrotWake + ", not 200 each");
        Require(posState == "Sleeping" && rotState == "Sleeping" && lrotState == "Sleeping",
            "a move left the script awake: " + posState + "/" + rotState + "/" + lrotState);

        var sb = new StringBuilder();
        Line(sb, "section moves");
        Line(sb, "set-pos wake " + posWake);
        Line(sb, "set-pos state " + posState);
        Line(sb, "set-rot wake " + rotWake);
        Line(sb, "set-rot state " + rotState);
        Line(sb, "set-local-rot wake " + lrotWake);
        Line(sb, "set-local-rot state " + lrotState);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// Email's 20 s (LSLSystemAPI.llEmail: the delay is in a finally, so it
    /// applies with no email module too, as the faithfulness comment citing
    /// Halcyon says): one script, read back on the frozen clock.
    /// </summary>
    private static Section RunEmailSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID item = h.RezScript(SleepScripts[5].Source);
        var tap = new EventTap(h, item);
        // The handler ends in llEmail's sleep, so it is suspended and Completed never fires.
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("llEmail never slept: " + h.Diagnose(item));
        (string wake, string state) = SleepRead(h, item);
        Require(wake == "20000" && state == "Sleeping",
            "llEmail left wake " + wake + " state " + state + ", not 20000 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section email");
        Line(sb, "email wake " + wake);
        Line(sb, "email state " + state);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// An IM's 2 s (LSLSystemAPI.llInstantMessage: ScriptSleep(2000) is the
    /// call's first statement, before the transfer module is looked for): one
    /// script, read back on the frozen clock.
    /// </summary>
    private static Section RunImSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID item = h.RezScript(SleepScripts[6].Source);
        var tap = new EventTap(h, item);
        // The handler ends in the IM's ScriptSleep, so it is suspended and Completed never fires.
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("llInstantMessage never slept: " + h.Diagnose(item));
        (string wake, string state) = SleepRead(h, item);
        Require(wake == "2000" && state == "Sleeping",
            "llInstantMessage left wake " + wake + " state " + state + ", not 2000 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section im");
        Line(sb, "im wake " + wake);
        Line(sb, "im state " + state);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The 50 ms link back-pressure (LSLSystemAPI.LinkMessageBackPressure: with
    /// LinkMessageThrottle on, the sender sleeps 50 ms when any receiving
    /// script's event queue has 20% or less free). One prim, a sender and a
    /// receiver: the first drive, with the receiver's queue holding only the
    /// link message itself, leaves the sender waiting — the control — and with
    /// 63 of 64 queued the sender sleeps 50. The receiver stays asleep in its
    /// llSleep(600) on the frozen clock, so its queue holds every post.
    /// </summary>
    private static Section RunLinkSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        UUID sender = h.RezScript(SleepScripts[7].Source);
        UUID receiver = h.RezScript(SleepScripts[8].Source);
        var tapSender = new EventTap(h, sender);
        var tapReceiver = new EventTap(h, receiver);
        var exe = ExeScheduler(h);
        if (!tapReceiver.PumpUntil(() => h.RunStateOf(receiver) == "Sleeping", Cap))
            throw new InvalidOperationException("the receiver never slept: " + h.Diagnose(receiver));
        if (!tapSender.PumpUntil(() => tapSender.Finished(SupportedEventList.Events.STATE_ENTRY), Cap))
            throw new InvalidOperationException("the sender never finished starting: " + h.Diagnose(sender));

        PostTouch(exe, sender);
        if (!tapSender.PumpUntil(() => Ran(tapSender, SupportedEventList.Events.TOUCH_START) >= 1
                && h.RunStateOf(sender) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the sender with an empty receiver did not stay waiting: " + h.Diagnose(sender));
        (string emptyWake, string emptyState) = SleepRead(h, sender);
        Require(emptyWake == "none" && emptyState == "Waiting",
            "the sender slept with an empty receiver: wake " + emptyWake + " state " + emptyState);

        // The receiver's queue: 63 touches — 63 of 64, one short of full, the
        // back-pressure's threshold. The first drive's link message is dropped on the
        // receiver (it carries no link_message handler), so the queue is the touches alone.
        for (int i = 0; i < 63; i++) PostTouch(exe, receiver);
        if (!tapReceiver.PumpUntil(() => tapReceiver.Queue().Count == 63, Cap))
            throw new InvalidOperationException(
                "the receiver's queue is " + tapReceiver.Queue().Count + ", not 63");

        PostTouch(exe, sender);
        // The second drive's handler ends in the back-pressure sleep, so it is suspended and
        // Completed never fires; the sender was Waiting after the first drive, so the move to
        // Sleeping is the second handler's own back-pressure sleep.
        if (!tapSender.PumpUntil(() => h.RunStateOf(sender) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "the sender with a full receiver did not sleep: " + h.Diagnose(sender));
        (string fullWake, string fullState) = SleepRead(h, sender);
        Require(fullWake == "50" && fullState == "Sleeping",
            "the back-pressure left wake " + fullWake + " state " + fullState + ", not 50 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section link");
        Line(sb, "drive 1 wake " + emptyWake);
        Line(sb, "drive 1 state " + emptyState);
        Line(sb, "receiver-queue 63");
        Line(sb, "drive 2 wake " + fullWake);
        Line(sb, "drive 2 state " + fullState);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The notecard pauses (LSLSystemAPI.NotecardCountSleep and
    /// NotecardLineSleep under NotecardThrottle, default on, with the shipped
    /// NotecardPause = sl: SL's 0.1 s for every call, cached or fetched):
    /// llGetNumberOfNotecardLines and llGetNotecardLine each leave a 100 ms
    /// sleep. The card is in the prim's inventory before the scripts rez, so
    /// both reads find it; the dataserver answers run on the thread pool after
    /// the reads and are not part of the recording.
    /// </summary>
    private static Section RunNotecardSection(bool yengine)
    {
        using var h = SleepHarness(yengine);
        TaskInventoryHelpers.AddNotecard(
            h.Scene.AssetService, h.Prim, "card", UUID.Random(), UUID.Random(), SleepNotecardText);
        UUID count = h.RezScript(SleepScripts[9].Source);
        UUID line = h.RezScript(SleepScripts[10].Source);
        var tapCount = new EventTap(h, count);
        var tapLine = new EventTap(h, line);
        // Each handler ends in its notecard pause, so it is suspended and Completed never fires.
        if (!tapCount.PumpUntil(() => h.RunStateOf(count) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "llGetNumberOfNotecardLines never slept: " + h.Diagnose(count));
        if (!tapLine.PumpUntil(() => h.RunStateOf(line) == "Sleeping", Cap))
            throw new InvalidOperationException("llGetNotecardLine never slept: " + h.Diagnose(line));
        (string countWake, string countState) = SleepRead(h, count);
        (string lineWake, string lineState) = SleepRead(h, line);
        Require(countWake == "100" && countState == "Sleeping",
            "the notecard count left wake " + countWake + " state " + countState + ", not 100 Sleeping");
        Require(lineWake == "100" && lineState == "Sleeping",
            "the notecard line left wake " + lineWake + " state " + lineState + ", not 100 Sleeping");

        var sb = new StringBuilder();
        Line(sb, "section notecard");
        Line(sb, "notecard-pause sl");
        Line(sb, "count wake " + countWake);
        Line(sb, "count state " + countState);
        Line(sb, "line wake " + lineWake);
        Line(sb, "line state " + lineState);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The reset-storm sleep (LSLSystemAPI.ThrottleScriptResets: more than 5
    /// resets in one clock second and the sixth sleeps 5 s, with one warning on
    /// the debug channel). The chat throttle is off for this section, as the
    /// reset run turns it off, so the frozen clock cannot stall a throttled say
    /// between resets and all six fall in one clock second; the 5 s sleep is the
    /// reset throttle's and does not depend on the chat throttle. The drives are
    /// touch posts, each resetting the script from its handler, and the clock is
    /// moved past the sleep to show the entry waits the full 5 s.
    /// </summary>
    private static Section RunStormSection(bool yengine, ref ulong now)
    {
        using var h = SleepHarness(yengine,
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"));
        UUID item = h.RezScript(SleepScripts[11].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the storm script never started: " + h.Diagnose(item));
        Require(ResetSleeps(h, item) == 0, "the storm script slept before the storm");

        for (int i = 1; i <= 5; i++)
        {
            PostTouch(exe, item);
            if (!tap.PumpUntil(() => CountSaid(h, "entry") == i + 1, Cap))
                throw new InvalidOperationException(
                    "reset " + i + " never ran a fresh state_entry: " + h.Diagnose(item));
        }

        PostTouch(exe, item);   // the sixth in the same frozen second
        if (!tap.PumpUntil(() => ResetSleeps(h, item) > 0 || h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the sixth reset was not throttled: " + h.Diagnose(item));
        var state = (RuntimeState)h.StateOf(item);
        ulong wake = state.NextWakeup - InWorldz.Phlox.Util.Clock.Now;
        Require(ResetSleeps(h, item) == 1, "reset sleeps: " + ResetSleeps(h, item));
        Require(wake == 5000, "the throttle wake is " + wake + " ms, not 5000");
        Require(h.RunStateOf(item) == "Sleeping", "the throttled script is " + h.RunStateOf(item));
        int warnings = h.SaidOn.Count(s => s.Channel == 0x7FFFFFFF && s.Message.Contains("too frequently"));
        Require(warnings == 1, "the storm warned " + warnings + " times, not once");
        int entries = CountSaid(h, "entry");
        Require(entries == 6, "the sixth reset ran state_entry before its sleep: " + entries + " entries");
        string stormState = h.RunStateOf(item);

        now += 4999;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(h.RunStateOf(item) == "Sleeping", "the script woke before the 5 s were up");
        Require(CountSaid(h, "entry") == 6, "state_entry ran before the 5 s were up");
        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 7, Cap))
            throw new InvalidOperationException("the script never woke from the throttle: " + h.Diagnose(item));
        int entriesAfter = CountSaid(h, "entry");

        var sb = new StringBuilder();
        Line(sb, "section storm");
        Line(sb, "chat-throttle false");
        Line(sb, "resets 6");
        Line(sb, "throttled-at 6");
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        Line(sb, "storm state " + stormState);
        Line(sb, "storm wake " + wake);
        Line(sb, "warned-count " + warnings);
        Line(sb, "entries " + entries);
        Line(sb, "entries after wake " + entriesAfter);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The llHTTPRequest sleep on the core throttle's refusal (LSLSystemAPI:
    /// HTTP_CAPPED_DELAY 80 under HttpInFlightThrottle, default on). The pin's
    /// HttpRequestModule keeps a per-prim burst of 3, so the fourth request from
    /// the prim in a stopped-rate second is refused: the refusal is shouted on
    /// DEBUG_CHANNEL and the call sleeps 80 ms. The control turns
    /// HttpInFlightThrottle off — the same refusal, shouted the same, and no
    /// sleep. The three calls that pass request a reserved TLD no resolver
    /// answers, so the filter lets them through on the DNS error, the requests
    /// fail on the job engine's thread, and no response event reaches the script
    /// before the reads.
    /// </summary>
    private static Section RunHttpCappedSection(bool yengine)
    {
        // The two harnesses are scoped one after the other: the YEngine harness gate lets
        // only one up at a time, so the first is disposed before its control comes up, and
        // what the recording needs is read off each inside its own scope.
        string engine;
        string wake, state, shouted;
        {
            using var h = HttpHarness(yengine);
            engine = h.Engine.Name;
            UUID item = h.RezScript(SleepScripts[12].Source);
            var tap = new EventTap(h, item);
            var exe = ExeScheduler(h);
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException("the http script never started: " + h.Diagnose(item));
            for (int i = 1; i <= 3; i++)
            {
                PostTouch(exe, item);
                if (!tap.PumpUntil(() => Ran(tap, SupportedEventList.Events.TOUCH_START) >= i
                        && h.RunStateOf(item) == "Waiting", Cap))
                    throw new InvalidOperationException(
                        "request " + i + " did not pass the throttle: " + h.Diagnose(item));
            }
            PostTouch(exe, item);   // the fourth: the burst is empty
            // The refused call's handler ends in the cap sleep, so it is suspended and Completed
            // never fires; the script was Waiting after the third, so the move to Sleeping is the
            // fourth handler's own refusal sleep.
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException("the fourth request was not throttled: " + h.Diagnose(item));
            (wake, state) = SleepRead(h, item);
            Require(wake == "80" && state == "Sleeping",
                "the capped request left wake " + wake + " state " + state + ", not 80 Sleeping");
            var shouts = h.SaidOn.Where(s => s.Channel == 0x7FFFFFFF).ToList();
            Require(shouts.Count == 1 && shouts[0].Message.Contains("too many HTTP requests"),
                "the refusal was not shouted once on DEBUG_CHANNEL: " + shouts.Count);
            shouted = Hex(Encoding.UTF8.GetBytes(shouts[0].Message));
        }

        string offWake, offState, shoutedOff;
        {
            using var off = HttpHarness(yengine, inFlightThrottle: false);
            UUID plain = off.RezScript(SleepScripts[12].Source);
            var tapOff = new EventTap(off, plain);
            var exeOff = ExeScheduler(off);
            if (!tapOff.PumpUntil(() => off.RunStateOf(plain) == "Waiting", Cap))
                throw new InvalidOperationException("the control http script never started: " + off.Diagnose(plain));
            for (int i = 1; i <= 4; i++)
            {
                PostTouch(exeOff, plain);
                if (!tapOff.PumpUntil(() => Ran(tapOff, SupportedEventList.Events.TOUCH_START) >= i
                        && off.RunStateOf(plain) == "Waiting", Cap))
                    throw new InvalidOperationException(
                        "control request " + i + " did not leave the script waiting: " + off.Diagnose(plain));
            }
            (offWake, offState) = SleepRead(off, plain);
            Require(offWake == "none" && offState == "Waiting",
                "the in-flight throttle off still slept: wake " + offWake + " state " + offState);
            var offShouts = off.SaidOn.Where(s => s.Channel == 0x7FFFFFFF).ToList();
            Require(offShouts.Count == 1 && offShouts[0].Message.Contains("too many HTTP requests"),
                "the control's refusal was not shouted once: " + offShouts.Count);
            shoutedOff = Hex(Encoding.UTF8.GetBytes(offShouts[0].Message));
        }

        var sb = new StringBuilder();
        Line(sb, "section http-capped");
        Line(sb, "in-flight-throttle true");
        Line(sb, "requests 4");
        Line(sb, "said 2147483647 " + shouted);
        Line(sb, "capped wake " + wake);
        Line(sb, "capped state " + state);
        Line(sb, "in-flight-throttle false");
        Line(sb, "said-off 2147483647 " + shoutedOff);
        Line(sb, "capped-off wake " + offWake);
        Line(sb, "capped-off state " + offState);
        return new Section(engine, sb.ToString());
    }

    /// <summary>
    /// The llHTTPRequest queue-pressure sleep (LSLSystemAPI.HttpQueuePressureSleep
    /// under HttpInFlightThrottle, default on): when the calling script's own
    /// event queue has 40% or less free, the request sleeps first and the delay
    /// grows to 50 ms as the queue fills. Three fills of three scripts asleep in
    /// llSleep(600) on the frozen clock, each woken to run one touch whose
    /// handler requests once and no later touch does (the guard): 64 posted
    /// leaves 63 queued at the call — free 1/64, the delay 48; 40 leaves 39 —
    /// free 25/64, the delay 1; and 39 leaves 38 — free 26/64, past the
    /// threshold, no sleep at all, the threshold's edge. The three requests are
    /// the prim bucket's three passes, so none is refused over the pressure
    /// sleep, and the third script's queue drains to empty behind it.
    /// </summary>
    private static Section RunHttpPressureSection(bool yengine, ref ulong now)
    {
        using var h = HttpHarness(yengine);
        UUID first = h.RezScript(SleepScripts[13].Source);
        UUID second = h.RezScript(SleepScripts[13].Source);
        UUID third = h.RezScript(SleepScripts[13].Source);
        var tapFirst = new EventTap(h, first);
        var tapSecond = new EventTap(h, second);
        var tapThird = new EventTap(h, third);
        var exe = ExeScheduler(h);
        foreach ((EventTap tap, UUID item) in new[] { (tapFirst, first), (tapSecond, second), (tapThird, third) })
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException("the pressure script never slept: " + h.Diagnose(item));

        for (int i = 0; i < 64; i++) PostTouch(exe, first);
        for (int i = 0; i < 40; i++) PostTouch(exe, second);
        for (int i = 0; i < 39; i++) PostTouch(exe, third);
        if (!tapFirst.PumpUntil(() => tapFirst.Queue().Count == 64, Cap))
            throw new InvalidOperationException("the first script's queue is " + tapFirst.Queue().Count + ", not 64");
        if (!tapSecond.PumpUntil(() => tapSecond.Queue().Count == 40, Cap))
            throw new InvalidOperationException("the second script's queue is " + tapSecond.Queue().Count + ", not 40");
        if (!tapThird.PumpUntil(() => tapThird.Queue().Count == 39, Cap))
            throw new InvalidOperationException("the third script's queue is " + tapThird.Queue().Count + ", not 39");

        now += 600_000;   // the llSleep(600.0) wake — 600 s is 600000 ms: each script delivers its first touch
        // The first and second handlers end in their pressure sleep, so they are suspended and
        // Completed never fires; the queue dropping by the one delivered touch is the delivery,
        // and the run state is the sleep behind it. The third handler does not sleep, so its
        // touch completes and the whole queue drains behind it.
        if (!tapFirst.PumpUntil(() => tapFirst.Queue().Count == 63
                && h.RunStateOf(first) == "Sleeping", Cap))
            throw new InvalidOperationException("the first request never slept: " + h.Diagnose(first));
        if (!tapSecond.PumpUntil(() => tapSecond.Queue().Count == 39
                && h.RunStateOf(second) == "Sleeping", Cap))
            throw new InvalidOperationException("the second request never slept: " + h.Diagnose(second));
        if (!tapThird.PumpUntil(() => Ran(tapThird, SupportedEventList.Events.TOUCH_START) >= 1
                && tapThird.Queue().Count == 0 && h.RunStateOf(third) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the third request neither slept nor drained: " + h.Diagnose(third));
        (string firstWake, string firstState) = SleepRead(h, first);
        (string secondWake, string secondState) = SleepRead(h, second);
        (string thirdWake, string thirdState) = SleepRead(h, third);
        Require(firstWake == "48" && firstState == "Sleeping",
            "the pressure sleep at 63 queued is " + firstWake + ", not 48");
        Require(secondWake == "1" && secondState == "Sleeping",
            "the pressure sleep at 39 queued is " + secondWake + ", not 1");
        Require(thirdWake == "none" && thirdState == "Waiting",
            "the script past the threshold slept: wake " + thirdWake + " state " + thirdState);
        Require(tapFirst.Queue().Count == 63 && tapSecond.Queue().Count == 39,
            "the queues after the wake are " + tapFirst.Queue().Count + "/" + tapSecond.Queue().Count
                + ", not 63/39");

        var sb = new StringBuilder();
        Line(sb, "section http-pressure");
        Line(sb, "fill 64");
        Line(sb, "queued 63 wake " + firstWake + " state " + firstState);
        Line(sb, "fill 40");
        Line(sb, "queued 39 wake " + secondWake + " state " + secondState);
        Line(sb, "fill 39");
        Line(sb, "queued 38 wake " + thirdWake + " state " + thirdState);
        Line(sb, "queue drained 0");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The llHTTPRequest refusal pauses the filter and the option loop leave
    /// (Q372's first-pass review, check 4): the outbound filter's refusal
    /// answers YEngine's result and sleeps a second unconditionally
    /// (`OutboundAllowed` 15193-15201), the media type check does the same
    /// (15154-15158), and the three parameter refusals go through
    /// `ScriptShoutError`, whose `ChatSleep` reads the engine's `ChatThrottle`
    /// (15084-15088, 15090-15095 and 15100-15103 over 258-261 and 269-273):
    /// 15 ms with it on and none with it off. The two one-second refusals are
    /// unconditional, so they sleep the same either way. The call shapes are
    /// the http-requests recording's own (r1, r2, r3 and r5 at 1124-1138 and
    /// the mimetype section's at 1216), on the same URLs: the reserved TLD the
    /// filter lets through on the DNS error and the private IPv4 it refuses
    /// without one. The last three are the custom-header refusals the pin
    /// answers without a `ChatSleep` — the Content-Type runtime error's plain
    /// `ShoutError` (15114-15118), the proxy- prefix name (15129-15134) and the
    /// 253-unit cut (15137-15140), the last two YEngine's error and both
    /// `string.Empty` — recorded with the throttle either way, so a handler
    /// that added the 15 ms where the pin adds none reads a wake here where the
    /// recording reads none. The harness's request throttle is the pin's default
    /// — the per-prim rate stopped at 0 and the burst left at three
    /// (`HttpRequestModule.cs` 287-352) — which is why the eight cases cannot
    /// share one harness and run as three harnesses of three, three and two per
    /// chat-throttle state, the six scopes one after the other as the capped
    /// section scopes its two.
    /// </summary>
    private static Section RunHttpRefusalsSection(bool yengine)
    {
        // The eight cases in the recording's order: the name it spells, the
        // script behind it, and the wake and state the pin leaves with the chat
        // throttle on and off.
        var cases =
            new (string Name, int Script, string WakeOn, string StateOn, string WakeOff, string StateOff)[]
        {
            ("filter", 14, "1000", "Sleeping", "1000", "Sleeping"),
            ("mime", 15, "1000", "Sleeping", "1000", "Sleeping"),
            ("odd-options", 16, "15", "Sleeping", "none", "Waiting"),
            ("invalid-flag", 17, "15", "Sleeping", "none", "Waiting"),
            ("valueless-custom-header", 18, "15", "Sleeping", "none", "Waiting"),
            ("content-type", 19, "none", "Waiting", "none", "Waiting"),
            ("proxy-name", 20, "none", "Waiting", "none", "Waiting"),
            ("header-cut", 21, "none", "Waiting", "none", "Waiting"),
        };

        string engine;
        var on = new (string Wake, string State)[cases.Length];
        var off = new (string Wake, string State)[cases.Length];
        // Three calls per harness, the throttle's three at the stopped per-prim
        // rate: the eight cases run as three harnesses of three, three and two,
        // per chat-throttle state — six scopes, one after the other.
        {
            using var h = HttpHarness(yengine);
            engine = h.Engine.Name;
            on[0] = RunRefusal(h, cases[0].Script, cases[0].WakeOn, cases[0].StateOn);
            on[1] = RunRefusal(h, cases[1].Script, cases[1].WakeOn, cases[1].StateOn);
            on[2] = RunRefusal(h, cases[2].Script, cases[2].WakeOn, cases[2].StateOn);
        }
        {
            using var h = HttpHarness(yengine);
            on[3] = RunRefusal(h, cases[3].Script, cases[3].WakeOn, cases[3].StateOn);
            on[4] = RunRefusal(h, cases[4].Script, cases[4].WakeOn, cases[4].StateOn);
            on[5] = RunRefusal(h, cases[5].Script, cases[5].WakeOn, cases[5].StateOn);
        }
        {
            using var h = HttpHarness(yengine);
            on[6] = RunRefusal(h, cases[6].Script, cases[6].WakeOn, cases[6].StateOn);
            on[7] = RunRefusal(h, cases[7].Script, cases[7].WakeOn, cases[7].StateOn);
        }
        {
            using var h = HttpHarness(yengine, chatThrottle: false);
            off[0] = RunRefusal(h, cases[0].Script, cases[0].WakeOff, cases[0].StateOff);
            off[1] = RunRefusal(h, cases[1].Script, cases[1].WakeOff, cases[1].StateOff);
            off[2] = RunRefusal(h, cases[2].Script, cases[2].WakeOff, cases[2].StateOff);
        }
        {
            using var h = HttpHarness(yengine, chatThrottle: false);
            off[3] = RunRefusal(h, cases[3].Script, cases[3].WakeOff, cases[3].StateOff);
            off[4] = RunRefusal(h, cases[4].Script, cases[4].WakeOff, cases[4].StateOff);
            off[5] = RunRefusal(h, cases[5].Script, cases[5].WakeOff, cases[5].StateOff);
        }
        {
            using var h = HttpHarness(yengine, chatThrottle: false);
            off[6] = RunRefusal(h, cases[6].Script, cases[6].WakeOff, cases[6].StateOff);
            off[7] = RunRefusal(h, cases[7].Script, cases[7].WakeOff, cases[7].StateOff);
        }

        var sb = new StringBuilder();
        Line(sb, "section http-refusals");
        Line(sb, "chat-throttle true");
        for (int i = 0; i < cases.Length; i++)
            Line(sb, cases[i].Name + " wake " + on[i].Wake + " state " + on[i].State);
        Line(sb, "chat-throttle false");
        for (int i = 0; i < cases.Length; i++)
            Line(sb, cases[i].Name + "-off wake " + off[i].Wake + " state " + off[i].State);
        return new Section(engine, sb.ToString());
    }

    /// <summary>
    /// One refusal case on one harness: rez the script, drive its one touch and
    /// read the wake and state the refusal leaves on the frozen clock. A handler
    /// that ends in its sleep is suspended and its event never completes, so the
    /// sleeping runs wait on the run state the sleep leaves; the parameter
    /// refusals with the chat throttle off, and the three custom-header refusals
    /// the pin answers with no `ChatSleep` at all, sleep nothing, so those wait
    /// on the touch having run. The case's DEBUG_CHANNEL shout is counted across
    /// the touch and asserted once: the count is what tells a refusal that sleeps
    /// nothing — which reads none and Waiting exactly as a call that passed would
    /// — apart from a call the engine refused.
    /// </summary>
    private static (string Wake, string State) RunRefusal(
        SchedulerHarness h,
        int script,
        string expectedWake,
        string expectedState)
    {
        UUID item = h.RezScript(SleepScripts[script].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the refusal script never started: " + h.Diagnose(item));
        int shouted = h.SaidOn.Count(s => s.Channel == DebugChannel);
        PostTouch(exe, item);
        if (expectedState == "Sleeping")
        {
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException(
                    "the refusal did not sleep: " + h.Diagnose(item));
        }
        else if (!tap.PumpUntil(
                 () => Ran(tap, SupportedEventList.Events.TOUCH_START) >= 1
                     && h.RunStateOf(item) == "Waiting",
                 Cap))
        {
            throw new InvalidOperationException(
                "the refusal did not run: " + h.Diagnose(item));
        }
        var (wake, state) = SleepRead(h, item);
        Require(
            wake == expectedWake && state == expectedState,
            "the " + SleepScripts[script].Name + " refusal left wake " + wake + " state "
                + state + ", not " + expectedWake + " " + expectedState);
        int refusals = h.SaidOn.Count(s => s.Channel == DebugChannel) - shouted;
        Require(refusals == 1, "the refusal was not shouted once on DEBUG_CHANNEL: " + refusals);
        return (wake, state);
    }
}
