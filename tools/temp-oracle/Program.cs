// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Temporary-object end observations (P2.8k, Q849) from the pinned methods at
// Pin10 7dbaf74dd6:
//   Scene.CleanTempObjects (Scene.cs 6010-6030), the sweep itself, and its four
//     terms: not deleted, `PrimFlags.TemporaryOnRez` on the root,
//     `GetSittingAvatarsCount() == 0` and `RootPart.Expires <= DateTime.UtcNow`
//   the delete it runs — the two-arg `DeleteSceneObject` overload (2923-2926)
//     forwarding with `removeScripts: true` into the three-arg body
//     (2934-2983), `UnlinkSceneObject` (2992-3015) and
//     `SceneObjectGroup.DeleteGroupFromScene` (3014-3052), whose immediate
//     `SendKillObject` and delayed `SendEntityUpdate(…, PrimUpdateFlags.Kill)`
//     are what every open client is sent
//   the deadline figures — `SceneObjectPart.m_expires` (562) with no
//     initialiser, `Expires` (840-845), `ResetExpire` (2153-2156) as
//     `DateTime.UtcNow + new TimeSpan(600000000)`, `AddFlag` (2158-2170) and
//     `RemFlag` (3207-3210)
//   the sitting figure — `SceneObjectGroup.GetSittingAvatarsCount`
//     (6777-6781) over `SceneObjectPart`'s `AddSittingAvatar`/
//     `RemoveSittingAvatar` mirrors (5863-5882, 5892-5914)
//
// Every case runs the real `CleanTempObjects()` over a real scene graph, so a
// deletion is the pin's own end to end: the graph removal, the storage delete
// the fixture's `ISimulationDataService` proxy holds, the `IsDeleted` mark and
// the two kill packets are all the pin's code. Nothing is overridden and no
// method is stubbed. The fixture registers the two service interfaces the path
// reaches for — `ISimulationDataService`, whose getter throws when no module
// answers (Scene.cs 560-576), and `IUserAccountService`, which the presence
// constructor reads (ScenePresence.cs 1208) — and fails generation on any other
// call, so a stray query shows in the recording instead of passing.
//
// The recording is canonical: no timestamp appears anywhere. A deadline is
// recorded as `expired`, the comparison the sweep itself makes, and the
// `ResetExpire` span as a bounded boolean, because both figures move with the
// clock. The boxes inside one sweep are sorted by tag, the removed storage
// entries by uuid and the kill packets by agent, kind and tag.
//
// The two figures the Rust port diverges on and docs/found/Q849.md records are
// cases of their own: `npc-sitter-stays`, where the parcel autoreturn block
// drops an NPC sitter (SceneObjectGroup.cs 3268) and this sweep keeps it, and
// `rem-flag-leaves-the-stale-expiry` with `rem-then-add-flag-restamps`, which
// between them show `RemFlag` writing nothing to `m_expires` and `AddFlag`
// re-stamping it — the reason Ferroan's deadline write is an unconditional
// insert and not an `entry` that keeps the first value.

using System.Reflection;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.TempObjectsOracle;

static class Program
{
    static readonly UUID Owner = new("00000000-0000-4000-8000-000000000001");
    // One identity per presence kind, so a case can seat a watcher and a sitter
    // and each kill packet names the presence it came from.
    static readonly UUID Watcher = new("00000000-0000-4000-8000-000000000002");
    static readonly UUID SitterUser = new("00000000-0000-4000-8000-000000000003");
    static readonly UUID SitterNpc = new("00000000-0000-4000-8000-000000000004");
    static readonly UUID[] Agents = [Watcher, SitterUser, SitterNpc];
    static readonly Vector3 Position = new(32, 40, 25);

    /// One fixture box. `Temporary` turns the bit on through the part's own
    /// `AddFlag`, the route a rez takes, and stamps the deadline with it;
    /// `ExpiresMinutes` then moves `m_expires` from `UtcNow` by the offset the
    /// case names — a negative one is past, and an absent one leaves whatever
    /// the part holds: the stamp `AddFlag` wrote, or `DateTime.MinValue` for a
    /// part nobody ever stamped (562 has no initialiser). `Sitter` seats a
    /// presence on the box through the part's own `AddSittingAvatar` and is
    /// "user" or "npc".
    record ObjectSpec(string Tag, bool Temporary = false, double? ExpiresMinutes = null,
        string Sitter = null);

    /// One observation. `Before` runs once, ahead of the first sweep, and
    /// `Between` before each sweep after it — "rem" takes the bit off,
    /// "rem-then-add" takes it off and puts it back, "stand" lifts the case's
    /// sitter. `Sweeps` is how many passes run.
    record Case(string Name, ObjectSpec[] Objects = null, string Before = null,
        string Between = null, int Sweeps = 1);

    static readonly Case[] Cases = [
        // The sweep's own four terms, one at a time. The two straddles sit a
        // minute either side of the deadline, far outside the milliseconds the
        // setup takes, so neither depends on the clock between the fixture and
        // the pass.
        new("expired-unseated-deletes",
            Objects: [new("expired", Temporary: true, ExpiresMinutes: -1)]),
        new("fresh-stays",
            Objects: [new("fresh", Temporary: true, ExpiresMinutes: 1)]),

        // The deadline `AddFlag` stamps: `ResetExpire` adds
        // `new TimeSpan(600000000)` — exactly 60 s — to `DateTime.UtcNow`, so
        // the box is a minute from death when it is born and the sweep leaves
        // it. `stamped` is the span itself, bounded by the two `UtcNow` reads
        // either side of the call, which is the only way to record a figure
        // that moves with the clock.
        new("add-flag-stamps-a-minute",
            Objects: [new("stamped", Temporary: true)]),

        // The sitting term (6024). A live user sitter keeps the box, and so
        // does an NPC: `GetSittingAvatarsCount` reads `m_sittingAvatars`,
        // which `ScenePresence` feeds for every presence kind, and the sweep
        // compares the count and not a parcel rule. The autoreturn block next
        // door drops the NPC on purpose ("do not respect npcs", 3268); this one
        // does not, and that difference is the figure the Rust port had to
        // choose between.
        new("user-sitter-stays",
            Objects: [new("sitterbox", Temporary: true, ExpiresMinutes: -1, Sitter: "user")]),
        new("npc-sitter-stays",
            Objects: [new("npcbox", Temporary: true, ExpiresMinutes: -1, Sitter: "npc")]),

        // The sitting figure is read per pass, so a box an avatar stands off
        // dies on the next due sweep and not on the one that refused it.
        new("sitter-stands-then-goes",
            Objects: [new("sitterbox", Temporary: true, ExpiresMinutes: -1, Sitter: "user")],
            Between: "stand", Sweeps: 2),

        // A box with no bit is never a candidate's answer, however far past its
        // deadline it is. This one is also unstamped, so its `m_expires` is
        // still `DateTime.MinValue` and `expired` reads true: the bit term is
        // what keeps it, not the clock.
        new("permanent-stays-with-unstamped-expiry",
            Objects: [new("plain")]),

        // `RemFlag` (3207-3210) masks the bit and writes nothing else, so a box
        // whose flag was taken off keeps the deadline it had — past, and still
        // there. The sweep refuses it on the bit term alone.
        new("rem-flag-leaves-the-stale-expiry",
            Objects: [new("offbox", Temporary: true, ExpiresMinutes: -1)], Before: "rem"),

        // …and `AddFlag` (2158-2170) tests the bit itself before it stamps, so
        // taking the flag off and putting it back on inside one pass starts a
        // fresh minute rather than leaving the stale one standing. This is the
        // figure Ferroan's deadline write reproduces with an unconditional
        // insert; an `entry` that keeps the first value would leave this box
        // expired the moment the bit went back on.
        new("rem-then-add-flag-restamps",
            Objects: [new("offbox", Temporary: true, ExpiresMinutes: -1)], Before: "rem-then-add"),

        // One pass over a mixed scene: the permanent box, the fresh box and the
        // seated box stay and the expired unseated one goes, with the two kill
        // packets the watching presence is sent for it.
        new("mixed-scene-one-pass",
            Objects: [
                new("plain", ExpiresMinutes: -1),
                new("fresh", Temporary: true, ExpiresMinutes: 1),
                new("sitterbox", Temporary: true, ExpiresMinutes: -1, Sitter: "user"),
                new("expired", Temporary: true, ExpiresMinutes: -1),
            ]),
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: TempObjectsOracle generate|verify <directory> --revision <40 hex>");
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
                Console.Error.WriteLine($"temp-objects: missing fixture {path}");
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
                    Console.Error.WriteLine($"temp-objects: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"temp-objects: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"temp-objects: {rows.Length} cases {args[0]} passed");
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

    /// One box's setup fact: whether `AddFlag` stamped a minute on it.
    record Deadline(string Tag, bool SixtySeconds);

    /// One kill packet a presence was sent during one sweep: the presence's
    /// kind, whether it was the immediate `SendKillObject` or the delayed
    /// `SendEntityUpdate`, and the box and detail it names.
    record KillCall(string Agent, string Kind, string Tag, string Detail);

    static object Observe(Case c)
    {
        // An empty ini with the section the scene constructor reads: every key
        // takes its default. `UpdateTempCleaningEveryNSeconds` is not among
        // them — the sweep is called directly here, and the frame gate's caller
        // is not part of what this recording witnesses. The period that key
        // sets is a frame count although its name says seconds (Scene.cs 1159
        // against 1857), which docs/found/Q849.md records.
        var config = new IniConfigSource();
        config.AddConfig("Startup");
        var info = new OpenSim.Framework.RegionInfo { RegionName = "Fixture" };
        var scene = new FixtureScene(info, config);

        var removed = new List<string>();
        // The storage delete `UnlinkSceneObject` runs (3005), recorded by the
        // uuid and the region it names. It is the only service the delete path
        // reaches for; everything else in it is null-guarded.
        scene.RegisterModuleInterface<ISimulationDataService>(InputProxy.For<ISimulationDataService>(
            (method, args) =>
            {
                if (method != "RemoveObject")
                    throw Unexpected(method);
                removed.Add($"{(UUID)args[0]}|{(UUID)args[1]}");
                return null;
            }));
        // The account service the presence constructor reads (ScenePresence.cs
        // 1208). Every fixture presence answers with the null account a real
        // service answers for an unknown one — the constructor's else branch —
        // and generation fails on any other call.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>(
            (method, args) => method == "GetUserAccount" && Agents.Contains((UUID)args[1])
                ? null
                : throw Unexpected(method)));
        // The Backup pass is not part of this row, and `DetachFromBackup`
        // tolerates a group that never subscribed (4786-4791).
        scene.UseBackup = false;

        var deadlines = new List<Deadline>();
        var boxes = new List<(string Tag, SceneObjectGroup Group)>();
        var kills = new List<KillCall>();
        SceneObjectPart sitterPart = null;
        ScenePresence sitterPresence = null;

        foreach (var spec in c.Objects ?? [])
        {
            var group = new SceneObjectGroup(Owner, Position, PrimitiveBaseShape.CreateBox());
            // The fixed uuid per tag, so the recording names the same boxes the
            // input does; the group's setter re-keys the part table, the root
            // part's would not.
            group.UUID = BoxUuid(spec.Tag);
            group.RootPart.Name = spec.Tag;
            if (spec.Temporary)
            {
                // The route a rez takes (AddFlag 2158-2170), and the stamp it
                // writes is measured here rather than assumed: the two reads
                // either side of the call bound every instant `ResetExpire`
                // could have read the clock at.
                var before = DateTime.UtcNow;
                group.RootPart.AddFlag(PrimFlags.TemporaryOnRez);
                var after = DateTime.UtcNow;
                deadlines.Add(new Deadline(spec.Tag,
                    group.RootPart.Expires >= before.AddSeconds(59)
                    && group.RootPart.Expires <= after.AddSeconds(61)));
            }
            if (spec.ExpiresMinutes is { } minutes)
                group.RootPart.Expires = DateTime.UtcNow.AddMinutes(minutes);
            if (!scene.AddNewSceneObject(group, false))
                throw new InvalidOperationException($"fixture object did not enter the graph: {spec.Tag}");
            scene.LocalTags[group.RootPart.LocalId] = spec.Tag;
            boxes.Add((spec.Tag, group));
            if (spec.Sitter is not null)
            {
                var presence = Seat(scene, spec.Sitter, kills);
                // The sit the sweep's count reads: the group's own list,
                // written by the part's `AddSittingAvatar` (5863-5882) for
                // every presence kind, sit target or none.
                var add = typeof(SceneObjectPart).GetMethod("AddSittingAvatar",
                    BindingFlags.Instance | BindingFlags.NonPublic);
                if (!(bool)add.Invoke(group.RootPart, [presence]))
                    throw new InvalidOperationException("the sit did not record: " + spec.Tag);
                presence.ParentID = group.RootPart.LocalId;
                sitterPart = group.RootPart;
                sitterPresence = presence;
            }
        }

        // A client that sits on nothing and watches: `DeleteGroupFromScene`
        // walks every presence, root agent and child alike (3025-3051), so this
        // is where the two kills a delete sends are read.
        Seat(scene, "watcher", kills);

        var sweeps = new List<object>();
        for (int pass = 0; pass < Math.Max(1, c.Sweeps); pass++)
        {
            Act(scene, pass == 0 ? c.Before : c.Between, boxes, sitterPart, sitterPresence);

            kills.Clear();
            removed.Clear();
            scene.CleanTempObjects();
            var now = DateTime.UtcNow;
            var live = new HashSet<uint>(scene.GetEntities()
                .OfType<SceneObjectGroup>()
                .Select(group => group.RootPart.LocalId));
            sweeps.Add(new
            {
                boxes = boxes
                    .OrderBy(box => box.Tag, StringComparer.Ordinal)
                    .Select(box => new
                    {
                        tag = box.Tag,
                        inScene = live.Contains(box.Group.RootPart.LocalId),
                        deleted = box.Group.IsDeleted,
                        temporary = (box.Group.RootPart.Flags & PrimFlags.TemporaryOnRez) != 0,
                        expired = box.Group.RootPart.Expires <= now,
                        sitting = box.Group.GetSittingAvatarsCount(),
                    })
                    .ToArray(),
                removed = removed.OrderBy(entry => entry, StringComparer.Ordinal).ToArray(),
                kills = kills
                    .OrderBy(kill => kill.Agent, StringComparer.Ordinal)
                    .ThenBy(kill => kill.Kind, StringComparer.Ordinal)
                    .ThenBy(kill => kill.Tag, StringComparer.Ordinal)
                    .ThenBy(kill => kill.Detail, StringComparer.Ordinal)
                    .ToArray(),
            });
        }

        return new
        {
            deadlines = deadlines.OrderBy(deadline => deadline.Tag, StringComparer.Ordinal).ToArray(),
            sweeps = sweeps.ToArray(),
        };
    }

    /// One named action, ahead of the first sweep or between two.
    static void Act(FixtureScene scene, string action, List<(string Tag, SceneObjectGroup Group)> boxes,
        SceneObjectPart sitterPart, ScenePresence sitterPresence)
    {
        switch (action)
        {
            case null:
                return;
            case "rem":
                Only(boxes).RootPart.RemFlag(PrimFlags.TemporaryOnRez);
                return;
            case "rem-then-add":
                Only(boxes).RootPart.RemFlag(PrimFlags.TemporaryOnRez);
                Only(boxes).RootPart.AddFlag(PrimFlags.TemporaryOnRez);
                return;
            case "stand":
                if (sitterPart is null || sitterPresence is null)
                    throw new InvalidOperationException("the case names no sitter to stand");
                var remove = typeof(SceneObjectPart).GetMethod("RemoveSittingAvatar",
                    BindingFlags.Instance | BindingFlags.NonPublic);
                if (!(bool)remove.Invoke(sitterPart, [sitterPresence]))
                    throw new InvalidOperationException("the stand did not record");
                // The stand the sweep's count reads: `ParentID` is the local id
                // of the part sat on and 0 is standing (ScenePresence.cs 1006,
                // 1019), so this is the pin's own clearing (1458, 3358).
                sitterPresence.ParentID = 0;
                return;
            default:
                throw new InvalidOperationException("unknown action: " + action);
        }
    }

    static SceneObjectGroup Only(List<(string Tag, SceneObjectGroup Group)> boxes) =>
        boxes.Count == 1 ? boxes[0].Group
            : throw new InvalidOperationException(
                "the action names one box and the case holds " + boxes.Count);

    /// One presence of the case's kind. The reflection registration is the
    /// autoreturn oracle's; the kill recording is added here, because
    /// `SendKillObject` and `SendEntityUpdate` are what `DeleteGroupFromScene`
    /// sends (SceneObjectGroup.cs 3044 and 3046) and nothing else in the fixture
    /// reads a client.
    static ScenePresence Seat(FixtureScene scene, string kind, List<KillCall> kills)
    {
        UUID agent = kind switch
        {
            "watcher" => Watcher,
            "user" => SitterUser,
            "npc" => SitterNpc,
            _ => throw new InvalidOperationException("unknown presence kind: " + kind),
        };
        var presenceType = kind == "npc" ? PresenceType.Npc : PresenceType.User;
        ScenePresence presence = null;
        var client = InputProxy.For<IClientAPI>((method, args) =>
        {
            switch (method)
            {
                case "get_AgentId":
                    return agent;
                case "get_SceneAgent":
                    return presence;
                case "IsGroupMember":
                    return false;
                case "GetGroupPowers":
                    return 0ul;
                case "get_FirstName":
                    return "Fixture";
                case "get_LastName":
                    return kind == "watcher" ? "Watcher" : "Sitter";
                case "get_StartPos":
                    return Position;
                case "get_StartFar":
                    return 128f;
                case "RefreshGroupMembership":
                    return null;
                case "SendKillObject":
                    var ids = (List<uint>)args[0];
                    kills.Add(new KillCall(kind, "immediate",
                        ids.Count == 0 ? "none" : TagOfId(scene, ids[0]),
                        string.Join(",", ids.Select(id => id.ToString()))));
                    return null;
                case "SendEntityUpdate":
                    kills.Add(new KillCall(kind, "delayed", TagOfEntity(scene, args[0]),
                        ((PrimUpdateFlags)args[1]).ToString()));
                    return null;
                default:
                    // The presence constructor and its update schedule reach
                    // for the usual add_* event hooks; anything else fails
                    // generation.
                    return method.StartsWith("add_", StringComparison.Ordinal)
                        ? null
                        : throw Unexpected(method);
            }
        });
        var add = typeof(SceneGraph).GetMethod("CreateAndAddChildScenePresence",
            BindingFlags.Instance | BindingFlags.NonPublic);
        presence = (ScenePresence)add.Invoke(scene.SceneGraph, [client, new AvatarAppearance(), presenceType]);
        return presence;
    }

    static string TagOfEntity(FixtureScene scene, object entity) => entity is SceneObjectPart part
        ? TagOfId(scene, part.LocalId)
        : entity?.GetType().Name ?? "null";

    static string TagOfId(FixtureScene scene, uint localId) =>
        scene.LocalTags.TryGetValue(localId, out var tag) ? tag : $"local-{localId}";

    /// A fixed uuid per box tag, the last two digits the tag's place in the
    /// fixture's own numbering. An unknown tag fails generation: every box a
    /// case names must be one the recording can name back.
    static UUID BoxUuid(string tag) => tag switch
    {
        "expired" => new("00000000-0000-4000-8000-000000000061"),
        "fresh" => new("00000000-0000-4000-8000-000000000062"),
        "stamped" => new("00000000-0000-4000-8000-000000000063"),
        "sitterbox" => new("00000000-0000-4000-8000-000000000064"),
        "npcbox" => new("00000000-0000-4000-8000-000000000065"),
        "plain" => new("00000000-0000-4000-8000-000000000066"),
        "offbox" => new("00000000-0000-4000-8000-000000000067"),
        _ => throw new InvalidOperationException("unknown box tag: " + tag),
    };

    static Exception Unexpected(string method) => new InvalidOperationException("unexpected fixture input: " + method);
}

// Only the two services the delete path reaches for are supplied. Unknown calls
// fail generation.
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

/// The lightweight scene constructor provides a real graph and event manager
/// (the autoreturn and return oracles'). Nothing here overrides a method the
/// sweep runs: the point of the recording is that the deletion is the pin's own.
sealed class FixtureScene(OpenSim.Framework.RegionInfo info, IConfigSource config) : Scene(info)
{
    protected override IConfigSource GetConfig() => config;

    /// The fixture's local-id to tag map, so the recording names the boxes the
    /// input does.
    public Dictionary<uint, string> LocalTags { get; } = new();
}