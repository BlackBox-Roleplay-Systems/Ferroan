// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// teleport-throttle.txt: Q482d's recording of the `ll` teleport throttle (row
// P4.G9.8d), the per-script token bucket the pin stands in front of its three
// `ll` teleport functions. Three sections, one script each, every script under
// its own asset and item id because the loader's bytecode cache is a file keyed
// on the asset id (`README.md`'s set rule).
//
// The clock is NOT frozen here, and that is the one thing this set does
// differently from `teleports` and `sleeps`. The bucket reads
// `Environment.TickCount64` (`LSLSystemAPI.cs` 4392 at Pin10), not
// `InWorldz.Phlox.Util.Clock.Now`, and `Clock.Now`'s own default source is
// `(UInt64)Environment.TickCount64` (`Util/Clock.cs`), so the two are the same
// reading only while nothing replaces the source. Freezing the engine clock
// would stop the `llSleep` the legs are paced by and leave the bucket running
// on the wall clock behind it, which is the divergence the row exists to
// remove rather than record. The legs are therefore paced by real sleeps, and
// a stall only ever makes a sleep longer, so every boundary a line must land
// *past* is safe by construction and the tight side is every boundary it must
// land *inside*: the burst's five calls inside one 1,400 ms refill period, and
// the two legs 3 s and 6 s into a 10 s lockout, with 1.4 s and 4 s of margin.
//
// `throttle.lsl` is the bucket's whole story on one script and one bucket: four
// calls answered and the fifth refused, arming the lockout; two calls inside it,
// 3 s and 6 s in, refused at the lockout's own test, which the pin runs before
// its refill so those two move neither the tokens nor the reading; a leg 4.1 s
// past the arming that answers four of five. Of those two refusals the leg
// witnesses that neither pushed the lockout out — this leg would then have been
// refused outright — and that by then the bucket held its whole burst again. It
// does not witness the order of the pin's two checks, nor how far the refill
// reading had moved: one that refilled before testing the lockout moves the
// reading to the 6 s call and answers the same four, the tokens having capped
// at the burst by then, and the 10 s lockout outlasts the burst's whole refill
// of four periods, so no count of answered teleports from this script
// separates them. And one call 11 s later, past the second lockout, answered.
// Nine teleports and four shouts.
// `landmark-missing.lsl` is the other half of the row's question about a
// refused teleport: five calls whose landmark the inventory does not hold, each
// answered by the pin with its own "Could not find landmark" shout and no token
// spent, and then the burst still full. `shared.lsl` is the bucket's owner: four
// calls through `llTeleportAgent` and a fifth through
// `llTeleportAgentGlobalCoords`, refused, which says the bucket belongs to the
// script and is shared by the functions rather than kept per function or per
// prim.
//
// The script says one line, `done`, on channel 0 once, after the section's last
// call, so the only lines `SaidOn` holds beside it are the pin's own shouts on
// the debug channel: `said <channel> <hex>`. Every call the script makes leaves
// exactly one recorded line — a `tp` when the bucket answered it, a shout when
// it did not — so the two counts add up to the number of calls the script text
// carries, and a call the engine never made is short of that sum instead of
// silent. The script says nothing after each call on purpose: a say puts the
// script to sleep for the chat throttle's 15 ms, and the gap between two calls
// is exactly what the bucket's 1,400 ms refill period measures, so the calls of
// a leg run back to back and the margin over that period stays the pin's own.
//
// The row's shout question — the owner's inbox or the region — is answered by
// two streams the owner's own client raises, not by an absence: `chat-to-avatar`
// lines are the region chats that reached the resident, and `im` lines are the
// instant messages that reached the owner's inbox. The pin's `ShoutError` speaks
// a region chat through `Scene.SimChat`, and the chat module hands object chat
// on the debug channel to the object's owner and to nobody else (`ChatModule.cs`
// 281-291 and 300-301 at Pin10), so the shout lands in the first stream on the
// debug channel and the second stays empty. The `done` say is the positive
// control that the first stream is live at all: an empty inbox beside a chat
// stream that carries something is a fact, and two empty streams are not.
//
// The counts each section must hold are asserted at record time, as the
// controls set asserts its own, so a run that did not behave the way the row
// says fails here rather than committing a recording of it.
//
// `teleport-throttle.sha256` covers the recording alone.

using System.Collections.Concurrent;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    /// <summary>Q482d's recording set: the per-script `ll` teleport bucket.</summary>
    private sealed class TeleportThrottleSet : RecordingSet
    {
        public override string Name => "teleport-throttle";

        public override string Record(string revision, bool yengine) => TtRun(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            TtSections.Select(c => ($"teleport-throttle-{c.Slug}.lsl", TtScript(c))).ToArray();
    }

    // ── The row's fixed ids and geometry ────────────────────────────────────

    /// <summary>
    /// The avatar every section teleports, who is also the part's owner:
    /// `SlTeleportTarget` admits only the owner (`LSLSystemAPI.cs` 4436-4439 at
    /// Pin10), so one avatar answers both. The group and the scope are the
    /// harness's, named so the recording's lines carry them.
    /// </summary>
    private static readonly UUID TtOwner = new("00000000-0000-0000-0000-0000482d0001");
    private static readonly UUID TtGroup = new("00000000-0000-0000-0000-0000482d0002");
    private static readonly UUID TtScope = new("00000000-0000-0000-0000-0000482d0003");

    /// <summary>
    /// The asset and item id blocks, one pair per section, distinct from every
    /// other set's so no section starts another section's compiled script.
    /// </summary>
    private const ulong TtAssetBase = 0x482d_0100;
    private const ulong TtItemBase = 0x482d_0200;

    /// <summary>
    /// The region loc and size the rig sets, in map tiles, as `teleports` does,
    /// so the handle a `tp` line carries is the region's own and not the
    /// harness's default.
    /// </summary>
    private const uint TtRegionLocX = 1024;
    private const uint TtRegionLocY = 2048;
    private const uint TtRegionSize = 256;

    /// <summary>The position and look every call passes, and the seat pose.</summary>
    private static readonly Vector3 TtAt = new(30f, 40f, 25f);
    private static readonly Vector3 TtLook = new(1f, 0f, 0f);
    private static readonly Vector3 TtSeatAt = new(128f, 128f, 25f);

    /// <summary>
    /// The global coordinates `llTeleportAgentGlobalCoords` is handed. The
    /// bucket refuses that call before the pin's handle arithmetic reads them,
    /// so they are only ever recorded as the text the script carries.
    /// </summary>
    private static readonly Vector3 TtGlobal = new(262144f, 524288f, 0f);

    /// <summary>The landmark name the inventory does not hold.</summary>
    private const string TtMissing = "NoSuchLandmark";

    /// <summary>
    /// The sentences the pin shouts on the debug channel, verbatim: the
    /// throttle's at 4606 and 4633 — `llTeleportAgent` at both, since both are
    /// that function — at 4642 for `llTeleportAgentGlobalCoords`, and the
    /// missing landmark's at 4630. `ShoutError` prefixes `Script error: ` and
    /// caps the text at 1,024 UTF-8 bytes, which none of the three comes near.
    /// </summary>
    private static readonly string TtShoutThrottledAgent
        = "llTeleportAgent: Too many teleports; throttled for 10 seconds.";
    private static readonly string TtShoutThrottledGlobal
        = "llTeleportAgentGlobalCoords: Too many teleports; throttled for 10 seconds.";
    private static readonly string TtShoutMissingLandmark
        = "llTeleportAgent: Could not find landmark '" + TtMissing + "' in the object's inventory.";

    /// <summary>`PERMISSION_TELEPORT`, `SlConst.cs` 219 at Pin10.</summary>
    private const int TtPermissionTeleport = 4096;

    /// <summary>
    /// `DEBUG_CHANNEL`, `SlConst.cs` 77 at Pin10 — the channel `ShoutError` speaks
    /// on. Named rather than written as a literal so the filter below tells the
    /// pin's shout apart from the script's own `done` by the channel the pin uses,
    /// not by the absence of one.
    /// </summary>
    private const int TtDebugChannel = 2147483647;

    /// <summary>The position and look as the LSL literals the scripts carry.</summary>
    private static readonly string TtAtLsl = TtLsl(TtAt);
    private static readonly string TtLookLsl = TtLsl(TtLook);
    private static readonly string TtGlobalLsl = TtLsl(TtGlobal);

    /// <summary>How long one section waits for its script's `done` say.</summary>
    private static readonly TimeSpan TtCap = TimeSpan.FromSeconds(120);

    /// <summary>One vector as the LSL literal its script carries.</summary>
    private static string TtLsl(Vector3 v)
        => "<" + TtNum(v.X) + ", " + TtNum(v.Y) + ", " + TtNum(v.Z) + ">";

    /// <summary>One component, invariant so the fixture's text does not move with the build machine's culture.</summary>
    private static string TtNum(float f) => f.ToString("0.0##", CultureInfo.InvariantCulture);

    /// <summary>One millisecond count as the seconds an `llSleep` takes.</summary>
    private static string TtSecs(double ms)
        => (ms / 1000.0).ToString("0.0", CultureInfo.InvariantCulture);

    // ── The sections ────────────────────────────────────────────────────────

    /// <summary>Which of the pin's three throttled functions a call names.</summary>
    private enum TtFn
    {
        /// <summary>`llTeleportAgent` with an empty landmark argument.</summary>
        Agent,
        /// <summary>`llTeleportAgent` with a landmark the inventory does not hold.</summary>
        MissingLandmark,
        /// <summary>`llTeleportAgentGlobalCoords`.</summary>
        GlobalCoords,
    }

    /// <summary>
    /// One leg: the calls it makes and the real-time sleep it waits out before
    /// them. The sleep is recorded beside the leg's name and the script is built
    /// from the same number, so the fixture's text and the recording's line
    /// cannot drift apart, and the replay injects it as the clock reading.
    /// </summary>
    private sealed record TtLeg(string Name, double SleepBeforeMs, TtFn[] Calls);

    /// <summary>
    /// One section: its file stem, its legs, and what it must record — the
    /// teleports the bucket answered and the shouts it refused with, in the
    /// order the script makes the calls. The last two are the row's story written
    /// down beside the legs that tell it, and the run asserts the engine against
    /// them rather than recording whatever it saw.
    /// </summary>
    private sealed record TtSection(string Slug, TtLeg[] Legs, int Answered, string[] Shouts);

    /// <summary>
    /// The three sections, in the order the recording runs them. Each leg's
    /// sleep is what the *previous* leg left the bucket to wait out, so the
    /// first leg of every section sleeps nothing, and a leg boundary is always a
    /// real sleep: two groups of calls with nothing between them are one leg,
    /// because the script text carries an `llSleep` per boundary and the run holds
    /// the two against each other leg for leg.
    /// </summary>
    private static readonly TtSection[] TtSections =
    {
        // The row's whole story in thirteen calls. The burst answers four and
        // refuses the fifth, which arms the 10 s lockout; the two legs inside
        // it are refused at the lockout's own test, which the pin runs before
        // its refill, so those two move neither the tokens nor the reading, and
        // the leg past it answers four of five. Of those two refusals the leg
        // witnesses that neither pushed the lockout out, this leg having then
        // been refused outright, and that by then the bucket held its whole
        // burst again. It does not witness the order of the pin's two checks,
        // nor how far the refill reading had moved: one that refilled before
        // testing the lockout moves the reading to the 6 s call and answers the
        // same four, the tokens having capped at the burst by then, and the
        // 10 s lockout outlasts the burst's whole refill of four periods, so no
        // count of answered teleports from this script separates them. Eleven
        // seconds more put the last call past the second lockout, where one is
        // answered. Nine teleports and four shouts.
        new TtSection("throttle", new TtLeg[]
        {
            // Four answered, the fifth refused and the lockout armed to 10 s out.
            new TtLeg("burst", 0, new[]
            {
                TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent,
            }),
            // Inside the lockout, 3 s in: refused, and it must not be answered
            // as the bucket simply being empty again.
            new TtLeg("inside", 3_000, new[] { TtFn.Agent }),
            // Inside it still, 6 s in, which the call above did not push out.
            new TtLeg("inside-late", 3_000, new[] { TtFn.Agent }),
            // Past the lockout by 100 ms. The refill from the burst's own reading
            // is seven periods, so the bucket is at its burst and four are
            // answered. The two calls above did not move it, because the pin
            // tests the lockout before it refills; one that refilled first would
            // have moved it to the 6 s call, capped the tokens at the burst by
            // then, and answered the same four here.
            new TtLeg("expired", 4_100, new[]
            {
                TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent,
            }),
            // And past the second lockout the thirteenth call is answered.
            new TtLeg("expired-again", 11_000, new[] { TtFn.Agent }),
        }, 9, new[]
        {
            TtShoutThrottledAgent, TtShoutThrottledAgent, TtShoutThrottledAgent,
            TtShoutThrottledAgent,
        }),
        // Ten calls and no sleep between them, so one leg. The first five ask for
        // a landmark the inventory does not hold: the pin answers each with its own
        // shout and never reaches the bucket, so the burst is still full behind
        // them and the five spent nothing. The next five then answer four and
        // refuse the fifth. Four teleports and six shouts, five of them the
        // landmark's.
        new TtSection("landmark-missing", new TtLeg[]
        {
            new TtLeg("calls", 0, new[]
            {
                TtFn.MissingLandmark, TtFn.MissingLandmark, TtFn.MissingLandmark,
                TtFn.MissingLandmark, TtFn.MissingLandmark,
                TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent,
            }),
        }, 4, new[]
        {
            TtShoutMissingLandmark, TtShoutMissingLandmark, TtShoutMissingLandmark,
            TtShoutMissingLandmark, TtShoutMissingLandmark, TtShoutThrottledAgent,
        }),
        // One leg of five calls and no sleep between them. Four through
        // `llTeleportAgent` empty the bucket, and the fifth through
        // `llTeleportAgentGlobalCoords` is refused by the same bucket: one bucket
        // per script, shared by the functions rather than kept per function or
        // per prim. Four teleports and one shout, and that shout is the
        // GlobalCoords form's own.
        new TtSection("shared", new TtLeg[]
        {
            new TtLeg("calls", 0, new[]
            {
                TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.Agent, TtFn.GlobalCoords,
            }),
        }, 4, new[] { TtShoutThrottledGlobal }),
    };

    /// <summary>
    /// How many calls one section's script makes: the legs' calls added up. The
    /// run holds it against the two counts the section records, so a call that
    /// left neither a teleport nor a shout is short of the sum.
    /// </summary>
    private static int TtCallCount(TtSection section)
        => section.Legs.Sum(leg => leg.Calls.Length);

    /// <summary>One call as the LSL statement its script carries.</summary>
    private static string TtStatement(TtFn fn) => fn switch
    {
        TtFn.Agent => $"llTeleportAgent(\"{TtOwner}\", \"\", {TtAtLsl}, {TtLookLsl});",
        TtFn.MissingLandmark
            => $"llTeleportAgent(\"{TtOwner}\", \"{TtMissing}\", {TtAtLsl}, {TtLookLsl});",
        TtFn.GlobalCoords
            => $"llTeleportAgentGlobalCoords(\"{TtOwner}\", {TtGlobalLsl}, {TtAtLsl}, {TtLookLsl});",
        _ => throw new InvalidOperationException("an unhandled throttled call: " + fn),
    };

    /// <summary>
    /// One section's script: every leg's calls in order and the sleep before each
    /// leg that waits one out, then the one line the script says at the end. It
    /// says nothing between the calls, for the reason the header gives: a say
    /// costs the chat throttle's 15 ms, and the gap between two calls is what the
    /// bucket's refill period measures.
    /// </summary>
    private static string TtScript(TtSection section)
    {
        var sb = new StringBuilder();
        sb.Append("default {\n");
        sb.Append("    state_entry() {\n");
        foreach (TtLeg leg in section.Legs)
        {
            if (leg.SleepBeforeMs > 0)
            {
                // `TtSecs` writes one decimal place, so a sleep that is not a
                // whole hundred milliseconds would be written shorter than the
                // story says and the leg would wait less than it has to.
                Require(leg.SleepBeforeMs % 100 == 0,
                    "the " + section.Slug + " section's " + leg.Name
                        + " leg sleeps " + leg.SleepBeforeMs
                        + " ms, which the script's one decimal cannot carry");
                sb.Append("        llSleep(" + TtSecs(leg.SleepBeforeMs) + ");\n");
            }
            foreach (TtFn fn in leg.Calls)
                sb.Append("        " + TtStatement(fn) + "\n");
        }
        sb.Append("        llSay(0, \"done\");\n");
        sb.Append("    }\n");
        sb.Append("}\n");
        return sb.ToString();
    }

    private static UUID TtAssetFor(int index)
        => new($"00000000-0000-4000-8000-{(TtAssetBase + (ulong)index):x12}");

    private static UUID TtItemFor(int index)
        => new($"00000000-0000-4000-8000-{(TtItemBase + (ulong)index):x12}");

    // ── The run ─────────────────────────────────────────────────────────────

    /// <summary>
    /// The whole recording. Each section is its own harness, as every other set
    /// runs one, and the clock is left alone for the reason the header gives.
    /// </summary>
    private static string TtRun(string revision, bool yengine)
    {
        TtSection[] sections = TtSections;
        // A leg boundary is a real sleep, and the replay holds the script text
        // against the recording leg for leg, so a leg after the first that sleeps
        // nothing would put a `leg` line in the recording with no `llSleep` to
        // match it. Checked before any engine runs, because it costs nothing to
        // say now and two minutes to find out later.
        foreach (TtSection section in sections)
            for (int i = 1; i < section.Legs.Length; i++)
                Require(section.Legs[i].SleepBeforeMs > 0,
                    "the " + section.Slug + " section's leg " + i
                        + " sleeps nothing, so it is part of the leg before it");

        var runs = new (string Engine, string Body)[sections.Length];
        for (int i = 0; i < sections.Length; i++)
            runs[i] = TtSectionRun(sections[i], i, yengine);

        string engine = runs[0].Engine;
        foreach ((string ran, string _) in runs)
            Require(ran == engine, "the teleport-throttle sections ran on different engines");
        Require(engine == "InWorldz.Phlox", "the teleport-throttle run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        for (int i = 0; i < sections.Length; i++)
            Line(sb, "script teleport-throttle-" + sections[i].Slug + ".lsl "
                + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TtScript(sections[i])))));

        foreach ((string _, string body) in runs) sb.Append(body);
        return sb.ToString();
    }

    /// <summary>
    /// One section: a harness carrying the ChatModule that records every
    /// llSay, the region's geometry pinned, the recorder installed before any
    /// call can run, the avatar seated, the script rez'd under its own asset and
    /// item id and then granted, and the reads taken after the script says `done`.
    /// </summary>
    private static (string Engine, string Body) TtSectionRun(
        TtSection section, int index, bool yengine)
    {
        var h = TtHarness(yengine);
        try
        {
            h.Scene.RegionInfo.RegionLocX = TtRegionLocX;
            h.Scene.RegionInfo.RegionLocY = TtRegionLocY;
            h.Scene.RegionInfo.RegionSizeX = TtRegionSize;
            h.Scene.RegionInfo.RegionSizeY = TtRegionSize;
            h.Scene.RegionInfo.ScopeID = TtScope;

            h.Prim.OwnerID = TtOwner;
            h.Prim.GroupID = TtGroup;
            h.Prim.ParentGroup.UpdateGroupPosition(TtSeatAt);

            TtRecorder recorder = TtRecorder.InstallIn(h.Scene);
            TestClient ownerClient = Viewer(h, TtOwner, TtSeatAt);
            // Two streams the owner's own client raises, subscribed before any
            // call can run. They are what tells the row's shout question apart:
            // a region chat reaches the resident's chat stream, an IM would land
            // in the owner's inbox and in nothing else. Queues rather than lists
            // because the scene hands some chat to a pool thread, and a list two
            // threads append to can lose or duplicate an entry, which would make
            // the recording differ between the generate and the verify run.
            var delivered = new ConcurrentQueue<(byte Type, string From, string Message)>();
            var inbox = new ConcurrentQueue<(string From, string Message)>();
            ownerClient.OnReceivedChatMessage += (message, type, _, fromName, _, _, _, _)
                => delivered.Enqueue((type, fromName, message));
            ownerClient.OnReceivedInstantMessage += im => inbox.Enqueue((im.fromAgentName, im.message));

            UUID item = h.RezScript(TtScript(section), TtAssetFor(index), TtItemFor(index));
            Require(item == TtItemFor(index), "the rez did not answer the section's item id");
            // The grant `SlTeleportTarget` reads, written the way the pin's rig
            // writes it (ApiCallRig.Grant) and after the rez, because the load
            // the rez posted is not run yet (PhloxEngine.cs 826-837) and the
            // first pump is what runs it.
            TaskInventoryItem self = h.Prim.Inventory.GetInventoryItem(item);
            Require(self != null, "the rezzed item is not the part's");
            self.PermsGranter = TtOwner;
            self.PermsMask = TtPermissionTeleport;

            bool settled = TtPump(h, () => h.Said.Contains("done"), TtCap);
            Require(settled, "the " + section.Slug + " section never said done: "
                + h.RunStateOf(item));
            // A fixed window after that say, so a teleport the scene handed to
            // a pool thread lands in the recorder before the reads below.
            h.PumpFor(TimeSpan.FromMilliseconds(500));

            // The section's own story, asserted against what the engine did. Every
            // call leaves one line — a teleport the bucket answered or a shout it
            // refused with — so the two counts have to add up to the calls the
            // script makes, the shouts have to be the pin's own sentences in the
            // order the calls were made, and the owner's inbox has to be empty
            // while the region chat stream carries at least the `done` say. A run
            // that answered the permission gate instead, or refused a call the
            // bucket would have answered, fails here and records nothing.
            string[] shouted = h.SaidOn
                .Where(say => say.Channel == TtDebugChannel)
                .Select(say => say.Message)
                .ToArray();
            Require(h.SaidOn.Count(say => say.Channel != TtDebugChannel) == 1
                    && h.SaidOn.Any(say => say.Channel == 0 && say.Message == "done"),
                "the " + section.Slug + " section's non-debug stream is not the one `done` say");
            Require(recorder.Calls.Count == section.Answered,
                "the " + section.Slug + " section answered " + recorder.Calls.Count
                    + " teleports, not the " + section.Answered);
            Require(shouted.SequenceEqual(section.Shouts.Select(s => "Script error: " + s)),
                "the " + section.Slug + " section shouted [" + string.Join("|", shouted)
                    + "], not the row's ["
                    + string.Join("|", section.Shouts.Select(s => "Script error: " + s)) + "]");
            Require(shouted.Length + recorder.Calls.Count == TtCallCount(section),
                "the " + section.Slug + " section's lines do not account for its calls");
            Require(inbox.Count == 0, "the " + section.Slug + " section left "
                + inbox.Count + " messages in the owner's inbox");
            Require(delivered.Count >= 1, "the owner's chat stream carried nothing, so an empty "
                + "inbox beside it would prove nothing");

            var sb = new StringBuilder();
            Line(sb, "section " + section.Slug);
            Line(sb, "engine " + h.Engine.Name);
            foreach (TtLeg leg in section.Legs)
                Line(sb, "leg " + leg.Name + " " + leg.SleepBeforeMs.ToString(CultureInfo.InvariantCulture));
            OpenSim.Framework.RegionInfo region = h.Scene.RegionInfo;
            Line(sb, "region " + region.RegionName + " " + region.RegionHandle
                + " " + region.WorldLocX + " " + region.WorldLocY
                + " " + region.RegionSizeX + " " + region.RegionSizeY
                + " " + region.ScopeID);
            Line(sb, "part " + h.Prim.OwnerID + " " + h.Prim.GroupID
                + " " + V(h.Prim.ParentGroup.AbsolutePosition));
            Line(sb, "grant " + self.PermsGranter + " " + self.PermsMask);
            ScenePresence owner = h.Scene.GetScenePresence(TtOwner);
            Line(sb, "avatar " + TtOwner + " "
                + (owner is null ? "none" : V(owner.AbsolutePosition)));

            foreach (var (who, handle, pos, look, flags) in recorder.Calls)
                Line(sb, "tp " + who + " " + handle + " " + V(pos) + " " + V(look) + " " + flags);

            // One chronological stream with every channel named: the pin's own
            // shouts on the debug channel, and the script's one `done` on channel
            // 0, in the order they were said.
            Line(sb, "chat " + h.SaidOn.Count);
            foreach ((int channel, string message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));

            Line(sb, "delivered " + delivered.Count);
            foreach ((byte type, string from, string message) in delivered)
                Line(sb, "chat-to-avatar " + type + " " + Hex(Encoding.UTF8.GetBytes(from))
                    + " " + Hex(Encoding.UTF8.GetBytes(message)));

            Line(sb, "inbox " + inbox.Count);
            foreach ((string from, string message) in inbox)
                Line(sb, "im " + Hex(Encoding.UTF8.GetBytes(from))
                    + " " + Hex(Encoding.UTF8.GetBytes(message)));

            Line(sb, "run-state " + h.RunStateOf(item));
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            h.Dispose();
        }
    }

    /// <summary>
    /// A harness for one section: the ChatModule that records every llSay, as
    /// `teleports` and the speed sections use. The `ll` functions are not OSSL,
    /// so no `[OSSL]` line is added.
    /// </summary>
    private static SchedulerHarness TtHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        Require(h.Engine.Name == "InWorldz.Phlox", "the engine is " + h.Engine.Name);
        return h;
    }

    /// <summary>Pump until `done`, or the cap runs out.</summary>
    private static bool TtPump(SchedulerHarness h, Func<bool> done, TimeSpan cap)
    {
        DateTime until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!h.PumpOnceBusy()) Thread.Sleep(1);
        }

        return true;
    }
}

/// <summary>
/// Records every teleport the scene asks the transfer module for and moves
/// nobody, so an answered call leaves a `tp` line and nothing else. It is the
/// shape `teleports` uses and not the pin's own `RecordingTransfer`
/// (`Tests/InWorldz.Phlox.Tests/TeleportPowersTests.cs` 34-64), which is not
/// compiled into this assembly — the project takes four files from the pin's
/// test assembly and not that one. It is a top-level `internal class` and not a
/// member of `Program`, and it is not sealed, because `DispatchProxy.Create`
/// derives a generated type from it and that base has to be unsealed and
/// visible to the assembly the generated type lands in.
/// </summary>
internal class TtRecorder : DispatchProxy
{
    public readonly ConcurrentQueue<(string Agent, ulong Handle, Vector3 Pos, Vector3 LookAt, uint Flags)>
        Calls = new();

    public static TtRecorder InstallIn(Scene scene)
    {
        var proxy = Create<OpenSim.Region.Framework.Interfaces.IEntityTransferModule, TtRecorder>();
        typeof(Scene).GetProperty(nameof(Scene.EntityTransferModule))!.SetValue(scene, proxy);
        return (TtRecorder)(object)proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name
            == nameof(OpenSim.Region.Framework.Interfaces.IEntityTransferModule.Teleport))
        {
            Calls.Enqueue((
                ((ScenePresence)args[0]).UUID.ToString(),
                (ulong)args[1],
                (Vector3)args[2],
                (Vector3)args[3],
                (uint)args[4]));
            return null;
        }

        Type rt = method.ReturnType;
        return rt == typeof(void) || !rt.IsValueType ? null : Activator.CreateInstance(rt);
    }
}