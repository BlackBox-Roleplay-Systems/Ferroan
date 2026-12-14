// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q161 (P3.20b): the boat recording. It runs the harness's own `boat` scenario
// (Harness.cs 973-989: VEHICLE_TYPE_BOAT with its presets on 10 m of water — a
// flat terrain level of 10 m under a water plane at 20 m, `Course.Heightmap`
// 401-411 and `Course.Water` 389 — motor <5,0,0> held for 5 s then released,
// 30 s, stop at rest) at physics rate 0 — one physics step per 1/11 s
// heartbeat, six solver collision steps inside each ([Jolt] CollisionSteps 6 at rate 0,
// JoltConfig.cs 409-412) — on the deterministic linux-x64 joltc the pin records
// (origin Rebuilt, joltc 886e0886, Jolt e77f1755), with the shipped [Jolt]
// section (HarnessOptions.ShippedConfig, so VehicleBehaviour = InWorldz and the
// effective presets are the InWorldz legacy set, JoltConfig.cs 305-308) and the
// injected VehicleClock (ClockEpoch 2000-01-01T00:00:00Z, Harness.cs 1819 and
// 1872; only differences reach the controller).
//
// The run is the C# side of the vehicle channel's envelope: the row closes on
// the callback seam once per collision step including its lifetime, and on the
// boat motor ramp, buoyancy and force per slice, integrated over the same water
// and clock at most 2 percent on steady linear speed and 3 percent on distance
// (docs/plans/PHASE3-PHYSICS.md, the vehicle integrals channel). The recording
// therefore carries:
//
//   - the provenance of the run (anchor, revision, baseline, the scenario's own
//     source lines) and the effective vehicle choice (behaviour, preset set,
//     type code);
//   - the run's inputs: the heartbeat, the rate, the collision steps, the
//     duration, the hold, the key repeat and the release, the warm-up step, the
//     stop-at-rest rule, the water plane, the terrain formula and a digest of
//     its 256 row heights, and the box as the harness's Setup placed it (size,
//     position, rotation, density, the simulator-default material's friction and
//     restitution, the gravity modifier and buoyancy it carries);
//   - the motor schedule the harness's HoldMotor derives from those constants
//     (Harness.cs 678-698: the heartbeat each key repeat lands on and the one
//     that releases it), so a replay feeds the same events at the same
//     heartbeats instead of re-deriving them;
//   - one sample line per heartbeat: the post-step position, linear and angular
//     velocity, rotation, the actor's IsColliding (for a vehicle its ground
//     check) and the engine's awake-body count;
//   - the pin's own Summary figures (Harness.Summarise 2100-2160), including the
//     steady speed and the two distance spans the envelope compares.
//
// Two reads must match. The pinned checkout is not modified.

using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt.Harness;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q161's boat channel: the harness `boat` scenario, read twice.</summary>
    internal static string BoatText()
    {
        string first = CaptureBoat();
        string second = CaptureBoat();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("boat recording differed between two reads");
        return first;
    }

    static string CaptureBoat()
    {
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find("boat");
        if (source == null)
            throw new InvalidOperationException("the harness has no boat scenario");
        var options = new HarnessOptions { PhysicsRateHz = 0 };
        RunResult result = Harness.Run(source, options);
        ConfirmLoaded(native);

        // The run's own constants: Harness.Run takes Duration and Hold from the
        // options or the scenario's delegates (Harness.cs 1847-1848), and the
        // boat scenario sets its release to the hold (Harness.cs 984).
        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? source.DefaultDuration(0f);
        double hold = options.Hold ?? source.DefaultHold(0f);
        double releaseAt = hold;
        (float[] heights, float water) = source.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario boat\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source JoltPrim.cs 2663-2686\n");
        text.Append("source VehicleStepProvider.cs 75-99\n");
        text.Append("source VehicleController.cs 1018-1037\n");
        text.Append("source VehicleController.cs 1132-1175\n");
        text.Append("source JoltVehicleBody.cs 28-166\n");
        text.Append("source Harness.cs 973-989\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');

        // The vehicle choice the shipped config gives. The type code is
        // VEHICLE_TYPE_BOAT (Vehicle.cs: boat = 3).
        text.Append("behaviour InWorldz\n");
        text.Append("presets Legacy\n");
        text.Append("vehicle_type 3\n");

        // The run's inputs, as the harness ran them.
        text.Append("rate_hz ").Append(options.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps 6\n");
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)releaseAt)).Append('\n');
        text.Append("warm_up 1\n");
        text.Append("stop_at_rest 1\n");
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it: AddBox's size is the full dimension, at
        // (60, 128, Course.Water + 0.5), identity, density 1000 and the
        // simulator-default wood material (AsSimulatorAdds: friction 0.6,
        // restitution 0.5, gravity modifier 1, buoyancy 0).
        text.Append("box_size ").Append(F(3f)).Append(' ').Append(F(1.5f)).Append(' ').Append(F(0.5f)).Append('\n');
        text.Append("box_position ").Append(F(60f)).Append(' ').Append(F(128f)).Append(' ').Append(F(water + 0.5f)).Append('\n');
        text.Append("box_rotation 00000000 00000000 00000000 3F800000\n");
        text.Append("box_density ").Append(F(1000f)).Append('\n');
        text.Append("box_friction ").Append(F(0.6f)).Append('\n');
        text.Append("box_restitution ").Append(F(0.5f)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(1f)).Append('\n');
        text.Append("box_buoyancy ").Append(F(0f)).Append('\n');
        text.Append("motor ").Append(F(5f)).Append(' ').Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');

        // The motor schedule HoldMotor derives: NextKey starts at 0, the key is
        // re-sent at the first heartbeat whose Now is at or past NextKey and then
        // NextKey advances by KeyRepeat, and the first heartbeat whose Now is at
        // or past Hold zeroes it once. The replay feeds the same heartbeats.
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
        // measurement: a scenario that stopped releasing at the hold would make
        // this recording lie about its inputs.
        if (!double.IsNaN(summary.ReleaseT) && Math.Abs(summary.ReleaseT - releaseAt) > 1e-9)
            throw new InvalidOperationException(
                "the boat scenario released at " + summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture)
                + " s, not at its hold " + releaseAt.ToString("R", CultureInfo.InvariantCulture));
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, summary);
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

    static void AppendSummary(StringBuilder text, Summary summary)
    {
        text.Append("summary");
        text.Append(" top_speed=").Append(F(summary.TopSpeed));
        text.Append(" release_t=").Append(summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture));
        text.Append(" release_speed=").Append(F(summary.ReleaseSpeed));
        text.Append(" steady_speed=").Append(F(summary.SteadySpeed));
        text.Append(" steady_horizontal=").Append(F(summary.SteadyHorizontalSpeed));
        text.Append(" distance_before_release=").Append(F(summary.DistanceBeforeRelease));
        text.Append(" distance_after_release=").Append(F(summary.DistanceAfterRelease));
        text.Append(" time_to_rest=").Append(summary.TimeToRest.ToString("R", CultureInfo.InvariantCulture));
        text.Append(" end=").Append(F(summary.End.X)).Append(' ').Append(F(summary.End.Y)).Append(' ').Append(F(summary.End.Z));
        text.Append(" sleep_after=").Append(summary.SleepAfter.ToString("R", CultureInfo.InvariantCulture));
        text.Append(" active_at_end=").Append(summary.ActiveAtEnd.ToString(CultureInfo.InvariantCulture));
        text.Append(" steps=").Append(summary.Steps.ToString(CultureInfo.InvariantCulture));
        text.Append(" non_finite=").Append(summary.NonFinite.ToString(CultureInfo.InvariantCulture));
        text.Append('\n');
    }

    static byte[] RawBytes(float[] values)
    {
        var bytes = new byte[values.Length * 4];
        for (int i = 0; i < values.Length; i++)
            BitConverter.GetBytes(values[i]).CopyTo(bytes, i * 4);
        return bytes;
    }
}
