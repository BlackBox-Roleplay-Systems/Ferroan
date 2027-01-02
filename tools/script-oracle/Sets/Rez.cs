// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// script-rez.txt: Q450d (P4.G6.4d), the script-rez production flow. Eleven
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
// - far (Q450f): the same item and the same call, but a position more than 10 m
//   from the calling prim. `RezChecked` 6466-6469 tests the distance first, so
//   the recording holds the 10 m text, nothing rezzed, the item still in the
//   prim, and the absence of all three permission questions — `CanRezObject`,
//   `BypassPermissions` and `PropagatePermissions` are each asked after that
//   test, inside `World.RezObject` and `GetRezReadySceneObjects`. It is one of
//   the four refusals of the six that carry **no** sleep — the NaN at 6463, this
//   one, the not-an-object at 6479-6483 and the world's refusal at 6485-6494 —
//   the missing item at 6476 and the success at 6496 being the two that do, and
//   6469's return sitting ahead of both. `HostSimChat` (670-683) runs no
//   `ChatSleep` either, so nothing else pauses on the way. What no section held
//   before this one is the branch itself: a run stopped at 6469 by an item name
//   the prim does hold. A third review run narrowed the clause that finished
//   there, which said a port that read the inventory before the distance test
//   would find the item, rez the object and differ on `added` and on every `rez`
//   line beside it; that is too strong, an implementation could find the item,
//   *then* test the distance, and speak this same recording, because both orders
//   refuse. What the section establishes is the observable refusal for an item
//   the prim holds beyond 10 m, and not the order of the two checks.
// - noasset: the same item under the same name, but naming an asset id the
//   service holds nothing under. `GetRezReadySceneObjects` 1241-1254 reads the
//   asset before anything else and answers false, `Scene.RezObject` 3354-3355
//   returns null, and `RezChecked` 6490-6495 shouts the one text of the five that
//   quotes a position — so the recording holds the pin's own `(int)Math.Round`
//   of each coordinate and its bare comma between them. It also holds the absence
//   of the three questions: `CanRezObject`, `BypassPermissions` and
//   `PropagatePermissions` are all asked after that read, so `noasset` asks none.
// - scripted (Q450e): the same call, but the stored object asset carries an LSL
//   item, so `Scene.RezObject` 3472's `CreateScriptInstances(param, true, ...)`
//   starts it inside the rezzed object. The recording holds `rez scripts 1`, the
//   rezzed object's own script line, and the four `said` lines in the order the
//   pin delivered them. The pin creates the instances first and the caller's
//   `object_rez` still arrives last, because the two take different routes to a
//   script: `RezObjectInternal` posts it at `LSLSystemAPI.cs` 6443 into
//   `PhloxEngine.PostObjectEvent` (1968-2016), which hops to a thread-pool work
//   item per prim before it reaches any script queue, while the inner script's
//   load is queued straight to the scheduler (`PhloxEngine.OnRezScript` 789-831
//   posts a `PhloxLoadRequest`, and the scheduler compiles and runs it over later
//   passes). So the inner script's `state_entry` and `on_rez` — the second
//   carrying the call's parameter — are delivered before the caller's
//   `object_rez`. The other ten sections hold no script item and the five that
//   reach a placement record `rez scripts 0`, which is why this one exists: a
//   port that dropped the list would match all ten of them.
// - pair (Q450f): the same call, but the item is stored under a name holding one
//   code point outside the BMP — `box` and U+1F600 — and the script never writes
//   that name out. It reads it back with `llGetInventoryName(INVENTORY_OBJECT, 0)`,
//   copies it one `llGetSubString` unit at a time with `+=`, and hands the copy to
//   `llRezObject`. Five UTF-16 units are copied as five single-unit substrings, so
//   the string the call names is the concatenation of the two surrogate units and
//   not a literal: `Op_Concat` (`Source/InWorldz.Phlox/VM/Interpreter.Actions.cs`
//   1756) rejoins them into the one code point and `FindInventoryItem` 19524
//   compares that against the stored name, so the run places the object. The
//   recording holds `units 5` — the pin's own count of the copy — `added 1`, the
//   rezzed root named with the bytes `GetRezReadySceneObjects` 1277 copies out of
//   the item, and the item still in the prim.
// - nan (Q450f): the same item at the position the prim stands on, but a
//   rotation holding one NaN component. `RezChecked` tests the rotation first —
//   `RezRotationIsNaN` at 6463, ahead of the null host at 6464, the 10 m rule at
//   6466 and the lookup at 6472 all — and 6530-6535 shouts "Unable to create
//   requested object. Position is invalid.", the position text for a rotation
//   being the pin's own, and returns with no sleep. The recording holds `added
//   0`, the item still in the prim, that text on DEBUG_CHANNEL and none of the
//   three permission questions, which are all asked after 6463's return. The NaN
//   is made at run time by `llSqrt(-1.0)`, the route the tree already uses for
//   one: LSL source carries no literal for it (`Sets/PartCamera.cs` 122-131) and
//   the pin's `(float)Math.Sqrt` answers a sign-set NaN for a negative argument,
//   `0xffc00000` on x86-64, which the engine's own `ll_sqrt` matches
//   (`executor.cpp` 3916-3926). What no section held before this one is the
//   branch itself. `far` cannot show it — its item is 20 m out, so 6469 refuses
//   whatever order the two checks run in — while here 6466's rule is satisfied at
//   zero distance and 6472's lookup by a name the prim holds, so 6463 is the only
//   gate that can refuse and a port that turned the NaN into a number would
//   answer the success branch and reach `World.RezObject` at 6485.
// - lone (Q450f): the same item, the same call at the same position, but the
//   name the script asks for is cut out of a *different* string than the one the
//   prim holds. The item is stored under `box` and U+FFFD; the script asks
//   `llGetSubString("box" and U+1F600, 0, 3)`, which cuts by UTF-16 unit with an
//   inclusive end (`LSLSystemAPI.cs` 15588-15601, the `Substring(s, e - s + 1)`
//   at 15596) and so answers four units of a five-unit name: `box` and the lone
//   high half U+D83D. The pin keeps that unit — `SyscallShim.cs` 53-58 hands the
//   .NET string through unchanged and `FindInventoryItem` 19524 compares it
//   ordinally against the stored name, which is U+FFFD and not U+D83D — so the
//   run misses an item whose name renders to the same bytes. The recording holds
//   `added 0`, the item still in the prim, and the not-found text of 6472-6477;
//   what no section held before is the figure that text carries, `626f78efbfbd`,
//   whose last three bytes are what .NET's UTF-8 encoder gives a lone half **and**
//   what the stored name already ends on. One figure on two lines of this section,
//   and the two new sections are the only ones that hold it.
// - genuine (Q450f): the control, and the reason `lone` is a claim and not a
//   curiosity. The stored name is the same `box` and U+FFFD, the call is the same
//   at the same position, and the same `llGetSubString(x, 0, 3)` runs — over a
//   name read back out of the prim's own inventory, whose length is four units and
//   whose fourth is a genuine U+FFFD rather than half of a pair. So the cut
//   answers the whole name, 19524 finds it, and the run places the object:
//   `added 1`, `rez name 626f78efbfbd`, the item still in the prim, and the three
//   permission questions `lone` never asks. Between the two, `626f78efbfbd` is the
//   same six bytes on both sides, and the only thing that tells them apart is the
//   UTF-16 unit behind it: U+D83D in the name the script asked for and U+FFFD in
//   the name the prim holds.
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
            // Q450f: the same item and the same call, but a position 20 m from the
            // prim, which `RezChecked` 6466-6469 refuses before it reads the
            // inventory. `said` stays two — the marker and the shout — and the run
            // holds no `canrez`, `bypass` or `propagate` line, because all three
            // are asked after the distance test.
            AppendScriptRez(sb, yengine, "far", FarSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true);
            // The same script and the same item name as `rez`: only the asset id
            // the item names changes, so the run reaches the rez and fails there.
            AppendScriptRez(sb, yengine, "noasset", RezSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: false);
            // Q450e: the stored object carries a script item, so the rez starts one
            // inside the object it rezzes.
            AppendScriptRez(sb, yengine, "scripted", RezSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true, scripted: true, said: 4);
            // Q450f: the same call, but the item name is the script's own copy of
            // the stored name and not a literal. `said` stays two — the marker and
            // the unit count the copy holds — and this source carries no
            // `object_rez` handler, so those two lines are the whole of the run.
            AppendScriptRez(sb, yengine, "pair", PairSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true, itemName: PairItemName);
            // Q450f: the same call at the prim's own position, but a rotation
            // holding one NaN component, which `RezChecked` tests at 6463 ahead
            // of the distance rule and the lookup both. `said` stays two — the
            // marker and the shout — and, as `far` holds, the run carries no
            // `canrez`, `bypass` or `propagate` line.
            AppendScriptRez(sb, yengine, "nan", RezNanSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true);
            // Q450f: the same item under a name whose fourth unit is a genuine
            // U+FFFD, and a call naming four units of a *different* five-unit
            // name, so `RezChecked` 6472 looks `box` and U+D83D up against a prim
            // holding `box` and U+FFFD and misses. `said` is three — the marker,
            // the unit count the cut holds and the shout — and the run asks none of
            // the three permission questions, all of which sit after the lookup.
            AppendScriptRez(sb, yengine, "lone", LoneSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true, itemName: LoneItemName, said: 3);
            // Q450f: the control. The same stored name and the same cut, over a
            // name the prim holds whose length is four units, so the cut answers all
            // of it, the lookup finds it and the run places the object. `said` stays
            // two — the marker and the unit count — and, as `pair`'s does, this
            // source carries no `object_rez` handler.
            AppendScriptRez(sb, yengine, "genuine", GenuineSource, fullPerm: true, bypass: true, voidEdge: false, storeAsset: true, itemName: LoneItemName);
            return sb.ToString();
        }

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("script-rez.lsl", RezSource),
                ("script-rez-missing.lsl", MissingSource),
                ("script-rez-far.lsl", FarSource),
                ("script-rez-inner.lsl", RezScriptSource),
                ("script-rez-pair.lsl", PairSource),
                ("script-rez-nan.lsl", RezNanSource),
                ("script-rez-lone.lsl", LoneSource),
                ("script-rez-genuine.lsl", GenuineSource),
            };
    }

    // The object item every run of this helper stores, by name and id. The asset
    // id is the helper's own for nine of the eleven (`TestHelpers.ParseTail(0x10)`,
    // TaskInventoryHelpers.cs 204), fixed because each run stores one item in one
    // harness: `scripted` names its own below and `noasset` replaces it further
    // down still.
    private const string ItemName = "box";

    // The `pair` run's item name (Q450f): `box` and U+1F600, one code point
    // outside the BMP and therefore five UTF-16 units. The two units are what
    // `llGetSubString` hands back one at a time and what `Op_Concat` rejoins, and
    // the name is the whole of what this section changes — the item id, the asset,
    // the position, the permissions and the call are `rez`'s. The escape is the
    // code point and not the character, so the bytes the recording hexes are the
    // bytes this literal holds whatever encoding the file is read as.
    private const string PairItemName = "box\U0001F600";

    // The `lone` and `genuine` runs' item name (Q450f): `box` and U+FFFD, the
    // replacement character — four UTF-16 units and six UTF-8 bytes, the same
    // six bytes a lone high surrogate renders to once the engine writes it in
    // its three-byte form. That collision is the whole of what the two sections
    // say, so the name is stored and never written out by either script: the
    // escape is the code point and not the character, for the reason
    // `HashLoneSurrogate.cs` 60-62 gives.
    private const string LoneItemName = "box\uFFFD";
    private static readonly UUID RezItemId = new("00000000-0000-0000-0000-000000004501");

    // The `noasset` run replaces the item's asset id with one nothing was stored
    // under, so its asset read answers null.
    private static readonly UUID UnstoredAssetId = new("00000000-0000-0000-0000-000000004502");

    // The `scripted` run's three keys (Q450e). The loader's bytecode cache is a
    // file keyed on the *script* asset id under a folder every harness of this
    // assembly shares, so the inner script's asset id has to be one no other
    // section of any set stores under — the rule the tool's README names after
    // Q546's first generate run. The object asset gets its own id for the same
    // reason in the other direction: this section's stored document is not the
    // other ten's, and naming the same id for two documents is the sort of
    // thing a later section would inherit by accident. `00004511`-`00004513`
    // follow the Q450b and Q450c sets' `0000450b`-`00004510`
    // (`OnRez.cs` 136-137, `ObjectRez.cs` 162-171) without meeting them.
    private static readonly UUID ScriptedAssetId = new("00000000-0000-0000-0000-000000004511");
    private static readonly UUID InnerScriptAssetId = new("00000000-0000-0000-0000-000000004512");
    private static readonly UUID InnerScriptItemId = new("00000000-0000-0000-0000-000000004513");

    // The name of the LSL item inside the stored object. `TaskInventoryItem.
    // ResetIDs` (`TaskInventoryItem.cs` 163-170) re-keys the item and leaves the
    // name and the asset id alone, so the rezzed object's task inventory carries
    // this name and the recording can say which script started.
    private const string InnerScriptName = "note";

    /// <summary>
    /// One run of a script rez. <paramref name="fullPerm"/> gives the stored item
    /// the Copy, Modify and Transfer bits; <paramref name="bypass"/> is the
    /// scene's `Permissions.BypassPermissions()` answer, subscribed here so the
    /// recording can say which one ran. The object is placed where the calling
    /// script asks, inside the 10 m rule of `RezChecked` 6466-6469 — the one
    /// section that asks outside it is `far`, which asks for the rule's own
    /// refusal and so records no placement and no permission question.
    /// <paramref name="storeAsset"/> false leaves the item naming an asset the
    /// service holds nothing under, which is the `noasset` run.
    /// <paramref name="scripted"/> stores an object whose own task inventory
    /// carries one LSL item, which is the Q450e run: the six-argument
    /// `AddSceneObject` (`TaskInventoryHelpers.cs` 169-198) serialises the group
    /// it is handed through `AssetHelpers.CreateAsset` →
    /// `SceneObjectSerializer.ToOriginalXmlFormat`, and `WriteTaskInventory`
    /// (1891-1955) writes the task inventory unconditionally, so a script added
    /// to that group before the call rides into the stored document.
    /// <paramref name="said"/> is how many lines the section's scripts and the
    /// engine put on the chat channel together: two for every section here — the
    /// calling script's marker and then either its `object_rez` line, the unit
    /// count `pair` says, or the engine's own refusal shout on DEBUG_CHANNEL —
    /// three for `lone`, the one section whose script says a marker, a unit count
    /// and a refusal shout together, and four for `scripted`, whose rezzed object
    /// adds a script that says two of its own.
    /// <paramref name="itemName"/> is the name the stored object item carries,
    /// which is the name `RezChecked` 6472 looks up and the one
    /// `GetRezReadySceneObjects` 1277 copies onto the rezzed root, so it is a
    /// recorded value on two lines and not only an input. Every section here
    /// stores `box` except `pair`, which stores `box` and U+1F600 so that the
    /// script has a name to copy one UTF-16 unit at a time, and `lone` and
    /// `genuine`, which store `box` and U+FFFD so that the two sections differ in
    /// the UTF-16 unit behind the fourth byte pair and in nothing else.
    /// </summary>
    private static void AppendScriptRez(
        StringBuilder sb,
        bool yengine,
        string section,
        string source,
        bool fullPerm,
        bool bypass,
        bool voidEdge,
        bool storeAsset,
        bool scripted = false,
        int said = 2,
        string itemName = ItemName)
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

        TaskInventoryItem item = scripted
            ? TaskInventoryHelpers.AddSceneObject(
                h.Scene.AssetService, part, itemName, RezItemId, ScriptedObject(h), ScriptedAssetId)
            : TaskInventoryHelpers.AddSceneObject(h.Scene.AssetService, part, itemName, RezItemId, Owner);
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
        //
        // Q450e: the `scripted` section waits for four lines rather than two. Its
        // object carries an LSL item, so the rez also starts a script inside the
        // object, and that script's two lines are the row's evidence — the start
        // parameter it reads in `on_rez`, and where in the order it lands beside
        // the caller's `object_rez` line. The recording's order is what the two
        // routes to a script give: the inner script's `state_entry` and `on_rez`
        // first and the caller's `object_rez` last, because the post hops to a
        // pool work item (above) while the load goes straight to the scheduler.
        // Its item id is the random one `ResetIDs` gave
        // (`SceneObjectPartInventory.cs` 1265, before `CreateScriptInstances` at
        // 3472), so no key can be named here; what the script says can, and its
        // `on_rez` is its last event with `llSay` reaching the scene on the
        // script's own thread before the handler returns, so four lines is the
        // whole of the run. The tap stays the caller's: `CheckRunning` inspects
        // only its own item (`EventTap.CheckRunning`), so the inner script running
        // between passes is not an event the tap missed.
        if (!tap.PumpGroupUntil(new[] { tap }, () => h.SaidOn.Count >= said && h.RunStateOf(rezItem) == "Waiting", Cap))
            throw new InvalidOperationException("the " + section + " rez script did not finish: " + h.Diagnose(rezItem));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(rezItem) != "Waiting")
            throw new InvalidOperationException("the " + section + " rez script is " + h.RunStateOf(rezItem));
        // The lines a section says are part of what the recording holds, so a
        // fifth — a runtime error on DEBUG_CHANNEL, or a line this section's
        // scripts do not say — stops the run here rather than landing in the
        // file as a difference the next generate would chase.
        if (h.SaidOn.Count != said)
            throw new InvalidOperationException(
                "the " + section + " rez said " + h.SaidOn.Count.ToString(CultureInfo.InvariantCulture)
                + " lines, not " + said.ToString(CultureInfo.InvariantCulture));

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
        var scripts = sog.Parts.SelectMany(p => p.Inventory.GetInventoryItems())
            .Where(i => i.InvType == (int)InventoryType.LSL).ToArray();
        Line(sb, "rez scripts " + scripts.Length.ToString(CultureInfo.InvariantCulture));
        // Q450e: the count alone says an object holds a script and not which one.
        // `ResetIDs` re-keys the item and leaves its name (`TaskInventoryItem.cs`
        // 163-170), so the name is what a port reading the stored document has to
        // carry through: the list Ferroan's `script_items`
        // (`crates/ferroan-scene/src/script_rez.rs`) walks is named here, and a
        // port that collected the wrong row, or collected none, differs on this
        // line and not only on the count. The three sections that place an object
        // holding none write `rez scripts 0` and no line here, so their recording
        // does not move.
        foreach (TaskInventoryItem script in scripts)
            Line(sb, "rez script " + Hex(Encoding.UTF8.GetBytes(script.Name)));
    }

    /// <summary>
    /// The object the `scripted` section rezzes: one part whose task inventory
    /// carries one LSL item, stored as the object asset under
    /// <see cref="ScriptedAssetId"/>.
    ///
    /// The script is added to the group *before* the group is serialised, which is
    /// the order the pin's own test helper relies on: the six-argument
    /// `AddSceneObject` (`TaskInventoryHelpers.cs` 169-198) calls
    /// `AssetHelpers.CreateAsset(soAssetId, soToAdd)`, which serialises through
    /// `SceneObjectSerializer.ToOriginalXmlFormat` → `SOPToXml2`, and
    /// `WriteTaskInventory` (1891-1955) writes the task inventory unless it is
    /// empty. Adding the script afterwards would store a document with no script
    /// in it and the section would record `rez scripts 0` beside four said lines
    /// from a script nothing started.
    /// </summary>
    private static SceneObjectGroup ScriptedObject(SchedulerHarness h)
    {
        SceneObjectGroup group = SceneHelpers.CreateSceneObject(1, Owner);
        TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, group.RootPart, InnerScriptItemId, InnerScriptAssetId,
            InnerScriptName, RezScriptSource);
        return group;
    }

    private static string Num(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    // The eight sources. Every one says a marker first, so the run's pump has a
    // line to wait for before the rez answers; `RezSource` is the one caller source
    // that carries an `object_rez` handler and says a second line from it, which is
    // the pin's own proof that the rezzed root's key reached the calling script
    // (LSLSystemAPI.cs 6413-6420). `RezScriptSource` says two lines of its own
    // inside the rezzed object, and the six caller sources with no handler say the
    // marker alone, `pair`, `lone` and `genuine` adding the unit count the name
    // they cut holds.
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

    // Q450f: the position 20 m from the prim the script lives in, which the
    // group stands at (`PrimAt`, Program.cs 46). `RezChecked` tests the distance
    // at 6466 before it looks the item up at 6472, so this run holds the 10 m
    // text, `added 0`, the item still in the prim's inventory and none of the
    // three permission questions. It carries no sleep, as three of the other four
    // refusals do not: 6469 returns before the `ScriptSleep(100)` at 6476, and
    // 6463's, 6483's and 6494's returns sit before it too, while the missing item
    // at 6476 and the success at 6496 are the two that leave one. The item name is
    // the one the prim holds, which is what no section held before this. A third
    // review run narrowed the clause that finished there, which read that a port
    // which read the inventory first would find it and rez the object and differ
    // on `added` and on every `rez` line beside it; that is too strong, an
    // implementation could find the item, then test the distance, and speak this
    // same recording, because both orders refuse.
    private static readonly string FarSource = """
        // Q450f: a position more than 10 m from the calling prim. RezChecked
        // 6466-6469 shouts the distance text and returns, with no sleep.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                llRezObject("box", <12.5, 60.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
            }
        }
        """;

    // Q450f: the item's own name, read back and copied one UTF-16 unit at a time
    // rather than written out. `llGetInventoryName` (`LSLSystemAPI.cs` 5373-5377)
    // hands the script the stored name, `llStringLength` counts it in units — five
    // for `box` and U+1F600 — and each `llGetSubString(source, i, i)` yields one,
    // so `result` is built by five concatenations and the two surrogate units are
    // two of them. `Op_Concat` (`Interpreter.Actions.cs` 1756) is what rejoins the
    // pair into the one code point, and `FindInventoryItem` 19524 is what compares
    // the rejoined name against the inventory, so this source places the object
    // that `missing` refuses by name and does so through a name no literal in the
    // file spells. The unit count is said because it is the pin's own figure for
    // the copy and the one number a port decoding the name byte by byte would get
    // wrong; the source carries no `object_rez` handler, so the section's two lines
    // are the marker and that count. The loop variable is declared beside the other
    // locals and not in the `for`'s init clause, because the pin's LSL grammar
    // refuses a type there — `for (integer i = 0; …)` answers "extraneous input
    // 'integer'" — which is what this section's first generate run stopped on: the
    // script never compiled, never loaded and never said `start`, and the pump ran
    // to its cap on a scene with no interpreter. `Sets/FormatStrings.cs` 173-175
    // carries the same rule and `docs/found/Q348.md` the probe that found it.
    private static readonly string PairSource = """
        // Q450f: the stored object item's name, copied one UTF-16 unit at a time
        // and rezzed by the copy. RezChecked 6472 looks the copy up at 19524 after
        // Op_Concat (Interpreter.Actions.cs 1756) rejoined the two surrogate units.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                string source = llGetInventoryName(INVENTORY_OBJECT, 0);
                integer units = llStringLength(source);
                integer i;
                string result = "";
                for (i = 0; i < units; i++)
                {
                    result += llGetSubString(source, i, i);
                }
                llSay(0, "units " + (string)units);
                llRezObject(result, <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
            }
        }
        """;

    // Q450f: the rotation the pin refuses first. `RezChecked` opens with
    // `RezRotationIsNaN(rot)` at 6463, ahead of the null host at 6464, the 10 m
    // rule at 6466 and the lookup at 6472, and `RezRotationIsNaN` 6530-6535
    // shouts "Unable to create requested object. Position is invalid." — the
    // position text for a rotation being the pin's own and not a slip this row
    // records — and returns with no sleep. The item is the one the prim holds and
    // the position is `PrimAt` (`Program.cs` 46), so 6466's rule and 6472's
    // lookup are both satisfied and the rotation is the only gate left that can
    // refuse; `far` cannot show that, its item being 20 m out, and the two
    // sections together say what neither says alone. The NaN is made at run time:
    // LSL source carries no literal for one and the pin's compiler cannot be
    // handed one for the infinities either (`Sets/PartCamera.cs` 122-131, TB309,
    // `GenVisitor.cs` 87-95 at Pin10), so it is an expression the engine
    // evaluates. `llSqrt` is the tree's own route to one — `lookat-om-nan.lsl`
    // and `part-camera-non-finite.lsl` already carry it — because the pin's
    // `(float)Math.Sqrt` answers a sign-set NaN for a negative argument,
    // `0xffc00000` on x86-64, and the engine's `ll_sqrt` runs the same hardware
    // and returns the same bits (`executor.cpp` 3916-3926, measured against the
    // built pin's `LSLSystemAPI`, docs/found/Q335.md). The field is `RezNanSource`
    // and not `NanSource` because every file under `Sets/` is one partial class,
    // and `ListMatch.cs` 81 already claims that name for the division's NaN: the
    // two declarations are one type with two definitions, CS0102 on this build
    // 33 s into a `dotnet build` that had already compiled every OpenSim
    // assembly, and the census in `xtask/src/oracle_sets.rs` refuses the shape as
    // text without a .NET — measured by renaming it back and watching
    // `every_shared_partial_project_names_no_member_the_compiler_refuses` redden
    // with both files named.
    private static readonly string RezNanSource = """
        // Q450f: a rotation holding one NaN component. RezChecked 6463 tests the
        // rotation before the 10 m rule at 6466 and the lookup at 6472, and
        // RezRotationIsNaN 6530-6535 shouts the invalid-position text and
        // returns with no sleep.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                llRezObject("box", <12.5, 40.0, 23.0>, ZERO_VECTOR, <llSqrt(-1.0), 0.0, 0.0, 1.0>, 7);
            }
        }
        """;

    // The `lone` run's argument, as the LSL literal its source carries: `box` and
    // U+1F600, spelled in escapes and not as the character so that the generated
    // text cannot depend on this file's code page — `HashLoneSurrogate.cs` 60-62's
    // reason for the same literal in the same tree. `$$"""` is the interpolated raw
    // string, because a raw string cannot spell an escape on its own; the LSL text
    // below holds no `{{`, so nothing else interpolates.
    private const string BoxEmojiLiteral = "\"box\uD83D\uDE00\"";

    // Q450f: the truncated name. `llGetSubString` cuts a .NET string by UTF-16 unit
    // with an inclusive end (`LSLSystemAPI.cs` 15588-15601, the
    // `Substring(s, e - s + 1)` at 15596), so `(0, 3)` over the five-unit `box`
    // and U+1F600 answers four units: `box` and the lone high half U+D83D.
    // `SyscallShim.cs` 53-58 hands that string through unchanged and
    // `FindInventoryItem` 19524 compares it against the stored `box` and U+FFFD,
    // the same six bytes and a different fourth unit, so 6472-6477 shouts the
    // not-found text for a name the prim holds and leaves its `ScriptSleep(100)`
    // on the return. The unit count is said because it is the pin's own figure for
    // the cut and the one number a port cutting bytes or code points would get
    // wrong. The name is a literal here and not a read-back because the point is
    // the cut; `genuine` is the read-back.
    private static readonly string LoneSource = $$"""
        // Q450f: four units of a five-unit name, cut where the pin's own
        // llGetSubString leaves the high surrogate half alone. RezChecked 6472
        // looks the cut up at 19524 against an item stored under box and U+FFFD.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                string name = llGetSubString({{BoxEmojiLiteral}}, 0, 3);
                llSay(0, "units " + (string)llStringLength(name));
                llRezObject(name, <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
            }
        }
        """;

    // Q450f: the control, and `lone`'s other half. The stored name is the same
    // `box` and U+FFFD, the call is the same at the same position, and the same cut
    // runs — `(0, 3)` over a four-unit name answers those four units and all four —
    // so what `llRezObject` names is the stored name and 19524 finds it. The name
    // is read back out of the prim's inventory rather than written as a literal,
    // which is what `pair` does and what keeps U+FFFD out of this file's own source
    // as well as out of the wire: the section's two lines are the marker and the
    // pin's own count of the cut, and the placement is the recording's evidence.
    private static readonly string GenuineSource = """
        // Q450f: the same cut over a name the prim holds, whose fourth unit is a
        // genuine U+FFFD and not half of a pair. RezChecked 6472 looks it up at
        // 19524 and finds it, so the run places the object.
        default
        {
            state_entry()
            {
                llSay(0, "start");
                string name = llGetSubString(llGetInventoryName(INVENTORY_OBJECT, 0), 0, 3);
                llSay(0, "units " + (string)llStringLength(name));
                llRezObject(name, <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
            }
        }
        """;

    // Q450e: the script stored *inside* the rezzed object. `Scene.RezObject` 3472
    // hands the call's parameter to `group.CreateScriptInstances(param, true,
    // DefaultScriptEngine, 3)`, the `true` being `postOnRez`, and Phlox stores it
    // as `ScriptState.StartParameter` (`PhloxExecutionScheduler.cs` 368) and posts
    // `on_rez` with it (542-549). So the number this script says is the parameter
    // the caller's `llRezObject` passed — 7 — and the two lines it says are the
    // recording's evidence that the rezzed object's scripts started, with the
    // parameter, before the caller had its `object_rez`: the load goes straight to
    // the scheduler while `PostObjectEvent` hops to a pool work item
    // (`PhloxEngine.cs` 1979-2014), so the pin's creation order is not its
    // delivery order.
    //
    // `on_rez` is this script's last event, which is what lets the section wait on
    // the four said lines rather than on an item key it cannot name.
    //
    // Its first line is the pin's engine first-line rule naming Phlox
    // (`//Phlox:lsl`), and here it is load-bearing where it is not for the ten
    // sections above. Those reach the engine through `SchedulerHarness.RezScript`
    // and `RezScriptInto`, which invoke `OnRezScript` with `Engine.Name` themselves
    // (`SchedulerHarness.cs` 298-318); this one reaches it through the scene's own
    // door, `CreateScriptInstances(param, true, DefaultScriptEngine, 3)`, and the
    // harness scene resolves no engine of its own: Scene reads DefaultScriptEngine
    // from a config `SetupScene` never hands it, so the name is empty,
    // `ResolveScriptEngine("")` answers nothing, and `PhloxEngine.OnRezScript`
    // disowns a load whose first line names no engine (`PhloxEngine.cs` 800,
    // `PhloxEngineHeader.Owner` 101-115). The production ini sets
    // DefaultScriptEngine, where no header is needed; `RemoteLoad.cs` 50-52 carries
    // the same line for the same gap. Measured: without it the rezzed object's item
    // is in the group with no script error stored and the engine loads nothing.
    private static readonly string RezScriptSource = """
        //Phlox:lsl
        // Q450e: the script of an object rezzed by a script.
        default
        {
            state_entry()
            {
                llSay(0, "inner start");
            }
            on_rez(integer p)
            {
                llSay(0, "inner onrez " + (string)p);
            }
        }
        """;
}