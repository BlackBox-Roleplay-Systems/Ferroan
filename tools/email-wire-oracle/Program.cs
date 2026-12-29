// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The SMTP wire the pin's send path produces (Q370b).
//
// `EmailModule.SendEmail` (`EmailModule.cs` 376) builds a `MimeMessage` and
// hands it to a MailKit `SmtpClient` (468-506 at Pin10). Everything on the wire
// after that is MailKit's and MimeKit's, so this tool does not reference the
// pin: it transcribes those lines and lets MailKit 4.18.2 — the version
// `OpenSim.Region.CoreModules.csproj` 37-38 references at the same pin —
// produce the bytes. The transcription is the
// only part that could be wrong, and it is quoted with the pin's numbers below;
// the encoding it is measured against comes from the two packages in the
// `.csproj`, at the versions the pin resolves. MailKit is MIT and stays under
// its original licence upstream; nothing of it is copied into this repository.
//
// The receiver is a plain `TcpListener` on 127.0.0.1 bound to an ephemeral port
// inside this process. Nothing here reaches a real mail server, and every
// address is under `example.com` or `lsl.opensim.local`.
//
// Five values in the recording are replaced by a marker rather than kept in any
// form, and each is a value this process cannot reproduce or must not print.
// Four of them are a property of the moment and the machine that wrote it: the
// two headers MimeKit stamps at send time — `Date` with the current instant and
// the host's own zone, and the generated `Message-Id`, whose value, length and
// trailing host name are all of the moment — the `SIZE` byte count `MAIL FROM`
// reports, which counts those two bytes, and the `EHLO` argument, which MailKit
// fills with the machine's own host name because the pin never sets `LocalDomain`.
// The fifth is the `AUTH` token, which carries the password. `verify` compares
// the whole document, so a value that is not reproducible would fail it on
// another day or on another runner.
//
// Usage: EmailWireOracle <generate|verify> <fixtures> --revision <sha>

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using MailKit.Net.Smtp;
using MailKit.Security;
using MimeKit;

namespace Ferroan.EmailWireOracle;

internal static class Program
{
    /// <summary>The object and owner every case sends for; fixed so the recorded
    /// bytes carry no runtime state.</summary>
    private const string ObjectID = "6f1c2b3a-4d5e-4f60-8192-a3b4c5d6e7f8";
    private const string OwnerID = "0a1b2c3d-4e5f-4061-8293-a4b5c6d7e8f9";

    private static async Task<int> Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: EmailWireOracle <generate|verify> <fixtures> --revision <sha>");
            return 2;
        }
        var action = args[0];
        var folder = args[1];
        var revision = "";
        for (var i = 2; i + 1 < args.Length; i += 2)
        {
            if (args[i] == "--revision")
                revision = args[i + 1];
        }
        if (revision.Length == 0)
        {
            Console.Error.WriteLine("email-wire: --revision names no pin");
            return 2;
        }

        var observed = new List<object>();
        foreach (var record in Cases())
        {
            var observation = await RecordAsync(record).ConfigureAwait(false);
            // The configured password must not reach the recording. MailKit puts
            // it on the wire inside the AUTH token, or, in the LOGIN flow, as the
            // base64 response to the second challenge, so the token and that
            // response are replaced by a marker here and only the username — not
            // a secret — is kept. The check refuses the recording anyway when
            // either the plain text or its base64 survives.
            var serialised = JsonSerializer.Serialize(observation);
            if (record.Password is { Length: > 0 } secret
                && (serialised.Contains(secret, StringComparison.Ordinal)
                    || serialised.Contains(
                        Convert.ToBase64String(Encoding.UTF8.GetBytes(secret)),
                        StringComparison.Ordinal)))
            {
                Console.Error.WriteLine($"email-wire: case {record.Id} recorded the configured password");
                return 1;
            }
            observed.Add(observation);
        }

        var document = new Dictionary<string, object>
        {
            ["revision"] = revision,
            ["mailkit"] = VersionOf(typeof(SmtpClient)),
            ["mimekit"] = VersionOf(typeof(MimeMessage)),
            ["cases"] = observed,
        };
        var json = JsonSerializer.Serialize(document, new JsonSerializerOptions
        {
            WriteIndented = true,
            Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        }) + "\n";

        Directory.CreateDirectory(folder);
        var path = Path.Combine(folder, "observations.json");
        if (action == "generate")
        {
            await File.WriteAllTextAsync(path, json).ConfigureAwait(false);
            Console.WriteLine($"email-wire: wrote {observed.Count} cases to {path}");
            return 0;
        }

        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"email-wire: {path} does not exist; run generate");
            return 1;
        }
        var recorded = await File.ReadAllTextAsync(path).ConfigureAwait(false);
        if (recorded == json)
        {
            Console.WriteLine($"email-wire: {observed.Count} cases match the recording");
            return 0;
        }
        Console.Error.WriteLine("email-wire: the recording differs from a fresh run");
        var before = JsonDocument.Parse(recorded).RootElement;
        var after = JsonDocument.Parse(json).RootElement;
        foreach (var field in new[] { "revision", "mailkit", "mimekit" })
        {
            if (before.GetProperty(field).ToString() != after.GetProperty(field).ToString())
                Console.Error.WriteLine(
                    $"email-wire:   {field} is {before.GetProperty(field)} recorded, {after.GetProperty(field)} now");
        }
        var wanted = before.GetProperty("cases").EnumerateArray().ToArray();
        var got = after.GetProperty("cases").EnumerateArray().ToArray();
        for (var i = 0; i < Math.Max(wanted.Length, got.Length); i++)
        {
            if (i >= wanted.Length)
            {
                Console.Error.WriteLine($"email-wire:   case {got[i].GetProperty("id")} is new");
                continue;
            }
            if (i >= got.Length)
            {
                Console.Error.WriteLine($"email-wire:   case {wanted[i].GetProperty("id")} is gone");
                continue;
            }
            if (wanted[i].GetRawText() != got[i].GetRawText())
            {
                Console.Error.WriteLine($"email-wire:   case {wanted[i].GetProperty("id")} differs");
                foreach (var field in wanted[i].EnumerateObject()
                             .Where(property => property.Name != "id")
                             .Select(property => property.Name)
                             .Where(name => wanted[i].GetProperty(name).GetRawText()
                                            != got[i].GetProperty(name).GetRawText()))
                    Console.Error.WriteLine($"email-wire:     {field}");
            }
        }
        return 1;
    }

    private static string VersionOf(Type type) =>
        type.Assembly.GetName().Version?.ToString() ?? "unknown";

    /// <summary>One recorded send. The fields are the ones `SendEmail` reads,
    /// plus the one thing the host answers with, so a case names the pin's
    /// inputs and the receiver's advertisement and nothing else.</summary>
    private sealed record Case(
        string Id,
        string Subject,
        string Body,
        string Address,
        string Name,
        string Region,
        string Position,
        MailboxAddress From,
        string HostName,
        string Login,
        string Password,
        SecureSocketOptions Options,
        string AdvertiseAuth = null);

    private static List<Case> Cases() =>
    [
        new(
            "plain-ascii",
            "hello",
            "a line\nanother\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "from-set",
            "hello",
            "a line\nanother\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            new MailboxAddress("Grid Operator", "operator@example.com"),
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "no-hostname",
            "hello",
            "a line\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            string.Empty,
            null,
            null,
            SecureSocketOptions.None),
        new(
            "auth",
            "hello",
            "a line\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            "mailer@example.com",
            "hunter2-not-a-real-password",
            SecureSocketOptions.None,
            "AUTH PLAIN LOGIN"),
        // The host below advertises only `AUTH LOGIN`, which is the case that
        // decides the mechanism the pin's MailKit negotiates when PLAIN is not
        // on offer. MailKit ranks the advertised mechanisms by its own security
        // order and PLAIN ranks above LOGIN, so `auth` above gets the `AUTH
        // PLAIN` token whatever order the host listed them in; with only LOGIN
        // on offer, the same `Authenticate(login, password)` at
        // `EmailModule.cs` 501-502 runs the LOGIN challenge flow, and the
        // receiver answers the bare command with the two 334s the mechanism
        // expects.
        new(
            "auth-login-only",
            "hello",
            "a line\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            "mailer@example.com",
            "hunter2-not-a-real-password",
            SecureSocketOptions.None,
            "AUTH LOGIN"),
        new(
            "subject-injection",
            "real\r\nX-Injected: yes\r\n",
            "a line\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "address-injection",
            "hello",
            "a line\n",
            "recipient@example.com\r\nX-Second: yes",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "body-dot",
            "hello",
            "first\n.dotted\n..doubled\nlast\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "non-ascii",
            "héllo 世界",
            "café\n",
            "recipient@example.com",
            "Prím Nâme",
            "Ferroan Test Région",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "long-subject",
            new string('s', 120),
            "a line\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "auto-tls-plain-server",
            "hello",
            "a line\n",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.Auto),
        // The two bodies below end without a line feed, which is the case that
        // decides whether the message's own last line ending is the terminator's
        // leading `<CRLF>` or something MimeKit wrote. A script's `llEmail` body
        // need not end with a line feed, so both answers are observable.
        new(
            "body-no-trailing-feed",
            "hello",
            "a line\nlast",
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
        new(
            "body-empty",
            "hello",
            string.Empty,
            "recipient@example.com",
            "Prim Name",
            "Ferroan Test Region",
            "128, 64, 100",
            null,
            "lsl.opensim.local",
            null,
            null,
            SecureSocketOptions.None),
    ];

    /// <summary>Run one case against a fresh local receiver and record what the
    /// receiver saw.</summary>
    private static async Task<Dictionary<string, object>> RecordAsync(Case record)
    {
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var port = ((IPEndPoint)listener.LocalEndpoint).Port;
        using var cancelled = new CancellationTokenSource();
        var serve = ServeOneAsync(listener, record.AdvertiseAuth, cancelled.Token);

        var observation = new Dictionary<string, object> { ["id"] = record.Id };
        observation["message"] = new Dictionary<string, object>
        {
            ["object_id"] = ObjectID,
            ["owner_id"] = OwnerID,
            ["address"] = record.Address,
            ["subject"] = record.Subject,
            ["body"] = record.Body,
            ["name"] = record.Name,
            ["region"] = record.Region,
            ["position"] = record.Position,
        };
        observation["settings"] = new Dictionary<string, object>
        {
            ["from"] = record.From?.ToString(),
            ["from_address"] = record.From?.Address,
            ["host_name"] = record.HostName,
            ["login"] = record.Login,
            ["tls"] = record.Options != SecureSocketOptions.None,
        };

        var failure = (string)null;
        try
        {
            // `EmailModule.cs` 412, transcribed: an address the strict parser
            // refuses returns before anything is built or sent.
            if (!MailboxAddress.TryParse(record.Address, out MailboxAddress mailTo))
                throw new FormatException("MailboxAddress.TryParse refused the address");

            // `EmailModule.cs` 468-489, transcribed. `SMTP_MAIL_FROM` is the
            // parsed `SMTP_SERVER_FROM` (168) and is null when that key is absent
            // or empty, which is the 476-480 branch.
            var mmsg = new MimeMessage();
            if (record.From != null)
            {
                mmsg.From.Add(record.From);
                mmsg.Subject = "(OSObj" + ObjectID + ") " + record.Subject;
            }
            else
            {
                mmsg.From.Add(MailboxAddress.Parse(ObjectID + "@" + record.HostName));
                mmsg.Subject = record.Subject;
            }

            mmsg.To.Add(mailTo);
            mmsg.Headers["X-Owner-ID"] = OwnerID;
            mmsg.Headers["X-Task-ID"] = ObjectID;
            mmsg.Body = new TextPart("plain")
            {
                Text = "Object-Name: " + record.Name +
                       "\nRegion: " + record.Region + "\nLocal-Position: " +
                       record.Position + "\n\n" + record.Body,
            };

            // `EmailModule.cs` 491-506, transcribed. The pin's 493-499 picks
            // `StartTls` when `SMTP_SERVER_TLS` and MailKit's default, `Auto`,
            // otherwise. The plain cases below pass `None`, which against a
            // server that does not advertise STARTTLS puts the same bytes on the
            // wire as `Auto`; `auto-tls-plain-server` is the case that witnesses
            // `Auto`. The certificate callback at 495 is not exercised here
            // because the receiver holds no certificate, and
            // `docs/found/Q370b.md` names it.
            using (var client = new SmtpClient())
            {
                client.Connect("127.0.0.1", port, record.Options);
                if (!string.IsNullOrEmpty(record.Login) && !string.IsNullOrEmpty(record.Password))
                    client.Authenticate(record.Login, record.Password);
                client.Send(mmsg);
                client.Disconnect(true);
            }
            failure = null;
        }
        catch (Exception error)
        {
            // The pin's own catch (511-514) logs `e.Message` and sends nothing,
            // so the message text is the observation. A refusal at 412 never
            // connected, so the receiver is released rather than left waiting.
            failure = error.Message;
            cancelled.Cancel();
        }

        var capture = await serve.ConfigureAwait(false);
        listener.Stop();

        // The two stamped headers keep their names and lose their values, which
        // become the markers `Normalise` puts in `data`. No shape of either is
        // kept instead: a date's weekday, month and zone sign belong to the day
        // and the host, and a generated `Message-Id`'s value, length and trailing
        // host name belong to the moment and the machine, so a mask that kept any
        // of them would not reproduce. The markers are the portable witness that
        // both headers are there, and [docs/found/Q370b.md] records what each
        // side writes in their place.
        var headers = new List<string[]>();
        foreach (var header in capture?.Headers ?? new List<string[]>())
        {
            if (header[0] is "Date" or "Message-Id")
                headers.Add(new[] { header[0], header[0] == "Date" ? "<date>" : "<message-id>" });
            else
                headers.Add(header.ToArray());
        }

        observation["failure"] = failure;
        observation["commands"] = (capture?.Commands ?? new List<string>()).ToArray();
        observation["data"] = Convert.ToBase64String(
            capture is null ? Array.Empty<byte>() : Normalise(capture.Data[0]));
        observation["sections"] = capture?.Data.Count ?? 0;
        observation["headers"] = headers.ToArray();
        observation["envelope_from"] = capture?.EnvelopeFrom;
        observation["envelope_to"] = (capture?.EnvelopeTo ?? new List<string>()).ToArray();
        observation["replies"] = (capture?.Replies ?? new List<string>()).ToArray();
        return observation;
    }

    /// <summary>Replace the two volatile header values with markers, so a fresh
    /// run reproduces the recording byte for byte.</summary>
    private static byte[] Normalise(byte[] data)
    {
        var text = Encoding.UTF8.GetString(data);
        text = Regex.Replace(text, "(?m)^Date:[^\r\n]*", "Date: <date>");
        text = Regex.Replace(text, "(?m)^Message-Id:[^\r\n]*", "Message-Id: <message-id>");
        return Encoding.UTF8.GetBytes(text);
    }

    /// <summary>What the receiver saw on one connection.</summary>
    private sealed class Capture
    {
        public List<string> Commands { get; } = [];
        public List<string> Replies { get; } = [];
        public List<byte[]> Data { get; } = [];
        public List<string[]> Headers { get; } = [];
        public List<string> EnvelopeTo { get; } = [];
        public string EnvelopeFrom;
    }

    /// <summary>The small receiver: one connection, a canned SMTP dialogue, and
    /// every byte the client sent kept in order. `null` when the case never
    /// connected, which is the observation for an address the parser refuses.</summary>
    private static async Task<Capture> ServeOneAsync(
        TcpListener listener,
        string advertiseAuth,
        CancellationToken cancelled)
    {
        TcpClient connection;
        try
        {
            connection = await listener.AcceptTcpClientAsync(cancelled).ConfigureAwait(false);
        }
        catch (Exception)
        {
            return null;
        }
        using var owned = connection;
        using var stream = owned.GetStream();
        var capture = new Capture();

        async Task WriteLineAsync(string line)
        {
            var bytes = Encoding.ASCII.GetBytes(line + "\r\n");
            await stream.WriteAsync(bytes).ConfigureAwait(false);
            await stream.FlushAsync().ConfigureAwait(false);
        }

        var buffer = new byte[1];

        async Task<string> ReadLineAsync()
        {
            var line = new MemoryStream();
            while (true)
            {
                var read = await stream.ReadAsync(buffer).ConfigureAwait(false);
                if (read == 0)
                    return null;
                if (buffer[0] == (byte)'\n')
                    break;
                if (buffer[0] != (byte)'\r')
                    line.WriteByte(buffer[0]);
            }
            return Encoding.UTF8.GetString(line.ToArray());
        }

        await WriteLineAsync("220 ferroan-retest ESMTP");
        capture.Replies.Add("220");
        while (true)
        {
            var text = await ReadLineAsync().ConfigureAwait(false);
            if (text is null)
                break;
            var keyword = text.Split(' ', '\t')[0].ToUpperInvariant();
            capture.Commands.Add(text);
            // MailKit sends the machine's own host name as the EHLO argument and
            // the pin never sets `LocalDomain`, so the value is not portable
            // across the machines this recording is verified on. The command is
            // kept and its argument marked; Ferroan sends the configured host
            // name there, and `docs/found/Q370b.md` records the difference.
            if (keyword is "EHLO" or "HELO")
                capture.Commands[^1] = keyword + " <local-domain>";
            switch (keyword)
            {
                case "EHLO":
                case "HELO":
                    await WriteLineAsync("250-ferroan-retest");
                    if (advertiseAuth is { Length: > 0 })
                        await WriteLineAsync("250-" + advertiseAuth);
                    await WriteLineAsync("250 SIZE 10485760");
                    capture.Replies.Add("250");
                    break;
                case "AUTH":
                    var parts = text.Split(' ', '\t', StringSplitOptions.RemoveEmptyEntries);
                    if (parts.Length == 2 && parts[1].Equals("LOGIN", StringComparison.OrdinalIgnoreCase))
                    {
                        // The LOGIN challenge flow. The bare command is already
                        // recorded as sent above; what follows it are the two
                        // responses `SaslMechanismLogin` answers with, under the
                        // 334s the mechanism expects — the login's, which the
                        // settings above already carry in the clear and which is
                        // not a secret, is kept, and the password's, which
                        // carries the secret, is marked.
                        await WriteLineAsync("334 VXNlciA=");
                        capture.Replies.Add("334");
                        var user = await ReadLineAsync().ConfigureAwait(false);
                        if (user is null)
                            return capture;
                        capture.Commands.Add(user);
                        await WriteLineAsync("334 UGFzc3dvcmQ=");
                        capture.Replies.Add("334");
                        var secret = await ReadLineAsync().ConfigureAwait(false);
                        if (secret is null)
                            return capture;
                        capture.Commands.Add("<password>");
                        await WriteLineAsync("235 2.7.0 Authentication successful");
                        capture.Replies.Add("235");
                        break;
                    }
                    // The token carries the password, so the line is recorded as
                    // its mechanism and nothing else.
                    capture.Commands[^1] = "AUTH " + parts.Skip(1).FirstOrDefault();
                    await WriteLineAsync("235 2.7.0 Authentication successful");
                    capture.Replies.Add("235");
                    break;
                case "MAIL":
                    capture.EnvelopeFrom = Between(text, ':', ' ');
                    // MailKit reports the encoded message's byte count after the
                    // address, and the count includes the two bytes this process
                    // cannot reproduce — the stamped `Date` and the generated
                    // `Message-Id`, whose length varies between runs — so the
                    // number is replaced by the marker `email_wire.rs` writes on
                    // its own side. The parameter's presence is the witness, and
                    // the receiver's `SIZE` advertisement above is what makes it
                    // worth sending.
                    var size = text.IndexOf(" SIZE=", StringComparison.Ordinal);
                    capture.Commands[^1] = size < 0
                        ? text
                        : string.Concat(text.AsSpan(0, size), " SIZE=<size>");
                    await WriteLineAsync("250 Ok");
                    capture.Replies.Add("250");
                    break;
                case "RCPT":
                    capture.EnvelopeTo.Add(Between(text, ':', ' '));
                    await WriteLineAsync("250 Ok");
                    capture.Replies.Add("250");
                    break;
                case "DATA":
                    await WriteLineAsync("354 End data with <CR><LF>.<CR><LF>");
                    capture.Replies.Add("354");
                    capture.Data.Add(await ReadUntilTerminatorAsync(stream).ConfigureAwait(false));
                    ParseHeaders(capture, capture.Data[^1]);
                    await WriteLineAsync("250 Ok: queued as 12345");
                    capture.Replies.Add("250");
                    break;
                case "QUIT":
                    await WriteLineAsync("221 Bye");
                    capture.Replies.Add("221");
                    return capture;
                case "STARTTLS":
                    // The receiver holds no certificate, so it refuses; the case
                    // records what the client does with a refusal.
                    await WriteLineAsync("454 TLS not available due to temporary reason");
                    capture.Replies.Add("454");
                    break;
                default:
                    await WriteLineAsync("250 Ok");
                    capture.Replies.Add("250");
                    break;
            }
        }
        return capture;
    }

    /// <summary>Read to the `<CRLF>.<CRLF>` that ends a DATA section, keeping the
    /// message bytes and dropping the terminator.</summary>
    /// <remarks>The scan looks for the pattern rather than tracking a matched
    /// prefix byte by byte: a message's own line endings are a prefix of the
    /// terminator, and a prefix tracker has to decide which of them belong to the
    /// message. A body line that is only a dot arrives dot-stuffed as `..`, so no
    /// message the client wrote can contain the pattern before its own end.</remarks>
    private static async Task<byte[]> ReadUntilTerminatorAsync(NetworkStream stream)
    {
        const string End = "\r\n.\r\n";
        var data = new MemoryStream();
        var chunk = new byte[1024];
        while (true)
        {
            var read = await stream.ReadAsync(chunk).ConfigureAwait(false);
            if (read == 0)
                break;
            data.Write(chunk, 0, read);
            var bytes = data.ToArray();
            // A match may straddle the last read, so the scan starts one byte
            // short of the terminator's own length before the new chunk.
            var from = Math.Max(0, bytes.Length - read - End.Length + 1);
            for (var i = from; i + End.Length <= bytes.Length; i++)
            {
                if (Encoding.ASCII.GetString(bytes, i, End.Length) != End)
                    continue;
                data.SetLength(i);
                return data.ToArray();
            }
        }
        return data.ToArray();
    }

    private static void ParseHeaders(Capture capture, byte[] data)
    {
        var text = Encoding.UTF8.GetString(data);
        var split = text.IndexOf("\r\n\r\n", StringComparison.Ordinal);
        var head = split < 0 ? text : text[..split];
        foreach (var raw in head.Split("\r\n", StringSplitOptions.None))
        {
            if (raw.Length == 0)
                continue;
            var colon = raw.IndexOf(':');
            if (colon < 0)
            {
                // A folded continuation line: appended to the header before it.
                if (capture.Headers.Count > 0)
                    capture.Headers[^1][1] += " " + raw.TrimStart();
                continue;
            }
            capture.Headers.Add([raw[..colon], raw[(colon + 1)..].TrimStart()]);
        }
    }

    private static string Between(string text, char open, char close)
    {
        var start = text.IndexOf(open);
        if (start < 0)
            return text;
        var end = text.IndexOf(close, start + 1);
        return end < 0 ? text[(start + 1)..] : text[(start + 1)..end];
    }
}