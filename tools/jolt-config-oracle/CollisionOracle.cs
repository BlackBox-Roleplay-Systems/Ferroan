// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Calls pinned JoltScene.DispatchContacts (JoltScene.cs 3253-3416) and the
// collision sound gate (SceneObjectPart.cs 3036-3062). Prim actors are
// uninitialized and carry no body the backend created. IsBodyAwake is the
// only backend call. Script events are not subscribed.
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
            var colliders = new List<Collider>();
            foreach (KeyValuePair<uint, ContactPoint> kv in update.m_objCollisionList)
                colliders.Add(Collider.From(kv.Key, kv.Value));
            foreach (Collider collider in colliders.OrderBy(collider => collider.Id))
                collider.Write(text, "held");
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
            foreach (Collider collider in sent.Colliders.OrderBy(collider => collider.Id))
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
        public float MaxDistance => 0f;
        public void PlayAttachedSound(UUID soundID, UUID ownerID, UUID objectID, double gain, OpenMetaverse.Vector3 position, byte flags) { }
        public void TriggerSound(UUID soundId, UUID ownerID, UUID objectID, UUID parentID, double gain, OpenMetaverse.Vector3 position, ulong handle) { }
        public void TriggerCollisionSound(UUID soundId, UUID ownerID, UUID objectID, UUID parentID, double gain, OpenMetaverse.Vector3 position, ulong handle)
        {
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
