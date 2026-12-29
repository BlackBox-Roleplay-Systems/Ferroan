// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.Avatar.Dialog;
using OpenSim.Region.CoreModules.Avatar.Gods;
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
    /// The session `GodsModule.RequestGodlikePowers` (164) compares with the
    /// presence's own client. A mismatch returns before the toggle and before
    /// the denial, so the fixture answers `get_SessionId` with this and passes
    /// it to every request it records.
    static readonly UUID Session = new("00000000-0000-4000-8000-000000000006");
    static readonly UUID Stranger = new("00000000-0000-4000-8000-000000000006");
    // A second asker, never the object's owner, whom the three estate-owner rows
    // make the estate owner so that 1426's second clause has somebody to spare.
    static readonly UUID Administrator = new("00000000-0000-4000-8000-000000000007");
    /// A UUID the graph holds no object under, so `GetGroupByPrim` (2455) answers
    /// null for it and 2455-2457 refuses before the masks and before the clause
    /// the Q897 rows are about. Not `UUID.Zero`: 2455's lookup is the same for
    /// both, but a zero id is what several other arms of the module read as
    /// "no group", and this row is about the lookup and not about that.
    static readonly UUID UnknownObject = new("00000000-0000-4000-8000-000000000008");
    static readonly Vector3 Position = new(32, 40, 22);
    /// The second prim's position, far enough from [`Position`] that neither
    /// lookup can answer for the other.
    static readonly Vector3 SecondPosition = new(36, 40, 22);

    // These property names are the INI keys written to the fixture.
    record Settings(string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true, bool allow_grid_gods = true,
        bool region_owner_is_god = false, bool region_manager_is_god = false,
        bool force_grid_gods_only = false, bool automatic_gods = false,
        bool implicit_gods = false, bool propagate_permissions = true,
        [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        string allowed_script_editors = null,
        [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        string allowed_script_creators = null)
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            var startup = config.AddConfig("Startup");
            foreach (var setting in JsonSerializer.SerializeToElement(this).EnumerateObject())
            {
                // The two keys this fixture writes to `[Permissions]` instead, so
                // writing them here too would leave 587-588's later section to
                // answer with the same text and record nothing about the split.
                if (setting.Name is "allowed_script_editors" or "allowed_script_creators")
                    continue;
                startup.Set(setting.Name, setting.Value.ToString());
            }
            if (allowed_script_editors is not null || allowed_script_creators is not null)
            {
                var permissions = config.AddConfig("Permissions");
                if (allowed_script_editors is not null)
                    permissions.Set("allowed_script_editors", allowed_script_editors);
                if (allowed_script_creators is not null)
                    permissions.Set("allowed_script_creators", allowed_script_creators);
            }
            return config;
        }
    }

    // One recorded text of `[Permissions] allowed_script_editors`, and the three
    // askers `CanEditScript` (1421-1433) is put to about it. The object below is
    // the one the Q846 checkbox test uses: an owner of a modifiable prim holding
    // a script whose item grants Modify and Copy, so 1432's `CanViewScript`
    // admits them and 1426-1427 is the only arm left that can refuse.
    // `OwnerIsAdmin` is 1426's second clause: `region_owner_is_god` with a second
    // UUID as the estate owner makes `IsAdministrator` (622-623) true for that
    // UUID and for nobody else, so the same text that refuses the object's owner
    // admits them. A null `Value` writes no key at all, which is the
    // `defaultValue.ToString()` path at 587-588.
    record ScriptEditorCase(string Name, string Value, bool OwnerIsAdmin = false);

    static readonly ScriptEditorCase[] ScriptEditorCases = [
        // The pin's initializer (102) and the enum's other value (70-74).
        new("key-absent", null),
        new("all", "All"),
        new("all-lower", "all"),
        new("all-padded", " all "),
        // The alias 590-593 compares after `ToLower` on the text as read, so
        // the two padded forms are not the alias and reach the parse instead,
        // where `gods` is neither a name of the enum nor a number.
        new("gods", "gods"),
        new("gods-upper", "GODS"),
        new("gods-padded", " gods "),
        new("gods-padded-tab", "\tgods\t"),
        // The names 598 matches case-insensitively after trimming both sides.
        new("administrators", "Administrators"),
        new("administrators-lower", "administrators"),
        new("administrators-padded", " Administrators "),
        new("administrators-trailing-nbsp", "Administrators\u00A0"),
        // The numeric form the review names: `1` is `UserSet.Administrators`,
        // and the parse takes it with a sign, with leading zeros, and behind
        // leading whitespace of either set.
        new("numeric-one", "1"),
        new("numeric-one-padded", " 1 "),
        new("numeric-one-signed", "+1"),
        new("numeric-one-leading-zeros", "01"),
        new("numeric-one-wide-zeros", "0000000000000000000001"),
        new("numeric-one-leading-nbsp", "\u00A01"),
        // Texts that parse to a value the two-value enum is not, throw outside
        // `Int32`, or are not the enum at all: 596-604 keeps the default for
        // every one of them, and the default is `UserSet.All`.
        new("numeric-zero", "0"),
        new("numeric-two", "2"),
        new("numeric-negative-one", "-1"),
        new("numeric-overflow", "2147483648"),
        new("numeric-fraction", "1.0"),
        new("numeric-exponent", "1e0"),
        new("numeric-hex", "0x1"),
        new("numeric-thousands-separator", "1_0"),
        new("numeric-one-trailing-nbsp", "1\u00A0"),
        new("word-maybe", "maybe"),
        new("empty", ""),
        // The comma-separated name list 598's `Enum.Parse` also accepts (Q846's
        // fourth review): a text holding a ',' is read as a list of member names
        // and their values combined, so `All, Administrators` reaches 1 and
        // 1426-1427 refuses the ordinary owner exactly as `Administrators` does.
        // Each part is matched as a name only — a number in the list throws, as
        // does a part that is no member at all — and 596-604 keeps the default
        // for both, so the gate stays open for those two.
        new("comma-all-administrators", "All, Administrators"),
        new("comma-administrators-all", "Administrators, All"),
        new("comma-all-administrators-lower", "all, administrators"),
        new("comma-all-administrators-padded", " All , Administrators "),
        new("comma-administrators-twice", "Administrators, Administrators"),
        new("comma-all-all", "All, All"),
        // A part that is not a member of the two-value enum throws at 598, and
        // 596-604 keeps `UserSet.All`, so neither list closes the gate.
        new("comma-all-unknown", "All, Maybe"),
        new("comma-numeric", "1, 1"),
        new("comma-trailing", "All,"),
        // 1426's second clause, recorded so the table cannot read as "the key
        // refuses everybody" without showing the administrator it spares.
        new("administrators-estate-owner-admin", "Administrators", OwnerIsAdmin: true),
        new("numeric-one-estate-owner-admin", "1", OwnerIsAdmin: true),
        new("all-estate-owner-admin", "All", OwnerIsAdmin: true),
    ];

    // One recorded text of `[Permissions] allowed_script_creators`, and the two
    // doors `PermissionsModule` puts that field to. `CanCreateObjectInventory`
    // (2445-2470) is the one the viewer's "New Script" runs through
    // (`Scene.Inventory.cs` 2680, over the facade at `Scene.Permissions.cs`
    // 1086-1098); its sibling `CanCreateUserInventory` (2478-2488) is the one the
    // viewer's own inventory creation runs through (`Scene.Inventory.cs` 1812,
    // `InventoryAccessModule.cs` 170, facade 1185-1197). Both read the one field
    // (96) through the one parse (583-610), and they do not agree about an
    // administrator: 2465 refuses one and 2484 spares one. That disagreement is
    // `docs/tranquillity-bugs/can-create-object-inventory-refuses-administrators.md`,
    // and Q897's port reproduces it rather than repairing it, so every row records
    // both doors' answers for the same text and the same asker.
    //
    // `OwnerIsAdmin` makes the asker the estate owner under `region_owner_is_god`,
    // which is what `IsAdministrator` (619-633) answers for them at 622-623. The
    // asker is the object's owner in every row as well, so `GetObjectPermissions`
    // hands the mask test at 2459-2461 either every bit (943-950, the
    // administrator arm) or the owner's own (958-959), and 2463-2467 is the only
    // arm left that can refuse. That is the same trick the estate-owner rows above
    // use and for the same reason: a row refused upstream of the clause proves
    // nothing about the clause.
    //
    // `Bypass` is `serverside_object_permissions = false`, the module's
    // `m_bypassPermissions` (158): 2448 returns its value before the field is read
    // at all. It is the order the port preserves, and the reason the defect hides
    // on a region running with bypass on.
    record ScriptCreatorCase(string Name, string Value, bool Bypass = false, bool OwnerIsAdmin = false);

    static readonly ScriptCreatorCase[] ScriptCreatorCases = [
        // The pin's initializer (96) and the enum's other value (70-74). The
        // parse's own grammar is measured once, in `ScriptEditorCases`, through
        // the same function over the same two sections; these are the texts the
        // two doors are put to, and each of the three that refuse the editors key
        // refuses this one too.
        new("key-absent", null),
        new("all", "All"),
        new("gods", "gods"),
        new("gods-upper", "GODS"),
        new("gods-padded", " gods "),
        new("administrators", "Administrators"),
        new("numeric-one", "1"),
        new("comma-all-administrators", "All, Administrators"),
        // Texts that parse to no value: 596-604 keeps `UserSet.All` and both
        // doors stay open, which is what keeps the table from reading as a
        // refusal of everything.
        new("word-maybe", "maybe"),
        new("empty", ""),
        new("numeric-zero", "0"),
        // The two knobs, each beside the text that would refuse without it.
        new("bypass-gods", "gods", Bypass: true),
        new("gods-estate-owner-admin", "gods", OwnerIsAdmin: true),
        new("administrators-estate-owner-admin", "Administrators", OwnerIsAdmin: true),
        new("numeric-one-estate-owner-admin", "1", OwnerIsAdmin: true),
        new("all-estate-owner-admin", "All", OwnerIsAdmin: true),
    ];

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
        string scriptPath = Path.GetFullPath(Path.Combine(args[1], "script-editors.json"));
        string creatorPath = Path.GetFullPath(Path.Combine(args[1], "script-creators.json"));
        Directory.SetCurrentDirectory(AppContext.BaseDirectory); // ScenePresenceAnimator loads data/avataranimations.xml.
        var rows = Cases.Select(input => new { input, settings = input.Settings, expected = Observe(input) }).ToArray();
        var scriptRows = ScriptEditorCases.Select(input => new
        {
            input = new { name = input.Name },
            settings = new
            {
                allowed_script_editors = input.Value,
                region_owner_is_god = input.OwnerIsAdmin
            },
            expected = ObserveScriptEditor(input)
        }).ToArray();
        var creatorRows = ScriptCreatorCases.Select(input => new
        {
            input = new { name = input.Name },
            settings = new
            {
                allowed_script_creators = input.Value,
                serverside_object_permissions = !input.Bypass,
                region_owner_is_god = input.OwnerIsAdmin
            },
            expected = ObserveScriptCreator(input)
        }).ToArray();
        var options = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
        string json = JsonSerializer.Serialize(new { revision = args[3], cases = rows }, options).ReplaceLineEndings("\n") + "\n";
        string scriptJson = JsonSerializer.Serialize(new { revision = args[3], cases = scriptRows }, options).ReplaceLineEndings("\n") + "\n";
        string creatorJson = JsonSerializer.Serialize(new { revision = args[3], cases = creatorRows }, options).ReplaceLineEndings("\n") + "\n";
        int outcome = Publish(args[0], path, json, "permissions")
            | Publish(args[0], scriptPath, scriptJson, "permissions script editors")
            | Publish(args[0], creatorPath, creatorJson, "permissions script creators");
        if (outcome != 0)
            return outcome;
        Console.WriteLine($"permissions: {rows.Length} cases {args[0]} passed");
        Console.WriteLine($"permissions: {scriptRows.Length} script-editor cases {args[0]} passed");
        Console.WriteLine($"permissions: {creatorRows.Length} script-creator cases {args[0]} passed");
        return 0;
    }

    /// <summary>
    /// Writes one recording, or compares the fixture stored for it against a
    /// fresh observation. Every file of a run goes through here, so they are
    /// written and checked the same way and a mismatch names the file.
    /// </summary>
    static int Publish(string action, string path, string json, string label)
    {
        if (action == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
            return 0;
        }
        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"{label}: missing fixture {path}");
            return 1;
        }
        string stored = File.ReadAllText(path).ReplaceLineEndings("\n");
        if (stored == json)
            return 0;
        try
        {
            using var observation = JsonDocument.Parse(json);
            using var fixture = JsonDocument.Parse(stored);
            string field = Difference(observation.RootElement, fixture.RootElement, "fixture");
            Console.Error.WriteLine($"{label}: fixture differs at {field ?? "formatting or property order"}");
        }
        catch (JsonException error)
        {
            Console.Error.WriteLine($"{label}: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
        }
        return 1;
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

        // Q858: the two modules the viewer's own request runs through. The
        // toggle below is `GodsModule.RequestGodlikePowers` (157-171) and not
        // `ScenePresence.GrantGodlikePowers` called directly, because the
        // denial at 169-170 lives in the module and a recording that calls the
        // presence bypasses it. `DialogModule` is registered first so
        // `GodsModule.RegionLoaded` (76-79) finds one, which is what makes
        // 169's `m_dialogModule != null` true here as it is in a shipped
        // region — `scene_god_mode.rs` records that test as always true.
        var dialog = new DialogModule();
        dialog.Initialise(config);
        dialog.AddRegion(scene);
        dialog.RegionLoaded(scene);
        var gods = new GodsModule();
        gods.Initialise(config);
        gods.AddRegion(scene);
        gods.RegionLoaded(scene);
        if (scene.RequestModuleInterface<IGodsModule>() != gods)
            throw new InvalidOperationException("GodsModule did not register");

        ScenePresence presence = null;
        // Q858: what `SendAdminResponse` carries, in the order the pin sends
        // it. `GodController` holds the only two callers in the tree —
        // `RequestGodMode` (219) and `SyncViewerState` (210) — and both pass
        // `UUID.Zero` and `(uint)m_viewergodlevel`. `SyncViewerState` is the
        // arrival resend `CompleteMovement` makes (`ScenePresence.cs` 2478),
        // which this fixture now runs as the first of the three steps
        // `RecordGodToggle` records; `RequestGodMode` sends only when the level
        // moved from the one the viewer was last told, so an empty list is the
        // recording of a refusal and not of a missing observation.
        var adminResponses = new List<(UUID Token, uint Level)>();
        object RecordAdminResponse(UUID token, uint level)
        {
            adminResponses.Add((token, level));
            return null;
        }
        // Q858: what the refusal carries. `GodsModule.cs` 169-170 hands the
        // text at 170 to `DialogModule.SendAlertToUser`, and the UUID overload
        // (94-98) resolves the presence again and gives it to
        // `SendAgentAlertMessage` with `modal` false. Both are recorded: the
        // text alone does not say which overload ran, and a port that sent the
        // alert modally would match on the text.
        var alerts = new List<(string Message, bool Modal)>();
        object RecordAlert(string message, bool modal)
        {
            alerts.Add((message, modal));
            return null;
        }
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent, "get_SceneAgent" => presence,
            // 164's gate, which the requests below have to pass.
            "get_SessionId" => Session,
            "IsGroupMember" => (UUID)a[0] == membershipGroup && c.Member,
            "GetGroupPowers" => (UUID)a[0] == membershipGroup && c.Member ? (ulong)c.Powers : 0ul,
            "get_FirstName" => "Fixture", "get_LastName" => "User",
            "get_StartPos" => Position, "get_StartFar" => 128f,
            "RefreshGroupMembership" => null,
            "SendAdminResponse" => RecordAdminResponse((UUID)a[0], (uint)a[1]),
            "SendAgentAlertMessage" => RecordAlert((string)a[0], (bool)a[1]),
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
            // Q858's god steps, recorded last and run last. Every probe above
            // reads `sp.IsGod` — `PermissionsModule.cs` 776, 999, 1214, 1272,
            // 1692, 1936, 1980, 2014 and 2380 — so the steps have to follow
            // them all; and `isGod` and `isViewerUIGod` above are read before
            // them, which is what makes those two the constructor's answer and
            // this one the arrival's and the toggle's. C# evaluates an object
            // initializer's members in source order, so the two reads and this
            // call cannot swap places.
            god = RecordGodToggle(presence, gods, adminResponses, alerts)
        };
    }

    /// Q858's three steps on one presence, in the order the pin takes them.
    ///
    /// The first is the arrival resend. `CompleteMovement` calls
    /// `GodController.SyncViewerState` (`ScenePresence.cs` 2478) inside its
    /// `!IsNPC` arm, after `MakeRootAgent` has cleared `IsChildAgent` (1484)
    /// and before the layer data and the initial avatar sends (2482, 2492).
    /// The presence this fixture builds is a child agent until that call — the
    /// constructor sets the flag at 1185 and
    /// `CreateAndAddChildScenePresence` (`SceneGraph.cs` 716-753) counts the
    /// presence as a child agent at 734 — so the flag is cleared here as
    /// `MakeRootAgent` clears it, which is what steps over `SyncViewerState`'s
    /// own child-agent return (207-208). Recording a child agent instead would
    /// show the level marked as sent and nothing sent, which is not the root
    /// arrival this row ports.
    ///
    /// The other two are the viewer's own request, sent to
    /// `GodsModule.RequestGodlikePowers` (157-171) and not to the presence
    /// directly. The module is what a viewer's (257) reaches: 160-162 refuse a
    /// stranger, a deleted or an NPC presence, 164 refuses a session that is
    /// not the presence client's own, and 167 then calls
    /// `ScenePresence.GrantGodlikePowers(token, godLike)` (5122-5131). 169-170
    /// is the refusal's other half and it lives only in the module: a request
    /// for god powers from a viewer who is still not a viewer god sends
    /// `DialogModule.SendAlertToUser` the text at 170. Calling the presence
    /// directly bypasses all of it, so both steps pass `Session`, which is what
    /// 164 compares against, and the zero token the module drops on its way to
    /// `GodController.RequestGodMode` (213-222), which sends `UUID.Zero`
    /// whatever it was given. The order is on then off, the order a viewer
    /// toggles: the second step is the one that proves the levels come back
    /// down, and the pair is what tells a region whose `implicit_gods` key
    /// keeps `m_godlevel` at the rights level from one that moves both
    /// together.
    ///
    /// Every step records the alerts beside the levels, because an empty
    /// `sent` is two different things and only the pair tells them apart: one
    /// with an alert is 169-170's refusal, one without is 217's guard finding
    /// the level the viewer was already told.
    ///
    /// The arrival step is what makes the pair read correctly, and it is why
    /// this recording starts here rather than at the toggle. Under
    /// `automatic_gods` the constructor has already filled `m_viewergodlevel`
    /// with the rights level (122-126) while `m_lastLevelToViewer` is still
    /// zero (60), so the arrival sends that level and moves the marker, and the
    /// first "on" then finds `RequestGodMode`'s guard at 217 closed and sends
    /// nothing. A recording that starts at the toggle assigns the level to "on"
    /// instead, and a port that never syncs at arrival matches it — the two
    /// shapes are indistinguishable until the arrival is recorded.
    static object RecordGodToggle(
        ScenePresence presence, IGodsModule gods,
        List<(UUID Token, uint Level)> log, List<(string Message, bool Modal)> alerts)
    {
        object Step(Action act)
        {
            int mark = log.Count;
            int alertMark = alerts.Count;
            act();
            return new
            {
                sent = log.Skip(mark)
                    .Select(answer => new { token = answer.Token.ToString(), level = answer.Level })
                    .ToArray(),
                alerts = alerts.Skip(alertMark)
                    .Select(alert => new { message = alert.Message, modal = alert.Modal })
                    .ToArray(),
                isGod = presence.IsGod,
                isViewerUIGod = presence.IsViewerUIGod,
            };
        }
        // `MakeRootAgent`'s own write (1484): the flag `CompleteMovement` has
        // already cleared by the time it reaches 2478.
        presence.IsChildAgent = false;
        return new
        {
            arrival = Step(() => presence.GodController.SyncViewerState()),
            on = Step(() => gods.RequestGodlikePowers(Agent, Session, UUID.Zero, true)),
            off = Step(() => gods.RequestGodlikePowers(Agent, Session, UUID.Zero, false)),
        };
    }

    static TaskInventoryItem RestoreItem(SceneObjectPart part, ItemMasks masks)
    {
        if (masks is not null)
        {
            var item = new TaskInventoryItem {
                ItemID = UUID.Random(), OwnerID = part.OwnerID, InvType = (int)InventoryType.Notecard,
                CurrentPermissions = (uint)masks.Current, GroupPermissions = (uint)masks.Group,
                EveryonePermissions = (uint)masks.Everyone
            };
            part.Inventory.RestoreInventoryItems([item]);
            return item;
        }
        return null;
    }

    /// <summary>
    /// The Q846 recording: what the pin's own `CanEditScript` (1421-1433)
    /// answers for one text of `[Permissions] allowed_script_editors`. The
    /// module here is the one this project compiles in, `Initialise` runs
    /// `ParseUserSetConfigSetting` (583-608) over the config the case built, and
    /// the verdicts come from the facade at `Scene.Permissions.cs` 675-687, so
    /// the table is the pin's answer and not a restatement of it. The scene is
    /// the smallest one that reaches 1426 through 1432: an owner present, owning
    /// a modifiable prim, holding a script whose item grants Modify and Copy.
    /// Three askers are put to it and each answers a different arm: `Agent`, the
    /// object's owner and the one 1426-1427 may refuse; `Administrator`, a second
    /// UUID the three estate-owner rows name as the estate owner so that 1426's
    /// second clause has somebody to spare and 2089-2090 can answer for them; and
    /// `Stranger`, whom the object names nowhere and whose refusal at 2137-2139
    /// keeps the table from reading as a refusal of everything. The
    /// administrator needs no presence of their own: 622-623 answers before
    /// `IsGridAdministrator` looks for one at 650.
    /// </summary>
    static object ObserveScriptEditor(ScriptEditorCase c)
    {
        var config = new Settings(region_owner_is_god: c.OwnerIsAdmin, allowed_script_editors: c.Value).Config();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.EstateSettings.EstateOwner = c.OwnerIsAdmin ? Administrator : LandOwner;
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            // Any asker: 654's fetch runs for a user the scene holds no presence
            // for, which is the stranger row below, and the level 0 it answers
            // is what keeps 652 and 656 from making anybody a grid administrator.
            m == "GetUserAccount" ? new UserAccount { UserLevel = 0 } : throw Unexpected(m)));
        var module = new DefaultPermissionsModule();
        module.Initialise(config);
        module.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != module)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        ScenePresence presence = null;
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent, "get_SceneAgent" => presence,
            "IsGroupMember" => false, "GetGroupPowers" => 0ul,
            "get_FirstName" => "Fixture", "get_LastName" => "User",
            "get_StartPos" => Position, "get_StartFar" => 128f,
            "RefreshGroupMembership" => null,
            _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
            _ => throw Unexpected(m)
        });
        // The graph's normal presence registration is protected internal in the pin.
        var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence", BindingFlags.Instance | BindingFlags.NonPublic);
        presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), PresenceType.User]);

        var group = new SceneObjectGroup(Agent, Position, PrimitiveBaseShape.CreateBox());
        var root = group.RootPart;
        root.BaseMask = (uint)Mask.AllEffective;
        root.OwnerMask = (uint)(Mask.Modify | Mask.Copy | Mask.Transfer | Mask.Move);
        group.InvalidateEffectivePerms();
        if (!scene.AddNewSceneObject(group, false, false))
            throw new InvalidOperationException("fixture object did not enter the graph");
        var item = RestoreItem(root, new ItemMasks(Mask.Modify | Mask.Copy, 0, 0));
        var permissions = scene.Permissions;
        return new
        {
            // 1426-1427's subject: the ordinary owner the key may refuse, who is
            // never the estate owner and so is never the asker 1426 spares.
            owner = permissions.CanEditScript(item.ItemID, root.UUID, Agent),
            // 1426's second clause, asked of a second UUID the three estate-owner
            // rows make the estate owner, so `null` here is not an administrator's
            // answer and the two fields are never one call over one asker.
            administrator = c.OwnerIsAdmin
                ? (bool?)permissions.CanEditScript(item.ItemID, root.UUID, Administrator)
                : null,
            // A user the object names nowhere: 2137-2139's masks refuse them
            // whatever the key says, so the table cannot read as refusing all.
            stranger = permissions.CanEditScript(item.ItemID, root.UUID, Stranger),
        };
    }

    /// <summary>
    /// The Q897 recording: what the pin's own `CanCreateObjectInventory`
    /// (2445-2470) and its sibling `CanCreateUserInventory` (2478-2488) answer
    /// for one text of `[Permissions] allowed_script_creators`. The module here is
    /// the one this project compiles in, `Initialise` runs
    /// `ParseUserSetConfigSetting` (583-610) over the config the case built, and
    /// both verdicts come from the facade at `Scene.Permissions.cs` 1086-1098 and
    /// 1185-1197, so the table is the pin's answer and not a restatement of it.
    ///
    /// The scene is the smallest one that reaches 2463-2467 through 2465: an owner
    /// present, owning a modifiable prim, and a second prim of theirs the lock
    /// leaves without Modify. Five questions are put to the object door and each
    /// answers a different arm -- `Agent` on the modifiable prim, which is 2680's
    /// question and the one the clause decides; `Stranger`, whom the scene holds no
    /// presence for and which 2450-2453 refuses whatever the key says;
    /// [`UnknownObject`], which 2455-2457 refuses; `Agent` on the second prim,
    /// which 2459-2461 refuses; and `Agent` on a notecard rather than an LSL item,
    /// which is 2463's type test and the arm the clause never opens. The user door
    /// is asked of the owner beside them, because 2484 exempts an administrator
    /// and 2465 does not, and the pair is the disagreement the bug file records.
    ///
    /// The second prim carries no Move, so it is locked, and both arms of
    /// `GetObjectPermissions` strip Modify from it: the lockmask at 953-957 for an
    /// ordinary owner and 945-946 for an administrator. That is deliberate. The row
    /// is about the arm *ahead* of the clause, so it has to refuse for whoever
    /// asks, or the estate-owner rows would answer through 943-950 instead and
    /// witness nothing about the order.
    /// </summary>
    static object ObserveScriptCreator(ScriptCreatorCase c)
    {
        var config = new Settings(
            serverside_object_permissions: !c.Bypass,
            region_owner_is_god: c.OwnerIsAdmin,
            allowed_script_creators: c.Value).Config();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.EstateSettings.EstateOwner = c.OwnerIsAdmin ? Agent : LandOwner;
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            // Any asker: 654's fetch runs for a user the scene holds no presence
            // for, which is the stranger row below, and the level 0 it answers is
            // what keeps 652 and 656 from making anybody a grid administrator.
            m == "GetUserAccount" ? new UserAccount { UserLevel = 0 } : throw Unexpected(m)));
        var module = new DefaultPermissionsModule();
        module.Initialise(config);
        module.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != module)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        ScenePresence presence = null;
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent, "get_SceneAgent" => presence,
            "IsGroupMember" => false, "GetGroupPowers" => 0ul,
            "get_FirstName" => "Fixture", "get_LastName" => "User",
            "get_StartPos" => Position, "get_StartFar" => 128f,
            "RefreshGroupMembership" => null,
            _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
            _ => throw Unexpected(m)
        });
        // The graph's normal presence registration is protected internal in the pin.
        var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence", BindingFlags.Instance | BindingFlags.NonPublic);
        presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), PresenceType.User]);

        var group = new SceneObjectGroup(Agent, Position, PrimitiveBaseShape.CreateBox());
        var root = group.RootPart;
        root.BaseMask = (uint)Mask.AllEffective;
        root.OwnerMask = (uint)(Mask.Modify | Mask.Copy | Mask.Transfer | Mask.Move);
        group.InvalidateEffectivePerms();
        if (!scene.AddNewSceneObject(group, false, false))
            throw new InvalidOperationException("fixture object did not enter the graph");

        // 2459-2461's answer, and the arm the clause sits behind.
        var second = new SceneObjectGroup(Agent, SecondPosition, PrimitiveBaseShape.CreateBox());
        var secondRoot = second.RootPart;
        secondRoot.BaseMask = (uint)Mask.AllEffective;
        secondRoot.OwnerMask = (uint)(Mask.Copy | Mask.Transfer);
        second.InvalidateEffectivePerms();
        if (!scene.AddNewSceneObject(second, false, false))
            throw new InvalidOperationException("second fixture object did not enter the graph");

        var permissions = scene.Permissions;
        int lsl = (int)InventoryType.LSL;
        int notecard = (int)InventoryType.Notecard;
        return new
        {
            // 2680's question: an LSL item into the owned prim's inventory.
            lsl_owner = permissions.CanCreateObjectInventory(lsl, root.UUID, Agent),
            // 2450-2453: no presence, so the key is never read.
            lsl_stranger = permissions.CanCreateObjectInventory(lsl, root.UUID, Stranger),
            // 2455-2457: `GetGroupByPrim` answers null for a UUID the graph holds.
            lsl_unknown_object = permissions.CanCreateObjectInventory(lsl, UnknownObject, Agent),
            // 2459-2461: the mask arm, ahead of the clause at 2463.
            lsl_no_modify_owner = permissions.CanCreateObjectInventory(lsl, secondRoot.UUID, Agent),
            // 2463's type test: the clause opens on LSL and on nothing else.
            notecard_owner = permissions.CanCreateObjectInventory(notecard, root.UUID, Agent),
            // The sibling door, 2478-2488, whose 2484 exempts an administrator.
            user_inventory_owner = permissions.CanCreateUserInventory(lsl, Agent),
        };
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
