// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// notecard-sync.txt: Q376's seven synchronous and os notecard reads (P4.F3.12),
// eight sections, each one run on the pin's engine under its own configuration.
//
// `pin` names the revision and `engine` the engine every section ran on. Each
// `section <name>` opens one run: `config` the configuration the section's
// harness carried, `script` the SHA-256 of the LSL source the section ran (the
// file under its own name), `said` lines are the channel and the message bytes
// in hex in the order the engine made them — the script's own says on channel 0
// and every ShoutError on DEBUG_CHANNEL (2147483647), so a miss's shout is on
// the page beside the answer it produced — and `queue` the pin's per-script
// event queue after the run.
//
// A section whose script survives ends with `run-state Waiting`; one the pin
// stops ends with `status`, the pin's GetStatus line whose `terminated=` field
// is the engine's message, and `on-run-queue false`.
//
// The seven reads and what each section pins:
//
//   line             llGetNotecardLineSync (LSLSystemAPI.cs 5844-5859): the
//                    three lines of the card, the past-end and negative answers
//                    (the EOF "\n\n\n" both of them give), and line 1 of the long card, a line of 1400
//                    characters read whole — the synchronous body cuts nothing,
//                    where llGetNotecardLine cuts at 1024 (Q375's `cap`
//                    section). That line is said as its length and its two ends
//                    so the recording stays small, and the last say is the
//                    past-end of the seventy-line card.
//   line-miss        the ways a name finds no card: a name in no inventory, the
//                    empty name (5846's IsNullOrEmpty, which answers without a
//                    shout) and a UUID that names no item (NotecardAssetIn's
//                    UUID.TryParse branch, 5777-5785). The first and third
//                    shout "Notecard '<name>' not found." (5848) and all of them
//                    answer the EOF; the script runs on with no pause, the miss
//                    not being a fetch and so carrying no 15 ms ScriptSleep.
//   find-int         the integer llFindNotecardTextSync (5860-5878): the match
//                    from line 0, the match from a later line (the search starts
//                    at `line`, not at 0), the negative line's clamp to 0, the
//                    case-insensitive match caseSensitive 0 gives where
//                    caseSensitive 1 does not, the miss's -1 with its shout and
//                    the empty name's -1 without one.
//   find-list        the list form (10397-10432): the strided
//                    [line, column, length, ...] of four matches over three
//                    lines and its length, the 64-match ceiling count 0 asks for
//                    on a card of seventy matches, a count that stops the walk
//                    early, a start that passes matches over, a start past the
//                    end, a pattern with no match, a pattern that does not parse
//                    (the shout "llFindNotecardTextSync: invalid regular
//                    expression: " plus the engine's message, and the empty
//                    list), and a missing card — which answers the one-element
//                    NAK list "\n\u0015\n" (10333) and is resolved BEFORE the
//                    pattern is built, so the last section say is a missing card
//                    with a bad pattern: it NAKs and never shouts about the
//                    pattern.
//   count            llFindNotecardTextCount (10435-10457): the query key and
//                    the event's count of the four matches, then the three
//                    NULL_KEY answers — a pattern that does not parse, a missing
//                    card, and a missing card with a bad pattern. The last is
//                    the pair with find-list's: here the pattern is built FIRST
//                    (10439 before the card lookup at 10441), so that case
//                    answers NULL_KEY with the invalid-regular-expression shout
//                    and never shouts about the card. The two orderings are the
//                    evidence: the list form resolves the card first, the count
//                    form resolves the pattern first.
//   os               the three os reads at VeryHigh (13971-14000 over
//                    OsslNotecardLines 13958-13969): osGetNotecardLine's line,
//                    its past-end and negative EOF, osGetNotecard's whole text
//                    with a newline after every line and its length, the line
//                    count of both cards, and each one's miss — "ERROR!",
//                    "ERROR!" and -1, each with "Notecard '<name>' could not be
//                    found." shouted (13975, 13983, 13998). OsslNotecardLines
//                    trims the '\r' of every line and splits the header-stripped
//                    text with no embedded-items test, and its UUID branch reads
//                    the whole inventory (13961), so the last say is a UUID that
//                    names no item in either.
//   os-denied        the same read under the shipped configuration
//                    (`[OSSL] OSFunctionThreatLevel = VeryLow`,
//                    osslDefaultEnable.ini 33): the gate refuses osGetNotecard
//                    before its body runs (13982), so the script stops with the
//                    threat-level text and "after" is never said.
//   find-crlf        the two pattern walks over a card whose every stored line
//                    ends in '\r's, which is the text they and the line reader
//                    part company over. `NotecardMatches` (10369-10381) matches
//                    `card.Line(line)` (10374) — the stored line trimmed of its
//                    trailing '\r's, PhloxNotecardCache.cs 94 — and the count
//                    body counts through the same helper (10449), so `a$`
//                    matches all three trimmed lines and no stored one, `\r$`
//                    matches no trimmed line and the stored ones' last carriage
//                    return, and `.+` measures 5, 4 and 5 where a stored walk
//                    would measure 6, 7 and 6. The section's two integer-find
//                    says are the control on the other side: that reader keeps
//                    the stored line (5875). Every other section's card is
//                    '\n'-only, so without this one the recording holds no case
//                    the two texts answer differently.
//
// Every script is rezzed under a fixed item and asset key of the row's key
// space (00000000-0000-0000-0000-00000376NNNN) and recorded with its source's
// SHA-256; notecard-sync.lsl holds the scripts behind the same
// "// == <tag> ==" marker lines. The asset keys are the loader's
// bytecode-cache key, one per script and not one per set, for the reason the
// creation set records: a script rezzed on an earlier script's key would run
// the earlier script.
//
// The harness carries no DeferServiceCall (SchedulerHarness.cs sets none), so
// SyscallShim.Defer runs every one of these bodies inline (SyscallShim.cs
// 1130-1140) whether or not the asset is cached: what is recorded is the body's
// own answer, which is the answer the service lane would have delivered. The
// pin's deferral therefore shows here as nothing but a delay, and Ferroan's
// frame answers all seven from its own fetch worker.
//
// One divergence the recording does not carry, because Q375's `embedded`
// section already holds the card and this row does not reproduce it: the pin's
// four non-pattern bodies split `StripNotecardHeader(asset.Data)` with no
// HasEmbeddedItems test (5853, 5870, 13967), while the card every Ferroan read
// answers from applies it (AnswerNotecardRead 429). On a card with embedded
// inventory items the pin's synchronous readers answer the asset's own header
// line and Ferroan answers the EOF. Recorded in docs/found/Q376.md.
//
// `crates/ferroan-scene/src/frame/tests/notecard_sync_oracle_replay.rs` replays
// every section: the digest, the pin, the engine and each script hash, then the
// same source through Ferroan's frame under the same configuration, comparing
// every say's bytes, the stop's reason and the run state.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class NotecardSyncSet : RecordingSet
    {
        public override string Name => "notecard-sync";

        public override string Record(string revision, bool yengine) => RunNotecardSync(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("notecard-sync.lsl", NotecardSyncLsl()) };
    }

    // ── The row's key space ───────────────────────────────────────────────────

    private const string NotecardSyncKeyPrefix = "00000000-0000-0000-0000-00000376";

    private static UUID NotecardSyncKey(string tail) => new(NotecardSyncKeyPrefix + tail);

    // The cards the reads name: the three-line card, the card whose first line
    // runs past the 1024-byte cut, the seventy-line card the match ceiling is
    // read off, the UUID a miss reads by id and finds no item under, and the
    // card whose every line ends in '\r's the two pattern walks read.
    private static readonly UUID SyncCardAsset = NotecardSyncKey("0001");
    private static readonly UUID SyncLongCardAsset = NotecardSyncKey("0002");
    private static readonly UUID SyncManyCardAsset = NotecardSyncKey("0003");
    private static readonly UUID SyncUuidMissName = NotecardSyncKey("0004");
    private static readonly UUID SyncCrlfCardAsset = NotecardSyncKey("0005");

    // The card items, one per card, so `FindInventoryItem`'s name search (19519)
    // is unambiguous in every section.
    private static readonly UUID SyncCardItem = NotecardSyncKey("0301");
    private static readonly UUID SyncLongCardItem = NotecardSyncKey("0302");
    private static readonly UUID SyncManyCardItem = NotecardSyncKey("0303");
    private static readonly UUID SyncCrlfCardItem = NotecardSyncKey("0304");

    private const string SyncCardText = "alpha\nbeta\ngamma\n";

    /// <summary>
    /// The card whose stored lines each end in a carriage return: `SplitLines`
    /// keeps them, so the stored lines are "alpha\r", "beta\r\r" and "gamma\r"
    /// and `Card.Line` (PhloxNotecardCache.cs 94) trims them to "alpha", "beta"
    /// and "gamma". The second line's two '\r's are the case where a pattern
    /// anchored at the end matches neither carriage return but the last one.
    /// </summary>
    private const string SyncCrlfCardText = "alpha\r\nbeta\r\r\ngamma\r\n";

    /// <summary>
    /// <summary>
    /// The 1400-character line the no-cut case reads, its ends distinctive so
    /// the two the section says are not the same four characters. Built here
    /// rather than written into the recording: the section says its length and
    /// its two ends, so the fixture stays small and the count is the pin's own.
    /// </summary>
    private static string SyncLongLine => "L" + new string('z', 1398) + "W";

    private static string SyncLongCardText => "head\n" + SyncLongLine + "\ntail\n";

    /// <summary>Seventy lines, one match each: the card the 64-match ceiling is read off.</summary>
    private static string SyncManyCardText
        => string.Join("\n", Enumerable.Range(0, 70).Select(i => "line" + i)) + "\n";

    // ── The scripts ───────────────────────────────────────────────────────────

    // The list rendering the find-list and count sections share. `llList2CSV` is
    // declared in the engine's builtins table and implemented by neither the
    // pin's engine nor Ferroan's, so a script that calls it faults at run time;
    // the helper walks the list with the two functions both engines do implement
    // and writes the same comma-separated text. It is a top-level function with
    // its loop variable declared before the for, as regex-calls and notecard
    // carry theirs: Phlox's grammar takes event definitions only in a state
    // block, and a for-init is an expression, not a declaration.
    private const string SyncListHelper =
        "string items(list v)\n"
        + "{\n"
        + "    integer n = llGetListLength(v);\n"
        + "    string s = \"\";\n"
        + "    integer i;\n"
        + "    for (i = 0; i < n; i++)\n"
        + "    {\n"
        + "        if (i > 0) s = s + \", \";\n"
        + "        s = s + llList2String(v, i);\n"
        + "    }\n"
        + "    return s;\n"
        + "}\n\n";

    // The pin's LSL front end (InWorldz.Phlox.Glue.CompilerFrontend) has no
    // conditional operator and no string indexing, so every script verdicts with
    // if statements and says the value it read. The recording hexes each say, so
    // a control character in an answer — the EOF's newlines, the NAK's 0x15 — is
    // on the page as its bytes rather than as a literal.

    /// <summary>The line read: the three lines, both EOF answers and the uncapped long line.</summary>
    private static readonly string SyncLineScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"line0=\" + llGetNotecardLineSync(\"card\", 0));\n"
        + "        llSay(0, \"line1=\" + llGetNotecardLineSync(\"card\", 1));\n"
        + "        llSay(0, \"line2=\" + llGetNotecardLineSync(\"card\", 2));\n"
        + "        llSay(0, \"line3=\" + llGetNotecardLineSync(\"card\", 3));\n"
        + "        llSay(0, \"line-neg=\" + llGetNotecardLineSync(\"card\", -1));\n"
        + "        string bigline = llGetNotecardLineSync(\"long\", 1);\n"
        + "        llSay(0, \"long-1399=\" + llGetSubString(bigline, 1399, 1399));\n"
        + "        llSay(0, \"long-1400=\" + llGetSubString(bigline, 1400, 1400));\n"
        + "        llSay(0, \"long-head=\" + llGetSubString(bigline, 0, 3));\n"
        + "        llSay(0, \"long-tail=\" + llGetSubString(bigline, 1396, 1399));\n"
        + "        llSay(0, \"long-past=\" + llGetNotecardLineSync(\"many\", 70));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>The ways a name finds no card, and the empty name's shoutless answer.</summary>
    private static readonly string SyncLineMissScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"miss=\" + llGetNotecardLineSync(\"nope\", 0));\n"
        + "        llSay(0, \"empty=\" + llGetNotecardLineSync(\"\", 0));\n"
        + "        llSay(0, \"uuid=\" + llGetNotecardLineSync(\"" + SyncUuidMissName + "\", 0));\n"
        + "        llSay(0, \"uuid-again=\" + llGetNotecardLineSync(\"" + SyncUuidMissName + "\", 3));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>The integer find: from the start, from a later line, both folds, and the misses.</summary>
    private static readonly string SyncFindIntScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"from0=\" + (string)llFindNotecardTextSync(\"card\", \"l\", 0, 1));\n"
        + "        llSay(0, \"from2=\" + (string)llFindNotecardTextSync(\"card\", \"a\", 2, 0));\n"
        + "        llSay(0, \"from-late=\" + (string)llFindNotecardTextSync(\"card\", \"a\", 1, 1));\n"
        + "        llSay(0, \"fold=\" + (string)llFindNotecardTextSync(\"card\", \"ALPHA\", 0, 0));\n"
        + "        llSay(0, \"no-fold=\" + (string)llFindNotecardTextSync(\"card\", \"ALPHA\", 0, 1));\n"
        + "        llSay(0, \"negative-from=\" + (string)llFindNotecardTextSync(\"card\", \"a\", -5, 0));\n"
        + "        llSay(0, \"miss=\" + (string)llFindNotecardTextSync(\"nope\", \"a\", 0, 0));\n"
        + "        llSay(0, \"empty-name=\" + (string)llFindNotecardTextSync(\"\", \"a\", 0, 0));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>The list form: the strided matches, the ceiling, the skip and the two failures.</summary>
    private static readonly string SyncFindListScript =
        SyncListHelper + "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"list=\" + items(llFindNotecardTextSync(\"card\", \"[ab]\", 0, 0, [])));\n"
        + "        llSay(0, \"list-len=\" + (string)llGetListLength(llFindNotecardTextSync(\"card\", \"[ab]\", 0, 0, [])));\n"
        + "        llSay(0, \"cap=\" + (string)llGetListLength(llFindNotecardTextSync(\"many\", \"[0-9]+\", 0, 0, [])));\n"
        + "        llSay(0, \"cap-five=\" + (string)llGetListLength(llFindNotecardTextSync(\"many\", \"[0-9]+\", 0, 5, [])));\n"
        + "        llSay(0, \"skip=\" + items(llFindNotecardTextSync(\"many\", \"[0-9]+\", 68, 0, [])));\n"
        + "        llSay(0, \"skip-past=\" + (string)llGetListLength(llFindNotecardTextSync(\"many\", \"[0-9]+\", 99, 0, [])));\n"
        + "        llSay(0, \"nomatch=\" + (string)llGetListLength(llFindNotecardTextSync(\"card\", \"z\", 0, 0, [])));\n"
        + "        llSay(0, \"bad=\" + (string)llGetListLength(llFindNotecardTextSync(\"card\", \"(a\", 0, 0, [])));\n"
        + "        llSay(0, \"nak=\" + items(llFindNotecardTextSync(\"nope\", \"[ab]\", 0, 0, [])));\n"
        + "        llSay(0, \"nak-bad=\" + items(llFindNotecardTextSync(\"nope\", \"(a\", 0, 0, [])));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>The count form: the key and the event's count, then the three NULL_KEYs and their order.</summary>
    private static readonly string SyncCountScript =
        "key gQ;\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        gQ = llFindNotecardTextCount(\"card\", \"[ab]\", []);\n"
        + "        if (gQ == NULL_KEY) llSay(0, \"key null\");\n"
        + "        else llSay(0, \"key set\");\n"
        + "        llSay(0, \"bad-key=\" + (string)(llFindNotecardTextCount(\"card\", \"(a\", []) == NULL_KEY));\n"
        + "        llSay(0, \"miss-key=\" + (string)(llFindNotecardTextCount(\"nope\", \"[ab]\", []) == NULL_KEY));\n"
        + "        llSay(0, \"miss-and-bad-key=\" + (string)(llFindNotecardTextCount(\"nope\", \"(a\", []) == NULL_KEY));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "    dataserver(key q, string data)\n    {\n"
        + "        if (q == gQ) llSay(0, \"count=\" + data);\n"
        + "        else llSay(0, \"stray\");\n"
        + "    }\n}\n";

    /// <summary>The three os reads over a card that is there and one that is not.</summary>
    private static readonly string SyncOsslScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"os-line0=\" + osGetNotecardLine(\"card\", 0));\n"
        + "        llSay(0, \"os-line2=\" + osGetNotecardLine(\"card\", 2));\n"
        + "        llSay(0, \"os-line3=\" + osGetNotecardLine(\"card\", 3));\n"
        + "        llSay(0, \"os-neg=\" + osGetNotecardLine(\"card\", -1));\n"
        + "        string all = osGetNotecard(\"card\");\n"
        + "        llSay(0, \"os-all=\" + all);\n"
        + "        llSay(0, \"os-count=\" + (string)osGetNumberOfNotecardLines(\"card\"));\n"
        + "        llSay(0, \"os-many-count=\" + (string)osGetNumberOfNotecardLines(\"many\"));\n"
        + "        llSay(0, \"os-miss-line=\" + osGetNotecardLine(\"nope\", 0));\n"
        + "        llSay(0, \"os-miss-all=\" + osGetNotecard(\"nope\"));\n"
        + "        llSay(0, \"os-miss-count=\" + (string)osGetNumberOfNotecardLines(\"nope\"));\n"
        + "        llSay(0, \"os-uuid-miss=\" + osGetNotecardLine(\"" + SyncUuidMissName + "\", 0));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>
    /// The os read the shipped configuration refuses. The gate runs before the
    /// body (13982), so "after" is never said and the kill shout names the
    /// script's own asset key.
    /// </summary>
    private static readonly string SyncOsslDeniedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        string s = osGetNotecard(\"card\");\n"
        + "        llSay(0, \"after \" + s);\n"
        + "    }\n}\n";

    /// <summary>
    /// The two pattern walks over the CR-ending card, and the integer find over
    /// the same card as the control that stays on the stored line.
    /// `NotecardMatches` (10369-10381) matches `card.Line(line)` (10374), which
    /// is the stored line without its trailing '\r's (PhloxNotecardCache.cs 94),
    /// and the count body counts through the same helper (10449), so each case
    /// answers differently than a walk over the stored lines would: `a$` matches
    /// the trimmed line and never the stored one, `\r$` matches the stored one
    /// and never the trimmed, and `.+` measures the tail on the stored text. The
    /// integer find (5875) reads the stored line, and its two cases say so on a
    /// card the patterns cannot reach. The carriage return reaches the engine as
    /// the regex escape `\\r` and not as an LSL string escape, which the pin's
    /// grammar (LSL.g's ESC_SEQ) does not carry.
    /// </summary>
    private static readonly string SyncFindCrlfScript =
        SyncListHelper + "key gQ;\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"dollar=\" + items(llFindNotecardTextSync(\"crlf\", \"a$\", 0, 0, [])));\n"
        + "        llSay(0, \"dollar-len=\" + (string)llGetListLength(llFindNotecardTextSync(\"crlf\", \"a$\", 0, 0, [])));\n"
        + "        llSay(0, \"cr=\" + items(llFindNotecardTextSync(\"crlf\", \"\\\\r$\", 0, 0, [])));\n"
        + "        llSay(0, \"cr-len=\" + (string)llGetListLength(llFindNotecardTextSync(\"crlf\", \"\\\\r$\", 0, 0, [])));\n"
        + "        llSay(0, \"any=\" + items(llFindNotecardTextSync(\"crlf\", \".+\", 0, 0, [])));\n"
        + "        llSay(0, \"any-len=\" + (string)llGetListLength(llFindNotecardTextSync(\"crlf\", \".+\", 0, 0, [])));\n"
        + "        llSay(0, \"int-a=\" + (string)llFindNotecardTextSync(\"crlf\", \"a\", 0, 1));\n"
        + "        llSay(0, \"int-from1=\" + (string)llFindNotecardTextSync(\"crlf\", \"a\", 1, 1));\n"
        + "        gQ = llFindNotecardTextCount(\"crlf\", \"a$\", []);\n"
        + "        if (gQ == NULL_KEY) llSay(0, \"key null\");\n"
        + "        else llSay(0, \"key set\");\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "    dataserver(key q, string data)\n    {\n"
        + "        if (q == gQ) llSay(0, \"count=\" + data);\n"
        + "        else llSay(0, \"stray\");\n"
        + "    }\n}\n";

    private static readonly NotecardScript[] SyncScriptList =
    {
        new("line", NotecardSyncKey("0201"), NotecardSyncKey("0101"), "line", SyncLineScript),
        new("line-miss", NotecardSyncKey("0202"), NotecardSyncKey("0102"), "line-miss", SyncLineMissScript),
        new("find-int", NotecardSyncKey("0203"), NotecardSyncKey("0103"), "find-int", SyncFindIntScript),
        new("find-list", NotecardSyncKey("0204"), NotecardSyncKey("0104"), "find-list", SyncFindListScript),
        new("count", NotecardSyncKey("0205"), NotecardSyncKey("0105"), "count", SyncCountScript),
        new("os", NotecardSyncKey("0206"), NotecardSyncKey("0106"), "os", SyncOsslScript),
        new("os-denied", NotecardSyncKey("0207"), NotecardSyncKey("0107"), "os-denied", SyncOsslDeniedScript),
        new("find-crlf", NotecardSyncKey("0208"), NotecardSyncKey("0108"), "find-crlf", SyncFindCrlfScript),
    };

    private static NotecardScript SyncScriptBy(string tag)
        => SyncScriptList.First(s => s.Tag == tag);

    /// <summary>notecard-sync.lsl: the scripts, each behind a "// == &lt;tag> ==" marker line.</summary>
    private static string NotecardSyncLsl()
    {
        var sb = new StringBuilder();
        foreach (NotecardScript s in SyncScriptList)
        {
            Line(sb, "// == " + s.Tag + " ==");
            sb.Append(s.Source);
        }
        return sb.ToString();
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// Q376's recording. The engine clock is the pin's test seam
    /// (Clock.SetSourceForTesting), frozen as Q375's run freezes it: none of
    /// these seven bodies sleeps — a synchronous read answers its own value and
    /// a miss answers without the 15 ms a fetch's ScriptSleep would set — so a
    /// frozen clock turns any pause the engine does take into a visible one.
    /// Every section asserts the shape it names before it records what the engine
    /// left.
    /// </summary>
    private static string RunNotecardSync(string revision, bool yengine)
    {
        // Frozen at a nonzero base and never moved, as Q375's run freezes it:
        // no section of this row sleeps, so any pause the engine does take
        // stays a pause and the run's waits are the event queue's alone.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            SyncPlan[] plans =
            {
                new("line", SyncScriptBy("line"), "ChatThrottle false", SyncPlain, false, null),
                new("line-miss", SyncScriptBy("line-miss"), "ChatThrottle false", SyncPlain, false, null),
                new("find-int", SyncScriptBy("find-int"), "ChatThrottle false", SyncPlain, false, null),
                new("find-list", SyncScriptBy("find-list"), "ChatThrottle false", SyncPlain, false, null),
                new(
                    "count",
                    SyncScriptBy("count"),
                    "ChatThrottle false",
                    SyncPlain,
                    false,
                    tap => tap.Dones.Any(d => d.Type == SupportedEventList.Events.DATASERVER)),
                new("os", SyncScriptBy("os"), "ChatThrottle false, OSFunctionThreatLevel VeryHigh", SyncVeryHigh, false, null),
                new("os-denied", SyncScriptBy("os-denied"), "ChatThrottle false, the shipped [OSSL] stance", SyncPlain, true, null),
                new(
                    "find-crlf",
                    SyncScriptBy("find-crlf"),
                    "ChatThrottle false",
                    SyncPlain,
                    false,
                    tap => tap.Dones.Any(d => d.Type == SupportedEventList.Events.DATASERVER)),
            };

            var sections = new StringBuilder();
            string engine = null;
            foreach (SyncPlan plan in plans)
            {
                string sectionEngine = RunSyncSection(sections, plan, yengine);
                engine ??= sectionEngine;
                Require(sectionEngine == engine, "the notecard-sync sections ran on different engines");
            }
            Require(engine == "InWorldz.Phlox", "the notecard-sync run engine is " + engine);

            // The top matter the replay reads back: the pin, the engine, the
            // four cards every section's prim carried and the eight scripts
            // with the source hashes the .lsl file is pinned to.
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            SyncCard(sb, "card", SyncCardAsset, SyncCardItem);
            SyncCard(sb, "long", SyncLongCardAsset, SyncLongCardItem);
            SyncCard(sb, "many", SyncManyCardAsset, SyncManyCardItem);
            SyncCard(sb, "crlf", SyncCrlfCardAsset, SyncCrlfCardItem);
            foreach (NotecardScript s in SyncScriptList)
                Line(sb, "script " + s.Tag + " " + s.Item + " " + s.Asset + " " + s.Name + " "
                    + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(s.Source))));
            sb.Append(sections);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>One section: its name, its script, the configuration lines it records and applies, and whether the pin stops it.</summary>
    private sealed record SyncPlan(
        string Name,
        NotecardScript Script,
        string Config,
        Action<IConfigSource> Configure,
        bool Killed,
        Func<EventTap, bool>? Settled);

    /// <summary>The chat throttle off, as Q375's run has it: a section says a dozen lines and the throttle would reorder them.</summary>
    private static Action<IConfigSource> SyncPlain => NotecardChatOff;

    /// <summary>The ceiling the three VeryHigh reads need (OsslGate.cs's threat-level test).</summary>
    private static Action<IConfigSource> SyncVeryHigh =>
        cfg =>
        {
            NotecardChatOff(cfg);
            cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "VeryHigh");
        };

    /// <summary>
    /// The four cards every section's prim carries: the plain one, the long one,
    /// the many-line one and the one whose every stored line ends in '\r's.
    /// </summary>
    private static void SyncSetup(SchedulerHarness h)
    {
        AddNotecardCard(h, "card", SyncCardItem, SyncCardAsset, SyncCardText);
        AddNotecardCard(h, "long", SyncLongCardItem, SyncLongCardAsset, SyncLongCardText);
        AddNotecardCard(h, "many", SyncManyCardItem, SyncManyCardAsset, SyncManyCardText);
        AddNotecardCard(h, "crlf", SyncCrlfCardItem, SyncCrlfCardAsset, SyncCrlfCardText);
    }

    /// <summary>One top-matter `card` line: the name a read uses and the item and asset the run stored it under.</summary>
    private static void SyncCard(StringBuilder sb, string name, UUID asset, UUID item)
        => Line(sb, "card " + name + " " + asset + " " + item);

    private static string RunSyncSection(StringBuilder sb, SyncPlan plan, bool yengine)
    {
        using var h = NotecardHarness(yengine, plan.Configure);
        SyncSetup(h);
        Line(sb, "section " + plan.Name);
        Line(sb, "config " + plan.Config);
        Line(sb, "ran " + plan.Script.Tag);

        UUID item = RezNotecardScript(h, plan.Script);
        var tap = new EventTap(h, item);
        string state = plan.Killed ? "Killed" : "Waiting";
        if (!tap.PumpUntil(() => h.RunStateOf(item) == state && (plan.Settled?.Invoke(tap) ?? true), Cap))
            throw new InvalidOperationException(
                $"the {plan.Name} script did not reach {state}: " + h.Diagnose(item)
                + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so an event that lands late is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));

        if (plan.Killed)
        {
            // The stop the pin records for the dead script: RunState Killed,
            // the GeneralEnable flag off, the termination reason the engine's
            // message, and the script off the run queue.
            string status = h.StatusOf(item);
            Require(status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                $"the {plan.Name} script's status is {status}");
            Require(!h.IsOnRunQueue(item), $"the {plan.Name} script is still on the run queue");
            Line(sb, "status " + status);
            Line(sb, "on-run-queue false");
        }
        else
        {
            Line(sb, "run-state " + h.RunStateOf(item));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return h.Engine.Name;
    }
}