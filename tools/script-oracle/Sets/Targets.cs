// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// targets.txt: the P4.G8.3 row's recording — Q466's four target calls
// (llTarget, llTargetRemove, llRotTarget, llRotTargetRemove) on the pin at
// 7dbaf74dd6: the LSL bodies at Phlox.ScriptEngine/LSLSystemAPI.cs
// 11176-11202, into SceneObjectGroup's RegisterTargetWaypoint (6316-6347),
// RegisterRotTargetWaypoint (6264-6295), UnregisterTargetWaypoint
// (6349-6367), UnRegisterRotTargetWaypoint (6297-6314) and the one check that
// reads all three registries, CheckAtTargets (6389-6479), reached from the
// region's own walk at Scene.cs 2060-2082 over m_groupsWithTargets (430).
//
// Five sections, one harness each, each its own script and its own key:
//
// - pos: the position kind's reach, miss, boundary and removal. Four
//   registrations answer four consecutive handles from the region's one id
//   counter (the harness pins m_lastAllocatedLocalId to 720000 as Damage.cs
//   118-122 does, so every handle below is the pin's own allocation from that
//   base and the recording says which), the fourth is removed before the first
//   check, and four checks — at the start position, one and a half metres
//   east, three metres east and back — carry the inclusive squared boundary
//   (the third target's range is 1 and its distance is exactly 1, and the
//   comparison is `<=` on the squared distance, 6401), the miss that survives
//   and the miss that is cancelled. The pin's not_at_target set is a
//   `HashSet<UUID>` **local to one check** (6395) keyed by the *script*, and a
//   reach enumerated after a miss removes the script from it (6405), so all
//   four targets belong to one script and a miss only answers when no later
//   target of the same script is reached: at the start the second is missed
//   and the third cancels it, so the check says at, at and nothing else; three
//   metres east the first is missed, the second is reached and cancels it, and
//   the third is missed again, so the check says one at and one not_at_target.
//   Two checks therefore answer the same two events by opposite routes, and
//   the say counts tell them apart.
// - rot: the rotation kind's reach, miss, removal and the 2π wrap. The
//   identity, a 180° about Z, a removed duplicate and the wrap case — a target
//   whose dot with the current rotation is −0.98 — answer four consecutive
//   handles, and three checks, identity, 180° Z and identity, carry them. The
//   angle is the pin's `2 * Math.Acos(Quaternion.Dot(...))` with its dead
//   negative branch (6444-6445) and its wrap when the angle passes π
//   (6446-6447), compared against the registration's own error, which the
//   rotation kind stores **raw** where the position kind stores it squared.
//   The wrap target is reached at the identity only through the wrap:
//   2·acos(−0.98) is 5.885 and 2π minus it is 0.398, inside the error of 0.5,
//   while an implementation that skipped the wrap reads 5.885 and misses. At
//   180° Z the wrap target's dot is exactly zero, so the angle is π, the wrap
//   does not fire (π is not greater than π) and it misses; the identity and
//   (0,0,1,0) are exact in binary and the RotationOffset setter's Normalize
//   leaves a unit quaternion's bits alone, so both engines read the same
//   values. TB410 records the unclamped acos: a dot outside [-1,1] gives NaN
//   and every comparison is false.
// - cap: the shared per-script cap of eight. Four position and five rotation
//   registrations answer nine consecutive handles; the ninth finds the
//   script's one handle list at eight and evicts its head — the first position
//   handle — and the eviction tries the registry the call is about first and
//   the other behind it, so this one, a rotation registration, tries
//   m_rotTargets.Remove and falls through to m_targets.Remove (6283-6284). The
//   reverse order is the position registration's own (6335-6336). One check
//   then reaches three positions and five rotations and the evicted target
//   stays silent, which is the only witness the eviction has: the count is
//   eight and not nine. The recording carries both registries' handles in
//   enumeration order, the order the check iterates (6399, 6443).
// - slot: the freed slot and the order the check walks it in. A reached target
//   and a missed one are registered, the first is removed and a third takes
//   its place. .NET's Dictionary removes onto a LIFO free list and its Add
//   reuses the head, so the third lands in the first's slot and the check
//   enumerates the two in the order reached-then-missed: the reach cancels
//   nothing, the miss stands, and the check says one at and one not_at_target.
//   An implementation that appended instead — or that reused the *tail* —
//   enumerates missed-then-reached, the reach cancels the miss, and the check
//   says one at and nothing else. The count tells the two apart, and the
//   recording's handle list names the order outright. This is the case
//   section 3 of docs/found/Q466.md records and crates/ferroan-scene/src/
//   targets.rs's unit tests emulate in both directions.
// - extreme: section 1.7's table, the rows plain LSL reaches. There is no
//   guard anywhere on this path — no IsNaN, no IsInfinity, no NAN_VECTOR in
//   the shared engine — so every comparison is the reference's own and the
//   table's five rows are observable: an infinite tolerance always reaches, a
//   NaN target never reaches, a NaN tolerance never reaches, a negative
//   tolerance is **squared into a positive** for the position kind and stored
//   **raw** for the rotation kind, and a zero tolerance reaches only a pose
//   bit-identical to the target. Eight registrations, five of them positions
//   and three rotations, fill the script's cap exactly so nothing evicts.
//   The two non-finite values are made at run time and not written as
//   literals: the pin's Phlox compiler cannot compile a float literal that
//   saturates to an infinity (TB309), so llPow(0.0,-1.0) is the +infinity and
//   llSqrt(-1.0) the NaN, both of which the committed expr.txt names by case
//   (`pow_zero_neg1 Infinity` and `sqrt_neg NaN`). The second check moves the
//   part 1.5 metres east without turning it, which separates the zero
//   tolerance's two rows — the position one stops reaching and the rotation
//   ones are untouched — and leaves the infinite tolerance still reaching.
//
// Every event argument is the script's own exact F and V text, the pin's float
// spelling (Program.cs 723-741), so a handle, a target position or the group
// position one ulp off fails the compare byte for byte. The two poses are in
// the arguments and nowhere else: at_target carries the group position
// (6420) and at_rot_target carries the current rotation (6472), so every phase
// that answers a reach also witnesses the pose the check read, and the move
// and rotate markers say what the harness asked for.
//
// The harness runs **no heartbeat**: SceneHelpers.SetupScene never calls
// Scene.Start() and SchedulerHarness.Pump drives only the two schedulers'
// DoWork, so Scene.CheckAtTargets (2060-2082) never runs by itself and every
// check below is raised by hand through the group's own public
// CheckAtTargets, the way the pin's YEngineTargetsStateChangeTests.cs does at
// 133, 147 and 179. The harness's scene does carry physics — SceneHelpers.cs
// 100 starts a BasicScene through 331-343 — and BasicPhysicsPrim's Position
// (118) and Orientation (201) are plain auto-properties, so the part's
// GroupPosition and RotationOffset round trip a move where LookAt's
// Jolt-with-null-backend would answer PhysicsActor.Null's hardcoded zero.
// Every move and rotation below is written to the part and not to the group,
// because SceneObjectGroup.AbsolutePosition's setter starts a crossing and
// returns without setting when the position is outside the region (938-955)
// and the part's own setter (SceneObjectPart.cs 898-925) has no such guard;
// the part is the root, so its GroupPosition is exactly what 6396 reads and
// its RotationOffset is exactly what 6438 reads.
//
// The four listen flags are the reason every script declares all four
// handlers: m_scriptListens_* (578-581) are set only by aggregateScriptEvents
// (3076-3129), reached from the engine's SetScriptEventFlags, so a script with
// no handler for a kind has its whole block for that kind gated off (6392,
// 6434) and its targets silently never checked.
//
// The Rust compare in crates/ferroan-scene/src/frame/tests/targets_replay.rs
// replays each section on the Ferroan frame through the region-start path,
// seeds the id counter (TerrainFrame::seed_local_ids) so the handles answer
// the recording's own literals, moves the part between the replay's own
// checks, and compares every said line, every handle and every registry's
// enumeration order.
//
// The six functions Q466a owns — llMoveToTarget, llStopMoveToTarget,
// llSetBuoyancy, llSetHoverHeight, llStopHover and llGroundRepel — are not
// recorded here. The stale 15 December draft in the q466 worktree carries them
// as a `physical` and a `nonphys` section with a NullPhysicsActor recorder;
// they belong to the move-to-target, hover and buoyancy drive and to that
// item's own recording. The attachment branches of the four calls below are
// not recorded either: the wearer's presence needs the avatar stack this row's
// plan leaves to P3.26/Q174.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class TargetsSet : RecordingSet
    {
        public override string Name => "targets";

        public override string Record(string revision, bool yengine) => RunTargets(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("targets-pos.lsl", TargetsPosScript),
                ("targets-rot.lsl", TargetsRotScript),
                ("targets-cap.lsl", TargetsCapScript),
                ("targets-slot.lsl", TargetsSlotScript),
                ("targets-extreme.lsl", TargetsExtremeScript),
            };
    }

    // ── The sections' facts ───────────────────────────────────────────────────

    /// <summary>
    /// Where every section's part starts: a round, binary-exact position well
    /// inside the test region and far from the origin, so every target and
    /// every move in the scripts is an exact float on both engines.
    /// </summary>
    private static readonly Vector3 TargetsAt = new(100f, 100f, 20f);

    /// <summary>
    /// The two moves the pos and extreme sections make between checks: one and
    /// a half metres east, where every target of the pos section is inside its
    /// own range, and three metres east, where every one of them is outside.
    /// Both binary-exact against the start.
    /// </summary>
    private static readonly Vector3 TargetsMoveNear = new(101.5f, 100f, 20f);
    private static readonly Vector3 TargetsMoveFar = new(103f, 100f, 20f);

    /// <summary>
    /// The rotation the rot section turns the part to between checks: 180°
    /// about Z, exact in binary. Its dot against the identity is zero, so the
    /// angle is π and the pin's wrap does not fire on it.
    /// </summary>
    private static readonly Quaternion TargetsRotZ180 = new(0f, 0f, 1f, 0f);

    /// <summary>
    /// The extra pump window after a phase settles, as the scale run's: a line
    /// that comes late is recorded, and an overshoot fails the count.
    /// </summary>
    private static readonly TimeSpan TargetsExtraWindow = TimeSpan.FromMilliseconds(500);

    /// <summary>
    /// One section's live pieces: the harness, the group, the root part, the
    /// rezzed script's item and its event tap.
    /// </summary>
    private sealed record TargetsSection(
        SchedulerHarness H,
        SceneObjectGroup Group,
        SceneObjectPart Part,
        UUID Item,
        EventTap Tap) : IDisposable
    {
        public void Dispose() => H.Dispose();
    }

    // ── The scripts ───────────────────────────────────────────────────────────

    // The four event handlers every section carries: each line is the event's
    // own arguments in the script's exact text — the handle as an integer, the
    // vectors through V and the quaternions through Q (the same F spelling
    // component by component). Emitted inside the `default` state and under no
    // `event` keyword: the pin's grammar gives a state block only event
    // definitions, `ID LPAREN paramList? RPAREN funcBlock`, so a handler is its
    // bare name. A leading `event` is read as the handler's own name and the
    // parser then waits for its `(` and never loads.
    private const string TargetsHandlers =
        "    at_target(integer tnum, vector targetpos, vector ourpos)\n"
        + "    {\n"
        + "        llSay(0, \"at \" + (string)tnum + \" \" + V(targetpos) + \" \" + V(ourpos));\n"
        + "    }\n"
        + "    not_at_target()\n"
        + "    {\n"
        + "        llSay(0, \"notat\");\n"
        + "    }\n"
        + "    at_rot_target(integer thandle, rotation targetrot, rotation ourrot)\n"
        + "    {\n"
        + "        llSay(0, \"atrot \" + (string)thandle + \" \" + Q(targetrot) + \" \" + Q(ourrot));\n"
        + "    }\n"
        + "    not_at_rot_target()\n"
        + "    {\n"
        + "        llSay(0, \"notatrot\");\n"
        + "    }\n\n";

    // The quaternion's exact text. Not named Q: that is another set's
    // class-level member and every member of this file carries the set's own
    // name (Q810's rule, xtask/src/oracle_sets.rs).
    private const string TargetsQuaternionText =
        "string Q(rotation q)\n"
        + "{\n"
        + "    return \"<\" + F(q.x) + \",\" + F(q.y) + \",\" + F(q.z) + \",\" + F(q.s) + \">\";\n"
        + "}\n\n";

    private const string TargetsPosEntry =
        "        integer a = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        integer b = llTarget(<102.0,100.0,20.0>, 1.0);\n"
        + "        integer c = llTarget(<101.0,100.0,20.0>, 1.0);\n"
        + "        integer d = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        llSay(0, \"reg \" + (string)a + \" \" + (string)b + \" \" + (string)c + \" \" + (string)d);\n"
        + "        llTargetRemove(d);\n"
        + "        llSay(0, \"removed \" + (string)d);\n";

    private const string TargetsRotEntry =
        "        integer r1 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        integer r2 = llRotTarget(<0.0,0.0,1.0,0.0>, 0.5);\n"
        + "        integer r3 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        integer r4 = llRotTarget(<0.2,0.0,0.0,-0.98>, 0.5);\n"
        + "        llSay(0, \"reg \" + (string)r1 + \" \" + (string)r2 + \" \" + (string)r3 + \" \" + (string)r4);\n"
        + "        llRotTargetRemove(r3);\n"
        + "        llSay(0, \"removed \" + (string)r3);\n";

    private const string TargetsCapEntry =
        "        integer p1 = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        integer p2 = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        integer p3 = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        integer p4 = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        integer q1 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        integer q2 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        integer q3 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        integer q4 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        integer q5 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);\n"
        + "        llSay(0, \"reg \" + (string)p1 + \" \" + (string)p2 + \" \" + (string)p3 + \" \" + (string)p4\n"
        + "            + \" \" + (string)q1 + \" \" + (string)q2 + \" \" + (string)q3 + \" \" + (string)q4 + \" \" + (string)q5);\n";

    private const string TargetsSlotEntry =
        "        integer s1 = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        integer s2 = llTarget(<102.0,100.0,20.0>, 1.0);\n"
        + "        llSay(0, \"reg \" + (string)s1 + \" \" + (string)s2);\n"
        + "        llTargetRemove(s1);\n"
        + "        integer s3 = llTarget(<100.0,100.0,20.0>, 2.0);\n"
        + "        llSay(0, \"refilled \" + (string)s3);\n";

    // The non-finite values are made at run time: the pin's Phlox compiler
    // refuses a float literal that saturates to an infinity (TB309), so
    // llPow(0.0,-1.0) is the +infinity and llSqrt(-1.0) the NaN, and both are
    // named by case in the committed expr.txt.
    private const string TargetsExtremeEntry =
        "        integer e1 = llTarget(<100.0,100.0,20.0>, llPow(0.0,-1.0));\n"
        + "        integer e2 = llTarget(<llSqrt(-1.0),100.0,20.0>, 2.0);\n"
        + "        integer e3 = llTarget(<100.0,100.0,20.0>, llSqrt(-1.0));\n"
        + "        integer e4 = llTarget(<100.0,100.0,20.0>, -2.0);\n"
        + "        integer e5 = llTarget(<100.0,100.0,20.0>, 0.0);\n"
        + "        integer e6 = llRotTarget(<0.0,0.0,0.0,1.0>, llPow(0.0,-1.0));\n"
        + "        integer e7 = llRotTarget(<0.0,0.0,0.0,1.0>, -2.0);\n"
        + "        integer e8 = llRotTarget(<0.0,0.0,0.0,1.0>, llSqrt(-1.0));\n"
        + "        llSay(0, \"reg \" + (string)e1 + \" \" + (string)e2 + \" \" + (string)e3 + \" \" + (string)e4\n"
        + "            + \" \" + (string)e5 + \" \" + (string)e6 + \" \" + (string)e7 + \" \" + (string)e8);\n";

    private static string TargetsPosScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(TargetsQuaternionText);
            sb.Append("default\n{\n");
            sb.Append(TargetsHandlers);
            sb.Append("    state_entry()\n    {\n");
            sb.Append(TargetsPosEntry);
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    private static string TargetsRotScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(TargetsQuaternionText);
            sb.Append("default\n{\n");
            sb.Append(TargetsHandlers);
            sb.Append("    state_entry()\n    {\n");
            sb.Append(TargetsRotEntry);
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    private static string TargetsCapScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(TargetsQuaternionText);
            sb.Append("default\n{\n");
            sb.Append(TargetsHandlers);
            sb.Append("    state_entry()\n    {\n");
            sb.Append(TargetsCapEntry);
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    private static string TargetsSlotScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(TargetsQuaternionText);
            sb.Append("default\n{\n");
            sb.Append(TargetsHandlers);
            sb.Append("    state_entry()\n    {\n");
            sb.Append(TargetsSlotEntry);
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    private static string TargetsExtremeScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(TargetsQuaternionText);
            sb.Append("default\n{\n");
            sb.Append(TargetsHandlers);
            sb.Append("    state_entry()\n    {\n");
            sb.Append(TargetsExtremeEntry);
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunTargets(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── pos: the position kind's reach, miss, boundary and removal ──
        using (var s = MakeTargetsSection(yengine, TargetsPosScript))
        {
            Line(sb, "section pos");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TargetsPosScript))));
            int said = 0;
            PumpTargetsTo(s, 2);
            WriteTargetsSlice(sb, s, ref said);
            // At the start: a reached, b missed, c reached and its reach
            // cancels b's miss, so two at_target and no not_at_target.
            TargetsCheck(sb, s, ref said, 4);
            TargetsMove(sb, s, TargetsMoveNear);
            // 1.5 m east: all three inside their ranges, three at_target.
            TargetsCheck(sb, s, ref said, 7);
            TargetsMove(sb, s, TargetsMoveFar);
            // 3 m east: a missed, b reached and cancels it, c missed again, so
            // one at_target and one not_at_target.
            TargetsCheck(sb, s, ref said, 9);
            TargetsMove(sb, s, TargetsAt);
            // Back at the start: the boundary fires again and d stays silent.
            TargetsCheck(sb, s, ref said, 11);
            WriteTargetsState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── rot: the rotation kind's reach, miss, removal and the wrap ──
        using (var s = MakeTargetsSection(yengine, TargetsRotScript))
        {
            Line(sb, "section rot");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TargetsRotScript))));
            int said = 0;
            PumpTargetsTo(s, 2);
            WriteTargetsSlice(sb, s, ref said);
            // At the identity: r1's angle is 0, r4's is 2π minus 0.398 through
            // the wrap and r2's is π, which the wrap does not take, so two
            // at_rot_target, r2's miss cancelled by r4's reach, and nothing
            // else.
            TargetsCheck(sb, s, ref said, 4);
            TargetsRotate(sb, s, TargetsRotZ180);
            // 180° Z: r2's angle is 0 and r1's and r4's are both π, so one
            // at_rot_target and one not_at_rot_target.
            TargetsCheck(sb, s, ref said, 6);
            TargetsRotate(sb, s, Quaternion.Identity);
            // Back at the identity: r3 stays removed.
            TargetsCheck(sb, s, ref said, 8);
            WriteTargetsState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── cap: the shared per-script cap of eight ──
        using (var s = MakeTargetsSection(yengine, TargetsCapScript))
        {
            Line(sb, "section cap");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TargetsCapScript))));
            int said = 0;
            PumpTargetsTo(s, 1);
            WriteTargetsSlice(sb, s, ref said);
            // Nine registrations, eight survivors: the ninth evicted the first
            // position handle out of m_targets behind a failed m_rotTargets
            // remove, so the one check reaches three positions and five
            // rotations and answers eight events, none of them a not_at.
            TargetsCheck(sb, s, ref said, 9);
            WriteTargetsState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── slot: the freed slot and the order the check walks it in ──
        using (var s = MakeTargetsSection(yengine, TargetsSlotScript))
        {
            Line(sb, "section slot");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TargetsSlotScript))));
            int said = 0;
            PumpTargetsTo(s, 2);
            WriteTargetsSlice(sb, s, ref said);
            // The removed target's slot is reused by the third registration, so
            // the check walks reached-then-missed: one at_target, the miss
            // stands, and one not_at_target. An append-only registry walks
            // missed-then-reached and answers one at_target alone.
            TargetsCheck(sb, s, ref said, 4);
            WriteTargetsState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── extreme: section 1.7's rows, the ones plain LSL reaches ──
        using (var s = MakeTargetsSection(yengine, TargetsExtremeScript))
        {
            Line(sb, "section extreme");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TargetsExtremeScript))));
            int said = 0;
            PumpTargetsTo(s, 1);
            WriteTargetsSlice(sb, s, ref said);
            // At the start, identity: the infinite tolerance reaches, the NaN
            // target and the NaN tolerance do not, the negative position
            // tolerance is squared into 4 and reaches, the zero tolerance
            // reaches a bit-identical pose; of the rotations the infinite
            // tolerance reaches and the negative and NaN ones do not. Three
            // at_target and no not_at_target, one at_rot_target and one
            // not_at_rot_target.
            TargetsCheck(sb, s, ref said, 6);
            TargetsMove(sb, s, TargetsMoveNear);
            // 1.5 m east without turning: the zero tolerance stops reaching and
            // its miss stands, the infinite one still reaches, the two NaN rows
            // still do not, and the rotation block is untouched.
            TargetsCheck(sb, s, ref said, 11);
            WriteTargetsState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A section's harness and part: the chat config and the ChatModule that
    /// records every llSay, the id counter pinned before anything below is
    /// created (Damage.cs 118-122's precedent — the pin seeds it from
    /// Random.Shared, Scene.cs 870, over the field's declared 720000 at
    /// SceneBase.cs 104), and the root part at its start position and the
    /// identity. The script's item is its own: RezScriptInto draws a fresh
    /// asset and item id, so no two sections share a bytecode key.
    /// </summary>
    private static TargetsSection MakeTargetsSection(bool yengine, string script)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        typeof(SceneBase)
            .GetField("m_lastAllocatedLocalId", BindingFlags.NonPublic | BindingFlags.Instance)!
            .SetValue(h.Scene, 720000);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        // The part and not the group: the group's setter starts a crossing and
        // returns without setting outside the region (SceneObjectGroup.cs
        // 938-955), and the part is the root, so its GroupPosition is what
        // 6396 reads and its RotationOffset what 6438 reads.
        part.GroupPosition = TargetsAt;
        part.RotationOffset = Quaternion.Identity;
        UUID item = h.RezScriptInto(part, script);
        var tap = new EventTap(h, item);
        return new TargetsSection(h, group, part, item, tap);
    }

    /// <summary>
    /// Pumps until the run said <paramref name="want"/> lines in total and
    /// settled, then a fixed window, then the exact count: an undershoot stops
    /// at the cap, and an overshoot — an event the design does not expect —
    /// fails here naming the count it found.
    /// </summary>
    private static void PumpTargetsTo(TargetsSection s, int want)
    {
        var h = s.H;
        if (!s.Tap.PumpUntil(() => h.SaidOn.Count >= want && h.RunStateOf(s.Item) == "Waiting", Cap))
            throw new InvalidOperationException(
                $"the targets script did not settle at {want} says: " + h.Diagnose(s.Item));
        s.Tap.PumpFor(TargetsExtraWindow);
        if (h.RunStateOf(s.Item) != "Waiting")
            throw new InvalidOperationException("the targets script is " + h.RunStateOf(s.Item));
        if (h.SaidOn.Count != want)
            throw new InvalidOperationException(
                $"the targets run said {h.SaidOn.Count} lines at a phase that expects {want}");
    }

    /// <summary>
    /// One check phase: the marker, the pin's own call — the group's public
    /// <c>CheckAtTargets</c>, which the harness's tests raise by hand because
    /// no heartbeat runs — the pump to the phase's exact say count, and the
    /// lines the phase produced.
    /// </summary>
    private static void TargetsCheck(StringBuilder sb, TargetsSection s, ref int index, int want)
    {
        Line(sb, "check");
        s.Group.CheckAtTargets();
        PumpTargetsTo(s, want);
        WriteTargetsSlice(sb, s, ref index);
    }

    /// <summary>One move phase: the marker with the pose, then the harness's move.</summary>
    private static void TargetsMove(StringBuilder sb, TargetsSection s, Vector3 at)
    {
        Line(sb, "move " + F(at.X) + " " + F(at.Y) + " " + F(at.Z));
        s.Part.GroupPosition = at;
    }

    /// <summary>One rotate phase: the marker with the quaternion, then the harness's rotation.</summary>
    private static void TargetsRotate(StringBuilder sb, TargetsSection s, Quaternion to)
    {
        Line(sb, "rotate " + F(to.X) + " " + F(to.Y) + " " + F(to.Z) + " " + F(to.W));
        s.Part.RotationOffset = to;
    }

    /// <summary>
    /// The said lines since the last slice, each one on channel 0, as hex —
    /// the writer <see cref="AppendSaidCases"/> uses, called per phase so the
    /// recording interleaves the phase markers and the lines they produce.
    /// </summary>
    private static void WriteTargetsSlice(StringBuilder sb, TargetsSection s, ref int index)
    {
        var said = s.H.SaidOn.ToList();
        for (; index < said.Count; index++)
        {
            var (channel, message) = said[index];
            if (channel != 0)
                throw new InvalidOperationException("the targets script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// The section's registries after its run, each one's handles in
    /// enumeration order — the order the check iterates them (6399, 6443) and
    /// the order a replay's own registry must answer in.
    /// </summary>
    private static void WriteTargetsState(StringBuilder sb, TargetsSection s)
    {
        Line(sb, "state pos-targets" + TargetsHandles(s.Group.AtTargets));
        Line(sb, "state rot-targets" + TargetsHandles(s.Group.RotTargets));
    }

    private static string TargetsHandles<TKey>(Dictionary<int, TKey> dict)
    {
        var sb = new StringBuilder();
        foreach (int handle in dict.Keys)
        {
            sb.Append(' ').Append(handle);
        }
        return sb.ToString();
    }
}