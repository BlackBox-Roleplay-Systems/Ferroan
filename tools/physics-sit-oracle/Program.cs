// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q199a (P3.79a): the physics sit host's evidence. This program runs the pin's
// own `ScenePresence.PhysicsSit` (3673-3701) and `ScenePresence.PhysicsSitResponse`
// (3716-3793) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` over a real
// TestScene presence and a real part, and records what the pin wrote: the three
// alerts' `Util.StringToBytes256` bytes, the seat offset (`m_pos`, 3776), the
// rotation (`m_bodyRot`, 3775), the seated `AbsolutePosition` the getter derives
// (786-822), `sitAnimation` (3785-3788), `ParentID` (3750), the sitting-avatar
// count (`AddSittingAvatar`, 3747) and `PhysicsActor` — the observables the
// pin's own `TestSitAndStandWithNoSitTarget`
// (`Tests/OpenSim.Region.Framework.Tests/Scenes/Tests/ScenePresenceSitTests.cs`
// 100-124) answers.
//
// The compare is Rust against C# (D150): `crates/ferroan-scene/src/frame/tests/
// physics_sit_replay.rs` drives Ferroan's own host and compares against these
// rows. Nothing here runs Ferroan and no Ferroan round trip is a fixture.
//
// What the program does, and where each piece comes from:
//
// - The real path. `SceneHelpers.SetupScene()` builds a TestScene on BasicPhysics
//   (`SceneHelpers.cs` 331-343), `SceneHelpers.AddScenePresence` adds a presence
//   with a real `TestClient` (520-522) and `SceneHelpers.AddSceneObject` adds a
//   real part. `PhysicsSitResponse` is called directly with the status the sit
//   ray answers, which is the seam the row names: the Jolt module's `Sit` is
//   pinned by `fixtures/jolt-record/sit-ray.txt` and P3.25, and core's half of
//   the exchange is what this records.
// - The alerts are captured, not typed. `TestClient` overrides both senders and
//   raises `OnReceivedAlertMessage` / `OnReceivedAgentAlertMessage` with the
//   caller's text (`Mock/TestClient.cs` 70-71, 916-924), so the event that fired
//   names the packet the real sender writes — the `AlertMessagePacket` of 3188
//   or the `AgentAlertMessagePacket` of 3239 — and the bytes are the pin's own
//   serializer over the captured text: `Util.StringToBytes256`
//   (`Util.cs` 2880-2883). The agent-alert sender prepends its "/" before that
//   same builder (3236-3237), which the override never reaches, so that row's
//   byte column is one byte short of the wire field and the header says so; the
//   rule that adds it is pinned by `fixtures/alert-bytes` and is not restated
//   here. The two alerts the row names differ by the leading space — which the
//   bytes carry — and by the packet, which the column names.
// - Every case gets its own object UUIDs. `CreateSceneObject` builds the group
//   UUID from the tail it is handed (`SceneHelpers.cs` 720) and
//   `SceneGraph.AddSceneObject` refuses a group whose UUID the scene already
//   holds (458-463) without attaching it, so a tail shared between cases leaves
//   every later linkset's parts with no LocalId at all and
//   `PhysicsSitResponse` takes its null-part return (3727-3729) — a row that
//   reads as a refusal and is a setup fault.
// - The no-actor branch needs a child. `PhysicsShapeType`'s setter replaces a
//   `none` value with the default on a root (1943-1944), so the refusal case
//   takes a linkset child, sets it to `PhysShapeType.none` (`ExtraPhysicsData.cs`
//   30-37) and clears its `PhysActor`, which is the state 3681-3685 reads.
// - The child cases carry a rotation. 3757-3759 compose the child's own
//   `RotationOffset` into the orientation and turn the seat offset by it before
//   the root's, so with an identity child every one of those answers the
//   callback's own figures and a host that skipped the child's half would still
//   match. The 90° pitch is the one `fixtures/sit-pose` carries, so the
//   convention is one that grid proved rather than a new one.
// - Read-back inputs. Every figure is read off the pin's objects after the call,
//   never echoed from the case: the seat offset is `sp.OffsetPosition`, the
//   rotation `sp.Rotation`, the world position `sp.AbsolutePosition` (the seated
//   getter), the parent `sp.ParentID`, the occupancy
//   `part.GetSittingAvatarsCount()`, and the two actors `sp.PhysicsActor` (3738)
//   and `part.PhysActor` (3681).

using System.Globalization;
using System.Text;

using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.PhysicsSitOracle;

internal static class Program
{
    /// One recorded case.
    private sealed record Case(
        string Name,
        int Kind,
        int Status,
        bool Child,
        bool ShapeNone,
        bool NoActor,
        bool ScriptedSitOnly);

    /// `PhysicsSitResponse` called directly, the seam the row names.
    private const int KIND_RESPONSE = 1;
    /// `PhysicsSit` called on a part, the refusal branch.
    private const int KIND_PHYSICS_SIT = 2;
    /// `HandleAgentRequestSit` on a scripted-sit-only part, the other refusal.
    private const int KIND_REQUEST = 3;

    private static readonly Case[] Cases =
    [
        // The four statuses `JoltSitAvatar` answers (`JoltSitAvatar.cs` 39-44),
        // over a root part.
        new("response-ignore-root", KIND_RESPONSE, -1, false, false, false, false),
        new("response-no-surface-root", KIND_RESPONSE, 0, false, false, false, false),
        new("response-seated-root", KIND_RESPONSE, 1, false, false, false, false),
        new("response-wide-top-root", KIND_RESPONSE, 3, false, false, false, false),
        // The same four over a linkset child, which composes its own rotation
        // and offset before the root's (3760-3778). The child carries a 90°
        // pitch and a 0.5 0 0 offset, so both halves of that composition have
        // an answer an identity child would leave free.
        new("response-ignore-child", KIND_RESPONSE, -1, true, false, false, false),
        new("response-no-surface-child", KIND_RESPONSE, 0, true, false, false, false),
        new("response-seated-child", KIND_RESPONSE, 1, true, false, false, false),
        new("response-wide-top-child", KIND_RESPONSE, 3, true, false, false, false),
        // 3727-3729: the part the callback names is gone.
        new("response-seat-gone", KIND_RESPONSE, 1, false, false, false, false),
        // 3681-3685: the viewer route's missing refusal, a `none` child with no
        // actor. The alert is the leading-space one on the modal packet.
        new("physics-sit-none-shape-no-actor", KIND_PHYSICS_SIT, 0, true, true, true, false),
        // 3686-3690: the same call on a `none` part that still has an actor is
        // the dispatch's, and on a non-`none` part with no actor it answers false
        // and the direct path seats.
        new("physics-sit-prim-shape-no-actor", KIND_PHYSICS_SIT, 0, true, false, true, false),
        // 3581: the other refusal, the same words with no leading space on the
        // non-modal agent-alert packet.
        new("request-scripted-sit-only", KIND_REQUEST, 0, false, false, false, true),
    ];

    private static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine(
                "usage: PhysicsSitOracle generate|verify <directory> --revision <40 hex>");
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
            Publish(Path.Combine(directory, "responses.txt"), text, args[0]);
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
        body.Append(
            "# The physics sit host's evidence: `ScenePresence.PhysicsSit` (3673-3701) and\n");
        body.Append(
            "# `PhysicsSitResponse` (3716-3793) over a real TestScene presence at Pin10, with\n");
        body.Append(
            "# the four alert rows' `Util.StringToBytes256` bytes — two distinct texts, which the row's two\n");
        body.Append(
            "# alerts are — and the composition's readback.\n");
        body.Append(
            "# Regenerate with `cargo xtask physics-sit generate`; verify with `cargo xtask physics-sit verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append(
            "# columns: name kind status child shape_none no_actor returned seated pos_x pos_y pos_z rot_x rot_y rot_z rot_w world_x world_y world_z parented sitting presence_actor part_actor sit_animation alert_count alert_packet alert_text_bytes\n");
        body.Append(
            "# kind 1 is `PhysicsSitResponse(status, part.LocalId, offset, orientation)` called directly, 2 is\n");
        body.Append(
            "# `PhysicsSit(part, Vector3.Zero)` and 3 is `HandleAgentRequestSit`. `returned` is the bool 2\n");
        body.Append(
            "# answers and 0 for the two void calls. `seated` is `sp.ParentPart != null` after the call.\n");
        body.Append(
            "# `parented` is whether `sp.ParentID` is the seat part's own LocalId, 3750's assignment, which\n");
        body.Append(
            "# is as far as a recording can go: `Scene` allocates LocalIds from a random start\n");
        body.Append(
            "# (`Scene.cs` 870), so the number itself differs on every run and `verify` could never match it.\n");
        body.Append(
            "# The `child` rows carry a 90° pitch on the part's `RotationOffset` and `0.5 0 0` on its\n");
        body.Append(
            "# `OffsetPosition`, and the root an identity. That is what 3757-3759 compose: the seat\n");
        body.Append(
            "# offset `0 0 0.5` turned by a +90° pitch about x lands on −y, plus the part's own puts\n");
        body.Append(
            "# `0.5` back on x, and `m_bodyRot` (3775) is the pitch rather than the callback's\n");
        body.Append(
            "# identity. An identity child would answer the callback's own figures for every one of\n");
        body.Append(
            "# those, so a host that skipped the child's half would still match. The pin's y and z\n");
        body.Append(
            "# carry that rotation's float noise, so a reader compares them by direction and the\n");
        body.Append(
            "# consuming test equalles them against the packet and the presence, not against decimals.\n");
        body.Append(
            "# `sitting` is `part.GetSittingAvatarsCount()`. The two actor columns are different objects and\n");
        body.Append(
            "# both matter: `presence_actor` is `sp.PhysicsActor != null`, what 3738's\n");
        body.Append(
            "# `RemoveFromPhysicalScene` takes away, and `part_actor` is `part.PhysActor != null`, the part's\n");
        body.Append(
            "# own actor 3681 reads and the `no_actor` flag clears. `sit_animation` is `sp.sitAnimation` (292).\n");
        body.Append(
            "# `alert_packet` is `AlertMessage` for `SendAlertMessage`'s `AlertMessagePacket`\n");
        body.Append(
            "# (`LLClientView.cs` 3186-3192) or `AgentAlertMessage` for `SendAgentAlertMessage`'s\n");
        body.Append(
            "# `AgentAlertMessagePacket` (3232-3243), whichever sender raised the event.\n");
        body.Append(
            "# `alert_text_bytes` is `Util.StringToBytes256` (`Util.cs` 2880-2883) of the text the sit code\n");
        body.Append(
            "# handed that sender, which is what the capture holds: `TestClient` overrides both senders and\n");
        body.Append(
            "# raises the event with the caller's text (`Mock/TestClient.cs` 916-924). That is the wire field\n");
        body.Append(
            "# for the modal alert, whose sender adds nothing (3189), and one byte short for the agent alert,\n");
        body.Append(
            "# whose sender prepends its \"/\" before the same builder (3236-3237); the rule that adds it is\n");
        body.Append(
            "# pinned by `fixtures/alert-bytes`, not restated here. `-` marks an absent column.\n");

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
        TestClient client = (TestClient)sp.ControllingClient;
        // The packet each alert rode is named by the event that carried it and
        // not inferred from the modal flag: `SendAlertMessage` raises the first
        // and writes the `AlertMessagePacket` (3188), `SendAgentAlertMessage`
        // the second and writes the `AgentAlertMessagePacket` (3239).
        List<(string Text, string Packet)> alerts = [];
        client.OnReceivedAlertMessage += message => alerts.Add((message, "AlertMessage"));
        client.OnReceivedAgentAlertMessage +=
            (message, _) => alerts.Add((message, "AgentAlertMessage"));

        // A distinct UUID tail per case. `CreateSceneObject` builds the group UUID
        // from it (`SceneHelpers.cs` 720), and `SceneGraph.AddSceneObject` refuses a
        // group whose UUID the scene already holds (458-463) without attaching it, so
        // a shared tail leaves every later linkset's parts with no LocalId at all and
        // `PhysicsSitResponse` takes its null-part return (3727-3729). The stride of
        // four leaves room for the parts `CreateSceneObject` numbers after the root.
        SceneObjectGroup group = c.Child
            ? SceneHelpers.AddSceneObject(scene, 2, sp.UUID, "physics-sit", 0x1990 + index * 4)
            : SceneHelpers.AddSceneObject(scene);
        SceneObjectPart root = group.RootPart;
        SceneObjectPart part = c.Child ? group.Parts[1] : root;
        root.GroupPosition = new Vector3(128.0f, 128.0f, 25.0f);
        root.RotationOffset = Quaternion.Identity;
        if (c.Child)
        {
            // A real rotation rather than the identity. `PhysicsSitResponse`
            // composes the child's own into the orientation before the root's
            // (3757) and turns the seat offset by it (3758), and with an
            // identity here both terms are free: the composed orientation is
            // the callback's and the turned offset is the callback's again, so
            // a host that skipped the child's half would record the same row.
            // The 90° pitch is the one the `sit-pose` grid carries, so this is
            // the convention that grid already proved rather than a new one.
            part.RotationOffset = Quaternion.CreateFromAxisAngle(
                new Vector3(1.0f, 0.0f, 0.0f),
                (float)(Math.PI / 2.0));
            part.OffsetPosition = new Vector3(0.5f, 0.0f, 0.0f);
        }
        part.SitActiveRange = 0.0f;

        // The state the branch under test reads. A `none` shape only sticks on a
        // child: the setter replaces it with the default on a root (1943-1944).
        if (c.ShapeNone)
        {
            part.PhysicsShapeType = (byte)PhysShapeType.none;
        }

        bool returned = false;
        switch (c.Kind)
        {
            case KIND_RESPONSE:
                // The callback core passes `JoltScene.SitAvatar` (2481-2490), called
                // with the seat offset and orientation `JoltSitAvatar` answers.
                sp.PhysicsSitResponse(
                    c.Status,
                    c.Name == "response-seat-gone" ? part.LocalId + 1000 : part.LocalId,
                    new Vector3(0.0f, 0.0f, 0.5f),
                    Quaternion.Identity);
                break;
            case KIND_PHYSICS_SIT:
                if (c.NoActor)
                {
                    part.PhysActor = null;
                }

                returned = sp.PhysicsSit(part, Vector3.Zero);
                break;
            case KIND_REQUEST:
                part.ScriptedSitOnly = true;
                sp.HandleAgentRequestSit(sp.ControllingClient, sp.UUID, part.UUID, Vector3.Zero);
                break;
        }

        // The readback: every figure off the pin's objects, never echoed.
        Vector3 offset = sp.OffsetPosition;
        Quaternion rotation = sp.Rotation;
        Vector3 world = sp.AbsolutePosition;
        bool seated = sp.ParentPart != null;
        // 3750's `ParentID = part.LocalId`, recorded as a relation and not as the
        // number: `Scene` allocates LocalIds from a random start (`Scene.cs` 870),
        // so the value differs on every run and could never be a fixture.
        bool parented = sp.ParentID == part.LocalId;
        int sitting = part.GetSittingAvatarsCount();
        // The two actors are different objects: the presence's, which 3738 takes
        // away, and the part's, which 3681 reads and `no_actor` clears.
        bool presence_actor = sp.PhysicsActor != null;
        bool part_actor = part.PhysActor != null;
        string animation = sp.sitAnimation;

        StringBuilder line = new();
        line.Append(c.Name).Append(' ');
        line.Append(c.Kind).Append(' ');
        line.Append(c.Status).Append(' ');
        line.Append(c.Child ? 1 : 0).Append(' ');
        line.Append(c.ShapeNone ? 1 : 0).Append(' ');
        line.Append(c.NoActor ? 1 : 0).Append(' ');
        line.Append(returned ? 1 : 0).Append(' ');
        line.Append(seated ? 1 : 0).Append(' ');
        AppendVector(line, offset);
        AppendQuaternion(line, rotation);
        AppendVector(line, world);
        line.Append(parented ? 1 : 0).Append(' ');
        line.Append(sitting).Append(' ');
        line.Append(presence_actor ? 1 : 0).Append(' ');
        line.Append(part_actor ? 1 : 0).Append(' ');
        line.Append(animation.Replace(' ', '_')).Append(' ');
        line.Append(alerts.Count).Append(' ');
        if (alerts.Count == 0)
        {
            line.Append("-").Append(' ').Append("-");
        }
        else
        {
            // A case raises one alert, so the first is the one the branch wrote.
            line.Append(alerts[0].Packet).Append(' ');
            line.Append(Hex(Util.StringToBytes256(alerts[0].Text)));
        }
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

    private static string Hex(byte[] bytes)
    {
        StringBuilder text = new(bytes.Length * 2);
        foreach (byte b in bytes)
        {
            text.Append(b.ToString("x2", CultureInfo.InvariantCulture));
        }
        return text.ToString();
    }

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