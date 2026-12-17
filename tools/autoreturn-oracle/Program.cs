// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Parcel autoreturn observations (P5.8b, Q707) from the pinned methods at
// Pin10 7dbaf74dd6:
//   SceneObjectGroup.ProcessBackup's autoreturn block (3246-3285; the block
//     is byte-identical at Pin9, 3186-3224)
//   the sitter loop inside it (3265-3275)
//   Scene.Backup's return drain and Scene.AddReturn's record (2171-2231,
//     2255-2275)
//
// Every case runs the real `Backup(false)` over a real scene graph: the
// subscribed groups' `ProcessBackup` through the pin's own `TriggerOnBackup`,
// the real land module's position-based lookup, the real sitter lists, and
// the real `AddReturn` record read out of the private dictionary the drain
// would spend — no `IMessageTransferModule` is registered, so the drain
// returns before it clears the entries (2186-2191) and the record stands for
// the instant messages the drain would send. The `DeRezObjects` the block
// calls is overridden to record the call instead of running it: the base
// would walk the inventory services the fixture registers none of, and the
// take path it runs is the take oracle's.
//
// The recording is canonical: the tags inside one `DeRezObjects` call are
// sorted and the calls sorted among themselves, and the return entries sorted
// by their agent key — the pin's delegate order is its invocation list's,
// which is the subscription order the fixture controls but not a shape any
// viewer reads.
//
// The row's closes are the threshold straddle and the eligibility arms, and
// the record's target — `OwnerID`, or `LastOwnerID` when the owner equals the
// group (3280) — is the target the Ferroan take path resolves for the Return
// action (`CreateItemForObject` 748-767, `take.rs`'s `plan_bundles`). The
// instant-message drain itself stays deferred as Q657 left it (P4.30 owns the
// region IM sender; docs/found/Q707.md).

using System.Globalization;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.AutoreturnOracle;

static class Program
{
    static readonly UUID Agent = new("00000000-0000-4000-8000-000000000001");
    static readonly UUID LandOwner = new("00000000-0000-4000-8000-000000000002");
    static readonly UUID Stranger = new("00000000-0000-4000-8000-000000000003");
    static readonly UUID Group = new("00000000-0000-4000-8000-000000000004");
    static readonly UUID OtherGroup = new("00000000-0000-4000-8000-000000000005");
    // One sitter identity per kind, so a case can seat more than one and each
    // presence answers its own `get_AgentId`.
    static readonly UUID SitterUser = new("00000000-0000-4000-8000-000000000006");
    static readonly UUID SitterNpc = new("00000000-0000-4000-8000-000000000007");
    static readonly UUID SitterDeleted = new("00000000-0000-4000-8000-000000000008");
    static readonly Vector3 OnParcel = new(32, 40, 22);
    const int ParcelLocalId = 1;

    /// One fixture box. `Owner`, `Group` and `LastOwner` are identity tags —
    /// "agent", "landOwner", "stranger", "group", "other" or "zero"; an absent
    /// `LastOwner` is the zero uuid the part constructor leaves.
    /// `AgeMinutes` moves `RootPart.Rezzed` back from `UtcNow` by the age —
    /// the straddle cases carry half minutes, a negative age puts the part in
    /// the future. `Temporary` sets the flag the block's third guard (3238)
    /// reads; `Attachment` is a worn box, which `AttachToBackup` refuses to
    /// subscribe (2360-2362); `OffParcel` sits beyond the region bounds where
    /// the land lookup answers null; `Sitter` seats a presence on the box —
    /// "user", "npc" or "deleted".
    record ObjectSpec(string Tag, string Owner, string Group = null, string LastOwner = null,
        double AgeMinutes = 0, bool Temporary = false, bool Attachment = false,
        bool OffParcel = false, string Sitter = null);

    /// One observation: the parcel's `OtherCleanTime` and identity, and the
    /// boxes on it. `LandHasGroup` deeds the parcel's `GroupID` to the group;
    /// without it the parcel carries the zero group.
    record Case(
        string Name,
        int OtherCleanTime = 30,
        string LandOwner = "landOwner",
        bool LandHasGroup = false,
        ObjectSpec[] Objects = null);

    static readonly Case[] Cases = [
        // The threshold straddle the row closes on: half a minute past the
        // OtherCleanTime leaves, half a minute before stays. The block
        // compares `(DateTime.UtcNow - RootPart.Rezzed).TotalMinutes >
        // OtherCleanTime` (3260-3261); the ages sit 30 seconds either side,
        // far outside the milliseconds the setup takes.
        new("just-after-threshold-leaves",
            Objects: [new("stranger", "stranger", AgeMinutes: 30.5)]),
        new("just-before-threshold-stays",
            Objects: [new("stranger", "stranger", AgeMinutes: 29.5)]),

        // The identity arms (3256-3258): the parcel owner's own box and the
        // box of the parcel's group stay however old; a stranger's box leaves,
        // both with a group of its own and with none.
        new("owner-match-stays", Objects: [new("own", "landOwner", AgeMinutes: 90)]),
        new("group-match-stays", LandHasGroup: true,
            Objects: [new("groupbox", "stranger", "group", AgeMinutes: 90)]),
        new("zero-parcel-group-escape-leaves",
            Objects: [new("stranger", "stranger", "zero", AgeMinutes: 90)]),
        new("box-group-on-zero-parcel-group-leaves",
            Objects: [new("stranger", "stranger", "other", AgeMinutes: 90)]),

        // `OtherCleanTime` 0 turns the block off (3253-3255). A negative one
        // compares as the pin's float comparison does: an age past it leaves,
        // and a future `Rezzed` — a negative age — stays, `TotalMinutes` being
        // negative and the bound negative too.
        new("clean-time-zero-stays", OtherCleanTime: 0,
            Objects: [new("stranger", "stranger", AgeMinutes: 90)]),
        new("negative-clean-time-past-age-leaves", OtherCleanTime: -5,
            Objects: [new("stranger", "stranger", AgeMinutes: 1)]),
        new("negative-clean-time-future-rezzed-stays", OtherCleanTime: -5,
            Objects: [new("stranger", "stranger", AgeMinutes: -10)]),

        // The sitter loop (3265-3275): a live user sitter keeps the group;
        // the NPC does not ("do not respect npcs", 3268) and neither does a
        // deleted presence's (`!sp.IsDeleted`, 3270).
        new("live-sitter-stays",
            Objects: [new("sitterbox", "stranger", Sitter: "user", AgeMinutes: 90)]),
        new("npc-sitter-leaves",
            Objects: [new("npcbox", "stranger", Sitter: "npc", AgeMinutes: 90)]),
        new("deleted-sitter-leaves",
            Objects: [new("deadbox", "stranger", Sitter: "deleted", AgeMinutes: 90)]),

        // The group-deeded box's return target is its last owner (3280's
        // ternary, `OwnerID.Equals(GroupID) ? LastOwnerID : OwnerID`); a
        // plain box's is its owner, which every leaving case above records.
        new("group-deeded-target-is-last-owner",
            Objects: [new("deeded", "group", "group", LastOwner: "agent", AgeMinutes: 90)]),

        // The guards ahead of the parcel read: `TemporaryOnRez` (3238) stays,
        // and an attachment never subscribes — `AttachToBackup` returns for it
        // (2360-2362), so the `!Backup` guard (3222-3230) keeps its
        // `ProcessBackup` out of the pass entirely.
        new("temporary-stays",
            Objects: [new("temp", "stranger", Temporary: true, AgeMinutes: 90)]),
        new("attachment-never-subscribed",
            Objects: [new("attach", "stranger", Attachment: true, AgeMinutes: 90)]),

        // The box over no land: `GetLandObject` answers null (3250-3255) and
        // the block leaves it.
        new("no-parcel-stays",
            Objects: [new("off", "stranger", OffParcel: true, AgeMinutes: 90)]),

        // Two boxes of one owner in one pass: both leave on their own call,
        // and the record merges into one entry — count 2, the first box's
        // name and position (AddReturn 2255-2275).
        new("two-boxes-one-owner-count-merges",
            Objects: [new("two1", "stranger", AgeMinutes: 90),
                      new("two2", "stranger", AgeMinutes: 90)]),

        // One pass over the mixed scene: the parcel owner's box, the sitter's
        // box and the temporary box stay; the stranger's aged box leaves.
        new("mixed-scene-one-pass",
            Objects: [
                new("own", "landOwner", AgeMinutes: 90),
                new("stranger", "stranger", AgeMinutes: 90),
                new("sitterbox", "stranger", Sitter: "user", AgeMinutes: 90),
                new("temp", "stranger", Temporary: true, AgeMinutes: 90),
            ]),
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: AutoreturnOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        Directory.SetCurrentDirectory(AppContext.BaseDirectory); // ScenePresenceAnimator loads data/avataranimations.xml.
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
                Console.Error.WriteLine($"autoreturn: missing fixture {path}");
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
                    Console.Error.WriteLine($"autoreturn: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"autoreturn: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"autoreturn: {rows.Length} cases {args[0]} passed");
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

    /// One `DeRezObjects` call the block made: whether it carried a client
    /// (never — the null-client route is the block's own, 3281-3282), the box
    /// tags the local ids name, the two uuids the block passes zero for, the
    /// action and the flag it passes false.
    record RecordedCall(
        bool ClientNull,
        string[] Tags,
        string GroupId,
        string Action,
        string DestinationId,
        bool AddToReturns);

    // The lightweight scene constructor provides a real graph and event
    // manager (the return oracle's). The DeRezObjects override records the
    // block's call instead of running it: the base would walk the inventory
    // services the fixture registers none of, and the take path it runs is
    // the take oracle's.
    sealed class FixtureScene(OpenSim.Framework.RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;

        /// The `DeRezObjects` calls, in call order.
        public List<RecordedCall> Calls { get; } = new();

        /// The fixture's local-id to tag map, so the calls name the boxes the
        /// input does.
        public Dictionary<uint, string> LocalTags { get; } = new();

        public override void DeRezObjects(
            IClientAPI remoteClient, List<uint> localIDs, UUID groupID, DeRezAction action,
            UUID destinationID, bool AddToReturns)
        {
            string[] tags = [.. localIDs
                .Select(id => LocalTags.TryGetValue(id, out var tag) ? tag : $"local-{id}")
                .OrderBy(tag => tag, StringComparer.Ordinal)];
            Calls.Add(new RecordedCall(
                remoteClient is null, tags, groupID.ToString(), action.ToString(),
                destinationID.ToString(), AddToReturns));
        }
    }

    static object Observe(Case c)
    {
        // An empty ini with the section the scene constructor and the land
        // module's Initialise read: every key takes its default, as the
        // return oracle's config carries only the permission keys its arms
        // need and this block reads none.
        var config = new IniConfigSource();
        config.AddConfig("Startup");
        var info = new OpenSim.Framework.RegionInfo { RegionName = "Fixture" };
        var scene = new FixtureScene(info, config);
        // The Backup pass reads this getter before the sweep (Scene.cs 2184)
        // and the persistence half of ProcessBackup would read through it;
        // the fixture registers a proxy that fails generation on any call,
        // and UseBackup off keeps the half from calling it. The autoreturn
        // block itself reads no UseBackup state.
        scene.RegisterModuleInterface<ISimulationDataService>(
            InputProxy.For<ISimulationDataService>((m, a) => throw Unexpected(m)));
        scene.UseBackup = false;
        // LoginsEnabled defaults false (SceneBase.cs 109, 124); the block's
        // gate (3246-3248) needs it, and the other two gates — not shutting
        // down, not loading prims — hold on a constructed scene.
        scene.LoginsEnabled = true;

        // The land: one parcel covering the region with the case's clean
        // time, keyed by the local id the fixture's cells carry. The module
        // gets the real fields `AddRegion` would set, so the position-based
        // lookup the block runs (3250-3251) is the pin's own.
        var landData = new LandData
        {
            OwnerID = Resolve(c.LandOwner),
            GroupID = c.LandHasGroup ? Group : UUID.Zero,
            LocalID = ParcelLocalId,
            Name = "Fixture",
            OtherCleanTime = c.OtherCleanTime,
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
            obj.RootPart.LastOwnerID = Resolve(spec.LastOwner);
            if (spec.Temporary)
                obj.RootPart.Flags |= PrimFlags.TemporaryOnRez;
            obj.IsAttachment = spec.Attachment;
            // attachToBackup true: the subscription is the block's own
            // `!Backup` guard's source, and AttachToBackup refuses an
            // attachment — the attachment case records the refusal's result.
            if (!scene.AddNewSceneObject(obj, true, false))
                throw new InvalidOperationException($"fixture object did not enter the graph: {spec.Tag}");
            scene.LocalTags[obj.RootPart.LocalId] = spec.Tag;
            // The age the block compares: `RootPart.Rezzed` back from now.
            // The part constructor stamped UtcNow (SceneObjectPart.cs 461);
            // the fixture moves it the way a restore or a session rez would
            // have left it.
            obj.RootPart.Rezzed = DateTime.UtcNow.AddMinutes(-spec.AgeMinutes);
            // The primsOverMe feed, as the return oracle's: nothing in the
            // autoreturn block reads the tally, and the crossing event the
            // add raised finds the module's table consistent.
            landModule.EventManagerOnParcelPrimCountAdd(obj);
            if (spec.Sitter is not null)
            {
                var presence = Seat(scene, spec.Sitter);
                // The sit the pin's loop reads: the group's sitting list,
                // written by the part's own `AddSittingAvatar` (5863-5881),
                // and `ParentID`, which `IsSatOnObject` computes (1019).
                var add = typeof(SceneObjectPart).GetMethod("AddSittingAvatar",
                    BindingFlags.Instance | BindingFlags.NonPublic);
                if (!(bool)add.Invoke(obj.RootPart, [presence]))
                    throw new InvalidOperationException("the sit did not record: " + spec.Tag);
                presence.ParentID = obj.RootPart.LocalId;
            }
        }

        // The pass the frame gate runs (Scene.cs 1880-1882): the periodic
        // backup. `Backup(false)` is the method itself, the autoreturn half
        // and the drain inside it.
        scene.Backup(false);

        var derez = scene.Calls
            .OrderBy(call => string.Join(",", call.Tags), StringComparer.Ordinal)
            .ToArray();
        return new { derez, returns = ReadReturns(scene) };
    }

    /// One sitter presence of the case's kind — the reflection registration
    /// is the return oracle's, and the kind answers the pin's own sitter-loop
    /// terms: the user sits live, the NPC answers `IsNPC` (ScenePresence.cs
    /// 137, "do not respect npcs"), the deleted one carries the flag the
    /// loop's `!sp.IsDeleted` reads (EntityBase.cs 90, whose setter is
    /// protected internal).
    static ScenePresence Seat(FixtureScene scene, string kind)
    {
        UUID agent = kind switch
        {
            "user" => SitterUser,
            "npc" => SitterNpc,
            "deleted" => SitterDeleted,
            _ => throw new InvalidOperationException("unknown sitter kind: " + kind),
        };
        // The presence constructor reads the account service (ScenePresence.cs
        // 1208); the proxy answers the sitter's own uuid with the null account
        // a real service answers for an unknown one — the ctor's else branch,
        // and the autoreturn block reads no user flags — and fails generation
        // on any other call.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>(
            (m, a) => m == "GetUserAccount" && (UUID)a[1] == agent ? null : throw Unexpected(m)));
        var presenceType = kind == "npc" ? PresenceType.Npc : PresenceType.User;
        ScenePresence presence = null;
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => agent,
            "get_SceneAgent" => presence,
            "IsGroupMember" => false,
            "GetGroupPowers" => 0ul,
            "get_FirstName" => "Fixture", "get_LastName" => "Sitter",
            "get_StartPos" => OnParcel, "get_StartFar" => 128f,
            "RefreshGroupMembership" => null,
            _ when m.StartsWith("add_", StringComparison.Ordinal) => null,
            _ => throw Unexpected(m)
        });
        var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence",
            BindingFlags.Instance | BindingFlags.NonPublic);
        presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), presenceType]);
        if (kind == "deleted")
        {
            var isDeleted = typeof(EntityBase).GetProperty("IsDeleted");
            isDeleted.GetSetMethod(true).Invoke(presence, [true]);
        }
        return presence;
    }

    /// The `AddReturn` record the block leaves (Scene.cs 2255-2275), read
    /// from the private dictionary the drain would spend: the module-less
    /// drain returns before it clears the entries (2186-2191), so what stands
    /// here is what the instant messages would carry. Entries merge by the
    /// agent — `count` the boxes, `objectName` and `location` the first.
    static object[] ReadReturns(FixtureScene scene)
    {
        var returns = (Dictionary<UUID, ReturnInfo>)GetField(scene, "m_returns");
        return returns
            .Select(entry => new
            {
                agent = entry.Key.ToString(),
                entry.Value.count,
                objectName = entry.Value.objectName,
                location = LocationText(entry.Value.location),
                entry.Value.reason,
            })
            .OrderBy(entry => entry.agent, StringComparer.Ordinal)
            .ToArray();
    }

    static string LocationText(Vector3 location) => string.Join(", ",
        [
            location.X.ToString("R", CultureInfo.InvariantCulture),
            location.Y.ToString("R", CultureInfo.InvariantCulture),
            location.Z.ToString("R", CultureInfo.InvariantCulture),
        ]);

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
        "stranger" => new("00000000-0000-4000-8000-000000000051"),
        "own" => new("00000000-0000-4000-8000-000000000052"),
        "groupbox" => new("00000000-0000-4000-8000-000000000053"),
        "deeded" => new("00000000-0000-4000-8000-000000000054"),
        "sitterbox" => new("00000000-0000-4000-8000-000000000055"),
        "npcbox" => new("00000000-0000-4000-8000-000000000056"),
        "deadbox" => new("00000000-0000-4000-8000-000000000057"),
        "temp" => new("00000000-0000-4000-8000-000000000058"),
        "attach" => new("00000000-0000-4000-8000-000000000059"),
        "off" => new("00000000-0000-4000-8000-00000000005A"),
        "two1" => new("00000000-0000-4000-8000-00000000005B"),
        "two2" => new("00000000-0000-4000-8000-00000000005C"),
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
        // The field may live on a base type — `m_returns` is `Scene`'s, and
        // `GetField` does not walk the hierarchy on its own.
        for (var type = target.GetType(); type is not null; type = type.BaseType)
        {
            var field = type.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic);
            if (field is not null)
                return field.GetValue(target);
        }
        throw new InvalidOperationException($"{target.GetType().Name} has no field {name}");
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