// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q949: what the pinned server does with each answer to a landmark or a map
// lookup. This closes the row Q916 left open. Q916's fixture recorded the
// landmark and home teleports and the teleport offers, but its input came from
// the expected reply: a row said what the viewer was told and not which answer
// of the asset or grid service produced it, so a replay could agree with the
// recording without ever asking a service. Every case here holds the answer.
//
// Every case runs the pin's own code end to end, on the presence oracle's rig:
// a real LLClientView over a TestLLUDPServer that is never started, on a
// SceneHelpers scene, with the pin's own EntityTransferModule, ServiceThrottleModule
// and LocalSimulationConnectorModule added through SceneHelpers.SetupSceneModules
// and both viewers announced through the scene's own EventManager, which is what
// subscribes EntityTransferModule.OnNewClient (538-539) and
// ServiceThrottleModule.OnNewClient (102-105). The request enters through
// LLClientView.ProcessInPacket, the packet table dispatches it the way the
// server does -- TeleportLandmarkRequest (65) is Async and runs on the client's
// own m_asyncPacketProcess JobEngine, RegionHandleRequest (309) is synchronous
// and queues on the throttle module's engine -- and then the pinned handler
// runs: HandleTeleportLandmarkRequest (LLClientView.cs 10709-10755) with
// FindAssetInUserAssetServer (10763-10774) behind it, AssetLandmark.InternData
// (AssetLandmark.cs 64-113), EntityTransferModule.RequestTeleportLandmark
// (1643-1668), TeleportHome (1679-1757), Scene.RequestTeleportLocation
// (5430-5451), EntityTransferModule.Teleport (612-694) and
// TeleportAgentWithinRegion (702-777), or ServiceThrottleModule
// .OnRegionHandleRequest (107-134).
//
// The answer comes back off the outbox. TestLLUDPServer.SendPacket (62-67)
// overrides the real one and records the packet with its throttle category and
// does not call the base, so one channel carries TeleportFailed,
// RegionIDAndHandleReply, TeleportStart, TeleportLocal and the RegionHandleReply
// a map lookup answers with, each with the category the pinned send path chose.
// SendMapBlock is the exception: it builds its buffer by hand and goes to the
// three-argument SendUDPPacket (2119-2215, the send at 2209), which is not
// virtual. The override's BuffersSent (73-80) sits on the five-argument overload
// instead, and no path this rig runs calls that one, so the buffer is read out of
// the client's own outbox by reflection, and a case that answers a missing
// destination with a MapBlock row is recorded in both channels and not in one.
//
// One send path reaches neither channel, and it is why the rig's server has a
// socket: the region handshake CompleteMovement makes (ScenePresence.cs 2439,
// LLClientView.cs 930-1050) goes out on ThrottleOutPacketType.Unknown, which is
// -1 and not 0 (ThrottleOutPacketType.cs 33), so it has no outbox among the
// client's eight (LLUDPClient.cs 156, 513-529) and SendUDPPacket's fall-through
// sends it straight to the socket (LLUDPServer.cs 921, OpenSimUDPBase.SyncSend
// 343-357), where a never-started server has none and m_udpSocket is null (67).
// The rig seeds a bound send-only socket into that private field so the handshake
// completes; StartInbound (201-258) would bind and then start a receive task, and
// this server is meant never to have started.
//
// The three services are the pin's own interfaces reached through the pin's own
// StubProxy (Tests/OpenSim.Tests.Common/Helpers/StubProxy.cs, which implements
// any interface at run time), because IGridService has 64 members and
// IAssetService 11 and neither can be hand-stubbed. They are installed by
// reflection into the four fields the handlers read -- Scene.m_AssetService
// (335), Scene.m_GridService (338), Scene.m_GridUserService (347) and
// LLClientView.m_assetService (392, set at 528 from RequestModuleInterface) --
// and not by RegisterModuleInterface, because SceneBase.RegisterModuleInterface
// refuses to replace a list that is already non-empty (407-419) and
// RequestModuleInterface answers the first entry (493-499), so a stub registered
// on the scene would sit behind the SceneHelpers connector and never be asked.
// The two asset legs are told apart by arity and not by seat: Get(id) is the
// view's own asset service (10717) and Get(id, url, false) is the circuit's
// AssetServerURI service behind FindAssetInUserAssetServer (10763-10774), which
// reads the circuit data the rig registered under the scene's own circuit code.
//
// A throw from a service is recorded as an answer, and it is the interesting
// one. Neither HandleTeleportLandmarkRequest nor RequestTeleportLandmark
// catches, so the exception leaves the handler and JobEngine.ProcessRequests
// (JobEngine.cs 246-252) catches it, logs it and carries on. The observable
// outcome of a throwing service is therefore silence -- the same as a guard the
// handler took on its own -- and the call log is what tells the two apart. That
// is why every case records the calls the pin made and not only the packets.
//
// The world is built once and reset between cases: the outbox lists, the stub
// answers, the circuit's ServiceURLs, the presence's IsInTransit and the view's
// IsActive. EntityTransferModule.Teleport clears its own state machine in a
// finally (694-697), so no case inherits another's transit state.
//
// Each case is settled in two waits on the engine the packet's own work runs on
// -- the client's for door 65, ServiceThrottleModule's for door 309. The queue
// is first waited down to nothing, which says the pin's job has been taken by a
// worker, and a sentinel job is then queued on it and waited on with a timeout,
// because a sentinel that never fires is the difference between a measured
// silence and a job still running. The order is the whole point. QueueJob spawns
// a second worker while m_numberThreads is below both the concurrency and the
// queue length (JobEngine.cs 193-197), and ServiceThrottleModule builds its
// engine with concurrency 2 (52) while LLClientView builds m_asyncPacketProcess
// with the default 1 (555). A sentinel queued behind the pin's job on the
// two-worker engine can be taken by that second worker and fire before the job
// has run, and the call the pin's job was to log lands in the next case's record
// instead. Queued behind an empty queue it cannot: the spawn condition fails,
// the worker that exists takes the sentinel after the job it was already
// running, and its firing proves the case's work finished.
//
// Three things are not observable here and are recorded as such. The MTU split,
// the sequence number and the appended acks are inside LLUDPServer.SendPacket,
// which the override replaces. The cross-region leg stops at
// TeleportAgentToDifferentRegion's first guard (795-816), because going further
// needs a destination search, a caps URL and a second region -- and what the leg
// is asked at that guard is recorded, since Q949's review found the first
// recording carrying the arguments of GetRegionByPosition and not its null
// result, so a replay could restate the miss the guard produces without ever
// asking. And the pin's log lines are not captured: JobEngine's own "Job ...
// failed" line is the one that would name a swallowed throw, and the call log
// carries that instead.
//
// One consequence is worth stating because it decides what the replay can
// witness. EntityTransferModule.RequestTeleportLandmark 1660 chooses between
// the landmark's offset and the landmark's position by asking whether the
// handle's world location falls inside the grid row's box, and for a region
// whose handle packs its own world location the two answers send the same
// position: the offset is (handleWorldX - rowX + positionX, ...) and inside a
// 256-metre box that is the position itself. The two branches therefore
// converge at the packet, and only a row wider than a region separates them,
// which is what the varregion case is for. Util.CompareRegionHandles' own rows
// under compareRegionHandles carry the measurement this door cannot make.

using Nini.Config;
using System.Collections.Concurrent;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Text;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Framework.Monitoring;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Framework.EntityTransfer;
using OpenSim.Region.CoreModules.Framework.ServiceThrottle;
using OpenSim.Region.CoreModules.ServiceConnectorsOut.Simulation;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
using GridRegion = OpenSim.Services.Interfaces.GridRegion;

/// <summary>
/// The landmark and map lookup answers, recorded from the pinned handler.
/// See the file header for the rig and for what it cannot see.
/// </summary>
static class LookupRig
{
    // ── The world's fixed identities ─────────────────────────────────────────

    const string SceneName = "LandmarkLookupOracle";
    const uint TileX = 1000;
    const uint TileY = 1000;

    /// The rig's own region, which is the fixture's: tile (1000,1000) is world
    /// (256000,256000) and its handle is Program.Handle, the same handle the
    /// decode section's identity rows carry. Asserted at open, not assumed.
    static readonly UUID Region = UUID.Parse(Program.Region);
    static readonly UUID Other = UUID.Parse("00000000-0000-4000-8000-00000000094f");
    static readonly UUID Away = UUID.Parse("00000000-0000-4000-8000-00000000094d");
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000949");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-00000000094a");
    static readonly UUID AbsentAgent = UUID.Parse("00000000-0000-4000-8000-00000000094b");
    static readonly UUID AbsentSession = UUID.Parse("00000000-0000-4000-8000-00000000094c");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    /// The circuit code SceneHelpers.GenerateCommonAgentData writes (466). The
    /// view is built over the same one, because FindAssetInUserAssetServer asks
    /// the circuit manager for the circuit the *view* carries.
    const uint CircuitCode = 123;

    const string UserAssetServer = "http://asset.example:9000/";
    const int TimeoutSeconds = 30;

    const string DoorLandmark = "teleportLandmarkRequest";
    const string DoorRegionHandle = "regionHandleRequest";

    // ── The recording ────────────────────────────────────────────────────────

    public static Facts Measure()
    {
        var facts = new Facts
        {
            Scene = SceneName,
            Region = Program.Region,
            RegionHandle = Program.U64Bits(Program.Handle),
            AssetTypeId = (int)(sbyte)AssetType.Landmark,
            TextureTypeId = (int)(sbyte)AssetType.Texture,
            Mtu = LLUDPServer.MTU,
            CircuitCode = CircuitCode.ToString(CultureInfo.InvariantCulture),
            UserAssetServer = UserAssetServer,
        };
        facts.World = WorldFacts();

        using var world = World.Open(facts);
        foreach (Spec spec in Specs())
        {
            world.Reset(spec);
            Packet request = world.Request(spec);
            string input = Wire(request);
            LLClientView driving = spec.Presence == "absent" ? world.AbsentView : world.View;
            driving.ProcessInPacket(request);
            Settle(spec.Door == DoorRegionHandle ? world.ThrottleJobs : driving.m_asyncPacketProcess);
            facts.Cases.Add(world.Record(spec, input));
        }

        return facts;
    }

    static string WorldFacts() =>
        "A SceneHelpers scene at tile ("
        + TileX.ToString(CultureInfo.InvariantCulture) + ","
        + TileY.ToString(CultureInfo.InvariantCulture)
        + "), one root presence for the viewer and a second viewer with no presence, one "
        + "TestLLUDPServer over both that is never started, the pin's EntityTransferModule, "
        + "ServiceThrottleModule and LocalSimulationConnectorModule added through "
        + "SceneHelpers.SetupSceneModules, and Scene.Permissions.OnIsGridGod answered false "
        + "so the viewer is a resident and not the rig's default god.";

    // ── The cases ────────────────────────────────────────────────────────────

    /// The landmark text InventoryAccessModule.GenerateLandmark writes
    /// (309-312), which the decode section's first row records byte for byte.
    static string LandmarkText(UUID regionId, string position, ulong handle, string gatekeeper)
    {
        var builder = new StringBuilder();
        builder.Append("Landmark version 2\n");
        builder.Append("region_id ").Append(regionId).Append('\n');
        builder.Append("local_pos ").Append(position).Append('\n');
        builder.Append("region_handle ").Append(handle.ToString(CultureInfo.InvariantCulture)).Append('\n');
        if (gatekeeper is not null)
            builder.Append("gatekeeper ").Append(gatekeeper).Append('\n');
        return builder.ToString();
    }

    /// An asset answer: what the service is told to give, and whether it gives
    /// it, gives nothing, or throws.
    static Leg Found(string type, string text) => new() { Kind = "found", Type = type, DataKind = "text", Text = text };

    static Leg FoundNull(string type) => new() { Kind = "found", Type = type, DataKind = "null" };

    static Leg Missing() => new() { Kind = "absent" };

    static Leg Throwing(string type) => new() { Kind = "throws", Type = type, DataKind = "text" };

    /// The grid row: its world location and its box. GridRegion holds no handle
    /// of its own -- RegionHandle is Util.UIntsToLong over RegionLocX and
    /// RegionLocY (IGridService.cs 496-499) -- so the location is the whole of
    /// the address, and it is what the seven-argument CompareRegionHandles
    /// subtracts (Util.cs 484-496) and what RequestTeleportLandmark hands on to
    /// Teleport as the destination.
    static RegionRow Row(UUID id, string name, ulong handle, int locX, int locY, int sizeX, int sizeY) => new()
    {
        RegionId = id.ToString(),
        RegionName = name,
        RegionHandleBits = handle.ToString("x16", CultureInfo.InvariantCulture),
        RegionLocX = locX,
        RegionLocY = locY,
        RegionSizeX = sizeX,
        RegionSizeY = sizeY,
    };

    static RegionRow OwnRow() => Row(Region, SceneName, Program.Handle, 256000, 256000, 256, 256);

    /// A row one tile east of the rig's, whose handle packs that world pair.
    static RegionRow FarRow() => Row(Other, "FarRegion", EastHandle, 256256, 256000, 256, 256);

    /// A third region, two tiles east and one north, so that the two cases which
    /// reach TeleportAgentToDifferentRegion's first guard ask for different world
    /// positions: EntityTransferModule's own m_notFoundLocationCache (2703) is a
    /// field of the module and outlives a case, so two cases with the same world
    /// position would ask once and log once, and the second case's call log would
    /// depend on the first having run.
    static RegionRow AwayRow() => Row(Away, "AwayRegion", AwayHandle, 256512, 256256, 256, 256);

    static readonly ulong EastHandle = (256256UL << 32) | 256000UL;
    static readonly ulong AwayHandle = (256512UL << 32) | 256256UL;

    /// A handle whose world location is half a tile east of the rig's: inside the
    /// rig's own 256-metre box, but not at its origin.
    static readonly ulong HalfHandle = (256128UL << 32) | 256000UL;

    static GridUserRow HomeUser(UUID homeRegion, string position, string lookAt) => new()
    {
        UserId = Agent.ToString(),
        HomeRegionId = homeRegion.ToString(),
        HomePositionBits = Program.Bits(Vector3Parse(position)),
        HomeLookAtBits = Program.Bits(Vector3Parse(lookAt)),
    };

    static Vector3 Vector3Parse(string text)
    {
        string[] parts = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length != 3)
            throw new InvalidOperationException("a position is three numbers: " + text);
        return new Vector3(
            float.Parse(parts[0], CultureInfo.InvariantCulture),
            float.Parse(parts[1], CultureInfo.InvariantCulture),
            float.Parse(parts[2], CultureInfo.InvariantCulture));
    }

    static List<Spec> Specs()
    {
        var specs = new List<Spec>();

        void Add(Spec spec) => specs.Add(spec);

        // The landmark text every asset answer below carries unless the row says
        // otherwise: the rig's own region, a position inside it, the rig's own
        // handle.
        const string Here = "Landmark version 2\nregion_id 6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f\nlocal_pos 40 200 30\nregion_handle 1099511628032000\n";
        const string Malformed = "Landmark version 2\nlocal_pos 40 200 30\nregion_handle 1099511628032000\n";

        // ── Door 65, a landmark ──────────────────────────────────────────────

        Add(new Spec
        {
            Name = "landmark-here",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Landmark", Here),
            Region = OwnRow(),
            Note = "The offset branch at 1662: the handle's world location is the row's, the "
                + "position is inside the box, so the offset the branch computes is the position "
                + "and the teleport lands within the region.",
        });

        Add(new Spec
        {
            Name = "landmark-offset-not-position",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Landmark", LandmarkText(Region, "10 20 30", HalfHandle, null)),
            Region = Row(Region, SceneName, Program.Handle, 256000, 256000, 512, 512),
            Note = "The one case the two branches at RequestTeleportLandmark 1660 and 1666 send "
                + "differently. The branch asks CompareRegionHandles about the LANDMARK's handle "
                + "against the ROW's location and size, and a 512-metre row whose box reaches "
                + "half a tile east of its own origin puts the landmark's handle inside it: the "
                + "offset comes back as the landmark's position moved 128 metres east, (138,20,30), "
                + "and that is what Scene.RequestTeleportLocation is handed. The handle handed on "
                + "is the ROW's, not the landmark's, so Teleport's own CompareRegionHandles against "
                + "the scene's 256-metre RegionInfo still finds the same region and the avatar "
                + "stays here: TeleportLocal carries 138,20,30. A port that sends the landmark's "
                + "position instead lands the viewer 128 metres west of where it recorded.",
        });

        Add(new Spec
        {
            Name = "landmark-far",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Landmark", LandmarkText(Other, "40 200 30", EastHandle, null)),
            Region = FarRow(),
            Note = "The destination is another region: the landmark's handle is one tile east and "
                + "the row's box is 256, so Teleport's CompareRegionHandles against the scene's own "
                + "RegionInfo (654) is false and the cross-region leg runs. It stops at its first "
                + "guard (795-796), because the module's GetRegionContainingWorldLocation (2706-2722) "
                + "reduces the world position to a grid corner and asks GetRegionByPosition, whose "
                + "answer this case records as null: \"The region you tried to teleport to was not "
                + "found\", and the MapBlock buffer that marks the tile offline, which goes out "
                + "through SendUDPPacket and is recorded in buffers and not in sent.",
        });

        Add(new Spec
        {
            Name = "landmark-wrong-type",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Texture", Here),
            Region = OwnRow(),
            Note = "AssetLandmark(AssetBase) reads no Type field: it takes FullID, Name, Type and "
                + "CreatorID into the base and InternData reads only Data. A texture carrying "
                + "landmark text teleports, and the recording shows the type is not consulted on "
                + "the success leg.",
        });

        Add(new Spec
        {
            Name = "landmark-malformed",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Landmark", Malformed),
            Region = OwnRow(),
            Note = "No region_id line, so InternData throws FormatException at 108 inside the "
                + "try at 10742 and the handler answers the second sentence. The catch wraps the "
                + "constructor and nothing after it.",
        });

        Add(new Spec
        {
            Name = "landmark-malformed-wrong-type",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Texture", Malformed),
            Region = OwnRow(),
            Note = "The same throw under a type the pin never reads, which is what shows the "
                + "failure leg also ignores the type.",
        });

        Add(new Spec
        {
            Name = "landmark-null-data",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = FoundNull("Landmark"),
            Region = OwnRow(),
            Note = "A null Data reaches InternData 66 as string.Empty, which has no region_id, so "
                + "it throws and the handler answers the second sentence. EntityTransferModule's "
                + "own \"lm.Data == null || lm.Data.Length == 0\" guard at 1645 is therefore "
                + "unreachable from this door: every asset that survives the constructor carries "
                + "bytes, and every asset that does not was caught at 10743 first.",
        });

        Add(new Spec
        {
            Name = "landmark-missing",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Missing(),
            UserAsset = Missing(),
            Region = OwnRow(),
            Note = "Both legs answer null: the circuit carries an AssetServerURI, so "
                + "FindAssetInUserAssetServer asks the scene's asset service through the three-argument "
                + "Get at 10770 and that answers null too, so the handler logs at 10729 and sends the "
                + "first sentence at 10730. The call log shows both legs.",
        });

        Add(new Spec
        {
            Name = "landmark-user-asset-server",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            AssetServerUri = true,
            Asset = Missing(),
            UserAsset = Found("Landmark", Here),
            Region = OwnRow(),
            Note = "The view's own service answers null, the circuit carries an AssetServerURI, so "
                + "FindAssetInUserAssetServer asks the scene's asset service through the three-argument "
                + "Get and the teleport proceeds. The two legs are told apart by arity alone.",
        });

        Add(new Spec
        {
            Name = "landmark-no-asset-server-uri",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            AssetServerUri = false,
            Asset = Missing(),
            UserAsset = Found("Landmark", Here),
            Region = OwnRow(),
            Note = "The circuit's ServiceURLs are empty, so FindAssetInUserAssetServer returns null "
                + "at 10773 without asking the scene's asset service at all: the second leg holds an "
                + "answer and is never called, which the call log shows. The first sentence, not the "
                + "second.",
        });

        Add(new Spec
        {
            Name = "landmark-asset-throws",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Throwing("Landmark"),
            Region = OwnRow(),
            Note = "The service throws at 10717, outside the try, so the exception leaves "
                + "HandleTeleportLandmarkRequest and JobEngine.ProcessRequests catches it. Silence, "
                + "and the call log is the only witness that a leg was asked at all.",
        });

        Add(new Spec
        {
            Name = "landmark-region-not-found",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Landmark", Here),
            Region = null,
            Note = "The asset decodes and the grid row is null, so RequestTeleportLandmark answers "
                + "\"Landmark region not found\" at 1656 -- the sentence the sourceText section "
                + "reads out of EntityTransferModule.cs 1656 rather than runs.",
        });

        Add(new Spec
        {
            Name = "landmark-grid-throws",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Asset = Found("Landmark", Here),
            Region = null,
            RegionThrows = true,
            Note = "GetRegionByUUID throws and nothing between it and the packet engine catches, so "
                + "the handler's own \"Landmark region not found\" is never reached: silence, not a "
                + "failure sentence. The connector the rig replaced is what would have caught it "
                + "(GridServicesConnector 243-248).",
        });

        Add(new Spec
        {
            Name = "landmark-in-transit",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Presence = "root-transit",
            Asset = Found("Landmark", Here),
            Region = OwnRow(),
            Note = "The presence guard at 1649, after the asset was read and before the grid was "
                + "asked: the call log shows the asset leg and nothing else.",
        });

        Add(new Spec
        {
            Name = "landmark-no-presence",
            Door = DoorLandmark,
            LandmarkId = Program.AssetId,
            Presence = "absent",
            Asset = Found("Landmark", Here),
            Region = OwnRow(),
            Note = "The same guard from the other side: a viewer the scene holds no presence for. "
                + "The asset is still read first, because 10717 precedes the hand-off at 10754.",
        });

        // ── Door 65, home: LandmarkID zero ───────────────────────────────────

        Add(new Spec
        {
            Name = "home-here",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            GridUser = HomeUser(Region, "10 20 30", "0 1 0.5"),
            Region = OwnRow(),
            Note = "The home leg asks no asset service at all and returns at 10751 before 10717. "
                + "TeleportHome's row is the scene's own region, so the teleport lands within it "
                + "carrying SetLastToTarget | ViaHome.",
        });

        Add(new Spec
        {
            Name = "home-grid-user-null",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            GridUser = null,
            Region = OwnRow(),
            Note = "GetGridUserInfo answers null at 1727 and the viewer is told \"Your home region "
                + "not found\".",
        });

        Add(new Spec
        {
            Name = "home-not-set",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            GridUser = HomeUser(UUID.Zero, "10 20 30", "0 1 0.5"),
            Region = OwnRow(),
            Note = "A grid user whose HomeRegionID is nil answers \"Home set not\" at 1738 -- the "
                + "pin's own wording, recorded as it is written.",
        });

        Add(new Spec
        {
            Name = "home-region-not-found",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            GridUser = HomeUser(Other, "10 20 30", "0 1 0.5"),
            Region = null,
            Note = "A home region the grid does not hold answers \"Home region not found\" at 1749, "
                + "a third sentence one guard further on.",
        });

        Add(new Spec
        {
            Name = "home-destination-gone",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            GridUser = HomeUser(Away, "10 20 30", "0 1 0.5"),
            Region = AwayRow(),
            Note = "The home row is held and its handle packs a world location two tiles east and "
                + "one north, so Teleport runs and the cross-region leg stops at the same first "
                + "guard the landmark's far row reaches: the failure sentence and a MapBlock buffer "
                + "for a different tile. The two cases share the guard and not the grid call, "
                + "because the module's not-found cache is keyed on the world position and the two "
                + "positions differ, so both ask GetRegionByPosition and both log it.",
        });

        Add(new Spec
        {
            Name = "home-grid-user-throws",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            GridUser = null,
            GridUserThrows = true,
            Note = "The throw leaves TeleportHome uncaught and the packet engine swallows it, so a "
                + "home lookup whose user service is down is silence and not \"Your home region "
                + "not found\".",
        });

        Add(new Spec
        {
            Name = "home-in-transit",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            Presence = "root-transit",
            GridUser = HomeUser(Region, "10 20 30", "0 1 0.5"),
            Region = OwnRow(),
            Note = "IsInTransit at 1715, before the user service is asked, answers \"Already "
                + "processing a teleport\".",
        });

        Add(new Spec
        {
            Name = "home-no-presence",
            Door = DoorLandmark,
            LandmarkId = UUID.Zero,
            Presence = "absent",
            GridUser = HomeUser(Region, "10 20 30", "0 1 0.5"),
            Region = OwnRow(),
            Note = "The first guard at 1702 from the other side. The viewer's own request takes the "
                + "silent half of it: the alert at 1706 is written only when the requesting client "
                + "is not the agent, and here it is.",
        });

        // ── Door 309, the map lookup ─────────────────────────────────────────

        Add(new Spec
        {
            Name = "map-here",
            Door = DoorRegionHandle,
            RegionId = Region,
            Region = OwnRow(),
            Note = "The row is held and its handle is not zero, so the throttle module answers on "
                + "ThrottleOutPacketType.Land -- the category LLClientView.SendRegionHandle (3833) "
                + "chooses and the sourceText section records as a category rather than a sentence.",
        });

        Add(new Spec
        {
            Name = "map-unknown",
            Door = DoorRegionHandle,
            RegionId = Other,
            Region = null,
            Note = "A region the grid does not hold: the null test at 128 fails and nothing goes "
                + "out. Silence is the answer, and a viewer waiting for the reply waits.",
        });

        Add(new Spec
        {
            Name = "map-zero-handle",
            Door = DoorRegionHandle,
            RegionId = Other,
            Region = Row(Other, "ZeroHandleRegion", 0UL, 0, 0, 256, 256),
            Note = "The row is held and its handle is zero, which the same test at 128 refuses. "
                + "A handle is derived from the row's location, so a zero handle is a row at the "
                + "world origin and not a row with a field left out: the row answered, and the "
                + "destination is nowhere. A held row and a zero handle are two different answers "
                + "that reach one silence.",
        });

        Add(new Spec
        {
            Name = "map-grid-throws",
            Door = DoorRegionHandle,
            RegionId = Other,
            Region = null,
            RegionThrows = true,
            Note = "The throw happens inside the queued action, on the throttle module's engine, "
                + "and JobEngine.ProcessRequests catches it there. Silence.",
        });

        Add(new Spec
        {
            Name = "map-client-inactive",
            Door = DoorRegionHandle,
            RegionId = Region,
            Active = false,
            Region = OwnRow(),
            Note = "The client's own IsActive, read at 109 before the grid is asked and again at "
                + "127: a viewer that is not active gets no reply and the grid is never asked, so "
                + "the call log is empty.",
        });

        return specs;
    }

    // ── The rig ──────────────────────────────────────────────────────────────

    sealed class World : IDisposable
    {
        public readonly Scene Host;
        public readonly TestLLUDPServer Udp;
        public readonly LLClientView View;
        public readonly LLUDPClient ViewClient;
        public readonly LLClientView AbsentView;
        public readonly LLUDPClient AbsentClient;
        public readonly ScenePresence Presence;
        public readonly AgentCircuitData Circuit;
        public readonly JobEngine ThrottleJobs;
        public readonly Rig Services;

        /// The socket seeded into the never-started server, closed with the world.
        public readonly Socket SendSocket;

        static readonly FieldInfo ThrottleEngine = typeof(ServiceThrottleModule).GetField(
                "m_processorJobEngine", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("ServiceThrottleModule.m_processorJobEngine is gone");

        static readonly FieldInfo Outboxes = typeof(LLUDPClient).GetField(
                "m_packetOutboxes", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("LLUDPClient.m_packetOutboxes is gone");

        public static World Open(Facts facts)
        {
            Scene scene = new SceneHelpers().SetupScene(SceneName, Region, TileX, TileY);

            // The rig's own figures, read back and written into the recording:
            // RegionInfo.RegionLocX's setter scales the tile by Constants.RegionSize
            // (RegionInfo.cs 397-401) and RegionHandle packs the world pair (426-430).
            facts.Tile = scene.RegionInfo.RegionLocX.ToString(CultureInfo.InvariantCulture) + ","
                + scene.RegionInfo.RegionLocY.ToString(CultureInfo.InvariantCulture);
            facts.WorldLoc = scene.RegionInfo.WorldLocX.ToString(CultureInfo.InvariantCulture) + ","
                + scene.RegionInfo.WorldLocY.ToString(CultureInfo.InvariantCulture);
            facts.OwnHandle = Program.U64Bits(scene.RegionInfo.RegionHandle);
            if (scene.RegionInfo.RegionHandle != Program.Handle)
                throw new InvalidOperationException(
                    "the rig's region handle is " + scene.RegionInfo.RegionHandle
                    + " and the fixture's identity handle is " + Program.Handle);
            facts.RegionSize = scene.RegionInfo.RegionSizeX.ToString(CultureInfo.InvariantCulture) + ","
                + scene.RegionInfo.RegionSizeY.ToString(CultureInfo.InvariantCulture);
            facts.RegionName = scene.RegionInfo.RegionName;
            facts.ScopeId = scene.RegionInfo.ScopeID.ToString();

            // A resident, not the rig's default god: Scene.Permissions.IsGridGod
            // answers true with no handler registered (Scene.Permissions.cs 897-910)
            // and Teleport folds Godlike into the flags at 626-629, which would put
            // a rig artefact in every recorded flag set.
            scene.Permissions.OnIsGridGod += _ => false;

            var connector = new LocalSimulationConnectorModule();
            var transfer = new EntityTransferModule();
            var throttle = new ServiceThrottleModule();
            var config = new IniConfigSource();
            var modules = config.AddConfig("Modules");
            modules.Set("EntityTransferModule", transfer.Name);
            modules.Set("SimulationServices", connector.Name);
            SceneHelpers.SetupSceneModules(scene, config, connector, transfer, throttle);

            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);

            // A socket of the rig's own, seeded into the server's private
            // m_udpSocket (OpenSimUDPBase.cs 67), bound to an ephemeral loopback
            // port and never connected. SyncSend (343-357) sends to whatever
            // endpoint the buffer carries -- the viewer's, loopback:999 -- and the
            // only thing on this rig that reaches it is the region handshake, on
            // ThrottleOutPacketType.Unknown = -1 with no outbox behind it.
            var sendSocket = new Socket(
                AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            sendSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            Seed(typeof(OpenSimUDPBase), udp, "m_udpSocket", sendSocket);

            var services = new Rig();
            (LLClientView view, LLUDPClient client) viewer = OpenView(scene, udp, Agent, Session);
            (LLClientView view, LLUDPClient client) absentView = OpenView(scene, udp, AbsentAgent, AbsentSession);

            // The four fields the handlers read, seeded by declaring type rather
            // than by runtime type: Scene's are protected to Scene and the view's is
            // protected to LLClientView, and GetField on the derived type would not
            // see either. Registered modules would not do it, because
            // SceneBase.RegisterModuleInterface refuses to replace a list that is
            // already non-empty (407-419) and RequestModuleInterface answers the
            // first entry (493-499), so a stub put on the scene would sit behind the
            // SceneHelpers connector and never be asked.
            Seed(typeof(Scene), scene, "m_AssetService", services.Asset);
            Seed(typeof(Scene), scene, "m_GridService", services.Grid);
            Seed(typeof(Scene), scene, "m_GridUserService", services.Users);
            Seed(typeof(LLClientView), viewer.view, "m_assetService", services.Asset);
            Seed(typeof(LLClientView), absentView.view, "m_assetService", services.Asset);

            // The circuit the view carries, registered under the code the view is
            // built with, so FindAssetInUserAssetServer's GetAgentCircuitData
            // (10764) finds it and ServiceURLs is the rig's to fill or empty.
            // GenerateAgentData initialises ServiceURLs to an empty dictionary
            // (SceneHelpers.cs 436) and GenerateCommonAgentData fixes circuitcode
            // to 123 (466).
            AgentCircuitData circuit = SceneHelpers.GenerateAgentData(Agent);
            scene.AuthenticateHandler.AddNewCircuit(CircuitCode, circuit);

            // The presence, over the REAL view and not the rig's TestClient: the
            // three-argument AddScenePresence passes its client to AddNewAgent, so
            // sp.ControllingClient is the viewer and every SendTeleportStart,
            // SendLocalTeleport, SendTeleportFailed and SendMapBlock lands on the
            // recording instead of on a double.
            ScenePresence presence = SceneHelpers.AddScenePresence(scene, viewer.view, circuit);

            // OnNewClient, once for each viewer and not twice for the one that has
            // a presence. The viewer's is already fired by the pin: AddScenePresence
            // reaches IntroduceClientToScene and Scene.AddNewAgent, which ends in
            // EventManager.TriggerOnNewClient when the presence is new (Scene.cs
            // 3465-3466). The absent viewer has no presence, so nothing reaches it
            // by that path and its wiring is fired by hand. It matters:
            // EntityTransferModule.OnNewClient (536-545) and
            // ServiceThrottleModule.OnNewClient (102-105) are what put the doors'
            // handlers on the client, and a second TriggerOnNewClient for the viewer
            // subscribes each one twice, so one request runs the handler twice and
            // the recording answers a single packet with two.
            scene.EventManager.TriggerOnNewClient(absentView.view);

            return new World(
                scene, udp, viewer.view, viewer.client, absentView.view, absentView.client,
                presence, circuit, (JobEngine)ThrottleEngine.GetValue(throttle), services,
                sendSocket);
        }

        static (LLClientView View, LLUDPClient Client) OpenView(
            Scene scene, LLUDPServer udp, UUID agent, UUID session)
        {
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, agent, Remote, 0, 0);
            var auth = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            var view = new LLClientView(scene, udp, client, auth, agent, session, CircuitCode);
            // IsActive is a settable property defaulting to false (478) and the pin
            // sets it while serving the login, which this rig skips. Door 309 reads
            // it at 109 and TeleportHome at 1703.
            view.IsActive = true;
            view.m_asyncPacketProcess.Start();
            return (view, client);
        }

        World(Scene scene, TestLLUDPServer udp, LLClientView view, LLUDPClient viewClient,
            LLClientView absent, LLUDPClient absentClient, ScenePresence presence,
            AgentCircuitData circuit, JobEngine throttleJobs, Rig services,
            Socket sendSocket)
        {
            Host = scene;
            Udp = udp;
            View = view;
            ViewClient = viewClient;
            AbsentView = absent;
            AbsentClient = absentClient;
            Presence = presence;
            Circuit = circuit;
            ThrottleJobs = throttleJobs;
            Services = services;
            SendSocket = sendSocket;
        }

        /// The buffers the client's own outboxes hold.
        ///
        /// A packet that reaches TestLLUDPServer.SendPacket (62-67) is recorded
        /// there and never enters an outbox, because that override replaces the
        /// whole throttling pipeline. SendMapBlock is the one send path that does
        /// not go through SendPacket: it builds its buffer by hand and calls the
        /// three-argument SendUDPPacket (2209, 913-923), which is not virtual and
        /// hands the buffer to EnqueueOutgoing (513-529), which returns true for
        /// every category from Resend (0) to Asset (6). The buffer therefore stays
        /// in m_packetOutboxes[(int)category] and the server, which was never
        /// started, never pumps it out. Dequeue is the only public way in, so the
        /// buffer is drained and not peeked; nothing else reads these queues on a
        /// server that never started.
        ///
        /// The drain is by reflection and not by TestLLUDPServer.BuffersSent
        /// (73-80), because that override sits on the five-argument SendUDPPacket
        /// and SendMapBlock does not call it, and because it names no client: this
        /// rig has two viewers, and a case must not be able to take the absent
        /// one's outbox for the viewer's.
        static void Drain(LLUDPClient client, string which, List<BufferSent> into)
        {
            if (Outboxes.GetValue(client) is not Array boxes)
                return;
            foreach (object box in boxes)
            {
                if (box is not DoubleLocklessQueue<OutgoingPacket> queue)
                    continue;
                while (queue.Dequeue(out OutgoingPacket packet))
                {
                    into.Add(new BufferSent
                    {
                        Client = which,
                        Category = (int)packet.Category,
                        CategoryName = packet.Category.ToString(),
                        DataLength = packet.Buffer.DataLength,
                        Bytes = Convert.ToHexString(packet.Buffer.Data, 0, packet.Buffer.DataLength)
                            .ToLowerInvariant(),
                    });
                }
            }
        }

        static void DrainAll(LLUDPClient viewer, LLUDPClient absent, List<BufferSent> into)
        {
            Drain(viewer, "viewer", into);
            Drain(absent, "absent", into);
        }

        /// Everything a case may inherit from the last one, put back: the two
        /// outbox lists, the client's outboxes, the stub answers and its call log,
        /// the circuit's ServiceURLs, the presence's transit state and the two
        /// viewers' IsActive. EntityTransferModule.Teleport clears its own state
        /// machine in a finally (694-697), so no case inherits another's transit
        /// state through the module.
        public void Reset(Spec spec)
        {
            Udp.PacketsSent.Clear();
            Udp.CategoriesSent.Clear();
            DrainAll(ViewClient, AbsentClient, new List<BufferSent>());
            Services.Answer = spec.Answer();
            Services.Calls.Clear();
            Circuit.ServiceURLs.Clear();
            if (spec.AssetServerUri)
                Circuit.ServiceURLs["AssetServerURI"] = UserAssetServer;
            Presence.IsInTransit = spec.Presence == "root-transit";
            View.IsActive = spec.Active;
            AbsentView.IsActive = spec.Active;
        }

        public Packet Request(Spec spec)
        {
            if (spec.Door == DoorRegionHandle)
            {
                var request = (RegionHandleRequestPacket)PacketPool.Instance.GetPacket(PacketType.RegionHandleRequest);
                request.RequestBlock.RegionID = spec.RegionId;
                return request;
            }

            var landmark = (TeleportLandmarkRequestPacket)PacketPool.Instance.GetPacket(PacketType.TeleportLandmarkRequest);
            bool away = spec.Presence == "absent";
            landmark.Info.AgentID = away ? AbsentAgent : Agent;
            landmark.Info.SessionID = away ? AbsentSession : Session;
            landmark.Info.LandmarkID = spec.LandmarkId;
            return landmark;
        }

        public Case Record(Spec spec, string input)
        {
            var sent = new List<Sent>();
            for (int index = 0; index < Udp.PacketsSent.Count; index++)
                sent.Add(Describe(Udp.PacketsSent[index], Udp.CategoriesSent[index]));

            var buffers = new List<BufferSent>();
            DrainAll(ViewClient, AbsentClient, buffers);

            return new Case
            {
                Name = spec.Name,
                Door = spec.Door,
                DoorPacket = spec.Door == DoorRegionHandle ? 309 : 65,
                Request = RequestFields(spec, input),
                Presence = spec.Presence,
                AssetServerUri = spec.AssetServerUri,
                Active = spec.Active,
                Answer = spec.Answer(),
                Calls = new List<string>(Services.Calls),
                Sent = sent,
                Buffers = buffers,
                Outcome = Outcome(sent),
                Note = spec.Note,
            };
        }

        public void Dispose()
        {
            try
            {
                View.m_asyncPacketProcess.Stop();
                AbsentView.m_asyncPacketProcess.Stop();
                ThrottleJobs.Stop();
                View.Close(false, true);
            }
            catch (Exception)
            {
            }

            // The socket is the rig's and not the server's: it was seeded into a
            // server that never started, so nothing on that side closes it.
            try
            {
                SendSocket.Close();
            }
            catch (Exception)
            {
            }
        }
    }

    static JsonObject RequestFields(Spec spec, string input)
    {
        var request = new JsonObject
        {
            ["bytes"] = input,
        };
        if (spec.Door == DoorRegionHandle)
        {
            request["packet"] = "RegionHandleRequest";
            request["regionId"] = spec.RegionId.ToString();
        }
        else
        {
            request["packet"] = "TeleportLandmarkRequest";
            request["landmarkId"] = spec.LandmarkId.ToString();
            request["agentId"] = (spec.Presence == "absent" ? AbsentAgent : Agent).ToString();
            request["sessionId"] = (spec.Presence == "absent" ? AbsentSession : Session).ToString();
        }

        return request;
    }

    /// The engine's queue, read before the sentinel goes on it.
    static readonly FieldInfo JobQueue = typeof(JobEngine).GetField(
            "m_jobQueue", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("JobEngine.m_jobQueue is gone");

    /// The engine the packet's work runs on, waited on through its queue and then
    /// through a sentinel job. See the header's two waits for why the order is
    /// the point: a sentinel queued behind the pin's job on an engine that runs
    /// two workers at once can fire before that job has run.
    static void Settle(JobEngine jobs)
    {
        if (JobQueue.GetValue(jobs) is not BlockingCollection<JobEngine.Job> queue)
            throw new InvalidOperationException("JobEngine.m_jobQueue is not a job queue");

        DateTime deadline = DateTime.UtcNow.AddSeconds(TimeoutSeconds);
        while (queue.Count > 0)
        {
            if (DateTime.UtcNow >= deadline)
                throw new TimeoutException("the engine's queue never drained");
            Thread.Sleep(1);
        }

        using var done = new ManualResetEventSlim(false);
        if (!jobs.QueueJob("lookup-oracle-sentinel", () => done.Set()))
            throw new InvalidOperationException("the engine refused the sentinel job");
        if (!done.Wait(TimeSpan.FromSeconds(TimeoutSeconds)))
            throw new TimeoutException("the sentinel job never ran");
    }

    static void Seed(Type declaring, object target, string name, object value)
    {
        FieldInfo field = declaring.GetField(
            name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
            throw new InvalidOperationException(declaring.Name + "." + name + " is gone");
        field.SetValue(target, value);
    }

    // ── The services ─────────────────────────────────────────────────────────

    /// The three interfaces, one DispatchProxy handler and one call log. Every
    /// call is logged before it is answered, so a case whose leg threw still
    /// shows that the leg was asked.
    sealed class Rig
    {
        public readonly List<string> Calls = new();
        public readonly IAssetService Asset;
        public readonly IGridService Grid;
        public readonly IGridUserService Users;

        public Answer Answer = new();

        public Rig()
        {
            Asset = StubProxy.Create<IAssetService>(Dispatch);
            Grid = StubProxy.Create<IGridService>(Dispatch);
            Users = StubProxy.Create<IGridUserService>(Dispatch);
        }

        (bool Handled, object Result) Dispatch(MethodInfo method, object[] args)
        {
            Calls.Add(Render(method, args));
            switch (method.Name)
            {
                case "Get" when args.Length == 1:
                    return (true, AssetOf(Answer.Asset, "the view's own asset service"));
                case "Get" when args.Length == 3:
                    return (true, AssetOf(Answer.UserAsset, "the circuit's asset server"));
                case "GetRegionByUUID":
                    if (Answer.RegionThrows)
                        throw new InvalidOperationException("the grid service is down");
                    return (true, GridRow(Answer.Region));
                case "GetRegionByPosition":
                    // The cross-region leg's own read, asked at the grid corner
                    // EntityTransferModule.GetRegionContainingWorldLocation
                    // (2706-2722) reduces the destination handle's world location
                    // to. It is answered explicitly and not left to the default
                    // below, because the answer is the half of that leg the
                    // recording used to leave out: the arguments were recorded
                    // and the null result was not, so a replay could restate the
                    // miss the pin's first guard (795-816) produces without ever
                    // asking. Both rows that reach it are answered with the
                    // connector's null, which is the whole of what those two
                    // cases witness; a row would need a second live region and
                    // the guard is reached before the teleport goes anywhere.
                    return (true, GridRow(Answer.Position));
                case "GetGridUserInfo":
                    if (Answer.GridUserThrows)
                        throw new InvalidOperationException("the grid user service is down");
                    return (true, GridUser(Answer.GridUser));
                default:
                    // Every other member of the three interfaces: IGridService
                    // has 64 and IAssetService 11, and no case asks one but the
                    // four the answers arrange. StubProxy answers the default of
                    // the return type for these, which for a reference-returning
                    // member is null -- the same null the explicit cases above
                    // answer for a row they hold none of.
                    return (false, null);
            }
        }

        object AssetOf(Leg leg, string seat)
        {
            if (leg is null || leg.Kind == "absent")
                return null;
            if (leg.Kind == "throws")
                throw new InvalidOperationException(seat + " is down");
            sbyte type = leg.Type switch
            {
                "Landmark" => (sbyte)AssetType.Landmark,
                "Texture" => (sbyte)AssetType.Texture,
                _ => throw new InvalidOperationException("unknown asset type " + leg.Type),
            };
            return new AssetBase(Program.AssetId, "lm", type, UUID.Zero.ToString())
            {
                Data = leg.DataKind switch
                {
                    "text" => Program.Bytes(leg.Text),
                    "empty" => Array.Empty<byte>(),
                    _ => null,
                },
            };
        }

        static GridRegion GridRow(RegionRow row)
        {
            if (row is null)
                return null;

            // GridRegion.RegionHandle is derived and not stored: it is
            // Util.UIntsToLong over RegionLocX and RegionLocY (IGridService.cs
            // 496-499), so a row's handle is its own world location packed and
            // no row can carry a handle that disagrees with where it says it is.
            // The handle recorded beside the row is therefore the derived one,
            // and a row written by hand that disagrees with its own location
            // fails here rather than recording a handle the pin never sees.
            ulong derived = Util.UIntsToLong((uint)row.RegionLocX, (uint)row.RegionLocY);
            string packed = derived.ToString("x16", CultureInfo.InvariantCulture);
            if (packed != row.RegionHandleBits)
                throw new InvalidOperationException(
                    "the row " + row.RegionName + " states handle " + row.RegionHandleBits
                    + " and its location packs " + packed);

            return new GridRegion
            {
                RegionID = UUID.Parse(row.RegionId),
                RegionName = row.RegionName,
                RegionLocX = row.RegionLocX,
                RegionLocY = row.RegionLocY,
                RegionSizeX = row.RegionSizeX,
                RegionSizeY = row.RegionSizeY,
                ScopeID = row.ScopeId is null ? UUID.Zero : UUID.Parse(row.ScopeId),
            };
        }

        static GridUserInfo GridUser(GridUserRow row) =>
            row is null
                ? null
                : new GridUserInfo
                {
                    UserID = row.UserId,
                    HomeRegionID = UUID.Parse(row.HomeRegionId),
                    HomePosition = FromBits(row.HomePositionBits),
                    HomeLookAt = FromBits(row.HomeLookAtBits),
                };

        static Vector3 FromBits(List<string> bits)
        {
            if (bits is null || bits.Count != 3)
                throw new InvalidOperationException("a position is three four-byte fields");
            return new Vector3(F32(bits[0]), F32(bits[1]), F32(bits[2]));
        }

        static float F32(string bits)
        {
            if (bits.Length != 8)
                throw new InvalidOperationException("a float is eight hex digits: " + bits);
            int raw = int.Parse(bits, NumberStyles.HexNumber, CultureInfo.InvariantCulture);
            return BitConverter.Int32BitsToSingle(raw);
        }
    }

    static string Render(MethodInfo method, object[] args)
    {
        var builder = new StringBuilder();
        builder.Append(method.DeclaringType?.Name).Append('.').Append(method.Name).Append('(');
        for (int index = 0; index < args.Length; index++)
        {
            if (index > 0)
                builder.Append(", ");
            builder.Append(Render(args[index]));
        }

        return builder.Append(')').ToString();
    }

    /// One argument, rendered by its **runtime** type, which at each of these
    /// three interfaces is the parameter's declared type. That is why the call
    /// log is quoted asymmetrically, and why the replay's stubs render it the
    /// same way: `IAssetService.Get(string id)` and its three-argument sibling
    /// (IAssetService.cs 42-43) and `IGridUserService.GetGridUserInfo(string
    /// userID)` (138) take a `string`, so those identifiers land in the quoted
    /// arm, while `IGridService.GetRegionByUUID(UUID scopeID, UUID regionID)`
    /// (63) and `GetRegionByPosition(UUID scopeID, int x, int y)` (72) take a
    /// `UUID`, so both of theirs land in the bare arm. The recording carries the
    /// split the pin's own signatures say and `lookup_outcome_replay.rs`
    /// reproduces it argument for argument.
    static string Render(object value) => value switch
    {
        null => "null",
        UUID id => id.ToString(),
        string text => "\"" + text + "\"",
        bool flag => flag ? "true" : "false",
        int number => number.ToString(CultureInfo.InvariantCulture),
        uint number => number.ToString(CultureInfo.InvariantCulture),
        _ => value.GetType().Name,
    };

    // ── The wire ─────────────────────────────────────────────────────────────

    /// The datagram the pin's send path would put on the wire, in both
    /// directions: `Packet.ToBytes()` sets the zerocoded flag and leaves the body
    /// alone, and SendPacketData (763-835) then zero-encodes it, keeps the coded
    /// form only while it is no longer than the raw one and clears the flag when
    /// it is longer. `dest` is twice the source because ZeroEncode writes a
    /// two-byte escape for each isolated zero and never shrinks anything.
    static string Wire(Packet packet)
    {
        byte[] raw = packet.ToBytes();
        byte[] data = new byte[raw.Length];
        Buffer.BlockCopy(raw, 0, data, 0, raw.Length);
        if ((data[0] & 0x80) == 0)
            return Convert.ToHexString(data).ToLowerInvariant();
        byte[] coded = new byte[data.Length * 2];
        int testlen = LLUDPServer.ZeroEncode(data, data.Length, coded);
        if (testlen <= data.Length)
            return Convert.ToHexString(coded, 0, testlen).ToLowerInvariant();
        data[0] = (byte)(data[0] & ~0x80);
        return Convert.ToHexString(data).ToLowerInvariant();
    }

    static Sent Describe(Packet packet, ThrottleOutPacketType category)
    {
        var row = new Sent
        {
            Type = (int)packet.Type,
            Name = packet.Type.ToString(),
            Category = (int)category,
            CategoryName = category.ToString(),
            Length = packet.Length,
            Bytes = Wire(packet),
        };

        switch (packet.Type)
        {
            case PacketType.TeleportFailed:
                var failed = (TeleportFailedPacket)packet;
                row.AgentId = failed.Info.AgentID.ToString();
                row.ReasonBytes = Convert.ToHexString(failed.Info.Reason).ToLowerInvariant();
                row.Reason = Sentence(failed.Info.Reason);
                break;
            case PacketType.TeleportStart:
                row.Flags = ((TeleportStartPacket)packet).Info.TeleportFlags;
                row.FlagName = Flags(((TeleportStartPacket)packet).Info.TeleportFlags);
                break;
            case PacketType.TeleportLocal:
                var local = (TeleportLocalPacket)packet;
                row.AgentId = local.Info.AgentID.ToString();
                row.LocationId = (int)local.Info.LocationID;
                row.Flags = local.Info.TeleportFlags;
                row.FlagName = Flags(local.Info.TeleportFlags);
                row.PositionBits = Program.Bits(local.Info.Position);
                row.Position = Program.Text(local.Info.Position);
                row.LookAtBits = Program.Bits(local.Info.LookAt);
                row.LookAt = Program.Text(local.Info.LookAt);
                break;
            case PacketType.RegionIDAndHandleReply:
                var reply = (RegionIDAndHandleReplyPacket)packet;
                row.RegionId = reply.ReplyBlock.RegionID.ToString();
                row.RegionHandleBits = reply.ReplyBlock.RegionHandle.ToString("x16", CultureInfo.InvariantCulture);
                break;
        }

        return row;
    }

    /// The sentence off a TeleportFailed's Reason field. Util.StringToBytes256
    /// (Util.cs 2880-2883) is Utils.StringToBytes(str, 255), which returns the
    /// string's own bytes truncated to 255 and pads nothing, so the field is the
    /// sentence; the trim is for a reason that carries a terminator.
    static string Sentence(byte[] reason)
    {
        if (reason is null)
            return null;
        int end = reason.Length;
        while (end > 0 && reason[end - 1] == 0)
            end--;
        return Encoding.UTF8.GetString(reason, 0, end);
    }

    /// The flag names, read off the pin's own enum rather than written out here:
    /// TeleportFlags is a [Flags] enum over uint (Constants.cs 109-146), so
    /// ToString() names every set bit in value order and appends the numeric value
    /// of any bit the enum does not name. A hand-written decoder would be a second
    /// copy of the pin's and could drift from it in silence.
    static string Flags(uint flags) => ((Constants.TeleportFlags)flags).ToString();

    /// The one word the recording owes: what the pinned handler did with the
    /// answer. Each door has its own reply packet and the three are disjoint --
    /// door 65's landmark leg and its home leg both answer with TeleportStart and
    /// TeleportLocal off TeleportAgentWithinRegion (752, 761), and door 309 with
    /// the RegionIDAndHandleReply of SendRegionHandle (3828-3834) -- so one pass
    /// over the recorded packets can name the outcome without knowing which door
    /// produced it. A case whose destination is another region that the grid does
    /// not answer for is a failure and not a reply: the MapBlock row it also sends
    /// rides the outbox and is recorded in the case's buffers beside that
    /// TeleportFailed.
    static string Outcome(List<Sent> sent)
    {
        bool reply = false;
        bool failure = false;
        foreach (Sent row in sent)
        {
            if (row.Name is "TeleportStart" or "TeleportLocal" or "RegionIDAndHandleReply")
                reply = true;
            if (row.Name == "TeleportFailed")
                failure = true;
        }

        if (reply)
            return "reply";
        return failure ? "failure" : "silence";
    }

    // ── The arrangement and the answer ───────────────────────────────────────

    /// What the rig was told to do before the packet went in.
    sealed class Spec
    {
        public string Name { get; set; }
        public string Door { get; set; } = DoorLandmark;
        public UUID LandmarkId { get; set; }
        public UUID RegionId { get; set; }

        /// "root" (the default), "root-transit" or "absent": whose presence the
        /// viewer has, and whether it is already in transit.
        public string Presence { get; set; } = "root";
        public bool Active { get; set; } = true;
        public bool AssetServerUri { get; set; } = true;

        public Leg Asset { get; set; }
        public Leg UserAsset { get; set; }
        public RegionRow Region { get; set; }
        public bool RegionThrows { get; set; }

        /// What `GetRegionByPosition` answers at the grid corner the
        /// cross-region leg reduces the destination handle to. Null on every
        /// case: the two rows that reach the leg are answered with the
        /// connector's null, which is the miss at `EntityTransferModule.cs`
        /// 795-816, and no other case calls it. See [`Rig.Dispatch`].
        public RegionRow Position { get; set; }

        public GridUserRow GridUser { get; set; }
        public bool GridUserThrows { get; set; }
        public string Note { get; set; }

        public Answer Answer() => new()
        {
            Asset = Asset,
            UserAsset = UserAsset,
            Region = Region,
            RegionThrows = RegionThrows,
            Position = Position,
            GridUser = GridUser,
            GridUserThrows = GridUserThrows,
        };
    }

    public sealed class Answer
    {
        public Leg Asset { get; set; }
        public Leg UserAsset { get; set; }
        public RegionRow Region { get; set; }
        public bool RegionThrows { get; set; }

        /// See [`Spec.Position`]. Recorded rather than inferred so that the
        /// replay supplies the position leg's answer to the destination hop
        /// instead of constructing the failure the pin's first guard produces.
        public RegionRow Position { get; set; }

        public GridUserRow GridUser { get; set; }
        public bool GridUserThrows { get; set; }
    }

    public sealed class Leg
    {
        /// "absent", "found" or "throws".
        public string Kind { get; set; }

        /// "Landmark" or "Texture"; the numbers are in the section's facts.
        public string Type { get; set; }

        /// "text", "empty" or "null".
        public string DataKind { get; set; }

        public string Text { get; set; }
    }

    public sealed class RegionRow
    {
        public string RegionId { get; set; }
        public string RegionName { get; set; }
        public string RegionHandleBits { get; set; }
        public int RegionLocX { get; set; }
        public int RegionLocY { get; set; }
        public int RegionSizeX { get; set; }
        public int RegionSizeY { get; set; }
        public string ScopeId { get; set; }
    }

    public sealed class GridUserRow
    {
        public string UserId { get; set; }
        public string HomeRegionId { get; set; }
        public List<string> HomePositionBits { get; set; }
        public List<string> HomeLookAtBits { get; set; }
    }

    // ── The record's shape ───────────────────────────────────────────────────

    public sealed class Facts
    {
        public string Scene { get; set; }
        public string World { get; set; }
        public string Region { get; set; }
        public string RegionName { get; set; }
        public string ScopeId { get; set; }
        public string Tile { get; set; }
        public string WorldLoc { get; set; }
        public string RegionSize { get; set; }
        public string RegionHandle { get; set; }
        public string OwnHandle { get; set; }
        public string CircuitCode { get; set; }
        public string UserAssetServer { get; set; }
        public int AssetTypeId { get; set; }
        public int TextureTypeId { get; set; }
        public int Mtu { get; set; }
        public List<Case> Cases { get; set; } = new();
    }

    public sealed class Case
    {
        public string Name { get; set; }
        public string Door { get; set; }
        public int DoorPacket { get; set; }
        public JsonObject Request { get; set; }
        public string Presence { get; set; }
        public bool Active { get; set; }
        public bool AssetServerUri { get; set; }
        public Answer Answer { get; set; }
        public List<string> Calls { get; set; }
        public List<Sent> Sent { get; set; }
        public List<BufferSent> Buffers { get; set; }

        /// "reply", "failure" or "silence", derived from Sent and not written by
        /// the case: a hand-written verdict is the thing under test.
        public string Outcome { get; set; }
        public string Note { get; set; }
    }

    public sealed class Sent
    {
        public int Type { get; set; }
        public string Name { get; set; }
        public int Category { get; set; }
        public string CategoryName { get; set; }
        public int Length { get; set; }
        public string Bytes { get; set; }
        public string AgentId { get; set; }
        public string Reason { get; set; }
        public string ReasonBytes { get; set; }
        public uint Flags { get; set; }
        public string FlagName { get; set; }
        public int LocationId { get; set; }
        public List<string> PositionBits { get; set; }
        public string Position { get; set; }
        public List<string> LookAtBits { get; set; }
        public string LookAt { get; set; }
        public string RegionId { get; set; }
        public string RegionHandleBits { get; set; }
    }

    /// A buffer that went out through SendUDPPacket rather than through
    /// SendPacket, and so through the client's outbox and not through
    /// TestLLUDPServer's recording: the datagram SendMapBlock wrote, header and
    /// payload, before the sequence number and the appended acks SendPacketFinal
    /// would have added.
    public sealed class BufferSent
    {
        public string Client { get; set; }
        public int Category { get; set; }
        public string CategoryName { get; set; }
        public int DataLength { get; set; }
        public string Bytes { get; set; }
    }
}