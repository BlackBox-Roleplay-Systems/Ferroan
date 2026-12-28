// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The probe is new Ferroan code except for one class, which it copies rather
// than re-implements, so that a row reports what the pin's own `Unwrap` reports
// and not a re-implementation of it: the tool has no reference checkout to call,
// and the copy is what the row measures. Everything else it follows is cited by
// file and line and not copied — `HttpRequestModule.cs` 684-693 and
// `OutboundUrlFilter.cs` 40-42, 48-50, 478-491 and 572-608. The source is
// recorded in `notice/tools-proxy-bypass-oracle.md`.
//   Source/OpenSim.Framework/OutboundUrlFilter.cs (44-51)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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
// and the run is the same on a machine with no network. The `CONNECT` section
// opens nothing either: its callback throws before the handler connects, and
// the endpoint .NET then appends comes out of the request's own URI, which is
// what lets its rows be literal.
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
//     CONNECT   <shape> <reported> <inner>  what HttpRequestModule.cs 687 reports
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
// `CONNECT` is the section the route's own connect arm rests on, and the one no
// Ferroan test could otherwise check against a literal it typed beside its own
// claim. The pin installs `ConnectToAllowedAddress` as the handler's
// `ConnectCallback` — `HttpRequestModule.cs` 167 and 206, and
// `OutboundUrlFilter.ApplyTo` at 532-534 — so whatever the callback throws
// becomes what `HttpRequestModule.cs` 687 reports. These rows measure that for
// the three shapes the callback has: the sentence 607 raises when every
// permitted answer refused, the refusal 605 raises, and a marker standing for
// anything else it can throw, the socket error `ConnectProxy` rethrows at
// 478-491 among them.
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

// The `CONNECT` section's target. Nothing listens on port 1 and the callback
// throws before the handler connects, so the request never leaves the process;
// the URI is here because .NET builds the endpoint its wrapper names out of it.
const string ConnectTarget = "http://127.0.0.1:1/status";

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

// 6. What `HttpRequestModule.cs` 687 reports when the connect callback throws.
// The target is a loopback URI on a port nothing listens on and the callback
// throws before the handler connects, so no socket opens and the endpoint .NET
// appends is the request's own — which is what makes these rows literal and
// keeps them the same on every machine.
foreach ((string shape, Exception thrown) in new (string, Exception)[]
{
    // `OutboundUrlFilter.cs` 607's sentence, with the inner the address walk
    // kept at 598-601 left out: the wrapper's text does not read the inner, so
    // a socket error's own operating-system wording would only make the row
    // vary between machines without changing the answer.
    ("SENTENCE", new HttpRequestException("Connection failed", null)),
    // 605's refusal, the one `Unwrap` at 49-50 recognises.
    ("REFUSAL",
        new OutboundUrlFilterRefusedException(
            "Request to example.com disallowed by filter")),
    // Anything else the callback can throw, and `ConnectProxy`'s rethrown socket
    // error is one; the marker keeps the row's text ASCII.
    ("MARKER", new InvalidOperationException("marker-text")),
})
{
    rows.Add(ConnectRow(shape, thrown));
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

/// One `CONNECT` row: the text `HttpRequestModule.cs` 687 reports for a connect
/// callback that throws `thrown`, and the exception that becomes the wrapper's
/// inner. 687 reports `Unwrap(e).Message`, so `Unwrap` is the pin's own and is
/// copied below rather than approximated.
static string ConnectRow(string shape, Exception thrown)
{
    // `UseProxy = false` is the pin's own choice on the branch this recording
    // models: `HttpRequestModule.cs` 158-159 sets `shhnc.UseProxy = false` when
    // `proxy is null`, and a region that configures no proxy never asks the
    // machine's. `SocketsHttpHandler` defaults to the environment's, so on a host
    // exporting `http_proxy` with no `no_proxy` the handler connected to the
    // proxy and the SENTENCE and MARKER rows named the proxy's port in place of
    // the target's, which is what `fixtures/proxy-bypass/bypass.txt` 84 and 86
    // record as `127.0.0.1:1`. The REFUSAL row is unaffected: the filter throws
    // before a connection is opened. The row's subject is the connect callback's
    // throw, and the callback is reached on the direct connection the pin makes.
    var handler = new SocketsHttpHandler
    {
        UseProxy = false,
        ConnectCallback = (_, __) => ValueTask.FromException<Stream>(thrown),
    };
    using var client = new HttpClient(handler);
    client.Timeout = TimeSpan.FromSeconds(10);
    try
    {
        using var response =
            client.GetAsync(new Uri(ConnectTarget)).GetAwaiter().GetResult();
        return $"CONNECT\t{shape}\tanswered:{(int)response.StatusCode}\t-";
    }
    catch (HttpRequestException error)
    {
        string inner = error.InnerException?.GetType().Name ?? "-";
        return $"CONNECT\t{shape}"
            + $"\t{Esc(FirstLine(OutboundUrlFilterRefusedException.Unwrap(error).Message))}"
            + $"\t{inner}";
    }
    catch (Exception error)
    {
        return $"CONNECT\t{shape}\t{Esc(FirstLine(error.Message))}\t-";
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

/// Copied verbatim from the pin, `Source/OpenSim.Framework/OutboundUrlFilter.cs`
/// 44-51 at Pin10 7dbaf74dd6. `HttpRequestModule.cs` 687 reports
/// `OutboundUrlFilterRefusedException.Unwrap(e).Message`, so a row that reported
/// the wrapper's own text instead would witness something the pin never shows a
/// script — and the pin's own doc at 40-42 is what says the wrapper's message is
/// not the callback's.
public sealed class OutboundUrlFilterRefusedException : HttpRequestException
{
    public OutboundUrlFilterRefusedException(string message)
        : base(message) { }

    /// <summary>
    /// The filter's refusal if <paramref name="e"/> wraps one, otherwise `e`.
    /// </summary>
    public static HttpRequestException Unwrap(HttpRequestException e)
        => e.InnerException as OutboundUrlFilterRefusedException ?? e;
}