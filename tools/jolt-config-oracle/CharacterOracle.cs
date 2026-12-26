// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Compiles JoltCharacter's capsule, mass, jump latch, movement intent and
// marker descriptor. The character is constructed against RecordingBackend, so
// CreateCharacter records the descriptor and the user data the query marker
// would copy. It does not build a native body. JoltScene is not initialised.
// A ray that would see the query marker, and the body-cap miss, need that
// native body; this fixture does not record them.

using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Backend;
// An alias, so the hover kind the PIDHoverType setter takes is named without a
// using that could put another SharedBase type in scope beside System.Numerics.
using HoverType = OpenSim.Region.PhysicsModules.SharedBase.PIDHoverType;

namespace Ferroan.JoltConfigOracle;

static class CharacterOracle
{
    const string FormatLine = "format 1";

    internal readonly record struct Texts(string Calls, string Result);

    internal static Texts Capture()
    {
        var run = new Run();
        run.StaticCapsules();
        run.CreateCharacter();
        run.Intent();
        run.LatchAndSupport();
        run.SizeAndBuoyancy();
        run.Subscription();
        run.RejectTarget();
        run.KeepCases();
        run.ForceCases();
        run.HoverCases();
        run.ForceCarryCases();
        run.HoverBoundsCases();
        return new Texts(run.Calls.ToString(), run.Result.ToString());
    }

    sealed class Run
    {
        internal readonly StringBuilder Calls = new();
        internal readonly StringBuilder Result = new();
        readonly Type _type;
        readonly JoltScene _scene;
        readonly RecordingBackend _backend = new();
        readonly MethodInfo _capsule;
        readonly MethodInfo _mass;
        readonly MethodInfo _stand;
        readonly MethodInfo _desired;
        readonly MethodInfo _apply;
        readonly MethodInfo _jump;
        readonly ConstructorInfo _ctor;
        object _character;
        object _defaultSize;

        internal Run()
        {
            Calls.Append(FormatLine).Append('\n');
            Result.Append(FormatLine).Append('\n');
            Result.Append("method JoltCharacter\n");
            Result.Append("source JoltCharacter.cs 115-145 183-211 221-234 236-265 364-407 499-518 522-581\n");
            Result.Append("access internal\n");
            Result.Append("native not_started\n");
            Result.Append("marker_query not_recorded\n");
            Result.Append("body_cap not_recorded\n");
            Result.Append("matched_native waits\n");

            _type = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltCharacter", true);
            _capsule = Require(_type, "CapsuleFromSize", BindingFlags.Static | BindingFlags.NonPublic);
            _mass = Require(_type, "MassFor", BindingFlags.Static | BindingFlags.NonPublic);
            _stand = Require(_type, "StandHalfFor", BindingFlags.Static | BindingFlags.NonPublic);
            _desired = Require(_type, "DesiredVelocity", BindingFlags.Instance | BindingFlags.NonPublic);
            _apply = Require(_type, "ApplyCharacterState", BindingFlags.Instance | BindingFlags.NonPublic);
            _jump = Require(_type, "AvatarJump", BindingFlags.Instance | BindingFlags.Public);
            _ctor = _type.GetConstructors(BindingFlags.Instance | BindingFlags.NonPublic)
                .Single(ctor => ctor.GetParameters().Length == 9);
            _scene = new JoltScene();
            SetRegion(256, 256);
            _defaultSize = Field(null, "DefaultAvatarSize");
            float mass = (float)_type.GetField("DefaultAvatarMass", BindingFlags.Static | BindingFlags.NonPublic)
                .GetRawConstantValue();
            float edge = (float)_type.GetField("EdgeMargin", BindingFlags.Static | BindingFlags.NonPublic)
                .GetRawConstantValue();
            Result.Append("region 256 256\n");
            Result.Append("edge ").Append(Hex(edge)).Append('\n');
            Result.Append("default_mass ").Append(Hex(mass)).Append('\n');
            Result.Append("default_size ").Append(Vec(Om(_defaultSize))).Append('\n');
            AppendFactors("factors");
        }

        internal void StaticCapsules()
        {
            Capsule(_defaultSize, true);
            Capsule(Om(0.1f, 0.1f, 2f), false);
            Capsule(Om(0.5f, 0.5f, 0.2f), false);
            Capsule(Om(1.2f, 0.4f, 1.6f), false);
            Capsule(Om(-1f, 0.8f, 1f), false);
            Capsule(Om(0f, 0f, 0f), false);
            Capsule(Om(0.45f, 0.45f, 3f), false);
            // Constructor path. The Size setter rejects these before CapsuleFromSize.
            Capsule(Om(float.NaN, 1f, 1f), false);
            Capsule(Om(1f, float.NaN, 1f), false);
            Capsule(Om(1f, 1f, float.NaN), false);
            Capsule(Om(float.PositiveInfinity, float.PositiveInfinity, 1f), false);
            // r + 0.1f rounds back to r, so the 0.05 m half-height floor is visible.
            Capsule(Om(5_000_000f, 5_000_000f, 1f), false);
        }

        internal void CreateCharacter()
        {
            object[] args = _ctor.GetParameters().Select(parameter => parameter.ParameterType).ToArray()
                .Select(_ => (object)null).ToArray();
            // module, backend, local id, name, position, size, feet, flying, allow outside
            args[0] = _scene;
            args[1] = _backend;
            args[2] = 1000u;
            args[3] = "Test User";
            args[4] = Om(128f, 128f, 25f);
            args[5] = _defaultSize;
            args[6] = 0f;
            args[7] = false;
            args[8] = false;
            _character = _ctor.Invoke(args);
            if (!_backend.CreatedOnce)
                throw new InvalidOperationException("CreateCharacter was not called");
            CharacterDesc desc = _backend.Created;
            int subscribed = (int)Field(_character, "_subscribedMs");
            Calls.Append("create ").Append(desc.UserData.ToString(CultureInfo.InvariantCulture)).Append(' ');
            Calls.Append(Vec(desc.Position)).Append(' ').Append(Vec(Om(Get("Size")))).Append(' ');
            Calls.Append(Hex(desc.Orientation.X)).Append(' ').Append(Hex(desc.Orientation.Y)).Append(' ');
            Calls.Append(Hex(desc.Orientation.Z)).Append(' ').Append(Hex(desc.Orientation.W)).Append(' ');
            Calls.Append(subscribed.ToString(CultureInfo.InvariantCulture)).Append('\n');
            Result.Append("desc");
            Result.Append(' ').Append(desc.UserData.ToString(CultureInfo.InvariantCulture));
            Result.Append(' ').Append(Vec(desc.Position));
            Result.Append(' ').Append(Hex(desc.Orientation.X)).Append(' ').Append(Hex(desc.Orientation.Y));
            Result.Append(' ').Append(Hex(desc.Orientation.Z)).Append(' ').Append(Hex(desc.Orientation.W));
            Result.Append(' ').Append(Hex(desc.CapsuleHalfHeight)).Append(' ').Append(Hex(desc.CapsuleRadius));
            Result.Append(' ').Append(Hex(desc.Mass)).Append(' ').Append(Hex(desc.JumpSpeed));
            Result.Append(' ').Append(desc.WantsContactEvents ? "1" : "0");
            Result.Append(' ').Append(Hex(desc.Friction)).Append(' ').Append(Hex(desc.MaxSlopeAngle));
            Result.Append(' ').Append(Hex(desc.StepHeight)).Append(' ').Append(Hex(desc.PushStrength));
            Result.Append(' ').Append(_backend.MarkerUserData.ToString(CultureInfo.InvariantCulture));
            Result.Append('\n');
            if (_backend.Moves.Count != 1)
                throw new InvalidOperationException("construction did not push one movement");
            AppendMove("move");
        }

        internal void Intent()
        {
            IntentCase(false, false, 4.096f, 0f, 0f);
            Set("SetAlwaysRun", true);
            IntentCase(false, true, 4.096f, 0f, 0f);
            Set("SetAlwaysRun", false);
            IntentCase(false, false, 1f, -2f, 3f);
            Set("Flying", true);
            IntentCase(true, false, 4.096f * 4f, 0f, 1f);
            IntentCase(true, false, 0f, 0f, 4f);
            IntentCase(true, false, 1f, 2f, -4f);
            IntentCase(true, false, 1f, 0f, 0f);
            // Flying ignores always-run. Both signs of Z are recorded with it on.
            Set("SetAlwaysRun", true);
            IntentCase(true, true, 4.096f * 4f, 0f, 1f);
            IntentCase(true, true, 1f, 2f, -4f);
            Set("SetAlwaysRun", false);
            Set("Flying", false);
            object config = Config();
            config.GetType().GetField("AvatarWalkSpeedFactor").SetValue(config, 2f);
            IntentCase(false, false, 4.096f, 0f, 1f);
        }

        internal void LatchAndSupport()
        {
            int moves = _backend.Moves.Count;
            Invoke(_jump, _character, new object[] { 10f });
            Result.Append("jump ").Append(Hex(10f)).Append(' ').Append(Bit(Latched())).Append(' ');
            Result.Append(Bit(_backend.Moves[^1].Jump)).Append('\n');
            if (_backend.Moves.Count != moves + 1)
                throw new InvalidOperationException("AvatarJump did not push movement");
            Set("TargetVelocity", Om(1f, 0f, 0f));
            Result.Append("hold ").Append(Bit(Latched())).Append(' ').Append(Bit(_backend.Moves[^1].Jump)).Append('\n');

            Drain(true, 0f, false, false, 128f, 128f, 25f);
            Drain(true, 0.5f, false, false, 128f, 128f, 25f);
            float above = BitConverter.Int32BitsToSingle(BitConverter.SingleToInt32Bits(0.5f) + 1);
            Drain(true, above, false, false, 128f, 128f, 25f);
            // The following drain's before bit is this latch. It is not a second jump line.
            Invoke(_jump, _character, new object[] { 10f });
            Drain(true, -1f, false, false, 128f, 128f, 25f);
            Drain(false, 0f, true, true, 128f, 128f, 25f);
            Drain(true, 0f, true, true, 128f, 128f, 25f);
            Drain(true, 0f, true, false, 128f, 128f, 25f);
            Drain(false, 0f, false, false, -1f, 300f, 10f);
        }

        internal void SizeAndBuoyancy()
        {
            Size(0.1f, 0.1f, 2f);
            Size(0.1f, 0.1f, 2f);
            Size(float.NaN, 1f, 1f);
            Size(0.4f, float.PositiveInfinity, 1f);
            Buoyancy(0f);
            Buoyancy(0.5f);
            Buoyancy(1f);
            Buoyancy(1.5f);
            Buoyancy(-0.25f);
            Buoyancy(float.NaN);
            Buoyancy(float.PositiveInfinity);
        }

        internal void Subscription()
        {
            Subscribe("SubscribeEvents", 100);
            Subscribe("SubscribeEvents", 0);
            int before = _backend.Contacts.Count;
            Invoke(_type.GetMethod("UnSubscribeEvents"), _character, null);
            Calls.Append("subscribe -1\n");
            if (_backend.Contacts.Count != before + 1)
                throw new InvalidOperationException("UnSubscribeEvents did not reach the backend");
            Result.Append("subscribe -1 ").Append(Bit(_backend.Contacts[^1])).Append('\n');
        }

        internal void RejectTarget()
        {
            Set("TargetVelocity", Om(1f, 2f, 3f));
            int before = _backend.Moves.Count;
            Set("TargetVelocity", Om(float.NaN, 2f, 3f));
            object kept = Get("TargetVelocity");
            Result.Append("reject_target ").Append(Vec(Om(kept)));
            Result.Append(' ').Append(before.ToString(CultureInfo.InvariantCulture));
            Result.Append(' ').Append(_backend.Moves.Count.ToString(CultureInfo.InvariantCulture));
            Result.Append('\n');
        }

        internal void KeepCases()
        {
            MethodInfo keep = Require(_type, "KeepInRegion", BindingFlags.Instance | BindingFlags.NonPublic);
            // A 256 by 128 region. Swapping the axes clamps a different coordinate.
            Keep(keep, false, true, 256, 128, 200f, 10f, 25f);
            Keep(keep, false, true, 256, 128, 10f, 200f, 25f);
            Keep(keep, false, true, 256, 128, 300f, -1f, 25f);
            // AllowOutsideRegion returns before the clamp and writes no transform.
            Keep(keep, true, true, 256, 256, -1f, 300f, 10f);
            // An invalid character still clamps, and writes no transform.
            Keep(keep, false, false, 256, 256, -1f, 300f, 10f);
            SetCharacter(true);
            SetRegion(256, 256);
            Set("AllowOutsideRegion", false);
        }

        void Keep(MethodInfo keep, bool allow, bool valid, int regionX, int regionY, float x, float y, float z)
        {
            SetRegion(regionX, regionY);
            Set("AllowOutsideRegion", allow);
            SetCharacter(valid);
            SetPosition(x, y, z);
            int transforms = _backend.Transforms.Count;
            Invoke(keep, _character, null);
            object position = Field(_character, "_position");
            Calls.Append("keep ").Append(Bit(allow)).Append(' ').Append(Bit(valid)).Append(' ');
            Calls.Append(regionX.ToString(CultureInfo.InvariantCulture)).Append(' ');
            Calls.Append(regionY.ToString(CultureInfo.InvariantCulture)).Append(' ');
            Calls.Append(Vec(new Vector3(x, y, z))).Append('\n');
            Result.Append("keep ").Append(Bit(allow)).Append(' ').Append(Bit(valid)).Append(' ');
            Result.Append(regionX.ToString(CultureInfo.InvariantCulture)).Append(' ');
            Result.Append(regionY.ToString(CultureInfo.InvariantCulture)).Append(' ');
            Result.Append(Vec(new Vector3(x, y, z))).Append(' ');
            Result.Append(Vec(Om(position))).Append(' ');
            Result.Append((_backend.Transforms.Count - transforms).ToString(CultureInfo.InvariantCulture));
            Result.Append('\n');
        }

        void SetCharacter(bool valid)
        {
            var id = new CharacterId(valid ? 1u : 0u);
            _type.GetField("_character", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(_character, id);
        }

        void SetPosition(float x, float y, float z)
        {
            _type.GetField("_position", BindingFlags.Instance | BindingFlags.NonPublic)
                .SetValue(_character, Om(x, y, z));
        }

        void Capsule(object size, bool isDefault)
        {
            object[] args = new object[] { size, 0f, 0f };
            Invoke(_capsule, null, args);
            float half = (float)args[1];
            float radius = (float)args[2];
            float mass = (float)Invoke(_mass, null, new object[] { size });
            float stand = (float)Invoke(_stand, null, new object[] { size });
            Calls.Append("capsule ").Append(Vec(Om(size))).Append('\n');
            Result.Append("capsule ").Append(isDefault ? "1" : "0").Append(' ').Append(Vec(Om(size)));
            Result.Append(' ').Append(Hex(radius)).Append(' ').Append(Hex(half));
            Result.Append(' ').Append(Hex(stand)).Append(' ').Append(Hex(mass)).Append('\n');
        }

        void IntentCase(bool flying, bool run, float x, float y, float z)
        {
            Set("TargetVelocity", Om(x, y, z));
            object velocity = Invoke(_desired, _character, null);
            RecordingBackend.Movement move = _backend.Moves[^1];
            Calls.Append("intent ").Append(Bit(flying)).Append(' ').Append(Bit(run)).Append(' ');
            Calls.Append(Vec(new Vector3(x, y, z))).Append('\n');
            Result.Append("intent ").Append(Bit(flying)).Append(' ').Append(Bit(run)).Append(' ');
            Result.Append(Vec(new Vector3(x, y, z))).Append(' ');
            Result.Append(Hex(Factor("AvatarWalkSpeedFactor"))).Append(' ');
            Result.Append(Hex(Factor("AvatarRunSpeedFactor"))).Append(' ');
            Result.Append(Hex(Factor("AvatarFlySpeedFactor"))).Append(' ');
            Result.Append(Hex(Factor("AvatarFlyDownSpeedFactor"))).Append(' ');
            Result.Append(Vec(move.Velocity)).Append(' ').Append(Vec(Om(velocity)));
            Result.Append(' ').Append(Bit(move.Jump)).Append(' ').Append(Bit(move.Flying)).Append('\n');
        }

        void Drain(bool supported, float vz, bool ground, bool terrain, float x, float y, float z)
        {
            int transforms = _backend.Transforms.Count;
            bool before = Latched();
            var state = new CharacterState
            {
                Position = new Vector3(x, y, z),
                LinearVelocity = new Vector3(0f, 0f, vz),
                IsSupported = supported,
                GroundIsTerrain = terrain,
                GroundBody = ground ? new BodyId(7) : BodyId.Invalid,
            };
            Invoke(_apply, _character, new object[] { state });
            object position = Field(_character, "_position");
            Calls.Append("drain ").Append(Bit(before)).Append(' ').Append(Hex(vz)).Append(' ');
            Calls.Append(Bit(supported)).Append(' ').Append(Bit(ground)).Append(' ').Append(Bit(terrain)).Append(' ');
            Calls.Append(Vec(new Vector3(x, y, z))).Append('\n');
            Result.Append("drain ").Append(Bit(before)).Append(' ').Append(Hex(vz)).Append(' ');
            Result.Append(Bit(supported)).Append(' ').Append(Bit(ground)).Append(' ').Append(Bit(terrain)).Append(' ');
            Result.Append(Vec(new Vector3(x, y, z))).Append(' ');
            Result.Append(Bit(Latched())).Append(' ');
            Result.Append(Bit((bool)Get("IsColliding"))).Append(' ');
            Result.Append(Bit((bool)Get("CollidingGround"))).Append(' ');
            Result.Append(Bit((bool)Get("CollidingObj"))).Append(' ');
            Result.Append(Vec(Om(position))).Append(' ');
            Result.Append((_backend.Transforms.Count - transforms).ToString(CultureInfo.InvariantCulture));
            Result.Append('\n');
        }

        void Size(float x, float y, float z)
        {
            int shapes = _backend.Shapes.Count;
            int masses = _backend.Masses.Count;
            Set("Size", Om(x, y, z));
            bool called = _backend.Shapes.Count == shapes + 1 && _backend.Masses.Count == masses + 1;
            if (_backend.Shapes.Count - shapes != _backend.Masses.Count - masses)
                throw new InvalidOperationException("size updated mass and shape unevenly");
            object kept = Get("Size");
            float half = (float)Field(_character, "_capsuleHalfHeight");
            float radius = (float)Field(_character, "_capsuleRadius");
            float mass = (float)Field(_character, "_mass");
            Calls.Append("size ").Append(Vec(new Vector3(x, y, z))).Append('\n');
            Result.Append("size ").Append(Vec(new Vector3(x, y, z))).Append(' ');
            Result.Append(called ? "1" : "0").Append(' ');
            Result.Append(Hex(mass)).Append(' ').Append(Hex(half)).Append(' ').Append(Hex(radius)).Append(' ');
            Result.Append(Vec(Om(kept))).Append('\n');
            if (called)
            {
                RecordingBackend.ShapeCall check = _backend.Shapes[^1];
                if (check.HalfHeight != half || check.Radius != radius || _backend.Masses[^1] != mass)
                    throw new InvalidOperationException("size backend call does not match the stored capsule");
            }
        }

        void Buoyancy(float value)
        {
            int before = _backend.Buoyancies.Count;
            Set("Buoyancy", value);
            bool forwarded = _backend.Buoyancies.Count == before + 1;
            float stored = (float)Field(_character, "_buoyancy");
            Calls.Append("buoyancy ").Append(Hex(value)).Append('\n');
            Result.Append("buoyancy ").Append(Hex(value)).Append(' ').Append(forwarded ? "1" : "0");
            Result.Append(' ').Append(Hex(stored)).Append('\n');
            if (forwarded && _backend.Buoyancies[^1] != stored)
                throw new InvalidOperationException("buoyancy backend call does not match the stored value");
        }

        // Q174: the wearer's attachment force at the command seam. Each case calls
        // the actor's own method and records the exact acceleration the backend
        // received, so the port's ConstantForce::set, add_force and
        // rotate_by_quaternion are compared to the pin bit for bit. The golden
        // answer is the pin's own PushConstantForce output, not a second
        // transcription of it. The orientation is arranged through the private
        // field PushConstantForce reads (JoltCharacter.cs 495), so a force call is
        // the only backend call a case makes; the public Orientation setter's
        // re-push of a stored local force (335-336) is a separate behaviour this
        // fixture does not claim. The mass is recorded per line because the size
        // cases above leave the avatar at its last finite size, not the default.
        internal void ForceCases()
        {
            MethodInfo setForce = Require(_type, "SetConstantForce", BindingFlags.Instance | BindingFlags.Public);
            MethodInfo addForce = Require(_type, "AddForce", BindingFlags.Instance | BindingFlags.Public);
            MethodInfo addAngular = Require(_type, "AddAngularForce", BindingFlags.Instance | BindingFlags.Public);

            // A world-axis force: not turned, then over the mass (Vector3 / float,
            // which OpenMetaverse does as a reciprocal multiply).
            ForceCase(setForce, 2f, 0f, 0f, false);
            // The same force in the avatar's own axes at the identity orientation,
            // turned by the identity, so the same acceleration reaches the backend.
            ForceCase(setForce, 2f, 0f, 0f, true);
            // A quarter turn about Z, then a local force: PushConstantForce turns it
            // by the new orientation, so the X push becomes a Y push.
            TurnTo(0f, 0f, 0.70710678118654752f, 0.70710678118654752f);
            ForceCase(setForce, 2f, 0f, 0f, true);
            // The same force in world axes over that same turned orientation. Only a
            // local force is turned (495), so this one stays the identity world case's
            // X push and not the turned local case's above: a port that turned every
            // force would answer its Y lane where this row's X lane is.
            ForceCase(setForce, 2f, 0f, 0f, false);
            // A cancelled force: zero ends it, but PushConstantForce still calls the
            // backend, with a zero acceleration (JoltCharacter.cs 491-497).
            ForceCase(setForce, 0f, 0f, 0f, false);
            // A non-finite force is refused where it enters: the guard returns
            // before anything is stored or forwarded (485), so the backend is not
            // called and the stored force is the cancelled zero left above.
            ForceCase(setForce, float.NaN, 0f, 0f, false);
            // An angular impulse on an avatar is a no-op: AddAngularForce is inert
            // (472) and reaches no backend method, so nothing is forwarded.
            AngularCase(addAngular, 1f, 2f, 3f);
            // A linear push does reach the backend, as an impulse over the mass
            // (466-471), which is what makes the angular no-op a decision about the
            // angular path alone.
            PushCase(addForce, 2f, 0f, 0f);
        }

        void ForceCase(MethodInfo setForce, float x, float y, float z, bool local)
        {
            int before = _backend.ConstantForces.Count;
            Invoke(setForce, _character, new object[] { Om(x, y, z), local });
            bool forwarded = _backend.ConstantForces.Count == before + 1;
            Vector3 acceleration = forwarded ? _backend.ConstantForces[^1] : Vector3.Zero;
            Vector3 stored = Om(Field(_character, "_constantForce"));
            bool storedLocal = (bool)Field(_character, "_constantForceLocal");
            float mass = (float)Field(_character, "_mass");
            object orientation = Field(_character, "_orientation");
            Calls.Append("force ").Append(Hex(x)).Append(' ').Append(Hex(y)).Append(' ').Append(Hex(z));
            Calls.Append(' ').Append(Bit(local)).Append('\n');
            Result.Append("force ").Append(Hex(x)).Append(' ').Append(Hex(y)).Append(' ').Append(Hex(z));
            Result.Append(' ').Append(Bit(local));
            Result.Append(' ').Append(Hex(QuatComponent(orientation, "X")));
            Result.Append(' ').Append(Hex(QuatComponent(orientation, "Y")));
            Result.Append(' ').Append(Hex(QuatComponent(orientation, "Z")));
            Result.Append(' ').Append(Hex(QuatComponent(orientation, "W")));
            Result.Append(' ').Append(Hex(mass));
            Result.Append(' ').Append(Bit(forwarded));
            Result.Append(' ').Append(Hex(acceleration.X)).Append(' ').Append(Hex(acceleration.Y)).Append(' ').Append(Hex(acceleration.Z));
            Result.Append(' ').Append(Hex(stored.X)).Append(' ').Append(Hex(stored.Y)).Append(' ').Append(Hex(stored.Z));
            Result.Append(' ').Append(Bit(storedLocal)).Append('\n');
        }

        void AngularCase(MethodInfo addAngular, float x, float y, float z)
        {
            int before = _backend.Impulses.Count + _backend.ConstantForces.Count;
            Invoke(addAngular, _character, new object[] { Om(x, y, z), false });
            bool forwarded = _backend.Impulses.Count + _backend.ConstantForces.Count != before;
            Calls.Append("angular ").Append(Hex(x)).Append(' ').Append(Hex(y)).Append(' ').Append(Hex(z)).Append('\n');
            Result.Append("angular ").Append(Hex(x)).Append(' ').Append(Hex(y)).Append(' ').Append(Hex(z));
            Result.Append(' ').Append(Bit(forwarded)).Append('\n');
            if (forwarded)
                throw new InvalidOperationException("AddAngularForce is inert and must reach no backend method");
        }

        void PushCase(MethodInfo addForce, float x, float y, float z)
        {
            int before = _backend.Impulses.Count;
            Invoke(addForce, _character, new object[] { Om(x, y, z), false });
            bool forwarded = _backend.Impulses.Count == before + 1;
            Vector3 impulse = forwarded ? _backend.Impulses[^1] : Vector3.Zero;
            float mass = (float)Field(_character, "_mass");
            Calls.Append("push ").Append(Hex(x)).Append(' ').Append(Hex(y)).Append(' ').Append(Hex(z)).Append('\n');
            Result.Append("push ").Append(Hex(x)).Append(' ').Append(Hex(y)).Append(' ').Append(Hex(z));
            Result.Append(' ').Append(Hex(mass));
            Result.Append(' ').Append(Bit(forwarded));
            Result.Append(' ').Append(Hex(impulse.X)).Append(' ').Append(Hex(impulse.Y)).Append(' ').Append(Hex(impulse.Z)).Append('\n');
        }

        void TurnTo(float x, float y, float z, float w)
        {
            FieldInfo orientation = _type.GetField("_orientation", BindingFlags.Instance | BindingFlags.NonPublic);
            orientation.SetValue(_character, Activator.CreateInstance(orientation.FieldType, x, y, z, w));
        }

        static float QuatComponent(object value, string name)
        {
            Type type = value.GetType();
            FieldInfo field = type.GetField(name);
            if (field != null)
                return (float)field.GetValue(value);
            return (float)type.GetProperty(name).GetValue(value);
        }

        // Q174: the wearer's attachment hover at the command seam. Each case drives the
        // actor's own PIDHover* setters and then invokes the delegate PushHover forwarded
        // to the backend, so the port's clamp_hover_height and hover_height_at are
        // compared to the pin bit for bit. The golden answer is the pin's own delegate
        // output, not a transcription of it.
        //
        // The scene is uninitialised, so it has no cooked terrain field and TerrainHeightAt
        // answers 0 at every point, which would leave all four kinds reading the same base.
        // A uniform field and its row width are set so the delegate reads a known ground,
        // and the water level is set through the scene's own SetWaterLevel, whose backend is
        // null and so reaches nothing (JoltScene.cs 3691-3694). Two water levels bracket that
        // ground, so GroundAndWater's max is told apart from answering Ground or Water alike,
        // and a height below the ground tells the stand-half floor apart from dropping it.
        // PushHover's on-condition and the actor's non-finite refusals (JoltCharacter.cs
        // 526, 556-562) belong to the layer Ferroan has not ported; the cases here hold the
        // condition on so a delegate is forwarded, and drive no refusal.
        internal void HoverCases()
        {
            SetHoverGround();
            Result.Append("max_hover ").Append(Hex(MaxHoverHeight())).Append('\n');

            // The clamp's cut (JoltCharacter.cs 527): each finite height is stored clamped
            // to +/- MaxHoverHeight, a value inside it unchanged. Driven before the kinds,
            // while hover is still off, so no delegate is built for them.
            HoverClamp(3f);
            HoverClamp(0f);
            HoverClamp(MaxHoverHeight());
            HoverClamp(-MaxHoverHeight());
            HoverClamp(4096.5f);
            HoverClamp(5000f);
            HoverClamp(-5000f);

            // The four kinds at a height well above the ground plus the stand half, under a
            // water level below the ground and one above it.
            foreach (float water in new[] { HoverWaterLow, HoverWaterHigh })
            {
                HoverKind(HoverType.Ground, HoverAbove, water);
                HoverKind(HoverType.GroundAndWater, HoverAbove, water);
                HoverKind(HoverType.Water, HoverAbove, water);
                HoverKind(HoverType.Absolute, HoverAbove, water);
            }
            // One height below the ground, which the floor (ground + stand half) lifts back
            // whichever kind reads.
            HoverKind(HoverType.Ground, HoverBelow, HoverWaterLow);
        }

        // The uniform terrain field's height, its row width and the delegate's sample point.
        // TerrainHeightAt clamps x and y to [0, m - 1.001] and reads a (m)x(m) neighbourhood,
        // so a row width of 4 needs 16 cells and any sample point inside the clamp answers
        // the uniform value.
        const float HoverGround = 7f;
        const int HoverRow = 4;
        const float HoverWaterLow = 2f;
        const float HoverWaterHigh = 12f;
        const float HoverAbove = 100f;
        const float HoverBelow = -1f;
        const float HoverTau = 0.5f;
        const float HoverSampleX = 2f;
        const float HoverSampleY = 2f;

        void SetHoverGround()
        {
            typeof(JoltScene).GetField("_terrainField", BindingFlags.Instance | BindingFlags.NonPublic)
                .SetValue(_scene, Enumerable.Repeat(HoverGround, HoverRow * HoverRow).ToArray());
            typeof(JoltScene).GetField("_terrainFieldM", BindingFlags.Instance | BindingFlags.NonPublic)
                .SetValue(_scene, HoverRow);
        }

        void HoverClamp(float height)
        {
            Set("PIDHoverHeight", height);
            float stored = (float)Field(_character, "_hoverHeight");
            Calls.Append("hover_set ").Append(Hex(height)).Append('\n');
            Result.Append("hover_set ").Append(Hex(height)).Append(' ').Append(Hex(stored)).Append('\n');
        }

        void HoverKind(HoverType kind, float height, float water)
        {
            _scene.SetWaterLevel(water);
            // Height, type, tau, then active, as the pin's own hover scenario sets them
            // (AvatarForceScenarios.cs 88-91), so the last setter's PushHover forwards the
            // delegate built from all four.
            Set("PIDHoverHeight", height);
            Set("PIDHoverType", kind);
            Set("PIDHoverTau", HoverTau);
            Set("PIDHoverActive", true);
            if (_backend.Hovers.Count == 0 || _backend.Hovers[^1].HeightAt == null)
                throw new InvalidOperationException("an active hover with a height and a tau forwards no delegate");
            Func<float, float, float> heightAt = _backend.Hovers[^1].HeightAt!;
            float ground = TerrainAt(HoverSampleX, HoverSampleY);
            float level = (float)typeof(JoltScene)
                .GetProperty("WaterLevel", BindingFlags.Instance | BindingFlags.NonPublic)!
                .GetValue(_scene);
            float stand = (float)_type.GetProperty("StandHalf", BindingFlags.Instance | BindingFlags.NonPublic)!
                .GetValue(_character);
            float storedHeight = (float)Field(_character, "_hoverHeight");
            float held = heightAt(HoverSampleX, HoverSampleY);
            string name = kind.ToString();
            Calls.Append("hover_at ").Append(name).Append(' ').Append(Hex(height)).Append('\n');
            Result.Append("hover_at ").Append(name).Append(' ').Append(Hex(height));
            Result.Append(' ').Append(Hex(ground)).Append(' ').Append(Hex(level)).Append(' ').Append(Hex(stand));
            Result.Append(' ').Append(Hex(storedHeight)).Append(' ').Append(Hex(held)).Append('\n');
        }

        float TerrainAt(float x, float y)
        {
            MethodInfo method = Require(typeof(JoltScene), "TerrainHeightAt", BindingFlags.Instance | BindingFlags.NonPublic);
            return (float)Invoke(method, _scene, new object[] { x, y });
        }

        float MaxHoverHeight()
        {
            // JoltPrim is not named elsewhere in this oracle, so it is resolved the
            // way the character type is, by assembly-qualified name (JoltPrim.Targets.cs
            // 50, 62: an internal partial class with an internal const MaxHoverHeight).
            Type prim = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltPrim", true);
            FieldInfo field = prim.GetField("MaxHoverHeight", BindingFlags.Static | BindingFlags.NonPublic)
                ?? throw new InvalidOperationException("MaxHoverHeight was not found");
            return (float)field.GetRawConstantValue();
        }

        // Q174 (P3.26): the constant-force carry laws the record channels never
        // reach with a fade. avatar-force-across falls and avatar-force-weight
        // hangs, so on_walkable and on_ground are false on every recorded step and
        // force_tau stays 0; no channel flies or stands under a force, and none asks
        // a force near the speed cap. AdvanceForceCarry (4463-4469) and CapLength
        // (4474-4478) are pinned here against the pin's own methods, and ForceSpeedCap's
        // (4472) fallback against the const it falls back to, JoltMaxLinearSpeed
        // (IPhysicsBackend.cs 1113). Both methods are private static and pure -
        // System.Numerics arithmetic and the float MathF.Exp - and the third is a
        // literal, so reflecting them initialises no native engine: the backend
        // assembly is already loaded for this oracle (RecordingBackend implements its
        // IPhysicsBackend) and none of the three touches Jolt. ForceSpeedCap itself is
        // a private instance property over the backend's settings and FinishForceCarry
        // (4482-4504) takes the record, so neither can be reflected without a native
        // backend: the configured cap's branch and the settled-zero cut stay
        // unwitnessed here. These are recorded as result-only lines, which the
        // actor-seam replay ignores and native/avatar.rs's own test reads.
        internal void ForceCarryCases()
        {
            // These two `source` lines go here, beside the rows they name, rather
            // than in the header block in the constructor: the header's rows are
            // cited by number from the tool README and from the task row, and an
            // insertion there would move every one of them.
            Result.Append("source JoltPhysicsBackend.cs 4463-4469 4474-4478\n");
            Result.Append("source IPhysicsBackend.cs 1113\n");

            MethodInfo advance = Require(
                typeof(JoltPhysicsBackend), "AdvanceForceCarry",
                BindingFlags.Static | BindingFlags.NonPublic);
            MethodInfo cap = Require(
                typeof(JoltPhysicsBackend), "CapLength",
                BindingFlags.Static | BindingFlags.NonPublic);
            float maxLinear = (float)typeof(PhysicsBackendSettings)
                .GetField("JoltMaxLinearSpeed", BindingFlags.Static | BindingFlags.Public)!
                .GetRawConstantValue();

            Result.Append("max_linear ").Append(Hex(maxLinear)).Append('\n');

            // v is the carry so far, a the acceleration, tau the fade and h the step.
            // A non-zero tau is the fading arm: the carry settles toward a * tau by
            // MathF.Exp(-h / tau). The 1 s and 0.25 s cases are the two fades the port
            // carries, flying and on walkable ground, so a port with either constant
            // wrong is told apart from one that fades at all; the last case, tau 0, is
            // the no-fade branch (v + a h) for contrast, and a port without that
            // branch answers no carry at all, `-h / 0` being infinite and its
            // exponential zero.
            ForceCarry(advance, new Vector3(0f, 0f, 0f), new Vector3(2f, -3.5f, 0.25f), 0.5f, 0.5f);
            ForceCarry(advance, new Vector3(1.5f, -2f, 0.5f), new Vector3(0.25f, 0.25f, 9.80665f), 1f, 0.25f);
            ForceCarry(advance, new Vector3(-4f, 4f, 0f), new Vector3(1f, 0f, 0f), 0.25f, 0.125f);
            ForceCarry(advance, new Vector3(2f, 2f, 2f), new Vector3(1f, 1f, 1f), 0f, 0.25f);

            // CapLength's cut: one vector over the cap and scaled to it, one under
            // and left alone, and one at the cap. The last witnesses that a vector
            // at the cap comes back alone rather than cut; it cannot witness the
            // comparison being `>` and not `>=`, since at the cap the share is
            // exactly 1 and multiplying by 1 leaves every bit alone.
            CapLen(cap, new Vector3(3f, 4f, 0f), 1f);
            CapLen(cap, new Vector3(1f, 1f, 0f), 10f);
            CapLen(cap, new Vector3(0f, 0f, 500f), maxLinear);
        }

        // Q174's third gap, which this round's own review found: the hover spring's
        // two bounds are constants and no recording reaches either. MinHoverTau
        // (4383) is the floor HoverVelocity's spring acts the stored tau against,
        // through MathF.Max (4407), and MaxHoverSpeed (4386) is the vertical speed
        // it caps at, dropping the spring's carry when it does (4420-4424). Both
        // are `internal const`, so reflection reads them with no native engine, as
        // it reads JoltMaxLinearSpeed above. The recorded hover steps never fire
        // either arm - they act on tau 0.5, more than eleven times a floor of two
        // physics frames, and their 418 state rows peak at 5.54 m/s against a cap
        // of 50 - and the spring itself is an instance method over the record and
        // the controller, so no reflection invokes it the way AdvanceForceCarry
        // and CapLength are invoked above.
        // What these two rows witness is therefore the constants and not the arms:
        // a port with either value wrong is told apart, and a port that dropped the
        // floor or the cap altogether is not. Result-only lines, like the carry's.
        internal void HoverBoundsCases()
        {
            // Both are internal rather than public, so NonPublic is what finds them.
            const BindingFlags flags = BindingFlags.Static | BindingFlags.NonPublic;
            Result.Append("source JoltPhysicsBackend.cs 4383 4386\n");
            Result.Append("hover_tau_floor ")
                .Append(Hex(FloatConst(typeof(JoltPhysicsBackend), "MinHoverTau", flags)))
                .Append('\n');
            Result.Append("hover_speed_cap ")
                .Append(Hex(FloatConst(typeof(JoltPhysicsBackend), "MaxHoverSpeed", flags)))
                .Append('\n');
        }

        void ForceCarry(MethodInfo advance, Vector3 v, Vector3 a, float tau, float h)
        {
            Vector3 outv = (Vector3)Invoke(advance, null, new object[] { v, a, tau, h });
            Result.Append("force_carry ").Append(Vec(v)).Append(' ')
                .Append(Vec(a)).Append(' ').Append(Hex(tau)).Append(' ')
                .Append(Hex(h)).Append(' ').Append(Vec(outv)).Append('\n');
        }

        void CapLen(MethodInfo cap, Vector3 v, float capValue)
        {
            Vector3 outv = (Vector3)Invoke(cap, null, new object[] { v, capValue });
            Result.Append("cap_len ").Append(Vec(v)).Append(' ')
                .Append(Hex(capValue)).Append(' ').Append(Vec(outv)).Append('\n');
        }

        void Subscribe(string method, int ms)
        {
            int before = _backend.Contacts.Count;
            Invoke(_type.GetMethod(method), _character, new object[] { ms });
            if (_backend.Contacts.Count != before + 1)
                throw new InvalidOperationException(method + " did not reach the backend");
            Calls.Append("subscribe ").Append(ms.ToString(CultureInfo.InvariantCulture)).Append('\n');
            Result.Append("subscribe ").Append(ms.ToString(CultureInfo.InvariantCulture)).Append(' ');
            Result.Append(Bit(_backend.Contacts[^1])).Append('\n');
        }

        void AppendMove(string label)
        {
            RecordingBackend.Movement move = _backend.Moves[^1];
            Result.Append(label).Append(' ').Append(Vec(move.Velocity)).Append(' ');
            Result.Append(Bit(move.Jump)).Append(' ').Append(Bit(move.Flying)).Append('\n');
        }

        void AppendFactors(string label)
        {
            Result.Append(label);
            Result.Append(' ').Append(Hex(Factor("AvatarWalkSpeedFactor")));
            Result.Append(' ').Append(Hex(Factor("AvatarRunSpeedFactor")));
            Result.Append(' ').Append(Hex(Factor("AvatarFlySpeedFactor")));
            Result.Append(' ').Append(Hex(Factor("AvatarFlyDownSpeedFactor")));
            Result.Append(' ').Append(Hex(Factor("AvatarJumpSpeed")));
            Result.Append('\n');
        }

        float Factor(string name)
        {
            PropertyInfo property = typeof(JoltScene).GetProperty(name, BindingFlags.Instance | BindingFlags.NonPublic);
            return (float)property.GetValue(_scene);
        }

        object Config()
        {
            return typeof(JoltScene).GetField("_joltConfig", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(_scene);
        }

        void SetRegion(int x, int y)
        {
            typeof(JoltScene).GetField("_regionSizeX", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(_scene, x);
            typeof(JoltScene).GetField("_regionSizeY", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(_scene, y);
        }

        bool Latched() => (bool)Field(_character, "_jumpLatched");

        object Field(object host, string name)
        {
            return _type.GetField(name, BindingFlags.Static | BindingFlags.Instance | BindingFlags.NonPublic).GetValue(host);
        }

        void Set(string property, object value)
        {
            PropertyInfo info = _type.GetProperty(property, BindingFlags.Instance | BindingFlags.Public);
            info.SetValue(_character, value);
        }

        object Get(string property)
        {
            return _type.GetProperty(property, BindingFlags.Instance | BindingFlags.Public).GetValue(_character);
        }

        static MethodInfo Require(Type type, string name, BindingFlags flags)
        {
            return type.GetMethod(name, flags) ?? throw new InvalidOperationException(name + " was not found");
        }

        // A float constant, read off its field rather than compiled into the oracle,
        // so the row below records the pin's value and not a copy of it. A field
        // that is missing, not a literal, or not a float is an error rather than a
        // row that records nothing.
        static float FloatConst(Type type, string name, BindingFlags flags)
        {
            FieldInfo field = type.GetField(name, flags)
                ?? throw new InvalidOperationException(name + " was not found");
            if (!field.IsLiteral || field.FieldType != typeof(float))
                throw new InvalidOperationException(name + " is not a float constant");
            return (float)field.GetRawConstantValue();
        }

        static object Invoke(MethodInfo method, object host, object[] args)
        {
            try
            {
                return method.Invoke(host, args);
            }
            catch (TargetInvocationException exception)
            {
                throw exception.InnerException ?? exception;
            }
        }

        object Om(float x, float y, float z)
        {
            return Activator.CreateInstance(_capsule.GetParameters()[0].ParameterType, x, y, z);
        }

        static string Hex(float value)
            => BitConverter.SingleToInt32Bits(value).ToString("X8", CultureInfo.InvariantCulture);

        static string Bit(bool value) => value ? "1" : "0";

        static string Vec(Vector3 value) => Hex(value.X) + " " + Hex(value.Y) + " " + Hex(value.Z);

        Vector3 Om(object value)
        {
            Type type = value.GetType();
            return new Vector3(
                (float)type.GetField("X").GetValue(value),
                (float)type.GetField("Y").GetValue(value),
                (float)type.GetField("Z").GetValue(value));
        }
    }
}
