// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// object-animation.txt: Q477's three object-animation functions —
// llGetObjectAnimationNames, llStartObjectAnimation and
// llStopObjectAnimation — recorded on the pin's Phlox engine
// (LSLSystemAPI.cs 16985-17014 at Pin10 7dbaf74dd6, over
// SceneObjectPart.cs 5981-6076 and ScriptUtils.cs 45-53), two sections:
//
// - inventory: a solo prim carrying five Animation-asset inventory items
//   (Q477Walk, Q477Sit, Q477Run, Q477Hop, and one named
//   3c59f7fe9dc847f98aafa9dd1fbc3bef). One script runs the whole sequence:
//   the empty read, a start, the same start twice (the pin refuses the
//   duplicate asset id and the list stands), two more starts, a stop of a
//   name not playing, a stop that folds case, a start after a stop — which
//   lands in the freed slot and the order shows (the .NET Dictionary's LIFO
//   hole reuse the probes in docs/found/Q477.md settled; a plain Vec append
//   answers the other order), a start under the hex name, a stop whose
//   argument is that hex name — a key the part does not play, which answers
//   false WITHOUT the name scan, so the hex-named entry stands — stops by
//   the dashed and the simple uuid spelling, a stop of the nil uuid (never
//   played; a parse that succeeded answers on its own), a stop by name, the
//   same hex-argument rule once more with the entry still playing, a stop by
//   the hex entry's own asset uuid, then the refusals over the emptied
//   collection: the empty argument, the space argument and a name nothing
//   plays, each answering false and changing nothing.
// - linkset: a root and a child, the script in the child and the child
//   carrying its own two Animation items. The root is seeded through the
//   part's own AddAnimation before the run and its names are recorded before
//   and after, so a child write that reached the root fails the compare; the
//   child's cases answer its own list, and a stop carrying the root's
//   animation name answers the child's list unchanged — the name scan is the
//   part's own collection, not the group's.
//
// Every started name is an inventory item of the part holding the script:
// the pin's DefaultAvatarAnimations fallback for a miss is not carried by
// Ferroan (its data is viewer-derived material AGENTS.md section 3 bars;
// docs/found/Q477.md records the divergence), and the harness carries no
// avataranimations.xml, so a miss would fault the run instead of recording
// it. The cases the fallback shapes cannot reach — a miss start, the
// zero-id and empty-name refusals inside AddAnimation behind a resolving
// lookup — are covered by the Ferroan tests beside the replay instead.
//
// The answers are the script's own text: the list's length over a comma
// dump of its names (llGetListLength and llDumpList2String, both declared
// by the engine), one llSay line per case on channel 0. The root's names
// are the harness's own reads off the part the scene holds.
// object-animation.lsl and object-animation-linkset.lsl are the two
// scripts, the two *-cases.txt the name and expression of every case. The
// Rust compare in
// crates/ferroan-scene/src/frame/tests/object_animation_replay.rs replays
// both sections on the Ferroan frame through the region-start path — the
// entry the bridge's part owner serves — and reads the parts' lists back
// through the frame.
//
// The section runs rezz into the placed part (TaskInventoryHelpers.AddScript
// plus the engine's OnRezScript through reflection, the harness's
// RezScriptInto), which is the rez entry; the answers are the engine's and
// the part's, not the region start's — the sequence is one state_entry's, so
// every case sees the cases before it.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ObjectAnimationSet : RecordingSet
    {
        public override string Name => "object-animation";

        public override string Record(string revision, bool yengine) => RunObjectAnimation(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("object-animation.lsl", ObjScript),
                ("object-animation-cases.txt", CasesText(ObjCases)),
                ("object-animation-linkset.lsl", ObjLinksetScript),
                ("object-animation-linkset-cases.txt", CasesText(ObjLinksetCases)),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ──────────

    // The parts: the inventory section's solo prim, and the linkset's root
    // and child.
    private static readonly UUID ObjInvPart = new("00000000-0000-0000-0000-000047700001");
    private static readonly UUID ObjLinkRoot = new("00000000-0000-0000-0000-000047700002");
    private static readonly UUID ObjLinkChild = new("00000000-0000-0000-0000-000047700003");

    // The animation assets and the inventory item ids that carry them.
    private static readonly UUID ObjWalkAsset = new("00000000-0000-0000-0000-0000477000a1");
    private static readonly UUID ObjSitAsset = new("00000000-0000-0000-0000-0000477000a2");
    private static readonly UUID ObjRunAsset = new("00000000-0000-0000-0000-0000477000a3");
    private static readonly UUID ObjHopAsset = new("00000000-0000-0000-0000-0000477000a4");
    private static readonly UUID ObjHexAsset = new("00000000-0000-0000-0000-0000477000a5");
    private static readonly UUID ObjChildSitAsset = new("00000000-0000-0000-0000-0000477000a6");
    private static readonly UUID ObjChildRunAsset = new("00000000-0000-0000-0000-0000477000a7");
    private static readonly UUID ObjRootWalkAsset = new("00000000-0000-0000-0000-0000477000a8");

    private static readonly UUID ObjWalkItem = new("00000000-0000-0000-0000-0000477000b1");
    private static readonly UUID ObjSitItem = new("00000000-0000-0000-0000-0000477000b2");
    private static readonly UUID ObjRunItem = new("00000000-0000-0000-0000-0000477000b3");
    private static readonly UUID ObjHopItem = new("00000000-0000-0000-0000-0000477000b4");
    private static readonly UUID ObjHexItem = new("00000000-0000-0000-0000-0000477000b5");
    private static readonly UUID ObjChildSitItem = new("00000000-0000-0000-0000-0000477000b6");
    private static readonly UUID ObjChildRunItem = new("00000000-0000-0000-0000-0000477000b7");

    // The inventory item whose name is a uuid's simple spelling: the entry
    // plays under its own asset id while its name parses as a different
    // key, which is what tells a parse that succeeded and skips the name
    // scan apart from a scan that would match (SceneObjectPart.cs
    // 6055-6069).
    private const string ObjHexName = "3c59f7fe9dc847f98aafa9dd1fbc3bef";

    // The nil uuid the stop cases parse and the part never plays.
    private const string ObjNilUuid = "00000000-0000-0000-0000-000000000000";

    // The root's seeded animation, through the part's own AddAnimation.
    private const string ObjRootWalkName = "Q477RootWalk";

    // ── The inventory cases ──────────────────────────────────────────────────

    // LSN reads the list the pin's llGetObjectAnimationNames answers — the
    // length over the comma dump — and START/STOP make the two void calls
    // expressions that answer the list after them: the read is the write's
    // proof, and one state_entry's sequence is the pin's one part's state.
    private const string ObjHelpers =
        "string LSN()\n{\n    return (string)llGetListLength(llGetObjectAnimationNames()) + \"/\" + llDumpList2String(llGetObjectAnimationNames(), \",\");\n}\n\n"
        + "string START(string n)\n{\n    llStartObjectAnimation(n);\n    return LSN();\n}\n\n"
        + "string STOP(string n)\n{\n    llStopObjectAnimation(n);\n    return LSN();\n}\n\n";

    private static readonly (string Name, string Expr)[] ObjCases =
    {
        ("empty0", "LSN()"),
        ("start_walk", "START(\"Q477Walk\")"),
        ("start_walk_again", "START(\"Q477Walk\")"),
        ("start_sit", "START(\"Q477Sit\")"),
        ("start_run", "START(\"Q477Run\")"),
        ("stop_missing", "STOP(\"Q477Nope\")"),
        ("stop_case_fold", "STOP(\"q477sit\")"),
        ("start_hop", "START(\"Q477Hop\")"),
        ("start_hexname", "START(\"" + ObjHexName + "\")"),
        ("stop_hex_arg_is_key", "STOP(\"" + ObjHexName + "\")"),
        ("stop_walk_by_uuid", "STOP(\"" + ObjWalkAsset + "\")"),
        ("stop_hop_by_simple_uuid", "STOP(\"" + ObjHopAsset.ToString().Replace("-", "") + "\")"),
        ("stop_nil_uuid", "STOP(\"" + ObjNilUuid + "\")"),
        ("stop_run_by_name", "STOP(\"Q477Run\")"),
        ("stop_hex_by_name_is_key", "STOP(\"" + ObjHexName + "\")"),
        ("stop_hex_by_uuid", "STOP(\"" + ObjHexAsset + "\")"),
        ("stop_empty_when_nothing", "STOP(\"\")"),
        ("stop_space_when_nothing", "STOP(\" \")"),
        ("stop_garbage", "STOP(\"not-a-uuid\")"),
    };

    // ── The linkset cases ────────────────────────────────────────────────────

    private static readonly (string Name, string Expr)[] ObjLinksetCases =
    {
        ("empty0", "LSN()"),
        ("start_sit", "START(\"Q477ChildSit\")"),
        ("start_run", "START(\"Q477ChildRun\")"),
        ("stop_sit", "STOP(\"Q477ChildSit\")"),
        ("stop_root_name", "STOP(\"" + ObjRootWalkName + "\")"),
        ("stop_missing", "STOP(\"Q477Nope\")"),
    };

    // ── The scripts ──────────────────────────────────────────────────────────

    // The script: the helpers, then one llSay line per case in list order.
    private static string ObjScript => ObjBuild(ObjCases);

    private static string ObjLinksetScript => ObjBuild(ObjLinksetCases);

    private static string ObjBuild((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ObjHelpers);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The two sections, one harness each: the solo prim's own list through
    /// the whole sequence, and the linkset's child answering its own list
    /// with the root's seeded entry recorded before and after.
    /// </summary>
    private static string RunObjectAnimation(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunObjectAnimationInventory(sb, yengine);
        RunObjectAnimationLinkset(sb, "linkset", yengine);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the object-animation sections: the chat throttle's
    /// config the said runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness ObjectAnimationHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// The inventory section: the solo prim with its five animation items
    /// and the sequence script rezzed into it.
    /// </summary>
    private static void RunObjectAnimationInventory(StringBuilder sb, bool yengine)
    {
        using var h = ObjectAnimationHarness(yengine);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = ObjInvPart,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        AddObjectAnimationItems(part, ObjInventory);
        var run = RunObjectAnimationScript(h, part, "inventory", ObjScript, ObjCases.Length);
        Line(sb, "section inventory");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ObjScript))));
        Line(sb, "prim " + ObjInvPart + " owner " + Owner);
        WriteObjectAnimationSaid(sb, run.Said);
        Line(sb, "queue " + run.Queue);
    }

    /// <summary>
    /// The linkset section: the root and the child as pinned parts, the root
    /// seeded through its own AddAnimation before the run, the script and
    /// the two animation items in the child. The root's names are recorded
    /// before the run and after it, off the part the scene holds.
    /// </summary>
    private static void RunObjectAnimationLinkset(StringBuilder sb, string section, bool yengine)
    {
        using var h = ObjectAnimationHarness(yengine);
        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "AnimRoot",
            UUID = ObjLinkRoot,
        };
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = PrimAt;
        var child = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "AnimChild",
            UUID = ObjLinkChild,
        };
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        // OnRezScript resolves the script's host through the scene's own
        // lookup (PhloxEngine.cs), so a child the scene no longer resolves
        // after the link would rez into a null host; the run fails here
        // instead of recording it.
        rootGroup.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        Require(root.AddAnimation(ObjRootWalkAsset, ObjRootWalkName),
            "the pin refuses to seed the root's animation");
        string rootBefore = string.Join(",", root.AnimationsNames.Values);
        AddObjectAnimationItems(child, ObjChildInventory);
        var run = RunObjectAnimationScript(h, child, section, ObjLinksetScript, ObjLinksetCases.Length);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ObjLinksetScript))));
        Line(sb, "prim root " + ObjLinkRoot + " owner " + Owner);
        Line(sb, "prim child " + ObjLinkChild + " owner " + Owner);
        Line(sb, "root-names before " + rootBefore);
        WriteObjectAnimationSaid(sb, run.Said);
        Line(sb, "root-names after " + string.Join(",", root.AnimationsNames.Values));
        Line(sb, "queue " + run.Queue);
    }

    private static readonly (string Name, UUID Asset, UUID Item)[] ObjInventory =
    {
        ("Q477Walk", ObjWalkAsset, ObjWalkItem),
        ("Q477Sit", ObjSitAsset, ObjSitItem),
        ("Q477Run", ObjRunAsset, ObjRunItem),
        ("Q477Hop", ObjHopAsset, ObjHopItem),
        (ObjHexName, ObjHexAsset, ObjHexItem),
    };

    private static readonly (string Name, UUID Asset, UUID Item)[] ObjChildInventory =
    {
        ("Q477ChildSit", ObjChildSitAsset, ObjChildSitItem),
        ("Q477ChildRun", ObjChildRunAsset, ObjChildRunItem),
    };

    /// <summary>
    /// The animation items a section's part carries: `GetInventoryItem`
    /// matches `item.Type` and the name at `StringComparison.Ordinal`
    /// (`SceneObjectPartInventory.cs` 1174-1188), so every item is an
    /// Animation asset of that name at the pinned ids.
    /// </summary>
    private static void AddObjectAnimationItems(SceneObjectPart part, (string Name, UUID Asset, UUID Item)[] items)
    {
        foreach (var (name, asset, item) in items)
        {
            part.Inventory.AddInventoryItem(new TaskInventoryItem
            {
                Name = name,
                AssetID = asset,
                ItemID = item,
                Type = (int)global::OpenMetaverse.AssetType.Animation,
                InvType = (int)global::OpenMetaverse.InventoryType.Animation,
            }, true);
        }
    }

    /// <summary>
    /// One section's run: rez the script into <paramref name="part"/>, pump
    /// until it said every case and waits, and record the lines and the
    /// queue. The run fails loudly unless the script settled on every case
    /// and shouted nothing: every started name resolves from the part's own
    /// inventory, so the pin's default-avatar fallback — which the harness
    /// carries no data for — is never reached.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunObjectAnimationScript(
        SchedulerHarness h, SceneObjectPart part, string section, string script, int caseCount)
    {
        // The compiler's own verdict first: a script that does not compile
        // never reaches an interpreter, and the loader drops the load to the
        // engine's log, which the run cannot see, so the run says it here.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        // The rez resolves the script's host through the scene's own lookup
        // (PhloxEngine.cs 807), so the part must be live before the script
        // goes in, and the items must land in its inventory.
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        UUID item = h.RezScriptInto(part, script);
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the rez");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the object-animation script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the object-animation script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != caseCount)
            throw new InvalidOperationException($"the object-animation run said {said} channel-0 lines, not {caseCount}");
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 0)
            throw new InvalidOperationException($"the object-animation run shouted {errors} times");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteObjectAnimationSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the object-animation script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}