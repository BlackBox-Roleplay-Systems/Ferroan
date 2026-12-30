// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// script-state-at-stop.txt: P4.27c's recording of the region stop's script save and
// the restart's restore (Q802) - the pin's own witness for the two halves Ferroan's
// region frame now drives: `save_scripts` on stop and `restore_script` on start.
//
// The save is the pin's shutdown path, taken as the simulator takes it.
// `PhloxEngine.OnShutdown` (PhloxEngine.cs 942-951) stops the master scheduler with
// `StopThread` - the 5 s join `script.save-bound` reports - queues what the scheduler
// had not taken up (`QueueIncomingForFinalSave`, PhloxExecutionScheduler.cs 1708) and
// runs the final save through `StateManager.StopExcept` (StateManager.cs 250): the
// dirty scripts are captured and their writes drained before it returns. A script is
// dirty from the timeslice that ran it - PhloxExecutionScheduler.cs 1462-1465: "Every
// timeslice marks the script for saving (Halcyon RunNextScript: "tell our state manager
// that we changed"), so one in a long loop, an llSleep or a blocking call is saved as it
// is now" - so a script parked in `llSleep` at the stop is saved where it stands. The
// scheduler stop's give-up path -
// `Halt`, and the running script's "last saved row stays" (`SaveStateAtStop`,
// PhloxEngine.cs 958-981; `StopExcept`'s `stillRunning`, StateManager.cs 247-256) -
// is the pin's answer to a script inside a call past the join; this run has none, so
// the recording witnesses the clean stop and the bound itself is Ferroan's reading of
// the same 5 s (`script.save-bound`, docs/limits/script.save-bound.md).
//
// The row lives in the state database the harnesses share
// (`ScriptEngines/Phlox/state/script_state.db`, keyed by item id with the asset id
// beside it), and the restart reads it the way a region start rezzes a script whose
// item was saved: `LoadState` (StateManager.cs 518-522) answers null unless the row's
// asset is the one being rezzed - `ReadRow` reads the row by item id alone and discards
// it as stale when the asset beside it differs (661-679) - and a row that is not a blob
// or does not decode is moved to `script_state_rejected` and the script starts fresh too
// (560-564, 587-591; `RejectRow`, 687-692). `FinishedLoading` (PhloxExecutionScheduler.cs
// 259) then puts the script back where the state left it: the sleep is re-armed from the
// carried `NextWakeup` (PhloxExecutionScheduler.cs 455-467), the interrupted handler
// finishes and says the rest, and `state_entry` does not run again - the round trips the
// pin's own `RestoredScriptResumeTests` make, which this run mirrors with a count that has
// to go on across the stop.
//
// The removal end is the pin's other half of the row's life: an item taken out of its
// prim's inventory deletes its row where it can never be restored again
// (`ItemLeftItsPrim` + `QueueUnloadDelete`, PhloxExecutionScheduler.cs 1259-1301),
// where a derez or a crossing that may bring the item back keeps it
// (`QueueUnloadSave`). Ferroan's region walks the same line at the restart: a saved
// payload whose item is gone is dropped, and one whose asset changed is dropped and
// the script starts fresh.
//
// The keeping end is recorded too, because "keeps it" has two halves and only one of
// them is a fact about deletion: the unload of an item that left with its group writes a
// row that was not there before (`departing-group-save`), and the copy that comes back
// with the same id finds it and goes on from where the departure left it
// (`retained-copy-restores`). Without the first, a test that preloads a row and checks
// it still stands cannot tell a fresh save from bytes left untouched; without the second,
// "retained" says nothing about what the retention is for.
//
// The seventh section records the end that never happens, because the leg it stands
// for had no recording: a viewer's take copy of the object whose script is running,
// the original left in the scene. `Scene.DeRezObjects` sends a take copy to
// `m_asyncSceneObjectDeleter.DeleteToInventory` with `permissionToDelete` false
// (Scene.Inventory.cs 3022-3026), so the `if (x.permissionToDelete)` guard
// (AsyncSceneObjectGroupDeleter.cs 131-135) skips `DeleteSceneObject`, no unload is
// posted and neither of the two `DoUnload` arms is reached; the copy is written to
// the taker's inventory by `BasicInventoryAccessModule` while the group, its prim
// and its script stay where they are. What the section records is therefore what the
// original script does *after* the copy - the rest of its two says - beside the four
// things a take copy has to leave alone: the group in the scene, the item in its
// prim, nothing killed and no row written or deleted. The copy does reach the
// engine, read-only: `CopyBundleToInventory` serializes the group with script states
// (`SceneObjectSerializer.cs` 263-264 into `SaveScriptedState`,
// SceneObjectGroup.cs 2776-2808) and `GetScriptStates` asks every registered engine
// for each item's state through `GetXMLState`
// (SceneObjectPartInventory.cs 1948-1996, the call at 1978). One divergence is
// recorded rather than hidden: the rig registers no permissions module, so the
// admission this section witnesses is `ScenePermissions.CanTakeCopyObject`'s
// null-handler arm (Scene.Permissions.cs 403-420) and not a region's real permission
// check.
//
// Seven sections, one script, eight engines. The item and asset ids are drawn per run
// (`UUID.Random`) and recorded nowhere: every section writes its own row inside the
// run and reads it back inside the same run, so a stale row of an earlier run of the
// shared database file can neither be restored by mistake nor hide the mismatch the
// asset-changed section witnesses. The script says on channel 0 only, sleeps one
// second twice, and the save-at-stop capture is taken in the second sleep - after
// "n=1" was said - so the restored run's two says ("n=2", "done") and the fresh run's
// four ("start", "n=1", "n=2", "done") each pin where the capture stood: a row saved
// at any other point would say a different count of lines, and a state_entry that
// re-ran would say "start" where the restored run must not. The take copy takes its
// capture at the same second sleep, for the same reason: a copy taken after "done"
// would leave nothing running across it to record.
//
// The recording's first two lines are the pin and the SHA-256 of the script; each
// `section <name>` then carries its keyword, a tab, and tab-separated fields.

using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ScriptStateAtStopSet : RecordingSet
    {
        public override string Name => "script-state-at-stop";

        // The yengine flag does not reach this set: the run is Phlox's own save and
        // restore, so its files are the same under --yengine as without.
        public override string Record(string revision, bool yengine) => RunScriptStateAtStop(revision);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("script-state-at-stop.lsl", StateAtStopScript) };
    }

    /// <summary>
    /// The run's script: one global, one say before each of two one-second sleeps and
    /// one after the second, no other handler - the shape whose saved state has to
    /// carry the count and the parked sleep across the stop.
    /// </summary>
    private const string StateAtStopScript =
        "integer n;\n"
        + "\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        n = 0;\n"
        + "        llSay(0, \"start\");\n"
        + "        llSleep(1);\n"
        + "        n = n + 1;\n"
        + "        llSay(0, \"n=\" + (string)n);\n"
        + "        llSleep(1);\n"
        + "        n = n + 1;\n"
        + "        llSay(0, \"n=\" + (string)n);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "}\n";

    /// <summary>P4.27c's recording: the stop's save, the restart's restore, the two
    /// ways a saved row gives way to a fresh start, the two ways an item that left
    /// keeps its row, and the one way an item that stayed loses nothing.</summary>
    private static string RunScriptStateAtStop(string revision)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(StateAtStopScript))));

        SaveAtStopAndRestore(sb);
        AssetChangedGivesWayToFresh(sb);
        RemovalDeletesTheRow(sb);
        DepartingGroupSavesTheRow(sb);
        TakeCopyLeavesTheScriptRunning(sb);
        return sb.ToString();
    }

    /// <summary>One run's ids, drawn here so every section of the run shares them and
    /// no run shares them with another.</summary>
    private sealed class StateAtStopIds
    {
        public UUID SleepItem { get; } = UUID.Random();
        public UUID SleepAsset { get; } = UUID.Random();
        public UUID EditItem { get; } = UUID.Random();
        public UUID EditAssetOld { get; } = UUID.Random();
        public UUID EditAssetNew { get; } = UUID.Random();
        public UUID RemoveItem { get; } = UUID.Random();
        public UUID RemoveAsset { get; } = UUID.Random();
        public UUID DepartItem { get; } = UUID.Random();
        public UUID DepartAsset { get; } = UUID.Random();
        public UUID CopyItem { get; } = UUID.Random();
        public UUID CopyAsset { get; } = UUID.Random();
    }

    /// <summary>The stop-and-restore pair: the first engine is stopped the way the
    /// simulator stops a region, the row it leaves is read back by a second engine
    /// that rezzes the same item and asset, and the count goes on.</summary>
    private static void SaveAtStopAndRestore(StringBuilder sb)
    {
        StateAtStopIds ids = new();

        string saidAtCapture;
        string runStateAtCapture;
        using (var h1 = new SchedulerHarness())
        {
            StateManager manager = (StateManager)h1.StateManagerOf();
            Require(manager != null, "the state manager is not up on the first engine");

            h1.RezScript(StateAtStopScript, ids.SleepAsset, ids.SleepItem);
            Require(
                h1.PumpUntil(
                    () => h1.RunStateOf(ids.SleepItem) == "Sleeping" && h1.Said.Contains("n=1"), Cap),
                "the script never reached the second sleep: " + h1.Diagnose(ids.SleepItem));
            Require(
                h1.Said.Count == 2 && h1.Said[0] == "start" && h1.Said[1] == "n=1",
                "the capture said [" + string.Join(",", h1.Said) + "], not [start, n=1]");
            saidAtCapture = string.Join(",", h1.Said);

            // The region stop: Scene.Close, the shutdown event, the final save. The
            // harness itself requires the engine's state manager to be gone after it.
            // The run state is read here, at the save's own instant, and not written
            // into the section as a literal: the pump above proved the script was
            // asleep, and this is the state the row was saved in.
            runStateAtCapture = h1.RunStateOf(ids.SleepItem);
            Require(
                runStateAtCapture == "Sleeping",
                "the capture was taken at " + runStateAtCapture
                    + ", not in the script's second sleep, so the row is saved elsewhere");
            h1.StopRegionAsTheSimulatorDoes();

            Require(
                manager.HasSavedState(ids.SleepItem, ids.SleepAsset),
                "the region stop left no saved row for the script");
            Require(
                !manager.HasSavedState(ids.SleepItem, ids.EditAssetOld),
                "the saved row answers an asset it was not saved under");
        }

        using var h2 = new SchedulerHarness();
        h2.RezScript(StateAtStopScript, ids.SleepAsset, ids.SleepItem);
        Require(
            h2.PumpUntil(() => h2.Said.Contains("done"), Cap),
            "the restored script never said its last line: " + h2.Diagnose(ids.SleepItem));
        Require(
            h2.Said.Count == 2 && h2.Said[0] == "n=2" && h2.Said[1] == "done",
            "the restored run said [" + string.Join(",", h2.Said) + "], not [n=2, done]");
        Require(!h2.Said.Contains("start"), "the restored script re-ran state_entry");

        // The end state is read once the script has left its interrupted handler.
        // PumpUntil returns the instant its own condition holds, and a condition on a
        // say holds mid-handler, with the run state wherever that poll landed - the
        // first run of this set read Sleeping there and the handler had not finished.
        // Sleeps.cs names the same trap ("the pump waits for the run state the sleep
        // leaves, not for the finished event") and pumps on the state itself; a script
        // whose handler finished is Waiting, the status's own "has finished running an
        // event" (RuntimeState.cs 77-82), so this waits for that state and the message
        // names the one the script is really in.
        Require(
            h2.PumpUntil(() => h2.RunStateOf(ids.SleepItem) == "Waiting", Cap),
            "the restored script never left its interrupted handler, ending in "
                + h2.RunStateOf(ids.SleepItem) + ": " + h2.Diagnose(ids.SleepItem));
        Require(
            h2.LastSyscallIndexOf(ids.SleepItem) == -1,
            "the restored script is parked in syscall " + h2.LastSyscallIndexOf(ids.SleepItem)
                + " after its handler finished");

        Line(sb, "section save-at-stop");
        Line(sb, "runstate-at-capture\t" + runStateAtCapture);
        Line(sb, "said-at-capture\t" + saidAtCapture);
        Line(sb, "row-saved\ttrue");
        Line(sb, "row-under-other-asset\tfalse");
        Line(sb, "section restore-continues");
        Line(sb, "said\t" + string.Join(",", h2.Said));
        Line(sb, "start-reran\tfalse");
        Line(sb, "runstate-after\t" + h2.RunStateOf(ids.SleepItem));
        Line(sb, "last-syscall-index\t" + h2.LastSyscallIndexOf(ids.SleepItem).ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>The changed item: a row saved under one asset, the item rezzed under
    /// another in a fresh engine, and the fresh start the mismatch gives - the row is
    /// there (this run wrote it) and is not restored, so the fresh start witnesses the
    /// mismatch and not an empty database.</summary>
    private static void AssetChangedGivesWayToFresh(StringBuilder sb)
    {
        StateAtStopIds ids = new();

        using (var h3 = new SchedulerHarness())
        {
            StateManager manager = (StateManager)h3.StateManagerOf();
            Require(manager != null, "the state manager is not up on the saving engine");

            h3.RezScript(StateAtStopScript, ids.EditAssetOld, ids.EditItem);
            Require(
                h3.PumpUntil(() => h3.Said.Contains("done"), Cap),
                "the saved-then-changed script never finished: " + h3.Diagnose(ids.EditItem));
            h3.StopRegionAsTheSimulatorDoes();

            Require(
                manager.HasSavedState(ids.EditItem, ids.EditAssetOld),
                "the region stop left no saved row under the recorded asset");
            Require(
                !manager.HasSavedState(ids.EditItem, ids.EditAssetNew),
                "the saved row answers the asset the item was changed to");
        }

        using var h4 = new SchedulerHarness();
        h4.RezScript(StateAtStopScript, ids.EditAssetNew, ids.EditItem);
        // The same conjunctive pump as the restored run's: a condition on the say alone
        // holds mid-handler, so the fresh start's end state is waited for on the state
        // itself, the way Sleeps.cs 372-373 pumps `Finished(STATE_ENTRY)` and `Waiting`
        // together.
        Require(
            h4.PumpUntil(
                () => h4.Said.Contains("done") && h4.RunStateOf(ids.EditItem) == "Waiting",
                Cap),
            "the changed script never started fresh and finished, ending in "
                + h4.RunStateOf(ids.EditItem) + ": " + h4.Diagnose(ids.EditItem));
        Require(
            h4.Said.Count == 4
                && h4.Said[0] == "start"
                && h4.Said[1] == "n=1"
                && h4.Said[2] == "n=2"
                && h4.Said[3] == "done",
            "the changed script said [" + string.Join(",", h4.Said) + "], not the fresh four");

        Line(sb, "section asset-changed");
        Line(sb, "row-recorded\ttrue");
        Line(sb, "row-under-rezzed-asset\tfalse");
        Line(sb, "said\t" + string.Join(",", h4.Said));
        Line(sb, "start-reran\ttrue");
        Line(sb, "runstate-after\t" + h4.RunStateOf(ids.EditItem));
    }

    /// <summary>The removed item: a row written while the script runs, then the item
    /// taken out of its prim and removed as the core removes it, and the row gone -
    /// the deletion the pin makes where the row can never be restored again.</summary>
    private static void RemovalDeletesTheRow(StringBuilder sb)
    {
        StateAtStopIds ids = new();

        using var h5 = new SchedulerHarness();
        StateManager manager = (StateManager)h5.StateManagerOf();
        Require(manager != null, "the state manager is not up on the removing engine");

        h5.RezScript(StateAtStopScript, ids.RemoveAsset, ids.RemoveItem);
        Require(
            h5.PumpUntil(
                () => h5.RunStateOf(ids.RemoveItem) == "Sleeping" && h5.Said.Contains("n=1"), Cap),
            "the removed script never reached the second sleep: " + h5.Diagnose(ids.RemoveItem));

        // The unload save, synchronous: the row stands before the removal.
        h5.SaveState(ids.RemoveItem);
        Require(
            manager.HasSavedState(ids.RemoveItem, ids.RemoveAsset),
            "the run left no saved row before the removal");

        // The removal in the order the core raises it: the item comes out of its prim's
        // inventory first and the engine is told after (PhloxExecutionScheduler.cs
        // 1289-1293 names that order). The unload the engine posts reads the inventory
        // when it runs and not when it is posted - `ItemLeftItsPrim` at 1294-1301 - so
        // by then the item is gone and `DoUnload` deletes the row at 1276 rather than
        // saving it at 1277. The engine's own removal is reached by reflection the way
        // the harness's `ResaveScript` reaches it (SchedulerHarness.cs 337-339).
        h5.Prim.Inventory.RemoveInventoryItem(ids.RemoveItem);
        MethodInfo remove = h5.Engine.GetType()
            .GetMethod("OnRemoveScript", BindingFlags.NonPublic | BindingFlags.Instance)!;
        Require(remove != null, "the engine has no OnRemoveScript");
        remove.Invoke(h5.Engine, new object[] { h5.Prim.LocalId, ids.RemoveItem });

        Require(
            h5.PumpUntil(() => !manager.HasSavedState(ids.RemoveItem, ids.RemoveAsset), Cap),
            "the removal left the saved row standing");

        Line(sb, "section removed-item");
        Line(sb, "row-before-remove\ttrue");
        Line(sb, "row-after-remove\tfalse");
    }

    /// <summary>The departing group and the retained copy: an item left where it is in a
    /// group that is going, the unload's own save arm writing a row that was not there,
    /// and a second engine rezzing the same item and asset to go on from it. This is the
    /// pair `removed-item` is the other half of - the row an item that left its prim
    /// keeps because "a derez, take or crossing may bring the item back with the same id"
    /// (PhloxExecutionScheduler.cs 1275-1277 at Pin10 `7dbaf74dd6`) - and the reason the
    /// keeping is worth recording at all is the second half: a retained row that no later
    /// engine ever reads is a leak, not a save.</summary>
    private static void DepartingGroupSavesTheRow(StringBuilder sb)
    {
        StateAtStopIds ids = new();

        string saidAtSave;
        string runStateAtSave;
        string itemInPrimAtSave;
        using (var h6 = new SchedulerHarness())
        {
            StateManager manager = (StateManager)h6.StateManagerOf();
            Require(manager != null, "the state manager is not up on the departing engine");

            h6.RezScript(StateAtStopScript, ids.DepartAsset, ids.DepartItem);
            Require(
                h6.PumpUntil(
                    () => h6.RunStateOf(ids.DepartItem) == "Sleeping" && h6.Said.Contains("n=1"), Cap),
                "the departing script never reached the second sleep: " + h6.Diagnose(ids.DepartItem));
            Require(
                h6.Said.Count == 2 && h6.Said[0] == "start" && h6.Said[1] == "n=1",
                "the departing capture said [" + string.Join(",", h6.Said) + "], not [start, n=1]");
            saidAtSave = string.Join(",", h6.Said);

            // No row stands before the unload. These ids are this run's own and no
            // section wrote them, so the row the save arm writes is a fresh one and not
            // stale bytes the test left standing - the distinction the departing-group
            // comparison needs and a preloaded row cannot make.
            Require(
                !manager.HasSavedState(ids.DepartItem, ids.DepartAsset),
                "a row stood before the departing group's unload");

            runStateAtSave = h6.RunStateOf(ids.DepartItem);
            Require(
                runStateAtSave == "Sleeping",
                "the save was taken at " + runStateAtSave
                    + ", not in the script's second sleep, so the row is saved elsewhere");

            // The item is left in its prim's inventory, which is the conjunct
            // `ItemLeftItsPrim`'s last line reads (1294-1301) and the pin's own words for
            // a derez: "A derez or crossing leaves the item where it is, in a group that
            // is being deleted." The flag the group carries cannot be set from here -
            // `EntityBase.IsDeleted` is `protected internal` (EntityBase.cs 90) and the
            // oracle reaches the engine's internals by name alone - so the recording
            // witnesses the conjunct that answers rather than the flag, and says so.
            itemInPrimAtSave = h6.Prim.Inventory.GetInventoryItem(ids.DepartItem) != null
                ? "true"
                : "false";
            Require(
                itemInPrimAtSave == "true",
                "the departing item was not left in its prim's inventory, so the run "
                    + "witnesses the delete arm and not the save arm");

            // The unload in the order the core raises it, and the one thing `removed-item`
            // does differently: the item is NOT taken out of the inventory first, so
            // `ItemLeftItsPrim` answers false and `DoUnload` saves the row at 1277 rather
            // than deleting it at 1276. The engine's own removal is reached by reflection
            // the way the harness's `ResaveScript` reaches it (SchedulerHarness.cs 337-339).
            MethodInfo remove = h6.Engine.GetType()
                .GetMethod("OnRemoveScript", BindingFlags.NonPublic | BindingFlags.Instance)!;
            Require(remove != null, "the engine has no OnRemoveScript");
            remove.Invoke(h6.Engine, new object[] { h6.Prim.LocalId, ids.DepartItem });

            Require(
                h6.PumpUntil(() => manager.HasSavedState(ids.DepartItem, ids.DepartAsset), Cap),
                "the departing group's unload left no saved row");

            // The region stop is what commits the row, and the pump above cannot show it:
            // `QueueUnloadSave` captures at the unload and queues the write
            // (StateManager.cs 410-447), `HasSavedState` answers true for a save not yet
            // written (471-489), and only `StopExcept`'s `while (!DrainWrites()) { }`
            // (250-263) puts it in the database the next engine reads. The final save takes
            // only dirty scripts and this one left the dirty set at the unload, so the stop
            // writes no row of its own.
            h6.StopRegionAsTheSimulatorDoes();
            Require(
                manager.HasSavedState(ids.DepartItem, ids.DepartAsset),
                "the departing group's row did not survive the region stop");
        }

        // The retained copy: the same item and asset rezzed by another engine, which is
        // what "may bring the item back with the same id" means. The conjunctive pump is
        // the one the restored run above takes, for the reason its comment names.
        using var h7 = new SchedulerHarness();
        h7.RezScript(StateAtStopScript, ids.DepartAsset, ids.DepartItem);
        Require(
            h7.PumpUntil(
                () => h7.Said.Contains("done") && h7.RunStateOf(ids.DepartItem) == "Waiting", Cap),
            "the retained copy never finished: " + h7.Diagnose(ids.DepartItem));
        Require(
            !h7.Said.Contains("start"),
            "the retained copy re-ran state_entry, so the departing group's row did not restore");

        Line(sb, "section departing-group-save");
        Line(sb, "item-in-its-prim-at-unload\t" + itemInPrimAtSave);
        Line(sb, "row-before-unload\tfalse");
        Line(sb, "runstate-at-save\t" + runStateAtSave);
        Line(sb, "said-at-save\t" + saidAtSave);
        Line(sb, "row-after-unload\ttrue");
        Line(sb, "row-survives-region-stop\ttrue");
        Line(sb, "section retained-copy-restores");
        Line(sb, "said\t" + string.Join(",", h7.Said));
        Line(sb, "start-reran\tfalse");
        Line(sb, "runstate-after\t" + h7.RunStateOf(ids.DepartItem));
    }

    /// <summary>The taken copy and the script that goes on: a viewer's take copy of the
    /// object whose script is running, the original left in the scene. This is the
    /// recording `crates/ferroan-region/tests/script_ends_with_object.rs`'s take-copy leg
    /// had none of - a take copy raises no unload on either side, so neither of the pin's
    /// two `DoUnload` arms is reached and there is no row for the pin to write or delete
    /// over the leg, which is why the two sections above are the save arm's and not
    /// this one's. What the section carries is what the original script does *after* the
    /// copy, beside the four things a take copy has to leave alone.</summary>
    private static void TakeCopyLeavesTheScriptRunning(StringBuilder sb)
    {
        StateAtStopIds ids = new();

        string saidAtCopy;
        string runStateAtCopy;
        int copiesBefore;
        using (var h8 = new SchedulerHarness(cfg =>
        {
            // The key `BasicInventoryAccessModule.Initialise` gates on
            // (InventoryAccessModule.cs 78-84), set through the harness's own config the
            // way `Attach.cs`'s rig sets it (Attach.cs 452-464).
            cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        }))
        {
            // The inventory access module the copy path needs and no permissions module:
            // `ScenePermissions.CanTakeCopyObject` (Scene.Permissions.cs 403-420) answers
            // true where no handler is subscribed, so the admission this section records
            // is that null-handler arm and not a region's real permission check. The
            // recording says so in its own `permissions-module` line rather than leaving
            // the comparison to guess.
            SceneHelpers.SetupSceneModules(h8.Scene, h8.Config, new BasicInventoryAccessModule());
            Require(
                h8.Scene.RequestModuleInterface<IInventoryAccessModule>() != null,
                "the take-copy rig registered the inventory access module and it does not resolve");

            StateManager manager = (StateManager)h8.StateManagerOf();
            Require(manager != null, "the state manager is not up on the taking engine");

            // An agent of its own with an inventory of its own, because
            // `CreateItemForObject` sends a take or a take copy to the taker
            // (InventoryAccessModule.cs 733-742) and a zero user id skips the copy whole
            // (764-767). `SceneHelpers.AddScenePresence` runs the login sequence, and
            // `Scene.AddNewAgent` sets `client.SceneAgent` (Scene.cs 3458), which the
            // derez reads to get the presence the admission check wants.
            UUID agent = UUID.Random();
            UserAccountHelpers.CreateUserWithInventory(h8.Scene, "Bill", "Bailey", agent, "troll");
            TestClient taker = (TestClient)SceneHelpers.AddScenePresence(h8.Scene, agent).ControllingClient;
            Require(taker.SceneAgent != null, "the taker has no scene agent, so the derez refuses it");

            h8.RezScript(StateAtStopScript, ids.CopyAsset, ids.CopyItem);
            Require(
                h8.PumpUntil(
                    () => h8.RunStateOf(ids.CopyItem) == "Sleeping" && h8.Said.Contains("n=1"), Cap),
                "the taken-copy script never reached the second sleep: " + h8.Diagnose(ids.CopyItem));
            Require(
                h8.Said.Count == 2 && h8.Said[0] == "start" && h8.Said[1] == "n=1",
                "the take-copy capture said [" + string.Join(",", h8.Said) + "], not [start, n=1]");
            saidAtCopy = string.Join(",", h8.Said);

            // The capture is taken in the script's second sleep, where something is still
            // running across the copy to record. A copy taken after "done" would leave the
            // section nothing to say.
            runStateAtCopy = h8.RunStateOf(ids.CopyItem);
            Require(
                runStateAtCopy == "Sleeping",
                "the copy was taken at " + runStateAtCopy
                    + ", not in the script's second sleep, so nothing runs across it");

            // No row stands before the copy, for the reason `departing-group-save` gives:
            // these ids are this run's own and no section wrote them, so a row the section
            // records after is one the copy wrote and not bytes an earlier section left.
            Require(
                !manager.HasSavedState(ids.CopyItem, ids.CopyAsset),
                "a row stood before the take copy");

            InventoryFolderBase objects =
                h8.Scene.InventoryService.GetFolderForType(agent, FolderType.Object);
            Require(objects != null, "the taker has no Objects folder to copy into");
            copiesBefore = ScriptStateAtStopObjectCount(
                h8.Scene.InventoryService.GetFolderItems(agent, objects.ID));

            // The derez the viewer's take copy sends, with the deleter's own timer off and
            // the job cranked by hand, which is the way the pin's own take-copy test does it
            // (`SceneObjectCopyTests.cs` 84-85 and 113, reaching the deleter through
            // `TestScene`'s public property (TestScene.cs 67-70) and asserting
            // `retrievedPart.ParentGroup.IsDeleted` false at 111 - the flag this section
            // reads itself). `DeleteToInventory` enqueues the job and, with `Enabled` false,
            // runs the drain inline (`AsyncSceneObjectGroupDeleter.cs` 91-104), so no
            // `Util.FireAndForget` is involved and the process-wide
            // `FireAndForgetMethod.RegressionTest` the pin's test sets in its constructor
            // (SceneObjectCopyTests.cs 57) is not needed here; the second call below is then
            // a no-op over an empty queue and is kept because a stale `m_running` - static,
            // and shared by every scene in the process (60-62) - would otherwise skip the
            // inline one.
            AsyncSceneObjectGroupDeleter deleter = h8.Scene.SceneObjectGroupDeleter;
            Require(deleter != null, "the scene has no async object deleter");
            deleter.Enabled = false;
            h8.Scene.DeRezObjects(
                taker, new List<uint> { h8.Prim.LocalId }, UUID.Zero, DeRezAction.TakeCopy, UUID.Zero);
            deleter.InventoryDeQueueAndDelete();

            // The group is still in the scene and not marked deleted, nothing was killed,
            // and the item is still in its prim's inventory. `IsDeleted`'s getter is
            // public though its setter is `protected internal` (EntityBase.cs 90), so
            // unlike `departing-group-save` this section can read the flag itself.
            SceneObjectPart after = h8.Scene.GetSceneObjectPart(h8.Prim.LocalId);
            Require(after != null, "the take copy took the part out of the scene");
            Require(!after.ParentGroup.IsDeleted, "the take copy marked the group deleted");
            Require(
                taker.ReceivedKills.Count == 0,
                "the take copy killed " + taker.ReceivedKills.Count.ToString(CultureInfo.InvariantCulture)
                    + " object(s)");
            Require(
                h8.Prim.Inventory.GetInventoryItem(ids.CopyItem) != null,
                "the take copy took the script item out of its prim");

            // The copy landed: one more Object item in the taker's Objects folder, which
            // is where `CreateItemForObject` sends a take copy whatever the destination
            // argument was (837-838).
            int copiesAfter = ScriptStateAtStopObjectCount(
                h8.Scene.InventoryService.GetFolderItems(agent, objects.ID));
            Require(
                copiesAfter == copiesBefore + 1,
                "the take copy put "
                    + (copiesAfter - copiesBefore).ToString(CultureInfo.InvariantCulture)
                    + " object(s) in the taker's inventory, not one");

            // The script goes on. The says up to the copy are cleared so what the section
            // records is what the original does after it, which is the question the leg
            // asks; the conjunctive pump is the one the restored run above takes, for the
            // reason its comment names.
            h8.ClearSaid(ids.CopyItem);
            Require(
                h8.PumpUntil(
                    () => h8.Said.Contains("done") && h8.RunStateOf(ids.CopyItem) == "Waiting", Cap),
                "the original never finished after the take copy: " + h8.Diagnose(ids.CopyItem));

            // No unload was posted, so no row was written or deleted: the loader's
            // pending-unload list is empty and the saved state is untouched on both sides.
            int unloads = ScriptStateAtStopPendingUnloads(h8);
            Require(unloads == 0, "the take copy posted " + unloads.ToString(CultureInfo.InvariantCulture) + " unload(s)");
            Require(
                !manager.HasSavedState(ids.CopyItem, ids.CopyAsset),
                "the take copy left a saved row for the script");

            Line(sb, "section take-copy-keeps-script");
            Line(sb, "permissions-module\tfalse");
            Line(sb, "runstate-at-copy\t" + runStateAtCopy);
            Line(sb, "said-at-copy\t" + saidAtCopy);
            Line(sb, "group-in-scene\ttrue");
            Line(sb, "group-deleted\tfalse");
            Line(sb, "item-in-its-prim\ttrue");
            Line(sb, "kills-sent\t0");
            Line(sb, "copies-added\t" + (copiesAfter - copiesBefore).ToString(CultureInfo.InvariantCulture));
            Line(sb, "unloads-posted\t" + unloads.ToString(CultureInfo.InvariantCulture));
            Line(sb, "row-after-copy\tfalse");
            Line(sb, "said-after-copy\t" + string.Join(",", h8.Said));
            Line(sb, "runstate-after\t" + h8.RunStateOf(ids.CopyItem));
        }
    }

    /// <summary>The Object-type items of one folder, counted.</summary>
    private static int ScriptStateAtStopObjectCount(List<InventoryItemBase> items) =>
        items.Count(item => item.InvType == (int)InventoryType.Object);

    /// <summary>The loader's pending-unload list, counted by name the way the harness's
    /// own `Diagnose` counts it (SchedulerHarness.cs 372-377): the field is private and
    /// the list is the one `PostUnloadRequest` adds to (`PhloxScriptLoader.cs` 277-284),
    /// so an empty one is the witness that no end was raised.</summary>
    private static int ScriptStateAtStopPendingUnloads(SchedulerHarness h)
    {
        object loader = h.Loader;
        Require(loader != null, "the harness has no loader");
        FieldInfo field = loader!.GetType().GetField(
            "m_PendingUnloads", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(field != null, "the loader has no pending-unload list");
        return field!.GetValue(loader) is ICollection queue ? queue.Count : -1;
    }
}