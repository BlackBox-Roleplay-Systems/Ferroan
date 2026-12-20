// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Collections.Specialized;
using System.Net;
using System.Text;
using System.Text.Json;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.CoreModules.World.Estate;

namespace Ferroan.HttpOracle;

/// <summary>
/// The estate handler's own answers, measured from the pin's real
/// <c>EstateSimpleRequestHandler</c> at the pinned revision (Q663). The
/// handler is constructed the way <c>EstateModule.Initialise</c> constructs
/// it (the module with the token the resolution left), over an empty scene
/// list, so every parsed method answers over a loop that runs zero times and
/// every refusal answers the False document: the fixture compares the pin's
/// parse, token, dispatch and field semantics — and the exact reply bytes
/// <c>Util.DocToBytes</c> writes — against Ferroan's port. The estate id
/// comparisons (the <c>(uint)</c> cast of two methods against the long
/// promotion of three) need a live <c>Scene</c> and are not observable here;
/// the Rust side carries them from the source, and the found doc records the
/// gap.
/// </summary>
static class EstateCases
{
    /// <summary>The request the handler reads: a method and the body bytes.</summary>
    sealed class FakeRequest(string method, byte[] body) : IOSHttpRequest
    {
        public string[] AcceptTypes { get; } = [];
        public Encoding ContentEncoding { get; } = Encoding.UTF8;
        public long ContentLength { get; } = body.Length;
        public long ContentLength64 { get; } = body.Length;
        public string ContentType { get; } = "application/x-www-form-urlencoded";
        public bool HasEntityBody { get; } = true;
        public NameValueCollection Headers { get; } = [];
        public string HttpMethod { get; } = method;
        public Stream InputStream { get; } = new MemoryStream(body);
        public bool IsSecured { get; } = false;
        public bool KeepAlive { get; } = true;
        public NameValueCollection QueryString { get; } = [];
        public Hashtable Query { get; } = [];
        public HashSet<string> QueryFlags { get; } = [];
        public Dictionary<string, string> QueryAsDictionary { get; } = [];
        public string RawUrl { get; } = "/estate";
        public IPEndPoint RemoteIPEndPoint { get; } = new(IPAddress.Loopback, 0);
        public IPEndPoint LocalIPEndPoint { get; } = new(IPAddress.Loopback, 0);
        public Uri Url { get; } = new("http://localhost/estate");
        public string UriPath { get; } = "/estate";
        public string UserAgent { get; } = "ferroan-http-oracle";
        public double ArrivalTS { get; } = 0;
    }

    /// <summary>The response the handler writes: what the fixture records.</summary>
    sealed class FakeResponse : IOSHttpResponse
    {
        public string ContentType { get; set; }
        public long ContentLength { get; set; }
        public long ContentLength64 { get; set; }
        public Encoding ContentEncoding { get; set; }
        public bool KeepAlive { get; set; } = true;
        public int KeepAliveTimeout { get; set; }
        public Stream OutputStream => throw new NotSupportedException();
        public string ProtocolVersion { get; set; }
        public int Priority { get; set; }
        public byte[] RawBuffer { get; set; }
        public int RawBufferStart { get; set; }
        public int RawBufferLen { get; set; }
        public Stream Body => throw new NotSupportedException();
        public bool SendChunked { get; set; }
        public int StatusCode { get; set; }
        public string StatusDescription { get; set; }
        public double RequestTS { get; } = 0;
        public void Redirect(string url, HttpStatusCode redirStatusCode = HttpStatusCode.Redirect) =>
            throw new NotSupportedException();
        public void AddHeader(string key, string value) => throw new NotSupportedException();
    }

    /// <summary>The pin's handler, the construction <c>Initialise</c> uses.</summary>
    sealed class Harness(EstateModule module, string token)
        : EstateSimpleRequestHandler(module, token)
    {
        public (int Status, string Reply, bool KeepAlive) Post(string method, byte[] body)
        {
            FakeResponse response = new();
            ProcessRequest(new FakeRequest(method, body), response);
            return (
                response.StatusCode,
                response.RawBuffer is { } bytes ? Encoding.UTF8.GetString(bytes) : "",
                response.KeepAlive
            );
        }
    }

    public static void Run(string directory, string revision, bool generate)
    {
        EstateModule module = new();
        const string token = "secret";
        const string covenant = "11111111-1111-4111-8111-111111111111";
        const string from = "22222222-2222-4222-8222-222222222222";
        const string prey = "33333333-3333-4333-8333-333333333333";
        // The value a list field's `ToString()` carries: measured here, not
        // restated, so a spelling change at the pin moves the fixture.
        string listSpelling = typeof(List<string>).ToString();

        List<object> cases = [];
        void Add(string name, string method, string body, string configured = token)
        {
            Harness harness = new(module, configured);
            var (status, reply, keepAlive) = harness.Post(method, Encoding.UTF8.GetBytes(body));
            cases.Add(new { name, method, body, token = configured, status, keep_alive = keepAlive, reply });
        }

        // The raw-byte form: the wire bytes go to the pin's real reader as
        // they are, and the recorded row carries them as hex because a JSON
        // string cannot hold an invalid byte. `body` keeps the decoded text.
        void AddRaw(string name, string method, byte[] body, string configured = token)
        {
            Harness harness = new(module, configured);
            var (status, reply, keepAlive) = harness.Post(method, body);
            cases.Add(new
            {
                name,
                method,
                body = Encoding.UTF8.GetString(body),
                body_hex = Convert.ToHexString(body).ToLowerInvariant(),
                token = configured,
                status,
                keep_alive = keepAlive,
                reply,
            });
        }

        byte[] WithBadByte(string head, byte bad, string tail) =>
            [.. Encoding.ASCII.GetBytes(head), bad, .. Encoding.ASCII.GetBytes(tail)];

        // The five methods the estate's other regions post (the connector's
        // forms), each answering over the empty scene list.
        Add("update_covenant happy", "POST",
            $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=120");
        Add("update_estate happy", "POST",
            $"METHOD=update_estate&TOKEN={token}&EstateID=120");
        Add("estate_message happy", "POST",
            $"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Resident&Message=the+estate+meeting&EstateID=120");
        Add("teleport_home_one_user happy", "POST",
            $"METHOD=teleport_home_one_user&TOKEN={token}&PreyID={prey}&EstateID=120");
        Add("teleport_home_all_users happy", "POST",
            $"METHOD=teleport_home_all_users&TOKEN={token}&EstateID=120");

        // The token gate: missing fields, a stranger, and the empty configured
        // token matching the empty field and nothing else.
        Add("missing token field", "POST", "METHOD=update_estate&EstateID=120");
        Add("missing method field", "POST", "TOKEN=secret&EstateID=120");
        Add("empty body", "POST", "");
        Add("whitespace body", "POST", "   \r\n ");
        Add("stranger token", "POST", "METHOD=update_estate&TOKEN=wrong&EstateID=120");
        Add("empty configured token, empty field", "POST",
            "METHOD=update_estate&TOKEN=&EstateID=120", "");
        Add("empty configured token, filled field", "POST",
            $"METHOD=update_estate&TOKEN={token}&EstateID=120", "");
        Add("list token field", "POST",
            "METHOD=update_estate&TOKEN[]=a&TOKEN[]=b&EstateID=120");
        Add("list-spelling configured token", "POST",
            "METHOD=update_estate&TOKEN[]=a&TOKEN[]=b&EstateID=120", listSpelling);

        // The dispatch: an unknown method, a list-valued method name and a
        // differently-cased one all fall out of the switch.
        Add("unknown method", "POST", "METHOD=teleport_home&TOKEN=secret&EstateID=120");
        Add("list method field", "POST", "METHOD[]=update_estate&TOKEN=secret&EstateID=120");
        Add("cased method", "POST", "METHOD=Update_Estate&TOKEN=secret&EstateID=120");

        // update_covenant's fields: the two keys, then UUID.TryParse, then
        // Int32.TryParse — empty, float, padded, signed and overflowed
        // integers included.
        Add("covenant missing CovenantID", "POST", "METHOD=update_covenant&TOKEN=secret&EstateID=120");
        Add("covenant missing EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}");
        Add("covenant bad CovenantID", "POST", "METHOD=update_covenant&TOKEN=secret&CovenantID=not-a-uuid&EstateID=120");
        Add("covenant undashed CovenantID", "POST",
            "METHOD=update_covenant&TOKEN=secret&CovenantID=11111111111141118111111111111111&EstateID=120");
        Add("covenant empty EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=");
        Add("covenant float EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=5.0");
        Add("covenant padded EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=%205%20");
        Add("covenant signed EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=%2B7");
        Add("covenant negative EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=-1");
        Add("covenant overflowed EstateID", "POST", $"METHOD=update_covenant&TOKEN={token}&CovenantID={covenant}&EstateID=2147483648");

        // update_estate's field.
        Add("estate missing EstateID", "POST", "METHOD=update_estate&TOKEN=secret");
        Add("estate nonnumeric EstateID", "POST", "METHOD=update_estate&TOKEN=secret&EstateID=abc");
        Add("estate negative EstateID", "POST", "METHOD=update_estate&TOKEN=secret&EstateID=-1");

        // estate_message's four keys and the two parses.
        Add("message missing FromID", "POST", "METHOD=estate_message&TOKEN=secret&FromName=Bob&Message=hi&EstateID=120");
        Add("message missing FromName", "POST", $"METHOD=estate_message&TOKEN={token}&FromID={from}&Message=hi&EstateID=120");
        Add("message missing Message", "POST", $"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Bob&EstateID=120");
        Add("message missing EstateID", "POST", $"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Bob&Message=hi");
        Add("message bad FromID", "POST", "METHOD=estate_message&TOKEN=secret&FromID=not-a-uuid&FromName=Bob&Message=hi&EstateID=120");
        Add("message empty FromID", "POST", "METHOD=estate_message&TOKEN=secret&FromID=&FromName=Bob&Message=hi&EstateID=120");
        Add("message encoded Message", "POST", $"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Bob&Message=hello%20world&EstateID=120");
        Add("message empty Message", "POST", $"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Bob&Message=&EstateID=120");

        // The two teleports' fields.
        Add("one_user missing PreyID", "POST", "METHOD=teleport_home_one_user&TOKEN=secret&EstateID=120");
        Add("one_user bad PreyID", "POST", "METHOD=teleport_home_one_user&TOKEN=secret&PreyID=not-a-uuid&EstateID=120");
        Add("one_user missing EstateID", "POST", $"METHOD=teleport_home_one_user&TOKEN={token}&PreyID={prey}");
        Add("all_users missing EstateID", "POST", "METHOD=teleport_home_all_users&TOKEN=secret");
        Add("all_users nonnumeric EstateID", "POST", "METHOD=teleport_home_all_users&TOKEN=secret&EstateID=abc");

        // The reader: the StreamReader drops one leading byte-order mark and
        // trims nothing itself (the handler trims), and decodes invalid UTF-8
        // with replacement — into the text fields harmlessly, into a parsed
        // field as a refusal. The two lossy rows send the raw byte 0xFF
        // itself, which a JSON string cannot carry: `body_hex` records the
        // wire bytes and `body` the decoded text, and the Rust side feeds the
        // wire bytes over the real transport, so the recorded replies measure
        // what the pin's own reader does with an invalid byte and a port that
        // answered otherwise would not match.
        Add("bom prefix", "POST", $"\uFEFFMETHOD=update_estate&TOKEN={token}&EstateID=120\r\n");
        Add("trailing CRLF", "POST", $"METHOD=update_estate&TOKEN={token}&EstateID=120\r\n");
        AddRaw("bad byte in Message", "POST",
            WithBadByte($"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Bob&Message=the", 0xff, "meeting&EstateID=120"));
        AddRaw("bad byte in EstateID", "POST",
            WithBadByte($"METHOD=update_estate&TOKEN={token}&EstateID=12", 0xff, "0"));
        // The decode-expansion row: six thousand invalid bytes keep the wire
        // (6,113 bytes, as the recorded body_hex counts) inside the 16,384
        // bound while the replacement characters push the decoded text
        // (18,113 bytes) past it, so the pin's uncapped parse answers the
        // message True and a port that charges the parser the wire bound
        // answers False where the pin answers True.
        byte[] badRun = new byte[6_000];
        Array.Fill(badRun, (byte)0xff);
        AddRaw("bad bytes decoding past the wire bound", "POST",
            [.. Encoding.ASCII.GetBytes($"METHOD=estate_message&TOKEN={token}&FromID={from}&FromName=Bob&Message="), .. badRun, .. Encoding.ASCII.GetBytes("&EstateID=120")]);

        // The non-POST answer: the 404 before any body is read, the
        // connection closed the way line 59 closes it.
        Add("GET answer", "GET", $"METHOD=update_estate&TOKEN={token}&EstateID=120");

        var result = new { revision, cases };
        string json = JsonSerializer.Serialize(result, new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" }) + "\n";
        string path = Path.Combine(directory, "cases.json");
        if (generate) { Directory.CreateDirectory(directory); File.WriteAllText(path, json); }
        else if (File.ReadAllText(path) != json) throw new InvalidOperationException("estate handler fixture differs");
    }
}