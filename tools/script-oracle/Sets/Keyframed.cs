// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// keyframed.txt: Q470's llSetKeyframedMotion recording (P4.G8.7), what the
// pinned Phlox engine's body leaves on the part it was called on
// (LSLSystemAPI.cs 2680-2782 at Pin10 7dbaf74dd6). Three sections, one
// harness each; every case is a script the tool rez's into the section's part,
// pumps to its one llSay, and then reads off the part:
//
// - root: the row's own cases on a nonphysical root prim — the two-frame
//   loop, ping-pong, reverse, forward and an unknown mode; the three data
//   kinds, an unknown one and none; a zero rotation and a NaN-component
//   rotation, which Normalize answers as the identity, and an overflowed
//   rotation, which it scales to zero components; a truncated option pair;
//   a command with
//   no motion to act on and an unknown command; pause, play and stop, each
//   armed by the case before it; the empty call that stops and clears; an
//   empty frame list with options, which builds a motion of no frames; a play
//   on that frame-less motion, which Start's else branch (545-550) leaves
//   stopped; a frame list shorter than its stride; a frame list of the wrong
//   kinds; a second motion replacing the first; and a pause followed by a stop.
// - physical: the same part with PrimFlags.Physics, the state
//   ParentGroup.UsesPhysics reads (SceneObjectGroup.cs 510-514), over four of
//   the same cases. The pin's Phlox body consults no physics flag: the four
//   UsesPhysics tests in LSLSystemAPI.cs are llSetScale (2042), two vehicle
//   reads (2215, 11312) and llGetPhysicsMaterial's status (11467), and none
//   is 2680-2782. The OpenSim-shared body the row's "(refused)" wording comes
//   from does refuse one (LSL_Api.cs 9410-9411, and an attachment at
//   9412-9413); D124 makes Phlox the reference, so this section records what
//   Phlox does to a physical prim and docs/found/Q470.md carries the
//   divergence.
// - linkset: the script in a child prim, where the pin shouts "Must be used
//   in the root object!" on DEBUG_CHANNEL (SlConst.cs 77, ShoutError
//   LSLSystemAPI.cs 658-662) and sets nothing. The run asserts that one shout
//   and its exact text; the recording carries the motion state the child is
//   left in and the script's own line, not the shout. Ferroan's handler answers
//   a non-root part the pin's null-host Void and sets no motion, so its script
//   runs on too and this section replays like the others; the line it does not
//   produce is the shout, and SceneAnswer is Value and Failed alone (scene.rs
//   257-262), Failed stopping the script (executor.rs 4128-4131), so no
//   scene-call answer can carry it yet (docs/found/Q470.md).
//
// A case is `case <name>`, then the script's SHA-256, then its `said` lines,
// then the motion the engine left on the part: `motion none|set`, `mode`,
// `data`, `running`, `iterations`, `frame-list` (KeyframeMotion.m_frames, the
// list the timer walks), `keyframes` (m_keyframes, the array the body built)
// and one `kf` line per element with the position and rotation as the engine
// holds them — `none` where the data kind left it null — and its TimeMS.
//
// Three fields of the pin's motion are deliberately not recorded, and each is
// recorded here so the omission is not read as an oversight. `m_timerStopped`
// is the state of the keyframe timer that walks the motion, and in every state
// this function can reach it is `!running`: Start arms and runs (527-551),
// Stop and Pause stop and do not run (572-607), an empty frame list stops and
// does not run, and Done — reachable only from a tick — stops and does not run
// (741-758). The one state where the two differ, a hold-start motion
// (533-538 with HoldStart at 557-560), is an object that arrived with riders
// (`SceneObjectGroup.cs` 2394-2395 under HeldForRiders) and no LSL call
// reaches it. `running` carries the whole of it. The two position fields, `m_basePosition` and the
// part's `AbsolutePosition`, are what tells a Stop from a Pause, since Stop
// re-anchors the base to where the part is (580-581) and Pause leaves it
// (593-607) —
// but on a motion no tick has walked, the part has not moved from where the
// section put it, so the two are equal and the line would carry nothing. The
// harness never raises a tick: KeyframeTimer.Add starts its timer only when
// SceneManager.Instance.AllRegionsReady is true (KeyframeMotion.cs 113-137)
// and a test scene is never registered with the scene manager, so `timer-armed`
// is false and `frame-list` is empty on every case. The run fails if a tick
// ever filled it, and the section asserts the timer is not armed.
//
// Every number is read from the engine's own state by reflection, never
// written from the recorder's constants. The frame and option lists are
// literals in the script, as the pin's own test builds them
// (VehicleMassKeyframeTests.cs 142-145). The rotations are <0, 0, 2, 0> and
// <0, 0, 1, 0>, whose normalizations are exact in binary floating point, so
// the recorded rotation is the engine's own and not a rounding of it, and the
// degenerate three — <0, 0, 0, 0>, a NaN component and an overflowing sum —
// whose normalizations the probe in docs/found/Q470.md reads off the assembly
// the pin resolves: the identity for the first two and zero components for
// the third.
// keyframed-cases.txt is the case name and the statements of each, tab
// separated.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class KeyframedSet : RecordingSet
    {
        public override string Name => "keyframed";

        public override string Record(string revision, bool yengine) => RunKeyframed(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("keyframed-cases.txt", CasesText(KeyframedCases.Select(c => (c.Name, c.Body)).ToArray())),
                ("keyframed-scripts.lsl", ScriptsText()),
            };
    }

    // ── The keyframed cases (Q470, P4.G8.7) ──────────────────────────────────

    // The frame lists. With both data kinds the stride is three (position,
    // rotation, time); with one kind it is two. The default options are
    // KFM_ROTATION | KFM_TRANSLATION, so a call with an empty option list
    // reads a stride of three.
    private const string Both2 = "[<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5]";
    private const string Trans2 = "[<1,0,0>, 1.0, <2,0,0>, 2.5]";
    private const string Rot2 = "[<0,0,2,0>, 1.0, <0,0,1,0>, 2.5]";

    // The option lists, in the pin's own constant names (DefaultConstants.cs
    // 835-849): KFM_COMMAND 0, KFM_MODE 1, KFM_DATA 2, KFM_CMD_PLAY 0,
    // KFM_CMD_STOP 1, KFM_CMD_PAUSE 2, KFM_FORWARD 0, KFM_LOOP 1,
    // KFM_PING_PONG 2, KFM_REVERSE 3, KFM_ROTATION 1, KFM_TRANSLATION 2.
    private const string NoOptions = "[]";
    private const string ModeLoopTrans = "[KFM_MODE, KFM_LOOP, KFM_DATA, KFM_TRANSLATION]";
    private const string ModePingPong = "[KFM_MODE, KFM_PING_PONG]";
    private const string ModeReverseTrans = "[KFM_MODE, KFM_REVERSE, KFM_DATA, KFM_TRANSLATION]";
    private const string ModeForward = "[KFM_MODE, KFM_FORWARD]";
    private const string ModeUnknown = "[KFM_MODE, 9]";
    private const string DataRotation = "[KFM_DATA, KFM_ROTATION]";
    private const string DataBoth = "[KFM_DATA, 3]";
    private const string DataNone = "[KFM_DATA, 0]";
    private const string DataTranslation = "[KFM_DATA, KFM_TRANSLATION]";
    private const string ModeTruncated = "[KFM_MODE]";
    private const string CommandPlay = "[KFM_COMMAND, KFM_CMD_PLAY]";
    private const string CommandStop = "[KFM_COMMAND, KFM_CMD_STOP]";
    private const string CommandPause = "[KFM_COMMAND, KFM_CMD_PAUSE]";
    private const string CommandUnknown = "[KFM_COMMAND, 7]";

    // One case: its name and the statements its script runs in state_entry.
    // `motion` says whether the part is left holding one; the three cases that
    // answer none say so, and the run fails on a case that left one it should
    // not have, or none where it should.
    private readonly record struct KeyframedCase(string Name, string Body, bool ExpectMotion);

    private static KeyframedCase Kf(string name, string body, bool motion = true)
        => new(name, body, motion);

    private static readonly KeyframedCase[] KeyframedCases =
    {
        // The modes. The pin maps KFM_REVERSE 3 to PlayMode.Reverse 1,
        // KFM_LOOP 1 to Loop 2, KFM_PING_PONG 2 to PingPong 3 and every other
        // value to Forward 0 (LSLSystemAPI.cs 2759-2766), so the recorded mode
        // is the PlayMode and not the LSL constant.
        Kf("both_default", $"llSetKeyframedMotion({Both2}, {NoOptions});"),
        Kf("loop_translation", $"llSetKeyframedMotion({Trans2}, {ModeLoopTrans});"),
        Kf("pingpong_both", $"llSetKeyframedMotion({Both2}, {ModePingPong});"),
        Kf("reverse_translation", $"llSetKeyframedMotion({Trans2}, {ModeReverseTrans});"),
        Kf("forward_explicit", $"llSetKeyframedMotion({Both2}, {ModeForward});"),
        Kf("mode_unknown", $"llSetKeyframedMotion({Both2}, {ModeUnknown});"),
        // The data kinds and their stride: three with both, two with one, and
        // two with neither, where every frame's position and rotation stay
        // null and its time reads the element the stride lands on.
        Kf("rotation_only", $"llSetKeyframedMotion({Rot2}, {DataRotation});"),
        // A zero rotation is a four-component literal the engine holds as it
        // is, and the pin's `rot.Normalize()` (2749) answers the identity for
        // it: the probe recorded in docs/found/Q470.md reads 0 0 0 1 off the
        // assembly the pin resolves for <0,0,0,0>, and this case records the
        // engine's own answer for the call a script can actually make.
        Kf("zero_rotation", $"llSetKeyframedMotion([<0,0,0,0>, 1.0], {DataRotation});"),
        // The other two degenerate arms of the same Normalize. Both components
        // are runtime expressions rather than bare literals, so the quaternion
        // is built at run time on both engines and the constant pool's text
        // round trip — plain decimal, because the assembler's FLOAT token
        // carries no exponent (`GenVisitor.cs` 85-94) — stays out of them. The
        // NaN arm cannot be carried by a division: the patched engine errors
        // on a division by zero or a NaN result (`lvmexecute.cpp` 2125, the
        // ServerLua patch where the pin's `Op_Fdiv` is plain,
        // `Interpreter.Actions.cs` 887-893), so `0.0/0.0` is refused here
        // while the pin answers NaN. `1e38*1e38-1e38*1e38` carries the NaN on
        // the pin's f32 arithmetic — the product overflows to infinity and the
        // difference is NaN, which `Normalize` answers as the identity — and
        // evaluates to zero on the engine's double arithmetic, which
        // Ferroan's `normalize` also answers as the identity; the recording
        // ties the shared answer, and the unit test pins Ferroan's NaN arm
        // where the code is. `1e30*1.0` is the probed overflowing sum, which
        // the pin answers zero components.
        Kf("nan_rotation", $"llSetKeyframedMotion([<1e38*1e38-1e38*1e38,0,0,0>, 1.0], {DataRotation});"),
        Kf("overflow_rotation", $"llSetKeyframedMotion([<1e30*1.0,0,0,0>, 1.0], {DataRotation});"),
        Kf("data_both", $"llSetKeyframedMotion({Both2}, {DataBoth});"),
        Kf("data_none", $"llSetKeyframedMotion({Both2}, {DataNone});"),
        Kf("option_truncated", $"llSetKeyframedMotion({Both2}, {ModeTruncated});"),
        // The command path acts on the motion already on the part and returns
        // without reading the frame list (2709-2721). Each of these clears the
        // part first, so the command has no motion to act on whatever ran
        // before it, and the replay can run every case on a part of its own.
        Kf("command_without_motion", $"llSetKeyframedMotion({NoOptions}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {CommandPlay});", motion: false),
        Kf("command_unknown", $"llSetKeyframedMotion({NoOptions}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {CommandUnknown});", motion: false),
        // Pause, play and stop, each armed in the same handler so the command
        // has a motion to act on.
        Kf("cmd_pause", $"llSetKeyframedMotion({Both2}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {CommandPause});"),
        Kf("cmd_play", $"llSetKeyframedMotion({Both2}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {CommandPlay});"),
        Kf("cmd_stop", $"llSetKeyframedMotion({Both2}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {CommandStop});"),
        // The empty call stops and clears (2692-2699), and an empty frame list
        // with options builds a motion of no frames, which Start leaves stopped
        // and with no timer (527-551).
        Kf("empty_stops_and_clears", $"llSetKeyframedMotion({Both2}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {NoOptions});", motion: false),
        Kf("empty_with_options", $"llSetKeyframedMotion({NoOptions}, {DataTranslation});"),
        // A play command on that frame-less motion goes through the same
        // Start: the command path calls existingMotion.Start() (2716) and
        // Start runs a motion only when its keyframe array is non-empty
        // (531), its else branch stopping a frame-less one (545-550). The
        // part answers a stopped motion of no frames, which a play that set
        // running without reading the array would record as running.
        Kf("play_after_empty", $"llSetKeyframedMotion({NoOptions}, {DataTranslation}); llSetKeyframedMotion({NoOptions}, {CommandPlay});"),
        // The bad frame lists. A list shorter than its stride gives zero
        // frames; a list of the wrong kinds gives the getters' defaults — a
        // zero vector and a zero rotation (LSLList.cs 345-389) — while each
        // frame's time still reads the float at the stride's own offset, so
        // these two frames are 2000 ms and 4000 ms and not zero — which is what the
        // pin's frame list looks like when the script passes floats where
        // vectors belong.
        Kf("frames_shorter_than_stride", $"llSetKeyframedMotion([<1,0,0>], {DataTranslation});"),
        Kf("frames_wrong_kinds", $"llSetKeyframedMotion([1.0, 2.0, 3.0, 4.0], {DataTranslation});"),
        // A second motion stops the one it replaces and takes the part
        // (2774-2776), so the part answers the second's data and frames.
        Kf("second_replaces_first", $"llSetKeyframedMotion({Both2}, {NoOptions}); llSetKeyframedMotion({Trans2}, {DataTranslation});"),
        Kf("pause_then_stop", $"llSetKeyframedMotion({Both2}, {NoOptions}); llSetKeyframedMotion({NoOptions}, {CommandPause}); llSetKeyframedMotion({NoOptions}, {CommandStop});"),
    };

    // The physical section runs a subset of the same cases: the row's physical
    // prim over a motion, a mode, a command and a bad frame list.
    private static readonly string[] PhysicalCases =
    {
        "both_default", "loop_translation", "cmd_pause", "frames_wrong_kinds",
    };

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunKeyframed(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── root ──
        using (var h = KeyframedHarness(yengine))
        {
            var part = KeyframedPart(h, PrimAt, physical: false);
            Line(sb, "section root");
            Line(sb, "engine " + h.Engine.Name);
            int queue = RunKeyframedSection(sb, h, part, KeyframedCases);
            Line(sb, "timer-armed " + KeyframeTimerArmed(h));
            Line(sb, "queue " + queue);
        }

        // ── physical ──
        using (var h = KeyframedHarness(yengine))
        {
            var part = KeyframedPart(h, PrimAt, physical: true);
            Line(sb, "section physical");
            Line(sb, "engine " + h.Engine.Name);
            KeyframedCase[] cases = KeyframedCases.Where(c => Array.IndexOf(PhysicalCases, c.Name) >= 0).ToArray();
            int queue = RunKeyframedSection(sb, h, part, cases);
            Line(sb, "timer-armed " + KeyframeTimerArmed(h));
            Line(sb, "queue " + queue);
        }

        // ── linkset: the script in the child ──
        using (var h = KeyframedHarness(yengine))
        {
            var root = SceneHelpers.AddSceneObject(h.Scene, "KeyframedRoot", Owner);
            var childGroup = SceneHelpers.AddSceneObject(h.Scene, "KeyframedChild", Owner);
            var child = childGroup.RootPart;
            root.LinkToGroup(childGroup);
            root.RootPart.AbsolutePosition = PrimAt;
            child.AbsolutePosition = new Vector3(14.5f, 40f, 23f);
            // OnRezScript resolves the script's host through this very lookup
            // (PhloxEngine.cs), so a child the scene no longer resolves would
            // rez into a null host and answer the null host's return.
            Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            Line(sb, "section linkset");
            Line(sb, "engine " + h.Engine.Name);
            int queue = RunKeyframedSection(sb, h, child, new[] { KeyframedCases[0] }, sectionExpectsMotion: false);
            // The pin's refusal of a non-root prim, asserted and not recorded:
            // one shout on DEBUG_CHANNEL with the pin's own text, and no
            // motion on the child.
            var shouts = h.SaidOn.Where(s => s.Channel == DebugChannel).ToArray();
            Require(shouts.Length == 1, "the child case shouted " + shouts.Length + " times, not 1");
            Require(shouts[0].Message == "Script error: Must be used in the root object!",
                "the child case shouted \"" + shouts[0].Message + "\"");
            Line(sb, "timer-armed " + KeyframeTimerArmed(h));
            Line(sb, "queue " + queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the keyframed sections: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness KeyframedHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    private static SceneObjectPart KeyframedPart(SchedulerHarness h, Vector3 at, bool physical)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        // The flag after the part is in the scene, as the scale set sets it:
        // the scene never sees a physical part here, so no actor is made and
        // UsesPhysics reads the flag alone.
        if (physical)
        {
            part.AddFlag(PrimFlags.Physics);
        }

        return part;
    }

    /// <summary>
    /// One section's run: every case in order, each its own script rez'd into
    /// the section's part, pumped to its say and read off the part. Returns the
    /// queue the section's last tap left. The run fails loudly unless every
    /// case settled and no case's frame list was ever walked, so a tick that
    /// moved the part stops the run instead of recording a different state.
    /// </summary>
    private static int RunKeyframedSection(
        StringBuilder sb, SchedulerHarness h, SceneObjectPart part, KeyframedCase[] cases,
        bool sectionExpectsMotion = true)
    {
        EventTap last = null;
        foreach (KeyframedCase kf in cases)
        {
            string script = KeyframedScript(kf);
            int saidBefore = h.SaidOn.Count;
            UUID item = h.RezScriptInto(part, script);
            var tap = new EventTap(h, item);
            last = tap;
            if (!tap.PumpUntil(() => h.SaidOn.Count > saidBefore && h.RunStateOf(item) == "Waiting", Cap))
            {
                throw new InvalidOperationException(
                    "the keyframed case " + kf.Name + " did not say its line: " + h.Diagnose(item));
            }

            // A fixed window after it, so a line that comes later is recorded
            // too, and long enough that a keyframe timer armed at 50 ms would
            // have ticked six times.
            tap.PumpFor(TimeSpan.FromMilliseconds(300));
            if (h.RunStateOf(item) != "Waiting")
            {
                throw new InvalidOperationException(
                    "the keyframed case " + kf.Name + " left the script " + h.RunStateOf(item));
            }

            Line(sb, "case " + kf.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
            foreach (var (channel, message) in h.SaidOn.Skip(saidBefore))
            {
                if (channel == DebugChannel)
                {
                    // Asserted by the section that can raise one, and not
                    // recorded: see the file header.
                    continue;
                }

                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            }

            WriteMotion(sb, part, kf.Name, kf.ExpectMotion && sectionExpectsMotion);
        }

        Require(!KeyframeTimerArmed(h), "the keyframe timer is armed, so a tick can have moved the part");
        return last?.Queue().Count ?? 0;
    }

    /// <summary>
    /// The motion the engine left on the part, read by reflection over the
    /// pin's own fields: the array the body built (m_keyframes), the list the
    /// timer walks (m_frames), the mode, the data format, the running flag,
    /// the loop count and the base the motion is anchored to.
    /// </summary>
    private static void WriteMotion(StringBuilder sb, SceneObjectPart part, string name, bool expectMotion)
    {
        KeyframeMotion motion = part.KeyframeMotion;
        if (motion is null)
        {
            Line(sb, "motion none");
            Require(!expectMotion, "the keyframed case " + name + " left no motion on the part");
            return;
        }

        Line(sb, "motion set");
        Line(sb, "mode " + KeyframedField(motion, "m_mode"));
        Line(sb, "data " + KeyframedField(motion, "m_data"));
        Line(sb, "running " + Bool(KeyframedField(motion, "m_running")));
        Line(sb, "iterations " + KeyframedField(motion, "m_iterations"));
        ICollection frames = (ICollection)KeyframedField(motion, "m_frames")!;
        Line(sb, "frame-list " + frames.Count);
        // A tick walks m_frames and moves the part. The harness never arms the
        // timer, so an empty list here is the determinism proof.
        Require(frames.Count == 0,
            "the keyframed case " + name + " left " + frames.Count + " frames walked, so a tick ran");
        KeyframeMotion.Keyframe[] keyframes = (KeyframeMotion.Keyframe[])KeyframedField(motion, "m_keyframes")!;
        Line(sb, "keyframes " + keyframes.Length);
        for (int i = 0; i < keyframes.Length; i++)
        {
            KeyframeMotion.Keyframe kf = keyframes[i];
            Line(sb, "kf " + i
                + " pos " + (kf.Position.HasValue ? V(kf.Position.Value) : "none")
                + " rot " + (kf.Rotation.HasValue ? Q(kf.Rotation.Value) : "none")
                + " time " + kf.TimeMS);
        }
    }

    private static string Bool(object value) => (bool)value ? "true" : "false";

    private static object KeyframedField(object owner, string name)
    {
        FieldInfo field = owner.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("KeyframeMotion has no field " + name);
        return field.GetValue(owner)!;
    }

    /// <summary>
    /// Whether the process-wide keyframe timer for this scene is armed. The
    /// timer is per scene and starts only when the scene manager reports every
    /// region ready (KeyframeMotion.cs 113-137), which a test scene never does,
    /// so this is false and no tick can have moved the part.
    /// </summary>
    private static bool KeyframeTimerArmed(SchedulerHarness h)
    {
        IDictionary timers = (IDictionary)typeof(KeyframeTimer)
            .GetField("m_timers", BindingFlags.Static | BindingFlags.NonPublic)!
            .GetValue(null)!;
        if (!timers.Contains(h.Scene))
        {
            return false;
        }

        object timer = timers[h.Scene];
        object system = timer.GetType().GetField("m_timer", BindingFlags.Instance | BindingFlags.NonPublic)!
            .GetValue(timer);
        return (bool)system.GetType().GetProperty("Enabled")!.GetValue(system)!;
    }

    private static string KeyframedScript(KeyframedCase kf)
        => "default\n{\n    state_entry()\n    {\n        " + kf.Body + "\n        llSay(0, \"" + kf.Name + "\");\n    }\n}\n";

    /// <summary>
    /// Every case's script, each behind a <c>// == name ==</c> marker as the
    /// reset set writes its four (P4.19g), so the Rust replay runs the exact
    /// source the recording's <c>script</c> line hashes and not a copy of the
    /// builder.
    /// </summary>
    private static string ScriptsText()
    {
        var sb = new StringBuilder();
        foreach (KeyframedCase kf in KeyframedCases)
        {
            sb.Append("// == ").Append(kf.Name).Append(" ==\n");
            sb.Append(KeyframedScript(kf));
        }

        return sb.ToString();
    }

    private static string Q(Quaternion q)
        => F(q.X) + " " + F(q.Y) + " " + F(q.Z) + " " + F(q.W);
}