// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q126 (P3.45): the prim-level force paths of `JoltPrim.AddForce` (2185-2197)
// and `JoltPrim.AddAngularForce` (2199-2208) and the two `JoltScene` fields
// their magnitudes come from - `LastTimeStep` (160, stored per heartbeat at
// 2818 on the single-step path and at 3115 on the substepping path) and
// `PushForceScale` (175-177, `timeStep / dt` at 3116, 1 when not
// substepping). The backend paths behind them are `ApplyTorque`
// (`JoltPhysicsBackend.cs` 2811-2820) and the live inertia diagonal read
// `LimitTorque` cuts against (`GetBodyInertiaDiagonal`, 2546-2571); the cut
// itself is `JoltPrim.LimitTorque` (1759-1775).
//
// The recording is the harness push-box scenario's shape - identical 1 m wood
// boxes (density 1000, mass 10) let fall 1 m onto the flat 25 m course and
// settled - with the actions the row closes on, at the heartbeat the module
// itself runs (45 Hz) and at the harness default (0):
//
//   rate 0 and rate 45 sections, four boxes each, all actions at beat 55
//   (t = 5 s, the harness push-box's release), each once:
//     push             AddForce(2*mass/heartbeat, true)  - the push form:
//                      the backend takes it times PushForceScale, so the
//                      impulse stays force x the heartbeat at any rate.
//     ordinary         AddForce(2*mass, false)           - the non-push form
//                      the harness push-box itself applies: the backend takes
//                      it divided by LastTimeStep, so its impulse is the
//                      vector given at any rate.
//     angular-push     AddAngularForce((0, 2.5, 0), true)  - the viewer's grab
//                      spin's form: the torque as it comes, no scale.
//     angular-ordinary AddAngularForce((0, 2.5*dt, 0), false) - the
//                      llApplyRotationalImpulse form: divided by
//                      LastTimeStep and cut by LimitTorque. The request is
//                      the push form's torque times this run's dt, so the two
//                      angular boxes deliver the same spin at the same dt.
//   The push and ordinary boxes ask for the same 2 m/s push in their own
//   forms (220 N push, 20 N s ordinary: u = v * timeStep), and at either rate
//   both leave beat 56 moving east at nearly the same speed - the push scale
//   is what makes the two agree when the step is shorter than the heartbeat.
//   The angular pair takes the same 2.5 N m at either rate, which is the
//   asymmetry the row names: the angular push has no scale, so what it
//   delivers per action is the step length, not the heartbeat.
//
//   cap 45 section: one box in free flight takes AddAngularForce((0, 500, 0),
//   false) at beat 1. Divided by dt that is 22500 N m, past LimitTorque's
//   cut of BodyMaxAngularSpeed * smallest inertia / dt, which cuts it back
//   to that maximum: this isotropic box then turns at the speed cap value
//   the cut aims for. Jolt 5.6 does not clamp angular velocity while
//   stepping (mMaxAngularVelocity guards only a debug assert and the body
//   stats), so an uncapped port would apply the full 22500 N m and record a
//   spin about six times larger and an orientation swept six times faster -
//   the cut is what tells it from its absence in the bits.
//
// Every state line carries the mass, position, both velocities, the
// orientation and the awake bit (`IsBodyAwake`, the FlagSnap pattern), so the
// wake the forces cause and the velocity change they deliver are recorded,
// not implied. The section keys `last_time_step` and `push_force_scale` are
// read from the live scene at the action beat - the values the computations
// used - and `max_angular_speed` from the scene's loaded config.
//
// The facts the row closes on are required before the bytes are written: the
// actions fired once at the recorded beats, the boxes asleep and at rest
// before the push, the scaled push and the ordinary force at the same east
// speed at both rates, the two angular forms at the same spin, the cut box
// at the spin the cut aims for. Two reads must match. It writes
// fixtures/jolt-record/push-scale.txt. The pinned checkout is not modified.

using System.Globalization;
using System.Reflection;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    // The push-box scenario's own numbers: the release at t = 5 s is beat 55
    // at the 1/11 heartbeat. 64.5f/11f is a hair over 64 heartbeats, so the
    // harness runs 65 frames and beat 64 is the last input, as the inertia
    // recording's 10f/11f runs 11.
    const float PushScaleReleaseAt = 5.0f;
    const float PushScaleDuration = 64.5f / 11f;
    const int PushScaleFrames = 65;
    const int PushScaleActionBeat = 55;
    const float PushScaleCapDuration = 10f / 11f;
    const int PushScaleCapFrames = 11;
    const int PushScaleCapActionBeat = 1;
    // The snapshots: the fall's first beats, the rest beat, the action beat
    // (read before the action) and the beats after it while the solver takes
    // the push apart.
    static readonly int[] PushScaleSnapshotBeats = { 0, 1, 2, 54, 55, 56, 57, 58, 60, 62, 64 };
    static readonly int[] PushScaleCapSnapshotBeats = { 0, 1, 2, 3, 5, 10 };
    // The four boxes and their locals, 20 m apart on y = 128 so none meets
    // another, each a metre above the 25 m course like the harness push-box.
    const uint PushScalePushLocal = 5201;
    const uint PushScaleOrdinaryLocal = 5202;
    const uint PushScaleAngularPushLocal = 5203;
    const uint PushScaleAngularOrdinaryLocal = 5204;
    const uint PushScaleCapLocal = 5211;
    static readonly string[] PushScaleNames = { "push", "ordinary", "angular-push", "angular-ordinary" };
    static readonly string[] PushScaleCapNames = { "cap" };
    static readonly float[] PushScaleBoxXs = { 108f, 128f, 148f, 168f };
    const float PushScaleBoxY = 128f;
    const float PushScaleBoxZ = Course.Ground + 1f + 0.5f;
    const float PushScaleCapZ = 30.5f;
    // The torque both angular boxes take, and the cap section's absurd
    // ordinary request: past the cut, so what it delivers is the spin the
    // cut aims for - the speed cap value for this isotropic box.
    static readonly Vector3 PushScaleTorque = new(0f, 2.5f, 0f);
    const float PushScaleCapTorque = 500f;
    // The fact bounds. Every one is wider than the measured difference it
    // guards and narrower than the wrong implementation it refuses: a push
    // scale of 1 or of dt/timeStep, a division the other way or by the
    // heartbeat instead of the step, a dropped action or a repeated one, and
    // a missing LimitTorque all move the numbers past these.
    const float PushScaleRestBound = 0.05f;
    const float PushScaleAngleRestBound = 0.05f;
    const float PushScaleVelEqBound = 0.02f;
    const float PushScaleAngEqBound = 0.002f;
    const float PushScaleRateEqBound = 0.05f;
    const float PushScaleEastLo = 0.8f;
    const float PushScaleEastHi = 2.05f;
    const float PushScaleCapBound = 1.0f;
    const float PushScaleCapSpinBound = 100f;
    const float PushScaleCapAxisBound = 0.01f;
    const float PushScaleFallBound = 0.5f;
    const float PushScaleTimingBound = 0.000001f;

    internal static string PushScaleText()
    {
        string first = CapturePushScale();
        string second = CapturePushScale();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("push scale differed between two reads");
        return first.Replace("\r\n", "\n");
    }

    static string CapturePushScale()
    {
        NativeIdentity native = RequireAnchor();
        PushRun zero = RunPushScale(0);
        PushRun sub = RunPushScale(45);
        PushRun cap = RunPushScaleCap(45);
        RequirePushScaleFacts(zero, sub, cap);

        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("channel harness\n");
        text.Append("scenario push-scale\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source_add_force JoltPrim.cs 2185-2197\n");
        text.Append("source_add_angular_force JoltPrim.cs 2199-2208\n");
        text.Append("source_limit_torque JoltPrim.cs 1759-1775\n");
        text.Append("source_last_time_step_field JoltScene.cs 155-160\n");
        text.Append("source_push_scale_field JoltScene.cs 175-177\n");
        text.Append("source_last_time_step_set JoltScene.cs 2818\n");
        text.Append("source_push_scale_set JoltScene.cs 3115-3116\n");
        text.Append("source_apply_torque JoltPhysicsBackend.cs 2811-2820\n");
        text.Append("source_inertia_diagonal JoltPhysicsBackend.cs 2546-2571\n");
        text.Append("source_speed_cap RegionServerDefaults.ini 1593\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');
        text.Append("rate_hz 11\n");
        text.Append("heartbeat ").Append(F(zero.Heartbeat)).Append('\n');
        text.Append("gravity ").Append(F(zero.GravityX)).Append(' ').Append(F(zero.GravityY)).Append(' ').Append(F(zero.GravityZ)).Append('\n');
        text.Append("linear_damping ").Append(F(zero.LinearDamping)).Append('\n');
        text.Append("angular_damping ").Append(F(zero.AngularDamping)).Append('\n');
        text.Append("terrain ").Append(F(Course.Ground)).Append('\n');
        text.Append("reads 2\n");
        text.Append('\n');
        AppendPushScaleRun(text, "rate 0", zero);
        AppendPushScaleRun(text, "rate 45", sub);
        AppendPushScaleRun(text, "cap 45", cap);
        ConfirmLoaded(native);
        return text.ToString();
    }

    /// One run's whole recording: the section marker, the inputs the actions
    /// were made with, and every snapshot in beat order.
    static void AppendPushScaleRun(StringBuilder text, string section, PushRun run)
    {
        text.Append("section ").Append(section).Append('\n');
        text.Append("physics_rate_hz ").Append(run.PhysicsRateHz.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(run.Frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(run.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("last_time_step ").Append(F(run.LastTimeStep)).Append('\n');
        text.Append("push_force_scale ").Append(F(run.PushForceScale)).Append('\n');
        text.Append("max_angular_speed ").Append(F(run.MaxAngularSpeed)).Append('\n');
        text.Append("mass ").Append(F(run.Mass)).Append('\n');
        text.Append("box_half ").Append(F(0.5f)).Append(' ').Append(F(0.5f)).Append(' ').Append(F(0.5f)).Append('\n');
        foreach (PushSnap box in run.Boxes)
            AppendPushScaleBox(text, box);
        if (run.CapBox != null)
            AppendPushScaleBox(text, run.CapBox);
        text.Append("action_beat ").Append(run.ActionBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');
        if (run.CapBox == null)
        {
            AppendPushScaleVector(text, "push_vec", run.PushVec);
            AppendPushScaleVector(text, "ordinary_vec", run.OrdinaryVec);
            AppendPushScaleVector(text, "angular_vec", run.AngularVec);
            AppendPushScaleVector(text, "ordinary_angular_vec", run.OrdinaryAngularVec);
        }
        else
        {
            AppendPushScaleVector(text, "cap_vec", run.CapVec);
        }
        foreach (PushSnap snap in run.Snaps)
        {
            text.Append("state ").Append(snap.Name).Append(" beat ").Append(snap.Beat.ToString(CultureInfo.InvariantCulture))
                .Append(" local ").Append(snap.Local.ToString(CultureInfo.InvariantCulture))
                .Append(" mass ").Append(F(snap.Mass))
                .Append(" pos ");
            AppendPushScaleVectorWords(text, snap.Pos);
            text.Append(" vel ");
            AppendPushScaleVectorWords(text, snap.Vel);
            text.Append(" avel ");
            AppendPushScaleVectorWords(text, snap.Avel);
            text.Append(" quat ").Append(F(snap.Quat.X)).Append(' ').Append(F(snap.Quat.Y)).Append(' ').Append(F(snap.Quat.Z)).Append(' ').Append(F(snap.Quat.W))
                .Append(" awake ").Append(snap.Awake ? "1" : "0").Append('\n');
        }
        text.Append('\n');
    }

    static void AppendPushScaleBox(StringBuilder text, PushSnap box)
    {
        text.Append("box ").Append(box.Name).Append(' ')
            .Append(box.Local.ToString(CultureInfo.InvariantCulture)).Append(" pos ");
        AppendPushScaleVectorWords(text, box.Pos);
        text.Append('\n');
    }

    static void AppendPushScaleVector(StringBuilder text, string key, Vector3 v)
    {
        text.Append(key).Append(' ');
        AppendPushScaleVectorWords(text, v);
        text.Append('\n');
    }

    static void AppendPushScaleVectorWords(StringBuilder text, Vector3 v)
    {
        text.Append(F(v.X)).Append(' ').Append(F(v.Y)).Append(' ').Append(F(v.Z));
    }

    /// The four-box push-box scenario at one physics rate: the boxes fall,
    /// settle and sleep, and at t = 5 s each takes its own form of the same
    /// 2 m/s push - or, for the angular pair, of the same 2.5 N m spin at the
    /// run's own step length.
    static PushRun RunPushScale(int physicsRateHz)
    {
        var run = new PushRun { PhysicsRateHz = physicsRateHz };
        var actors = new Dictionary<string, PhysicsActor>();
        bool released = false;
        int actionCount = 0;

        var scenario = new Scenario
        {
            Name = "push-scale",
            Description = "Four settled wood boxes take one push each at t = 5 s: a scaled linear push, an ordinary linear force, an angular push and an ordinary angular impulse.",
            DefaultDuration = _ => PushScaleDuration,
            Setup = r =>
            {
                ReadSceneConfig(run, r);
                PrimitiveBaseShape box = PrimitiveBaseShape.CreateBox();
                uint[] locals = { PushScalePushLocal, PushScaleOrdinaryLocal, PushScaleAngularPushLocal, PushScaleAngularOrdinaryLocal };
                for (int i = 0; i < PushScaleNames.Length; i++)
                {
                    PhysicsActor actor = r.AddPart(box, new Vector3(1f, 1f, 1f), new Vector3(PushScaleBoxXs[i], PushScaleBoxY, PushScaleBoxZ), Quaternion.Identity, true, locals[i]);
                    actors[PushScaleNames[i]] = actor;
                    run.Boxes.Add(new PushSnap { Name = PushScaleNames[i], Local = locals[i], Pos = actor.Position });
                }
                run.Mass = actors["push"].Mass;
                if (!float.IsFinite(run.Mass) || run.Mass <= 0f)
                    throw new InvalidOperationException("push scale box mass was " + run.Mass.ToString("R", CultureInfo.InvariantCulture));
                // The push form of the 2 m/s push and the ordinary form the
                // harness push-box itself applies (SceneObjectGroup.applyImpulse,
                // 3560-3576): u = v * timeStep, so both land the same impulse
                // over the push's step at any rate.
                run.PushVec = new Vector3(2f * run.Mass / run.Heartbeat, 0f, 0f);
                run.OrdinaryVec = new Vector3(2f * run.Mass, 0f, 0f);
                run.AngularVec = PushScaleTorque;
                r.Actor = actors["ordinary"];
                r.ActorSize = new Vector3(1f, 1f, 1f);
            },
            Input = r =>
            {
                int beat = r.Heartbeats;
                if (!released && r.Now >= PushScaleReleaseAt)
                {
                    released = true;
                    actionCount++;
                    run.ActionBeat = beat;
                    ReadStepTiming(run, r);
                    // The ordinary angular request: the push form's torque
                    // times this run's step, so the two angular boxes deliver
                    // the same spin at the same dt (U = T * LastTimeStep).
                    run.OrdinaryAngularVec = new Vector3(0f, PushScaleTorque.Y * run.LastTimeStep, 0f);
                    Snapshot(run, actors, PushScaleNames, beat);
                    actors["push"].AddForce(run.PushVec, true);
                    actors["ordinary"].AddForce(run.OrdinaryVec, false);
                    actors["angular-push"].AddAngularForce(run.AngularVec, true);
                    actors["angular-ordinary"].AddAngularForce(run.OrdinaryAngularVec, false);
                }
                else if (Array.IndexOf(PushScaleSnapshotBeats, beat) >= 0)
                    Snapshot(run, actors, PushScaleNames, beat);
            },
        };
        RunResult result = Harness.Run(scenario, new HarnessOptions
        {
            PhysicsRateHz = physicsRateHz,
            Duration = PushScaleDuration,
            WarmUpStep = false,
        });
        RequireRunShape(result, physicsRateHz, PushScaleFrames, "push scale");
        run.Frames = PushScaleFrames;
        run.ActionCount = actionCount;
        return run;
    }

    /// The cap section: one box in free flight takes an ordinary angular
    /// request past LimitTorque's cut, so the spin it delivers is the cut's
    /// aim - BodyMaxAngularSpeed * smallest inertia over the torque axis's
    /// inertia, the speed cap value for this isotropic box - and an uncapped
    /// port's six-times-larger spin and swept orientation are refused by the
    /// bits.
    static PushRun RunPushScaleCap(int physicsRateHz)
    {
        var run = new PushRun { PhysicsRateHz = physicsRateHz };
        var actors = new Dictionary<string, PhysicsActor>();
        int actionCount = 0;

        var scenario = new Scenario
        {
            Name = "push-scale-cap",
            Description = "A box in free flight takes an ordinary angular request past LimitTorque's cut and turns at the spin the cut aims for.",
            DefaultDuration = _ => PushScaleCapDuration,
            Setup = r =>
            {
                ReadSceneConfig(run, r);
                PrimitiveBaseShape box = PrimitiveBaseShape.CreateBox();
                PhysicsActor actor = r.AddPart(box, new Vector3(1f, 1f, 1f), new Vector3(88f, PushScaleBoxY, PushScaleCapZ), Quaternion.Identity, true, PushScaleCapLocal);
                actors["cap"] = actor;
                run.Mass = actor.Mass;
                run.CapVec = new Vector3(0f, PushScaleCapTorque, 0f);
                run.CapBox = new PushSnap { Name = "cap", Local = PushScaleCapLocal, Pos = actor.Position };
                r.Actor = actor;
                r.ActorSize = new Vector3(1f, 1f, 1f);
            },
            Input = r =>
            {
                int beat = r.Heartbeats;
                if (beat == PushScaleCapActionBeat)
                {
                    actionCount++;
                    run.ActionBeat = beat;
                    ReadStepTiming(run, r);
                    Snapshot(run, actors, PushScaleCapNames, beat);
                    actors["cap"].AddAngularForce(run.CapVec, false);
                }
                else if (Array.IndexOf(PushScaleCapSnapshotBeats, beat) >= 0)
                    Snapshot(run, actors, PushScaleCapNames, beat);
            },
        };
        RunResult result = Harness.Run(scenario, new HarnessOptions
        {
            PhysicsRateHz = physicsRateHz,
            Duration = PushScaleCapDuration,
            WarmUpStep = false,
        });
        RequireRunShape(result, physicsRateHz, PushScaleCapFrames, "push scale cap");
        run.Frames = PushScaleCapFrames;
        run.ActionCount = actionCount;
        return run;
    }

    /// The scene's own configuration, read from the live scene: the solver
    /// facts every header line names and the cap the cut works to.
    static void ReadSceneConfig(PushRun run, Run r)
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
            throw new InvalidOperationException("push scale scene config was incomplete");
    }

    /// The two `JoltScene` timing fields at the moment the action is made:
    /// the values the prim-level computations read (2818 single-step,
    /// 3115-3116 substepping).
    static void ReadStepTiming(PushRun run, Run r)
    {
        object scene = r.PhysicsScene;
        run.LastTimeStep = (float)Member(scene, "LastTimeStep");
        run.PushForceScale = (float)Member(scene, "PushForceScale");
        if (!float.IsFinite(run.LastTimeStep) || run.LastTimeStep <= 0f
            || !float.IsFinite(run.PushForceScale) || run.PushForceScale <= 0f)
            throw new InvalidOperationException("push scale scene timing was " + run.LastTimeStep.ToString("R", CultureInfo.InvariantCulture) + " / " + run.PushForceScale.ToString("R", CultureInfo.InvariantCulture));
    }

    static void RequireRunShape(RunResult result, int physicsRateHz, int frames, string what)
    {
        if (result.PhysicsRateHz != physicsRateHz)
            throw new InvalidOperationException(what + " physics rate was " + result.PhysicsRateHz.ToString(CultureInfo.InvariantCulture));
        if (result.Samples.Count != frames)
            throw new InvalidOperationException(what + " ran " + result.Samples.Count.ToString(CultureInfo.InvariantCulture) + " frames, expected " + frames.ToString(CultureInfo.InvariantCulture));
    }

    static void Snapshot(PushRun run, Dictionary<string, PhysicsActor> actors, string[] names, int beat)
    {
        foreach (string name in names)
        {
            PhysicsActor actor = actors[name];
            run.Snaps.Add(new PushSnap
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

    static bool IsAwake(PhysicsActor actor)
    {
        object backend = Member(actor, "_backend");
        object body = Member(actor, "_body");
        MethodInfo awake = backend.GetType().GetMethod("IsBodyAwake")
            ?? throw new InvalidOperationException("IsBodyAwake is missing");
        if (awake.Invoke(backend, new[] { body }) is not bool isAwake)
            throw new InvalidOperationException("IsBodyAwake did not return a bool");
        return isAwake;
    }

    /// The facts the row closes on, required before the bytes are recorded: a
    /// module that scaled the push by 1 or by dt/timeStep, divided by the
    /// heartbeat instead of the step, scaled the angular push, dropped
    /// LimitTorque, repeated or dropped an action, or left the boxes awake
    /// before the push, fails here instead of recording different bytes.
    static void RequirePushScaleFacts(PushRun zero, PushRun sub, PushRun cap)
    {
        // The scene config the runs share: one module, one region.
        foreach (PushRun run in new[] { zero, sub, cap })
        {
            if (run.GravityX != zero.GravityX || run.GravityY != zero.GravityY || run.GravityZ != zero.GravityZ
                || run.LinearDamping != zero.LinearDamping || run.AngularDamping != zero.AngularDamping
                || run.MaxAngularSpeed != zero.MaxAngularSpeed)
                throw new InvalidOperationException("the push scale runs did not share the scene config");
        }
        foreach (PushRun run in new[] { zero, sub })
        {
            if (run.ActionBeat != PushScaleActionBeat || run.ActionCount != 1)
                throw new InvalidOperationException("push scale actions: beat " + run.ActionBeat.ToString(CultureInfo.InvariantCulture) + " count " + run.ActionCount.ToString(CultureInfo.InvariantCulture));
            foreach (string name in PushScaleNames)
            {
                PushSnap rest = run.Snap(name, PushScaleActionBeat - 1);
                if (rest.Awake)
                    throw new InvalidOperationException(name + " was awake before the push");
                float speed = Length(rest.Vel);
                float spin = Length(rest.Avel);
                if (speed > PushScaleRestBound || spin > PushScaleAngleRestBound)
                    throw new InvalidOperationException(name + " was not at rest before the push: " + speed.ToString("R", CultureInfo.InvariantCulture) + " / " + spin.ToString("R", CultureInfo.InvariantCulture));
            }
            // The scaled push and the ordinary force: the same east speed at
            // the same mass and the same dt, one action each.
            PushSnap pushAfter = run.Snap("push", PushScaleActionBeat + 1);
            PushSnap ordinaryAfter = run.Snap("ordinary", PushScaleActionBeat + 1);
            float gap = MathF.Abs(pushAfter.Vel.X - ordinaryAfter.Vel.X);
            if (gap > PushScaleVelEqBound)
                throw new InvalidOperationException("the scaled push and the ordinary force differed by " + gap.ToString("R", CultureInfo.InvariantCulture) + " m/s");
            if (!pushAfter.Awake || !ordinaryAfter.Awake)
                throw new InvalidOperationException("the linear push did not wake its box");
            foreach (PushSnap after in new[] { pushAfter, ordinaryAfter })
            {
                if (after.Vel.X < PushScaleEastLo || after.Vel.X > PushScaleEastHi)
                    throw new InvalidOperationException("the push did not land near 2 m/s east: " + after.Vel.X.ToString("R", CultureInfo.InvariantCulture));
            }
            // The angular pair: the same spin at the same dt.
            PushSnap angPush = run.Snap("angular-push", PushScaleActionBeat + 1);
            PushSnap angOrdinary = run.Snap("angular-ordinary", PushScaleActionBeat + 1);
            float angGap = MathF.Abs(angPush.Avel.Y - angOrdinary.Avel.Y);
            if (angGap > PushScaleAngEqBound)
                throw new InvalidOperationException("the angular push and the ordinary impulse differed by " + angGap.ToString("R", CultureInfo.InvariantCulture) + " rad/s");
            if (!angPush.Awake || !angOrdinary.Awake)
                throw new InvalidOperationException("the angular push did not wake its box");
        }
        // Heartbeat length over step length, in the scene's own fields: at
        // rate 0 the stored step is the heartbeat and the scale is 1; at
        // rate 45 the stored step is the solver's and the scale is the
        // heartbeat over it.
        if (MathF.Abs(zero.LastTimeStep - zero.Heartbeat) > PushScaleTimingBound
            || MathF.Abs(zero.PushForceScale - 1f) > PushScaleTimingBound)
            throw new InvalidOperationException("rate 0 timing was " + zero.LastTimeStep.ToString("R", CultureInfo.InvariantCulture) + " / " + zero.PushForceScale.ToString("R", CultureInfo.InvariantCulture));
        if (MathF.Abs(sub.PushForceScale - sub.Heartbeat / sub.LastTimeStep) > PushScaleTimingBound)
            throw new InvalidOperationException("rate 45 push scale was " + sub.PushForceScale.ToString("R", CultureInfo.InvariantCulture) + " against " + (sub.Heartbeat / sub.LastTimeStep).ToString("R", CultureInfo.InvariantCulture));
        // The scaled push lands the same speed at either rate, which is what
        // PushForceScale is for. The angular pair does not: its push has no
        // scale, so what one action delivers is the step length - the
        // asymmetry the row names, recorded and not fact-checked across.
        PushSnap zeroPush = zero.Snap("push", PushScaleActionBeat + 1);
        PushSnap subPush = sub.Snap("push", PushScaleActionBeat + 1);
        PushSnap zeroOrdinary = zero.Snap("ordinary", PushScaleActionBeat + 1);
        PushSnap subOrdinary = sub.Snap("ordinary", PushScaleActionBeat + 1);
        float rateGap = MathF.Abs(zeroPush.Vel.X - subPush.Vel.X);
        float rateGapOrdinary = MathF.Abs(zeroOrdinary.Vel.X - subOrdinary.Vel.X);
        if (rateGap > PushScaleRateEqBound || rateGapOrdinary > PushScaleRateEqBound)
            throw new InvalidOperationException("the push's east speed moved between the rates by " + rateGap.ToString("R", CultureInfo.InvariantCulture) + " / " + rateGapOrdinary.ToString("R", CultureInfo.InvariantCulture) + " m/s");
        // The cut: the capped box turns at the speed cap value the cut aims
        // for (smallest inertia over the torque axis's inertia - equal for
        // this isotropic box), falls while it spins, and only about Y.
        // Without the cut the full request reaches the backend and Jolt 5.6
        // does not clamp while stepping, so every spin and orientation word
        // would read about six times larger: the state lines tell the two
        // apart.
        if (cap.ActionBeat != PushScaleCapActionBeat || cap.ActionCount != 1)
            throw new InvalidOperationException("the cap action: beat " + cap.ActionBeat.ToString(CultureInfo.InvariantCulture) + " count " + cap.ActionCount.ToString(CultureInfo.InvariantCulture));
        PushSnap capStart = cap.Snap("cap", 0);
        PushSnap capSpin = cap.Snap("cap", PushScaleCapActionBeat + 1);
        float capGap = MathF.Abs(MathF.Abs(capSpin.Avel.Y) - cap.MaxAngularSpeed);
        if (capGap > PushScaleCapBound)
            throw new InvalidOperationException("the capped spin was " + capSpin.Avel.Y.ToString("R", CultureInfo.InvariantCulture) + " against the cap " + cap.MaxAngularSpeed.ToString("R", CultureInfo.InvariantCulture));
        if (MathF.Abs(capSpin.Avel.Y) > PushScaleCapSpinBound)
            throw new InvalidOperationException("the capped spin grew past any sane bound: " + capSpin.Avel.Y.ToString("R", CultureInfo.InvariantCulture));
        if (MathF.Abs(capSpin.Avel.X) > PushScaleCapAxisBound || MathF.Abs(capSpin.Avel.Z) > PushScaleCapAxisBound)
            throw new InvalidOperationException("the capped box turned off its torque axis");
        PushSnap capLate = cap.Snap("cap", 5);
        if (capLate.Pos.Z > capStart.Pos.Z - PushScaleFallBound)
            throw new InvalidOperationException("the capped box did not fall while it spun");
    }

    static float Length(Vector3 v) => MathF.Sqrt(v.X * v.X + v.Y * v.Y + v.Z * v.Z);

    sealed class PushRun
    {
        internal int PhysicsRateHz;
        internal int Frames;
        internal int ActionBeat = -1;
        internal int ActionCount;
        internal float Heartbeat = float.NaN;
        internal float LastTimeStep = float.NaN;
        internal float PushForceScale = float.NaN;
        internal float MaxAngularSpeed = float.NaN;
        internal float Mass = float.NaN;
        internal float GravityX = float.NaN, GravityY = float.NaN, GravityZ = float.NaN;
        internal float LinearDamping = float.NaN;
        internal float AngularDamping = float.NaN;
        internal int CollisionSteps = -1;
        internal Vector3 PushVec;
        internal Vector3 OrdinaryVec;
        internal Vector3 AngularVec;
        internal Vector3 OrdinaryAngularVec;
        internal Vector3 CapVec;
        internal readonly List<PushSnap> Boxes = new();
        internal readonly List<PushSnap> Snaps = new();
        internal PushSnap CapBox;

        internal PushSnap Snap(string name, int beat)
        {
            foreach (PushSnap snap in Snaps)
                if (snap.Beat == beat && snap.Name == name)
                    return snap;
            throw new InvalidOperationException("no " + name + " snapshot at beat " + beat.ToString(CultureInfo.InvariantCulture));
        }
    }

    sealed class PushSnap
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