// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// service-email.txt: Q273a's service door on the pin's engine. One prim holds
// three scripts; the driver makes `llGetNextEmail("", "")`, and the pin posts
// the `email` object event to every script of that prim whatever engine runs it
// (LSLSystemAPI.cs 15451-15481, PostObjectEvent at 15461-15470, the prim-wide
// comment at 15469-15471, PhloxEngine.PostObjectEvent at 1968-2017 and
// DrainPrimLane at 2022-2058, which post to every LSLText item of the part).
//
// On the pin the call is the yielding one already: `Shim_llGetNextEmail`
// (SyscallShim.cs 2345-2357) wraps the body in `RunAsync` (1086-1104), which
// parks the script in the Syscall state and runs the body on the engine's async
// delegate, and Ferroan registers the same call as a lane call
// (executor.cpp 8362-8363, D240). What this recording fixes is therefore the
// observable result both sides have to reach: the five parameters, the
// prim-wide delivery, the empty detect, the script with no handler, and the
// no-module return.
//
// The module is the pin suite's own stand-in. CrossEngineEventsTests.cs 50-53
// registers a `Fake<IEmailModule>` whose GetNextEmail answers one fixed mail —
// time 1700000000, sender sender@example.com, subject subj, message body,
// numLeft 2 — and every other member returns null, and its case table at :105
// expects the five values as "1700000000 sender@example.com subj body 2". The
// values below are that suite's, so the recording carries what the pin's own
// test asserts. The stand-in here is a hand-written class over the same
// interface rather than the suite's DispatchProxy, because this file also needs
// the arguments GetNextEmail was asked for; no code is copied.
//
// Two sections. `mail` runs with the module on the scene and records what each
// script said, the arguments the module was asked for, the five parameters off
// the posted event itself and not only through what the script said, the detect
// array the event carried — the pin passes `new DetectParams[0]`, 15470 — the
// per-script event log, and the run state each script ended in. The third
// script has no `email` handler: the pin still posts the event to it and the
// scheduler drops it (PhloxExecutionScheduler.cs 1811, FindEventHandler null),
// which the log records as a drop rather than a run. `no-module` runs the same
// three scripts with no module on the scene, the pin's
// `World.RequestModuleInterface<IEmailModule>()` null (15456-15457): the call
// returns without posting and nothing reaches any script.
//
// Each script's lines are recorded and asserted per script, as the service
// run's async-cap section does (Service.cs 423-465), because the say list the
// harness keeps carries no item id and the interleaving of three scripts is not
// a behavior this row names.
//
// The two scripts that make no call are rezzed and started before the driver, so
// the driver's post cannot reach a prim whose other two loads are still in
// flight: the pin defers such an event to the finished load and runs it after,
// which a tap records as one drop beside one run it never saw a second time
// (`RezThree` below).
//
// The Rust compare is crates/ferroan-region/tests/service_email.rs.

using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ServiceEmailSet : RecordingSet
    {
        public override string Name => "service-email";

        public override string Record(string revision, bool yengine) =>
            RunServiceEmail(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("service-email-driver.lsl", DriverLsl),
                ("service-email-hearer.lsl", HearerLsl),
                ("service-email-silent.lsl", SilentLsl),
            };
    }

    // ── The service door (Q273a) ──────────────────────────────────────────────

    /// <summary>
    /// The driver: the call is the first statement of `state_entry`, so the say
    /// after it proves the script got past the call, and the handler says the
    /// five values the event carries.
    /// </summary>
    private const string DriverLsl = @"
default {
    state_entry() {
        llGetNextEmail("""", """");
        llSay(0, ""driver after"");
    }
    email(string t, string a, string s, string m, integer n) {
        llSay(0, ""driver email "" + t + "" "" + a + "" "" + s + "" "" + m + "" "" + (string)n);
    }
}
";

    /// <summary>
    /// The second script of the prim. It makes no call of its own, so the line
    /// it says can only come from the prim-wide post.
    /// </summary>
    private const string HearerLsl = @"
default {
    state_entry() {
        llSay(0, ""hearer ready"");
    }
    email(string t, string a, string s, string m, integer n) {
        llSay(0, ""hearer email "" + t + "" "" + a + "" "" + s + "" "" + m + "" "" + (string)n);
    }
}
";

    /// <summary>
    /// The third script of the prim, with no `email` handler. The pin still
    /// posts the event to it and the scheduler drops it, so this one says its
    /// ready line and stays where it was.
    /// </summary>
    private const string SilentLsl = @"
default {
    state_entry() {
        llSay(0, ""silent ready"");
    }
}
";

    /// <summary>
    /// The pin suite's stand-in mail (CrossEngineEventsTests.cs 50-53), with the
    /// arguments `GetNextEmail` was asked for recorded beside it and the send
    /// calls counted: this row sends nothing.
    /// </summary>
    private sealed class RecordingEmailModule : IEmailModule
    {
        /// <summary>One fixed mail, the suite's: the five values below.</summary>
        public readonly Email Next = new()
        {
            time = "1700000000",
            sender = "sender@example.com",
            subject = "subj",
            message = "body",
            numLeft = 2,
        };

        /// <summary>Every `GetNextEmail` argument tuple, in call order.</summary>
        public readonly List<(UUID Object, string Sender, string Subject)> Asked = new();

        /// <summary>Every `SendEmail` call, counted.</summary>
        public int Sends;

        public void SendEmail(UUID objectID, UUID ownerID, string address, string subject, string body)
            => Sends++;

        public Email GetNextEmail(UUID objectID, string sender, string subject)
        {
            lock (Asked) Asked.Add((objectID, sender, subject));
            return Next;
        }

        public void AddPartMailBox(UUID objectID) { }

        public void RemovePartMailBox(UUID objectID) { }
    }

    private static string RunServiceEmail(string revision, bool yengine)
    {
        Section[] sections = { RunMailSection(yengine), RunNoModuleSection(yengine) };
        string engine = sections[0].Engine;
        foreach (Section section in sections)
            Require(section.Engine == engine, "the service-email sections ran on different engines");
        Require(engine == "InWorldz.Phlox", "the service-email run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        Line(sb, "script driver " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(DriverLsl))));
        Line(sb, "script hearer " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(HearerLsl))));
        Line(sb, "script silent " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SilentLsl))));
        foreach (Section section in sections) sb.Append(section.Body);
        return sb.ToString();
    }

    /// <summary>
    /// One prim, three scripts, the module on the scene: the worked call, the
    /// prim-wide post, the five parameters, the empty detect, the dropped event
    /// of the script with no handler and the state each script ended in.
    /// </summary>
    private static Section RunMailSection(bool yengine)
    {
        using var run = MailRun.Start(yengine, withModule: true);
        SchedulerHarness h = run.H;
        // The taps first: the two scripts that make no call start before the
        // driver is rezzed, and a tap made after their `state_entry` would miss
        // it (RezThree).
        EventTap[] taps = TapsOf(h);
        (UUID driver, UUID hearer, UUID silent) = RezThree(h);
        EventTap driverTap = taps[0], hearerTap = taps[1], silentTap = taps[2];
        var email = SupportedEventList.Events.EMAIL;
        // Whether the driver was ever seen asleep. `llGetNextEmail` sleeps on no
        // path (LSLSystemAPI.cs 15451-15481), unlike `llEmail`, whose 20 s sleep
        // sits in a `finally` and so applies with no module either (15445-15449);
        // the pump polls every pass, so a sleep that long cannot hide from it.
        bool slept = false;

        // The two handlers that take the event end without a sleep, and the
        // driver's own say is in the same state_entry, so the pump waits for all
        // three scripts to have started and for the event to have finished on
        // both that take it.
        if (!driverTap.PumpGroupUntil(taps,
                () =>
                {
                    if (h.RunStateOf(driver) == "Sleeping") slept = true;
                    return driverTap.Finished(email)
                        && hearerTap.Finished(email)
                        && CountSaid(h, "driver after") == 1
                        && CountSaid(h, "hearer ready") == 1
                        && CountSaid(h, "silent ready") == 1;
                },
                Cap))
        {
            throw new InvalidOperationException(
                "the prim never finished the email run: " + Diagnose(h, taps, new[] { driver, hearer, silent }));
        }

        // A window after it, so a second post or a late line is recorded too and
        // the counts below see it (the pin suite's own Quiet,
        // CrossEngineEventsTests.cs 92).
        driverTap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(800));
        Require(!slept, "the driver was seen Sleeping, and llGetNextEmail sleeps on no path");

        RecordingEmailModule module = run.Module;
        (UUID Object, string Sender, string Subject)[] asked;
        lock (module.Asked) asked = module.Asked.ToArray();
        Require(asked.Length == 1, "GetNextEmail was asked " + asked.Length + " times, not once");
        Require(asked[0].Object == h.Prim.UUID,
            "the module was asked for " + asked[0].Object + ", not the prim's " + h.Prim.UUID);
        Require(asked[0].Sender == string.Empty && asked[0].Subject == string.Empty,
            "the module was asked for sender '" + asked[0].Sender + "' subject '"
                + asked[0].Subject + "', not the two empty strings the script passed");
        Require(module.Sends == 0, "the run sent " + module.Sends + " mails");

        // The five parameters off the posted event itself, in the order the pin
        // builds them (15461-15467), each with its type: the first four are
        // strings and the fifth the module's integer. That is what tells the
        // parameters apart at the boundary and not only in what the script said.
        object[] args = ArgsOf(driverTap, email);
        Require(args.Length == 5,
            "the posted email event carries " + args.Length + " arguments, not five");
        string[] values = args.Select(ArgText).ToArray();
        Require(values.SequenceEqual(new[] { "1700000000", "sender@example.com", "subj", "body", "2" }),
            "the posted event carries [" + string.Join(", ", values)
                + "], not the pin suite's five values");
        Require(ArgsOf(hearerTap, email).SequenceEqual(args),
            "the second script's event carries different arguments from the first's");

        // The detect array the event carried: the pin passes an empty one
        // (15468, `new DetectParams[0]`), and the offer to the other engines
        // carries no detect either (15475-15477).
        IReadOnlyList<DetectVariables[]> driverDetects = driverTap.DetectsOf(email);
        IReadOnlyList<DetectVariables[]> hearerDetects = hearerTap.DetectsOf(email);
        Require(driverDetects.Count == 1 && hearerDetects.Count == 1,
            "the event completed on " + driverDetects.Count + " and " + hearerDetects.Count
                + " taps, not one each");
        Require(driverDetects[0] != null && driverDetects[0].Length == 0
                && hearerDetects[0] != null && hearerDetects[0].Length == 0,
            "the email event carries " + (driverDetects[0]?.Length.ToString() ?? "null") + " and "
                + (hearerDetects[0]?.Length.ToString() ?? "null") + " detect records, not the empty array");

        // Every script of the prim was posted: one each, and the one with no
        // handler had its event dropped rather than run.
        Require(Posted(taps, email) == 3, "the prim was posted " + Posted(taps, email)
            + " email events, not one per script");
        Require(RanOf(driverTap, email) && RanOf(hearerTap, email),
            "a script that declares email did not run it");
        Require(!RanOf(silentTap, email) && DroppedOf(silentTap, email),
            "the script with no email handler "
                + (RanOf(silentTap, email) ? "ran" : "did not drop") + " the event");

        // The five values, per script: the line each handler said, which is the
        // recording's evidence that the parameters reached the LSL side.
        RequireSaid(h, "driver after");
        RequireSaid(h, "hearer ready");
        RequireSaid(h, "silent ready");
        RequireSaid(h, "driver email " + string.Join(" ", values));
        RequireSaid(h, "hearer email " + string.Join(" ", values));
        Require(!ScriptLines(h).Any(line => line.StartsWith("silent email", StringComparison.Ordinal)),
            "the script with no handler said an email line: [" + string.Join(",", ScriptLines(h)) + "]");

        RequireStates(h, driver, hearer, silent);

        var sb = new StringBuilder();
        Line(sb, "section mail");
        Line(sb, "said driver after");
        Line(sb, "said hearer ready");
        Line(sb, "said silent ready");
        Line(sb, "said driver email " + string.Join(" ", values));
        Line(sb, "said hearer email " + string.Join(" ", values));
        Line(sb, "asked " + asked.Length);
        Line(sb, "asked-object prim");
        Line(sb, "asked-sender " + TextOf(asked[0].Sender));
        Line(sb, "asked-subject " + TextOf(asked[0].Subject));
        Line(sb, "sends " + module.Sends);
        for (int i = 0; i < args.Length; i++)
            Line(sb, "arg " + i + " " + args[i].GetType().Name + " " + values[i]);
        Line(sb, "detect " + driverDetects[0].Length);
        Line(sb, "posted " + Posted(taps, email));
        Line(sb, "driver log " + string.Join(",", driverTap.Log));
        Line(sb, "hearer log " + string.Join(",", hearerTap.Log));
        Line(sb, "silent log " + string.Join(",", silentTap.Log));
        Line(sb, "driver queue " + driverTap.Queue().Count);
        Line(sb, "states " + States(h, driver, hearer, silent));
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The same three scripts with no module on the scene: the pin's
    /// `World.RequestModuleInterface<IEmailModule>()` null (LSLSystemAPI.cs
    /// 15456), which `llGetNextEmail` answers by returning at 15457 without
    /// posting. The driver still gets past the call and says its line.
    /// </summary>
    private static Section RunNoModuleSection(bool yengine)
    {
        using var run = MailRun.Start(yengine, withModule: false);
        SchedulerHarness h = run.H;
        // The taps first: the two scripts that make no call start before the
        // driver is rezzed, and a tap made after their `state_entry` would miss
        // it (RezThree).
        EventTap[] taps = TapsOf(h);
        (UUID driver, UUID hearer, UUID silent) = RezThree(h);
        EventTap driverTap = taps[0];
        var email = SupportedEventList.Events.EMAIL;

        if (!driverTap.PumpGroupUntil(taps,
                () => CountSaid(h, "driver after") == 1
                    && CountSaid(h, "hearer ready") == 1
                    && CountSaid(h, "silent ready") == 1,
                Cap))
        {
            throw new InvalidOperationException(
                "the module-less prim never finished: " + Diagnose(h, taps, new[] { driver, hearer, silent }));
        }
        driverTap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(800));

        Require(run.Module == null, "the section registered an email module");
        Require(h.Scene.RequestModuleInterface<IEmailModule>() == null,
            "the scene holds an email module");
        Require(Posted(taps, email) == 0,
            "the module-less prim was posted " + Posted(taps, email) + " email events");
        RequireSaid(h, "driver after");
        RequireSaid(h, "hearer ready");
        RequireSaid(h, "silent ready");
        RequireStates(h, driver, hearer, silent);

        var sb = new StringBuilder();
        Line(sb, "section no-module");
        Line(sb, "said driver after");
        Line(sb, "said hearer ready");
        Line(sb, "said silent ready");
        Line(sb, "posted " + Posted(taps, email));
        Line(sb, "driver log " + string.Join(",", driverTap.Log));
        Line(sb, "states " + States(h, driver, hearer, silent));
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A harness and the module on its scene as a pair that disposes together:
    /// the module is read back after the pump, so a section needs the object it
    /// registered rather than a lookup through the scene.
    /// </summary>
    private sealed class MailRun : IDisposable
    {
        private MailRun(SchedulerHarness h, RecordingEmailModule module)
        {
            H = h;
            Module = module;
        }

        public SchedulerHarness H { get; }

        /// <summary>The module on the scene, or null when the section registered none.</summary>
        public RecordingEmailModule Module { get; }

        public void Dispose() => H.Dispose();

        /// <summary>
        /// The harness both sections run on: the test scene, the chat module the
        /// scene setup needs, the chat throttle off as the service run's is
        /// (Service.cs 471-478), and the email module when the section asks for
        /// one — registered the way the pin's own suite registers its fake
        /// (CrossEngineEventsTests.cs 50).
        /// </summary>
        public static MailRun Start(bool yengine, bool withModule)
        {
            var h = new SchedulerHarness(
                cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"),
                withYEngine: yengine);
            try
            {
                RequireEngines(h, yengine);
                SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
                var module = withModule ? new RecordingEmailModule() : null;
                if (module != null) h.Scene.RegisterModuleInterface<IEmailModule>(module);
                return new MailRun(h, module);
            }
            catch
            {
                h.Dispose();
                throw;
            }
        }
    }

    /// <summary>
    /// The three scripts of the harness's own prim: the two that make no call
    /// rezzed and started first, the driver last.
    ///
    /// The driver's `llGetNextEmail` body runs on the engine's async delegate
    /// (`SyscallShim.cs` 2345-2357 into `RunAsync` 1086-1104), so its post can
    /// reach the prim while the other two scripts' loads are still in flight.
    /// The pin then signals the event completed and defers it to the finished
    /// load (`PhloxExecutionScheduler.cs` 1748-1757 into `InjectDeferredEvents`
    /// 3525-3532) and the handler runs it after all — so each of the two would
    /// record one completion that reads as a drop beside one run the tap never
    /// saw a second time, and the per-script log would say something the run did
    /// not do. Starting them first is what the pin's own suite does before it
    /// fires the command (`CrossEngineEventsTests.cs` `WaitStarted`, 62-64).
    /// </summary>
    private static (UUID Driver, UUID Hearer, UUID Silent) RezThree(SchedulerHarness h)
    {
        UUID hearer = h.RezScript(HearerLsl, UUID.Random(), HearerItem);
        UUID silent = h.RezScript(SilentLsl, UUID.Random(), SilentItem);
        if (!h.PumpUntil(() => CountSaid(h, "hearer ready") == 1 && CountSaid(h, "silent ready") == 1, Cap))
        {
            throw new InvalidOperationException(
                "the two scripts that make no call never started: " + string.Join(" | ", h.Said));
        }
        UUID driver = h.RezScript(DriverLsl, UUID.Random(), DriverItem);
        Require(
            driver == DriverItem && hearer == HearerItem && silent == SilentItem,
            "the rez did not take the three pinned item ids");
        return (driver, hearer, silent);
    }

    /// <summary>
    /// The three item ids of the run, pinned so that the taps can be made before
    /// any of the three is rezzed: a tap made afterwards never sees the
    /// completions that happened before it, and the two scripts that make no
    /// call run their `state_entry` while the run waits for them to start.
    /// </summary>
    private static readonly UUID DriverItem = new("00000000-0000-4000-8000-000000000271");
    private static readonly UUID HearerItem = new("00000000-0000-4000-8000-000000000272");
    private static readonly UUID SilentItem = new("00000000-0000-4000-8000-000000000273");

    /// <summary>One tap per script, in the order the sections name them.</summary>
    private static EventTap[] TapsOf(SchedulerHarness h)
        => new[] { new EventTap(h, DriverItem), new EventTap(h, HearerItem), new EventTap(h, SilentItem) };

    /// <summary>How many events of one type the group was posted, across every tap.</summary>
    private static int Posted(EventTap[] taps, SupportedEventList.Events type)
        => taps.Sum(t => t.Seen().Count(evt => evt.EventType == type));

    /// <summary>Whether one tap ran its event, as the tap's own completion log says.</summary>
    private static bool RanOf(EventTap tap, SupportedEventList.Events type)
        => tap.Dones.Any(d => d.Type == type && d.Ran);

    /// <summary>Whether one tap had its event dropped, the scheduler finding no handler.</summary>
    private static bool DroppedOf(EventTap tap, SupportedEventList.Events type)
        => tap.Dones.Any(d => d.Type == type && !d.Ran);

    /// <summary>
    /// The arguments one tap's completed event of a type carried, off the posted
    /// event itself rather than off what a script said about it.
    /// </summary>
    private static object[] ArgsOf(EventTap tap, SupportedEventList.Events type)
    {
        Done[] done = tap.Dones.Where(d => d.Type == type).ToArray();
        if (done.Length != 1)
        {
            throw new InvalidOperationException(
                "the tap completed " + done.Length + " " + type + " events, not one");
        }
        return done[0].Evt.Args ?? Array.Empty<object>();
    }

    /// <summary>
    /// One posted argument as text. The five are the module's own strings and its
    /// integer; anything else names its type, so a parameter that stopped being
    /// the type the pin posts cannot pass as one of the five.
    /// </summary>
    private static string ArgText(object arg) => arg switch
    {
        null => "(null)",
        string s => s,
        int i => i.ToString(CultureInfo.InvariantCulture),
        _ => arg.GetType().Name + ":" + arg,
    };

    /// <summary>
    /// Recorded text: hex when it is not empty, so an empty argument is visibly
    /// empty and a non-empty one is never mistaken for its own spelling.
    /// </summary>
    private static string TextOf(string text)
        => text.Length == 0 ? "(empty)" : Hex(Encoding.UTF8.GetBytes(text));

    private static void RequireSaid(SchedulerHarness h, string line)
        => Require(CountSaid(h, line) == 1,
            "the run said '" + line + "' " + CountSaid(h, line) + " times, not once");

    private static string States(SchedulerHarness h, UUID driver, UUID hearer, UUID silent)
        => h.RunStateOf(driver) + " " + h.RunStateOf(hearer) + " " + h.RunStateOf(silent);

    private static void RequireStates(SchedulerHarness h, UUID driver, UUID hearer, UUID silent)
        => Require(h.RunStateOf(driver) == "Waiting" && h.RunStateOf(hearer) == "Waiting"
                && h.RunStateOf(silent) == "Waiting",
            "the scripts ended " + States(h, driver, hearer, silent) + ", not Waiting");

    /// <summary>
    /// What each script of the prim looks like when the pump ran out: the
    /// harness's own diagnosis and the tap's pending list, side by side.
    /// </summary>
    private static string Diagnose(SchedulerHarness h, EventTap[] taps, UUID[] items)
        => string.Join(" | ", taps
            .Zip(items, (tap, item) => h.Diagnose(item) + " " + tap.PendingDump()));
}
