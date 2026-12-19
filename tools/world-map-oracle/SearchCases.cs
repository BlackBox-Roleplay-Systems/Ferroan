// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The map name search, from the pinned C#: `MapSearchModule`'s handler over a
// grid double, `LLClientView.HandleMapNameRequest`'s decode of the packet's
// name field, and the `get_regions_by_name` envelope both halves of the wire
// share.
//
// Three pinned members run here, and nothing else decides a value:
//   MapSearchModule.OnMapNameRequestHandler (MapSearchModule.cs 96-163), the
//     handler the region runs for a viewer's `MapNameRequest` (Low 408), with
//     its `AddFinalBlock` (194-209) and its own `MapBlockFromGridRegion`
//     (165-192) — the copy is the one `blocks.json` already records for every
//     flag, from the identical method on `WorldMapModule`;
//   LLClientView.HandleMapNameRequest (LLClientView.cs 10700-10707), the
//     decode the packet's name field goes through before the handler sees it:
//     an empty field is the region's name, and any other field loses its last
//     byte before `Util.UTF8.GetString` replaces invalid bytes;
//   ServerUtils.BuildQueryString, BuildXmlResponse and ParseXmlResponse over
//     the request and reply shapes `GridServicesConnector.GetRegionsByName`
//     (GridServicesConnector.cs 373-419) posts and reads and
//     `GridServerPostHandler.GetRegionsByName` (GridServerPostHandler.cs
//     371-412) answers — the same envelope the range recording uses, with
//     `NAME` and `MAX` in place of the rectangle.
//
// The handler runs against the pin's own private signature by reflection, on
// a real `LLUDPClient` under a full token bucket and a real `LLUDPServer`, as
// `Program.Capture` does for `SendMapBlock`: the handler writes the blocks on
// the Land category and the two alerts on the Task category, and the drain
// walks the same outboxes in the same category order, so a datagram here is a
// byte the pinned C# put on a socket. Every member set by reflection is read
// back after it is set.
//
// The grid service is a harness double: `GetRegionsByName` answers the case's
// rows, records what it was asked, and can answer null or throw for the two
// cases the module's own guards read (130 and 158 for null, the `try`/`catch`
// at 101 and 162 for a throw). Every other interface member records the call
// and throws, so a handler that reached one would fail the recording instead
// of passing quietly. In a real region the field is a `GridServicesConnector`,
// which never throws — its catch answers an empty list (412-417) — so the
// throw case records what the module does if anything below it ever throws,
// and the empty case is the one a real region meets on a failed grid call.
//
// Nothing here records a wall-clock-derived number.

using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.WorldMap;
using OpenSim.Server.Base;
using OpenSim.Services.Interfaces;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;
// Both namespaces name a GridRegion; the pin's handler and connector are the
// OpenSim one.
using GridRegion = OpenSim.Services.Interfaces.GridRegion;

namespace Ferroan.WorldMapOracle;

/// The map name search cases, as one recording.
static class SearchCases
{
    /// The scope the module stamps `m_stupidScope` with, as the recording
    /// names it.
    public static readonly UUID Scope = new("eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee");

    /// The agent the cases answer for.
    public static readonly UUID Agent = new("cccccccc-cccc-cccc-cccc-cccccccccccc");

    public static object Run()
    {
        var cases = new List<object>();
        cases.AddRange(ShortCases());
        cases.AddRange(MatchCases());
        cases.AddRange(SilenceCases());
        return new
        {
            module = "Source/OpenSim.Region.CoreModules/World/WorldMap/MapSearchModule.cs",
            handler = "OnMapNameRequestHandler 96-163, AddFinalBlock 194-209, MapBlockFromGridRegion 165-192",
            decoder = "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs HandleMapNameRequest 10700-10707",
            connector = "Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs GetRegionsByName 373-419",
            catcher = "Source/OpenSim.Server.Handlers/Grid/GridServerPostHandler.cs GetRegionsByName 371-412",
            grid_region = "Source/OpenSim.Services.Interfaces/IGridService.cs",
            scope = Scope.ToString(),
            agent = Agent.ToString(),
            // The two categories the handler writes, as the outbox indexes the
            // recording's datagrams name them.
            land_category = (int)ThrottleOutPacketType.Land,
            task_category = (int)ThrottleOutPacketType.Task,
            cases,
            decode = DecodeCases().ToArray(),
            envelopes = Envelopes().ToArray(),
        };
    }

    // ------------------------------------------------- the short-name path ----

    /// The names the handler answers with the closing block and the alert and
    /// never asks the grid about (104-113): under three characters, or under
    /// four when the name ends in `#`. `Length` counts UTF-16 code units, so
    /// the astral case parts a byte count and a character count from it:
    /// "🦊" is two units and short, where a byte count would read four.
    static IEnumerable<object> ShortCases()
    {
        List<GridRegion> rows = [Home()];
        yield return Search("short-a", "a", 0, rows,
            "One character: the closing block and the alert, and no grid call.");
        yield return Search("short-ab-flags2", "ab", 2, rows,
            "Two characters with the flags the empty search alerts on: still the short path, which never reads them.");
        yield return Search("short-hash", "ab#", 0, rows,
            "Three characters ending in #: the endsWith# arm of 104 makes it short.");
        yield return Search("short-hash1", "a#", 0, rows,
            "Two characters ending in #: short by length alone.");
        yield return Search("short-astral", "\U0001F98A", 0, rows,
            "One astral character is two UTF-16 code units, so Length < 3 holds: a byte count would read four and send this to the grid.");
    }

    // -------------------------------------------------- the match path --------

    /// The names that reach the grid, with the answers the handler turns into
    /// blocks. Every case records the call the double took, so the 20 the
    /// module asks for (122) and the name it passes — the searched text
    /// itself, specials and all — are the recording's, not a reading of it.
    static IEnumerable<object> MatchCases()
    {
        var home = Home();
        var wide = Wide();

        yield return Search("one-flags0", "Home", 0, [home],
            "One match: its block, then the closing block. The reply carries the flags the viewer sent, unmasked — unlike the block path, this handler never applies WorldMapModule's 0xffff.");
        yield return Search("one-flags2", "Home", 2, [home],
            "One match, the flags the empty search alerts on: no alert here, because the search found something.");
        yield return Search("dot-flags2", "Ho.me", 2, [home],
            "The name carries a '.', the flags are 2 and one region came back (140-141): the block's name is the searched text, not the region's.");
        yield return Search("dot-flags0", "Ho.me", 0, [home],
            "The same name with flags 0: the override needs flags == 2, so the block carries the region's own name.");
        yield return Search("dot-two-flags2", "Ho.me", 2, [home, wide],
            "The same name with two matches: the override needs a count of one, so both blocks carry their regions' names.");
        yield return Search("bang-flags2", "Ho!me", 2, [home],
            "The '!' of the IndexOfAny set (118): the searched text replaces the region's name.");
        yield return Search("plus-flags2", "Ho+me", 2, [home],
            "The '+' of the set: the searched text replaces the region's name.");
        yield return Search("pipe-flags2", "Ho|me", 2, [home],
            "The '|' of the set: the searched text replaces the region's name.");
        yield return Search("colon-flags2", "Ho:me", 2, [home],
            "The ':' of the set: the searched text replaces the region's name.");
        yield return Search("percent-flags2", "Ho%me", 2, [home],
            "The '%' of the set: the searched text replaces the region's name.");
        yield return Search("raw-flags", "Ho.me", 0x10002, [home],
            "The flags past the mask the block path applies: the reply carries 0x10002 whole, the image switch sees a flag that is neither 0 nor 2 and answers the zero id, and the original-name override does not fire because the flags are not 2.");
        yield return Search("astral-two", "\U0001F98A\U0001F98A", 0, [home],
            "Two astral characters are four UTF-16 units, so this name is long: the grid is asked for it as it was searched, where a character count would stop it at the short path.");
        yield return Search("hash4-flags2", "abc#", 2, [home],
            "Exactly four UTF-16 code units ending in #: the endsWith# arm of 104 shortens only under four, so the strict comparison sends this to the grid, where a `<= 4` or `< 5` reading would shorten it, and '#' is not in the IndexOfAny set, so the block keeps the region's name.");
        yield return Search("hash5-flags2", "abcd#", 2, [home],
            "Five characters ending in #: the same arm shortens only under four, so this reaches the grid too, and '#' is not in the IndexOfAny set, so the block keeps the region's name.");
        yield return Search("utf8-search", "Étage", 2, [home],
            "A non-ASCII search: the closing block's name field is the pin's osUTF8Getbytes write of it.");
        yield return Search("twenty-matches", "Twenty", 0, Many(20, "Region "),
            "Twenty matches, the cap the module asks the grid for (122): twenty blocks and the closing one, inside one datagram at these name lengths.");
        yield return Search("twenty-long", "Twenty", 0, Many(20, 200),
            "Twenty matches with 200-character region names: the same SendMapBlock splitting the block path records, now reached through the handler.");
        yield return Search("over-cap", "Over", 0, Many(25, "Extra "),
            "A grid that answers 25 rows to a request for 20: the handler builds a block for every row it is given — the cap is what it asks for, not what it filters — and the call records the 20.");
        yield return Search("big-sizes", "Big", 0, [Tall()],
            "One match above 256 in both sizes: the Size block turns on for the whole batch, the closing block's zeros included.");
    }

    // ------------------------------------------------- the silence cases ------

    /// The paths that answer nothing, or answer without the grid: the module's
    /// own guards and the client's state.
    static IEnumerable<object> SilenceCases()
    {
        var home = Home();

        yield return Search("empty-flags0", "abc", 0, [],
            "The grid answers nothing with flags 0: the closing block alone, and no alert — the empty-search alert is the flags == 2 arm (156-160).");
        yield return Search("empty-flags2", "abc", 2, [],
            "The grid answers nothing with flags 2: the closing block and the modal agent alert.");
        yield return Search("empty-flags3", "abc", 3, [],
            "The grid answers nothing with flags 3: no alert, the test being equality with 2 and not a bit test.");
        yield return Search("null-flags2", "abc", 2, null,
            "The grid service answers null: 130's null test skips the loop and 158's null test alerts, so the closing block and the modal alert.");
        yield return Search("throws-flags2", "abc", 2, [],
            "The grid service throws: the handler's catch (162) swallows it and nothing is sent. A real region's connector answers an empty list instead (412-417), which is the empty case above; this records the handler's own guard.",
            throwing: true);
        yield return Search("inactive", "abc", 2, [home],
            "The client went inactive while the grid call ran: 124-125 returns before the blocks, so the call is recorded and nothing is sent.",
            active: false);
        yield return Search("no-grid", "abc", 2, null,
            "The module has no grid service (98-99): it returns before anything, with no call and nothing sent.",
            gridService: false);
    }

    // ------------------------------------------------------ one case ----------

    /// One handler invocation: the module runs against a fresh double and a
    /// fresh client, and the recording is what the double was asked, what the
    /// client put on the socket, and the case's own words.
    static object Search(
        string id,
        string name,
        uint flags,
        List<GridRegion> rows,
        string note,
        bool active = true,
        bool throwing = false,
        bool gridService = true)
    {
        var module = new MapSearchModule();
        var grid = new GridDouble(rows) { thrown = throwing };
        if (gridService)
            SetMember(module, "m_gridservice", grid);
        SetMember(module, "m_stupidScope", Scope);

        Harness harness = Harness.New(Agent, active);
        try
        {
            MethodInfo handler = typeof(MapSearchModule).GetMethod(
                "OnMapNameRequestHandler",
                BindingFlags.Instance | BindingFlags.NonPublic);
            if (handler is null)
                throw new InvalidOperationException("OnMapNameRequestHandler was not found");
            // The handler is the module's, with the client as its first
            // argument, exactly as the event wiring at 93 calls it.
            handler.Invoke(module, [harness.View, name, flags]);
        }
        finally
        {
            harness.Drain();
        }

        return new
        {
            id,
            note,
            name,
            name_hex = Hex(Encoding.UTF8.GetBytes(name)),
            flags,
            active,
            grid = !gridService ? "absent" : rows is null ? "null" : grid.thrown ? "throws" : "rows",
            rows = (rows ?? []).Select(Read).ToArray(),
            calls = grid.calls.Select(call => new
            {
                scope = call.scope.ToString(),
                name = call.name,
                name_hex = Hex(Encoding.UTF8.GetBytes(call.name)),
                max = call.max,
            }).ToArray(),
            unexpected = grid.unexpected.ToArray(),
            datagrams = harness.Captured.Select(capture => new
            {
                category = capture.category,
                length = capture.bytes.Length,
                hex = Hex(capture.bytes),
            }).ToArray(),
        };
    }

    // -------------------------------------------------- the decode cases ------

    /// `HandleMapNameRequest` (LLClientView.cs 10700-10707) over the packet's
    /// name field. The empty field reads the scene's region name, which needs
    /// a scene the harness does not build; the Ferroan circuit test witnesses
    /// that half against the region's own name, and these record the decode
    /// half: the last byte goes whatever it is, and the rest decodes as UTF-8
    /// with replacement.
    static IEnumerable<object> DecodeCases()
    {
        yield return Decode("decode-nul-terminated", "Home\0"u8.ToArray(), 7,
            "The field a viewer writes: the terminator goes and the name is the text.");
        yield return Decode("decode-unterminated", "Home"u8.ToArray(), 7,
            "A field without its terminator still loses its last byte — 10704 counts bytes, not NULs — so the name is one character short.");
        yield return Decode("decode-nul-only", "\0"u8.ToArray(), 7,
            "A field of one NUL byte decodes to the empty string, which the handler's own length test then treats as a short name.");
        yield return Decode("decode-invalid-utf8", [0xFF, 0x41, 0x00], 7,
            "Invalid bytes become the replacement character, as Encoding.UTF8.GetString does with replacement on.");
    }

    /// One `HandleMapNameRequest` run: the packet the handler would have cast,
    /// and the name and flags the fired event carried.
    static object Decode(string id, byte[] field, uint flags, string note)
    {
        string capturedName = null;
        uint capturedFlags = 0;
        var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetMember(view, "m_agentId", Agent);
        view.OnMapNameRequest += (IClientAPI _, string mapName, uint sentFlags) =>
        {
            capturedName = mapName;
            capturedFlags = sentFlags;
        };

        var packet = (MapNameRequestPacket)PacketPool.Instance.GetPacket(PacketType.MapNameRequest);
        packet.NameData.Name = field;
        packet.AgentData.Flags = flags;

        MethodInfo handler = typeof(LLClientView).GetMethod(
            "HandleMapNameRequest",
            BindingFlags.Static | BindingFlags.NonPublic);
        if (handler is null)
            throw new InvalidOperationException("HandleMapNameRequest was not found");
        handler.Invoke(null, [view, packet]);

        return new
        {
            id,
            note,
            field_hex = Hex(field),
            flags,
            captured_name = capturedName,
            captured_name_hex = capturedName is null
                ? null
                : Hex(Encoding.UTF8.GetBytes(capturedName)),
            captured_flags = capturedFlags,
        };
    }

    // ---------------------------------------------------- the envelopes ------

    /// The `get_regions_by_name` envelope, both halves of it, rebuilt by hand
    /// on real regions exactly as `Program.Exchange` rebuilds the range one:
    /// the connector's request dictionary and the handler's `region<i>` result
    /// run through the pinned `ServerUtils` functions and `GridRegion`'s
    /// dictionary constructor under the connector's catch. `NAME` carries each
    /// of the six characters the handler's original-name test looks for, plus
    /// the space and a non-ASCII character, so the form the pin posts is the
    /// form a port has to post.
    static IEnumerable<object> Envelopes()
    {
        var home = Home().ToKeyValuePairs();
        var wide = Wide().ToKeyValuePairs();
        var tall = Tall().ToKeyValuePairs();
        var refused = Home().ToKeyValuePairs();
        refused["access"] = "999";

        yield return NameExchange("one-region", Scope, "Home", [home],
            "One region: region0 and nothing else.");
        yield return NameExchange("no-region", Scope, "Nothing", [],
            "No region: result is the string \"null\", which is not a map, so the connector reads no row.");
        yield return NameExchange("three-regions", Scope, "Region", [home, wide, tall],
            "Three regions, in the order the service listed them.");
        yield return NameExchange("dot", Scope, "Ho.me", [home],
            "The '.' the handler's IndexOfAny set carries: the form encoder keeps it.");
        yield return NameExchange("bang", Scope, "Ho!me", [home],
            "The '!' of the set.");
        yield return NameExchange("plus", Scope, "Ho+me", [home],
            "The '+' of the set: percent-encoded, or the form would read a space.");
        yield return NameExchange("pipe", Scope, "Ho|me", [home],
            "The '|' of the set.");
        yield return NameExchange("colon", Scope, "Ho:me", [home],
            "The ':' of the set.");
        yield return NameExchange("percent", Scope, "Ho%me", [home],
            "The '%' of the set: percent-encoded, or the form would read an escape.");
        yield return NameExchange("space", Scope, "Big Region", [home],
            "A space: the form writes it the way HttpUtility.UrlEncode does.");
        yield return NameExchange("utf8", Scope, "Étage", [home],
            "A non-ASCII search: the form writes its UTF-8 bytes percent-encoded.");
        yield return NameExchange("refused-row", Scope, "Home", [refused],
            "An access the dictionary constructor refuses: the connector's catch answers no regions at all (412-417).");
        yield return NameParse("empty-reply", "", "An empty reply is not parsed at all, which is the connector's own length guard (400).");
    }

    /// One name-search exchange, in the range recording's own shape.
    static object NameExchange(string id, UUID scope, string name, Dictionary<string, object>[] regions, string note)
    {
        var send = new Dictionary<string, object>
        {
            ["SCOPEID"] = scope.ToString(),
            ["NAME"] = name,
            ["MAX"] = 20.ToString(),
            ["METHOD"] = "get_regions_by_name",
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
            // The connector's catch (412-417): one bad row answers no regions
            // at all.
            rows.Clear();
            thrown = error.GetType().Name;
        }

        return new
        {
            id,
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

    /// `ServerUtils.ParseXmlResponse` on a reply the handler did not write,
    /// for the empty reply the connector's own guard refuses to parse.
    static object NameParse(string id, string xml, string note)
    {
        var parsed = ServerUtils.ParseXmlResponse(xml);
        return new
        {
            id,
            note,
            xml,
            reply_keys = parsed.Keys.ToArray(),
            reply_values = parsed.Values.Select(Value).ToArray(),
        };
    }

    // ------------------------------------------------------- the rows --------

    /// One grid region as a registered region leaves it, endpoints included so
    /// `ToKeyValuePairs` can read them (IGridService.cs 427).
    static GridRegion Home() => Region("Home", 4096, 8192, 256, 256, 13,
        new UUID("11111111-2222-3333-4444-555555555555"),
        new UUID("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"));

    static GridRegion Wide() => Region("Wide", 0, 0, 512, 256, 2, UUID.Zero, UUID.Zero);

    /// The region above 256 in both sizes, for the Size block's whole-batch
    /// decision.
    static GridRegion Tall() => Region("Tall", 256, 512, 512, 512, 21, UUID.Zero, UUID.Zero);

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
        region.ExternalHostName = "127.0.0.1";
        region.HttpPort = 9001;
        region.InternalEndPoint = new IPEndPoint(IPAddress.Parse("0.0.0.0"), 9000);
        return region;
    }

    /// `count` regions named `prefix` plus their index.
    static List<GridRegion> Many(int count, string prefix)
    {
        var rows = new List<GridRegion>(count);
        for (int index = 0; index < count; ++index)
            rows.Add(Region($"{prefix}{index}", index * 256, 0, 256, 256, 13, UUID.Zero, UUID.Zero));
        return rows;
    }

    /// `count` regions with distinct 200-character names, so the batch crosses
    /// MAXPAYLOAD the way the block path's split cases do.
    static List<GridRegion> Many(int count, int nameLength)
    {
        var rows = new List<GridRegion>(count);
        for (int index = 0; index < count; ++index)
        {
            string head = $"{index:D2}-";
            rows.Add(Region(head + new string('n', nameLength - head.Length),
                index * 256, 0, 256, 256, 13, UUID.Zero, UUID.Zero));
        }
        return rows;
    }

    /// The region fields as the copy reads them, in the range recording's own
    /// shape.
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

    /// One parsed reply value: a nested map, a string, or whatever else it was.
    static object Value(object value) => value switch
    {
        Dictionary<string, object> map => map,
        string text => text,
        null => null,
        _ => value.ToString(),
    };

    // ---------------------------------------------------- the grid double ----

    /// One recorded grid call.
    readonly record struct Call(UUID scope, string name, int max);

    /// The region's `m_gridservice`, as the handler meets it: the one method
    /// the handler calls answers the case and records the call, and every
    /// other member records and throws, so a handler that reached one fails
    /// the recording instead of passing quietly through the catch at 162.
    sealed class GridDouble : IGridService
    {
        private readonly List<GridRegion> answer;

        public readonly List<Call> calls = [];
        public readonly List<string> unexpected = [];
        public bool thrown;

        public GridDouble(List<GridRegion> answer)
        {
            this.answer = answer;
        }

        public List<GridRegion> GetRegionsByName(UUID scopeID, string name, int maxNumber)
        {
            calls.Add(new Call(scopeID, name, maxNumber));
            if (thrown)
                throw new InvalidOperationException("the grid service is down");
            return answer;
        }

        private T Refuse<T>(string member)
        {
            unexpected.Add(member);
            throw new InvalidOperationException($"{member} is not the handler's call");
        }

        string IGridService.RegisterRegion(UUID scopeID, GridRegion regionInfos) => Refuse<string>("RegisterRegion");

        bool IGridService.DeregisterRegion(UUID regionID) => Refuse<bool>("DeregisterRegion");

        List<GridRegion> IGridService.GetNeighbours(UUID scopeID, UUID regionID) => Refuse<List<GridRegion>>("GetNeighbours");

        GridRegion IGridService.GetRegionByUUID(UUID scopeID, UUID regionID) => Refuse<GridRegion>("GetRegionByUUID");

        GridRegion IGridService.GetRegionByHandle(UUID scopeID, ulong regionhandle) => Refuse<GridRegion>("GetRegionByHandle");

        GridRegion IGridService.GetRegionByPosition(UUID scopeID, int x, int y) => Refuse<GridRegion>("GetRegionByPosition");

        GridRegion IGridService.GetRegionByName(UUID scopeID, string regionName) => Refuse<GridRegion>("GetRegionByName");

        GridRegion IGridService.GetRegionByURI(UUID scopeID, RegionURI uri) => Refuse<GridRegion>("GetRegionByURI");

        GridRegion IGridService.GetLocalRegionByName(UUID scopeID, string regionName) => Refuse<GridRegion>("GetLocalRegionByName");

        GridRegion IGridService.GetLocalRegionByURI(UUID scopeID, RegionURI uri) => Refuse<GridRegion>("GetLocalRegionByURI");

        List<GridRegion> IGridService.GetRegionsByURI(UUID scopeID, RegionURI uri, int maxNumber) => Refuse<List<GridRegion>>("GetRegionsByURI");

        List<GridRegion> IGridService.GetRegionRange(UUID scopeID, int xmin, int xmax, int ymin, int ymax) => Refuse<List<GridRegion>>("GetRegionRange");

        List<GridRegion> IGridService.GetDefaultRegions(UUID scopeID) => Refuse<List<GridRegion>>("GetDefaultRegions");

        List<GridRegion> IGridService.GetDefaultHypergridRegions(UUID scopeID) => Refuse<List<GridRegion>>("GetDefaultHypergridRegions");

        List<GridRegion> IGridService.GetFallbackRegions(UUID scopeID, int x, int y) => Refuse<List<GridRegion>>("GetFallbackRegions");

        List<GridRegion> IGridService.GetHyperlinks(UUID scopeID) => Refuse<List<GridRegion>>("GetHyperlinks");

        List<GridRegion> IGridService.GetOnlineRegions(UUID scopeID, int x, int y, int maxCount) => Refuse<List<GridRegion>>("GetOnlineRegions");

        int IGridService.GetRegionFlags(UUID scopeID, UUID regionID) => Refuse<int>("GetRegionFlags");

        Dictionary<string, object> IGridService.GetExtraFeatures() => Refuse<Dictionary<string, object>>("GetExtraFeatures");
    }

    // ------------------------------------------------------- the harness -----

    /// A fresh socket, server shell, client and view, as `Program.Capture`
    /// builds them, with the case's `IsActive` on the view. The drain's
    /// captured datagrams are read after it runs. The server socket stays
    /// open for the drain's sends; the process is short-lived.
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
        public List<(int category, byte[] bytes)> Captured { get; private set; } = [];

        public static Harness New(UUID agent, bool active)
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
            if (!agent.Equals(SearchCases.GetMember(view, "m_agentId")))
                throw new InvalidOperationException("m_agentId was not set");
            view.IsActive = active;
            if (view.IsActive != active)
                throw new InvalidOperationException("IsActive was not set");

            return new Harness(server, client, listener) { View = view };
        }

        /// The outbox drain, in category order, through the server's own final
        /// send, with each datagram tagged with the category it was queued on.
        /// The received datagrams pair with the sends by order: loopback keeps
        /// them in order, and the count check catches any that did not arrive.
        public void Drain()
        {
            Captured = [];
            MethodInfo send = typeof(LLUDPServer).GetMethod(
                "SendPacketFinal", BindingFlags.Instance | BindingFlags.NonPublic);
            if (send is null)
                throw new InvalidOperationException("SendPacketFinal was not found");

            Array outboxes = (Array)SearchCases.GetMember(Client, "m_packetOutboxes");
            var sent = new List<int>();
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
                    send.Invoke(Server, arguments);
                    sent.Add(category);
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

            if (received.Count != sent.Count)
                throw new InvalidOperationException(
                    $"{received.Count} datagrams on the socket for {sent.Count} sends");
            for (int index = 0; index < received.Count; ++index)
                Captured.Add((sent[index], received[index]));
            Listener.Dispose();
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