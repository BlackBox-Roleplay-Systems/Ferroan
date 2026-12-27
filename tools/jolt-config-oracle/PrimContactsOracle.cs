// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q842a (P4.20d1): the FOUR USER-DATA WORDS the solver path carries.
// ContactsOracle.cs (Q392, P3.3f) drains the same ring but writes eight fields
// per report and none of the four words. AvatarContactsOracle.cs (Q814,
// P3.14c2) writes all eleven, for the three character reports. Between them
// neither witnesses what the pin's solver path names, which is what this file
// is for: BuildContact (JoltPhysicsBackend.cs 1688-1706) fills UserDataA and
// UserDataB from the two JoltBodyRecords the caller resolved from _joltToRecord
// (484-485) and ChildUserDataA and ChildUserDataB from ResolveStruckPart
// (1599-1603) on every report, body-vs-body included; a single-shape body names
// itself, because ResolveStruckPart falls back to the record's own UserData
// where ResolveChildUserData (2273-2284) answers 0; a compound names the child
// the manifold's SubShapeID decoded; and the terrain's own record carries
// UserData = 0u and WantsContactEvents = false (4590-4591), so a prim against
// the land answers 0 on both of the terrain's words.
//
// Every report line carries all eleven ContactReport fields with the End phase
// included, where ContactsOracle's skips End and AvatarContactsOracle's names it
// only for a character. The dispatch reads the words off an End too:
// OnContactRemoved (1583-1595) still resolves both sides from the reverse map
// and names the struck child on each from the sub-shape pair, and
// JoltScene.cs 3351-3362 at Pin9 reads ChildUserDataA and ChildUserDataB to tell
// what it is looking at. CollisionFrameTracker's end loop and the prim actor
// list both need that report, so a recording without it cannot witness the pair
// ending.
//
// The cases:
//   pair       - prim against prim. Two 1 m dynamic wood boxes on one axis, the
//                upper closing on the lower at 3 m/s - two boxes both at rest in
//                free fall never meet, because gravity takes them together -
//                both watching contact events, and the upper one lifted clear at
//                a named beat so the pair separates and an End is reported.
//                Witnesses UserDataA and UserDataB as the two local ids,
//                ChildUserDataA and ChildUserDataB as each body's own, the
//                Persist gate forwarding while either side listens (1633-1639),
//                and the impulse estimate running because somebody listens.
//   pair_quiet - the same geometry with neither body watching. The Begin still
//                reports and the End still reports, neither is gated, the gate
//                forwards no Persist, the estimator is skipped so the pair's
//                impulse reads 0 where pair's does not, and every word is still
//                named: the words do not depend on listening.
//   linkset    - a linkset's child part. A static body whose shape is a compound
//                of two 1 m children through CreateCompoundShape (1792-1824),
//                each child carrying its own UserData and the body carrying the
//                root's, struck by a dynamic solo box and then lifted clear. The
//                struck side's UserData is the root's 9611 and its
//                ChildUserData is the child's 9613, which is the difference
//                llDetectedLinkNumber reads; the solo side names itself on both.
//   land       - prim against land. A dynamic box dropped onto the cooked
//                heightfield the region scene builds, the same 257-square flat
//                field ContactsOracle.cs's terrain case uses and placed by the
//                same SetTerrain. The terrain side answers 0 on both of its
//                words and WantsContactEvents false, so this is also the case
//                where a Persist reaches the ring only because the prim listens.
//
// The settings are the shipped [Jolt] values the Rust region scene carries, as
// both contact recordings' are: gravity -9.80665, 6 collision steps, 20 velocity
// and 2 position iterations, and the wood box the harness gives a simulator prim
// (friction 0.6, restitution 0.5, damping 0.02/0.05, density 10, WhenFast CCD,
// created asleep and activated before the first step). The heartbeat, the run
// length, the flat field's shape and the float-bit formatting are ContactsOracle
// and AvatarContactsOracle's own, reused from the same partial class rather than
// restated.
// Two reads must match, and the native is the deterministic linux-x64 anchor or
// the run skips.

using System.Globalization;
using System.Numerics;
using System.Text;
using OpenSim.Region.PhysicsModules.Jolt.Backend;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    // The beat a lifted case raises its body clear of what it rests on. Late
    // enough that the pair has touched and persisted for a while, early enough
    // that the body it lifts does not fall back onto it inside the run.
    const int PrimLiftBeat = 24;
    const float PrimLiftSpeed = 12f;

    // The local ids the cases give their bodies. None is 0, which is the land's
    // own on both words, so a 0 anywhere in a recording can only be the terrain.
    const uint PrimLowerId = 9601;
    const uint PrimUpperId = 9602;
    const uint PrimLinksetRoot = 9611;
    const uint PrimLinksetChild = 9613;

    // The 1 m cube every case's dynamic body is, and the heights the falling
    // cases drop from: 1.0 m of gap in the pair, 2.95 m in the linkset and 4.5 m
    // in the land case, all closing on something that does not move away.
    const float PrimBoxHalf = 0.5f;
    const float PrimPairHighZ = 32.5f;
    const float PrimPairLowZ = 30.5f;
    const float PrimCloseSpeed = 3f;
    const float PrimLinksetRootZ = 25.55f;
    const float PrimStrikerZ = 28.5f;
    const float PrimLandZ = 30.5f;

    internal static string PrimContactsText()
    {
        string first = CapturePrimContacts();
        string second = CapturePrimContacts();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("prim contacts differed between two reads");
        return first;
    }

    static string CapturePrimContacts()
    {
        NativeIdentity native = RequireAnchor();
        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("channel backend\n");
        text.Append("scenario prim-contacts\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source JoltPhysicsBackend.cs 1043-1045\n");
        text.Append("source_report JoltPhysicsBackend.cs 1641-1679\n");
        text.Append("source_words JoltPhysicsBackend.cs 1688-1706\n");
        text.Append("source_struck JoltPhysicsBackend.cs 1599-1603\n");
        text.Append("source_child JoltPhysicsBackend.cs 2273-2284\n");
        text.Append("source_gate JoltPhysicsBackend.cs 1633-1639\n");
        text.Append("source_removed JoltPhysicsBackend.cs 1583-1595\n");
        text.Append("source_terrain JoltPhysicsBackend.cs 4590-4591\n");
        text.Append("source_compound JoltPhysicsBackend.cs 1792-1824\n");
        text.Append("source_reader JoltScene.cs 3351-3362\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');
        text.Append("heartbeat ").Append(F(ContactsHeartbeat)).Append('\n');
        text.Append("collision_steps 6\n");
        text.Append("gravity_z C11CE80A\n");
        text.Append("velocity_iterations 20\n");
        text.Append("position_iterations 2\n");
        text.Append("speculative_contact ").Append(F(0.02f)).Append('\n');
        text.Append("sleep_velocity ").Append(F(0.03f)).Append('\n');
        text.Append("min_velocity_for_restitution ").Append(F(1.0f)).Append('\n');
        text.Append("box_half ").Append(F(PrimBoxHalf)).Append(' ').Append(F(PrimBoxHalf)).Append(' ').Append(F(PrimBoxHalf)).Append('\n');
        text.Append("beats ").Append(ContactsBeats.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("lift_beat ").Append(PrimLiftBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("lift_vel ").Append(F(PrimLiftSpeed)).Append('\n');
        AppendPairCase(text, true);
        AppendPairCase(text, false);
        AppendLinksetCase(text);
        AppendLandCase(text);
        ConfirmLoaded(native);
        return text.ToString().Replace("\r\n", "\n");
    }

    /// `pair` and `pair_quiet`: the same two prims, one watching contact events
    /// and one not. `wants` is the only difference, so the two cases read against
    /// each other are the gate and the estimator, and nothing about the geometry
    /// or the words.
    ///
    /// The lower prim is static and the upper one falls onto it, which is what
    /// makes the pair continue. Two dynamic boxes in free fall meet once and
    /// part: neither has anything under it, so the impact drives the lower one
    /// away and the manifold is gone inside the beat that raised it — a first
    /// recording of this case read `begin` and `end` on the same beat with no
    /// `persist` between, which witnesses nothing about the gate. A non-physical
    /// prim is static in the pin too (`JoltPrim.cs` 613-617), and it keeps its
    /// own `LocalID` on `UserData` (574) and the contact-events flag (576), so
    /// the static side still answers both of its words.
    static void AppendPairCase(StringBuilder text, bool wants)
    {
        string name = wants ? "pair" : "pair_quiet";
        var backend = PrimBackend();
        try
        {
            ShapeId shape = backend.CreateBoxShape(new Vector3(PrimBoxHalf, PrimBoxHalf, PrimBoxHalf));
            Vector3 highPos = new Vector3(128f, 128f, PrimPairHighZ);
            Vector3 highLin = new Vector3(0f, 0f, -PrimCloseSpeed);
            Vector3 lowPos = new Vector3(128f, 128f, PrimPairLowZ);
            BodyId high = backend.CreateBody(PrimBoxDesc(shape, highPos, highLin, PrimUpperId, wants));
            if (!high.IsValid)
                throw new InvalidOperationException(name + ": the upper box was refused");
            BodyId low = backend.CreateBody(PrimStaticBoxDesc(shape, lowPos, PrimLowerId, wants));
            if (!low.IsValid)
                throw new InvalidOperationException(name + ": the lower box was refused");

            // The pending-activation drain at the top of the next Simulate: the
            // falling box wakes before the first step, never on insert. The
            // static one is not activated — `ActivateBody` skips a static body
            // rather than touch a body with no motion properties (2871-2873).
            backend.ActivateBody(high);

            text.Append("case ").Append(name).Append('\n');
            text.Append("wants ").Append(wants ? "1" : "0").Append('\n');
            AppendPosition(text, "high_pos", highPos);
            text.Append("high_lin ").Append(F(highLin.X)).Append(' ').Append(F(highLin.Y)).Append(' ').Append(F(highLin.Z)).Append('\n');
            text.Append("high_user_data ").Append(PrimUpperId.ToString(CultureInfo.InvariantCulture)).Append('\n');
            AppendPosition(text, "low_pos", lowPos);
            text.Append("low_motion static\n");
            text.Append("low_user_data ").Append(PrimLowerId.ToString(CultureInfo.InvariantCulture)).Append('\n');
            AppendPrimBeats(text, backend, name, high);
        }
        finally
        {
            backend.Dispose();
        }
    }

    /// `linkset`: a welded compound struck by a solo box. The compound is static,
    /// so what the recording witnesses is the words and not a trajectory, and the
    /// striker is the only body that moves.
    static void AppendLinksetCase(StringBuilder text)
    {
        var backend = PrimBackend();
        try
        {
            ShapeId lower = backend.CreateBoxShape(new Vector3(PrimBoxHalf, PrimBoxHalf, PrimBoxHalf));
            ShapeId upper = backend.CreateBoxShape(new Vector3(PrimBoxHalf, PrimBoxHalf, PrimBoxHalf));
            // Two children, because CreateCompoundShape refuses fewer: a linkset
            // down to one member reverts to the plain single-prim body and is not
            // a compound at all (1799-1805). The children are contiguous, as two
            // welded prims are, so the striker can reach only the upper one.
            var children = new CompoundChild[2];
            children[0] = new CompoundChild
            {
                Shape = lower,
                Position = Vector3.Zero,
                Orientation = Quaternion.Identity,
                UserData = PrimLinksetRoot,
            };
            children[1] = new CompoundChild
            {
                Shape = upper,
                Position = new Vector3(0f, 0f, PrimBoxHalf * 2f),
                Orientation = Quaternion.Identity,
                UserData = PrimLinksetChild,
            };
            ShapeId compound = backend.CreateCompoundShape(children);

            Vector3 rootPos = new Vector3(128f, 128f, PrimLinksetRootZ);
            BodyDesc root = BodyDesc.Default;
            root.Shape = compound;
            root.Position = rootPos;
            root.Friction = 0.6f;
            root.Restitution = 0.5f;
            root.UserData = PrimLinksetRoot;
            root.WantsContactEvents = true;
            BodyId linkset = backend.CreateBody(root);
            if (!linkset.IsValid)
                throw new InvalidOperationException("linkset: the welded body was refused");

            ShapeId strikerShape = backend.CreateBoxShape(new Vector3(PrimBoxHalf, PrimBoxHalf, PrimBoxHalf));
            Vector3 strikerPos = new Vector3(128f, 128f, PrimStrikerZ);
            BodyId striker = backend.CreateBody(PrimBoxDesc(
                strikerShape,
                strikerPos,
                new Vector3(0f, 0f, -PrimCloseSpeed),
                PrimUpperId,
                true));
            if (!striker.IsValid)
                throw new InvalidOperationException("linkset: the striker was refused");
            backend.ActivateBody(striker);

            text.Append("case linkset\n");
            text.Append("wants 1\n");
            AppendPosition(text, "root_pos", rootPos);
            text.Append("root_user_data ").Append(PrimLinksetRoot.ToString(CultureInfo.InvariantCulture)).Append('\n');
            text.Append("child_count 2\n");
            text.Append("child_half ").Append(F(PrimBoxHalf)).Append(' ').Append(F(PrimBoxHalf)).Append(' ').Append(F(PrimBoxHalf)).Append('\n');
            text.Append("child_0_offset ").Append(F(0f)).Append(' ').Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');
            text.Append("child_0_user_data ").Append(PrimLinksetRoot.ToString(CultureInfo.InvariantCulture)).Append('\n');
            text.Append("child_1_offset ").Append(F(0f)).Append(' ').Append(F(0f)).Append(' ').Append(F(PrimBoxHalf * 2f)).Append('\n');
            text.Append("child_1_user_data ").Append(PrimLinksetChild.ToString(CultureInfo.InvariantCulture)).Append('\n');
            AppendPosition(text, "striker_pos", strikerPos);
            text.Append("striker_lin ").Append(F(0f)).Append(' ').Append(F(0f)).Append(' ').Append(F(-PrimCloseSpeed)).Append('\n');
            text.Append("striker_user_data ").Append(PrimUpperId.ToString(CultureInfo.InvariantCulture)).Append('\n');
            AppendPrimBeats(text, backend, "linkset", striker);
        }
        finally
        {
            backend.Dispose();
        }
    }

    /// `land`: the box against the cooked heightfield. The terrain is created
    /// before the box, so it takes the first handle and the box the second, as
    /// ContactsOracle.cs's terrain case and the Rust scene's `set_height_map`
    /// then `add_scenario_box` do.
    static void AppendLandCase(StringBuilder text)
    {
        var backend = PrimBackend();
        try
        {
            // The flat field the region scene's SetTerrain cooks: 257 samples per
            // side at 1 m spacing, every sample at the course ground.
            float[] field = new float[TerrainSamples * TerrainSamples];
            Array.Fill(field, TerrainHeight);
            ShapeId terrain = backend.CreateHeightFieldShape(
                field,
                TerrainSamples,
                TerrainSamples,
                new Vector3(TerrainSpacing, TerrainSpacing, TerrainSpacing));
            backend.SetTerrain(terrain, Vector3.Zero);

            ShapeId shape = backend.CreateBoxShape(new Vector3(PrimBoxHalf, PrimBoxHalf, PrimBoxHalf));
            Vector3 boxPos = new Vector3(128f, 128f, PrimLandZ);
            BodyId box = backend.CreateBody(PrimBoxDesc(shape, boxPos, Vector3.Zero, PrimLowerId, true));
            if (!box.IsValid)
                throw new InvalidOperationException("land: the box was refused");
            backend.ActivateBody(box);

            text.Append("case land\n");
            text.Append("wants 1\n");
            text.Append("terrain_samples ").Append(TerrainSamples.ToString(CultureInfo.InvariantCulture)).Append('\n');
            text.Append("terrain_field ").Append(F(TerrainHeight)).Append('\n');
            text.Append("terrain_scale ").Append(F(TerrainSpacing)).Append(' ').Append(F(TerrainSpacing)).Append(' ').Append(F(TerrainSpacing)).Append('\n');
            AppendPosition(text, "terrain_pos", Vector3.Zero);
            AppendPosition(text, "box_pos", boxPos);
            text.Append("box_lin ").Append(F(0f)).Append(' ').Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');
            text.Append("box_user_data ").Append(PrimLowerId.ToString(CultureInfo.InvariantCulture)).Append('\n');
            AppendPrimBeats(text, backend, "land", box);
        }
        finally
        {
            backend.Dispose();
        }
    }

    /// A backend with the shipped settings and no bodies, the four cases' shared
    /// start; each case adds what it needs and disposes the backend.
    static JoltPhysicsBackend PrimBackend()
    {
        var settings = PhysicsBackendSettings.Default;
        settings.VelocityIterations = 20;
        settings.CollisionSteps = 6;
        // The two solver distances the Rust scene pins as constants, set the way
        // both contact recordings set them.
        settings.SpeculativeContactDistance = 0.02f;
        settings.SleepVelocityThreshold = 0.03f;
        var backend = new JoltPhysicsBackend();
        backend.Initialize(settings);
        return backend;
    }

    /// The wood box both contact recordings give a simulator prim: a 1 m cube,
    /// dynamic on the Dynamic layer, created asleep and activated by the caller
    /// before the first step.
    static BodyDesc PrimBoxDesc(ShapeId shape, Vector3 position, Vector3 linear, uint userData, bool wants)
    {
        BodyDesc desc = BodyDesc.Default;
        desc.Shape = shape;
        desc.Position = position;
        desc.LinearVelocity = linear;
        desc.MotionType = BodyMotionType.Dynamic;
        desc.Layer = PhysicsLayer.Dynamic;
        desc.Friction = 0.6f;
        desc.Restitution = 0.5f;
        desc.LinearDamping = 0.02f;
        desc.AngularDamping = 0.05f;
        desc.GravityFactor = 1f;
        desc.Mass = 0f;
        desc.Density = 10f;
        desc.Ccd = ContinuousCollision.WhenFast;
        desc.StartActive = false;
        desc.WantsContactEvents = wants;
        desc.UserData = userData;
        return desc;
    }

    /// The same 1 m cube as a non-physical prim: static on the Static layer, no
    /// mass, never woken on insert, and carrying its own local id and the
    /// contact-events flag exactly as `JoltPrim.cs` 569-617 does for a part with
    /// no physical scene object.
    static BodyDesc PrimStaticBoxDesc(ShapeId shape, Vector3 position, uint userData, bool wants)
    {
        BodyDesc desc = BodyDesc.Default;
        desc.Shape = shape;
        desc.Position = position;
        desc.Layer = PhysicsLayer.Static;
        desc.MotionType = BodyMotionType.Static;
        desc.Mass = 0f;
        desc.StartActive = false;
        desc.WantsContactEvents = wants;
        desc.UserData = userData;
        return desc;
    }

    /// One beat of the run and every report the ring held after it, in push
    /// order, as all eleven `ContactReport` fields with the phase recorded for
    /// every value the pin has. At `PrimLiftBeat` the body named `lift` is woken
    /// and thrown upward, which is what raises an `End`: a body resting on
    /// another can sleep, and Jolt stops firing Persist for a sleeping pair, so
    /// the wake comes before the move rather than being left to it.
    static void AppendPrimBeats(
        StringBuilder text,
        JoltPhysicsBackend backend,
        string name,
        BodyId lift)
    {
        var bodyBuf = new BodyState[64];
        var charBuf = new CharacterState[8];
        var contactBuf = new ContactReport[64];
        var lines = new List<string>();
        for (int beat = 0; beat < ContactsBeats; beat++)
        {
            if (beat == PrimLiftBeat)
            {
                backend.ActivateBody(lift);
                backend.SetBodyLinearVelocity(lift, new Vector3(0f, 0f, PrimLiftSpeed));
            }
            StepResult result = backend.Step(ContactsHeartbeat, bodyBuf, charBuf, contactBuf);
            if (result.BodyBufferOverflowed || result.ContactBufferOverflowed)
                throw new InvalidOperationException(
                    name + " beat " + beat.ToString(CultureInfo.InvariantCulture) + " overflowed a buffer");
            lines.Clear();
            int kept = 0;
            for (int i = 0; i < result.ContactCount; i++)
            {
                ContactReport report = contactBuf[i];
                if (kept >= contactBuf.Length)
                    throw new InvalidOperationException(
                        name + " beat " + beat.ToString(CultureInfo.InvariantCulture) + " filled the report buffer");
                var line = new StringBuilder();
                line.Append("report i=").Append(kept.ToString(CultureInfo.InvariantCulture));
                line.Append(" phase=").Append(PrimPhaseName(report.Phase));
                line.Append(" a=").Append(report.BodyA.Value.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" b=").Append(report.BodyB.Value.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" ua=").Append(report.UserDataA.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" ub=").Append(report.UserDataB.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" ca=").Append(report.ChildUserDataA.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" cb=").Append(report.ChildUserDataB.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" px=").Append(F(report.Point.X));
                line.Append(" py=").Append(F(report.Point.Y));
                line.Append(" pz=").Append(F(report.Point.Z));
                line.Append(" nx=").Append(F(report.Normal.X));
                line.Append(" ny=").Append(F(report.Normal.Y));
                line.Append(" nz=").Append(F(report.Normal.Z));
                line.Append(" speed=").Append(F(report.RelativeSpeed));
                line.Append(" impulse=").Append(F(report.Impulse));
                lines.Add(line.ToString());
                kept++;
            }
            text.Append("beat ").Append(beat.ToString(CultureInfo.InvariantCulture))
                .Append(" n ").Append(kept.ToString(CultureInfo.InvariantCulture)).Append('\n');
            foreach (string line in lines)
                text.Append(line).Append('\n');
        }
    }

    static string PrimPhaseName(ContactPhase phase) => phase switch
    {
        ContactPhase.Begin => "begin",
        ContactPhase.Persist => "persist",
        ContactPhase.End => "end",
        _ => throw new InvalidOperationException("prim contacts: unknown phase " + phase),
    };
}