// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// P3.48 (Q129): the rotation look-at (llRotLookAt, llLookAt) on one physical box.
//
// One air box (buoyancy 1, so its weight is cancelled and it never touches the
// ground) under the Second Life spring first and the InWorldz Halcyon law second,
// read once per heartbeat at [Jolt] PhysicsStepRate 0 with the scene's six
// collision steps, as targets.txt reads the move and the hover. The phases are:
// the mode set to Second Life; one quiet beat; a 90 degree look-at at strength
// and damping 0.2, which AngularTargetTests.cs 130-142 judges by the critically
// damped rule (final error under 2 degrees, intermediate error at most 3);
// APIDActive false mid-settle, which zeroes the spin before the next step
// (JoltPrim.AngularTarget.cs 233-248) and leaves the rotation reached; a target
// at strength 0.04, under the 0.0445 minimum, which acts nothing and keeps the
// request (JoltPrim.AngularTarget.cs 186-193); the strength raised to 0.2, which
// starts the kept request; the mode back to InWorldz, where the same request
// acts at once (HalcyonBasicForces.RotLook); a fresh 90 degree look-at there;
// the same law under a strength of 2.0 and a damping of 0.01, both outside
// ClampRotLookAt's 0.1..1 and 0.1..100 (HalcyonBasicForces.cs 262-266), so the
// law runs at the clamped 1.0 and 0.1 and closes a 4 degree turn-back inside its
// tolerance; the mode back to Second Life for the spring's own timescale
// max(strength, clamp(damping, 0, 1)) (BasicForcesStepProvider.cs 448): a
// damping of 5.0, whose clamped 1.0 is above the 0.2 strength, so the clamped
// damping is the timescale and the spring runs five times slower than the 0.2
// one above, and the same damping under a strength of 2.0, which the timescale
// takes unclamped, the spring's strength not being held to the Halcyon bounds;
// and a script spin switched off in the same boundary, which keeps the spin the
// script wrote instead of zeroing it (JoltPrim.AngularTarget.cs 231-246, the
// core llTargetOmega give-back).
//
// Every sample carries the pose, both velocities, the body's gravity factor, the
// addressed body's own awake state and the plan flags, the orientation included
// so a port that turns the other way round or drops the short-way sign cannot
// produce it. The run is read twice and the two reads must be equal.
//
// The sources are the rotation target's own: JoltPrim.AngularTarget.cs (the
// setters, PrepareAngularTarget, AngularLetGo, AngleBetween and the constants),
// BasicForcesStepProvider.cs (StepAngularSpring, StepRotLookHalcyon, the Free
// and DampingFor helpers, RotationVector and FromRotationVector),
// HalcyonBasicForces.cs (ClampRotLookAt, SecondOrder, RotLook and its
// constants), VehicleSpring.cs (MoveOver) and JoltPrim.cs (BodyOrientationOf,
// the RotationalVelocity setter that marks the spin, ScriptGravityFactor).
// Axis locks are not exercised: STATUS_ROTATE_* is P3.44 (Q125), and a box has
// no axis correction, so BodyOrientationOf is the identity here.

using System.Globalization;
using System.Reflection;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.SharedBase;
// The pin's own names for the numbers its laws use (JoltPrim.AngularTarget.cs
// 64-65): the request a script hands over is an OpenMetaverse quaternion, and
// the setter converts and normalises it into these.
using SQuaternion = System.Numerics.Quaternion;
using SVector3 = System.Numerics.Vector3;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    static string AngularTargetText()
    {
        string first = CaptureAngularTarget();
        string second = CaptureAngularTarget();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("angular target trajectory differed between two reads");
        return first;
    }

    // As the physics engine is handed a look-at (AngularTargetTests.cs 73-79):
    // the target, then strength and damping, then on.
    static void LookAt(PhysicsActor actor, Quaternion target, float strength, float damping)
    {
        actor.APIDTarget = target;
        actor.APIDStrength = strength;
        actor.APIDDamping = damping;
        actor.APIDActive = true;
    }

    // AngularTargetTests.cs 41-42: a turn about Z in degrees, in the pin's own
    // numeric type. The setter stores `SQuaternion.Normalize(ToS(value))`
    // (JoltPrim.AngularTarget.cs 109), and that normalisation moves the last bit
    // of a quarter turn: the request is 3F3504F3 3F3504F3 and what the laws act
    // on is 3F3504F4 3F3504F4, because CreateFromAxisAngle leaves the length
    // squared at 3F7FFFFF. The phase therefore records the stored orientation,
    // which is the one a port has to reproduce.
    static SQuaternion TurnS(float degrees) =>
        SQuaternion.CreateFromAxisAngle(SVector3.UnitZ, degrees * MathF.PI / 180f);

    static Quaternion AsPrim(SQuaternion value) =>
        new Quaternion(value.X, value.Y, value.Z, value.W);

    static string Goal(float degrees) => Quat(SQuaternion.Normalize(TurnS(degrees)));

    static string CaptureAngularTarget()
    {
        var phases = new (string Name, int Count, Action<PhysicsActor, PhysicsScene> Apply, string Detail)[]
        {
            ("mode", 1, (_, scene) => SetBasicForces(scene, "SecondLife"), "SecondLife"),
            ("wake", 1, (_, _) => { }, ""),
            ("look", 72, (actor, _) => LookAt(actor, AsPrim(TurnS(90f)), 0.2f, 0.2f),
                Goal(90f) + " strength " + F(0.2f) + " damping " + F(0.2f)),
            ("cancel", 4, (actor, _) => actor.APIDActive = false, ""),
            // 0.04 is under the 0.0445 minimum: the request is kept, nothing acts.
            ("weak", 6, (actor, _) => LookAt(actor, AsPrim(TurnS(0f)), 0.04f, 0.5f),
                Goal(0f) + " strength " + F(0.04f) + " damping " + F(0.5f)),
            // The strength the kept request acts at.
            ("strong", 16, (actor, _) => actor.APIDStrength = 0.2f, F(0.2f)),
            ("mode", 1, (_, scene) => SetBasicForces(scene, "InWorldz"), "InWorldz"),
            // Halcyon holds the strength to 0.1..1 and the damping to 0.1..100;
            // 0.3 and 0.3 are inside both, and AtRotTolerance stops the turn.
            ("halcyon", 12, (actor, _) => LookAt(actor, AsPrim(TurnS(90f)), 0.3f, 0.3f),
                Goal(90f) + " strength " + F(0.3f) + " damping " + F(0.3f)),
            // The clamp's own case: 2.0 and 0.01 are outside ClampRotLookAt's
            // 0.1..1 and 0.1..100, so the law runs at the clamped 1.0 and 0.1.
            // A 4 degree turn-back from where the law above settled (89.1 down
            // to the 85 degree goal), stiff enough to close it inside
            // AtRotTolerance within the phase, the tail showing the stop.
            ("halcyon-clamp", 12, (actor, _) => LookAt(actor, AsPrim(TurnS(85f)), 2.0f, 0.01f),
                Goal(85f) + " strength " + F(2.0f) + " damping " + F(0.01f)),
            ("mode", 1, (_, scene) => SetBasicForces(scene, "SecondLife"), "SecondLife"),
            // The spring's timescale is max(strength, clamp(damping, 0, 1))
            // (BasicForcesStepProvider.cs 448). The 5.0 damping clamps to 1.0,
            // above the 0.2 strength, so the clamped damping is the timescale:
            // the spring runs five times slower than the 0.2 one above. The
            // switch back to Second Life resumes the spring from the virtual
            // state the strong phase left, ten degrees behind the body and
            // inside ResyncAngle, so the mode sample carries the capped-spin
            // transient the pin produces and this phase starts in that spin
            // and bleeds it at the clamped rate.
            ("spring-clamp", 12, (actor, _) => LookAt(actor, AsPrim(TurnS(0f)), 0.2f, 5.0f),
                Goal(0f) + " strength " + F(0.2f) + " damping " + F(5.0f)),
            // The same damping under a strength of 2.0: the clamped 1.0 is below
            // the strength, and the timescale takes the strength unclamped, the
            // spring's half of the request not being held to MaxLookAtDamping
            // nor to the Halcyon bounds. The timescale is twice the phase above's
            // and the spin bleeds off about three times slower.
            ("spring-uncapped", 12, (actor, _) => LookAt(actor, AsPrim(TurnS(0f)), 2.0f, 5.0f),
                Goal(0f) + " strength " + F(2.0f) + " damping " + F(5.0f)),
            ("mode", 1, (_, scene) => SetBasicForces(scene, "InWorldz"), "InWorldz"),
            // A spin written and the target switched off in the same boundary:
            // core gives llTargetOmega's speed back (JoltPrim.AngularTarget.cs 45-48).
            ("spin-off", 6, (actor, _) =>
            {
                actor.RotationalVelocity = new Vector3(0f, 0f, 2f);
                actor.APIDActive = false;
            }, F(0f) + " " + F(0f) + " " + F(2f)),
        };
        int counted = 0;
        foreach (var phase in phases)
            counted += phase.Count;
        // The sanity bound on the whole run: 256 steps is about 5.7 s of
        // harness at 45 Hz. The clamp phases took it from 128 to 157.
        if (counted < 1 || counted > 256)
            throw new InvalidOperationException("angular phases were " + counted.ToString(CultureInfo.InvariantCulture));

        PhysicsActor actor = null;
        float heartbeat = 0f, linearDamping = 0f, angularDamping = 0f, maxSpeed = 0f, maxAngular = 0f, scriptGravity = 0f;
        float gravityX = 0f, gravityY = 0f, gravityZ = 0f;
        float ground = 0f, water = 0f;
        float startX = 0f, startY = 0f, startZ = 0f;
        float halfX = 0f, halfY = 0f, halfZ = 0f;
        int collisionSteps = 0;
        var shots = new List<string>();
        var scenario = new Scenario
        {
            Name = "angular-target",
            Description = "One air box under the Second Life rotation spring and the InWorldz rotation look-at.",
            DefaultDuration = _ => (counted + 1) / 45f,
            Setup = run =>
            {
                object scene = run.PhysicsScene;
                object gravity = Member(scene, "DefaultGravity");
                gravityX = Component(gravity, "X");
                gravityY = Component(gravity, "Y");
                gravityZ = Component(gravity, "Z");
                linearDamping = (float)Member(scene, "PrimLinearDamping");
                angularDamping = (float)Member(scene, "PrimAngularDamping");
                maxSpeed = (float)Member(scene, "BodyMaxLinearSpeed");
                maxAngular = (float)Member(scene, "BodyMaxAngularSpeed");
                collisionSteps = (int)Member(scene, "CollisionSteps");
                water = (float)Member(scene, "WaterLevel");
                heartbeat = (float)run.Dt;
                float here = TerrainAt(scene, 128f, 128f);
                float east = TerrainAt(scene, 132f, 128f);
                float north = TerrainAt(scene, 128f, 132f);
                if (here != east || here != north)
                    throw new InvalidOperationException("angular target ground is not flat");
                ground = here;
                PrimitiveBaseShape box = PrimitiveBaseShape.CreateBox();
                actor = run.AddPart(box, new Vector3(1f, 1f, 1f), new Vector3(128f, 128f, 150f), Quaternion.Identity, true, 7102);
                if (actor == null)
                    throw new InvalidOperationException("angular target prim was not created");
                // The cube standing clear of the ground, its weight cancelled, as
                // AngularTargetTests.cs 82-90 builds it. One kilogram.
                actor.Buoyancy = 1f;
                actor.Density = 100f;
                run.Actor = actor;
                startX = actor.Position.X;
                startY = actor.Position.Y;
                startZ = actor.Position.Z;
                halfX = actor.Size.X * 0.5f;
                halfY = actor.Size.Y * 0.5f;
                halfZ = actor.Size.Z * 0.5f;
                scriptGravity = (float)Member(actor, "ScriptGravityFactor");
            },
            Input = run =>
            {
                if (actor == null)
                    throw new InvalidOperationException("angular target prim was not created");
                int done = run.Heartbeats;
                if (done > 0 && done <= counted)
                    shots.Add(FormatAngularShot(actor, run, done - 1, PhaseName(phases, done - 1)));
                if (done < counted)
                    ApplyPhase(phases, actor, run.PhysicsScene, done);
            },
        };
        var options = new HarnessOptions
        {
            RateHz = 45,
            PhysicsRateHz = 0,
            Duration = (counted + 1) / 45f,
            WarmUpStep = false,
            Jolt = { ["PrimLinearDamping"] = "0.05", ["PrimAngularDamping"] = "0.05" },
        };
        RunResult result = Harness.Run(scenario, options);
        if (result.PhysicsRateHz != 0)
            throw new InvalidOperationException("angular physics rate was " + result.PhysicsRateHz.ToString("R", CultureInfo.InvariantCulture));
        if (shots.Count != counted)
            throw new InvalidOperationException("angular samples were " + shots.Count.ToString(CultureInfo.InvariantCulture));
        if (collisionSteps < 1 || collisionSteps > 16)
            throw new InvalidOperationException("angular collision steps were " + collisionSteps.ToString(CultureInfo.InvariantCulture));

        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("channel harness\n");
        text.Append("scenario angular-target\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source JoltPrim.AngularTarget.cs 102-141\n");
        text.Append("source JoltPrim.AngularTarget.cs 148-226\n");
        text.Append("source JoltPrim.AngularTarget.cs 233-248\n");
        text.Append("source JoltPrim.AngularTarget.cs 250-255\n");
        text.Append("source BasicForcesStepProvider.cs 315-380\n");
        text.Append("source BasicForcesStepProvider.cs 444-505\n");
        text.Append("source BasicForcesStepProvider.cs 507-556\n");
        text.Append("source HalcyonBasicForces.cs 89-95\n");
        text.Append("source HalcyonBasicForces.cs 135-171\n");
        text.Append("source HalcyonBasicForces.cs 261-284\n");
        text.Append("source VehicleSpring.cs 69-81\n");
        text.Append("source JoltPrim.cs 236-237\n");
        text.Append("source JoltPrim.cs 1594-1604\n");
        text.Append("source JoltPrim.cs 1813-1819\n");
        text.Append("heartbeat ").Append(F(heartbeat)).Append('\n');
        text.Append("collision_steps ").Append(collisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("gravity ").Append(F(gravityX)).Append(' ').Append(F(gravityY)).Append(' ').Append(F(gravityZ)).Append('\n');
        text.Append("linear_damping ").Append(F(linearDamping)).Append('\n');
        text.Append("angular_damping ").Append(F(angularDamping)).Append('\n');
        text.Append("max_linear_speed ").Append(F(maxSpeed)).Append('\n');
        text.Append("max_angular_speed ").Append(F(maxAngular)).Append('\n');
        text.Append("script_gravity ").Append(F(scriptGravity)).Append('\n');
        text.Append("ground ").Append(F(ground)).Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("start ").Append(F(startX)).Append(' ').Append(F(startY)).Append(' ').Append(F(startZ)).Append('\n');
        text.Append("half ").Append(F(halfX)).Append(' ').Append(F(halfY)).Append(' ').Append(F(halfZ)).Append('\n');
        text.Append("terrain not_off_grid\n");
        text.Append("vehicle not_used\n");
        text.Append("native stepped\n");
        text.Append("phases ").Append(phases.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        foreach (var phase in phases)
        {
            text.Append("phase ").Append(phase.Name);
            if (phase.Detail.Length > 0)
                text.Append(' ').Append(phase.Detail);
            text.Append(" steps ").Append(phase.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        }
        text.Append("samples ").Append(shots.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        foreach (string shot in shots)
            text.Append(shot);
        return text.ToString();
    }

    static string FormatAngularShot(PhysicsActor actor, Run run, int index, string phase)
    {
        var text = new StringBuilder();
        text.Append("sample ").Append(index.ToString(CultureInfo.InvariantCulture)).Append(" phase ").Append(phase).Append('\n');
        text.Append("position ").Append(F(actor.Position.X)).Append(' ').Append(F(actor.Position.Y)).Append(' ').Append(F(actor.Position.Z)).Append('\n');
        text.Append("velocity ").Append(F(actor.Velocity.X)).Append(' ').Append(F(actor.Velocity.Y)).Append(' ').Append(F(actor.Velocity.Z)).Append('\n');
        text.Append("angular ").Append(F(actor.RotationalVelocity.X)).Append(' ').Append(F(actor.RotationalVelocity.Y)).Append(' ').Append(F(actor.RotationalVelocity.Z)).Append('\n');
        Quaternion orientation = actor.Orientation;
        text.Append("rotation ").Append(F(orientation.X)).Append(' ').Append(F(orientation.Y)).Append(' ').Append(F(orientation.Z)).Append(' ').Append(F(orientation.W)).Append('\n');
        text.Append("gravity ").Append(F(GravityFactorOf(actor))).Append('\n');
        text.Append("awake ").Append(BodyAwake(actor)).Append('\n');
        AppendAngularPlan(text, actor);
        return text.ToString();
    }

    // The addressed body's own sleep state, read the way KeyframedOracle 285-286
    // and MaterialsOracle 471-472 read it: the backend's IsBodyAwake over the
    // actor's own body. `Run.AwakeBodies` (Harness.cs 506, `ActiveBodies(Scene)`)
    // is the scene's count of active bodies, which is this body's state only for
    // as long as the scene holds the one body this recording makes; the replay
    // compares the field against the placed body's own awake flag, so writing the
    // count there would pin that state only by the coincidence of the scene size.
    static string BodyAwake(PhysicsActor actor)
    {
        object backend = Member(actor, "_backend");
        object body = Member(actor, "_body");
        MethodInfo awake = backend.GetType().GetMethod("IsBodyAwake")
            ?? throw new InvalidOperationException("IsBodyAwake is missing");
        if (awake.Invoke(backend, new[] { body }) is not bool isAwake)
            throw new InvalidOperationException("IsBodyAwake did not return a bool");
        return isAwake ? "1" : "0";
    }

    // The plan flags as targets.txt reads them, plus the rotation target's own
    // `Angular` flag. That one is written `rot_acting` here: every sample already
    // carries an `angular` line of the body's angular velocity, and a reader or a
    // parser must not have to tell the two apart by their word count.
    static void AppendAngularPlan(StringBuilder text, PhysicsActor actor)
    {
        object plan = actor.GetType().GetField("_basicForces", Inst)?.GetValue(actor);
        if (plan == null)
        {
            text.Append("move 0\nhover 0\ngrab 0\nrot_acting 0\ninworldz 1\n");
            return;
        }
        text.Append("move ").Append(Flag(plan, "Move")).Append('\n');
        text.Append("hover ").Append(Flag(plan, "Hover")).Append('\n');
        text.Append("grab ").Append(Flag(plan, "Grab")).Append('\n');
        text.Append("rot_acting ").Append(Flag(plan, "Angular")).Append('\n');
        text.Append("inworldz ").Append(Flag(plan, "InWorldz")).Append('\n');
    }

    static string Quat(SQuaternion value) =>
        F(value.X) + " " + F(value.Y) + " " + F(value.Z) + " " + F(value.W);
}