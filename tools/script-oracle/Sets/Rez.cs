// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// script-rez.txt: Q450d (P4.G6.4d), the script-rez production flow. Five
// runs of one scene that can rez, each its own harness:
//
// - rez: a full-permission object item, the scene's own bypass answer (true
//   with no handler, Scene.Permissions.cs 222-234). `Scene.RezObject` rezzes
//   the object, the item stays, and the recording holds the group the pin left
//   in the scene: its name, pose, owner, group, last owner, rezzer, the five
//   permission masks, the edge rule and its script items, beside the lines the
//   calling script said and the groups the scene gained.
// - nocopy: the same item with no Copy bit and `OnBypassPermissions` answered
//   false. `Scene.RezObject` 3364-3368 takes the item out of the source prim
//   before it places anything, so the recording shows the item gone and the
//   object rezzed.
// - edge: the same call with `Scene.ScriptRezzedObjectsDieAtEdge` on, the gate
//   `Scene.RezObject` 3446-3449 tests. The recording holds the group's
//   `DieAtVoidEdge` set and the part's stored `DIE_AT_EDGE` still clear, the
//   two flags `GetDieAtEdge` reads beside each other.
// - missing: a name the prim's inventory does not hold. `RezChecked` 6472-6477
//   shouts the not-found text and sleeps; the recording holds the shout and
//   nothing rezzed.
// - noasset: the same item under the same name, but naming an asset id the
//   service holds nothing under. `GetRezReadySceneObjects` 1241-1254 reads the
//   asset before anything else and answers false, `Scene.RezObject` 3354-3355
//   returns null, and `RezChecked` 6490-6495 shouts the one text of the six that
//   quotes a position — so the recording holds the pin's own `(int)Math.Round`
//   of each coordinate and its bare comma between them. It also holds the absence
//   of the three questions: `CanRezObject`, `BypassPermissions` and
//   `PropagatePermissions` are all asked after that read, so `noasset` asks none.
//
// The scene that can rez is the first deliverable of the row, and the reason
// this set exists is that the harness scene already answers it. Every path that
// rezzes an item reads `Scene.AssetService`, and that property throws when no
// module answers `IAssetService` (Scene.cs 609-623, the throw at 619) — but
// `SceneHelpers` starts a `LocalAssetServicesConnector` for every scene it sets
// up (SceneHelpers.cs 86, 214-236), registers it as a region module (179), and
// the connector is itself an `IAssetService` (LocalAssetServiceConnector.cs 40)
// that registers the interface on the scene in `AddRegion` (111). What was
// missing was never the service but the stored asset: with nothing stored,
// `Get` answers null and `GetRezReadySceneObjects` returns false at 1243-1254.
// `TaskInventoryHelpers.AddSceneObject` stores one and adds the task item
// (TaskInventoryHelpers.cs 169-198), and the pin's own
// `RezObjectWithParamsKeyTests.WithChild` does exactly that
// (RezObjectWithParamsKeyTests.cs 29-34).
//
// Two of the pin's observables are not on this harness and are recorded as
// seams instead. `Scene.RezObject` ends with
// `ScheduleGroupForUpdate(PrimUpdateFlags.FullUpdatewithAnimMatOvr)`, which
// returns without scheduling while the scene has no clients
// (SceneObjectGroup.cs 4096-4101), and the harness adds none; Ferroan's
// viewer-facing half is the stored update its round trip asserts. The
// `ScriptSleep(100)` the call leaves (6476, 6496) is not counted by the
// harness's sleep counter, which counts reset throttles only
// (SchedulerHarness.cs `ResetSleepCount`); Ferroan's answer carries it and the
// scene's own tests assert it.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ScriptRezSet : RecordingSet
    {
        public override string Name => "script-rez";

        public override string Record(string revision, bool yengine)
        {
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            AppendScriptRez(sb, yengine, "rez", RezSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true);
            AppendScriptRez(sb, yengine, "nocopy", RezSource, fullPerm: false, bypass: false, voidEdge: false, storeAsset: true);
            AppendScriptRez(sb, yengine, "edge", RezSource, fullPerm: true, bypass: true, voidEdge: true, storeAsset: true);
            AppendScriptRez(sb, yengine, "missing", MissingSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true);
            // The same script and the same item name as `rez`: only the asset id
            // the item names changes, so the run reaches the rez and fails there.
            AppendScriptRez(sb, yengine, "noasset", RezSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: false);
            return sb.ToString();
        }

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("script-rez.lsl", RezSource),
                ("script-rez-missing.lsl", MissingSource),
            };
    }

    // The object item the four runs that call the helper store, by name and id.
    // The asset id is the helper's own (`TestHelpers.ParseTail(0x10)`,
    // TaskInventoryHelpers.cs 204), fixed because each run stores one item in one
    // harness.
    private const string ItemName = "box";
    private static readonly UUID RezItemId = new("00000000-0000-0000-0000-000000004501");

    // The `noasset` run replaces the item's asset id with one nothing was stored
    // under, so its asset read answers null.
    private static readonly UUID UnstoredAssetId = new("00000000-0000-0000-0000-000000004502");

    /// <summary>
    /// One run of a script rez. <paramref name="fullPerm"/> gives the stored item
    /// the Copy, Modify and Transfer bits; <paramref name="bypass"/> is the
    /// scene's `Permissions.BypassPermissions()` answer, subscribed here so the
    /// recording can say which one ran. The object is placed where the calling
    /// script asks, inside the 10 m rule of `RezChecked` 6466-6469.
    /// <paramref name="storeAsset"/> false leaves the item naming an asset the
    /// service holds nothing under, which is the `noasset` run.
    /// </summary>
    private static void AppendScriptRez(
        StringBuilder sb,
        bool yengine,
        string section,
        string source,
        bool fullPerm,
        bool bypass,
        bool voidEdge,
        bool storeAsset)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        // `Scene.ScriptRezzedObjectsDieAtEdge` (Scene.cs 269), read from
        // `[EntityTransfer]` with a false default (1172) and false in the
        // shipped ini, is the gate `Scene.RezObject` 3446-3449 tests before it
        // sets the group's void-edge flag. The `edge` section turns it on, so
        // the recording holds both sides of that gate.
        h.Scene.ScriptRezzedObjectsDieAtEdge = voidEdge;

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        var item = TaskInventoryHelpers.AddSceneObject(h.Scene.AssetService, part, ItemName, RezItemId, Owner);
        // The helper leaves every permission field at the pin's full mask
        // (`TaskInventoryItem.cs` 118-122, the constant at 40), so each section
        // states what the item carries rather than inheriting it. The second is
        // the same mask with Copy clear, which is the no-copy test
        // `Scene.Inventory.cs` 3366 reads and the one that takes the item out of
        // the prim at 3364-3368.
        const uint Full = 0x7FFF_FFFF;
        item.CurrentPermissions =
            fullPerm ? Full : Full & ~(uint)OpenSim.Framework.PermissionMask.Copy;
        if (!storeAsset)
        {
            // The item keeps the helper's own type, name and permissions and
            // names an asset id nothing was stored under, so
            // `GetRezReadySceneObjects` reads it at 1241 and answers null at
            // 1243-1254 and the rez fails there. The asset the helper did store
            // stays in the harness's local service, named by no item.
            item.AssetID = UnstoredAssetId;
        }
        part.Inventory.UpdateInventoryItem(item);
        // Read before the pump: `GetRezReadySceneObjects` writes the item's own
        // owner fields, so the values the section states are the ones the call
        // started from.
        string carried = item.CurrentPermissions + " " + item.NextPermissions + " "
            + item.EveryonePermissions + " " + item.GroupPermissions + " " + item.Flags;

        // The three answers the scene gives the rez, observed rather than read:
        // `Scene.RezObject` asks `Permissions.CanRezObject` at 3361 and
        // `Permissions.BypassPermissions` at 3364, and
        // `GetRezReadySceneObjects` asks `Permissions.PropagatePermissions` at
        // 1289. Each returns true with no handler subscribed
        // (Scene.Permissions.cs 222-248, 251-262).
        var asked = new List<string>();
        h.Scene.Permissions.OnRezObject += (count, owner, position) =>
        {
            asked.Add("canrez " + count.ToString(CultureInfo.InvariantCulture) + " " + owner
                      + " " + Num(position.X) + " " + Num(position.Y) + " " + Num(position.Z));
            return true;
        };
        h.Scene.Permissions.OnBypassPermissions += () =>
        {
            asked.Add("bypass " + bypass.ToString(CultureInfo.InvariantCulture).ToLowerInvariant());
            return bypass;
        };
        h.Scene.Permissions.OnPropagatePermissions += () =>
        {
            asked.Add("propagate true");
            return true;
        };

        UUID rezItem = h.RezScriptInto(part, source);
        var before = new HashSet<UUID>(h.Scene.GetSceneObjectGroups().Select(g => g.UUID));
        var tap = new EventTap(h, rezItem);
        // The group pump is the lane-safe one: `object_rez` reaches the scheduler
        // from a thread pool work item per prim (PhloxEngine.PostObjectEvent), and
        // a pass that ran it before the tap wrapped its Completed would stop the
        // run at CheckRunning.
        if (!tap.PumpGroupUntil(new[] { tap }, () => h.SaidOn.Count >= 2 && h.RunStateOf(rezItem) == "Waiting", Cap))
            throw new InvalidOperationException("the " + section + " rez script did not finish: " + h.Diagnose(rezItem));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(rezItem) != "Waiting")
            throw new InvalidOperationException("the " + section + " rez script is " + h.RunStateOf(rezItem));

        var added = h.Scene.GetSceneObjectGroups().Where(g => !before.Contains(g.UUID)).ToArray();

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "item " + carried);
        foreach (string line in asked)
            Line(sb, line);
        Line(sb, "added " + added.Length.ToString(CultureInfo.InvariantCulture));
        foreach (SceneObjectGroup sog in added)
            AppendRezzed(sb, sog);
        Line(sb, "source items " + part.Inventory.GetInventoryItems().Count + " "
                 + string.Join(" ", part.Inventory.GetInventoryItems().Select(i => Hex(Encoding.UTF8.GetBytes(i.Name)))));
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// What the pin left in the scene for one rezzed group: the fields
    /// `Scene.RezObject` 3400-3477 and `GetRezReadySceneObjects` 1265-1322 write,
    /// and that survive `ResetIDs`. The UUIDs of the group and its parts are the
    /// random ones `ResetIDs` gave, so they are not recorded; the owner, the
    /// group, the last owner and the rezzer are the caller's own and are.
    /// </summary>
    private static void AppendRezzed(StringBuilder sb, SceneObjectGroup sog)
    {
        SceneObjectPart root = sog.RootPart;
        Line(sb, "rez name " + Hex(Encoding.UTF8.GetBytes(sog.Name)));
        Line(sb, "rez desc " + Hex(Encoding.UTF8.GetBytes(sog.Description)));
        Line(sb, "rez pos " + Num(sog.AbsolutePosition.X) + " " + Num(sog.AbsolutePosition.Y) + " "
                 + Num(sog.AbsolutePosition.Z));
        // `SceneGraph.AddNewSceneObject` 406-407 turns the requested rotation
        // with `UpdateGroupRotationR`, which writes the root's
        // `RotationOffset` (`SceneObjectPart.cs` 5188-5199), and
        // `GroupRotation` reads that same field (634-638). The two are the
        // pin's observable of the rotation the rez left.
        Line(sb, "rez rot " + Num(sog.GroupRotation.X) + " " + Num(sog.GroupRotation.Y) + " "
                 + Num(sog.GroupRotation.Z) + " " + Num(sog.GroupRotation.W));
        Line(sb, "rez prims " + sog.PrimCount.ToString(CultureInfo.InvariantCulture));
        Line(sb, "rez owner " + sog.OwnerID);
        Line(sb, "rez part-owner " + root.OwnerID);
        Line(sb, "rez group " + sog.GroupID);
        Line(sb, "rez last-owner " + root.LastOwnerID);
        Line(sb, "rez rezzer " + root.RezzerID);
        Line(sb, "rez masks " + root.OwnerMask.ToString(CultureInfo.InvariantCulture) + " "
                 + root.NextOwnerMask.ToString(CultureInfo.InvariantCulture) + " "
                 + root.EveryoneMask.ToString(CultureInfo.InvariantCulture) + " "
                 + root.GroupMask.ToString(CultureInfo.InvariantCulture) + " "
                 + root.BaseMask.ToString(CultureInfo.InvariantCulture));
        // `SetDieAtEdge` writes the root's own field (`SceneObjectPart.cs`
        // 3781-3789), and `GetDieAtEdge` reads that field or the group's void
        // rule (2595-2602). The rez sets the part's.
        Line(sb, "rez die-at-edge " + root.DIE_AT_EDGE.ToString(CultureInfo.InvariantCulture).ToLowerInvariant());
        // The group's own flag, which is what `Scene.RezObject` 3446-3449 sets
        // under `Scene.ScriptRezzedObjectsDieAtEdge`, and which `GetDieAtEdge`
        // reads beside the part's (`SceneObjectPart.cs` 2595-2602). The two are
        // distinct: the pin's comment at 3446-3448 says the stored flag also
        // acts at a crossing into a neighbouring region.
        Line(sb, "rez void-edge " + sog.DieAtVoidEdge.ToString(CultureInfo.InvariantCulture).ToLowerInvariant());
        // `UpdateRotation` marks the group changed and schedules a terse update
        // (5188-5199), the one viewer-facing write the harness scene does raise
        // without a client; `ScheduleGroupForUpdate` at the end of the rez does
        // not (SceneObjectGroup.cs 4100-4101 returns while the scene has none).
        Line(sb, "rez group-changed " + sog.HasGroupChanged.ToString(CultureInfo.InvariantCulture).ToLowerInvariant());
        Line(sb, "rez scripts " + sog.Parts.Count(p => p.Inventory.GetInventoryItems()
                       .Any(i => i.InvType == (int)InventoryType.LSL)).ToString(CultureInfo.InvariantCulture));
    }

    private static string Num(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    // The two scripts. Every one says a marker first, so the run's pump has a
    // line to wait for before the rez answers; the success runs say a second
    // line from `object_rez`, which is the pin's own proof that the rezzed root's
    // key reached the calling script (LSLSystemAPI.cs 6413-6420).
    private static readonly string RezSource = """
        // Q450d: llRezObject rezzes the object out of this prim's task inventory.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                llRezObject("box", <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
            }
            object_rez(key id)
            {
                llSay(0, "rez " + (string)(id != NULL_KEY));
            }
        }
        """;

    private static readonly string MissingSource = """
        // Q450d: a name the prim's inventory does not hold. RezChecked 6472-6477
        // shouts the not-found text and sleeps 100 ms; nothing is rezzed.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                llRezObject("nowhere", <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
            }
        }
        """;
}