// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// ossl-health.txt: Q532's (P4.G18.3) recording over the six `os*` health and
// damage calls — `osGetHealth`, `osGetHealRate`, `osSetHealRate`,
// `osCauseDamage`, `osCauseHealing` and `osSetHealth` — on an avatar in a
// damage-enabled region and in one that is not, with the health and the heal
// rate read back from C# after each call, and the OSSL gate's refusal of the
// four High-threat calls at the threat level the shipped config leaves them at.
//
// Eleven sections, each its own harness so no section's region setting, gate
// line, presence or script can reach the next one:
//
//   scene              the defaults the sections below turn: `AllowDamage`
//                      false (RegionSettings.cs 148-153), a fresh presence's
//                      health, `Invulnerable` true (ScenePresence.cs 598) and
//                      the declared heal rate.
//   damage             `AllowDamage` true and `Allow_osCauseDamage = true`:
//                      `osCauseDamage(target, 10.0)` reaches the door and 90.0
//                      lands, with the health the door sent beside it.
//   healing            `AllowDamage` **false** and `Allow_osCauseHealing =
//                      true`: `osCauseHealing(target, -50.0)` writes 50.0
//                      through `setHealthWithUpdate` and no door, which is the
//                      section's whole point — the healing needs no damage flag
//                      of either kind (LSLSystemAPI.cs 13293-13300).
//   healing-floor      the same call with -1000.0. The pin clamps only the top,
//                      `Math.Min(100f, …)` (LSLSystemAPI.cs 13299), so the
//                      health goes to -900.0 and nothing notices: no door, no
//                      death, and the client is told the negative value.
//                      Recorded as the pin writes it, not as a bug this row
//                      repairs.
//   set-health         `osSetHealth(target, 50.0)` from 100.0 is a fall, and the
//                      pin turns it into a damage of the difference through the
//                      one door (LSLSystemAPI.cs 13312-13315): 50.0 lands.
//                      `AllowDamage` is false here, because `osSetHealth` tests
//                      no damage flag of either kind — unlike `llSetHealth`,
//                      which tests the region's (LSLSystemAPI.cs 20164).
//   set-health-zero    the clamp's low bound, `Math.Clamp(health, 1f, 100f)`
//                      (LSLSystemAPI.cs 13312). Setting 0.0 is **not** a death
//                      here: it clamps to 1.0, which is below 100.0, so a
//                      damage of 99.0 lands and the health is 1.0.
//                      `llSetHealth` clamps to 0f and kills instead, which is
//                      the difference this section exists to witness.
//   set-health-rise    `osSetHealth(target, 250.0)` clamps to 100.0, which is
//                      not below the presence's health, so the pin takes the
//                      rise half — `setHealthWithUpdate(100.0)`
//                      (LSLSystemAPI.cs 13318), a field write and a
//                      `SendHealth`, and no door at all.
//   heal-rate          `osSetHealRate` and `osGetHealRate` in three pairs: 50.0
//                      stores 50.0, 250.0 stores the setter's 100 cap and -5.0
//                      stores the setter's 0 (ScenePresence.cs 1040-1043). Each
//                      pair is said from the script as an integer and witnessed
//                      from C# beside it, so no line depends on either engine's
//                      float formatting.
//   readers            the two readers' unresolved answers, which are not the
//                      same: `osGetHealth` answers -1 for an id it cannot parse,
//                      the zero id and an absent presence
//                      (LSLSystemAPI.cs 11868-11870), and `osGetHealRate`
//                      answers **0** for an id it cannot parse and for that
//                      same absence (LSLSystemAPI.cs 14112-14113), because a
//                      heal rate of 0 is a legal stored value. The zero id is
//                      asked of `osGetHealth` alone: the script reads four
//                      healths and three rates (`ossl-health-readers.lsl`
//                      5-11), four of one reader and three of the other, not
//                      eight each. Both carry no `IsChildAgent` test, unlike
//                      `llGetHealth` (LSLSystemAPI.cs 20129-20130).
//   gate-threat        the shipped config's own refusal. `OSFunctionThreatLevel`
//                      stays at its default VeryLow and no `Allow_` line names
//                      the call, which `osSetHealRate` asks for at High
//                      (LSLSystemAPI.cs 13324), so `OsslGate.Check` refuses and
//                      the script is killed before it reaches the world: the
//                      health does not move, the rate stays at its default, and
//                      the `llSay` after the call is never spoken. The call is
//                      `osSetHealRate` and not `osCauseDamage`, for the reason
//                      `GateThreat`'s comment gives. `AllowDamage` is true in
//                      both gate sections, so neither refusal can be read as
//                      the region's.
//   gate-switch-off    the master switch off (`AllowOSFunctions = false`,
//                      OsslGate.cs 124) at a threat level High enough to admit
//                      the call on its own, so the refusal is the switch's and
//                      not the threat level's. The same synchronous call, for the
//                      same reason.
//
// The two calls the pin defers are deferred here too, and the recording is the
// witness that it matters. `Shim_osCauseDamage` (SyscallShim.cs 8402-8408) and
// `Shim_osSetHealth` (8415-8421) route through `RunAsync` (1086-1106), which
// parks the caller in `Status.Syscall` (1095) and takes it off the run queue
// (PhloxExecutionScheduler.cs 1507-1510) until the delegate finishes, so a
// section pumps to `Waiting` and not to a say count: the script's own return is
// the deferred body's completion, and a line said after the call races it. The
// door's 500 ms `on_damage` wait runs on that worker (PhloxEngine.cs 1888) and
// not on the script thread, which is why no section here wears a script — a worn
// `on_damage` handler would post to the caller the delegate is parked behind.
//
// The wrapper's `try/finally` (SyscallShim.cs 1099-1105) completes the syscall
// whether the body returns or throws, and `DrainAsyncQueue`'s `catch`
// (PhloxExecutionScheduler.cs 3509-3512) then logs the throw and drops it. A
// refusal inside a deferred body therefore stops nothing: the script is
// `Waiting` and has spoken its next line, and the only record of the refusal is
// a log line the harness does not keep.
// That is why both gate sections refuse `osSetHealRate`, whose shim
// (SyscallShim.cs 8422-8427) runs the body on the script thread, where the
// throw does stop the script.
//
// Health is written from C# with `F` (the "R" round-trip form) and every
// script-side read is cast to an integer first, `(string)((integer)…)`, so no
// line of this recording depends on either engine's float-to-text formatting;
// the exact value has its own witness beside the cast. The cast is parenthesised
// because the pin's front end takes a cast applied straight to another cast and
// Ferroan's does not, which [docs/found/Q474.md](../../../docs/found/Q474.md)
// records.
//
// The Rust compare is
// crates/ferroan-scene/src/frame/tests/ossl_health_replay.rs.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OsslHealthSet : RecordingSet
    {
        /// A client that keeps every `SendHealth` the door and the rise half
        /// make. `TestClient`'s own is a plain non-virtual no-op (TestClient.cs
        /// 1151) reached through `IClientAPI`, so an explicit re-implementation
        /// on a subclass is the only form that intercepts it while keeping
        /// `IClientCore` — the same shape Q474's `damage-health` set uses.
        private sealed class OsslHealthClient : TestClient, IClientAPI
        {
            public readonly List<float> Sent = new();

            public OsslHealthClient(AgentCircuitData agentData, Scene scene)
                : base(agentData, scene) { }

            void IClientAPI.SendHealth(float health) => Sent.Add(health);
        }

        /// Ids this set names, chosen so no other set uses them. The block sits
        /// beside `damage`'s `58xx` and `53xx` is this row's own item number.
        private static readonly UUID OsslHealthOwner = new("00000000-0000-0000-0000-000000005320");

        private const string OsslHealthTargetText = "00000000-0000-0000-0000-000000005321";
        private const string OsslHealthAbsentText = "00000000-0000-0000-0000-000000005322";
        private const string OsslHealthZeroText = "00000000-0000-0000-0000-000000000000";
        private static readonly UUID OsslHealthTarget = new(OsslHealthTargetText);
        private static readonly UUID OsslHealthAbsent = new(OsslHealthAbsentText);
        private static readonly UUID OsslHealthPart = new("00000000-0000-0000-0000-000000005323");
        private static readonly UUID OsslHealthReader = new("00000000-0000-0000-0000-000000005324");
        private static readonly UUID OsslHealthRate = new("00000000-0000-0000-0000-000000005325");
        private static readonly UUID OsslHealthGate = new("00000000-0000-0000-0000-000000005326");
        private static readonly UUID OsslHealthSwitch = new("00000000-0000-0000-0000-000000005327");

        /// The asset keys the ten rezzing sections use, one each, in
        /// <see cref="Record"/>'s section order. One per section is not a style
        /// choice and the first recording of this set proved it the hard way:
        /// <c>healing-floor</c>, <c>set-health-zero</c> and <c>set-health-rise</c>
        /// shared keys with the section before them and each replayed that
        /// section's script instead of its own, so three sections recorded a
        /// health and a say belonging to a different call.
        ///
        /// The mechanism is the pin's bytecode cache, which is keyed by asset id
        /// and nothing else. <c>PhloxScriptLoader</c> keeps its loaded scripts,
        /// its waiting-for-asset list and its in-flight compile jobs in
        /// dictionaries over the asset UUID (<c>PhloxScriptLoader.cs</c> 105, 118
        /// and 139 — "a second load of the same asset joins it instead of
        /// compiling again"), a load counts as compiled when the disk holds a file
        /// for that asset too (871), and one that finds nothing in memory takes
        /// the disk's: <c>TryStartFromDiskCache</c> (531, its resume path
        /// 622-661)
        /// deserialises whatever sits at <c>GetCachePath(assetId)</c> (1217) and
        /// starts it without comparing it to the source it was handed. The pin
        /// states the contract that relies on — "an edited script has a new
        /// asset" (291-292) — and rezzing a second script under a live asset
        /// breaks it.
        ///
        /// The cache's scope is one <b>process</b>, which is what makes the
        /// collision reach across sections: <c>SchedulerHarness.cs</c>'s
        /// <c>s_bytecodeRunRoot</c> is a <c>static Lazy</c> that makes a single
        /// <c>run-&lt;pid&gt;-&lt;id&gt;</c> folder under
        /// <c>ScriptEngines/Phlox/harness-bytecode</c> (165-180, its parent at
        /// 167 and its root at 176), removes it when the process exits (178), and
        /// removes earlier runs' roots whose process is gone (172-173).
        /// Every harness engine in one <c>generate</c> run therefore shares one
        /// folder, so the first section to compile an asset key owns it for the
        /// rest of the run; the folder itself does not outlive the run, and the
        /// production path it stands in for (<c>ProductionBytecodeDir</c>, 154) is
        /// the one the harness deliberately does not use.
        ///
        /// Two consequences for these values. First, they are named rather than
        /// indexed: an array invites exactly the off-by-one this set shipped, and
        /// a caller cannot hand the floor script the healing key when the two
        /// names differ. Second, the seven keys the first recording used keep the
        /// sections they were recorded with and the three that collided are fresh
        /// (5337-5339 below). That is a record of what happened rather than a
        /// requirement — the folder is per process, so renumbering the seven
        /// would have been just as safe — and a reader comparing this file with
        /// the committed recording can tell from the keys alone which three
        /// sections the first run recorded from the wrong script.
        private static readonly UUID OsslHealthAssetDamage = new("00000000-0000-0000-0000-000000005330");
        private static readonly UUID OsslHealthAssetHealing = new("00000000-0000-0000-0000-000000005331");
        private static readonly UUID OsslHealthAssetFloor = new("00000000-0000-0000-0000-000000005337");
        private static readonly UUID OsslHealthAssetSetHealth = new("00000000-0000-0000-0000-000000005332");
        private static readonly UUID OsslHealthAssetSetZero = new("00000000-0000-0000-0000-000000005338");
        private static readonly UUID OsslHealthAssetSetRise = new("00000000-0000-0000-0000-000000005339");
        private static readonly UUID OsslHealthAssetRate = new("00000000-0000-0000-0000-000000005333");
        private static readonly UUID OsslHealthAssetReader = new("00000000-0000-0000-0000-000000005334");
        private static readonly UUID OsslHealthAssetGate = new("00000000-0000-0000-0000-000000005335");
        private static readonly UUID OsslHealthAssetSwitch = new("00000000-0000-0000-0000-000000005336");

        public override string Name => "ossl-health";

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("ossl-health-damage.lsl", OsslHealthDamageScript),
                ("ossl-health-healing.lsl", OsslHealthHealingScript),
                ("ossl-health-healing-floor.lsl", OsslHealthFloorScript),
                ("ossl-health-set-health.lsl", OsslHealthSetScript50),
                ("ossl-health-set-health-zero.lsl", OsslHealthSetScript0),
                ("ossl-health-set-health-rise.lsl", OsslHealthSetScript250),
                ("ossl-health-heal-rate.lsl", OsslHealthRateScript),
                ("ossl-health-readers.lsl", OsslHealthReadersScript),
                ("ossl-health-gate.lsl", OsslHealthGateScript),
            };

        public override string Record(string revision, bool yengine)
        {
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine InWorldz.Phlox");
            Scene(sb, yengine);
            Damage(sb, yengine);
            Healing(sb, yengine, "healing", OsslHealthHealingScript, OsslHealthAssetHealing, -50.0f);
            Healing(sb, yengine, "healing-floor", OsslHealthFloorScript, OsslHealthAssetFloor, -1000.0f);
            SetHealth(sb, yengine, "set-health", OsslHealthSetScript50, OsslHealthAssetSetHealth, 50.0f);
            SetHealth(sb, yengine, "set-health-zero", OsslHealthSetScript0, OsslHealthAssetSetZero, 0.0f);
            SetHealth(sb, yengine, "set-health-rise", OsslHealthSetScript250, OsslHealthAssetSetRise, 250.0f);
            HealRate(sb, yengine);
            Readers(sb, yengine);
            GateThreat(sb, yengine);
            GateSwitchOff(sb, yengine);
            return sb.ToString();
        }

        // ── the sections ──────────────────────────────────────────────────────

        /// The defaults, and the two gates every section below turns.
        private static void Scene(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = OsslHealthHarness(yengine, null);
            Line(sb, "section scene");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));
            var (sp, client) = OsslHealthPresence(h, OsslHealthTarget);
            Line(sb, "health " + F(sp.Health));
            Line(sb, "invulnerable " + Bool(sp.Invulnerable));
            Line(sb, "heal-rate " + F(sp.HealRate));
            Require(client.Sent.Count == 0, "a fresh presence sent a health");
            // The `Require` above is the check; this is the record of it. The
            // other ten sections all print their send count and this one was the
            // only silence, which left the replay's tie over a fresh presence
            // reading an absence it could not tell from a section that had not
            // been written.
            OsslHealthWriteSends(sb, client);
            Require(h.Scene.LandChannel is not null, "the harness has no land channel");
        }

        /// `osCauseDamage` in a damage-enabled region. The parcel half of the
        /// admission is false here for a reason worth naming, because the obvious
        /// guess is wrong: the harness's land channel is a `TestLandChannel`
        /// (SceneHelpers.cs 203) whose `GetLandObject(float, float)`
        /// (TestLandChannel.cs 110-113) answers `GetNoLand()` (78-83) — a
        /// **non-null** parcel over a fresh `LandData` whose default flag mask
        /// (LandData.cs 60-64) does not carry `AllowDamage`. So
        /// `RegionSettings.AllowDamage` is what admits the call
        /// (LSLSystemAPI.cs 13285-13287).
        private static void Damage(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = OsslHealthHarness(
                yengine,
                cfg => OsslHealthAllow(cfg, "osCauseDamage"));
            Line(sb, "section damage");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel High");
            Line(sb, "ossl Allow_osCauseDamage true");
            h.Scene.RegionInfo.RegionSettings.AllowDamage = true;
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));
            Require(h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region did not enable damage");

            var (sp, client) = OsslHealthVulnerable(h, OsslHealthTarget);
            UUID item = OsslHealthRez(sb, h, OsslHealthAssetDamage, OsslHealthPart, OsslHealthDamageScript);
            OsslHealthSettle(h, item, "the damage script");
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "health " + F(sp.Health));
            OsslHealthWriteSends(sb, client);
        }

        /// `osCauseHealing`, whose amount the section names. The region's damage
        /// flag stays off in all three, because the body tests none.
        private static void Healing(
            StringBuilder sb, bool yengine, string section, string script, UUID asset, float amount)
        {
            using SchedulerHarness h = OsslHealthHarness(
                yengine,
                cfg => OsslHealthAllow(cfg, "osCauseHealing"));
            Line(sb, "section " + section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel High");
            Line(sb, "ossl Allow_osCauseHealing true");
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));
            Require(!h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region enabled damage");

            var (sp, client) = OsslHealthVulnerable(h, OsslHealthTarget);
            UUID item = OsslHealthRez(sb, h, asset, OsslHealthPart, script);
            OsslHealthSettle(h, item, "the " + section + " script");
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "amount " + F(amount));
            Line(sb, "health " + F(sp.Health));
            OsslHealthWriteSends(sb, client);
        }

        /// `osSetHealth`, whose value the section names. `AllowDamage` stays off:
        /// the body tests no damage flag of either kind
        /// (LSLSystemAPI.cs 13306-13319).
        private static void SetHealth(
            StringBuilder sb, bool yengine, string section, string script, UUID asset, float value)
        {
            using SchedulerHarness h = OsslHealthHarness(
                yengine,
                cfg => OsslHealthAllow(cfg, "osSetHealth"));
            Line(sb, "section " + section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel High");
            Line(sb, "ossl Allow_osSetHealth true");
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));
            Require(!h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region enabled damage");

            var (sp, client) = OsslHealthVulnerable(h, OsslHealthTarget);
            UUID item = OsslHealthRez(sb, h, asset, OsslHealthPart, script);
            OsslHealthSettle(h, item, "the " + section + " script");
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "value " + F(value));
            Line(sb, "health " + F(sp.Health));
            OsslHealthWriteSends(sb, client);
        }

        /// `osSetHealRate` and `osGetHealRate` in three pairs, each said as an
        /// integer and witnessed from C# beside it.
        private static void HealRate(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = OsslHealthHarness(
                yengine,
                cfg => OsslHealthAllow(cfg, "osSetHealRate"));
            Line(sb, "section heal-rate");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel High");
            Line(sb, "ossl Allow_osSetHealRate true");
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));

            var (sp, _) = OsslHealthVulnerable(h, OsslHealthTarget);
            UUID item = OsslHealthRez(sb, h, OsslHealthAssetRate, OsslHealthRate, OsslHealthRateScript);
            OsslHealthSettle(h, item, "the heal-rate script");
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "heal-rate " + F(sp.HealRate));
        }

        /// The two readers' unresolved answers, which are not the same number.
        /// Neither body carries a gate that refuses at the default threat level —
        /// both ask for `TlNone` (LSLSystemAPI.cs 11867 and 14111) — so no
        /// `Allow_` line is needed and the section records the shipped config's
        /// own stance.
        private static void Readers(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = OsslHealthHarness(yengine, null);
            Line(sb, "section readers");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));

            var (sp, _) = OsslHealthPresence(h, OsslHealthTarget);
            sp.HealRate = 25.0f;
            UUID item = OsslHealthRez(sb, h, OsslHealthAssetReader, OsslHealthReader, OsslHealthReadersScript);
            OsslHealthSettle(h, item, "the readers script");
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "health " + F(sp.Health));
            Line(sb, "heal-rate " + F(sp.HealRate));
        }

        /// The shipped config's refusal: the threat level stays at its default
        /// VeryLow and no `Allow_` line names the call, which the body asks for at
        /// High (LSLSystemAPI.cs 13324).
        ///
        /// The call is `osSetHealRate` and not `osCauseDamage`, and the reason is
        /// the one place in this set where the two are not interchangeable. The
        /// gate's refusal is a `VMException` thrown by `OsslGate.Check`, and where
        /// that throw lands depends on the shim: `Shim_osSetHealRate`
        /// (`SyscallShim.cs` 8422-8427) calls the body on the script thread, so the
        /// throw stops the script and `StatusOf`'s `terminated` carries the pin's
        /// text; `Shim_osCauseDamage` (8402-8408) wraps the same body in
        /// `RunAsync`, so it runs on a scheduler-pool worker under
        /// `DrainAsyncQueue`, whose `catch (Exception e)` (PhloxExecutionScheduler.cs
        /// 3509-3512) logs it and drops it. A refused `osCauseDamage` therefore
        /// leaves the script `Waiting` and its `llSay` spoken, and the only record
        /// of the refusal is a log line the harness does not keep. `RunAsync`'s
        /// own doc comment (SyscallShim.cs 1080-1085) says why the wrapper exists
        /// — "ALWAYS signal completion, including when the body throws" — so the
        /// swallow is the wrapper's price and not an oversight here. The two
        /// deferred members of this set are the damage and the set-health
        /// sections, which is why those sections settle on `Waiting` rather than
        /// being killed, and the finding is recorded in docs/found/Q532.md.
        private static void GateThreat(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = OsslHealthHarness(
                yengine,
                cfg => cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "VeryLow"));
            Line(sb, "section gate-threat");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel VeryLow");
            // The region admits damage here, so the refusal below is the gate's
            // and not the region's: a section that left the flag off could be
            // read as refusing for the wrong reason.
            h.Scene.RegionInfo.RegionSettings.AllowDamage = true;
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));

            var (sp, client) = OsslHealthVulnerable(h, OsslHealthTarget);
            UUID item = OsslHealthRez(sb, h, OsslHealthAssetGate, OsslHealthGate, OsslHealthGateScript);
            Require(
                h.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap),
                "the gate did not stop the script: " + h.Diagnose(item));
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + h.StatusOf(item));
            Line(sb, "health " + F(sp.Health));
            Line(sb, "heal-rate " + F(sp.HealRate));
            OsslHealthWriteSends(sb, client);
        }

        /// The master switch off, at a threat level High enough to admit the call
        /// on its own, so the refusal is the switch's and not the level's. The same
        /// synchronous call as `GateThreat`, for the same reason: the switch is
        /// tested first in `Check`'s five-argument form (`OsslGate.cs` 121-128) and
        /// a deferred body would carry that throw off the script thread too.
        private static void GateSwitchOff(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = OsslHealthHarness(
                yengine,
                cfg =>
                {
                    var ossl = cfg.AddConfig("OSSL");
                    ossl.Set("OSFunctionThreatLevel", "High");
                    ossl.Set("Allow_osSetHealRate", "true");
                    ossl.Set("AllowOSFunctions", "false");
                });
            Line(sb, "section gate-switch-off");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel High");
            Line(sb, "ossl Allow_osSetHealRate true");
            Line(sb, "ossl AllowOSFunctions false");
            h.Scene.RegionInfo.RegionSettings.AllowDamage = true;
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));

            var (sp, client) = OsslHealthVulnerable(h, OsslHealthTarget);
            UUID item = OsslHealthRez(sb, h, OsslHealthAssetSwitch, OsslHealthSwitch, OsslHealthGateScript);
            Require(
                h.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap),
                "the switch did not stop the script: " + h.Diagnose(item));
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            WriteSaid(sb, h, 0);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + h.StatusOf(item));
            Line(sb, "health " + F(sp.Health));
            Line(sb, "heal-rate " + F(sp.HealRate));
            OsslHealthWriteSends(sb, client);
        }

        // ── the harness helpers ───────────────────────────────────────────────

        /// A harness with the section's `[OSSL]` keys, the local-id allocator
        /// pinned the way Q474's pins it, and the scene modules the presence and
        /// the land channel need (SchedulerHarness.cs 81 builds the `TestScene`
        /// `SceneHelpers.SetupScene` makes, which installs both).
        private static SchedulerHarness OsslHealthHarness(
            bool yengine, Action<IConfigSource>? ossl)
        {
            var h = new SchedulerHarness(
                cfg =>
                {
                    cfg.AddConfig("Chat");
                    ossl?.Invoke(cfg);
                },
                withYEngine: yengine);
            RequireEngines(h, yengine);
            SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
            typeof(SceneBase)
                .GetField("m_lastAllocatedLocalId", BindingFlags.NonPublic | BindingFlags.Instance)!
                .SetValue(h.Scene, 720000);
            return h;
        }

        /// The threat level and the one `Allow_` line a section needs. The shipped
        /// config's own form is the estate role list, but a recording that turns
        /// on a function for a role no test client holds records a denial
        /// (D229), so the sections use the boolean form the harness's own
        /// `AllowTrue` uses.
        private static void OsslHealthAllow(IConfigSource cfg, string function)
        {
            var ossl = cfg.AddConfig("OSSL");
            ossl.Set("OSFunctionThreatLevel", "High");
            ossl.Set("Allow_" + function, "true");
        }

        /// A presence for a recording client, the way `SchedulerHarness.AddClient`
        /// makes one but with the client this set needs (SceneHelpers.cs
        /// 543-561).
        private static (ScenePresence Sp, OsslHealthClient Client) OsslHealthPresence(
            SchedulerHarness h, UUID id)
        {
            var agentData = SceneHelpers.GenerateAgentData(id);
            var client = new OsslHealthClient(agentData, h.Scene);
            return (SceneHelpers.AddScenePresence(h.Scene, client, agentData), client);
        }

        /// A vulnerable presence: `Invulnerable` defaults true (ScenePresence.cs
        /// 598) and its setter heals to 100 when set true (600-609), so only the
        /// false direction is used here.
        private static (ScenePresence Sp, OsslHealthClient Client) OsslHealthVulnerable(
            SchedulerHarness h, UUID id)
        {
            var (sp, client) = OsslHealthPresence(h, id);
            sp.Invulnerable = false;
            Require(sp.Health == 100f, "the vulnerable presence is not at 100: " + F(sp.Health));
            return (sp, client);
        }

        /// A solo prim in the scene at the recording's position, with the
        /// section's script rezzed into it on the section's own asset key.
        private static UUID OsslHealthRez(
            StringBuilder sb, SchedulerHarness h, UUID asset, UUID source, string script)
        {
            var part = new SceneObjectPart(
                OsslHealthOwner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity,
                Vector3.Zero)
            {
                Name = "ossl-health",
                UUID = source,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            Line(sb, "script " + OsslHealthScriptHash(script));
            UUID item = h.RezScript(script, asset);
            Require(
                h.Prim.Inventory.GetInventoryItem(item)?.AssetID == asset,
                "the item rezzed on another asset key");
            return item;
        }

        /// Pump until the deferred call returned and the script is `Waiting`, then
        /// a fixed window. No `EventTap`: a tap's `CheckRunning` throws on an
        /// event it did not see, and the two `RunAsync` calls post their
        /// completion from the scheduler's pool worker
        /// (PhloxExecutionScheduler.cs 3497), which is the one post here that
        /// crosses threads.
        private static void OsslHealthSettle(SchedulerHarness h, UUID item, string what)
        {
            Require(
                h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
                what + " did not settle: " + h.Diagnose(item));
            h.PumpFor(TimeSpan.FromMilliseconds(500));
        }

        /// Every said line from `from` on, with its channel, as hex.
        private static void WriteSaid(StringBuilder sb, SchedulerHarness h, int from)
        {
            for (int i = from; i < h.SaidOn.Count; i++)
            {
                var (channel, message) = h.SaidOn[i];
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            }
        }

        /// The healths the client was sent, in order.
        private static void OsslHealthWriteSends(StringBuilder sb, OsslHealthClient client)
        {
            Line(sb, "sends " + client.Sent.Count);
            foreach (float sent in client.Sent)
            {
                Line(sb, "send " + F(sent));
            }
        }

        private static string OsslHealthScriptHash(string source)
            => Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source)));

        private static string Bool(bool value) => value ? "true" : "false";

        // ── the scripts ───────────────────────────────────────────────────────

        private const string OsslHealthDamageScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osCauseDamage(\"{OsslHealthTargetText}\", 10.0);\n" +
            "        llSay(0, \"damage-called\");\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthHealingScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osCauseHealing(\"{OsslHealthTargetText}\", -50.0);\n" +
            "        llSay(0, \"healing-called\");\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthFloorScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osCauseHealing(\"{OsslHealthTargetText}\", -1000.0);\n" +
            "        llSay(0, \"healing-floor-called\");\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthSetScript50 =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osSetHealth(\"{OsslHealthTargetText}\", 50.0);\n" +
            "        llSay(0, \"set-health-called\");\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthSetScript0 =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osSetHealth(\"{OsslHealthTargetText}\", 0.0);\n" +
            "        llSay(0, \"set-health-zero-called\");\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthSetScript250 =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osSetHealth(\"{OsslHealthTargetText}\", 250.0);\n" +
            "        llSay(0, \"set-health-rise-called\");\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthRateScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osSetHealRate(\"{OsslHealthTargetText}\", 50.0);\n" +
            "        llSay(0, \"rate \" + (string)((integer)osGetHealRate(\"" +
            OsslHealthTargetText + "\")));\n" +
            $"        osSetHealRate(\"{OsslHealthTargetText}\", 250.0);\n" +
            "        llSay(0, \"rate \" + (string)((integer)osGetHealRate(\"" +
            OsslHealthTargetText + "\")));\n" +
            $"        osSetHealRate(\"{OsslHealthTargetText}\", -5.0);\n" +
            "        llSay(0, \"rate \" + (string)((integer)osGetHealRate(\"" +
            OsslHealthTargetText + "\")));\n" +
            "    }\n" +
            "}\n";

        private const string OsslHealthReadersScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"health \" + (string)((integer)osGetHealth(\"" +
            OsslHealthTargetText + "\")));\n" +
            "        llSay(0, \"health \" + (string)((integer)osGetHealth(\"" +
            OsslHealthAbsentText + "\")));\n" +
            "        llSay(0, \"health \" + (string)((integer)osGetHealth(\"not-a-uuid\")));\n" +
            "        llSay(0, \"health \" + (string)((integer)osGetHealth(\"" +
            OsslHealthZeroText + "\")));\n" +
            "        llSay(0, \"rate \" + (string)((integer)osGetHealRate(\"" +
            OsslHealthTargetText + "\")));\n" +
            "        llSay(0, \"rate \" + (string)((integer)osGetHealRate(\"" +
            OsslHealthAbsentText + "\")));\n" +
            "        llSay(0, \"rate \" + (string)((integer)osGetHealRate(\"not-a-uuid\")));\n" +
            "    }\n" +
            "}\n";

        /// The two gate sections share this script, and it calls `osSetHealRate`
        /// and not `osCauseDamage`: a refusal is only observable when the shim runs
        /// the body on the script thread, which `GateThreat`'s comment records. The
        /// `llSay` after the call is the witness that the body never returned, and
        /// the section's `heal-rate` line the witness that the store never ran.
        private const string OsslHealthGateScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            $"        osSetHealRate(\"{OsslHealthTargetText}\", 50.0);\n" +
            "        llSay(0, \"gate-not-reached\");\n" +
            "    }\n" +
            "}\n";
    }
}