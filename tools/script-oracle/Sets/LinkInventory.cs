// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// link-inventory.txt: Q432d's worked example for need 4 — the caller's own
// item id and an answer that carries a shout, through the two
// `iwGetLinkInventory*` scene reads (LSLSystemAPI.cs 6016-6026 and 6031-6042
// at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a), three sections:
//
// - key: the solo prim's answer shapes for iwGetLinkInventoryKey — the
//   full-perm item's asset, the copy-only item's NULL_KEY (AssetKeyIfFullPerm,
//   7207-7209, over IsFullPerm's Transfer|Modify|Copy block, 7193-7199 and
//   Util.cs 54-80), the nil-asset item's NULL_KEY, and the calling script's
//   own item answering its asset with its perms zeroed — IsMyScript (5443-
//   5445) is the only path left that can answer it — plus a link past the
//   prim count, which selects nothing (GetLinkParts' default branch, 7072-
//   7078) and answers NULL_KEY. The key never shouts.
// - creator: the solo prim's iwGetLinkInventoryCreator — the hit's creator
//   id, the miss's "" with Halcyon's "No item named '...'" shout on the debug
//   channel (ScriptShoutError, 269-273, over ShoutError, 658-663), and the
//   link-past-the-count case, which the pin answers NULL_KEY silently (its own
//   test, LinkInventoryOrderTests.cs 109). A solo prim's LinkNum is 0
//   (SceneObjectGroup.cs 4394's own comment, SetRootPart at 2898), so the
//   miss takes the no-suffix branch of 6039.
// - creator-link: the same read over a root-and-child linkset, the script in
//   the root — the child's creator at link 2, the child miss's " in link 2"
//   suffix, the root miss's " in link 0" suffix (linking renumbers the root to
//   1, SceneObjectGroup.cs 4394-4398, so the no-suffix branch no longer
//   holds), and the LINK_SET miss's " in link -1" (GetLinkParts yields every
//   prim ordered by LinkNum, 7056-7058). The root miss and the creator
//   section's miss together pin that the suffix turns on the selected part's
//   LinkNum, not on the part count.
//
// The items are notecards added at fixed ids with their perms set explicitly —
// a fresh item defaults to 0x7FFFFFFF (TaskInventoryItem.cs 119), which
// already carries the full block, so every case that turns the perm gate on or
// off sets its mask itself. The key section's script item is renamed, given a
// fixed asset and zeroed after the rez: the load is queued (PhloxScriptLoader.cs
// 261-275), so the overwrite lands before the script runs, and the zero is
// what leaves IsMyScript the only path that can answer the "own" case.
//
// Every fact is the function's own return value: each case says its result
// beside its name, and the debug-channel shouts are recorded in the order they
// fire — a miss shouts while its expression evaluates, before the say. The
// queue is 0 everywhere: these reads post no script event.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class LinkInventorySet : RecordingSet
    {
        public override string Name => "link-inventory";

        public override string Record(string revision, bool yengine) => RunLinkInventory(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("link-inventory-key.lsl", KeyScript),
                ("link-inventory-key-cases.txt", CasesText(KeyCases)),
                ("link-inventory-creator.lsl", CreatorScript),
                ("link-inventory-creator-cases.txt", CasesText(CreatorCases)),
                ("link-inventory-creator-link.lsl", CreatorLinkScript),
                ("link-inventory-creator-link-cases.txt", CasesText(CreatorLinkCases)),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ────────────

    // The linkset prims: the solo prim of the key and creator sections, and
    // the root of the linkset section.
    private static readonly UUID LiRoot = new("00000000-0000-0000-0000-0000432d0005");
    private static readonly UUID LiChild = new("00000000-0000-0000-0000-0000432d0006");

    // The inventory items, their assets, the script item's own id and asset
    // and the two creators.
    private static readonly UUID LiNoteItem = new("00000000-0000-0000-0000-0000432d0121");
    private static readonly UUID LiNoteAsset = new("00000000-0000-0000-0000-0000432d0201");
    private static readonly UUID LiCopyItem = new("00000000-0000-0000-0000-0000432d0122");
    private static readonly UUID LiCopyAsset = new("00000000-0000-0000-0000-0000432d0202");
    private static readonly UUID LiNilItem = new("00000000-0000-0000-0000-0000432d0123");
    private static readonly UUID LiNilAsset = new("00000000-0000-0000-0000-0000432d0203");
    private static readonly UUID LiOwnItem = new("00000000-0000-0000-0000-0000432d0126");
    private static readonly UUID LiOwnAsset = new("00000000-0000-0000-0000-0000432d0204");
    private static readonly UUID LiNote2Item = new("00000000-0000-0000-0000-0000432d0124");
    private static readonly UUID LiNote2Asset = new("00000000-0000-0000-0000-0000432d0205");
    private static readonly UUID LiChildNoteItem = new("00000000-0000-0000-0000-0000432d0125");
    private static readonly UUID LiChildNoteAsset = new("00000000-0000-0000-0000-0000432d0206");
    private static readonly UUID LiCreator1 = new("00000000-0000-0000-0000-0000432d0301");
    private static readonly UUID LiCreator2 = new("00000000-0000-0000-0000-0000432d0302");

    // Util.cs 54-80: the three perms IsFullPerm (LSLSystemAPI.cs 7193-7199)
    // compares an item's mask against. A fresh item defaults to 0x7FFFFFFF
    // (TaskInventoryItem.cs 119), which already carries the block, so every
    // case that turns the gate on or off sets its mask itself.
    private const uint LiFullPerms = 0x0000E000;
    private const uint LiCopyPerms = 0x00008000;

    // ── The scripts ──────────────────────────────────────────────────────────

    // The key section's cases: the four answer shapes and the link past the
    // prim count. The key never shouts, so the run's debug count is zero.
    private static readonly (string Name, string Expr)[] KeyCases =
    {
        ("full", "iwGetLinkInventoryKey(0, \"Q432dNote\")"),
        ("copy", "iwGetLinkInventoryKey(0, \"Q432dCopy\")"),
        ("nil", "iwGetLinkInventoryKey(0, \"Q432dNilAsset\")"),
        ("own", "iwGetLinkInventoryKey(0, \"Q432dOwn\")"),
        ("absent", "iwGetLinkInventoryKey(0, \"Q432dAbsent\")"),
        ("oob", "iwGetLinkInventoryKey(5, \"Q432dNote\")"),
    };

    // The creator section's cases: the hit, the miss that shouts the no-suffix
    // wording, and the past-the-count link the pin answers silently.
    private static readonly (string Name, string Expr)[] CreatorCases =
    {
        ("hit", "iwGetLinkInventoryCreator(0, \"Q432dNote2\")"),
        ("miss", "iwGetLinkInventoryCreator(0, \"Q432dAbsent\")"),
        ("oob", "iwGetLinkInventoryCreator(5, \"Q432dAbsent\")"),
    };

    // The linkset section's cases: the child's hit, then the three misses —
    // the child's, the root's (LinkNum 1 after linking, so the suffix holds)
    // and LINK_SET's.
    private static readonly (string Name, string Expr)[] CreatorLinkCases =
    {
        ("child-hit", "iwGetLinkInventoryCreator(2, \"Q432dChildNote\")"),
        ("child-miss", "iwGetLinkInventoryCreator(2, \"Q432dAbsent\")"),
        ("root-miss", "iwGetLinkInventoryCreator(0, \"Q432dAbsent\")"),
        ("set-miss", "iwGetLinkInventoryCreator(LINK_SET, \"Q432dAbsent\")"),
    };

    private static string KeyScript => LiBuild(KeyCases);

    private static string CreatorScript => LiBuild(CreatorCases);

    private static string CreatorLinkScript => LiBuild(CreatorLinkCases);

    private static string LiBuild((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The runs ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The three sections, each on its own harness: the key shapes on the solo
    /// prim, the creator's hit, miss and silent past-the-count on the same
    /// solo prim, and the suffix logic over a root-and-child linkset.
    /// </summary>
    private static string RunLinkInventory(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunLiKey(sb, yengine);
        RunLiCreator(sb, yengine);
        RunLiCreatorLink(sb, yengine);
        return sb.ToString();
    }

    /// <summary>
    /// The key section: the solo prim with the four answer shapes and the
    /// past-the-count link, and the script rezzed into it from an item born
    /// correct — the "Q432dOwn" the section asks for, with its mask zeroed.
    /// </summary>
    private static void RunLiKey(StringBuilder sb, bool yengine)
    {
        using var h = LiHarness(yengine);
        var part = LiPart(LiRoot, PrimName);
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        AddLiItem(h, part, "Q432dNote", LiNoteItem, LiNoteAsset, LiFullPerms, null);
        AddLiItem(h, part, "Q432dCopy", LiCopyItem, LiCopyAsset, LiCopyPerms, null);
        var nil = AddLiItem(h, part, "Q432dNilAsset", LiNilItem, LiNilAsset, LiCopyPerms, null);
        // The nil-asset item: the asset stored at its fixed id, then the item's
        // asset id zeroed the way a deleted asset leaves it — directly, because
        // the inventory's update refuses the zero: UpdateInventoryItem restores
        // the old asset when the incoming one is zero (SceneObjectPartInventory.cs
        // 1427-1428), so an update here would silently leave …0203 in place.
        nil.AssetID = UUID.Zero;

        var script = KeyScript;
        // The script item is born correct, not overwritten after the rez: the
        // first recording run of this set rez-then-overwrote the item — a new
        // name, asset and a zeroed mask through UpdateInventoryItem — and the
        // queued load never started (no interpreter, no says), the pin's own
        // save path treating a script item's asset change as a remove and a
        // re-rez (SchedulerHarness.ResaveScript fires both after its update).
        // AddScript stores the asset at the fixed id and names the item, the
        // perms go to zero on the returned item directly — the way the pin's
        // own perm-mask test mutates the item it added
        // (LinkInventoryOrderTests.cs 91) — so nothing touches the item after
        // the rez, and the zero is what leaves IsMyScript the only path that
        // can answer the "own" case.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the key script does not compile: {compiler.Report}");
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        var own = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, LiOwnItem, LiOwnAsset, "Q432dOwn", script);
        Require(own != null, "the script item was not added");
        own.CurrentPermissions = 0;
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez != null, "the engine carries no OnRezScript");
        rez!.Invoke(h.Engine, new object[] { part.LocalId, own.ItemID, script, 0, false, h.Engine.Name, 0 });
        UUID item = own.ItemID;
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the rez");

        var (said, queue) = PumpLiScript(h, item, "key", KeyCases.Length, 0);
        Line(sb, "section key");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        WriteLiSaid(sb, said);
        Line(sb, "queue " + queue);
    }

    /// <summary>
    /// The creator section: the solo prim's hit, its miss with the no-suffix
    /// shout, and the past-the-count link the pin answers NULL_KEY silently.
    /// </summary>
    private static void RunLiCreator(StringBuilder sb, bool yengine)
    {
        using var h = LiHarness(yengine);
        var part = LiPart(LiRoot, PrimName);
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        AddLiItem(h, part, "Q432dNote2", LiNote2Item, LiNote2Asset, LiCopyPerms, LiCreator1);

        var script = CreatorScript;
        UUID item = RezLiScript(h, part, "creator", script);
        var (said, queue) = PumpLiScript(h, item, "creator", CreatorCases.Length, 1);
        Line(sb, "section creator");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        WriteLiSaid(sb, said);
        Line(sb, "queue " + queue);
    }

    /// <summary>
    /// The creator-link section: the root and the child as pinned parts, the
    /// script in the root, and the three misses whose suffixes tell the
    /// selections apart.
    /// </summary>
    private static void RunLiCreatorLink(StringBuilder sb, bool yengine)
    {
        using var h = LiHarness(yengine);
        var root = LiPart(LiRoot, PrimName);
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = PrimAt;
        var child = LiPart(LiChild, "Child");
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        // The child's item goes in while the child is still its own group, so
        // the add cannot land on the wrong part's inventory.
        AddLiItem(h, child, "Q432dChildNote", LiChildNoteItem, LiChildNoteAsset, LiCopyPerms, LiCreator2);
        // OnRezScript resolves the script's host through the scene's own
        // lookup (PhloxEngine.cs 807), so a child the scene no longer resolves
        // after the link would rez into a null host; the run fails here
        // instead of recording it.
        rootGroup.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");

        var script = CreatorLinkScript;
        UUID item = RezLiScript(h, root, "creator-link", script);
        var (said, queue) = PumpLiScript(h, item, "creator-link", CreatorLinkCases.Length, 3);
        Line(sb, "section creator-link");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        WriteLiSaid(sb, said);
        Line(sb, "queue " + queue);
    }

    /// <summary>
    /// The harness every section runs on: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness LiHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    private static SceneObjectPart LiPart(UUID uuid, string name) =>
        new(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
        };

    /// <summary>
    /// One notecard item at the section's fixed ids, its perms set to what the
    /// case turns on or off and its creator set when the case reads one. The
    /// fields go on the item the inventory holds directly, the way the pin's
    /// own perm-mask test mutates the item it added
    /// (LinkInventoryOrderTests.cs 91): the reads answer from the live
    /// inventory, and the inventory's update is not a neutral write — it fires
    /// `TriggerScriptChangedEvent(Changed.INVENTORY)`
    /// (SceneObjectPartInventory.cs 1437-1438) and refuses a zeroed asset
    /// (1427-1428), so the set keeps it away from everything around a queued
    /// load.
    /// </summary>
    private static TaskInventoryItem AddLiItem(
        SchedulerHarness h, SceneObjectPart part, string name, UUID item, UUID asset, uint perms, UUID? creator)
    {
        var added = TaskInventoryHelpers.AddNotecard(h.Scene.AssetService, part, name, item, asset, name + " body");
        added.CurrentPermissions = perms;
        if (creator.HasValue)
        {
            added.CreatorID = creator.Value;
        }
        return added;
    }

    /// <summary>
    /// The section's rez: the compiler's own verdict first (a script that does
    /// not compile never reaches an interpreter, and the loader drops the load
    /// to the engine's log, which the run cannot see), then the part's liveness
    /// the rez resolves its host through (PhloxEngine.cs 807), then the script
    /// itself.
    /// </summary>
    private static UUID RezLiScript(SchedulerHarness h, SceneObjectPart part, string section, string script)
    {
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        UUID item = h.RezScriptInto(part, script);
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the rez");
        return item;
    }

    /// <summary>
    /// One section's pump: until every case said and the script waits, then a
    /// fixed window so a line that comes later is recorded too. The run holds
    /// every say on channel 0 or the debug channel, the channel-0 count is the
    /// case count, and the debug count is what the section's misses shout — a
    /// say on any other channel, a missing case say or a shout that did not
    /// fire fails the run before the recording is written.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) PumpLiScript(
        SchedulerHarness h, UUID item, string section, int caseCount, int expectedDebug)
    {
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException($"the {section} script did not say every case: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException($"the {section} script is " + h.RunStateOf(item));
        foreach (var (channel, _) in h.SaidOn)
            if (channel != 0 && channel != DebugChannel)
                throw new InvalidOperationException("the " + section + " script said on channel " + channel);
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != caseCount)
            throw new InvalidOperationException($"the {section} run said {said} channel-0 lines, not {caseCount}");
        int debug = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (debug != expectedDebug)
            throw new InvalidOperationException($"the {section} run shouted {debug} times, not {expectedDebug}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>
    /// The said lines in the order they fired, each with its channel: the
    /// debug-channel shouts sit beside the case says they preceded, which is
    /// the order the pin spoke them in.
    /// </summary>
    private static void WriteLiSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}