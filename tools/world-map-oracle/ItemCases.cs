// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The map-item reply's datagrams from the pinned C# (Q744, P5.56).
//
// One pinned method runs here and nothing else decides a value:
//   LLClientView.SendMapItemReply (LLClientView.cs 2037-2110), which writes the
//     MapItemReply datagrams for a list of mapItemReply rows
//     (MapItemReplyStruct.cs 33-73) over the UDP client.
//
// It does not go through the packet pool. The method hand-rolls the datagram:
// a static ten-byte header (2030-2035), the agent id at 10 (2044), the flag at
// 26 (2045), the item type at 30 (2048), the item count at 34 (2050) and the
// rows from 35 (2064-2073), each row's name written by Util.osUTF8Getbytes with
// a terminator (Util.cs 2958-3070) whose length byte counts that terminator.
// A batch is cut where the row crosses the arm `MAXPAYLOAD - pos`, armed once
// per datagram and not once per row (2054, 2075, 2096-2097), the crossing row
// is copied to the head of the next one (2084-2085), and an empty batch sends
// nothing at all (2103).
//
// The harness at the foot of this file is a copy of the one SearchCases.cs
// carries and the one Program.cs builds for SendMapBlock: an uninitialized
// LLUDPServer with a real socket, a real LLUDPClient under a full token bucket,
// and an uninitialized LLClientView holding the two. Every member is read back
// after it is set. The drain walks the client's outboxes in category order
// through the server's own SendPacketFinal, because SendUDPPacket only queues,
// and it refuses a send that did not land on Land: this writer has one category
// and a second one would be a behaviour change the recording must not absorb
// quietly. `IsActive` is left alone, as Program.Capture leaves it, because the
// method reads neither it nor anything else on the view beyond the three
// members the harness sets.
//
// Nothing wall-clock-derived is recorded and no row is random: the ids are
// written out, so the recording repeats. The nine item-type numbers are read off
// the assembly the pin links rather than written out here (`GridItemTypes`).

using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.WorldMapOracle;

/// The map-item reply cases, as one recording.
public static class ItemCases
{
    /// The agent every case answers for. `SendMapItemReply` writes it at 10
    /// (2044), so a fixed id keeps the recording reproducible.
    static UUID Agent => new("07440000-0000-0000-0000-000000000000");

    // The four types the cases ask for are the enum's own members cast to the
    // `uint` `SendMapItemReply` takes, and not numbers written out here. A
    // literal would be a number nothing witnesses: each case's own `item_type`
    // is handed back to the writer and recorded with its datagrams, so a mistyped
    // one leaves the recording self-consistent and every check green while the
    // case's name names a type it never asked for. `grid_item_type` carries all
    // nine numbers the assembly answers, and the crate compares its own
    // constants against that list.
    const uint AgentLocations = (uint)GridItemType.AgentLocations;

    /// `GridItemType.Telehub`: a hub, which the pin's row carries with a zero id.
    const uint Telehub = (uint)GridItemType.Telehub;

    /// `GridItemType.LandForSale`: the type at maturity below 2.
    const uint LandForSale = (uint)GridItemType.LandForSale;

    /// `GridItemType.AdultLandForSale`: the same at maturity 2.
    const uint AdultLandForSale = (uint)GridItemType.AdultLandForSale;

    /// Every case, in the order the recording reads, prefixed by the numbers the
    /// cases name.
    public static object Run()
    {
        var cases = new List<object>
        {
            // 2103: `if (count > 0)`. A region with no green dots and no land
            // for sale answers a MapItemRequest with silence, not with an empty
            // reply, so the recording has to show zero datagrams and not an
            // empty packet.
            Case("empty", Agent, 0, AgentLocations, []),

            // One green dot: the pin's own row shape, `UUID.Zero` for the id, a
            // hash for the name and Extra 1 (WorldMapModule.cs 434-439).
            Case("one-green-dot", Agent, 0, AgentLocations,
                [Row(1, 1, UUID.Zero, Hash(0), 1, 0)]),

            // `if (srcstr.Length == 0) return 0;` (Util.cs 2976-2977): the
            // length byte is 0 and no terminator follows (2072-2073).
            Case("empty-name", Agent, 0, AgentLocations, [Row(1, 1, UUID.Zero, "", 1, 0)]),

            // `dstlen = maxdstlen - 1` = 254 (Util.cs 2993) and the loop stops
            // at `dstend` in bytes, so 300 characters write 254 and the
            // terminator makes the field's whole 255 — a 288-byte row.
            Case("long-name", Agent, 0, LandForSale,
                [Row(1, 1, Id(1), new string('a', 300), 1024, 500)]),

            // The source stop is 254 UTF-16 code units (Util.cs 2993-2994)
            // while the destination stop is in bytes, so 200 two-byte
            // characters write 127 of them and fill `dstlen`'s 254 exactly:
            // the guard is `dst + 1 >= dstend` (3016), which reserves one byte
            // and not one whole character. The terminator makes the field's
            // whole 255, so this row is the same 288 bytes as `long-name`'s and
            // its datagram the same 323 — a port that stopped on a character
            // boundary would write 252 and a 321-byte datagram, and the
            // recording tells the two apart.
            Case("multibyte-name", Agent, 0, LandForSale,
                [Row(1, 1, Id(1), new string('é', 200), 1024, 500)]),

            // 33 rows of 35 bytes against an arm of `1200 - 35` = 1165:
            // `35 + 35n < 1165` holds to n = 32 and fails at n = 33, so the
            // first datagram carries 32 rows and the 33rd is copied to the head
            // of the second (2084-2096).
            Case("arm-cut", Agent, 0, AgentLocations, Items(33, "A")),

            // The arm's exact value, which `arm-cut` and `many-short` leave
            // unpinned: neither's rows land within a byte of it, so an arm read
            // as `1200 - 34` cuts them at the same row. Five 226-byte rows
            // (32 fixed, one length byte and a 193-byte field from a 192-character
            // name) put the fifth at `35 + 5 × 226` = 1165 exactly, and the test
            // is `pos < capacity`, so it is not taken: the first datagram carries
            // four and 939 bytes, and the crossing row leaves alone at 261. A
            // header read as 34 would arm at 1166, take the fifth row and send
            // one 1165-byte datagram — which is the arm's own length, and the
            // reason the boundary is worth a case of its own.
            Case("arm-boundary", Agent, 0, LandForSale, Items(5, new string('a', 192))),

            // 288-byte rows: the first arm takes three (35 + 3 × 288 = 899, and
            // the fourth would reach 1187), and the row that crossed is copied
            // to the head of the next datagram, which re-arms at
            // `1200 - (288 + 35)` = 877 (2096) — lower than the first arm,
            // because the carried row now sits inside the datagram. That arm
            // takes one more row and no more, so the sixth cuts too and the six
            // leave as three datagrams: 899 carrying three, 611 carrying two and
            // 323 carrying the last. Five would leave as two and would not show
            // the re-arm at all — the second arm takes the same two rows whether
            // it is 877 or the first datagram's 1165 — so six is the fewest that
            // witnesses it.
            Case("carry-long-row", Agent, 0, LandForSale, Items(6, new string('a', 300))),

            // 60 rows of "Home" — 38 bytes each — across three datagrams: 29,
            // then the re-armed 28 at an arm of 1127, then the last 3. The
            // middle one is the arm at 2097 doing its work; a per-row re-arm
            // would pack more into it.
            Case("many-short", Agent, 0, AgentLocations, Items(60, "Home")),

            // `Utils.IntToBytesSafepos` writes Extra and Extra2 as signed words
            // (2067-2068) and `UIntToBytesSafepos` writes x and y unsigned
            // (2064-2065), so an extreme value goes out as its own bits.
            Case("extremes", Agent, 0, LandForSale,
                [Row(uint.MaxValue, 0, new("ffffffff-ffff-ffff-ffff-ffffffffffff"), "Sold",
                    int.MinValue, -1)]),

            // The writer never masks the flag (2045). The low 16 bits are taken
            // by the module's remote-fetch path (WorldMapModule.cs 866, and
            // again on a cached answer's re-send at 676); its local call sites
            // hand the word over raw (444, 462, 513, 567, 584, 625). A case with
            // the high bits set shows the writer passing them through.
            Case("raw-flags", Agent, 0xFFFF_FFFF, AgentLocations, [Row(1, 1, UUID.Zero, Hash(0), 1, 0)]),

            // The type is echoed from the call, and the pin's own callers do not
            // always send the type the request asked for: green dots go out as 6
            // and a telehub as 1 whatever was requested (WorldMapModule.cs 567
            // and 584), and land for sale as 7 or 10 by maturity (590-592,
            // sent at 625). The remote-fetch path sends the module's own four
            // types, `itemTypesForcedSend` at 733, whatever the request named.
            Case("type-telehub", Agent, 0, Telehub,
                [Row(1, 1, UUID.Zero, "Telehub", 0, 0)]),
            Case("type-agent-locations", Agent, 0, AgentLocations,
                [Row(1, 1, UUID.Zero, Hash(0), 1, 0)]),
            Case("type-land-for-sale", Agent, 0, LandForSale,
                [Row(1, 1, Id(7), "For sale", 2048, 1000)]),
            Case("type-adult-land-for-sale", Agent, 0, AdultLandForSale,
                [Row(1, 1, Id(7), "For sale", 2048, 1000)]),
        };

        return new { grid_item_type = GridItemTypes(), cases };
    }

    /// `GridItemType`'s numbers, read off the assembly the pin links rather than
    /// written out here. The enum is not in the Tranquillity source tree: it
    /// ships in `OpenMetaverse.dll` from the `UtopiaSkye.OpenMetaverse` package
    /// the pin references, which is also where `UUID` is *not* — the two share a
    /// namespace across two assemblies, so the type is named rather than found by
    /// scanning. A constant copied into Rust by eye is a number nothing
    /// witnesses, and the module's own `case (int)GridItemType.X` arms prove the
    /// names and not the values; reflection over the linked assembly makes every
    /// one of them a measurement, including the five the module answers with
    /// nothing and the gap at 5, which is why the list is sorted by value and not
    /// by name. The assembly's own name and version ride along, so a pin that
    /// moves the package moves the recording.
    static object GridItemTypes()
    {
        var assembly = typeof(GridItemType).Assembly;
        var name = assembly.GetName();
        return new
        {
            assembly = name.Name,
            version = name.Version?.ToString(),
            type = typeof(GridItemType).FullName,
            values = typeof(GridItemType)
                .GetFields(BindingFlags.Public | BindingFlags.Static)
                .Select(field => (Member: field.Name, Value: (uint)field.GetValue(null)!))
                .OrderBy(pair => pair.Value)
                .Select(pair => new { name = pair.Member, value = pair.Value })
                .ToArray(),
        };
    }

    /// One case: the rows handed to the pin, and the datagrams it wrote.
    static object Case(string name, UUID agent, uint flags, uint itemType, mapItemReply[] rows)
    {
        var harness = Harness.New(agent);
        harness.View.SendMapItemReply(rows, itemType, flags);
        var datagrams = harness.Drain();
        return new
        {
            name,
            agent = agent.ToString(),
            flags,
            item_type = itemType,
            item_count = rows.Length,
            items = rows
                .Select(row => (object)new
                {
                    x = row.x,
                    y = row.y,
                    id = row.id.ToString(),
                    name = row.name,
                    extra = row.Extra,
                    extra2 = row.Extra2,
                })
                .ToArray(),
            datagrams = datagrams
                .Select(bytes => (object)new
                {
                    length = bytes.Length,
                    hex = Hex(bytes),
                })
                .ToArray(),
        };
    }

    /// `mapItemReply(uint pX, uint pY, UUID pId, string pName, int pExt1,
    /// int pExt2)` (MapItemReplyStruct.cs 42-50), the constructor the module's
    /// three cases use.
    static mapItemReply Row(uint x, uint y, UUID id, string name, int extra, int extra2) =>
        new(x, y, id, name, extra, extra2);

    /// `count` rows whose name is `name`, the ids distinct so a recording that
    /// dropped or reordered a row cannot read the same.
    static mapItemReply[] Items(int count, string name)
    {
        var rows = new mapItemReply[count];
        for (int index = 0; index < count; ++index)
            rows[index] = Row((uint)(100 + index), (uint)(200 + index), Id(index), name, index, -index);
        return rows;
    }

    /// A deterministic non-zero id. `new UUID(string)` reads the leading id and
    /// throws on a malformed one, so a typo here fails the recording rather than
    /// reading as a zero.
    static UUID Id(int index) => new(string.Format("00000000-0000-0000-0000-{0:D12}", index));

    /// `Util.Md5Hash(m_regionName + tc.ToString())`'s shape (WorldMapModule.cs
    /// 404-405): 32 lower-case hex characters, which is what a green dot's name
    /// is on the wire. The hash itself is wall-clock-derived and is not
    /// reproduced here; a fixed string of the same length and spelling is, so
    /// the name field's bytes are the pin's and the value is not.
    static string Hash(int index) => string.Format("{0:x32}", index);

    // ------------------------------------------------------- the harness -----

    /// A fresh socket, server shell, client and view, as `Program.Capture`
    /// builds them and as `SearchCases.Harness` copies them. The datagrams are
    /// read after the drain runs. The server socket stays open for the drain's
    /// sends; the process is short-lived.
    sealed class Harness
    {
        private Harness(LLUDPServer server, LLUDPClient client, UdpClient listener)
        {
            Server = server;
            Client = client;
            Listener = listener;
        }

        public LLClientView View { get; private init; } = null!;
        public LLUDPServer Server { get; }
        public LLUDPClient Client { get; }
        public UdpClient Listener { get; }

        public static Harness New(UUID agent)
        {
            var listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            var remote = (IPEndPoint)listener.Client.LocalEndPoint;
            var serverSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));

            var server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", serverSocket);
            var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            var parent = new TokenBucket(null, rates.Total, rates.Total);
            var client = new LLUDPClient(server, rates, parent, 1, agent, remote, 0, 0);
            if (!client.IsConnected)
                throw new InvalidOperationException("client is not connected");

            var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(view, "m_udpServer", server);
            SetMember(view, "m_udpClient", client);
            SetMember(view, "m_agentId", agent);
            if (!agent.Equals(GetMember(view, "m_agentId")))
                throw new InvalidOperationException("m_agentId was not set");

            return new Harness(server, client, listener) { View = view };
        }

        /// The outbox drain, in category order, through the server's own final
        /// send. `SendUDPPacket` only queues (LLClientView.cs 2092 and 2108),
        /// and `LLUDPClient.DequeueOutgoing` fires a queue-empty callback that
        /// needs an `ObjectQueueEngine` this harness does not build, so the
        /// outboxes are walked in the same order and each packet handed to the
        /// server's own `SendPacketFinal`.
        ///
        /// Every send must land on `ThrottleOutPacketType.Land` (1): the writer
        /// names that category at both of its sends and nothing else, so a send
        /// anywhere else is a behaviour change and the recording refuses it
        /// rather than queueing it next to the ones it looks like.
        public byte[][] Drain()
        {
            MethodInfo send = typeof(LLUDPServer).GetMethod(
                "SendPacketFinal", BindingFlags.Instance | BindingFlags.NonPublic);
            if (send is null)
                throw new InvalidOperationException("SendPacketFinal was not found");

            Array outboxes = (Array)GetMember(Client, "m_packetOutboxes");
            int sends = 0;
            for (int category = 0; category < outboxes.Length; ++category)
            {
                if (outboxes.GetValue(category) is not object box)
                    continue;
                MethodInfo dequeue = box
                    .GetType()
                    .GetMethods(BindingFlags.Instance | BindingFlags.Public)
                    .FirstOrDefault(method => method.Name == "Dequeue" && method.GetParameters().Length == 1);
                if (dequeue is null)
                    continue;
                for (int attempt = 0; attempt < 256; ++attempt)
                {
                    object[] arguments = [null];
                    if (!(bool)dequeue.Invoke(box, arguments))
                        break;
                    if (category != 1)
                        throw new InvalidOperationException(
                            $"a packet was queued on category {category}, not on Land");
                    send.Invoke(Server, arguments);
                    ++sends;
                }
            }

            var received = new List<byte[]>();
            Listener.Client.ReceiveTimeout = 400;
            IPEndPoint from = new(IPAddress.Any, 0);
            while (true)
            {
                try
                {
                    received.Add(Listener.Receive(ref from));
                }
                catch (SocketException)
                {
                    break;
                }
            }

            if (received.Count != sends)
                throw new InvalidOperationException(
                    $"{received.Count} datagrams on the socket for {sends} sends");
            Listener.Dispose();
            return received.ToArray();
        }
    }

    static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                if (!Equals(field.GetValue(target), value))
                    throw new InvalidOperationException(name + " was not set");
                return;
            }
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null && property.CanWrite)
            {
                property.SetValue(target, value);
                if (!Equals(property.GetValue(target), value))
                    throw new InvalidOperationException(name + " was not set");
                return;
            }
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    static object GetMember(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
                return field.GetValue(target)!;
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null)
                return property.GetValue(target)!;
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();
}