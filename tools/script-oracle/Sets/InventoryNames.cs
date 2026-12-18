// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// inventory-names.txt: Q535's six inventory getters (the P4.G19.1 row), one
// section on one prim and the task inventory seeded onto it before the script
// is rez'd. Every answer is the script's own llSay line on channel 0, so the
// recording carries the text, the order and the empties the pin produces and
// not numbers copied from the cited lines (PHASE4-FUNCTIONS-STAGE2.md section
// 1: "Expected values are the recording").
//
// The six bodies are the contract (LSLSystemAPI.cs 14229-14266 at Pin10
// 7dbaf74dd6, the helpers at 13949-13955), and D124 makes Phlox the reference
// for script results. The fixture is built to tell the rules apart, because a
// recording that every plausible wrong implementation also matches proves
// nothing:
//
// - id beats name, and the two are not tried in sequence. Two items share one
//   spelling: `zeta` carries the item id X, and a fifth item is *named* X.
//   `osGetInventoryDesc(X)` answers zeta's description, so a Ferroan that
//   tried the name first answers the other item's instead. `osGetInventoryItemKey(X)`
//   answers the fifth item's id, because that getter reads the name alone and
//   never the id — the one getter of the six that does not. A sixth item is
//   named Y, a key spelling no item carries as an id, and `osGetInventoryDesc(Y)`
//   and `osGetInventoryName((key)Y)` both answer the empty text: neither getter
//   falls back to the name when the id lookup misses, so a Ferroan that did
//   finds the sixth item where the pin finds nothing.
// - the spelling of a key. `UUID.TryParse` takes the uppercase and the
//   hyphen-less spelling of a real id and refuses the braced one, so the
//   recording carries all three through `osGetInventoryDesc`: a Ferroan that
//   parsed with a general UUID parser takes the braced spelling and answers a
//   description where the pin answers the empty text. The first item's id
//   carries hex letters and the fixture's other ids do not, so that its
//   upper-cased spelling is a different text: an id of digits alone upper-cases
//   to itself, and the uppercase case would then record the lowercase one a
//   second time and prove nothing. The four spellings are of that one id, and
//   `desc_by_key` reads a *fifth* item's, so no two of the four cases share an
//   input.
// - the name compare is ordinal. The second item is named `Alpha`, so
//   `osGetInventoryDesc("alpha")` is the empty text and `"Alpha"` is not.
// - the type the list getters filter on is `TaskInventoryItem.Type`, which the
//   pin fills from the user inventory item's `AssetType`
//   (SceneObjectGroup.Inventory.cs 158). The fourth item carries Type 7 and
//   InvType 0, so `osGetInventoryNames(7)` includes it and `(0)` does not: a
//   Ferroan that filtered on the other column answers the two lists swapped.
// - the permission filter is on one list getter and not the other. The second
//   item carries Copy only, so `osGetInventoryItemKeys(0)` is empty while
//   `osGetInventoryNames(0)` names it, and `osGetInventoryLastOwner` answers
//   its last owner with no permission test at all.
// - the order is the inventory's own. The items are seeded neither
//   alphabetically nor by type, and the run asserts the enumeration order the
//   pin's walk answers before it records anything, so a reordering .NET
//   changes fails the run instead of moving the fixture.
// - the fallback and the misses. The first item's LastOwnerID is nil, so its
//   last owner is its owner; the third's description is empty, so a found item
//   with no description answers the empty text and not a miss; and a name that
//   is not there, an empty name and an id no item carries each answer the
//   empty result the pin's body answers for them.
//
// The script's own item is a row of the same inventory, so the all-types name
// list carries it (`script1`, the name the harness gives it) where a typed one
// does not. Its *id* is random per run, so no case asks for a key list that
// would carry it: the key lists are typed, and their elements are the fixture's
// own ids.
//
// inventory-names.lsl is the script and inventory-names-cases.txt the name and
// expression of every case. The Rust compare in
// crates/ferroan-scene/src/frame/tests/inventory_names_replay.rs replays the
// section on the Ferroan frame through the region-start path, on a stored part
// carrying the same items in the same order.
//
// The null host — a script whose part is gone — is not a section here: the
// harness cannot rez into a part the scene has dropped, and D181 has the
// Ferroan side answer it, so the replay test drives that rule beside this
// recording the way the scale replay does.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class InventoryNamesSet : RecordingSet
    {
        public override string Name => "inventory-names";

        public override string Record(string revision, bool yengine) => RunInventoryNames(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("inventory-names.lsl", InventoryNamesScript),
                ("inventory-names-cases.txt", CasesText(InventoryNamesCases)),
            };
    }

    // ── The fixture (Q535) ────────────────────────────────────────────────────

    // The item ids, the two owners and the asset ids, all distinct and all
    // fixed: the recording must not carry a value that moves between runs, and
    // `RezScriptInto` gives the script item a random id of its own, which no
    // case below asks for by value. One case does reach that row — the keys
    // getter's all-types arm carries it, as the names getter's does — and it
    // drops the row by index and carries its number, so neither case writes the
    // random value into the fixture and `verify` still compares byte for byte.
    //
    // `ZetaId` carries hex letters and the rest of the item ids do not. That is
    // deliberate: the uppercase spelling below is `ZetaId` upper-cased, and an
    // id of digits alone upper-cases to itself, so `desc_uppercase_key` would
    // record the lowercase case a second time and prove nothing about the
    // form `UUID.TryParse` accepts. `d1` is free of the asset (`a1`-`a6`),
    // owner (`b1`-`b3`), only-name-key (`c7`) and unheld (`ff`) ids.
    private static readonly UUID ZetaId = new("00000000-0000-0000-0000-0000005350d1");
    private static readonly UUID AlphaId = new("00000000-0000-0000-0000-000000535002");
    private static readonly UUID BlankId = new("00000000-0000-0000-0000-000000535003");
    private static readonly UUID SplitId = new("00000000-0000-0000-0000-000000535004");
    private static readonly UUID NamedRowId = new("00000000-0000-0000-0000-000000535005");
    private static readonly UUID OtherOwner = new("00000000-0000-0000-0000-0000005350b1");
    private static readonly UUID LastOwner = new("00000000-0000-0000-0000-0000005350b2");
    // The fifth item's own owner, distinct from the part's: `owner_id_beats_name`
    // reads it, so a getter that took the name first answers this and not the
    // item whose id the name spells.
    private static readonly UUID NamedOwner = new("00000000-0000-0000-0000-0000005350b3");
    /// An id no item carries, for the key that parses and matches nothing.
    private static readonly UUID UnheldId = new("00000000-0000-0000-0000-0000005350ff");

    // The sixth row's id, and the key spelling that is **only** its name: no
    // row carries that spelling as an id. The two getters that read an argument
    // as a key and fall back to a name are `OsslItemByNameOrId`'s, and neither
    // falls back — a text that parses is read as an id alone — so a getter that
    // did fall back finds this row where the pin answers the empty result. The
    // fifth row cannot show it: the spelling it is named after *is* an id, so
    // the id lookup hits and no fallback is reached.
    private static readonly UUID OnlyNameId = new("00000000-0000-0000-0000-000000535006");
    private static readonly UUID OnlyNameKey = new("00000000-0000-0000-0000-0000005350c7");
    private static string OnlyNameText => OnlyNameKey.ToString();

    /// The fifth item's name: the first item's id, spelled out. It is not any
    /// item's id, so the id lookup for it lands on `zeta` and the name lookup
    /// for it lands on the fifth item — the two getters disagree on purpose.
    private static string KeySpellingName => ZetaId.ToString();

    // The permission masks. `OsslFullPerm` is Copy|Transfer|Modify all set
    // (LSLSystemAPI.cs 13949-13950); the second item carries Copy alone, which
    // is the not-full-permission state the pin's own test uses
    // (OsslReadOnlyTests.cs 71).
    private const uint FullPerms =
        (uint)(OpenSim.Framework.PermissionMask.Copy
               | OpenSim.Framework.PermissionMask.Transfer
               | OpenSim.Framework.PermissionMask.Modify);

    private const uint CopyOnly = (uint)OpenSim.Framework.PermissionMask.Copy;

    // One seeded row. `type` and `invType` are the pin's two separate columns
    // (TaskInventoryItem.cs 105-106) and the fourth row sets them apart on
    // purpose; `lastOwner` of nil is the fallback case.
    private static TaskInventoryItem SeededRow(
        string name,
        UUID itemId,
        UUID assetId,
        int type,
        int invType,
        string description,
        UUID owner,
        UUID lastOwner,
        uint permissions)
    {
        // The six bodies read `CurrentPermissions` and no other column
        // (`OsslFullPerm`, LSLSystemAPI.cs 13949-13950), so the other four
        // carry the opposite decision on every row: a port that read
        // `BasePermissions`, `NextPermissions`, `EveryonePermissions` or
        // `GroupPermissions` would answer the other way and this recording
        // would not match it. The pin's own defaults are all five equal
        // (TaskInventoryItem.cs 118-122) and nothing in the row's path reads
        // them, so the recorded answers are the same either way — which is the
        // point: the column is proved by the fixture and not assumed by the
        // port. The Ferroan replay seeds the same four the same way.
        uint unread = permissions == FullPerms ? CopyOnly : FullPerms;
        return new TaskInventoryItem
        {
            Name = name,
            ItemID = itemId,
            AssetID = assetId,
            Type = type,
            InvType = invType,
            Description = description,
            OwnerID = owner,
            LastOwnerID = lastOwner,
            BasePermissions = unread,
            CurrentPermissions = permissions,
            NextPermissions = unread,
            EveryonePermissions = unread,
            GroupPermissions = unread,
        };
    }

    /// The six rows, in the order they are seeded, which is the order the
    /// pin's walk answers and the order the recording's lists carry.
    private static readonly (string Name, TaskInventoryItem Item)[] InventoryRows =
    {
        ("zeta", SeededRow("zeta", ZetaId, new("00000000-0000-0000-0000-0000005350a1"),
            (int)AssetType.Notecard, (int)InventoryType.Notecard, "the zeta card", Owner, UUID.Zero, FullPerms)),
        ("Alpha", SeededRow("Alpha", AlphaId, new("00000000-0000-0000-0000-0000005350a2"),
            (int)AssetType.Texture, (int)InventoryType.Texture, "alpha texture", OtherOwner, LastOwner, CopyOnly)),
        // `blank`'s owner is nil, as the pin's own inventory helpers leave it
        // (TaskInventoryHelpers.cs 80-84 sets no OwnerID), so its last owner is
        // the zero key: both branches of the pin's ternary are nil.
        ("blank", SeededRow("blank", BlankId, new("00000000-0000-0000-0000-0000005350a3"),
            (int)AssetType.Notecard, (int)InventoryType.Notecard, "", UUID.Zero, UUID.Zero, FullPerms)),
        ("split", SeededRow("split", SplitId, new("00000000-0000-0000-0000-0000005350a4"),
            (int)AssetType.Notecard, (int)InventoryType.Texture, "type seven invtype zero", Owner, UUID.Zero, FullPerms)),
        ("key-spelled", SeededRow(KeySpellingName, NamedRowId, new("00000000-0000-0000-0000-0000005350a5"),
            (int)AssetType.Object, (int)InventoryType.Object, "named as a key", NamedOwner, UUID.Zero, FullPerms)),
        // Sound, a type none of the typed lists below asks for, so those carry
        // the five rows above and only the all-types one carries this: its name
        // is a key spelling no id has.
        ("only-a-name", SeededRow(OnlyNameText, OnlyNameId, new("00000000-0000-0000-0000-0000005350a6"),
            (int)AssetType.Sound, (int)InventoryType.Sound, "a key that is only a name", Owner, UUID.Zero, FullPerms)),
    };

    // ── The cases ─────────────────────────────────────────────────────────────

    // The spellings of one real id, as the string-argument getters take them.
    // `UUID.TryParse` at the pin (measured against the UtopiaSkye.OpenMetaverse
    // 1.2.9 the server loads) takes the uppercase and the hyphen-less form and
    // refuses the braced one, so all three are recorded.
    private static string ZetaUpper => ZetaId.ToString().ToUpperInvariant();
    private static string ZetaCompact => ZetaId.ToString().Replace("-", "");
    private static string ZetaBraced => "{" + ZetaId + "}";
    private static string ZetaText => ZetaId.ToString();
    private static string ZeroKeyText => UUID.Zero.ToString();

    /// One list as the script says it: every element in order, comma
    /// separated, brackets so an empty list is visible.
    private const string InventoryListHelper =
        "string L(list l)\n{\n    return \"[\" + llDumpList2String(l, \",\") + \"]\";\n}\n\n"
        + "string K(key k)\n{\n    return \"<\" + (string)k + \">\";\n}\n\n"
        + "string T(string s)\n{\n    return \"[\" + s + \"]\";\n}\n\n";

    private static readonly (string Name, string Expr)[] InventoryNamesCases =
    {
        // ── osGetInventoryDesc: the name-or-key read, and its spellings ──
        ("desc_by_name", "T(osGetInventoryDesc(\"zeta\"))"),
        // A different row from the one below: `KeySpellingName` *is* `ZetaText`,
        // so a "by key" case on the same id would record that case twice and
        // the pair would say nothing about which of the two reads the id. The
        // fifth row's id is plain and its name is the key spelling, so this is
        // the plain by-key read and the case below is the one where the two
        // readings land on different rows.
        ("desc_by_key", "T(osGetInventoryDesc(\"" + NamedRowId + "\"))"),
        ("desc_id_beats_name", "T(osGetInventoryDesc(\"" + KeySpellingName + "\"))"),
        ("desc_key_that_is_only_a_name", "T(osGetInventoryDesc(\"" + OnlyNameText + "\"))"),
        ("desc_uppercase_key", "T(osGetInventoryDesc(\"" + ZetaUpper + "\"))"),
        ("desc_compact_key", "T(osGetInventoryDesc(\"" + ZetaCompact + "\"))"),
        ("desc_braced_key", "T(osGetInventoryDesc(\"" + ZetaBraced + "\"))"),
        ("desc_ordinal_case", "T(osGetInventoryDesc(\"alpha\"))"),
        ("desc_exact_case", "T(osGetInventoryDesc(\"Alpha\"))"),
        ("desc_empty_description", "T(osGetInventoryDesc(\"blank\"))"),
        ("desc_split_type", "T(osGetInventoryDesc(\"split\"))"),
        ("desc_missing_name", "T(osGetInventoryDesc(\"no-such-item\"))"),
        ("desc_empty_name", "T(osGetInventoryDesc(\"\"))"),

        // ── osGetInventoryLastOwner: the same read, the owner fallback ──
        ("owner_falls_back_to_owner", "K(osGetInventoryLastOwner(\"zeta\"))"),
        ("owner_last_owner_set", "K(osGetInventoryLastOwner(\"Alpha\"))"),
        ("owner_by_key", "K(osGetInventoryLastOwner(\"" + AlphaId + "\"))"),
        ("owner_id_beats_name", "K(osGetInventoryLastOwner(\"" + KeySpellingName + "\"))"),
        // The ordinal miss on this getter; the permission-free read is
        // `owner_last_owner_set`, whose row carries Copy alone and still
        // answers its last owner.
        ("owner_ordinal_case", "K(osGetInventoryLastOwner(\"alpha\"))"),
        ("owner_missing_name", "K(osGetInventoryLastOwner(\"no-such-item\"))"),
        ("owner_both_nil", "K(osGetInventoryLastOwner(\"blank\"))"),

        // ── osGetInventoryItemKey: the name alone, and the permission. The
        //    two key cases are the same spelling read two ways: `AlphaId` is an
        //    item's id and nobody's name, so the getter answers the zero key;
        //    `KeySpellingName` is zeta's id *and* the fifth item's name, so the
        //    getter answers the fifth item's id and not zeta's. ──
        ("item_key_full_perm", "K(osGetInventoryItemKey(\"zeta\"))"),
        ("item_key_not_full_perm", "K(osGetInventoryItemKey(\"Alpha\"))"),
        ("item_key_ordinal_case", "K(osGetInventoryItemKey(\"alpha\"))"),
        ("item_key_never_reads_id", "K(osGetInventoryItemKey(\"" + AlphaId + "\"))"),
        ("item_key_reads_the_name", "K(osGetInventoryItemKey(\"" + KeySpellingName + "\"))"),
        ("item_key_missing_name", "K(osGetInventoryItemKey(\"no-such-item\"))"),

        // ── osGetInventoryName: the key alone, no name fallback ──
        ("name_by_key", "T(osGetInventoryName(osGetInventoryItemKey(\"zeta\")))"),
        ("name_of_the_item_named_as_a_key", "T(osGetInventoryName(osGetInventoryItemKey(\"" + KeySpellingName + "\")))"),
        ("name_key_that_is_only_a_name", "T(osGetInventoryName((key)\"" + OnlyNameText + "\"))"),
        ("name_zero_key", "T(osGetInventoryName((key)\"" + ZeroKeyText + "\"))"),
        ("name_unheld_key", "T(osGetInventoryName((key)\"" + UnheldId + "\"))"),

        // ── the two list getters: the type filter, the permission asymmetry
        //    and the inventory's own order ──
        ("names_all_types", "L(osGetInventoryNames(-1))"),
        ("names_notecards", "L(osGetInventoryNames(7))"),
        ("names_textures", "L(osGetInventoryNames(0))"),
        ("names_objects", "L(osGetInventoryNames(6))"),
        ("names_scripts", "L(osGetInventoryNames(10))"),
        ("names_no_such_type", "L(osGetInventoryNames(99))"),
        ("keys_notecards", "L(osGetInventoryItemKeys(7))"),
        ("keys_textures_not_full_perm", "L(osGetInventoryItemKeys(0))"),
        ("keys_objects", "L(osGetInventoryItemKeys(6))"),
        ("keys_no_such_type", "L(osGetInventoryItemKeys(99))"),
        // The keys getter's all-types arm, which `names_all_types` above also
        // carries and no typed case reaches. Without it an implementation that
        // dropped `|| type == -1` from the keys getter would match every case
        // in the tree, because the filter's other arm answers the four typed
        // cases and the gone part's `-1` returns before the filter runs. The
        // list is one longer than the five seeded ids it carries: the harness
        // appends the script's own row after them and that row is
        // full-permission, `TaskInventoryHelpers.AddScript` 136-153 setting no
        // permission column and so taking `TaskInventoryItem`'s full-mask
        // default at line 40. Its id is `UUID.Random()` per run
        // (`SchedulerHarness.RezScriptInto` 313-314), so the two cases below
        // drop it by index and carry its number instead: every element the pin
        // answers, in the pin's order, and the count of them. An implementation
        // without the all-types arm answers `[]` and `0`.
        ("keys_all_types", "L(llDeleteSubList(osGetInventoryItemKeys(-1), "
            + "llGetListLength(osGetInventoryItemKeys(-1)) - 1, "
            + "llGetListLength(osGetInventoryItemKeys(-1)) - 1))"),
        ("keys_all_types_count", "(string)(llGetListLength(osGetInventoryItemKeys(-1)))"),
        ("names_order_is_the_equality", "(string)(osGetInventoryNames(7) == [\"zeta\", \"blank\", \"split\"])"),
        ("keys_order_is_the_equality", "(string)(osGetInventoryItemKeys(7) == [\"" + ZetaText + "\", \""
            + BlankId + "\", \"" + SplitId + "\"])"),
    };

    private static string InventoryNamesScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append(InventoryListHelper);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in InventoryNamesCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunInventoryNames(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        // Seeded after the part is in the scene: `AddInventoryItem` writes
        // through `m_part.ParentGroup` (SceneObjectPartInventory.cs 1078-1081),
        // and before the script is rez'd, so the script's own row is the last
        // one the inventory's walk answers.
        foreach (var (label, item) in InventoryRows)
        {
            part.Inventory.AddInventoryItem(item, true);
            Require(part.Inventory.GetInventoryItem(item.ItemID) != null,
                $"the inventory did not take the seeded row {label}");
            Require(part.Inventory.GetInventoryItem(item.Name) != null,
                $"the inventory did not take the seeded row {label} by name");
        }
        Require(part.Inventory.GetInventoryItems().Count == InventoryRows.Length,
            $"the seeded prim holds {part.Inventory.GetInventoryItems().Count} rows, not the {InventoryRows.Length} seeded before the script");

        // The order the two list getters answer is the order this asserts: the
        // pin's walk is `m_items.Values` over a plain dictionary
        // (SceneObjectPartInventory.cs 1921-1928, TaskInventoryDictionary.cs
        // 45), so a runtime that enumerated another way would record lists the
        // Ferroan compare could not match, and would do it silently.
        var walked = part.Inventory.GetInventoryItems().Select(item => item.ItemID).ToList();
        var expected = InventoryRows.Select(row => row.Item.ItemID).ToList();
        Require(walked.Take(InventoryRows.Length).SequenceEqual(expected),
            "the inventory's enumeration order is not the seeding order: ["
                + string.Join(",", walked.Select(id => id.ToString())) + "]");

        UUID script = h.RezScriptInto(part, InventoryNamesScript);
        var tap = new EventTap(h, script);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= InventoryNamesCases.Length && h.RunStateOf(script) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the inventory-names script did not say every case: " + h.Diagnose(script));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(script) != "Waiting")
            throw new InvalidOperationException("the inventory-names script is " + h.RunStateOf(script));
        if (h.SaidOn.Count != InventoryNamesCases.Length)
            throw new InvalidOperationException(
                $"the inventory-names run said {h.SaidOn.Count} lines, not {InventoryNamesCases.Length}");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "section prim");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(InventoryNamesScript))));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the inventory-names script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }
}