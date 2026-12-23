// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q735 (P5.18j): Xfer download observations from the pinned XferModule, run
// on the pin's own client stack. The row names the C# sites; every
// observation here runs the pin's own code.
//
// The world is the viewer-bakes pattern: SceneHelpers' scene, a
// TestLLUDPServer that is never started, a real LLUDPClient and a real
// LLClientView, and a real XferModule wired through NewClient (199-204).
// SendXferPacket ends at the non-virtual three-argument SendUDPPacket
// (LLUDPServer.cs 912-922), which TestLLUDPServer does not intercept, so the
// recorded datagrams are dequeued from LLUDPClient's own per-category
// outboxes (156, 513-527) by reflection; each buffer is the pin's
// hand-built SendXferPacket datagram (LLClientView.cs 2991-3038) exactly as
// the socket would see it. The task drip the module reads comes from the
// client's own bucket (GetThrottleSetting, LLUDPClient.cs 771-777) and the
// ping from PingTimeMS (173-183); the cases set them on the real objects.
//
// The three viewer messages enter through the pin's own handlers:
// ConfirmXferPacket dispatches synchronously (8521) and goes through
// ProcessInPacket; HandleRequestXfer (8590) and HandleAbortXfer (8592) are
// queued on the client's JobEngine, which drops jobs before Start()
// (JobEngine.cs 182-185), so the oracle invokes those two handler bodies by
// reflection — the handler code, the FieldToString read (10351) and the
// event wiring are the pin's; only the queueing layer, which carries nothing
// the module can observe, is bypassed.
//
// generate writes fixtures/xfer/observations.json; verify recomputes and
// compares. The resend cases call transfersTimeTick (226-250) with a reading
// ahead of the clock, the way a heartbeat more than a timeout later would;
// the Rust replay drives the same sweeps with the arithmetic made explicit.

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
using OpenSim.Region.CoreModules.Agent.Xfer;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
// The OpenMetaverse package carries its own TokenBucket, so the client
// stack's throttle bucket needs a name of its own here.
using ThrottleBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

public static class Program
{
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000735");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-000000000736");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000737");
    static readonly UUID VFile = UUID.Parse("00000000-0000-4000-8000-000000000738");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    const uint LastPacketBit = 0x8000_0000;

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: XferOracle generate|verify <directory> --revision <40 hex>");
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
            Console.WriteLine("xfer oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine("xfer oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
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
            ["tool"] = "tools/xfer-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/Agent/Xfer/XferModule.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/ThrottleRates.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Framework/LocklessQueue.cs",
                "Source/OpenSim.Framework/Util.cs"),
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            // The file pattern every case fills with: byte i is i % modulus,
            // the same pattern the Rust unit tests and the replay use.
            ["pattern"] = "byte i of the file is (i % modulus) as a byte; the modulus names the pattern",
            ["cases"] = new JsonArray(),
        };
        var cases = (JsonArray)document["cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            StopAndWaitWalk,
            EmptyFile,
            ExactMultiple,
            CappedBurst,
            SixPacketBurst,
            PingHighClamp,
            PingLowClamp,
            DripBelowMtu,
            ResendToDrop,
            AbortMidWalk,
            DuplicateId,
            UnknownName,
            StaleAckWalk,
            AckPastLastStalls,
            ReplacementData,
            TwoTransfersResend,
            ExpirySweepRefsSurvive,
        })
        {
            cases.Add(build());
        }
        return document;
    }

    #region The world

    /// One region's download machine on the pin's own client stack: the
    /// viewer-bakes wiring, the module NewClient-subscribed to that viewer,
    /// and the reflection handles the outbox drain, the drip setting and the
    /// state dump read through. One world per case, so no case inherits
    /// another's files or transfers.
    sealed class World : IDisposable
    {
        public readonly TestLLUDPServer Udp;
        public readonly LLUDPClient Client;
        public readonly LLClientView View;
        public readonly XferModule Module;

        readonly FieldInfo buckets = Field("m_throttleCategories");
        readonly FieldInfo outboxes = Field("m_packetOutboxes");
        readonly FieldInfo newFiles = typeof(XferModule).GetField("NewFiles", BindingFlags.NonPublic | BindingFlags.Instance);
        readonly FieldInfo transfers = typeof(XferModule).GetField("Transfers", BindingFlags.NonPublic | BindingFlags.Instance);
        readonly PropertyInfo dripRate = typeof(ThrottleBucket).GetProperty("RequestedDripRate");
        static readonly MethodInfo HandleRequest = Handler("HandleRequestXfer");
        static readonly MethodInfo HandleAbort = Handler("HandleAbortXfer");
        static readonly Dictionary<string, FieldInfo> WalkFields = new();

        static FieldInfo Field(string name) =>
            typeof(LLUDPClient).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"LLUDPClient has no field {name}");

        static MethodInfo Handler(string name) =>
            typeof(LLClientView).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Static)
            ?? throw new InvalidOperationException($"LLClientView has no handler {name}");

        public static World Open()
        {
            Scene scene = new SceneHelpers().SetupScene("XferOracle", Region, 1000, 1000);
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, Remote, 0, 0);
            var session = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            var view = new LLClientView(scene, udp, client, session, Agent, Session, 1);
            var module = new XferModule();
            module.Initialise(null);
            // The pin's own wiring (199-204): the module subscribes to the
            // client's three xfer events, so the handlers below reach it
            // through the events and nothing in between.
            module.NewClient(view);
            return new World(udp, client, view, module);
        }

        World(TestLLUDPServer udp, LLUDPClient client, LLClientView view, XferModule module)
        {
            Udp = udp;
            Client = client;
            View = view;
            Module = module;
            if (newFiles == null || transfers == null || dripRate == null)
                throw new InvalidOperationException("a reflection handle was missing");
        }

        public void Dispose()
        {
            try
            {
                // The recorded packets are already taken; closing stops
                // whatever the client view started, as the viewer-bakes Wire
                // does.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        ThrottleBucket TaskBucket =>
            ((ThrottleBucket[])buckets.GetValue(Client))[(int)ThrottleOutPacketType.Task];

        /// The task drip the module reads at a request (269): the case sets
        /// the real bucket's RequestedDripRate, and the reflection is the
        /// only way below LLUDPServer.MTU's floor (ForceThrottleSetting,
        /// LLUDPClient.cs 765-769).
        public void SetDrip(int rate) => dripRate.SetValue(TaskBucket, (float)rate);

        /// The effective drip, as (int)RequestedDripRate reads it (771-777).
        public int Drip() => (int)(float)dripRate.GetValue(TaskBucket);

        public void SetPing(int ms) => Client.m_pingMS = ms;

        /// The ping the module reads at a request (270): PingTimeMS (173-183).
        public int Ping() => Client.PingTimeMS;

        /// The viewer's request, through HandleRequestXfer (10348-10352): the
        /// id and the name through Util.FieldToString, and nothing else — the
        /// upload-direction fields carry distinct values so a misread position
        /// would show. The name is NUL-padded as the viewer's fixed-length
        /// field is; FieldToString drops the last byte (1700).
        public void Request(ulong id, string fileName)
        {
            var packet = new RequestXferPacket();
            packet.XferID.ID = id;
            packet.XferID.Filename = Encoding.UTF8.GetBytes(fileName + "\0");
            packet.XferID.FilePath = 2;
            packet.XferID.DeleteOnCompletion = true;
            packet.XferID.UseBigPackets = true;
            packet.XferID.VFileID = VFile;
            packet.XferID.VFileType = -3;
            HandleRequest.Invoke(null, new object[] { View, packet });
        }

        /// The viewer's ack, through ProcessInPacket: ConfirmXferPacket
        /// dispatches synchronously (8521), so this is the pin's real entry
        /// point. The packet number keeps its high bit here; the module masks
        /// it (441).
        public void Confirm(ulong id, uint packet)
        {
            var confirm = new ConfirmXferPacketPacket();
            confirm.XferID.ID = id;
            confirm.XferID.Packet = packet;
            View.ProcessInPacket(confirm);
        }

        /// The viewer's abort, through HandleAbortXfer (10366-10370), which
        /// reads the id and nothing else.
        public void Abort(ulong id)
        {
            var packet = new AbortXferPacket();
            packet.XferID.ID = id;
            packet.XferID.Result = 5;
            HandleAbort.Invoke(null, new object[] { View, packet });
        }

        public bool Add(string fileName, byte[] data) => Module.AddNewFile(fileName, data);

        /// One resend sweep with the reading a heartbeat more than a timeout
        /// later would give (the Rust replay makes the arithmetic explicit).
        public void Tick(int aheadMs) => Module.transfersTimeTick((int)(Util.GetTimeStampMS() + aheadMs));

        public void Expire(int aheadMs) => Module.expireFiles((int)(Util.GetTimeStampMS() + aheadMs));

        /// The datagrams the outboxes hold, in slot then queue order. Every
        /// one went out on the task category (SendXferPacket's call passes
        /// isTaskInventory true, 424); a packet in any other slot is recorded
        /// with its own slot, which the replay compares.
        public JsonArray Drain()
        {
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

        static JsonObject PacketRecord(int slot, ThrottleOutPacketType category, byte[] data)
        {
            // The pin's hand-built header (2991-2996, 3007-3033): flag 0 —
            // "Xfer control must provide reliabialty" — sequence 0, extra 0,
            // message 18; the xfer id little-endian at 7, the packet number at
            // 15, the two-byte length at 19 and, on the first packet, the
            // four-byte total at 21.
            uint packetNumber = ReadLe32(data, 15);
            int varlen = data[19] | data[20] << 8;
            bool first = (packetNumber & 0x7fff_ffffu) == 0;
            if (data.Length != 21 + varlen)
                throw new InvalidOperationException(
                    $"the datagram is {data.Length} bytes but declares {varlen}");
            if (first && varlen < 4)
                throw new InvalidOperationException("the first packet declares under its total");
            return new JsonObject
            {
                ["slot"] = slot,
                ["category"] = (int)category,
                ["flags"] = (int)data[0],
                ["sequence"] = (long)ReadBe32(data, 1),
                ["extra"] = (int)data[5],
                ["message"] = (int)data[6],
                ["xfer_id"] = (long)ReadLe64(data, 7),
                ["packet"] = (long)packetNumber,
                ["varlen"] = varlen,
                ["total_len"] = first ? JsonValue.Create((int)ReadLe32(data, 21)) : null,
                ["datagram"] = Convert.ToHexString(data).ToLowerInvariant(),
            };
        }

        /// The module's two dictionaries after a step: the files by name with
        /// their references and data lengths, the transfers by id with the
        /// walk state (320-331). Sorted, so the order the pin's dictionaries
        /// happen to enumerate in never rides the fixture; the two-transfer
        /// case uses ascending ids, where insertion order and the Rust side's
        /// sorted order agree.
        public JsonNode State()
        {
            var files = new JsonArray();
            var newFiles = (IDictionary)this.newFiles.GetValue(Module);
            var names = new List<string>();
            foreach (DictionaryEntry entry in newFiles)
                names.Add((string)entry.Key);
            names.Sort(StringComparer.Ordinal);
            foreach (string name in names)
            {
                object data = newFiles[name];
                Type type = data.GetType();
                int refs = (int)type.GetField("refsCount").GetValue(data);
                int length = ((byte[])type.GetField("Data").GetValue(data)).Length;
                files.Add(new JsonObject { ["name"] = name, ["refs"] = refs, ["data_len"] = length });
            }

            var live = new JsonArray();
            var table = (IDictionary)this.transfers.GetValue(Module);
            var ids = new List<ulong>();
            foreach (object key in table.Keys)
                ids.Add((ulong)key);
            ids.Sort();
            foreach (ulong id in ids)
            {
                var transfer = (XferModule.XferDownLoad)table[id];
                live.Add(new JsonObject
                {
                    ["id"] = (long)id,
                    ["file"] = transfer.FileName,
                    ["deleted"] = transfer.isDeleted,
                    ["last_ack"] = WalkInt(transfer, "lastAckPacket"),
                    ["last_sent"] = WalkInt(transfer, "lastSentPacket"),
                    ["retries"] = WalkInt(transfer, "retries"),
                    ["last_packet"] = WalkInt(transfer, "LastPacket"),
                    ["last_bytes"] = WalkInt(transfer, "lastBytes"),
                    ["burst"] = WalkInt(transfer, "burstSize"),
                });
            }
            return new JsonObject { ["files"] = files, ["transfers"] = live };
        }

        static int WalkInt(object transfer, string name)
        {
            if (!WalkFields.TryGetValue(name, out FieldInfo field))
            {
                field = transfer.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
                    ?? throw new InvalidOperationException($"XferDownLoad has no field {name}");
                WalkFields[name] = field;
            }
            return (int)field.GetValue(transfer);
        }
    }

    static uint ReadLe32(byte[] data, int offset) =>
        data[offset] | (uint)(data[offset + 1] << 8) | (uint)(data[offset + 2] << 16) | (uint)(data[offset + 3] << 24);

    static uint ReadBe32(byte[] data, int offset) =>
        (uint)(data[offset] << 24 | data[offset + 1] << 16 | data[offset + 2] << 8 | data[offset + 3]);

    static ulong ReadLe64(byte[] data, int offset)
    {
        ulong value = data[offset];
        for (int i = 1; i < 8; i++)
            value |= (ulong)data[offset + i] << (8 * i);
        return value;
    }

    #endregion

    #region Steps and cases

    static byte[] Pattern(int modulus, int bytes)
    {
        var data = new byte[bytes];
        for (int i = 0; i < bytes; i++)
            data[i] = (byte)(i % modulus);
        return data;
    }

    static void Finish(World world, JsonObject step)
    {
        step["sent"] = world.Drain();
        step["state"] = world.State();
    }

    /// An `add` step carries its own file spec — name, bytes and pattern — so
    /// the replay builds the same buffer; a case that registers a name twice
    /// (the replacement and the two-reference cases) says so in its steps.
    static JsonObject AddStep(World world, string file, int bytes, int modulus)
    {
        byte[] data = Pattern(modulus, bytes);
        bool returned = world.Add(file, data);
        var step = new JsonObject
        {
            ["op"] = "add",
            ["file"] = file,
            ["bytes"] = bytes,
            ["pattern"] = $"mod{modulus}",
            ["returned"] = returned,
        };
        Finish(world, step);
        return step;
    }

    static JsonObject RequestStep(World world, ulong id, string file)
    {
        var step = new JsonObject { ["op"] = "request", ["id"] = (long)id, ["file"] = file };
        world.Request(id, file);
        Finish(world, step);
        return step;
    }

    static JsonObject ConfirmStep(World world, ulong id, uint packet)
    {
        var step = new JsonObject { ["op"] = "confirm", ["id"] = (long)id, ["packet"] = (long)packet };
        world.Confirm(id, packet);
        Finish(world, step);
        return step;
    }

    static JsonObject AbortStep(World world, ulong id)
    {
        var step = new JsonObject { ["op"] = "abort", ["id"] = (long)id };
        world.Abort(id);
        Finish(world, step);
        return step;
    }

    static JsonObject TickStep(World world, int aheadMs)
    {
        var step = new JsonObject { ["op"] = "tick", ["ahead_ms"] = aheadMs };
        world.Tick(aheadMs);
        Finish(world, step);
        return step;
    }

    static JsonObject ExpireStep(World world, int aheadMs)
    {
        var step = new JsonObject { ["op"] = "expire", ["ahead_ms"] = aheadMs };
        world.Expire(aheadMs);
        Finish(world, step);
        return step;
    }

    /// The case's own document: the readings the replay repeats (the effective
    /// drip and ping) and the steps with what each one sent and left behind.
    static JsonObject Case(string name, string why, World world, JsonArray steps) =>
        new()
        {
            ["name"] = name,
            ["why"] = why,
            ["drip"] = world.Drip(),
            ["ping_set"] = world.Client.m_pingMS,
            ["ping"] = world.Ping(),
            ["steps"] = steps,
        };

    static JsonObject StopAndWaitWalk()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 100, "walk"),
            ConfirmStep(world, 100, 0),
            ConfirmStep(world, 100, 1),
            ConfirmStep(world, 100, 2 | LastPacketBit),
            ConfirmStep(world, 100, 2 | LastPacketBit),
            ConfirmStep(world, 100, 2 | LastPacketBit),
        };
        return Case(
            "stop_and_wait_walk",
            "The default readings (task drip 18500, ThrottleRates.cs 49; ping 20, LLUDPClient.cs 243) size the burst to zero (269-273), so StartSend (365-393) sends packet 0 and each ack sends the next (434-455); the last packet carries the high bit (413-421); the first ack of it advances the walk and the SendPacket past the end finds nothing to send (408-409), the repeat ack completes (444-448), and a third finds no transfer (290-298).",
            world,
            steps);
    }

    static JsonObject EmptyFile()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "void", 0, 251),
            RequestStep(world, 101, "void"),
            ConfirmStep(world, 101, 0),
            ConfirmStep(world, 101, 0),
        };
        return Case(
            "empty_file",
            "A zero-length file: StartSend sets LastPacket 0, lastBytes 0 and a burst of zero (369-374), so the one packet carries pktid 0x80000000; SendXferPacket adds the four total-length bytes to the declared length on the first packet (LLClientView.cs 3011-3012), so the varlen is 4, the four zero total bytes sit at 21 and the datagram is 25 bytes (3023-3028, 3036) — the zero-varlen branch (3016-3020) needs a non-first zero-length packet, which SendPacket (406-427) never produces; the first ack advances past the last packet and sends nothing, the repeat ack completes.",
            world,
            steps);
    }

    static JsonObject ExactMultiple()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "block", 1000, 251),
            RequestStep(world, 102, "block"),
            ConfirmStep(world, 102, 0),
            ConfirmStep(world, 102, 0),
        };
        return Case(
            "exact_multiple",
            "A file of exactly one payload: the remainder zero becomes a whole payload and the last packet number steps back (377-383), so the single packet carries the high bit and the full 1000 bytes, and there is no empty trailing packet.",
            world,
            steps);
    }

    static JsonObject CappedBurst()
    {
        using World world = World.Open();
        world.SetPing(2000);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 103, "wall"),
            ConfirmStep(world, 103, 0),
        };
        return Case(
            "capped_burst",
            "ping 2000 with the default drip: (18500 >> 10) * 2000 >> 10 is 35, capped to 32 (269-273), so the start sends packets 0..32 and ack 0 sends packet 33, the last of the 34-packet file.",
            world,
            steps);
    }

    static JsonObject SixPacketBurst()
    {
        using World world = World.Open();
        world.SetDrip(65536);
        world.SetPing(100);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 104, "wall"),
            ConfirmStep(world, 104, 0),
        };
        return Case(
            "six_packet_burst",
            "task drip 65536 with ping 100: (65536 >> 10) * 100 >> 10 is 6 (269-273), so the start sends packets 0..6 and ack 0 sends packet 7.",
            world,
            steps);
    }

    static JsonObject PingHighClamp()
    {
        using World world = World.Open();
        world.SetDrip(4096);
        world.SetPing(5000);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 105, "wall"),
            ConfirmStep(world, 105, 0),
        };
        return Case(
            "ping_high_clamp",
            "m_pingMS 5000: PingTimeMS clamps to 2000 (LLUDPClient.cs 173-183), so the burst is (4096 >> 10) * 2000 >> 10 = 7 and the start sends packets 0..7; an unclamped 5000 would size 19 and send twenty packets, which the recording tells apart.",
            world,
            steps);
    }

    static JsonObject PingLowClamp()
    {
        using World world = World.Open();
        world.SetDrip(262144);
        world.SetPing(1);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 106, "wall"),
            ConfirmStep(world, 106, 0),
        };
        return Case(
            "ping_low_clamp",
            "m_pingMS 1: PingTimeMS floors to 10 (LLUDPClient.cs 173-183), so the burst is (262144 >> 10) * 10 >> 10 = 2 and the start sends packets 0..2; an unclamped 1 would size 0 and send one packet, which the recording tells apart.",
            world,
            steps);
    }

    static JsonObject DripBelowMtu()
    {
        using World world = World.Open();
        world.SetDrip(1000);
        world.SetPing(2000);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 107, "wall"),
            ConfirmStep(world, 107, 0),
        };
        return Case(
            "drip_below_mtu",
            "task drip 1000, below the LLUDPServer.MTU 1400 that ForceThrottleSetting (LLUDPClient.cs 765-769) would floor; the module reads the bucket's RequestedDripRate directly (771-777), so (1000 >> 10) is 0 and the burst is the one-packet floor even at ping 2000.",
            world,
            steps);
    }

    static JsonObject ResendToDrop()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 110, "walk"),
            TickStep(world, 20000),
            TickStep(world, 20000),
            TickStep(world, 20000),
            TickStep(world, 20000),
            TickStep(world, 20000),
            ConfirmStep(world, 110, 2 | LastPacketBit),
        };
        return Case(
            "resend_to_drop",
            "No acks: each transfersTimeTick (226-250) runs checkTime (457-486) on a reading twenty seconds ahead, past the timeout of five ping times clamped to 1 s (464-468). The resend burst is the un-acked span lastSentPacket - lastAckPacket (476-477), SendBurst re-bases the deadline to the clock plus a second's slack (403), and the fifth expiry drops the transfer (++retries > 4, 470-473); the ack after the drop finds no transfer (290-298).",
            world,
            steps);
    }

    static JsonObject AbortMidWalk()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 120, "walk"),
            ConfirmStep(world, 120, 0),
            AbortStep(world, 120),
            ConfirmStep(world, 120, 1),
        };
        return Case(
            "abort_mid_walk",
            "AbortXfer (302-312) ends the transfer: done() nulls the data and the table loses it, so the ack that would have sent packet 1 finds no transfer (290-298).",
            world,
            steps);
    }

    static JsonObject DuplicateId()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "shared", 2500, 251),
            AddStep(world, "shared", 2500, 251),
            RequestStep(world, 130, "shared"),
            RequestStep(world, 130, "shared"),
            RequestStep(world, 131, "shared"),
            RequestStep(world, 132, "shared"),
        };
        return Case(
            "duplicate_id",
            "AddNewFile under a held name increments refs and replaces the data (160-165); the first request starts the transfer and decrements (281, RemoveOrDecrementFile 213-224 removes at 1), the repeat request for the same id finds the transfer already there and does nothing (264-266), the second request starts and removes the file at refs 1, and a third request finds no name and warns (284-287).",
            world,
            steps);
    }

    static JsonObject UnknownName()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "real", 10, 251),
            RequestStep(world, 140, "ghost"),
            RequestStep(world, 141, "real"),
        };
        return Case(
            "unknown_name",
            "RequestXfer for a name the module holds no file for warns and starts nothing (284-287); the registered file is untouched, so a later request for it still walks.",
            world,
            steps);
    }

    static JsonObject StaleAckWalk()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 150, "walk"),
            ConfirmStep(world, 150, 0),
            ConfirmStep(world, 150, 0),
            ConfirmStep(world, 150, 0),
        };
        return Case(
            "stale_ack_walk",
            "An ack that neither advances lastAckPacket nor matches LastPacket falls through to SendPacket(lastSentPacket + 1) (441-453): the stale ack 0 still sends the next unsent packet, and the third stale ack finds the clamp past the end (408-409).",
            world,
            steps);
    }

    static JsonObject AckPastLastStalls()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 160, "walk"),
            ConfirmStep(world, 160, 5),
            ConfirmStep(world, 160, 5),
            ConfirmStep(world, 160, 5),
            ConfirmStep(world, 160, 5),
            AbortStep(world, 160),
        };
        return Case(
            "ack_past_last_stalls",
            "An ack above LastPacket sets lastAckPacket past the last packet, so the == LastPacket completion (444) never matches and the walk stalls: the third ack sends nothing past the end and the fourth sends nothing at all. Only AbortXfer (302-312) ends it — a viewer bug the port reproduces, recorded in docs/found/Q735.md.",
            world,
            steps);
    }

    static JsonObject ReplacementData()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "terrain-ish", 2500, 251),
            AddStep(world, "terrain-ish", 3000, 199),
            RequestStep(world, 170, "terrain-ish"),
            ConfirmStep(world, 170, 0),
            ConfirmStep(world, 170, 1),
            ConfirmStep(world, 170, 2 | LastPacketBit),
            ConfirmStep(world, 170, 2 | LastPacketBit),
        };
        return Case(
            "replacement_data",
            "AddNewFile under a held name replaces the data and refreshes refs (160-165), so the walk carries the replacement's 3000 bytes — three packets, the last a whole payload — under the name the first registration took.",
            world,
            steps);
    }

    static JsonObject TwoTransfersResend()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "a", 2500, 251),
            AddStep(world, "b", 1000, 199),
            RequestStep(world, 100, "a"),
            RequestStep(world, 200, "b"),
            TickStep(world, 20000),
        };
        return Case(
            "two_transfers_resend",
            "Two live transfers under one sweep: transfersTimeTick snapshots the table and runs checkTime on each (229-247); with no acks each resend burst is the un-acked span clamped to the last packet (476-477, 397-401), so the three-packet transfer re-sends packets 0 and 1 and the one-packet transfer re-sends packet 0 alone, in table order — ascending ids, where insertion order and the Rust side's sorted order agree.",
            world,
            steps);
    }

    static JsonObject ExpirySweepRefsSurvive()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "old", 2500, 251),
            AddStep(world, "old", 2500, 251),
            ExpireStep(world, 400000),
            RequestStep(world, 180, "old"),
        };
        return Case(
            "expiry_sweep_refs_survive",
            "expireFiles (179-197) removes only files whose refsCount is 0 and whose age passes 120 s. A live file with refs 2 survives a four-hundred-second sweep, and the request that follows leaves refs 1 — refs never reach 0 through the module's own API, because RemoveOrDecrementFile removes at 1 (213-224), so the refs-0 branch is unreachable from the caller's side; the unit tests carry the gate arithmetic.",
            world,
            steps);
    }

    #endregion
}