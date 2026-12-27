// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// reset-outside.txt: Q850's five runs of a reset that does not come from inside
// a drive. Every section raises the pin's queued route the way a viewer's reset
// packet does - PhloxEngine.ResetScript (2407-2411) into
// PhloxExecutionScheduler.ResetScript (785-790), applied by the next DoWork
// pass through ProcessResets (3019-3031) and ResetNow (841-902) - and then
// reads back the same facts reset.txt reads for the reset a script calls on
// itself: globals, the state, the start parameter the rez gave, the event
// queue, the timer and the fresh state_entry. The five sections are a script
// waiting, one with a full event queue, one asleep in the middle of a handler,
// one with a running timer and an open listen, and one its owner stopped.
// The engine clock is the pin's test seam, frozen and moved by hand, so a
// sleep and a timer wake are exact; reset-outside.lsl holds the two scripts.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ResetOutsideSet : RecordingSet
    {
        public override string Name => "reset-outside";

        public override string Record(string revision, bool yengine) => RunResetOutside(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("reset-outside.lsl", ResetOutsideLsl()) };
    }

    // ── A reset from outside a drive (P4.G12.12a0, Q850) ──────────────────────

    /// <summary>
    /// The two scripts the five sections drive. <c>busy</c> carries a global, a
    /// second state to change into, and a handler that sleeps, so one script
    /// serves the waiting, the full-queue, the mid-handler and the stopped
    /// sections; <c>ticking</c> arms its timer in a state the default state does
    /// not have, so a reset back to default leaves the timer's absence
    /// readable instead of re-armed.
    /// </summary>
    private static readonly (string Name, string Source)[] ResetOutsideScripts =
    {
        ("busy",
            "integer gCount;\n"
            + "default {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSay(0, \"entry g \" + (string)gCount);\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:set\") {\n"
            + "            gCount = 42;\n"
            + "            llSay(0, \"set 42\");\n"
            + "        } else if (m == \"d:state\") {\n"
            + "            state other;\n"
            + "        } else if (m == \"d:busy\") {\n"
            + "            llSay(0, \"busy\");\n"
            + "            llSleep(30.0);\n"
            + "            llSay(0, \"awake\");\n"
            + "        }\n"
            + "    }\n"
            + "    touch_start(integer n) {\n"
            + "        llSay(0, \"touched\");\n"
            + "    }\n"
            + "}\n"
            + "state other {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"other g \" + (string)gCount);\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:busy\") {\n"
            + "            llSay(0, \"busy\");\n"
            + "            llSleep(30.0);\n"
            + "            llSay(0, \"awake\");\n"
            + "        }\n"
            + "    }\n"
            + "}\n"),
        ("ticking",
            "integer gCount;\n"
            + "default {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSay(0, \"entry g \" + (string)gCount);\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:set\") {\n"
            + "            gCount = 42;\n"
            + "            llSay(0, \"set 42\");\n"
            + "        } else if (m == \"d:timer\") {\n"
            + "            state ticking;\n"
            + "        }\n"
            + "    }\n"
            + "    touch_start(integer n) {\n"
            + "        llSay(0, \"touched\");\n"
            + "    }\n"
            + "}\n"
            + "state ticking {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSetTimerEvent(0.2);\n"
            + "        llSay(0, \"ticking g \" + (string)gCount);\n"
            + "    }\n"
            + "    timer() {\n"
            + "        llSay(0, \"tick\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:set\") {\n"
            + "            gCount = 42;\n"
            + "            llSay(0, \"set 42\");\n"
            + "        }\n"
            + "    }\n"
            + "}\n"),
    };

    /// <summary>
    /// Q850's recording. Five sections, each its own harness as
    /// <c>reset.txt</c>'s are, each raising the queued route with
    /// <c>PhloxEngine.ResetScript</c> rather than the in-call
    /// <c>PhloxEngine.ApiResetScript</c> an <c>llResetScript</c> reaches, and
    /// each asserting what the row names before it records what the engine did.
    /// The clock is frozen for the whole run, so a reset that must cancel a
    /// sleep does so with no clock movement left to wake it.
    /// </summary>
    private static string RunResetOutside(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            var sections = new (string Engine, string Body)[]
            {
                ResetOutsideIdle(yengine),
                ResetOutsideFullQueue(yengine),
                ResetOutsideMidHandler(yengine),
                ResetOutsideTimerListen(yengine, ref now),
                ResetOutsideStopped(yengine),
            };
            string engine = sections[0].Engine;
            foreach (var section in sections)
                Require(section.Engine == engine, "the reset-outside sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the reset-outside run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in ResetOutsideScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (var section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>reset-outside.lsl: the two scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string ResetOutsideLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in ResetOutsideScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// Rez the way <c>SchedulerHarness.RezScript(source, assetId, itemId, running)</c> does
    /// (245-267) with the start parameter given instead of the 0 it hardcodes: a rez
    /// is the only place <c>StartParameter</c> is set
    /// (<c>PhloxExecutionScheduler.cs</c> 368, <c>(freshStart || req.PostOnRez) ? req.StartParam : 0</c>),
    /// so a recording that cannot make it non-zero cannot show the reset zeroing it. The
    /// running flag is the viewer's checkbox as given; <c>false</c> is the owner-stopped section.
    /// </summary>
    private static UUID ResetOutsideRez(SchedulerHarness h, string source, bool running, int startParam)
    {
        var item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, h.Prim, UUID.Random(), UUID.Random(), "resetoutside" + ++ResetOutsideSeq, source);
        item.ScriptRunning = running;
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance)!;
        rez.Invoke(h.Engine, new object[] { h.Prim.LocalId, item.ItemID, source, startParam, false, h.Engine.Name, 0 });
        return item.ItemID;
    }

    private static int ResetOutsideSeq;

    /// <summary>The start parameter the engine holds for this script right now.</summary>
    private static int ResetOutsideStart(SchedulerHarness h, UUID item)
        => ((RuntimeState)h.StateOf(item)).StartParameter;

    /// <summary>How many <c>state_entry</c> handlers the tap has seen run, in order.</summary>
    private static int ResetOutsideEntries(EventTap tap)
        => tap.Log.ToArray().Count(e => e == "STATE_ENTRY ran");

    /// <summary>
    /// The script's next wake against the frozen clock, 0 when it has none. The
    /// subtraction is guarded because <c>RuntimeState.Reset</c> puts
    /// <c>NextWakeup</c> to 0 and an unsigned difference would wrap.
    /// </summary>
    private static ulong ResetOutsideWake(RuntimeState state)
    {
        ulong now = InWorldz.Phlox.Util.Clock.Now;
        return state.NextWakeup > now ? state.NextWakeup - now : 0UL;
    }

    /// <summary>
    /// The readings the recording compares across a reset, under one label: the
    /// run state, the event queue's depth, the timer handles and the script's
    /// timer interval, the open listens, the start parameter the rez gave, the
    /// count of <c>state_entry</c> handlers run so far and the next wake against
    /// the frozen clock. Taken the same way before and after, so a line that did
    /// not move is visible. The scheduler's own status line is not read here — it
    /// carries the same run state and queued depth under six more fields the
    /// outside reset never moves, and the stopped section reads the two enabled
    /// flags it is the only section that needs.
    ///
    /// <paramref name="skipWake"/> drops the wake line, and the timer section is
    /// the only one that does: <c>RuntimeState.NextWakeup</c> is the script's own
    /// sleep wake and reads 0 while a timer is armed, the timer's wake living in
    /// the scheduler's notifications, where Ferroan's one sleep heap puts it — so
    /// <c>SessionState.wake</c> reads the armed timer's 200 ms and the two engines
    /// are reading different heaps. That section's timer readings and its two tick
    /// counts carry the timer; the wake line carries the four sections whose only
    /// wake is a sleep, where both engines read the same 30000 and then 0.
    /// </summary>
    private static void ResetOutsideRead(StringBuilder sb, string label, SchedulerHarness h, EventTap tap, UUID item, bool skipWake = false)
    {
        var state = (RuntimeState)h.StateOf(item);
        Line(sb, label + " runstate " + h.RunStateOf(item));
        Line(sb, label + " queued " + tap.Queue().Count);
        Line(sb, label + " timers " + TimerHandles(ExeScheduler(h)));
        Line(sb, label + " timer-interval " + state.TimerInterval);
        Line(sb, label + " listens " + h.Engine.ListenManager.ListenCount);
        Line(sb, label + " start-param " + state.StartParameter);
        Line(sb, label + " entries " + ResetOutsideEntries(tap));
        if (!skipWake) Line(sb, label + " wake " + ResetOutsideWake(state));
    }

    /// <summary>
    /// The event trace and the says, in order, as every section ends with. A run of
    /// one identical event collapses to `<event> x<n>`: the full-queue section's
    /// sixty-four cleared touches are one fact about the clear, and sixty-four
    /// identical lines would bury the four that are not.
    /// </summary>
    private static void ResetOutsideTrace(StringBuilder sb, SchedulerHarness h, EventTap tap)
    {
        string[] log = tap.Log.ToArray();
        for (int i = 0; i < log.Length; )
        {
            int run = 1;
            while (i + run < log.Length && log[i + run] == log[i]) run++;
            Line(sb, run == 1 ? "event " + log[i] : "event " + log[i] + " x" + run);
            i += run;
        }
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
    }

    /// <summary>
    /// A script waiting: nothing queued, no sleep, no timer, and a global set to 42
    /// in a state that is not the default one. The reset from outside puts the
    /// globals back, brings the state back to the default one and runs its fresh
    /// <c>state_entry</c>, and zeroes the start parameter the rez gave (438).
    /// </summary>
    private static (string Engine, string Body) ResetOutsideIdle(bool yengine)
    {
        using var h = ResetHarness(yengine);
        UUID item = ResetOutsideRez(h, ResetOutsideScripts[0].Source, running: true, startParam: 42);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the idle script never started: " + h.Diagnose(item));
        Require(ResetOutsideStart(h, item) == 42,
            "the idle script holds start parameter " + ResetOutsideStart(h, item) + ", not 42");

        Drive(h, "d:set");
        if (!tap.PumpUntil(() => CountSaid(h, "set 42") == 1, Cap))
            throw new InvalidOperationException("the global was never set: " + h.Diagnose(item));
        Drive(h, "d:state");
        if (!tap.PumpUntil(() => CountSaid(h, "other g 42") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the state change never finished: " + h.Diagnose(item));

        var before = new StringBuilder();
        ResetOutsideRead(before, "before", h, tap, item);
        // The state change above already posted one state_entry of its own, so the
        // fresh one the reset posts is one more than the count the script has run.
        int entries = ResetOutsideEntries(tap);

        h.Engine.ResetScript(item);   // the queued route, PhloxEngine.cs 2407-2411
        if (!tap.PumpUntil(() => ResetOutsideEntries(tap) == entries + 1, Cap))
            throw new InvalidOperationException(
                "the outside reset never ran a fresh state_entry: " + h.Diagnose(item));

        Require(ResetOutsideStart(h, item) == 0,
            "the start parameter survived the outside reset: " + ResetOutsideStart(h, item));
        Require(ResetSleeps(h, item) == 0, "the outside reset was throttled");
        Require(CountSaid(h, "touched") == 0, "a touch ran after the outside reset");
        Require(h.Engine.ListenManager.ListenCount == 1,
            "the fresh state_entry did not re-arm the listen: " + h.Engine.ListenManager.ListenCount);
        string[] said = ScriptLines(h);
        Require(said.SequenceEqual(new[] { "entry g 0", "set 42", "other g 42", "entry g 0" }),
            "the idle reset said [" + string.Join(",", said) + "]");

        var sb = new StringBuilder();
        Line(sb, "section idle");
        Line(sb, "route queued");
        sb.Append(before);
        ResetOutsideRead(sb, "after", h, tap, item);
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        ResetOutsideTrace(sb, h, tap);
        return (h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A full event queue: 64 <c>touch_start</c> posts, the scheduler's own
    /// <c>MAX_EVENT_QUEUE_DEPTH</c> of 64 (PhloxExecutionScheduler.cs 75 defines it,
    /// 1828 compares against it), waiting behind a handler that sleeps. The reset
    /// empties the queue with all 64 and runs none of them
    /// (<c>DropPendingEventsLocked</c>, 876-878), and the fresh
    /// <c>state_entry</c> is the default one, so the global is back at its default.
    /// </summary>
    private static (string Engine, string Body) ResetOutsideFullQueue(bool yengine)
    {
        using var h = ResetHarness(yengine);
        UUID item = ResetOutsideRez(h, ResetOutsideScripts[0].Source, running: true, startParam: 42);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the queued script never started: " + h.Diagnose(item));
        Drive(h, "d:set");
        if (!tap.PumpUntil(() => CountSaid(h, "set 42") == 1, Cap))
            throw new InvalidOperationException("the global was never set: " + h.Diagnose(item));
        Drive(h, "d:busy");
        if (!tap.PumpUntil(() => CountSaid(h, "busy") == 1 && h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the busy handler never slept: " + h.Diagnose(item));

        for (int i = 0; i < 64; i++)
            exe.PostEvent(item, new PostedEvent
            {
                EventType = SupportedEventList.Events.TOUCH_START,
                Args = new object[] { 1 },
            });
        if (!tap.PumpUntil(() => tap.Queue().Count == 64, Cap))
            throw new InvalidOperationException("the queue never filled: " + h.Diagnose(item));

        var before = new StringBuilder();
        ResetOutsideRead(before, "before", h, tap, item);
        int entries = ResetOutsideEntries(tap);

        h.Engine.ResetScript(item);
        if (!tap.PumpUntil(() => ResetOutsideEntries(tap) == entries + 1 && tap.Queue().Count == 0, Cap))
            throw new InvalidOperationException(
                "the outside reset never cleared the queue: " + h.Diagnose(item));

        Require(CountSaid(h, "touched") == 0, "a queued touch ran after the reset");
        Require(CountSaid(h, "awake") == 0, "the sleeping handler woke after the reset");
        Require(ResetSleeps(h, item) == 0, "the outside reset was throttled");
        Require(ResetOutsideStart(h, item) == 0,
            "the start parameter survived the outside reset: " + ResetOutsideStart(h, item));

        var sb = new StringBuilder();
        Line(sb, "section full-queue");
        Line(sb, "route queued");
        sb.Append(before);
        Line(sb, "cleared " + (64 - tap.Queue().Count));
        ResetOutsideRead(sb, "after", h, tap, item);
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        ResetOutsideTrace(sb, h, tap);
        return (h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A session asleep in the middle of a handler: the reset destroys the frame the
    /// handler was called in, which is what
    /// <c>RuntimeState.Reset</c>'s <c>RunningEvent = null</c> (429) and
    /// <c>NextWakeup = 0</c> do, and what <c>ResetNow</c> 896-899 then does with the
    /// script - it is not Sleeping any more, so it goes to the run queue rather than
    /// to the sleep heap. The clock does not move for the wake, so the fresh
    /// <c>state_entry</c> running at all is the proof the sleep was cancelled.
    /// </summary>
    private static (string Engine, string Body) ResetOutsideMidHandler(bool yengine)
    {
        using var h = ResetHarness(yengine);
        UUID item = ResetOutsideRez(h, ResetOutsideScripts[0].Source, running: true, startParam: 42);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the mid-handler script never started: " + h.Diagnose(item));
        Drive(h, "d:set");
        if (!tap.PumpUntil(() => CountSaid(h, "set 42") == 1, Cap))
            throw new InvalidOperationException("the global was never set: " + h.Diagnose(item));
        Drive(h, "d:busy");
        if (!tap.PumpUntil(() => CountSaid(h, "busy") == 1 && h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the busy handler never slept: " + h.Diagnose(item));

        var before = new StringBuilder();
        ResetOutsideRead(before, "before", h, tap, item);
        var state = (RuntimeState)h.StateOf(item);
        Require(ResetOutsideWake(state) == 30_000,
            "the sleeping handler's wake is " + ResetOutsideWake(state) + " ms, not 30000");
        Require(state.EventQueue.Count == 0, "the mid-handler script had events waiting on it");
        int entries = ResetOutsideEntries(tap);

        h.Engine.ResetScript(item);
        if (!tap.PumpUntil(() => ResetOutsideEntries(tap) == entries + 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the reset never ran the fresh state_entry over the cancelled sleep: " + h.Diagnose(item));

        Require(ResetOutsideWake((RuntimeState)h.StateOf(item)) == 0,
            "a wake survived the reset: " + ResetOutsideWake((RuntimeState)h.StateOf(item)));
        Require(CountSaid(h, "awake") == 0, "the handler the reset destroyed woke anyway");
        Require(ResetSleeps(h, item) == 0, "the outside reset was throttled");
        string[] said = ScriptLines(h);
        Require(said.SequenceEqual(new[] { "entry g 0", "set 42", "busy", "entry g 0" }),
            "the mid-handler reset said [" + string.Join(",", said) + "]");

        var sb = new StringBuilder();
        Line(sb, "section mid-handler");
        Line(sb, "route queued");
        sb.Append(before);
        ResetOutsideRead(sb, "after", h, tap, item);
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        ResetOutsideTrace(sb, h, tap);
        return (h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A running timer and an open listen. The timer is armed in a state the default
    /// one does not have, so after the reset the reading is the timer's absence and
    /// not a fresh arm: <c>UnregisterFromNotifications</c> (849) takes the handle off
    /// the heap and <c>RuntimeState.Reset</c> zeroes <c>TimerInterval</c>. One 250 ms
    /// step of the hand-moved clock is exactly one 0.2 s tick before the reset, and no
    /// tick at all after it.
    /// </summary>
    private static (string Engine, string Body) ResetOutsideTimerListen(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = ResetOutsideRez(h, ResetOutsideScripts[1].Source, running: true, startParam: 42);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the timer script never started: " + h.Diagnose(item));
        Drive(h, "d:set");
        if (!tap.PumpUntil(() => CountSaid(h, "set 42") == 1, Cap))
            throw new InvalidOperationException("the global was never set: " + h.Diagnose(item));
        Drive(h, "d:timer");
        if (!tap.PumpUntil(() => CountSaid(h, "ticking g 42") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the state with the timer never ran: " + h.Diagnose(item));
        Require(TimerHandles(ExeScheduler(h)) == 1, "the state with the timer armed "
            + TimerHandles(ExeScheduler(h)) + " handles");

        now += 250;
        if (!tap.PumpUntil(() => CountSaid(h, "tick") >= 1, Cap))
            throw new InvalidOperationException("the armed timer never ticked: " + h.Diagnose(item));
        Require(CountSaid(h, "tick") == 1, "one 250 ms step ticked " + CountSaid(h, "tick") + " times");
        int ticks_before = CountSaid(h, "tick");

        var before = new StringBuilder();
        ResetOutsideRead(before, "before", h, tap, item, skipWake: true);
        Require(((RuntimeState)h.StateOf(item)).TimerInterval == 200,
            "the armed timer's interval is " + ((RuntimeState)h.StateOf(item)).TimerInterval + ", not 200");
        // The state change into `ticking` ran a state_entry of its own, so the fresh
        // one the reset posts is one more than the count the script has run.
        int entries = ResetOutsideEntries(tap);

        h.Engine.ResetScript(item);
        if (!tap.PumpUntil(() => ResetOutsideEntries(tap) == entries + 1, Cap))
            throw new InvalidOperationException(
                "the outside reset never ran a fresh state_entry: " + h.Diagnose(item));

        Require(TimerHandles(ExeScheduler(h)) == 0, "the timer survived the outside reset");
        Require(((RuntimeState)h.StateOf(item)).TimerInterval == 0,
            "the timer interval survived the outside reset");
        Require(h.Engine.ListenManager.ListenCount == 1,
            "the fresh state_entry did not re-arm the listen: " + h.Engine.ListenManager.ListenCount);
        now += 1000;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(CountSaid(h, "tick") == 1, "the timer ticked " + CountSaid(h, "tick") + " times after the reset");
        Require(ResetSleeps(h, item) == 0, "the outside reset was throttled");

        var sb = new StringBuilder();
        Line(sb, "section timer-listen");
        Line(sb, "route queued");
        Line(sb, "ticks before reset " + ticks_before);
        sb.Append(before);
        ResetOutsideRead(sb, "after", h, tap, item, skipWake: true);
        Line(sb, "ticks after 1000 ms " + CountSaid(h, "tick"));
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        ResetOutsideTrace(sb, h, tap);
        return (h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A script its owner stopped: rezzed with the item's Running flag off, which
    /// <c>PhloxExecutionScheduler</c>'s fresh-start arm (395-405) loads and holds -
    /// <c>GeneralEnable = false</c>, the item added to <c>m_HeldFresh</c>, no
    /// <c>state_entry</c> posted and the script left off the run queue. The reset
    /// of a stopped script is <c>ResetNow</c>'s <c>wasStopped</c> arm (857-890):
    /// <c>GeneralEnable</c> goes back false after <c>script.Reset()</c> turned it on,
    /// the fresh <c>state_entry</c> is queued on the script's own queue rather than
    /// posted (884), the reset state is saved (890), and the script is not put on the
    /// run queue because <c>Enabled</c> is false (892). It is reset and stays stopped.
    /// </summary>
    private static (string Engine, string Body) ResetOutsideStopped(bool yengine)
    {
        using var h = ResetHarness(yengine);
        UUID item = ResetOutsideRez(h, ResetOutsideScripts[0].Source, running: false, startParam: 42);
        var tap = new EventTap(h, item);
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(ScriptLines(h).Length == 0, "a stopped script said " + ScriptLines(h).Length + " lines before its reset");
        Require(ResetOutsideEntries(tap) == 0, "a stopped script ran state_entry before its reset");
        Require(!h.IsOnRunQueue(item), "a stopped script was put on the run queue at its rez");
        Require(ResetOutsideStart(h, item) == 42,
            "the stopped script holds start parameter " + ResetOutsideStart(h, item) + ", not 42");
        Require(!((RuntimeState)h.StateOf(item)).GeneralEnable, "the stopped script is not held stopped");

        var before = new StringBuilder();
        ResetOutsideRead(before, "before", h, tap, item);
        var stopped = (RuntimeState)h.StateOf(item);
        Line(before, "general-enable before " + stopped.GeneralEnable);
        Line(before, "enabled before " + stopped.Enabled);

        h.Engine.ResetScript(item);
        if (!tap.PumpUntil(() => tap.Queue().Count == 1, Cap))
            throw new InvalidOperationException(
                "the stopped script's reset never queued its state_entry: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(300));

        Require(ScriptLines(h).Length == 0, "a stopped script ran its state_entry after its reset");
        Require(!h.IsOnRunQueue(item), "the reset put a stopped script on the run queue");
        Require(!((RuntimeState)h.StateOf(item)).GeneralEnable, "the reset started a stopped script");
        Require(ResetOutsideStart(h, item) == 0,
            "the start parameter survived the outside reset: " + ResetOutsideStart(h, item));
        Require(TimerHandles(ExeScheduler(h)) == 0, "the stopped script holds a timer handle");
        Require(ResetSleeps(h, item) == 0, "the outside reset was throttled");

        var sb = new StringBuilder();
        Line(sb, "section stopped");
        Line(sb, "route queued");
        sb.Append(before);
        ResetOutsideRead(sb, "after", h, tap, item);
        var reset = (RuntimeState)h.StateOf(item);
        Line(sb, "general-enable after " + reset.GeneralEnable);
        Line(sb, "enabled after " + reset.Enabled);
        Line(sb, "queued-on-own-queue " + reset.EventQueue.Count);
        Line(sb, "run-queue " + h.IsOnRunQueue(item));
        Line(sb, "reset-sleeps " + ResetSleeps(h, item));
        ResetOutsideTrace(sb, h, tap);
        return (h.Engine.Name, sb.ToString());
    }
}