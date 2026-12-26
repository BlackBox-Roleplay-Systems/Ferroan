// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Set-home observations (P5.9b, Q658b) from the pinned methods at Pin10
// 7dbaf74dd6:
//   LandManagementModule.ClientOnSetHome (2646-2696)
//   UserManagementModule.IsLocalGridUser (1312-1335), GetUserUUI (968-987) and
//     the GetUser (995-1082) behind both, all three real
//   PermissionsModule.IsAdministrator (617-632) and IsGridAdministrator
//     (640-660) behind the ScenePermissions dispatcher (Scene.Permissions.cs
//     883-923), which the chain's `IsAdministrator` and `IsGod` arms both read
//   DialogModule.SendAlertToUser (84-87), which every alert the handler speaks
//     goes through
//
// Every case runs the real handler over a real scene graph, the real land
// module's position-based parcel lookup (GetLandObject 978 -> 972 -> 1029) and
// the real user-management and permissions modules over a stubbed account
// service and a stubbed grid user service. What is recorded is the alert text
// the viewer receives, in order, and the arguments the GridUser `sethome` write
// carried; the five alert strings and the write's user id are the row's closes.
//
// Two things the row names are not driven here and are recorded in
// docs/found/Q658b.md. `LLClientView.HandleSetStartLocationRequest` (9570-9594)
// and its 255.5 substitution need a live `LLClientView` and a decoded packet,
// so Ferroan carries the substitution as a pure function of the packet and the
// presence's position and cites the lines. The alert exception at
// `LLClientView.cs` 3237 is already ported and tested at
// `crates/ferroan-client/src/entity_feed.rs`.
//
// The recording names the pin's own resolution of the locality and identifier
// reads rather than re-deriving the rules: `expected.alerts` is what the viewer
// receives and `expected.writes` what the grid user service was asked to store,
// so the replay feeds its facts to its own decision function and compares the
// alert. `expected.thrown` carries the exception type the handler threw, when it
// threw one.

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.Avatar.Dialog;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.SetHomeOracle;

static class Program
{
    static readonly UUID Agent = new("00000000-0000-4000-8000-000000000001");
    static readonly UUID LandOwner = new("00000000-0000-4000-8000-000000000002");
    static readonly UUID Group = new("00000000-0000-4000-8000-000000000004");
    static readonly UUID Region = new("00000000-0000-4000-8000-0000000000A1");
    static readonly UUID Telehub = new("00000000-0000-4000-8000-0000000000A2");
    static readonly Vector3 OnParcel = new(32, 40, 22);
    static readonly Vector3 Elsewhere = new(200, 210, 22);
    static readonly Vector3 LookAt = new(64, 72, 1.57f);
    const int ParcelLocalId = 1;

    /// `GroupPowers.AllowSetHome`, 268435456 in the `UtopiaSkye.OpenMetaverse`
    /// 1.2.9 assembly the pin links. The case carries the number the pin tests
    /// at 2671, not the name, so the recording names the bit it compares.
    const ulong AllowSetHome = 268_435_456;

    // These property names are the INI keys written to the fixture, the same
    // set the return oracle writes. `region_owner_is_god` and
    // `region_manager_is_god` resolve the estate arms of `IsAdministrator`
    // (622-626); `allow_grid_gods` resolves the account-level arm (648-657).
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
            // `UserManagementModule.Initialise` reads `Configs["Modules"]`
            // without a null guard (97), so a config with no `[Modules]` section
            // throws there before the module is enabled. Every shipped region
            // config carries the section — `RegionServerDefaults.ini` 2977 — and
            // none of them sets the key, so `GetString` answers its default, the
            // module's own `Name`. The fixture writes the default it would get
            // rather than the empty section, so the recording names the value.
            config.AddConfig("Modules").Set("UserManagementModule", "BasicUserManagementModule");
            return config;
        }
    }

    /// The pin's `UserManagementModule` with its console registration stubbed
    /// out. `Init` (1344-1354) ends in `RegisterConsoleCmds` (1356-1378), which
    /// writes through `MainConsole.Instance` — a static the stock host installs
    /// at startup and a fixture is not the host (`MainConsole.cs` 32-38, null
    /// until set). `tools/remote-admin-oracle` stands in a stub console for the
    /// same reason; this module registers three `Users` commands and nothing the
    /// set-home chain reads them back, so the override is the smaller stub and
    /// every method the chain calls stays the pin's.
    sealed class FixtureUserManagement : UserManagementModule
    {
        protected override void RegisterConsoleCmds() { }
    }

    /// One fixture input. `Telehub` is the region's telehub: "none" leaves
    /// `RegionSettings.TelehubObject` zero, "here" places the group on
    /// `OnParcel` and "elsewhere" beyond the parcel, so arm (d) of the chain
    /// (2672-2673) is decided by the group's position and not by its uuid.
    /// `Account` is what the account service answers for the actor, which is
    /// what both locality reads take. `EmptySceneList` removes the module from
    /// the scene after the scene captured its interface, so `GetUser` takes its
    /// `m_Scenes.Count <= 0` branch (1097-1100) while the handler still holds
    /// the module.
    record Case(
        string Name,
        bool ActorOwnsLand = false,
        bool LandHasGroup = false,
        bool ActorIsGroupMember = false,
        ulong Powers = 0,
        int UserLevel = 0,
        bool ActorIsEstateOwner = false,
        bool ActorIsEstateManager = false,
        bool NoPermissionsModule = false,
        bool NoGridUserService = false,
        bool EmptySceneList = false,
        string Telehub = "none",
        string Position = "on",
        string Account = "resident",
        bool WriteSucceeds = true)
    {
        // The permission settings only a case that needs one names; a case that
        // needs none carries nothing and runs the shipped `[Permissions]`
        // section, so the recording does not restate the defaults.
        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public Settings Settings { get; init; }
    }

    /// The arguments of one `IGridUserService.SetHome` call, in the pin's order
    /// (2684): the universal user identifier text, the region the home names,
    /// the position and the look-at.
    record Written(string UserID, string HomeID, float[] Position, float[] LookAt);

    static readonly Case[] Cases =
    [
        // The two refusals ahead of the allow chain (2650-2653).
        new("no-land", Position: "off"),
        new("no-grid-user-service", NoGridUserService: true),

        // The chain's own refusal (2662-2673 with every alternative false, then
        // 2694-2695): a resident of this grid on land no arm admits to.
        new("not-allowed-no-arm"),

        // The locality read the row names, which gates the whole chain (2664):
        // the account service answers no account, so `IsLocalGridUser` is false
        // (1326-1331) and the chain refuses whoever the arms would admit. The
        // second case is the one the row's phrase "a stranger is refused even
        // where the telehub allow would carry them" names — arm (d) is true and
        // the read still refuses.
        new("not-allowed-stranger", Account: "missing"),
        new("not-allowed-stranger-at-telehub", Account: "missing", Telehub: "here"),

        // Each allow of the chain on its own, over a resident account, with the
        // actor not the land owner unless the case is about the owner.
        new("allow-owner", ActorOwnsLand: true),
        new("allow-administrator", UserLevel: 200),
        new("allow-god-without-a-permissions-module", NoPermissionsModule: true),
        new("allow-estate-owner-as-administrator", ActorIsEstateOwner: true)
        {
            Settings = new() { region_owner_is_god = true }
        },
        new("allow-estate-manager-as-administrator", ActorIsEstateManager: true)
        {
            Settings = new() { region_manager_is_god = true }
        },
        new("allow-group-power", LandHasGroup: true, ActorIsGroupMember: true,
            Powers: AllowSetHome),
        new("allow-telehub-here", Telehub: "here"),

        // A non-local account: the pin's fresh branch answers `IsLocalGridUser`
        // true whatever `LocalToGrid` says (1330-1334), so the write is reached.
        new("nonlocal-account", ActorOwnsLand: true, Account: "nonlocal"),

        // The outcomes after the allow chain (2675-2691).
        new("write-failed", ActorOwnsLand: true, WriteSucceeds: false),
        new("home-position-set", ActorOwnsLand: true),

        // `GetUserUUI`'s two failures. Neither is reachable through the account
        // path in the pin: `IsLocalGridUser` refuses a stranger before the
        // chain runs (1330-1334), so the lookup alert needs a scene list the
        // module has left and the HG-visitor alert needs an account whose last
        // name begins with "@" (972-979), which no account service produces.
        // Both are recorded as the pin runs them (docs/found/Q658b.md).
        new("user-lookup-empty-scene-list", ActorOwnsLand: true, EmptySceneList: true),
        new("hg-visitor-account-name", ActorOwnsLand: true, Account: "hg-name"),
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: SetHomeOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        var rows = Cases.Select(input => new { input, expected = Observe(input) }).ToArray();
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
                Console.Error.WriteLine($"set-home: missing fixture {path}");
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
                    Console.Error.WriteLine($"set-home: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"set-home: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"set-home: {rows.Length} cases {args[0]} passed");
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

    /// The lightweight scene constructor provides a real graph and permission
    /// event dispatcher, as the return and permissions oracles' do.
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    static object Observe(Case c)
    {
        var config = (c.Settings ?? new Settings()).Config();
        // `RegionID` is what `LandObject.RegionUUID` (136-139) answers, and the
        // pin passes that to `SetHome` as the home region (2684).
        var info = new RegionInfo { RegionName = "Fixture", RegionID = Region };
        info.EstateSettings.EstateOwner = c.ActorIsEstateOwner ? Agent : LandOwner;
        if (c.ActorIsEstateManager) info.EstateSettings.AddEstateManager(Agent);
        var scene = new FixtureScene(info, config);

        var alerts = new List<string>();
        var writes = new List<Written>();

        // The two services the pin's user-management module reads at
        // RegionLoaded (155-160), and the write the handler makes (2650's null
        // check, 2684's call) goes to the same grid user service.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[1] == Agent ? AccountFor(c) : throw Unexpected(m)));
        if (!c.NoGridUserService)
        {
            scene.RegisterModuleInterface<IGridUserService>(InputProxy.For<IGridUserService>((m, a) =>
            {
                if (m != "SetHome")
                    throw Unexpected(m);
                writes.Add(new Written((string)a[0], ((UUID)a[1]).ToString(), Vec((Vector3)a[2]), Vec((Vector3)a[3])));
                return c.WriteSucceeds;
            }));
        }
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

        // The alert door. `LandManagementModule.RegionLoaded` captures
        // `m_Dialog` (189), so this is registered before it runs.
        scene.RegisterModuleInterface<IDialogModule>(new DialogModule());

        // The real user-management module: `IsLocalGridUser`, `GetUser` and
        // `GetUserUUI` are the pin's own, over the two services above. Only its
        // console registration is stubbed, for the reason
        // `FixtureUserManagement` records.
        var users = new FixtureUserManagement();
        users.Initialise(config);
        users.AddRegion(scene);
        users.RegionLoaded(scene);
        scene.SetModuleInterfaces();
        if (c.EmptySceneList)
        {
            // The scene keeps the interface the capture above took; the module's
            // own scene list empties, which is the branch `GetUser` reads.
            users.RemoveRegion(scene);
        }

        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Agent,
            "SendAgentAlertMessage" => Record(alerts, a[0]),
            "GetGroupPowers" => (UUID)a[0] == Group && c.ActorIsGroupMember ? c.Powers : 0ul,
            _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
            _ => throw Unexpected(m),
        });

        // The land: one parcel covering the region, keyed by the local id the
        // packet carries. The module gets the real fields `AddRegion` would
        // set — the scene, the region size and the cell-to-parcel map — so the
        // position-based lookup the handler runs is the pin's own.
        var landData = new LandData
        {
            OwnerID = c.ActorOwnsLand ? Agent : LandOwner,
            GroupID = c.LandHasGroup ? Group : UUID.Zero,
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
        // The parcel's own bitmap, which `LandObject.ContainsPoint` (399-409)
        // indexes by cell and the telehub arm of the chain (2673) reaches. The
        // two-argument constructor above does not allocate it — production's
        // parcel loader builds the four-argument one (LandManagementModule.cs
        // 1988 over LandObject.cs 357) and the loader fills its cells — so the
        // fixture allocates it and sets every cell, the one parcel covering the
        // region the `idList` above already names. Without it the telehub cases
        // throw a `NullReferenceException` out of `ContainsPoint` and the
        // recording names an oracle gap instead of the pin's answer.
        var bitmap = new bool[cellsX, cellsY];
        for (int x = 0; x < cellsX; x++)
            for (int y = 0; y < cellsY; y++)
                bitmap[x, y] = true;
        land.LandBitmap = bitmap;
        var landList = (Dictionary<int, ILandObject>)GetField(landModule, "m_landList");
        landList[ParcelLocalId] = land;
        scene.LandChannel = landModule;

        if (c.Telehub is not "none")
        {
            var hub = new SceneObjectGroup(Agent, c.Telehub == "here" ? OnParcel : Elsewhere,
                PrimitiveBaseShape.CreateBox());
            // The fixed uuid per fixture, so the recording names the same box
            // the input does and the replay compares strings.
            hub.UUID = Telehub;
            hub.RootPart.Name = "telehub";
            if (!scene.AddNewSceneObject(hub, false, false))
                throw new InvalidOperationException("the fixture telehub did not enter the graph");
            scene.RegionInfo.RegionSettings.TelehubObject = Telehub;
        }

        // `RegionLoaded` is what sets `m_Dialog` and captures the user
        // management module (184-190), so it runs after both are registered.
        landModule.RegionLoaded(scene);

        string thrown = null;
        try
        {
            landModule.ClientOnSetHome(client, 0,
                c.Position == "off" ? new Vector3(scene.RegionInfo.RegionSizeX + 44,
                    scene.RegionInfo.RegionSizeY + 44, 22) : OnParcel,
                LookAt, 0);
        }
        catch (Exception error)
        {
            thrown = error.GetType().Name;
        }

        return new { alerts, writes, thrown };
    }

    /// What the account service answers for the actor. "missing" is the
    /// stranger the locality read refuses; "nonlocal" is an account of another
    /// grid whose `LocalToGrid` the pin's fresh branch never reads; "hg-name" is
    /// the account whose last name the `GetUserUUI` HG branch (972-979) keys on.
    static UserAccount AccountFor(Case c) => c.Account switch
    {
        "resident" => new UserAccount
        {
            PrincipalID = Agent, FirstName = "Fixture", LastName = "User",
            LocalToGrid = true, UserLevel = c.UserLevel, DisplayName = "Fixture User",
        },
        "nonlocal" => new UserAccount
        {
            PrincipalID = Agent, FirstName = "Fixture", LastName = "User",
            LocalToGrid = false, UserLevel = c.UserLevel, DisplayName = "Fixture User",
        },
        "hg-name" => new UserAccount
        {
            PrincipalID = Agent, FirstName = "Fixture.User", LastName = "@other.example:8002",
            LocalToGrid = true, UserLevel = c.UserLevel, DisplayName = "Fixture.User@other.example",
        },
        "missing" => null,
        _ => throw new InvalidOperationException("unknown account: " + c.Account),
    };

    static object Record(List<string> alerts, object message)
    {
        alerts.Add((string)message);
        return null;
    }

    static float[] Vec(Vector3 v) => [v.X, v.Y, v.Z];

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