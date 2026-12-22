// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q167 (P3.23a): the airplane recording. It runs the harness's own `airplane`
// scenario (Harness.cs 990-1003: VEHICLE_TYPE_AIRPLANE with its presets, a
// 3 x 3 x 0.5 m box 40 m above level ground at (30, 128), motor <15,0,0> held
// for the whole run) at physics rate 0 - one physics step per 1/11 s heartbeat,
// six solver collision steps inside each - on the deterministic linux-x64 joltc
// the pin records (origin Rebuilt, joltc 886e0886, Jolt e77f1755), with the
// shipped [Jolt] section (VehicleBehaviour = InWorldz and the effective
// presets the InWorldz legacy set, JoltConfig.cs 305-308) and the injected
// VehicleClock (ClockEpoch 2000-01-01T00:00:00Z; only differences reach the
// controller).
//
// This is the integrated channel the row's airborne trace closes on: the force
// and the response to the thrust, then the response to its release. The row
// names the harness `airplane` scenario, and that scenario on its own terms is
// not airborne for the whole run: the documented and legacy airplane presets
// both carry buoyancy 0 and hover off, and the pin's own test says so -
// VehicleGroundTests.cs 37 ("The airplane preset starts 40 m up and comes down
// to land within the run (its motor does not hold it up)") asserts the samples
// carry a touch, and VehicleLiftAndSwitchTests.cs 10-14 records that a level
// airplane's lift is the linear deflection and that a level airplane therefore
// sinks. The row does not accept that trace: "A ground-friction test does not
// stand in for the airborne trace." So this channel keeps the airplane the way
// the harness's own airborne scenarios keep it - `SetupBankingAirplane`
// (Harness.cs 1632-1644) holds the same vehicle up with `BUOYANCY = 1` so that
// the run measures the term under test and not gravity - and then asks the two
// questions the row names:
//
//   - the thrust: the motor <15,0,0> is held from the first heartbeat and
//     re-sent at every key repeat (Harness.cs 678-697), so the grip restarts at
//     full on every send (VehicleController.cs 1538, `MoveLinear`) and the
//     velocity climbs the motor-and-friction ramp of the legacy airplane set
//     (motor timescale 2 s, decay 60 s, forward friction 200 s -
//     VehicleController.cs 4024-4060) toward the steady speed those give;
//   - the release: this channel releases the motor at 8 s, where the scenario
//     itself would hold it for 1000 s (`DefaultHold`, Harness.cs 994). The
//     release is the harness's own: `HoldMotor` zeroes the motor once at the
//     hold (Harness.cs 687-693), the zero is a `MoveLinear` that restarts the
//     decay (VehicleController.cs 1538-1544), and with the direction at zero
//     the ramp becomes the glide the motor equation gives (VehicleMotorSolver
//     `Step` at grip 1, M = 0). The run's `ReleaseAt` is set to the hold the
//     way `SetupCar` sets it for a scenario that releases (Harness.cs 837-838:
//     `ReleaseAt = NextKey + Hold`), so the pin's own summary measures the
//     release - its speed, the two spans and the rest time - instead of leaving
//     them NaN as the never-released scenario would.
//
// Buoyancy 1 is the one parameter the scenario does not carry, and it is
// recorded as part of the run's effective set rather than assumed: the
// recording's `vehicle_floats` line carries `Buoyancy` as the controller
// answers it after the override, and `AirplaneWatch.Confirm` refuses to record
// a run whose buoyancy is not the 1 this channel holds the vehicle up with.
//
// The replay issues the calls the harness made and no others - the type call
// that installed the legacy airplane set these words are, and the buoyancy
// override (`native.rs`'s `airplane_configure`) - so both sides reach the same
// effective set by the same route, and `record-verify` pins the set itself
// byte for byte against a fresh run of the pin. The words this run's law does
// not read are carried as evidence of that set and are not re-issued: a set
// call clamps where the preset's own write did not (the attract channel's
// `HOVER_TIMESCALE` 300 against this recording's 1000, `VehicleController.cs`
// 587 against 4039), so re-issuing the recorded words would put the replay on
// a route the pin never took. The replay reads its own controller's stored set
// back and compares it with these words instead - every float, vector and the
// flag word, bit for bit, as `attract_configure` does for the attract
// channel - so the set is a witness and not inert text.
//
// What the recording carries beside the pose, per the row's "record the
// measured numbers":
//
//   - the exact corrective commands, as `AttractOracle.cs` does for the
//     attract channel: every documented float and vector param and the
//     engine's flag word, read off the live controller the scenario's type call
//     and this channel's buoyancy override left behind (`AirplaneWatch.Read`).
//     Under the shipped section the effective set is the legacy airplane
//     preset (VehicleController.cs 4024-4060, the set JoltConfig.cs 305-308
//     effective-selects under InWorldz), not the documented one the
//     `VehiclePresetDriveTests` table quotes; the Second Life numeric table is
//     not published here, as in Q165's car channel.
//   - the motor schedule `HoldMotor` derives for this run (Harness.cs 678-697):
//     the heartbeats the key is sent on and the heartbeat it is zeroed on,
//     derived from the recording's own rate, repeat and hold, which the replay
//     feeds as the harness fed it.
//   - the run's own motors, read off the controller at the second heartbeat,
//     after the scenario's first press has landed and been stepped: the two
//     vectors `ParamsVec` holds (`LinearMotorDirection` the value the setter
//     stored through `HeldLinearMotor` before it called `SetLinearMotor`,
//     VehicleController.cs 685-688 and 773-775) and whether an angular motor is
//     held at all (`AngularMotorSet`). The words are the pin's answers, not a
//     transcription of the scenario's call at Harness.cs 1001, which holds the
//     forward key alone - so the angular word is the preset's zero and the
//     replay sends the linear motor only: a zero the pin never sent is still a
//     call the pin did not make (the reason `CarOracle.cs` carries the same
//     word). `Confirm` refuses a recording whose read never happened.
//   - the airborne proof, per sample: `touching`, the actor's `IsColliding`
//     (`Harness.cs` 2016), which for a vehicle is its ground check. This run
//     never touches - buoyancy 1 holds it up and the ground is 40 m below - so
//     every sample carries 0, and a replay that lets the vehicle down would
//     diverge there before the pose did.
//
// The summary carries the pin's own figures (top speed, the release's speed and
// time, the scenario's steady window - the last two seconds of the run,
// `LastSeconds(r, s, 2.0)` at Harness.cs 1002 - the two horizontal spans, the
// rest and sleep times, the end, the awake count, the step count) and the run's
// own tilt and height figures on the carturn recording's line names, so one
// reader serves both.
//
// As for boat.txt, carturn.txt and attract-*.txt, the mode words and the box
// are read off the run itself, not transcribed: `AirplaneWatch.Read` takes them
// from the scene `Harness.Run` built and the actor its `Setup` placed while
// both are still live, and `AirplaneWatch.Confirm` refuses to record when any
// of them is not the stock mode the row requires or not a word the shipped
// section sets for itself.
//
// Two reads must match. The pinned checkout is not modified.

using System.Globalization;
using System.Reflection;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` and the param codes `Run.SetFloat` take
// (Harness.cs 639, 647, and the scenario's calls at 998-999).
// `OpenSim.Region.PhysicsModules.Jolt.Vehicles` declares a second, equal
// `Vehicle`, and this is the one the harness's own scenario names.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q167's airborne channel: the harness `airplane` scenario held
    /// up by buoyancy 1 and released at the hold, read twice.</summary>
    internal static string AirplaneText() => ReadAirplaneTwice();

    /// <summary>The release this channel asks for, in seconds of the scenario's
    /// own 15 s run: the thrust has the ramp's whole time constant (2 s, the
    /// legacy set's motor timescale) several times over by then, so the release
    /// speed is the steady speed the thrust reached, and the seven seconds
    /// after it carry the glide down under the same equation at grip 1 and
    /// motor zero.</summary>
    const float AirplaneHold = 8f;

    static string ReadAirplaneTwice()
    {
        string first = CaptureAirplane();
        string second = CaptureAirplane();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("airplane recording differed between two reads");
        return first;
    }

    // The documented float params, in the order VehicleProperties.cs 83-104
    // declares them - the enum the row's family cites. The six after them are
    // not recorded, and not because the pin's enum calls them stubs: the
    // controller reads four of them. This run reaches none of the six with an
    // effect. The mouselook pair needs a steering or banking flag the run's own
    // recorded word `00020002` does not carry (VehicleController.cs
    // 3495-3498, the reads at 3502 and 3507); the banking pair scales a roll a
    // level run never asks for (2695, the zero return at 2708-2709) or an
    // inverted airplane (2713-2714); and the motor-height pair is read every
    // step (3070, 3113) but switched off by the buoyancy 1 this channel holds
    // the airplane up with (3071-3077). The same set `AttractOracle.cs`
    // records, for the same reason; `record-verify` pins every word on this
    // line against a fresh run of the pin, and the replay reaches the set
    // through the two calls the harness made rather than by re-issuing it.
    static readonly (string Name, VehFloatParam Key)[] AirplaneFloats =
    {
        ("AngularDeflectionEfficiency", VehFloatParam.AngularDeflectionEfficiency),
        ("AngularDeflectionTimescale", VehFloatParam.AngularDeflectionTimescale),
        ("BankingEfficiency", VehFloatParam.BankingEfficiency),
        ("BankingMix", VehFloatParam.BankingMix),
        ("BankingTimescale", VehFloatParam.BankingTimescale),
        ("Buoyancy", VehFloatParam.Buoyancy),
        ("HoverEfficiency", VehFloatParam.HoverEfficiency),
        ("HoverHeight", VehFloatParam.HoverHeight),
        ("HoverTimescale", VehFloatParam.HoverTimescale),
        ("LinearDeflectionEfficiency", VehFloatParam.LinearDeflectionEfficiency),
        ("LinearDeflectionTimescale", VehFloatParam.LinearDeflectionTimescale),
        ("VerticalAttractionEfficiency", VehFloatParam.VerticalAttractionEfficiency),
        ("VerticalAttractionTimescale", VehFloatParam.VerticalAttractionTimescale),
    };

    // The vector params, in the order VehicleProperties.cs 111-125 declares
    // them, directions included: the motor direction the scenario sends lands
    // on `LinearMotorDirection` during the run, and the recorded zero at Setup
    // is the preset's, which is part of the effective set the replay holds.
    static readonly (string Name, VehVectorParam Key)[] AirplaneVecs =
    {
        ("LinearFrictionTimescale", VehVectorParam.LinearFrictionTimescale),
        ("AngularFrictionTimescale", VehVectorParam.AngularFrictionTimescale),
        ("LinearMotorDirection", VehVectorParam.LinearMotorDirection),
        ("AngularMotorDirection", VehVectorParam.AngularMotorDirection),
        ("LinearMotorOffset", VehVectorParam.LinearMotorOffset),
        ("LinearMotorTimescale", VehVectorParam.LinearMotorTimescale),
        ("AngularMotorTimescale", VehVectorParam.AngularMotorTimescale),
        ("LinearMotorDecayTimescale", VehVectorParam.LinearMotorDecayTimescale),
        ("AngularMotorDecayTimescale", VehVectorParam.AngularMotorDecayTimescale),
        ("LinearWindEfficiency", VehVectorParam.LinearWindEfficiency),
        ("AngularWindEfficiency", VehVectorParam.AngularWindEfficiency),
    };

    static string CaptureAirplane()
    {
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find("airplane");
        if (source == null)
            throw new InvalidOperationException("the harness has no airplane scenario");
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads. `Hold` is the
        // channel's own: the scenario holds its motor for 1000 s (Harness.cs
        // 994), this channel releases it at `AirplaneHold` so the run carries
        // the release the row names, and `Harness.Run` takes the hold from the
        // options or the scenario's delegates (Harness.cs 1847-1848).
        var options = new HarnessOptions
        {
            PhysicsRateHz = 0,
            ShippedConfig = true,
            Hold = AirplaneHold,
        };
        // The run's own words, read while it is live. `Harness.Run` hands back
        // only the result and disposes the scene with it, so the reads hang off
        // the scenario's own delegates: `Setup` places the box and its vehicle,
        // this channel holds it up and sets the release, and then the scene,
        // the actor and the controller's effective parameters are read while
        // both are still live; `Input` runs before every heartbeat and reads
        // whether the run held an angular motor at the second one. `Find`
        // returns the harness list's own scenario, so both delegates go back in
        // the `finally` and the list is left as found - for the second read
        // below and for every other channel this oracle writes.
        var watch = new AirplaneWatch();
        Action<Run> scenarioSetup = source.Setup;
        Action<Run> scenarioInput = source.Input;
        RunResult result;
        try
        {
            source.Setup = run =>
            {
                scenarioSetup(run);
                // Held up by buoyancy 1, the harness's own mechanism for an
                // airborne airplane (SetupBankingAirplane, Harness.cs 1638-1640):
                // the vehicle's weight goes to zero (VehicleController.cs
                // 1773-1811, the share 1 - buoyancy), so what the run measures
                // is the thrust and its release and not a fall. Set through the
                // vehicle's own record, after the scenario's `MakeVehicle` and
                // overrides, so it lands on the preset's 0.
                run.SetFloat(HarnessVehicle.BUOYANCY, 1f);
                // The release this channel asks for, recorded the way a scenario
                // that releases records it (SetupCar, Harness.cs 837-838), so
                // the pin's own summary measures the release instead of leaving
                // it NaN. `HoldMotor` reads `Hold`, not `ReleaseAt`, on the
                // heartbeat feed this run is on (Harness.cs 684-696), so this
                // changes what the summary measures and not the run.
                run.ReleaseAt = options.Hold ?? source.DefaultHold(0f);
                watch.Read(run);
            };
            source.Input = run =>
            {
                scenarioInput(run);
                watch.ReadMotor(run);
            };
            result = Harness.Run(source, options);
        }
        finally
        {
            source.Setup = scenarioSetup;
            source.Input = scenarioInput;
        }
        ConfirmLoaded(native);
        IConfig shipped = Harness.ShippedJolt();
        watch.Confirm(shipped);

        // The run's own constants: Harness.Run takes Duration and Hold from the
        // options or the scenario's delegates (Harness.cs 1847-1848).
        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? source.DefaultDuration(0f);
        double hold = options.Hold ?? source.DefaultHold(0f);
        (float[] heights, float water) = source.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario airplane\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source VehicleController.cs 1132-1175\n");
        text.Append("source VehicleController.cs 1175-1249\n");
        text.Append("source VehicleController.cs 1518-1545\n");
        text.Append("source VehicleController.cs 2768-2840\n");
        text.Append("source VehicleController.cs 1773-1811\n");
        text.Append("source VehicleController.cs 4024-4060\n");
        text.Append("source VehicleMotorSolver.cs 1-138\n");
        text.Append("source VehicleStepProvider.cs 35-160\n");
        text.Append("source VehicleProperties.cs 1-65 83-104\n");
        text.Append("source VehicleDynamicsState.cs 1-65\n");
        text.Append("source VehicleLimits.cs 80-130\n");
        text.Append("source JoltConfig.cs 63 242 305-308\n");
        text.Append("source JoltPrim.cs 2528 2614-2679\n");
        text.Append("source Harness.cs 678-711\n");
        text.Append("source Harness.cs 990-1003\n");
        text.Append("source Harness.cs 1632-1644\n");
        text.Append("source Harness.cs 1847-1848\n");
        text.Append("source VehicleGroundTests.cs 30-44\n");
        text.Append("source VehicleLiftAndSwitchTests.cs 10-14\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');

        // The vehicle choice the run's own scene and actor carried, confirmed
        // against the section the harness loaded into that scene.
        text.Append("behaviour ").Append(watch.Behaviour).Append('\n');
        text.Append("presets ").Append(watch.Presets).Append('\n');
        text.Append("vehicle_type ").Append(watch.VehicleType.ToString(CultureInfo.InvariantCulture)).Append('\n');

        // The run's inputs, as the harness ran them.
        text.Append("rate_hz ").Append(options.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(watch.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)watch.ReleaseAt)).Append('\n');
        text.Append("warm_up ").Append(options.WarmUpStep ? "1" : "0").Append('\n');
        text.Append("stop_at_rest ").Append(watch.StopAtRest ? "1" : "0").Append('\n');
        text.Append("slope ").Append(F(0f)).Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it, read off the actor the run built: the
        // scenario's AddBox asks for (3, 3, 0.5) at (30, 128, Course.Ground +
        // 40), identity (Harness.cs 997-998), and AsSimulatorAdds then sets the
        // simulator-default wood material - friction 0.6, restitution 0.5,
        // gravity modifier 1, buoyancy 0 (Harness.cs 478-491) - with AddBox's
        // density 1000. These are what the actor says it got. The vehicle's own
        // buoyancy is not among them: it is the preset's until this channel
        // overrides it, and the override is recorded on the `vehicle_floats`
        // line below, where the controller answers for it.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');

        // The exact corrective commands: the effective parameter set the
        // controller holds when the run starts - the legacy airplane preset the
        // shipped section effective-selects, under this channel's buoyancy 1 -
        // as the controller itself answers, not as the scenario's calls would be
        // re-derived. `Buoyancy` on this line is the 1 this channel holds the
        // vehicle up with, and `AirplaneWatch.Confirm` refuses any other.
        text.Append("vehicle_floats ");
        text.Append(string.Join(' ', AirplaneFloats.Select(pair =>
            pair.Name + "=" + F(watch.Float(pair.Key)))));
        text.Append('\n');
        text.Append("vehicle_vecs ");
        text.Append(string.Join(' ', AirplaneVecs.Select(pair =>
        {
            Vector3 v = watch.Vector(pair.Key);
            return pair.Name + "=" + F(v.X) + "-" + F(v.Y) + "-" + F(v.Z);
        })));
        text.Append('\n');
        text.Append("vehicle_flags ").Append(watch.Flags.ToString("X8", CultureInfo.InvariantCulture)).Append('\n');

        // The forward key the scenario holds (Harness.cs 1001) and the angular
        // key it does not - both read off the run's own controller at the second
        // heartbeat, after the scenario's first press has landed and been
        // stepped, so the words are the pin's answer and not transcribed from
        // the scenario's call. `Confirm` refuses a recording whose read never
        // happened, and the replay feeds these two words back as its input.
        Vector3 motor = watch.LinearMotor;
        Vector3 angularMotor = watch.AngularMotor;
        text.Append("motor ")
            .Append(F(motor.X)).Append(' ').Append(F(motor.Y)).Append(' ').Append(F(motor.Z))
            .Append('\n');
        text.Append("angular_motor ")
            .Append(F(angularMotor.X)).Append(' ').Append(F(angularMotor.Y)).Append(' ').Append(F(angularMotor.Z))
            .Append('\n');
        text.Append("angular_motor_held ")
            .Append(watch.AngularMotorHeld ? "1" : "0")
            .Append('\n');

        // The schedule HoldMotor derives for the motor, which it sends at every
        // key repeat and zeroes once at the hold (Harness.cs 678-697): NextKey
        // starts at 0, the key is re-sent at the first heartbeat whose Now is at
        // or past NextKey and then NextKey advances by KeyRepeat, and the first
        // heartbeat whose Now is at or past Hold zeroes it once. The replay
        // feeds the same heartbeats.
        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        var sent = new List<int>();
        int releaseBeat = -1;
        double nextKey = 0.0;
        bool released = false;
        for (int k = 0; k < frames && !released; k++)
        {
            double now = k * dt;
            if (now >= hold)
            {
                released = true;
                releaseBeat = k;
                break;
            }
            if (now >= nextKey)
            {
                sent.Add(k);
                nextKey += options.KeyRepeat;
            }
        }
        if (!released)
            throw new InvalidOperationException(
                "the airplane scenario never released its motor inside its "
                + duration.ToString("R", CultureInfo.InvariantCulture) + " s run");
        text.Append("motor_heartbeats ")
            .Append(string.Join(' ', sent.Select(k => k.ToString(CultureInfo.InvariantCulture)))).Append('\n');
        text.Append("motor_release_heartbeat ").Append(releaseBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');

        Summary summary = result.Summary;
        // The scenario has no stop rule of its own and the run carries every
        // heartbeat of its window: a run that stopped early would not be the
        // row's window and is refused here rather than recorded.
        if (result.Samples.Count != frames)
            throw new InvalidOperationException(
                "airplane ran " + result.Samples.Count.ToString(CultureInfo.InvariantCulture)
                + " samples, not the scenario's " + frames.ToString(CultureInfo.InvariantCulture) + " heartbeats");
        // The channel's release relation, checked against the pin's own release
        // measurement: this channel sets ReleaseAt to the hold, and a run that
        // measured a release elsewhere would make this recording lie about its
        // inputs.
        if (!double.IsNaN(summary.ReleaseT) && Math.Abs(summary.ReleaseT - hold) > 1e-9)
            throw new InvalidOperationException(
                "the airplane run released at " + summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture)
                + " s, not at this channel's hold " + hold.ToString("R", CultureInfo.InvariantCulture));
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, summary);
        // The run's own tilt and height figures, on the carturn recording's line
        // names so one reader serves both: the summary's max tilt over the run,
        // the peak centre height, and when the airplane left the region (NaN
        // when it never did; the summary sets it after Summarise, Harness.cs
        // 1949).
        text.Append("turn max_tilt=").Append(F(summary.MaxTilt));
        text.Append(" peak_height=").Append(F(summary.PeakHeight));
        text.Append(" left_region_t=").Append(summary.LeftRegionT.ToString("R", CultureInfo.InvariantCulture));
        text.Append('\n');

        foreach ((int index, Sample sample) in result.Samples.Index())
        {
            text.Append("i=").Append(index.ToString(CultureInfo.InvariantCulture));
            text.Append(" t=").Append(D(sample.T));
            text.Append(" px=").Append(F(sample.Position.X));
            text.Append(" py=").Append(F(sample.Position.Y));
            text.Append(" pz=").Append(F(sample.Position.Z));
            text.Append(" vx=").Append(F(sample.Velocity.X));
            text.Append(" vy=").Append(F(sample.Velocity.Y));
            text.Append(" vz=").Append(F(sample.Velocity.Z));
            text.Append(" wx=").Append(F(sample.AngularVelocity.X));
            text.Append(" wy=").Append(F(sample.AngularVelocity.Y));
            text.Append(" wz=").Append(F(sample.AngularVelocity.Z));
            text.Append(" qx=").Append(F(sample.Rotation.X));
            text.Append(" qy=").Append(F(sample.Rotation.Y));
            text.Append(" qz=").Append(F(sample.Rotation.Z));
            text.Append(" qw=").Append(F(sample.Rotation.W));
            text.Append(" tilt=").Append(F(sample.Tilt));
            text.Append(" touching=").Append(sample.Touching ? "1" : "0");
            text.Append(" awake_bodies=").Append(sample.Active.ToString(CultureInfo.InvariantCulture));
            text.Append(" height=").Append(F(sample.Height));
            text.Append('\n');
        }
        return text.ToString().Replace("\r\n", "\n");
    }

    /// <summary>The airplane run's own words, read off the scene, the actor and
    /// the controller the scenario's `Setup` left, and the checks that tie them
    /// to the shipped [Jolt] section the harness loaded into that scene, to the
    /// channel's hold-up and release, and to the mode the row requires. The
    /// reads mirror AttractWatch.Read; this watch adds the angular-motor word
    /// CarWatch carries and the buoyancy the channel holds the vehicle up
    /// with.</summary>
    sealed class AirplaneWatch
    {
        public string Behaviour;
        public string Presets;
        public int VehicleType;
        public int CollisionSteps;
        public Vector3 Size;
        public Vector3 Position;
        public Quaternion Rotation;
        public float Density;
        public float Friction;
        public float Restitution;
        public float GravityModifier;
        public float Buoyancy;
        public double ReleaseAt;
        public bool StopAtRest;

        /// <summary>The effective parameter set, as the controller answers it.</summary>
        public readonly Dictionary<VehFloatParam, float> FloatValues = new();
        public readonly Dictionary<VehVectorParam, Vector3> VecValues = new();
        public int Flags;

        /// <summary>Whether the run held an angular motor, read off the
        /// controller at the second heartbeat - after the first step has drained
        /// the first `HoldMotor`, and before any release could clear it. The
        /// scenario holds the forward key alone (Harness.cs 1001), so this is 0
        /// and a replay that sent the zero the pin never sent would feed the
        /// controller a call the pin did not make.</summary>
        public bool AngularMotorHeld;

        /// <summary>The linear and angular motor vectors the run's own controller
        /// holds after the scenario's first press, read at the second heartbeat
        /// by `ReadMotor` and written as the recording's `motor` and
        /// `angular_motor` words.</summary>
        public Vector3 LinearMotor;
        public Vector3 AngularMotor;

        /// <summary>Whether that read happened. `Confirm` refuses a recording
        /// whose motor words were never sourced from a live run.</summary>
        public bool MotorRead;

        /// <summary>The run's controller, kept from `Read` so the heartbeat read
        /// reaches its internal members without reflecting the actor again.</summary>
        public VehicleController Controller;

        private int _heartbeats;

        /// <summary>Reads the run while it is live, after the scenario's Setup
        /// has placed the box and its vehicle and this channel has set the
        /// buoyancy and the release. `JoltScene.VehicleSettings` is what
        /// `JoltConfig.ToVehicleSettings` (JoltConfig.cs 330-333) handed the
        /// controllers when the loaded section built it (JoltScene.cs 97 and
        /// 406), `CollisionSteps` the solver's count for the step rate the scene
        /// runs at (JoltScene.cs 158 and 473, from `CollisionStepsAt`,
        /// JoltConfig.cs 409-412), and the type code the one `MakeVehicle` put
        /// on the actor (Harness.cs 639-646, through SceneObjectPart's
        /// `PhysActor.VehicleType = type` at 3892). The controller is the one
        /// `EnsureVehicle` built for that type call (JoltPrim.cs 2303-2310), so
        /// its parameter reads are the run's own effective set; the scene's two
        /// words and the controller field are internal or private to their
        /// module, so they are read by reflection, as the other harness
        /// recordings read the scene's own settings.</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the airplane run's scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the airplane scenario placed no actor");
            VehicleType = actor.VehicleType;
            Size = run.ActorSize;
            Position = actor.Position;
            Rotation = actor.Orientation;
            Density = actor.Density;
            Friction = actor.Friction;
            Restitution = actor.Restitution;
            GravityModifier = actor.GravModifier;
            Buoyancy = actor.Buoyancy;
            ReleaseAt = run.ReleaseAt;
            StopAtRest = run.StopAtRest;
            VehicleController controller = (VehicleController)Member(actor, "_vehicle");
            if (controller == null)
                throw new InvalidOperationException("the actor carries no vehicle controller");
            Controller = controller;
            foreach ((string name, VehFloatParam key) in AirplaneFloats)
                FloatValues[key] = controller.GetFloatParam(key);
            foreach ((string name, VehVectorParam key) in AirplaneVecs)
                VecValues[key] = controller.GetVecParam(key);
            object props = Member(controller, "_props");
            Flags = (int)(ExtendedVehicleFlags)Member(props, "Flags");
        }

        /// <summary>Reads the run's motors at the second heartbeat - the first
        /// has not stepped yet, and the release is seven seconds away: whether an
        /// angular motor is held, and the two vectors the controller holds, which
        /// are the recording's `motor` and `angular_motor` words. The linear word
        /// is what the scenario's first press left in
        /// `ParamsVec[VehVectorParam.LinearMotorDirection]`, the value the
        /// setter stored through `HeldLinearMotor` before it called
        /// `SetLinearMotor` (VehicleController.cs 685-688, the hold at
        /// 773-775), so the word is the pin's own answer and not a transcription
        /// of the scenario's call at Harness.cs 1001.</summary>
        public void ReadMotor(Run run)
        {
            int index = _heartbeats++;
            if (index != 1)
                return;
            if (Controller == null)
                throw new InvalidOperationException("heartbeat 1 has no controller to read");
            AngularMotorHeld = (bool)Member(Controller, "AngularMotorSet");
            LinearMotor = Controller.GetVecParam(VehVectorParam.LinearMotorDirection);
            AngularMotor = Controller.GetVecParam(VehVectorParam.AngularMotorDirection);
            MotorRead = true;
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, not what the shipped section sets for itself,
        /// or not the run this channel asks for. Every expectation below is the
        /// pin's own enum member, the pin's own compiled default or the section's
        /// own key, never a transcribed word.</summary>
        public void Confirm(IConfig shipped)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values
            // (JoltConfig.cs 305-308).
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle`
            // call names (Harness.cs 998).
            int airplane = (int)HarnessVehicle.TYPE_AIRPLANE;
            if (VehicleType != airplane)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_AIRPLANE);
            // The section's own spellings, where it sets one: `VehiclePresets`
            // overrides the behaviour's set where the section sets it
            // (JoltConfig.cs 306), so a section that set it to Documented has to
            // be seen here rather than read off the run's word alone.
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
            // The solver's steps at the rate the run took. `PhysicsStepRate` is
            // 0, so `CollisionStepsAt(0)` is the section's own `CollisionSteps`
            // (JoltConfig.cs 409-412) and the scene solves with it (473).
            string steps = shipped.Get("CollisionSteps");
            if (steps == null
                || !int.TryParse(steps.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int want)
                || want != CollisionSteps)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets CollisionSteps " + (steps ?? "nothing")
                    + " and the run solved with " + CollisionSteps.ToString(CultureInfo.InvariantCulture));
            }
            // The hold-up this channel's trace is airborne on: the vehicle's
            // buoyancy, as the controller answers it after the override. Any
            // other value and the run is the falling scenario the row does not
            // accept, not the airborne trace it does.
            float buoyancy = FloatValues[VehFloatParam.Buoyancy];
            if (buoyancy != 1f)
                throw new InvalidOperationException(
                    "the run's vehicle buoyancy is " + buoyancy.ToString("R", CultureInfo.InvariantCulture)
                    + "; this channel holds the airplane up with 1 (SetupBankingAirplane, Harness.cs 1639)");
            // The release this channel asks for: the run's ReleaseAt is the
            // hold, and the scenario's own never-released hold is not it.
            if (Math.Abs(ReleaseAt - AirplaneHold) > 1e-12)
                throw new InvalidOperationException(
                    "the run released at " + ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                    + " s, not at this channel's hold "
                    + AirplaneHold.ToString("R", CultureInfo.InvariantCulture));
            // The two motor words the recording carries are read off the run's
            // controller at the second heartbeat. A recording whose read never
            // happened would be writing literals again, and a non-finite one
            // would hand the replay an input the pin never held.
            if (!MotorRead)
                throw new InvalidOperationException(
                    "the run's motors were never read at heartbeat 1, so its motor words are not the pin's");
            if (!float.IsFinite(LinearMotor.X) || !float.IsFinite(LinearMotor.Y)
                || !float.IsFinite(LinearMotor.Z) || !float.IsFinite(AngularMotor.X)
                || !float.IsFinite(AngularMotor.Y) || !float.IsFinite(AngularMotor.Z))
                throw new InvalidOperationException(
                    "the run's motor vectors are not finite: " + LinearMotor + " and " + AngularMotor);
        }

        public float Float(VehFloatParam key) => FloatValues[key];
        public Vector3 Vector(VehVectorParam key) => VecValues[key];

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's airplane channel requires " + want);
        }

        /// <summary>A key the section leaves out takes the module's compiled
        /// default, which the run's own word already says; one it sets must
        /// spell what the run ended up with.</summary>
        static void Same(IConfig shipped, string key, string got)
        {
            string raw = shipped.Get(key);
            if (raw == null)
                return;
            if (!string.Equals(raw.Trim(), got, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets " + key + " = " + raw.Trim()
                    + " and the run ran with " + got);
        }
    }
}