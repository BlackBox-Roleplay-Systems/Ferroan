// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// map.txt: P4.F3.4's map recording (Q367): llMapDestination and both
// llMapBeacon forms on the pin's Phlox engine, recorded with a capturing
// client seated as the send's target, so the host call is on the record.
//
// The bodies under recording are LSLSystemAPI.cs 17500-17537 (llMapDestination)
// and 10548-10550 with 21478-21495 (the list and agent forms of llMapBeacon)
// at Pin10 (7dbaf74dd6d4c520d31875b7e37a31fade29323a). llMapDestination reads
// the detect record's key (17505-17509), or the object's owner when there is
// no detect and the group is an attachment (17510-17515 — the pin's fallback
// is m_host.OwnerID, and no wearer lookup it never makes); it sends
// SendScriptTeleportRequest with options 0 and no look_at (17522-17526),
// inside the NullReferenceException guard (17528-17533), and always sleeps
// 1 s (17537). The list form sleeps 1 s and sends nothing on purpose
// (10548-10550's own comment). The agent form parses the key, returns on a
// bad key or an absent or child agent, and logs — no packet and no sleep
// (21478-21495); the log is the pin's m_log line, which no harness surface
// here captures, and Ferroan's frame logs its own line instead
// (docs/found/Q367.md records the pair). The three agent sections are
// observably alike by that design, and each still records its own script.
//
// Every id the bodies read is distinct from every other one they could have
// read — the part's UUID, its owner, the toucher — and every section Requires
// its fields against the scene's own values rather than trusting the literal.
// The capturing client is a TestClient subclass whose SendScriptTeleportRequest
// is an explicit interface implementation: the interface member is what the
// body calls through, TestClient's own implementation throws
// NotImplementedException, and the pin's llMapDestination catches only
// NullReferenceException, so an uncaptured call would kill the script and
// fail the section loudly instead.
//
// The touch section drives the scene's own grab path (EventManager.
// TriggerObjectGrab into the engine's OnObjectGrab), so the engine builds the
// detect record itself — BuildTouchDetectParams and ConvertDetectParams,
// PhloxEngine.cs 1168-1189 and 2477-2510, as the detect recording's run does —
// and the section records the key the posted event carries, which is what the
// body reads and what the Rust replay posts back. The lanes wait
// (Program.LanesDrained) between the posts, as that recording's run does.
//
// The seven sections are the plan's list (PHASE4-FUNCTIONS-COMMS.md,
// P4.F3.4): the destination from a touch, from an attachment with no detect
// and with no target — 1000 ms each — and the three beacon cases: the list
// form's 1000 ms and no packet, and the agent form for a present avatar, a
// child and a bad key, each with no packet and no sleep. The Rust compare is
// crates/ferroan-scene/src/frame/tests/map_replay.rs, which replays every
// section on the Ferroan frame through the region-start path with a spy door.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class MapSet : RecordingSet
    {
        public override string Name => "map";

        public override string Record(string revision, bool yengine) => RunMap(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("dest-touch.lsl", MapTouchScript),
                ("dest-state.lsl", MapDestStateScript),
                ("beacon-list.lsl", MapBeaconListScript),
                ("beacon-agent.lsl", MapBeaconAgentScript),
                ("beacon-bad.lsl", MapBeaconBadScript),
            };
    }

    // ── The ids and the scene of the recording (Q367) ────────────────────────

    // The toucher, beside the shared prim (Source) and owner (Owner): the
    // attachment section's target is the owner, and the agent-beacon sections
    // seat the same agent as root and as a child.
    private static readonly UUID MapToucher = new("00000000-0000-0000-0000-000036700003");
    private const string MapBadKey = "not-a-key";
    private const string MapPrimName = "MapPrim";
    private const string MapSimName = "MapSim";
    private const string MapBeaconRegion = "BeaconRegion";
    private const string MapBeaconText = "beacon text";

    // The position the scripts name, whose three coordinates are not whole,
    // so the read-back Require compares binary fractions exactly, as the
    // instant-message recording's position is.
    private static readonly Vector3 MapAt = new(1.5f, 2.25f, 3.5f);
    private static readonly Vector3 MapBeaconAt = new(4.5f, 5.5f, 6.5f);

    // ── The scripts ──────────────────────────────────────────────────────────

    private const string MapDestCall =
        "        llMapDestination(\"" + MapSimName + "\", <1.5, 2.25, 3.5>, ZERO_VECTOR);\n";

    private static string MapTouchScript
        => "default {\n    touch_start(integer num_detected) {\n" + MapDestCall + "    }\n}\n";

    private static string MapDestStateScript
        => "default {\n    state_entry() {\n" + MapDestCall + "    }\n}\n";

    private static string MapBeaconListScript
        => "default {\n    state_entry() {\n        llMapBeacon(\"" + MapBeaconRegion + "\", <4.5, 5.5, 6.5>, []);\n    }\n}\n";

    private static string MapBeaconAgentScript
        => "default {\n    state_entry() {\n        llMapBeacon(\"" + MapToucher + "\", \"" + MapBeaconText + "\", <1, 0, 0>);\n    }\n}\n";

    private static string MapBeaconBadScript
        => "default {\n    state_entry() {\n        llMapBeacon(\"" + MapBadKey + "\", \"" + MapBeaconText + "\", <1, 0, 0>);\n    }\n}\n";

    // ── The client recorder and the rig ──────────────────────────────────────

    /// <summary>One teleport request the body sent through the target's
    /// client: SendScriptTeleportRequest's four fields (IClientAPI.cs 1426 at
    /// Pin10 — "lookat does nothing", the overload the body carries).</summary>
    private sealed record TeleportSend(string ObjectName, string SimName, Vector3 Position, int Options);

    /// <summary>
    /// The seated target's client for the recording: it takes the
    /// SendScriptTeleportRequest the llMapDestination body makes through
    /// IClientAPI and keeps all four fields. The capture is an explicit
    /// interface implementation because the body calls through the interface,
    /// and TestClient's own implementation throws: the body's
    /// NullReferenceException guard would not catch that, so a body that got
    /// here without the capture kills the script and fails the section.
    /// </summary>
    private sealed class MapClient : TestClient, IClientAPI
    {
        private readonly List<TeleportSend> m_teleports = [];

        public MapClient(AgentCircuitData a, Scene s) : base(a, s) { }

        void IClientAPI.SendScriptTeleportRequest(string objName, string simName, Vector3 pos, int options)
        {
            lock (m_teleports)
            {
                m_teleports.Add(new TeleportSend(objName, simName, pos, options));
            }
        }

        public IReadOnlyList<TeleportSend> Sent
        {
            get { lock (m_teleports) return m_teleports.ToArray(); }
        }
    }

    /// <summary>One section's rig: the harness, the part and its group, and
    /// the seated presence's capturing client when the section seats one.</summary>
    private sealed class MapRig : IDisposable
    {
        private readonly SchedulerHarness m_harness;

        public MapRig(SchedulerHarness harness, SceneObjectPart part, SceneObjectGroup group,
            MapClient? client, UUID? seat)
        {
            m_harness = harness;
            Harness = harness;
            Part = part;
            Group = group;
            Client = client;
            Seat = seat;
        }

        public SchedulerHarness Harness { get; }
        public SceneObjectPart Part { get; }
        public SceneObjectGroup Group { get; }
        public MapClient? Client { get; }
        public UUID? Seat { get; }

        public void Dispose() => m_harness.Dispose();
    }

    /// <summary>
    /// A harness for one section: the part every section rezzes into, the
    /// attachment flag the group carries, and the presence the section seats —
    /// with the capturing client when the section's send needs one, and plain
    /// when it does not. Each section builds its own, because the presences
    /// and the group's flag differ.
    /// </summary>
    private static MapRig MapRigCreate(bool yengine, UUID? seat, bool attachment, bool child, bool capture)
    {
        var harness = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(harness, yengine);
        Require(harness.Engine.Name == "InWorldz.Phlox", "the engine is " + harness.Engine.Name);

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = MapPrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        harness.Scene.AddNewSceneObject(group, false);
        if (attachment)
        {
            // The pin's own tests set the flag directly on the group
            // (SceneObjectSpinTests.cs 411, LlSetPosSharesPrimPositionTests.cs 50);
            // the attach path's other writes are not this row's.
            group.IsAttachment = true;
        }
        group.AbsolutePosition = PrimAt;
        Require(
            part.UUID == Source && part.OwnerID == Owner && part.Name == MapPrimName
                && SamePosition(part.AbsolutePosition, PrimAt) && group.IsAttachment == attachment,
            "the part is not what the recording says it is: " + part.AbsolutePosition);

        MapClient? client = null;
        if (seat is { } agent)
        {
            var acd = SceneHelpers.GenerateAgentData(agent);
            if (capture)
            {
                client = new MapClient(acd, harness.Scene);
                SceneHelpers.AddScenePresence(harness.Scene, client, acd);
            }
            else
            {
                SceneHelpers.AddScenePresence(harness.Scene, agent);
            }
            ScenePresence sp = harness.Scene.GetScenePresence(agent);
            Require(sp is not null, "the presence did not seat");
            if (child)
            {
                // Set on the seated presence after CompleteMovement turned it
                // into a root agent, the way the pin's tests set the flag.
                sp.IsChildAgent = true;
                Require(sp.IsChildAgent, "the presence is not a child agent");
            }
            else
            {
                Require(!sp.IsChildAgent, "the presence seated as a child agent");
            }
            if (capture)
            {
                Require(ReferenceEquals(sp.ControllingClient, client),
                    "the seated presence is not behind the recording's client");
            }
        }
        return new MapRig(harness, part, group, client, seat);
    }

    // ── The recording ────────────────────────────────────────────────────────

    private static string RunMap(string revision, bool yengine)
    {
        // The frozen clock the wake is read against, as the dialog recording
        // runs it: NextWakeup minus the clock is the wake, never a raw value.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        var sb = new StringBuilder();
        try
        {
            Line(sb, "pin " + revision);

            using (var rig = MapRigCreate(yengine, MapToucher, attachment: false, child: false, capture: true))
            {
                MapTouchSection(sb, rig, "dest-touch", MapTouchScript);
            }
            using (var rig = MapRigCreate(yengine, Owner, attachment: true, child: false, capture: true))
            {
                MapSleepSection(sb, rig, "dest-attachment", MapDestStateScript, expectSend: true);
            }
            using (var rig = MapRigCreate(yengine, null, attachment: false, child: false, capture: false))
            {
                MapSleepSection(sb, rig, "dest-no-target", MapDestStateScript, expectSend: false);
            }
            using (var rig = MapRigCreate(yengine, null, attachment: false, child: false, capture: false))
            {
                MapSleepSection(sb, rig, "beacon-list", MapBeaconListScript, expectSend: false);
            }
            using (var rig = MapRigCreate(yengine, MapToucher, attachment: false, child: false, capture: false))
            {
                MapQuietSection(sb, rig, "beacon-agent-present", MapBeaconAgentScript);
            }
            using (var rig = MapRigCreate(yengine, MapToucher, attachment: false, child: true, capture: false))
            {
                MapQuietSection(sb, rig, "beacon-agent-child", MapBeaconAgentScript);
            }
            using (var rig = MapRigCreate(yengine, null, attachment: false, child: false, capture: false))
            {
                MapQuietSection(sb, rig, "beacon-agent-bad-key", MapBeaconBadScript);
            }
        }
        finally
        {
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }

        return sb.ToString();
    }

    /// <summary>
    /// One llMapDestination section that sends: the run, the pump to the 1 s
    /// every path leaves, the capture delta, every field of the one request
    /// Required against the scene's own values, and the recording. The to-agent
    /// line names the seated presence the request went to — the detect record's
    /// key here — which is what the Rust replay's spy door compares.
    /// </summary>
    private static void MapSleepSection(
        StringBuilder sb,
        MapRig rig,
        string name,
        string script,
        bool expectSend)
    {
        int teleportsBefore = rig.Client?.Sent.Count ?? 0;
        int saidBefore = rig.Harness.SaidOn.Count;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap),
            "the call never slept in the " + name + " section: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = MapSleepRead(h, item);
        Require(state == "Sleeping", $"the {name} section left the script {state}, not Sleeping");
        Require(wake == "1000", $"the {name} section left wake {wake}, not 1000");

        int teleports = (rig.Client?.Sent.Count ?? 0) - teleportsBefore;
        Require(teleports == (expectSend ? 1 : 0),
            $"the {name} section sent {teleports} teleport requests, not {(expectSend ? 1 : 0)}");
        if (teleports == 1)
        {
            MapRequireSend(rig, name, teleportsBefore);
        }

        int saidCount = rig.Harness.SaidOn.Count - saidBefore;
        Require(saidCount == 0, $"the {name} section said {saidCount} lines, and the map bodies shout on none");

        Line(sb, "section " + name);
        MapSceneLine(sb, rig);
        Line(sb, "client " + (rig.Client is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sends " + teleports.ToString(CultureInfo.InvariantCulture));
        if (teleports == 1)
        {
            MapSendLines(sb, rig.Client!.Sent[teleportsBefore], rig.Seat!.Value);
        }
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// The touch section: the state_entry pump to Waiting, the scene's own grab
    /// path with the seated client as the toucher, the lanes waited, then the
    /// touch's own pump to the 1 s. The detect record the engine built is
    /// required and recorded — its key is the one the body reads and the replay
    /// posts back.
    /// </summary>
    private static void MapTouchSection(StringBuilder sb, MapRig rig, string name, string script)
    {
        int teleportsBefore = rig.Client?.Sent.Count ?? 0;
        int saidBefore = rig.Harness.SaidOn.Count;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.RunStateOf(item) == "Waiting", Cap),
            "the touch script did not finish state_entry: " + h.Diagnose(item));

        // The scene's own touch path, as the detect recording drives it:
        // EventManager.TriggerObjectGrab into the engine's OnObjectGrab
        // (PhloxEngine.cs 1115-1127), with real surface data so the record the
        // engine builds carries what the grab carried.
        var surface = new SurfaceTouchEventArgs
        {
            FaceIndex = 2,
            STCoord = new Vector3(0.25f, 0.75f, 0f),
            UVCoord = new Vector3(0.5f, 0.25f, 0f),
        };
        h.Scene.EventManager.TriggerObjectGrab(rig.Part.LocalId, rig.Part.LocalId, Vector3.Zero, rig.Client!, surface);
        LanesDrained(h.Engine);
        Require(
            tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap),
            "llMapDestination never slept in the " + name + " section: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = MapSleepRead(h, item);
        Require(state == "Sleeping", $"the {name} section left the script {state}, not Sleeping");
        Require(wake == "1000", $"the {name} section left wake {wake}, not 1000");

        // The 1 s sleep parks the handler mid-event (ScriptSleep, 17537) and the
        // frozen clock never wakes it, so the touch event never completes and a
        // completed-event read sees none: the record comes off the posted event
        // the tap saw, as the detect recording reads its own grab post — the
        // snapshot the scheduler leaves unchanged on the posted event.
        List<PostedEvent> touches = tap
            .Seen()
            .Where(evt => evt.EventType == SupportedEventList.Events.TOUCH_START)
            .ToList();
        Require(touches.Count == 1, $"the {name} section's tap saw {touches.Count} touch events, not one");
        DetectVariables[] detects = touches[0].DetectVars ?? Array.Empty<DetectVariables>();
        Require(detects.Length == 1,
            $"the {name} section's touch carries {detects.Length} detect records, not the grabber's one");
        Require(detects[0].Key == MapToucher.ToString(),
            $"the {name} section's detect key is {detects[0].Key}, not the toucher's");

        int teleports = (rig.Client?.Sent.Count ?? 0) - teleportsBefore;
        Require(teleports == 1, $"the {name} section sent {teleports} teleport requests, not one");
        MapRequireSend(rig, name, teleportsBefore);

        int saidCount = rig.Harness.SaidOn.Count - saidBefore;
        Require(saidCount == 0, $"the {name} section said {saidCount} lines, and the map bodies shout on none");

        Line(sb, "section " + name);
        MapSceneLine(sb, rig);
        Line(sb, "client " + (rig.Client is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "detect 0 key " + detects[0].Key);
        Line(sb, "sends " + teleports.ToString(CultureInfo.InvariantCulture));
        MapSendLines(sb, rig.Client!.Sent[teleportsBefore], MapToucher);
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// One agent-beacon section: the body sends nothing and sleeps nothing on
    /// every path — a present root agent takes the log line, the child and the
    /// bad key return before it — so the section records the state the plan's
    /// case leaves and Requires the silence.
    /// </summary>
    private static void MapQuietSection(StringBuilder sb, MapRig rig, string name, string script)
    {
        Require(rig.Client is null, $"the {name} section needs no capturing client");
        int saidBefore = rig.Harness.SaidOn.Count;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.RunStateOf(item) == "Waiting", Cap),
            "the beacon script left the script neither asleep nor Waiting: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = MapSleepRead(h, item);
        Require(state == "Waiting", $"the {name} section left the script {state}, not Waiting");
        Require(wake == "none", $"the {name} section left wake {wake}, not none");

        int saidCount = rig.Harness.SaidOn.Count - saidBefore;
        Require(saidCount == 0, $"the {name} section said {saidCount} lines, and the agent beacon shouts on none");

        Line(sb, "section " + name);
        MapSceneLine(sb, rig);
        Line(sb, "client " + (rig.Client is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sends 0");
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// The one request's fields against the scene's own values: the prim's
    /// name, the script's own sim name and position, and the body's options 0.
    /// The request went to the seated presence's own client — the capture
    /// keeps no agent id — and the section records the agent beside it.
    /// </summary>
    private static void MapRequireSend(MapRig rig, string name, int index)
    {
        TeleportSend send = rig.Client!.Sent[index];
        Require(send.ObjectName == rig.Part.Name,
            $"the {name} section's object-name is {send.ObjectName}, not the prim's");
        Require(send.SimName == MapSimName,
            $"the {name} section's sim-name is {send.SimName}, not the script's own");
        Require(SamePosition(send.Position, MapAt),
            $"the {name} section's position is {send.Position}, not the script's own");
        Require(send.Options == 0, $"the {name} section's options are {send.Options}, not the body's 0");
    }

    /// <summary>
    /// One captured request, its fields already Required, beside the agent it
    /// went to: the detect record's key in the touch section and the owner in
    /// the attachment section, which is what the Rust replay's spy door
    /// compares its request's target against.
    /// </summary>
    private static void MapSendLines(StringBuilder sb, TeleportSend send, UUID toAgent)
    {
        Line(sb, "tp to-agent " + toAgent);
        Line(sb, "tp object-name " + Hex(Encoding.UTF8.GetBytes(send.ObjectName ?? string.Empty)));
        Line(sb, "tp sim-name " + Hex(Encoding.UTF8.GetBytes(send.SimName ?? string.Empty)));
        Line(sb, "tp position " + V(send.Position));
        Line(sb, "tp options " + send.Options.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// The scene's own values one section ran against, read from the run rather
    /// than written down: the prim, its owner, its name, its position and the
    /// group's attachment flag.
    /// </summary>
    private static void MapSceneLine(StringBuilder sb, MapRig rig)
    {
        Line(sb, "scene prim " + rig.Part.UUID
             + " owner " + rig.Part.OwnerID
             + " name " + Hex(Encoding.UTF8.GetBytes(rig.Part.Name ?? string.Empty))
             + " at " + V(rig.Part.AbsolutePosition)
             + " attachment " + (rig.Group.IsAttachment ? "true" : "false"));
    }

    /// <summary>
    /// The script's wake and run state, as the dialog recording reads them: the
    /// wake is NextWakeup over the frozen clock, never a raw value, and "none"
    /// is the state that is not Sleeping.
    /// </summary>
    private static (string Wake, string State) MapSleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item)!;
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture), state);
    }
}