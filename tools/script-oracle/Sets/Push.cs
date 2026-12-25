// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// push.txt: Q468's llPushObject recording (the P4.G8.5 push row), seven
// sections over the pin's body (LSLSystemAPI.cs 6588-6695) and the matrix its
// own tests stand (PushObjectTests.cs), thirty-two cases, one
// `push-<key>.lsl` script each:
//
// - axes: the pin's four local/region-by-avatar/prim cases (PushObjectTests.cs
//   111-153) and the angular impulse it ignores (155-164). A region-axis push
//   takes no rotation; a local one turns by the target's world rotation — the
//   avatar's through ScenePresence.GetWorldRotation (ScenePresence.cs
//   1062-1073, reading m_bodyRot), the prim's in SceneObjectPart.ApplyImpulse's
//   `impulse *= GetWorldRotation()` (SceneObjectPart.cs 2229-2238), the
//   addressed part's own world rotation — a root's own, 2760-2765 — and not the
//   wearer's. The
//   pusher's own rotation plays no part anywhere: every host is built at Z90
//   and records that its rotation stands while the force comes out unturned by
//   it. The Y180 target rotation is the exact quaternion (0,1,0,0), so
//   OpenMetaverse's doubling form of Vector3 * Quaternion (Vector3.cs
//   1557-1583) and every other form agree on the bits — (3,0,0) turns to
//   (-3,0,0) with no rounding at any step — and the recorded forces are
//   host- and path-independent.
// - attenuation: the distance (6664) and the 17 m / 5 m ramp (6665-6674). The
//   offsets are single-axis, so every distance is exact (2, 17 and 20 m): the
//   Length's sum is dx*dx over zeros and a perfect-square sqrt is exact under
//   any association. At exactly 17 m the ramp's own formula attenuates by
//   1/(1+0/5) = 1.0, so `>` and `>=` record the same bits and the edge case
//   stands for the unattenuated force either way; past it the ramp's steps
//   (subtract, divide, add, reciprocal, then the component multiply at 6674)
//   carry no mul-add chain for a compiler to contract, and the recording holds
//   the bits both engines must reproduce.
// - no-push: the pin's six owner relations (PushObjectTests.cs 193-282) over
//   the two restricted areas — the parcel's RestrictPushObject bit (6648) and
//   the region's RestrictPushing (6633) — plus the owner shortcut at 6629 (an
//   object pushes its owner and an attachment its wearer, restricted area or
//   not), the land-owner branch (6637-6638, 6650-6651), the estate
//   owner-and-manager branch of the same test (EstateSettings.cs 376-379 reads
//   both fields), the restricted-with-no-parcel refusal (6636; the pin's
//   TwoParcels case, 284-294), and the attachment-as-source pair: the worn id
//   names the target (allowed at 6629) and names no presence (refused). Every
//   case records its land, the region flag and the estate, so a refusal is
//   witnessed against the state the body read.
// - god: the IsViewerUIGod refusal (6606), the pin's double-push (296-308)
//   split in two — another's object refused, the owner's own allowed (6629).
// - free: pushing allowed, the pin's last case (310-319) proven over a parcel
//   without the bit and over no parcel at all (6644-6646).
// - guards: the four refusals before the permission branch — the zero id
//   (6590), an id no presence or part answers (6617), an avatar with no
//   physics actor (6605), and a non-attachment phantom part (6618).
// - attachment: the attachment as the pushed target, the one path to
//   SceneObjectGroup.applyImpulse's IsAttachment branch (3626-3642): the group
//   hands the force to the wearer's PushForce (ScenePresence.cs 6298-6301,
//   pushforce true) rather than to a root actor (3633-3640, pushforce false),
//   and the local case turns it by the addressed part's own world rotation in
//   ApplyImpulse first (2234-2235, 2760-2765), not by the wearer's. The
//   source-side attachment cases live in no-push; this
//   section is the target side the pin's tests never reach.
//
// Every section runs on the harness the pin's own push tests ran on — the
// default scene of SceneHelpers, whose physics is the BasicScene module
// (SceneHelpers.cs 337 `new BasicScene()`, read back on the `physics` line) —
// not the null-backend Jolt scene the look-at set swaps in: the recorder, the
// avatar actor seam and the part positions are the seams the pin's push tests
// proved on this harness. The Chat config and the ChatModule record every
// llSay, so each script's marker says it settled, and both engine paths record
// the same file (the `engine` line names the one that ran).
//
// The actor-holds-truth rule shapes every part: a part or an avatar with a
// physics actor reads its position and rotation from the actor, so every
// non-phantom part of a case holds a PushRecorder — the pin's own Recorder,
// copied verbatim but for the name (PushObjectTests.cs 56-70), with its reason
// ("It keeps the position and rotation it is given, because a part or an
// avatar with a physics actor reads its own from the actor") — and the phantom
// and attachment parts hold none: ApplyPhysics (SceneObjectPart.cs
// 2335-2367) answers the Phantom flag with its actor-less else branch when the
// flag lands before the add, so their stored positions and built rotations are
// what the body reads (6619, 6664, and the attachment's own turn in
// ApplyImpulse). The avatar wiring follows the pin's Avatar() helper in order
// (SetAvatarActor through the property's private setter, AbsolutePosition,
// Rotation, the actor's position last — ScenePresence.cs 784-850, 951-983: the
// Rotation getter reads m_bodyRot and the setter validates, stores it and
// writes the actor's orientation).
//
// The land channel is one region-wide parcel — owner and RestrictPushObject
// bit as the case names — or no parcel at all, where the case restricts or
// allows with no land; every other member delegates to the harness's
// TestLandChannel, copied verbatim from the agent-info set's channel
// (AgentInfo.cs 377-404), so the scene's own land reads (the IsAttachment
// setter's ForgetParcel) stay inert. Land, the region flag and the estate are
// set explicitly for every case: sections share one harness, and a case must
// not read the previous case's land.
//
// Non-finite values need no case: the pin's body passes them through unguarded
// (6664-6674 is pure arithmetic), and the guard lives engine-side — the pin's
// JoltCharacter.AddForce rejects them (JoltCharacter.cs 477-482) — where
// Ferroan's avatar force path mirrors the same rejection with its own counter
// (crates/ferroan-physics/src/native/avatar.rs). A recording taken at the
// recorder cannot see the difference, so docs/found/Q468.md carries the note.
//
// The recording's lines, per case: `case <key>`; the `host` line — the part
// the script runs on, its position and rotation bits, its owner, the actor it
// holds (the recorder's type name or `none`), the attachment flag and the worn
// id; the `target` line — `avatar`, `prim` or `none`, with the same reads (the
// avatar's actor and god flag, the prim's attachment, worn id and phantom
// flag); the optional wearer `avatar` line; the `land` line (owner and flags
// as eight hex digits, or `none`); `region-restrict`; the `estate` line (owner
// and managers); the `call` line — the id, the impulse and angular vectors and
// the local flag exactly as the script passes them; the input's SHA-256; the
// `said` line as hex; the forces the capture recorded — `forces <n>` then one
// `force <x> <y> <z>` per force as its exact bits, and `angular 0` always, the
// body never calling AddAngularForce; the `queue` depth and the script's
// `run-state`. Every float is its exact bits, four little-endian bytes
// lowercase hex; the land row's flags are eight of those digits and every count
// is decimal.
//
// The UUIDs carry the 4680 prefix this item's block takes: hosts and targets
// at 0001-0049, the stranger at 00a0, the land owners at 00a1-00a9, and the
// zero id where a case names none. The replay in
// crates/ferroan-scene/src/frame/tests/push_replay.rs holds the same values and
// replays every case against a real physics worker on a scene the test builds
// itself — the handler reads the scene's stored pose, and no production path
// writes an avatar's character handle: Q153c has landed and holds its character
// seat in the scene's own map keyed by the agent id, not in that field — and
// compares the same force bits, witnessing the refusals by the
// absence of a forwarded force. What no recording can carry lives in
// docs/found/Q468.md: the PhySleep the body calls after an allowed push
// (6694) is not modelled, the seated-position branch (6610-6612) is not
// exercised, and the row's live check — the pushed avatar moves on both
// servers — is recorded as pending.

using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PushSet : RecordingSet
    {
        public override string Name => "push";

        public override string Record(string revision, bool yengine) => RunPush(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs
        {
            get
            {
                // The cast the chain needs: Concat binds to the left operand's
                // element type (LookAt's comment, and the reason).
                IEnumerable<PushCase> cases = PushAxes;
                cases = cases.Concat(PushAttenuation).Concat(PushNoPush).Concat(PushGod)
                    .Concat(PushFree).Concat(PushGuards).Concat(PushAttachment);
                return cases.Select(p => ($"push-{p.Key}.lsl", PushScriptOf(p))).ToList();
            }
        }
    }

    // ── The cases ─────────────────────────────────────────────────────────────

    /// <summary>
    /// One recorded push: the host the script runs on, the target it names,
    /// the wearer where an attachment is wired, and the land, region and
    /// estate state the permission branch reads. Every field has the value a
    /// case that says nothing about it stands: a plain avatar target at
    /// (102,100,25) at the identity, the impulse (3,0,0), the angular impulse
    /// zero, the local flag off, no land, no restriction, no estate.
    /// </summary>
    private sealed class PushCase
    {
        public string Key = "";
        public string HostUuid = "";
        public string HostOwner = "";
        public bool HostAttachment;
        public string HostWorn;
        public string TargetKind = "avatar";
        public string TargetUuid = "";
        public Vector3 TargetPos = PushTargetPos;
        public Quaternion TargetRot = Quaternion.Identity;
        public bool TargetPhantom;
        public bool TargetNoActor;
        public bool TargetGod;
        public bool TargetAttachment;
        public string TargetWorn;
        public string WearerUuid;
        public string LandOwner;
        public uint LandFlags;
        public bool RegionRestrict;
        public string EstateOwner;
        public string[] EstateManagers;
        public Vector3 Impulse = new(3f, 0f, 0f);
        public Vector3 Ang;
        public int Local;
    }

    /// <summary>
    /// What a case's entities stand up, and the one recorder a force can land
    /// on: the target's own when it has an actor, else the wearer's when an
    /// attachment target routes the force there, else none — the guards'
    /// refusals are witnessed by the absence.
    /// </summary>
    private sealed class PushSetup
    {
        public SceneObjectPart HostPart;
        public SceneObjectGroup HostGroup;
        public PushRecorder HostActor;
        public ScenePresence TargetAvatar;
        public PushRecorder TargetActor;
        public SceneObjectPart TargetPart;
        public SceneObjectGroup TargetGroup;
        public PushRecorder TargetPrimActor;
        public ScenePresence Wearer;
        public PushRecorder WearerActor;

        public PushRecorder Capture => TargetActor ?? TargetPrimActor ?? WearerActor;
    }

    // The stranger every unrestricted-host case owns with, and the land owner
    // the axes, attenuation, god and free cases stand on.
    private const string PushZero = "00000000-0000-0000-0000-000000000000";
    private const string PushStranger = "00000000-0000-0000-0000-0000468000a0";
    private const string PushLand = "00000000-0000-0000-0000-0000468000a1";

    // The host stands at the pin's pusher position, turned by the quarter turn
    // whose components are the nearest float to one over root two; the normal
    // target stands two metres east of it, at the pin's. The Y180 is the exact
    // quaternion the local turns take: every product and sum in the doubling
    // form is an exact integer operation on (3,0,0), so no path rounds.
    private static readonly Vector3 PushHostPos = new(100f, 100f, 25f);
    private static readonly Vector3 PushTargetPos = new(102f, 100f, 25f);
    private static readonly Quaternion PushHostRotQuat = new(0f, 0f, 0.7071067811865476f, 0.7071067811865476f);
    private static readonly Quaternion PushY180Quat = new(0f, 1f, 0f, 0f);

    private static string PushUuid(int low) => $"00000000-0000-0000-0000-0000468000{low:x2}";

    private static PushCase[] PushAxes => new[]
    {
        // The pin's four (PushObjectTests.cs 111-153): local turns the force
        // by the target's world rotation, region leaves it on the region axes.
        new PushCase
        {
            Key = "ax-av-local", HostUuid = PushUuid(0x3c), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x3d), TargetRot = PushY180Quat, Local = 1,
            LandOwner = PushLand,
        },
        new PushCase
        {
            Key = "ax-av-region", HostUuid = PushUuid(0x3e), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x3f), TargetRot = PushY180Quat,
            LandOwner = PushLand,
        },
        new PushCase
        {
            Key = "ax-obj-local", HostUuid = PushUuid(0x40), HostOwner = PushStranger,
            TargetKind = "prim", TargetUuid = PushUuid(0x41), TargetRot = PushY180Quat, Local = 1,
            LandOwner = PushLand,
        },
        new PushCase
        {
            Key = "ax-obj-region", HostUuid = PushUuid(0x42), HostOwner = PushStranger,
            TargetKind = "prim", TargetUuid = PushUuid(0x43), TargetRot = PushY180Quat,
            LandOwner = PushLand,
        },
        // The angular impulse the body never reads (6588's second vector): the
        // pin's case (155-164) — forces single, angular empty.
        new PushCase
        {
            Key = "ax-av-ang", HostUuid = PushUuid(0x44), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x45), TargetRot = PushY180Quat,
            Ang = new Vector3(0f, 0f, 5f), Local = 1,
            LandOwner = PushLand,
        },
    };

    private static PushCase[] PushAttenuation => new[]
    {
        // Exactly the 17 m constant (6665): the ramp's own formula would
        // attenuate by 1/(1+0/5) = 1.0, so the edge case stands for the
        // unattenuated force whether the body reads `>` or `>=` (6668).
        new PushCase
        {
            Key = "att-edge17", HostUuid = PushUuid(0x46), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x47), TargetPos = new Vector3(117f, 100f, 25f),
            LandOwner = PushLand,
        },
        // Three metres past: the ramp's division (6670-6671) and the component
        // multiply (6674) recorded as bits.
        new PushCase
        {
            Key = "att-ramp20", HostUuid = PushUuid(0x48), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x49), TargetPos = new Vector3(120f, 100f, 25f),
            LandOwner = PushLand,
        },
    };

    private static PushCase[] PushNoPush => new[]
    {
        // The owner shortcut (6629) on both restricted areas: the pin's
        // OnNoPushLandAnObjectPushesItsOwner (193-205).
        new PushCase
        {
            Key = "np-owner-parcel", HostUuid = PushUuid(0x01), HostOwner = PushUuid(0x02),
            TargetUuid = PushUuid(0x02), LandOwner = PushUuid(0xa2),
            LandFlags = (uint)ParcelFlags.RestrictPushObject,
        },
        new PushCase
        {
            Key = "np-owner-region", HostUuid = PushUuid(0x03), HostOwner = PushUuid(0x04),
            TargetUuid = PushUuid(0x04), LandOwner = PushUuid(0xa3), RegionRestrict = true,
        },
        // The attachment as the source, its worn id the target (6629): the
        // pin's OnNoPushLandAnAttachmentPushesItsWearer (207-221).
        new PushCase
        {
            Key = "np-attwearer-parcel", HostUuid = PushUuid(0x05), HostOwner = PushUuid(0x06),
            HostAttachment = true, HostWorn = PushUuid(0x06), TargetUuid = PushUuid(0x06),
            LandOwner = PushUuid(0xa4), LandFlags = (uint)ParcelFlags.RestrictPushObject,
        },
        new PushCase
        {
            Key = "np-attwearer-region", HostUuid = PushUuid(0x07), HostOwner = PushUuid(0x08),
            HostAttachment = true, HostWorn = PushUuid(0x08), TargetUuid = PushUuid(0x08),
            LandOwner = PushUuid(0xa5), RegionRestrict = true,
        },
        // Someone else's object on restricted land: refused (6661). The pin's
        // OnNoPushLandAnObjectDoesNotPushAnotherAvatar (223-236).
        new PushCase
        {
            Key = "np-other-parcel", HostUuid = PushUuid(0x09), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x0a), LandOwner = PushUuid(0xa6),
            LandFlags = (uint)ParcelFlags.RestrictPushObject,
        },
        new PushCase
        {
            Key = "np-other-region", HostUuid = PushUuid(0x0b), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x0c), LandOwner = PushUuid(0xa7), RegionRestrict = true,
        },
        // The attachment whose worn id names no presence (238-253): refused on
        // the same branch, and the wearer lookup finds nothing.
        new PushCase
        {
            Key = "np-attother-parcel", HostUuid = PushUuid(0x0d), HostOwner = PushUuid(0x0e),
            HostAttachment = true, HostWorn = PushUuid(0x0e), TargetUuid = PushUuid(0x0f),
            LandOwner = PushUuid(0xa8), LandFlags = (uint)ParcelFlags.RestrictPushObject,
        },
        new PushCase
        {
            Key = "np-attother-region", HostUuid = PushUuid(0x10), HostOwner = PushUuid(0x11),
            HostAttachment = true, HostWorn = PushUuid(0x11), TargetUuid = PushUuid(0x12),
            LandOwner = PushUuid(0xa9), RegionRestrict = true,
        },
        // The land owner's own object (6637-6638, 6650-6651): the pin's
        // OnNoPushLandTheLandOwnersObjectStillPushesAnotherAvatar (255-267).
        new PushCase
        {
            Key = "np-landowner-parcel", HostUuid = PushUuid(0x13), HostOwner = PushUuid(0x14),
            TargetUuid = PushUuid(0x15), LandOwner = PushUuid(0x14),
            LandFlags = (uint)ParcelFlags.RestrictPushObject,
        },
        new PushCase
        {
            Key = "np-landowner-region", HostUuid = PushUuid(0x16), HostOwner = PushUuid(0x17),
            TargetUuid = PushUuid(0x18), LandOwner = PushUuid(0x17), RegionRestrict = true,
        },
        // The estate owner's object (IsEstateManagerOrOwner's first field):
        // the pin's OnNoPushLandTheEstateOwnersObjectStillPushesAnotherAvatar
        // (269-282).
        new PushCase
        {
            Key = "np-estate-parcel", HostUuid = PushUuid(0x19), HostOwner = PushUuid(0x1a),
            TargetUuid = PushUuid(0x1b), LandOwner = PushLand,
            LandFlags = (uint)ParcelFlags.RestrictPushObject, EstateOwner = PushUuid(0x1a),
        },
        new PushCase
        {
            Key = "np-estate-region", HostUuid = PushUuid(0x1c), HostOwner = PushUuid(0x1d),
            TargetUuid = PushUuid(0x1e), LandOwner = PushLand, RegionRestrict = true,
            EstateOwner = PushUuid(0x1d),
        },
        // An estate manager's object — the second field of the same test
        // (EstateSettings.cs 376-379).
        new PushCase
        {
            Key = "np-manager-parcel", HostUuid = PushUuid(0x1f), HostOwner = PushUuid(0x20),
            TargetUuid = PushUuid(0x21), LandOwner = PushLand,
            LandFlags = (uint)ParcelFlags.RestrictPushObject, EstateManagers = new[] { PushUuid(0x20) },
        },
        new PushCase
        {
            Key = "np-manager-region", HostUuid = PushUuid(0x22), HostOwner = PushUuid(0x23),
            TargetUuid = PushUuid(0x24), LandOwner = PushLand, RegionRestrict = true,
            EstateManagers = new[] { PushUuid(0x23) },
        },
        // The region restricting with no parcel under the pushee: the refusal
        // at 6636, the pin's TwoParcels case (284-294).
        new PushCase
        {
            Key = "np-noparcel-restrict", HostUuid = PushUuid(0x25), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x26), RegionRestrict = true,
        },
    };

    private static PushCase[] PushGod => new[]
    {
        // The god refused to another's object (6606), and allowed to its own
        // (6629) — the pin's double-push (296-308) as two cases.
        new PushCase
        {
            Key = "god-other", HostUuid = PushUuid(0x27), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x28), TargetGod = true, LandOwner = PushLand,
        },
        new PushCase
        {
            Key = "god-self", HostUuid = PushUuid(0x29), HostOwner = PushUuid(0x2a),
            TargetUuid = PushUuid(0x2a), TargetGod = true, LandOwner = PushLand,
        },
    };

    private static PushCase[] PushFree => new[]
    {
        // Pushing allowed anywhere: the parcel without the bit (6654-6656, the
        // pin's 310-319) and no parcel at all (6644-6646).
        new PushCase
        {
            Key = "free-other", HostUuid = PushUuid(0x2b), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x2c), LandOwner = PushLand,
        },
        new PushCase
        {
            Key = "free-nullland", HostUuid = PushUuid(0x2d), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x2e),
        },
    };

    private static PushCase[] PushGuards => new[]
    {
        // The four refusals before the permission branch, each landing on no
        // actor at all, so no capture exists to receive a force.
        new PushCase
        {
            Key = "gd-nil-id", HostUuid = PushUuid(0x2f), HostOwner = PushStranger,
            TargetKind = "none", TargetUuid = PushZero,
        },
        new PushCase
        {
            Key = "gd-absent-id", HostUuid = PushUuid(0x30), HostOwner = PushStranger,
            TargetKind = "none", TargetUuid = PushUuid(0x31),
        },
        new PushCase
        {
            Key = "gd-noactor", HostUuid = PushUuid(0x32), HostOwner = PushStranger,
            TargetUuid = PushUuid(0x33), TargetNoActor = true,
        },
        new PushCase
        {
            Key = "gd-phantom", HostUuid = PushUuid(0x34), HostOwner = PushStranger,
            TargetKind = "prim", TargetUuid = PushUuid(0x35), TargetPhantom = true,
        },
    };

    private static PushCase[] PushAttachment => new[]
    {
        // The attachment as the pushed target: the group's IsAttachment branch
        // hands the force to the wearer (3626-3632), the phantom carrying no
        // actor of its own (6618's carve-out).
        new PushCase
        {
            Key = "at-wearer", HostUuid = PushUuid(0x36), HostOwner = PushStranger,
            TargetKind = "prim", TargetUuid = PushUuid(0x37),
            TargetPhantom = true, TargetAttachment = true,
            TargetWorn = PushUuid(0x38), WearerUuid = PushUuid(0x38), LandOwner = PushLand,
        },
        // The local turn on the attachment: ApplyImpulse turns it by the
        // phantom's built rotation before the group routes it.
        new PushCase
        {
            Key = "at-wearer-local", HostUuid = PushUuid(0x39), HostOwner = PushStranger,
            TargetKind = "prim", TargetUuid = PushUuid(0x3a), TargetRot = PushY180Quat,
            TargetPhantom = true, TargetAttachment = true,
            TargetWorn = PushUuid(0x3b), WearerUuid = PushUuid(0x3b), Local = 1,
            LandOwner = PushLand,
        },
    };

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>
    /// One case's script: the push with the id, both vectors and the flag
    /// exactly as the case names them, then the marker line. Every literal is
    /// exactly representable as an f32, so the recorded bits are the script's.
    /// </summary>
    private static string PushScriptOf(PushCase c)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append("        llPushObject((key)\"").Append(c.TargetUuid)
            .Append("\", ").Append(PushVecText(c.Impulse)).Append(", ").Append(PushVecText(c.Ang))
            .Append(", ").Append(c.Local.ToString(CultureInfo.InvariantCulture)).Append(");\n");
        sb.Append("        llSay(0, \"").Append(c.Key).Append("\");\n    }\n}\n");
        return sb.ToString();
    }

    private static string PushVecText(Vector3 v)
        => "<" + string.Join(", ", new[] { v.X, v.Y, v.Z }
            .Select(f => f.ToString("0.0############", CultureInfo.InvariantCulture))) + ">";

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunPush(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunPushSection(sb, yengine, "axes", PushAxes);
        RunPushSection(sb, yengine, "attenuation", PushAttenuation);
        RunPushSection(sb, yengine, "no-push", PushNoPush);
        RunPushSection(sb, yengine, "god", PushGod);
        RunPushSection(sb, yengine, "free", PushFree);
        RunPushSection(sb, yengine, "guards", PushGuards);
        RunPushSection(sb, yengine, "attachment", PushAttachment);
        return sb.ToString();
    }

    /// <summary>
    /// One section: every case's entities stood up, its land, region and estate
    /// state set and required, its script rezzed into the host and pumped as a
    /// group tap (EventTap.PumpGroupUntil - one tap per script so no item's
    /// events run unwrapped), and the case's state and the capture's forces
    /// written after it settled.
    /// </summary>
    private static void RunPushSection(StringBuilder sb, bool yengine, string name, PushCase[] cases)
    {
        using var h = PushHarness(yengine);
        Line(sb, "section " + name);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "physics " + h.Scene.PhysicsScene.GetType().Name);
        var taps = new List<EventTap>();
        int saidSoFar = 0;
        foreach (var c in cases)
        {
            saidSoFar++;
            var setup = PushSetupEntities(h, c);
            PushSetupLand(h, c);
            PushRequireCase(h, c, setup);
            string script = PushScriptOf(c);
            UUID item = h.RezScriptInto(setup.HostPart, script);
            var tap = new EventTap(h, item);
            taps.Add(tap);
            int expected = saidSoFar;
            if (!tap.PumpGroupUntil(taps,
                    () => h.SaidOn.Count >= expected && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the " + c.Key + " script did not say its marker: " + h.Diagnose(item));
            tap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the " + c.Key + " script is " + h.RunStateOf(item));
            PushWriteCase(sb, h, c, setup, script, tap, item);
        }
        if (h.SaidOn.Count != cases.Length)
            throw new InvalidOperationException($"the {name} section said {h.SaidOn.Count} lines, not {cases.Length}");
    }

    /// <summary>
    /// A harness for the push sections: the chat throttle's config and the
    /// ChatModule that records every llSay, and the scene's default physics —
    /// the BasicScene module (SceneHelpers.cs 337) the pin's own push tests ran
    /// on, not the null-backend Jolt scene the look-at set swaps in.
    /// </summary>
    private static SchedulerHarness PushHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    // ── The case's entities ───────────────────────────────────────────────────

    /// <summary>
    /// One case's entities, in the pin's order: the host part built at the
    /// owner and the quarter turn (its Phantom flag landing before the add
    /// when it is an attachment, so ApplyPhysics leaves it actor-less), added
    /// and stood at the host position, the recorder swapped in when it holds
    /// one; the target — an avatar wired as the pin's Avatar() helper wires
    /// one, or, where a case names no actor, one whose arriving actor the
    /// pin's own setter helper clears (6605's guard); a prim built like the
    /// host's with its own recorder unless it is a phantom or an attachment;
    /// the wearer where a case names one; then the attachment wirings, each
    /// following the pin's (AttachedAvatar, IsAttachment, AddAttachment —
    /// PushObjectTests.cs 214-217).
    /// </summary>
    private static PushSetup PushSetupEntities(SchedulerHarness h, PushCase c)
    {
        var setup = new PushSetup();
        var hostOwner = new UUID(c.HostOwner);
        var host = new SceneObjectPart(hostOwner, PrimitiveBaseShape.Default, Vector3.Zero, PushHostRotQuat, Vector3.Zero)
        {
            Name = PrimName,
            UUID = new UUID(c.HostUuid),
            Scale = Vector3.One,
        };
        if (c.HostAttachment)
        {
            // Before the add: ApplyPhysics (SceneObjectPart.cs 2335-2367)
            // answers the Phantom flag with its actor-less else branch, so the
            // attachment host's stored position and built rotation are what
            // the body reads (6619, 6664).
            host.Flags = PrimFlags.Phantom;
        }
        var hostGroup = new SceneObjectGroup(host);
        h.Scene.AddNewSceneObject(hostGroup, false);
        hostGroup.AbsolutePosition = PushHostPos;
        Require(host.OwnerID == hostOwner,
            "the " + c.Key + " host does not answer owner " + c.HostOwner);
        Require(h.Scene.GetSceneObjectPart(host.UUID) != null,
            "the scene does not resolve the " + c.Key + " host");
        setup.HostPart = host;
        setup.HostGroup = hostGroup;
        if (!c.HostAttachment)
        {
            var hostActor = new PushRecorder { Position = PushHostPos, Orientation = PushHostRotQuat };
            host.PhysActor = hostActor;
            setup.HostActor = hostActor;
        }

        if (c.TargetKind == "avatar")
        {
            var sp = SceneHelpers.AddScenePresence(h.Scene, new UUID(c.TargetUuid));
            Require(sp.UUID == new UUID(c.TargetUuid),
                "the " + c.Key + " presence is not the id the script names");
            PushRecorder actor = null;
            if (c.TargetNoActor)
            {
                // 6605's guard needs an avatar the scene holds without a
                // physics actor, and the presence arrives with the module's
                // own: it goes through the pin's own helper, which takes the
                // null by the private setter (PushObjectTests.cs 72-73). The
                // actor is cleared before the position and the rotation, which
                // write the actor only when one is there
                // (ScenePresence.cs 829-839 and 970-979) and store `m_pos`
                // (842-843, while the presence is unseated) and `m_bodyRot`
                // (968, past the usable-rotation check at 965-966) either way
                // — the state an avatar inside its character-creation window
                // is in.
                PushSetAvatarActor(sp, null);
            }
            else
            {
                // The pin's Avatar() order (PushObjectTests.cs 88-98): the
                // actor through the private setter, the position through the
                // presence (which writes the actor), the rotation (which
                // validates, stores m_bodyRot and writes the actor's
                // orientation), and the actor's position last.
                actor = new PushRecorder { Position = c.TargetPos };
                PushSetAvatarActor(sp, actor);
            }
            sp.AbsolutePosition = c.TargetPos;
            sp.Rotation = c.TargetRot;
            if (actor is not null)
            {
                actor.Position = c.TargetPos;
            }
            if (c.TargetGod)
            {
                sp.IsViewerUIGod = true;
            }
            setup.TargetAvatar = sp;
            setup.TargetActor = actor;
        }
        else if (c.TargetKind == "prim")
        {
            var part = new SceneObjectPart(hostOwner, PrimitiveBaseShape.Default, Vector3.Zero, c.TargetRot, Vector3.Zero)
            {
                Name = "Target",
                UUID = new UUID(c.TargetUuid),
                Scale = Vector3.One,
            };
            if (c.TargetPhantom)
            {
                // Before the add, as the host's: the phantom holds no actor,
                // and its stored position and built rotation are what the body
                // reads — including the attachment's own turn in ApplyImpulse.
                part.Flags = PrimFlags.Phantom;
            }
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = c.TargetPos;
            Require(h.Scene.GetSceneObjectPart(part.UUID) != null,
                "the scene does not resolve the " + c.Key + " target");
            PushRecorder actor = null;
            if (!c.TargetPhantom && !c.TargetAttachment)
            {
                actor = new PushRecorder { Position = c.TargetPos, Orientation = c.TargetRot };
                part.PhysActor = actor;
            }
            setup.TargetPart = part;
            setup.TargetGroup = group;
            setup.TargetPrimActor = actor;
        }

        if (c.WearerUuid is not null)
        {
            var wearer = SceneHelpers.AddScenePresence(h.Scene, new UUID(c.WearerUuid));
            var wearerActor = new PushRecorder { Position = c.TargetPos };
            PushSetAvatarActor(wearer, wearerActor);
            wearer.AbsolutePosition = c.TargetPos;
            setup.Wearer = wearer;
            setup.WearerActor = wearerActor;
        }

        if (c.HostAttachment)
        {
            Require(host.PhysActor is null,
                "the " + c.Key + " phantom attachment host holds an actor");
            hostGroup.AttachedAvatar = new UUID(c.HostWorn);
            hostGroup.IsAttachment = true;
            ScenePresence wornSp = null;
            if (setup.TargetAvatar is not null && setup.TargetAvatar.UUID == hostGroup.AttachedAvatar)
            {
                wornSp = setup.TargetAvatar;
            }
            else if (setup.Wearer is not null && setup.Wearer.UUID == hostGroup.AttachedAvatar)
            {
                wornSp = setup.Wearer;
            }
            if (wornSp is null)
            {
                // The pin's attachment-does-not-push-another-avatar case
                // (238-253): the worn id names no presence, and the body's
                // wearer lookup finds nothing.
                Require(h.Scene.GetScenePresence(hostGroup.AttachedAvatar) is null,
                    "the " + c.Key + " worn id resolves to a presence");
            }
            else
            {
                wornSp.AddAttachment(hostGroup);
                Require(wornSp.GetAttachmentsCount() == 1,
                    "the " + c.Key + " wearer does not hold the attachment");
            }
        }

        if (c.TargetAttachment)
        {
            Require(setup.Wearer is not null, "the " + c.Key + " attachment target has no wearer");
            Require(setup.TargetPrimActor is null,
                "the " + c.Key + " attachment target holds an actor");
            setup.TargetGroup.AttachedAvatar = new UUID(c.TargetWorn);
            setup.TargetGroup.IsAttachment = true;
            setup.Wearer.AddAttachment(setup.TargetGroup);
            Require(setup.Wearer.GetAttachmentsCount() == 1,
                "the " + c.Key + " wearer does not hold the attachment");
        }
        return setup;
    }

    /// <summary>
    /// The case's land, region and estate state, set explicitly for every case
    /// — sections share one harness, and a case must not read the previous
    /// case's land. The land channel stands up after the entities, as the pin's
    /// tests stand their StripLand up after the prim and before the push.
    /// </summary>
    private static void PushSetupLand(SchedulerHarness h, PushCase c)
    {
        h.Scene.LandChannel = c.LandOwner is null
            ? new PushLandChannel(h.Scene, null, 0)
            : new PushLandChannel(h.Scene, new UUID(c.LandOwner), c.LandFlags);
        h.Scene.RegionInfo.RegionSettings.RestrictPushing = c.RegionRestrict;
        var estate = h.Scene.RegionInfo.EstateSettings;
        estate.EstateOwner = c.EstateOwner is null ? UUID.Zero : new UUID(c.EstateOwner);
        estate.EstateManagers = c.EstateManagers is null
            ? Array.Empty<UUID>()
            : c.EstateManagers.Select(s => new UUID(s)).ToArray();
    }

    /// <summary>
    /// The case's preconditions, required before the script runs: the
    /// actor-less avatar, the phantom holding no actor, the absent id, and the
    /// land, region and estate read-backs — every state the permission branch
    /// reads is the state the recording will name.
    /// </summary>
    private static void PushRequireCase(SchedulerHarness h, PushCase c, PushSetup setup)
    {
        if (c.TargetNoActor)
        {
            Require(setup.TargetAvatar is not null && setup.TargetAvatar.PhysicsActor is null,
                "the " + c.Key + " avatar is not actor-less");
        }
        if (c.TargetPhantom)
        {
            Require(setup.TargetPart is not null && setup.TargetPart.PhysActor is null
                    && (setup.TargetPart.Flags & PrimFlags.Phantom) != 0,
                "the " + c.Key + " target is not a phantom holding no actor");
        }
        if (c.TargetKind == "none")
        {
            Require(h.Scene.GetScenePresence(new UUID(c.TargetUuid)) is null
                    && h.Scene.GetSceneObjectPart(new UUID(c.TargetUuid)) is null,
                "the " + c.Key + " target id resolves to something in the scene");
        }
        var land = h.Scene.LandChannel.GetLandObject(c.TargetPos.X, c.TargetPos.Y);
        if (c.LandOwner is null)
        {
            Require(land is null, "the " + c.Key + " no-land channel answered a parcel");
        }
        else
        {
            Require(land is not null
                    && land.LandData.OwnerID == new UUID(c.LandOwner)
                    && land.LandData.Flags == c.LandFlags,
                "the " + c.Key + " land does not read back as written");
        }
        Require(h.Scene.RegionInfo.RegionSettings.RestrictPushing == c.RegionRestrict,
            "the " + c.Key + " region restriction does not read back");
        var estate = h.Scene.RegionInfo.EstateSettings;
        Require(estate.EstateOwner == (c.EstateOwner is null ? UUID.Zero : new UUID(c.EstateOwner)),
            "the " + c.Key + " estate owner does not read back");
        Require(estate.EstateManagers.SequenceEqual(c.EstateManagers is null
                ? Array.Empty<UUID>()
                : c.EstateManagers.Select(s => new UUID(s))),
            "the " + c.Key + " estate managers do not read back");
    }

    // ── The case's lines ──────────────────────────────────────────────────────

    private static void PushWriteCase(
        StringBuilder sb, SchedulerHarness h, PushCase c, PushSetup setup, string script, EventTap tap, UUID item)
    {
        Line(sb, "case " + c.Key);
        var host = setup.HostPart;
        Line(sb, "host " + host.UUID
            + " pos " + PushVecHex(host.AbsolutePosition)
            + " rot " + PushQuatHex(host.RotationOffset)
            + " owner " + host.OwnerID
            + " actor " + PushActorText(setup.HostActor)
            + " attachment " + (c.HostAttachment ? 1 : 0)
            + " worn " + (c.HostWorn ?? PushZero));
        if (c.TargetKind == "avatar")
        {
            var sp = setup.TargetAvatar;
            Line(sb, "target avatar " + sp.UUID
                + " pos " + PushVecHex(sp.AbsolutePosition)
                + " rot " + PushQuatHex(sp.Rotation)
                + " actor " + PushActorText(sp.PhysicsActor)
                + " god " + (sp.IsViewerUIGod ? 1 : 0));
        }
        else if (c.TargetKind == "prim")
        {
            var part = setup.TargetPart;
            Line(sb, "target prim " + part.UUID
                + " pos " + PushVecHex(part.AbsolutePosition)
                + " rot " + PushQuatHex(part.RotationOffset)
                + " actor " + PushActorText(setup.TargetPrimActor)
                + " attachment " + (c.TargetAttachment ? 1 : 0)
                + " worn " + (c.TargetWorn ?? PushZero)
                + " phantom " + (c.TargetPhantom ? 1 : 0));
        }
        else
        {
            Line(sb, "target none");
        }
        if (setup.Wearer is not null)
        {
            Line(sb, "avatar " + setup.Wearer.UUID
                + " pos " + PushVecHex(setup.Wearer.AbsolutePosition)
                + " rot " + PushQuatHex(setup.Wearer.Rotation)
                + " actor " + PushActorText(setup.WearerActor));
        }
        if (c.LandOwner is null)
        {
            Line(sb, "land none");
        }
        else
        {
            Line(sb, "land owner " + new UUID(c.LandOwner) + " flags " + c.LandFlags.ToString("x8"));
        }
        Line(sb, "region-restrict " + (c.RegionRestrict ? 1 : 0));
        var estate = h.Scene.RegionInfo.EstateSettings;
        Line(sb, "estate owner " + estate.EstateOwner + " managers " + estate.EstateManagers.Length
            + (estate.EstateManagers.Length == 0 ? "" : " " + string.Join(' ', estate.EstateManagers)));
        Line(sb, "call " + c.TargetUuid
            + " impulse " + PushVecHex(c.Impulse)
            + " ang " + PushVecHex(c.Ang)
            + " local " + c.Local);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        WritePushSaid(sb, h, c.Key);
        WritePushForces(sb, c, setup.Capture);
        Line(sb, "queue " + tap.Queue().Count);
        Line(sb, "run-state " + h.RunStateOf(item));
    }

    /// <summary>The one line the case's script said, on channel 0, as hex.</summary>
    private static void WritePushSaid(StringBuilder sb, SchedulerHarness h, string key)
    {
        var mine = h.SaidOn.Where(s => s.Message == key).ToArray();
        if (mine.Length != 1)
            throw new InvalidOperationException($"the {key} script said {mine.Length} marker lines, not 1");
        foreach (var (channel, message) in mine)
        {
            if (channel != 0)
                throw new InvalidOperationException("the " + key + " script said on channel " + channel);
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    private static void WritePushForces(StringBuilder sb, PushCase c, PushRecorder capture)
    {
        if (capture is null)
        {
            // No actor exists to receive a force: the case's preconditions
            // were required before the script ran.
            Line(sb, "forces 0");
            Line(sb, "angular 0");
            return;
        }
        Vector3[] forces;
        Vector3[] angular;
        lock (capture.Forces) forces = capture.Forces.ToArray();
        lock (capture.AngularForces) angular = capture.AngularForces.ToArray();
        Require(angular.Length == 0,
            "the " + c.Key + " capture recorded " + angular.Length
            + " angular forces; the body never calls AddAngularForce");
        Line(sb, "forces " + forces.Length);
        foreach (var force in forces)
        {
            Line(sb, "force " + PushVecHex(force));
        }
        Line(sb, "angular 0");
    }

    // ── The recorder and the land channel ─────────────────────────────────────

    // The pin's Recorder (PushObjectTests.cs 56-70), copied verbatim but for
    // the name: it keeps the position and rotation it is given, because a part
    // or an avatar with a physics actor reads its own from the actor. The
    // pushforce bool the calls pass is not recorded — the target kind on the
    // case's lines says which call carried it (the avatar's 6687 and the
    // wearer's 6300 pass true, a prim root's 3633-3640 passes false). The
    // class is BSD-3-Clause code from the pin's test suite, one of the two
    // copies this set makes of it — `PushSetAvatarActor` further down is the
    // same test's one-line `SetAvatarActor` (72-73), copied verbatim but for
    // the name — and this file carries its notice:
    //
    //   Copyright (c) 2026 Legion Builds
    //   Copyright (c) Contributors, http://opensimulator.org/
    //   See CONTRIBUTORS.TXT for a full list of copyright holders.
    //
    //   Redistribution and use in source and binary forms, with or without
    //   modification, are permitted provided that the following conditions are met:
    //       * Redistributions of source code must retain the above copyright
    //         notice, this list of conditions and the following disclaimer.
    //       * Redistributions in binary form must reproduce the above copyright
    //         notice, this list of conditions and the following disclaimer in the
    //         documentation and/or other materials provided with the distribution.
    //       * Neither the name of the OpenSimulator Project nor the
    //         names of its contributors may be used to endorse or promote products
    //         derived from this software without specific prior written permission.
    //
    //   THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
    //   EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
    //   WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
    //   DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
    //   DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
    //   (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
    //   LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
    //   ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
    //   (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
    //   SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
    private sealed class PushRecorder : NullPhysicsActor
    {
        public readonly List<Vector3> Forces = new(), AngularForces = new();
        private Vector3 m_position;
        private Quaternion m_orientation = Quaternion.Identity;
        public override bool IsPhysical { get => true; set { } }
        public override Vector3 Position { get => m_position; set => m_position = value; }
        public override Quaternion Orientation { get => m_orientation; set => m_orientation = value; }
        public override void AddForce(Vector3 force, bool pushforce) { lock (Forces) Forces.Add(force); }
        public override void AddAngularForce(Vector3 force, bool pushforce) { lock (AngularForces) AngularForces.Add(force); }
    }

    /// <summary>
    /// The push recording's land channel: one parcel over the whole region
    /// with the owner and flags the case names, or no parcel at all where the
    /// case restricts or allows with no land — the pin's whole-region StripLand
    /// (PushObjectTests.cs 174-183) and its TwoParcels' null-land mode (290).
    /// Every other member delegates to the harness's TestLandChannel, copied
    /// verbatim from the agent-info set's channel (AgentInfo.cs 377-404), so
    /// the scene's own land reads stay inert.
    /// </summary>
    private sealed class PushLandChannel : ILandChannel
    {
        private readonly TestLandChannel _inner;
        private readonly UUID? _owner;
        private readonly ILandObject _parcel;

        public PushLandChannel(Scene scene, UUID? owner, uint flags)
        {
            _inner = new TestLandChannel(scene);
            _owner = owner;
            _parcel = owner is null ? null : new LandObject(owner.Value, false, scene);
            if (_parcel is not null)
            {
                _parcel.LandData.Flags = flags;
            }
        }

        private ILandObject At(float x, float y)
            => _owner is null || !float.IsFinite(x) || !float.IsFinite(y) ? null : _parcel;

        public float BanLineSafeHeight => _inner.BanLineSafeHeight;
        public List<ILandObject> AllParcels() => _inner.AllParcels();
        public ILandObject GetLandObject(int x, int y) => At(x, y);
        public ILandObject GetLandObject(float x, float y) => At(x, y);
        public ILandObject GetLandObjectClippedXY(float x, float y) => _inner.GetLandObjectClippedXY(x, y);
        public ILandObject GetLandObject(Vector3 position) => At(position.X, position.Y);
        public List<ILandObject> ParcelsNearPoint(Vector3 position) => _inner.ParcelsNearPoint(position);
        public ILandObject GetLandObject(int localID) => _inner.GetLandObject(localID);
        public ILandObject GetLandObject(UUID GlobalID) => _inner.GetLandObject(GlobalID);
        public void Clear(bool setupDefaultParcel) => _inner.Clear(setupDefaultParcel);
        public bool IsForcefulBansAllowed() => _inner.IsForcefulBansAllowed();
        public void UpdateLandObject(int localID, LandData data) => _inner.UpdateLandObject(localID, data);
        public void SendParcelsOverlay(IClientAPI client) => _inner.SendParcelsOverlay(client);
        public void ReturnObjectsInParcel(int localID, uint returnType, UUID[] agentIDs, UUID[] taskIDs, IClientAPI remoteClient)
            => _inner.ReturnObjectsInParcel(localID, returnType, agentIDs, taskIDs, remoteClient);
        public void setParcelObjectMaxOverride(overrideParcelMaxPrimCountDelegate overrideDel)
            => _inner.setParcelObjectMaxOverride(overrideDel);
        public void setSimulatorObjectMaxOverride(overrideSimulatorMaxPrimCountDelegate overrideDel)
            => _inner.setSimulatorObjectMaxOverride(overrideDel);
        public void SetParcelOtherCleanTime(IClientAPI remoteClient, int localID, int otherCleanTime)
            => _inner.SetParcelOtherCleanTime(remoteClient, localID, otherCleanTime);
        public void Join(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id)
            => _inner.Join(start_x, start_y, end_x, end_y, attempting_user_id);
        public void Subdivide(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id)
            => _inner.Subdivide(start_x, start_y, end_x, end_y, attempting_user_id);
        public void sendClientInitialLandInfo(IClientAPI remoteClient, bool overlay)
            => _inner.sendClientInitialLandInfo(remoteClient, overlay);
        public void ClearAllEnvironments() => _inner.ClearAllEnvironments();
    }

    // ── The readers ───────────────────────────────────────────────────────────

    /// <summary>
    /// The actor as the recording's actor lines carry it: the runtime type's
    /// name — the recorder's on every part an actor can hold — or `none`.
    /// </summary>
    private static string PushActorText(PhysicsActor actor)
        => actor is null ? "none" : actor.GetType().Name;

    /// <summary>
    /// The avatar's actor through the property's private setter
    /// (ScenePresence.cs 571, private set at 577, 130-139's sibling). The body
    /// is the pin's own `SetAvatarActor` (PushObjectTests.cs 72-73) copied
    /// verbatim but for the name — BSD-3-Clause code, under the notice above
    /// `PushRecorder`.
    /// </summary>
    private static void PushSetAvatarActor(ScenePresence sp, PhysicsActor pa)
        => typeof(ScenePresence).GetProperty("PhysicsActor")!.GetSetMethod(true)!.Invoke(sp, new object[] { pa });

    /// <summary>One float as its exact bits: four little-endian bytes, lowercase hex.</summary>
    private static string PushFloatHex(float f)
        => Convert.ToHexString(BitConverter.GetBytes(f)).ToLowerInvariant();

    private static string PushVecHex(Vector3 v)
        => string.Join(' ', new[] { v.X, v.Y, v.Z }.Select(PushFloatHex));

    private static string PushQuatHex(Quaternion q)
        => string.Join(' ', new[] { q.X, q.Y, q.Z, q.W }.Select(PushFloatHex));
}