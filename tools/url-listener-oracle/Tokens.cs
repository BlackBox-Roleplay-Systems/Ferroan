// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The one written rule of the recording: which values a fixture may not carry,
// and what each of them becomes instead.

using System.Text.RegularExpressions;

namespace Ferroan.UrlListenerOracle;

/// <summary>
/// The recording's placeholder rule, applied once to the finished text.
///
/// <para>
/// Three kinds of value in a recording are not the same on the next run, and a
/// fixture that carries one fails for no reason at all:
/// </para>
///
/// <list type="bullet">
/// <item>
/// A UUID the pin made with <c>UUID.Random()</c> — every URL code the script is
/// granted and every inbound request id. These become <c>&lt;CODEn&gt;</c>.
/// </item>
/// <item>
/// A value carrying the wall clock, which at this pin is the <c>Date:</c>
/// header of every answer. These become <c>&lt;DATE&gt;</c>, one token and not
/// a numbered family: a run spans a whole number of seconds that depends on how
/// fast the machine was, so numbering each distinct second would put the
/// machine's speed into the fixture.
/// </item>
/// <item>
/// A port number, wherever it appears after <c>localhost:</c>. The two the
/// recorder bound become <c>&lt;PORT-H&gt;</c> and <c>&lt;PORT-S&gt;</c>; the
/// runner allocates both from the host's dynamic range, so neither is the same
/// on the next run.
/// </item>
/// </list>
///
/// <para>
/// Nothing else is replaced. The two fixed UUIDs the recorder rez's its prim
/// with, the part name, the region name and location, the loopback address and
/// every byte of an answer are the same on every run and stay exactly as they
/// were recorded — which is what makes a one-byte change in an answer a failure
/// rather than a token.
/// </para>
///
/// <para>
/// One thing is put back into an order rather than replaced, and it is not here
/// but in <c>Recorder.OrderHeaders</c>, which runs on an answer's bytes before
/// they are written: the header lines the pin builds from one <c>Hashtable</c> —
/// the <c>X-SecondLife-*</c> group, <c>User-Agent</c> and <c>Accept-CH</c> — are
/// sorted ordinally among the positions they occupy. The rule is the same rule
/// for a value that is not the same on the next run and that cannot become a
/// token, because there is no one value to name: the group has eight members and
/// their order is .NET's per-process string hash seed and not the pin's. Every
/// other header line keeps the order the pin wrote it in.
/// </para>
///
/// <para>
/// A code token's number is the order in which its value first appears in the
/// finished text, so one value keeps one token everywhere and two values never
/// share one. The rule runs in this order — random UUIDs, then dates, then
/// ports — and no token a rule writes can match a later rule's pattern: a token
/// holds no dash, no comma and no second colon, so the three passes cannot
/// change which token a value gets.
/// </para>
///
/// <para>
/// A UUID is recognised as one the pin made at random by its shape and not by
/// its value: version 4 with a variant nibble, which is what <c>UUID.Random()</c>
/// returns and what none of the recorder's own fixed keys is.
/// </para>
/// </summary>
internal sealed class Tokens
{
    /// <summary>A version 4 UUID with a variant nibble: what UUID.Random() returns.</summary>
    private static readonly Regex RandomUuid = new(
        "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    /// <summary>An HTTP date, the only form the pin's answers carry.</summary>
    private static readonly Regex Rfc1123 = new(
        "[A-Z][a-z]{2}, [0-9]{2} [A-Z][a-z]{2} [0-9]{4} [0-9]{2}:[0-9]{2}:[0-9]{2} GMT",
        RegexOptions.CultureInvariant);

    /// <summary>A port number where the granted URL and the script's own view of it carry one.</summary>
    private static readonly Regex Port = new("localhost:[0-9]+", RegexOptions.CultureInvariant);

    private readonly Dictionary<string, string> codes = new(StringComparer.OrdinalIgnoreCase);
    private readonly int httpPort;
    private readonly int httpsPort;
    private int next;

    public Tokens(int httpPort, int httpsPort)
    {
        this.httpPort = httpPort;
        this.httpsPort = httpsPort;
    }

    /// <summary>The finished text with every value the rule names replaced.</summary>
    public string Apply(string text)
    {
        text = RandomUuid.Replace(text, match => Code(match.Value));
        text = Rfc1123.Replace(text, _ => "<DATE>");
        text = Port.Replace(text, match => "localhost:" + PortToken(match.Value["localhost:".Length..]));
        return text;
    }

    private string Code(string uuid)
    {
        if (!codes.TryGetValue(uuid, out string token))
        {
            next++;
            token = "<CODE" + next.ToString(CultureInfo.InvariantCulture) + ">";
            codes[uuid] = token;
        }

        return token;
    }

    private string PortToken(string number)
    {
        if (!int.TryParse(number, NumberStyles.Integer, CultureInfo.InvariantCulture, out int port))
            return number;

        if (port == httpPort)
            return "<PORT-H>";

        if (port == httpsPort)
            return "<PORT-S>";

        // A port the recorder did not bind: not a value the rule names, so it
        // stays as recorded rather than becoming a token nothing would replace.
        return number;
    }
}