// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Calls pinned JoltScene.DispatchContacts (JoltScene.cs 3253-3416) and the
// collision sound gate (SceneObjectPart.cs 3036-3062). Prim actors are
// uninitialized and carry no body the backend created. IsBodyAwake is the
// only backend call. No LSL script is started and no script engine is
// subscribed, which is what the manifest's `scripts not_called` line still
// says: Q932's case subscribes three EventManager C# delegates, and those
// are not script events.
//
// Q611 (P5.72a) adds the `collision-sound` case: the pinned
// PhysicsCollision -> CollisionSounds.PartCollisionSound -> SendCollisionSound
// chain run per probe with a recording ISoundModule, so the sound id the
// material pair selects, the volume scaling and clamp, the 200 ms part window
// and the 300/200 ms group windows are recorded as the pin's own arguments to
// TriggerCollisionSound. The two sound tables are read off the compiled
// CollisionSounds. The three cited files carry the cited regions byte-identical
// between Pin9 and Pin10 (docs/found/Q611.md), so this recording is the pin's
// code at either revision.
//
// Q144 (P3.18b) adds the delivery block at JoltScene.cs 3325-3362: the struck
// part on each side is the report's child user data, the other side is named by
// its body (the root of a physical linkset), and a volume detector's contacts
// go to the detector alone (3327-3339). The three cases `linkset-hit`,
// `linkset-hit-both` and `sensor-linkset` carry a child id that differs from its
// body id, which no earlier case does: every pair before them reports a part as
// its own body, so neither column was observable. The three detector cases
// `sensor-detector-a`, `sensor-detector-b` and `sensor-both` put the detector on
// one side, the other and both, each on the pair `1 1 2 2` whose child and body
// ids agree, so a gate read off the wrong side is recorded as a different set
// without the naming rule changing under it. `sensor-release` carries the same
// rule across three heartbeats, at 20, 20.5 and 21.
// `sensor-linkset` resolves the detector flag the way the dispatcher reads it:
// IsVolumeDetectPart is (_linkRoot ?? this)._isVolumeDetect (JoltPrim.cs 2271),
// so the case wires a welded child's _linkRoot at a root that carries the flag
// while the child's own field stays false, and the recorded actor column is the
// resolved value read back off the prim. The oracle refuses to write that line
// when the resolution did not happen.
//
// Q932 (P4.20d3d) adds the `collision-raise` case: PhysicsCollision's three
// object events (SceneObjectPart.cs 3098-3111), its empty update's end raise
// (2992-3008) and the started and ended lists they read (3050-3053, 3060-3064
// and 3091-3096), run per probe against a recording sink subscribed to the
// three EventManager delegates the pin notifies. The mask each probe runs under
// is recorded as the two ScriptEvents values 2990 unions, and the sink records
// the local id notified and the ColliderArgs it built, so the recording says
// which of the three fired, for whom, and over which list.

using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Backend;
using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.JoltConfigOracle;

static class CollisionOracle
{
    internal static string Capture()
    {
        var text = new StringBuilder();
        text.Append("format 1\n");
        text.Append("method DispatchContacts\n");
        text.Append("source JoltScene.cs 3253-3416\n");
        text.Append("tracker CollisionFrameTracker.cs 45-212\n");
        text.Append("asleep JoltScene.cs 3541-3549\n");
        text.Append("source_detect JoltScene.cs 3325-3362\n");
        text.Append("detector JoltScene.cs 3431-3432 JoltPrim.cs 2225 2271\n");
        text.Append("sound SceneObjectPart.cs 3036-3062\n");
        text.Append("sound_play CollisionSounds.cs 170-179\n");
        text.Append("sound_play CollisionSounds.cs 219-228\n");
        text.Append("header CollisionFrameTracker.cs 1-6\n");
        text.Append("header_sound SceneObjectPart.cs 1-26\n");
        // Q152 (P3.18c). The avatar block of DispatchContacts, the threshold it
        // reads, the frame map it resolves through, the plane the scene builds
        // from what it delivered, the protected-avatar branch that runs before
        // the damage walk, and the top-collider query.
        text.Append("source_avatar JoltScene.cs 3351-3362\n");
        text.Append("feet JoltScene.cs 3424 3353 3361\n");
        text.Append("frame_avatars JoltScene.cs 3285-3293\n");
        text.Append("avatar_gate JoltScene.cs 3385-3407\n");
        text.Append("avatar_report JoltPhysicsBackend.cs 3195-3216 3718-3739\n");
        text.Append("contact_point PhysicsActor.cs 73-98 137-155\n");
        text.Append("plane ScenePresence.cs 5708-5733\n");
        text.Append("protected ScenePresence.cs 5738-5739\n");
        text.Append("damage_walk ScenePresence.cs 5744-5786\n");
        text.Append("topcolliders JoltScene.cs 3705-3718 CollisionFrameTracker.cs 123-130\n");
        text.Append("native not_called\n");
        text.Append("scripts not_called\n");
        text.Append("min_repeat ").Append(DoubleBits(MinRepeat())).Append('\n');
        text.Append("threshold_float ").Append(FloatBits(0.2f)).Append('\n');
        text.Append("contact_cap ").Append(ContactCap().ToString(CultureInfo.InvariantCulture)).Append('\n');

        Actor[] both = { Actor.Make(1, true, true, true), Actor.Make(2, true, true, true) };
        Run(text, "substep-merge", new[]
        {
            Frame.Make(0, true, false, both, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.5f),
                PersistPair(1, 2, 4f, 5f, 6f, 0f, 1f, 0f, 1.5f)),
        });
        Run(text, "substep-keep", new[]
        {
            Frame.Make(0, false, false, both, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.5f),
                PersistPair(1, 2, 4f, 5f, 6f, 0f, 1f, 0f, 1.5f)),
        });
        Run(text, "end-ignored", new[]
        {
            Frame.Make(0, false, false, both, Contact.Make(ContactPhase.End, 1, 1, 2, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.5f)),
        });

        Actor[] one = { Actor.Make(1, true, true, true) };
        Run(text, "held-terrain", new[]
        {
            Frame.Make(5, false, false, one, Ground(1, -0.4f)),
            Frame.Make(5.01, false, false, new[] { Actor.Make(1, true, true, false) }),
        });
        Run(text, "awake-ground-ends", new[]
        {
            Frame.Make(5, false, false, one, Ground(1, -0.4f)),
            Frame.Make(5.01, false, false, one),
        });
        Run(text, "static-ground-ends", new[]
        {
            Frame.Make(5, false, false, new[] { Actor.Make(1, true, false, true) }, Ground(1, -0.4f)),
            Frame.Make(5.01, false, false, new[] { Actor.Make(1, true, false, false) }),
        });

        Actor[] pairAwake = { Actor.Make(4, true, true, true), Actor.Make(5, true, true, true) };
        Run(text, "sleeping-pair", new[]
        {
            Frame.Make(8, false, false, pairAwake, PersistPair(4, 5, 1f, 2f, 3f, 0f, 0f, 1f, 0.25f)),
            Frame.Make(8.01, false, false, new[] { Actor.Make(4, true, true, false), Actor.Make(5, true, true, false) }),
        });
        Run(text, "waking-pair", new[]
        {
            Frame.Make(8, false, false, pairAwake, PersistPair(4, 5, 1f, 2f, 3f, 0f, 0f, 1f, 0.25f)),
            Frame.Make(8.01, false, false, new[] { Actor.Make(4, true, true, true), Actor.Make(5, true, true, false) }),
        });

        Actor[] five =
        {
            Actor.Make(1, true, true, true), Actor.Make(2, true, true, true), Actor.Make(3, true, true, true),
            Actor.Make(4, true, true, true), Actor.Make(5, true, true, true),
        };
        Run(text, "overflow-partial", new[]
        {
            Frame.Make(30, false, false, five,
                PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.3f),
                PersistPair(1, 3, 2f, 0f, 0f, 0f, 0f, 1f, 0.4f),
                PersistPair(4, 5, 3f, 0f, 0f, 0f, 0f, 1f, 0.6f)),
            Frame.Make(30.01, false, true, five, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.3f)),
        });

        double origin = 100;
        double inside = origin + (0.13 - 1e-9) - 1e-12;
        double edge = origin + (0.13 - 1e-9);
        double changed = edge + 1e-6;
        Actor[] trio = { Actor.Make(1, true, true, true), Actor.Make(2, true, true, true), Actor.Make(3, true, true, true) };
        Run(text, "repeat-window", new[]
        {
            Frame.Make(origin, false, false, trio, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.7f)),
            Frame.Make(inside, false, false, trio, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.7f)),
            Frame.Make(edge, false, false, trio, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.7f)),
            Frame.Make(changed, false, false, trio, PersistPair(1, 3, 1f, 0f, 0f, 0f, 0f, 1f, 0.7f)),
        });

        Run(text, "score-unsubscribed", new[]
        {
            Frame.Make(0, false, false, new[] { Actor.Make(1, true, true, true), Actor.Make(2, false, true, true) },
                PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.4f)),
        });

        Actor[] phase =
        {
            Actor.Make(1, true, true, true), Actor.Make(2, true, true, true), Actor.Make(3, true, true, true),
        };
        Run(text, "phase-order", new[]
        {
            Frame.Make(0, false, false, phase, PersistPair(1, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.5f)),
            Frame.Make(1, false, false, phase, PersistPair(2, 3, 2f, 0f, 0f, 0f, 0f, 1f, 0.6f)),
        });

        // Q144 (P3.18b): the struck part on each side is the report's child user
        // data and the other side is named by its body. A physical linkset
        // reports its struck child (link 3) with the root's LocalID as the body
        // user data (ResolveStruckPart, JoltPhysicsBackend.cs 1599-1604), so
        // link 3 is the part delivered to and the root is the collider named on
        // it. Every pair before this point reports a part as its own body, so
        // neither column is observable there.
        Actor[] linkset =
        {
            Actor.Make(1, true, true, true),
            Actor.Make(3, true, true, true),
            Actor.Make(5, true, true, true),
        };
        Run(text, "linkset-hit", new[]
        {
            Frame.Make(0, false, false, linkset,
                Contact.Make(ContactPhase.Persist, 3, 1, 5, 5, 1f, 2f, 3f, 0f, 0f, 1f, 0.5f)),
        });

        Actor[] twoLinksets =
        {
            Actor.Make(1, true, true, true),
            Actor.Make(3, true, true, true),
            Actor.Make(6, true, true, true),
            Actor.Make(7, true, true, true),
        };
        Run(text, "linkset-hit-both", new[]
        {
            Frame.Make(0, false, false, twoLinksets,
                Contact.Make(ContactPhase.Persist, 3, 1, 7, 6, 1f, 2f, 3f, 0f, 0f, 1f, 0.75f)),
        });

        // A volume detector's contacts go to the detector alone: what passes
        // through it is not told (JoltScene.cs 3322-3339). Each case puts the
        // detector on one side only, so a gate read off the wrong side is
        // recorded as a different set, and both detectors leave nobody told
        // while still scoring both struck parts.
        Actor[] detectorOnA = { Actor.Make(1, true, true, true, true), Actor.Make(2, true, true, true) };
        Run(text, "sensor-detector-a", new[]
        {
            Frame.Make(0, false, false, detectorOnA,
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 2f, 3f, 0f, 0f, 1f, 0.4f)),
        });
        Actor[] detectorOnB = { Actor.Make(1, true, true, true), Actor.Make(2, true, true, true, true) };
        Run(text, "sensor-detector-b", new[]
        {
            Frame.Make(0, false, false, detectorOnB,
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 2f, 3f, 0f, 0f, 1f, 0.4f)),
        });
        Actor[] bothDetectors =
        {
            Actor.Make(1, true, true, true, true),
            Actor.Make(2, true, true, true, true),
        };
        Run(text, "sensor-both", new[]
        {
            Frame.Make(0, false, false, bothDetectors,
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 2f, 3f, 0f, 0f, 1f, 0.4f)),
        });

        // The part the detector passed through is never in the tracker, so it
        // gets no empty update when the pair separates: the detector's set is
        // held across the second heartbeat and only it ends on the third.
        Actor[] held = { Actor.Make(1, true, true, true, true), Actor.Make(2, true, true, true) };
        Run(text, "sensor-release", new[]
        {
            Frame.Make(20, false, false, held,
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 2f, 3f, 0f, 0f, 1f, 0.3f)),
            Frame.Make(20.5, false, false, held,
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 2f, 3f, 0f, 0f, 1f, 0.3f)),
            Frame.Make(21, false, false, held),
        });

        // The flag the dispatcher reads is IsVolumeDetectPart, which for a
        // welded child is its root's (JoltPrim.cs 2271). The child's own field
        // stays false and the root carries it, so the recorded column can only
        // have come through _linkRoot; WireLinkRoots refuses the case otherwise.
        Actor[] linksetSensor =
        {
            Actor.Make(1, false, true, true, true),
            Actor.Make(3, true, true, true, false, 1),
            Actor.Make(5, true, true, true),
        };
        Run(text, "sensor-linkset", new[]
        {
            Frame.Make(0, false, false, linksetSensor,
                Contact.Make(ContactPhase.Persist, 3, 1, 5, 5, 1f, 2f, 3f, 0f, 0f, 1f, 0.6f)),
        });

        text.Append(AvatarText());
        text.Append(TopColliderText());
        text.Append(SoundText());
        text.Append(CollisionSoundText());
        text.Append(AvatarCollisionSoundText());
        text.Append(CollisionRaiseText());
        return text.ToString();
    }

    // ---- Q152 (P3.18c): avatar feet and avatar pairs ----
    //
    // The report shapes are the backend's, not invented. PushCharacterBodyContact
    // (JoltPhysicsBackend.cs 3195-3216) reports an avatar-vs-body contact with
    // the avatar as side A and BodyId.Invalid - "the avatar is not a rigid
    // body" - UserDataA and ChildUserDataA both carrying the avatar id because
    // an avatar has no sub-shapes, side B as the touched body, and UserDataB 0
    // for terrain. PushCharacterCharacterContact (3718-3739) reports
    // avatar-vs-avatar with both sides body-less. The normal points from the
    // character into the body on both, which is the direction JoltScene.cs
    // 3344-3346 says ScenePresence turns over.

    /// An avatar touching a body: side A is the avatar with no body, side B the
    /// touched one, and `body` is the UserDataB the avatar names (0 is land).
    static Contact AvatarBody(uint avatar, uint body, uint struck, float px, float py, float pz,
        float nx, float ny, float nz, float speed)
        => Contact.Make(ContactPhase.Persist, avatar, avatar, struck, body, px, py, pz, nx, ny, nz,
            speed, bodyA: false, bodyB: true);

    /// Two avatars meeting: neither side has a body, and each side's UserData is
    /// its own LocalID.
    static Contact AvatarAvatar(uint a, uint b, float px, float py, float pz,
        float nx, float ny, float nz, float speed)
        => Contact.Make(ContactPhase.Persist, a, a, b, b, px, py, pz, nx, ny, nz, speed,
            bodyA: false, bodyB: false);

    static Actor Avatar(uint id, bool subscribed = true)
        => Actor.Make(id, subscribed, false, true, avatar: true);

    static Actor Prim(uint id)
        => Actor.Make(id, true, true, true);

    static string AvatarText()
    {
        var text = new StringBuilder();

        // Two recipients, and the reversed normal. JoltScene.cs 3351-3353 tells
        // the avatar named on side A, naming land 0 and an object by its root;
        // 3355-3362 tells the *other* avatar the same contact with the normal
        // turned over, because the engine reports it in only one character's
        // update and the first to update may have moved away. Avatar 1 sees the
        // contact pointing down, so it is at the feet and its plane is the
        // reversed normal dotted with the point. Avatar 2 sees the same contact
        // from the other side, normal (0,0,1), which is not the feet, so its set
        // is non-empty and its plane is still unit W (ScenePresence.cs
        // 5731-5732). Both are told: that is the pair.
        Run(text, "avatar-pair", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Avatar(2) },
                AvatarAvatar(1, 2, 1f, 2f, 3f, 0f, 0f, -1f, 0.5f)),
        });

        // The same contact when only one of the two resolves. _frameAvatars
        // holds subscribed characters only (JoltScene.cs 3287-3292), and the
        // pair branch at 3359 asks for both ids in it, so an unsubscribed avatar
        // is told nothing and the subscribed one is still told on side A. A
        // recording that dropped the both-sides test would name a second
        // recipient here.
        Run(text, "avatar-pair-one-sided", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Avatar(2, subscribed: false) },
                AvatarAvatar(1, 2, 1f, 2f, 3f, 0f, 0f, -1f, 0.5f)),
        });

        // The feet threshold, strictly. JoltScene.cs 3424 names
        // AvatarFeetNormalZ = 0.5 and 3353 tests `c.Normal.Z <
        // -AvatarFeetNormalZ`, so -0.49 is not the feet, exactly -0.5 is not
        // either, and only -0.51 is. The three contacts name three colliders, so
        // none merges. What binds the threshold here is the recorded feet bit,
        // not the plane: a <= reading, or 0.49, adds the Z 9 contact as a second
        // qualifying one and the lowest qualifying Z is 8 either way, so the
        // plane does not move. Measured with the Rust side read as <=: sent 3
        // and held 3 change from feet 0 to feet 1, and
        // `plane 1 80000000 80000000 3F028F5C 40828F5C` is unchanged.
        Run(text, "avatar-feet-threshold", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Prim(2), Prim(3), Prim(4) },
                AvatarBody(1, 2, 2, 1f, 0f, 10f, 0f, 0f, -0.49f, 0.1f),
                AvatarBody(1, 3, 3, 2f, 0f, 9f, 0f, 0f, -0.5f, 0.1f),
                AvatarBody(1, 4, 4, 3f, 0f, 8f, 0f, 0f, -0.51f, 0.1f)),
        });

        // Two qualifying points. ScenePresence.cs 5717-5724 keeps the contact
        // whose Position.Z is lowest against a running maximum that starts at
        // float.MaxValue on a strict `<`, so the selection reads the position and
        // not the normal, and the plane's W is that contact's own position
        // dotted with its own reversed normal (5729). The two are deliberately
        // crossed: the land contact is the lower and the flatter one, at Z 3
        // with a normal of -0.9, and the prim above the avatar's head is the
        // higher and the steeper one, at Z 10 with a normal of -1.0. A reading
        // that selected on the normal would take the prim and record a different
        // plane; only the position gives the land.
        Run(text, "avatar-two-points", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Prim(2) },
                AvatarBody(1, 0, 0, 4f, 5f, 3f, 0f, 0f, -0.9f, 0.1f),
                AvatarBody(1, 2, 2, 6f, 7f, 10f, 0f, 0f, -1f, 0.1f)),
        });

        // Q842b2: the order a set is delivered in, and the descending case that
        // tells the two orders apart. The pin's
        // CollisionEventUpdate.m_objCollisionList is filled by AddCollider
        // (PhysicsActor.cs 137-155) through
        // CollectionsMarshal.GetValueRefOrAddDefault (139), which inserts on a
        // first report and keeps a repeat's place, and nothing removes an entry,
        // so it enumerates in first-reported order. Both doors append to the
        // list they store while walking that enumeration — ScenePresence.cs 7257
        // and 7281 at Pin9, 7267 and 7291 at Pin10, stored at 7355 and 7365;
        // SceneObjectPart.cs 3027 and 3050 at both, stored at 3127 — and
        // CreateColliderArgs (7153 at Pin9, 7163 at Pin10) fills an attachment's
        // detect entries in the stored order. The first two contacts are reported
        // 72 then 31, so the avatar's stored list is [72, 31] and detect index
        // zero is 72; a set delivered in id order would store [31, 72] and answer
        // index zero from 31. The third contact repeats 31 faster, which keeps
        // 31's place and takes its speed — AddCollider's own `ex` branch at
        // 140-152, penetration equal on both paths so the speed comparison is the
        // one that runs. The plane is not a D239 tie here and does not depend on
        // either order: 72's contact is the only one at Z 3, against two at Z 10,
        // so the lowest-Z walk names 72 whichever order it walks in.
        Run(text, "avatar-descending", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Prim(72), Prim(31) },
                AvatarBody(1, 72, 72, 1f, 0f, 3f, 0f, 0f, -1f, 0.1f),
                AvatarBody(1, 31, 31, 2f, 0f, 10f, 0f, 0f, -1f, 0.25f),
                AvatarBody(1, 31, 31, 3f, 0f, 10f, 0f, 0f, -1f, 0.75f)),
        });

        // The avatar's update goes every heartbeat, and this is the case that
        // shows it. JoltScene.cs 3385-3395 gives a part the collision event's
        // documented repeat rate through ShouldDeliverToPart and an avatar
        // ShouldDeliver alone, because the scene reads an avatar's update for
        // the collision plane under the feet and for impact damage, which
        // CollisionFrameTracker.cs 55-58 says "must not lag". The same contact
        // two heartbeats apart, 0.05 s inside the 0.13 s window and naming the
        // same collider: the prim is held back and the avatar is not. A
        // dispatcher that put both sides on one gate records no send for the
        // avatar in the second frame.
        Run(text, "avatar-repeat-window", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Prim(2) },
                AvatarBody(1, 2, 2, 1f, 0f, 1f, 0f, 0f, -1f, 0.1f)),
            Frame.Make(0.05, false, false,
                new[] { Avatar(1), Prim(2) },
                AvatarBody(1, 2, 2, 1f, 0f, 1f, 0f, 0f, -1f, 0.1f)),
        });

        // No eligible contact. A wall's normal is horizontal, so its Z is 0 and
        // 0 < -0.5 is false: the avatar's set names a collider and is not empty,
        // and the plane is unit W from 5731-5732 rather than from the empty-set
        // branch at 5708-5709. The second frame takes the contact away, and the
        // empty update an ended avatar gets is unit W from the other branch.
        Run(text, "avatar-no-feet", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Prim(2) },
                AvatarBody(1, 2, 2, 1f, 0f, 2f, 1f, 0f, 0f, 0.1f)),
            Frame.Make(1, false, false,
                new[] { Avatar(1), Prim(2) }),
        });

        // Land and root naming. An avatar names an object by its root, not by
        // the part it touched (JoltScene.cs 3347-3350: UserDataB is the body's
        // own id, as ubODE names every collider by its root), so an avatar
        // touching two parts of one linkset has ONE collision with it and
        // carries the harder strike - CollisionEventUpdate.AddCollider
        // (PhysicsActor.cs 137-155) keeps the faster relative speed and not the
        // later point, normal or position. The touched parts still name the
        // avatar back.
        Run(text, "avatar-root-naming", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1), Prim(5), Prim(6) },
                AvatarBody(1, 5, 6, 1f, 0f, 1f, 0f, 0f, -1f, 0.25f),
                AvatarBody(1, 5, 5, 2f, 0f, 2f, 0f, 0f, -1f, 0.75f)),
        });

        // An avatar the engine did not report is still an avatar. JoltScene.cs
        // 3370-3382 holds last frame's set only for a prim in _framePrims, and
        // StillTouchingAsleep (3538-3550) refuses a collider that is not one -
        // "An avatar, or a prim that has gone, ends it" - so a sleeping prim
        // resting on a sleeping character does NOT keep its contact, and both
        // get the empty update. A reading that let the character stand in for a
        // prim would hold the set and record no end.
        Run(text, "avatar-sleeps", new[]
        {
            Frame.Make(0, false, false,
                new[] { Actor.Make(1, true, false, false, avatar: true), Actor.Make(2, true, true, false) },
                AvatarBody(1, 2, 2, 1f, 0f, 1f, 0f, 0f, -1f, 0.1f)),
            Frame.Make(1, false, false,
                new[] { Actor.Make(1, true, false, false, avatar: true), Actor.Make(2, true, true, false) }),
        });

        // The protected-avatar branch runs before damage. ScenePresence.cs
        // 5738-5739 returns for a god or an invulnerable presence before the
        // walk at 5744-5786, and that walk is what deletes a damage-bearing
        // group (5765-5771). The plane is written at 5726-5733, before the
        // branch, so a protected avatar still carries one. The oracle refuses to
        // write the case when the struck part was deleted, which is what running
        // the walk first would do.
        Run(text, "avatar-protected", new[]
        {
            Frame.Make(0, false, false,
                new[] { Avatar(1) },
                AvatarBody(1, 7, 7, 1f, 0f, 2f, 0f, 0f, -1f, -10f)),
        }, new[] { StruckPart.Make(7, 0.5f) });

        // The control, and the reason the case above proves an ordering rather
        // than the absence of a walk: the same contact on a presence that is
        // neither protected runs the walk and deletes the group.
        Run(text, "avatar-unprotected", new[]
        {
            Frame.Make(0, false, false,
                new[] { Actor.Make(1, true, false, true, avatar: true, invulnerable: false) },
                AvatarBody(1, 7, 7, 1f, 0f, 2f, 0f, 0f, -1f, -10f)),
        }, new[] { StruckPart.Make(7, 0.5f) });

        // The other half of that branch, IsViewerUIGod (ScenePresence.cs 125).
        // A presence that is not invulnerable but is a UI god is protected the
        // same way, and the struck part survives.
        Run(text, "avatar-viewer-god", new[]
        {
            Frame.Make(0, false, false,
                new[] { Actor.Make(1, true, false, true, avatar: true, invulnerable: false, viewerGod: true) },
                AvatarBody(1, 7, 7, 1f, 0f, 2f, 0f, 0f, -1f, -10f)),
        }, new[] { StruckPart.Make(7, 0.5f) });

        return text.ToString();
    }

    // ---- Q152: top-collider ordering (JoltScene.cs 3705-3718) ----

    static string TopColliderText()
    {
        var text = new StringBuilder();

        // A tie. CollisionFrameTracker.TopColliders (CollisionFrameTracker.cs
        // 123-130) sorts highest first and GetTopColliders refills its
        // dictionary in that order, so the list is not id order: 1 and 4 both
        // score 2 and come before 2 and 3, which each score 1. Within a tie the
        // order is the one _prims enumerated, which is the order the case created
        // them, because four entries are under the sort's insertion-sort threshold.
        // Above it the pin's List.Sort is an introsort and D238 records why the
        // order is not reproduced here.
        Run(text, "topcollider-tie", new[]
        {
            Frame.Make(0, false, false,
                new[] { Prim(1), Prim(2), Prim(3), Prim(4) },
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.1f),
                Contact.Make(ContactPhase.Persist, 3, 3, 4, 4, 2f, 0f, 0f, 0f, 0f, 1f, 0.1f),
                Contact.Make(ContactPhase.Persist, 1, 1, 4, 4, 3f, 0f, 0f, 0f, 0f, 1f, 0.1f)),
        });

        // An overflow, and the partial set it leaves. JoltScene.cs 3401-3407
        // ends nobody on a frame whose contact buffer overflowed, and
        // 3409-3415 still publishes the scores it did see, so the top list names
        // a prim whose set the truncation left partial and that is still
        // reported. Frame 1 is a normal frame and scores 1 and 2; frame 2
        // overflows and carries only the report that names 1 and 3.
        Run(text, "topcollider-overflow", new[]
        {
            Frame.Make(0, false, false,
                new[] { Prim(1), Prim(2), Prim(3) },
                Contact.Make(ContactPhase.Persist, 1, 1, 2, 2, 1f, 0f, 0f, 0f, 0f, 1f, 0.1f)),
            Frame.Make(1, false, true,
                new[] { Prim(1), Prim(2), Prim(3) },
                Contact.Make(ContactPhase.Persist, 1, 1, 3, 3, 2f, 0f, 0f, 0f, 0f, 1f, 0.1f)),
        });

        // The cap is NOT recorded, and the omission is the finding.
        // GetTopColliders passes the literal 25 (JoltScene.cs 3716) and
        // TopColliders drops everything past it (CollisionFrameTracker.cs
        // 127-128), so a chain of twenty-seven prims cuts to twenty-five. But
        // TopColliders sorts with List.Sort, which above sixteen entries is an
        // introsort and not a stable sort, and the twenty-five kept prims all
        // score two. A probe run through this pin returned them in the order
        // 14, 23, 22, 21, 20, 19, 18, 17, 16, 15, 26, 24, 13, 11, 10, 9, 8, 7,
        // 6, 5, 4, 3, 2, 12, 25. That probe is not committed and no case here
        // builds twenty-seven prims, so the permutation is an observation and
        // not a recorded value; docs/found/Q152.md says so and gives the probe's
        // shape. It is .NET's partition order, not a rule the row or the pin
        // states, and Ferroan's stable sort does not and should not reproduce
        // it. Recording it would bind the fixture to one runtime's quicksort
        // pivots. topcollider-tie above carries the tie
        // where the list is four entries, under the threshold, where the sort is
        // an insertion sort and the order is the input order; the cap itself is
        // covered by top_colliders_sort_descending_and_stop_at_the_cap in
        // collision.rs, which asserts the count and the two ids out without
        // claiming an order among the tied. D238 in docs/DECISIONS.md records the
        // divergence as accepted, and docs/found/Q152.md the measurement and the
        // probe's shape.

        return text.ToString();
    }

    // JoltScene.cs 308 initializes _contactBufMax to 2048. AddRegion replaces it
    // from config or the backend ring. This records the value before that call.
    static int ContactCap()
    {
        var scene = new JoltScene();
        FieldInfo field = typeof(JoltScene).GetField("_contactBufMax", BindingFlags.Instance | BindingFlags.NonPublic);
        if (field == null)
            throw new InvalidOperationException("missing _contactBufMax");
        return (int)field.GetValue(scene);
    }

    static Contact Ground(uint prim, float speed)
        => Contact.Make(ContactPhase.Persist, prim, prim, 0, 0, 0f, 0f, 1f, 0f, 0f, 1f, speed);

    static Contact PersistPair(uint a, uint b, float px, float py, float pz, float nx, float ny, float nz, float speed)
        => Contact.Make(ContactPhase.Persist, a, a, b, b, px, py, pz, nx, ny, nz, speed);

    static void Run(StringBuilder text, string name, Frame[] frames)
        => Run(text, name, frames, Array.Empty<StruckPart>());

    static void Run(StringBuilder text, string name, Frame[] frames, StruckPart[] struck)
    {
        text.Append('\n').Append("case ").Append(name).Append('\n');
        var backend = new RecordingBackend();
        var scene = new JoltScene();
        IDictionary prims = Prims(scene);
        IDictionary avatars = Avatars(scene);
        var actors = new SortedDictionary<uint, object>();
        var described = new Dictionary<uint, Actor>();
        foreach (Frame frame in frames)
        {
            foreach (Actor actor in frame.Actors)
            {
                if (actors.ContainsKey(actor.Id))
                    continue;
                // Q152: an avatar actor is a JoltCharacter the scene holds in
                // _avatars, keyed by a backend handle. _frameAvatars is rebuilt
                // from it every frame by LocalID, and only for a subscribed
                // character (JoltScene.cs 3287-3292). DispatchContacts reads
                // nothing off the character but SubscribedEvents and
                // SendCollisionUpdate, so the handle value is never consulted
                // and the LocalID serves as the key. A prim actor stays a
                // JoltPrim in _prims, which is what _framePrims and
                // IsSubscribedPrim resolve through.
                object made = actor.Avatar
                    ? NewCharacter(backend, actor.Id)
                    : NewPrim(backend, actor.Id);
                if (actor.Avatar)
                {
                    avatars[actor.Id] = made;
                }
                else
                {
                    // Set at creation as well as per frame, so WireLinkRoots reads
                    // the flag the dispatcher will resolve before it wires anything.
                    Set(made, "_isVolumeDetect", actor.VolumeDetect);
                    prims[actor.Id] = made;
                }
                actors.Add(actor.Id, made);
                described.Add(actor.Id, actor);
            }
        }
        WireLinkRoots(actors, described);

        // Q152: the struck parts the damage walk looks up. A JoltScene is a
        // PhysicsScene region module and not a Scene, and PhysicsCollisionUpdate's
        // damage walk reads Scene.GetSceneObjectPart off the presence's own
        // m_scene (ScenePresence.cs 5770), so the parts are registered in a world
        // of their own, exactly as the sound probes register theirs, and kept so
        // the case can read IsDeleted back after the last frame. The two need not
        // be connected: the dispatch reads only the JoltScene and the presence
        // reads only this world.
        var world = new Scene(new OpenSim.Framework.RegionInfo());
        var groups = new SortedDictionary<uint, SceneObjectGroup>();
        IDictionary parts = Parts(world);
        foreach (StruckPart entry in struck)
        {
            var part = new SceneObjectPart();
            part.LocalId = entry.LocalId;
            part.Flags = PrimFlags.Physics;
            part.Damage = entry.Damage;
            var group = new SceneObjectGroup(part);
            Set(group, "m_scene", world);
            groups.Add(entry.LocalId, group);
            parts[entry.LocalId] = part;
        }

        var sends = new List<Sent>();
        var presences = new SortedDictionary<uint, ScenePresence>();
        var fired = new List<uint>();
        foreach (KeyValuePair<uint, object> kv in actors)
        {
            uint id = kv.Key;
            Actor actor = described[id];
            EventInfo collision = kv.Value.GetType().GetEvent("OnCollisionUpdate");
            if (collision == null)
                throw new InvalidOperationException("OnCollisionUpdate is missing");
            collision.AddEventHandler(kv.Value, new PhysicsActor.CollisionUpdate(args =>
            {
                sends.Add(Sent.Copy(id, actor.Avatar, (CollisionEventUpdate)args));
            }));
            if (!actor.Avatar)
                continue;
            // Q152: the collision plane is the scene's, not the dispatcher's, so
            // the recording reads it off a real ScenePresence wired to the
            // character's own collision event. PhysicsCollisionUpdate sets
            // CollisionPlane (ScenePresence.cs 5726-5733) before it raises the
            // script events (5735) and before the protected-avatar branch
            // (5738-5739), so the plane a frame leaves behind is the plane this
            // case records, and a protected avatar still gets one.
            ScenePresence presence = NewPresence(world, actor);
            collision.AddEventHandler(kv.Value, new PhysicsActor.CollisionUpdate(args =>
            {
                fired.Add(id);
                presence.PhysicsCollisionUpdate(args);
            }));
            presences.Add(id, presence);
        }

        for (int i = 0; i < frames.Length; i++)
        {
            Frame frame = frames[i];
            foreach (Actor actor in frame.Actors)
            {
                object made = actors[actor.Id];
                Set(made, "_subscribedMs", actor.Subscribed ? 50 : 0);
                if (!actor.Avatar)
                {
                    Set(made, "_isPhysical", actor.Physical);
                    Set(made, "_isVolumeDetect", actor.VolumeDetect);
                }
                backend.AwakeBodies[actor.Id] = actor.Awake;
            }
            Set(scene, "SimTime", frame.Time);
            sends.Clear();
            fired.Clear();
            ContactReport[] reports = new ContactReport[frame.Contacts.Length];
            for (int c = 0; c < reports.Length; c++)
                reports[c] = frame.Contacts[c].Report();
            InvokeDispatch(scene, reports, frame.Overflow, frame.Merge);
            WriteFrame(text, i + 1, frame, sends, actors, scene, presences, fired);
        }

        // Q152: the protected-avatar branch (ScenePresence.cs 5738-5739) runs
        // before the damage walk (5744-5786), and the walk is what deletes a
        // damage-bearing group (5765-5771). A case whose every presence is
        // protected therefore leaves every struck part alone, and a case with an
        // unprotected presence deletes it. IsDeleted is the only observable that
        // separates the two orders here, because the plane is written at
        // 5726-5733 before the branch either way.
        // The guard reads the case's description, not the live presence. Asking
        // the presence whether it is protected asks the wiring to grade its own
        // answer: a property that went missing takes no assignment, reads false,
        // lets the walk run, and a guard built on that same property then asks
        // for exactly the deletion that just happened, so the case stays green
        // while testing nothing. The description cannot agree with a silent
        // failure, which is what makes it a guard rather than an echo.
        bool anyUnprotected = false;
        foreach (KeyValuePair<uint, ScenePresence> presence in presences)
        {
            Actor actor = described[presence.Key];
            if (!actor.Invulnerable && !actor.ViewerGod)
                anyUnprotected = true;
        }
        foreach (KeyValuePair<uint, SceneObjectGroup> kv in groups)
        {
            if (anyUnprotected && !kv.Value.IsDeleted)
                throw new InvalidOperationException(
                    $"struck part {kv.Key.ToString(CultureInfo.InvariantCulture)} survived an unprotected avatar's frame, so the damage walk did not run");
            if (!anyUnprotected && kv.Value.IsDeleted)
                throw new InvalidOperationException(
                    $"struck part {kv.Key.ToString(CultureInfo.InvariantCulture)} was deleted although every presence in the case is protected, so the damage walk ran before the protected-avatar branch");
        }
    }

    static void WriteFrame(StringBuilder text, int index, Frame frame, List<Sent> sends, SortedDictionary<uint, object> actors, JoltScene scene,
        SortedDictionary<uint, ScenePresence> presences, List<uint> fired)
    {
        text.Append("frame ").Append(index.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("time ").Append(DoubleBits(frame.Time)).Append('\n');
        text.Append("merge ").Append(frame.Merge ? "1" : "0").Append('\n');
        text.Append("overflow ").Append(frame.Overflow ? "1" : "0").Append('\n');
        Actor[] ordered = frame.Actors.OrderBy(actor => actor.Id).ToArray();
        // Q152: the recorded avatar column is what the dispatcher resolved, not
        // what the case asked for. _frameAvatars is rebuilt at the top of every
        // DispatchContacts call from the subscribed characters only
        // (JoltScene.cs 3287-3292), so reading it back after the call proves
        // both halves of the rule: an avatar the case described but did not
        // subscribe resolves to nothing, and a prim the case described as an
        // avatar is not there.
        IDictionary frameAvatars = FrameAvatars(scene);
        foreach (Actor actor in ordered)
        {
            bool resolved = frameAvatars.Contains(actor.Id);
            if (resolved != (actor.Avatar && actor.Subscribed))
                throw new InvalidOperationException(
                    $"actor {actor.Id.ToString(CultureInfo.InvariantCulture)} reads _frameAvatars membership {resolved}, not the {actor.Avatar && actor.Subscribed} the case described");
            // The last column is the flag the dispatcher consulted, read back
            // off the prim: IsVolumeDetectPart, which for a welded child is its
            // root's (JoltPrim.cs 2271). An actor the case did not wire must
            // read the flag it was given. A character is not in _framePrims, so
            // IsVolumeDetectPrim never resolves one and there is no flag to read.
            bool detector = actor.Avatar ? false : DetectorOf(actors[actor.Id]);
            if (!actor.Avatar && detector != actor.VolumeDetect && actor.LinkRoot == 0)
                throw new InvalidOperationException(
                    $"actor {actor.Id.ToString(CultureInfo.InvariantCulture)} reads detector flag {detector}, not the {actor.VolumeDetect} it was given");
            if (actor.Avatar && actor.VolumeDetect)
                throw new InvalidOperationException(
                    $"actor {actor.Id.ToString(CultureInfo.InvariantCulture)} is described as a volume detector, which IsVolumeDetectPrim cannot resolve for a character");
            text.Append("actor ").Append(actor.Id.ToString(CultureInfo.InvariantCulture));
            text.Append(actor.Subscribed ? " 1" : " 0");
            text.Append(actor.Physical ? " 1" : " 0");
            text.Append(actor.Awake ? " 1" : " 0");
            text.Append(detector ? " 1" : " 0");
            text.Append(actor.Avatar ? " 1\n" : " 0\n");
        }
        foreach (Contact contact in frame.Contacts)
            contact.Write(text);

        // Pin9 sends every current callback before any end (`JoltScene.cs` 3384-3406).
        // Partitioning below would hide a reversal, so the raw handler order is checked first.
        int firstEnd = sends.FindIndex(sent => sent.Colliders.Count == 0);
        if (firstEnd >= 0)
        {
            for (int n = firstEnd + 1; n < sends.Count; n++)
            {
                if (sends[n].Colliders.Count > 0)
                    throw new InvalidOperationException("a current collision callback followed an end callback");
            }
        }

        text.Append("phase current\n");
        WriteSends(text, sends.Where(sent => sent.Colliders.Count > 0));
        text.Append("phase end\n");
        WriteSends(text, sends.Where(sent => sent.Colliders.Count == 0));

        foreach (Actor actor in ordered)
        {
            object made = actors[actor.Id];
            if (actor.Avatar)
            {
                // JoltScene.cs 3409-3415 publishes CollisionScore on _framePrims
                // only. A character does carry the property - JoltCharacter.cs
                // 446 overrides PhysicsActor's abstract one (PhysicsActor.cs 512)
                // - but DispatchContacts never writes it, so the count the
                // tracker holds for an avatar stays at the field's own 0 and
                // GetTopColliders (3705-3718), which reads _prims, never names
                // one. Reading it back is what proves the publication stopped at
                // _framePrims rather than the property being absent.
                PropertyInfo characterScore = made.GetType().GetProperty("CollisionScore");
                if (characterScore == null)
                    throw new InvalidOperationException("JoltCharacter has no CollisionScore");
                float published = (float)characterScore.GetValue(made);
                if (published != 0f)
                    throw new InvalidOperationException(
                        $"a character's CollisionScore was published as {published.ToString(CultureInfo.InvariantCulture)}, which JoltScene.cs 3409-3415 does not do");
                continue;
            }
            float score = (float)made.GetType().GetProperty("CollisionScore").GetValue(made);
            if (score != (int)score)
                throw new InvalidOperationException("collision score is not an integer");
            text.Append("score ").Append(actor.Id.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(((int)score).ToString(CultureInfo.InvariantCulture)).Append('\n');
        }

        HashSet<uint> tracked = Tracked(scene);
        text.Append("tracked");
        foreach (uint id in tracked.OrderBy(id => id))
            text.Append(' ').Append(id.ToString(CultureInfo.InvariantCulture));
        text.Append('\n');

        // Q152: GetTopColliders (JoltScene.cs 3705-3718) through
        // CollisionFrameTracker.TopColliders (CollisionFrameTracker.cs 123-130).
        // The pin builds the list in _prims order, sorts it highest first and
        // drops everything past the cap, then refills a dictionary in that
        // order; nothing is removed, so the enumeration order below is the
        // sorted order the recording names.
        Dictionary<uint, float> top = scene.GetTopColliders();
        foreach (KeyValuePair<uint, float> kv in top)
        {
            if (kv.Value != (int)kv.Value)
                throw new InvalidOperationException("top collider score is not an integer");
            if (kv.Value <= 0f)
                throw new InvalidOperationException("top collider list carries a non-positive score");
            if (kv.Value > TopColliderCap)
                throw new InvalidOperationException("top collider list passed the cap");
            text.Append("top ").Append(kv.Key.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(((int)kv.Value).ToString(CultureInfo.InvariantCulture)).Append('\n');
        }

        IDictionary current = Current(scene);
        var ids = new List<uint>();
        foreach (DictionaryEntry entry in current)
            ids.Add((uint)entry.Key);
        ids.Sort();
        foreach (uint id in ids)
        {
            var update = (CollisionEventUpdate)current[id];
            text.Append("current ").Append(id.ToString(CultureInfo.InvariantCulture)).Append('\n');
            // Q842b2: in the dictionary's own enumeration order, which is the
            // order this frame's reports first named these colliders. The order
            // is a value the recording carries and not a presentation choice:
            // both doors append to the list they store while walking this
            // enumeration (ScenePresence.cs 7257 and 7281 at Pin9, 7267 and
            // 7291 at Pin10; SceneObjectPart.cs 3027 and 3050 at both), and
            // CreateColliderArgs (7153 at Pin9, 7163 at Pin10) fills an
            // attachment's detect entries in the stored order, so which object
            // answers llDetected0 depends on it. Sorting these lines hid that.
            // The plane below is the one place the pin's order is deliberately
            // not followed, and D239 records it.
            foreach (KeyValuePair<uint, ContactPoint> kv in update.m_objCollisionList)
                Collider.From(kv.Key, kv.Value).Write(text, "held");
        }

        // Q152: the plane each avatar this frame told now carries, read off the
        // real ScenePresence its own collision event raised
        // (ScenePresence.cs 5708-5733). An avatar the frame did not tell is not
        // listed and keeps the plane it already had, which is why the list is
        // the fired ids and not every presence the case built.
        foreach (uint id in fired.Distinct().OrderBy(fired => fired))
        {
            OpenMetaverse.Vector4 plane = presences[id].CollisionPlane;
            text.Append("plane ").Append(id.ToString(CultureInfo.InvariantCulture));
            text.Append(' ').Append(FloatBits(plane.X));
            text.Append(' ').Append(FloatBits(plane.Y));
            text.Append(' ').Append(FloatBits(plane.Z));
            text.Append(' ').Append(FloatBits(plane.W));
            text.Append('\n');
        }
        text.Append("endframe\n");
    }

    static void WriteSends(StringBuilder text, IEnumerable<Sent> sends)
    {
        foreach (Sent sent in sends.OrderBy(sent => sent.Prim))
        {
            text.Append("send ").Append(sent.Prim.ToString(CultureInfo.InvariantCulture));
            if (sent.Colliders.Count == 0)
            {
                text.Append(" empty\n");
                continue;
            }
            text.Append('\n');
            // Q842b2: `Sent.Copy` already took these in
            // `m_objCollisionList`'s enumeration order, and the order is a
            // recorded value rather than a presentation one — the pin's two
            // doors append to the list they store in that order and
            // `CreateColliderArgs` reads the stored order to fill an
            // attachment's detect entries. Sorting by id here hid the difference
            // between a set reported 72 then 31 and one reported 31 then 72.
            // The sends themselves stay ordered by recipient, which is the one
            // order both sides sort on.
            foreach (Collider collider in sent.Colliders)
            {
                // Penetration is 0 on both paths: DispatchContacts takes the
                // three- and four-argument ContactPoint constructors, which pass
                // 0f (JoltScene.cs 3334-3336 and 3352-3354). CharacterFeet is
                // always true on a prim's contact, which takes the
                // three-argument constructor that sets it (PhysicsActor.cs 87),
                // and is the report's own strict test on an avatar's
                // (JoltScene.cs 3353 and 3361). Q152 relaxed the old blanket
                // "not the dispatcher shape" refusal to that split: an avatar
                // contact that is not at the feet is a legal recording, and the
                // one that must never appear is a penetration depth.
                if (collider.Penetration != 0f)
                    throw new InvalidOperationException("contact carried a penetration depth");
                if (!sent.Avatar && !collider.Feet)
                    throw new InvalidOperationException("prim contact was not the dispatcher shape");
                collider.Write(text, "sent");
            }
        }
    }

    static string SoundText()
    {
        var text = new StringBuilder();
        text.Append("\ncase sound\n");
        float boundary = 0.2f;
        float below = BitConverter.Int32BitsToSingle(BitConverter.SingleToInt32Bits(boundary) - 1);
        float above = BitConverter.Int32BitsToSingle(BitConverter.SingleToInt32Bits(boundary) + 1);
        float[] speeds = { boundary, below, above, -boundary, -below, -above, 0f, 1f, -1f };
        foreach (float speed in speeds)
        {
            Probe(text, "land", "fresh", speed, false);
            Probe(text, "object", "fresh", speed, false);
        }
        Probe(text, "land", "again", 1f, true);
        Probe(text, "object", "again", 1f, true);
        return text.ToString();
    }

    static void Probe(StringBuilder text, string kind, string when, float speed, bool second)
    {
        if (kind != "land" && kind != "object")
            throw new InvalidOperationException("unknown sound kind");
        var scene = new Scene(new OpenSim.Framework.RegionInfo());
        var heard = new RecordingSound();
        scene.RegisterModuleInterface<ISoundModule>(heard);
        uint other = kind == "land" ? 0u : 2u;
        var part = new SceneObjectPart();
        part.LocalId = 1;
        part.Flags = PrimFlags.Physics;
        var group = new SceneObjectGroup(part);
        Set(group, "m_scene", scene);
        if (kind == "object")
        {
            var partner = new SceneObjectPart();
            partner.LocalId = other;
            partner.Flags = PrimFlags.Physics;
            var partnerGroup = new SceneObjectGroup(partner);
            Set(partnerGroup, "m_scene", scene);
            Set(partnerGroup, "m_lastCollisionSoundMS", 0d);
            IDictionary parts = Parts(scene);
            parts[other] = partner;
        }
        int result = Strike(heard, group, part, other, speed);
        if (second)
            result = Strike(heard, group, part, other, speed);
        text.Append("probe ").Append(kind).Append(' ').Append(when).Append(' ');
        text.Append(FloatBits(speed)).Append(' ');
        text.Append(result.ToString(CultureInfo.InvariantCulture)).Append('\n');
    }

    static int Strike(RecordingSound heard, SceneObjectGroup group, SceneObjectPart part, uint other, float speed)
    {
        Set(group, "m_lastCollisionSoundMS", 0d);
        Set(part, "LastColSoundSentTime", Util.EnvironmentTickCount() - 10000);
        heard.Plays = 0;
        var update = new CollisionEventUpdate();
        update.AddCollider(other, new ContactPoint(
            new OpenMetaverse.Vector3(1f, 2f, 3f),
            new OpenMetaverse.Vector3(0f, 0f, 1f),
            0f)
        { RelativeSpeed = speed });
        part.PhysicsCollision(update);
        if (heard.Plays > 1)
            throw new InvalidOperationException("one contact played more than one sound");
        return heard.Plays;
    }

    // ---- Q611 (P5.72a): collision sound selection, volume and throttles ----
    //
    // The row names four behaviours at Pin10 7dbaf74dd6: the material pair
    // selects the pin's sound id (CollisionSounds.cs 50-113 tables, 115-252
    // selection), a repeat inside 200 ms is dropped (SceneObjectPart.cs
    // 3137-3139), volume is clamped to 0..1 (3145-3148), and a presence with
    // mute collisions receives nothing (SoundModule.cs 248-249 — the module
    // half, which the recording stub stands in for; the skip itself is
    // Ferroan's to prove). The group windows are 300 ms for the default and
    // script volumes and 200 ms for the selected sound (SceneObjectGroup.cs
    // 6948-6971), and the other part's group has a window of its own
    // (CollisionSounds.cs 207).
    //
    // Each probe runs the pinned PhysicsCollision (2982-3129) through
    // CollisionSounds.PartCollisionSound (115-252) and SendCollisionSound
    // (3132-3157) with a recording ISoundModule, and records every argument
    // the pin hands to TriggerCollisionSound (211-258's entry), the plays
    // count, and the probe's inputs and end state.
    //
    // The recording is one `csound` line per probe (name, plays, strike count,
    // part count), one `part` line per part (struck first, then the others in
    // registration order: material, sound type, selected sound, volume bits,
    // flag column, and for an other the two stamp ages), one `strike` line per
    // strike (the part tick age and the group age applied before it, whether
    // the pin wrote a new stamp — own group, own part tick, then per partner
    // other group and partner part tick — and the collider list in insertion
    // order), then one `send` line per recorded TriggerCollisionSound call.
    // The stamp columns are booleans, not ages: a millisecond of host jitter
    // between the age set and the pin's own clock read cannot flip a
    // recorded decision, because the drop witnesses sit two counts inside
    // their window (198 against 200, 298 against 300) and the play witnesses
    // sit on or past it.
    //
    // An age column reads `keep` when the strike applied nothing: the field
    // holds whatever the previous strike left, which for the two-strike
    // probes is the point — `tick-second-send-dropped`'s second strike must
    // find the first strike's part stamp in place, and
    // `group-stamp-persists`' second strike must find the first strike's
    // group stamp in place. `-` is the pin's default: the group field's 0.0,
    // which the boot-based clock reads as long past every window.
    //
    // The ages also pin what the two-strike probes need. C# stamps
    // LastColSoundSentTime in every part constructor (SceneObjectPart.cs 465)
    // and the group constructors stamp a second of grace
    // (SceneObjectGroup.cs 2240-2243, chained by the part constructor at
    // 2251), so a probe that wants the first send to play ages both stamps
    // back; `keep` then carries a strike's own stamps into the next strike,
    // which is what the two stamp-persistence witnesses measure.

    internal static readonly UUID SoundOwner = new("61111111-1111-1111-1111-111111111111");
    internal static readonly UUID SoundPart = new("61111111-1111-1111-1111-111111111112");
    internal static readonly UUID SoundPartner = new("61111111-1111-1111-1111-111111111113");
    internal static readonly UUID SoundSelected = new("61111111-1111-1111-1111-111111111114");
    internal static readonly UUID SoundPartnerThree = new("61111111-1111-1111-1111-111111111115");
    internal static readonly UUID SoundInvalid = new("ffffffff-ffff-ffff-ffff-ffffffffffff");

    static string CollisionSoundText()
    {
        var text = new StringBuilder();
        text.Append("\ncase collision-sound\n");
        text.Append("source CollisionSounds.cs 50-252\n");
        text.Append("source soundinfolist SceneObjectPart.cs 3021-3072\n");
        text.Append("source SendCollisionSound SceneObjectPart.cs 3132-3157\n");
        text.Append("source Throttled SceneObjectGroup.cs 6948-6971\n");
        text.Append("source TriggerCollisionSound SoundModule.cs 211-258\n");

        // The pin's own tables, read off the compiled CollisionSounds: the
        // flat 49-entry part-part array (row-major, this material times 7 plus
        // the other) and the seven terrain entries.
        UUID[] partPart = (UUID[])typeof(CollisionSounds)
            .GetField("m_PartPart", BindingFlags.Static | BindingFlags.Public)!.GetValue(null)!;
        UUID[] terrain = (UUID[])typeof(CollisionSounds)
            .GetField("m_TerrainPart", BindingFlags.Static | BindingFlags.Public)!.GetValue(null)!;
        if (partPart.Length != 49 || terrain.Length != 7)
            throw new InvalidOperationException("the collision sound tables changed shape");
        text.Append("table part_part");
        foreach (UUID uuid in partPart)
            text.Append(' ').Append(uuid.ToString());
        text.Append('\n');
        text.Append("table terrain");
        foreach (UUID uuid in terrain)
            text.Append(' ').Append(uuid.ToString());
        text.Append('\n');

        (float, float, float) terrainPos = (1f, 2f, 3f);
        (float, float, float) objectPos = (4f, 5f, 6f);

        // One probe: configure, age the stamps, strike, record.
        void Run(string name, Action<CSoundCase> configure,
            (uint id, float speed, (float, float, float) pos)[] colliders,
            int tickAge = 10000, int ownGroupAge = -1, int partnerTickAge = 10000, int otherGroupAge = -1)
        {
            var c = new CSoundCase();
            configure(c);
            c.Age(tickAge, ownGroupAge, partnerTickAge, otherGroupAge);
            c.Strike(colliders);
            c.Record(text, name);
        }

        void Pair(int struck, int other) => Run(
            $"pair-{struck}-{other}",
            c =>
            {
                c.SetStruckMaterial(struck);
                c.AddPartner();
                c.SetPartnerMaterial(other);
            },
            new[] { (2u, 4f, objectPos) });

        // ---- the material pair selects the pin's sound id ----
        // Type 0 forces volume 1.0 and 4 m/s scales to exactly 1.0, so every
        // pair probe's gain is 1.0 and its sound id is the table's entry.
        Pair(0, 0);
        Pair(0, 1);
        Pair(1, 0);
        Pair(1, 1);
        Pair(2, 5);
        Pair(5, 2);
        Pair(3, 3);
        Pair(4, 6);
        Pair(6, 4);
        Pair(6, 6);
        // The out-of-range material falls back to wood (3): Light (7) through
        // the property the setter still accepts, and 200 through the field.
        Pair(7, 2);
        Pair(200, 0);
        Pair(1, 200);
        // Terrain: every material reads the one terrain id, at the same capped
        // scale and volume 1.0.
        Run("terrain-stone", c => c.SetStruckMaterial(0), new[] { (0u, 4f, terrainPos) });
        Run("terrain-rubber", c => c.SetStruckMaterial(6), new[] { (0u, 4f, terrainPos) });

        // ---- the play gate and the scaling, both sides of 0.2 ----
        // 0.2f exactly passes the dispatcher's double compare ((double)0.2f is
        // above 0.2) and the play gate's float compare (0.2f < 0.2f is false),
        // so it plays at 0.2*(0.2*0.0625); one ulp below plays nothing and
        // stamps nothing, which also pins that the dispatcher's gate runs
        // before the group throttle.
        void SpeedProbe(string name, float speed) => Run(
            name,
            c =>
            {
                c.SetStruckMaterial(0);
                c.AddPartner();
                c.SetPartnerMaterial(0);
            },
            new[] { (2u, speed, objectPos) });
        SpeedProbe("speed-boundary", 0.2f);
        SpeedProbe("speed-below", BitConverter.Int32BitsToSingle(0x3E4CCCCC));
        SpeedProbe("speed-above", BitConverter.Int32BitsToSingle(0x3E4CCDCE));
        SpeedProbe("speed-one", 1f);
        SpeedProbe("speed-two", 2f);
        SpeedProbe("speed-eight-caps", 8f);
        SpeedProbe("speed-negative-four", -4f);
        // The two odd speeds pin the multiplication order: the pin evaluates
        // `vol *= vol * .0625f`, which is `vol * (vol * 0.0625f)`, and a port
        // that squares first lands on different bits at one of them.
        SpeedProbe("speed-odd-13", 1.3f);
        SpeedProbe("speed-odd-27", 2.7f);

        // ---- the sound type ----
        // Type 0 forces the volume: the field's 0.5 loses to 1.0.
        Run("type-zero-volume-forced", c =>
        {
            c.SetStruckMaterial(0);
            c.SetType(0);
            c.SetVolume(0.5f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        // Type 1: the selected sound at the part's own volume, with no speed
        // scaling. Against terrain at 0.2 m/s the float gate and the scaling
        // are both skipped — the dispatcher's double gate let it in.
        Run("type-one-selected", c =>
        {
            c.SetStruckMaterial(0);
            c.SelectSound();
            c.SetVolume(0.7f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        Run("type-one-terrain", c =>
        {
            c.SetStruckMaterial(0);
            c.SelectSound();
            c.SetVolume(0.7f);
        }, new[] { (0u, 0.2f, terrainPos) });
        // Type 1 at volume 0 answers the 153 return, after the group throttle
        // has already stamped; the invalid uuid makes the type -1, which the
        // dispatcher's gate turns away before PartCollisionSound runs at all.
        Run("type-one-volume-zero", c =>
        {
            c.SetStruckMaterial(0);
            c.SelectSound();
            c.SetVolume(0f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        Run("type-minus-one", c =>
        {
            c.SetStruckMaterial(0);
            c.SetInvalidSound();
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        // Type 2: the script's volume scaled by the speed (0.5 at 2 m/s is
        // 0.125), and volume 0 answers the 153 return before any collider.
        Run("type-two-half", c =>
        {
            c.SetStruckMaterial(0);
            c.SetType(2);
            c.SetVolume(0.5f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 2f, objectPos) });
        Run("type-two-volume-zero", c =>
        {
            c.SetStruckMaterial(0);
            c.SetType(2);
            c.SetVolume(0f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        // Any other type reads the script volume and passes the group throttle
        // with no window at all (the switch's default arm).
        Run("type-five-default", c =>
        {
            c.SetStruckMaterial(0);
            c.SetType(5);
            c.SetVolume(0.4f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        // The other part's type: its selected sound at its own volume (no
        // scaling), its script volume scaled, volume 0 and type -1 and volume
        // detect and an in-transit group each skipping the collider. The
        // volume-zero skips run after the other group's throttle has stamped.
        Run("other-type-one", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerSelectedSound();
            c.SetPartnerVolume(0.8f);
        }, new[] { (2u, 4f, objectPos) });
        Run("other-type-one-volume-zero", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerSelectedSound();
            c.SetPartnerVolume(0f);
        }, new[] { (2u, 4f, objectPos) });
        Run("other-type-two", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerType(2);
            c.SetPartnerVolume(0.5f);
        }, new[] { (2u, 4f, objectPos) });
        Run("other-type-two-volume-zero", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerType(2);
            c.SetPartnerVolume(0f);
        }, new[] { (2u, 4f, objectPos) });
        Run("other-type-minus-one", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerInvalidSound();
        }, new[] { (2u, 4f, objectPos) });
        Run("other-volume-detect", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner(volumeDetect: true);
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        Run("other-in-transit", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner(inTransit: true);
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        // A collider id the scene does not know resolves to no part, and the
        // pin skips it (CollisionSounds.cs 194's `if (otherPart != null)`).
        Run("other-missing", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (77u, 4f, objectPos) });
        // The struck part's own guards: an in-transit group answers at the
        // dispatcher (SceneObjectPart.cs 2984), a volume detector turns the
        // dispatcher's sound gate off, and a part without the physics flag
        // answers at PartCollisionSound's own guard (123). None of the three
        // reaches the group throttle.
        Run("struck-in-transit", c =>
        {
            c.SetStruckMaterial(0);
            c.StruckInTransit = true;
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        Run("struck-volume-detect", c =>
        {
            c.SetStruckMaterial(0);
            c.StruckVolumeDetect = true;
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        Run("struck-no-physics", c =>
        {
            c.SetStruckMaterial(0);
            c.StruckNoPhysics = true;
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });

        // ---- the dispatcher's started and land-start gates (3036, 3056) ----
        // A contact the last delivered update already named did not start, and
        // the land start reads m_lastLandCollide: the gate answers before
        // PartCollisionSound runs, so a held repeat touches no field. The
        // struck group's window is reset between the strikes, so what the
        // recording sees is the dispatcher's answer and not the throttle's —
        // with the gate in place the second strike stamps nothing, and a port
        // that drops the started or the land-start read lets the repeat reach
        // the window, which stamps the group it passed.
        {
            var c = new CSoundCase();
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
            c.Age(10000, -1, 10000, -1);
            c.Strike(new[] { (0u, 4f, terrainPos) });
            c.ResetOwnGroupStamp();
            c.Strike(new[] { (0u, 4f, terrainPos) });
            c.Record(text, "land-start-repeat");
        }
        {
            var c = new CSoundCase();
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
            c.Age(10000, -1, 10000, -1);
            c.Strike(new[] { (2u, 4f, objectPos) });
            c.ResetOwnGroupStamp();
            c.Strike(new[] { (2u, 4f, objectPos) });
            c.Record(text, "collider-start-repeat");
        }

        // ---- the clamp ----
        // Type 2 at 2.5 with the capped scale clamps to 1.0 at 3145. The
        // property refuses a negative volume, so the field carries -0.5 and
        // the 3147 clamp answers 0: the module is called with gain 0, which a
        // `volume <= 0` return would never reach.
        Run("clamp-above-one", c =>
        {
            c.SetStruckMaterial(0);
            c.SetType(2);
            c.SetVolume(2.5f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });
        Run("clamp-negative", c =>
        {
            c.SetStruckMaterial(0);
            c.SetType(2);
            c.SetVolumeField(-0.5f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) });

        // ---- the 200 ms part window (SendCollisionSound 3137-3139) ----
        Run("tick-198", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, tickAge: 198);
        Run("tick-200", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, tickAge: 200);
        Run("tick-201", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, tickAge: 201);
        // A second send to the same part inside the window: the first strike
        // plays and stamps, the group stamp is cleared so the second strike's
        // drop is the part window's, and the terrain send is dropped.
        {
            var c = new CSoundCase();
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
            c.Age(10000, -1, 10000, -1);
            c.Strike(new[] { (2u, 4f, objectPos) });
            c.ResetOwnGroupStamp();
            c.Strike(new[] { (0u, 4f, terrainPos) });
            c.Record(text, "tick-second-send-dropped");
        }

        // ---- the group windows (SceneObjectGroup.cs 6948-6971) ----
        // Type 0 and 2 wait 300 ms; type 1 waits 200. A throttled check does
        // not stamp.
        Run("group-298", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, ownGroupAge: 298);
        Run("group-300", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, ownGroupAge: 300);
        Run("group-301", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, ownGroupAge: 301);
        Run("group-type-one-198", c =>
        {
            c.SetStruckMaterial(0);
            c.SelectSound();
            c.SetVolume(0.7f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, ownGroupAge: 198);
        Run("group-type-one-200", c =>
        {
            c.SetStruckMaterial(0);
            c.SelectSound();
            c.SetVolume(0.7f);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, ownGroupAge: 200);
        // The other group's window gates the collider at 207, only while the
        // struck part has no selected sound of its own, and a throttled other
        // group does not stamp.
        Run("group-other-298", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, otherGroupAge: 298);
        Run("group-other-300", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos) }, otherGroupAge: 300);
        // With a selected sound of its own the struck part skips 207 entirely:
        // a throttled other-group age cannot reach it.
        Run("group-other-skipped-when-have-sound", c =>
        {
            c.SetStruckMaterial(0);
            c.SelectSound();
            c.SetVolume(0.7f);
            c.AddPartner();
            c.SetPartnerType(2);
            c.SetPartnerVolume(0.9f);
        }, new[] { (2u, 4f, objectPos) }, otherGroupAge: 298);
        // The stamp persists: the first strike plays and stamps the group, the
        // part tick is cleared so the second strike's throttle is the group's,
        // and the terrain send inside the window is dropped.
        {
            var c = new CSoundCase();
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
            c.Age(10000, -1, 10000, -1);
            c.Strike(new[] { (2u, 4f, objectPos) });
            c.ResetPartTick();
            c.Strike(new[] { (0u, 4f, terrainPos) });
            c.Record(text, "group-stamp-persists");
        }

        // ---- doneownsound: the first send is the struck part's, the rest the
        // other part's, and a terrain collider after the own sound is out does
        // nothing (CollisionSounds.cs 173, 243-250). The two speeds also pin
        // the carried volume: the pin never resets `volume` for an other of
        // type 0, so the terrain scaling carries into the pair scaling and
        // the second gain is 0.0625 * 0.25, not 0.25. ----
        Run("doneown-terrain-first", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(1);
        }, new[] { (0u, 1f, terrainPos), (2u, 2f, objectPos) });
        Run("doneown-object-first", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner();
            c.SetPartnerMaterial(0);
        }, new[] { (2u, 4f, objectPos), (0u, 4f, terrainPos) });
        // The same carry across two other parts: the second collider's gain is
        // the first scaled volume times the second scale.
        Run("carry-two-objects", c =>
        {
            c.SetStruckMaterial(0);
            c.AddPartner(2u, SoundPartner);
            c.SetPartnerMaterial(0);
            c.AddPartner(3u, SoundPartnerThree);
            c.SetPartnerMaterial(1, 1);
        }, new[] { (2u, 1f, objectPos), (3u, 2f, objectPos) });

        return text.ToString();
    }

    // ---- Q842b3 (P4.20d2c): the avatar door's collision sound ----
    //
    // The case above runs the prim door, `PhysicsCollision`. This one runs the
    // avatar's: a bare `ScenePresence` driven through the pinned
    // `PhysicsCollisionUpdate` (ScenePresence.cs 5695-5787 at Pin9
    // `41f18f983b`, the tree this oracle compiles; 5705-5797 at Pin10
    // `7dbaf74dd6`), which calls `RaiseCollisionScriptEvents(coldata)` at 5735
    // (5745 at Pin10). That method (7210-7358 at Pin9, 7220-7368 at Pin10)
    // builds the sound list at 7253-7300 (7263-7310 at Pin10) and calls
    // `CollisionSounds.AvatarCollisionSound` at 7300 — the only caller in the
    // tree — which reads the *other* part's fields and calls its
    // `SendCollisionSound` (SceneObjectPart.cs 3132-3157). That is what the
    // recording module hears, so a recorded send witnesses the whole chain and
    // not only the selection.
    //
    // The `source` rows below carry both line sets: the unmarked ones are
    // Pin10's, which is what the Rust side cites, and the `pin9` ones are the
    // tree that actually ran. The two differ by a constant ten lines through
    // this region of ScenePresence.cs and by nothing else here —
    // `CollisionSounds.cs`, `SceneObjectPart.cs` and `SoundModule.cs` are
    // byte-identical at the two pins, and docs/found/Q842b3.md records the
    // diffs. Every number in the comments under it is Pin9's.
    //
    // Two of the pin's members are unreachable on a bare presence, and the
    // recording says so instead of pretending otherwise:
    //
    // * `ParcelAllowThisAvatarSounds` (250-273, the same at both pins) locks
    //   `parcelLock`, a readonly field whose initializer
    //   `GetUninitializedObject` did not run, so the lock throws inside the
    //   property's own `try` and its `catch` answers true. The gate is
    //   therefore always open here — which is what lets the sound list run at
    //   all — and the two disallowing paths, the early return at 7213-7214 and
    //   the bookkeeping-only `else` at 7302-7318, are not recorded. Ferroan
    //   proves those itself.
    // * `GetAttachments()` (5872) returns the empty list `NewPresence`
    //   installed, so the script events the method raises are inert and
    //   `m_scene.EventManager` is never touched.
    //
    // The non-vacuity witness is the pair the pin commits at 7354-7355, inside
    // its `try`: every `strike` row is followed by a `state` row reading
    // `m_lastColliders` and `m_lastLandCollide` back off the presence. A fault
    // swallowed by the empty `catch` at 7357 would leave both at their
    // pre-strike values and the `state` row would record that rather than the
    // rebuild. The `last` row records what the pair held before the first
    // strike, so `empty-update-clears` — which installs a non-empty pair and
    // then an empty update — is a probe the empty catch cannot quietly pass.
    //
    // Each probe is one `csound` header (name, total plays, strikes, partners),
    // one `last` row, one `part other` row per registered part, then per strike
    // a `strike` row, the `send` rows that strike produced and the `state` row
    // read back after it. The `send` rows sit between their strike and state
    // because that is the pin's own order: the sound plays at 7300 and the pair
    // commits at 7354-7355.
    //
    // The 200 ms per-part window (`SendCollisionSound` 3137-3139) is the only
    // time window this door runs. The avatar path calls no
    // `CollisionSoundThrottled` (SceneObjectGroup.cs 6883-6906 at Pin9,
    // 6948-6971 at Pin10), so a partner whose group stamp is *not* the pin's
    // default carries `fresh 1` on its row and still plays; `no-group-throttle`
    // records that absence rather than assuming it.

    static string AvatarCollisionSoundText()
    {
        var text = new StringBuilder();
        text.Append("\ncase avatar-collision-sound\n");
        text.Append("source AvatarCollisionSound CollisionSounds.cs 254-338\n");
        text.Append("source soundinfolist ScenePresence.cs 7261-7311\n");
        text.Append("source RaiseCollisionScriptEvents ScenePresence.cs 7220-7368\n");
        text.Append("source SendCollisionSound SceneObjectPart.cs 3132-3157\n");
        text.Append("source TriggerCollisionSound SoundModule.cs 211-258\n");
        text.Append("source pin9 soundinfolist ScenePresence.cs 7251-7301\n");
        text.Append("source pin9 RaiseCollisionScriptEvents ScenePresence.cs 7210-7358\n");

        // The pair table again, read off the compiled CollisionSounds. The
        // avatar door indexes the same 49 entries at a fixed row, so a port
        // that read the struck part's material instead of the avatar's fixed
        // Flesh would land on another row of this one array.
        UUID[] partPart = (UUID[])typeof(CollisionSounds)
            .GetField("m_PartPart", BindingFlags.Static | BindingFlags.Public)!.GetValue(null)!;
        if (partPart.Length != 49)
            throw new InvalidOperationException("the collision sound tables changed shape");
        text.Append("table part_part");
        foreach (UUID uuid in partPart)
            text.Append(' ').Append(uuid.ToString());
        text.Append('\n');
        // The flesh row the avatar reads, entries 28..34, spelled out so a
        // replay can tell row 4 from row 3 without recomputing the index.
        text.Append("table flesh");
        for (int column = 0; column < 7; column++)
            text.Append(' ').Append(partPart[4 * 7 + column].ToString());
        text.Append('\n');

        (float, float, float) objectPos = (4f, 5f, 6f);
        (float, float, float) terrainPos = (1f, 2f, 3f);

        static (uint id, float speed, (float, float, float) pos)[] Hits(
            params (uint, float, (float, float, float))[] one) => one;

        void Run(string name, Action<CAvatarSoundCase> configure, params CAvatarStrike[] strikes)
        {
            var c = new CAvatarSoundCase();
            configure(c);
            foreach (CAvatarStrike strike in strikes)
                c.Strike(strike);
            c.Record(text, name);
        }

        // ---- the fixed row: every avatar sound reads Flesh against the part ----
        // Type 0 forces `volmod` to 1.0 and 4 m/s scales to exactly the 0.2 cap,
        // so every row probe's gain is 0.2 and its sound id is the table's entry.
        void RowProbe(string name, int material) => Run(
            name,
            c =>
            {
                c.Partner(2u, SoundPartner);
                c.Material(material);
            },
            CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));
        RowProbe("flesh-row-stone", 0);
        RowProbe("flesh-row-metal", 1);
        RowProbe("flesh-row-wood", 3);
        RowProbe("flesh-row-rubber", 6);
        // The out-of-range material falls back to wood (3), exactly as the prim
        // door's does: Light (7) through the property the setter still accepts,
        // and 200 through the field.
        RowProbe("flesh-row-light", 7);
        RowProbe("flesh-row-oversize", 200);

        // ---- the ground is the one collider the avatar's list can name ----
        // The dispatcher builds a sound info for it and `AvatarCollisionSound`
        // drops it (278-285), so a ground hit at ten metres per second plays
        // nothing while the land flag still commits. At 0.1 the dispatcher's own
        // gate refuses it and the flag commits anyway, which is what separates
        // the two gates: `thisHitLand = true` runs at 7261 ahead of the compare
        // at 7267.
        Run("terrain-skipped", c => c.Partner(2u, SoundPartner),
            CAvatarStrike.Aged(Hits((0u, 10f, terrainPos))));
        Run("terrain-under-gate", c => c.Partner(2u, SoundPartner),
            CAvatarStrike.Aged(Hits((0u, 0.1f, terrainPos))));
        Run("terrain-and-part", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
        }, CAvatarStrike.Aged(Hits((0u, 10f, terrainPos), (2u, 4f, objectPos))));

        // ---- a collider the scene cannot resolve, and one with sounds off ----
        Run("unknown-part-skipped", c => c.Partner(2u, SoundPartner),
            CAvatarStrike.Aged(Hits((9u, 10f, objectPos))));
        Run("type-minus-one-skipped", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Type(-1);
        }, CAvatarStrike.Aged(Hits((2u, 10f, objectPos))));

        // ---- the sound type ----
        // Type 0 ignores the stored volume: the field's 0.5 loses to `volmod`
        // 1.0 and the gain is the capped 0.2.
        Run("type-zero-ignores-volume", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Volume(0.5f);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));
        // Type 1 at a positive volume sends the selected sound verbatim: no
        // speed gate inside the door, no scaling, no material row.
        Run("type-one-selected", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Selected(SoundSelected);
            c.Volume(0.7f);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));
        // The same part at 0.5 m/s still sends 0.7: the type-1 arm at 292-293
        // reads the volume and sends, with no speed gate of its own, exactly as
        // the prim door's 210-216 does. Below 0.2 the dispatcher refuses both.
        Run("type-one-selected-slow", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Selected(SoundSelected);
            c.Volume(0.7f);
        }, CAvatarStrike.Aged(Hits((2u, 0.5f, objectPos))));
        // Type 1 at volume 0 does not reach the `volmod` arm's guard — 292's
        // `> 0f` already failed — so it runs the material path at 1.0. The prim
        // door answers the same part with silence (214-215's `volume == 0.0f`
        // continue), so the two doors disagree; this records the avatar's answer
        // and docs/tranquillity-bugs/ records the asymmetry as a Tranquillity bug.
        Run("type-one-volume-zero-falls-through", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Selected(SoundSelected);
            c.Volume(0f);
        }, CAvatarStrike.Aged(Hits((2u, 10f, objectPos))));
        // Type 2 multiplies the material sound by the script's volume.
        Run("type-two-half", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Type(2);
            c.Volume(0.5f);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));
        Run("type-two-volume-zero", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Type(2);
            c.Volume(0f);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));
        // Any other type reads the default arm: `volmod` stays 1.0 and the
        // stored volume is not consulted.
        Run("type-five-default-arm", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Type(5);
            c.Volume(0.4f);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));

        // ---- the dispatcher's 0.2 gate, told apart from the door's 3.2 ----
        // Type 1 bypasses the door's own gate, so a type-1 partner at 0.1 m/s
        // is refused by the dispatcher alone: the pair `dispatcher-gate-below`
        // and `dispatcher-gate-boundary` is what puts the 0.2 compare of 7267
        // and 7286 on the record. 0.2f widened to a double is above 0.2, so the
        // boundary plays.
        Run("dispatcher-gate-below", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Selected(SoundSelected);
            c.Volume(0.7f);
        }, CAvatarStrike.Aged(Hits((2u, 0.1f, objectPos))));
        Run("dispatcher-gate-boundary", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Selected(SoundSelected);
            c.Volume(0.7f);
        }, CAvatarStrike.Aged(Hits((2u, 0.2f, objectPos))));

        // ---- the door's own gate and curve, every side of 3.2 ----
        // `volume = Math.Abs(colInfo.relativeVel)` at 303 and the gate at
        // 306-307 sit inside the `else` arm, so a type-1 partner never reaches
        // them; every probe here is type 0 and reads the gate. `speed-above-32`
        // is the next float above 3.2 (`0x404CCCCE` against `0x404CCCCD`), not
        // a decimal rounding: the gate is a float compare and a port that
        // compared against 3.2000005 or clamped to `>= 3.2` would not.
        //
        void SpeedProbe(string name, float speed) => Run(
            name,
            c =>
            {
                c.Partner(2u, SoundPartner);
                c.Material(0);
            },
            CAvatarStrike.Aged(Hits((2u, speed, objectPos))));
        SpeedProbe("speed-below-32", 3.19f);
        SpeedProbe("speed-boundary-32", 3.2f);
        SpeedProbe("speed-above-32", BitConverter.Int32BitsToSingle(0x404CCCCE));
        // `speed-order-ulp` is the multiplication-order witness and nothing
        // below it is. The pin writes `volume *= volume * .0125f`, which
        // evaluates as `volume * (volume * 0.0125f)`; a port that squares first
        // stores `(volume * volume) * 0.0125f`. Those two agree at 0x404CCCCD
        // and 0x404CCCCE, the gate's own boundary and the float above it, and
        // first part company one ulp further on at 0x404CCCCF: the pin's order
        // stores 0x3E031271 and the reordered one 0x3E031272. They agree again
        // at 0x404CCCD0 and part at 0x404CCCD3, and the disagreements are
        // scattered, one ulp each, as far as 3.2000449 — so no round speed can
        // stand in for this one. A port that reordered the product is caught
        // here and nowhere else in this case.
        SpeedProbe(
            "speed-order-ulp",
            BitConverter.Int32BitsToSingle(0x404CCCCF));
        // 4 m/s is the pin's own comment made exact: 0.0125f, 0.05f and 0.2f
        // share one mantissa and both multiplications are exponent shifts, so
        // the product is 0x3E4CCCCD, which is 0.2f and is *not* above the cap
        // at 313-314. The curve reaches the cap value here without the cap
        // firing, so this probe alone cannot tell the curve from the cap;
        // `speed-eight-caps` is the one that can, because 0.8 is above it.
        SpeedProbe("speed-four-exactly-two-tenths", 4f);
        SpeedProbe("speed-eight-caps", 8f);
        // The negative reads through `Math.Abs` at 303 and lands on the same
        // bits as its positive twin, which is what makes the pair a witness:
        // a port that gated on the signed speed would play nothing here.
        SpeedProbe("speed-negative-eight", -8f);
        // Two mid-band points, both under the cap, so the bits recorded are the
        // product's and neither sits on a boundary another probe already owns.
        SpeedProbe("speed-odd-33", 3.3f);
        SpeedProbe("speed-odd-39", 3.9f);

        // ---- the cap runs before `volmod`, and the send clamps after ----
        // 8 m/s reaches 0.8 and the cap at 313-314 takes it back to 0.2, past
        // which the comment at 310-311 says stair climbing should not be noisy;
        // a type-2 volume of 2.0 then carries it to 0.4. A volume of 6.0 reaches
        // 1.2 and `SendCollisionSound`'s clamp (3145-3148) is what stops it.
        // The two orderings are told apart because swapping them changes both
        // gains: `volmod` first would cap the product to 0.2 at the send and
        // record 0.2 and 0.2 instead of 0.4 and 1.0.
        Run("cap-before-volmod", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Type(2);
            c.Volume(2f);
        }, CAvatarStrike.Aged(Hits((2u, 8f, objectPos))));
        Run("volmod-clamps-at-send", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Type(2);
            c.Volume(6f);
        }, CAvatarStrike.Aged(Hits((2u, 8f, objectPos))));

        // ---- two colliders in one list keep the dispatcher's order ----
        Run("two-colliders-order", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(0);
            c.Partner(3u, SoundPartnerThree);
            c.Material(6, 1);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos), (3u, 4f, objectPos))));

        // ---- the started edge, and the 200 ms part window behind it ----
        // A collider already in `m_lastColliders` did not start, so the second
        // strike names nothing and the stamps it leaves are the first strike's.
        Run("edge-trigger-repeat", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
        }, CAvatarStrike.Aged(Hits((2u, 10f, objectPos))),
            CAvatarStrike.Kept(Hits((2u, 10f, objectPos))));
        // The edge alone, with the window aged open behind it. The probe above
        // cannot tell the two refusals apart: its second strike is `keep`, so the
        // part's tick still holds the first strike's and the 200 ms window of
        // `SendCollisionSound` 3138 would drop the send whether or not the
        // collider started. Aging the tick before the second strike opens that
        // window, and the only thing left to refuse the send is
        // `!m_lastColliders.Contains(id)` at 7282. The play count stays 1 while
        // the `state` row still names the collider, so the pair is the witness:
        // the compare read a collider that had already started, and nothing
        // downstream of it dropped the sound.
        Run("edge-trigger-repeat-window-aged", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
        }, CAvatarStrike.Aged(Hits((2u, 10f, objectPos))),
            CAvatarStrike.Aged(Hits((2u, 10f, objectPos))));
        // The same pair with a second part: the second strike names both, and
        // only the one that started plays.
        Run("edge-trigger-new-part", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
            c.Partner(3u, SoundPartnerThree);
            c.Material(0, 1);
        }, CAvatarStrike.Aged(Hits((2u, 10f, objectPos))),
            CAvatarStrike.Kept(Hits((2u, 10f, objectPos), (3u, 10f, objectPos))));
        // The window on its own, told apart from the edge. The second strike is
        // an empty update, which clears the pair without playing anything, so
        // the third strike's collider starts again and reaches
        // `SendCollisionSound` — which drops it, the part's tick still holding
        // the first strike's. The `state` row of strike three names the collider
        // while its `send` rows are empty, and that combination is the whole
        // witness: nothing upstream refused it.
        Run("part-window-after-clear", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Material(3);
        }, CAvatarStrike.Aged(Hits((2u, 10f, objectPos))),
            CAvatarStrike.Kept(Hits()),
            CAvatarStrike.Kept(Hits((2u, 10f, objectPos))));

        // ---- the group throttle this door does not run ----
        // A partner whose group stamp is fresh would be throttled for 300 ms at
        // type 0 (`SceneObjectGroup.CollisionSoundThrottled` 6892-6895) on the
        // prim door. On this one the stamp is never read, and the sound plays.
        Run("no-group-throttle", c =>
        {
            c.Partner(2u, SoundPartner, fresh: true);
            c.Material(3);
        }, CAvatarStrike.Aged(Hits((2u, 4f, objectPos))));

        // ---- the empty update, over a pair the probe installed ----
        // `RaiseCollisionScriptEvents`'s 7221-7242 path: the pair is non-empty
        // so the method runs, no attachment has events, and both fields come
        // back to what a fresh presence holds. A probe that installed an empty
        // pair instead would return at 7223-7224 without writing, which the same
        // row cannot tell apart — so this one installs a non-empty pair and the
        // recorded clear is the witness.
        Run("empty-update-clears", c =>
        {
            c.Partner(2u, SoundPartner);
            c.Last(true, 2u);
        }, CAvatarStrike.Kept(Hits()));

        return text.ToString();
    }

    /// One `PhysicsCollisionUpdate` call a probe drives, and the part tick age
    /// applied to every partner before it.
    readonly struct CAvatarStrike
    {
        internal readonly (uint id, float speed, (float, float, float) pos)[] Colliders;
        internal readonly int TickAge;

        internal CAvatarStrike((uint id, float speed, (float, float, float) pos)[] colliders, int tickAge)
        {
            Colliders = colliders;
            TickAge = tickAge;
        }

        /// Age every partner's tick ten seconds back, so the pin's 200 ms
        /// window is open: the age the prim case's strikes apply by default.
        internal static CAvatarStrike Aged((uint id, float speed, (float, float, float) pos)[] colliders)
            => new CAvatarStrike(colliders, 10000);

        /// Leave every partner's tick where the previous strike put it, which is
        /// what the pin's own second call finds. A probe whose *first* strike is
        /// `Kept` instead reads the tick the part constructor stamped
        /// (`SceneObjectPart.cs` 465), which is now and so inside the 200 ms
        /// window. The `strike` row's age column says which of the two it was.
        internal static CAvatarStrike Kept((uint id, float speed, (float, float, float) pos)[] colliders)
            => new CAvatarStrike(colliders, StrikeRec.Keep);
    }

    /// One recorded `PhysicsCollisionUpdate` call: the colliders it named, the
    /// sends it produced between the sound list and the state commit, and the
    /// pair the presence held after it.
    sealed class CAvatarStrikeRec
    {
        internal int TickAge;
        internal (uint id, float speed, (float, float, float) pos)[] Colliders =
            Array.Empty<(uint id, float speed, (float, float, float) pos)>();
        internal readonly List<SoundCall> Sends = new();
        internal bool Land;
        internal readonly List<uint> CollidersAfter = new();
    }

    /// One recorded avatar-door probe. The rig is the prim door's with the
    /// struck part replaced by a presence: partners are registered in the scene
    /// exactly as `CSoundCase.AddPartner` registers them, so
    /// `av.Scene.GetSceneObjectPart(id)` (287) resolves them and
    /// `SendCollisionSound`'s `ParentGroup.Scene` (3141) finds the recording
    /// module.
    sealed class CAvatarSoundCase
    {
        internal Scene scene;
        internal ScenePresence presence;
        internal RecordingSound heard;
        internal readonly List<(SceneObjectPart part, SceneObjectGroup group, bool fresh)> partners = new();
        internal readonly List<CAvatarStrikeRec> Strikes = new();
        internal bool LastLand;
        internal readonly List<uint> LastIds = new();

        internal CAvatarSoundCase()
        {
            // The region handle the pin records on every send:
            // RegionInfo.RegionHandle is Util.UIntsToLong(WorldLocX, WorldLocY)
            // (RegionInfo.cs 427-430).
            var region = new OpenSim.Framework.RegionInfo { WorldLocX = 1024, WorldLocY = 2048 };
            scene = new Scene(region);
            heard = new RecordingSound();
            scene.RegisterModuleInterface<ISoundModule>(heard);
            // The presence this case drives: uninitialized, so every field
            // initializer is skipped and `NewPresence` sets the ones
            // `PhysicsCollisionUpdate` reads. Invulnerable is `Actor`'s default,
            // which answers the protected-avatar branch at 5738-5739 and keeps
            // the damage walk (5741-5786) off a scene this case has not built.
            presence = NewPresence(scene, Actor.Make(0, false, false, false));
        }

        /// Install the pair before the first strike. `ScenePresence.cs` 345-346,
        /// whose initializers the uninitialized presence did not run and
        /// `NewPresence` left at their empty defaults.
        internal void Last(bool land, params uint[] colliders)
        {
            LastLand = land;
            LastIds.AddRange(colliders);
            Set(presence, "m_lastColliders", new List<uint>(colliders));
            Set(presence, "m_lastLandCollide", land);
        }

        /// Register a part the scene resolves and its group can send from.
        /// `fresh` installs a group collision-sound stamp of now instead of the
        /// 0.0 the prim case installs; nothing on the avatar path reads it, which
        /// is the point of `no-group-throttle`.
        internal void Partner(uint localId, UUID uuid, bool fresh = false)
        {
            var added = CSoundCase.NewPart(localId, uuid);
            var addedGroup = new SceneObjectGroup(added);
            Set(addedGroup, "m_scene", scene);
            Set(addedGroup, "m_lastCollisionSoundMS", fresh ? Util.GetTimeStampMS() : 0d);
            Parts(scene)[localId] = added;
            partners.Add((added, addedGroup, fresh));
        }

        internal void Material(int material, int which = 0) => CSoundCase.SetMaterial(partners[which].part, material);

        /// `CollisionSoundType`'s setter rewrites the sound: -1 to the invalid
        /// uuid, 0 to zero, anything else leaves it. Set the type before the
        /// selected sound, never after.
        internal void Type(int soundType, int which = 0) => partners[which].part.CollisionSoundType = (sbyte)soundType;

        /// `CollisionSound`'s setter derives the type: any uuid but zero and
        /// the invalid one makes it 1.
        internal void Selected(UUID sound, int which = 0) => partners[which].part.CollisionSound = sound;

        internal void Volume(float volume, int which = 0) => partners[which].part.CollisionSoundVolume = volume;

        internal void Strike(CAvatarStrike strike)
        {
            if (strike.TickAge != StrikeRec.Keep)
            {
                int tick = Util.EnvironmentTickCount();
                foreach (var entry in partners)
                    Set(entry.part, "LastColSoundSentTime", tick - strike.TickAge);
            }
            int firstSend = heard.Calls.Count;
            var update = new CollisionEventUpdate();
            foreach (var collider in strike.Colliders)
            {
                update.AddCollider(collider.id, new ContactPoint(
                    new OpenMetaverse.Vector3(collider.pos.Item1, collider.pos.Item2, collider.pos.Item3),
                    new OpenMetaverse.Vector3(0f, 0f, 1f),
                    0f)
                { RelativeSpeed = collider.speed });
            }
            presence.PhysicsCollisionUpdate(update);
            var rec = new CAvatarStrikeRec
            {
                TickAge = strike.TickAge,
                Colliders = strike.Colliders,
            };
            // The sends this strike produced, between the list's play at 7300
            // and the commit at 7354-7355.
            for (int i = firstSend; i < heard.Calls.Count; i++)
                rec.Sends.Add(heard.Calls[i]);
            rec.Land = (bool)Get(presence, "m_lastLandCollide");
            rec.CollidersAfter.AddRange((List<uint>)Get(presence, "m_lastColliders"));
            Strikes.Add(rec);
        }

        internal void Record(StringBuilder text, string name)
        {
            text.Append("csound ").Append(name).Append(' ')
                .Append(heard.Plays.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(Strikes.Count.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(partners.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');

            text.Append("last ").Append(LastLand ? "1" : "0").Append(' ')
                .Append(LastIds.Count.ToString(CultureInfo.InvariantCulture));
            foreach (uint id in LastIds)
                text.Append(' ').Append(id.ToString(CultureInfo.InvariantCulture));
            text.Append('\n');

            foreach (var registered in partners)
            {
                SceneObjectPart pp = registered.part;
                text.Append("part other ")
                    .Append(pp.LocalId.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(((int)pp.Material).ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(pp.CollisionSoundType.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(pp.CollisionSound.IsZero() ? "-" : pp.CollisionSound.ToString()).Append(' ')
                    .Append(FloatBits(pp.CollisionSoundVolume)).Append(' ')
                    .Append(registered.fresh ? "1" : "0").Append('\n');
            }

            foreach (CAvatarStrikeRec rec in Strikes)
            {
                text.Append("strike ")
                    .Append(rec.TickAge == StrikeRec.Keep
                        ? "keep"
                        : rec.TickAge.ToString(CultureInfo.InvariantCulture))
                    .Append(' ')
                    .Append(rec.Colliders.Length.ToString(CultureInfo.InvariantCulture));
                foreach (var collider in rec.Colliders)
                {
                    text.Append(' ').Append(collider.id.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(FloatBits(collider.speed))
                        .Append(' ').Append(FloatBits(collider.pos.Item1))
                        .Append(' ').Append(FloatBits(collider.pos.Item2))
                        .Append(' ').Append(FloatBits(collider.pos.Item3));
                }
                text.Append('\n');

                foreach (SoundCall call in rec.Sends)
                {
                    text.Append("send ").Append(call.SoundId.ToString()).Append(' ')
                        .Append(call.OwnerID.ToString()).Append(' ')
                        .Append(call.ObjectID.ToString()).Append(' ')
                        .Append(call.ParentID.ToString()).Append(' ')
                        .Append(call.Handle.ToString(CultureInfo.InvariantCulture)).Append(' ')
                        .Append(DoubleBits(call.Gain)).Append(' ')
                        .Append(FloatBits(call.Position.X))
                        .Append(' ').Append(FloatBits(call.Position.Y))
                        .Append(' ').Append(FloatBits(call.Position.Z)).Append('\n');
                }

                text.Append("state ").Append(rec.Land ? "1" : "0").Append(' ')
                    .Append(rec.CollidersAfter.Count.ToString(CultureInfo.InvariantCulture));
                foreach (uint id in rec.CollidersAfter)
                    text.Append(' ').Append(id.ToString(CultureInfo.InvariantCulture));
                text.Append('\n');
            }
        }
    }

    /// One recorded `PhysicsCollision` strike and the stamps it wrote.
    sealed class StrikeRec
    {
        internal int TickAge;
        internal int OwnGroupAge;
        /// The sentinel the age columns carry when the strike applied nothing
        /// and the field holds whatever the previous strike left: a replay
        /// that re-applied a stale age would set a stamp the probe never
        /// set, and the recorded drop would not be the recorded one.
        internal const int Keep = -1_000_000;
        internal bool OwnStamp;
        internal bool PartStamp;
        internal readonly List<bool> OtherGroupStamp = new();
        internal readonly List<bool> PartnerStamp = new();
        internal (uint id, float speed, (float, float, float) pos)[] Colliders =
            Array.Empty<(uint, float, (float, float, float))>();
    }

    /// One recorded `PhysicsCollision` strike. The parts carry fixed uuids,
    /// owner and region handle so every argument the pin passes to
    /// TriggerCollisionSound is observable and reproducible; the material,
    /// type, volume, flag and stamp columns are read back off the parts the
    /// probe configured, so the recording cannot drift from the state the pin
    /// ran on.
    sealed class CSoundCase
    {
        internal Scene scene;
        internal SceneObjectPart part;
        internal SceneObjectGroup group;
        internal RecordingSound heard;
        internal readonly List<(SceneObjectPart part, SceneObjectGroup group)> partners = new();
        internal readonly List<StrikeRec> Strikes = new();
        internal bool StruckInTransit;
        internal bool StruckVolumeDetect;
        internal bool StruckNoPhysics;
        int pendingTickAge = StrikeRec.Keep;
        int pendingOwnGroupAge = StrikeRec.Keep;
        int recordedPartnerTickAge = 10000;
        int recordedOtherGroupAge = -1;

        internal CSoundCase()
        {
            // The region handle the pin records on every send:
            // RegionInfo.RegionHandle is Util.UIntsToLong(WorldLocX, WorldLocY)
            // (RegionInfo.cs 427-430).
            var region = new OpenSim.Framework.RegionInfo { WorldLocX = 1024, WorldLocY = 2048 };
            scene = new Scene(region);
            heard = new RecordingSound();
            scene.RegisterModuleInterface<ISoundModule>(heard);
            part = NewPart(1u, SoundPart);
            group = new SceneObjectGroup(part);
            Set(group, "m_scene", scene);
        }

        internal static SceneObjectPart NewPart(uint localId, UUID uuid)
        {
            var created = new SceneObjectPart();
            created.LocalId = localId;
            created.Flags = PrimFlags.Physics;
            created.OwnerID = SoundOwner;
            created.UUID = uuid;
            return created;
        }

        internal void AddPartner(uint localId = 2, UUID? uuid = null, bool volumeDetect = false, bool inTransit = false)
        {
            var added = NewPart(localId, uuid ?? SoundPartner);
            if (volumeDetect)
                added.Flags |= PrimFlags.JointLP2P;
            var addedGroup = new SceneObjectGroup(added);
            Set(addedGroup, "m_scene", scene);
            Set(addedGroup, "m_lastCollisionSoundMS", 0d);
            if (inTransit)
                addedGroup.inTransit = true;
            Parts(scene)[localId] = added;
            partners.Add((added, addedGroup));
        }

        internal void SetStruckMaterial(int material) => SetMaterial(part, material);

        internal void SetPartnerMaterial(int material, int which = 0) => SetMaterial(partners[which].part, material);

        internal static void SetMaterial(SceneObjectPart target, int material)
        {
            // The property accepts 0 through MaxMaterial (Light, 7); beyond it
            // only the field carries the value, which is how a stored or
            // corrupted material reads at the pin.
            if (material >= 0 && material <= 7)
                target.Material = (byte)material;
            else
                Set(target, "m_material", (Material)material);
        }

        internal void SelectSound() => part.CollisionSound = SoundSelected;

        internal void SetInvalidSound() => part.CollisionSound = SoundInvalid;

        internal void SetPartnerSelectedSound() => partners[0].part.CollisionSound = SoundSelected;

        internal void SetPartnerInvalidSound() => partners[0].part.CollisionSound = SoundInvalid;

        internal void SetPartnerType(int soundType) => partners[0].part.CollisionSoundType = (sbyte)soundType;

        internal void SetType(int soundType) => part.CollisionSoundType = (sbyte)soundType;

        internal void SetVolume(float volume) => part.CollisionSoundVolume = volume;

        internal void SetVolumeField(float volume) => Set(part, "m_collisionSoundVolume", volume);

        internal void SetPartnerVolume(float volume) => partners[0].part.CollisionSoundVolume = volume;

        /// Age every stamp the probe controls. A negative age leaves the pin's
        /// default (0: the part tick is always stamped by its constructors, so
        /// only the group fields can hold it) and records `-`.
        internal void Age(int tickAge, int ownGroupAge, int partnerTickAge, int otherGroupAge)
        {
            int tick = Util.EnvironmentTickCount();
            double now = Util.GetTimeStampMS();
            Set(part, "LastColSoundSentTime", tick - tickAge);
            Set(group, "m_lastCollisionSoundMS", ownGroupAge < 0 ? 0d : now - ownGroupAge);
            foreach (var (pp, pg) in partners)
            {
                Set(pp, "LastColSoundSentTime", tick - partnerTickAge);
                Set(pg, "m_lastCollisionSoundMS", otherGroupAge < 0 ? 0d : now - otherGroupAge);
            }
            pendingTickAge = tickAge;
            pendingOwnGroupAge = ownGroupAge;
            recordedPartnerTickAge = partnerTickAge;
            recordedOtherGroupAge = otherGroupAge;
        }

        /// Clear the struck group's stamp between strikes, so the next strike
        /// passes the group gate and whatever drops is the part window's.
        internal void ResetOwnGroupStamp()
        {
            Set(group, "m_lastCollisionSoundMS", 0d);
            pendingOwnGroupAge = -1;
        }

        /// Clear the struck part's tick between strikes, so the next strike's
        /// send passes the part window and whatever drops is the group's.
        internal void ResetPartTick()
        {
            Set(part, "LastColSoundSentTime", Util.EnvironmentTickCount() - 10000);
            pendingTickAge = 10000;
        }

        internal void Strike((uint id, float speed, (float, float, float) pos)[] colliders)
        {
            if (StruckVolumeDetect)
                part.Flags |= PrimFlags.JointLP2P;
            if (StruckNoPhysics)
                part.Flags &= ~PrimFlags.Physics;
            if (StruckInTransit)
                group.inTransit = true;

            int preTick = (int)Get(part, "LastColSoundSentTime");
            double preGroup = (double)Get(group, "m_lastCollisionSoundMS");
            int[] prePartnerTicks = new int[partners.Count];
            double[] prePartnerGroups = new double[partners.Count];
            for (int i = 0; i < partners.Count; i++)
            {
                prePartnerTicks[i] = (int)Get(partners[i].part, "LastColSoundSentTime");
                prePartnerGroups[i] = (double)Get(partners[i].group, "m_lastCollisionSoundMS");
            }

            var update = new CollisionEventUpdate();
            foreach (var collider in colliders)
            {
                update.AddCollider(collider.id, new ContactPoint(
                    new OpenMetaverse.Vector3(collider.pos.Item1, collider.pos.Item2, collider.pos.Item3),
                    new OpenMetaverse.Vector3(0f, 0f, 1f),
                    0f)
                { RelativeSpeed = collider.speed });
            }
            part.PhysicsCollision(update);

            var rec = new StrikeRec
            {
                TickAge = pendingTickAge,
                OwnGroupAge = pendingOwnGroupAge,
                OwnStamp = (double)Get(group, "m_lastCollisionSoundMS") != preGroup,
                PartStamp = (int)Get(part, "LastColSoundSentTime") != preTick,
                Colliders = colliders,
            };
            // The ages are applied once. A later strike that was not reset
            // between carries the previous strike's stamps, and the column
            // says so.
            pendingTickAge = StrikeRec.Keep;
            pendingOwnGroupAge = StrikeRec.Keep;
            for (int i = 0; i < partners.Count; i++)
            {
                rec.OtherGroupStamp.Add((double)Get(partners[i].group, "m_lastCollisionSoundMS") != prePartnerGroups[i]);
                rec.PartnerStamp.Add((int)Get(partners[i].part, "LastColSoundSentTime") != prePartnerTicks[i]);
            }
            Strikes.Add(rec);
        }

        internal void Record(StringBuilder text, string name)
        {
            text.Append("csound ").Append(name).Append(' ')
                .Append(heard.Plays.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(Strikes.Count.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append((partners.Count + 1).ToString(CultureInfo.InvariantCulture)).Append('\n');

            text.Append("part struck ")
                .Append(((int)part.Material).ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(part.CollisionSoundType.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(part.CollisionSound.IsZero() ? "-" : part.CollisionSound.ToString()).Append(' ')
                .Append(FloatBits(part.CollisionSoundVolume)).Append(' ')
                .Append(FlagBits(part, group.inTransit).ToString(CultureInfo.InvariantCulture)).Append('\n');

            foreach (var (pp, pg) in partners)
            {
                text.Append("part other ")
                    .Append(pp.LocalId.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(((int)pp.Material).ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(pp.CollisionSoundType.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(pp.CollisionSound.IsZero() ? "-" : pp.CollisionSound.ToString()).Append(' ')
                    .Append(FloatBits(pp.CollisionSoundVolume)).Append(' ')
                    .Append(FlagBits(pp, pg.inTransit).ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(AgeText(recordedPartnerTickAge)).Append(' ')
                    .Append(AgeText(recordedOtherGroupAge)).Append('\n');
            }

            foreach (StrikeRec rec in Strikes)
            {
                text.Append("strike ")
                    .Append(rec.TickAge == StrikeRec.Keep
                        ? "keep"
                        : rec.TickAge.ToString(CultureInfo.InvariantCulture))
                    .Append(' ')
                    .Append(rec.OwnGroupAge == StrikeRec.Keep
                        ? "keep"
                        : AgeText(rec.OwnGroupAge))
                    .Append(' ')
                    .Append(Flag(rec.OwnStamp)).Append(' ')
                    .Append(Flag(rec.PartStamp));
                for (int i = 0; i < partners.Count; i++)
                {
                    text.Append(' ').Append(Flag(rec.OtherGroupStamp[i]));
                    text.Append(' ').Append(Flag(rec.PartnerStamp[i]));
                }
                text.Append(' ').Append(rec.Colliders.Length.ToString(CultureInfo.InvariantCulture));
                foreach (var collider in rec.Colliders)
                {
                    text.Append(' ').Append(collider.id.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(FloatBits(collider.speed))
                        .Append(' ').Append(FloatBits(collider.pos.Item1))
                        .Append(' ').Append(FloatBits(collider.pos.Item2))
                        .Append(' ').Append(FloatBits(collider.pos.Item3));
                }
                text.Append('\n');
            }

            foreach (SoundCall call in heard.Calls)
            {
                text.Append("send ").Append(call.SoundId).Append(' ')
                    .Append(call.OwnerID).Append(' ')
                    .Append(call.ObjectID).Append(' ')
                    .Append(call.ParentID).Append(' ')
                    .Append(call.Handle.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(DoubleBits(call.Gain)).Append(' ')
                    .Append(FloatBits(call.Position.X))
                    .Append(' ').Append(FloatBits(call.Position.Y))
                    .Append(' ').Append(FloatBits(call.Position.Z)).Append('\n');
            }
        }

        internal static string AgeText(int age) => age < 0 ? "-" : age.ToString(CultureInfo.InvariantCulture);

        internal static string Flag(bool stamped) => stamped ? "1" : "0";

        /// The flag column: bit 0 the physics flag, bit 1 volume detect (the
        /// JointLP2P bit the pin reads), bit 2 the group in transit.
        internal static int FlagBits(SceneObjectPart target, bool inTransit)
        {
            int bits = 0;
            if ((target.Flags & PrimFlags.Physics) != 0)
                bits |= 1;
            if ((target.Flags & PrimFlags.JointLP2P) != 0)
                bits |= 2;
            if (inTransit)
                bits |= 4;
            return bits;
        }
    }

    /// One recorded `TriggerCollisionSound` call: every argument the pin hands
    /// the module, kept whole so the recording proves the arguments and not
    /// only the count.
    sealed class SoundCall
    {
        internal readonly UUID soundId;
        internal readonly UUID ownerID;
        internal readonly UUID objectID;
        internal readonly UUID parentID;
        internal readonly double gain;
        internal readonly OpenMetaverse.Vector3 position;
        internal readonly ulong handle;

        internal SoundCall(UUID soundId, UUID ownerID, UUID objectID, UUID parentID,
            double gain, OpenMetaverse.Vector3 position, ulong handle)
        {
            this.soundId = soundId;
            this.ownerID = ownerID;
            this.objectID = objectID;
            this.parentID = parentID;
            this.gain = gain;
            this.position = position;
            this.handle = handle;
        }

        internal UUID SoundId => soundId;
        internal UUID OwnerID => ownerID;
        internal UUID ObjectID => objectID;
        internal UUID ParentID => parentID;
        internal double Gain => gain;
        internal OpenMetaverse.Vector3 Position => position;
        internal ulong Handle => handle;
    }

    // ---- Q932 (P4.20d3d): the three object events a prim raises ----
    //
    // PhysicsCollision (SceneObjectPart.cs 2982-3129) builds three lists out of
    // one update and raises three events out of two of them: `startedColliders`
    // (3050-3053 and 3060-3064, the ids this update named that the previous one
    // did not), `endedColliders` (3091-3096, the ids the previous update
    // committed that this one did not name), and `m_lastColliders` itself, which
    // 3111 hands to `collision` rather than the list this update built. The
    // empty update at 2992-3009 raises the end over the committed list and then
    // clears it. Q611's case records what the sound gate does with the same
    // contacts; this one records what the raises do with the same lists.
    //
    // The sink is the pin's own. `SendCollisionEvent` (2937-2961) hands a
    // `ScriptCollidingNotification` to `EventManager.TriggerScriptCollidingStart`,
    // `TriggerScriptColliding` and `TriggerScriptCollidingEnd`
    // (EventManager.cs 3045-3104), which invoke `OnScriptColliderStart`,
    // `OnScriptColliding` and `OnScriptCollidingEnd` (649, 663, 676). The case
    // subscribes a recording delegate to those three public events, so what is
    // recorded is the local id the pin notified and the `ColliderArgs` it built,
    // not a stand-in the oracle wrote. No LSL interpreter runs.
    //
    // Three things are deliberately not recorded and must not be read as
    // missing. The `combinedEvents` mask at 3100-3111 is recorded as the two
    // `ScriptEvents` values 2990 unions and every probe states both, so the
    // recording says which half of the union a raise came from; the frame does
    // not gate on it at all and lets the script thread's own subscription scan
    // answer, which is D256's approximation. `CreateDetObject`'s position,
    // rotation, velocity, name, owner and group columns are Q928's, already
    // recorded by the detect replay, and are not repeated here. The land halves
    // at 3113-3124 with `SendLandCollisionEvent` (2963-2980) and
    // `CreateDetObjectForGround` (2887-2901) are a later row; the one probe that
    // touches them records only what the object half reads off them, and none of
    // its masks carries a land bit, so no land event could fire there anyway.

    internal static readonly UUID RaiseOwner = new("93233333-3333-3333-3333-333333333310");
    internal static readonly UUID RaiseStruck = new("93233333-3333-3333-3333-333333333311");
    internal static readonly UUID RaisePartner = new("93233333-3333-3333-3333-333333333312");
    internal static readonly UUID RaisePartnerThree = new("93233333-3333-3333-3333-333333333313");
    internal static readonly UUID RaiseRoot = new("93233333-3333-3333-3333-333333333314");
    // The fourth partner's own uuid, and not `RaisePartner` again: two parts of
    // one scene cannot carry one uuid, and the replay reads the detect key off
    // the store, so a `start` and an `end` that name different local ids would
    // say the same key and the recording would not tell them apart.
    internal static readonly UUID RaisePartnerFour = new("93233333-3333-3333-3333-333333333315");

    /// The four mask bits the probes set, read off the compiled `scriptEvents`
    /// enum (SceneObjectGroup.cs 101-160) so a pin move that renumbered one
    /// fails the run instead of recording a number Ferroan reads differently.
    static void RaiseFlagLegend(StringBuilder text)
    {
        foreach (string name in new[] { "collision", "collision_end", "collision_start", "anyobjcollision" })
        {
            if (!Enum.TryParse<scriptEvents>(name, out scriptEvents value))
                throw new InvalidOperationException("the pin's scriptEvents enum has no " + name);
            text.Append("flag ").Append(name).Append(' ')
                .Append(((ulong)value).ToString(CultureInfo.InvariantCulture)).Append('\n');
        }
    }

    static string CollisionRaiseText()
    {
        var text = new StringBuilder();
        text.Append("\ncase collision-raise\n");
        text.Append("source PhysicsCollision SceneObjectPart.cs 2982-3129\n");
        text.Append("source SendCollisionEvent SceneObjectPart.cs 2937-2961\n");
        text.Append("source CreateColliderArgs SceneObjectPart.cs 2903-2933\n");
        text.Append("source CreateDetObject SceneObjectPart.cs 2847-2862\n");
        text.Append("sink OnScriptColliderStart OnScriptColliding OnScriptCollidingEnd EventManager.cs 649 663 676 3045-3104\n");
        RaiseFlagLegend(text);

        scriptEvents all = scriptEvents.collision | scriptEvents.collision_end | scriptEvents.collision_start;

        // One probe: configure, strike, record. The build action does the
        // striking so a probe reads as the sequence of updates it is.
        void Run(string name, Action<CRaiseCase> build)
        {
            var c = new CRaiseCase();
            build(c);
            c.Record(text, name);
        }

        // ---- the three kinds apart, and the list `collision` reads ----
        //
        // Four updates over one part. The first names a collider that has never
        // struck, so it starts and both other lists are empty. The second names
        // the same collider again, so nothing starts and nothing ends, and
        // `collision` names it because 3111 passes the list the first update
        // committed. The third is the empty update, which raises the end over
        // that same list and then clears it. The fourth finds the state empty
        // and returns at 2995 without raising or clearing.
        Run("three-kinds", c =>
        {
            c.SetMask(all);
            c.AddOther(2, RaisePartner);
            c.StrikeIds(2);
            c.StrikeIds(2);
            c.StrikeNone();
            c.StrikeNone();
        });

        // ---- started and ended in one delivery ----
        //
        // Each update raises at least one kind and the second raises all three,
        // so the order 3102, 3104 and 3110 put them in is recorded rather than
        // assumed. `collision` names the previous update's list every time: 2
        // then 2,3 then 3.
        Run("started-and-ended", c =>
        {
            c.SetMask(all);
            c.AddOther(2, RaisePartner);
            c.AddOther(3, RaisePartnerThree);
            c.AddOther(4, RaisePartnerFour);
            c.StrikeIds(2, 3);
            c.StrikeIds(3, 4);
            c.StrikeIds(4);
        });

        // ---- the order of the three in one delivery ----
        //
        // The second update starts 3, ends 2 and collides over 2: three raises
        // in one update, and the `seq` column is the sink's own call counter
        // across all three delegates, so the order is witnessable and not
        // merely three lines that happen to sit together.
        Run("order-of-the-three", c =>
        {
            c.SetMask(all);
            c.AddOther(2, RaisePartner);
            c.AddOther(3, RaisePartnerThree);
            c.StrikeIds(2);
            c.StrikeIds(3);
        });

        // ---- each mask bit alone, and the mask clear ----
        //
        // 3100 gates the start and end raises on `anyobjcollision` and 3110
        // gates `collision` on its own bit, so one bit set raises one kind.
        // `mask-collision-only` is the sharpest of the four: the only raise it
        // records is `collision`, over the *previous* update's list, which no
        // implementation reading `thisHitColliders` at 3111 can produce.
        // `mask-clear` raises nothing at all and still commits and clears the
        // state, which is what separates the gate from the bookkeeping.
        void MaskProbe(string name, scriptEvents mask) => Run(name, c =>
        {
            c.SetMask(mask);
            c.AddOther(2, RaisePartner);
            c.AddOther(3, RaisePartnerThree);
            c.StrikeIds(2);
            c.StrikeIds(3);
        });
        MaskProbe("mask-start-only", scriptEvents.collision_start);
        MaskProbe("mask-end-only", scriptEvents.collision_end);
        MaskProbe("mask-collision-only", scriptEvents.collision);
        MaskProbe("mask-clear", scriptEvents.None);

        // ---- 3108's volume-detect gate ----
        //
        // A detector raises start and end but not `collision`. The empty
        // update's end raise is *not* gated: 3002 sits above 3108, which is
        // inside the non-empty branch, so the third update raises the end over
        // 3 even though the part is a detector.
        Run("volume-detect", c =>
        {
            c.SetMask(all);
            c.SetVolumeDetect(true);
            c.AddOther(2, RaisePartner);
            c.AddOther(3, RaisePartnerThree);
            c.StrikeIds(2);
            c.StrikeIds(3);
            c.StrikeNone();
        });

        // ---- the two arms of the 3021 sound gate build the same lists ----
        //
        // The same two updates, once down the arm that builds no sound info and
        // once down the arm that does, with the second update's speeds either
        // side of the 0.2 compare at 3056. That compare sits *inside* the
        // started test, so a collider under it still starts and is still listed;
        // the raises must come out identical or the recording says which arm a
        // wrong implementation took.
        Run("quiet-arm", c =>
        {
            c.SetMask(all);
            c.SetSoundType(-1);
            c.AddOther(2, RaisePartner);
            c.AddOther(3, RaisePartnerThree);
            c.AddOther(4, RaisePartnerFour);
            c.StrikeIds(2);
            c.StrikeIds(3, 4);
        });
        Run("sound-arm", c =>
        {
            c.SetMask(all);
            c.SetSoundType(0);
            c.AddOther(2, RaisePartner);
            c.AddOther(3, RaisePartnerThree);
            c.AddOther(4, RaisePartnerFour);
            c.Strike(new[] { (2u, 0.1f, CRaiseCase.RaisePos) });
            c.Strike(new[]
            {
                (3u, 4f, CRaiseCase.RaisePos),
                (4u, 0.1f, CRaiseCase.RaisePos),
            });
        });

        // ---- an id that resolves to nothing ----
        //
        // 2913 and 2921 look every id up, and an id that is neither a part nor a
        // presence contributes no DetectedObject, so 2945 stands the notify down
        // and the raise is made and never reaches the sink. The state still
        // commits the id at 3127, which is what makes the next update's empty
        // end raise have a detect count of 0 too. The `resolving` column of
        // `cstrike` is the pin's own lookup applied to the update's ids, so the
        // zero is stated rather than inferred from a line that is absent.
        Run("unknown-collider", c =>
        {
            c.SetMask(all);
            c.StrikeIds(77);
            c.StrikeNone();
        });

        // ---- the empty update whose committed collider no longer resolves ----
        //
        // The first update names a registered part and raises the start over a
        // detect count of 1. The part is then taken out of the scene graph, and
        // the empty update raises the end over the list that still holds its id:
        // the lookup fails, the detect count is 0, and 2945 notifies nobody.
        // `cstate` still clears, so the update was processed and the silence is
        // the detect count and not a skipped update.
        Run("empty-update-after-removal", c =>
        {
            c.SetMask(all);
            c.AddOther(2, RaisePartner);
            c.StrikeIds(2);
            c.RemoveOther(2);
            c.StrikeNone();
        });

        // ---- the linkset: 2990's union and 2952-2959's root branch ----
        //
        // The struck part is a child of a root the case owns. With the child's
        // mask clear and the root's set, the only raise goes to the root's local
        // id. With both set and `PassCollisions` clear, 2948 returns after the
        // child's own notify and the root is never told. With `PassCollisions`
        // set, both are told, child first, and the `seq` column records which.
        Run("linkset-root", c =>
        {
            c.MakeRoot(9, RaiseRoot, all);
            c.SetMask(scriptEvents.None);
            c.AddOther(2, RaisePartner);
            c.StrikeIds(2);
        });
        Run("linkset-nopass", c =>
        {
            c.MakeRoot(9, RaiseRoot, all);
            c.SetMask(all);
            c.SetPassCollisions(false);
            c.AddOther(2, RaisePartner);
            c.StrikeIds(2);
        });
        Run("linkset-pass", c =>
        {
            c.MakeRoot(9, RaiseRoot, all);
            c.SetMask(all);
            c.SetPassCollisions(true);
            c.AddOther(2, RaisePartner);
            c.StrikeIds(2);
        });

        // ---- terrain's 0 in the object lists ----
        //
        // 3029 and 3077 take id 0 down the land arm, so it enters neither
        // `thisHitColliders` nor `startedColliders` and every object list here
        // is empty: nothing raises. `m_lastLandCollide` still commits true at
        // 3128, which is the second half of 2995's guard, so the empty update
        // that follows does not return early — it raises no object end because
        // 3001's list is empty, and it clears. The land raises themselves are
        // the later row.
        Run("land-flag-only", c =>
        {
            c.SetMask(all);
            c.StrikeIds(0);
            c.StrikeNone();
        });

        return text.ToString();
    }

    /// One probe of the three raises: a struck part carrying a real event mask,
    /// the parts its updates name, and a sink subscribed to the three
    /// `EventManager` notifications. Every gate the case controls is read back
    /// off the part it was set on, so a setter that did not take fails the run
    /// instead of recording the wrong case.
    sealed class CRaiseCase
    {
        internal static readonly (float, float, float) RaisePos = (4f, 5f, 6f);
        internal const float RaiseSpeed = 4f;

        internal Scene scene;
        internal SceneObjectPart part;
        internal SceneObjectGroup group;
        internal RecordingCollider sink;
        internal readonly List<RaiseOther> others = new();
        internal readonly List<RaiseStrike> strikes = new();

        /// The parts this probe took out of the scene graph between two updates,
        /// each recorded as the index of the update it follows. The replay needs
        /// it: a `cstrike` row carries the ids the update named and not the ones
        /// the scene still holds, so which partner left is otherwise only
        /// guessable from the shape of the case, and a guess the recording could
        /// have stated is not a witness.
        internal readonly List<(int AfterStrike, uint LocalId)> removed = new();

        internal CRaiseCase()
        {
            // The region handle and the scene shape Q611's case uses: a bare
            // Scene with an EventManager of its own (Scene.cs 1275). No sound
            // module is registered, so the sound arm of 3021 reaches
            // SendCollisionSound's null check at 3142 and returns; the two arms
            // differ here in the lists they build and in nothing the recording
            // carries, which is what the two probes compare.
            var region = new OpenSim.Framework.RegionInfo { WorldLocX = 1024, WorldLocY = 2048 };
            scene = new Scene(region);
            sink = new RecordingCollider();
            scene.EventManager.OnScriptColliderStart += sink.Start;
            scene.EventManager.OnScriptColliding += sink.Colliding;
            scene.EventManager.OnScriptCollidingEnd += sink.End;
            part = NewRaisePart(1u, RaiseStruck);
            group = new SceneObjectGroup(part);
            Set(group, "m_scene", scene);
            // The quiet arm by default. The two arms are compared by the
            // quiet-arm and sound-arm probes, and the sound path itself is
            // Q611's recording.
            part.CollisionSoundType = -1;
        }

        internal static SceneObjectPart NewRaisePart(uint localId, UUID uuid)
        {
            var created = new SceneObjectPart();
            created.LocalId = localId;
            created.Flags = PrimFlags.Physics;
            created.OwnerID = RaiseOwner;
            created.UUID = uuid;
            return created;
        }

        /// 2990's first half: the struck part's own `ScriptEvents`, which the
        /// property reads off the public `AggregatedScriptEvents` field (1384).
        internal void SetMask(scriptEvents mask) => part.AggregatedScriptEvents = mask;

        /// 3108's gate, `m_flags & PrimFlags.JointLP2P` (310-318).
        internal void SetVolumeDetect(bool detect)
        {
            part.Flags = detect ? part.Flags | PrimFlags.JointLP2P : part.Flags & ~PrimFlags.JointLP2P;
            if (part.VolumeDetectActive != detect)
                throw new InvalidOperationException(
                    $"VolumeDetectActive reads {part.VolumeDetectActive} after being set to {detect}");
        }

        internal void SetSoundType(sbyte soundType) => part.CollisionSoundType = soundType;

        /// 2948's `PassCollisions`. The property's setter marks the group
        /// changed, which reaches the scene's persist path, so the field the
        /// gate reads is set and the property reads it back.
        internal void SetPassCollisions(bool pass)
        {
            Set(part, "m_passCollisions", pass);
            if (part.PassCollisions != pass)
                throw new InvalidOperationException(
                    $"PassCollisions reads {part.PassCollisions} after being set to {pass}");
        }

        /// A part a strike may name. It goes into the scene graph the way Q611's
        /// case puts them, because 2913's lookup is what turns an id into a
        /// DetectedObject.
        internal void AddOther(uint localId, UUID uuid, scriptEvents mask = scriptEvents.None)
        {
            var added = NewRaisePart(localId, uuid);
            added.AggregatedScriptEvents = mask;
            var addedGroup = new SceneObjectGroup(added);
            Set(addedGroup, "m_scene", scene);
            Parts(scene)[localId] = added;
            others.Add(new RaiseOther(localId, uuid, added));
        }

        /// Take a part out of the scene graph between two updates. The pin's own
        /// lookup is what then fails to resolve it, so a list that still holds
        /// its id has a detect count of 0 for it.
        ///
        /// The removal is recorded against the update it follows, and two guards
        /// stand ahead of it: an id this case never added would name no part of
        /// the recording, and a removal before the first update would leave
        /// nothing for `AfterStrike` to point at.
        internal void RemoveOther(uint localId)
        {
            bool known = false;
            foreach (RaiseOther other in others)
                known |= other.Id == localId;
            if (!known)
                throw new InvalidOperationException(
                    $"part {localId} was never added, so its removal names no part of this case");
            if (strikes.Count == 0)
                throw new InvalidOperationException(
                    "a removal before the first update is not a case this recording carries");
            Parts(scene).Remove(localId);
            if (scene.GetSceneObjectPart(localId) != null)
                throw new InvalidOperationException($"part {localId} still resolves after removal");
            removed.Add((strikes.Count - 1, localId));
        }

        /// Wire the struck part as a child of a root the case owns, so 2990's
        /// union and the root branch at 2952-2959 are both observable.
        /// `SceneObjectGroup.AddPart` is not used: it renumbers `LinkNum` from
        /// the part count and invalidates the link maps, and the case wants the
        /// child's link number to be the one the recording states.
        internal void MakeRoot(uint localId, UUID uuid, scriptEvents mask)
        {
            var root = NewRaisePart(localId, uuid);
            root.AggregatedScriptEvents = mask;
            group.SetRootPart(root);
            part.ParentID = localId;
            part.LinkNum = 2;
            if (group.RootPart.LocalId != localId || part.ParentID != localId || part.LinkNum != 2)
                throw new InvalidOperationException("the linkset wiring did not take");
        }

        internal void StrikeIds(params uint[] ids)
        {
            var colliders = new (uint id, float speed, (float, float, float) pos)[ids.Length];
            for (int i = 0; i < ids.Length; i++)
                colliders[i] = (ids[i], RaiseSpeed, RaisePos);
            Strike(colliders);
        }

        /// The empty update: an update whose `m_objCollisionList` named nothing,
        /// which is what 2992's `ncollisions == 0` tests.
        internal void StrikeNone() =>
            Strike(Array.Empty<(uint id, float speed, (float, float, float) pos)>());

        internal void Strike(params (uint id, float speed, (float, float, float) pos)[] colliders)
        {
            int first = sink.Calls.Count;
            var update = new CollisionEventUpdate();
            foreach (var collider in colliders)
            {
                update.AddCollider(collider.id, new ContactPoint(
                    new OpenMetaverse.Vector3(collider.pos.Item1, collider.pos.Item2, collider.pos.Item3),
                    new OpenMetaverse.Vector3(0f, 0f, 1f),
                    0f)
                { RelativeSpeed = collider.speed });
            }

            // The resolve column: 2910 takes 0 down the land arm without looking
            // it up, and every other id is looked up the way CreateColliderArgs
            // looks it up (2913-2927: a part, then a presence, and an id that is
            // neither contributes nothing). With the collision filter at its
            // default type 0, which 2828 answers `false` to, a resolving id is a
            // detected one, so this column is the detect count an update of these
            // ids would produce.
            int resolving = 0;
            foreach (var collider in colliders)
            {
                if (collider.id == 0)
                    continue;
                if (scene.GetSceneObjectPart(collider.id) != null || scene.GetScenePresence(collider.id) != null)
                    resolving++;
            }

            part.PhysicsCollision(update);

            strikes.Add(new RaiseStrike(
                sink.Calls.GetRange(first, sink.Calls.Count - first),
                colliders,
                new List<uint>((List<uint>)Get(part, "m_lastColliders")),
                (bool)Get(part, "m_lastLandCollide"),
                resolving));
        }

        /// One probe's rows, in the order a replay reads them:
        ///
        ///     crase <name> <mask> <rootmask> <pass> <voldetect> <soundtype> <nstrikes> <nothers>
        ///     cpart struck <localid> <uuid> <mask> <parentid> <linknum>
        ///     cpart root <localid> <uuid> <mask> <parentid> <linknum>   (only when the root is not the struck part)
        ///     cpart other <localid> <uuid> <mask> <parentid> <linknum>
        ///     cstrike <index> <count> <resolving> (<id> <speed> <x> <y> <z>)*
        ///     craise <index> <seq> <kind> <dest> <count> (<keyuuid>)*
        ///     cstate <index> <count> (<id>)* <land>
        ///     cremove <index> <localid>     (only when a part left the graph after that update)
        ///
        /// The two float columns are hex bits and not decimals, so a position or
        /// a speed reads back exactly. `resolving` is the pin's own lookup
        /// applied to the update's ids and `kind` is the sink's own name for the
        /// event, so neither is inferred from a row that is absent.
        internal void Record(StringBuilder text, string name)
        {
            SceneObjectPart root = group.RootPart;
            text.Append("crase ").Append(name).Append(' ')
                .Append(Mask(part.AggregatedScriptEvents)).Append(' ')
                .Append(Mask(root.AggregatedScriptEvents)).Append(' ')
                .Append(CSoundCase.Flag(part.PassCollisions)).Append(' ')
                .Append(CSoundCase.Flag(part.VolumeDetectActive)).Append(' ')
                .Append(part.CollisionSoundType.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(strikes.Count.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(others.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');

            text.Append("cpart struck ").Append(part.LocalId.ToString(CultureInfo.InvariantCulture))
                .Append(' ').Append(part.UUID).Append(' ')
                .Append(Mask(part.AggregatedScriptEvents)).Append(' ')
                .Append(part.ParentID.ToString(CultureInfo.InvariantCulture)).Append(' ')
                .Append(part.LinkNum.ToString(CultureInfo.InvariantCulture)).Append('\n');

            // The root's own row, and only when the root is not the struck part:
            // the `crase` row carries the root's mask and the struck row carries
            // the root's local id as its parent, but neither carries the root's
            // uuid, which the replay needs to build the one group the two share.
            if (root.LocalId != part.LocalId)
            {
                text.Append("cpart root ").Append(root.LocalId.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(root.UUID).Append(' ')
                    .Append(Mask(root.AggregatedScriptEvents)).Append(' ')
                    .Append(root.ParentID.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(root.LinkNum.ToString(CultureInfo.InvariantCulture)).Append('\n');
            }

            foreach (RaiseOther other in others)
            {
                text.Append("cpart other ").Append(other.Id.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(other.Uuid).Append(' ')
                    .Append(Mask(other.Part.AggregatedScriptEvents)).Append(' ')
                    .Append(other.Part.ParentID.ToString(CultureInfo.InvariantCulture)).Append(' ')
                    .Append(other.Part.LinkNum.ToString(CultureInfo.InvariantCulture)).Append('\n');
            }

            for (int i = 0; i < strikes.Count; i++)
            {
                RaiseStrike strike = strikes[i];
                text.Append("cstrike ").Append(i.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(strike.Colliders.Length.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(strike.Resolving.ToString(CultureInfo.InvariantCulture));
                foreach (var collider in strike.Colliders)
                {
                    text.Append(' ').Append(collider.id.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(FloatBits(collider.speed))
                        .Append(' ').Append(FloatBits(collider.pos.Item1))
                        .Append(' ').Append(FloatBits(collider.pos.Item2))
                        .Append(' ').Append(FloatBits(collider.pos.Item3));
                }
                text.Append('\n');

                foreach (ColliderCall call in strike.Calls)
                {
                    text.Append("craise ").Append(i.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(call.Seq.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(call.Kind).Append(' ')
                        .Append(call.Dest.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(call.Colliders.Count.ToString(CultureInfo.InvariantCulture));
                    foreach (DetectedObject detected in call.Colliders)
                        text.Append(' ').Append(detected.keyUUID);
                    text.Append('\n');
                }

                text.Append("cstate ").Append(i.ToString(CultureInfo.InvariantCulture))
                    .Append(' ').Append(strike.LastColliders.Count.ToString(CultureInfo.InvariantCulture));
                foreach (uint id in strike.LastColliders)
                    text.Append(' ').Append(id.ToString(CultureInfo.InvariantCulture));
                text.Append(' ').Append(CSoundCase.Flag(strike.LastLandCollide)).Append('\n');

                // The part this probe took out of the scene graph after this
                // update, if it took one out. It rides here and not among the
                // `cpart` rows because the two lists answer different questions:
                // a `cpart other` row says what the case added, and this says
                // when it stopped being there.
                foreach ((int afterStrike, uint localId) in removed)
                {
                    if (afterStrike != i)
                        continue;
                    text.Append("cremove ").Append(i.ToString(CultureInfo.InvariantCulture))
                        .Append(' ').Append(localId.ToString(CultureInfo.InvariantCulture)).Append('\n');
                }
            }
        }

        static string Mask(scriptEvents value) => ((ulong)value).ToString(CultureInfo.InvariantCulture);
    }

    /// A part a probe's updates may name, held so the recording can read its
    /// mask back off the part rather than off what the case asked for.
    sealed class RaiseOther
    {
        internal uint Id { get; }
        internal UUID Uuid { get; }
        internal SceneObjectPart Part { get; }

        internal RaiseOther(uint id, UUID uuid, SceneObjectPart part)
        {
            Id = id;
            Uuid = uuid;
            Part = part;
        }
    }

    /// One `PhysicsCollision` call and everything the pin produced from it: the
    /// sink's calls sliced out of the probe's call list, the update's ids, and
    /// the two state fields 3127-3128 committed.
    sealed class RaiseStrike
    {
        internal List<ColliderCall> Calls { get; }
        internal (uint id, float speed, (float, float, float) pos)[] Colliders { get; }
        internal List<uint> LastColliders { get; }
        internal bool LastLandCollide { get; }
        internal int Resolving { get; }

        internal RaiseStrike(
            List<ColliderCall> calls,
            (uint id, float speed, (float, float, float) pos)[] colliders,
            List<uint> lastColliders, bool lastLandCollide, int resolving)
        {
            Calls = calls;
            Colliders = colliders;
            LastColliders = lastColliders;
            LastLandCollide = lastLandCollide;
            Resolving = resolving;
        }
    }

    /// One notification the pin made: which of the three delegates fired, the
    /// local id it notified, and the `ColliderArgs` it built. `Seq` counts
    /// calls across all three, so the order 3102, 3104 and 3110 put them in is
    /// recorded and not merely implied by three separate lists.
    sealed class ColliderCall
    {
        internal int Seq { get; }
        internal string Kind { get; }
        internal uint Dest { get; }
        internal List<DetectedObject> Colliders { get; }

        internal ColliderCall(int seq, string kind, uint dest, List<DetectedObject> colliders)
        {
            Seq = seq;
            Kind = kind;
            Dest = dest;
            Colliders = colliders;
        }
    }

    /// The recording sink: the three `EventManager` notifications
    /// `PhysicsCollision` reaches through `SendCollisionEvent`, subscribed as
    /// `SceneObjectPart` reaches them and recording what they carry.
    sealed class RecordingCollider
    {
        internal int Seq;
        internal readonly List<ColliderCall> Calls = new();

        internal void Start(uint localID, ColliderArgs colliders) => Add("start", localID, colliders);
        internal void Colliding(uint localID, ColliderArgs colliders) => Add("collision", localID, colliders);
        internal void End(uint localID, ColliderArgs colliders) => Add("end", localID, colliders);

        void Add(string kind, uint localID, ColliderArgs colliders)
        {
            Seq++;
            Calls.Add(new ColliderCall(Seq, kind, localID, new List<DetectedObject>(colliders.Colliders)));
        }
    }

    /// The reflection read half of `Set` below: the stamp fields are private,
    /// and a recording that cannot read them back cannot prove what the pin
    /// wrote.
    static object Get(object target, string name)
    {
        for (Type type = target.GetType(); type != null; type = type.BaseType)
        {
            FieldInfo field = type.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.DeclaredOnly);
            if (field == null)
                continue;
            return field.GetValue(target);
        }
        throw new InvalidOperationException(name + " is missing");
    }

    static object NewPrim(RecordingBackend backend, uint id)
    {
        Type primType = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltPrim");
        if (primType == null)
            throw new InvalidOperationException("JoltPrim is missing");
        object prim = RuntimeHelpers.GetUninitializedObject(primType);
        Set(prim, "_backend", backend);
        Set(prim, "_body", new BodyId(id));
        Set(prim, "_isPhysical", false);
        Set(prim, "_subscribedMs", 0);
        Set(prim, "_isVolumeDetect", false);
        primType.GetProperty("LocalID").SetValue(prim, id);
        return prim;
    }

    // Q152: an avatar actor is a JoltCharacter, uninitialized for the same
    // reason the prim is. DispatchContacts reads nothing off it but
    // SubscribedEvents (JoltCharacter.cs 438, `_subscribedMs > 0`) and
    // SendCollisionUpdate (PhysicsActor.cs 358-361, the event invoke), and
    // _frameAvatars is keyed by LocalID off it (JoltScene.cs 3292). Its body,
    // backend and capsule fields stay null: no path in the dispatch touches
    // them, and IsBodyAwake is the only backend call the frame makes.
    static object NewCharacter(RecordingBackend backend, uint id)
    {
        Type characterType = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltCharacter");
        if (characterType == null)
            throw new InvalidOperationException("JoltCharacter is missing");
        object character = RuntimeHelpers.GetUninitializedObject(characterType);
        Set(character, "_backend", backend);
        Set(character, "_subscribedMs", 0);
        // PhysicsActor.m_baseLocalID, which the inherited LocalID property reads
        // (PhysicsActor.cs 262-266). JoltCharacter does not override it.
        Set(character, "m_baseLocalID", id);
        return character;
    }

    // Q152: the plane is ScenePresence's, not the dispatcher's, so the recording
    // runs the pin's own PhysicsCollisionUpdate on a presence wired to the
    // character's collision event. The presence is uninitialized like the rest,
    // and every field the method reads is set here. The two helpers it calls
    // before the plane are inert on a bare scene: UpdateSoftLink returns unless
    // EnableStandingRiderCrossing is on (Scene.cs 249, default false), and
    // RaiseCollisionScriptEvents' whole body sits in a try/catch { }
    // (ScenePresence.cs 7216-7357), so neither can undo the plane already
    // written at 5726-5733.
    static ScenePresence NewPresence(Scene scene, Actor actor)
    {
        var presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        // EntityBase.m_scene (EntityBase.cs 43), which the damage walk reads
        // through Scene.GetSceneObjectPart (5770).
        Set(presence, "m_scene", scene);
        // The two collections the script-event half touches, both starting empty
        // as their initializers do (300 and 345).
        Set(presence, "m_attachments", new List<SceneObjectGroup>());
        Set(presence, "m_lastColliders", new List<uint>());
        // UpdateSoftLink(coldata, RideOnClock()) evaluates its argument before
        // the call, and the property's initializer did not run (5564).
        SetProperty(presence, "RideOnClock", (Func<double>)(() => 0.0));
        // The field initializer at 311 did not run either, so an uninitialized
        // presence would read (0,0,0,0) rather than unit W before the first call.
        Set(presence, "CollisionPlane", OpenMetaverse.Vector4.UnitW);
        // The early return at 5697-5702. m_inTransit defaults to false and the
        // property's setter would touch the agent-control flags, so the field is
        // set and the setter is not called.
        SetProperty(presence, "IsChildAgent", false);
        Set(presence, "m_inTransit", false);
        // The protected-avatar branch (5738-5739). m_invulnerable's initializer
        // is true (598) and did not run, so the case says which it wants; its
        // setter would heal the presence, which the damage walk then reads.
        Set(presence, "m_invulnerable", actor.Invulnerable);
        SetProperty(presence, "IsViewerUIGod", actor.ViewerGod);
        // Read the branch back off the presence and compare it with what the case
        // asked for. IsViewerUIGod is a plain settable property (125), so this is
        // the one member of the branch whose absence would not throw anywhere
        // else: unset, it reads false, the pin falls through to the damage walk,
        // and avatar-viewer-god records the same frame as avatar-unprotected.
        if (presence.IsViewerUIGod != actor.ViewerGod)
            throw new InvalidOperationException(
                $"IsViewerUIGod reads {presence.IsViewerUIGod} after being set to {actor.ViewerGod}");
        // ApplyDamage reads Health (5823) and writes it (5829). Its initializer
        // did not run, so a bare presence would start at 0 and the first entry
        // would kill it and reach ControllingClient, which this case does not
        // build. 100 is the field's own default (health.rs records 148).
        Set(presence, "m_health", 100.0f);
        return presence;
    }

    /// `JoltScene._avatars`, the dictionary `_frameAvatars` is rebuilt from
    /// (3285-3293), keyed by the backend handle.
    static IDictionary Avatars(JoltScene scene)
    {
        FieldInfo field = typeof(JoltScene).GetField("_avatars", BindingFlags.Instance | BindingFlags.NonPublic);
        if (field == null)
            throw new InvalidOperationException("_avatars is missing");
        return (IDictionary)field.GetValue(scene);
    }

    /// `JoltScene._frameAvatars` (318), by LocalID, which DispatchContacts
    /// rebuilds at the top of every call from the subscribed characters.
    static IDictionary FrameAvatars(JoltScene scene)
    {
        FieldInfo field = typeof(JoltScene).GetField("_frameAvatars", BindingFlags.Instance | BindingFlags.NonPublic);
        if (field == null)
            throw new InvalidOperationException("_frameAvatars is missing");
        return (IDictionary)field.GetValue(scene);
    }

    /// JoltScene.cs 3716 passes the literal 25 to `TopColliders`. There is no
    /// named constant to read, so the guard carries the literal and names the
    /// line; `GetTopColliders` refuses to write a list that passed it.
    const int TopColliderCap = 25;

    // Q144: IsVolumeDetectPart is (_linkRoot ?? this)._isVolumeDetect
    // (JoltPrim.cs 2271), so a welded child's detector flag is its root's.
    // WireLinkRoots points the described children at their roots and refuses
    // the case when the flag it records did not come through the wiring: the
    // child's own field stays false and the root's carries true, which is the
    // only way a recording can name a detector the child does not itself hold.
    static void WireLinkRoots(SortedDictionary<uint, object> actors, Dictionary<uint, Actor> described)
    {
        foreach (KeyValuePair<uint, Actor> entry in described)
        {
            Actor actor = entry.Value;
            if (actor.LinkRoot == 0)
                continue;
            if (!actors.TryGetValue(actor.LinkRoot, out object root))
                throw new InvalidOperationException(
                    $"actor {actor.Id} links to {actor.LinkRoot}, which the case does not create");
            Set(actors[entry.Key], "_linkRoot", root);
            if (GetField(actors[entry.Key], "_isVolumeDetect"))
                throw new InvalidOperationException($"actor {actor.Id} carries its own detector flag as well as its root's");
            if (!GetField(root, "_isVolumeDetect"))
                throw new InvalidOperationException($"actor {actor.Id}'s root {actor.LinkRoot} carries no detector flag");
            if (!DetectorOf(actors[entry.Key]))
                throw new InvalidOperationException($"actor {actor.Id} does not resolve its detector flag through its root");
        }
    }

    static bool DetectorOf(object prim)
    {
        PropertyInfo property = prim.GetType().GetProperty(
            "IsVolumeDetectPart", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (property == null)
            throw new InvalidOperationException("JoltPrim has no IsVolumeDetectPart");
        return (bool)property.GetValue(prim);
    }

    static bool GetField(object target, string name)
    {
        for (Type type = target.GetType(); type != null; type = type.BaseType)
        {
            FieldInfo field = type.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.DeclaredOnly);
            if (field == null)
                continue;
            return (bool)field.GetValue(target);
        }
        throw new InvalidOperationException(name + " is missing");
    }

    static void InvokeDispatch(JoltScene scene, ContactReport[] reports, bool overflow, bool merge)
    {
        MethodInfo method = typeof(JoltScene).GetMethod("DispatchContacts", BindingFlags.Instance | BindingFlags.NonPublic);
        if (method == null)
            throw new InvalidOperationException("DispatchContacts is missing");
        try
        {
            method.Invoke(scene, new object[] { reports, reports.Length, overflow, merge });
        }
        catch (TargetInvocationException exception)
        {
            throw exception.InnerException ?? exception;
        }
    }

    static IDictionary Parts(Scene scene)
    {
        object graph = typeof(Scene).GetProperty("SceneGraph").GetValue(scene);
        FieldInfo field = graph.GetType().GetField("m_scenePartsByLocalID", BindingFlags.Instance | BindingFlags.NonPublic);
        if (field == null)
            throw new InvalidOperationException("m_scenePartsByLocalID is missing");
        return (IDictionary)field.GetValue(graph);
    }

    static IDictionary Prims(JoltScene scene)
    {
        PropertyInfo property = typeof(JoltScene).GetProperty("Prims", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        return (IDictionary)property.GetValue(scene);
    }

    static HashSet<uint> Tracked(JoltScene scene)
    {
        object tracker = typeof(JoltScene).GetField("_collisions", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(scene);
        PropertyInfo property = tracker.GetType().GetProperty("CollidedLastFrame", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        return (HashSet<uint>)property.GetValue(tracker);
    }

    static IDictionary Current(JoltScene scene)
    {
        object tracker = typeof(JoltScene).GetField("_collisions", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(scene);
        PropertyInfo property = tracker.GetType().GetProperty("Current", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        return (IDictionary)property.GetValue(tracker);
    }

    static double MinRepeat()
    {
        Type tracker = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.CollisionFrameTracker");
        FieldInfo field = tracker.GetField("MinRepeatSeconds", BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public);
        return (double)field.GetValue(null);
    }

    static void Set(object target, string name, object value)
    {
        for (Type type = target.GetType(); type != null; type = type.BaseType)
        {
            FieldInfo field = type.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.DeclaredOnly);
            if (field == null)
                continue;
            field.SetValue(target, value);
            return;
        }
        throw new InvalidOperationException(name + " is missing");
    }

    // Q152: the property form of Set, and deliberately not a `?.` chain. Every
    // other member this oracle reaches for throws when it is gone; a null-
    // conditional assignment swallows the miss and the case runs on without the
    // thing it was meant to set, which is a green recording of the wrong case.
    static void SetProperty(object target, string name, object value)
    {
        PropertyInfo property = target.GetType().GetProperty(
            name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (property == null)
            throw new InvalidOperationException(name + " is missing");
        property.SetValue(target, value);
    }

    static string FloatBits(float value)
        => unchecked((uint)BitConverter.SingleToInt32Bits(value)).ToString("X8", CultureInfo.InvariantCulture);

    static string DoubleBits(double value)
        => unchecked((ulong)BitConverter.DoubleToInt64Bits(value)).ToString("X16", CultureInfo.InvariantCulture);

    sealed class Actor
    {
        internal uint Id;
        internal bool Subscribed;
        internal bool Physical;
        internal bool Awake;
        /// `JoltPrim._isVolumeDetect`, the flag `IsVolumeDetectPart` reads.
        internal bool VolumeDetect;
        /// The LocalID whose `_isVolumeDetect` this prim resolves through
        /// (`IsVolumeDetectPart`, JoltPrim.cs 2271), or 0 for a prim of its own.
        internal uint LinkRoot;
        /// Q152: the id resolves through `JoltScene._frameAvatars`
        /// (3287-3292), a subscribed `JoltCharacter`, and therefore not through
        /// `_prims` or `_framePrims`.
        internal bool Avatar;
        /// Q152: `ScenePresence.Invulnerable`'s backing field, whose initializer
        /// is true (598) and which an uninitialized presence does not run. The
        /// protected-avatar branch is 5738-5739.
        internal bool Invulnerable = true;
        /// Q152: the other half of that branch, `ScenePresence.IsViewerUIGod`
        /// (125), which defaults to false.
        internal bool ViewerGod;

        internal static Actor Make(
            uint id, bool subscribed, bool physical, bool awake,
            bool volumeDetect = false, uint linkRoot = 0, bool avatar = false,
            bool invulnerable = true, bool viewerGod = false)
            => new Actor
            {
                Id = id,
                Subscribed = subscribed,
                Physical = physical,
                Awake = awake,
                VolumeDetect = volumeDetect,
                LinkRoot = linkRoot,
                Avatar = avatar,
                Invulnerable = invulnerable,
                ViewerGod = viewerGod,
            };
    }

    /// Q152: a prim the case registers in the scene so the damage walk's part
    /// lookup (ScenePresence.cs 5761-5763) resolves it. `Damage` above zero is
    /// the branch that deletes the whole group on contact, whatever the relative
    /// speed is, which is what makes the protected-avatar branch observable: it
    /// returns at 5738-5739 before that walk, so a protected avatar leaves the
    /// group alone and an unprotected one deletes it.
    internal struct StruckPart
    {
        internal uint LocalId;
        internal float Damage;

        internal static StruckPart Make(uint localId, float damage)
            => new StruckPart { LocalId = localId, Damage = damage };
    }

    sealed class Contact
    {
        internal ContactPhase Phase;
        internal uint ChildA;
        internal uint UserA;
        internal uint ChildB;
        internal uint UserB;
        /// Q152: `ContactReport.BodyA.IsValid` and `BodyB.IsValid`
        /// (`IPhysicsBackend.cs` 53). The backend reports an avatar's own
        /// contact with the avatar as side A and no body, so an avatar side is
        /// the side whose body is invalid (`JoltScene.cs` 3351, 3359).
        internal bool BodyA = true;
        internal bool BodyB = true;
        internal float Px, Py, Pz, Nx, Ny, Nz, Speed;

        internal static Contact Make(ContactPhase phase, uint childA, uint userA, uint childB, uint userB,
            float px, float py, float pz, float nx, float ny, float nz, float speed,
            bool bodyA = true, bool bodyB = true)
            => new Contact
            {
                Phase = phase,
                ChildA = childA,
                UserA = userA,
                ChildB = childB,
                UserB = userB,
                BodyA = bodyA,
                BodyB = bodyB,
                Px = px,
                Py = py,
                Pz = pz,
                Nx = nx,
                Ny = ny,
                Nz = nz,
                Speed = speed,
            };

        internal ContactReport Report()
            => new ContactReport
            {
                BodyA = BodyA ? new BodyId(1) : BodyId.Invalid,
                BodyB = BodyB ? new BodyId(1) : BodyId.Invalid,
                ChildUserDataA = ChildA,
                UserDataA = UserA,
                ChildUserDataB = ChildB,
                UserDataB = UserB,
                Point = new System.Numerics.Vector3(Px, Py, Pz),
                Normal = new System.Numerics.Vector3(Nx, Ny, Nz),
                RelativeSpeed = Speed,
                Phase = Phase,
            };

        internal void Write(StringBuilder text)
        {
            text.Append("contact ").Append(PhaseName()).Append(' ');
            text.Append(ChildA.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(UserA.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(ChildB.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(UserB.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(BodyA ? "1" : "0").Append(' ').Append(BodyB ? "1" : "0").Append(' ');
            text.Append(FloatBits(Px)).Append(' ').Append(FloatBits(Py)).Append(' ').Append(FloatBits(Pz)).Append(' ');
            text.Append(FloatBits(Nx)).Append(' ').Append(FloatBits(Ny)).Append(' ').Append(FloatBits(Nz)).Append(' ');
            text.Append(FloatBits(Speed)).Append('\n');
        }

        string PhaseName()
        {
            if (Phase == ContactPhase.Begin)
                return "begin";
            if (Phase == ContactPhase.Persist)
                return "persist";
            if (Phase == ContactPhase.End)
                return "end";
            throw new InvalidOperationException("unknown contact phase");
        }
    }

    sealed class Frame
    {
        internal double Time;
        internal bool Merge;
        internal bool Overflow;
        internal Actor[] Actors;
        internal Contact[] Contacts;

        internal static Frame Make(double time, bool merge, bool overflow, Actor[] actors, params Contact[] contacts)
            => new Frame { Time = time, Merge = merge, Overflow = overflow, Actors = actors, Contacts = contacts ?? Array.Empty<Contact>() };
    }

    sealed class Collider
    {
        internal uint Id;
        internal float Px, Py, Pz, Nx, Ny, Nz, Speed, Penetration;
        internal bool Feet;

        internal static Collider From(uint id, ContactPoint point)
            => new Collider
            {
                Id = id,
                Px = point.Position.X,
                Py = point.Position.Y,
                Pz = point.Position.Z,
                Nx = point.SurfaceNormal.X,
                Ny = point.SurfaceNormal.Y,
                Nz = point.SurfaceNormal.Z,
                Speed = point.RelativeSpeed,
                Penetration = point.PenetrationDepth,
                Feet = point.CharacterFeet,
            };

        internal void Write(StringBuilder text, string label)
        {
            text.Append(label).Append(' ').Append(Id.ToString(CultureInfo.InvariantCulture)).Append(' ');
            text.Append(FloatBits(Px)).Append(' ').Append(FloatBits(Py)).Append(' ').Append(FloatBits(Pz)).Append(' ');
            text.Append(FloatBits(Nx)).Append(' ').Append(FloatBits(Ny)).Append(' ').Append(FloatBits(Nz)).Append(' ');
            text.Append(FloatBits(Speed)).Append(' ').Append(Feet ? "1" : "0").Append('\n');
        }
    }

    sealed class Sent
    {
        internal uint Prim;
        /// Q152: the recipient resolved as a character, so its contacts carry
        /// the report's feet flag rather than the prim constructor's true.
        internal bool Avatar;
        internal List<Collider> Colliders;

        internal static Sent Copy(uint prim, bool avatar, CollisionEventUpdate update)
        {
            var sent = new Sent { Prim = prim, Avatar = avatar, Colliders = new List<Collider>() };
            foreach (KeyValuePair<uint, ContactPoint> kv in update.m_objCollisionList)
                sent.Colliders.Add(Collider.From(kv.Key, kv.Value));
            return sent;
        }
    }

    sealed class RecordingSound : ISoundModule
    {
        internal int Plays;
        /// Q611: every `TriggerCollisionSound` call with its full argument
        /// list, in call order. `Plays` counts the same calls; the list keeps
        /// the arguments so a recording proves what was sent, not only that
        /// something was.
        internal readonly List<SoundCall> Calls = new();
        public float MaxDistance => 0f;
        public void PlayAttachedSound(UUID soundID, UUID ownerID, UUID objectID, double gain, OpenMetaverse.Vector3 position, byte flags) { }
        public void TriggerSound(UUID soundId, UUID ownerID, UUID objectID, UUID parentID, double gain, OpenMetaverse.Vector3 position, ulong handle) { }
        public void TriggerCollisionSound(UUID soundId, UUID ownerID, UUID objectID, UUID parentID, double gain, OpenMetaverse.Vector3 position, ulong handle)
        {
            Calls.Add(new SoundCall(soundId, ownerID, objectID, parentID, gain, position, handle));
            Plays++;
        }
        public void StopSound(UUID objectID) { }
        public void StopSound(SceneObjectPart sop) { }
        public void PreloadSound(UUID objectID, UUID soundID) { }
        public void PreloadSound(SceneObjectPart sop, UUID soundID) { }
        public void LoopSound(UUID objectID, UUID soundID, double gain, bool isMaster, bool isSlave) { }
        public void LoopSound(SceneObjectPart sop, UUID soundID, double gain, bool isMaster, bool isSlave) { }
        public void SendSound(UUID objectID, UUID sound, double volume, bool triggered, byte flags, bool useMaster, bool isMaster) { }
        public void SendSound(SceneObjectPart sop, UUID sound, double volume, bool triggered, byte flags, bool useMaster, bool isMaster) { }
        public void TriggerSoundLimited(UUID objectID, UUID sound, double volume, OpenMetaverse.Vector3 min, OpenMetaverse.Vector3 max) { }
        public void SetSoundQueueing(UUID objectID, bool shouldQueue) { }
    }
}
