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
// Four sections, one script, five engines. The item and asset ids are drawn per run
// (`UUID.Random`) and recorded nowhere: every section writes its own row inside the
// run and reads it back inside the same run, so a stale row of an earlier run of the
// shared database file can neither be restored by mistake nor hide the mismatch the
// asset-changed section witnesses. The script says on channel 0 only, sleeps one
// second twice, and the save-at-stop capture is taken in the second sleep - after
// "n=1" was said - so the restored run's two says ("n=2", "done") and the fresh run's
// four ("start", "n=1", "n=2", "done") each pin where the capture stood: a row saved
// at any other point would say a different count of lines, and a state_entry that
// re-ran would say "start" where the restored run must not.
//
// The recording's first two lines are the pin and the SHA-256 of the script; each
// `section <name>` then carries its keyword, a tab, and tab-separated fields.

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

    /// <summary>P4.27c's recording: the stop's save, the restart's restore, and the
    /// two ways a saved row gives way to a fresh start.</summary>
    private static string RunScriptStateAtStop(string revision)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(StateAtStopScript))));

        SaveAtStopAndRestore(sb);
        AssetChangedGivesWayToFresh(sb);
        RemovalDeletesTheRow(sb);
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
}