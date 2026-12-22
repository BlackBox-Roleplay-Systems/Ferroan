// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// agent-rot.txt: Q482's P4.G9.8 recording — llSetAgentRot and llGetAgentRot,
// five sections on one script, one harness each. The row's three teleport
// functions moved out to Q482b (P4.G9.8b): Ferroan has no server-initiated
// teleport, and docs/found/Q482.md records the whole reading; this set records
// the two rotation functions the row keeps. The script is one source for every
// section (as the animation sections are), so the sections' answers tell the
// grant states of the script's own inventory item apart by name: the pin's
// gates read PermsGranter and PermsMask off that item (LSLSystemAPI.cs
// 21144-21167 and 22314-22325 at Pin10), and this rig writes the two fields
// the way the pin's own test rig does (ApiCallRig.Grant,
// AnimationAttachRulesTests.cs 59-64), before the engine's first pump runs
// state_entry — OnRezScript posts the load (PhloxEngine.cs 826-837), so the
// grant is in place before the script reads it.
//
// - fresh: a new item — the zero granter and the empty mask. Every
//   llSetAgentRot is the pin's mask refusal, with its ShoutError on
//   DEBUG_CHANNEL, and every llGetAgentRot answers the identity (the
//   zero-granter refusal).
// - mask-no-granter: the zero granter and the trigger bit. The mask passes
//   and the granter-zero check answers silently (21155-21156), so nothing
//   shouts and nothing writes; the read still answers the identity. An
//   implementation that checked the granter after the mask would shout here
//   or write on a zero granter, and one that read the granter before the
//   mask would not shout in fresh.
// - notrigger: the granter present and the empty mask. Every llSetAgentRot
//   is the mask refusal with its shout, and the read answers the baseline
//   rotation the rig wrote on the presence before the run — the read checks
//   no permission, and no write lands, so all twelve reads answer the
//   baseline and the run leaves the presence exactly as it found it.
// - trigger: the trigger bit alone. The whole sequence runs: the absolute
//   write and its read-back, the relative multiply that tells
//   `sp.Rotation * rot` from `rot * sp.Rotation` (the probe's two orders
//   differ in the Z sign, docs/found/Q482.md), the identity short-circuit
//   band (|W| = 0.9999994 > 0.999999f answers the argument, so a
//   short-circuit-less multiply lands 0.29999979 where the pin lands 0.3),
//   the setter's IsUsableRotation refusals (ScenePresence.cs 965 and
//   987-991): the zero rotation, the 1e-4 (squared length 1e-8), the
//   0.0009 (8.1e-7) and the infinite component, against the accepted 0.001
//   (1.0000001e-6 >= 1e-6) on either side of the bound, the huge-but-finite
//   3e38 the setter stores (its squared length overflows to infinity, which
//   still passes >= 1e-6), and the relative product of two 3e38 rotations,
//   whose components overflow to infinity and are refused, keeping the
//   previous value. Every write that reaches the granter ends with
//   SendTerseUpdateToAllClients (ScenePresence.cs 4234-4245) — including the
//   ones the setter refused — and the recording carries the entity updates
//   both seated clients receive, one per write per client, as `terse` lines.
// - absent: a granter UUID the scene does not hold and the trigger bit. The
//   presence lookup answers null (21158-21159), so every write is the
//   pin's silent branch and every read the identity.
//
// The recording's lines, per section: the engine, the script hash, the part,
// the grant the rig wrote, the seated viewer and (where the section seats
// one) the granter, every channel-0 say as a `said` line and every
// DEBUG_CHANNEL shout as an `error` line in emission order — the ChatModule
// records both, and each section's two counts are asserted here. The replay
// compares Ferroan's whole run against both streams byte for byte in emission
// order, channel and text together — `llSetAgentRot`'s mask refusal rides
// `SceneAnswer::ValueDelayed`'s shout, the DEBUG_CHANNEL channel the pin's
// `ShoutError` speaks — so a handler that refused silently, or shouted the
// wrong text or at the wrong point in the run, fails the compare. Then the
// entity updates per client as `terse <client> <entity> <flags>` lines —
// the granter's client first, then the watcher's, each in emission order —
// the baseline the rig wrote (`baseline`, seated sections only), the
// rotation the granter held after the run (`rot1`, seated sections only),
// the watcher's after the run (`rotw`) and the queue. The rotation the
// granter's presence held before the run is no line of its own: the run's
// first read is the `r0` say above, compared byte for byte, and the replay
// ties Ferroan's seat read against the recorded `baseline` bits before the
// run, so the agreement of the written baseline and the stored rotation is
// the replay's tie, not an assert of this set. Every rotation is four
// lowercase hex words, the exact
// f32 bits of X, Y, Z and W (BitConverter.SingleToUInt32Bits), so the
// compare is over the stored bits and not over a float's text: the write is
// the setter's raw store, the multiply is OpenMetaverse's operator* and the
// read answers the presence's value as stored (22314-22325), and the script
// reads the same value back through the engine's own quaternion and prints
// it through the F formatter — the say lines tie the whole path, the rot
// lines tie the bits.
//
// The watcher is seated in every section and is never the granter: the write
// lands on the granter and nowhere else, which the watcher's own rotation
// (`rotw`, the same in every section) and the per-client terse counts say.
// The rig never sets the test client's camera, so the presence's `Lookat` is
// zero and `CompleteMovement` turns it to its fallback look (0.99, 0.042, 0)
// (ScenePresence.cs 2354-2366, then RotateToLookAt at 2415, whose yaw-only
// shape is 2298-2314) — `rotw` is that yaw, recorded in bits.
// The part's owner is the tool's fixed Owner, a UUID no presence carries, so
// a port that wrote the calling agent or the owner instead of the granter
// lands on neither presence and the granter's `rot1` does not move.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class AgentRotRecordingSet : RecordingSet
    {
        public override string Name => "agent-rot";

        public override string Record(string revision, bool yengine) => RunAgentRot(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("agent-rot.lsl", AgentRotScript) };
    }

    // The recording's fixed ids, none of them used by another set (the rule
    // for ids a recording names): the script's part, the granter two
    // sections seat, the watcher every section seats and the granter the
    // absent section names without seating.
    private static readonly UUID RotPart = new("00000000-0000-0000-0000-000048200001");
    private static readonly UUID RotGranter = new("00000000-0000-0000-0000-000048200002");
    private static readonly UUID RotWatcher = new("00000000-0000-0000-0000-000048200003");
    private static readonly UUID RotAbsent = new("00000000-0000-0000-0000-000048200004");
    private static readonly Vector3 RotGranterAt = new(12.5f, 46f, 23f);
    private static readonly Vector3 RotWatcherAt = new(18.5f, 52f, 23f);

    // The baseline the rig writes on the seated granter before the run:
    // usable, not the identity (so the read answers a stored value and not
    // a constant) and not close to the short-circuit band (so the run's own
    // writes decide every later answer).
    private static readonly OpenMetaverse.Quaternion RotBaseline =
        new(0.5f, 0.5f, 0.5f, 0.5f);

    // The five grant states, in recording order: the section's name, the
    // granter written on the rezzed item, the mask, whether the section
    // seats the granter, and the three counts the run must hold — channel-0
    // says (the script's twelve reads and its done line), DEBUG_CHANNEL
    // shouts (the eleven writes' mask refusals) and entity updates per
    // client (one per write that reaches the granter; the trigger section
    // is the only one whose writes get there). The bit is the pin's own
    // constant (SlConst.cs 221), not a copy of its value.
    private static readonly (string Name, UUID Granter, int Mask, bool Seated, int Said, int Errors, int Fires)[] AgentRotSections =
    {
        ("fresh", UUID.Zero, 0, false, 13, 11, 0),
        ("mask-no-granter", UUID.Zero, SlConst.PERMISSION_TRIGGER_ANIMATION, false, 13, 0, 0),
        ("notrigger", RotGranter, 0, true, 13, 11, 0),
        ("trigger", RotGranter, SlConst.PERMISSION_TRIGGER_ANIMATION, true, 13, 0, 11),
        ("absent", RotAbsent, SlConst.PERMISSION_TRIGGER_ANIMATION, false, 13, 0, 0),
    };

    // One script for every section. The comments are the fixture's reading
    // guide; every literal here was measured to parse to the same f32 bits
    // through both engines' paths (the pin's compiler parses a literal
    // straight to a float, FloatLiteralTests.cs 43; the SLua engine narrows
    // its double at the quaternion constructor, llsl.cpp 90-99), and the
    // pair properties the cases need — the two multiply orders differing,
    // the band literal clearing the pin's 0.999999f threshold, the squared
    // lengths falling on either side of 1e-6 — were measured against the
    // pinned assembly itself (docs/found/Q482.md).
    private static string AgentRotScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("// Q482 (P4.G9.8): the agent-rotation recording script. One source for\n");
            sb.Append("// every section; the section's grant state is what moves the answers. The\n");
            sb.Append("// F formatter is the exact-float text every float row uses (sign, 24-bit\n");
            sb.Append("// significand, power of two), and QR writes a rotation's four components\n");
            sb.Append("// through it — the engine's quaternion holds floats, so the text is the\n");
            sb.Append("// stored bits, and (string) of a float alone prints seven digits.\n");
            sb.Append(ExactText);
            sb.Append("string QR(rotation r)\n{\n");
            sb.Append("    return \"<\" + F(r.x) + \",\" + F(r.y) + \",\" + F(r.z) + \",\" + F(r.s) + \">\";\n");
            sb.Append("}\n\n");
            sb.Append("// The parameter is not named state: the grammar's lexer takes 'state'\n");
            sb.Append("// as a keyword, and an identifier spelled like it is a compile refusal\n");
            sb.Append("// (the animation set's pin fact).\n");
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        // The baseline read: the granter's rotation at run start — the\n");
            sb.Append("        // seated sections' baseline, the unseated ones' identity.\n");
            sb.Append("        llSay(0, \"r0 \" + QR(llGetAgentRot()));\n");
            sb.Append("        // The absolute write and its read-back: a 90-degree turn about X.\n");
            sb.Append("        llSetAgentRot(<0.70710678, 0.0, 0.0, 0.70710678>, 0);\n");
            sb.Append("        llSay(0, \"r1 \" + QR(llGetAgentRot()));\n");
            sb.Append("        // The order case: relative to the stored 90-about-X, a\n");
            sb.Append("        // 90-about-Y argument. The pin multiplies sp.Rotation * rot, and\n");
            sb.Append("        // the two orders differ in the Z sign (measured on the pinned\n");
            sb.Append("        // assembly): a reversed port reads the other Z here.\n");
            sb.Append("        llSetAgentRot(<0.0, 0.70710678, 0.0, 0.70710678>, 1);\n");
            sb.Append("        llSay(0, \"r2 \" + QR(llGetAgentRot()));\n");
            sb.Append("        // The short-circuit band: a W above the pin's 0.999999f\n");
            sb.Append("        // threshold, stored absolutely, then a relative multiply whose\n");
            sb.Append("        // product the operator's identity arm answers with the argument —\n");
            sb.Append("        // exactly 0.3/0.4/0/0.8, where a short-circuit-less multiply\n");
            sb.Append("        // lands 0.29999979 in the X.\n");
            sb.Append("        llSetAgentRot(<0.0, 0.0, 0.0, 0.9999994>, 0);\n");
            sb.Append("        llSay(0, \"r3 \" + QR(llGetAgentRot()));\n");
            sb.Append("        llSetAgentRot(<0.3, 0.4, 0.0, 0.8>, 1);\n");
            sb.Append("        llSay(0, \"r4 \" + QR(llGetAgentRot()));\n");
            sb.Append("        // The setter's refusals, each keeping the previous value: the\n");
            sb.Append("        // zero rotation, a 1e-4 (squared length 1e-8 under the 1e-6\n");
            sb.Append("        // bound), an infinite component (1e38 * 1e38), and 0.0009\n");
            sb.Append("        // (8.1e-7 under the bound) — against the accepted 0.001\n");
            sb.Append("        // (1.0000001e-6 over it) between the last two.\n");
            sb.Append("        llSetAgentRot(<0.0, 0.0, 0.0, 0.0>, 0);\n");
            sb.Append("        llSay(0, \"r5 \" + QR(llGetAgentRot()));\n");
            sb.Append("        llSetAgentRot(<1e-4, 0.0, 0.0, 0.0>, 0);\n");
            sb.Append("        llSay(0, \"r6 \" + QR(llGetAgentRot()));\n");
            sb.Append("        llSetAgentRot(<0.0, 0.0, 0.0, 0.001>, 0);\n");
            sb.Append("        llSay(0, \"r7 \" + QR(llGetAgentRot()));\n");
            sb.Append("        llSetAgentRot(<0.0, 0.0, 0.0, 0.0009>, 0);\n");
            sb.Append("        llSay(0, \"r8 \" + QR(llGetAgentRot()));\n");
            sb.Append("        float big = 1e38 * 1e38;\n");
            sb.Append("        llSetAgentRot(<big, 0.0, 0.0, 0.0>, 0);\n");
            sb.Append("        llSay(0, \"r9 \" + QR(llGetAgentRot()));\n");
            sb.Append("        // The huge-but-finite store and the relative product that\n");
            sb.Append("        // overflows it: 3e38 is finite and its squared length overflows\n");
            sb.Append("        // to infinity, which still passes the setter's >= 1e-6, so the\n");
            sb.Append("        // absolute write lands; the relative multiply of two 3e38\n");
            sb.Append("        // rotations has infinite components (2.7e38 + 2.7e38 over the\n");
            sb.Append("        // f32 range) and is refused, keeping the stored value.\n");
            sb.Append("        llSetAgentRot(<3e38, 0.0, 0.0, 0.9>, 0);\n");
            sb.Append("        llSay(0, \"r10 \" + QR(llGetAgentRot()));\n");
            sb.Append("        llSetAgentRot(<3e38, 0.0, 0.0, 0.9>, 1);\n");
            sb.Append("        llSay(0, \"r11 \" + QR(llGetAgentRot()));\n");
            sb.Append("        llSay(0, \"done\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The five sections, one harness each: the same script under five grant
    /// states of its own item. Every section rezzes into the placed part (the
    /// harness's RezScriptInto plus the engine's OnRezScript), writes the
    /// grant on the rezzed item, seats the watcher — and the granter, where
    /// the section seats one, with the baseline rotation written on it —
    /// hooks both clients' entity updates, pumps until the script said its
    /// last line and waits, and records the lines, the entity updates and
    /// the rotations the run left. The run fails loudly unless the script
    /// settled and held the section's three counts and the baseline stuck.
    /// </summary>
    private static string RunAgentRot(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        foreach (var (name, granter, mask, seated, wantSaid, wantErrors, wantFires) in AgentRotSections)
        {
            using var h = AgentRotHarness(yengine);
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = RotPart,
                Scale = Vector3.One,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The seated viewers: the watcher in every section, the granter
            // in the two that seat it. The granter's baseline goes on through
            // the presence's own Rotation setter, so the stored value is the
            // setter's answer and not a field poke.
            TestClient granterClient = null;
            if (seated)
            {
                granterClient = Viewer(h, RotGranter, RotGranterAt);
            }
            var watcherClient = Viewer(h, RotWatcher, RotWatcherAt);
            if (seated)
            {
                var sp = h.Scene.GetScenePresence(RotGranter);
                Require(sp != null, "the granter is not in the scene after seating");
                sp.Rotation = RotBaseline;
            }
            // The entity updates each seated client receives, as the pin's
            // SendTerseUpdateToAgent raises them (ScenePresence.cs
            // 4199-4216): the moved avatar and the update flags, in emission
            // order. The hook is the observation the recording carries for
            // SendTerseUpdateToAllClients.
            var granterFires = new List<(UUID Entity, uint Flags)>();
            var watcherFires = new List<(UUID Entity, uint Flags)>();
            if (granterClient != null)
            {
                granterClient.OnReceivedEntityUpdate += (entity, flags) =>
                    granterFires.Add((entity.UUID, (uint)flags));
            }
            watcherClient.OnReceivedEntityUpdate += (entity, flags) =>
                watcherFires.Add((entity.UUID, (uint)flags));
            // Rez the script, then write the grant the way the pin's rig
            // writes it (ApiCallRig.Grant): the load is posted, not run
            // (PhloxEngine.cs 826-837), so the first pump sees the grant.
            UUID item = h.RezScriptInto(part, AgentRotScript);
            TaskInventoryItem self = part.Inventory.GetInventoryItem(item);
            Require(self != null, "the rezzed item is not the part's");
            self.PermsGranter = granter;
            self.PermsMask = mask;

            var tap = new EventTap(h, item);
            if (!tap.PumpUntil(() => h.SaidOn.Any(s => s.Message == "done"), Cap))
                throw new InvalidOperationException(
                    "the agent-rotation script did not say done: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the agent-rotation script is " + h.RunStateOf(item));
            if (h.SaidOn.Count(s => s.Message == "done") != 1)
                throw new InvalidOperationException("the agent-rotation script ran state_entry more than once");
            int said = h.SaidOn.Count(s => s.Channel == 0);
            if (said != wantSaid)
                throw new InvalidOperationException(
                    $"the {name} run said {said} channel-0 lines, not {wantSaid}");
            int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
            if (errors != wantErrors)
                throw new InvalidOperationException(
                    $"the {name} run shouted {errors} times, not {wantErrors}");
            if (granterFires.Count != wantFires || watcherFires.Count != wantFires)
                throw new InvalidOperationException(
                    $"the {name} run sent {granterFires.Count} granter-client and {watcherFires.Count} watcher-client entity updates, not {wantFires} each");

            var watcher = h.Scene.GetScenePresence(RotWatcher);
            Require(watcher != null, "the watcher is not in the scene after the run");
            var granterSp = seated ? h.Scene.GetScenePresence(RotGranter) : null;
            Require(seated == (granterSp != null), "the seated section's granter is not in the scene after the run");

            Line(sb, "section " + name);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(AgentRotScript))));
            Line(sb, "part " + RotPart + " owner " + Owner + " at " + V(PrimAt));
            Line(sb, "grant " + granter + " " + mask);
            Line(sb, "viewer " + RotWatcher + " at " + V(RotWatcherAt));
            if (seated)
            {
                Line(sb, "viewer " + RotGranter + " at " + V(RotGranterAt));
            }
            foreach (var (channel, message) in h.SaidOn)
            {
                if (channel == 0)
                    Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
                else if (channel == DebugChannel)
                    Line(sb, "error " + Hex(Encoding.UTF8.GetBytes(message)));
                else
                    throw new InvalidOperationException(
                        "the agent-rotation script said on channel " + channel);
            }
            foreach (var (entity, flags) in granterFires)
                Line(sb, "terse " + RotGranter + " " + entity + " " + flags);
            foreach (var (entity, flags) in watcherFires)
                Line(sb, "terse " + RotWatcher + " " + entity + " " + flags);
            if (seated)
            {
                // The baseline the rig wrote on the seated granter. The run's
                // own first read (the r0 say line) ties that the scene held
                // it at run start, and rot1 the value the run left.
                Line(sb, "baseline " + RotBits(RotBaseline));
            }
            if (granterSp != null)
            {
                Line(sb, "rot1 " + RotBits(granterSp.Rotation));
            }
            Line(sb, "rotw " + RotBits(watcher.Rotation));
            Line(sb, "queue " + tap.Queue().Count);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the agent-rotation sections: the chat throttle's config
    /// the said runs use and the ChatModule that records every llSay and
    /// every DEBUG_CHANNEL shout, as the animation sections'.
    /// </summary>
    private static SchedulerHarness AgentRotHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>One rotation as four lowercase hex words: the exact f32 bits
    /// of X, Y, Z and W, so the compare is over the stored bits. The word
    /// formatter is named for the set: the shared `Program` partial class
    /// already carries a `Bits` (ParseString2List.cs), and a second one is a
    /// CS0111.</summary>
    private static string RotBits(OpenMetaverse.Quaternion q)
        => RotWord(q.X) + " " + RotWord(q.Y) + " " + RotWord(q.Z) + " " + RotWord(q.W);

    private static string RotWord(float f) => BitConverter.SingleToUInt32Bits(f).ToString("x8");
}