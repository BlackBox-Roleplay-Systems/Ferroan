// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q736 (P5.18q): Xfer upload observations from the pinned
// EstateTerrainXferHandler, run on the pin's own client stack. The row names
// the C# sites; every observation here runs the pin's own code.
//
// The world is the viewer-bakes pattern: SceneHelpers' scene, a
// TestLLUDPServer that is never started, a real LLUDPClient and a real
// LLClientView. The handler is the pin's own EstateTerrainXferHandler,
// subscribed to that view's OnXferReceive exactly where
// EstateManagementModule.HandleUploadTerrain subscribes it (1845), and its
// OnAbortXfer subscription mirrors AbortTerrainXferHandler's id guard
// (1721-1730) without the alert at 1728, which is P5.18g's. RequestStartXfer,
// XferReceive, SendXferRequest, SendConfirmXfer and SendAbortXferPacket are
// all the pin's.
//
// SendXferRequest and SendConfirmXfer end at LLClientView.OutPacket (6056,
// 6065), which ends at the server's virtual SendPacket (12970) — the one
// TestLLUDPServer overrides to record the packet and return
// (Mock/TestLLUDPServer.cs 62-67) — so neither reaches an outbox and the
// recording would hold no ask and no confirm at all. The tool therefore runs
// each packet the test recorded through the pin's own SendPacketData
// (LLUDPServer.cs 763-835), the very next thing the base does with the bytes
// (705-706), and then dequeues LLUDPClient's per-category outboxes by
// reflection, as tools/xfer-oracle does for the download half.
// SendAbortXferPacket (3058) goes by the non-virtual three-argument
// SendUDPPacket (912-922), which the test override (75-80) does call through,
// and lands without that step.
//
// The viewer's two messages enter through the pin's own handlers.
// HandleSendXferPacket (10354-10358) and HandleAbortXfer (10366-10370) are
// both queued on the client's JobEngine (the dispatch rows 8591-8592 carry
// `true`), which drops every job before Start(), so the tool invokes those two
// private static handler bodies by reflection: the handler code, the packet
// casts and the event wiring are the pin's, and only the queueing layer, which
// carries nothing the handler can observe, is bypassed.
//
// generate writes fixtures/xfer-upload/observations.json; verify recomputes
// and compares.

using System.Collections;
using System.Net;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

public static class Program
{
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000736");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-000000000737");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000738");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    const uint LastPacket = 0x8000_0000;

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: XferUploadOracle generate|verify <directory> --revision <40 hex>");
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
            Console.WriteLine("xfer-upload oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine("xfer-upload oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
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
        var document = new JsonObject
        {
            ["tool"] = "tools/xfer-upload-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/World/Estate/EstateTerrainXferHandler.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/OutgoingPacket.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Source/OpenSim.Framework/IClientAPI.cs"),
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["region"] = Region.ToString(),
            // The byte pattern every case fills a file with, the same one
            // tools/xfer-oracle records: byte i of the file is i % modulus.
            ["pattern"] = "byte i of the file is (i % modulus) as a byte; the modulus names the pattern",
            // Util.GetNextXferID (Util.cs 691-700) hands out the value before
            // the increment of a process-wide static that Util.cs 159 seeds at
            // 5000, so the id each case's ask carries depends on how many
            // uploads ran before it in this process. The recording carries the
            // id the pin actually took and the replay uses it rather than
            // generating one.
            ["cases"] = new JsonArray(),
        };
        var cases = (JsonArray)document["cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            PacketsInOrder,
            RepeatPacketConfirmedNotAppended,
            PacketAheadWaitsSilently,
            DeclaredSizeOverMaxRefused,
            NegativeDeclaredSizeRefused,
            GrownPastMaxRefused,
            FirstPacketTooShortRefused,
            AbortEndsIt,
            ForeignXferIdDropped,
            EmptyFileOnePacket,
            SinglePacketWholeFile,
            MaxSizeExactBoundary,
            ManyPacketsInOrder,
            NameEncoding,
            NameEmpty,
            NameTrailingNul,
            NameEmbeddedNul,
            NameLoneNul,
            NameTwoTrailingNuls,
        })
        {
            cases.Add(build());
        }
        return document;
    }

    #region The world

    /// One viewer's upload on the pin's own client stack: the handler
    /// subscribed where `HandleUploadTerrain` subscribes it (1844-1847), the
    /// abort guard `AbortTerrainXferHandler` (1721-1730) applies, and the
    /// reflection handles the outbox drain and the state dump read through.
    /// One world per case, so no case inherits another's bytes or id.
    sealed class World : IDisposable
    {
        public readonly TestLLUDPServer Udp;
        public readonly LLUDPClient Client;
        public readonly LLClientView View;
        public readonly EstateTerrainXferHandler Handler;

        /// The reasons `TerrainUploadFailed` fired since the last clear (145).
        public readonly List<string> Failures = new();

        /// The name and bytes `TerrainUploadDone` fired with (155).
        public string DoneName;
        public byte[] DoneData;

        /// Whether the abort guard released the upload (1725-1727).
        public bool Dropped;

        readonly FieldInfo outboxes = Field("m_packetOutboxes");
        readonly FieldInfo nextPacket = HandlerField("m_nextPacket");
        readonly FieldInfo doneFlag = HandlerField("m_done");
        readonly FieldInfo dataStream = HandlerField("m_data");
        static readonly MethodInfo HandleSend = HandlerMethod("HandleSendXferPacket");
        static readonly MethodInfo HandleAbort = HandlerMethod("HandleAbortXfer");

        static FieldInfo Field(string name) =>
            typeof(LLUDPClient).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"LLUDPClient has no field {name}");

        static FieldInfo HandlerField(string name) =>
            typeof(EstateTerrainXferHandler)
                .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"EstateTerrainXferHandler has no field {name}");

        static MethodInfo HandlerMethod(string name) =>
            typeof(LLClientView).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Static)
            ?? throw new InvalidOperationException($"LLClientView has no handler method {name}");

        public static World Open(string fileName, long maxSize)
        {
            Scene scene = new SceneHelpers().SetupScene("XferUploadOracle", Region, 1000, 1000);
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, Remote, 0, 0);
            var session = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            var view = new LLClientView(scene, udp, client, session, Agent, Session, 1);
            // The pin's own construction (59-65). RequestStartXfer is a step,
            // not part of the opening, so the recording shows the ask.
            var handler = new EstateTerrainXferHandler(view, fileName, maxSize);
            var world = new World(udp, client, view, handler);
            world.Attach();
            return world;
        }

        World(TestLLUDPServer udp, LLUDPClient client, LLClientView view, EstateTerrainXferHandler handler)
        {
            Udp = udp;
            Client = client;
            View = view;
            Handler = handler;
        }

        /// The subscriptions the pin's caller makes: `OnXferReceive` at
        /// `EstateManagementModule.cs` 1845, `OnAbortXfer` at 1846 with the
        /// guard 1721-1730 applies, and the two events the handler raises.
        void Attach()
        {
            View.OnXferReceive += Handler.XferReceive;
            View.OnAbortXfer += (sender, xferId) =>
            {
                if (Handler.XferID == xferId)
                {
                    Dropped = true;
                    View.OnXferReceive -= Handler.XferReceive;
                }
            };
            Handler.TerrainUploadDone += (name, data, sender) =>
            {
                DoneName = name;
                DoneData = data;
            };
            Handler.TerrainUploadFailed += (reason, sender) => Failures.Add(reason);
        }

        public void Dispose()
        {
            try
            {
                // The recorded packets are already taken; closing stops
                // whatever the client view started, as the viewer-bakes wire
                // and tools/xfer-oracle both do.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        /// `RequestStartXfer` (78-82): take the process-wide next id and ask
        /// the viewer to start sending the file.
        public ulong Ask()
        {
            Handler.RequestStartXfer(View);
            return Handler.XferID;
        }

        /// The viewer's data packet, through `HandleSendXferPacket`
        /// (10354-10358), which reads the id, the number with its high bit and
        /// the payload and raises `OnXferReceive`.
        public void Packet(ulong xferId, uint number, byte[] data)
        {
            var packet = new SendXferPacketPacket();
            packet.XferID.ID = xferId;
            packet.XferID.Packet = number;
            packet.DataPacket.Data = data;
            HandleSend.Invoke(null, new object[] { View, packet });
        }

        /// The viewer's abort, through `HandleAbortXfer` (10366-10370), which
        /// reads the id and raises `OnAbortXfer`.
        public void Abort(ulong xferId)
        {
            var packet = new AbortXferPacket();
            packet.XferID.ID = xferId;
            packet.XferID.Result = 5;
            HandleAbort.Invoke(null, new object[] { View, packet });
        }

        /// How many of `TestLLUDPServer.PacketsSent` have been run through the
        /// pin's `SendPacketData` already.
        int packetsTaken;

        /// The datagrams the outboxes hold, in slot then queue order. The
        /// handler's three senders all pass `ThrottleOutPacketType.Asset`
        /// (LLClientView.cs 6056, 6065, 3058); a packet in any other slot is
        /// recorded with its own slot, which the replay compares.
        public JsonArray Drain()
        {
            // Two of the handler's three senders go through LLClientView's
            // OutPacket (6056, 6065), which ends at the virtual SendPacket
            // (12970, LLUDPServer.cs 687-709) — and TestLLUDPServer overrides
            // that one to record the packet and return
            // (Mock/TestLLUDPServer.cs 62-67), so it never reaches
            // SendPacketData and never lands in an outbox. The third,
            // SendAbortXferPacket (3058), calls the non-virtual three-argument
            // SendUDPPacket (912-922), which the test override (75-80) does
            // call through, and it lands. Run each recorded packet through the
            // pin's own SendPacketData (763-835), which is the very next thing
            // the base SendPacket does with the bytes (705-706), so the ask and
            // the confirms are queued by the pin's code and read out below like
            // the abort.
            List<Packet> sentPackets = Udp.PacketsSent;
            List<ThrottleOutPacketType> categories = Udp.CategoriesSent;
            while (packetsTaken < sentPackets.Count)
            {
                Packet packet = sentPackets[packetsTaken];
                ThrottleOutPacketType category = categories[packetsTaken];
                packetsTaken++;
                // The base splits a variable-block packet past the MTU
                // (691-701) into several datagrams. None of the handler's three
                // is near it, and a split one would record as pieces the replay
                // could not name as one message.
                if (packet.Length + 20 > LLUDPServer.MTU)
                {
                    throw new InvalidOperationException(
                        $"{packet.Type} is {packet.Length} bytes and the base would split it");
                }
                Udp.SendPacketData(Client, packet.ToBytes(), packet.Type, category, null);
            }

            var sent = new JsonArray();
            Array boxes = (Array)outboxes.GetValue(Client);
            for (int slot = 0; slot < boxes.Length; slot++)
            {
                var queue = (DoubleLocklessQueue<OutgoingPacket>)boxes.GetValue(slot);
                while (queue.Dequeue(out OutgoingPacket packet))
                {
                    byte[] data = new byte[packet.Buffer.DataLength];
                    Array.Copy(packet.Buffer.Data, data, data.Length);
                    sent.Add(PacketRecord(slot, packet.Category, data));
                }
            }
            return sent;
        }

        /// The handler's whole observable state after a step (50-56): the
        /// number of the packet expected next, whether it is over, how many
        /// bytes it holds and the id it was started with, plus whether the
        /// abort guard released it.
        public JsonObject State()
        {
            var data = (MemoryStream)dataStream.GetValue(Handler);
            return new JsonObject
            {
                ["next_packet"] = (uint)nextPacket.GetValue(Handler),
                ["done"] = (bool)doneFlag.GetValue(Handler),
                ["bytes"] = data.Length,
                ["xfer_id"] = (long)Handler.XferID,
                ["dropped"] = Dropped,
            };
        }

        /// One datagram as the outbox held it, which is not yet what the
        /// socket would see: the sequence is 0 in every recorded datagram,
        /// because `SendPacketData` queues the packet (826-831) and
        /// `SendPacketFinal` — the only place the sequence is stamped
        /// (1119-1124) — runs when the send loop transmits a queued packet,
        /// after the drain below reads it. Flags, zerocoding and bodies are
        /// the pin's, and the port does not assign sequence numbers. Only
        /// the six header bytes are read here: the ask and the two confirms
        /// are zero-coded (`SendXferRequest` 6055 and `SendConfirmXfer`
        /// 6064 both set `Header.Zerocoded`), and a coded body's fields are
        /// not at the offsets the plain ones are. The message number, the
        /// xfer id, the confirmed packet number and the abort's reason are
        /// read back by the replay through `ferroan_protocol`'s own parser,
        /// which zero-decodes first; the whole datagram is the evidence
        /// either way.
        static JsonObject PacketRecord(int slot, ThrottleOutPacketType category, byte[] data)
        {
            if (data.Length < 7)
                throw new InvalidOperationException($"the datagram is {data.Length} bytes, under the header");
            return new JsonObject
            {
                ["slot"] = slot,
                ["category"] = (int)category,
                ["flags"] = (int)data[0],
                ["sequence"] = (long)ReadBe32(data, 1),
                ["extra"] = (int)data[5],
                ["length"] = data.Length,
                ["datagram"] = Convert.ToHexString(data).ToLowerInvariant(),
            };
        }
    }

    static uint ReadBe32(byte[] data, int offset) =>
        ((uint)data[offset] << 24) | ((uint)data[offset + 1] << 16)
        | ((uint)data[offset + 2] << 8) | data[offset + 3];

    /// `byte i of the file is i % modulus`, the pattern the download recording
    /// uses, so the two fixtures fill a file the same way.
    static byte[] Pattern(int modulus, int bytes)
    {
        var data = new byte[bytes];
        for (int i = 0; i < bytes; i++)
            data[i] = (byte)(i % modulus);
        return data;
    }

    /// The first packet's shape: the file's size as a four-byte little-endian
    /// signed integer, then the payload (EstateTerrainXferHandler.cs 114-119).
    static byte[] First(int fileSize, params byte[] data)
    {
        var packet = new byte[4 + data.Length];
        BitConverter.GetBytes(fileSize).CopyTo(packet, 0);
        data.CopyTo(packet, 4);
        return packet;
    }

    #endregion

    #region Step helpers

    /// One step: the action, what it sent, the handler's state after it, the
    /// branch the pin took and the events it fired.
    static JsonObject Step(JsonObject head, string reply, JsonObject state, JsonArray sent,
        List<string> failures, string doneName, byte[] doneData)
    {
        var step = new JsonObject { ["sent"] = sent, ["state"] = state, ["reply"] = reply };
        foreach (KeyValuePair<string, JsonNode> field in head)
            step[field.Key] = field.Value?.DeepClone();
        step["completed"] = doneData == null
            ? null
            : JsonSerializer.SerializeToNode(new
            {
                name = doneName,
                len = doneData.Length,
                bytes = Convert.ToHexString(doneData).ToLowerInvariant(),
            });
        step["failed"] = failures.Count == 0 ? null : JsonSerializer.SerializeToNode(failures);
        return step;
    }

    /// The `RequestStartXfer` step.
    static JsonObject AskStep(World world, string file, long max)
    {
        ulong id = world.Ask();
        return Step(
            new JsonObject { ["op"] = "ask", ["file"] = file, ["max"] = max, ["id"] = (long)id },
            "asked",
            world.State(),
            world.Drain(),
            world.Failures,
            world.DoneName,
            world.DoneData);
    }

    /// One `SendXferPacket` step. The reply is the branch the pin took. The
    /// three that do not depend on the packet's bytes — `gone` for a released
    /// upload, `foreign` for 89-90, `awaited` for 108-109 and `reconfirmed`
    /// for 101-105 — are read off the handler's state before the call;
    /// `refused` and `taken` are read off what the call did after it, because
    /// 115-123 decides the refusal from the packet's own bytes.
    static JsonObject PacketStep(World world, ulong id, uint number, byte[] data)
    {
        world.Failures.Clear();
        world.DoneName = null;
        world.DoneData = null;
        bool dropped = world.Dropped;
        string reply;
        if (dropped)
            reply = "gone";
        else if (world.Handler.XferID != id)
            reply = "foreign";
        else
        {
            uint next = NextPacket(world);
            bool done = DoneFlag(world);
            uint sent = number & ~LastPacket;
            if (done || sent < next)
                reply = "reconfirmed";
            else if (sent > next)
                reply = "awaited";
            else
                reply = null;
        }
        world.Packet(id, number, data);
        if (reply is null)
            reply = world.Failures.Count > 0 ? "refused" : "taken";
        return Step(
            new JsonObject
            {
                ["op"] = "packet",
                ["id"] = (long)id,
                ["number"] = (long)number,
                ["data"] = Convert.ToHexString(data).ToLowerInvariant(),
            },
            reply,
            world.State(),
            world.Drain(),
            world.Failures,
            world.DoneName,
            world.DoneData);
    }

    /// One `AbortXfer` step. `ended` is the guard at 1725 matching this
    /// upload's own id; `left_running` is any other id.
    static JsonObject AbortStep(World world, ulong id)
    {
        world.Failures.Clear();
        world.DoneName = null;
        world.DoneData = null;
        bool before = world.Dropped;
        world.Abort(id);
        return Step(
            new JsonObject { ["op"] = "abort", ["id"] = (long)id },
            world.Dropped && !before ? "ended" : "left_running",
            world.State(),
            world.Drain(),
            world.Failures,
            world.DoneName,
            world.DoneData);
    }

    static uint NextPacket(World world) =>
        (uint)typeof(EstateTerrainXferHandler)
            .GetField("m_nextPacket", BindingFlags.NonPublic | BindingFlags.Instance)
            .GetValue(world.Handler);

    static bool DoneFlag(World world) =>
        (bool)typeof(EstateTerrainXferHandler)
            .GetField("m_done", BindingFlags.NonPublic | BindingFlags.Instance)
            .GetValue(world.Handler);

    static JsonObject Case(string name, string why, JsonArray steps) =>
        new JsonObject { ["name"] = name, ["why"] = why, ["steps"] = steps };

    #endregion

    #region The cases

    /// The row's first three closures: the ask, the packets appended in order
    /// and the assembled file (EstateTerrainXferHandler.cs 78-82, 125-134,
    /// 153-156). The pin's own test asserts the same six bytes
    /// (EstateTerrainTests.cs 79-91).
    static JsonObject PacketsInOrder()
    {
        using World world = World.Open("terrain.raw", 1000);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0, First(6, 1, 2)));
        steps.Add(PacketStep(world, world.Handler.XferID, 1, new byte[] { 3, 4 }));
        steps.Add(PacketStep(world, world.Handler.XferID, 2 | LastPacket, new byte[] { 5, 6 }));

        return Case(
            "packets_in_order",
            "RequestStartXfer asks with the name and the process-wide id (78-82); packet 0 starts with the file's size as a four-byte little-endian signed integer (112-119); packets 1 and 2 append after it (127); the high bit on 2 is the last packet (130-134) and fires TerrainUploadDone with the six bytes assembled (147-150, 153-156). Each taken packet is confirmed with the number the viewer sent (129).",
            steps);
    }

    /// The row's deduplication closure (99-105) and the wait (108-109), the
    /// pin's own `APacketSentAgainIsConfirmedAgainButTakenOnce`
    /// (EstateTerrainTests.cs 95-108).
    static JsonObject RepeatPacketConfirmedNotAppended()
    {
        using World world = World.Open("terrain.raw", 1000);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        // The viewer's confirm of packet 0 was lost, so it sent 0 again.
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        // Ahead of the one expected: neither taken nor confirmed.
        steps.Add(PacketStep(world, id, 2 | LastPacket, new byte[] { 9 }));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4 }));
        // Done now, so the repeat takes the 101 branch and only confirms.
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4 }));

        return Case(
            "repeat_packet_confirmed_not_appended",
            "A packet already taken is confirmed again with the number it was sent with and not appended (99-105), because appending it twice would corrupt the file; a packet ahead of the next one waits, sending nothing (108-109); once the last packet is taken m_done is set (132) and every later packet takes the 101 branch. The assembled file is the four bytes 1 2 3 4 (127).",
            steps);
    }

    /// The wait on its own: an ahead packet sends nothing at all, and the two
    /// packets either side of it are taken in order.
    static JsonObject PacketAheadWaitsSilently()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 1, new byte[] { 3, 4 }));
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4 }));

        return Case(
            "packet_ahead_waits_silently",
            "Packet 1 arrives before packet 0, so it is ahead of the one expected: the viewer waits for the confirm of the packet before it, the region sends nothing and appends nothing (108-109). Packet 0 then arrives and is taken (125-129), and packet 1 again is the one expected now and is taken (127-129), completing the file (130-134).",
            steps);
    }

    /// The declared-size refusal (117-118) and the abort it sends (144).
    static JsonObject DeclaredSizeOverMaxRefused()
    {
        using World world = World.Open("terrain.raw", 10);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 10) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0, First(11, 1, 2)));

        return Case(
            "declared_size_over_max_refused",
            "The first packet declares 11 bytes against a maximum of 10 (117-118): the upload is done (138), the hand-built AbortXfer goes out (144, LLClientView.SendAbortXferPacket 3047-3060) and TerrainUploadFailed fires with the reason that names both numbers (118, 145). Nothing is appended and no file completes.",
            steps);
    }

    /// A declared size under zero (117), whose text names the negative number.
    static JsonObject NegativeDeclaredSizeRefused()
    {
        using World world = World.Open("terrain.raw", 1000);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0, First(-5, 1, 2)));

        return Case(
            "negative_declared_size_refused",
            "Utils.BytesToInt reads the first packet's four bytes as a signed little-endian integer (117), so a negative declaration is refused by the `declared < 0` half of the test and the reason text carries the negative number itself: \"The terrain file is too large for this region (-5 bytes, 1000 at most).\" (118). An unsigned read would say 4294967291 and take the other half of the test.",
            steps);
    }

    /// The accumulated-size refusal (122-123), the pin's own second half of
    /// `AFileTooLargeForTheRegionIsRefused` (EstateTerrainTests.cs 121-125).
    static JsonObject GrownPastMaxRefused()
    {
        using World world = World.Open("t.raw", 4);
        var steps = new JsonArray { AskStep(world, "t.raw", 4) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4, 5 }));

        return Case(
            "grown_past_max_refused",
            "Packet 0 declares 4 and carries 2 bytes, which fit (122). Packet 1 would take the file to 5 against a maximum of 4, so the second refusal fires with its own text, which names only the maximum (123): \"The terrain file is too large for this region (4 bytes at most).\" The abort goes out (144), the two bytes already taken stay (127 ran once) and no file completes.",
            steps);
    }

    /// A first packet too short for the file's size (115-116), the pin's own
    /// `AFirstPacketTooShortIsRefused` (EstateTerrainTests.cs 129-137), and
    /// what the done flag does to the packets after it.
    static JsonObject FirstPacketTooShortRefused()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0 | LastPacket, new byte[] { 1, 2 }));
        steps.Add(PacketStep(world, id, 1, new byte[] { 7 }));

        return Case(
            "first_packet_too_short_refused",
            "Packet 0 carries two bytes, under the four the file's size needs (115-116): the upload is done (138), the abort goes out (144) and TerrainUploadFailed fires \"The terrain file was not sent correctly.\" (145). The next packet then takes the 101 branch, because m_done is set: it is confirmed again and appended to nothing (101-105).",
            steps);
    }

    /// The abort (the row's "an abort ends it"), through the pin's own
    /// `HandleAbortXfer` and the guard `AbortTerrainXferHandler` applies.
    static JsonObject AbortEndsIt()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        // An abort for another transfer leaves this one running.
        steps.Add(AbortStep(world, id + 1));
        steps.Add(PacketStep(world, id, 1, new byte[] { 3 }));
        // The abort for this transfer's own id releases it.
        steps.Add(AbortStep(world, id));
        // And a packet after the release reaches nothing.
        steps.Add(PacketStep(world, id, 2, new byte[] { 4 }));

        return Case(
            "abort_ends_it",
            "An AbortXfer (Low 157) whose id is not the upload's leaves it running, so packet 1 is still taken (EstateManagementModule.AbortTerrainXferHandler 1722-1727). The abort with the upload's own id releases it: the handler is unsubscribed (1808) and the packet after it reaches nothing, appends nothing and is confirmed by nobody. The pin's alert at 1728 is P5.18g's and is not recorded here.",
            steps);
    }

    /// 89-90: a packet whose id is not this upload's is dropped without a word.
    static JsonObject ForeignXferIdDropped()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id + 1, 0, First(4, 1, 2)));
        steps.Add(PacketStep(world, id, 0, First(4, 7, 8)));

        return Case(
            "foreign_xfer_id_dropped",
            "A packet carrying another upload's id returns at 89-90 before the lock: nothing is sent, not even a confirm, and nothing is appended. The packet with this upload's own id is then taken (125-129); it is packet 0 and carries no last-packet bit, so the upload stays open — the recording carries `done` false, `next_packet` 1, no completed file and the two bytes 7 8 held (127-128). Completing the file is 130-134 and this case does not reach it.",
            steps);
    }

    /// An empty file: the four size bytes and the last-packet bit, one packet.
    static JsonObject EmptyFileOnePacket()
    {
        using World world = World.Open("t.raw", 16);
        var steps = new JsonArray { AskStep(world, "t.raw", 16) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, new byte[] { 0, 0, 0, 0 }));

        return Case(
            "empty_file_one_packet",
            "Packet 0 declares 0 and carries nothing after its four size bytes (114-119, 127 with offset 4), and its number carries the last-packet bit (130): the upload is done and TerrainUploadDone fires with an empty file (153-156). One confirm goes out (129).",
            steps);
    }

    /// One packet that is the whole file, size and payload together.
    static JsonObject SinglePacketWholeFile()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, First(3, 7, 8, 9)));

        return Case(
            "single_packet_whole_file",
            "One packet carries the size, the three bytes and the last-packet bit at once (112-119, 127, 130-134): the file is the three bytes 7 8 9 and the upload is done after one confirm (129).",
            steps);
    }

    /// The size bound is inclusive: a declaration exactly at the maximum is
    /// taken (117), and so is a file that grows to exactly it (122).
    static JsonObject MaxSizeExactBoundary()
    {
        using World world = World.Open("t.raw", 6);
        var steps = new JsonArray { AskStep(world, "t.raw", 6) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(6, 1, 2)));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4, 5, 6 }));

        return Case(
            "max_size_exact_boundary",
            "Both comparisons are strict: a declared size above the maximum is refused (117-118) and the accumulated length above it is refused (122-123), so declaring exactly 6 against a maximum of 6 and growing to exactly 6 bytes are both taken. The file is the six bytes 1 2 3 4 5 6 and the upload completes (130-134).",
            steps);
    }

    /// Forty packets of 100 bytes: the order and the counting at a size the
    /// one-packet cases cannot reach, with the accumulation bound never fired.
    static JsonObject ManyPacketsInOrder()
    {
        const int Payload = 100;
        const int Packets = 40;
        byte[] file = Pattern(251, Payload * Packets);
        using World world = World.Open("many.raw", Payload * Packets);
        var steps = new JsonArray { AskStep(world, "many.raw", Payload * Packets) };
        ulong id = world.Handler.XferID;

        var first = new byte[4 + Payload];
        BitConverter.GetBytes(file.Length).CopyTo(first, 0);
        file.AsSpan(0, Payload).CopyTo(first.AsSpan(4));
        steps.Add(PacketStep(world, id, 0, first));
        for (int n = 1; n < Packets; n++)
        {
            var payload = new byte[Payload];
            file.AsSpan(n * Payload, Payload).CopyTo(payload);
            uint number = (uint)n | (n == Packets - 1 ? LastPacket : 0u);
            steps.Add(PacketStep(world, id, number, payload));
        }

        return Case(
            "many_packets_in_order",
            "Forty packets of 100 bytes, packet 0 carrying the size and packet 39 carrying the last-packet bit (112-119, 127, 130-134). Every packet is confirmed with the number it was sent with (129), m_nextPacket counts to 40 (128) and the assembled file is the whole 4000 bytes in order, which is what the row means by the bytes assembled matching the pin's.",
            steps);
    }

    /// The file name's bytes: `Utils.StringToBytes(m_name)` (81) decides them,
    /// and a name the estate tool typed is not necessarily ASCII.
    static JsonObject NameEncoding()
    {
        const string Name = "terréain-中.raw";
        using World world = World.Open(Name, 1000);
        var steps = new JsonArray { AskStep(world, Name, 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, First(2, 5, 6)));

        return Case(
            "name_encoding",
            "RequestStartXfer puts Utils.StringToBytes(m_name) in the RequestXfer's variable Filename field (81, LLClientView.SendXferRequest 6047-6057), and the name is whatever the viewer's estate tool typed (LLClientView.cs 11253-11255). This case names the file with a two-byte and a three-byte character so the recording carries the encoding the pin actually writes; the replay reads the same bytes out of the ask datagram it compares.",
            steps);
    }

    /// One name shape's case, the five the review's fix round added. The ask
    /// carries `Utils.StringToBytes(name)` (81) in the `Filename` field, and
    /// the measurement behind the rule — the pinned `Utils.StringToBytes`
    /// itself — is `fixtures/region-write/cases/stringtobytes.txt`, produced by
    /// `tools/region-write-oracle`'s `StringToBytesCases`. These cases carry
    /// the half the replay compares: what the pinned handler's own ask puts on
    /// the wire for each shape. One packet with the size and the last-packet
    /// bit then finishes the upload, so the recording also carries the name
    /// `TerrainUploadDone` fires with (155) — the same name, U+0000 included.
    static JsonObject NameShape(string label, string name, string why)
    {
        using World world = World.Open(name, 1000);
        var steps = new JsonArray { AskStep(world, name, 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, First(2, 5, 6)));
        return Case("name_" + label, why, steps);
    }

    /// The empty name: the helper's first empty return, so the field is zero
    /// bytes and not the one-byte `00` the plain append writes.
    static JsonObject NameEmpty() => NameShape(
        "empty",
        "",
        "The name is empty, so `Utils.StringToBytes(m_name)` (81) answers its first empty return and the ask's `Filename` field goes out with a length of 0 and nothing behind it — not the one-byte `00` the plain 'the text plus one NUL' writes. The pinned assembly's own answer is `fixtures/region-write/cases/stringtobytes.txt`'s `stringtobytes empty -> len=0`, and the datagram here is the pinned handler's; the fields behind the name align only when the lengths happen to match, so a one-byte field would shift every one of them. One packet with the size and the last-packet bit then completes the upload, and the recording carries the name `TerrainUploadDone` fires with (155): the empty one.");

    /// The trailing-U+0000 name: the counted length does not carry it, so the
    /// field is three bytes and not four.
    static JsonObject NameTrailingNul() => NameShape(
        "trailing_nul",
        "ab\0",
        "The name is `ab` plus one U+0000 and the pin's counted length does not carry that last character: `Utils.StringToBytes` answers the three bytes `616200` — the pinned assembly's own row, `fixtures/region-write/cases/stringtobytes.txt`'s `stringtobytes trailing-nul -> len=3 hex=616200` — where appending one NUL to the whole text would answer the four `61620000`. Both the field's length byte and its body differ from the plain append, and the variable fields behind it in the coded body shift with the length.");

    /// The embedded-U+0000 name: the copy stops at the NUL and the rest of the
    /// allocation keeps its zero, so the body differs while the length happens
    /// to match.
    static JsonObject NameEmbeddedNul() => NameShape(
        "embedded_nul",
        "ab\0cd",
        "The name carries U+0000 in the middle: the pin's copy stops at it and the rest of the allocation keeps its zero initialiser, so `Utils.StringToBytes` answers the six bytes `616200000000` (`stringtobytes embedded-nul -> len=6 hex=616200000000`). Copying every byte and appending one NUL gives `616200636400` — the same length, so the fields behind it still align, and a different body: `cd` where the pin writes the allocation's zeros.");

    /// The lone-U+0000 name: the counted length shrinks to 0, the helper's
    /// second empty return, and the field is zero bytes like the empty name's.
    static JsonObject NameLoneNul() => NameShape(
        "lone_nul",
        "\0",
        "The name is one U+0000. The counted length shrinks to 0, which is the helper's second empty return — the `nbytes == 0` test after the count — so the field goes out with a length of 0 like the empty name's and not the one-byte `00` the plain append writes. No `stringtobytes` row carries it: the Q616a rows that carry a U+0000 are `ab` plus a trailing one and `ab` plus an embedded one, and a lone U+0000 is the shape the review's fix named, measured here off the pinned handler's own ask.");

    /// Two trailing U+0000: the case that tells a counted length shrinking by
    /// the one apart from one trimming every trailing U+0000.
    static JsonObject NameTwoTrailingNuls() => NameShape(
        "two_trailing_nuls",
        "a\0\0",
        "The name is `a` plus two U+0000, and the counted length shrinks by the one the last character takes and not by both: the pinned ask carries the length `03` and the field `610000` — `a` and the allocation's two zeros — where a count trimming every trailing U+0000 would answer the two bytes `6100` under a length of `02`. This is the case that tells the two rules apart, and the pin's is the shrink by the one; the plain append would have answered the four bytes `61000000`.");

    #endregion
}