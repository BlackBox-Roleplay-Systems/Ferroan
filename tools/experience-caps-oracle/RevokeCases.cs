// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q721 capture (P5.52a): the revocation walk
// `ExperienceModule.UpdateScriptExperiencePerms` (656-699) and the grant end
// `EndExperienceGrant` (701-719) at Pin10 `7dbaf74dd6`, recorded over the three
// causes that reach it and over the state the third cause defers.
//
// A row is one placed scene, its drives and the whole of what the drives left.
// The place is asserted before anything is recorded — the presence resolves
// through the pin's own `GetScenePresence`, every placed group is visited by the
// pin's own `Scene.ForEachSOG` and reads back the four words it was given off
// the pin's own `SceneObjectGroup`, and every placed item resolves through the
// part's own inventory lookup — so a placement that did not take fails the run
// instead of answering the empty document a row means to record.
//
// What is the pin's and what is stood in:
//
//   the walk      `UpdateScriptExperiencePerms` and `EndExperienceGrant` are the
//                 pin's own code, reached the way a region reaches it. The
//                 parcel cause is raised through the pin's own
//                 `EventManager.TriggerAvatarEnteringNewParcel` (2062), which
//                 `AddRegion` 75 subscribes and whose handler 78-81 calls the
//                 walk with `via_agent` false. The block cause is the pin's own
//                 public `SetExperiencePermissions` (367-387), which is the
//                 pin's own caller of the walk at 382 with `via_agent` true.
//   the cache     Every fill is the pin's own `OnNewClient` (113-116) over the
//                 stub service's data, triggered rather than written by
//                 reflection. Only the reading of `m_ExperiencePermissions` back
//                 out is a reflection, and it is a read: the cache the walk's
//                 664 line reads is the cache the pin's own fill stored.
//   the land      `ILandChannel` and `ILandObject` are stood in, because 658
//                 asks the channel for the avatar's parcel and a bare scene has
//                 no terrain module. The stand-in answers the one overload the
//                 walk calls — `GetLandObject(Vector3)`, the 64 declaration —
//                 and throws by name on every other member of the interface, the
//                 four other `GetLandObject` overloads among them, the way
//                 `ClientProxy` answers `AgentId` and refuses the rest. The
//                 `LandData` it carries is the pin's own class and its rows are
//                 the pin's own `LandAccessEntry`.
//   the items     `SceneObjectGroup` and `SceneObjectPart` are the pin's own
//                 classes, placed in the pin's own `EntityManager` by reflection
//                 because the alternative — `Scene.AddNewSceneObject`
//                 (2839-2848) — raises `TriggerObjectAddedToScene` at 2843 and
//                 hands the group to `SceneGraph.AddSceneObject` (444), which
//                 ends in `StartParcelTracking` at its 531: a parcel crossing
//                 and an event no revocation row wants in its record. The grant
//                 words 675, 682 and 718 read are set on the item the way Q809's
//                 replay injects one and the way `ApiCallRig.Grant` does.
//   the scripts   `IScriptModule` is stood in so 710-716's post to *every* module
//                 is witnessed per module rather than assumed, and
//                 `IAttachmentsModule` so 695's detach is recorded with the
//                 arguments the pin passed rather than only the fact that it ran.
//   the presence  The scene holds the pin's own uninitialised `ScenePresence`
//                 `Harness.AddPresence` builds, and two of its words are set
//                 before a row drives, both through public setters and both
//                 beside the line that reads them. 658 reads
//                 `avatar.AbsolutePosition`: an uninitialised presence answers
//                 `Vector3.Zero` there rather than throwing — `PhysicsActor`
//                 null, `ParentPart` null, the 786-823 getter falling through to
//                 `m_pos` at 822 — and the 824-849 setter writes `m_pos` at
//                 842-843 while `ParentID == 0` and ends in
//                 `TriggerScenePresenceUpdated()` at 848, which is
//                 `m_scene?.EventManager…` and so raises nothing on an object
//                 whose `m_scene` is null. 664, 675 and 682 read
//                 `avatar.UUID`, which on an uninitialised object answers
//                 `UUID.Zero`: a value no grant carries, so every comparison
//                 would be false and every row would record "nothing revoked"
//                 for a reason that has nothing to do with the lists. Neither
//                 word needs reflection; both are asserted after the set.
//
// The third cause — a change to the estate's lists or to the parcel's access
// rows — has no trigger at all: both lists are read fresh at 660 and 662 inside
// every call, and the only production raiser of `TriggerAvatarEnteringNewParcel`
// is `LandManagementModule.EventManagerOnClientMovement` (536-554, the raise at
// 550-551), which is movement-driven. Those rows are recorded as a measured
// position rather than smoothed over: the lists change, the row records that
// nothing was raised, that nothing asked the land channel and that nothing was
// cleared, and then the parcel event is raised and the walk reads the new lists.
//
// Two rows drive the private walk by reflection, and each says so in its label,
// its note and its drive's kind. One needs a state no public caller reaches:
// 664's cache still answering allowed while `via_agent` is true, which the block
// cause cannot produce because 375 writes the `false` before 382's walk and 664
// reads only the `true` entries. It witnesses what 682 does and does not reach;
// the state beside it, with the entry gone, is reachable through the public block
// and is recorded as its own row. The other needs a scene with no land channel,
// which no row with a parcel drive may have: the trigger's catch is what swallows
// the throw, and driving the walk directly is the only witness of which half of
// that silence is the trigger's and which is the walk's.

using System.Reflection;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.ExperienceCapsOracle;

/// <summary>
/// The ids the revoke rows place, fixed rather than random.
///
/// `SceneObjectPart`'s five-argument constructor (478-505) sets
/// `UUID = UUID.Random()`, and the walk carries `part.UUID` to 718's
/// `TriggerExperiencePermissionsRevoked` first argument, so an id the pin drew
/// per run could not be recorded byte for byte. Each id is set before its group
/// is built, because `SceneObjectGroup(part)`'s `SetRootPart` (2889-2901) adds
/// the part under the UUID it then carries.
/// </summary>
static class RevokeIds
{
    /// <summary>Three group ids, each also the id of its root part.</summary>
    public static readonly UUID[] Groups =
    [
        UUID.Parse("a1000000-0000-4000-8000-000000000001"),
        UUID.Parse("a1000000-0000-4000-8000-000000000002"),
        UUID.Parse("a1000000-0000-4000-8000-000000000003"),
    ];

    /// <summary>Six item ids.</summary>
    public static readonly UUID[] Items =
    [
        UUID.Parse("b2000000-0000-4000-8000-000000000001"),
        UUID.Parse("b2000000-0000-4000-8000-000000000002"),
        UUID.Parse("b2000000-0000-4000-8000-000000000003"),
        UUID.Parse("b2000000-0000-4000-8000-000000000004"),
        UUID.Parse("b2000000-0000-4000-8000-000000000005"),
        UUID.Parse("b2000000-0000-4000-8000-000000000006"),
    ];

    /// <summary>The local land id a parcel drive's own caller passes.</summary>
    public const int LocalLandId = 1;

    /// <summary>The region id a parcel drive's own caller passes.</summary>
    public static readonly UUID RegionId = UUID.Parse("c3000000-0000-4000-8000-000000000001");
}

/// <summary>One parcel access row, the three fields 662 reads.</summary>
sealed class RevokeAccess
{
    /// <summary>
    /// The row's `AgentID`. 662 selects this field and 666 intersects the
    /// selection with the avatar's allowed *experience* ids, so a row admits an
    /// experience only when this field carries the experience id.
    /// </summary>
    public UUID Agent = UUID.Zero;

    /// <summary>The row's `Flags`, which 662 compares by equality against 8.</summary>
    public int Flags;

    /// <summary>The row's `Expires`, which 662 never reads.</summary>
    public int Expires;
}

/// <summary>The estate's three lists and the parcel's access rows as one state.</summary>
sealed class RevokeLists
{
    public List<UUID> Allowed = [];
    public List<UUID> Key = [];
    public List<UUID> Blocked = [];
    public List<RevokeAccess> Access = [];
}

/// <summary>One write the permission cache took before the drive.</summary>
sealed class RevokeCacheWrite
{
    /// <summary>
    /// `fill`, the pin's own `OnNewClient` 113-116 over the service's data.
    /// Every row in this capture fills that way; the field exists so the record
    /// names the path rather than leaving it to the reader.
    /// </summary>
    public string Kind = "fill";

    public UUID Agent = Rows.AgentA;

    /// <summary>The entry the fill stores, experience id to allow.</summary>
    public Dictionary<UUID, bool> Permissions = new();
}

/// <summary>One placed group, and the items whose grant words the walk reads.</summary>
sealed class RevokeGroup
{
    public UUID Group = RevokeIds.Groups[0];

    /// <summary>
    /// The group's local id. `EntityManager.Add` 46 keys the scene's double
    /// dictionary on the UUID first and the local id second
    /// (`DoubleDictionaryThreadAbortSafe` 36-37), and the `GetArray` 348-359
    /// that `GetEntities` 91-94 hands `SceneGraph.ForEachSOG` at its 1427 reads
    /// only the UUID-keyed one, so two groups sharing a local id would both
    /// survive the walk; each row gives them their own, so the placement is what
    /// the pin's own entity manager expects of both keys.
    /// </summary>
    public int LocalId = 1;

    public UUID Owner = Rows.AgentA;

    /// <summary>691's first conjunct.</summary>
    public bool Attachment;

    /// <summary>691's second conjunct and 695's argument.</summary>
    public UUID AttachedExperience = UUID.Zero;

    public List<RevokeItem> Items = [];
}

/// <summary>One task-inventory item and the three words 675, 682 and 718 read.</summary>
sealed class RevokeItem
{
    public UUID Item = RevokeIds.Items[0];

    /// <summary>666's intersection is tested against this field.</summary>
    public UUID Experience = UUID.Zero;

    /// <summary>675's and 682's equality against `avatar.UUID`.</summary>
    public UUID Granter = UUID.Zero;

    /// <summary>675's equality against 408628 and 682's `!= 0`.</summary>
    public int Mask;
}

/// <summary>One drive of one row.</summary>
sealed class RevokeDrive
{
    /// <summary>`parcel`, `block` or `walk`.</summary>
    public string Kind = "parcel";

    /// <summary>The experience a `block` names, or a `walk`'s third argument.</summary>
    public UUID BlockedExperience = UUID.Zero;

    /// <summary>The `allow` a `block` carries, which 375 writes and 377 branches on.</summary>
    public bool Allow;

    /// <summary>The `via_agent` a `walk` passes.</summary>
    public bool ViaAgent = true;

    /// <summary>The local land id a `parcel` drive's own caller passes.</summary>
    public int LocalLandId = RevokeIds.LocalLandId;

    /// <summary>The region id a parcel drive's own caller passes.</summary>
    public UUID RegionId = RevokeIds.RegionId;
}

/// <summary>One revocation row: a placed scene, its drives and what they left.</summary>
sealed class RevokeRow
{
    public string Label = "";
    public string Note = "";

    /// <summary>`parcel`, `block` or `lists`, the cause the row is recorded under.</summary>
    public string Cause = "parcel";

    public UUID Agent = Rows.AgentA;

    /// <summary>Whether the scene holds a presence for the agent, which 380 and the walk's own first gate read.</summary>
    public bool Presence = true;

    /// <summary>The estate lists and the parcel's rows as the module was built.</summary>
    public List<UUID> Allowed = [];
    public List<UUID> Key = [];
    public List<UUID> Blocked = [];
    public List<RevokeAccess> Access = [];

    /// <summary>The lists a cause-`lists` row changes after placement, or null.</summary>
    public RevokeLists After;

    /// <summary>The fills the permission cache took before the drive.</summary>
    public List<RevokeCacheWrite> CacheWrites = [];

    /// <summary>How many script modules the scene registers, which is 710-716's loop.</summary>
    public int ScriptModules = 1;

    /// <summary>The placed groups.</summary>
    public List<RevokeGroup> Groups = [];

    /// <summary>The drives. A row carrying two records both and one document.</summary>
    public List<RevokeDrive> Drives = [];

    /// <summary>Whether the scene answers a land lookup, which is 658's receiver.</summary>
    public bool LandChannel = true;

    /// <summary>The parcel position 658 asks the land channel for.</summary>
    public Vector3 Position = new(128f, 128f, 22.5f);

    /// <summary>What the stub service answers `UpdateExperiencePermissions` with, which is 370's branch.</summary>
    public bool UpdateResult = true;
}

/// <summary>
/// The revoke rows. Every label names the pin line the row witnesses, and every
/// note says which of the walk's own branches it exercises and which reading of
/// that line it rules out.
/// </summary>
static class RevokeRows
{
    /// <summary>
    /// The grant mask 675 compares against, under the pin's own "Todo: fix the
    /// enum and make a constant for the perm mask" (674).
    /// </summary>
    public const int GrantMask = 408628;

    /// <summary>
    /// An ordinary permission request the engine may record:
    /// `PERMISSION_TRIGGER_ANIMATION | PERMISSION_TAKE_CONTROLS |
    /// PERMISSION_DEBIT` = `0x10 | 0x04 | 0x02` = 22, transcribed with its bits
    /// named because `OpenSim.Region.ScriptEngine.Shared`, where
    /// `LSL_Constants.cs` 77-80 declares them, is not among the assemblies this
    /// tool links.
    /// </summary>
    public const int OrdinaryMask = 22;

    public static RevokeRow[] All()
    {
        var rows = new List<RevokeRow>();

        // ---- the parcel cause, reason 17 ----

        rows.Add(Row("an entry into a parcel that does not allow the experience ends the grant",
            "660 reads the estate's allowed and key lists and finds neither, 662 finds no access row and 664 finds the fill's `true`, so 666's intersection is empty; 675 matches 408628 and `avatar.UUID`, 677 finds the item's experience excluded and 678 ends it. 704 reads `via_agent` false as 17, 705 read the mask before 707-708 zeroed both words, and 718's first argument is the part's UUID — the group's, because 701 received the root part and `SetRootPart` added it under the UUID it carries.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("an entry into a parcel the estate allows leaves the grant",
            "The same walk with `Rows.First` in the estate's allowed list: 666's intersection holds the item's experience, 677 does not fire, and 682 is 675's else, so nothing is ended and nothing is posted.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            allowed: [Rows.First],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("the key list admits where the allowed list does not",
            "660 is `AllowedExperiences.Union(KeyExperiences)`, so an experience in the key list alone reaches 666's intersection and 677 does not fire. The row rules out a port that read only the allowed list.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            key: [Rows.First],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("the estate's blocked list does not subtract from the union",
            "660 names `AllowedExperiences` and `KeyExperiences` and never `BlockedExperiences`, so the estate's blocked list cannot exclude an experience the estate also allows. This row puts `Rows.First` in both lists and records that the grant stands and nothing is posted: a port reading the blocked list at 660, or subtracting it from the union, would have ended this grant at reason 17.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            allowed: [Rows.First],
            blocked: [Rows.First],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("the estate's blocked list does not add to the union",
            "The same line from the other side: `Rows.First` is in the blocked list alone, the cache still holds it as allowed, and the grant is ended at reason 17 exactly as the row with no estate lists at all ends it. The blocked list contributes to neither half of 660's union, so it cannot be the reason a grant stands or falls.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            blocked: [Rows.First],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("a parcel access row admits the experience id it carries",
            "662 selects `x.AgentID` from the rows whose `Flags` equal 8 and 666 intersects that with the avatar's allowed experience ids, so a row admits `Rows.First` only because the row's `AgentID` field carries `Rows.First`. The `expires` field is never read and this row carries a non-zero one.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            access: [Access(Rows.First, 8, 1234567)],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("an access row carrying the allow bit with another admits nothing",
            "662 is `(int)x.Flags == ACCESS_LIST_ALLOWED`, an equality and not a bit test, so a row carrying `8 | 1` is refused and 677 ends the grant at reason 17. This is the row that tells the equality apart from the bit-test reading of the same line.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            access: [Access(Rows.First, 9, 0)],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("an access row carrying 0x10 admits nothing",
            "The same equality against a flag above the allow bit: refused, and the grant ends at reason 17.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            access: [Access(Rows.First, 16, 0)],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("an access row carrying 0 admits nothing",
            "The same equality against the empty flag: refused, and the grant ends at reason 17. A parcel with no access rows at all behaves as this one does, which is why the row with no access list and this one agree.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            access: [Access(Rows.First, 0, 0)],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("an access row carrying the avatar's own id admits no experience",
            "662 selects the row's `AgentID` and 666 intersects it with the avatar's allowed *experience* ids, so a row naming the avatar rather than an experience admits nothing and the grant ends. The pin compares the two kinds of id in one field; this row records what that comparison answers when they differ.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            access: [Access(Rows.AgentA, 8, 0)],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("another avatar's grant stands on the parcel path",
            "675 and 682 both compare `item.PermsGranter == avatar.UUID`, so the second group's grant — carried by `Rows.AgentB` — is refused at 675 and again at 682, and only the driving avatar's item is ended. The walk visits both groups: the post arrives once, for the one item.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups:
            [
                Grant(0, Rows.First, Rows.AgentA, GrantMask),
                Grant(1, Rows.First, Rows.AgentB, GrantMask),
            ],
            drives: [Parcel()]));

        rows.Add(Row("an ordinary grant stands on the parcel path",
            "675's equality against 408628 refuses an item the engine recorded at another mask, and 682 is its else, so the ordinary grant survives a parcel entry however the estate stands. The row records the mask it survived at.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, OrdinaryMask)],
            drives: [Parcel()]));

        rows.Add(Row("an agent the cache does not hold loses every grant",
            "664's `ContainsKey(avatar.UUID)` is false, so `agent_allowed` is empty and 666's intersection is empty however the estate and the parcel stand. This is the pin's cold-cache reading of 664, recorded by a row with no fill.",
            "parcel",
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()]));

        rows.Add(Row("a second entry over the cleared grant posts nothing",
            "707-708 zero `PermsGranter` and `PermsMask` and leave `ExperienceID`, so the second walk's 675 equality fails on the granter and on the mask and 682 fails on `via_agent`. Two drives, one post; `cleared` holds the item's words after both, which are the words the first drive left.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel(), Parcel()]));

        rows.Add(Row("a walk that throws is swallowed by the trigger",
            "`TriggerAvatarEnteringNewParcel` 2067-2074 iterates the delegate list and catches each subscriber's throw, logging and continuing, so a walk that throws leaves no record and proves nothing about the items. This row leaves the land channel 658 reads unset and drives that one state twice. Through the trigger, which records that nothing threw out, that no post arrived, that no grant was cleared and that the land channel was never asked. Through the walk itself, by reflection, which records the throw the trigger swallowed. The pair is what makes 'swallowed' a measurement rather than an inference: the first drive alone would leave 'the trigger never called the handler' indistinguishable from 'the handler threw at 658', and the second is the only witness of which it was.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel(), Walk(UUID.Zero, viaAgent: false)],
            landChannel: false));

        // ---- the block cause, reason 4 ----

        rows.Add(Row("a block ends the grant at the grant mask",
            "367-387 is the pin's own caller: 370 branches on the service's answer, 372-373 opens the agent's entry, 375 writes the cache's `false`, 377 takes the `!allow` branch, 380 finds the presence and 382 walks with `via_agent` true and the blocked experience named. 675 matches, 677 finds the exclusion — 666's intersection is empty here on both counts, the estate and the parcel admitting nothing and 375 having taken the cache's `true` — and 704 reads `via_agent` true as 4 while 705 read the mask before 707-708 zeroed it.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second)]));

        rows.Add(Row("the estate allowing the blocked experience does not save the grant",
            "375 writes the `false` before 382's walk and 664 reads only the `true` entries, so the blocked experience is absent from 666's intersection even when the estate's allowed list names it. 677 ends the grant and 682 — 675's else — is never reached. This is the row that tells 677 and 682 apart on the block path.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            allowed: [Rows.Second],
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second)]));

        rows.Add(Row("a block ends a grant the engine recorded at another mask",
            "675's equality against 408628 refuses an ordinary mask, so 682 — reachable only for an item the mask equality refused — takes it: `via_agent` true, a non-zero blocked experience, a matching `ExperienceID`, a matching granter and a non-zero `PermsMask` all hold, and 685 ends it. 705 read the mask before 707-708 zeroed it, so the record carries 22 and the item is left at 0. The estate and the parcel admit nothing here, so this row witnesses 682 and not 677. A port that flattened the `else if` into an independent `if` ends this same item through the same branch and passes; the row that catches it is `the block branch does not run beside the mask equality`, where 675 matches and the two readings part.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            groups: [Grant(0, Rows.Second, Rows.AgentA, OrdinaryMask)],
            drives: [Block(Rows.Second)]));

        rows.Add(Row("another avatar's grant stands on the block path",
            "675 and 682 both compare the granter against the driving avatar, so `Rows.AgentB`'s grant is refused at both and only the blocked avatar's item is ended, at reason 4.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            groups:
            [
                Grant(0, Rows.Second, Rows.AgentA, GrantMask),
                Grant(1, Rows.Second, Rows.AgentB, GrantMask),
            ],
            drives: [Block(Rows.Second)]));

        rows.Add(Row("a block names one experience and ends no other",
            "675 matches, so 682 — its `else` — is never reached, and 677's exclusion does not hold the item: the estate allows `Rows.First` and 664's cache still holds it as allowed, because 375 wrote the blocked experience's `false` beside the entry rather than over it. The row records nothing posted and the grant intact, which is what tells 375's write of one experience from a write that clears the agent's whole entry.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            allowed: [Rows.First],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second)]));

        rows.Add(Row("an un-block writes the cache and walks nothing",
            "375 writes the entry the caller asked for and 377's `if (!allow)` closes, so 382 never runs: the cache answers allowed afterwards and the grant stands. The row records 377's conjunct rather than assuming it.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, false)),
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second, allow: true)]));

        rows.Add(Row("a refused block writes nothing and walks nothing",
            "370's `if (updated)` is the whole gate: a service that refuses leaves the cache as it was, and 375, 377 and 382 all sit inside it. The row records the cache unchanged and the grant standing, which is Q644's `set refused leaves the cache` seen from the walk's side.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second)],
            updateResult: false));

        rows.Add(Row("a block for an avatar the scene does not hold writes the cache and walks nothing",
            "380's `TryGetScenePresence` is the block path's gate and it closes: 375 has already written the cache's `false` and the walk never runs, so the grant stands until the avatar's next parcel entry. The row records the cache written and nothing posted.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second)],
            presence: false));

        // ---- the branch 682 reaches and the one it does not ----

        rows.Add(Row("the block branch does not run beside the mask equality",
            "682 is 675's `else`, so it is reachable only for an item the mask equality refused *and* `via_agent` true. This row holds the state that makes the two halves visible: 664's cache still answers allowed for the blocked experience, which the block cause cannot produce because 375 writes the `false` first, so 666's intersection holds the item's experience, 675 matches and 677 does not fire — and 682, beside 675 rather than after it, would have ended the grant anyway. It does not. The drive is the private walk itself, by reflection, because no public caller reaches this state; the label, this note and the drive's kind all say so. The row beside it with the entry gone is reachable through the public block and records 677 ending what 682 would.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, true)),
            allowed: [Rows.Second],
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Walk(Rows.Second, viaAgent: true)]));

        rows.Add(Row("the same walk with the cache's entry gone ends the grant through 677",
            "The state the row above holds, with 664's `true` removed so 666's intersection excludes the item's experience: 675 matches, 677 fires and the grant ends at reason 4 through 375's write rather than through 682. A port that flattened 682 into an independent `if` fails the row above and passes this one.",
            "block",
            cache: Cache(Rows.AgentA, (Rows.Second, false)),
            allowed: [Rows.Second],
            groups: [Grant(0, Rows.Second, Rows.AgentA, GrantMask)],
            drives: [Block(Rows.Second)]));

        // ---- the detach 691-697 carries ----

        rows.Add(Row("an attachment whose experience is no longer allowed is detached",
            "691's two conjuncts and 693's exclusion: the group is an attachment, its `AttachedExperienceID` is non-zero and 666's intersection excludes it, so 695 passes the walk's own `ScenePresence` — where the parameter is `IScenePresence` — and the group to the attachments module. Both legs are recorded on one row because 678 and 695 are reached by the same walk over the same state: the item's grant ends at reason 17 and the group is detached.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Attachment(0, Rows.First, GrantItem(0, Rows.First, Rows.AgentA, GrantMask))],
            drives: [Parcel()]));

        rows.Add(Row("an attachment whose experience is still allowed is not detached",
            "693's `!allowed.Contains(sog.AttachedExperienceID)` closes, so the group stands and the module is never asked. The row records the attachment intact beside an unchanged grant.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            allowed: [Rows.First],
            groups: [Attachment(0, Rows.First, GrantItem(0, Rows.First, Rows.AgentA, GrantMask))],
            drives: [Parcel()]));

        rows.Add(Row("an attachment carrying no experience is not detached",
            "691's first conjunct refuses a group that is not an attachment and its second refuses one whose `AttachedExperienceID` is zero, so 693's exclusion is tested for neither. The row carries both shapes beside a grant the walk *does* end, so the row is not vacuous: the grant on the non-attachment group ends at reason 17 and neither group is detached, which is what tells the two conjuncts apart.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups:
            [
                Attachment(0, UUID.Zero),
                Attachment(1, Rows.First, GrantItem(1, Rows.First, Rows.AgentA, GrantMask),
                    isAttachment: false),
            ],
            drives: [Parcel()]));

        // ---- cause three: a change to the lists, which raises nothing ----

        rows.Add(Row("a change to the estate's lists raises nothing and lands at the next entry",
            "Both lists are read fresh at 660 inside every call and nothing in the module raises anything on a list write, so removing the experience from the estate's allowed list raises no event, asks the land channel nothing and leaves the grant standing — and the next parcel entry ends it. The row records the quiet and then the entry in one document: the change is not lost, it is deferred to the next walk.",
            "lists",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            allowed: [Rows.First],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            after: new RevokeLists(),
            drives: [Parcel()]));

        rows.Add(Row("a change to the estate's lists that admits raises nothing and leaves the grant",
            "The same measured position in the other direction: adding `Rows.First` to the estate's allowed list raises nothing, asks the land channel nothing and clears nothing — `quiet` records the moment of the write itself — and the entry that follows then leaves the grant standing, because 666's intersection now holds it. The grant was not re-examined on the write; it was re-examined on the entry, and the write is what the entry read.",
            "lists",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            after: new RevokeLists { Allowed = [Rows.First] },
            drives: [Parcel()]));

        rows.Add(Row("a change to the parcel's access rows raises nothing and lands at the next entry",
            "662 reads the parcel's rows fresh at every call, so removing the row that admitted the experience raises nothing and leaves the grant standing until the next entry ends it.",
            "lists",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            access: [Access(Rows.First, 8, 0)],
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            after: new RevokeLists(),
            drives: [Parcel()]));

        rows.Add(Row("a change to the parcel's access rows that admits raises nothing and leaves the grant",
            "The same position from the other side: adding a row whose `AgentID` carries `Rows.First` and whose flags equal 8 raises nothing, asks the land channel nothing and clears nothing, and the entry that follows then leaves the grant standing because 666's intersection now holds it. The write is read at the entry and not at the write.",
            "lists",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            after: new RevokeLists { Access = [Access(Rows.First, 8, 0)] },
            drives: [Parcel()]));

        // ---- 710-716's loop over every script module ----

        rows.Add(Row("both script modules receive the post",
            "710-716 iterates `m_ScriptModules`, which 105 fills from `RequestModuleInterfaces<IScriptModule>()`, and posts to every module in it. The row registers two and records the post per module — same item, same agent, same reason — so the loop is witnessed rather than assumed. `RegisterModuleInterface<M>` 407-421 returns early once the list holds one, so the second module is appended to the scene's own list by reflection; the row records what the public path kept and what the module took.",
            "parcel",
            cache: Cache(Rows.AgentA, (Rows.First, true)),
            groups: [Grant(0, Rows.First, Rows.AgentA, GrantMask)],
            drives: [Parcel()],
            scriptModules: 2));

        return rows.ToArray();
    }

    private static RevokeRow Row(string label, string note, string cause,
        List<RevokeCacheWrite> cache = null,
        List<UUID> allowed = null,
        List<UUID> key = null,
        List<UUID> blocked = null,
        List<RevokeAccess> access = null,
        RevokeLists after = null,
        List<RevokeGroup> groups = null,
        List<RevokeDrive> drives = null,
        bool landChannel = true,
        bool presence = true,
        bool updateResult = true,
        int scriptModules = 1) => new()
    {
        Label = label,
        Note = note,
        Cause = cause,
        CacheWrites = cache ?? [],
        Allowed = allowed ?? [],
        Key = key ?? [],
        Blocked = blocked ?? [],
        Access = access ?? [],
        After = after,
        Groups = groups ?? [],
        Drives = drives ?? [],
        LandChannel = landChannel,
        Presence = presence,
        UpdateResult = updateResult,
        ScriptModules = scriptModules,
    };

    private static RevokeDrive Parcel() => new() { Kind = "parcel" };

    private static RevokeDrive Block(UUID experience, bool allow = false) => new()
    {
        Kind = "block",
        BlockedExperience = experience,
        Allow = allow,
    };

    /// <summary>The private walk itself, which no public caller reaches in this state.</summary>
    private static RevokeDrive Walk(UUID blockedExperience, bool viaAgent) => new()
    {
        Kind = "walk",
        BlockedExperience = blockedExperience,
        ViaAgent = viaAgent,
    };

    private static RevokeAccess Access(UUID agent, int flags, int expires) => new()
    {
        Agent = agent,
        Flags = flags,
        Expires = expires,
    };

    private static List<RevokeCacheWrite> Cache(UUID agent,
        params (UUID Experience, bool Allow)[] entries)
    {
        var permissions = new Dictionary<UUID, bool>();
        foreach ((UUID experience, bool allow) in entries)
        {
            permissions[experience] = allow;
        }
        return [new RevokeCacheWrite { Agent = agent, Permissions = permissions }];
    }

    /// <summary>A plain group holding one grant.</summary>
    private static RevokeGroup Grant(int group, UUID experience, UUID granter, int mask) => new()
    {
        Group = RevokeIds.Groups[group],
        LocalId = group + 1,
        Items = [GrantItem(group, experience, granter, mask)],
    };

    private static RevokeItem GrantItem(int item, UUID experience, UUID granter, int mask) => new()
    {
        Item = RevokeIds.Items[item],
        Experience = experience,
        Granter = granter,
        Mask = mask,
    };

    /// <summary>
    /// A group shaped as an attachment and carrying one item through its third
    /// argument. `isAttachment: false` shapes the same group as an ordinary one,
    /// which is what 691's first conjunct refuses.
    /// </summary>
    private static RevokeGroup Attachment(int group, UUID attachedExperience,
        RevokeItem item = null, bool isAttachment = true) => new()
    {
        Group = RevokeIds.Groups[group],
        LocalId = group + 1,
        Attachment = isAttachment,
        AttachedExperience = attachedExperience,
        Items = item is null ? [] : [item],
    };
}

/// <summary>One `PostScriptEvent` a stub script module received, with its arguments.</summary>
public sealed class RevokeScriptCall
{
    public int Module;
    public UUID Item;
    public string Name = "";
    public object[] Arguments = [];
}

/// <summary>
/// An `IScriptModule` that records the one call 710-716 makes and throws by name
/// on the rest, the shape `ClientProxy` uses for `IClientAPI`.
/// </summary>
public class ScriptProxy : DispatchProxy
{
    private int m_index;
    private List<RevokeScriptCall> m_calls;

    public static IScriptModule For(int index, List<RevokeScriptCall> calls)
    {
        IScriptModule proxy = DispatchProxy.Create<IScriptModule, ScriptProxy>();
        ((ScriptProxy)(object)proxy).m_index = index;
        ((ScriptProxy)(object)proxy).m_calls = calls;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name == nameof(IScriptModule.PostScriptEvent))
        {
            m_calls.Add(new RevokeScriptCall
            {
                Module = m_index,
                Item = (UUID)args[0],
                Name = (string)args[1],
                Arguments = args.Length > 2 ? args[2] as object[] ?? [] : [],
            });
            return true;
        }
        throw new NotSupportedException("IScriptModule." + method.Name);
    }
}

/// <summary>One `GetLandObject(Vector3)` the stub land channel was asked.</summary>
public sealed class RevokeLandRequest
{
    public Vector3 Position;
}

/// <summary>
/// An `ILandChannel` that answers the one overload 658 calls and throws by name
/// on the other four, the way `ClientProxy` answers `AgentId` and refuses the
/// rest. The declarations are `ILandChannel.cs` 49, 57, 58, 64 and 78/80; 658
/// passes a `Vector3`, so the row records the position the walk asked for and the
/// count of asks, which is what makes "nothing was raised" a measurement rather
/// than an absence.
/// </summary>
public class LandChannelProxy : DispatchProxy
{
    private ILandObject m_land;
    private List<RevokeLandRequest> m_requests;

    public static ILandChannel For(ILandObject land, List<RevokeLandRequest> requests)
    {
        ILandChannel proxy = DispatchProxy.Create<ILandChannel, LandChannelProxy>();
        ((LandChannelProxy)(object)proxy).m_land = land;
        ((LandChannelProxy)(object)proxy).m_requests = requests;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name == nameof(ILandChannel.GetLandObject)
            && args.Length == 1 && args[0] is Vector3 position)
        {
            m_requests.Add(new RevokeLandRequest { Position = position });
            return m_land;
        }
        throw new NotSupportedException("ILandChannel." + method.Name);
    }
}

/// <summary>
/// An `ILandObject` carrying one `LandData` and its access rows, answering the
/// `LandData` property 662 reads and throwing by name on the interface's other
/// members.
/// </summary>
public class LandObjectProxy : DispatchProxy
{
    private LandData m_landData;

    public static ILandObject For(LandData landData)
    {
        ILandObject proxy = DispatchProxy.Create<ILandObject, LandObjectProxy>();
        ((LandObjectProxy)(object)proxy).m_landData = landData;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name == "get_LandData" || method.Name == nameof(ILandObject.LandData))
        {
            return m_landData;
        }
        throw new NotSupportedException("ILandObject." + method.Name);
    }
}

/// <summary>One `DetachSingleAttachmentToInv` call, with the arguments the pin passed.</summary>
public sealed class RevokeDetach
{
    public UUID Avatar;
    public string AvatarType = "";
    public UUID Group;
    public bool Attachment;
    public UUID AttachedExperience;
}

/// <summary>
/// An `IAttachmentsModule` that records the one call 695 makes and throws by name
/// on the interface's other members. 695 passes the walk's own `ScenePresence`
/// where the parameter is `IScenePresence`, so the record names the concrete type
/// as well as the `ISceneEntity` UUID.
/// </summary>
public class AttachmentsProxy : DispatchProxy
{
    private List<RevokeDetach> m_calls;

    public static IAttachmentsModule For(List<RevokeDetach> calls)
    {
        IAttachmentsModule proxy = DispatchProxy.Create<IAttachmentsModule, AttachmentsProxy>();
        ((AttachmentsProxy)(object)proxy).m_calls = calls;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name == nameof(IAttachmentsModule.DetachSingleAttachmentToInv))
        {
            var avatar = (IScenePresence)args[0];
            var group = (SceneObjectGroup)args[1];
            m_calls.Add(new RevokeDetach
            {
                Avatar = ((ISceneEntity)avatar).UUID,
                AvatarType = avatar.GetType().Name,
                Group = group.UUID,
                Attachment = group.IsAttachment,
                AttachedExperience = group.AttachedExperienceID,
            });
            return null;
        }
        throw new NotSupportedException("IAttachmentsModule." + method.Name);
    }
}

/// <summary>A placed group's spec, its item's spec and the pin's own item object.</summary>
sealed class RevokePlaced
{
    public RevokeGroup Group;
    public RevokeItem Item;
    public TaskInventoryItem Task;
}

/// <summary>
/// The Q721 runner. It builds one scene per row, places the row's state, drives
/// it and records the whole of what the drives left.
/// </summary>
static class RevokeRunner
{
    /// <summary>
    /// `SceneBase.ModuleInterfaces` 76-79, read by name because
    /// `SceneBase.RegisterModuleInterface<M>` 407-421 returns early once the list
    /// for an interface already holds a module: a row carrying a second script
    /// module appends it here rather than going through the public path and
    /// recording what the public path kept. Both numbers are recorded per row.
    /// </summary>
    static readonly FieldInfo ModuleInterfacesField =
        typeof(SceneBase).GetField("ModuleInterfaces", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SceneBase has no ModuleInterfaces");

    static readonly FieldInfo PermissionsField =
        typeof(ExperienceModule).GetField("m_ExperiencePermissions",
            BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("ExperienceModule has no m_ExperiencePermissions");

    static readonly FieldInfo ScriptModulesField =
        typeof(ExperienceModule).GetField("m_ScriptModules",
            BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("ExperienceModule has no m_ScriptModules");

    /// <summary>
    /// The walk itself, 656-699, which is private and which no public caller
    /// reaches in the two states two rows need it in. The first:
    /// `SetExperiencePermissions` 375 writes the cache's `false` before 382's
    /// walk, and 664 reads only the `true` entries, so the block cause can never
    /// hold 664's `true` for the blocked experience. The second: a scene with no
    /// land channel, which 658 reads first and which no row carrying a parcel
    /// drive may leave unset, because the trigger's catch is what swallows the
    /// throw and the walk driven directly is the only witness of it. Both rows
    /// say so in their labels, their notes and their drives' kind.
    /// </summary>
    static readonly MethodInfo WalkMethod =
        typeof(ExperienceModule).GetMethod("UpdateScriptExperiencePerms",
            BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("ExperienceModule has no UpdateScriptExperiencePerms");

    static readonly FieldInfo SceneGraphField =
        typeof(Scene).GetField("m_sceneGraph", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("Scene has no m_sceneGraph");

    /// <summary>
    /// `SceneGraph.Entities` 65 is `protected internal`, so it is not reachable by
    /// name from another assembly and this runner does not derive from
    /// `SceneGraph`; the field is read here rather than `Harness.cs` gaining a
    /// member Q643's and Q669's rows do not use.
    /// </summary>
    static readonly FieldInfo EntitiesField =
        typeof(SceneGraph).GetField("Entities", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SceneGraph has no Entities");

    public static JsonArray Run(StubService service)
    {
        var cases = new JsonArray();
        foreach (RevokeRow row in RevokeRows.All())
        {
            cases.Add(RunOne(row, service));
        }
        return cases;
    }

    /// <summary>
    /// The words the walk compares, so a row's numbers can be read against the
    /// pin's own rather than against the document. Two are read out of the
    /// assemblies the pin links — `ACCESS_LIST_ALLOWED` is the module's own const
    /// at 649 and `access_list_members` is the OpenMetaverse enum whose members
    /// 662's cast names — and four are transcribed because the pin holds no
    /// constant for them: 675's 408628 is a literal under the module's own "Todo:
    /// fix the enum and make a constant for the perm mask" (674), 22 is three
    /// bits of `LSL_Constants.cs` 77-80 in an assembly this tool does not link,
    /// and 4 and 17 are 704's own hard-coded ints under the comment at 703, "I've
    /// decided to just hard code the ints rather than include Shared.Api.Runtime
    /// in LindenCaps".
    /// </summary>
    public static JsonObject Facts() => new()
    {
        ["grant_mask"] = RevokeRows.GrantMask,
        ["ordinary_mask"] = RevokeRows.OrdinaryMask,
        ["access_list_allowed"] = ExperienceModule.ACCESS_LIST_ALLOWED,
        ["access_list_members"] = AccessListMembers(),
        ["reason_block"] = 4,
        ["reason_parcel"] = 17,
    };

    static JsonObject AccessListMembers()
    {
        var members = new JsonObject();
        string[] names = Enum.GetNames(typeof(AccessList));
        Array values = Enum.GetValues(typeof(AccessList));
        for (int i = 0; i < names.Length; i++)
        {
            members[names[i]] = Convert.ToInt32(values.GetValue(i));
        }
        return members;
    }

    static JsonObject RunOne(RevokeRow row, StubService service)
    {
        service.UpdateResult = row.UpdateResult;
        service.FetchThrows = false;
        service.Permissions = new Dictionary<UUID, bool>();
        service.TakeCalls();

        FixtureScene scene = Harness.NewScene(new Case
        {
            Allowed = [.. row.Allowed],
            Key = [.. row.Key],
            Blocked = [.. row.Blocked],
        });

        // The script modules, registered before `NewModule` so 105's
        // `RequestModuleInterfaces<IScriptModule>()` finds them. The public
        // registration keeps one — 407-421 returns early once the list holds a
        // module — so a row carrying more appends the rest to the scene's own
        // list by reflection, and both numbers are recorded.
        var scriptCalls = new List<RevokeScriptCall>();
        if (row.ScriptModules < 1)
        {
            throw new InvalidOperationException("a revoke row carries fewer than one script module");
        }
        scene.RegisterModuleInterface(ScriptProxy.For(0, scriptCalls));
        int fromRegistration = scene.RequestModuleInterfaces<IScriptModule>().Length;
        var registered = ModuleInterfacesField.GetValue(scene) as Dictionary<Type, List<object>>
            ?? throw new InvalidOperationException("the scene holds no module interfaces");
        if (!registered.TryGetValue(typeof(IScriptModule), out List<object> modules))
        {
            throw new InvalidOperationException("the scene registered no script module");
        }
        for (int index = 1; index < row.ScriptModules; index++)
        {
            modules.Add(ScriptProxy.For(index, scriptCalls));
        }

        ExperienceModule module = Harness.NewModule(scene, service, enabled: true);
        IScriptModule[] taken = ScriptModulesField.GetValue(module) as IScriptModule[]
            ?? throw new InvalidOperationException("the module holds no script modules");

        // The land channel 658 reads and the attachments module 695 calls.
        var landRequests = new List<RevokeLandRequest>();
        var detaches = new List<RevokeDetach>();
        var land = new LandData();
        ApplyAccess(land, row.Access);
        if (row.LandChannel)
        {
            scene.LandChannel = LandChannelProxy.For(LandObjectProxy.For(land), landRequests);
        }
        scene.AttachmentsModule = AttachmentsProxy.For(detaches);

        // The recorder, subscribed before the drive: 718 is the only place the
        // six arguments are gathered from.
        var revoked = new List<JsonObject>();
        scene.EventManager.OnExperiencePermissionsRevoked += (UUID partId, UUID itemId,
            UUID granterId, UUID experienceId, int revokedMask, int reason) =>
        {
            revoked.Add(new JsonObject
            {
                ["part"] = partId.ToString(),
                ["item"] = itemId.ToString(),
                ["granter"] = granterId.ToString(),
                ["experience"] = experienceId.ToString(),
                ["revoked_mask"] = revokedMask,
                ["reason"] = reason,
            });
        };

        // The presence, and the two words the walk reads off it.
        ScenePresence presence = null;
        if (row.Presence)
        {
            Harness.AddPresence(scene, row.Agent, new Dictionary<UUID, ulong>());
            presence = scene.GetScenePresence(row.Agent);
            if (presence is null)
            {
                throw new InvalidOperationException(
                    "the pin's presence lookup did not resolve the placed presence");
            }
            presence.UUID = row.Agent;
            presence.AbsolutePosition = row.Position;
            if (presence.UUID != row.Agent
                || presence.AbsolutePosition.X != row.Position.X
                || presence.AbsolutePosition.Y != row.Position.Y
                || presence.AbsolutePosition.Z != row.Position.Z)
            {
                throw new InvalidOperationException(
                    "the presence did not take the two words 658, 664, 675 and 682 read");
            }
        }

        // The permission cache, filled through the pin's own `OnNewClient`.
        var cacheWrites = new JsonArray();
        foreach (RevokeCacheWrite write in row.CacheWrites)
        {
            service.Permissions = new Dictionary<UUID, bool>(write.Permissions);
            Harness.NewClient(scene, write.Agent, new Dictionary<UUID, ulong>());
            cacheWrites.Add(new JsonObject
            {
                ["kind"] = write.Kind,
                ["agent"] = write.Agent.ToString(),
                ["permissions"] = CacheEntry(write.Permissions),
            });
        }

        // The placed groups and their items. Every group is recorded and not only
        // the ones carrying an item, because 691 reads the group and not its
        // inventory: a row whose second group is an attachment carrying no
        // experience is refused by 691's second conjunct and holds no item to
        // stand in for it, so without this array the fixture could not witness
        // the shape the row exists for. The words are read back off the pin's own
        // group rather than echoed from the row, so a placement that did not take
        // is recorded as what took rather than assumed.
        var groups = new JsonArray();
        var items = new JsonArray();
        var placed = new List<RevokePlaced>();
        EntityManager entities =
            (EntityManager)EntitiesField.GetValue(SceneGraphField.GetValue(scene))
            ?? throw new InvalidOperationException("the scene graph holds no entity manager");
        foreach (RevokeGroup group in row.Groups)
        {
            var part = new SceneObjectPart(group.Owner, PrimitiveBaseShape.Default,
                Vector3.Zero, Quaternion.Identity, Vector3.Zero);
            part.UUID = group.Group;
            part.LocalId = (uint)group.LocalId;
            var sog = new SceneObjectGroup(part);
            sog.IsAttachment = group.Attachment;
            sog.AttachedExperienceID = group.AttachedExperience;
            entities.Add(sog);
            if (sog.UUID != group.Group || sog.LocalId != (uint)group.LocalId
                || sog.IsAttachment != group.Attachment
                || sog.AttachedExperienceID != group.AttachedExperience)
            {
                throw new InvalidOperationException(
                    "the placed group did not take the four words 691 and 718 read");
            }
            groups.Add(new JsonObject
            {
                ["group"] = sog.UUID.ToString(),
                ["local_id"] = sog.LocalId,
                ["owner"] = group.Owner.ToString(),
                ["attachment"] = sog.IsAttachment,
                ["attached_experience"] = sog.AttachedExperienceID.ToString(),
            });

            foreach (RevokeItem item in group.Items)
            {
                var task = new TaskInventoryItem
                {
                    ItemID = item.Item,
                    Name = "fixture",
                    OwnerID = group.Owner,
                    CreatorID = group.Owner,
                    ExperienceID = item.Experience,
                    PermsGranter = item.Granter,
                    PermsMask = item.Mask,
                };
                part.Inventory.RestoreInventoryItems(new List<TaskInventoryItem> { task });
                if (part.Inventory.GetInventoryItem(item.Item) is null)
                {
                    throw new InvalidOperationException(
                        "the part's inventory lookup did not resolve the placed item");
                }
                placed.Add(new RevokePlaced { Group = group, Item = item, Task = task });
                items.Add(new JsonObject
                {
                    ["group"] = group.Group.ToString(),
                    ["local_id"] = (uint)group.LocalId,
                    ["item"] = item.Item.ToString(),
                    ["experience"] = item.Experience.ToString(),
                    ["granter"] = item.Granter.ToString(),
                    ["mask"] = item.Mask,
                    ["attachment"] = group.Attachment,
                    ["attached_experience"] = group.AttachedExperience.ToString(),
                });
            }
        }

        // Every placed group must be visited by the pin's own walk before a row
        // records anything, the way `AddPart` asserts its lookup resolves.
        int visited = 0;
        scene.ForEachSOG(_ => visited++);
        if (visited != row.Groups.Count)
        {
            throw new InvalidOperationException(
                $"the scene's object walk visited {visited} of {row.Groups.Count} placed groups");
        }

        // A cause-`lists` row changes the lists after placement and records the
        // quiet: nothing raised, nothing asked, nothing cleared.
        JsonObject quiet = null;
        if (row.After is not null)
        {
            var estate = scene.RegionInfo.EstateSettings;
            estate.AllowedExperiences = [.. row.After.Allowed];
            estate.KeyExperiences = [.. row.After.Key];
            estate.BlockedExperiences = [.. row.After.Blocked];
            ApplyAccess(land, row.After.Access);
            quiet = new JsonObject
            {
                ["events"] = Events(scriptCalls),
                ["revoked"] = Revoked(revoked),
                ["detach"] = Detaches(detaches),
                ["land_requests"] = landRequests.Count,
                ["cleared"] = Cleared(placed),
            };
        }

        // What the drive met: the cache 664 reads, the lists 660 and 662 read and
        // the asks 658 made, all three taken after any list change and before the
        // first drive.
        var atDrive = new JsonObject
        {
            ["cache"] = Cache(PermissionsField.GetValue(module)
                as Dictionary<UUID, Dictionary<UUID, bool>>),
            ["estate_allowed"] = Ids(scene.RegionInfo.EstateSettings.AllowedExperiences),
            ["estate_key"] = Ids(scene.RegionInfo.EstateSettings.KeyExperiences),
            ["estate_blocked"] = Ids(scene.RegionInfo.EstateSettings.BlockedExperiences),
            ["parcel_access"] = AccessRows(land),
            ["land_requests"] = landRequests.Count,
        };

        var drives = new JsonArray();
        bool threw = false;
        string threwType = null;
        foreach (RevokeDrive drive in row.Drives)
        {
            service.TakeCalls();
            var one = new JsonObject
            {
                ["kind"] = drive.Kind,
                ["local_land_id"] = drive.LocalLandId,
                ["region_id"] = drive.RegionId.ToString(),
            };
            try
            {
                switch (drive.Kind)
                {
                    case "parcel":
                        if (presence is null)
                        {
                            throw new InvalidOperationException(
                                "a parcel drive needs a presence the scene holds");
                        }
                        scene.EventManager.TriggerAvatarEnteringNewParcel(
                            presence, drive.LocalLandId, drive.RegionId);
                        one["returned"] = null;
                        break;
                    case "block":
                        one["blocked_experience"] = drive.BlockedExperience.ToString();
                        one["allow"] = drive.Allow;
                        one["returned"] = module.SetExperiencePermissions(
                            row.Agent, drive.BlockedExperience, drive.Allow);
                        break;
                    case "walk":
                        if (presence is null)
                        {
                            throw new InvalidOperationException(
                                "a walk drive needs a presence the scene holds");
                        }
                        one["blocked_experience"] = drive.BlockedExperience.ToString();
                        one["via_agent"] = drive.ViaAgent;
                        WalkMethod.Invoke(module, [presence, drive.ViaAgent, drive.BlockedExperience]);
                        one["returned"] = null;
                        break;
                    default:
                        throw new InvalidOperationException("unknown drive kind " + drive.Kind);
                }
            }
            catch (TargetInvocationException wrapped)
            {
                threw = true;
                threwType = (wrapped.InnerException ?? wrapped).GetType().Name;
                one["threw"] = threwType;
            }
            catch (Exception driven)
            {
                threw = true;
                threwType = driven.GetType().Name;
                one["threw"] = threwType;
            }
            one["service_calls"] =
                new JsonArray([.. service.TakeCalls().Select(call => (JsonNode)call)]);
            drives.Add(one);
        }

        return new JsonObject
        {
            ["label"] = row.Label,
            ["note"] = row.Note,
            ["cause"] = row.Cause,
            ["agent"] = row.Agent.ToString(),
            ["presence"] = new JsonObject
            {
                ["placed"] = row.Presence,
                ["uuid"] = row.Presence ? row.Agent.ToString() : null,
                ["position"] = Vec(row.Position),
            },
            ["lists"] = new JsonObject
            {
                ["estate_allowed"] = Ids(row.Allowed),
                ["estate_key"] = Ids(row.Key),
                ["estate_blocked"] = Ids(row.Blocked),
                ["parcel_access"] = AccessSpec(row.Access),
            },
            ["lists_after"] = row.After is null ? null : new JsonObject
            {
                ["estate_allowed"] = Ids(row.After.Allowed),
                ["estate_key"] = Ids(row.After.Key),
                ["estate_blocked"] = Ids(row.After.Blocked),
                ["parcel_access"] = AccessSpec(row.After.Access),
            },
            ["cache_writes"] = cacheWrites,
            ["cache_after"] = Cache(PermissionsField.GetValue(module)
                as Dictionary<UUID, Dictionary<UUID, bool>>),
            ["script_modules"] = taken.Length,
            ["script_modules_from_registration"] = fromRegistration,
            ["groups"] = groups,
            ["items"] = items,
            ["at_drive"] = atDrive,
            ["quiet"] = quiet,
            ["drives"] = drives,
            ["events"] = Events(scriptCalls),
            ["revoked"] = Revoked(revoked),
            ["cleared"] = Cleared(placed),
            ["detach"] = Detaches(detaches),
            ["land_channel"] = new JsonObject
            {
                ["present"] = row.LandChannel,
                ["local_land_id"] = RevokeIds.LocalLandId,
                ["requests"] = new JsonArray(
                    [.. landRequests.Select(request => (JsonNode)Vec(request.Position))]),
            },
            ["threw"] = threw,
            ["threw_type"] = threwType,
        };
    }

    static void ApplyAccess(LandData land, List<RevokeAccess> rows)
    {
        land.ParcelAccessList.Clear();
        foreach (RevokeAccess access in rows)
        {
            land.ParcelAccessList.Add(new LandAccessEntry
            {
                AgentID = access.Agent,
                Flags = (AccessList)access.Flags,
                Expires = access.Expires,
            });
        }
    }

    static JsonArray AccessSpec(List<RevokeAccess> rows) => new([.. rows.Select(access =>
        (JsonNode)new JsonObject
        {
            ["agent"] = access.Agent.ToString(),
            ["flags"] = access.Flags,
            ["expires"] = access.Expires,
        })]);

    /// <summary>The access rows the land stand-in carries, as the pin reads them.</summary>
    static JsonArray AccessRows(LandData land) => new([.. land.ParcelAccessList.Select(entry =>
        (JsonNode)new JsonObject
        {
            ["agent"] = entry.AgentID.ToString(),
            ["flags"] = (int)entry.Flags,
            ["expires"] = entry.Expires,
        })]);

    /// <summary>Every placed item's three words, read off the pin's own item.</summary>
    static JsonArray Cleared(List<RevokePlaced> placed) => new([.. placed.Select(one =>
        (JsonNode)new JsonObject
        {
            ["group"] = one.Group.Group.ToString(),
            ["item"] = one.Item.Item.ToString(),
            ["granter"] = one.Task.PermsGranter.ToString(),
            ["mask"] = one.Task.PermsMask,
            ["experience"] = one.Task.ExperienceID.ToString(),
        })]);

    static JsonArray Revoked(List<JsonObject> revoked) =>
        new([.. revoked.Select(entry => (JsonNode)entry)]);

    static JsonArray Events(List<RevokeScriptCall> calls) => new([.. calls.Select(call =>
        (JsonNode)new JsonObject
        {
            ["module"] = call.Module,
            ["item"] = call.Item.ToString(),
            ["name"] = call.Name,
            ["agent"] = call.Arguments.Length > 0 ? call.Arguments[0] as string ?? "" : "",
            ["reason"] = Reason(call),
            ["reason_type"] = call.Arguments.Length > 1 && call.Arguments[1] is not null
                ? call.Arguments[1].GetType().Name
                : null,
        })]);

    /// <summary>
    /// 710-716's second argument, which the pin builds as an `Object[]` holding a
    /// string and an int. The int is recorded as the number it is and its type is
    /// recorded beside it, so a port that boxed a different width is caught.
    /// </summary>
    static JsonNode Reason(RevokeScriptCall call)
    {
        if (call.Arguments.Length > 1 && call.Arguments[1] is int reason)
        {
            return reason;
        }
        return null;
    }

    static JsonArray Detaches(List<RevokeDetach> calls) => new([.. calls.Select(call =>
        (JsonNode)new JsonObject
        {
            ["avatar"] = call.Avatar.ToString(),
            ["avatar_type"] = call.AvatarType,
            ["group"] = call.Group.ToString(),
            ["attachment"] = call.Attachment,
            ["attached_experience"] = call.AttachedExperience.ToString(),
        })]);

    static JsonObject Cache(Dictionary<UUID, Dictionary<UUID, bool>> cache)
    {
        var obj = new JsonObject();
        if (cache is null)
        {
            return obj;
        }
        foreach ((UUID agent, Dictionary<UUID, bool> entry) in cache)
        {
            obj[agent.ToString()] = CacheEntry(entry);
        }
        return obj;
    }

    static JsonObject CacheEntry(Dictionary<UUID, bool> entry)
    {
        var obj = new JsonObject();
        foreach ((UUID experience, bool allow) in entry)
        {
            obj[experience.ToString()] = allow;
        }
        return obj;
    }

    static JsonArray Ids(UUID[] ids) => new([.. ids.Select(id => (JsonNode)id.ToString())]);

    static JsonArray Ids(List<UUID> ids) => new([.. ids.Select(id => (JsonNode)id.ToString())]);

    static JsonArray Vec(Vector3 position) =>
        [(JsonNode)(double)position.X, (JsonNode)(double)position.Y, (JsonNode)(double)position.Z];
}