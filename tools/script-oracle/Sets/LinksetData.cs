// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// linkset-data.txt: P4.G4.1's linkset data (Q440) — llLinksetDataWrite,
// llLinksetDataRead, llLinksetDataCountKeys, llLinksetDataAvailable and
// llLinksetDataReset with the `linkset_data` event they post — recorded
// against the pin. Two sections, one harness each.
//
// `write-read-reset`: a two-prim linkset — the root at link 1, the child at
// link 2, linked with the region's own `LinkToGroup` path — holds the
// writer in the root and the listener in the child. The writer runs the
// row's sequence inside `state_entry` and says every figure: the write, the
// overwrite, the same-value write, the read of a missing key, the empty
// name, the empty value (the delete), the delete of a missing key, the
// blank key, the counts and the available figures after each step, the
// reset, and the second reset the empty store answers silently. Every
// change posts `linkset_data` through the pin's own chain
// (`LSLSystemAPI.cs` 17147-17154 → `PhloxEngine.cs` 2070-2088 →
// `DrainPrimLane` 2022-2058): every LSL item of every part of the group
// hears it, the writer's own prim included, so both scripts carry a
// handler and both say what they received — a fan-out that skipped the
// writing prim, reordered the events or dropped one fails the compare.
// The two scripts are pumped by a group of event taps, each pass wrapping
// every tap's pending events, waiting for the engine's object posts to
// reach the scheduler (`PhloxEngine.ObjectPostsInFlight`) and wrapping
// again before the execution pass, so no event runs unwrapped.
//
// `quota`: a solo prim whose script fills the byte account past its cap.
// The value is a 16-character seed doubled ten times — 16384 characters,
// built in the script so the source stays small and the engine's own
// script-memory limit (131072 bytes, `MemoryInfo.cs` 26) is never near its
// ceiling: the doubling's peak holds the two operands of the last one.
// Eight writes of the 16386-byte cost each carry `BytesUsed` to 131088,
// past the cap, and still answer 0 — the account's free figure is tested
// before the write and clamps at 0 after it (`LinksetDataAccountingDelta`
// 385-392, TB224), so the ninth write is refused (1), a shrinking write is
// refused (1), and one delete gives the cost back (0, free 16370). The
// handler says the action, the name and the value's first 16 characters —
// the whole value would fill the recording with identical hex eight times
// over, and the arithmetic pins the length: `a7 0` holds the used figure
// at 131088 = 8 × 16386, and the store line the count and both figures
// the pin's own object carries. The `args` lines are section one's: every
// value there is short enough to carry whole.
//
// The lines, per section, in order: `section <name>`; `engine`; one
// `script <role> <sha256>` per script, tying the run to its source; one
// `prim <role> <uuid> owner <owner> at <pos> link <n>` per prim; the
// `event <role> <TYPE> ran|dropped` lines each tap finished with, in its
// completion order; the `detect <role> LINKSET_DATA <count|null>` and —
// section one only — `args <role> LINKSET_DATA <action> <name-hex>
// <value-hex>` lines of every posted event in arrival order, the detect
// array the post carries being the empty one the engine builds from the
// null `DetectParams` (`PhloxEngine.cs` 2073-2074, `ConvertDetectParams`
// 2477-2479), told from none; the `said <role> <channel> <hex>` lines,
// split by the role prefix each script's own lines carry, because the two
// scripts' queues run concurrently at the pin and the order across them
// is the pin's race; the `store <role> <shape>` lines, the store each
// prim's part carries after the run — `null` for the pin's null store, or
// `<count> <used> <free>` as the pin's object holds them; and the `queue
// <role> <count>` lines, every queue empty.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class LinksetDataSet : RecordingSet
    {
        public override string Name => "linkset-data";

        public override string Record(string revision, bool yengine) => RunLinksetData(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("linkset-data-writer.lsl", WriterScript),
                ("linkset-data-listener.lsl", LinksetListenerScript),
                ("linkset-data-quota.lsl", QuotaScript),
            };
    }

    // The run's prim ids, the Q440 block's own: no other set names them
    // (the recording's script hashes tie each run to its source, and the
    // prim lines tie it to these ids).
    private static readonly UUID Section1RootId = new("00000000-0000-0000-0000-000044000001");
    private static readonly UUID Section1ChildId = new("00000000-0000-0000-0000-000044000002");
    private static readonly UUID QuotaRootId = new("00000000-0000-0000-0000-000044000003");
    private static readonly Vector3 Section1RootAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 Section1ChildAt = new(14.5f, 40f, 23f);
    private static readonly Vector3 QuotaAt = new(16.5f, 40f, 23f);

    // The three scripts. The writer says every figure with a `writer ` /
    // `quota ` prefix and carries a `linkset_data` handler of its own, so
    // the writing prim hearing its own events is on the record; the
    // listener in the section one child says what it received with a
    // `listener ` prefix; the quota script builds the 16384-character
    // value by doubling and says each write's answer and the account's
    // figures.
    private const string WriterScript =
        "// P4.G4.1's writer: in the root prim of the two-prim linkset, it runs\n"
        + "// the row's sequence inside state_entry and says every figure.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        integer r;\n"
        + "        llSay(0, \"writer entry\");\n"
        + "        r = llLinksetDataWrite(\"alpha\", \"one\");\n"
        + "        llSay(0, \"writer w1 \" + (string)r);\n"
        + "        llSay(0, \"writer c1 \" + (string)llLinksetDataCountKeys());\n"
        + "        llSay(0, \"writer a1 \" + (string)llLinksetDataAvailable());\n"
        + "        llSay(0, \"writer r1 \" + llLinksetDataRead(\"alpha\"));\n"
        + "        r = llLinksetDataWrite(\"alpha\", \"two\");\n"
        + "        llSay(0, \"writer w2 \" + (string)r);\n"
        + "        r = llLinksetDataWrite(\"alpha\", \"two\");\n"
        + "        llSay(0, \"writer w3 \" + (string)r);\n"
        + "        llSay(0, \"writer a2 \" + (string)llLinksetDataAvailable());\n"
        + "        llSay(0, \"writer r2 \" + llLinksetDataRead(\"beta\"));\n"
        + "        r = llLinksetDataWrite(\"\", \"x\");\n"
        + "        llSay(0, \"writer w4 \" + (string)r);\n"
        + "        r = llLinksetDataWrite(\"gamma\", \"v\");\n"
        + "        llSay(0, \"writer w5 \" + (string)r);\n"
        + "        llSay(0, \"writer a3 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"gamma\", \"\");\n"
        + "        llSay(0, \"writer w6 \" + (string)r);\n"
        + "        llSay(0, \"writer a4 \" + (string)llLinksetDataAvailable());\n"
        + "        llSay(0, \"writer r3 \" + llLinksetDataRead(\"gamma\"));\n"
        + "        r = llLinksetDataWrite(\"delta\", \"\");\n"
        + "        llSay(0, \"writer w7 \" + (string)r);\n"
        + "        r = llLinksetDataWrite(\" \", \"x\");\n"
        + "        llSay(0, \"writer w8 \" + (string)r);\n"
        + "        llSay(0, \"writer c2 \" + (string)llLinksetDataCountKeys());\n"
        + "        llLinksetDataReset();\n"
        + "        llSay(0, \"writer c3 \" + (string)llLinksetDataCountKeys());\n"
        + "        llSay(0, \"writer a5 \" + (string)llLinksetDataAvailable());\n"
        + "        llSay(0, \"writer r4 \" + llLinksetDataRead(\"alpha\"));\n"
        + "        llLinksetDataReset();\n"
        + "        llSay(0, \"writer done\");\n"
        + "    }\n"
        + "    linkset_data(integer action, string name, string value)\n    {\n"
        + "        llSay(0, \"writer got \" + (string)action + \" \" + name + \" \" + value);\n    }\n"
        + "}\n";

    private const string LinksetListenerScript =
        "// P4.G4.1's listener: in the child prim of the same linkset, it hears\n"
        + "// every linkset_data the writer's calls post.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n        llSay(0, \"listener entry\");\n    }\n"
        + "    linkset_data(integer action, string name, string value)\n    {\n"
        + "        llSay(0, \"listener got \" + (string)action + \" \" + name + \" \" + value);\n    }\n"
        + "}\n";

    private const string QuotaScript =
        "// P4.G4.1's quota writer: a solo prim whose script fills the byte\n"
        + "// account past its cap with eight 16384-byte values — the seed\n"
        + "// doubled ten times — then proves the account's figures.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"quota entry\");\n"
        + "        string v = \"0123456789abcdef\";\n"
        + "        integer i;\n"
        + "        for (i = 0; i < 10; i = i + 1) v = v + v;\n"
        + "        integer r;\n"
        + "        r = llLinksetDataWrite(\"q0\", v);\n"
        + "        llSay(0, \"quota w0 \" + (string)r);\n"
        + "        llSay(0, \"quota a0 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q1\", v);\n"
        + "        llSay(0, \"quota w1 \" + (string)r);\n"
        + "        llSay(0, \"quota a1 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q2\", v);\n"
        + "        llSay(0, \"quota w2 \" + (string)r);\n"
        + "        llSay(0, \"quota a2 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q3\", v);\n"
        + "        llSay(0, \"quota w3 \" + (string)r);\n"
        + "        llSay(0, \"quota a3 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q4\", v);\n"
        + "        llSay(0, \"quota w4 \" + (string)r);\n"
        + "        llSay(0, \"quota a4 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q5\", v);\n"
        + "        llSay(0, \"quota w5 \" + (string)r);\n"
        + "        llSay(0, \"quota a5 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q6\", v);\n"
        + "        llSay(0, \"quota w6 \" + (string)r);\n"
        + "        llSay(0, \"quota a6 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q7\", v);\n"
        + "        llSay(0, \"quota w7 \" + (string)r);\n"
        + "        llSay(0, \"quota a7 \" + (string)llLinksetDataAvailable());\n"
        + "        r = llLinksetDataWrite(\"q8\", v);\n"
        + "        llSay(0, \"quota w8 \" + (string)r);\n"
        + "        r = llLinksetDataWrite(\"q0\", \"small\");\n"
        + "        llSay(0, \"quota s0 \" + (string)r);\n"
        + "        r = llLinksetDataWrite(\"q3\", \"\");\n"
        + "        llSay(0, \"quota d3 \" + (string)r);\n"
        + "        llSay(0, \"quota c \" + (string)llLinksetDataCountKeys());\n"
        + "        llSay(0, \"quota f \" + (string)llLinksetDataAvailable());\n"
        + "        llSay(0, \"quota done\");\n"
        + "    }\n"
        + "    linkset_data(integer action, string name, string value)\n    {\n"
        + "        if (value == \"\")\n"
        + "            llSay(0, \"quota got \" + (string)action + \" \" + name + \" \");\n"
        + "        else\n"
        + "            llSay(0, \"quota got \" + (string)action + \" \" + name + \" \" + llGetSubString(value, 0, 15));\n    }\n"
        + "}\n";

    // The say counts each run must produce, the handler lines included: the
    // writer's 22 own lines and its 5 event lines, the listener's entry and
    // its 5, and the quota script's 23 own lines and its 9.
    private const int WriterSaidCount = 27;
    private const int ListenerSaidCount = 6;
    private const int QuotaSaidCount = 32;

    // The events each run posts: section one's five changes and the quota
    // section's eight writes plus its one delete.
    private const int Section1EventCount = 5;
    private const int QuotaEventCount = 9;

    // ── The run ───────────────────────────────────────────────────────────

    private static string RunLinksetData(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunWriteReadResetSection(sb, yengine);
        RunQuotaSection(sb, yengine);
        return sb.ToString();
    }

    /// <summary>
    /// The two-prim linkset: the writer in the root runs the row's sequence,
    /// the listener in the child hears every event, and both prims' stores
    /// and queues are recorded after the run.
    /// </summary>
    private static void RunWriteReadResetSection(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);

        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Root",
            UUID = Section1RootId,
            Scale = Vector3.One,
        };
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = Section1RootAt;

        var child = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Child",
            UUID = Section1ChildId,
            Scale = Vector3.One,
        };
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        childGroup.AbsolutePosition = Section1ChildAt;

        // The link, as the region makes it when the two prims are linked: the
        // child's group leaves the scene and its part joins the root's, the
        // root taking link 1 and the child link 2 (SceneObjectGroup.
        // LinkPartsToGroup). Neither prim holds a store yet, so the link's
        // merge block (4335-4350) has nothing to merge.
        rootGroup.LinkToGroup(childGroup);
        if (rootGroup.PrimCount != 2 || rootGroup.RootPart != root
            || child.ParentGroup != rootGroup || root.LinkNum != 1 || child.LinkNum != 2)
            throw new InvalidOperationException(
                "the linkset is not two prims at links 1 and 2: " + rootGroup.PrimCount
                + " prims, root link " + root.LinkNum + ", child link " + child.LinkNum);

        // The two scripts, one at a time so their entries run in a fixed
        // order: the listener in the child first, because the writer's
        // state_entry posts every event of the run, and the run posts only
        // once every receiver is loaded — the rule `link.txt`'s rezzes
        // follow before its touch raises the message. A listener rezzed
        // after the writer would be a receiver the posts found no loaded
        // item for. The writer is rezzed second, and its sequence runs in
        // its own entry.
        UUID listenerItem = h.RezScriptInto(child, LinksetListenerScript);
        var listenerTap = new EventTap(h, listenerItem);
        if (!listenerTap.PumpUntil(
                () => listenerTap.Finished(SupportedEventList.Events.STATE_ENTRY)
                    && h.RunStateOf(listenerItem) == "Waiting",
                Cap))
            throw new InvalidOperationException(
                "the listener did not finish state_entry: " + h.Diagnose(listenerItem));
        UUID writerItem = h.RezScriptInto(root, WriterScript);
        var writerTap = new EventTap(h, writerItem);
        var taps = new List<EventTap> { writerTap, listenerTap };

        if (!writerTap.PumpGroupUntil(taps,
                () => Settled(h, writerItem, listenerItem, taps,
                        Section1EventCount, WriterSaidCount + ListenerSaidCount),
                Cap))
            throw new InvalidOperationException(
                "the write-read-reset run did not finish: " + h.Diagnose(writerItem) + " / "
                + h.Diagnose(listenerItem));

        // A fixed window after it, so an event that comes later is recorded
        // too: the second reset's silence is a silence held inside a window,
        // not one taken before a late delivery could land.
        writerTap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(500));
        RequireSettled(h, writerItem, listenerItem, taps,
            Section1EventCount, WriterSaidCount + ListenerSaidCount);

        Line(sb, "section write-read-reset");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script writer " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(WriterScript))));
        Line(sb, "script listener " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(LinksetListenerScript))));
        Line(sb, "prim root " + Section1RootId + " owner " + Owner + " at " + V(Section1RootAt) + " link " + root.LinkNum);
        Line(sb, "prim child " + Section1ChildId + " owner " + Owner + " at " + V(Section1ChildAt) + " link " + child.LinkNum);
        WriteTapLines(sb, new[] { ("writer", writerTap), ("listener", listenerTap) }, true);
        WriteSaidLines(sb, h, ("writer", "writer "), ("listener", "listener "));
        // The reset nulled the root's store and the child never held one:
        // the pin's null reference, not an emptied store.
        Line(sb, "store root " + StoreShape(root.LinksetData));
        Line(sb, "store child " + StoreShape(child.LinksetData));
        Line(sb, "queue writer " + writerTap.Queue().Count);
        Line(sb, "queue listener " + listenerTap.Queue().Count);
    }

    /// <summary>
    /// The solo prim: the quota script's eight writes carry the account past
    /// its cap and still answer 0, the ninth and the shrinking write are
    /// refused, one delete gives its cost back, and the store the pin's
    /// object carries after the run is on the record.
    /// </summary>
    private static void RunQuotaSection(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);

        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Quota",
            UUID = QuotaRootId,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = QuotaAt;

        UUID quotaItem = h.RezScriptInto(root, QuotaScript);
        var quotaTap = new EventTap(h, quotaItem);
        var taps = new List<EventTap> { quotaTap };

        if (!quotaTap.PumpGroupUntil(taps,
                () => Settled(h, quotaItem, quotaItem, taps,
                        QuotaEventCount, QuotaSaidCount),
                Cap))
            throw new InvalidOperationException(
                "the quota run did not finish: " + h.Diagnose(quotaItem)
                + DiagnoseLoader(h.Loader, quotaItem)
                + $" localId={root.LocalId}"
                + (h.Scene.GetSceneObjectPart(root.LocalId) is null ? " part=UNRESOLVED" : " part=present")
                + (root.Inventory.GetInventoryItem(quotaItem) is null ? " inv=MISSING" : " inv=present"));

        quotaTap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(500));
        RequireSettled(h, quotaItem, quotaItem, taps, QuotaEventCount, QuotaSaidCount);

        Line(sb, "section quota");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script quota " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(QuotaScript))));
        Line(sb, "prim root " + QuotaRootId + " owner " + Owner + " at " + V(QuotaAt) + " link " + root.LinkNum);
        // The detect lines only: the eight values are the same 16384
        // characters, and their hex would fill the recording eight times
        // over. The said lines carry the first 16 of each, and the store
        // line and the script's own available figures carry the arithmetic
        // that pins the length: 7 entries at 114702 used leave 16370 free,
        // and the delete that got there gave back exactly one 16386-byte
        // entry from the 131088 the eight writes carried.
        WriteTapLines(sb, new[] { ("quota", quotaTap) }, false);
        WriteSaidLines(sb, h, ("quota", "quota "));
        Line(sb, "store root " + StoreShape(root.LinksetData));
        Line(sb, "queue quota " + quotaTap.Queue().Count);
    }

    // ── The shared shapes ──────────────────────────────────────────────────

    /// <summary>
    /// The run's settled state: both scripts idle, every event of the
    /// section finished, and every expected line said. One script's item is
    /// passed twice for a single-script section.
    /// </summary>
    private static bool Settled(
        SchedulerHarness h, UUID first, UUID second, List<EventTap> taps,
        int eventsPerScript, int saidCount)
        => h.RunStateOf(first) == "Waiting" && h.RunStateOf(second) == "Waiting"
            && taps.All(tap => tap.Finished(SupportedEventList.Events.STATE_ENTRY)
                && tap.Dones.Count(d => d.Type == SupportedEventList.Events.LINKSET_DATA) == eventsPerScript)
            && h.SaidOn.Count >= saidCount;

    /// <summary>The settled state required, after the fixed window: a run
    /// that had not arrived by the window fails loudly instead of recording
    /// a short file.</summary>
    private static void RequireSettled(
        SchedulerHarness h, UUID first, UUID second, List<EventTap> taps,
        int eventsPerScript, int saidCount)
    {
        if (!Settled(h, first, second, taps, eventsPerScript, saidCount))
            throw new InvalidOperationException(
                "the run did not settle: " + h.Diagnose(first) + " / " + h.Diagnose(second)
                + ", said " + h.SaidOn.Count + " of " + saidCount);
        if (h.SaidOn.Count != saidCount)
            throw new InvalidOperationException(
                $"the run said {h.SaidOn.Count} lines, not {saidCount}");
    }

    /// <summary>
    /// The per-tap lines: every event the tap finished with, in completion
    /// order, then the detect count of every posted `linkset_data` in
    /// arrival order — the array's recorded length or `null` for a post that
    /// carries no array at all, so the empty array the engine builds from
    /// the null `DetectParams` is told from none (the same shape
    /// `link.txt`'s detect lines carry) — and, when <paramref name="args"/>,
    /// the params of each. The quota section passes false: its eight values
    /// are the same 16384 characters, and their hex would fill the recording
    /// eight times over.
    /// </summary>
    private static void WriteTapLines(
        StringBuilder sb,
        (string Role, EventTap Tap)[] roles, bool args)
    {
        foreach (var (role, tap) in roles)
            foreach (string e in tap.Log)
                Line(sb, "event " + role + " " + e);
        foreach (var (role, tap) in roles)
            foreach (PostedEvent evt in tap.Seen())
            {
                if (evt.EventType != SupportedEventList.Events.LINKSET_DATA) continue;
                string detect = evt.DetectVars == null
                    ? "null"
                    : evt.DetectVars.Length.ToString(CultureInfo.InvariantCulture);
                Line(sb, "detect " + role + " " + evt.EventType + " " + detect);
                if (!args) continue;
                object[] post = evt.Args ?? Array.Empty<object>();
                if (post.Length != 3)
                    throw new InvalidOperationException("the linkset_data event carries " + post.Length + " params");
                Line(sb, "args " + role + " " + evt.EventType + " " + (int)post[0] + " "
                     + Hex(Encoding.UTF8.GetBytes((string)post[1])) + " "
                     + Hex(Encoding.UTF8.GetBytes((string)post[2])));
            }
    }

    /// <summary>
    /// The said lines, split by the role prefix each script's own lines
    /// carry: the scripts' queues run concurrently at the pin, so the order
    /// across scripts is the pin's race, and only each script's own order
    /// is fixed. A line no role claims fails the run.
    /// </summary>
    private static void WriteSaidLines(StringBuilder sb, SchedulerHarness h, params (string Role, string Prefix)[] roles)
    {
        foreach (var (role, prefix) in roles)
            foreach (var (channel, message) in h.SaidOn)
                if (message.StartsWith(prefix, StringComparison.Ordinal))
                    Line(sb, "said " + role + " " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        int claimed = h.SaidOn.Count(m => roles.Any(r => m.Message.StartsWith(r.Prefix, StringComparison.Ordinal)));
        if (claimed != h.SaidOn.Count)
            throw new InvalidOperationException(
                "the run said " + (h.SaidOn.Count - claimed) + " lines no role claims");
    }

    /// <summary>
    /// The store a prim's part carries: the pin's null reference, or its own
    /// count and both account figures as the object holds them.
    /// </summary>
    private static string StoreShape(OpenSim.Region.Framework.Scenes.LinksetData store) =>
        store == null
            ? "null"
            : store.Count() + " " + store.BytesUsed + " " + store.BytesFree;
}