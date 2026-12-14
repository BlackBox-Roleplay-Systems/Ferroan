// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The OSD scalar forms the profiles wire layer writes and reads, and nothing
// else: what `OSDParser.SerializeJsonString` and `OSD.AsString` make of a Real,
// and what `OSD.DeserializeMembers` puts in a `UUID` field when a request
// carries it as text. OpenMetaverse is a NuGet assembly with no source in the
// pin, so this is the only way to read that behaviour other than by running it,
// the way `members` reads the member forms. stdout is one JSON object.
//
// Every value is a literal in this file, so the run is deterministic and needs
// no database, no server and no stdin. A Real is recorded by its IEEE-754 bits
// rather than by a decimal text: `-0.0`, `NaN` and the subnormals have no JSON
// number that round trips to them, and the bits are what the Rust side rebuilds
// the value from. Each answer is `{ok, value}` or the `{ok, error, message}` a
// throw became, the shape `conv` and `dump` already record, so a spelling the
// pin refuses is a refusal in the fixture and not the end of the run.

using System.Globalization;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;

static class ScalarCases
{
    /// The reals the wire layer can be handed: the version `2.0` a request
    /// carries, the whole and fractional values around it, both ends of .NET's
    /// general-format exponent window, the extremes `double.Parse` saturates to,
    /// and the one tie `crates/ferroan-llsd/README.md` records.
    static readonly (string Label, double Value)[] Reals =
    {
        ("0", 0.0),
        ("-0", -0.0),
        ("1", 1.0),
        ("2", 2.0),
        ("-3", -3.0),
        ("0.5", 0.5),
        ("2.5", 2.5),
        ("-2.5", -2.5),
        ("1/3", 1.0 / 3.0),
        ("999999999999999", 999999999999999.0),
        ("1e14", 1e14),
        ("1e15", 1e15),
        ("1e16", 1e16),
        // The upper end of the general-format window: each of these decides
        // whether 1e17..1e19 is fixed or exponential, which the two formatters
        // below do not have to agree on.
        ("1e17", 1e17),
        ("1e18", 1e18),
        ("1e19", 1e19),
        ("1e-3", 1e-3),
        ("1e-4", 1e-4),
        ("1e-5", 1e-5),
        ("1e-6", 1e-6),
        ("1e20", 1e20),
        ("1e-20", 1e-20),
        ("1234567890123456", 1234567890123456.0),
        ("12345678901234567", 12345678901234567.0),
        ("123456789012345678", 123456789012345678.0),
        ("0.70682525634765625", 0.70682525634765625),
        ("double.Epsilon", double.Epsilon),
        ("double.MaxValue", double.MaxValue),
        ("double.MinValue", double.MinValue),
        ("NaN", double.NaN),
        ("Infinity", double.PositiveInfinity),
        ("-Infinity", double.NegativeInfinity),
    };

    /// The texts a request can carry where a `UUID` field is expected: the
    /// dashed, simple and braced spellings, the `urn:uuid:` prefix, an uppercase
    /// dashed one, each one character too long or too short, a non-hex digit,
    /// the empty string, junk and two padded forms.
    static readonly string[] UuidTexts =
    {
        "11111111-1111-4111-8111-111111111111",
        "11111111111111111111111111111111",
        // The simple spelling one digit too many and one too few: `TryParse`
        // needs exactly thirty-two and the constructor takes the first
        // thirty-two, so these two decide between the two readers.
        "111111111111411181111111111111111",
        "1111111111114111811111111111111",
        "{11111111-1111-4111-8111-111111111111}",
        "urn:uuid:11111111-1111-4111-8111-111111111111",
        "AABBCCDD-EEFF-4111-8111-111111111111",
        "11111111-1111-4111-8111-111111111111x",
        "x11111111-1111-4111-8111-11111111111",
        "11111111-1111-4111-8111-11111111111",
        "11111111-1111-4111-8111-1111111111111",
        "11111111-1111-4111-8111-11111111111g",
        "1111111-1111-4111-8111-111111111111",
        "",
        "not-a-uuid",
        "  11111111-1111-4111-8111-111111111111  ",
        " 11111111-1111-4111-8111-111111111111",
        "11111111-1111-4111-8111-111111111111 ",
        // The simple spelling with digits that are not the same in every
        // position, which is what decides the byte order rather than only the
        // length, and the same text padded at both ends.
        "0102030405060708090a0b0c0d0e0f10",
        "  0102030405060708090a0b0c0d0e0f10  ",
        // What counts as whitespace at each end, and a NUL, which .NET's
        // `bool.TryParse` trims and a UUID text may or may not.
        "\t11111111-1111-4111-8111-111111111111",
        "11111111-1111-4111-8111-111111111111\n",
        "\u000011111111-1111-4111-8111-111111111111",
        "11111111-1111-4111-8111-111111111111\u0000",
        "11111111-1111-4111-8111-11111111111111",
        // Thirty-two hex digits in a 36-character body whose hyphens are not at
        // indexes 8, 13, 18 and 23, and a trailing hyphen: what decides whether
        // the reader drops every hyphen or reads the two fixed forms.
        // `crates/ferroan-services/src/dotnet.rs`'s `parse_uuid` is the second
        // of those two readings, so the record has to choose between them.
        "1-11111111-1114-1118-111111111111111",
        "111111111-1114-1118-1111-11111111111",
        "1111111-1111-1411-1811-1111111111111",
        "11111111-1111-4111-8111-111111111111-",
        // The tail after a whole body: a tab and two spaces, against the one
        // space and the newline and the NUL above.
        "11111111-1111-4111-8111-111111111111\t",
        "11111111-1111-4111-8111-111111111111  ",
    };

    /// The `id` literals the wire layer's end-to-end test sends, and the one
    /// `fixtures/profiles/service.json` already records: its "number past long"
    /// step is `9223372036854775808` inside `params`, answered 500 with no body.
    /// `HandleJsonRpcRequests` (BaseHttpServer.cs 1431-1439) calls
    /// `OSDParser.DeserializeJson` inside a `try` that catches only
    /// `LitJson.JsonException`, so that step says the reader's throw there was
    /// some other type and escaped to the 500. Recording the same question for
    /// each literal is what decides whether a number past `double`'s range
    /// reaches the reply as an infinity or never reaches it at all.
    static readonly string[] IdLiterals =
    {
        "2.0",
        "1e15",
        "1e16",
        "1e17",
        "1e-5",
        "0.5",
        "-0.0",
        "1e400",
        "9223372036854775808",
        // The `id` forms that are not a number, because `HandleJsonRpcRequests`
        // copies `val.AsString()` whatever the value turned out to be: a
        // boolean, an integer and a string all reach the reply through that one
        // call, and the port's model of it is per OSD type.
        "true",
        "false",
        "7",
        "\"2.0\"",
        // The three forms `Osd::as_string` answers with its catch-all arm, which
        // is a reading rather than a measurement until this array says otherwise.
        "null",
        "{}",
        "[]",
    };

    /// `OSD.AsString` of each OSD type a body can carry, recorded beside the
    /// text `DeserializeMembers` coerces it into for a `string` field. The two
    /// are different calls — one is the value's own string form, the other is
    /// what a field assignment ends up holding — and `wire/value.rs`'s `as_string`
    /// models the first while `wire/members.rs`'s `text_of` models the second, so
    /// the record has to say both.
    static readonly (string Label, OSD Value)[] AsStringForms = new[]
    {
        ("true", OSD.FromBoolean(true)),
        ("false", OSD.FromBoolean(false)),
        ("1", OSD.FromInteger(1)),
        ("-1", OSD.FromInteger(-1)),
        ("2147483647", OSD.FromInteger(int.MaxValue)),
        ("-2147483648", OSD.FromInteger(int.MinValue)),
        ("2.0", OSD.FromReal(2.0)),
        ("0.0", OSD.FromReal(0.0)),
        ("1e30", OSD.FromReal(1e30)),
        ("NaN", OSD.FromReal(double.NaN)),
        ("Infinity", OSD.FromReal(double.PositiveInfinity)),
        ("text", OSD.FromString("text")),
        ("", OSD.FromString("")),
    };

    public static int Run()
    {
        var json = new JsonObject
        {
            ["reals"] = RealRows(),
            ["uuid_text"] = UuidText(),
            ["json_id"] = JsonId(),
            ["osd_as_string"] = AsStringRows(),
        };
        Console.WriteLine(json.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        return 0;
    }

    /// `OSD.AsString` of each form, and the JSON the same value writes as.
    static JsonArray AsStringRows()
    {
        var rows = new JsonArray();
        foreach ((string label, OSD value) in AsStringForms)
        {
            var row = new JsonObject
            {
                ["label"] = label,
                ["type"] = value.Type.ToString(),
                ["as_string"] = Guard(() => value.AsString()),
                ["json"] = Guard(() => OSDParser.SerializeJsonString(value)),
            };
            if (value.Type == OSDType.Real)
            {
                // `NaN` and the infinities have no JSON number that round trips
                // to them, so the value is carried by its bits.
                row["bits"] = BitConverter.DoubleToInt64Bits(value.AsReal()).ToString("x16");
            }
            rows.Add(row);
        }
        return rows;
    }

    /// What the pin's own reader makes of each body, and whether the throw it
    /// raises is the one `HandleJsonRpcRequests` catches. A body it reads answers
    /// 200 with the `id`'s `AsString`; a `LitJson.JsonException` is caught and
    /// answered `-32604` with the message; any other throw escapes to the 500
    /// with no body, which is the shape the capture records.
    static JsonArray JsonId()
    {
        var rows = new JsonArray();
        foreach (string literal in IdLiterals)
        {
            string body = "{\"jsonrpc\":\"2.0\",\"id\":" + literal + ",\"method\":\"no_such\"}";
            var row = new JsonObject { ["literal"] = literal, ["body"] = body };
            try
            {
                using var stream = new MemoryStream(Encoding.UTF8.GetBytes(body));
                OSDMap map = (OSDMap)OSDParser.DeserializeJson(stream);
                OSD id = map["id"];
                row["ok"] = true;
                row["id_type"] = id.Type.ToString();
                row["as_string"] = id.AsString();
            }
            catch (Exception error)
            {
                row["ok"] = false;
                row["error"] = error.GetType().FullName;
                row["message"] = error.Message;
                // The catch clause names `LitJson.JsonException`, so the type is
                // matched by name up the chain rather than referenced: the
                // oracle then needs no compile-time dependency on the lexer.
                bool jsonException = false;
                for (Type type = error.GetType(); type is not null; type = type.BaseType)
                    jsonException |= type.FullName == "LitJson.JsonException";
                row["json_exception"] = jsonException;
            }
            rows.Add(row);
        }
        return rows;
    }

    static JsonArray RealRows()
    {
        var rows = new JsonArray();
        foreach ((string label, double value) in Reals)
        {
            var row = new JsonObject
            {
                ["label"] = label,
                // The bits, so the Rust side rebuilds the same f64 and so a
                // negative zero survives the record.
                ["bits"] = BitConverter.DoubleToInt64Bits(value).ToString("x16"),
                ["as_string"] = Guard(() => OSD.FromReal(value).AsString()),
                ["json"] = Guard(() => OSDParser.SerializeJsonString(OSD.FromReal(value))),
                // The two .NET texts the port's doc comment names, recorded
                // beside the OSD answers so a divergence from the OSD writer can
                // be told apart from a reading of the wrong target.
                ["to_string_invariant"] = Guard(() => value.ToString(CultureInfo.InvariantCulture)),
                ["to_string_g_invariant"] = Guard(() => value.ToString("G", CultureInfo.InvariantCulture)),
            };
            rows.Add(row);
        }
        return rows;
    }

    static JsonArray UuidText()
    {
        var rows = new JsonArray();
        foreach (string text in UuidTexts)
        {
            var row = new JsonObject
            {
                ["input"] = text,
                // What the store's own conversion probe answers, which is the
                // rule the wire layer's doc comment cites.
                ["try_parse"] = Guard(() =>
                {
                    bool ok = UUID.TryParse(text, out UUID value);
                    return new JsonObject { ["ok"] = ok, ["value"] = ok ? value.ToString() : null };
                }),
                ["new_uuid"] = Guard(() => new JsonObject
                {
                    ["ok"] = true,
                    ["value"] = new UUID(text).ToString(),
                }),
                // What the wire layer actually does with it: a request body
                // carries a UUID field as a JSON string, so the map holds an
                // OSDString and `DeserializeMembers` is what reads it in.
                ["field"] = Guard(() =>
                {
                    var map = new OSDMap();
                    map["ClassifiedId"] = OSD.FromString(text);
                    object instance = new UserClassifiedAdd();
                    OSD.DeserializeMembers(ref instance, map);
                    return ((UserClassifiedAdd)instance).ClassifiedId.ToString();
                }),
            };
            rows.Add(row);
        }
        return rows;
    }

    /// One answer or the throw that replaced it. A plain string becomes
    /// `{ok: true, value}`, so every recorded field has the one shape.
    static JsonObject Guard(Func<string> body)
    {
        try
        {
            return new JsonObject { ["ok"] = true, ["value"] = body() };
        }
        catch (Exception error)
        {
            return Guarded(error);
        }
    }

    static JsonObject Guard(Func<JsonObject> body)
    {
        try
        {
            return body();
        }
        catch (Exception error)
        {
            return Guarded(error);
        }
    }

    static JsonObject Guarded(Exception error) => new()
    {
        ["ok"] = false,
        ["error"] = error.GetType().Name,
        ["message"] = error.Message,
    };
}