// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// vehicle.txt: Q472's vehicle parameter recording (P4.G8.9), what the pinned
// Phlox engine leaves on the part after each of the row's seven calls
// (LSLSystemAPI.cs 2557-2627 and 22346-22353 at Pin10 7dbaf74dd6), read back
// through the store the calls write: SceneObjectPart.VehicleParams, the
// SOPVehicle the part holds (SceneObjectPart.cs 3847-3859), whose vd is the
// VehicleData record (VehicleConstants.cs 191-265). Three sections, one harness
// each; every case is a script the tool rez's into the section's part, pumps to
// its says, and then reads off the part:
//
// - root: the row's own cases on a nonphysical root prim. Every case clears the
//   part first (llSetVehicleType(0), which nulls the store) so no case reads a
//   record a previous one left, and every case ends with two says: "done", and
//   the word llGetVehicleFlags() reads back, which is the one figure a script
//   can see of the store (22346-22353). The cases are: the eight types the
//   validity gate admits and the two it refuses; every one of the 30 codes a
//   float call admits — its guard (2574-2577) refuses only when the value is
//   not a number and neither VehicleFloatParamValid (2551-2552: 24 to 40 but
//   for 30, 31, 34 and 35, and InWorldz's 11001 to 11006) nor
//   VehicleVectorParamValid (2553-2554) admits the code, so the thirty are
//   those two sets' union, and ProcessFloatVehicleParam handles twenty-eight of
//   them, the two wind efficiencies being vector-only fields whose cases tie
//   the no-op — each at a value inside its range, so a code that wrote another
//   field reads back a different store; the clamp and floor edges those
//   in-range values cannot reach; every one of the 11 codes a vector call
//   admits; the seven rotation cases, the Halcyon normalization and the 1e-6
//   floor under it included; the flag word added, removed, removed whole, an
//   unknown bit, and a part that is not a vehicle; and the four calls a part
//   that is not a vehicle refuses.
// - physical: the same part with PrimFlags.Physics, the state
//   ParentGroup.UsesPhysics reads (SceneObjectGroup.cs 510-514), over eight of
//   the same cases. No body of the row consults a physics flag: the file's four
//   UsesPhysics tests are in llSetScale (2042), llSetRegionPos (2215),
//   llRotLookAt (11312) and the object-details switch's OBJECT_PHYSICS case
//   (11467), and none is 2557-2627 or 22346-22353. Neither body refuses a
//   physical prim either: the six YEngine bodies (LSL_Api.cs 8479-8537) carry
//   no validity gate, no NaN test and no null-host check at all, and that file
//   declares no llGetVehicleFlags at all; the shared API file does refuse a
//   physical prim somewhere, at llSetKeyframedMotion's (9410-9411), which is
//   Q470's row. D124 makes Phlox the reference, so this section records what
//   Phlox does and docs/found/Q472.md carries the divergence.
// - linkset: the script in a child prim of a two-prim linkset. The pin's bodies
//   call m_host.ParentGroup.RootPart, so a child's script writes the ROOT's
//   store and reads it back, and the child itself holds none. The recording
//   carries the root's store and a child-store line that must read none.
//
// A `store` line is the whole record in a fixed field order, so a wrong field,
// clamp, preset or cap anywhere shows up and not only in the field the case
// touched. Its first two figures are the type and the flags as decimals; then
// each of the 41 remaining fields of VehicleData in declaration order, each
// float as the eight uppercase hex digits of its IEEE-754 bits (so a -0 is told
// from a 0 and a NaN from any other NaN), each Vector3 as three of those
// concatenated, the reference frame as four, and an optional field that holds
// nothing as `none`. The order is: linear_motor_direction,
// linear_friction_timescale, linear_motor_decay_timescale,
// linear_motor_timescale, linear_motor_offset, angular_motor_direction,
// angular_motor_timescale, angular_motor_decay_timescale,
// angular_friction_timescale, angular_deflection_efficiency,
// angular_deflection_timescale, linear_deflection_efficiency,
// linear_deflection_timescale, banking_efficiency, banking_mix,
// banking_timescale, hover_height, hover_efficiency, hover_timescale, buoyancy,
// vertical_attraction_efficiency, vertical_attraction_timescale,
// reference_frame, linear_motor_timescale_axes,
// linear_motor_decay_timescale_axes, angular_motor_timescale_axes,
// angular_motor_decay_timescale_axes, mouselook_azimuth, mouselook_altitude,
// banking_azimuth, disable_motors_above, disable_motors_after,
// inverted_banking_modifier, linear_wind_efficiency, angular_wind_efficiency,
// linear_motor_run_age, linear_motor_run_direction, linear_motor_run_target,
// angular_motor_run_age, angular_motor_run_direction, angular_motor_run_target.
// A part with no store answers `store none`, which is what a TYPE_NONE, an
// unset part and every call a non-vehicle part refuses leave.
//
// The six running-state fields at the end are a region crossing's, not a
// script's, and no case here writes one; they are in the order so that a stray
// write shows up rather than going unread.
//
// The file's lines, in order: `pin`, then per section `section`, `engine`, one
// `case` / `script` / `said` / `store` group per case (the linkset section adds
// `child-store`), and `queue`. Every `said` line is recorded, the
// DEBUG_CHANNEL refusals included: the pin's LSLError (277) runs
// ScriptShoutError, which puts `Script error: LSL Runtime Error: ...` on
// DEBUG_CHANNEL and lets the script run on, and a recording that dropped those
// lines could not tell a refused call from one that stored nothing.
// vehicle.sha256 is the SHA-256 of vehicle.txt alone (Q432).
// vehicle-scripts.lsl is every case's script, each behind a `// == name ==`
// marker, and vehicle-cases.txt the name and the statements of each. The Rust
// compare in crates/ferroan-scene/src/frame/tests/vehicle_replay.rs replays the
// three sections through the region-start path and compares every line.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class VehicleSet : RecordingSet
    {
        public override string Name => "vehicle";

        public override string Record(string revision, bool yengine) => RunVehicle(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("vehicle-scripts.lsl", VehicleScriptsText()), ("vehicle-cases.txt", VehicleCasesText()) };
    }

    // ── The vehicle cases (Q472, P4.G8.9) ─────────────────────────────────────

    // One case: its name, the statements its script runs in state_entry, and
    // the expressions a case list carries beside them.
    private readonly record struct VehicleCase(string Name, string Body, string Expressions);

    // The statements every case opens with. The first nulls the part's store,
    // so a case that makes a vehicle starts from none and a case that refuses
    // one starts from none; the second makes a car, the type every parameter
    // case runs on, whose own row (SOPVehicle.cs 424-450) is what a parameter
    // case's store read carries.
    private const string VehicleClear = "llSetVehicleType(0);";
    private const string VehicleCar = "llSetVehicleType(2);";

    // The two says every case ends with: that it ran, and the word
    // llGetVehicleFlags() reads back.
    private const string VehicleDone = "llSay(0, \"done\");";
    private const string VehicleFlagsSay = "llSay(0, (string)llGetVehicleFlags());";

    // The eight types VehicleTypeValid (LSLSystemAPI.cs 2550) admits, in the
    // pin's own order.
    private const string VehicleTypes = "0 1 2 3 4 5 10001 10002";

    // Every code a float call admits, with the value this set sends it: the
    // guard at 2574-2577 refuses only when the value is not a number and
    // neither VehicleFloatParamValid (2551-2552: 24 to 40 but for 30, 31, 34
    // and 35, and InWorldz's six) nor VehicleVectorParamValid (2553-2554)
    // admits the code, and the two sets are disjoint, so the thirty are their
    // union: the eleven the second adds are the vector codes a single float
    // also sets (2573's own comment) and the two wind efficiencies.
    // ProcessFloatVehicleParam
    // (96-239) handles twenty-eight of the thirty and has no default arm, so
    // the two wind efficiencies — vector-only fields — store nothing, and
    // their cases tie that no-op, which is the one arm a reader of the switch
    // alone would miss. Every value is inside its range, so the case proves
    // the code reached its own field and not another's; the edges are their
    // own cases below.
    private static readonly (int Code, string Value)[] VehicleFloatCodes =
    {
        (24, "1.25"), (25, "0.75"), (26, "3.5"), (27, "0.5"), (28, "0.25"),
        (29, "4.5"), (32, "0.35"), (33, "5.5"), (36, "0.45"), (37, "6.5"),
        (38, "-0.65"), (39, "0.55"), (40, "7.5"),
        (11001, "0.3"), (11002, "0.4"), (11003, "0.5"), (11004, "1.5"),
        (11005, "2.5"), (11006, "-1.5"),
        (16, "8.5"), (17, "9.5"), (18, "3.0"), (19, "2.0"), (20, "1.0"),
        (30, "11.5"), (31, "12.5"), (34, "13.5"), (35, "14.5"),
        // The two the vector gate adds and ProcessFloatVehicleParam does not
        // handle: a car's wind efficiencies stay as its row left them.
        (12001, "0.35"), (12002, "0.45"),
    };

    // Every code a vector call admits (VehicleVectorParamValid, 2553-2554),
    // with the vector this set sends it.
    private static readonly (int Code, string Value)[] VehicleVectorCodes =
    {
        (16, "<1.5, 2.5, -3.5>"), (17, "<1.0, 2.0, 3.0>"), (18, "<60.0, 0.0, 0.0>"),
        (19, "<0.0, 25.132, 0.0>"), (20, "<0.0, 0.0, 400.0>"),
        (30, "<0.0, 5.0, -1.0>"), (31, "<2.0, 2.0, 2.0>"),
        (34, "<1.0, 1.0, 1.0>"), (35, "<3.0, 1.0, 2.0>"),
        (12001, "<50.0, -50.0, 1.0>"), (12002, "<1.0, 2.0, 3.0>"),
    };

    // The cases the physical section runs: one for each of the row's calls plus
    // the read, so a body that consulted ParentGroup.UsesPhysics would answer
    // differently here and fail the compare.
    private static readonly string[] VehiclePhysicalCases =
    {
        "type-boat", "float-24", "float-11006", "float-18-cap", "vector-18",
        "vector-12001", "rotation-normalized", "flags-set",
    };

    private static readonly VehicleCase[] VehicleCases = BuildVehicleCases();

    private static VehicleCase VehicleCaseOf(string name, string[] steps)
        => new(name, VehicleSteps(steps), VehicleOneLine(string.Join(" ", steps)));

    /// <summary>
    /// The case list's second column on one line. Seven of the row's cases carry
    /// a statement with a line feed of their own — the two flag cases that call
    /// twice, `float-nan` and `float-infinite`, which declare the value first,
    /// and the three per-axis and wind cases that do the same — and joined
    /// verbatim those spills pushed the record over a second line, so the list
    /// held seven lines more than the set has cases. Every other set's list is
    /// one record per line; this keeps it so.
    /// </summary>
    private static string VehicleOneLine(string text)
    {
        List<string> words = new();
        foreach (string word in text.Split(' ', '\n', '\r', '\t'))
        {
            if (word.Length > 0)
            {
                words.Add(word);
            }
        }

        return string.Join(" ", words);
    }

    /// <summary>
    /// A case that runs on a car: the clear, the car, the case's own calls, the
    /// two says.
    /// </summary>
    private static VehicleCase VehicleOnCar(string name, params string[] calls)
    {
        List<string> steps = new() { VehicleClear, VehicleCar };
        steps.AddRange(calls);
        steps.Add(VehicleDone);
        steps.Add(VehicleFlagsSay);
        return VehicleCaseOf(name, steps.ToArray());
    }

    /// <summary>
    /// A case that runs on a part that is not a vehicle: the clear, the case's
    /// own calls, the two says.
    /// </summary>
    private static VehicleCase VehicleOnNoVehicle(string name, params string[] calls)
    {
        List<string> steps = new() { VehicleClear };
        steps.AddRange(calls);
        steps.Add(VehicleDone);
        steps.Add(VehicleFlagsSay);
        return VehicleCaseOf(name, steps.ToArray());
    }

    private static string VehicleSteps(string[] steps) => string.Join("\n        ", steps);

    private static VehicleCase[] BuildVehicleCases()
    {
        List<VehicleCase> cases = new();

        // The types. Each one clears first, so the store a case reads is the
        // one its own type built and not a previous type's.
        foreach (string text in VehicleTypes.Split(' '))
        {
            int code = int.Parse(text, CultureInfo.InvariantCulture);
            string name = code switch
            {
                0 => "type-none",
                1 => "type-sled",
                2 => "type-car",
                3 => "type-boat",
                4 => "type-airplane",
                5 => "type-balloon",
                10001 => "type-sailboat",
                10002 => "type-motorcycle",
                _ => throw new InvalidOperationException("the type list carries " + text),
            };
            cases.Add(VehicleCaseOf(name, new[] { VehicleClear, "llSetVehicleType(" + code + ");", VehicleDone, VehicleFlagsSay }));
        }
        // The two a type call refuses, each over a car so the recording shows
        // the store the refusal left: the shout, and a car still on the part.
        cases.Add(VehicleOnCar("type-invalid-six", "llSetVehicleType(6);"));
        cases.Add(VehicleOnCar("type-invalid-negative", "llSetVehicleType(-1);"));

        // Every float code, at a value inside its range.
        foreach ((int code, string value) in VehicleFloatCodes)
        {
            cases.Add(VehicleOnCar("float-" + code, "llSetVehicleFloatParam(" + code + ", " + value + ");"));
        }

        // The edges the in-range values cannot reach: the hover height's lack of
        // a floor, the timescale floor, the two efficiency clamps, the mouselook
        // and banking azimuth floors, the inverted banking modifier's cap, the
        // three direction and offset caps, a refused code, a refused NaN, and a
        // float value for a per-axis code clearing the axes a vector value left.
        cases.Add(VehicleOnCar("float-24-negative", "llSetVehicleFloatParam(24, -2.0);"));
        cases.Add(VehicleOnCar("float-26-floor", "llSetVehicleFloatParam(26, 0.005);"));
        cases.Add(VehicleOnCar("float-27-high", "llSetVehicleFloatParam(27, 30.0);"));
        cases.Add(VehicleOnCar("float-27-low", "llSetVehicleFloatParam(27, -30.0);"));
        cases.Add(VehicleOnCar("float-38-low", "llSetVehicleFloatParam(38, -2.0);"));
        cases.Add(VehicleOnCar("float-11001-floor", "llSetVehicleFloatParam(11001, 0.0);"));
        cases.Add(VehicleOnCar("float-11006-high", "llSetVehicleFloatParam(11006, 50.0);"));
        cases.Add(VehicleOnCar("float-18-cap", "llSetVehicleFloatParam(18, 40.0);"));
        cases.Add(VehicleOnCar("float-19-cap", "llSetVehicleFloatParam(19, 20.0);"));
        cases.Add(VehicleOnCar("float-20-cap", "llSetVehicleFloatParam(20, 400.0);"));
        cases.Add(VehicleOnCar("float-invalid-code", "llSetVehicleFloatParam(99, 1.0);"));
        // A NaN is made at run time, as the numeric run makes its own
        // (P4.F1.11): the pin's compiler cannot fold a literal to one, and a
        // folded argument would not reach the guard the case is about.
        cases.Add(VehicleOnCar("float-nan", "float nan = llSqrt(-1.0);\n        llSetVehicleFloatParam(24, nan);"));
        // An infinity is made the same way, from the runtime cast the numeric
        // run uses, so the refusal's own text — .NET's en-US spelling of an
        // infinite float, U+221E — is recorded and not assumed.
        cases.Add(VehicleOnCar("float-infinite", "float inf = (float)\"1e999\";\n        llSetVehicleFloatParam(99, inf);"));
        cases.Add(VehicleOnCar("float-30-clears-axes",
            "llSetVehicleVectorParam(30, <2.0, 3.0, 4.0>);\n        llSetVehicleFloatParam(30, 15.5);"));

        // Every vector code.
        foreach ((int code, string value) in VehicleVectorCodes)
        {
            cases.Add(VehicleOnCar("vector-" + code, "llSetVehicleVectorParam(" + code + ", " + value + ");"));
        }
        // The vector edges: a component that is not a number, a wind efficiency
        // past its cap with an infinite component, an infinite component to a
        // per-axis code, a refused code, and the two forms of one code leaving
        // the single value and the axes alone.
        //
        // The last of those three is the one the body's guard cannot reach. The
        // vector guard tests only for a NaN (2591-2592), so an infinite
        // component passes it and reaches SetVehicleVectorParam, where PerAxis
        // (320-323) tests float.IsFinite and stores nothing; the wind efficiency
        // goes through the same test (309-312). A port that refused only a NaN
        // would store these and read them back.
        cases.Add(VehicleOnCar("vector-18-nan", "llSetVehicleVectorParam(18, <llSqrt(-1.0), 0.0, 0.0>);"));
        cases.Add(VehicleOnCar("vector-12001-infinite",
            "vector wind = <(float)\"1e999\", 0.0, 0.0>;\n        llSetVehicleVectorParam(12001, wind);"));
        cases.Add(VehicleOnCar("vector-30-infinite",
            "vector axes = <(float)\"1e999\", 0.0, 0.0>;\n        llSetVehicleVectorParam(30, axes);"));
        cases.Add(VehicleOnCar("vector-invalid-code", "llSetVehicleVectorParam(99, <1.0, 2.0, 3.0>);"));
        cases.Add(VehicleOnCar("vector-30-keeps-single",
            "llSetVehicleFloatParam(30, 15.5);\n        llSetVehicleVectorParam(30, <2.0, 3.0, 4.0>);"));

        // The rotation. The reference frame alone is admitted (2555), the body
        // normalizes what it stores (2613), and its guard runs after the
        // null-host test the other two parameter calls run before (2607).
        //
        // The last three tie `NormalizedRot`'s own branch (2028-2032: the
        // identity for a length under 1e-6, and for a NaN one). A NaN component
        // never reaches it — the guard above refuses one first, which is what
        // `rotation-nan` records as a refusal and not as a normalize — so the
        // branch's only way in from a script is a zero or a sub-floor length,
        // and the two sides of the floor are what the last two carry.
        cases.Add(VehicleOnCar("rotation-unit", "llSetVehicleRotationParam(44, <0.0, 0.0, 0.0, 1.0>);"));
        cases.Add(VehicleOnCar("rotation-normalized", "llSetVehicleRotationParam(44, <0.0, 0.0, 2.0, 0.0>);"));
        cases.Add(VehicleOnCar("rotation-invalid-code", "llSetVehicleRotationParam(43, <0.0, 0.0, 0.0, 1.0>);"));
        cases.Add(VehicleOnCar("rotation-nan", "llSetVehicleRotationParam(44, <llSqrt(-1.0), 0.0, 0.0, 1.0>);"));
        cases.Add(VehicleOnCar("rotation-zero", "llSetVehicleRotationParam(44, <0.0, 0.0, 0.0, 0.0>);"));
        cases.Add(VehicleOnCar("rotation-under-floor", "llSetVehicleRotationParam(44, <0.0000005, 0.0, 0.0, 0.0>);"));
        cases.Add(VehicleOnCar("rotation-over-floor", "llSetVehicleRotationParam(44, <0.000002, 0.0, 0.0, 0.0>);"));

        // The flags: added, removed, removed whole, an unknown bit, and the
        // word a part that is not a vehicle refuses.
        cases.Add(VehicleOnCar("flags-set", "llSetVehicleFlags(97);"));
        cases.Add(VehicleOnCar("flags-remove", "llSetVehicleFlags(97);\n        llRemoveVehicleFlags(64);"));
        cases.Add(VehicleOnCar("flags-remove-all", "llSetVehicleFlags(97);\n        llRemoveVehicleFlags(-1);"));
        cases.Add(VehicleOnCar("flags-unknown-bit", "llSetVehicleFlags(536870912);"));
        cases.Add(VehicleOnNoVehicle("flags-on-no-vehicle", "llSetVehicleFlags(97);"));

        // The four calls a part that is not a vehicle refuses: the store is
        // null, so all four return before the store and before the actor
        // (3914-3915, 3927-3928, 3940-3941 and 3953-3954) and the part stays
        // without one.
        cases.Add(VehicleOnNoVehicle("no-vehicle-float", "llSetVehicleFloatParam(24, 1.25);"));
        cases.Add(VehicleOnNoVehicle("no-vehicle-vector", "llSetVehicleVectorParam(18, <1.0, 2.0, 3.0>);"));
        cases.Add(VehicleOnNoVehicle("no-vehicle-rotation", "llSetVehicleRotationParam(44, <0.0, 0.0, 0.0, 1.0>);"));

        return cases.ToArray();
    }

    private static string RunVehicle(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── root ──
        using (var h = VehicleHarness(yengine))
        {
            var part = VehiclePart(h, physical: false);
            Line(sb, "section root");
            Line(sb, "engine " + h.Engine.Name);
            int queue = RunVehicleSection(sb, h, part, part, VehicleCases);
            Line(sb, "queue " + queue);
        }

        // ── physical ──
        using (var h = VehicleHarness(yengine))
        {
            var part = VehiclePart(h, physical: true);
            Line(sb, "section physical");
            Line(sb, "engine " + h.Engine.Name);
            VehicleCase[] cases = VehicleCases.Where(c => Array.IndexOf(VehiclePhysicalCases, c.Name) >= 0).ToArray();
            Require(cases.Length == VehiclePhysicalCases.Length,
                "the physical section matches " + cases.Length + " cases, not " + VehiclePhysicalCases.Length);
            int queue = RunVehicleSection(sb, h, part, part, cases);
            Line(sb, "queue " + queue);
        }

        // ── linkset: the script in the child, the store on the root ──
        using (var h = VehicleHarness(yengine))
        {
            var root = SceneHelpers.AddSceneObject(h.Scene, "VehicleRoot", Owner);
            var childGroup = SceneHelpers.AddSceneObject(h.Scene, "VehicleChild", Owner);
            var child = childGroup.RootPart;
            root.LinkToGroup(childGroup);
            root.RootPart.AbsolutePosition = PrimAt;
            child.AbsolutePosition = new Vector3(14.5f, 40f, 23f);
            // OnRezScript resolves the script's host through this very lookup
            // (PhloxEngine.cs), so a child the scene no longer resolves would
            // rez into a null host and answer the null host's return.
            Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            Line(sb, "section linkset");
            Line(sb, "engine " + h.Engine.Name);
            VehicleCase[] cases = new[] { VehicleCaseByName("type-boat"), VehicleCaseByName("flags-set") };
            int queue = RunVehicleSection(sb, h, child, root.RootPart, cases);
            Line(sb, "queue " + queue);
        }

        return sb.ToString();
    }

    private static VehicleCase VehicleCaseByName(string name)
    {
        foreach (VehicleCase c in VehicleCases)
        {
            if (c.Name == name) return c;
        }

        throw new InvalidOperationException("no vehicle case is named " + name);
    }

    /// <summary>
    /// A harness for the vehicle sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay, including the
    /// DEBUG_CHANNEL refusals this recording carries.
    /// </summary>
    private static SchedulerHarness VehicleHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    private static SceneObjectPart VehiclePart(SchedulerHarness h, bool physical)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        // The flag after the part is in the scene, as the scale set sets it:
        // the scene never sees a physical part here, so no actor is made and
        // UsesPhysics reads the flag alone.
        if (physical)
        {
            part.AddFlag(PrimFlags.Physics);
        }

        return part;
    }

    /// <summary>
    /// One section's run: every case in order, each its own script rez'd into
    /// the part the script runs on, pumped to its says and read off the part
    /// whose store the calls write — the same part everywhere but the linkset
    /// section, where the script runs on the child and the store is the root's.
    /// Returns the queue the section's last tap left.
    /// </summary>
    private static int RunVehicleSection(
        StringBuilder sb, SchedulerHarness h, SceneObjectPart scriptPart, SceneObjectPart storePart,
        VehicleCase[] cases)
    {
        EventTap last = null;
        foreach (VehicleCase c in cases)
        {
            string script = VehicleScript(c);
            int saidBefore = h.SaidOn.Count;
            UUID item = h.RezScriptInto(scriptPart, script);
            var tap = new EventTap(h, item);
            last = tap;
            if (!tap.PumpUntil(() => h.SaidOn.Count > saidBefore && h.RunStateOf(item) == "Waiting", Cap))
            {
                throw new InvalidOperationException(
                    "the vehicle case " + c.Name + " did not say its line: " + h.Diagnose(item));
            }

            // A fixed window after it, so a line that comes later is recorded
            // too. No timer is armed here, so the window is short.
            tap.PumpFor(TimeSpan.FromMilliseconds(150));
            if (h.RunStateOf(item) != "Waiting")
            {
                throw new InvalidOperationException(
                    "the vehicle case " + c.Name + " left the script " + h.RunStateOf(item));
            }

            Line(sb, "case " + c.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
            foreach (var (channel, message) in h.SaidOn.Skip(saidBefore))
            {
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            }

            VehicleWriteStore(sb, storePart);
            if (!ReferenceEquals(scriptPart, storePart))
            {
                // The child holds no store of its own: the pin's bodies reach
                // the root's record and never the part the script runs on.
                Line(sb, "child-store " + (scriptPart.VehicleParams is null ? "none" : "set"));
            }
        }

        return last?.Queue().Count ?? 0;
    }

    private static string VehicleScript(VehicleCase c)
        => "default\n{\n    state_entry()\n    {\n        " + c.Body + "\n        llSay(0, \"" + c.Name + "\");\n    }\n}\n";

    /// <summary>
    /// Every case's script, each behind a <c>// == name ==</c> marker as the
    /// keyframed set writes its own (Q470), so the Rust replay runs the exact
    /// source the recording's <c>script</c> line hashes and not a copy of the
    /// builder.
    /// </summary>
    private static string VehicleScriptsText()
    {
        var sb = new StringBuilder();
        foreach (VehicleCase c in VehicleCases)
        {
            sb.Append("// == ").Append(c.Name).Append(" ==\n");
            sb.Append(VehicleScript(c));
        }

        return sb.ToString();
    }

    private static string VehicleCasesText()
    {
        var sb = new StringBuilder();
        foreach (VehicleCase c in VehicleCases)
        {
            sb.Append(c.Name).Append('\t').Append(c.Expressions).Append('\n');
        }

        return sb.ToString();
    }

    // ── The store read-back ───────────────────────────────────────────────────

    /// <summary>
    /// The vehicle parameter store the engine left on the part, in the fixed
    /// field order the file header names, read off the pin's own record through
    /// reflection so the set carries no reference the csproj does not already
    /// have: <c>SceneObjectPart.VehicleParams</c> (3847-3859) and its <c>vd</c>,
    /// the <c>VehicleData</c> struct (VehicleConstants.cs 191-265). A part with
    /// no store answers <c>store none</c>.
    /// </summary>
    private static void VehicleWriteStore(StringBuilder sb, SceneObjectPart part)
    {
        object? vehicle = part.VehicleParams;
        if (vehicle is null)
        {
            Line(sb, "store none");
            return;
        }

        object record = VehicleRecordField(vehicle, "vd");
        var fields = new List<string>
        {
            VehicleInt32Text(VehicleRecordField(record, "m_type")),
            VehicleInt32Text(VehicleRecordField(record, "m_flags")),
            VehicleVec(VehicleRecordField(record, "m_linearMotorDirection")),
            VehicleVec(VehicleRecordField(record, "m_linearFrictionTimescale")),
            VehicleBit(VehicleRecordField(record, "m_linearMotorDecayTimescale")),
            VehicleBit(VehicleRecordField(record, "m_linearMotorTimescale")),
            VehicleVec(VehicleRecordField(record, "m_linearMotorOffset")),
            VehicleVec(VehicleRecordField(record, "m_angularMotorDirection")),
            VehicleBit(VehicleRecordField(record, "m_angularMotorTimescale")),
            VehicleBit(VehicleRecordField(record, "m_angularMotorDecayTimescale")),
            VehicleVec(VehicleRecordField(record, "m_angularFrictionTimescale")),
            VehicleBit(VehicleRecordField(record, "m_angularDeflectionEfficiency")),
            VehicleBit(VehicleRecordField(record, "m_angularDeflectionTimescale")),
            VehicleBit(VehicleRecordField(record, "m_linearDeflectionEfficiency")),
            VehicleBit(VehicleRecordField(record, "m_linearDeflectionTimescale")),
            VehicleBit(VehicleRecordField(record, "m_bankingEfficiency")),
            VehicleBit(VehicleRecordField(record, "m_bankingMix")),
            VehicleBit(VehicleRecordField(record, "m_bankingTimescale")),
            VehicleBit(VehicleRecordField(record, "m_VhoverHeight")),
            VehicleBit(VehicleRecordField(record, "m_VhoverEfficiency")),
            VehicleBit(VehicleRecordField(record, "m_VhoverTimescale")),
            VehicleBit(VehicleRecordField(record, "m_VehicleBuoyancy")),
            VehicleBit(VehicleRecordField(record, "m_verticalAttractionEfficiency")),
            VehicleBit(VehicleRecordField(record, "m_verticalAttractionTimescale")),
            VehicleQuat(VehicleRecordField(record, "m_referenceFrame")),
            VehicleOptVec(VehicleRecordField(record, "m_linearMotorTimescaleAxes")),
            VehicleOptVec(VehicleRecordField(record, "m_linearMotorDecayTimescaleAxes")),
            VehicleOptVec(VehicleRecordField(record, "m_angularMotorTimescaleAxes")),
            VehicleOptVec(VehicleRecordField(record, "m_angularMotorDecayTimescaleAxes")),
            VehicleBit(VehicleRecordField(record, "m_mouselookAzimuth")),
            VehicleBit(VehicleRecordField(record, "m_mouselookAltitude")),
            VehicleBit(VehicleRecordField(record, "m_bankingAzimuth")),
            VehicleBit(VehicleRecordField(record, "m_disableMotorsAbove")),
            VehicleBit(VehicleRecordField(record, "m_disableMotorsAfter")),
            VehicleBit(VehicleRecordField(record, "m_invertedBankingModifier")),
            VehicleOptVec(VehicleRecordField(record, "m_linearWindEfficiency")),
            VehicleOptVec(VehicleRecordField(record, "m_angularWindEfficiency")),
            VehicleOptBit(VehicleRecordField(record, "m_linearMotorRunAge")),
            VehicleOptVec(VehicleRecordField(record, "m_linearMotorRunDirection")),
            VehicleOptVec(VehicleRecordField(record, "m_linearMotorRunTarget")),
            VehicleOptBit(VehicleRecordField(record, "m_angularMotorRunAge")),
            VehicleOptVec(VehicleRecordField(record, "m_angularMotorRunDirection")),
            VehicleOptVec(VehicleRecordField(record, "m_angularMotorRunTarget")),
        };
        Line(sb, "store " + string.Join(" ", fields));
    }

    private static object? VehicleRecordField(object owner, string name)
    {
        FieldInfo? info = owner.GetType().GetField(name, BindingFlags.Public | BindingFlags.Instance);
        Require(info is not null, "the vehicle record has no field " + name);
        return info!.GetValue(owner);
    }

    /// <summary>An enum's own integer, as the recording spells it.</summary>
    private static string VehicleInt32Text(object boxed)
        => Convert.ToInt32(boxed, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture);

    /// <summary>One float's IEEE-754 bits, eight uppercase hex digits.</summary>
    private static string VehicleBit(object boxed)
    {
        uint bits = BitConverter.SingleToUInt32Bits(Convert.ToSingle(boxed, CultureInfo.InvariantCulture));
        return bits.ToString("X8", CultureInfo.InvariantCulture);
    }

    private static string VehicleVec(object boxed)
    {
        Vector3 v = (Vector3)boxed;
        return VehicleBit(v.X) + VehicleBit(v.Y) + VehicleBit(v.Z);
    }

    private static string VehicleQuat(object boxed)
    {
        Quaternion q = (Quaternion)boxed;
        return VehicleBit(q.X) + VehicleBit(q.Y) + VehicleBit(q.Z) + VehicleBit(q.W);
    }

    private static string VehicleOptVec(object? boxed)
        => boxed is null ? "none" : VehicleVec(boxed);

    private static string VehicleOptBit(object? boxed)
        => boxed is null ? "none" : VehicleBit(boxed);
}