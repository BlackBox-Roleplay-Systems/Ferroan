// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q950: the friendship doors, recorded from the pinned FriendsModule running on
// the pin's own client stack. Every observation here runs the pin's own code. A
// viewer's packet enters through LLClientView.ProcessInPacket (12990 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a), dispatches through
// ProcessPacketMethod (777-810) onto the client's own JobEngine, and reaches
// HandlerImprovedInstantMessage (9126-9149), HandlerAcceptFriendship
// (9151-9167) or HandlerDeclineFriendship (9169-9173), each of which raises the
// delegate FriendsModule.OnNewClient (352-373) subscribed. What follows is the
// module's own: OnInstantMessage (667-696), OnApproveFriendRequest (734-738)
// into AddFriendship (740-773), OnDenyFriendRequest (775-802), and the three
// Local* helpers (960-1010) that decide whether the other viewer is here.
//
// The world is the presence-module oracle's: SceneHelpers' scene, a
// TestLLUDPServer that is never started, a real LLUDPClient and a real
// LLClientView, the module seeded through its own protected fields rather than
// through InitModule, and the client's own JobEngine started so the packet's
// job is not dropped (JobEngine.cs 184-185).
//
// Three things about this row are harness facts and are recorded as such rather
// than hidden.
//
// **The offerer is a real viewer and the friend is the pin's own TestClient.**
// SendInstantMessage (LLClientView.cs 1167-1256) hand-writes the 254 into a
// pooled UDPPacketBuffer and ends with the *three-argument* SendUDPPacket
// (LLUDPServer.cs 912-922), which is not virtual: TestLLUDPServer overrides the
// five-argument one (896) and so is not on that path. ThrottleOutPacketType
// .Unknown is -1 (ThrottleOutPacketType.cs 33), so EnqueueOutgoing's range test
// (LLUDPClient.cs 513-528) refuses it and SendPacketFinal (LLUDPServer.cs
// 1077-1150) is called instead — which is internal, needs the server's own
// socket, and that socket is only created by Start() (OpenSimUDPBase.cs 209).
// On a server that is never started the pin's 254 bytes reach a null socket.
// The message is therefore recorded on the receiving IClientAPI, which is the
// object SendInstantMessage reads its thirteen fields from; the byte layout
// belongs to LLClientView and is recorded by the dialog and instant-message
// oracles. The offerer stays a real LLClientView because it is the one that
// raises the doors and the one the alert (135) and the online notification
// (322) come back to through OutPacket (12926-12970), which does reach
// TestLLUDPServer's override.
//
// **The grid leg stops at GetAgents, and a second barrier stands behind it.**
// The presence stub answers an empty row set, so the `Length > 0` test each leg
// makes (711, 763, 790) fails and neither GetRegionByUUID nor the connector
// call behind it is reached: ForwardFriendshipOffer's (719), AddFriendship's
// (769) and OnDenyFriendRequest's (797). The recording witnesses the branch not
// taken -- the GetAgents query that precedes each (710, 762, 789), and a
// connector that was never asked. Behind that test stands a second miss this
// row cannot reach: SceneHelpers starts a RegionGridServicesConnector over
// NullRegionData (SceneHelpers.cs 270-284, StorageProvider at 276), so
// GetRegionByUUID would answer null even for a row the stub did answer. Note
// the asymmetry that null leaves untested -- the offer (717) and the decline
// (796) test the region before calling and the decline logs a warning when it
// is null (799), while the accept (768-769) does not. It costs the accept
// nothing, because `Call` tests the region for null itself (146-147) and
// returns without sending: the three legs end in the same nothing and only the
// decline says so.
//
// **The presence service is a stub, not the scene's connector.**
// LocalPresenceServicesConnector answers out of NullPresenceData.Instance, one
// store for the whole process (SceneHelpers.cs 311-316), and every case here
// logs the same fixed friend id in, so the real connector's answer would grow
// with the case number and the fixture would not reproduce.
// FriendsModule.m_PresenceService (75) is seeded before PresenceService
// (102-114) first reads it, the same workaround the presence-module and
// estate-delta oracles use.
//
// generate writes fixtures/friends-module/observations.json; verify recomputes
// and compares.

using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Friends;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Connectors.Friends;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
using FriendInfo = OpenSim.Services.Interfaces.FriendInfo;
// The connector's own file carries this alias at `FriendsSimConnector.cs` 29:
// `OpenMetaverse` declares a `GridRegion` of its own, so the override of
// `FriendshipOffered` (52-68) names the one the base signature takes.
using GridRegion = OpenSim.Services.Interfaces.GridRegion;

public static class Program
{
    // The ids the rows use, from the same block the presence-module oracle
    // takes, so a fixture's names read the same in both.
    static readonly UUID Offerer = UUID.Parse("00000000-0000-4000-8000-000000000862");
    static readonly UUID Friend = UUID.Parse("00000000-0000-4000-8000-000000000863");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000864");
    static readonly UUID OffererSession = UUID.Parse("00000000-0000-4000-8000-000000000865");
    static readonly UUID FriendSession = UUID.Parse("00000000-0000-4000-8000-000000000866");
    static readonly UUID FriendSecureSession = UUID.Parse("00000000-0000-4000-8000-000000000867");
    static readonly UUID CallingCardFolder = UUID.Parse("00000000-0000-4000-8000-000000000868");
    static readonly UUID WireMessageId = UUID.Parse("00000000-0000-4000-8000-000000000871");
    static readonly UUID WireRegionId = UUID.Parse("00000000-0000-4000-8000-000000000872");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    /// The offerer's login name. `LLClientView.Name` (451) is this joined with a
    /// space at 536-537, and 755 and 786 pass it as the message's
    /// `fromAgentName`, so it is an input to the recording and not a constant
    /// the fixture invents.
    const string OffererFirst = "Q950offerer";
    const string OffererLast = "Viewer";

    /// The offer as a viewer's client writes it. The message id, the region, the
    /// estate and the timestamp are the four fields the pin does not keep:
    /// `GridInstantMessage`'s constructor stamps the estate, the region and the
    /// epoch seconds itself (GridInstantMessage.cs 95-102), 702 rewrites the
    /// session id and 703 the name. They carry values no run's clock or grid can
    /// produce, which is what makes each discard visible in the fixture.
    const string OfferMessage = "would you like to be friends?";
    const string OfferFromName = "Q950stranger Viewer";
    const uint WireParentEstate = 4242u;
    const uint WireTimestamp = 1234567u;

    /// The three doors.
    enum Door
    {
        Offer,
        Accept,
        Decline,
    }

    /// Where the other person is. `Here` seats them as a root agent, `Child`
    /// seats them and then flips the raw flag `LocateClientObject` (583) reads,
    /// `Absent` does not seat them at all.
    enum Shape
    {
        Here,
        Child,
        Absent,
    }

    /// What the friends service does. `Normal` answers and records; `Refuses`
    /// answers false to every write, which the module discards at 1133-1155;
    /// `Fails` throws from the first write, which the job engine catches
    /// (JobEngine.cs 238-247) and which stops the door where it stands.
    enum ServiceMode
    {
        Normal,
        Refuses,
        Fails,
    }

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: FriendsModuleOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one. The
        // fixture path is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TextWriter report = Console.Out;
        try
        {
            Console.SetOut(TextWriter.Null);
            JsonObject document = Capture();
            Console.SetOut(report);
            document["revision"] = args[3];
            string json = document.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n";
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "observations.json"), json, args[0]);
            Console.WriteLine("friends-module oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine(
                "friends-module oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
            return 1;
        }
        finally
        {
            Console.SetOut(report);
        }
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
            File.WriteAllText(path, text, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != text)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
    }

    static JsonObject Capture()
    {
        string version = typeof(Utils).Assembly.GetName().Version?.ToString() ?? "?";
        if (version != "1.2.0.0")
            throw new InvalidOperationException(
                $"openmetaverse {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse 1.2.9)");

        var document = new JsonObject
        {
            ["tool"] = "tools/friends-module-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/Avatar/Friends/FriendsModule.cs",
                "Source/OpenSim.Services.Interfaces/IFriendsService.cs",
                "Source/OpenSim.Services.Interfaces/IPresenceService.cs",
                "Source/OpenSim.Services.Connectors/Friends/FriendsSimConnector.cs",
                "Source/OpenSim.Framework/GridInstantMessage.cs",
                "Source/OpenSim.Framework/ThrottleOutPacketType.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/OpenSimUDPBase.cs",
                "Source/OpenSim.Framework.Monitoring/JobEngine.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestLLUDPServer.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestClient.cs",
                "Tests/OpenSim.Tests.Common/Helpers/ClientStackHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs"),
            ["env"] = new JsonObject
            {
                ["openmetaverse"] = version,
                // The ids every case draws on, and the two names. A row records
                // ids by name; this is the only place a name becomes a number.
                ["ids"] = Ids(),
                ["names"] = new JsonObject
                {
                    ["offerer"] = OffererFirst + " " + OffererLast,
                    ["offer-packet-from-agent-name"] = OfferFromName,
                },
                // The offer as the viewer's packet writes it.
                ["offer"] = new JsonObject
                {
                    ["dialog"] = (int)InstantMessageDialog.FriendshipOffered,
                    ["message"] = OfferMessage,
                    ["message-id"] = WireMessageId.ToString(),
                    ["region-id"] = WireRegionId.ToString(),
                    ["parent-estate-id"] = (long)WireParentEstate,
                    ["timestamp"] = (long)WireTimestamp,
                    ["binary-bucket"] = Convert.ToHexString(BinaryBucket()),
                },
                // The dialog each of the three deliveries carries, read off the
                // pin's own enum rather than written here: 38, 39 and 40, and no
                // FriendshipTerminated among them.
                ["dialogs"] = new JsonArray(
                    (int)InstantMessageDialog.FriendshipOffered,
                    (int)InstantMessageDialog.FriendshipAccepted,
                    (int)InstantMessageDialog.FriendshipDeclined),
                // The rights the two store helpers write, from the pin's enum:
                // StoreBackwards (1139-1142) writes 0 and StoreFriendships
                // (1144-1148) writes CanSeeOnline.
                ["rights"] = new JsonObject
                {
                    ["none"] = (int)FriendRights.None,
                    ["can-see-online"] = (int)FriendRights.CanSeeOnline,
                    ["can-see-on-map"] = (int)FriendRights.CanSeeOnMap,
                    ["can-modify-objects"] = (int)FriendRights.CanModifyObjects,
                },
                // The throttle category the 254 is sent with and the enum's own
                // value for it. -1 is why the message never reaches a queue:
                // LLUDPClient.EnqueueOutgoing (517) tests `category >= 0`.
                ["im-category"] = new JsonObject
                {
                    ["name"] = ThrottleOutPacketType.Unknown.ToString(),
                    ["value"] = (int)ThrottleOutPacketType.Unknown,
                },
                // The scene's own permission answer for the two ids, read off a
                // live world after the cases: Scene.Permissions.CanInstantMessage
                // (610-622) walks OnInstantMessage's invocation list and returns
                // true when no handler refused, and SceneHelpers registers no
                // permissions module, so the gate at LLClientView.cs 1172
                // passes. It is recorded because a delivery that did not arrive
                // would otherwise be indistinguishable from one the gate
                // refused.
                ["can-instant-message"] = null,
            },
            ["cases"] = new JsonArray(),
        };

        var cases = (JsonArray)document["cases"];
        foreach ((string name, Shape shape, Door door, ServiceMode mode, bool friends) in Table())
            cases.Add(Run(name, shape, door, mode, friends));

        // The permission answer is read from a world like the cases' own, so it
        // is taken after them: the scene it asks is one the cases built.
        using (var probe = World.Open(Shape.Here, ServiceMode.Normal, alreadyFriends: false))
        {
            document["env"]["can-instant-message"] =
                probe.Scene.Permissions.CanInstantMessage(Offerer, Friend);
        }
        return document;
    }

    /// The case table: the three doors over the three shapes, the
    /// already-a-friends gate, and the two service shapes on the two doors that
    /// write.
    static (string, Shape, Door, ServiceMode, bool)[] Table() =>
    [
        ("offer-here", Shape.Here, Door.Offer, ServiceMode.Normal, false),
        ("offer-child", Shape.Child, Door.Offer, ServiceMode.Normal, false),
        ("offer-absent", Shape.Absent, Door.Offer, ServiceMode.Normal, false),
        ("offer-already-friends", Shape.Here, Door.Offer, ServiceMode.Normal, true),
        ("offer-service-refuses", Shape.Here, Door.Offer, ServiceMode.Refuses, false),
        ("offer-service-fails", Shape.Here, Door.Offer, ServiceMode.Fails, false),
        ("accept-here", Shape.Here, Door.Accept, ServiceMode.Normal, false),
        ("accept-child", Shape.Child, Door.Accept, ServiceMode.Normal, false),
        ("accept-absent", Shape.Absent, Door.Accept, ServiceMode.Normal, false),
        ("accept-service-refuses", Shape.Here, Door.Accept, ServiceMode.Refuses, false),
        ("accept-service-fails", Shape.Here, Door.Accept, ServiceMode.Fails, false),
        ("decline-here", Shape.Here, Door.Decline, ServiceMode.Normal, false),
        ("decline-child", Shape.Child, Door.Decline, ServiceMode.Normal, false),
        ("decline-absent", Shape.Absent, Door.Decline, ServiceMode.Normal, false),
    ];

    static JsonArray Ids()
    {
        var ids = new JsonArray();
        foreach ((string name, UUID id) in new (string, UUID)[]
                 {
                     ("offerer", Offerer), ("friend", Friend), ("region", Region),
                     ("offerer-session", OffererSession), ("friend-session", FriendSession),
                     ("friend-secure-session", FriendSecureSession),
                     ("calling-card-folder", CallingCardFolder),
                     ("wire-message-id", WireMessageId), ("wire-region-id", WireRegionId),
                 })
        {
            ids.Add(new JsonObject { ["name"] = name, ["id"] = id.ToString() });
        }
        return ids;
    }

    /// One case: a world of its own, the arrangement, the door, and everything
    /// the pin did with it.
    static JsonObject Run(string name, Shape shape, Door door, ServiceMode mode, bool alreadyFriends)
    {
        using var world = World.Open(shape, mode, alreadyFriends);
        JsonObject arrival = world.Arrival;
        world.Clear();
        world.Raise(door);
        return world.Record(name, shape, door, mode, arrival);
    }

    #region The doors

    /// The packet a viewer's client puts on the wire for an offer: 254 with
    /// dialog 38, the offerer in `AgentData.AgentID` and the friend in
    /// `MessageBlock.ToAgentID`, which is the pair 672-673 reads.
    static ImprovedInstantMessagePacket OfferPacket()
    {
        var packet = new ImprovedInstantMessagePacket();
        packet.AgentData.AgentID = Offerer;
        packet.AgentData.SessionID = OffererSession;
        packet.MessageBlock.FromGroup = false;
        packet.MessageBlock.ToAgentID = Friend;
        packet.MessageBlock.ParentEstateID = WireParentEstate;
        packet.MessageBlock.RegionID = WireRegionId;
        packet.MessageBlock.Position = Vector3.Zero;
        packet.MessageBlock.Offline = 0;
        packet.MessageBlock.Dialog = (byte)InstantMessageDialog.FriendshipOffered;
        packet.MessageBlock.ID = WireMessageId;
        packet.MessageBlock.Timestamp = WireTimestamp;
        packet.MessageBlock.FromAgentName = Field(OfferFromName);
        packet.MessageBlock.Message = Field(OfferMessage);
        packet.MessageBlock.BinaryBucket = BinaryBucket();
        return packet;
    }

    /// 297, whose one field the handler reads (9159) is the transaction id. The
    /// folder list is the pin's own collection of `FolderData` (9161-9164) and
    /// its only reader is the calling-card module this scene does not register.
    static AcceptFriendshipPacket AcceptPacket()
    {
        var packet = new AcceptFriendshipPacket();
        packet.TransactionBlock.TransactionID = Friend;
        packet.FolderData =
        [
            new AcceptFriendshipPacket.FolderDataBlock { FolderID = CallingCardFolder },
        ];
        return packet;
    }

    /// 298, whose one field the handler reads (9171).
    static DeclineFriendshipPacket DeclinePacket()
    {
        var packet = new DeclineFriendshipPacket();
        packet.TransactionBlock.TransactionID = Friend;
        return packet;
    }

    /// A variable-length text field as a viewer's client writes it: the UTF-8
    /// bytes and a single NUL. Both readers the pin uses drop one trailing byte
    /// before decoding — `Util.FieldToString` (Util.cs 1707) and
    /// `OpenMetaverse.Utils.BytesToString` — so text plus a NUL is what
    /// round-trips.
    static byte[] Field(string text)
    {
        byte[] utf8 = Encoding.UTF8.GetBytes(text);
        byte[] field = new byte[utf8.Length + 1];
        Array.Copy(utf8, field, utf8.Length);
        field[utf8.Length] = 0;
        return field;
    }

    static byte[] BinaryBucket() => [];

    #endregion

    #region The wire

    /// The datagram a packet becomes on its way out, by the pin's own two steps:
    /// `ToBytes` sets the zerocoded flag and leaves the body alone, and the send
    /// path then zero-encodes it and keeps the coded form only while that is no
    /// longer than the raw one, clearing the flag when it is longer
    /// (LLUDPServer.cs 763-835). Copied from the presence-module oracle so the
    /// two fixtures' inputs are the same derivation.
    ///
    /// `dest` is twice the source because `ZeroEncode` writes a two-byte escape
    /// for each isolated zero and never shrinks anything. The flag is cleared on
    /// a copy and not on what `ToBytes` returned, which may be a pooled buffer.
    static string Wire(Packet packet)
    {
        byte[] raw = packet.ToBytes();
        byte[] data = new byte[raw.Length];
        Buffer.BlockCopy(raw, 0, data, 0, raw.Length);
        if ((data[0] & 0x80) == 0)
            return Convert.ToHexString(data);
        byte[] coded = new byte[data.Length * 2];
        int testlen = LLUDPServer.ZeroEncode(data, data.Length, coded);
        if (testlen <= data.Length)
            return Convert.ToHexString(coded, 0, testlen);
        data[0] = (byte)(data[0] & ~0x80);
        return Convert.ToHexString(data);
    }

    #endregion

    #region The world

    /// One region's three friendship doors on the pin's own client stack: the
    /// offerer's viewer, the friend, the module seeded through its own protected
    /// fields, and a recording friends service, presence service and sim
    /// connector. One world per case, so no case inherits another's
    /// registrations, packets, service answers or cache.
    sealed class World : IDisposable
    {
        public readonly Scene Scene;
        public readonly TestLLUDPServer Udp;
        public readonly LLClientView View;
        public readonly TestClient FriendClient;

        /// The friend's presence, seated after the world is built because the
        /// arrangement runs on the world's own scene and the world is what the
        /// friend's client reports into. Null in the absent shape. The offerer
        /// holds none; see the comment at its seat.
        public ScenePresence FriendPresence;
        public readonly RecordingFriends Service;
        public readonly StubPresence Presence;
        public readonly RecordingConnector Connector;
        public readonly SeededFriendsModule Module;

        /// The messages the friend's client received, in the order they arrived.
        public readonly List<GridInstantMessage> Messages = new();

        /// The datagram the door went in as, written by `Wire` from the packet
        /// the case built. A replay that built its own input would prove only
        /// that Ferroan's encoder and decoder agree with each other.
        public string LastInput = "";

        /// What the arrival wrote, taken before `Clear` and recorded beside the
        /// door's own: the brief asks for the cache after each step, and the
        /// first step is the arrival's.
        public JsonObject Arrival { get; private set; }

        public static World Open(Shape shape, ServiceMode mode, bool alreadyFriends)
        {
            Scene scene = new SceneHelpers().SetupScene("FriendsModuleOracle", Region, 1000, 1000);

            // The offerer: a real viewer over its own test server, because it
            // raises the doors and the alert and the (322) come back to it
            // through OutPacket to LLUDPServer.SendPacket, which TestLLUDPServer
            // overrides (62-67) to record and not to call the base.
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Offerer, Remote, 0, 0);
            var session = new AuthenticateResponse
            {
                Authorised = true,
                LoginInfo = new Login { First = OffererFirst, Last = OffererLast },
            };
            var view = new LLClientView(scene, udp, client, session, Offerer, OffererSession, 1);
            // The engine the packet's job is queued on. Start() only sets the
            // flag and the cancellation source (JobEngine.cs 83-94); the worker
            // comes from QueueJob's own spawn (193-197). Without it QueueJob
            // returns false and drops the job (184-185), which
            // ProcessPacketMethod discards (786) and the case would record as an
            // empty answer.
            view.m_asyncPacketProcess.Start();

            var service = new RecordingFriends();
            service.Refuse = mode == ServiceMode.Refuses;
            service.Fail = mode == ServiceMode.Fails;
            // The one case whose list is not empty: 679-687's gate reads the
            // offerer's cached list and answers with an alert when the pair is
            // already on it.
            if (alreadyFriends)
                service.Lists[Offerer] = [Row(Offerer, Friend, (int)FriendRights.None, (int)FriendRights.None)];

            var presence = new StubPresence();
            var connector = new RecordingConnector();
            var module = new SeededFriendsModule(service, presence, connector);

            var friendCircuit = Circuit(Friend, FriendSession, FriendSecureSession);
            var friendClient = new TestClient(friendCircuit, scene);
            var world = new World(scene, udp, view, friendClient, service, presence, connector, module);
            // The friend's deliveries are read off its own client, which is the
            // object 966, 981 and 1004 hand the message to. Nothing arrives
            // before the door: the two events below subscribe and cache, and
            // seating sends no instant message.
            friendClient.OnReceivedInstantMessage += message => world.Messages.Add(message);

            // The pin's own wiring (202-216): the scene is added, the module
            // registers itself as the region's IFriendsModule and the four
            // events are subscribed. OnNewClient is what reaches the three
            // handlers and what caches the list at 372.
            module.AddRegion(scene);

            // Arrival. OnNewClient (352-373) subscribes and caches; the order of
            // the two calls is the order the pin's own login raises them in, and
            // the fixture records which list was read for whom.
            scene.EventManager.TriggerOnNewClient(view);
            scene.EventManager.TriggerOnNewClient(friendClient);

            // The offerer holds **no** ScenePresence, and that is the arrangement
            // and not a shortcut. None of the three doors reads one: 667-696 and
            // 698-726 take the offerer only as the `client` the alert and the
            // (322) go to and as `client.Name` (451) on the accept and the
            // decline, and the only lookup either makes is `LocateClientObject`
            // (574-587) against the **friend**. Seating the offerer would also be
            // the one thing this harness cannot do: `AddScenePresence` reaches
            // `Scene.AddNewAgent` (3382), which reads the circuit out of
            // `m_authenticateHandler` by `client.CircuitCode` (3396) and answers
            // null for a code no `UseCircuitCode` registered, and every oracle in
            // `tools/` seats a presence with `TestClient` for that reason.
            world.FriendPresence = shape == Shape.Absent
                ? null
                : SceneHelpers.AddScenePresence(scene, friendClient, friendCircuit);
            if (world.FriendPresence is not null && shape == Shape.Child)
                world.FriendPresence.IsChildAgent = true;
            world.Arrival = world.SnapshotArrival();
            return world;
        }

        static AgentCircuitData Circuit(UUID agent, UUID session, UUID secure)
        {
            AgentCircuitData acd = SceneHelpers.GenerateAgentData(agent);
            acd.SessionID = session;
            acd.SecureSessionID = secure;
            return acd;
        }

        static FriendInfo Row(UUID principal, UUID friend, int my, int theirs) => new()
        {
            PrincipalID = principal,
            Friend = friend.ToString(),
            MyFlags = my,
            TheirFlags = theirs,
        };

        World(Scene scene, TestLLUDPServer udp, LLClientView view, TestClient friendClient,
            RecordingFriends service, StubPresence presence, RecordingConnector connector,
            SeededFriendsModule module)
        {
            Scene = scene;
            Udp = udp;
            View = view;
            FriendClient = friendClient;
            Service = service;
            Presence = presence;
            Connector = connector;
            Module = module;
        }

        public void Dispose()
        {
            try
            {
                View.m_asyncPacketProcess.Stop();
                // The recorded packets are already taken; closing stops whatever
                // the client view started, as the presence-module oracle's World
                // does.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        /// The requests, packets and cache the arrival left behind.
        JsonObject SnapshotArrival() => new()
        {
            ["service"] = Service.Calls(),
            ["presence-service"] = Presence.Calls(),
            ["cache"] = Module.CacheRows(),
            ["online-cache"] = Module.OnlineRows(),
        };

        /// Called before the door so the case records only its own.
        public void Clear()
        {
            Udp.PacketsSent.Clear();
            Udp.CategoriesSent.Clear();
            Messages.Clear();
            Service.Reset();
            Presence.Reset();
            Connector.Reset();
            LastInput = "";
        }

        /// One door, through ProcessInPacket (12990) and the client's own job
        /// engine, then the sentinel that proves the job ran.
        public void Raise(Door door)
        {
            Packet packet = door switch
            {
                Door.Offer => OfferPacket(),
                Door.Accept => AcceptPacket(),
                Door.Decline => DeclinePacket(),
                _ => throw new ArgumentOutOfRangeException(nameof(door)),
            };
            LastInput = Wire(packet);
            View.ProcessInPacket(packet);
            Wait();
        }

        /// The job the packet was queued on, then a sentinel. One worker takes
        /// the queue in order (JobEngine.cs 218-261), so the sentinel firing
        /// proves the packet's job ran to completion — including the part whose
        /// exception the worker caught and logged (240-247) — and was not
        /// dropped.
        void Wait()
        {
            using var done = new ManualResetEventSlim(false);
            if (!View.m_asyncPacketProcess.QueueJob("friends-oracle-sentinel", () => done.Set()))
                throw new InvalidOperationException("the client's job engine refused the sentinel job");
            if (!done.Wait(TimeSpan.FromSeconds(30)))
                throw new TimeoutException("the sentinel job never ran");
        }

        /// The packets the offerer's viewer was sent, in order, each written as
        /// the datagram the send path would produce with the throttle category
        /// TestLLUDPServer recorded beside it. The alert (135) and the online
        /// notification (322) both go through OutPacket to SendPacket, which the
        /// override records and does not pass on, so no datagram is split and
        /// none is enqueued.
        public JsonArray Sent()
        {
            var sent = new JsonArray();
            for (int index = 0; index < Udp.PacketsSent.Count; index++)
            {
                Packet packet = Udp.PacketsSent[index];
                sent.Add(new JsonObject
                {
                    ["type"] = (int)packet.Type,
                    ["name"] = packet.Type.ToString(),
                    ["category"] = (int)Udp.CategoriesSent[index],
                    ["length"] = packet.Length,
                    ["mtu"] = LLUDPServer.MTU,
                    ["bytes"] = Wire(packet),
                });
            }
            return sent;
        }

        /// The agent ids of the notifications, read off the packets the viewer
        /// built rather than off their bytes: the (322)'s `AgentBlock` list
        /// (3448-3459) and the (323)'s (3467-3475). The replay needs the lists
        /// the handlers produced and not only the packets they became.
        public (JsonArray Online, JsonArray Offline) NoticeIds()
        {
            var online = new JsonArray();
            var offline = new JsonArray();
            foreach (Packet packet in Udp.PacketsSent)
            {
                switch (packet)
                {
                    case OnlineNotificationPacket notification:
                        foreach (OnlineNotificationPacket.AgentBlockBlock block in notification.AgentBlock)
                            online.Add(block.AgentID.ToString());
                        break;
                    case OfflineNotificationPacket notification:
                        foreach (OfflineNotificationPacket.AgentBlockBlock block in notification.AgentBlock)
                            offline.Add(block.AgentID.ToString());
                        break;
                }
            }
            return (online, offline);
        }

        /// Everything one case observed, after the door.
        public JsonObject Record(
            string name, Shape shape, Door door, ServiceMode mode, JsonObject arrival)
        {
            (JsonArray online, JsonArray offline) = NoticeIds();
            var document = new JsonObject
            {
                ["case"] = name,
                ["shape"] = shape.ToString().ToLowerInvariant(),
                ["door"] = door.ToString().ToLowerInvariant(),
                ["service-mode"] = mode.ToString().ToLowerInvariant(),
                // Where each of the two was, read off the scene after the
                // arrangement: the three doors ask nothing else, and `child` and
                // `absent` differ here and nowhere else the pin can see.
                ["presence"] = new JsonObject
                {
                    // The offerer is a connected viewer and not a presence in
                    // every case, which is the arrangement named at its seat.
                    ["offerer"] = new JsonObject { ["present"] = false },
                    ["friend"] = PresenceRow(FriendPresence),
                },
                ["arrival"] = arrival,
                ["in"] = LastInput,
                ["service"] = Service.Calls(),
                ["presence-service"] = Presence.Calls(),
                ["connector"] = Connector.Calls(),
                ["cache"] = Module.CacheRows(),
                ["online-cache"] = Module.OnlineRows(),
                ["flags"] = Module.Flags(),
                ["offerer"] = new JsonObject
                {
                    ["sent"] = Sent(),
                    ["online"] = online,
                    ["offline"] = offline,
                },
                ["friend"] = new JsonObject
                {
                    ["messages"] = MessagesNode(),
                },
            };
            return document;
        }

        static JsonObject PresenceRow(ScenePresence presence) => presence is null
            ? new JsonObject { ["present"] = false }
            : new JsonObject
            {
                ["present"] = true,
                ["child"] = presence.IsChildAgent,
                ["deleted"] = presence.IsDeleted,
            };

        /// The messages the friend received, each written as the thirteen fields
        /// `SendInstantMessage` (1167-1256) reads off the object and turns into
        /// bytes. `timestamp` is the pin's own epoch-seconds stamp and is written
        /// through `Stamp`, because no two runs share a clock.
        JsonNode MessagesNode()
        {
            var messages = new JsonArray();
            foreach (GridInstantMessage im in Messages)
            {
                messages.Add(new JsonObject
                {
                    ["from-agent-id"] = im.fromAgentID.ToString(),
                    ["from-agent-name"] = im.fromAgentName,
                    ["to-agent-id"] = im.toAgentID.ToString(),
                    ["dialog"] = (int)im.dialog,
                    ["from-group"] = im.fromGroup,
                    ["message"] = im.message,
                    ["im-session-id"] = im.imSessionID.ToString(),
                    ["offline"] = (int)im.offline,
                    ["position"] = new JsonArray((double)im.Position.X, (double)im.Position.Y, (double)im.Position.Z),
                    ["binary-bucket"] = im.binaryBucket is null ? null : Convert.ToHexString(im.binaryBucket),
                    ["parent-estate-id"] = (long)im.ParentEstateID,
                    ["region-id"] = im.RegionID.ToString(),
                    ["timestamp"] = Stamp(im.timestamp),
                });
            }
            return messages;
        }

        /// `GridInstantMessage`'s scene constructor stamps
        /// `Util.UnixTimeSinceEpoch()` at 101-102, so this is a wall-clock second
        /// and `"clock"` is the sentinel `tools/link-oracle`'s `Rezzed`
        /// (1235-1243) uses for a value the clock seeded. As there the test earns
        /// it: the raw seconds are written when they are not within a minute of
        /// now, so a stamp that is not the clock's reads as a number rather than
        /// hiding behind the sentinel. The packet's own timestamp does not reach
        /// here, 101-102 stamping over it, and the replay requires Ferroan's to
        /// fall in its own window and not to be `env.offer`'s.
        static string Stamp(long seconds) =>
            Math.Abs(DateTimeOffset.UtcNow.ToUnixTimeSeconds() - seconds) < 60
                ? "clock"
                : seconds.ToString(System.Globalization.CultureInfo.InvariantCulture);
    }

    /// The pin's module with its three services already held, so
    /// `FriendsService` (116-128), `PresenceService` (102-114) and the connector
    /// field (77) never ask the scene. `InitModule` (168-192) cannot run here:
    /// it loads the connector through `ServerUtils.LoadPlugin` and reaches
    /// `MainServer.Instance`, and `Initialise` (152-166) reads a config section
    /// this world has none of. Setting the fields before the first read is the
    /// `SeededPresenceModule` and `FriendsInServiceTests.ModuleWithService`
    /// precedent, and `m_Enabled` is set because `AddRegion` (202-205) returns
    /// without it.
    sealed class SeededFriendsModule : FriendsModule
    {
        public SeededFriendsModule(
            RecordingFriends service, IPresenceService presence, FriendsSimConnector connector)
        {
            m_FriendsService = service;
            m_PresenceService = presence;
            m_FriendsSimConnector = connector;
            m_Enabled = true;
        }

        /// One cached principal, projected out of `m_Friends` (86) inside the
        /// module, whose value type is a protected nested class and so cannot be
        /// named by a public member here. Sorted by principal so the fixture does
        /// not depend on the dictionary's order.
        public JsonArray CacheRows()
        {
            var rows = new List<(string Principal, int Refcount, FriendInfo[] Friends)>();
            lock (m_Friends)
            {
                foreach (KeyValuePair<UUID, UserFriendData> entry in m_Friends)
                    rows.Add((entry.Key.ToString(), entry.Value.Refcount, entry.Value.Friends));
            }
            rows.Sort((left, right) => string.CompareOrdinal(left.Principal, right.Principal));
            var document = new JsonArray();
            foreach ((string principal, int refcount, FriendInfo[] friends) in rows)
            {
                var list = new JsonArray();
                foreach (FriendInfo info in friends ?? Array.Empty<FriendInfo>())
                {
                    list.Add(new JsonObject
                    {
                        ["principal-id"] = info.PrincipalID.ToString(),
                        ["friend"] = info.Friend,
                        ["my-flags"] = info.MyFlags,
                        ["their-flags"] = info.TheirFlags,
                    });
                }
                document.Add(new JsonObject
                {
                    ["principal"] = principal,
                    ["refcount"] = refcount,
                    ["friends"] = list,
                });
            }
            return document;
        }

        /// `m_OnlineFriendsCache` (88), which none of the three doors fills: the
        /// only writers are `CacheFriendOnline` (310-321), reached from
        /// `LocalStatusNotification` (1056-1073) and the presence path, and
        /// `GetOnlineFriends` (523-569). It is recorded because a port that
        /// filled it on a door would otherwise look the same as one that did
        /// not. The sets are unordered, so each row is sorted.
        public JsonArray OnlineRows()
        {
            var rows = new List<(string Principal, List<string> Friends)>();
            lock (m_OnlineFriendsCache)
            {
                foreach (KeyValuePair<UUID, HashSet<UUID>> entry in m_OnlineFriendsCache)
                {
                    var friends = entry.Value.ToList();
                    friends.Sort();
                    rows.Add((entry.Key.ToString(), friends.Select(id => id.ToString()).ToList()));
                }
            }
            rows.Sort((left, right) => string.CompareOrdinal(left.Principal, right.Principal));
            var document = new JsonArray();
            foreach ((string principal, List<string> friends) in rows)
            {
                var list = new JsonArray();
                foreach (string friend in friends)
                    list.Add(friend);
                document.Add(new JsonObject { ["principal"] = principal, ["friends"] = list });
            }
            return document;
        }

        /// The two book-keeping sets (94, 100) and the scene list (73).
        /// `OnClientLogin` (428-443) fills the first two and none of the three
        /// doors is reached from a login here, so both are empty in every case;
        /// they are recorded for the same reason as the online cache.
        public JsonObject Flags()
        {
            var notify = new JsonArray();
            var list = new JsonArray();
            lock (m_NeedsToNotifyStatus)
            {
                foreach (UUID id in m_NeedsToNotifyStatus.OrderBy(id => id.ToString()))
                    notify.Add(id.ToString());
            }
            lock (m_NeedsListOfOnlineFriends)
            {
                foreach (UUID id in m_NeedsListOfOnlineFriends.OrderBy(id => id.ToString()))
                    list.Add(id.ToString());
            }
            return new JsonObject
            {
                ["scenes"] = m_Scenes.Count,
                ["needs-to-notify-status"] = notify,
                ["needs-list-of-online-friends"] = list,
            };
        }
    }

    /// One call the module made on the friends service, with the answer it got
    /// and the exception it threw, if either. `IFriendsService` has five members
    /// (IFriendsService.cs 52-58) and the module reaches four of them: both
    /// `GetFriends` spellings are possible, `StoreFriend` comes from
    /// `StoreRights`/`StoreBackwards`/`StoreFriendships` (1133-1148) and both
    /// `Delete` spellings from `DeleteFriendship` (1150-1155). The overload a
    /// call arrived through is recorded, because the two `GetFriends` and the two
    /// `Delete` are different members of the interface and a port that called
    /// the wrong one is a different region.
    sealed class RecordingFriends : IFriendsService
    {
        public readonly Dictionary<UUID, FriendInfo[]> Lists = new();
        public readonly List<JsonObject> CallsList = new();
        public bool Refuse;
        public bool Fail;

        public void Reset() => CallsList.Clear();

        /// The calls in the order the module made them, each with the answer the
        /// stub gave or the exception it threw.
        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (JsonObject call in CallsList)
                calls.Add(call.DeepClone());
            return calls;
        }

        public FriendInfo[] GetFriends(UUID principalID) => Answer("GetFriends(UUID)", principalID.ToString(), null, 0);

        public FriendInfo[] GetFriends(string principalID) => Answer("GetFriends(string)", principalID, null, 0);

        public bool StoreFriend(string principalID, string friend, int flags) =>
            Write("StoreFriend", principalID, friend, flags);

        public bool Delete(UUID principalID, string friend) =>
            Write("Delete(UUID)", principalID.ToString(), friend, 0);

        public bool Delete(string principalID, string friend) =>
            Write("Delete(string)", principalID, friend, 0);

        FriendInfo[] Answer(string method, string principal, string friend, int flags)
        {
            JsonObject call = Call(method, principal, friend, flags);
            if (Fail)
            {
                call["threw"] = "InvalidOperationException";
                throw new InvalidOperationException("the friends service is down");
            }
            FriendInfo[] rows = Lists.TryGetValue(UUID.Parse(principal), out FriendInfo[] list)
                ? list ?? Array.Empty<FriendInfo>()
                : Array.Empty<FriendInfo>();
            var answered = new JsonArray();
            foreach (FriendInfo info in rows)
            {
                answered.Add(new JsonObject
                {
                    ["principal-id"] = info.PrincipalID.ToString(),
                    ["friend"] = info.Friend,
                    ["my-flags"] = info.MyFlags,
                    ["their-flags"] = info.TheirFlags,
                });
            }
            call["answer"] = answered;
            return rows;
        }

        bool Write(string method, string principal, string friend, int flags)
        {
            JsonObject call = Call(method, principal, friend, flags);
            if (Fail)
            {
                call["threw"] = "InvalidOperationException";
                throw new InvalidOperationException("the friends service is down");
            }
            bool answer = !Refuse;
            call["answer"] = answer;
            return answer;
        }

        JsonObject Call(string method, string principal, string friend, int flags)
        {
            var call = new JsonObject { ["method"] = method, ["principal"] = principal };
            if (friend is not null)
                call["friend"] = friend;
            if (method == "StoreFriend")
                call["flags"] = flags;
            CallsList.Add(call);
            return call;
        }
    }

    /// The six members of the pin's `IPresenceService` (IPresenceService.cs
    /// 59-105). Only `GetAgents` is reached by this row, by 710 and 762 and 789,
    /// and it answers empty in every case: the friend is either here, as a child
    /// here, or absent, and the harness has no second region to place them on.
    sealed class StubPresence : IPresenceService
    {
        public readonly List<string[]> CallsList = new();

        public void Reset() => CallsList.Clear();

        public bool LoginAgent(string userID, UUID sessionID, UUID secureSessionID) => true;

        public bool LogoutAgent(UUID sessionID) => true;

        public bool LogoutRegionAgents(UUID regionID) => true;

        public bool ReportAgent(UUID sessionID, UUID regionID) => true;

        public PresenceInfo GetAgent(UUID sessionID) => null;

        public PresenceInfo[] GetAgents(string[] userIDs)
        {
            CallsList.Add(userIDs);
            return Array.Empty<PresenceInfo>();
        }

        /// The agent ids each `GetAgents` asked for, in order. The module asks
        /// once per door at 710, 762 and 789, and the question is whether it
        /// asked at all: 706 and 755 answer before it when the friend is here.
        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (string[] call in CallsList)
            {
                var ids = new JsonArray();
                foreach (string id in call)
                    ids.Add(id);
                calls.Add(ids);
            }
            return calls;
        }
    }

    /// The pin's own connector with the one virtual method recorded.
    /// `FriendshipOffered` (52-66) is `public virtual`; `FriendshipApproved`,
    /// `FriendshipDenied`, `FriendshipTerminated`, `GrantRights` and
    /// `StatusNotify` are not, and all five funnel into the private `Call`
    /// (141-185), which `Util.FireAndForget`s a POST to the other region's
    /// `/friends` and always returns true. A recording subclass therefore cannot
    /// witness those four, and this row does not claim to. None of the three is
    /// reached here either way: the presence stub answers an empty row set, so
    /// each leg fails its `Length > 0` test (711, 763, 790) before
    /// `GetRegionByUUID` is called, and `GetRegionByUUID` would answer null in
    /// any case (SceneHelpers.cs 276). The connector's own answer is recorded as
    /// `true` because that is what `Call` returns on every path.
    ///
    /// `Call` tests the region for null itself (146-147) and returns without
    /// sending, so the accept's missing test at 768-769 costs nothing: all three
    /// legs end in the same nothing, and only the decline says so, at 799.
    sealed class RecordingConnector : FriendsSimConnector
    {
        public readonly List<JsonObject> CallsList = new();

        public void Reset() => CallsList.Clear();

        public override bool FriendshipOffered(
            GridRegion region, UUID userID, UUID friendID, string message, string userName)
        {
            CallsList.Add(new JsonObject
            {
                ["method"] = "FriendshipOffered",
                // The region the pin was handed, or null when it found none:
                // 719-721 asks for one and calls only when it has it, so a
                // recording of this call carries the region too.
                ["region"] = region is null ? null : region.ServerURI,
                ["from"] = userID.ToString(),
                ["to"] = friendID.ToString(),
                ["message"] = message,
                ["from-name"] = userName,
                ["answer"] = true,
            });
            return true;
        }

        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (JsonObject call in CallsList)
                calls.Add(call.DeepClone());
            return calls;
        }
    }

    #endregion
}