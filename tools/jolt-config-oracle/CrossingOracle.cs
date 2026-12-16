// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Calls JoltPrim.CrossingFailure (944-955) and LeaveOutOfBounds (902-908) on an
// uninitialised prim. The parked body is a recording id, so Unpark restores it
// and does not cook. A parked id of 0 still clamps the pose. CreateBody counts
// one rebuild request and returns an invalid id, so the replacement is not
// cooked. LeaveOutOfBounds with a valid body removes that body.
// Foundation.Init is not called.
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Backend;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;

namespace Ferroan.JoltConfigOracle;

static class CrossingOracle
{
    internal static string Capture()
    {
        if (!BitConverter.IsLittleEndian)
            throw new InvalidOperationException("the crossing digest is little-endian");
        string first = Build();
        string second = Build();
        if (first != second)
            throw new InvalidOperationException("crossing capture differed between two reads");
        return first;
    }

    // Q204 (P3.84): the vehicle variant of the same method. CrossingFailure's
    // `_vehicle?.StopMotors()` (JoltPrim.cs 954) runs inside the away lock, after
    // the clamps and the zeroed velocity and before Unpark (955). The prim carries
    // the pin's own controller (VehicleController.cs 875-901) on the rig the
    // VehicleStepOracle cases run on, with both motors set and running, and the
    // words are recorded before the call, after it and after the host's next
    // BeginUpdate - the Update that lands a queued stop (RefreshSnapshot
    // 232-273; JoltPrim.cs 2536 sets DeferStateChanges on the host that steps
    // inside its collision steps). The capture refuses a banking rig that did not
    // bank and a running rig whose motors were not running.
    internal static string CaptureVehicle()
    {
        if (!BitConverter.IsLittleEndian)
            throw new InvalidOperationException("the vehicle crossing digest is little-endian");
        string first = BuildVehicle();
        string second = BuildVehicle();
        if (first != second)
            throw new InvalidOperationException("vehicle crossing capture differed between two reads");
        return first;
    }

    static string BuildVehicle()
    {
        Type primType = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltPrim")
            ?? throw new InvalidOperationException("JoltPrim was not in the Jolt assembly");
        var identity = new Quaternion(0f, 0f, 0f, 1f);
        var moving = new Vector3(1f, 2f, 3f);
        var spinning = new Vector3(4f, 5f, 6f);
        var position = new Vector3(-4f, 300f, 10f);

        var cases = new StringBuilder();
        var caseDigests = new StringBuilder();

        void Keep(string name, bool defer, bool banking, VehicleFailure failure)
        {
            var words = new StringBuilder();
            words.Append("case ").Append(name).Append('\n');
            words.Append("kind vehicle-stop\n");
            words.Append("defer ").Append(defer ? "1" : "0").Append('\n');
            words.Append("banking ").Append(banking ? "1" : "0").Append('\n');
            words.Append("region 256 256\n");
            words.Append(PoseText("before", failure.Before));
            CarText(words, "car_before", failure.BeforeCar);
            words.Append(PoseText("after", failure.After));
            CarText(words, "car_call", failure.CallCar);
            CarText(words, "car_update", failure.UpdateCar);
            words.Append("threw ").Append(failure.After.Threw).Append('\n');
            words.Append("removed ").Append(failure.After.Removed ? "true" : "false").Append('\n');
            words.Append("rebuilds ").Append(failure.After.Rebuilds.ToString(CultureInfo.InvariantCulture)).Append('\n');
            string block = words.ToString();
            using var sha = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            foreach (string line in block.Split('\n'))
            {
                if (line.Length > 0 && (line.StartsWith("before_", StringComparison.Ordinal)
                    || line.StartsWith("after_", StringComparison.Ordinal)
                    || line.StartsWith("car_", StringComparison.Ordinal)))
                    sha.AppendData(Encoding.UTF8.GetBytes(line + "\n"));
            }
            string digest = Convert.ToHexString(sha.GetHashAndReset());
            cases.Append(block).Append("digest ").Append(digest).Append('\n');
            caseDigests.Append(digest);
        }

        var deferred = RecordVehicleFailure(primType, identity, moving, spinning, position, defer: true, banking: false, away: "Crossing");
        ExpectRunning("vehicle-stop-deferred", deferred.BeforeCar);
        Keep("vehicle-stop-deferred", true, false, deferred);

        var atOnce = RecordVehicleFailure(primType, identity, moving, spinning, position, defer: false, banking: false, away: "Crossing");
        ExpectRunning("vehicle-stop-now", atOnce.BeforeCar);
        Keep("vehicle-stop-now", false, false, atOnce);

        var banked = RecordVehicleFailure(primType, identity, moving, spinning, position, defer: true, banking: true, away: "Crossing");
        ExpectRunning("vehicle-stop-banking", banked.BeforeCar);
        if (banked.BeforeCar.BankingDirection == 0f)
            throw new InvalidOperationException("vehicle-stop-banking did not bank");
        Keep("vehicle-stop-banking", true, true, banked);

        var ignored = RecordVehicleFailure(primType, identity, moving, spinning, position, defer: true, banking: false, away: "None");
        ExpectRunning("vehicle-stop-ignored", ignored.BeforeCar);
        Keep("vehicle-stop-ignored", true, false, ignored);

        using var global = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        global.AppendData(Encoding.UTF8.GetBytes(caseDigests.ToString()));

        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("method CrossingFailure\n");
        text.Append("method StopMotors\n");
        text.Append("source JoltPrim.cs 944-958\n");
        text.Append("source JoltPrim.cs 2536\n");
        text.Append("source VehicleController.cs 232-273\n");
        text.Append("source VehicleController.cs 292-301\n");
        text.Append("source VehicleController.cs 394-430\n");
        text.Append("source VehicleController.cs 875-901\n");
        text.Append("source VehicleStateQueueTests.cs 23-31\n");
        text.Append("source VehicleBehaviourRig.cs 19-137\n");
        text.Append("native not_called\n");
        text.Append("byte_order little-endian\n");
        text.Append("update ").Append(Bits(VehicleStepOracle.Update)).Append('\n');
        text.Append("clock 2000-01-01T00:00:00Z\n");
        text.Append("digest ").Append(Convert.ToHexString(global.GetHashAndReset())).Append('\n');
        text.Append(cases);
        return text.ToString();
    }

    // The motors were set and running when the case started: both decay clocks
    // finite and both motors reported set. A rig that does not satisfy this has a
    // bug of its own, not a recording.
    static void ExpectRunning(string name, CarWords before)
    {
        if (!before.LinearSet || !before.AngularSet
            || float.IsPositiveInfinity(before.LinearDecay) || float.IsPositiveInfinity(before.AngularDecay))
            throw new InvalidOperationException(name + ": the motors were not running before the stop");
    }

    static void CarText(StringBuilder words, string prefix, CarWords car)
    {
        words.Append(prefix).Append("_linear_decay ").Append(Bits(car.LinearDecay)).Append('\n');
        words.Append(prefix).Append("_angular_decay ").Append(Bits(car.AngularDecay)).Append('\n');
        words.Append(prefix).Append("_linear_set ").Append(car.LinearSet ? "1" : "0").Append('\n');
        words.Append(prefix).Append("_angular_set ").Append(car.AngularSet ? "1" : "0").Append('\n');
        words.Append(prefix).Append("_linear_direction ").Append(Vec3(car.LinearDirection)).Append('\n');
        words.Append(prefix).Append("_angular_direction ").Append(Vec3(car.AngularDirection)).Append('\n');
        words.Append(prefix).Append("_linear_target ").Append(Vec3(car.LinearTarget)).Append('\n');
        words.Append(prefix).Append("_angular_target ").Append(Vec3(car.AngularTarget)).Append('\n');
        words.Append(prefix).Append("_banking ").Append(Bits(car.BankingDirection)).Append(' ').Append(Bits(car.BankingTarget)).Append('\n');
        words.Append(prefix).Append("_linear_delta ").Append(Vec3(car.LinearDelta)).Append('\n');
        words.Append(prefix).Append("_angular_delta ").Append(Vec3(car.AngularDelta)).Append('\n');
        words.Append(prefix).Append("_running_linear ").Append(VehicleStepOracle.Running(car.RunningLinear)).Append('\n');
        words.Append(prefix).Append("_running_angular ").Append(VehicleStepOracle.Running(car.RunningAngular)).Append('\n');
    }

    // One vehicle-variant CrossingFailure: the prim away as given, the controller
    // running as MakeVehicleRig leaves it, the call, then the host's next Update.
    static VehicleFailure RecordVehicleFailure(Type primType, Quaternion orientation, Vector3 linear, Vector3 angular, Vector3 position, bool defer, bool banking, string away)
    {
        var scene = new JoltScene();
        var backend = new RecordingBackend { RecordCrossing = true, RecordVehicleRestore = true };
        SetRegion(scene, 256, 256);
        object prim = Prim(primType, scene, backend, away, position, linear, angular, orientation, 0u, 1u);
        var rig = MakeVehicleRig(defer, banking);
        SetField(prim, "_vehicle", rig.Car);
        Pose before = Read(prim, backend, "none");
        CarWords beforeCar = CarWordsOf(rig.Car);
        string threw = "none";
        try
        {
            Invoke(prim, "CrossingFailure", null);
        }
        catch (ArgumentException)
        {
            threw = "ArgumentException";
        }
        CarWords callCar = CarWordsOf(rig.Car);
        rig.Car.BeginUpdate(VehicleStepOracle.Update);
        CarWords updateCar = CarWordsOf(rig.Car);
        Pose after = Read(prim, backend, threw);
        return new VehicleFailure(before, after, beforeCar, callCar, updateCar);
    }

    // The controller the crossing's StopMotors acts on: the VehicleStepOracle rig
    // (the pin's own BehaviourRig mirror), the two motors set and run. The banking
    // rig is an InWorldz car banked by its roll, under the motor-height rule's
    // 0.5 m/s so the rule is off and the motors are the stop's to stop; the
    // documented rig runs 0.8 s, under CheckResetMotors' one-second staleness.
    static VehicleStepOracle.Rig MakeVehicleRig(bool defer, bool banking)
    {
        var settings = banking
            ? new VehicleSettings { Behaviour = VehicleBehaviour.InWorldz }
            : new VehicleSettings();
        var rig = new VehicleStepOracle.Rig(settings, Vehicle.TYPE_CAR, gravity: false);
        rig.Car.DeferStateChanges = defer;
        if (banking)
        {
            rig.Car.ProcessFloatVehicleParam(Vehicle.BANKING_EFFICIENCY, 0.5f);
            rig.Car.ProcessFloatVehicleParam(Vehicle.BANKING_MIX, 0f);
            rig.Car.ProcessFloatVehicleParam(Vehicle.BANKING_TIMESCALE, 2f);
            rig.Car.ProcessVectorVehicleParam(Vehicle.LINEAR_MOTOR_DIRECTION, new Vector3(0.4f, 0f, 0f));
            rig.Car.ProcessVectorVehicleParam(Vehicle.ANGULAR_MOTOR_DIRECTION, new Vector3(0f, 0f, 1f));
            rig.Tilt(15, 0);
            for (int i = 0; i < 3; i++)
                rig.StepUpdate(VehicleStepOracle.Update, 1);
        }
        else
        {
            rig.Car.ProcessVectorVehicleParam(Vehicle.LINEAR_MOTOR_DIRECTION, new Vector3(8f, 0f, 0f));
            rig.Car.ProcessVectorVehicleParam(Vehicle.ANGULAR_MOTOR_DIRECTION, new Vector3(0f, 0f, 1f));
            rig.StepUpdate(VehicleStepOracle.Update, 2);
            for (int i = 0; i < 36; i++)
                rig.StepUpdate(VehicleStepOracle.Update, 1);
        }
        return rig;
    }

    readonly struct CarWords
    {
        internal readonly float LinearDecay;
        internal readonly float AngularDecay;
        internal readonly bool LinearSet;
        internal readonly bool AngularSet;
        internal readonly Vector3 LinearDirection;
        internal readonly Vector3 AngularDirection;
        internal readonly Vector3 LinearTarget;
        internal readonly Vector3 AngularTarget;
        internal readonly float BankingDirection;
        internal readonly float BankingTarget;
        internal readonly Vector3 LinearDelta;
        internal readonly Vector3 AngularDelta;
        internal readonly MotorRunningState? RunningLinear;
        internal readonly MotorRunningState? RunningAngular;

        internal CarWords(float linearDecay, float angularDecay, bool linearSet, bool angularSet,
            Vector3 linearDirection, Vector3 angularDirection, Vector3 linearTarget, Vector3 angularTarget,
            float bankingDirection, float bankingTarget, Vector3 linearDelta, Vector3 angularDelta,
            MotorRunningState? runningLinear, MotorRunningState? runningAngular)
        {
            LinearDecay = linearDecay;
            AngularDecay = angularDecay;
            LinearSet = linearSet;
            AngularSet = angularSet;
            LinearDirection = linearDirection;
            AngularDirection = angularDirection;
            LinearTarget = linearTarget;
            AngularTarget = angularTarget;
            BankingDirection = bankingDirection;
            BankingTarget = bankingTarget;
            LinearDelta = linearDelta;
            AngularDelta = angularDelta;
            RunningLinear = runningLinear;
            RunningAngular = runningAngular;
        }
    }

    static CarWords CarWordsOf(VehicleController car)
    {
        VehicleDynamicsState d = VehicleStepOracle.Dyn(car);
        car.GetRunningMotors(out MotorRunningState? runningLinear, out MotorRunningState? runningAngular);
        return new CarWords(
            d.LinearDecayIndex, d.AngularDecayIndex,
            car.LinearMotorSet, VehicleStepOracle.InternalBool(car, "AngularMotorSet"),
            d.LinearDirection, d.AngularDirection,
            d.LinearTargetVelocity, d.AngularTargetVelocity,
            d.BankingDirection, d.BankingTargetVelocity,
            d.TargetLinearDelta, d.TargetAngularDelta,
            runningLinear, runningAngular);
    }

    readonly struct VehicleFailure
    {
        internal readonly Pose Before;
        internal readonly Pose After;
        internal readonly CarWords BeforeCar;
        internal readonly CarWords CallCar;
        internal readonly CarWords UpdateCar;

        internal VehicleFailure(Pose before, Pose after, CarWords beforeCar, CarWords callCar, CarWords updateCar)
        {
            Before = before;
            After = after;
            BeforeCar = beforeCar;
            CallCar = callCar;
            UpdateCar = updateCar;
        }
    }

    static string Build()
    {
        Type primType = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltPrim")
            ?? throw new InvalidOperationException("JoltPrim was not in the Jolt assembly");
        float minSim = Constants.MinSimulationHeight;
        float maxSim = Constants.MaxSimulationHeight;
        float minBody = (float)Field(primType, "MinBodyZ").GetValue(null);
        float maxBody = (float)Field(primType, "MaxBodyZ").GetValue(null);
        var identity = new Quaternion(0f, 0f, 0f, 1f);
        var turned = new Quaternion(0.25f, -0.5f, 0.125f, 1f);
        var moving = new Vector3(1f, 2f, 3f);
        var spinning = new Vector3(4f, 5f, 6f);
        var boundsLinear = new Vector3(7f, 8f, 9f);
        var boundsAngular = new Vector3(10f, 11f, 12f);

        var cases = new StringBuilder();
        using var sha = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);

        void Keep(string name, string kind, int regionX, int regionY, Pose before, Pose after, bool hash)
        {
            cases.Append("case ").Append(name).Append('\n');
            cases.Append("kind ").Append(kind).Append('\n');
            cases.Append("region ").Append(regionX.ToString(CultureInfo.InvariantCulture)).Append(' ');
            cases.Append(regionY.ToString(CultureInfo.InvariantCulture)).Append('\n');
            cases.Append("threw ").Append(after.Threw).Append('\n');
            cases.Append(PoseText("before", before));
            cases.Append(PoseText("after", after));
            cases.Append("removed ").Append(after.Removed ? "true" : "false").Append('\n');
            cases.Append("rebuilds ").Append(after.Rebuilds.ToString(CultureInfo.InvariantCulture)).Append('\n');
            if (!hash)
                return;
            foreach (float word in after.Words())
                sha.AppendData(BitConverter.GetBytes(word));
        }

        var outside = Failure(primType, 256, 256, "Crossing", new Vector3(-4f, 300f, 10f), moving, spinning, identity, 0u, 1u);
        Expect("failure-outside", outside.after, "none", "None", 1u, 0u, false, 0);
        Keep("failure-outside", "failure", 256, 256, outside.before, outside.after, true);

        var low = Failure(primType, 256, 256, "Crossing", new Vector3(10f, 20f, -1000f), moving, spinning, identity, 0u, 1u);
        Expect("failure-z-low", low.after, "none", "None", 1u, 0u, false, 0);
        Keep("failure-z-low", "failure", 256, 256, low.before, low.after, true);

        var high = Failure(primType, 256, 256, "Crossing", new Vector3(10f, 20f, 100000f), moving, spinning, identity, 0u, 1u);
        Expect("failure-z-high", high.after, "none", "None", 1u, 0u, false, 0);
        Keep("failure-z-high", "failure", 256, 256, high.before, high.after, true);

        var ignored = Failure(primType, 256, 256, "None", new Vector3(-4f, 300f, 10f), moving, spinning, identity, 0u, 1u);
        Expect("failure-ignored", ignored.after, "none", "None", 0u, 1u, false, 0);
        Keep("failure-ignored", "failure", 256, 256, ignored.before, ignored.after, true);

        var edge = Failure(primType, 512, 512, "Crossing", new Vector3(-1f, 600f, 10f), moving, spinning, identity, 0u, 1u);
        Expect("failure-edge-512", edge.after, "none", "None", 1u, 0u, false, 0);
        Keep("failure-edge-512", "failure", 512, 512, edge.before, edge.after, true);

        var empty = Failure(primType, 0, 256, "Crossing", new Vector3(-4f, 10f, 10f), moving, spinning, identity, 0u, 1u);
        Expect("failure-empty-region", empty.after, "ArgumentException", "Crossing", 0u, 1u, false, 0);
        Keep("failure-empty-region", "failure-throw", 0, 256, empty.before, empty.after, false);

        var missing = Failure(primType, 256, 256, "Crossing", new Vector3(-4f, 300f, 10f), moving, spinning, identity, 0u, 0u);
        Expect("failure-no-parked", missing.after, "none", "None", 0u, 0u, false, 1);
        Keep("failure-no-parked", "failure", 256, 256, missing.before, missing.after, true);

        var boundsLow = Bounds(primType, new Vector3(-4f, 300f, -500f), turned, boundsLinear, boundsAngular, 0u);
        Expect("bounds-low-z", boundsLow.after, "none", "OutOfBounds", 0u, 0u, false, 0);
        Keep("bounds-low-z", "bounds", 256, 256, boundsLow.before, boundsLow.after, true);

        var boundsHigh = Bounds(primType, new Vector3(1f, 2f, 200000f), turned, boundsLinear, boundsAngular, 0u);
        Expect("bounds-high-z", boundsHigh.after, "none", "OutOfBounds", 0u, 0u, false, 0);
        Keep("bounds-high-z", "bounds", 256, 256, boundsHigh.before, boundsHigh.after, true);

        var boundsIn = Bounds(primType, new Vector3(1f, 2f, 30f), turned, boundsLinear, boundsAngular, 0u);
        Expect("bounds-inside-z", boundsIn.after, "none", "OutOfBounds", 0u, 0u, false, 0);
        Keep("bounds-inside-z", "bounds", 256, 256, boundsIn.before, boundsIn.after, true);

        var boundsBody = Bounds(primType, new Vector3(1f, 2f, 30f), turned, boundsLinear, boundsAngular, 1u);
        Expect("bounds-remove-body", boundsBody.after, "none", "OutOfBounds", 0u, 0u, true, 0);
        Keep("bounds-remove-body", "bounds", 256, 256, boundsBody.before, boundsBody.after, true);

        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("method CrossingFailure\n");
        text.Append("method LeaveOutOfBounds\n");
        text.Append("source JoltPrim.cs 902-908\n");
        text.Append("source JoltPrim.cs 944-955\n");
        text.Append("native not_called\n");
        text.Append("min_simulation_height ").Append(Bits(minSim)).Append('\n');
        text.Append("max_simulation_height ").Append(Bits(maxSim)).Append('\n');
        text.Append("min_body_z ").Append(Bits(minBody)).Append('\n');
        text.Append("max_body_z ").Append(Bits(maxBody)).Append('\n');
        text.Append("lift ").Append(Bits(0.2f)).Append('\n');
        text.Append("edge ").Append(Bits(0.5f)).Append('\n');
        text.Append("byte_order little-endian\n");
        text.Append("digest ").Append(Hex(sha.GetHashAndReset())).Append('\n');
        text.Append(cases);
        return text.ToString();
    }

    static (Pose before, Pose after) Failure(Type primType, int regionX, int regionY, string away, Vector3 position, Vector3 linear, Vector3 angular, Quaternion orientation, uint body, uint parked)
    {
        var scene = new JoltScene();
        var backend = new RecordingBackend { RecordCrossing = true };
        SetRegion(scene, regionX, regionY);
        object prim = Prim(primType, scene, backend, away, position, linear, angular, orientation, body, parked);
        Pose before = Read(prim, backend, "none");
        string threw = "none";
        try
        {
            Invoke(prim, "CrossingFailure", null);
        }
        catch (ArgumentException)
        {
            threw = "ArgumentException";
        }
        return (before, Read(prim, backend, threw));
    }

    static (Pose before, Pose after) Bounds(Type primType, Vector3 position, Quaternion orientation, Vector3 linear, Vector3 angular, uint body)
    {
        var scene = new JoltScene();
        var backend = new RecordingBackend { RecordCrossing = true };
        SetRegion(scene, 256, 256);
        object prim = Prim(primType, scene, backend, "None", position, linear, angular, new Quaternion(0f, 0f, 0f, 0f), body, 0u);
        Pose before = Read(prim, backend, "none");
        Invoke(prim, "LeaveOutOfBounds", new object[] { position, orientation });
        return (before, Read(prim, backend, "none"));
    }

    static void Expect(string name, Pose after, string threw, string away, uint body, uint parked, bool removed, int rebuilds)
    {
        if (after.Threw == threw && after.Away == away && after.Body == body && after.Parked == parked && after.Removed == removed && after.Rebuilds == rebuilds)
            return;
        throw new InvalidOperationException(
            name + " threw " + after.Threw + " away " + after.Away + " body " + after.Body.ToString(CultureInfo.InvariantCulture)
            + " parked " + after.Parked.ToString(CultureInfo.InvariantCulture) + " removed " + after.Removed.ToString()
            + " rebuilds " + after.Rebuilds.ToString(CultureInfo.InvariantCulture));
    }

    static object Prim(Type primType, JoltScene scene, RecordingBackend backend, string away, Vector3 position, Vector3 linear, Vector3 angular, Quaternion orientation, uint body, uint parked)
    {
        object prim = RuntimeHelpers.GetUninitializedObject(primType);
        SetField(prim, "_module", scene);
        SetField(prim, "_backend", backend);
        SetField(prim, "_awayLock", new object());
        SetField(prim, "_kinLock", new object());
        SetField(prim, "_body", new BodyId(body));
        SetField(prim, "_parkedBody", new BodyId(parked));
        SetField(prim, "_isPhysical", true);
        SetField(prim, "_position", position);
        SetField(prim, "_velocity", linear);
        SetField(prim, "_rotationalVelocity", angular);
        SetField(prim, "_orientation", orientation);
        FieldInfo awayField = Field(primType, "_away");
        awayField.SetValue(prim, Enum.Parse(awayField.FieldType, away));
        return prim;
    }

    static void SetRegion(JoltScene scene, int regionX, int regionY)
    {
        SetField(scene, "_regionSizeX", regionX);
        SetField(scene, "_regionSizeY", regionY);
        if ((int)Prop(scene, "RegionSizeX") != regionX || (int)Prop(scene, "RegionSizeY") != regionY)
            throw new InvalidOperationException("region size was not stored");
    }

    static Pose Read(object prim, RecordingBackend backend, string threw)
    {
        bool removed = backend.RemovedBodies.Count > 0;
        if (backend.RemovedBodies.Count > 1)
            throw new InvalidOperationException("crossing removed more than one body");
        return new Pose(
            VectorField(prim, "_position"),
            VectorField(prim, "_velocity"),
            VectorField(prim, "_rotationalVelocity"),
            QuatField(prim, "_orientation"),
            Field(prim.GetType(), "_away").GetValue(prim).ToString(),
            BodyValue(prim, "_body"),
            BodyValue(prim, "_parkedBody"),
            removed,
            threw,
            backend.RebuildRequests);
    }

    static string PoseText(string prefix, Pose pose)
    {
        var text = new StringBuilder();
        text.Append(prefix).Append("_position ").Append(Vec3(pose.Position)).Append('\n');
        text.Append(prefix).Append("_linear ").Append(Vec3(pose.Linear)).Append('\n');
        text.Append(prefix).Append("_angular ").Append(Vec3(pose.Angular)).Append('\n');
        text.Append(prefix).Append("_orientation ").Append(Quat(pose.Orientation)).Append('\n');
        text.Append(prefix).Append("_away ").Append(pose.Away).Append('\n');
        text.Append(prefix).Append("_body ").Append(pose.Body.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append(prefix).Append("_parked ").Append(pose.Parked.ToString(CultureInfo.InvariantCulture)).Append('\n');
        return text.ToString();
    }

    static string Vec3(Vector3 value) => Bits(value.X) + " " + Bits(value.Y) + " " + Bits(value.Z);

    static string Quat(Quaternion value) => Bits(value.X) + " " + Bits(value.Y) + " " + Bits(value.Z) + " " + Bits(value.W);

    static string Bits(float value) => BitConverter.SingleToInt32Bits(value).ToString("X8", CultureInfo.InvariantCulture);

    static string Hex(byte[] bytes)
    {
        var text = new StringBuilder(bytes.Length * 2);
        foreach (byte b in bytes)
            text.Append(b.ToString("X2", CultureInfo.InvariantCulture));
        return text.ToString();
    }

    static Vector3 VectorField(object target, string name) => (Vector3)Field(target.GetType(), name).GetValue(target);

    static Quaternion QuatField(object target, string name) => (Quaternion)Field(target.GetType(), name).GetValue(target);

    static uint BodyValue(object target, string name)
    {
        object value = Field(target.GetType(), name).GetValue(target);
        return (uint)value.GetType().GetField("Value").GetValue(value);
    }

    static void Invoke(object target, string name, object[] args)
    {
        MethodInfo method = target.GetType().GetMethod(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("missing method " + name);
        try
        {
            method.Invoke(target, args);
        }
        catch (TargetInvocationException exception)
        {
            throw exception.InnerException ?? exception;
        }
    }

    static void SetField(object target, string name, object value)
    {
        Field(target.GetType(), name).SetValue(target, value);
    }

    static object Prop(object target, string name)
    {
        PropertyInfo property = target.GetType().GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("missing property " + name);
        return property.GetValue(target);
    }

    static FieldInfo Field(Type type, string name)
    {
        return type.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static)
            ?? throw new InvalidOperationException("missing field " + name);
    }

    readonly struct Pose
    {
        internal readonly Vector3 Position;
        internal readonly Vector3 Linear;
        internal readonly Vector3 Angular;
        internal readonly Quaternion Orientation;
        internal readonly string Away;
        internal readonly uint Body;
        internal readonly uint Parked;
        internal readonly bool Removed;
        internal readonly string Threw;
        internal readonly int Rebuilds;

        internal Pose(Vector3 position, Vector3 linear, Vector3 angular, Quaternion orientation, string away, uint body, uint parked, bool removed, string threw, int rebuilds)
        {
            Position = position;
            Linear = linear;
            Angular = angular;
            Orientation = orientation;
            Away = away;
            Body = body;
            Parked = parked;
            Removed = removed;
            Threw = threw;
            Rebuilds = rebuilds;
        }

        internal float[] Words()
        {
            return new[]
            {
                Position.X, Position.Y, Position.Z,
                Linear.X, Linear.Y, Linear.Z,
                Angular.X, Angular.Y, Angular.Z,
                Orientation.X, Orientation.Y, Orientation.Z, Orientation.W,
            };
        }
    }
}
