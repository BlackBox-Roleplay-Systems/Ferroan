// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q199b (P3.79b): the stand pose's evidence. This program runs the pin's own
// `ScenePresence.StandUp` (3334-3436) at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a` over a real TestScene presence
// seated on a real part, and records the pose the stand left it with: `m_pos`
// (3414, read back as `OffsetPosition`, 856-858) and `m_bodyRot` (3365, read
// back as `Rotation`, 951-956), together with every figure the pose is computed
// from and the seven observables the stand leaves. Four the pin's own
// `TestSitAndStandWithNoSitTarget` (`Tests/OpenSim.Region.Framework.Tests/Scenes/
// Tests/ScenePresenceSitTests.cs` 100-124) answers — `SitTargetAvatar` zero
// (119), `GetSittingAvatarsCount()` 0 and `GetSittingAvatars()` null (120-121),
// `ParentID` 0 (122) and `PhysicsActor` not null (123), the re-add 3417-3418
// makes — and three the pin's sit and stand tests assert beside it: `SitGround`
// (3340), `sitAnimation` (3431) and `Animator.CurrentMovementAnimation`
// (`ScenePresenceAnimator.cs` 53, set by 3433's `SetMovementAnimations("STAND")`).
//
// The compare is Rust against C# (D150):
// `crates/ferroan-scene/src/frame/tests/stand_pose_replay.rs` recomputes each
// row's pose from the row's own inputs through `crate::sit::stand_pose` and
// drives Ferroan's three stand routes over the same geometry. Nothing here runs
// Ferroan and no Ferroan round trip is a fixture.
//
// What the program does, and where each piece comes from:
//
// - The real path. `SceneHelpers.SetupScene()` builds a TestScene on BasicPhysics
//   (`SceneHelpers.cs` 331-343), `SceneHelpers.AddScenePresence` adds a presence
//   with a real `TestClient` (486-523) and `SceneHelpers.AddSceneObject` adds a
//   real part. The sit runs through `HandleAgentRequestSit` (3569-3605), the door
//   the pin's own tests use, so `m_pos`, `m_bodyRot`, `ParentID`, `ParentPart`
//   and `m_sitAvatarHeight` (3500-3501) are all written by the pin rather than
//   by this program. `PhysicsSit` (3510) answers the base `PhysicsScene`'s false
//   on BasicPhysics, so the engine fallback at 3513-3516 seats and the recorded
//   seat is the pin's own composition.
// - The inputs are read back, never echoed. `gabs` is
//   `part.ParentGroup.AbsolutePosition` (3362, `SceneObjectGroup.cs` 931-934),
//   `root` is `RootPart.RotationOffset` (3361), `part` is
//   `part.GetWorldPosition()` (3390, `SceneObjectPart.cs` 2747-2753), `partw` is
//   `part.GetWorldRotation()` (3392, 2760-2765), `soff` is `part.StandOffset`
//   (3368, 1470) and `seat`/`body` are the presence's own `m_pos` and
//   `m_bodyRot` as 3362 and 3364 read them. Every one is captured after the sit
//   and before the stand, which is when `StandUp` reads it.
// - `sit_h` is captured before the sit and `app_h` after. 3500-3501 samples
//   `PhysicsActor.Size.Z * 0.5` and 3519-3520 then takes the actor away, so the
//   sample cannot be read afterwards; the pin's own test preserves it for the
//   same reason (`ScenePresenceSitTests.cs` 111-112). `app_h` is
//   `Appearance.AvatarHeight`, which 3408 reads at stand time. The two are
//   different quantities and the two branches read different ones, which is the
//   point of carrying both.
// - The parts carry no physics actor. `SceneObjectPart.GroupPosition`'s getter
//   (`SceneObjectPart.cs` 873-883) overwrites the stored position with a held
//   actor's `Position` on a root, so a group positioned by this program would
//   read back wherever its actor happened to be and `gabs` — 3362's term — would
//   not be the figure the pose is computed from. Nulling the actors makes the
//   geometry the program set the geometry the stand reads, and nothing in the
//   sit path needs a part's actor: `PhysicsSit` answers the base scene's false
//   whatever the part holds.
// - Every case gets its own object UUIDs. `CreateSceneObject` builds the group
//   UUID from the tail it is handed (`SceneHelpers.cs` 720) and
//   `SceneGraph.AddSceneObject` refuses a group whose UUID the scene already
//   holds (458-463) without attaching it, so a shared tail leaves every later
//   linkset's parts with no LocalId at all and the sit refuses at 3574-3576 — a
//   row that reads as a refusal and is a setup fault.
// - The presence sits within the ten metres 3513 checks. `from` is the presence's
//   position before the sit and the group is placed at the same figure, so the
//   engine fallback's distance check passes for the root rows and for the child
//   rows, whose part sits a few metres off the root.
// - A rotated root and a pitched child are the two figures an identity would
//   leave free. 3362 turns the seat offset by the root's rotation and 3364-3365
//   compose the body's into the stand rotation, so with an identity root every
//   one of those answers the case's own figures and a host that skipped the
//   rotation would still match; the yaw root and the pitched child are the
//   conventions `fixtures/sit-pose` and `fixtures/physics-sit` already carry.

using System.Globalization;
using System.Text;

using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.StandPoseOracle;

internal static class Program
{
    /// One recorded case. Every field is named rather than positional: all but
    /// the name are booleans, a route and a height, and a positional list of
    /// those reads as a row of ones and zeros.
    private sealed class Case
    {
        public required string Name { get; init; }

        /// `HandleAgentRequestSit`, the seated route, or `HandleAgentSitOnGround`
        /// (3943-3957), which seats nothing on an object.
        public int Route { get; init; } = ROUTE_REQUEST;

        /// A two-part linkset, seated on `Parts[1]`.
        public bool Child { get; init; }

        /// The child carries the 90° pitch and the `0.5 0 0` offset the
        /// `physics-sit` rows carry, so its world position and world rotation —
        /// 3390 and 3392's terms — differ from the root's.
        public bool PitchedChild { get; init; }

        /// The part carries a sit target, so the sit takes 3503-3507's explicit
        /// branch and `m_pos` is the target's offset rather than the engine
        /// fallback's.
        public bool SitTarget { get; init; }

        /// The part carries a non-zero `StandOffset` (3368), which picks 3390's
        /// branch over 3386's.
        public bool StandOffset { get; init; }

        /// The group root carries a 90° yaw, so 3362's turn and 3373-3385's
        /// normalisation both have work to do.
        public bool YawRoot { get; init; }

        /// The seat moves under the avatar between the sit and the stand, so
        /// 3362's `ParentGroup.AbsolutePosition` is a figure the sit never saw
        /// and `m_pos` — the seat offset — is not. A host that cached the group's
        /// position at the sit would answer the pre-move figure here.
        public bool Moved { get; init; }

        /// A non-default appearance height, set after arrival so the actor's box
        /// — which 3500-3501 samples — keeps the default and `sit_h` and `app_h`
        /// disagree. 3409's `0.5 * AvatarHeight + 0.1` and 3386's
        /// `m_sitAvatarHeight * 0.5 + 0.1` then answer different figures.
        public float Height { get; init; }
    }

    /// `HandleAgentRequestSit` (3569-3605): the seated route, then `StandUp()`.
    private const int ROUTE_REQUEST = 1;
    /// `HandleAgentSitOnGround` (3943-3957): the ground sit, then `StandUp()`.
    private const int ROUTE_GROUND = 2;

    private static readonly Case[] Cases =
    [
        // The pin's own `TestSitAndStandWithNoSitTarget` (100-124): a root, no
        // sit target, identity rotations, and the zero-`StandOffset` branch at
        // 3373-3386.
        new() { Name = "stand-no-target-root" },
        // The pin's own `TestSitAndStandWithNoSitTargetChildPrim` (127-152): the
        // same over `Parts[1]` at `OffsetPosition` (2, 3, 4), so 3362's turn is
        // over a group whose seated part is not the root.
        new() { Name = "stand-no-target-child", Child = true },
        // 3503-3507's explicit branch, so `m_pos` is the sit target's offset and
        // the stand still takes 3386's — the two are independent, and a host
        // that read the sit target's offset as the stand offset would land here.
        new() { Name = "stand-sit-target-root", SitTarget = true },
        // 3390-3411's branch on a root: the part's own world position and world
        // rotation, which for a root are the group's, so only 3408-3411's height
        // term is new.
        new() { Name = "stand-offset-root", StandOffset = true },
        // The same branch over a pitched child, whose world position and world
        // rotation differ from the root's — the one row where 3390 and 3392 read
        // figures an identity child would leave free.
        new() { Name = "stand-offset-child", Child = true, PitchedChild = true, StandOffset = true },
        // 3361-3365 over a yawed root: the seat offset turns, the body rotation
        // composes, and 3373-3385 normalises a yaw that is not the identity.
        new() { Name = "stand-rotated-root", YawRoot = true },
        // 3408-3411's height term against a non-default appearance, over the
        // branch that reads it. The stand offset is what puts the row there: with
        // it zero the pose takes 3386 and `app_h` is never read, which is what a
        // first pass of this grid recorded — two rows whose pose columns were
        // identical and whose only difference was the height nothing read.
        new() { Name = "stand-offset-tall", SitTarget = true, StandOffset = true, Height = 2.4f },
        // The seat moves under the avatar after the sit: the group's absolute
        // position 3362 sums is the moved one and `m_pos` is the offset the sit
        // wrote, so a pose computed from a cached group position answers the
        // pre-move figure.
        new() { Name = "stand-moved-root", Moved = true },
        // 3338's `satOnObject` false: the pin's own
        // `TestSitAndStandOnGround` (217-235), where 3344-3415 does not run and
        // the pose is whatever the presence had. The columns still record it, so
        // a host that computed a pose here would show up as a changed `m_pos`.
        new() { Name = "stand-ground", Route = ROUTE_GROUND },
    ];

    private static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine(
                "usage: StandPoseOracle generate|verify <directory> --revision <40 hex>");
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
            Publish(Path.Combine(directory, "stand.txt"), text, args[0]);
            Console.Out.Write(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static string Capture(string revision)
    {
        StringBuilder body = new();
        body.Append("# The stand pose's evidence: `ScenePresence.StandUp` (3334-3436) over a real\n");
        body.Append("# TestScene presence seated on a real part at Pin10, with every figure the pose is\n");
        body.Append("# computed from and the seven observables the pin's own sit/stand tests answer.\n");
        body.Append("# Regenerate with `cargo xtask stand-pose generate`; verify with `cargo xtask stand-pose verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append(
            "# columns: name sit_route child sit_target from_x from_y from_z gabs_x gabs_y gabs_z root_x root_y root_z root_w seat_x seat_y seat_z body_x body_y body_z body_w part_x part_y part_z partw_x partw_y partw_z partw_w soff_x soff_y soff_z sit_h app_h pose_x pose_y pose_z posew_x posew_y posew_z posew_w parent_zero sit_ground actor sitting target_zero sit_anim move_anim\n");
        body.Append(
            "# `sit_route` 1 is `HandleAgentRequestSit` (3569-3605) seating on the part and 2 is\n");
        body.Append(
            "# `HandleAgentSitOnGround` (3943-3957) seating nothing; every row then calls `StandUp()`.\n");
        body.Append(
            "# The input columns are what `StandUp` reads, captured after the sit and before the stand:\n");
        body.Append(
            "# `from` the presence's position before the sit (3493-3497's range check, 3513's ten metres),\n");
        body.Append(
            "# `gabs` `part.ParentGroup.AbsolutePosition` (3362), `root` `RootPart.RotationOffset` (3361),\n");
        body.Append(
            "# `seat` and `body` the presence's `m_pos` and `m_bodyRot` (3362, 3364), `part` and `partw`\n");
        body.Append(
            "# `part.GetWorldPosition()` and `GetWorldRotation()` (3390, 3392), `soff` `part.StandOffset`\n");
        body.Append(
            "# (3368). `sit_h` and `app_h` are the two heights the branches read: `sit_h` is\n");
        body.Append(
            "# `PhysicsActor.Size.Z * 0.5`, what 3500-3501 samples and 3386 lifts by, captured before the\n");
        body.Append(
            "# sit because 3519-3520 takes the actor away — the pin's own test preserves it for the same\n");
        body.Append(
            "# reason (`ScenePresenceSitTests.cs` 111-112) — and `app_h` is `Appearance.AvatarHeight`,\n");
        body.Append(
            "# which 3408 reads at stand time and 3409 lifts by. They are different quantities and\n");
        body.Append(
            "# never equal: the box is the appearance height plus 0.2 (`AvatarAppearance.AvatarBoxSize`,\n");
        body.Append(
            "# 5550-5553), so at the 1.9 default they answer 1.05 and 1.9. Different branches read\n");
        body.Append(
            "# them — 3369's test is on `soff`, not on the sit target, so the zero-`StandOffset` branch\n");
        body.Append(
            "# lifts by `sit_h * 0.5 + 0.1` at 3386 and the stand-offset branch by `app_h * 0.5 + 0.1`\n");
        body.Append(
            "# at 3409 — and the two default-height rows on opposite branches, 0.625 against 1.05, are\n");
        body.Append(
            "# what tells a host reading the wrong one apart. `stand-offset-tall` is the only row whose\n");
        body.Append(
            "# height was set after arrival, 2.4, and `SetSize` (488-514) does not rebuild a held\n");
        body.Append(
            "# actor's box, so it is the only row where the two columns disagree about the avatar's\n");
        body.Append(
            "# size and the lift is the appearance's, 1.3, where a host that had read the box, or one\n");
        body.Append(
            "# that had hard-coded the default's 1.05, answers 0.625.\n");
        body.Append(
            "# `pose` and `posew` are the stand's answer: `m_pos` (3414) and `m_bodyRot` (3365), read\n");
        body.Append(
            "# back as `OffsetPosition` (856-858) and `Rotation` (951-956). 3392 reassigns the local\n");
        body.Append(
            "# `standRotation` and never re-writes the field 3365 wrote, so `posew` is\n");
        body.Append(
            "# `root * body` on every row including the part's-rotation rows, and `partw` turns only\n");
        body.Append(
            "# `soff` at 3406.\n");
        body.Append(
            "# The last seven are the stand's observables: `parent_zero` `ParentID == 0` (3358),\n");
        body.Append(
            "# `sit_ground` `SitGround` (3340), `actor` `PhysicsActor != null` — the re-add 3417-3418\n");
        body.Append(
            "# makes and the pin's test asserts at 123 — `sitting` `part.GetSittingAvatarsCount()`\n");
        body.Append(
            "# (3423), `target_zero` `part.SitTargetAvatar.IsZero()` (5896-5897), `sit_anim`\n");
        body.Append(
            "# `sitAnimation` (3431) and `move_anim` `Animator.CurrentMovementAnimation`\n");
        body.Append(
            "# (`ScenePresenceAnimator.cs` 53, set by 3433's `SetMovementAnimations(\"STAND\")`, 605-612).\n");
        body.Append(
            "# `stand-ground` is 3338's `satOnObject` false: 3344-3415 does not run, so its `pose` and\n");
        body.Append(
            "# `posew` are the presence's own figures carried through untouched and its `actor` is the\n");
        body.Append(
            "# one 3417-3418 gives back. The pin's `TestSitAndStandOnGround` (217-235) asserts exactly\n");
        body.Append(
            "# that pair.\n");
        body.Append(
            "# `stand-moved-root` moves the seat between the sit and the stand, so its `gabs` is the\n");
        body.Append(
            "# moved group and its `seat` is the offset the sit wrote: 3362 sums the two, and a host\n");
        body.Append(
            "# that cached the group's position at the sit answers the pre-move figure.\n");
        body.Append(
            "# The parts carry no physics actor: `SceneObjectPart.GroupPosition`'s getter\n");
        body.Append(
            "# (`SceneObjectPart.cs` 873-883) overwrites a stored root position with a held actor's,\n");
        body.Append(
            "# which would make `gabs` — 3362's term — a figure this program never set.\n");

        var helpers = new SceneHelpers();
        TestScene scene = helpers.SetupScene();
        for (int index = 0; index < Cases.Length; index++)
        {
            body.Append(RunCase(scene, Cases[index], index));
            body.Append('\n');
        }
        return body.ToString();
    }

    private static string RunCase(TestScene scene, Case c, int index)
    {
        // A presence per case, so a seat one case leaves cannot reach the next.
        ScenePresence sp = SceneHelpers.AddScenePresence(
            scene, TestHelpers.ParseTail(0x100 + index));

        // A distinct UUID tail per case, for the reason the header gives. The
        // stride of four leaves room for the parts `CreateSceneObject` numbers
        // after the root.
        SceneObjectGroup group = c.Child
            ? SceneHelpers.AddSceneObject(scene, 2, sp.UUID, "stand-pose", 0x1990 + index * 4)
            : SceneHelpers.AddSceneObject(scene);
        SceneObjectPart root = group.RootPart;
        SceneObjectPart part = c.Child ? group.Parts[1] : root;

        // No part actors, so the stored geometry is the geometry 3362 reads.
        root.PhysActor = null;
        if (c.Child)
        {
            part.PhysActor = null;
        }

        root.GroupPosition = new Vector3(128.0f, 128.0f, 25.0f);
        root.RotationOffset = c.YawRoot
            ? Quaternion.CreateFromAxisAngle(new Vector3(0.0f, 0.0f, 1.0f), (float)(Math.PI / 2.0))
            : Quaternion.Identity;
        if (c.Child)
        {
            if (c.PitchedChild)
            {
                // The convention `fixtures/physics-sit` carries: a 90° pitch about
                // x and a `0.5 0 0` offset, so 3390 and 3392 answer figures the
                // root's do not.
                part.RotationOffset = Quaternion.CreateFromAxisAngle(
                    new Vector3(1.0f, 0.0f, 0.0f),
                    (float)(Math.PI / 2.0));
                part.OffsetPosition = new Vector3(0.5f, 0.0f, 0.0f);
            }
            else
            {
                // The pin's own child test (`ScenePresenceSitTests.cs` 136-137):
                // an identity child at (2, 3, 4).
                part.OffsetPosition = new Vector3(2.0f, 3.0f, 4.0f);
            }
        }
        if (c.StandOffset)
        {
            part.StandOffset = new Vector3(0.2f, -0.1f, 0.05f);
        }
        if (c.SitTarget)
        {
            // `SetSitTarget` (211-215) sets the state, the offset and the rotation
            // together, which is how 3503's `IsSitTargetSet` and 3505-3506's two
            // reads agree.
            part.SetSitTarget(true, new Vector3(0.0f, 0.0f, 0.5f), Quaternion.Identity);
        }
        part.SitActiveRange = 0.0f;
        if (c.Height > 0.0f)
        {
            sp.Appearance.SetSize(new Vector3(0.45f, 0.6f, c.Height));
        }

        // The presence inside the ten metres 3513 checks, at the group's own
        // position so the distance is zero for a root and a few metres for a
        // child.
        sp.AbsolutePosition = new Vector3(128.0f, 128.0f, 25.0f);
        Vector3 from = sp.AbsolutePosition;
        // 3500-3501's sample, read before 3519-3520 takes the actor away.
        float sitHeight = sp.PhysicsActor != null ? sp.PhysicsActor.Size.Z * 0.5f : 0.0f;

        switch (c.Route)
        {
            case ROUTE_GROUND:
                sp.HandleAgentSitOnGround();
                break;
            default:
                sp.HandleAgentRequestSit(sp.ControllingClient, sp.UUID, part.UUID, Vector3.Zero);
                break;
        }

        // The seat moves under the avatar, after the sit wrote `m_pos` and before
        // the stand reads the group. The parts carry no actor, so this writes the
        // stored position 3362 and `SceneObjectGroup.AbsolutePosition` (931-934)
        // read rather than an actor's.
        if (c.Moved)
        {
            root.GroupPosition = new Vector3(131.0f, 125.0f, 27.5f);
        }

        // The inputs the stand reads, after the sit wrote them.
        float appearanceHeight = sp.Appearance != null ? sp.Appearance.AvatarHeight : 0.0f;
        Vector3 groupAbsolute = part.ParentGroup.AbsolutePosition;
        Quaternion rootRotation = group.RootPart.RotationOffset;
        Vector3 seatOffset = sp.OffsetPosition;
        Quaternion bodyRotation = sp.Rotation;
        Vector3 partPosition = part.GetWorldPosition();
        Quaternion partRotation = part.GetWorldRotation();
        Vector3 standOffset = part.StandOffset;

        sp.StandUp();

        // The readback: every figure off the pin's objects, never echoed.
        Vector3 pose = sp.OffsetPosition;
        Quaternion poseRotation = sp.Rotation;
        bool parentZero = sp.ParentID == 0;
        bool sitGround = sp.SitGround;
        bool actor = sp.PhysicsActor != null;
        int sitting = part.GetSittingAvatarsCount();
        bool targetZero = part.SitTargetAvatar.IsZero();
        string sitAnimation = sp.sitAnimation;
        string movementAnimation = sp.Animator.CurrentMovementAnimation;

        StringBuilder line = new();
        line.Append(c.Name).Append(' ');
        line.Append(c.Route).Append(' ');
        line.Append(c.Child ? 1 : 0).Append(' ');
        line.Append(c.SitTarget ? 1 : 0).Append(' ');
        AppendVector(line, from);
        AppendVector(line, groupAbsolute);
        AppendQuaternion(line, rootRotation);
        AppendVector(line, seatOffset);
        AppendQuaternion(line, bodyRotation);
        AppendVector(line, partPosition);
        AppendQuaternion(line, partRotation);
        AppendVector(line, standOffset);
        AppendFloat(line, sitHeight);
        line.Append(' ');
        AppendFloat(line, appearanceHeight);
        line.Append(' ');
        AppendVector(line, pose);
        AppendQuaternion(line, poseRotation);
        line.Append(parentZero ? 1 : 0).Append(' ');
        line.Append(sitGround ? 1 : 0).Append(' ');
        line.Append(actor ? 1 : 0).Append(' ');
        line.Append(sitting).Append(' ');
        line.Append(targetZero ? 1 : 0).Append(' ');
        line.Append(sitAnimation.Replace(' ', '_')).Append(' ');
        line.Append(movementAnimation.Replace(' ', '_'));
        return line.ToString();
    }

    private static void AppendVector(StringBuilder line, Vector3 value)
    {
        AppendFloat(line, value.X);
        line.Append(' ');
        AppendFloat(line, value.Y);
        line.Append(' ');
        AppendFloat(line, value.Z);
        line.Append(' ');
    }

    private static void AppendQuaternion(StringBuilder line, Quaternion value)
    {
        AppendFloat(line, value.X);
        line.Append(' ');
        AppendFloat(line, value.Y);
        line.Append(' ');
        AppendFloat(line, value.Z);
        line.Append(' ');
        AppendFloat(line, value.W);
        line.Append(' ');
    }

    private static void AppendFloat(StringBuilder line, float value) =>
        line.Append(value.ToString("R", CultureInfo.InvariantCulture));

    private static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }
        if (!File.Exists(path))
        {
            throw new InvalidOperationException("missing " + path);
        }
        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
        {
            throw new InvalidOperationException(path + " does not match this pin");
        }
    }
}