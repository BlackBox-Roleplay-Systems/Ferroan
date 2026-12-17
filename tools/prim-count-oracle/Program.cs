// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q656 (P5.12f): parcel prim count observations from the pinned
// PrimCountModule. The row names these C# sites; every case builds a real
// scene over a recording land channel, adds real SceneObjectGroups, drives the
// state levers the module reads, and records what the module's own getters
// return per parcel. Nothing here reimplements the count.
//
//   Source/OpenSim.Region.CoreModules/World/Land/PrimCountModule.cs
//     (38-44 ParcelCounts, 68 m_Tainted, 81-91 AddRegion, 110-117
//      OnParcelPrimCountAdd, 167-219 AddObject, 253-411 the Get*Count
//      readers, 445-480 Recount)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (319 IsAttachment, 445-465 AttachmentPoint, 931 AbsolutePosition,
//      2907 AddPart, 3918 SetOwner, 5473 GetPartCount, 6777
//      GetSittingAvatarsCount)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (752 IsSelected, 2158 AddFlag, 5863 AddSittingAvatar)
//   Source/OpenSim.Framework/ILandChannel.cs (41 AllParcels, 57
//      GetLandObject(float, float))
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   (the file is identical at the Pin9 41f18f983bb2bfc82e033fed410d361ba57d5aa4
//   Jolt checkout, so the row's "against Pin9" holds by identity)
//
// AddObject skips an attachment (169) and a TemporaryOnRez root (171), needs
// GetLandObject(pos) non-null (175), and counts IsSelected ||
// GetSittingAvatarsCount() > 0 into Selected (209-210). SetOwner (3918) writes
// no taint, so the ownership case re-owns before the first read: the module is
// still tainted from init, the first getter recounts from ForEachSOG and reads
// the new owner — the fresh count Ferroan's on-read tally matches. The
// boundary-crossing move itself is driven end to end by the Rust frame test
// a_linkset_moved_across_the_boundary_moves_both_counts; the crossing case here
// pins the resulting per-parcel counts against the module.

using System.Net;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

namespace Ferroan.PrimCountOracle;

/// <summary>
/// Observations of <c>PrimCountModule</c>'s per-parcel counts at the pinned
/// revision, replayed by <c>crates/ferroan-scene</c>'s parcel tally test.
/// </summary>
public static class Program
{
    // The tail is hex-only: OpenMetaverse's UUID constructor parses every
    // character with HexToByte and answers FormatException otherwise.
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID RegionId = Id("01");
    static readonly UUID LandOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID OtherGroup = Id("f2");

    const int RegionSize = 256;
    const int Split = 128;

    static UUID ParcelGlobalId(string side) => side switch
    {
        "cover" => Id("c1"),
        "west" => Id("d1"),
        "east" => Id("e2"),
        _ => throw new InvalidOperationException("unknown parcel side " + side),
    };

    // ---------------------------------------------------------------- cases

    sealed class PartSpec
    {
        public float X, Y, Z;
        public PartSpec(float x, float y, float z) { X = x; Y = y; Z = z; }
    }

    sealed class ObjectSpec
    {
        public UUID Owner = LandOwner;
        public UUID? Group;
        // The owner the object is built with before an ownership case re-owns
        // it; null builds with Owner directly.
        public UUID? BuildAs;
        public List<PartSpec> Parts = new();
        public bool Temporary;
        public bool Selected;
        public bool Sitting;
        public int SittingPart; // index into Parts; 0 is the root
        public bool Attached;

        public ObjectSpec At(params PartSpec[] parts)
        {
            Parts.AddRange(parts);
            return this;
        }
    }

    sealed class ParcelSpec
    {
        public string Side;
        public UUID Owner;
        public UUID? Group;
        public ParcelSpec(string side, UUID owner, UUID? group = null)
        {
            Side = side;
            Owner = owner;
            Group = group;
        }
    }

    sealed class Case
    {
        public string Id;
        public string Summary;
        public string Layout = "cover";
        public List<ParcelSpec> Parcels = new();
        public List<ObjectSpec> Objects = new();

        public Case(string id, string summary, string layout, ParcelSpec[] parcels, ObjectSpec[] objects)
        {
            Id = id;
            Summary = summary;
            Layout = layout;
            Parcels.AddRange(parcels);
            Objects.AddRange(objects);
        }
    }

    static ObjectSpec Obj(UUID owner, UUID? group = null) => new() { Owner = owner, Group = group };

    static readonly Case[] Cases =
    [
        new("owner-group-others-buckets",
            "The three buckets: the parcel owner's prim counts as Owner, a "
            + "stranger's prim in the parcel's group counts as Group, and a "
            + "stranger's prim with no group match counts as Others.",
            "cover",
            [new ParcelSpec("cover", LandOwner, ParcelGroup)],
            [
                Obj(LandOwner).At(new PartSpec(10, 10, 30)),
                Obj(Stranger, ParcelGroup).At(new PartSpec(20, 10, 30)),
                Obj(Stranger).At(new PartSpec(30, 10, 30)),
            ]),
        new("group-bucket-needs-parcel-group",
            "The Group bucket needs a parcel group: with the parcel group nil, "
            + "a group-tagged prim falls to Others (the !GroupID.IsZero guard).",
            "cover",
            [new ParcelSpec("cover", LandOwner, null)],
            [Obj(Stranger, ParcelGroup).At(new PartSpec(10, 10, 30))]),
        new("selected-counts",
            "A selected prim adds its part count to Selected; an unselected one "
            + "does not.",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [
                new ObjectSpec { Owner = LandOwner, Selected = true }.At(new PartSpec(10, 10, 30)),
                new ObjectSpec { Owner = LandOwner }.At(new PartSpec(20, 10, 30)),
            ]),
        new("sitting-counts-as-selected",
            "A sitting avatar counts the prim as selected (AddObject 209-210, "
            + "GetSittingAvatarsCount > 0) without it being selected.",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [new ObjectSpec { Owner = LandOwner, Sitting = true }.At(new PartSpec(10, 10, 30))]),
        new("sitting-on-child-counts",
            "GetSittingAvatarsCount counts a sitter on any part, so a sitter on "
            + "a child of a two-part linkset selects the whole group (Selected += 2).",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [new ObjectSpec { Owner = LandOwner, Sitting = true, SittingPart = 1 }
                .At(new PartSpec(10, 10, 30), new PartSpec(12, 10, 30))]),
        new("attachment-not-counted",
            "An attachment is not counted (AddObject 169-170 skips IsAttachment): "
            + "it reaches no bucket and not the total or the simwide total.",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [new ObjectSpec { Owner = LandOwner, Attached = true }.At(new PartSpec(10, 10, 30))]),
        new("temporary-not-counted",
            "A TemporaryOnRez root is not counted (AddObject 171-172).",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [new ObjectSpec { Owner = LandOwner, Temporary = true }.At(new PartSpec(10, 10, 30))]),
        new("ownership-change-before-read",
            "A buy's SetOwner moves the count: the prim is built owned by a "
            + "stranger and re-owned to the parcel owner before the first read, "
            + "so the tainted module recounts from the new owner (SetOwner "
            + "itself writes no taint at the pin).",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [new ObjectSpec { Owner = LandOwner, BuildAs = Stranger }.At(new PartSpec(10, 10, 30))]),
        new("simwide-sums-across-parcels",
            "The simwide total is keyed by land owner and sums across parcels: "
            + "one prim on each of two parcels the same owner holds gives each "
            + "parcel a SimWideTotalPrims of 2.",
            "east-west",
            [new ParcelSpec("west", LandOwner), new ParcelSpec("east", LandOwner)],
            [
                Obj(Stranger).At(new PartSpec(10, 10, 30)),
                Obj(Stranger).At(new PartSpec(200, 10, 30)),
            ]),
        new("linkset-crosses-boundary",
            "A two-part linkset on the east parcel counts 2 there and 0 on the "
            + "west. The move across the boundary is driven end to end by the "
            + "Rust frame test; this pins the resulting per-parcel counts.",
            "east-west",
            [new ParcelSpec("west", LandOwner), new ParcelSpec("east", LandOwner)],
            [Obj(LandOwner).At(new PartSpec(200, 10, 30), new PartSpec(202, 10, 30))]),
        new("linkset-counts-once",
            "A two-part linkset counts once, at its root's parcel, with its "
            + "member count (GetPartCount).",
            "cover",
            [new ParcelSpec("cover", LandOwner)],
            [Obj(LandOwner).At(new PartSpec(10, 10, 30), new PartSpec(12, 10, 30))]),
    ];

    // ---------------------------------------------------------------- observe

    static JsonObject Observe(Case c)
    {
        // The location must clear the hypergrid reserve at Scene.cs 2425, as
        // the sibling scene-building oracles' do.
        var scene = new SceneHelpers().SetupScene("PrimCountFixture", RegionId, 1000, 1000);
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        var parcels = c.Parcels.Select(p => MakeParcel(p)).ToList();
        scene.LandChannel = MakeLandChannel(c.Layout, parcels);

        var module = new PrimCountModule();
        module.Initialise(new IniConfigSource());
        module.AddRegion(scene);

        foreach (var o in c.Objects)
            AddObject(scene, o);

        var counts = new JsonArray();
        foreach (var p in c.Parcels)
        {
            UUID gid = ParcelGlobalId(p.Side);
            counts.Add(new JsonObject
            {
                ["side"] = p.Side,
                ["owner"] = module.GetOwnerCount(gid),
                ["group"] = module.GetGroupCount(gid),
                ["others"] = module.GetOthersCount(gid),
                ["selected"] = module.GetSelectedCount(gid),
                ["total"] = module.GetTotalCount(gid),
                ["simulator"] = module.GetSimulatorCount(gid),
            });
        }

        var parcelNodes = new JsonArray();
        foreach (var p in c.Parcels)
        {
            parcelNodes.Add(new JsonObject
            {
                ["side"] = p.Side,
                ["globalId"] = ParcelGlobalId(p.Side).ToString(),
                ["owner"] = p.Owner.ToString(),
                ["group"] = p.Group?.ToString(),
            });
        }
        var objectNodes = new JsonArray();
        foreach (var o in c.Objects)
        {
            var partNodes = new JsonArray();
            foreach (var part in o.Parts)
                partNodes.Add(new JsonArray { part.X, part.Y, part.Z });
            objectNodes.Add(new JsonObject
            {
                ["owner"] = o.Owner.ToString(),
                ["group"] = o.Group?.ToString(),
                ["parts"] = partNodes,
                ["temporary"] = o.Temporary,
                ["selected"] = o.Selected,
                ["sitting"] = o.Sitting,
                ["attached"] = o.Attached,
            });
        }

        return new JsonObject
        {
            ["id"] = c.Id,
            ["summary"] = c.Summary,
            ["layout"] = c.Layout,
            ["parcels"] = parcelNodes,
            ["objects"] = objectNodes,
            ["counts"] = counts,
        };
    }

    static ILandObject MakeParcel(ParcelSpec p)
    {
        var land = new LandData
        {
            GlobalID = ParcelGlobalId(p.Side),
            LocalID = p.Side == "east" ? 2 : 1,
            Name = p.Side,
            OwnerID = p.Owner,
            GroupID = p.Group ?? UUID.Zero,
            IsGroupOwned = false,
        };
        return InputProxy.For<ILandObject>((m, _) => m switch
        {
            "get_LandData" => land,
            _ => null,
        });
    }

    static ILandChannel MakeLandChannel(string layout, List<ILandObject> parcels) =>
        InputProxy.For<ILandChannel>((m, a) => m switch
        {
            "AllParcels" => parcels,
            "GetLandObject" or "GetLandObjectClippedXY" => At(layout, parcels, a),
            _ => null,
        });

    static ILandObject At(string layout, List<ILandObject> parcels, object[] a)
    {
        if (!TryPoint(a, out float x, out float y))
            return null;
        if (x < 0 || y < 0 || x >= RegionSize || y >= RegionSize)
            return null;
        if (layout == "east-west")
            return x < Split ? parcels[0] : parcels[1];
        return parcels[0];
    }

    static bool TryPoint(object[] a, out float x, out float y)
    {
        x = y = 0;
        if (a.Length == 2)
        {
            if (a[0] is float fx && a[1] is float fy) { x = fx; y = fy; return true; }
            if (a[0] is double dx && a[1] is double dy) { x = (float)dx; y = (float)dy; return true; }
            if (a[0] is int ix && a[1] is int iy) { x = ix; y = iy; return true; }
        }
        else if (a.Length == 1 && a[0] is Vector3 v)
        {
            x = v.X; y = v.Y; return true;
        }
        return false;
    }

    static SceneObjectPart NewPart(PartSpec ps, UUID owner, UUID? group, bool temporary)
    {
        var shape = PrimitiveBaseShape.CreateBox();
        shape.TextureEntry = null;
        var part = new SceneObjectPart(
            owner,
            shape,
            new Vector3(ps.X, ps.Y, ps.Z),
            Quaternion.Identity,
            Vector3.Zero)
        {
            Name = "count-" + owner + "-" + ps.X,
        };
        if (group is { } g)
            part.GroupID = g;
        if (temporary)
            part.AddFlag(PrimFlags.TemporaryOnRez);
        return part;
    }

    static void AddObject(Scene scene, ObjectSpec o)
    {
        UUID owner = o.BuildAs ?? o.Owner;
        var root = NewPart(o.Parts[0], owner, o.Group, o.Temporary);
        var group = new SceneObjectGroup(root);
        for (int i = 1; i < o.Parts.Count; i++)
            group.AddPart(NewPart(o.Parts[i], owner, o.Group, false));
        if (o.Selected)
            root.IsSelected = true;
        if (o.Attached)
            group.AttachmentPoint = 4;
        if (!scene.AddNewSceneObject(group, true))
            throw new InvalidOperationException("the scene refused " + o.Owner);
        if (o.Sitting)
        {
            int idx = o.SittingPart >= 0 && o.SittingPart < group.Parts.Length ? o.SittingPart : 0;
            Seat(group.Parts[idx]);
        }
        if (o.BuildAs is { } from && !from.Equals(o.Owner))
            group.SetOwner(o.Owner, UUID.Zero);
    }

    /// <summary>
    /// Seats an uninitialized presence on <paramref name="part"/>. AddSittingAvatar
    /// (SceneObjectPart.cs 5863) reads only the presence's UUID — a struct that
    /// defaults to Zero — and adds it to the part's and the group's sitting set,
    /// so a default-constructed instance is enough for GetSittingAvatarsCount.
    /// </summary>
    static void Seat(SceneObjectPart part)
    {
        var presence = System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        var method = typeof(SceneObjectPart).GetMethod(
            "AddSittingAvatar",
            BindingFlags.Instance | BindingFlags.NonPublic);
        if (method is null)
            throw new InvalidOperationException("AddSittingAvatar not found");
        method.Invoke(part, new object[] { presence });
    }

    // ---------------------------------------------------------------- main

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: PrimCountOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        var previousFire = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        try
        {
            return Run(args);
        }
        finally
        {
            Util.FireAndForgetMethod = previousFire;
        }
    }

    static int Run(string[] args)
    {
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            var observed = Cases.Select(Observe).ToArray();
            count = observed.Length;
            var fixture = new JsonObject
            {
                ["revision"] = args[3],
                ["regionSize"] = RegionSize,
                ["cases"] = new JsonArray(observed.ToArray()),
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"prim-count: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"prim-count: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("prim-count: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"prim-count: {count} cases {args[0]} passed");
        return 0;
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}