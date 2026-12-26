// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// region-identity.txt: Q459's recording of the P4.G7.7 region identity and
// flags row — the seven functions `llGetRegionName`, `llGetRegionCorner`,
// `llScriptDanger`, `llGetSimulatorHostname`, `llGetRegionFlags`,
// `llGetRegionAgentCount` and `llGetSimStats`, whose pin bodies are
// `LSLSystemAPI.cs` 1851, 1854-1861, 11099-11115, 1882, 1867-1881, 1862 and
// 16955-16969 at Pin10 7dbaf74dd6. Every answer below is the pinned Phlox
// engine's own, said on channel 0 and hex-encoded; nothing here is computed
// by this file.
//
// The lines read:
//
// - `pin <revision>` — the checkout the run built, as every set writes it.
// - `constant <name> <value>` — the pin's own numbers the answers below turn
//   on, read out of the assemblies the run built rather than typed here:
//   `Constants.RegionSize`, which `llGetRegionCorner` multiplies the region
//   loc by, and the three `ParcelFlags` bits the danger parcels set. The body
//   tests the literals 0x4 and 0x8 (`LSLSystemAPI.cs` 11104-11111) while its
//   comment names them `PARCEL_FLAG_ALLOW_OTHER_SCRIPTS` and
//   `PARCEL_FLAG_ALLOW_GROUP_SCRIPTS`, and the pin's constant table gives the
//   second as 0x2000000 (`LSL_Constants.cs` 612); the constants printed here
//   settle what the enum says, and the bodies' literals are what the port
//   follows.
// - `section <name>` — one harness each, as the scale recording's sections
//   are. `identity` is the harness region exactly as `SceneHelpers.SetupScene`
//   leaves it; `agents` seats one root agent; `flags-*` sets one
//   `RegionSettings` boolean at a time and `flags-all` sets all six, which is
//   the row's "each REGION_FLAG_* bit the region settings set" plus the fold
//   that ORs them; `danger` and `danger-group` are the parcel states with the
//   calling part's group nil and set; `simstats` is the reporter's untouched
//   array and `simstats-reported` the array a published beat leaves.
// - `engine <name>`, `script <sha256 of the section's source>`, `region-info
//   <locX> <locY> <hostname> <name>` — the name last, because the harness's
//   own name holds a space — and `active <true|false>`. Then the state the
//   section's answers turn on, echoed so that no answer is read without it:
//   the `flags-*` sections' one `region-settings` line, the `danger*`
//   sections' `part-owner`, one `parcel <minX> <maxX> <flags> <owner>
//   <group> <name>` line per band their land channel serves and their
//   `part-group`, and the `agents` section's `presence <uuid>`. Then one
//   `said 0 <hex>` line per case in list order, then `queue <count>`.
//
// The three scripts are `region-identity.lsl` (the five region-level reads),
// `region-identity-danger.lsl` (the parcel rule at eight positions) and
// `region-identity-simstats.lsl` (one code each, -1 and 0 through 48). The
// float and vector answers go through the shared exact-text `F` and `V`, so a
// value one ulp off reads differently here too.
//
// Two things the recording pins about the harness rather than about the
// functions. First, `Scene.LandChannel`: `SceneHelpers.SetupScene` installs a
// `TestLandChannel`, whose `GetLandObject` answers a fresh default `LandData`
// for every position and never a null (`TestLandChannel.cs` 90-93), so it
// cannot vary a parcel by position. The two danger sections install a channel
// of their own that answers the parcels the cases name and null outside them,
// which is what exercises the body's `parcel == null` branch and its group and
// owner branches. The harness's own channel is not recorded: its default
// `LandData` flag word is a number this file never prints, so a Ferroan parcel
// installed to match it would be a guess rather than a reading of the pin.
// Second, `Scene.Active`: the stats reporter publishes on a
// three-second `System.Timers.Timer` and `statsHeartBeat` returns at once when
// the scene is not active (`SimStatsReporter.cs` 246-250), so a harness scene
// that is never started never republishes `lastReportedSimStats` and keeps the
// all-zero `ViewerArraySize` entries the field starts at
// (`SimStatsReporter.cs` 123). Every section records `active`, and
// `simstats-reported` asserts it is false and installs its array by reflection
// over that field — the same field `tools/script-stats-oracle` reads
// (`Program.cs` 279) — so the engine's own lookup and bounds check are what
// the answers come from, and the array is the fixture's.
//
// The Rust compare in
// `crates/ferroan-scene/src/frame/tests/region_identity_replay.rs` replays
// every section on the Ferroan frame through the region-start path — the entry
// the production region start runs and the entry the bridge's part owner
// serves (D39) — and reads the seven answers back through the frame's
// scene-call channel.

using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class RegionIdentitySet : RecordingSet
    {
        public override string Name => "region-identity";

        public override string Record(string revision, bool yengine) => RunRegionIdentity(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("region-identity.lsl", ExactScript(IdentityCases)),
                ("region-identity-cases.txt", CasesText(IdentityCases)),
                ("region-identity-danger.lsl", ExactScript(DangerCases)),
                ("region-identity-danger-cases.txt", CasesText(DangerCases)),
                ("region-identity-simstats.lsl", ExactScript(SimStatsCases)),
                ("region-identity-simstats-cases.txt", CasesText(SimStatsCases)),
            };
    }

    // ── The cases ─────────────────────────────────────────────────────────────

    /// <summary>
    /// The five region-level reads. The same script runs in every region-level
    /// section, so a section whose state leaked into another answers the wrong
    /// value on at least one line: only `region_flags` moves between the
    /// `flags-*` sections, only `region_agent_count` between `identity` and
    /// `agents`, and the other three must stay the harness region's own.
    /// </summary>
    private static readonly (string Name, string Expr)[] IdentityCases =
    {
        ("region_name", "llGetRegionName()"),
        ("region_corner", "V(llGetRegionCorner())"),
        ("simulator_hostname", "llGetSimulatorHostname()"),
        ("region_agent_count", "(string)llGetRegionAgentCount()"),
        ("region_flags", "(string)llGetRegionFlags()"),
    };

    /// <summary>
    /// The parcel rule at eight positions, each its own parcel in the section's
    /// land channel. The body's own order is what the cases separate: a parcel
    /// that allows other scripts answers 0 whatever else it holds; a parcel
    /// that allows group scripts answers 0 only when its group is the calling
    /// part's own non-nil group, which is why `danger-group` re-runs the same
    /// positions with the part's group set; a parcel the part's owner owns
    /// answers 0; a damage-flagged parcel answers 1 like any other parcel that
    /// allows no scripts, which is the row's damage case; and a position in no
    /// parcel answers 0 through the body's `parcel == null`. The first two
    /// cases are a pair over the body's 0x4 test (11106-11108): the first sits
    /// on a band the part's own owner owns, so its 0 would stand through the
    /// owner branch (11112-11113) too, and the second sits on a band nobody
    /// owns but the part, so its 0 can only come from the 0x4 test — dropping
    /// that test, or aiming it at 0x2 or 0x8, turns that one case into 1.
    /// </summary>
    private static readonly (string Name, string Expr)[] DangerCases =
    {
        ("danger_other_scripts", "(string)llScriptDanger(<10.0,128.0,0.0>)"),
        ("danger_other_scripts_other_owner", "(string)llScriptDanger(<170.0,128.0,0.0>)"),
        ("danger_no_scripts", "(string)llScriptDanger(<30.0,128.0,0.0>)"),
        ("danger_group_scripts", "(string)llScriptDanger(<50.0,128.0,0.0>)"),
        ("danger_group_scripts_other_group", "(string)llScriptDanger(<70.0,128.0,0.0>)"),
        ("danger_own_parcel", "(string)llScriptDanger(<90.0,128.0,0.0>)"),
        ("danger_damage_parcel", "(string)llScriptDanger(<110.0,128.0,0.0>)"),
        ("danger_no_parcel", "(string)llScriptDanger(<150.0,128.0,0.0>)"),
    };

    /// <summary>
    /// One case per `llGetSimStats` code the pin's bounds admit, plus the two
    /// just outside them: -1 and 48. The body's own comment names the
    /// twenty-two SL stat constants at 0 through 21 (`LSLSystemAPI.cs`
    /// 16957-16963); 22 through 40 are the reporter's remaining viewer stats
    /// and 41 through 47 the extra internal ones its array grows to after the
    /// first beat (`SimStats.cs` 150-160), and every one of them is a case
    /// here, so the bound at 16967 is read against the array's own length
    /// rather than assumed.
    /// </summary>
    private static readonly (string Name, string Expr)[] SimStatsCases =
        BuildSimStatsCases();

    private static (string Name, string Expr)[] BuildSimStatsCases()
    {
        var cases = new List<(string, string)> { ("simstats_negative", "F(llGetSimStats(-1))") };
        for (var code = 0; code <= 47; code++)
        {
            cases.Add(("simstats_" + code, "F(llGetSimStats(" + code + "))"));
        }
        cases.Add(("simstats_past", "F(llGetSimStats(48))"));
        return cases.ToArray();
    }

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunRegionIdentity(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // The pin's own numbers, read out of the assemblies the run built.
        Line(sb, "constant region-size " + Constants.RegionSize.ToString(CultureInfo.InvariantCulture));
        Line(sb, "constant parcel-flags-allow-damage "
            + ((uint)ParcelFlags.AllowDamage).ToString(CultureInfo.InvariantCulture));
        Line(sb, "constant parcel-flags-allow-other-scripts "
            + ((uint)ParcelFlags.AllowOtherScripts).ToString(CultureInfo.InvariantCulture));
        Line(sb, "constant parcel-flags-allow-group-scripts "
            + ((uint)ParcelFlags.AllowGroupScripts).ToString(CultureInfo.InvariantCulture));

        string IdentityScript = ExactScript(IdentityCases);
        string DangerScript = ExactScript(DangerCases);
        string SimStatsScript = ExactScript(SimStatsCases);
        string identityHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(IdentityScript)));
        string dangerHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(DangerScript)));
        string simStatsHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SimStatsScript)));

        // ── The harness region as SceneHelpers leaves it ──
        using (var h = RegionHarness(yengine))
        {
            var part = AddScriptPart(h);
            WriteSection(sb, h, "identity", identityHash,
                RunSection(h, part, IdentityScript, IdentityCases.Length));
        }

        // ── One root agent seated ──
        using (var h = RegionHarness(yengine))
        {
            var part = AddScriptPart(h);
            Viewer(h, AgentOne, new Vector3(128.0f, 128.0f, 23.0f));
            // A seated presence starts out a child agent (`ScenePresence.cs`
            // 1185), and the harness's TestClient never runs the arrival's
            // promotion (`MakeRootAgent`, 1435-1485), so the graph's root count
            // stays where it started and `GetRootAgentCount` — the number
            // `llGetRegionAgentCount` answers (`LSLSystemAPI.cs` 1862) — would
            // record the same zero as `identity` and tell the two sections
            // apart by nothing. The promotion is what a real viewer's arrival
            // performs; setting the flag and asking the graph for its own
            // recount (`SceneGraph.cs` 832-854, through `Scene.SceneGraph`) put
            // the section in the state a seated root agent leaves, so the count
            // recorded below is an answer about that agent.
            var seated = h.Scene.GetScenePresence(AgentOne);
            Require(seated != null, "the harness did not seat the agent");
            seated.IsChildAgent = false;
            h.Scene.SceneGraph.RecalculateStats();
            Require(
                h.Scene.SceneGraph.GetRootAgentCount() == 1,
                "the graph does not count the seated agent as a root agent");
            WriteHeader(sb, h, "agents", identityHash);
            // The presence the section seats, so the port seats the same agent
            // and `region_agent_count` is an answer about a state, not a guess.
            Line(sb, "presence " + AgentOne.ToString());
            WriteSaid(sb, RunSection(h, part, IdentityScript, IdentityCases.Length));
        }

        // ── Each REGION_FLAG bit the region settings set, and all six ──
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-damage",
            settings => settings.AllowDamage = true);
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-fly",
            settings => settings.BlockFly = true);
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-push",
            settings => settings.RestrictPushing = true);
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-collisions",
            settings => settings.DisableCollisions = true);
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-physics",
            settings => settings.DisablePhysics = true);
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-sandbox",
            settings => settings.Sandbox = true);
        WriteFlagSection(sb, yengine, identityHash, IdentityScript, "flags-all",
            settings =>
            {
                settings.AllowDamage = true;
                settings.BlockFly = true;
                settings.RestrictPushing = true;
                settings.DisableCollisions = true;
                settings.DisablePhysics = true;
                settings.Sandbox = true;
            });

        // ── The parcel rule, with the calling part's group nil and set ──
        WriteDangerSection(sb, yengine, dangerHash, DangerScript, "danger", groupOwned: false);
        WriteDangerSection(sb, yengine, dangerHash, DangerScript, "danger-group", groupOwned: true);

        // ── The reporter's untouched array, and one a beat published ──
        using (var h = RegionHarness(yengine))
        {
            var part = AddScriptPart(h);
            WriteSection(sb, h, "simstats", simStatsHash,
                RunSection(h, part, SimStatsScript, SimStatsCases.Length));
        }

        using (var h = RegionHarness(yengine))
        {
            var part = AddScriptPart(h);
            InstallReportedStats(h);
            WriteSection(sb, h, "simstats-reported", simStatsHash,
                RunSection(h, part, SimStatsScript, SimStatsCases.Length));
        }

        return sb.ToString();
    }

    /// <summary>One `flags-*` section: the region settings with one boolean set.</summary>
    private static void WriteFlagSection(
        StringBuilder sb, bool yengine, string scriptHash, string script, string section,
        Action<RegionSettings> set)
    {
        using var h = RegionHarness(yengine);
        var part = AddScriptPart(h);
        set(h.Scene.RegionInfo.RegionSettings);
        WriteHeader(sb, h, section, scriptHash);
        // The settings the body reads, echoed so an answer cannot be read
        // without the state that produced it.
        var settings = h.Scene.RegionInfo.RegionSettings;
        Line(sb, "region-settings " + string.Join(" ",
            BoolText(settings.AllowDamage) + " allow-damage",
            BoolText(settings.BlockFly) + " block-fly",
            BoolText(settings.RestrictPushing) + " restrict-pushing",
            BoolText(settings.DisableCollisions) + " disable-collisions",
            BoolText(settings.DisablePhysics) + " disable-physics",
            BoolText(settings.Sandbox) + " sandbox"));
        WriteSaid(sb, RunSection(h, part, script, IdentityCases.Length));
    }

    /// <summary>
    /// One `danger*` section: the recorded land channel, with the calling part's
    /// group nil (`danger`) or the group one of its parcels carries
    /// (`danger-group`), which is the only difference between the two.
    /// </summary>
    private static void WriteDangerSection(
        StringBuilder sb, bool yengine, string scriptHash, string script, string section,
        bool groupOwned)
    {
        using var h = RegionHarness(yengine);
        var channel = new RecordedLandChannel(h.Scene);
        // The seven parcels, at the X the case names. `Owner` is the script part's
        // owner and `Other` is nobody's; `HostGroup` is the part's group in the
        // `danger-group` section and `OtherGroup` is a group no part carries.
        channel.Add(0, 20, BodyAllowOtherScripts | DamageFlag, Owner, UUID.Zero, "scripts-allowed");
        channel.Add(20, 40, NoScriptFlags, Other, UUID.Zero, "no-scripts");
        channel.Add(40, 60, BodyAllowGroupScripts, Other, HostGroup, "group-scripts-host");
        channel.Add(60, 80, BodyAllowGroupScripts, Other, OtherGroup, "group-scripts-other");
        channel.Add(80, 100, NoScriptFlags, Owner, UUID.Zero, "own-parcel");
        channel.Add(100, 120, DamageFlag, Other, UUID.Zero, "damage-parcel");
        // The band past the six, carrying the body's 0x4 alone and owned by
        // `Other`: the script's part rezzes at 12.5 m, inside the first band,
        // and the engine's own parcel-script rule (PhloxEngine.cs 1487-1494)
        // reads the pin's enum bit 0x2, not the body's literal 0x4, so a band
        // under the part must be owned by the part or its script starts paused
        // and never runs (PhloxExecutionScheduler.cs 404 and 592-594). This
        // band is not under the part, so it changes no rez decision and only
        // the 0x4 test's answer reads it.
        channel.Add(160, 180, BodyAllowOtherScripts, Other, UUID.Zero, "other-owner-scripts-allowed");
        h.Scene.LandChannel = channel;

        var part = AddScriptPart(h);
        if (groupOwned)
        {
            // The pin's m_host is the part itself (LSLSystemAPI.cs 199), and
            // SceneObjectPart.GroupID is settable (SceneObjectPart.cs 1532-1538).
            part.GroupID = HostGroup;
            Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
                "the scene does not resolve the script's part");
        }
        WriteHeader(sb, h, section, scriptHash);
        // The state the eight answers turn on, echoed: the calling part's own
        // owner and group, and every parcel band the channel serves. The port
        // installs these and the answers below compare, so a band the port
        // placed differently cannot match.
        Line(sb, "part-owner " + part.OwnerID.ToString());
        foreach (var (minX, maxX, data) in channel.Bands())
        {
            Line(sb, "parcel " + minX.ToString(CultureInfo.InvariantCulture) + " "
                + maxX.ToString(CultureInfo.InvariantCulture) + " "
                + data.Flags.ToString(CultureInfo.InvariantCulture) + " "
                + data.OwnerID.ToString() + " " + data.GroupID.ToString() + " " + data.Name);
        }
        Line(sb, "part-group " + (groupOwned ? HostGroup.ToString() : UUID.Zero.ToString()));
        WriteSaid(sb, RunSection(h, part, script, DangerCases.Length));
    }

    // ── The fixtures ──────────────────────────────────────────────────────────

    /// <summary>
    /// The part the region scripts run in: the harness's own prim, named and
    /// identified as every other recording set's is, so the answers below carry
    /// the same owner the pin's `m_host.OwnerID` reads.
    /// </summary>
    private static SceneObjectPart AddScriptPart(SchedulerHarness h)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero,
            Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        return part;
    }

    private static SchedulerHarness RegionHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// Installs an array the reporter has published, by reflection over
    /// `lastReportedSimStats` (`SimStatsReporter.cs` 123) — the field
    /// `tools/script-stats-oracle` reads (`Program.cs` 279). Every slot holds a
    /// value no other slot holds, so the engine's lookup at
    /// `LSLSystemAPI.cs` 16968 answers a different number per code and a wrong
    /// index, an off-by-one or a dropped bound reads differently.
    ///
    /// The length is `StatsIndex.ViewerArraySize`, 41 — the length the field
    /// carries before the first beat and the length of the forty-one viewer
    /// stats Ferroan's report publishes, so codes 41 through 47 answer the
    /// out-of-range zero on both sides and the bound at 16967 is read against
    /// a length both agree on. A beat the pin has actually published republishes
    /// the array at `StatsIndex.ArraySize`, 48, the extra seven being the
    /// reporter's internal stats (`SimStats.cs` 150-160). Since Q545
    /// Ferroan's beat republishes those forty-eight as well — the jolt-file
    /// stats fixture records the array the pin's own reporter leaves — while
    /// the array installed here by reflection stays at forty-one, so this
    /// recording's codes 41 through 47 keep answering the out-of-range zero
    /// on both sides; `docs/found/Q545.md` records what Ferroan's internal
    /// slots hold after a real beat.
    /// </summary>
    private static void InstallReportedStats(SchedulerHarness h)
    {
        Require(!h.Scene.Active,
            "the harness scene is active, so the reporter's timer would republish the array");
        var reporter = h.Scene.StatsReporter;
        Require(reporter != null, "the harness scene has no stats reporter");
        var field = typeof(SimStatsReporter)
            .GetField("lastReportedSimStats", BindingFlags.Instance | BindingFlags.NonPublic);
        Require(field != null, "SimStatsReporter has no lastReportedSimStats field");
        var values = new float[41];
        for (var i = 0; i < values.Length; i++)
        {
            values[i] = i + 0.5f;
        }
        field.SetValue(reporter, values);
        Require(ReferenceEquals(field.GetValue(reporter), values),
            "the installed stats array did not take");
    }

    // ── The run of one section ────────────────────────────────────────────────

    /// <summary>
    /// One section's run: rez the script into <paramref name="part"/>, pump
    /// until it said every case and waits, and record the lines and the queue.
    /// The run fails loudly unless the script settled on every case, as the
    /// scale and vector runs do.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunSection(
        SchedulerHarness h, SceneObjectPart part, string source, int count)
    {
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= count && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the region identity script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != count)
            throw new InvalidOperationException($"the run said {h.SaidOn.Count} lines, not {count}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>Every section's head: which harness, which engine, which script.</summary>
    private static void WriteHeader(StringBuilder sb, SchedulerHarness h, string section, string scriptHash)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + scriptHash);
        // The name last: `SceneHelpers.SetupScene()` names the harness region
        // "Unit test region", which holds a space, and the three numbers and
        // the host name before it never do.
        Line(sb, "region-info "
            + h.Scene.RegionInfo.RegionLocX.ToString(CultureInfo.InvariantCulture) + " "
            + h.Scene.RegionInfo.RegionLocY.ToString(CultureInfo.InvariantCulture) + " "
            + h.Scene.RegionInfo.ExternalHostName + " "
            + h.Scene.RegionInfo.RegionName);
        Line(sb, "active " + BoolText(h.Scene.Active));
    }

    private static void WriteSection(
        StringBuilder sb, SchedulerHarness h, string section, string scriptHash,
        (List<(int Channel, string Message)> Said, int Queue) run)
    {
        WriteHeader(sb, h, section, scriptHash);
        WriteSaid(sb, run);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteSaid(
        StringBuilder sb, (List<(int Channel, string Message)> Said, int Queue) run)
    {
        foreach (var (channel, message) in run.Said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + run.Queue);
    }

    private static string BoolText(bool value) => value ? "true" : "false";

    // ── The recorded land channel ─────────────────────────────────────────────

    // The parcel flags the cases set. The two the body tests are set as the
    // body's own literals — `0x4` and `0x8` (`LSLSystemAPI.cs` 11105) — so
    // every case exercises the branch its name claims whatever the pin's enum
    // gives those two names, which the constants at the head of the recording
    // print. The damage bit is `PARCEL_FLAG_ALLOW_DAMAGE` (0x20,
    // `LSL_Constants.cs` 604), which the body does not read at all: that is
    // the row's damage case, a parcel whose damage flag proves the answer
    // does not turn on it.
    private const uint BodyAllowOtherScripts = 0x4;
    private const uint BodyAllowGroupScripts = 0x8;
    private const uint DamageFlag = 0x20;
    private const uint NoScriptFlags = 0;

    /// <summary>The part's group in the `danger-group` section.</summary>
    private static readonly UUID HostGroup = new("00000000-0000-0000-0000-000000004591");

    /// <summary>A group no parcel in the section carries but the part's is not.</summary>
    private static readonly UUID OtherGroup = new("00000000-0000-0000-0000-000000004592");

    /// <summary>An owner that is not the script part's.</summary>
    private static readonly UUID Other = new("00000000-0000-0000-0000-000000004593");

    /// <summary>The agent the `agents` section seats.</summary>
    private static readonly UUID AgentOne = new("00000000-0000-0000-0000-000000004594");

    /// <summary>
    /// A land channel that answers the parcels its <see cref="Add"/> named and
    /// null outside them, by the integer metre the position truncates to — the
    /// lookup `llScriptDanger` asks for (`World.LandChannel.GetLandObject(pos.X,
    /// pos.Y)`, `LSLSystemAPI.cs` 11101). The harness installs a
    /// `TestLandChannel` whose `GetLandObject` answers a fresh default parcel
    /// for every position and never null (`TestLandChannel.cs` 90-93), so it
    /// cannot serve the cases; everything else here is the pin's own.
    /// </summary>
    private sealed class RecordedLandChannel : ILandChannel
    {
        private readonly Scene m_scene;
        private readonly List<Parcel> m_parcels = new();

        public RecordedLandChannel(Scene scene)
        {
            m_scene = scene;
        }

        public float BanLineSafeHeight => 100f;

        /// <summary>
        /// One parcel covering `[minX, maxX)` in integer metres. The land object
        /// the channel answers is the one built here, carrying the data the
        /// cases set, so the body reads exactly those flags, owner and group.
        /// </summary>
        public void Add(int minX, int maxX, uint flags, UUID owner, UUID group, string name)
        {
            var land = new LandObject(owner, false, m_scene);
            land.LandData.Name = name;
            land.LandData.Flags = flags;
            land.LandData.GroupID = group;
            m_parcels.Add(new Parcel(minX, maxX, land));
        }

        /// <summary>
        /// Every band this channel answers, in the order <see cref="Add"/> named
        /// them, with the land data the body reads. The recording writes these
        /// out, so the port installs the parcels the pin saw rather than ones a
        /// reader guesses from the case names.
        /// </summary>
        public List<(int MinX, int MaxX, LandData Data)> Bands()
            => m_parcels.Select(parcel => (parcel.MinX, parcel.MaxX, parcel.Land.LandData)).ToList();

        private ILandObject At(float x, float y)
        {
            if (float.IsNaN(x) || float.IsNaN(y))
                return null;
            var metreX = (int)x;
            var metreY = (int)y;
            // Outside the region is no parcel, as the pin's own lookup answers.
            if (metreX < 0 || metreY < 0 || metreX >= 256 || metreY >= 256)
                return null;
            foreach (var parcel in m_parcels)
            {
                if (metreX >= parcel.MinX && metreX < parcel.MaxX)
                    return parcel.Land;
            }
            return null;
        }

        public ILandObject GetLandObject(int x, int y) => At(x, y);

        public ILandObject GetLandObject(float x, float y) => At(x, y);

        public ILandObject GetLandObject(Vector3 position) => At(position.X, position.Y);

        public ILandObject GetLandObjectClippedXY(float x, float y) => At(x, y);

        public ILandObject GetLandObject(int localID) => null;

        public ILandObject GetLandObject(UUID GlobalID) => null;

        public List<ILandObject> AllParcels() => new();

        public List<ILandObject> ParcelsNearPoint(Vector3 position) => new();

        public void Clear(bool setupDefaultParcel) => m_parcels.Clear();

        public bool IsForcefulBansAllowed() => false;

        public void UpdateLandObject(int localID, LandData data) { }

        public void SendParcelsOverlay(IClientAPI client) { }

        public void ReturnObjectsInParcel(int localID, uint returnType, UUID[] agentIDs,
            UUID[] taskIDs, IClientAPI remoteClient) { }

        public void setParcelObjectMaxOverride(overrideParcelMaxPrimCountDelegate overrideDel) { }

        public void setSimulatorObjectMaxOverride(overrideSimulatorMaxPrimCountDelegate overrideDel) { }

        public void SetParcelOtherCleanTime(IClientAPI remoteClient, int localID, int otherCleanTime) { }

        public void Join(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void Subdivide(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void sendClientInitialLandInfo(IClientAPI remoteClient, bool overlay) { }

        public void ClearAllEnvironments() { }

        private sealed class Parcel
        {
            public Parcel(int minX, int maxX, ILandObject land)
            {
                MinX = minX;
                MaxX = maxX;
                Land = land;
            }

            public int MinX { get; }
            public int MaxX { get; }
            public ILandObject Land { get; }
        }
    }
}