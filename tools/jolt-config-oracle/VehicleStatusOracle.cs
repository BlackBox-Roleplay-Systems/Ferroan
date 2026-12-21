// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Calls the pinned VehicleStatus (JoltScene.cs 854-866) through
// HandleJoltConsole (665-687, the shared dispatch, and 745-748, the
// vehiclestatus arm) and records the console text and the scene state the
// handler read: the prims of `_prims` in the order the dictionary enumerated
// them (856-858 copies the values under the lock, 859 filters
// `p.IsVehicle`, JoltPrim.cs 184), each listed prim's LocalID, Name,
// IsPhysicalBody (JoltPrim.cs 183, PhysicsActor.cs 262-267 and 280) and the
// four values `VehicleInfo` (JoltPrim.cs 194-200) reads off its controller —
// the `Type` enum member name (VehicleController.cs 4114-4131), `IsActive`
// (388-391, the live type less None) and the Buoyancy and HoverHeight float
// params (413; the codes are VehicleParamCodes.cs 76-96, the store
// VehicleProperties.cs 82-105 and 232) — plus the water level the header
// prints at one decimal (860, JoltScene.cs 156).
//
// The prims are uninitialized JoltPrims (the Q152 idiom, CollisionOracle.cs
// 957-971): the constructor's Build() (JoltPrim.cs 216-235) cooks shapes and
// creates bodies through the backend, and the diagnostic reads none of that —
// it reads the four fields above and nothing else. Every listed prim's
// controller is a real VehicleController the pin's own constructor built
// (VehicleController.cs 375-382) over a mirror body that counts every call,
// driven through the pin's own ProcessTypeChange (462-505) and
// ProcessFloatVehicleParam (513) — the same two calls JoltPrim's LSL setters
// make (JoltPrim.cs 2303-2332 and 2335-2361) — with the production posture
// EnsureVehicle gives it (JoltPrim.cs 2522-2539): the region's default
// settings (VehicleSettings.Default, VehicleSettings.cs 69-84), a fixed clock
// (2000-01-01T00:00:00Z, so no read can be a wall clock) and
// DeferStateChanges set. A prim whose controller was never typed is reachable
// in production: VehicleFloatParam calls EnsureVehicle before any type call
// (JoltPrim.cs 2335-2339), so the controller exists with the None preset and
// `IsActive` false — the one recorded case of `active=N` goes through that
// path, a float param on an untyped controller.
//
// The mirror body throws nothing and counts: every member increments a
// counter, and a run whose counter is not zero at the end fails the capture,
// so a handler that reached the body would stop the recording. The
// RecordingBackend expects no call at all (an unexpected one throws), and
// `VehicleStatus` makes none — 854-866 reads the prim table and the console
// only — so a completed run is the proof the handler touched no backend. The
// water level goes in through the production SetWaterLevel (JoltScene.cs
// 3691-3695) while the scene's backend is still null, which is the order that
// keeps the method's `_backend?.SetWaterHeight` (3694) from firing; the
// property the header reads (156) is then the production method's own store.
//
// The claims are Q201's: each case states what its recorded text must carry
// and, for the order cases, what it must not, and generation stops when either
// claim fails, so a case cannot quietly stop discriminating. The order claim
// reads the names back out of the recorded text, between the opening quote and
// the `' physical=` that closes the name, so an apostrophe inside a name
// cannot misplace it and a handler that reported another order fails the case
// that wrote this claim.
//
// No wall-clock field is in the text, so none is masked; the clock the
// controllers hold is the fixed one above. Jolt stays unloaded. Every float is
// a binary fraction or an exact preset value, so the recorded `0.0` and `0.00`
// texts are decided by the pin's own rounding and not by a tie this file
// picked; the formatter's tie behaviour belongs to the terrain probes'
// measurement (Q182), not to this row.

using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Backend;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;

namespace Ferroan.JoltConfigOracle;

static class VehicleStatusOracle
{
    const string Region = "North";

    /// <summary>
    /// The clock every controller holds. The diagnostic path never reads it
    /// (the type change defers its running-state reset), and the fixed value
    /// is what makes "never read" verifiable rather than assumed.
    /// </summary>
    static readonly DateTime T0 = new(2000, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    /// <summary>The float param codes the override cases set: the LSL wire
    /// codes of the controller's own enum (VehicleParamCodes.cs 76; HOVER_HEIGHT
    /// at 92, BUOYANCY at 95). ProcessFloatVehicleParam (VehicleController.cs
    /// 513-520) maps them onto the VehFloatParam slots and clamps them.</summary>
    const int HoverHeight = (int)Vehicle.HOVER_HEIGHT;
    const int Buoyancy = (int)Vehicle.BUOYANCY;

    internal readonly record struct Texts(string Calls, string Result);

    internal static Texts Capture()
    {
        CultureInfo culture = CultureInfo.CurrentCulture;
        CultureInfo ui = CultureInfo.CurrentUICulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
        ICommandConsole previous = MainConsole.Instance;
        try
        {
            Texts first = Build();
            Texts second = Build();
            if (first != second)
                throw new InvalidOperationException("vehicle status text differed between two reads");
            return first;
        }
        finally
        {
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = ui;
            MainConsole.Instance = previous;
        }
    }

    static Texts Build()
    {
        var calls = new StringBuilder();
        Header(calls);
        var cases = new List<Case>();

        // The dispatch reads _backend once (674-675) and answers before the
        // stamp (686-687), so a null backend speaks the one line even with
        // vehicles in the scene: a port that dropped the null check, or moved
        // it after the stamp, would record a header here.
        {
            var run = new Run("no-backend", 20.0f, backendNull: true);
            run.AddPrim(VehiclePrim(4200, "AlphaNight", true, 3));
            run.AddPrim(VehiclePrim(7, "BetaDay", true, 2));
            run.Record(
                new Present("[JOLT SCENE] no backend."),
                new Absent("vehiclestatus"),
                new Absent("--- region '"),
                new Absent("EXPECT for a live boat"),
                new Absent("  id="));
            AppendRun(cases, calls, run);
        }

        // 854-866 keeps no early return, unlike AvatarStatus's 817: an empty
        // scene still prints the header at its raw zeros, the missing-vehicle
        // line and the legend. A port that copied the avatar handler's shape
        // — return before the header — records none of the three here.
        {
            var run = new Run("empty-scene", 20.0f);
            run.Record(
                new Present("[JOLT SCENE] vehiclestatus: 0 prims, 0 with a vehicle controller (water=20.0):"),
                new Present("  NO prim has a vehicle. If you set llSetVehicleType and see this, the vehicle did NOT reach physics (script/plumbing) - reset the script to re-run state_entry."),
                new Present("  EXPECT for a live boat: type=Boat active=Y buoyancy=1.00 physical=Y. Then it should HOVER at water+0.5, not fall/sink."),
                new Absent("  id="),
                new Lines("--- region 'North' ---", 1));
            AppendRun(cases, calls, run);
        }

        // The header's first count is the pin's raw one (860): every prim in
        // the scene, physical or not, vehicle or not. The missing-vehicle line
        // is keyed on the filtered count (861), so three prims and zero
        // vehicles print it with the header still saying 3.
        {
            var run = new Run("no-vehicles", 20.0f);
            run.AddPrim(Prim(11, "Rock1", true));
            run.AddPrim(Prim(12, "Rock2", false));
            run.AddPrim(Prim(13, "Rock3", true));
            run.Record(
                new Present("vehiclestatus: 3 prims, 0 with a vehicle controller (water=20.0):"),
                new Present("  NO prim has a vehicle."),
                new Present("  EXPECT for a live boat"),
                new Absent("  id="));
            AppendRun(cases, calls, run);
        }

        // The row's headline case: one physical boat, the documented preset's
        // buoyancy at 1.00 and hover height at 0.00, the whole line byte for
        // byte — the `,-6` padding of 864, the two spaces before
        // VehicleInfo, the `TYPE_BOAT` member name the `Type` getter answers
        // (4114-4131), which is not the legend's "Boat".
        {
            var run = new Run("boat-live", 20.0f);
            run.AddPrim(VehiclePrim(4200, "AlphaNight", true, 3));
            run.Record(
                new Present("vehiclestatus: 1 prims, 1 with a vehicle controller (water=20.0):"),
                new Present("  id=4200   'AlphaNight' physical=Y  type=TYPE_BOAT active=Y buoyancy=1.00 hoverHeight=0.00"),
                new Lines("  id=", 1),
                new Present("  EXPECT for a live boat"));
            AppendRun(cases, calls, run);
        }

        // Every arm of the `Type` getter's switch (4114-4131), including the
        // two InWorldz member names, and the one reachable `active=N`: a
        // controller whose type was never set, reached through the float-param
        // path (JoltPrim.cs 2335-2339), carrying a buoyancy override the
        // untyped preset does not have. A port that mapped Sailboat or
        // Motorcycle to another name, or that derived `active` from anything
        // but the type, records differently.
        {
            var run = new Run("all-types", 7.5f);
            run.AddPrim(VehiclePrim(21, "Sled21", true, 1));
            run.AddPrim(VehiclePrim(22, "Car22", true, 2));
            run.AddPrim(VehiclePrim(23, "Boat23", true, 3));
            run.AddPrim(VehiclePrim(24, "Airplane24", true, 4));
            run.AddPrim(VehiclePrim(25, "Balloon25", true, 5));
            run.AddPrim(VehiclePrim(26, "Sailboat26", true, 10001));
            run.AddPrim(VehiclePrim(27, "Motorcycle27", true, 10002));
            run.AddPrim(new PrimSpec(28, "NeverTyped28", true, null, [(Buoyancy, 0.5f)]));
            run.Record(
                new Lines("type=TYPE_", 8),
                new Present("type=TYPE_SLED active=Y"),
                new Present("type=TYPE_CAR active=Y"),
                new Present("type=TYPE_BOAT active=Y"),
                new Present("type=TYPE_AIRPLANE active=Y"),
                new Present("type=TYPE_BALLOON active=Y"),
                new Present("type=TYPE_SAILBOAT active=Y"),
                new Present("type=TYPE_MOTORCYCLE active=Y"),
                new Present("type=TYPE_NONE active=N buoyancy=0.50 hoverHeight=0.00"),
                new Present("(water=7.5)"),
                new Order("Sled21", "Car22", "Boat23", "Airplane24", "Balloon25", "Sailboat26", "Motorcycle27", "NeverTyped28"));
            AppendRun(cases, calls, run);
        }

        // The `,-6` of 864 is a minimum width, left-aligned: a short id is
        // padded, an exact-width one is not, and two longer ones are printed
        // whole, never truncated. A port that right-aligned, truncated or
        // used a different width records differently on all four.
        {
            var run = new Run("id-widths", 0.0f);
            run.AddPrim(VehiclePrim(7, "W7", true, 3));
            run.AddPrim(VehiclePrim(999999, "W999999", true, 3));
            run.AddPrim(VehiclePrim(1234567, "W1234567", true, 3));
            run.AddPrim(VehiclePrim(4294967295, "WMax", true, 3));
            run.Record(
                new Present("id=7      'W7'"),
                new Present("id=999999 'W999999'"),
                new Present("id=1234567 'W1234567'"),
                new Present("id=4294967295 'WMax'"),
                new Lines("  id=", 4),
                new Present("(water=0.0)"));
            AppendRun(cases, calls, run);
        }

        // `physical=` is read per prim (864): a static prim can hold a
        // controller — the host only steps an active one while the body is
        // physical (VehicleController.cs 385-386) — and prints N. A port that
        // hardcoded Y, or keyed the flag off the controller, records
        // differently.
        {
            var run = new Run("physical-mixed", 20.0f);
            run.AddPrim(VehiclePrim(31, "PhysY", true, 3));
            run.AddPrim(VehiclePrim(32, "PhysN", false, 3));
            run.Record(
                new Present("  id=31     'PhysY' physical=Y  type=TYPE_BOAT active=Y buoyancy=1.00 hoverHeight=0.00"),
                new Present("  id=32     'PhysN' physical=N  type=TYPE_BOAT active=Y buoyancy=1.00 hoverHeight=0.00"),
                // The needles carry the name: the legend line (865) also
                // reads "physical=Y", so a bare flag would count two lines.
                new Lines("'PhysY' physical=Y", 1),
                new Lines("'PhysN' physical=N", 1));
            AppendRun(cases, calls, run);
        }

        // The order is the pin's dictionary enumeration (856-859 copies
        // `.Values`, FindAll keeps it): vehicles and non-vehicles interleaved,
        // a name with an apostrophe interpolated raw (864 escapes nothing),
        // and a negative water level at one decimal. The non-vehicles are
        // counted in the header and never listed; a port that sorted,
        // reversed, filtered the counts or escaped the name records
        // differently.
        {
            var run = new Run("order-mixed", -1.5f);
            run.AddPrim(VehiclePrim(41, "Alpha", true, 3));
            run.AddPrim(Prim(42, "RockA", true));
            run.AddPrim(VehiclePrim(43, "Bob's Boat", true, 3));
            run.AddPrim(Prim(44, "RockB", false));
            run.AddPrim(Prim(45, "RockC", true));
            run.AddPrim(VehiclePrim(46, "Charlie", true, 3));
            run.Record(
                new Present("6 prims, 3 with a vehicle controller"),
                new Present("(water=-1.5)"),
                new Absent("RockA"),
                new Absent("RockB"),
                new Absent("RockC"),
                new Order("Alpha", "Bob's Boat", "Charlie"));
            AppendRun(cases, calls, run);
        }

        // The two float params print at two decimals with their sign
        // (197-199): a car's buoyancy override held to the Second Life range
        // (VehicleController.cs 513) prints -0.50, and a hover height
        // override prints 1.25. A port that dropped the sign, or printed one
        // decimal, records differently.
        {
            var run = new Run("param-overrides", 20.0f);
            run.AddPrim(new PrimSpec(55, "DeltaCar", true, 2, [(Buoyancy, -0.5f), (HoverHeight, 1.25f)]));
            run.Record(
                new Present("type=TYPE_CAR active=Y buoyancy=-0.50 hoverHeight=1.25"),
                new Present("1 prims, 1 with a vehicle controller"));
            AppendRun(cases, calls, run);
        }

        // The stamp belongs to the root prompt (686-687). A console scoped to
        // this region gets the same handler text without it.
        {
            var run = new Run("region-scoped", 20.0f, regionScoped: true);
            run.AddPrim(VehiclePrim(15, "PapaScoped", true, 3));
            run.Record(
                new Present("vehiclestatus:"),
                new Present("type=TYPE_BOAT"),
                new Absent("--- region '"));
            AppendRun(cases, calls, run);
        }

        return new Texts(calls.ToString(), Format(cases));
    }

    static void Header(StringBuilder calls)
    {
        foreach (string line in FormatHeader())
            calls.Append(line).Append('\n');
    }

    static string[] FormatHeader() =>
    [
        "format 1",
        "source JoltScene.cs 854-866",
        "dispatch JoltScene.cs 665-687",
        "dispatch JoltScene.cs 745-748",
        "source JoltPrim.cs 183-184 194-200",
        "source VehicleController.cs 388-391 413 4114-4131",
        "region " + Region,
        "settings VehicleSettings.Default",
        "clock fixed 2000-01-01T00:00:00Z",
    ];

    /// <summary>
    /// One scripted prim: the LocalID, Name and physical flag the handler
    /// prints (864), and — when the prim is a vehicle — the controller setup
    /// the run drives before recording: a type code (null when the controller
    /// was never typed, the float-param path) and the script's float params in
    /// call order.
    /// </summary>
    internal sealed record PrimSpec(
        uint LocalId,
        string Name,
        bool Physical,
        int? TypeCode,
        (int Code, float Value)[] Floats);

    static PrimSpec Prim(uint localId, string name, bool physical)
        => new(localId, name, physical, null, []);

    static PrimSpec VehiclePrim(uint localId, string name, bool physical, int typeCode)
        => new(localId, name, physical, typeCode, []);

    /// <summary>
    /// One claim about a recorded body. The oracle states what each case is
    /// there to pin and stops when the pinned handler's own text does not
    /// carry it, so a case cannot quietly stop discriminating.
    /// </summary>
    internal abstract record Claim
    {
        internal abstract void Check(string body, string caseName);
    }

    sealed record Present(string Needle) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            if (!body.Contains(Needle, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    $"case {caseName} does not carry {Needle}: {body}");
        }
    }

    sealed record Absent(string Needle) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            if (body.Contains(Needle, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    $"case {caseName} carries {Needle}, which its order claim forbids: {body}");
        }
    }

    /// <summary>
    /// The recorded text carries the needle exactly this many times, so a case
    /// can say how many vehicles reached a line and not only that one did.
    /// </summary>
    sealed record Lines(string Needle, int Count) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            int found = 0;
            int at = 0;
            while (at < body.Length)
            {
                int next = body.IndexOf(Needle, at, StringComparison.Ordinal);
                if (next < 0)
                    break;
                found++;
                at = next + Needle.Length;
            }
            if (found != Count)
                throw new InvalidOperationException(
                    $"case {caseName} carries {Needle} {found} time(s), not {Count}: {body}");
        }
    }

    /// <summary>
    /// The handler printed the listed vehicles in this order. Checked against
    /// the recorded text, not against the run's own insertion list, so a
    /// handler that reported another order fails the case that wrote this
    /// claim.
    /// </summary>
    sealed record Order(params string[] Names) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            throw new InvalidOperationException($"case {caseName}: the order is checked after the run");
        }
    }

    internal readonly record struct Case(string Name, string Body);

    /// <summary>
    /// One recorded run: a scene, the prims it holds in insertion order, the
    /// optional null backend, and the console text the pinned handler spoke.
    /// </summary>
    sealed class Run
    {
        internal string Name;
        internal bool BackendNull;
        internal bool RegionScoped;
        internal float Water;
        internal string Body = string.Empty;
        internal JoltScene Jolt;
        internal Scene OpenSim;
        internal CapturingConsole Console = new();
        internal RecordingBackend Backend;
        internal readonly List<PrimSpec> Inserted = new();
        internal readonly List<Entry> Entries = new();

        internal Run(string name, float water, bool backendNull = false, bool regionScoped = false)
        {
            Name = name;
            BackendNull = backendNull;
            RegionScoped = regionScoped;
            Water = water;
            Jolt = NewScene();
            OpenSim = OpenQuiet(SceneName(name));
            SetScene(Jolt, OpenSim);
            // The production order: the water level goes in while the backend
            // is still null, so SetWaterLevel's `_backend?.SetWaterHeight`
            // (3694) has nothing to push, and the property the header reads is
            // the production method's own store.
            Jolt.SetWaterLevel(water);
            Backend = new RecordingBackend();
            if (!backendNull)
                SetBackend(Jolt, Backend);
        }

        /// <summary>
        /// Builds one prim and, when it is a vehicle, its controller: the
        /// mirror body counts every call, the controller is the pin's own over
        /// that body, and the setup runs through the pin's own type and float
        /// param calls in the order the script would have made them. The prim
        /// goes into `_prims` keyed by its LocalID, as JoltScene.cs 1180 does.
        /// </summary>
        internal void AddPrim(PrimSpec spec)
        {
            VehicleController controller = null;
            StatusBody mirror = null;
            if (spec.TypeCode is not null || spec.Floats.Length > 0)
            {
                mirror = new StatusBody();
                controller = new VehicleController(mirror)
                {
                    Settings = VehicleSettings.Default,
                    Clock = () => T0,
                    GroundGravityFactor = 1f,
                    // The production posture EnsureVehicle gives every
                    // controller (JoltPrim.cs 2522-2539): the motors' running
                    // state waits for the next Update, which the diagnostic
                    // never reads.
                    DeferStateChanges = true,
                };
                if (spec.TypeCode is int typeCode)
                    controller.ProcessTypeChange((Vehicle)typeCode);
                foreach ((int code, float value) in spec.Floats)
                    controller.ProcessFloatVehicleParam((Vehicle)code, value);
            }

            object prim = NewPrim(spec, controller);
            uint localId = (uint)ReadProperty(prim, "LocalID")!;
            if (localId != spec.LocalId)
                throw new InvalidOperationException(
                    $"the prim answered LocalID {localId} for {spec.LocalId}");
            if ((bool)ReadProperty(prim, "IsVehicle")! != (controller is not null))
                throw new InvalidOperationException(
                    $"prim {spec.LocalId}: IsVehicle disagrees with its controller");
            IDictionary prims = Prims();
            if (prims.Contains(localId))
                throw new InvalidOperationException(
                    $"two prims answered the LocalID {localId}; `_prims` is keyed by it");
            prims[localId] = prim;
            Inserted.Add(spec);
            Entries.Add(new Entry(localId, spec, controller, mirror));
        }

        /// <summary>
        /// Speaks `jolt vehiclestatus`, checks every claim and the zero-body
        /// rule against the text the pinned handler spoke, and returns it. The
        /// prims must be added before this runs.
        /// </summary>
        internal string Record(params Claim[] claims)
        {
            if (RegionScoped)
                Console.Scene = OpenSim;
            MainConsole.Instance = Console;
            Console.Clear();
            MethodInfo method = typeof(JoltScene).GetMethod(
                "HandleJoltConsole", BindingFlags.Instance | BindingFlags.NonPublic)
                ?? throw new InvalidOperationException("HandleJoltConsole was not found");
            method.Invoke(Jolt, new object[] { "Physics", new[] { "jolt", "vehiclestatus" } });
            Body = string.Join("\n", Console.Lines);

            foreach (Entry entry in Entries)
            {
                if (entry.Mirror is { } mirror && mirror.Calls != 0)
                    throw new InvalidOperationException(
                        $"case {Name}: the run touched the vehicle body of "
                        + $"prim {entry.LocalId} {mirror.Calls} time(s); the diagnostic reads no body");
            }

            foreach (Claim claim in claims)
            {
                switch (claim)
                {
                    case Present present:
                        present.Check(Body, Name);
                        break;
                    case Absent absent:
                        absent.Check(Body, Name);
                        break;
                    case Lines lines:
                        lines.Check(Body, Name);
                        break;
                    case Order order when Reported().SequenceEqual(order.Names):
                        break;
                    default:
                        throw new InvalidOperationException(
                            $"case {Name}: claim {claim} does not hold; {Describe()}");
                }
            }
            return Body;
        }

        string Describe()
            => $"the run added "
               + $"{string.Join(", ", Inserted.Select(spec => spec.Name))} and the handler printed "
               + $"{string.Join(", ", Reported())}";

        /// <summary>
        /// The names the pinned handler printed, in the order it printed them:
        /// one per `  id=` line, between the opening quote and the
        /// `' physical=` that follows it. The boundary is that suffix and not
        /// the next quote, so an apostrophe inside a name cannot misplace it.
        /// This is the order the port has to keep, and reading it back out of
        /// the recorded text is the only way an `Order` claim can fail.
        /// </summary>
        List<string> Reported()
        {
            var names = new List<string>();
            foreach (string line in Body.Split('\n'))
            {
                if (!line.StartsWith("  id=", StringComparison.Ordinal))
                    continue;
                int open = line.IndexOf('\'');
                int close = line.IndexOf("' physical=", StringComparison.Ordinal);
                if (open < 0 || close <= open)
                    throw new InvalidOperationException(
                        $"case {Name}: an id line carries no quoted name: {line}");
                names.Add(line[(open + 1)..close]);
            }
            return names;
        }

        /// <summary>
        /// The prims in the order the pin's dictionary enumerated them, and a
        /// stop if that is not the order this run added them: the recording
        /// names the order the handler reports, so a run whose insertion order
        /// the dictionary reordered would record a case that proves nothing
        /// about the order the port must keep.
        /// </summary>
        internal List<PrimSpec> Enumerated()
        {
            var byKey = new Dictionary<uint, PrimSpec>();
            foreach (Entry entry in Entries)
                byKey[entry.LocalId] = entry.Spec;
            var walked = new List<PrimSpec>();
            foreach (DictionaryEntry item in Prims())
            {
                uint key = (uint)item.Key;
                if (!byKey.TryGetValue(key, out PrimSpec spec))
                    throw new InvalidOperationException(
                        $"the scene enumerated prim {key}, which this run did not add");
                walked.Add(spec);
            }
            if (walked.Count != Inserted.Count)
                throw new InvalidOperationException(
                    $"the dictionary enumerated {walked.Count} prim(s); this run added {Inserted.Count}");
            for (int index = 0; index < walked.Count; index++)
            {
                if (walked[index].LocalId != Inserted[index].LocalId)
                    throw new InvalidOperationException(
                        $"the dictionary enumerated {walked[index].Name} before {Inserted[index].Name}; "
                        + "the recording names the order the pin reports, so the run adds them in that order");
            }
            return walked;
        }

        IDictionary Prims()
            => (IDictionary)typeof(JoltScene)
                .GetField("_prims", BindingFlags.Instance | BindingFlags.NonPublic)!
                .GetValue(Jolt)!;
    }

    /// <summary>One prim the run added: its key, its spec, and its controller
    /// and body mirror when it is a vehicle.</summary>
    internal readonly record struct Entry(uint LocalId, PrimSpec Spec, VehicleController Controller, StatusBody Mirror);

    static void AppendRun(List<Case> cases, StringBuilder calls, Run run)
    {
        // The recorded body, after every claim held: the case list is
        // built here so a run whose claims failed never reaches it.
        cases.Add(new Case(run.Name, run.Body));
        calls.Append("case ").Append(run.Name).Append('\n');
        calls.Append("console ").Append(run.RegionScoped ? "region" : "root").Append('\n');
        calls.Append("backend ").Append(run.BackendNull ? "none" : "present").Append('\n');
        calls.Append("water ").Append(Hex(run.Water)).Append('\n');
        List<PrimSpec> walked = run.Enumerated();
        if (walked.Count == 0)
        {
            calls.Append("prim none\n");
        }
        else
        {
            // The entries are in insertion order, which Enumerated() just
            // proved is the dictionary's own, so the lines below read in the
            // order the scene held them.
            foreach (Entry entry in run.Entries)
            {
                PrimSpec spec = entry.Spec;
                calls.Append("prim ")
                    .Append(entry.LocalId.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(spec.Physical ? "1" : "0").Append(' ')
                    .Append(HexText(spec.Name)).Append(' ');
                if (entry.Controller is null)
                {
                    calls.Append("vehicle none\n");
                    continue;
                }

                calls.Append("vehicle type ").Append(spec.TypeCode?.ToString(CultureInfo.InvariantCulture) ?? "-");
                foreach ((int code, float value) in spec.Floats)
                    calls.Append(" float ").Append(code.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(Hex(value));
                // Read back off the pin's own controller, not recomputed here:
                // these are the four values VehicleInfo (JoltPrim.cs 194-200)
                // prints, as the pinned members answer them after the setup.
                calls.Append(" reported ")
                    .Append(entry.Controller.Type.ToString())
                    .Append(' ')
                    .Append(entry.Controller.IsActive ? "1" : "0")
                    .Append(' ')
                    .Append(Hex(entry.Controller.GetFloatParam(VehFloatParam.Buoyancy)))
                    .Append(' ')
                    .Append(Hex(entry.Controller.GetFloatParam(VehFloatParam.HoverHeight)))
                    .Append('\n');
            }
        }
    }

    static string Format(List<Case> cases)
    {
        var body = new StringBuilder();
        foreach (string line in FormatHeader())
            body.Append(line).Append('\n');
        body.Append("native not_called\n");
        foreach (Case item in cases)
        {
            byte[] raw = Encoding.UTF8.GetBytes(item.Body);
            body.Append("case ").Append(item.Name).Append(' ')
                .Append(raw.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
            body.Append(item.Body);
            body.Append('\n');
        }
        string payload = body.ToString();
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(payload)));
        return payload + "digest " + digest + "\n";
    }

    static JoltScene NewScene()
    {
        var scene = new JoltScene();
        typeof(JoltScene).GetProperty("RegionName")!.GetSetMethod(true)!
            .Invoke(scene, new object[] { Region });
        return scene;
    }

    /// <summary>
    /// The scene name one run opens: the case name with every character that
    /// is not a letter or a digit removed, so the name the pin's Scene builds
    /// from it stays an identifier whatever the case is called.
    /// </summary>
    static string SceneName(string name)
    {
        var kept = new StringBuilder("Vehicle");
        foreach (char ch in name)
        {
            if (char.IsLetterOrDigit(ch))
                kept.Append(ch);
        }
        return kept.ToString();
    }

    static Scene OpenQuiet(string name)
    {
        Scene scene = PhysicsEnabledOracle.OpenScene(name, false);
        PhysicsEnabledOracle.Quiet(scene);
        return scene;
    }

    static object NewPrim(PrimSpec spec, VehicleController controller)
    {
        Type primType = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltPrim")
            ?? throw new InvalidOperationException("JoltPrim was not in the Jolt assembly");
        // Uninitialized, the Q152 idiom: the constructor's Build() cooks
        // shapes and creates bodies, and the diagnostic reads none of that.
        // The four fields it reads are set here and read back in AddPrim.
        object prim = RuntimeHelpers.GetUninitializedObject(primType);
        primType.GetProperty("LocalID")!.SetValue(prim, spec.LocalId);
        primType.GetProperty("Name")!.SetValue(prim, spec.Name);
        Field(primType, "_isPhysical").SetValue(prim, spec.Physical);
        if (controller is not null)
            Field(primType, "_vehicle").SetValue(prim, controller);
        return prim;
    }

    static void SetScene(JoltScene jolt, Scene scene)
    {
        typeof(JoltScene).GetField("_scene", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(jolt, scene);
    }

    static void SetBackend(JoltScene jolt, IPhysicsBackend backend)
    {
        typeof(JoltScene).GetField("_backend", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(jolt, backend);
    }

    static FieldInfo Field(Type type, string name)
        => type.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)
           ?? throw new InvalidOperationException($"{type.Name}.{name} was not found");

    static object ReadProperty(object host, string name)
        => host.GetType().GetProperty(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)
               ?.GetValue(host)
           ?? throw new InvalidOperationException($"{host.GetType().Name}.{name} was not found");

    static string HexText(string text)
    {
        var hex = new StringBuilder();
        foreach (byte b in Encoding.UTF8.GetBytes(text))
            hex.Append(b.ToString("X2", CultureInfo.InvariantCulture));
        return hex.ToString();
    }

    static string Hex(float value) =>
        BitConverter.ToInt32(BitConverter.GetBytes(value), 0).ToString("X8", CultureInfo.InvariantCulture);

    /// <summary>
    /// The mirror body the controllers hold. The diagnostic reads no body, so
    /// every member counts and a run whose count is not zero at the end fails
    /// the capture; the values are the neutral ones a never-stepped body
    /// carries.
    /// </summary>
    internal sealed class StatusBody : IVehicleBody
    {
        internal int Calls;

        int Touch() => ++Calls;

        public Vector3 Position { get { Touch(); return Vector3.Zero; } }
        public Quaternion Orientation { get { Touch(); return Quaternion.Identity; } }

        public Vector3 LinearVelocity
        {
            get { Touch(); return Vector3.Zero; }
            set { Touch(); }
        }

        public Vector3 AngularVelocity
        {
            get { Touch(); return Vector3.Zero; }
            set { Touch(); }
        }

        public float Mass { get { Touch(); return 0f; } }
        public Vector3 InertiaDiagonal { get { Touch(); return Vector3.Zero; } }
        public Vector3 Gravity { get { Touch(); return new Vector3(0f, 0f, -9.80665f); } }

        public void SetGravityFactor(float factor) => Touch();

        public bool HasCollision { get { Touch(); return false; } }
        public void AddForce(Vector3 force) => Touch();
        public void AddTorque(Vector3 torque) => Touch();
        public void KeepAwake() => Touch();
        public float GetTerrainHeight(Vector3 pos) { Touch(); return 0f; }
        public float GetWaterLevel(Vector3 pos) { Touch(); return 0f; }
    }
}