// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q127 (P3.46): constant force and torque — the pin's script-force path, recorded
// through the real compiled JoltScene and its own ScriptForceStepProvider.
//
// The path under recording, as the pin runs it:
//   PhysicsActor.SetScriptForce / SetScriptTorque (PhysicsActor.cs 581-588, the
//   JoltPrim overrides at JoltPrim.cs 1640-1674) store the region-axes vector,
//   turn a local one into the prim's own axes (force * Quaternion.Inverse(
//   Orientation), OpenMetaverse arithmetic), register the prim in the scene's
//   _scriptForced set (JoltScene.cs 2574-2583) and detach the provider when both
//   vectors are zero.
//   JoltScene.Simulate calls its StepScriptForces(timeStep) once per heartbeat,
//   after LastTimeStep is set and before StepOnce (JoltScene.cs 2820). For every
//   registered prim, JoltPrim.StepScriptForces (1698-1745) then:
//     - disarms and returns while the prim is not physical, its body is gone, it
//       is selected, or a vehicle is active;
//     - applies a region-axes vector as an engine force or torque, cut by
//       LimitForce / LimitTorque (1752-1775) to the impulse that brings the body
//       from rest to the engine's speed cap in one step;
//     - hands a prim-axes vector to the body's ScriptForceStepProvider
//       (ScriptForceStepProvider.cs 51-149): Arm with the caps BodyMaxLinearSpeed
//       * mass and BodyMaxAngularSpeed * the smallest positive inertia diagonal,
//       then, in every collision slice of the Update while armed, the provider
//       turns the vector by the body's mid-step rotation and adds the impulse,
//       each cut by Capped, and disarms after the last slice.
//   A backend that takes no providers falls back to the vector turned by the
//   body's rotation once per Update (1737-1744); the harness backend takes them.
//
// The recording runs six cases on one 0.5 m wood box (density 1000, mass 1.25 kg)
// in free flight from 45 m over the flat 25 m course ground, at the 11 Hz rate
// and physics rate 0 the other harness recordings use, with CollisionSteps 6 so
// every heartbeat steps six collision slices:
//   world      the region-axes force (25, 0, 0) N and torque (0, 0, 0.25) N m set
//              at beat 4: the engine path. No provider ever attaches, so the
//              callback count stays 0 while the motion ramps.
//   local      the same vectors with local = true at beat 4: the provider path.
//              From beat 4 one provider is attached and runs in all six slices
//              of every beat; the box also spins (0, 3, 0) rad/s from the start,
//              so a local vector that did not turn with the body would leave the
//              trace at once.
//   clear      local vectors set at beat 2 and both zeroed at beat 10: the
//              provider runs beats 2-9 and the detach takes it (and the step
//              listener with it) off from beat 10 — providers 1 -> 0, slices
//              6 -> 0, and the flight goes ballistic.
//   recreate   local vectors set at beat 2, physical off at beat 8 and on at
//              beat 10: the body is recreated twice (new handles), its providers
//              drop with the old body, and the prim's stored vectors re-arm the
//              provider on the new body from beat 10. The static beats do not
//              drain, so the recreation carries the last drained state.
//   cap-world  (0, 0, 1e6) N and (0, 0, 1e6) N m, region axes, set at beat 2 on
//              a box without spin: LimitForce and LimitTorque cut them to the
//              speed-cap impulses, and the engine ramps the box to its 500 m/s
//              climb and its 47.12 rad/s spin about the climb axis inside the
//              beat. The climb stays over the flat ground, inside the region's
//              X/Y, for every beat.
//   cap-local  the same absurd vectors, local: the provider's Capped cut (the
//              per-slice impulse caps) reaches the same caps one slice earlier
//              than the engine's ramp, so the two cap cases tell a
//              once-per-Update implementation and a capped one apart by bits.
//
// Every beat records the live backend state (TryGetBodyState — the actor's own
// getters are a cache the drain fills), the provider count (StepForceProvider-
// Count), the collision slices the step listener ran that beat (the delta of
// OnStepCallsForTest with TimeStepListenerForTest set — the listener fires once
// per slice while a provider is attached, and it exists only while one is), the
// provider's armed flag (-1 when the prim has no provider object at all), the
// body handle and the awake flag. A provider call that throws is counted and
// swallowed by the backend, so StepForceProviderFaults is asserted 0 everywhere.
//
// The recording is the whole text captured twice and compared bit for bit, as
// the other harness recordings are. It writes fixtures/jolt-record/script-force.txt.
// The pinned checkout is not modified. ScriptForceOracle.cs is new Ferroan code
// (MIT per D162) that drives the pin's compiled module as published — no C# is
// copied from it.

using System.Globalization;
using System.Reflection;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Backend;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>The beats every fixed case runs: the force lands at beat 2 or 4,
    /// the last command at beat 10, and four beats of flight follow it.</summary>
    const int ScriptForceBeats = 14;

    /// <summary>The cap cases' beats: the climb stays in the region's X/Y for
    /// all of them, so every cap case runs its full twelve.</summary>
    const int ScriptForceCapBeats = 12;

    const uint ScriptForceBoxLocal = 1100;

    static readonly Vector3 ScriptForceSpin = new(0f, 3f, 0f);
    static readonly Vector3 ScriptForceVec = new(25f, 0f, 0f);
    static readonly Vector3 ScriptForceTorqueVec = new(0f, 0f, 0.25f);

    /// <summary>The absurd pair the cap cases give: a force and a torque along
    /// the climb axis, both far past what LimitForce, LimitTorque and the
    /// provider's Capped cuts let through.</summary>
    static readonly Vector3 ScriptForceAbsurdUp = new(0f, 0f, 1000000f);

    /// <summary>The engine's speed caps the cuts aim at: 500 m/s linear, and
    /// 0.25 pi 60 rad/s angular. Asserted loosely; the header carries the bits
    /// the run actually used.</summary>
    const float ScriptForceCapLinearMin = 499.9f;
    const float ScriptForceCapLinearMax = 500.1f;
    const float ScriptForceCapAngularMin = 40f;
    const float ScriptForceCapAngularMax = 60f;

    /// <summary>The sampled speed and spin bounds of the cap cases: wide enough
    /// for the clamp ordering inside a slice, tight enough that an uncapped
    /// 1e6 N force (12121 m/s per slice) or torque (291000 rad/s per slice)
    /// cannot pass.</summary>
    const float ScriptForceCapSpeedBound = 600f;
    const float ScriptForceCapSpinBound = 1000f;
    const float ScriptForceCapReached = 400f;
    const float ScriptForceCapSpinReached = 40f;

    enum ScriptForceAction
    {
        Force,
        Torque,
        Clear,
        Physical,
    }

    /// <summary>One command the case gives the prim at one beat, applied in the
    /// Input phase before that beat's step.</summary>
    sealed class ScriptForcePlanStep
    {
        internal int Beat;
        internal ScriptForceAction Action;
        internal Vector3 Value;
        internal bool Local;
        internal bool On;

        internal string Line()
        {
            string beat = Beat.ToString(CultureInfo.InvariantCulture);
            switch (Action)
            {
                case ScriptForceAction.Force:
                    return "cmd " + beat + " force " + F(Value.X) + " " + F(Value.Y) + " " + F(Value.Z)
                        + " local " + (Local ? "1" : "0");
                case ScriptForceAction.Torque:
                    return "cmd " + beat + " torque " + F(Value.X) + " " + F(Value.Y) + " " + F(Value.Z)
                        + " local " + (Local ? "1" : "0");
                case ScriptForceAction.Clear:
                    return "cmd " + beat + " clear";
                default:
                    return "cmd " + beat + " physical " + (On ? "1" : "0");
            }
        }
    }

    /// <summary>One beat's recorded observation: the live backend state after
    /// the beat's step, and the provider facts read before the next beat's
    /// commands run.</summary>
    sealed class ScriptForceBeat
    {
        internal int Beat;
        internal float Px, Py, Pz;
        internal float Vx, Vy, Vz;
        internal float Wx, Wy, Wz;
        internal float Qx, Qy, Qz, Qw;
        internal int Awake;
        internal int Providers;
        internal long Slices;
        internal int Armed;
        internal uint Handle;
    }

    /// <summary>One case's whole capture: the run's result, the box facts, the
    /// per-beat lines and the counters the assertions read.</summary>
    sealed class ScriptForceCase
    {
        internal string Name = "";
        internal int MaxBeats;
        internal Vector3 Start;
        internal bool HasSpin;
        internal ScriptForcePlanStep[] Plan = System.Array.Empty<ScriptForcePlanStep>();
        internal RunResult Result;
        internal JoltScene Scene;
        internal JoltPhysicsBackend Backend;
        internal PhysicsActor Box;
        internal PropertyInfo OnStepCalls;
        internal FieldInfo ProviderField;
        internal float Heartbeat = float.NaN;
        internal float GravityZ = float.NaN;
        internal int CollisionSteps = -1;
        internal float LinearDamping = float.NaN;
        internal float AngularDamping = float.NaN;
        internal float Water = float.NaN;
        internal float Ground = float.NaN;
        internal float CapLinear = float.NaN;
        internal float CapAngular = float.NaN;
        internal float Mass = float.NaN;
        internal float Density = float.NaN;
        internal float GravityModifier = float.NaN;
        internal float Buoyancy = float.NaN;
        internal float Friction = float.NaN;
        internal float Restitution = float.NaN;
        internal System.Numerics.Vector3 Inertia;
        internal int Executions;
        internal int NextBeat;
        internal long LastCalls;
        internal readonly List<ScriptForceBeat> Beats = new();
    }

    internal static string ScriptForceText()
    {
        string first = CaptureScriptForce();
        string second = CaptureScriptForce();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("script-force recording differed between two reads");
        return first;
    }

    static string CaptureScriptForce()
    {
        ScriptForceCase world = CaptureScriptForceCase("world", ScriptForceBeats, new Vector3(128f, 128f, 45f), true,
            new[]
            {
                new ScriptForcePlanStep { Beat = 4, Action = ScriptForceAction.Force, Value = ScriptForceVec, Local = false },
                new ScriptForcePlanStep { Beat = 4, Action = ScriptForceAction.Torque, Value = ScriptForceTorqueVec, Local = false },
            });
        ScriptForceCase local = CaptureScriptForceCase("local", ScriptForceBeats, new Vector3(128f, 128f, 45f), true,
            new[]
            {
                new ScriptForcePlanStep { Beat = 4, Action = ScriptForceAction.Force, Value = ScriptForceVec, Local = true },
                new ScriptForcePlanStep { Beat = 4, Action = ScriptForceAction.Torque, Value = ScriptForceTorqueVec, Local = true },
            });
        ScriptForceCase clear = CaptureScriptForceCase("clear", ScriptForceBeats, new Vector3(128f, 128f, 45f), true,
            new[]
            {
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Force, Value = ScriptForceVec, Local = true },
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Torque, Value = ScriptForceTorqueVec, Local = true },
                new ScriptForcePlanStep { Beat = 10, Action = ScriptForceAction.Clear },
            });
        ScriptForceCase recreate = CaptureScriptForceCase("recreate", ScriptForceBeats, new Vector3(128f, 128f, 45f), true,
            new[]
            {
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Force, Value = ScriptForceVec, Local = true },
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Torque, Value = ScriptForceTorqueVec, Local = true },
                new ScriptForcePlanStep { Beat = 8, Action = ScriptForceAction.Physical, On = false },
                new ScriptForcePlanStep { Beat = 10, Action = ScriptForceAction.Physical, On = true },
            });
        ScriptForceCase capWorld = CaptureScriptForceCase("cap-world", ScriptForceCapBeats, new Vector3(128f, 128f, 45f), false,
            new[]
            {
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Force, Value = ScriptForceAbsurdUp, Local = false },
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Torque, Value = ScriptForceAbsurdUp, Local = false },
            });
        ScriptForceCase capLocal = CaptureScriptForceCase("cap-local", ScriptForceCapBeats, new Vector3(128f, 128f, 45f), false,
            new[]
            {
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Force, Value = ScriptForceAbsurdUp, Local = true },
                new ScriptForcePlanStep { Beat = 2, Action = ScriptForceAction.Torque, Value = ScriptForceAbsurdUp, Local = true },
            });

        // The six cases share the scene, the box and the settings; only the
        // start, the spin and the plan differ. The header's shared facts come
        // from the first case, and the others must read the same.
        foreach (ScriptForceCase other in new[] { local, clear, recreate, capWorld, capLocal })
            RequireScriptForceShared(world, other);

        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario script-force\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source_provider ScriptForceStepProvider.cs 51-149\n");
        text.Append("source_setters JoltPrim.cs 1611-1674\n");
        text.Append("source_step JoltPrim.cs 1698-1745\n");
        text.Append("source_limits JoltPrim.cs 1752-1775\n");
        text.Append("source_scene JoltScene.cs 2574-2601\n");
        text.Append("source_simulate JoltScene.cs 2818-2822\n");
        text.Append("source_orientation JoltPrim.cs 210-216\n");
        text.Append("source_recreate JoltPrim.cs 1168-1218\n");
        text.Append("source_drain JoltPrim.cs 678-730\n");
        text.Append("source_inertia JoltPhysicsBackend.cs 2546-2571\n");
        text.Append("source_provider_mech JoltPhysicsBackend.StepProviders.cs 85-105 151-155 194-223\n");
        text.Append("source_actor PhysicsActor.cs 581-588\n");
        text.Append("rate_hz 11\n");
        text.Append("physics_rate_hz 0\n");
        text.Append("warmup 1\n");
        text.Append("reads 2\n");
        text.Append("heartbeat ").Append(F(world.Heartbeat)).Append('\n');
        text.Append("collision_steps ").Append(world.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("gravity_z ").Append(F(world.GravityZ)).Append('\n');
        text.Append("linear_damping ").Append(F(world.LinearDamping)).Append('\n');
        text.Append("angular_damping ").Append(F(world.AngularDamping)).Append('\n');
        text.Append("water ").Append(F(world.Water)).Append('\n');
        text.Append("ground_z ").Append(F(world.Ground)).Append('\n');
        text.Append("box_local ").Append(ScriptForceBoxLocal.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("size ").Append(F(ContactScenarios.BoxSize.X)).Append(' ').Append(F(ContactScenarios.BoxSize.Y)).Append(' ').Append(F(ContactScenarios.BoxSize.Z)).Append('\n');
        text.Append("rotation 00000000 00000000 00000000 3F800000\n");
        text.Append("density ").Append(F(world.Density)).Append('\n');
        text.Append("gravity_modifier ").Append(F(world.GravityModifier)).Append('\n');
        text.Append("buoyancy ").Append(F(world.Buoyancy)).Append('\n');
        text.Append("friction ").Append(F(world.Friction)).Append('\n');
        text.Append("restitution ").Append(F(world.Restitution)).Append('\n');
        text.Append("mass ").Append(F(world.Mass)).Append('\n');
        text.Append("box_inertia ").Append(F(world.Inertia.X)).Append(' ').Append(F(world.Inertia.Y)).Append(' ').Append(F(world.Inertia.Z)).Append('\n');
        text.Append("cap_linear ").Append(F(world.CapLinear)).Append('\n');
        text.Append("cap_angular ").Append(F(world.CapAngular)).Append('\n');
        AppendScriptForceCase(text, world);
        AppendScriptForceCase(text, local);
        AppendScriptForceCase(text, clear);
        AppendScriptForceCase(text, recreate);
        AppendScriptForceCase(text, capWorld);
        AppendScriptForceCase(text, capLocal);
        return text.ToString().Replace("\r\n", "\n");
    }

    static void AppendScriptForceCase(StringBuilder text, ScriptForceCase c)
    {
        text.Append("case ").Append(c.Name).Append('\n');
        text.Append("pos ").Append(F(c.Start.X)).Append(' ').Append(F(c.Start.Y)).Append(' ').Append(F(c.Start.Z)).Append('\n');
        if (c.HasSpin)
            text.Append("spin ").Append(F(ScriptForceSpin.X)).Append(' ').Append(F(ScriptForceSpin.Y)).Append(' ').Append(F(ScriptForceSpin.Z)).Append('\n');
        else
            text.Append("spin none\n");
        foreach (ScriptForcePlanStep step in c.Plan)
            text.Append(step.Line()).Append('\n');
        text.Append("beats ").Append(c.Beats.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        foreach (ScriptForceBeat beat in c.Beats)
        {
            text.Append("beat ").Append(beat.Beat.ToString(CultureInfo.InvariantCulture));
            text.Append(" px=").Append(F(beat.Px));
            text.Append(" py=").Append(F(beat.Py));
            text.Append(" pz=").Append(F(beat.Pz));
            text.Append(" vx=").Append(F(beat.Vx));
            text.Append(" vy=").Append(F(beat.Vy));
            text.Append(" vz=").Append(F(beat.Vz));
            text.Append(" wx=").Append(F(beat.Wx));
            text.Append(" wy=").Append(F(beat.Wy));
            text.Append(" wz=").Append(F(beat.Wz));
            text.Append(" qx=").Append(F(beat.Qx));
            text.Append(" qy=").Append(F(beat.Qy));
            text.Append(" qz=").Append(F(beat.Qz));
            text.Append(" qw=").Append(F(beat.Qw));
            text.Append(" awake=").Append(beat.Awake.ToString(CultureInfo.InvariantCulture));
            text.Append(" providers=").Append(beat.Providers.ToString(CultureInfo.InvariantCulture));
            text.Append(" slices=").Append(beat.Slices.ToString(CultureInfo.InvariantCulture));
            text.Append(" armed=").Append(beat.Armed.ToString(CultureInfo.InvariantCulture));
            text.Append(" handle=").Append(beat.Handle.ToString(CultureInfo.InvariantCulture));
            text.Append('\n');
        }
    }

    private static ScriptForceCase CaptureScriptForceCase(string name, int maxBeats, Vector3 start, bool spin, ScriptForcePlanStep[] plan)
    {
        var c = new ScriptForceCase { Name = name, MaxBeats = maxBeats, Start = start, HasSpin = spin, Plan = plan };
        var options = new HarnessOptions
        {
            RateHz = 11.0,
            PhysicsRateHz = 0.0,
            // Half a beat below the ceiling: the frame count is then exactly the
            // ceiling whatever way the division rounds, and a cap case that
            // leaves the region ends earlier on its own.
            Duration = (maxBeats - 0.5f) / 11f,
        };

        Scenario Scenario() => new()
        {
            Name = "script-force-" + name,
            Description = "A 0.5 m wood box in free flight from 45 m with the pin's script-force path: "
                + name + ". The commands below land before the beat's step; every beat records the live "
                + "backend state, the attached provider count, the collision slices the step listener ran, "
                + "the provider's armed flag, the body handle and the awake flag.",
            DefaultDuration = _ => options.Duration ?? 0f,
            Setup = run =>
            {
                if (run.PhysicsScene is not JoltScene scene)
                    throw new InvalidOperationException(name + " scene was not Jolt");
                c.Scene = scene;
                c.Heartbeat = (float)run.Dt;
                c.GravityZ = Component(Member(scene, "DefaultGravity"), "Z");
                c.CollisionSteps = (int)Member(scene, "CollisionSteps");
                c.LinearDamping = (float)Member(scene, "PrimLinearDamping");
                c.AngularDamping = (float)Member(scene, "PrimAngularDamping");
                c.Water = (float)Member(scene, "WaterLevel");
                c.Ground = run.GroundAt(128f, 128f);
                c.CapLinear = (float)Member(scene, "BodyMaxLinearSpeed");
                c.CapAngular = (float)Member(scene, "BodyMaxAngularSpeed");
                JoltPhysicsBackend backend = (JoltPhysicsBackend)Member(scene, "_backend");
                c.Backend = backend;
                // The test-only instrumentation counts every step-listener call —
                // one per collision slice while a provider is attached. It changes
                // no behaviour; the counter it fills is the recorded slice count.
                FieldInfo timing = backend.GetType().GetField("TimeStepListenerForTest", Inst)
                    ?? throw new InvalidOperationException("TimeStepListenerForTest is missing");
                timing.SetValue(backend, true);
                c.OnStepCalls = backend.GetType().GetProperty("OnStepCallsForTest", Inst)
                    ?? throw new InvalidOperationException("OnStepCallsForTest is missing");

                PhysicsActor box = run.AddPart(
                    PrimitiveBaseShape.CreateBox(), ContactScenarios.BoxSize, start, Quaternion.Identity, true, ScriptForceBoxLocal);
                c.Box = box;
                // The prim's provider field reads null until the first local
                // vector arrives, so it is read straight off the field, not
                // through the member helper that refuses a null.
                c.ProviderField = box.GetType().GetField("_scriptForceProvider", Inst)
                    ?? throw new InvalidOperationException("_scriptForceProvider is missing");
                BodyId body = (BodyId)Member(box, "_body");
                if (!body.IsValid)
                    throw new InvalidOperationException(name + " box has no body");
                c.Mass = backend.GetBodyMass(body);
                c.Density = box.Density;
                c.GravityModifier = box.GravModifier;
                c.Buoyancy = box.Buoyancy;
                c.Friction = box.Friction;
                c.Restitution = box.Restitution;
                c.Inertia = backend.GetBodyInertiaDiagonal(body);
                if (spin)
                    box.RotationalVelocity = ScriptForceSpin;
                run.Actor = box;
                run.ActorSize = ContactScenarios.BoxSize;
                // The loop's last beat is never followed by another Input, so the
                // final beat's observation is taken here — still inside the run,
                // before the scene is disposed. When a frame threw after its
                // Input already captured the beat before it, this finds the beat
                // captured and stays out: the run's own exception is the report.
                run.Cleanups.Add(() =>
                {
                    int last = run.Heartbeats - 1;
                    if (last == c.NextBeat)
                        ScriptForceCaptureBeat(c, last);
                });
            },
            Input = run =>
            {
                // The previous beat's observation first: this beat's commands
                // have not run yet, so every field still describes the beat that
                // just stepped.
                if (run.Heartbeats >= 1)
                    ScriptForceCaptureBeat(c, run.Heartbeats - 1);
                foreach (ScriptForcePlanStep step in c.Plan)
                {
                    if (step.Beat == run.Heartbeats)
                    {
                        ScriptForceApplyStep(c, step);
                        c.Executions++;
                    }
                }
            },
        };

        c.Result = Harness.Run(Scenario(), options);
        RequireScriptForceCase(c);
        return c;
    }

    private static void ScriptForceApplyStep(ScriptForceCase c, ScriptForcePlanStep step)
    {
        PhysicsActor box = c.Box;
        switch (step.Action)
        {
            case ScriptForceAction.Force:
                box.SetScriptForce(step.Value, step.Local);
                break;
            case ScriptForceAction.Torque:
                box.SetScriptTorque(step.Value, step.Local);
                break;
            case ScriptForceAction.Clear:
                // The two zeroing calls the clear means: force first, then the
                // torque that takes the pair to zero and detaches.
                box.SetScriptForce(Vector3.Zero, false);
                box.SetScriptTorque(Vector3.Zero, false);
                break;
            default:
                box.IsPhysical = step.On;
                break;
        }
    }

    private static void ScriptForceCaptureBeat(ScriptForceCase c, int beat)
    {
        if (beat != c.NextBeat)
            throw new InvalidOperationException(c.Name + " beat " + beat.ToString(CultureInfo.InvariantCulture)
                + " captured out of order, next is " + c.NextBeat.ToString(CultureInfo.InvariantCulture));
        c.NextBeat++;

        PhysicsActor box = c.Box;
        JoltPhysicsBackend backend = c.Backend;
        BodyId body = (BodyId)Member(box, "_body");
        if (!body.IsValid || !backend.TryGetBodyState(body, out BodyState state))
            throw new InvalidOperationException(c.Name + " beat " + beat.ToString(CultureInfo.InvariantCulture) + " lost its body");
        if (!(float.IsFinite(state.Position.X) && float.IsFinite(state.Position.Y) && float.IsFinite(state.Position.Z)
            && float.IsFinite(state.LinearVelocity.X) && float.IsFinite(state.LinearVelocity.Y) && float.IsFinite(state.LinearVelocity.Z)
            && float.IsFinite(state.AngularVelocity.X) && float.IsFinite(state.AngularVelocity.Y) && float.IsFinite(state.AngularVelocity.Z)
            && float.IsFinite(state.Orientation.X) && float.IsFinite(state.Orientation.Y) && float.IsFinite(state.Orientation.Z) && float.IsFinite(state.Orientation.W)))
            throw new InvalidOperationException(c.Name + " beat " + beat.ToString(CultureInfo.InvariantCulture) + " read a non-finite state");

        long calls = (long)c.OnStepCalls.GetValue(backend);
        long slices = calls - c.LastCalls;
        c.LastCalls = calls;
        object provider = c.ProviderField.GetValue(box);
        int armed = -1;
        if (provider != null)
        {
            PropertyInfo armedProp = provider.GetType().GetProperty("Armed", Inst)
                ?? throw new InvalidOperationException("ScriptForceStepProvider.Armed is missing");
            armed = (bool)armedProp.GetValue(provider) ? 1 : 0;
        }

        c.Beats.Add(new ScriptForceBeat
        {
            Beat = beat,
            Px = state.Position.X,
            Py = state.Position.Y,
            Pz = state.Position.Z,
            Vx = state.LinearVelocity.X,
            Vy = state.LinearVelocity.Y,
            Vz = state.LinearVelocity.Z,
            Wx = state.AngularVelocity.X,
            Wy = state.AngularVelocity.Y,
            Wz = state.AngularVelocity.Z,
            Qx = state.Orientation.X,
            Qy = state.Orientation.Y,
            Qz = state.Orientation.Z,
            Qw = state.Orientation.W,
            Awake = backend.IsBodyAwake(body) ? 1 : 0,
            Providers = backend.StepForceProviderCount,
            Slices = slices,
            Armed = armed,
            Handle = body.Value,
        });
    }

    private static void RequireScriptForceShared(ScriptForceCase world, ScriptForceCase other)
    {
        if (world.Heartbeat != other.Heartbeat || world.GravityZ != other.GravityZ || world.CollisionSteps != other.CollisionSteps
            || world.LinearDamping != other.LinearDamping || world.AngularDamping != other.AngularDamping
            || world.Water != other.Water || world.Ground != other.Ground
            || world.CapLinear != other.CapLinear || world.CapAngular != other.CapAngular
            || world.Mass != other.Mass || world.Density != other.Density || world.GravityModifier != other.GravityModifier
            || world.Buoyancy != other.Buoyancy || world.Friction != other.Friction || world.Restitution != other.Restitution
            || world.Inertia.X != other.Inertia.X || world.Inertia.Y != other.Inertia.Y || world.Inertia.Z != other.Inertia.Z)
            throw new InvalidOperationException(other.Name + " shared facts differed from world's");
    }

    private static void RequireScriptForceCase(ScriptForceCase c)
    {
        if (c.Result.PhysicsRateHz != 0)
            throw new InvalidOperationException(c.Name + " physics rate was "
                + c.Result.PhysicsRateHz.ToString("R", CultureInfo.InvariantCulture));
        int beats = c.Result.Samples.Count;
        if (beats != c.MaxBeats)
            throw new InvalidOperationException(c.Name + " ran " + beats.ToString(CultureInfo.InvariantCulture)
                + " heartbeats, not " + c.MaxBeats.ToString(CultureInfo.InvariantCulture));
        if (c.Beats.Count != beats)
            throw new InvalidOperationException(c.Name + " recorded " + c.Beats.Count.ToString(CultureInfo.InvariantCulture)
                + " beats, the run stepped " + beats.ToString(CultureInfo.InvariantCulture));
        if (c.Executions != c.Plan.Length)
            throw new InvalidOperationException(c.Name + " executed " + c.Executions.ToString(CultureInfo.InvariantCulture)
                + " of " + c.Plan.Length.ToString(CultureInfo.InvariantCulture) + " planned commands");
        foreach (ScriptForcePlanStep step in c.Plan)
            if (step.Beat >= beats)
                throw new InvalidOperationException(c.Name + " planned a command at beat "
                    + step.Beat.ToString(CultureInfo.InvariantCulture) + " the run never reached");
        if (c.Backend.StepForceProviderFaults != 0)
            throw new InvalidOperationException(c.Name + " had "
                + c.Backend.StepForceProviderFaults.ToString(CultureInfo.InvariantCulture) + " provider faults");
        if (!(c.CapLinear >= ScriptForceCapLinearMin && c.CapLinear <= ScriptForceCapLinearMax))
            throw new InvalidOperationException(c.Name + " linear cap was " + F(c.CapLinear));
        if (!(c.CapAngular > ScriptForceCapAngularMin && c.CapAngular < ScriptForceCapAngularMax))
            throw new InvalidOperationException(c.Name + " angular cap was " + F(c.CapAngular));
        if (F(c.Mass) != "3FA00000")
            throw new InvalidOperationException(c.Name + " box mass was " + F(c.Mass) + ", not the wood box's 3FA00000");
        if (!(c.Inertia.X > 0f && c.Inertia.Y > 0f && c.Inertia.Z > 0f))
            throw new InvalidOperationException(c.Name + " box inertia diagonal was "
                + F(c.Inertia.X) + " " + F(c.Inertia.Y) + " " + F(c.Inertia.Z));

        switch (c.Name)
        {
            case "world":
                RequireScriptForceWorld(c);
                break;
            case "local":
                RequireScriptForceLocal(c);
                break;
            case "clear":
                RequireScriptForceClear(c);
                break;
            case "recreate":
                RequireScriptForceRecreate(c);
                break;
            case "cap-world":
            case "cap-local":
                RequireScriptForceCap(c);
                break;
            default:
                throw new InvalidOperationException("unknown case " + c.Name);
        }
    }

    /// <summary>Every beat: the world path never attaches, so no provider
    /// exists, no listener runs and no slice is counted; the box stays awake on
    /// the engine force.</summary>
    private static void RequireScriptForceWorld(ScriptForceCase c)
    {
        foreach (ScriptForceBeat beat in c.Beats)
        {
            if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != -1)
                throw new InvalidOperationException("world beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                    + " attached a provider: " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                    + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture));
            if (beat.Awake != 1)
                throw new InvalidOperationException("world beat " + beat.Beat.ToString(CultureInfo.InvariantCulture) + " was not awake");
        }
    }

    /// <summary>Beats before the command: nothing attached. From beat 4: one
    /// provider, all six slices, armed after the last step's disarm, awake — the
    /// provider runs only for an awake body, so the slice count is the callback
    /// count only while this holds.</summary>
    private static void RequireScriptForceLocal(ScriptForceCase c)
    {
        foreach (ScriptForceBeat beat in c.Beats)
        {
            bool after = beat.Beat >= 4;
            if (after)
            {
                if (beat.Providers != 1 || beat.Slices != c.CollisionSteps || beat.Armed != 0 || beat.Awake != 1)
                    throw new InvalidOperationException("local beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                        + " is " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                        + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture)
                        + " " + beat.Awake.ToString(CultureInfo.InvariantCulture));
            }
            else if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != -1 || beat.Awake != 1)
                throw new InvalidOperationException("local beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                    + " ran before its command");
        }
    }

    /// <summary>Beats 2-9 run the provider in every slice; from the clear at
    /// beat 10 the provider is detached: none attached, no listener, no slices,
    /// and the object still exists (armed reads 0, not -1).</summary>
    private static void RequireScriptForceClear(ScriptForceCase c)
    {
        foreach (ScriptForceBeat beat in c.Beats)
        {
            if (beat.Beat < 2)
            {
                if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != -1 || beat.Awake != 1)
                    throw new InvalidOperationException("clear beat " + beat.Beat.ToString(CultureInfo.InvariantCulture) + " ran before its command");
            }
            else if (beat.Beat < 10)
            {
                if (beat.Providers != 1 || beat.Slices != c.CollisionSteps || beat.Armed != 0 || beat.Awake != 1)
                    throw new InvalidOperationException("clear beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                        + " is " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                        + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture));
            }
            else if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != 0 || beat.Awake != 1)
                throw new InvalidOperationException("clear beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                    + " still ran after the clear: " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                    + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture));
        }
    }

    /// <summary>The provider lifecycle across the two recreations: beats 2-7 run
    /// it, the static beats 8-9 have no provider and no body motion, and from
    /// beat 10 the re-armed provider runs the new body. The handle changes at
    /// exactly beats 8 and 10, and the box sits still across the static beats.</summary>
    private static void RequireScriptForceRecreate(ScriptForceCase c)
    {
        foreach (ScriptForceBeat beat in c.Beats)
        {
            if (beat.Handle == 0)
                throw new InvalidOperationException("recreate beat " + beat.Beat.ToString(CultureInfo.InvariantCulture) + " had no handle");
            if (beat.Beat >= 2 && beat.Beat <= 7)
            {
                if (beat.Providers != 1 || beat.Slices != c.CollisionSteps || beat.Armed != 0 || beat.Awake != 1)
                    throw new InvalidOperationException("recreate beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                        + " is " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                        + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture));
            }
            else if (beat.Beat == 8 || beat.Beat == 9)
            {
                if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != 0 || beat.Awake != 0)
                    throw new InvalidOperationException("recreate static beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                        + " is " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                        + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture)
                        + " " + beat.Awake.ToString(CultureInfo.InvariantCulture));
            }
            else if (beat.Beat >= 10)
            {
                if (beat.Providers != 1 || beat.Slices != c.CollisionSteps || beat.Armed != 0 || beat.Awake != 1)
                    throw new InvalidOperationException("recreate beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                        + " after re-create is " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                        + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture));
            }
            else if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != -1 || beat.Awake != 1)
                throw new InvalidOperationException("recreate beat " + beat.Beat.ToString(CultureInfo.InvariantCulture) + " ran before its command");
        }
        uint h7 = c.Beats[7].Handle;
        uint h8 = c.Beats[8].Handle;
        uint h9 = c.Beats[9].Handle;
        uint h10 = c.Beats[10].Handle;
        if (h8 == h7)
            throw new InvalidOperationException("physical off did not recreate the body " + h7.ToString(CultureInfo.InvariantCulture));
        if (h9 != h8)
            throw new InvalidOperationException("the static body changed handle mid-freeze");
        if (h10 == h9)
            throw new InvalidOperationException("physical on did not recreate the body " + h9.ToString(CultureInfo.InvariantCulture));
        for (int i = 11; i < c.Beats.Count; i++)
            if (c.Beats[i].Handle != h10)
                throw new InvalidOperationException("the recreated body changed handle again at beat "
                    + c.Beats[i].Beat.ToString(CultureInfo.InvariantCulture));
        if (c.Beats[8].Px != c.Beats[7].Px || c.Beats[8].Py != c.Beats[7].Py || c.Beats[8].Pz != c.Beats[7].Pz
            || c.Beats[9].Px != c.Beats[8].Px || c.Beats[9].Py != c.Beats[8].Py || c.Beats[9].Pz != c.Beats[8].Pz)
            throw new InvalidOperationException("the static body moved");
        if (c.Beats[10].Px == c.Beats[9].Px && c.Beats[10].Py == c.Beats[9].Py && c.Beats[10].Pz == c.Beats[9].Pz)
            throw new InvalidOperationException("the recreated body did not move on its first beat");
    }

    /// <summary>The cap cases: the cut keeps every sampled speed and spin inside
    /// the engine's caps with room for the clamp ordering inside a slice, and
    /// the last beat shows the caps were reached — an uncapped 1e6 N force or
    /// 1e6 N m torque cannot pass either bound.</summary>
    private static void RequireScriptForceCap(ScriptForceCase c)
    {
        ScriptForceBeat last = c.Beats[c.Beats.Count - 1];
        foreach (ScriptForceBeat beat in c.Beats)
        {
            float speed = MathF.Sqrt((beat.Vx * beat.Vx + beat.Vy * beat.Vy) + beat.Vz * beat.Vz);
            float spin = MathF.Sqrt((beat.Wx * beat.Wx + beat.Wy * beat.Wy) + beat.Wz * beat.Wz);
            if (!(speed <= ScriptForceCapSpeedBound && spin <= ScriptForceCapSpinBound))
                throw new InvalidOperationException(c.Name + " beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                    + " exceeded the caps: speed " + F(speed) + " spin " + F(spin));
            if (c.Name == "cap-local")
            {
                bool after = beat.Beat >= 2;
                if (after)
                {
                    if (beat.Providers != 1 || beat.Slices != c.CollisionSteps || beat.Armed != 0 || beat.Awake != 1)
                        throw new InvalidOperationException("cap-local beat " + beat.Beat.ToString(CultureInfo.InvariantCulture)
                            + " is " + beat.Providers.ToString(CultureInfo.InvariantCulture) + " "
                            + beat.Slices.ToString(CultureInfo.InvariantCulture) + " " + beat.Armed.ToString(CultureInfo.InvariantCulture));
                }
                else if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != -1)
                    throw new InvalidOperationException("cap-local beat " + beat.Beat.ToString(CultureInfo.InvariantCulture) + " ran before its command");
            }
            else if (beat.Providers != 0 || beat.Slices != 0 || beat.Armed != -1)
                throw new InvalidOperationException(c.Name + " beat " + beat.Beat.ToString(CultureInfo.InvariantCulture) + " attached a provider");
        }
        float lastSpeed = MathF.Sqrt((last.Vx * last.Vx + last.Vy * last.Vy) + last.Vz * last.Vz);
        float lastSpin = MathF.Sqrt((last.Wx * last.Wx + last.Wy * last.Wy) + last.Wz * last.Wz);
        if (lastSpeed < ScriptForceCapReached)
            throw new InvalidOperationException(c.Name + " last speed was " + F(lastSpeed) + ", the cap was not reached");
        if (lastSpin < ScriptForceCapSpinReached)
            throw new InvalidOperationException(c.Name + " last spin was " + F(lastSpin) + ", the cap was not reached");
    }
}