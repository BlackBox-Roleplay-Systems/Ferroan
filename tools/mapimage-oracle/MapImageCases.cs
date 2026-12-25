// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data;
using OpenSim.Data.Null;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Server.Handlers.MapImage;
using SkiaSharp;
using MapImageSvc = OpenSim.Services.MapImageService.MapImageService;

// The eight phases of the map image oracle.
//
// Phases run against the pin's own three connectors on a loopback
// BaseHttpServer, against a MapImageService loaded through LocalServiceModule
// exactly as Robust loads it, writing into a temporary tiles folder:
//
//   empty            GET/OPTIONS/POST shapes with no tiles on disk: the ocean
//                    reply, the 9-zero-byte bad-scope reply, the 404 empty
//                    segment, traversal and prefix quirks, the CORS reply.
//   adds             POSTs that add tiles (JPEG, PNG, J2K), the upload guards
//                    (size, the 10-byte floor, bad base64, bad coordinates),
//                    scope parsing (plain, braced, hyphen-less, not-a-UUID),
//                    negative and extreme coordinates, the duplicate-key rule,
//                    the add-endpoint-without-DATA remove path, and an
//                    overwrite. Planted non-tile files go in beside them.
//                    Then the zoom queue is given its 5-second fuse and the
//                    tiles folder is snapshotted.
//   get-tiles        GETs of the level-1 files, the four-child composites and
//                    the single-child chains up to level 8, of the planted
//                    files (content type by extension, ocean by content), and
//                    of names whose adds failed.
//   removes          POSTs to /removemap: scoped and unscoped removal, the
//                    missing-coordinate 400s, the ignored DATA, and the
//                    removal of all four children of the zero-scope 2x2 block,
//                    which cascades the deletion of its whole pyramid.
//                    Snapshot again.
//   get-after-removes  GETs proving the cascade deleted and the partial
//                    recompute of the scope-A composite happened.
//   grid-on          The grid check turned on: a second server with the
//                    [GridService] key set, five seeded regions over the
//                    pin's NullRegionData (match, mismatch, 0.0.0.0, default
//                    host, missing serverPort), and the add/remove cases for
//                    each: the add check is log-only, the remove check
//                    returns, and the remove handler checks UUID.Zero
//                    whatever SCOPE says. Snapshot again.
//   get-after-grid   GETs of what the grid phase wrote, blocked or not.
//   direct           The service itself: GetMapTile's format out-parameter for
//                    each planted shape, absolute and dot-dot names that must
//                    stay contained, and the WaterJPEG property.
//
// Every expectation here is the pin's recorded behavior. Ferroan replays the
// same requests; the fixtures are compared, not interpreted.
static class MapImageCases
{
    const string ZeroScope = "00000000-0000-0000-0000-000000000000";
    const string ScopeA = "11111111-2222-3333-4444-555555555555";
    const string ScopeBInput = "aabbccddeeff00112233445566778899";
    const string ScopeB = "aabbccdd-eeff-0011-2233-445566778899";
    const string GridConnectionString = "q30-mapimage-oracle";
    const string GridPort = "19600";

    public static int Run(string action, string revision, ushort port, string directory)
    {
        string inputsDir = Path.Combine(directory, "inputs");
        Directory.CreateDirectory(inputsDir);

        // ---- inputs: generated once, then read as committed fixtures ----
        byte[] tileA = LoadOrWrite(action, inputsDir, "tile-a.jpg", () => JpegOf(0, 256, 256, 90));
        byte[] tileB = LoadOrWrite(action, inputsDir, "tile-b.png", () => PngOf(1, 256, 256));
        byte[] tileSmall = LoadOrWrite(action, inputsDir, "tile-small.png", () => PngOf(2, 100, 100));
        byte[] brick = LoadOrWrite(action, inputsDir, "brick-256.jp2",
            () => File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "brick-256.jp2")));
        byte[] garbage = Encoding.UTF8.GetBytes("not an image at all!!");
        byte[] nine = Enumerable.Repeat((byte)7, 9).ToArray();
        byte[] ten = Enumerable.Repeat((byte)9, 10).ToArray();
        byte[] plus12 = new byte[12];
        plus12[0] = 0xFB;
        string plus12B64 = Convert.ToBase64String(plus12);

        // ---- the grid-off server: the three real connectors on the port the
        // xtask runner allocated ----
        string tilesDir = Path.Combine(Path.GetTempPath(), "mapimage-oracle-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tilesDir);
        IniConfigSource config = OffConfig(tilesDir);
        uint portA = port;
        var serverA = new BaseHttpServer(portA) { ListenIPAddress = IPAddress.Loopback };
        new MapAddServiceConnector(config, serverA, "MapImageService");
        new MapGetServiceConnector(config, serverA, "MapImageService");
        new MapRemoveServiceConnector(config, serverA, "MapImageService");
        serverA.Start(false, false);

        byte[] water = MapImageSvc.WaterJPEG;

        using var steps = new Steps();
        steps.Learn("water.jpg", water);
        steps.Learn("inputs/tile-a.jpg", tileA);
        steps.Learn("inputs/tile-b.png", tileB);
        steps.Learn("inputs/tile-small.png", tileSmall);
        steps.Learn("inputs/brick-256.jp2", brick);

        var document = new JsonObject
        {
            // The house fixture convention the grid recording follows: the
            // pin the run recorded against and the suite name, so a replay
            // loader can assert both before it trusts a byte.
            ["pin"] = revision,
            ["suite"] = "mapimage",
            ["inputs"] = new JsonObject
            {
                ["tile-a.jpg"] = HashNode(tileA),
                ["tile-b.png"] = HashNode(tileB),
                ["tile-small.png"] = HashNode(tileSmall),
                ["brick-256.jp2"] = HashNode(brick),
            },
            ["water"] = HashNode(water),
            ["phases"] = new JsonArray(),
        };
        var phases = (JsonArray)document["phases"];
        var binaries = new List<KeyValuePair<string, byte[]>>
        {
            new("water.jpg", water),
            new("inputs/tile-a.jpg", tileA),
            new("inputs/tile-b.png", tileB),
            new("inputs/tile-small.png", tileSmall),
            new("inputs/brick-256.jp2", brick),
        };
        BaseHttpServer serverB = null;
        uint portB = 0;

        try
        {
            // ================= phase: empty =================
            {
                var phase = Begin(phases, "empty");
                var s = (JsonArray)phase["steps"];
                s.Add(steps.Send(portA, "get /map exact", "GET", "/map"));
                s.Add(steps.Send(portA, "get missing zero", "GET", "/map/" + ZeroScope + "/missing.jpg"));
                s.Add(steps.Send(portA, "get missing scope a", "GET", "/map/" + ScopeA + "/missing.jpg"));
                s.Add(steps.Send(portA, "get bad scope uuid", "GET", "/map/not-a-uuid/map-1-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get two segments", "GET", "/map/file.jpg"));
                s.Add(steps.Send(portA, "get trailing slash", "GET", "/map/"));
                s.Add(steps.Send(portA, "get double slash", "GET", "/map//"));
                s.Add(steps.Send(portA, "get empty segment", "GET", "/map/" + ScopeA + "//x"));
                s.Add(steps.Send(portA, "get traversal encoded slashes", "GET",
                    "/map/" + ScopeA + "/..%2F..%2F..%2Fetc%2Fpasswd"));
                s.Add(steps.Send(portA, "get traversal collapsed by client", "GET",
                    "/map/" + ScopeA + "/../../../etc/passwd"));
                s.Add(steps.Send(portA, "get empty scope absolute", "GET", "/map//etc/passwd"));
                s.Add(steps.Send(portA, "get prefix quirk", "GET", "/mapping/whatever"));
                s.Add(steps.Send(portA, "options cors", "OPTIONS", "/map"));
                s.Add(steps.Send(portA, "post unmatched", "POST", "/map/x"));
                s.Add(steps.Send(portA, "post remove unmatched", "POST", "/removemap/x"));
                s.Add(steps.Send(portA, "delete /map", "DELETE", "/map"));
            }

            // ================= phase: adds =================
            {
                var phase = Begin(phases, "adds");
                var s = (JsonArray)phase["steps"];
                s.Add(Post(steps, portA, "add zero 0 0", "/map", X("0"), Y("0"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add zero 1 0", "/map", X("1"), Y("0"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add zero 0 1", "/map", X("0"), Y("1"), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portA, "add zero 1 1 j2k", "/map", X("1"), Y("1"), DataFile("brick-256.jp2", brick)));
                s.Add(Post(steps, portA, "add scope a 0 0", "/map", X("0"), Y("0"), Scope(ScopeA), DataFile("tile-a.jpg", tileA)));
                s.Add(PostShard(steps, portA, "add scope a 1 0 shard", "/map", X("1"), Y("0"), Scope(ScopeA), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add scope a 0 1", "/map", X("0"), Y("1"), Scope(ScopeA), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portA, "add scope a 1 1", "/map", X("1"), Y("1"), Scope(ScopeA), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portA, "add garbage", "/map", X("5"), Y("5"), Literal(Percent(Base64Of(garbage)))));
                s.Add(Post(steps, portA, "add small png", "/map", X("6"), Y("6"), DataFile("tile-small.png", tileSmall)));
                s.Add(Post(steps, portA, "add empty data", "/map", X("7"), Y("7"), Literal("")));
                s.Add(Post(steps, portA, "add nine bytes", "/map", X("8"), Y("8"), Literal(Percent(Base64Of(nine)))));
                s.Add(Post(steps, portA, "add ten bytes", "/map", X("9"), Y("9"), Literal(Percent(Base64Of(ten)))));
                s.Add(Post(steps, portA, "add at signs", "/map", X("10"), Y("10"), Literal("@@@")));
                // The raw '+' becomes a space in ServerUtils.ParseQueryString, and
                // .NET's Convert.FromBase64String rejects whitespace, so the raw
                // form fails with "Bad request." The percent-encoded form decodes
                // to 12 bytes that pass the length floor but SKBitmap.Decode throws
                // on, leaking "Unexpected server error"; the recorded pair shows
                // both outcomes.
                s.Add(Post(steps, portA, "add raw plus", "/map", X("11"), Y("11"), Literal(plus12B64)));
                s.Add(Post(steps, portA, "add encoded plus", "/map", X("12"), Y("12"), Literal(Percent(plus12B64))));
                // The duplicate X: first occurrence wins, so this lands on 13, not 14.
                s.Add(Post(steps, portA, "add duplicate x", "/map", X("13"), Y("0"), X("14"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add scope no hyphen", "/map", X("17"), Y("17"), Scope(ScopeBInput), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portA, "add scope braced", "/map", X("18"), Y("18"), Scope("{" + ScopeA + "}"), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portA, "add scope not a uuid", "/map", X("19"), Y("19"), Scope("not-a-uuid"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add negative", "/map", X("-1"), Y("-1"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add extreme x", "/map", X("2147483647"), Y("0"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add missing x", "/map", Y("0"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add missing y", "/map", X("20"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add x not a number", "/map", X("abc"), Y("21"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add x overflow", "/map", X("99999999999"), Y("22"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portA, "add x empty", "/map", X(""), Y("23"), DataFile("tile-a.jpg", tileA)));
                // No DATA on the add endpoint is the remove path; nothing at 20,20.
                s.Add(Post(steps, portA, "add without data removes", "/map", X("20"), Y("20")));
                // Overwrite: the same input re-encoded must give the same bytes.
                s.Add(Post(steps, portA, "add overwrite zero 0 0", "/map", X("0"), Y("0"), DataFile("tile-a.jpg", tileA)));

                // Planted files beside the tiles: a valid JPEG under a .png name,
                // a valid JPEG with no extension, PNG bytes under a .jpg name, a
                // truncated JPEG, and a valid 100x100 JPEG.
                string scopeAPath = Path.Combine(tilesDir, ScopeA);
                Directory.CreateDirectory(scopeAPath);
                File.WriteAllBytes(Path.Combine(scopeAPath, "planted.png"), JpegOf(3, 256, 256, 80));
                File.WriteAllBytes(Path.Combine(scopeAPath, "planted"), JpegOf(4, 256, 256, 85));
                File.WriteAllBytes(Path.Combine(scopeAPath, "planted.jpg"), PngOf(5, 256, 256));
                File.WriteAllBytes(Path.Combine(scopeAPath, "trunc.jpg"), JpegOf(5, 256, 256, 30)[..128]);
                File.WriteAllBytes(Path.Combine(scopeAPath, "small-valid.jpg"), JpegOf(2, 100, 100, 80));

                var (manifest, files) = SnapshotAfterStable(tilesDir, "adds", steps, binaries);
                phase["manifest"] = manifest;
            }

            // ================= phase: get-tiles =================
            {
                var phase = Begin(phases, "get-tiles");
                var s = (JsonArray)phase["steps"];
                s.Add(steps.Send(portA, "get zero l1 0 0", "GET", "/map/" + ZeroScope + "/map-1-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l1 1 0", "GET", "/map/" + ZeroScope + "/map-1-1-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l1 0 1", "GET", "/map/" + ZeroScope + "/map-1-0-1-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l1 1 1 j2k", "GET", "/map/" + ZeroScope + "/map-1-1-1-objects.jpg"));
                s.Add(steps.Send(portA, "get scope a l1 1 0", "GET", "/map/" + ScopeA + "/map-1-1-0-objects.jpg"));
                s.Add(steps.Send(portA, "get scope b l1 17 17", "GET", "/map/" + ScopeB + "/map-1-17-17-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l2 composite", "GET", "/map/" + ZeroScope + "/map-2-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l3 single", "GET", "/map/" + ZeroScope + "/map-3-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l8 single", "GET", "/map/" + ZeroScope + "/map-8-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l2 single child 13 0", "GET", "/map/" + ZeroScope + "/map-2-12-0-objects.jpg"));
                s.Add(steps.Send(portA, "get scope a l2 composite", "GET", "/map/" + ScopeA + "/map-2-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get scope a l2 single child 18 18", "GET", "/map/" + ScopeA + "/map-2-18-18-objects.jpg"));
                s.Add(steps.Send(portA, "get negative coords", "GET", "/map/" + ZeroScope + "/map-1--1--1-objects.jpg"));
                s.Add(steps.Send(portA, "get extreme coords", "GET", "/map/" + ZeroScope + "/map-1-2147483647-0-objects.jpg"));
                s.Add(steps.Send(portA, "get extreme l8", "GET", "/map/" + ZeroScope + "/map-8-2147483520-0-objects.jpg"));
                s.Add(steps.Send(portA, "get duplicate x winner", "GET", "/map/" + ZeroScope + "/map-1-13-0-objects.jpg"));
                s.Add(steps.Send(portA, "get braced scope file", "GET", "/map/" + ScopeA + "/map-1-18-18-objects.jpg"));
                s.Add(steps.Send(portA, "get notauuid scope lands zero", "GET", "/map/" + ZeroScope + "/map-1-19-19-objects.jpg"));
                s.Add(steps.Send(portA, "get planted png name", "GET", "/map/" + ScopeA + "/planted.png"));
                s.Add(steps.Send(portA, "get planted no extension", "GET", "/map/" + ScopeA + "/planted"));
                s.Add(steps.Send(portA, "get planted jpg png content", "GET", "/map/" + ScopeA + "/planted.jpg"));
                s.Add(steps.Send(portA, "get truncated jpg", "GET", "/map/" + ScopeA + "/trunc.jpg"));
                s.Add(steps.Send(portA, "get small valid jpg", "GET", "/map/" + ScopeA + "/small-valid.jpg"));
                s.Add(steps.Send(portA, "get failed garbage", "GET", "/map/" + ZeroScope + "/map-1-5-5-objects.jpg"));
            }

            // ================= phase: removes =================
            {
                var phase = Begin(phases, "removes");
                var s = (JsonArray)phase["steps"];
                s.Add(Post(steps, portA, "remove scope a 1 0", "/removemap", X("1"), Y("0"), Scope(ScopeA)));
                s.Add(Post(steps, portA, "remove zero 0 0", "/removemap", X("0"), Y("0")));
                s.Add(Post(steps, portA, "remove missing", "/removemap", X("100"), Y("100")));
                // Bad X parses to 0; the grid is off here, so this removes 0,555.
                s.Add(Post(steps, portA, "remove bad x parses zero", "/removemap", X("abc"), Y("555")));
                s.Add(Post(steps, portA, "remove missing y", "/removemap", X("30")));
                s.Add(Post(steps, portA, "remove missing x", "/removemap", Y("30")));
                s.Add(Post(steps, portA, "remove empty both", "/removemap", X(""), Y("")));
                // DATA on a remove is ignored: this deletes scope A 0,1.
                s.Add(Post(steps, portA, "remove ignores data", "/removemap", X("0"), Y("1"), Scope(ScopeA), DataFile("tile-a.jpg", tileA)));
                // The last three removals take out the rest of the zero-scope 2x2
                // block; map-2-0-0 and its whole chain above it must be deleted.
                s.Add(Post(steps, portA, "remove cascade 1 0", "/removemap", X("1"), Y("0")));
                s.Add(Post(steps, portA, "remove cascade 0 1", "/removemap", X("0"), Y("1")));
                s.Add(Post(steps, portA, "remove cascade 1 1", "/removemap", X("1"), Y("1")));

                var (manifest, _) = SnapshotAfterStable(tilesDir, "removes", steps, binaries);
                phase["manifest"] = manifest;
            }

            // ================= phase: get-after-removes =================
            {
                var phase = Begin(phases, "get-after-removes");
                var s = (JsonArray)phase["steps"];
                s.Add(steps.Send(portA, "get zero l2 deleted", "GET", "/map/" + ZeroScope + "/map-2-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l3 deleted", "GET", "/map/" + ZeroScope + "/map-3-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l8 deleted", "GET", "/map/" + ZeroScope + "/map-8-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l1 0 0 deleted", "GET", "/map/" + ZeroScope + "/map-1-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get scope a 0 1 deleted", "GET", "/map/" + ScopeA + "/map-1-0-1-objects.jpg"));
                s.Add(steps.Send(portA, "get scope a l2 recomputed", "GET", "/map/" + ScopeA + "/map-2-0-0-objects.jpg"));
                s.Add(steps.Send(portA, "get zero l1 13 0 remains", "GET", "/map/" + ZeroScope + "/map-1-13-0-objects.jpg"));
            }

            // ================= phase: grid-on =================
            {
                serverB = OnServer(tilesDir, out portB);

                var phase = Begin(phases, "grid-on");
                var s = (JsonArray)phase["steps"];
                s.Add(Post(steps, portB, "grid add match", "/map", X("0"), Y("0"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portB, "grid add mismatch log only", "/map", X("2"), Y("2"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portB, "grid add default host", "/map", X("5"), Y("0"), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portB, "grid add not found log only", "/map", X("7"), Y("7"), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portB, "grid add any address nre", "/map", X("4"), Y("4"), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portB, "grid add missing port nre", "/map", X("6"), Y("6"), DataFile("tile-b.png", tileB)));
                s.Add(Post(steps, portB, "grid add wrapped coords not found", "/map", X("-1"), Y("-1"), DataFile("tile-a.jpg", tileA)));
                s.Add(Post(steps, portB, "grid remove mismatch blocks", "/removemap", X("2"), Y("2")));
                // The remove handler checks UUID.Zero whatever SCOPE says: this
                // passes the grid on the default-host region and then removes
                // scope A 5,0, which does not exist.
                s.Add(Post(steps, portB, "grid remove scope quirk zero", "/removemap", X("5"), Y("0"), Scope(ScopeA)));
                s.Add(Post(steps, portB, "grid remove not found blocks", "/removemap", X("7"), Y("7")));
                s.Add(Post(steps, portB, "grid remove nre", "/removemap", X("4"), Y("4")));
                // Bad X parses to 0, which matches the seeded region, and the
                // removal takes out the tile the match add wrote.
                s.Add(Post(steps, portB, "grid remove bad x zero match", "/removemap", X("abc"), Y("0")));
                s.Add(Post(steps, portB, "grid remove missing y", "/removemap", X("9")));
                s.Add(Post(steps, portB, "grid remove empty y", "/removemap", X("9"), Y("")));

                var (manifest, _) = SnapshotAfterStable(tilesDir, "grid", steps, binaries);
                phase["manifest"] = manifest;
            }

            // ================= phase: get-after-grid =================
            {
                var phase = Begin(phases, "get-after-grid");
                var s = (JsonArray)phase["steps"];
                s.Add(steps.Send(portB, "get mismatch file remains", "GET", "/map/" + ZeroScope + "/map-1-2-2-objects.jpg"));
                s.Add(steps.Send(portB, "get nre file absent", "GET", "/map/" + ZeroScope + "/map-1-4-4-objects.jpg"));
                s.Add(steps.Send(portB, "get missing port file absent", "GET", "/map/" + ZeroScope + "/map-1-6-6-objects.jpg"));
                s.Add(steps.Send(portB, "get scope quirk zero remains", "GET", "/map/" + ZeroScope + "/map-1-5-0-objects.jpg"));
                s.Add(steps.Send(portB, "get scope quirk a absent", "GET", "/map/" + ScopeA + "/map-1-5-0-objects.jpg"));
                s.Add(steps.Send(portB, "get not found file remains", "GET", "/map/" + ZeroScope + "/map-1-7-7-objects.jpg"));
                s.Add(steps.Send(portB, "get removed by bad x", "GET", "/map/" + ZeroScope + "/map-1-0-0-objects.jpg"));
                s.Add(steps.Send(portB, "get wrapped file remains", "GET", "/map/" + ZeroScope + "/map-1--1--1-objects.jpg"));
                s.Add(steps.Send(portB, "get zero l2 deleted again", "GET", "/map/" + ZeroScope + "/map-2-0-0-objects.jpg"));
            }

            // ================= phase: direct =================
            {
                var phase = Begin(phases, "direct");
                var direct = new JsonArray();
                phase["direct"] = direct;

                direct.Add(DirectNode(steps, "water property", "WaterProperty", null, null, null, water));

                var service = new MapImageSvc(config);
                string format;
                byte[] reply;

                reply = service.GetMapTile("missing.jpg", UUID.Zero, out format);
                if (!reply.SequenceEqual(water))
                    throw new InvalidOperationException("direct missing tile is not the water bytes");
                direct.Add(DirectNode(steps, "missing tile", "GetMapTile", "missing.jpg", ZeroScope, format, reply));

                reply = service.GetMapTile("planted.png", UUID.Parse(ScopeA), out format);
                direct.Add(DirectNode(steps, "planted png name", "GetMapTile", "planted.png", ScopeA, format, reply));

                reply = service.GetMapTile("planted", UUID.Parse(ScopeA), out format);
                direct.Add(DirectNode(steps, "planted no extension", "GetMapTile", "planted", ScopeA, format, reply));

                reply = service.GetMapTile("planted.jpg", UUID.Parse(ScopeA), out format);
                direct.Add(DirectNode(steps, "planted jpg png content", "GetMapTile", "planted.jpg", ScopeA, format, reply));

                reply = service.GetMapTile("trunc.jpg", UUID.Parse(ScopeA), out format);
                direct.Add(DirectNode(steps, "truncated jpg", "GetMapTile", "trunc.jpg", ScopeA, format, reply));

                reply = service.GetMapTile("small-valid.jpg", UUID.Parse(ScopeA), out format);
                direct.Add(DirectNode(steps, "small valid jpg", "GetMapTile", "small-valid.jpg", ScopeA, format, reply));

                reply = service.GetMapTile("sub/dir.jpg", UUID.Parse(ScopeA), out format);
                direct.Add(DirectNode(steps, "sub directory name", "GetMapTile", "sub/dir.jpg", ScopeA, format, reply));

                // Absolute and dot-dot names must stay inside the tiles folder.
                reply = service.GetMapTile("/etc/passwd", UUID.Zero, out format);
                direct.Add(DirectNode(steps, "absolute name", "GetMapTile", "/etc/passwd", ZeroScope, format, reply));

                reply = service.GetMapTile("../../etc/passwd", UUID.Zero, out format);
                direct.Add(DirectNode(steps, "dot dot name", "GetMapTile", "../../etc/passwd", ZeroScope, format, reply));

                reply = service.GetMapTile("map-1-13-0-objects.jpg", UUID.Zero, out format);
                direct.Add(DirectNode(steps, "existing tile", "GetMapTile", "map-1-13-0-objects.jpg", ZeroScope, format, reply));
            }
        }
        finally
        {
            try { serverA.Stop(); } catch (Exception) { }
            try { serverB?.Stop(); } catch (Exception) { }
            try { Directory.Delete(tilesDir, true); } catch (IOException) { }
        }

        return Finish(action, directory, document, binaries);
    }

    // ---------- config and servers ----------

    static IniConfigSource OffConfig(string tilesDir)
    {
        var config = new IniConfigSource();
        var map = config.AddConfig("MapImageService");
        map.Set("TilesStoragePath", tilesDir);
        map.Set("LocalServiceModule", Path.Combine(AppContext.BaseDirectory, "OpenSim.Services.MapImageService.dll"));
        return config;
    }

    // The grid-on server: the same three connectors plus the [GridService] key,
    // over the pin's NullRegionData seeded with the regions below. The seed
    // happens before the connectors, so the store is the static instance the
    // GridService loads.
    static BaseHttpServer OnServer(string tilesDir, out uint port)
    {
        var store = new NullRegionData(GridConnectionString, "regions");
        store.Store(Region("11111111-0000-0000-0000-000000000001", "q30-match", 0, 0, 256, 512,
            ("serverIP", "127.0.0.1"), ("serverPort", GridPort)));
        store.Store(Region("22222222-0000-0000-0000-000000000001", "q30-mismatch", 512, 512, 256, 256,
            ("serverIP", "203.0.113.9"), ("serverPort", GridPort)));
        store.Store(Region("33333333-0000-0000-0000-000000000001", "q30-any", 1024, 1024, 256, 256,
            ("serverIP", "0.0.0.0"), ("serverPort", GridPort)));
        store.Store(Region("44444444-0000-0000-0000-000000000001", "q30-defaulthost", 1280, 0, 256, 256,
            ("serverPort", GridPort)));
        // No serverPort at all: the region's internal endpoint stays null and
        // the handler's address comparison throws, which is the "Unexpected
        // server error" path.
        store.Store(Region("55555555-0000-0000-0000-000000000001", "q30-noport", 1536, 1536, 256, 256,
            ("serverIP", "127.0.0.1")));

        var config = new IniConfigSource();
        var map = config.AddConfig("MapImageService");
        map.Set("TilesStoragePath", tilesDir);
        map.Set("LocalServiceModule", Path.Combine(AppContext.BaseDirectory, "OpenSim.Services.MapImageService.dll"));
        map.Set("GridService", Path.Combine(AppContext.BaseDirectory, "OpenSim.Services.GridService.dll"));
        var grid = config.AddConfig("GridService");
        grid.Set("StorageProvider", Path.Combine(AppContext.BaseDirectory, "OpenSim.Data.Null.dll"));
        grid.Set("ConnectionString", GridConnectionString);

        port = ProbePort();
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        new MapAddServiceConnector(config, server, "MapImageService");
        new MapGetServiceConnector(config, server, "MapImageService");
        new MapRemoveServiceConnector(config, server, "MapImageService");
        server.Start(false, false);
        return server;
    }

    static RegionData Region(string id, string name, int x, int y, int sizeX, int sizeY, params (string, string)[] data)
    {
        var region = new RegionData
        {
            RegionID = UUID.Parse(id),
            ScopeID = UUID.Zero,
            RegionName = name,
            posX = x,
            posY = y,
            sizeX = sizeX,
            sizeY = sizeY,
            Data = new Dictionary<string, object>(),
        };
        foreach ((string key, string value) in data)
            region.Data[key] = value;
        return region;
    }

    static uint ProbePort()
    {
        // Port 0 lets the OS pick a free loopback port; the grid-on server
        // binds it moments later, so the race is the same one every port
        // probe on this host carries.
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var port = (uint)((IPEndPoint)listener.LocalEndpoint).Port;
        listener.Stop();
        return port;
    }

    // ---------- form posts ----------

    sealed record Field(string Name, string Wire, JsonNode Value);

    static Field X(string value) => new("X", value, value);

    static Field Y(string value) => new("Y", value, value);

    static Field Scope(string value) => new("SCOPE", value, value);

    // A literal DATA wire text, recorded and sent exactly as given.
    static Field Literal(string wire) => new("DATA", wire, wire);

    // A DATA field whose bytes are a committed input fixture: the wire is the
    // fixture's base64 with +, / and = percent-encoded, and the document
    // references the fixture instead of carrying the bytes.
    static Field DataFile(string name, byte[] bytes) => new("DATA", Percent(Base64Of(bytes)), new JsonObject
    {
        ["file"] = "inputs/" + name,
        ["sha256"] = Convert.ToHexStringLower(SHA256.HashData(bytes)),
        ["encoding"] = "pct",
    });

    static string Base64Of(byte[] bytes) => Convert.ToBase64String(bytes);

    static string Percent(string text) => text.Replace("+", "%2B").Replace("/", "%2F").Replace("=", "%3D");

    static JsonObject Post(Steps steps, uint port, string label, string target, params Field[] fields)
        => SendForm(steps, port, label, target, false, fields);

    static JsonObject PostShard(Steps steps, uint port, string label, string target, params Field[] fields)
        => SendForm(steps, port, label, target, true, fields);

    static JsonObject SendForm(Steps steps, uint port, string label, string target, bool shard, Field[] fields)
    {
        var body = new StringBuilder();
        var recorded = new JsonArray();
        foreach (Field field in fields)
        {
            if (body.Length > 0)
                body.Append('&');
            body.Append(field.Name).Append('=').Append(field.Wire);
            recorded.Add(new JsonArray { field.Name, field.Value });
        }
        JsonObject step = steps.Send(port, label, "POST", target, body.ToString(), shard);
        // The fields determine the body exactly; the base64 of a tile input
        // would otherwise bloat the document.
        step.Remove("body");
        step["fields"] = recorded;
        return step;
    }

    // ---------- tiles folder ----------

    static (JsonObject, List<KeyValuePair<string, byte[]>>) Snapshot(string tilesDir, string phase)
    {
        var manifest = new JsonObject();
        var files = new List<KeyValuePair<string, byte[]>>();
        foreach (string file in Directory.GetFiles(tilesDir, "*", SearchOption.AllDirectories).OrderBy(p => p, StringComparer.Ordinal))
        {
            string rel = Path.GetRelativePath(tilesDir, file).Replace(Path.DirectorySeparatorChar, '/');
            byte[] bytes = File.ReadAllBytes(file);
            manifest[rel] = HashNode(bytes);
            files.Add(new KeyValuePair<string, byte[]>("tiles/" + phase + "/" + rel, bytes));
        }
        return (manifest, files);
    }

    // The zoom queue of the pin fires its fuse 5 seconds after the first
    // enqueue following idle and later enqueues do not extend it, so a quiet
    // 12 seconds after the last change means the work is done.
    static void WaitStable(string tilesDir)
    {
        var deadline = DateTime.UtcNow.AddSeconds(180);
        string last = DirectoryKey(tilesDir);
        var lastChange = DateTime.UtcNow;
        while (true)
        {
            Thread.Sleep(400);
            string now = DirectoryKey(tilesDir);
            if (now != last)
            {
                last = now;
                lastChange = DateTime.UtcNow;
            }
            else if ((DateTime.UtcNow - lastChange).TotalSeconds >= 12)
                return;
            if (DateTime.UtcNow > deadline)
                throw new TimeoutException("tiles directory still changing after 180 seconds");
        }
    }

    static string DirectoryKey(string tilesDir)
    {
        var key = new StringBuilder();
        foreach (string file in Directory.GetFiles(tilesDir, "*", SearchOption.AllDirectories).OrderBy(p => p, StringComparer.Ordinal))
        {
            var info = new FileInfo(file);
            key.Append(Path.GetRelativePath(tilesDir, file)).Append(':')
                .Append(info.Length).Append(':').Append(info.LastWriteTimeUtc.Ticks).Append('\n');
        }
        return key.ToString();
    }

    static (JsonObject, List<KeyValuePair<string, byte[]>>) SnapshotAfterStable(
        string tilesDir, string phase, Steps steps, List<KeyValuePair<string, byte[]>> binaries)
    {
        WaitStable(tilesDir);
        var (manifest, files) = Snapshot(tilesDir, phase);
        foreach (var (name, bytes) in files)
        {
            steps.Learn(name, bytes);
            binaries.Add(new KeyValuePair<string, byte[]>(name, bytes));
        }
        return (manifest, files);
    }

    // ---------- document ----------

    static JsonObject Begin(JsonArray phases, string name)
    {
        var phase = new JsonObject { ["name"] = name, ["steps"] = new JsonArray() };
        phases.Add(phase);
        return phase;
    }

    static JsonObject HashNode(byte[] bytes) => new()
    {
        ["sha256"] = Convert.ToHexStringLower(SHA256.HashData(bytes)),
        ["size"] = bytes.Length,
    };

    static JsonObject DirectNode(Steps steps, string label, string op, string file, string scope, string format, byte[] reply)
    {
        var node = new JsonObject
        {
            ["label"] = label,
            ["op"] = op,
            ["reply"] = steps.ReplyNode(reply),
        };
        if (op == "GetMapTile")
        {
            node["file"] = file;
            node["scope"] = scope;
            node["format"] = format;
        }
        return node;
    }

    static byte[] LoadOrWrite(string action, string dir, string name, Func<byte[]> make)
    {
        string path = Path.Combine(dir, name);
        if (action == "generate" && !File.Exists(path))
            File.WriteAllBytes(path, make());
        if (!File.Exists(path))
            throw new InvalidOperationException("missing input fixture " + name + "; run generate first");
        return File.ReadAllBytes(path);
    }

    static int Finish(string action, string directory, JsonObject document, List<KeyValuePair<string, byte[]>> binaries)
    {
        var json = JsonSerializer.Serialize(document, new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";
        if (action == "generate")
        {
            foreach (var (name, bytes) in binaries)
            {
                string target = Path.Combine(directory, name);
                Directory.CreateDirectory(Path.GetDirectoryName(target));
                File.WriteAllBytes(target, bytes);
            }
            File.WriteAllText(Path.Combine(directory, "observations.json"), json);
            Console.WriteLine("map image oracle: wrote " + binaries.Count + " fixture files and observations.json");
            return 0;
        }

        string committedPath = Path.Combine(directory, "observations.json");
        if (!File.Exists(committedPath))
            throw new InvalidOperationException("run generate first: missing " + committedPath);
        if (File.ReadAllText(committedPath).ReplaceLineEndings("\n") != json)
            throw new InvalidOperationException("observations differ from the committed fixtures");
        foreach (var (name, bytes) in binaries)
        {
            string target = Path.Combine(directory, name);
            if (!File.Exists(target))
                throw new InvalidOperationException("missing committed fixture " + name);
            if (!File.ReadAllBytes(target).SequenceEqual(bytes))
                throw new InvalidOperationException("committed fixture bytes differ: " + name);
        }
        Console.WriteLine("map image oracle: observations.json and " + binaries.Count + " fixture files match");
        return 0;
    }

    // ---------- image inputs ----------

    static SKBitmap Pattern(int which, int width, int height)
    {
        var bitmap = new SKBitmap(width, height, SKColorType.Bgra8888, SKAlphaType.Opaque);
        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                bitmap.SetPixel(x, y, which switch
                {
                    0 => new SKColor((byte)(x * 255 / (width - 1)), (byte)(y * 255 / (height - 1)), (byte)((x * 7 + y * 13) & 0xFF), 255),
                    1 => ((x / 32) + (y / 32)) % 2 == 0 ? new SKColor(20, 40, 220, 255) : new SKColor(240, 220, 30, 255),
                    2 => new SKColor((byte)(x * 255 / (width - 1)), 128, (byte)(255 - y * 255 / (height - 1)), 255),
                    3 => new SKColor(200, (byte)((x + y) & 0xFF), 40, 255),
                    4 => new SKColor(40, 200, (byte)((x * 3 + y * 5) & 0xFF), 255),
                    _ => new SKColor((byte)(x & 0xFF), (byte)(y & 0xFF), 128, 255),
                });
            }
        }
        return bitmap;
    }

    static byte[] JpegOf(int which, int width, int height, int quality)
    {
        using var bitmap = Pattern(which, width, height);
        using var data = bitmap.Encode(SKEncodedImageFormat.Jpeg, quality);
        return data.ToArray();
    }

    static byte[] PngOf(int which, int width, int height)
    {
        using var bitmap = Pattern(which, width, height);
        using var data = bitmap.Encode(SKEncodedImageFormat.Png, 100);
        return data.ToArray();
    }
}