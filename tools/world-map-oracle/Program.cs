// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// World-map block observations from the pinned C#.
//
// Three pinned methods run here, and nothing else decides a value:
//   WorldMapModule.RequestMapBlocks (WorldMapModule.cs 911-984), which keeps
//     the per-agent queue and the 30 second spam block (see QueueCases.cs),
//   WorldMapModule.MapBlockFromGridRegion (WorldMapModule.cs 1110-1140), which
//     copies one grid region into one MapBlockData for a flag, and
//   LLClientView.SendMapBlock (LLClientView.cs 2119-2240), which writes the
//     MapBlockReply datagrams for a list of them.
// A grid region reaches the pin the way a region reaches one: GridRegion's
// dictionary constructor (IGridService.cs 326-409) reads the keys
// ToKeyValuePairs (411-439) writes, which is what Robust's get_region_range
// answers (GridServerPostHandler.cs 414-461) and what GridServicesConnector
// feeds it (GridServicesConnector.cs 425-474). The recording keeps that round
// trip, so a field the copy reads cannot be mistaken for a field the port
// invented.
//
// The datagrams are captured off a real LLUDPClient through a real
// LLUDPServer, as tools/object-say-oracle does for SendChatMessage.
//
// The grid range envelope runs too: ServerUtils.BuildQueryString,
// BuildXmlResponse and ParseXmlResponse over rows built in the shapes the
// handler answers and the connector reads (GridServerPostHandler.cs 414-461,
// GridServicesConnector.cs 425-474). Neither project is referenced — the
// oracle reproduces both methods' shapes by hand — so what is recorded is the
// pin's own output rather than a description of it.
//
// Five recordings come out: blocks.json, the rows, the datagrams and the grid
// range envelope; queue.json, the module's queue and block state;
// layer.json, the capability, the configuration keys and the region image
// (LayerCases.cs); search.json, the map name search (SearchCases.cs) — the
// handler's datagrams on both categories, its grid calls, its decode of the name
// field and the get_regions_by_name envelope; and items.json, the map-item
// reply's datagrams (ItemCases.cs), which runs `SendMapItemReply` over a copy
// of the harness `SendMapBlock` is captured through, as SearchCases.cs copies
// it for the name search.

using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
// Top-level statements generate a `Program` class in the global namespace, so
// the two recording files' namespace has to be named here.
using Ferroan.WorldMapOracle;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.WorldMap;
using OpenSim.Server.Base;
using OpenSim.Services.Interfaces;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;
// Both namespaces name a GridRegion and a RegionFlags; the pin's GridRegion
// constructor and the module's copy are the OpenSim ones.
using GridRegion = OpenSim.Services.Interfaces.GridRegion;
using RegionFlags = OpenSim.Framework.RegionFlags;

if (args.Length != 4 || args[2] != "--revision" || args[0] is not ("generate" or "verify"))
{
    Console.Error.WriteLine("usage: WorldMapOracle <generate|verify> <directory> --revision <sha>");
    return 2;
}

string action = args[0];
string directory = args[1];
string revision = args[3];
CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-US");

var module = new WorldMapModule();
var rows = new List<object>();
var packets = new List<object>();
var envelopes = new List<object>();

// ---------------------------------------------------------------- rows ----

// One grid region as the pin's own constructor leaves it. The values are the
// ones a shipped grid stores: a 256 square at cell 16,32 with both map images,
// two varregions, and the edges a viewer's map click can reach.
UUID TerrainA = new("11111111-2222-3333-4444-555555555555");
UUID ParcelB = new("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
UUID Zero = UUID.Zero;

rows.Add(Row(module, "square-256", "Home", 4096, 8192, 256, 256, 13, TerrainA, ParcelB, null,
    "11111111-1111-1111-1111-111111111111"));
rows.Add(Row(module, "varregion-512x256", "Wide", 0, 0, 512, 256, 2, Zero, Zero, null,
    "22222222-2222-2222-2222-222222222222"));
rows.Add(Row(module, "varregion-256x512", "Tall", 256, 512, 256, 512, 21, Zero, Zero, null,
    "33333333-3333-3333-3333-333333333333"));
rows.Add(Row(module, "no-images", "Bare", 768, 768, 256, 256, 0, Zero, Zero, null,
    "44444444-4444-4444-4444-444444444444"));
rows.Add(Row(module, "access-255", "Locked", 1024, 1024, 256, 256, 255, Zero, Zero, null,
    "55555555-5555-5555-5555-555555555555"));
rows.Add(Row(module, "size-zero", "Zeroed", 1280, 1280, 0, 0, 13, Zero, Zero, null,
    "66666666-6666-6666-6666-666666666666"));
rows.Add(Row(module, "region-flags", "Flagged", 1536, 1536, 256, 256, 13, Zero, Zero,
    RegionFlags.RegionOnline | RegionFlags.DefaultRegion,
    "77777777-7777-7777-7777-777777777777"));
rows.Add(Row(module, "empty-name", "", 1792, 1792, 256, 256, 13, Zero, Zero, null,
    "88888888-8888-8888-8888-888888888888"));
rows.Add(Row(module, "long-name", new string('n', 300), 2048, 2048, 256, 256, 13, Zero, Zero,
    null, "99999999-9999-9999-9999-999999999999"));
rows.Add(Row(module, "utf8-name", "Étage région 🦊 ini", 2304, 2304, 256, 256, 13, Zero, Zero,
    null, "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"));
rows.Add(Row(module, "negative-loc", "West", -256, -512, 256, 256, 13, Zero, Zero, null,
    "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"));

// A null grid region: GetAndSendBlocksInternal skips a null row before it
// reaches the copy, but the copy itself answers NonExistent (1110-1119).
rows.Add(NullRow(module, "null-region"));

// Rows the dictionary constructor reads differently from the one built above.
// Each is a key set Robust can answer, so the pin's own behaviour on it is
// the behaviour a region sees.
rows.Add(RowFromPairs(module, "missing-sizeY", Remove("sizeY"),
    "IGridService.cs 342-345 writes RegionSizeX, not RegionSizeY, when sizeY is absent."));
rows.Add(RowFromPairs(module, "sizeX-512-without-sizeY", Size("512", false),
    "The same else branch overwrites a parsed sizeX: 512 with no sizeY ends at 256, not 512."));
rows.Add(RowFromPairs(module, "sizeX-512-with-sizeY", Size("512", true),
    "That sizeX with sizeY present keeps 512, so the overwrite above is the absent path alone."));
rows.Add(RowFromPairs(module, "missing-sizeX", Remove("sizeX"),
    "sizeX absent takes the 256 default at 337-340."));
rows.Add(RowFromPairs(module, "both-sizes-missing", Remove("sizeX", "sizeY"),
    "Both absent: RegionSizeX ends at 256 and RegionSizeY stays 0."));
rows.Add(RowFromPairs(module, "bad-access", With("access", "999"),
    "Convert.ToByte throws, and the connector's catch answers an empty list."));
rows.Add(RowFromPairs(module, "empty-access", With("access", ""),
    "Convert.ToByte throws on an empty string."));
rows.Add(RowFromPairs(module, "bad-uuid", With("uuid", "not-a-uuid"),
    "new UUID(string) throws on a malformed id."));
rows.Add(RowFromPairs(module, "bad-texture", With("regionMapTexture", "zz"),
    "UUID.TryParse leaves the field at zero on a malformed id."));
rows.Add(RowFromPairs(module, "bad-locX", With("locX", "wide"),
    "Convert.ToInt32 throws on a non-numeric position."));
// The two readers trim the five ASCII whitespace code points and no more
// (measured over seventeen, docs/found/Q568.md), so a cell carrying a Unicode
// space is a throw here and not a number. A plain str::trim would read it.
rows.Add(RowFromPairs(module, "nbsp-locX", With("locX", "\u00A0" + "1536"),
    "Convert.ToInt32 trims the five ASCII whitespace code points, so a leading U+00A0 is a throw."));
rows.Add(RowFromPairs(module, "nbsp-access", With("access", "\u00A0" + "13"),
    "Convert.ToByte trims the same five, so the access cell is refused as well."));
// The two keys the constructor hard-reads that the block copy never carries:
// `flags` at 357-358 and `owner_uuid` at 396-397. A malformed cell in either
// throws exactly like the cells above, and the connector's catch empties the
// range, so the port refuses the row too. A `serverHttpPort` the TryParse
// refuses is not a throw (377-383): the port stays 0 and the row reads.
rows.Add(RowFromPairs(module, "bad-flags", With("flags", "wide"),
    "Convert.ToInt32 throws on a non-numeric flags cell (357-358)."));
rows.Add(RowFromPairs(module, "bad-owner", With("owner_uuid", "not-a-uuid"),
    "new UUID(ToString()) throws on a malformed owner_uuid (396-397)."));
// The two id readers accept less than a general UUID parser does, and they
// accept different things. `new UUID(string)` (329, 397) reads a leading id out
// of a longer text and refuses a braced or `urn:uuid:` cell outright;
// `UUID.TryParse` (388, 391) refuses the same two spellings and leaves its out
// parameter at zero. A port that reads either key with a parser accepting the
// braced and urn forms therefore disagrees with the pin on both sides of the
// same reply: it copies an image id the pin left at zero, and it reads a row the
// pin threw on and emptied the range for. Each spelling is recorded against the
// key that reads it, so both directions are pinned.
//
// The two readers disagree on the other side too, and that is the one a recording
// has to carry rather than assume: a text carrying a valid id followed by a tail
// is constructed by `new UUID(string)`, which reads the leading id and ignores
// the rest, and refused by `UUID.TryParse`, whose acceptance is the whole text.
// `tailed-uuid` records the constructor's side of that on the key it reads, so
// the port's choice of reader is pinned by the pin and not by a reading of it.
rows.Add(RowFromPairs(module, "braced-texture",
    With("regionMapTexture", "{11111111-2222-3333-4444-555555555555}"),
    "UUID.TryParse (388) refuses a braced id and leaves TerrainImage at zero; the row still reads."));
rows.Add(RowFromPairs(module, "urn-texture",
    With("parcelMapTexture", "urn:uuid:aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"),
    "UUID.TryParse (391) refuses a urn:uuid: cell and leaves ParcelImage at zero; the row still reads."));
rows.Add(RowFromPairs(module, "braced-uuid",
    With("uuid", "{dddddddd-dddd-dddd-dddd-dddddddddddd}"),
    "new UUID(string) (329) refuses the braced spelling of the row's own id and throws, so the catch empties the range."));
rows.Add(RowFromPairs(module, "braced-owner",
    With("owner_uuid", "{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}"),
    "new UUID(ToString()) (397) refuses a braced owner_uuid and throws the same way."));
rows.Add(RowFromPairs(module, "tailed-uuid",
    With("uuid", "11111111-2222-3333-4444-555555555555x"),
    "new UUID(string) (329) reads the leading id and ignores the tail, so the row reads; UUID.TryParse would refuse this same cell."));
rows.Add(RowFromPairs(module, "lenient-serverHttpPort", With("serverHttpPort", "abc"),
    "UInt32.TryParse (377-383) leaves the port at 0 instead of throwing."));
rows.Add(RowFromPairs(module, "no-name", Remove("regionName"),
    "RegionName stays at its String.Empty default."));

// ------------------------------------------------------------- packets ----

// SendMapBlock's own splitting, at the sizes GetAndSendBlocksInternal feeds
// it: the batch bound is 10 (1095-1099), so 9, 10 and 11 straddle it, and a
// size above 256 turns on the Size block (2134-2140).
UUID Agent = new("cccccccc-cccc-cccc-cccc-cccccccccccc");

packets.Add(Send(Agent, "one-block", 0, [Square(4096, 8192, 256, 256, 13, TerrainA, "Home")]));
packets.Add(Send(Agent, "two-blocks", 2,
    [Square(0, 0, 512, 256, 2, ParcelB, "Wide"), Square(256, 512, 256, 512, 21, Zero, "Tall")]));
packets.Add(Send(Agent, "nine-blocks", 0, Many(9)));
packets.Add(Send(Agent, "ten-blocks", 0, Many(10)));
packets.Add(Send(Agent, "eleven-blocks", 0, Many(11)));
packets.Add(Send(Agent, "big-sizes", 0,
    [Square(0, 0, 1024, 512, 13, TerrainA, "Big"), Square(1024, 0, 512, 1024, 13, ParcelB, "Bigger")]));
// A region that is narrow but tall: only the SizeY term turns the Size block
// on (2137-2140), and it turns it on for the block before it too.
packets.Add(Send(Agent, "tall-sizes", 0,
    [Square(0, 0, 256, 512, 13, Zero, "Tall"), Square(256, 0, 256, 256, 13, Zero, "Small")]));
// A region that is wide but not tall: only the SizeX term turns the Size block
// on (2132-2135), and the batch has no other region above 256.
packets.Add(Send(Agent, "wide-sizes", 0,
    [Square(0, 0, 512, 256, 13, TerrainA, "Wide"), Square(512, 0, 256, 256, 13, Zero, "Square")]));
packets.Add(Send(Agent, "zero-blocks", 0, []));
packets.Add(Send(Agent, "long-name", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('n', 300))]));
packets.Add(Send(Agent, "utf8-name", 0,
    [Square(0, 0, 256, 256, 13, Zero, "Étage région 🦊 ini")]));
packets.Add(Send(Agent, "name-255", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('x', 255))]));
// The name field's write limit is 254 bytes (Util.cs 2993, `dstlen =
// maxdstlen - 1` for the 255 the call at LLClientView.cs 2167 passes), and
// each width stops at its own bound: two bytes at 3016, a surrogate pair at
// 3029, three at 3051. Every other recorded name is ASCII or short enough that
// none of the three bounds has a capture, so these five put one at the limit.
// 200 two-byte characters fill 254 bytes with 127 of them and stop (3016).
packets.Add(Send(Agent, "wide-cut", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('\u00C9', 200))]));
// 253 ASCII bytes leave one byte of room and a two-byte character needs two, so
// 3016 breaks and the field is 253 bytes and a terminator. A port that relies on
// the loop's own bound writes the pair at 253 and runs past the 255-byte field.
packets.Add(Send(Agent, "two-byte-at-the-edge", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('n', 253) + "\u00C9 tail")]));
// 100 three-byte characters fill 252 bytes with 84 and stop (3051). The bound is
// one byte tighter than a port that reserves three bytes of room, and the
// difference is a byte written past the field.
packets.Add(Send(Agent, "triple-cut", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('\u4E00', 100))]));
// A surrogate pair needs four bytes and 3029 reserves three. At 250 bytes the
// pair fits, the field ends at 254 with its terminator, and the tail is not
// reached; at 252 it does not fit, 3029 breaks, and the pair is dropped whole
// rather than written as a half.
packets.Add(Send(Agent, "astral-fits", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('\u00C9', 125) + "\uD83E\uDD8A tail")]));
packets.Add(Send(Agent, "astral-cut", 0,
    [Square(0, 0, 256, 256, 13, Zero, new string('\u00C9', 126) + "\uD83E\uDD8A tail")]));
packets.Add(Send(Agent, "empty-name", 0, [Square(0, 0, 256, 256, 13, Zero, "")]));
packets.Add(Send(Agent, "flags-masked", 0x10002,
    [Square(4096, 8192, 256, 256, 13, ParcelB, "Home")]));
packets.Add(Send(Agent, "high-loc", 0,
    [Square(65280, 65280, 256, 256, 13, Zero, "Corner")]));

// The payload cut. MAXPAYLOAD is 1200 (LLUDPServer.cs 239) and a datagram
// arms at that less the 31-byte header; while the Size block is on, every
// entry written takes its own four off the arm as it is written
// (LLClientView.cs 2155 and 2178-2179), and a cut re-arms the carried entry's
// four with the new datagram (2213-2216). A batch of ten long-named regions
// passes it, so one SendMapBlock call becomes several datagrams and the block
// that crossed starts the next one (2184-2219).
packets.Add(Send(Agent, "split-long-names", 0, Batch(10, 200, -1)));
// The same cut with the Size block on: every datagram writes the sizes of the
// blocks it carries, and every entry takes its own four off the capacity.
packets.Add(Send(Agent, "split-with-sizes", 0, Batch(10, 200, 9)));
// The per-entry reserve's own window: ten 84-character names, 113-byte blocks
// with their terminators, and the Size block on. The pin cuts after nine,
// 31 + 113k < 1169 - 4k failing at k = 10; a reserve taken once per datagram
// fits all ten into one, 1202 bytes past MAXPAYLOAD.
packets.Add(Send(Agent, "split-per-entry-reserve", 0, Batch(10, 84, 0)));
// The second window: four 253-character names, 282-byte blocks, and the Size
// block on. The pin cuts after three, 1159 not below 1153 at the fourth; a
// once-per-datagram reserve fits all four.
packets.Add(Send(Agent, "split-four-long", 0, Batch(4, 253, 0)));
// A name at the field's bound, 255 bytes with its terminator (2167-2170), in a
// batch that cuts.
packets.Add(Send(Agent, "split-name-bound", 0, Batch(10, 255, -1)));
// One size above 256 turns the Size block on for the whole batch, including the
// blocks before it (2121-2141), with no cut.
packets.Add(Send(Agent, "mixed-sizes", 0, Batch(10, 8, 9)));

// ------------------------------------------------------------- envelope ----

// The grid range envelope, both halves of it. GridServicesConnector
// .GetRegionRange (GridServicesConnector.cs 425-474) builds the request with
// ServerUtils.BuildQueryString, posts it, parses the reply with
// ServerUtils.ParseXmlResponse and reads every Dictionary<string, object> value
// into a new GridRegion; GridServerPostHandler.GetRegionRange
// (GridServerPostHandler.cs 414-461) answers result["region" + i] per region,
// or result["result"] = "null" for none, and writes it with
// ServerUtils.BuildXmlResponse. Neither method runs here — the oracle
// references neither project — and Exchange rebuilds both shapes by hand: the
// same request dictionary, the same result, and the same per-value read into a
// new GridRegion under the 468-473 catch as a try around it. What runs is the
// pinned ServerUtils functions and GridRegion's dictionary constructor on real
// GridRegions, so the query string, the XML and the rows read back out of it
// are the pin's own.

UUID Scope = new("eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee");

var home = Region("Home", 4096, 8192, 256, 256, 13, TerrainA, ParcelB).ToKeyValuePairs();
var wide = Region("Wide", 0, 0, 512, 256, 2, Zero, Zero).ToKeyValuePairs();
var tall = Region("Tall", 256, 512, 256, 512, 21, Zero, Zero).ToKeyValuePairs();
var bare = Region("", 0, 0, 256, 256, 0, Zero, Zero).ToKeyValuePairs();
var refused = Region("Bad", 0, 0, 256, 256, 13, Zero, Zero).ToKeyValuePairs();
refused["access"] = "999";
var badflags = Region("Flagged", 512, 256, 256, 256, 13, Zero, Zero).ToKeyValuePairs();
badflags["flags"] = "wide";
var badowner = Region("Owned", 768, 256, 256, 256, 13, Zero, Zero).ToKeyValuePairs();
badowner["owner_uuid"] = "not-a-uuid";
var lenientport = Region("Ported", 1024, 256, 256, 256, 13, Zero, Zero).ToKeyValuePairs();
lenientport["serverHttpPort"] = "abc";

envelopes.Add(Exchange(Scope, [home], 4096, 4352, 8192, 8448,
    "One region: region0 and nothing else."));
envelopes.Add(Exchange(Scope, [], 0, 256, 0, 256,
    "No region: result is the string \"null\", which is not a map, so the connector reads no row."));
envelopes.Add(Exchange(Scope, [home, wide, tall], 0, 512, 0, 512,
    "Three regions, in the order the service listed them."));
envelopes.Add(Exchange(Scope, [home, bare], 0, 512, 0, 512,
    "An empty name and no images: the writer emits empty elements and the parser reads them back empty."));
envelopes.Add(Exchange(Scope, [home, refused], 0, 512, 0, 512,
    "An access the dictionary constructor refuses: the connector's catch answers no regions at all (468-473)."));
envelopes.Add(Exchange(Scope, [home, badflags], 0, 512, 0, 512,
    "A flags cell the constructor refuses: Convert.ToInt32 (357-358) throws, and the connector's catch answers no regions at all (468-473)."));
envelopes.Add(Exchange(Scope, [home, badowner], 0, 512, 0, 512,
    "An owner_uuid cell the constructor refuses: new UUID(ToString()) (396-397) throws, and the catch answers no regions at all."));
envelopes.Add(Exchange(Scope, [lenientport], 0, 512, 0, 512,
    "A serverHttpPort the TryParse refuses (377-383) is not a throw: the port stays 0 and the row reads."));
envelopes.Add(Parse("", "An empty reply is not parsed at all, which is the connector's own guard (443)."));

// --------------------------------------------------------------- write ----

var recording = new
{
    revision,
    module = "Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs",
    sender = "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
    grid_region = "Source/OpenSim.Services.Interfaces/IGridService.cs",
    connector = "Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs",
    handler = "Source/OpenSim.Server.Handlers/Grid/GridServerPostHandler.cs",
    flags = FlagSet.All,
    rows,
    packets,
    envelopes,
};

// The queue and the spam block are state on the module rather than packets on
// the wire, so they are recorded beside the datagrams and not inside them.
var queue = QueueCases.Run();

// The MapLayer capability, the four configuration keys and the two pieces of
// OnHTTPGetMapImage this recording can reach are a recording of their own: they
// are the module's HTTP and configuration surface rather than its grid rows.
var layer = LayerCases.Run(revision);

// The map name search runs the pin's own handler over a grid double and the
// pin's own decode over the packet's name field; its recording is the
// datagrams both categories carried, the calls the double took and the
// get_regions_by_name envelope (SearchCases.cs).
var search = SearchCases.Run();

// The map-item reply is the wire the region answers a MapItemRequest with
// (LLClientView.cs 2037-2110): its hand-rolled ten-byte header, the count byte
// at 34, the name field's terminator inside its length and the MAXPAYLOAD cut a
// batch of long names makes (ItemCases.cs).
var items = ItemCases.Run();

if (!Write(directory, action, "blocks", recording)
    || !Write(directory, action, "queue", queue)
    || !Write(directory, action, "layer", layer)
    || !Write(directory, action, "search", search)
    || !Write(directory, action, "items", items))
    return 1;
return 0;

/// One grid region as a registered region leaves it, endpoints included so
/// `ToKeyValuePairs` can read them (IGridService.cs 427).
static GridRegion Region(
    string name,
    int locX,
    int locY,
    int sizeX,
    int sizeY,
    byte access,
    UUID terrain,
    UUID parcel)
{
    var region = new GridRegion
    {
        RegionID = new UUID("dddddddd-dddd-dddd-dddd-dddddddddddd"),
        RegionName = name,
        RegionLocX = locX,
        RegionLocY = locY,
        RegionSizeX = sizeX,
        RegionSizeY = sizeY,
        Access = access,
        TerrainImage = terrain,
        ParcelImage = parcel,
    };
    FillEndpoints(region);
    return region;
}

/// The request in the form the connector posts and the reply in the form the
/// handler answers, both built here — neither method runs — then the rows read
/// back out of that reply. `regions` are the keys `ToKeyValuePairs` wrote,
/// which is what the handler puts under `region<i>`.
static object Exchange(
    UUID scope,
    Dictionary<string, object>[] regions,
    int xmin,
    int xmax,
    int ymin,
    int ymax,
    string note)
{
    var send = new Dictionary<string, object>
    {
        ["SCOPEID"] = scope.ToString(),
        ["XMIN"] = xmin.ToString(),
        ["XMAX"] = xmax.ToString(),
        ["YMIN"] = ymin.ToString(),
        ["YMAX"] = ymax.ToString(),
        ["METHOD"] = "get_region_range",
    };
    string query = ServerUtils.BuildQueryString(send);

    var result = new Dictionary<string, object>();
    if (regions.Length == 0)
        result["result"] = "null";
    else
    {
        for (int index = 0; index < regions.Length; ++index)
            result["region" + index] = regions[index];
    }

    string xml = ServerUtils.BuildXmlResponse(result);
    byte[] bytes = Util.UTF8NoBomEncoding.GetBytes(xml);
    var parsed = ServerUtils.ParseXmlResponse(xml);

    var rows = new List<object>();
    string thrown = null;
    try
    {
        foreach (object value in parsed.Values)
        {
            if (value is Dictionary<string, object> pair)
                rows.Add(Read(new GridRegion(pair)));
        }
    }
    catch (Exception error)
    {
        // The connector's catch (468-473): one bad row answers no regions at all.
        rows.Clear();
        thrown = error.GetType().Name;
    }

    return new
    {
        note,
        request = send,
        query,
        xml,
        xml_length = bytes.Length,
        xml_hex = Hex(bytes),
        reply_keys = parsed.Keys.ToArray(),
        reply_values = parsed.Values.Select(Value).ToArray(),
        regions = rows.ToArray(),
        thrown,
    };
}

/// `ServerUtils.ParseXmlResponse` on a reply the handler did not write, for the
/// shape the connector can meet that is not a region list.
static object Parse(string xml, string note)
{
    var parsed = ServerUtils.ParseXmlResponse(xml);
    var rows = new List<object>();
    string thrown = null;
    try
    {
        foreach (object value in parsed.Values)
        {
            if (value is Dictionary<string, object> pair)
                rows.Add(Read(new GridRegion(pair)));
        }
    }
    catch (Exception error)
    {
        rows.Clear();
        thrown = error.GetType().Name;
    }

    return new
    {
        note,
        xml,
        reply_keys = parsed.Keys.ToArray(),
        reply_values = parsed.Values.Select(Value).ToArray(),
        regions = rows.ToArray(),
        thrown,
    };
}

/// One parsed reply value: a nested map, a string, or whatever else it was.
static object Value(object value) => value switch
{
    Dictionary<string, object> map => map,
    string text => text,
    null => null,
    _ => value.ToString(),
};

/// Both recordings are pretty-printed with LF endings and a trailing newline,
/// so a regenerated file either matches the committed one byte for byte or
/// differs in a way the digest names.
static bool Write(string directory, string action, string name, object recording)
{
    var pretty = new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" };
    string json = JsonSerializer.Serialize(recording, pretty) + "\n";
    string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(json))).ToLowerInvariant();
    string path = Path.Combine(directory, name + ".json");
    string digestPath = Path.Combine(directory, name + "-digest.txt");
    if (action == "generate")
    {
        Directory.CreateDirectory(directory);
        File.WriteAllText(path, json);
        File.WriteAllText(digestPath, digest + "\n");
    }
    else if (!File.Exists(path) || File.ReadAllText(path) != json)
    {
        Console.Error.WriteLine($"world-map {name} fixture differs");
        return false;
    }
    else if (!File.Exists(digestPath) || File.ReadAllText(digestPath) != digest + "\n")
    {
        Console.Error.WriteLine($"world-map {name} digest differs");
        return false;
    }
    Console.WriteLine($"world-map {action} {name} {json.Length} bytes {digest}");
    return true;
}

// ------------------------------------------------------------- helpers ----

/// One recorded grid region: the object built above, the keys Robust would
/// answer for it, the region the pin reads back from those keys, and the block
/// each of those two makes for every flag.
static object Row(
    WorldMapModule module,
    string id,
    string name,
    int locX,
    int locY,
    int sizeX,
    int sizeY,
    byte access,
    UUID terrain,
    UUID parcel,
    RegionFlags? regionFlags,
    string regionId)
{
    var region = new GridRegion
    {
        RegionID = new UUID(regionId),
        RegionName = name,
        RegionLocX = locX,
        RegionLocY = locY,
        RegionSizeX = sizeX,
        RegionSizeY = sizeY,
        Access = access,
        TerrainImage = terrain,
        ParcelImage = parcel,
        RegionFlags = regionFlags,
    };
    // A registered region carries these (IGridService.cs 290-292), and
    // ToKeyValuePairs reads the endpoint at 427 without a null test.
    FillEndpoints(region);
    var pairs = region.ToKeyValuePairs();
    var parsed = new GridRegion(pairs);
    return new
    {
        id,
        source = "region",
        region = Read(region),
        pairs = Ordered(pairs),
        parsed = Read(parsed),
        blocks = Blocks(module, parsed),
    };
}

/// A row read from a key set the caller edited, which is how a missing or
/// malformed cell reaches the pin.
static object RowFromPairs(
    WorldMapModule module,
    string id,
    Dictionary<string, object> pairs,
    string note)
{
    object parsed;
    object[] blocks;
    string thrown = null;
    try
    {
        var region = new GridRegion(pairs);
        parsed = Read(region);
        blocks = Blocks(module, region);
    }
    catch (Exception error)
    {
        // GridServicesConnector.cs 468-473 catches every exception and answers
        // an empty list, so a throw here is an empty range for the region.
        parsed = null;
        blocks = [];
        thrown = error.GetType().Name;
    }

    return new
    {
        id,
        source = "pairs",
        note,
        pairs = Ordered(pairs),
        parsed,
        blocks,
        thrown,
    };
}

static object NullRow(WorldMapModule module, string id) => new
{
    id,
    source = "null",
    note = "MapBlockFromGridRegion with a null region (1112-1119).",
    parsed = (object)null,
    blocks = Blocks(module, null),
};

/// The region's own fields, as the copy reads them.
static object Read(GridRegion region) => new
{
    region_id = region.RegionID.ToString(),
    region_name = region.RegionName,
    loc_x = region.RegionLocX,
    loc_y = region.RegionLocY,
    size_x = region.RegionSizeX,
    size_y = region.RegionSizeY,
    access = region.Access,
    maturity = region.Maturity,
    terrain_image = region.TerrainImage.ToString(),
    parcel_image = region.ParcelImage.ToString(),
    region_flags = region.RegionFlags is null ? null : (int?)region.RegionFlags,
};

/// The block the pin makes for every flag, from one region.
static object[] Blocks(WorldMapModule module, GridRegion region) =>
    FlagSet.All.Select(flag =>
    {
        var block = new MapBlockData();
        module.MapBlockFromGridRegion(block, region, flag);
        return (object)new
        {
            flag,
            x = block.X,
            y = block.Y,
            name = block.Name,
            name_hex = block.Name is null ? null : Hex(Encoding.UTF8.GetBytes(block.Name)),
            access = block.Access,
            region_flags = block.RegionFlags,
            water_height = block.WaterHeight,
            agents = block.Agents,
            map_image_id = block.MapImageId.ToString(),
            size_x = block.SizeX,
            size_y = block.SizeY,
        };
    }).ToArray();

static Dictionary<string, object> Ordered(Dictionary<string, object> pairs) =>
    pairs.OrderBy(pair => pair.Key, StringComparer.Ordinal)
        .ToDictionary(pair => pair.Key, pair => pair.Value);

static Dictionary<string, object> Remove(params string[] keys)
{
    var pairs = BasePairs();
    foreach (string key in keys)
        pairs.Remove(key);
    return pairs;
}

static Dictionary<string, object> With(string key, object value)
{
    var pairs = BasePairs();
    pairs[key] = value;
    return pairs;
}

/// The base keys with `sizeX` replaced, and `sizeY` kept or dropped.
static Dictionary<string, object> Size(string sizeX, bool withSizeY)
{
    var pairs = withSizeY ? BasePairs() : Remove("sizeY");
    pairs["sizeX"] = sizeX;
    return pairs;
}

/// The keys a shipped region answers, taken from the pin's own writer so the
/// edited cases differ from it in one key only.
static Dictionary<string, object> BasePairs()
{
    var region = new GridRegion
    {
        RegionID = new UUID("dddddddd-dddd-dddd-dddd-dddddddddddd"),
        RegionName = "Base",
        RegionLocX = 4096,
        RegionLocY = 8192,
        RegionSizeX = 256,
        RegionSizeY = 256,
        Access = 13,
        TerrainImage = new UUID("11111111-2222-3333-4444-555555555555"),
        ParcelImage = new UUID("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"),
    };
    FillEndpoints(region);
    return region.ToKeyValuePairs();
}

/// The two endpoint fields a registered region carries and the writer reads.
static void FillEndpoints(GridRegion region)
{
    region.ExternalHostName = "127.0.0.1";
    region.HttpPort = 9001;
    region.InternalEndPoint = new IPEndPoint(IPAddress.Parse("0.0.0.0"), 9000);
}

static MapBlockData Square(
    int locX,
    int locY,
    int sizeX,
    int sizeY,
    byte access,
    UUID image,
    string name)
{
    var block = new MapBlockData();
    block.X = (ushort)(locX / Constants.RegionSize);
    block.Y = (ushort)(locY / Constants.RegionSize);
    block.SizeX = (ushort)sizeX;
    block.SizeY = (ushort)sizeY;
    block.Access = access;
    block.Name = name;
    block.MapImageId = image;
    return block;
}

static MapBlockData[] Many(int count)
{
    var blocks = new MapBlockData[count];
    for (int index = 0; index < count; ++index)
    {
        blocks[index] = Square(index * 256, 0, 256, 256, 13, UUID.Zero, $"Region {index}");
        blocks[index].MapImageId = new UUID((uint)(0x1000 + index), 0);
    }

    return blocks;
}

/// `count` blocks with distinct names of `nameLength` characters, so a batch
/// can be made to cross MAXPAYLOAD. `big` names the index whose region is
/// larger than 256, or -1 for none; that one size turns the Size block on for
/// the whole batch.
static MapBlockData[] Batch(int count, int nameLength, int big)
{
    var blocks = new MapBlockData[count];
    for (int index = 0; index < count; ++index)
    {
        string head = $"{index:D2}-";
        string name = head + new string('n', nameLength - head.Length);
        bool large = index == big;
        blocks[index] = Square(index * 256, 0,
            large ? 1024 : 256, large ? 512 : 256, 13, UUID.Zero, name);
        blocks[index].MapImageId = new UUID((uint)(0x1000 + index), 0);
    }

    return blocks;
}

/// One SendMapBlock call, captured off the wire.
static object Send(UUID agent, string id, uint flags, MapBlockData[] blocks)
{
    var list = new List<MapBlockData>(blocks);
    byte[][] datagrams = Capture(agent, list, flags);
    return new
    {
        id,
        agent = agent.ToString(),
        flags,
        count = list.Count,
        blocks = list.Select(block => (object)new
        {
            x = block.X,
            y = block.Y,
            name = block.Name,
            access = block.Access,
            region_flags = block.RegionFlags,
            water_height = block.WaterHeight,
            agents = block.Agents,
            map_image_id = block.MapImageId.ToString(),
            size_x = block.SizeX,
            size_y = block.SizeY,
        }).ToArray(),
        datagrams = datagrams.Select(bytes => (object)new
        {
            length = bytes.Length,
            hex = Hex(bytes),
        }).ToArray(),
    };
}

/// `LLClientView.SendMapBlock` over a real client, collected from a UDP
/// listener. The harness is tools/object-say-oracle's: an uninitialized server
/// with a real socket, a real `LLUDPClient` under a full token bucket, and an
/// uninitialized view holding the two. Every member is read back after it is
/// set, so a field the reflection missed cannot put a zero into the recording.
static byte[][] Capture(UUID agent, List<MapBlockData> blocks, uint flags)
{
    using var listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
    var remote = (IPEndPoint)listener.Client.LocalEndPoint;
    using var serverSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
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

    view.SendMapBlock(blocks, flags);

    // SendMapBlock only queues on the Land category (LLClientView.cs 2209 and
    // 2238). LLUDPClient.DequeueOutgoing fires the queue-empty callback, which
    // needs an ObjectQueueEngine this harness does not build, so the drain
    // walks the same outboxes in the same category order and hands each packet
    // to the server's own SendPacketFinal.
    Drain(server, client);

    var received = new List<byte[]>();
    listener.Client.ReceiveTimeout = 400;
    IPEndPoint from = new(IPAddress.Any, 0);
    while (true)
    {
        try
        {
            received.Add(listener.Receive(ref from));
        }
        catch (SocketException)
        {
            break;
        }
    }

    return received.ToArray();
}

/// The client's outbox drain, in category order, through the server's own
/// final send. `ThrottleOutPacketType.Land` is 1, and `SendPacketFinal` is
/// internal, so both are reached by reflection.
static void Drain(LLUDPServer server, LLUDPClient client)
{
    MethodInfo send = typeof(LLUDPServer).GetMethod(
        "SendPacketFinal", BindingFlags.Instance | BindingFlags.NonPublic);
    if (send is null)
        throw new InvalidOperationException("SendPacketFinal was not found");

    Array outboxes = (Array)GetMember(client, "m_packetOutboxes");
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
            send.Invoke(server, arguments);
        }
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
            return;
        }
        PropertyInfo property =
            cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        if (property != null && property.CanWrite)
        {
            property.SetValue(target, value);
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
            return field.GetValue(target);
        PropertyInfo property =
            cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        if (property != null)
            return property.GetValue(target);
    }

    throw new InvalidOperationException(name + " was not found on " + target.GetType());
}

static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

/// The flags every block copy switches on, and the one the recording names.
static class FlagSet
{
    public static readonly uint[] All =
    [
        0, 1, 2, 3, 0x10000, 0x10001, 0x10002, 0x10003, 0xffff, 0x1fffe,
    ];
}