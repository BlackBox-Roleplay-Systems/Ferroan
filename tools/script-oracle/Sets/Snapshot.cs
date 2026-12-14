// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// snapshot.txt: P4.24c's snapshot wrapper recording (Q279), and the two runs that need
// YEngine on the scene whatever --yengine asked for. The row is the .state file wrapper:
// the XML document XMRInstance.GetExecutionState (XMRInstCapture.cs 57-218) writes around
// the codec's blob, and what XMRInstance.LoadScriptState (XMRInstCtor.cs 606-752) reads
// back off it. Neither section seeds a document: both rez a script fresh on YEngine by
// name (CreateScriptInstances resolves the requested engine, Scene.Inventory.cs's
// ResolveScriptEngine, and YEngine holds no saved state for it), let the script run to a
// known point, and capture what the engine itself wrote. The capture is the recording's
// subject; the C# side reads the truth back off the live instance beside it.
//
// The two sections are the two halves of the row.
//
//   queued — a running script whose state_entry sets four globals, arms one listen and says
//   "entry", then is suspended (SuspendScript) and handed two touches through the scene's
//   own grab path (EventManager.TriggerObjectGrab into XMREvents.touch_start, XMREvents.cs
//   124-181). A suspended script answers RunOne with SUSPENDED before it looks at its queue
//   (XMRInstRun.cs 257-261), so both touches sit on m_EventQueue with their parameters and
//   their detect records, and m_DetectParams — which RunOne's finally clause clears whenever
//   the script is idle (XMRInstRun.cs 410-414) — is null, so the capture carries no
//   top-level <DetectArray>. The capture is taken between events with no handler in flight:
//   GetExecutionState sets suspendOnCheckRunHold and snapshots under m_RunLock
//   (XMRInstCapture.cs 75-90), and nothing hibernates here, so the blob carries no stack
//   frames and the stackFrames chain the run reads back must be empty — the run fails if it
//   is not, because a frames capture is the other section's subject. Ferroan's side parses
//   this document, decodes its blob and compares every field against the lines below.
//
//   frames — a running script whose touch_start says "spin start" and then spins in an
//   empty infinite loop. The compiler generates CheckRunQuick at every loop back-edge —
//   "called in each iteration of a loop to see if running too long" (MMRScriptCodeGen.cs
//   3508, XMRInstAbstract.cs 629-633) — and the handler's one other is the say's own, so
//   the loop is the capture's only reachable hibernate point: the run waits for the say,
//   pumps a quarter second so the handler is past the say's CheckRun and deep in the loop
//   before the hold is set, suspends the script so the hibernate the capture forces cannot
//   be resumed away before the truth reads (ResumeEx is reached only past RunOne's
//   m_SuspendCount test, XMRInstRun.cs 257-261 and 303-320), and captures while the
//   handler is in flight. The capture sets suspendOnCheckRunHold before it takes m_RunLock
//   (XMRInstCapture.cs 75-79 — the pin's own comment: the hold makes CheckRun "suspend and
//   return out so RunOne() will release the lock asap"), and RunOne holds that lock while
//   the handler runs, so the freeze always completes before the capture reads anything:
//   CheckRunWork turns the hold into callMode SAVE and a thrown StackHibernateException
//   (XMRInstRun.cs 932-968), the unwind captures the frames via CaptureStackFrame
//   (XMRInstAbstract.cs 645) as StartEx swallows the hibernate (XMRScriptUThread.cs 50-54),
//   and MigrateOutEventHandler writes them after the arrays, terminated by the empty string
//   (XMRInstAbstract.cs 1497-1507). The frozen frame sits at the loop's one back-edge call
//   label — a codegen constant — and the only values its save slots hold are constants (the
//   touch's count), so the recording's frames are identical run to run; a loop with a
//   changing counter could not do that, for the back-edge label saves the live counter at
//   whatever value the machine's speed had it at when the hold landed. The run reads the
//   stackFrames chain back (a public field, XMRInstAbstract.cs 449) and fails unless it
//   holds at least one frame and the instance is in touch_start (eventcode 21,
//   MMRScriptEventCode.cs 68): the refusal Ferroan owes is proved against a capture that
//   really carries frames. The capture's wrapper also carries the top-level <DetectArray>
//   here — m_DetectParams is the spinning touch's record and eventCode is not None, so
//   RunOne's finally clause does not clear it — which is the only way a real capture
//   carries detect data at all, since an idle one never does.
//
// The recording's first three lines are the pin and the SHA-256 of the two scripts. Then
// one "section <name>" line per section, and inside a section a keyword, a tab and
// tab-separated fields:
//
//   item, asset, requested, held   the run's own ends: the item and asset the script was
//                                  rezzed under, the engine CreateScriptInstances was asked
//                                  for and the engine the scene's script-module walk reports
//                                  holding the item (the region's own choice, the same walk
//                                  the restored-queue run records)
//   state, running, eventcode, statecode, dogblinit, new-state-code,
//   migration-version, dequeued, source-hash
//                                  the instance's own fields at the capture: the state name
//                                  by the compiler's table, m_Running, eventCode, stateCode,
//                                  doGblInit, newStateCode, the writer's migrationVersion
//                                  (XMRInstMain.cs 164), m_InstEHEvent (the count the run
//                                  loop keeps of the events it took off the queue) and
//                                  m_ObjCode.sourceHash (what the capture's SourceHash
//                                  attribute carries, XMRInstCapture.cs 69)
//   perms-granter, perms-mask      m_Item.PermsGranter and .PermsMask — what the wrapper's
//                                  <Permissions> carries and what the capture writes
//                                  (XMRInstCapture.cs 126-135)
//   eh-args, eh-arg                the instance's ehArgs — the arguments of the last event
//                                  the run loop started a handler for — as a count (or
//                                  "null") and one line per element: its CLR type and its
//                                  text
//   stackframes, frame             the stackFrames chain: its length, then one line per
//                                  frame, its function name and call number. The queued
//                                  section requires zero; the frames section requires at
//                                  least one
//   detect, detectrec              the top-level m_DetectParams, read by reflection (the
//                                  field is private, XMRInstMain.cs 112): its count and one
//                                  line per record in the ten fields the wrapper's
//                                  <DetectArray> carries (XMRInstCapture.cs 253-301), in the
//                                  writer's order: key, offset, link number, group, name,
//                                  owner, position, rotation, type, velocity
//   arraynull, arraylen, kept      the instance's own global arrays (glblVars,
//                                  XMRInstAbstract.cs 43-63): one arraynull or arraylen line
//                                  per each of the eleven slots in SendArrays' order, and one
//                                  kept line per entry the run considers held — every
//                                  non-zero integer, every non-zero float, every non-null
//                                  string and every non-zero vector — as array, index and
//                                  text. The seven slot kinds a small script holds nothing
//                                  of are required null or empty, and the run fails if the
//                                  compiler put anything in them
//   plugins, pluginentry           AsyncCommandManager.GetSerializationData's flat list for
//                                  the item (AsyncCommandManager.cs 391-423) — the writer's
//                                  own input — as its total and one line per entry: its CLR
//                                  type and its text, which is what the capture's <Plugins>
//                                  elements carry (XMRInstCapture.cs 321-343)
//   said                           the channel-0 lines the script spoke, in order
//   queue, qevent, qparam, qdetect the instance's own m_EventQueue, front first, under its
//                                  lock: the count, then one qevent per event (index, name,
//                                  parameter count, detect count), one qparam per parameter
//                                  (event index, parameter index, CLR type, text) and one
//                                  qdetect per detect record in the ten fields above
//   scrp-time                      "normalized": the capture's <scrpTime> text is the wall
//                                  clock (Util.GetTimeStampMS minus the script's timer base,
//                                  XMRInstCapture.cs 110-116), so the run replaces it with
//                                  0 before recording. It is the one element of the capture
//                                  that moves between runs; the run requires it present, so
//                                  a capture without it fails rather than recording a
//                                  document shape the pin never writes
//   capture                        the GetXMLState document itself — the <State
//                                  Engine="YEngine" UUID Asset> envelope around the
//                                  <ScriptState>, normalized as above, on one line
//   document                       the SHA-256 of that normalized capture text, so the Rust
//                                  side can prove it extracted the line whole
//
// The queued section's script (snapshot.lsl) declares an integer, a float, a string and a
// vector global, sets them in state_entry, arms one listen and says "entry"; its
// touch_start says "touch <count>" and never runs, the touches only queueing. The frames
// section's script (snapshot-frames.lsl) declares no globals, says "entry" in state_entry
// and spins in touch_start. Both declare an empty changed(integer) handler: a fresh instance on
// StateSource.RegionStart posts the region-start changed itself (XMRInstCtor.cs 419-420),
// and PostEvent drops an event the script declares no handler for in any state
// (XMRInstRun.cs 56-60) — the handler is what puts the engine's own event on the queue, and
// it says nothing, so the recording's said lines stay the handlers that run their own. Both
// scripts are rezzed under pinned item and asset ids no other set of this tool pins, and the
// touches come from a pinned presence the scene knows, so BuildTouchDetectParams' Populate
// path fills the detect record's name, group, owner, position, rotation, type and velocity
// off it (XMREvents.cs 158-172, Helpers.cs).
//
// The capture's remaining elements are the pin's own and move with it: SourceHash is the
// compiled object's (the run records the instance's, and the capture's must equal it —
// the Rust side compares), GlobalsSignature and ApiFingerprint are the engine's
// fingerprints, and LHeapUse is written only when the local heap is in use. The verify
// action regenerates every set and diffs, which is what proves those figures are stable
// across runs on one pin.

namespace Ferroan.ScriptOracle;

using IScriptModule = OpenSim.Region.Framework.Interfaces.IScriptModule;
using XMRInst = OpenSim.Region.ScriptEngine.Yengine.XMRInstance;
using XMRStackFrame = OpenSim.Region.ScriptEngine.Yengine.XMRStackFrame;
using Detect = OpenSim.Region.ScriptEngine.Shared.DetectParams;
using Queued = OpenSim.Region.ScriptEngine.Shared.EventParams;
using AsyncCommandManager = OpenSim.Region.ScriptEngine.Shared.Api.AsyncCommandManager;
// The LSL_Types composites, not OpenMetaverse's: the global usings bring OpenMetaverse in,
// and these two names would otherwise read as the wire types.
using LSLQuat = OpenSim.Region.ScriptEngine.Shared.LSL_Types.Quaternion;
using LSLVec = OpenSim.Region.ScriptEngine.Shared.LSL_Types.Vector3;

internal static partial class Program
{
    private sealed class SnapshotSet : RecordingSet
    {
        public override string Name => "snapshot";

        // The yengine flag does not reach this set: it stands YEngine up on its own harness
        // whatever the command line asked for, because both runs are of YEngine's own writer,
        // so its files are the same under --yengine as without (as the restored-queue and
        // plugins runs do).
        public override string Record(string revision, bool yengine) => RunSnapshot(revision);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("snapshot.lsl", SnapshotScript),
                ("snapshot-frames.lsl", FramesScript),
            };
    }

    // ── The snapshot wrapper and the frame refusal (P4.24c) ───────────────────

    // The engine name the runs ask for and require the item on: YEngine.ScriptEngineName
    // (XMREngine.cs 1107-1112), the same name the capture's <ScriptState Engine> and the
    // <State Engine> envelope carry.
    private const string SnapshotEngineName = "YEngine";

    // The two runs' items and assets, and the two touches' presences, pinned so the captures
    // and the recordings reproduce. No other set of this tool may pin one of them: the
    // harness's asset service is shared by every run of one process, so two runs that pin one
    // asset id leave the later run's load reading the earlier run's text. The queued run's
    // ids are free of every id any other set pins (the restored-queue run holds …6a6a, …7c7c,
    // …8c8c and …9d9d; the variables run …6767, …7777, …8888 and …9898; the detect run's
    // toucher …5555), and the frames run's and the second toucher's are free the same way.
    private static readonly UUID SnapshotItem = new("00000000-0000-0000-0000-000000002791");
    private static readonly UUID SnapshotAsset = new("00000000-0000-0000-0000-000000002792");
    private static readonly UUID FramesItem = new("00000000-0000-0000-0000-00000000a1a1");
    private static readonly UUID FramesAsset = new("00000000-0000-0000-0000-00000000b2b2");
    private static readonly UUID SnapshotToucherId = new("00000000-0000-0000-0000-00000000c3c3");
    private static readonly UUID FramesToucherId = new("00000000-0000-0000-0000-00000000d4d4");
    private static readonly Vector3 SnapshotToucherAt = new(12.5f, 45f, 23f);
    private static readonly Vector3 FramesToucherAt = new(12.5f, 55f, 23f);

    /// <summary>
    /// The queued section's script: four globals set in state_entry, one listen, one say. The
    /// touch handler exists and says, but never runs in this section — the touches only queue.
    /// The values are the ones exactly representable at the round-trip text both sides write,
    /// as the fixture rules require.
    ///
    /// The empty changed handler is the engine's own region-start event's ticket in: a fresh
    /// instance on StateSource.RegionStart posts the changed itself (XMRInstCtor.cs 419-420),
    /// and PostEvent drops an event the script declares no handler for in any state
    /// (XMRInstRun.cs 56-60, m_HaveEventHandlers) — without the handler the changed is never
    /// queued and the run loop takes one event off the queue, not two. The handler says
    /// nothing, so the section's said lines stay the handlers that run their own.
    /// </summary>
    private const string SnapshotScript =
        "integer gCount = 0;\n"
        + "float gRate = 0.0;\n"
        + "string gLabel = \"\";\n"
        + "vector gOffset = <0, 0, 0>;\n"
        + "\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        gCount = 42;\n"
        + "        gRate = 1.5;\n"
        + "        gLabel = \"hi\";\n"
        + "        gOffset = <1, 2, 3>;\n"
        + "        llListen(8, \"\", NULL_KEY, \"\");\n"
        + "        llSay(0, \"entry\");\n"
        + "    }\n"
        + "    changed(integer mask)\n"
        + "    {\n"
        + "    }\n"
        + "    touch_start(integer count)\n"
        + "    {\n"
        + "        llSay(0, \"touch \" + (string)count);\n"
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The frames section's script: no globals, one say in state_entry, and a touch handler
    /// that says "spin start" and then spins in an empty infinite loop. Every loop
    /// back-edge carries a generated CheckRun (MMRScriptCodeGen.cs 3508), so while the
    /// handler spins the capture's hold — set before the capture takes the run lock, and
    /// taken by the engine's own liveness point, the back-edge CheckRun that exists to
    /// suspend a spinning script (XMRInstAbstract.cs 629-633) — can land nowhere else, and
    /// the only values the frame saved at that one constant call label holds are constants
    /// (the touch's count), so the recorded frame and its blob are identical run to run. A
    /// wall-clock spin could not do that — every call offered its own weave point, so the
    /// hold landed wherever the machine happened to be, and the live wall-clock temporaries
    /// went into the saved objects; a counting loop could not either — its back-edge label
    /// saves the live counter at whatever value the machine's speed had it at when the hold
    /// landed. The spin lasts from the first say to the freeze: the run's quarter-second
    /// pump bounds it, and the engine suspends the script the moment the hold lands. The
    /// empty changed handler is the region-start event's ticket in, as the queued section's
    /// doc says.
    /// </summary>
    private const string FramesScript =
        "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"entry\");\n"
        + "    }\n"
        + "    changed(integer mask)\n"
        + "    {\n"
        + "    }\n"
        + "    touch_start(integer count)\n"
        + "    {\n"
        + "        llSay(0, \"spin start\");\n"
        + "        while (1)\n"
        + "        {\n"
        + "        }\n"
        + "    }\n"
        + "}\n";

    /// <summary>One stack frame as the recording's line carries it.</summary>
    private sealed record SnapshotFrame(string FuncName, int CallNo);

    /// <summary>
    /// P4.24c's recording: the two sections in order, then the pin and the two scripts'
    /// hashes ahead of them.
    /// </summary>
    private static string RunSnapshot(string revision)
    {
        Section queued = SnapshotQueuedSection();
        Section frames = RunFramesSection();

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SnapshotScript))));
        Line(sb, "frames-script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(FramesScript))));
        sb.Append(queued.Body);
        sb.Append(frames.Body);
        return sb.ToString();
    }

    // ── The queued section ────────────────────────────────────────────────────

    /// <summary>
    /// The frameless capture: a suspended script with two touches on its queue, one listen
    /// re-armed and four globals held, captured between events. Every require below is the
    /// section's premise: if any of them fails, the capture is not the document this row's
    /// clean-parse evidence claims it is, and the run stops rather than recording it.
    /// </summary>
    private static Section SnapshotQueuedSection()
    {
        using var h = new SchedulerHarness(withYEngine: true);
        RequireSnapshot(h.YEngine is not null, "the snapshot run needs YEngine on the scene");

        TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, h.Prim, SnapshotItem, SnapshotAsset, "snapshot", SnapshotScript);
        int started = h.Prim.ParentGroup.CreateScriptInstances(0, false, SnapshotEngineName, 0);
        RequireSnapshot(started == 1, "the region started " + started + " scripts, not one");
        RequireSnapshot(
            h.YEngine.ResumeScript(SnapshotItem),
            "YEngine refused to resume the queued-section script");
        XMRInst instance = h.YEngine.GetInstance(SnapshotItem);
        RequireSnapshot(instance is not null,
            "YEngine holds no instance for the queued-section item");

        if (!h.PumpUntil(() => SnapshotSaid(h, "entry"), Cap))
            throw new InvalidOperationException(
                "the queued-section script never finished state_entry: " + h.Diagnose(SnapshotItem));
        // The region-start changed follows state_entry; wait for the run loop to take it so
        // the instance is idle at the suspend below, as the section's premise needs.
        if (!h.PumpUntil(() => instance.m_InstEHEvent == 2, Cap))
            throw new InvalidOperationException(
                "the queued-section run loop never took the region-start changed: it dequeued "
                + instance.m_InstEHEvent);

        (string engine, bool running) = SnapshotHeldScript(h, SnapshotItem);
        RequireSnapshot(running, "the queued-section script is not running after its state_entry");

        RequireSnapshot(
            h.YEngine.SuspendScript(SnapshotItem),
            "YEngine refused to suspend the queued-section script");
        TestClient toucher = Viewer(h, SnapshotToucherId, SnapshotToucherAt);
        SurfaceTouchEventArgs surface = new()
        {
            FaceIndex = 2,
            STCoord = new Vector3(0.25f, 0.75f, 0f),
            UVCoord = new Vector3(0.5f, 0.25f, 0f),
        };
        h.Scene.EventManager.TriggerObjectGrab(
            h.Prim.LocalId, h.Prim.LocalId, Vector3.Zero, toucher, surface);
        h.Scene.EventManager.TriggerObjectGrab(
            h.Prim.LocalId, h.Prim.LocalId, Vector3.Zero, toucher, surface);

        if (!h.PumpUntil(() => SnapshotReadQueue(instance).Count == 2, Cap))
            throw new InvalidOperationException(
                "the suspended script never queued both touches: the queue holds "
                + SnapshotReadQueue(instance).Count);
        h.PumpFor(TimeSpan.FromMilliseconds(200));

        string capture = SnapshotNormalize(h.YEngine.GetXMLState(SnapshotItem));

        // The truth, read off the instance at the capture.
        string state = SnapshotStateName(instance);
        RequireSnapshot(state == "default", "the queued-section script is in " + state);
        RequireSnapshot(instance.m_Running, "the queued-section script is not running");
        RequireSnapshot((int)instance.eventCode == -1,
            "the queued-section script is mid-event: eventcode " + (int)instance.eventCode);
        RequireSnapshot(instance.stateCode == 0, "the queued-section script is in state " + instance.stateCode);
        RequireSnapshot(instance.m_InstEHEvent == 2,
            "the queued-section run loop took " + instance.m_InstEHEvent + " events, not 2");
        List<SnapshotFrame> frames = SnapshotFrames(instance);
        RequireSnapshot(frames.Count == 0,
            "the queued-section capture is not frameless: " + frames.Count + " frames on the chain");
        Detect[] topDetect = SnapshotTopDetect(instance);
        RequireSnapshot(topDetect is null,
            "the queued-section instance holds " + (topDetect?.Length ?? -1) + " top-level detect records at the capture");
        List<Queued> queue = SnapshotReadQueue(instance);
        RequireSnapshot(queue.Count == 2, "the queue holds " + queue.Count + " events, not 2");
        // The block is the tag, the entry count and the entries (AsyncCommandManager.cs
        // 391-403); the script arms one listen, so the block must open with "listener" and
        // its length must be the count plus two. How many entries one listen serializes to is
        // the engine's own business, and the recording carries every one of them.
        object[] pluginData = AsyncCommandManager.GetSerializationData(h.YEngine, SnapshotItem);
        RequireSnapshot(
            pluginData.Length >= 3
                && (string)pluginData[0] == "listener"
                && (int)pluginData[1] >= 1
                && (int)pluginData[1] + 2 == pluginData.Length,
            "the queued-section script's plugins are not one listener block: "
                + pluginData.Length + " entries");

        var sb = new StringBuilder();
        Line(sb, "section queued");
        SnapshotHead(sb, SnapshotItem, SnapshotAsset, engine, state, instance);
        SnapshotFramesLines(sb, frames);
        SnapshotTopDetectLines(sb, topDetect);
        SnapshotGlobalsLines(sb, instance);
        Line(sb, "plugins\t" + pluginData.Length.ToString(CultureInfo.InvariantCulture));
        for (int k = 0; k < pluginData.Length; k++)
            Line(sb, "pluginentry\t" + k.ToString(CultureInfo.InvariantCulture)
                + "\t" + pluginData[k].GetType().FullName
                + "\t" + SnapshotValueText(pluginData[k]));
        foreach ((int channel, string message) in h.SaidOn)
        {
            RequireSnapshot(channel == 0, "the queued-section script said on channel " + channel);
            Line(sb, "said\t" + message);
        }
        RequireSnapshot(h.SaidOn.Count == 1 && h.SaidOn[0].Message == "entry",
            "the queued-section script said " + h.SaidOn.Count + " lines, not the one entry");
        SnapshotQueueLines(sb, queue);
        Line(sb, "scrp-time\tnormalized");
        Line(sb, "capture\t" + capture);
        Line(sb, "document\t" + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(capture))));
        return new Section(engine, sb.ToString());
    }

    // ── The frames section ────────────────────────────────────────────────────

    /// <summary>
    /// The frames capture: a script hibernated inside its touch_start handler, with the
    /// handler's detect record still held. The section fails unless the chain carries frames
    /// and the instance is in touch_start — the refusal Ferroan owes is only evidence against
    /// a capture that really carries them.
    /// </summary>
    private static Section RunFramesSection()
    {
        using var h = new SchedulerHarness(withYEngine: true);
        RequireSnapshot(h.YEngine is not null, "the snapshot run needs YEngine on the scene");

        TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, h.Prim, FramesItem, FramesAsset, "snapshot-frames", FramesScript);
        int started = h.Prim.ParentGroup.CreateScriptInstances(0, false, SnapshotEngineName, 0);
        RequireSnapshot(started == 1, "the region started " + started + " scripts, not one");
        RequireSnapshot(
            h.YEngine.ResumeScript(FramesItem),
            "YEngine refused to resume the frames-section script");
        XMRInst instance = h.YEngine.GetInstance(FramesItem);
        RequireSnapshot(instance is not null,
            "YEngine holds no instance for the frames-section item");

        if (!h.PumpUntil(() => SnapshotSaid(h, "entry"), Cap))
            throw new InvalidOperationException(
                "the frames-section script never finished state_entry: " + h.Diagnose(FramesItem));
        // The region-start changed follows state_entry; wait for the run loop to take it so
        // the grab below lands on an idle script and its touch is the third event dequeued.
        if (!h.PumpUntil(() => instance.m_InstEHEvent == 2, Cap))
            throw new InvalidOperationException(
                "the frames-section run loop never took the region-start changed: it dequeued "
                + instance.m_InstEHEvent);

        (string engine, bool running) = SnapshotHeldScript(h, FramesItem);
        RequireSnapshot(running, "the frames-section script is not running");

        TestClient toucher = Viewer(h, FramesToucherId, FramesToucherAt);
        SurfaceTouchEventArgs surface = new()
        {
            FaceIndex = 2,
            STCoord = new Vector3(0.25f, 0.75f, 0f),
            UVCoord = new Vector3(0.5f, 0.25f, 0f),
        };
        h.Scene.EventManager.TriggerObjectGrab(
            h.Prim.LocalId, h.Prim.LocalId, Vector3.Zero, toucher, surface);
        if (!h.PumpUntil(() => SnapshotSaid(h, "spin start"), Cap))
            throw new InvalidOperationException(
                "the frames-section touch never started: " + h.Diagnose(FramesItem));
        // Let the handler take the first say's own CheckRun and get deep into the loop before
        // the hold is set: the back-edge CheckRun is the one point the hold can then be taken
        // at, and a quarter second of spinning leaves no doubt the say's point is behind us.
        h.PumpFor(TimeSpan.FromMilliseconds(250));

        // Suspend before the capture: the hibernate the capture forces leaves the handler
        // hibernated, and a suspended script's RunOne answers SUSPENDED at its first test, so
        // nothing resumes the handler and pops the frames before the truth reads below.
        RequireSnapshot(
            h.YEngine.SuspendScript(FramesItem),
            "YEngine refused to suspend the frames-section script");
        string capture = SnapshotNormalize(h.YEngine.GetXMLState(FramesItem));

        // The truth, read off the instance at the capture.
        string state = SnapshotStateName(instance);
        RequireSnapshot(state == "default", "the frames-section script is in " + state);
        RequireSnapshot(instance.m_Running, "the frames-section script is not running");
        RequireSnapshot((int)instance.eventCode == 21,
            "the frames-section capture is not inside touch_start: eventcode " + (int)instance.eventCode);
        List<SnapshotFrame> frames = SnapshotFrames(instance);
        RequireSnapshot(frames.Count >= 1,
            "the frames-section capture carries no stack frames — the handler was not in flight");
        Detect[] topDetect = SnapshotTopDetect(instance);
        RequireSnapshot(topDetect is not null && topDetect.Length == 1,
            "the frames-section instance holds " + (topDetect?.Length ?? -1)
            + " top-level detect records, not the spinning touch's one");
        RequireSnapshot(SnapshotReadQueue(instance).Count == 0,
            "the frames-section queue is not empty at the capture");
        object[] pluginData = AsyncCommandManager.GetSerializationData(h.YEngine, FramesItem);
        RequireSnapshot(pluginData.Length == 0,
            "the frames-section script holds " + pluginData.Length + " plugin entries");

        var sb = new StringBuilder();
        Line(sb, "section frames");
        SnapshotHead(sb, FramesItem, FramesAsset, engine, state, instance);
        SnapshotFramesLines(sb, frames);
        SnapshotTopDetectLines(sb, topDetect);
        SnapshotGlobalsLines(sb, instance);
        Line(sb, "plugins\t" + pluginData.Length.ToString(CultureInfo.InvariantCulture));
        foreach ((int channel, string message) in h.SaidOn)
        {
            RequireSnapshot(channel == 0, "the frames-section script said on channel " + channel);
            Line(sb, "said\t" + message);
        }
        RequireSnapshot(
            h.SaidOn.Count == 2 && h.SaidOn[0].Message == "entry" && h.SaidOn[1].Message == "spin start",
            "the frames-section script said " + h.SaidOn.Count + " lines, not entry and spin start");
        Line(sb, "queue\t0");
        Line(sb, "scrp-time\tnormalized");
        Line(sb, "capture\t" + capture);
        Line(sb, "document\t" + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(capture))));
        return new Section(engine, sb.ToString());
    }

    // ── The section's shared reads ────────────────────────────────────────────

    /// <summary>
    /// Which script engine the region placed the item on, and whether it is running: every
    /// script module registered on the scene, each asked whether it holds the item — the
    /// region's own walk (SceneBase.cs 505 and the saved-state lookup in Scene.Inventory.cs),
    /// so the name is the region's choice and not a label this run puts on its own. Exactly
    /// one module may hold the item, and it has to be YEngine: the capture is YEngine's
    /// writer's output, and an engine that is not YEngine would make every line below mean
    /// something else.
    /// </summary>
    private static (string Engine, bool Running) SnapshotHeldScript(SchedulerHarness h, UUID item)
    {
        string held = null;
        bool running = false;
        foreach (IScriptModule module in h.Scene.RequestModuleInterfaces<IScriptModule>())
        {
            if (!module.HasScript(item, out bool moduleRunning)) continue;
            RequireSnapshot(held is null,
                "both " + held + " and " + module.ScriptEngineName + " hold the item");
            held = module.ScriptEngineName;
            running = moduleRunning;
        }
        RequireSnapshot(held == SnapshotEngineName,
            "the region placed the script on " + held + ", not on " + SnapshotEngineName);
        return (held!, running);
    }

    /// <summary>The instance's own fields every section records: state, running, eventcode,
    /// statecode, dogblinit, new-state-code, migration-version, dequeued, source-hash,
    /// permissions and ehArgs.</summary>
    private static void SnapshotHead(
        StringBuilder sb, UUID item, UUID asset, string engine, string state, XMRInst instance)
    {
        Line(sb, "item\t" + item);
        Line(sb, "asset\t" + asset);
        Line(sb, "source-hash\t" + instance.m_ObjCode.sourceHash);
        Line(sb, "requested\t" + SnapshotEngineName);
        Line(sb, "held\t" + engine);
        Line(sb, "state\t" + state);
        Line(sb, "running\t" + (instance.m_Running ? "true" : "false"));
        Line(sb, "eventcode\t" + ((int)instance.eventCode).ToString(CultureInfo.InvariantCulture));
        Line(sb, "statecode\t" + instance.stateCode.ToString(CultureInfo.InvariantCulture));
        Line(sb, "dogblinit\t" + (instance.doGblInit ? "true" : "false"));
        Line(sb, "new-state-code\t" + instance.newStateCode.ToString(CultureInfo.InvariantCulture));
        Line(sb, "migration-version\t"
            + XMRInst.migrationVersion.ToString(CultureInfo.InvariantCulture));
        Line(sb, "dequeued\t" + instance.m_InstEHEvent.ToString(CultureInfo.InvariantCulture));
        Line(sb, "perms-granter\t" + instance.m_Item.PermsGranter);
        Line(sb, "perms-mask\t" + instance.m_Item.PermsMask.ToString(CultureInfo.InvariantCulture));
        object[] ehArgs = instance.ehArgs;
        if (ehArgs is null)
        {
            Line(sb, "eh-args\tnull");
        }
        else
        {
            Line(sb, "eh-args\t" + ehArgs.Length.ToString(CultureInfo.InvariantCulture));
            for (int k = 0; k < ehArgs.Length; k++)
                Line(sb, "eh-arg\t" + k.ToString(CultureInfo.InvariantCulture)
                    + "\t" + (ehArgs[k]?.GetType().FullName ?? "null")
                    + "\t" + SnapshotValueText(ehArgs[k]));
        }
    }

    /// <summary>The stackFrames chain as its lines: the count, then one line per frame.</summary>
    private static void SnapshotFramesLines(StringBuilder sb, List<SnapshotFrame> frames)
    {
        Line(sb, "stackframes\t" + frames.Count.ToString(CultureInfo.InvariantCulture));
        for (int k = 0; k < frames.Count; k++)
            Line(sb, "frame\t" + k.ToString(CultureInfo.InvariantCulture)
                + "\t" + frames[k].FuncName
                + "\t" + frames[k].CallNo.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>The top-level m_DetectParams as its lines: the count, then one line per
    /// record in the writer's ten fields.</summary>
    private static void SnapshotTopDetectLines(StringBuilder sb, Detect[] records)
    {
        Line(sb, "detect\t" + (records?.Length ?? 0).ToString(CultureInfo.InvariantCulture));
        if (records is null) return;
        for (int j = 0; j < records.Length; j++)
            Line(sb, SnapshotDetectLine(0, j + 1, records[j], "detectrec"));
    }

    /// <summary>The instance's own queue, front first, under the lock the engine takes for it
    /// (XMRInstMain.cs 138-142).</summary>
    private static List<Queued> SnapshotReadQueue(XMRInst instance)
    {
        var queue = new List<Queued>();
        lock (instance.m_QueueLock)
        {
            foreach (Queued evt in instance.m_EventQueue)
                queue.Add(evt);
        }
        return queue;
    }

    /// <summary>The queue as its lines: the count, then one qevent per event, its qparam
    /// lines and its qdetect lines.</summary>
    private static void SnapshotQueueLines(StringBuilder sb, List<Queued> queue)
    {
        Line(sb, "queue\t" + queue.Count.ToString(CultureInfo.InvariantCulture));
        for (int i = 0; i < queue.Count; i++)
        {
            Queued evt = queue[i];
            RequireSnapshot(evt.EventName == "touch_start",
                "queue event " + (i + 1) + " is " + evt.EventName + ", not the queued touch_start");
            RequireSnapshot(evt.Params is not null && evt.Params.Length == 1,
                "queue event " + (i + 1) + " carries "
                + (evt.Params?.Length.ToString(CultureInfo.InvariantCulture) ?? "no")
                + " parameters, not the one the grab path posts");
            RequireSnapshot(evt.DetectParams is not null && evt.DetectParams.Length == 1,
                "queue event " + (i + 1) + " carries "
                + (evt.DetectParams?.Length.ToString(CultureInfo.InvariantCulture) ?? "no")
                + " detect records, not the one the grab path builds");

            Line(sb, "qevent\t" + (i + 1).ToString(CultureInfo.InvariantCulture)
                + "\t" + evt.EventName
                + "\t" + evt.Params.Length.ToString(CultureInfo.InvariantCulture)
                + "\t" + evt.DetectParams.Length.ToString(CultureInfo.InvariantCulture));

            for (int p = 0; p < evt.Params.Length; p++)
            {
                // The parameter is the grab path's own one-object array (XMREvents.cs 46 and
                // 179): an int 1 under its CLR type. A type the formatter does not know stops
                // the run rather than being written as a guess.
                RequireSnapshot(evt.Params[p] is int,
                    "queue event " + (i + 1) + " parameter " + (p + 1) + " is a "
                    + (evt.Params[p]?.GetType().Name ?? "null") + ", not an int");
                Line(sb, "qparam\t" + (i + 1).ToString(CultureInfo.InvariantCulture)
                    + "\t" + p.ToString(CultureInfo.InvariantCulture)
                    + "\t" + evt.Params[p].GetType().FullName
                    + "\t" + SnapshotValueText(evt.Params[p]));
            }

            for (int d = 0; d < evt.DetectParams.Length; d++)
                Line(sb, SnapshotDetectLine(i + 1, d + 1, evt.DetectParams[d], "qdetect"));
        }
    }

    /// <summary>One detect record as its line: the index pair, then the ten fields the
    /// wrapper carries (XMRInstCapture.cs 253-301), in the writer's order. The name is a
    /// scene string; a tab in it would break the line's separation, so the run fails on one
    /// rather than recording a line no reader can split.</summary>
    private static string SnapshotDetectLine(int eventIndex, int recordIndex, Detect detect, string keyword)
    {
        RequireSnapshot(detect.Name is not null && detect.Name.IndexOf('\t') < 0,
            "the detect record's name carries a tab or is null");
        return keyword + "\t" + eventIndex.ToString(CultureInfo.InvariantCulture)
            + "\t" + recordIndex.ToString(CultureInfo.InvariantCulture)
            + "\t" + detect.Key
            + "\t" + Vec(detect.OffsetPos)
            + "\t" + detect.LinkNum.ToString(CultureInfo.InvariantCulture)
            + "\t" + detect.Group
            + "\t" + detect.Name
            + "\t" + detect.Owner
            + "\t" + Vec(detect.Position)
            + "\t" + Quat(detect.Rotation)
            + "\t" + detect.Type.ToString(CultureInfo.InvariantCulture)
            + "\t" + Vec(detect.Velocity);
    }

    /// <summary>
    /// The instance's own global arrays as their lines: one arraynull or arraylen line per
    /// each of the eleven slots in SendArrays' order (XMRInstAbstract.cs, SendArrays), and one
    /// kept line per entry the four script-typed slots hold that is not their default — every
    /// non-zero integer, every non-zero float, every non-null string and every non-zero vector.
    /// The seven slot kinds a small script holds nothing of are required null or empty: if the
    /// compiler put anything in them, the run fails here rather than recording a kept shape the
    /// Rust side would have to guess.
    /// </summary>
    private static void SnapshotGlobalsLines(StringBuilder sb, XMRInst instance)
    {
        OpenSim.Region.ScriptEngine.Yengine.XMRInstArrays arrays = instance.glblVars;

        SnapshotSlot(sb, "arr", arrays.iarArrays is null, arrays.iarArrays?.Length ?? 0);
        SnapshotSlot(sb, "chars", arrays.iarChars is null, arrays.iarChars?.Length ?? 0);
        if (arrays.iarFloats is not null)
        {
            SnapshotSlot(sb, "floats", false, arrays.iarFloats.Length);
            for (int i = 0; i < arrays.iarFloats.Length; i++)
                if (arrays.iarFloats[i] != 0)
                    Line(sb, "kept\tfloats\t" + i.ToString(CultureInfo.InvariantCulture)
                        + "\t" + Num(arrays.iarFloats[i]));
        }
        else SnapshotSlot(sb, "floats", true, 0);
        if (arrays.iarIntegers is not null)
        {
            SnapshotSlot(sb, "integers", false, arrays.iarIntegers.Length);
            for (int i = 0; i < arrays.iarIntegers.Length; i++)
                if (arrays.iarIntegers[i] != 0)
                    Line(sb, "kept\tintegers\t" + i.ToString(CultureInfo.InvariantCulture)
                        + "\t" + arrays.iarIntegers[i].ToString(CultureInfo.InvariantCulture));
        }
        else SnapshotSlot(sb, "integers", true, 0);

        SnapshotSlot(sb, "lists", arrays.iarLists is null, arrays.iarLists?.Length ?? 0);
        SnapshotSlot(sb, "objects", arrays.iarObjects is null, arrays.iarObjects?.Length ?? 0);
        SnapshotSlot(sb, "rotations", arrays.iarRotations is null, arrays.iarRotations?.Length ?? 0);
        if (arrays.iarStrings is not null)
        {
            SnapshotSlot(sb, "strings", false, arrays.iarStrings.Length);
            for (int i = 0; i < arrays.iarStrings.Length; i++)
                if (arrays.iarStrings[i] is not null)
                {
                    RequireSnapshot(arrays.iarStrings[i].IndexOf('\t') < 0,
                        "a global string carries a tab");
                    Line(sb, "kept\tstrings\t" + i.ToString(CultureInfo.InvariantCulture)
                        + "\t" + arrays.iarStrings[i]);
                }
        }
        else SnapshotSlot(sb, "strings", true, 0);

        if (arrays.iarVectors is not null)
        {
            SnapshotSlot(sb, "vectors", false, arrays.iarVectors.Length);
            for (int i = 0; i < arrays.iarVectors.Length; i++)
            {
                LSLVec v = arrays.iarVectors[i];
                if (v.x != 0 || v.y != 0 || v.z != 0)
                    Line(sb, "kept\tvectors\t" + i.ToString(CultureInfo.InvariantCulture)
                        + "\t" + Vec(v));
            }
        }
        else SnapshotSlot(sb, "vectors", true, 0);

        SnapshotSlot(sb, "sdt-objects", arrays.iarSDTClObjs is null, arrays.iarSDTClObjs?.Length ?? 0);
        SnapshotSlot(sb, "sdt-interfaces", arrays.iarSDTIntfObjs is null,
            arrays.iarSDTIntfObjs?.Length ?? 0);
    }

    /// <summary>One slot's length line: arraynull when the instance holds no array of the kind,
    /// arraylen otherwise. A non-empty array of a kind the four script slots do not cover is
    /// the caller's to require empty; this writes the shape only.</summary>
    private static void SnapshotSlot(StringBuilder sb, string kind, bool null_, int len)
    {
        RequireSnapshot(null_ || len == 0 || kind is "integers" or "floats" or "strings" or "vectors",
            "the instance holds a non-empty " + kind + " array the run does not read entries from");
        if (null_) Line(sb, "arraynull\t" + kind);
        else Line(sb, "arraylen\t" + kind + "\t" + len.ToString(CultureInfo.InvariantCulture));
    }

    // ── The capture and the small readers ─────────────────────────────────────

    /// <summary>
    /// The capture as the recording carries it: GetXMLState's answer, with the <scrpTime>
    /// text — the wall clock at the capture, XMRInstCapture.cs 110-116 — replaced by 0. That
    /// is the one element that moves between runs; the element itself is required present, so
    /// a capture without it fails rather than recording a shape the pin never writes. The
    /// result must be one line: the recording separates fields by tabs and the capture is one
    /// field, and .NET's XmlDocument writes the programmatically built document without
    /// formatting whitespace.
    /// </summary>
    private static string SnapshotNormalize(string capture)
    {
        RequireSnapshot(!string.IsNullOrEmpty(capture), "GetXMLState answered empty");
        RequireSnapshot(capture.IndexOf('\n') < 0 && capture.IndexOf('\r') < 0,
            "the capture is not one line");
        const string open = "<scrpTime>";
        const string close = "</scrpTime>";
        int at = capture.IndexOf(open, StringComparison.Ordinal);
        RequireSnapshot(at >= 0, "the capture carries no <scrpTime>");
        int end = capture.IndexOf(close, at + open.Length, StringComparison.Ordinal);
        RequireSnapshot(end > at, "the capture's <scrpTime> is not closed");
        string normalized = capture[..(at + open.Length)] + "0" + capture[end..];
        RequireSnapshot(normalized.IndexOf('\t') < 0,
            "the capture carries a tab, which the recording's separation cannot carry");
        return normalized;
    }

    /// <summary>The state the instance is in, by the compiler's own name table.</summary>
    private static string SnapshotStateName(XMRInst instance)
    {
        string[] names = instance.m_ObjCode.stateNames;
        return instance.stateCode >= 0 && instance.stateCode < names.Length
            ? names[instance.stateCode]
            : "?" + instance.stateCode;
    }

    /// <summary>The stackFrames chain, outermost first: the same order MigrateOut walks it
    /// (XMRInstAbstract.cs 1501-1506).</summary>
    private static List<SnapshotFrame> SnapshotFrames(XMRInst instance)
    {
        var frames = new List<SnapshotFrame>();
        for (XMRStackFrame sf = instance.stackFrames; sf is not null; sf = sf.nextSF)
            frames.Add(new SnapshotFrame(sf.funcName, sf.callNo));
        return frames;
    }

    /// <summary>The top-level m_DetectParams, which the instance keeps private
    /// (XMRInstMain.cs 112): read-only reflection, the pattern the harness probes use.</summary>
    private static Detect[] SnapshotTopDetect(XMRInst instance)
    {
        FieldInfo field = typeof(XMRInst).GetField(
            "m_DetectParams", BindingFlags.NonPublic | BindingFlags.Instance);
        return (Detect[])field.GetValue(instance);
    }

    /// <summary>Whether the script said the line on channel 0.</summary>
    private static bool SnapshotSaid(SchedulerHarness h, string message)
        => h.SaidOn.Any(s => s.Channel == 0 && s.Message == message);

    /// <summary>A held value as text: the CLR primitives the queue, the plugin list and ehArgs
    /// carry, the LSL_Types scalars beside them, and the UUID. Anything else stops the run with
    /// the type named, rather than being written as a guess the Rust side would have to match.
    /// </summary>
    private static string SnapshotValueText(object value) => value switch
    {
        null => "null",
        int i => i.ToString(CultureInfo.InvariantCulture),
        long l => l.ToString(CultureInfo.InvariantCulture),
        double d => d.ToString("R", CultureInfo.InvariantCulture),
        float f => ((double)f).ToString("R", CultureInfo.InvariantCulture),
        bool b => b ? "True" : "False",
        string s => s,
        OpenSim.Region.ScriptEngine.Shared.LSL_Types.LSLInteger i =>
            ((int)i).ToString(CultureInfo.InvariantCulture),
        OpenSim.Region.ScriptEngine.Shared.LSL_Types.LSLFloat f =>
            ((double)(float)f).ToString("R", CultureInfo.InvariantCulture),
        OpenSim.Region.ScriptEngine.Shared.LSL_Types.LSLString s => (string)s,
        UUID u => u.ToString(),
        _ => throw new InvalidOperationException(
            "the snapshot run holds a " + value.GetType().FullName + " it cannot write as text"),
    };

    private static void RequireSnapshot(bool ok, string problem)
    {
        if (!ok) throw new InvalidOperationException("script oracle snapshot run: " + problem);
    }
}