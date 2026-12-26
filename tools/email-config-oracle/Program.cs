// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The region's [SMTP] configuration verdicts (P4.F3.6b, Q370b), recorded from
// the pinned EmailModule at Pin10 7dbaf74dd6:
//   Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs
//     Initialise (113-214), the field initials (59-103), AddRegion (216-232)
//     and Name (246-249)
//   Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs
//
// Every case runs the pin's own `EmailModule.Initialise` over one ini document
// and records the fields it leaves behind, read reflectively. Nothing here is a
// transcription of the module: the class is referenced from the reference
// checkout and executed, so its gate order, its defaults, its Nini reads and
// its catch-all are the pin's. `OSHHTPHost`'s resolution is the pin's too
// (`OpenSim.Framework/GridInfo.cs` 179-352), which is why the unresolvable and
// empty host-name cases disable the module rather than merely log.
//
// Three things the recording keeps out of the fixture on purpose. The password
// is recorded only as "set or not", and the run fails if any captured log line
// carries the configured value, so a fixture can never hold a credential and a
// leaked one is a failure rather than a line of evidence. The module's clock is
// `Util.GetTimeStamp()` (a monotonic stopwatch seconds), so `m_SMTPLastTime`
// and the four expiry stamps are recorded only as the offsets Initialise leaves
// between them, rounded to six decimals. And `m_SMTP_SslPolicyErrorsMask` is a
// **static** field (100), so it is reset to a sentinel before every case: a
// case that reaches the certificate block (177-182) records the mask it
// computed, and a case that returns before it records `null`, which is the
// pin's own answer for "this module never set one". Without the reset a case
// would report the previous case's mask, and the recording would depend on the
// order of the folder.
//
// Only the module's own diagnostics are kept: `Error` and `Warning` lines. The
// framework's one-shot `[UTIL]` clock line lands in whichever case first reads
// the clock, which is an artifact of the order and not of the module.
//
// The recording is canonical: cases are the sorted file names under `cases/`,
// and the log lines are in the order the module wrote them.

using System.Globalization;
using System.Net.Security;
using System.Reflection;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using Nini.Config;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.Scripting.EmailModules;

namespace Ferroan.EmailConfigOracle;

static class Program
{
    /// One ini document per case, read from `cases/` in sorted order.
    const string CaseFolder = "cases";

    /// The sentinel the static certificate mask is reset to before every case.
    /// No case computes it, so a case that records it returned before the
    /// certificate block and never set a mask of its own.
    const int MaskUnset = 999_999;

    static readonly string[] Fields =
    [
        "m_Enabled", "m_HostName", "m_InterObjectHostname", "m_checkSpecName",
        "m_enableEmailToExternalObjects", "m_enableEmailToSMTP", "m_mailParseOptions",
        "SMTP_SERVER_HOSTNAME", "SMTP_SERVER_PORT", "SMTP_SERVER_TLS", "SMTP_MAIL_FROM",
        "SMTP_SERVER_LOGIN", "SMTP_SERVER_PASSWORD", "m_MaxEmailSize", "m_MaxQueueSize",
        "m_QueueTimeout", "m_MailsFromOwnerPerHour", "m_MailsFromOwnerRate",
        "m_MailsToPrimAddressPerHour", "m_MailsToPrimAddressRate",
        "m_MailsToSMTPAddressPerHour", "m_MailsToSMTPAddressRate", "m_SMTP_MailsPerDay",
        "m_SMTP_MailsRate", "m_SMTPCount", "m_nextQueuesExpire", "m_SMTPLastTime",
        "m_nextOwnerThrottlesExpire",
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: EmailConfigOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        // The culture is forced, as every other pinned-checkout fixture in this
        // repository forces one, so a host locale cannot reach the recording and
        // the name it ran under is written into the document. This module's
        // `Initialise` is not known to be culture-sensitive — it reads only
        // strings, bools and ints from the ini, and its one comparison against a
        // literal is `string.Equals(string)` at 146, the ordinal overload — so
        // the forcing is the convention rather than a repair, and the recording
        // carries the name either way so a reader can see which locale produced
        // it. `CurrentCulture` is set beside the thread default because the two
        // are not the same thread's value.
        var culture = new CultureInfo("en-US");
        CultureInfo.CurrentCulture = culture;
        CultureInfo.CurrentUICulture = culture;
        CultureInfo.DefaultThreadCurrentCulture = culture;
        CultureInfo.DefaultThreadCurrentUICulture = culture;

        string folder = Path.GetFullPath(Path.Combine(args[1], CaseFolder));
        if (!Directory.Exists(folder))
        {
            Console.Error.WriteLine($"email-config: missing case folder {folder}");
            return 1;
        }
        string[] names = Directory.GetFiles(folder, "*.ini").Select(Path.GetFileName).Order(StringComparer.Ordinal).ToArray();
        if (names.Length == 0)
        {
            Console.Error.WriteLine($"email-config: no .ini case under {folder}");
            return 1;
        }

        // One capturing factory for the whole run: the module's logger is a
        // static deferred logger, so a per-case factory would leave every case
        // after the first writing into the first one's list.
        var captured = new List<string>();
        LoggerProvider.LoggerFactory = new CaptureFactory(captured);

        var rows = new List<object>();
        FieldInfo maskField = typeof(EmailModule).GetField(
            "m_SMTP_SslPolicyErrorsMask",
            BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public);
        foreach (string name in names)
        {
            string id = Path.GetFileNameWithoutExtension(name);
            string ini = File.ReadAllText(Path.Combine(folder, name)).ReplaceLineEndings("\n");
            captured.Clear();
            // The field is static, so one case would otherwise report the mask
            // the previous case left behind.
            maskField.SetValue(null, Enum.ToObject(typeof(SslPolicyErrors), MaskUnset));
            State state = Observe(ini, captured);
            string secret = ConfiguredPassword(ini);
            if (secret is not null && captured.Any(line => line.Contains(secret, StringComparison.Ordinal)))
            {
                Console.Error.WriteLine($"email-config: case {id} logged the configured SMTP password");
                return 1;
            }
            rows.Add(new { id, state });
        }

        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        var options = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
        string json = JsonSerializer.Serialize(
                new { revision = args[3], culture = culture.Name, cases = rows },
                options)
            .ReplaceLineEndings("\n") + "\n";
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"email-config: missing fixture {path}");
                return 1;
            }
            string stored = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (stored != json)
            {
                try
                {
                    using var observed = JsonDocument.Parse(json);
                    using var fixture = JsonDocument.Parse(stored);
                    string field = Difference(observed.RootElement, fixture.RootElement, "fixture");
                    Console.Error.WriteLine($"email-config: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"email-config: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine($"email-config: {rows.Count} cases {args[0]} passed");
        return 0;
    }

    /// Run the pin's `Initialise` over one document and read what it left.
    static State Observe(string ini, List<string> captured)
    {
        var module = new EmailModule();
        string thrown = null;
        try
        {
            IConfigSource source = new IniConfigSource(new StringReader(ini));
            module.Initialise(source);
        }
        catch (Exception error)
        {
            // Initialise catches everything itself (198-202); a throw from here
            // would be the harness's, not the module's, and must not pass.
            thrown = error.GetType().Name + ": " + error.Message;
        }
        var type = typeof(EmailModule);
        var seen = new Dictionary<string, object>(StringComparer.Ordinal);
        foreach (string name in Fields)
        {
            FieldInfo field = type.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
            if (field is null)
            {
                throw new InvalidOperationException($"the pin renamed {name}");
            }
            seen[name] = field.GetValue(module);
        }
        FieldInfo mask = type.GetField("m_SMTP_SslPolicyErrorsMask", BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public);
        int recorded = Convert.ToInt32(mask.GetValue(null), CultureInfo.InvariantCulture);

        var state = new State
        {
            Enabled = AsBool(seen["m_Enabled"]),
            ModuleName = module.Name,
            HostName = AsString(seen["m_HostName"]),
            InterObjectHost = AsString(seen["m_InterObjectHostname"]),
            CheckSpecName = AsBool(seen["m_checkSpecName"]),
            ExternalObjects = AsBool(seen["m_enableEmailToExternalObjects"]),
            Smtp = AsBool(seen["m_enableEmailToSMTP"]),
            ServerHostname = AsString(seen["SMTP_SERVER_HOSTNAME"]),
            ServerPort = AsInt(seen["SMTP_SERVER_PORT"]),
            ServerTls = AsBool(seen["SMTP_SERVER_TLS"]),
            Login = AsString(seen["SMTP_SERVER_LOGIN"]),
            PasswordSet = seen["SMTP_SERVER_PASSWORD"] is not null,
            ParseOptions = ParseOptionsText(seen["m_mailParseOptions"]),
            MaxEmailSize = AsInt(seen["m_MaxEmailSize"]),
            MaxQueue = AsInt(seen["m_MaxQueueSize"]),
            QueueTimeout = AsDouble(seen["m_QueueTimeout"]),
            OwnerPerHour = AsInt(seen["m_MailsFromOwnerPerHour"]),
            PrimPerHour = AsInt(seen["m_MailsToPrimAddressPerHour"]),
            SmtpMailsPerDay = AsInt(seen["m_SMTP_MailsPerDay"]),
            SmtpAddrPerHour = AsInt(seen["m_MailsToSMTPAddressPerHour"]),
            OwnerRate = AsDouble(seen["m_MailsFromOwnerRate"]),
            PrimRate = AsDouble(seen["m_MailsToPrimAddressRate"]),
            SmtpRate = AsDouble(seen["m_SMTP_MailsRate"]),
            SmtpAddrRate = AsDouble(seen["m_MailsToSMTPAddressRate"]),
            SmtpCountAtStart = AsDouble(seen["m_SMTPCount"]),
            SslPolicyMask = recorded == MaskUnset ? null : recorded,
            QueueExpiryAfter = Offset(seen["m_nextQueuesExpire"], seen["m_SMTPLastTime"]),
            ThrottleExpiryAfter = Offset(seen["m_nextOwnerThrottlesExpire"], seen["m_SMTPLastTime"]),
            Logs = [.. captured.Where(Owns)],
        };
        var from = seen["SMTP_MAIL_FROM"] as MimeKit.MailboxAddress;
        if (from is not null)
        {
            state.From = from.ToString();
            state.FromAddress = from.Address;
        }
        if (thrown is not null)
        {
            state.Thrown = thrown;
        }
        return state;
    }

    /// The module's own diagnostics. `Initialise` writes only `Error` and
    /// `Warning`; the framework's one-shot `[UTIL]` clock line belongs to
    /// whichever case first reads the clock and is not the module's.
    static bool Owns(string line) =>
        line.StartsWith("Error ", StringComparison.Ordinal)
        || line.StartsWith("Warning ", StringComparison.Ordinal);

    /// The offset `Initialise` leaves between an expiry stamp and its own `now`,
    /// rounded so a monotonic clock cannot make the fixture differ run to run.
    static double Offset(object expire, object last)
    {
        double now = AsDouble(last);
        if (now == 0.0)
        {
            // The module returned before it read the clock.
            return 0.0;
        }
        return Math.Round(AsDouble(expire) - now, 6);
    }

    static string ParseOptionsText(object options) => options is null
        ? "default"
        : options is MimeKit.ParserOptions parsed && !parsed.AllowAddressesWithoutDomain
            ? "strict"
            : "default";

    /// The configured password, or null when the document does not set one.
    static string ConfiguredPassword(string ini)
    {
        foreach (string line in ini.Split('\n'))
        {
            int at = line.IndexOf('=');
            if (at < 0 || !line.StartsWith("SMTP_SERVER_PASSWORD", StringComparison.Ordinal))
            {
                continue;
            }
            string value = line[(at + 1)..].Trim();
            return value.Length == 0 ? null : value;
        }
        return null;
    }

    static bool AsBool(object value) => value is not null && Convert.ToBoolean(value, CultureInfo.InvariantCulture);

    static int AsInt(object value) => value is null ? 0 : Convert.ToInt32(value, CultureInfo.InvariantCulture);

    static double AsDouble(object value) =>
        value is null ? 0.0 : Convert.ToDouble(value, CultureInfo.InvariantCulture);

    static string AsString(object value) => value is null ? null : Convert.ToString(value, CultureInfo.InvariantCulture);

    /// First differing path, or null when the two documents agree and only the
    /// formatting or the property order differs.
    static string Difference(JsonElement observed, JsonElement fixture, string path)
    {
        if (observed.ValueKind != fixture.ValueKind)
        {
            return path;
        }
        switch (observed.ValueKind)
        {
            case JsonValueKind.Object:
            {
                var left = observed.EnumerateObject().ToArray();
                var right = fixture.EnumerateObject().ToDictionary(property => property.Name, property => property.Value);
                foreach (JsonProperty property in left)
                {
                    if (!right.TryGetValue(property.Name, out JsonElement other))
                    {
                        return $"{path}.{property.Name}";
                    }
                    string found = Difference(property.Value, other, $"{path}.{property.Name}");
                    if (found is not null)
                    {
                        return found;
                    }
                }
                return null;
            }
            case JsonValueKind.Array:
            {
                var left = observed.EnumerateArray().ToArray();
                var right = fixture.EnumerateArray().ToArray();
                if (left.Length != right.Length)
                {
                    return path;
                }
                for (int index = 0; index < left.Length; index++)
                {
                    string found = Difference(left[index], right[index], $"{path}[{index}]");
                    if (found is not null)
                    {
                        return found;
                    }
                }
                return null;
            }
            default:
                return observed.GetRawText() == fixture.GetRawText() ? null : path;
        }
    }

    sealed class State
    {
        public bool Enabled { get; set; }
        public string ModuleName { get; set; }
        public string HostName { get; set; }
        public string InterObjectHost { get; set; }
        public bool CheckSpecName { get; set; }
        public bool ExternalObjects { get; set; }
        public bool Smtp { get; set; }
        public string ServerHostname { get; set; }
        public int ServerPort { get; set; }
        public bool ServerTls { get; set; }
        public string From { get; set; }
        public string FromAddress { get; set; }
        public string Login { get; set; }
        public bool PasswordSet { get; set; }
        public string ParseOptions { get; set; }
        public int MaxEmailSize { get; set; }
        public int MaxQueue { get; set; }
        public double QueueTimeout { get; set; }
        public int OwnerPerHour { get; set; }
        public int PrimPerHour { get; set; }
        public int SmtpMailsPerDay { get; set; }
        public int SmtpAddrPerHour { get; set; }
        public double OwnerRate { get; set; }
        public double PrimRate { get; set; }
        public double SmtpRate { get; set; }
        public double SmtpAddrRate { get; set; }
        public double SmtpCountAtStart { get; set; }
        public int? SslPolicyMask { get; set; }
        public double QueueExpiryAfter { get; set; }
        public double ThrottleExpiryAfter { get; set; }
        public string Thrown { get; set; }
        public List<string> Logs { get; set; } = [];
    }

    sealed class CaptureFactory : ILoggerFactory
    {
        readonly List<string> records;

        public CaptureFactory(List<string> records) => this.records = records;

        public void AddProvider(ILoggerProvider provider)
        {
        }

        public ILogger CreateLogger(string categoryName) => new CaptureLogger(records);

        public ILogger CreateLogger<T>() => new CaptureLogger(records);

        public void Dispose()
        {
        }
    }

    sealed class CaptureLogger : ILogger
    {
        readonly List<string> records;

        public CaptureLogger(List<string> records) => this.records = records;

        public IDisposable BeginScope<TState>(TState state) => new Scope();

        public bool IsEnabled(LogLevel logLevel) => true;

        public void Log<TState>(
            LogLevel logLevel,
            EventId eventId,
            TState state,
            Exception exception,
            Func<TState, Exception, string> formatter)
        {
            string text = formatter(state, exception);
            if (exception is not null)
            {
                text += " " + exception.GetType().Name;
            }
            lock (records)
            {
                records.Add($"{logLevel} {text}");
            }
        }

        sealed class Scope : IDisposable
        {
            public void Dispose()
            {
            }
        }
    }
}