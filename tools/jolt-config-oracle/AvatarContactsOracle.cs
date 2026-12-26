// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q814 (P3.14c2): the native backend's CONTACT REPORTS FOR A CHARACTER.
// ContactsOracle.cs (Q392, P3.3f) drains the same ring for body-vs-body pairs
// and records only Begin and Persist, its header saying "The End phase is not
// this row: the ring holds it, and this recording counts only the Begin and
// Persist reports, as the Rust scene collects only those." Both halves of that
// are false of Q814's Rust side now: `SceneContactPhase::End` exists and
// `drain_contacts` maps it, and the ring carries the avatar's own reports.
//
// This file is the evidence for that. Each case drives one JoltPhysicsBackend
// directly - Initialize, the platform box, the character(s), then Step
// heartbeats - so the drained ContactReports are exactly what the pin's three
// character writers built:
//   PushCharacterBodyContact (JoltPhysicsBackend.cs 3195-3216), from
//     OnContactRemoved's End (3152-3153) inside the callback and from
//     FinishCharacterContacts' per-note call (3410) outside it;
//   PushCharacterCharacterContact (3718-3739), which needs the _charVsChar
//     registration at 3157-3161 to fire at all;
// and behind the Persist gate at 3198-3200, which forwards a Persist only if
// the avatar or the other body wants events.
//
// The report line carries all eleven fields of ContactReport, where
// ContactsOracle's carries eight: `ua`, `ub`, `ca` and `cb` are UserDataA,
// UserDataB, ChildUserDataA and ChildUserDataB, the four `JoltScene.cs`
// 3351-3362 reads to tell an avatar from a body and one avatar from another. A
// character report's side A is `BodyId.Invalid` (3204) because a character is
// not a solver body, and its `ca` is its own UserData because a character has
// no sub-shapes and is itself the struck part (3206).
//
// The cases:
//   standing - one avatar at rest on the static platform, not watching events,
//              twelve beats. The floor's Begin and nothing else: the gate
//              forwards no Persist, which is the pin's own point at 3130-3131
//              ("a standing avatar re-reports its floor contact every step,
//              which is the real thing the Persist gate exists to suppress").
//   stepping - the same avatar watching events, at rest for four beats, then
//              walked at 1 m/s along +X for four, then lifted clear of the
//              platform by SetCharacterTransform (3795-3807) for four more.
//              The Persists the gate now forwards, and the End the lift raises
//              through OnContactRemoved with the point, the normal and the
//              relative speed all zero, as 3153's `default` leaves them. The
//              last three beats carry no report: measured, the lifted avatar
//              stays clear for them, so this recording has no second Begin on
//              the way down to compare against.
//   pair     - two avatars 0.3 m apart, so their capsules (each of radius
//              0.225) overlap and the registry collides them. Both sides are
//              `BodyId.Invalid` (3727-3728) and each carries its own UserData
//              on both of its pairs (3729-3732); the reader tells the pair
//              apart at JoltScene.cs 3359 by both sides being invalid and both
//              being avatars it knows.
//
// The settings are the shipped [Jolt] values the Rust region scene carries, as
// ContactsOracle's are: gravity -9.80665, 6 collision steps, 20 velocity and 2
// position iterations, the 65536/65536/16384 caps. The capsule is the shipping
// avatar's - half-height 0.825 and radius 0.225, the pair `MarkerDesc`'s own
// defaults carry - so its feet are 1.05 m below its centre and a centre at
// 29.05 rests on the platform whose top is 28.
//
// The inputs and every report field are recorded as float bits, as
// ContactsOracle's are; two reads must match, and the native is the
// deterministic linux-x64 anchor or the run skips.

using System.Globalization;
using System.Numerics;
using System.Text;
using OpenSim.Region.PhysicsModules.Jolt.Backend;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    const int AvatarContactsBeats = 12;
    const float AvatarContactsHeartbeat = 1f / 11f;

    // The platform every case shares, the same static wood box
    // ContactsOracle.cs builds: 3 x 3 x 0.5 m with its top at 28 m.
    const float AvatarPlatformTop = 28f;

    // The shipping avatar's capsule, and the centre that rests its feet on the
    // platform: half-height 0.825 plus radius 0.225 is 1.05, and 28 + 1.05 is
    // 29.05.
    const float AvatarHalfHeight = 0.825f;
    const float AvatarRadius = 0.225f;
    const float AvatarRestZ = AvatarPlatformTop + AvatarHalfHeight + AvatarRadius;

    internal static string AvatarContactsText()
    {
        string first = CaptureAvatarContacts();
        string second = CaptureAvatarContacts();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("avatar contacts differed between two reads");
        return first;
    }

    static string CaptureAvatarContacts()
    {
        NativeIdentity native = RequireAnchor();
        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("channel backend\n");
        text.Append("scenario avatar-contacts\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source JoltPhysicsBackend.cs 3195-3216\n");
        text.Append("source_char_vs_char JoltPhysicsBackend.cs 3718-3739\n");
        text.Append("source_gate JoltPhysicsBackend.cs 3198-3200\n");
        text.Append("source_removed JoltPhysicsBackend.cs 3152-3153\n");
        text.Append("source_finish JoltPhysicsBackend.cs 3410\n");
        text.Append("source_registry JoltPhysicsBackend.cs 3157-3161\n");
        text.Append("source_rewrite JoltPhysicsBackend.cs 3927-3931\n");
        text.Append("source_reader JoltScene.cs 3351-3362\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');
        text.Append("heartbeat ").Append(F(AvatarContactsHeartbeat)).Append('\n');
        text.Append("collision_steps 6\n");
        text.Append("gravity_z C11CE80A\n");
        text.Append("velocity_iterations 20\n");
        text.Append("position_iterations 2\n");
        text.Append("speculative_contact ").Append(F(0.02f)).Append('\n');
        text.Append("sleep_velocity ").Append(F(0.03f)).Append('\n');
        text.Append("min_velocity_for_restitution ").Append(F(1.0f)).Append('\n');
        text.Append("platform_half ").Append(F(1.5f)).Append(' ').Append(F(1.5f)).Append(' ').Append(F(0.25f)).Append('\n');
        text.Append("platform_pos ").Append(F(128f)).Append(' ').Append(F(128f)).Append(' ').Append(F(27.75f)).Append('\n');
        text.Append("capsule_half ").Append(F(AvatarHalfHeight)).Append('\n');
        text.Append("capsule_radius ").Append(F(AvatarRadius)).Append('\n');
        text.Append("rest_z ").Append(F(AvatarRestZ)).Append('\n');
        text.Append("beats ").Append(AvatarContactsBeats.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendStandingCase(text);
        AppendSteppingCase(text);
        AppendPairCase(text);
        ConfirmLoaded(native);
        return text.ToString().Replace("\r\n", "\n");
    }

    /// The avatar's descriptor, as `CharacterDesc` (IPhysicsBackend.cs 309-357)
    /// takes it: the shipping capsule and tuning, the position and the user data
    /// each case names.
    static CharacterDesc AvatarDesc(Vector3 position, uint userData, bool wants)
        => new CharacterDesc
        {
            Position = position,
            Orientation = Quaternion.Identity,
            CapsuleHalfHeight = AvatarHalfHeight,
            CapsuleRadius = AvatarRadius,
            Mass = 80f,
            Friction = 0.5f,
            MaxSlopeAngle = 0.87f,
            StepHeight = 0.45f,
            PushStrength = 1.0f,
            JumpSpeed = 4.0f,
            WantsContactEvents = wants,
            UserData = userData,
        };

    /// A backend with the shipped settings and the shared platform, as
    /// ContactsOracle.cs's cases build one.
    static JoltPhysicsBackend AvatarPlatformBackend()
    {
        var settings = PhysicsBackendSettings.Default;
        settings.VelocityIterations = 20;
        settings.CollisionSteps = 6;
        settings.SpeculativeContactDistance = 0.02f;
        settings.SleepVelocityThreshold = 0.03f;
        var backend = new JoltPhysicsBackend();
        backend.Initialize(settings);
        ShapeId platformShape = backend.CreateBoxShape(new Vector3(1.5f, 1.5f, 0.25f));
        BodyDesc platformDesc = BodyDesc.Default;
        platformDesc.Shape = platformShape;
        platformDesc.Position = new Vector3(128f, 128f, 27.75f);
        platformDesc.Friction = 0.6f;
        platformDesc.Restitution = 0.5f;
        BodyId platform = backend.CreateBody(platformDesc);
        if (!platform.IsValid)
            throw new InvalidOperationException("avatar contacts: the platform was refused");
        return backend;
    }

    /// One beat of the run, and every report the ring held after it, in push
    /// order, as all eleven `ContactReport` fields. The phase is recorded for
    /// every value the pin has, `End` included: this is the recording that says
    /// the ring holds it.
    static void AppendAvatarBeats(
        StringBuilder text,
        JoltPhysicsBackend backend,
        string name,
        int from,
        int to)
    {
        var bodyBuf = new BodyState[64];
        var charBuf = new CharacterState[8];
        var contactBuf = new ContactReport[64];
        var lines = new List<string>();
        for (int beat = from; beat < to; beat++)
        {
            StepResult result = backend.Step(AvatarContactsHeartbeat, bodyBuf, charBuf, contactBuf);
            if (result.BodyBufferOverflowed || result.ContactBufferOverflowed)
                throw new InvalidOperationException(
                    name + " beat " + beat.ToString(CultureInfo.InvariantCulture) + " overflowed a buffer");
            lines.Clear();
            int kept = 0;
            for (int i = 0; i < result.ContactCount; i++)
            {
                ContactReport report = contactBuf[i];
                if (kept >= contactBuf.Length)
                    throw new InvalidOperationException(
                        name + " beat " + beat.ToString(CultureInfo.InvariantCulture) + " filled the report buffer");
                var line = new StringBuilder();
                line.Append("report i=").Append(kept.ToString(CultureInfo.InvariantCulture));
                line.Append(" phase=").Append(AvatarPhaseName(report.Phase));
                line.Append(" a=").Append(report.BodyA.Value.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" b=").Append(report.BodyB.Value.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" ua=").Append(report.UserDataA.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" ub=").Append(report.UserDataB.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" ca=").Append(report.ChildUserDataA.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" cb=").Append(report.ChildUserDataB.ToString("X8", CultureInfo.InvariantCulture));
                line.Append(" px=").Append(F(report.Point.X));
                line.Append(" py=").Append(F(report.Point.Y));
                line.Append(" pz=").Append(F(report.Point.Z));
                line.Append(" nx=").Append(F(report.Normal.X));
                line.Append(" ny=").Append(F(report.Normal.Y));
                line.Append(" nz=").Append(F(report.Normal.Z));
                line.Append(" speed=").Append(F(report.RelativeSpeed));
                line.Append(" impulse=").Append(F(report.Impulse));
                lines.Add(line.ToString());
                kept++;
            }
            text.Append("beat ").Append(beat.ToString(CultureInfo.InvariantCulture))
                .Append(" n ").Append(kept.ToString(CultureInfo.InvariantCulture)).Append('\n');
            foreach (string line in lines)
                text.Append(line).Append('\n');
        }
    }

    static string AvatarPhaseName(ContactPhase phase) => phase switch
    {
        ContactPhase.Begin => "begin",
        ContactPhase.Persist => "persist",
        ContactPhase.End => "end",
        _ => throw new InvalidOperationException("avatar contacts: unknown phase " + phase),
    };

    /// `standing`: one avatar at rest, not watching events. The gate at
    /// 3198-3200 forwards the floor's Begin and nothing else.
    static void AppendStandingCase(StringBuilder text)
    {
        var backend = AvatarPlatformBackend();
        try
        {
            // Over the platform's own centre, so the avatar rests on the
            // middle of its top face and the contact point is unambiguous.
            Vector3 position = new Vector3(128f, 128f, AvatarRestZ);
            CharacterId avatar = backend.CreateCharacter(AvatarDesc(position, 7u, false));
            if (!avatar.IsValid)
                throw new InvalidOperationException("standing: the character was refused");
            text.Append("case standing\n");
            text.Append("wants 0\n");
            text.Append("user_data 7\n");
            AppendPosition(text, "avatar_pos", position);
            AppendAvatarBeats(text, backend, "standing", 0, AvatarContactsBeats);
            backend.RemoveCharacter(avatar);
        }
        finally
        {
            backend.Dispose();
        }
    }

    /// `stepping`: the same avatar watching events, at rest for four beats, then
    /// walked at 1 m/s along +X for four, then lifted clear of the platform for
    /// four more. The Persists the gate now forwards, the End the lift raises
    /// through `OnContactRemoved` (3152-3153), and the ground it meets again.
    static void AppendSteppingCase(StringBuilder text)
    {
        var backend = AvatarPlatformBackend();
        try
        {
            // One metre west of the platform's centre, so the walk is along the
            // top face and stays on it: the platform is 3 m wide and the walk
            // covers 4 beats at 11 Hz, about 0.36 m.
            Vector3 position = new Vector3(127f, 128f, AvatarRestZ);
            Vector3 walk = new Vector3(1f, 0f, 0f);
            Vector3 lift = new Vector3(128f, 128f, 32f);
            CharacterId avatar = backend.CreateCharacter(AvatarDesc(position, 11u, true));
            if (!avatar.IsValid)
                throw new InvalidOperationException("stepping: the character was refused");
            text.Append("case stepping\n");
            text.Append("wants 1\n");
            text.Append("user_data 11\n");
            AppendPosition(text, "avatar_pos", position);
            text.Append("walk_speed ").Append(F(walk.X)).Append('\n');
            text.Append("walk_beats 4\n");
            AppendPosition(text, "lift_pos", lift);
            AppendAvatarBeats(text, backend, "stepping", 0, 4);
            backend.SetCharacterMovement(avatar, walk, false, false);
            AppendAvatarBeats(text, backend, "stepping", 4, 8);
            backend.SetCharacterMovement(avatar, Vector3.Zero, false, false);
            // `SetCharacterTransform` (3795-3807) writes the pose and sets
            // `Placed`. Clear of the platform the floor contact ends through
            // `OnContactRemoved` (3152-3153) on the first of these beats; the
            // avatar then stays clear of it for the rest, so beats 10 and 11
            // record nothing.
            backend.SetCharacterTransform(avatar, lift, Quaternion.Identity);
            AppendAvatarBeats(text, backend, "stepping", 8, AvatarContactsBeats);
            backend.RemoveCharacter(avatar);
        }
        finally
        {
            backend.Dispose();
        }
    }

    /// `pair`: two avatars 0.3 m apart, so their capsules overlap and the
    /// registry at 3157-3161 collides them. Neither watches events; `Begin` is
    /// never gated (3200 gates `Persist` alone, and 3721-3722 the pair's gate is
    /// the reporting avatar's own flag).
    static void AppendPairCase(StringBuilder text)
    {
        var backend = AvatarPlatformBackend();
        try
        {
            Vector3 first = new Vector3(128f, 128f, AvatarRestZ);
            Vector3 second = new Vector3(128.3f, 128f, AvatarRestZ);
            CharacterId firstId = backend.CreateCharacter(AvatarDesc(first, 7u, false));
            CharacterId secondId = backend.CreateCharacter(AvatarDesc(second, 11u, false));
            if (!firstId.IsValid || !secondId.IsValid)
                throw new InvalidOperationException("pair: a character was refused");
            text.Append("case pair\n");
            text.Append("wants 0\n");
            text.Append("first_user_data 7\n");
            text.Append("second_user_data 11\n");
            AppendPosition(text, "avatar_pos_first", first);
            AppendPosition(text, "avatar_pos_second", second);
            // The design input the two positions are chosen for: the capsules
            // are each 0.225 m in radius, so 0.3 m leaves them overlapping by
            // 0.15 m and the registry collides them.
            text.Append("separation ").Append(F(second.X - first.X)).Append('\n');
            AppendAvatarBeats(text, backend, "pair", 0, AvatarContactsBeats);
            backend.RemoveCharacter(firstId);
            backend.RemoveCharacter(secondId);
        }
        finally
        {
            backend.Dispose();
        }
    }

    /// One recorded position as three float words, the form every other input
    /// in these recordings takes, so a replay reads the case's own geometry
    /// rather than a literal of its own.
    static void AppendPosition(StringBuilder text, string key, Vector3 position)
    {
        text.Append(key)
            .Append(' ')
            .Append(F(position.X))
            .Append(' ')
            .Append(F(position.Y))
            .Append(' ')
            .Append(F(position.Z))
            .Append('\n');
    }
}