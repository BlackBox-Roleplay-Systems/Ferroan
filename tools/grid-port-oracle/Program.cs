// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The .NET runtime values behind the grid port parse (Q544, P4.G22.1): which
// characters around the digits `int.TryParse` trims at each end, the NUL
// asymmetry, the white space, sign, digit and range cases - each answered
// through the pin's own verdict chain. The pin's line is GridInfo.cs 234 at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a (docs/REFERENCES.md):
//
//     if (!int.TryParse(sport, out tmp) || tmp < 0 || tmp > 65535)
//         return;
//
// `int.TryParse`'s default overload is NumberStyles.Integer, and what its
// white space, sign and NUL handling actually accepts is a runtime question
// the row's scratch probes answered on .NET 10.0.15 under en-US; this program
// is their committed form (docs/found/Q544.md) and writes
// fixtures/grid-port/measurements.txt, which
// crates/ferroan-scene/src/grid_info.rs's port-grammar test reads.
//
// The `flag` section carries the same grammar's digit-count verdicts for the
// llHTTPRequest flag parse (Q372, P4.F3.8): the flag text's parse
// (LSLSystemAPI.cs 15092 at the pin, and the module's walk re-parsing what
// the body accepted) is int.TryParse on script-supplied text with the parse
// alone as its verdict - the i32 range is the only digit refusal, and a digit
// run carries no length rule, so leading zeros never count against it. The
// rows are the Q372 first-pass review's probe's (its log stays in .scratch;
// its verdicts are committed here), and
// crates/ferroan-scene/src/http_request.rs's flag-grammar test re-drives
// every one of them through the production parse.
//
// New Ferroan code; it does not build Tranquillity. The verdict chain above
// is the pin's own line over BCL calls alone - `int.TryParse` and the range
// comparison - so the oracle runs it as transcribed, the way tools/time-oracle
// runs the Time row's; the pin's engine answers the same URIs end to end
// through the script oracle's recording,
// fixtures/script-oracle/grid-info.txt.
//
// usage: dotnet run --project tools/grid-port-oracle -- fixtures/grid-port/measurements.txt

using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

if (args.Length != 1)
{
    Console.Error.WriteLine("usage: GridPortOracle <output.txt>");
    return 2;
}

// The recording is tied to the runtime it was measured on
// (docs/found/Q544.md); any other refuses to overwrite it, the way
// tools/time-oracle and tools/culture-oracle pin theirs.
string description = RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.15", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

// The harness's culture: en-US, which the pin's own harness sets on
// CurrentCulture (Culture.cs 84, which tools/script-oracle mirrors) and
// which the row's probes set the same way.
CultureInfo.CurrentCulture = new CultureInfo("en-US", false);

var sweep = new List<string>();
var ports = new List<string>();
var flags = new List<string>();

// -- sweep: which characters around the digits the parse trims -------------
// The boundary sweep the row's white-space probe ran: every character
// Char.IsWhiteSpace names, plus NUL and the two control separators beside
// them, at each end of "8080".
int[] candidates =
{
    0x00, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x1C, 0x1F, 0x20,
    0x85, 0xA0, 0x1680, 0x2000, 0x2007, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000,
};
foreach (int cp in candidates)
{
    char c = (char)cp;
    int tmp;
    bool lead = int.TryParse(c + "8080", out tmp);
    bool trail = int.TryParse("8080" + c, out tmp);
    sweep.Add($"sweep cp={cp:X4} lead={lead} trail={trail} ws={Char.IsWhiteSpace(c)}");
}

// -- port: the cases, each through the pin's verdict chain -----------------
// The white space and sign cases the row's probes carried (the 8080-based
// set), the NUL asymmetry, the port texts the URI-level test drives
// (the 9000-based set), and the digit and range cases.
string[] portTexts =
{
    " 8080", "8080 ", "\t8080", "8080\t", "  8080  ",
    "   ", " +8080", "- 8080", "+8080", "-8080",
    " 8080 ", "\u00A08080", "8080\u2000", "\u0669\u0660\u0660\u0660", "8o", "0080",
    "8080\0", "\08080", "8080\0\0", "8080 \0", "8080\0 ", "\0 8080", " 8080\0 ",
    " 9000", "9000 ", "\t9000", " +9000",
    "\u00A09000", "9000\u2000", "9000\0", "9000 \0", "9000\0 ",
    "-9000", "- 9000",
    "65535", "65536", "-1", "99999999999", "2147483648",
};
foreach (string sport in portTexts)
{
    int tmp;
    bool parsed = int.TryParse(sport, out tmp);
    bool verdict = parsed && tmp >= 0 && tmp <= 65535;
    ports.Add(
        $"port parsed={parsed} tmp={(parsed ? tmp.ToString(CultureInfo.InvariantCulture) : "-")} "
        + $"verdict={verdict} in={Describe(sport)}");
}

// -- flag: the digit-count rule the flag parse rests on (Q372) -------------
// The flag text's parse is int.TryParse on script-supplied text - the same
// NumberStyles.Integer grammar the sections above record - and the pin's
// flag verdict is the parse alone: LSLSystemAPI.cs 15092 at Pin10, where the
// module's walk re-parses what the body accepted, so the i32 range is the
// only digit refusal and leading zeros never count against it. These are the
// rows the first-pass review's probe measured over the flag call sites; the
// reviewer's own example leads, then the trailing-NUL flag the grammar's
// frame run drives, then the digit-count and range rows.
string[] flagTexts =
{
    "\u000B0",
    "2\0",
    "00000000007",
    "-00000000007",
    "00000000001",
    "0000000000000000000000007",
    "000000002147483647",
    "000000002147483648",
    "2147483647",
    "-2147483648",
    "-2147483649",
    "2147483648",
    "9223372036854775808",
};
foreach (string flag in flagTexts)
{
    int tmp;
    bool parsed = int.TryParse(flag, out tmp);
    flags.Add(
        $"flag parsed={parsed} tmp={(parsed ? tmp.ToString(CultureInfo.InvariantCulture) : "-")} "
        + $"in={Describe(flag)}");
}

var text = new StringBuilder();
text.Append(
    "# The grid port parse's measured .NET runtime values (Q544, P4.G22.1). Written\n"
    + "# by tools/grid-port-oracle; regenerate with the command in README.md beside\n"
    + "# this file. The pin's line delegates these to the runtime: GridInfo.cs 234's\n"
    + "# int.TryParse under NumberStyles.Integer and the pin's own range check\n"
    + "# (tmp < 0 || tmp > 65535) at the pin below. The values the pin's own engine\n"
    + "# answers end to end are in fixtures/script-oracle/grid-info.txt; the\n"
    + "# literals in crates/ferroan-scene/src/grid_info.rs and http_request.rs\n"
    + "# cite this file.\n"
    + "# Sections: sweep - which characters around the digits the parse trims at\n"
    + "# each end, against Char.IsWhiteSpace; port - the white space, NUL, sign,\n"
    + "# digit and range cases, each with the pin's verdict chain's answer; flag -\n"
    + "# the digit-count and range rows the llHTTPRequest flag parse (Q372) rests\n"
    + "# on, each the parse alone's answer.\n"
    + "#\n");
text.Append("# runtime: ").Append(description).Append('\n');
text.Append("# pin: 7dbaf74dd6d4c520d31875b7e37a31fade29323a\n");
text.Append("# culture: ").Append(CultureInfo.CurrentCulture.DisplayName).Append('\n');
text.Append("# section sweep\n");
foreach (string line in sweep)
{
    text.Append(line).Append('\n');
}
text.Append("# section port\n");
foreach (string line in ports)
{
    text.Append(line).Append('\n');
}
text.Append("# section flag\n");
foreach (string line in flags)
{
    text.Append(line).Append('\n');
}

File.WriteAllText(args[0], text.ToString());
Console.Out.Write(text.ToString());
return 0;

static string Describe(string s)
{
    var chars = new StringBuilder("\"");
    foreach (var c in s)
    {
        if (c == '\t')
            chars.Append("\\t");
        else if (c == '\\' || c == '"')
            chars.Append('\\').Append(c);
        else if (c < 32 || c > 126)
            chars.Append($"\\u{(int)c:X4}");
        else
            chars.Append(c);
    }
    return chars.Append('"').ToString();
}