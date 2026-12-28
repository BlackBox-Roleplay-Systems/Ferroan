// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// Calls the unmodified pinned XInventoryServicesConnector over a loopback
// responder that injects one reply body (Q854). The connector is the pin's own
// and so is the reply's reader: `MakePostDicRequest` reads every reply through
// `ServerUtils.ParseXmlResponse(Stream)` (Inventory/XInventoryServicesConnector.cs
// 841) and rethrows what that raises (847), so what these cases record is what
// the region's move and its read-backs see when a service answers a document
// the reader cannot parse. Nothing from that checkout is copied into this
// repository. These are fault and shape tests over an injected reply, not
// production traffic.

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Services.Connectors;

namespace Ferroan.HttpOracle;

static class MoveReplyCases
{
    /// The agent every case moves for, and the ids each case moves or reads.
    /// Every `GetItem` case names an id no other case uses, because the
    /// connector's item cache is static and outlives the call: a case that
    /// reused a cached id would answer from the cache and post nothing at all.
    static readonly UUID Mover = new("00000000-0000-4000-8000-0000000000a1");

    static readonly JsonSerializerOptions Options = new() { WriteIndented = true, NewLine = "\n" };

    public static void Run(string directory, string revision, bool generate)
    {
        // The connector's own global client pool, as MapCases.Run sets it up.
        WebUtil.SetupHTTPClients(false, false, null, 16);
        Directory.CreateDirectory(directory);
        List<(string Name, string Body, string Call, UUID Item, UUID Folder)> cases = Build();
        List<string> manifest = ["format 1", "revision " + revision, "source the real Tranquillity XInventoryServicesConnector and the pin's ServerUtils; controlled loopback HTTP reply injection", ""];
        foreach ((string name, string body, string call, UUID item, UUID folder) in cases)
        {
            string first = Execute(name, body, call, item, folder).ToJsonString(Options) + "\n";
            string second = Execute(name, body, call, item, folder).ToJsonString(Options) + "\n";
            if (first != second) throw new InvalidOperationException(name + " is not deterministic");
            CheckOrWrite(Path.Combine(directory, name + ".json"), first, generate);
            manifest.Add(name);
        }
        CheckOrWrite(Path.Combine(directory, "manifest.txt"), string.Join("\n", manifest) + "\n", generate);
        Console.WriteLine($"move-reply: {(generate ? "generated" : "verified")} {cases.Count} connector cases");
    }

    // The bodies the region's move has to survive, each through the call the
    // region makes with it. `MoveItems` (487-514) catches nothing and returns
    // `CheckReturn(ret)` (131-146), so an undecodable answer leaves it as an
    // exception and a `ServerResponse`-less answer as a refusal. `GetItem`
    // (536-561) wraps the same request in a `catch` that answers null. The
    // first body is the one Q854's independent review posted at a healthy
    // `MOVEITEMS`: a `ServerResponse` whose `RESULT` is opened and never closed.
    static List<(string Name, string Body, string Call, UUID Item, UUID Folder)> Build()
    {
        return
        [
            ("move-truncated", "<ServerResponse><RESULT>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b1"),
                new UUID("00000000-0000-4000-8000-0000000000c1")),
            ("move-refused", "<ServerResponse><RESULT>False</RESULT></ServerResponse>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b2"),
                new UUID("00000000-0000-4000-8000-0000000000c2")),
            ("move-accepted", "<ServerResponse><RESULT>True</RESULT></ServerResponse>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b3"),
                new UUID("00000000-0000-4000-8000-0000000000c3")),
            // A `ServerResponse`-less document reads as an empty map, and an
            // empty map is `CheckReturn`'s false: a refusal, not a failure. The
            // two must not be confused, because only one of them lets the
            // region go on to read the rows back.
            ("move-no-server-response", "<other>a</other>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b4"),
                new UUID("00000000-0000-4000-8000-0000000000c4")),
            ("getitem-truncated", "<ServerResponse><RESULT>", "get",
                new UUID("00000000-0000-4000-8000-0000000000b5"), Mover),
            ("getitem-refused", "<ServerResponse><RESULT>False</RESULT></ServerResponse>", "get",
                new UUID("00000000-0000-4000-8000-0000000000b6"), Mover)
        ];
    }

    static JsonObject Execute(string name, string body, string call, UUID item, UUID folder)
    {
        using TcpListener listener = new(IPAddress.Loopback, 0);
        listener.Start(1);
        string uri = "http://127.0.0.1:" + ((IPEndPoint)listener.LocalEndpoint).Port;
        using CancellationTokenSource timeout = new(TimeSpan.FromSeconds(20));
        Task<JsonObject> capture = Capture(listener, body, timeout.Token);
        Task<JsonObject> connector = Task.Run(() => Invoke(uri, call, item, folder));
        JsonObject outcome = connector.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        JsonObject request = capture.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        return new JsonObject
        {
            ["kind"] = "move-reply",
            ["call"] = call,
            ["principal"] = Mover.ToString(),
            ["item"] = item.ToString(),
            ["folder"] = folder.ToString(),
            ["injected_response"] = new JsonObject
            {
                ["status"] = 200,
                ["content_type"] = "application/xml",
                ["body"] = body
            },
            ["request"] = request,
            ["outcome"] = outcome
        };
    }

    /// One connector call against one injected reply, recorded as the caller
    /// outside `Scene.MoveInventoryItem` (Scene.Inventory.cs 1685-1700, which
    /// has no `try`) sees it: the value the method returned, or the exception it
    /// threw.
    static JsonObject Invoke(string uri, string call, UUID itemId, UUID folderId)
    {
        // The `string serverURI` constructor (73-80), which appends the path the
        // responder listens on and registers no stat.
        var connector = new XInventoryServicesConnector(uri);
        JsonObject outcome = new();
        try
        {
            if (call == "move")
            {
                var items = new List<InventoryItemBase> { new(itemId, Mover) { Folder = folderId } };
                outcome["returned"] = connector.MoveItems(Mover, items) ? "true" : "false";
            }
            else
            {
                InventoryItemBase item = connector.GetItem(Mover, itemId);
                outcome["returned"] = item is null ? "null" : "item";
                if (item is not null)
                    outcome["item_id"] = item.ID.ToString();
            }
            outcome["threw"] = false;
        }
        catch (Exception exception)
        {
            // 847's `throw;`: the reader's exception, unmodified, leaving the
            // connector for whichever caller has no catch of its own.
            outcome["threw"] = true;
            outcome["exception"] = exception.GetType().Name;
        }
        return outcome;
    }

    /// The responder: read the connector's POST, then write the one reply the
    /// case names. The request is recorded because the body the pin posts is
    /// part of what the two roads share — both calls reach the service, and
    /// only the answer differs.
    static async Task<JsonObject> Capture(TcpListener listener, string body, CancellationToken token)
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
        int length = 0;
        foreach (string line in lines.Skip(1).Where(line => line.StartsWith("Content-Length", StringComparison.OrdinalIgnoreCase)))
            length = int.Parse(line[(line.IndexOf(':') + 1)..].Trim());
        if (length < 0 || length > 262144) throw new IOException("request body exceeds limit");
        byte[] request = new byte[length];
        await stream.ReadExactlyAsync(request, token);
        byte[] reply = Encoding.UTF8.GetBytes(body);
        byte[] responseHeader = Encoding.ASCII.GetBytes($"HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {reply.Length}\r\nConnection: close\r\n\r\n");
        await stream.WriteAsync(responseHeader, token);
        await stream.WriteAsync(reply, token);
        return new JsonObject
        {
            ["method"] = start[0],
            ["path"] = start[1],
            ["body"] = Encoding.UTF8.GetString(request),
            ["body_bytes"] = request.Length
        };
    }

    static void CheckOrWrite(string path, string value, bool generate)
    {
        if (generate) File.WriteAllText(path, value, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != value)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the pinned connector");
    }
}