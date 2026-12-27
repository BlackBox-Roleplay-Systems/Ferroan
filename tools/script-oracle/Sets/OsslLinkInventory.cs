// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// linkinventory.txt: Q536's link inventory row (P4.G19.2) — osRemoveLinkInventory
// and the seven osGetLinkInventory* getters — recorded from a real Phlox engine
// on the Tranquillity pin, in three sections.
//
// Every section stands the same two-prim linkset up: the root at link 1 and the
// child at link 2, the numbers the region's own link path gives them
// (SceneObjectGroup.LinkPartsToGroup), with the script in the child. The child
// carries two notecards — "cfg", full permission and described, and "secret",
// Copy only, so its key must not be handed out while its name still is — plus a
// gesture whose two type columns differ, and the root carries one of its own, so
// a getter aimed at LINK_ROOT reads a different inventory from the one aimed at
// LINK_THIS. Every id is fixed: the recording prints the ids the lists answer and
// the replay builds the same items, so a
// random one would make the recording differ on every run. A fixed id collides
// in the two stores the pin's engine keeps beyond one section — the compiled
// script, keyed by the asset id, and the saved state, keyed by the item id — so
// each section runs on a bytecode folder of its own and on no saved state at
// all; `IsolateSection` below carries the measurement.
//
// "read" asks all seven getters of every link number the resolver answers —
// LINK_THIS, LINK_ROOT, 0, 1, 2, a number past PrimCount, the three multi-prim
// selectors and an unknown negative — of both a name and an id form, of a
// matching and a mismatching type, of the gesture under both of its type
// numbers, of a full-permission and a locked item, and of a name that is not
// there. osGetLinkInventoryNames is asked beside the key getters on purpose: the
// pin's body filters the type alone (LSLSystemAPI.cs
// 14317), so a locked item's name is recorded while its key is not, and a
// Ferroan that filtered all four the same way fails here. The key getters' miss
// is compared to NULL_KEY as well as printed, because the two representations of
// a key — the pin's UUID-shaped string and the engine's UUID userdata — have to
// answer the same comparison, not merely the same text.
//
// "remove" removes "secret" from the child and reads the lists after it, then
// asks for a name that is not there, removes the root's card from the root, and
// tries the multi-prim selector and a number past the count, each of which must
// leave the inventories alone. The inventories the run left are recorded from
// the parts the scene holds, beside what the script said.
//
// "disabled" runs with [OSSL] AllowOSFunctions = false: osRemoveLinkInventory is
// the row's one gated call (OsslCheck, LSLSystemAPI.cs 11747, the bare master
// switch), so the script says its three getter answers, is stopped by the
// removal and never says the line after it. The getters' answers are recorded
// before the stop because the pin gates no getter.
//
// The item lines record what each item carries — its id, its asset id, its name,
// its two type numbers, its permissions and its description — because the type
// filter reads one of the two and the replay builds Ferroan's items to the
// recorded pair rather than to a guess. The pin's four type filters read
// `TaskInventoryItem.Type`, the asset type (LSLSystemAPI.cs 14281, 14291, 14307
// and 14317), and `Type` and `InvType` are two fields that differ for a real
// item: `SLUtil.cs` 127 maps AssetType.Gesture onto InventoryType.Gesture, 126
// maps Animation onto Animation and 119 maps Clothing onto Wearable, each onto a
// different number. So the child carries a gesture, recorded `type 21 invtype
// 20`, and the read section asks all four filters with both INVENTORY_GESTURE
// (21) and INVENTORY_ANIMATION (20) — DefaultConstants.cs 201-202, the
// asset-type numbers a script's constants carry — which the pin answers as a hit
// and a miss and a comparison reading the inventory type column answers as
// exactly the reverse. The set's other four items carry the same number twice
// (the three notecards 7 and 7, the script 10 and 10), so the gesture is the
// recording's one witness to the column and not one more case.
//
// The three scripts are link-inventory-read.lsl, link-inventory-remove.lsl and
// link-inventory-disabled.lsl; linkinventory.sha256 is the SHA-256 of
// linkinventory.txt alone. The Rust compare in
// crates/ferroan-scene/src/frame/tests/link_inventory_replay.rs replays the
// three sections on the Ferroan frame through the region-start path.

// The file is named for the row, not for the set. The tool's convention is
// `Sets/<Name>.cs` for a set named `<Name>` (tools/script-oracle/README.md,
// "Recording sets"), and `Sets/LinkInventory.cs` is Q432d's `link-inventory`
// set already — need 4's `iwGetLinkInventory*` worked example — so the set
// name is taken and this file takes the row's. Every set is a subclass of
// `RecordingSet` nested in the one `partial` `Program` class, so the six
// members this set declared had to move with it: `LinkInventorySet` and
// `RunLinkInventory` are that file's, `Key` is ObjectDetails.cs 91's,
// `RemoveScript` is IwSearch.cs 374's, and `FullPerms` and `CopyOnly` are
// InventoryNames.cs 144 and 149's. The class and the runner take an `Ossl`
// prefix and the four helpers a `Linv` one; the set's own name is what the
// tool, the fixtures and the Rust replay use — `linkinventory` below,
// `fixtures/script-oracle/linkinventory.txt`.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OsslLinkInventorySet : RecordingSet
    {
        public override string Name => "linkinventory";

        // Q840 gave this set the one whole-host lock because its three sections
        // each deleted and recreated a fixed directory under the host's temp
        // directory (IsolateSection below), and two runs on one computer pulled a
        // bytecode folder out from under the other. Q853 moved that folder, and the
        // saved-state database the sections used to remove with it, into the
        // recording child's own folder under the run root, so no two runs and no
        // two children of one run share a name. The lock stays: it is the only
        // thing that keeps a second lane's run of this set from recording at the
        // same instant as this one, and a set that takes its turn costs a wait and
        // nothing else.
        public override bool NeedsHostLock => true;

        public override string Record(string revision, bool yengine) =>
            RunOsslLinkInventory(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("link-inventory-read.lsl", ReadScript()),
                ("link-inventory-remove.lsl", LinvRemoveScript()),
                ("link-inventory-disabled.lsl", DisabledScript()),
            };
    }

    // ── The linkset and its inventory (Q536) ──────────────────────────────────

    // The root at link 1 and the child at link 2. The script lives in the child,
    // so LINK_THIS and 2 read the child's inventory and LINK_ROOT, 0 and 1 read
    // the root's.
    private static readonly UUID LinkInvRootId = new("00000000-0000-0000-0000-000000053600");
    private static readonly UUID LinkInvChildId = new("00000000-0000-0000-0000-000000053601");
    private static readonly Vector3 LinkInvRootAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 LinkInvChildAt = new(14.5f, 40f, 23f);

    // The child's two notecards and the root's one. "cfg" carries Copy, Transfer
    // and Modify and a description; "secret" carries Copy alone, so the pin's
    // OsslFullPerm (LSLSystemAPI.cs 13949-13950) refuses its keys while its name
    // and its description still answer.
    private const string CfgName = "cfg";
    private const string CfgDescription = "the config";
    private const string LockedName = "secret";
    private const string LockedDescription = "the locked card";
    private const string RootNoteName = "rootnote";
    private const string RootNoteDescription = "the root card";
    private const string ScriptName = "script1";

    private static readonly UUID CfgItemId = new("00000000-0000-0000-0000-000000053610");
    private static readonly UUID CfgAssetId = new("00000000-0000-0000-0000-000000053611");
    private static readonly UUID LockedItemId = new("00000000-0000-0000-0000-000000053612");
    private static readonly UUID LockedAssetId = new("00000000-0000-0000-0000-000000053613");
    private static readonly UUID RootNoteItemId = new("00000000-0000-0000-0000-000000053614");
    private static readonly UUID RootNoteAssetId = new("00000000-0000-0000-0000-000000053615");
    private static readonly UUID ScriptItemId = new("00000000-0000-0000-0000-000000053616");
    private static readonly UUID ScriptAssetId = new("00000000-0000-0000-0000-000000053617");

    // The gesture, the recording's one item whose two type columns differ:
    // `SLUtil.cs` 127 maps AssetType.Gesture (21) onto InventoryType.Gesture
    // (20), and the two numbers are the pair the read section's four type filters
    // are asked with — INVENTORY_GESTURE is 21 and INVENTORY_ANIMATION is 20
    // (DefaultConstants.cs 201-202, LSL_Constants.cs 222-223 the same pair). The
    // pin's bodies compare `item.Type` (LSLSystemAPI.cs 14281, 14291, 14307,
    // 14317), so the asset-type constant matches this item and the other number
    // does not; a comparison reading `InvType` answers the reverse of both.
    private const string GestureName = "gesture1";
    private const string GestureDescription = "the gesture";
    private const string GestureText = "Q536's fixed gesture payload, which nothing in the row reads";
    private static readonly UUID GestureItemId = new("00000000-0000-0000-0000-000000053618");
    private static readonly UUID GestureAssetId = new("00000000-0000-0000-0000-000000053619");

    private const uint LinvFullPerms =
        (uint)(OpenSim.Framework.PermissionMask.Copy
        | OpenSim.Framework.PermissionMask.Transfer
        | OpenSim.Framework.PermissionMask.Modify);

    private const uint LinvCopyOnly = (uint)OpenSim.Framework.PermissionMask.Copy;

    // ── The three scripts ─────────────────────────────────────────────────────

    /// <summary>
    /// A key argument written as an LSL key literal, whose text the engine
    /// parses as a compact UUID or keeps as an uncompressed key
    /// (llsl.cpp 1231-1253). The pin's test passes a key as a variable and not
    /// as a literal — `osGetLinkInventoryName(LINK_THIS, k)` at
    /// OsslReadOnlyTests.cs 81, with `k` bound from a getter at 74 — and reads a
    /// key answer against its dashed text by casting the comparison,
    /// `(string)(k == "...")` at 75 and 82, so there is no literal in it to
    /// copy. The table types the argument `VarType.Key` (Defaults.cs 6628) and
    /// the shim pops it through `ConvToString`, an `o.ToString()` on the UUID
    /// (SyscallShim.cs 53-58 and 9134), so the C# body receives the dashed text
    /// either way.
    /// </summary>
    private static string LinvKey(UUID id) => "(key)\"" + id + "\"";

    /// <summary>
    /// One list case: the getter's answer bound to a name, then said as its
    /// length and its dump. Bound rather than evaluated twice, so the getter runs
    /// once, and the length beside the dump so an empty list cannot read as the
    /// empty text a null would.
    /// </summary>
    private static void ListCase(StringBuilder sb, string name, string tag, string call)
    {
        sb.Append("        list ").Append(name).Append(" = ").Append(call).Append(";\n");
        sb.Append("        llSay(0, \"").Append(tag).Append(" \" + (string)llGetListLength(")
            .Append(name).Append(") + \" \" + llDumpList2String(").Append(name)
            .Append(", \",\"));\n");
    }

    /// <summary>One scalar case: the expression said under its name.</summary>
    private static void Say(StringBuilder sb, string tag, string expression)
        => sb.Append("        llSay(0, \"").Append(tag).Append(" \" + ").Append(expression)
            .Append(");\n");

    /// <summary>
    /// The read section's script, in the child prim. Each line names the case it
    /// answers, so the recording reads as a table and the replay's compare fails
    /// on the line that moved.
    /// </summary>
    private static string ReadScript()
    {
        var sb = new StringBuilder();
        sb.Append("// Q536's read section: the seven getters of a two-prim linkset, run in the\n");
        sb.Append("// child prim (link 2). One line per case, named after it.\n");
        sb.Append("default\n{\n    state_entry()\n    {\n");

        // The link resolver, through the getter that takes an id and answers a
        // name: the same item asked of every number the row cares about, then the
        // argument's own forms. The body parses the id (LSLSystemAPI.cs 14271), so
        // a name and a text that is neither are both misses here.
        sb.Append("        // the link resolver, by one getter\n");
        Say(sb, "this-id", "osGetLinkInventoryName(LINK_THIS, " + LinvKey(CfgItemId) + ")");
        Say(sb, "root-id", "osGetLinkInventoryName(LINK_ROOT, " + LinvKey(CfgItemId) + ")");
        Say(sb, "zero-id", "osGetLinkInventoryName(0, " + LinvKey(CfgItemId) + ")");
        Say(sb, "one-id", "osGetLinkInventoryName(1, " + LinvKey(CfgItemId) + ")");
        Say(sb, "two-id", "osGetLinkInventoryName(2, " + LinvKey(CfgItemId) + ")");
        Say(sb, "three-id", "osGetLinkInventoryName(3, " + LinvKey(CfgItemId) + ")");
        Say(sb, "set-id", "osGetLinkInventoryName(LINK_SET, " + LinvKey(CfgItemId) + ")");
        Say(sb, "others-id", "osGetLinkInventoryName(LINK_ALL_OTHERS, " + LinvKey(CfgItemId) + ")");
        Say(sb, "children-id", "osGetLinkInventoryName(LINK_ALL_CHILDREN, " + LinvKey(CfgItemId) + ")");
        Say(sb, "negative-id", "osGetLinkInventoryName(-5, " + LinvKey(CfgItemId) + ")");
        Say(sb, "root-this", "osGetLinkInventoryName(LINK_ROOT, " + LinvKey(RootNoteItemId) + ")");
        Say(sb, "this-locked", "osGetLinkInventoryName(LINK_THIS, " + LinvKey(LockedItemId) + ")");
        Say(sb, "this-name", "osGetLinkInventoryName(LINK_THIS, \"" + CfgName + "\")");
        Say(sb, "this-garbage", "osGetLinkInventoryName(LINK_THIS, \"not-a-uuid\")");

        // Desc, whose argument is a name or an id (OsslItemByNameOrId,
        // LSLSystemAPI.cs 13951-13955) and whose body carries no permission
        // filter, so the locked card's description answers.
        sb.Append("        // osGetLinkInventoryDesc, by name and by id\n");
        Say(sb, "desc-name", "osGetLinkInventoryDesc(LINK_THIS, \"" + CfgName + "\")");
        Say(sb, "desc-id", "osGetLinkInventoryDesc(LINK_THIS, " + LinvKey(CfgItemId) + ")");
        Say(sb, "desc-locked", "osGetLinkInventoryDesc(LINK_THIS, \"" + LockedName + "\")");
        Say(sb, "desc-missing", "osGetLinkInventoryDesc(LINK_THIS, \"nope\")");
        Say(sb, "desc-empty", "osGetLinkInventoryDesc(LINK_THIS, \"\")");
        Say(sb, "desc-garbage", "osGetLinkInventoryDesc(LINK_THIS, \"not-a-uuid\")");
        Say(sb, "desc-root", "osGetLinkInventoryDesc(LINK_ROOT, \"" + RootNoteName + "\")");
        Say(sb, "desc-set", "osGetLinkInventoryDesc(LINK_SET, \"" + CfgName + "\")");
        Say(sb, "desc-three", "osGetLinkInventoryDesc(3, \"" + CfgName + "\")");

        // The two key getters: the type filter, the permission filter and the
        // miss, each on its own line, and the miss compared to NULL_KEY as well
        // as printed.
        sb.Append("        // osGetLinkInventoryKey: the asset id, the type filter, the perm filter\n");
        Say(sb, "key-nc", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + CfgName + "\", INVENTORY_NOTECARD)");
        Say(sb, "key-any", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + CfgName + "\", -1)");
        Say(sb, "key-textype", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + CfgName + "\", INVENTORY_TEXTURE)");
        // The filter's column: the gesture carries asset type 21 and inventory
        // type 20, and both constants are asset-type numbers, so the pin answers
        // the first and refuses the second — and a comparison reading InvType
        // answers the reverse of both.
        Say(sb, "key-gesture", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + GestureName + "\", INVENTORY_GESTURE)");
        Say(sb, "key-animation", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + GestureName + "\", INVENTORY_ANIMATION)");
        Say(sb, "key-locked", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + LockedName + "\", -1)");
        Say(sb, "key-missing", "(string)osGetLinkInventoryKey(LINK_THIS, \"nope\", -1)");
        Say(sb, "key-root", "(string)osGetLinkInventoryKey(LINK_ROOT, \"" + RootNoteName + "\", -1)");
        Say(sb, "key-set", "(string)osGetLinkInventoryKey(LINK_SET, \"" + CfgName + "\", -1)");
        Say(sb, "key-three", "(string)osGetLinkInventoryKey(3, \"" + CfgName + "\", -1)");
        Say(sb, "key-name", "(string)osGetLinkInventoryKey(LINK_THIS, " + LinvKey(CfgItemId) + ", -1)");
        Say(sb, "key-isnull", "(string)(osGetLinkInventoryKey(LINK_THIS, \"nope\", -1) == NULL_KEY)");
        Say(sb, "key-hitsnull", "(string)(osGetLinkInventoryKey(LINK_THIS, \"" + CfgName + "\", -1) == NULL_KEY)");
        sb.Append("        // osGetLinkInventoryItemKey: the item's own id, no type argument\n");
        Say(sb, "itemkey-nc", "(string)osGetLinkInventoryItemKey(LINK_THIS, \"" + CfgName + "\")");
        Say(sb, "itemkey-locked", "(string)osGetLinkInventoryItemKey(LINK_THIS, \"" + LockedName + "\")");
        Say(sb, "itemkey-missing", "(string)osGetLinkInventoryItemKey(LINK_THIS, \"nope\")");
        Say(sb, "itemkey-root", "(string)osGetLinkInventoryItemKey(LINK_ROOT, \"" + RootNoteName + "\")");
        Say(sb, "itemkey-script", "(string)osGetLinkInventoryItemKey(LINK_THIS, \"" + ScriptName + "\")");
        Say(sb, "itemkey-gesture", "(string)osGetLinkInventoryItemKey(LINK_THIS, \"" + GestureName + "\")");

        // The three lists. The names one is asked beside the key ones because it
        // carries no permission filter, and every type filter is asked with the
        // gesture item's two numbers, which its own item line records.
        sb.Append("        // osGetLinkInventoryNames: no permission filter\n");
        ListCase(sb, "namesAny", "names-any", "osGetLinkInventoryNames(LINK_THIS, -1)");
        ListCase(sb, "namesNc", "names-nc", "osGetLinkInventoryNames(LINK_THIS, INVENTORY_NOTECARD)");
        ListCase(sb, "namesTexture", "names-textype", "osGetLinkInventoryNames(LINK_THIS, INVENTORY_TEXTURE)");
        ListCase(sb, "namesGesture", "names-gesture", "osGetLinkInventoryNames(LINK_THIS, INVENTORY_GESTURE)");
        ListCase(sb, "namesAnimation", "names-animation", "osGetLinkInventoryNames(LINK_THIS, INVENTORY_ANIMATION)");
        ListCase(sb, "namesRoot", "names-root", "osGetLinkInventoryNames(LINK_ROOT, -1)");
        ListCase(sb, "namesThree", "names-three", "osGetLinkInventoryNames(3, -1)");
        ListCase(sb, "namesSet", "names-set", "osGetLinkInventoryNames(LINK_SET, -1)");
        ListCase(sb, "namesNegative", "names-negative", "osGetLinkInventoryNames(-5, -1)");
        sb.Append("        // osGetLinkInventoryKeys and osGetLinkInventoryItemKeys\n");
        ListCase(sb, "keysAny", "keys-any", "osGetLinkInventoryKeys(LINK_THIS, -1)");
        ListCase(sb, "keysNc", "keys-nc", "osGetLinkInventoryKeys(LINK_THIS, INVENTORY_NOTECARD)");
        ListCase(sb, "keysTexture", "keys-textype", "osGetLinkInventoryKeys(LINK_THIS, INVENTORY_TEXTURE)");
        ListCase(sb, "keysGesture", "keys-gesture", "osGetLinkInventoryKeys(LINK_THIS, INVENTORY_GESTURE)");
        ListCase(sb, "keysAnimation", "keys-animation", "osGetLinkInventoryKeys(LINK_THIS, INVENTORY_ANIMATION)");
        ListCase(sb, "keysRoot", "keys-root", "osGetLinkInventoryKeys(LINK_ROOT, -1)");
        ListCase(sb, "keysSet", "keys-set", "osGetLinkInventoryKeys(LINK_SET, -1)");
        ListCase(sb, "itemKeysAny", "itemkeys-any", "osGetLinkInventoryItemKeys(LINK_THIS, -1)");
        ListCase(sb, "itemKeysNc", "itemkeys-nc", "osGetLinkInventoryItemKeys(LINK_THIS, INVENTORY_NOTECARD)");
        ListCase(sb, "itemKeysGesture", "itemkeys-gesture", "osGetLinkInventoryItemKeys(LINK_THIS, INVENTORY_GESTURE)");
        ListCase(sb, "itemKeysAnimation", "itemkeys-animation", "osGetLinkInventoryItemKeys(LINK_THIS, INVENTORY_ANIMATION)");
        ListCase(sb, "itemKeysRoot", "itemkeys-root", "osGetLinkInventoryItemKeys(LINK_ROOT, -1)");
        // The element's type: a UUID-shaped string reports the key type on the
        // pin (LSLSystemAPI.cs 16127-16130), and the replay's list carries the
        // same text, so this line ties the two representations together. An empty
        // list answers 0, which is the pin's own first line (16121).
        Say(sb, "keytype", "(string)llGetListEntryType(keysAny, 0)");
        Say(sb, "keytype-empty", "(string)llGetListEntryType(keysTexture, 0)");
        sb.Append("        llSay(0, \"read-done\");\n");
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>The remove section's script: the removal and the lists after it.</summary>
    private static string LinvRemoveScript()
    {
        var sb = new StringBuilder();
        sb.Append("// Q536's remove section: osRemoveLinkInventory, then the lists after it.\n");
        sb.Append("default\n{\n    state_entry()\n    {\n");
        ListCase(sb, "before", "before", "osGetLinkInventoryNames(LINK_THIS, -1)");
        sb.Append("        osRemoveLinkInventory(LINK_THIS, \"" + LockedName + "\");\n");
        ListCase(sb, "after", "after", "osGetLinkInventoryNames(LINK_THIS, -1)");
        // The removed item's key is the nil id now, and the one beside it still
        // answers: the removal took one item, not the inventory.
        Say(sb, "locked-key", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + LockedName + "\", -1)");
        Say(sb, "cfg-key", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + CfgName + "\", -1)");
        ListCase(sb, "keysAfter", "keys-any", "osGetLinkInventoryKeys(LINK_THIS, -1)");
        // A name that is not there removes nothing.
        sb.Append("        osRemoveLinkInventory(LINK_THIS, \"nope\");\n");
        ListCase(sb, "afterMissing", "missing-name", "osGetLinkInventoryNames(LINK_THIS, -1)");
        // The root's card, removed from the root: the child keeps its own.
        sb.Append("        osRemoveLinkInventory(LINK_ROOT, \"" + RootNoteName + "\");\n");
        ListCase(sb, "rootAfter", "root-after", "osGetLinkInventoryNames(LINK_ROOT, -1)");
        Say(sb, "root-key-after", "(string)osGetLinkInventoryKey(LINK_ROOT, \"" + RootNoteName + "\", -1)");
        ListCase(sb, "childAfter", "child-after", "osGetLinkInventoryNames(LINK_THIS, -1)");
        // The two selectors that take no prim, and a number past the count: each
        // must leave both inventories alone.
        sb.Append("        osRemoveLinkInventory(LINK_SET, \"" + CfgName + "\");\n");
        sb.Append("        osRemoveLinkInventory(3, \"" + CfgName + "\");\n");
        ListCase(sb, "afterSelectors", "after-selectors", "osGetLinkInventoryNames(LINK_THIS, -1)");
        ListCase(sb, "rootAfterSelectors", "root-after-selectors", "osGetLinkInventoryNames(LINK_ROOT, -1)");
        sb.Append("        llSay(0, \"remove-done\");\n");
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>
    /// The disabled section's script: getters that answer and the gated removal
    /// that stops the script. The line after the removal is never said, and the
    /// recording's stop text is the master switch's.
    /// </summary>
    private static string DisabledScript()
    {
        var sb = new StringBuilder();
        sb.Append("// Q536's disabled section: with the master switch off, the getters still\n");
        sb.Append("// answer and osRemoveLinkInventory stops the script.\n");
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append("        llSay(0, \"before\");\n");
        Say(sb, "name", "osGetLinkInventoryName(LINK_THIS, " + LinvKey(CfgItemId) + ")");
        Say(sb, "key", "(string)osGetLinkInventoryKey(LINK_THIS, \"" + CfgName + "\", -1)");
        sb.Append("        osRemoveLinkInventory(LINK_THIS, \"" + LockedName + "\");\n");
        Say(sb, "after", "\"-\"");
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The runs ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The two-prim linkset with its inventory, as all three sections share it:
    /// the root and the child added and linked the way the region links them, the
    /// child's two notecards and its gesture, the root's one, added with fixed ids,
    /// and the script rezzed into the child last, so the child's inventory order is
    /// the two cards, the gesture and then the script.
    /// </summary>
    private static (SceneObjectPart Root, SceneObjectPart Child, TaskInventoryItem Cfg,
        TaskInventoryItem Locked, TaskInventoryItem RootNote, TaskInventoryItem Gesture,
        UUID Script) BuildLinkset(
        SchedulerHarness h, string source)
    {
        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero,
                                        Quaternion.Identity, Vector3.Zero)
        {
            Name = "Q536 root",
            UUID = LinkInvRootId,
            Scale = Vector3.One,
        };
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = LinkInvRootAt;

        var child = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero,
                                        Quaternion.Identity, Vector3.Zero)
        {
            Name = "Q536 child",
            UUID = LinkInvChildId,
            Scale = Vector3.One,
        };
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        childGroup.AbsolutePosition = LinkInvChildAt;

        // The link, as the region makes it when the two prims are linked: the
        // child's group leaves the scene and its part joins the root's, the root
        // taking link 1 and the child link 2 (SceneObjectGroup.LinkPartsToGroup).
        rootGroup.LinkToGroup(childGroup);
        if (rootGroup.PrimCount != 2 || rootGroup.RootPart != root
            || child.ParentGroup != rootGroup || root.LinkNum != 1 || child.LinkNum != 2)
            throw new InvalidOperationException(
                "the linkset is not two prims at links 1 and 2: " + rootGroup.PrimCount
                + " prims, root link " + root.LinkNum + ", child link " + child.LinkNum);

        TaskInventoryItem cfg = TaskInventoryHelpers.AddNotecard(
            h.Scene.AssetService, child, CfgName, CfgItemId, CfgAssetId, "the config card");
        cfg.Description = CfgDescription;
        cfg.CurrentPermissions = LinvFullPerms;
        TaskInventoryItem locked = TaskInventoryHelpers.AddNotecard(
            h.Scene.AssetService, child, LockedName, LockedItemId, LockedAssetId, "the locked card");
        locked.Description = LockedDescription;
        locked.CurrentPermissions = LinvCopyOnly;
        TaskInventoryItem rootNote = TaskInventoryHelpers.AddNotecard(
            h.Scene.AssetService, root, RootNoteName, RootNoteItemId, RootNoteAssetId, "the root card");
        rootNote.Description = RootNoteDescription;
        rootNote.CurrentPermissions = LinvFullPerms;
        // The gesture goes in after the two cards and before the script, so the
        // child enumerates the two cards, the gesture and then the script.
        TaskInventoryItem gesture = AddGestureFixed(
            h, child, GestureName, GestureItemId, GestureAssetId, GestureText);
        gesture.Description = GestureDescription;
        gesture.CurrentPermissions = LinvFullPerms;

        UUID script = RezScriptFixed(h, child, ScriptName, ScriptItemId, ScriptAssetId, source);
        return (root, child, cfg, locked, rootNote, gesture, script);
    }

    /// <summary>
    /// Add an item whose two type columns differ, as the pin's inventory holds a
    /// real one: a gesture asset whose inventory type is the other of the two
    /// numbers <c>SLUtil.cs</c> 127 maps onto each other. <c>TaskInventoryHelpers</c>
    /// has a helper for the notecard, the script and the object only, so the asset
    /// is stored here and the item built the way its notecard helper builds it —
    /// the same <c>AddInventoryItem(item, true)</c>, on a part already in the
    /// scene the way <c>InventoryNames.cs</c> 360-366 seeds its rows — with the two
    /// columns the mapping names. The guard at the end is the recording's own: the
    /// script asks with the two constants above, so an enum that moved under
    /// either would leave the section answering a case it does not describe.
    /// </summary>
    private static TaskInventoryItem AddGestureFixed(SchedulerHarness h, SceneObjectPart part,
        string name, UUID itemId, UUID assetId, string text)
    {
        h.Scene.AssetService.Store(AssetHelpers.CreateAsset(
            assetId, AssetType.Gesture, Encoding.UTF8.GetBytes(text), UUID.Zero));

        TaskInventoryItem item = new TaskInventoryItem
        {
            Name = name,
            AssetID = assetId,
            ItemID = itemId,
            Type = (int)AssetType.Gesture,
            InvType = (int)InventoryType.Gesture,
        };
        part.Inventory.AddInventoryItem(item, true);

        if (item.Type != 21 || item.InvType != 20)
            throw new InvalidOperationException(
                "the gesture item's type columns are not the pair the read section "
                + "asks with: " + item.Type.ToString(CultureInfo.InvariantCulture) + " and "
                + item.InvType.ToString(CultureInfo.InvariantCulture));
        return item;
    }

    /// <summary>
    /// Rez a script into a part with both ids pinned, the way
    /// <c>SchedulerHarness.RezScriptInto</c> does but without <c>UUID.Random()</c>:
    /// the recording prints the item ids the lists answer, and a random one would
    /// make the recording differ on every run.
    /// </summary>
    private static UUID RezScriptFixed(SchedulerHarness h, SceneObjectPart part, string name,
        UUID itemId, UUID assetId, string source)
    {
        TaskInventoryItem item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, itemId, assetId, name, source);
        MethodInfo rez = h.Engine.GetType().GetMethod("OnRezScript",
            BindingFlags.NonPublic | BindingFlags.Instance);
        if (rez == null)
            throw new InvalidOperationException("the engine has no OnRezScript to call");
        rez.Invoke(h.Engine,
            new object[] { part.LocalId, item.ItemID, source, 0, false, h.Engine.Name, 0 });
        return item.ItemID;
    }

    /// <summary>
    /// One item's recorded facts: the ids the lists answer, the two type numbers
    /// of which the pin's four filters read the first — `TaskInventoryItem.Type`,
    /// the asset type — and the replay reads the same pair, the permissions the
    /// full-permission test reads and the description the desc getter answers.
    /// </summary>
    private static void ItemLine(StringBuilder sb, string tag, TaskInventoryItem item)
    {
        Line(sb, "item " + tag + " name " + item.Name
             + " id " + item.ItemID + " asset " + item.AssetID
             + " type " + item.Type.ToString(CultureInfo.InvariantCulture)
             + " invtype " + item.InvType.ToString(CultureInfo.InvariantCulture)
             + " perms " + item.CurrentPermissions.ToString(CultureInfo.InvariantCulture)
             + " desc " + item.Description);
    }

    /// <summary>The linkset's own facts, printed once per section.</summary>
    private static void LinksetLines(StringBuilder sb, SceneObjectPart root, SceneObjectPart child)
    {
        Line(sb, "prim root " + LinkInvRootId + " owner " + Owner + " at " + V(LinkInvRootAt) + " link " + root.LinkNum);
        Line(sb, "prim child " + LinkInvChildId + " owner " + Owner + " at " + V(LinkInvChildAt) + " link " + child.LinkNum);
        Line(sb, "prim count " + root.ParentGroup.PrimCount.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>The inventory a part holds after a run, in the order it enumerates.</summary>
    private static void ItemsLine(StringBuilder sb, string tag, SceneObjectPart part)
        => Line(sb, tag + " " + string.Join(",", part.Inventory.GetInventoryItems()
            .Select(item => item.Name)));

    /// <summary>
    /// Pump a script that says everything in its <c>state_entry</c> and then
    /// waits, holding a window open after it so a late say is recorded too.
    /// </summary>
    private static void PumpFinished(SchedulerHarness h, EventTap tap, UUID item, int says)
    {
        if (!tap.PumpUntil(
                () => h.SaidOn.Count >= says && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException(
                "the script did not finish its " + says + " says: ran "
                + h.SaidOn.Count + " of them, state " + h.RunStateOf(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the script is not Waiting: " + h.RunStateOf(item));
        // Exact, not "at least". The three sections run one after another in one
        // process; a section that loaded a neighbour's script would clear a ">="
        // wait with the neighbour's longer run and then record the wrong says as
        // its own. The count and the first line name what actually ran.
        if (h.SaidOn.Count != says)
            throw new InvalidOperationException(
                "the section said " + h.SaidOn.Count.ToString(CultureInfo.InvariantCulture)
                + " lines, not the " + says.ToString(CultureInfo.InvariantCulture)
                + " its script makes; first was "
                + (h.SaidOn.Count == 0 ? "(none)" : h.SaidOn[0].Message));
    }

    /// <summary>
    /// How many <c>llSay</c> calls the script makes, the number
    /// <see cref="PumpFinished"/> waits for. Counted from the source so a case
    /// added to one cannot leave the pump waiting for the old count.
    /// </summary>
    private static int CountSays(string source)
    {
        int count = 0;
        int from = 0;
        while (true)
        {
            int at = source.IndexOf("llSay(0,", from, StringComparison.Ordinal);
            if (at < 0)
                break;
            count++;
            from = at + "llSay(0,".Length;
        }
        return count;
    }

    /// <summary>
    /// Gives one section an engine of its own: a folder no other section shares,
    /// made and emptied, and no saved script state from another section or from an
    /// earlier run. Returns it for the harness's <c>bytecodeDir</c>; the sections
    /// hand the same folder to <see cref="OwnState"/>, so the saved-state database
    /// is in it too.
    /// </summary>
    /// <remarks>
    /// This set rez's fixed ids on purpose — the recording prints the ids the
    /// lists answer — and the pin's engine keeps two stores that a fixed id
    /// collides in, both of them outliving the section that wrote them.
    /// <para>
    /// **The compiled script**, keyed by the **asset id**:
    /// <c>PhloxScriptLoader.GetCachePath</c> 1217-1220 writes
    /// <c>&lt;cache dir&gt;/&lt;prefix&gt;/&lt;asset id&gt;.plx</c> and 871 treats
    /// that file's presence as an already-compiled script. The harness resolves
    /// the cache directory through <c>BytecodeDirForCaller</c>
    /// (<c>SchedulerHarness.cs</c> 101-103, 214-232), which names the folder
    /// after the outermost stack frame whose type belongs to
    /// <c>typeof(SchedulerHarness).Assembly</c>. **This set's harness is that
    /// assembly**: <c>ScriptOracle.csproj</c> compiles <c>SchedulerHarness.cs</c>
    /// into the oracle's own output (<c>&lt;Compile Include&gt;</c> over
    /// <c>$(PhloxTests)/SchedulerHarness.cs</c>, <c>AssemblyName</c>
    /// <c>InWorldz.Phlox.Tests</c>), so the walk lands on
    /// <c>Ferroan.ScriptOracle.Program</c> and all three sections share one
    /// folder. The method's own comment names the hazard — "a restore test's
    /// second engine can still load the first one's bytecode" — and the harness's
    /// <c>RezScript</c> sidesteps it by defaulting the asset id to
    /// <c>UUID.Random()</c> (298-306). Measured: the read section's
    /// <c>…53617.plx</c> left the remove section saying the read script's
    /// fifty-seven lines instead of its own twelve, which a "at least N says"
    /// wait passes silently and the exact count catches, and left the disabled
    /// section answering from the same file with nothing to kill.
    /// </para>
    /// <para>
    /// **The saved state**, keyed by the **item id**: a SQLite file under
    /// <c>[InWorldz.Phlox] ScriptEnginesPath</c>, defaulting to the working
    /// directory's <c>ScriptEngines/Phlox</c> (<c>PhloxEngine.cs</c> 150-153,
    /// 262-267, 368-374; <c>StateDbFile</c> 2356; <c>StateManager.cs</c> 80-83
    /// and 207), which outlives the process. Measured: a row the read section left
    /// made a second generate run's read section say nothing at all — "ran 0 of
    /// them, state Waiting". Every section therefore starts from an empty
    /// database. This one used to remove the file the resolved path named, on the
    /// reading that the path could not be set per section because the harness
    /// opens the <c>InWorldz.Phlox</c> section before it calls <c>configure</c>
    /// (<c>SchedulerHarness.cs</c> 78) and <c>IConfigSource.AddConfig</c> refuses
    /// a name that already exists. The second half is true and the first does not
    /// follow: <c>configure</c> is handed the source, so it can reach the section
    /// the harness added and set a key in it — which is what the harness itself
    /// does for YEngine's own <c>ScriptEnginesPath</c> (<c>SchedulerHarness.cs</c>
    /// 92-94), and what <c>ScriptEnginesPathTests.cs</c> 29 reads. So each
    /// section points the engine at a folder of its own and removes no file.
    /// </para>
    /// <para>
    /// That matters more since Q853, when child processes record the sets: every
    /// child's working directory is the assembly folder, because the pin's
    /// <c>SceneHelpers</c> loads its service assemblies by bare dll name from
    /// there (<c>SceneHelpers.cs</c> 102 and 220, through
    /// <c>ServerUtils.LoadPlugin</c>'s <c>Assembly.LoadFrom</c>, 240), and the
    /// database the folder's default names then outlives every run that wrote it.
    /// The engines no longer open it — the tool's harness wrapper points each one
    /// at a state folder of the child's own (<c>WorkerState.cs</c>) — and a
    /// section points its engine at a folder of its own on top of that, so no
    /// removal between sections ever pulls a file out from under another child's
    /// open connection; on Windows a removal fails outright on a file another
    /// process holds. A section's own folder sits under the run root and goes
    /// with the run.
    /// </para>
    /// </remarks>
    private static string IsolateSection(string section) => ChildRun.OwnFolder("linkinventory-" + section);

    /// <summary>
    /// Points this engine at <paramref name="folder"/> for its saved state and
    /// bytecode, so the section's database is a file of its own and not one the
    /// child's other sets share. The engine resolves
    /// <c>[InWorldz.Phlox] ScriptEnginesPath</c> at Initialise and appends "Phlox"
    /// (<c>PhloxEngine.cs</c> 266, 368-374), and the state manager is made at
    /// RegionLoaded (<c>437</c>) — after both, which is why the harness's hook,
    /// called before them (<c>SchedulerHarness.cs</c> 78, 104, 109), is the place
    /// to set it; this section's hook runs after the tool wrapper's own
    /// (<c>WorkerState.cs</c>), so the section's folder wins. The bytecode cache
    /// is untouched: the harness gives the loader a rooted folder of its own and
    /// the seam wins (<c>PhloxScriptLoader.cs</c> 189).
    /// </summary>
    private static void OwnState(IConfigSource config, string folder) =>
        config.Configs["InWorldz.Phlox"].Set("ScriptEnginesPath", folder);

    private static string RunOsslLinkInventory(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── read: the seven getters of every link number ──
        string read = ReadScript();
        string readFolder = IsolateSection("read");
        using (var h = new SchedulerHarness(
                   bytecodeDir: readFolder,
                   configure: cfg => OwnState(cfg, readFolder),
                   withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "section read");
            Line(sb, "script read " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(read))));
            var (root, child, cfg, locked, rootNote, gesture, script) = BuildLinkset(h, read);
            LinksetLines(sb, root, child);
            ItemLine(sb, "cfg", cfg);
            ItemLine(sb, "locked", locked);
            ItemLine(sb, "rootnote", rootNote);
            ItemLine(sb, "gesture", gesture);
            ItemLine(sb, "script", RezzedScript(child, script));

            var tap = new EventTap(h, script);
            PumpFinished(h, tap, script, CountSays(read));
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
        }

        // ── remove: the removal and the lists after it ──
        string remove = LinvRemoveScript();
        string removeFolder = IsolateSection("remove");
        using (var h = new SchedulerHarness(
                   bytecodeDir: removeFolder,
                   configure: cfg => OwnState(cfg, removeFolder),
                   withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            Line(sb, "section remove");
            Line(sb, "script remove " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(remove))));
            var (root, child, cfg, locked, rootNote, gesture, script) = BuildLinkset(h, remove);
            LinksetLines(sb, root, child);
            ItemLine(sb, "cfg", cfg);
            ItemLine(sb, "locked", locked);
            ItemLine(sb, "rootnote", rootNote);
            ItemLine(sb, "gesture", gesture);
            ItemLine(sb, "script", RezzedScript(child, script));

            var tap = new EventTap(h, script);
            PumpFinished(h, tap, script, CountSays(remove));
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
            // The inventories after the run, read from the parts the scene holds:
            // what the removal left is a fact about the scene, not only about
            // what the script said.
            ItemsLine(sb, "child-items", child);
            ItemsLine(sb, "root-items", root);
        }

        // ── disabled: the master switch off ──
        string disabled = DisabledScript();
        string disabledFolder = IsolateSection("disabled");
        using (var h = new SchedulerHarness(
                   cfg =>
                   {
                       cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
                       OwnState(cfg, disabledFolder);
                   },
                   withYEngine: yengine,
                   bytecodeDir: disabledFolder))
        {
            RequireEngines(h, yengine);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "section disabled");
            Line(sb, "script disabled " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(disabled))));
            var (root, child, _, _, _, _, script) = BuildLinkset(h, disabled);
            LinksetLines(sb, root, child);
            // What the harness had said before a single pump: a non-zero count
            // here means the build itself ran a script this section never rezzed.
            int saysAfterBuild = h.SaidOn.Count;

            var tap = new EventTap(h, script);
            if (!tap.PumpUntil(() => h.RunStateOf(script) == "Killed", Cap))
                throw new InvalidOperationException(
                    "the disabled script was not killed: " + h.Diagnose(script)
                    + " saysAfterBuild=" + saysAfterBuild.ToString(CultureInfo.InvariantCulture)
                    + " source=" + disabled.Length.ToString(CultureInfo.InvariantCulture) + " bytes "
                    + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(disabled)))
                    + " item=" + script + " engine=" + h.Engine.Name
                    + " first=" + (h.SaidOn.Count == 0 ? "(none)" : h.SaidOn[0].Message));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.StatusOf(script);
            if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False"))
                throw new InvalidOperationException("the disabled script's status is " + status);
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "status " + status);
            // The removal stopped the script, so the locked card is still there.
            ItemsLine(sb, "child-items", child);
        }

        return sb.ToString();
    }

    /// <summary>The rezzed script item as the child's inventory holds it.</summary>
    private static TaskInventoryItem RezzedScript(SceneObjectPart child, UUID script)
    {
        TaskInventoryItem item = child.Inventory.GetInventoryItem(script);
        if (item == null)
            throw new InvalidOperationException("the rezzed script is not in the child's inventory");
        return item;
    }
}