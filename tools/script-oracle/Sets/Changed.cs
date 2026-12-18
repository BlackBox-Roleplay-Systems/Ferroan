// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// changed.txt: Q432d's need-5 worked example — the frame-to-script changed
// channel (Q507's changed case) — recorded against the pin. One section: a
// script that carries a `changed()` handler, says its entry, and writes its
// own scale with `llSetScale` inside `state_entry`.
//
// The pin's order is the one the recording must carry, and it falls out of
// the scheduler's start-up posting (PhloxExecutionScheduler.cs): `state_entry`
// is posted first (408), then the arrival change the start brings —
// `ArrivalChange` returns CHANGED_REGION_START (0x400 = 1024) for
// StateSource.RegionStart, posted only when the state carries `changed()`
// (563-583) — then the script joins the run queue (590). The harness rezzes
// through `OnRezScript` with StateSource 0, RegionStart (SchedulerHarness.cs
// 311-319), so the arrival change fires. The script's `llSetScale` runs
// inside `state_entry`, before the arrival change is delivered: the part's
// Scale setter fires `TriggerScriptChangedEvent(Changed.SCALE)`
// (SceneObjectPart.cs 1273, the enum's SCALE = 8 at 48-66), Phlox posts it to
// the part's scripts (PhloxEngine.cs OnScriptChangedEvent 1216-1224), and the
// post lands behind the arrival change in the queue. The recorded says are
// therefore the entry, `changed 1024`, then `changed 8` — the start's own mask
// before the write's, the order the frame's drive keeps (the start's changed
// rides the session and runs before any posted head).
//
// A section without the handler is not recorded: the pin posts the arrival
// change only when the state carries `changed()` (563-564), and a posted
// change to a script with no handler is dropped at delivery, so such a run
// records the entry alone — the Q432c region-start fixture already carries
// that rule, and the contrast adds nothing here. The control half of need 5
// (Q475's viewer-to-script control events) is proven at the thread level
// (the posted queue's control head and its delivery), not here: the
// viewer-to-frame wiring is Q475's own row, and PERMISSION_CHANGE_LINKS is a
// permission flag rather than a channel event.
//
// The Rust compare in
// crates/ferroan-scene/src/frame/tests/changed_replay.rs replays the section
// on the Ferroan frame through the region-start path — the entry the
// production region start runs — and reads the part's scale back through the
// frame, so the write that posted the change is proven to have landed too.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ChangedSet : RecordingSet
    {
        public override string Name => "changed";

        public override string Record(string revision, bool yengine) => RunChanged(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("changed.lsl", ChangedScript) };
    }

    // The script: the entry, the write, and the handler that names every mask
    // it is handed. The cast is the frame-side test's own shape, so the two
    // scripts differ only by the write line.
    private const string ChangedScript =
        "default\n{\n" +
        "    state_entry()\n" +
        "    {\n" +
        "        llSay(0, \"entry\");\n" +
        "        llSetScale(<9.0, 8.0, 7.0>);\n" +
        "    }\n" +
        "    changed(integer c)\n" +
        "    {\n" +
        "        llSay(0, \"changed \" + (string)(c));\n" +
        "    }\n" +
        "}\n";

    // The three says the run must produce, in the pin's order: the entry, the
    // start's own mask, and the write's mask.
    private const int ChangedSaidCount = 3;

    /// <summary>
    /// The one section: a prim whose script writes its own scale inside
    /// `state_entry`, so the start's arrival change and the write's change are
    /// both in the script's queue before the run settles. The recording carries
    /// the three says and the settled queue.
    /// </summary>
    private static string RunChanged(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ChangedScript)));

        using (var h = ChangedHarness(yengine))
        {
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = Source,
                Scale = new Vector3(1.0f, 2.0f, 0.5f),
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            var run = RunChangedSection(h, part);
            Line(sb, "section scale-write");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WriteChangedSaid(sb, run.Said);
            Line(sb, "scale after " + V(part.Scale));
            Line(sb, "queue " + run.Queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the changed section: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness ChangedHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// The section's run: rez the changed script into <paramref name="part"/>,
    /// pump until it said every line and waits, and record the lines, the
    /// scale the write left, and the queue. The run fails loudly unless the
    /// script settled on every say.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, Vector3 Scale, int Queue) RunChangedSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, ChangedScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= ChangedSaidCount && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the changed script did not say every line: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the changed script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != ChangedSaidCount)
            throw new InvalidOperationException($"the changed run said {h.SaidOn.Count} lines, not {ChangedSaidCount}");
        return (h.SaidOn.ToList(), part.Scale, tap.Queue().Count);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteChangedSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the changed script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}