// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// make-notecard.txt: Q537's recording (P4.G19.3, "Make a notecard" —
// osMakeNotecard, both forms), ten sections, one harness each.
//
// The row's oracle names four cases — "a string and a list, a name already
// used, the notecard text read back" — and the pass is this recording at the
// pin, matched by Ferroan. The sections:
//
// - default: the shipped stance, no `[OSSL]` key at all, so the gate's threat
//   maximum is its own default `VeryLow` (OsslGate.cs 93-107) and the call's
//   `OsslCheck(TlHigh, "osMakeNotecard")` (LSLSystemAPI.cs 12215) is refused
//   and the script stops. The section is the stage-2 plan's "an `os*` row
//   records the shipped `[OSSL]` first", and the script says "before" first so
//   the recording carries a line that did run beside the stop.
// - string: `OSFunctionThreatLevel = High` lets the text form through —
//   `osMakeNotecard("made", "hello\nworld")` — and the section reads the
//   stored notecard back the way the pin's own test does
//   (OsMakeNotecardTests.cs `Text`): the item's fields, the asset's fields and
//   the asset's bytes, all recorded as the lines below.
// - list: the list form, `["first", "second line", ""]`, each item's LSL
//   string and a newline (OSSL_Api.cs 2250-2253).
// - mixed: the parity case's list — a string, two integers, a float, a vector,
//   a rotation and a key — whose elements spell the way the pin's
//   `GetLSLStringItem` spells them (LSLList.cs 437-464): the float at six
//   fixed decimals with Halcyon's no-sign-on-zero rule (Encoding.cs 128-133),
//   the tuples likewise, the integers in decimal, the key as its text. An
//   implementation that spelled a float in Rust's shortest form, or joined the
//   tuple with a comma and no space, fails here.
// - name-used: three calls all requesting "made". The prim never loses or
//   replaces an item by a name already in it
//   (SceneObjectPartInventory.cs 1011-1024): the cards take "made", "made 1"
//   and "made 2" in that order, and the recording names all three and reads
//   all three texts back.
// - allow-true: `Allow_osMakeNotecard = true` at `VeryLow` — the per-function
//   line opens the call whatever the threat level (OsslGate.cs's ALL control),
//   the pin's `TheAllowKeyOpensItForTheOwnerBelowTheThreatLevel`.
// - allow-false: the same line `false`, which refuses with the region's own
//   text — `osMakeNotecard disabled in region configuration` (OsslGate.cs
//   213-215) — whatever the threat level.
// - shipped-line: the shipped `Allow_osMakeNotecard` line itself
//   (`osslDefaultEnable.ini`'s `ESTATE_MANAGER,ESTATE_OWNER`, which the
//   region-shipped fixture config carries at its resolved.txt 439): a role
//   list, so the threat level never enters the test (OsslGate.cs 207-211
//   only compares levels for
//   the THREATLEVEL control). The estate forms read the world, and the
//   harness's prim owner — a random UUID (SchedulerHarness.cs 119) — is
//   neither it nor the estate owner, another random UUID the scene setup draws
//   (SceneHelpers.cs 157-158), so the call falls through to the bare
//   `osMakeNotecard permission denied` (OsslGate.cs 241). Ferroan's gate ships
//   `NoWorld` (D229), which grants no role token, so the refusal is the one
//   both sides record and docs/found/Q537.md records the estate-allowed half
//   the way docs/found/Q546.md does.
// - switch-off: the master switch off (`AllowOSFunctions = false`): the pin's
//   `Check` tests the switch before the per-function test (OsslGate.cs
//   123-124) and the call dies with the bare `Check()`'s text — "OSSL
//   Permission Error: All unsafe OSSL funtions disabled", the upstream typo
//   and all (115-119).
// - cut: the cap. The script carries 21,846 three-byte characters as one
//   source literal — 65,538 bytes of contents and 65,539 with the string
//   form's newline — past the 65,536-byte budget the pin's `osUTF8`
//   conversion cuts at (OSSL_Api.cs 2276), so 21,845 whole three-byte
//   characters, 65,535 bytes, survive the cut. The recorded data length is the
//   whole asset's: the header, the decimal cut length, the 65,535 cut bytes and
//   the closing brace — and the digest is over all of them, so a cut one
//   character off fails. The text is one literal and not a built string
//   because Ferroan's engine charges a script's live bytes against a 131,072
//   limit that a built string past the budget peaks past — the section's own
//   comment says why, and docs/found/Q537.md records the engine split.
//
// # The lines
//
// Every section writes the run's lines in the creation set's order —
// `section`, `engine`, the `ossl` stance lines, `script` (the source's SHA-256),
// `asset` (the key the section rezzed with, one per section and not one per
// set for the loader's bytecode cache, as at `CreationAssetPrefix`), every
// `said` line with its channel and bytes, `state`, `status`, `on-run-queue`
// and `queue` — and beside them the inventory the run left:
//
// - `notecards <n>`: the prim's notecard items, filtered by the notecard type
//   and sorted by name the way the pin's own test sorts them
//   (OsMakeNotecardTests.cs `Notecards`) — 0 for every refused section, which
//   is the proof a refusal added nothing.
// - `notecard-name <hex>`: the name every call in the section requested, which
//   the asset keeps even when the item took a suffixed one.
// - `item-ids-ok <true>`: the cards' item ids distinct and non-zero — the
//   random ids `ResetIDs` draws (TaskInventoryItem.cs 163-170), recorded as
//   the verdict the replay recomputes rather than as values.
// - one `card` line per card, fields in order: the index; the name and
//   description as hex; the item's type, inventory type, the five permission
//   masks and the flags in decimal; nine verdicts the pin's own assertions
//   establish and the replay recomputes — owner is the prim's, creator is the
//   owner, parent part is the prim, the creation date fell inside the run, and
//   the asset carries the notecard type, the requested name, the description,
//   the owner as its creator and the item's own non-zero asset id; and the
//   asset's data length and SHA-256 — the text read back
//   (OsMakeNotecardTests.cs `Text`), over the whole Linden document.
//
// The scripts are make-notecard-gated.lsl (the refused sections),
// make-notecard-string.lsl, make-notecard-list.lsl, make-notecard-mixed.lsl,
// make-notecard-name.lsl and make-notecard-cut.lsl; the two gate sections that
// share a source take two asset keys for the cache's reason, as Q546's
// `stamps` and `nostamps` do. The cut section's text is one source literal
// and not a runtime-built string; the section's own comment says why.
//
// `crates/ferroan-scene/src/frame/tests/make_notecard_replay.rs` replays every
// section on the Ferroan frame through the region-start path, reading the
// cards back off the frame's stored scene and the asset bytes off the queue
// the frame handed to its region worker.

using PermissionMask = OpenSim.Framework.PermissionMask;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class MakeNotecardSet : RecordingSet
    {
        public override string Name => "make-notecard";

        public override string Record(string revision, bool yengine) => RunMakeNotecard(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("make-notecard-gated.lsl", MakeNotecardGatedScript),
                ("make-notecard-string.lsl", MakeNotecardStringScript),
                ("make-notecard-list.lsl", MakeNotecardListScript),
                ("make-notecard-mixed.lsl", MakeNotecardMixedScript),
                ("make-notecard-name.lsl", MakeNotecardNameScript),
                ("make-notecard-cut.lsl", MakeNotecardCutScript),
            };
    }

    // ── The scripts ──────────────────────────────────────────────────────────

    // The refused sections' script: "before" is said first so the recording
    // carries a line that did run beside the stop, and "done" is what a refusal
    // must never reach.
    private const string MakeNotecardGatedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osMakeNotecard(\"made\", \"text\");\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The text form. The `\n` in the source is the LSL escape the compiler
    // reads; the body the pin stores is the contents plus a newline of its own
    // (OSSL_Api.cs 2242), which is why the stored text ends "world\n".
    private const string MakeNotecardStringScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        osMakeNotecard(\"made\", \"hello\\nworld\");\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The list form (OsMakeNotecardTests.cs `TheListFormWritesEachItemOnItsOwnLine`).
    private const string MakeNotecardListScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        osMakeNotecard(\"made\", [\"first\", \"second line\", \"\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The parity case's list (OsMakeNotecardTests.cs `ParityCalls`): every
    // element shape `GetLSLStringItem` spells differently.
    private const string MakeNotecardMixedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        osMakeNotecard(\"mixed\", [\"a\", 1, -2, 2.5, <1.0, 2.0, 3.0>, <0.0, 0.0, 0.0, 1.0>, (key)\"00000000-0000-4000-8000-000000000001\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The name already used, twice over: the prim holds none, the first call
    // takes the name, and the next two take the next free suffixes — the pin's
    // `AnExistingNameIsKeptAndTheNewNotecardTakesTheNextFreeName` with its rig
    // pre-add replaced by the first call itself, so both sides run one source.
    private const string MakeNotecardNameScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        osMakeNotecard(\"made\", \"already here\");\n"
        + "        osMakeNotecard(\"made\", \"one\");\n"
        + "        osMakeNotecard(\"made\", [\"two\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The cap's case. The pin's own test builds its over-length text at run
    // time (OsMakeNotecardTests.cs `ALongTextIsStoredAsTheOsslImplementation`,
    // the doubling the first recording of this section carried), and the pin's
    // Phlox accepts that: its memory accounting counts net deltas
    // (MemoryInfo.ReplaceStored adds CalcSizeOf(lNew) minus CalcSizeOf(lOld),
    // VM/MemoryInfo.cs 59-67), so the transient peak of a concat never counts.
    // Ferroan's engine is the pinned SLua executor, which charges the script's
    // live bytes against its limit — 131,072 by default (Executor.h 24's
    // kDefaultMemoryLimit, the same number the pin's Phlox carries as
    // MemoryInfo.MAX_MEMORY 0x20000) — and any runtime-built string past the
    // 65,536-byte budget peaks near twice its size while the last concat holds
    // both the old text and the new, so the doubling faults "not enough
    // memory" there. One source literal carries the same over-budget text
    // inside the engine's accounting — charged once as part of the image, no
    // runtime peak — and the recorded card is byte-identical either way: both
    // bodies run past the budget and both cut at the same character boundary,
    // 21,845 whole three-byte characters, 65,535 bytes inside the 65,616-byte
    // document with the same digest, so only the script's hash line moves with
    // the source.
    private static string MakeNotecardCutScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        osMakeNotecard(\"made\", \"" + new string('日', 21846) + "\");\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // ── The asset keys ───────────────────────────────────────────────────────

    // The key each section rezzes with (Q546's `CreationAssetPrefix`, for the
    // same reason: the loader's bytecode cache is a file keyed on the asset id
    // under a folder every harness of this assembly shares, and `PerformLoad`
    // tries that cache before it compiles — two sections on one key would have
    // the second start the first's compiled script). The gate's stop shout
    // names the key, so a refusal's shout carries this run's id and not a
    // constant, and the replay drives the key its section recorded.
    private const string MakeNotecardAssetPrefix = "00000000-0000-0000-0000-00000537";

    private static UUID MakeNotecardAsset(int section) =>
        new(MakeNotecardAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunMakeNotecard(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        RunMakeNotecardSection(
            sb, yengine, "default", null, new[] { "(shipped)" },
            MakeNotecardGatedScript, MakeNotecardAsset(1), expectStop: true,
            expectedCards: 0, requestedName: null);
        RunMakeNotecardSection(
            sb, yengine, "string", HighThreat, new[] { "OSFunctionThreatLevel = High" },
            MakeNotecardStringScript, MakeNotecardAsset(2), expectStop: false,
            expectedCards: 1, requestedName: "made");
        RunMakeNotecardSection(
            sb, yengine, "list", HighThreat, new[] { "OSFunctionThreatLevel = High" },
            MakeNotecardListScript, MakeNotecardAsset(3), expectStop: false,
            expectedCards: 1, requestedName: "made");
        RunMakeNotecardSection(
            sb, yengine, "mixed", HighThreat, new[] { "OSFunctionThreatLevel = High" },
            MakeNotecardMixedScript, MakeNotecardAsset(4), expectStop: false,
            expectedCards: 1, requestedName: "mixed");
        RunMakeNotecardSection(
            sb, yengine, "name-used", HighThreat, new[] { "OSFunctionThreatLevel = High" },
            MakeNotecardNameScript, MakeNotecardAsset(5), expectStop: false,
            expectedCards: 3, requestedName: "made");
        RunMakeNotecardSection(
            sb, yengine, "allow-true", AllowTrue,
            new[] { "OSFunctionThreatLevel = VeryLow", "Allow_osMakeNotecard = true" },
            MakeNotecardStringScript, MakeNotecardAsset(6), expectStop: false,
            expectedCards: 1, requestedName: "made");
        RunMakeNotecardSection(
            sb, yengine, "allow-false", AllowFalse,
            new[] { "OSFunctionThreatLevel = VeryLow", "Allow_osMakeNotecard = false" },
            MakeNotecardGatedScript, MakeNotecardAsset(7), expectStop: true,
            expectedCards: 0, requestedName: null);
        RunMakeNotecardSection(
            sb, yengine, "shipped-line", ShippedLine,
            new[] { "Allow_osMakeNotecard = ESTATE_MANAGER,ESTATE_OWNER" },
            MakeNotecardGatedScript, MakeNotecardAsset(8), expectStop: true,
            expectedCards: 0, requestedName: null);
        RunMakeNotecardSection(
            sb, yengine, "switch-off", SwitchOff,
            new[] { "OSFunctionThreatLevel = High", "AllowOSFunctions = false" },
            MakeNotecardGatedScript, MakeNotecardAsset(9), expectStop: true,
            expectedCards: 0, requestedName: null);
        RunMakeNotecardSection(
            sb, yengine, "cut", HighThreat, new[] { "OSFunctionThreatLevel = High" },
            MakeNotecardCutScript, MakeNotecardAsset(10), expectStop: false,
            expectedCards: 1, requestedName: "made");
        return sb.ToString();
    }

    // The stances, as the config callback and the recorded `ossl` lines carry
    // them. `IConfig.Set` answers nothing, so a two-key stance is two
    // statements (Creation.cs `RunCreationAllow`).
    private static void HighThreat(IConfigSource cfg) =>
        cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "High");

    private static void AllowTrue(IConfigSource cfg)
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "VeryLow");
        ossl.Set("Allow_osMakeNotecard", "true");
    }

    private static void AllowFalse(IConfigSource cfg)
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "VeryLow");
        ossl.Set("Allow_osMakeNotecard", "false");
    }

    // The shipped line itself: the estate forms the region-shipped fixture
    // config carries (its resolved.txt 439) and `osslDefaultEnable.ini` enables.
    private static void ShippedLine(IConfigSource cfg) =>
        cfg.AddConfig("OSSL").Set("Allow_osMakeNotecard", "ESTATE_MANAGER,ESTATE_OWNER");

    private static void SwitchOff(IConfigSource cfg)
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "High");
        ossl.Set("AllowOSFunctions", "false");
    }

    /// <summary>
    /// One section: a harness with the section's `[OSSL]` keys, the script's
    /// part rezzed on the section's own asset key, the run's lines, and — for
    /// the sections the gate lets through — the inventory the run left, read
    /// back the way the pin's own test reads it.
    /// </summary>
    private static void RunMakeNotecardSection(
        StringBuilder sb,
        bool yengine,
        string section,
        Action<IConfigSource> configure,
        string[] osslLines,
        string script,
        UUID asset,
        bool expectStop,
        int expectedCards,
        string requestedName)
    {
        using var h = new SchedulerHarness(configure, withYEngine: yengine);
        RequireEngines(h, yengine);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        foreach (string line in osslLines)
            Line(sb, "ossl " + line);

        // The window the creation date must fall inside.
        uint before = MakeNotecardUnixSeconds();
        UUID item = h.RezScript(script, asset);
        var tap = new EventTap(h, item);
        bool settled = expectStop
            ? tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap)
            : tap.PumpUntil(() => h.SaidOn.Count >= 1 && h.RunStateOf(item) == "Waiting", Cap);
        Require(
            settled,
            expectStop
                ? "the script was not stopped by the gate: " + h.Diagnose(item)
                : "the notecard script did not say its done line: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (expectStop)
        {
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                "the stopped script's status is " + status);
            Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
        }
        else
        {
            Require(
                h.RunStateOf(item) == "Waiting",
                "the notecard script is " + h.RunStateOf(item) + ", not Waiting");
        }
        uint after = MakeNotecardUnixSeconds();

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        // The asset the run rezzed with, which a gate's stop shout names. The
        // replay carries the same key on its own item, so the two shouts are
        // compared as bytes and not as a shape.
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);

        var cards = h.Prim.Inventory
            .GetInventoryItems()
            .Where(i => i.Type == (int)AssetType.Notecard)
            .OrderBy(i => i.Name, StringComparer.Ordinal)
            .ToArray();
        Require(
            cards.Length == expectedCards,
            $"the {section} section left {cards.Length} notecards in the prim, not {expectedCards}");
        Line(sb, "notecards " + cards.Length);
        if (expectedCards == 0)
            return;

        Line(sb, "notecard-name " + Hex(Encoding.UTF8.GetBytes(requestedName)));
        var ids = new HashSet<UUID>();
        foreach (TaskInventoryItem card in cards)
            Require(
                !card.ItemID.IsZero() && ids.Add(card.ItemID),
                "the section's notecards do not carry distinct non-zero item ids");
        Line(sb, "item-ids-ok true");

        for (int index = 0; index < cards.Length; index++)
        {
            TaskInventoryItem card = cards[index];
            var cardAsset = h.Scene.AssetService.Get(card.AssetID.ToString());
            Require(
                cardAsset != null && cardAsset.Data != null,
                $"the {section} section's card {index} points at an asset the service never took");
            // The pin's own assertions (OsMakeNotecardTests.cs
            // `TheStringFormWritesTheTextAndANewlineToTheScriptsPrim`), as the
            // verdicts the replay recomputes: a card that failed any of them
            // stops the run here instead of recording a wrong true.
            Require(card.OwnerID == h.Prim.OwnerID, $"card {index}'s owner is not the prim's");
            Require(card.CreatorID == h.Prim.OwnerID, $"card {index}'s creator is not the owner");
            Require(card.ParentPartID == h.Prim.UUID, $"card {index}'s parent part is not the prim");
            Require(
                card.BasePermissions == (uint)(PermissionMask.All | PermissionMask.Export)
                && card.CurrentPermissions == (uint)(PermissionMask.All | PermissionMask.Export),
                $"card {index} does not carry All|Export as base and current");
            Require(
                card.NextPermissions == (uint)PermissionMask.All,
                $"card {index}'s next mask is not All");
            Require(
                card.EveryonePermissions == 0 && card.GroupPermissions == 0 && card.Flags == 0,
                $"card {index} carries a non-zero everyone, group or flags value");
            Require(
                card.Type == (int)AssetType.Notecard && card.InvType == (int)InventoryType.Notecard,
                $"card {index} is not a notecard item");
            Require(!card.AssetID.IsZero(), $"card {index} carries no asset id");
            Require(
                card.CreationDate >= before && card.CreationDate <= after,
                $"card {index} was created at {card.CreationDate}, outside the run's {before}..{after}");
            Require(
                cardAsset.Type == (sbyte)AssetType.Notecard,
                $"card {index}'s asset is not of the notecard type");
            Require(
                cardAsset.Name == requestedName,
                $"card {index}'s asset is named [{cardAsset.Name}], not the requested [{requestedName}]");
            Require(
                cardAsset.Description == "Script generated notecard",
                $"card {index}'s asset description is [{cardAsset.Description}]");
            Require(
                cardAsset.Metadata.CreatorID == h.Prim.OwnerID.ToString(),
                $"card {index}'s asset creator is not the prim owner's id");
            Require(
                cardAsset.FullID == card.AssetID,
                $"card {index}'s asset id is not the one the item carries");

            Line(sb, "card " + index
                + " " + Hex(Encoding.UTF8.GetBytes(card.Name))
                + " " + Hex(Encoding.UTF8.GetBytes(card.Description))
                + " " + card.Type + " " + card.InvType
                + " " + card.BasePermissions + " " + card.CurrentPermissions + " " + card.NextPermissions
                + " " + card.EveryonePermissions + " " + card.GroupPermissions + " " + card.Flags
                + " true true true true true true true true true"
                + " " + cardAsset.Data.Length
                + " " + Hex(SHA256.HashData(cardAsset.Data)));
        }
    }

    /// <summary>
    /// Unix seconds, the unit the pin's `TaskInventoryItem.CreationDate`
    /// initializer stamps (`(uint)Util.UnixTimeSinceEpoch()`,
    /// TaskInventoryItem.cs 175).
    /// </summary>
    private static uint MakeNotecardUnixSeconds() =>
        (uint)(DateTime.UtcNow - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds;
}