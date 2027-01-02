// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Landmark oracle for Q482e (P4.G9.8e).
//
// Records what the pinned C# answers for the landmark asset door the Rust port
// is checked against, so the port is measured against the reference and not
// against itself:
//   - the AssetLandmark(AssetBase) decode (Source/OpenSim.Framework/
//     AssetLandmark.cs 64-113) over the text InventoryAccessModule.GenerateLandmark
//     writes, the text HGInventoryAccessModule.GenerateLandmark writes, every
//     literal the pin's own AssetLandmarkTests carries and a set of adversarial
//     inputs, recording Version, RegionID, Position, RegionHandle and
//     Gatekeeper, or the FormatException's type and message;
//   - AssetLandmark.TryParseScalar's two halves (AssetLandmark.cs 121-125) over
//     a literal set, under the invariant culture, under the culture the pin
//     forces and under de-DE, with the culture names measured at the moment
//     each run happens and the pin's own private method invoked by reflection;
//   - Util.CompareRegionHandles' seven-argument overload
//     (Source/OpenSim.Framework/Util.cs 484-496), which
//     EntityTransferModule.RequestTeleportLandmark 1660 calls, over the
//     identity, edge, outside, negative-loc, signed-promotion and
//     double-sum cases, plus the UIntsToLong / RegionHandleToWorldLoc round
//     trips and the three overloads' signatures read off the compiled
//     assembly;
//   - the two sentences, read out of the pinned source text rather than
//     executed, because llTeleportAgent needs a script host and a
//     TaskInventory: "llTeleportAgent: Could not find landmark '...' in the
//     object's inventory." (Source/Phlox.ScriptEngine/LSLSystemAPI.cs 4630)
//     and "Landmark region not found"
//     (Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/
//     EntityTransferModule.cs 1656, and again in HGEntityTransferModule.cs
//     568). The second of the two call sites IS run by the fifth subject
//     below, and the row stays because it records the sentence's own line and
//     a digest of the whole file, which a running handler cannot;
//   - Q949, what the server does with each ANSWER to a landmark or a map
//     lookup: the asset and grid answers are arranged per case and the pinned
//     handler's own reply, failure sentence or silence is recorded off a real
//     client's outbox. See LookupOutcomes.cs.
//
// It writes fixtures/landmark/round.json and the SHA256SUMS beside it; ordinary
// `cargo xtask check` does not run it. `cargo xtask landmark verify` rebuilds and
// requires the same bytes, and requires the sums to name the committed file.
// See README.md.

using System.Buffers.Binary;
using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework;

static class Program
{
    // ── The literals the pin's own tests carry ───────────────────────────────
    // Tests/OpenSim.Framework.Tests/AssetLandmarkTests.cs 22 and 23. The handle
    // is Util.UIntsToLong(256000, 256000), so the identity case below is a
    // region whose own handle is the one the landmark carries.
    internal const string Region = "6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f";
    internal const ulong Handle = 1099511628032000UL;
    const string Gatekeeper = "http://grid.example:8002";
    const string Nil = "00000000-0000-0000-0000-000000000000";

    /// <summary>The asset id every decode case is built over. Fixed, because the
    /// pin's own test passes UUID.Random() and a recording must not carry a
    /// per-run value even where the decode never reads it.</summary>
    internal static readonly UUID AssetId = new("4c4d0000-0000-4000-8000-000000000000");

    static int Main(string[] args)
    {
        var writing = false;
        var revision = "";
        var fixtures = "";
        for (var i = 0; i < args.Length; i++)
        {
            if (args[i] == "generate")
                writing = true;
            else if (args[i] == "verify")
                writing = false;
            else if (args[i] == "--revision" && i + 1 < args.Length)
                revision = args[++i];
            else if (!args[i].StartsWith("--"))
                fixtures = args[i];
        }
        if (fixtures.Length == 0 || revision.Length == 0)
        {
            Console.Error.WriteLine("usage: LandmarkOracle generate|verify <dir> --revision <sha>");
            return 2;
        }

        // The fixture path is absolute by the time the working directory moves,
        // and the directory has to move: the lookup rig's scene loads its
        // service connectors' plugin dlls by bare name, which LoadFrom resolves
        // from the current directory. The source-text rows are read through
        // PinnedLine, which resolves beside the executable rather than from the
        // working directory, so they are unaffected. Same switch as
        // tools/presence-module-oracle makes, for the same reason.
        fixtures = Path.GetFullPath(fixtures);
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        // Fail closed on a runtime that is not the one the pin ships against,
        // the way tools/xmlrpc-oracle does: a different major would answer the
        // culture and float questions differently and the recording would be
        // about the wrong runtime.
        var runtime = RuntimeInformation.FrameworkDescription;
        if (!runtime.Contains(".NET 10.", StringComparison.Ordinal))
        {
            Console.Error.WriteLine("landmark: unexpected runtime " + runtime);
            return 1;
        }

        var savedCulture = CultureInfo.CurrentCulture;
        var savedDefault = CultureInfo.DefaultThreadCurrentCulture;
        try
        {
            var round = Build(revision, runtime);
            var json = JsonSerializer.Serialize(round, Options()) + "\n";
            var written = new UTF8Encoding(false).GetBytes(json);
            var path = Path.Combine(fixtures, "round.json");
            if (writing)
            {
                Directory.CreateDirectory(fixtures);
                File.WriteAllBytes(path, written);
                File.WriteAllText(Path.Combine(fixtures, "SHA256SUMS"), SumsLine(written));
                Console.WriteLine($"landmark: wrote {path}");
                return 0;
            }
            if (!File.Exists(path))
            {
                Console.Error.WriteLine("landmark: missing round.json");
                return 1;
            }
            var committedBytes = File.ReadAllBytes(path);

            // The sums are checked before the comparison and fail closed on a
            // missing file, because they are the leg a reader of the tree has and
            // the comparison is not: verify rebuilds the recording and requires
            // these bytes, so a changed round.json cannot pass it however the sums
            // read. What the sums carry is the name of the file the pin answered
            // for, which is what a test reading one section out of it -- the Rust
            // replay of lookupOutcomes -- has to go by. They cover round.json and
            // nothing else: the README beside it is prose, and the source rows
            // carry their own fileSha256 of each pinned C# file.
            var sums = Path.Combine(fixtures, "SHA256SUMS");
            if (!File.Exists(sums))
            {
                Console.Error.WriteLine("landmark: missing SHA256SUMS");
                return 1;
            }
            if (File.ReadAllText(sums) != SumsLine(committedBytes))
            {
                Console.Error.WriteLine("landmark: SHA256SUMS does not name the committed round.json");
                return 1;
            }
            var committed = Encoding.UTF8.GetString(committedBytes);
            if (committed == json)
            {
                Console.WriteLine("landmark: fixture matches");
                return 0;
            }
            if (OnlyTheRuntimeMoved(committed, json))
            {
                // tools/xmlrpc-oracle and tools/library-oracle both keep the
                // recorded runtime out of the compared bytes for this reason: a
                // runner whose patch moves independently of the fixtures must
                // not fail verify on the patch number alone. Every other byte
                // of the recording is compared exactly.
                Console.WriteLine(
                    "landmark: fixture matches apart from the runtime patch "
                    + Field(committed, "runtime") + " -> " + Field(json, "runtime"));
                return 0;
            }
            Console.Error.WriteLine("landmark: fixture does not match the pinned behavior");
            return 1;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(
                "landmark: " + error.GetType().Name + ": " + error.Message
                + Environment.NewLine + error.StackTrace);
            return 1;
        }
        finally
        {
            CultureInfo.CurrentCulture = savedCulture;
            CultureInfo.DefaultThreadCurrentCulture = savedDefault;
        }
    }

    static JsonSerializerOptions Options() =>
        new()
        {
            WriteIndented = true,
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        };

    /// <summary>The one line fixtures/landmark/SHA256SUMS holds: lowercase hex,
    /// two spaces, the name, which is the form `sha256sum` writes and the four
    /// capture fixtures under fixtures/ keep -- script-teleport, seated-cross,
    /// seeded-sit and object-cross, each of which a replay test compares against
    /// the same way. One file, one line, and the name is not a variable because
    /// the directory holds exactly one recorded file.</summary>
    static string SumsLine(byte[] bytes) =>
        Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant() + "  round.json\n";

    // ── The recording ────────────────────────────────────────────────────────

    static Round Build(string revision, string runtime)
    {
        var round = new Round { Pin = revision, Runtime = runtime, Method = Method() };
        round.Utf8 = MeasureUtf8();
        round.Decode = DecodeCases();
        round.Scalars = ScalarCases();
        round.Culture = MeasureCulture();
        round.CompareRegionHandles = MeasureCompare();
        round.SourceText = SourceSentences();
        round.LookupOutcomes = LookupRig.Measure();
        return round;
    }

    static string Method() =>
        "Measured by running the pinned OpenSim.Framework at the revision in the pin field on "
        + "the runtime in the runtime field, not by reading the C#. Every decode row builds an "
        + "AssetBase carrying the recorded bytes and calls the pin's own AssetLandmark(AssetBase) "
        + "constructor, whose private InternData() (Source/OpenSim.Framework/AssetLandmark.cs "
        + "64-113) does the walk, and records Version, RegionID, Position, RegionHandle and "
        + "Gatekeeper, or the FormatException's type and message; inputBytes is the asset's raw "
        + "bytes in hex and decodedText is what Util.UTF8.GetString (Util.cs 253, Encoding.UTF8) "
        + "makes of them, with every code point above U+007E spelled <U+XXXX> so the fixture stays "
        + "ASCII. The scalar rows call float.TryParse with NumberStyles.Float and "
        + "CultureInfo.InvariantCulture for the first half and the two-argument float.TryParse for "
        + "the second, and also invoke the pin's own private static AssetLandmark.TryParseScalar "
        + "(AssetLandmark.cs 121-125) by reflection, so the recorded verdict is the pin's method "
        + "and not a copy of it. The culture is the pin's and is set before every measurement: "
        + "Culture.SetCurrentCulture() and Culture.SetDefaultCurrentCulture() (Culture.cs 99-107) "
        + "are the two statements ProcessSetupService.Apply "
        + "(Source/OpenSim.Server.Base/Hosting/ProcessSetupService.cs 31-35) runs, and "
        + "ProcessSetupOptions defaults both of their guards to true "
        + "(ProcessSetupOptions.cs 18-19, read at the pin, not run here because Apply also "
        + "rewrites the HTTP defaults and the thread pool). The recorded culture names therefore "
        + "do not depend on the runner's locale; the de-DE world is the culture the pin's own "
        + "AssetLandmarkTests.APositionWrittenInTheInvariantCultureIsReadInAnyCulture sets. "
        + "ANSWER, MEASURED: TryParseScalar's current-culture half IS reachable at the pin and is "
        + "NOT a no-op, so the expectation that forcing en-US makes it inert is falsified by this "
        + "recording. Culture.SetCurrentCulture() does force en-US and the second half does run "
        + "under it, but the two halves ask for different styles: the first asks for "
        + "NumberStyles.Float, the two-argument float.TryParse for NumberStyles.Float | "
        + "NumberStyles.AllowThousands. Where they differ, the scalar rows show which half supplied "
        + "the value. Under the pin's en-US the two halves disagree on four of the 22 texts, and "
        + "TryParseScalar short-circuits on the first, so its verdict is the invariant answer "
        + "everywhere except the two comma-separated texts, which the second half supplies at the "
        + "wrong magnitude. \"1,000\" is refused by the first half and read as 1000 by the "
        + "second, so a landmark line local_pos 1,000 2 3 decodes with X=1000 rather than "
        + "being refused. "
        + "\"10,5\" is refused by the first half and read as 105 by the second under the pin's "
        + "en-US, and as 10.5 under de-DE: .NET strips the group separator without checking "
        + "NumberGroupSizes, which en-US declares as [3] while the group here is a single digit, so "
        + "a legacy comma-decimal position is silently rescaled by ten instead of being refused, "
        + "and the same bytes decode to different positions in different cultures. \"Infinity\" and "
        + "\"-Infinity\" are read by the first half and refused by the second, because "
        + "CultureInfo(\"en-US\", false).NumberFormat.PositiveInfinitySymbol is the U+221E sign "
        + "rather than the word, so a port that keeps only the current-culture half loses them; "
        + "\"NaN\" is read by both. \"1e39\" is read by the first half as +Infinity rather than "
        + "overflowing, so an out-of-range local_pos decodes to Infinity and does not throw. The "
        + "de-DE world is recorded because it is the culture the pin's own test sets and because it "
        + "is the only one of the three in which \"10,5\" means 10.5. The CompareRegionHandles rows "
        + "call the seven-argument overload "
        + "(ulong, Vector3, int, int, int, int, out Vector3) at Util.cs 484-496, the one "
        + "EntityTransferModule.RequestTeleportLandmark 1660 calls with GridRegion's int "
        + "RegionLocX, RegionLocY, RegionSizeX and RegionSizeY; all three overloads' signatures "
        + "are read off the compiled assembly so the recording shows which ones exist. The rows "
        + "under sourceText are SOURCE-TEXT recordings and not behavioural ones: the oracle reads "
        + "the four pinned .cs files the build copied beside it, requires its marker to occur "
        + "exactly once, and records the verbatim source line, its 1-based line number and a "
        + "SHA-256 of the whole file. Five of the rows are kind \"source-text\" and carry the "
        + "sentence composed from the string literals on that line; one is kind \"source-category\" "
        + "and carries the ThrottleOutPacketType member the line delivers on, because a line naming "
        + "a category holds no string literal for the sentence half to read. A pin move that "
        + "rewrites a sentence, a category or the line, changes a recorded byte and fails verify. "
        + "The lookupOutcomes section is the fifth subject and the first that runs a handler rather "
        + "than a method: per case the asset, grid and grid-user answers are arranged, a pinned "
        + "packet 65 or 309 is handed to a real LLClientView over a TestLLUDPServer that is never "
        + "started, and the handler's own answer is read off that server's outbox as the packet the "
        + "pin put there with its throttle category and its bytes, beside the calls the three "
        + "services actually received. See LookupOutcomes.cs for the rig and for the three things "
        + "it cannot see. ANSWER, MEASURED: three of the six call sites the sourceText rows read "
        + "ARE reachable and are run under lookupOutcomes -- RequestTeleportLandmark, "
        + "HandleTeleportLandmarkRequest and SendRegionHandle -- and the two that are not are "
        + "llTeleportAgent's, which needs a script host and a TaskInventory, and the hypergrid "
        + "sibling's, which no Ferroan call site reaches. The source-text row for a sentence a "
        + "run also produces stays recorded beside it, because the row carries the sentence's own "
        + "line number and a digest of the whole file and the run carries neither.";

    // ── Culture ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The culture the walk runs under. <see cref="Culture.SetCurrentCulture"/>
    /// and <see cref="Culture.SetDefaultCurrentCulture"/> are called here so the
    /// recorded names are the pin's and not the runner's.
    /// </summary>
    static void ForcePinCulture()
    {
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
    }

    static void ForceDeDeCulture()
    {
        // What the pin's own test sets at AssetLandmarkTests.cs 101.
        CultureInfo.CurrentCulture = new CultureInfo("de-DE");
    }

    static CultureFacts MeasureCulture()
    {
        var facts = new CultureFacts
        {
            ProcessSetup =
                "Culture.SetCurrentCulture() and Culture.SetDefaultCurrentCulture() "
                + "(Source/OpenSim.Framework/Culture.cs 99-107), the two statements "
                + "ProcessSetupService.Apply (Source/OpenSim.Server.Base/Hosting/ProcessSetupService.cs "
                + "31-35) runs; ProcessSetupOptions.SetCurrentCulture and "
                + ".SetDefaultCurrentCulture both default to true "
                + "(Source/OpenSim.Server.Base/Hosting/ProcessSetupOptions.cs 18-19).",
            // Culture.FormatProvider is typed IFormatProvider, so the name is read
            // back off the CultureInfo object it actually carries.
            FormatProvider = ((CultureInfo)Culture.FormatProvider).Name,
        };

        ForcePinCulture();
        facts.CurrentCultureIsThePinCulture = ReferenceEquals(CultureInfo.CurrentCulture, Culture.FormatProvider);
        facts.Worlds.Add(MeasureWorld("pin-forced", CommaDecimalVerdict(), GroupedVerdict()));

        // A thread started after the pin's default is set is what a frame thread
        // is: DefaultThreadCurrentCulture is what reaches it, so measure it there
        // rather than assuming the main thread's answer carries over.
        string threadCulture = null;
        string threadDefault = null;
        var worker = new Thread(
            () =>
            {
                threadCulture = CultureInfo.CurrentCulture.Name;
                threadDefault = CultureInfo.DefaultThreadCurrentCulture?.Name;
            });
        worker.Start();
        worker.Join();
        var started = new World
        {
            Name = "pin-forced-new-thread",
            CurrentCulture = threadCulture ?? "<unset>",
            DefaultThreadCurrentCulture = threadDefault ?? "<null>",
        };
        var separator = CultureInfo.GetCultureInfo(started.CurrentCulture);
        started.DecimalSeparator = separator.NumberFormat.NumberDecimalSeparator;
        started.GroupSeparator = separator.NumberFormat.NumberGroupSeparator;
        var savedThread = CultureInfo.CurrentCulture;
        CultureInfo.CurrentCulture = separator;
        started.CommaDecimalSecondHalf = CommaDecimalVerdict();
        started.GroupedSecondHalf = GroupedVerdict();
        CultureInfo.CurrentCulture = savedThread;
        facts.Worlds.Add(started);

        ForceDeDeCulture();
        facts.Worlds.Add(MeasureWorld("de-de", CommaDecimalVerdict(), GroupedVerdict()));
        return facts;
    }

    static World MeasureWorld(string name, Verdict commaDecimal, Verdict grouped)
    {
        var culture = CultureInfo.CurrentCulture;
        return new World
        {
            Name = name,
            CurrentCulture = culture.Name,
            DefaultThreadCurrentCulture = CultureInfo.DefaultThreadCurrentCulture?.Name,
            DecimalSeparator = culture.NumberFormat.NumberDecimalSeparator,
            GroupSeparator = culture.NumberFormat.NumberGroupSeparator,
            CommaDecimalSecondHalf = commaDecimal,
            GroupedSecondHalf = grouped,
        };
    }

    /// <summary>The second half's answer for the comma-decimal a legacy server
    /// would have written under its own culture.</summary>
    static Verdict CommaDecimalVerdict() => SecondHalf("10,5");

    static Verdict GroupedVerdict() => SecondHalf("1,000");

    static Verdict SecondHalf(string text)
    {
        var ok = float.TryParse(text, out var value);
        return new Verdict { Ok = ok, Bits = F32Bits(value) };
    }

    // ── UTF-8 ────────────────────────────────────────────────────────────────

    static Utf8Facts MeasureUtf8()
    {
        // Util.UTF8 is Encoding.UTF8 (Util.cs 253), whose invalid bytes become
        // U+FFFD rather than throwing. Measure that instead of asserting it.
        var bytes = new byte[] { 0x41, 0xC3, 0x28, 0xFF, 0x42 };
        string decoded;
        var threw = false;
        try
        {
            decoded = Escape(Util.UTF8.GetString(bytes));
        }
        catch (Exception)
        {
            threw = true;
            decoded = null;
        }
        return new Utf8Facts
        {
            WebName = Util.UTF8.WebName,
            InvalidBytesDecodeThrew = threw,
            InvalidBytesDecoded = decoded,
            Note =
                "Util.UTF8 is the public static Encoding field at Source/OpenSim.Framework/Util.cs "
                + "253, initialised to Encoding.UTF8. AssetLandmark.InternData 66 reads the asset "
                + "through it, so invalid bytes reach the walk as U+FFFD and never as an exception; "
                + "the invalid-utf8 decode rows record what the walk then reads, and each row's "
                + "decodedText spells the substitution out.",
        };
    }

    // ── Decode ───────────────────────────────────────────────────────────────

    static List<DecodeCase> DecodeCases()
    {
        var inputs = DecodeInputs();
        var cases = new List<DecodeCase>(inputs.Count);
        foreach (var input in inputs)
        {
            if (input.World == "de-de")
                ForceDeDeCulture();
            else
                ForcePinCulture();
            cases.Add(RunDecode(input));
        }
        return cases;
    }

    static DecodeCase RunDecode(DecodeInput input)
    {
        var record = new DecodeCase
        {
            Name = input.Name,
            Origin = input.Origin,
            World = input.World,
            DataKind = input.Data is null ? "null" : "bytes",
            InputBytes = input.Data is null ? "" : Convert.ToHexString(input.Data).ToLowerInvariant(),
        };
        // What the walk itself sees: InternData 66 substitutes string.Empty for
        // a null Data, so a null asset decodes as the empty text.
        record.DecodedText = Escape(input.Data is null ? string.Empty : Util.UTF8.GetString(input.Data));

        var asset = new AssetBase(AssetId, "lm", (sbyte)AssetType.Landmark, UUID.Zero.ToString())
        {
            Data = input.Data,
        };
        try
        {
            var landmark = new AssetLandmark(asset);
            record.Outcome = "read";
            record.Version = landmark.Version;
            record.RegionId = landmark.RegionID.ToString();
            record.PositionBits = new List<string>
            {
                F32Bits(landmark.Position.X),
                F32Bits(landmark.Position.Y),
                F32Bits(landmark.Position.Z),
            };
            record.Position = Float(landmark.Position.X) + "," + Float(landmark.Position.Y) + "," + Float(landmark.Position.Z);
            record.RegionHandle = landmark.RegionHandle.ToString(CultureInfo.InvariantCulture);
            record.RegionHandleBits = U64Bits(landmark.RegionHandle);
            record.Gatekeeper = landmark.Gatekeeper;
        }
        catch (Exception error)
        {
            record.Outcome = "throw";
            record.ErrorType = error.GetType().Name;
            record.ErrorMessage = error.Message;
        }
        return record;
    }

    static List<DecodeInput> DecodeInputs()
    {
        var inputs = new List<DecodeInput>();

        void Add(string name, string origin, string world, byte[] data) =>
            inputs.Add(new DecodeInput { Name = name, Origin = origin, World = world, Data = data });

        void AddText(string name, string origin, string world, string text) =>
            Add(name, origin, world, Bytes(text));

        // The two texts the simulator writes, built the way the modules build
        // them rather than transcribed, so the recording carries their own
        // formatting and not a copy of it.
        Add(
            "simulator-written",
            "InventoryAccessModule.GenerateLandmark 309-312; pin test "
                + "ALandmarkWrittenByThisSimulatorIsRead 43-52",
            "pin-forced",
            Bytes(string.Format(
                CultureInfo.InvariantCulture.NumberFormat,
                "Landmark version 2\nregion_id {0}\nlocal_pos {1} {2} {3}\nregion_handle {4}\n",
                Region,
                128.5f,
                64.25f,
                22.75f,
                Handle)));
        Add(
            "hypergrid-written",
            "HGInventoryAccessModule.GenerateLandmark 278-282; pin test "
                + "AHypergridLandmarkIsReadWithItsGatekeeper 54-63",
            "pin-forced",
            Bytes(string.Format(
                Culture.FormatProvider,
                "Landmark version 2\nregion_id {0}\nlocal_pos {1} {2} {3}\nregion_handle {4}\ngatekeeper {5}\n",
                Region,
                10.5f,
                20f,
                30.125f,
                Handle,
                Gatekeeper)));

        // Every literal of the pin's own two theories, verbatim.
        var shortOrReordered = new[]
        {
            ("Landmark version 2\nregion_id {0}\nlocal_pos 1 2 3\n", "viewer-minimum-no-region-handle"),
            ("Landmark version 2\nregion_id {0}\nlocal_pos 1 2 3\nregion_handle\n", "region-handle-line-with-no-value"),
            ("Landmark version 2\nregion_id {0}\nlocal_pos 1 2 3\nregion_handle \n", "region-handle-trailing-space"),
            (
                "Landmark version 2\r\nregion_id  {0} \r\nlocal_pos  1   2  3 \r\nregion_handle 1099511628032000\r\n",
                "crlf-line-endings-and-extra-spaces"),
            (
                "Landmark version 2\ngatekeeper http://grid.example:8002\nlocal_pos 1 2 3\nregion_id {0}\nregion_handle 1099511628032000\n",
                "reordered-gatekeeper-before-region-id"),
        };
        for (var i = 0; i < shortOrReordered.Length; i++)
        {
            var (format, name) = shortOrReordered[i];
            AddText(
                name,
                $"pin test AShortOrReorderedLandmarkIsRead InlineData[{i}] 65-78",
                "pin-forced",
                string.Format(format, Region));
        }

        var refused = new[]
        {
            "",
            "not a landmark",
            "Landmark version 2",
            "Landmark version 2\n",
            "Landmark version 2\nregion_id\nlocal_pos 1 2 3\n",
            "Landmark version 2\nregion_id 1234\nlocal_pos 1 2 3\n",
            "Landmark version 2\nregion_id {0}\n",
            "Landmark version 2\nregion_id {0}\nlocal_pos\n",
            "Landmark version 2\nregion_id {0}\nlocal_pos 1 2\nregion_handle 1099511628032000\n",
        };
        for (var i = 0; i < refused.Length; i++)
        {
            AddText(
                "refused-" + RefusedName(i),
                $"pin test ALandmarkWithoutRegionOrPositionIsRefused InlineData[{i}] 80-93",
                "pin-forced",
                string.Format(refused[i], Region));
        }

        // ── Adversarial ──────────────────────────────────────────────────────
        const string Adversarial = "adversarial (Q482e)";
        const string Head = "Landmark version 2\nregion_id " + Region + "\n";

        AddText("key-glued-to-its-value", Adversarial, "pin-forced",
            "region_id" + Region + "\nlocal_pos 1 2 3\n");
        AddText("repeated-region-id-last-invalid", Adversarial, "pin-forced",
            Head + "region_id 1234\nlocal_pos 1 2 3\n");
        AddText("repeated-region-id-last-valid", Adversarial, "pin-forced",
            "Landmark version 2\nregion_id 1234\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("all-nil-region-id", Adversarial, "pin-forced",
            "Landmark version 2\nregion_id " + Nil + "\nlocal_pos 1 2 3\n");
        AddText("nil-region-id-then-valid", Adversarial, "pin-forced",
            "Landmark version 2\nregion_id " + Nil + "\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("region-id-upper-case-key", Adversarial, "pin-forced",
            "Landmark version 2\nREGION_ID " + Region + "\nlocal_pos 1 2 3\n");
        AddText("local-pos-five-scalars", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3 4 5\n");
        AddText("local-pos-two-scalars-then-a-good-one", Adversarial, "pin-forced",
            Head + "local_pos 1 2\nlocal_pos 4 5 6\n");
        AddText("local-pos-partial-then-a-good-one", Adversarial, "pin-forced",
            Head + "local_pos 1 abc 3\nlocal_pos 4 5 6\n");
        AddText("local-pos-good-then-invalid", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nlocal_pos 4 abc\n");
        AddText("tab-separated-keys-and-scalars", Adversarial, "pin-forced",
            "Landmark version 2\nregion_id\t" + Region + "\nlocal_pos\t1\t2\t3\nregion_handle\t"
                + Handle.ToString(CultureInfo.InvariantCulture) + "\n");
        AddText("landmark-version-with-no-number", Adversarial, "pin-forced",
            "Landmark version\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("landmark-version-2x", Adversarial, "pin-forced",
            "Landmark version 2x\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("landmark-version-with-trailing-text", Adversarial, "pin-forced",
            "Landmark version 2 extra\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("landmark-key-without-the-version-word", Adversarial, "pin-forced",
            "Landmark 2\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("landmark-version-negative", Adversarial, "pin-forced",
            "Landmark version -3\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("landmark-version-with-a-plus", Adversarial, "pin-forced",
            "Landmark version +2\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("landmark-version-past-int", Adversarial, "pin-forced",
            "Landmark version 99999999999999\nregion_id " + Region + "\nlocal_pos 1 2 3\n");
        AddText("region-handle-overflow-past-ulong", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nregion_handle 18446744073709551616\n");
        AddText("region-handle-ulong-max", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nregion_handle 18446744073709551615\n");
        AddText("region-handle-leading-plus", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nregion_handle +"
                + Handle.ToString(CultureInfo.InvariantCulture) + "\n");
        AddText("region-handle-negative", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nregion_handle -1\n");
        AddText("region-handle-thousands-separated", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nregion_handle 1,099,511,628,032,000\n");
        AddText("region-handle-repeated-last-invalid", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nregion_handle " + Handle
                + "\nregion_handle 18446744073709551616\n");
        AddText("unknown-key-ignored", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\nfoo bar\nbaz\n");
        AddText("blank-and-separator-only-lines", Adversarial, "pin-forced",
            "\n   \n\t\n" + Head + "local_pos 1 2 3\n");
        AddText("no-trailing-newline", Adversarial, "pin-forced",
            "Landmark version 2\nregion_id " + Region + "\nlocal_pos 1 2 3\nregion_handle "
                + Handle.ToString(CultureInfo.InvariantCulture));
        AddText("carriage-return-only-line-endings", Adversarial, "pin-forced",
            "Landmark version 2\rregion_id " + Region + "\rlocal_pos 1 2 3\r");
        AddText("gatekeeper-with-inner-spaces", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\ngatekeeper http://grid.example:8002 / a path\n");
        AddText("gatekeeper-repeated-last-wins", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\ngatekeeper http://first.example\ngatekeeper " + Gatekeeper + "\n");
        AddText("gatekeeper-line-with-no-value", Adversarial, "pin-forced",
            Head + "local_pos 1 2 3\ngatekeeper\n");
        AddText("local-pos-negative-and-fractional", Adversarial, "pin-forced",
            Head + "local_pos -1.5 -2.25 -3.125\n");
        AddText("local-pos-exponents", Adversarial, "pin-forced",
            Head + "local_pos 1e2 1E2 1e+2\n");
        AddText("local-pos-group-separated-x", Adversarial, "pin-forced",
            Head + "local_pos 1,000 2 3\n");
        AddText("local-pos-nan", Adversarial, "pin-forced",
            Head + "local_pos NaN 2 3\n");
        AddText("local-pos-infinities", Adversarial, "pin-forced",
            Head + "local_pos Infinity -Infinity 3\n");
        AddText("local-pos-f32-overflow", Adversarial, "pin-forced",
            Head + "local_pos 1e39 2 3\n");
        AddText("local-pos-f32-underflow", Adversarial, "pin-forced",
            Head + "local_pos 7e-40 2 3\n");
        AddText("local-pos-negative-zero", Adversarial, "pin-forced",
            Head + "local_pos -0 2 3\n");

        // The legacy comma-decimal the doc comment at AssetLandmark.cs 117-120
        // describes, in both cultures: refused under the pin's en-US, read under
        // the de-DE the pin's own test sets.
        var comma = "Landmark version 2\nregion_id " + Region
            + "\nlocal_pos 10,5 20,25 30\nregion_handle " + Handle
            + "\n";
        AddText("legacy-comma-decimal-under-the-pin-culture", Adversarial, "pin-forced", comma);
        AddText("legacy-comma-decimal-under-de-de", Adversarial, "de-de", comma);

        // Invalid UTF-8 and the two empty assets.
        Add("invalid-utf8-in-an-ignored-line", Adversarial + "; invalid bytes", "pin-forced",
            Raw(
                Bytes("Landmark version 2\nregion_id " + Region + "\nlocal_pos 1 2 3\nnote "),
                new byte[] { 0xC3, 0x28 },
                Bytes(" tail\n")));
        Add("invalid-utf8-in-the-region-id-line", Adversarial + "; invalid bytes", "pin-forced",
            Raw(
                Bytes("Landmark version 2\nregion_id "),
                new byte[] { 0xC3, 0x28 },
                Bytes("\nlocal_pos 1 2 3\n")));
        Add("invalid-utf8-alone", Adversarial + "; invalid bytes", "pin-forced",
            new byte[] { 0xC3 });
        Add("invalid-utf8-lone-continuation", Adversarial + "; invalid bytes", "pin-forced",
            new byte[] { 0xFF, 0x41, 0x42 });
        Add("empty-data", Adversarial, "pin-forced", new byte[0]);
        Add("null-data", Adversarial, "pin-forced", null);

        return inputs;
    }

    static string RefusedName(int index) =>
        new[]
        {
            "empty-text",
            "not-a-landmark",
            "version-line-only",
            "version-line-only-with-a-newline",
            "region-id-with-no-value",
            "region-id-that-is-not-a-uuid",
            "no-local-pos",
            "local-pos-with-no-value",
            "local-pos-with-two-scalars",
        }[index];

    // ── Scalars ──────────────────────────────────────────────────────────────

    static readonly string[] ScalarTexts =
    {
        "10", "10.5", "10,5", ".5", "5.", "+3", "-0", "1e5", "1E5", "1e+5", " 7 ", "",
        "NaN", "Infinity", "-Infinity", "0x10", "1d", "1,000", "3.4028235e38", "1e39",
        "inf", "7e-40",
    };

    static List<ScalarCase> ScalarCases()
    {
        var invariant = new List<Verdict>();
        var pinForced = new List<WorldVerdict>();
        var deDe = new List<WorldVerdict>();

        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        foreach (var text in ScalarTexts)
            invariant.Add(FirstHalf(text));

        ForcePinCulture();
        foreach (var text in ScalarTexts)
            pinForced.Add(ScalarWorld(text));

        ForceDeDeCulture();
        foreach (var text in ScalarTexts)
            deDe.Add(ScalarWorld(text));

        var cases = new List<ScalarCase>(ScalarTexts.Length);
        for (var i = 0; i < ScalarTexts.Length; i++)
        {
            cases.Add(
                new ScalarCase
                {
                    Text = ScalarTexts[i],
                    InvariantFirstHalf = invariant[i],
                    PinForced = pinForced[i],
                    DeDe = deDe[i],
                });
        }
        return cases;
    }

    /// <summary>AssetLandmark.cs 123, the first half of TryParseScalar.</summary>
    static Verdict FirstHalf(string text)
    {
        var ok = float.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var value);
        return new Verdict { Ok = ok, Bits = F32Bits(value) };
    }

    /// <summary>AssetLandmark.cs 124, the second half: the two-argument
    /// overload, which asks for NumberStyles.Float | NumberStyles.AllowThousands
    /// under the current culture.</summary>
    static Verdict SecondHalfOf(string text) => SecondHalf(text);

    static WorldVerdict ScalarWorld(string text) =>
        new() { SecondHalf = SecondHalf(text), TryParseScalar = ReflectedTryParseScalar(text) };

    /// <summary>The pin's own private static TryParseScalar, invoked by
    /// reflection so the recorded verdict is the method and not a copy.</summary>
    static Verdict ReflectedTryParseScalar(string text)
    {
        var method = typeof(AssetLandmark).GetMethod(
            "TryParseScalar",
            BindingFlags.NonPublic | BindingFlags.Static);
        if (method is null)
            throw new InvalidOperationException("AssetLandmark.TryParseScalar is gone from the pin");
        var arguments = new object[] { text, null };
        var ok = (bool)method.Invoke(null, arguments);
        return new Verdict { Ok = ok, Bits = F32Bits((float)arguments[1]) };
    }

    // ── CompareRegionHandles ─────────────────────────────────────────────────

    static CompareFacts MeasureCompare()
    {
        var facts = new CompareFacts
        {
            OverloadTheLandmarkLegCalls =
                "EntityTransferModule.RequestTeleportLandmark 1660 and HGEntityTransferModule 573 "
                + "and 618 call the seven-argument overload at Source/OpenSim.Framework/Util.cs "
                + "484-496 with GridRegion's int RegionLocX, RegionLocY, RegionSizeX and "
                + "RegionSizeY; EntityTransferModule 654 calls the RegionInfo overload at 455-467 "
                + "for the non-landmark path. The three signatures below are read off the compiled "
                + "OpenSim.Framework, in parameter-count then signature order.",
        };
        foreach (var method in typeof(Util)
                     .GetMethods(BindingFlags.Public | BindingFlags.Static)
                     .Where(candidate => candidate.Name == "CompareRegionHandles")
                     .OrderBy(candidate => candidate.GetParameters().Length)
                     .ThenBy(Signature, StringComparer.Ordinal))
            facts.Overloads.Add(new Overload { Parameters = method.GetParameters().Length, Signature = Signature(method) });

        foreach (var row in CompareRows())
            facts.Cases.Add(RunCompare(row));
        foreach (var row in RoundTripRows())
            facts.RoundTrips.Add(RunRoundTrip(row));
        return facts;
    }

    static string Signature(MethodInfo method) =>
        method.ReturnType.Name
        + " "
        + method.Name
        + "("
        + string.Join(
            ", ",
            method
                .GetParameters()
                .Select(parameter =>
                    (parameter.IsOut ? "out " : parameter.IsIn ? "in " : "")
                    + parameter.ParameterType.FullName
                    + " "
                    + parameter.Name))
        + ")";

    static CompareFactsRow CompareRow(
        string name,
        ulong handle,
        float offsetX,
        float offsetY,
        float offsetZ,
        int regionX,
        int regionY,
        int regionSizeX,
        int regionSizeY) =>
        new()
        {
            Name = name,
            Handle = handle,
            HandleOffset = new Vector3(offsetX, offsetY, offsetZ),
            RegionX = regionX,
            RegionY = regionY,
            RegionSizeX = regionSizeX,
            RegionSizeY = regionSizeY,
        };

    static List<CompareFactsRow> CompareRows()
    {
        // 256000 is the handle's own X and Y word, so the first row is the
        // identity case: the landmark's handle is the region's own handle and
        // the position is inside a 256 m region.
        const int Loc = 256000;
        const int Size = 256;
        return
        [
            CompareRow("identity-the-region-s-own-handle", Handle, 128.5f, 64.25f, 22.75f, Loc, Loc, Size, Size),
            CompareRow("zero-offset-at-the-corner", Handle, 0f, 0f, 0f, Loc, Loc, Size, Size),
            CompareRow("just-inside-the-upper-edge", Handle, 255.5f, 255.25f, 1f, Loc, Loc, Size, Size),
            CompareRow("exclusive-upper-edge-x", Handle, 256f, 0f, 0f, Loc, Loc, Size, Size),
            CompareRow("exclusive-upper-edge-y", Handle, 0f, 256f, 0f, Loc, Loc, Size, Size),
            CompareRow("outside-one-metre-past-x", Handle, 257f, 0f, 0f, Loc, Loc, Size, Size),
            CompareRow("outside-negative-x", Handle, -1f, 0f, 0f, Loc, Loc, Size, Size),
            CompareRow("outside-negative-y", Handle, 0f, -1f, 0f, Loc, Loc, Size, Size),
            CompareRow("handle-zero-region-zero", 0UL, 10.5f, 20.25f, 30f, 0, 0, Size, Size),
            CompareRow(
                "one-grid-slot-north-negative-raw-difference",
                Handle,
                0f,
                300f,
                5f,
                Loc,
                Loc + 256,
                Size,
                Size),
            CompareRow(
                "one-grid-slot-north-without-an-offset",
                Handle,
                0f,
                0f,
                0f,
                Loc,
                Loc + 256,
                Size,
                Size),
            CompareRow(
                "negative-difference-corrected-by-the-offset",
                0UL,
                1000f,
                0f,
                0f,
                1000,
                0,
                Size,
                Size),
            CompareRow(
                "negative-difference-that-falls-short",
                0UL,
                999f,
                0f,
                0f,
                1000,
                0,
                Size,
                Size),
            CompareRow("negative-region-x", Handle, 0f, 0f, 0f, -128, 0, Size, Size),
            CompareRow("negative-region-x-and-y", Handle, 0f, 0f, 0f, -256, -256, Size, Size),
            CompareRow("region-size-x-zero", Handle, 0f, 0f, 0f, Loc, Loc, 0, Size),
            CompareRow("region-size-y-zero", Handle, 0f, 0f, 0f, Loc, Loc, Size, 0),
            CompareRow("uint-max-x-against-int-max", 0xFFFFFFFF00000000UL, 0f, 0f, 0f, 2147483647, 0, Size, Size),
            CompareRow("uint-max-x-with-a-region-at-the-same-word", 0xFFFFFFFF00000000UL, 0f, 0f, 0f, -1, 0, Size, Size),
            // The sum is a double and never a float: 487-488 add
            // (double)handleOffset.X, so no float rounding enters it. The
            // offset is the largest float below 1, 1 - 2^-24, and the region
            // sits 255 m west of the handle's word, so the exact sum is
            // 256 - 2^-24 — inside the 256 m region — while the same sum
            // rounded to float before the bound is 256 and would refuse. The
            // pin reads it true and returns (float)px = 256, the edge itself.
            CompareRow(
                "double-sum-inside-where-a-float-sum-would-refuse",
                Handle,
                1f - 1f / 16777216f,
                0f,
                0f,
                Loc - 255,
                Loc,
                Size,
                Size),
        ];
    }

    static CompareCase RunCompare(CompareFactsRow row)
    {
        // The seven-argument overload, the one the landmark leg calls: the third
        // argument is an int, which is what makes this overload unambiguous.
        var returned = Util.CompareRegionHandles(
            row.Handle,
            row.HandleOffset,
            row.RegionX,
            row.RegionY,
            row.RegionSizeX,
            row.RegionSizeY,
            out var regionOffset);
        return new CompareCase
        {
            Name = row.Name,
            Handle = row.Handle.ToString(CultureInfo.InvariantCulture),
            HandleBits = U64Bits(row.Handle),
            HandleOffsetBits = Bits(row.HandleOffset),
            HandleOffset = Text(row.HandleOffset),
            RegionX = row.RegionX,
            RegionY = row.RegionY,
            RegionSizeX = row.RegionSizeX,
            RegionSizeY = row.RegionSizeY,
            Returned = returned,
            RegionOffsetBits = Bits(regionOffset),
            RegionOffset = Text(regionOffset),
        };
    }

    static List<RoundTripRow> RoundTripRows() =>
        [
            new RoundTripRow("zero", 0U, 0U),
            new RoundTripRow("the-handle-the-pin-s-tests-use", 256000U, 256000U),
            new RoundTripRow("two-grid-slots-apart", 256000U, 256256U),
            new RoundTripRow("one", 1U, 2U),
            new RoundTripRow("uint-max-x", uint.MaxValue, 0U),
            new RoundTripRow("uint-max-y", 0U, uint.MaxValue),
            new RoundTripRow("both-words-uint-max", uint.MaxValue, uint.MaxValue),
            new RoundTripRow("the-grid-mask-boundary", 0x00FFFFFFU, 0x000000FFU),
        ];

    static RoundTrip RunRoundTrip(RoundTripRow row)
    {
        var handle = Util.UIntsToLong(row.X, row.Y);
        Util.RegionHandleToWorldLoc(handle, out var backX, out var backY);
        return new RoundTrip
        {
            Name = row.Name,
            X = row.X,
            Y = row.Y,
            Handle = handle.ToString(CultureInfo.InvariantCulture),
            HandleBits = U64Bits(handle),
            BackToX = backX,
            BackToY = backY,
            RoundTripped = backX == row.X && backY == row.Y,
        };
    }

    // ── The sentences and the delivery category, out of the pinned text ──────

    /// <summary>
    /// The rows read out of the pinned source text rather than measured by
    /// running it: five sentences — the script leg's miss, the two
    /// entity-transfer modules' "Landmark region not found" and the two
    /// <c>HandleTeleportLandmarkRequest</c> failure sentences — and the throttle
    /// category the region-handle reply goes out on. Each names a marker that
    /// must occur exactly once in its pinned file, so a pin move that rewrites
    /// or duplicates one fails the build instead of quietly recording a different
    /// line.
    /// </summary>
    static List<SourceSentence> SourceSentences() =>
        [
            Sentence(
                "llTeleportAgent-miss",
                "Source/Phlox.ScriptEngine/LSLSystemAPI.cs",
                "LSLSystemAPI.cs",
                "llTeleportAgent: Could not find landmark",
                "My Landmark",
                "The miss sentence llTeleportAgent shouts on DEBUG_CHANNEL when the argument is "
                    + "not empty and the prim's inventory has no such item, or the item is not a "
                    + "landmark, or the asset's data is empty (LSLSystemAPI.cs 4618-4632). Read "
                    + "out of the pinned source text, not executed: llTeleportAgent needs a script "
                    + "host, a TaskInventory and a World, none of which an oracle can stand up. "
                    + "The recorded sentence is composed from the two string literals on that line "
                    + "with the argument interpolated, which is what the concatenation at 4630 "
                    + "does."),
            Sentence(
                "landmark-region-not-found",
                "Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs",
                "EntityTransferModule.cs",
                "SendTeleportFailed(\"Landmark region not found\")",
                null,
                "The refusal RequestTeleportLandmark sends when GridService.GetRegionByUUID "
                    + "(UUID.Zero, lm.RegionID) answers null (EntityTransferModule.cs 1652-1658). "
                    + "Read out of the pinned source text, not executed: the method needs a scene, "
                    + "a ScenePresence, a grid service and an IClientAPI."),
            Sentence(
                "landmark-region-not-found-hypergrid",
                "Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/HGEntityTransferModule.cs",
                "HGEntityTransferModule.cs",
                "SendTeleportFailed(\"Landmark region not found\")",
                null,
                "The same sentence on the hypergrid leg, at HGEntityTransferModule.cs 568. It is "
                    + "recorded because a port of the landmark door has to answer it twice, once "
                    + "per entity-transfer module."),
            Sentence(
                "landmark-no-asset",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "LLClientView.cs",
                "SendTeleportFailed(\"Could not find the landmark asset data\")",
                null,
                "The sentence HandleTeleportLandmarkRequest gives when the asset service answers "
                    + "null for the viewer's landmark (LLClientView.cs 10709-10755 at Pin10: the "
                    + "read at 10717, the test at 10726 and the send at 10730). Read out of the "
                    + "pinned source text, not executed: the handler needs an IClientAPI with a "
                    + "live asset service and a scene presence, neither of which an oracle can "
                    + "stand up. It is the answer to an outage as well as to a missing row, "
                    + "because AssetServicesConnector.Get (127-140) reaches the asset through "
                    + "WebUtil.MakeGetRequest (1578), whose catches at 1635-1659 leave the "
                    + "deserialised value at the default 1586 gave it and return it at 1666. "
                    + "That is why the region's LandmarkAssetOutcome::Failed carries this "
                    + "sentence and not one of its own."),
            Sentence(
                "landmark-unreadable",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "LLClientView.cs",
                "SendTeleportFailed(\"Could not read the landmark asset data\")",
                null,
                "The sentence the same handler gives when new AssetLandmark(lma) throws (10735 "
                    + "-10745: the try at 10735, the construction at 10737, the catch at 10739 "
                    + "and the send at 10743). Read out of the pinned source text, not executed, "
                    + "for the reason above. What the catch covers is witnessed by this oracle's "
                    + "own decode rows, which run the pin's AssetLandmark constructor: its "
                    + "comment names an empty body, one cut short and one of another format, and "
                    + "AssetLandmark.InternData throws FormatException at 110 and 112."),
            Category(
                "region-handle-delivery",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "LLClientView.cs",
                "        reply.ReplyBlock.RegionHandle = handle;\n"
                    + "        OutPacket(reply, ThrottleOutPacketType.Land);",
                "OutPacket(reply, ThrottleOutPacketType.Land);",
                "The category SendRegionHandle delivers packet 310 on (LLClientView.cs "
                    + "3828-3834 at Pin10, the send at 3833), which LLUDPClient.EnqueueOutgoing "
                    + "then queues in that category's outbox (LLUDPClient.cs 513-528, the enqueue "
                    + "at 520, on the unbounded queue at 156). Recorded because a port that "
                    + "writes the reply straight to the socket bypasses both the category's "
                    + "acknowledgement gate and its budget, and the review's probe measured "
                    + "exactly that: the Land queue held at its stall and packet 310 still "
                    + "arrived at once. The marker spans two lines because the send line alone "
                    + "is not unique in this file — SendParcelInfo delivers on the same category "
                    + "at 3868 — and the anchor names the line the recording is about."),
        ];

    static SourceSentence Sentence(
        string name,
        string pinPath,
        string copiedName,
        string marker,
        string landmark,
        string note)
    {
        var (line, sourceLine, fileSha256) = PinnedLine(name, pinPath, copiedName, marker, marker);

        var literals = StringLiterals(sourceLine);
        string sentence;
        if (literals.Count == 1)
            sentence = literals[0];
        else if (literals.Count == 2 && landmark is not null)
            sentence = literals[0] + landmark + literals[1];
        else
            throw new InvalidOperationException(
                $"{name}: {sourceLine} holds {literals.Count} string literals, and the recording "
                    + "needs one, or two with a landmark name to interpolate");

        return new SourceSentence
        {
            Name = name,
            Kind = "source-text",
            File = pinPath,
            Line = line,
            SourceLine = sourceLine,
            FileSha256 = fileSha256,
            StringLiterals = literals,
            Landmark = landmark,
            Sentence = sentence,
            Note = note,
        };
    }

    /// <summary>
    /// One `source-category` row: the throttle category the pin delivers a packet
    /// on, read off the pinned line that sends it
    /// (`LLClientView.SendRegionHandle`, 3833 at Pin10). It is not a sentence and
    /// carries no string literal, so it cannot go through <see cref="Sentence"/>,
    /// which requires one; the two share <see cref="PinnedLine"/>, which is the
    /// part that has to be right — the marker's uniqueness and the line it names.
    /// </summary>
    static SourceSentence Category(
        string name,
        string pinPath,
        string copiedName,
        string marker,
        string anchor,
        string note)
    {
        var (line, sourceLine, fileSha256) = PinnedLine(name, pinPath, copiedName, marker, anchor);
        var member = ThrottleMember(sourceLine);
        if (member is null)
            throw new InvalidOperationException(
                $"{name}: {sourceLine} names no ThrottleOutPacketType member, and the recording "
                    + "needs the category the pin delivers the packet on");

        return new SourceSentence
        {
            Name = name,
            Kind = "source-category",
            File = pinPath,
            Line = line,
            SourceLine = sourceLine,
            FileSha256 = fileSha256,
            StringLiterals = [],
            Landmark = null,
            Sentence = member,
            Note = note,
        };
    }

    /// <summary>
    /// The marker's line, read out of the pinned file the build copied beside this
    /// program: the verbatim source line, its 1-based number and a SHA-256 of the
    /// whole file. The marker must occur exactly once, because a recording that
    /// names a line has to say which of several identical ones it read.
    /// <paramref name="anchor" /> is the substring of the marker whose line is
    /// recorded; a marker that spans more than one line needs one, or the recording
    /// names the first line of the span and not the line it is about.
    /// </summary>
    static (int Line, string SourceLine, string FileSha256) PinnedLine(
        string name,
        string pinPath,
        string copiedName,
        string marker,
        string anchor)
    {
        var path = Path.Combine(AppContext.BaseDirectory, "pinned", copiedName);
        var bytes = File.ReadAllBytes(path);
        var text = Encoding.UTF8.GetString(bytes);

        var hits = 0;
        var at = -1;
        for (var index = text.IndexOf(marker, StringComparison.Ordinal); index >= 0;
            index = text.IndexOf(marker, index + marker.Length, StringComparison.Ordinal))
        {
            hits++;
            at = index;
            if (hits > 1)
                break;
        }
        if (hits != 1)
            throw new InvalidOperationException(
                $"{name}: {pinPath} holds {hits} occurrences of the marker, and the recording needs exactly one");

        var anchorAt = text.IndexOf(anchor, at, StringComparison.Ordinal);
        if (anchorAt < 0 || anchorAt - at >= marker.Length)
            throw new InvalidOperationException(
                $"{name}: {pinPath} does not hold the anchor {anchor} inside its marker");

        var line = 1;
        for (var index = 0; index < anchorAt; index++)
            if (text[index] == '\n')
                line++;
        var start = anchorAt == 0 ? 0 : text.LastIndexOf('\n', anchorAt - 1) + 1;
        var end = text.IndexOf('\n', anchorAt);
        if (end < 0)
            end = text.Length;
        return (
            line,
            text.Substring(start, end - start),
            Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant()
        );
    }

    /// <summary>
    /// The `ThrottleOutPacketType` member named on one source line, or null when
    /// the line names none. A scan rather than a regex, in the spirit of
    /// <see cref="StringLiterals" />: the enum is a pin type this program does not
    /// compile against, so the member is read as text.
    /// </summary>
    static string ThrottleMember(string line)
    {
        const string prefix = "ThrottleOutPacketType.";
        var at = line.IndexOf(prefix, StringComparison.Ordinal);
        if (at < 0)
            return null;
        var start = at + prefix.Length;
        var end = start;
        while (end < line.Length && (char.IsLetterOrDigit(line[end]) || line[end] == '_'))
            end++;
        return end == start ? null : line.Substring(start, end - start);
    }

    // ── Helpers ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The C# string literals on one source line, in order, with their contents
    /// exactly as written (escape sequences are not interpreted, because the
    /// recorded sentence is what the reader of the pinned file sees). A scanner
    /// rather than a regex, so the quote characters need no escaping.
    /// </summary>
    static List<string> StringLiterals(string line)
    {
        var literals = new List<string>();
        for (var index = 0; index < line.Length; index++)
        {
            if (line[index] != '"')
                continue;
            var start = index + 1;
            var end = start;
            while (end < line.Length)
            {
                if (line[end] == '\\' && end + 1 < line.Length)
                {
                    end += 2;
                    continue;
                }
                if (line[end] == '"')
                    break;
                end++;
            }
            if (end >= line.Length)
                throw new InvalidOperationException(
                    $"the source line holds an unterminated string literal: {line}");
            literals.Add(line.Substring(start, end - start));
            index = end;
        }
        return literals;
    }

    internal static byte[] Bytes(string text) => Util.UTF8.GetBytes(text);

    static byte[] Raw(params byte[][] parts) => parts.SelectMany(part => part).ToArray();

    static string F32Bits(float value)
    {
        // The IEEE-754 bits, most significant byte first, so the recorded text
        // reads the way Rust's `{:08x}` on `to_bits()` writes it. This is what
        // separates -0 from 0 and pins the NaN sign.
        Span<byte> bytes = stackalloc byte[4];
        BinaryPrimitives.WriteSingleBigEndian(bytes, value);
        return Convert.ToHexString(bytes).ToLowerInvariant();
    }

    internal static string U64Bits(ulong value) => value.ToString("x16", CultureInfo.InvariantCulture);

    static string Float(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    internal static List<string> Bits(Vector3 value) => [F32Bits(value.X), F32Bits(value.Y), F32Bits(value.Z)];

    internal static string Text(Vector3 value) =>
        Float(value.X) + "," + Float(value.Y) + "," + Float(value.Z);

    /// <summary>
    /// The decoded text with every code point above U+007E spelled
    /// <c>&lt;U+XXXX&gt;</c>, so an invalid byte's U+FFFD is visible in a
    /// fixture that stays ASCII. The walk is over code points and not over the
    /// string's UTF-16 code units, which is what the Rust replay's
    /// <c>chars()</c> walks, so an astral character is one token on both sides
    /// and the two spellings cannot drift apart. The JSON writer escapes what
    /// is left.
    /// </summary>
    static string Escape(string text)
    {
        var builder = new StringBuilder(text.Length);
        foreach (var codePoint in text.EnumerateRunes())
        {
            if (codePoint.Value > 0x7E)
                builder.Append("<U+").Append(codePoint.Value.ToString("X4", CultureInfo.InvariantCulture)).Append('>');
            else
                builder.Append((char)codePoint.Value);
        }
        return builder.ToString();
    }

    /// <summary>True when two recordings differ in nothing but the runtime's
    /// patch number, which is the one field a runner moves on its own.</summary>
    static bool OnlyTheRuntimeMoved(string committed, string fresh)
    {
        JsonNode committedNode;
        JsonNode freshNode;
        try
        {
            committedNode = JsonNode.Parse(committed);
            freshNode = JsonNode.Parse(fresh);
        }
        catch (Exception)
        {
            return false;
        }
        if (committedNode is not JsonObject old || freshNode is not JsonObject now)
            return false;
        var oldKeys = ((IDictionary<string, JsonNode>)old).Keys;
        var nowKeys = ((IDictionary<string, JsonNode>)now).Keys;
        if (!oldKeys.SequenceEqual(nowKeys, StringComparer.Ordinal))
            return false;
        foreach (var key in oldKeys)
        {
            if (key == "runtime")
                continue;
            if (old[key]!.ToJsonString() != now[key]!.ToJsonString())
                return false;
        }
        var oldRuntime = old["runtime"]?.ToJsonString();
        var newRuntime = now["runtime"]?.ToJsonString();
        return oldRuntime is not null
            && newRuntime is not null
            && Family(oldRuntime) == Family(newRuntime);
    }

    static string Family(string runtimeJson) =>
        runtimeJson.Contains(".NET 10.", StringComparison.Ordinal) ? ".NET 10" : "?";

    static string Field(string json, string name)
    {
        try
        {
            return JsonNode.Parse(json)?[name]?.ToJsonString() ?? "<absent>";
        }
        catch (Exception)
        {
            return "<unparsable>";
        }
    }

    // ── The recording's shape ────────────────────────────────────────────────

    sealed class Round
    {
        public string Pin { get; set; }
        public string Runtime { get; set; }
        public string Method { get; set; }
        public Utf8Facts Utf8 { get; set; }
        public CultureFacts Culture { get; set; }
        public List<DecodeCase> Decode { get; set; } = new();
        public List<ScalarCase> Scalars { get; set; } = new();
        public CompareFacts CompareRegionHandles { get; set; }
        public List<SourceSentence> SourceText { get; set; } = new();
        public LookupRig.Facts LookupOutcomes { get; set; }
    }

    sealed class Utf8Facts
    {
        public string WebName { get; set; }
        public bool InvalidBytesDecodeThrew { get; set; }
        public string InvalidBytesDecoded { get; set; }
        public string Note { get; set; }
    }

    sealed class CultureFacts
    {
        public string ProcessSetup { get; set; }
        public string FormatProvider { get; set; }
        public bool CurrentCultureIsThePinCulture { get; set; }
        public List<World> Worlds { get; set; } = new();
    }

    sealed class World
    {
        public string Name { get; set; }
        public string CurrentCulture { get; set; }
        public string DefaultThreadCurrentCulture { get; set; }
        public string DecimalSeparator { get; set; }
        public string GroupSeparator { get; set; }
        public Verdict CommaDecimalSecondHalf { get; set; }
        public Verdict GroupedSecondHalf { get; set; }
    }

    sealed class Verdict
    {
        public bool Ok { get; set; }
        public string Bits { get; set; }
    }

    sealed class DecodeInput
    {
        public string Name { get; set; }
        public string Origin { get; set; }
        public string World { get; set; }
        public byte[] Data { get; set; }
    }

    sealed class DecodeCase
    {
        public string Name { get; set; }
        public string Origin { get; set; }
        public string World { get; set; }
        public string DataKind { get; set; }
        public string InputBytes { get; set; }
        public string DecodedText { get; set; }
        public string Outcome { get; set; }
        public int? Version { get; set; }
        public string RegionId { get; set; }
        public List<string> PositionBits { get; set; }
        public string Position { get; set; }
        public string RegionHandle { get; set; }
        public string RegionHandleBits { get; set; }
        public string Gatekeeper { get; set; }
        public string ErrorType { get; set; }
        public string ErrorMessage { get; set; }
    }

    sealed class ScalarCase
    {
        public string Text { get; set; }
        public Verdict InvariantFirstHalf { get; set; }
        public WorldVerdict PinForced { get; set; }
        public WorldVerdict DeDe { get; set; }
    }

    sealed class WorldVerdict
    {
        public Verdict SecondHalf { get; set; }
        public Verdict TryParseScalar { get; set; }
    }

    sealed class CompareFacts
    {
        public string OverloadTheLandmarkLegCalls { get; set; }
        public List<Overload> Overloads { get; set; } = new();
        public List<CompareCase> Cases { get; set; } = new();
        public List<RoundTrip> RoundTrips { get; set; } = new();
    }

    sealed class Overload
    {
        public int Parameters { get; set; }
        public string Signature { get; set; }
    }

    sealed class CompareFactsRow
    {
        public string Name { get; set; }
        public ulong Handle { get; set; }
        public Vector3 HandleOffset { get; set; }
        public int RegionX { get; set; }
        public int RegionY { get; set; }
        public int RegionSizeX { get; set; }
        public int RegionSizeY { get; set; }
    }

    sealed class CompareCase
    {
        public string Name { get; set; }
        public string Handle { get; set; }
        public string HandleBits { get; set; }
        public List<string> HandleOffsetBits { get; set; }
        public string HandleOffset { get; set; }
        public int RegionX { get; set; }
        public int RegionY { get; set; }
        public int RegionSizeX { get; set; }
        public int RegionSizeY { get; set; }
        public bool Returned { get; set; }
        public List<string> RegionOffsetBits { get; set; }
        public string RegionOffset { get; set; }
    }

    sealed class RoundTripRow
    {
        public RoundTripRow(string name, uint x, uint y)
        {
            Name = name;
            X = x;
            Y = y;
        }

        public string Name { get; }
        public uint X { get; }
        public uint Y { get; }
    }

    sealed class RoundTrip
    {
        public string Name { get; set; }
        public uint X { get; set; }
        public uint Y { get; set; }
        public string Handle { get; set; }
        public string HandleBits { get; set; }
        public uint BackToX { get; set; }
        public uint BackToY { get; set; }
        public bool RoundTripped { get; set; }
    }

    sealed class SourceSentence
    {
        public string Name { get; set; }
        public string Kind { get; set; }
        public string File { get; set; }
        public int Line { get; set; }
        public string SourceLine { get; set; }
        public string FileSha256 { get; set; }
        public List<string> StringLiterals { get; set; }
        public string Landmark { get; set; }
        public string Sentence { get; set; }
        public string Note { get; set; }
    }
}