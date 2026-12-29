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

    /// One injected reply and the call it goes to. The framing is part of the
    /// case and not a detail of the responder, because the connector tests it
    /// before it tests the bytes: `MakePostDicRequest` reads the reply only when
    /// `Content.Headers.ContentLength` is a nonzero `long`
    /// (`Inventory/XInventoryServicesConnector.cs` 838) and answers the empty
    /// dictionary at 862 when the header is absent, so one body under two
    /// framings is two answers and neither can be recorded without the other.
    internal readonly record struct Reply(
        string Name,
        string Body,
        string Call,
        UUID Item,
        UUID Folder,
        string Framing);

    /// The two framings the responder writes. `length` is what every case but
    /// the chunked one carries; `chunked` is HTTP/1.1 chunked encoding with no
    /// `Content-Length` at all, which is what a service that does not know its
    /// answer's length sends and what makes 838's test fail.
    const string Length = "length";
    const string Chunked = "chunked";

    /// Q854's independent review of `3a747819a8`: the review's paragraph, and
    /// the upper-case `&#X` in it, in front of the refusal `move-refused` below
    /// already records. The reader's grammar has `&#x` and not `&#X`, so it takes
    /// the `&#`, looks for a decimal digit, finds the `X` and raises inside
    /// `ReadToFollowing` (`ServerUtils.cs` 541) — the same road a bare `&` takes,
    /// and for the same reason rather than by a similar one. 847 rethrows it,
    /// `MoveItems` catches nothing, and the scene leaves at 1691 before the
    /// read-backs at 1694, so the refusal behind the paragraph is never read.
    ///
    /// The review served that paragraph in front of two `item` rows rather than a
    /// refusal. The pin raises at 541 and so never reaches the rows, which is why
    /// `xml-stream-uppercase-hex-ref-before-root` records the review's own bytes
    /// at `fixtures/http` and this case does not repeat them: a body whose rows
    /// are never read measures the paragraph only if nothing else in it can
    /// throw. The pair here and `move-refused` differ in the one paragraph and in
    /// nothing else, and that is what measures it — without the paragraph the
    /// answer is `false`, with it the answer is a throw.
    internal const string UppercaseHexRefReply =
        "<p>Inventory unavailable &#X2014; retry later</p>"
        + "<ServerResponse><RESULT>False</RESULT></ServerResponse>";

    public static void Run(string directory, string revision, bool generate)
    {
        // The connector's own global client pool, as MapCases.Run sets it up.
        WebUtil.SetupHTTPClients(false, false, null, 16);
        Directory.CreateDirectory(directory);
        List<Reply> cases = Build();
        List<string> manifest = ["format 1", "revision " + revision, "source the real Tranquillity XInventoryServicesConnector and the pin's ServerUtils; controlled loopback HTTP reply injection", ""];
        foreach (Reply reply in cases)
        {
            string first = Execute(reply).ToJsonString(Options) + "\n";
            string second = Execute(reply).ToJsonString(Options) + "\n";
            if (first != second) throw new InvalidOperationException(reply.Name + " is not deterministic");
            CheckOrWrite(Path.Combine(directory, reply.Name + ".json"), first, generate);
            manifest.Add(reply.Name);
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
    static List<Reply> Build()
    {
        return
        [
            new("move-truncated", "<ServerResponse><RESULT>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b1"),
                new UUID("00000000-0000-4000-8000-0000000000c1"), Length),
            new("move-refused", "<ServerResponse><RESULT>False</RESULT></ServerResponse>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b2"),
                new UUID("00000000-0000-4000-8000-0000000000c2"), Length),
            new("move-accepted", "<ServerResponse><RESULT>True</RESULT></ServerResponse>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b3"),
                new UUID("00000000-0000-4000-8000-0000000000c3"), Length),
            // A `ServerResponse`-less document reads as an empty map, and an
            // empty map is `CheckReturn`'s false: a refusal, not a failure. The
            // two must not be confused, because only one of them lets the
            // region go on to read the rows back.
            new("move-no-server-response", "<other>a</other>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b4"),
                new UUID("00000000-0000-4000-8000-0000000000c4"), Length),
            // Q854's independent review, its second finding: the same truncated
            // body under a framing that names no length. 838's test fails, so
            // the body is never read, `respDic` stays null, 862 answers the
            // empty dictionary and `MoveItems` returns `CheckReturn`'s false —
            // a refusal and not the exception `move-truncated` above throws. The
            // scene's warning at 1692 is the only thing the false costs, and
            // its read-backs at 1694 run whatever it said.
            new("move-truncated-chunked", "<ServerResponse><RESULT>", "move",
                new UUID("00000000-0000-4000-8000-0000000000b7"),
                new UUID("00000000-0000-4000-8000-0000000000c7"), Chunked),
            // Q854's independent review, its first finding: a service that
            // answers a plain-text error. `&` opens an entity or a character
            // reference and nothing else is character data, so the reader throws
            // inside `ReadToFollowing` (541) and the connector rethrows at 847.
            new("move-bare-ampersand", "Missing IDLIST & DESTLIST", "move",
                new UUID("00000000-0000-4000-8000-0000000000b8"),
                new UUID("00000000-0000-4000-8000-0000000000c8"), Length),
            // Q854's independent review of `3a747819a8`, its one FIX: the same
            // road taken by a reference whose syntax the reader does not have. An
            // upper-case `&#X` is not `&#x` to it, so the review's paragraph in
            // front of the refusal raises inside the scan and the connector
            // rethrows, where `move-refused` above answers the same refusal
            // false. The lower-case spelling is valid and is not a case here: it
            // is recorded, as the review asks, at `fixtures/http`'s
            // `xml-stream-lowercase-hex-ref-in-skipped-text`, which both overloads
            // read past to the root.
            new("move-uppercase-hex-ref", UppercaseHexRefReply, "move",
                new UUID("00000000-0000-4000-8000-0000000000ba"),
                new UUID("00000000-0000-4000-8000-0000000000ca"), Length),
            new("getitem-truncated", "<ServerResponse><RESULT>", "get",
                new UUID("00000000-0000-4000-8000-0000000000b5"), Mover, Length),
            new("getitem-refused", "<ServerResponse><RESULT>False</RESULT></ServerResponse>", "get",
                new UUID("00000000-0000-4000-8000-0000000000b6"), Mover, Length),
            // The read-back under the framing 838 tests, and the reason the
            // length check belongs to `MakePostDicRequest` (791) and not to the
            // move: 838 runs before the reply is handed to either overload, so
            // every call the connector makes reads nothing at all from a reply
            // that names no length. `GetItem` answers null either way — its
            // catch at 550-555 folds the exception into the same nothing — and
            // this records that the two roads meet here rather than assuming it.
            new("getitem-truncated-chunked", "<ServerResponse><RESULT>", "get",
                new UUID("00000000-0000-4000-8000-0000000000b9"), Mover, Chunked)
        ];
    }

    static JsonObject Execute(Reply reply)
    {
        using TcpListener listener = new(IPAddress.Loopback, 0);
        listener.Start(1);
        string uri = "http://127.0.0.1:" + ((IPEndPoint)listener.LocalEndpoint).Port;
        using CancellationTokenSource timeout = new(TimeSpan.FromSeconds(20));
        Task<JsonObject> capture = Capture(listener, reply, timeout.Token);
        Task<JsonObject> connector = Task.Run(() => Invoke(uri, reply.Call, reply.Item, reply.Folder));
        JsonObject outcome = connector.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        JsonObject request = capture.WaitAsync(timeout.Token).GetAwaiter().GetResult();
        return new JsonObject
        {
            ["kind"] = "move-reply",
            ["call"] = reply.Call,
            ["principal"] = Mover.ToString(),
            ["item"] = reply.Item.ToString(),
            ["folder"] = reply.Folder.ToString(),
            ["injected_response"] = new JsonObject
            {
                ["status"] = 200,
                ["content_type"] = "application/xml",
                ["framing"] = reply.Framing,
                ["body"] = reply.Body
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
    /// case names under the framing the case names. The request is recorded
    /// because the body the pin posts is part of what the two roads share — both
    /// calls reach the service, and only the answer differs. The framing is
    /// written here and not left to an HTTP library, because 838's test reads
    /// the `Content-Length` header off the wire and a library that supplied one
    /// for a chunked body would record an answer the pin never gave.
    static async Task<JsonObject> Capture(TcpListener listener, Reply reply, CancellationToken token)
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
        byte[] bytes = Encoding.UTF8.GetBytes(reply.Body);
        byte[] responseHeader = Encoding.ASCII.GetBytes(reply.Framing switch
        {
            Chunked => $"HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            Length => $"HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {bytes.Length}\r\nConnection: close\r\n\r\n",
            _ => throw new InvalidOperationException("unknown framing " + reply.Framing)
        });
        await stream.WriteAsync(responseHeader, token);
        if (reply.Framing == Chunked)
        {
            // One chunk carrying the whole body, then the zero-size chunk that
            // ends it. Nothing here names a length the connector could read.
            byte[] size = Encoding.ASCII.GetBytes($"{bytes.Length:x}\r\n");
            byte[] end = Encoding.ASCII.GetBytes("\r\n0\r\n\r\n");
            await stream.WriteAsync(size, token);
            await stream.WriteAsync(bytes, token);
            await stream.WriteAsync(end, token);
        }
        else
        {
            await stream.WriteAsync(bytes, token);
        }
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