// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q125 (P3.44): the six axis-lock and unlock controls - `JoltPrim.LockAngularMotion`
// (2150-2155: a child forwards to `_linkRoot`, the scene masks the byte with 0x0E,
// then `ApplyRotationLocks`) and `JoltPrim.ApplyRotationLocks` (2157-2177: the
// prim's own axes into the body's frame through `BodyOrientationOf` (236-237), the
// dominant-axis selection with the X >= Y >= Z tie-break), with the backend paths
// behind them: `JoltPhysicsBackend.SetBodyRotationLocks` (2490-2516: the
// unchanged-skip, the record, the mass-properties write and the
// `if (locks != 0) SetAngularVelocity(Zero)` stop-the-turning rule at 2511-2514)
// and `ApplyMassProperties` (2440-2488, the locked-axis inertia surgery with
// `LockedInertiaScale` at 2433). Core hands the root's actor the
// `SceneObjectGroup.axisSelect` bits - set = locked, 0x02 X, 0x04 Y, 0x08 Z
// (`SceneObjectGroup.cs` 187-195, set per axis by `SetAxisRotation`, 6147-6183;
// only the root part takes the call, `SceneObjectPart.cs` 5078-5082). The stored
// byte is re-applied when the body is rebuilt or re-created (650-651, 894-895).
//
// The recording is two sections at the module's own rate (45), boxes and
// cylinders let fall in mid-air 15.5 m above the flat 25 m course so nothing
// touches the ground and every state line is free flight:
//
//   controls section: ten 1 m wood boxes (mass 10, inertia 5/3 about every axis)
//   on a 5 x 2 grid inside the 256 m course. Setup locks: lock-x/y/z take one
//   axis (0x02/0x04/0x08), unlock-x/y/z take all three (0x0E), the rest take
//   none. Beat 1: every box
//   takes one ordinary angular impulse (the llApplyRotationalImpulse form,
//   `AddAngularForce(v, false)`, `JoltPrim.cs` 2199-2208 - the backend takes it
//   divided by LastTimeStep for the next step only, so the impulse delivered is v
//   at any rate; 2.5 N m s on each box's own axis). The locked boxes and the
//   fully locked unlock boxes must not turn: the backend gives a locked axis an
//   infinite inertia, so the impulse lands as zero spin. Beat 2: the three unlock
//   boxes each free one axis (0x0C/0x0B/0x06 - `SetAxisRotation`'s clear-the-bit
//   form, the "one axis free" case the pin's comment at 2143-2149 names). Beat 3:
//   the unlocked boxes take the same impulse and turn at 2.5/(5/3) = 1.5 rad/s
//   about their freed axis, while stop-spin - turning at 1.5 rad/s about Y since
//   beat 1 - takes the all-three lock (0x0E) and the backend's zero-the-spin rule
//   stops it dead: the snapshot at beat 3 is read before the lock, beats 4 and
//   after show it at rest.
//
//   cylinder section: three cylinders (size (1, 1, 2), mass ~15.7, inertia
//   ~1.96 about the axis) take the same 2.5 N m s about Z. A cylinder's body is
//   turned by the axis correction (`JoltScene.cs` 1250-1259: circle profile,
//   straight extrusion, `CreateFromAxisAngle(UnitX, PI/2)`, the Jolt cylinder
//   axis is Y where the prim's is Z), and `ApplyRotationLocks` maps the prim's
//   axes through it: locking prim Z locks the body's Y - the cylinder's own axis
//   - so cyl-lock-z must not turn, while locking prim Y locks a lateral body
//   axis and cyl-lock-y must turn exactly as cyl-free does. The correction words
//   are read from the live actor's `_axisCorrection` (`JoltPrim.cs` 155) and tied
//   to the bits `JoltScene.cs` 1257 stores. `RotationalVelocity` is the raw body
//   frame angular velocity (`JoltPrim.cs` 717: the drain copies `s.AngularVelocity`
//   without undoing the correction), so the state lines carry it as the engine
//   reports it.
//
// Every state line carries the mass, position, both velocities, the orientation
// and the awake bit (the `IsAwake`/`IsBodyAwake` FlagSnap pattern), so what the
// locks hold back and what the impulses deliver are recorded, not implied. The
// facts the row closes on are required before the bytes are written: the actions
// fired the recorded beats and counts, everything is airborne and falls together
// (a lock changes rotation, never the linear fall), the free boxes turn at
// 1.5 rad/s about the impulse axis and only about it, the locked boxes never
// turn and never leave the identity orientation, the setup lock holds the unlock
// boxes against the beat-1 impulse until the unlock frees an axis, the stop-spin
// box turns before its lock and is at rest after it, and the cylinder pair
// separates the axis correction from its absence. Two reads must match. It
// writes fixtures/jolt-record/angular-lock.txt. The pinned checkout is not
// modified.

using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    // The module's own physics rate, the run shape and the snapshot beats:
    // 11.5f/11f is a hair over 11 heartbeats, so the harness runs 12 frames and
    // beat 11 is the last input, as the push-scale recording's 64.5f/11f runs 65.
    const int AngularLockRateHz = 45;
    const float AngularLockDuration = 11.5f / 11f;
    const int AngularLockFrames = 12;
    // The snapshots: the placement and the two pre-action beats, the beats after
    // each action beat while the solver takes the impulses apart, and the late
    // beats that show the spin persists and the stop stays stopped.
    static readonly int[] AngularLockSnapshotBeats = { 0, 1, 2, 3, 4, 5, 6, 8, 10 };
    // The ten boxes and their locals, on a 5 x 2 grid 40 m apart inside the
    // 256 m course (the scene keeps prims out of the border, and every box is
    // 15.5 m above the 25 m ground: airborne for the whole run), none meeting
    // another.
    const uint AngularLockFreeXLocal = 5301;
    const uint AngularLockLockXLocal = 5302;
    const uint AngularLockFreeYLocal = 5303;
    const uint AngularLockLockYLocal = 5304;
    const uint AngularLockFreeZLocal = 5305;
    const uint AngularLockLockZLocal = 5306;
    const uint AngularLockUnlockXLocal = 5307;
    const uint AngularLockUnlockYLocal = 5308;
    const uint AngularLockUnlockZLocal = 5309;
    const uint AngularLockStopSpinLocal = 5310;
    static readonly string[] AngularLockNames =
    {
        "free-x", "lock-x", "free-y", "lock-y", "free-z", "lock-z",
        "unlock-x", "unlock-y", "unlock-z", "stop-spin",
    };
    static readonly uint[] AngularLockLocals =
    {
        AngularLockFreeXLocal, AngularLockLockXLocal, AngularLockFreeYLocal,
        AngularLockLockYLocal, AngularLockFreeZLocal, AngularLockLockZLocal,
        AngularLockUnlockXLocal, AngularLockUnlockYLocal, AngularLockUnlockZLocal,
        AngularLockStopSpinLocal,
    };
    static readonly float[] AngularLockBoxXs = { 68f, 108f, 148f, 188f, 228f, 68f, 108f, 148f, 188f, 228f };
    static readonly float[] AngularLockBoxYs = { 108f, 108f, 108f, 108f, 108f, 148f, 148f, 148f, 148f, 148f };
    const float AngularLockBoxZ = Course.Ground + 15.5f;
    // The impulse the boxes take (ordinary form, N m s): 2.5 about the box's own
    // axis, which over the 5/3 kg m^2 cube inertia is the 1.5 rad/s the facts
    // bracket. Stop-spin turns about Y, the axis it is locked on at beat 3.
    const float AngularLockTorque = 2.5f;
    // The setup locks: one axis for the lock boxes, all three for the unlock
    // boxes (the byte core would hold before the first llSetStatus), none for
    // the rest. The unlock beats clear exactly one bit each.
    static readonly (string Name, byte Axes)[] AngularLockSetupLocks =
    {
        ("lock-x", 0x02), ("lock-y", 0x04), ("lock-z", 0x08),
        ("unlock-x", 0x0E), ("unlock-y", 0x0E), ("unlock-z", 0x0E),
    };
    // The unlock beats clear exactly one bit each: 0x0E without the locked
    // axis's bit (X 0x02, Y 0x04, Z 0x08 - `axisSelect`), so the freed box
    // keeps the other two axes locked, the "one axis free" case.
    static readonly (string Name, byte Axes)[] AngularLockUnlocks =
    {
        ("unlock-x", 0x0C), ("unlock-y", 0x0B), ("unlock-z", 0x06),
    };
    const byte AngularLockStopSpinLock = 0x0E;
    // The three cylinders and their locals: a free one and one locked on each of
    // the two prim axes the axis correction separates (prim Z is the cylinder's
    // own axis, prim Y a lateral one).
    const uint AngularLockCylFreeLocal = 5321;
    const uint AngularLockCylLockZLocal = 5322;
    const uint AngularLockCylLockYLocal = 5323;
    static readonly string[] AngularLockCylNames = { "cyl-free", "cyl-lock-z", "cyl-lock-y" };
    static readonly uint[] AngularLockCylLocals =
    {
        AngularLockCylFreeLocal, AngularLockCylLockZLocal, AngularLockCylLockYLocal,
    };
    static readonly float[] AngularLockCylXs = { 108f, 128f, 148f };
    static readonly (string Name, byte Axes)[] AngularLockCylSetupLocks =
    {
        ("cyl-lock-z", 0x08), ("cyl-lock-y", 0x04),
    };
    // The correction words `JoltScene.cs` 1257 stores for the cylinder fast path
    // (CreateFromAxisAngle(UnitX, PI/2)); the recording reads the actor's own
    // `_axisCorrection` and the fact ties it to these bits, the same words the
    // Rust side's analytic cylinder axis carries.
    const uint AngularLockCorrectionX = 0x3F3504F3;
    const uint AngularLockCorrectionY = 0x00000000;
    const uint AngularLockCorrectionZ = 0x00000000;
    const uint AngularLockCorrectionW = 0x3F3504F3;
    // The fact bounds. Every one is wider than the measured number it guards and
    // narrower than the wrong implementation it refuses: a push-form impulse
    // (2.5/dt rad/s, about 0.03), a dropped setup lock (the unlock boxes turn at
    // beat 2), a lock that leaks rotation, a missing stop-the-spin rule (the
    // stop-spin box keeps its 1.5 rad/s), a correction the mapping ignores
    // (cyl-lock-z turns, or cyl-lock-y turns differently), a dropped or repeated
    // action, and a box that meets the ground all move the numbers past these.
    const float AngularLockSpinLo = 1.0f;
    const float AngularLockSpinHi = 2.0f;
    const float AngularLockSpinLateLo = 0.8f;
    const float AngularLockSpinLateHi = 2.2f;
    const float AngularLockStillBound = 0.001f;
    const float AngularLockAxisBound = 0.01f;
    const float AngularLockEqBound = 0.0001f;
    const float AngularLockFallBound = 1.0f;
    const float AngularLockIdentityBound = 0.000001f;
    const float AngularLockCylSpinLo = 0.9f;
    const float AngularLockCylSpinHi = 1.8f;
    const float AngularLockCylSpinLateLo = 0.7f;
    const float AngularLockCylSpinLateHi = 2.0f;

    internal static string AngularLockText()
    {
        string first = CaptureAngularLock();
        string second = CaptureAngularLock();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("angular lock differed between two reads");
        return first.Replace("\r\n", "\n");
    }

    static string CaptureAngularLock()
    {
        NativeIdentity native = RequireAnchor();
        AngularLockRun controls = RunAngularLockControls(AngularLockRateHz);
        AngularLockRun cylinder = RunAngularLockCylinders(AngularLockRateHz);
        RequireAngularLockFacts(controls, cylinder);

        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("channel harness\n");
        text.Append("scenario angular-lock\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source_lock_angular_motion JoltPrim.cs 2150-2155\n");
        text.Append("source_apply_rotation_locks JoltPrim.cs 2157-2177\n");
        text.Append("source_rotation_locks_field JoltPrim.cs 1615\n");
        text.Append("source_reapply_new_body JoltPrim.cs 650-651\n");
        text.Append("source_unpark_reapply JoltPrim.cs 894-895\n");
        text.Append("source_axis_select SceneObjectGroup.cs 187-195\n");
        text.Append("source_set_axis_rotation SceneObjectGroup.cs 6147-6183\n");
        text.Append("source_body_orientation JoltPrim.cs 236-237\n");
        text.Append("source_add_to_physics_locks SceneObjectPart.cs 5078-5082\n");
        text.Append("source_set_body_rotation_locks JoltPhysicsBackend.cs 2490-2516\n");
        text.Append("source_apply_mass_properties JoltPhysicsBackend.cs 2440-2488\n");
        text.Append("source_locked_inertia_scale JoltPhysicsBackend.cs 2433\n");
        text.Append("source_stop_the_spin JoltPhysicsBackend.cs 2511-2514\n");
        text.Append("source_cylinder_correction JoltScene.cs 1250-1259\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');
        text.Append("rate_hz ").Append(AngularLockRateHz.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F(controls.Heartbeat)).Append('\n');
        AppendAngularLockVector(text, "gravity", controls.GravityX, controls.GravityY, controls.GravityZ);
        text.Append("linear_damping ").Append(F(controls.LinearDamping)).Append('\n');
        text.Append("angular_damping ").Append(F(controls.AngularDamping)).Append('\n');
        text.Append("terrain ").Append(F(Course.Ground)).Append('\n');
        text.Append("reads 2\n");
        text.Append('\n');
        AppendAngularLockRun(text, "controls", controls);
        AppendAngularLockRun(text, "cylinder", cylinder);
        ConfirmLoaded(native);
        return text.ToString();
    }

    /// One run's whole recording: the section marker, the inputs, the setup
    /// locks, the actions and every snapshot in beat order.
    static void AppendAngularLockRun(StringBuilder text, string section, AngularLockRun run)
    {
        text.Append("section ").Append(section).Append('\n');
        text.Append("physics_rate_hz ").Append(run.PhysicsRateHz.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(run.Frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(run.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("last_time_step ").Append(F(run.LastTimeStep)).Append('\n');
        text.Append("push_force_scale ").Append(F(run.PushForceScale)).Append('\n');
        text.Append("mass ").Append(F(run.Mass)).Append('\n');
        if (run.Cylinders)
        {
            text.Append("cyl_radius ").Append(F(0.5f)).Append('\n');
            text.Append("cyl_half_height ").Append(F(1f)).Append('\n');
            text.Append("cyl_correction ").Append(string.Join(" ", run.Correction.Select(F))).Append('\n');
        }
        else
        {
            text.Append("box_half 3F000000 3F000000 3F000000\n");
        }
        foreach (AngularLockBox box in run.Boxes)
        {
            text.Append("box ").Append(box.Name).Append(' ')
                .Append(box.Local.ToString(CultureInfo.InvariantCulture)).Append(" pos ");
            AppendAngularLockVectorWords(text, box.Pos);
            text.Append('\n');
        }
        foreach (AngularLockBox box in run.Boxes)
        {
            text.Append("setup_lock ").Append(box.Name).Append(' ')
                .Append(box.SetupLock.ToString("X2", CultureInfo.InvariantCulture)).Append('\n');
        }
        foreach (int beat in run.ActionBeats.Keys.OrderBy(b => b))
            text.Append("actions beat ").Append(beat.ToString(CultureInfo.InvariantCulture))
                .Append(" count ").Append(run.ActionBeats[beat].ToString(CultureInfo.InvariantCulture)).Append('\n');
        foreach (AngularLockAction action in run.Actions)
        {
            if (action.IsLock)
            {
                text.Append("lock ").Append(action.Name).Append(" beat ")
                    .Append(action.Beat.ToString(CultureInfo.InvariantCulture))
                    .Append(" axes ").Append(action.Axes.ToString("X2", CultureInfo.InvariantCulture)).Append('\n');
            }
            else
            {
                text.Append("impulse ").Append(action.Name).Append(" beat ")
                    .Append(action.Beat.ToString(CultureInfo.InvariantCulture)).Append(" vec ");
                AppendAngularLockVectorWords(text, action.Vec);
                text.Append('\n');
            }
        }
        foreach (AngularLockSnap snap in run.Snaps)
        {
            text.Append("state ").Append(snap.Name).Append(" beat ").Append(snap.Beat.ToString(CultureInfo.InvariantCulture))
                .Append(" local ").Append(snap.Local.ToString(CultureInfo.InvariantCulture))
                .Append(" mass ").Append(F(snap.Mass))
                .Append(" pos ");
            AppendAngularLockVectorWords(text, snap.Pos);
            text.Append(" vel ");
            AppendAngularLockVectorWords(text, snap.Vel);
            text.Append(" avel ");
            AppendAngularLockVectorWords(text, snap.Avel);
            text.Append(" quat ").Append(F(snap.Quat.X)).Append(' ').Append(F(snap.Quat.Y)).Append(' ').Append(F(snap.Quat.Z)).Append(' ').Append(F(snap.Quat.W))
                .Append(" awake ").Append(snap.Awake ? "1" : "0").Append('\n');
        }
        text.Append('\n');
    }

    static void AppendAngularLockVector(StringBuilder text, string key, float x, float y, float z)
    {
        text.Append(key).Append(' ');
        text.Append(F(x)).Append(' ').Append(F(y)).Append(' ').Append(F(z)).Append('\n');
    }

    static void AppendAngularLockVectorWords(StringBuilder text, Vector3 v)
    {
        text.Append(F(v.X)).Append(' ').Append(F(v.Y)).Append(' ').Append(F(v.Z));
    }

    /// The controls section: ten boxes in free flight, the setup locks, the
    /// beat-1 impulses, the beat-2 unlocks, the beat-3 impulses and the
    /// stop-spin lock, every box snapshotted on the recorded beats.
    static AngularLockRun RunAngularLockControls(int physicsRateHz)
    {
        var run = new AngularLockRun { PhysicsRateHz = physicsRateHz };
        var actors = new Dictionary<string, PhysicsActor>();
        var actions = new List<AngularLockAction>();
        foreach ((string name, byte axes) in AngularLockSetupLocks)
            run.SetupLocks[name] = axes;

        foreach (string name in AngularLockNames)
        {
            // Beat 1: every box takes the ordinary-form impulse on its own axis.
            Vector3 torque = name switch
            {
                "free-x" or "lock-x" or "unlock-x" => new Vector3(AngularLockTorque, 0f, 0f),
                "free-y" or "lock-y" or "unlock-y" or "stop-spin" => new Vector3(0f, AngularLockTorque, 0f),
                _ => new Vector3(0f, 0f, AngularLockTorque),
            };
            actions.Add(new AngularLockAction { Name = name, Beat = 1, Vec = torque });
        }
        // Beat 2: the unlock boxes each free one axis. Beat 3: they take the
        // impulse again, and stop-spin takes the all-three lock.
        foreach ((string name, byte axes) in AngularLockUnlocks)
            actions.Add(new AngularLockAction { Name = name, Beat = 2, IsLock = true, Axes = axes });
        foreach (string name in new[] { "unlock-x", "unlock-y", "unlock-z" })
        {
            Vector3 torque = name switch
            {
                "unlock-x" => new Vector3(AngularLockTorque, 0f, 0f),
                "unlock-y" => new Vector3(0f, AngularLockTorque, 0f),
                _ => new Vector3(0f, 0f, AngularLockTorque),
            };
            actions.Add(new AngularLockAction { Name = name, Beat = 3, Vec = torque });
        }
        actions.Add(new AngularLockAction { Name = "stop-spin", Beat = 3, IsLock = true, Axes = AngularLockStopSpinLock });
        run.Actions = actions;

        var scenario = new Scenario
        {
            Name = "angular-lock",
            Description = "Ten boxes in free flight take axis locks and unlocks and one ordinary angular impulse each: locked boxes never turn, unlocked ones turn at the impulse's 1.5 rad/s, and a lock stops a turning body dead.",
            DefaultDuration = _ => AngularLockDuration,
            Setup = r =>
            {
                ReadAngularLockSceneConfig(run, r);
                PrimitiveBaseShape box = PrimitiveBaseShape.CreateBox();
                for (int i = 0; i < AngularLockNames.Length; i++)
                {
                    PhysicsActor actor = r.AddPart(box, new Vector3(1f, 1f, 1f), new Vector3(AngularLockBoxXs[i], AngularLockBoxYs[i], AngularLockBoxZ), Quaternion.Identity, true, AngularLockLocals[i]);
                    actors[AngularLockNames[i]] = actor;
                    run.Boxes.Add(new AngularLockBox
                    {
                        Name = AngularLockNames[i],
                        Local = AngularLockLocals[i],
                        Pos = actor.Position,
                        SetupLock = run.SetupLocks.TryGetValue(AngularLockNames[i], out byte setup) ? setup : (byte)0,
                    });
                }
                run.Mass = actors["free-x"].Mass;
                if (!float.IsFinite(run.Mass) || run.Mass <= 0f)
                    throw new InvalidOperationException("angular lock box mass was " + run.Mass.ToString("R", CultureInfo.InvariantCulture));
                foreach ((string name, byte axes) in AngularLockSetupLocks)
                    actors[name].LockAngularMotion(axes);
                r.Actor = actors["free-x"];
                r.ActorSize = new Vector3(1f, 1f, 1f);
            },
            Input = r =>
            {
                int beat = r.Heartbeats;
                if (beat == 1)
                    ReadAngularLockStepTiming(run, r);
                if (Array.IndexOf(AngularLockSnapshotBeats, beat) >= 0)
                    AngularLockSnapshot(run, actors, AngularLockNames, beat);
                foreach (AngularLockAction action in run.Actions)
                {
                    if (action.Beat != beat)
                        continue;
                    run.ActionCount++;
                    run.ActionBeats[beat] = run.ActionBeats.TryGetValue(beat, out int seen) ? seen + 1 : 1;
                    if (action.IsLock)
                        actors[action.Name].LockAngularMotion(action.Axes);
                    else
                        actors[action.Name].AddAngularForce(action.Vec, false);
                }
            },
        };
        RunResult result = Harness.Run(scenario, new HarnessOptions
        {
            PhysicsRateHz = physicsRateHz,
            Duration = AngularLockDuration,
            WarmUpStep = false,
        });
        RequireRunShape(result, physicsRateHz, AngularLockFrames, "angular lock");
        run.Frames = AngularLockFrames;
        return run;
    }

    /// The cylinder section: three cylinders in free flight take the same
    /// ordinary-form impulse about Z; the axis correction decides which body
    /// axis each prim-axis lock holds back.
    static AngularLockRun RunAngularLockCylinders(int physicsRateHz)
    {
        var run = new AngularLockRun { PhysicsRateHz = physicsRateHz, Cylinders = true };
        var actors = new Dictionary<string, PhysicsActor>();
        var actions = new List<AngularLockAction>();
        foreach ((string name, byte axes) in AngularLockCylSetupLocks)
            run.SetupLocks[name] = axes;
        foreach (string name in AngularLockCylNames)
            actions.Add(new AngularLockAction
            {
                Name = name,
                Beat = 1,
                Vec = new Vector3(0f, 0f, AngularLockTorque),
            });
        run.Actions = actions;

        var scenario = new Scenario
        {
            Name = "angular-lock-cyl",
            Description = "Three cylinders in free flight take one ordinary angular impulse about Z: the axis correction makes the prim-Z lock the cylinder's own axis (no turn) and the prim-Y lock a lateral one (turns as the free cylinder does).",
            DefaultDuration = _ => AngularLockDuration,
            Setup = r =>
            {
                ReadAngularLockSceneConfig(run, r);
                for (int i = 0; i < AngularLockCylNames.Length; i++)
                {
                    PhysicsActor actor = r.AddPart(CircleStraight(), new Vector3(1f, 1f, 2f), new Vector3(AngularLockCylXs[i], 128f, AngularLockBoxZ), Quaternion.Identity, true, AngularLockCylLocals[i]);
                    actors[AngularLockCylNames[i]] = actor;
                    run.Boxes.Add(new AngularLockBox
                    {
                        Name = AngularLockCylNames[i],
                        Local = AngularLockCylLocals[i],
                        Pos = actor.Position,
                        SetupLock = run.SetupLocks.TryGetValue(AngularLockCylNames[i], out byte setup) ? setup : (byte)0,
                    });
                }
                run.Mass = actors["cyl-free"].Mass;
                if (!float.IsFinite(run.Mass) || run.Mass <= 0f)
                    throw new InvalidOperationException("angular lock cylinder mass was " + run.Mass.ToString("R", CultureInfo.InvariantCulture));
                object correction = Member(actors["cyl-free"], "_axisCorrection");
                run.Correction = new[]
                {
                    Component(correction, "X"),
                    Component(correction, "Y"),
                    Component(correction, "Z"),
                    Component(correction, "W"),
                };
                foreach ((string name, byte axes) in AngularLockCylSetupLocks)
                    actors[name].LockAngularMotion(axes);
                r.Actor = actors["cyl-free"];
                r.ActorSize = new Vector3(1f, 1f, 2f);
            },
            Input = r =>
            {
                int beat = r.Heartbeats;
                if (beat == 1)
                    ReadAngularLockStepTiming(run, r);
                if (Array.IndexOf(AngularLockSnapshotBeats, beat) >= 0)
                    AngularLockSnapshot(run, actors, AngularLockCylNames, beat);
                foreach (AngularLockAction action in run.Actions)
                {
                    if (action.Beat != beat)
                        continue;
                    run.ActionCount++;
                    run.ActionBeats[beat] = run.ActionBeats.TryGetValue(beat, out int seen) ? seen + 1 : 1;
                    actors[action.Name].AddAngularForce(action.Vec, false);
                }
            },
        };
        RunResult result = Harness.Run(scenario, new HarnessOptions
        {
            PhysicsRateHz = physicsRateHz,
            Duration = AngularLockDuration,
            WarmUpStep = false,
        });
        RequireRunShape(result, physicsRateHz, AngularLockFrames, "angular lock cylinder");
        run.Frames = AngularLockFrames;
        return run;
    }

    /// The scene's own configuration, read from the live scene: the solver
    /// facts every header line names.
    static void ReadAngularLockSceneConfig(AngularLockRun run, Run r)
    {
        run.Heartbeat = (float)r.Dt;
        object scene = r.PhysicsScene;
        object gravity = Member(scene, "DefaultGravity");
        run.GravityX = Component(gravity, "X");
        run.GravityY = Component(gravity, "Y");
        run.GravityZ = Component(gravity, "Z");
        run.LinearDamping = (float)Member(scene, "PrimLinearDamping");
        run.AngularDamping = (float)Member(scene, "PrimAngularDamping");
        run.CollisionSteps = (int)Member(scene, "CollisionSteps");
        run.MaxAngularSpeed = (float)Member(scene, "BodyMaxAngularSpeed");
        if (!float.IsFinite(run.Heartbeat) || run.Heartbeat <= 0f
            || !float.IsFinite(run.MaxAngularSpeed) || run.MaxAngularSpeed <= 0f
            || !float.IsFinite(run.LinearDamping) || !float.IsFinite(run.AngularDamping)
            || run.CollisionSteps < 1 || !float.IsFinite(run.GravityZ))
            throw new InvalidOperationException("angular lock scene config was incomplete");
    }

    /// The two `JoltScene` timing fields at the moment the first impulse is
    /// made: the values the ordinary form's division reads.
    static void ReadAngularLockStepTiming(AngularLockRun run, Run r)
    {
        object scene = r.PhysicsScene;
        run.LastTimeStep = (float)Member(scene, "LastTimeStep");
        run.PushForceScale = (float)Member(scene, "PushForceScale");
        if (!float.IsFinite(run.LastTimeStep) || run.LastTimeStep <= 0f
            || !float.IsFinite(run.PushForceScale) || run.PushForceScale <= 0f)
            throw new InvalidOperationException("angular lock scene timing was " + run.LastTimeStep.ToString("R", CultureInfo.InvariantCulture) + " / " + run.PushForceScale.ToString("R", CultureInfo.InvariantCulture));
    }

    static void AngularLockSnapshot(AngularLockRun run, Dictionary<string, PhysicsActor> actors, string[] names, int beat)
    {
        foreach (string name in names)
        {
            PhysicsActor actor = actors[name];
            run.Snaps.Add(new AngularLockSnap
            {
                Name = name,
                Beat = beat,
                Local = actor.LocalID,
                Mass = actor.Mass,
                Pos = actor.Position,
                Vel = actor.Velocity,
                Avel = actor.RotationalVelocity,
                Quat = actor.Orientation,
                Awake = IsAwake(actor),
            });
        }
    }

    /// The facts the row closes on, required before the bytes are recorded: a
    /// module that dropped the mask, forgot the setup lock, let a locked axis
    /// turn, missed the stop-the-spin rule, ignored the axis correction, dropped
    /// or repeated an action, or let a box reach the ground fails here instead
    /// of recording different bytes.
    static void RequireAngularLockFacts(AngularLockRun controls, AngularLockRun cylinder)
    {
        foreach (AngularLockRun run in new[] { controls, cylinder })
        {
            if (run.GravityX != controls.GravityX || run.GravityY != controls.GravityY || run.GravityZ != controls.GravityZ
                || run.LinearDamping != controls.LinearDamping || run.AngularDamping != controls.AngularDamping
                || run.MaxAngularSpeed != controls.MaxAngularSpeed)
                throw new InvalidOperationException("the angular lock runs did not share the scene config");
            foreach (AngularLockBox box in run.Boxes)
                if (box.Pos.Z <= Course.Ground + 0.5f)
                    throw new InvalidOperationException(box.Name + " started at or below the course");
        }

        // ---- the controls section ----
        if (controls.ActionCount != 17 || controls.ActionBeats.Count != 3
            || controls.ActionBeats[1] != 10 || controls.ActionBeats[2] != 3 || controls.ActionBeats[3] != 4)
            throw new InvalidOperationException("angular lock actions: " + controls.ActionCount.ToString(CultureInfo.InvariantCulture)
                + " total, beat 1 " + controls.ActionBeats.GetValueOrDefault(1).ToString(CultureInfo.InvariantCulture)
                + ", beat 2 " + controls.ActionBeats.GetValueOrDefault(2).ToString(CultureInfo.InvariantCulture)
                + ", beat 3 " + controls.ActionBeats.GetValueOrDefault(3).ToString(CultureInfo.InvariantCulture));
        foreach (KeyValuePair<int, int> pair in controls.ActionBeats)
            if (pair.Key != 1 && pair.Key != 2 && pair.Key != 3)
                throw new InvalidOperationException("angular lock fired " + pair.Value.ToString(CultureInfo.InvariantCulture) + " actions at beat " + pair.Key.ToString(CultureInfo.InvariantCulture));

        RequireAngularLockAirborneAndTogether(controls, false);

        // Beat 2, read after the beat-1 impulses and their step: the free boxes
        // turn at the impulse's 1.5 rad/s about the impulse axis and only about
        // it; the locked boxes and the still-locked unlock boxes do not turn at
        // all; stop-spin turns about Y.
        foreach (string name in new[] { "free-x", "lock-x", "free-y", "lock-y", "free-z", "lock-z", "unlock-x", "unlock-y", "unlock-z", "stop-spin" })
        {
            if (!controls.Snap(name, 2).Awake)
                throw new InvalidOperationException(name + " was asleep after its impulse");
        }
        RequireAngularLockSpinAxis(controls.Snap("free-x", 2), 0);
        RequireAngularLockSpinAxis(controls.Snap("free-y", 2), 1);
        RequireAngularLockSpinAxis(controls.Snap("free-z", 2), 2);
        RequireAngularLockSpinAxis(controls.Snap("stop-spin", 2), 1);
        foreach (string name in new[] { "lock-x", "lock-y", "lock-z", "unlock-x", "unlock-y", "unlock-z" })
            RequireAngularLockStill(controls.Snap(name, 2), name);
        // The locked boxes never leave the identity orientation.
        foreach (int beat in AngularLockSnapshotBeats)
            foreach (string name in new[] { "lock-x", "lock-y", "lock-z" })
            {
                Quaternion quat = controls.Snap(name, beat).Quat;
                if (MathF.Abs(quat.X) > AngularLockIdentityBound || MathF.Abs(quat.Y) > AngularLockIdentityBound
                    || MathF.Abs(quat.Z) > AngularLockIdentityBound || MathF.Abs(quat.W - 1f) > AngularLockIdentityBound)
                    throw new InvalidOperationException(name + " left the identity orientation at beat " + beat.ToString(CultureInfo.InvariantCulture));
            }
        // The masses are one shape's: the lock surgery changes rotation, never
        // the mass the solver carries.
        foreach (AngularLockSnap snap in controls.Snaps)
            if (MathF.Abs(snap.Mass - controls.Mass) > AngularLockEqBound)
                throw new InvalidOperationException(snap.Name + " mass was " + snap.Mass.ToString("R", CultureInfo.InvariantCulture) + " against " + controls.Mass.ToString("R", CultureInfo.InvariantCulture));

        // Beat 3, read before its actions: the unlocked boxes are still at rest
        // (the unlock freed an axis but nothing has turned them yet), and
        // stop-spin is still turning - the lock it is about to take is what
        // stops it.
        foreach (string name in new[] { "unlock-x", "unlock-y", "unlock-z" })
            RequireAngularLockStill(controls.Snap(name, 3), name);
        RequireAngularLockSpinAxis(controls.Snap("stop-spin", 3), 1);

        // Beats 4 to 10: the unlocked boxes turn about their freed axis and keep
        // turning, the free boxes keep their spin, stop-spin stays stopped and
        // the locked boxes never moved.
        foreach (int beat in new[] { 4, 5, 6 })
        {
            RequireAngularLockSpinAxis(controls.Snap("unlock-x", beat), 0);
            RequireAngularLockSpinAxis(controls.Snap("unlock-y", beat), 1);
            RequireAngularLockSpinAxis(controls.Snap("unlock-z", beat), 2);
            RequireAngularLockSpinAxis(controls.Snap("free-x", beat), 0);
            RequireAngularLockSpinAxis(controls.Snap("free-y", beat), 1);
            RequireAngularLockSpinAxis(controls.Snap("free-z", beat), 2);
            RequireAngularLockStill(controls.Snap("stop-spin", beat), "stop-spin");
            foreach (string name in new[] { "lock-x", "lock-y", "lock-z" })
                RequireAngularLockStill(controls.Snap(name, beat), name);
        }
        foreach (int beat in new[] { 8, 10 })
        {
            RequireAngularLockLateSpin(controls.Snap("unlock-x", beat), 0);
            RequireAngularLockLateSpin(controls.Snap("unlock-y", beat), 1);
            RequireAngularLockLateSpin(controls.Snap("unlock-z", beat), 2);
            RequireAngularLockLateSpin(controls.Snap("free-x", beat), 0);
            RequireAngularLockLateSpin(controls.Snap("free-y", beat), 1);
            RequireAngularLockLateSpin(controls.Snap("free-z", beat), 2);
            RequireAngularLockStill(controls.Snap("stop-spin", beat), "stop-spin");
            foreach (string name in new[] { "lock-x", "lock-y", "lock-z" })
                RequireAngularLockStill(controls.Snap(name, beat), name);
        }

        // ---- the cylinder section ----
        if (cylinder.ActionCount != 3 || cylinder.ActionBeats.Count != 1 || cylinder.ActionBeats[1] != 3)
            throw new InvalidOperationException("angular lock cylinder actions: " + cylinder.ActionCount.ToString(CultureInfo.InvariantCulture));
        // The correction the actor carries is the one JoltScene.cs 1257 stores.
        if (BitConverter.SingleToInt32Bits(cylinder.Correction[0]) != (int)AngularLockCorrectionX
            || BitConverter.SingleToInt32Bits(cylinder.Correction[1]) != (int)AngularLockCorrectionY
            || BitConverter.SingleToInt32Bits(cylinder.Correction[2]) != (int)AngularLockCorrectionZ
            || BitConverter.SingleToInt32Bits(cylinder.Correction[3]) != (int)AngularLockCorrectionW)
            throw new InvalidOperationException("the cylinder correction was " + string.Join(" ", cylinder.Correction.Select(w => BitConverter.SingleToInt32Bits(w).ToString("X8", CultureInfo.InvariantCulture))) + ", not the documented bits");
        float length = MathF.Sqrt(cylinder.Correction[0] * cylinder.Correction[0] + cylinder.Correction[1] * cylinder.Correction[1]
            + cylinder.Correction[2] * cylinder.Correction[2] + cylinder.Correction[3] * cylinder.Correction[3]);
        if (MathF.Abs(length - 1f) > AngularLockIdentityBound)
            throw new InvalidOperationException("the cylinder correction was not unit: " + length.ToString("R", CultureInfo.InvariantCulture));
        foreach (AngularLockSnap snap in cylinder.Snaps)
            if (MathF.Abs(snap.Mass - cylinder.Mass) > AngularLockEqBound)
                throw new InvalidOperationException(snap.Name + " mass was " + snap.Mass.ToString("R", CultureInfo.InvariantCulture) + " against " + cylinder.Mass.ToString("R", CultureInfo.InvariantCulture));

        RequireAngularLockAirborneAndTogether(cylinder, true);

        // Beat 2: the free cylinder and the laterally locked one turn the same
        // (the zeroed lateral axis is orthogonal to the spin path), the
        // axially locked one does not turn, and it never leaves the identity
        // orientation - the correction's proof in the state words.
        AngularLockSnap cylFree = cylinder.Snap("cyl-free", 2);
        AngularLockSnap cylLockY = cylinder.Snap("cyl-lock-y", 2);
        AngularLockSnap cylLockZ = cylinder.Snap("cyl-lock-z", 2);
        if (!cylFree.Awake || !cylLockY.Awake || !cylLockZ.Awake)
            throw new InvalidOperationException("a cylinder was asleep after its impulse");
        float cylSpin = Length(cylFree.Avel);
        if (cylSpin < AngularLockCylSpinLo || cylSpin > AngularLockCylSpinHi)
            throw new InvalidOperationException("the free cylinder turned at " + cylSpin.ToString("R", CultureInfo.InvariantCulture) + " rad/s");
        float cylLockYSpin = Length(cylLockY.Avel);
        if (cylLockYSpin < AngularLockCylSpinLo || cylLockYSpin > AngularLockCylSpinHi)
            throw new InvalidOperationException("the laterally locked cylinder turned at " + cylLockYSpin.ToString("R", CultureInfo.InvariantCulture) + " rad/s");
        foreach (int i in new[] { 0, 1, 2 })
        {
            float gap = MathF.Abs(new[] { cylFree.Avel.X, cylFree.Avel.Y, cylFree.Avel.Z }[i] - new[] { cylLockY.Avel.X, cylLockY.Avel.Y, cylLockY.Avel.Z }[i]);
            if (gap > AngularLockEqBound)
                throw new InvalidOperationException("the laterally locked cylinder's spin differed from the free one by " + gap.ToString("R", CultureInfo.InvariantCulture));
        }
        RequireAngularLockStill(cylLockZ, "cyl-lock-z");
        foreach (int beat in AngularLockSnapshotBeats)
        {
            Quaternion quat = cylinder.Snap("cyl-lock-z", beat).Quat;
            if (MathF.Abs(quat.X) > AngularLockIdentityBound || MathF.Abs(quat.Y) > AngularLockIdentityBound
                || MathF.Abs(quat.Z) > AngularLockIdentityBound || MathF.Abs(quat.W - 1f) > AngularLockIdentityBound)
                throw new InvalidOperationException("cyl-lock-z left the identity orientation at beat " + beat.ToString(CultureInfo.InvariantCulture));
        }
        foreach (int beat in new[] { 4, 5, 6, 8, 10 })
        {
            AngularLockSnap free = cylinder.Snap("cyl-free", beat);
            AngularLockSnap lockY = cylinder.Snap("cyl-lock-y", beat);
            float spin = Length(free.Avel);
            if (spin < AngularLockCylSpinLateLo || spin > AngularLockCylSpinLateHi)
                throw new InvalidOperationException("the free cylinder's spin at beat " + beat.ToString(CultureInfo.InvariantCulture) + " was " + spin.ToString("R", CultureInfo.InvariantCulture));
            float lockSpin = Length(lockY.Avel);
            if (lockSpin < AngularLockCylSpinLateLo || lockSpin > AngularLockCylSpinLateHi)
                throw new InvalidOperationException("the laterally locked cylinder's spin at beat " + beat.ToString(CultureInfo.InvariantCulture) + " was " + lockSpin.ToString("R", CultureInfo.InvariantCulture));
            RequireAngularLockStill(cylinder.Snap("cyl-lock-z", beat), "cyl-lock-z");
        }
    }

    /// Everything is airborne for the whole run and falls together: a lock
    /// changes rotation, never the linear fall, so the boxes' and the
    /// cylinders' relative drops stay equal to the last beat.
    static void RequireAngularLockAirborneAndTogether(AngularLockRun run, bool cylinders)
    {
        foreach (int beat in AngularLockSnapshotBeats)
        {
            float[] dropMin = { float.MaxValue, float.MaxValue, float.MaxValue };
            float[] dropMax = { float.MinValue, float.MinValue, float.MinValue };
            foreach (AngularLockBox box in run.Boxes)
            {
                AngularLockSnap snap = run.Snap(box.Name, beat);
                float half = cylinders ? 1f : 0.5f;
                if (snap.Pos.Z - half <= Course.Ground)
                    throw new InvalidOperationException(box.Name + " reached the ground at beat " + beat.ToString(CultureInfo.InvariantCulture));
                if (!float.IsFinite(snap.Vel.Y))
                    throw new InvalidOperationException(box.Name + " had a non-finite lateral velocity");
                for (int axis = 0; axis < 3; axis++)
                {
                    float drop = new[] { snap.Pos.X, snap.Pos.Y, snap.Pos.Z }[axis]
                        - new[] { box.Pos.X, box.Pos.Y, box.Pos.Z }[axis];
                    dropMin[axis] = MathF.Min(dropMin[axis], drop);
                    dropMax[axis] = MathF.Max(dropMax[axis], drop);
                }
            }
            for (int axis = 0; axis < 3; axis++)
            {
                if (dropMax[axis] - dropMin[axis] > AngularLockEqBound)
                {
                    var detail = new StringBuilder();
                    foreach (AngularLockBox box in run.Boxes)
                    {
                        AngularLockSnap snap = run.Snap(box.Name, beat);
                        detail.Append(box.Name).Append("(init ")
                            .Append(box.Pos.X.ToString("R", CultureInfo.InvariantCulture)).Append(',')
                            .Append(box.Pos.Y.ToString("R", CultureInfo.InvariantCulture)).Append(',')
                            .Append(box.Pos.Z.ToString("R", CultureInfo.InvariantCulture)).Append(" now ")
                            .Append(snap.Pos.X.ToString("R", CultureInfo.InvariantCulture)).Append(',')
                            .Append(snap.Pos.Y.ToString("R", CultureInfo.InvariantCulture)).Append(',')
                            .Append(snap.Pos.Z.ToString("R", CultureInfo.InvariantCulture)).Append(") ");
                    }
                    throw new InvalidOperationException("the angular lock bodies did not fall together at beat " + beat.ToString(CultureInfo.InvariantCulture) + ", axis " + axis.ToString(CultureInfo.InvariantCulture) + ": " + (dropMax[axis] - dropMin[axis]).ToString("R", CultureInfo.InvariantCulture) + " — " + detail.ToString());
                }
            }
        }
        // Airborne at the last snapshot: more than a metre of fall, well clear
        // of the course.
        foreach (AngularLockBox box in run.Boxes)
        {
            AngularLockSnap last = run.Snap(box.Name, 10);
            float dropped = box.Pos.Z - last.Pos.Z;
            if (dropped < AngularLockFallBound)
                throw new InvalidOperationException(box.Name + " fell only " + dropped.ToString("R", CultureInfo.InvariantCulture) + " m by beat 10");
        }
    }

    /// A box turning at the impulse's spin about `axis` (0 X, 1 Y, 2 Z) and
    /// about nothing else.
    static void RequireAngularLockSpinAxis(AngularLockSnap snap, int axis)
    {
        float[] parts = { snap.Avel.X, snap.Avel.Y, snap.Avel.Z };
        if (MathF.Abs(parts[axis]) < AngularLockSpinLo || MathF.Abs(parts[axis]) > AngularLockSpinHi)
            throw new InvalidOperationException(snap.Name + " turn at beat " + snap.Beat.ToString(CultureInfo.InvariantCulture) + " was " + parts[axis].ToString("R", CultureInfo.InvariantCulture) + " rad/s");
        for (int i = 0; i < 3; i++)
            if (i != axis && MathF.Abs(parts[i]) > AngularLockAxisBound)
                throw new InvalidOperationException(snap.Name + " turned off its impulse axis at beat " + snap.Beat.ToString(CultureInfo.InvariantCulture) + ": " + parts[i].ToString("R", CultureInfo.InvariantCulture));
    }

    /// A box turning at the impulse's spin about `axis`, with the room angular
    /// damping may take over the later beats.
    static void RequireAngularLockLateSpin(AngularLockSnap snap, int axis)
    {
        float[] parts = { snap.Avel.X, snap.Avel.Y, snap.Avel.Z };
        if (MathF.Abs(parts[axis]) < AngularLockSpinLateLo || MathF.Abs(parts[axis]) > AngularLockSpinLateHi)
            throw new InvalidOperationException(snap.Name + " late turn at beat " + snap.Beat.ToString(CultureInfo.InvariantCulture) + " was " + parts[axis].ToString("R", CultureInfo.InvariantCulture) + " rad/s");
        for (int i = 0; i < 3; i++)
            if (i != axis && MathF.Abs(parts[i]) > AngularLockAxisBound)
                throw new InvalidOperationException(snap.Name + " turned off its impulse axis late at beat " + snap.Beat.ToString(CultureInfo.InvariantCulture));
    }

    /// A box that does not turn at all.
    static void RequireAngularLockStill(AngularLockSnap snap, string name)
    {
        float spin = Length(snap.Avel);
        if (spin > AngularLockStillBound)
            throw new InvalidOperationException(name + " turned " + spin.ToString("R", CultureInfo.InvariantCulture) + " rad/s at beat " + snap.Beat.ToString(CultureInfo.InvariantCulture) + " while locked");
    }

    sealed class AngularLockRun
    {
        internal int PhysicsRateHz;
        internal int Frames;
        internal int ActionCount;
        internal bool Cylinders;
        internal readonly Dictionary<int, int> ActionBeats = new();
        internal readonly Dictionary<string, byte> SetupLocks = new();
        internal List<AngularLockAction> Actions = new();
        internal readonly List<AngularLockBox> Boxes = new();
        internal readonly List<AngularLockSnap> Snaps = new();
        internal float Heartbeat = float.NaN;
        internal float LastTimeStep = float.NaN;
        internal float PushForceScale = float.NaN;
        internal float Mass = float.NaN;
        internal float MaxAngularSpeed = float.NaN;
        internal float GravityX = float.NaN, GravityY = float.NaN, GravityZ = float.NaN;
        internal float LinearDamping = float.NaN;
        internal float AngularDamping = float.NaN;
        internal int CollisionSteps = -1;
        internal float[] Correction = Array.Empty<float>();

        internal AngularLockSnap Snap(string name, int beat)
        {
            foreach (AngularLockSnap snap in Snaps)
                if (snap.Beat == beat && snap.Name == name)
                    return snap;
            throw new InvalidOperationException("no " + name + " snapshot at beat " + beat.ToString(CultureInfo.InvariantCulture));
        }
    }

    sealed class AngularLockBox
    {
        internal string Name = "";
        internal uint Local;
        internal Vector3 Pos;
        internal byte SetupLock;
    }

    sealed class AngularLockAction
    {
        internal string Name = "";
        internal int Beat;
        internal bool IsLock;
        internal byte Axes;
        internal Vector3 Vec;
    }

    sealed class AngularLockSnap
    {
        internal string Name = "";
        internal int Beat = -1;
        internal uint Local;
        internal float Mass = float.NaN;
        internal Vector3 Pos;
        internal Vector3 Vel;
        internal Vector3 Avel;
        internal Quaternion Quat;
        internal bool Awake;
    }
}