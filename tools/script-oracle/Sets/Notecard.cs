// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// notecard.txt: Q375's six async notecard reads on the pin's real engine, the
// pauses on the same frozen clock the sleeps run moves by hand and the answers
// read out of the dataserver events the thread pool posts. The card is in the
// prim's inventory before each script rez's (TaskInventoryHelpers.AddNotecard,
// the pin's own helper, over the test scene's local asset service), so every
// read resolves an asset and the fetch path runs for real: the engine's cache
// is checked before each read (`cache`), the wake the call leaves is read back
// (`wake`, `wake-2` for the miss paths' second sleep), the event the answer
// rides is recorded from the posted event's own arguments (`ds`, the data's
// bytes in hex) with the count of events that ran (`ds-count`), and the script
// says the key verdict and the content verdict its source computes
// (`said`). The miss paths record their shout on the debug channel as its own
// line (`shout`), because an async fetch failure's shout races the script's own
// marker say and only each channel's order is fixed.
//
// The sections, in the order the run executes them:
//   line          the fetch path's line read: the 100 ms SL pause, the key the
//                 call answers and the event's text, "alpha".
//   count         the fetch path's count read: the same pause, the answer "3".
//   answers       the answers the card's shape forces, read in one harness so
//                 the first fetch caches the card for the rest: a negative
//                 line answers "", a past-end line the EOF marker "\n\n\n",
//                 the segment (0, 0, 3) the line's substring "alp" — its
//                 cached read the 1 ms of every 16th line from offset 0, the
//                 segment's past end the EOF marker.
//   cap           NotecardLineReadCharsMax = 8 cuts the long card's first line
//                 to "alpha-be", the pin's CutToUtf8Bytes at the configured cap.
//   embedded      a card whose asset carries embedded inventory items reads as
//                 an empty card: the count "0", the line the EOF marker.
//   cached        the cache's own observable: after the first read's event ran,
//                 the second read of the same line answers from the cache —
//                 `cache true` before it, the same pause (SL's 100 ms) and the
//                 same text, the event posted inline where the fetch path posts
//                 it from the pool.
//   miss          the name the inventory does not hold and that is not a UUID:
//                 the line read shouts and sleeps the throttle's 15 ms and
//                 answers NULL_KEY with no event; the count read shouts, then
//                 pauses the count miss's own 100 ms — the shout's 15 giving
//                 way to it within the call — and the marker's say sleeps 15
//                 again; the UUID name no asset holds takes the fetch path — the
//                 key, the 100 ms — and the fetch's failure shouts out of band.
//   wrongtype     an item named "card" whose asset is a texture: the fetch's
//                 type check (LSLSystemAPI.cs 420) fails the read — the key,
//                 the pause, the out-of-band shout, no event.
//   missing       the same with an asset the service does not hold (420's null
//                 branch): the same observables.
//   halcyon       NotecardPause = halcyon's numbers: the fetched line 25 ms,
//                 the cached line 1 (line 0) and none (line 1, not every 16th),
//                 the cached count 25, the fetched count 50.
//   link          the link variants over the one-prim linkset: the count
//                 fetches the card and takes SL's 100 ms and answers "3", and
//                 the count the name is in no part of — the variant's own
//                 shout, the miss's single 100 ms, no event.
//   link-empty    a link number no prim answers: the variant's shout, no pause
//                 at all (the Any() gate, 6358), NULL_KEY.
//
// Two paths the row names are not in this recording: the link-segment fetch
// and the fan-out of an answer to every script of the asker's prim. Both post
// the answer from the process-wide thread pool, and that post is not counted
// against the engine's object-post lanes — PostScriptEvent, not PostObjectEvent
// (PhloxEngine.cs 1777-1798) — so under load the scheduler's next pass can
// dequeue and start the event in the window before the tap's work-arrived
// hook wraps it, and the run stops with "an event ran that the tap did not
// see": the harness racing itself on the two paths whose answer the pump
// cannot wait for. Both are driven through Ferroan's real frame path beside
// the recording, in
// crates/ferroan-scene/src/frame/tests/notecard_replay.rs, against the pin's
// PostDataserverToPrim (PhloxEngine.cs 2137-2163) and LinkNotecardAssets
// (LSLSystemAPI.cs 6387-6399).
//
// Every script is rezzed under a fixed item and asset key of the row's key
// space (00000000-0000-0000-0000-00000375NNNN) and recorded with its source's
// SHA-256; notecard.lsl holds the scripts behind the same "// == <tag> =="
// marker lines. The asset keys are the loader's bytecode-cache key, one per
// script and not one per set, for the reason the creation set records: a script
// rezzed on an earlier script's key would run the earlier script. The Rust
// side is two files: notecard_oracle_replay.rs checks this file's recording —
// its digest, its section order and every script's hash against notecard.lsl —
// and notecard_replay.rs replays the behaviour through the frame.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class NotecardSet : RecordingSet
    {
        public override string Name => "notecard";

        public override string Record(string revision, bool yengine) => RunNotecards(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("notecard.lsl", NotecardLsl()) };
    }

    // ── The row's key space ───────────────────────────────────────────────────

    private const string NotecardKeyPrefix = "00000000-0000-0000-0000-00000375";

    private static UUID NotecardKey(string tail) => new(NotecardKeyPrefix + tail);

    // The card the reads name, the second card the halcyon count miss fetches,
    // the long card the cap cuts, the embedded card, the texture the wrongtype
    // section stores under a notecard item, the asset id the missing section's
    // item claims and never stores, and the UUID name the miss section reads.
    private static readonly UUID CardAsset = NotecardKey("0001");
    private static readonly UUID Card2Asset = NotecardKey("0002");
    private static readonly UUID LongCardAsset = NotecardKey("0003");
    private static readonly UUID EmbeddedAsset = NotecardKey("0004");
    private static readonly UUID WrongTypeAsset = NotecardKey("0005");
    private static readonly UUID MissingAsset = NotecardKey("0006");
    private static readonly UUID UuidMissName = NotecardKey("0007");

    // The card items, one per inventory that holds more than one card.
    private static readonly UUID CardItem = NotecardKey("0301");
    private static readonly UUID Card2Item = NotecardKey("0302");

    private const string CardText = "alpha\nbeta\ngamma\n";
    private const string LongCardText = "alpha-beta-gamma-delta\nsecond line here\n";

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>One script of the run: its tag, the fixed ids it rez's under and its source.</summary>
    private sealed record NotecardScript(string Tag, UUID Item, UUID Asset, string Name, string Source);

    // The pin's LSL front end (InWorldz.Phlox.Glue.CompilerFrontend) has no conditional
    // operator: its lexer cannot tokenise '?' at all, so every script below verdicts with if
    // statements and locals instead of "a ? b : c". A ternary here is a compile error, and the
    // script never loads (the recording run fails with "never slept", not with a usable error).

    /// <summary>A matcher: the read's key kept, the event's key and text verdicted against the recorded answer.</summary>
    private static string NotecardMatcher(string tag, string call, string literal) =>
        "key gQ = NULL_KEY;\n"
        + "default {\n"
        + "    state_entry() {\n        gQ = " + call + ";\n    }\n"
        + "    dataserver(key q, string data) {\n"
        + "        string verdict = \"mismatch\";\n"
        + "        if (q == gQ) verdict = \"match\";\n"
        + "        string content = \"differs\";\n"
        + "        if (data == \"" + literal + "\") content = \"want\";\n"
        + "        llSay(0, \"" + tag + " \" + verdict + \" \" + content);\n"
        + "    }\n"
        + "}\n";

    /// <summary>A marker: the call's own answer verdicted, for the paths that answer no event.</summary>
    private static string NotecardMarker(string tag, string call) =>
        "default {\n"
        + "    state_entry() {\n"
        + "        key q = " + call + ";\n"
        + "        string verdict = \"asked\";\n"
        + "        if (q == NULL_KEY) verdict = \"null-key\";\n"
        + "        llSay(0, \"" + tag + " \" + verdict);\n"
        + "    }\n"
        + "}\n";

    /// <summary>A silent reader: an empty dataserver handler, so the fetch's landing is waitable and nothing is said.</summary>
    private static string NotecardSilent(string call) =>
        "default {\n"
        + "    state_entry() {\n        " + call + ";\n    }\n"
        + "    dataserver(key q, string data) {\n    }\n"
        + "}\n";

    private static readonly NotecardScript[] NotecardScriptList =
    {
        new("line0", NotecardKey("0201"), NotecardKey("0101"), "line0",
            NotecardMatcher("line0", "llGetNotecardLine(\"card\", 0)", "alpha")),
        new("count0", NotecardKey("0202"), NotecardKey("0102"), "count0",
            NotecardMatcher("count0", "llGetNumberOfNotecardLines(\"card\")", "3")),
        new("neg", NotecardKey("0203"), NotecardKey("0103"), "neg",
            NotecardMatcher("neg", "llGetNotecardLine(\"card\", -1)", "")),
        new("past", NotecardKey("0204"), NotecardKey("0104"), "past",
            NotecardMatcher("past", "llGetNotecardLine(\"card\", 99)", "\\n\\n\\n")),
        new("seg", NotecardKey("0205"), NotecardKey("0105"), "seg",
            NotecardMatcher("seg", "iwGetNotecardSegment(\"card\", 0, 0, 3)", "alp")),
        new("segpast", NotecardKey("0206"), NotecardKey("0106"), "segpast",
            NotecardMatcher("segpast", "iwGetNotecardSegment(\"card\", 99, 0, 3)", "\\n\\n\\n")),
        new("cap", NotecardKey("0207"), NotecardKey("0107"), "cap",
            NotecardMatcher("cap", "llGetNotecardLine(\"card\", 0)", "alpha-be")),
        new("embcount", NotecardKey("0208"), NotecardKey("0108"), "embcount",
            NotecardMatcher("embcount", "llGetNumberOfNotecardLines(\"card\")", "0")),
        new("embline", NotecardKey("0209"), NotecardKey("0109"), "embline",
            NotecardMatcher("embline", "llGetNotecardLine(\"card\", 0)", "\\n\\n\\n")),
        new("c1", NotecardKey("020A"), NotecardKey("010A"), "c1",
            NotecardMatcher("c1", "llGetNotecardLine(\"card\", 1)", "beta")),
        new("c2", NotecardKey("020B"), NotecardKey("010B"), "c2",
            NotecardMatcher("c2", "llGetNotecardLine(\"card\", 1)", "beta")),
        new("missline", NotecardKey("020C"), NotecardKey("010C"), "missline",
            NotecardMarker("missline", "llGetNotecardLine(\"nope\", 0)")),
        new("misscount", NotecardKey("020D"), NotecardKey("010D"), "misscount",
            NotecardMarker("misscount", "llGetNumberOfNotecardLines(\"nope\")")),
        new("missuuid", NotecardKey("020E"), NotecardKey("010E"), "missuuid",
            NotecardMarker("missuuid", "llGetNotecardLine(\"" + UuidMissName + "\", 0)")),
        new("wtline", NotecardKey("020F"), NotecardKey("010F"), "wtline",
            NotecardMarker("wtline", "llGetNotecardLine(\"card\", 0)")),
        new("miline", NotecardKey("0210"), NotecardKey("0110"), "miline",
            NotecardMarker("miline", "llGetNotecardLine(\"card\", 0)")),
        new("h1", NotecardKey("0211"), NotecardKey("0111"), "h1",
            NotecardSilent("llGetNotecardLine(\"card\", 0)")),
        new("h2", NotecardKey("0212"), NotecardKey("0112"), "h2",
            NotecardSilent("llGetNotecardLine(\"card\", 1)")),
        new("h3", NotecardKey("0213"), NotecardKey("0113"), "h3",
            NotecardSilent("llGetNotecardLine(\"card\", 0)")),
        new("h4", NotecardKey("0214"), NotecardKey("0114"), "h4",
            NotecardSilent("llGetNumberOfNotecardLines(\"card\")")),
        new("h5", NotecardKey("0215"), NotecardKey("0115"), "h5",
            NotecardSilent("llGetNumberOfNotecardLines(\"card2\")")),
        new("l1", NotecardKey("0216"), NotecardKey("0116"), "l1",
            NotecardMatcher("l1", "iwGetLinkNumberOfNotecardLines(LINK_SET, \"card\")", "3")),
        new("l2", NotecardKey("0217"), NotecardKey("0117"), "l2",
            NotecardMarker("l2", "iwGetLinkNumberOfNotecardLines(LINK_SET, \"nope\")")),
        new("l3", NotecardKey("0218"), NotecardKey("0118"), "l3",
            NotecardMarker("l3", "iwGetLinkNotecardLine(999, \"card\", 0)")),
    };

    private static NotecardScript NotecardScriptBy(string tag)
        => NotecardScriptList.First(s => s.Tag == tag);

    /// <summary>notecard.lsl: the scripts, each behind a "// == &lt;tag> ==" marker line.</summary>
    private static string NotecardLsl()
    {
        var sb = new StringBuilder();
        foreach (NotecardScript s in NotecardScriptList)
        {
            Line(sb, "// == " + s.Tag + " ==");
            sb.Append(s.Source);
        }
        return sb.ToString();
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// Q375's recording. The engine clock is the pin's test seam
    /// (Clock.SetSourceForTesting), frozen and moved by hand as the sleeps run
    /// moves it, so every pause is read back exactly and every wake is the
    /// call's own. The engine runs its shipped anti-abuse defaults — every
    /// throttle on, NotecardPause at sl, the cache on — except where a section
    /// says otherwise in its harness and in the recording. Every section
    /// asserts the behavior it names before it records what the engine left.
    /// </summary>
    private static string RunNotecards(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunLineSection(yengine, ref now),
                RunCountSection(yengine, ref now),
                RunAnswersSection(yengine, ref now),
                RunCapSection(yengine, ref now),
                RunEmbeddedSection(yengine, ref now),
                RunCachedSection(yengine, ref now),
                RunMissSection(yengine, ref now),
                RunWrongTypeSection(yengine, ref now),
                RunMissingSection(yengine, ref now),
                RunHalcyonSection(yengine, ref now),
                RunLinkSection(yengine, ref now),
                RunLinkEmptySection(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the notecard sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the notecard run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            Line(sb, "card " + CardAsset + " " + CardItem);
            foreach (NotecardScript s in NotecardScriptList)
                Line(sb, "script " + s.Tag + " " + s.Item + " " + s.Asset + " " + s.Name + " "
                    + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(s.Source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    // ── Harness helpers ───────────────────────────────────────────────────────

    /// <summary>A harness for a notecard section: the sleeps section's stance, the section's own knobs added.</summary>
    private static SchedulerHarness NotecardHarness(bool yengine, Action<IConfigSource> configure = null)
    {
        var h = new SchedulerHarness(cfg => configure?.Invoke(cfg), withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>The chat throttle off: the content sections' marker says then sleep nothing, and their settles are the events' alone.</summary>
    private static Action<IConfigSource> NotecardChatOff =>
        cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");

    /// <summary>The card helper the pin's own tests use: an encoded notecard asset, stored, and the item naming it.</summary>
    private static void AddNotecardCard(SchedulerHarness h, string itemName, UUID item, UUID asset, string text)
        => TaskInventoryHelpers.AddNotecard(h.Scene.AssetService, h.Prim, itemName, item, asset, text);

    /// <summary>An inventory item that claims a notecard without the service holding one of that shape behind it.</summary>
    private static void AddClaimedNotecardItem(SchedulerHarness h, string name, UUID item, UUID asset)
    {
        var itemRow = new TaskInventoryItem
        {
            Name = name,
            AssetID = asset,
            ItemID = item,
            Type = (int)AssetType.Notecard,
            InvType = (int)InventoryType.Notecard,
        };
        h.Prim.Inventory.AddInventoryItem(itemRow, true);
    }

    /// <summary>
    /// Rez one of the run's scripts under its fixed ids, in a prim of its own.
    /// </summary>
    /// <remarks>
    /// The pin posts a notecard reply to every script in the prim that read it
    /// (PostDataserverToPrim, PhloxEngine.cs 2137-2152: the reply goes to every script in
    /// the prim, the asker getting only what it is still owed). Two scripts sharing the
    /// harness prim would each receive the other's answer and verdict it against their own
    /// query, so every read except the fan-out's — which rezze two scripts into one prim on
    /// purpose to record that broadcast — gets a prim of its own here. The engine's notecard
    /// cache is keyed by the card asset and shared across the harness's prims, so one
    /// section's first fetch still caches the card for its rest.
    /// </remarks>
    private static UUID RezNotecardScript(SchedulerHarness h, NotecardScript s)
    {
        var sog = SceneHelpers.AddSceneObject(h.Scene, "notecard prim", UUID.Random());
        var part = sog.RootPart;
        MirrorNotecardCards(h, part);
        return RezNotecardScriptInto(h, part, s);
    }

    /// <summary>
    /// Rez one of the run's scripts into a prim that already holds its card, as the fan-out
    /// sections do to put two scripts in one so the answer broadcasts between them.
    /// </summary>
    private static UUID RezNotecardScriptInto(SchedulerHarness h, SceneObjectPart part, NotecardScript s)
    {
        var item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, s.Item, s.Asset, s.Name, s.Source);
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez is not null, "the engine carries no OnRezScript");
        rez!.Invoke(h.Engine, new object[] { part.LocalId, item.ItemID, s.Source, 0, false, h.Engine.Name, 0 });
        return item.ItemID;
    }

    /// <summary>
    /// Copy every notecard item the harness prim carries — whatever the section set up: a
    /// plain card, a long one, a second card, one whose asset holds embedded inventory items,
    /// a texture claimed as a notecard, an asset the service does not hold, or none at all for
    /// the link number no prim answers — into a read's own prim under fresh item ids, so the
    /// script finds its card by name there. The assets are stored once, by the section; only
    /// the inventory items that name them are mirrored.
    /// </summary>
    private static void MirrorNotecardCards(SchedulerHarness h, SceneObjectPart part)
    {
        foreach (TaskInventoryItem card in h.Prim.Inventory.GetInventoryItems(InventoryType.Notecard))
            part.Inventory.AddInventoryItem(new TaskInventoryItem
            {
                Name = card.Name,
                AssetID = card.AssetID,
                ItemID = UUID.Random(),
                Type = card.Type,
                InvType = card.InvType,
            }, true);
    }

    /// <summary>Whether the engine's notecard cache holds the asset — the cache-hit sections' precondition.</summary>
    private static bool NotecardCardCached(SchedulerHarness h, UUID assetId)
    {
        object cache = h.Engine
            .GetType()
            .GetProperty("NotecardCache", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(h.Engine)!;
        return (bool)cache.GetType().GetMethod("IsCached")!.Invoke(cache, new object[] { assetId });
    }

    /// <summary>Pump until the script is suspended at its pause; the frozen clock holds it there.</summary>
    private static void WaitNotecardSleeping(SchedulerHarness h, EventTap tap, UUID item, string what)
    {
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "the notecard " + what + " never slept: " + h.Diagnose(item)
                + DiagnoseLoader(h.Loader, item));
    }

    /// <summary>Pump until the script settled; the frozen clock never wakes a sleeper on its own.</summary>
    private static void WaitNotecardWaiting(SchedulerHarness h, EventTap tap, UUID item, string what)
    {
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the notecard " + what + " never settled: " + h.Diagnose(item));
    }

    /// <summary>Pump until one of the script's dataserver events ran — the fetch's landing, or the inline post.</summary>
    private static void WaitNotecardEvent(SchedulerHarness h, EventTap tap, UUID item, string what)
    {
        if (!tap.PumpUntil(() => tap.Dones.Any(d => d.Type == SupportedEventList.Events.DATASERVER && d.Ran), Cap))
            throw new InvalidOperationException(
                "the notecard " + what + "'s answer never ran: " + h.Diagnose(item)
                + DiagnoseLoader(h.Loader, item));
    }

    /// <summary>Advance the frozen clock until the script settles, through however many sleeps its rest carries.</summary>
    private static void RunNotecardToWaiting(SchedulerHarness h, EventTap tap, UUID item, ref ulong now, string what)
    {
        for (int round = 0; round < 12; round++)
        {
            if (h.RunStateOf(item) == "Waiting") return;
            // Advance past whatever the script is asleep on, then run one pass: the frozen
            // clock wakes a sleeper only when a pass finds its wake due, and PumpUntil returns
            // without a pass while its condition already holds — so a settle loop that began
            // with the script asleep (the miss paths, whose read pauses before any event) would
            // find it asleep every round and never wake it. The pass makes the wake due; the
            // pump below then carries the rest to Waiting, or to the next sleep, which the
            // following round's advance clears.
            now += 1000;
            tap.Pass();
            if (!tap.PumpUntil(
                    () => h.RunStateOf(item) == "Waiting" || h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException(
                    "the notecard " + what + " never settled: " + h.Diagnose(item));
        }
        throw new InvalidOperationException(
            "the notecard " + what + " never settled: " + h.RunStateOf(item));
    }

    /// <summary>The read's second sleep, for the miss paths whose shout sleep precedes the read's own pause.</summary>
    private static string ReadNotecardSecondWake(SchedulerHarness h, EventTap tap, UUID item, ref ulong now)
    {
        // The script is asleep on its first pause here, so advance past it and run one pass —
        // as RunNotecardToWaiting does — to wake it and let the rest run to the second pause;
        // without the pass PumpUntil finds it asleep and returns the first wake, not the second.
        // The pump below then carries it to the second pause or to Waiting.
        now += 1000;
        tap.Pass();
        if (!tap.PumpUntil(
                () => h.RunStateOf(item) == "Sleeping" || h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the notecard read never settled: " + h.Diagnose(item));
        if (h.RunStateOf(item) != "Sleeping") return "none";
        return SleepRead(h, item).Wake;
    }

    /// <summary>The data of every dataserver event the tap saw run, in run order.</summary>
    private static string[] NotecardDsData(EventTap tap)
        => tap.Dones
            .Where(d => d.Type == SupportedEventList.Events.DATASERVER && d.Ran)
            .Select(d => (string)d.Evt.Args![1])
            .ToArray();

    /// <summary>The key of every dataserver event the tap saw run, in run order.</summary>
    private static string[] NotecardDsKeys(EventTap tap)
        => tap.Dones
            .Where(d => d.Type == SupportedEventList.Events.DATASERVER && d.Ran)
            .Select(d => (string)d.Evt.Args![0])
            .ToArray();

    private static string[] NotecardDsHexes(EventTap tap)
        => NotecardDsData(tap).Select(d => Hex(Encoding.UTF8.GetBytes(d))).ToArray();

    /// <summary>Record one read's observables: the cache's state, the wake stages, the events and their bytes.</summary>
    private static void RecordNotecardRead(
        StringBuilder sb, SchedulerHarness h, EventTap tap, NotecardScript s, UUID item,
        bool cachedBefore, string[] wakes, string[] dsHexes)
    {
        Line(sb, "read " + s.Tag);
        Line(sb, "cache " + (cachedBefore ? "true" : "false"));
        for (int i = 0; i < wakes.Length; i++)
            Line(sb, i == 0 ? "wake " + wakes[i] : "wake-" + (i + 1) + " " + wakes[i]);
        Line(sb, "ds-count " + dsHexes.Length);
        foreach (string hex in dsHexes) Line(sb, "ds " + hex);
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>Record the section's says: the debug channel's shout as its own line, the rest in order.</summary>
    private static void RecordNotecardSays(StringBuilder sb, SchedulerHarness h, int from, bool splitShout)
    {
        var says = h.SaidOn.Skip(from).ToList();
        if (!splitShout)
        {
            foreach (var (channel, message) in says)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            return;
        }
        foreach (var (channel, message) in says.Where(s => s.Channel == NotecardDebugChannel))
            Line(sb, "shout " + Hex(Encoding.UTF8.GetBytes(message)));
        foreach (var (channel, message) in says.Where(s => s.Channel != NotecardDebugChannel))
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
    }

    private const int NotecardDebugChannel = 2147483647;

    /// <summary>The section's debug-channel shouts, in order — the miss paths' one observable.</summary>
    private static List<string> NotecardShouts(SchedulerHarness h, int from)
        => h.SaidOn.Skip(from)
            .Where(s => s.Channel == NotecardDebugChannel)
            .Select(s => s.Message)
            .ToList();

    /// <summary>The section's channel-0 says, in order.</summary>
    private static List<string> NotecardPlainSays(SchedulerHarness h, int from)
        => h.SaidOn.Skip(from)
            .Where(s => s.Channel != NotecardDebugChannel)
            .Select(s => s.Message)
            .ToList();

    /// <summary>Require the run left no dataserver event at all — the miss paths' and the failure paths' one.</summary>
    private static void RequireNoEvent(EventTap tap, string what)
    {
        Require(!tap.Dones.Any(d => d.Type == SupportedEventList.Events.DATASERVER),
            "the notecard " + what + " posted a dataserver event the pin's failure paths do not");
    }

    // ── The sections ──────────────────────────────────────────────────────────

    /// <summary>The fetch path's line read: SL's 100 ms, the key answered, the event's text.</summary>
    private static Section RunLineSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        var s = NotecardScriptBy("line0");
        var sb = new StringBuilder();
        Line(sb, "section line");
        Line(sb, "config ChatThrottle false");
        bool cachedBefore = NotecardCardCached(h, CardAsset);
        int from = h.SaidOn.Count;
        UUID item = RezNotecardScript(h, s);
        var tap = new EventTap(h, item);
        WaitNotecardSleeping(h, tap, item, s.Tag);
        var wake = SleepRead(h, item);
        Require(wake.Wake == "100" && wake.State == "Sleeping",
            "the fetched line left wake " + wake.Wake + " state " + wake.State + ", not 100 Sleeping");
        now += 1000;
        WaitNotecardEvent(h, tap, item, s.Tag);
        RunNotecardToWaiting(h, tap, item, ref now, s.Tag);
        var ds = NotecardDsData(tap);
        Require(ds.Length == 1 && ds[0] == "alpha",
            "the event carried " + string.Join(",", ds) + ", not alpha");
        var says = NotecardPlainSays(h, from);
        Require(says.Count == 1 && says[0] == "line0 match want",
            "the matcher said " + string.Join(",", says) + ", not the match verdict");
        RecordNotecardRead(sb, h, tap, s, item, cachedBefore, new[] { wake.Wake }, NotecardDsHexes(tap));
        RecordNotecardSays(sb, h, from, false);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>The fetch path's count read: the same pause, the answer "3".</summary>
    private static Section RunCountSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        var s = NotecardScriptBy("count0");
        var sb = new StringBuilder();
        Line(sb, "section count");
        Line(sb, "config ChatThrottle false");
        bool cachedBefore = NotecardCardCached(h, CardAsset);
        int from = h.SaidOn.Count;
        UUID item = RezNotecardScript(h, s);
        var tap = new EventTap(h, item);
        WaitNotecardSleeping(h, tap, item, s.Tag);
        var wake = SleepRead(h, item);
        Require(wake.Wake == "100" && wake.State == "Sleeping",
            "the fetched count left wake " + wake.Wake + " state " + wake.State + ", not 100 Sleeping");
        now += 1000;
        WaitNotecardEvent(h, tap, item, s.Tag);
        RunNotecardToWaiting(h, tap, item, ref now, s.Tag);
        var ds = NotecardDsData(tap);
        Require(ds.Length == 1 && ds[0] == "3",
            "the event carried " + string.Join(",", ds) + ", not 3");
        var says = NotecardPlainSays(h, from);
        Require(says.Count == 1 && says[0] == "count0 match want",
            "the matcher said " + string.Join(",", says) + ", not the match verdict");
        RecordNotecardRead(sb, h, tap, s, item, cachedBefore, new[] { wake.Wake }, NotecardDsHexes(tap));
        RecordNotecardSays(sb, h, from, false);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// One harness, four reads, the first fetching and caching the card: the
    /// negative line, the past-end line, the segment's substring and the
    /// segment's past end — with the pauses their cache state leaves: the fetch
    /// and the cached line both SL's 100 ms, the cached segment of line 0 from
    /// offset 0 the 1 ms of every 16th line, and the cached segment of line 99
    /// no pause at all.
    /// </summary>
    private static Section RunAnswersSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        var sb = new StringBuilder();
        Line(sb, "section answers");
        Line(sb, "config ChatThrottle false");

        // The negative line: the fetch's 100 ms, the empty answer.
        var neg = NotecardScriptBy("neg");
        bool negCached = NotecardCardCached(h, CardAsset);
        int fromNeg = h.SaidOn.Count;
        UUID negItem = RezNotecardScript(h, neg);
        var negTap = new EventTap(h, negItem);
        WaitNotecardSleeping(h, negTap, negItem, neg.Tag);
        var negWake = SleepRead(h, negItem);
        Require(negWake.Wake == "100", "the negative line left wake " + negWake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, negTap, negItem, neg.Tag);
        RunNotecardToWaiting(h, negTap, negItem, ref now, neg.Tag);
        Require(NotecardDsData(negTap).SequenceEqual(new[] { "" }),
            "the negative line's event carried " + string.Join(",", NotecardDsData(negTap)) + ", not the empty text");
        Require(NotecardPlainSays(h, fromNeg).SequenceEqual(new[] { "neg match want" }),
            "the negative line's matcher said " + string.Join(",", NotecardPlainSays(h, fromNeg)));
        RecordNotecardRead(sb, h, negTap, neg, negItem, negCached, new[] { negWake.Wake }, NotecardDsHexes(negTap));
        RecordNotecardSays(sb, h, fromNeg, false);

        // The past-end line: cached now, SL's 100 ms, the EOF marker.
        var past = NotecardScriptBy("past");
        bool pastCached = NotecardCardCached(h, CardAsset);
        Require(pastCached, "the past-end read did not find the card cached");
        int fromPast = h.SaidOn.Count;
        UUID pastItem = RezNotecardScript(h, past);
        var pastTap = new EventTap(h, pastItem);
        WaitNotecardSleeping(h, pastTap, pastItem, past.Tag);
        var pastWake = SleepRead(h, pastItem);
        Require(pastWake.Wake == "100", "the past-end line left wake " + pastWake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, pastTap, pastItem, past.Tag);
        RunNotecardToWaiting(h, pastTap, pastItem, ref now, past.Tag);
        Require(NotecardDsData(pastTap).SequenceEqual(new[] { "\n\n\n" }),
            "the past-end line's event carried " + string.Join("|", NotecardDsData(pastTap)) + ", not the EOF marker");
        Require(NotecardPlainSays(h, fromPast).SequenceEqual(new[] { "past match want" }),
            "the past-end matcher said " + string.Join(",", NotecardPlainSays(h, fromPast)));
        RecordNotecardRead(sb, h, pastTap, past, pastItem, pastCached, new[] { pastWake.Wake }, NotecardDsHexes(pastTap));
        RecordNotecardSays(sb, h, fromPast, false);

        // The segment: cached, line 0 from offset 0 — the 1 ms of every 16th
        // line, under any pause setting — and the line's substring.
        var seg = NotecardScriptBy("seg");
        bool segCached = NotecardCardCached(h, CardAsset);
        Require(segCached, "the segment read did not find the card cached");
        int fromSeg = h.SaidOn.Count;
        UUID segItem = RezNotecardScript(h, seg);
        var segTap = new EventTap(h, segItem);
        WaitNotecardSleeping(h, segTap, segItem, seg.Tag);
        var segWake = SleepRead(h, segItem);
        Require(segWake.Wake == "1", "the cached segment left wake " + segWake.Wake + ", not 1");
        now += 1000;
        WaitNotecardEvent(h, segTap, segItem, seg.Tag);
        RunNotecardToWaiting(h, segTap, segItem, ref now, seg.Tag);
        Require(NotecardDsData(segTap).SequenceEqual(new[] { "alp" }),
            "the segment's event carried " + string.Join(",", NotecardDsData(segTap)) + ", not alp");
        Require(NotecardPlainSays(h, fromSeg).SequenceEqual(new[] { "seg match want" }),
            "the segment matcher said " + string.Join(",", NotecardPlainSays(h, fromSeg)));
        RecordNotecardRead(sb, h, segTap, seg, segItem, segCached, new[] { segWake.Wake }, NotecardDsHexes(segTap));
        RecordNotecardSays(sb, h, fromSeg, false);

        // The segment's past end: cached, line 99 — not every 16th, so no pause
        // at all — and the EOF marker.
        var segpast = NotecardScriptBy("segpast");
        bool segpastCached = NotecardCardCached(h, CardAsset);
        Require(segpastCached, "the past-end segment read did not find the card cached");
        int fromSegpast = h.SaidOn.Count;
        UUID segpastItem = RezNotecardScript(h, segpast);
        var segpastTap = new EventTap(h, segpastItem);
        WaitNotecardEvent(h, segpastTap, segpastItem, segpast.Tag);
        var segpastWake = SleepRead(h, segpastItem);
        Require(segpastWake.Wake == "none" && segpastWake.State == "Waiting",
            "the past-end segment slept: " + segpastWake.Wake + " " + segpastWake.State);
        RunNotecardToWaiting(h, segpastTap, segpastItem, ref now, segpast.Tag);
        Require(NotecardDsData(segpastTap).SequenceEqual(new[] { "\n\n\n" }),
            "the past-end segment's event carried " + string.Join("|", NotecardDsData(segpastTap)) + ", not the EOF marker");
        Require(NotecardPlainSays(h, fromSegpast).SequenceEqual(new[] { "segpast match want" }),
            "the past-end segment matcher said " + string.Join(",", NotecardPlainSays(h, fromSegpast)));
        RecordNotecardRead(sb, h, segpastTap, segpast, segpastItem, segpastCached,
            new[] { segpastWake.Wake }, NotecardDsHexes(segpastTap));
        RecordNotecardSays(sb, h, fromSegpast, false);

        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>The configured line cap cuts the long card's first line, the pin's CutToUtf8Bytes at the knob.</summary>
    private static Section RunCapSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, cfg =>
        {
            NotecardChatOff(cfg);
            cfg.Configs["InWorldz.Phlox"].Set("NotecardLineReadCharsMax", "8");
        });
        AddNotecardCard(h, "card", CardItem, LongCardAsset, LongCardText);
        var s = NotecardScriptBy("cap");
        var sb = new StringBuilder();
        Line(sb, "section cap");
        Line(sb, "config ChatThrottle false");
        Line(sb, "config NotecardLineReadCharsMax 8");
        bool cachedBefore = NotecardCardCached(h, LongCardAsset);
        int from = h.SaidOn.Count;
        UUID item = RezNotecardScript(h, s);
        var tap = new EventTap(h, item);
        WaitNotecardSleeping(h, tap, item, s.Tag);
        var wake = SleepRead(h, item);
        Require(wake.Wake == "100", "the capped read left wake " + wake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, tap, item, s.Tag);
        RunNotecardToWaiting(h, tap, item, ref now, s.Tag);
        var ds = NotecardDsData(tap);
        Require(ds.Length == 1 && ds[0] == "alpha-be",
            "the capped event carried " + string.Join(",", ds) + ", not the eight-byte cut");
        Require(NotecardPlainSays(h, from).SequenceEqual(new[] { "cap match want" }),
            "the cap matcher said " + string.Join(",", NotecardPlainSays(h, from)));
        RecordNotecardRead(sb, h, tap, s, item, cachedBefore, new[] { wake.Wake }, NotecardDsHexes(tap));
        RecordNotecardSays(sb, h, from, false);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The embedded card: HasEmbeddedItems (19558-19567) gives such an asset no
    /// text, so the count answers "0" and the line the EOF marker. The item
    /// claims the notecard; the asset's bytes carry the embedded marker the pin
    /// reads.
    /// </summary>
    private static Section RunEmbeddedSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        byte[] embedded = Encoding.ASCII.GetBytes(
            "Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 1\n}\n");
        h.Scene.AssetService.Store(
            AssetHelpers.CreateAsset(EmbeddedAsset, AssetType.Notecard, embedded, UUID.Zero));
        AddClaimedNotecardItem(h, "card", CardItem, EmbeddedAsset);
        var sb = new StringBuilder();
        Line(sb, "section embedded");
        Line(sb, "config ChatThrottle false");

        var embcount = NotecardScriptBy("embcount");
        bool countCached = NotecardCardCached(h, EmbeddedAsset);
        int fromCount = h.SaidOn.Count;
        UUID countItem = RezNotecardScript(h, embcount);
        var countTap = new EventTap(h, countItem);
        WaitNotecardSleeping(h, countTap, countItem, embcount.Tag);
        var countWake = SleepRead(h, countItem);
        Require(countWake.Wake == "100", "the embedded count left wake " + countWake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, countTap, countItem, embcount.Tag);
        RunNotecardToWaiting(h, countTap, countItem, ref now, embcount.Tag);
        Require(NotecardDsData(countTap).SequenceEqual(new[] { "0" }),
            "the embedded count's event carried " + string.Join(",", NotecardDsData(countTap)) + ", not 0");
        Require(NotecardPlainSays(h, fromCount).SequenceEqual(new[] { "embcount match want" }),
            "the embedded count matcher said " + string.Join(",", NotecardPlainSays(h, fromCount)));
        RecordNotecardRead(sb, h, countTap, embcount, countItem, countCached,
            new[] { countWake.Wake }, NotecardDsHexes(countTap));
        RecordNotecardSays(sb, h, fromCount, false);

        var embline = NotecardScriptBy("embline");
        bool lineCached = NotecardCardCached(h, EmbeddedAsset);
        Require(lineCached, "the embedded line read did not find the card cached");
        int fromLine = h.SaidOn.Count;
        UUID lineItem = RezNotecardScript(h, embline);
        var lineTap = new EventTap(h, lineItem);
        WaitNotecardSleeping(h, lineTap, lineItem, embline.Tag);
        var lineWake = SleepRead(h, lineItem);
        Require(lineWake.Wake == "100", "the embedded line left wake " + lineWake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, lineTap, lineItem, embline.Tag);
        RunNotecardToWaiting(h, lineTap, lineItem, ref now, embline.Tag);
        Require(NotecardDsData(lineTap).SequenceEqual(new[] { "\n\n\n" }),
            "the embedded line's event carried " + string.Join("|", NotecardDsData(lineTap)) + ", not the EOF marker");
        Require(NotecardPlainSays(h, fromLine).SequenceEqual(new[] { "embline match want" }),
            "the embedded line matcher said " + string.Join(",", NotecardPlainSays(h, fromLine)));
        RecordNotecardRead(sb, h, lineTap, embline, lineItem, lineCached,
            new[] { lineWake.Wake }, NotecardDsHexes(lineTap));
        RecordNotecardSays(sb, h, fromLine, false);

        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The cache's own observable: the first read fetches and its event's
    /// running proves the cache holds the card, and the second read of the same
    /// line answers from it — the precondition recorded before each read, the
    /// same SL pause and the same text after it.
    /// </summary>
    private static Section RunCachedSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        var sb = new StringBuilder();
        Line(sb, "section cached");
        Line(sb, "config ChatThrottle false");

        var c1 = NotecardScriptBy("c1");
        bool c1Cached = NotecardCardCached(h, CardAsset);
        int from1 = h.SaidOn.Count;
        UUID c1Item = RezNotecardScript(h, c1);
        var c1Tap = new EventTap(h, c1Item);
        WaitNotecardSleeping(h, c1Tap, c1Item, c1.Tag);
        var c1Wake = SleepRead(h, c1Item);
        Require(c1Wake.Wake == "100", "the first read left wake " + c1Wake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, c1Tap, c1Item, c1.Tag);
        RunNotecardToWaiting(h, c1Tap, c1Item, ref now, c1.Tag);
        Require(NotecardDsData(c1Tap).SequenceEqual(new[] { "beta" }),
            "the first read's event carried " + string.Join(",", NotecardDsData(c1Tap)) + ", not beta");
        Require(NotecardPlainSays(h, from1).SequenceEqual(new[] { "c1 match want" }),
            "the first read's matcher said " + string.Join(",", NotecardPlainSays(h, from1)));
        Require(NotecardCardCached(h, CardAsset), "the first read's fetch did not cache the card");
        RecordNotecardRead(sb, h, c1Tap, c1, c1Item, c1Cached, new[] { c1Wake.Wake }, NotecardDsHexes(c1Tap));
        RecordNotecardSays(sb, h, from1, false);

        var c2 = NotecardScriptBy("c2");
        bool c2Cached = NotecardCardCached(h, CardAsset);
        Require(c2Cached, "the cached read did not find the card cached");
        int from2 = h.SaidOn.Count;
        UUID c2Item = RezNotecardScript(h, c2);
        var c2Tap = new EventTap(h, c2Item);
        WaitNotecardSleeping(h, c2Tap, c2Item, c2.Tag);
        var c2Wake = SleepRead(h, c2Item);
        Require(c2Wake.Wake == "100", "the cached read left wake " + c2Wake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, c2Tap, c2Item, c2.Tag);
        RunNotecardToWaiting(h, c2Tap, c2Item, ref now, c2.Tag);
        Require(NotecardDsData(c2Tap).SequenceEqual(new[] { "beta" }),
            "the cached read's event carried " + string.Join(",", NotecardDsData(c2Tap)) + ", not beta");
        Require(NotecardPlainSays(h, from2).SequenceEqual(new[] { "c2 match want" }),
            "the cached read's matcher said " + string.Join(",", NotecardPlainSays(h, from2)));
        RecordNotecardRead(sb, h, c2Tap, c2, c2Item, c2Cached, new[] { c2Wake.Wake }, NotecardDsHexes(c2Tap));
        RecordNotecardSays(sb, h, from2, false);

        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The miss paths, under the shipped throttle: the name no inventory holds
    /// and that is not a UUID shouts the script's error and pauses — the line
    /// miss the shout's 15 ms, the count miss its own 100, which replaces that
    /// 15 within the call — answering NULL_KEY with no event. The marker's say
    /// then sleeps the throttle's 15 ms again, so the count miss's recording
    /// carries the read's 100 and the marker's 15 in that order. The UUID name
    /// no asset holds takes the fetch path — the key, the fetch's 100 ms — and
    /// the fetch's failure shouts out of band (420-427), which races the
    /// script's own marker, so the two channels are recorded apart.
    /// </summary>
    private static Section RunMissSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine);
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        var sb = new StringBuilder();
        Line(sb, "section miss");

        var missline = NotecardScriptBy("missline");
        bool lineCached = NotecardCardCached(h, CardAsset);
        int fromLine = h.SaidOn.Count;
        UUID lineItem = RezNotecardScript(h, missline);
        var lineTap = new EventTap(h, lineItem);
        WaitNotecardSleeping(h, lineTap, lineItem, missline.Tag);
        var lineWake = SleepRead(h, lineItem);
        Require(lineWake.Wake == "15" && lineWake.State == "Sleeping",
            "the missed line left wake " + lineWake.Wake + " state " + lineWake.State + ", not 15 Sleeping");
        now += 1000;
        RunNotecardToWaiting(h, lineTap, lineItem, ref now, missline.Tag);
        RequireNoEvent(lineTap, missline.Tag);
        var lineShouts = NotecardShouts(h, fromLine);
        Require(lineShouts.SequenceEqual(new[] { "Script error: Notecard 'nope' could not be found." }),
            "the missed line shouted " + string.Join("|", lineShouts));
        Require(NotecardPlainSays(h, fromLine).SequenceEqual(new[] { "missline null-key" }),
            "the missed line's marker said " + string.Join(",", NotecardPlainSays(h, fromLine)));
        RecordNotecardRead(sb, h, lineTap, missline, lineItem, lineCached,
            new[] { lineWake.Wake }, Array.Empty<string>());
        RecordNotecardSays(sb, h, fromLine, true);

        var misscount = NotecardScriptBy("misscount");
        int fromCount = h.SaidOn.Count;
        UUID countItem = RezNotecardScript(h, misscount);
        var countTap = new EventTap(h, countItem);
        WaitNotecardSleeping(h, countTap, countItem, misscount.Tag);
        var countWake = SleepRead(h, countItem);
        Require(countWake.Wake == "100", "the missed count's first wake is " + countWake.Wake + ", not 100");
        string secondWake = ReadNotecardSecondWake(h, countTap, countItem, ref now);
        Require(secondWake == "15", "the missed count's second wake is " + secondWake + ", not 15");
        RunNotecardToWaiting(h, countTap, countItem, ref now, misscount.Tag);
        RequireNoEvent(countTap, misscount.Tag);
        Require(NotecardShouts(h, fromCount).SequenceEqual(
                new[] { "Script error: Notecard 'nope' could not be found." }),
            "the missed count shouted " + string.Join("|", NotecardShouts(h, fromCount)));
        Require(NotecardPlainSays(h, fromCount).SequenceEqual(new[] { "misscount null-key" }),
            "the missed count's marker said " + string.Join(",", NotecardPlainSays(h, fromCount)));
        RecordNotecardRead(sb, h, countTap, misscount, countItem, lineCached,
            new[] { countWake.Wake, secondWake }, Array.Empty<string>());
        RecordNotecardSays(sb, h, fromCount, true);

        var missuuid = NotecardScriptBy("missuuid");
        int fromUuid = h.SaidOn.Count;
        UUID uuidItem = RezNotecardScript(h, missuuid);
        var uuidTap = new EventTap(h, uuidItem);
        WaitNotecardSleeping(h, uuidTap, uuidItem, missuuid.Tag);
        var uuidWake = SleepRead(h, uuidItem);
        Require(uuidWake.Wake == "100", "the uuid miss left wake " + uuidWake.Wake + ", not 100");
        now += 1000;
        RunNotecardToWaiting(h, uuidTap, uuidItem, ref now, missuuid.Tag);
        // The fetch's failure shout comes from the pool, out of band: give it a
        // real-time window, as the said-case runs give their late lines.
        uuidTap.PumpFor(TimeSpan.FromMilliseconds(500));
        RequireNoEvent(uuidTap, missuuid.Tag);
        Require(NotecardShouts(h, fromUuid).SequenceEqual(
                new[] { "Script error: Notecard '" + UuidMissName + "' could not be found." }),
            "the uuid miss shouted " + string.Join("|", NotecardShouts(h, fromUuid)));
        Require(NotecardPlainSays(h, fromUuid).SequenceEqual(new[] { "missuuid asked" }),
            "the uuid miss's marker said " + string.Join(",", NotecardPlainSays(h, fromUuid)));
        RecordNotecardRead(sb, h, uuidTap, missuuid, uuidItem, false,
            new[] { uuidWake.Wake }, Array.Empty<string>());
        RecordNotecardSays(sb, h, fromUuid, true);

        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The fetch's type check (420): an item named "card" whose asset is a
    /// texture. The read takes the fetch path — the key, the fetch's pause —
    /// and the failure shouts out of band with no event, the same observables
    /// as a miss.
    /// </summary>
    private static Section RunWrongTypeSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine);
        h.Scene.AssetService.Store(AssetHelpers.CreateAsset(
            WrongTypeAsset, AssetType.Texture, Encoding.UTF8.GetBytes("not a notecard"), UUID.Zero));
        AddClaimedNotecardItem(h, "card", CardItem, WrongTypeAsset);
        var s = NotecardScriptBy("wtline");
        var sb = new StringBuilder();
        Line(sb, "section wrongtype");
        int from = h.SaidOn.Count;
        UUID item = RezNotecardScript(h, s);
        var tap = new EventTap(h, item);
        WaitNotecardSleeping(h, tap, item, s.Tag);
        var wake = SleepRead(h, item);
        Require(wake.Wake == "100", "the wrong-type read left wake " + wake.Wake + ", not 100");
        now += 1000;
        RunNotecardToWaiting(h, tap, item, ref now, s.Tag);
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        RequireNoEvent(tap, s.Tag);
        Require(NotecardShouts(h, from).SequenceEqual(
                new[] { "Script error: Notecard 'card' could not be found." }),
            "the wrong-type read shouted " + string.Join("|", NotecardShouts(h, from)));
        Require(NotecardPlainSays(h, from).SequenceEqual(new[] { "wtline asked" }),
            "the wrong-type marker said " + string.Join(",", NotecardPlainSays(h, from)));
        RecordNotecardRead(sb, h, tap, s, item, false, new[] { wake.Wake }, Array.Empty<string>());
        RecordNotecardSays(sb, h, from, true);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>The fetch's null branch (420): the item names an asset the service does not hold.</summary>
    private static Section RunMissingSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine);
        AddClaimedNotecardItem(h, "card", CardItem, MissingAsset);
        var s = NotecardScriptBy("miline");
        var sb = new StringBuilder();
        Line(sb, "section missing");
        int from = h.SaidOn.Count;
        UUID item = RezNotecardScript(h, s);
        var tap = new EventTap(h, item);
        WaitNotecardSleeping(h, tap, item, s.Tag);
        var wake = SleepRead(h, item);
        Require(wake.Wake == "100", "the missing-asset read left wake " + wake.Wake + ", not 100");
        now += 1000;
        RunNotecardToWaiting(h, tap, item, ref now, s.Tag);
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        RequireNoEvent(tap, s.Tag);
        Require(NotecardShouts(h, from).SequenceEqual(
                new[] { "Script error: Notecard 'card' could not be found." }),
            "the missing-asset read shouted " + string.Join("|", NotecardShouts(h, from)));
        Require(NotecardPlainSays(h, from).SequenceEqual(new[] { "miline asked" }),
            "the missing-asset marker said " + string.Join(",", NotecardPlainSays(h, from)));
        RecordNotecardRead(sb, h, tap, s, item, false, new[] { wake.Wake }, Array.Empty<string>());
        RecordNotecardSays(sb, h, from, true);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// Halcyon's numbers under NotecardPause = halcyon: the fetched line 25 ms,
    /// the cached line 1 on every 16th line from offset 0 and none otherwise,
    /// the cached count 25, the fetched count 50. The silent readers' empty
    /// dataserver handlers make each fetch's landing waitable.
    /// </summary>
    private static Section RunHalcyonSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, cfg =>
        {
            NotecardChatOff(cfg);
            cfg.Configs["InWorldz.Phlox"].Set("NotecardPause", "halcyon");
        });
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        AddNotecardCard(h, "card2", Card2Item, Card2Asset, CardText);
        var sb = new StringBuilder();
        Line(sb, "section halcyon");
        Line(sb, "config ChatThrottle false");
        Line(sb, "config NotecardPause halcyon");

        // The fetched line: 25 ms.
        var h1 = NotecardScriptBy("h1");
        bool h1Cached = NotecardCardCached(h, CardAsset);
        UUID h1Item = RezNotecardScript(h, h1);
        var h1Tap = new EventTap(h, h1Item);
        WaitNotecardSleeping(h, h1Tap, h1Item, h1.Tag);
        var h1Wake = SleepRead(h, h1Item);
        Require(h1Wake.Wake == "25", "the halcyon fetched line left wake " + h1Wake.Wake + ", not 25");
        now += 1000;
        WaitNotecardEvent(h, h1Tap, h1Item, h1.Tag);
        RunNotecardToWaiting(h, h1Tap, h1Item, ref now, h1.Tag);
        RecordNotecardRead(sb, h, h1Tap, h1, h1Item, h1Cached, new[] { h1Wake.Wake }, NotecardDsHexes(h1Tap));

        // The cached line 1: not every 16th, so no pause at all.
        var h2 = NotecardScriptBy("h2");
        bool h2Cached = NotecardCardCached(h, CardAsset);
        Require(h2Cached, "the halcyon cached line did not find the card cached");
        UUID h2Item = RezNotecardScript(h, h2);
        var h2Tap = new EventTap(h, h2Item);
        WaitNotecardEvent(h, h2Tap, h2Item, h2.Tag);
        var h2Wake = SleepRead(h, h2Item);
        Require(h2Wake.Wake == "none", "the halcyon cached line 1 slept " + h2Wake.Wake + ", not none");
        RunNotecardToWaiting(h, h2Tap, h2Item, ref now, h2.Tag);
        RecordNotecardRead(sb, h, h2Tap, h2, h2Item, h2Cached, new[] { h2Wake.Wake }, NotecardDsHexes(h2Tap));

        // The cached line 0: every 16th line from offset 0, the 1 ms.
        var h3 = NotecardScriptBy("h3");
        bool h3Cached = NotecardCardCached(h, CardAsset);
        UUID h3Item = RezNotecardScript(h, h3);
        var h3Tap = new EventTap(h, h3Item);
        WaitNotecardSleeping(h, h3Tap, h3Item, h3.Tag);
        var h3Wake = SleepRead(h, h3Item);
        Require(h3Wake.Wake == "1", "the halcyon cached line 0 left wake " + h3Wake.Wake + ", not 1");
        now += 1000;
        WaitNotecardEvent(h, h3Tap, h3Item, h3.Tag);
        RunNotecardToWaiting(h, h3Tap, h3Item, ref now, h3.Tag);
        RecordNotecardRead(sb, h, h3Tap, h3, h3Item, h3Cached, new[] { h3Wake.Wake }, NotecardDsHexes(h3Tap));

        // The cached count: 25.
        var h4 = NotecardScriptBy("h4");
        bool h4Cached = NotecardCardCached(h, CardAsset);
        UUID h4Item = RezNotecardScript(h, h4);
        var h4Tap = new EventTap(h, h4Item);
        WaitNotecardSleeping(h, h4Tap, h4Item, h4.Tag);
        var h4Wake = SleepRead(h, h4Item);
        Require(h4Wake.Wake == "25", "the halcyon cached count left wake " + h4Wake.Wake + ", not 25");
        now += 1000;
        WaitNotecardEvent(h, h4Tap, h4Item, h4.Tag);
        RunNotecardToWaiting(h, h4Tap, h4Item, ref now, h4.Tag);
        RecordNotecardRead(sb, h, h4Tap, h4, h4Item, h4Cached, new[] { h4Wake.Wake }, NotecardDsHexes(h4Tap));

        // The fetched count of the other card: 50.
        var h5 = NotecardScriptBy("h5");
        bool h5Cached = NotecardCardCached(h, Card2Asset);
        Require(!h5Cached, "the halcyon fetched count found the second card cached");
        UUID h5Item = RezNotecardScript(h, h5);
        var h5Tap = new EventTap(h, h5Item);
        WaitNotecardSleeping(h, h5Tap, h5Item, h5.Tag);
        var h5Wake = SleepRead(h, h5Item);
        Require(h5Wake.Wake == "50", "the halcyon fetched count left wake " + h5Wake.Wake + ", not 50");
        now += 1000;
        WaitNotecardEvent(h, h5Tap, h5Item, h5.Tag);
        RunNotecardToWaiting(h, h5Tap, h5Item, ref now, h5.Tag);
        RecordNotecardRead(sb, h, h5Tap, h5, h5Item, h5Cached, new[] { h5Wake.Wake }, NotecardDsHexes(h5Tap));

        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The link variants over the one-prim linkset: the count fetches the card
    /// and takes SL's 100 ms and answers "3", and the count the name is in no
    /// part of answers the variant's own shout with the miss's single 100 ms
    /// and no event; the section's chat throttle is off, so neither the shout
    /// nor the marker's say leaves a second wake.
    /// </summary>
    private static Section RunLinkSection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        AddNotecardCard(h, "card", CardItem, CardAsset, CardText);
        var sb = new StringBuilder();
        Line(sb, "section link");
        Line(sb, "config ChatThrottle false");

        var l1 = NotecardScriptBy("l1");
        bool l1Cached = NotecardCardCached(h, CardAsset);
        Require(!l1Cached, "the link count's first read found the card cached");
        int from1 = h.SaidOn.Count;
        UUID l1Item = RezNotecardScript(h, l1);
        var l1Tap = new EventTap(h, l1Item);
        WaitNotecardSleeping(h, l1Tap, l1Item, l1.Tag);
        var l1Wake = SleepRead(h, l1Item);
        Require(l1Wake.Wake == "100", "the link count left wake " + l1Wake.Wake + ", not 100");
        now += 1000;
        WaitNotecardEvent(h, l1Tap, l1Item, l1.Tag);
        RunNotecardToWaiting(h, l1Tap, l1Item, ref now, l1.Tag);
        Require(NotecardDsData(l1Tap).SequenceEqual(new[] { "3" }),
            "the link count's event carried " + string.Join(",", NotecardDsData(l1Tap)) + ", not 3");
        Require(NotecardPlainSays(h, from1).SequenceEqual(new[] { "l1 match want" }),
            "the link count matcher said " + string.Join(",", NotecardPlainSays(h, from1)));
        RecordNotecardRead(sb, h, l1Tap, l1, l1Item, l1Cached, new[] { l1Wake.Wake }, NotecardDsHexes(l1Tap));
        RecordNotecardSays(sb, h, from1, false);

        var l2 = NotecardScriptBy("l2");
        int from2 = h.SaidOn.Count;
        UUID l2Item = RezNotecardScript(h, l2);
        var l2Tap = new EventTap(h, l2Item);
        WaitNotecardSleeping(h, l2Tap, l2Item, l2.Tag);
        var l2Wake = SleepRead(h, l2Item);
        Require(l2Wake.Wake == "100", "the link miss's first wake is " + l2Wake.Wake + ", not 100");
        // The chat throttle is off for this section, so the marker's say leaves no pause of
        // its own: the miss's only sleep is the read's, and there is no second wake.
        string l2Second = ReadNotecardSecondWake(h, l2Tap, l2Item, ref now);
        Require(l2Second == "none", "the link miss's second wake is " + l2Second + ", not none");
        RunNotecardToWaiting(h, l2Tap, l2Item, ref now, l2.Tag);
        RequireNoEvent(l2Tap, l2.Tag);
        Require(NotecardShouts(h, from2).SequenceEqual(new[]
                {
                    "Script error: iwGetLinkNumberOfNotecardLines: Link number -1 does not contain notecard 'nope'.",
                }),
            "the link miss shouted " + string.Join("|", NotecardShouts(h, from2)));
        Require(NotecardPlainSays(h, from2).SequenceEqual(new[] { "l2 null-key" }),
            "the link miss's marker said " + string.Join(",", NotecardPlainSays(h, from2)));
        RecordNotecardRead(sb, h, l2Tap, l2, l2Item, l1Cached,
            new[] { l2Wake.Wake, l2Second }, Array.Empty<string>());
        RecordNotecardSays(sb, h, from2, true);

        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// A link number no prim answers: the variant's shout and no pause at all —
    /// the Any() gate (6358) — with NULL_KEY. The chat throttle is off, so the
    /// marker say leaves no sleep of its own and the read's no-pause is what
    /// the state reads.
    /// </summary>
    private static Section RunLinkEmptySection(bool yengine, ref ulong now)
    {
        using var h = NotecardHarness(yengine, NotecardChatOff);
        var s = NotecardScriptBy("l3");
        var sb = new StringBuilder();
        Line(sb, "section link-empty");
        Line(sb, "config ChatThrottle false");
        int from = h.SaidOn.Count;
        UUID item = RezNotecardScript(h, s);
        var tap = new EventTap(h, item);
        WaitNotecardWaiting(h, tap, item, s.Tag);
        var wake = SleepRead(h, item);
        Require(wake.Wake == "none" && wake.State == "Waiting",
            "the empty-link read slept: " + wake.Wake + " " + wake.State);
        RequireNoEvent(tap, s.Tag);
        Require(NotecardShouts(h, from).SequenceEqual(
                new[] { "Script error: iwGetLinkNotecardLine: Notecard 'card' not found in link 999." }),
            "the empty-link read shouted " + string.Join("|", NotecardShouts(h, from)));
        Require(NotecardPlainSays(h, from).SequenceEqual(new[] { "l3 null-key" }),
            "the empty-link marker said " + string.Join(",", NotecardPlainSays(h, from)));
        RecordNotecardRead(sb, h, tap, s, item, false, new[] { wake.Wake }, Array.Empty<string>());
        RecordNotecardSays(sb, h, from, true);
        return new Section(h.Engine.Name, sb.ToString());
    }

}