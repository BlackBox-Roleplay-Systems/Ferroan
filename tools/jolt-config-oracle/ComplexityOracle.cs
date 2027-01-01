// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// [Jolt] MaxPhysicalComplexity (P3.61, Q181) at the pinned revision, on both
// layers the row closes on. The module layer drives a bare JoltScene
// directly, built the way MeshShapesTodayHelpers.NewScene builds one with
// the limit set: the count a prim keeps (a plain box, sphere or cylinder 1,
// a hollow box 4, a torus 12, a CONVEX hollow 1, a shape type NONE 0, and 1
// for a hollow box that is not physical — its triangle mesh), the linkset
// total
// ObjectComplexity counts and that the same total is seen from a child, and
// every trigger that can carry a compound past the limit — the end of
// building, the part made physical, a linkset built part by part, parts
// arriving one by one, a part linked into a physical object, a shape or a
// shape type change — each heard as the "(N of L convex hulls)" detail
// RaiseComplexityError carries, with the controls (at the limit, not
// physical, no limit) silent, and the setting itself read back (the default
// 0, a whole number, a negative clamped to 0 with a warning). The framework
// layer runs real Scene objects on the Jolt engine with a DispatchProxy
// IDialogModule that records SendAlertToUser: llSetStatus and PRIM_PHYSICS
// through a child, the cut count, a NONE part, the build tool's flag update
// and its told mark, rez at and over the limit, region load, a sixth part
// linked into a physical group, a shape change that does not come back when
// the count drops, no limit, the cost sums, and — Q889 (P4.G8.4a), the spin of
// a physical root — the public `AngularVelocity` on a physical root and on a
// child of the same group, with the part's copy, the actor's cache and whether
// the part holds a body recorded after each, then an impulse and one step. Two
// reads must match. It writes fixtures/jolt-record/complexity.txt. The pinned
// checkout is not modified.

using System.Globalization;
using System.Reflection;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Meshing;
using OpenSim.Region.PhysicsModules.SharedBase;
using OpenSim.Services.Interfaces;
using RegionInfo = OpenSim.Framework.RegionInfo;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    const int CxMapSize = 256;
    const float CxGround = 25f;
    const float CxWater = 20f;
    const float CxHeartbeat = 1f / 11f;

    /// <summary>The middle of the 256 m map, 3 m over the flat terrain the
    /// scene is built with: a framework case's linkset stands here when the
    /// case needs it somewhere the region border does not reach. A linkset
    /// left at the construction zero stands on the border at X=0, Y=0, and the
    /// engine does not treat the border as it treats the interior (Q975,
    /// `docs/found/Q975.md`). Nothing in the recording carries a position, so
    /// this is a construction input and not a recorded figure.</summary>
    static readonly Vector3 CxInterior = new Vector3(128f, 128f, 28f);

    const byte CxPrim = (byte)PhysShapeType.prim;
    const byte CxConvex = (byte)PhysShapeType.convex;
    const byte CxNone = (byte)PhysShapeType.none;

    // ------------------------------------------------------------------ the shapes

    /// <summary>The "hollow box 0.5" recipe of PrimHullProbeShapes: the square
    /// profile with the half hole, four cells at a metre (JoltScene.cs
    /// CookPrimCellsShared).</summary>
    static PrimitiveBaseShape CxHollowBox() => CxProbe(ProfileShape.Square, 0.5f, false, 100, 100);

    /// <summary>The "torus" recipe: the circle profile swept on the Curve1
    /// path at the 100 / 175 scales, twelve hulls at a metre.</summary>
    static PrimitiveBaseShape CxTorus() => CxProbe(ProfileShape.Circle, 0f, true, 100, 175);

    /// <summary>PrimHullProbeShapes Spec.Build with the fields the complexity
    /// tests leave at their defaults: a box with the profile and path set the
    /// way the recipe sets them, the cuts and the twist at zero.</summary>
    static PrimitiveBaseShape CxProbe(ProfileShape profile, float hollow, bool circular, byte scaleX, byte scaleY)
    {
        PrimitiveBaseShape pbs = PrimitiveBaseShape.CreateBox();
        pbs.PathCurve = (byte)(circular ? Extrusion.Curve1 : Extrusion.Straight);
        pbs.ProfileShape = profile;
        pbs.HollowShape = HollowShape.Same;
        pbs.ProfileBegin = 0;
        pbs.ProfileEnd = 0;
        pbs.ProfileHollow = (ushort)MathF.Round(hollow * 50000f);
        pbs.PathBegin = 0;
        pbs.PathEnd = 0;
        pbs.PathTwist = 0;
        pbs.PathTwistBegin = 0;
        pbs.PathRevolutions = 0;
        pbs.PathScaleX = scaleX;
        pbs.PathScaleY = scaleY;
        pbs.SculptEntry = false;
        return pbs;
    }

    static PrimitiveBaseShape CxShape(string kind) => kind switch
    {
        "box" => PrimitiveBaseShape.CreateBox(),
        "sphere" => PrimitiveBaseShape.CreateSphere(),
        "hollow-box" => CxHollowBox(),
        "torus" => CxTorus(),
        _ => throw new InvalidOperationException("unknown kind " + kind),
    };

    // ------------------------------------------------------------------ the text

    static string ComplexityText()
    {
        string first = CaptureComplexity();
        string second = CaptureComplexity();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException(CxDifference(first, second));
        return first;
    }

    /// <summary>What the two reads disagreed about: the first line that differs,
    /// its number, and both of its values. A run that fails says which figure
    /// moved and to what, which a bare "differed between two reads" does not;
    /// the text carries no path, so <c>RejectMachinePaths</c> has nothing here
    /// to refuse.</summary>
    static string CxDifference(string first, string second)
    {
        string[] a = first.Split('\n');
        string[] b = second.Split('\n');
        int common = Math.Min(a.Length, b.Length);
        for (int i = 0; i < common; i++)
        {
            if (string.Equals(a[i], b[i], StringComparison.Ordinal))
                continue;
            return "complexity recording differed between two reads at line "
                + (i + 1).ToString(CultureInfo.InvariantCulture) + " of "
                + a.Length.ToString(CultureInfo.InvariantCulture) + " and "
                + b.Length.ToString(CultureInfo.InvariantCulture) + ": first \"" + a[i]
                + "\" second \"" + b[i] + "\"";
        }
        return "complexity recording differed between two reads in length: "
            + a.Length.ToString(CultureInfo.InvariantCulture) + " lines and "
            + b.Length.ToString(CultureInfo.InvariantCulture) + "; the first "
            + common.ToString(CultureInfo.InvariantCulture) + " agree, then first \""
            + CxLineAt(a, common) + "\" second \"" + CxLineAt(b, common) + "\"";
    }

    static string CxLineAt(string[] lines, int index) =>
        index < lines.Length ? lines[index] : "<end of text>";

    static string CaptureComplexity()
    {
        var text = new StringBuilder("format 1\n");
        text.Append("scenario complexity\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source JoltPrim.cs 57 269-277 283-291 294-304 306-316 318-332 339-341 422 448 574 678-727 1151-1163 1185 1594-1605 1993-2042 2199-2208 2242-2260\n");
        text.Append("scene JoltScene.cs 92 160 2743-2746 2786-2797 3107-3118\n");
        text.Append("group SceneObjectGroup.cs 3452-3478 3462-3465 3484-3491 3528-3534 3536-3544 3579-3590 5311-5322 5324-5395\n");
        text.Append("part SceneObjectPart.cs 1076-1083 1097-1120 2298-2307 3178-3181 3508\n");
        text.Append("api LSLSystemAPI.cs 11211-11226\n");
        text.Append("dialog DialogModule.cs 94-98\n");
        text.Append("client LLClientView.cs 3232-3243\n");
        text.Append("util Util.cs 2851-2868\n");
        text.Append("config JoltConfig.cs 110-113 286\n");
        text.Append("terrain 41C80000\n");
        CxConfig(text);
        CxTriggers(text);
        CxControls(text);
        CxCounts(text);
        CxFramework(text);
        return text.ToString().Replace("\r\n", "\n");
    }

    // ------------------------------------------------------------------ the setting

    /// <summary>JoltConfig.FromConfig is internal (JoltConfig.cs 199) and the
    /// oracle is not the test assembly, so it is reached by reflection: the
    /// default, a whole number, and a negative clamped to 0 with a warning
    /// naming the key (286, the 0..1000000 bounds).</summary>
    static void CxConfig(StringBuilder text)
    {
        foreach ((string name, string raw) in new[] { ("default", (string)null), ("set", "256"), ("negative", "-3") })
        {
            var source = new IniConfigSource();
            if (raw != null)
                source.AddConfig("Jolt").Set("MaxPhysicalComplexity", raw);
            var warnings = new List<string>();
            object config = CxFromConfig(source, warnings);
            int value = (int)Member(config, "MaxPhysicalComplexity");
            bool warned = warnings.Any(w => w.Contains("MaxPhysicalComplexity", StringComparison.Ordinal));
            // The raw text the replay re-parses: `-` for the key absent.
            text.Append("config ").Append(name).Append(" raw ").Append(raw ?? "-")
                .Append(" value ").Append(value)
                .Append(" warns ").Append(warned ? 1 : 0).Append('\n');
        }
    }

    static object CxFromConfig(IConfigSource source, List<string> warnings)
    {
        Type type = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltConfig")
            ?? throw new InvalidOperationException("JoltConfig is missing");
        MethodInfo method = type.GetMethod("FromConfig", BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("FromConfig is missing");
        return method.Invoke(null, new object[] { source, warnings })
            ?? throw new InvalidOperationException("FromConfig answered null");
    }

    // ------------------------------------------------------------------ the module layer

    /// <summary>One module run at one limit: a fresh Jolt scene at the pin's
    /// recipe with the setting — the scene the upstream count and trigger
    /// tests build with <c>NewScene(Scratch(), ("MaxPhysicalComplexity", ...))</c>
    /// — and the case's work driving the actors' setters, as those tests do.
    /// The checks fire on the setters themselves; no heartbeat steps, and the
    /// heard lines land where the engine delivers them, after the setter that
    /// raised them.</summary>
    static void CxModuleRun(StringBuilder text, string name, int limit, Action<CxNotes> work)
    {
        var notes = new CxNotes(CxNewScene(limit));
        try
        {
            work(notes);
        }
        finally
        {
            notes.Scene.Dispose();
        }
        foreach (string line in notes.Lines)
            text.Append(line).Append('\n');
    }

    /// <summary>The notes of one run: the lines in order, the local id
    /// counter the upstream tests keep at 43000, and the adds that record a
    /// shape recipe line and return the actor's local id. JoltPrim is
    /// internal at the pin, so the actors are held as the module's public
    /// base — whose event, link and setters the upstream tests drive — and
    /// the internal members are read by reflection.</summary>
    sealed class CxNotes
    {
        public readonly List<string> Lines = new();
        public readonly JoltScene Scene;
        readonly Dictionary<uint, PhysicsActor> actors = new();
        uint next = 43000;

        public CxNotes(JoltScene scene)
        {
            Scene = scene;
        }

        public uint Add(string kind, Vector3 at, bool physical, byte shapeType)
        {
            uint local = next++;
            PrimitiveBaseShape pbs = CxShape(kind);
            Lines.Add($"shape {local} kind {kind} profile {pbs.ProfileCurve} path {pbs.PathCurve} begin {pbs.ProfileBegin} end {pbs.ProfileEnd} hollow {pbs.ProfileHollow} physical {(physical ? 1 : 0)} convex {(shapeType == CxConvex ? 1 : 0)} size {F(1f)} {F(1f)} {F(1f)} pos {F(at.X)} {F(at.Y)} {F(at.Z)} scale {pbs.PathScaleX} {pbs.PathScaleY}");
            actors[local] = Scene.AddPrimShape("prim", pbs, at, Vector3.One,
                Quaternion.Identity, physical, false, shapeType, local);
            return local;
        }

        public PhysicsActor Actor(uint local) => actors[local];

        public void Listen(uint local)
        {
            Actor(local).OnComplexityError += detail =>
                Lines.Add("heard " + local.ToString(CultureInfo.InvariantCulture) + " " + detail);
        }

        public void Step(string line) => Lines.Add(line);

        /// <summary>The setters the upstream tests drive: the building flag,
        /// the physical flag, the link, the shape and the shape type.</summary>
        public void Building(uint local, bool value) => Actor(local).Building = value;

        public void IsPhysical(uint local, bool value) => Actor(local).IsPhysical = value;

        public void Link(uint child, uint root) => Actor(child).link(Actor(root));

        public void Shape(uint local, PrimitiveBaseShape pbs) => Actor(local).Shape = pbs;

        public void ShapeType(uint local, byte shapeType) => Actor(local).PhysicsShapeType = shapeType;

        public void Count(uint local)
        {
            Lines.Add("count " + local.ToString(CultureInfo.InvariantCulture) + " "
                + (int)Member(Actor(local), "ComplexityCount"));
        }

        public void Object(uint local, string prefix)
        {
            Lines.Add(prefix + " " + CxObjectComplexity(Actor(local)));
        }
    }

    /// <summary>ObjectComplexity is internal (JoltPrim.cs 295); the oracle is
    /// not the test assembly, so it is invoked by reflection on the actor's
    /// runtime type.</summary>
    static int CxObjectComplexity(PhysicsActor actor)
    {
        MethodInfo method = actor.GetType().GetMethod(
            "ObjectComplexity", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        if (method == null)
            throw new InvalidOperationException("ObjectComplexity is missing");
        return (int)method.Invoke(actor, null);
    }

    /// <summary>Every way the count can pass the limit, at limit 10: the new
    /// physical prim that says so when building ends and not before; the part
    /// made physical, at once unless the object is being built; the linkset
    /// built part by part, counted at the end of the building; the parts
    /// arriving one by one in a physical object, as soon as the count is over
    /// and growing; the part linked into a physical object; and the shape or
    /// shape type change (PhysicalComplexityTests.cs).</summary>
    static void CxTriggers(StringBuilder text)
    {
        CxModuleRun(text, "complexity-triggers", 10, notes =>
        {
            notes.Lines.Add("case new-physical-torus limit 10");
            uint torus = notes.Add("torus", new Vector3(60f, 128f, 28f), true, CxPrim);
            notes.Listen(torus);
            notes.Step($"step building {torus} 0");
            notes.Building(torus, false);

            notes.Lines.Add("case made-physical-lone limit 10");
            uint lone = notes.Add("torus", new Vector3(90f, 128f, 28f), false, CxPrim);
            notes.Listen(lone);
            notes.Step($"step isphysical {lone} 1");
            notes.IsPhysical(lone, true);

            notes.Lines.Add("case made-physical-while-building limit 10");
            uint building = notes.Add("torus", new Vector3(120f, 128f, 28f), false, CxPrim);
            notes.Listen(building);
            notes.Step($"step building {building} 1");
            notes.Building(building, true);
            notes.Step($"step isphysical {building} 1");
            notes.IsPhysical(building, true);
            notes.Step($"step building {building} 0");
            notes.Building(building, false);

            notes.Lines.Add("case built-part-by-part limit 10");
            uint root = notes.Add("box", new Vector3(150f, 128f, 28f), false, CxPrim);
            notes.Listen(root);
            notes.Step($"step building {root} 1");
            notes.Building(root, true);
            notes.Step($"step isphysical {root} 1");
            notes.IsPhysical(root, true);
            for (int n = 1; n <= 3; n++)
            {
                uint part = notes.Add("hollow-box", new Vector3(150f, 128f + 1.5f * n, 28f), false, CxPrim);
                notes.Step($"step building {part} 1");
                notes.Building(part, true);
                notes.Step($"step isphysical {part} 1");
                notes.IsPhysical(part, true);
                notes.Step($"step link {part} {root}");
                notes.Link(part, root);
            }
            notes.Step($"step building {root} 0");
            notes.Building(root, false);

            notes.Lines.Add("case parts-arriving limit 10");
            uint arrive = notes.Add("box", new Vector3(180f, 128f, 28f), true, CxPrim);
            notes.Listen(arrive);
            uint a = notes.Add("hollow-box", new Vector3(180f, 129.5f, 28f), true, CxPrim);
            uint b = notes.Add("hollow-box", new Vector3(180f, 131f, 28f), true, CxPrim);
            uint c = notes.Add("hollow-box", new Vector3(180f, 132.5f, 28f), true, CxPrim);
            notes.Step($"step link {a} {arrive}");
            notes.Link(a, arrive);
            notes.Step($"step link {b} {arrive}");
            notes.Link(b, arrive);
            notes.Step($"step link {c} {arrive}");
            notes.Link(c, arrive);

            notes.Lines.Add("case linked-into-physical limit 10");
            uint host = notes.Add("box", new Vector3(210f, 128f, 28f), true, CxPrim);
            uint child = notes.Add("hollow-box", new Vector3(210f, 129.5f, 28f), true, CxPrim);
            notes.Step($"step link {child} {host}");
            notes.Link(child, host);
            notes.Step($"step building {host} 0");
            notes.Building(host, false);
            notes.Listen(host);
            uint ok = notes.Add("box", new Vector3(210f, 131f, 28f), true, CxPrim);
            notes.Step($"step link {ok} {host}");
            notes.Link(ok, host);
            uint big = notes.Add("torus", new Vector3(210f, 132.5f, 28f), true, CxPrim);
            notes.Step($"step link {big} {host}");
            notes.Link(big, host);

            notes.Lines.Add("case shape-and-type-change limit 10");
            uint shape = notes.Add("box", new Vector3(240f, 128f, 28f), true, CxPrim);
            notes.Listen(shape);
            notes.Step($"step shape {shape} torus");
            notes.Shape(shape, CxTorus()); // 1 -> 12

            uint type = notes.Add("hollow-box", new Vector3(255f, 128f, 28f), true, CxConvex);
            notes.Listen(type);
            notes.Step($"step shapetype {type} prim");
            notes.ShapeType(type, CxPrim); // 1 -> 4: under the limit

            uint typeOver = notes.Add("torus", new Vector3(270f, 128f, 28f), true, CxConvex);
            notes.Listen(typeOver);
            notes.Step($"step shapetype {typeOver} prim");
            notes.ShapeType(typeOver, CxPrim); // 1 -> 12
        });
    }

    /// <summary>What is not refused, at limit 12: the object at the limit and
    /// the one that is not physical (PhysicalComplexityTests.cs).</summary>
    static void CxControls(StringBuilder text)
    {
        CxModuleRun(text, "complexity-controls", 12, notes =>
        {
            notes.Lines.Add("case at-limit limit 12");
            uint at = notes.Add("torus", new Vector3(60f, 128f, 28f), false, CxPrim);
            notes.Listen(at);
            notes.Step($"step isphysical {at} 1");
            notes.IsPhysical(at, true);
            notes.Step($"step building {at} 0");
            notes.Building(at, false);

            notes.Lines.Add("case not-physical limit 12");
            uint idle = notes.Add("hollow-box", new Vector3(90f, 128f, 28f), false, CxPrim);
            notes.Listen(idle);
            notes.Step($"step building {idle} 0");
            notes.Building(idle, false);
            notes.Step($"step shape {idle} torus");
            notes.Shape(idle, CxTorus());
        });
    }

    /// <summary>The count and the object total, at no limit: every prim the
    /// upstream count test names, the linkset total seen from the root and
    /// from a child, and the no-limit control (PhysicalComplexityTests.cs).
    /// The physics cost the actor reports is the same count as a float
    /// (PhysicsCost => ComplexityCount, 276); the recording carries the
    /// counts, and the framework section the sums.</summary>
    static void CxCounts(StringBuilder text)
    {
        CxModuleRun(text, "complexity-counts", 0, notes =>
        {
            notes.Lines.Add("case counts limit 0");
            uint box = notes.Add("box", new Vector3(60f, 128f, 28f), true, CxPrim);
            notes.Count(box);
            uint sphere = notes.Add("sphere", new Vector3(63f, 128f, 28f), true, CxPrim);
            notes.Count(sphere);
            uint hollow = notes.Add("hollow-box", new Vector3(66f, 128f, 28f), true, CxPrim);
            notes.Count(hollow);
            uint torus = notes.Add("torus", new Vector3(69f, 128f, 28f), true, CxPrim);
            notes.Count(torus);
            uint convex = notes.Add("hollow-box", new Vector3(72f, 128f, 28f), true, CxConvex);
            notes.Count(convex);
            uint none = notes.Add("hollow-box", new Vector3(75f, 128f, 28f), true, CxPrim);
            notes.Step($"step shapetype {none} none");
            notes.ShapeType(none, CxNone);
            notes.Count(none);
            uint idle = notes.Add("hollow-box", new Vector3(78f, 128f, 28f), false, CxPrim);
            notes.Count(idle);

            notes.Lines.Add("case object limit 0");
            uint root = notes.Add("box", new Vector3(120f, 128f, 28f), true, CxPrim);
            uint a = notes.Add("hollow-box", new Vector3(120f, 129.5f, 28f), true, CxPrim);
            uint b = notes.Add("torus", new Vector3(120f, 131f, 28f), true, CxPrim);
            uint c = notes.Add("hollow-box", new Vector3(120f, 132.5f, 28f), true, CxPrim);
            notes.Step($"step shapetype {c} none");
            notes.ShapeType(c, CxNone);
            notes.Step($"step link {a} {root}");
            notes.Link(a, root);
            notes.Step($"step link {b} {root}");
            notes.Link(b, root);
            notes.Step($"step link {c} {root}");
            notes.Link(c, root);
            notes.Object(root, $"object {root}");
            notes.Object(a, $"object-child {a}");

            notes.Lines.Add("case no-limit limit 0");
            uint free = notes.Add("torus", new Vector3(180f, 128f, 28f), true, CxPrim);
            notes.Listen(free);
            notes.Step($"step building {free} 0");
            notes.Building(free, false);
            notes.Step($"step shape {free} torus");
            notes.Shape(free, CxTorus());
        });
    }

    // ------------------------------------------------------------------ the framework layer

    /// <summary>The framework cases, each on its own region: a real Scene on
    /// the Jolt engine with the alert proxy registered (PhysicalComplexity-
    /// SceneTests.cs, plus the row's own no-recovery case). The SceneHelpers
    /// the upstream tests use need the test assembly, so the region is built
    /// the way PhysicsEnabledOracle builds one, and the groups the way
    /// SceneHelpers.CreateSceneObject builds them.</summary>
    static void CxFramework(StringBuilder text)
    {
        CxFrame(text, "llsetstatus", 5, 0x10, r =>
        {
            r.Group(0x10, 5);
            r.Group(0x20, 6);
            r.Add(0x10);
            r.Physics(0x10, -1, true);
            r.Add(0x20);
            r.Physics(0x20, -1, true);
            r.State(0x10);
            r.State(0x20);
            r.Alerts();
        });

        CxFrame(text, "prim-physics-child", 5, 0x30, r =>
        {
            r.Group(0x30, 6);
            r.Add(0x30);
            r.Physics(0x30, 1, true);
            r.State(0x30);
            r.Alerts();
        });

        CxFrame(text, "hollow", 5, 0x40, r =>
        {
            r.Group(0x40, 1);
            r.Group(0x50, 2);
            r.Add(0x40);
            r.Shape(0x40, 0, "hollow-box");
            r.Recook(0x40, 0);
            r.Physics(0x40, -1, true);
            r.State(0x40);
            r.Add(0x50);
            r.Shape(0x50, 0, "hollow-box");
            r.Recook(0x50, 0);
            r.Shape(0x50, 1, "hollow-box");
            r.Recook(0x50, 1);
            r.Physics(0x50, -1, true);
            r.State(0x50);
            r.Alerts();
        });

        CxFrame(text, "none-part", 5, 0x60, r =>
        {
            r.Group(0x60, 6);
            r.Add(0x60);
            r.ShapeType(0x60, 1, "none");
            r.Physics(0x60, -1, true);
            r.State(0x60);
            r.Alerts();
        });

        CxFrame(text, "build-tool", 5, 0x70, r =>
        {
            r.Group(0x70, 6);
            r.Add(0x70);
            r.UpdateFlags(0x70, true, false, false, false);
            r.State(0x70);
            r.Alerts();
        });

        CxFrame(text, "rez", 5, 0x80, r =>
        {
            r.Group(0x80, 6);
            r.Group(0x90, 5);
            r.AddFlag(0x80);
            r.AddFlag(0x90);
            r.Add(0x80);
            r.Add(0x90);
            r.State(0x80);
            r.State(0x90);
            r.Alerts();
        });

        CxFrame(text, "region-load", 5, 0xA0, r =>
        {
            r.Group(0xA0, 7);
            r.AddFlag(0xA0);
            r.Restore(0xA0);
            r.State(0xA0);
            r.Alerts();
        });

        CxFrame(text, "link-sixth", 5, 0xB0, r =>
        {
            r.Group(0xB0, 5);
            r.Group(0xC0, 1);
            r.Add(0xB0);
            r.Physics(0xB0, -1, true);
            r.State(0xB0);
            r.Add(0xC0);
            r.Link(0xB0, 0xC0);
            r.State(0xB0);
            r.Alerts();
        });

        CxFrame(text, "shape-change-and-back", 5, 0xD0, r =>
        {
            r.Group(0xD0, 3);
            r.Add(0xD0);
            r.Physics(0xD0, -1, true);
            r.State(0xD0);
            r.Shape(0xD0, 1, "torus");
            r.Recook(0xD0, 1);
            r.State(0xD0);
            r.Alerts();
            // The row's own case: the count drops back under the limit and
            // the object does not come back, and the owner is not told again.
            r.Shape(0xD0, 1, "box");
            r.Recook(0xD0, 1);
            r.State(0xD0);
            r.Alerts();
        });

        CxFrame(text, "no-limit", 0, 0xE0, r =>
        {
            r.Group(0xE0, 40);
            r.Add(0xE0);
            r.Physics(0xE0, -1, true);
            r.State(0xE0);
            r.Alerts();
        });

        CxFrame(text, "costs", 0, 0xF0, r =>
        {
            r.Group(0xF0, 4);
            r.Add(0xF0);
            r.Shape(0xF0, 1, "hollow-box");
            r.Recook(0xF0, 1);
            r.Scale(0xF0, 1, 3f);
            r.ShapeType(0xF0, 3, "none");
            r.Costs(0xF0, "idle");
            r.Physics(0xF0, -1, true);
            r.Costs(0xF0, "physical");
            r.State(0xF0);
            r.Alerts();
        });

        // Q889 (P4.G8.4a), the spin of a physical root: the body, not the
        // stored part. Every omega row the script oracle holds is taken on a
        // part whose actor is inert — `NullPhysicsActor` in the speed set, the
        // module's null in the look-at set — so `PrimTargetOmega`'s physical
        // branch (LSLSystemAPI.cs 11222) is witnessed nowhere in it, which is
        // the gap Q504's own note names (`PrimParamsPhysicsSit.cs` 57-58). This
        // case drives the property both entry points end at, the public
        // `AngularVelocity` (SceneObjectPart.cs 1108-1120), on a root whose
        // actor is a real body and on a child of the same group, and records
        // what the part's copy and the actor hold after each write, then what
        // an impulse and one step leave of both. The linkset stands in the
        // region's interior and not at the construction zero: made physical
        // exactly on the border at X=0, Y=0, its spin reads back as zero or as
        // its own value depending on how many worker threads the pinned C# was
        // given, which is the engine's own behaviour there and a figure this
        // case is not about (Q975, `docs/found/Q975.md`). No other case moves.
        CxFrame(text, "root-spin", 0, 0x100, r =>
        {
            r.Group(0x100, 2, CxInterior);
            r.Add(0x100);
            r.Physics(0x100, -1, true);
            // The four products `PrimTargetOmega` stores on a physical root at
            // the row's rate and gains: the axis <0,0,1> times `spinrate *
            // gain` (11222). The gain of 0 and the negative rate land on what
            // the else branch gives too (11223, and the recorded row at
            // lookat.txt 121 carries its signed zeros); the two gains are the
            // products no harness prim takes.
            r.Spin(0x100, -1, "gain-0.5", CxSpin(2f, 0.5f));
            r.Spin(0x100, 1, "gain-0.5", CxSpin(2f, 0.5f));
            r.Spin(0x100, -1, "gain-2", CxSpin(2f, 2f));
            r.Spin(0x100, 1, "gain-2", CxSpin(2f, 2f));
            r.Spin(0x100, -1, "gain-0", CxSpin(2f, 0f));
            r.Spin(0x100, 1, "gain-0", CxSpin(2f, 0f));
            r.Spin(0x100, -1, "neg-rate", CxSpin(-2f, 1f));
            r.Spin(0x100, 1, "neg-rate", CxSpin(-2f, 1f));
            // An angular impulse reaches the body and not the part's copy, and
            // the copy is refreshed from the actor only on a read (1097-1107),
            // while the actor's own cache is the last drained one (JoltPrim.cs
            // 57, 721). So the read here answers what the setter stored: the
            // torque has been handed to the backend and not yet drained.
            r.Impulse(0x100, "impulse", new Vector3(0f, 0f, 4f));
            // One step of the engine, at the frame the Rust worker drives its
            // complexity scenes with (`FileOracle.cs` 455-491 passes the same
            // 0.0909f). The drain inside it writes the body's new angular
            // velocity into the actor's cache and the part's read follows.
            r.Simulate(0x100, "step", 0.0909f);
            r.Alerts();
        });
    }

    /// <summary>What `PrimTargetOmega`'s physical branch stores at one rate and
    /// gain (LSLSystemAPI.cs 11222): the axis &lt;0,0,1&gt; times the product,
    /// component by component, so a negative rate leaves the signed zeros the
    /// recorded else-branch row carries (lookat.txt 121) and a gain of 0 leaves
    /// the same positive zeros the stop at 11223 gives.</summary>
    static Vector3 CxSpin(float rate, float gain)
    {
        float scalar = rate * gain;
        return new Vector3(0f * scalar, 0f * scalar, 1f * scalar);
    }

    static void CxFrame(StringBuilder text, string name, int limit, int tail, Action<CxRegion> work)
    {
        UUID owner = new UUID("00000000-0000-0000-0000-"
            + (0xE00000000000UL + (ulong)tail).ToString("X12"));
        text.Append("fcase ").Append(name).Append(" limit ").Append(limit)
            .Append(" owner ").Append(owner).Append('\n');
        using CxRegion region = new CxRegion(text, limit, owner);
        work(region);
    }

    /// <summary>One framework case's region: the Jolt scene at the pin's
    /// recipe (MeshShapesTodayHelpers.NewScene) and a real Scene
    /// (PhysicsEnabledOracle.OpenScene) with the alert proxy registered
    /// before the engine, as the upstream Region does.</summary>
    sealed class CxRegion : IDisposable
    {
        public readonly StringBuilder Text;
        public readonly Scene Scene;
        public readonly JoltScene Jolt;
        public readonly CxAlerts AlertProxy;
        public readonly UUID Owner;
        readonly Dictionary<int, SceneObjectGroup> groups = new();

        public CxRegion(StringBuilder text, int limit, UUID owner)
        {
            Text = text;
            Owner = owner;
            Jolt = CxNewScene(limit);
            Scene = CxOpenScene();
            Scene.RegisterModuleInterface(CxAlerts.Create(out CxAlerts alerts));
            AlertProxy = alerts;
            Scene.PhysicsScene = Jolt;
        }

        /// <summary>`at` is where the whole linkset stands. The default is the
        /// construction zero, which is the region's border at X=0, Y=0; only
        /// the root-spin case asks for the interior (Q975).</summary>
        public void Group(int tail, int parts, Vector3? at = null)
        {
            Text.Append("fgroup ").Append(Hex(tail)).Append(" parts ").Append(parts).Append('\n');
            // SceneHelpers.CreateSceneObject: the root at the tail uuid and
            // the children after it, each a plain box part at zero, then the
            // shape every part is made with. Every part is made at the same
            // point, so the linkset's own offsets — zero here, as they are at
            // the construction zero — are all `at` moves, and moving the
            // linkset changes no part's size, shape or link order.
            Vector3 where = at ?? Vector3.Zero;
            SceneObjectGroup sog = new SceneObjectGroup(NewPart(tail, 1, where));
            for (int i = 2; i <= parts; i++)
                sog.AddPart(NewPart(tail, i, where));
            foreach (SceneObjectPart part in sog.Parts)
                part.Shape = CxShape("box");
            if (sog.Parts[0] != sog.RootPart)
                throw new InvalidOperationException("the parts array does not lead with the root");
            groups.Add(tail, sog);
        }

        SceneObjectPart NewPart(int tail, int index, Vector3 groupPosition) => new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, groupPosition, Quaternion.Identity, Vector3.Zero)
            {
                Name = $"p{Hex(tail)}Part{index}",
                UUID = new UUID($"00000000-0000-0000-0000-{(tail + index - 1):X12}"),
                Scale = new Vector3(1, 1, 1),
            };

        public void AddFlag(int tail)
        {
            Text.Append("faddflag ").Append(Hex(tail)).Append(" 1\n");
            foreach (SceneObjectPart part in Group(tail).Parts)
                part.AddFlag(PrimFlags.Physics);
        }

        public void Add(int tail)
        {
            Text.Append("fadd ").Append(Hex(tail)).Append('\n');
            Scene.AddNewSceneObject(Group(tail), false);
        }

        public void Restore(int tail)
        {
            Text.Append("frestore ").Append(Hex(tail)).Append('\n');
            Scene.AddRestoredSceneObject(Group(tail), true, false);
        }

        public void Shape(int tail, int index, string kind)
        {
            Text.Append("fshape ").Append(Hex(tail)).Append(' ').Append(index).Append(' ').Append(kind).Append('\n');
            Part(tail, index).Shape = CxShape(kind);
        }

        public void Recook(int tail, int index)
        {
            Text.Append("fphysactor ").Append(Hex(tail)).Append(' ').Append(index).Append('\n');
            SceneObjectPart part = Part(tail, index);
            part.PhysActor.Shape = part.Shape;
        }

        public void ShapeType(int tail, int index, string type)
        {
            Text.Append("fshapetype ").Append(Hex(tail)).Append(' ').Append(index).Append(' ').Append(type).Append('\n');
            Part(tail, index).PhysicsShapeType = type switch
            {
                "none" => CxNone,
                "convex" => CxConvex,
                "prim" => CxPrim,
                _ => throw new InvalidOperationException("unknown shape type " + type),
            };
        }

        public void Scale(int tail, int index, float side)
        {
            Text.Append("fscale ").Append(Hex(tail)).Append(' ').Append(index).Append(' ')
                .Append(F(side)).Append(' ').Append(F(side)).Append(' ').Append(F(side)).Append('\n');
            Part(tail, index).Scale = new Vector3(side, side, side);
        }

        /// <summary>Index -1 is the root, as ScriptSetPhysicsStatus on the
        /// root part is; any other index is that part, the link any child of
        /// the group takes (SceneObjectPart.cs 3508).</summary>
        public void Physics(int tail, int index, bool on)
        {
            Text.Append("fphysics ").Append(Hex(tail)).Append(' ')
                .Append(index < 0 ? "root" : index.ToString(CultureInfo.InvariantCulture))
                .Append(' ').Append(on ? 1 : 0).Append('\n');
            Part(tail, index).ScriptSetPhysicsStatus(on);
        }

        public void UpdateFlags(int tail, bool physics, bool temporary, bool phantom, bool volumeDetect)
        {
            Text.Append("fupdateflags ").Append(Hex(tail)).Append(' ')
                .Append(Bit(physics)).Append(' ').Append(Bit(temporary)).Append(' ')
                .Append(Bit(phantom)).Append(' ').Append(Bit(volumeDetect)).Append('\n');
            Group(tail).UpdateFlags(physics, temporary, phantom, volumeDetect);
        }

        public void Link(int from, int to)
        {
            Text.Append("flink ").Append(Hex(from)).Append(' ').Append(Hex(to)).Append('\n');
            Group(from).RootPart.ClearUpdateSchedule();
            Group(to).RootPart.ClearUpdateSchedule();
            Group(from).LinkToGroup(Group(to));
        }

        /// <summary>The state the refusal leaves: UsesPhysics from the root's
        /// flags (510-514), the physics flag bit of every part, the parts
        /// whose actor is a physical body (IsPhysicalBody is internal, 183),
        /// and the told mark read without taking it, so a case with two
        /// states sees the same mark twice.</summary>
        public void State(int tail)
        {
            SceneObjectGroup sog = Group(tail);
            int physical = 0;
            var flags = new string[sog.Parts.Length];
            for (int i = 0; i < sog.Parts.Length; i++)
            {
                SceneObjectPart part = sog.Parts[i];
                if (part.PhysActor is not null && (bool)Member(part.PhysActor, "IsPhysicalBody"))
                    physical++;
                flags[i] = (part.Flags & PrimFlags.Physics) == PrimFlags.Physics ? "1" : "0";
            }
            bool told = (bool)Member(sog, "m_physicsTooComplexTold");
            Text.Append("state ").Append(Hex(tail))
                .Append(" uses ").Append(Bit(sog.UsesPhysics))
                .Append(" physical ").Append(physical)
                .Append(" parts ").Append(sog.Parts.Length)
                .Append(" told ").Append(Bit(told))
                .Append(" flags ").Append(string.Join(" ", flags)).Append('\n');
        }

        public void Alerts()
        {
            lock (AlertProxy.Sent)
            {
                Text.Append("alerts ").Append(AlertProxy.Sent.Count).Append('\n');
                foreach ((UUID agent, string message) in AlertProxy.Sent)
                    Text.Append("alert ").Append(agent).Append(' ').Append(message).Append('\n');
            }
        }

        /// <summary>GetSelectedCosts and the parts' PhysicsCost, the sums the
        /// refusal counts are made of (2697-2710, SceneObjectPart.cs 1882).</summary>
        public void Costs(int tail, string phase)
        {
            SceneObjectGroup sog = Group(tail);
            sog.GetSelectedCosts(out float group, out _, out _);
            float parts = 0f;
            foreach (SceneObjectPart part in sog.Parts)
                parts += part.PhysicsCost;
            Text.Append("costs ").Append(Hex(tail)).Append(' ').Append(phase)
                .Append(" group ").Append(F(group)).Append(" parts ").Append(F(parts));
            for (int i = 0; i < sog.Parts.Length; i++)
                Text.Append(" part").Append(i).Append(' ').Append(F(sog.Parts[i].PhysicsCost));
            Text.Append('\n');
        }

        /// <summary>One part's spin through the public property
        /// (SceneObjectPart.cs 1108-1120), which is where both entry points the
        /// row names end: `llTargetOmega` and the PRIM_OMEGA rule reach it
        /// through `UpdateAngularVelocity` (1076-1083), and the setter is the
        /// only place the actor write at 1115-1119 lives. Index -1 is the root,
        /// as `Physics` takes it.</summary>
        public void Spin(int tail, int index, string label, Vector3 omega)
        {
            SceneObjectPart part = Part(tail, index);
            part.AngularVelocity = omega;
            CxSpinRead(tail, index, label, omega, part);
        }

        /// <summary>An angular impulse on the group, which finds the root's
        /// actor (SceneObjectPart.cs 2298-2307, SceneObjectGroup.cs
        /// 3579-3590) and hands the torque to the backend (JoltPrim.cs
        /// 2199-2208) without touching the part's copy or the actor's cache.</summary>
        public void Impulse(int tail, string label, Vector3 impulse)
        {
            SceneObjectPart part = Part(tail, -1);
            part.ApplyAngularImpulse(impulse, false);
            CxSpinRead(tail, -1, label, impulse, part);
        }

        /// <summary>One step of the engine, as FileOracle.cs 455-491 drives it,
        /// and the reads after it. The drain inside the step is what moves the
        /// actor's cache off the part's copy (JoltPrim.cs 57, 678-727). The line
        /// carries the step's own time and what the engine answered, so a reader
        /// sees the figure the read after it was taken at.</summary>
        public void Simulate(int tail, string label, float dt)
        {
            SceneObjectPart part = Part(tail, -1);
            Vector3 before = ActorSpin(part);
            float returned = Jolt.Simulate(dt);
            Text.Append("fstep ").Append(Hex(tail)).Append(' ').Append(label)
                .Append(" dt ").Append(F(dt)).Append(" returned ").Append(F(returned)).Append('\n');
            CxSpinRead(tail, -1, label, before, part);
        }

        /// <summary>One `fomega` line: the tail, the part, the label, the value
        /// the phase handed over, the part's own copy as it stands before the
        /// read (the field behind 1097-1120, by reflection), the public read —
        /// which for a physical root refreshes that copy from the actor at
        /// 1104 — the actor's own `RotationalVelocity`, and whether the part
        /// holds a body at all, so a zero reads as a body at rest and not as
        /// the absence of one. Every float as its exact bits, as the fixture's
        /// other words are.</summary>
        void CxSpinRead(int tail, int index, string label, Vector3 set, SceneObjectPart part)
        {
            Vector3 cache = (Vector3)Member(part, "m_angularVelocity");
            Vector3 read = part.AngularVelocity;
            Vector3 actor = ActorSpin(part);
            Text.Append("fomega ").Append(Hex(tail)).Append(' ')
                .Append(index < 0 ? "root" : index.ToString(CultureInfo.InvariantCulture))
                .Append(' ').Append(label).Append(' ').Append(CxVec(set))
                .Append(" cache ").Append(CxVec(cache))
                .Append(" part ").Append(CxVec(read))
                .Append(" actor ").Append(CxVec(actor))
                .Append(" body ").Append(part.PhysActor is null ? 0 : 1).Append('\n');
        }

        /// <summary>The actor's own spin, zero where the part holds no body.
        /// The property's actor branch (1115-1119) writes one only for the
        /// group's root, so a child's stands at what it was created with.</summary>
        static Vector3 ActorSpin(SceneObjectPart part) =>
            part.PhysActor is PhysicsActor actor ? actor.RotationalVelocity : Vector3.Zero;

        SceneObjectGroup Group(int tail) =>
            groups.TryGetValue(tail, out SceneObjectGroup sog)
                ? sog
                : throw new InvalidOperationException("group " + Hex(tail) + " was not made");

        SceneObjectPart Part(int tail, int index)
        {
            SceneObjectGroup sog = Group(tail);
            return index < 0 ? sog.RootPart : sog.Parts[index];
        }

        public void Dispose()
        {
            CxQuiet(Scene);
            Jolt.Dispose();
        }
    }

    static JoltScene CxNewScene(int limit)
    {
        string scratch = Path.Combine(Path.GetTempPath(), "ferroan-complexity-scratch");
        Directory.CreateDirectory(scratch);
        var config = new IniConfigSource();
        IConfig startup = config.AddConfig("Startup");
        startup.Set("physics", "Jolt");
        startup.Set("meshing", "Meshmerizer");
        startup.Set("DecodedSculptMapPath", scratch);
        IConfig jolt = config.AddConfig("Jolt");
        jolt.Set("PhysicsStepRate", "45");
        jolt.Set("MaxPhysicalComplexity", limit.ToString(CultureInfo.InvariantCulture));
        var scene = new JoltScene();
        scene.Initialise(config);
        float[] heights = new float[CxMapSize * CxMapSize];
        Array.Fill(heights, CxGround);
        // InitialiseWithoutScene is internal at the pin (JoltScene.cs 437);
        // the oracle is not the test assembly, so it is invoked by
        // reflection, as the setting is (CxFromConfig).
        typeof(JoltScene)
            .GetMethod("InitialiseWithoutScene",
                BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)!
            .Invoke(scene, new object[]
            {
                "Test Region", (uint)CxMapSize, (uint)CxMapSize, heights, CxWater, CxHeartbeat,
            });
        var mesher = new Meshmerizer();
        mesher.Initialise(config);
        typeof(JoltScene).GetField("m_mesher", BindingFlags.NonPublic | BindingFlags.Instance)!
            .SetValue(scene, mesher);
        return scene;
    }

    static Scene CxOpenScene()
    {
        var info = new RegionInfo();
        info.RegionName = "Complexity Region";
        info.RegionID = new UUID("00000000-0000-0000-0000-0000000000c1");
        info.ServerURI = "http://127.0.0.1:9000/";
        ISimulationDataService store = (ISimulationDataService)(object)DispatchProxy.Create<ISimulationDataService, CxSettingsStore>();
        IConfigSource config = new IniConfigSource(new StringReader("[Oracle]\nQuiet = true\n"));
        var scene = new Scene(info, new AgentCircuitManager(), store, null, config, "oracle");
        PropertyInfo frameTime = typeof(Scene).GetProperty("FrameTime");
        MethodInfo setFrame = frameTime == null ? null : frameTime.GetSetMethod(true);
        if (setFrame == null)
            throw new InvalidOperationException("FrameTime has no setter");
        setFrame.Invoke(scene, new object[] { 0f });
        return scene;
    }

    static void CxQuiet(Scene scene)
    {
        if (scene == null)
            return;
        if (scene.StatsReporter != null)
            scene.StatsReporter.Close();
        FieldInfo watch = typeof(Scene).GetField("m_timerWatchdog", BindingFlags.Instance | BindingFlags.NonPublic);
        if (watch != null && watch.GetValue(scene) is System.Timers.Timer timer)
        {
            timer.Stop();
            timer.Dispose();
        }
    }

    static string Hex(int tail) => tail.ToString("x2", CultureInfo.InvariantCulture);

    /// <summary>One vector as its three exact-bit words, the fixture's own
    /// encoding for a float (RecordOracle.cs 2340).</summary>
    static string CxVec(Vector3 value) =>
        F(value.X) + " " + F(value.Y) + " " + F(value.Z);

    static string Bit(bool value) => value ? "1" : "0";

    /// <summary>Records the alerts an owner is sent, as the upstream tests'
    /// proxy does: SendAlertToUser with a UUID first argument (DialogModule.cs
    /// 94-98 is what the group calls, 3530).</summary>
    public class CxAlerts : DispatchProxy
    {
        public readonly List<(UUID Agent, string Text)> Sent = new();

        public static IDialogModule Create(out CxAlerts alerts)
        {
            IDialogModule module = DispatchProxy.Create<IDialogModule, CxAlerts>();
            alerts = (CxAlerts)(object)module;
            return module;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == "SendAlertToUser" && args.Length > 0 && args[0] is UUID agent)
                lock (Sent) Sent.Add((agent, args.OfType<string>().First()));
            Type returns = method.ReturnType;
            return returns == typeof(void) || !returns.IsValueType ? null : Activator.CreateInstance(returns);
        }
    }

    /// <summary>Returns default region settings. Other storage calls are not
    /// used; the Scene constructor reads the settings through it.</summary>
    public class CxSettingsStore : DispatchProxy
    {
        protected override object Invoke(MethodInfo targetMethod, object[] args)
        {
            if (targetMethod == null)
                return null;
            if (targetMethod.Name == "LoadRegionSettings")
                return new RegionSettings();
            if (targetMethod.Name == "GetExtra")
                return new Dictionary<string, string>();
            if (targetMethod.ReturnType == typeof(void))
                return null;
            if (targetMethod.ReturnType.IsValueType)
                return Activator.CreateInstance(targetMethod.ReturnType);
            return null;
        }
    }
}