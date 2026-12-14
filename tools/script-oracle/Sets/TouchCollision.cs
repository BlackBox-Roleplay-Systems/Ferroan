// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// touchcollision.txt: P4.19m's five runs on the same frozen clock: one touch event from the
// region's grab path, a grab update folded onto the touch repeat already waiting, a repeated
// touch held for its interval and stopped by touch_end, an event dropped when the script has
// no handler, and a land collision with an empty detect array. touchcollision.lsl holds the
// six scripts behind the same marker lines. Each event line carries the detect records and the
// arguments the engine posted with it.
// The Rust compare in
// crates/ferroan-scripting/src/touchcollision.rs replays the five
// sections on the Ferroan engine and reads the same lines back.

using DetectParams = OpenSim.Region.ScriptEngine.Shared.DetectParams;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class TouchCollisionSet : RecordingSet
    {
        public override string Name => "touchcollision";

        public override string Record(string revision, bool yengine) =>
            RunTouchCollision(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("touchcollision.lsl", TouchLsl()) };
    }

    // ── Touch and collision (P4.19m) ──────────────────────────────────────────

    // The avatar that grabs the prim, as SceneHelpers.GenerateAgentData names it:
    // "testfirstname testlastname". Its detect record carries the key, name, type
    // and position BuildTouchDetectParams fills from the scene presence. The two
    // names carry the set's prefix: the shared `Program` partial class already
    // defines `ToucherId` and `ToucherAt` in Detect.cs (Q432), and a second
    // definition is a CS0102 — the collision arrived on main's tip with this
    // set's merge, which `cargo xtask check` cannot see (it does not build the
    // oracle), and Q482's oracle run repairs it here. The rename touches no
    // recorded byte: both names are compile-time identifiers and the recording's
    // `toucher` lines carry the values below.
    private static readonly UUID CollisionToucherId = new("00000000-0000-0000-0000-000000005555");
    private static readonly Vector3 CollisionToucherAt = new(12.5f, 50f, 23f);

    // The grab update's offset, and the collider the collision sections post: a
    // detected object that is not in the scene, so the engine keeps what physics
    // saw (PhloxEngine.FilteredColliders' FromDetectedObject path).
    private static readonly Vector3 FoldOffset = new(1.5f, -2.5f, 3.5f);
    private static readonly UUID ColliderId = new("00000000-0000-0000-0000-000000006666");
    private static readonly Vector3 ColliderAt = new(1f, 2f, 3f);
    private const string ColliderName = "box";

    // The six scripts the touch run drives, in order. Each is compiled on its own;
    // touchcollision.lsl holds them one after another behind a "// == <name> ==" marker line.
    private static readonly (string Name, string Source)[] TouchScripts =
    {
        ("touch",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llSay(0, \"tstart \" + (string)n);\n    }\n"
            + "}\n"),
        ("fold",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llSay(0, \"tstart\");\n    }\n"
            + "    touch(integer n) {\n        llSay(0, \"touch\");\n    }\n"
            + "}\n"),
        ("repeat",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    touch_start(integer n) {\n        llSay(0, \"tstart\");\n    }\n"
            + "    touch(integer n) {\n        llSay(0, \"touch\");\n    }\n"
            + "    touch_end(integer n) {\n        llSay(0, \"tend\");\n    }\n"
            + "}\n"),
        ("collide",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    collision_start(integer n) {\n        llSay(0, \"collide \" + (string)n);\n    }\n"
            + "}\n"),
        ("idle",
            "default {\n"
            + "    state_entry() {\n    }\n"
            + "}\n"),
        ("land",
            "default {\n"
            + "    state_entry() {\n        llSay(0, \"entry\");\n    }\n"
            + "    land_collision(vector pos) {\n        llSay(0, \"land\");\n    }\n"
            + "}\n"),
    };

    // ── Touch and collision (P4.19m) ──────────────────────────────────────────

    /// <summary>
    /// P4.19m's recording. The engine clock is the pin's test seam (Clock.SetSourceForTesting),
    /// frozen and moved by hand as the reset run's is, so the touch repeat's 100 ms interval
    /// (PhloxExecutionScheduler.TOUCH_INTERVAL) is exact and the run is reproducible. Each
    /// section is its own harness, as the default, flood and reset runs are, and the chat
    /// throttle is off so a frozen clock cannot deadlock a throttled say's sleep. The touch
    /// sections drive the region's real grab path (Scene.ProcessObjectGrab and friends, what
    /// client.OnGrabObject and OnGrabUpdate are wired to) and the scene's real collision
    /// triggers (EventManager.TriggerScriptCollidingStart and TriggerScriptLandColliding, the
    /// calls SceneObjectPart's physics path makes); the harness has no physics, so those two
    /// triggers stand in for it. Every section asserts the behavior the row names before it
    /// records what the engine did.
    /// </summary>
    private static string RunTouchCollision(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunTouchSection(yengine, ref now),
                RunFoldSection(yengine, ref now),
                RunRepeatSection(yengine, ref now),
                RunNoHandlerSection(yengine, ref now),
                RunLandSection(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the touch sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the touch run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in TouchScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>touchcollision.lsl: the six scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string TouchLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in TouchScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// One touch event (PhloxEngine.OnObjectGrab): the region's grab path raises the engine's
    /// subscription, which posts touch_start with the toucher's detect record to the scripts of
    /// the touched prim. The script has no touch() handler, so nothing repeats: the recording
    /// holds exactly one TOUCH_START, ran, with one detect record carrying the toucher's key,
    /// name, type and position, a zero grab and the touched prim's link number. The frozen clock
    /// moves past the repeat's interval before the trace is read, so the section also controls
    /// for an implementation that arms a repeat for a handler-less script: its wake fires at the
    /// interval and the trace would carry the TOUCH it posted, ran or dropped.
    /// </summary>
    private static Section RunTouchSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID item = h.RezScript(TouchScripts[0].Source);
        var tap = new EventTap(h, item);
        TestClient client = Toucher(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the touch script never started: " + h.Diagnose(item));

        Grab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tstart 1") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the touch never ran: " + h.Diagnose(item));
        now += 100;   // the repeat's interval, elapsed: a script without a touch() handler arms no repeat, so nothing comes
        tap.PumpFor(TimeSpan.FromMilliseconds(300));   // a window for anything that should not come, inside and past the interval

        string[] log = tap.Log.ToArray();
        Require(log.SequenceEqual(new[] { "STATE_ENTRY ran", "TOUCH_START ran" }),
            "the touch trace is not one state_entry and one touch_start: " + string.Join(",", log));
        Require(ScriptLines(h).SequenceEqual(new[] { "entry", "tstart 1" }),
            "the touch said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tap.Queue().Count == 0, "the touch script's queue is not empty");
        Done start = tap.Dones.Single(d => d.Type == SupportedEventList.Events.TOUCH_START);
        Require(start.Evt.Args is { Length: 1 } && start.Evt.Args[0] is 1,
            "touch_start was posted with arguments [" + string.Join(",", start.Evt.Args ?? Array.Empty<object>()) + "]");
        DetectVariables[] vars = start.Evt.DetectVars ?? Array.Empty<DetectVariables>();
        Require(vars.Length == 1, "touch_start carries " + vars.Length + " detect records, not one");
        Require(vars[0].Key == CollisionToucherId.ToString(), "touch_start detected " + vars[0].Key + ", not the toucher");
        Require(vars[0].Name == client.Name, "touch_start detected the name [" + vars[0].Name + "]");
        Require(vars[0].Type == DetectParams.AGENT, "touch_start detected type " + vars[0].Type);
        Require(SamePoint(vars[0].Pos, CollisionToucherAt), "touch_start detected the position " + V(vars[0].Pos));
        Require(IsZero(vars[0].Grab), "touch_start detected the grab " + V(vars[0].Grab) + ", not a zero offset");
        Require(vars[0].LinkNumber == h.Prim.LinkNum, "touch_start detected link " + vars[0].LinkNumber);

        var sb = new StringBuilder();
        Line(sb, "section touch");
        Line(sb, "toucher " + CollisionToucherId + " at " + V(CollisionToucherAt));
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A grab update folded onto the touch repeat already waiting (PhloxExecutionScheduler
    /// .FoldGrabUpdate, called from ProcessEventQueue): touch_start arms the 100 ms touch()
    /// repeat, the first repeat runs with the touch's own (zero) offset, and a grab update with
    /// a new offset then completes without becoming an event — FoldGrabUpdate takes its detect
    /// data for the next repeat, which runs 100 ms later carrying it. A wrong implementation
    /// that queued or ran the grab update would show an extra TOUCH event or say; one that took
    /// the data but not the re-arm discipline would move the second repeat.
    /// </summary>
    private static Section RunFoldSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID item = h.RezScript(TouchScripts[1].Source);
        var tap = new EventTap(h, item);
        TestClient client = Toucher(h);
        Require(h.Prim.AbsolutePosition == Vector3.Zero,
            "the touch prim is at " + h.Prim.AbsolutePosition + ", not the origin the offset arithmetic assumes");
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the fold script never started: " + h.Diagnose(item));

        Grab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tstart") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the fold script's touch_start never ran: " + h.Diagnose(item));

        now += 100;   // the first repeat, with the touch's own zero offset
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the first repeat never ran: " + h.Diagnose(item));

        GrabUpdate(h, client, FoldOffset);   // folded onto the repeat waiting for +200
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => tap.Dones.Count(d => d.Type == SupportedEventList.Events.TOUCH && !d.Ran) == 1, Cap))
            throw new InvalidOperationException("the grab update neither folded nor ran: " + h.Diagnose(item));
        Require(tap.Queue().Count == 0, "the folded grab update was queued, not folded");
        Require(CountSaid(h, "touch") == 1, "the folded grab update ran a handler");

        now += 100;   // the second repeat, carrying the folded offset
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 2 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the second repeat never ran: " + h.Diagnose(item));

        Done[] touches = tap.Dones.Where(d => d.Type == SupportedEventList.Events.TOUCH).ToArray();
        Require(touches.Length == 3 && touches[0].Ran && !touches[1].Ran && touches[2].Ran,
            "the touch trace is not repeat, folded grab update, repeat: " + string.Join(",", tap.Log));
        Require(IsZero(GrabOf(touches[0])), "the first repeat carried the grab " + V(GrabOf(touches[0])));
        Require(SamePoint(GrabOf(touches[1]), FoldOffset), "the folded grab update carried " + V(GrabOf(touches[1])));
        Require(SamePoint(GrabOf(touches[2]), FoldOffset),
            "the second repeat carried " + V(GrabOf(touches[2])) + ", not the folded offset");
        Require(ScriptLines(h).SequenceEqual(new[] { "entry", "tstart", "touch", "touch" }),
            "the fold said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tap.Queue().Count == 0, "the fold script's queue is not empty");

        var sb = new StringBuilder();
        Line(sb, "section fold");
        Line(sb, "toucher " + CollisionToucherId + " at " + V(CollisionToucherAt));
        Line(sb, "grab-offset " + V(FoldOffset));
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "folded 1");
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The repeated touch held for its interval (PhloxExecutionScheduler.CheckAndResetTouchWait
    /// and ResetTouchInterval): with the clock frozen, a held touch repeats once per 100 ms —
    /// nothing at 99 ms, one repeat at 100, still one at 199, two at 200 — and touch_end stops
    /// it (ProcessObjectDeGrab routes on the touch_end flag a touch() script advertises, and the
    /// scheduler clears TouchActive and takes the wake off the heap), so nothing repeats at 400.
    /// </summary>
    private static Section RunRepeatSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID item = h.RezScript(TouchScripts[2].Source);
        var tap = new EventTap(h, item);
        TestClient client = Toucher(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the repeat script never started: " + h.Diagnose(item));

        Grab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tstart") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the repeat script's touch_start never ran: " + h.Diagnose(item));

        now += 99;
        tap.PumpFor(TimeSpan.FromMilliseconds(150));
        Require(CountSaid(h, "touch") == 0 && !tap.Dones.Any(d => d.Type == SupportedEventList.Events.TOUCH),
            "the repeat ran inside its 100 ms interval");

        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the first repeat never ran at the interval");

        now += 99;
        tap.PumpFor(TimeSpan.FromMilliseconds(150));
        Require(CountSaid(h, "touch") == 1, "the repeat ran twice inside one interval");

        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "touch") == 2 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the second repeat never ran at the next interval");

        DeGrab(h, client);
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "tend") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("touch_end never ran: " + h.Diagnose(item));

        now += 200;
        tap.PumpFor(TimeSpan.FromMilliseconds(200));
        Require(CountSaid(h, "touch") == 2 && CountSaid(h, "tend") == 1,
            "the repeat outlived the touch: " + CountSaid(h, "touch") + " repeats");

        Require(tap.Log.SequenceEqual(new[]
            {
                "STATE_ENTRY ran", "TOUCH_START ran", "TOUCH ran", "TOUCH ran", "TOUCH_END ran",
            }),
            "the repeat trace is wrong: " + string.Join(",", tap.Log));
        Require(tap.Queue().Count == 0, "the repeat script's queue is not empty");

        var sb = new StringBuilder();
        Line(sb, "section repeat");
        Line(sb, "toucher " + CollisionToucherId + " at " + V(CollisionToucherAt));
        Line(sb, "touches at 99 0");
        Line(sb, "touches at 100 1");
        Line(sb, "touches at 199 1");
        Line(sb, "touches at 200 2");
        Line(sb, "touches after end 2");
        Line(sb, "touches at 400 2");
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The dropped event when there is no handler (PhloxExecutionScheduler.ProcessEventQueue:
    /// FindEventHandler null signals the event completed and drops it). The collision trigger is
    /// the one SceneObjectPart's physics path raises for a prim that advertises collision_start;
    /// the prim here holds two scripts, one with the handler and one without, so the drop is the
    /// real region's: the post reaches every script in the prim and only the handler-less one
    /// drops it. The detect record both were posted with is the same, and the handler-less
    /// script's queue stays empty.
    /// </summary>
    private static Section RunNoHandlerSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        UUID handled = h.RezScript(TouchScripts[3].Source);
        var tapHandled = new EventTap(h, handled);
        if (!tapHandled.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(handled) == "Waiting", Cap))
            throw new InvalidOperationException("the collide script never started: " + h.Diagnose(handled));
        UUID idle = h.RezScript(TouchScripts[4].Source);
        var tapIdle = new EventTap(h, idle);
        if (!tapIdle.PumpUntil(() => h.RunStateOf(idle) == "Waiting" && tapIdle.Finished(SupportedEventList.Events.STATE_ENTRY), Cap))
            throw new InvalidOperationException("the idle script never finished its state_entry: " + h.Diagnose(idle));

        h.Scene.EventManager.TriggerScriptCollidingStart(h.Prim.LocalId, BoxCollider());
        WaitPrimLane(h);
        if (!tapHandled.PumpUntil(
                () => tapHandled.Finished(SupportedEventList.Events.COLLISION_START)
                    && tapIdle.Finished(SupportedEventList.Events.COLLISION_START)
                    && h.RunStateOf(handled) == "Waiting",
                Cap))
            throw new InvalidOperationException("the collision never reached both scripts: " + h.Diagnose(handled));
        tapHandled.PumpFor(TimeSpan.FromMilliseconds(300));

        Require(tapHandled.Log.SequenceEqual(new[] { "STATE_ENTRY ran", "COLLISION_START ran" }),
            "the handler's trace is wrong: " + string.Join(",", tapHandled.Log));
        Require(tapIdle.Log.SequenceEqual(new[] { "STATE_ENTRY ran", "COLLISION_START dropped" }),
            "the handler-less script's trace is wrong: " + string.Join(",", tapIdle.Log));
        Require(CountSaid(h, "collide 1") == 1 && CountSaid(h, "entry") == 1,
            "the collision said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tapHandled.Queue().Count == 0 && tapIdle.Queue().Count == 0, "a script's queue is not empty");
        Done done = tapIdle.Dones.Single(d => d.Type == SupportedEventList.Events.COLLISION_START);
        DetectVariables[] vars = done.Evt.DetectVars ?? Array.Empty<DetectVariables>();
        Require(vars.Length == 1, "the collision carries " + vars.Length + " detect records, not one");
        Require(vars[0].Key == ColliderId.ToString() && vars[0].Name == ColliderName,
            "the collision detected " + vars[0].Key + " [" + vars[0].Name + "]");
        Require(SamePoint(vars[0].Pos, ColliderAt), "the collision detected the position " + V(vars[0].Pos));

        var sb = new StringBuilder();
        Line(sb, "section no-handler");
        Line(sb, "collider " + ColliderId + " name " + ColliderName + " at " + V(ColliderAt));
        AppendEvents(sb, tapHandled, "collide");
        AppendEvents(sb, tapIdle, "idle");
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue collide after " + tapHandled.Queue().Count);
        Line(sb, "queue idle after " + tapIdle.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// Land collision with an empty detect array (PhloxEngine.OnScriptLandColliding): the trigger
    /// SceneObjectPart raises for a physical prim on the ground carries one ground DetectedObject
    /// at the root's position, and the engine posts one land_collision per collider with the
    /// position as its only argument and an empty detect array, so the script reads the position
    /// and no detect record.
    /// </summary>
    private static Section RunLandSection(bool yengine, ref ulong now)
    {
        using var h = TouchHarness(yengine);
        // The prim moves off the origin before the script is rezzed, so the ground
        // argument the recording pins is a value only the prim's position can
        // produce: an implementation that posted Vector3.Zero instead of the root's
        // position would record zeros and fail the Require below and the Rust
        // test's literal. The move is the pin's own test pattern (ChatMessageRowTests.cs
        // 38); RezScript rezzes into this prim and does not move it, and the Require
        // reads the position back after the move.
        h.Prim.ParentGroup.AbsolutePosition = PrimAt;
        Require(h.Prim.AbsolutePosition == PrimAt,
            "the land prim is at " + h.Prim.AbsolutePosition + ", not " + V(PrimAt) + " the ground argument is pinned to");
        UUID item = h.RezScript(TouchScripts[5].Source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the land script never started: " + h.Diagnose(item));

        h.Scene.EventManager.TriggerScriptLandColliding(h.Prim.LocalId, GroundCollider(h));
        WaitPrimLane(h);
        if (!tap.PumpUntil(() => CountSaid(h, "land") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the land collision never ran: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(300));

        Require(tap.Log.SequenceEqual(new[] { "STATE_ENTRY ran", "LAND_COLLISION ran" }),
            "the land trace is wrong: " + string.Join(",", tap.Log));
        Require(ScriptLines(h).SequenceEqual(new[] { "entry", "land" }),
            "the land said [" + string.Join(",", ScriptLines(h)) + "]");
        Require(tap.Queue().Count == 0, "the land script's queue is not empty");
        Done done = tap.Dones.Single(d => d.Type == SupportedEventList.Events.LAND_COLLISION);
        Require(done.Evt.DetectVars != null && done.Evt.DetectVars.Length == 0,
            "land collision does not carry an empty detect array");
        Require(done.Evt.Args is { Length: 1 } && done.Evt.Args[0] is Vector3 at && SamePoint(at, h.Prim.AbsolutePosition),
            "land collision was posted with arguments other than the ground position");

        var sb = new StringBuilder();
        Line(sb, "section land");
        Line(sb, "prim at " + V(h.Prim.AbsolutePosition));
        AppendEvents(sb, tap);
        foreach (string s in ScriptLines(h)) Line(sb, "said " + s);
        Line(sb, "queue after " + tap.Queue().Count);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A harness for the touch run: the chat throttle off, so a frozen engine clock cannot
    /// deadlock a throttled say's sleep, as the reset run turns it off for its own reason.
    /// </summary>
    private static SchedulerHarness TouchHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"), withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>The grabbing avatar, placed where the detect record says it is.</summary>
    private static TestClient Toucher(SchedulerHarness h)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, CollisionToucherId);
        sp.AbsolutePosition = CollisionToucherAt;
        if (Vector3.Distance(sp.AbsolutePosition, CollisionToucherAt) > 0.01f)
            throw new InvalidOperationException("the toucher is at " + sp.AbsolutePosition + ", not " + CollisionToucherAt);
        return (TestClient)sp.ControllingClient;
    }

    // The region's grab path, as client.OnGrabObject, OnGrabUpdate and the degrab are wired to it
    // (Scene.cs): the prim the viewer grabbed, the offset and the position the update moved to,
    // and the viewer's client. The surface arguments are null, as they are for a touch without
    // surface data: the detect record keeps TOUCH_INVALID_FACE and the invalid ST and UV.

    /// <summary>A grab on the harness prim: touch_start, as OnObjectGrab posts it.</summary>
    private static void Grab(SchedulerHarness h, TestClient client)
        => h.Scene.ProcessObjectGrab(h.Prim.LocalId, Vector3.Zero, client, null);

    /// <summary>
    /// A grab update moving the prim to <paramref name="pos"/>: the engine's handler computes the
    /// offset as pos minus the part's position, so the detect record it posts carries that offset.
    /// </summary>
    private static void GrabUpdate(SchedulerHarness h, TestClient client, Vector3 offset)
        => h.Scene.ProcessObjectGrabUpdate(h.Prim.UUID, offset, h.Prim.AbsolutePosition + offset, client, null);

    /// <summary>The viewer letting go: touch_end, as OnObjectDeGrab posts it.</summary>
    private static void DeGrab(SchedulerHarness h, TestClient client)
        => h.Scene.ProcessObjectDeGrab(h.Prim.LocalId, client, null);

    /// <summary>
    /// Waits for the prim's object-event lane to drain. PostObjectEvent defers the delivery to a
    /// thread-pool work item, and the tap wraps each post's Completed inside that item; pumping
    /// before the lane is empty could run an event whose Completed the tap has not wrapped yet.
    /// The lane is removed after its last post, so waiting it out orders every wrap before any
    /// pass, and the run stays deterministic.
    /// </summary>
    private static void WaitPrimLane(SchedulerHarness h)
    {
        object lanes = h.Engine.GetType().GetField("m_PrimLanes", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(h.Engine);
        var until = DateTime.UtcNow + Cap;
        while (true)
        {
            bool busy;
            lock (lanes) busy = ((IDictionary)lanes).Contains(h.Prim.LocalId);
            if (!busy) return;
            if (DateTime.UtcNow >= until)
                throw new InvalidOperationException("the prim's event lane never drained");
            Thread.Sleep(1);
        }
    }

    /// <summary>
    /// The collider the collision trigger carries: a detected object that is not in the scene, so
    /// the engine keeps what physics saw (PhloxEngine.FilteredColliders' FromDetectedObject path).
    /// </summary>
    private static ColliderArgs BoxCollider()
    {
        var col = new ColliderArgs();
        col.Colliders.Add(new DetectedObject
        {
            keyUUID = ColliderId,
            ownerUUID = UUID.Zero,
            groupUUID = UUID.Zero,
            posVector = ColliderAt,
            rotQuat = Quaternion.Identity,
            velVector = Vector3.Zero,
            nameStr = ColliderName,
            colliderType = 0,
            linkNumber = 0,
        });
        return col;
    }

    /// <summary>
    /// The ground object SceneObjectPart.CreateDetObjectForGround builds: a zero key, the root's
    /// position, and nothing else.
    /// </summary>
    private static ColliderArgs GroundCollider(SchedulerHarness h)
    {
        var col = new ColliderArgs();
        col.Colliders.Add(new DetectedObject
        {
            keyUUID = UUID.Zero,
            ownerUUID = UUID.Zero,
            groupUUID = UUID.Zero,
            posVector = h.Prim.AbsolutePosition,
            rotQuat = Quaternion.Identity,
            velVector = Vector3.Zero,
            nameStr = string.Empty,
            colliderType = 0,
            linkNumber = h.Prim.LinkNum,
        });
        return col;
    }

    /// <summary>
    /// The tap's completed events as recording lines: the event, then the detect records and the
    /// arguments it was posted with. <paramref name="prefix"/> names the script when a section
    /// drives more than one.
    /// </summary>
    private static void AppendEvents(StringBuilder sb, EventTap tap, string prefix = null)
    {
        string tag = prefix == null ? string.Empty : prefix + " ";
        foreach (Done d in tap.Dones)
        {
            Line(sb, "event " + tag + d.Type + (d.Ran ? " ran" : " dropped"));
            // No detect line at all means the post carried no detect data (the scheduler's own
            // posts, like state_entry's, do not); 0 is the engine's empty array, which the land
            // collision posts on purpose.
            if (d.Evt.DetectVars != null)
            {
                Line(sb, "detect " + tag + d.Type + " " + d.Evt.DetectVars.Length);
                for (int i = 0; i < d.Evt.DetectVars.Length; i++)
                {
                    DetectVariables v = d.Evt.DetectVars[i];
                    Line(sb, "record " + tag + i
                        + " key " + v.Key
                        + " name " + Hex(Encoding.UTF8.GetBytes(v.Name ?? string.Empty))
                        + " type " + v.Type
                        + " pos " + V(v.Pos)
                        + " grab " + V(v.Grab)
                        + " link " + v.LinkNumber);
                }
            }
            object[] args = d.Evt.Args ?? Array.Empty<object>();
            if (args.Length > 0)
                Line(sb, "arg " + tag + d.Type + " " + string.Join(" ", args.Select(ArgString)));
        }
    }

    /// <summary>One posted argument: an integer on its own, a vector as its three numbers.</summary>
    private static string ArgString(object a) => a switch
    {
        int i => i.ToString(CultureInfo.InvariantCulture),
        Vector3 v => V(v),
        _ => Convert.ToString(a, CultureInfo.InvariantCulture) ?? string.Empty,
    };

    private static Vector3 GrabOf(Done d)
    {
        DetectVariables[] vars = d.Evt.DetectVars ?? Array.Empty<DetectVariables>();
        Require(vars.Length == 1, "the touch event carries " + vars.Length + " detect records, not one");
        return vars[0].Grab;
    }

    private static bool SamePoint(Vector3 a, Vector3 b)
        => F(a.X) == F(b.X) && F(a.Y) == F(b.Y) && F(a.Z) == F(b.Z);

    private static bool IsZero(Vector3 v) => SamePoint(v, Vector3.Zero);
}
