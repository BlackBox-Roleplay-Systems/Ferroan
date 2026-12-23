// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// camera-params.txt: Q480c's P4.G9.6c recording — the two follow-cam calls,
// `llSetCameraParams` and `llClearCameraParams` (LSLSystemAPI.cs 3637-3667 and
// 3669-3679 at Pin10 7dbaf74dd6), five sections on one Phlox engine, one
// harness each, over the one script every section rez's.
//
// The row's oracle clause is "each parameter code", and the walk's own
// code-9 mix-up is the thing a viewer sees, so the script's first call carries
// every LSL camera code 0 through 22 (`DefaultConstants.cs` 639-661) in one
// list, each paired with a value no other pair can be confused with
// (1000 + code). The pin's walk treats 9, 13 and 17 as vector rules (3654)
// and this list gives them floats, so the recording shows exactly which codes
// survive: 9, 13 and 17 are dropped and their values never reach a packet.
// The next four calls are the vector rules with vectors — 9, 13 and 17, which
// write type+1..type+3, and 1, the real `CAMERA_FOCUS_OFFSET`
// (`DefaultConstants.cs` 640) that the pin's comment at 3652-3653 names for 9
// but does not test, which is dropped. Then the wrong shapes the row names: a
// value that does not parse, an odd-length list, an unknown code, a negative
// code, an empty list, a type that does not parse, a thousands-separated text
// the invariant culture refuses, a repeated code, and a vector rule landing on
// a code an earlier pair already wrote. The last call is `llClearCameraParams`.
//
// The sections are the grant's legs, and the four refused ones are the
// recording's proof that neither call shouts — the pin runs no
// `ScriptShoutError` in either body (3641-3644, 3672-3677, and the comment at
// 3673-3674: "SL shouts an error there; Halcyon does not"), so every refused
// section asserts zero says on DEBUG_CHANNEL as well as zero sends:
//
// - no-grant: the zero granter and the empty mask. The setter's mask test
//   (3642) answers before the lookup, the clearer's zero-granter test (3675)
//   answers with it.
// - wrong-bit: the granter named with `PERMISSION_TAKE_CONTROLS` (4,
//   `SlConst.cs`) and no camera bit, a presence in the scene. Both calls answer
//   at the mask test.
// - left-region: the granter named with the camera bit, a presence added and
//   then the viewer closed — the pin's departure (`TestClient.Close` ->
//   `Scene.RemoveClient` -> the graph's `RemoveScenePresence`) — so the
//   lookup at 3643/3676 answers null.
// - child-agent: the granter named with the camera bit and a presence whose
//   `IsChildAgent` (ScenePresence.cs 1001, public and settable) the rig sets
//   before the pump. Both calls answer at 3644/3677, which is the leg the row
//   names as "a granter who is a root presence".
// - granted: the granter named with `PERMISSION_CONTROL_CAMERA` (2048,
//   `SlConst.cs` 213) and a root presence, so every call in the script reaches
//   the wire.
//
// The sends are observed on the viewer, not through the script: LSL cannot
// read a camera parameter back, and the whole of both bodies after the gate is
// the send. `TestClient.SendSetFollowCamProperties` (TestClient.cs 1250-1252)
// is an empty body and records nothing, so the rig's viewer is a `TestClient`
// subclass whose two explicit `IClientAPI` implementations record instead —
// `sp.ControllingClient` is typed `IClientAPI` (ScenePresence.cs 769), so the
// derived type's explicit implementations are what the pin's
// `sp.ControllingClient.SendSetFollowCamProperties` (3666) and
// `SendClearFollowCamProperties` (3678) dispatch to. The presence is added
// through the public `SceneHelpers.AddScenePresence(Scene, IClientAPI,
// AgentCircuitData)` overload (SceneHelpers.cs 543-562), the same four stages
// the one-argument form takes and the same `CompleteMovement` it ends with,
// with the recording client in place of the mock's. A recorder whose dispatch
// did not take would record nothing and the granted section's count assertion
// would fail the run, so the instrument is self-witnessing.
//
// The object id is recorded as a relation, not as a UUID. The harness's prim
// carries a random UUID (SchedulerHarness.cs 118, `UUID.Random()`), so a
// literal in the fixture would be noise the replay cannot reproduce; the rig
// instead requires every recorded send to name `h.Prim.UUID` — which is
// `m_host.ParentUUID`, the object's root, and equals the prim's own UUID
// because the harness's prim is its group's root — and writes `object root`.
// The replay compares Ferroan's packet against the root UUID of the part its
// own scene rezzes. The wire bytes themselves are the two pre-existing
// protocol fixtures `fixtures/oracle/packet/SetFollowCamProperties.bin` and
// `ClearFollowCamProperties.bin` — bytes `cargo xtask oracle generate` wrote
// from libopenmetaverse at the revision `fixtures/oracle/manifest.json` names,
// the OpenMetaverse build Tranquillity ships, and not captures from a running
// region — which the protocol's round-trip test already re-encodes and which
// this row's byte test rebuilds from a recorded pair.
//
// A parameter is recorded as `code=text@bits`, the text .NET's round-trip
// format writes under the invariant culture and the bits the wire carries.
// The bits are not decoration: .NET's NaN is `0xffc00000`, sign bit set, where
// Rust's is `0x7fc00000`, and the packet carries the bits (13114), so a port
// that answered Rust's NaN would send different bytes for a text the pin
// accepts.
//
// The ids are the recording's fixed ones, none of them used by another set:
// the granter, and each section's own item and asset pair derived from the
// section's ordinal — the loader's bytecode cache is a file keyed on the asset
// id under a folder every harness of this assembly shares, so every section
// carries its own pair (the README's rule for the sections of one set).
//
// The say count each section must hold is asserted at record time, as the
// camera getters' is, because Ferroan's replay compares the lines byte for
// byte and holds the counts as its expectation.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class CameraParamsSet : RecordingSet
    {
        public override string Name => "camera-params";

        public override string Record(string revision, bool yengine) =>
            RunCameraParams(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("camera-params.lsl", CamParamSource) };
    }

    // The recording's fixed ids: the granter every granted section hangs its
    // grant off, and each section's own item and asset pair derived from the
    // section's ordinal (the bytecode-cache rule). None is used by another set.
    private static UUID CamParamId(long low)
        => new("00000000-0000-0000-0000-" + low.ToString("x12", CultureInfo.InvariantCulture));

    private static readonly UUID CamParamGranter = CamParamId(0x480c_0021);

    /// <summary>The one script every section rez's: every camera code in one
    /// list, then the vector rules and the wrong shapes, then the clear, then
    /// the marker the pump waits for. Neither call answers anything, so the
    /// script says nothing about them and the recording carries the viewer's
    /// own account. The wrapper is the pin's own script shape — `RezScript`
    /// hands the source to the engine as it stands (`SchedulerHarness.cs`
    /// 258-267), so the statements have to sit in a `default` block's
    /// `state_entry` the way `CameraGetters.cs` 148-156 has them; bare
    /// statements do not compile, and the first generate run measured that
    /// (`docs/found/Q480c.md`).</summary>
    private static string CamParamSource =>
        "default\n{\n    state_entry()\n    {\n"
        + CamParamEveryCodes() + CamParamShapes()
        + "        llClearCameraParams();\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>The first call: every LSL camera code 0 through 22 in one
    /// list, each with a value of 1000 + code so no pair can be mistaken for
    /// another. The pin's walk takes 9, 13 and 17 as vector rules and drops a
    /// float there, so those three codes and their values are the ones the
    /// recording must not carry.</summary>
    private static string CamParamEveryCodes()
    {
        var sb = new StringBuilder("        llSetCameraParams([");
        for (int code = 0; code <= 22; code++)
        {
            if (code != 0)
                sb.Append(", ");
            sb.Append(code.ToString(CultureInfo.InvariantCulture))
                .Append(", ")
                .Append((1000 + code).ToString(CultureInfo.InvariantCulture));
        }
        sb.Append("]);\n");
        return sb.ToString();
    }

    /// <summary>The rest of the calls: the three vector rules the pin tests and
    /// the real `CAMERA_FOCUS_OFFSET` it does not, then the wrong types, the
    /// odd-length list, the unknown and negative codes, the empty list, the
    /// unparseable type, the grouping the invariant culture refuses, the
    /// repeated code and the vector rule over a code an earlier pair wrote.
    /// Every vector component is exactly representable in f32, so no recording
    /// line depends on a rounding the two runtimes could differ on.</summary>
    private static string CamParamShapes() => string.Concat(
        "        llSetCameraParams([9, <1.5, -2.25, 3.125>]);\n",
        "        llSetCameraParams([13, <4.5, -5.25, 6.125>]);\n",
        "        llSetCameraParams([17, <7.5, -8.25, 9.125>]);\n",
        "        llSetCameraParams([1, <10.5, -11.25, 12.125>]);\n",
        "        llSetCameraParams([0, \"NaN\"]);\n",
        "        llSetCameraParams([1, \"Infinity\"]);\n",
        "        llSetCameraParams([2, \"-Infinity\"]);\n",
        "        llSetCameraParams([3, \"abc\"]);\n",
        "        llSetCameraParams([4, 1, 5]);\n",
        "        llSetCameraParams([99, 7]);\n",
        "        llSetCameraParams([-1, 8]);\n",
        "        llSetCameraParams([]);\n",
        "        llSetCameraParams([\"x\", 9]);\n",
        "        llSetCameraParams([6, \"1,024\"]);\n",
        "        llSetCameraParams([7, 1, 7, 2]);\n",
        "        llSetCameraParams([10, 1, 9, <5.5, 6.5, 7.5>]);\n");

    /// <summary>One section of the run: the grant it runs under and the shape
    /// of the scene around it.</summary>
    private sealed class CamParamSection
    {
        public required string Name { get; init; }
        public required UUID Granter { get; init; }
        public required int Mask { get; init; }
        /// <summary>Whether the rig added the granter's presence.</summary>
        public required bool Presence { get; init; }
        /// <summary>Whether the rig closed the granter's viewer before the pump.</summary>
        public required bool Departed { get; init; }
        /// <summary>Whether the rig marked the granter's presence a child agent.</summary>
        public required bool Child { get; init; }
        /// <summary>How many `SetFollowCamProperties` the run must send.</summary>
        public required int Sets { get; init; }
        /// <summary>How many `ClearFollowCamProperties` the run must send.</summary>
        public required int Clears { get; init; }
    }

    private static List<CamParamSection> CamParamSections() => new()
    {
        new CamParamSection
        {
            Name = "no-grant",
            Granter = UUID.Zero,
            Mask = 0,
            Presence = false,
            Departed = false,
            Child = false,
            Sets = 0,
            Clears = 0,
        },
        new CamParamSection
        {
            Name = "wrong-bit",
            Granter = CamParamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_TAKE_CONTROLS,
            Presence = true,
            Departed = false,
            Child = false,
            Sets = 0,
            Clears = 0,
        },
        new CamParamSection
        {
            Name = "left-region",
            Granter = CamParamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_CONTROL_CAMERA,
            Presence = true,
            Departed = true,
            Child = false,
            Sets = 0,
            Clears = 0,
        },
        new CamParamSection
        {
            Name = "child-agent",
            Granter = CamParamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_CONTROL_CAMERA,
            Presence = true,
            Departed = false,
            Child = true,
            Sets = 0,
            Clears = 0,
        },
        new CamParamSection
        {
            Name = "granted",
            Granter = CamParamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_CONTROL_CAMERA,
            Presence = true,
            Departed = false,
            Child = false,
            // 17 setter calls and the one clearer call of the script, every one
            // of them reaching the wire: the grant is the pin's own bit and the
            // granter a root presence.
            Sets = 17,
            Clears = 1,
        },
    };

    /// <summary>
    /// The whole run: five sections, each on its own harness — the rez under
    /// the section's own fixed item and asset pair, the grant written on the
    /// rezzed item before the first pump (the rig's injection,
    /// ApiCallRig.Grant's shape), the recording viewer and its child-agent mark
    /// or departure, the pump to the marker, the counts asserted, and the
    /// viewer's own account of what the two calls sent.
    /// </summary>
    private static string RunCameraParams(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        int index = 0;
        foreach (CamParamSection section in CamParamSections())
        {
            index++;
            UUID item = CamParamId(0x480c_0100 + index);
            UUID asset = CamParamId(0x480c_0200 + index);
            using var h = CamParamHarness(yengine);
            UUID itemId = h.RezScript(CamParamSource, asset, item);
            Require(itemId == item, "the rez did not answer the section's item id");
            var self = h.Prim.Inventory.GetInventoryItem(item);
            Require(self != null, "the rezzed item is not the prim's");
            // The grant the section runs under, written the way the pin's own
            // rig writes it (ApiCallRig.Grant, ApiCallRig.cs 59-64): the two
            // public properties, before the engine's first pump runs
            // state_entry. Ferroan's setting half of the grant has no
            // production caller — the gap docs/found/Q480b.md records and
            // docs/found/Q480c.md carries — so the recording injects it.
            self.PermsGranter = section.Granter;
            self.PermsMask = section.Mask;

            CamParamRecorder recorder = null;
            if (section.Presence)
            {
                recorder = CamParamViewer(h, section.Granter);
                ScenePresence sp = h.Scene.GetScenePresence(section.Granter);
                Require(sp != null, "the granter is not in the scene after the run");
                Require(!sp.IsChildAgent, "the granter is a child agent before the rig marks one");
                if (section.Child)
                    sp.IsChildAgent = true;
            }
            if (section.Departed)
            {
                // The pin's departure: the viewer closes, the scene removes
                // the client and the graph drops the presence (Scene.cs
                // 4009-4129), so the lookup at 3643/3676 answers null.
                recorder.Close(false, false);
                Require(
                    h.Scene.GetScenePresence(section.Granter) == null,
                    "the departed granter is still in the scene");
            }

            Require(
                h.PumpUntil(
                    () => h.SaidOn.Any(s => s.Channel == 0 && s.Message == "done")
                        && h.RunStateOf(item) == "Waiting",
                    Cap),
                "the " + section.Name + " script did not say done: "
                    + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
            // A fixed window after it, as the camera getters' run takes, so a
            // send that comes later is recorded too.
            h.PumpFor(TimeSpan.FromMilliseconds(200));
            Require(h.RunStateOf(item) == "Waiting", $"the {section.Name} script is {h.RunStateOf(item)}");

            int said = h.SaidOn.Count(s => s.Channel == 0);
            Require(said == 1, $"the {section.Name} run said {said} channel-0 lines, not 1");
            int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
            Require(
                errors == 0,
                $"the {section.Name} run shouted {errors} times; neither body runs ScriptShoutError");

            Require(
                recorder is null ? section.Sets == 0 && section.Clears == 0
                    : recorder.Sets.Count == section.Sets
                        && recorder.Clears.Count == section.Clears,
                $"the {section.Name} run sent {recorder?.Sets.Count} sets and "
                    + $"{recorder?.Clears.Count} clears, not {section.Sets} and {section.Clears}");

            Line(sb, "section " + section.Name);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(CamParamSource))));
            Line(sb, "grant " + section.Granter + " " + section.Mask);
            Line(sb, "item " + item + " asset " + asset);
            if (section.Presence)
                Line(sb, "presence " + section.Granter);
            if (section.Child)
                Line(sb, "child-agent");
            if (section.Departed)
                Line(sb, "departed");
            if (recorder is not null)
            {
                // Every send named the harness's root prim, which is
                // `m_host.ParentUUID`: the rig required it at record time, so
                // the relation is the fact and the random UUID is not.
                Line(sb, "object root");
                for (int sent = 0; sent < recorder.Sets.Count; sent++)
                {
                    Require(
                        recorder.SetObjects[sent] == h.Prim.UUID,
                        "a set named " + recorder.SetObjects[sent] + ", not the root prim");
                    Line(sb, "set " + recorder.Sets[sent]);
                }
                foreach (UUID cleared in recorder.Clears)
                {
                    Require(cleared == h.Prim.UUID, "a clear named " + cleared + ", not the root prim");
                    Line(sb, "clear root");
                }
            }
            // The one `done` the script says, in emission order, as the camera
            // getters' sections carry theirs. A DEBUG_CHANNEL line cannot reach
            // here — the shout count is asserted above every section, and
            // neither body runs ScriptShoutError — so a channel other than 0
            // would be a say the replay has no line to compare against.
            foreach (var (channel, message) in h.SaidOn)
            {
                if (channel != 0)
                    throw new InvalidOperationException(
                        $"the {section.Name} script said on channel {channel}");
                Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
            }
        }

        return sb.ToString();
    }

    /// <summary>A harness for the follow-cam sections: the chat throttle's
    /// config and the ChatModule that records every llSay and every
    /// DEBUG_CHANNEL shout, as the camera getters' sections' is. The refused
    /// sections assert no shout, so the module is what would see one.</summary>
    private static SchedulerHarness CamParamHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>The granter's viewer: a recording client in place of the mock,
    /// added through the four-stage overload so the presence arrives a root
    /// agent exactly as the one-argument form makes it.</summary>
    private static CamParamRecorder CamParamViewer(SchedulerHarness h, UUID id)
    {
        AgentCircuitData agentData = SceneHelpers.GenerateAgentData(id);
        var recorder = new CamParamRecorder(agentData, h.Scene);
        ScenePresence sp = SceneHelpers.AddScenePresence(h.Scene, recorder, agentData);
        Require(sp != null, "the granter's presence was not added");
        Require(
            ReferenceEquals(sp.ControllingClient, recorder),
            "the presence's controlling client is not the recorder");
        return recorder;
    }

    /// <summary>A viewer that records the two follow-cam sends in place of the
    /// mock's empty bodies. `sp.ControllingClient` is typed `IClientAPI`
    /// (ScenePresence.cs 769), so these explicit implementations are what the
    /// pin's two send sites dispatch to; the base class's own public
    /// implementations stay reachable through a `TestClient` reference and are
    /// not what the body under test calls.</summary>
    private sealed class CamParamRecorder : TestClient, IClientAPI
    {
        /// <summary>Every `SetFollowCamProperties`, in emission order, as
        /// `code=text@bits` pairs separated by spaces.</summary>
        public readonly List<string> Sets = new();

        /// <summary>Every `SetFollowCamProperties`'s object id, in emission
        /// order, beside its pairs: the rig requires each to be the harness's
        /// root prim, the pin's `m_host.ParentUUID`.</summary>
        public readonly List<UUID> SetObjects = new();

        /// <summary>Every `ClearFollowCamProperties`'s object id, in emission
        /// order.</summary>
        public readonly List<UUID> Clears = new();

        public CamParamRecorder(AgentCircuitData agentData, Scene scene)
            : base(agentData, scene)
        {
        }

        void IClientAPI.SendSetFollowCamProperties(UUID objectID, SortedDictionary<int, float> parameters)
        {
            var sb = new StringBuilder();
            foreach (KeyValuePair<int, float> pair in parameters)
            {
                if (sb.Length != 0)
                    sb.Append(' ');
                sb.Append(pair.Key.ToString(CultureInfo.InvariantCulture))
                    .Append('=')
                    .Append(pair.Value.ToString("R", CultureInfo.InvariantCulture))
                    .Append('@')
                    .Append(BitConverter
                        .SingleToInt32Bits(pair.Value)
                        .ToString("x8", CultureInfo.InvariantCulture));
            }
            lock (Sets)
            {
                Sets.Add(sb.ToString());
                SetObjects.Add(objectID);
            }
        }

        void IClientAPI.SendClearFollowCamProperties(UUID objectID)
        {
            lock (Clears)
                Clears.Add(objectID);
        }
    }
}
