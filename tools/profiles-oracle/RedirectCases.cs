// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// What the pin's own handler does to a redirect, measured rather than read.
//
// `WebUtil` builds two shared `SocketsHttpHandler`s at start-up
// (`WebUtil.cs` 143-273 at Pin10): `SharedSocketsHttpHandlerNoRedir` with
// `AllowAutoRedirect = false` (147) and `SharedSocketsHttpHandler` with
// `AllowAutoRedirect = true` and `MaxAutomaticRedirections = 10` (213-214).
// `PostToService` takes its client from `GetNewGlobalHttpClient(timeout)` (601
// into 278-285), which runs on the second one, so a configured
// `ProfileServiceURL` that answers a 3xx is followed to its `Location`. What the
// source says nothing about is *which* hops that following covers: the ceiling is
// a number in the pin, and the scheme rule belongs to the runtime and not to the
// pin. Q860's review found the gap on the one hop that matters — a secure profile
// endpoint answering a 307 whose `Location` is cleartext, which would carry the
// requester's and the target's ids out of TLS — and this mode measures the rule
// instead of guessing it.
//
// Every case drives `WebUtil.PostToService` (511-514) into
// `WebUtil.ServiceOSDRequest` (584-696), the whole path a profile read takes: the
// pin's own client factory at 601, the request 604-651 builds — a POST,
// `Content-Type: application/json-rpc`, `Connection: close`, the request id 650
// adds — and `EnsureSuccessStatusCode` at 652 inside the `catch` at 659-670 that
// turns the throw into `ErrorResponseMap` (869-877). So what is recorded is the
// map `JsonRpcRequestManager.cs` 90 reads and answers `false` for when it carries
// no `_Result`, which is the empty reply the viewer gets.
//
// The servers are loopback `TcpListener`s this file owns, each answering every
// request it reads and keeping the first: a source that answers a 3xx with a
// `Location`, and a destination that answers 200. The secure ones wrap their
// stream in an `SslStream` over a self-signed certificate built here, and the
// handler is the pin's own after `WebUtil.SetupHTTPClients(true, true, null, 32)`
// — the two certificate flags a grid sets when its profile service holds such a
// certificate (`WebUtil.cs` 143, 160-200), and a `null` proxy so no ambient
// proxy setting can move a hop. `requests_to_source` and `received_by_destination`
// are the two counts the rule turns on: a hop that was refused leaves the first at
// one and the second at nothing, and the destination's own record is what says
// whether the POST reached it.
//
// Sizes from the wire are bounded here as they are in the product: a request head
// past `MaxHead` and a request body past `MaxBody` refuse the connection, a
// recorded body or message past `MaxText` is cut and its true length recorded
// beside it, and a source answers 500 rather than redirecting past `MaxHops`, so a
// client that ignored the ceiling cannot be fed forever. A connection that fails
// before it speaks HTTP is counted and recorded, because "the destination received
// nothing" has to mean refused and not could-not-connect.
//
// The ports are ephemeral, so every recorded text has its `127.0.0.1:<port>`
// cut back to `127.0.0.1:PORT` before it is written and the run is reproducible.

using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Security.Authentication;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;

static class RedirectCases
{
    const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// `JsonRpcRequestManager.cs` 90 and 158: the ten seconds
    /// `GetNewGlobalHttpClient(timeout)` gives the whole call.
    const int Timeout = 10000;

    /// The body every case posts, the (178) read's envelope in the shape
    /// `JsonRpcRequestManager.cs` 78-84 builds.
    const string Envelope =
        """{"jsonrpc":"2.0","id":"1","method":"avatarpicksrequest","params":{}}""";

    /// What a destination answers when a hop is followed: a map with a `_Result`,
    /// which `CanonicalizeResults` (706-743) unpacks into the member
    /// `JsonRpcRequestManager.cs` 99 reads.
    const string Answer = """{"_Result":{"picks":[]}}""";

    /// The bound on a request head this probe reads. The largest head the pin's own
    /// request carries is the one above's envelope plus five short headers.
    const int MaxHead = 16 * 1024;

    /// The bound on a request body. Same reason, and the same figure
    /// `ferroan_services::profiles::wire::MAX_RPC_BODY_BYTES` puts on the other
    /// end of this call.
    const int MaxBody = 1024 * 1024;

    /// The bound on a recorded body or message.
    const int MaxText = 512;

    /// The bound on one source's redirects before it answers 500 instead, so a
    /// client that ignored the ceiling is not fed forever.
    const int MaxHops = 40;

    /// Every `127.0.0.1:<port>` in a recorded text, cut back to one name.
    static readonly Regex Ports = new(@"127\.0\.0\.1:\d+", RegexOptions.Compiled);

    /// A line on stderr naming the case under way. Scratch diagnostics: the
    /// fixture carries the measurements and stdout stays the one JSON object.
    static void Trace(string what)
    {
        Console.Error.WriteLine("redirects: " + what);
    }

    public static int Run()
    {
        // The pin's own start-up call, with the two certificate flags and the null
        // proxy the cases above name. `WebUtil`'s static constructor has already run
        // it once with the strict flags; this replaces both shared handlers.
        WebUtil.SetupHTTPClients(true, true, null, 32);
        SocketsHttpHandler handler = WebUtil.SharedSocketsHttpHandler;
        if (!handler.AllowAutoRedirect || handler.MaxAutomaticRedirections != 10)
            throw new InvalidOperationException(
                "the shared handler is not the one WebUtil.cs 213-214 builds");

        Trace("handler built");
        using X509Certificate2 certificate = SelfSigned();
        Trace("certificate built");
        Console.WriteLine(new JsonObject
        {
            ["pin"] = Pin,
            ["runtime"] = RuntimeInformation.FrameworkDescription,
            ["handler"] = HandlerRow(handler),
            ["hops"] = Hops(certificate),
            ["chains"] = Chains(certificate),
        }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        return 0;
    }

    static JsonObject HandlerRow(SocketsHttpHandler handler) => new()
    {
        ["source"] = "WebUtil.SharedSocketsHttpHandler",
        ["built_by"] = "WebUtil.SetupHTTPClients(true, true, null, 32)",
        ["used_by"] = "WebUtil.GetNewGlobalHttpClient(timeout), WebUtil.cs 278-285, taken at 601",
        ["allow_auto_redirect"] = handler.AllowAutoRedirect,
        ["max_automatic_redirects"] = handler.MaxAutomaticRedirections,
        ["automatic_decompression"] = handler.AutomaticDecompression.ToString(),
        ["connect_timeout_seconds"] = (int)handler.ConnectTimeout.TotalSeconds,
        ["use_cookies"] = handler.UseCookies,
        ["pre_authenticate"] = handler.PreAuthenticate,
        ["use_proxy"] = handler.UseProxy,
        ["max_connections_per_server"] = handler.MaxConnectionsPerServer,
        ["pooled_connection_idle_timeout_seconds"] = (int)handler.PooledConnectionIdleTimeout.TotalSeconds,
        ["pooled_connection_lifetime_seconds"] = (int)handler.PooledConnectionLifetime.TotalSeconds,
        ["verify_certificate_chain"] = false,
        ["verify_certificate_hostname"] = false,
    };

    /// The one-hop cases: a source answering a 3xx and a destination behind it. The
    /// pair of schemes is the whole of the question, and the five rows are the five
    /// pairs a profile endpoint can answer with — the downgrade the review found,
    /// the ordinary hop, the browser hop whose verb the runtime may change, the
    /// upgrade, and the same-scheme hop that says a refusal is about the change and
    /// not about starting secure.
    static JsonArray Hops(X509Certificate2 certificate)
    {
        var rows = new JsonArray();
        rows.Add(Hop("https to http", true, 307, false, certificate));
        rows.Add(Hop("http to http", false, 307, false, certificate));
        rows.Add(Hop("http to http with a 302", false, 302, false, certificate));
        rows.Add(Hop("http to https", false, 307, true, certificate));
        rows.Add(Hop("https to https", true, 307, true, certificate));
        return rows;
    }

    static JsonObject Hop(
        string label,
        bool secure,
        int status,
        bool secureDestination,
        X509Certificate2 certificate)
    {
        using var destination = new Probe(
            secureDestination, certificate, (_, _) => new Reply(200, "OK", null, Answer));
        using var source = new Probe(secure, certificate, (_, number) => number == 1
            ? new Reply(
                status,
                Reason(status),
                $"{Scheme(secureDestination)}://{destination.Host}:{destination.Port}/",
                "")
            // The client has been redirected away from here; anything else asking
            // this source is not this case.
            : new Reply(500, Reason(500), null, ""));

        Trace(label + ": calling");
        JsonObject returned = Call(source);
        int requests = Settle(source);
        Trace($"{label}: source saw {requests}, destination received {destination.Requests}");
        var row = new JsonObject
        {
            ["label"] = label,
            ["source"] = Scheme(secure),
            ["destination"] = Scheme(secureDestination),
            ["status"] = status,
            ["requests_to_source"] = requests,
            ["source_failures"] = source.Failures,
            ["received_by_destination"] = destination.Requests,
            ["destination_failures"] = destination.Failures,
            ["followed"] = destination.Requests > 0,
            ["returned"] = returned,
        };
        if (destination.Requests > 0)
            row["destination_request"] = destination.First;
        return row;
    }

    /// The ceiling: one source redirecting to itself, which is the endless chain
    /// `crates/ferroan-region/src/profiles.rs`'s test builds and the one
    /// `MaxAutomaticRedirections = 10` exists to stop.
    static JsonArray Chains(X509Certificate2 certificate)
    {
        var rows = new JsonArray();
        rows.Add(Chain(false, 307, certificate));
        rows.Add(Chain(true, 307, certificate));
        return rows;
    }

    static JsonObject Chain(bool secure, int status, X509Certificate2 certificate)
    {
        // The label is the scheme pair, so both rows of this array read alike.
        string label = secure ? "https to itself" : "http to itself";
        using var source = new Probe(secure, certificate, (probe, number) => number > MaxHops
            ? new Reply(500, Reason(500), null, "")
            : new Reply(
                status,
                Reason(status),
                $"{Scheme(secure)}://{probe.Host}:{probe.Port}/",
                ""));

        Trace(label + ": calling");
        JsonObject returned = Call(source);
        int requests = Settle(source);
        Trace($"{label}: source saw {requests}");
        return new JsonObject
        {
            ["label"] = label,
            ["source"] = Scheme(secure),
            ["status"] = status,
            ["requests_to_source"] = requests,
            ["source_failures"] = source.Failures,
            ["returned"] = returned,
        };
    }

    /// `WebUtil.PostToService(url, request, 10000, true)`, the call
    /// `JsonRpcRequestManager.cs` 90 makes, with its answer cut back to a name and
    /// its message bounded.
    static JsonObject Call(Probe source)
    {
        OSDMap request = (OSDMap)OSDParser.DeserializeJson(Envelope);
        OSDMap answer = WebUtil.PostToService(Url(source), request, Timeout, true);
        string text = Ports.Replace(OSDParser.SerializeJsonString(answer), "127.0.0.1:PORT");
        JsonObject returned = JsonNode.Parse(text) as JsonObject
            ?? throw new InvalidOperationException("the pin answered something that is not a map");
        Bound(returned, "Message", MaxText);
        Bound(returned, "_RawResult", MaxText);
        return returned;
    }

    /// Cuts a recorded member at `max` and records its true length beside it, so a
    /// runtime message that grows cannot grow the fixture.
    static void Bound(JsonObject row, string member, int max)
    {
        if (row[member] is not JsonValue value)
            return;
        string text = value.GetValue<string>();
        if (text.Length <= max)
            return;
        row[member] = text[..max];
        row[member + "_length"] = text.Length;
    }

    /// Waits for a probe's request count to stop moving, so the recorded count is
    /// the count the run saw and not one whose reply was still in flight when the
    /// client gave up. Eighty polls of twenty-five milliseconds is two seconds, and
    /// four unchanged polls is the count being stable rather than quiet.
    static int Settle(Probe probe)
    {
        int last = -1;
        int stable = 0;
        for (int poll = 0; poll < 80 && stable < 4; poll++)
        {
            int now = probe.Requests;
            stable = now == last ? stable + 1 : 0;
            last = now;
            Thread.Sleep(25);
        }
        return last;
    }

    /// The certificate the secure probes present. Self-signed, because the point is
    /// the hop and not the trust: `SetupHTTPClients`' two flags are what let the
    /// pin's own handler accept it. The key is not disposed — the certificate holds
    /// it, and the process ends with the run.
    static X509Certificate2 SelfSigned()
    {
        var request = new CertificateRequest(
            "CN=ferroan-profile-redirect-probe", RSA.Create(2048), HashAlgorithmName.SHA256,
            RSASignaturePadding.Pkcs1);
        request.CertificateExtensions.Add(new X509KeyUsageExtension(
            X509KeyUsageFlags.DigitalSignature | X509KeyUsageFlags.KeyEncipherment, false));
        // id-kp-serverAuth.
        request.CertificateExtensions.Add(new X509EnhancedKeyUsageExtension(
            [new Oid("1.3.6.1.5.5.7.3.1")], false));
        // A day back, so a host whose clock runs fast still finds it current.
        return request.CreateSelfSigned(
            DateTimeOffset.UtcNow.AddDays(-1), DateTimeOffset.UtcNow.AddDays(365));
    }

    static string Scheme(bool secure) => secure ? "https" : "http";

    static string Url(Probe probe) => $"{Scheme(probe.Secure)}://{probe.Host}:{probe.Port}/";

    static string Reason(int status) => status switch
    {
        200 => "OK",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        500 => "Internal Server Error",
        _ => "Status",
    };

    /// One request read off the wire.
    sealed record Request(string Method, string Path, Dictionary<string, string> Headers, byte[] Body);

    /// What a probe answers one request with.
    sealed record Reply(int Status, string Reason, string Location, string Body);

    /// A loopback endpoint over cleartext or TLS. Every connection is read, answered
    /// with the reply the callback gives for that request number, and closed; the
    /// first request read is kept and every connection that failed before it spoke
    /// HTTP is counted, because a destination that received nothing has to be told
    /// apart from one that could not be reached.
    sealed class Probe : IDisposable
    {
        private readonly TcpListener listener;
        private readonly X509Certificate2 certificate;
        private readonly Func<Probe, int, Reply> reply;
        private readonly CancellationTokenSource stopping = new();
        private readonly List<Task> serving = new();
        private readonly object gate = new();
        private int requests;
        private int failures;
        private JsonObject first;

        public Probe(bool secure, X509Certificate2 certificate, Func<Probe, int, Reply> reply)
        {
            Secure = secure;
            this.certificate = secure ? certificate : null;
            this.reply = reply;
            listener = new TcpListener(IPAddress.Loopback, 0);
            listener.Start();
            Port = ((IPEndPoint)listener.LocalEndpoint).Port;
            serving.Add(Task.Run(ServeAsync));
        }

        public bool Secure { get; }

        public int Port { get; }

        public string Host => "127.0.0.1";

        public int Requests
        {
            get
            {
                lock (gate)
                {
                    return requests;
                }
            }
        }

        public int Failures
        {
            get
            {
                lock (gate)
                {
                    return failures;
                }
            }
        }

        public JsonObject First
        {
            get
            {
                lock (gate)
                {
                    return first;
                }
            }
        }

        private async Task ServeAsync()
        {
            while (!stopping.IsCancellationRequested)
            {
                TcpClient client;
                try
                {
                    client = await listener.AcceptTcpClientAsync(stopping.Token);
                }
                catch (OperationCanceledException)
                {
                    return;
                }
                catch (SocketException)
                {
                    return;
                }
                catch (ObjectDisposedException)
                {
                    return;
                }
                lock (gate)
                {
                    serving.Add(Task.Run(() => HandleAsync(client)));
                }
            }
        }

        private async Task HandleAsync(TcpClient client)
        {
            using (client)
            {
                try
                {
                    Stream stream = client.GetStream();
                    if (certificate is null)
                    {
                        await ServeAsync(stream, stopping.Token);
                        return;
                    }
                    using var secure = new SslStream(stream, leaveInnerStreamOpen: false);
                    await secure.AuthenticateAsServerAsync(
                        certificate, false, SslProtocols.Tls12 | SslProtocols.Tls13, false);
                    await ServeAsync(secure, stopping.Token);
                }
                catch (Exception)
                {
                    // A connection the client dropped, one that never spoke HTTP, or
                    // a handshake the runtime refused. Counted, not swallowed: the
                    // cases read `received_by_destination` beside it.
                    lock (gate)
                    {
                        failures++;
                    }
                }
            }
        }

        private async Task ServeAsync(Stream stream, CancellationToken cancel)
        {
            Request request = await ReadAsync(stream, cancel);
            int number;
            lock (gate)
            {
                requests++;
                number = requests;
                first ??= Describe(request);
            }
            await WriteAsync(stream, reply(this, number), cancel);
        }

        /// <summary>
        /// One request off the wire. The bytes a head read took past the blank line
        /// are the body's first ones — a client that writes the head and the body in
        /// one segment puts both on the wire together — so they are kept and the
        /// rest is read from the stream, and a reader that waited for the whole
        /// `Content-Length` off the stream alone waits for bytes that have already
        /// arrived and the call times out.
        /// </summary>
        private static async Task<Request> ReadAsync(Stream stream, CancellationToken cancel)
        {
            using var headStream = new MemoryStream();
            var scratch = new byte[4096];
            int split = -1;
            int total = 0;
            while (split < 0)
            {
                int read = await stream.ReadAsync(scratch, cancel);
                if (read <= 0)
                    throw new EndOfStreamException("the request ended before its head did");
                total += read;
                if (total > MaxHead)
                    throw new InvalidDataException($"the request head is past {MaxHead} bytes");
                headStream.Write(scratch, 0, read);
                split = EndOfHead(headStream.GetBuffer(), total);
            }

            byte[] buffer = headStream.GetBuffer();
            string text = Encoding.ASCII.GetString(buffer, 0, split);
            string[] lines = text.Split("\r\n");
            string[] start = lines[0].Split(' ');
            if (start.Length < 2)
                throw new InvalidDataException("the request line is not a method and a path");
            var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            for (int index = 1; index < lines.Length; index++)
            {
                int colon = lines[index].IndexOf(':');
                if (colon > 0)
                    headers[lines[index][..colon].Trim()] = lines[index][(colon + 1)..].Trim();
            }

            int length = headers.TryGetValue("Content-Length", out string value)
                && int.TryParse(value, out int parsed) && parsed > 0
                ? parsed
                : 0;
            if (length > MaxBody)
                throw new InvalidDataException($"the request body is past {MaxBody} bytes");
            byte[] body = new byte[length];
            int taken = 0;
            int held = total - split - 4;
            if (held > 0)
            {
                taken = Math.Min(held, length);
                Array.Copy(buffer, split + 4, body, 0, taken);
            }
            while (taken < length)
            {
                int read = await stream.ReadAsync(body.AsMemory(taken), cancel);
                if (read <= 0)
                    break;
                taken += read;
            }
            return new Request(start[0], start[1], headers, taken == length ? body : body[..taken]);
        }

        private static int EndOfHead(byte[] buffer, int length)
        {
            for (int index = 0; index + 3 < length; index++)
            {
                if (buffer[index] == (byte)'\r' && buffer[index + 1] == (byte)'\n'
                    && buffer[index + 2] == (byte)'\r' && buffer[index + 3] == (byte)'\n')
                {
                    return index;
                }
            }
            return -1;
        }

        private static JsonObject Describe(Request request)
        {
            request.Headers.TryGetValue("Content-Type", out string contentType);
            request.Headers.TryGetValue("Connection", out string connection);
            return new JsonObject
            {
                ["method"] = request.Method,
                ["path"] = request.Path,
                ["content_type"] = contentType ?? "",
                ["connection"] = connection ?? "",
                ["body"] = Cut(Encoding.UTF8.GetString(request.Body)),
                ["body_length"] = request.Body.Length,
            };
        }

        private static string Cut(string text) =>
            text.Length <= MaxText ? text : text[..MaxText];

        private static async Task WriteAsync(Stream stream, Reply answer, CancellationToken cancel)
        {
            byte[] body = Encoding.UTF8.GetBytes(answer.Body);
            var head = new StringBuilder();
            head.Append("HTTP/1.1 ").Append(answer.Status).Append(' ').Append(answer.Reason)
                .Append("\r\n");
            head.Append("Content-Type: application/json\r\n");
            head.Append("Content-Length: ").Append(body.Length).Append("\r\n");
            if (answer.Location is not null)
                head.Append("Location: ").Append(answer.Location).Append("\r\n");
            head.Append("Connection: close\r\n\r\n");
            await stream.WriteAsync(Encoding.ASCII.GetBytes(head.ToString()), cancel);
            await stream.WriteAsync(body, cancel);
            await stream.FlushAsync(cancel);
        }

        public void Dispose()
        {
            stopping.Cancel();
            listener.Stop();
            Task[] pending;
            lock (gate)
            {
                pending = serving.ToArray();
            }
            try
            {
                Task.WaitAll(pending, 5000);
            }
            catch (AggregateException)
            {
                // A connection the cancellation caught mid-read.
            }
            stopping.Dispose();
        }
    }
}