// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// iw-notecard-remote-script.txt: Q561's recording (P4.G27.5, "Notecard and
// remote script" — iwMakeNotecard and iwRemoteLoadScriptPin) in twenty
// sections, one harness each. The row's oracle names the cases of P4.G19.3
// and P4.G6.6 on these names — "a string and a list, a name already used,
// the notecard text read back" and "a matching pin, a wrong pin, a target
// owned by someone else, the running flag and the start parameter" — and the
// pass is this recording at the pin, matched by Ferroan. The engine clock is
// the pin's test seam (Clock.SetSourceForTesting), frozen for the whole run
// as the sleeps runs moves by hand, so every sleep reads back exact: the
// notecard sections' five seconds (`LSLSystemAPI.cs` 5766, the body's
// `finally`, on every path past the pre-try null-host return) are read at
// the park and run by hand; the remote-load sections park the same way —
// the shim is inline (SyscallShim.cs 6091-6102), so the body's
// `ScriptSleep(3000)` is the direct wake write (241-250), and the scheduler
// takes the sleeping caller off the run queue at the opcode boundary after
// the call (`DoTimeslices` over `CheckRunstateChange`,
// PhloxExecutionScheduler.cs 1434-1441), so the caller's say of its return
// — the row's subject — is deferred until the run serves the wake, and
// every section's park wake reads the call's 3000: each refusal's shout and
// say leave a `ChatSleep` 15 the body's own 3000 overwrites, and the
// Modify and pin-gate paths fall through to the same 3000 (3073). The run
// then advances the 3000, the return's say records, its own 15 ms
// `ChatSleep` parks the caller once more, and the run advances the 15 too —
// every caller ends Waiting as the notecard sections' scripts do.
//
// The notecard sections (eight):
//
// - list: `iwMakeNotecard("made", ["first", "second line", ""])` — the join
//   puts the newline *between* the items (5711-5717), so the stored body is
//   "first\nsecond line\n" and the document's length line reads 18, where
//   the os list form's body ends every item with a newline and its document
//   carries no trailing one (Q537). The document is recorded whole — length
//   and SHA-256 — so a join one newline off, a trailing newline, or the os
//   document's closing brace without its newline all read as different
//   digests.
// - mixed: the parity case's list — a string, two integers, a float, a
//   vector, a rotation and a key — whose elements spell the way the pin's
//   `GetLSLStringItem` spells them (LSLList.cs 437-464): the float at six
//   fixed decimals with Halcyon's no-sign-on-zero rule (Encoding.cs 128-133),
//   the tuples likewise, the integers in decimal, the key as its text. An
//   implementation that spelled a float in Rust's shortest form, or joined
//   the tuple with a comma and no space, fails here.
// - name-used: three calls all requesting "made". The prim never loses or
//   replaces an item by a name already in it
//   (SceneObjectPartInventory.cs 1011-1024): the cards take "made", "made 1"
//   and "made 2" in that order, and each call's own five seconds is read at
//   its park — the finally's sleep rides every call, not only the last.
// - empty-name: `string.IsNullOrEmpty(name)` (5710) refuses without a word;
//   the recording carries the park's 5000 and zero cards, the pin's own test
//   reading exactly this (NotecardReadRulesTests.cs
//   `MakeNotecardWaitsOnEveryPath`).
// - near-cap: one 60,000-character ASCII item — the largest body this
//   recording can carry, and the proof a body near the cap stores whole:
//   the document is 60,082 bytes with "Text length 60000". The cap itself
//   (65,536 units, 5706 and 5716 — both its refusal past it and its store
//   at it) is **unreachable from a pin script**, and that is a fact of the
//   recording, not a gap in it: the pin's engine charges every string
//   4 + 2×Length bytes against a 131,072 budget (MemoryCalc.CalcSizeOf's
//   String case; VM/MemoryInfo.cs 26's MAX_MEMORY, the same number the
//   list's own construction check holds), so a list whose members total
//   past 65,534 characters refuses to build — "Out of memory", the script
//   dies before the call — and the joined text the cap reads needs members
//   totaling at least 65,537 units' worth: n items charging 4n + 2ΣL with
//   ΣL + (n−1) ≥ 65,537 charge at least 2n + 131,076 for every n ≥ 1. The
//   wall is why this section stops at 60,000 characters — the peak stack
//   charge (frame, "made", the string, the list) near 120,066, the wall at
//   131,072 — and why the cap's own boundary lives on the Ferroan side:
//   this row's replay tests it as direct witnesses over the frame handler
//   (no engine, no charge: 65,536 units admitted, 65,537 refused), and
//   docs/found/Q561.md records the wall and the two witnesses. The text is
//   one source literal and not a built string because Ferroan's engine
//   charges a script's live bytes against its 131,072 limit that a built
//   string past the budget peaks past (MakeNotecard.cs's cut section
//   records the engine split; the literal is one charge, inside the limit).
// - two-byte: 32,769 two-byte characters — 32,769 UTF-16 units, inside the
//   cap, and 65,538 bytes, past a byte cap. The pin counts units (the
//   `StringBuilder.Length` is its .NET string's) and stores the whole
//   65,620-byte document with "Text length 65538"; an implementation that
//   capped bytes refuses here. The literal is the size Q537's cut section
//   proved both engines carry.
// - empty-list: `[]` — the loop runs zero times, the body is the empty
//   text, and the document is the 78 bytes whose length line reads 0 and
//   whose closing brace and newline the os document does not carry.
// - store-failed: the pin's own test's seam (HalcyonChecksTests.cs 617-636)
//   — a `DispatchProxy` over the scene's asset service whose `Store` answers
//   null, installed after the rez (the rez's own asset store rides the real
//   service) and before any pump, so the deferred body (5729-5735: the
//   store, then `ShoutError("Notecard asset storage failed!")` and **no
//   item**) meets the proxy. The recording carries the shout on
//   DEBUG_CHANNEL with its `Script error: ` prefix, the 5000 park behind it
//   ("its existing 5 s only" — the finally's sleep overwrites the shout's
//   `ChatSleep` 15), and zero cards; the done say follows the park. Ferroan
//   cannot fail its store the same way — its frame hands the asset to the
//   region's worker and the hand-off stands in for the store — so the
//   replay forces the hand-off's refusal instead (docs/found/Q561.md
//   records the window that leaves).
//
// The remote-load sections (twelve) are Q452's case table over the `iw`
// name: the same scene shape (the source part at `Source` owned by `Owner`
// holding the `loader` script item, the destination at …05610101 owned by
// `Owner` at the guard scale with the section's pin), the same refusals in
// the pin's order (LSLSystemAPI.cs 2979-3074 at Pin10 7dbaf74dd6: the zero
// pin 2981, the unparseable key 2988, the gone target in the dashed and the
// compact spelling 2996, the differing owner 3003, the script's own part
// 3009, the missing script 3017-3037, the destination without Modify 3044,
// the no-pin-set 3049 and the mismatch 3054), the passing path and the
// stopped copy. The caller template differs in the one thing the row is
// about: `integer r = iwRemoteLoadScriptPin(...); llSay(0, (string)r);` —
// the return value is the script's own text, so every section's chat carries
// it (1 the passing path and the stopped copy, 0 every early refusal, -2 the
// no-pin-set, -1 the mismatch), and the two pin-gate sections carry **no
// denial shout**: the pin's `doShout` false (2971) suppresses the two
// `Script update denied` ShoutErrors (3051, 3056) and nothing else — the
// `iw` form's mismatch and no-pin-set sections are the recording's proof
// that a port which shouted them (the `ll` form's behaviour) fails here.
// The other refusals' shouts and says are the `ll` form's texts verbatim,
// spoken before the return's say, and the not-found's target is the pin's
// `destId.ToString()` — the dashed canonical respelling the compact section
// proves. The copy sections carry the copy's every field the pin's copy and
// start read (Q452's block over the same `RezScriptFromPrim` core,
// Scene.Inventory.cs 2753-2856): the running flag and the start parameter
// the row names among them, the stopped copy loaded held (GeneralEnable
// false) and saying nothing.
//
// # The lines
//
// The head carries `pin <revision>` and one `script <name> <hash>` line per
// source of iw-notecard-remote-script.lsl (the twenty sources behind
// their `// == <name> ==` marker lines, in run order), then every section's
// lines in its run's order.
//
// A notecard section: `section <name>`, `engine <name>`, `asset <key>` (the
// rez key, one per section and not one per set for the loader's bytecode
// cache, as at MakeNotecard's `CreationAssetPrefix`), the chat lines in
// order — `said 0 <hex>` and `error <hex>` (ShoutError's `Script error: `
// prefix included, 658-663) — `sleep 5000` and `state Sleeping` the call's
// own park read at the frozen clock, `state <state>` the final state,
// `notecards <n>` the prim's notecard items sorted by name the way the pin's
// own test sorts them (OsMakeNotecardTests.cs `Notecards`), then — for the
// sections that store one — `notecard-name <hex>` the requested name,
// `item-ids-ok true` the cards' item ids distinct and non-zero, and one
// `card` line per card with the same twenty-two words make-notecard.txt
// carries: the index; the name and description as hex (the description the
// pin's capitalized `Script Generated Notecard`, 5724 and 5743); the item's
// type, inventory type, the five permission masks and the flags in decimal
// (base and current `PermissionMask.All` — 581632, Export in none of them,
// 5748-5751 — and next All); the nine verdicts the pin's assertions
// establish and the replay recomputes; and the asset's data length and
// SHA-256 — the document read back, over the whole Linden text.
//
// A remote-load section: `section <name>`, `engine <name>`, `args <hex
// target> <hex name> <pin> <running> <start>` — the call's own arguments as
// the script writes them — `sleep 3000` and `state Sleeping` the caller's
// park wake and run state read back on the frozen clock, the `said 0 <hex>`
// and `error <hex>` lines in chat order (the running copy section's carries
// the copy's "copied" first and the caller's deferred return say last),
// and — the two copy sections — the copy's fields as the tool reads them
// off the destination's task inventory and the engine, Q452's block field
// for field.
//
// What the recording does NOT carry: the notecard sections' status and queue
// lines (no gate stops these scripts — nothing is killed and nothing is
// queued), the remote-load sections' setpin readbacks (the setter is
// Q452's, and the pin gate is the one field the nopin and mismatch sections
// set at the part directly), and the deprecated call (the `ll` name, not
// this row's). The storage failure's worker-side window — a hand-off the
// frame admitted and the worker then failing — has no pin counterpart to
// record and is a finding, not a line (docs/found/Q561.md).
//
// crates/ferroan-scene/src/frame/tests/iw_notecard_remote_script_replay.rs
// replays every section on the Ferroan frame: the notecard sections through
// the region-start path the production start runs (the says, the five
// seconds' park, the cards off the stored scene and the document digests off
// the jobs the frame queued for its region worker), the storage failure
// through the hand-off's own refusal (the queue filled and closed), and the
// remote-load sections through the region-start path over Q452's core — the
// copy's fields off the destination, the posted start consumed as the
// worker's, the source part untouched — with the return value's witnesses
// (1, -1, -2 and the refusal texts) run as real caller scripts through the
// engine, where the trampoline's mapping is the code under test.

using PermissionMask = OpenSim.Framework.PermissionMask;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class IwNotecardRemoteScriptSet : RecordingSet
    {
        public override string Name => "iw-notecard-remote-script";

        public override string Record(string revision, bool yengine) => RunIwNotecardRemoteScript(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("iw-notecard-remote-script.lsl", IwNotecardRemoteScriptLsl()) };
    }

    // ── The frozen clock ──────────────────────────────────────────────────────

    /// <summary>
    /// The run's mutable clock: the seam's source reads it, and the notecard
    /// sections advance it by the sleeps they read (the five seconds the
    /// body's `finally` leaves, then the done say's own 15 ms `ChatSleep`).
    /// The remote-load sections advance by the call's 3000 — the wake that
    /// lets the caller say its return — and then by that say's 15 ms, the
    /// caller ending Waiting as the notecard sections' scripts do.
    /// </summary>
    private sealed class IwClock
    {
        public ulong Now;

        public void Advance(ulong ms) => Now += ms;
    }

    // ── The notecard sections ─────────────────────────────────────────────────

    /// <summary>
    /// One notecard section: the source it rez's, the key it rez's on, the
    /// calls it makes, the cards it leaves, and the exact chat lines the run
    /// must carry.
    /// </summary>
    private sealed class IwNotecardCase
    {
        public string Name = "";
        public string Source = "";
        public UUID Asset;
        public int Calls = 1;
        public int ExpectedCards;
        public string RequestedName;
        public bool FailingStore;

        /// <summary>The section's exact chat lines, in order, as the strict count requires.</summary>
        public (int Channel, string Message)[] ExpectSaid = Array.Empty<(int, string)>();
    }

    private static IwNotecardCase[] IwNotecardCases()
    {
        var done = new (int, string)[] { (0, "done") };
        return new[]
        {
            new IwNotecardCase
            {
                Name = "list", Source = IwNotecardListScript, Asset = IwNotecardAsset(1),
                ExpectedCards = 1, RequestedName = "made", ExpectSaid = done,
            },
            new IwNotecardCase
            {
                Name = "mixed", Source = IwNotecardMixedScript, Asset = IwNotecardAsset(2),
                ExpectedCards = 1, RequestedName = "mixed", ExpectSaid = done,
            },
            new IwNotecardCase
            {
                Name = "name-used", Source = IwNotecardNameScript, Asset = IwNotecardAsset(3),
                Calls = 3, ExpectedCards = 3, RequestedName = "made", ExpectSaid = done,
            },
            new IwNotecardCase
            {
                Name = "empty-name", Source = IwNotecardEmptyNameScript, Asset = IwNotecardAsset(4),
                ExpectedCards = 0, ExpectSaid = done,
            },
            new IwNotecardCase
            {
                // The largest body the engine's accounting carries: the cap
                // itself is unreachable from a pin script (the section list's
                // header records the arithmetic), so the recording stops just
                // short of it and the replay's direct witnesses hold the
                // boundary.
                Name = "near-cap", Source = IwNotecardNearCapScript, Asset = IwNotecardAsset(5),
                ExpectedCards = 1, RequestedName = "made", ExpectSaid = done,
            },
            new IwNotecardCase
            {
                Name = "two-byte", Source = IwNotecardTwoByteScript, Asset = IwNotecardAsset(6),
                ExpectedCards = 1, RequestedName = "made", ExpectSaid = done,
            },
            new IwNotecardCase
            {
                Name = "empty-list", Source = IwNotecardEmptyListScript, Asset = IwNotecardAsset(7),
                ExpectedCards = 1, RequestedName = "made", ExpectSaid = done,
            },
            new IwNotecardCase
            {
                // The pin's own storage-failure test (HalcyonChecksTests.cs
                // 627-637): the shout and no item, the five seconds behind
                // the shout and nothing else, and the done say after the
                // park.
                Name = "store-failed", Source = IwNotecardStoreFailedScript, Asset = IwNotecardAsset(8),
                FailingStore = true, ExpectedCards = 0,
                ExpectSaid = new (int, string)[]
                {
                    (DebugChannel, "Script error: Notecard asset storage failed!"),
                    (0, "done"),
                },
            },
        };
    }

    // ── The scripts ──────────────────────────────────────────────────────────

    // The list form: the newline between the items and none after the last
    // (5711-5717), the empty third item the join's trailing separator.
    private static string IwNotecardListScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"made\", [\"first\", \"second line\", \"\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The parity case's list (OsMakeNotecardTests.cs `ParityCalls`): every
    // element shape `GetLSLStringItem` spells differently.
    private static string IwNotecardMixedScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"mixed\", [\"a\", 1, -2, 2.5, <1.0, 2.0, 3.0>, <0.0, 0.0, 0.0, 1.0>, (key)\"00000000-0000-4000-8000-000000000001\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The name already used, three times over: the prim holds none, the
    // first call takes the name, and the next two take the next free
    // suffixes (SceneObjectPartInventory.cs 1011-1024), each call its own
    // five seconds.
    private static string IwNotecardNameScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"made\", [\"already here\"]);\n"
        + "        iwMakeNotecard(\"made\", [\"one\"]);\n"
        + "        iwMakeNotecard(\"made\", [\"two\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The empty name (5710): the refusal the pin's own test reads at the
    // park with no item.
    private static string IwNotecardEmptyNameScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"\", [\"text\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The largest body the engine carries: 60,000 characters, the string
    // charged 4 + 120,000 bytes against the 131,072 budget (MemoryCalc's
    // String case, VM/MemoryInfo.cs 26) — the section list's header records
    // why the cap's own 65,536-unit edge is unreachable from a pin script
    // and where the replay holds it instead. One source literal and not a
    // built string for the engine-memory reason make-notecard's cut section
    // records: the literal is one charge inside the 131,072 limit, a built
    // string peaks past it.
    private static string IwNotecardNearCapScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"made\", [\"" + new string('a', 60000) + "\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The units-not-bytes edge: 32,769 two-byte characters are 32,769 units
    // (inside the cap) and 65,538 bytes (past a byte cap). The pin counts
    // units and stores; 65,620 document bytes over "Text length 65538".
    private static string IwNotecardTwoByteScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"made\", [\"" + new string('é', 32769) + "\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The empty list: the loop runs zero times, the body the empty text, the
    // document the 78 bytes whose length line reads 0.
    private static string IwNotecardEmptyListScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"made\", []);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The storage failure's call: the proxy answers the store null and the
    // body shouts and makes no item (5729-5735).
    private static string IwNotecardStoreFailedScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        iwMakeNotecard(\"card\", [\"line\"]);\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // ── The asset keys ───────────────────────────────────────────────────────

    // The key each notecard section rezzes with (MakeNotecard's
    // `CreationAssetPrefix` reason, Q561's own block): the loader's bytecode
    // cache is a file keyed on the asset id under a folder every harness of
    // this assembly shares, so two sections on one key would have the second
    // start the first's compiled script. No other set's keys carry this
    // prefix.
    private const string IwNotecardAssetPrefix = "00000000-0000-0000-0000-00000561";

    private static UUID IwNotecardAsset(int section) =>
        new(IwNotecardAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // ── The notecard run ─────────────────────────────────────────────────────

    /// <summary>
    /// Q561's recording. The engine clock is the pin's test seam frozen for
    /// the whole run, every section advancing it by the sleeps it reads —
    /// the notecard sections' five seconds and the done say's 15 ms, the
    /// remote-load sections' 3000 and the return say's 15 ms. Every section
    /// asserts the behavior it names before it records what the engine left:
    /// the call's own park, the section's exact chat lines, and — the storing
    /// sections — the cards and their documents.
    /// </summary>
    private static string RunIwNotecardRemoteScript(string revision, bool yengine)
    {
        var clock = new IwClock { Now = (ulong)Environment.TickCount64 };
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => clock.Now);
        try
        {
            var bodies = new List<string>();
            foreach (IwNotecardCase c in IwNotecardCases())
                bodies.Add(RunIwNotecardSection(c, yengine, clock));
            foreach (IwRemoteLoadCase c in IwRemoteLoadCases())
                bodies.Add(RunIwRemoteLoadSection(c, yengine, clock));
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            foreach (var (name, source) in IwNotecardRemoteScriptSources())
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (string body in bodies) sb.Append(body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>One notecard section's run: the rez, the park, the hand-run sleeps, the strict counts and the cards.</summary>
    private static string RunIwNotecardSection(IwNotecardCase c, bool yengine, IwClock clock)
    {
        using var h = RemoteLoadHarness(yengine);
        Require(h.Engine.Name == "InWorldz.Phlox", "the iw notecard run engine is " + h.Engine.Name);
        Require(c.Source.Contains("iwMakeNotecard(", StringComparison.Ordinal),
            $"the {c.Name} section's source no longer carries its call");

        // The window the item creation dates must fall inside. The pin's
        // `TaskInventoryItem.CreationDate` is the wall-clock second (5741),
        // read off the system clock and not the frozen one.
        uint before = MakeNotecardUnixSeconds();
        UUID item = h.RezScript(c.Source, c.Asset);
        if (c.FailingStore)
        {
            // The pin's own test's seam (HalcyonChecksTests.cs 617-632): a
            // DispatchProxy over the scene's asset service whose `Store`
            // answers null. Installed after the rez — the rez's own asset
            // store rides the real service — and before any pump, so the
            // deferred body (which runs only once the scheduler pumps) meets
            // the proxy.
            var proxy = DispatchProxy.Create<OpenSim.Services.Interfaces.IAssetService, IwFailingStore>();
            ((IwFailingStore)(object)proxy).Inner = h.Scene.AssetService;
            typeof(Scene).GetField("m_AssetService", BindingFlags.NonPublic | BindingFlags.Instance)!
                .SetValue(h.Scene, proxy);
        }

        // Each call's park: the body runs on the shim's async lane and its
        // return carries the `finally`'s five seconds (5766), so the script
        // sleeps on the frozen clock until the run moves it. The card count
        // tells the parks apart when more than one call makes cards; the
        // zero-card sections' single park is the state alone.
        string parkWake = "none";
        for (int call = 1; call <= c.Calls; call++)
        {
            int want = call;
            Require(h.PumpUntil(() => IwNotecardParked(h, item, c, want), Cap),
                $"the {c.Name} section's call {call} never parked: " + h.Diagnose(item));
            (string wake, string state) = RemoteLoadSleepRead(h, item);
            parkWake = wake;
            Require(parkWake == "5000" && state == "Sleeping",
                $"the {c.Name} section's call {call} slept {parkWake} ms in state {state}, not 5000 ms in Sleeping");
            clock.Advance(5000);
        }

        // The done say follows the last park, and the say's own 15 ms
        // ChatSleep parks it once more before the run ends waiting.
        Require(h.PumpUntil(() => h.SaidOn.Any(s => s.Channel == 0 && s.Message == "done"), Cap),
            $"the {c.Name} section's script never said its done line: " + h.Diagnose(item));
        clock.Advance(15);
        Require(h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
            $"the {c.Name} section's script is {h.RunStateOf(item)}, not Waiting");
        uint after = MakeNotecardUnixSeconds();

        // The settle window and the strict counts: the section's exact chat
        // lines and nothing more — a late line would say something.
        h.PumpFor(TimeSpan.FromMilliseconds(500));
        (int Channel, string Message)[] said = h.SaidOn.ToArray();
        Require(said.Length == c.ExpectSaid.Length,
            $"the {c.Name} section carried {said.Length} chat lines, not {c.ExpectSaid.Length}");
        for (int i = 0; i < said.Length; i++)
            Require(said[i].Channel == c.ExpectSaid[i].Channel && said[i].Message == c.ExpectSaid[i].Message,
                $"the {c.Name} section's chat line {i} is {said[i].Channel} \"{said[i].Message}\", "
                    + $"not {c.ExpectSaid[i].Channel} \"{c.ExpectSaid[i].Message}\"");

        var cards = h.Prim.Inventory
            .GetInventoryItems()
            .Where(i => i.Type == (int)AssetType.Notecard)
            .OrderBy(i => i.Name, StringComparer.Ordinal)
            .ToArray();
        Require(
            cards.Length == c.ExpectedCards,
            $"the {c.Name} section left {cards.Length} notecards in the prim, not {c.ExpectedCards}");
        if (c.FailingStore)
            Require(h.Prim.Inventory.GetInventoryItem("card") == null,
                "the storage failure landed an item the pin's body refuses to make");

        var sb = new StringBuilder();
        Line(sb, "section " + c.Name);
        Line(sb, "engine " + h.Engine.Name);
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == c.Asset, $"the item's asset is {carried}, not this section's {c.Asset}");
        Line(sb, "asset " + carried.ToString());
        foreach ((int channel, string message) in said)
        {
            Require(channel is 0 or DebugChannel, "the " + c.Name + " section said on channel " + channel);
            Line(sb, (channel == 0 ? "said 0 " : "error ") + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "sleep " + parkWake);
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "notecards " + cards.Length);
        if (cards.Length == 0)
            return sb.ToString();

        Line(sb, "notecard-name " + Hex(Encoding.UTF8.GetBytes(c.RequestedName)));
        var ids = new HashSet<UUID>();
        foreach (TaskInventoryItem card in cards)
            Require(
                !card.ItemID.IsZero() && ids.Add(card.ItemID),
                "the section's notecards do not carry distinct non-zero item ids");
        Line(sb, "item-ids-ok true");

        for (int index = 0; index < cards.Length; index++)
        {
            TaskInventoryItem card = cards[index];
            var cardAsset = h.Scene.AssetService.Get(card.AssetID.ToString());
            Require(
                cardAsset != null && cardAsset.Data != null,
                $"the {c.Name} section's card {index} points at an asset the service never took");
            // The pin's own assertions for this body (the masks at 5748-5751
            // and the description at 5724 and 5743, beside OsMakeNotecard-
            // Tests.cs's relations the two bodies share), as the verdicts the
            // replay recomputes: a card that failed any of them stops the run
            // here instead of recording a wrong true.
            Require(card.OwnerID == h.Prim.OwnerID, $"card {index}'s owner is not the prim's");
            Require(card.CreatorID == h.Prim.OwnerID, $"card {index}'s creator is not the owner");
            Require(card.ParentPartID == h.Prim.UUID, $"card {index}'s parent part is not the prim");
            Require(
                card.BasePermissions == (uint)PermissionMask.All
                && card.CurrentPermissions == (uint)PermissionMask.All,
                $"card {index} does not carry All as base and current");
            Require(
                card.NextPermissions == (uint)PermissionMask.All,
                $"card {index}'s next mask is not All");
            Require(
                card.EveryonePermissions == 0 && card.GroupPermissions == 0 && card.Flags == 0,
                $"card {index} carries a non-zero everyone, group or flags value");
            Require(
                card.Type == (int)AssetType.Notecard && card.InvType == (int)InventoryType.Notecard,
                $"card {index} is not a notecard item");
            Require(!card.AssetID.IsZero(), $"card {index} carries no asset id");
            Require(
                card.CreationDate >= before && card.CreationDate <= after,
                $"card {index} was created at {card.CreationDate}, outside the run's {before}..{after}");
            Require(
                cardAsset.Type == (sbyte)AssetType.Notecard,
                $"card {index}'s asset is not of the notecard type");
            Require(
                cardAsset.Name == c.RequestedName,
                $"card {index}'s asset is named [{cardAsset.Name}], not the requested [{c.RequestedName}]");
            Require(
                cardAsset.Description == "Script Generated Notecard"
                && card.Description == "Script Generated Notecard",
                $"card {index}'s description is not the pin's capitalized one");
            Require(
                cardAsset.Metadata.CreatorID == h.Prim.OwnerID.ToString(),
                $"card {index}'s asset creator is not the prim owner's id");
            Require(
                cardAsset.FullID == card.AssetID,
                $"card {index}'s asset id is not the one the item carries");

            Line(sb, "card " + index
                + " " + Hex(Encoding.UTF8.GetBytes(card.Name))
                + " " + Hex(Encoding.UTF8.GetBytes(card.Description))
                + " " + card.Type + " " + card.InvType
                + " " + card.BasePermissions + " " + card.CurrentPermissions + " " + card.NextPermissions
                + " " + card.EveryonePermissions + " " + card.GroupPermissions + " " + card.Flags
                + " true true true true true true true true true"
                + " " + cardAsset.Data.Length
                + " " + Hex(SHA256.HashData(cardAsset.Data)));
        }
        return sb.ToString();
    }

    /// <summary>
    /// One call's park: the run state Sleeping, the store-failed section's
    /// shout already spoken, and — the sections whose calls make cards —
    /// exactly the cards this call has made (the body lands its card before
    /// its return parks the script, so the count is the park's proof).
    /// </summary>
    private static bool IwNotecardParked(SchedulerHarness h, UUID item, IwNotecardCase c, int want)
    {
        if (h.RunStateOf(item) != "Sleeping") return false;
        if (c.FailingStore && !h.SaidOn.Any(s => s.Channel == DebugChannel)) return false;
        return c.ExpectedCards == 0 || IwNotecardCount(h) == want;
    }

    private static int IwNotecardCount(SchedulerHarness h) =>
        h.Prim.Inventory.GetInventoryItems().Count(i => i.Type == (int)AssetType.Notecard);

    // ── The remote-load sections ─────────────────────────────────────────────

    /// <summary>The destination part every section that builds one places at.</summary>
    private static readonly UUID IwRemoteLoadDestId = new("00000000-0000-0000-0000-000005610101");

    /// <summary>The otherowner section's destination owner: a key the scene holds no part for and that is not `Owner`.</summary>
    private static readonly UUID IwRemoteLoadOtherId = new("00000000-0000-0000-0000-000005610102");

    /// <summary>The gone target of the missing and missingcompact sections: a key no part of the scene holds.</summary>
    private static readonly UUID IwRemoteLoadMissingId = new("00000000-0000-0000-0000-000005610103");

    /// <summary>
    /// One remote-load section: the scene it builds, the call its caller
    /// script makes and the facts it requires before the tool records them —
    /// Q452's case shape over the `iw` name, without the deprecated call and
    /// the setter round trip (this row's names carry neither).
    /// </summary>
    private sealed class IwRemoteLoadCase
    {
        public string Name = "";
        public string Source = "";
        public string Call = "";
        public string Target = "";
        public string ItemName = "loader";
        public int Pin;
        public int Running;
        public int Start;

        /// <summary>The destination part's UUID; Zero builds none.</summary>
        public UUID DestUuid = UUID.Zero;

        public UUID DestOwner = Owner;

        /// <summary>The destination part's ScriptAccessPin at setup.</summary>
        public int DestPin;

        /// <summary>False clears the destination's Modify bit (the nomodify section).</summary>
        public bool DestModify = true;

        /// <summary>The source's item of the name is a notecard, not a script (the noscript section).</summary>
        public bool LoaderNotecard;

        /// <summary>The source part carries no item of the name at all (the self section).</summary>
        public bool NoLoaderItem;

        public bool ExpectCopy;
        public bool ExpectRunning;
        public int ExpectStart;

        /// <summary>The section's exact chat lines, in order, as the strict count requires.</summary>
        public (int Channel, string Message)[] ExpectSaid = Array.Empty<(int, string)>();
    }

    /// <summary>
    /// The twelve sections in the pin's own order of refusals, with the
    /// passing path first and the stopped copy last. Every section's caller
    /// source is the template over its call line, and every section's chat
    /// carries the return's say — the `iw` form's integer answer, the row's
    /// subject — with the two pin-gate sections carrying no denial shout.
    /// </summary>
    private static IwRemoteLoadCase[] IwRemoteLoadCases()
    {
        string dest = IwRemoteLoadDestId.ToString();
        string err = "Script error: llRemoteLoadScriptPin: ";
        IwRemoteLoadCase[] cases =
        {
            new IwRemoteLoadCase
            {
                // The passing path: the copy starts and says while the
                // caller is parked at the call's 3000, and the caller's
                // return say follows the wake — the chat order is the run's.
                Name = "match", DestUuid = IwRemoteLoadDestId, DestPin = 99,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectCopy = true, ExpectRunning = true, ExpectStart = 424242,
                ExpectSaid = new (int, string)[] { (0, "copied"), (0, "1") },
            },
            new IwRemoteLoadCase
            {
                Name = "zeropin", DestUuid = IwRemoteLoadDestId, DestPin = 99,
                Target = dest, Pin = 0, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "PIN cannot be zero."), (0, "0") },
            },
            new IwRemoteLoadCase
            {
                Name = "badkey", Target = "not a key", Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (0, "Could not parse key not a key"), (0, "0") },
            },
            new IwRemoteLoadCase
            {
                Name = "missing", Target = IwRemoteLoadMissingId.ToString(), Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[]
                {
                    (DebugChannel, "Script error: llRemoteLoadScriptPin: Target prim ["
                        + IwRemoteLoadMissingId + "] not found."),
                    (0, "0"),
                },
            },
            new IwRemoteLoadCase
            {
                Name = "missingcompact", Target = IwRemoteLoadMissingId.ToString().Replace("-", ""),
                Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[]
                {
                    // The shout carries the dashed canonical text — the pin's
                    // destId.ToString() (2999) — not the compact spelling the
                    // call carried.
                    (DebugChannel, "Script error: llRemoteLoadScriptPin: Target prim ["
                        + IwRemoteLoadMissingId + "] not found."),
                    (0, "0"),
                },
            },
            new IwRemoteLoadCase
            {
                Name = "otherowner", DestUuid = IwRemoteLoadDestId, DestOwner = IwRemoteLoadOtherId, DestPin = 99,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Target prim ownership does not match."), (0, "0") },
            },
            new IwRemoteLoadCase
            {
                // No loader item at all: the self check's place before the
                // scan (3009 before 3017) is the fact, and a port that
                // scanned first would say "Could not find script loader"
                // where the pin shouts this.
                Name = "self", Target = Source.ToString(), NoLoaderItem = true,
                Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Target prim cannot be the source prim."), (0, "0") },
            },
            new IwRemoteLoadCase
            {
                Name = "noscript", DestUuid = IwRemoteLoadDestId, DestPin = 99, LoaderNotecard = true,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (0, "Could not find script loader"), (0, "0") },
            },
            new IwRemoteLoadCase
            {
                // The one refusal the `iw` form still shouts: `doShout` gates
                // only the two pin-gate denials (3049-3058), and the pin's own
                // test reads this shout as the denial that is not the PIN
                // (RemoteLoadPinTests.cs 50-56).
                Name = "nomodify", DestUuid = IwRemoteLoadDestId, DestPin = 99, DestModify = false,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Destination lacks Modify permission."), (0, "0") },
            },
            new IwRemoteLoadCase
            {
                // The no-pin-set gate: the pin answers -2 (3052) in silence —
                // the shout at 3051 is behind doShout, which the iw call
                // passes false (2971). A port that shouted it carries a line
                // the strict count refuses here.
                Name = "nopin", DestUuid = IwRemoteLoadDestId, DestPin = 0,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (0, "-2") },
            },
            new IwRemoteLoadCase
            {
                // The mismatch gate: the pin answers -1 (3057) in silence,
                // the same gated shout (3056).
                Name = "mismatch", DestUuid = IwRemoteLoadDestId, DestPin = 1234,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (0, "-1") },
            },
            new IwRemoteLoadCase
            {
                // The running flag off: the copy lands stopped, the engine
                // loads it held (no state_entry, GeneralEnable false,
                // PhloxExecutionScheduler.cs 397-406) and the start parameter
                // is the distinctive 31337. The return is still the passing
                // path's 1.
                Name = "stopped", DestUuid = IwRemoteLoadDestId, DestPin = 99,
                Target = dest, Pin = 99, Running = 0, Start = 31337,
                ExpectCopy = true, ExpectRunning = false, ExpectStart = 31337,
                ExpectSaid = new (int, string)[] { (0, "1") },
            },
        };
        foreach (IwRemoteLoadCase c in cases)
        {
            c.Call = IwRemoteLoadCallLine(c);
            c.Source = IwRemoteLoadCaller(c.Call);
        }
        return cases;
    }

    /// <summary>
    /// The call's statement: the pin's five arguments over the Phlox table's
    /// declaration (Defaults.cs 3654-3661 at Pin10, index 518). The target
    /// rides as the script writes it — dashed, compact or not a key — because
    /// the pin's parse reads the text (2988) and the recording's args line
    /// carries the same text.
    /// </summary>
    private static string IwRemoteLoadCallLine(IwRemoteLoadCase c) =>
        $"iwRemoteLoadScriptPin(\"{c.Target}\", \"{c.ItemName}\", {c.Pin}, {c.Running}, {c.Start})";

    /// <summary>
    /// The caller template: the scale guard sends the copy to the "copied"
    /// say and the caller to the call, and the caller says its return — the
    /// `iw` form's integer (2969-2972), the row's subject — so every
    /// section's chat carries the code the trampoline's mapping answers. The
    /// pin's shim is inline (SyscallShim.cs 6091-6102), so the body's
    /// ScriptSleep(3000) is the direct wake write (241-250) and the
    /// scheduler stops the handler at the opcode boundary after the call
    /// (PhloxExecutionScheduler.cs DoTimeslices over CheckRunstateChange,
    /// 1434-1441): the say runs only after the run serves the caller's
    /// wake, and its own 15 ms ChatSleep parks it once more — the park the
    /// tool reads is the call's 3000 on every path.
    ///
    /// The first line is the pin's own engine first-line rule, naming Phlox
    /// for the copy the way remote-load.lsl's templates do.
    /// </summary>
    private static string IwRemoteLoadCaller(string call) =>
        "//Phlox:lsl\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        if (llGetScale() == <2.0, 0.5, 1.25>)\n        {\n            llSay(0, \"copied\");\n        }\n"
        + "        else\n        {\n            integer r = " + call + ";\n            llSay(0, (string)r);\n        }\n    }\n}\n";

    /// <summary>One section's run: the scene, the caller, the pump, the strict counts and the facts.</summary>
    private static string RunIwRemoteLoadSection(IwRemoteLoadCase c, bool yengine, IwClock clock)
    {
        using var h = RemoteLoadHarness(yengine);
        Require(h.Engine.Name == "InWorldz.Phlox", "the iw remote-load run engine is " + h.Engine.Name);
        Require(c.Source.Contains(c.Call, StringComparison.Ordinal),
            $"the {c.Name} section's source no longer carries its call line");

        // The source part: the caller's home and the scan's part.
        SceneObjectPart src = RemoteLoadPart(h, Source, Owner, Vector3.One, PrimName, PrimAt);
        if (!c.NoLoaderItem)
        {
            if (c.LoaderNotecard)
                TaskInventoryHelpers.AddNotecard(h.Scene.AssetService, src, c.ItemName,
                    UUID.Random(), UUID.Random(), "not the script");
            else
                TaskInventoryHelpers.AddScript(h.Scene.AssetService, src, c.ItemName, c.Source);
        }

        // The destination part, when the section builds one.
        SceneObjectPart? dest = null;
        if (c.DestUuid != UUID.Zero)
        {
            dest = RemoteLoadPart(h, c.DestUuid, c.DestOwner, RemoteLoadGuardScale, "Target", RemoteLoadDestAt);
            dest.ScriptAccessPin = c.DestPin;
            // The pin's own qualification at 3044 — the name is ambiguous
            // between OpenSim.Framework and OpenMetaverse here.
            if (!c.DestModify) dest.OwnerMask &= ~(uint)global::OpenSim.Framework.PermissionMask.Modify;
        }

        // The caller: its state_entry makes the call, and the call's own
        // 3000 parks it before the say of its return runs. Every path leaves
        // the same wake: each refusal's shout and say leave a ChatSleep 15
        // the body's ScriptSleep(3000) overwrites (2984-3035), and the
        // Modify and pin-gate paths fall through to the 3000 at 3073.
        UUID caller = h.RezScriptInto(src, c.Source);
        Require(h.PumpUntil(() => h.RunStateOf(caller) == "Sleeping", Cap),
            $"the {c.Name} section's caller never slept: " + h.Diagnose(caller) + DiagnoseLoader(h.Loader, caller));
        (string wake, string state) = RemoteLoadSleepRead(h, caller);
        Require(wake == "3000" && state == "Sleeping",
            $"the {c.Name} section's caller slept {wake} ms in state {state}, not 3000 ms in Sleeping");

        // The copy, where the section lands one: the item is on the
        // destination's inventory inside the call, its interpreter after the
        // loader's compile queue, and its say after the scheduler runs its
        // state_entry.
        TaskInventoryItem? landed = null;
        if (c.ExpectCopy)
        {
            Require(dest != null, $"the {c.Name} section builds its destination part");
            landed = dest!.Inventory.GetInventoryItem(c.ItemName);
            Require(landed != null, $"the {c.Name} section landed no copy of {c.ItemName}");
            TaskInventoryItem copy = landed!;
            Require(h.PumpUntil(() => h.StateOf(copy.ItemID) != null, Cap),
                $"the {c.Name} section's copy never compiled: "
                    + h.Diagnose(caller) + DiagnoseLoader(h.Loader, copy.ItemID));
            if (c.ExpectRunning)
                Require(h.PumpUntil(() => h.SaidOn.Any(s => s.Channel == 0 && s.Message == "copied"), Cap),
                    $"the {c.Name} section's copy never said copied: "
                        + h.Diagnose(caller) + DiagnoseLoader(h.Loader, copy.ItemID));
        }

        // The return's say: the run serves the caller's wake, the say
        // records, and its own 15 ms ChatSleep parks the caller once more
        // before its state_entry ends — the same two advances the notecard
        // sections run behind their five seconds. The say is every section's
        // last chat line, the template's guarantee, and the strict counts
        // below prove it.
        string returnSaid = c.ExpectSaid[c.ExpectSaid.Length - 1].Message;
        clock.Advance(3000);
        Require(h.PumpUntil(() => h.SaidOn.Any(s => s.Channel == 0 && s.Message == returnSaid), Cap),
            $"the {c.Name} section's caller never said its return {returnSaid}: "
                + h.Diagnose(caller) + DiagnoseLoader(h.Loader, caller));
        clock.Advance(15);
        Require(h.PumpUntil(() => h.RunStateOf(caller) == "Waiting", Cap),
            $"the {c.Name} section's caller is {h.RunStateOf(caller)}, not Waiting");

        // The settle window and the strict counts: the section's exact chat
        // lines and nothing more — a late line would say something, and on
        // the two pin-gate sections a denial shout would be one.
        h.PumpFor(TimeSpan.FromMilliseconds(500));
        (int Channel, string Message)[] said = h.SaidOn.ToArray();
        Require(said.Length == c.ExpectSaid.Length,
            $"the {c.Name} section carried {said.Length} chat lines, not {c.ExpectSaid.Length}");
        for (int i = 0; i < said.Length; i++)
            Require(said[i].Channel == c.ExpectSaid[i].Channel && said[i].Message == c.ExpectSaid[i].Message,
                $"the {c.Name} section's chat line {i} is {said[i].Channel} \"{said[i].Message}\", "
                    + $"not {c.ExpectSaid[i].Channel} \"{c.ExpectSaid[i].Message}\"");
        if (!c.ExpectCopy && dest != null)
            Require(dest.Inventory.GetInventoryItem(c.ItemName) == null,
                $"the {c.Name} section landed a copy it must not");

        // The recording's lines.
        var sb = new StringBuilder();
        Line(sb, "section " + c.Name);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "args " + RemoteLoadTextHex(c.Target) + " " + RemoteLoadTextHex(c.ItemName)
            + " " + c.Pin + " " + c.Running + " " + c.Start);
        Line(sb, "sleep " + wake);
        Line(sb, "state " + state);
        foreach ((int channel, string message) in said)
        {
            Require(channel is 0 or DebugChannel, "the " + c.Name + " section said on channel " + channel);
            Line(sb, (channel == 0 ? "said 0 " : "error ") + RemoteLoadTextHex(message));
        }

        // The copy's facts, every field the pin's copy and start carry, each
        // mapping required against the parts and the source item the run
        // built — Q452's block over the same RezScriptFromPrim core
        // (Scene.Inventory.cs 2753-2856).
        if (c.ExpectCopy)
        {
            Require(dest != null, $"the {c.Name} section builds its destination part");
            SceneObjectPart destPart = dest!;
            TaskInventoryItem? maybe = src.Inventory.GetInventoryItem(c.ItemName);
            Require(maybe != null, $"the {c.Name} section's source held no {c.ItemName}");
            TaskInventoryItem source = maybe!;
            TaskInventoryItem item = landed!;
            Require(item.AssetID == source.AssetID, "the copy's asset is not the source item's");
            Require(item.ItemID != source.ItemID, "the copy kept the source item's id");
            Require(RemoteLoadIsUuidV4(item.ItemID), "the copy's item id is not a fresh random key");
            Require(item.ScriptRunning == c.ExpectRunning, $"the copy's running flag is {item.ScriptRunning}");
            Require(item.OwnerID == destPart.OwnerID, "the copy's owner is not the destination's");
            Require(item.GroupID == destPart.GroupID, "the copy's group is not the destination's");
            Require(item.ParentID == destPart.UUID && item.ParentPartID == destPart.UUID,
                "the copy's parent ids are not the destination's");
            Require(item.Name == c.ItemName && item.Description == source.Description,
                "the copy's name or description is not the source's");
            Require(item.CreatorID == source.CreatorID && item.CreatorData == source.CreatorData,
                "the copy's creator is not the source's");
            Require(item.Type == source.Type && item.InvType == source.InvType,
                "the copy's type words are not the source's");
            Require(item.BasePermissions == source.BasePermissions
                && item.CurrentPermissions == source.CurrentPermissions
                && item.NextPermissions == source.NextPermissions
                && item.EveryonePermissions == source.EveryonePermissions
                && item.GroupPermissions == source.GroupPermissions,
                "the copy's permission words are not the source's");
            Require(item.Flags == source.Flags, "the copy's flags are not the source's");
            Require(item.ExperienceID == source.ExperienceID, "the copy's experience is not the source's");
            Require(item.LastOwnerID == UUID.Zero, $"the copy's last owner is {item.LastOwnerID}");
            Require(item.PermsMask == 0 && item.PermsGranter == UUID.Zero,
                $"the copy's grant is mask {item.PermsMask} granter {item.PermsGranter}");
            RuntimeState copyState = (RuntimeState)h.StateOf(item.ItemID)!;
            int start = copyState.StartParameter;
            Require(start == c.ExpectStart, $"the copy's start parameter is {start}, not {c.ExpectStart}");
            string status = h.StatusOf(item.ItemID);
            Require(status.Contains(c.ExpectRunning ? "GeneralEnable=True" : "GeneralEnable=False"),
                $"the copy's status is {status}");
            Line(sb, "copy name " + RemoteLoadTextHex(item.Name));
            Line(sb, "copy running " + (item.ScriptRunning ? "yes" : "no"));
            Line(sb, "copy owner " + item.OwnerID);
            Line(sb, "copy group " + item.GroupID);
            Line(sb, "copy parent-id " + item.ParentID);
            Line(sb, "copy parent-part-id " + item.ParentPartID);
            Line(sb, "copy creator " + item.CreatorID);
            Line(sb, "copy creator-data " + RemoteLoadTextHex(item.CreatorData));
            Line(sb, "copy description " + RemoteLoadTextHex(item.Description));
            Line(sb, "copy type " + item.Type);
            Line(sb, "copy inv-type " + item.InvType);
            Line(sb, "copy flags " + item.Flags);
            Line(sb, "copy perms " + item.BasePermissions + " " + item.CurrentPermissions + " "
                + item.NextPermissions + " " + item.EveryonePermissions + " " + item.GroupPermissions);
            Line(sb, "copy perms-mask " + item.PermsMask);
            Line(sb, "copy perms-granter " + item.PermsGranter);
            Line(sb, "copy experience " + item.ExperienceID);
            Line(sb, "copy last-owner " + item.LastOwnerID);
            Line(sb, "copy item-shape yes");
            Line(sb, "copy asset same yes");
            Line(sb, "copy-status " + status);
            Line(sb, "start " + start);
        }
        return sb.ToString();
    }

    // ── The input file ───────────────────────────────────────────────────────

    /// <summary>The file's sources in run order: the eight notecard sections' and the twelve remote-load sections' callers.</summary>
    private static List<(string Name, string Source)> IwNotecardRemoteScriptSources()
    {
        var list = new List<(string, string)>();
        foreach (IwNotecardCase c in IwNotecardCases()) list.Add((c.Name, c.Source));
        foreach (IwRemoteLoadCase c in IwRemoteLoadCases()) list.Add((c.Name, c.Source));
        return list;
    }

    /// <summary>iw-notecard-remote-script.lsl: the twenty sources, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string IwNotecardRemoteScriptLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in IwNotecardRemoteScriptSources())
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }
}

/// <summary>
/// The store-failure seam of Q561's `store-failed` section, the pin's own
/// test's proxy (HalcyonChecksTests.cs 617-622): an `IAssetService` whose
/// `Store` answers null — the store failure the notecard body turns into
/// `ShoutError("Notecard asset storage failed!")` and no item (5729-5735) —
/// and every other member forwarded to the service it wraps. Top-level and
/// public so the runtime-generated proxy type `DispatchProxy.Create` derives
/// from it is visible whatever this assembly's container types' accessibility:
/// the pin's test nests the same shape inside its public test class.
/// </summary>
public class IwFailingStore : DispatchProxy
{
    public OpenSim.Services.Interfaces.IAssetService Inner;

    protected override object Invoke(MethodInfo m, object[] a)
        => m.Name == "Store" ? null : m.Invoke(Inner, a);
}