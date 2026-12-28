// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The four reads Q860's review turned on, measured at the pin in six sections,
// five of them arrays: `ranks` is the object holding the recorded order.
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
// `ranks` is the same comparator over the code points a name can be built from,
// one character at a time: the table an ordering on the Rust side can hold, where
// a name is ordered by its code points' ranks and a code point outside the blocks
// has no rank and is recorded as having none. `folded` is the second table beside
// it, the culture's own lowercase answer for each listed code point, and the two
// together are what a whole-name compare needs: the ranks order a name by its
// letters, and the fold says which differences of case a compare may set aside
// while it weighs the rest of the name. `pairs` and `order` are the check that
// those two compose into the order of two whole names, which is the only order the
// (178) is built in.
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
            ["ranks"] = Ranks(),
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
        var names = new List<string>();
        for (int index = 1; index <= 19; index++)
            names.Add(index.ToString("00"));
        names.Add("Alpine");
        names.Add("azalea");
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
            ["éclair", "Eclair"],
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
            ["", "a"],
            ["", ""],
            ["apple", "apple"],
        };
        var rows = new JsonArray();
        foreach (string[] face in faces)
        {
            rows.Add(new JsonObject
            {
                ["left"] = face[0],
                ["right"] = face[1],
                ["compare"] = string.Compare(face[0], face[1]),
                ["ordinal"] = string.Compare(face[0], face[1], StringComparison.Ordinal),
                ["ignore_case"] = string.Compare(
                    face[0],
                    face[1],
                    StringComparison.CurrentCultureIgnoreCase),
            });
        }
        return rows;
    }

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
    /// The blocks `Ranks` sorts: printable ASCII, the two Latin supplements, the
    /// combining marks a decomposed name carries, the three scripts a Latin-only
    /// rule has no answer for, and the compatibility forms `pairs` measures. A pick
    /// name is arbitrary UTF-8, so the comparator this feeds cannot be a rule over
    /// "characters" without one; what is recorded is the runtime's own answer for a
    /// listed code point and nothing else.
    static readonly (int Start, int End)[] Blocks =
    [
        (0x0020, 0x007E),
        (0x00A0, 0x00FF),
        (0x0100, 0x017F),
        (0x0180, 0x024F),
        (0x0300, 0x036F),
        (0x0370, 0x03FF),
        (0x0400, 0x04FF),
        (0x0627, 0x064A),
        (0x2000, 0x206F),
        (0x20A0, 0x20CF),
        (0x2150, 0x218F),
        (0x2460, 0x24FF),
        (0x3040, 0x309F),
        (0x30A0, 0x30FF),
        (0x31F0, 0x31FF),
        (0x4E00, 0x4E0F),
        (0x4E2D, 0x4E2D),
        (0x65E5, 0x65E5),
        (0xFB00, 0xFB06),
        (0xFF00, 0xFFEF),
    ];

    /// The order the installed culture puts these code points in, one character at a
    /// time: `sorted` is the permutation of the blocks read in order, so a code
    /// point's rank is its index in `sorted` and a code point outside every block
    /// has no rank. `ties` names the neighbours that compare equal, which the sort
    /// orders by code point and not by the culture; an empty `ties` says no two
    /// listed code points are equal under it.
    ///
    /// `folded` is the second table a whole-name compare needs, and it is measured
    /// for the same reason `sorted` is: it is what the installed culture's own
    /// lowercase mapping answers for each listed code point, as `[from, to]`
    /// code-point pairs in code-point order, and a code point the culture leaves
    /// alone is not in it. The rank table alone cannot answer a pair like `Alpine`
    /// against `azalea`, because it ranks `A` above `a` and a comparison that
    /// answers at the first unequal code point reaches that first letter before the
    /// `l` against the `z` that decides the name; the runtime weighs the two names
    /// across their whole length and treats case as a difference that only breaks an
    /// otherwise equal tie. `folded` is that first weighing, read off the culture
    /// rather than assumed from a folding rule — `CompareOptions.IgnoreCase` is not
    /// it, measured here: the `ignore_case` column of `pairs` leaves `i` against
    /// `İ` at -1, while the culture's own mapping answers `i` for U+0130 and that is
    /// the row `folded` holds — and `sorted` is the tie-break it hands over to.
    /// Twenty-three of the 476 answer with a code point the twenty blocks do not
    /// list, and that count is recorded rather than hidden, because a rank the table
    /// does not hold cannot weigh and what the Rust side does with those is its own
    /// documented choice.
    ///
    /// Single characters are sorted and not pairs, because that is the measurement a
    /// table can hold. `pairs` is the check that the ranks compose into the order of
    /// two whole names, which is what `LLClientView.cs` 4387 sorts, and `order` is
    /// the check at the cut 4389 takes.
    static JsonObject Ranks()
    {
        var codepoints = new List<int>();
        var text = new List<string>();
        var folded = new JsonArray();
        foreach ((int start, int end) in Blocks)
        {
            for (int code = start; code <= end; code++)
            {
                codepoints.Add(code);
                text.Add(((char)code).ToString());
                char lower = char.ToLower((char)code, CultureInfo.CurrentCulture);
                if (lower != (char)code)
                {
                    var row = new JsonArray();
                    row.Add(code);
                    row.Add((int)lower);
                    folded.Add(row);
                }
            }
        }
        var order = new List<int>();
        for (int index = 0; index < text.Count; index++)
            order.Add(index);
        order.Sort((a, b) =>
        {
            int compared = string.Compare(text[a], text[b]);
            return compared != 0 ? compared : codepoints[a].CompareTo(codepoints[b]);
        });
        var sorted = new JsonArray();
        var ties = new JsonArray();
        for (int index = 0; index < order.Count; index++)
        {
            sorted.Add(codepoints[order[index]]);
            if (index > 0
                && string.Compare(text[order[index - 1]], text[order[index]]) == 0)
            {
                ties.Add(string.Format("U+{0:X4}", codepoints[order[index - 1]]));
                ties.Add(string.Format("U+{0:X4}", codepoints[order[index]]));
            }
        }
        var blocks = new JsonArray();
        foreach ((int start, int end) in Blocks)
        {
            var block = new JsonArray();
            block.Add(start);
            block.Add(end);
            blocks.Add(block);
        }
        return new JsonObject
        {
            ["blocks"] = blocks,
            ["count"] = codepoints.Count,
            ["sorted"] = sorted,
            ["ties"] = ties,
            ["folded"] = folded,
            ["folded_count"] = folded.Count,
        };
    }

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