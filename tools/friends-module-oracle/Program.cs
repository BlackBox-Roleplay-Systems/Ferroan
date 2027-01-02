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
// TestLLUDPServer subclass that is never started, a real LLUDPClient and a real
// LLClientView, the module seeded through its own protected fields rather than
// through InitModule, a recording friends service that keeps its rows, and the
// client's own JobEngine started so the packet's job is not dropped
// (JobEngine.cs 184-185).
//
// Five things about this row are harness facts and are recorded as such rather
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
// **The friend is seated once and its arrival is raised once.**
// `AddScenePresence` enters `SceneHelpers.IntroduceClientToScene` (571-584),
// whose stage 2 is `scene.AddNewAgent(client, PresenceType.User)` (581), and
// `AddNewAgent` raises `EventManager.TriggerOnNewClient` itself at Scene.cs
// 3466 when the presence is really new. Raising it a second time -- as this row
// did, in every shape seated or not -- runs `CacheFriends` (383-406) twice: the
// refcount reaches 2 on the second pass (390) and the service is read only on
// the first (398-399), so the seated cases started with the friend at refcount 2
// and the absent case started holding a cache entry for an agent this region
// never saw. Seating now raises it, and the absent shape is left out of the
// region cache altogether, which is what an ordinary one-circuit arrival and an
// agent who is not here both produce.
//
// **Every send is in one ordered log, taken at both of the pin's send
// boundaries.** The friend's instant messages (966, 981 and 1004) are read off
// `TestClient.SendInstantMessage` (646-650), which raises
// `OnReceivedInstantMessage`; the offerer's alert (3243) and online notification
// (3461) are read off `LLUDPServer.SendPacket`, which `OutPacket` reaches at
// 12970. Both append to one list with a sequence number taken at the send, so
// the pin's order -- the friend's accepted message at 981 *before* the
// acceptor's own online notification at 757 -- is recorded as an order and not
// as two arrays a port that reversed them would match. `SendAckImmediate`
// (TestLLUDPServer.cs 56-60) is a third boundary and is deliberately not on the
// log: nothing is enqueued for the offerer to acknowledge, and the fixture
// carrying no ack rows is the witness.
//
// generate writes fixtures/friends-module/observations.json; verify recomputes
// and compares.

using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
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
        {
            File.WriteAllText(path, text, new UTF8Encoding(false));
            return;
        }

        // The comparison is bounded by the generated text before any of the
        // developer-supplied file is read. Two strings are equal only when their
        // UTF-8 byte counts are equal, so a fixture of another length cannot
        // match whatever it holds, and reading it first would allocate all of it
        // to learn that. `generate` writes without a BOM (95-96 of the writer
        // below is the encoding this passes), so the length of the file on disk
        // is the length of the text it would have to hold. Both rejections throw
        // the same message as the comparison behind them, so `verify`'s verdict
        // does not depend on which of the three fired.
        if (!File.Exists(path))
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
        if (new FileInfo(path).Length != (long)Encoding.UTF8.GetByteCount(text))
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
        if (File.ReadAllText(path) != text)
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
                "Source/OpenSim.Services.Friends/FriendsService.cs",
                "Source/OpenSim.Data.SQLite/SQLiteFriendsData.cs",
                "Source/OpenSim.Data.SQLite/SQLiteGenericTableHandler.cs",
                "Source/OpenSim.Framework/GridInstantMessage.cs",
                "Source/OpenSim.Framework/ThrottleOutPacketType.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/OpenSimUDPBase.cs",
                "Source/OpenSim.Framework.Monitoring/JobEngine.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.cs",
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
        foreach (Case item in Table())
            cases.Add(Run(item));

        // The permission answer is read from a world like the cases' own, so it
        // is taken after them: the scene it asks is one the cases built.
        using (var probe = World.Open(Shape.Here, ServiceMode.Normal, seeded: false))
        {
            document["env"]["can-instant-message"] =
                probe.Scene.Permissions.CanInstantMessage(Offerer, Friend);
        }
        return document;
    }

    /// One recorded case. `Seeded` writes a friendship row straight into the
    /// service before the arrival, the one arrangement no door can build for
    /// itself; `Prelude` is a second door raised first in the same world, whose
    /// own observation is recorded beside the case's, so the state a door starts
    /// from is witnessed and not assumed.
    sealed record Case(
        string Name,
        Shape Shape,
        Door Door,
        ServiceMode Mode,
        bool Seeded = false,
        Door? Prelude = null);

    /// The case table: the three doors over the three shapes, the
    /// already-a-friends gate, the two service shapes on all three doors that
    /// write, and a decline on a pair the service already holds.
    static Case[] Table() =>
    [
        new("offer-here", Shape.Here, Door.Offer, ServiceMode.Normal),
        new("offer-child", Shape.Child, Door.Offer, ServiceMode.Normal),
        new("offer-absent", Shape.Absent, Door.Offer, ServiceMode.Normal),
        new("offer-already-friends", Shape.Here, Door.Offer, ServiceMode.Normal, Seeded: true),
        new("offer-service-refuses", Shape.Here, Door.Offer, ServiceMode.Refuses),
        new("offer-service-fails", Shape.Here, Door.Offer, ServiceMode.Fails),
        new("accept-here", Shape.Here, Door.Accept, ServiceMode.Normal),
        new("accept-child", Shape.Child, Door.Accept, ServiceMode.Normal),
        new("accept-absent", Shape.Absent, Door.Accept, ServiceMode.Normal),
        new("accept-service-refuses", Shape.Here, Door.Accept, ServiceMode.Refuses),
        new("accept-service-fails", Shape.Here, Door.Accept, ServiceMode.Fails),
        new("decline-here", Shape.Here, Door.Decline, ServiceMode.Normal),
        new("decline-child", Shape.Child, Door.Decline, ServiceMode.Normal),
        new("decline-absent", Shape.Absent, Door.Decline, ServiceMode.Normal),
        // The decline writes too, and `DeleteFriendship` (1150-1155) discards
        // both of its answers, so a service that refuses changes the recorded
        // calls and nothing else: 779 still returns and 786 still notifies the
        // friend. A service that throws is the other outcome, and it is the throw
        // that reaches the module's decision -- 779 leaves `OnDenyFriendRequest`
        // before the second delete and before the notification, which the job
        // engine catches (JobEngine.cs 244-252). The *refusal* is the outcome a
        // grid can leave the module in, and not the throw: the connector's private
        // `Delete` overload (218-249) catches a request exception at 226 and
        // answers `false` at 229, exactly as `StoreFriend` does at 171-175 and
        // 194, so nothing on that path lets the interface throw and `fails` is
        // recorded and not ported.
        new("decline-service-refuses", Shape.Here, Door.Decline, ServiceMode.Refuses),
        new("decline-service-fails", Shape.Here, Door.Decline, ServiceMode.Fails),
        // A decline on a pair the service already holds, reached by raising the
        // accept first in the same world. `OnDenyFriendRequest` (775-802) deletes
        // the service's two rows and recaches nobody, while the accept beside it
        // recaches both at 748 and 987, so the cache and the service then disagree
        // about the same friendship: that disagreement is TB483, and it is only
        // visible in a recording once the service keeps what a successful write
        // put in it.
        new("decline-after-accept-here", Shape.Here, Door.Decline, ServiceMode.Normal, Prelude: Door.Accept),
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
    /// the pin did with it. A case with a prelude raises that door first, records
    /// what it left behind, clears the recording and then raises the case's own;
    /// the store and the cache are **not** cleared, because both are the state the
    /// second door starts from and clearing either would record a case no grid can
    /// produce.
    static JsonObject Run(Case item)
    {
        using var world = World.Open(item.Shape, item.Mode, item.Seeded);
        JsonObject arrival = world.Arrival;
        world.Clear();
        JsonObject prelude = null;
        if (item.Prelude is Door first)
        {
            world.Raise(first);
            prelude = world.Observations();
            world.Clear();
        }
        world.Raise(item.Door);
        return world.Record(item, arrival, prelude);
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

        /// **One ordered log of every send this world made, across both boundaries
        /// the three doors reach.** The friend's instant messages (966, 981 and
        /// 1004, read off its own client) and the offerer's packets (3243 and 3461,
        /// both through `OutPacket` at LLClientView.cs 12970) used to be recorded
        /// in two arrays with no shared sequence, so reversing the friend's
        /// accepted message and the acceptor's online notification produced
        /// byte-identical expectations. `Seq` is taken at the send, and the door
        /// runs on one thread -- the offerer's own `JobEngine` worker -- so the
        /// sequence is the order the pin ran in and not two orders interleaved
        /// afterwards.
        public readonly List<Send> Sends = new();

        /// One entry of that log: the sequence number, the recipient the send was
        /// addressed to, which boundary carried it and what it carried.
        ///
        /// `To` is text and not a `UUID` because the two boundaries do not agree
        /// on the type: `LLUDPClient.AgentID` is a `UUID`, while
        /// `GridInstantMessage.toAgentID` (37) is a `Guid`, the struct being the
        /// wire form and the scene constructor at 74-82 writing `_toAgentID.Guid`
        /// into it. Both spell the id the same way, which is what the fixture's
        /// `env.ids` rows are written with, so the log carries the text and the
        /// conversion happens once at each boundary instead of being assumed.
        public readonly record struct Send(int Seq, string To, string Kind, string Detail);

        /// The friend's half of the log, taken where the pin hands the message
        /// over: `TestClient.SendInstantMessage` (646-650) raises
        /// `OnReceivedInstantMessage`, the event the world subscribes and the one
        /// 966, 981 and 1004 reach.
        public void NoteFriendMessage(GridInstantMessage im)
        {
            NoteSend(im.toAgentID.ToString(), "instant-message", "dialog " + (int)im.dialog);
            Messages.Add(im);
        }

        /// The offerer's half, taken at `LLUDPServer.SendPacket`. `SendAckImmediate`
        /// (56-60) is a different boundary and is not on this log; no case here
        /// raises one, and the fixture's absence of any is the witness. The
        /// recipient is read off the client the pin passed and not assumed to be
        /// the offerer.
        public void NoteOffererPacket(LLUDPClient client, Packet packet, ThrottleOutPacketType category) =>
            NoteSend(client.AgentID.ToString(), "packet", packet.Type + " category " + category);

        void NoteSend(string to, string kind, string detail) =>
            Sends.Add(new Send(Sends.Count, to, kind, detail));

        /// The datagram the door went in as, written by `Wire` from the packet
        /// the case built. A replay that built its own input would prove only
        /// that Ferroan's encoder and decoder agree with each other.
        public string LastInput = "";

        /// What the arrival wrote, taken before `Clear` and recorded beside the
        /// door's own: the brief asks for the cache after each step, and the
        /// first step is the arrival's.
        public JsonObject Arrival { get; private set; }

        public static World Open(Shape shape, ServiceMode mode, bool seeded)
        {
            Scene scene = new SceneHelpers().SetupScene("FriendsModuleOracle", Region, 1000, 1000);

            // The offerer: a real viewer over its own test server, because it
            // raises the doors and the alert and the (322) come back to it
            // through OutPacket to LLUDPServer.SendPacket, which TestLLUDPServer
            // overrides (62-67) to record and not to call the base. The server is
            // built here rather than by `ClientStackHelpers.AddUdpServer` (78-92)
            // because this oracle needs the send boundary itself and not only its
            // list: `SequencedUdp` is the same construction line for line with one
            // override added, and the override is where the ordered send log takes
            // the offerer's half of it.
            SequencedUdp udp = new(scene.AuthenticateHandler);
            udp.AddScene(scene);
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
            // already on it. The row is written straight into the store and
            // records no call, because no call was made -- the arrangement is the
            // service's state before the world is built. Its reciprocal is
            // deliberately absent, so the pin's own join answers `TheirFlags` -1
            // for it and the fixture says -1 rather than the 0 this used to write
            // by hand.
            if (seeded)
                service.Seed(Offerer, Friend, (int)FriendRights.None);

            var presence = new StubPresence();
            var connector = new RecordingConnector();
            var module = new SeededFriendsModule(service, presence, connector);

            var friendCircuit = Circuit(Friend, FriendSession, FriendSecureSession);
            var friendClient = new TestClient(friendCircuit, scene);
            var world = new World(scene, udp, view, friendClient, service, presence, connector, module);
            udp.World = world;
            // The friend's deliveries are read off its own client, which is the
            // object 966, 981 and 1004 hand the message to. Nothing arrives
            // before the door: the events below subscribe and cache, and seating
            // sends no instant message.
            friendClient.OnReceivedInstantMessage += message => world.NoteFriendMessage(message);

            // The pin's own wiring (202-216): the scene is added, the module
            // registers itself as the region's IFriendsModule and the four
            // events are subscribed. OnNewClient is what reaches the three
            // handlers and what caches the list at 372.
            module.AddRegion(scene);

            // The offerer's arrival, raised here because the offerer is a viewer
            // and not a presence in this world and nothing else raises it for it
            // (the comment at its seat). OnNewClient (352-373) subscribes the four
            // handlers and caches the list at 372.
            //
            // **The friend's arrival is not raised here, and it used to be.** It
            // was raised in every shape, and for a seated friend seating raised it
            // a second time: `AddScenePresence` enters
            // `SceneHelpers.IntroduceClientToScene` (571-584), whose stage 2 is
            // `scene.AddNewAgent(client, PresenceType.User)` (581), and
            // `AddNewAgent` raises `EventManager.TriggerOnNewClient(client)` at
            // Scene.cs 3466 when the presence is really new. `CacheFriends`
            // (383-406) increments the refcount on the second pass and reads the
            // service again only on the first, so the two seated shapes started
            // with the friend at refcount 2 and the absent shape started with a
            // cache entry for an agent this region never saw -- an expectation the
            // ordinary one-circuit arrival and the absent agent would both reject.
            // Seating now raises it exactly once, for the two shapes that seat,
            // and the absent shape is left out of the region cache altogether.
            scene.EventManager.TriggerOnNewClient(view);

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

        /// The requests, the rows the store held, the packets and the cache the
        /// arrival left behind. `service-rows` is here for the same reason the
        /// cache is: the brief asks for the state after each step, and the
        /// arrival is a step -- in `offer-already-friends` it is the only place
        /// the seeded row is ever visible, because the door it raises makes no
        /// call at all.
        JsonObject SnapshotArrival() => new()
        {
            ["service"] = Service.Calls(),
            ["service-rows"] = Service.Rows(),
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
            Sends.Clear();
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
        public JsonObject Record(Case item, JsonObject arrival, JsonObject prelude)
        {
            var document = new JsonObject
            {
                ["case"] = item.Name,
                ["shape"] = item.Shape.ToString().ToLowerInvariant(),
                ["door"] = item.Door.ToString().ToLowerInvariant(),
                ["service-mode"] = item.Mode.ToString().ToLowerInvariant(),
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
            };
            // **The one two-door case's first step, written beside the second's
            // so the pair is read as a pair.** TB483 is a disagreement between
            // the service rows and the cached rows, and neither half says it
            // alone: the accept's own observations carry both reciprocal rows in
            // the store and both cached lists, and the decline's carry the store
            // emptied and the cache untouched. Read apart they look like two
            // ordinary cases; read together they are the stale cache. The
            // prelude's observations were taken before `Clear`, so this is the
            // accept's and not a second copy of the decline's.
            if (prelude is not null)
            {
                Door first = item.Prelude ?? throw new InvalidOperationException(
                    "a prelude was recorded for a case whose table entry names no first door");
                document["prelude"] = new JsonObject
                {
                    ["door"] = first.ToString().ToLowerInvariant(),
                    ["observations"] = prelude,
                };
            }
            // Merges by value, and `DeepClone` is what makes it so: a `JsonNode`
            // has one parent, and every node here is still a child of the object
            // `Observations` just returned, so moving one in throws `The node
            // already has a parent`. Cloning also keeps the door's observations
            // and the prelude's separate trees, so nothing either step recorded is
            // aliased into the other.
            foreach ((string key, JsonNode value) in Observations())
                document[key] = value.DeepClone();
            return document;
        }

        /// The observations one step left behind, in one projection so a
        /// prelude's snapshot and a door's are the same thing and cannot drift
        /// apart. Taken twice for `decline-after-accept-here`: once before the
        /// second door clears the world, once after.
        ///
        /// `service` and `service-rows` are two observations and not one written
        /// twice: the first is what the module **asked** since the last clear and
        /// the second is what the store **held** afterwards. A decline whose
        /// deletes answered `true` and removed nothing would leave the call log
        /// byte-identical and the two differ only here, `Rows()` being the one
        /// observation that can see the difference: every decline's log is deletes
        /// alone with no read after them, and `decline-after-accept-here`'s second
        /// step is the one case whose deletes have rows to remove.
        public JsonObject Observations()
        {
            (JsonArray online, JsonArray offline) = NoticeIds();
            return new JsonObject
            {
                ["service"] = Service.Calls(),
                ["service-rows"] = Service.Rows(),
                ["presence-service"] = Presence.Calls(),
                ["connector"] = Connector.Calls(),
                ["cache"] = Module.CacheRows(),
                ["online-cache"] = Module.OnlineRows(),
                ["flags"] = Module.Flags(),
                ["sends"] = SendsNode(),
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
        }

        /// **The ordered send log**, one row per send carrying the sequence
        /// number the send took it at. This is what the fourth FIX asks for.
        /// `offerer.sent` and `friend.messages` were two arrays with no shared
        /// sequence, so the pin's order -- the friend's accepted message at 981
        /// *before* the acceptor's own online notification at 757 -- and its
        /// reverse produced byte-identical expectations, and a port that reversed
        /// them passed. Each row also names the recipient, because the two
        /// boundaries carry different agents and a count could not say who heard
        /// what first.
        JsonArray SendsNode()
        {
            var sends = new JsonArray();
            foreach (Send send in Sends)
            {
                sends.Add(new JsonObject
                {
                    ["seq"] = send.Seq,
                    ["to"] = send.To,
                    ["kind"] = send.Kind,
                    ["detail"] = send.Detail,
                });
            }
            return sends;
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

    /// `TestLLUDPServer` with one override: the send boundary the ordered log
    /// takes the offerer's half of.
    ///
    /// The construction is `ClientStackHelpers.AddUdpServer` (78-92) line for
    /// line -- the same five arguments to the same constructor
    /// (TestLLUDPServer.cs 50-54), including the empty `IniConfigSource` that
    /// overload passes at 80, and the same `AddScene`, which `LLUDPServer`
    /// declares at 519 and `TestLLUDPServer` does not override (`LLUDPServerShim`
    /// at 48 has its own at 94 and is a different class). `SendPacket` is
    /// `public override` at 62-67 with five parameters, records the packet and
    /// the category and does not call the base, so nothing is enqueued and no
    /// datagram is split; this override runs the base first so `PacketsSent` and
    /// `CategoriesSent` keep the entries `Sent()` reads by index, then hands the
    /// client, the packet and the category to the world. `LLClientView.OutPacket`
    /// reaches it at 12970, which is the one place both the alert (3243) and the
    /// online notification (3461) go out through.
    ///
    /// **`SendAckImmediate` (56-60) is deliberately not overridden.** It is a
    /// different boundary -- it records an ack packet and the `Unknown` category
    /// and never touches the world -- and no case here raises one, because the
    /// offerer's viewer never acknowledges anything: nothing is enqueued for it to
    /// acknowledge. The fixture carrying no ack rows is the witness for that, and
    /// a port that acked would still look identical here, which is a limit of this
    /// row and not a claim.
    sealed class SequencedUdp : TestLLUDPServer
    {
        /// Set once the world exists, because the world takes the server and the
        /// server takes the world. Null only between the two constructions, and
        /// nothing sends in that window.
        public World World;

        public SequencedUdp(AgentCircuitManager circuitManager)
            : base(IPAddress.Any, 0, 0, new IniConfigSource(), circuitManager)
        {
        }

        public override void SendPacket(
            LLUDPClient udpClient, Packet packet, ThrottleOutPacketType category,
            bool allowSplitting, UnackedPacketMethod method)
        {
            base.SendPacket(udpClient, packet, category, allowSplitting, method);
            World?.NoteOffererPacket(udpClient, packet, category);
        }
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

    /// The pin's friends service, recorded twice over: **the calls the module
    /// made on it**, each with the answer it got and the exception it threw, if
    /// either, and **the rows its store held**, read directly and not through a
    /// call. They are two observations and the fixture carries both, because a
    /// call log cannot witness a delete that answered `true` and removed nothing;
    /// [`Rows`] is the half that can.
    ///
    /// `IFriendsService` has five members (IFriendsService.cs 52-58) and the
    /// module reaches four of them: both `GetFriends` spellings are possible,
    /// `StoreFriend` comes from `StoreRights`/`StoreBackwards`/`StoreFriendships`
    /// (1133-1148) and both `Delete` spellings from `DeleteFriendship`
    /// (1150-1155). The overload a call arrived through is recorded, because the
    /// two `GetFriends` and the two `Delete` are different members of the
    /// interface and a port that called the wrong one is a different region.
    ///
    /// **The stub used to answer from whatever array the case had put in `Lists`
    /// and record a write as a line without writing it**, so a successful accept
    /// stored two rows the next read never saw, and the `RecacheFriends` that
    /// followed installed the same stale list twice. That is the second FIX. On
    /// the pin `FriendsService.StoreFriend` (85-95) builds a `FriendsData` and
    /// returns `m_Database.Store(d)` at 94; the store is
    /// `SQLiteGenericTableHandler.Store` (248-285), a `replace into` at 276 that
    /// answers false when nothing went at 280-284; and the module reads the rows
    /// back through `GetFriendsFromService` and installs them at 1116-1125, the
    /// install being 1123. So a write is visible to the next read, and the
    /// `RecacheFriends` after it (748 and 987) is what leaves the cache holding
    /// what the store held *before* the write. Stale cache against an emptied
    /// store is TB483, and it needs the rows kept in order to exist at all.
    ///
    /// `GetFriends` answers from that one list and recomputes both flags arms on
    /// every call. `MyFlags` is the row's own; `TheirFlags` is the **reciprocal**
    /// row's flags, or -1 when there is no reciprocal row -- the
    /// `case when b.Flags is null then -1 else b.Flags end` arm of the reciprocal
    /// left self-join at SQLiteFriendsData.cs 49. The seeded row has no
    /// reciprocal, so the already-friends case answers -1 and not the 0 the old
    /// harness wrote by hand.
    ///
    /// `Refuse` answers false and changes nothing, as a store that refused does;
    /// `Fail` throws before touching the store, as a store that is down does.
    /// Both leave the rows alone. That is the fifth FIX for the decline: 1152 and
    /// 1153 discard both answers and `DeleteFriendship` returns true at 1154
    /// whatever they said, so a refusal changes nothing at `OnDenyFriendRequest`
    /// (775-802) and the friend is still notified at 786 -- but a throw leaves
    /// the method at 779 and never reaches it. Two outcomes, two recordings. The
    /// earlier round's claim that the decline's service modes could not change its
    /// outcome holds for `refuses` and not for `fails`.
    ///
    /// The two `GetFriends` spellings answer the same rows here. They do not at
    /// the pin: 63-83 parses the principal with `Util.ParseUniversalUserIdentifier`
    /// (4333-4340) and skips a row that is neither a uuid nor a "uuid;url;name"
    /// id, while 43-61 hands it to `new UUID(...)` and so throws on the same junk.
    /// Every principal stored here is a bare uuid, so the divergence is
    /// unreachable; the recorded `method` is what says which one the module
    /// called.
    sealed class RecordingFriends : IFriendsService
    {
        /// One row of the store. Both ids are text because the pin's
        /// `FriendsData.Friend` is text and the pair is what the join matches on.
        readonly record struct Row(string Principal, string Friend, int Flags);

        /// The store, in write order. A repeated pair replaces, as the
        /// `replace into` at 276 does: the old row goes and the new one is
        /// appended. No case here repeats a pair -- the accept's two halves are
        /// stored once and the seeded case stores none -- so the distinction is
        /// not witnessed by the fixture, and it is implemented rather than
        /// assumed.
        readonly List<Row> store = new();

        public readonly List<JsonObject> CallsList = new();
        public bool Refuse;
        public bool Fail;

        /// **The call log only.** The rows are the store's state and survive the
        /// clear, which is what lets `decline-after-accept-here`'s accept leave
        /// rows for the decline to delete, and what lets the seeded case's row
        /// reach the door's gate at 679-687.
        public void Reset() => CallsList.Clear();

        /// A row the arrangement put in the store before the world was built. It
        /// records no call, because no call was made.
        public void Seed(UUID principal, UUID friend, int flags) =>
            store.Add(new Row(principal.ToString(), friend.ToString(), flags));

        /// The calls in the order the module made them, each with the answer the
        /// stub gave or the exception it threw.
        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (JsonObject call in CallsList)
                calls.Add(call.DeepClone());
            return calls;
        }

        /// **The rows the store holds, read directly and not through a call.**
        /// `Calls()` witnesses what the module asked and this witnesses what the
        /// store kept, and the two part company on exactly one path: a
        /// `DeleteFriendship` on the decline (1150-1155) discards both of its
        /// answers and returns `true` of its own, so a service whose delete
        /// answered `true` and removed nothing leaves every recorded call, every
        /// later answer and the whole of the module's own behaviour untouched.
        /// `decline-after-accept-here`'s second step is the one case whose deletes
        /// have rows to remove: the prelude holds the accept's two, the clear takes
        /// the call log and not the rows, and the door takes the store from two to
        /// none, while every other decline starts from a store the doors never
        /// filled and its two deletes match nothing. It also makes no read after
        /// them, as twelve of the seventeen logs end on a write with no read behind
        /// it, so the call log is the only thing the deletes leave behind and a
        /// delete that deleted nothing would pass byte for byte. The pin removes each
        /// matching row at `SQLiteFriendsData.cs` 65 and executes the deletion at
        /// 69, so a row still here after a `true` is a row the pin's own store
        /// would not have held.
        ///
        /// Every row is written and not only the two residents': the store holds
        /// nothing else in any case here -- the seed writes one row and the two
        /// doors write at most two each -- so a filter over the two ids would be
        /// a second way to hide a row rather than a description of one. Sorted by
        /// principal and then by friend, as `CacheRows` and `OnlineRows` sort, so
        /// the recording does not depend on the order the two halves were stored
        /// in; the call log already carries that order.
        public JsonArray Rows()
        {
            var document = new JsonArray();
            foreach (Row row in store
                         .OrderBy(row => row.Principal, StringComparer.Ordinal)
                         .ThenBy(row => row.Friend, StringComparer.Ordinal))
            {
                document.Add(new JsonObject
                {
                    ["principal"] = row.Principal,
                    ["friend"] = row.Friend,
                    ["flags"] = row.Flags,
                });
            }
            return document;
        }

        public FriendInfo[] GetFriends(UUID principalID) =>
            Answer("GetFriends(UUID)", principalID.ToString());

        public FriendInfo[] GetFriends(string principalID) =>
            Answer("GetFriends(string)", principalID);

        public bool StoreFriend(string principalID, string friend, int flags) =>
            Write("StoreFriend", principalID, friend, flags);

        public bool Delete(UUID principalID, string friend) =>
            Write("Delete(UUID)", principalID.ToString(), friend, 0);

        public bool Delete(string principalID, string friend) =>
            Write("Delete(string)", principalID, friend, 0);

        FriendInfo[] Answer(string method, string principal)
        {
            JsonObject call = Call(method, principal, null, 0);
            if (Fail)
            {
                call["threw"] = "InvalidOperationException";
                throw new InvalidOperationException("the friends service is down");
            }
            FriendInfo[] rows = Read(principal);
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

        /// The store's answer for one principal: every row whose principal is
        /// this one, each carrying its own flags and the reciprocal row's flags or
        /// -1. The join is SQLiteFriendsData.cs 49's, written out rather than
        /// executed -- `a.PrincipalID = b.Friend and a.Friend = b.PrincipalID` --
        /// because a left join with no reciprocal row is the -1 arm and not a
        /// missing row.
        FriendInfo[] Read(string principal)
        {
            var answered = new List<FriendInfo>();
            foreach (Row row in store)
            {
                if (!Same(row.Principal, principal))
                    continue;
                // 63-83 skips a principal that is not a universal user
                // identifier; 43-61 would throw. Skipping is the safe reading of
                // an unreachable input and is what this harness can do.
                if (!Util.ParseUniversalUserIdentifier(row.Principal, out UUID id))
                    continue;
                int reciprocal = -1;
                foreach (Row other in store)
                {
                    if (Same(other.Principal, row.Friend) && Same(other.Friend, row.Principal))
                    {
                        reciprocal = other.Flags;
                        break;
                    }
                }
                answered.Add(new FriendInfo
                {
                    PrincipalID = id,
                    Friend = row.Friend,
                    MyFlags = row.Flags,
                    TheirFlags = reciprocal,
                });
            }
            return answered.ToArray();
        }

        bool Write(string method, string principal, string friend, int flags)
        {
            JsonObject call = Call(method, principal, friend, flags);
            if (Fail)
            {
                call["threw"] = "InvalidOperationException";
                throw new InvalidOperationException("the friends service is down");
            }
            if (Refuse)
            {
                call["answer"] = false;
                return false;
            }
            // A repeated pair replaces, as the `replace into` at 276 does: the old
            // row goes and the new one is appended. `SQLiteFriendsData.Delete`
            // (61-73) returns true unconditionally at 72 whether or not a row
            // went, so the delete's answer is true on every path that reaches it.
            store.RemoveAll(row => Same(row.Principal, principal) && Same(row.Friend, friend));
            if (method == "StoreFriend")
                store.Add(new Row(principal, friend, flags));
            call["answer"] = true;
            return true;
        }

        static bool Same(string left, string right) =>
            string.Equals(left, right, StringComparison.Ordinal);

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