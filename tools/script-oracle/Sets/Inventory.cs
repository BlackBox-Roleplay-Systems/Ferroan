// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// inventory.txt: Q447's eight inventory getters — llGetInventoryNumber,
// llGetInventoryName, llGetInventoryKey, llGetInventoryPermMask,
// llGetInventoryCreator, llGetInventoryType, llGetInventoryDesc and
// llGetInventoryAcquireTime — recorded on the pin's Phlox engine
// (LSLSystemAPI.cs 5364-5516 at Pin10 7dbaf74dd6, over the part's own
// TaskInventory), one section: a solo prim carrying items of seven asset
// types and the running script.
//
// The section pins the row's oracle exactly:
//
// - items of several types: a texture (the seven sort names below), a
//   notecard, a sound, an animation, a landmark, an object and the script
//   itself, so llGetInventoryNumber counts every type and the empty ones,
//   and llGetInventoryType answers each item's asset type;
// - an index past the end: llGetInventoryName at the count, past it and
//   negative, each the empty string;
// - INVENTORY_ALL: the count over every item and the name order across all
//   of them, first and last;
// - the LSL name order: the seven texture names are inserted scrambled and
//   read back by index, so a name order that is not Halcyon's InvNameComparer
//   — insertion order, plain ordinal, ASCII-only case folding — records a
//   different line;
// - the key of an item the owner cannot copy: the sound item's
//   CurrentPermissions drop the copy bit, so llGetInventoryKey answers
//   NULL_KEY for it while the full-perm notecard and the calling script's own
//   item (IsMyScript) answer their asset keys;
// - each mask: llGetInventoryPermMask over one object item whose five
//   permission words all differ, at every index 0..4 and at an index outside
//   them, plus a missing item;
// - the three miss shouts: llGetInventoryCreator, llGetInventoryDesc and
//   llGetInventoryAcquireTime on a name the prim does not hold each run the
//   pin's ShoutError on DEBUG_CHANNEL (the creator's the ScriptShoutError
//   with its 15 ms chat pause) and answer the empty string, recorded here as
//   said lines on channel 2147483647 beside the channel-0 answers.
//
// The script item goes into the part through the pin's own
// TaskInventoryHelpers.AddScript at this set's pinned item and asset ids and
// then to the engine through the engine's own OnRezScript — which is the
// harness's RezScriptInto (SchedulerHarness.cs 311-319) with ids passed in
// instead of UUID.Random() — and its creation date is pinned too. All three
// happen before the engine sees the item: the asset id so the
// llGetInventoryKey("script1") case, the IsMyScript branch, records a
// deterministic key; the date because the item's constructor stamps the wall
// clock's seconds (TaskInventoryItem.cs 172-176) and the
// llGetInventoryAcquireTime case would then record a different line every run;
// and both before the rez because a load the loader has already posted is
// dropped when the item's asset id moves under it — IsLatest compares the
// request's asset with the item's (PhloxScriptLoader.cs 862-867) and
// PerformLoad answers "the item was saved again" and starts nothing (515-522).
// Every other item is added through the part's own AddInventoryItem at the
// pinned ids, creators, creation dates and permission words below.
//
// The answers are the script's own text: one llSay line per case on channel
// 0, the case name then the answer in brackets, and the miss shouts on
// DEBUG_CHANNEL in the order the calls run them, so an empty answer — a miss,
// a NULL_KEY, a null description — is visibly empty. inventory.lsl is the
// script and inventory-cases.txt the name and expression of every case. The
// Rust compare in crates/ferroan-scene/src/frame/tests/inventory_replay.rs
// replays the section on the Ferroan frame through the region-start path — the
// entry the bridge's part owner serves.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class InventorySet : RecordingSet
    {
        public override string Name => "inventory";

        public override string Record(string revision, bool yengine) => RunInventory(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("inventory.lsl", InvScript),
                ("inventory-cases.txt", CasesText(InvCases)),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ──────────

    // The part the section carries its items in.
    private static readonly UUID InvPart = new("00000000-0000-0000-0000-000044700001");

    // The script item's own ids and name. The asset id is what the IsMyScript
    // key case records; the name is what the five by-name script cases look the
    // item up by; and the item id is the one crates/ferroan-scene/src/frame/
    // tests/inventory_replay.rs gives the script item it builds, so both sides
    // assemble the same part. The harness's RezScriptInto randomises the item
    // and the asset and numbers the name from its own counter, so this set adds
    // the item itself.
    private static readonly UUID InvScriptAsset = new("00000000-0000-0000-0000-0000447000a1");
    private static readonly UUID InvScriptItem = new("00000000-0000-0000-0000-0000447000b1");
    private const string InvScriptName = "script1";

    // The asset ids of the recorded items: the notecard, the sound, the
    // animation, the landmark and the object (the mask item).
    private static readonly UUID InvCardAsset = new("00000000-0000-0000-0000-0000447000a2");
    private static readonly UUID InvSoundAsset = new("00000000-0000-0000-0000-0000447000a3");
    private static readonly UUID InvAnimAsset = new("00000000-0000-0000-0000-0000447000a4");
    private static readonly UUID InvLandAsset = new("00000000-0000-0000-0000-0000447000a5");
    private static readonly UUID InvMaskAsset = new("00000000-0000-0000-0000-0000447000a6");

    // The item ids of the recorded items.
    private static readonly UUID InvCardItem = new("00000000-0000-0000-0000-0000447000b2");
    private static readonly UUID InvSoundItem = new("00000000-0000-0000-0000-0000447000b3");
    private static readonly UUID InvAnimItem = new("00000000-0000-0000-0000-0000447000b4");
    private static readonly UUID InvLandItem = new("00000000-0000-0000-0000-0000447000b5");
    private static readonly UUID InvMaskItem = new("00000000-0000-0000-0000-0000447000b6");

    // The creators of the recorded items and of the seven sort items.
    private static readonly UUID InvCreatorCard = new("00000000-0000-0000-0000-000044700e01");
    private static readonly UUID InvCreatorSort = new("00000000-0000-0000-0000-000044700e06");

    // The creation dates (Unix seconds) of the recorded items: the card's, the
    // sort items' and the script item's. The script item's own is rewritten
    // onto the pinned value before the rez, because `AddScript` gives it the
    // wall clock: `TaskInventoryItem`'s constructor sets
    // `CreationDate = (uint)Util.UnixTimeSinceEpoch()` (TaskInventoryItem.cs
    // 172-176 at Pin10) and the item literal `AddScript` builds names only
    // `Name`, `AssetID`, `ItemID`, `Type` and `InvType`
    // (Tests/OpenSim.Tests.Common/Helpers/TaskInventoryHelpers.cs 146-149), so
    // a run that recorded the rez's date would record a different
    // `llGetInventoryAcquireTime("script1")` every time and `verify` could
    // never match it.
    private const uint InvCardDate = 1_700_000_001;
    private const uint InvSortDate = 1_700_000_006;
    private const uint InvScriptDate = 1_700_000_010;

    // The mask item's five permission words, all different, so every mask
    // index answers a different number. Each is below 2^31, so the pin's
    // `(int)` cast and Ferroan's `as i32` agree on the value.
    private const uint InvMaskBase = 0x1111_1111;
    private const uint InvMaskCurrent = 0x2222_2222;
    private const uint InvMaskGroup = 0x3333_3333;
    private const uint InvMaskEveryone = 0x4444_4444;
    private const uint InvMaskNext = 0x5555_5555;

    // The sound item's CurrentPermissions: every bit but copy
    // (PermissionMask.Copy = 1 << 15), so IsFullPerm is false and
    // llGetInventoryKey answers NULL_KEY for it.
    private const uint InvSoundCurrent = 0x7fff_ffff & ~0x8000u;

    // The seven texture names, in the scrambled order they are added. Read
    // back by index they must come out in Halcyon's InvNameComparer order:
    // "!bang", "1st", "a", "A2", "zz", "~tilde", "éaccent".
    private static readonly (string Name, UUID Asset, UUID Item)[] InvSortItems =
    {
        ("a", new("00000000-0000-0000-0000-0000447000c3"), new("00000000-0000-0000-0000-0000447000d3")),
        ("!bang", new("00000000-0000-0000-0000-0000447000c1"), new("00000000-0000-0000-0000-0000447000d1")),
        ("A2", new("00000000-0000-0000-0000-0000447000c4"), new("00000000-0000-0000-0000-0000447000d4")),
        ("1st", new("00000000-0000-0000-0000-0000447000c2"), new("00000000-0000-0000-0000-0000447000d2")),
        ("~tilde", new("00000000-0000-0000-0000-0000447000c6"), new("00000000-0000-0000-0000-0000447000d6")),
        ("zz", new("00000000-0000-0000-0000-0000447000c5"), new("00000000-0000-0000-0000-0000447000d5")),
        ("éaccent", new("00000000-0000-0000-0000-0000447000c7"), new("00000000-0000-0000-0000-0000447000d7")),
    };

    // ── The cases ────────────────────────────────────────────────────────────

    // The LSL expression that prints `expr`'s answer in brackets, so an empty
    // one is visibly empty: `"[" + expr + "]"`.
    private static string Bx(string expr) => "\"[\" + " + expr + " + \"]\"";

    // One llSay line per case, the case name then the bracketed answer. The
    // integer answers are cast to a string so the concatenation is the LSL the
    // compiler accepts; the text and key answers print as they are.
    private static readonly (string Name, string Expr)[] InvCases =
    {
        // llGetInventoryNumber: every type, the empty ones and ALL.
        ("num_all", Bx("(string)llGetInventoryNumber(-1)")),
        ("num_texture", Bx("(string)llGetInventoryNumber(0)")),
        ("num_sound", Bx("(string)llGetInventoryNumber(1)")),
        ("num_landmark", Bx("(string)llGetInventoryNumber(3)")),
        ("num_object", Bx("(string)llGetInventoryNumber(6)")),
        ("num_notecard", Bx("(string)llGetInventoryNumber(7)")),
        ("num_script", Bx("(string)llGetInventoryNumber(10)")),
        ("num_animation", Bx("(string)llGetInventoryNumber(20)")),
        ("num_clothing", Bx("(string)llGetInventoryNumber(5)")),
        ("num_missing_type", Bx("(string)llGetInventoryNumber(999)")),

        // llGetInventoryName over the texture type, in the LSL order, then the
        // index rules and the ALL order (first and last of the thirteen) and a
        // type with no items.
        ("name_tex_0", Bx("llGetInventoryName(0, 0)")),
        ("name_tex_1", Bx("llGetInventoryName(0, 1)")),
        ("name_tex_2", Bx("llGetInventoryName(0, 2)")),
        ("name_tex_3", Bx("llGetInventoryName(0, 3)")),
        ("name_tex_4", Bx("llGetInventoryName(0, 4)")),
        ("name_tex_5", Bx("llGetInventoryName(0, 5)")),
        ("name_tex_6", Bx("llGetInventoryName(0, 6)")),
        ("name_tex_past", Bx("llGetInventoryName(0, 7)")),
        ("name_tex_99", Bx("llGetInventoryName(0, 99)")),
        ("name_tex_neg", Bx("llGetInventoryName(0, -1)")),
        ("name_all_first", Bx("llGetInventoryName(-1, 0)")),
        ("name_all_last", Bx("llGetInventoryName(-1, 12)")),
        ("name_notecard", Bx("llGetInventoryName(7, 0)")),
        ("name_missing_type", Bx("llGetInventoryName(5, 0)")),

        // llGetInventoryType: one item of each type, the script's own, a miss
        // and the exact-case rule (the item is "a", so "A" matches nothing).
        ("type_texture", Bx("(string)llGetInventoryType(\"a\")")),
        ("type_sound", Bx("(string)llGetInventoryType(\"Q447Snd\")")),
        ("type_landmark", Bx("(string)llGetInventoryType(\"Q447Land\")")),
        ("type_object", Bx("(string)llGetInventoryType(\"Q447Mask\")")),
        ("type_notecard", Bx("(string)llGetInventoryType(\"Q447Card\")")),
        ("type_script", Bx("(string)llGetInventoryType(\"script1\")")),
        ("type_animation", Bx("(string)llGetInventoryType(\"Q447Anim\")")),
        ("type_missing", Bx("(string)llGetInventoryType(\"Q447Nope\")")),
        ("type_exact_case", Bx("(string)llGetInventoryType(\"A\")")),

        // llGetInventoryKey: the calling script's own item (IsMyScript), a
        // full-perm item, the item the owner cannot copy, the mask item and a
        // miss.
        ("key_script", Bx("(string)llGetInventoryKey(\"script1\")")),
        ("key_notecard", Bx("(string)llGetInventoryKey(\"Q447Card\")")),
        ("key_nocopy", Bx("(string)llGetInventoryKey(\"Q447Snd\")")),
        ("key_mask_item", Bx("(string)llGetInventoryKey(\"Q447Mask\")")),
        ("key_missing", Bx("(string)llGetInventoryKey(\"Q447Nope\")")),

        // llGetInventoryCreator: the card's creator, the script's own (the
        // creator the rez's item carries) and the miss, which shouts.
        ("creator_card", Bx("(string)llGetInventoryCreator(\"Q447Card\")")),
        ("creator_script", Bx("(string)llGetInventoryCreator(\"script1\")")),
        ("creator_missing", Bx("(string)llGetInventoryCreator(\"Q447Nope\")")),

        // llGetInventoryDesc: the card's and the sound's descriptions, the
        // script's own null description (present, so empty with no shout) and
        // the miss, which shouts.
        ("desc_card", Bx("llGetInventoryDesc(\"Q447Card\")")),
        ("desc_sound", Bx("llGetInventoryDesc(\"Q447Snd\")")),
        ("desc_script", Bx("llGetInventoryDesc(\"script1\")")),
        ("desc_missing", Bx("llGetInventoryDesc(\"Q447Nope\")")),

        // llGetInventoryAcquireTime: the card's creation date, the script's
        // own (the pinned date the rewrite above gives it) and the miss, which
        // shouts.
        ("acquire_card", Bx("llGetInventoryAcquireTime(\"Q447Card\")")),
        ("acquire_script", Bx("llGetInventoryAcquireTime(\"script1\")")),
        ("acquire_missing", Bx("llGetInventoryAcquireTime(\"Q447Nope\")")),

        // llGetInventoryPermMask over the mask item's five different words,
        // an index outside them, a negative index and a missing item.
        ("mask_base", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", 0)")),
        ("mask_current", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", 1)")),
        ("mask_group", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", 2)")),
        ("mask_everyone", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", 3)")),
        ("mask_next", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", 4)")),
        ("mask_invalid", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", 5)")),
        ("mask_negative", Bx("(string)llGetInventoryPermMask(\"Q447Mask\", -1)")),
        ("mask_missing_item", Bx("(string)llGetInventoryPermMask(\"Q447Nope\", 0)")),
    };

    // ── The script ───────────────────────────────────────────────────────────

    // The script: one llSay line per case, in list order. The name is the
    // case's own, so the recording's lines are named by the cases.
    private static string InvScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in InvCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The one section: the solo prim with its items and the sequence script
    /// rezzed into it, every said line and miss shout recorded in order.
    /// </summary>
    private static string RunInventory(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = InvPart,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        AddInventoryItems(part);
        var run = RunInventoryScript(h, part, InvScript, InvCases.Length);
        Line(sb, "section inventory");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(InvScript))));
        Line(sb, "prim " + InvPart + " owner " + Owner);
        WriteInventorySaid(sb, run.Said);
        Line(sb, "queue " + run.Queue);
        return sb.ToString();
    }

    /// <summary>
    /// The section's items: the seven texture sort names, the notecard, the
    /// sound (whose CurrentPermissions drop the copy bit), the animation, the
    /// landmark and the mask object, each at the pinned ids, creator, creation
    /// date and description. The permission words are the pinned ones; every
    /// other field keeps the item's default (the full mask, the zero creator,
    /// the zero date, the null description).
    /// </summary>
    private static void AddInventoryItems(SceneObjectPart part)
    {
        foreach (var (name, asset, item) in InvSortItems)
        {
            part.Inventory.AddInventoryItem(new TaskInventoryItem
            {
                Name = name,
                AssetID = asset,
                ItemID = item,
                Type = (int)OpenMetaverse.AssetType.Texture,
                InvType = (int)OpenMetaverse.InventoryType.Texture,
                CreatorID = InvCreatorSort,
                CreationDate = InvSortDate,
                Description = "sort",
            }, true);
        }

        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = "Q447Card",
            AssetID = InvCardAsset,
            ItemID = InvCardItem,
            Type = (int)OpenMetaverse.AssetType.Notecard,
            InvType = (int)OpenMetaverse.InventoryType.Notecard,
            CreatorID = InvCreatorCard,
            CreationDate = InvCardDate,
            Description = "card desc",
        }, true);

        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = "Q447Snd",
            AssetID = InvSoundAsset,
            ItemID = InvSoundItem,
            Type = (int)OpenMetaverse.AssetType.Sound,
            InvType = (int)OpenMetaverse.InventoryType.Sound,
            CreatorID = InvCreatorCard,
            CreationDate = InvCardDate,
            Description = "snd desc",
            // Every bit but copy: IsFullPerm is false, so the key is NULL_KEY.
            CurrentPermissions = InvSoundCurrent,
        }, true);

        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = "Q447Anim",
            AssetID = InvAnimAsset,
            ItemID = InvAnimItem,
            Type = (int)OpenMetaverse.AssetType.Animation,
            InvType = (int)OpenMetaverse.InventoryType.Animation,
            CreatorID = InvCreatorCard,
            CreationDate = InvCardDate,
            Description = "anim desc",
        }, true);

        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = "Q447Land",
            AssetID = InvLandAsset,
            ItemID = InvLandItem,
            Type = (int)OpenMetaverse.AssetType.Landmark,
            InvType = (int)OpenMetaverse.InventoryType.Landmark,
            CreatorID = InvCreatorCard,
            CreationDate = InvCardDate,
            Description = "land desc",
        }, true);

        part.Inventory.AddInventoryItem(new TaskInventoryItem
        {
            Name = "Q447Mask",
            AssetID = InvMaskAsset,
            ItemID = InvMaskItem,
            Type = (int)OpenMetaverse.AssetType.Object,
            InvType = (int)OpenMetaverse.InventoryType.Object,
            CreatorID = InvCreatorCard,
            CreationDate = InvCardDate,
            Description = "mask desc",
            BasePermissions = InvMaskBase,
            CurrentPermissions = InvMaskCurrent,
            GroupPermissions = InvMaskGroup,
            EveryonePermissions = InvMaskEveryone,
            NextPermissions = InvMaskNext,
        }, true);
    }

    /// <summary>
    /// One section's run: add the script item to <paramref name="part"/> at the
    /// pinned ids, hand it to the engine, pump until it said every case and
    /// waits, and record every said line and miss shout in order. The run fails
    /// loudly unless the script settled on every case and shouted exactly the
    /// three miss shouts the three missing-name cases make.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunInventoryScript(
        SchedulerHarness h, SceneObjectPart part, string script, int caseCount)
    {
        // The compiler's own verdict first: a script that does not compile
        // never reaches an interpreter, and the loader drops the load to the
        // engine's log, which the run cannot see, so the run says it here.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the inventory script does not compile: {compiler.Report}");
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        // The item and its asset go in at the pinned ids and the date the
        // item's constructor stamped with the wall clock is pinned too, all of
        // it before the engine sees the item: a load the loader has posted is
        // dropped when the item's asset id moves under it, so a rewrite after
        // the rez leaves the section with no interpreter and nothing said
        // (PhloxScriptLoader.cs 862-867 and 515-522).
        var added = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, InvScriptItem, InvScriptAsset, InvScriptName, script);
        Require(added != null, "AddScript made no item");
        UUID item = added.ItemID;
        Require(item == InvScriptItem, "the script item is not at the pinned item id");
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the add");
        var scriptItem = part.Inventory.GetInventoryItem(item);
        scriptItem.CreationDate = InvScriptDate;
        part.Inventory.UpdateInventoryItem(scriptItem);
        Require(part.Inventory.GetInventoryItem(item).AssetID == InvScriptAsset,
            "the script item's asset id did not take the pinned value");
        Require(part.Inventory.GetInventoryItem(item).CreationDate == InvScriptDate,
            "the script item's creation date did not take the pinned value");
        Require(part.Inventory.GetInventoryItem(item).Name == InvScriptName,
            "the script item's name did not take the pinned value");
        RezScriptAt(h, part, item, script);

        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the inventory script did not say every case: " + h.Diagnose(item)
                + " " + LoaderView(h, part) + " status=" + h.StatusOf(item)
                + " onRunQueue=" + h.IsOnRunQueue(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the inventory script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != caseCount)
            throw new InvalidOperationException($"the inventory run said {said} channel-0 lines, not {caseCount}");
        // The three miss shouts: the creator's (ScriptShoutError) and the desc
        // and acquire-time ones (ShoutError), each on DEBUG_CHANNEL.
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 3)
            throw new InvalidOperationException($"the inventory run shouted {errors} times, not the three the misses make");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>
    /// Hand a script item that is already in <paramref name="part"/>'s inventory
    /// to the engine: its private <c>OnRezScript</c>, invoked exactly as the
    /// harness's own <c>RezScriptInto</c> invokes it (SchedulerHarness.cs
    /// 311-319), which is the entry the region's script rez reaches. This set
    /// calls it itself because it puts the item in the inventory first, at the
    /// pinned item and asset ids, so the load the engine posts carries the asset
    /// the recording needs.
    /// </summary>
    private static void RezScriptAt(SchedulerHarness h, SceneObjectPart part, UUID item, string script)
    {
        MethodInfo rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez != null, "the engine has no OnRezScript");
        rez.Invoke(h.Engine, new object[] { part.LocalId, item, script, 0, false, h.Engine.Name, 0 });
    }

    /// <summary>
    /// The loader's own view of a load that never started, for the failure
    /// message. <see cref="SchedulerHarness.Diagnose"/> reads its item off the
    /// harness's own prim, so its <c>invItem</c> says nothing about a section's
    /// part, and its three queue counts cannot tell a load the engine never took
    /// from one the loader dropped — which is the difference this section's first
    /// run got wrong, the item's asset id having moved under a posted load.
    /// </summary>
    private static string LoaderView(SchedulerHarness h, SceneObjectPart part)
    {
        object Field(object owner, string name) => owner?.GetType()
            .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)?.GetValue(owner);
        int Count(object owner, string name) => Field(owner, name) is ICollection c ? c.Count : -1;
        object loader = h.Loader;
        IDictionary blocks = Field(loader, "m_PrimBlocks") as IDictionary;
        IDictionary deferred = Field(loader, "m_DeferredByPrim") as IDictionary;
        object outstanding = Field(loader, "m_CompilesOutstanding");
        return $"loaderPending={Count(loader, "m_PendingLoads")} " +
               $"loaderWaiting={Count(loader, "m_WaitingForCompile")} " +
               $"loaderLoaded={Count(loader, "m_LoadedScripts")} " +
               $"compilesOutstanding={(outstanding is int n ? n : -1)} " +
               $"primBlocked={blocks?.Contains(part.LocalId) ?? false} " +
               $"primDeferred={deferred?.Contains(part.LocalId) ?? false}";
    }

    /// <summary>
    /// One section's said lines — the channel-0 answers and the
    /// DEBUG_CHANNEL miss shouts alike, in the order the run made them — as
    /// hex, each with its channel.
    /// </summary>
    private static void WriteInventorySaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}