// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// detected-pose.txt: Q494's (P4.G11.2) detected pose and touch geometry. The
// ten getters of `llDetectedPos`, `llDetectedVel`, `llDetectedGrab`,
// `llDetectedRot`, `llDetectedTouchUV`, `llDetectedTouchFace`,
// `llDetectedTouchPos`, `llDetectedTouchNormal`, `llDetectedTouchBinormal` and
// `llDetectedTouchST`, over the four cases the row names: a touch on a face
// with the viewer's surface data, a touch with no surface data, a grab whose
// offset the region named, and an index one past the count.
//
// Every run drives the scene's own touch path, so the engine builds the detect
// record itself (`PhloxEngine.BuildTouchDetectParams` and
// `ConvertDetectParams`, PhloxEngine.cs 1168-1189 and 2477-2510) and the file
// carries both layers: the record each posted event holds, field for field,
// and what the script's own getters read of it. The two layers are what tell
// the row's cases apart. A wrong read rule that answered the record's own
// field for a different getter, or answered identity where the pin answers the
// all-zero quaternion, or kept a stale record across an event, shows in one of
// them and not the other.
//
// Three sections, each its own harness as the touch and collision run's are:
// `surface` (a touch whose grab carried surface data, face 2), `nosurface`
// (the same touch with the viewer's surface arguments null, the case a
// prim touched without them gives), and `grab` (a grab update folded onto the
// touch repeat, whose offset the next repeat carries — the only path that
// gives `llDetectedGrab` a non-zero value, `OnObjectGrab` naming Vector3.Zero
// for touch_start, PhloxEngine.cs 1123). The engine clock is the pin's test
// seam, frozen and moved by hand as the touch run's is, so the repeat's
// 100 ms interval is exact and the run is reproducible; the chat throttle is
// off so a frozen clock cannot deadlock a throttled say's sleep.
//
// detected-pose.lsl is the script, both halves behind a `// == <name> ==`
// marker line. The Rust compare replays it against this file.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class DetectedPoseSet : RecordingSet
    {
        public override string Name => "detected-pose";

        public override string Record(string revision, bool yengine) =>
            RunDetectedPose(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("detected-pose.lsl", DetectedPoseLsl()) };
    }

    // The grabbing avatar, placed where the detect record says it is: a
    // presence the scene knows, so `BuildTouchDetectParams` takes the
    // `Populate` path and the record's key, owner, name, group, position,
    // rotation and velocity come from it (Helpers.cs 199-224).
    private static readonly UUID PoseToucherId = new("00000000-0000-0000-0000-000000006666");
    private static readonly Vector3 PoseToucherAt = new(30.25f, 61.5f, 44.75f);

    // The prim the touch lands on, at its own place so the record's position
    // cannot be mistaken for the prim's: `Populate` takes the presence's
    // absolute position (Helpers.cs 203), not the touched part's.
    private static readonly Vector3 PosePrimAt = new(12.5f, 40f, 23f);

    // The offset the grab update names. `ProcessObjectGrabUpdate`'s handler
    // computes the detect record's offset from the moved position, so the
    // folded repeat carries exactly this and not a zero (PhloxEngine.cs
    // 1131-1145).
    private static readonly Vector3 PoseGrabOffset = new(1.5f, -2.5f, 3.5f);

    // The surface data a viewer's touch carries: the region reads it from the
    // grab's `SurfaceTouchEventArgs` and `DetectParams`' write-only setter
    // copies all six fields into the record (Helpers.cs 176-188). The face,
    // the ST and the UV are the touch run's, and the normal, the binormal and
    // the position are this row's own three — the fields `llDetectedTouchNormal`,
    // `llDetectedTouchBinormal` and `llDetectedTouchPos` read, which the
    // detect run left at their defaults.
    private static SurfaceTouchEventArgs PoseSurface() => new()
    {
        FaceIndex = 2,
        STCoord = new Vector3(0.25f, 0.75f, 0f),
        UVCoord = new Vector3(0.5f, 0.25f, 0f),
        Normal = new Vector3(0f, 0f, 1f),
        Binormal = new Vector3(-1f, 0f, 0f),
        Position = new Vector3(13.75f, 41.25f, 24.5f),
    };

    /// <summary>
    /// Q494's recording. The clock is the pin's test seam, frozen at a fixed
    /// base and moved by hand, so the grab section's two repeats land at their
    /// 100 ms interval exactly and a re-run reproduces the file byte for byte.
    /// Every section asserts what the row names before it records it.
    /// </summary>
    private static string RunDetectedPose(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = 5_000;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(
            () => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunPoseSurfaceSection(yengine),
                RunPoseNoSurfaceSection(yengine),
                RunPoseGrabSection(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the detected-pose sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the detected-pose run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in PoseScripts())
                Line(sb, "script " + name + " "
                     + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            Line(sb, "toucher " + PoseToucherId + " at " + V(PoseToucherAt));
            Line(sb, "prim " + PrimName + " " + Source + " owner " + Owner + " at " + V(PosePrimAt));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>detected-pose.lsl: the two scripts, each behind a marker line.</summary>
    private static IEnumerable<(string Name, string Source)> PoseScripts() => new[]
    {
        ("pose", PoseScript),
        ("grab", GrabScript),
    };

    private static string DetectedPoseLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in PoseScripts())
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// The pose script: a `state_entry` and a `touch_start`, and no `touch`
    /// handler, so nothing repeats and each section holds exactly one event.
    ///
    /// The `state_entry` reads all ten getters before any event has carried a
    /// detect array, which is the pin's `RunningEvent` with no `DetectVars` on
    /// it: `GetDetect` answers `InvalidDetect()` for that (LSLSystemAPI.cs
    /// 5196-5199) and the script is not killed, so the section's first ten says
    /// are the invalid record's ten answers. They are the row's fifth case and
    /// the one that tells an answered absent record from a refused call.
    ///
    /// The `touch_start` then reads all ten getters at index 0 — the record the
    /// touch posted — and the same ten at index 1, which is one past the count
    /// the event's own argument gives, the row's past-the-count case at its
    /// boundary. The far reads answer the pin's invalid record, and `far rot`
    /// answers the all-zero quaternion rather than identity: `InvalidDetect`
    /// names no rotation, so the answer is `DetectVariables.Rot`'s own default
    /// (LSLSystemAPI.cs 5207-5214, DetectVariables.cs 292).
    /// </summary>
    // Not a `const`: the reads come from `PoseReads`, so the value is built at
    // type load and not at compile time.
    private static readonly string PoseScript =
        "default\n{\n"
        + "    state_entry()\n    {\n"
        + PoseReads("s ", "0")
        + "    }\n"
        + "    touch_start(integer num_detected)\n    {\n"
        + PoseReads("", "0")
        + PoseReads("far ", "1")
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The grab script: a `touch_start` and a `touch`, so the touch sequence
    /// opens and a grab update folds onto the repeat waiting for it
    /// (`PhloxExecutionScheduler.FoldGrabUpdate`). Both handlers read all ten
    /// getters at index 0; the marker say in front of each is what ties a run
    /// of says to the event that produced it.
    /// </summary>
    private static readonly string GrabScript =
        "default\n{\n"
        + "    touch_start(integer num_detected)\n    {\n"
        + "        llSay(0, \"tstart\");\n"
        + PoseReads("t ", "0")
        + "    }\n"
        + "    touch(integer num_detected)\n    {\n"
        + "        llSay(0, \"touch\");\n"
        + PoseReads("g ", "0")
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The ten getters of the row, one `llSay` line each, in the row's own
    /// order. The prefix is the section's and the index is the one read.
    /// </summary>
    private static string PoseReads(string prefix, string index) => string.Join(
        "\n",
        new[]
        {
            ("pos", "llDetectedPos"),
            ("vel", "llDetectedVel"),
            ("grab", "llDetectedGrab"),
            ("rot", "llDetectedRot"),
            ("uv", "llDetectedTouchUV"),
            ("face", "llDetectedTouchFace"),
            ("tpos", "llDetectedTouchPos"),
            ("tnormal", "llDetectedTouchNormal"),
            ("tbinormal", "llDetectedTouchBinormal"),
            ("st", "llDetectedTouchST"),
        }
            .Select(pair =>
                "        llSay(0, \"" + prefix + pair.Item1 + " \" + (string)"
                + pair.Item2 + "(" + index + "));"));

    // ── The three sections ───────────────────────────────────────────────────

    /// <summary>
    /// A touch on a face: the viewer's surface data reaches the record through
    /// the write-only setter, so all six surface fields are the ones below and
    /// the face is 2 and not TOUCH_INVALID_FACE. The record's position is the
    /// toucher's and not the prim's, which is what `Populate` takes
    /// (Helpers.cs 203) and the two stand far enough apart to tell them apart.
    /// </summary>
    private static Section RunPoseSurfaceSection(bool yengine)
    {
        using var h = PoseHarness(yengine);
        SceneObjectPart part = PosePrim(h);
        TestClient client = PoseToucher(h);
        UUID item = h.RezScriptInto(part, PoseScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException(
                "the pose script did not finish state_entry: " + h.Diagnose(item));
        }

        h.Scene.EventManager.TriggerObjectGrab(
            part.LocalId, part.LocalId, Vector3.Zero, client, PoseSurface());
        LanesDrained(h.Engine);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.TOUCH_START)
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException("the touch did not finish: " + h.Diagnose(item));
        }
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting", "the pose script is " + h.RunStateOf(item));

        var sb = new StringBuilder();
        Line(sb, "section surface");
        Line(sb, "surface face 2 st " + V3(PoseSurface().STCoord) + " uv " + V3(PoseSurface().UVCoord)
             + " normal " + V3(PoseSurface().Normal) + " binormal " + V3(PoseSurface().Binormal)
             + " position " + V3(PoseSurface().Position));
        AppendPoseEvents(sb, tap, "TOUCH_START");
        PoseSays(sb, h);
        Line(sb, "queue " + tap.Queue().Count);
        Require(tap.Queue().Count == 0, "the surface section left an event queued");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The same touch with the viewer's surface arguments null: the record keeps
    /// `initializeSurfaceTouch`'s defaults (Helpers.cs 156-164) — face
    /// TOUCH_INVALID_FACE and the ST and UV TOUCH_INVALID_TEXCOORD, and the
    /// normal, the binormal and the touch position zero — while the pose fields
    /// are still the toucher's. This is the case that tells the six surface
    /// getters from the four pose ones: a read that answered the record's
    /// position for the touch position, or a zero for an invalid texcoord,
    /// fails here and not in the surface section.
    /// </summary>
    private static Section RunPoseNoSurfaceSection(bool yengine)
    {
        using var h = PoseHarness(yengine);
        SceneObjectPart part = PosePrim(h);
        TestClient client = PoseToucher(h);
        UUID item = h.RezScriptInto(part, PoseScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException(
                "the no-surface script did not finish state_entry: " + h.Diagnose(item));
        }

        h.Scene.EventManager.TriggerObjectGrab(
            part.LocalId, part.LocalId, Vector3.Zero, client, null);
        LanesDrained(h.Engine);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.TOUCH_START)
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException("the touch did not finish: " + h.Diagnose(item));
        }
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting", "the no-surface script is " + h.RunStateOf(item));

        var sb = new StringBuilder();
        Line(sb, "section nosurface");
        Line(sb, "surface none");
        AppendPoseEvents(sb, tap, "TOUCH_START");
        PoseSays(sb, h);
        Line(sb, "queue " + tap.Queue().Count);
        Require(tap.Queue().Count == 0, "the no-surface section left an event queued");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A grab: `touch_start` opens the touch sequence for a script whose state
    /// handles `touch`, the first repeat runs with the touch's own zero offset,
    /// and a grab update naming <see cref="PoseGrabOffset"/> then completes
    /// without becoming an event — `FoldGrabUpdate` takes its detect data for
    /// the next repeat, which runs 100 ms later carrying it. So
    /// `llDetectedGrab` answers the offset on the second repeat and zero on the
    /// first, and the two repeats' other nine getters answer the same values
    /// the fold carried. A wrong implementation that queued or ran the grab
    /// update shows an extra event; one that took the offset but not the re-arm
    /// discipline moves the second repeat; one that kept the first repeat's
    /// record answers zero where the pin answers the offset.
    /// </summary>
    private static Section RunPoseGrabSection(bool yengine, ref ulong now)
    {
        using var h = PoseHarness(yengine);
        SceneObjectPart part = PosePrim(h);
        TestClient client = PoseToucher(h);
        UUID item = h.RezScriptInto(part, GrabScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException(
                "the grab script did not finish state_entry: " + h.Diagnose(item));
        }

        h.Scene.EventManager.TriggerObjectGrab(
            part.LocalId, part.LocalId, Vector3.Zero, client, PoseSurface());
        LanesDrained(h.Engine);
        if (!tap.PumpUntil(
                () => tap.Finished(SupportedEventList.Events.TOUCH_START)
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException("the grab script's touch_start never ran: "
                + h.Diagnose(item));
        }

        now += 100;   // the first repeat, with the touch's own zero offset
        if (!tap.PumpUntil(
                () => CountPoseSaid(h, "touch") == 1 && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException("the first repeat never ran: " + h.Diagnose(item));
        }

        h.Scene.EventManager.TriggerObjectGrabbing(
            part.LocalId, part.LocalId, PoseGrabOffset, client, PoseSurface());
        LanesDrained(h.Engine);
        if (!tap.PumpUntil(
                () => tap.Dones.Count(d => d.Type == SupportedEventList.Events.TOUCH && !d.Ran) == 1,
                Cap))
        {
            throw new InvalidOperationException(
                "the grab update neither folded nor ran: " + h.Diagnose(item));
        }
        Require(tap.Queue().Count == 0, "the grab update was queued, not folded");
        Require(CountPoseSaid(h, "touch") == 1, "the folded grab update ran a handler");

        now += 100;   // the second repeat, carrying the folded offset
        if (!tap.PumpUntil(
                () => CountPoseSaid(h, "touch") == 2 && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException("the second repeat never ran: " + h.Diagnose(item));
        }

        // The fold's own evidence, asserted before it is recorded. The tap
        // sees the touch, both repeats and the grab update the fold completed
        // without running, so what is asserted is the two that ran and the
        // offset's movement between the records: a run that queued the grab
        // update instead of folding it would have run a handler for it, and a
        // run that took the data but not the repeat's re-arm would have moved
        // the second repeat. The recorded lines below carry every event the
        // tap saw, in order, and the compare reads them positionally.
        Require(CountPoseSaid(h, "touch") == 2,
            "the fold ran " + CountPoseSaid(h, "touch") + " repeats, not two");
        Require(CountPoseSaid(h, "tstart") == 1, "the grab section ran "
            + CountPoseSaid(h, "tstart") + " touch_starts, not one");
        List<DetectVariables> seen = tap.Seen()
            .Where(e => (e.EventType == SupportedEventList.Events.TOUCH_START
                    || e.EventType == SupportedEventList.Events.TOUCH)
                && e.DetectVars is { Length: 1 })
            .Select(e => e.DetectVars[0])
            .ToList();
        Require(seen.Count >= 2, "the grab section recorded " + seen.Count + " detect records");
        Require(NearPose(seen[0].Grab, Vector3.Zero),
            "the touch carried the grab " + V3(seen[0].Grab) + ", not zero");
        Require(seen.Any(d => NearPose(d.Grab, PoseGrabOffset)),
            "no recorded detect event carried the folded offset " + V(PoseGrabOffset));

        var sb = new StringBuilder();
        Line(sb, "section grab");
        Line(sb, "grab-offset " + V(PoseGrabOffset));
        Line(sb, "surface face 2 st " + V3(PoseSurface().STCoord) + " uv " + V3(PoseSurface().UVCoord)
             + " normal " + V3(PoseSurface().Normal) + " binormal " + V3(PoseSurface().Binormal)
             + " position " + V3(PoseSurface().Position));
        AppendPoseEvents(sb, tap, "TOUCH_START", "TOUCH");
        PoseSays(sb, h);
        Line(sb, "queue " + tap.Queue().Count);
        Require(tap.Queue().Count == 0, "the grab section left an event queued");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>Two points within a centimetre, as the touch run compares its own.</summary>
    private static bool NearPose(Vector3 a, Vector3 b) => Vector3.Distance(a, b) < 0.01f;

    // ── The section's own helpers ────────────────────────────────────────────

    /// <summary>A harness for the pose run: the chat throttle off, as the touch run's is.</summary>
    private static SchedulerHarness PoseHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>The harness's prim, at the place its record line names.</summary>
    private static SceneObjectPart PosePrim(SchedulerHarness h)
    {
        var part = new SceneObjectPart(
                Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PosePrimAt;
        if (Vector3.Distance(group.AbsolutePosition, PosePrimAt) > 0.01f)
        {
            throw new InvalidOperationException(
                "the prim is at " + V(group.AbsolutePosition) + ", not " + V(PosePrimAt));
        }
        return part;
    }

    /// <summary>The grabbing avatar, placed where the record says it is.</summary>
    private static TestClient PoseToucher(SchedulerHarness h)
    {
        var presence = SceneHelpers.AddScenePresence(h.Scene, PoseToucherId);
        presence.AbsolutePosition = PoseToucherAt;
        if (Vector3.Distance(presence.AbsolutePosition, PoseToucherAt) > 0.01f)
        {
            throw new InvalidOperationException(
                "toucher " + PoseToucherId + " is at " + V(presence.AbsolutePosition)
                + ", not " + V(PoseToucherAt));
        }
        return (TestClient)presence.ControllingClient;
    }

    /// <summary>
    /// How many says of a given prefix the run made. The grab section's two
    /// repeats are told apart by this count alone: both say the same ten lines,
    /// so a trace that ran the folded update as its own event would show three.
    /// </summary>
    private static int CountPoseSaid(SchedulerHarness h, string prefix)
        => h.SaidOn.Count(entry => entry.Message.StartsWith(prefix, StringComparison.Ordinal));

    /// <summary>Every say the run made, in order, with its channel.</summary>
    private static void PoseSays(StringBuilder sb, SchedulerHarness h)
    {
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
    }

    /// <summary>
    /// The tap's event trace and, for the events named, the detect record each
    /// posted event carries — every field of it, so the replay builds the same
    /// record and the compare is of the read and not only of the record.
    /// </summary>
    private static void AppendPoseEvents(StringBuilder sb, EventTap tap, params string[] only)
    {
        foreach (string line in tap.Log) Line(sb, "event " + line);
        foreach (PostedEvent evt in tap.Seen())
        {
            if (only.Length != 0 && Array.IndexOf(only, evt.EventType.ToString()) < 0) continue;
            // A null array is recorded as null and not as the empty one: the
            // engine's own post path always carries an array
            // (`ConvertDetectParams` turns even a null into `Array.Empty`,
            // PhloxEngine.cs 2477-2479), so a null here would mean the post did
            // not come through that path.
            string count = evt.DetectVars == null
                ? "null"
                : evt.DetectVars.Length.ToString(CultureInfo.InvariantCulture);
            Line(sb, "detect " + evt.EventType + " " + count);
            DetectVariables[] vars = evt.DetectVars ?? Array.Empty<DetectVariables>();
            for (int i = 0; i < vars.Length; i++)
            {
                DetectVariables d = vars[i];
                Line(sb, "detect " + evt.EventType + " " + i
                     + " key " + (d.Key ?? "(null)")
                     + " owner " + (d.Owner ?? "(null)")
                     + " group " + (d.Group ?? "(null)")
                     // The record's `Name` is not on this line: it is a
                     // presence's first and last name with a space between
                     // them, and this file's lines are whitespace-separated,
                     // so a space inside a field would split the line into
                     // tokens no reader could put back. It is Q493's field
                     // (llDetectedName) and not this row's, so the row's own
                     // recording does not need it.
                     + " type " + d.Type
                     + " linknum " + d.LinkNumber
                     + " pos " + V3(d.Pos)
                     + " rot " + V4(d.Rot)
                     + " vel " + V3(d.Vel)
                     + " grab " + V3(d.Grab)
                     + " face " + d.TouchFace
                     + " st " + V3(d.TouchST)
                     + " uv " + V3(d.TouchUV)
                     + " touchpos " + V3(d.TouchPos)
                     + " touchnormal " + V3(d.TouchNormal)
                     + " touchbinormal " + V3(d.TouchBinormal));
            }
        }
    }

    /// <summary>A rotation as one comma-separated quad, the record's `Rot`.</summary>
    private static string V4(OpenMetaverse.Quaternion q) =>
        F(q.X) + "," + F(q.Y) + "," + F(q.Z) + "," + F(q.W);
}