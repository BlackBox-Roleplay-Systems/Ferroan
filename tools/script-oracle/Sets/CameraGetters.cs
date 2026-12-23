// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// camera-getters.txt: Q480b's P4.G9.6b recording — the two camera getters,
// `llGetCameraPos` and `llGetCameraRot` (LSLSystemAPI.cs 2155-2170 and
// 2171-2186 at Pin10 7dbaf74dd6), four sections on one Phlox engine, one
// harness each. The row's oracle clause names the cases — the getters with
// and without PERMISSION_TRACK_CAMERA (SlConst.cs 220, the bit 1024) — and
// the dispatch adds the granter who has left the region; the sections carry
// all four:
//
// - no-grant: the zero granter and the empty mask. Both getters answer the
//   body's own zero — <0, 0, 0> and Quaternion.Identity — with no shout
//   (2157-2159, 2173-2175): the pin's null-item and zero-granter legs.
// - wrong-bit: the granter named on the item with PERMISSION_TAKE_CONTROLS
//   (4) and no camera bit, a presence in the scene with a driven camera the
//   gate must never read. Both getters run `ScriptShoutError` — the
//   "Script error: No permissions to track the camera" line on DEBUG_CHANNEL
//   (2160-2165, 2176-2181, the shout through ShoutError 658-662) — and
//   answer the zero. Two error lines, one per call, and both ahead of the
//   three says, because the script makes both calls before its first say:
//   the shout runs inside the call, before its answer.
// - left-region: the granter named with the camera bit, a presence added
//   with a driven camera, then the viewer's `Close` — the pin's departure
//   (`TestClient.Close` -> `Scene.RemoveClient` -> the graph's
//   `RemoveScenePresence`, Scene.cs 4009-4129) — before the pump. The gate
//   passes and `World.GetScenePresence` answers null (2166, 2182), so both
//   getters answer the zero with no shout: an implementation that kept the
//   last camera or read a body position would say the driven values here.
// - granted: the granter named with the camera bit, the granter's presence
//   added at one place with one driven camera, and a second viewer added at
//   another place with another driven camera and no grant. Both getters
//   answer the granter's camera — the position as the script's own
//   `(string)llGetCameraPos()` text and the rotation as the harness's
//   direct bit-exact read of `ScenePresence.CameraRotation` (639), which
//   the LSL side cannot say: Phlox exposes no quaternion components, so the
//   script says the rotation's `llRot2Axis` projection and the recording
//   carries the direct reads beside it (the rot set's shape). The second
//   viewer is what tells the granter's camera apart from any viewer's: the
//   answers below are the granter's fired center and axes, not the other's.
//
// The recording's lines, per section, in the run's order: `pin` once above
// them all; `section` the section's name; `engine` the engine that ran it;
// `script` the SHA-256 of the one script source every section rez's;
// `grant` the granter and mask the rig wrote on the rezzed item; `item` and
// `asset` the section's fixed id pair; `presence` the granter's id and
// place when the rig added one; `other` the second viewer's id and place in
// the granted section; `camera` the center and the three axes the rig fired
// on the granter when it drove one; `camera-other` the second viewer's
// fired camera; `departed` when the rig closed the granter's viewer before
// the pump; then, in the granted section only, `camera-pos` and
// `camera-rot` — the presence's `CameraPosition` and `CameraRotation` read
// directly after the run, in .NET round-trip text (the scale set's V()
// shape), the bits the replay compares Ferroan's kept camera state against;
// then every channel-0 say as a `said` line and every DEBUG_CHANNEL shout
// as an `error` line in emission order (the hex of the message's UTF-8
// bytes, as the controls set's are).
//
// The camera drive is the pin's own handler over the pin's own state: the
// rig invokes the presence's `HandleAgentCamerasUpdate`
// (ScenePresence.cs 3039-3059, subscribed from its constructor at 1237 by
// `RegisterToClientEvents`) by reflection with an `AgentUpdateArgs`
// carrying the fired center and axes — the instrument the real packet path
// rides, since that path raises `TestClient.OnAgentCameraUpdate`
// (TestClient.cs 129, declared and never raised by the mock; the only
// raiser in the tree is `LLClientView.cs` 8893). The handler stores the
// raw center into `CameraPosition`, and the axes — normalized on their
// copies, a struct's `Normalize()` writing nothing, TB86 — through
// `Util.Axes2Rot` into `CameraRotation`. The fired axes are unit basis
// vectors with signs, so the fired words and the stored words are the same
// bits on both sides of that question, and each drive `Require`s the
// presence's stored center and rotation against the fired ones so a
// drive whose handler did not store its words fails the run loudly
// instead of recording a default.
//
// The grants the rig writes are property writes on the rezzed item, the way
// the pin's own rig writes them (`ApiCallRig.Grant`, ApiCallRig.cs 59-64 —
// `TaskInventoryItem`'s public `PermsGranter`/`PermsMask`), before the
// engine's first pump runs `state_entry` (OnRezScript posts the load, it
// does not run it, PhloxEngine.cs 820-830): Ferroan's setting half of the
// grant has no production caller — the gap docs/found/Q480b.md records for
// the manager — so the recording injects it here and in the replay, and the
// row does not gate on the gap.
//
// The ids are the recording's fixed ones, none of them used by another set:
// the granter and the second viewer, and each section's own item and asset
// pair derived from the section's ordinal — the loader's bytecode cache is
// a file keyed on the asset id under a folder every harness of this
// assembly shares, so every section carries its own pair (the README's rule
// for the sections of one set). The harness's own prim carries a random
// UUID, so no part line is recorded; no answer here reads the part.
//
// The say and shout counts each section must hold are asserted at record
// time, as the controls set's are, because Ferroan's replay compares the
// lines byte for byte and holds the counts as its expectation.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class CameraGettersSet : RecordingSet
    {
        public override string Name => "camera-getters";

        public override string Record(string revision, bool yengine) =>
            RunCameraGetters(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("camera-getters.lsl", CamSource) };
    }

    // The recording's fixed ids: the granter every granted section hangs its
    // grant off and the second viewer beside it, and each section's own item
    // and asset pair derived from the section's ordinal (the
    // bytecode-cache rule). None of them is used by another set.
    private static UUID CamId(long low)
        => new("00000000-0000-0000-0000-" + low.ToString("x12", CultureInfo.InvariantCulture));

    private static readonly UUID CamGranter = CamId(0x480b_0021);
    private static readonly UUID CamOther = CamId(0x480b_0022);

    // The places: the granter's presence stands at one and the second
    // viewer at another, and each driven camera sits away from its
    // presence's place, so an answer that read a body position instead of
    // the camera says a different line.
    private static readonly Vector3 CamGranterAt = new(12.5f, 62f, 23f);
    private static readonly Vector3 CamOtherAt = new(-64.5f, 96.25f, 12.125f);

    // The fired cameras: unit basis axes with signs, exactly representable
    // in f32, so the pin's raw-axes `Axes2Rot` and Ferroan's normalized
    // `axes_to_rotation` compute the same bits. The first is a yaw quarter
    // turn, the second a pitch; both are far from identity and from each
    // other, and both centers are away from every presence's place.
    private static readonly Vector3 CamCenterA = new(101.25f, 202.5f, 33.75f);
    private static readonly Vector3 CamAtA = new(0f, 1f, 0f);
    private static readonly Vector3 CamLeftA = new(-1f, 0f, 0f);
    private static readonly Vector3 CamUpA = new(0f, 0f, 1f);

    private static readonly Vector3 CamCenterB = new(-88.75f, 12.5f, 240.25f);
    private static readonly Vector3 CamAtB = new(0f, 0f, 1f);
    private static readonly Vector3 CamLeftB = new(-1f, 0f, 0f);
    private static readonly Vector3 CamUpB = new(0f, 1f, 0f);

    // The one script every section rez's: read both getters, say the
    // position as the engine's own `(string)` text, say the rotation's
    // axis projection (Phlox exposes no quaternion components to say), and
    // say the marker the pump waits for.
    private const string CamSource =
        "default\n{\n    state_entry()\n    {\n"
        + "        vector cam_pos;\n"
        + "        rotation cam_rot;\n"
        + "        cam_pos = llGetCameraPos();\n"
        + "        cam_rot = llGetCameraRot();\n"
        + "        llSay(0, \"pos \" + (string)cam_pos);\n"
        + "        llSay(0, \"axis \" + (string)llRot2Axis(cam_rot));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    /// <summary>One section of the run: the grant it runs under, the shape
    /// of the scene around it, and the counts its run must hold.</summary>
    private sealed class CamSection
    {
        public required string Name { get; init; }
        public required UUID Granter { get; init; }
        public required int Mask { get; init; }
        /// <summary>Whether the rig added the granter's presence.</summary>
        public required bool Presence { get; init; }
        /// <summary>Whether the rig drove the granter's camera.</summary>
        public required bool Camera { get; init; }
        /// <summary>Whether the rig closed the granter's viewer before the pump.</summary>
        public required bool Departed { get; init; }
        /// <summary>Whether the granted section's second viewer rode along.</summary>
        public required bool Other { get; init; }
    }

    private static List<CamSection> CamSections() => new()
    {
        new CamSection
        {
            Name = "no-grant",
            Granter = UUID.Zero,
            Mask = 0,
            Presence = false,
            Camera = false,
            Departed = false,
            Other = false,
        },
        new CamSection
        {
            Name = "wrong-bit",
            Granter = CamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_TAKE_CONTROLS,
            Presence = true,
            Camera = true,
            Departed = false,
            Other = false,
        },
        new CamSection
        {
            Name = "left-region",
            Granter = CamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_TRACK_CAMERA,
            Presence = true,
            Camera = true,
            Departed = true,
            Other = false,
        },
        new CamSection
        {
            Name = "granted",
            Granter = CamGranter,
            Mask = global::Phlox.ScriptEngine.SlConst.PERMISSION_TRACK_CAMERA,
            Presence = true,
            Camera = true,
            Departed = false,
            Other = true,
        },
    };

    /// <summary>
    /// The whole run: four sections, each on its own harness — the rez under
    /// the section's own fixed item and asset pair, the grant written on the
    /// rezzed item before the first pump (the rig's injection,
    /// ApiCallRig.Grant's shape), the viewers and their driven cameras, the
    /// departure when the section carries one, the pump to the marker, the
    /// counts asserted, and the granted section's direct camera reads.
    /// </summary>
    private static string RunCameraGetters(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        int index = 0;
        foreach (CamSection section in CamSections())
        {
            index++;
            UUID item = CamId(0x480b_0100 + index);
            UUID asset = CamId(0x480b_0200 + index);
            using var h = CamHarness(yengine);
            UUID itemId = h.RezScript(CamSource, asset, item);
            Require(itemId == item, "the rez did not answer the section's item id");
            var self = h.Prim.Inventory.GetInventoryItem(item);
            Require(self != null, "the rezzed item is not the prim's");
            // The grant the section runs under, written the way the pin's own
            // rig writes it (ApiCallRig.Grant, ApiCallRig.cs 59-64): the two
            // public properties, before the engine's first pump runs
            // state_entry.
            self.PermsGranter = section.Granter;
            self.PermsMask = section.Mask;

            TestClient granter = null;
            ScenePresence sp = null;
            if (section.Presence)
            {
                granter = Viewer(h, section.Granter, CamGranterAt);
                sp = h.Scene.GetScenePresence(section.Granter);
                Require(sp != null, "the granter is not in the scene after the run");
                if (section.Camera)
                    CamDrive(granter, sp, CamCenterA, CamAtA, CamLeftA, CamUpA);
            }
            TestClient other = null;
            if (section.Other)
            {
                other = Viewer(h, CamOther, CamOtherAt);
                var otherSp = h.Scene.GetScenePresence(CamOther);
                Require(otherSp != null, "the second viewer is not in the scene");
                CamDrive(other, otherSp, CamCenterB, CamAtB, CamLeftB, CamUpB);
            }
            if (section.Departed)
            {
                // The pin's departure: the viewer closes, the scene removes
                // the client and the graph drops the presence (Scene.cs
                // 4103-4124's finally, the call at 4111), so the getter's
                // lookup answers null.
                granter.Close(false, false);
                Require(
                    h.Scene.GetScenePresence(section.Granter) == null,
                    "the departed granter is still in the scene");
            }

            if (!h.PumpUntil(
                    () => h.SaidOn.Any(s => s.Channel == 0 && s.Message == "done")
                        && h.RunStateOf(item) == "Waiting",
                    Cap))
                throw new InvalidOperationException(
                    $"the {section.Name} script did not say done: "
                    + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
            // A fixed window after it, as the controls run takes, so a line
            // that comes later is recorded too.
            h.PumpFor(TimeSpan.FromMilliseconds(200));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException($"the {section.Name} script is {h.RunStateOf(item)}");

            int said = h.SaidOn.Count(s => s.Channel == 0);
            if (said != 3)
                throw new InvalidOperationException(
                    $"the {section.Name} run said {said} channel-0 lines, not 3");
            int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
            int wantErrors = section.Name == "wrong-bit" ? 2 : 0;
            if (errors != wantErrors)
                throw new InvalidOperationException(
                    $"the {section.Name} run shouted {errors} times, not {wantErrors}");

            // The granted section's direct reads: the presence's two camera
            // words after the run, the bits the getters answered and the
            // replay compares Ferroan's kept camera state against.
            Vector3 readPos = default;
            Quaternion readRot = default;
            if (section.Other)
            {
                var after = h.Scene.GetScenePresence(section.Granter);
                Require(after != null, "the granter left the scene before the read");
                readPos = after.CameraPosition;
                readRot = after.CameraRotation;
                Require(
                    readPos.Equals(CamCenterA) && readRot.Equals(Util.Axes2Rot(CamAtA, CamLeftA, CamUpA)),
                    "the granter's camera words are not the fired ones after the run");
            }

            Line(sb, "section " + section.Name);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(CamSource))));
            Line(sb, "grant " + section.Granter + " " + section.Mask);
            Line(sb, "item " + item + " asset " + asset);
            if (section.Presence)
                Line(sb, "presence " + section.Granter + " at " + V(CamGranterAt));
            if (section.Other)
                Line(sb, "other " + CamOther + " at " + V(CamOtherAt));
            if (section.Camera)
                Line(sb, "camera " + V(CamCenterA) + " " + V(CamAtA) + " " + V(CamLeftA) + " " + V(CamUpA));
            if (section.Other)
                Line(sb, "camera-other " + V(CamCenterB) + " " + V(CamAtB) + " " + V(CamLeftB) + " " + V(CamUpB));
            if (section.Departed)
                Line(sb, "departed");
            if (section.Other)
            {
                Line(sb, "camera-pos " + V(readPos));
                Line(sb, "camera-rot " + F(readRot.X) + " " + F(readRot.Y) + " " + F(readRot.Z) + " " + F(readRot.W));
            }
            foreach (var (channel, message) in h.SaidOn)
            {
                if (channel == 0)
                    Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
                else if (channel == DebugChannel)
                    Line(sb, "error " + Hex(Encoding.UTF8.GetBytes(message)));
                else
                    throw new InvalidOperationException(
                        $"the {section.Name} script said on channel {channel}");
            }
        }

        return sb.ToString();
    }

    /// <summary>A harness for the camera sections: the chat throttle's
    /// config the said runs use and the ChatModule that records every llSay
    /// and every DEBUG_CHANNEL shout, as the controls sections' is.</summary>
    private static SchedulerHarness CamHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    // The pin's camera-update handler, invoked directly: the presence
    // subscribes to `TestClient.OnAgentCameraUpdate` from its constructor
    // (ScenePresence.cs 1237, the += at 1365) and the mock declares the
    // event (TestClient.cs 129) without ever raising it — the only raiser
    // in the tree is the real packet path (LLClientView.cs 8893,
    // `c.OnAgentCameraUpdate?.Invoke(c, c.m_thisAgentUpdateArgs)`) — and
    // the compiler's raise method is not reflectable off the built mock
    // (`EventInfo.GetRaiseMethod` answers null, measured), so the rig calls
    // the handler itself by reflection: the same instrument the controls
    // set's private `SendControlsToScripts` invoke is, whose in-pin
    // precedents are VehicleCrossingStateTests.cs 233 (the private-method
    // invoke) and PrimParamsSitCombatSoundTests.cs 199 (the public
    // `HandleAgentUpdate` called directly with an `AgentUpdateArgs`).
    private static readonly System.Reflection.MethodInfo CamUpdateHandler = typeof(ScenePresence)
        .GetMethod(
            "HandleAgentCamerasUpdate",
            System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)
        ?? throw new InvalidOperationException("ScenePresence declares no HandleAgentCamerasUpdate");

    /// <summary>One fired camera update on the granter's presence, through
    /// the pin's own handler invoked directly, then the presence's stored
    /// words required against the fired ones: a drive whose handler did
    /// not store its words fails the run here instead of recording a
    /// default.</summary>
    private static void CamDrive(
        TestClient client,
        ScenePresence sp,
        Vector3 center,
        Vector3 at,
        Vector3 left,
        Vector3 up)
    {
        var args = new AgentUpdateArgs
        {
            CameraCenter = center,
            CameraAtAxis = at,
            CameraLeftAxis = left,
            CameraUpAxis = up,
            Far = 96f,
        };
        CamUpdateHandler.Invoke(sp, new object?[] { client, args });
        Require(
            sp.CameraPosition.Equals(center),
            "the fired camera center did not reach the presence: " + sp.CameraPosition);
        Require(
            sp.CameraRotation.Equals(Util.Axes2Rot(at, left, up)),
            "the presence's camera rotation is not the fired axes' rotation");
    }
}