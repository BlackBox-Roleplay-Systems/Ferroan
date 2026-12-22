// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The explicit-target seat pose for Q198 (P3.78), from the pin's own
// ScenePresence: a real TestScene presence sitting a real part with a sit
// target, through the pin's real HandleAgentRequestSit, with the pose it
// recorded read back off the presence. Ferroan's seat_pose transcription
// (crates/ferroan-scene/src/sit.rs) and its unit tests carry hand-computed
// figures with tolerances, and the seeded-sit capture (fixtures/seeded-sit)
// covers one legacy root case, so neither proves the pin's exact float bits
// for the non-legacy lift, the normalization guards or the child/root
// composition. This oracle records those bits from the compiled pin.
//
// The path, cited not copied:
//   ScenePresence.cs   HandleAgentRequestSit 3569-3605, SendSitResponse
//                      3483-3567 (the explicit-target branch 3503-3507),
//                      HandleAgentSit 3795-3941 (the explicit-target seat
//                      pose 3817-3910: the legacy lift 3835-3867, the
//                      non-legacy height lift 3868-3897, the root/child
//                      composition 3899-3910), the seated AbsolutePosition
//                      getter 786-822, SIT_TARGET_ADJUSTMENT 181, and the
//                      Rotation setter's guard 965-992 the recorded pre-sit
//                      rotation shows.
//   SceneObjectPart.cs IsSitTargetSet 159-172, the SitTargetPosition and
//                      SitTargetOrientation setters 1390-1416,
//                      AddSittingAvatar 5863-5881, GetWorldRotation 2760.
//   OpenSim.Tests.Common  SceneHelpers (TestScene, AddScenePresence,
//                      AddSceneObject) and TestClient — the pin's own test
//                      infrastructure, the shape ScenePresenceSitTests uses.
//                      Its TestSitAndStandWithSitTarget is commented out at
//                      the pin ("sit position math as changed"), so this
//                      program drives the path the pin's suite left open.
//   OpenSim-NGC/OpenSim-Tranquillity at the revision docs/REFERENCES.md
//   records (Pin10 for this row, a core file under D157; the fixture header
//   names the revision the figures ran at).
//
// The physics scene is BasicPhysics (SceneHelpers.StartPhysicsScene 331-343):
// the explicit-target branch runs no native code, exactly as the row says, and
// the sit removes the presence's physics actor (3519-3520) — the oracle fails
// the case if the actor survived, the sit claim was not taken or the seat did
// not parent, so a case can never record an engine-branch pose by accident.
// The sit-active range stays 0 on every part, so the distance checks
// (3489-3498) stay out, and the request offset is zero: the explicit branch
// discards it (3503-3506) anyway.
//
// Heights go through Appearance.SetSize (488-514), the production-shaped
// path that stores the height the non-legacy lift reads (3895); the legacy
// flag is a scene field set before the presence is constructed, because the
// presence copies it in its constructor (1205) — the same install the region
// makes from [Startup] LegacySitOffsets (Scene.cs 985).
//
//   cargo xtask sit-pose generate   (writes fixtures/sit-pose/poses.txt)
//   cargo xtask sit-pose verify     (compares against the committed file;
//                                    the revision header makes a pin move
//                                    stop the gate until someone re-runs)

using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.SitPoseOracle;

static class Program
{
    /// One recorded sit: the part's sit target, the geometry the pose reads and
    /// the two inputs the branch picks (the legacy flag and the appearance
    /// height). Every figure the fixture carries is read back from the pin's
    /// objects, not echoed from the case: the root's stored rotation is what
    /// its getter returns (the setter normalizes and the actor may answer), so
    /// the Rust side is fed the pin's own bits.
    sealed record Case(
        string Name,
        int Tail,
        bool Legacy,
        float Height,
        Vector3 RootPos,
        Quaternion RootRot,
        bool Child,
        int UuidTail,
        Quaternion ChildRot,
        Vector3 ChildOff,
        Vector3 TargetPos,
        Quaternion TargetRot);

    static readonly Vector3 Origin = new(0f, 0f, 0f);
    static readonly Quaternion Identity = new(0f, 0f, 0f, 1f);
    // 90 degrees about Z, about X, and 45 degrees about Z: the sin and cos of
    // the half angles at f32 precision.
    static readonly Quaternion Yaw90 = new(0f, 0f, 0.70710678f, 0.70710678f);
    static readonly Quaternion Pitch90 = new(0.70710678f, 0f, 0f, 0.70710678f);
    static readonly Quaternion Yaw45 = new(0f, 0f, 0.3826834f, 0.9238795f);
    // 30 degrees about X: sin 15 and cos 15, the child case's tilt.
    static readonly Quaternion Pitch30 = new(0.258819f, 0f, 0f, 0.9659258f);
    // 40 degrees about X: sin 20 and cos 20, the squared norm exactly 1, so
    // the non-legacy branch does not normalize it. At the default height 1.9
    // its up axis (-0.6427876, 0.7660444) is where the pin's per-component
    // (up * height) * 0.02638 and a hoisted height * 0.02638 part by one ulp
    // (the Y component: -0.032217804 against -0.032217801), so this target's
    // recorded bits settle the expression's association and not only its
    // operands.
    static readonly Quaternion Pitch40 = new(0.34202014f, 0f, 0f, 0.9396926f);
    // The seeded capture's target rotation (fixtures/seeded-sit/sit.sql): a
    // unit quaternion whose up axis is (1, 0, 0).
    static readonly Quaternion Seeded = new(0.5f, 0.5f, 0.5f, 0.5f);

    static readonly Vector3 Home = new(128f, 128f, 30f);

    static readonly Case[] Cases =
    {
        // The legacy branch (3835-3867): the empirical 0.05 divided by the
        // squared norm unless it rounded off to zero, subtracted along the
        // target's up axis, plus SIT_TARGET_ADJUSTMENT.
        new("legacy-root-up-z", 0x100, true, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), Identity),
        new("legacy-root-up-x", 0x101, true, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0.75f, -1.5f, 2.25f), Seeded),
        new("legacy-root-pitch90", 0x102, true, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), Pitch90),
        // m = 4: the 0.05 divides by 4, and the unnormalized up axis (4, 0, 0)
        // turns the division back into exactly the 0.05 an identity target
        // gives — a skipped division would triple it.
        new("legacy-root-unnormalized", 0x103, true, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(1f, 2f, 3f), new Quaternion(1f, 1f, 1f, 1f)),
        // The squared norm rounds off below 1e-6: the division is skipped and
        // the lift stays 0.05 (3852-3861). An implementation that always
        // divides lifts by 5e6 times the tiny norm.
        new("legacy-root-tiny-norm", 0x104, true, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), new Quaternion(0.0001f, 0f, 0f, 0f)),
        // The non-legacy branch (3868-3897): normalise when the squared norm
        // leaves 1, then add up * height * 0.02638.
        new("nonlegacy-root-up-z", 0x105, false, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), Identity),
        new("nonlegacy-root-tilt40", 0x106, false, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), Pitch40),
        new("nonlegacy-root-height-tilted", 0x107, false, 2.5f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0.75f, -1.5f, 2.25f), Seeded),
        // The normalise branch: m = 4 scales by 1/2, so the up axis is (1, 0, 0)
        // and the lift reads the height along X.
        new("nonlegacy-root-unnormalized", 0x108, false, 2.0f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(1f, 2f, 3f), new Quaternion(1f, 1f, 1f, 1f)),
        // m == 0: the quaternion is replaced by the identity (3884-3889) and
        // the lift runs up Z. A division by zero would fault or seat at NaN.
        new("nonlegacy-root-zero-quat", 0x109, false, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), new Quaternion(0f, 0f, 0f, 0f)),
        // |1 - m| = 4e-5 is past the 1e-6 threshold (3872), so the near-unit
        // quaternion is normalized; skipping it would leave the up axis at
        // 1.00004 and the lift a few millionths high — past the f32 ulp of
        // the sum, so the recorded bits tell the two apart.
        new("nonlegacy-root-near-unit", 0x10a, false, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), new Quaternion(0f, 0f, 0f, 1.00002f)),
        // The seated world pose on a rotated root: m_pos is group-relative and
        // the getter (786-822) turns it by the root's world rotation, so the
        // world pose is not the group-relative seat.
        new("legacy-root-rotated-root", 0x10b, true, 1.9f, Home, Yaw90,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f), Identity),
        // The child composition (3899-3910): the seat rotates through the
        // child's RotationOffset, the seat rotation is the child's times the
        // target's, and the child's OffsetPosition adds. The identity target
        // makes the quaternion product the shortcut case; the 90-degree pitch
        // turns the 1.35-high seat into the child's -Y or +Y.
        new("legacy-child-pitch90", 0x10c, true, 1.9f, Home, Identity,
            true, 0x200, Pitch90, new Vector3(2f, 3f, 4f), new Vector3(0f, 0f, 1f), Identity),
        // The non-legacy child: the height lift, then the composition. The
        // 30-degree pitch keeps the lifted seat's Z and the rotation product
        // with the identity target both load-bearing.
        new("nonlegacy-child-pitch30", 0x10d, false, 2.0f, Home, Identity,
            true, 0x300, Pitch30, new Vector3(1f, -2f, 0.5f), new Vector3(0f, 0f, 1f), Identity),
        // The full composition: a tilted target under a 45-degree-yaw child
        // under a 90-degree-yaw root, non-legacy at height 2.5. The quaternion
        // product is two non-trivial rotations (term order load-bearing), the
        // lift runs along the tilted up axis, and the world pose turns through
        // the root.
        new("nonlegacy-child-tilted-under-yaw-root", 0x10e, false, 2.5f, Home, Yaw90,
            true, 0x400, Yaw45, new Vector3(0.5f, 1.5f, -0.25f),
            new Vector3(0.75f, -1.5f, 2.25f), Seeded),
        // The child seat whose target squares under the setter's 1e-6 bound:
        // 3911 hands the setter the composed rotation — the child's
        // RotationOffset times the target's — and under a non-trivial child
        // rotation the composed value is not the raw target, so the
        // retained-rotation branch the fixture's consumers key on is the
        // composed pose's, not the target's. The lift's division stays
        // skipped (the squared norm 1e-8 rounds below the 0.000001 guard)
        // and the seat offset stays finite: only the rotation degenerates.
        new("legacy-child-tiny-target", 0x10f, true, 1.9f, Home, Identity,
            true, 0x500, Pitch90, new Vector3(2f, 3f, 4f), new Vector3(0f, 0f, 1f),
            new Quaternion(0.0001f, 0f, 0f, 0f)),
        // The finite clause of the guard (987-992), from the infinite side:
        // an infinite target component squares past any bound a norm-only
        // rule could apply (inf >= 1e-6), and float.IsFinite rejects the
        // pose rotation before the 1e-6 test, so the presence keeps the
        // rotation it arrived with. The row also records what the lift does
        // to an infinite target: the 0.05 divides by the infinite norm to
        // zero, the up axis turns NaN through the infinite-times-zero
        // products, and the seated getter (786-822) derives a NaN world
        // position from the NaN offset — the figures the pin's own
        // arithmetic produced.
        new("legacy-root-inf-target", 0x110, true, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f),
            new Quaternion(float.PositiveInfinity, 0f, 0f, 0f)),
        // The finite clause from the NaN side: the squared norm is NaN, the
        // normalize branch's |1 - m| threshold is false against it so the
        // target passes through unnormalized, the up axis is NaN, and
        // float.IsFinite rejects the pose rotation — the presence keeps the
        // rotation it arrived with and the row records the NaN figures like
        // the infinite row.
        new("nonlegacy-root-nan-target", 0x111, false, 1.9f, Home, Identity,
            false, 0, Identity, Origin, new Vector3(0f, 0f, 1f),
            new Quaternion(0f, 0f, float.NaN, 1f)),
    };

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: SitPoseOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        try
        {
            // SceneHelpers loads the simulator service assemblies relative to
            // the working directory (the script oracle's note applies here too).
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            string text = Capture(args[3]);
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "poses.txt"), text, args[0]);
            Console.Out.Write(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    static string Capture(string revision)
    {
        var body = new StringBuilder();
        body.Append("# The pin's HandleAgentSit explicit-target seat pose: m_pos, the seat Rotation and the");
        body.Append("\n");
        body.Append("# seated world position, recorded from a real TestScene presence sitting a real part");
        body.Append("\n");
        body.Append("# with a sit target through HandleAgentRequestSit (ScenePresence.cs 3569-3605 over");
        body.Append("\n");
        body.Append("# SendSitResponse 3483-3567 and the explicit-target pose 3817-3910; the world column is");
        body.Append("\n");
        body.Append("# the seated AbsolutePosition getter 786-822). Every case ran the explicit branch: the");
        body.Append("\n");
        body.Append("# oracle fails if the physics actor survived, the sit claim was not taken or the seat");
        body.Append("\n");
        body.Append("# did not parent, and the sit-active range is 0 so the distance checks stay out.");
        body.Append("\n");
        body.Append("# Regenerate with `cargo xtask sit-pose generate`; verify with `cargo xtask sit-pose verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append("# columns: name kind legacy height rootX rootY rootZ rootQX rootQY rootQZ rootQW childQX childQY childQZ childQW childX childY childZ tgtX tgtY tgtZ tgtQX tgtQY tgtQZ tgtQW seatX seatY seatZ seatQX seatQY seatQZ seatQW worldX worldY worldZ presX presY presZ presW landed\n");
        body.Append("# kind 1 = the seat is the root part, 2 = the seat is a child part; the child columns");
        body.Append("\n");
        body.Append("# carry the child's stored RotationOffset and OffsetPosition (identity and zero for");
        body.Append("\n");
        body.Append("# kind 1). Inputs are read back from the pin's objects before the sit ran; outputs are");
        body.Append("\n");
        body.Append("# the presence's OffsetPosition, Rotation and AbsolutePosition after it, then the");
        body.Append("\n");
        body.Append("# rotation it carried before the sit: the Rotation setter (965-992) ignores a pose");
        body.Append("\n");
        body.Append("# rotation that is not finite or whose squared length is under 1e-6 and keeps the");
        body.Append("\n");
        body.Append("# previous one, so a degenerate target's row records that retained rotation as its");
        body.Append("\n");
        body.Append("# seat rotation. A non-finite target's row records the NaN seat offset and world");
        body.Append("\n");
        body.Append("# position the pin's lift arithmetic produced alongside that retained rotation.");
        body.Append("\n");
        body.Append("# landed is 1 when the presence's Rotation after the sit differs from the one it");
        body.Append("\n");
        body.Append("# carried before — the setter accepted the composed pose — and 0 when it kept the");
        body.Append("\n");
        body.Append("# previous one, so the consuming tests key the accepted-or-retained branch on the");
        body.Append("\n");
        body.Append("# recording and not on Ferroan's own pose value.\n");

        var helpers = new SceneHelpers();
        TestScene scene = helpers.SetupScene();
        foreach (Case c in Cases)
        {
            body.Append(RunCase(scene, c));
            body.Append('\n');
        }
        return body.ToString();
    }

    static string RunCase(TestScene scene, Case c)
    {
        // The flag the presence copies in its constructor (1205), set on the
        // scene first — the region's own install shape (Scene.cs 985).
        scene.LegacySitOffsets = c.Legacy;
        ScenePresence sp = SceneHelpers.AddScenePresence(scene, TestHelpers.ParseTail(c.Tail));
        // The height the non-legacy lift reads (3895), stored the production
        // way: SetSize clamps and stores it (488-514).
        sp.Appearance.SetSize(new Vector3(0.45f, 0.6f, c.Height));

        SceneObjectGroup group = c.Child
            ? SceneHelpers.AddSceneObject(scene, 2, sp.UUID, "sitpose", c.UuidTail)
            : SceneHelpers.AddSceneObject(scene);
        SceneObjectPart root = group.RootPart;
        SceneObjectPart seat = c.Child ? group.Parts[1] : root;

        // Geometry first, in the order the pin's own setters expect: the root
        // placement and rotation, then the child's rotation (its OffsetPosition
        // setter syncs the actor from GetWorldRotation, so the rotation has to
        // be final), then the child's offset, then the sit target.
        // The root's placement goes through GroupPosition: SceneObjectPart's
        // AbsolutePosition override (1367-1374) is get-only, and the root's
        // GroupPosition setter moves the physics actor with it, so the read
        // back below is the position the seated getter will use.
        root.GroupPosition = c.RootPos;
        root.RotationOffset = c.RootRot;
        if (c.Child)
        {
            seat.RotationOffset = c.ChildRot;
            seat.OffsetPosition = c.ChildOff;
        }
        seat.SitTargetPosition = c.TargetPos;
        seat.SitTargetOrientation = c.TargetRot;

        // The inputs as the pin's objects store them, not as the case asked
        // for: the rotation setter normalizes and the root's getter may answer
        // from the actor, so the recorded bits are what the pose reads.
        Vector3 rootPos = root.AbsolutePosition;
        Quaternion rootRot = root.GetWorldRotation();
        Quaternion childRot = c.Child ? seat.RotationOffset : Identity;
        Vector3 childOff = c.Child ? seat.OffsetPosition : Origin;
        Vector3 tgtPos = seat.SitTargetPosition;
        Quaternion tgtRot = seat.SitTargetOrientation;
        bool legacy = sp.LegacySitOffsets;
        float height = sp.Appearance.AvatarHeight;
        if (legacy != c.Legacy)
        {
            throw new InvalidOperationException(c.Name + ": the presence did not copy the legacy flag");
        }

        // The presence's rotation before the sit. The Rotation setter (965-992)
        // ignores a rotation that is not finite or whose squared length is
        // under 1e-6 and keeps the previous value, so a degenerate target's
        // pose rotation never lands and the row's seat rotation is this one —
        // the recording keeps both so the test can tell the two apart.
        Quaternion rotBefore = sp.Rotation;

        // The real path: the viewer's request, the explicit branch, the inline
        // HandleAgentSit seat (3561).
        sp.HandleAgentRequestSit(sp.ControllingClient, sp.UUID, seat.UUID, Vector3.Zero);

        // The explicit branch ran: the actor went (3519-3520), the claim is on
        // the part (5867-5868) and the seat parented (3921-3923). A case that
        // silently took the engine branch fails here instead of recording a
        // pose this row does not close on.
        if (sp.PhysicsActor != null)
        {
            throw new InvalidOperationException(c.Name + ": the physics actor survived the seat");
        }
        if (!seat.SitTargetAvatar.Equals(sp.UUID))
        {
            throw new InvalidOperationException(c.Name + ": the sit claim was not taken");
        }
        if (seat.GetSittingAvatarsCount() != 1 || sp.ParentID != seat.LocalId
            || sp.ParentPart == null || !sp.ParentPart.UUID.Equals(seat.UUID))
        {
            throw new InvalidOperationException(c.Name + ": the seat did not parent the presence");
        }

        // The outputs: m_pos (the OffsetPosition getter), the Rotation the
        // seat wrote (3911) and the world pose the seated getter derives
        // (786-822).
        Vector3 seatOffset = sp.OffsetPosition;
        Quaternion seatRot = sp.Rotation;
        Vector3 world = sp.AbsolutePosition;
        // Whether the Rotation setter (965-992) let the composed pose
        // rotation land: the presence's rotation after the sit against the
        // one it carried before. The seat path writes Rotation exactly once
        // (3911), so a landed row's seat rotation is the composed pose and a
        // rejected row's is the retained previous one. The consuming tests
        // key their accepted-or-retained branch on this recorded decision,
        // not on Ferroan's own pose value filtered by the production rule.
        bool landed = sp.Rotation.X != rotBefore.X
            || sp.Rotation.Y != rotBefore.Y
            || sp.Rotation.Z != rotBefore.Z
            || sp.Rotation.W != rotBefore.W;

        var line = new StringBuilder();
        line.Append(c.Name).Append(' ');
        line.Append(c.Child ? 2 : 1).Append(' ');
        AppendFloat(line, legacy ? 1f : 0f);
        line.Append(' ');
        AppendFloat(line, height);
        AppendVector(line, rootPos);
        AppendQuaternion(line, rootRot);
        AppendQuaternion(line, childRot);
        AppendVector(line, childOff);
        AppendVector(line, tgtPos);
        AppendQuaternion(line, tgtRot);
        AppendVector(line, seatOffset);
        AppendQuaternion(line, seatRot);
        AppendVector(line, world);
        AppendQuaternion(line, rotBefore);
        line.Append(' ');
        line.Append(landed ? 1 : 0);
        return line.ToString();
    }

    static void AppendFloat(StringBuilder line, float value) =>
        line.Append(value.ToString("R", CultureInfo.InvariantCulture));

    static void AppendVector(StringBuilder line, Vector3 v)
    {
        line.Append(' ');
        AppendFloat(line, v.X);
        line.Append(' ');
        AppendFloat(line, v.Y);
        line.Append(' ');
        AppendFloat(line, v.Z);
    }

    static void AppendQuaternion(StringBuilder line, Quaternion q)
    {
        line.Append(' ');
        AppendFloat(line, q.X);
        line.Append(' ');
        AppendFloat(line, q.Y);
        line.Append(' ');
        AppendFloat(line, q.Z);
        line.Append(' ');
        AppendFloat(line, q.W);
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }
        if (!File.Exists(path))
            throw new InvalidOperationException("missing " + path);
        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
            throw new InvalidOperationException(path + " does not match this pin");
    }
}