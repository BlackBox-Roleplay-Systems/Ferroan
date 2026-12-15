// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Return-object observations (P5.8, Q657) from the pinned methods at Pin10
// 7dbaf74dd6:
//   LandManagementModule.ReturnObjectsInParcel (1994-2055)
//   LandObject.ReturnLandObjects (1913-1988)
//   PermissionsModule.CanReturnObjects (1684-1787) behind the
//   ScenePermissions dispatcher (Scene.Permissions.cs 582-605)
//
// Every case runs the real handler over a real scene graph, the real land
// module's position-based `primsOverMe` maintenance and the real permissions
// module, and records the sets that reach `Scene.returnObjects` — the row's
// closes are the permission decision and the set of objects that leave. The
// pin's `returnObjects` also records an `AddReturn` (Scene.cs 2255-2275) that
// leaves as an instant message on the next Backup; that record is not among
// the row's closes and the override replaces it with the recording
// (docs/found/Q657.md).
//
// The recording is canonical: the objects inside one call are sorted by
// their uuid text and the calls are sorted among themselves, because the
// pin's per-owner call order is its dictionary's enumeration order — not
// reproducible and not viewer-observable, each call being one owner's
// `returnObjects` on its own. Ferroan replays with its own deterministic
// first-seen order and compares the canonical forms.
//
// The group-owned sequence (PermissionsModule.cs 1739-1775, TB222) is
// recorded as the pin runs it: the three bit checks stack. The section 5
// answer to question 14 (decided 10 December 2026, #627) changes which bits
// the deeded, set and plain objects need; the replay names every case the
// divergence changes and asserts both recordings (docs/found/Q657.md).
//
// `expected.resolvedGod` carries the pin's own resolution of the actor's god
// level (the `IsGod` the presence computed from the account level and the
// config), so the replay feeds it to its context instead of re-deriving the
// god rules — the permissions oracle already pins those. `expected.thrown`
// carries the exception type the handler threw, when it threw one: the
// `LocalID == -1` refusal log indexes the list the decision just emptied
// (LandManagementModule.cs 2051–2053, TB356), so a refused specific return
// throws while formatting its own warning, after the calls the iteration
// reached. Ferroan logs the count and the owner key instead and never throws
// (docs/found/Q657.md).

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.ReturnOracle;

static class Program
{
    static readonly UUID Agent = new("00000000-0000-4000-8000-000000000001");
    static readonly UUID LandOwner = new("00000000-0000-4000-8000-000000000002");
    static readonly UUID Stranger = new("00000000-0000-4000-8000-000000000003");
    static readonly UUID Group = new("00000000-0000-4000-8000-000000000004");
    static readonly UUID OtherGroup = new("00000000-0000-4000-8000-000000000005");
    static readonly Vector3 OnParcel = new(32, 40, 22);
    const int ParcelLocalId = 1;

    // These property names are the INI keys written to the fixture, the same
    // set the permissions oracle writes: the god keys resolve the actor's
    // `IsGod`, the rest carry the mode arms.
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

    /// One fixture box. `Owner` and `Group` are identity tags: "agent",
    /// "landOwner", "stranger", "group", "other" or "zero". `OffParcel`
    /// places the box beyond the region bounds, where the position-based
    /// parcel lookup answers null. `Child` links one extra part to the box
    /// through the pin's own `CopyPart`, the way a viewer's link would: the
    /// child's uuid is not a group's, and the task lookup reads an entity
    /// map that holds groups only.
    record ObjectSpec(string Tag, string Owner, string Group = null, bool Attachment = false,
        bool OffParcel = false)
    {
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public bool Child { get; init; }
    }

    record Case(
        string Name,
        bool ActorOwnsLand = false,
        bool ActorIsGroupMember = false,
        ulong Powers = 0,
        bool ActorIsEstateManager = false,
        bool ActorIsEstateOwner = false,
        int UserLevel = 0,
        bool NoPermissionsModule = false,
        bool LandHasGroup = true,
        bool LandGroupOwned = false,
        ObjectSpec[] Objects = null,
        uint ReturnType = 2,
        int LocalId = ParcelLocalId,
        string[] OwnerTags = null,
        string[] TaskTags = null)
    {
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
        public Settings Settings { get; init; } = new();
    }

    // The standard box set: every identity over one parcel, plus the actor's
    // attachment and a stranger's box beyond the region bounds. The attachment
    // sits in `primsOverMe` because the fixture feeds the real maintenance
    // handler directly; the decision removes attachments before any land rule
    // (1700-1704) either way, and the rebuild the grid runs would drop it
    // before the selection — the recorded calls are the same under both.
    static readonly ObjectSpec[] AllBoxes =
    [
        new("agent", "agent"),
        new("land", "landOwner"),
        new("stranger", "stranger"),
        new("deeded", "group", "group"),
        new("set", "stranger", "group"),
        new("plain", "stranger", "other"),
        new("attach", "agent", Attachment: true),
        new("off", "stranger", OffParcel: true),
    ];

    // The group-owned sequence's three boxes: the land's group deeded one, a
    // stranger set one to the group, and a stranger's plain box.
    static readonly ObjectSpec[] GroupBoxes =
    [
        new("deeded", "group", "group"),
        new("set", "stranger", "group"),
        new("plain", "stranger", "other"),
    ];

    // One box per actor-relevant owner: the actor's, the land owner's and a
    // stranger's.
    static readonly ObjectSpec[] OwnerBoxes =
    [
        new("agent", "agent"),
        new("land", "landOwner"),
        new("stranger", "stranger"),
    ];

    static readonly Case[] Cases = [
        // The parcel branch, the Owner type (2): the parcel owner's own boxes
        // select, and the decision keeps them for the parcel owner, the estate
        // staff and the god alike.
        new("owner-type-parcel-owner-actor", ActorOwnsLand: true, ReturnType: 2, Objects: OwnerBoxes),
        new("owner-type-stranger-actor-refused", ReturnType: 2, Objects: OwnerBoxes),
        new("owner-type-estate-manager-keeps", ActorIsEstateManager: true, ReturnType: 2,
            Objects: [new("land", "landOwner"), new("stranger", "stranger")]),
        new("owner-type-estate-owner-keeps", ActorIsEstateOwner: true, ReturnType: 2,
            Objects: [new("land", "landOwner")]),
        new("owner-type-god-keeps", UserLevel: 200, ReturnType: 2,
            Objects: [new("land", "landOwner")]) { Settings = new(automatic_gods: true) },

        // The Group type (4): the parcel's group's boxes but not the parcel
        // owner's, and a parcel with no group answers nothing.
        new("group-type-parcel-owner-actor", ActorOwnsLand: true, LandHasGroup: true, ReturnType: 4,
            Objects: [new("set", "stranger", "group"), new("deeded", "group", "group"), new("land", "landOwner")]),
        // The Group arm's own exclusion (1941-1942): a box the parcel owner
        // owns and has set to the parcel's group does not ride — the chain's
        // `continue` skips it inside the Group arm, and no other arm runs in
        // this call. A port without the clause would leave the box on the
        // owner rule, so this case pins the skip.
        new("group-type-parcel-owners-own-group-box-skipped", ActorOwnsLand: true,
            LandHasGroup: true, ReturnType: 4, Objects: [new("ownset", "agent", "group")]),
        new("group-type-parcel-without-group", ActorOwnsLand: true, LandHasGroup: false, ReturnType: 4,
            Objects: GroupBoxes),
        new("group-type-stranger-actor-refused", LandHasGroup: true, ReturnType: 4,
            Objects: [new("set", "stranger", "group"), new("deeded", "group", "group")]),
        new("group-type-estate-manager-keeps", ActorIsEstateManager: true, LandHasGroup: true, ReturnType: 4,
            Objects: [new("set", "stranger", "group"), new("deeded", "group", "group")]),

        // The Other type (8): everyone the owner and group rules leave out.
        new("other-type-parcel-owner-actor-everyone", ActorOwnsLand: true, LandHasGroup: false, ReturnType: 8,
            Objects: AllBoxes),
        new("other-type-stranger-actor-per-owner", ReturnType: 8, Objects: OwnerBoxes),
        new("other-type-parcel-group-set-excluded", ActorOwnsLand: true, LandHasGroup: true, ReturnType: 8,
            Objects: [new("set", "stranger", "group"), new("plain", "stranger", "other"), new("stranger", "stranger")]),
        new("other-type-god-keeps", UserLevel: 200, ReturnType: 8,
            Objects: [new("agent", "agent"), new("stranger", "stranger")]) { Settings = new(automatic_gods: true) },

        // The List type (16): the packet's owner list.
        new("list-type-parcel-owner-actor", ActorOwnsLand: true, ReturnType: 16,
            OwnerTags: ["stranger"], Objects: [new("stranger", "stranger"), new("agent", "agent")]),
        new("list-type-stranger-box-refused", ReturnType: 16, OwnerTags: ["stranger"],
            Objects: [new("stranger", "stranger"), new("agent", "agent")]),
        new("list-type-empty-owner-list", ActorOwnsLand: true, ReturnType: 16, OwnerTags: [],
            Objects: [new("stranger", "stranger")]),
        new("list-type-god-keeps", UserLevel: 200, ReturnType: 16, OwnerTags: ["stranger"],
            Objects: [new("stranger", "stranger")]) { Settings = new(automatic_gods: true) },
        new("list-type-deeded-box-owner-is-the-group", ReturnType: 16, OwnerTags: ["group"],
            Objects: [new("deeded", "group", "group")]),

        // The values the chain names no branch for select nothing.
        new("type-zero-selects-nothing", ActorOwnsLand: true, ReturnType: 0,
            Objects: [new("stranger", "stranger")]),
        new("type-sell-selects-nothing", ActorOwnsLand: true, ReturnType: 32,
            Objects: [new("stranger", "stranger")]),
        new("type-unnamed-three-selects-nothing", ActorOwnsLand: true, ReturnType: 3,
            Objects: [new("stranger", "stranger")]),
        new("type-99-selects-nothing", ActorOwnsLand: true, ReturnType: 99,
            Objects: [new("stranger", "stranger")]),
        // The chain compares the raw value against each enum form (1922,
        // 1935, 1950, 1965), never the bits: the combined Owner|Group (6)
        // rides no arm and selects nothing over a parcel holding both the
        // owner's box and a group-set box, where a bitwise reading would
        // select both and the owner's box would ride the owner rule.
        new("type-owner-group-combined-selects-nothing", ActorOwnsLand: true,
            LandHasGroup: true, ReturnType: 6,
            Objects: [new("agent", "agent"), new("set", "stranger", "group")]),

        // An unknown parcel answers nothing (1998-2003).
        new("unknown-parcel-answers-nothing", ActorOwnsLand: true, ReturnType: 2, LocalId: 99,
            Objects: [new("stranger", "stranger")]),

        // The group-owned sequence (1739-1775, TB222): no membership refuses
        // both lists; each bit alone leaves only the box the pin's first
        // matching check admits; every bit leaves all three. The estate
        // manager and the god are privileged before the sequence runs.
        new("group-land-nonmember-refused", LandGroupOwned: true, ReturnType: 16,
            OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-group-owned-bit", LandGroupOwned: true, ActorIsGroupMember: true,
            Powers: (ulong)GroupPowers.ReturnGroupOwned, ReturnType: 16,
            OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-group-set-bit", LandGroupOwned: true, ActorIsGroupMember: true,
            Powers: (ulong)GroupPowers.ReturnGroupSet, ReturnType: 16,
            OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-non-group-bit", LandGroupOwned: true, ActorIsGroupMember: true,
            Powers: (ulong)GroupPowers.ReturnNonGroup, ReturnType: 16,
            OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-all-bits", LandGroupOwned: true, ActorIsGroupMember: true,
            Powers: (ulong)(GroupPowers.ReturnGroupOwned | GroupPowers.ReturnGroupSet | GroupPowers.ReturnNonGroup),
            ReturnType: 16, OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-owned-and-set-without-nongroup", LandGroupOwned: true, ActorIsGroupMember: true,
            Powers: (ulong)(GroupPowers.ReturnGroupOwned | GroupPowers.ReturnGroupSet), ReturnType: 16,
            OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-estate-manager-keeps-all", LandGroupOwned: true, ActorIsEstateManager: true,
            ReturnType: 16, OwnerTags: ["group", "stranger"], Objects: GroupBoxes),
        new("group-land-god-keeps-all", LandGroupOwned: true, UserLevel: 200, ReturnType: 16,
            OwnerTags: ["group", "stranger"], Objects: GroupBoxes) { Settings = new(automatic_gods: true) },

        // The attachment rule: the decision removes an attached box before
        // any land rule, the owner's own and the god's alike.
        new("attachment-never-leaves-for-its-owner", ActorOwnsLand: true, ReturnType: 16,
            OwnerTags: ["agent"], Objects: [new("attach", "agent", Attachment: true)]),
        new("attachment-never-leaves-for-god", UserLevel: 200, ReturnType: 16, OwnerTags: ["agent"],
            Objects: [new("attach", "agent", Attachment: true)]) { Settings = new(automatic_gods: true) },

        // The `LocalID == -1` branch: only return type 1 runs (2009-2014),
        // the task ids resolve to objects and group by owner (2016-2035), and
        // each list faces the decision with no parcel (2043) — the land
        // resolves under each object's position, so an object over no land
        // never leaves (1725-1729) and the actor's own box leaves on the
        // owner rule wherever it sits. A refused list throws while logging
        // (TB356) after the calls the iteration reached.
        new("minus-one-own-object-leaves", ReturnType: 1, LocalId: -1, TaskTags: ["agent"],
            Objects: [new("agent", "agent")]),
        new("minus-one-stranger-object-refused", ReturnType: 1, LocalId: -1, TaskTags: ["stranger"],
            Objects: [new("stranger", "stranger")]),
        new("minus-one-unknown-task-skipped", ReturnType: 1, LocalId: -1,
            TaskTags: ["agent", "unknown"], Objects: [new("agent", "agent")]),
        // A link child's uuid is not a group's: the graph's entity map holds
        // groups and presences, no parts (SceneGraph.cs 501-508, 1228-1233),
        // so the child's uuid answers null exactly as the unknown one does
        // and the handler logs and skips it (2019-2035) — alone, and behind
        // which the owner's own box still rides.
        new("minus-one-link-child-task-skipped", ReturnType: 1, LocalId: -1,
            TaskTags: ["agentChild"], Objects: [new("agent", "agent") { Child = true }]),
        new("minus-one-link-child-and-own-object", ReturnType: 1, LocalId: -1,
            TaskTags: ["agentChild", "agent"], Objects: [new("agent", "agent") { Child = true }]),
        new("minus-one-mixed-tasks", ReturnType: 1, LocalId: -1,
            TaskTags: ["agent", "stranger", "unknown"], Objects: OwnerBoxes),
        new("minus-one-wrong-type-refused", ReturnType: 2, LocalId: -1, TaskTags: ["agent"],
            Objects: [new("agent", "agent")]),
        new("minus-one-off-parcel-object-refused", ReturnType: 1, LocalId: -1, TaskTags: ["off"],
            Objects: [new("off", "stranger", OffParcel: true)]),
        new("minus-one-own-object-off-parcel-leaves", ReturnType: 1, LocalId: -1, TaskTags: ["offown"],
            Objects: [new("offown", "agent", OffParcel: true)]),
        new("minus-one-group-land-deeded", LandGroupOwned: true, ActorIsGroupMember: true,
            Powers: (ulong)GroupPowers.ReturnGroupOwned, ReturnType: 1, LocalId: -1,
            TaskTags: ["deeded"], Objects: [new("deeded", "group", "group")]),
        new("minus-one-two-owners-one-kept", ReturnType: 1, LocalId: -1,
            TaskTags: ["agent", "land"], Objects: OwnerBoxes),
        // The refusal first: the pin throws on the refused list's log line
        // (TB356) before the iteration reaches the actor's own box, so its
        // recording carries no call; Ferroan logs the refusal and the later
        // list still leaves (docs/found/Q657.md). This is the one case whose
        // recording a stop-at-first-refusal implementation would match.
        new("minus-one-refused-then-kept", ReturnType: 1, LocalId: -1,
            TaskTags: ["stranger", "agent"], Objects: OwnerBoxes),

        // The mode arms ahead of every rule: bypass answers the console's
        // forced value (1687, initially true) and a missing permissions
        // module leaves the dispatcher answering true (Scene.Permissions.cs
        // 582-604).
        new("bypass-parcel-branch-keeps", ReturnType: 2, Objects: [new("land", "landOwner")])
        {
            Settings = new(serverside_object_permissions: false)
        },
        new("bypass-minus-one-keeps", ReturnType: 1, LocalId: -1, TaskTags: ["stranger"],
            Objects: [new("stranger", "stranger")])
        {
            Settings = new(serverside_object_permissions: false)
        },
        new("no-permissions-module-parcel-branch", ReturnType: 2, NoPermissionsModule: true,
            Objects: [new("land", "landOwner")]),
        new("no-permissions-module-minus-one", ReturnType: 1, LocalId: -1,
            TaskTags: ["stranger"], Objects: [new("stranger", "stranger")], NoPermissionsModule: true),
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ReturnOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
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
                Console.Error.WriteLine($"return: missing fixture {path}");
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
                    Console.Error.WriteLine($"return: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"return: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"return: {rows.Length} cases {args[0]} passed");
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

    // The lightweight scene constructor provides a real graph and permission
    // event dispatcher (the permissions oracle's); the returnObjects override
    // records the leaving sets instead of running the pin's AddReturn and
    // DeRezObjects, the record the row does not close and the take path that
    // DeRezObjects half the take oracle already pins.
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;

        /// The sets that reached `returnObjects`, in call order.
        public List<string[]> Leaving { get; } = new();

        public override bool returnObjects(SceneObjectGroup[] returnobjects, IClientAPI client)
        {
            Leaving.Add([.. returnobjects.Select(group => group.UUID.ToString())]);
            return true;
        }
    }

    static object Observe(Case c)
    {
        var config = c.Settings.Config();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.EstateSettings.EstateOwner = c.ActorIsEstateOwner ? Agent : LandOwner;
        if (c.ActorIsEstateManager) info.EstateSettings.AddEstateManager(Agent);
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[1] == Agent ? new UserAccount { UserLevel = c.UserLevel } : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
            m == "GetMembershipData" ? ((UUID)a[0] == Group && (UUID)a[1] == Agent && c.ActorIsGroupMember
                ? new GroupMembershipData { GroupPowers = c.Powers } : null) : throw Unexpected(m)));

        var module = new DefaultPermissionsModule();
        module.Initialise(config);
        module.AddRegion(scene);
        if (c.NoPermissionsModule)
        {
            module.RemoveRegion(scene);
        }
        else if (scene.RequestModuleInterface<IPermissionsModule>() != module)
        {
            throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        ScenePresence presence = null;
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent, "get_SceneAgent" => presence,
            "IsGroupMember" => (UUID)a[0] == Group && c.ActorIsGroupMember,
            "GetGroupPowers" => (UUID)a[0] == Group && c.ActorIsGroupMember ? c.Powers : 0ul,
            "get_FirstName" => "Fixture", "get_LastName" => "User",
            "get_StartPos" => OnParcel, "get_StartFar" => 128f,
            "RefreshGroupMembership" => null,
            _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
            _ => throw Unexpected(m)
        });
        // The graph's normal presence registration is protected internal in the pin.
        var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence", BindingFlags.Instance | BindingFlags.NonPublic);
        presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), PresenceType.User]);

        // The land: one parcel covering the region, keyed by the local id the
        // packet carries. The module gets the real fields `AddRegion` would
        // set — the scene, the region size and the cell-to-parcel map — so the
        // position-based lookup the maintenance and the `land is null` path
        // run is the pin's own.
        var landData = new LandData
        {
            OwnerID = c.LandGroupOwned ? Group : c.ActorOwnsLand ? Agent : LandOwner,
            GroupID = c.LandHasGroup ? Group : UUID.Zero,
            IsGroupOwned = c.LandGroupOwned,
            LocalID = ParcelLocalId,
            Name = "Fixture",
        };
        var land = new LandObject(landData, scene);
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

        var byTag = new Dictionary<string, SceneObjectGroup>();
        var childTags = new Dictionary<string, UUID>();
        var offParcel = new Vector3(scene.RegionInfo.RegionSizeX + 44, scene.RegionInfo.RegionSizeY + 44, 22);
        foreach (var spec in c.Objects ?? [])
        {
            var obj = new SceneObjectGroup(Resolve(spec.Owner), spec.OffParcel ? offParcel : OnParcel,
                PrimitiveBaseShape.CreateBox());
            // The fixed uuid per tag, so the recording names the same boxes
            // the input does and the replay compares strings; the group's
            // setter re-keys the part table, the root part's would not.
            obj.UUID = BoxUuid(spec.Tag);
            obj.RootPart.Name = spec.Tag;
            obj.RootPart.GroupID = Resolve(spec.Group);
            obj.IsAttachment = spec.Attachment;
            if (!scene.AddNewSceneObject(obj, false, false))
                throw new InvalidOperationException($"fixture object did not enter the graph: {spec.Tag}");
            byTag[spec.Tag] = obj;
            if (spec.Child)
            {
                // The pin's own part-copy path, user-exposed so the child
                // takes a fresh uuid: a part entered this way sits in the
                // group's part table and nowhere the task lookup reads, so
                // its uuid answers null there exactly as an unknown uuid
                // does. The uuid stays out of the fixture — the child never
                // reaches a recorded call.
                var child = obj.CopyPart(obj.RootPart, Agent, obj.GroupID, true);
                childTags[spec.Tag + "Child"] = child.UUID;
            }
            // The primsOverMe feed: the public maintenance handler the
            // OnObjectAddedToScene event runs, position and all.
            landModule.EventManagerOnParcelPrimCountAdd(obj);
        }

        UUID[] owners = [.. (c.OwnerTags ?? []).Select(Resolve)];
        UUID[] tasks = [.. (c.TaskTags ?? []).Select(tag =>
            byTag.TryGetValue(tag, out var obj) ? obj.UUID
            : childTags.TryGetValue(tag, out var childUuid) ? childUuid
            : UUID.Random())];
        // The `LocalID == -1` refusal log indexes the list the decision just
        // emptied (LandManagementModule.cs 2051–2053, TB356), so a refused
        // specific return throws while formatting its own warning — the calls
        // recorded before the throw are the ones the pin made, and the throw
        // itself is part of the observation. Ferroan logs the count and the
        // owner key instead (docs/found/Q657.md).
        string thrown = null;
        try
        {
            landModule.ReturnObjectsInParcel(c.LocalId, c.ReturnType, owners, tasks, client);
        }
        catch (Exception error)
        {
            thrown = error.GetType().Name;
        }

        var calls = scene.Leaving
            .Select(call => call.OrderBy(text => text, StringComparer.Ordinal).ToArray())
            .OrderBy(call => string.Join(",", call), StringComparer.Ordinal)
            .ToArray();
        return new { calls, resolvedGod = presence.IsGod, thrown };
    }

    static UUID Resolve(string tag) => tag switch
    {
        "agent" => Agent,
        "landOwner" => LandOwner,
        "stranger" => Stranger,
        "group" => Group,
        "other" => OtherGroup,
        "zero" or null => UUID.Zero,
        _ => throw new InvalidOperationException("unknown identity tag: " + tag),
    };

    /// A fixed uuid per box tag, the last two digits the tag's place in the
    /// fixture's own numbering. An unknown tag fails generation: every box a
    /// case names must be one the recording can name back.
    static UUID BoxUuid(string tag) => tag switch
    {
        "agent" => new("00000000-0000-4000-8000-000000000041"),
        "land" => new("00000000-0000-4000-8000-000000000042"),
        "stranger" => new("00000000-0000-4000-8000-000000000043"),
        "deeded" => new("00000000-0000-4000-8000-000000000044"),
        "set" => new("00000000-0000-4000-8000-000000000045"),
        "plain" => new("00000000-0000-4000-8000-000000000046"),
        "attach" => new("00000000-0000-4000-8000-000000000047"),
        "off" => new("00000000-0000-4000-8000-000000000048"),
        "offown" => new("00000000-0000-4000-8000-000000000049"),
        "ownset" => new("00000000-0000-4000-8000-00000000004A"),
        _ => throw new InvalidOperationException("unknown box tag: " + tag),
    };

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