// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The bytes the pin's caps event queue carries for a land stat report, recorded
// from the assembly that writes them.
//
// `LLClientView.SendLandStatReply` (`Source/OpenSim.Region.ClientStack.LindenUDP/
// LLClientView.cs` 3611-3688 at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) asks the scene for an `IEventQueue`
// (3612) and, while that is not null, builds the `LandStatReply` element with the
// `LLSDxmlEncode2` Add* family (3641-3686) and enqueues it (3686). The
// `LandStatReplyPacket` at 3613-3637 is the `if`'s body and not this element's.
// The rows are `LandStatReportItem`s (`Source/OpenSim.Framework/
// LandStatReportItem.cs`), and their field types decide which `AddElem` overload
// each figure takes: five are `uint` and write `<binary>` over four big-endian
// bytes, the three positions and the score are `float` and write
// `Single.ToString(InvariantCulture)`, `Urls` is an `int`, and `Bytes` is an `int`
// the encoder casts to a `float` at 3678. This oracle runs the assembly over the
// row shapes and writes each case's exact bytes to the fixture the ferroan-scene
// tests read.
//
// It does not run Ferroan, builds no Tranquillity source and needs no pin
// checkout: the package version is the whole stack. What it transcribes is
// `SendLandStatReply`'s own Add* sequence — `StartEvent` and `EndEventToBytes`
// (`EventQueueGetHandlers.cs` 48-56 and 68-73) around the `RequestData` array and
// map (3643-3647), the `lsrpia.Length > 0` test (3649), the `ReportData` loop
// (3651-3667) and the `DataExtended` loop (3669-3683) — and the element order, the
// key names and the branch test are read off that source, not off the assembly.
// Ordinary `cargo xtask check` does not run it.
using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenMetaverse.StructuredData;

string version = typeof(LLSDxmlEncode2).Assembly.GetName().Version?.ToString() ?? "?";
if (version != "1.2.0.0")
{
    Console.Error.WriteLine(
        $"structured-data {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse.StructuredData 1.2.9)");
    return 1;
}

if (args.Length < 1)
{
    Console.Error.WriteLine("usage: LandStatOracle <output-directory>");
    return 1;
}

// The owner and task ids the rows carry, in the seeded-uuid shape
// fixtures/group-memberships/seed.sql uses, and the six cases. `empty-reply` is
// the unknown type's answer, which carries report type 2 and no rows
// (`EstateManagementModule.cs` 1935-1936), and the rest the report itself (2091).
// `zero-nil-empty` is an encoder input and not a reply the pin sends: report type
// 1 is the colliders report 1929-1933 delegates and which the handler answers with
// no rows, and the empty merged figure's own answer at 1981-1986 carries the
// literal 0 and an empty array. The case is there for the four empty rules.
UUID owner = new("00000000-0000-0000-0000-000000000009");
UUID task = new("00000000-0000-0000-0000-000000000007");
UUID other = new("00000000-0000-0000-0000-00000000000a");

Case[] cases =
{
    new("empty-reply", 2, 0, []),
    new(
        "fractional-row",
        0,
        1,
        [
            new(
                128.3f,
                256.7f,
                30.125f,
                "Ada Lovelace",
                owner,
                0.1f,
                task,
                1,
                "Widget",
                4096,
                3,
                1_700_000_001,
                "Home"
            ),
        ]
    ),
    new(
        "zero-nil-empty",
        1,
        0,
        [new(0f, 0f, 0f, "", UUID.Zero, 0f, UUID.Zero, 0, "", 0, 0, 0, "")]
    ),
    new(
        "flags-above-int-max",
        0,
        0x8000_0001,
        [
            new(
                1f,
                2f,
                3f,
                "A",
                other,
                5f,
                task,
                0x8000_0001,
                "B",
                8,
                2,
                0x8000_0001,
                "P"
            ),
        ]
    ),
    new(
        "wide-size",
        0,
        0,
        [
            // 16777217 is 2^24 + 1, past the point where an `int` stops being
            // exact as a `float`, so the cast at 3678 rounds it and the element
            // carries the rounded value and not the byte count; `Urls` at
            // `int.MaxValue` is the one figure that stays an integer at its own
            // width's ceiling.
            new(4f, 5f, 6f, "C", owner, 7f, task, 9, "D", 16_777_217, int.MaxValue, 10, "E"),
        ]
    ),
    new(
        "ties",
        0,
        0,
        [
            // The two figures Q754 measured against the pin's `Single.ToString`
            // tie rule. Bits `0x43000003` is exactly 128.0000457763671875, where
            // both `128.00004` and `128.00005` read back as it and the assembly
            // keeps the nearer one; bits `0x43000400` is exactly 128.015625, an
            // exact decimal midpoint, where .NET keeps the even final digit.
            // Neither is a position this element can carry in practice and both
            // are scores a long-running script can reach.
            new(
                1f,
                2f,
                3f,
                "Tie",
                owner,
                BitConverter.Int32BitsToSingle(0x4300_0003),
                task,
                11,
                "U",
                12,
                1,
                13,
                "V"
            ),
            new(
                1f,
                2f,
                3f,
                "Tie",
                other,
                BitConverter.Int32BitsToSingle(0x4300_0400),
                task,
                12,
                "V",
                12,
                1,
                13,
                "W"
            ),
        ]
    ),
};

Directory.CreateDirectory(args[0]);
string path = Path.Combine(args[0], "events.txt");
using (var writer = new StreamWriter(
           File.Open(path, FileMode.Create, FileAccess.Write, FileShare.Read),
           new UTF8Encoding(encoderShouldEmitUTF8Identifier: false)))
{
    // Explicit LF rather than WriteLine: Environment.NewLine is CRLF on Windows,
    // which a fixture regenerated there would carry into every line the client's
    // helper compares against the env-line prefix, as tools/group-event-oracle
    // does for the same reason.
    writer.Write($"env structured-data={version}\n");
    foreach (Case item in cases)
    {
        byte[] bytes = Encode(item.ReportType, item.RequestFlags, item.Rows);
        string outHex = bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);
        writer.Write(
            $"case {item.Name} in={Canonical(item.ReportType, item.RequestFlags, item.Rows)} out={outHex}\n"
        );
    }
}
Console.WriteLine($"wrote {path}: {cases.Length} cases, structured-data {version}");

return 0;

// `LLClientView.SendLandStatReply` 3641-3686 between `StartEvent` (48-56) and
// `EndEventToBytes` (68-73), transcribed call for call.
static byte[] Encode(uint reportType, uint requestFlags, Row[] rows)
{
    osUTF8 sb = OSUTF8Cached.Acquire();
    // StartEvent (48-56).
    LLSDxmlEncode2.AddMap(sb);
    LLSDxmlEncode2.AddElem("message", "LandStatReply", sb);
    LLSDxmlEncode2.AddMap("body", sb);

    // 3643-3647: `AddArrayAndMap` opens the array and the map with one call and
    // `AddEndMapAndArray` closes both, so the header is an array of one map.
    // `TotalObjectCount` is the row count (3646) and not the caller's
    // `resultCount`, which 3611 takes and the element never writes.
    LLSDxmlEncode2.AddArrayAndMap("RequestData", sb);
    LLSDxmlEncode2.AddElem("ReportType", reportType, sb);
    LLSDxmlEncode2.AddElem("RequestFlags", requestFlags, sb);
    LLSDxmlEncode2.AddElem("TotalObjectCount", (uint)rows.Length, sb);
    LLSDxmlEncode2.AddEndMapAndArray(sb);

    if (rows.Length > 0)
    {
        // 3651-3667.
        LLSDxmlEncode2.AddArray("ReportData", sb);
        foreach (Row item in rows)
        {
            LLSDxmlEncode2.AddMap(sb);
            LLSDxmlEncode2.AddElem("LocationX", item.LocationX, sb);
            LLSDxmlEncode2.AddElem("LocationY", item.LocationY, sb);
            LLSDxmlEncode2.AddElem("LocationZ", item.LocationZ, sb);
            LLSDxmlEncode2.AddElem("OwnerName", item.OwnerName, sb);
            LLSDxmlEncode2.AddElem("Score", item.Score, sb);
            LLSDxmlEncode2.AddElem("TaskID", item.TaskID, sb);
            LLSDxmlEncode2.AddElem("TaskLocalID", item.TaskLocalID, sb);
            LLSDxmlEncode2.AddElem("TaskName", item.TaskName, sb);
            LLSDxmlEncode2.AddEndMap(sb);
        }
        LLSDxmlEncode2.AddEndArray(sb);

        // 3669-3683. `MonoScore` is the literal `0.0f` (3674) and `Size` the
        // byte count cast to a `float` (3678).
        LLSDxmlEncode2.AddArray("DataExtended", sb);
        foreach (Row item in rows)
        {
            LLSDxmlEncode2.AddMap(sb);
            LLSDxmlEncode2.AddElem("MonoScore", 0.0f, sb);
            LLSDxmlEncode2.AddElem("OwnerID", item.OwnerID, sb);
            LLSDxmlEncode2.AddElem("ParcelName", item.Parcel, sb);
            LLSDxmlEncode2.AddElem("PublicURLs", item.Urls, sb);
            LLSDxmlEncode2.AddElem("Size", (float)item.Bytes, sb);
            LLSDxmlEncode2.AddElem("TimeStamp", item.Time, sb);
            LLSDxmlEncode2.AddEndMap(sb);
        }
        LLSDxmlEncode2.AddEndArray(sb);
    }

    // EndEventToBytes (68-73).
    LLSDxmlEncode2.AddEndMap(sb); // close body
    LLSDxmlEncode2.AddEndMap(sb); // close event
    return OSUTF8Cached.GetArrayAndRelease(sb);
}

// The case's input in the form the Rust tests rebuild: the report type and the
// request flags as decimals, then one `|`-separated row of thirteen
// comma-separated fields in `LandStatReportItem`'s own field order — the three
// positions and the score as the eight uppercase hex digits of their `float`
// bits, the two ids as 32 hex digits, `TaskLocalID`, `Bytes`, `Urls` and `Time`
// as decimals, and the three names as UTF-8 hex (`-` when empty). The bits are
// what the float is and not a decimal spelling of it, so `0.1f` cannot be
// recorded as a text that a reader would have to guess the width of. Every hex
// is uppercase and separator-free, as the output hex is, so the file is plain
// ASCII to git and grep. The tests compare this string against the rows they feed
// before comparing the bytes, so no case answers for a different input.
static string Canonical(uint reportType, uint requestFlags, Row[] rows)
{
    var text = new StringBuilder();
    text.Append(reportType.ToString(CultureInfo.InvariantCulture)).Append(',');
    text.Append(requestFlags.ToString(CultureInfo.InvariantCulture));
    foreach (Row item in rows)
    {
        text.Append('|');
        text.Append(Bits(item.LocationX)).Append(',');
        text.Append(Bits(item.LocationY)).Append(',');
        text.Append(Bits(item.LocationZ)).Append(',');
        text.Append(Hex(item.OwnerName)).Append(',');
        text.Append(Hex32(item.OwnerID)).Append(',');
        text.Append(Bits(item.Score)).Append(',');
        text.Append(Hex32(item.TaskID)).Append(',');
        text.Append(item.TaskLocalID.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(Hex(item.TaskName)).Append(',');
        text.Append(item.Bytes.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(item.Urls.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(item.Time.ToString(CultureInfo.InvariantCulture)).Append(',');
        text.Append(Hex(item.Parcel));
    }
    return text.ToString();
}

// A `float` as the eight hex digits of its own bits, which is what the Rust side
// feeds to `f32::from_bits` and what makes a recorded score exact.
static string Bits(float value) => BitConverter.SingleToUInt32Bits(value).ToString("X8");

// A name as its UTF-8 bytes in uppercase hex, or `-` when it is empty, so the
// empty string and a name of one NUL are not the same field.
static string Hex(string value)
{
    byte[] bytes = Encoding.UTF8.GetBytes(value);
    return bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);
}

// `UUID` takes no format string on `ToString`, so the separator-free 32 digits
// come from its dashed form with the dashes removed. The length is checked so a
// future assembly's own form fails here rather than recording a shorter input.
static string Hex32(UUID value)
{
    string hex = value.ToString().Replace("-", "");
    if (hex.Length != 32)
    {
        throw new FormatException($"UUID {value} printed {hex.Length} digits, not 32");
    }
    return hex.ToUpperInvariant();
}

// The record's field types and their order are `LandStatReportItem`'s own, which
// is what decides the `AddElem` overload each figure takes at 3656-3679: a
// `uint` for the two local ids and the timestamp, a `float` for the three
// positions and the score, an `int` for the byte count and the url count.
sealed record Row(
    float LocationX,
    float LocationY,
    float LocationZ,
    string OwnerName,
    UUID OwnerID,
    float Score,
    UUID TaskID,
    uint TaskLocalID,
    string TaskName,
    int Bytes,
    int Urls,
    uint Time,
    string Parcel
);

sealed record Case(string Name, uint ReportType, uint RequestFlags, Row[] Rows);
