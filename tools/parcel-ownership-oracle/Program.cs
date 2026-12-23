// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Reflection;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.ParcelOwnershipOracle;

/// <summary>
/// Observations of the three pinned parcel-ownership handlers:
/// <c>LandManagementModule.ClientOnParcelAbandonRequest</c> (1750-1772),
/// <c>ClientOnParcelReclaim</c> (1774-1799) and
/// <c>ClientOnParcelDeedToGroup</c> (1884-1901) at Pin10
/// 7dbaf74dd6, with the gates they call
/// (<c>PermissionsModule.CanAbandonParcel</c> 1157-1163,
/// <c>CanReclaimParcel</c> 1165-1171, <c>CanDeedParcel</c> 1173-1196,
/// <c>GenericParcelOwnerPermission</c> 1138-1153, <c>IsGroupMember</c>
/// 530-544), the stores they reach
/// (<c>LandObject.DeedToGroup</c> 772-784,
/// <c>LandManagementModule.UpdateLandObject</c> 252-275) and the two
/// send audiences they drive (<c>Scene.ForEachClient(SendParcelOverlay)</c>
/// and <c>LandObject.SendLandUpdateToAvatars</c> 1028-1052).
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c>, the
/// permission decision is the real <c>DefaultPermissionsModule</c>, the land
/// channel is the real <c>LandManagementModule</c> over its real fields, and
/// the handlers run on the real module. Nothing here reimplements a decision.
/// Every audience member is a real presence over a recording
/// <c>IClientAPI</c>, so the properties and overlay packets each one receives
/// are the pin's own sends, in the pin's own order.
/// </remarks>
static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID AuthBuyerSeed = Id("a2");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID Witness = Id("d1");
    static readonly UUID Ghost = Id("d2");
    static readonly UUID ChildAgent = Id("c2");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID OtherGroup = Id("f2");

    const int RegionSize = 256;
    const int ParcelLocalId = 1;

    /// <c>LandData</c>'s own default flags (LandData.cs 60-64), disjoint from
    /// the four sale bits, so the stored flags after a mask show the delta.
    const uint BaseFlags = 0x2800_204b;

    /// The four bits the three handlers clear:
    /// <c>ParcelFlags.ForSale | ForSaleObjects | SellParcelObjects |
    /// ShowDirectory</c> (1766, 1795, LandObject.cs 781).
    static readonly uint SaleBits = (uint)(ParcelFlags.ForSale | ParcelFlags.ForSaleObjects
        | ParcelFlags.SellParcelObjects | ParcelFlags.ShowDirectory);

    /// The claim date seeded into every parcel. A reclaim stamps
    /// <c>Util.UnixTimeSinceEpoch()</c> (1786); abandon and deed keep the seed,
    /// so the recorded <c>stamped</c> flag tells the three apart without
    /// anchoring the volatile number.
    const int SeededClaim = 1_700_000_000;

    /// <c>LandObject.m_lastSeqId</c> (52) is primed so a root over the parcel's
    /// snap send (<c>SendLandProperties</c> 510-513) records a value that is
    /// neither 0 nor -10000: the recorded sequence shows the clock reuse.
    const int PrimedSequence = 7;

    /// Inside the parcel's bitmap (the whole region is one parcel), so a root
    /// here is "over the parcel" for <c>ContainsPoint</c> (399-409).
    static readonly Vector3 OnParcel = new(64f, 64f, 22f);

    /// Out of the region, so <c>ContainsPoint</c> refuses it on the bounds
    /// check and the root takes the -10000 branch (1050).
    static readonly Vector3 OffRegion = new(-56f, 128f, 25f);

    /// <summary>The `[Startup]` keys <c>DefaultPermissionsModule.Initialise</c> reads (150-172).</summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false,
        bool propagate_permissions = true)
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            var startup = config.AddConfig("Startup");
            foreach (var setting in JsonSerializer.SerializeToElement(this).EnumerateObject())
                startup.Set(setting.Name, setting.Value.ToString());
            return config;
        }
    }

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // "abandon", "reclaim" or "deed": the handler the case runs.
        string Op = "abandon",
        // Who sends the packet: "owner", "estate-owner", "manager", "admin",
        // "stranger", "member" or "group" (the parcel group's own uuid).
        string Actor = "owner",
        // The server-side membership the groups module answers for the actor
        // in the parcel's group (IsGroupMember, 530-544).
        bool Member = false,
        // The powers that membership carries; the abandon gate asks
        // LandRelease (8192), the reclaim gate asks nothing (0), and the
        // deed gate reads the client's cached GetGroupPowers for LandDeed
        // (4096).
        ulong Powers = 0,
        // The actor's account level; IsGridAdministrator (641-660) reads 200
        // through the presence's GodController.
        int UserLevel = 0,
        // The parcel's stored state: group-owned, the group it belongs to,
        // its owner. The owner defaults to the avatar owner, the group to
        // none.
        bool GroupOwned = false,
        string GroupId = null,
        string OwnerId = null,
        // The deed's target group: null deeds to the parcel's own group, the
        // two literals name Zero and another group. The check at 1894 runs
        // before the gate, so a wrong or zero group stores nothing whatever
        // the actor's powers are.
        string DeedGroup = null,
        // "root", "child" or "none": the actor's presence kind. CanDeedParcel
        // refuses a null presence (1187-1189); the other two gates need none.
        string ActorPresence = "root",
        // The stored values the handlers must reset or keep, so "clears" and
        // "keeps" are both observable: the sale price and buyer, the claim
        // date seed, and the three avatar fields reclaim turns on (1791-1793)
        // with their stock values (SeeAVs false, AnyAVSounds true,
        // GroupAVSounds false). One case departs from stock:
        // reclaim-any-av-sounds-off seeds AnyAVSounds false, because the
        // stock value is already the value the reset writes and so leaves
        // that one of the three writes unobserved.
        int StartSalePrice = 41,
        string StartAuthBuyer = null,
        bool StartSeeAvs = false,
        bool StartAnyAvSounds = true,
        bool StartGroupAvSounds = false,
        // The estate and the region.
        bool EstateManagers = false,
        // No groups module registered: IsGroupMember answers false (532-533)
        // and the wire drop at LLClientView.cs 12126-12132 is the circuit's,
        // not the handler's — a delivered deed packet still reaches the
        // handler here.
        bool NoGroupsModule = false,
        // The region runs without a DefaultPermissionsModule, so
        // Scene.Permissions finds no handler and all three gates answer true
        // (Scene.Permissions.cs 974-1015).
        bool NoPermissionsModule = false,
        Settings Settings = null);

    static readonly Case[] Cases =
    [
        // Abandon: the gate (1157-1163, allowEstateManager false) and the
        // stored reset (1761-1766). Every case's parcel carries the four sale
        // bits, a sale price and buyer, and a seeded claim date, so each
        // stored field is observable.
        new("abandon-owner", GroupId: ParcelGroup.ToString()),
        new("abandon-stranger", Actor: "stranger", GroupId: ParcelGroup.ToString()),
        // The estate manager: CanAbandonParcel passes allowEstateManager
        // false (1162), so the manager branch of GenericParcelOwnerPermission
        // (1146-1147) never fires — while the same actor reclaims below.
        new("abandon-estate-manager", Actor: "manager", EstateManagers: true, GroupId: ParcelGroup.ToString()),
        // The estate owner who is neither the parcel's owner nor an
        // administrator: IsEstateManagerOrOwner includes the owner
        // (EstateSettings.cs), but the abandon gate drops that branch.
        new("abandon-estate-owner", Actor: "estate-owner", GroupId: ParcelGroup.ToString()),
        new("abandon-admin", Actor: "admin", UserLevel: 200, GroupId: ParcelGroup.ToString()),
        new("abandon-grid-god-199", Actor: "stranger", UserLevel: 199, GroupId: ParcelGroup.ToString()),
        // A group-owned parcel: the group branch (1143) asks LandRelease.
        new("abandon-group-member-release", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: (ulong)GroupPowers.LandRelease),
        new("abandon-group-member-lesser", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: (ulong)GroupPowers.ChangeIdentity),
        new("abandon-group-member-zero", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: 0),
        // With no groups module registered IsGroupMember answers false
        // (532-533): the member holding LandRelease is refused.
        new("abandon-no-groups-module", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: (ulong)GroupPowers.LandRelease, NoGroupsModule: true),
        // The owner branch (1140) precedes membership: the parcel group's own
        // uuid abandons a group-owned parcel without any membership.
        new("abandon-group-owner-uuid", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "group", GroupId: ParcelGroup.ToString()),
        // The owner branch on a group-owned parcel whose owner is an avatar:
        // group ownership does not demand a membership from the owner.
        new("abandon-avatar-owner-group-parcel", GroupOwned: true, Actor: "owner"),
        // The gates bypassed (serverside_object_permissions false: the module
        // answers m_bypassPermissionsValue, true, at 1160) or absent
        // (Scene.Permissions.cs 974-987): a stranger's abandon stores.
        new("abandon-bypass", Actor: "stranger", GroupId: ParcelGroup.ToString(),
            Settings: new Settings(serverside_object_permissions: false)),
        new("abandon-no-module", Actor: "stranger", GroupId: ParcelGroup.ToString(), NoPermissionsModule: true),

        // Reclaim: CanReclaimParcel (1165-1171) passes allowEstateManager
        // true and asks no power; the stored fields add the claim stamp
        // (1786) and the three avatar fields (1791-1793) to the abandon
        // reset.
        new("reclaim-owner", Op: "reclaim", GroupId: ParcelGroup.ToString()),
        new("reclaim-stranger", Op: "reclaim", Actor: "stranger", GroupId: ParcelGroup.ToString()),
        // The pair with abandon-estate-manager: the gate the abandon refused,
        // the reclaim admits (1170).
        new("reclaim-estate-manager", Op: "reclaim", Actor: "manager", EstateManagers: true, GroupId: ParcelGroup.ToString()),
        // IsEstateManagerOrOwner includes the estate owner, and the reclaim
        // gate keeps that branch: the owner-abandon refusal above has its
        // admit here.
        new("reclaim-estate-owner", Op: "reclaim", Actor: "estate-owner", GroupId: ParcelGroup.ToString()),
        // The group branch asks no power (1168): a member holding anything
        // answers (539's first disjunct), and a membership row with zero
        // powers answers too ((0 & 0) == 0) — the quirk the pair pins.
        new("reclaim-group-member-lesser", Op: "reclaim", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: (ulong)GroupPowers.ChangeIdentity),
        new("reclaim-group-member-zero", Op: "reclaim", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: 0),
        new("reclaim-no-groups-module", Op: "reclaim", GroupOwned: true, OwnerId: ParcelGroup.ToString(),
            Actor: "stranger", NoGroupsModule: true),
        new("reclaim-admin", Op: "reclaim", Actor: "admin", UserLevel: 200, GroupId: ParcelGroup.ToString()),
        new("reclaim-bypass", Op: "reclaim", Actor: "stranger", GroupId: ParcelGroup.ToString(),
            Settings: new Settings(serverside_object_permissions: false)),
        new("reclaim-no-module", Op: "reclaim", Actor: "stranger", GroupId: ParcelGroup.ToString(), NoPermissionsModule: true),
        // The stock parcel already carries AnyAVSounds true, so on every case
        // above the write at 1792 moves nothing and a port that drops it
        // records the same bytes. This case seeds the field off, which makes
        // the before/after pair show the flip the other two avatar fields
        // show at stock, and the three resets separately observable.
        new("reclaim-any-av-sounds-off", Op: "reclaim", GroupId: ParcelGroup.ToString(),
            StartAnyAvSounds: false),

        // Deed: the group check (1894) runs before CanDeedParcel (1173-1196),
        // and DeedToGroup (LandObject.cs 772-784) writes owner, group,
        // group-owned and the four bits — and keeps the sale fields and the
        // claim date. The parcel belongs to its group and is owned by the
        // avatar owner.
        new("deed-owner-with-power", Op: "deed", GroupId: ParcelGroup.ToString(),
            Actor: "owner", Member: true, Powers: (ulong)GroupPowers.LandDeed),
        new("deed-owner-without-power", Op: "deed", GroupId: ParcelGroup.ToString(),
            Actor: "owner", Member: true, Powers: (ulong)GroupPowers.ChangeIdentity),
        new("deed-owner-no-membership", Op: "deed", GroupId: ParcelGroup.ToString(), Actor: "owner"),
        // "Only the owner can deed!" (1184-1185): a member holding LandDeed
        // who is not the owner is refused.
        new("deed-member-with-power", Op: "deed", GroupId: ParcelGroup.ToString(),
            Actor: "member", Member: true, Powers: (ulong)GroupPowers.LandDeed),
        new("deed-admin", Op: "deed", Actor: "admin", UserLevel: 200, GroupId: ParcelGroup.ToString()),
        new("deed-estate-manager", Op: "deed", Actor: "manager", EstateManagers: true, GroupId: ParcelGroup.ToString()),
        // The packet's group must be the parcel's own (1894-1895), zero
        // included, and the check runs before the gate: an administrator
        // deeding to another group is refused like anyone.
        new("deed-wrong-group", Op: "deed", GroupId: ParcelGroup.ToString(), Actor: "owner",
            Member: true, Powers: (ulong)GroupPowers.LandDeed, DeedGroup: "other"),
        new("deed-zero-group", Op: "deed", GroupId: ParcelGroup.ToString(), Actor: "owner",
            Member: true, Powers: (ulong)GroupPowers.LandDeed, DeedGroup: "zero"),
        new("deed-ungrouped-parcel", Op: "deed", Actor: "admin", UserLevel: 200, DeedGroup: "other"),
        // CanDeedParcel refuses a null presence (1187-1189): the owner holding
        // the power with no scene presence is refused.
        new("deed-no-presence", Op: "deed", GroupId: ParcelGroup.ToString(), Actor: "owner",
            Member: true, Powers: (ulong)GroupPowers.LandDeed, ActorPresence: "none"),
        // The child branch of the audience: a child agent deeding (the gate
        // checks no child flag) stores, and the walk's first send is the
        // child's -10000 — which stores into the land object's sequence clock
        // (517), so the witness root that follows reuses -10000 with the snap
        // selection true. The recorded audiences pin that quirk.
        new("deed-child-actor", Op: "deed", GroupId: ParcelGroup.ToString(), Actor: "owner",
            Member: true, Powers: (ulong)GroupPowers.LandDeed, ActorPresence: "child"),
        // The folds on the deed path: bypassed (1176) or module-less
        // (1003-1015) the gate answers before the owner rule, so a stranger
        // deeding to the parcel's own group stores.
        new("deed-bypass", Op: "deed", Actor: "stranger", GroupId: ParcelGroup.ToString(),
            Settings: new Settings(serverside_object_permissions: false)),
        new("deed-no-module", Op: "deed", Actor: "stranger", GroupId: ParcelGroup.ToString(), NoPermissionsModule: true),
    ];

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// One audience member: the recording client, its presence when seated,
    /// and the packets the pin sent to it.
    sealed class Audience
    {
        public string Tag;
        public UUID Agent;
        public string Kind;
        public bool Seated;
        public IClientAPI Client;
        public ScenePresence Presence;
        public readonly List<(int Sequence, bool Snap)> Properties = new();
        public readonly List<int> Overlays = new();
    }

    static object Observe(Case c)
    {
        UUID actor = ActorId(c.Actor);
        UUID parcelGroup = c.GroupId is { Length: > 0 } held ? new UUID(held) : UUID.Zero;
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);

        var config = (c.Settings ?? new Settings()).Config();
        var scene = new FixtureScene(info, config);
        // The account service answers the presence constructor's lookup and
        // IsGridAdministrator's fallback: the actor's level, nobody else's.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[0] == Scope
                ? new UserAccount { UserLevel = (UUID)a[1] == actor ? c.UserLevel : 0 }
                : throw Unexpected(m)));
        if (!c.NoGroupsModule)
        {
            scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
            {
                if (m != "GetMembershipData" || a.Length != 2)
                    throw Unexpected(m);
                return c.Member && (UUID)a[1] == actor && (UUID)a[0] == parcelGroup
                    ? new GroupMembershipData { GroupPowers = c.Powers }
                    : null;
            }));
        }

        if (!c.NoPermissionsModule)
        {
            var module = new DefaultPermissionsModule();
            module.Initialise(config);
            module.AddRegion(scene);
            if (scene.RequestModuleInterface<IPermissionsModule>() != module)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        // The parcel: the owner's, belonging to its group, for sale with the
        // four sale bits, a seeded claim date and the stock avatar fields.
        var landData = new LandData
        {
            GlobalID = Id("c1"),
            LocalID = ParcelLocalId,
            Name = "Fixture",
            Description = "",
            OwnerID = c.OwnerId is { Length: > 0 } owner ? new UUID(owner) : ParcelOwner,
            GroupID = parcelGroup,
            IsGroupOwned = c.GroupOwned,
            Flags = BaseFlags | SaleBits,
            SalePrice = c.StartSalePrice,
            AuthBuyerID = c.StartAuthBuyer is { Length: > 0 } buyer ? new UUID(buyer) : AuthBuyerSeed,
            ClaimDate = SeededClaim,
            SeeAVs = c.StartSeeAvs,
            AnyAVSounds = c.StartAnyAvSounds,
            GroupAVSounds = c.StartGroupAvSounds,
        };
        var land = new LandObject(landData, scene) { LandBitmap = Bitmap() };
        // The land object's own sequence clock (m_lastSeqId, LandObject.cs 52),
        // primed so the snap send's reuse (510-513) records a value that is
        // neither 0 nor -10000.
        SetField(land, "m_lastSeqId", PrimedSequence);

        // The land channel: the real module over the real fields AddRegion
        // would set, so the handlers' lookup, mask, UpdateLandObject and
        // overlay walk are the pin's own (the return oracle's setup).
        var landModule = new LandManagementModule();
        landModule.Initialise(config);
        SetField(landModule, "m_scene", scene);
        SetField(landModule, "m_regionSizeX", (int)scene.RegionInfo.RegionSizeX);
        SetField(landModule, "m_regionSizeY", (int)scene.RegionInfo.RegionSizeY);
        int cellsX = (int)scene.RegionInfo.RegionSizeX / Constants.LandUnit;
        int cellsY = (int)scene.RegionInfo.RegionSizeY / Constants.LandUnit;
        var idList = new int[cellsX, cellsY];
        for (int x = 0; x < cellsX; x++)
            for (int y = 0; y < cellsY; y++)
                idList[x, y] = ParcelLocalId;
        SetField(landModule, "m_landIDList", idList);
        var landList = (Dictionary<int, ILandObject>)GetField(landModule, "m_landList");
        landList[ParcelLocalId] = land;
        scene.LandChannel = landModule;

        // The audiences, in the order the presence walk takes them (the graph
        // rebuilds its list from the presence map's insertion order): the
        // actor, then a witness root over the parcel, a ghost root out of the
        // region and a child over it. Every seated member is a connected
        // client in the scene's ClientManager, which the overlay walk reads;
        // an actor with no presence is neither seated nor connected — the
        // gate's AgentId still comes from its client.
        string actorKind = c.ActorPresence switch
        {
            "root" => "root-on-parcel",
            "child" => "child",
            "none" => null,
            _ => throw new InvalidOperationException($"unknown actor presence {c.ActorPresence}"),
        };
        var audiences = new List<Audience>
        {
            MakeAudience(scene, c, actor, parcelGroup, "actor", actor, actorKind, OnParcel,
                c.ActorPresence != "none", c.ActorPresence == "child", 20000),
            MakeAudience(scene, c, actor, parcelGroup, "witness", Witness, "root-on-parcel", OnParcel, true, false, 20001),
            MakeAudience(scene, c, actor, parcelGroup, "ghost", Ghost, "root-off-parcel", OffRegion, true, false, 20002),
            MakeAudience(scene, c, actor, parcelGroup, "child", ChildAgent, "child", OnParcel, true, true, 20003),
        };
        IClientAPI actorClient = audiences[0].Client;

        // The LandObject constructor copies the LandData it is given, so the
        // before state and the stored detection read the land object's own
        // copy: the abandon and reclaim handlers mutate it in place
        // (1761-1766, 1783-1795) and only then hand it to UpdateLandObject,
        // which stores another copy (252-275); DeedToGroup goes through the
        // channel's UpdateLandObject with a fresh copy (LandObject.cs 774).
        // A refused case keeps the same reference.
        var beforeData = land.LandData;
        object beforeRecord = Record(beforeData);
        int start = UnixSeconds();
        switch (c.Op)
        {
            case "abandon":
                landModule.ClientOnParcelAbandonRequest(ParcelLocalId, actorClient);
                break;
            case "reclaim":
                landModule.ClientOnParcelReclaim(ParcelLocalId, actorClient);
                break;
            case "deed":
                landModule.ClientOnParcelDeedToGroup(ParcelLocalId, DeedGroupOf(c, parcelGroup), actorClient);
                break;
            default:
                throw new InvalidOperationException($"unknown op {c.Op}");
        }
        int end = UnixSeconds();

        var afterData = land.LandData;
        bool stored = !ReferenceEquals(beforeData, afterData);
        // Only a reclaim stamps the claim (1786); the window says so without
        // anchoring the volatile number.
        bool claimStamped = stored && afterData.ClaimDate >= start && afterData.ClaimDate <= end;

        return new
        {
            id = c.Id,
            stored,
            storedLocalId = stored ? afterData.LocalID : -1,
            claim = new { seeded = SeededClaim, stamped = claimStamped },
            before = beforeRecord,
            after = stored ? Record(afterData) : null,
            audiences = audiences.Select(a => new
            {
                tag = a.Tag,
                agentId = a.Agent.ToString(),
                kind = a.Kind,
                seated = a.Seated,
                properties = a.Properties.Select(p => new
                {
                    sequenceId = p.Sequence,
                    snapSelection = p.Snap,
                }).ToArray(),
                overlays = a.Overlays.Count,
                overlaySequences = a.Overlays.ToArray(),
                // The pin's parcel-crossing field (ScenePresence.cs 203-230),
                // which the port documents as not carried: a root over the
                // parcel takes the parcel's global id here, a ghost keeps the
                // zero.
                currentParcelUuid = a.Presence is null ? null : a.Presence.currentParcelUUID.ToString(),
            }).ToArray(),
        };
    }

    /// Builds one audience member: a recording client over the tag's agent, a
    /// presence when seated (the graph's normal registration is protected
    /// internal), and a connected-client entry when seated. Roots are set
    /// root; the constructor's child default stands for the child kinds.
    static Audience MakeAudience(Scene scene, Case c, UUID actor, UUID parcelGroup,
        string tag, UUID agent, string kind, Vector3 position, bool seated, bool child, int port)
    {
        var audience = new Audience { Tag = tag, Agent = agent, Kind = kind, Seated = seated };
        var properties = audience.Properties;
        var overlays = audience.Overlays;
        ScenePresence presence = null;
        var client = InputProxy.For<IClientAPI>((m, a) =>
        {
            if (m == "SendLandProperties")
            {
                properties.Add(((int)a[0], (bool)a[1]));
                return null;
            }
            if (m == "SendLandParcelOverlay")
            {
                overlays.Add((int)a[1]);
                return null;
            }
            return m switch
            {
                "get_AgentId" => agent,
                "get_SceneAgent" => presence,
                "get_StartPos" => position,
                "get_StartFar" => 128f,
                "get_FirstName" => "Fixture",
                "get_LastName" => "User",
                "get_RemoteEndPoint" => new IPEndPoint(IPAddress.Loopback, port),
                "RefreshGroupMembership" => null,
                "IsGroupMember" => (UUID)a[0] == parcelGroup && c.Member,
                "GetGroupPowers" => agent == actor && (UUID)a[0] == parcelGroup ? c.Powers : 0ul,
                _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
                _ => throw Unexpected(m),
            };
        });
        audience.Client = client;
        if (seated)
        {
            var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence",
                BindingFlags.Instance | BindingFlags.NonPublic);
            presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), PresenceType.User]);
            if (!child)
                presence.IsChildAgent = false;
            audience.Presence = presence;
            ClientManagerOf(scene).Add(client);
        }
        return audience;
    }

    /// The deed's target group: null deeds to the parcel's own group (what a
    /// viewer's deed menu sends for the parcel's group), the literals name
    /// Zero and another group.
    static UUID DeedGroupOf(Case c, UUID parcelGroup) => c.DeedGroup switch
    {
        null => parcelGroup,
        "zero" => UUID.Zero,
        "other" => OtherGroup,
        var text when text.Length > 0 => new UUID(text),
        _ => throw new InvalidOperationException($"unknown deed group {c.DeedGroup}"),
    };

    /// The id each actor name sends. "admin" and "member" are the stranger
    /// with their levels and memberships; "group" is the parcel group's own
    /// uuid, which the owner branch of GenericParcelOwnerPermission (1140)
    /// admits on a group-owned parcel.
    static UUID ActorId(string actor) => actor switch
    {
        "owner" => ParcelOwner,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        "admin" => Stranger,
        "member" => Stranger,
        "group" => ParcelGroup,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    /// The region's whole bitmap holds the parcel, so every point inside the
    /// region is over it and only the bounds refuse.
    static bool[,] Bitmap()
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
                bitmap[x, y] = true;
        return bitmap;
    }

    /// One <c>LandData</c> as the fixture records it. The claim date stays
    /// out: a reclaim stamps the wall clock (1786), and the byte-for-byte
    /// verify would differ on every run. The top-level `claim` pair carries
    /// it instead — the seed every parcel starts with, and whether the stored
    /// claim landed inside the handler's window.
    static object Record(LandData land) => new
    {
        localId = land.LocalID,
        globalId = land.GlobalID.ToString(),
        name = land.Name,
        description = land.Description,
        ownerId = land.OwnerID.ToString(),
        groupId = land.GroupID.ToString(),
        isGroupOwned = land.IsGroupOwned,
        flags = land.Flags,
        salePrice = land.SalePrice,
        authBuyerId = land.AuthBuyerID.ToString(),
        seeAvs = land.SeeAVs,
        anyAvSounds = land.AnyAVSounds,
        groupAvSounds = land.GroupAVSounds,
    };

    static ClientManager ClientManagerOf(Scene scene)
    {
        var field = typeof(SceneBase).GetField("m_clientManager", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("SceneBase has no field m_clientManager");
        return (ClientManager)field.GetValue(scene);
    }

    static int UnixSeconds() => (int)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds;

    static void SetField(object target, string name, object value)
    {
        var field = target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException($"{target.GetType().Name} has no field {name}");
        field.SetValue(target, value);
    }

    static object GetField(object target, string name)
    {
        var field = target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException($"{target.GetType().Name} has no field {name}");
        return field.GetValue(target);
    }

    static Exception Unexpected(string method) => new InvalidOperationException("unexpected fixture input: " + method);

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ParcelOwnershipOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        Directory.SetCurrentDirectory(AppContext.BaseDirectory); // ScenePresenceAnimator loads data/avataranimations.xml.
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            var rows = Cases.Select(input => new { input, observed = Observe(input) }).ToArray();
            count = rows.Length;
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                primedSequence = PrimedSequence,
                seededClaim = SeededClaim,
                users = new
                {
                    scope = Scope.ToString(),
                    estateOwner = EstateOwner.ToString(),
                    manager = Manager.ToString(),
                    parcelOwner = ParcelOwner.ToString(),
                    authBuyerSeed = AuthBuyerSeed.ToString(),
                    stranger = Stranger.ToString(),
                    witness = Witness.ToString(),
                    ghost = Ghost.ToString(),
                    childAgent = ChildAgent.ToString(),
                    parcelGroup = ParcelGroup.ToString(),
                    otherGroup = OtherGroup.ToString(),
                },
                cases = rows,
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"parcel-ownership: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"parcel-ownership: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("parcel-ownership: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"parcel-ownership: {count} cases {args[0]} passed");
        return 0;
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}