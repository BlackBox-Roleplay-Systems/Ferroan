// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The host gate's reader: `Uri.CheckHostName` on the case list
// `cargo xtask grid host-names-generate` writes, and the recording it builds.
//
// The case list is one `<label> <hex>` line per case, the hex the name's UTF-8
// bytes and absent for the empty name, because the generator builds the names
// from code points and hex-encodes them before they reach C# — every attempt
// to type a non-ASCII literal into a shell or an editor arrived corrupted
// (docs/found/Q29d.md). This program decodes each name, asks the runtime, and
// writes the file's four kinds of line: `RUNTIME <major.minor.patch>` from the
// runtime that answers, `ENUM` from `UriHostNameType` itself, one `HOST
// <label> [<hex>] <answer> <utf-16 length>` row per case, and `ROWS` counting
// them. The empty name carries no hex field, so its row reads `HOST empty  <
// answer> 0` with the two spaces the committed file carries.
//
// `generate` writes the fixture; `verify` regenerates in memory and compares
// byte for byte, printing the first differing line and the run's runtime when
// it does not match. The reader needs no reference checkout: `CheckHostName`
// is BCL, and the answers belong to the runtime that gives them, which is what
// the `RUNTIME` line records.

using System.Net;
using System.Text;

if (args.Length != 3)
{
    Console.Error.WriteLine("usage: HostNameOracle <cases-path> <generate|verify> <fixture-path>");
    return 2;
}

string casesPath = args[0];
string action = args[1];
string fixturePath = args[2];
if (action != "generate" && action != "verify")
{
    Console.Error.WriteLine($"host names: unknown action {action}");
    return 2;
}

// The case file is written by the same command run, so a line that does not
// decode is a bug in the generator and fails here rather than answering a
// wrong name.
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
        Console.Error.WriteLine($"host names: case {label} carries a hex name that is not hex: {error.Message}");
        return 2;
    }
    string name;
    try
    {
        name = strict.GetString(bytes);
    }
    catch (DecoderFallbackException)
    {
        Console.Error.WriteLine($"host names: case {label} decodes to no UTF-8 string");
        return 2;
    }
    // The hex must be the name's own, in the file's upper-case spelling, or
    // the case list and the probe disagree about which name was asked.
    string rehex = Convert.ToHexString(bytes);
    if (rehex != hex)
    {
        Console.Error.WriteLine($"host names: case {label} re-encodes to {rehex}, not {hex}");
        return 2;
    }
    UriHostNameType type = Uri.CheckHostName(name);
    rows.Add($"HOST {label} {rehex} {type} {name.Length}");
}

var text = new StringBuilder();
text.Append("RUNTIME ").Append(Environment.Version.ToString(3)).Append('\n');
text.Append("ENUM ")
    .Append(string.Join(",", Enum.GetValues<UriHostNameType>().Select(type => $"{type}={(int)type}")))
    .Append('\n');
foreach (var row in rows)
    text.Append(row).Append('\n');
text.Append("ROWS ").Append(rows.Count).Append('\n');
string regenerated = text.ToString();

if (action == "generate")
{
    Directory.CreateDirectory(Path.GetDirectoryName(fixturePath)!);
    File.WriteAllText(fixturePath, regenerated, new UTF8Encoding(false));
    Console.WriteLine($"host names: {rows.Count} rows recorded on .NET {Environment.Version.ToString(3)}");
    return 0;
}

string existing;
try
{
    existing = File.ReadAllText(fixturePath);
}
catch (FileNotFoundException)
{
    Console.Error.WriteLine($"host names: {fixturePath} does not exist; run generate first");
    return 1;
}

if (existing == regenerated)
{
    Console.WriteLine($"host names: {rows.Count} rows verified against .NET {Environment.Version.ToString(3)}");
    return 0;
}

Console.Error.WriteLine("host names differ from the committed recording");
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
    $"the run's runtime is {Environment.Version}; the answers belong to it, "
    + "so a different patch runtime can differ here and the file must be regenerated on the runtime it names");
return 1;

static string Truncate(string line) => line.Length <= 160 ? line : line[..160] + "...";