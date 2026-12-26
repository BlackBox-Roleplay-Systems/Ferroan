// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// prim-media.txt: Q490's prim media recording (P4.G10.4), one run per section
// on the pin's Phlox engine. The row's six functions are
// `llSetPrimMediaParams`, `llSetLinkMedia`, `llGetPrimMediaParams`,
// `llGetLinkMedia`, `llClearPrimMedia` and `llClearLinkMedia`
// (LSLSystemAPI.cs 14878-14913 at Pin10 7dbaf74dd6, the three helpers at
// 14917-15043), and every line of the recording is one of four kinds.
//
//   `said <channel> <hex>`   what the script observed, one line per case, in
//     the order the engine spoke them. Every case says its name and then the
//     answer: an integer answer as `(string)` of the status the pin's body
//     returns (0, 1000, 1003), and a list answer as `J(...)`, the script's own
//     renderer — every element escaped through `llEscapeURL` and joined with a
//     comma, so an empty answer reads as the empty text and an empty element
//     inside a non-empty one is a comma with nothing between it and its
//     neighbour. The escaping is the script's, not the row's, and it is what
//     makes the line unambiguous: `llEscapeURL` escapes every comma an element
//     carries, so a comma in the line is always a separator and the element
//     count is the comma count plus one.
//   `root …` / `child …`    the stored state of the two prims after the run,
//     read off the parts themselves rather than through the script: `sides`
//     the count `GetNumberOfSides` gives, one `media <face>` line per face
//     below it (`null`, or the fifteen fields of the stored `MediaEntry`),
//     `flags` the `MediaFlags` bit of every face in one comma-separated line
//     (`SetPartMediaFlags`, MoapModule.cs 222-230), and `mediaurl` the part's
//     `x-mv:` version (UpdateMediaUrl, 565-586). These are the row's live
//     clause — "the bot fetches the media through ObjectMedia on both
//     servers" — recorded at the source the fetch reads, so a script that
//     answered correctly and stored something else fails the compare.
//   `queue <count>`         the events the run left in the script's own queue,
//     zero in all three sections, and the reason is the pin's own gate rather
//     than Ferroan's gap. `SetMediaEntry` ends with
//     `TriggerScriptChangedEvent(Changed.MEDIA)` (MoapModule.cs 202), and that
//     body posts only when the part's `ScriptEvents` carries the `changed` bit
//     (SceneObjectPart.cs 4748-4754, the gate at 4752); the bit is the
//     aggregation of the script's own subscriptions
//     (`aggregateScriptEvents` 5451-5463, the field's only write a reset), and
//     none of the three scripts subscribes to anything. Ferroan posts no changed
//     event at all yet (docs/found/Q609.md), so the zero is the same on both
//     sides and the replay asserts it.
//   `run-state <state>`     the script's state when the run stopped, `Waiting`.
//
// The file's lines, in order: `pin`, then for each of the three sections
// `section`, `engine`, `script` (the SHA-256 of that section's .lsl), the
// section's `said` lines, its `root`/`child` state lines, `queue` and
// `run-state`. `prim-media.sha256` is the SHA-256 of `prim-media.txt` alone
// (Q432). The three .lsl files are the scripts. The Rust compare in
// crates/ferroan-scene/src/frame/tests/prim_media_replay.rs replays the three
// sections through the region-start path and compares every line.
//
// The three sections are:
//
// - solo: one prim, the script in it. Each `PRIM_MEDIA_*` code is set and read
//   back in one call each (the fifteen-code list and the fifteen-code read),
//   the read is repeated in a second order to prove the answer follows the
//   request and not a fixed one, a face past the side count answers 1003 and
//   the empty list, a negative face that is not `ALL_SIDES` answers 1003 for
//   the clear, an unknown code answers 1000 for the set and empties the whole
//   answer for the get, a one-element list drops its trailing code and stores
//   the default entry, an empty list stores the default entry, the set's
//   unknown code stores nothing the walk already wrote on a face that holds a
//   known entry, the two permission codes truncate to the low byte (300 reads
//   44 and −1 reads 255),
//   `PRIM_MEDIA_ALT_IMAGE_ENABLE` reads 0 whatever was stored — the pin's own
//   literal at 14935, which YEngine carries too (LSL_Api.cs 12847-12849,
//   "Not implemented") — and the section ends by storing 1 on a face and
//   leaving it there, so the state lines carry the `alt=1` the read answered 0
//   for; the whitelist is stored split and trimmed and read back escaped and
//   joined with ", ", and `ALL_SIDES` clears every face.
// - link: the same two prims as Q557's linkset sections with the script in the
//   root. `LINK_THIS` and `LINK_ROOT` reach the root, the number 2 reaches the
//   child, `LINK_SET` over two prims and the number 3 past the count answer
//   1003 for the set and the clear and the empty list for the get,
//   `LINK_ALL_OTHERS` reaches the one child, and the clear's `ALL_SIDES` works
//   through the link form.
// - child: the same linkset with the script in the child, so the prim form's
//   `m_host` is the child and not the root. It seeds a URL on the root through
//   `LINK_ROOT`, reads it back, clears the root through `LINK_ROOT` with
//   `ALL_SIDES`, and then reads the child's own face — still holding the URL
//   the child set for itself, which is what proves the clear went to the root
//   and the prim form follows the caller.
//
// Every section rezzes at its own random asset and item id through
// `SchedulerHarness.RezScriptInto`, and nothing in the recording reads either,
// so no id is pinned here; the loader's bytecode disk cache keys by the asset
// id alone (PhloxScriptLoader.cs 622-668) and a random id per section is what
// keeps the three sections' scripts from starting each other's bytecode. The
// two prim UUIDs are pinned because the recording's state lines are keyed by
// the part they name.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PrimMediaSet : RecordingSet
    {
        public override string Name => "prim-media";

        public override string Record(string revision, bool yengine) => RunPrimMedia(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("prim-media-solo.lsl", PmSoloScript),
                ("prim-media-link.lsl", PmLinkScript),
                ("prim-media-child.lsl", PmChildScript),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ────────────

    // The two prims of the linkset sections, and the solo section's prim,
    // which is the root.
    private static readonly UUID PmRoot = new("00000000-0000-0000-0000-000049000001");
    private static readonly UUID PmChild = new("00000000-0000-0000-0000-000049000002");

    // The channel-0 says every section's script produces, which is also its
    // case count: the six functions shout nothing, so a DEBUG_CHANNEL line
    // fails the run. `RunPmSection` counts the `llSay(0,` occurrences in the
    // script it is about to run and refuses a count that disagrees, so a case
    // added to a script without its number fails the generate rather than
    // recording a short run.
    private const int PmSoloCases = 23;
    private const int PmLinkCases = 16;
    private const int PmChildCases = 9;

    // The script renderer every section's script opens with. The loop variable
    // is declared ahead of the loop: the pin's grammar takes an expression
    // statement, not a declaration, as a for-initializer (LSL.g4's forStmt, the
    // fact Q505 recorded and Q476's set carries in its own renderer's comment).
    private const string PmRenderer =
        "string J(list l)\n{\n"
        + "    string s = \"\";\n"
        + "    integer n = llGetListLength(l);\n"
        + "    integer i;\n"
        + "    for (i = 0; i < n; i++)\n"
        + "    {\n"
        + "        if (i > 0) s += \",\";\n"
        + "        s += llEscapeURL(llList2String(l, i));\n"
        + "    }\n"
        + "    return s;\n"
        + "}\n\n";

    // The fifteen codes in the pin's own numeric order, and the same fifteen
    // rotated by one, which is the order `get_all_shifted` asks for.
    private const string PmAllCodes =
        "PRIM_MEDIA_ALT_IMAGE_ENABLE, PRIM_MEDIA_CONTROLS, PRIM_MEDIA_CURRENT_URL, "
        + "PRIM_MEDIA_HOME_URL, PRIM_MEDIA_AUTO_LOOP, PRIM_MEDIA_AUTO_PLAY, "
        + "PRIM_MEDIA_AUTO_SCALE, PRIM_MEDIA_AUTO_ZOOM, PRIM_MEDIA_FIRST_CLICK_INTERACT, "
        + "PRIM_MEDIA_WIDTH_PIXELS, PRIM_MEDIA_HEIGHT_PIXELS, PRIM_MEDIA_WHITELIST_ENABLE, "
        + "PRIM_MEDIA_WHITELIST, PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL";

    private const string PmShiftedCodes =
        "PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_ALT_IMAGE_ENABLE, PRIM_MEDIA_CONTROLS, "
        + "PRIM_MEDIA_WIDTH_PIXELS, PRIM_MEDIA_WHITELIST, PRIM_MEDIA_CURRENT_URL, "
        + "PRIM_MEDIA_HOME_URL, PRIM_MEDIA_AUTO_LOOP, PRIM_MEDIA_AUTO_SCALE, "
        + "PRIM_MEDIA_AUTO_ZOOM, PRIM_MEDIA_FIRST_CLICK_INTERACT, PRIM_MEDIA_HEIGHT_PIXELS, "
        + "PRIM_MEDIA_WHITELIST_ENABLE, PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL";

    // The one prim's fifteen code-and-value pairs, in the pin's numeric order.
    // The URL carries a space and a query so the whitelist's escaping and the
    // entry's own text are both visible, and the two permission values are past
    // a byte and negative so the `(byte)(int)` cast at 15008-15012 shows.
    //
    // The whitelist carries a space on each side of its one comma because 15005
    // splits the element on `,` and 15007 `.Trim()`s every part before storing
    // the array. With no space beside the comma the split and the trim answer
    // the same two strings, so a port that dropped the trim at 15007 would
    // record the very bytes one that kept it does and the replay could not tell
    // them apart; with the spaces the trim is load-bearing, and dropping it
    // would leave the stored entries carrying their spaces into the escaped
    // join at 14950-14955. The pin trims, so the recorded entries are the
    // trimmed ones either way and this moves no observation — only the script
    // source's own hash, which the section's `script` line ties it to.
    private const string PmAllPairs =
        "PRIM_MEDIA_ALT_IMAGE_ENABLE, 1, PRIM_MEDIA_CONTROLS, 2, "
        + "PRIM_MEDIA_CURRENT_URL, \"http://a.example/x y?z=1&v=2\", "
        + "PRIM_MEDIA_HOME_URL, \"http://b.example/home\", PRIM_MEDIA_AUTO_LOOP, 1, "
        + "PRIM_MEDIA_AUTO_PLAY, 1, PRIM_MEDIA_AUTO_SCALE, 0, PRIM_MEDIA_AUTO_ZOOM, 1, "
        + "PRIM_MEDIA_FIRST_CLICK_INTERACT, 1, PRIM_MEDIA_WIDTH_PIXELS, 512, "
        + "PRIM_MEDIA_HEIGHT_PIXELS, 256, PRIM_MEDIA_WHITELIST_ENABLE, 1, "
        + "PRIM_MEDIA_WHITELIST, \"http://c.example/one , http://d.example/two three\", "
        + "PRIM_MEDIA_PERMS_INTERACT, 300, PRIM_MEDIA_PERMS_CONTROL, 7";

    private static string PmSay(string name, string expr) =>
        "        llSay(0, \"" + name + " \" + " + expr + ");\n";

    // The solo section's script: one prim, and the twenty-three media calls its
    // twenty cases make. Every list literal stays on one line, and the
    // section's `script` line ties it to that source's hash.
    private static readonly string PmSoloScript =
        PmRenderer
        + "default\n{\n    state_entry()\n    {\n"
        + PmSay("sides", "(string)llGetNumberOfSides()")
        + PmSay("get_before", "J(llGetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_AUTO_PLAY]))")
        + PmSay("set_past_face", "(string)llSetPrimMediaParams(6, [PRIM_MEDIA_AUTO_PLAY, 1])")
        + PmSay("get_past_face", "J(llGetPrimMediaParams(6, [PRIM_MEDIA_AUTO_PLAY]))")
        + PmSay("clear_neg_face", "(string)llClearPrimMedia(-2)")
        + PmSay("set_bad_code", "(string)llSetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY, 1, 99, 2])")
        + PmSay("get_bad_code", "J(llGetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY, 99]))")
        + "        list all = [" + PmAllPairs + "];\n"
        + PmSay("set_all", "(string)llSetPrimMediaParams(0, all)")
        + PmSay("get_all", "J(llGetPrimMediaParams(0, [" + PmAllCodes + "]))")
        + PmSay("get_all_shifted", "J(llGetPrimMediaParams(0, [" + PmShiftedCodes + "]))")
        // The `default` arm's no-store, observed on a face that already holds a
        // known entry: 15016 returns before the store at 15020, so the width the
        // walk wrote before it met 99 never reaches the part and the fifteen
        // codes read back as they did. `set_bad_code` above cannot show this —
        // it runs on a face with no entry, where storing the partial walk and
        // discarding it both answer the default — and a port that stored the
        // partial would answer 7 here and 512 in `get_all`.
        + PmSay(
            "set_width_then_bad",
            "(string)llSetPrimMediaParams(0, [PRIM_MEDIA_WIDTH_PIXELS, 7, 99, 2])")
        + PmSay("get_all_after_bad", "J(llGetPrimMediaParams(0, [" + PmAllCodes + "]))")
        + PmSay("set_odd", "(string)llSetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY])")
        + PmSay(
            "get_odd_face",
            "J(llGetPrimMediaParams(1, [PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_WIDTH_PIXELS]))")
        + PmSay("set_empty", "(string)llSetPrimMediaParams(2, [])")
        + PmSay(
            "get_empty_face",
            "J(llGetPrimMediaParams(2, [PRIM_MEDIA_AUTO_PLAY, PRIM_MEDIA_WHITELIST]))")
        + "        list perms = [PRIM_MEDIA_PERMS_INTERACT, 300, PRIM_MEDIA_PERMS_CONTROL, -1];\n"
        + "        llSetPrimMediaParams(3, perms);\n"
        + PmSay(
            "get_perms",
            "J(llGetPrimMediaParams(3, [PRIM_MEDIA_PERMS_INTERACT, PRIM_MEDIA_PERMS_CONTROL]))")
        + "        list alt = [PRIM_MEDIA_ALT_IMAGE_ENABLE, 1];\n"
        + "        llSetPrimMediaParams(4, alt);\n"
        + PmSay("get_alt", "J(llGetPrimMediaParams(4, [PRIM_MEDIA_ALT_IMAGE_ENABLE]))")
        + PmSay("clear_face", "(string)llClearPrimMedia(0)")
        + PmSay("get_cleared", "J(llGetPrimMediaParams(0, [PRIM_MEDIA_AUTO_PLAY]))")
        + "        llSetPrimMediaParams(4, [PRIM_MEDIA_AUTO_PLAY, 1]);\n"
        + "        llSetPrimMediaParams(5, [PRIM_MEDIA_AUTO_LOOP, 1]);\n"
        + PmSay("clear_all_sides", "(string)llClearPrimMedia(ALL_SIDES)")
        + PmSay(
            "get_after_all",
            "J(llGetPrimMediaParams(4, [PRIM_MEDIA_AUTO_PLAY])) + \"/\" + J(llGetPrimMediaParams(5, [PRIM_MEDIA_AUTO_LOOP]))")
        // The alt image's stored half, left stored: the write at 14987-14989 and
        // the read's literal at 14935 are the two halves of one divergence, and
        // a recording that shows only the read cannot say what the part holds.
        // Every earlier case of this code is cleared by `clear_all_sides` above,
        // so this is the one entry whose `alt=` the state lines carry.
        + "        llSetPrimMediaParams(5, [PRIM_MEDIA_ALT_IMAGE_ENABLE, 1]);\n"
        + PmSay("get_alt_stored", "J(llGetPrimMediaParams(5, [PRIM_MEDIA_ALT_IMAGE_ENABLE]))")
        + "    }\n}\n";

    // The link section's script: the same two prims with the script in the
    // root, so `LINK_ROOT` and `LINK_THIS` are the caller's part and the number
    // 2 is the child.
    private static readonly string PmLinkScript =
        PmRenderer
        + "default\n{\n    state_entry()\n    {\n"
        + PmSay("sides", "(string)llGetNumberOfSides()")
        + PmSay("set_root_this", "(string)llSetLinkMedia(LINK_THIS, 0, [PRIM_MEDIA_AUTO_PLAY, 1])")
        + PmSay(
            "set_root_const",
            "(string)llSetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL, \"http://root.example/r\"])")
        + PmSay(
            "set_child",
            "(string)llSetLinkMedia(2, 0, [PRIM_MEDIA_CURRENT_URL, \"http://child.example/c\", PRIM_MEDIA_AUTO_LOOP, 1])")
        + PmSay("set_set_multi", "(string)llSetLinkMedia(LINK_SET, 0, [PRIM_MEDIA_AUTO_PLAY, 1])")
        + PmSay(
            "set_all_others",
            "(string)llSetLinkMedia(LINK_ALL_OTHERS, 0, [PRIM_MEDIA_AUTO_PLAY, 1])")
        + PmSay("set_past_count", "(string)llSetLinkMedia(3, 0, [PRIM_MEDIA_AUTO_PLAY, 1])")
        + PmSay(
            "get_child",
            "J(llGetLinkMedia(2, 0, [PRIM_MEDIA_CURRENT_URL, PRIM_MEDIA_AUTO_LOOP]))")
        + PmSay("get_root", "J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL]))")
        + PmSay("get_set_multi", "J(llGetLinkMedia(LINK_SET, 0, [PRIM_MEDIA_AUTO_PLAY]))")
        + PmSay("get_past_count", "J(llGetLinkMedia(3, 0, [PRIM_MEDIA_AUTO_PLAY]))")
        + PmSay("clear_child", "(string)llClearLinkMedia(2, 0)")
        + PmSay("get_child_cleared", "J(llGetLinkMedia(2, 0, [PRIM_MEDIA_CURRENT_URL]))")
        + PmSay("clear_set_multi", "(string)llClearLinkMedia(LINK_SET, 0)")
        + PmSay("clear_root_all", "(string)llClearLinkMedia(LINK_ROOT, ALL_SIDES)")
        + PmSay("get_root_cleared", "J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL]))")
        + "    }\n}\n";

    // The child section's script: the same linkset with the script in the
    // child, so the prim form's host is the child.
    private static readonly string PmChildScript =
        PmRenderer
        + "default\n{\n    state_entry()\n    {\n"
        + PmSay("sides", "(string)llGetNumberOfSides()")
        + PmSay(
            "set_prim",
            "(string)llSetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL, \"http://child-prim.example/p\"])")
        + PmSay("get_prim", "J(llGetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL]))")
        + PmSay(
            "seed_root",
            "(string)llSetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL, \"http://root-seed.example/s\"])")
        + PmSay("get_link_root", "J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL]))")
        + PmSay("get_link_set", "J(llGetLinkMedia(LINK_SET, 0, [PRIM_MEDIA_CURRENT_URL]))")
        + PmSay("clear_link_root", "(string)llClearLinkMedia(LINK_ROOT, ALL_SIDES)")
        + PmSay("get_prim_after", "J(llGetPrimMediaParams(0, [PRIM_MEDIA_CURRENT_URL]))")
        + PmSay("get_root_cleared", "J(llGetLinkMedia(LINK_ROOT, 0, [PRIM_MEDIA_CURRENT_URL]))")
        + "    }\n}\n";

    // ── The runs ──────────────────────────────────────────────────────────────

    private static string RunPrimMedia(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunPmSection(sb, yengine, "solo", PmSoloScript, PmSoloCases, (h, root, _) => root);
        RunPmSection(sb, yengine, "link", PmLinkScript, PmLinkCases, (h, root, child) => root);
        RunPmSection(sb, yengine, "child", PmChildScript, PmChildCases, (h, root, child) => child);
        return sb.ToString();
    }

    /// <summary>
    /// One section: the two prims as pinned parts, the link between them for
    /// the two linkset sections, the script rezzed into <paramref name="pick"/>,
    /// the pump, and every line the recording holds. The pump is the harness's
    /// own and not the tap's, for the reason Q557's set records: this recording
    /// says what the script said and what the parts hold, and nothing about
    /// when an event arrived, so the tap is kept for its queue read alone.
    /// </summary>
    private static void RunPmSection(
        StringBuilder sb,
        bool yengine,
        string section,
        string script,
        int caseCount,
        Func<SchedulerHarness, SceneObjectPart, SceneObjectPart, SceneObjectPart> pick)
    {
        int says = script.Split("llSay(0,").Length - 1;
        Require(says == caseCount,
            $"the {section} script says {says} lines and the case count is {caseCount}");
        // The compiler's own verdict first, as Q557's set takes it: a script
        // that does not compile never reaches an interpreter, and the loader
        // drops the load to the engine's log, which the run cannot see — the
        // first run of this set stopped with `pendingLoads=0
        // waitingForCompile=0 loadedScripts=0 allScripts=0 interpreter=none`
        // and nothing else, because the harness's own diagnostic reads its item
        // off the harness prim and so says `invItem=MISSING` about a section
        // whose part it never looked at.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        using var h = PmHarness(yengine);
        var root = PmPart(PmRoot, PrimName);
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = PrimAt;
        var child = PmPart(PmChild, "Child");
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        // OnRezScript resolves the script's host through the scene's own lookup
        // (PhloxEngine.cs 807), so a part the scene no longer resolves after the
        // link would rez into a null host; the link runs first and the child's
        // liveness is required before the rez, as Q557's set does.
        rootGroup.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        var host = pick(h, root, child);
        UUID item = h.RezScriptInto(host, script);
        var tap = new EventTap(h, item);
        bool settled = h.PumpUntil(
            () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
            Cap);
        Require(settled, "the " + section + " script did not finish: " + PmView(h, item, host));
        PmWrite(sb, h, tap, item, section, script, caseCount, ("root", root), ("child", child));
    }

    /// <summary>
    /// What a stopped section's part and the engine say about it, for the
    /// failure message. <see cref="SchedulerHarness.Diagnose"/> reads its item
    /// off the harness's own prim, so its <c>invItem</c> is `MISSING` for every
    /// section of this set — all three rez into a part the harness does not own
    /// — and this puts the host's own inventory beside it: the item's presence,
    /// its asset id and its name, which is what tells a load the engine never
    /// took from a load it took and dropped.
    /// </summary>
    private static string PmView(SchedulerHarness h, UUID item, SceneObjectPart host)
    {
        var stored = host.Inventory.GetInventoryItem(item);
        return "host=" + host.Name
           + " hostLocalId=" + host.LocalId
           + " resolved=" + (h.Scene.GetSceneObjectPart(host.LocalId) is not null)
           + " invItem=" + (stored is null
               ? "MISSING"
               : $"present asset={stored.AssetID} name={stored.Name}")
           + " " + h.Diagnose(item);
    }

    /// <summary>
    /// The harness every section runs on: the chat throttle's config the said
    /// runs use, the ChatModule that records every llSay, and the pin's own
    /// <c>MoapModule</c> — without which all six bodies answer the pin's
    /// null-module case and the recording holds none of the row. Each of the
    /// three helpers asks <c>World?.RequestModuleInterface&lt;IMoapModule&gt;()</c>
    /// (LSLSystemAPI.cs 14922, 14974, 15030) and returns 1004 or the empty list
    /// when the scene holds none, so the first run of this set recorded 1004 for
    /// every write and the empty list for every read: a recording of the
    /// module's absence, which every case of it passes and none of them tests.
    /// The require below is what stops that from recording quietly again.
    /// <para>
    /// The module needs no <c>[MediaOnAPrim]</c> section to serve the three
    /// methods: <c>m_isEnabled</c> starts true (55) and only a section that
    /// exists and says <c>Enabled = false</c> clears it (62-67), and
    /// <c>GetMediaEntry</c>, <c>SetMediaEntry</c> and <c>ClearMediaEntry</c>
    /// (140-211) read and write the part's own shape without touching
    /// <c>m_scene</c>. <c>SceneHelpers.SetupSceneModules</c> runs the region's
    /// four calls over it, so <c>AddRegion</c> registers the interface the
    /// bodies request and <c>RegionLoaded</c>'s two subscriptions stay unused —
    /// no caps registration and no part copy happens in a section.
    /// </para>
    /// </summary>
    private static SchedulerHarness PmHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        var moap = new MoapModule();
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule(), moap);
        var registered = h.Scene
            .RequestModuleInterface<OpenSim.Region.Framework.Interfaces.IMoapModule>();
        Require(ReferenceEquals(registered, moap),
            "the scene holds no IMoapModule, so all six bodies would answer the pin's null-module case");
        return h;
    }

    private static SceneObjectPart PmPart(UUID uuid, string name) =>
        new(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
        };

    /// <summary>
    /// The section's lines after the pump: the engine, the script's hash, every
    /// say, then the two parts' stored state, the queue and the run state. The
    /// run must have said exactly the case count on channel 0, said nothing on
    /// the debug channel — none of the six shouts, so a line there is a
    /// refusal the recording does not expect — and be `Waiting`.
    /// </summary>
    private static void PmWrite(
        StringBuilder sb,
        SchedulerHarness h,
        EventTap tap,
        UUID item,
        string section,
        string script,
        int caseCount,
        params (string Label, SceneObjectPart Part)[] parts)
    {
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.RunStateOf(item);
        Require(status == "Waiting", $"the {section} script is {status}");
        int said = h.SaidOn.Count(s => s.Channel == 0);
        Require(said == caseCount, $"the {section} script said {said} lines, not {caseCount}");
        int debug = h.SaidOn.Count(s => s.Channel == DebugChannel);
        Require(debug == 0, $"the {section} script said {debug} DEBUG_CHANNEL lines");

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in h.SaidOn)
        {
            Require(channel == 0, "the " + section + " script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        foreach (var (label, part) in parts)
        {
            PmWritePart(sb, label, part);
        }
        Line(sb, "queue " + tap.Queue().Count);
        Line(sb, "run-state " + status);
    }

    /// <summary>
    /// One part's stored media state: the side count, every face's entry, the
    /// `MediaFlags` bits and the version. The face loop stops at the side
    /// count, so a stored list longer than it is not recorded — the pin's own
    /// `GetMediaEntry` and the capability's get both read through the count.
    /// </summary>
    private static void PmWritePart(StringBuilder sb, string label, SceneObjectPart part)
    {
        int sides = part.GetNumberOfSides();
        Line(sb, label + " sides " + sides);
        PrimitiveBaseShape.MediaList media = part.Shape.Media;
        for (int face = 0; face < sides; face++)
        {
            MediaEntry me = media != null && face < media.Count ? media[face] : null;
            Line(sb, label + " media " + face + " " + PmEntry(me));
        }
        var flags = new List<string>();
        Primitive.TextureEntry textures = part.Shape.Textures;
        for (int face = 0; face < sides; face++)
        {
            Primitive.TextureEntryFace teFace = textures.GetFace((uint)face);
            flags.Add(teFace != null && teFace.MediaFlags ? "1" : "0");
        }
        Line(sb, label + " flags " + string.Join(",", flags));
        Line(sb, label + " mediaurl " + (part.MediaUrl ?? string.Empty));
    }

    /// <summary>
    /// One stored entry, in the order the pin's own read answers them
    /// (LSLSystemAPI.cs 14928-14960) plus the two fields that read never
    /// reaches — `alt`, which the read answers with the literal 0, and
    /// `wlist`, whose null is the empty answer's other half. The two URL fields
    /// are recorded through `?? string.Empty`, the read's own fallback (14941,
    /// 14942), so a null and an empty URL are one line and the compare does not
    /// depend on what `new MediaEntry()` leaves them at.
    /// </summary>
    private static string PmEntry(MediaEntry me)
    {
        if (me == null)
        {
            return "null";
        }
        var sb = new StringBuilder();
        sb.Append("alt=").Append(me.EnableAlterntiveImage ? "1" : "0");
        sb.Append(" loop=").Append(me.AutoLoop ? "1" : "0");
        sb.Append(" play=").Append(me.AutoPlay ? "1" : "0");
        sb.Append(" scale=").Append(me.AutoScale ? "1" : "0");
        sb.Append(" zoom=").Append(me.AutoZoom ? "1" : "0");
        sb.Append(" controls=").Append((int)me.Controls);
        sb.Append(" current=").Append(Hex(Encoding.UTF8.GetBytes(me.CurrentURL ?? string.Empty)));
        sb.Append(" home=").Append(Hex(Encoding.UTF8.GetBytes(me.HomeURL ?? string.Empty)));
        sb.Append(" click=").Append(me.InteractOnFirstClick ? "1" : "0");
        sb.Append(" height=").Append((int)me.Height);
        sb.Append(" pcontrol=").Append((int)me.ControlPermissions);
        sb.Append(" pinteract=").Append((int)me.InteractPermissions);
        sb.Append(" wlist=").Append(
            me.WhiteList == null
                ? "null"
                : string.Join(",", me.WhiteList.Select(url => Hex(Encoding.UTF8.GetBytes(url ?? string.Empty)))));
        sb.Append(" wenable=").Append(me.EnableWhiteList ? "1" : "0");
        sb.Append(" width=").Append((int)me.Width);
        return sb.ToString();
    }

}