// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Captures the fresh region-start execution trace from the pinned scheduler.
//
// The scenarios run through the pin's own test harness (Tests/InWorldz.Phlox.Tests
// SchedulerHarness: a real PhloxEngine on a test scene, DoWork pumped by hand),
// started the way the region starts them: an inventory item, then
// SceneObjectPartInventory.CreateScriptInstance(item, 0, false, engine, 0) —
// the region start's own call, with StateSource.RegionStart and no PostOnRez.
// What the harness observes — the event order, the item's lifetime after the
// start, the parcel-paused outcome — is written to <output-directory>/trace.txt
// with its digest, for the Rust comparison tests in
// crates/ferroan-scripting/tests/region_trace.rs to read.
//
// The lifecycle scenarios (Q799) extend the same harness past the start: the
// viewer's stop and reset of one item beside a running sibling, a reset of a
// stopped script and of a crashed one, and the window between an enable request
// and its apply, which the harness can show because it stops the master thread
// and pumps DoWork by hand.
//
// The harness is the pin's (MPL-2.0, Legion Builds); it is referenced, not
// copied. This tool is new Ferroan code. Run it with FERROAN_REF pointing at
// the clean pin clone, as cargo xtask does for the other pin-building oracles.
//
// usage: RegionTraceOracle <output-directory>

using System.Diagnostics;
using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using InWorldz.Phlox.Tests;

string wantPin = ReferencePins.Revision("OpenSim-Tranquillity");

var description = System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.14", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}
CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-US");
if (args.Length != 1)
{
    Console.Error.WriteLine("usage: RegionTraceOracle <output-directory>");
    return 1;
}

// The checkout the trace must come from: the pin, clean.
string root = Environment.GetEnvironmentVariable("FERROAN_REF");
if (string.IsNullOrEmpty(root))
{
    string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
    root = Path.Combine(home, "Git", "reference");
}
string checkout = Path.Combine(root, "OpenSim-Tranquillity");
if (Git(checkout, "rev-parse", "HEAD") != wantPin)
{
    Console.Error.WriteLine("Tranquillity pin mismatch");
    return 1;
}
if (Git(checkout, "status", "--porcelain").Length != 0)
{
    Console.Error.WriteLine("Tranquillity checkout is dirty");
    return 1;
}

// The scenario sources. One line each: the fixture records them verbatim and
// the Rust comparison tests compile exactly these bytes.
const string BothSource = "default { state_entry() { llSay(0, \"entered\"); } changed(integer change) { llSay(1, (string)change); } touch_start(integer num) { llSay(0, \"touched\"); } }";
const string StateChangeSource = "default { state_entry() { llSay(0, \"first\"); state second; } changed(integer change) { llSay(1, (string)change); } } state second { state_entry() { llSay(0, \"second-entry\"); } }";
const string EntrySource = "default { state_entry() { llSay(0, \"entered\"); } }";
const string PausedSource = "default { state_entry() { llSay(0, \"entered\"); } changed(integer change) { llSay(1, (string)change); } }";
const string SleepSource = "default { state_entry() { llSay(0, \"a\"); llSleep(0.05); llSay(0, \"b\"); } }";
const string ChangedSleepSource = "default { state_entry() { llSay(0, \"entry\"); } changed(integer change) { llSay(0, \"a\"); llSleep(0.05); llSay(0, \"b\"); } }";
const string LongSource = "default { state_entry() { integer i; integer n; for (i = 0; i < 200000; i++) { n += i; } llSay(0, \"done\"); } changed(integer change) { llSay(1, (string)change); } }";
// The lifecycle sources (Q799). The talker counts from a global, so a reset is
// witnessed by the count coming back to 1; the crasher divides by zero, which
// is the engine's own kill — llModPow's `la %= c` throws DivideByZeroException
// for c == 0 (LSLSystemAPI.cs 1518-1528) — and not an OSSL denial.
const string SiblingSource = "default { state_entry() { llSay(0, \"entered\"); } touch_start(integer num) { llSay(0, \"touched\"); } }";
const string TalkerSource = "integer n; default { state_entry() { n = n + 1; llSay(0, \"up \" + (string)n); } touch_start(integer num) { n = n + 10; llSay(0, \"n \" + (string)n); } }";
const string CrasherSource = "default { state_entry() { llSay(0, \"crasher up\"); } touch_start(integer num) { llSay(0, \"touching\"); llModPow(1, 1, 0); llSay(0, \"after\"); } }";
// The Q878 sources. `HeldChangedSource` is `PausedSource`'s state and handler
// with the changed say moved onto channel 0 and marked, so that the two
// scenarios differ in nothing but the load's flag while the comparison tests can
// still read the say: `Side::drain` in `script_lifecycle.rs` holds the capture's
// own rule that a script speaks only on channel 0, and the pin's harness has no
// such rule because it records the channel beside the message. The marker is
// what makes `tick-changed-runs` a figure and not a subtraction. The second
// kills inside the load's own first slice, which `CrasherSource` cannot, because
// its kill waits for a touch.
const string HeldChangedSource = "default { state_entry() { llSay(0, \"entered\"); } changed(integer change) { llSay(0, \"changed:\" + (string)change); } }";
const string EntryCrasherSource = "default { state_entry() { llSay(0, \"crasher up\"); llModPow(1, 1, 0); llSay(0, \"after\"); } }";

var trace = new StringBuilder();
trace.Append("# Region-start execution trace, captured from the pinned scheduler.\n");
trace.Append("# Generator: tools/region-trace-oracle. The start is the region start's own call, SceneObjectPartInventory.CreateScriptInstance(item, 0, false, engine, 0).\n");
trace.Append("# The harness is the pin's Tests/InWorldz.Phlox.Tests SchedulerHarness: a real PhloxEngine on a test scene, DoWork pumped by hand. It is referenced, not copied.\n");
trace.Append("pin ").Append(wantPin).Append('\n');

// ── fresh-both: state_entry then changed, the instance held, a later touch reaches it ──
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, BothSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Count >= 2, Wait()))
    {
        Console.Error.WriteLine("fresh-both did not say both events: " + h.Diagnose(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    var said = h.SaidOn.ToArray();
    string lifetime = Lifetime(h, item);
    // The lifetime readout: a later event reaches the held instance.
    h.ClearSaid(item);
    h.PostTouch(item);
    bool touched = h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "touched"), Wait());
    trace.Append("scenario fresh-both\n");
    trace.Append("source ").Append(BothSource).Append('\n');
    foreach (var (channel, message) in said)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("lifetime ").Append(lifetime).Append('\n');
    trace.Append("touch-reaches-instance ").Append(touched ? "yes" : "no").Append('\n');
}

// ── state-change: the new state's entry runs and the posted changed is dropped ──
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, StateChangeSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "second-entry"), Wait()))
    {
        Console.Error.WriteLine("state-change did not run the new state: " + h.Diagnose(item));
        return 2;
    }
    // A window that proves the posted changed never ran.
    h.PumpExeFor(Settle());
    bool changedDropped = !h.SaidOn.Any(m => m.Message == "1024");
    var said = h.SaidOn.ToArray();
    trace.Append("scenario state-change\n");
    trace.Append("source ").Append(StateChangeSource).Append('\n');
    foreach (var (channel, message) in said)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("changed-dropped ").Append(changedDropped ? "yes" : "no").Append('\n');
}

// ── stopped: the item loads and is held fresh; no state_entry runs ──
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, EntrySource, running: false);
    // Wait for the load to finish: the loader holds the compiled script.
    // The running flag is checked after the load (the scheduler holds the
    // item fresh in m_HeldFresh), so the wait cannot be for the item's
    // absence — it is for the compile, then for the scheduler's handoff.
    if (!h.PumpUntil(() => h.Diagnose(item).Contains("loadedScripts=1"), Wait()))
    {
        Console.Error.WriteLine("stopped load never completed: " + h.Diagnose(item));
        return 2;
    }
    // The handoff runs on the loader's DoWork; pump it, then a fixed window
    // that proves nothing was said.
    h.Pump(8);
    h.PumpExeFor(Settle());
    bool saidNothing = h.SaidOn.Count == 0;
    trace.Append("scenario stopped\n");
    trace.Append("source ").Append(EntrySource).Append('\n');
    if (!saidNothing)
    {
        trace.Append("said");
        foreach (var (channel, message) in h.SaidOn)
        {
            trace.Append(' ').Append(channel).Append(':').Append(message);
        }
        trace.Append('\n');
    }
    else
    {
        trace.Append("said\n");
    }
    trace.Append("lifetime ").Append(Lifetime(h, item)).Append('\n');
}

// ── parcel-paused: the script on the disallowed parcel is paused, never stopped ──
{
    using var h = new SchedulerHarness(cfg => cfg.Configs["Startup"].Set("serverside_object_permissions", "true"));
    var land = new LandManagementModule();
    SceneHelpers.SetupSceneModules(h.Scene, h.Config, land, new DefaultPermissionsModule());
    var parcelOwner = new UUID("00000000-0000-0000-0000-430000000001");
    var resident = new UUID("00000000-0000-0000-0000-430000000002");
    int half = (int)Constants.RegionSize / 2;
    var west = new LandObject(parcelOwner, false, h.Scene);
    west.LandData.Name = "west";
    west.SetLandBitmap(west.GetSquareLandBitmap(0, 0, half, (int)Constants.RegionSize));
    var westParcel = land.AddLandObject(west);
    westParcel.LandData.Flags &= ~(uint)(ParcelFlags.AllowOtherScripts | ParcelFlags.AllowGroupScripts);
    var sog = SceneHelpers.CreateSceneObject(1, resident, "paused-", 0x4310);
    sog.Name = "paused";
    sog.RootPart.Name = "paused";
    sog.AbsolutePosition = new Vector3(64, 64, 25);
    h.Scene.AddNewSceneObject(sog, false);
    var item = StartRegion(h, sog.RootPart, PausedSource, running: true);
    if (!h.PumpUntil(() => h.StatusOf(item).Contains("LocalDisable=Parcel"), Wait()))
    {
        Console.Error.WriteLine("parcel-paused never paused: " + h.Diagnose(item) + " / " + h.StatusOf(item));
        return 2;
    }
    // A window that proves nothing was said.
    h.PumpExeFor(Settle());
    bool saidNothing = h.SaidOn.Count == 0;
    string status = h.StatusOf(item);
    // The parcel mask (GetScriptRunning 924-939): a pause by the parcel is not
    // the owner's, so it does not untick the box, and the read answers the owner's
    // flag with the parcel bit masked out. Read here, beside the status and before
    // any later act, so the two cannot come from different moments.
    bool parcelRunning = h.Engine.GetScriptState(item);
    trace.Append("scenario parcel-paused\n");
    trace.Append("source ").Append(PausedSource).Append('\n');
    trace.Append("paused yes\n");
    trace.Append("local-disable ").Append(Token(status, "LocalDisable=")).Append('\n');
    // The two reads side by side, from the one status: GetScriptRunning's answer
    // and the scheduler's Enabled, which is the flag conjoined with the whole hold
    // (RuntimeState.cs 347-353) and gates the drives. A parcel pause takes the
    // second and leaves the first.
    trace.Append("parcel-enabled ").Append(Token(status, "Enabled=")).Append('\n');
    trace.Append("parcel-running ").Append(YesNo(parcelRunning)).Append('\n');
    trace.Append("parcel-terminated ").Append(Token(status, "terminated=")).Append('\n');
    if (saidNothing)
    {
        trace.Append("said\n");
    }
    else
    {
        trace.Append("said");
        foreach (var (channel, message) in h.SaidOn)
        {
            trace.Append(' ').Append(channel).Append(':').Append(message);
        }
        trace.Append('\n');
    }
    trace.Append("queued-events ").Append(Token(status, "queued=")).Append('\n');
    trace.Append("lifetime ").Append(Lifetime(h, item)).Append('\n');
}

// ── sleep-park: the sleep parks the script and the scheduler resumes it ──
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, SleepSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "b"), Wait()))
    {
        Console.Error.WriteLine("sleep-park never resumed: " + h.Diagnose(item));
        return 2;
    }
    var said = h.SaidOn.ToArray();
    trace.Append("scenario sleep-park\n");
    trace.Append("source ").Append(SleepSource).Append('\n');
    foreach (var (channel, message) in said)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("resumed yes\n");
}

// ── changed-sleep: a changed handler that sleeps runs once, resumed by the scheduler ──
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, ChangedSleepSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "b"), Wait()))
    {
        Console.Error.WriteLine("changed-sleep never resumed: " + h.Diagnose(item));
        return 2;
    }
    // A window past the sleep that proves the posted changed is not run again.
    h.PumpExeFor(Settle());
    var said = h.SaidOn.ToArray();
    int runs = said.Count(m => m.Message == "a");
    trace.Append("scenario changed-sleep\n");
    trace.Append("source ").Append(ChangedSleepSource).Append('\n');
    foreach (var (channel, message) in said)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("changed-runs ").Append(runs).Append('\n');
}

// ── long-start: a start that needs many timeslices finishes, driven by the scheduler alone ──
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, LongSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Count >= 2, Wait()))
    {
        Console.Error.WriteLine("long-start never finished: " + h.Diagnose(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    var said = h.SaidOn.ToArray();
    trace.Append("scenario long-start\n");
    trace.Append("source ").Append(LongSource).Append('\n');
    foreach (var (channel, message) in said)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("finished yes\n");
}

// ── sibling-stopped: the viewer's stop on one of two scripts in the part, and
// its sibling still running (Q799) ──
// Scene.SetScriptRunning (Scene.Inventory.cs 3561-3574) is the Running packet's
// route: EventManager.TriggerStopScript into PhloxEngine.OnStopScript
// (1016-1020) and ChangeEnabledStatus (774-783). That is the general enable and
// nothing else — SetItemRunningFlag (1000-1008), which writes the item's own
// Running flag, is llSetScriptState's and the engine's kill's. A stopped script
// takes no stimulus: ProcessEventQueue drops the post on `!Enabled`.
{
    using var h = new SchedulerHarness();
    var first = StartRegion(h, h.Prim, SiblingSource, running: true);
    var second = StartRegion(h, h.Prim, SiblingSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Count(m => m.Message == "entered") == 2, Wait()))
    {
        Console.Error.WriteLine("sibling-stopped never entered both: " + h.Diagnose(second));
        return 2;
    }
    h.ClearSaid(second);
    h.Scene.EventManager.TriggerStopScript(h.Prim.LocalId, second);
    // Wait for the apply, not the request: GetScriptRunning answers the request
    // before the flag moves (924-939), so the flag is what the wait is for.
    if (!h.PumpUntil(() => h.StatusOf(second).Contains("GeneralEnable=False", StringComparison.Ordinal), Wait()))
    {
        Console.Error.WriteLine("sibling-stopped never stopped: " + h.StatusOf(second));
        return 2;
    }
    h.PumpExeFor(Settle());
    // The item's own state is read here, while it is still stopped, so no later
    // act can move it and record the outcome under a stopped label.
    string stopped = h.StatusOf(second);
    bool stoppedFlag = ItemFlag(h, second);
    bool stoppedQueue = h.IsOnRunQueue(second);
    bool siblingFlag = ItemFlag(h, first);
    // A touch on the stopped script: the pin drops it, so nothing is said.
    h.ClearSaid(second);
    h.PostTouch(second);
    h.PumpExeFor(Settle());
    bool stoppedStimulus = h.SaidOn.Any(m => m.Message == "touched");
    // The same touch on the sibling reaches its handler.
    h.ClearSaid(second);
    h.PostTouch(first);
    bool siblingStimulus = h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "touched"), Wait());

    trace.Append("scenario sibling-stopped\n");
    trace.Append("source ").Append(SiblingSource).Append('\n');
    trace.Append("stopped-running ").Append(YesNo(h.Engine.GetScriptState(second))).Append('\n');
    trace.Append("stopped-general-enable ").Append(Token(stopped, "GeneralEnable=")).Append('\n');
    trace.Append("stopped-on-run-queue ").Append(YesNo(stoppedQueue)).Append('\n');
    trace.Append("stopped-interpreter ").Append(YesNo(h.InterpreterFor(second) is not null)).Append('\n');
    trace.Append("stopped-item-flag ").Append(YesNo(stoppedFlag)).Append('\n');
    trace.Append("stopped-stimulus-ran ").Append(YesNo(stoppedStimulus)).Append('\n');
    trace.Append("sibling-running ").Append(YesNo(h.Engine.GetScriptState(first))).Append('\n');
    trace.Append("sibling-on-run-queue ").Append(YesNo(h.IsOnRunQueue(first))).Append('\n');
    trace.Append("sibling-item-flag ").Append(YesNo(siblingFlag)).Append('\n');
    trace.Append("sibling-stimulus-ran ").Append(YesNo(siblingStimulus)).Append('\n');
    foreach (var (channel, message) in h.SaidOn)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
}

// ── reset-while-running: the viewer's Reset on a running script restarts it ──
// Scene.ProcessScriptReset (Scene.PacketHandlers.cs 480-491) reaches
// EventManager.TriggerScriptReset, the engine's ResetScript
// (PhloxExecutionScheduler.cs 785-790) and its queued ProcessResets. The
// globals come back, so the talker counts from 1 again.
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, TalkerSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "up 1"), Wait()))
    {
        Console.Error.WriteLine("reset-while-running never entered: " + h.Diagnose(item));
        return 2;
    }
    h.PostTouch(item);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "n 11"), Wait()))
    {
        Console.Error.WriteLine("reset-while-running never reached its touch: " + h.Diagnose(item));
        return 2;
    }
    h.ClearSaid(item);
    h.Scene.EventManager.TriggerScriptReset(h.Prim.LocalId, item);
    if (!h.PumpUntil(() => Ups(h) >= 1, Wait()))
    {
        Console.Error.WriteLine("reset-while-running never ran its state_entry: " + h.Diagnose(item));
        return 2;
    }
    // A window that proves the reset ran the entry once and not twice.
    h.PumpExeFor(Settle());
    trace.Append("scenario reset-while-running\n");
    trace.Append("source ").Append(TalkerSource).Append('\n');
    foreach (var (channel, message) in h.SaidOn)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("runs ").Append(Ups(h)).Append('\n');
    trace.Append("running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("on-run-queue ").Append(YesNo(h.IsOnRunQueue(item))).Append('\n');
    trace.Append("general-enable ").Append(Token(h.StatusOf(item), "GeneralEnable=")).Append('\n');
    trace.Append("item-flag ").Append(YesNo(ItemFlag(h, item))).Append('\n');
}

// ── reset-while-stopped: a reset of a stopped script resets it and leaves it
// stopped, and the start that follows runs its state_entry once (Q799) ──
// ResetNow's wasStopped arm (PhloxExecutionScheduler.cs 845-869): "a reset does
// not start a stopped script: it is reset and stays stopped, and the state_entry
// posted below waits in its queue until the script is set running
// (StartAfterStop)". The pin's own expectation is
// Tests/InWorldz.Phlox.Tests StoppedScriptResetTests.
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, TalkerSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "up 1"), Wait()))
    {
        Console.Error.WriteLine("reset-while-stopped never entered: " + h.Diagnose(item));
        return 2;
    }
    h.PostTouch(item);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "n 11"), Wait()))
    {
        Console.Error.WriteLine("reset-while-stopped never reached its touch: " + h.Diagnose(item));
        return 2;
    }
    h.ClearSaid(item);
    h.Scene.EventManager.TriggerStopScript(h.Prim.LocalId, item);
    if (!h.PumpUntil(() => h.StatusOf(item).Contains("GeneralEnable=False", StringComparison.Ordinal), Wait()))
    {
        Console.Error.WriteLine("reset-while-stopped never stopped: " + h.StatusOf(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    string stopped = h.StatusOf(item);
    bool stoppedFlag = ItemFlag(h, item);
    // Read while the item is still stopped: the reset below is what would move
    // it, so a later read would record the post-start queue under a stopped label.
    bool stoppedQueue = h.IsOnRunQueue(item);
    h.ClearSaid(item);
    h.Scene.EventManager.TriggerScriptReset(h.Prim.LocalId, item);
    // A window that proves the reset did not start it.
    h.PumpFor(TimeSpan.FromSeconds(1));
    int stoppedRuns = Ups(h);
    h.ClearSaid(item);
    h.Scene.EventManager.TriggerStartScript(h.Prim.LocalId, item);
    if (!h.PumpUntil(() => Ups(h) >= 1, Wait()))
    {
        Console.Error.WriteLine("reset-while-stopped never started: " + h.Diagnose(item));
        return 2;
    }
    h.PumpFor(TimeSpan.FromSeconds(1));
    trace.Append("scenario reset-while-stopped\n");
    trace.Append("source ").Append(TalkerSource).Append('\n');
    trace.Append("stopped-general-enable ").Append(Token(stopped, "GeneralEnable=")).Append('\n');
    trace.Append("stopped-item-flag ").Append(YesNo(stoppedFlag)).Append('\n');
    trace.Append("stopped-on-run-queue ").Append(YesNo(stoppedQueue)).Append('\n');
    trace.Append("reset-runs ").Append(stoppedRuns).Append('\n');
    foreach (var (channel, message) in h.SaidOn)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
    trace.Append("started-runs ").Append(Ups(h)).Append('\n');
    trace.Append("started-running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("started-general-enable ").Append(Token(h.StatusOf(item), "GeneralEnable=")).Append('\n');
    trace.Append("started-item-flag ").Append(YesNo(ItemFlag(h, item))).Append('\n');
}

// ── crashed-then-reset: a script the engine ended stays held and terminated,
// and a reset starts it again (Q799) ──
// TerminateWithError (PhloxExecutionScheduler.cs 3452-3478) leaves the
// interpreter in m_AllScripts with its reason, turns GeneralEnable off and turns
// the item's own flag off with it; ResetNow's wasCrashed arm (845-869) is how it
// comes back, "fresh, and running again". The kill's own shout carries the
// item's random asset id, so its text is not recorded here — only that it went
// out, and the Rust side asserts the message it carries.
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, CrasherSource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "crasher up"), Wait()))
    {
        Console.Error.WriteLine("crashed-then-reset never entered: " + h.Diagnose(item));
        return 2;
    }
    h.ClearSaid(item);
    h.PostTouch(item);
    if (!h.PumpUntil(() => h.RunStateOf(item) == "Killed", Wait()))
    {
        Console.Error.WriteLine("crashed-then-reset never ended: " + h.Diagnose(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    string killed = h.StatusOf(item);
    bool shout = h.SaidOn.Any(m => m.Message.Contains("encountered a problem and was stopped", StringComparison.Ordinal));
    bool afterRan = h.SaidOn.Any(m => m.Message == "after");
    trace.Append("scenario crashed-then-reset\n");
    trace.Append("source ").Append(CrasherSource).Append('\n');
    trace.Append("killed-run-state ").Append(Token(killed, "RunState=")).Append('\n');
    trace.Append("killed-terminated ").Append(YesNo(h.Engine.IsScriptTerminated(item))).Append('\n');
    trace.Append("killed-running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("killed-general-enable ").Append(Token(killed, "GeneralEnable=")).Append('\n');
    trace.Append("killed-interpreter ").Append(YesNo(h.InterpreterFor(item) is not null)).Append('\n');
    trace.Append("killed-on-run-queue ").Append(YesNo(h.IsOnRunQueue(item))).Append('\n');
    trace.Append("killed-item-flag ").Append(YesNo(ItemFlag(h, item))).Append('\n');
    trace.Append("killed-shout ").Append(YesNo(shout)).Append('\n');
    trace.Append("killed-line-after ").Append(YesNo(afterRan)).Append('\n');
    h.ClearSaid(item);
    h.Scene.EventManager.TriggerScriptReset(h.Prim.LocalId, item);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "crasher up"), Wait()))
    {
        Console.Error.WriteLine("crashed-then-reset never restarted: " + h.Diagnose(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    trace.Append("restart-runs ").Append(h.SaidOn.Count(m => m.Message == "crasher up")).Append('\n');
    trace.Append("restart-running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("restart-terminated ").Append(YesNo(h.Engine.IsScriptTerminated(item))).Append('\n');
    trace.Append("restart-general-enable ").Append(Token(h.StatusOf(item), "GeneralEnable=")).Append('\n');
    trace.Append("restart-item-flag ").Append(YesNo(ItemFlag(h, item))).Append('\n');
    foreach (var (channel, message) in h.SaidOn)
    {
        trace.Append("said ").Append(channel).Append(':').Append(message).Append('\n');
    }
}

// ── pending-enable: a stop asked for and not yet applied answers before the
// flag's own value (Q799) ──
// ChangeEnabledStatus (PhloxExecutionScheduler.cs 774-783) records the request on
// m_EnableDisableQueue and m_PendingEnable and wakes the scheduler; the apply is
// ProcessEnableDisable's (2010-2075) on the scheduler thread. GetScriptRunning
// (924-939) looks the request up before the flag — "this thread applies a request
// before it drops the entry, so a read that finds no entry sees the applied
// flag". The harness stops the master thread and DoWork is pumped by hand, so
// the window between the request and its apply is open here and can be read.
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, EntrySource, running: true);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "entered"), Wait()))
    {
        Console.Error.WriteLine("pending-enable never entered: " + h.Diagnose(item));
        return 2;
    }
    h.Scene.EventManager.TriggerStopScript(h.Prim.LocalId, item);
    // Nothing pumped: the request stands and the flag has not moved.
    bool pendingRunning = h.Engine.GetScriptState(item);
    string pending = h.StatusOf(item);
    if (!h.PumpUntil(() => h.StatusOf(item).Contains("GeneralEnable=False", StringComparison.Ordinal), Wait()))
    {
        Console.Error.WriteLine("pending-enable never applied: " + h.StatusOf(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    trace.Append("scenario pending-enable\n");
    trace.Append("source ").Append(EntrySource).Append('\n');
    trace.Append("pending-running ").Append(YesNo(pendingRunning)).Append('\n');
    trace.Append("pending-general-enable ").Append(Token(pending, "GeneralEnable=")).Append('\n');
    trace.Append("applied-running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("applied-general-enable ").Append(Token(h.StatusOf(item), "GeneralEnable=")).Append('\n');
    trace.Append("applied-item-flag ").Append(YesNo(ItemFlag(h, item))).Append('\n');
}

// ── stopped-changed: what a held load is owed, and what the tick spends
// (Q878, P4.G12.12a1) ──
// The load's held-fresh branch returns at PhloxExecutionScheduler.cs 405, which
// sits before the on_rez post (542-549), the attach post (556-560) and the
// arrival changed (563-583), so a script loaded with its Running flag off is
// owed its state_entry and nothing else; the held-fresh arm posts that one at
// 2054 and queues the script (2055-2056). The `stopped` scenario cannot show
// the difference, because its source has no `changed` handler for a stale post
// to run through. This one runs the `parcel-paused` scenario's state and
// handler, so the two scenarios differ in nothing but the load's flag, and the
// same handler is the witness: posted and queued under a parcel pause
// (`queued-events 1`), posted nowhere under a hold. Its say is on channel 0 and
// marked, for the reason `HeldChangedSource`'s comment gives.
//
// The start is the viewer's checkbox, `EventManager.TriggerStartScript`, which
// reaches `PhloxEngine.OnStartScript` (1011-1014) and so
// `ChangeEnabledStatus(itemID, true)` (774-783) — the door the pin's own
// `stopped`-then-start leg goes through in `reset-while-stopped`.
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, HeldChangedSource, running: false);
    if (!h.PumpUntil(() => h.Diagnose(item).Contains("loadedScripts=1"), Wait()))
    {
        Console.Error.WriteLine("stopped-changed load never completed: " + h.Diagnose(item));
        return 2;
    }
    h.Pump(8);
    // The window that proves the load said nothing, the `stopped` scenario's own.
    h.PumpExeFor(Settle());
    trace.Append("scenario stopped-changed\n");
    trace.Append("source ").Append(HeldChangedSource).Append('\n');
    if (h.SaidOn.Count == 0)
    {
        trace.Append("said\n");
    }
    else
    {
        trace.Append("said");
        foreach (var (channel, message) in h.SaidOn)
        {
            trace.Append(' ').Append(channel).Append(':').Append(message);
        }
        trace.Append('\n');
    }
    trace.Append("lifetime ").Append(Lifetime(h, item)).Append('\n');
    // The owner ticks the box. The arrival changed the load did not post cannot
    // run here, so the marked count is the figure the fix is held to.
    h.ClearSaid(item);
    h.Scene.EventManager.TriggerStartScript(h.Prim.LocalId, item);
    if (!h.PumpUntil(() => h.SaidOn.Any(m => m.Message == "entered"), Wait()))
    {
        Console.Error.WriteLine("stopped-changed never started: " + h.Diagnose(item));
        return 2;
    }
    // The window that proves the tick ran nothing past the state_entry.
    h.PumpExeFor(Settle());
    trace.Append("tick-runs ").Append(h.SaidOn.Count(m => m.Message == "entered")).Append('\n');
    trace.Append("tick-changed-runs ").Append(h.SaidOn.Count(m => m.Message.StartsWith("changed:", StringComparison.Ordinal))).Append('\n');
    trace.Append("tick-running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("tick-general-enable ").Append(Token(h.StatusOf(item), "GeneralEnable=")).Append('\n');
}

// ── crashed-in-entry: the kill in the load's own first slice (Q878) ──
// TerminateWithError (3452-3478) is the same door whatever drove the handler
// that faulted, and 3463 turns the item's stored Running flag off with the
// session's; the comment at 3464-3468 names the harm the write carries — a
// script that died in its first slice was never dirty, so the killed state
// never reached the row. `crashed-then-reset` provokes its kill with a touch
// after the start, so it cannot show the first-slice case, and the figure below
// is the one the review asked for: the flag standing on before the load is
// pumped and off after it.
//
// The shout carries the item's random asset id, as `crashed-then-reset`'s does,
// so its text is not recorded here — only that it went out, and the line the
// handler never reaches.
{
    using var h = new SchedulerHarness();
    var item = StartRegion(h, h.Prim, EntryCrasherSource, running: true);
    // The flag's figure before anything is pumped. The harness stops the master
    // thread (SchedulerHarness.cs 143-144) and DoWork is pumped by hand, so the
    // load has not run and this is the load's own starting figure and not a race
    // with the kill below.
    bool before = ItemFlag(h, item);
    if (!h.PumpUntil(() => h.RunStateOf(item) == "Killed", Wait()))
    {
        Console.Error.WriteLine("crashed-in-entry never ended: " + h.Diagnose(item));
        return 2;
    }
    h.PumpExeFor(Settle());
    string killed = h.StatusOf(item);
    bool shout = h.SaidOn.Any(m => m.Message.Contains("encountered a problem and was stopped", StringComparison.Ordinal));
    trace.Append("scenario crashed-in-entry\n");
    trace.Append("source ").Append(EntryCrasherSource).Append('\n');
    trace.Append("entry-item-flag-before ").Append(YesNo(before)).Append('\n');
    trace.Append("entry-line-ran ").Append(YesNo(h.SaidOn.Any(m => m.Message == "crasher up"))).Append('\n');
    trace.Append("killed-run-state ").Append(Token(killed, "RunState=")).Append('\n');
    trace.Append("killed-terminated ").Append(YesNo(h.Engine.IsScriptTerminated(item))).Append('\n');
    trace.Append("killed-running ").Append(YesNo(h.Engine.GetScriptState(item))).Append('\n');
    trace.Append("killed-general-enable ").Append(Token(killed, "GeneralEnable=")).Append('\n');
    // The same two figures `crashed-then-reset` records beside its own kill, so
    // the two scenarios can be read against each other: the interpreter stays in
    // `m_AllScripts` whatever drove the handler that faulted (371-372 adds it
    // before the drive, and `TerminateWithError` removes nothing).
    trace.Append("killed-interpreter ").Append(YesNo(h.InterpreterFor(item) is not null)).Append('\n');
    trace.Append("killed-on-run-queue ").Append(YesNo(h.IsOnRunQueue(item))).Append('\n');
    trace.Append("killed-item-flag ").Append(YesNo(ItemFlag(h, item))).Append('\n');
    trace.Append("killed-shout ").Append(YesNo(shout)).Append('\n');
    trace.Append("killed-line-after ").Append(YesNo(h.SaidOn.Any(m => m.Message == "after"))).Append('\n');
}

string body = trace.ToString();
string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(body))).ToLowerInvariant();
Directory.CreateDirectory(args[0]);
File.WriteAllText(Path.Combine(args[0], "trace.txt"), body);
File.WriteAllText(Path.Combine(args[0], "trace.sha256"), digest + "\n");
Console.WriteLine("scenarios 14 " + digest);
return 0;

/// <summary>Adds the item to the part and starts it the way the region does:
/// CreateScriptInstance with StateSource.RegionStart and no PostOnRez.</summary>
static UUID StartRegion(SchedulerHarness h, SceneObjectPart part, string source, bool running)
{
    var item = TaskInventoryHelpers.AddScript(h.Scene.AssetService, part, UUID.Random(), UUID.Random(), "script", source);
    item.ScriptRunning = running;
    bool started = part.Inventory.CreateScriptInstance(item, 0, false, h.Engine.Name, 0);
    if (!started)
    {
        throw new InvalidOperationException("CreateScriptInstance refused the item");
    }
    return item.ItemID;
}

/// <summary>The item's lifetime after its start, as the harness reads it:
/// whether the scheduler holds an interpreter, and the item's enable flags
/// and run state.</summary>
static string Lifetime(SchedulerHarness h, UUID item)
{
    string diag = h.Diagnose(item);
    string status = h.StatusOf(item);
    return "interpreter=" + Token(diag, "interpreter=")
        + " all-scripts=" + Token(diag, "allScripts=")
        + " general-enable=" + Token(status, "GeneralEnable=")
        + " run-state=" + Token(status, "RunState=");
}

/// <summary>The whitespace-delimited token after <paramref name="prefix"/>.</summary>
static string Token(string text, string prefix)
{
    int at = text.IndexOf(prefix, StringComparison.Ordinal);
    if (at < 0)
    {
        return "?";
    }
    string rest = text[(at + prefix.Length)..];
    int end = rest.IndexOf(' ');
    return end < 0 ? rest : rest[..end];
}

/// <summary>The ceiling for a wait that is for something to happen.</summary>
static TimeSpan Wait() => TimeSpan.FromSeconds(60);

/// <summary>The fixed window that proves something did NOT happen.</summary>
static TimeSpan Settle() => TimeSpan.FromMilliseconds(200);

/// <summary>The item's own stored Running flag: the one the viewer's checkbox
/// shows and the region saves, which `PhloxEngine.SetItemRunningFlag`
/// (PhloxEngine.cs 1000-1008) writes. The scheduler's general enable is not it,
/// and the region database does not store it (PhloxExecutionScheduler.cs
/// 483-490).</summary>
static bool ItemFlag(SchedulerHarness h, UUID item)
    => h.Prim.Inventory.GetInventoryItem(item)?.ScriptRunning ?? false;

/// <summary>How many of the talker's state entries have run since the last
/// <see cref="SchedulerHarness.ClearSaid"/>. Its global counts from 0, so a
/// reset shows as the count coming back to 1.</summary>
static int Ups(SchedulerHarness h)
    => h.SaidOn.Count(m => m.Message.StartsWith("up ", StringComparison.Ordinal));

static string YesNo(bool value) => value ? "yes" : "no";

static string Git(string dir, params string[] args)
{
    var info = new ProcessStartInfo("git", string.Join(' ', args))
    {
        WorkingDirectory = dir,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        UseShellExecute = false,
    };
    using var process = Process.Start(info);
    if (process == null)
    {
        return "";
    }
    string output = process.StandardOutput.ReadToEnd();
    process.WaitForExit();
    return process.ExitCode == 0 ? output.Trim() : "";
}