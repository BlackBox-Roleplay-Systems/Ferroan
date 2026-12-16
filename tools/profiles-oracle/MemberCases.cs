// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The wire names and OSD types OSD.SerializeMembers and OSD.DeserializeMembers
// give the six UserProfiles model classes. OpenMetaverse is a NuGet package
// with no source in the pin, so this is the only way to read that behaviour
// other than by running it. stdout is one JSON object.

using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;

static class MemberCases
{
    const string Id = "11111111-1111-4111-8111-111111111111";
    const string Other = "22222222-2222-4222-8222-222222222222";

    public static int Run()
    {
        var rows = new JsonArray();

        var ad = new UserClassifiedAdd
        {
            ClassifiedId = UUID.Parse(Id),
            CreatorId = UUID.Parse(Other),
            CreationDate = 1_700_000_000,
            ExpirationDate = 1_700_604_800,
            Category = 3,
            Name = "A shop",
            Description = "Tea",
            ParcelId = UUID.Parse(Other),
            ParentEstate = 7,
            SnapshotId = UUID.Parse(Id),
            SimName = "Sim",
            GlobalPos = "<1,2,3>",
            ParcelName = "Parcel",
            Flags = 6,
            Price = 250,
        };
        rows.Add(Member("UserClassifiedAdd", ad));

        var pick = new UserProfilePick
        {
            PickId = UUID.Parse(Id),
            CreatorId = UUID.Parse(Other),
            TopPick = true,
            Name = "Pick",
            OriginalName = "Old",
            Desc = "Desc",
            ParcelId = UUID.Parse(Other),
            SnapshotId = UUID.Parse(Id),
            ParcelName = "Parcel",
            SimName = "Sim",
            GlobalPos = "<4,5,6>",
            Gatekeeper = "gate",
            SortOrder = 2,
            Enabled = true,
        };
        rows.Add(Member("UserProfilePick", pick));

        var note = new UserProfileNotes
        {
            UserId = UUID.Parse(Id),
            TargetId = UUID.Parse(Other),
            Notes = "note",
        };
        rows.Add(Member("UserProfileNotes", note));

        var props = new UserProfileProperties
        {
            UserId = UUID.Parse(Id),
            PartnerId = UUID.Parse(Other),
            PublishProfile = true,
            PublishMature = false,
            WebUrl = "https://example.invalid",
            WantToMask = 5,
            WantToText = "want",
            SkillsMask = 9,
            SkillsText = "skills",
            Language = "en",
            ImageId = UUID.Parse(Id),
            AboutText = "about",
            FirstLifeImageId = UUID.Parse(Other),
            FirstLifeText = "first",
        };
        rows.Add(Member("UserProfileProperties", props));

        var prefs = new UserPreferences
        {
            UserId = UUID.Parse(Id),
            IMViaEmail = true,
            Visible = false,
            EMail = "Someone@Example.invalid",
        };
        rows.Add(Member("UserPreferences", prefs));

        var app = new UserAppData
        {
            TagId = "tag",
            DataKey = "key",
            UserId = Id,
            DataVal = "value",
        };
        rows.Add(Member("UserAppData", app));

        // The defaults a fresh instance carries, which the replies show when a
        // field was never set.
        rows.Add(Member("UserClassifiedAdd defaults", new UserClassifiedAdd()));
        rows.Add(Member("UserProfilePick defaults", new UserProfilePick()));
        rows.Add(Member("UserProfileNotes defaults", new UserProfileNotes()));
        rows.Add(Member("UserProfileProperties defaults", new UserProfileProperties()));
        rows.Add(Member("UserPreferences defaults", new UserPreferences()));
        rows.Add(Member("UserAppData defaults", new UserAppData()));

        Console.WriteLine(new JsonObject
        {
            ["members"] = rows,
            ["mismatch"] = Mismatch(),
            ["coerce"] = Coerce(),
            ["coerce_numbers"] = CoerceNumbers(),
        }.ToJsonString());
        return 0;
    }

    /// The six classes a request can carry, at the fresh instance whose
    /// `SerializeMembers` gives every one of its fields.
    static object[] Classes() => new object[]
    {
        new UserClassifiedAdd(),
        new UserProfilePick(),
        new UserProfileNotes(),
        new UserProfileProperties(),
        new UserPreferences(),
        new UserAppData(),
    };

    /// The four OSD types a request body can carry where any field is expected.
    /// The wire layer answers a default for each of them — a zero, an empty
    /// string, false, the zero UUID — and this is the record that says whether
    /// `OSD.DeserializeMembers` does the same, leaves the field where the fresh
    /// instance had it, or refuses the map.
    static OSD[] Variants() => new OSD[]
    {
        OSD.FromString("42"),
        OSD.FromInteger(7),
        OSD.FromReal(1.5),
        OSD.FromBoolean(true),
    };

    /// One field of each declared kind, in a class that carries it, and the
    /// forms a request body can carry in that field's place. The four variants
    /// above say what the pin does when every field mismatches at once; this
    /// table says what it does for each form on its own, which is the rule a
    /// port has to reproduce rather than a sample of it.
    static readonly (string Kind, string Owner, string Field)[] CoerceFields = new[]
    {
        ("uuid", "UserClassifiedAdd", "ClassifiedId"),
        ("int", "UserClassifiedAdd", "CreationDate"),
        ("byte", "UserClassifiedAdd", "Flags"),
        ("bool", "UserProfilePick", "TopPick"),
        ("string", "UserClassifiedAdd", "Name"),
        ("string, null default", "UserProfileNotes", "Notes"),
    };

    static List<OSD> CoerceInputList()
    {
        var inputs = new List<OSD>
        {
            // The text forms: a number, the two the boolean reader treats as
            // false, the two it treats as true, junk, the empty string, a
            // leading space and a leading plus (which .NET's integer reader
            // takes and Rust's does not), a fraction, the uppercase FALSE, and
            // a UUID text, which is the one string a UUID field reads.
            OSD.FromString("42"),
            OSD.FromString("0"),
            OSD.FromString("1"),
            OSD.FromString("false"),
            OSD.FromString("FALSE"),
            OSD.FromString("true"),
            OSD.FromString("abc"),
            OSD.FromString(""),
            OSD.FromString(" 42"),
            OSD.FromString("+42"),
            OSD.FromString("42.5"),
            // A fraction that does not sit on the tie, which is what tells a
            // rounding read from a truncating one, and the three words a Rust
            // float parse takes and .NET's does not.
            OSD.FromString("42.6"),
            OSD.FromString("Infinity"),
            OSD.FromString("NaN"),
            OSD.FromString("inf"),
            // The casings and the exponent form, and a string of nothing but a
            // space: what a boolean field makes of it decides whether the text
            // is trimmed before the rule or not.
            OSD.FromString("INFINITY"),
            OSD.FromString("nan"),
            OSD.FromString("1e3"),
            // The spellings the first pass of this array left to Rust's float
            // grammar rather than measuring: the two signed infinity words, the
            // lower-case infinity, the trailing-dot and the leading-dot fraction,
            // and a trailing space, which is the other half of what `" 42"` and
            // `" "` decide about trimming.
            OSD.FromString("+inf"),
            OSD.FromString("-inf"),
            OSD.FromString("infinity"),
            // The same two signs on the whole word, which is where the rule's
            // boundary sits: the abbreviation is refused with or without a sign
            // and the word is not, so the fix to `number_of` has to tell the two
            // apart rather than refuse every signed infinity.
            OSD.FromString("+Infinity"),
            OSD.FromString("-Infinity"),
            OSD.FromString("42."),
            OSD.FromString(".5"),
            OSD.FromString("42 "),
            OSD.FromString(" "),
            OSD.FromString(Id),
            // The integer forms, including the two that do not fit a byte and
            // the two that do not fit an int, which a JSON number becomes a
            // Long rather than an Integer and which `coerce_numbers` reads.
            OSD.FromInteger(0),
            OSD.FromInteger(7),
            OSD.FromInteger(-1),
            OSD.FromInteger(300),
            OSD.FromInteger(int.MaxValue),
            OSD.FromInteger(int.MinValue),
            // The real forms: both sides of the half-to-even tie, a fraction
            // that rounds down, and the three a JSON number cannot carry but a
            // typed map can.
            OSD.FromReal(0.0),
            OSD.FromReal(0.5),
            OSD.FromReal(1.5),
            OSD.FromReal(2.5),
            OSD.FromReal(-1.5),
            OSD.FromReal(-2.5),
            OSD.FromReal(1e30),
            OSD.FromReal(double.NaN),
            OSD.FromReal(double.PositiveInfinity),
            OSD.FromReal(double.NegativeInfinity),
            OSD.FromBoolean(true),
            OSD.FromBoolean(false),
            // The compound forms. A request body cannot carry one as a member of
            // itself — JSON has no UUID type, and a body's map is the one the
            // reader built — but a map assembled in code can, and
            // `DeserializeMembers` reads it the same way. Each decides what the
            // port's `_ =>` arm answers for that field kind, and until now no
            // recorded cell reached one: `int_of` and `bool_of` had no measured
            // answer for a map or an array, and `uuid_of` had no measured
            // UUID-typed value.
            new OSDMap(),
            new OSDMap { ["n"] = OSD.FromInteger(7) },
            new OSDArray(),
            new OSDArray { OSD.FromInteger(7) },
            (OSD)UUID.Parse(Id),
            // Two cells that decide what the bool read is. An array holding a
            // single false tells "the container is not empty" apart from "the
            // container holds something truthy", and the zero UUID tells whether
            // a UUID is always true or only a non-zero one. A map holding a zero
            // is not here: `SerializeJsonString` drops the member, so the record
            // would carry `{}` and the reader could not rebuild the input it
            // answered. The array cell asks the same question and survives.
            new OSDArray { OSD.FromBoolean(false) },
            (OSD)UUID.Zero,
        };

        // JSON null, which is not the same OSD as an empty string and which a
        // request can carry for any field. A bare `null` is not a document the
        // reader accepts, so the null is taken from a member of one it does;
        // a failure here is written out rather than ending the run, because a
        // form the record silently lacks reads as a form the pin never sees.
        try
        {
            OSDMap probe = (OSDMap)OSDParser.DeserializeJson("{\"nul\":null}");
            inputs.Add(probe["nul"]);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"coerce: no null form ({error.GetType().Name}: {error.Message})");
        }
        return inputs;
    }

    static JsonArray Coerce()
    {
        var rows = new JsonArray();
        List<OSD> inputs = CoerceInputList();
        foreach ((string kind, string owner, string field) in CoerceFields)
        {
            Type type = Owner(owner);
            foreach (OSD value in inputs)
            {
                var row = new JsonObject
                {
                    ["kind"] = kind,
                    ["field"] = field,
                    ["input"] = value.Type.ToString(),
                    ["text"] = Json(value),
                };
                if (value.Type == OSDType.Real)
                {
                    // `NaN` and the two infinities have no JSON number that
                    // round trips to them, so the input is carried by its bits,
                    // the way `scalars.json` carries the reals it records.
                    row["bits"] = BitConverter
                        .DoubleToInt64Bits(value.AsReal())
                        .ToString("x16");
                }
                try
                {
                    OSDMap map = OSD.SerializeMembers(Activator.CreateInstance(type));
                    map[field] = value;
                    object copy = Activator.CreateInstance(type);
                    OSD.DeserializeMembers(ref copy, map);
                    FieldInfo target = type.GetField(field);
                    row["ok"] = true;
                    row["value"] = Show(target.GetValue(copy));
                }
                catch (Exception error)
                {
                    row["ok"] = false;
                    row["error"] = error.GetType().FullName;
                    row["message"] = error.Message;
                }
                rows.Add(row);
            }
        }
        return rows;
    }

    /// The JSON number texts a request body can carry where an `int` field is
    /// expected, and what the pin makes of each. An `OSDInteger` carries
    /// thirty-two bits, so a number a viewer can send — `4294967301` is the
    /// `expirationdate` the profiles store reads back, and `9223372036854775808`
    /// is the literal `fixtures/profiles/service.json`'s "number past long" step
    /// records — does not necessarily become one, and a Rust `as i32` is only
    /// the right answer if it does.
    static readonly string[] NumberTexts = new[]
    {
        "0",
        "42",
        "-1",
        "2147483647",
        "-2147483648",
        "2147483648",
        "4294967295",
        "4294967301",
        "9223372036854775807",
        "9223372036854775808",
        "1.5",
        "1e400",
    };

    static JsonArray CoerceNumbers()
    {
        var rows = new JsonArray();
        foreach (string text in NumberTexts)
        {
            var row = new JsonObject { ["text"] = text };
            try
            {
                // A bare scalar is not a document the reader accepts — it comes
                // back as an Unknown OSD whose JSON is null — so the number is
                // read the way a request body carries it, as a member.
                OSDMap probe = (OSDMap)OSDParser.DeserializeJson("{\"n\":" + text + "}");
                OSD parsed = probe["n"];
                row["ok"] = true;
                row["type"] = parsed.Type.ToString();
                row["osd"] = Json(parsed);
                OSDMap map = OSD.SerializeMembers(new UserClassifiedAdd());
                map["CreationDate"] = parsed;
                object copy = new UserClassifiedAdd();
                OSD.DeserializeMembers(ref copy, map);
                row["field"] = Convert.ToString(
                    ((UserClassifiedAdd)copy).CreationDate,
                    CultureInfo.InvariantCulture
                );
            }
            catch (Exception error)
            {
                row["ok"] = false;
                row["error"] = error.GetType().FullName;
                row["message"] = error.Message;
            }
            rows.Add(row);
        }
        return rows;
    }

    static Type Owner(string name) => name switch
    {
        "UserClassifiedAdd" => typeof(UserClassifiedAdd),
        "UserProfilePick" => typeof(UserProfilePick),
        "UserProfileNotes" => typeof(UserProfileNotes),
        "UserProfileProperties" => typeof(UserProfileProperties),
        "UserPreferences" => typeof(UserPreferences),
        "UserAppData" => typeof(UserAppData),
        _ => throw new InvalidOperationException($"no class {name}"),
    };

    /// A field's value after the read, in a form the JSON record can carry:
    /// C#'s null is not the empty string, and a UUID is its dashed text.
    static string Show(object value) => value switch
    {
        null => "<null>",
        UUID uuid => uuid.ToString(),
        string text => text,
        _ => Convert.ToString(value, CultureInfo.InvariantCulture),
    };

    static JsonArray Mismatch()
    {
        var rows = new JsonArray();
        foreach (object instance in Classes())
        {
            // `SerializeMembers` gives every public field, so the fresh
            // instance's own map is the set of names the mismatch has to carry.
            OSDMap members = OSD.SerializeMembers(instance);
            foreach (OSD variant in Variants())
            {
                var map = new OSDMap();
                foreach (KeyValuePair<string, OSD> pair in members)
                    map[pair.Key] = variant;

                var row = new JsonObject
                {
                    ["label"] = instance.GetType().Name,
                    ["variant"] = variant.Type.ToString(),
                    // The variant's own JSON text, so the Rust side builds the
                    // same map from its own reader rather than from a reading of
                    // this file.
                    ["value"] = Json(variant),
                };
                try
                {
                    object copy = Activator.CreateInstance(instance.GetType());
                    OSD.DeserializeMembers(ref copy, map);
                    row["ok"] = true;
                    row["after"] = Json(OSD.SerializeMembers(copy));
                }
                catch (Exception error)
                {
                    row["ok"] = false;
                    row["error"] = error.GetType().FullName;
                    row["message"] = error.Message;
                }
                rows.Add(row);
            }
        }
        return rows;
    }

    static JsonObject Member(string label, object value)
    {
        var serialized = OSD.SerializeMembers(value);
        var row = new JsonObject
        {
            ["label"] = label,
            ["serialized"] = Json(serialized),
            ["types"] = Types(serialized),
        };

        // Round trip: deserialize the same map into a fresh instance of the
        // same type and serialize it again. A field the reflection path skips
        // shows up as a difference between the two.
        object copy = Activator.CreateInstance(value.GetType());
        OSD.DeserializeMembers(ref copy, serialized);
        row["round_trip"] = Json(OSD.SerializeMembers(copy));
        row["same"] = row["round_trip"].GetValue<string>() == row["serialized"].GetValue<string>();
        return row;
    }

    static JsonObject Types(OSDMap map)
    {
        var types = new JsonObject();
        foreach (KeyValuePair<string, OSD> pair in map)
            types[pair.Key] = pair.Value.Type.ToString();
        return types;
    }

    static string Json(OSD value) => OSDParser.SerializeJsonString(value);
}