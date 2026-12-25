// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// Calls the unmodified pinned MapImageServicesConnector (Q675, P5.59). The
// loopback responder injects replies; these are wire tests of what the
// connector posts to <uri>/map and what it makes of the answer, so they are
// fault and shape tests rather than production traffic.

using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Server.Base;
using OpenSim.Services.Connectors;

namespace Ferroan.HttpOracle;

static class MapCases
{
    // The three tile payloads. `Padded` is four bytes, so its base64 carries
    // `+`, `/` and `=` — the three characters BuildQueryString escapes and the
    // only three a JPEG's base64 can hold. `Unpadded` is three, so the padding
    // is absent and the other two escapes still appear. `Sweep` is every byte
    // value from 0 to 255, which reaches all four base64 alphabet groups and
    // every escape the encoder can produce over a 256-byte payload. It is not
    // the committed tile the Rust side compares a real 256x256 JPEG against;
    // that is `fixtures/map-upload/tiles/ferroan-prim-256.jpg`, posted by
    // `the_worker_posts_the_tile_the_fixture_commits`, while this case is
    // replayed over its own payload by `every_recorded_case_matches_the_pinned_connector`.
    static readonly byte[] Padded = [0xFB, 0xFF, 0xBF, 0x00];
    static readonly byte[] Unpadded = [0xFB, 0xFF, 0xBF];
    static readonly byte[] Sweep = Enumerable.Range(0, 256).Select(value => (byte)value).ToArray();

    // A region scope, and the zero scope the connector's own branch keys on.
    static readonly UUID Scope = new("00000000-0000-4000-8000-000000000003");

    static readonly JsonSerializerOptions Options = new() { WriteIndented = true, NewLine = "\n" };

    public static void Run(string directory, string revision, bool generate)
    {
        OpenSim.Framework.WebUtil.SetupHTTPClients(false, false, null, 16);
        Directory.CreateDirectory(directory);
        List<(string Name, int X, int Y, byte[] Tile, UUID Scope, string Reply, int Status)> cases = Build();
        List<string> manifest = ["format 1", "revision " + revision, "source the real Tranquillity MapImageServicesConnector and the pin's own reply helpers; controlled loopback HTTP reply injection", ""];
        foreach ((string name, int x, int y, byte[] tile, UUID scope, string reply, int status) in cases)
        {
            string first = Execute(name, x, y, tile, scope, reply, status).ToJsonString(Options) + "\n";
            string second = Execute(name, x, y, tile, scope, reply, status).ToJsonString(Options) + "\n";
            if (first != second) throw new InvalidOperationException(name + " is not deterministic");
            CheckOrWrite(Path.Combine(directory, name + ".json"), first, generate);
            manifest.Add(name);
        }
        CheckOrWrite(Path.Combine(directory, "manifest.txt"), string.Join("\n", manifest) + "\n", generate);
        Console.WriteLine($"map-upload: {(generate ? "generated" : "verified")} {cases.Count} AddMapTile cases");
    }

    // The request-side cases are the connector's own two BuildQueryString
    // dictionaries (156 and 169, scoped and unscoped), the base64 shapes a JPEG
    // can reach, and the two int extremes a region location can be given. The
    // reply-side cases are the connector's own branches: the first two are the
    // only two shapes MapServerPostHandler.ProcessRequest
    // (MapAddServerConnector.cs 99-183) ever writes —
    // Util.sucessResultSuccess and Util.ResultFailureMessage — and the rest are
    // replies a non-Tranquillity or half-written map service can send, which
    // the connector still has to read. Each one is recorded against what the
    // pinned connector returned: its bool and its out reason. The reason is
    // only ever set on the failure branch (196-201), so the recording witnesses
    // refusal for every other case and not which debug line it took.
    static List<(string Name, int X, int Y, byte[] Tile, UUID Scope, string Reply, int Status)> Build()
    {
        return
        [
            ("scope-success", 1024, 2048, Padded, Scope, Success(), 200),
            ("noscope-success", 1024, 2048, Padded, UUID.Zero, Success(), 200),
            ("sweep-escape", 0, 0, Sweep, Scope, Success(), 200),
            ("unpadded", 1024, 2048, Unpadded, Scope, Success(), 200),
            ("negative-loc", -1, -256, Padded, Scope, Success(), 200),
            ("int-extremes", int.MaxValue, int.MinValue, Padded, Scope, Success(), 200),
            ("failure-message", 1024, 2048, Padded, Scope, Failure("Region not found at given coordinates"), 200),
            ("failure-empty-message", 1024, 2048, Padded, Scope, Failure(""), 200),
            ("failure-uppercase", 1024, 2048, Padded, Scope, Envelope("<Result>FAILURE</Result><Message>No such tile</Message>"), 200),
            ("result-uppercase", 1024, 2048, Padded, Scope, Envelope("<Result>SUCCESS</Result>"), 200),
            ("result-padded", 1024, 2048, Padded, Scope, Envelope("<Result> success </Result>"), 200),
            ("result-empty", 1024, 2048, Padded, Scope, Envelope("<Result></Result>"), 200),
            ("result-unknown", 1024, 2048, Padded, Scope, Envelope("<Result>Maybe</Result>"), 200),
            ("result-absent", 1024, 2048, Padded, Scope, Envelope("<Other>something</Other>"), 200),
            ("reply-no-envelope", 1024, 2048, Padded, Scope, "<Result>Success</Result>", 200),
            ("reply-empty", 1024, 2048, Padded, Scope, "", 200),
            ("status-500", 1024, 2048, Padded, Scope, Success(), 500)
        ];
    }

    // The pin's own two reply helpers, so the injected bodies are the bytes the
    // C# map service really writes (Util.cs 778 and 782).
    static string Success() => Encoding.UTF8.GetString(Util.sucessResultSuccess);

    static string Failure(string message) => Encoding.UTF8.GetString(Util.ResultFailureMessage(message));

    // ServerUtils.ParseXmlResponse (509-526) reads to a ServerResponse element
    // before ScanXmlResponse reads its children, so a reply with no such element
    // parses to nothing however well formed the rest of it is. The hand-written
    // cases carry the pin's own declaration spelling, spaces and all, so the only
    // difference between them and Success() is the Result text under test.
    static string Envelope(string body) => "<?xml version =\"1.0\"?><ServerResponse>" + body + "</ServerResponse>";

    static void CheckOrWrite(string path, string value, bool generate)
    {
        if (generate) File.WriteAllText(path, value, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != value)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the pinned connector");
    }

    static JsonObject Execute(string name, int x, int y, byte[] tile, UUID scope, string reply, int status)
    {
        using TcpListener listener = new(IPAddress.Loopback, 0);
        listener.Start(1);
        string uri = "http://127.0.0.1:" + ((IPEndPoint)listener.LocalEndpoint).Port;
        using CancellationTokenSource timeout = new(TimeSpan.FromSeconds(20));
        Task<JsonObject> capture = Capture(listener, status, reply, timeout.Token);
        Task<JsonObject> connector = Task.Run(() => Invoke(uri, x, y, tile, scope));
        JsonObject outcome = connector.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        JsonObject request = capture.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        return new JsonObject
        {
            ["case"] = name,
            ["sent"] = new JsonObject { ["x"] = x, ["y"] = y, ["scope"] = scope.ToString(), ["tile_length"] = tile.Length, ["tile_sha256"] = Digest(tile) },
            ["request"] = request,
            ["injected_response"] = new JsonObject { ["status"] = status, ["content_type"] = "application/xml", ["body"] = reply },
            ["outcome"] = outcome
        };
    }

    static JsonObject Invoke(string uri, int x, int y, byte[] tile, UUID scope)
    {
        bool accepted = new MapImageServicesConnector(uri).AddMapTile(x, y, tile, scope, out string reason);
        return new JsonObject { ["accepted"] = accepted, ["reason"] = reason };
    }

    static string Digest(byte[] value) => Convert.ToHexString(SHA256.HashData(value)).ToLowerInvariant();

    // The same capture StatusCases makes, plus the read-back: what the pin's own
    // ParseQueryString recovers from the body the connector posted, and the
    // bytes Convert.FromBase64String gives it. Those two are what
    // MapServerPostHandler (MapAddServerConnector.cs) parses out of the request
    // before it calls the service, so a body that differs from the connector's
    // shows here and not only in the raw text.
    static async Task<JsonObject> Capture(TcpListener listener, int status, string body, CancellationToken token)
    {
        using TcpClient socket = await listener.AcceptTcpClientAsync(token);
        using NetworkStream stream = socket.GetStream();
        List<byte> header = [];
        byte[] one = new byte[1];
        while (header.Count < 16384)
        {
            if (await stream.ReadAsync(one, token) != 1) throw new IOException("EOF before request headers");
            header.Add(one[0]);
            if (header.Count >= 4 && header.TakeLast(4).SequenceEqual(new byte[] { 13, 10, 13, 10 })) break;
        }
        if (header.Count >= 16384) throw new IOException("request headers exceed limit");
        string[] lines = Encoding.ASCII.GetString(header.ToArray()).Split("\r\n");
        string[] start = lines[0].Split(' ');
        Dictionary<string, string> headers = new(StringComparer.OrdinalIgnoreCase);
        foreach (string line in lines.Skip(1).Where(line => line.Contains(':')))
        {
            int colon = line.IndexOf(':');
            headers[line[..colon]] = line[(colon + 1)..].Trim();
        }
        int length = int.Parse(headers["Content-Length"]);
        if (length < 0 || length > 262144) throw new IOException("request body exceeds limit");
        byte[] request = new byte[length];
        await stream.ReadExactlyAsync(request, token);
        byte[] reply = Encoding.UTF8.GetBytes(body);
        byte[] responseHeader = Encoding.ASCII.GetBytes($"HTTP/1.1 {status} {(status == 200 ? "OK" : "Internal Server Error")}\r\nContent-Type: application/xml\r\nContent-Length: {reply.Length}\r\nConnection: close\r\n\r\n");
        await stream.WriteAsync(responseHeader, token);
        await stream.WriteAsync(reply, token);

        string text = Encoding.UTF8.GetString(request);
        JsonObject captured = new()
        {
            ["method"] = start[0],
            ["path"] = start[1],
            ["content_type"] = headers["Content-Type"],
            ["body"] = text,
            ["body_bytes"] = request.Length
        };
        Dictionary<string, object> parsed = ServerUtils.ParseQueryString(text);
        JsonObject readBack = new();
        foreach (string key in new[] { "X", "Y", "SCOPE", "TYPE", "DATA" })
            readBack[key] = parsed.TryGetValue(key, out object value) ? JsonSerializer.SerializeToNode(value.ToString()) : null;
        captured["read_back"] = readBack;
        if (parsed.TryGetValue("DATA", out object raw))
        {
            byte[] decoded = Convert.FromBase64String(raw.ToString());
            captured["decoded"] = new JsonObject { ["length"] = decoded.Length, ["sha256"] = Digest(decoded) };
        }
        return captured;
    }
}
