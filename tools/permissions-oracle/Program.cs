// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using Mask = OpenSim.Framework.PermissionMask;

namespace Ferroan.PermissionsOracle;

static class Program
{
    static readonly UUID Agent = new("00000000-0000-4000-8000-000000000001");
    static readonly UUID Owner = new("00000000-0000-4000-8000-000000000002");
    static readonly UUID Group = new("00000000-0000-4000-8000-000000000003");
    static readonly UUID OtherGroup = new("00000000-0000-4000-8000-000000000005");
    static readonly UUID LandOwner = new("00000000-0000-4000-8000-000000000004");
    static readonly Vector3 Position = new(32, 40, 22);

    // These property names are the INI keys written to the fixture.
    record Settings(string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true, bool allow_grid_gods = true,
        bool region_owner_is_god = false, bool region_manager_is_god = false,
        bool force_grid_gods_only = false, bool automatic_gods = false,
        bool implicit_gods = false, bool propagate_permissions = true)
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

    record ItemMasks(Mask Current, Mask Group, Mask Everyone);

    record ActionProbe(bool RootGrant = false, bool PartGrant = false, bool? ServiceMember = null,
        bool NilParcelGroup = false, bool RezElsewhere = false, bool ForceDeny = false,
        bool NoHandler = false, bool MissingObject = false, bool MissingPresence = false,
        bool DeletedObject = false, bool DeletedPresence = false);

    record ChildPart(Mask OwnerMask, ItemMasks InventoryItem = null, bool Observe = false);

    // The inputs `Scene.Permissions.CanDeedObject` (1017–1033) takes beyond the
    // object and the presence, and the two refusals of its own it runs before
    // any handler. `NilTarget` is the packet's `GroupID` zero, which a viewer
    // can send; `OtherGroup` is a group the object does not name, which only the
    // module's 1206–1208 compares and which a bypass therefore skips. The null
    // `sog` and the null client come from `MissingObject` and `MissingPresence`
    // above; `NullPresenceClient` is the third clause of 1022, a client whose
    // `SceneAgent` is null while the client itself is not.
    record DeedProbe(bool NilTarget = false, bool OtherGroup = false, bool NullPresenceClient = false);

    record Case(string Name, bool OwnsObject = false, bool Deeded = false, bool Member = false,
        GroupPowers Powers = 0, Mask OwnerMask = Mask.AllEffective, Mask GroupMask = 0,
        Mask EveryoneMask = 0, bool Attachment = false, bool Manager = false,
        int UserLevel = 0, bool OwnsLand = false, bool GroupLand = false,
        ParcelFlags LandFlags = 0, bool HasLand = true, bool EstateOwner = false,
        Mask BaseMask = Mask.AllEffective, PrimFlags Flags = PrimFlags.Phantom,
        ItemMasks InventoryItem = null, bool FriendCanModify = false)
    {
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public bool NilOwner { get; init; }
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public bool NilGroup { get; init; }
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public bool MemberOfOtherGroup { get; init; }
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public int? CreationDate { get; init; }
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public ChildPart Child { get; init; }
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public ActionProbe Actions { get; init; }
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public DeedProbe Deed { get; init; }

        [JsonIgnore]
        public Settings Settings { get; init; } = new();
    }

    static readonly Case[] Cases = [
        new("owner", OwnsObject: true),
        new("owner-unlocked", OwnsObject: true, OwnerMask: Mask.Modify | Mask.Copy | Mask.Transfer | Mask.Move),
        new("owner-locked", OwnsObject: true, OwnerMask: Mask.Modify | Mask.Copy | Mask.Transfer),
        new("owner-inventory-no-copy", OwnsObject: true,
            InventoryItem: new(Mask.Modify | Mask.Move | Mask.Transfer, 0, 0)),
        new("other"), new("other-everyone-move", EveryoneMask: Mask.Move),
        new("other-everyone-copy-transfer", EveryoneMask: Mask.Copy | Mask.Transfer),
        new("other-copy-no-transfer", OwnerMask: Mask.Move | Mask.Copy, EveryoneMask: Mask.Copy),
        new("group-shared-member", Member: true, OwnerMask: Mask.Modify | Mask.Copy | Mask.Transfer | Mask.Move,
            GroupMask: Mask.Modify | Mask.Move | Mask.Copy),
        new("group-shared-member-locked", Member: true, OwnerMask: Mask.Modify | Mask.Copy | Mask.Transfer,
            GroupMask: Mask.Modify | Mask.Move | Mask.Copy),
        new("group-shared-no-base-transfer", Member: true, BaseMask: Mask.AllEffective & ~Mask.Transfer,
            GroupMask: Mask.Modify | Mask.Move | Mask.Copy, EveryoneMask: Mask.Copy),
        new("other-everyone-move-locked", OwnerMask: Mask.Modify | Mask.Copy | Mask.Transfer, EveryoneMask: Mask.Move),
        new("group-shared-nonmember", GroupMask: Mask.Modify | Mask.Move | Mask.Copy),
        new("group-owned-member", Deeded: true, Member: true),
        new("group-owned-nonmember", Deeded: true),
        new("friend-with-modify-rights", FriendCanModify: true),
        new("group-owned-manipulate", Deeded: true, Member: true, Powers: GroupPowers.ObjectManipulate),
        new("estate-owner", EstateOwner: true),
        new("estate-owner-as-admin", EstateOwner: true) { Settings = new(region_owner_is_god: true) },
        new("estate-manager", Manager: true),
        new("estate-manager-as-admin", Manager: true) { Settings = new(region_manager_is_god: true) },
        new("estate-manager-god-mode", Manager: true) { Settings = new(region_manager_is_god: true, automatic_gods: true) },
        // The estate identities fill only the implicit paths: the account
        // level applies to every agent, so estate staff who are grid gods
        // keep the grid level and the viewer god mode (CalcRightsGodLevel,
        // GodController.cs 138; the fetch at ScenePresence.cs 1208).
        new("estate-owner-grid-god", UserLevel: 200, EstateOwner: true) { Settings = new(automatic_gods: true) },
        new("estate-manager-grid-god", UserLevel: 200, Manager: true) { Settings = new(automatic_gods: true) },
        new("estate-owner-grid-god-implicit", UserLevel: 200, EstateOwner: true) { Settings = new(implicit_gods: true) },
        new("estate-manager-grid-god-level-199", UserLevel: 199, Manager: true) { Settings = new(automatic_gods: true) },
        new("estate-owner-grid-gods-disabled", UserLevel: 240, EstateOwner: true) { Settings = new(allow_grid_gods: false, automatic_gods: true) },
        new("grid-god-mode-off", UserLevel: 200),
        new("grid-god-mode-on", UserLevel: 200) { Settings = new(automatic_gods: true) },
        new("grid-god-implicit", UserLevel: 200) { Settings = new(implicit_gods: true) },
        new("grid-gods-disabled", UserLevel: 200) { Settings = new(allow_grid_gods: false, automatic_gods: true) },
        new("grid-god-locked-owner", UserLevel: 200, OwnsObject: true, OwnerMask: Mask.Copy | Mask.Transfer) { Settings = new(automatic_gods: true) },
        new("attachment-owner", OwnsObject: true, Attachment: true),
        new("attachment-other", Attachment: true, EveryoneMask: Mask.AllEffective),
        new("parcel-owned", OwnsLand: true),
        new("parcel-public-build", LandFlags: ParcelFlags.CreateObjects),
        new("parcel-group-build-member", Member: true, LandFlags: ParcelFlags.CreateGroupObjects),
        new("parcel-group-build-nonmember", LandFlags: ParcelFlags.CreateGroupObjects),
        new("parcel-deeded-member", Member: true, GroupLand: true),
        new("parcel-deeded-allow-rez", Member: true, GroupLand: true, Powers: GroupPowers.AllowRez),
        new("copy-and-duplicate", EveryoneMask: Mask.Copy | Mask.Transfer, LandFlags: ParcelFlags.CreateObjects),
        new("no-parcel", OwnsObject: true, HasLand: false),
        new("permissions-bypassed") { Settings = new(serverside_object_permissions: false) },
        new("bypass-restricted-mask", OwnerMask: Mask.Transfer) { Settings = new(serverside_object_permissions: false) },
        new("bypass-other-attachment", Attachment: true) { Settings = new(serverside_object_permissions: false) },
        new("scripted", Flags: PrimFlags.Scripted),
        new("touch", Flags: PrimFlags.Touch),
        new("money", Flags: PrimFlags.Money),
        new("inventory-drop", Flags: PrimFlags.AllowInventoryDrop),
        new("temporary", Flags: PrimFlags.Temporary),
        new("temporary-on-rez", Flags: PrimFlags.TemporaryOnRez),
        new("physics", Flags: PrimFlags.Physics),
        new("friend-on-deeded-object", Deeded: true, FriendCanModify: true),
        new("grid-god-locked-nonowner", UserLevel: 200, OwnerMask: Mask.Copy | Mask.Transfer)
            { Settings = new(automatic_gods: true) },
        new("friend-no-transfer", FriendCanModify: true, OwnerMask: Mask.Copy | Mask.Modify | Mask.Move),
        new("group-manipulate-no-transfer", Deeded: true, Member: true, Powers: GroupPowers.ObjectManipulate,
            OwnerMask: Mask.Copy | Mask.Modify | Mask.Move),
        new("attachment-friend", Attachment: true, FriendCanModify: true),
        new("attachment-group-member", Attachment: true, Member: true, GroupMask: Mask.Copy | Mask.Move),
        new("bypass-restrictive-inventory", InventoryItem: new(Mask.Transfer, 0, 0))
            { Settings = new(serverside_object_permissions: false) },
        new("bypass-child-owner-mask") { Child = new(Mask.Transfer, Observe: true),
            Settings = new(serverside_object_permissions: false) },
        new("nil-group-membership", Member: true, GroupMask: Mask.Copy | Mask.Move) { NilGroup = true },
        new("unowned-object") { NilOwner = true },
        new("child-inventory-modern", EveryoneMask: Mask.Copy, GroupMask: Mask.Copy)
            { CreationDate = 1493574995, Child = new(Mask.AllEffective, new(Mask.AllEffective, 0, 0)) },
        new("child-inventory-legacy", EveryoneMask: Mask.Copy, GroupMask: Mask.Copy)
            { CreationDate = 1493574994, Child = new(Mask.AllEffective, new(Mask.AllEffective, 0, 0)) },
        new("object-grant-root") { Child = new(Mask.AllEffective, Observe: true), Actions = new(RootGrant: true) },
        new("object-grant-child") { Child = new(Mask.AllEffective, Observe: true), Actions = new(PartGrant: true) },
        new("group-shared-client-only", Member: true, GroupMask: Mask.Modify) { Actions = new(ServiceMember: false) },
        new("group-shared-service-only", GroupMask: Mask.Modify) { Actions = new(ServiceMember: true) },
        new("owner-copy-no-transfer", OwnsObject: true, OwnerMask: Mask.Move | Mask.Copy, OwnsLand: true),
        new("other-copy-no-transfer-public-land", OwnerMask: Mask.Copy, EveryoneMask: Mask.Copy,
            LandFlags: ParcelFlags.CreateObjects),
        new("god-other-attachment", UserLevel: 200, Attachment: true)
            { Settings = new(automatic_gods: true) },
        new("group-rez-nil-parcel-group", Member: true, GroupLand: true, LandFlags: ParcelFlags.CreateGroupObjects,
            Powers: GroupPowers.AllowRez) { NilGroup = true, Actions = new(NilParcelGroup: true) },
        new("duplicate-at-source-parcel", OwnsObject: true, OwnsLand: true) { Actions = new(RezElsewhere: true) },
        new("parcel-shared-rez-power-no-create", Member: true, Powers: GroupPowers.AllowRez),
        new("shared-manipulate-only", Member: true, Powers: GroupPowers.ObjectManipulate),
        new("owner-no-copy-can-rez", OwnsObject: true, OwnerMask: Mask.Move | Mask.Transfer, OwnsLand: true),
        new("missing-object", OwnsObject: true) { Actions = new(MissingObject: true) },
        new("missing-presence", OwnsObject: true) { Actions = new(MissingPresence: true) },
        new("deleted-object", OwnsObject: true) { Actions = new(DeletedObject: true) },
        new("deleted-presence", OwnsObject: true) { Actions = new(DeletedPresence: true) },
        new("bypass-missing-object") { Settings = new(serverside_object_permissions: false), Actions = new(MissingObject: true) },
        new("bypass-deleted-presence") { Settings = new(serverside_object_permissions: false), Actions = new(DeletedPresence: true) },
        new("bypass-forced-denial", OwnsObject: true) { Settings = new(serverside_object_permissions: false), Actions = new(ForceDeny: true) },
        new("bypass-own-attachment", OwnsObject: true, Attachment: true)
            { Settings = new(serverside_object_permissions: false) },
        new("bypass-denied-deleted-object", OwnsObject: true)
            { Settings = new(serverside_object_permissions: false), Actions = new(ForceDeny: true, DeletedObject: true) },
        new("member-of-unrelated-group", Member: true, GroupMask: Mask.Modify | Mask.Move)
            { MemberOfOtherGroup = true },
        new("unregistered-handler-missing-object") { Actions = new(NoHandler: true, MissingObject: true) },
        new("unregistered-handler-missing-presence") { Actions = new(NoHandler: true, MissingPresence: true) },

        // `CanDeedObject` (Q757, P5.6b): the facade's four refusals at
        // `Scene.Permissions.cs` 1022–1023 run inside `if (handler is not null)`
        // and before the handler loop, so `PermissionsModule.cs` 1201's bypass
        // return is reached only after them, and the handler-less facade answers
        // true at 1032 without running any of them. `deed-bypass-nil-target` is
        // the case the order turns on: the packet's `GroupID` zero under a
        // bypass region, which a viewer can send and which a module-first port
        // admits and then writes nil over the owner.
        new("deed-enforce-member-with-the-power", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective) { Deed = new() },
        new("deed-enforce-nil-target", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Deed = new(NilTarget: true) },
        new("deed-enforce-foreign-group", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Deed = new(OtherGroup: true) },
        new("deed-bypass-nil-target", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Settings = new(serverside_object_permissions: false), Deed = new(NilTarget: true) },
        new("deed-bypass-nil-target-no-handler", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Actions = new(NoHandler: true), Deed = new(NilTarget: true) },
        new("deed-bypass-null-presence-client", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Settings = new(serverside_object_permissions: false), Deed = new(NullPresenceClient: true) },
        new("deed-bypass-missing-presence", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Settings = new(serverside_object_permissions: false), Actions = new(MissingPresence: true),
            Deed = new() },
        new("deed-bypass-missing-object", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Settings = new(serverside_object_permissions: false), Actions = new(MissingObject: true),
            Deed = new() },
        // 1206–1208's group compare is inside the module, after 1201, so bypass
        // admits a target the object does not name where enforce refuses it.
        new("deed-bypass-foreign-group", OwnsObject: true, Member: true,
            Powers: GroupPowers.DeedObject, GroupMask: Mask.AllEffective)
        { Settings = new(serverside_object_permissions: false), Deed = new(OtherGroup: true) },
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: PermissionsOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "objects.json"));
        Directory.SetCurrentDirectory(AppContext.BaseDirectory); // ScenePresenceAnimator loads data/avataranimations.xml.
        var rows = Cases.Select(input => new { input, settings = input.Settings, expected = Observe(input) }).ToArray();
        var options = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
        string json = JsonSerializer.Serialize(new { revision = args[3], cases = rows }, options).ReplaceLineEndings("\n") + "\n";
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"permissions: missing fixture {path}");
                return 1;
            }
            string stored = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (stored != json)
            {
                try
                {
                    using var observation = JsonDocument.Parse(json);
                    using var fixture = JsonDocument.Parse(stored);
                    string field = Difference(observation.RootElement, fixture.RootElement, "fixture");
                    Console.Error.WriteLine($"permissions: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"permissions: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"permissions: {rows.Length} cases {args[0]} passed");
        return 0;
    }

    static string Difference(JsonElement observed, JsonElement stored, string path)
    {
        if (observed.ValueKind != stored.ValueKind) return path;
        if (observed.ValueKind == JsonValueKind.Object)
        {
            foreach (var field in observed.EnumerateObject())
            {
                string key = $"{path}.{field.Name}";
                if (!stored.TryGetProperty(field.Name, out var value)) return key;
                if (Difference(field.Value, value, key) is { } difference) return difference;
            }
            foreach (var field in stored.EnumerateObject())
                if (!observed.TryGetProperty(field.Name, out _)) return $"{path}.{field.Name} (extra)";
            return null;
        }
        if (path == "fixture.cases")
        {
            int index = 0;
            foreach (var row in observed.EnumerateArray())
            {
                string name = row.GetProperty("input").GetProperty("name").GetString();
                string key = $"case {name}";
                if (index >= stored.GetArrayLength()) return $"{key} (missing)";
                if (Difference(row, stored[index++], key) is { } difference) return difference;
            }
            return index == stored.GetArrayLength() ? null : $"fixture.cases[{index}] (extra)";
        }
        return JsonElement.DeepEquals(observed, stored) ? null : path;
    }

    // The lightweight scene constructor provides a real graph and permission event dispatcher.
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    static object Observe(Case c)
    {
        UUID objectGroup = c.NilGroup ? UUID.Zero : Group;
        UUID membershipGroup = c.MemberOfOtherGroup ? OtherGroup : objectGroup;
        UUID objectOwner = c.NilOwner ? UUID.Zero : c.OwnsObject ? Agent : c.Deeded ? objectGroup : Owner;
        var probe = c.Actions ?? new ActionProbe();
        UUID objectGrantee = UUID.Zero;
        var config = c.Settings.Config();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.EstateSettings.EstateOwner = c.EstateOwner ? Agent : LandOwner;
        if (c.Manager) info.EstateSettings.AddEstateManager(Agent);
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[1] == Agent ? new UserAccount { UserLevel = c.UserLevel } : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
            m == "GetMembershipData" ? ((UUID)a[0] == membershipGroup && (UUID)a[1] == Agent && (probe.ServiceMember ?? c.Member)
                ? new GroupMembershipData { GroupPowers = (ulong)c.Powers } : null) : throw Unexpected(m)));
        bool GrantedTo(UUID grantee) => (grantee == Agent && c.FriendCanModify)
            || (!objectGrantee.IsZero() && grantee == objectGrantee);
        if (c.FriendCanModify || probe.RootGrant || probe.PartGrant)
            scene.RegisterModuleInterface<IFriendsModule>(InputProxy.For<IFriendsModule>((m, a) =>
                m == "GetRightsGrantedByFriend" ? (GrantedTo((UUID)a[0]) && (UUID)a[1] == objectOwner
                    ? (int)FriendRights.CanModifyObjects : 0) : throw Unexpected(m)));
        var land = new LandData { OwnerID = c.OwnsLand ? Agent : c.GroupLand ? Group : LandOwner,
            GroupID = probe.NilParcelGroup ? UUID.Zero : Group, IsGroupOwned = c.GroupLand, Flags = (uint)c.LandFlags };
        var parcel = InputProxy.For<ILandObject>((m, _) => m == "get_LandData" ? land : throw Unexpected(m));
        scene.LandChannel = InputProxy.For<ILandChannel>((m, a) => m is "GetLandObject" or "GetLandObjectClippedXY"
            ? (c.HasLand && !(probe.RezElsewhere && (float)a[0] == 96f) ? parcel : null) : throw Unexpected(m));

        // Record the caller's input before the real handler runs. Returning it leaves every bit intact.
        uint? flagInput = null;
        scene.Permissions.OnGenerateClientFlags += (_, _, flags) => { flagInput = flags; return flags; };
        var module = new DefaultPermissionsModule();
        module.Initialise(config);
        module.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != module)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        ScenePresence presence = null;
        // Q858: what `SendAdminResponse` carries, in the order the pin sends
        // it. `GodController` holds the only two callers in the tree —
        // `RequestGodMode` (219) and `SyncViewerState` (210), and the latter is
        // reached only from `CompleteMovement` (`ScenePresence.cs` 2478), which
        // this fixture does not run — and both pass `UUID.Zero` and
        // `(uint)m_viewergodlevel`. `RequestGodMode` sends only when the level
        // moved from the one the viewer was last told, so an empty list is the
        // recording of a refusal and not of a missing observation.
        var adminResponses = new List<(UUID Token, uint Level)>();
        object RecordAdminResponse(UUID token, uint level)
        {
            adminResponses.Add((token, level));
            return null;
        }
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent, "get_SceneAgent" => presence,
            "IsGroupMember" => (UUID)a[0] == membershipGroup && c.Member,
            "GetGroupPowers" => (UUID)a[0] == membershipGroup && c.Member ? (ulong)c.Powers : 0ul,
            "get_FirstName" => "Fixture", "get_LastName" => "User",
            "get_StartPos" => Position, "get_StartFar" => 128f,
            "RefreshGroupMembership" => null,
            "SendAdminResponse" => RecordAdminResponse((UUID)a[0], (uint)a[1]),
            _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
            _ => throw Unexpected(m)
        });
        // The graph's normal presence registration is protected internal in the pin.
        var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence", BindingFlags.Instance | BindingFlags.NonPublic);
        presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), PresenceType.User]);
        // A second client whose `SceneAgent` is null while the client itself is
        // not: the third clause of `Scene.Permissions.cs` 1022, which the
        // presence-less proxy above cannot reach because it nulls the client.
        // Nothing else is served, because 1022 refuses before 1025 casts it.
        var orphan = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent, "get_SceneAgent" => null,
            _ => throw Unexpected(m)
        });

        var group = new SceneObjectGroup(objectOwner, Position, PrimitiveBaseShape.CreateBox());
        var root = group.RootPart;
        root.GroupID = objectGroup;
        root.BaseMask = (uint)c.BaseMask;
        root.OwnerMask = (uint)c.OwnerMask;
        root.GroupMask = (uint)c.GroupMask;
        root.EveryoneMask = (uint)c.EveryoneMask;
        if (c.CreationDate is int date) root.CreationDate = date;
        root.Flags = PrimFlags.Phantom;
        SceneObjectPart child = null;
        if (c.Child is { } linked)
        {
            child = new SceneObjectPart(objectOwner, PrimitiveBaseShape.CreateBox(), Position,
                Quaternion.Identity, Vector3.UnitX) { GroupID = objectGroup, OwnerMask = (uint)linked.OwnerMask };
            group.AddPart(child);
        }
        group.InvalidateEffectivePerms();
        if (!scene.AddNewSceneObject(group, false, false))
            throw new InvalidOperationException("fixture object did not enter the graph");
        group.IsAttachment = c.Attachment;
        RestoreItem(root, c.InventoryItem);
        if (child is not null) RestoreItem(child, c.Child.InventoryItem);
        var part = c.Child?.Observe == true ? child : root;

        // Supply the observed prim state after attach. Runtime event flags are derived by the part.
        part.Flags = c.Flags;
        part.AllowedDrop = c.Flags.HasFlag(PrimFlags.AllowInventoryDrop);
        scriptEvents events = 0;
        if (c.Flags.HasFlag(PrimFlags.Touch)) events |= scriptEvents.touch_start;
        if (c.Flags.HasFlag(PrimFlags.Money)) events |= scriptEvents.money;
        if (events != 0 || part.AllowedDrop) part.SetScriptEvents(UUID.Random(), (ulong)events);
        var p = scene.Permissions;
        uint viewerFlags = p.GenerateClientFlags(part, presence);
        uint initialFlags = flagInput ?? throw new InvalidOperationException("flag handler was not called");
        uint moduleFlags = module.GenerateClientFlags(part, presence, initialFlags);
        objectGrantee = probe.RootGrant ? root.UUID : probe.PartGrant ? part.UUID : UUID.Zero;
        if (probe.ForceDeny) module.HandleForcePermissions("", ["force", "permissions", "false"]);
        if (probe.NoHandler) module.RemoveRegion(scene);
        if (probe.DeletedObject) typeof(EntityBase).GetProperty("IsDeleted").SetValue(group, true);
        if (probe.DeletedPresence) typeof(EntityBase).GetProperty("IsDeleted").SetValue(presence, true);
        var target = probe.MissingObject ? null : group;
        var targetPart = probe.MissingObject ? null : part;
        var targetID = probe.MissingObject ? UUID.Random() : part.UUID;
        var actor = probe.MissingPresence ? null : presence;
        var connection = probe.MissingPresence ? null : client;
        return new {
            effectiveOwnerMask = group.EffectiveOwnerPerms, effectiveGroupMask = group.EffectiveGroupPerms,
            effectiveEveryoneMask = group.EffectiveEveryOnePerms,
            effectiveGroupOrEveryoneMask = group.EffectiveGroupOrEveryOnePerms, isGod = presence.IsGod,
            isViewerUIGod = presence.IsViewerUIGod, clientFlagInput = initialFlags,
            moduleClientFlags = moduleFlags,
            generateClientFlags = viewerFlags,
            canRez = p.CanRezObject(1, Agent, probe.RezElsewhere ? new Vector3(96, 40, 22) : Position),
            canEdit = p.CanEditObject(target, connection), canMove = p.CanMoveObject(target, connection),
            canDelete = p.CanDeleteObject(target, connection), canTake = p.CanTakeObject(target, actor),
            canLink = p.CanLinkObject(Agent, targetID), canTakeCopy = p.CanTakeCopyObject(target, actor),
            canDuplicate = p.CanDuplicateObject(target, probe.MissingPresence ? UUID.Random() : Agent),
            canEditById = p.CanEditObject(targetID, Agent), canDeleteById = p.CanDeleteObject(targetID, Agent),
            canDelink = p.CanDelinkObject(Agent, targetID), canSelectObject = p.CanChangeSelectedState(targetPart, actor),
            // The deed gate, recorded only where a case asks for it. `p` is the
            // facade itself (`Scene.Permissions.cs` 1017–1033) and the handler
            // behind it is the `PermissionsModule.cs` this project compiles in,
            // so the answer is the pin's own and not a restatement of it: the
            // facade's 1022–1023 refusals run before the module's 1201 bypass
            // return, and 1032's handler-less `true` runs before both.
            deedCanDeed = c.Deed is { } deed
                ? (bool?)p.CanDeedObject(deed.NullPresenceClient ? orphan : connection, target,
                    deed.NilTarget ? UUID.Zero : deed.OtherGroup ? OtherGroup : objectGroup)
                : null,
            // Q858's god toggle, recorded last and run last. Every probe above
            // reads `sp.IsGod` — `PermissionsModule.cs` 776, 999, 1214, 1272,
            // 1692, 1936, 1980, 2014 and 2380 — so the toggle has to follow
            // them all; and `isGod` and `isViewerUIGod` above are read before
            // it, which is what makes those two the constructor's answer and
            // this one the toggle's. C# evaluates an object initializer's
            // members in source order, so the two reads and this call cannot
            // swap places.
            god = RecordGodToggle(presence, adminResponses)
        };
    }

    /// Q858's god toggle: the viewer's own `RequestGodlikePowers`, which
    /// `GodsModule.RequestGodlikePowers` (167) answers with
    /// `ScenePresence.GrantGodlikePowers(token, godLike)` (5122-5131). The
    /// token the viewer packs is dropped there — `GodController.RequestGodMode`
    /// (213-222) sends `UUID.Zero` whatever it was given — so both steps pass
    /// the zero UUID. The order is on then off, the order a viewer toggles: the
    /// second step is the one that proves the levels come back down, and the
    /// pair is what tells a region whose `implicit_gods` key keeps
    /// `m_godlevel` at the rights level from one that moves both together.
    static object RecordGodToggle(ScenePresence presence, List<(UUID Token, uint Level)> log)
    {
        object Step(bool god)
        {
            int mark = log.Count;
            presence.GrantGodlikePowers(UUID.Zero, god);
            return new
            {
                sent = log.Skip(mark)
                    .Select(answer => new { token = answer.Token.ToString(), level = answer.Level })
                    .ToArray(),
                isGod = presence.IsGod,
                isViewerUIGod = presence.IsViewerUIGod,
            };
        }
        return new { on = Step(true), off = Step(false) };
    }

    static void RestoreItem(SceneObjectPart part, ItemMasks masks)
    {
        if (masks is not null)
            part.Inventory.RestoreInventoryItems([new TaskInventoryItem {
                ItemID = UUID.Random(), OwnerID = part.OwnerID, InvType = (int)InventoryType.Notecard,
                CurrentPermissions = (uint)masks.Current, GroupPermissions = (uint)masks.Group,
                EveryonePermissions = (uint)masks.Everyone
            }]);
    }

    static Exception Unexpected(string method) => new InvalidOperationException("unexpected fixture input: " + method);
}

// Only service and viewer inputs are supplied. Unknown calls fail generation.
public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;
    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }
    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}
