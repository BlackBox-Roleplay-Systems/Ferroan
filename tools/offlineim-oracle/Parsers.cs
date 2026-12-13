// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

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
        // The same two trim rules, against the parser the STORE form's three
        // identifier fields go through. The entries above carry only U+0020.
        "\u0000bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb\u0000",
        "\u0085bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "\u00A0bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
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
        // The padding matrix the float parsers' own recording needs: the
        // Unicode white space `str::trim` takes and the pinned number
        // parsers' ASCII set may differ on, and the NUL shapes the integer
        // recording settled. Each case pads one component of the three.
        "\u00851,0,0",
        "1,\u00A00,0",
        "1,2,\u20003",
        "\u30001,0,0",
        "1\u00A0,0,0",
        "1,0,0\u0085",
        "\t1,0,0",
        "1 ,\t2 ,\r3",
        "1\u0000,0,0",
        "\u00001,0,0",
        "1 \u0000,0,0",
        "1\u0000 ,0,0",
        "\u00011,0,0",
    };

    // The STORE form's numbers and boolean. `byte.Parse` and `UInt32.Parse`
    // differ from a Rust integer parse on white space, on a sign and on a
    // decimal point, so each side of every rule is recorded.
    static readonly string[] NumberInputs =
    {
        "0", "1", "255", "256", "-1", "+5", " 5 ", "5 ", " 5", "05", "5.0", "1e2",
        "0x5", "", "   ", "999", "2147483647", "2147483648", "4294967295",
        "4294967296", "-0", "1.5",
        // The padding matrix the self-review of 11 December asked for: both
        // white-space classes and NUL in every position and order the
        // seventeenth pass's five samples could not decide, for
        // `byte.Parse` and `UInt32.Parse` together. The two integer parsers
        // now take exactly the rule these verdicts record, and
        // `numbers_match_the_pin` replays them.
        "\t5", "\n5", "\u000B5", "\u000C5", "\r5",
        "\u00855", "\u00A05", "\u20005", "\u30005",
        "\u00015", "\u00085", "\u001F5", "\u00005", "\u0000\u00005",
        "5\t", "5\n", "5\u000B", "5\u000C", "5\r",
        "5\u0085", "5\u00A0", "5\u2000", "5\u3000",
        "5\u0001", "5\u0008", "5\u001F", "5\u0000", "5\u0000\u0000",
        "5 \u0000", "5\u0000 ", "\t5\u0000", " 5 \u0000", "5\t\u0000",
        "+5\u0000", "-0\u0000", "5\u0000x", "\u0000+5", " \u00005",
    };

    // The padding the two trim rules do not agree about. .NET trims every
    // character at or below U+0020 and Rust's `str::trim` trims Unicode white
    // space, so U+0000 to U+0008 and U+000E to U+001F are padding for one and
    // not the other, while U+0085 and U+00A0 are the reverse. The fourteen
    // inputs above carry only U+0020, so nothing recorded told the two apart.
    static readonly string[] BoolInputs =
    {
        "true", "True", "TRUE", "tRue", "false", "False", "FALSE", "1", "0",
        "yes", "no", "", " true ", "True ",
        "\u0000true", "true\u0000", "\u0001true", "\u001Ffalse", "\u0008true",
        "\u0085true", "\u00A0true",
        // The rest of what Rust's `str::trim` takes, and NUL twice and in
        // both orders beside a space, so the rule is fitted to more than the
        // one character the lesson names.
        "\u0009true", "\u000Atrue", "\u000D\u000Afalse", "\u000Btrue",
        "\u2000true", "\u3000true", "\u0000\u0000true", "true\u0000 ",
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
        // The serializer's axis read, in the legal XML characters only: a
        // document cannot carry NUL or the other controls to its float
        // layer, so this group records the white space the two trim sets
        // may disagree on and `decode`'s document path replays each one.
        "\u00851", "1\u0085", "\u00A01", "1\u00A0", "\u20001", "1\u3000", "\t1", "1\r",
    };

    // Stored documents whose field holds a child element. The first, fifth and
    // seventh are controls the serializer reads, so a refusal cannot be the
    // answer to all of them. The rest put a child under a string, a byte, a
    // byte array and the position, at one and two levels deep, and three put a
    // child beside or inside the position's own elements: an unknown one is
    // skipped, a wrapped axis value is not text. The thirteenth and fourteenth
    // are not about a child at all but about an element written twice, the one
    // shape this group did not reach: `decode` keeps the first occurrence of a
    // field at depth two and the first of an axis at depth three, which is what
    // the recording says the serializer does with both. The last two are the
    // namespaced pair the second self-review pass of 11 December asked for: the
    // serializer's members carry no namespace, so a namespaced `<m:message>` or
    // `<m:X>` is an element it has no member for and skips with its subtree,
    // while `decode` read these by local name alone. The prefixes are declared
    // inline so the documents stay well-formed and the recording carries the
    // namespace mismatch and not a parse error.
    static readonly string[] NestedDocuments =
    {
        "<message>first</message>",
        "<message><b>x</b></message>",
        "<message>a<b/>c</message>",
        "<message><a><b>x</b></a></message>",
        "<fromAgentName>Sender</fromAgentName>",
        "<fromAgentName><b>x</b></fromAgentName>",
        "<dialog>0</dialog>",
        "<dialog><b>0</b></dialog>",
        "<binaryBucket><b>x</b></binaryBucket>",
        "<Position><X>1</X><Y>0</Y><Z>0</Z><W>2</W></Position>",
        "<Position><X><b>1</b></X><Y>0</Y><Z>0</Z></Position>",
        "<Position><X>1</X><Unknown><b>2</b></Unknown><Y>0</Y><Z>0</Z></Position>",
        "<Position><X>1</X><X>2</X><Y>0</Y><Z>0</Z></Position>",
        "<message>first</message><message>second</message>",
        "<m:message xmlns:m=\"urn:offlineim-probe\">x</m:message>",
        "<Position><m:X xmlns:m=\"urn:offlineim-probe\">1</m:X><Y>0</Y><Z>0</Z></Position>",
    };

    // The unknown subtrees `decode` skips, nested to and past the depth the
    // port's `MAX_XML_DEPTH` rule would bound. The sixth self-review pass
    // assumed the pinned reader's quotas refuse a skipped subtree past that
    // depth; the recording refutes it - `XmlSerializer.Deserialize`, the call
    // `GetMessages` itself makes, reads every one of them, so no flip falls at
    // any depth probed and the port's unbounded skip path is the reference
    // behavior. Children nested one inside the next put the innermost element
    // at depth 2 + children: 61 to 64 bracket the port's rule at depths 63 to
    // 66, 200 and 2000 stand far past it, and the `Position` document walks
    // the depth three route an unknown child of `Position` takes, innermost at
    // depth 66. Each carries a readable `<message>` after the subtree, so an
    // accepted case records what the read delivers; a refused one would record
    // the exception the quota throws.
    static readonly string[] DeepDocuments =
    {
        DeepNest(61),
        DeepNest(62),
        DeepNest(63),
        DeepNest(64),
        DeepNestPosition(63),
        DeepNest(200),
        DeepNest(2000),
    };

    // One unknown depth two element with `children` elements nested one inside
    // the next, then a readable field: the innermost sits at depth 2 + children.
    static string DeepNest(int children) =>
        Nest("<unknown>", "</unknown>", children) + "<message>deep</message>";

    // The depth three route: an unknown child of `Position` with `children`
    // elements nested inside it, so the innermost sits at depth 3 + children.
    static string DeepNestPosition(int children) =>
        "<Position><X>1</X>"
        + Nest("<Unknown>", "</Unknown>", children)
        + "</Position><message>deep</message>";

    // `children` `<a>` elements nested one inside the next inside the one pair
    // of tags. Siblings would all sit at one depth and record nothing about
    // the quota; the nesting is the point of the group.
    static string Nest(string openTag, string closeTag, int children)
    {
        string open = "";
        string close = "";
        for (int i = 0; i < children; i++)
        {
            open += "<a>";
            close += "</a>";
        }
        return openTag + open + close + closeTag;
    }

    // The code points and the texts the pinned writer refuses, normalizes and
    // passes through, in the two fields a STORE form carries arbitrary text in.
    // `XmlWriterSettings.CheckCharacters` is true unless a caller sets it and
    // `StoreMessage` sets only the encoding on it (`OfflineIMService.cs`
    // 138-141), so the writer throws inside `XmlSerializer.Serialize` on a
    // character XML 1.0 does not allow, and normalizes a line end rather than
    // escaping it. The codes are the edges of the XML 1.0 `Char` production —
    // `#x9 | #xA | #xD | [#x20-#xD7FF] | [#xE000-#xFFFD] | [#x10000-#x10FFFF]` —
    // with DEL and the two code points above the last valid one beside it, so a
    // range that is the production and not a list of what was probed is what the
    // recording shows. A surrogate pair cannot be probed: a C# string holds a
    // surrogate only as half of one, and neither half is a valid `Char`.
    static readonly int[] WriterCodes =
    {
        0x0, 0x1, 0x7, 0x8, 0x9, 0xA, 0xB, 0xC, 0xD, 0xE, 0x1F,
        0x7F, 0x80, 0x85, 0x2028, 0xD7FF, 0xE000, 0xFFFD, 0xFFFE, 0xFFFF,
    };

    // The texts that carry a line end or an escape the writer may or may not
    // make: a lone CR, a CRLF pair, a lone LF, a tab, and the three characters
    // XML requires escaped in text.
    static readonly string[] WriterTexts =
    {
        "a\rb", "a\r\nb", "a\nb", "a\tb", "a&b<c>d",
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
        parsers["nested"] = NestedCases();
        parsers["depth"] = DeepCases();
        parsers["writer"] = WriterCases();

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
            string document = Document("<Position><X>" + text + "</X><Y>0</Y><Z>0</Z></Position>");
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

    /// One stored `Message` document: the wrapper the pinned serializer writes,
    /// around `inner`.
    static string Document(string inner) =>
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>"
        + "<GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\""
        + " xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">"
        + inner
        + "</GridInstantMessage>";

    /// What the pinned serializer does with a stored `Message` whose field holds
    /// a child element rather than text. `decode` has to agree with it: a
    /// document the serializer refuses is one `GetMessages` cannot deliver and
    /// does not delete, so the whole set stays in place, while one it reads with
    /// the field dropped is delivered and the rows go. A document `encode` writes
    /// never holds a child, so a row can only arrive this way from another
    /// writer or an older schema.
    static JsonArray NestedCases()
    {
        var array = new JsonArray();
        foreach (string inner in NestedDocuments)
        {
            var entry = new JsonObject { ["input"] = inner };
            try
            {
                using var stream = new MemoryStream(Util.UTF8NoBomEncoding.GetBytes(Document(inner)));
                var read = (GridInstantMessage)new XmlSerializer(typeof(GridInstantMessage)).Deserialize(stream);
                entry["message"] = read.message ?? "<null>";
                entry["fromAgentName"] = read.fromAgentName ?? "<null>";
                entry["dialog"] = read.dialog.ToString(CultureInfo.InvariantCulture);
                entry["position"] = read.Position.ToString();
                entry["bucket"] = read.binaryBucket == null
                    ? "<null>"
                    : read.binaryBucket.Length.ToString(CultureInfo.InvariantCulture);
            }
            catch (Exception error)
            {
                entry["error"] = error.GetType().Name;
            }
            array.Add(entry);
        }
        return array;
    }

    /// What the pinned serializer does with a stored `Message` whose unknown
    /// subtree is nested to and past its reader's depth quota. The harness is
    /// the nested group's: the same wrapper, the same fields or the exception
    /// type, because a document the quota refuses is one `GetMessages` cannot
    /// deliver and does not delete.
    static JsonArray DeepCases()
    {
        var array = new JsonArray();
        foreach (string inner in DeepDocuments)
        {
            var entry = new JsonObject { ["input"] = inner };
            try
            {
                using var stream = new MemoryStream(Util.UTF8NoBomEncoding.GetBytes(Document(inner)));
                var read = (GridInstantMessage)new XmlSerializer(typeof(GridInstantMessage)).Deserialize(stream);
                entry["message"] = read.message ?? "<null>";
                entry["fromAgentName"] = read.fromAgentName ?? "<null>";
                entry["dialog"] = read.dialog.ToString(CultureInfo.InvariantCulture);
                entry["position"] = read.Position.ToString();
                entry["bucket"] = read.binaryBucket == null
                    ? "<null>"
                    : read.binaryBucket.Length.ToString(CultureInfo.InvariantCulture);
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

    /// What the pinned writer does to each probed text in each of the two fields
    /// a `STORE` form carries arbitrary text in: the element it wrote, or the
    /// exception it threw. `StoreMessage` serializes the whole message and lets
    /// the throw reach the handler's outer catch, which answers `FailureResult()`
    /// and stores nothing, so a text this refuses is one Ferroan has to refuse
    /// before it writes a row.
    static JsonArray WriterCases()
    {
        var texts = new List<string>();
        foreach (int code in WriterCodes)
        {
            texts.Add("a" + char.ConvertFromUtf32(code) + "b");
        }
        texts.AddRange(WriterTexts);

        var array = new JsonArray();
        for (int index = 0; index < texts.Count; index++)
        {
            // A tag per text, so what each one writes is its own: on PostgreSQL a
            // second message from the same sender to the same recipient replaces
            // the first, and a case whose output another case also produces
            // could not be told from it in a row snapshot.
            string text = "w" + index.ToString(CultureInfo.InvariantCulture) + texts[index];
            AddWriterCase(array, "message", text);
            AddWriterCase(array, "fromAgentName", text);
        }
        return array;
    }

    static void AddWriterCase(JsonArray array, string field, string text)
    {
        var entry = new JsonObject { ["field"] = field, ["input"] = text };
        var subject = new GridInstantMessage();
        if (field == "message")
        {
            subject.message = text;
        }
        else
        {
            subject.fromAgentName = text;
        }
        try
        {
            entry["written"] = WriterElement(subject, field);
        }
        catch (Exception error)
        {
            entry["error"] = error.GetType().Name;
        }
        array.Add(entry);
    }

    /// The one element the pinned writer produced for `field`, in the document
    /// `StoreMessage` would have stored, and the call it makes: an
    /// `XmlSerializer` over the message and an `XmlWriter` with the encoding the
    /// pin sets and nothing else.
    static string WriterElement(GridInstantMessage subject, string field)
    {
        using var stream = new MemoryStream();
        using (XmlWriter writer = Writer(stream))
        {
            new XmlSerializer(typeof(GridInstantMessage)).Serialize(writer, subject);
            writer.Flush();
        }
        string xml = Util.UTF8NoBomEncoding.GetString(stream.ToArray());
        string open = "<" + field + ">";
        int at = xml.IndexOf(open, StringComparison.Ordinal);
        int end = xml.IndexOf("</" + field + ">", StringComparison.Ordinal);
        if (at < 0 || end < 0)
        {
            throw new InvalidOperationException("the writer produced no " + field + " element");
        }
        return xml[(at + open.Length)..end];
    }
}