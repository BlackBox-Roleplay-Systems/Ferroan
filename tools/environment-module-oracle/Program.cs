// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The EnvironmentModule observations behind Q569c (P5.80c) and Q569d
// (P5.80d), in one program because the two rows read one module: Q569c's are
// the cap gate (Initialise 76-92), the four disable gates (RegionLoaded
// 123-149), the default day asset (151-170) and the pin's three default-asset
// UUIDs (64-69) the head carries, the stored row and its WindLight migration
// (172-203), StoreOnRegion (222-248), ResetEnvironmentSettings (250-257), the
// lookups (987-1010) and the day-cycle getters (1013-1132); Q569d's are the
// light-share surface — MakeLightShareData (857-906), SendLightShare (908-914)
// and the wire method field its sender writes, FromLightShare/ToLightShare
// (318-328 and 330-348), the refresh the two store halves make at 256 and 327,
// the default-asset bodies and ids (809-855) and ViewerEnvironment.ToLightShare's
// (ushort)sky.max_y cast (313). All are recorded from the pin's own
// EnvironmentModule.cs at the revision the fixture header carries. The Rust
// port (crates/ferroan-scene/src/environment_module.rs, and the walk's packet
// in crates/ferroan-scene/src/frame/scene_capability_light_share.rs) replays
// fixtures/environment-module/module.json against these observations.
//
// The rig is the scene the module reads through: a FixtureScene over a
// RegionInfo, the gate dependencies as dispatch proxies (an estate module,
// an event queue, an asset service, a land channel and the simulation data
// service), and the module's own log stream captured through
// LoggerProvider.LoggerFactory. The simulation-data fake records the calls
// and the exact text the pin writes, which is what makes the migration and
// store cells byte comparisons against SerializeLLSDNotationFull rather than
// round trips through this tool's own reader.
//
// Two observations carry the wall clock, and the fixture says so:
//
// * GetDayFractionTime (1013-1018) reads Util.UnixTimeSinceEpochSecs inside
//   the method and has no seam, so every getter probe records the clock
//   window (t_before, t_after) around its call. The recorded answer is the
//   pin's at some instant inside the window; the Rust replay re-runs the
//   port's getter at both ends and requires the recorded answer to equal one
//   of them, which the f32 cast absorbs at any window below one ulp of the
//   day fraction (a 50-microsecond window at a 14400 s day is 3.5e-9 against
//   an ulp of 3e-8). Probes whose answer cannot depend on the clock — the
//   clamp's NaN arm (a zero day length), single-frame and static tracks,
//   refusals — are marked deterministic and compared byte for byte on re-run;
//   the blend arm, whose answer is the slerp at whatever fraction the clock
//   produced, is not, and verify checks its composition invariant instead.
//   The clamp's floor arm (a hugely negative offset) is not deterministic
//   either: its 0 holds only while now + day_offset stays negative, and the
//   wall clock reaches 1.8e9 on 2027-01-15, after which the pin answers a
//   nonzero fraction — so it carries its window and is checked by membership,
//   whose absolute timestamps hold the check at any run.
// * m_framets is written by UpdateEnvTime (206, 242) from the stopwatch
//   clock, so no fixture carries its raw value: each phase records whether
//   the value it ended with equals the value it started with, which is the
//   whole of what the reset observations (205, 241) and their skips prove.
//   Every phase that observes the clock — the load, the second load, each
//   op — first restores the preset, so the boolean is sound on its own: the
//   reset to 0 makes the pair differ whatever 242's 2.5-second gate then
//   does, and an untouched 1e12 is the only way to record true.
//
// m_DefaultEnv (60) is static in the pin, so every case resets it through
// reflection before it runs; load-static-reuse records what the staticness
// itself does (the second RegionLoaded asks the asset service nothing), and
// the port's per-instance default documents the divergence in its module
// doc.
//
// usage: EnvironmentModuleOracle generate|verify <directory> --revision <40 hex>

using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Extensions.Logging;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.EnvironmentModuleOracle;

static class Program
{
    static readonly UUID RegionId = new("11111111-1111-1111-1111-111111111111");
    static readonly UUID OtherRegionId = new("22222222-2222-4222-8222-222222222222");
    // The pin's three default-asset UUIDs (64-69), read through reflection
    // rather than restated here: the fixture head carries the pin's own
    // values, and the Rust replay compares the port's three transcriptions
    // (crates/ferroan-scene/src/environment_module.rs) against them.
    // GetDefaultAsset (846-855) answers them by type — 0 sky, 1 water, 2 day
    // — and its caller is InventoryAccessModule.cs 232; the day UUID is also
    // what the load cases' asset fetch requests through RegionLoaded 151-170.
    static readonly FieldInfo DayAssetField = StaticUuidField("m_defaultDayAssetUUID");
    static readonly FieldInfo SkyAssetField = StaticUuidField("m_defaultSkyAssetUUID");
    static readonly FieldInfo WaterAssetField = StaticUuidField("m_defaultWaterAssetUUID");
    const string ModuleCategory = "OpenSim.Region.CoreModules.World.LightShare.EnvironmentModule";
    const double PresetFramets = 1e12;

    // The cells the cases seed. CellA is a parcel's, CellB the region row's,
    // and the getter cells carry one-entry, static and blended tracks.
    const string CellA = """{"day_length":111,"day_offset":222,"env_version":5}""";
    const string CellB =
        """{"day_length":333,"day_offset":444,"flags":7,"env_version":9,"track_altitudes":[3000.0,1000.0,2000.0]}""";
    const string WindlightArray =
        """[{},[[0.0,"sky0"]],{"sky0":{"sun_angle":1.0}},{"waterFogDensity":2.0}]""";
    const string BadCell = "{\"unclosed\"";
    const string DayAssetBody = """{"type":"daycycle","name":"AssetCycle","frames":{},"tracks":[]}""";
    const string NotDayCycleBody = """{"type":"water","name":"W"}""";
    const string NoTypeBody = """{"name":"NoType"}""";
    const string IntTypeBody = """{"type":42,"name":"IntType"}""";

    // The four LLSD asset bodies the fixture's JSON cases never carry: the
    // same minimal day-cycle map, written by the pin's own serializers so
    // their validity is the pin's and not this tool's, each cycle named
    // apart so the recordings tell the forms from one another. The binary
    // arms' bytes are not text, so the spec carries their hex encodings and
    // the fake decodes them — the replay decodes the same field. The empty
    // body needs no helper — it is the empty string, and the recording says
    // what the pin's byte-array entry answers for it.
    static OSDMap DayAssetCycleMap(string name) =>
        new()
        {
            ["type"] = "daycycle",
            ["name"] = name,
            ["frames"] = new OSDMap(),
            ["tracks"] = new OSDArray(),
        };

    static readonly string XmlDayAssetBody =
        OSDParser.SerializeLLSDXmlString(DayAssetCycleMap("XmlCycle"));

    static readonly string NotationDayAssetBody =
        OSDParser.SerializeLLSDNotationFull(DayAssetCycleMap("NotationCycle"));

    // The dispatcher (StructuredData.cs 2389-2415) routes to the binary
    // reader only on the spaced `<? llsd/binary` prefix, while the library's
    // writer prepends its unspaced `<?llsd/binary?>` (BinaryLLSD.cs 55-56,
    // 73) — the writer's own bytes never reach the reader through
    // Deserialize(byte[]) and fall to the JSON arm instead (TB351). The two
    // binary cases record both halves: the spaced header the dispatcher
    // accepts, here written the way the reader's own head constant reads,
    // and the writer's header as it comes out.
    static readonly string BinaryDayAssetBodyHex = Convert.ToHexString(
        Encoding.ASCII.GetBytes("<? llsd/binary ?>\n")
            .Concat(OSDParser.SerializeLLSDBinary(DayAssetCycleMap("BinaryCycle"), false))
            .ToArray());

    static readonly string BinaryHead2DayAssetBodyHex =
        Convert.ToHexString(OSDParser.SerializeLLSDBinary(DayAssetCycleMap("Head2Cycle")));
    const string ZeroLengthCell = """{"day_length":0,"day_offset":57600}""";
    const string NegativeOffsetCell = """{"day_length":14400,"day_offset":-1800000000}""";

    static readonly string SingleFrameCell =
        """{"day_cycle":{"name":"T","frames":{"dawn":{"type":"sky","sun_rotation":[0,0,0.7071067811865476,0.7071067811865476],"moon_rotation":[0,0,0,1]}},"tracks":[[],[{"key_keyframe":0.0,"key_name":"dawn"}]]},"day_length":14400,"day_offset":0,"env_version":3}""";

    static readonly string StaticCycleCell =
        """{"day_cycle":{"name":"T","frames":{"a":{"type":"sky","sun_rotation":[0,0,0.7071067811865476,0.7071067811865476],"moon_rotation":[0,0,0,1]},"b":{"type":"sky","sun_rotation":[0,0.7071067811865476,0,0.7071067811865476],"moon_rotation":[0.5,0.5,0.5,0.5]}},"tracks":[[],[{"key_keyframe":-1.0,"key_name":"a"},{"key_keyframe":0.5,"key_name":"b"}]]},"day_length":14400,"day_offset":0,"env_version":3}""";

    static readonly string BlendCycleCell =
        """{"day_cycle":{"name":"T","frames":{"a":{"type":"sky","sun_rotation":[0,0,0.7071067811865476,0.7071067811865476],"moon_rotation":[0,0,0,1]},"b":{"type":"sky","sun_rotation":[0,0.7071067811865476,0,0.7071067811865476],"moon_rotation":[0.5,0.5,0.5,0.5]}},"tracks":[[],[{"key_keyframe":0.0,"key_name":"a"},{"key_keyframe":0.5,"key_name":"b"}]]},"day_length":14400,"day_offset":0,"env_version":3}""";

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: EnvironmentModuleOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "module.json"));
        var logs = new LogRecorder();
        LoggerProvider.LoggerFactory = logs;
        CaseSpec[] cases = Cases();
        var observed = new JsonArray();
        foreach (CaseSpec spec in cases)
        {
            try
            {
                observed.Add(Observe(spec, logs));
            }
            catch (Exception error)
            {
                Console.Error.WriteLine($"environment-module: case {spec.Name} failed: {error}");
                return 1;
            }
        }
        var fixture = new JsonObject
        {
            ["revision"] = args[3],
            ["region_id"] = RegionId.ToString(),
            ["other_region_id"] = OtherRegionId.ToString(),
            ["day_asset_id"] = DefaultAssetId(DayAssetField),
            ["sky_asset_id"] = DefaultAssetId(SkyAssetField),
            ["water_asset_id"] = DefaultAssetId(WaterAssetField),
            ["module"] = ModuleCategory,
            ["cases"] = observed,
        };
        string json = fixture.ToJsonString(new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
            Console.WriteLine(
                $"environment-module: {cases.Length} cases generated into {path} on {Runtime}");
            return 0;
        }
        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"environment-module: missing fixture {path}");
            return 1;
        }
        string difference = Verify(File.ReadAllText(path), fixture);
        if (difference is not null)
        {
            Console.Error.WriteLine($"environment-module: fixture differs from the pinned observation: {difference}");
            return 1;
        }
        Console.WriteLine(
            $"environment-module: {cases.Length} cases {args[0]} passed on {Runtime}");
        return 0;
    }

    /// <summary>
    /// The runtime this run answers on. The cast case's sixteen rows are the
    /// CLR's own float-to-`int32` answers, and the CLR fixes none of them for
    /// an out-of-range or NaN input, so the run that produced them has to name
    /// itself: a `verify` on another runtime is a measurement of that runtime,
    /// and the fixture is what would then differ.
    /// </summary>
    static string Runtime =>
        $"{RuntimeInformation.FrameworkDescription}, {RuntimeInformation.OSArchitecture}";

    /// <summary>The cases, in fixture order.</summary>
    static CaseSpec[] Cases() =>
    [
        // The cap gate (76-92): an absent section, the absent key, a value
        // other than localhost, the wrong case, and localhost.
        new() { Name = "cap-absent", CapSection = false },
        new() { Name = "cap-key-absent", CapValue = null },
        new() { Name = "cap-someother", CapValue = "someother" },
        new() { Name = "cap-case-mixed", CapValue = "Localhost" },
        new() { Name = "cap-localhost", CapValue = "localhost", PresetFramets = true },
        // The four disable gates (123-149), recorded as the pin behaves:
        // the estate and the event-queue gate disable, the asset gate is
        // unreachable because Scene.AssetService throws first, and the land
        // channel gate disables. The port records all four structurally
        // satisfied — it has no module registry for them to fail against —
        // and docs/found/Q569c.md carries this recording.
        new() { Name = "gate-no-estate", Estate = false, PresetFramets = true },
        new() { Name = "gate-no-event-queue", Queue = false, PresetFramets = true },
        new() { Name = "gate-no-asset-service", AssetService = false, ExpectThrow = true, PresetFramets = true },
        new() { Name = "gate-no-land-channel", LandChannel = false, PresetFramets = true },
        // RegionLoaded's default and stored-row halves (151-205).
        new() { Name = "load-no-row-no-asset", PresetFramets = true },
        new() { Name = "load-default-asset-day-cycle", AssetPresent = true, AssetBody = DayAssetBody, PresetFramets = true },
        new() { Name = "load-default-asset-junk", AssetPresent = true, AssetBody = "{", PresetFramets = true },
        new() { Name = "load-default-asset-not-day-cycle", AssetPresent = true, AssetBody = NotDayCycleBody, PresetFramets = true },
        // CycleFromOSD's (ViewerEnvironment.cs 390-405) own reads of the type
        // key, next to the not-a-day-cycle body: a map without one answers
        // silent false through TryGetValue, and a non-string one reads through
        // AsString (StructuredData.cs 433) — an integer to its decimal text —
        // and fails the day-cycle comparison the same way.
        new() { Name = "load-default-asset-no-type", AssetPresent = true, AssetBody = NoTypeBody, PresetFramets = true },
        new() { Name = "load-default-asset-type-not-string", AssetPresent = true, AssetBody = IntTypeBody, PresetFramets = true },
        // The dispatch arms the JSON body never reaches (StructuredData.cs
        // 2395-2415): the empty body, and the XML, notation and binary forms
        // the pin's own writers produced. The binary arms' bytes are not
        // text, so the spec carries their hex encodings and the fake decodes
        // them. The dispatcher routes only the spaced binary header while
        // the library's writer prepends its unspaced one (TB351), so the two
        // binary cases record both halves.
        new() { Name = "load-default-asset-empty", AssetPresent = true, AssetBody = "", PresetFramets = true },
        new() { Name = "load-default-asset-xml", AssetPresent = true, AssetBody = XmlDayAssetBody, PresetFramets = true },
        new() { Name = "load-default-asset-notation", AssetPresent = true, AssetBody = NotationDayAssetBody, PresetFramets = true },
        new() { Name = "load-default-asset-binary", AssetPresent = true, AssetBodyHex = BinaryDayAssetBodyHex, PresetFramets = true },
        new() { Name = "load-default-asset-binary-head2", AssetPresent = true, AssetBodyHex = BinaryHead2DayAssetBodyHex, PresetFramets = true },
        new() { Name = "load-stored-map-cell", Stored = CellB, PresetFramets = true },
        new() { Name = "load-stored-windlight-array", Stored = WindlightArray, PresetFramets = true },
        new() { Name = "load-stored-bad-cell", Stored = BadCell, PresetFramets = true },
        new() { Name = "load-static-reuse", AssetPresent = true, AssetBody = DayAssetBody, SecondLoad = true, PresetFramets = true },
        // StoreOnRegion (222-248) and the store half of
        // ResetEnvironmentSettings (250-257). The parameter of the reset
        // names another region in reset-enabled: the pin removes the
        // module's own row (228). store-throws fails at the fake service,
        // where the pin's column would: the counter keeps what it reached,
        // the old environment stays and the 241 clock reset is skipped.
        new() { Name = "store-twice", PresetFramets = true, Ops =
            [
                new() { Kind = "store", DayLength = 111, DayOffset = 222 },
                new() { Kind = "store", DayLength = 333, DayOffset = 444 },
            ] },
        new() { Name = "store-null", PresetFramets = true, Ops =
            [
                new() { Kind = "store", DayLength = 111 },
                new() { Kind = "store-null" },
            ] },
        new() { Name = "store-throws", StoreThrows = true, PresetFramets = true, Ops =
            [
                new() { Kind = "store", DayLength = 111 },
            ] },
        new() { Name = "reset-enabled", PresetFramets = true, Ops =
            [
                new() { Kind = "store", DayLength = 111 },
                new() { Kind = "reset", OtherRegion = true },
            ] },
        new() { Name = "reset-disabled", CapValue = "someother", PresetFramets = true, Ops =
            [
                new() { Kind = "reset" },
            ] },
        // The lookups (987-1010) through a land channel that answers by
        // probe coordinate. The port replays them on the fixture's real
        // parcel grid, where (5, 0) is West and (9, 0) is East.
        new() { Name = "lookup-parcel-wins", Stored = CellB, PresetFramets = true, Lookups =
            [
                new() { X = 5, Y = 0, Cell = CellA },
                new() { X = 9, Y = 0 },
            ] },
        new() { Name = "lookup-default", PresetFramets = true, Lookups =
            [
                new() { X = 5, Y = 0, Cell = CellA },
                new() { X = 9, Y = 0 },
            ] },
        // The getters (1013-1132). Deterministic probes answer the same at
        // any clock: the clamp's NaN arm (a zero day length), the
        // single-frame and static-track arms, the refusal defaults, and the
        // scalar environment, region and position forms. The blend arm's
        // answer is the slerp at whatever fraction the wall clock produced,
        // so it is recorded with its window and checked by composition on
        // re-run instead. The floor arm's negative-offset probe is not
        // deterministic either: its 0 holds only while now plus the offset
        // stays negative, and the wall clock turns that sign at 1.8e9
        // (2027-01-15), so it carries its window and is checked by
        // membership, whose absolute timestamps hold at any run.
        new() { Name = "getter-clamp-zero-length", PresetFramets = true, Getters =
            [
                new() { Probe = "dayfrac", Env = "cell", Cell = ZeroLengthCell, Deterministic = true },
            ] },
        new() { Name = "getter-clamp-negative-offset", PresetFramets = true, Getters =
            [
                new() { Probe = "dayfrac", Env = "cell", Cell = NegativeOffsetCell, Deterministic = false },
            ] },
        new() { Name = "getter-single-frame", PresetFramets = true, Getters =
            [
                new() { Probe = "dayfrac", Env = "cell", Cell = SingleFrameCell, Deterministic = false },
                new() { Probe = "sundir", Env = "cell", Cell = SingleFrameCell, Altitude = 500, Deterministic = true },
                new() { Probe = "sunrot", Env = "cell", Cell = SingleFrameCell, Altitude = 500, Deterministic = true },
                new() { Probe = "moondir", Env = "cell", Cell = SingleFrameCell, Altitude = 500, Deterministic = true },
                new() { Probe = "moonrot", Env = "cell", Cell = SingleFrameCell, Altitude = 500, Deterministic = true },
            ] },
        new() { Name = "getter-static-cycle", PresetFramets = true, Getters =
            [
                new() { Probe = "sundir", Env = "cell", Cell = StaticCycleCell, Altitude = 500, Deterministic = true },
                new() { Probe = "sunrot", Env = "cell", Cell = StaticCycleCell, Altitude = 500, Deterministic = true },
            ] },
        new() { Name = "getter-blend", PresetFramets = true, Getters =
            [
                new() { Probe = "sundir", Env = "cell", Cell = BlendCycleCell, Altitude = 500, Deterministic = false },
                new() { Probe = "sunrot", Env = "cell", Cell = BlendCycleCell, Altitude = 500, Deterministic = false },
            ] },
        new() { Name = "getter-default-rejection", PresetFramets = true, Getters =
            [
                new() { Probe = "sundir", Env = "default", Altitude = 500, Deterministic = true },
                new() { Probe = "sunrot", Env = "default", Altitude = 500, Deterministic = true },
                new() { Probe = "moondir", Env = "default", Altitude = 500, Deterministic = true },
                new() { Probe = "moonrot", Env = "default", Altitude = 500, Deterministic = true },
            ] },
        // Every getter form against the pin: the seven region forms over the
        // stored single-frame cell, the two environment scalars over a cell
        // whose two numbers differ (so a swapped answer fails), and the six
        // position forms at (5, 0, 500), where the absent land object falls
        // through to the region row. The moon pair rides on the single-frame
        // cell, whose sun and moon rotations differ, so the recording tells
        // the moon paths from the sun paths; the port-side unit test's moon
        // equality — derived from the port's own sun_dir answer in a cell
        // whose two rotations coincide — proved nothing and is gone.
        new() { Name = "getter-region-forms", Stored = SingleFrameCell, PresetFramets = true, Getters =
            [
                new() { Probe = "region-dayfrac", Deterministic = false },
                new() { Probe = "region-daylength", Deterministic = true },
                new() { Probe = "region-dayoffset", Deterministic = true },
                new() { Probe = "region-sundir", Altitude = 500, Deterministic = true },
                new() { Probe = "region-sunrot", Altitude = 500, Deterministic = true },
                new() { Probe = "region-moondir", Altitude = 500, Deterministic = true },
                new() { Probe = "region-moonrot", Altitude = 500, Deterministic = true },
                new() { Probe = "daylength", Env = "cell", Cell = CellA, Deterministic = true },
                new() { Probe = "dayoffset", Env = "cell", Cell = CellA, Deterministic = true },
                new() { Probe = "pos-daylength", X = 5, Y = 0, Z = 500, Deterministic = true },
                new() { Probe = "pos-dayoffset", X = 5, Y = 0, Z = 500, Deterministic = true },
                new() { Probe = "pos-sundir", X = 5, Y = 0, Z = 500, Deterministic = true },
                new() { Probe = "pos-sunrot", X = 5, Y = 0, Z = 500, Deterministic = true },
                new() { Probe = "pos-moondir", X = 5, Y = 0, Z = 500, Deterministic = true },
                new() { Probe = "pos-moonrot", X = 5, Y = 0, Z = 500, Deterministic = true },
            ] },
        // Q569d's light-share surface (P5.80d): the block
        // MakeLightShareData (857-906) writes for one fixed environment and
        // answers null for no row, the two sends SendLightShare (908-914)
        // makes, the round trip FromLightShare and ToLightShare (318-348)
        // runs on the pin's own default word, the same round trip runs again
        // at exponent 10, off the coincidence that hides the fog-density pair
        // (TB406), and the default-asset bodies GetDefaultAssetData
        // (809-844) and GetDefaultAsset (846-855) answer. The block is
        // recorded as hex and the word field by field, because the replay
        // compares the port's own bytes and fields
        // against them and not against a restatement. The send's invoice is
        // a UUID.Random() per send, so the recording carries the flag that
        // it is not the zero UUID and not the value.
        new() { Name = "lightshare-no-row", PresetFramets = true, LightShare =
            [
                new() { Kind = "block" },
                new() { Kind = "send-null" },
            ] },
        new() { Name = "lightshare-fresh-row", PresetFramets = true, LightShare =
            [
                new() { Kind = "store-fresh" },
                new() { Kind = "block" },
                new() { Kind = "send" },
            ] },
        new() { Name = "lightshare-cell-row", Stored = SingleFrameCell, PresetFramets = true, LightShare =
            [
                new() { Kind = "block" },
                new() { Kind = "send" },
            ] },
        new() { Name = "lightshare-roundtrip", PresetFramets = true, LightShare =
            [
                new() { Kind = "roundtrip" },
            ] },
        // TB406's pair, recorded off the coincidence: the same round trip at
        // an exponent whose density is neither of the two sqrt and log2 agree
        // on. Every environment the fixture carried before this case sat on a
        // coincidence point — the default word's exponent 4 raises 16, and
        // sqrt(16) equals log2(16) — so nothing before it could tell the
        // pin's `MathF.Sqrt` at ViewerEnvironment.cs 281 from a `Log2` port.
        // Exponent 10 raises 1024, and the recording tells them apart: 32
        // against 10, in the frame's own density, the word and the block.
        new() { Name = "lightshare-water-fog-density", PresetFramets = true, LightShare =
            [
                new() { Kind = "water-fog-density" },
            ] },
        // The `(ushort)sky.max_y` cast at ViewerEnvironment.cs 313 over the
        // sixteen shapes, run through the pin's own compiled ToLightShare:
        // the answers the port's `csharp_ushort` is compared against, recorded
        // at the pin's runtime and re-derived by `verify` rather than carried
        // as a table from a scratch run.
        new() { Name = "lightshare-max-altitude-cast", PresetFramets = true, LightShare =
            [
                new() { Kind = "max-altitude-cast" },
            ] },
        new() { Name = "lightshare-send-empty", PresetFramets = true, LightShare =
            [
                new() { Kind = "send-empty" },
            ] },
        // The reset's light-share answer: the row the reset removes, so the
        // block 256's refresh would carry is the null (859-860) and
        // SendLightShare answers WindlightReset for it.
        new() { Name = "lightshare-after-reset", PresetFramets = true, Ops =
            [
                new() { Kind = "store", DayLength = 111, DayOffset = 222 },
                new() { Kind = "reset" },
            ], LightShare =
            [
                new() { Kind = "block" },
            ] },
        new() { Name = "default-asset-sky", PresetFramets = true, LightShare =
            [
                new() { Kind = "asset-data", AssetType = 0 },
                new() { Kind = "asset-id", AssetType = 0 },
            ] },
        new() { Name = "default-asset-water", PresetFramets = true, LightShare =
            [
                new() { Kind = "asset-data", AssetType = 1 },
                new() { Kind = "asset-id", AssetType = 1 },
            ] },
        new() { Name = "default-asset-day", PresetFramets = true, LightShare =
            [
                new() { Kind = "asset-data", AssetType = 2 },
                new() { Kind = "asset-id", AssetType = 2 },
            ] },
        new() { Name = "default-asset-other", PresetFramets = true, LightShare =
            [
                new() { Kind = "asset-data", AssetType = 3 },
                new() { Kind = "asset-id", AssetType = 3 },
                new() { Kind = "asset-id", AssetType = 7 },
            ] },
    ];

    /// <summary>One case's full script: what runs, and what the pin answered.</summary>
    static JsonObject Observe(CaseSpec spec, LogRecorder logs)
    {
        ResetStaticDefault();
        var assetCalls = new List<string>();
        var serviceCalls = new List<string>();
        var stored = spec.Stored ?? "";
        var land = new LandState();

        var caps = new IniConfigSource();
        if (spec.CapSection)
        {
            IConfig config = caps.AddConfig("ClientStack.LindenCaps");
            if (spec.CapValue is not null)
                config.Set("Cap_EnvironmentSettings", spec.CapValue);
        }

        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionID = RegionId;
        var scene = new FixtureScene(info, new IniConfigSource());

        if (spec.Estate)
            scene.RegisterModuleInterface<IEstateModule>(InputProxy.For<IEstateModule>((m, _) => Unexpected("IEstateModule", m)));
        if (spec.Queue)
            scene.RegisterModuleInterface<IEventQueue>(InputProxy.For<IEventQueue>((m, _) => Unexpected("IEventQueue", m)));
        if (spec.AssetService)
            scene.RegisterModuleInterface<IAssetService>(InputProxy.For<IAssetService>((m, a) =>
            {
                if (m != "Get")
                    return Unexpected("IAssetService", m);
                assetCalls.Add((string)a[0]);
                if (!spec.AssetPresent)
                    return null;
                var data = spec.AssetBodyHex is { } hex
                    ? Convert.FromHexString(hex)
                    : Encoding.UTF8.GetBytes(spec.AssetBody);
                return new AssetBase { Data = data };
            }));
        if (spec.LandChannel)
            scene.LandChannel = InputProxy.For<ILandChannel>((m, a) => m switch
            {
                "GetLandObject" => land.Answer(a),
                _ => throw new InvalidOperationException($"unexpected ILandChannel.{m}"),
            });
        scene.RegisterModuleInterface<ISimulationDataService>(InputProxy.For<ISimulationDataService>((m, a) =>
        {
            switch (m)
            {
                case "LoadRegionEnvironmentSettings":
                    serviceCalls.Add($"Load {((UUID)a[0])}");
                    return stored;
                case "StoreRegionEnvironmentSettings":
                    if (spec.StoreThrows)
                    {
                        serviceCalls.Add($"Store {((UUID)a[0])} (threw)");
                        throw new InvalidOperationException("fixture store failure");
                    }
                    stored = (string)a[1];
                    serviceCalls.Add($"Store {((UUID)a[0])} {stored}");
                    return null;
                case "RemoveRegionEnvironmentSettings":
                    serviceCalls.Add($"Remove {((UUID)a[0])}");
                    stored = "";
                    return null;
                default:
                    return Unexpected("ISimulationDataService", m);
            }
        }));

        // The walk's and SendLightShare's client: a dispatch proxy answering
        // the four members the light-share surface reads. The invoice the
        // pin's own SendLightShare draws is random, so the recording carries
        // the non-zero flag and not the value, and beside the call's text the
        // wire field the pin's own writer makes of the method name — see
        // SendText, which is the recording that tells a NUL-terminated field
        // from the bare word.
        var clientCalls = new List<(string Sent, string MethodField)>();
        IClientAPI client = InputProxy.For<IClientAPI>((m, a) =>
        {
            switch (m)
            {
                case "get_IsActive":
                    return true;
                case "get_AgentId":
                    return ClientId;
                case "SendGenericMessage":
                    clientCalls.Add(SendText(a));
                    return null;
                default:
                    return Unexpected("IClientAPI", m);
            }
        });

        var module = new EnvironmentModule();
        logs.Clear();
        module.Initialise(caps);
        var initialise = Snapshot(module, scene, logs, assetCalls, serviceCalls, 0, 0, null, Framets(module));

        module.AddRegion(scene);
        if (spec.PresetFramets)
            SetFramets(module, PresetFramets);
        logs.Clear();
        int assetMark = assetCalls.Count;
        int serviceMark = serviceCalls.Count;
        string thrown = null;
        double frametsStart = Framets(module);
        try
        {
            module.RegionLoaded(scene);
        }
        catch (Exception error)
        {
            thrown = Thrown(error);
        }
        var load = Snapshot(module, scene, logs, assetCalls, serviceCalls, assetMark, serviceMark, thrown, frametsStart);
        CheckLoadRan(spec, module, thrown, "region_loaded");

        JsonObject second = null;
        if (spec.SecondLoad)
        {
            logs.Clear();
            assetMark = assetCalls.Count;
            serviceMark = serviceCalls.Count;
            thrown = null;
            // The clock goes back to its preset for this phase, so the
            // recorded boolean measures the second load's 205 on its own.
            if (spec.PresetFramets)
                SetFramets(module, PresetFramets);
            frametsStart = Framets(module);
            try
            {
                module.RegionLoaded(scene);
            }
            catch (Exception error)
            {
                thrown = Thrown(error);
            }
            second = Snapshot(module, scene, logs, assetCalls, serviceCalls, assetMark, serviceMark, thrown, frametsStart);
            CheckLoadRan(spec, module, thrown, "second_load");
        }

        var ops = new JsonArray();
        foreach (OpSpec op in spec.Ops)
        {
            logs.Clear();
            assetMark = assetCalls.Count;
            serviceMark = serviceCalls.Count;
            thrown = null;
            // The clock goes back to its preset before every op, so each
            // op's boolean measures that op's 241 on its own: a start of
            // 1e12 cannot equal an end of 0 or of the stopwatch, and 242's
            // gate cannot move an untouched 1e12.
            if (spec.PresetFramets)
                SetFramets(module, PresetFramets);
            frametsStart = Framets(module);
            try
            {
                switch (op.Kind)
                {
                    case "store":
                        module.StoreOnRegion(new ViewerEnvironment
                        {
                            DayLength = op.DayLength,
                            DayOffset = op.DayOffset,
                        });
                        break;
                    case "store-null":
                        module.StoreOnRegion((ViewerEnvironment)null);
                        break;
                    case "reset":
                        module.ResetEnvironmentSettings(op.OtherRegion ? OtherRegionId : RegionId);
                        break;
                    default:
                        throw new InvalidOperationException($"unknown op {op.Kind}");
                }
            }
            catch (Exception error)
            {
                thrown = Thrown(error);
            }
            JsonObject snapshot = Snapshot(module, scene, logs, assetCalls, serviceCalls, assetMark, serviceMark, thrown, frametsStart);
            snapshot["op"] = op.Kind;
            ops.Add(snapshot);
        }

        var lookups = new JsonArray();
        foreach (LookupSpec lookup in spec.Lookups)
        {
            land.Answer = _ => LandObjectFor(lookup);
            ViewerEnvironment environment = module.GetEnvironment(lookup.X, lookup.Y);
            lookups.Add(new JsonObject
            {
                ["x"] = (double)lookup.X,
                ["y"] = (double)lookup.Y,
                ["cell"] = lookup.Cell,
                ["has_land_object"] = lookup.HasLandObject,
                ["environment"] = EnvJson(environment),
                ["region_environment"] = EnvJson(module.GetRegionEnvironment()),
            });
        }

        var getters = new JsonArray();
        foreach (GetterSpec getter in spec.Getters)
        {
            ViewerEnvironment environment = ResolveEnv(module, getter);
            double tBefore = Util.UnixTimeSinceEpochSecs();
            JsonNode output = Probe(module, getter, environment);
            double tAfter = Util.UnixTimeSinceEpochSecs();
            bool? composition = CompositionHolds(module, getter, environment);
            if (composition == false)
                throw new InvalidOperationException(
                    $"case {spec.Name}: probe {getter.Probe} did not compose with getPositions at its own window");
            getters.Add(new JsonObject
            {
                ["probe"] = getter.Probe,
                ["env"] = getter.Env,
                ["cell"] = getter.Cell,
                ["altitude"] = (double)getter.Altitude,
                ["x"] = (double)getter.X,
                ["y"] = (double)getter.Y,
                ["z"] = (double)getter.Z,
                ["deterministic"] = getter.Deterministic,
                ["t_before"] = tBefore,
                ["t_after"] = tAfter,
                ["output"] = output,
                ["composition_ok"] = composition,
            });
        }

        var lightShare = new JsonArray();
        foreach (LightShareProbe probe in spec.LightShare)
        {
            logs.Clear();
            lightShare.Add(RunLightShareProbe(module, probe, client, clientCalls));
        }

        return new JsonObject
        {
            ["spec"] = JsonSerializer.SerializeToNode(spec, SerializerOptions),
            ["observed"] = new JsonObject
            {
                ["initialise"] = initialise,
                ["region_loaded"] = load,
                ["second_load"] = second,
                ["ops"] = ops,
                ["lookups"] = lookups,
                ["getters"] = getters,
                ["light_share"] = lightShare,
            },
        };
    }

    static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
    };

    /// <summary>
    /// The projection verify compares: everything except the getter probes'
    /// clock windows, and the outputs of the probes whose answer cannot be
    /// re-produced at a later clock (those are checked by their invariants
    /// on the re-run instead).
    /// </summary>
    static JsonNode Project(JsonNode caseNode)
    {
        JsonObject clone = (JsonObject)caseNode.DeepClone();
        JsonArray getters = (JsonArray)clone["observed"]["getters"];
        foreach (JsonNode node in getters)
        {
            JsonObject getter = (JsonObject)node;
            getter.Remove("t_before");
            getter.Remove("t_after");
            if (getter["deterministic"]?.GetValue<bool>() == false)
                getter.Remove("output");
        }
        return clone;
    }

    static string Verify(string storedJson, JsonObject observed)
    {
        JsonNode stored = JsonNode.Parse(storedJson);
        JsonArray oldCases = (JsonArray)stored["cases"];
        JsonArray newCases = (JsonArray)observed["cases"];
        if (oldCases.Count != newCases.Count)
            return $"case count {oldCases.Count} vs {newCases.Count}";
        for (int i = 0; i < oldCases.Count; i++)
        {
            string name = oldCases[i]["spec"]["name"]?.GetValue<string>();
            // The windows move between runs; only their order is checked.
            JsonArray oldGetters = (JsonArray)oldCases[i]["observed"]["getters"];
            JsonArray newGetters = (JsonArray)newCases[i]["observed"]["getters"];
            for (int g = 0; g < oldGetters.Count; g++)
            {
                double oldBefore = oldGetters[g]["t_before"]?.GetValue<double>() ?? 0;
                double oldAfter = oldGetters[g]["t_after"]?.GetValue<double>() ?? 0;
                if (oldAfter < oldBefore)
                    return $"{name}: stored window is not ordered";
                double newBefore = newGetters[g]["t_before"]?.GetValue<double>() ?? 0;
                double newAfter = newGetters[g]["t_after"]?.GetValue<double>() ?? 0;
                if (newAfter < newBefore)
                    return $"{name}: re-run window is not ordered";
            }
            string difference = Difference(Project(oldCases[i]), Project(newCases[i]), $"case {name}");
            if (difference is not null)
                return difference;
        }
        return null;
    }

    static string Difference(JsonNode observed, JsonNode stored, string path)
    {
        if (observed is JsonObject observedObject && stored is JsonObject storedObject)
        {
            foreach (var field in observedObject)
            {
                string key = $"{path}.{field.Key}";
                if (!storedObject.TryGetPropertyValue(field.Key, out var value))
                    return $"{key} (missing)";
                if (Difference(field.Value, value, key) is { } difference)
                    return difference;
            }
            foreach (var field in storedObject)
                if (!observedObject.ContainsKey(field.Key))
                    return $"{path}.{field.Key} (extra)";
            return null;
        }
        return JsonNode.DeepEquals(observed, stored) ? null : path;
    }

    // ---- the phases ----

    static JsonObject Snapshot(EnvironmentModule module, Scene scene, LogRecorder logs,
        List<string> assetCalls, List<string> serviceCalls,
        int assetMark, int serviceMark, string thrown, double frametsStart)
    {
        double frametsEnd = Framets(module);
        return new JsonObject
        {
            ["thrown"] = thrown,
            ["enabled"] = Enabled(module),
            ["version"] = Version(module),
            ["region_env"] = EnvJson(scene.RegionEnvironment),
            ["default_env"] = EnvJson(DefaultEnv()),
            ["framets_end_equals_start"] = frametsEnd.Equals(frametsStart),
            ["gates"] = new JsonObject
            {
                ["estate"] = InstanceField(module, "m_estateModule").GetValue(module) is not null,
                ["queue"] = InstanceField(module, "m_eventQueue").GetValue(module) is not null,
                ["asset"] = InstanceField(module, "m_assetService").GetValue(module) is not null,
                ["land"] = InstanceField(module, "m_landChannel").GetValue(module) is not null,
            },
            ["asset_calls"] = Slice(assetCalls, assetMark),
            ["service_calls"] = Slice(serviceCalls, serviceMark),
            ["logs"] = logs.Rows(ModuleCategory),
        };
    }

    static JsonNode Probe(EnvironmentModule module, GetterSpec getter, ViewerEnvironment environment)
    {
        switch (getter.Probe)
        {
            case "dayfrac":
                return Num(module.GetDayFractionTime(environment));
            case "daylength":
                return Num(module.GetDayLength(environment));
            case "dayoffset":
                return Num(module.GetDayOffset(environment));
            case "sundir":
                return Vec(module.GetSunDir(environment, getter.Altitude));
            case "sunrot":
                return Quat(module.GetSunRot(environment, getter.Altitude));
            case "moondir":
                return Vec(module.GetMoonDir(environment, getter.Altitude));
            case "moonrot":
                return Quat(module.GetMoonRot(environment, getter.Altitude));
            case "region-dayfrac":
                return Num(module.GetRegionDayFractionTime());
            case "region-daylength":
                return Num(module.GetRegionDayLength());
            case "region-dayoffset":
                return Num(module.GetRegionDayOffset());
            case "region-sundir":
                return Vec(module.GetRegionSunDir(getter.Altitude));
            case "region-sunrot":
                return Quat(module.GetRegionSunRot(getter.Altitude));
            case "region-moondir":
                return Vec(module.GetRegionMoonDir(getter.Altitude));
            case "region-moonrot":
                return Quat(module.GetRegionMoonRot(getter.Altitude));
            case "pos-daylength":
                return Num(module.GetDayLength(Position(getter)));
            case "pos-dayoffset":
                return Num(module.GetDayOffset(Position(getter)));
            case "pos-sundir":
                return Vec(module.GetSunDir(Position(getter)));
            case "pos-sunrot":
                return Quat(module.GetSunRot(Position(getter)));
            case "pos-moondir":
                return Vec(module.GetMoonDir(Position(getter)));
            case "pos-moonrot":
                return Quat(module.GetMoonRot(Position(getter)));
            default:
                throw new InvalidOperationException($"unknown probe {getter.Probe}");
        }
    }

    /// <summary>
    /// The composition invariant: the geometry probe's answer must equal the
    /// pin's own `getPositions_*` at a day fraction the clock produced around
    /// the call. Returns null for probes that are not cell geometry.
    /// </summary>
    static bool? CompositionHolds(EnvironmentModule module, GetterSpec getter, ViewerEnvironment environment)
    {
        if (getter.Env != "cell")
            return null;
        switch (getter.Probe)
        {
            case "sundir":
            {
                float first = module.GetDayFractionTime(environment);
                Vector3 output = module.GetSunDir(environment, getter.Altitude);
                environment.getPositions_sundir(getter.Altitude, first, out Vector3 expected);
                return output.Equals(expected);
            }
            case "sunrot":
            {
                float first = module.GetDayFractionTime(environment);
                Quaternion output = module.GetSunRot(environment, getter.Altitude);
                environment.getPositions_sunrot(getter.Altitude, first, out Quaternion expected);
                return output.Equals(expected);
            }
            case "moondir":
            {
                float first = module.GetDayFractionTime(environment);
                Vector3 output = module.GetMoonDir(environment, getter.Altitude);
                environment.getPositions_moondir(getter.Altitude, first, out Vector3 expected);
                return output.Equals(expected);
            }
            case "moonrot":
            {
                float first = module.GetDayFractionTime(environment);
                Quaternion output = module.GetMoonRot(environment, getter.Altitude);
                environment.getPositions_moonrot(getter.Altitude, first, out Quaternion expected);
                return output.Equals(expected);
            }
            default:
                return null;
        }
    }

    static ViewerEnvironment ResolveEnv(EnvironmentModule module, GetterSpec getter)
    {
        switch (getter.Env)
        {
            case "cell":
                ViewerEnvironment environment = ViewerEnvironment.FromOSDString(getter.Cell);
                if (environment is null)
                    throw new InvalidOperationException($"the case cell does not parse: {getter.Cell}");
                return environment;
            case "region":
                return module.GetRegionEnvironment();
            case "default":
                return DefaultEnv();
            default:
                throw new InvalidOperationException($"unknown env {getter.Env}");
        }
    }

    static ILandObject LandObjectFor(LookupSpec spec)
    {
        if (!spec.HasLandObject)
            return null;
        var data = new LandData();
        if (spec.Cell is not null)
            data.Environment = ViewerEnvironment.FromOSDString(spec.Cell);
        return InputProxy.For<ILandObject>((m, _) => m switch
        {
            "get_LandData" => data,
            _ => throw new InvalidOperationException($"unexpected ILandObject.{m}"),
        });
    }

    // ---- the environment's recorded shape ----

    static readonly FieldInfo CycleField = typeof(ViewerEnvironment).GetField(
        "Cycle", BindingFlags.Instance | BindingFlags.NonPublic);

    static JsonObject EnvJson(ViewerEnvironment environment)
    {
        if (environment is null)
            return null;
        var cycle = (DayCycle)CycleField.GetValue(environment);
        return new JsonObject
        {
            ["day_length"] = environment.DayLength,
            ["day_offset"] = environment.DayOffset,
            ["flags"] = environment.Flags,
            ["version"] = environment.version,
            ["altitudes"] = Arr(environment.Altitudes.Select(altitude => (JsonNode)(double)altitude)),
            ["cycle_name"] = cycle.Name,
            ["sky_track0"] = Entries(cycle.skyTrack0),
            ["water_track"] = Entries(cycle.waterTrack),
            ["sky_tracks"] = Arr(cycle.skyTracks.Select(track =>
                track is null ? null : (JsonNode)Entries(track)).ToArray()),
            ["sky_frames"] = Arr(cycle.skyframes.Keys.Select(key => (JsonNode)key)),
            ["water_frames"] = Arr(cycle.waterframes.Keys.Select(key => (JsonNode)key)),
        };
    }

    static JsonArray Entries(List<DayCycle.TrackEntry> track) =>
        Arr(track.Select(entry => (JsonNode)new JsonArray { (double)entry.time, entry.frameName }));

    static JsonArray Arr(IEnumerable<JsonNode> items) => new(items.ToArray());

    static JsonNode Num(float value) => (double)value;

    static JsonArray Vec(Vector3 value) =>
        new() { (double)value.X, (double)value.Y, (double)value.Z };

    static JsonArray Quat(Quaternion value) =>
        new() { (double)value.X, (double)value.Y, (double)value.Z, (double)value.W };

    static Vector3 Position(GetterSpec getter) => new(getter.X, getter.Y, getter.Z);

    // ---- the light-share surface (Q569d) ----

    static readonly UUID ClientId = new("44444444-4444-4444-4444-444444444444");

    /// <summary>
    /// The sixteen shapes <c>ViewerEnvironment.ToLightShare</c>'s
    /// <c>(ushort)sky.max_y</c> (313) has to answer: NaN, both infinities,
    /// both float extremes, the four values past <c>int32</c>'s range and the
    /// in-range, truncation and <c>ushort</c>-boundary cases between them.
    /// Each is run through the pin's own compiled <c>ToLightShare</c> and
    /// recorded, so the port's table is a replay of the pin's runtime and not
    /// a transcription of a scratch run.
    /// </summary>
    static readonly float[] MaxAltitudeCastShapes =
    [
        float.NaN,
        float.PositiveInfinity,
        float.NegativeInfinity,
        70000f,
        -1f,
        1e20f,
        float.MaxValue,
        float.MinValue,
        65536f,
        -0.5f,
        2.5f,
        1605f,
        65535.9f,
        4294967296f,
        1e10f,
        8421504.5f,
    ];

    /// <summary>
    /// One light-share probe. The block and the word are recorded as the pin
    /// wrote them — hex for the bytes, field by field for the word — and the
    /// sends as the text the fake client's own arguments carried, beside the
    /// wire method field the pin's writer produced for them.
    /// </summary>
    static JsonObject RunLightShareProbe(
        EnvironmentModule module,
        LightShareProbe probe,
        IClientAPI client,
        List<(string Sent, string MethodField)> clientCalls)
    {
        switch (probe.Kind)
        {
            case "block":
                return new JsonObject
                {
                    ["kind"] = probe.Kind,
                    ["block"] = Blocks(module.MakeLightShareData()),
                };
            case "store-fresh":
                module.StoreOnRegion(new ViewerEnvironment());
                return new JsonObject { ["kind"] = probe.Kind, ["stored"] = true };
            case "send":
                module.SendLightShare(client, module.MakeLightShareData());
                return Send(probe, clientCalls);
            case "send-null":
                module.SendLightShare(client, null);
                return Send(probe, clientCalls);
            case "send-empty":
                module.SendLightShare(client, new List<byte[]>());
                return Send(probe, clientCalls);
            case "roundtrip":
                {
                    RegionLightShareData word = new();
                    module.FromLightShare(word);
                    RegionLightShareData back = module.ToLightShare();
                    return new JsonObject
                    {
                        ["kind"] = probe.Kind,
                        ["word_in"] = WordJson(word),
                        ["word_out"] = WordJson(back),
                        ["block"] = Blocks(module.MakeLightShareData()),
                    };
                }
            case "water-fog-density":
                {
                    // TB406's pair, recorded off the coincidence. The exponent
                    // is a constant of the case, as the cast shapes are: 10
                    // raises the water fog density to 1024 with the pin's own
                    // `MathF.Pow(2.0f, ...)` at 217 — neither of the two
                    // densities sqrt and log2 agree on (4 and 16) — and
                    // `ToLightShare`'s `MathF.Sqrt` at 281 answers it back as
                    // 32, where a `Log2` port answers 10. The recorded density
                    // is the water frame's own answer, read out of the stored
                    // row after the pin's `FromLightShare` ran, so the `Pow`
                    // step is recorded and not computed by the reader; the
                    // guard aborts the run when the water lookup at 275-279
                    // would miss, so no recorded answer is one the `Sqrt` at
                    // 281 did not produce.
                    RegionLightShareData word = new();
                    word.waterFogDensityExponent = 10f;
                    module.FromLightShare(word);
                    DayCycle cycle = (DayCycle)CycleField.GetValue(module.GetRegionEnvironment());
                    if (cycle.waterTrack.Count == 0
                        || !cycle.waterframes.TryGetValue(cycle.waterTrack[0].frameName, out WaterData water))
                        throw new InvalidOperationException(
                            "the water track ToLightShare reads is empty, so the density would not run");
                    RegionLightShareData back = module.ToLightShare();
                    return new JsonObject
                    {
                        ["kind"] = probe.Kind,
                        ["word_in"] = WordJson(word),
                        ["density"] = (double)water.waterFogDensity,
                        ["word_out"] = WordJson(back),
                        ["block"] = Blocks(module.MakeLightShareData()),
                    };
                }
            case "max-altitude-cast":
                {
                    // The cast the port mirrors is ViewerEnvironment.cs 313's
                    // `(ushort)sky.max_y`, reached through the pin's own
                    // compiled `ToLightShare` (270-329) and not through the
                    // module: `StoreOnRegion` writes the environment to LLSD
                    // first, and a NaN or an infinity in `max_y` would put
                    // that write — a separate observation the fixture already
                    // carries — between the cast and its answer. Each shape is
                    // placed in the sky frame the pin's own lookup at 296-299
                    // reads, and the guard aborts the run when that lookup
                    // would miss, so no row can carry an answer the cast at 313
                    // did not produce.
                    var rows = new JsonArray();
                    foreach (float value in MaxAltitudeCastShapes)
                    {
                        ViewerEnvironment environment = new();
                        environment.FromLightShare(new RegionLightShareData());
                        DayCycle cycle = (DayCycle)CycleField.GetValue(environment);
                        if (cycle.skyTrack0.Count == 0
                            || !cycle.skyframes.TryGetValue(cycle.skyTrack0[0].frameName, out SkyData sky))
                            throw new InvalidOperationException(
                                "the sky track ToLightShare reads is empty, so the cast would not run");
                        sky.max_y = value;
                        RegionLightShareData word = environment.ToLightShare();
                        rows.Add(new JsonObject
                        {
                            // The value's own IEEE-754 bits as a number, so
                            // the replay compares the exact float and not a
                            // decimal spelling of it: NaN and both infinities
                            // have no JSON number form, and a spelling would
                            // be a second transcription of the value.
                            ["input_bits"] = ((uint)BitConverter.SingleToInt32Bits(value))
                                .ToString("X8"),
                            // The int32 step the cast takes first, recorded
                            // beside the answer it lands in: the four shapes
                            // past int32's range are where a saturating and an
                            // indefinite conversion part company.
                            ["as_int"] = (int)value,
                            ["max_altitude"] = (double)word.maxAltitude,
                        });
                    }
                    return new JsonObject { ["kind"] = probe.Kind, ["rows"] = rows };
                }
            case "asset-data":
                {
                    byte[] body = module.GetDefaultAssetData(probe.AssetType);
                    return new JsonObject
                    {
                        ["kind"] = probe.Kind,
                        ["type"] = probe.AssetType,
                        ["body"] = body is null ? null : (JsonNode)Encoding.UTF8.GetString(body),
                    };
                }
            case "asset-id":
                return new JsonObject
                {
                    ["kind"] = probe.Kind,
                    ["type"] = probe.AssetType,
                    ["asset"] = module.GetDefaultAsset(probe.AssetType).ToString(),
                };
            default:
                throw new InvalidOperationException($"unknown light-share probe {probe.Kind}");
        }
    }

    static JsonNode Blocks(List<byte[]> blocks) =>
        blocks is null ? null : Arr(blocks.Select(block => (JsonNode)Convert.ToHexString(block)));

    static JsonObject Send(
        LightShareProbe probe, List<(string Sent, string MethodField)> clientCalls)
    {
        (string sent, string methodField) = clientCalls.Count == 0
            ? (null, null)
            : clientCalls[^1];
        clientCalls.Clear();
        return new JsonObject
        {
            ["kind"] = probe.Kind,
            ["sent"] = sent,
            ["method_field_hex"] = methodField,
        };
    }

    /// <summary>
    /// One <c>SendGenericMessage</c> call as the fake client sees it, beside
    /// the wire field the pin's own writer makes of the method name.
    ///
    /// The text half is the call's arguments and nothing more, which is why it
    /// cannot tell a NUL-terminated field from the bare word: the name arrives
    /// as a <c>string</c> and the encoding is the sender's, not the caller's.
    /// So the second half runs the pinned writer the sender runs.
    /// <c>LLClientView.SendGenericMessage</c> (1335-1408) writes the method
    /// with <c>Util.osUTF8Getbytes(method, data, pos + 1, 255, true)</c> at
    /// 1351 and stores the length that call returns at 1352, and that
    /// overload's <c>NullTerm</c> arm (<c>Util.cs</c> 3063-3067) appends a 0
    /// when the last byte is not already 0 and counts it in the length it
    /// returns. This calls the same pinned overload with the same arguments
    /// into a buffer of its own, at offset 1 so that offset 0 holds the length
    /// byte 1352 writes, and records the whole field — length byte, name and
    /// terminator — as hex. The recorded bytes are therefore the pin's:
    /// <c>Windlight</c> is a 10 over <c>57696e646c6967687400</c> and
    /// <c>WindlightReset</c> a 15 over its own sixteen. The parameter block is
    /// not terminated and stays out of this: 1374-1399 copies each block raw,
    /// cut at 255, which is what the <c>params=</c> hex above already records.
    /// </summary>
    static (string Sent, string MethodField) SendText(object[] a)
    {
        string method = (string)a[0];
        UUID invoice = (UUID)a[1];
        string payload = a[2] switch
        {
            List<byte[]> blocks =>
                "params=[" + string.Join(",", blocks.Select(block => Convert.ToHexString(block))) + "]",
            List<string> texts => "texts=[" + string.Join(",", texts) + "]",
            null => "params=null",
            object other => "params=" + other.GetType().Name,
        };
        // The pin's own writer at the arguments 1351 passes. The buffer is
        // longer than the 256 the call needs so that 2979's room check — the
        // one that answers 0 when pos + maxdstlen overruns — cannot be what a
        // recorded field measures.
        byte[] data = new byte[300];
        int len = Util.osUTF8Getbytes(method, data, 1, 255, true);
        if (len == 0 && method.Length != 0)
        {
            throw new InvalidOperationException(
                $"Util.osUTF8Getbytes answered 0 for {method} at the pin's own arguments");
        }
        data[0] = (byte)len;
        return (
            $"{method} invoice_nonzero={invoice != UUID.Zero} {payload}",
            Convert.ToHexString(data, 0, len + 1));
    }

    /// <summary>
    /// The legacy word field by field, in the pin's declaration order
    /// (ViewerEnvironment.cs 35-74). The replay compares the port's word
    /// against this and not against the port's own defaults.
    /// </summary>
    static JsonObject WordJson(RegionLightShareData word) => new()
    {
        ["water_color"] = Vec3(word.waterColor),
        ["water_fog_density_exponent"] = Num(word.waterFogDensityExponent),
        ["underwater_fog_modifier"] = Num(word.underwaterFogModifier),
        ["reflection_wavelet_scale"] = Vec3(word.reflectionWaveletScale),
        ["fresnel_scale"] = Num(word.fresnelScale),
        ["fresnel_offset"] = Num(word.fresnelOffset),
        ["refract_scale_above"] = Num(word.refractScaleAbove),
        ["refract_scale_below"] = Num(word.refractScaleBelow),
        ["blur_multiplier"] = Num(word.blurMultiplier),
        ["big_wave_direction"] = Vec2(word.bigWaveDirection),
        ["little_wave_direction"] = Vec2(word.littleWaveDirection),
        ["normal_map_texture"] = word.normalMapTexture.ToString(),
        ["horizon"] = Vec4(word.horizon),
        ["haze_horizon"] = Num(word.hazeHorizon),
        ["blue_density"] = Vec4(word.blueDensity),
        ["haze_density"] = Num(word.hazeDensity),
        ["density_multiplier"] = Num(word.densityMultiplier),
        ["distance_multiplier"] = Num(word.distanceMultiplier),
        ["max_altitude"] = (double)word.maxAltitude,
        ["sun_moon_color"] = Vec4(word.sunMoonColor),
        ["sun_moon_position"] = Num(word.sunMoonPosition),
        ["ambient"] = Vec4(word.ambient),
        ["east_angle"] = Num(word.eastAngle),
        ["sun_glow_focus"] = Num(word.sunGlowFocus),
        ["sun_glow_size"] = Num(word.sunGlowSize),
        ["scene_gamma"] = Num(word.sceneGamma),
        ["star_brightness"] = Num(word.starBrightness),
        ["cloud_color"] = Vec4(word.cloudColor),
        ["cloud_xy_density"] = Vec3(word.cloudXYDensity),
        ["cloud_coverage"] = Num(word.cloudCoverage),
        ["cloud_scale"] = Num(word.cloudScale),
        ["cloud_detail_xy_density"] = Vec3(word.cloudDetailXYDensity),
        ["cloud_scroll_x"] = Num(word.cloudScrollX),
        ["cloud_scroll_x_lock"] = word.cloudScrollXLock,
        ["cloud_scroll_y"] = Num(word.cloudScrollY),
        ["cloud_scroll_y_lock"] = word.cloudScrollYLock,
        ["draw_classic_clouds"] = word.drawClassicClouds,
    };

    static JsonArray Vec2(Vector2 value) => new() { (double)value.X, (double)value.Y };

    static JsonArray Vec3(Vector3 value) => Vec(value);

    static JsonArray Vec4(Vector4 value) =>
        new() { (double)value.X, (double)value.Y, (double)value.Z, (double)value.W };

    // ---- the module's private state ----

    static readonly FieldInfo DefaultEnvField = typeof(EnvironmentModule).GetField(
        "m_DefaultEnv", BindingFlags.Static | BindingFlags.NonPublic);

    static bool Enabled(EnvironmentModule module) =>
        (bool)InstanceField(module, "Enabled").GetValue(module);

    static int Version(EnvironmentModule module) =>
        (int)InstanceField(module, "m_regionEnvVersion").GetValue(module);

    static double Framets(EnvironmentModule module) =>
        (double)InstanceField(module, "m_framets").GetValue(module);

    static ViewerEnvironment DefaultEnv() => (ViewerEnvironment)DefaultEnvField.GetValue(null);

    static void ResetStaticDefault() => DefaultEnvField.SetValue(null, null);

    static void SetFramets(EnvironmentModule module, double value) =>
        InstanceField(module, "m_framets").SetValue(module, value);

    static FieldInfo InstanceField(EnvironmentModule module, string field) =>
        module.GetType().GetField(field, BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException($"missing {field}");

    static FieldInfo StaticUuidField(string field) =>
        typeof(EnvironmentModule).GetField(field, BindingFlags.Static | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException($"missing {field}");

    static string DefaultAssetId(FieldInfo field) =>
        ((UUID)field.GetValue(null)).ToString();

    /// <summary>
    /// A case that registers every gate dependency must not be disabled by
    /// a gate or end as a throw: the gate cases record what the pin does
    /// when a dependency is absent, and this is the guard that keeps an
    /// accidentally missing registration from surfacing later as a null
    /// environment somewhere in the case.
    /// </summary>
    static void CheckLoadRan(CaseSpec spec, EnvironmentModule module, string thrown, string phase)
    {
        // The cap gate is not a dependency gate: a case Initialise left
        // disabled returns at 120-121 before any of the four is read.
        if (!spec.CapSection || spec.CapValue != "localhost")
            return;
        if (!(spec.Estate && spec.Queue && spec.AssetService && spec.LandChannel))
            return;
        if (thrown is not null && !spec.ExpectThrow)
            throw new InvalidOperationException($"case {spec.Name} {phase}: unexpected throw: {thrown}");
        if (thrown is null && !Enabled(module))
            throw new InvalidOperationException(
                $"case {spec.Name} {phase}: a gate disabled the module though every dependency is registered");
    }

    static JsonArray Slice(List<string> calls, int from) =>
        Arr(calls.Skip(from).Select(call => (JsonNode)call));

    static string Thrown(Exception error) => error.GetType().Name + ": " + error.Message;

    static object Unexpected(string type, string method) =>
        throw new InvalidOperationException($"unexpected {type}.{method}");

    // ---- the case model ----

    sealed class CaseSpec
    {
        public required string Name { get; init; }
        public bool CapSection { get; init; } = true;
        public string CapValue { get; init; } = "localhost";
        public bool Estate { get; init; } = true;
        public bool Queue { get; init; } = true;
        public bool AssetService { get; init; } = true;
        public bool LandChannel { get; init; } = true;
        public bool AssetPresent { get; init; }
        public string AssetBody { get; init; }
        public string? AssetBodyHex { get; init; }
        public string Stored { get; init; }
        public bool PresetFramets { get; init; }
        public bool StoreThrows { get; init; }
        public bool ExpectThrow { get; init; }
        public bool SecondLoad { get; init; }
        public OpSpec[] Ops { get; init; } = [];
        public LookupSpec[] Lookups { get; init; } = [];
        public GetterSpec[] Getters { get; init; } = [];
        public LightShareProbe[] LightShare { get; init; } = [];
    }

    /// <summary>
    /// One light-share probe (Q569d): a call into the module's light-share
    /// surface and what the pin answered. The kinds are the row's closing
    /// list — the 249-byte block, the two sends, the round trip and the
    /// default-asset bodies — plus the sixteen shapes of
    /// <c>ViewerEnvironment.ToLightShare</c>'s <c>(ushort)sky.max_y</c> cast,
    /// which the port's table replays, and the fog-density round trip at an
    /// exponent off the coincidence, which records the pin's <c>Sqrt</c>
    /// answer where a <c>Log2</c> port would differ (TB406).
    /// </summary>
    sealed class LightShareProbe
    {
        public required string Kind { get; init; }
        public int AssetType { get; init; }
    }

    sealed class OpSpec
    {
        public required string Kind { get; init; }
        public int DayLength { get; init; }
        public int DayOffset { get; init; }
        public bool OtherRegion { get; init; }
    }

    sealed class LookupSpec
    {
        public float X { get; init; }
        public float Y { get; init; }
        public string Cell { get; init; }
        public bool HasLandObject { get; init; } = true;
    }

    sealed class GetterSpec
    {
        public required string Probe { get; init; }
        public string Env { get; init; } = "default";
        public string Cell { get; init; }
        public float Altitude { get; init; } = 500f;
        public float X { get; init; }
        public float Y { get; init; }
        public float Z { get; init; }
        public bool Deterministic { get; init; }
    }

    sealed class LandState
    {
        public Func<object[], ILandObject> Answer = _ => null;
    }

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;
    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }
    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}

/// <summary>
/// The log recorder: the same factory swap the pinned test helper's capture
/// uses, keeping the level and the logger category beside every message. The
/// fixture records the module's own category; the scene's and the services'
/// lines stay out of it.
/// </summary>
sealed class LogRecorder : ILoggerFactory
{
    readonly List<(string Category, LogLevel Level, string Message)> entries = new();

    public void Clear()
    {
        lock (entries)
            entries.Clear();
    }

    public JsonArray Rows(string category)
    {
        var rows = new JsonArray();
        lock (entries)
        {
            // A category that matches nothing is a silent hole in the
            // recording, so it says so rather than recording an empty phase.
            if (entries.Count > 0 && !entries.Any(entry => entry.Category == category))
                Console.Error.WriteLine($"environment-module: no entry in category {category}: " +
                    string.Join(", ", entries.Select(entry => entry.Category).Distinct()));
            foreach ((string recorded, LogLevel level, string message) in entries)
                if (recorded == category)
                    rows.Add(new JsonObject { ["level"] = level.ToString(), ["message"] = message });
        }
        return rows;
    }

    public ILogger CreateLogger(string categoryName) => new Recorder(this, categoryName);
    public void AddProvider(ILoggerProvider provider) { }
    public void Dispose() { }

    sealed class Recorder : ILogger
    {
        readonly LogRecorder owner;
        readonly string category;
        public Recorder(LogRecorder owner, string category)
        {
            this.owner = owner;
            this.category = category;
        }
        public IDisposable BeginScope<TState>(TState state) where TState : notnull => NullScope.Instance;
        public bool IsEnabled(LogLevel logLevel) => true;
        public void Log<TState>(LogLevel logLevel, EventId eventId, TState state, Exception exception,
            Func<TState, Exception, string> formatter)
        {
            lock (owner.entries)
                owner.entries.Add((category, logLevel, formatter(state, exception)));
        }
    }

    sealed class NullScope : IDisposable
    {
        public static readonly NullScope Instance = new();
        public void Dispose() { }
    }
}