// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The parsers the offline IM path calls on text from outside, run on the pinned
// runtime: OpenMetaverse's UUID and Vector3, System.Guid, byte.Parse,
// UInt32.Parse, bool.Parse and OpenMetaverse.Utils.HexStringToBytes. Their
// sources are not in the reference checkout (OpenMetaverse arrives as a package)
// and their acceptance is not documented at the pin, so every rule the Rust port
// claims is recorded here from the runtime itself rather than assumed.
//
// stdout is one JSON object: the pin, and for each input the value the pinned
// call produces or the exception type it throws.

using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Xml;
using System.Xml.Serialization;
using OpenMetaverse;
using OpenSim.Framework;

static class Parsers
{
    // The UUID forms the two calls see. OpenMetaverse's UUID is the GET and
    // DELETE principal; System.Guid is the STORE form's FromAgentID, ToAgentID,
    // SessionID and RegionID, and the two are not the same parser.
    static readonly string[] UuidInputs =
    {
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "BBBBBBBB-BBBB-4BBB-8BBB-BBBBBBBBBBBB",
        "bbbbbbbbbbbbaaaa-4aaa-8aaa-aaaaaaaaaaaa",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "{bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb}",
        "(bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb)",
        "BbBbBbBb-BbBb-4BbB-8BbB-BbBbBbBbBbBb",
        "uuid:bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "  bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb  ",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb ",
        " bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb-",
        "-bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "bbbbbbbbbbbb4bbb8bbbabbbbbbbbbbbbb",
        "not-a-uuid",
        "",
        "   ",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbbb",
        "gggggggg-gggg-4ggg-8ggg-gggggggggggg",
        "00000000-0000-0000-0000-000000000000",
    };

    // The Position form field. The first three are what a region sends; the rest
    // are the boundaries the port has to answer for, including the two the float
    // text differs on (Rust expands 1e20 where .NET writes an exponent).
    static readonly string[] PositionInputs =
    {
        "0,0,0",
        "1.5,-2.25,3",
        "<0, 0, 0>",
        "<1.5, -2.25, 3>",
        "<1E+20, 0, -0.5>",
        " 1 , 2 , 3 ",
        "1,2",
        "1,2,3,4",
        "1;2;3",
        "",
        "   ",
        "abc",
        "1,2,abc",
        "1e20,0,-0.5",
        "-1e-8,0,0",
        "0.1,0.2,0.3",
        "3.4028235e38,0,0",
        "Infinity,0,0",
        "NaN,0,0",
        "+1,+2,+3",
        "0x1,0,0",
    };

    // The STORE form's numbers and boolean. `byte.Parse` and `UInt32.Parse`
    // differ from a Rust integer parse on white space, on a sign and on a
    // decimal point, so each side of every rule is recorded.
    static readonly string[] NumberInputs =
    {
        "0", "1", "255", "256", "-1", "+5", " 5 ", "5 ", " 5", "05", "5.0", "1e2",
        "0x5", "", "   ", "999", "2147483647", "2147483648", "4294967295",
        "4294967296", "-0", "1.5",
    };

    static readonly string[] BoolInputs =
    {
        "true", "True", "TRUE", "tRue", "false", "False", "FALSE", "1", "0",
        "yes", "no", "", " true ", "True ",
    };

    // BinaryBucket. `Utils.HexStringToBytes(text, true)` is the pin's call; the
    // odd-length, non-hex and white-space rules are not documented at the pin.
    static readonly string[] HexInputs =
    {
        "", "0a0b0c", "0A0B0C", "abc", "zz", " 0a 0b ", "0a0b0c ", " 0a0b0c",
        "0a-0b", "0x0a0b0c", "\t0a0b0c\n", "0a0b0c0d0e0f",
    };

    // The reply direction of `BinaryBucket`. `OfflineIMDataUtils.GridInstantMessage`
    // calls `Utils.BytesToHexString(im.binaryBucket, im.binaryBucket.Length, null)`
    // for the key of a `METHOD=GET` reply, which is a different text from the one
    // `Utils.HexStringToBytes` reads and from the base64 the stored document
    // carries. The shipped build is a NuGet package, so what it writes is
    // recorded by running it.
    static readonly byte[][] BucketBytes =
    {
        [], [0xAB], [0x0A, 0x0B], [0x01, 0x02, 0x03], [0x00], [0xFF],
        [0x00, 0x00, 0xFF, 0x10], [0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0xFF],
    };

    // The three values `Vector3.Parse` refuses but a stored Message can still
    // carry, because a C# region writes them and reads them back through the
    // serializer rather than through `Parse`.
    static readonly (string Name, float Value)[] SpecialValues =
    {
        ("NaN", float.NaN),
        ("Infinity", float.PositiveInfinity),
        ("-Infinity", float.NegativeInfinity),
    };

    // The axis text `XmlSerializer` reads back into `Position.X`. The first
    // three are the spellings the serializer writes for the values above; the
    // next six probe the sign and the casing of a special value, which is where
    // the serializer's grammar part company with `Vector3.Parse`'s; the rest are
    // the general-format spellings of probed positions, an overflow to infinity,
    // a hex text, and the empty text an absent axis leaves.
    static readonly string[] AxisTexts =
    {
        "INF", "-INF", "NaN", "Infinity", "-Infinity", "inf",
        "+INF", "+Infinity", "-NaN", "NAN", "nan", "0x1",
        "1E+20", "-1E-08", "3.4028235E+38", "1e40", "0.1", "-0.5", "", " 1 ",
    };

    public static int Run(string action, string pin, string path)
    {
        var parsers = new JsonObject();
        parsers["uuid"] = UuidCases();
        parsers["guid"] = GuidCases();
        parsers["byte"] = NumberCases(NumberKind.Byte);
        parsers["uint32"] = NumberCases(NumberKind.UInt32);
        parsers["bool"] = BoolCases();
        parsers["position"] = PositionCases();
        parsers["special"] = SpecialCases();
        parsers["axis"] = AxisCases();
        parsers["hex"] = HexCases();
        parsers["bucket-text"] = BucketTextCases();

        var document = new JsonObject
        {
            ["pin"] = pin,
            ["parsers"] = parsers,
        };
        string json = JsonSerializer.Serialize(
            document,
            new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";

        if (action == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else if (action != "verify" || File.ReadAllText(path).ReplaceLineEndings("\n") != json)
        {
            throw new InvalidOperationException("offline IM parser observations differ");
        }
        Console.WriteLine("offlineim: parsers " + action + " against " + pin);
        return 0;
    }

    static JsonArray UuidCases()
    {
        var array = new JsonArray();
        foreach (string input in UuidInputs)
        {
            var entry = new JsonObject { ["input"] = input };
            try
            {
                entry["parsed"] = new UUID(input).ToString();
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            entry["try_parse"] = UUID.TryParse(input, out UUID result)
                ? result.ToString()
                : "false";
            array.Add(entry);
        }
        return array;
    }

    static JsonArray GuidCases()
    {
        var array = new JsonArray();
        foreach (string input in UuidInputs)
        {
            var entry = new JsonObject { ["input"] = input };
            try
            {
                entry["parsed"] = new Guid(input).ToString();
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        return array;
    }

    enum NumberKind
    {
        Byte,
        UInt32,
    }

    static JsonArray NumberCases(NumberKind kind)
    {
        var array = new JsonArray();
        foreach (string input in NumberInputs)
        {
            var entry = new JsonObject { ["input"] = input };
            try
            {
                entry["parsed"] = kind == NumberKind.Byte
                    ? byte.Parse(input).ToString()
                    : UInt32.Parse(input).ToString();
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        return array;
    }

    static JsonArray BoolCases()
    {
        var array = new JsonArray();
        foreach (string input in BoolInputs)
        {
            var entry = new JsonObject { ["input"] = input };
            try
            {
                entry["parsed"] = bool.Parse(input) ? "True" : "False";
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        return array;
    }

    static JsonArray PositionCases()
    {
        var array = new JsonArray();
        foreach (string input in PositionInputs)
        {
            var entry = new JsonObject { ["input"] = input };
            Vector3 position;
            try
            {
                position = Vector3.Parse(input);
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
                array.Add(entry);
                continue;
            }
            // The reply carries Vector3.ToString(); the stored column carries the
            // serializer's text for the same three floats, and the two are not
            // the same formatting.
            entry["text"] = position.ToString();
            entry["xml"] = PositionXml(position);
            array.Add(entry);
        }
        return array;
    }

    static string PositionXml(Vector3 position)
    {
        var message = new GridInstantMessage { Position = position };
        using var stream = new MemoryStream();
        using (XmlWriter writer = Writer(stream))
        {
            new XmlSerializer(typeof(GridInstantMessage)).Serialize(writer, message);
            writer.Flush();
        }
        string xml = Util.UTF8NoBomEncoding.GetString(stream.ToArray());
        int at = xml.IndexOf("<Position>", StringComparison.Ordinal);
        int end = xml.IndexOf("</Position>", StringComparison.Ordinal);
        if (at < 0 || end < 0)
            return xml;
        return xml[at..(end + "</Position>".Length)];
    }

    static XmlWriter Writer(Stream stream) =>
        XmlWriter.Create(stream, new XmlWriterSettings
        {
            Encoding = Util.UTF8NoBomEncoding,
            Indent = false,
        });

    static JsonArray SpecialCases()
    {
        var array = new JsonArray();
        foreach ((string name, float value) in SpecialValues)
        {
            var entry = new JsonObject { ["name"] = name };
            var position = new Vector3(value, 0f, 0f);
            entry["text"] = position.ToString();
            entry["xml"] = PositionXml(position);
            array.Add(entry);
        }
        return array;
    }

    /// What the serializer hands `decode` for one `<X>` text: the float it
    /// produces, or the exception it throws. A stored Message from a C# region
    /// reaches the port only through this path, never through `Vector3.Parse`.
    static JsonArray AxisCases()
    {
        var array = new JsonArray();
        foreach (string text in AxisTexts)
        {
            var entry = new JsonObject { ["input"] = text };
            string document =
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>"
                + "<GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\""
                + " xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">"
                + "<Position><X>" + text + "</X><Y>0</Y><Z>0</Z></Position>"
                + "</GridInstantMessage>";
            try
            {
                var message = new GridInstantMessage();
                using var stream = new MemoryStream(Util.UTF8NoBomEncoding.GetBytes(document));
                var read = (GridInstantMessage)new XmlSerializer(typeof(GridInstantMessage)).Deserialize(stream);
                entry["value"] = read.Position.X.ToString("R", CultureInfo.InvariantCulture);
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        return array;
    }

    static JsonArray HexCases()
    {
        var array = new JsonArray();
        foreach (string input in HexInputs)
        {
            var entry = new JsonObject { ["input"] = input };
            try
            {
                entry["bytes"] = Convert.ToHexString(Utils.HexStringToBytes(input, true));
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        return array;
    }

    static JsonArray BucketTextCases()
    {
        var array = new JsonArray();
        foreach (byte[] bytes in BucketBytes)
        {
            var entry = new JsonObject { ["bytes"] = Convert.ToHexString(bytes) };
            entry["text"] = Utils.BytesToHexString(bytes, bytes.Length, null);
            array.Add(entry);
        }
        return array;
    }
}