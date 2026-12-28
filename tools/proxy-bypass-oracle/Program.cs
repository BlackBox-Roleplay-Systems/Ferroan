// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The .NET probe behind `crates/ferroan-outbound/src/proxy.rs`, and the
// recording it writes: `fixtures/proxy-bypass/bypass.txt`.
//
// The pin builds one `WebProxy` out of the operator's two `[Startup]` keys at
// `HttpRequestModule.cs` 100-114 (Pin10 7dbaf74dd6) and hands it to both of
// its clients, so what a request does — carried by the route or sent to its
// own target — is decided by `System.Net.WebProxy.IsBypassed` and by the
// `Uri` the constructor reads out of the value. Ferroan re-implements both
// readings rather than calling .NET, and this program is the measurement the
// re-implementation is checked against: every answer a Ferroan test asserts
// about the route was measured here, on the runtime the recording names, and
// not read out of the BCL source or out of a scratch file.
//
// The probe opens no socket and resolves no name. `IsBypassed` matches the
// bypass list against the URI's own text and `bypassOnLocal` against literal
// addresses, so the hosts below are documentation names and loopback literals
// and the run is the same on a machine with no network.
//
// # The recording's shape
//
// One TAB-separated row per line, in the order the sections below run, with
// every free-text field escaped — `\\` for a backslash, `\t`, `\n` and `\r`
// for the whitespace they stand for — because two of the operator's values are
// spaces and a tab and an exception element may carry a backslash.
//
//     RUNTIME   <major.minor.patch>   the CLR that answered
//     PROXY     <url>                 the route every BYPASS and LIST row builds
//     BYPASS    <answer> <key> <url>  bypassOnLocal true, the pin's own flag
//     LIST      <answer> <key> <url>  bypassOnLocal false, the list alone
//     LOCAL     <answer> <flag> <url> no bypass list at all
//     URL       <result> <address> <host> <port> <message> <value>
//     PATTERN   <result> <entry> <message>
//     ROWS      <n>                    the case rows above, excluding the header
//
// `<answer>` is `bypass`, `proxy` or `threw:<Type>`; `<result>` is `ok` or
// `threw:<Type>`; a field that does not apply is `-`. `generate` writes the
// file, `verify` rebuilds it in memory and compares byte for byte, printing
// the first differing line and the run's runtime when it does not match: the
// answers belong to that runtime, so a different patch can differ here and the
// file has to be regenerated on the runtime it names.
//
// # What the sections are for
//
// `BYPASS` carries the answers behind the readings `ProxyRoute` states: the
// text an element is matched against is the request's own scheme, host and
// non-default port, the match is unanchored at both ends and case-insensitive,
// a metacharacter is a regex metacharacter, an empty element matches every
// host, and an untrimmed element matches nothing. `LIST` is the same list with
// `bypassOnLocal` off, so the list's own answers are not confused with the
// loopback arm. `LOCAL` is
// `bypassOnLocal` alone, on and off. `URL` is what `new WebProxy(value, true)`
// reads out of a value — the address, the host, the port, or the exception the
// pin's constructor throws — and `PATTERN` is which elements the constructor
// compiles and which throw `RegexParseException`, with the parser's own text.
//
// # The text an element is matched against
//
// The text an element is matched against is not the host. `^http://example\.com$`
// bypasses `http://example.com/x` and `^example\.com$` does not, `h` bypasses
// `http://127.0.0.1/x` whose host has no `h`, and `^http://example\.com:8080$`
// bypasses a non-default port while `^http://example\.com:80$` does not bypass
// the default one. The pin's text is therefore the scheme, `://`, the host —
// bracketed for an IPv6 literal — and a port only when it is not the scheme's
// default, with no userinfo. `ProxyRoute::bypassed` matches that text, and the
// `BYPASS` section carries the rows that tell the two matches apart. What this
// probe still measures and Ferroan does not reproduce is the machine's own
// addresses under `bypassOnLocal` and the absence of any match deadline;
// [D-Q843](../../docs/decisions/D-Q843-the-installed-proxy-route.md) records
// both.

using System.Net;
using System.Text;

const string Proxy = "http://proxy.invalid:3128";

if (args.Length != 2 || (args[0] != "generate" && args[0] != "verify"))
{
    Console.Error.WriteLine("usage: ProxyBypassOracle <generate|verify> <fixture-path>");
    return 2;
}

string action = args[0];
string fixturePath = args[1];

var rows = new List<string>
{
    $"RUNTIME\t{Environment.Version.ToString(3)}",
    $"PROXY\t{Proxy}",
};
int cases = 0;

// 1. What the pin builds: bypassOnLocal true, the key split exactly as
// HttpRequestModule.cs 110 splits it — on ';', with no trim of the whole string
// and no trim of any element. The first three rows are the port question, the
// next eight the unanchored and case-insensitive match, the next ten the
// metacharacters, the next eight the empty and untrimmed elements, and the last
// eleven the text an element is matched against: the scheme, the host and a
// port only when it is not the scheme's default, with no userinfo, and the
// bracketed host of an IPv6 literal. The last group's readings were measured
// with this probe and stated in the header until Q843's review asked for them
// as rows; they are rows now because `ProxyRoute::bypassed` matches the pin's
// text.
foreach ((string key, string url) in new (string, string)[]
{
    ("80", "http://example.com:80/x"),
    ("example.com:80", "http://example.com:80/x"),
    ("com:80", "http://example.com:80/x"),
    ("x", "http://example.com/x"),
    ("EXAMPLE.COM", "http://example.com/x"),
    ("example.COM", "http://EXAMPLE.COM/x"),
    ("ExAmPlE.cOm", "http://www.Example.COM/x"),
    ("1.0.0", "http://1.0.0.7/x"),
    ("www.example.com", "http://WWW.Example.com/x"),
    ("example", "http://notexample.org/x"),
    ("a.c", "http://xyzabc/x"),
    ("exa$mple.com", "http://example.com/x"),
    ("exa[mp]le.com", "http://example.com/x"),
    ("exa?mple.com", "http://example.com/x"),
    ("exa+ple.com", "http://example.com/x"),
    ("exa{ple.com", "http://example.com/x"),
    ("exa|ple.com", "http://example.com/x"),
    ("exa^ple.com", "http://example.com/x"),
    ("exa$ple", "http://example.com/x"),
    ("example.com$", "http://example.com/x"),
    ("(?i)example.com", "http://example.com/x"),
    (";", "http://example.com/x"),
    (";", "http://anything.test/y"),
    (";;", "http://anything.test/y"),
    ("example.com;", "http://example.com/y"),
    ("example.com;", "http://zz.test/y"),
    ("example.com", "http://other.test/y"),
    ("example.com", "http://example.com/y"),
    (" example.com ", "http://example.com/y"),
    // The scheme-and-port text, each reading paired with its control: an
    // anchored scheme matches where a host-only anchor does not, a non-default
    // port is in the text and a default one is not, the userinfo is not, and an
    // IPv6 literal carries its brackets.
    ("^http://example\\.com$", "http://example.com/x"),
    ("^example\\.com$", "http://example.com/x"),
    ("^http://example\\.com:8080$", "http://example.com:8080/x"),
    ("^http://example\\.com:8080$", "http://example.com/x"),
    ("^http://example\\.com:80$", "http://example.com:80/x"),
    ("^https://example\\.com$", "https://example.com/x"),
    ("^https://example\\.com:443$", "https://example.com/x"),
    ("^https://example\\.com:8443$", "https://example.com:8443/x"),
    ("^http://example\\.com$", "http://user@example.com/x"),
    ("p://", "http://example.com/x"),
    ("^http://\\[2001:db8::1\\]:8080$", "http://[2001:db8::1]:8080/x"),
})
{
    rows.Add($"BYPASS\t{Bypassed(key, true, url)}\t{Esc(key)}\t{Esc(url)}");
    cases++;
}

// 2. The same list with bypassOnLocal off, so an answer here is the list's and
// not the loopback arm's. No host here is one the loopback arm bypasses: a row
// for one would be answered true by that arm whichever way the list read, and so
// would say nothing about the list. Section 3 carries the loopback rows.
foreach ((string key, string url) in new (string, string)[]
{
    ("example.com", "http://example.com/x"),
    ("example.com", "http://other.test/y"),
    (";", "http://example.com/x"),
    (" example.com ", "http://example.com/x"),
    ("80", "http://example.com:80/x"),
})
{
    rows.Add($"LIST\t{Bypassed(key, false, url)}\t{Esc(key)}\t{Esc(url)}");
    cases++;
}

// 3. bypassOnLocal on its own. The loopback literals and the name bypass under
// the flag and not under it; the rest is the arm's boundary, and `0.0.0.0` is
// its detail because an unspecified address is not a loopback address.
//
// No row names an address this machine holds. The flag also bypasses the
// machine's own addresses, which is the divergence (1) in D-Q843 records, and
// a row for one would verify on one machine and fail on another.
foreach (string url in new[]
{
    "http://127.0.0.1/x",
    "http://127.0.0.2/x",
    "http://localhost/x",
    "http://LOCALHOST/x",
    "http://[::1]/x",
    "http://[::ffff:127.0.0.1]/x",
    "http://10.0.0.5/x",
    "http://0.0.0.0/x",
    "http://example.com/x",
})
{
    foreach (bool flag in new[] { true, false })
    {
        rows.Add($"LOCAL\t{Local(flag, url)}\t{flag.ToString().ToLowerInvariant()}\t{Esc(url)}");
        cases++;
    }
}

// 4. What the constructor reads out of a value. The first five are the values
// `ProxyError::BadUrl` carries out and the last five are the forms
// `route_address` has to agree with, including the two scheme-less ones the pin's
// `Uri` reads as `http://` rather than as a scheme of its own, and the route every
// other section builds.
foreach (string value in new[]
{
    "   ",
    "\t",
    " ",
    "://",
    "http://",
    Proxy,
    "notaurl",
    "proxy:3128",
    "http://proxy.invalid",
    "https://proxy.invalid:3128/",
})
{
    rows.Add(ValueRow(value));
    cases++;
}

// 5. Which elements the constructor compiles. The four that throw are the four
// `ProxyError::BadPattern` carries out, with the parser's own first line; the
// rest are the elements that construct, so the recording says which side of
// the constructor each one is on.
foreach (string entry in new[]
{
    "exa(mple.com",
    "exa\\mple.com",
    "*.example.com",
    "*example.com",
    "",
    " example.com ",
    "exa{ple.com",
    "example.com",
})
{
    rows.Add(PatternRow(entry));
    cases++;
}

rows.Add($"ROWS\t{cases}");
string regenerated = string.Join('\n', rows) + "\n";

if (action == "generate")
{
    File.WriteAllText(fixturePath, regenerated, new UTF8Encoding(false));
    Console.WriteLine($"proxy bypass: {cases} rows recorded on .NET {Environment.Version.ToString(3)}");
    return 0;
}

string existing;
try
{
    existing = File.ReadAllText(fixturePath);
}
catch (FileNotFoundException)
{
    Console.Error.WriteLine($"proxy bypass: {fixturePath} does not exist; run generate first");
    return 1;
}

if (existing == regenerated)
{
    Console.WriteLine($"proxy bypass: {cases} rows verified against .NET {Environment.Version.ToString(3)}");
    return 0;
}

Console.Error.WriteLine("proxy bypass differs from the committed recording");
string[] fileLines = existing.Split('\n');
string[] freshLines = regenerated.Split('\n');
for (int i = 0; i < Math.Max(fileLines.Length, freshLines.Length); i++)
{
    string before = i < fileLines.Length ? fileLines[i] : "<no line>";
    string after = i < freshLines.Length ? freshLines[i] : "<no line>";
    if (before == after)
    {
        continue;
    }

    Console.Error.WriteLine($"line {i + 1}:");
    Console.Error.WriteLine($"  file:         {Truncate(before)}");
    Console.Error.WriteLine($"  regeneration: {Truncate(after)}");
    break;
}

Console.Error.WriteLine(
    $"the run's runtime is {Environment.Version}; the answers belong to it, "
    + "so a different patch runtime can differ here and the file must be regenerated on the runtime it names");
return 1;

// The route the pin builds for a key, and the answer `IsBypassed` gives it.
static string Bypassed(string key, bool bypassOnLocal, string url) =>
    Answer(() => new WebProxy(Proxy, bypassOnLocal, key.Split(';')).IsBypassed(new Uri(url)));

static string Local(bool bypassOnLocal, string url) =>
    Answer(() => new WebProxy(Proxy, bypassOnLocal).IsBypassed(new Uri(url)));

/// The row's answer for a call that may throw: both the pin's constructor and
/// `IsBypassed` throw out of `HttpRequestModule.Initialise`, and the recording
/// says which one did.
static string Answer(Func<bool> call)
{
    try
    {
        return call() ? "bypass" : "proxy";
    }
    catch (Exception error)
    {
        return $"threw:{error.GetType().Name}";
    }
}

static string ValueRow(string value)
{
    try
    {
        Uri address = new WebProxy(value, true).Address;
        return $"URL\tok\t{Esc(address.ToString())}\t{Esc(address.Host)}\t{address.Port}\t-\t{Esc(value)}";
    }
    catch (Exception error)
    {
        return $"URL\tthrew:{error.GetType().Name}\t-\t-\t-\t{Esc(FirstLine(error.Message))}\t{Esc(value)}";
    }
}

static string PatternRow(string entry)
{
    try
    {
        _ = new WebProxy(Proxy, true, new[] { entry });
        return $"PATTERN\tconstructed\t{Esc(entry)}\t-";
    }
    catch (Exception error)
    {
        return $"PATTERN\tthrew:{error.GetType().Name}\t{Esc(entry)}\t{Esc(FirstLine(error.Message))}";
    }
}

static string FirstLine(string message) => message.Split('\n')[0];

/// TAB is the field separator, so a field carries no raw tab, and a backslash
/// is escaped first so the two cannot be confused.
static string Esc(string text) => text
    .Replace("\\", "\\\\")
    .Replace("\t", "\\t")
    .Replace("\n", "\\n")
    .Replace("\r", "\\r");

static string Truncate(string line) => line.Length <= 160 ? line : line[..160] + "...";