// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The foreign-write endpoint's reader: the pinned `OSHHTPHost` constructor on the
// case list `cargo xtask grid host-uri-generate` writes, and the recording it
// builds.
//
// The case list is one `<label> <hex>` line per case, the hex the arriving text's
// UTF-8 bytes and absent for the empty text, because the generator builds the
// names from code points and hex-encodes them before they reach C# — every
// attempt to type a non-ASCII literal into a shell or an editor arrived
// corrupted (docs/found/Q29d.md). This program decodes each one, hands it to
// `new OSHHTPHost(url)` at the pin, and writes the file's lines:
//
//   RUNTIME <major.minor.patch>   the runtime that answered
//   PIN     <40 hex>              the Tranquillity revision the constructor came from
//   URI     <label> <hex> <hex> <valid> <hex> <hex>
//                                 input, `url.ToLowerInvariant()` (GridInfo.cs 202),
//                                 `IsValidHost`, `.URI` (240 and 253-256) and the
//                                 `IdnHost` of that URI, each hex or `-` when empty
//   ROWS    <n>
//
// `generate` writes the fixture; `verify` regenerates in memory and compares byte
// for byte, printing the first differing line and the run's runtime when it does
// not match. The reader needs the reference checkout because the constructor is
// the pin's own code, and the answers belong to that revision and to the runtime
// that gives them, which is what the two header lines record.
//
// The constructor is called with its default `withDNSResolve`, so nothing here
// resolves a name or opens a socket.

using System.Text;
using OpenSim.Framework;

if (args.Length < 3)
{
    Console.Error.WriteLine("usage: HostUriOracle <cases-path> <generate|verify> <fixture-path> [--revision <40 hex>]");
    return 2;
}

string casesPath = args[0];
string action = args[1];
string fixturePath = args[2];
string revision = "-";
if (args.Length >= 5 && args[3] == "--revision")
{
    revision = args[4];
}
if (action != "generate" && action != "verify")
{
    Console.Error.WriteLine($"host uri: unknown action {action}");
    return 2;
}
if (revision != "-" && (revision.Length != 40 || !revision.All(Uri.IsHexDigit)))
{
    Console.Error.WriteLine($"host uri: --revision {revision} is not 40 hex digits");
    return 2;
}

// The case file is written by the same command run, so a line that does not
// decode is a bug in the generator and fails here rather than answering a wrong
// name.
var strict = new UTF8Encoding(false, true);
var rows = new List<string>();
foreach (var line in File.ReadAllLines(casesPath, strict))
{
    if (line.Length == 0)
        continue;
    int space = line.IndexOf(' ');
    string label = space < 0 ? line : line[..space];
    string hex = space < 0 ? "" : line[(space + 1)..];
    byte[] bytes;
    try
    {
        bytes = Convert.FromHexString(hex);
    }
    catch (FormatException error)
    {
        Console.Error.WriteLine($"host uri: case {label} carries a hex name that is not hex: {error.Message}");
        return 2;
    }
    string url;
    try
    {
        url = strict.GetString(bytes);
    }
    catch (DecoderFallbackException)
    {
        Console.Error.WriteLine($"host uri: case {label} decodes to no UTF-8 string");
        return 2;
    }
    // The hex must be the name's own, in the file's upper-case spelling, or the
    // case list and the probe disagree about which text was asked.
    string rehex = Convert.ToHexString(bytes);
    if (rehex != hex)
    {
        Console.Error.WriteLine($"host uri: case {label} re-encodes to {rehex}, not {hex}");
        return 2;
    }

    // GridInfo.cs 202, on its own, so the casing is witnessed even where the
    // constructor below refuses the text and its `URI` stays empty.
    string lower = url.ToLowerInvariant();

    OSHHTPHost host;
    try
    {
        host = new OSHHTPHost(url);
    }
    catch (Exception error)
    {
        // The constructor catches everything at 273-278 and leaves `URI` empty,
        // so an escape from it here is a difference from the pin and not an answer.
        Console.Error.WriteLine($"host uri: case {label} escaped the constructor: {error.GetType().Name}");
        return 2;
    }

    string idn = "-";
    if (host.IsValidHost && host.URI.Length != 0)
    {
        try
        {
            idn = Hex(new Uri(host.URI).IdnHost);
        }
        catch (UriFormatException)
        {
            // A `URI` the runtime will not read back is itself the answer worth
            // recording, so the row carries `-` and the URI beside it.
            idn = "-";
        }
    }

    rows.Add(string.Join(' ',
        "URI",
        label,
        Dash(rehex),
        Dash(Convert.ToHexString(Encoding.UTF8.GetBytes(lower))),
        host.IsValidHost ? "Valid" : "Refused",
        Dash(Convert.ToHexString(Encoding.UTF8.GetBytes(host.URI))),
        idn));
}

var text = new StringBuilder();
text.Append("RUNTIME ").Append(Environment.Version.ToString(3)).Append('\n');
text.Append("PIN ").Append(revision).Append('\n');
foreach (var row in rows)
    text.Append(row).Append('\n');
text.Append("ROWS ").Append(rows.Count).Append('\n');
string regenerated = text.ToString();

if (action == "generate")
{
    Directory.CreateDirectory(Path.GetDirectoryName(fixturePath)!);
    File.WriteAllText(fixturePath, regenerated, new UTF8Encoding(false));
    Console.WriteLine($"host uri: {rows.Count} rows recorded on .NET {Environment.Version.ToString(3)} at {revision}");
    return 0;
}

string existing;
try
{
    existing = File.ReadAllText(fixturePath);
}
catch (FileNotFoundException)
{
    Console.Error.WriteLine($"host uri: {fixturePath} does not exist; run generate first");
    return 1;
}

if (existing == regenerated)
{
    Console.WriteLine($"host uri: {rows.Count} rows verified against .NET {Environment.Version.ToString(3)} at {revision}");
    return 0;
}

Console.Error.WriteLine("host uri rows differ from the committed recording");
var fileLines = existing.Split('\n');
var freshLines = regenerated.Split('\n');
for (int i = 0; i < Math.Max(fileLines.Length, freshLines.Length); i++)
{
    string before = i < fileLines.Length ? fileLines[i] : "<no line>";
    string after = i < freshLines.Length ? freshLines[i] : "<no line>";
    if (before == after)
        continue;
    Console.Error.WriteLine($"line {i + 1}:");
    Console.Error.WriteLine($"  file:          {Truncate(before)}");
    Console.Error.WriteLine($"  regeneration:  {Truncate(after)}");
    break;
}
Console.Error.WriteLine(
    $"the run's runtime is {Environment.Version} and its pin is {revision}; the answers belong to both, "
    + "so a different patch runtime or revision can differ here and the file must be regenerated on the pair it names");
return 1;

static string Dash(string hex) => hex.Length == 0 ? "-" : hex;

static string Hex(string value) => Convert.ToHexString(Encoding.UTF8.GetBytes(value));

static string Truncate(string line) => line.Length <= 160 ? line : line[..160] + "...";