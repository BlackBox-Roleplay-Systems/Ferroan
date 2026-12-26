// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q165 (P3.22a): the car recording. It runs the harness's own `car` scenario
// (Harness.cs 908-917: VEHICLE_TYPE_CAR with its presets only, motor <8,0,0>
// held for 3 s then released, 20 s on level ground facing east at (165, 85),
// stop at rest) at physics rate 0 — one physics step per 1/11 s heartbeat, six
// solver collision steps inside each — on the deterministic linux-x64 joltc
// the pin records (origin Rebuilt, joltc 886e0886, Jolt e77f1755), with the
// shipped [Jolt] section (VehicleBehaviour = InWorldz and the effective
// presets the InWorldz legacy set, JoltConfig.cs 305-308) and the injected
// VehicleClock (ClockEpoch 2000-01-01T00:00:00Z; only differences reach the
// controller).
//
// This is the integrated channel the row's ground branch closes on: the release
// speed and the displacement of the same configured car the carturn recording
// drives, with the turn's own tilt and peak height beside them, over the same
// ground and clock (docs/plans/PHASE3-PHYSICS.md, the vehicle integrals
// envelope: at most 2 percent on steady linear speed and 3 percent on
// distance). `car` and `carturn` are the one SetupCar (Harness.cs 818-840)
// with the angular motor left out, so the two recordings share their box,
// their ground, their clock and their motor schedule and differ by the turn
// alone.
//
// What this channel adds over Q162's is the ground branch's own two words, per
// heartbeat, because at the shipped factor of 1 the branch changes no
// trajectory and a recording of the pose alone cannot tell it from a port that
// never ran it:
//
//   - `touching` on every sample line, the actor's `IsColliding`
//     (`Harness.cs` 2016) — the harness's own contact state, which for a
//     vehicle is its ground check (`JoltPrim.cs` 2616-2621);
//   - `gravity i=<k> v=<bits> contact=<0|1>` lines, the share the pin's own
//     controller wrote to the body and the contact flag it armed with, read
//     off the run's `VehicleStepProvider` while it is still live.
//
// The read sits at the heartbeat's `Input`, which the harness calls before the
// step (`Harness.cs` 1916-1918), so `i=k` carries the state the step `k-1`
// left: the share written inside that step's collision steps, and the
// `IsColliding` its `Arm` was given (`JoltPrim.cs` 2678). Heartbeat 0 has no
// provider yet — `Setup` has not placed the car — so the lines start at 1.
// The provider is disarmed while the rest rule holds the car and once it
// sleeps (`JoltPrim.cs` 2637-2655 arms none), and its cache then keeps the last
// share written, exactly as the body keeps the factor it was last given; a
// replay reads its own body between Updates and sees the same stickiness.
//
// `ground_gravity_factor` is the factor the run used, read off the pin's own
// scene (`JoltScene.VehicleGroundGravityFactor`, 85, which is what
// `JoltPrim.cs` 2528 hands the controller) and confirmed against the shipped
// section's own key. The row names it at 1: the ground branch multiplies by it
// and nothing more, so a recording that does not carry the number cannot show
// which factor the run applied.
//
// As for boat.txt and carturn.txt, the mode words and the box are read off the
// run itself, not transcribed: `CarWatch.Read` takes them from the scene
// `Harness.Run` built and the actor its `Setup` placed while both are still
// live, and `CarWatch.Confirm` refuses to record when any of them is not the
// stock mode the row requires or not a word the shipped section sets for
// itself. The Second Life numeric table (`VehiclePresetDriveTests.cs` 31-49,
// whose runs call `.SecondLife()` at line 47) is not published here: this
// channel is the stock InWorldz recording the row proves.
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
// The enum `Harness.MakeVehicle` takes (Harness.cs 639, and the scenario's call
// through SetupCar at 827). `OpenSim.Region.PhysicsModules.Jolt.Vehicles`
// declares a second, equal `Vehicle`, and this is the one the harness's own
// scenario names.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q165's car channel: the harness `car` scenario, read twice. The
    /// name carries `Drive` because `CrossingOracle.cs` 151 has a `CarText` of
    /// its own; that file is out of this project (`JoltRecordOracle.csproj`), so
    /// the two never meet in one compile, and the distinct name keeps them from
    /// meeting in a reader's eye either.</summary>
    internal static string CarDriveText()
    {
        string first = CaptureCar();
        string second = CaptureCar();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("car recording differed between two reads");
        return first;
    }

    static string CaptureCar()
    {
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find("car");
        if (source == null)
            throw new InvalidOperationException("the harness has no car scenario");
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        // The run's own words, read while it is live. `Harness.Run` hands back
        // only the result and disposes the scene with it, so both reads hang off
        // the scenario's own delegates: `Setup` places the car and then the
        // scene and the actor are read while they are live, and `Input` runs
        // before every heartbeat and reads the ground branch's two words off the
        // provider the last step armed. `Find` returns the harness list's own
        // scenario, so both go back in the `finally` and the list is left as
        // found — for the second read below and for every other channel this
        // oracle writes.
        var watch = new CarWatch();
        Action<Run> scenarioSetup = source.Setup;
        Action<Run> scenarioInput = source.Input;
        RunResult result;
        try
        {
            source.Setup = run =>
            {
                scenarioSetup(run);
                watch.Read(run);
            };
            source.Input = run =>
            {
                watch.ReadGround(run);
                scenarioInput(run);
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
        // options or the scenario's delegates (Harness.cs 1847-1848), and
        // SetupCar sets the release to the first key plus the hold (Harness.cs
        // 837-838; the non-region feed starts the key at 0, so it is the hold).
        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? source.DefaultDuration(0f);
        double hold = options.Hold ?? source.DefaultHold(0f);
        double releaseAt = hold;
        (float[] heights, float water) = source.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario car\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source VehicleController.cs 408-409\n");
        text.Append("source VehicleController.cs 1175-1249\n");
        text.Append("source VehicleController.cs 1773-1811\n");
        text.Append("source VehicleController.cs 2274-2302\n");
        text.Append("source VehicleController.cs 312-334\n");
        text.Append("source VehicleStepProvider.cs 35-160\n");
        text.Append("source VehicleProperties.cs 1-65 83-104\n");
        text.Append("source VehicleDynamicsState.cs 1-65\n");
        text.Append("source JoltConfig.cs 63 242 305-308\n");
        text.Append("source JoltPrim.cs 2528 2614-2679\n");
        text.Append("source Harness.cs 818-840 848-852\n");
        text.Append("source Harness.cs 908-917\n");
        text.Append("source VehicleGroundTests.cs 13-27 80-96\n");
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
        // The ground branch's own factor, as the pin's scene held it and handed
        // it to the controller (JoltScene.cs 85, JoltPrim.cs 2528).
        text.Append("ground_gravity_factor ").Append(F(watch.GroundGravity)).Append('\n');

        // The run's inputs, as the harness ran them.
        text.Append("rate_hz ").Append(options.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(watch.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)releaseAt)).Append('\n');
        text.Append("warm_up 1\n");
        text.Append("stop_at_rest 1\n");
        text.Append("slope ").Append(F(0f)).Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it, read off the actor the run built:
        // AddBoxOnGround sets the centre at the terrain height plus half the box
        // plus 2 cm (Harness.cs 600-603), and AsSimulatorAdds then sets the
        // simulator-default wood material — friction 0.6, restitution 0.5,
        // gravity modifier 1, buoyancy 0 (Harness.cs 478-491) — with AddBox's
        // density 1000. The scenario asks for (2, 1, 0.5) at (165, 85) facing
        // east on the flat course; these are what the actor says it got.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');
        // The forward key and the one the carturn recording adds. The car
        // scenario holds the forward key alone (Harness.cs 915).
        text.Append("motor ").Append(F(8f)).Append(' ').Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');
        text.Append("angular_motor ").Append(F(0f)).Append(' ').Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');
        // Whether the run held an angular motor at all, read off the controller
        // after its first step (`HoldMotor`'s nullable angular argument,
        // Harness.cs 678-711). The car scenario holds the forward key alone, so
        // this is 0 and the replay sends the linear motor only: a zero the pin
        // never sent is still a call the pin did not make.
        text.Append("angular_motor_held ")
            .Append(watch.AngularMotorHeld ? "1" : "0")
            .Append('\n');

        // The schedule HoldMotor derives for the motor, which it sends at every
        // key repeat and zeroes once at the hold (Harness.cs 678-711): NextKey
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
        text.Append("motor_heartbeats ")
            .Append(string.Join(' ', sent.Select(k => k.ToString(CultureInfo.InvariantCulture)))).Append('\n');
        text.Append("motor_release_heartbeat ").Append(releaseBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');

        Summary summary = result.Summary;
        // The scenario's release relation, checked against the pin's own release
        // measurement: SetupCar releases at the first key plus the hold, and a
        // scenario that released elsewhere would make this recording lie about
        // its inputs.
        if (!double.IsNaN(summary.ReleaseT) && Math.Abs(summary.ReleaseT - releaseAt) > 1e-9)
            throw new InvalidOperationException(
                "the car scenario released at " + summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture)
                + " s, not at its hold " + releaseAt.ToString("R", CultureInfo.InvariantCulture));
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, summary);
        // The run's own tilt and height figures, on the carturn recording's line
        // names so one reader serves both: the summary's max tilt over the run,
        // the peak centre height, and when the car left the region (NaN when it
        // never did; the summary sets it after Summarise, Harness.cs 1949).
        text.Append("turn max_tilt=").Append(F(summary.MaxTilt));
        text.Append(" peak_height=").Append(F(summary.PeakHeight));
        text.Append(" left_region_t=").Append(summary.LeftRegionT.ToString("R", CultureInfo.InvariantCulture));
        text.Append('\n');

        // The ground branch's two words per heartbeat. `i=k` is the heartbeat
        // whose `Input` was read, and the words are the ones the step `k-1`
        // left: the share the controller wrote inside it
        // (`VehicleController.ApplyGravity` 1808-1811 through
        // `VehicleStepProvider.SetGravityFactor` 140-146) and the contact flag
        // its `Arm` took (`JoltPrim.cs` 2678, `VehicleStepProvider._hasCollision`
        // 45). Heartbeat 0 is absent: `Setup` had not placed the car, so no
        // provider existed to arm. A share that is not a number is recorded as
        // its own bits, which is what the replay compares.
        foreach (CarGroundBeat beat in watch.Beats)
        {
            text.Append("gravity i=").Append(beat.Index.ToString(CultureInfo.InvariantCulture));
            text.Append(" v=").Append(F(beat.Share));
            text.Append(" contact=").Append(beat.Contact ? "1" : "0");
            text.Append('\n');
        }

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
            text.Append(" touching=").Append(sample.Touching ? "1" : "0");
            text.Append(" awake_bodies=").Append(sample.Active.ToString(CultureInfo.InvariantCulture));
            text.Append(" height=").Append(F(sample.Height));
            text.Append('\n');
        }
        return text.ToString().Replace("\r\n", "\n");
    }

    /// <summary>One heartbeat's read of the ground branch: the heartbeat index
    /// whose `Input` ran, the gravity share the previous step left on the body
    /// and the contact flag the previous step armed with. The share is the
    /// provider's own cache (`VehicleStepProvider._appliedGravityFactor`, 47),
    /// which is NaN until the first step writes one.</summary>
    internal readonly record struct CarGroundBeat(int Index, float Share, bool Contact);

    /// <summary>The car run's own words, read off the scene and the actor the
    /// scenario's `Setup` placed, and the checks that tie them to the shipped
    /// [Jolt] section the harness loaded into that scene and to the mode the row
    /// requires. The reads mirror CarTurnWatch.Read; this watch adds the two the
    /// ground branch turns on — the section's factor and the controller's — and
    /// the per-heartbeat pair.</summary>
    sealed class CarWatch
    {
        public string Behaviour;
        public string Presets;
        public int VehicleType;
        public int CollisionSteps;
        public float GroundGravity;
        public Vector3 Size;
        public Vector3 Position;
        public Quaternion Rotation;
        public float Density;
        public float Friction;
        public float Restitution;
        public float GravityModifier;
        public float Buoyancy;

        /// <summary>The per-heartbeat reads, in the order the harness called
        /// `Input`. Only the heartbeats whose step armed a provider are kept,
        /// from 1 on: heartbeat 0 runs before `Setup` has placed the car.</summary>
        public readonly List<CarGroundBeat> Beats = new();

        /// <summary>Whether the run held an angular motor, read off the
        /// controller at the second heartbeat — after the first step has drained
        /// the first `HoldMotor`, and before any release could clear it.
        /// `HoldMotor`'s angular argument is nullable
        /// (`Harness.cs` 678-711): the carturn scenario passes the turn key and
        /// sends `ANGULAR_MOTOR_DIRECTION` with the linear one at every repeat
        /// and zeroes it with it at the hold; the car scenario passes none and
        /// never sends it, which leaves the controller's angular decay index at
        /// infinity and `AngularMotorSet` (`VehicleController.cs` 426) false. A
        /// replay that sent the zero the car scenario never sent would feed the
        /// controller a call the pin did not make.</summary>
        public bool AngularMotorHeld;

        /// <summary>The run's controller, kept from `Read` so the heartbeat read
        /// reaches its internal members without reflecting the actor again.</summary>
        public VehicleController Controller;

        private int _heartbeats;

        /// <summary>Reads the run while it is live. `JoltScene.VehicleSettings`
        /// is what `JoltConfig.ToVehicleSettings` (JoltConfig.cs 330-333) handed
        /// the controllers when the loaded section built it (JoltScene.cs 97 and
        /// 406), `VehicleGroundGravityFactor` the section's own key carried to
        /// the controller (JoltScene.cs 85, JoltPrim.cs 2528), `CollisionSteps`
        /// the solver's count for the step rate the scene runs at (JoltScene.cs
        /// 158 and 473, from `CollisionStepsAt`, JoltConfig.cs 409-412), and the
        /// type code the one `MakeVehicle` put on the actor (Harness.cs 639-646,
        /// through SceneObjectPart's `PhysActor.VehicleType = type` at 3892).
        /// The scene's two are internal to the module, the controller's property
        /// is public on a private field and the last is internal to the harness's
        /// record, so they are read by reflection, as the other harness
        /// recordings read the scene's own settings.</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the car run's scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            GroundGravity = (float)Member(scene, "VehicleGroundGravityFactor");
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the car scenario placed no actor");
            VehicleType = actor.VehicleType;
            // The factor the controller actually holds, which the host assigned
            // from the scene's at registration (JoltPrim.cs 2528). The two are
            // the same number or the run is not the stock one this channel
            // records. `VehicleControl` (JoltPrim.cs 186) is the internal
            // accessor for the private `_vehicle` field.
            VehicleController car = (VehicleController)Member(actor, "VehicleControl");
            Controller = car;
            if (car.GroundGravityFactor != GroundGravity)
                throw new InvalidOperationException(
                    "the scene's VehicleGroundGravityFactor is " + GroundGravity.ToString("R", CultureInfo.InvariantCulture)
                    + " and the controller holds " + car.GroundGravityFactor.ToString("R", CultureInfo.InvariantCulture));
            Size = run.ActorSize;
            Position = actor.Position;
            Rotation = actor.Orientation;
            Density = actor.Density;
            Friction = actor.Friction;
            Restitution = actor.Restitution;
            GravityModifier = actor.GravModifier;
            Buoyancy = actor.Buoyancy;
        }

        /// <summary>Reads the ground branch's two words off the provider the
        /// last step armed, before this heartbeat's step runs. The first
        /// heartbeat has no provider — `Setup` has not placed the car — and the
        /// rest rule's heartbeats arm none, but the provider survives them with
        /// the last share it wrote, so every heartbeat from 1 on is read.</summary>
        public void ReadGround(Run run)
        {
            int index = _heartbeats++;
            if (index == 0)
                return;
            if (index == 1)
                AngularMotorHeld = (bool)Member(Controller, "AngularMotorSet");
            object provider = Private(run.Actor, "_vehicleStepProvider");
            if (provider == null)
                throw new InvalidOperationException(
                    "heartbeat " + index.ToString(CultureInfo.InvariantCulture)
                    + " has no vehicle step provider; the car scenario armed none");
            Beats.Add(new CarGroundBeat(
                index,
                (float)Private(provider, "_appliedGravityFactor"),
                (bool)Private(provider, "_hasCollision")));
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, or not what the shipped section sets for
        /// itself. Every expectation below is the pin's own enum member, the
        /// pin's own compiled default or the section's own key, never a
        /// transcribed word.</summary>
        public void Confirm(IConfig shipped)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values
            // (JoltConfig.cs 305-308).
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle`
            // call names through SetupCar (Harness.cs 827).
            int car = (int)HarnessVehicle.TYPE_CAR;
            if (VehicleType != car)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_CAR);
            // The section's own spellings, where it sets one: `VehiclePresets`
            // overrides the behaviour's set where the section sets it
            // (JoltConfig.cs 306), so a section that set it to Documented has to
            // be seen here rather than read off the run's word alone.
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
            // The ground branch's factor, against the section's own key where it
            // sets one and against the compiled default where it does not
            // (JoltConfig.cs 63, read at 242 with the range 0 to 1).
            string key = shipped.Get("VehicleGroundGravityFactor");
            if (key == null)
            {
                if (GroundGravity != 1f)
                    throw new InvalidOperationException(
                        "the shipped [Jolt] section sets no VehicleGroundGravityFactor and the run used "
                        + GroundGravity.ToString("R", CultureInfo.InvariantCulture)
                        + "; the compiled default is 1");
            }
            else if (!float.TryParse(key.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out float want)
                || want != GroundGravity)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets VehicleGroundGravityFactor = " + key.Trim()
                    + " and the run used " + GroundGravity.ToString("R", CultureInfo.InvariantCulture));
            }
            // The solver's steps at the rate the run took. `PhysicsStepRate` is
            // 0, so `CollisionStepsAt(0)` is the section's own `CollisionSteps`
            // (JoltConfig.cs 409-412) and the scene solves with it (473).
            string steps = shipped.Get("CollisionSteps");
            if (steps == null
                || !int.TryParse(steps.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int count)
                || count != CollisionSteps)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets CollisionSteps " + (steps ?? "nothing")
                    + " and the run solved with " + CollisionSteps.ToString(CultureInfo.InvariantCulture));
            }
        }

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's car channel requires " + want);
        }

        /// <summary>A key the section leaves out takes the module's compiled
        /// default, which the run's own word already says; one it sets must spell
        /// what the run ended up with.</summary>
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

    /// <summary>A private field, read as itself and allowed to be null: `Member`
    /// answers a null as an error, and the actor's step provider is null before
    /// the run arms one.</summary>
    static object Private(object target, string name)
    {
        const BindingFlags flags = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
        FieldInfo field = target.GetType().GetField(name, flags);
        if (field == null)
            throw new InvalidOperationException(target.GetType().Name + " has no field " + name);
        return field.GetValue(target);
    }
}