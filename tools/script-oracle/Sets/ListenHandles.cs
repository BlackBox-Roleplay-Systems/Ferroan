// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// listen-handles.txt: P4.F3.3's recording (Q366) — the four listen host calls,
// the handles they hand out, the control and the removal, and `osListenRegex`'s
// two pattern checks. It does not repeat P4.19c's filter order, its rate, its
// self-mute or its exact-range miss (docs/plans/PHASE4-FUNCTIONS-COMMS.md 124);
// the caps it runs under are the same 64, 1000 and 20 that recording carries,
// and the 65th call is this row's case because this row's function is the one
// that asks for it. Every number in the file is read back out of the engine —
// the handles from what the calls answered, the registrations from
// PhloxListenManager under its own lock, the ranges and the caps from the
// engine's own fields — and none is written from this tool's constants.
//
// What the file is for. `llListen` hands the registration to
// PhloxListenManager.Add, which answers the lowest integer at least 1 the
// script does not hold (PhloxListenManager.cs 272-276), answers the handle an
// active listen of the same filters already holds (241-252), and refuses with
// -1 and no shout at the cap (255-269). `llListenControl` sets the listen's
// on/off state (LSLSystemAPI.cs 5355, SetActive 378-390) and `llListenRemove`
// drops one handle and leaves the script's others (5356-5360, Remove 402-413),
// so a removed handle is free again and the next registration takes it.
// `osListenRegex` (14056-14064) runs the gate, then four refusals, then the
// same registration `llListen` runs: a key that does not parse answers -1 with
// no shout (14060), each pattern its bitfield names is compiled and a throw
// answers the fixed sentence and -1 (14061-14062), and otherwise the
// registration goes in with the bitfield (14063). Add stores a pattern only
// when its bit is set and the filter is not empty (288-289), so an empty name
// with bit 1 is the wildcard after the pattern check. The gate runs first,
// which the last harness shows: under `Allow_osListenRegex = false` a pattern
// that does not parse stops the script with the disabled-in-configuration text
// and never reaches the pattern check, where a port that validated first would
// shout "Name regex is invalid." and answer -1 with the script running.
//
// How the lines read. `pin`, `engine` and the four `*script` lines name the
// revision, the engine and the SHA-256 of each script, so the file ties to the
// source that produced it. `caps` and `ranges` are the numbers the engine
// reports. Each `prim` line gives a prim's role, name, id and position; the
// speaker is named by the deliveries and is not a scene object, because the
// delivery entry point this file uses carries no position (see below).
// Each `reg` line is one call's own answer, taken from what the script said:
// the label the script gave it and the handle or -1 it returned, so the
// allocation rule, the reuse, the freed handle, the refused 65th and the three
// refusals are all in the file as the calls answered them. Each `held` line is
// what the manager holds for one registration, read back under its own lock:
// the label, the handle, the channel, the name and message filters, the key
// filter, the osListenRegex bitfield, and whether the manager built a regex for
// each filter — the last two are the observable of PhloxListenManager.cs
// 288-289, and an empty filter with its bit set carries `no` there. Each
// `held-count` line is how many listens one script's item holds. Each `state`
// line is what the manager says a listen is — active, disabled or gone — or,
// for a script's own line, the run state the script stands in, which is how
// "the script keeps running" after a refusal is recorded. Each `listen` line is
// one delivery the engine posted to a listener, in post order: the channel, the
// speaker's name and the message in hex, and the speaker's key. A delivery no
// `listen` answers is a refusal. Each `shout` line is one DEBUG_CHANNEL line
// the run raised, in order. The `gate` lines are the second harness: its
// script's asset, its engine, its two says, its run state, its full status,
// whether it is still on the run queue and what its queue holds.
//
// Text in this file is lowercase hex of its UTF-8 bytes, and an empty text is
// `-`, so no line carries two spaces in a row and every field is one token.
//
// The deliveries are the manager's own entry point. `DeliverChat(channel,
// speakerName, speakerKey, message)` (PhloxListenManager.cs 468-469) is the
// region-chat form the scene's chat hook reaches through, and the pin's own
// listen tests drive it the same way (Tests/InWorldz.Phlox.Tests
// /ListenHandleAndRateTests.cs 47-57). It reaches the ChatTypeEnum overload
// with Region, whose range is infinite, so the distance check and the speaker's
// position lookup are both skipped (497-521) and no speaker prim needs rez'ing;
// the scene path that would carry a real chat line to a listen is P4.F3.1
// (Q364), which does not exist yet.
//
// Every mid-run read is taken while the script is parked. The harness stops
// the master scheduler thread and the tool drives DoWork by hand, so nothing
// else advances the script between a read and the pass that produced it; the
// wait is still on the park and not on the say alone, because the whole
// handler runs to its `llSleep` in one pass and a read taken on the say could
// otherwise be taken before the pass that follows it. Each delivery is made
// inside such a park, so the order the control changes take against the lines
// is the order in the file and not a race.
//
// The ids below are this set's alone: no other set uses 0000000366xx.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ListenHandlesSet : RecordingSet
    {
        public override string Name => "listen-handles";

        public override string Record(string revision, bool yengine) => RunListenHandles(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("listen-handles.lsl", HandlesScript),
                ("listen-cap.lsl", ListenCapScript),
                ("listen-regex.lsl", RegexScript),
                ("listen-gate.lsl", GateDeniedScript),
            };
    }

    // This set's three prims, the speaker its deliveries name, and the asset
    // its gate script is rez'd under (Q366).
    private static readonly UUID HandlesPrimId = new("00000000-0000-0000-0000-000000366001");
    private static readonly UUID CapPrimId = new("00000000-0000-0000-0000-000000366002");
    private static readonly UUID RegexPrimId = new("00000000-0000-0000-0000-000000366003");
    private static readonly UUID GateAssetId = new("00000000-0000-0000-0000-000000366004");
    private static readonly UUID SpeakerId = new("00000000-0000-0000-0000-000000366005");

    // Every position inside the test scene's 256 m region: a group placed
    // outside it keeps <0, 0, 0>, and AddPrim reads the position back and
    // throws on the difference. The gate run has no prim of its own. The pin's
    // kill shout names the script's asset id and `RezScriptInto` randomises it,
    // so that script goes on the harness prim under an asset of this set's, as
    // the gate runs in Inertia.cs and FormatStrings.cs do.
    private static readonly Vector3 HandlesAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 CapAt = new(200f, 200f, 23f);
    private static readonly Vector3 RegexAt = new(12.5f, 50f, 23f);

    /// <summary>
    /// The handle script. Five registrations that show the allocation rule, the
    /// reuse and the freed handle, then the control and the removal around
    /// three delivered lines: one while the listen is switched off, one while
    /// it is on, and one after the removal. Each park is an <c>llSleep</c> the
    /// tool waits for, so it reads and delivers inside the window.
    /// </summary>
    private const string HandlesScript =
        "// P4.F3.3's handle script: five registrations over the allocation rule,\n"
        + "// the reuse and the freed handle, then the control and the removal\n"
        + "// around three delivered lines. The tool reads and delivers inside\n"
        + "// each llSleep, so the file's order is the run's order.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        integer first = llListen(51, \"\", NULL_KEY, \"\");\n"
        + "        integer same = llListen(51, \"\", NULL_KEY, \"\");\n"
        + "        integer other = llListen(52, \"\", NULL_KEY, \"\");\n"
        + "        llSay(0, \"reg first \" + (string)first);\n"
        + "        llSay(0, \"reg same \" + (string)same);\n"
        + "        llSay(0, \"reg other \" + (string)other);\n"
        + "        llSleep(1.0);\n"
        + "        llListenRemove(same);\n"
        + "        integer freed = llListen(53, \"\", NULL_KEY, \"\");\n"
        + "        integer next = llListen(54, \"\", NULL_KEY, \"\");\n"
        + "        llSay(0, \"reg freed \" + (string)freed);\n"
        + "        llSay(0, \"reg next \" + (string)next);\n"
        + "        llSleep(1.0);\n"
        + "        llListenControl(freed, 0);\n"
        + "        llSay(0, \"mark off\");\n"
        + "        llSleep(1.0);\n"
        + "        llListenControl(freed, 1);\n"
        + "        llSay(0, \"mark on\");\n"
        + "        llSleep(1.0);\n"
        + "        llListenRemove(next);\n"
        + "        llSay(0, \"mark removed\");\n"
        + "        llSleep(1.0);\n"
        + "    }\n"
        + "    listen(integer c, string n, key k, string m)\n    {\n"
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The cap script: registrations until the engine refuses one, keeping the
    /// refusal's own answer. The shipped per-script cap is 64, so the 65th call
    /// is the refusal, and the file carries the count the loop reached, the
    /// handle count the manager holds for the item and the run state the script
    /// stands in afterwards — which is how "the script keeps running" is
    /// recorded.
    ///
    /// The loop is a <c>while</c> whose condition carries the refusal, not a
    /// <c>for</c> with a <c>break</c>: the pin's LSL grammar has no break or
    /// continue at all (<c>grammar/LSL.g4</c>'s <c>funcBlockContent</c>), and
    /// its <c>for</c> takes an expression statement for its init and condition,
    /// not a declaration (79-81). A <c>for</c> that declares and a <c>break</c>
    /// are LSL habits, and both are syntax errors here — the run that first
    /// carried them reported four of them out of the loader and never rezzed
    /// the script.
    /// </summary>
    private const string ListenCapScript =
        "// P4.F3.3's cap script: llListen until the engine refuses one. The\n"
        + "// refusal's own answer is kept, and the script runs on past the loop.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        integer held = 0;\n"
        + "        integer refused = -1;\n"
        + "        integer i = 0;\n"
        + "        integer h = 0;\n"
        + "        while (i < 70 && refused < 0)\n        {\n"
        + "            h = llListen(200 + i, \"\", NULL_KEY, \"\");\n"
        + "            if (h < 0)\n"
        + "                refused = i;\n"
        + "            else\n"
        + "            {\n"
        + "                held = i + 1;\n"
        + "                ++i;\n"
        + "            }\n"
        + "        }\n"
        + "        llSay(0, \"reg held \" + (string)held);\n"
        + "        llSay(0, \"reg refused \" + (string)refused);\n"
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The regex script: five registrations over the four bitfields and the
    /// empty name, then the three refusals the plan names. The park is an
    /// <c>llSleep</c> the tool delivers its nine lines inside, so the heard
    /// lines come back in post order and the file's order is the run's.
    /// </summary>
    private const string RegexScript =
        "// P4.F3.3's regex script: the four bitfields and the empty name,\n"
        + "// then the two bad patterns and the bad key. The tool delivers its\n"
        + "// nine lines inside the llSleep, so the file's order is the run's.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        integer a = osListenRegex(71, \"Reg.*\", NULL_KEY, \"\", 1);\n"
        + "        integer b = osListenRegex(72, \"\", NULL_KEY, \"match.*\", 2);\n"
        + "        integer c = osListenRegex(73, \"Reg.*\", NULL_KEY, \"match.*\", 3);\n"
        + "        integer d = osListenRegex(74, \"Exact\", NULL_KEY, \"text\", 0);\n"
        + "        integer e = osListenRegex(75, \"\", NULL_KEY, \"\", 1);\n"
        + "        llSay(0, \"reg name \" + (string)a);\n"
        + "        llSay(0, \"reg msg \" + (string)b);\n"
        + "        llSay(0, \"reg both \" + (string)c);\n"
        + "        llSay(0, \"reg neither \" + (string)d);\n"
        + "        llSay(0, \"reg empty \" + (string)e);\n"
        + "        integer f = osListenRegex(76, \"(unclosed\", NULL_KEY, \"\", 1);\n"
        + "        integer g = osListenRegex(77, \"\", NULL_KEY, \"(unclosed\", 2);\n"
        + "        integer i = osListenRegex(78, \"\", \"not-a-key\", \"\", 0);\n"
        + "        llSay(0, \"reg badname \" + (string)f);\n"
        + "        llSay(0, \"reg badmsg \" + (string)g);\n"
        + "        llSay(0, \"reg badkey \" + (string)i);\n"
        + "        llSleep(1.0);\n"
        + "    }\n"
        + "    listen(integer c, string n, key k, string m)\n    {\n"
        + "    }\n"
        + "}\n";

    /// <summary>
    /// The gate script: one <c>osListenRegex</c> with a pattern that does not
    /// parse, under <c>Allow_osListenRegex = false</c>. The pin's body runs
    /// <c>OsslCheck</c> first (LSLSystemAPI.cs 14058), so the script stops with
    /// the disabled-in-configuration text and never reaches the pattern check
    /// at 14061.
    /// </summary>
    private const string GateDeniedScript =
        "// P4.F3.3's gate script: osListenRegex with a pattern that does not\n"
        + "// parse, under Allow_osListenRegex = false. The gate runs before the\n"
        + "// pattern check, so the script stops and never answers -1.\n"
        + "default\n{\n"
        + "    state_entry()\n    {\n"
        + "        llSay(0, \"mark before\");\n"
        + "        integer h = osListenRegex(81, \"(unclosed\", NULL_KEY, \"\", 1);\n"
        + "        llSay(0, \"mark after \" + (string)h);\n"
        + "    }\n"
        + "}\n";

    private static string RunListenHandles(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        var regs = new List<string>();
        var held = new List<string>();
        var heldCounts = new List<string>();
        var states = new List<string>();
        var listens = new List<string>();
        var shouts = new List<string>();
        string engine;
        int perScript;
        int perRegion;
        int rate;
        int whisper;
        int sayRange;
        int shoutRange;

        using (var h = new SchedulerHarness(ProbeListenCaps, withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            var listen = h.Engine.ListenManager;
            RequireShippedCaps(listen);
            engine = h.Engine.Name;
            perScript = listen.MaxListensPerScript;
            perRegion = listen.MaxListensPerRegion;
            rate = listen.MaxListenEventsPerSecond;
            whisper = Distance(h.Engine, "m_WhisperDistance");
            sayRange = Distance(h.Engine, "m_SayDistance");
            shoutRange = Distance(h.Engine, "m_ShoutDistance");

            // ── The handles, the control and the removal ─────────────────────
            SceneObjectPart handlesPart = AddPrim(h, "Handles", HandlesPrimId, HandlesAt);
            UUID handlesItem = h.RezScriptInto(handlesPart, HandlesScript);
            var tap = new EventTap(h, handlesItem);
            WaitParked(h, tap, handlesItem, "reg other 2");
            // The handle a script does not hold starts at 1, so handle 0 is
            // never issued; the second identical call answers the handle the
            // first took, and the third takes the next free one.
            regs.AddRange(RegLines(h, "first", "same", "other"));
            held.Add(Held(listen, handlesItem, 1, "first"));
            held.Add(Held(listen, handlesItem, 2, "other"));

            WaitParked(h, tap, handlesItem, "reg next 3");
            // The removed handle is the lowest free one again, and the one
            // after it skips the handle the script still holds.
            regs.AddRange(RegLines(h, "freed", "next"));
            held.Add(Held(listen, handlesItem, 1, "freed"));
            held.Add(Held(listen, handlesItem, 3, "removed"));
            states.Add("state other " + ProbeState(listen.IsActive(handlesItem, 2)));

            // Off, a chat the listen does not hear, then on.
            WaitParked(h, tap, handlesItem, "mark off");
            states.Add("state control-off " + ProbeState(listen.IsActive(handlesItem, 1)));
            Require(listen.IsActive(handlesItem, 1) == false, "the control-off did not switch the listen off");
            Deliver(listen, 53, "while-off");
            WaitParked(h, tap, handlesItem, "mark on");
            tap.PumpFor(TimeSpan.FromMilliseconds(250));
            Require(Listens(tap).Count == 0, "the switched-off listen heard a chat");

            states.Add("state control-on " + ProbeState(listen.IsActive(handlesItem, 1)));
            Require(listen.IsActive(handlesItem, 1) == true, "the control-on did not switch the listen on");
            Deliver(listen, 53, "while-on");
            WaitParked(h, tap, handlesItem, "mark removed");
            tap.PumpFor(TimeSpan.FromMilliseconds(250));
            Require(Listens(tap).Count == 1, "the switched-on listen heard nothing");

            // Removed, then silence: the removal takes one handle and leaves
            // the script's others.
            states.Add("state removed " + ProbeState(listen.IsActive(handlesItem, 3)));
            Require(listen.IsActive(handlesItem, 3) == null, "the removed listen is still registered");
            states.Add("state kept " + ProbeState(listen.IsActive(handlesItem, 2)));
            Require(listen.IsActive(handlesItem, 2) == true, "the removal took a handle the script did not remove");
            Deliver(listen, 54, "after-remove");
            if (!tap.PumpUntil(() => h.RunStateOf(handlesItem) == "Waiting", Cap))
                throw new InvalidOperationException("the handles script did not finish: " + h.Diagnose(handlesItem));
            tap.PumpFor(TimeSpan.FromMilliseconds(250));
            Require(Listens(tap).Count == 1, "the removed listen heard a chat");
            listens.AddRange(ListenLines(tap));

            // ── The cap ──────────────────────────────────────────────────────
            SceneObjectPart capPart = AddPrim(h, "Cap", CapPrimId, CapAt);
            UUID capItem = h.RezScriptInto(capPart, ListenCapScript);
            var capTap = new EventTap(h, capItem);
            WaitSay(h, capTap, capItem, "reg refused 64");
            if (!capTap.PumpUntil(() => h.RunStateOf(capItem) == "Waiting", Cap))
                throw new InvalidOperationException("the cap script did not finish: " + h.Diagnose(capItem));
            regs.AddRange(RegLines(h, "held", "refused"));
            heldCounts.Add("held-count cap " + HeldCount(listen, capItem));
            states.Add("state cap " + h.RunStateOf(capItem));

            // ── The regex registrations, their refusals and their deliveries ──
            SceneObjectPart regexPart = AddPrim(h, "Regex", RegexPrimId, RegexAt);
            UUID regexItem = h.RezScriptInto(regexPart, RegexScript);
            var regexTap = new EventTap(h, regexItem);
            WaitParked(h, regexTap, regexItem, "reg badkey -1");
            regs.AddRange(RegLines(h, "name", "msg", "both", "neither", "empty", "badname", "badmsg", "badkey"));
            // The two pattern shouts, in the order the body runs them, and the
            // bad key's silence: a third shout, or one after the key's, would
            // mean the order or the key check moved.
            var errors = h.SaidOn.Where(s => s.Channel == DebugChannel).Select(s => s.Message).ToList();
            Require(errors.Count == 2, "the regex run shouted " + errors.Count + " lines, not two");
            Require(errors[0] == "Script error: Name regex is invalid.", "the first shout is " + errors[0]);
            Require(errors[1] == "Script error: Message regex is invalid.", "the second shout is " + errors[1]);
            shouts.AddRange(errors.Select(message => "shout " + Hex(Encoding.UTF8.GetBytes(message))));
            // Each registration as the manager holds it. The three refusals
            // registered nothing, so handle 6 of this script is not there.
            Require(listen.IsActive(regexItem, 6) == null, "a refused call registered a listen");
            foreach (var (label, handle) in
                     new[] { ("name", 1), ("msg", 2), ("both", 3), ("neither", 4), ("empty", 5) })
                held.Add(Held(listen, regexItem, handle, label));

            // Nine lines inside the park: five must be heard and four must not.
            // Each negative answers a wrong implementation, not only the right
            // one — "Other" is heard by a name filter that ignored bit 1 only
            // if the pattern were the empty wildcard, "nope" on 73 is heard by
            // a listener that ran bit 2 alone, and "Exacta" is heard by one that
            // built a regex where bit 0 says exact.
            Deliver(listen, 71, "matches", "Regexp");
            Deliver(listen, 71, "matches", "Other");
            Deliver(listen, 72, "matched", "Anyone");
            Deliver(listen, 72, "nope", "Anyone");
            Deliver(listen, 73, "nope", "Regexp");
            Deliver(listen, 73, "matched", "Regexp");
            Deliver(listen, 74, "text", "Exacta");
            Deliver(listen, 74, "text", "Exact");
            Deliver(listen, 75, "", "Anyone");
            if (!regexTap.PumpUntil(() => h.RunStateOf(regexItem) == "Waiting", Cap))
                throw new InvalidOperationException("the regex script did not finish: " + h.Diagnose(regexItem));
            tap.PumpFor(TimeSpan.FromMilliseconds(250));
            var regexHeard = Listens(regexTap);
            Require(regexHeard.Count == 5, "the regex listener heard " + regexHeard.Count + " listens, not 5");
            Require(regexHeard.Select(line => line.Channel).SequenceEqual(new[] { 71, 72, 73, 74, 75 }),
                "the heard channels are not 71, 72, 73, 74, 75 in post order");
            Require(regexHeard[0].Name == "Regexp" && regexHeard[0].Message == "matches",
                "the name-regex listen is not the matching name: " + regexHeard[0].Name);
            Require(regexHeard[1].Message == "matched",
                "the message-regex listen is not the matching message: " + regexHeard[1].Message);
            Require(regexHeard[2].Name == "Regexp" && regexHeard[2].Message == "matched",
                "the both-filters listen is not the matching pair");
            Require(regexHeard[3].Name == "Exact" && regexHeard[3].Message == "text",
                "the exact listen is not the exact pair");
            Require(regexHeard[4].Name == "Anyone", "the wildcard listen is not from Anyone");
            states.Add("state regex " + h.RunStateOf(regexItem));
            listens.AddRange(ListenLines(regexTap));
        }

        // ── The gate: Allow_osListenRegex = false ────────────────────────────
        string gateEngine;
        var gateSays = new List<string>();
        string gateStatus;
        bool gateQueued;
        int gateQueue;
        using (var h = new SchedulerHarness(RegexDenied, withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            gateEngine = h.Engine.Name;
            UUID gateItem = h.RezScript(GateDeniedScript, GateAssetId);
            var tap = new EventTap(h, gateItem);
            WaitSay(h, tap, gateItem, "mark before");
            Require(tap.PumpUntil(() => h.RunStateOf(gateItem) == "Killed", Cap),
                "the denied script was not stopped: " + h.Diagnose(gateItem));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            foreach (var (channel, message) in h.SaidOn)
                gateSays.Add("gate say " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            gateStatus = h.StatusOf(gateItem);
            gateQueued = h.IsOnRunQueue(gateItem);
            gateQueue = tap.Queue().Count;
            Require(gateStatus.Contains("RunState=Killed") && gateStatus.Contains("GeneralEnable=False"),
                "the denied script's status is " + gateStatus);
            Require(!gateQueued, "the denied script is still on the run queue");
            // The gate's own text and not the pattern check's: the body runs
            // OsslCheck (14058) before it builds either pattern (14061-14062).
            // The shout is checked whole, asset id and all, because the asset is
            // this set's own and the pin's kill text names it — which is also
            // what makes the file reproducible, the asset the harness would
            // randomise being the one volatile field in it.
            Require(gateSays.Contains("gate say " + DebugChannel + " "
                        + Hex(Encoding.UTF8.GetBytes(
                            "Script error: Script " + GateAssetId
                            + " encountered a problem and was stopped: OSSL Permission Error: "
                            + "osListenRegex disabled in region configuration"))),
                "the denied run did not shout the pin's whole kill text");
            Require(!gateSays.Any(line => line.Contains(
                        Hex(Encoding.UTF8.GetBytes("Name regex is invalid")))),
                "the denied run reached the pattern check");
            Require(!gateSays.Any(line => line.Contains(
                        Hex(Encoding.UTF8.GetBytes("mark after")))),
                "the denied script ran on past the call");
        }

        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        Line(sb, "script " + Hash(HandlesScript));
        Line(sb, "capscript " + Hash(ListenCapScript));
        Line(sb, "regexscript " + Hash(RegexScript));
        Line(sb, "gatescript " + Hash(GateDeniedScript));
        Line(sb, "caps per-script " + perScript + " per-region " + perRegion + " rate " + rate);
        Line(sb, "ranges whisper " + whisper + " say " + sayRange + " shout " + shoutRange);
        Line(sb, "prim handles Handles " + HandlesPrimId + " at " + V(HandlesAt));
        Line(sb, "prim cap Cap " + CapPrimId + " at " + V(CapAt));
        Line(sb, "prim regex Regex " + RegexPrimId + " at " + V(RegexAt));
        Line(sb, "prim speaker Speaker " + SpeakerId);
        foreach (var line in regs)
            Line(sb, line);
        foreach (var line in held)
            Line(sb, line);
        foreach (var line in heldCounts)
            Line(sb, line);
        foreach (var line in states)
            Line(sb, line);
        foreach (var line in listens)
            Line(sb, line);
        foreach (var line in shouts)
            Line(sb, line);
        Line(sb, "gate asset " + GateAssetId);
        Line(sb, "gate engine " + gateEngine);
        foreach (var line in gateSays)
            Line(sb, line);
        Line(sb, "gate state Killed");
        Line(sb, "gate status " + gateStatus);
        Line(sb, "gate on-run-queue " + (gateQueued ? "true" : "false"));
        Line(sb, "gate queue " + gateQueue);
        return sb.ToString();
    }

    private static string Hash(string script) => Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));

    /// <summary>
    /// The `reg` lines for the labels asked for, in the order the script said
    /// them: each is one call's own answer, the handle the registration took or
    /// the -1 a refusal gave. A label is matched whole, so "reg held" is not
    /// taken for a line that merely begins with it.
    /// </summary>
    private static List<string> RegLines(SchedulerHarness h, params string[] labels)
        => h.SaidOn
            .Where(s => s.Channel == 0 && labels.Any(label => s.Message.StartsWith("reg " + label + " ", StringComparison.Ordinal)))
            .Select(s => s.Message)
            .ToList();

    /// <summary>One delivery through the manager's region-chat entry point.</summary>
    private static void Deliver(PhloxListenManager listen, int channel, string message, string speaker = "Speaker")
        => listen.DeliverChat(channel, speaker, SpeakerId, message);

    /// <summary>
    /// One registration as the manager holds it, read back out of it under its
    /// own lock (PhloxListenManager.cs 288-290): the channel, the name and
    /// message filters, the key filter, the bitfield, and whether the manager
    /// built a regex for each filter. The recording carries what the engine
    /// registered, not what this tool asked for.
    /// </summary>
    private static string Held(PhloxListenManager listen, UUID item, int handle, string label)
    {
        HeldEntry entry = HeldOf(listen, item, handle);
        return "held " + label + " handle " + entry.Handle + " channel " + entry.Channel
               + " name " + HexText(entry.Name) + " key " + entry.Key
               + " msg " + HexText(entry.Msg) + " bits " + entry.Bits
               + " name-regex " + (entry.NameRegex ? "yes" : "no")
               + " msg-regex " + (entry.MsgRegex ? "yes" : "no");
    }

    /// <summary>How many listens one script's item holds.</summary>
    private static int HeldCount(PhloxListenManager listen, UUID item)
    {
        lock (Gate(listen))
            return ByItem(listen).TryGetValue(item, out var byHandle) ? byHandle.Count : 0;
    }

    /// <summary>One registration's fields, snapshotted under the manager's lock.</summary>
    private readonly record struct HeldEntry(
        int Handle, int Channel, string Name, UUID Key, string Msg, int Bits, bool NameRegex, bool MsgRegex);

    /// <summary>
    /// One registration as the manager holds it, snapshotted under its own
    /// lock. `ListenEntry` is internal to the engine and the tool's assembly
    /// name is the one the engine opens its internals to, so the fields are
    /// read directly rather than through a seam the pin does not offer.
    /// </summary>
    private static HeldEntry HeldOf(PhloxListenManager listen, UUID item, int handle)
    {
        lock (Gate(listen))
        {
            var byHandle = ByItem(listen).TryGetValue(item, out var held) ? held : null;
            if (byHandle == null)
                throw new InvalidOperationException("the engine holds no listen of that script");
            if (!byHandle.TryGetValue(handle, out var entry))
                throw new InvalidOperationException("the engine holds no listen " + handle + " of that script");
            return new HeldEntry(entry.Handle, entry.Channel, entry.FilterName, entry.FilterKey,
                entry.FilterMsg, entry.RegexBitfield, entry.NameRegex != null, entry.MsgRegex != null);
        }
    }

    private static object Gate(PhloxListenManager listen)
        => ReflectField("m_Lock").GetValue(listen)!;

    private static Dictionary<UUID, Dictionary<int, ListenEntry>> ByItem(PhloxListenManager listen)
        => (Dictionary<UUID, Dictionary<int, ListenEntry>>)ReflectField("m_ByItem").GetValue(listen)!;

    /// <summary>
    /// One non-public instance field of the listen manager, looked up by name
    /// and refused with it. <c>GetField</c> answers <c>null</c> for a member
    /// the engine renamed or dropped, and the null-forgiving operator these two
    /// reads carried turned that into a <c>NullReferenceException</c> out of
    /// <c>GetValue</c> naming nothing — the silence the rest of this file's
    /// reads refuse with a name, as <see cref="HeldOf"/> does. The helper is
    /// called <c>ReflectField</c> and not <c>Field</c> because every
    /// <c>Sets/*.cs</c> compiles into one <c>partial class Program</c> and
    /// <c>Inventory.cs</c> already declares a local function of that name.
    /// </summary>
    private static FieldInfo ReflectField(string name)
        => typeof(PhloxListenManager)
               .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
           ?? throw new InvalidOperationException("PhloxListenManager has no " + name);

    /// <summary>A text field as this file writes it: lowercase hex, or `-`.</summary>
    private static string HexText(string value)
        => string.IsNullOrEmpty(value) ? "-" : Hex(Encoding.UTF8.GetBytes(value));

    private readonly record struct HeardListen(int Channel, string Name, UUID Key, string Message);

    /// <summary>
    /// Every listen the engine posted to one listener, in post order, with the
    /// four arguments the VM hands the handler (PostListenEvent,
    /// PhloxListenManager.cs 751-778).
    /// </summary>
    private static List<HeardListen> Listens(EventTap tap)
    {
        var lines = new List<HeardListen>();
        foreach (PostedEvent evt in tap.Seen())
        {
            if (evt.EventType != SupportedEventList.Events.LISTEN) continue;
            object[] args = evt.Args;
            if (args.Length != 4 || args[0] is not int channel || args[1] is not string speakerName
                || args[2] is not string speakerKey || args[3] is not string text)
                throw new InvalidOperationException("the listen event does not carry channel, name, key and message");
            if (!UUID.TryParse(speakerKey, out UUID key))
                throw new InvalidOperationException("the listen event's speaker key does not parse: " + speakerKey);
            lines.Add(new HeardListen(channel, speakerName, key, text));
        }
        return lines;
    }

    private static List<string> ListenLines(EventTap tap)
        => Listens(tap).Select(line => "listen " + line.Channel + " " + HexText(line.Name) + " "
                                       + line.Key + " " + HexText(line.Message)).ToList();

    private static void WaitSay(SchedulerHarness h, EventTap tap, UUID item, string message)
    {
        if (!tap.PumpUntil(() => h.SaidOn.Any(s => s.Channel == 0 && s.Message == message), Cap))
            throw new InvalidOperationException("the script never said '" + message + "': " + h.Diagnose(item));
    }

    /// <summary>
    /// Waits for one of the script's own lines and for the script to be parked
    /// in its <c>llSleep</c>, so what the tool reads of the manager is what the
    /// script left it as.
    /// </summary>
    private static void WaitParked(SchedulerHarness h, EventTap tap, UUID item, string message)
    {
        if (!tap.PumpUntil(() => h.SaidOn.Any(s => s.Channel == 0 && s.Message == message)
                                 && h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "the script never said '" + message + "' and parked: " + h.Diagnose(item));
    }

    /// <summary>
    /// The shipped caps at a threat level that permits the call, with
    /// <c>Allow_osListenRegex = false</c> on top: the key the plan names
    /// (docs/plans/PHASE4-FUNCTIONS-COMMS.md 74). The threat level is raised
    /// because <c>osListenRegex</c> is Low and the shipped level is VeryLow
    /// (OsslGate.cs 96-104, IOSSL_Api.cs 49-77), and without the raise the
    /// refusal would be the threat level's text and not the configuration's.
    /// The <c>Allow_</c> line parses as false, which leaves the function's
    /// control at zero and gives the disabled-in-configuration text whatever
    /// the threat level is (OsslGate.cs 173-176, 213-215).
    /// </summary>
    private static void RegexDenied(IConfigSource config)
    {
        ProbeListenCaps(config);
        // The section ProbeListenCaps already added, so the line goes on it and
        // not through AddConfig again, which throws on a name that exists.
        config.Configs["OSSL"].Set("Allow_osListenRegex", "false");
    }
}