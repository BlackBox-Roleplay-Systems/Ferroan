// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// teleports.txt: Q511's (P4.G14.1) fourteen `os` teleport runs on the pin's
// engine, one section per case, each on its own harness and its own script.
//
// The pin's bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 4515-4590
// (`osTeleportAgent`'s three forms) and 13147-13168 (`osTeleportOwner`'s
// three) at Pin10 `7dbaf74dd6`, and all six end at `World.RequestTeleportLocation`
// (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 5382-5420 and 5430-5451).
// The harness scene holds no entity-transfer module, so on it that method logs
// and returns and nothing is observable; each section installs the pin's own
// recorder instead — `Tests/InWorldz.Phlox.Tests/TeleportPowersTests.cs` 34-64's
// `RecordingTransfer : DispatchProxy`, set on `Scene.EntityTransferModule` by
// reflection — which queues every `Teleport` call and moves nobody. The
// destination each side asks for is therefore the recording's subject: the
// handle, the position, the look and the flags, not a chat line.
//
// Every section reads five things:
//
// - `region`, the scene's own geometry, which the rig pins. The harness builds
//   its `RegionInfo` at region loc (1000, 1000), so the rig moves it to
//   (1024, 2048) and names a scope; `RegionInfo.RegionHandle` is computed from
//   the world location (`RegionInfo.cs` 427-430), so the handle the
//   within-region legs pass on is the one this line carries, and a scene with no
//   world location would answer zero and take the pin's `regionHandle == 0`
//   leg (`Scene.cs` 5411-5417) for the within-region case too.
// - `land` and `estate`, what `OsslLandOwnerAllows` read under the target's
//   position: the harness's land channel answers a "NO LAND" parcel owned by
//   nobody and not group-owned (`TestLandChannel.GetLandObject` returns
//   `GetNoLand()`), and `SceneHelpers` gives the estate a random owner, so on the
//   bare harness the rule refuses every agent who is not the host's owner. The
//   rig names the part's owner as the estate owner — the leg the pin's own rig
//   stands on, `EstateSettings.IsEstateManagerOrOwner` 376-379 — and these two
//   lines carry what the rule read, so a reader can see which leg admitted and a
//   port that read the land instead of the estate answers different text.
// - `part`, the host's owner and group tag and its position, because
//   `OsslAgentTeleportAllowed` reads the owner and `OsslLandOwnerAllows` reads
//   the owner and the group tag (4500-4504, 12607-12617). The part's own UUID is
//   not recorded: the harness builds it with `UUID.Random()`
//   (`SchedulerHarness.cs` 118), so it is not a fact about the pin.
// - `avatar`, every avatar the section seats and its position, and the one it
//   does not seat.
// - `tp`, one line per `IEntityTransferModule.Teleport` call in the order the
//   module received them, and `fail`, one line per `SendTeleportFailed` reason
//   the viewer's `TestClient` recorded (`Tests/OpenSim.Tests.Common/Mock/
//   TestClient.cs` 721-727) — the only teleport field the pin's own mock client
//   records, and the one the unresolved-name leg answers with.
// - `run-state`, `wake` and `status`: the sleep the body left on the frozen
//   engine clock, in milliseconds from now to the script's `NextWakeup`
//   (`Sleeps.cs`'s own read), which is what tells the 500 ms within-region and
//   refusal legs from the 5000 ms far legs, and the kill text where the gate
//   stopped the script.
//
// The fourteen sections are the row's four cases over the six forms: each form
// within the region and to the neighbour — the region-name form's neighbour is
// the name the grid does not resolve, which is the row's third case and the
// pin's own `SendTeleportFailed` sentence — then the gate: the same call under
// the shipped VeryLow ceiling beside the same call under Severe, the master
// switch off, the one body the pin leaves ungated running under both, the
// `TlNone` owner form running under VeryLow, and an avatar the region does not
// hold running nothing.
//
// The engine clock is frozen while each section's wake is read
// (`InWorldz.Phlox.Util.Clock`'s test seam, as `Sleeps.cs` does), so the wake
// reads exactly as the sleep the body left, and then released so the body wakes
// and says its marker — the recording's says are therefore complete on the
// pin's side as they are on Ferroan's, and a killed body never wakes. The far
// legs hand their teleport to `Util.FireAndForget` and the script sleeps 5 s
// beside it, so each section settles on the state the body leaves — Sleeping,
// Killed, or the marker a run that called nothing said — pumps a further half
// second for the pool thread, reads the wake, releases the clock and reads the
// recorder's queue after that; a far leg's `tp` line therefore lands in the same
// section as the script's own pause.
//
// `teleports-*.lsl` are the fourteen scripts, one per section, each behind its
// own asset and item id because the loader's bytecode cache is a file keyed on
// the asset id under a folder every harness of this assembly shares
// (`README.md`'s set rule); `teleports.sha256` covers the recording alone.

using System.Collections.Concurrent;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    /// <summary>Q511's recording set: the six `os` teleport bodies.</summary>
    private sealed class TeleportsSet : RecordingSet
    {
        public override string Name => "teleports";

        public override string Record(string revision, bool yengine) => TpRun(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            TpSections.Select(c => ($"teleports-{c.Slug}.lsl", TpScript(c))).ToArray();
    }

    // ── The row's fixed ids and geometry ────────────────────────────────────

    /// <summary>
    /// The owner, the agent, the stranger and the group, as `Uuid::from_u128`
    /// spells the same numbers the Rust rig uses
    /// (`crates/ferroan-scene/src/frame/tests/teleports.rs`), so a recording line
    /// and a unit test name one avatar.
    /// </summary>
    private static readonly UUID TpOwner = new("00000000-0000-0000-0000-000005110002");
    private static readonly UUID TpAgent = new("00000000-0000-0000-0000-000005110003");
    private static readonly UUID TpStranger = new("00000000-0000-0000-0000-000005110004");
    private static readonly UUID TpGroup = new("00000000-0000-0000-0000-000005110008");
    private static readonly UUID TpScope = new("00000000-0000-0000-0000-00000511000a");

    /// <summary>
    /// The asset and item id blocks, one pair per section: the loader's bytecode
    /// cache is a file keyed on the asset id, so a section that rez'd on an
    /// earlier section's key would start the earlier section's compiled script.
    /// </summary>
    private const ulong TpAssetBase = 0x511_0010;
    private const ulong TpItemBase = 0x511_0100;

    /// <summary>
    /// The region loc the rig sets, in map tiles. `RegionInfo.RegionLocX`'s
    /// setter scales by `Constants.RegionSize`, so the world location is
    /// (262144, 524288) metres and the handle is those two packed — the corner
    /// the Rust rig installs, so a position form's cell arithmetic reads the same
    /// numbers on both sides.
    /// </summary>
    private const uint TpRegionLocX = 1024;
    private const uint TpRegionLocY = 2048;

    /// <summary>The region size the rig leaves, as the pin's default 256.</summary>
    private const uint TpRegionSize = 256;

    /// <summary>
    /// The position a position form asks for inside the region, the one outside
    /// it, and the look every form passes. The outside one is 300 m, so the
    /// pin's four lines read it as cell (1025, 2048) with a 44 m remainder.
    /// Each is carried as the vector and as the LSL text the script is built
    /// from, one source for both, so the fixture's script text and the
    /// recording's `call` line cannot drift apart.
    /// </summary>
    private static readonly Vector3 TpInsideAt = new(30f, 40f, 25f);
    private static readonly Vector3 TpOutsideAt = new(300f, 40f, 25f);
    private static readonly Vector3 TpLookAt = new(1f, 0f, 0f);

    /// <summary>The pose the host and every seated avatar take.</summary>
    private static readonly Vector3 TpSeatAt = new(128f, 128f, 25f);

    private static readonly string TpInside = TpLsl(TpInsideAt);
    private static readonly string TpOutside = TpLsl(TpOutsideAt);
    private static readonly string TpLook = TpLsl(TpLookAt);

    /// <summary>One vector as the LSL literal its script carries.</summary>
    private static string TpLsl(Vector3 v)
        => "<" + TpNum(v.X) + ", " + TpNum(v.Y) + ", " + TpNum(v.Z) + ">";

    /// <summary>
    /// One component, invariant so the fixture's text does not move with the
    /// build machine's culture. `0.0##` keeps the trailing zero a vector
    /// literal reads as written.
    /// </summary>
    private static string TpNum(float f) => f.ToString("0.0##", CultureInfo.InvariantCulture);

    /// <summary>The grid coordinates the grid forms pass: region units, not metres.</summary>
    private const string TpGridX = "1000";
    private const string TpGridY = "1000";

    /// <summary>
    /// A region name the harness's grid service does not know. The pin's
    /// `NullRegionData`-backed connector resolves no name, so the leg answers the
    /// pin's own sentence and no teleport.
    /// </summary>
    private const string TpForeign = "NoSuchRegion";

    /// <summary>
    /// The three stances the sections run under: the shipped ceiling (no
    /// `[OSSL]` key at all, so `OSFunctionThreatLevel` reads its own default
    /// VeryLow), Severe, which the two `osTeleportAgent` forms need, and the
    /// master switch off.
    /// </summary>
    private static readonly string[] TpShipped = Array.Empty<string>();
    private static readonly string[] TpSevere = new[] { "OSFunctionThreatLevel = Severe" };
    private static readonly string[] TpDisabled = new[] { "AllowOSFunctions = false" };

    /// <summary>How long one section waits for the state its body leaves.</summary>
    private static readonly TimeSpan TpCap = TimeSpan.FromSeconds(60);

    /// <summary>
    /// One section: its file stem, its stance, the estate owner the land rule
    /// reads, the two destination vectors its script passes and the call it
    /// runs.
    /// </summary>
    private sealed record TpSection(
        string Slug, string[] Stance, UUID Estate, Vector3 Pos, Vector3 Look, string Call);

    /// <summary>
    /// The sixteen sections, in the order the recording runs them. The first
    /// five are `osTeleportAgent`'s three forms — the region name twice, the
    /// position twice and the grid once — the next five are `osTeleportOwner`'s
    /// three, then four are the gate, then two separate the owner leg of
    /// `OsslAgentTeleportAllowed` from the land rule, and the last is an
    /// avatar the region does not hold.
    /// </summary>
    private static readonly TpSection[] TpSections =
    {
        new("agent-region-here", TpSevere, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", \"\", {TpInside}, {TpLook});"),
        new("agent-region-neighbour", TpSevere, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", \"{TpForeign}\", {TpInside}, {TpLook});"),
        new("agent-position-here", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", {TpInside}, {TpLook});"),
        new("agent-position-neighbour", TpShipped, TpOwner, TpOutsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", {TpOutside}, {TpLook});"),
        new("agent-grid-neighbour", TpSevere, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", {TpGridX}, {TpGridY}, {TpInside}, {TpLook});"),
        new("owner-region-here", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportOwner(\"\", {TpInside}, {TpLook});"),
        new("owner-region-neighbour", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportOwner(\"{TpForeign}\", {TpInside}, {TpLook});"),
        new("owner-position-here", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportOwner({TpInside}, {TpLook});"),
        new("owner-position-neighbour", TpShipped, TpOwner, TpOutsideAt, TpLookAt,
            $"osTeleportOwner({TpOutside}, {TpLook});"),
        new("owner-grid-neighbour", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportOwner({TpGridX}, {TpGridY}, {TpInside}, {TpLook});"),
        // The same call as the first section under the shipped ceiling: the
        // Severe form stops and the script never says its marker.
        new("gate-severe-refused", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", \"\", {TpInside}, {TpLook});"),
        // The master switch off: the switch's own text stops it.
        new("gate-disabled", TpDisabled, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", \"\", {TpInside}, {TpLook});"),
        // The `TlNone` owner form is at the shipped ceiling and runs, beside the
        // ungated position form's two sections above.
        new("gate-owner-under-verylow", TpShipped, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportOwner(\"\", {TpInside}, {TpLook});"),
        // The two land sections. The harness's land channel answers a "NO LAND"
        // parcel owned by nobody and not group-owned, so the land rule's only
        // live leg on it is the estate's, and the estate's is the host's owner:
        // with `EstateOwner` at `TpOwner` every agent is admitted and the rule
        // never refuses. Putting a stranger on the estate leaves the parcel
        // refused for an agent who is neither the host's owner nor the estate's,
        // and the pair below is what tells the owner leg apart from the land
        // rule -- the first section's target is the host's owner and goes
        // through on that leg alone, the second's is not and stops at the 500 ms
        // refusal with no teleport. Both run under Severe, because the
        // region-name form of `osTeleportAgent` carries the ceiling and a
        // section under VeryLow would record the gate's stop instead of the
        // rule's.
        new("land-owner-leg", TpSevere, TpStranger, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpOwner}\", \"\", {TpInside}, {TpLook});"),
        new("land-rule-refused", TpSevere, TpStranger, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpAgent}\", \"\", {TpInside}, {TpLook});"),
        // An avatar the region does not hold: `OsslTeleportTarget` answers null
        // and the body returns with nothing run and nothing slept.
        new("target-unseated", TpSevere, TpOwner, TpInsideAt, TpLookAt,
            $"osTeleportAgent(\"{TpStranger}\", \"\", {TpInside}, {TpLook});"),
    };

    /// <summary>One section's script: the call, then the marker a finished run says.</summary>
    private static string TpScript(TpSection section) => ""
        + "default {\n"
        + "    state_entry() {\n"
        + "        " + section.Call + "\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "}\n";

    // ── The run ─────────────────────────────────────────────────────────────

    /// <summary>
    /// The whole recording. The clock is frozen for every section and restored in
    /// the `finally`, as `Sleeps.cs` does: the far legs sleep 5 s beside a
    /// `FireAndForget`, and the wake read is the milliseconds from now to the
    /// script's next wakeup, which is exact only on a frozen clock.
    /// </summary>
    private static string TpRun(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(
            () => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            TpSection[] sections = TpSections;
            var runs = new (string Engine, string Body)[sections.Length];
            for (int i = 0; i < sections.Length; i++)
            {
                // Frozen again per section. The wake read is exact only on a
                // clock that is not moving, and each section's own unfreeze lets
                // its body wake and say its marker before the next one starts.
                frozen = true;
                runs[i] = TpSectionRun(sections[i], i, yengine, () => frozen = false);
            }

            string engine = runs[0].Engine;
            foreach ((string ran, string _) in runs)
                Require(ran == engine, "the teleport sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the teleports run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            for (int i = 0; i < sections.Length; i++)
            {
                Line(sb, "script teleports-" + sections[i].Slug + ".lsl "
                    + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TpScript(sections[i])))));
            }

            foreach ((string _, string body) in runs) sb.Append(body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>
    /// One section: a harness carrying the stance, the scene's geometry pinned,
    /// the recorder installed, the host and the avatar seated, the script rez'd
    /// under its own asset and item id, and the five reads above taken after the
    /// run has settled.
    /// </summary>
    private static (string Engine, string Body) TpSectionRun(
        TpSection section,
        int index,
        bool yengine,
        Action unfreeze)
    {
        var h = TpHarness(yengine, section.Stance);
        try
        {
            // The geometry the rig pins. `RegionInfo.RegionHandle` is computed
            // from the world location, so setting the region loc sets both, and
            // the scope is what the pin's name leg passes to the grid.
            h.Scene.RegionInfo.RegionLocX = TpRegionLocX;
            h.Scene.RegionInfo.RegionLocY = TpRegionLocY;
            h.Scene.RegionInfo.RegionSizeX = TpRegionSize;
            h.Scene.RegionInfo.RegionSizeY = TpRegionSize;
            h.Scene.RegionInfo.ScopeID = TpScope;

            // The host the script runs in: `OsslAgentTeleportAllowed` reads its
            // owner and `OsslLandOwnerAllows` reads its owner and group tag.
            h.Prim.OwnerID = TpOwner;
            h.Prim.GroupID = TpGroup;
            h.Prim.ParentGroup.UpdateGroupPosition(TpSeatAt);

            // The estate leg of `OsslLandOwnerAllows`. The harness's land channel
            // answers a "NO LAND" parcel owned by nobody and not group-owned
            // (`TestLandChannel.GetLandObject` returns `GetNoLand()`), and
            // `SceneHelpers` gives the estate a random owner, so on the bare
            // harness the rule refuses every agent who is not the host's owner
            // and the five `osTeleportAgent` sections would all record the 500 ms
            // refusal. Naming the part's owner as the estate owner is the leg the
            // pin's own rig stands on (`EstateSettings.IsEstateManagerOrOwner`,
            // 376-379: the estate owner or the managers list, which the harness
            // leaves empty), and the `land` and `estate` lines below carry what
            // the rule read. The two land sections put a stranger on the estate
            // instead, which is the only way this channel can refuse.
            h.Scene.RegionInfo.EstateSettings.EstateOwner = section.Estate;

            // The recorder, installed before any call can run.
            TpRecorder recorder = TpRecorder.InstallIn(h.Scene);

            // Both avatars the calls can name. `osTeleportOwner` passes
            // `m_host.OwnerID` as the agent to the corresponding `osTeleportAgent`
            // form — the name and grid forms into the private `OsslTeleportAgent`,
            // the position form into the public `osTeleportAgent`, which carries no
            // `OsslCheck` of its own (`LSLSystemAPI.cs` 13147-13168 and 4544-4546
            // at Pin10) — so the part's owner has to be a presence for those
            // sections to reach the door at all, and the pin sends a refusal to
            // the target's own client. The last section's stranger is not seated,
            // which is the case it records.
            TestClient agentClient = Viewer(h, TpAgent, TpSeatAt);
            TestClient ownerClient = Viewer(h, TpOwner, TpSeatAt);

            UUID item = h.RezScript(TpScript(section), TpAssetFor(index), TpItemFor(index));

            // A killed section never says its marker, a sleeping one says it only
            // after the clock lets it wake, and a section whose body ran nothing
            // says it at once. Settle on whichever of the three the body leaves,
            // with the clock still frozen so the wake read below is exact.
            bool settled = TpPump(
                h,
                () => h.RunStateOf(item) == "Killed"
                    || h.RunStateOf(item) == "Sleeping"
                    || h.Said.Contains("done"),
                TpCap);
            Require(settled, "the " + section.Slug + " section's script never settled: "
                + h.RunStateOf(item));

            string state = h.RunStateOf(item);
            // The wake is read first and on the frozen clock, where it is exact:
            // the milliseconds from now to the script's next wakeup are the sleep
            // the body left, and a body that ran nothing left none.
            string wake = TpWake(h, item, state);
            // The far legs hand their teleport to `Util.FireAndForget` and the
            // script sleeps beside it, so the call lands on a pool thread and not
            // on the pump: settle, then read.
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            // Then the clock runs, so a sleeping body wakes and says its marker
            // and the recording's says are complete on the pin's side as they are
            // on Ferroan's; a killed body never wakes and the pump stops on its
            // state, and a body that ran nothing has already said it. Without
            // this the frozen clock never lets a sleeping body wake and thirteen
            // of the sixteen sections record no `said` line at all.
            unfreeze();
            TpPump(
                h,
                () => h.Said.Contains("done") || h.RunStateOf(item) == "Killed",
                TimeSpan.FromSeconds(20));

            var sb = new StringBuilder();
            Line(sb, "section " + section.Slug);
            Line(sb, "engine " + h.Engine.Name);
            foreach (string stance in section.Stance) Line(sb, "ossl " + stance);

            OpenSim.Framework.RegionInfo region = h.Scene.RegionInfo;
            Line(sb, "region " + region.RegionName + " " + region.RegionHandle
                + " " + region.WorldLocX + " " + region.WorldLocY
                + " " + region.RegionSizeX + " " + region.RegionSizeY
                + " " + region.ScopeID);
            Line(sb, "part " + h.Prim.OwnerID + " " + h.Prim.GroupID
                + " " + V(h.Prim.ParentGroup.AbsolutePosition));
            Line(sb, "call " + V(section.Pos) + " " + V(section.Look));
            var land = h.Scene.LandChannel?.GetLandObject(128f, 128f)?.LandData;
            Line(sb, "land " + (land is null
                ? "none"
                : land.OwnerID + " " + land.GroupID + " "
                    + (land.IsGroupOwned ? "group-owned" : "not-group-owned")));
            Line(sb, "estate " + h.Scene.RegionInfo.EstateSettings.EstateOwner);
            foreach (UUID who in new[] { TpAgent, TpOwner, TpStranger })
            {
                ScenePresence seated = h.Scene.GetScenePresence(who);
                Line(sb, "avatar " + who + " "
                    + (seated is null ? "none" : V(seated.AbsolutePosition)));
            }

            foreach (var (who, handle, pos, look, flags) in recorder.Calls)
            {
                Line(sb, "tp " + who + " " + handle + " " + V(pos) + " " + V(look) + " " + flags);
            }

            // The pin sends a refusal to the target's own client, so each
            // seated client is read in turn and names the avatar it belongs to.
            foreach ((TestClient client, UUID who) in new[]
                     { (agentClient, TpAgent), (ownerClient, TpOwner) })
            {
                foreach (string reason in client.TeleportFailedReasons)
                {
                    Line(sb, "fail " + who + " " + Hex(Encoding.UTF8.GetBytes(reason)));
                }
            }

            foreach ((int channel, string message) in h.SaidOn)
            {
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            }

            Line(sb, "run-state " + state);
            Line(sb, "wake " + wake);
            Line(sb, "status " + h.StatusOf(item));
            Require(
                state == "Killed" || state == "Sleeping" || h.Said.Contains("done"),
                "the " + section.Slug + " section's script neither finished nor slept");
            return (h.Engine.Name, sb.ToString());
        }
        finally
        {
            h.Dispose();
        }
    }

    /// <summary>
    /// A harness for one teleport section: the ChatModule that records every
    /// llSay, as the speed and ossl-info sections', and the section's `[OSSL]`
    /// lines added before the engine reads them. An empty stance adds no key at
    /// all, which is the shipped ceiling.
    /// </summary>
    private static SchedulerHarness TpHarness(bool yengine, string[] stance)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            if (stance.Length > 0)
            {
                cfg.AddConfig("OSSL");
                foreach (string line in stance)
                {
                    int eq = line.IndexOf('=');
                    Require(eq > 0, "a stance line has no key: " + line);
                    cfg.Configs["OSSL"].Set(line[..eq].Trim(), line[(eq + 1)..].Trim());
                }
            }
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        Require(h.Engine.Name == "InWorldz.Phlox", "the engine is " + h.Engine.Name);
        return h;
    }

    /// <summary>Pump until `done`, or the cap runs out.</summary>
    private static bool TpPump(SchedulerHarness h, Func<bool> done, TimeSpan cap)
    {
        DateTime until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!h.PumpOnceBusy()) Thread.Sleep(1);
        }

        return true;
    }

    /// <summary>
    /// The sleep a body left on the frozen clock: the milliseconds from now to
    /// the script's next wakeup, and "none" where the script is not Sleeping —
    /// the killed sections and the null-target section's own reading.
    /// </summary>
    private static string TpWake(SchedulerHarness h, UUID item, string state)
    {
        if (state != "Sleeping") return "none";
        RuntimeState runState = (RuntimeState)h.StateOf(item);
        return (runState.NextWakeup - InWorldz.Phlox.Util.Clock.Now)
            .ToString(CultureInfo.InvariantCulture);
    }

    private static UUID TpAssetFor(int index)
        => new($"00000000-0000-4000-8000-{(TpAssetBase + (ulong)index):x12}");

    private static UUID TpItemFor(int index)
        => new($"00000000-0000-4000-8000-{(TpItemBase + (ulong)index):x12}");
}

/// <summary>
/// Records every teleport the scene asks the transfer module for and moves
/// nobody: the pin's own `RecordingTransfer`
/// (`Tests/InWorldz.Phlox.Tests/TeleportPowersTests.cs` 34-64), widened to
/// carry the look and the flags beside the handle and the position, because
/// all six bodies pass `TeleportFlags.ViaLocation` and the look is the
/// call's own. The class is not compiled into this assembly — the project
/// takes four files from the pin's test assembly and not this one — so the
/// set writes its own. It is a top-level `internal class` and not a member of
/// `Program`, and it is not sealed, because `DispatchProxy.Create` derives a
/// generated type from it and that base has to be unsealed and visible to the
/// assembly the generated type lands in; the pin's own recorder
/// (`TeleportPowersTests.cs` 35) is declared the same way.
/// </summary>
internal class TpRecorder : DispatchProxy
{
    public readonly ConcurrentQueue<(string Agent, ulong Handle, Vector3 Pos, Vector3 LookAt, uint Flags)>
        Calls = new();

    public static TpRecorder InstallIn(Scene scene)
    {
        var proxy = Create<OpenSim.Region.Framework.Interfaces.IEntityTransferModule, TpRecorder>();
        typeof(Scene).GetProperty(nameof(Scene.EntityTransferModule))!.SetValue(scene, proxy);
        return (TpRecorder)(object)proxy;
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
