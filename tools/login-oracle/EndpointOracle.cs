// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using OpenSim.Framework;

/// <summary>
/// The login's region endpoint, recorded from the pinned C# (Q825).
///
/// <c>Util.getEndPoint(string, int)</c> (Util.cs 1835-1883) is where the login
/// reply's <c>sim_ip</c> and <c>sim_port</c> come from:
/// <c>IGridRegion.ExternalEndPoint</c> (IGridService.cs 473-476) hands the row's
/// host to it and <c>LLLoginResponse.FillOutRegionData</c> (LLLoginResponse.cs
/// 397-413) writes what it answers into the reply, a null leaving both region
/// address fields at their defaults while the reply still succeeds. Its four
/// arms are the blank guard (1837-1838), the cache hit (1840-1841), the literal
/// arm (1843-1851) and the resolver arm (1854-1882), and the last of those is
/// the one the login's host-name port rides: <c>Dns.GetHostEntry</c> at 1857,
/// the pin's catch at 1859-1862, the empty-list null at 1864-1865, the loop at
/// 1868-1877 where an IPv4 wins wherever it stands and the first address stands
/// in for one when no IPv4 comes (1870), the cache write at 1879-1880 and the
/// <c>IPEndPoint</c> build at 1882 through 1820-1833, whose catch answers null
/// for a port the constructor refuses.
///
/// <c>fixtures/login</c> and <c>fixtures/login/flow</c> reach this function
/// only over a literal address: the flow mode records <c>external_endpoint</c>
/// beside the region rows that resolve one, and no recorded row registers a
/// host name, so the resolver arm and the any-address nulls are recorded
/// nowhere else; the wire mode's rows are replies and never reach it. This
/// mode records the function's answers over both arms, so the Rust resolver
/// has the pin's answers to be checked against and not only its own
/// in-process table.
///
/// Each row records the host and port it was asked, the pin's answer, and the
/// facts that decide the answer: whether the pin's blank guard took it
/// (1837), whether <c>IPAddress.TryParse</c> read it as a literal and what that
/// literal was (1844), and whether it is one of the two any-addresses the pin
/// refuses (1846-1847). The address list <c>Dns.GetHostEntry</c> (1857)
/// answered is printed in the run log and written into no compared document: it
/// is the recording host's own, and a byte-compared fixture has to answer the
/// same on every host.
///
/// One row is not reproducible on every host and the manifest says which. A
/// named IPv6 scope is resolved against the machine's interfaces, so the D206
/// representative <c>fe80::1%eth0</c> is recorded as
/// <c>fe80::1%nosuchif0</c>, the face every host answers the same. A second row
/// is not recorded at all: <c>localhost</c>'s answer is this machine's resolver
/// output, the list and the endpoint the pin's loop picks from it both, so it is
/// logged and compared by nothing.
///
/// The pin's <c>dnscache</c> is a static shared by every row, and no row
/// repeats a host, so no row reads another's entry. The runtime version is
/// host-local metadata and is named in the run log, not written into the
/// fixture, as in the login mode beside it.
/// </summary>
static class EndpointOracle
{
    /// <summary>The port every row is asked with, and the one the Rust tests drive.</summary>
    const int Port = 9001;

    /// <summary>A port the <c>IPEndPoint</c> constructor refuses (Util.cs 1827).</summary>
    const int RefusedPort = 70000;

    public static int Run(string[] args)
    {
        if (args.Length == 0 || (args[0] != "endpoint-generate" && args[0] != "endpoint-verify"))
        {
            Console.Error.WriteLine("usage: LoginOracle endpoint-generate|endpoint-verify <dir> --revision <sha>");
            return 2;
        }

        var writing = args[0] == "endpoint-generate";
        var fixtures = "";
        var revision = "";
        for (var i = 0; i < args.Length; i++)
        {
            if (args[i] == "--revision" && i + 1 < args.Length)
                revision = args[++i];
            else if (!args[i].StartsWith("--", StringComparison.Ordinal))
                fixtures = args[i];
        }
        if (fixtures.Length == 0 || revision.Length == 0)
        {
            Console.Error.WriteLine("usage: LoginOracle endpoint-generate|endpoint-verify <dir> --revision <sha>");
            return 2;
        }

        // The pin's handler installs en-US before it dispatches and every
        // ToString() in the recording follows it, as in the modes beside it.
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        Console.WriteLine("login endpoint: oracle runtime " + Environment.Version);

        var rows = new List<EndpointCase>();
        foreach (var (id, rule, host, port) in Definitions())
        {
            var row = Record(id, rule, host, port);
            Console.WriteLine(
                $"login endpoint: {row.Id} {Describe(host)} -> {Describe(row.Endpoint)}"
                + $" (try_parse {Describe(row.TryParse)}, parsed {Describe(row.Parsed)},"
                + $" any {Describe(row.Any)}, list {List(row.AddressList)})");
            // The resolving row's answer is this host's resolver output, so it
            // is logged above and written into no compared document.
            if (!LoggedOnly.Contains(row.Id))
                rows.Add(row);
        }

        var outputs = new SortedDictionary<string, byte[]>(StringComparer.Ordinal)
        {
            ["endpoint.json"] = Encoding.UTF8.GetBytes(Document(revision, rows)),
            ["manifest.txt"] = Encoding.UTF8.GetBytes(Manifest(revision)),
        };

        Directory.CreateDirectory(fixtures);
        var failed = false;
        foreach (var (name, bytes) in outputs)
        {
            var path = Path.Combine(fixtures, name);
            if (writing)
            {
                File.WriteAllBytes(path, bytes);
                Console.WriteLine($"login endpoint: wrote {path}");
            }
            else if (!File.Exists(path) || !File.ReadAllBytes(path).AsSpan().SequenceEqual(bytes))
            {
                Console.Error.WriteLine($"login endpoint: {name} does not match the pinned C#");
                failed = true;
            }
        }
        if (!writing)
        {
            // A stale file here would be read by the Rust side and compared
            // against nothing, so the directory must hold exactly what this
            // mode produces.
            var found = Directory.EnumerateFiles(fixtures).Select(Path.GetFileName).ToList();
            foreach (var stray in found.Except(outputs.Keys, StringComparer.Ordinal))
                Console.Error.WriteLine($"login endpoint: stray {stray} in {fixtures}");
            if (found.Count != outputs.Count)
                failed = true;
        }
        return failed ? 1 : 0;
    }

    /// <summary>The row whose answer is this host's resolver output: logged,
    /// and written into no compared document.</summary>
    const string NameResolved = "name-resolved";

    /// <summary>The rows whose answer is the recording host's own and so are
    /// logged and not compared. A byte-compared fixture has to answer the same
    /// on every host, and <c>Dns.GetHostEntry</c> does not.</summary>
    static readonly HashSet<string> LoggedOnly = new(StringComparer.Ordinal) { NameResolved };

    /// <summary>
    /// Every row: the six any-address spellings the pin's literal arm refuses,
    /// the eight address texts D206 keeps at Rust's stricter parse, the two
    /// rows that reach the resolver — one of which is logged and compared by
    /// nothing — and the two literals, the one the port answers and the one it
    /// refuses. No row repeats a host, so the pin's static cache carries no
    /// row into another.
    /// </summary>
    static IEnumerable<(string Id, string Rule, string Host, int Port)> Definitions()
    {
        yield return ("any-ipv4",
            "the literal arm's any-address: the pin parses 0.0.0.0, sees IPAddress.Any and answers null at 1846-1847, and remembers nothing (1849 is past the return)",
            "0.0.0.0", Port);
        yield return ("any-ipv6",
            "the literal arm's IPv6 any-address: IPAddress.IPv6Any, the same null at 1846-1847",
            "::", Port);
        yield return ("any-octal-zeros",
            "the any-address with four zero octets: the runtime's parse reads the leading zeros as octal, so it is still 0.0.0.0 and still the any-null, while Rust's parse refuses the text and D206 keeps it refused",
            "000.000.000.000", Port);
        yield return ("any-padded-last-part",
            "the any-address with a padded last part, still 0.0.0.0 to the runtime's parse and still the any-null",
            "0.0.0.00", Port);
        yield return ("any-padded-first-part",
            "the any-address with a padded first part, still 0.0.0.0 and still the any-null",
            "00.0.0.0", Port);
        yield return ("any-lone-zero",
            "the any-address as one number: a lone part is the whole 32-bit value, so 0 reads as 0.0.0.0 and answers the any-null",
            "0", Port);

        yield return ("octal-leading-zero",
            "D206's first representative: the runtime's parse reads the leading zero as octal and answers 8.1.1.1, which the pin caches at 1849 and returns; Rust refuses the text, so the port answers null and must not ask the resolver",
            "010.1.1.1", Port);
        yield return ("shorthand-two-part",
            "D206's second representative: two parts, which the runtime reads as 0.0.0.10 and caches",
            "10", Port);
        yield return ("hex-part",
            "D206's third representative: a part behind 0x, which the runtime reads as hex and answers 127.0.0.1",
            "0x7f.0.0.1", Port);
        yield return ("bracketed-ipv6",
            "D206's fourth representative: the bracketed loopback, which the runtime's parse reads as ::1 and which is neither any-address, so the pin returns [::1]:9001",
            "[::1]", Port);
        yield return ("scope-named",
            "D206's fifth representative, recorded with an interface name no host has: the runtime resolves a named scope against the machine's interfaces (Q689), so the row records the face every host answers the same - the scope dropped and fe80::1 returned",
            "fe80::1%nosuchif0", Port);
        yield return ("shorthand-three-part",
            "three parts, which the runtime reads as 1.2.0.3",
            "1.2.3", Port);
        yield return ("shorthand-loopback",
            "the two-part loopback, which the runtime reads as 127.0.0.1",
            "127.1", Port);
        yield return ("hex-whole",
            "one hex part carrying the whole 32-bit value, which the runtime reads as 127.0.0.1",
            "0x7f000001", Port);

        yield return ("literal-answered",
            "a literal the port answers: the runtime's parse reads it at 1844, it is neither any-address, and the pin caches it at 1849 and returns the endpoint at 1850, so the row records the same bytes on every host and asks the resolver nothing",
            "192.0.2.21", Port);

        yield return ("literal-refused-port",
            "a literal the port refuses: new IPEndPoint(ia, 70000) throws at 1827 and the catch at 1829-1832 answers null, after the literal was cached at 1849",
            "192.0.2.20", RefusedPort);

        // Asked of the pin and logged, and compared by nothing: the list and
        // the endpoint the loop picks from it are this host's own.
        yield return (NameResolved,
            "a real host name: the pin's resolver arm at 1857, whose address list and whose first IPv4 winning at 1872-1875 even where an IPv6 stands before it at 1870 are this host's resolver output",
            "localhost", Port);
        yield return ("name-unresolved",
            "a name no host resolves: the pin's catch at 1859-1862 answers null and nothing is remembered, so the reply's region fields keep their defaults",
            "nowhere.invalid", Port);
    }

    static EndpointCase Record(string id, string rule, string host, int port)
    {
        var row = new EndpointCase { Id = id, Rule = rule, Host = host, Port = port };

        // The pin's own answer first, with the cache cold for this host.
        row.Endpoint = Util.getEndPoint(host, port)?.ToString();

        // Then the three facts that decide it, each read the way the pin reads
        // it. IPAddress.TryParse does not touch the cache, and the resolver
        // probe below repeats the pin's own lookup rather than reading its
        // answer back out of it.
        row.Blank = string.IsNullOrWhiteSpace(host);
        IPAddress parsed;
        row.TryParse = IPAddress.TryParse(host, out parsed);
        row.Parsed = parsed?.ToString();
        row.Any = row.TryParse && (parsed.Equals(IPAddress.Any) || parsed.Equals(IPAddress.IPv6Any));

        if (!row.Blank && !row.TryParse)
        {
            try
            {
                IPHostEntry entry = Dns.GetHostEntry(host);
                if (entry != null && entry.AddressList.Length > 0)
                    row.AddressList = entry.AddressList.Select(address => address.ToString()).ToArray();
            }
            catch (SocketException)
            {
                // The pin's catch answers null here (1859-1862); the row
                // records the miss and no list.
            }
        }
        return row;
    }

    static string Document(string revision, List<EndpointCase> rows)
    {
        var fixture = new Fixture
        {
            Revision = revision,
            Kind = "endpoint",
            Cases = rows.ToArray(),
        };
        return JsonSerializer.Serialize(fixture, JsonOptions) + "\n";
    }

    static string Manifest(string revision)
    {
        var builder = new StringBuilder();
        builder.Append("revision ").Append(revision).Append('\n');
        builder.Append("mode endpoint\n");
        builder.Append("service OpenSim.Framework.Util\n");
        builder.Append("\n");
        builder.Append("Util.getEndPoint(string, int) (Util.cs 1835-1883) is the login reply's\n");
        builder.Append("sim_ip and sim_port source: IGridRegion.ExternalEndPoint\n");
        builder.Append("(IGridService.cs 473-476) hands the row's host to it and\n");
        builder.Append("LLLoginResponse.FillOutRegionData (397-413) writes the answer, a null\n");
        builder.Append("leaving both region address fields at their defaults while the reply\n");
        builder.Append("still succeeds. The flow mode beside this one reaches the function, but\n");
        builder.Append("only over a registered literal address, recorded as external_endpoint\n");
        builder.Append("beside the region rows that resolve one; no recorded row registers a host\n");
        builder.Append("name, so the resolver arm and the any-address nulls are recorded nowhere\n");
        builder.Append("else, and the wire mode's rows are replies.\n");
        builder.Append("\n");
        builder.Append("One row is not reproducible on every host, and one is not\n");
        builder.Append("recorded at all.\n");
        builder.Append("\n");
        builder.Append("scope-named records fe80::1%nosuchif0 rather than the D206 representative\n");
        builder.Append("fe80::1%eth0, because .NET's IPAddress.Parse resolves a named scope\n");
        builder.Append("against the machine's interfaces: a host without eth0 drops the scope and\n");
        builder.Append("a host with it records the interface index, which reddened a byte-compared\n");
        builder.Append("fixture in Q689. The interface name no host has answers the same face\n");
        builder.Append("everywhere - the scope dropped, fe80::1 - and the representative itself is\n");
        builder.Append("asserted by the Rust tests, where Rust's refusal of the text does not\n");
        builder.Append("depend on the host.\n");
        builder.Append("\n");
        builder.Append("name-resolved is asked of the pin and logged, and written into\n");
        builder.Append("endpoint.json on no host. Its answer is this machine's resolver output for\n");
        builder.Append("localhost: the list Dns.GetHostEntry (1857) returns, and the endpoint the\n");
        builder.Append("pin's loop at 1870-1876 picks from it - 127.0.0.1 wherever that list carries\n");
        builder.Append("an IPv4, [::1] where it carries none. A byte-compared fixture answers the\n");
        builder.Append("same everywhere and this row does not: a host whose localhost answers one\n");
        builder.Append("family alone records a different endpoint, one that answers both in the other\n");
        builder.Append("order records a different list, and either reddens verify on every host but\n");
        builder.Append("the one that recorded it. The run log names this host's list and the pin's\n");
        builder.Append("answer for it, and the IPv4 preference is asserted by the Rust tests over a\n");
        builder.Append("list they fix themselves, so the rule is witnessed where every host can.\n");
        builder.Append("\n");
        builder.Append("The pin's dnscache is a static shared by every row and no row repeats a\n");
        builder.Append("host, so no row reads another's entry. The runtime version is host-local\n");
        builder.Append("metadata and is named in the run log, not written here, as in the login\n");
        builder.Append("mode beside it.\n");
        return builder.ToString();
    }

    static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
    };

    static string Describe(string value) => value ?? "<null>";

    static string Describe(bool value) => value ? "true" : "false";

    static string List(string[] addresses)
        => addresses == null ? "<null>" : "[" + string.Join(" ", addresses) + "]";

    sealed class Fixture
    {
        [JsonPropertyName("revision")]
        public string Revision { get; set; }

        [JsonPropertyName("kind")]
        public string Kind { get; set; }

        [JsonPropertyName("cases")]
        public EndpointCase[] Cases { get; set; }
    }

    sealed class EndpointCase
    {
        [JsonPropertyName("id")]
        public string Id { get; set; }

        [JsonPropertyName("rule")]
        public string Rule { get; set; }

        [JsonPropertyName("host")]
        public string Host { get; set; }

        [JsonPropertyName("port")]
        public int Port { get; set; }

        /// <summary>Whether the pin's blank guard took the host (Util.cs 1837-1838).</summary>
        [JsonPropertyName("blank")]
        public bool Blank { get; set; }

        /// <summary>Whether IPAddress.TryParse read the host as a literal (1844).</summary>
        [JsonPropertyName("try_parse")]
        public bool TryParse { get; set; }

        /// <summary>The literal the parse produced, as its own ToString(); null when it refused.</summary>
        [JsonPropertyName("parsed")]
        public string Parsed { get; set; }

        /// <summary>Whether that literal is one of the two any-addresses the pin refuses (1846-1847).</summary>
        [JsonPropertyName("any")]
        public bool Any { get; set; }

        /// <summary>
        /// The resolver's address list in the pin's own order, for the rows that
        /// reached it (1857). Printed in the run log, and null in the compared
        /// document on every row: the list is the recording host's own and no
        /// compared row's answer may be.
        /// </summary>
        [JsonPropertyName("address_list")]
        public string[] AddressList { get; set; }

        /// <summary>What Util.getEndPoint answered, as an endpoint string; null for no answer.</summary>
        [JsonPropertyName("endpoint")]
        public string Endpoint { get; set; }
    }
}