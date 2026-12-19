// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// damage-health.txt: Q474's (P4.G8.11) recording over Q572's damage door —
// `llSetDamage`, `llGetHealth`, `llAdjustDamage`, `llSetHealth` and `llDamage`
// beside the `on_damage` and `final_damage` events, and the health after each
// call, on a damage-enabled region and on one that is not.
//
// Ten sections, each its own harness so no section's worn script, presence or
// region setting can reach the next one:
//
//   scene              the defaults the sections below turn: `AllowDamage`
//                      false (RegionSettings.cs 148-153), a fresh presence's
//                      health, and `Invulnerable` true (ScenePresence.cs 598).
//   set-damage         a two-part linkset with the script on the CHILD. The
//                      write lands on the root, because `SceneObjectGroup.Damage`
//                      is `m_rootPart.Damage` (SceneObjectGroup.cs 2069-2074)
//                      and `PrimSetDamage` clamps to 0..100 (LSLSystemAPI.cs
//                      6708-6714); the child's own `m_damage` stays -1.0
//                      (SceneObjectPart.cs 359). Read back from C#, because
//                      nothing in LSL reads the value: the `PRIM_DAMAGE` rule
//                      is Q504's and `llDetectedDamage` is Q493's, neither
//                      merged.
//   set-damage-clamp-low / -high
//                      the clamp's two ends, -5.0 to 0 and 250.0 to 100.
//   get-health         the three answers and the two that are not: a present
//                      root agent's health, a key the engine's parser refuses,
//                      an absent presence — and the same presence answered -1
//                      while it is a child agent and its own health once it is
//                      not. `llGetHealth` carries no gate at all
//                      (LSLSystemAPI.cs 20124-20132), so it answers on a region
//                      whose `AllowDamage` is false.
//   damage-enabled     `AllowDamage` true, `llDamage(target, 10.0, 0)` from a
//                      plain prim and an adjusting `on_damage` on the worn
//                      attachment: 4.0 lands, so the health is 96.0, and
//                      `final_damage` follows the adjusted amount.
//   set-health         the absolute form, twice: 50.0 from 100.0 is a damage of
//                      50.0 and 75.0 from 50.0 is a damage of -25.0, which
//                      heals. `LSLSystemAPI.cs` 20157-20171 turns the health it
//                      is given into `sp.Health - health` and hands that to
//                      `ApplyDamage` as `TYPE_GENERIC`. No worn script here: an
//                      adjusting handler would rewrite the difference this
//                      section exists to land.
//   damage-disabled    `AllowDamage` false: the call is a silent no-op
//                      (LSLSystemAPI.cs 21741), so the worn script says nothing,
//                      the health does not move and no health is sent. Proven
//                      with a fixed window, never with a `PumpUntil` on a
//                      negative (SchedulerHarness.cs 582-583).
//   adjust-outside     `llAdjustDamage` outside a handler shouts
//                      `ShoutError` on DEBUG_CHANNEL (LSLSystemAPI.cs
//                      20146-20150, SlConst.cs 77), and the synchronous shim
//                      (SyscallShim.cs 6812-6818) means the script's own next
//                      line runs after it.
//   adjust-range       the two silent refusals inside a real handler — an index
//                      at the batch's length and a negative one
//                      (LSLSystemAPI.cs 20152-20153) — which leave the 10.0 to
//                      land unadjusted.
//
// The caller is never the script that answers. `RunAsync` parks the caller in
// `Status.Syscall` (SyscallShim.cs 1093-1095) and the scheduler removes a
// Syscall script from the run queue (PhloxExecutionScheduler.cs 1507-1510), so
// an `on_damage` posted to the caller is queued behind its own return, which
// comes after `ApplyDamage` — which is blocked in `done.Wait(500)`
// (PhloxEngine.cs 1888). A script that damages itself therefore forfeits its
// adjustment, exactly as `OnAvatarDamage`'s own comment says (1855), and the
// 500 ms is not a duration a recording can hold. So every damage section wears
// one script to answer and calls from a separate unworn prim.
//
// The order of the recorded says is the pin's and is deterministic: the worn
// script's `on_damage` runs during the wait, its `final_damage` is posted after
// the amount lands (PhloxEngine.cs 1906), and the caller's own return is not
// recorded — a say after `llDamage` would race the `final_damage` post for the
// scheduler's next pass, so the caller's completion is witnessed by its run
// state instead.
//
// Health is written from C# with `F` (the "R" round-trip form) and the script's
// own reads are cast to an integer in LSL, so no line of this recording depends
// on either engine's float-to-text formatting; the exact value has its own
// witness beside the cast. The cast is parenthesised, `(string)((integer)…)`,
// because the pin's front end takes a cast applied straight to another cast and
// Ferroan's does not — `(string)(integer)llGetHealth(…)` refuses to compile
// here with "syntax error, unexpected INTEGER", which
// [docs/found/Q474.md](../../../docs/found/Q474.md) records. The parentheses
// are redundant in both grammars, so the recorded values are the same either
// way and no case is weakened by them.
//
// The scripts are the fixtures' own, named by role rather than by section: the
// damager and the adjusting hud are the same source in three sections, and a
// file per role is what the replay reads.
//
// The Rust compare is
// crates/ferroan-scene/src/frame/tests/damage_health_replay.rs.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class DamageHealthSet : RecordingSet
    {
        /// A client that keeps every `SendHealth` the door makes. `TestClient`'s
        /// own is a plain non-virtual no-op (TestClient.cs 1151) reached through
        /// `IClientAPI`, so an explicit re-implementation on a subclass is the
        /// only form that intercepts it while keeping `IClientCore`.
        private sealed class HealthClient : TestClient, IClientAPI
        {
            public readonly List<float> Sent = new();

            public HealthClient(AgentCircuitData agentData, Scene scene)
                : base(agentData, scene) { }

            void IClientAPI.SendHealth(float health) => Sent.Add(health);
        }

        /// Ids this set names, chosen so no other set uses them. The block sits
        /// beside `damage`'s `57xx`.
        private static readonly UUID Owner = new("00000000-0000-0000-0000-000000005804");

        private const string TargetText = "00000000-0000-0000-0000-000000005801";
        private const string AbsentText = "00000000-0000-0000-0000-000000005802";
        private static readonly UUID Target = new(TargetText);
        private static readonly UUID Absent = new(AbsentText);
        private static readonly UUID LinkRoot = new("00000000-0000-0000-0000-000000005810");
        private static readonly UUID LinkChild = new("00000000-0000-0000-0000-000000005811");
        private static readonly UUID ClampLow = new("00000000-0000-0000-0000-000000005812");
        private static readonly UUID ClampHigh = new("00000000-0000-0000-0000-000000005813");
        private static readonly UUID Reader = new("00000000-0000-0000-0000-000000005814");
        private static readonly UUID Damager = new("00000000-0000-0000-0000-000000005815");
        private static readonly UUID Hud = new("00000000-0000-0000-0000-000000005816");
        private static readonly UUID Healer = new("00000000-0000-0000-0000-000000005817");
        private static readonly UUID Healer2 = new("00000000-0000-0000-0000-000000005818");
        private static readonly UUID Shouter = new("00000000-0000-0000-0000-000000005819");

        public override string Name => "damage-health";

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("damage-health-link-child.lsl", SetDamageScript),
                ("damage-health-clamp-low.lsl", ClampLowScript),
                ("damage-health-clamp-high.lsl", ClampHighScript),
                ("damage-health-reader.lsl", ReaderScript),
                ("damage-health-damager.lsl", DamageCallerScript),
                ("damage-health-hud.lsl", AdjustHudScript),
                ("damage-health-range-hud.lsl", RangeHudScript),
                ("damage-health-healer-50.lsl", SetHealthScript50),
                ("damage-health-healer-75.lsl", SetHealthScript75),
                ("damage-health-shouter.lsl", ShouterScript),
            };

        public override string Record(string revision, bool yengine)
        {
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine InWorldz.Phlox");
            Scene(sb, yengine);
            SetDamage(sb, yengine);
            SetDamageClamp(sb, yengine, "low", ClampLow, ClampLowScript);
            SetDamageClamp(sb, yengine, "high", ClampHigh, ClampHighScript);
            GetHealth(sb, yengine);
            DamageEnabled(sb, yengine);
            SetHealth(sb, yengine);
            DamageDisabled(sb, yengine);
            AdjustOutside(sb, yengine);
            AdjustRange(sb, yengine);
            return sb.ToString();
        }

        // ── the sections ──────────────────────────────────────────────────────

        /// The defaults, and the two gates every section below turns.
        private static void Scene(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section scene");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "allow-damage " + Bool(h.Scene.RegionInfo.RegionSettings.AllowDamage));
            var (sp, client) = Presence(h, Target);
            Line(sb, "health " + F(sp.Health));
            Line(sb, "invulnerable " + Bool(sp.Invulnerable));
            Require(client.Sent.Count == 0, "a fresh presence sent a health");
        }

        /// `llSetDamage` from the child of a two-part linkset. The script's host
        /// is the child and the write is the group's, which is the root's.
        private static void SetDamage(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section set-damage");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + ScriptHash(SetDamageScript));

            SceneObjectPart root = new(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = "link-root",
                UUID = LinkRoot,
            };
            SceneObjectPart child = new(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = "link-child",
                UUID = LinkChild,
            };
            SceneObjectGroup linkset = new(root);
            linkset.AddPart(child);
            h.Scene.AddNewSceneObject(linkset, false);
            linkset.AbsolutePosition = PrimAt;

            UUID item = h.RezScriptInto(child, SetDamageScript);
            Settle(h, item, 1, "the set-damage script");
            WriteSaid(sb, h, 0);
            Line(sb, "root-damage " + F(root.Damage));
            Line(sb, "child-damage " + F(child.Damage));
            Line(sb, "group-damage " + F(linkset.Damage));
            Require(root.LocalId != child.LocalId, "the linkset's two parts share a local id");
        }

        /// One end of `Math.Clamp(damage, 0f, 100f)` (LSLSystemAPI.cs 6712).
        private static void SetDamageClamp(StringBuilder sb, bool yengine, string end, UUID source, string script)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section set-damage-clamp-" + end);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + ScriptHash(script));

            SceneObjectPart part = Prim(h, "clamp-" + end, source);
            UUID item = h.RezScriptInto(part, script);
            Settle(h, item, 1, "the clamp-" + end + " script");
            WriteSaid(sb, h, 0);
            Line(sb, "root-damage " + F(part.ParentGroup.Damage));
        }

        /// `llGetHealth`'s three answers, and the child-agent turn.
        private static void GetHealth(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section get-health");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + ScriptHash(ReaderScript));
            Require(!h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region enabled damage");

            var (sp, client) = Vulnerable(h, Target);
            SceneObjectPart part = Prim(h, "reader", Reader);
            UUID item = h.RezScriptInto(part, ReaderScript);
            Settle(h, item, 3, "the reader script's entry");
            WriteSaid(sb, h, 0);

            // A child agent is answered -1 whatever its health is, and the same
            // presence answers its own health once it is a root agent again.
            sp.IsChildAgent = true;
            h.PostTouch(item);
            Settle(h, item, 4, "the reader script as a child agent");
            WriteSaid(sb, h, 3);
            sp.IsChildAgent = false;
            h.PostTouch(item);
            Settle(h, item, 5, "the reader script as a root agent");
            WriteSaid(sb, h, 4);
            Line(sb, "health " + F(sp.Health));
            Require(client.Sent.Count == 0, "llGetHealth sent a health");
        }

        /// `llDamage` from a plain prim against a worn script that adjusts.
        private static void DamageEnabled(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section damage-enabled");
            Line(sb, "engine " + h.Engine.Name);
            h.Scene.RegionInfo.RegionSettings.AllowDamage = true;
            Require(h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region did not enable damage");
            Line(sb, "allow-damage true");
            Line(sb, "script " + ScriptHash(AdjustHudScript));
            Line(sb, "script " + ScriptHash(DamageCallerScript));

            var (sp, client) = Vulnerable(h, Target);
            SceneObjectPart hud = Wear(h, sp, "hud", Hud);
            SceneObjectPart damager = Prim(h, "damager", Damager);
            UUID hudItem = h.RezScriptInto(hud, AdjustHudScript);
            UUID callerItem = h.RezScriptInto(damager, DamageCallerScript);
            PumpBoth(h, hudItem, callerItem);

            Touch(h, damager);
            Settle(h, callerItem, 3, "the damaging call");
            WriteSaid(sb, h, 0);
            Line(sb, "runstate " + h.RunStateOf(callerItem));
            Line(sb, "health " + F(sp.Health));
            WriteSends(sb, client);
        }

        /// `llSetHealth`'s absolute form, damaging once and healing once.
        private static void SetHealth(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section set-health");
            Line(sb, "engine " + h.Engine.Name);
            h.Scene.RegionInfo.RegionSettings.AllowDamage = true;
            Require(h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region did not enable damage");
            Line(sb, "allow-damage true");
            Line(sb, "script " + ScriptHash(SetHealthScript50));
            Line(sb, "script " + ScriptHash(SetHealthScript75));

            var (sp, client) = Vulnerable(h, Target);
            SceneObjectPart first = Prim(h, "healer", Healer);
            SceneObjectPart second = Prim(h, "healer2", Healer2);
            UUID firstItem = h.RezScriptInto(first, SetHealthScript50);
            UUID secondItem = h.RezScriptInto(second, SetHealthScript75);
            PumpBoth(h, firstItem, secondItem);

            Touch(h, first);
            SettleWaiting(h, firstItem, "the first llSetHealth");
            Line(sb, "health " + F(sp.Health));
            Line(sb, "runstate " + h.RunStateOf(firstItem));

            Touch(h, second);
            SettleWaiting(h, secondItem, "the second llSetHealth");
            Line(sb, "health " + F(sp.Health));
            Line(sb, "runstate " + h.RunStateOf(secondItem));
            WriteSends(sb, client);
        }

        /// `AllowDamage` false: the call never reaches the door.
        private static void DamageDisabled(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section damage-disabled");
            Line(sb, "engine " + h.Engine.Name);
            Require(!h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region enabled damage");
            Line(sb, "allow-damage false");
            Line(sb, "script " + ScriptHash(AdjustHudScript));
            Line(sb, "script " + ScriptHash(DamageCallerScript));

            var (sp, client) = Vulnerable(h, Target);
            SceneObjectPart hud = Wear(h, sp, "hud", Hud);
            SceneObjectPart damager = Prim(h, "damager", Damager);
            UUID hudItem = h.RezScriptInto(hud, AdjustHudScript);
            UUID callerItem = h.RezScriptInto(damager, DamageCallerScript);
            PumpBoth(h, hudItem, callerItem);
            int said = h.SaidOn.Count;

            Touch(h, damager);

            // A window that proves nothing happened stays a fixed window.
            h.PumpFor(TimeSpan.FromMilliseconds(500));
            Line(sb, "said-count " + (h.SaidOn.Count - said));
            Line(sb, "runstate " + h.RunStateOf(callerItem));
            Line(sb, "health " + F(sp.Health));
            WriteSends(sb, client);
        }

        /// `llAdjustDamage` outside a handler: the one case that shouts.
        private static void AdjustOutside(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section adjust-outside");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + ScriptHash(ShouterScript));

            var (sp, client) = Vulnerable(h, Target);
            SceneObjectPart part = Prim(h, "shouter", Shouter);
            UUID item = h.RezScriptInto(part, ShouterScript);
            Settle(h, item, 2, "the shouter script");
            WriteSaid(sb, h, 0);
            Line(sb, "health " + F(sp.Health));
            Require(client.Sent.Count == 0, "the refused adjust sent a health");
        }

        /// The two silent refusals inside a real handler.
        private static void AdjustRange(StringBuilder sb, bool yengine)
        {
            using SchedulerHarness h = Harness(yengine);
            Line(sb, "section adjust-range");
            Line(sb, "engine " + h.Engine.Name);
            h.Scene.RegionInfo.RegionSettings.AllowDamage = true;
            Require(h.Scene.RegionInfo.RegionSettings.AllowDamage, "the region did not enable damage");
            Line(sb, "allow-damage true");
            Line(sb, "script " + ScriptHash(RangeHudScript));
            Line(sb, "script " + ScriptHash(DamageCallerScript));

            var (sp, client) = Vulnerable(h, Target);
            SceneObjectPart hud = Wear(h, sp, "hud", Hud);
            SceneObjectPart damager = Prim(h, "damager", Damager);
            UUID hudItem = h.RezScriptInto(hud, RangeHudScript);
            UUID callerItem = h.RezScriptInto(damager, DamageCallerScript);
            PumpBoth(h, hudItem, callerItem);

            Touch(h, damager);
            Settle(h, callerItem, 4, "the adjusting call");
            WriteSaid(sb, h, 0);
            Line(sb, "runstate " + h.RunStateOf(callerItem));
            Line(sb, "health " + F(sp.Health));
            WriteSends(sb, client);
        }

        // ── the harness and the rig ───────────────────────────────────────────

        /// A harness per section: the chat config the said runs use, the
        /// ChatModule that records every llSay, and the local-id allocator pinned
        /// before anything below it is created (`Scene.cs` 870 reseeds it from
        /// `Random.Shared`, over the field's declared 720000 at `SceneBase.cs`
        /// 104).
        private static SchedulerHarness Harness(bool yengine)
        {
            var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
            RequireEngines(h, yengine);
            SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
            typeof(SceneBase)
                .GetField("m_lastAllocatedLocalId", BindingFlags.NonPublic | BindingFlags.Instance)!
                .SetValue(h.Scene, 720000);
            return h;
        }

        /// A presence for a recording client, the way `SchedulerHarness.AddClient`
        /// makes one but with the client this set needs (SceneHelpers.cs
        /// 543-561).
        private static (ScenePresence Sp, HealthClient Client) Presence(SchedulerHarness h, UUID id)
        {
            var agentData = SceneHelpers.GenerateAgentData(id);
            var client = new HealthClient(agentData, h.Scene);
            return (SceneHelpers.AddScenePresence(h.Scene, client, agentData), client);
        }

        /// A vulnerable presence: `Invulnerable` defaults true
        /// (ScenePresence.cs 598) and its setter heals to 100 when set true
        /// (600-609), so only the false direction is used here.
        private static (ScenePresence Sp, HealthClient Client) Vulnerable(SchedulerHarness h, UUID id)
        {
            var (sp, client) = Presence(h, id);
            sp.Invulnerable = false;
            Require(sp.Health == 100f, "the vulnerable presence is not at 100: " + F(sp.Health));
            return (sp, client);
        }

        /// A solo prim, in the scene and at the recording's position.
        private static SceneObjectPart Prim(SchedulerHarness h, string name, UUID source)
        {
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = name,
                UUID = source,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            return part;
        }

        /// A prim worn by `sp`, the way `AttachmentsModule.AttachToAgent` wears
        /// one (AttachmentsModule.cs 1145-1152): `GetAttachments()` enumerates
        /// `ScenePresence.m_attachments` and the only writer is `AddAttachment`
        /// (ScenePresence.cs 5858-5871), so the flags alone are not enough — and
        /// `PhloxEngine.AttachmentScripts` (1938-1956) enumerates exactly that
        /// list.
        private static SceneObjectPart Wear(SchedulerHarness h, ScenePresence sp, string name, UUID source)
        {
            SceneObjectPart part = Prim(h, name, source);
            SceneObjectGroup group = part.ParentGroup;
            group.AttachedAvatar = sp.UUID;
            group.AttachmentPoint = 1;
            group.IsAttachment = true;
            sp.AddAttachment(group);
            Require(sp.GetAttachments().Contains(group), "the worn prim is not in GetAttachments()");
            return part;
        }

        /// The scene's own touch path, as the other recording sets drive it
        /// (Link.cs 155-158): `EventManager.TriggerObjectGrab` into the engine's
        /// `OnObjectGrab`, with a client because
        /// `PhloxEngine.BuildTouchDetectParams` reads `remoteClient.AgentId`
        /// without a null check (PhloxEngine.cs 464).
        private static void Touch(SchedulerHarness h, SceneObjectPart part)
        {
            h.Scene.EventManager.TriggerObjectGrab(
                part.LocalId, part.LocalId, Vector3.Zero, NullClient.Create(), new SurfaceTouchEventArgs());
        }

        // ── the pumps and the writers ─────────────────────────────────────────

        /// Pump until `item` has said `says` lines and waits, then a fixed window
        /// so a line that comes later is recorded too. No `EventTap`: a tap's
        /// `CheckRunning` throws on an event it did not see, and an `on_damage`
        /// is posted from the door's thread-pool worker
        /// (PhloxExecutionScheduler.cs 3497), which is the one post here that
        /// crosses threads.
        private static void Settle(SchedulerHarness h, UUID item, int says, string what)
        {
            Require(
                h.PumpUntil(() => h.SaidOn.Count >= says && h.RunStateOf(item) == "Waiting", Cap),
                what + " did not settle: " + h.Diagnose(item));
            h.PumpFor(TimeSpan.FromMilliseconds(500));
        }

        /// The same wait where the script says nothing: the deferred call's
        /// return is the only thing that moves it out of `Syscall`.
        private static void SettleWaiting(SchedulerHarness h, UUID item, string what)
        {
            Require(
                h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
                what + " did not settle: " + h.Diagnose(item));
            h.PumpFor(TimeSpan.FromMilliseconds(500));
        }

        /// Pump both scripts of a section to `Waiting` before the touch, so the
        /// run's only pending work is the one the touch raises.
        private static void PumpBoth(SchedulerHarness h, UUID first, UUID second)
        {
            Require(
                h.PumpUntil(
                    () => h.RunStateOf(first) == "Waiting" && h.RunStateOf(second) == "Waiting", Cap),
                "a script never reached Waiting: " + h.Diagnose(first) + " / " + h.Diagnose(second));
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

        /// The healths the door sent, in order.
        private static void WriteSends(StringBuilder sb, HealthClient client)
        {
            Line(sb, "sends " + client.Sent.Count);
            foreach (float sent in client.Sent)
            {
                Line(sb, "send " + F(sent));
            }
        }

        private static string ScriptHash(string source)
            => Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source)));

        private static string Bool(bool value) => value ? "true" : "false";

        // ── the scripts ───────────────────────────────────────────────────────

        private const string SetDamageScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSetDamage(40.0);\n" +
            "        llSay(0, \"set-damage\");\n" +
            "    }\n" +
            "}\n";

        private const string ClampLowScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSetDamage(-5.0);\n" +
            "        llSay(0, \"clamp-low\");\n" +
            "    }\n" +
            "}\n";

        private const string ClampHighScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSetDamage(250.0);\n" +
            "        llSay(0, \"clamp-high\");\n" +
            "    }\n" +
            "}\n";

        /// The reader. Every health read is cast to an integer before the string
        /// conversion, so no line of the recording depends on either engine's
        /// float formatting; the exact value has its own `health` witness.
        private const string ReaderScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"target \" + (string)((integer)llGetHealth(\"" + TargetText + "\")));\n" +
            "        llSay(0, \"bad \" + (string)((integer)llGetHealth(\"not-a-key\")));\n" +
            "        llSay(0, \"absent \" + (string)((integer)llGetHealth(\"" + AbsentText + "\")));\n" +
            "    }\n" +
            "    touch_start(integer number)\n" +
            "    {\n" +
            "        llSay(0, \"touch \" + (string)((integer)llGetHealth(\"" + TargetText + "\")));\n" +
            "    }\n" +
            "}\n";

        /// The caller. `llDamage` is `RunAsync` (SyscallShim.cs 7168-7175), so
        /// this script parks until the door is through; it says nothing after the
        /// call, because a say there would race the `final_damage` post for the
        /// scheduler's next pass.
        private const string DamageCallerScript =
            "default\n{\n" +
            "    touch_start(integer number)\n" +
            "    {\n" +
            "        llDamage(\"" + TargetText + "\", 10.0, 0);\n" +
            "    }\n" +
            "}\n";

        /// The worn handler that adjusts: 10.0 in, 4.0 lands.
        private const string AdjustHudScript =
            "default\n{\n" +
            "    on_damage(integer number)\n" +
            "    {\n" +
            "        llSay(0, \"on_damage \" + (string)number);\n" +
            "        llAdjustDamage(0, 4.0);\n" +
            "        llSay(0, \"adjusted\");\n" +
            "    }\n" +
            "    final_damage(integer number)\n" +
            "    {\n" +
            "        llSay(0, \"final_damage \" + (string)number);\n" +
            "    }\n" +
            "}\n";

        /// The worn handler that refuses both indices and leaves the 10.0 to land.
        private const string RangeHudScript =
            "default\n{\n" +
            "    on_damage(integer number)\n" +
            "    {\n" +
            "        llSay(0, \"on_damage \" + (string)number);\n" +
            "        llAdjustDamage(1, 99.0);\n" +
            "        llSay(0, \"past-the-end\");\n" +
            "        llAdjustDamage(-1, 3.0);\n" +
            "        llSay(0, \"negative-index\");\n" +
            "    }\n" +
            "    final_damage(integer number)\n" +
            "    {\n" +
            "        llSay(0, \"final_damage \" + (string)number);\n" +
            "    }\n" +
            "}\n";

        private const string SetHealthScript50 =
            "default\n{\n" +
            "    touch_start(integer number)\n" +
            "    {\n" +
            "        llSetHealth(\"" + TargetText + "\", 50.0);\n" +
            "    }\n" +
            "}\n";

        private const string SetHealthScript75 =
            "default\n{\n" +
            "    touch_start(integer number)\n" +
            "    {\n" +
            "        llSetHealth(\"" + TargetText + "\", 75.0);\n" +
            "    }\n" +
            "}\n";

        /// `llAdjustDamage` at `state_entry`, where `RunningEvent` is null and the
        /// call shouts (LSLSystemAPI.cs 20146-20150). The shim is synchronous, so
        /// the line after it runs.
        private const string ShouterScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llAdjustDamage(0, 5.0);\n" +
            "        llSay(0, \"after\");\n" +
            "    }\n" +
            "}\n";
    }
}