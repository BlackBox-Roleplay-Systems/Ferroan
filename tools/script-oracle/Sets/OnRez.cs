// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// onrez.txt: Q450b's recording (P4.G6.4b, scripts start in a rezzed object),
// five sections. Every section runs the pin's own door, not the harness's
// `RezScriptInto` seam: the agent-inventory rez is
// `group.CreateScriptInstances(0, true, m_Scene.DefaultScriptEngine, 1)`
// (`InventoryAccessModule.cs` 1114, the "Fire on_rez" comment above it), and
// the fresh region start is `CreateScriptInstances(0, false, engine, 0)`
// (`Scene.Inventory.cs` 75). The pin's own tests drive this door the same
// way (`ArrivalChangedTests.cs` 351, `CarriedStateTests.cs` 85,
// `ArrivalWaitsForRidersTests.cs` 377), so the recording is the core's
// behaviour at Pin10 7dbaf74dd6, not the engine's reflection entry.
//
// The string rez parameter is not a fact on this path: the door nulls
// `RezStringParameter` before the call that starts the scripts
// (`InventoryAccessModule.cs` 1099; the call is 1114), and no section
// records one.
//
// - rez-order: the three handlers, the door's own parameter 0. The load
//   posts `state_entry` (`PhloxExecutionScheduler.cs` 407-412), then
//   `on_rez` with the start parameter, unconditionally when `PostOnRez`
//   (542-549, no `FindEvent` gate), and no changed: `ArrivalChange`'s
//   default for `NewRez` is 0 (619-638), so the pin posts no changed even
//   with the handler. The event lines hold the pin's post order — STATE_ENTRY
//   ran, then ON_REZ ran, and no CHANGED line — and the says the two handlers
//   make in that order.
// - rez-param: the same script through the same door with the load's start
//   parameter 7 — the value `CarriedStateTests.cs` 85's take-and-rez asserts
//   ("rez n=6 sp=7"). The agent door passes 0, but the load carries the
//   integer, the instance keeps it (`ScriptState.StartParameter`, 368) for
//   `llGetStartParameter` (Q508's read, `LSLSystemAPI.cs` 3128-3131) and the
//   pin does not persist it across restarts or region change (SVC-2251,
//   SVC-3258); the scripted door — `llRezObjectWithParams`, a later row —
//   fills it with the call's parameter. A binding that hard-coded 0, or
//   dropped the parameter between the load and the event, answers this
//   section's `on-rez-arg` and said lines with something else.
// - rez-no-handler: a state with no `on_rez` and no `changed`. The load
//   still posts `on_rez` — the post carries no `FindEvent` gate (542-549) —
//   and the delivery drops it where no handler takes it
//   (`ProcessEventQueue`'s null-handler drop, ~1810). The recording holds
//   the pin's `ON_REZ dropped` line; the replay's counterpart is the start
//   record's queued-`on_rez`-without-ran pair, the drop leaving no ran entry
//   as the pin's trace never runs a dropped event.
// - rez-state-change: `state_entry` changes state. The state change clears
//   the script's queue and the pending posts with it (`OnStateChange` 3082-3113:
//   `StateChangePrep` signals the queued events, `DropPendingEventsLocked`
//   takes the rest), so the `on_rez` post goes with them — dropped, never
//   run — and the new state's `state_entry` is what runs. A binding that
//   kept the post owed across the state change, or ran it in the new state,
//   says the `on_rez` line this section must not hold.
// - region-start: the same script as `rez-order` through the region start's
//   own door — `PostOnRez` false, state source `RegionStart`. The load posts
//   no `on_rez` at all (no event line, no said line), and the arrival change
//   is `CHANGED_REGION_START` 0x400, posted because the state has the
//   handler (562-566). This is the contrast the two doors make in one
//   recording: the same script, the same engine, and the post the rez makes
//   and the start does not.
//
// Lines, per section: `section`, `engine`, `script` (the source's SHA-256,
// tied to the section's input file — onrez-all.lsl, onrez-bare.lsl,
// onrez-state.lsl — which the replay hashes and runs), `asset` and `item`
// (the section's pinned keys, the item carrying the asset's key the way the
// replay's item does), `door` (the start parameter, `PostOnRez` and the
// state source as passed), `started` (what `CreateScriptInstances`
// returned — the pin counts the scripts it started, `SceneObjectPartInventory.cs`
// 369-387), the tap's `event` lines in completion order, one `on-rez-arg`
// per ON_REZ post (the event's own argument, the integer the load carried)
// and one `changed-mask` per CHANGED post, the `said` lines (hex), `state`
// and `queue`.
//
// One asset key and one item key per section, and not one per set: the
// loader's bytecode cache is a file keyed on the asset id under a folder
// every harness of this assembly shares, and `PerformLoad` tries it before
// it compiles, so two sections on one key would have the second start the
// first's compiled script — the reason is at `Creation.cs`'s
// `CreationAssetPrefix`, and Q546's first generate run is what proved it.
// `rez-order`, `rez-param` and `region-start` share one source and take
// three keys for that reason.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OnRezSet : RecordingSet
    {
        public override string Name => "onrez";

        public override string Record(string revision, bool yengine) => RunOnRez(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("onrez-all.lsl", OnRezAllScript),
                ("onrez-bare.lsl", OnRezBareScript),
                ("onrez-state.lsl", OnRezStateScript),
            };
    }

    // ── The scripts ──────────────────────────────────────────────────────────

    // The three handlers, each saying what ran with what the load carried:
    // the door's order, the parameter and the changed gate all read off the
    // says and the event lines.
    private const string OnRezAllScript =
        "default\n{\n    state_entry()\n    {\n        llSay(0, \"entered\");\n    }\n"
        + "    on_rez(integer param)\n    {\n        llSay(0, \"rez \" + (string)param);\n    }\n"
        + "    changed(integer change)\n    {\n        llSay(0, \"changed \" + (string)change);\n    }\n}\n";

    // The state with no `on_rez` and no `changed`: the load still posts
    // `on_rez`, and the delivery drops it.
    private const string OnRezBareScript =
        "default\n{\n    state_entry()\n    {\n        llSay(0, \"entered\");\n    }\n}\n";

    // The state change inside `state_entry`: the queue and the pending posts
    // go with the state the script left, and the new state's `state_entry`
    // is what runs. The change is the grammar's own `state other;` statement
    // (`LSL.g4` 93, the `stateChangeStmt`), not a call — LSL has no
    // `state()` function — and the `state other { … }` declaration is a
    // global statement beside `default` (37-47), a state block holding event
    // defs only. The new state carries the `on_rez` handler on purpose: the
    // pin drops the pending post at `StateChangePrep`/`DropPendingEventsLocked`
    // (3082-3113), before the state the script entered matters, so a binding
    // that kept the post owed across the change would run it under the new
    // state's handler and say a third line this recording must not hold —
    // with no handler in the new state the two bindings would answer alike,
    // and the section would prove nothing.
    private const string OnRezStateScript =
        "default\n{\n    state_entry()\n    {\n        llSay(0, \"entered\");\n        state other;\n    }\n"
        + "    on_rez(integer param)\n    {\n        llSay(0, \"rez \" + (string)param);\n    }\n}\n"
        + "state other\n{\n    state_entry()\n    {\n        llSay(0, \"other-entry\");\n    }\n"
        + "    on_rez(integer param)\n    {\n        llSay(0, \"rez \" + (string)param);\n    }\n}\n";

    // ── The pinned keys ──────────────────────────────────────────────────────

    private const string OnRezAssetPrefix = "00000000-0000-0000-0000-0000450b";
    private const string OnRezItemPrefix = "00000000-0000-0000-0000-0000450c";

    private static UUID OnRezAsset(int section) =>
        new(OnRezAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    private static UUID OnRezItem(int section) =>
        new(OnRezItemPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunOnRez(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunSection(sb, yengine, "rez-order", OnRezAllScript, OnRezAsset(1), OnRezItem(1),
            startParam: 0, postOnRez: true, stateSource: 1, says: 2);
        RunSection(sb, yengine, "rez-param", OnRezAllScript, OnRezAsset(2), OnRezItem(2),
            startParam: 7, postOnRez: true, stateSource: 1, says: 2);
        RunSection(sb, yengine, "rez-no-handler", OnRezBareScript, OnRezAsset(3), OnRezItem(3),
            startParam: 0, postOnRez: true, stateSource: 1, says: 1);
        RunSection(sb, yengine, "rez-state-change", OnRezStateScript, OnRezAsset(4), OnRezItem(4),
            startParam: 0, postOnRez: true, stateSource: 1, says: 2);
        RunSection(sb, yengine, "region-start", OnRezAllScript, OnRezAsset(5), OnRezItem(5),
            startParam: 0, postOnRez: false, stateSource: 0, says: 2);
        return sb.ToString();
    }

    /// <summary>
    /// One section's run through the pin's own door: the item is added to
    /// the harness prim's task inventory under the section's pinned keys,
    /// then <c>CreateScriptInstances(startParam, postOnRez, engine,
    /// stateSource)</c> starts it — the agent-inventory rez's call at
    /// `InventoryAccessModule.cs` 1114 with the section's parameter, or the
    /// region start's at `Scene.Inventory.cs` 75. The run pumps to the
    /// section's says and the waiting state, holds a fixed window after it,
    /// and records the door's answer, the tap's completion order, the
    /// ON_REZ and CHANGED posts' own arguments, the says, the state and the
    /// queue.
    /// </summary>
    private static void RunSection(
        StringBuilder sb,
        bool yengine,
        string section,
        string script,
        UUID asset,
        UUID item,
        int startParam,
        bool postOnRez,
        int stateSource,
        int says)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        TaskInventoryHelpers.AddScript(h.Scene.AssetService, h.Prim, item, asset, "script", script);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset);
        Line(sb, "item " + item);
        Line(sb, "door " + startParam.ToString(CultureInfo.InvariantCulture)
                       + " " + (postOnRez ? "true" : "false")
                       + " " + stateSource.ToString(CultureInfo.InvariantCulture));
        int started = h.Prim.ParentGroup.CreateScriptInstances(
            startParam, postOnRez, h.Engine.Name, stateSource);
        Require(started == 1,
            $"the {section} section started {started} scripts, not one: {h.Diagnose(item)}");
        Line(sb, "started " + started.ToString(CultureInfo.InvariantCulture));

        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => h.SaidOn.Count >= says && h.RunStateOf(item) == "Waiting", Cap),
            "the " + section + " script did not finish: " + h.Diagnose(item));
        // A fixed window after it, so an event or a line that comes later is
        // recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting",
            "the " + section + " script is " + h.RunStateOf(item) + ", not Waiting");
        Require(h.SaidOn.Count == says,
            $"the {section} script said {h.SaidOn.Count} lines, not {says}");

        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (Done done in tap.Dones)
        {
            if (done.Type == SupportedEventList.Events.ON_REZ && done.Evt.Args is { Length: > 0 })
                Line(sb, "on-rez-arg " + Convert.ToString(done.Evt.Args[0], CultureInfo.InvariantCulture));
            if (done.Type == SupportedEventList.Events.CHANGED && done.Evt.Args is { Length: > 0 })
                Line(sb, "changed-mask "
                           + Convert.ToInt32(done.Evt.Args[0], CultureInfo.InvariantCulture)
                               .ToString(CultureInfo.InvariantCulture));
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the " + section + " script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }
}