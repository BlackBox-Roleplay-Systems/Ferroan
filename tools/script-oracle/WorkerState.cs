// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The saved-state folder of the recording child this process is (Q853's review:
// a private state directory for each worker, and no shared deletion any more).
//
// The pin's engine keeps every script's saved state in a SQLite file under
// `[InWorldz.Phlox] ScriptEnginesPath`, resolved at Initialise (`PhloxEngine.cs`
// 266, 369-376), the default being `ScriptEngines` against the working directory
// (153), and a row is keyed by item id and asset id (`StateManager.cs` 494). The
// working directory is the assembly folder for every child — the pin loads its
// service assemblies by bare dll name from there (`SceneHelpers.cs` 102 and 220)
// — so the one file that folder resolves to outlives the run that wrote it and
// carries its rows into the next: a set that rez's under ids of its own restores
// the script where its previous run stopped instead of starting it at
// `state_entry`. Measured: `teleport-throttle` recorded in 24.3 s and matched its
// committed file with the database moved aside, and the run after it — holding
// the row the first one wrote — answered 1 of the 9 teleports its section
// requires; three further runs of the set failed the same way, two of them never
// reaching its `done` say at all with the script `Waiting`.
//
// The old repair emptied that shared file before a child started, and it is the
// harm the review names: deleting `script_state.db` and its journal files beside
// a live connection replaces the inode under it, and a fresh connection then
// cannot see the tables the holder has open — measured with a committed marker
// table held open across an ordinary one-child `expr` verification, which exited
// 0 and left the fresh connection answering "no such table". The folder is
// therefore given and not taken: every harness of this child points its engine
// here (the tool's `SchedulerHarness` calls `Configure` before the set's own
// hook, so `linkinventory`'s per-section folders keep precedence), the folder is
// created once and never emptied, and it goes with the run root — deleted when
// the run answers, kept as evidence when it does not.

namespace Ferroan.ScriptOracle;

/// <summary>
/// Where this child's engines keep their saved state: a folder of the child's own
/// under its work folder, created on first use and never emptied. The parent never
/// opens a state database — it builds no harness — so no shared file and no shared
/// deletion is left in a run.
/// </summary>
internal static class WorkerState
{
    private static string s_folder;

    /// <summary>
    /// This child's state folder, created on first use. Throws where a child has no
    /// run root: a harness is built only inside a set's recording, and a recording
    /// only inside a child, so this cannot happen in a run and says so plainly if
    /// a caller outside one ever reaches it.
    /// </summary>
    public static string Folder
    {
        get
        {
            if (s_folder is null)
            {
                s_folder = Path.Combine(ChildRun.WorkFolder, "script-state");
                Directory.CreateDirectory(s_folder);
            }

            return s_folder;
        }
    }

    /// <summary>
    /// Gives this process a state folder outside a run. Only the tool's own witness
    /// actions reach it: they build a harness, and a harness reaches <see
    /// cref="Folder" />, which a run answers from the child's work folder and a
    /// witness has no run root for. The caller owns the folder and removes it; a run
    /// never calls this, and the folder a child is given comes from
    /// <see cref="ChildRun.WorkFolder" /> as it always did.
    /// </summary>
    internal static void Give(string folder)
    {
        Directory.CreateDirectory(folder);
        s_folder = folder;
    }

    /// <summary>
    /// Points the config the pin's harness builds at this child's folder. The pin's
    /// harness adds the `InWorldz.Phlox` section before it calls a `configure` hook
    /// (`SchedulerHarness.cs` 72-79) and the engine reads the key at Initialise
    /// (`PhloxEngine.cs` 266, 369-376), so setting it here is all a private state
    /// path needs; `Sets/OsslLinkInventory.cs` sets it again afterwards for its own
    /// sections and wins, because the site's hook runs after this one.
    /// </summary>
    public static void Configure(IConfigSource config) =>
        config.Configs["InWorldz.Phlox"].Set("ScriptEnginesPath", Folder);
}