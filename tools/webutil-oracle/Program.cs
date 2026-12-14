// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The wire encoding of the pin's groups change notice, recorded: the answers
// System.Net.WebUtility gives on the installed runtime, per character and over
// the literals the notice's body reaches. The pin's GroupsChangeNotice.cs
// (Addons/OpenSim.Addons.Groups at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a) encodes the notice body with
// WebUtility.UrlEncode (112, the GroupIDs, and 114, the AgentIDs) and decodes
// a received body's values with WebUtility.UrlDecode (124); the port is the
// url_encode/url_decode pair in
// crates/ferroan-services/src/groups/change_notice.rs, which is WebUtility's
// and not System.Web.HttpUtility's — the two differ, and the found record
// (docs/found/Q33f.md) carries the measured differences. This probe was first
// run as a scratch console project on runtime 10.0.15 under SDK 10.0.114, the
// runtime the pin's harness ran on; it is committed here so the recording can
// be re-run when the runtime moves, it refuses any runtime but 10.0.15 the
// way tools/culture-oracle pins its own, and the two encoder tests in
// change_notice.rs re-drive every recorded case through the port. New Ferroan
// code; it does not build Tranquillity.
//
// usage: dotnet run --project tools/webutil-oracle -- fixtures/webutil-encoding/encoding.json

using System.Net;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;

if (args.Length != 1)
{
    Console.Error.WriteLine("usage: WebUtilOracle <output.json>");
    return 2;
}

// The recording is tied to the runtime the notice encoding was measured on
// (docs/found/Q33f.md); any other refuses to overwrite it, the way
// tools/culture-oracle pins its runtime.
string description = RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.15", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

// The encode cases: every ASCII character the body can carry, one at a time —
// the keep set, the space and the escaped bytes are each the recording's own
// line — then the literals the notice's body and the pin's own tests reach:
// the empty text, a two-byte UTF-8 character, the mixed keep/escape line and
// a hypergrid visitor's universal identifier.
var encode = new List<(string Input, string Output)>();
for (int cp = 0x20; cp <= 0x7E; cp++)
{
    string one = char.ConvertFromUtf32(cp);
    encode.Add((one, WebUtility.UrlEncode(one)));
}
foreach (string literal in new[]
{
    "",
    "é",
    "A-B_C.D~E!F(G)H*I'J",
    "uuid;http://grid.example:8002/;Visiting Person",
})
{
    encode.Add((literal, WebUtility.UrlEncode(literal)));
}

// The decode cases the probe measured: `+` is a space, `%XX` in either hex
// case, an escape that is not two hex digits staying literal with the scan
// continuing after it, the lossy UTF-8 decode of invalid sequences, the NUL
// byte, and the round trip of the encoded visitor identifier.
string[] decodeInputs =
{
    "a%2Cb",
    "a+b",
    "a%2cb",
    "%zz",
    "%",
    "%2",
    "%%41",
    "x%y",
    "%C3",
    "%FF%FE",
    "%c3%a9",
    "a%00b",
    "",
    "uuid%3Bhttp%3A%2F%2Fgrid.example%3A8002%2F%3BVisiting+Person",
};
var decode = new List<(string Input, string Output)>();
foreach (string input in decodeInputs)
{
    decode.Add((input, WebUtility.UrlDecode(input)));
}

var document = new JsonObject
{
    ["pin"] = "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
    ["mode"] = "webutil-encoding",
    ["runtime"] = description,
    [
        "method"
    ] = "System.Net.WebUtility.UrlEncode per character over U+0020..U+007E and the recorded literals, and UrlDecode over the recorded cases, on the installed runtime; the pin calls both at GroupsChangeNotice.cs 112, 114 and 124.",
    ["encode"] = Cases(encode),
    ["decode"] = Cases(decode),
};
File.WriteAllText(
    args[0],
    document.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n"
);
Console.Error.WriteLine(
    $"wrote {args[0]}: {encode.Count} encode and {decode.Count} decode cases on {description}"
);
return 0;

static JsonArray Cases(List<(string Input, string Output)> cases)
{
    var array = new JsonArray();
    foreach ((string input, string output) in cases)
    {
        array.Add(new JsonObject { ["input"] = input, ["output"] = output });
    }
    return array;
}