// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// key-value.txt: Q445's experience key-value calls on the pin's real engine.
// Eight sections over one script each, every script asking its calls with the
// pin suite's own ask/tag pattern (KeyValueSlFormTests.cs 113-134: the query
// keys are random UUIDs no recording can pin, so the script keeps a table of
// [key, tag] pairs and the dataserver handler matches the event's key against
// it — a key that matches nothing says "unknown|", and every section requires
// no such line). The wiki-form answers are recorded off the posted dataserver
// events themselves, in completion order and in full (the notecard set's
// `ds` hex lines carry the event bytes for the same reason); the script's own
// say per answer is the verdict "<tag> <length> <first four characters>
// <last character>", which proves the answer reached the LSL side without
// truncating a 4097-byte one through llSay's 1024-byte cap — the replay side
// observes that shape byte for byte, and the store rows carry the long
// value's bytes beside it. The SL forms answer at once and are said in full.
//
// The store is a hand-written class over the pin's `IExperienceService`
// answering with the served service's own statuses and order
// (ExperienceService.cs 622-657: the create answers `full` before `exists`
// before `success`; the update answers `missing` before the check's
// `mismatch` before its own `full`), with the pin suite's three knobs
// (KeyValueSlFormTests.cs 31-106: `ExtraReportedSize` adds to every reported
// size to reach the wiki form's 128 MiB check, `ServiceQuota` is the store's
// own quota, `Throw` is the store down). No code is copied from the suite.
//
// The sections, in order:
//
//   wiki-form        the row's core: create, read, the 4-argument update
//                    unchecked and checked, the 3-argument update, the create
//                    of an existing key (0,13), the read of a missing key
//                    (0,14), the empty value read back as "1," and a value
//                    with commas coming back whole.
//   sl-forms         the three SL names at once: the success chain, the CAS
//                    mismatch (0,15), the duplicate create (0,13), the missing
//                    read (0,14), the stored empty value answering 0,14 where
//                    the wiki form reads "1," (20728-20730's IsNullOrEmpty
//                    against 20596's null test), and the SL update never
//                    creating a missing key — the wiki read of it answers 0,14.
//   limits           the argument gates: the empty key, the 1012-byte key and
//                    the 506-"é" key (1012 bytes) answer 0,3 on the wiki form;
//                    a 1011-byte key writes; and the two key-length rules are
//                    told apart through the store — 506 and 1011 "é" keys are
//                    within the SL forms' 1011-code-unit test and over the
//                    wiki form's 1011-byte one, so the SL forms write keys the
//                    wiki form then cannot name (0,3) and reads back (1,v).
//                    The value limit: 4095 bytes writes on both forms, 4096
//                    answers 0,3 and writes nothing on both.
//   quota            the wiki form's delta-aware projection at the boundary:
//                    the store pre-seeded with one pair and reporting the
//                    quota minus that pair, a same-size swap projects to
//                    exactly the quota and passes while a one-byte grow and a
//                    new key's create are both refused (0,11).
//   quota-store      the store's own quota: `full` answers 0,11 from the
//                    create status and from the update's projection passing
//                    the wiki form's limit and failing the store's.
//   no-store         the region with no experience service: every wiki call
//                    answers 0,12 (20543-20544), and the SL forms never
//                    answer it — the null adapter answers their wrapper
//                    defaults (0,13, 0,14, 0,15) without touching a store.
//   no-experience    the script not compiled into an experience: every wiki
//                    call answers 0,5 and the store is never touched; the SL
//                    names keep the owner-id fallback (20448-20451) and write
//                    and read under the prim's owner, which the wiki read of
//                    the same key refuses (0,5).
//   store-failure    the store down: every wiki call answers 0,13 (the
//                    catch-all, 20552-20556) and the SL forms fold the throw
//                    into their wrapper defaults.
//
// The recording's lines per section: `knobs` (the store's configuration, or
// `store none`), `answer-count`, one `answer <tag> <hex>` per posted event in
// completion order, `queries <n> distinct <n>` (the random query keys themselves
// are never pinnable and never recorded), one `said <channel> <hex>` per say in
// order, `namespaces <n>` and one `namespace <uuid>` per experience the store
// was reached for, `stored <n>` and one `stored-row <uuid> <key-hex> <val-hex>`
// per pair the store holds, `state` and `queue`.
//
// The Rust compare is crates/ferroan-region/tests/key_value_replay.rs, which
// drives the same scripts through the frame over the region's real door and
// connector against a loopback store answering these sections' knobs.

using System.Collections.Concurrent;

using OpenSim.Services.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class KeyValueSet : RecordingSet
    {
        public override string Name => "key-value";

        public override string Record(string revision, bool yengine) =>
            RunKeyValue(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            SectionScripts.Select(s => ("key-value-" + s.Tag + ".lsl", s.Source));
    }

    // ── The row's key space ───────────────────────────────────────────────────

    private const string KeyValueKeyPrefix = "00000000-0000-0000-0000-00000445";

    private static UUID KeyValueKey(string tail) => new(KeyValueKeyPrefix + tail);

    // The experience the sections compile their scripts into: the pin suite's
    // own namespace id shape (KeyValueSlFormTests.cs 145), this row's number.
    private static readonly UUID Experience = new("61616161-0000-4000-8000-00000000e445");

    // The owner the no-experience section's SL forms fall back to (20448-20451).
    // The pin harness makes its prim with UUID.Random() as the owner
    // (SchedulerHarness.cs 118), and that section records the fallback's
    // namespace, so the set pins the owner to a fixed id or the recording
    // moves every run and the tool's verify — which compares bytes — fails on
    // it. Same namespace shape as Experience, this row's number, an 'f' tail
    // to keep it distinct from the experience's 'e'.
    private static readonly UUID KeyValueOwner = new("61616161-0000-4000-8000-00000000f445");

    // The wiki form's quota, LSLSystemAPI.cs 20422.
    private const long PhloxQuota = 128L * 1024 * 1024;

    // ── The store ─────────────────────────────────────────────────────────────

    /// <summary>
    /// The served service's key-value logic over a dictionary
    /// (ExperienceService.cs 622-657), with the pin suite's three knobs. The
    /// size basis is the pairs' .NET unit counts summed, the suite's; every
    /// quota this recording turns is either far under it or ASCII, so the two
    /// bases the pin's backends carry (units here, SQL bytes on the grid) never
    /// diverge observably.
    /// </summary>
    private sealed class KvStore : IExperienceService
    {
        public readonly ConcurrentDictionary<UUID, SortedDictionary<string, string>> Data = new();

        /// <summary>The namespaces the store was reached for, in reach order.</summary>
        public readonly ConcurrentQueue<UUID> ExperiencesSeen = new();

        /// <summary>The store's own quota, NGC's MAX_QUOTA (ExperienceService.cs 21).</summary>
        public int ServiceQuota = int.MaxValue;

        /// <summary>Added to every reported size, to reach the wiki form's 128 MiB check.</summary>
        public int ExtraReportedSize;

        /// <summary>Every reach throws: the store down.</summary>
        public bool Throw;

        private SortedDictionary<string, string> Of(UUID experience)
        {
            ExperiencesSeen.Enqueue(experience);
            if (Throw) throw new InvalidOperationException("store down");
            return Data.GetOrAdd(
                experience,
                _ => new SortedDictionary<string, string>(StringComparer.Ordinal));
        }

        private static int Size(SortedDictionary<string, string> data)
        {
            lock (data)
            {
                return data.Sum(p => p.Key.Length + p.Value.Length);
            }
        }

        public string GetKeyValue(UUID experience, string key)
        {
            SortedDictionary<string, string> data = Of(experience);
            lock (data)
            {
                return data.TryGetValue(key, out string value) ? value : null;
            }
        }

        public string CreateKeyValue(UUID experience, string key, string value)
        {
            SortedDictionary<string, string> data = Of(experience);
            lock (data)
            {
                // The service's own order: the quota first, then the existence.
                if (Size(data) + key.Length + value.Length > ServiceQuota) return "full";
                if (data.ContainsKey(key)) return "exists";
                data[key] = value;
                return "success";
            }
        }

        public string UpdateKeyValue(UUID experience, string key, string val, bool check, string original)
        {
            SortedDictionary<string, string> data = Of(experience);
            lock (data)
            {
                if (!data.TryGetValue(key, out string get)) return "missing";
                if (check && get != original) return "mismatch";
                if ((Size(data) - get.Length) + val.Length > ServiceQuota) return "full";
                data[key] = val;
                return "success";
            }
        }

        public string DeleteKey(UUID experience, string key)
        {
            SortedDictionary<string, string> data = Of(experience);
            lock (data)
            {
                return data.Remove(key) ? "success" : "missing";
            }
        }

        public int GetKeyCount(UUID experience)
        {
            SortedDictionary<string, string> data = Of(experience);
            lock (data)
            {
                return data.Count;
            }
        }

        public string[] GetKeys(UUID experience, int start, int count)
        {
            SortedDictionary<string, string> data = Of(experience);
            lock (data)
            {
                return data.Keys.Skip(start).Take(count).ToArray();
            }
        }

        public int GetSize(UUID experience) => Size(Of(experience)) + ExtraReportedSize;

        // The eight members this row's bodies never call, answering the way
        // the suite's fake answers them.
        public Dictionary<UUID, bool> FetchExperiencePermissions(UUID agent_id) => new();

        public bool UpdateExperiencePermissions(UUID agent_id, UUID experience, ExperiencePermission perm) => false;

        public ExperienceInfo[] GetExperienceInfos(UUID[] experiences) => Array.Empty<ExperienceInfo>();

        public UUID[] GetAgentExperiences(UUID agent_id) => Array.Empty<UUID>();

        public ExperienceInfo UpdateExperienceInfo(ExperienceInfo info) => info;

        public ExperienceInfo[] FindExperiencesByName(string search) => Array.Empty<ExperienceInfo>();

        public UUID[] GetGroupExperiences(UUID group_id) => Array.Empty<UUID>();

        public UUID[] GetExperiencesForGroups(UUID[] groups) => Array.Empty<UUID>();
    }

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>One section's script: its tag, the item and asset ids it rez's
    /// under, and its source.</summary>
    private sealed record KeyValueScript(string Tag, UUID Item, UUID Asset, string Source);

    // The pin's LSL front end has no conditional operator (the notecard set's
    // note): every script below verdicts with if statements and locals.

    /// <summary>The shared scaffolding: the ask table, the `ask` helper that
    /// refuses a null query key, and the dataserver handler that matches the
    /// event's key against the table and says the verdict.</summary>
    private static string KeyValueCallsScript(string calls) =>
        "list q;\n"
        + "ask(key k, string tag) { q += [k, tag]; if (k) return; llSay(0, \"not-a-key|\" + tag); }\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + calls
        + "\n        llSay(0, \"asked\");\n"
        + "    }\n"
        + "    dataserver(key id, string data)\n"
        + "    {\n"
        + "        integer i = llListFindList(q, [id]);\n"
        + "        if (i < 0) llSay(0, \"unknown|\" + data);\n"
        + "        else llSay(0, llList2String(q, i + 1) + \" \" + (string)llStringLength(data) + \" \" + llGetSubString(data, 0, 3) + \" \" + llGetSubString(data, -1, -1));\n"
        + "    }\n"
        + "}\n";

    private const string WikiCalls = @"
        ask(llCreateKeyValue(""a"", ""one""), ""create"");
        ask(llReadKeyValue(""a""), ""read"");
        ask(llUpdateKeyValue(""a"", ""two"", FALSE, """"), ""update"");
        ask(llUpdateKeyValue(""a"", ""three"", TRUE, ""two""), ""checked"");
        ask(llUpdateKeyValue(""a"", ""four"", ""three""), ""update3"");
        ask(llCreateKeyValue(""a"", ""again""), ""existing"");
        ask(llReadKeyValue(""zz""), ""missing"");
        ask(llCreateKeyValue(""e"", """"), ""empty-create"");
        ask(llReadKeyValue(""e""), ""empty-read"");
        ask(llCreateKeyValue(""c"", ""x,y,z""), ""commas"");
        ask(llReadKeyValue(""c""), ""commas-read"");";

    private const string SlCalls = @"
        llSay(0, ""slc "" + llCreateKeyValueSL(""a"", ""1""));
        llSay(0, ""slr "" + llReadKeyValueSL(""a""));
        llSay(0, ""slu "" + llUpdateKeyValueSL(""a"", ""2"", ""1""));
        llSay(0, ""slbad "" + llUpdateKeyValueSL(""a"", ""3"", ""1""));
        llSay(0, ""sldup "" + llCreateKeyValueSL(""a"", ""9""));
        llSay(0, ""slmiss "" + llReadKeyValueSL(""zz""));
        llSay(0, ""slempty "" + llCreateKeyValueSL(""e"", """"));
        llSay(0, ""slepty-read "" + llReadKeyValueSL(""e""));
        llSay(0, ""slnew "" + llUpdateKeyValueSL(""n"", ""v"", """"));
        ask(llReadKeyValue(""n""), ""n-read"");";

    private const string LimitsCalls = @"
        string k1011 = """"; integer i; for (i = 0; i < 1011; i++) k1011 += ""k"";
        string k1012 = k1011 + ""k"";
        string wide = """"; for (i = 0; i < 506; i++) wide += ""é"";
        string ewide = """"; for (i = 0; i < 1011; i++) ewide += ""é"";
        ask(llCreateKeyValue("""", ""v""), ""c0"");
        ask(llReadKeyValue(""""), ""r0"");
        ask(llUpdateKeyValue("""", ""v"", FALSE, """"), ""u0"");
        ask(llCreateKeyValue(k1012, ""v""), ""c1012"");
        ask(llReadKeyValue(k1012), ""r1012"");
        ask(llUpdateKeyValue(k1012, ""v"", FALSE, """"), ""u1012"");
        ask(llCreateKeyValue(wide, ""v""), ""cwide"");
        ask(llReadKeyValue(wide), ""rwide"");
        ask(llCreateKeyValue(k1011, ""v""), ""c1011"");
        ask(llCreateKeyValue(ewide, ""v""), ""c-ewide"");
        ask(llReadKeyValue(ewide), ""r-ewide"");
        llSay(0, ""slc0 "" + llCreateKeyValueSL("""", ""v""));
        llSay(0, ""slr0 "" + llReadKeyValueSL(""""));
        llSay(0, ""slu0 "" + llUpdateKeyValueSL("""", ""v"", """"));
        llSay(0, ""slcwide "" + llCreateKeyValueSL(wide, ""v""));
        llSay(0, ""slcewide "" + llCreateKeyValueSL(ewide, ""v""));
        llSay(0, ""slrewide "" + llReadKeyValueSL(ewide));
        string x = ""x""; for (i = 0; i < 12; i++) x += x;
        string x4095 = llGetSubString(x, 0, 4094);
        ask(llCreateKeyValue(""v4095"", x4095), ""v4095"");
        ask(llCreateKeyValue(""v4096"", x), ""v4096"");
        ask(llUpdateKeyValue(""v4095"", x, FALSE, """"), ""u4096"");
        llSay(0, ""slv4096 "" + llCreateKeyValueSL(""w"", x));";

    private const string QuotaCalls = @"
        ask(llUpdateKeyValue(""a"", ""5678"", FALSE, """"), ""swap"");
        ask(llUpdateKeyValue(""a"", ""56789"", FALSE, """"), ""grow"");
        ask(llCreateKeyValue(""b"", ""1""), ""newkey"");
        ask(llUpdateKeyValue(""c"", ""1"", FALSE, """"), ""misskey"");";

    private const string QuotaStoreCalls = @"
        ask(llCreateKeyValue(""a"", ""12345""), ""create"");
        ask(llCreateKeyValue(""b"", ""12345""), ""full"");
        ask(llUpdateKeyValue(""a"", ""123456789"", FALSE, """"), ""update-full"");";

    private const string NoStoreCalls = @"
        ask(llCreateKeyValue(""a"", ""1""), ""create"");
        ask(llReadKeyValue(""a""), ""read"");
        ask(llUpdateKeyValue(""a"", ""2"", TRUE, ""1""), ""update"");
        ask(llUpdateKeyValue(""a"", ""2"", ""1""), ""update3"");
        llSay(0, ""slc "" + llCreateKeyValueSL(""a"", ""1""));
        llSay(0, ""slr "" + llReadKeyValueSL(""a""));
        llSay(0, ""slu "" + llUpdateKeyValueSL(""a"", ""2"", ""1""));";

    private static readonly KeyValueScript[] SectionScripts =
    {
        new("wiki-form", KeyValueKey("0101"), KeyValueKey("0001"), KeyValueCallsScript(WikiCalls)),
        new("sl-forms", KeyValueKey("0102"), KeyValueKey("0002"), KeyValueCallsScript(SlCalls)),
        new("limits", KeyValueKey("0103"), KeyValueKey("0003"), KeyValueCallsScript(LimitsCalls)),
        new("quota", KeyValueKey("0104"), KeyValueKey("0004"), KeyValueCallsScript(QuotaCalls)),
        new("quota-store", KeyValueKey("0105"), KeyValueKey("0005"), KeyValueCallsScript(QuotaStoreCalls)),
        new("no-store", KeyValueKey("0106"), KeyValueKey("0006"), KeyValueCallsScript(NoStoreCalls)),
        new("no-experience", KeyValueKey("0107"), KeyValueKey("0007"), KeyValueCallsScript(NoStoreCalls)),
        new("store-failure", KeyValueKey("0108"), KeyValueKey("0008"), KeyValueCallsScript(NoStoreCalls)),
    };

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunKeyValue(string revision, bool yengine)
    {
        Section[] sections =
        {
            RunWikiForm(yengine),
            RunSlForms(yengine),
            RunLimits(yengine),
            RunQuota(yengine),
            RunQuotaStore(yengine),
            RunNoStore(yengine),
            RunNoExperience(yengine),
            RunStoreFailure(yengine),
        };
        string engine = sections[0].Engine;
        foreach (Section section in sections)
            Require(section.Engine == engine, "the key-value sections ran on different engines");
        Require(engine == "InWorldz.Phlox", "the key-value run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        Line(sb, "experience " + Experience);
        foreach (KeyValueScript s in SectionScripts)
            Line(sb, "script " + s.Tag + " " + s.Item + " " + s.Asset + " "
                + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(s.Source))));
        foreach (Section section in sections) sb.Append(section.Body);
        return sb.ToString();
    }

    /// <summary>One answer the section expects: the ask tag and the exact
    /// dataserver payload.</summary>
    private readonly record struct ExpectedAnswer(string Tag, string Data);

    /// <summary>One SL say the section expects: its prefix and the full answer
    /// text the call returned.</summary>
    private readonly record struct ExpectedSay(string Prefix, string Text);

    /// <summary>
    /// The harness both shapes run on: the test scene, the chat module the
    /// scene setup needs, the chat throttle off (the verdict says then sleep
    /// nothing), and the store on the scene when the section has one —
    /// registered the way the pin's own suite registers its fake
    /// (KeyValueSlFormTests.cs 156).
    /// </summary>
    private static SchedulerHarness Harness(bool yengine, KvStore store)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"),
            withYEngine: yengine);
        try
        {
            RequireEngines(h, yengine);
            SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
            if (store != null) h.Scene.RegisterModuleInterface<IExperienceService>(store);
            // The harness's random prim owner would move the no-experience
            // section's recorded namespace every run; the set's own fixed id
            // stands in for it before any script rezzes.
            h.Prim.OwnerID = KeyValueOwner;
            return h;
        }
        catch
        {
            h.Dispose();
            throw;
        }
    }

    /// <summary>
    /// Rezs the section's script under its pinned ids, gives it its experience
    /// (nil for the no-experience section), pumps to the section's settles and
    /// then to idle, and returns the tap. Every assertion the recording's
    /// answers and says rest on happens in <see cref="RequireSettled"/>.
    /// </summary>
    private static EventTap Run(
        SchedulerHarness h,
        KeyValueScript script,
        UUID? experience,
        ExpectedAnswer[] answers,
        ExpectedSay[] says)
    {
        EventTap tap = new(h, script.Item);
        UUID rezzed = h.RezScript(script.Source, script.Asset, script.Item);
        Require(rezzed == script.Item, "the rez did not take the pinned item id");
        h.Prim.Inventory.GetInventoryItem(script.Item).ExperienceID = experience ?? Experience;
        if (!h.PumpUntil(
                () => CountSaid(h, "asked") == 1
                    && RanDataservers(tap) == answers.Length
                    && h.SaidOn.Count == 1 + answers.Length + says.Length,
                Cap))
        {
            throw new InvalidOperationException(
                "the section never settled: " + h.Diagnose(script.Item) + " " + tap.PendingDump());
        }
        // A window after it, so a stray or late event lands in the counts the
        // assertions below read (the pin suite's own Quiet).
        h.PumpUntilIdle(Cap);
        return tap;
    }

    /// <summary>Every assertion one section's run has to hold before its lines
    /// are recorded: the counts did not move in the window, no failure marker
    /// was said, every answer is exact and in ask order, every query key is
    /// distinct, every verdict say matches its answer, every SL say is exact,
    /// and the script ended waiting.</summary>
    private static void RequireSettled(
        SchedulerHarness h,
        EventTap tap,
        KeyValueScript script,
        ExpectedAnswer[] answers,
        ExpectedSay[] says)
    {
        Require(CountSaid(h, "asked") == 1, "the script never said \"asked\"");
        Require(
            h.SaidOn.Count == 1 + answers.Length + says.Length,
            "the run said " + h.SaidOn.Count + " lines, not " + (1 + answers.Length + says.Length));
        Require(
            !h.Said.Any(line => line.StartsWith("not-a-key|", StringComparison.Ordinal)
                || line.StartsWith("unknown|", StringComparison.Ordinal)),
            "the run said a failure marker: [" + string.Join(",", h.Said) + "]");
        Done[] done = DonesOf(tap);
        Require(done.Length == answers.Length,
            "the run posted " + done.Length + " dataserver answers, not " + answers.Length);
        for (int i = 0; i < answers.Length; i++)
        {
            string data = (string)done[i].Evt.Args[1];
            Require(data == answers[i].Data,
                "answer " + answers[i].Tag + " is '" + Truncate(data) + "', not '" + answers[i].Data + "'");
            // The verdict the script said off the event: the tag the table
            // matched, the payload's length, its first four characters and its
            // last — the shape the replay side can observe byte for byte
            // (llSay's 1024-byte cap cannot carry a 4097-byte payload whole,
            // and the store rows carry the value's bytes beside it).
            string verdict = answers[i].Tag + " " + answers[i].Data.Length + " "
                + answers[i].Data.Substring(0, Math.Min(4, answers[i].Data.Length)) + " "
                + answers[i].Data.Substring(answers[i].Data.Length - 1);
            Require(CountSaid(h, verdict) == 1,
                "the run said the verdict '" + verdict + "' " + CountSaid(h, verdict) + " times, not once");
        }
        string[] keys = done.Select(d => (string)d.Evt.Args[0]).ToArray();
        Require(keys.Distinct().Count() == keys.Length,
            "two calls shared one query key: [" + string.Join(",", keys) + "]");
        foreach (ExpectedSay say in says)
        {
            int count = h.SaidOn.Count(entry => entry.Message == say.Prefix + " " + say.Text);
            Require(count == 1,
                "the run said '" + say.Prefix + " " + say.Text + "' " + count + " times, not once");
        }
        Require(h.RunStateOf(script.Item) == "Waiting",
            "the script ended " + h.RunStateOf(script.Item) + ", not Waiting");
    }

    private static Done[] DonesOf(EventTap tap)
        => tap.Dones.Where(d => d.Type == SupportedEventList.Events.DATASERVER && d.Ran).ToArray();

    private static int RanDataservers(EventTap tap) => DonesOf(tap).Length;

    private static string Truncate(string text)
        => text.Length <= 40 ? text : text[..20] + "…(" + text.Length + ")…";

    /// <summary>The section's store assertions: with no namespace wanted the
    /// store holds no pair at all (the wiki form's `0,5` and `0,12` sections,
    /// and the throwing store), and with one the store holds that namespace
    /// alone and exactly the wanted pairs.</summary>
    private static void RequireStore(
        KvStore store,
        UUID? namespaceWant,
        params (string Key, string Value)[] pairs)
    {
        if (store == null) return;
        if (namespaceWant == null)
        {
            Require(
                store.Data.Values.All(data => data.Count == 0),
                "the store was written: [" + string.Join(",", store.Data.Keys) + "]");
            return;
        }
        UUID want = namespaceWant.Value;
        Require(
            store.Data.Count == 1 && store.Data.ContainsKey(want),
            "the store holds [" + string.Join(",", store.Data.Keys) + "], not " + want + " alone");
        SortedDictionary<string, string> data = store.Data[want];
        lock (data)
        {
            Require(
                data.Count == pairs.Length,
                "the namespace holds " + data.Count + " pairs, not " + pairs.Length);
            foreach ((string key, string value) in pairs)
            {
                Require(
                    data.TryGetValue(key, out string got) && got == value,
                    "the namespace's '" + Truncate(key) + "' is '"
                        + (data.TryGetValue(key, out string shown) ? Truncate(shown) : "(absent)")
                        + "', not '" + value + "'");
            }
        }
    }

    // ── The sections ──────────────────────────────────────────────────────────

    private static Section RunWikiForm(bool yengine)
    {
        KvStore store = new();
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[0];
        ExpectedAnswer[] answers =
        {
            new("create", "1,one"),
            new("read", "1,one"),
            new("update", "1,two"),
            new("checked", "1,three"),
            new("update3", "1,four"),
            new("existing", "0,13"),
            new("missing", "0,14"),
            new("empty-create", "1,"),
            new("empty-read", "1,"),
            new("commas", "1,x,y,z"),
            new("commas-read", "1,x,y,z"),
        };
        EventTap tap = Run(h, script, Experience, answers, Array.Empty<ExpectedSay>());
        RequireSettled(h, tap, script, answers, Array.Empty<ExpectedSay>());
        RequireStore(store, Experience, ("a", "four"), ("c", "x,y,z"), ("e", ""));

        var sb = new StringBuilder();
        Line(sb, "section wiki-form");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunSlForms(bool yengine)
    {
        KvStore store = new();
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[1];
        ExpectedAnswer[] answers = { new("n-read", "0,14") };
        ExpectedSay[] says =
        {
            new("slc", "1,1"),
            new("slr", "1,1"),
            new("slu", "1,2"),
            new("slbad", "0,15"),
            new("sldup", "0,13"),
            new("slmiss", "0,14"),
            new("slempty", "1,"),
            new("slepty-read", "0,14"),
            new("slnew", "0,15"),
        };
        EventTap tap = Run(h, script, Experience, answers, says);
        RequireSettled(h, tap, script, answers, says);
        // The SL update never created "n", and the empty value the wiki form
        // reads back sits in the store under its namespace.
        RequireStore(store, Experience, ("a", "2"), ("e", ""));

        var sb = new StringBuilder();
        Line(sb, "section sl-forms");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunLimits(bool yengine)
    {
        KvStore store = new();
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[2];
        string k1011 = new('k', 1011);
        string wide = new('é', 506);
        string ewide = new('é', 1011);
        string v4095 = new('x', 4095);
        ExpectedAnswer[] answers =
        {
            new("c0", "0,3"),
            new("r0", "0,3"),
            new("u0", "0,3"),
            new("c1012", "0,3"),
            new("r1012", "0,3"),
            new("u1012", "0,3"),
            new("cwide", "0,3"),
            new("rwide", "0,3"),
            new("c1011", "1,v"),
            new("c-ewide", "0,3"),
            new("r-ewide", "0,3"),
            new("v4095", "1," + v4095),
            new("v4096", "0,3"),
            new("u4096", "0,3"),
        };
        ExpectedSay[] says =
        {
            new("slc0", "0,13"),
            new("slr0", "0,14"),
            new("slu0", "0,15"),
            new("slcwide", "1,v"),
            new("slcewide", "1,v"),
            new("slrewide", "1,v"),
            new("slv4096", "0,3"),
        };
        EventTap tap = Run(h, script, Experience, answers, says);
        RequireSettled(h, tap, script, answers, says);
        // The keys the SL forms wrote within its 1011-code-unit test sit in
        // the store over the wiki form's 1011-byte one; "w" was never written.
        RequireStore(
            store, Experience,
            (k1011, "v"), (wide, "v"), (ewide, "v"), ("v4095", v4095));
        Require(!store.Data[Experience].ContainsKey("w"), "the over-limit SL create wrote \"w\"");

        var sb = new StringBuilder();
        Line(sb, "section limits");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunQuota(bool yengine)
    {
        KvStore store = new();
        // The pre-seeded pair and the reported size: the store holds one
        // 5-unit pair and reports the wiki form's quota minus it, so a
        // same-size swap projects to exactly the quota.
        store.Data[Experience] = new SortedDictionary<string, string>(StringComparer.Ordinal)
        {
            ["a"] = "1234",
        };
        store.ExtraReportedSize = (int)(PhloxQuota - 5);
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[3];
        ExpectedAnswer[] answers =
        {
            new("swap", "1,5678"),
            new("grow", "0,11"),
            new("newkey", "0,11"),
            new("misskey", "0,11"),
        };
        EventTap tap = Run(h, script, Experience, answers, Array.Empty<ExpectedSay>());
        RequireSettled(h, tap, script, answers, Array.Empty<ExpectedSay>());
        RequireStore(store, Experience, ("a", "5678"));

        var sb = new StringBuilder();
        Line(sb, "section quota");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunQuotaStore(bool yengine)
    {
        KvStore store = new() { ServiceQuota = 6 };
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[4];
        ExpectedAnswer[] answers =
        {
            new("create", "1,12345"),
            new("full", "0,11"),
            new("update-full", "0,11"),
        };
        EventTap tap = Run(h, script, Experience, answers, Array.Empty<ExpectedSay>());
        RequireSettled(h, tap, script, answers, Array.Empty<ExpectedSay>());
        RequireStore(store, Experience, ("a", "12345"));

        var sb = new StringBuilder();
        Line(sb, "section quota-store");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunNoStore(bool yengine)
    {
        using var h = Harness(yengine, store: null);
        KeyValueScript script = SectionScripts[5];
        Require(h.Scene.RequestModuleInterface<IExperienceService>() == null,
            "the no-store section registered a store");
        ExpectedAnswer[] answers =
        {
            new("create", "0,12"),
            new("read", "0,12"),
            new("update", "0,12"),
            new("update3", "0,12"),
        };
        ExpectedSay[] says =
        {
            new("slc", "0,13"),
            new("slr", "0,14"),
            new("slu", "0,15"),
        };
        EventTap tap = Run(h, script, Experience, answers, says);
        RequireSettled(h, tap, script, answers, says);

        var sb = new StringBuilder();
        Line(sb, "section no-store");
        Line(sb, "store none");
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunNoExperience(bool yengine)
    {
        KvStore store = new();
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[6];
        ExpectedAnswer[] answers =
        {
            new("create", "0,5"),
            new("read", "0,5"),
            new("update", "0,5"),
            new("update3", "0,5"),
        };
        ExpectedSay[] says =
        {
            new("slc", "1,1"),
            new("slr", "1,1"),
            new("slu", "1,2"),
        };
        EventTap tap = Run(h, script, UUID.Zero, answers, says);
        RequireSettled(h, tap, script, answers, says);
        // The wiki form never touched the store; the SL names wrote under the
        // prim's owner and nowhere else.
        RequireStore(store, h.Prim.OwnerID, ("a", "2"));
        Require(!store.Data.ContainsKey(Experience),
            "the SL fallback wrote under the script's experience");
        Require(store.ExperiencesSeen.All(seen => seen == h.Prim.OwnerID),
            "the store was reached for [" + string.Join(",", store.ExperiencesSeen) + "], not the owner alone");

        var sb = new StringBuilder();
        Line(sb, "section no-experience");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunStoreFailure(bool yengine)
    {
        KvStore store = new() { Throw = true };
        using var h = Harness(yengine, store);
        KeyValueScript script = SectionScripts[7];
        ExpectedAnswer[] answers =
        {
            new("create", "0,13"),
            new("read", "0,13"),
            new("update", "0,13"),
            new("update3", "0,13"),
        };
        ExpectedSay[] says =
        {
            new("slc", "0,13"),
            new("slr", "0,14"),
            new("slu", "0,15"),
        };
        EventTap tap = Run(h, script, Experience, answers, says);
        RequireSettled(h, tap, script, answers, says);
        // Every reach threw before a pair was written.
        RequireStore(store, namespaceWant: null);

        var sb = new StringBuilder();
        Line(sb, "section store-failure");
        RecordKnobs(sb, store);
        RecordAnswers(sb, tap, answers);
        RecordSays(sb, h);
        RecordStore(sb, store);
        RecordTail(sb, h, tap, script);
        return new Section(h.Engine.Name, sb.ToString());
    }

    // ── The recording's lines ─────────────────────────────────────────────────

    private static void RecordKnobs(StringBuilder sb, KvStore store)
    {
        if (store == null)
        {
            Line(sb, "store none");
            return;
        }
        Line(sb, "knobs extra " + store.ExtraReportedSize
            + " quota " + store.ServiceQuota
            + " throwing " + (store.Throw ? "true" : "false"));
    }

    private static void RecordAnswers(StringBuilder sb, EventTap tap, ExpectedAnswer[] answers)
    {
        Done[] done = DonesOf(tap);
        Line(sb, "answer-count " + done.Length);
        for (int i = 0; i < done.Length; i++)
        {
            string data = (string)done[i].Evt.Args[1];
            Line(sb, "answer " + answers[i].Tag + " " + Hex(Encoding.UTF8.GetBytes(data)));
        }
        string[] keys = done.Select(d => (string)d.Evt.Args[0]).ToArray();
        Line(sb, "queries " + keys.Length + " distinct " + keys.Distinct().Count());
    }

    private static void RecordSays(StringBuilder sb, SchedulerHarness h)
    {
        foreach (var entry in h.SaidOn)
            Line(sb, "said " + entry.Channel + " " + Hex(Encoding.UTF8.GetBytes(entry.Message)));
    }

    private static void RecordStore(StringBuilder sb, KvStore store)
    {
        if (store == null) return;
        var rows = new List<(UUID Namespace, string KeyHex, string ValueHex)>();
        foreach ((UUID ns, SortedDictionary<string, string> data) in store.Data)
        {
            lock (data)
            {
                foreach ((string key, string value) in data)
                {
                    rows.Add((ns, Hex(Encoding.UTF8.GetBytes(key)), Hex(Encoding.UTF8.GetBytes(value))));
                }
            }
        }
        rows.Sort((left, right) =>
        {
            int byNs = string.CompareOrdinal(left.Namespace.ToString(), right.Namespace.ToString());
            return byNs != 0 ? byNs : string.CompareOrdinal(left.KeyHex, right.KeyHex);
        });
        Line(sb, "stored " + rows.Count);
        foreach ((UUID ns, string keyHex, string valueHex) in rows)
            Line(sb, "stored-row " + ns + " " + keyHex + " " + valueHex);
        UUID[] namespaces = store.ExperiencesSeen.Distinct()
            .OrderBy(n => n.ToString(), StringComparer.Ordinal)
            .ToArray();
        Line(sb, "namespaces " + namespaces.Length);
        foreach (UUID ns in namespaces) Line(sb, "namespace " + ns);
    }

    private static void RecordTail(StringBuilder sb, SchedulerHarness h, EventTap tap, KeyValueScript script)
    {
        Line(sb, "state " + h.RunStateOf(script.Item));
        Line(sb, "queue " + tap.Queue().Count);
    }
}