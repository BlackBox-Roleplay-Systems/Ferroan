// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q863: one normal within-grid lure acceptance, recorded at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
//
// The subject is the whole exchange the reference viewer's lure send produces,
// taken in one run: the 62 bytes packet 71 carries, and the ordered
// `TeleportStart` and `TeleportLocal` the pin's region answers it with. The two
// halves are the same exchange because the answer is driven from the recorded
// bytes. The program writes packet 71 with the pinned encoder, decodes those
// bytes again with the pinned decoder - the read
// `LLClientView.HandleTeleportLureRequest` (`LLClientView.cs` 12280-12287)
// makes - and hands what it read to the pin's own lure handler.
//
// What the program does, and where each piece comes from:
//
// - The request. `TeleportLureRequestPacket` from the package the pin
//   references (`UtopiaSkye.OpenMetaverse` 1.2.9, the library the reference
//   client's `AgentManager.TeleportLureRespond` sends through), with the four
//   fields its `InfoBlock` carries - `AgentID`, `SessionID`, `LureID`,
//   `TeleportFlags` - and `OpenMetaverse.TeleportFlags.ViaLure` (4), the flag a
//   lure send carries. `ToBytes()` writes the bytes recorded as
//   `fixtures/lure-acceptance/request.bin`. The agent and session are the
//   circuit's own, as `scene_call.rs`'s `Viewer::open` seats them, so the
//   recorded packet is the packet that circuit is logged in as.
// - The lure id. `Util.BuildFakeParcelID` (`Util.cs` 2497-2507) over the
//   region's own handle and the landing point inside it, which is what makes
//   this a within-grid request: `Util.ParseFakeParcelID` (2521-2528) reads the
//   handle and the three coordinates back, and `Util.CompareRegionHandles`
//   (455-467) puts the target inside the region, so
//   `EntityTransferModule.Teleport` (653-663) takes the within-region leg and
//   not `TeleportAgentToDifferentRegion`.
// - The handler. `LureModule.OnTeleportLureRequest` (`LureModule.cs` 192-201)
//   is the pin's: it parses the fake parcel id and calls
//   `Scene.RequestTeleportLocation` (`Scene.cs` 5430-5450) with `Vector3.Zero`
//   as the look direction and the request's own flags. The subscription that
//   installs it (`OnNewClient`, 110-115) is not run, because `RegionLoaded`
//   (73-93) disables the module without an `IMessageTransferModule` and this
//   rig loads none. The handler body and everything below it are the pin's.
// - The region. `SceneHelpers.SetupScene` builds a TestScene on BasicPhysics
//   and `AddScenePresence` (486-523) adds a root agent through the pin's login
//   sequence; `SceneHelpers.SetupSceneModules` (363-423) runs the
//   `EntityTransferModule` through `Initialise`, `AddRegion`, `RegionLoaded`
//   and `SetModuleInterfaces`, which is the rig `CrossingSampleAgeTests.cs`
//   289-302 uses. `SetupScene`'s x and y are the region's *map tile* and not
//   its world location: `RegionInfo.RegionLocX`'s setter scales by
//   `Constants.RegionSize` into the `WorldLocX` field (`RegionInfo.cs` 397-401)
//   and `RegionHandle` packs that world pair (426-430), so the rig's region sits
//   at world (256000, 256256) - the region `scene_call.rs` installs and the one
//   the recorded request names, so the answer lands inside it.
// - The viewer. `sp.ControllingClient` is replaced with a `DispatchProxy` that
//   records what the region sends, because the rig's `TestClient` keeps no
//   record of the teleport packets. The seam is `IClientAPI`, the interface
//   `EntityTransferModule` sends through (`SendTeleportStart` 752,
//   `SendLocalTeleport` 761); `LLClientView`'s own implementations pass the
//   flags, the position and the look direction through unchanged and set
//   `LocationID` 2 (`LLClientView.cs` 2242-2256, 2299-2306), so the recorded
//   figures are the figures the viewer would read off the wire.
// - A normal resident, and not the rig's default god. With no `OnIsGridGod`
//   handler registered `IsGridGod` answers true (`Scene.Permissions.cs`
//   897-910) and `EntityTransferModule.Teleport` folds `Godlike` (512) into the
//   flags (626-629). The rig registers a handler answering false, as
//   `PermissionsModule.cs` 256 does for a real region, so the recorded flags
//   are the request's own. `flying` and `allow-movement` are recorded beside
//   them: `TeleportAgentWithinRegion` adds `IsFlying` (8192) for a flying
//   presence (746-747) and `Teleport` refuses a frozen agent (656-661).
// - `look` is (1, 0, 0) because the handler passes `Vector3.Zero` and
//   `TeleportAgentWithinRegion` rewrites a near-zero pair to it (753-759). That
//   rewrite is the pin's, and it is why a lure and a script teleport that
//   carries no direction land the viewer looking the same way.
//
// The compare is Rust against C# (D150):
// `crates/ferroan-region/src/scene_call.rs` replays `request.bin` through the
// installed circuit and holds the viewer's ordered pair against these recorded
// figures, the flags, the landing position and the look direction among them.
// Nothing here runs Ferroan and no Ferroan round trip is a fixture.

using System.Globalization;
using System.Reflection;
using System.Text;

using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.Avatar.Lure;
using OpenSim.Region.CoreModules.Framework.EntityTransfer;
using OpenSim.Region.CoreModules.ServiceConnectorsOut.Simulation;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.LureAcceptanceOracle;

internal static class Program
{
    /// The circuit's own agent, as `scene_call.rs`'s `Viewer::open` seats it.
    private const string AgentId = "00000000-0000-0000-0000-000008630001";

    /// The circuit's own session, which the same `Viewer::open` expects.
    private const string SessionId = "00000000-0000-0000-0000-000008630002";

    /// The region's map tile, which is what `SceneHelpers.SetupScene`'s x and y
    /// arguments are. `RegionInfo.RegionLocX`'s setter scales by
    /// `Constants.RegionSize` (256, `Constants.cs` 46) into the `WorldLocX`
    /// field (`RegionInfo.cs` 397-401) and `RegionHandle` packs that world pair
    /// (426-430), so the rig's region sits at world (256000, 256256) - the same
    /// two figures `scene_call.rs`'s `OWN_WORLD_X`/`Y` hold, and the handle the
    /// Rust circuit installs. A world location that is not a multiple of 256 is
    /// one no `RegionInfo` can hold, which is why the recording names the tile
    /// and the rig's own world pair rather than a figure chosen to match.
    private const uint TileX = 1000;
    private const uint TileY = 1001;

    /// The landing point the lure names, and `scene_call.rs`'s `LEG_TARGET`.
    private const uint LandingX = 40;
    private const uint LandingY = 200;
    private const uint LandingZ = 30;

    /// One thing the region sent the viewer.
    private sealed record Sent(string Name, string Values);

    private static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine(
                "usage: LureAcceptanceOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        string directory = Path.GetFullPath(args[1]);
        try
        {
            // SceneHelpers loads the simulator service assemblies relative to the
            // working directory (the local teleport oracle's note applies here).
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            (byte[] request, string answer) = Capture(args[3]);
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "request.bin"), request, args[0]);
            Publish(Path.Combine(directory, "answer.txt"), answer, args[0]);
            Console.Out.Write(answer);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static (byte[] Request, string Answer) Capture(string revision)
    {
        UUID agent = UUID.Parse(AgentId);
        UUID session = UUID.Parse(SessionId);

        SceneHelpers helpers = new();
        TestScene scene = helpers.SetupScene("Unit test region", UUID.Random(), TileX, TileY);
        uint worldX = scene.RegionInfo.WorldLocX;
        uint worldY = scene.RegionInfo.WorldLocY;
        if (worldX != TileX * Constants.RegionSize || worldY != TileY * Constants.RegionSize)
        {
            throw new InvalidOperationException(
                $"the rig's region is at world ({worldX}, {worldY}), not the tile ({TileX}, {TileY}) "
                + $"scaled by {Constants.RegionSize}: the recorded request would name another region");
        }

        EntityTransferModule transfer = new();
        LocalSimulationConnectorModule connector = new();
        IConfigSource config = new IniConfigSource();
        IConfig modules = config.AddConfig("Modules");
        modules.Set("EntityTransferModule", transfer.Name);
        modules.Set("SimulationServices", connector.Name);
        SceneHelpers.SetupSceneModules(scene, config, connector, transfer);

        // A normal resident: `IsGridGod` answers true with no handler registered,
        // and `Teleport` would fold `Godlike` into the flags (the header's reason).
        scene.Permissions.OnIsGridGod += _ => false;

        ScenePresence presence = SceneHelpers.AddScenePresence(scene, agent);

        List<Sent> events = [];
        List<string> sent = [];
        IClientAPI viewer = Recorder.For<IClientAPI>((method, call) =>
            Answer(method, call, agent, session, scene, events, sent));

        // The viewer the acceptance is sent to. The rig's own `TestClient`
        // carried the login; this stands in for the wire from here on.
        presence.ControllingClient = viewer;

        // The request, encoded by the package the pin references.
        ulong handle = ((ulong)worldX << 32) | worldY;
        UUID lure = Util.BuildFakeParcelID(handle, LandingX, LandingY, LandingZ);

        uint requested = (uint)OpenMetaverse.TeleportFlags.ViaLure;
        TeleportLureRequestPacket packet = new();
        packet.Info.AgentID = agent;
        packet.Info.SessionID = session;
        packet.Info.LureID = lure;
        packet.Info.TeleportFlags = requested;
        byte[] request = packet.ToBytes();

        // Decoded again, the way the client stack reads it, so the answer below
        // is driven by the recorded bytes and not by the values above.
        int index = 0;
        TeleportLureRequestPacket read = new(request, ref index);
        if (index != request.Length)
        {
            throw new InvalidOperationException(
                $"the decoder stopped at {index} of the {request.Length} bytes it was given");
        }

        new LureModule().OnTeleportLureRequest(read.Info.LureID, read.Info.TeleportFlags, viewer);

        // The shape the exchange must have for the recording to mean anything:
        // one start, then one local, and nothing else sent to the viewer. A
        // refusal - a frozen agent, a target outside the region, an exception
        // under `Teleport` - answers `TeleportFailed` and lands here.
        if (events.Count != 2 || events[0].Name != "TeleportStart" || events[1].Name != "TeleportLocal")
        {
            throw new InvalidOperationException(
                "the rig did not answer one TeleportStart then one TeleportLocal; it sent: "
                + (events.Count == 0 ? "nothing" : string.Join(" | ", events.Select(e => e.Name))));
        }
        if (sent.Count != 0)
        {
            throw new InvalidOperationException(
                "the region sent the viewer something beside the pair: " + string.Join(",", sent));
        }

        string answer = Render(
            revision, scene, presence, handle, lure, requested, read, request.Length, events, sent);
        return (request, answer);
    }

    private static object Answer(
        MethodInfo method,
        object[] call,
        UUID agent,
        UUID session,
        Scene scene,
        List<Sent> events,
        List<string> sent)
    {
        switch (method.Name)
        {
            case "get_AgentId":
                return agent;
            case "get_Scene":
                return scene;
            case "get_Name":
                return "Lure acceptance";
            case "get_SessionId":
                return session;
            case "SendTeleportStart":
                events.Add(new Sent("TeleportStart", "flags " + ((uint)call[0])));
                return null;
            case "SendLocalTeleport":
                events.Add(new Sent(
                    "TeleportLocal",
                    "flags " + ((uint)call[2])
                    + " position " + Vector((Vector3)call[0])
                    + " look " + Vector((Vector3)call[1])));
                return null;
            case "SendTeleportFailed":
                events.Add(new Sent("TeleportFailed", "reason " + call[0]));
                return null;
        }

        if (method.Name.StartsWith("Send", StringComparison.Ordinal))
        {
            sent.Add(method.Name);
            return null;
        }

        // The event accessors answer nothing: the rig subscribes to none of them.
        if (method.Name.StartsWith("add_", StringComparison.Ordinal)
            || method.Name.StartsWith("remove_", StringComparison.Ordinal))
        {
            return null;
        }

        return method.ReturnType != typeof(void) && method.ReturnType.IsValueType
            ? Activator.CreateInstance(method.ReturnType)
            : null;
    }

    private static string Render(
        string revision,
        Scene scene,
        ScenePresence presence,
        ulong handle,
        UUID lure,
        uint requested,
        TeleportLureRequestPacket read,
        int requestLength,
        List<Sent> events,
        List<string> sent)
    {
        StringBuilder body = new();
        body.Append("# One normal within-grid lure acceptance, recorded at Pin10 in one run:\n");
        body.Append("# `request.bin` is the 62 bytes packet 71 carries, written by the pinned\n");
        body.Append("# OpenMetaverse encoder, and every figure below is what the pin's region\n");
        body.Append("# answered *those* bytes with - the program decodes them again and drives\n");
        body.Append("# `LureModule.OnTeleportLureRequest` from what it read.\n");
        body.Append("# Regenerate with `cargo xtask lure-acceptance generate`; verify with\n");
        body.Append("# `cargo xtask lure-acceptance verify`. See tools/lure-acceptance-oracle/README.md\n");
        body.Append("# for the rig and what it stands in for.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append("# Every line is `key value...` and `#` starts a comment.\n");
        Line(body, "agent", AgentId);
        Line(body, "session", SessionId);
        Line(body, "region-tile-x", scene.RegionInfo.RegionLocX);
        Line(body, "region-tile-y", scene.RegionInfo.RegionLocY);
        Line(body, "region-world-x", scene.RegionInfo.WorldLocX);
        Line(body, "region-world-y", scene.RegionInfo.WorldLocY);
        Line(body, "region-size-x", scene.RegionInfo.RegionSizeX);
        Line(body, "region-size-y", scene.RegionInfo.RegionSizeY);
        Line(body, "region-handle", scene.RegionInfo.RegionHandle);
        Line(body, "handle", handle);
        Line(body, "lure", lure);
        Line(body, "request-bytes", requestLength);
        Line(body, "request-flags", requested);
        Line(body, "request-flag-name", FlagName(requested));
        Line(body, "decoded-agent", read.Info.AgentID);
        Line(body, "decoded-session", read.Info.SessionID);
        Line(body, "decoded-lure", read.Info.LureID);
        Line(body, "decoded-flags", read.Info.TeleportFlags);
        Line(body, "decoded-flag-name", FlagName(read.Info.TeleportFlags));
        for (int index = 0; index < events.Count; index++)
        {
            Line(body, "event", (index + 1).ToString(CultureInfo.InvariantCulture), events[index].Name,
                events[index].Values);
        }

        Line(body, "sent-other", sent.Count == 0 ? "-" : string.Join(",", sent));
        Line(body, "flying", presence.Flying ? 1 : 0);
        Line(body, "grid-god", scene.Permissions.IsGridGod(presence.UUID) ? 1 : 0);
        Line(body, "allow-movement", presence.AllowMovement ? 1 : 0);
        Line(body, "presence-position", Vector(presence.AbsolutePosition));
        return body.ToString();
    }

    private static void Line(StringBuilder body, params object[] fields)
    {
        body.Append(string.Join(' ', fields.Select(field => field.ToString()))).Append('\n');
    }

    private static string FlagName(uint flags)
    {
        string name = Enum.GetName(typeof(OpenMetaverse.TeleportFlags), flags);
        return name is null ? "unnamed" : name;
    }

    private static string Vector(Vector3 value) =>
        string.Join(' ',
        [
            Float(value.X),
            Float(value.Y),
            Float(value.Z),
        ]);

    private static string Float(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    private static void Publish(string path, byte[] bytes, string action)
    {
        if (action == "generate")
        {
            File.WriteAllBytes(path, bytes);
            return;
        }

        if (!File.Exists(path))
        {
            throw new InvalidOperationException("missing " + path);
        }

        byte[] found = File.ReadAllBytes(path);
        if (!found.AsSpan().SequenceEqual(bytes))
        {
            throw new InvalidOperationException(path + " does not match this pin");
        }
    }

    private static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }

        if (!File.Exists(path))
        {
            throw new InvalidOperationException("missing " + path);
        }

        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
        {
            throw new InvalidOperationException(path + " does not match this pin");
        }
    }
}

/// The recording viewer: every call is answered here and nothing else runs.
/// Unknown calls fall through to a default value, so the path under it is the
/// pin's and not a transcription of it, and the `sent-other` line of the fixture
/// names anything else the region sent. Not `sealed`, because
/// `DispatchProxy.Create<T, TProxy>` generates a derived proxy type and refuses
/// a base it cannot derive from (`telehub-oracle`'s `InputProxy` is the same
/// shape).
public class Recorder : DispatchProxy
{
    private Func<MethodInfo, object[], object> read;

    public static T For<T>(Func<MethodInfo, object[], object> read) where T : class
    {
        T proxy = Create<T, Recorder>();
        ((Recorder)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method, args);
}