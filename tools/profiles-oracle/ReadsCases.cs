// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The four reads Q860's review turned on, measured at the pin in five sections,
// every one of them an array.
//
// `applied` is what `OSD.DeserializeMembers(ref parameters, resultmap)` —
// `JsonRpcRequestManager.cs` 120, the one call every one of the module's four
// object-shaped requests goes through — leaves on a request object the reply does
// not answer. `PickInfoRequest` (`UserProfileModule.cs` 1052-1067) builds
// `new UserProfilePick { PickId, CreatorId }`, passes it by `ref`, reads `pick`
// back off the same object and parses `pick.GlobalPos` off it, so the recorded
// missing-pick reply at `fixtures/profiles/service.json` 156 — `GlobalPos` and
// nothing else — leaves the two identifiers the request carried.
//
// `ids` is what `m["pickuuid"].AsUUID()` (`UserProfileModule.cs` 941, and
// `m["classifieduuid"]` at 580) answers for a row whose id member is not a UUID
// text, read off a body the JSON reader parsed rather than off `OSD.FromString`
// as `fixtures/experience/write.json`'s coercion arm measures it, and beside it
// what the pin's own unguarded indexer answers for a row with no id member at all.
//
// `order` is the permutation `spicks.Sort((a, b) => string.Compare(a.Value,
// b.Value))` (`LLClientView.cs` 4387) produces under the culture the region
// installs, before and after the twenty-pick cut at 4389. `pairs` is the same
// comparator one pair at a time, beside the ordinal and the ignore-case answers,
// over the faces a pick name can carry.
//
// `pairs` is the measurement a real collation on the Rust side is chosen against:
// whole names, not characters, because that is what 4387 compares and because an
// accent that counts only after the letters cannot be read off one code point. It
// holds the faces the earlier reviews named beside a systematic cross product over
// the atoms a pick name is built from — every atom against every other atom, both
// orders — so the pair the Rust comparator still gets wrong is one the recording
// holds rather than one someone has to think of. `order` is the check at the cut.
//
// `uri` is `new OSHTTPURI(ProfileServiceURL, true)` (`UserProfileModule.cs` 297,
// `GridInfo.cs` 57-102) over the texts `Initialise` accepts and refuses, and
// records the four members 302 writes back into `ProfileServerUri`.
//
// `order` and `pairs` install the region's own culture first, the way
// `ProcessSetupService.cs` 31-35 does for a real region: `Culture.cs` 84 builds
// `new CultureInfo("en-US", false)` and 99-107 put it on the current thread and
// on `DefaultThreadCurrentCulture`, so a `string.Compare` with no culture
// argument is an en-US compare and not the host shell's. The runtime is recorded
// beside them, because an en-US compare is an ICU-version-dependent fact and
// `tools/culture-oracle` pins its runtime for the same reason. `List.Sort` is an
// unstable introsort, so the permutation is recorded and not only the pairwise
// answers: names the culture calls equal can come out in either order.
//
// `OSD.DeserializeMembers`, `OSD.AsUUID` and `OSD.SerializeMembers` are in the
// `utopiaskye.openmetaverse` NuGet package and have no source in the pin, so — as
// `scalars`, `members` and `global-pos` already record — running them is the only
// way to read the behaviour. `OSHTTPURI` is the other way round: it is pin source
// at `GridInfo.cs` 47-175 and is read as well as run, and the run is what shows
// what its constructor answers for a text that is not a URI, which the source
// settles by the `catch` at 96-101 rather than by a number.
//
// Every value is a literal in this file, so the run is deterministic and needs no
// database, no server and no stdin. Two rows are not literal facts and are named
// as such: the unresolvable host in `uri` carries what this host's resolver
// answered, and the RFC 6761 `.invalid` name it uses is the one that cannot.

using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;

static class ReadsCases
{
    const string Id = "11111111-1111-4111-8111-111111111111";
    const string Other = "22222222-2222-4222-8222-222222222222";
    const string Picked = "88888888-8888-4888-8888-888888888888";

    /// The `result` of the step `fixtures/profiles/service.json` labels
    /// `pickinforequest missing`: a pick the store does not hold, answered with a
    /// position and nothing else.
    const string MissingResult = """{"GlobalPos":"<0,0,0>"}""";

    /// `Constants.MaxProfilePicks` (`Constants.cs` 41), which `LLClientView.cs`
    /// 4389 cuts at.
    const int MaxProfilePicks = 20;

    public static int Run()
    {
        // Both, as `ProcessSetupOptions.cs` 18-19 defaults them: the current
        // thread and every thread the process goes on to create.
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();

        Console.WriteLine(new JsonObject
        {
            ["pin"] = "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            ["culture"] = CultureRow(),
            ["runtime"] = RuntimeInformation.FrameworkDescription,
            ["applied"] = Applied(),
            ["ids"] = Ids(),
            ["order"] = Orders(),
            ["pairs"] = Pairs(),
            ["uri"] = Uris(),
        }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        return 0;
    }

    static JsonObject CultureRow() => new()
    {
        ["current"] = CultureInfo.CurrentCulture.Name,
        ["default"] = CultureInfo.DefaultThreadCurrentCulture?.Name ?? "",
        ["display"] = CultureInfo.CurrentCulture.DisplayName,
    };

    /// The request object a model-object call carries, before and after the
    /// recorded result is applied over it. `before` and `after` are
    /// `SerializeMembers` texts in the shape `members.json` holds them, and
    /// `before` is taken before the apply and not after, because the apply mutates
    /// the object in place.
    static JsonArray Applied()
    {
        var rows = new JsonArray();

        // `PickInfoRequest` 1052-1055: the request carries the two identifiers and
        // nothing else, and 1064 reads `pick` back off the same object.
        rows.Add(Applied(
            "the pick info request as 1052 builds it",
            new UserProfilePick { PickId = UUID.Parse(Picked), CreatorId = UUID.Parse(Id) },
            MissingResult));

        // The same result over the request the recorded step itself sent, every
        // member the harness filled, so a member the reply does not carry is
        // visible as retained rather than inferred from the two-identifier case.
        rows.Add(Applied(
            "the recorded step's own request",
            new UserProfilePick
            {
                PickId = UUID.Parse(Picked),
                CreatorId = UUID.Parse(Id),
                TopPick = false,
                Name = "x",
                OriginalName = "orig",
                Desc = "description",
                ParcelId = UUID.Parse("33333333-3333-4333-8333-333333333333"),
                SnapshotId = UUID.Parse("44444444-4444-4444-8444-444444444444"),
                ParcelName = "parcel",
                SimName = "sim",
                GlobalPos = "<1,2,3>",
                Gatekeeper = "",
                SortOrder = 3,
                Enabled = false,
            },
            MissingResult));

        // A result that does answer the identifier, so a retained value is shown to
        // be overwritten and not merely left alone.
        rows.Add(Applied(
            "a result that answers the pick id",
            new UserProfilePick { PickId = UUID.Parse(Picked), CreatorId = UUID.Parse(Id) },
            """{"PickId":"22222222-2222-4222-8222-222222222222","GlobalPos":"<4,5,6>"}"""));

        // A result whose member will not coerce, to show the apply is the same
        // member-by-member walk `members.json` measures and not a replacement of
        // the whole object.
        rows.Add(Applied(
            "a result whose member will not coerce",
            new UserProfilePick { PickId = UUID.Parse(Picked), CreatorId = UUID.Parse(Id) },
            """{"SortOrder":"not a number","TopPick":true}"""));

        // `NotesRequest` 1404-1425: the same object overload, and the reply's
        // `TargetId` is what the (176) carries, so a result that answers the notes
        // and not the target leaves the asked-about target on the object.
        rows.Add(Applied(
            "a notes request answered with the notes only",
            new UserProfileNotes { UserId = UUID.Parse(Id), TargetId = UUID.Parse(Other) },
            """{"Notes":"a note"}"""));

        return rows;
    }

    static JsonObject Applied(string label, object request, string result)
    {
        string before = Json(OSD.SerializeMembers(request));
        OSDMap resultmap = (OSDMap)OSDParser.DeserializeJson(result);
        object parameters = request;
        string error = "";
        try
        {
            OSD.DeserializeMembers(ref parameters, resultmap);
        }
        catch (Exception caught)
        {
            error = caught.GetType().Name;
        }
        return new JsonObject
        {
            ["label"] = label,
            ["result"] = result,
            ["before"] = before,
            ["after"] = Json(OSD.SerializeMembers(parameters)),
            ["error"] = error,
        };
    }

    /// `m["pickuuid"].AsUUID()` over the forms a stored row can carry. The row with
    /// no id member at all is measured through the pin's own unguarded indexer
    /// beside the guarded read, because 941 and 580 use the indexer and the two do
    /// not answer alike.
    static JsonArray Ids()
    {
        const string body = """
            {"result":[
              {"pickuuid":"11111111-1111-4111-8111-111111111111","name":"a pick"},
              {"pickuuid":"not a uuid","name":"bad text"},
              {"pickuuid":"","name":"empty text"},
              {"pickuuid":7,"name":"an integer"},
              {"name":"no id at all"},
              {"pickuuid":true,"name":"a boolean"},
              {"pickuuid":["11111111-1111-4111-8111-111111111111"],"name":"an array"},
              {"pickuuid":{"PickId":"11111111-1111-4111-8111-111111111111"},"name":"a map"},
              {"pickuuid":"11111111-1111-4111-8111-111111111111","name":"no name at all"}
            ]}
            """;
        OSD parsed = OSDParser.DeserializeJson(body);
        OSDMap outer = (OSDMap)parsed;
        OSDArray list = (OSDArray)outer["result"];
        var rows = new JsonArray();
        foreach (OSD map in list)
        {
            OSDMap m = (OSDMap)map;
            bool present = m.TryGetValue("pickuuid", out OSD member);
            var row = new JsonObject
            {
                ["present"] = present,
                ["member"] = present ? Json(member) : "",
                ["member_type"] = present ? member.Type.ToString() : "",
                ["name"] = m.TryGetValue("name", out OSD name) ? name.AsString() : "",
            };
            try
            {
                row["as_uuid"] = m["pickuuid"].AsUUID().ToString();
                row["error"] = "";
            }
            catch (Exception error)
            {
                row["as_uuid"] = "";
                row["error"] = error.GetType().Name;
            }
            if (!present)
            {
                // 941's own shape, which reaches the indexer with no member behind
                // it. Recorded beside the guarded read above so the row says what
                // the pin does and not only what Ferroan's port does.
                try
                {
                    OSD indexer = m["pickuuid"];
                    row["indexer"] = indexer is null ? "null" : Json(indexer);
                    row["indexer_error"] = "";
                }
                catch (Exception error)
                {
                    row["indexer"] = "";
                    row["indexer_error"] = error.GetType().Name;
                }
            }
            rows.Add(row);
        }
        return rows;
    }

    /// The permutation the pin's comparator produces, and the twenty entries it
    /// keeps after it. `LLClientView.cs` 4387-4389 sorts the dictionary's pairs by
    /// value and then cuts at `Constants.MaxProfilePicks`, so both are recorded:
    /// the cut is what makes the order observable in which picks a viewer is
    /// offered and not only in which comes first.
    static JsonArray Orders()
    {
        var rows = new JsonArray();
        rows.Add(Order(
            "the four names the review named",
            ["Zoo", "apple", "beta", "Éclair"]));
        rows.Add(Order(
            "twenty-three names with the case pair past the cut",
            PaddedNames(19)));
        rows.Add(Order(
            "twenty-four names with the case pair at the cut",
            PaddedNames(20)));
        rows.Add(Order(
            "the mixed-case name at the twentieth position",
            CasePairAtTheCut()));
        rows.Add(Order(
            "twenty-one names with the reviewed pair at the cut",
            ReviewPairAtTheCut()));
        rows.Add(Order(
            "twenty-one names with the accented pair at the cut",
            AccentedPairAtTheCut()));
        return rows;
    }

    /// The boundary the second review of Q860 named: nineteen two-digit names and
    /// then `Alpine` and `azalea`, twenty-one in all, so the cut at
    /// `Constants.MaxProfilePicks` lands between the two mixed-case names and the
    /// pick the viewer is offered is the one the comparator puts first. The two
    /// differ twice over — in the case of their first letter and in the primary
    /// weight of their second — and which of them comes first is decided by whether
    /// the runtime weighs the case before it has weighed the rest of the name. A
    /// comparison that answers at the first unequal code point decides on the `A`
    /// against the `a` and never reaches the `l` against the `z`; a whole-name
    /// comparison reaches the `l` against the `z` first and the case only if the
    /// two names are otherwise equal.
    static string[] ReviewPairAtTheCut()
    {
        var names = TwoDigitNames();
        names.Add("Alpine");
        names.Add("azalea");
        return names.ToArray();
    }

    /// Nineteen two-digit names, `01` up to `19`, which fill the first nineteen
    /// places of a twenty-one-name list under every order the reviews weighed:
    /// digits sort before letters under the installed culture and under UTF-8 byte
    /// order alike, so the cut at `Constants.MaxProfilePicks` lands between the two
    /// names that follow them whatever those names are.
    static List<string> TwoDigitNames()
    {
        var names = new List<string>();
        for (int index = 1; index <= 19; index++)
            names.Add(index.ToString("00"));
        return names;
    }

    /// The boundary the third review of Q860 named and its FIX asks for: the same
    /// nineteen names with `Éclair` and `Elm` in the last two places. Both names
    /// carry a precomposed capital É and the two differ at the second letter —
    /// `c` against `l` — so the accented initial is not the difference that
    /// decides; what decides is whether the compare weighs the whole name far
    /// enough to reach the `c` against the `l`. A comparator that ranks one code
    /// point at a time distinguishes U+00C9 from `E` and answers at the initial,
    /// which puts `Elm` in the twentieth place and cuts the id the pin keeps.
    static string[] AccentedPairAtTheCut()
    {
        var names = TwoDigitNames();
        names.Add("\u00c9clair");
        names.Add("Elm");
        return names.ToArray();
    }

    /// The review asked for a mixed-case name at the twentieth position, and
    /// neither case above puts one there: `apple` sorts ahead of every `p` name, so
    /// with nineteen or twenty of them the twentieth place is a `p` name and the
    /// whole case group is past the cut. Seventeen `a` names and `apple` leave the
    /// nineteenth place to `zebra`, so `Zebra` — the name differing from `zebra`
    /// only in its first letter's case — takes the twentieth and survives it, and
    /// `Zoo`, the name after it, is the first cut. UTF-8 byte order sorts `Z` before
    /// every lower-case letter, so it keeps `Zebra` and `Zoo` and cuts `apple` and
    /// `zebra`: a different twenty, not a different order of the same twenty.
    static string[] CasePairAtTheCut()
    {
        var names = new List<string>();
        for (int index = 1; index <= 17; index++)
            names.Add("a" + index.ToString("00"));
        names.Add("apple");
        names.Add("Zebra");
        names.Add("zebra");
        names.Add("Zoo");
        return names.ToArray();
    }

    /// Nineteen or twenty lower-case names — `p01` up to `p19` or `p20` — and then
    /// the four that decide the cut: a mixed-case pair differing only in case, a
    /// third capital name, and the lower-case name the review named. Under an en-US
    /// compare the four sit after every `p` name and among themselves in case order,
    /// so with nineteen of them the twentieth place is the last `p` name and the
    /// whole group is cut, and with twenty the first of the four survives the cut
    /// and the rest do not.
    static string[] PaddedNames(int padding)
    {
        var names = new List<string>();
        for (int index = 1; index <= padding; index++)
            names.Add("p" + index.ToString("00"));
        names.Add("Zebra");
        names.Add("zebra");
        names.Add("Zoo");
        names.Add("apple");
        return names.ToArray();
    }

    static JsonObject Order(string label, string[] input)
    {
        var spicks = new List<KeyValuePair<UUID, string>>();
        for (int index = 0; index < input.Length; index++)
        {
            spicks.Add(new KeyValuePair<UUID, string>(
                UUID.Parse(string.Format("00000000-0000-0000-0000-{0:x012}", index + 1)),
                input[index]));
        }
        spicks.Sort((a, b) => string.Compare(a.Value, b.Value));
        int npicks = spicks.Count > MaxProfilePicks ? MaxProfilePicks : spicks.Count;
        var sorted = new JsonArray();
        var cut = new JsonArray();
        foreach (KeyValuePair<UUID, string> pair in spicks)
            sorted.Add(pair.Value);
        for (int index = 0; index < npicks; index++)
            cut.Add(spicks[index].Value);
        return new JsonObject
        {
            ["label"] = label,
            ["input"] = Arr(input),
            ["sorted"] = sorted,
            ["npicks"] = npicks,
            ["cut"] = cut,
        };
    }

    /// The comparator one pair at a time, beside the ordinal answer the port
    /// replaces and the ignore-case answer, over the faces a pick name can carry:
    /// ASCII case, digits, the space and punctuation a name may hold, the accented
    /// letters NFD decomposes and the ones it does not, the compatibility forms,
    /// the sharp s, the two Turkish dotted letters, and the two scripts a
    /// Latin-only rule has no answer for.
    ///
    /// Beside those faces stands every ordered pair of [`Atoms`], and that second
    /// block is the measurement a whole-name collation is chosen against. The
    /// review asked for a few hundred pairs of whole names across ten categories —
    /// case, the two spellings of an accented letter, digits, spaces, hyphens and
    /// apostrophes, punctuation, control characters, other scripts, one name the
    /// beginning of another, and the pairs its own two reviews named — and the
    /// atoms between them carry all ten, so a cross product covers the ground
    /// systematically instead of by anyone's list of what to try. A pair already
    /// in the faces above is not recorded twice, so the rows are one answer each
    /// and the count is the count of answers.
    static JsonArray Pairs()
    {
        string[][] faces =
        {
            ["Zoo", "apple"],
            ["apple", "Apple"],
            ["A", "a"],
            ["a", "B"],
            ["Z", "a"],
            ["1", "a"],
            ["01", "a"],
            ["10", "9"],
            ["a", "1"],
            [" a", "a"],
            ["a b", "ab"],
            ["!", "a"],
            ["_", "a"],
            ["-", "a"],
            ["a-b", "ab"],
            ["a b", "a!b"],
            ["Éclair", "eclair"],
            ["\u00e9clair", "Eclair"],
            ["zebra", "Éclair"],
            ["Ü", "u"],
            ["ñ", "n"],
            ["ç", "c"],
            ["å", "a"],
            ["è", "e"],
            // One accented letter spelled two ways: `é` precomposed, and `e`
            // followed by the combining acute U+0301. The rank table cannot answer
            // this on its own, because it ranks code points singly and the question
            // is about a sequence. Both rows are here so the answer is measured in
            // the order the two names were given, and not assumed symmetric.
            ["\u00e9clair", "e\u0301clair"],
            ["e\u0301clair", "\u00e9clair"],
            ["Éclair", "apple"],
            ["Éclair", "beta"],
            ["Éclair", "Zoo"],
            ["ø", "o"],
            ["O", "ø"],
            ["ł", "l"],
            ["đ", "d"],
            ["æ", "a"],
            ["Æ", "ae"],
            ["ß", "s"],
            ["ss", "ß"],
            ["Straße", "STRASSE"],
            ["ﬁle", "file"],
            ["Ⅻ", "XII"],
            ["²", "2"],
            ["I", "ı"],
            ["i", "İ"],
            ["istanbul", "İSTANBUL"],
            // The case of the initial against the primary weight later in the name:
            // `Alpine` and `azalea` differ in both, and the whole-name compare
            // answers on the `l` against the `z` and reaches the case only when the
            // two names are otherwise equal. Every pair below is a face where a
            // comparison that answers at the first unequal code point gives the
            // other answer, which is what makes the recorded row a witness of that
            // split and not only another measurement of the runtime.
            ["Alpine", "azalea"],
            ["azalea", "Alpine"],
            ["Azalea", "alpine"],
            ["Apple", "apricot"],
            ["apricot", "Apple"],
            ["Alpine", "apple"],
            ["apple", "Alpine"],
            // Two controls on the same axis, where the first-letter case and the
            // primary weight agree, so a comparator that reads only the case still
            // answers correctly and the rows above are not evidence of a rule that
            // case never decides anything.
            ["alpine", "Azalea"],
            ["Alpine", "01"],
            ["a", "中"],
            ["中", "b"],
            ["日", "a"],
            // A control character as a whole name rather than inside one, and a
            // name the other begins with across an accent, which the `apple pie`
            // atom does not reach: the two differ where the shorter one runs out and
            // the accent sits on a letter they share.
            ["\u0001", "a"],
            ["Éclair", "Éclair aux amandes"],
            // The faces a table of per-character ranks could not answer and the
            // collation does: a name outside the BMP against a letter and against
            // DEL, DEL against a space, and the three the old tables ordered as a
            // cycle — U+206F before U+0020 by rank, U+0020 before U+007F by code
            // point and U+007F before U+206F by class. Each is recorded here so
            // what the collation answers for them is measured and not assumed.
            ["\uD83D\uDE00", "a"],
            ["a", "\uD83D\uDE00"],
            ["\uD83D\uDE00", "\u007f"],
            ["\u007f", " "],
            [" ", "\u007f"],
            ["\u206f", " "],
            ["\u206f", "\u007f"],
            ["", "a"],
            ["", ""],
            ["apple", "apple"],
        };
        var rows = new JsonArray();
        var recorded = new HashSet<string>();
        foreach (string[] face in faces)
        {
            rows.Add(Pair(face[0], face[1]));
            recorded.Add(face[0] + "\u0000" + face[1]);
        }
        foreach (string left in Atoms)
        {
            foreach (string right in Atoms)
            {
                // A pair the faces above already hold is not recorded twice: the
                // separator is a NUL, which no pick name below carries.
                if (recorded.Add(left + "\u0000" + right))
                    rows.Add(Pair(left, right));
            }
        }
        return rows;
    }

    /// The atoms [`Pairs`] takes its cross product over. Every one of them is a
    /// whole name a pick list can hold, and between them they carry each category
    /// the review named: three case forms of one word, an accented letter spelled
    /// precomposed, spelled decomposed and spelled unaccented, two digit names, a
    /// hyphen, an apostrophe, a space and an exclamation mark inside a name, a
    /// control character inside a name and DEL as one, three scripts a Latin-only
    /// rule has no answer for, and `apple pie`, the name `apple` is the beginning
    /// of. The four the reviews named are here so both of their pairs come out of
    /// the product as well as out of the faces. The empty name and a control
    /// character on their own are atoms too, and they are the two that decide
    /// whether the collation treats a name's ignorable and variable characters as
    /// weight at all: `""` against a letter answers -1 at the pin, and whether a
    /// control character carries any weight is the face a per-character rank
    /// table has no answer for.
    static readonly string[] Atoms =
    [
        "",
        "\u0001",
        "apple",
        "Apple",
        "APPLE",
        "Alpine",
        "azalea",
        "\u00c9clair",
        "e\u0301clair",
        "eclair",
        "Elm",
        "10",
        "9",
        "a-b",
        "a b",
        "a!b",
        "a'b",
        "a\u0007b",
        "\u007f",
        "中",
        "Борис",
        "αβγ",
        "apple pie",
    ];

    static JsonObject Pair(string left, string right) => new()
    {
        ["left"] = left,
        ["right"] = right,
        ["compare"] = string.Compare(left, right),
        ["ordinal"] = string.Compare(left, right, StringComparison.Ordinal),
        ["ignore_case"] = string.Compare(
            left,
            right,
            StringComparison.CurrentCultureIgnoreCase),
    };

    /// `UserProfileModule.Initialise` 294-304: `new OSHTTPURI(ProfileServerUri,
    /// true)`, then `IsResolvedHost` or a throw that leaves the region not started,
    /// and 304 replaces the configured text with `tmp.URI`. The first two rows are
    /// the ones the pin accepts, the third the one it refuses for being a host
    /// nothing resolves, and the last five the ones it refuses before it resolves
    /// anything — a non-HTTP scheme at `GridInfo.cs` 75-76, a text `new Uri` throws
    /// on at 96-101, and the empty text at 67-68, which returns with the `Empty`
    /// flag and never reaches the resolver. The uppercase row measures what 304
    /// writes back, `Host` being `DnsSafeHost.ToLowerInvariant()` at 79 and `URI`
    /// the `AbsoluteUri` at 84.
    static JsonArray Uris()
    {
        string[] texts =
        {
            "http://127.0.0.1:8001/",
            "http://localhost:8001/",
            "http://profile.invalid:8001/",
            "HTTP://LOCALHOST:8001",
            "http://127.0.0.1:8001/profiles?x=1",
            "ftp://127.0.0.1:21/",
            "not a uri",
            "",
        };
        var rows = new JsonArray();
        foreach (string text in texts)
        {
            var row = new JsonObject { ["text"] = text };
            try
            {
                OSHTTPURI uri = new(text, true);
                row["host"] = uri.Host;
                row["port"] = uri.Port;
                row["path"] = uri.Path;
                row["uri"] = uri.URI;
                row["valid_host"] = uri.IsValidHost;
                row["resolved_host"] = uri.IsResolvedHost;
                row["error"] = "";
            }
            catch (Exception error)
            {
                row["host"] = "";
                row["port"] = -1;
                row["path"] = "";
                row["uri"] = "";
                row["valid_host"] = false;
                row["resolved_host"] = false;
                row["error"] = error.GetType().Name;
            }
            rows.Add(row);
        }
        return rows;
    }

    static JsonArray Arr(string[] values)
    {
        var array = new JsonArray();
        foreach (string value in values)
            array.Add(value);
        return array;
    }

    static string Json(OSD value) => OSDParser.SerializeJsonString(value);
}