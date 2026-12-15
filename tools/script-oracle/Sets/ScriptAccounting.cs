// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// scriptaccounting.txt: Q772's recording (P4.G12.2a, the four per-item
// script-accounting codes Q496's split moved here on 12 December 2026) of
// llGetObjectDetails' four accounting answers at the pin.
//
// The pin's `ScriptTotal` (LSLSystemAPI.cs 11389-11416 at Pin10
// 7dbaf74dd6) answers the five codes the object path groups under one arm
// (11453-11458) and the avatar path groups under another (11508-11513, the
// avatar's totals being its attachments'). Code values: 9, 10, 11 and 12 at
// LSL_Constants.cs 683-686, and IW_OBJECT_SCRIPT_MEMORY_USED = 10001 at
// LSLSystemAPI.cs 11379. This set asks all five — code 10 (OBJECT_TOTAL_SCRIPT_
// COUNT) beside the four, so the recording pins the running count and the
// total count apart on one fixture instead of reading either alone.
//
// What each section pins, and why a wrong implementation cannot match it:
//
// - solo: a prim carrying a completed filler script, the asker and one
//   notecard. The notecard is the filter case — codes 9, 10 and 11 count LSL
//   items only, so a handler counting every inventory item answers 3 and 393216
//   where the pin answers 2 and 262144. The filler is rezzed and pumped to a
//   completed slice before the asker runs, and it carries the positive `TIME`
//   verdict on both sides: the pin's timeslice is eight opcodes
//   (PhloxExecutionScheduler.cs 69), so the asker's own handler has already
//   charged its decaying average — `AddExecutionTime` runs at each slice's end
//   (1467-1471) — by the time it reads code 12, while a Ferroan drive runs the
//   handler to completion and charges after it, so the asker's own time figure
//   is zero mid-drive and the verdict does not ride that. `USED` is positive
//   off the asker's own VM memory on both sides: the pin's running frame and
//   the values it built are charged, and Ferroan samples `getUsedMemory` live
//   at the call. docs/found/Q772.md records the granularity pair.
// - linkset: a root and a child, a running script in each. The asker (in the
//   root) reads the group's sums, so 9 and 10 are 2 and code 11 is 262144 — a
//   handler reading the addressed part alone answers 1 and 131072. The child's
//   script is rezzed first and pumped to a completed slice before the asker is
//   rezzed, and the run Requires the child's `GetExecutionTime()` above zero
//   (PhloxEngine.cs 2221-2232 reads it), so the asker's code 12 verdict is
//   deterministically "positive": a second script's completed slice feeds the
//   group's sum. Code 10001 is positive off the asker's own VM memory, as in
//   the solo section.
// - stopped: a prim carrying a completed filler, a running asker and a third
//   script rezzed with the item's Running flag false (`RezScript`'s flag
//   overload's shape, SchedulerHarness.cs 258-268). The pin loads and holds a
//   fresh script whose flag is off and posts no state_entry
//   (PhloxExecutionScheduler.cs 395-405, "Loaded and held"), so the group
//   holds three scripts while two run: 9 is 2, 10 is 3 and 11 is 393216 — the
//   held-not-running distinction, which no all-running fixture can show. The
//   stopped script's `Enabled` is false (RuntimeState.cs 347-352), so it feeds
//   neither the time nor the memory sum. The filler carries the positive
//   verdicts as in the solo section, for the same reason.
// - noscript: the asker sits on one prim and asks about a second prim that
//   carries no items at all. Every code answers its zero: `ScriptsMemory`
//   returns false for an empty inventory (SceneObjectGroup.cs 6686-6728) and
//   the code-10001 arm adds nothing, `ScriptExecutionTime` sums an empty id
//   list to 0. The zeros kill a handler that answers a constant.
// - avatar: a standing presence with no attachments, asked by a script on a
//   host prim. The avatar path's five codes all answer zero through
//   `ScriptTotal(sp.GetAttachments(), p)` over an empty attachment list — the
//   path answers the codes at all, instead of falling to its default arm's
//   OBJECT_UNKNOWN_DETAIL (-1) the way Ferroan answered them until Q772.
//
// The encodings, and why two of the five codes are verdicts. Codes 9, 10 and
// 11 answer exact integers (`NUM`: the list length and the integer read; the
// length kills an empty-list answer that the integer read alone would read as
// 0) and 9, 10, 11 together in one list (`NUM3`, the order case). Code 12 is
// the pin's decaying stopwatch average — `Interpreter.AddExecutionTime`'s
// `_execMs = (_execMs * 0.9) + (ms * 0.1)` over wall-clock slices
// (Interpreter.cs 143-150), divided by 1000 at 11403 — and code 10001 is the
// VM's memory in use (PhloxEngine.cs 2278-2290 over MemoryInfo.MemoryUsed).
// Neither carries an exact value even on the reference side: the pin's own
// suite asserts code 10001 only as `> 0` and code 12 only as a float
// (ObjectRegionQueryTests.cs 81-82), and the slice times are wall-clock. The
// scripts therefore read both through a verdict (`TIME` and `USED`: the length
// and positive/negative/zero), which is deterministic on both sides and still
// kills a constant handler in both directions — "zero" where the asked-about
// group holds no script with a completed run, "positive" where one has, the
// completed run being the filler in every section that reads positive. The row
// records the same stance.
//
// The detail codes are written as literals (9, 10, 11, 12, 10001), not the
// engines' constant names: the case name beside each carries the name, and a
// literal compiles on both the recording engine and the replay engine whatever
// each one's constant table holds.
//
// The Rust compare in crates/ferroan-scene/src/frame/tests replays each
// section on the Ferroan frame through the region-start path — the entry the
// production region start runs — and reads the five codes back through the
// frame. The four accounting answers come from the per-item engine accounting
// Q772 adds (docs/found/Q772.md records the engine's side and the two places
// the recording cannot reach a divergence: a script the engine failed to load,
// and a script stopped at run time, neither of which Ferroan's region produces
// until the engine's stop and start row lands).

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ScriptAccountingSet : RecordingSet
    {
        public override string Name => "scriptaccounting";

        public override string Record(string revision, bool yengine) =>
            RunScriptAccounting(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("scriptaccounting.lsl", AccountingScript),
                ("scriptaccounting-noscript.lsl", NoscriptScript),
                ("scriptaccounting-avatar.lsl", AvatarAccountingScript),
                ("scriptaccounting-filler.lsl", FillerScript),
            };
    }

    // ── The keys (Q772) ──────────────────────────────────────────────────────

    // The asker's own prim in the solo, linkset and stopped sections and the
    // avatar section's host: the shared `Source` key, so one script text serves
    // the three sections that ask about it. The run below checks each constant
    // against the id it seats, as the object-details set checks its own.
    private const string AcctKey = "(key)\"00000000-0000-0000-0000-000000001111\"";

    // The empty prim the noscript section asks about, and the avatar.
    private const string AcctEmptyKey = "(key)\"00000000-0000-0000-0000-000000008888\"";
    private const string AcctAvatarKey = "(key)\"00000000-0000-0000-0000-000000005555\"";

    private static readonly UUID AcctEmptyId = new("00000000-0000-0000-0000-000000008888");
    private static readonly UUID AcctAvatarId = new("00000000-0000-0000-0000-000000005555");

    // The linkset child, which carries the filler script the asker's code 12
    // and 10001 verdicts read.
    private static readonly UUID AcctChildId = new("00000000-0000-0000-0000-000000007777");

    // The solo prim's notecard and the stopped section's stopped script: fixed
    // ids so the run is reproducible, as every rez in this tool pins its ids.
    private static readonly UUID AcctNoteItemId = new("00000000-0000-0000-0000-00000000a501");
    private static readonly UUID AcctNoteAssetId = new("00000000-0000-0000-0000-00000000a502");
    private static readonly UUID AcctStoppedItemId = new("00000000-0000-0000-0000-00000000a503");
    private static readonly UUID AcctStoppedAssetId = new("00000000-0000-0000-0000-00000000a504");

    // The stopped script's source. It never runs — the item's Running flag is
    // off, so the pin loads and holds it without a state_entry — and the say
    // is here so that a run which started it anyway says something loud.
    private const string AcctStoppedSource =
        "default { state_entry() { llSay(0, \"the stopped script said\"); } }";

    // The filler: a script that runs its (empty) state_entry and settles, the
    // shape the pin's own totals test rez's (ObjectRegionQueryTests.cs 70).
    private const string FillerScript = "default { state_entry() { } }\n";

    // ── The cases ────────────────────────────────────────────────────────────

    // The five codes, each on its own line beside code 10, plus the three
    // integer codes in one list for the order. The pin's body order is the arm
    // order at 11453-11458; the case names carry the constant names.
    private static (string Name, string Expr)[] AccountingCasesFor(string key) =>
        new[]
        {
            ("acc_running_count", "NUM(llGetObjectDetails(" + key + ", [9]))"),
            ("acc_total_count", "NUM(llGetObjectDetails(" + key + ", [10]))"),
            ("acc_script_memory", "NUM(llGetObjectDetails(" + key + ", [11]))"),
            ("acc_counts", "NUM3(llGetObjectDetails(" + key + ", [9, 10, 11]))"),
            ("acc_script_time", "TIME(llGetObjectDetails(" + key + ", [12]))"),
            ("acc_memory_used", "USED(llGetObjectDetails(" + key + ", [10001]))"),
        };

    private static readonly (string Name, string Expr)[] AccountingCases =
        AccountingCasesFor(AcctKey);

    private static readonly (string Name, string Expr)[] NoscriptCases =
        AccountingCasesFor(AcctEmptyKey);

    private static readonly (string Name, string Expr)[] AvatarAccountingCases =
        AccountingCasesFor(AcctAvatarKey);

    // ── The scripts ──────────────────────────────────────────────────────────

    // The four readers. NUM is the exact integer codes; NUM3 the same three in
    // one list; TIME and USED the verdicts for the two codes the reference
    // itself carries no exact value for (ObjectRegionQueryTests.cs 81-82).
    // Every read carries the list length, so an empty answer reads as n0 and
    // not as a zero-valued element.
    private const string AccountingHelpers =
        "string NUM(list d)\n{\n"
        + "    return \"n\" + (string)llGetListLength(d) + \" i\" + (string)llList2Integer(d, 0);\n}\n\n"
        + "string NUM3(list d)\n{\n"
        + "    return \"n\" + (string)llGetListLength(d)\n"
        + "         + \" i\" + (string)llList2Integer(d, 0)\n"
        + "         + \" i\" + (string)llList2Integer(d, 1)\n"
        + "         + \" i\" + (string)llList2Integer(d, 2);\n}\n\n"
        + "string TIME(list d)\n{\n"
        + "    float f = llList2Float(d, 0);\n"
        + "    string w = \"zero\";\n"
        + "    if (f > 0.0) w = \"positive\";\n"
        + "    else if (f < 0.0) w = \"negative\";\n"
        + "    return \"n\" + (string)llGetListLength(d) + \" v\" + w;\n}\n\n"
        + "string USED(list d)\n{\n"
        + "    integer i = llList2Integer(d, 0);\n"
        + "    string w = \"zero\";\n"
        + "    if (i > 0) w = \"positive\";\n"
        + "    else if (i < 0) w = \"negative\";\n"
        + "    return \"n\" + (string)llGetListLength(d) + \" v\" + w;\n}\n\n";

    private static string AccountingScriptText(string key, (string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(AccountingHelpers);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"")
                .Append(name)
                .Append(" \" + ")
                .Append(expr)
                .Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private static string AccountingScript => AccountingScriptText(AcctKey, AccountingCases);

    private static string NoscriptScript =>
        AccountingScriptText(AcctEmptyKey, NoscriptCases);

    private static string AvatarAccountingScript =>
        AccountingScriptText(AcctAvatarKey, AvatarAccountingCases);

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The five sections, one harness each: the solo prim with its notecard,
    /// the two-script linkset, the prim with a stopped script beside its asker,
    /// the script asking about a prim with no items, and the avatar's.
    /// </summary>
    private static string RunScriptAccounting(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        // The key constants against the ids the run seats: a drift between them
        // would record a key no section places.
        Require(AcctKey == Key(Source), "the accounting key constant is not the source part's key");
        Require(
            AcctEmptyKey == Key(AcctEmptyId),
            "the empty-target key constant is not its part's key");
        Require(
            AcctAvatarKey == Key(AcctAvatarId),
            "the avatar key constant is not the seated presence's key");

        // ── solo: a completed filler, the asker and a notecard on one prim,
        //    the five codes about that prim ──
        using (var h = DetailsHarness(yengine))
        {
            var part = AddDetailsPrim(h, "AcctSolo", Source, Vector3.One);
            // The filter case: an inventory item that is not an LSL script, so
            // the counts and the allowance read 2 and 262144 where a handler
            // counting every item reads 3 and 393216.
            TaskInventoryHelpers.AddNotecard(
                h.Scene.AssetService,
                part,
                "acct-note",
                AcctNoteItemId,
                AcctNoteAssetId,
                "A notecard beside the scripts: codes 9, 10 and 11 count LSL items only.");
            // The filler first, to a completed slice, as the linkset section's:
            // the asker reads code 12 mid its own handler, and the pin's
            // eight-opcode timeslice has already charged the asker's average by
            // then while a Ferroan drive charges only after the handler
            // completes — the filler's completed run is the one both sides
            // share (docs/found/Q772.md).
            UUID filler = h.RezScriptInto(part, FillerScript);
            var fillerTap = new EventTap(h, filler);
            if (
                !fillerTap.PumpUntil(
                    () => h.RunStateOf(filler) == "Waiting" && AccountingExecMs(h, filler) > 0.0,
                    Cap
                )
            )
            {
                throw new InvalidOperationException(
                    "the solo filler script never completed a slice: "
                        + h.Diagnose(filler)
                        + DiagnoseLoader(h.Loader, filler)
                );
            }
            WriteSection(
                sb,
                h,
                "solo",
                AccountingScript,
                part,
                () => RunDetailsScript(h, part, AccountingScript, AccountingCases.Length));
        }

        // ── linkset: a running script in the root and one in the child ──
        using (var h = DetailsHarness(yengine))
        {
            var root = AddDetailsPrim(h, "AcctRoot", Source, Vector3.One);
            var child = AddDetailsPrim(h, "AcctChild", AcctChildId, Vector3.One);
            root.ParentGroup.LinkToGroup(child.ParentGroup);
            // OnRezScript resolves the script's host through this very lookup,
            // so a child the scene no longer resolves would rez into a null
            // host; the run fails here instead of recording it.
            Require(
                h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            Require(root.ParentGroup.PrimCount == 2, "the linkset did not take the child");
            // The filler first, to a completed slice: the asker's code 12 and
            // 10001 verdicts read the group's sum, and the sum's positive half
            // is this script's. Waiting alone is not enough — the slice's
            // AddExecutionTime runs after the runstate change the pump sees —
            // so the pump waits for the engine's own reading, and the reading
            // is the one PhloxEngine.GetScriptExecutionTime sums (2221-2232).
            UUID filler = h.RezScriptInto(child, FillerScript);
            var fillerTap = new EventTap(h, filler);
            if (
                !fillerTap.PumpUntil(
                    () => h.RunStateOf(filler) == "Waiting" && AccountingExecMs(h, filler) > 0.0,
                    Cap
                )
            )
            {
                throw new InvalidOperationException(
                    "the filler script never completed a slice: "
                        + h.Diagnose(filler)
                        + DiagnoseLoader(h.Loader, filler)
                );
            }
            WriteSection(
                sb,
                h,
                "linkset",
                AccountingScript,
                root,
                () => RunDetailsScript(h, root, AccountingScript, AccountingCases.Length));
        }

        // ── stopped: a completed filler, a running asker and a script rezzed
        //    with the Running flag off, all three held by the engine ──
        using (var h = DetailsHarness(yengine))
        {
            var part = AddDetailsPrim(h, "AcctStopped", Source, Vector3.One);
            // The filler first, to a completed slice, as the solo section's:
            // the asker reads code 12 mid its own handler and the verdict rides
            // the filler's completed run on both sides.
            UUID filler = h.RezScriptInto(part, FillerScript);
            var fillerTap = new EventTap(h, filler);
            if (
                !fillerTap.PumpUntil(
                    () => h.RunStateOf(filler) == "Waiting" && AccountingExecMs(h, filler) > 0.0,
                    Cap
                )
            )
            {
                throw new InvalidOperationException(
                    "the stopped filler script never completed a slice: "
                        + h.Diagnose(filler)
                        + DiagnoseLoader(h.Loader, filler)
                );
            }
            UUID stopped = RezAccountingStopped(h, part);
            // The load is asynchronous; the section's premise is that the
            // engine holds the stopped script by the time the asker reads.
            var stoppedTap = new EventTap(h, stopped);
            if (!stoppedTap.PumpUntil(() => h.Engine.HasScript(stopped, out _), Cap))
            {
                throw new InvalidOperationException(
                    "the stopped script was never held: "
                        + h.Diagnose(stopped)
                        + DiagnoseLoader(h.Loader, stopped)
                );
            }
            Require(
                !h.Engine.HasScript(stopped, out bool stoppedRunning) || !stoppedRunning,
                "the stopped script is running, so the section is not the stopped shape");
            WriteSection(
                sb,
                h,
                "stopped",
                AccountingScript,
                part,
                () => RunDetailsScript(h, part, AccountingScript, AccountingCases.Length));
        }

        // ── noscript: the asker on one prim, about a prim with no items ──
        using (var h = DetailsHarness(yengine))
        {
            var asker = AddDetailsPrim(h, "AcctAsker", Source, Vector3.One);
            var empty = AddDetailsPrim(h, "AcctEmpty", AcctEmptyId, Vector3.One);
            WriteSection(
                sb,
                h,
                "noscript",
                NoscriptScript,
                empty,
                () => RunDetailsScript(h, asker, NoscriptScript, NoscriptCases.Length));
        }

        // ── avatar: a standing presence with no attachments ──
        using (var h = DetailsHarness(yengine))
        {
            var part = AddDetailsPrim(h, "AcctAvatarHost", Source, Vector3.One);
            var presence = SceneHelpers.AddScenePresence(h.Scene, AcctAvatarId);
            presence.AbsolutePosition = PrimAt;
            presence.Rotation = Quaternion.Identity;
            WriteSection(
                sb,
                h,
                "avatar",
                AvatarAccountingScript,
                part,
                () => RunDetailsScript(
                    h, part, AvatarAccountingScript, AvatarAccountingCases.Length));
            Line(sb, "avatar " + AcctAvatarId);
        }

        return sb.ToString();
    }

    /// <summary>
    /// Add a script item with the Running flag false and rez it through the
    /// engine exactly as the harness's flag overload does (SchedulerHarness.cs
    /// 258-268): the item first, the flag set, then OnRezScript. The pin loads
    /// and holds such a script and posts no state_entry
    /// (PhloxExecutionScheduler.cs 395-405).
    /// </summary>
    private static UUID RezAccountingStopped(SchedulerHarness h, SceneObjectPart part)
    {
        var item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService,
            part,
            AcctStoppedItemId,
            AcctStoppedAssetId,
            "acct-stopped",
            AcctStoppedSource
        );
        item.ScriptRunning = false;
        var rez = h.Engine.GetType().GetMethod(
            "OnRezScript",
            BindingFlags.NonPublic | BindingFlags.Instance
        );
        Require(rez != null, "OnRezScript is not reachable on the engine");
        rez!.Invoke(
            h.Engine,
            new object[] { part.LocalId, item.ItemID, AcctStoppedSource, 0, false, h.Engine.Name, 0 }
        );
        return item.ItemID;
    }

    /// <summary>
    /// The engine's own reading of one script's decaying execution time — the
    /// field `PhloxEngine.GetScriptExecutionTime` sums (2221-2232) through
    /// `Interpreter.GetExecutionTime` (Interpreter.cs 153). Zero while the
    /// scheduler holds no instance for the item.
    /// </summary>
    private static double AccountingExecMs(SchedulerHarness h, UUID item)
    {
        var script = ExeScheduler(h).FindScript(item);
        return script == null ? 0.0 : script.GetExecutionTime();
    }
}