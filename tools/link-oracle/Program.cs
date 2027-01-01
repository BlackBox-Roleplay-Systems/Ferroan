// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q71 (P2.8c): link, unlink and duplicate observations from the pinned scene
// graph. The row names these C# sites; every case here drives the pin's own
// public entry points on a real scene with two real client circuits, then
// records the group and part state and what each client was queued.
//
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (3655-3745: DelinkObjects, LinkObjects, the duplicate tail)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (226 m_linksetCapacity, 3876 DuplicateObject)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (1940 LinkObjects, 2023 DelinkObjects, 2188 DuplicateObject)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (3398 Copy, 4007 Update, 4047-4124 the group schedules, 4257 LinkToGroup,
//      4277 LinkPartsToGroup with the capacity gate at 4290, 4554 DelinkFromGroup)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (2083 ClearUpdateSchedule, 2747/2760 the world transforms, 3398-3437 the
//      part schedules with the client-count gate)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (251 CanRezObject, 426 CanDuplicateObject, 1049 CanLinkObject,
//      1063 CanDelinkObject)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (142 Initialise, 933 GetObjectPermissions, 1237 CanDuplicateObject,
//      1789 CanRezObject, 2235 CanLinkObject, 2250 CanDelinkObject)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (3186 SendAlertMessage, 6202 SendObjectPropertiesReply, 12895 OutPacket)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// The row cites Scene.DuplicateObject at 3778; at this pin it is at 3876.
//
// What the recording holds, per case:
//   before  every pre-existing part's crc, update word and flags, so the
//           fixture says what the operation changed.
//   scene   every group in the region after the operation, in link order, with
//           each part's identity, ownership, sale, relative and world
//           transforms, numbering, crc, word, flags, rezzed date and
//           linkset data.
//   wire    what each of the two clients was left holding after one pump of
//           the scene's update path: the queued entity updates (local id and
//           flags), the queued object-properties replies, and the packets the
//           OutPacket path recorded (alerts with their text, kills with their
//           local ids).
//   threw   the exception type and message when the pin throws.
//
// The pump is deterministic here because nothing runs in the background:
// ClientStackHelpers.AddUdpServer never calls Start(), so the outbound packet
// handler thread does not exist, and SceneHelpers.SetupScene never starts the
// scene heartbeat. SceneObjectGroup.Update() is therefore called by hand, once
// per group, after the state is recorded (the pump clears the update words).

using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
using Mask = OpenSim.Framework.PermissionMask;

namespace Ferroan.LinkOracle;

/// <summary>
/// Observations of Scene.LinkObjects, Scene.DelinkObjects and
/// Scene.DuplicateObject at the pinned revision.
/// </summary>
public static class Program
{
    static readonly UUID RegionId = new("71000000-0000-4000-8000-000000000002");
    static readonly UUID OwnerId = new("71000000-0000-4000-8000-0000000000aa");
    static readonly UUID OwnerSession = new("71000000-0000-4000-8000-0000000000bb");
    static readonly UUID StrangerId = new("71000000-0000-4000-8000-0000000000ca");
    static readonly UUID StrangerSession = new("71000000-0000-4000-8000-0000000000cb");

    /// <summary>The group a deeded fixture part belongs to and is owned by.</summary>
    static readonly UUID DeedId = new("71000000-0000-4000-8000-0000000000d1");

    /// <summary>A third agent and a group it owns, for the foreign-owner link case.</summary>
    static readonly UUID ThirdId = new("71000000-0000-4000-8000-0000000000da");
    static readonly UUID GroupG = new("71000000-0000-4000-8000-0000000000e1");

    /// <summary>Fixture ownership dates every part starts with.</summary>
    static readonly UUID FixtureLastOwner = new("71000000-0000-4000-8000-000000000011");
    static readonly UUID FixtureRezzer = new("71000000-0000-4000-8000-000000000022");
    static readonly DateTime FixtureRezzed = new(2024, 1, 2, 3, 4, 5, DateTimeKind.Utc);
    const int FixtureCreationDate = 1700000000;

    /// <summary>
    /// The metre cube every fixture part is, on all three axes.
    ///
    /// <c>CreateBox</c> (PrimitiveBaseShape.cs 330-341) leaves <c>_scale</c> at
    /// zero and <c>ClampScale</c> (SceneObjectPart.cs 3252-3294) then lifts it
    /// to the scene's <c>m_minNonphys</c>, one millimetre (Scene.cs 206), so a
    /// part the harness never sizes is a millimetre cube rather than the metre
    /// the Rust replay builds its fixture parts at. Nothing recorded before Q864
    /// reads the shape, and the duplicate-on-ray row is the first that does:
    /// <c>ScaleOffset</c> (Scene.cs 3930-3940) pushes the copy half a scale out
    /// along the hit's normal, so a millimetre box lands its copy a thousandth
    /// of a metre off the target and the two sides disagree about where it is.
    /// </summary>
    const float FixturePartScale = 1f;

    /// <summary>
    /// The local-id counter before the first admitted part. Scene.cs 870 takes
    /// it from Random.Shared; the fixture records the ids it produces.
    /// </summary>
    const int LocalIdBase = 740_000;

    const uint AllAndExport = (uint)Mask.AllAndExport;
    const uint MoveTransfer = (uint)(Mask.Move | Mask.Transfer);
    const uint MoveModify = (uint)(Mask.Move | Mask.Modify);

    /// <summary>
    /// One extra-params entry: the count byte, MeshFlagsEP (0x70), the five
    /// skipped bytes, then the four flag bytes. ReadInExtraParamsBytes parses
    /// this into MeshFlagEntry with _meshFlags 1.
    /// </summary>
    static readonly byte[] MeshExtra = { 1, 0x70, 0, 4, 0, 0, 0, 1, 0, 0, 0 };

    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    public static int Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine("usage: LinkOracle generate|verify <fixtures/link> --revision <sha>");
            return 2;
        }
        string revision = Revision(args);
        string directory = Path.GetFullPath(args[1]);
        Directory.CreateDirectory(directory);
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        // The circuit handler runs through FireAndForget; the regression mode
        // invokes it on this thread, so a presence exists when the circuit
        // call returns and nothing races the recording. The pin's own scene
        // tests set the same mode for the same reason.
        var previousFire = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        try
        {
            return Run(args, directory, revision);
        }
        finally
        {
            Util.FireAndForgetMethod = previousFire;
        }
    }

    static int Run(string[] args, string directory, string revision)
    {
        JsonArray cases = Observe();
        string text = cases.ToJsonString(Json) + "\n";
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text))).ToLowerInvariant();
        string casesPath = Path.Combine(directory, "cases.json");
        string digestPath = Path.Combine(directory, "digest.txt");
        if (args[0] == "generate")
        {
            File.WriteAllText(casesPath, text);
            File.WriteAllText(digestPath, digest + "\n");
            File.WriteAllText(Path.Combine(directory, "revision.txt"), revision + "\n");
            Console.WriteLine($"link: {cases.Count} cases, digest {digest}");
            return 0;
        }
        string stored = File.ReadAllText(casesPath);
        string storedDigest = File.ReadAllText(digestPath).Trim();
        if (stored != text || storedDigest != digest)
        {
            Console.Error.WriteLine("link: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(Path.Combine(directory, "revision.txt"))
            ? File.ReadAllText(Path.Combine(directory, "revision.txt")).Trim()
            : "";
        if (storedRevision != revision)
        {
            Console.Error.WriteLine("link: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"link: {cases.Count} cases match");
        return 0;
    }

    static string Revision(string[] args)
    {
        for (int i = 0; i < args.Length - 1; i++)
        {
            if (args[i] == "--revision")
                return args[i + 1];
        }
        return "";
    }

    // ---------------------------------------------------------------- cases

    static JsonArray Observe()
    {
        var cases = new JsonArray();
        var z90 = new Quaternion(0f, 0f, (float)Math.Sin(Math.PI / 4), (float)Math.Cos(Math.PI / 4));

        // ---- link ----------------------------------------------------------

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("link-two-solos", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132), P("b-child", 138))),
            Op("link-into-existing-linkset", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-child", 126)),
                         G("b", P("b-root", 132), P("b-child", 138))),
            Op("link-two-linksets", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120, rot: z90)), G("b", P("b-root", 132))),
            Op("link-rotated-parent", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        // A deeded parent: the linking agent never holds Modify on a group it
        // does not own (the effective-everyone perms drop Modify), so the gate
        // refuses before the graph sees the request.
        cases.Add(Case(W(G("a", P("a-root", 120, owner: "deed")), G("b", P("b-root", 132))),
            Op("link-deeded-parent-no-permission", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        // The deeded group itself as the agent holds Modify on its own roots,
        // so the gate passes and SceneGraph.LinkObjects' deeded check
        // (OwnerID == GroupID) is the refuser: it returns before Monitor.Enter,
        // so nothing is scheduled at all.
        cases.Add(Case(W(G("a", P("a-root", 120, owner: "deed")), G("b", P("b-root", 132, owner: "deed"))),
            Op("link-deeded-parent-return", "link", ("agent", S("deed")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        // A child owned by a third agent whose group grants the linking agent
        // the object-manipulate power passes the gate; the merge loop skips it
        // on the owner mismatch, but the collection already cleared the sale
        // and the finally block still schedules the parent.
        var foreignChild = P("b-root", 132, owner: "third", sale: 2, price: 500);
        foreignChild.Group = GroupG;
        foreignChild.GroupMask = AllAndExport;
        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", foreignChild)),
            Op("link-foreign-owner-child-skipped", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132, owner: "stranger")),
                         G("c", P("c-root", 144))),
            Op("link-two-owners", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root", "c-root")))));

        var lockedChild = P("b-root", 132);
        lockedChild.OwnerMask = MoveTransfer;
        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", lockedChild)),
            Op("link-no-permission-child", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("link-missing-child", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Arr(S("b-root"), D(999999))))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132, sale: 2, price: 777))),
            Op("link-sale-reset", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("link-self", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("a-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("link-duplicate-child", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root", "b-root")))));

        var capacity = W(G("a", P("a-root", 120), P("a-child", 126)),
                         G("b", P("b-root", 132, sale: 2, price: 300), P("b-child", 138)));
        capacity.LinksetCapacity = 3;
        cases.Add(Case(capacity,
            Op("link-capacity", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132), P("b-child", 138))),
            Op("link-absorbs-whole-linkset", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-child")))));

        var noteData = new LinksetData();
        noteData.AddOrUpdateLinksetDataKey("note", "hello", string.Empty);
        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132, linksetData: noteData))),
            Op("link-merges-linkset-data", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120, mesh: true, anim: true)),
                         G("b", P("b-root", 132, mesh: true))),
            Op("link-mesh-anim-word", "link", ("agent", S("owner")), ("parent", S("a-root")),
                ("children", Names("b-root")))));

        // ---- delink --------------------------------------------------------

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126), P("a-second", 132))),
            Op("delink-child", "delink", ("agent", S("owner")), ("locals", Names("a-second")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126), P("a-second", 132))),
            Op("delink-first-child", "delink", ("agent", S("owner")), ("locals", Names("a-first")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126), P("a-second", 132))),
            Op("delink-root-remainder-relinks", "delink", ("agent", S("owner")),
                ("locals", Names("a-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126))),
            Op("delink-root-single-remainder", "delink", ("agent", S("owner")),
                ("locals", Names("a-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126))),
            Op("delink-both-parts-one-call", "delink", ("agent", S("owner")),
                ("locals", Names("a-root", "a-first")))));

        cases.Add(Case(W(G("s", P("s-root", 120))),
            Op("delink-solo", "delink", ("agent", S("owner")), ("locals", Names("s-root")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126), P("a-second", 132))),
            Op("delink-no-permission", "delink", ("agent", S("stranger")),
                ("locals", Names("a-second")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-second", 126)),
                         G("b", P("b-root", 132), P("b-second", 138))),
            Op("delink-two-groups", "delink", ("agent", S("owner")),
                ("locals", Names("a-second", "b-second")))));

        // ---- duplicate -----------------------------------------------------

        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("duplicate-own-solo", "duplicate", ("agent", S("owner")), ("local", S("a-root")),
                ("offset", Arr(D(3), D(0), D(0))), ("flags", D(0)), ("group", S("zero")))));

        cases.Add(Case(W(G("a", P("a-root", 120), P("a-first", 126), P("a-second", 132))),
            Op("duplicate-linkset", "duplicate", ("agent", S("owner")), ("local", S("a-root")),
                ("offset", Arr(D(0), D(0), D(6))), ("flags", D(0)), ("group", S("zero")))));

        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("duplicate-create-selected", "duplicate", ("agent", S("owner")), ("local", S("a-root")),
                ("offset", Arr(D(3), D(0), D(0))), ("flags", D((uint)PrimFlags.CreateSelected)),
                ("group", S("zero")))));

        var copyable = P("a-root", 120);
        copyable.EveryoneMask = AllAndExport;
        var rezLand = W(G("a", copyable));
        rezLand.LandCreateObjects = true;
        cases.Add(Case(rezLand,
            Op("duplicate-stranger-create-objects", "duplicate", ("agent", S("stranger")),
                ("local", S("a-root")), ("offset", Arr(D(3), D(0), D(0))), ("flags", D(0)),
                ("group", S("zero")))));

        var noRezLand = W(G("a", copyable));
        cases.Add(Case(noRezLand,
            Op("duplicate-stranger-no-rez", "duplicate", ("agent", S("stranger")),
                ("local", S("a-root")), ("offset", Arr(D(3), D(0), D(0))), ("flags", D(0)),
                ("group", S("zero")))));

        var noCopy = P("a-root", 120);
        noCopy.OwnerMask = MoveTransfer;
        cases.Add(Case(W(G("a", noCopy)),
            Op("duplicate-no-copy", "duplicate", ("agent", S("owner")), ("local", S("a-root")),
                ("offset", Arr(D(3), D(0), D(0))), ("flags", D(0)), ("group", S("zero")))));

        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("duplicate-missing-prim", "duplicate", ("agent", S("owner")), ("local", D(999999)),
                ("offset", Arr(D(3), D(0), D(0))), ("flags", D(0)), ("group", S("zero")))));

        // ---- duplicate on a ray (Q864) -------------------------------------
        //
        // `Scene.doObjectDuplicateOnRay` (Scene.cs 3900-3967), reached the way
        // the viewer reaches it: `HandleObjectDuplicateOnRay` (10079-10098)
        // folds the group and walks the blocks.
        //
        // Every part in these nine cases is the fixture's own metre cube at y 64
        // and z 25 (`FixturePartScale`), so the target's box spans half a metre
        // either side of its position, the hit point is a number the case can
        // carry by hand, and the copy lands one metre above the target:
        // `ScaleOffset` reads the *source's* scale (3930, 3935-3940) and pushes
        // the hit point out half of it along the hit's normal (3943), which over
        // a box is half again, so a cube of side s lands its copy s above the
        // target's centre. **Nine cases that are all cubes hit on their top face
        // witness neither half of that rule** — see the scale cases below, which
        // are parts that are not cubes and rays that hit side faces.
        // The trace is six ray-plane equations and not a clip to the face
        // (SceneObjectPart.cs 4403-4405, the pin's own TODO), so a ray anywhere
        // over the target's axis hits its top plane. The ray is the two ends of a
        // segment the pin normalises (3914-3915) and traces forward without bound
        // (3926), so `rayEnd` fixes the direction and its distance from
        // `rayStart` carries nothing.

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("dup-ray-onto-top", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // The same ray a tenth of a metre off the target's axis, with and
        // without `CopyCenters`: the trace's own argument (3926), which moves
        // the hit point to the face's centre and leaves the copy's landing
        // place a tenth of a metre apart between the two.
        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("dup-ray-off-centre", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132.1), D(64), D(40))),
                ("rayEnd", Arr(D(132.1), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("dup-ray-face-centre", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132.1), D(64), D(40))),
                ("rayEnd", Arr(D(132.1), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(true)), ("copyRotates", B(false)))));

        // `CopyRotates` (3949-3957): the copy takes the ray target's world
        // rotation, a quarter turn about z here. `SceneGraph.DuplicateObject`
        // hands it to `UpdateGroupRotationR` (SceneGraph.cs 2257-2258), which is
        // the root part's `UpdateRotation` (SceneObjectGroup.cs 5973-5976) and so
        // schedules a terse update on the root alone (SceneObjectPart.cs
        // 5188-5199). The full update the duplicate is scheduled with anyway
        // (SceneGraph.cs 2270) already carries every bit the terse one sets, and
        // a generated part's crc is recorded as `"clock"`, so the rotation is
        // what this pair witnesses. Without the flag the copy keeps the rotation
        // its clone carried.
        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132, rot: z90))),
            Op("dup-ray-turns", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(true)))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132, rot: z90))),
            Op("dup-ray-no-rotate", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // The three refusals, each a guard of the pin's own: a ray that hits
        // nothing (`if (ei.HitTF)`, 3933), a target the scene does not hold
        // (`target2 is not null`, 3912) and a source the agent may not copy
        // (`CanDuplicateObject`, inside `SceneGraph.DuplicateObject` 2197).
        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("dup-ray-miss", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(50))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("dup-ray-no-target", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("zero")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        var rayNoCopy = P("a-root", 120);
        rayNoCopy.OwnerMask = MoveTransfer;
        cases.Add(Case(W(G("a", rayNoCopy), G("b", P("b-root", 132))),
            Op("dup-ray-no-copy", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        cases.Add(Case(W(G("a", P("a-root", 120)), G("b", P("b-root", 132))),
            Op("dup-ray-create-selected", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))),
                ("flags", D((uint)PrimFlags.CreateSelected)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // ---- the scale rule (Q864) ------------------------------------------
        //
        // Every part above is the harness's metre cube and every ray that hits
        // lands on its top face, so five wrong readings of `ScaleOffset`
        // (Scene.cs 3930-3940) pass all of them: the target's scale in place of
        // the source's, always the X component whatever the face, the source
        // root's scale in place of the addressed part's, a constant scale of
        // one, and the hit's normal always straight up. These six are parts
        // that are not cubes and rays that hit side faces, and each of the five
        // lands somewhere else on at least one of them.
        //
        // The four sizes are the review's: source root 0.5 x 0.75 x 1.25 with a
        // 0.25 x 0.375 x 0.625 child, target root 2 x 3 x 1 with a
        // 1.5 x 2.5 x 3.5 child. No axis of any of them shares a value with
        // another, so a reading that takes the wrong part, the wrong axis or a
        // constant moves the copy by a measurable amount rather than by
        // nothing. **The numbers in the recording are the pin's and are not
        // computed here**: the harness drives `Scene.doObjectDuplicateOnRay`
        // and records where the copy landed, and the Rust replay reproduces
        // them without a change to the body.
        //
        // The rays are axial on purpose. `TestIntersectionOBB` skips a face
        // whose plane the ray runs parallel to (`c == 0`, SceneObjectPart.cs
        // 4679-4680) and one it never reaches (`a < 0`, 4684-4685), and behind
        // `frontFacesOnly` takes only the faces the ray meets from the front
        // (4688, `dot(direction, normal) < 0`), so an axial ray leaves exactly
        // one candidate face and the case witnesses that face's own axis and
        // normal. The trace still does not clip to the face (4403-4405, the
        // pin's own TODO), which is why each ray is aimed along the target's own
        // axis in the two cross axes: the hit point is then the face's centre and
        // the recorded landing place carries no off-centre artefact of that TODO.

        var srcRoot = new Vector3(0.5f, 0.75f, 1.25f);
        var srcChild = new Vector3(0.25f, 0.375f, 0.625f);
        var tgtRoot = new Vector3(2f, 3f, 1f);
        var tgtChild = new Vector3(1.5f, 2.5f, 3.5f);

        // A top hit on a target that is not a cube: the hit's axis is Z, so the
        // offset comes from the source's Z scale and the copy lands above the
        // target by half the target's Z plus half the source's Z.
        cases.Add(Case(W(G("a", P("a-root", 120, scale: srcRoot)), G("b", P("b-root", 132, scale: tgtRoot))),
            Op("dup-ray-scale-top", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // An X side hit: the ray travels along -x and meets the target's +x
        // face, so the offset comes from the source's X scale and is pushed
        // along +x, sideways rather than up.
        cases.Add(Case(W(G("a", P("a-root", 120, scale: srcRoot)), G("b", P("b-root", 132, scale: tgtRoot))),
            Op("dup-ray-scale-x-side", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(140), D(64), D(25))),
                ("rayEnd", Arr(D(135), D(64), D(25))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // A Y side hit, and the one that witnesses the sign of the normal: the
        // ray travels along +y and meets the target's -y face, whose normal is
        // (0,-1,0), so the copy is pushed *down* the y axis rather than up.
        cases.Add(Case(W(G("a", P("a-root", 120, scale: srcRoot)), G("b", P("b-root", 132, scale: tgtRoot))),
            Op("dup-ray-scale-y-side", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(55), D(25))),
                ("rayEnd", Arr(D(132), D(60), D(25))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // A side of a target turned a quarter about z, with `CopyCenters`. The
        // turn puts the face's world normal along +y while its axis-aligned
        // normal stays the local +x, so the two reads the body makes of one hit
        // come from different frames: `CopyCenters` moves the hit point to the
        // face's centre using the **target's** half scale along the rotated
        // axis (SceneObjectPart.cs 4715-4729), and `ScaleOffset` then reads the
        // **source's** scale along the unrotated axis (Scene.cs 3935-3940).
        cases.Add(Case(W(G("a", P("a-root", 120, scale: srcRoot)), G("b", P("b-root", 132, scale: tgtRoot, rot: z90))),
            Op("dup-ray-scale-rotated-centre", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(70), D(25))),
                ("rayEnd", Arr(D(132), D(65), D(25))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(true)), ("copyRotates", B(false)))));

        // A child as the source. `SceneGraph.DuplicateObject` resolves the
        // packet's local id to its **group** (`GetGroupByPrim`, SceneGraph.cs
        // 2193) and copies the whole linkset, but `ScaleOffset` reads the
        // addressed part's own scale (Scene.cs 3930, `target.Scale`), so the
        // child's 0.625 on Z and not its root's 1.25 sets where the copy lands,
        // and the copy carries the child's offset from the root with it.
        cases.Add(Case(W(G("a", P("a-root", 120, scale: srcRoot), P("a-child", 121, scale: srcChild)),
                G("b", P("b-root", 132, scale: tgtRoot))),
            Op("dup-ray-scale-child-source", "dup-ray", ("agent", S("owner")), ("local", S("a-child")),
                ("rayTarget", S("b-root")), ("rayStart", Arr(D(132), D(64), D(40))),
                ("rayEnd", Arr(D(132), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // A child as the ray target. The trace runs against the part the
        // packet's uuid names (`GetSceneObjectPart(RayTargetObj)`, Scene.cs
        // 3908) and reads **its** world position, rotation and scale
        // (SceneObjectPart.cs 4430-4436), so the hit is on the child's own box
        // at x 133 and not on the group root's at x 132, and the child's 1.75
        // half-height puts the hit point at z 26.75 rather than 25.5.
        cases.Add(Case(W(G("a", P("a-root", 120, scale: srcRoot)),
                G("b", P("b-root", 132, scale: tgtRoot), P("b-child", 133, scale: tgtChild))),
            Op("dup-ray-scale-child-target", "dup-ray", ("agent", S("owner")), ("local", S("a-root")),
                ("rayTarget", S("b-child")), ("rayStart", Arr(D(133), D(64), D(40))),
                ("rayEnd", Arr(D(133), D(64), D(30))), ("flags", D(0)), ("group", S("zero")),
                ("copyCenters", B(false)), ("copyRotates", B(false)))));

        // ---- drag and turn (Q859) -------------------------------------------
        //
        // Every part here is non-physical and carries no script, which is the
        // half of the row this recording closes: a physical root has a
        // PhysActor and takes the steer branch instead
        // (SceneObjectGroup.cs 4904, 5286), and a scripted one is refused by
        // NonPhysicalSpinMovement's ScriptCount (5315).

        // The viewer's own drag on a root it may move: the group goes to the
        // position the packet carries and every client is left holding the
        // terse update ProcessObjectGrabUpdate scheduled outside the gate
        // (Scene.PacketHandlers.cs 371–375). The initial offset is the
        // packet's GrabOffsetInitial, which GrabMovement does not read, so it
        // rides here only to show it changes nothing.
        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("drag-own-solo", "drag", ("agent", S("owner")), ("part", S("a-root")),
                ("initial", Arr(D(1.5), D(-2.5), D(3.5))),
                ("positions", Arr(Arr(D(123), D(64), D(25)))))));

        // A stranger's drag. CanMoveObject refuses, so the group does not
        // move, and the terse update still goes to every client: the pin's own
        // comment at Scene.PacketHandlers.cs 371–374 says a moving user's
        // client must learn the simulator's position even when the object is
        // locked, so that it snaps back.
        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("drag-stranger-refused", "drag", ("agent", S("stranger")), ("part", S("a-root")),
                ("positions", Arr(Arr(D(123), D(64), D(25)))))));

        // BlockGrab, refused at SceneObjectGroup.cs 4896–4900 before the
        // physics branch, so the group neither moves nor schedules from the
        // movement; the handler's own terse update still follows.
        cases.Add(Case(W(G("a", P("a-root", 120, blockGrab: true))),
            Op("drag-block-grab-refused", "drag", ("agent", S("owner")), ("part", S("a-root")),
                ("positions", Arr(Arr(D(123), D(64), D(25)))))));

        // A child's drag moves the whole group. GrabMovement takes the packet's
        // position as the group's own absolute place and UpdateGroupPosition
        // writes the root's (5881), so the child travels with it and ends up
        // six metres past where the viewer asked: the pin keeps no grabbed
        // point for a non-physical group, unlike the steer branch's anchor at
        // 4964.
        cases.Add(Case(W(G("a", P("a-root", 120), P("a-child", 126))),
            Op("drag-child-moves-root", "drag", ("agent", S("owner")), ("part", S("a-child")),
                ("positions", Arr(Arr(D(123), D(64), D(25)))))));

        // The degrab after a drag. ReleaseGrab and ReleaseSpin (408–409) end a
        // hold, and a non-physical group holds none — m_grabbed is set only
        // behind pa.IsPhysical at 4904 and m_spinning only at 5250 — so the
        // group keeps the place the drag left it and the wire holds only what
        // the drag scheduled.
        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("drag-then-degrab", "drag", ("agent", S("owner")), ("part", S("a-root")),
                ("positions", Arr(Arr(D(123), D(64), D(25)))), ("end", S("degrab")))));

        // The viewer's turn on a non-physical root with no script. SpinMovement
        // reaches NonPhysicalSpinMovement (5300–5303) and UpdateGroupRotationR,
        // so the group takes the rotation the packet carries, normalised as the
        // part's own setter normalises it (SceneObjectPart.cs 1012–1016).
        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("turn-own-solo", "turn", ("agent", S("owner")), ("part", S("a-root")),
                ("rotations", Arr(Arr(D(z90.X), D(z90.Y), D(z90.Z), D(z90.W)))))));

        // A stranger's turn: the gate at Scene.PacketHandlers.cs 460 refuses,
        // the group does not turn, and ProcessSpinObject's terse update still
        // goes to every client (464–468).
        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("turn-stranger-refused", "turn", ("agent", S("stranger")), ("part", S("a-root")),
                ("rotations", Arr(Arr(D(z90.X), D(z90.Y), D(z90.Z), D(z90.W)))))));

        // BlockGrab on the root, refused twice on the turn: SpinStart returns at
        // SceneObjectGroup.cs 5137 before the release that follows it, and
        // SpinMovement at 5276–5280 before EndSpin and NonPhysicalSpinMovement,
        // so the group neither ends a hold nor takes the rotation. The terse
        // update still goes to every client, ProcessSpinObject sending it at
        // Scene.PacketHandlers.cs 468 outside SpinMovement altogether.
        cases.Add(Case(W(G("a", P("a-root", 120, blockGrab: true))),
            Op("turn-block-grab-refused", "turn", ("agent", S("owner")), ("part", S("a-root")),
                ("rotations", Arr(Arr(D(z90.X), D(z90.Y), D(z90.Z), D(z90.W)))))));

        // The spin stop after a turn: ReleaseSpin ends a hold the group never
        // took, so the turn stands.
        cases.Add(Case(W(G("a", P("a-root", 120))),
            Op("turn-then-spinstop", "turn", ("agent", S("owner")), ("part", S("a-root")),
                ("rotations", Arr(Arr(D(z90.X), D(z90.Y), D(z90.Z), D(z90.W)))),
                ("end", S("spinstop")))));

        return cases;
    }

    // ------------------------------------------------------------ case shell

    /// <summary>
    /// One case: a fresh world from the setup, the operation from the input,
    /// and the recording around it. The world description comes first: the
    /// setup's LinksetData is the live part's store (World.Add shares the
    /// object), and the link merge moves the child's entries over and clears
    /// its store, so a description taken after the run would lose the preset.
    /// Every other field reads the immutable spec or the unmutated uuid.
    /// </summary>
    static JsonObject Case(WorldSetup setup, JsonObject input)
    {
        var world = new World(setup);
        var description = DescribeWorld(setup, world);
        var row = world.Record(input);
        row["world"] = description;
        return row;
    }

    static JsonObject Op(string name, string op, params (string Key, JsonNode Value)[] fields)
    {
        var o = new JsonObject { ["name"] = name, ["op"] = op };
        foreach (var (key, value) in fields)
            o[key] = value;
        return o;
    }

    static JsonNode S(string value) => JsonValue.Create(value);
    static JsonNode D(double value) => JsonValue.Create(value);
    static JsonNode B(bool value) => JsonValue.Create(value);

    static JsonNode Names(params string[] names)
    {
        var array = new JsonArray();
        foreach (var name in names)
            array.Add(name);
        return array;
    }

    static JsonNode Arr(params JsonNode[] items)
    {
        var array = new JsonArray();
        foreach (var item in items)
            array.Add(item);
        return array;
    }

    static WorldSetup W(params GroupSpec[] groups) => new() { Groups = groups.ToList() };
    static GroupSpec G(string name, params PartSpec[] parts) => new(name, parts);

    static PartSpec P(string name, float x, string owner = "owner", bool mesh = false,
        bool anim = false, byte sale = 0, int price = 0, Quaternion? rot = null,
        LinksetData linksetData = null, bool blockGrab = false, Vector3? scale = null) => new()
    {
        Name = name,
        X = x,
        Owner = owner,
        Mesh = mesh,
        Anim = anim,
        SaleType = sale,
        SalePrice = price,
        Rotation = rot,
        LinksetData = linksetData,
        BlockGrab = blockGrab,
        Scale = scale,
    };

    static JsonObject DescribeWorld(WorldSetup setup, World world)
    {
        var groups = new JsonArray();
        foreach (var group in setup.Groups)
        {
            var parts = new JsonArray();
            foreach (var part in group.Parts)
            {
                var row = new JsonObject
                {
                    ["name"] = part.Name,
                    ["uuid"] = world.Part(part.Name).UUID.ToString(),
                    ["position"] = Arr(D(part.X), D(part.Y), D(part.Z)),
                    ["owner"] = part.Owner,
                    ["base_mask"] = part.BaseMask,
                    ["owner_mask"] = part.OwnerMask,
                    ["group_mask"] = part.GroupMask,
                    ["everyone_mask"] = part.EveryoneMask,
                    ["next_owner_mask"] = part.NextOwnerMask,
                    ["mesh"] = part.Mesh,
                    ["animations"] = part.Anim,
                    ["sale_type"] = part.SaleType,
                    ["sale_price"] = part.SalePrice,
                };
                // Only when set: the thirty-two link, delink and duplicate
                // cases recorded before Q859 name no part that blocks a grab,
                // and a field every row carried would churn the whole fixture.
                if (part.BlockGrab)
                    row["block_grab"] = true;
                // The same rule for Q864's scale: the fifty cases recorded
                // before it name no part off the harness's metre cube, and the
                // six scale cases are the only rows whose landing place depends
                // on the shape. Recorded as the three numbers the pin read, so
                // the Rust replay builds the same box the trace measured.
                if (part.Scale is { } scale)
                    row["scale"] = Vec(scale);
                if (part.Rotation is { } rotation)
                    row["rotation"] = Quat(rotation);
                UUID? groupId = part.Group ?? (part.Owner == "deed" ? DeedId : null);
                if (groupId is { } gid)
                    row["group_id"] = gid.ToString();
                if (part.LinksetData is not null)
                    row["linkset_data"] = EntriesOf(part.LinksetData);
                parts.Add(row);
            }
            groups.Add(new JsonObject { ["name"] = group.Name, ["parts"] = parts });
        }
        return new JsonObject
        {
            ["agents"] = new JsonObject
            {
                ["owner"] = OwnerId.ToString(),
                ["stranger"] = StrangerId.ToString(),
                ["deed"] = DeedId.ToString(),
                ["third"] = ThirdId.ToString(),
                ["group_g"] = GroupG.ToString(),
                ["region"] = RegionId.ToString(),
            },
            ["last_owner"] = FixtureLastOwner.ToString(),
            ["rezzer"] = FixtureRezzer.ToString(),
            ["rezzed"] = FixtureRezzed.ToString("O"),
            ["creation_date"] = FixtureCreationDate,
            ["land_create_objects"] = setup.LandCreateObjects,
            ["linkset_capacity"] = setup.LinksetCapacity,
            ["local_id_base"] = LocalIdBase,
            ["groups"] = groups,
        };
    }

    // ---------------------------------------------------------------- world

    sealed class PartSpec
    {
        public string Name = "";
        public float X, Y = 64f, Z = 25f;
        public string Owner = "owner";
        public UUID? Group;
        public uint BaseMask = AllAndExport;
        public uint OwnerMask = AllAndExport;
        public uint GroupMask;
        public uint EveryoneMask;
        public uint NextOwnerMask = MoveTransfer;
        public bool Mesh;
        public bool Anim;
        public byte SaleType;
        public int SalePrice;
        public Quaternion? Rotation;
        public LinksetData LinksetData;
        public bool BlockGrab;

        /// <summary>
        /// The part's shape scale, null for the harness's metre cube
        /// (<see cref="FixturePartScale"/>). Only Q864's ray duplicate reads
        /// the shape, and only its six scale cases depart from the cube; a
        /// field every row carried would churn the whole fixture, so
        /// <see cref="DescribeWorld"/> records it only when it is set.
        /// </summary>
        public Vector3? Scale;
    }

    sealed class GroupSpec
    {
        public string Name;
        public List<PartSpec> Parts = new();

        public GroupSpec(string name, params PartSpec[] parts)
        {
            Name = name;
            Parts.AddRange(parts);
        }
    }

    sealed class WorldSetup
    {
        public List<GroupSpec> Groups = new();
        public bool LandCreateObjects;
        public int LinksetCapacity;
    }

    /// <summary>
    /// One region, two viewers, the fixture groups and the real permissions
    /// module. The groups go in before the circuits so joining queues nothing
    /// of their own, and the update words, queues and packet lists are cleared
    /// once the clients exist, so a case records only its own operation.
    /// </summary>
    sealed class World
    {
        public Scene Scene { get; }
        public LLClientView OwnerClient { get; }
        public LLClientView StrangerClient { get; }

        readonly TestLLUDPServer ownerServer;
        readonly TestLLUDPServer strangerServer;
        readonly Dictionary<string, SceneObjectPart> partNames = new(StringComparer.Ordinal);
        readonly Dictionary<SceneObjectPart, string> ownedParts = new();
        readonly Dictionary<SceneObjectGroup, string> groupNames = new();
        readonly HashSet<UUID> fixtureUuids = new();
        uint circuit = 740200;
        int stored;

        public World(WorldSetup setup)
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("LinkFixture", RegionId, 1000, 1000);
            SeedIdentifiers(Scene);

            // The parcel every operation stands on. TestLandChannel answers
            // "no land", which fails CanRezObject for everyone, so the fixture
            // replaces it with one owned by the test owner and optionally
            // open for CreateObjects.
            var land = new LandData
            {
                OwnerID = OwnerId,
                GroupID = UUID.Zero,
                IsGroupOwned = false,
                Flags = setup.LandCreateObjects ? (uint)ParcelFlags.CreateObjects : 0u,
            };
            var parcel = InputProxy.For<ILandObject>((m, _) => m switch
            {
                "get_LandData" => land,
                _ => null,
            });
            Scene.LandChannel = InputProxy.For<ILandChannel>((m, _) => m switch
            {
                "GetLandObject" or "GetLandObjectClippedXY" => parcel,
                _ => null,
            });

            // A foreign-owned child whose group grants the linking agent the
            // object-manipulate power reaches the group path of the permission
            // check, which asks for the membership.
            Scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
                m == "GetMembershipData" && (UUID)a[0] == GroupG && (UUID)a[1] == OwnerId
                    ? new GroupMembershipData { GroupPowers = (ulong)GroupPowers.ObjectManipulate }
                    : null));

            var module = new DefaultPermissionsModule();
            module.Initialise(new IniConfigSource());
            module.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");

            if (setup.LinksetCapacity != 0)
                Scene.m_linksetCapacity = setup.LinksetCapacity;

            foreach (var spec in setup.Groups)
                Add(spec);

            ownerServer = ClientStackHelpers.AddUdpServer(Scene);
            strangerServer = ClientStackHelpers.AddUdpServer(Scene);
            OwnerClient = Client(OwnerId, OwnerSession, 39001, ownerServer);
            StrangerClient = Client(StrangerId, StrangerSession, 39002, strangerServer);

            // Warm the effective-permissions caches. The first aggregation of a
            // group (AggregatePerms, SceneObjectGroup.Inventory.cs) schedules a
            // full update on the group root; if that happened inside a case, the
            // case's own permission gate would schedule it and the recording
            // would no longer show only what the operation did.
            foreach (var group in Scene.GetSceneObjectGroups())
                _ = group.EffectiveEveryOnePerms;

            foreach (var group in Scene.GetSceneObjectGroups())
                foreach (var part in group.Parts)
                    part.ClearUpdateSchedule();
            ClearWire();
        }

        public SceneObjectPart Part(string name) => partNames[name];

        void Add(GroupSpec spec)
        {
            List<SceneObjectPart> built = new();
            // AddPart does not derive an offset from where a part stands, so a
            // fixture child carries the world delta from its root as its
            // offset. The delta is unrotated: no fixture root that has
            // children is rotated.
            var root = spec.Parts[0];
            for (int i = 0; i < spec.Parts.Count; i++)
            {
                var ps = spec.Parts[i];
                var part = NewPart(ps);
                if (i > 0)
                    part.setOffsetPosition(new Vector3(ps.X - root.X, ps.Y - root.Y, ps.Z - root.Z));
                built.Add(part);
                partNames[ps.Name] = part;
                ownedParts[part] = ps.Name;
            }
            var group = new SceneObjectGroup(built[0]);
            for (int i = 1; i < built.Count; i++)
                group.AddPart(built[i]);
            if (!Scene.AddNewSceneObject(group, true))
                throw new InvalidOperationException("the scene refused group " + spec.Name);
            groupNames[group] = spec.Name;
        }

        SceneObjectPart NewPart(PartSpec ps)
        {
            var shape = PrimitiveBaseShape.CreateBox();
            shape.TextureEntry = null;
            shape.Scale = ps.Scale ?? new Vector3(FixturePartScale, FixturePartScale, FixturePartScale);
            if (ps.Mesh)
                shape.ExtraParams = MeshExtra;
            var part = new SceneObjectPart(
                ResolveOwner(ps.Owner),
                shape,
                new Vector3(ps.X, ps.Y, ps.Z),
                Quaternion.Identity,
                Vector3.Zero)
            {
                UUID = new UUID("71000000-0000-4000-8000-" + (0x300 + stored).ToString("x12")),
                Name = ps.Name,
                CreationDate = FixtureCreationDate,
                PseudoCRC = 7400 + stored,
            };
            stored++;
            fixtureUuids.Add(part.UUID);
            part.BaseMask = ps.BaseMask;
            part.OwnerMask = ps.OwnerMask;
            part.GroupMask = ps.GroupMask;
            part.EveryoneMask = ps.EveryoneMask;
            part.NextOwnerMask = ps.NextOwnerMask;
            part.BlockGrab = ps.BlockGrab;
            part.LastOwnerID = FixtureLastOwner;
            part.RezzerID = FixtureRezzer;
            part.Rezzed = FixtureRezzed;
            if (ps.Owner == "deed")
                part.GroupID = DeedId;
            if (ps.Group is { } groupID)
                part.GroupID = groupID;
            if (ps.SaleType != 0 || ps.SalePrice != 0)
            {
                part.ObjectSaleType = ps.SaleType;
                part.SalePrice = ps.SalePrice;
            }
            if (ps.Anim)
                part.Animations = new Dictionary<UUID, int>();
            if (ps.Rotation is { } rotation)
                part.setRotationOffset(rotation);
            if (ps.LinksetData is not null)
                part.LinksetData = ps.LinksetData;
            return part;
        }

        static UUID ResolveOwner(string owner) => owner switch
        {
            "owner" => OwnerId,
            "stranger" => StrangerId,
            "deed" => DeedId,
            "third" => ThirdId,
            _ => throw new InvalidOperationException("unknown owner " + owner),
        };

        /// <summary>
        /// ClientStackHelpers.AddChildClient with a distinct remote endpoint
        /// per viewer, because the UDP server keys a client by that endpoint.
        /// </summary>
        LLClientView Client(UUID agent, UUID session, int port, TestLLUDPServer server)
        {
            var endpoint = new IPEndPoint(IPAddress.Loopback, port);
            var code = ++circuit;
            var packet = new UseCircuitCodePacket
            {
                CircuitCode = new UseCircuitCodePacket.CircuitCodeBlock
                {
                    Code = code,
                    ID = agent,
                    SessionID = session,
                },
            };
            var bytes = packet.ToBytes();
            var buffer = new UDPPacketBuffer(endpoint);
            buffer.DataLength = bytes.Length;
            Buffer.BlockCopy(bytes, 0, buffer.Data, 0, bytes.Length);
            var data = new AgentCircuitData { AgentID = agent, SessionID = session };
            Scene.AuthenticateHandler.AddNewCircuit(code, data);
            server.PacketReceived(buffer);
            var presence = Scene.GetScenePresence(agent);
            if (presence is null)
                throw new InvalidOperationException("the circuit created no presence for " + agent);
            if (presence.ControllingClient is not LLClientView client)
                throw new InvalidOperationException(
                    "the child circuit has no LLClientView; presence "
                    + presence.UUID
                    + " holds "
                    + (presence.ControllingClient?.GetType().FullName ?? "null"));
            client.IsActive = true;
            return client;
        }

        // ---------------------------------------------------------- recording

        public JsonObject Record(JsonObject input)
        {
            var before = Snapshot();
            string threw = null;
            string detail = null;
            try
            {
                RunOp(input);
            }
            catch (Exception e)
            {
                threw = e.GetType().Name;
                detail = e.Message;
            }
            var row = new JsonObject
            {
                ["name"] = input["name"]?.GetValue<string>(),
                ["input"] = (JsonObject)input.DeepClone(),
                ["threw"] = threw,
            };
            if (detail is not null)
                row["detail"] = detail;
            row["before"] = before;
            row["scene"] = RecordScene();
            // The pump clears the update words, so the state above is the last
            // one the operation left behind.
            foreach (var group in Scene.GetSceneObjectGroups())
                group.Update();
            row["wire"] = RecordWire();
            return row;
        }

        public void RunOp(JsonObject input)
        {
            switch (input["op"].GetValue<string>())
            {
                case "link":
                    Scene.LinkObjects(Agent(input), Local(input["parent"]), Locals(input["children"]));
                    break;
                case "delink":
                    Scene.DelinkObjects(Locals(input["locals"]), ClientFor(Agent(input)));
                    break;
                case "duplicate":
                    Scene.DuplicateObject(
                        Local(input["local"]), Offset(input), Flags(input), Agent(input), GroupOf(input));
                    break;
                case "dup-ray":
                    // The argument order is `Scene.doObjectDuplicateOnRay`'s
                    // (Scene.cs 3900-3902). BypassRaycast and
                    // RayEndIsIntersection are two of its arguments and the
                    // body reads neither (3910-3967), so the harness passes
                    // false for both and no case names them: a fixture field
                    // nothing reads would witness nothing.
                    Scene.doObjectDuplicateOnRay(
                        Local(input["local"]),
                        Flags(input),
                        Agent(input),
                        GroupOf(input),
                        RayTarget(input["rayTarget"]),
                        ReadVector(input["rayEnd"]),
                        ReadVector(input["rayStart"]),
                        false,
                        false,
                        Bool(input["copyCenters"]),
                        Bool(input["copyRotates"]));
                    break;
                case "drag":
                    Drag(input);
                    break;
                case "turn":
                    Turn(input);
                    break;
                default:
                    throw new InvalidOperationException("unknown op " + input["op"]);
            }
        }

        /// <summary>
        /// The viewer's drag, in the order the circuit raises it:
        /// <c>ProcessObjectGrab</c> (<c>Scene.PacketHandlers.cs</c> 315–353)
        /// and then one <c>ProcessObjectGrabUpdate</c> per recorded position
        /// (355–397). <c>offset</c> is the grab packet's <c>GrabOffset</c> and
        /// <c>initial</c> its <c>GrabOffsetInitial</c>, which
        /// <c>GrabMovement</c> never reads (<c>SceneObjectGroup.cs</c> 4878);
        /// both default to zero. The optional <c>end</c> of <c>"degrab"</c>
        /// runs <c>ProcessObjectDeGrab</c> (400–429) afterwards, the release a
        /// degrab raises at 408–409.
        /// </summary>
        void Drag(JsonObject input)
        {
            var client = ClientFor(Agent(input));
            var part = Named(input["part"]);
            Scene.ProcessObjectGrab(part.LocalId, Offset(input), client, null);
            foreach (var position in Positions(input))
                Scene.ProcessObjectGrabUpdate(part.UUID, ReadVector(input["initial"]), position, client, null);
            if (input["end"]?.GetValue<string>() == "degrab")
                Scene.ProcessObjectDeGrab(part.LocalId, client, null);
        }

        /// <summary>
        /// The viewer's turn, in the order the circuit raises it:
        /// <c>ProcessSpinStart</c> (<c>Scene.PacketHandlers.cs</c> 437–447) and
        /// then one <c>ProcessSpinObject</c> per recorded rotation (455–469).
        /// The optional <c>end</c> of <c>"spinstop"</c> runs
        /// <c>ProcessSpinObjectStop</c> (475–478), the release a rotate-drag's
        /// stop raises.
        /// </summary>
        void Turn(JsonObject input)
        {
            var client = ClientFor(Agent(input));
            var part = Named(input["part"]);
            Scene.ProcessSpinStart(part.UUID, client);
            var rotations = input["rotations"]?.AsArray()
                ?? throw new InvalidOperationException("a turn records its rotations");
            foreach (var rotation in rotations)
                Scene.ProcessSpinObject(part.UUID, ReadQuaternion(rotation), client);
            if (input["end"]?.GetValue<string>() == "spinstop")
                Scene.ProcessSpinObjectStop(part.UUID, client);
        }

        SceneObjectPart Named(JsonNode node) =>
            partNames.TryGetValue(node.GetValue<string>(), out var part)
                ? part
                : throw new InvalidOperationException("the fixture names no part " + node);

        List<Vector3> Positions(JsonObject input)
        {
            var array = input["positions"]?.AsArray()
                ?? throw new InvalidOperationException("a drag records its positions");
            var positions = new List<Vector3>();
            foreach (var position in array)
                positions.Add(ReadVector(position));
            return positions;
        }

        /// <summary>
        /// One recorded vector, or zero when the case names none. The drag's
        /// <c>initial</c> is optional for that reason: only one of the five
        /// drag cases names it, and <c>GrabMovement</c> never reads
        /// <c>GrabOffsetInitial</c> — it takes its offset from the first update
        /// (<c>SceneObjectGroup.cs</c> 4878) — so the field witnesses what the
        /// pin ignores rather than what it uses.
        /// </summary>
        static Vector3 ReadVector(JsonNode node)
        {
            if (node is null)
                return Vector3.Zero;
            var array = node.AsArray();
            return new Vector3(
                (float)array[0].GetValue<double>(),
                (float)array[1].GetValue<double>(),
                (float)array[2].GetValue<double>());
        }

        static Quaternion ReadQuaternion(JsonNode node)
        {
            var array = node.AsArray();
            return new Quaternion(
                (float)array[0].GetValue<double>(),
                (float)array[1].GetValue<double>(),
                (float)array[2].GetValue<double>(),
                (float)array[3].GetValue<double>());
        }

        UUID Agent(JsonObject input) => (input["agent"]?.GetValue<string>() ?? "owner") switch
        {
            "owner" => OwnerId,
            "stranger" => StrangerId,
            "deed" => DeedId,
            _ => throw new InvalidOperationException("unknown agent"),
        };

        IClientAPI ClientFor(UUID agent) => agent == OwnerId ? OwnerClient : StrangerClient;

        uint Local(JsonNode node) =>
            node is JsonValue value && value.TryGetValue<string>(out var name)
                ? partNames.TryGetValue(name, out var part)
                    ? part.LocalId
                    : throw new InvalidOperationException("the fixture names no part " + name)
                : (uint)node.GetValue<double>();

        List<uint> Locals(JsonNode node)
        {
            var locals = new List<uint>();
            foreach (var item in node.AsArray())
                locals.Add(Local(item));
            return locals;
        }

        static Vector3 Offset(JsonObject input)
        {
            var node = input["offset"];
            if (node is null)
                return Vector3.Zero;
            var array = node.AsArray();
            return new Vector3(
                (float)array[0].GetValue<double>(),
                (float)array[1].GetValue<double>(),
                (float)array[2].GetValue<double>());
        }

        static uint Flags(JsonObject input) =>
            input["flags"] is null ? 0u : (uint)input["flags"].GetValue<double>();

        static UUID GroupOf(JsonObject input) => input["group"]?.GetValue<string>() switch
        {
            null or "zero" => UUID.Zero,
            "deed" => DeedId,
            _ => throw new InvalidOperationException("unknown group"),
        };

        /// <summary>
        /// The ray duplicate's target prim, as
        /// <c>Scene.doObjectDuplicateOnRay</c> takes it: a full uuid, because
        /// <c>GetSceneObjectPart(RayTargetObj)</c> (Scene.cs 3908) resolves the
        /// overload at 5894 and not the local-id one at 5883. The case names the
        /// part by its fixture name and this reads its uuid, so the recording
        /// carries a number the world generated nowhere; <c>"zero"</c> names the
        /// nil uuid, which resolves to no part and refuses the copy exactly as
        /// an unknown target does.
        /// </summary>
        UUID RayTarget(JsonNode node) =>
            node is JsonValue value && value.TryGetValue<string>(out var name)
                ? name switch
                {
                    "zero" => UUID.Zero,
                    _ => partNames.TryGetValue(name, out var part)
                        ? part.UUID
                        : throw new InvalidOperationException("the fixture names no part " + name),
                }
                : throw new InvalidOperationException("the case names no ray target");

        static bool Bool(JsonNode node) => node is not null && node.GetValue<bool>();

        JsonObject Snapshot()
        {
            var rows = new List<(string Uuid, JsonObject Row)>();
            foreach (var group in Scene.GetSceneObjectGroups())
                foreach (var part in group.Parts)
                    rows.Add((part.UUID.ToString(), new JsonObject
                    {
                        ["name"] = ownedParts.TryGetValue(part, out var name) ? name : null,
                        ["uuid"] = UuidLabel(part.UUID, part.LocalId),
                        ["crc"] = part.PseudoCRC,
                        ["word"] = (uint)part.UpdateFlag,
                        ["flags"] = (uint)part.Flags,
                    }));
            rows.Sort((x, y) => string.CompareOrdinal(x.Uuid, y.Uuid));
            var array = new JsonArray();
            foreach (var (_, row) in rows)
                array.Add(row);
            return new JsonObject { ["parts"] = array };
        }

        JsonObject RecordScene()
        {
            var list = Scene.GetSceneObjectGroups().ToList();
            list.Sort((x, y) => string.CompareOrdinal(
                UuidLabel(x.UUID, x.LocalId), UuidLabel(y.UUID, y.LocalId)));
            var groups = new JsonArray();
            foreach (var group in list)
            {
                var members = new JsonArray();
                foreach (var part in group.PartsInLinkOrder)
                    members.Add(RecordPart(part));
                groups.Add(new JsonObject
                {
                    ["name"] = groupNames.TryGetValue(group, out var name) ? name : null,
                    ["uuid"] = UuidLabel(group.UUID, group.LocalId),
                    ["local"] = group.LocalId,
                    ["prims"] = group.PrimCount,
                    ["owner"] = group.OwnerID.ToString(),
                    ["group"] = group.GroupID.ToString(),
                    ["selected"] = group.IsSelected,
                    ["changed"] = group.HasGroupChanged,
                    ["position"] = Vec(group.RootPart.GroupPosition),
                    ["rotation"] = Quat(group.GroupRotation),
                    ["members"] = members,
                });
            }
            return new JsonObject { ["groups"] = groups };
        }

        /// <summary>
        /// The part's uuid as the fixture records it. A part the operation
        /// generated carries a uuid from UUID.Random(), which differs on every
        /// run, so the fixture records those by their local id instead:
        /// "gen:&lt;local&gt;". Local ids come from the seeded counter and
        /// reproduce, and a generated group's label matches its root part's,
        /// because a group's uuid is its root part's uuid.
        /// </summary>
        string UuidLabel(UUID uuid, uint localId) =>
            fixtureUuids.Contains(uuid) ? uuid.ToString() : "gen:" + localId.ToString();

        JsonObject RecordPart(SceneObjectPart part) => new()
        {
            ["name"] = ownedParts.TryGetValue(part, out var name) ? name : null,
            ["uuid"] = UuidLabel(part.UUID, part.LocalId),
            ["local"] = part.LocalId,
            ["parent"] = part.ParentID,
            ["link_num"] = part.LinkNum,
            ["owner"] = part.OwnerID.ToString(),
            ["last_owner"] = part.LastOwnerID.ToString(),
            ["rezzer"] = part.RezzerID.ToString(),
            ["group"] = part.GroupID.ToString(),
            ["base_mask"] = part.BaseMask,
            ["owner_mask"] = part.OwnerMask,
            ["group_mask"] = part.GroupMask,
            ["everyone_mask"] = part.EveryoneMask,
            ["next_owner_mask"] = part.NextOwnerMask,
            ["sale_type"] = part.ObjectSaleType,
            ["sale_price"] = part.SalePrice,
            ["offset"] = Vec(part.OffsetPosition),
            ["offset_rotation"] = Quat(part.RotationOffset),
            ["group_position"] = Vec(part.GroupPosition),
            ["absolute"] = Vec(part.GetWorldPosition()),
            ["absolute_rotation"] = Quat(part.GetWorldRotation()),
            // SceneObjectPart.cs 2475 seeds a copy's crc from the clock, so a
            // generated part's number cannot reproduce; its word below still
            // says what the operation scheduled on it.
            ["crc"] = fixtureUuids.Contains(part.UUID) ? part.PseudoCRC : "clock",
            ["word"] = (uint)part.UpdateFlag,
            ["flags"] = (uint)part.Flags,
            ["rezzed"] = Rezzed(part),
            ["creation_date"] = part.CreationDate,
            ["linkset_data"] = LinksetDataRecord(part),
        };

        static JsonNode LinksetDataRecord(SceneObjectPart part)
        {
            if (part.LinksetData is null)
                return null;
            return new JsonObject
            {
                ["bytes_used"] = part.LinksetData.BytesUsed,
                ["entries"] = Program.EntriesOf(part.LinksetData),
            };
        }

        JsonObject RecordWire()
        {
            var clients = new JsonArray();
            clients.Add(ClientWire("owner", OwnerClient, ownerServer));
            clients.Add(ClientWire("stranger", StrangerClient, strangerServer));
            return new JsonObject { ["clients"] = clients };
        }

        JsonObject ClientWire(string who, LLClientView client, TestLLUDPServer server)
        {
            var packets = new JsonArray();
            foreach (var packet in server.PacketsSent)
            {
                switch (packet)
                {
                    case AlertMessagePacket alert:
                        packets.Add(new JsonObject
                        {
                            ["kind"] = "alert",
                            ["message"] = DecodeMessage(alert.AlertData.Message),
                        });
                        break;
                    case KillObjectPacket kill:
                        foreach (var block in kill.ObjectData)
                            packets.Add(new JsonObject { ["kind"] = "kill", ["local"] = block.ID });
                        break;
                    default:
                        packets.Add(new JsonObject { ["kind"] = packet.Type.ToString() });
                        break;
                }
            }
            server.PacketsSent.Clear();
            server.CategoriesSent.Clear();
            return new JsonObject
            {
                ["who"] = who,
                ["updates"] = DrainQueue(client, "m_entityUpdates", false),
                ["props"] = DrainQueue(client, "m_entityProps", true),
                ["packets"] = packets,
            };
        }

        void ClearWire()
        {
            DrainQueue(OwnerClient, "m_entityUpdates", false);
            DrainQueue(OwnerClient, "m_entityProps", true);
            DrainQueue(StrangerClient, "m_entityUpdates", false);
            DrainQueue(StrangerClient, "m_entityProps", true);
            ownerServer.PacketsSent.Clear();
            ownerServer.CategoriesSent.Clear();
            strangerServer.PacketsSent.Clear();
            strangerServer.CategoriesSent.Clear();
        }

        static JsonArray DrainQueue(LLClientView client, string field, bool props)
        {
            var queue = typeof(LLClientView)
                    .GetField(field, BindingFlags.Instance | BindingFlags.NonPublic)
                    ?.GetValue(client) as PriorityQueue
                ?? throw new InvalidOperationException("LLClientView." + field + " is missing");
            var rows = new List<(uint Local, uint Flags)>();
            while (queue.TryDequeue(out EntityUpdate update))
            {
                if (update?.Entity is null)
                    continue;
                rows.Add((update.Entity.LocalId, props ? (uint)update.PropsFlags : (uint)update.Flags));
            }
            rows.Sort((x, y) => x.Local != y.Local ? x.Local.CompareTo(y.Local) : x.Flags.CompareTo(y.Flags));
            var array = new JsonArray();
            foreach (var (local, flags) in rows)
                array.Add(new JsonObject { ["local"] = local, ["flags"] = flags });
            return array;
        }

        static string DecodeMessage(byte[] bytes)
        {
            int end = 0;
            while (end < bytes.Length && bytes[end] != 0)
                end++;
            return Encoding.UTF8.GetString(bytes, 0, end);
        }
    }

    // ------------------------------------------------------------- utilities

    static JsonNode Vec(Vector3 v) => Arr(D(v.X), D(v.Y), D(v.Z));

    static JsonNode Quat(Quaternion q) => Arr(D(q.X), D(q.Y), D(q.Z), D(q.W));

    static JsonNode EntriesOf(LinksetData data)
    {
        var entries = new JsonArray();
        foreach (var entry in data.Data)
        {
            entries.Add(new JsonObject
            {
                ["key"] = entry.Key,
                ["value"] = entry.Value.Value,
                ["protected"] = entry.Value.IsProtected(),
            });
        }
        return entries;
    }

    /// <summary>
    /// The rezzed date: the fixture date when it is one, "clock" when the
    /// operation stamped UtcNow (a duplicate root), "unset" otherwise.
    /// </summary>
    static string Rezzed(SceneObjectPart part)
    {
        DateTime date = part.Rezzed;
        if (date == default)
            return "unset";
        if (Math.Abs((DateTime.UtcNow - date).TotalMinutes) < 10)
            return "clock";
        return date.ToString("O");
    }

    /// <summary>`Scene.cs` 870 seeds the counter from Random.Shared.</summary>
    static void SeedIdentifiers(Scene scene)
    {
        var field = typeof(SceneBase).GetField(
            "m_lastAllocatedLocalId",
            BindingFlags.Instance | BindingFlags.NonPublic);
        if (field == null)
            throw new InvalidOperationException("SceneBase.m_lastAllocatedLocalId is missing");
        field.SetValue(scene, LocalIdBase);
    }
}

// Only service and viewer inputs are supplied. Unknown calls answer null so a
// stray parcel query cannot fail the fixture; the land methods above are the
// ones the operations reach.
public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}