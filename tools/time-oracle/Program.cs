// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The .NET runtime values behind the Time row (Q510, P4.G12.13): the wall
// getters' answers at fixed instants, the six-digit truncation cases, the
// Windows zone id's resolution on this host and the TotalRuntime float
// arithmetic in both conversion orders. The pin's lines delegate every one
// of these to the runtime — LSLSystemAPI.cs 1883, 1884, 1913 and 1914 at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a (DateTime.UtcNow's
// ToString forms, (float)TimeOfDay.TotalSeconds and the int cast of
// DateTimeOffset.UtcNow.ToUnixTimeSeconds()), WallclockZone.cs 45-48
// (ConvertTimeFromUtc then Math.Truncate) and RuntimeState.cs 296-300
// (OtherRuntime + ((now - start) / 1000.0f) on UInt64 operands) — so the
// runtime's own answers are the evidence the Rust ports' literals cite.
//
// New Ferroan code; it does not build Tranquillity. WallclockZone is
// internal on the pin, and the four seam-less getters read DateTime.UtcNow
// with no test seam, so the oracle runs the pin's expressions itself; what
// the pin's engine can record is already recorded in
// fixtures/script-oracle/time.txt (the WallclockUtcNow seam's wall
// sections and the script-time section's engine-read TotalRuntime lines),
// and this recording carries the values that recording cannot: the
// tick-level digits the seam instants never carried, the bits themselves,
// the carried-runtime and wrapped spans and the two-order compare.
//
// The program is the committed form of the three scratch probes the row's
// first round ran (docs/found/Q510.md): section "wall" is probe.cs's
// instants loop (its items 2-5) with item 8 and the getters section's
// injected instant, "truncate" is probe2.cs, "runtime" is probe.cs's
// item 6, "order" is probe3.cs's two-order compare, and "winid" and
// "culture" are probe.cs's items 1 and 7.
//
// usage: dotnet run --project tools/time-oracle -- fixtures/time-row/measurements.txt

using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

if (args.Length != 1)
{
    Console.Error.WriteLine("usage: TimeOracle <output.txt>");
    return 2;
}

// The recording is tied to the runtime it was measured on
// (docs/found/Q510.md); any other refuses to overwrite it, the way
// tools/culture-oracle and tools/regex-oracle pin their runtimes.
string description = RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.15", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

// The harness's culture: en-US, which the pin's own harness sets on
// CurrentCulture (Culture.cs 84, which tools/script-oracle mirrors) and
// which the three probes set the same way.
CultureInfo.CurrentCulture = new CultureInfo("en-US", false);

var la = TimeZoneInfo.FindSystemTimeZoneById("America/Los_Angeles");

var wall = new List<string>();
var truncate = new List<string>();
var runtime = new List<string>();
var order = new List<string>();
var winid = new List<string>();
var culture = new List<string>();

// The pin's internal WallclockZone.SecondsSinceMidnight (WallclockZone.cs
// 45-48), transcribed line for line: the class is internal on the pin, so
// the oracle runs the expression itself.
static float TruncateSeconds(DateTimeOffset utc, TimeZoneInfo zone)
{
    DateTime local = zone == null
        ? utc.UtcDateTime
        : TimeZoneInfo.ConvertTimeFromUtc(utc.UtcDateTime, zone);
    return (float)Math.Truncate(local.TimeOfDay.TotalSeconds);
}

// ── wall: probe.cs items 1, 2-5, 7 and 8 ─────────────────────────────────

try
{
    var z = TimeZoneInfo.FindSystemTimeZoneById("Pacific Standard Time");
    winid.Add($"winid: resolved -> {z.Id} base {z.BaseUtcOffset}");
}
catch (Exception e)
{
    winid.Add($"winid: threw {e.GetType().Name}");
}

DateTimeOffset[] instants =
{
    new(2026, 3, 8, 9, 59, 59, TimeSpan.Zero),
    new(2026, 3, 8, 10, 0, 0, TimeSpan.Zero),
    new(2026, 3, 8, 9, 59, 59, 750, TimeSpan.Zero),
    new(2026, 11, 1, 8, 59, 59, TimeSpan.Zero),
    new(2026, 11, 1, 9, 0, 0, TimeSpan.Zero),
    new(2026, 11, 1, 9, 59, 59, TimeSpan.Zero),
    new(2026, 1, 15, 19, 30, 45, 500, TimeSpan.Zero),
    new(2026, 7, 15, 19, 30, 45, TimeSpan.Zero),
    new(2026, 7, 15, 7, 0, 0, TimeSpan.Zero),
    new(2026, 7, 15, 6, 59, 59, 999, TimeSpan.Zero),
};
foreach (var utc in instants)
{
    string date = utc.UtcDateTime.ToString("yyyy-MM-dd");
    string ts = utc.UtcDateTime.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ");
    float gmt = (float)utc.UtcDateTime.TimeOfDay.TotalSeconds;
    int unix = (int)utc.ToUnixTimeSeconds();
    float pac = TruncateSeconds(utc, la);
    float utcZ = TruncateSeconds(utc, null);
    wall.Add(
        $"{utc:O} date={date} ts={ts} "
        + $"gmt={gmt.ToString("R", CultureInfo.InvariantCulture)} unix={unix} "
        + $"la={pac.ToString("R", CultureInfo.InvariantCulture)} "
        + $"utc={utcZ.ToString("R", CultureInfo.InvariantCulture)}");
}

// probe.cs item 7: the two format strings under the invariant and the
// en-US culture — the pin formats with the current culture, and the two
// agree here because neither format carries a culture-sensitive character.
var d = new DateTime(2026, 12, 12, 6, 58, 12, 123, DateTimeKind.Utc);
culture.Add(
    $"inv date={d.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture)} "
    + $"enus date={d.ToString("yyyy-MM-dd", CultureInfo.CurrentCulture)}");
culture.Add(
    $"inv ts={d.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ", CultureInfo.InvariantCulture)} "
    + $"enus ts={d.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ", CultureInfo.CurrentCulture)}");

// probe.cs item 8: the GMT float's bits at the millisecond instant the
// replay's fraction case holds (70245.75). The line carries its instant
// so the recording test can re-drive it; probe.cs printed the bits and
// the value with the instant only in the source.
var gmtMs = new DateTimeOffset(
    new DateTime(2026, 7, 15, 19, 30, 45, 750, DateTimeKind.Utc), TimeSpan.Zero);
float g = (float)gmtMs.UtcDateTime.TimeOfDay.TotalSeconds;
wall.Add(
    $"gmt ms {gmtMs:O} bits={BitConverter.SingleToInt32Bits(g):x8} "
    + $"val={g.ToString("R", CultureInfo.InvariantCulture)}");

// Not one of the probe's ten: the getters section's injected instant
// (2026-03-08T10:00:00.250Z, time_replay.rs's GETTERS_NANOS), measured so
// the four literals the replay holds at it — the timestamp's text, the
// date, the GMT clock with its bits and the Unix seconds — cite a measured
// line and not only the pin's lines' derivation.
var getters = new DateTime(2026, 3, 8, 10, 0, 0, 250, DateTimeKind.Utc);
float gettersGmt = (float)getters.TimeOfDay.TotalSeconds;
wall.Add(
    $"getters ts={getters.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ", CultureInfo.InvariantCulture)} "
    + $"date={getters.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture)} "
    + $"gmt={gettersGmt.ToString("R", CultureInfo.InvariantCulture)} "
    + $"gmtbits={BitConverter.SingleToInt32Bits(gettersGmt):x8} "
    + $"unix={(int)new DateTimeOffset(getters, TimeSpan.Zero).ToUnixTimeSeconds()}");

// ── truncate: probe2.cs, the tick-level digits ────────────────────────────

long[] ticks = { 1_000_000, 1_234_567, 9_999_999, 5_000_000 };
foreach (long t in ticks)
{
    DateTime tick = new DateTime(2026, 7, 15, 19, 30, 45, DateTimeKind.Utc).AddTicks(t);
    string six = tick.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ");
    string seven = tick.ToString("yyyy-MM-ddTHH:mm:ss.fffffffZ");
    string nine = tick.ToString("yyyy-MM-ddTHH:mm:ss.fffffff00Z");
    float tickGmt = (float)tick.TimeOfDay.TotalSeconds;
    truncate.Add(
        $"ticks={t} seven={seven} six={six} padded={nine} "
        + $"gmt={tickGmt.ToString("R", CultureInfo.InvariantCulture)} "
        + $"gmtbits={BitConverter.SingleToInt32Bits(tickGmt):x8}");
}
foreach (long t in ticks)
{
    DateTime local = TimeZoneInfo.ConvertTimeFromUtc(
        new DateTime(2026, 7, 15, 19, 30, 45, DateTimeKind.Utc).AddTicks(t), la);
    float wallSeconds = (float)Math.Truncate(local.TimeOfDay.TotalSeconds);
    truncate.Add(
        $"wall ticks={t} -> {wallSeconds.ToString("R", CultureInfo.InvariantCulture)}");
}

// ── runtime: probe.cs item 6, the pin's float order ───────────────────────

ulong start = 1_000_000;
foreach (ulong now in new ulong[] { 1_000_000, 1_002_500, 1_000_750, 1_090_061, 17_779_717, 18_779_717 })
{
    float other = 0f;
    float t = other + ((now - start) / 1000.0f);
    runtime.Add(
        $"runtime now={now} -> {t.ToString("R", CultureInfo.InvariantCulture)} "
        + $"bits={BitConverter.SingleToInt32Bits(t):x8}");
}
{
    // The carried-runtime case, the shape a state restore takes
    // (SerializedRuntimeState.cs 353-354). The line carries its reading so
    // the recording test can re-drive it; probe.cs printed the value and
    // the bits with the reading only in the source.
    float other = 100.25f;
    float t = other + ((1_002_500ul - start) / 1000.0f);
    runtime.Add(
        $"runtime other=100.25 now=1002500 -> {t.ToString("R", CultureInfo.InvariantCulture)} "
        + $"bits={BitConverter.SingleToInt32Bits(t):x8}");
}

// ── order: probe3.cs, the two float orders side by side ───────────────────

foreach (ulong now in new ulong[] { 1_000_000, 1_002_500, 1_000_750, 1_090_061, 17_779_717, 18_779_717 })
{
    Report(order, "other=0", 0f, now - start);
}
Report(order, "other=100.25", 100.25f, 2_500);
// A backwards clock: the pin's unchecked UInt64 subtraction wraps.
Report(order, "wrap", 0f, unchecked(500_000UL - 1_000_000UL));

var text = new StringBuilder();
text.Append(
    "# The Time row's measured .NET runtime values (Q510, P4.G12.13). Written\n"
    + "# by tools/time-oracle; regenerate with the command in README.md beside\n"
    + "# this file. The pin's lines delegate these to the runtime:\n"
    + "# LSLSystemAPI.cs 1883, 1884, 1913 and 1914, WallclockZone.cs 45-48 and\n"
    + "# RuntimeState.cs 296-300 at the pin below. The values the pin's own\n"
    + "# engine answers are in fixtures/script-oracle/time.txt; the literals in\n"
    + "# crates/ferroan-scripting/src/wallclock.rs, src/runtime.rs and\n"
    + "# crates/ferroan-scene/src/frame/tests/time_replay.rs cite this file.\n"
    + "# Sections: wall — the ten instants' answers, the GMT bit case and\n"
    + "# the getters section's injected instant;\n"
    + "# truncate — the tick-level digits the millisecond instants never\n"
    + "# carried; runtime — the six spans and the carried case in the pin's\n"
    + "# float order; order — the same spans with the f64 order beside them\n"
    + "# and the wrapped span; winid — the Windows zone id on this host;\n"
    + "# culture — the two format strings under both cultures.\n"
    + "#\n");
text.Append("# runtime: ").Append(description).Append('\n');
text.Append("# pin: 7dbaf74dd6d4c520d31875b7e37a31fade29323a\n");
text.Append("# culture: ").Append(CultureInfo.CurrentCulture.DisplayName).Append('\n');
foreach (var (name, lines) in new[]
{
    ("wall", wall),
    ("truncate", truncate),
    ("runtime", runtime),
    ("order", order),
    ("winid", winid),
    ("culture", culture),
})
{
    text.Append("# section ").Append(name).Append('\n');
    foreach (string line in lines)
    {
        text.Append(line).Append('\n');
    }
}

File.WriteAllText(args[0], text.ToString());
Console.Out.Write(text.ToString());
return 0;

static void Report(List<string> order, string what, float other, ulong delta)
{
    // The pin's order: the difference as f32, divided by 1000.0f, added.
    float a = other + ((delta) / 1000.0f);
    // The alternative: the difference as f64, divided, converted once.
    float b = other + (float)((double)delta / 1000.0);
    order.Add(
        $"{what} delta={delta} f32order={a.ToString("R")} "
        + $"bits={BitConverter.SingleToInt32Bits(a):x8} "
        + $"f64order={b.ToString("R")} "
        + $"bits={BitConverter.SingleToInt32Bits(b):x8} "
        + $"same={BitConverter.SingleToInt32Bits(a) == BitConverter.SingleToInt32Bits(b)}");
}