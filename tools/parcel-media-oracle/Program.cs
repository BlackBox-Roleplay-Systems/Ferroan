// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Parcel media oracle for Q661 (P5.71): the two packets
// `LLClientView.SendParcelMediaUpdate` and `SendParcelMediaCommand` put on the
// wire, and the eight and three fields each carries.
//
// It runs the pin's own LLClientView over a real LLUDPClient and records the
// datagram each of its two methods sends, decoded back through the pin's own
// `Packet.BuildPacket` and checked field by field before it is recorded, so
// the capture cannot drift from the sender. The three text fields go through
// the pin's `Util.StringToBytes256` (`Util.cs` 2880-2883 at Pin10), which is
// why the cut cases are here: a 300-byte field comes back at 255 bytes and a
// NUL ends the text, both measured on the pin's own code rather than read off
// the source.
//
// What this oracle does NOT cover is the recipient filter. The pin's only
// production caller is `llParcelMediaCommandList`
// (`LSL_Api.cs` 14021-14287), and the `ForEachRootScenePresence` walk
// narrowed by `currentParcelUUID.Equals(landData.GlobalID)` (14240 and
// 14273) lives there and not in `LLClientView`; `SendParcelMediaUpdate`
// sends to the one client it is called on. Q491 (P4.G10.5) owns that
// walk's script half, and Ferroan's own filter is covered by the frame
// tests in `crates/ferroan-scene/src/frame.rs`
// (`the_parcel_media_update_reaches_only_the_roots_stamped_on_the_parcel`
// and its two neighbours), which drive the real inbound path over four
// viewers.
//
// It writes fixtures/parcel-media/. Ordinary `cargo xtask check` does not run
// it. See README.md.

using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.Framework.Scenes;
using RegionInfo = OpenSim.Framework.RegionInfo;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

static class ParcelMediaOracle
{
    static int Main(string[] args)
    {
        if (args.Length != 4 || args[2] != "--revision" || args[3].Length != 40)
        {
            Console.Error.WriteLine(
                "usage: ParcelMediaOracle <generate|verify> <fixture dir> --revision <40-hex>");
            return 2;
        }
        bool writing = args[0] == "generate";
        if (!writing && args[0] != "verify")
        {
            Console.Error.WriteLine("the action is neither generate nor verify: " + args[0]);
            return 2;
        }
        string output = args[1];
        string revision = args[3];

        string wantPin = ReferencePins.Revision("OpenSim-Tranquillity");
        if (!string.Equals(wantPin, revision, StringComparison.Ordinal))
        {
            Console.Error.WriteLine(
                $"REFERENCES.md pins OpenSim-Tranquillity at {wantPin}, not {revision}");
            return 1;
        }

        // The three text fields reach the packet through
        // `Util.StringToBytes256`, whose active overload is one line —
        // `Utils.StringToBytes(str, 255)` (`Util.cs` 2880-2883 at Pin10) — into
        // the `UtopiaSkye.OpenMetaverse` 1.2.9 package the pin's
        // `Directory.Build.props` references. The expectation below is that
        // package's own answer to the same input, never a cut this program
        // re-derives; `tools/alert-bytes-oracle` records the function over the
        // same boundaries. The version check refuses any other assembly, as
        // that oracle's does.
        string openmetaverse = typeof(Utils).Assembly.GetName().Version?.ToString() ?? "?";
        if (openmetaverse != "1.2.0.0")
        {
            Console.Error.WriteLine(
                $"openmetaverse {openmetaverse}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse 1.2.9)");
            return 1;
        }

        var agent = UUID.Parse("00000000-0000-4000-8000-000000000661");
        var session = UUID.Parse("00000000-0000-4000-8000-000000000662");
        var texture = UUID.Parse("11223344-5566-7788-9900-aabbccddeeFF");
        var nil = UUID.Zero;

        var updates = new List<UpdateCase>();
        var commands = new List<CommandCase>();

        // The eight fields, every one distinct, so a builder that drops,
        // swaps or widens one lands on a different byte.
        updates.Add(new UpdateCase
        {
            Id = "typical",
            Url = "http://example.test/stream",
            Texture = texture,
            AutoScale = 1,
            Type = "audio/x-wav",
            Desc = "the parcel's station",
            Width = 640,
            Height = 480,
            Loop = 1,
        });
        // An empty text writes a zero-length field and not a lone NUL.
        updates.Add(new UpdateCase { Id = "empty-texts" });
        // Every text field goes through the 255 cut, not only the URL: a
        // 300-byte field comes back at 254 text bytes and the NUL.
        updates.Add(new UpdateCase
        {
            Id = "all-three-cut",
            Url = new string('a', 300),
            Texture = texture,
            Type = new string('b', 300),
            Desc = new string('c', 300),
            Width = 1,
            Height = 2,
            Loop = 1,
        });
        // A NUL ends the text; the pin's two-argument overload does not pad
        // after it (TB298's padding belongs to the one-argument overload).
        updates.Add(new UpdateCase
        {
            Id = "nul-in-text",
            Url = "ab\0cd",
            Texture = texture,
            Type = "x\0y",
            Desc = "z",
            Width = 3,
            Height = 4,
            Loop = 1,
        });
        // A multi-byte character that does not fit whole is dropped, and one
        // that fits exactly is kept: 253 'a' + U+00E9 is 255 bytes and cuts,
        // 252 'a' + U+00E9 is 254 and does not.
        updates.Add(new UpdateCase
        {
            Id = "mb-straddle",
            Url = new string('a', 253) + "é",
            Texture = texture,
            Type = "t",
            Desc = "d",
            Width = 5,
            Height = 6,
            Loop = 1,
        });
        updates.Add(new UpdateCase
        {
            Id = "mb-exact",
            Url = new string('a', 252) + "é",
            Texture = texture,
            Type = "t",
            Desc = "d",
            Width = 7,
            Height = 8,
            Loop = 1,
        });
        // The loop and autoscale bytes are their own values, not bits.
        updates.Add(new UpdateCase
        {
            Id = "loop-and-scale-off",
            Url = "http://example.test/none",
            Texture = texture,
            AutoScale = 0,
            Type = "none/none",
            Desc = "",
            Width = 0,
            Height = 0,
            Loop = 0,
        });
        // The size is a signed 32-bit pair: a negative width and the most
        // negative height both reach the packet.
        updates.Add(new UpdateCase
        {
            Id = "negative-size",
            Url = "http://example.test/neg",
            Texture = texture,
            AutoScale = 1,
            Type = "video/x-msvideo",
            Desc = "negative",
            Width = -1,
            Height = int.MinValue,
            Loop = 1,
        });
        updates.Add(new UpdateCase
        {
            Id = "max-size-nil-texture",
            Url = "",
            Texture = nil,
            AutoScale = 255,
            Type = "",
            Desc = "",
            Width = int.MaxValue,
            Height = 0,
            Loop = 1,
        });

        // Every name the pin's enum carries, one case each: the packet's
        // Command is the enum cast to uint (13075), so a port that renumbers
        // or drops one sends a different value and this catches it.
        foreach (ParcelMediaCommandEnum name in Enum.GetValues(typeof(ParcelMediaCommandEnum)))
        {
            commands.Add(new CommandCase
            {
                Id = "command-" + name.ToString().ToLowerInvariant(),
                Flags = 0x4,
                Command = name,
                Time = 1.5f,
            });
        }
        // The three fields' own shapes: the whole flags word, a negative time
        // and the extremes of each.
        commands.Add(new CommandCase
        {
            Id = "command-flags-max",
            Flags = uint.MaxValue,
            Command = ParcelMediaCommandEnum.Stop,
            Time = 0f,
        });
        commands.Add(new CommandCase
        {
            Id = "command-negative-time",
            Flags = 0,
            Command = ParcelMediaCommandEnum.Play,
            Time = -1.5f,
        });
        commands.Add(new CommandCase
        {
            Id = "command-extreme-time",
            Flags = 1,
            Command = ParcelMediaCommandEnum.Loop,
            Time = float.MinValue,
        });

        var updateProbe = (ParcelMediaUpdatePacket)Packet.BuildPacket(
            PacketType.ParcelMediaUpdate);
        var commandProbe = (ParcelMediaCommandMessagePacket)Packet.BuildPacket(
            PacketType.ParcelMediaCommandMessage);

        var recorded = new List<object>();
        foreach (UpdateCase spec in updates)
        {
            byte[] got = Capture(agent, session, 15_000, view =>
                view.SendParcelMediaUpdate(spec.Url, spec.Texture, spec.AutoScale,
                    spec.Type, spec.Desc, spec.Width, spec.Height, spec.Loop));
            CheckWire(got, updateProbe);
            var decoded = (ParcelMediaUpdatePacket)Decode(got);
            RequireUpdate(decoded, spec);
            recorded.Add(UpdateRecord(spec, got, decoded));
        }
        foreach (CommandCase spec in commands)
        {
            byte[] got = Capture(agent, session, 15_000, view =>
                view.SendParcelMediaCommand(spec.Flags, spec.Command, spec.Time));
            CheckWire(got, commandProbe);
            var decoded = (ParcelMediaCommandMessagePacket)Decode(got);
            RequireCommand(decoded, spec);
            recorded.Add(CommandRecord(spec, got, decoded));
        }

        Console.WriteLine("update " + updates.Count + " command " + commands.Count
            + " cases recorded");

        string json = JsonSerializer.Serialize(new Dictionary<string, object>
        {
            ["revision"] = revision,
            ["runtime"] = Environment.Version.ToString(),
            ["openmetaverse"] = openmetaverse,
            ["cases"] = recorded,
        }, new JsonSerializerOptions { WriteIndented = true });

        if (writing)
        {
            Directory.CreateDirectory(output);
            File.WriteAllText(Path.Combine(output, "observations.json"), json + "\n", new UTF8Encoding(false));
            Console.WriteLine("ORACLE:0");
            return 0;
        }

        string path = Path.Combine(output, "observations.json");
        if (!File.Exists(path))
        {
            Console.Error.WriteLine("the fixture is missing: " + path);
            return 1;
        }
        string existing = File.ReadAllText(path, Encoding.UTF8);
        if (!string.Equals(existing.TrimEnd(), json.TrimEnd(), StringComparison.Ordinal))
        {
            File.WriteAllText(Path.Combine(output, "observations.json.expected"), json, new UTF8Encoding(false));
            Console.Error.WriteLine("the recording changed; the expected bytes are in "
                + Path.Combine(output, "observations.json.expected"));
            return 1;
        }
        Console.WriteLine("ORACLE:0");
        return 0;
    }

    /// One capture: a fresh listener, an LLUDPServer shell, an LLUDPClient at
    /// sequence 1 and an LLClientView shell over a Scene shell, with the pin's
    /// two methods driven on it. The Task outbox is flushed the way the
    /// server's send loop does and the datagram is checked against the probe
    /// packet's own identity before it is returned.
    static byte[] Capture(UUID agent, UUID session, int capacity, Action<LLClientView> act)
    {
        using var harness = new MediaHarness(agent, session, capacity);
        act(harness.View);
        harness.Flush();
        byte[] got = harness.ReceiveOne();
        return got;
    }

    /// The update's eight fields, read back out of the pin's own decoder.
    static void RequireUpdate(ParcelMediaUpdatePacket packet, UpdateCase spec)
    {
        var data = packet.DataBlock;
        var extended = packet.DataBlockExtended;
        RequireBytes(data.MediaURL, spec.Url, "MediaURL");
        RequireId(data.MediaID, spec.Texture, "MediaID");
        Require(data.MediaAutoScale, spec.AutoScale, "MediaAutoScale");
        RequireBytes(extended.MediaType, spec.Type, "MediaType");
        RequireBytes(extended.MediaDesc, spec.Desc, "MediaDesc");
        Require(extended.MediaWidth, spec.Width, "MediaWidth");
        Require(extended.MediaHeight, spec.Height, "MediaHeight");
        Require(extended.MediaLoop, spec.Loop, "MediaLoop");
    }

    static void RequireCommand(ParcelMediaCommandMessagePacket packet, CommandCase spec)
    {
        var block = packet.CommandBlock;
        Require(block.Flags, spec.Flags, "Flags");
        Require(block.Command, (uint)spec.Command, "Command");
        Require(block.Time, spec.Time, "Time");
    }

    /// The text fields come back as the package's own `StringToBytes` wrote
    /// them. The expectation is that function's answer to the same input —
    /// `Util.StringToBytes256` is one line over it (`Util.cs` 2880-2883 at
    /// Pin10) — so this proves the sender routed each of the three fields
    /// through the 255 cut and through nothing else, without this program
    /// re-deriving the cut anywhere.
    static void RequireBytes(byte[] actual, string input, string what)
    {
        byte[] expected = Utils.StringToBytes(input, 255);
        if (!actual.AsSpan().SequenceEqual(expected))
        {
            throw new InvalidOperationException(
                $"{what} is {Hex(actual)}, not the package's {Hex(expected)}");
        }
    }

    static void RequireId(UUID actual, UUID expected, string what)
    {
        if (!actual.Equals(expected))
        {
            throw new InvalidOperationException($"{what} moved: {actual} is not {expected}");
        }
    }

    static void Require<T>(T actual, T expected, string what)
    {
        if (!EqualityComparer<T>.Default.Equals(actual, expected))
        {
            throw new InvalidOperationException($"{what} moved: {actual} is not {expected}");
        }
    }

    static object UpdateRecord(UpdateCase spec, byte[] got, ParcelMediaUpdatePacket decoded)
    {
        return new Dictionary<string, object>
        {
            ["kind"] = "update",
            ["id"] = spec.Id,
            ["input"] = new Dictionary<string, object>
            {
                ["url"] = Hex(Encoding.UTF8.GetBytes(spec.Url)),
                ["texture"] = spec.Texture.ToString(),
                ["autoScale"] = spec.AutoScale,
                ["type"] = Hex(Encoding.UTF8.GetBytes(spec.Type)),
                ["desc"] = Hex(Encoding.UTF8.GetBytes(spec.Desc)),
                ["width"] = spec.Width,
                ["height"] = spec.Height,
                ["loop"] = spec.Loop,
            },
            ["datagram"] = Hex(got),
            ["sequence"] = decoded.Header.Sequence,
            ["reliable"] = decoded.Header.Reliable,
            ["zerocoded"] = decoded.Header.Zerocoded,
            ["decoded"] = new Dictionary<string, object>
            {
                ["mediaURL"] = Hex(decoded.DataBlock.MediaURL),
                ["mediaID"] = decoded.DataBlock.MediaID.ToString(),
                ["mediaAutoScale"] = decoded.DataBlock.MediaAutoScale,
                ["mediaType"] = Hex(decoded.DataBlockExtended.MediaType),
                ["mediaDesc"] = Hex(decoded.DataBlockExtended.MediaDesc),
                ["mediaWidth"] = decoded.DataBlockExtended.MediaWidth,
                ["mediaHeight"] = decoded.DataBlockExtended.MediaHeight,
                ["mediaLoop"] = decoded.DataBlockExtended.MediaLoop,
            },
        };
    }

    static object CommandRecord(CommandCase spec, byte[] got, ParcelMediaCommandMessagePacket decoded)
    {
        return new Dictionary<string, object>
        {
            ["kind"] = "command",
            ["id"] = spec.Id,
            ["input"] = new Dictionary<string, object>
            {
                ["flags"] = spec.Flags,
                ["command"] = (int)spec.Command,
                ["commandName"] = spec.Command.ToString(),
                ["time"] = spec.Time,
            },
            ["datagram"] = Hex(got),
            ["sequence"] = decoded.Header.Sequence,
            ["reliable"] = decoded.Header.Reliable,
            ["zerocoded"] = decoded.Header.Zerocoded,
            ["decoded"] = new Dictionary<string, object>
            {
                ["flags"] = decoded.CommandBlock.Flags,
                ["command"] = decoded.CommandBlock.Command,
                ["time"] = decoded.CommandBlock.Time,
            },
        };
    }

    static string Hex(byte[] bytes)
    {
        return Convert.ToHexString(bytes);
    }

    static void CheckWire(byte[] got, Packet probe)
    {
        Packet decoded = Decode(got);
        if (decoded.GetType() != probe.GetType())
        {
            throw new InvalidOperationException(
                $"the datagram decoded to {decoded.GetType().Name}, not {probe.GetType().Name}");
        }
        RequireHeader(decoded, probe);
    }

    static Packet Decode(byte[] got)
    {
        if (got.Length < 10)
        {
            throw new InvalidOperationException("datagram shorter than the header");
        }
        int length = got.Length;
        // The zero decode expands zero-run escapes, so it can outgrow the
        // datagram; twice plus slack covers every run shape.
        byte[] zeroBuffer = new byte[got.Length * 2 + 16];
        Packet packet = Packet.BuildPacket(got, ref length, zeroBuffer);
        if (packet == null)
        {
            throw new InvalidOperationException("the datagram did not decode to a known packet");
        }
        return packet;
    }

    static void RequireHeader(Packet decoded, Packet probe)
    {
        if (decoded.Header.Sequence != 1)
        {
            throw new InvalidOperationException("the capture is not sequence 1");
        }
        if (decoded.Header.ID != probe.Header.ID)
        {
            throw new InvalidOperationException($"id {decoded.Header.ID} is not {probe.Header.ID}");
        }
        if (decoded.Header.Reliable != probe.Header.Reliable)
        {
            throw new InvalidOperationException("the reliable flag moved");
        }
        if (decoded.Header.Zerocoded != probe.Header.Zerocoded)
        {
            throw new InvalidOperationException("the zerocoded flag moved");
        }
        if (decoded.NeedValidateIDs != probe.NeedValidateIDs)
        {
            throw new InvalidOperationException("the id validation moved");
        }
    }

    sealed class UpdateCase
    {
        public string Id = "";
        public string Url = "";
        public UUID Texture = UUID.Zero;
        public byte AutoScale;
        public string Type = "";
        public string Desc = "";
        public int Width;
        public int Height;
        public byte Loop;
    }

    sealed class CommandCase
    {
        public string Id = "";
        public uint Flags;
        public ParcelMediaCommandEnum Command;
        public float Time;
    }

    /// One capture's socket, server shell, client at sequence 1 and view
    /// shell: an uninitialized LLUDPServer over a bound socket, a real
    /// LLUDPClient with the stock throttle rates, and an uninitialized
    /// LLClientView carrying the ids and a Scene shell. The packet classes,
    /// the serializers and the send path are the pin's own.
    sealed class MediaHarness : IDisposable
    {
        public UdpClient Listener { get; }
        public LLUDPClient Client { get; }
        public LLClientView View { get; }

        public MediaHarness(UUID agent, UUID session, int capacity)
        {
            Listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            IPEndPoint remote = (IPEndPoint)Listener.Client.LocalEndPoint;
            Socket serverSocket = new(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            LLUDPServer server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", serverSocket);
            ThrottleRates rates = new(new IniConfigSource(new StringReader("")));
            TokenBucket parent = new(null, rates.Total, rates.Total);
            Client = new LLUDPClient(server, rates, parent, 1, UUID.Zero, remote, 0, 0);
            if (!Client.IsConnected)
            {
                throw new InvalidOperationException("client is not connected");
            }
            // A fresh bucket starts empty and skips its first drip for 1000
            // clock seconds (`TokenBucket.cs` 184), so `RemoveTokens` finds
            // no tokens and the Task outbox would hold the capture forever.
            // Rewinding `m_lastDrip` over the whole chain lets the first drip
            // fill every bucket to its burst; the capture needs the send path
            // only, and each bucket's burst covers a packet.
            Prime(parent);
            TokenBucket adaptive = (TokenBucket)Get(Client, "m_throttleClient");
            Prime(adaptive);
            foreach (TokenBucket bucket in (Array)Get(Client, "m_throttleCategories"))
            {
                Prime(bucket);
            }
            // LLClientView's real constructor subscribes HandleHasUpdates and
            // HandleQueueEmpty (543-544); this shell skips it, and an empty
            // queue would otherwise fire the null event. The no-ops report no
            // refill: the capture needs the send path only.
            Client.HasUpdates += _ => false;
            Client.OnQueueEmpty += _ => { };
            View = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(View, "m_udpServer", server);
            SetMember(View, "m_udpClient", Client);
            SetMember(View, "m_agentId", agent);
            SetMember(View, "m_sessionId", session);
            RegionInfo info = (RegionInfo)RuntimeHelpers.GetUninitializedObject(typeof(RegionInfo));
            SetMember(info, "m_objectCapacity", capacity);
            Scene scene = (Scene)RuntimeHelpers.GetUninitializedObject(typeof(Scene));
            SetMember(scene, "<RegionInfo>k__BackingField", info);
            SetMember(View, "m_scene", scene);
        }

        /// Rewinds a bucket's first-drip skip so the next drip fills it.
        static void Prime(TokenBucket bucket)
        {
            SetMember(bucket, "m_lastDrip", Util.GetTimeStamp() - 1.0);
        }

        static void SetMember(object target, string name, object value)
        {
            for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
            {
                FieldInfo field = cursor.GetField(name,
                    BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
                if (field != null)
                {
                    field.SetValue(target, value);
                    return;
                }
            }
            throw new InvalidOperationException(name + " was not found");
        }

        static object Get(object target, string name)
        {
            FieldInfo field = target.GetType().GetField(
                name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field == null)
            {
                throw new InvalidOperationException(name + " was not found");
            }
            return field.GetValue(target);
        }

        /// Drains the client's outboxes the way `LLUDPServer`'s send loop
        /// does: `DequeueOutgoing` sends what the throttle buckets hold tokens
        /// for, until the queues run dry.
        public void Flush()
        {
            for (int i = 0; i < 64 && Client.DequeueOutgoing(); i++)
            {
            }
        }

        public byte[] ReceiveOne()
        {
            Listener.Client.ReceiveTimeout = 5000;
            IPEndPoint from = new(IPAddress.Any, 0);
            return Listener.Receive(ref from);
        }

        public void Dispose()
        {
            Listener.Dispose();
        }
    }
}