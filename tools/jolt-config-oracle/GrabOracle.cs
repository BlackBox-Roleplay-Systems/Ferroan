// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The grab recording (P3.43, Q124): a physical box dragged through core's own
// handler and let go through core's own release. SceneObjectGroup.GrabMovement
// (SceneObjectGroup.cs 4816-4874) turns each ObjectGrabUpdate on a physical
// root into SteerGrab's move-to-target (4890-4912): the first update takes the
// anchor (the root's position under the cursor), StartGrab (4918-4946) tells
// the root's actor it is dragged -- JoltPrim's Grabbed setter, JoltPrim.cs
// 1827-1858 -- and gives it the drag's tau (GrabTau 0.25, 4790) and target;
// later updates only move the target. ObjectDeGrab reaches the group through
// Scene.PacketHandlers.cs 400-430's ProcessObjectDeGrab, whose ReleaseGrab
// (4989-4997) runs EndGrab (5010-5041): the move-to-target is switched off,
// the Grabbed flag cleared, and the velocity the object has is left alone.
//
// Two airborne runs, a side drag and a lift, each at the harness's viewer
// update rate (GrabScenarios.ViewerHz 246) over the smoothstep cursor course
// of GrabScenarios.GrabPlan.Ideal (74-83), released as the cursor stops while
// the box is still catching up (GrabScenarios.ReleaseTime 253), and watched
// coasting. The box starts clear of the ground (GrabScenarios' air model) so
// every sample is free flight: the drag spring, the release and the coast are
// the row's close. The scene recipe is the harness default; the pin is not
// patched and no region is started.
//
// Each beat records the command core gave before that heartbeat's step (the
// last update's target and tau, and the one Grabbed set), and each sample the
// state after the step: the actor's pose and velocities, the live gravity
// factor and the controller's plan flags. The anchor is read back from the
// actor's first target, not recomputed here.

using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    // The run shape: 40 heartbeats of 1/11 s, the last one the trailing step
    // the harness runs without shooting it, so 39 shots and 39 beats. The
    // cursor takes 2 s from t = 0.5 s at 30 updates a second and the button is
    // let go at t = 2.5 s, as the cursor stops (GrabScenarios' model).
    const int GrabRateHz = 11;
    const float GrabDuration = 3.6f;
    const int GrabBeats = 39;
    const double GrabDragStart = 0.5;
    const double GrabDragSeconds = 2.0;
    const double GrabReleaseAt = 2.5;
    const float GrabX = 128f, GrabY = 128f;
    const float GrabCube = 1f;
    const float GrabAir = 20f;
    // The update grid lands on fixed heartbeats: the first update (t = 0.5 s
    // at the viewer's 30 Hz) reaches the actor in the sixth heartbeat, and
    // the release (t = 2.5 s) in the twenty-ninth, at 11 heartbeats a second.
    // CaptureGrabRun's guards check the run against these, so a fixture is
    // only written when the phases labelled from them are what the run
    // observed.
    const int GrabFirstDragBeat = 6;
    const int GrabReleaseBeat = 28;

    internal static string GrabText()
    {
        string first = CaptureGrab();
        string second = CaptureGrab();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("grab recording differed between two reads");
        return first;
    }

    sealed class GrabProvenance
    {
        public float Heartbeat;
        public float GravityX, GravityY, GravityZ;
        public float Damping;
        public float MaxSpeed;
        public float ScriptGravity;
        public float Ground;
        public float Water;
        public int CollisionSteps;
    }

    sealed class GrabRun
    {
        public string Text = "";
        public GrabProvenance Prov = new();
    }

    static string CaptureGrab()
    {
        GrabRun side = CaptureGrabRun("side", Vector3.UnitX, 5f);
        GrabRun lift = CaptureGrabRun("lift", Vector3.UnitZ, 3f);
        // One scene recipe for both runs; a difference between them is hidden
        // state, not a second case.
        if (side.Prov.Heartbeat != lift.Prov.Heartbeat
            || side.Prov.GravityX != lift.Prov.GravityX
            || side.Prov.GravityY != lift.Prov.GravityY
            || side.Prov.GravityZ != lift.Prov.GravityZ
            || side.Prov.Damping != lift.Prov.Damping
            || side.Prov.MaxSpeed != lift.Prov.MaxSpeed
            || side.Prov.ScriptGravity != lift.Prov.ScriptGravity
            || side.Prov.Ground != lift.Prov.Ground
            || side.Prov.Water != lift.Prov.Water
            || side.Prov.CollisionSteps != lift.Prov.CollisionSteps)
            throw new InvalidOperationException("grab runs disagree on the scene recipe");

        GrabProvenance p = side.Prov;
        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("channel harness\n");
        text.Append("scenario grab\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source JoltPrim.cs 1827-1858\n");
        text.Append("source JoltPrim.Targets.cs 89-118\n");
        text.Append("source JoltPrim.Targets.cs 182-206\n");
        text.Append("source JoltPrim.Targets.cs 210-321\n");
        text.Append("source JoltPrim.Targets.cs 385-408\n");
        text.Append("source JoltScene.cs 2606-2636\n");
        text.Append("source SceneObjectGroup.cs 4790\n");
        text.Append("source SceneObjectGroup.cs 4816-4874\n");
        text.Append("source SceneObjectGroup.cs 4882-4884\n");
        text.Append("source SceneObjectGroup.cs 4890-4912\n");
        text.Append("source SceneObjectGroup.cs 4918-4946\n");
        text.Append("source SceneObjectGroup.cs 4989-4997\n");
        text.Append("source SceneObjectGroup.cs 5010-5041\n");
        text.Append("source Scene.PacketHandlers.cs 400-430\n");
        text.Append("source BasicForcesStepProvider.cs 247-317\n");
        text.Append("source BasicForcesStepProvider.cs 384-415\n");
        text.Append("source HalcyonBasicForces.cs 115-119\n");
        text.Append("source GrabScenarios.cs 49-50 74-83 246-253\n");
        text.Append("heartbeat ").Append(F(p.Heartbeat)).Append('\n');
        text.Append("collision_steps ").Append(p.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("gravity ").Append(F(p.GravityX)).Append(' ').Append(F(p.GravityY)).Append(' ').Append(F(p.GravityZ)).Append('\n');
        text.Append("linear_damping ").Append(F(p.Damping)).Append('\n');
        text.Append("max_linear_speed ").Append(F(p.MaxSpeed)).Append('\n');
        text.Append("script_gravity ").Append(F(p.ScriptGravity)).Append('\n');
        text.Append("ground ").Append(F(p.Ground)).Append('\n');
        text.Append("water ").Append(F(p.Water)).Append('\n');
        text.Append("terrain not_off_grid\n");
        text.Append("vehicle not_used\n");
        text.Append("native stepped\n");
        text.Append("runs 2\n");
        text.Append(side.Text);
        text.Append(lift.Text);
        return text.ToString();
    }

    static GrabRun CaptureGrabRun(string kind, Vector3 direction, float distance)
    {
        var prov = new GrabProvenance();
        var plan = new GrabPlan
        {
            Kind = kind,
            Direction = direction,
            Distance = distance,
            DragStart = GrabDragStart,
            DragSeconds = GrabDragSeconds,
            ReleaseAt = GrabReleaseAt,
        };
        PhysicsActor actor = null;
        GrabRig rig = null;
        int nextUpdate = 0;
        int sent = 0;
        int firstDragBeat = -1;
        int releaseBeat = -1;
        double firstUpdateT = double.NaN;
        Vector3 firstTarget = default;
        Vector3 start = default;
        Vector3 half = default;
        float mass = 0f;
        var beats = new List<string>();
        var shots = new List<string>();

        var scenario = new Scenario
        {
            Name = "grab-" + kind,
            Description = $"A {distance:0.#} m cube drag through core's grab handler, released as the cursor stops.",
            DefaultDuration = _ => GrabDuration,
            Setup = run =>
            {
                object scene = run.PhysicsScene;
                object gravity = Member(scene, "DefaultGravity");
                prov.GravityX = Component(gravity, "X");
                prov.GravityY = Component(gravity, "Y");
                prov.GravityZ = Component(gravity, "Z");
                prov.Damping = (float)Member(scene, "PrimLinearDamping");
                prov.MaxSpeed = (float)Member(scene, "BodyMaxLinearSpeed");
                prov.CollisionSteps = (int)Member(scene, "CollisionSteps");
                prov.Water = (float)Member(scene, "WaterLevel");
                prov.Heartbeat = (float)run.Dt;
                float here = TerrainAt(scene, GrabX, GrabY);
                float east = TerrainAt(scene, GrabX + 4f, GrabY);
                float north = TerrainAt(scene, GrabX, GrabY + 4f);
                if (here != east || here != north)
                    throw new InvalidOperationException("grab ground is not flat");
                prov.Ground = here;
                start = new Vector3(GrabX, GrabY, here + GrabCube * 0.5f + 0.02f + GrabAir);
                plan.Start = start;
                actor = run.AddBox(new Vector3(GrabCube, GrabCube, GrabCube), start, Quaternion.Identity);
                if (actor == null)
                    throw new InvalidOperationException("grab prim was not created");
                prov.ScriptGravity = (float)Member(actor, "ScriptGravityFactor");
                mass = actor.Mass;
                half = new Vector3(actor.Size.X * 0.5f, actor.Size.Y * 0.5f, actor.Size.Z * 0.5f);
                rig = new GrabRig(actor);
                run.Cleanups.Add(rig.Dispose);
            },
            Input = run =>
            {
                if (actor == null || rig == null)
                    throw new InvalidOperationException("grab prim was not created");
                int done = run.Heartbeats;
                // The shot of the step that just ran, before this heartbeat's
                // updates land (the targets recorder's order).
                if (done > 0 && done <= GrabBeats)
                    shots.Add(FormatShot(actor, done - 1, GrabPhase(done - 1, GrabFirstDragBeat, GrabReleaseBeat)));
                if (done < GrabBeats)
                {
                    // The viewer's updates that arrived since the last
                    // heartbeat: as packets read between two region heartbeats
                    // do, all of them reach the actor before the step
                    // (GrabScenarios.Feed), and none after the release.
                    double until = run.Now + 1e-9;
                    while (true)
                    {
                        double t = nextUpdate / (double)GrabScenarios.ViewerHz;
                        if (t > until)
                            break;
                        nextUpdate++;
                        if (t < plan.DragStart)
                            continue;
                        if (t > plan.ReleaseAt)
                            continue;
                        rig.Update(plan.Ideal(t));
                        sent++;
                        if (sent == 1)
                        {
                            // SteerGrab's anchor keeps the grabbed point under
                            // the cursor: the first target is the root's
                            // position at that update. Read it back, not
                            // recomputed.
                            firstUpdateT = t;
                            firstTarget = (Vector3)Member(actor, "_pidTarget");
                        }
                    }
                    if (releaseBeat < 0 && run.Now >= plan.ReleaseAt - 1e-9)
                    {
                        // ObjectDeGrab: ProcessObjectDeGrab ends the drag
                        // through ReleaseGrab; EndGrab switches the target off
                        // and leaves the velocity alone.
                        releaseBeat = done;
                        rig.Release();
                    }
                    if (firstDragBeat < 0 && sent > 0)
                        firstDragBeat = done;
                    beats.Add(FormatGrabBeat(done, sent, GrabFirstDragBeat, GrabReleaseBeat, actor));
                }
            },
        };
        var options = new HarnessOptions
        {
            RateHz = GrabRateHz,
            PhysicsRateHz = 0,
            Duration = GrabDuration,
            WarmUpStep = false,
        };
        RunResult result = Harness.Run(scenario, options);
        if (result.PhysicsRateHz != 0)
            throw new InvalidOperationException("grab physics rate was " + result.PhysicsRateHz.ToString("R", CultureInfo.InvariantCulture));
        if (shots.Count != GrabBeats || beats.Count != GrabBeats)
            throw new InvalidOperationException($"grab shots were {shots.Count} and beats {beats.Count}");
        // The update grid is fixed: the first update (t = 0.5 s) lands in the
        // sixth heartbeat and the release (t = 2.5 s) in the twenty-ninth. The
        // phases above were labelled from these same bounds; a run that
        // landed elsewhere writes no fixture.
        if (firstDragBeat != GrabFirstDragBeat || releaseBeat != GrabReleaseBeat)
            throw new InvalidOperationException($"grab phases were first {firstDragBeat} release {releaseBeat}, wanted {GrabFirstDragBeat} and {GrabReleaseBeat}");
        if (sent != 61)
            throw new InvalidOperationException("grab updates were " + sent.ToString(CultureInfo.InvariantCulture));

        Vector3 anchor = sub(firstTarget, plan.Ideal(firstUpdateT));
        var text = new StringBuilder();
        text.Append("run ").Append(kind).Append('\n');
        text.Append("start ").Append(F(start.X)).Append(' ').Append(F(start.Y)).Append(' ').Append(F(start.Z)).Append('\n');
        text.Append("half ").Append(F(half.X)).Append(' ').Append(F(half.Y)).Append(' ').Append(F(half.Z)).Append('\n');
        text.Append("density ").Append(F(1000f)).Append('\n');
        text.Append("mass ").Append(F(mass)).Append('\n');
        text.Append("direction ").Append(F(direction.X)).Append(' ').Append(F(direction.Y)).Append(' ').Append(F(direction.Z)).Append('\n');
        text.Append("distance ").Append(F(distance)).Append('\n');
        text.Append("drag_start ").Append(F((float)plan.DragStart)).Append('\n');
        text.Append("drag_seconds ").Append(F((float)plan.DragSeconds)).Append('\n');
        text.Append("release_at ").Append(F((float)plan.ReleaseAt)).Append('\n');
        text.Append("viewer_hz ").Append(F(GrabScenarios.ViewerHz)).Append('\n');
        text.Append("anchor ").Append(F(anchor.X)).Append(' ').Append(F(anchor.Y)).Append(' ').Append(F(anchor.Z)).Append('\n');
        text.Append("updates ").Append(sent.ToString(CultureInfo.InvariantCulture)).Append('\n');
        int fall = firstDragBeat;
        int drag = releaseBeat - firstDragBeat;
        int coast = GrabBeats - releaseBeat - 1;
        text.Append("phases 4\n");
        text.Append("phase fall steps ").Append(fall.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("phase drag steps ").Append(drag.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("phase release steps 1\n");
        text.Append("phase coast steps ").Append(coast.ToString(CultureInfo.InvariantCulture)).Append('\n');
        foreach (string beat in beats)
            text.Append(beat);
        foreach (string shot in shots)
            text.Append(shot);
        return new GrabRun { Text = text.ToString(), Prov = prov };
    }

    static string GrabPhase(int step, int firstDragBeat, int releaseBeat)
    {
        if (step < firstDragBeat)
            return "fall";
        if (step == releaseBeat)
            return "release";
        return step < releaseBeat ? "drag" : "coast";
    }

    static string FormatGrabBeat(int beat, int sent, int firstDragBeat, int releaseBeat, PhysicsActor actor)
    {
        string phase = GrabPhase(beat, firstDragBeat, releaseBeat);
        var text = new StringBuilder();
        text.Append("beat ").Append(beat.ToString(CultureInfo.InvariantCulture))
            .Append(" phase ").Append(phase)
            .Append(" updates ").Append(sent.ToString(CultureInfo.InvariantCulture));
        if (phase == "drag")
        {
            Vector3 target = (Vector3)Member(actor, "_pidTarget");
            float tau = (float)Member(actor, "_pidTau");
            text.Append(" target ").Append(F(target.X)).Append(' ').Append(F(target.Y)).Append(' ').Append(F(target.Z));
            text.Append(" tau ").Append(F(tau));
            // StartGrab's one Grabbed set; later updates move the target only.
            text.Append(" grab ").Append(beat == firstDragBeat ? '1' : '0');
        }
        text.Append('\n');
        return text.ToString();
    }

    static Vector3 sub(Vector3 left, Vector3 right) => new(left.X - right.X, left.Y - right.Y, left.Z - right.Z);

    /// <summary>A SceneObjectGroup around the Jolt actor, so core's GrabMovement
    /// and ReleaseGrab run on it as they do in a region. The harness's own
    /// CoreGrab is internal to its assembly, so this builds the same shape: a
    /// root part holding the actor, a bare Scene with an event manager and a
    /// client manager (the count of clients GrabMovement's terse path would
    /// read), and the group's scene field set to it. The part's UUID is fixed,
    /// so the recording does not depend on a random one.</summary>
    sealed class GrabRig : IDisposable
    {
        public readonly SceneObjectGroup Group;
        public readonly SceneObjectPart Root;
        public readonly UUID PartId;

        static readonly FieldInfo SceneField = typeof(EntityBase).GetField("m_scene", BindingFlags.NonPublic | BindingFlags.Instance);
        static readonly FieldInfo EventsField = typeof(SceneBase).GetField("m_eventManager", BindingFlags.NonPublic | BindingFlags.Instance);
        static readonly FieldInfo ClientManagerField = typeof(Scene).GetField("m_clientManager", BindingFlags.NonPublic | BindingFlags.Instance);

        public GrabRig(PhysicsActor actor)
        {
            PartId = new UUID("00000000-0000-0000-0000-000000000124");
            Root = new SceneObjectPart
            {
                Name = "grab root",
                UUID = PartId,
                Shape = PrimitiveBaseShape.CreateBox(),
            };
            Root.PhysActor = actor;
            Group = new SceneObjectGroup(Root);
            Scene scene = (Scene)RuntimeHelpers.GetUninitializedObject(typeof(Scene));
            EventsField.SetValue(scene, new EventManager());
            ClientManagerField.SetValue(scene, new ClientManager());
            SceneField.SetValue(Group, scene);
        }

        /// <summary>One ObjectGrabUpdate, as Scene.ProcessObjectGrabUpdate hands
        /// it to the group when the agent may move it.</summary>
        public void Update(Vector3 cursor) => Group.GrabMovement(PartId, Vector3.Zero, cursor, null);

        /// <summary>ObjectDeGrab, as Scene.ProcessObjectDeGrab hands it to the
        /// group: only the agent that holds the drag can end it, and the
        /// harness has no agent, so the holder is the nil id.</summary>
        public void Release() => Group.ReleaseGrab(UUID.Zero);

        public void Dispose()
        {
            // Takes the actor back from the part, so none is removed from a
            // scene that is gone when a part is finalized.
            Root.PhysActor = null;
            Root.Dispose();
        }
    }
}