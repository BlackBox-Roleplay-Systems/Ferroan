// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// remote-load.txt: Q452's recording of the P4.G6.6 remote-script-load row —
// llSetRemoteScriptAccessPin, llRemoteLoadScriptPin and the deprecated
// llRemoteLoadScript — in fourteen sections, one harness each, on the frozen
// engine clock the reset and sleeps runs move by hand (Clock.SetSourceForTesting),
// so every sleep reads back exact. The row's oracle clause names five
// behaviors — "a matching pin, a wrong pin, a target owned by someone else,
// the running flag and the start parameter, and the deprecated call's shout" —
// and each has a section of its own (match, mismatch, otherowner, stopped,
// deprecated); the pin's other refusals ride beside them in the pin's order
// (LSLSystemAPI.cs 2979-3074 at Pin10 7dbaf74dd6): the zero pin (2981,
// zeropin), the unparseable key (2988, badkey), the gone target in the dashed
// and the compact spelling (2996, missing and missingcompact — the compact
// section's shout carries the dashed text, the pin's `destId.ToString()`,
// the canonical respelling the recording proves), the differing owner (3003,
// otherowner), the script's own part (3009, self), the name the source's
// inventory does not hold (3017-3037, noscript), the destination without
// Modify (3044, nomodify), the destination with no pin set (3049, nopin) and
// the destination whose pin differs (3054, mismatch).
//
// Every section builds the same scene shape: the source part at `Source`
// (…1111) owned by `Owner` (…2222) at `PrimAt` with the default scale,
// holding the script item named `loader`, and — when the section builds one —
// the destination part at …04520001 owned by `Owner` at (20.5, 40, 23) with
// the guard scale <2, 0.5, 1.25> (Q432c's distinctive scale, exact on every
// axis, so a read or a branch that hit the wrong part answers differently)
// and the section's pin. The `loader` item is added with
// TaskInventoryHelpers.AddScript under random item and asset ids: the
// loader's bytecode cache is a file keyed on the asset id under a folder
// every harness of this assembly shares (SchedulerHarness's
// BytecodeDirForCaller), so a section that rez'd on an earlier section's key
// would start the earlier section's compiled script (the Q546 note in
// tools/script-oracle/README.md), and random keys cannot collide with any
// section's or any other set's. The ids the recording names — the destination
// …04520001, the other owner …04520002, the gone target …04520003 — are
// values no other set uses.
//
// The caller script is one template per section: its `state_entry` guards on
// `llGetScale() == <2.0, 0.5, 1.25>` and says "copied" on that side, or makes
// the section's call on the other. The copy runs the same source — the pin's
// RezScriptFromPrim copies the item's asset (Scene.Inventory.cs 2803-2823),
// and CreateScriptInstance compiles that text (454-564) — so the guard sends
// the copy, running on the destination part at the guard scale, to the
// "copied" say and keeps the caller, on the source part at the default scale,
// on the call: no section's copy can load anything of its own.
//
// Each template's first line is the pin's engine first-line rule naming
// Phlox (`//Phlox:lsl`): the harness scene's own DefaultScriptEngine is
// empty, and without the line PhloxEngine.OnRezScript disowns the copy's
// load — the line stands in for the production ini's DefaultScriptEngine.
//
// The frozen clock is what makes `sleep 3000` exact: every path of the pin's
// shared implementation ends in `ScriptSleep(3000)` (3073, and 2984, 2991,
// 3000, 3006, 3012 and 3035 for the early refusals' own), and ScriptSleep
// overwrites NextWakeup with Clock.Now + ms (241-250), so the 15 ms a
// throttled say or ScriptShoutError's ChatSleep leaves under it is subsumed
// and the wake the tool reads is 3000 on every path. The pin's own test rig
// reads 3015 on a shout path (RemoteLoadPinTests.cs 75) because its
// SyscallContext accumulates the delays of an off-thread call; the engine is
// the reference here, as the rig's comment at LSLSystemAPI.cs 3072 says. The
// caller's state_entry ends in the call, so the call's sleep is the last
// sleep the handler leaves and the run state at the reading is Sleeping.
//
// The recording's lines, per section: `section <name>`, `engine <name>`,
// `args <hex target> <hex name> <pin> <running> <start>` — the call's own
// arguments as the script writes them, hex-encoded; the deprecated section
// carries four values (its call has no pin) — `sleep <ms>` and `state
// <state>` the caller's wake and run state read back on the frozen clock,
// the `said 0 <hex>` and `error <hex>` lines in chat order (the channel-0
// lines and the DEBUG_CHANNEL shouts; ShoutError's "Script error: " prefix
// included, 658-663), and — the setpin section only — `setpin-part <pin>`
// the destination part's ScriptAccessPin the setter script landed and
// `setpin-other <pin>` the source part's, untouched, which together are the
// write-lands-on-the-calling-part proof (2961-2964: the setter writes
// `m_host.ScriptAccessPin`, the part that runs it).
//
// The three sections that land a copy (match, stopped, setpin) carry the
// copy's fields as the tool reads them off the destination's task inventory
// and the engine: `copy name`, `copy running yes|no` (the item's
// ScriptRunning — 2845 overwrites the constructor's true with the call's
// flag), `copy owner`/`copy group`/`copy parent-id`/`copy parent-part-id`
// (the destination part's — 2809-2812), `copy creator`/`copy creator-data`/
// `copy description`/`copy type`/`copy inv-type`/`copy flags`/`copy perms`
// (base, current, next, everyone, group)/`copy experience` (the source
// item's — 2806-2822 and 2841-2844), `copy perms-mask`/`copy perms-granter`
// (zeroed on the way in, SceneObjectPartInventory.cs 548-550), `copy
// last-owner` (the constructor's zero), `copy item-shape yes` (the item id
// is the pin's fresh UUID.Random — 2805 — and neither it nor the asset id is
// a run-invariant text, so the recording carries the shape: dashed, version
// 4, variant), `copy asset same yes` (the copy's AssetID is the source
// item's, 2808, required before it is recorded), `copy-status <status>` the
// engine's own status line (StatusOf's Found/RunState/Enabled/GeneralEnable/
// LocalDisable/queued/terminated — GeneralEnable is the running flag's
// engine-side effect: a stopped copy is loaded held, no state_entry until a
// reset or the checkbox, PhloxExecutionScheduler.cs 397-406) and `start
// <int>` the copy's StartParameter (PhloxExecutionScheduler.cs 368: a fresh
// rez carries the call's parameter). The tool reads the start parameter and
// no script says it: llGetStartParameter exists at the pin (3128-3130) but
// Ferroan has no binding for it (Q508's row, unmerged), and a script that
// called it would not run on the Ferroan side of the compare. The five
// permission words are recorded as read and required equal to the source
// item's; the tool requires every mapping line above before it records.
//
// What the recording does NOT carry: the copy's CreationDate (the
// constructor's current Unix time, TaskInventoryItem.cs 172-177 — not a
// run-invariant text), OldItemID (no counterpart in Ferroan's item model),
// the loaded-held internals beyond StatusOf's GeneralEnable, ResumeScripts
// (2851) and SendPropertiesToClient (2853-2856 — the destination's owner
// holds no presence in the scene, so the pin's own try leaves both), and
// the differing-owner propagation branch (2825-2839), which the pin's LSL
// layer makes unreachable from llRemoteLoadScriptPin by refusing differing
// owners first (3003-3008). The stop sections' proofs are the strict chat
// counts after a 500 ms settle window: stopped says nothing at all (the
// held copy never runs its state_entry), and every refusal section requires
// the destination's inventory to hold no item of the name (the pin's own
// test asserts the same, RemoteLoadPinTests.cs 50). The self section
// carries no loader item at all, so the self check's place before the scan
// (3009 before 3017) is recorded: an order that scanned first would say
// "Could not find script loader" where the pin shouts the source-prim
// refusal. The deprecated section builds a fully passing destination and
// requires nothing landed: the pin's body (10520-10524) parses nothing and
// loads nothing — the shout and the three seconds are all of it.
//
// The setpin section runs two scripts: the setter (the `setpin-set` marker)
// on the destination part first, pumped until its write lands, and then the
// caller template (the `setpin` marker) on the source part, whose call the
// setter's pin admits — the LSL write and the load's pin gate are the one
// field, so a setter that wrote the wrong part, or a gate that read another,
// fails the section. The file's fifteen sources are written to
// remote-load.lsl, each behind a `// == <name> ==` marker line, and the
// head's `script <name> <hash>` lines are their SHA-256s.
//
// crates/ferroan-scene/src/frame/tests/remote_load_replay.rs replays the
// sections on the Ferroan frame: each section's args drive the frame's
// scene-call handler, the copied item's fields are read from the stored
// scene, the remote-load worker's inbox carries the posted start (the test
// consumes it as the worker and rez's the fixture source itself), the rez
// response carries the copy's "copied" say, and the script thread's probe
// answers the start parameter. The divergences the recording cannot show —
// the running-off copy posting no start, the worker's logged say, the
// queue's bounds — are in docs/found/Q452.md.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class RemoteLoadSet : RecordingSet
    {
        public override string Name => "remote-load";

        public override string Record(string revision, bool yengine) => RunRemoteLoad(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("remote-load.lsl", RemoteLoadLsl()) };
    }

    // ── The scene's fixed values ──────────────────────────────────────────────

    /// <summary>The destination part every section that builds one places at (the other owner is its owner, not its id).</summary>
    private static readonly UUID RemoteLoadDestId = new("00000000-0000-0000-0000-000004520001");

    /// <summary>The otherowner section's destination owner: a key the scene holds no part for and that is not `Owner`.</summary>
    private static readonly UUID RemoteLoadOtherId = new("00000000-0000-0000-0000-000004520002");

    /// <summary>The gone target of the missing and missingcompact sections: a key no part of the scene holds.</summary>
    private static readonly UUID RemoteLoadMissingId = new("00000000-0000-0000-0000-000004520003");

    /// <summary>
    /// The guard scale of the caller template: the destination part's scale,
    /// exact on every axis (Q432c's distinctive scale), so the copy — running
    /// the same source on the destination — takes the "copied" branch and the
    /// caller, on the source part at the default scale, takes the call.
    /// </summary>
    private static readonly Vector3 RemoteLoadGuardScale = new(2f, 0.5f, 1.25f);

    /// <summary>The destination part's position, fixed and unlike the source part's.</summary>
    private static readonly Vector3 RemoteLoadDestAt = new(20.5f, 40f, 23f);

    /// <summary>The pin the setpin section's setter script lands on the destination part.</summary>
    private const int RemoteLoadSetPinValue = 4242;

    // ── The sections ──────────────────────────────────────────────────────────

    /// <summary>
    /// One section: the scene it builds, the call its caller script makes and
    /// the facts it requires before the tool records them.
    /// </summary>
    private sealed class RemoteLoadCase
    {
        /// <summary>The section's name: its marker in remote-load.lsl and its `section` line's key.</summary>
        public string Name = "";

        /// <summary>The caller's source, built from the call line.</summary>
        public string Source = "";

        /// <summary>The call's statement — the template's injected line.</summary>
        public string Call = "";

        /// <summary>The call's target argument, as the script writes it.</summary>
        public string Target = "";

        /// <summary>The script name the call asks for.</summary>
        public string ItemName = "loader";

        public int Pin;
        public int Running;
        public int Start;

        /// <summary>The deprecated four-argument call: the args line carries four values.</summary>
        public bool Deprecated;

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

        /// <summary>
        /// Non-zero: a setter script lands this pin on the destination part
        /// before the caller runs (the setpin section).
        /// </summary>
        public int SetPin;

        public bool ExpectCopy;
        public bool ExpectRunning;
        public int ExpectStart;

        /// <summary>The section's exact chat lines, in order, as the strict count requires.</summary>
        public (int Channel, string Message)[] ExpectSaid = Array.Empty<(int, string)>();
    }
    // ── The case table ────────────────────────────────────────────────────────

    /// <summary>
    /// The fourteen sections in the pin's own order of refusals — the zero pin
    /// before the parse, the parse before the lookup, the lookup before the
    /// owner, the owner before the self, the self before the scan, the scan
    /// before the Modify, the Modify before the two pin gates — with the
    /// passing path first and the two row specials (the deprecated call, the
    /// setter round trip) last. Every section's caller source is the template
    /// over its call line.
    /// </summary>
    private static RemoteLoadCase[] RemoteLoadCases()
    {
        string dest = RemoteLoadDestId.ToString();
        string err = "Script error: llRemoteLoadScriptPin: ";
        RemoteLoadCase[] cases =
        {
            new RemoteLoadCase
            {
                Name = "match", DestUuid = RemoteLoadDestId, DestPin = 99,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectCopy = true, ExpectRunning = true, ExpectStart = 424242,
                ExpectSaid = new (int, string)[] { (0, "copied") },
            },
            new RemoteLoadCase
            {
                Name = "zeropin", DestUuid = RemoteLoadDestId, DestPin = 99,
                Target = dest, Pin = 0, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "PIN cannot be zero.") },
            },
            new RemoteLoadCase
            {
                Name = "badkey", Target = "not a key", Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (0, "Could not parse key not a key") },
            },
            new RemoteLoadCase
            {
                Name = "missing", Target = RemoteLoadMissingId.ToString(), Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[]
                {
                    (DebugChannel, "Script error: llRemoteLoadScriptPin: Target prim ["
                        + RemoteLoadMissingId + "] not found."),
                },
            },
            new RemoteLoadCase
            {
                Name = "missingcompact", Target = RemoteLoadMissingId.ToString().Replace("-", ""),
                Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[]
                {
                    // The shout carries the dashed canonical text — the pin's
                    // destId.ToString() (2999) — not the compact spelling the
                    // call carried.
                    (DebugChannel, "Script error: llRemoteLoadScriptPin: Target prim ["
                        + RemoteLoadMissingId + "] not found."),
                },
            },
            new RemoteLoadCase
            {
                Name = "otherowner", DestUuid = RemoteLoadDestId, DestOwner = RemoteLoadOtherId, DestPin = 99,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Target prim ownership does not match.") },
            },
            new RemoteLoadCase
            {
                // No loader item at all: the self check's place before the scan
                // is the fact, and a port that scanned first would say
                // "Could not find script loader" where the pin shouts this.
                Name = "self", Target = Source.ToString(), NoLoaderItem = true,
                Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Target prim cannot be the source prim.") },
            },
            new RemoteLoadCase
            {
                Name = "noscript", DestUuid = RemoteLoadDestId, DestPin = 99, LoaderNotecard = true,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (0, "Could not find script loader") },
            },
            new RemoteLoadCase
            {
                Name = "nomodify", DestUuid = RemoteLoadDestId, DestPin = 99, DestModify = false,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Destination lacks Modify permission.") },
            },
            new RemoteLoadCase
            {
                Name = "nopin", DestUuid = RemoteLoadDestId, DestPin = 0,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Script update denied - PIN not set.") },
            },
            new RemoteLoadCase
            {
                Name = "mismatch", DestUuid = RemoteLoadDestId, DestPin = 1234,
                Target = dest, Pin = 99, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[] { (DebugChannel, err + "Script update denied - PIN mismatch.") },
            },
            new RemoteLoadCase
            {
                // The running flag off: the copy lands stopped, the engine
                // loads it held (no state_entry, GeneralEnable false) and the
                // start parameter is the distinctive 31337.
                Name = "stopped", DestUuid = RemoteLoadDestId, DestPin = 99,
                Target = dest, Pin = 99, Running = 0, Start = 31337,
                ExpectCopy = true, ExpectRunning = false, ExpectStart = 31337,
                ExpectSaid = Array.Empty<(int, string)>(),
            },
            new RemoteLoadCase
            {
                // The deprecated call: a fully passing destination beside it,
                // and nothing may land — the body parses nothing and loads
                // nothing (10520-10524).
                Name = "deprecated", DestUuid = RemoteLoadDestId, DestPin = 99, Deprecated = true,
                Target = dest, Running = 1, Start = 424242,
                ExpectSaid = new (int, string)[]
                {
                    (DebugChannel, "Script error: llRemoteLoadScript: Command deprecated"
                        + " - Use llRemoteLoadScriptPin instead"),
                },
            },
            new RemoteLoadCase
            {
                // The setter round trip: the setter script lands the pin on
                // the destination part, and the caller's load is gated by it.
                Name = "setpin", DestUuid = RemoteLoadDestId, DestPin = 0, SetPin = RemoteLoadSetPinValue,
                Target = dest, Pin = RemoteLoadSetPinValue, Running = 1, Start = 424242,
                ExpectCopy = true, ExpectRunning = true, ExpectStart = 424242,
                ExpectSaid = new (int, string)[] { (0, "copied") },
            },
        };
        foreach (RemoteLoadCase c in cases)
        {
            c.Call = RemoteLoadCallLine(c);
            c.Source = RemoteLoadCaller(c.Call);
        }
        return cases;
    }

    /// <summary>
    /// The call's statement: the pin form's five arguments over the Phlox
    /// table's declaration (Defaults.cs 1784-1790 at Pin10) or the deprecated
    /// call's four (6937-6943). The target rides as the script writes it —
    /// dashed, compact or not a key — because the pin's parse reads the text
    /// (2988) and the recording's args line carries the same text.
    /// </summary>
    private static string RemoteLoadCallLine(RemoteLoadCase c) => c.Deprecated
        ? $"llRemoteLoadScript(\"{c.Target}\", \"{c.ItemName}\", {c.Running}, {c.Start})"
        : $"llRemoteLoadScriptPin(\"{c.Target}\", \"{c.ItemName}\", {c.Pin}, {c.Running}, {c.Start})";

    /// <summary>
    /// The caller template: the scale guard sends the copy to the "copied"
    /// say and the caller to the call. No statement follows the call, so the
    /// call's own ScriptSleep(3000) is the last sleep the handler leaves and
    /// the wake the tool reads is the call's (LSLSystemAPI.cs 241-250
    /// overwrites).
    ///
    /// The first line is the pin's own engine first-line rule
    /// (PhloxEngineHeader: the name before the colon, whose language must be
    /// lsl or slua). It names Phlox for the copy: the harness scene resolves
    /// no engine of its own — Scene reads DefaultScriptEngine from a config
    /// SetupScene never hands it, so the name is empty,
    /// ResolveScriptEngine("") answers nothing, and PhloxEngine.OnRezScript
    /// disowns a load whose first line names no engine. The production ini
    /// sets DefaultScriptEngine, where the copy resolves Phlox without the
    /// header; the pin's own rig never notices the gap because it asserts the
    /// copy's placement alone, which precedes the rez.
    /// </summary>
    private static string RemoteLoadCaller(string call) =>
        "//Phlox:lsl\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        if (llGetScale() == <2.0, 0.5, 1.25>)\n        {\n            llSay(0, \"copied\");\n        }\n"
        + "        else\n        {\n            " + call + ";\n        }\n    }\n}\n";

    /// <summary>The setpin section's setter script: the pin write on the part that runs it (2961-2964).</summary>
    private static string RemoteLoadSetPinScript() =>
        "default\n{\n    state_entry()\n    {\n        llSetRemoteScriptAccessPin(" + RemoteLoadSetPinValue + ");\n    }\n}\n";

    /// <summary>
    /// The file's sources in run order: every section's caller, and the
    /// setpin section's setter after it.
    /// </summary>
    private static List<(string Name, string Source)> RemoteLoadSources()
    {
        var list = new List<(string, string)>();
        foreach (RemoteLoadCase c in RemoteLoadCases())
        {
            list.Add((c.Name, c.Source));
            if (c.SetPin != 0) list.Add((c.Name + "-set", RemoteLoadSetPinScript()));
        }
        return list;
    }

    /// <summary>remote-load.lsl: the fifteen sources, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string RemoteLoadLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in RemoteLoadSources())
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// Q452's recording. The engine clock is the pin's test seam
    /// (Clock.SetSourceForTesting), frozen for the whole run as the sleeps run
    /// freezes it, so every sleep the calls leave reads back exact. Every
    /// section asserts the behavior it names before it records what the engine
    /// left: the wake and the state the call left the caller in, the section's
    /// exact chat lines, and — the copy sections — every field the pin's copy
    /// and start carry.
    /// </summary>
    private static string RunRemoteLoad(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            var bodies = new List<string>();
            foreach (RemoteLoadCase c in RemoteLoadCases())
                bodies.Add(RemoteLoadRunSection(c, yengine));
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            foreach (var (name, source) in RemoteLoadSources())
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (string body in bodies) sb.Append(body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>One section's run: the scene, the caller, the pump, the strict counts and the facts.</summary>
    private static string RemoteLoadRunSection(RemoteLoadCase c, bool yengine)
    {
        using var h = RemoteLoadHarness(yengine);
        Require(h.Engine.Name == "InWorldz.Phlox", "the remote-load run engine is " + h.Engine.Name);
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

        // The setpin section: the setter script lands its pin on the
        // destination part first, and the pump waits for the write.
        int setpinRead = -1;
        if (c.SetPin != 0)
        {
            Require(dest != null, $"the {c.Name} section builds its destination part");
            SceneObjectPart setter = dest!;
            UUID setterItem = h.RezScriptInto(setter, RemoteLoadSetPinScript());
            Require(h.PumpUntil(() => setter.ScriptAccessPin == c.SetPin, Cap),
                $"the {c.Name} section's setter never landed: " + h.Diagnose(setterItem));
            setpinRead = setter.ScriptAccessPin;
        }

        // The caller: its state_entry runs the call, and the call's own
        // ScriptSleep(3000) is the last sleep the handler leaves.
        UUID caller = h.RezScriptInto(src, c.Source);
        Require(h.PumpUntil(() => h.RunStateOf(caller) == "Sleeping", Cap),
            $"the {c.Name} section's caller never slept: " + h.Diagnose(caller) + DiagnoseLoader(h.Loader, caller));
        (string wake, string state) = RemoteLoadSleepRead(h, caller);
        Require(wake == "3000" && state == "Sleeping",
            $"the {c.Name} section's call slept {wake} ms in state {state}, not 3000 ms in Sleeping");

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
        if (!c.ExpectCopy && dest != null)
            Require(dest.Inventory.GetInventoryItem(c.ItemName) == null,
                $"the {c.Name} section landed a copy it must not");

        // The recording's lines.
        var sb = new StringBuilder();
        Line(sb, "section " + c.Name);
        Line(sb, "engine " + h.Engine.Name);
        if (c.Deprecated)
            Line(sb, "args " + RemoteLoadTextHex(c.Target) + " " + RemoteLoadTextHex(c.ItemName)
                + " " + c.Running + " " + c.Start);
        else
            Line(sb, "args " + RemoteLoadTextHex(c.Target) + " " + RemoteLoadTextHex(c.ItemName)
                + " " + c.Pin + " " + c.Running + " " + c.Start);
        Line(sb, "sleep " + wake);
        Line(sb, "state " + state);
        if (c.SetPin != 0)
        {
            Require(setpinRead == c.SetPin && src.ScriptAccessPin == 0,
                $"the {c.Name} section's pin reads are {setpinRead} and {src.ScriptAccessPin}");
            Line(sb, "setpin-part " + setpinRead);
            Line(sb, "setpin-other " + src.ScriptAccessPin);
        }
        foreach ((int channel, string message) in said)
        {
            Require(channel is 0 or DebugChannel, "the " + c.Name + " section said on channel " + channel);
            Line(sb, (channel == 0 ? "said 0 " : "error ") + RemoteLoadTextHex(message));
        }

        // The copy's facts, every field the pin's copy and start carry, each
        // mapping required against the parts and the source item the run built.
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

    // ── The section's parts ───────────────────────────────────────────────────

    /// <summary>
    /// A harness for the remote-load sections: the chat module that records
    /// every llSay and shout (the shape the scale and remote-data sections
    /// run) and the engine's shipped anti-abuse defaults, whose ChatThrottle
    /// the call's own ScriptSleep(3000) subsumes on every path.
    /// </summary>
    private static SchedulerHarness RemoteLoadHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>One part of a section's scene (the remote-data sections' shape).</summary>
    private static SceneObjectPart RemoteLoadPart(SchedulerHarness h, UUID uuid, UUID owner,
        Vector3 scale, string name, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
                       Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Scale = scale,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    /// <summary>
    /// The sleep a call left on the frozen clock: the milliseconds from now to
    /// the script's NextWakeup and its run state (the sleeps set's reading).
    /// ScriptSleep overwrites NextWakeup with Clock.Now + ms (LSLSystemAPI.cs
    /// 241-250), so the wake is the call's own 3000 and not the 15 ms a
    /// throttled say or a ScriptShoutError leaves under it.
    /// </summary>
    private static (string Wake, string State) RemoteLoadSleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item)!;
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture), state);
    }

    /// <summary>
    /// The pin's fresh-key shape for the copy's item id (Scene.Inventory.cs
    /// 2805, UUID.Random): the dashed text, and the version and variant
    /// nibbles a version-4 key carries.
    /// </summary>
    private static bool RemoteLoadIsUuidV4(UUID id)
    {
        string s = id.ToString();
        if (s.Length != 36) return false;
        for (int i = 0; i < s.Length; i++)
        {
            if (i is 8 or 13 or 18 or 23)
            {
                if (s[i] != '-') return false;
            }
            else if (!Uri.IsHexDigit(s[i]))
            {
                return false;
            }
        }
        return s[14] == '4' && (s[19] == '8' || s[19] == '9' || s[19] == 'a' || s[19] == 'b');
    }

    /// <summary>A recording text as hex, the null text as the empty one.</summary>
    private static string RemoteLoadTextHex(string? text) => Hex(Encoding.UTF8.GetBytes(text ?? ""));
}
