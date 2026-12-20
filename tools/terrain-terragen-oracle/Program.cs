// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The terrain Terragen loader at Pin10 (Q732, P5.18p).
//
// What is recorded is what the pinned code answers, not what Ferroan produces:
//
//   * `Terragen.LoadStream` (`FileLoaders/Terragen.cs` 156-212) over the
//     hand-built bodies in `fixtures/terrain-terragen/` and over the bytes the
//     pin's own saver wrote — the ladder save, and the two flat saves whose
//     readback measures TB392's loss: the chunk walk (SIZE 177-181, XPTS
//     182-185, YPTS 186-189, the default arm's 4-byte skip 204-206, ALTW
//     190-203), the 16-byte magic gate at 168, the dummy 256x256 zero channel
//     it answers for a body the magic refuses, the rounding body that settles
//     the fill's float chain (200), and the exception every refusal threw;
//   * `Terragen.SaveStream` (223-304): the exact bytes for the ladder, the
//     tie, the two flat maps and the factor map that settles the save's one
//     `double` (285), and what the NaN and the two overflow maps threw at
//     `Convert.ToInt16` (279 and 280);
//   * `TerrainModule.LoadFromStream` (440-478) and `SaveToStream` (562-580)
//     over a real scene, so the loader table's `.ter` dispatch (737), the
//     `Merge` that installs the loaded channel (462) and the
//     `SupportedHeight > MaxHeight()` gate (568) are measured rather than
//     inferred;
//   * the loader's identity facts — `FileExtension` (306-309),
//     `SupportedHeight` (44-47), `ToString` (321-324) and the two tile-save
//     flags (327-335) — as the loader table registers them.
//
// `Terragen` is `internal`, so it is reached by name through the assembly the
// pin's own `JPEG` lives in; nothing here reimplements a loader.
//
// The eleven `.bin` files under the fixture directory are **inputs**,
// committed and read in both modes, so a fixture cannot be regenerated
// against bytes this run invented. Every other file is a recording.
//
// `Terragen.cs` and `TerrainModule.cs` are byte-identical at Pin9 `41f18f983b`
// and at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (diffed at the row's
// work), which is what lets the row's "match Pin9" and its Pin10 lines name one
// body of code.

using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Region.CoreModules.World.Terrain;
using OpenSim.Region.CoreModules.World.Terrain.FileLoaders;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

if (args.Length != 4 || (args[0] != "generate" && args[0] != "verify") || args[2] != "--revision")
{
    Console.Error.WriteLine("usage: TerrainTerragenOracle generate|verify <directory> --revision <sha>");
    return 2;
}

string action = args[0];
string directory = Path.GetFullPath(args[1]);
string revision = args[3];
if (revision != Pin)
{
    Console.Error.WriteLine($"revision {revision} is not {Pin}");
    return 2;
}

// The inputs, read before anything is written and in both modes. Each body's
// layout is described in `fixtures/terrain-terragen/README.md` and audited
// from the tree by `the_hand_built_bodies_are_the_layouts_they_claim` in
// `crates/ferroan-scene/src/terrain_terragen.rs`.
string[] inputNames =
{
    "ter-body.bin",
    "ter-size-only.bin",
    "ter-altw-first.bin",
    "ter-bad-magic.bin",
    "ter-short-header.bin",
    "ter-truncated.bin",
    "ter-truncated-altw.bin",
    "ter-tiny.bin",
    "ter-negative.bin",
    "ter-zero-width.bin",
    "ter-rounding.bin",
};
var inputs = new Dictionary<string, byte[]>();
foreach (string name in inputNames)
{
    string path = Path.Combine(directory, name);
    if (!File.Exists(path))
    {
        Console.Error.WriteLine($"{name} is missing from {directory}");
        return 1;
    }
    inputs[name] = File.ReadAllBytes(path);
}

var lines = new StringBuilder();
lines.Append("pin ").Append(revision).Append('\n');
foreach (string name in inputNames)
{
    byte[] body = inputs[name];
    string key = name[..^4];
    lines.Append(key).Append(' ').Append(body.Length).Append(' ').Append(Oracle.Sha(body)).Append('\n');
}

// ---------------------------------------------------------------------------
// The maps the saves run over. `ladder` tiles the eighteen values the fixture
// names over the cells at (x + 2y) mod 18, which is asymmetric in x and in y,
// so a transposed or a vertically flipped reading changes the bytes instead of
// passing. `ties` tiles ten values over (x + 3y) mod 10: 0 and 3.5 set the
// range at 4 and the base at 1, so factor is exactly 16384, and the six cells
// 1 +/- k/32768 (k odd, 1 to 5) land the elevation on exactly k+/-0.5, where
// `Convert.ToInt16` rounds half to even and a truncating or an
// away-from-zero port writes different shorts. `flat:100` is the map the
// horizontal-scale guard (247-249) fires on; `flat:100.5` is the guard's
// awkward case, where the base drops the half metre and every cell's elevation
// (0.5 * 6553600) clamps to Int16.MaxValue. `factor` is the map that settles
// the save's one `double` (285, `65536.0 / horizontalScale`): its (0,0) cell
// is 0 against a base of 127 and a factor of 65536/255, whose exact product
// lands just under the half where a float factor lands just over it, so the
// two precisions write different shorts at that cell.
// ---------------------------------------------------------------------------
TerrainChannel Map(string pattern)
{
    var channel = new TerrainChannel(16, 16);
    for (int x = 0; x < 16; x++)
    {
        for (int y = 0; y < 16; y++)
        {
            channel[x, y] = pattern switch
            {
                "ladder" => Oracle.Ladder[(x + 2 * y) % Oracle.Ladder.Length],
                "ties" => Oracle.Ties[(x + 3 * y) % Oracle.Ties.Length],
                "flat:100" => 100f,
                "flat:100.5" => 100.5f,
                "flat:21" => 21f,
                "overflow-scale" => (x == 0 && y == 0) ? 0f
                    : (x == 15 && y == 15) ? 40000f
                    : 100f,
                "overflow-base" => (x == 0 && y == 0) ? -70000f
                    : (x == 15 && y == 15) ? -40000f
                    : -55000f,
                "factor" => (x == 0 && y == 0) ? 0f
                    : (x == 15 && y == 15) ? 255f
                    : 100f,
                _ => throw new ArgumentException($"unknown pattern {pattern}"),
            };
        }
    }
    return channel;
}

TerrainChannel ladderMap = Map("ladder");
TerrainChannel tiesMap = Map("ties");
TerrainChannel flatMap = Map("flat:100");
TerrainChannel flatFractionMap = Map("flat:100.5");

// The channel indexer discards NaN and infinity on the way in
// (`TerrainChannel.cs` 150-155: `if (float.IsNaN(value) ||
// float.IsInfinity(value)) return;`), so a NaN cell never lands through
// `channel[x, y] = float.NaN` — the first run of this oracle proved it by
// saving the "nan" map as an ordinary flat one. The way the pin's own code
// puts a NaN where `SaveStream` reads it is through the underlying
// `TerrainData`, whose indexer has no guard (`TerrainData.cs` 104-112), and
// that is what the save below is measured on. The discarding indexer gets a
// line of its own: the cell it answers and the digest that must equal the
// plain map's, which is the proof the NaN never landed.
TerrainChannel nanMap = Map("flat:21");
nanMap.GetTerrainData()[7, 3] = float.NaN;
TerrainChannel indexDiscardMap = Map("flat:21");
indexDiscardMap[7, 3] = float.NaN;

lines.Append("map ladder 16 16 ").Append(Oracle.ChannelDigest(ladderMap)).Append('\n');
lines.Append("map ties 16 16 ").Append(Oracle.ChannelDigest(tiesMap)).Append('\n');
lines.Append("map flat:100 16 16 ").Append(Oracle.ChannelDigest(flatMap)).Append('\n');
lines.Append("map flat:100.5 16 16 ").Append(Oracle.ChannelDigest(flatFractionMap)).Append('\n');
lines.Append("map nan 16 16 ").Append(Oracle.ChannelDigest(nanMap)).Append('\n');
lines.Append("channel indexer discards nan cell ")
    .Append(indexDiscardMap[7, 3].ToString("R", CultureInfo.InvariantCulture))
    .Append(" digest ").Append(Oracle.ChannelDigest(indexDiscardMap)).Append('\n');
lines.Append("map overflow-scale 16 16 ").Append(Oracle.ChannelDigest(Map("overflow-scale"))).Append('\n');
lines.Append("map overflow-base 16 16 ").Append(Oracle.ChannelDigest(Map("overflow-base"))).Append('\n');
lines.Append("map factor 16 16 ").Append(Oracle.ChannelDigest(Map("factor"))).Append('\n');
lines.Append("ladder-values ").Append(string.Join(":", Oracle.Invariant(Oracle.Ladder))).Append('\n');
lines.Append("ladder-cells ").Append(Oracle.SampleCells(ladderMap)).Append('\n');
lines.Append("ties-values ").Append(string.Join(":", Oracle.Invariant(Oracle.Ties))).Append('\n');
lines.Append("ties-cells ").Append(Oracle.SampleCells(tiesMap)).Append('\n');

// ---------------------------------------------------------------------------
// The loader's identity facts, as the loader table (TerrainModule.cs 737)
// registers them.
// ---------------------------------------------------------------------------
Assembly pinAssembly = typeof(JPEG).Assembly;
Type terragenType = pinAssembly.GetType("OpenSim.Region.CoreModules.World.Terrain.FileLoaders.Terragen")
    ?? throw new InvalidOperationException("the pin carries no Terragen loader type");
ITerrainLoader terragen = (ITerrainLoader)Activator.CreateInstance(terragenType)!;

lines.Append("loader Terragen")
    .Append(" type ").Append(terragen.GetType().Name)
    .Append(" extension ").Append(terragen.FileExtension)
    .Append(" supported-height ").Append(terragen.SupportedHeight)
    .Append(" tile-save ").Append(terragen.SupportsTileSave() ? "true" : "false")
    .Append(" extended-tile-save ").Append(terragen.SupportsExtendedTileSave() ? "true" : "false")
    .Append(" tostring ").Append(terragen.ToString()).Append('\n');

// ---------------------------------------------------------------------------
// The saves, straight at the loader so the `SaveToStream` gate is not in the
// way. Each records the bytes it wrote, or what it threw and where. The four
// byte bodies are fixtures in their own right: `crates/ferroan-scene/src/
// terrain_terragen.rs` is compared with them byte for byte, which is the
// row's "the bytes the save writes match".
// ---------------------------------------------------------------------------
var saveFixtures = new List<(string Name, Oracle.Outcome Outcome)>();
foreach ((string pattern, string fixture) in new (string, string)[]
         {
             ("ladder", "ter-save-ladder.bin"),
             ("ties", "ter-save-ties.bin"),
             ("flat:100", "ter-save-flat.bin"),
             ("flat:100.5", "ter-save-flat-fractional.bin"),
             ("factor", "ter-save-factor.bin"),
         })
{
    Oracle.Outcome outcome = Oracle.Save(terragen, Map(pattern));
    lines.Append($"save Terragen {pattern} ").Append(outcome.Described()).Append('\n');
    if (outcome.Bytes is null)
    {
        Console.Error.WriteLine($"Terragen.SaveStream wrote no bytes for {pattern}: {outcome.Described()}");
        return 1;
    }
    lines.Append($"save Terragen {pattern} head ").Append(Oracle.Hex(outcome.Bytes, 16)).Append('\n');
    saveFixtures.Add((fixture, outcome));
}

// The tie cells' shorts, read off the bytes the save wrote: every elevation
// the tie map makes is a half-integer, and this is what the pin wrote for
// each. The cell is the ten values' first appearance under (x + 3y) mod 10,
// and the short is the body's own, at 64 + 2 * (y * 16 + x) — the header is
// magic 16 + SIZE 8 + XPTS 8 + YPTS 8 + SCAL 16 + ALTW 8.
lines.Append("save Terragen ties elevations ")
    .Append(Oracle.TieElevations(tiesMap, saveFixtures[1].Outcome.Bytes ?? Array.Empty<byte>())).Append('\n');

// The three maps the pin refuses to save, and the throw each answers. The
// NaN one carries its cell through `GetTerrainData()`, above: the channel's
// own indexer would have discarded it.
Oracle.Outcome nanOutcome = Oracle.Save(terragen, nanMap);
lines.Append("save Terragen nan ").Append(nanOutcome.Described()).Append('\n');
if (nanOutcome.Bytes is not null)
{
    Console.Error.WriteLine($"the pin saved the nan map: {nanOutcome.Described()}");
    return 1;
}
// The seed-cell NaN. `SaveStream` reads `map[0, 0]` first (Terragen.cs 228)
// and seeds both bounds from it, so a NaN there moves neither bound (228-241)
// and both stay NaN; the scale conversion at ALTW (279) is then the first to
// throw and the refusal names the scale. The recorded line proves only that
// the pin refuses the map - it carries the same Int32 message as the [7, 3]
// line, and a sentinel-seeded scan refuses both maps too. What tells a
// [0, 0]-seeded scan apart from a sentinel-seeded one is Ferroan's named
// refusal, standing on the pin's write order: 279 precedes every elevation
// write at 296, and sentinels skip the NaN, find finite bounds from the rest
// of the map and throw at an elevation instead. The cell reaches the pin
// through `GetTerrainData()` for the same reason the [7, 3] one does - the
// channel indexer discards NaN (150-155).
TerrainChannel nanSeedMap = Map("flat:21");
nanSeedMap.GetTerrainData()[0, 0] = float.NaN;
Oracle.Outcome nanSeedOutcome = Oracle.Save(terragen, nanSeedMap);
lines.Append("save Terragen nan-seed ").Append(nanSeedOutcome.Described()).Append('\n');
if (nanSeedOutcome.Bytes is not null)
{
    Console.Error.WriteLine($"the pin saved the nan-seed map: {nanSeedOutcome.Described()}");
    return 1;
}
foreach (string pattern in new[] { "overflow-scale", "overflow-base" })
{
    Oracle.Outcome outcome = Oracle.Save(terragen, Map(pattern));
    lines.Append($"save Terragen {pattern} ").Append(outcome.Described()).Append('\n');
    if (outcome.Bytes is not null)
    {
        Console.Error.WriteLine($"the pin saved the {pattern} map: {outcome.Described()}");
        return 1;
    }
}
// The empty map, recorded whatever the pin does with it. The channel's indexer
// getter answers 0 for an out-of-bounds `[0, 0]` (`TerrainChannel.cs` 146-149:
// `if (x < 0 || x >= Width || y < 0 || y >= Height) return 0;`), so a 0-by-0
// channel seeds the scan from 0, the fill loops never run, the flat guard lifts
// the scale to 0.01 (247-249), `Convert.ToInt16(0.01)` truncates it to 0 and
// the base to 0, and the pin writes the 68-byte header and EOF rather than
// throwing. No guard assumes either answer: the line is the measurement, and
// Ferroan's empty-map handling is held to whatever it says.
Oracle.Outcome emptyOutcome = Oracle.Save(terragen, new TerrainChannel(0, 0));
lines.Append("save Terragen empty ").Append(emptyOutcome.Described()).Append('\n');

// ---------------------------------------------------------------------------
// The loads, over every committed body and over the bytes the pin's own saver
// wrote. Each records the channel it answered and its digest and cells, or the
// exception it threw.
// ---------------------------------------------------------------------------
Oracle.Outcome ladderSave = saveFixtures[0].Outcome;
lines.Append("load Terragen ter-body ").Append(Oracle.Load(terragen, inputs["ter-body.bin"])).Append('\n');
lines.Append("load Terragen pin-save ").Append(Oracle.Load(terragen, ladderSave.Bytes)).Append('\n');
// The two flat saves read back through the pin's own loader. The save's flat
// guard lifts the scale to 0.01f (247-249) and `Convert.ToInt16(0.01f)`
// truncates it to a scale short of 0, which the loader then reads as
// 0/65536: every cell answers the floored base and the map's fraction never
// comes back. `load Terragen flat-fractional-save` is that loss measured
// rather than inferred — the map was flat at 100.5 and the line answers 100
// — which is what TB392 records; Ferroan's loader matches the answer.
lines.Append("load Terragen flat-save ").Append(Oracle.Load(terragen, saveFixtures[2].Outcome.Bytes)).Append('\n');
lines.Append("load Terragen flat-fractional-save ").Append(Oracle.Load(terragen, saveFixtures[3].Outcome.Bytes)).Append('\n');
lines.Append("load Terragen size-only ").Append(Oracle.Load(terragen, inputs["ter-size-only.bin"])).Append('\n');
lines.Append("load Terragen altw-first ").Append(Oracle.Load(terragen, inputs["ter-altw-first.bin"])).Append('\n');
lines.Append("load Terragen bad-magic ").Append(Oracle.Load(terragen, inputs["ter-bad-magic.bin"])).Append('\n');
lines.Append("load Terragen short-header ").Append(Oracle.Load(terragen, inputs["ter-short-header.bin"])).Append('\n');
lines.Append("load Terragen truncated ").Append(Oracle.Load(terragen, inputs["ter-truncated.bin"])).Append('\n');
lines.Append("load Terragen truncated-altw ").Append(Oracle.Load(terragen, inputs["ter-truncated-altw.bin"])).Append('\n');
lines.Append("load Terragen tiny ").Append(Oracle.Load(terragen, inputs["ter-tiny.bin"])).Append('\n');
lines.Append("load Terragen negative ").Append(Oracle.Load(terragen, inputs["ter-negative.bin"])).Append('\n');
lines.Append("load Terragen zero-width ").Append(Oracle.Load(terragen, inputs["ter-zero-width.bin"])).Append('\n');
// The rounding body: the same scale and base as ter-body, and six of its
// twelve tiles are the shorts for which the pin's float chain — a float
// product and then a float add (Terragen.cs 200) — answers a different float
// than one exact double chain cast once does. The other six tiles are controls
// on which both chains agree, including ter-body's own extremes, so the line
// below is the float chain's and no double-reading port can match it.
lines.Append("load Terragen rounding ").Append(Oracle.Load(terragen, inputs["ter-rounding.bin"])).Append('\n');

// The working directory becomes the one the pin's assemblies live in before
// the scene is built. The pin loads its services by bare file name —
// `ServerUtils.LoadPlugin` (ServerUtils.cs 240) and `ServiceBase.LoadPlugin`
// (ServiceBase.cs 72) both call `Assembly.LoadFrom` with the name alone, and
// on .NET 10 that resolves against the process working directory (measured on
// this host: from the oracle's own output directory the bare name finds
// `OpenSim.Services.InventoryService.dll`, from the repository root it throws
// `FileNotFoundException`). `SceneHelpers` starts five services that way and
// `LocalInventoryServicesConnector.Initialise` throws when its plugin loads
// as null, so under `cargo xtask` — which runs `dotnet run` with the
// repository root as the working directory — the process aborts at the
// constructor below unless the directory is the one all 115 pin DLLs were
// copied into. Nothing above reads a file by a relative path — the inputs
// come from the argument — so the move changes no measurement;
// `tools/terrain-image-oracle/Program.cs` makes the same move for its own
// working-directory dependency.
Directory.SetCurrentDirectory(AppContext.BaseDirectory);

// ---------------------------------------------------------------------------
// The module paths: `LoadFromStream` 440-478 and `SaveToStream` 562-580 over
// the loader table's `.ter` row (737). `Merge` (TerrainChannel.cs 221-292)
// with the zero displacement and zero rotation `LoadFromStream` passes copies
// the loaded channel over the scene's cell for cell at equal sizes, so the
// channel read after the load is what the viewer's `LayerData` will carry.
// ---------------------------------------------------------------------------
var helpers = new SceneHelpers();

// A scene whose channel is the ladder map, for the saves and the gate.
Scene saves = helpers.SetupScene("terrain-terragen-saves", UUID.Random(), 1002, 1000);
saves.Heightmap = Map("ladder");
SceneHelpers.SetupSceneModules(saves, new TerrainModule());
ITerrainModule savesTerrain = saves.RequestModuleInterface<ITerrainModule>()
    ?? throw new InvalidOperationException("the scene registered no terrain module");

Oracle.Outcome moduleLadderSave = Oracle.ModuleSave(savesTerrain, "terrain.ter");
lines.Append("module save .ter ").Append(moduleLadderSave.Described()).Append('\n');
lines.Append("module save .ter gate 5000 ").Append(Oracle.ModuleSaveGate(saves, "terrain.ter", 5000f)).Append('\n');
lines.Append("module save .ter gate 4094 ").Append(Oracle.ModuleSaveGate(saves, "terrain.ter", 4094f)).Append('\n');
lines.Append("module save .ter gate 4095 ").Append(Oracle.ModuleSaveGate(saves, "terrain.ter", 4095f)).Append('\n');

// A second scene for the load that succeeds, so the merge is read off a
// channel nothing else has touched.
Scene loads = helpers.SetupScene("terrain-terragen-loads", UUID.Random(), 1003, 1000);
loads.Heightmap = Map("ladder");
SceneHelpers.SetupSceneModules(loads, new TerrainModule());
ITerrainModule loadsTerrain = loads.RequestModuleInterface<ITerrainModule>()
    ?? throw new InvalidOperationException("the scene registered no terrain module");
lines.Append("module load .ter ").Append(Oracle.ModuleLoad(loadsTerrain, "terrain.ter", ladderSave.Bytes)).Append('\n');
lines.Append("module channel after .ter load ").Append(Oracle.ChannelDigest(loads.Heightmap)).Append('\n');
lines.Append("module cells after .ter load ").Append(Oracle.SampleCells(loads.Heightmap)).Append('\n');
// The dispatch is the single-argument `EndsWith`, case sensitive as Q730
// measured for `.jpg` on this runtime: an upper-case name finds no loader.
lines.Append("module load .TER ").Append(Oracle.ModuleLoad(loadsTerrain, "terrain.TER", ladderSave.Bytes)).Append('\n');

// ---------------------------------------------------------------------------
// Assemble.
// ---------------------------------------------------------------------------
byte[] encoded = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(lines.ToString());
string digest = Convert.ToHexString(SHA256.HashData(encoded)).ToLowerInvariant();
Directory.CreateDirectory(directory);
string casesPath = Path.Combine(directory, "cases.txt");
string digestPath = Path.Combine(directory, "digest.txt");

if (action == "verify")
{
    foreach (string missing in new[] { casesPath, digestPath }.Concat(saveFixtures.Select(f => Path.Combine(directory, f.Name))))
    {
        if (!File.Exists(missing))
        {
            Console.Error.WriteLine($"{Path.GetFileName(missing)} is missing");
            return 1;
        }
    }
    byte[] stored = File.ReadAllBytes(casesPath);
    string storedDigest = File.ReadAllText(digestPath).Trim();
    if (!stored.AsSpan().SequenceEqual(encoded) || storedDigest != digest)
    {
        Console.Error.WriteLine($"terrain terragen fixture differs: {digest}");
        return 1;
    }
    foreach ((string name, Oracle.Outcome outcome) in saveFixtures)
    {
        byte[] storedSave = File.ReadAllBytes(Path.Combine(directory, name));
        if (!storedSave.AsSpan().SequenceEqual(outcome.Bytes))
        {
            Console.Error.WriteLine(
                $"{name} differs: {Oracle.Sha(outcome.Bytes)} against {storedSave.Length} stored bytes");
            return 1;
        }
    }
    // The module path writes the same bytes the direct save wrote: one channel,
    // one loader, one stream.
    if (moduleLadderSave.Bytes is null || !moduleLadderSave.Bytes.AsSpan().SequenceEqual(ladderSave.Bytes))
    {
        Console.Error.WriteLine("module save .ter differs from save Terragen ladder");
        return 1;
    }
}
else
{
    File.WriteAllBytes(casesPath, encoded);
    File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
    foreach ((string name, Oracle.Outcome outcome) in saveFixtures)
    {
        File.WriteAllBytes(Path.Combine(directory, name), outcome.Bytes);
    }
}

Console.Out.Write(lines.ToString());
return 0;

/// <summary>
/// The measurements that do not need a scene, and the three that do.
/// </summary>
static class Oracle
{
    /// The eighteen ladder values, in the order the fixture names them: the
    /// same set Q730's recording uses, whose range (max 1000, min -100) is an
    /// even integer, so the base lands at 450 and the top cell's elevation
    /// (550 * 65536 / 1100) is exactly 32768, which the clamp at 291-294 takes
    /// down to Int16.MaxValue.
    public static readonly float[] Ladder =
    {
        0f, -1f, -100f, 0.25f, 0.5f, 1f, 63.5f, 64f, 100f, 127f, 127.5f, 128f, 200f, 254f, 255f, 511f, 512f, 1000f,
    };

    /// The ten tie values: the two range-setters, the six cells whose
    /// elevation is exactly a half-integer (1 +/- k/32768 for odd k over a
    /// base of 1 and a factor of 16384), and the two exact controls.
    public static readonly float[] Ties =
    {
        0f, 3.5f,
        1f + 1f / 32768f, 1f + 3f / 32768f, 1f + 5f / 32768f,
        1f - 1f / 32768f, 1f - 3f / 32768f, 1f - 5f / 32768f,
        1.25f, 0.75f,
    };

    /// One operation's answer: bytes it wrote, or the exception it threw, or the
    /// string a void call left.
    public sealed class Outcome
    {
        public byte[] Bytes;
        public string Threw;
        public string Note;

        public string Described()
        {
            if (Threw is not null)
                return $"threw {Threw}";
            if (Bytes is not null)
                return $"wrote {Bytes.Length} bytes {Sha(Bytes)}";
            return Note ?? "returned";
        }
    }

    public static string Sha(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();

    public static string Hex(byte[] bytes, int count) =>
        Convert.ToHexString(bytes, 0, Math.Min(count, bytes.Length)).ToLowerInvariant();

    public static string[] Invariant(float[] values) =>
        values.Select(value => value.ToString("R", CultureInfo.InvariantCulture)).ToArray();

    /// The cells of a channel in `y * width + x` order, the order
    /// `ferroan_scene::Heightmap` keeps, as their own float bits.
    public static string ChannelDigest(ITerrainChannel channel)
    {
        using var buffer = new MemoryStream();
        for (int y = 0; y < channel.Height; y++)
        {
            for (int x = 0; x < channel.Width; x++)
            {
                buffer.Write(BitConverter.GetBytes(channel[x, y]));
            }
        }
        return Sha(buffer.ToArray());
    }

    /// Eight cells read off the channel, so a reader can see the values and not
    /// only their digest. Culture-invariant, full round-trip precision. The
    /// indices run to 15, so a channel smaller than 16 on either side answers
    /// the digest alone.
    public static string SampleCells(ITerrainChannel channel)
    {
        if (channel.Width < 16 || channel.Height < 16)
            return "none";
        int[] xs = { 0, 1, 5, 8, 15, 0, 7, 15 };
        int[] ys = { 0, 3, 8, 15, 15, 12, 4, 1 };
        var text = new StringBuilder();
        for (int i = 0; i < xs.Length; i++)
        {
            if (i > 0)
                text.Append(' ');
            text.Append(FormattableString.Invariant(
                $"({xs[i]},{ys[i]})={channel[xs[i], ys[i]].ToString("R", CultureInfo.InvariantCulture)}"));
        }
        return text.ToString();
    }

    /// The elevation each of the tie map's ten values made, and the short the
    /// save body itself carries for it, so the rounding rule is readable from
    /// the fixture and not only recoverable from the bytes. The short is read
    /// out of `saved` at 64 + 2 * (y * 16 + x): the header is magic 16 + SIZE 8
    /// + XPTS 8 + YPTS 8 + SCAL 16 + ALTW 8, and the data is y outer and x
    /// inner. The elevation column is the formula at 282-296 recomputed for
    /// reading; the short column is the pin's own output, and the two are the
    /// comparison Ferroan's save is held to. The scan below seeds both bounds
    /// from `channel[0, 0]` exactly as `SaveStream` does (`Terragen.cs`
    /// 228-229), not from the sentinels; the tie map carries no NaN, so the
    /// two seedings answer the same bounds here and the column is the pin's.
    public static string TieElevations(ITerrainChannel channel, byte[] saved)
    {
        // `find the max and min heights on the map` (Terragen.cs 227), seeded
        // from `map[0, 0]` (228-229) and compared strictly (236-240).
        float heightMax = channel[0, 0];
        float heightMin = channel[0, 0];
        for (int y = 0; y < channel.Height; y++)
        {
            for (int x = 0; x < channel.Width; x++)
            {
                float current = channel[x, y];
                if (heightMax < current)
                    heightMax = current;
                if (heightMin > current)
                    heightMin = current;
            }
        }
        float baseHeight = (float)Math.Floor(0.5f * (heightMax + heightMin));
        float horizontalScale = (float)Math.Ceiling(heightMax - heightMin);
        if (horizontalScale < 0.01f)
            horizontalScale = 0.01f;
        double factor = 65536.0 / horizontalScale;
        var text = new StringBuilder();
        for (int i = 0; i < Ties.Length; i++)
        {
            int x = -1;
            int y = -1;
            for (int yy = 0; yy < 16 && x < 0; yy++)
                for (int xx = 0; xx < 16; xx++)
                    if ((xx + 3 * yy) % Ties.Length == i)
                    {
                        x = xx;
                        y = yy;
                        break;
                    }
            if (x < 0 || saved.Length < 64 + 2 * (y * 16 + x) + 2)
                throw new InvalidOperationException($"tie value {i} has no cell or no byte");
            float elevation = (float)((Ties[i] - baseHeight) * factor);
            if (elevation > short.MaxValue)
                elevation = short.MaxValue;
            else if (elevation < short.MinValue)
                elevation = short.MinValue;
            short written = BitConverter.ToInt16(saved, 64 + 2 * (y * 16 + x));
            if (i > 0)
                text.Append(' ');
            text.Append(FormattableString.Invariant(
                $"v{i}=({x},{y}) value={Ties[i].ToString("R", CultureInfo.InvariantCulture)} elevation={elevation.ToString("R", CultureInfo.InvariantCulture)} short={written}"));
        }
        return text.ToString();
    }

    /// `loader.SaveStream` over a channel: the bytes it wrote, or what it threw.
    public static Outcome Save(ITerrainLoader loader, ITerrainChannel channel)
    {
        using var stream = new MemoryStream();
        try
        {
            loader.SaveStream(stream, channel);
        }
        catch (Exception error)
        {
            return new Outcome { Threw = Describe(error) };
        }
        return new Outcome { Bytes = stream.ToArray() };
    }

    /// `loader.LoadStream` over a body: the channel it answered, or what it threw.
    public static string Load(ITerrainLoader loader, byte[] body)
    {
        using var stream = new MemoryStream(body, writable: false);
        try
        {
            ITerrainChannel channel = loader.LoadStream(stream);
            return FormattableString.Invariant(
                $"channel {channel.Width}x{channel.Height} {ChannelDigest(channel)} cells {SampleCells(channel)}");
        }
        catch (Exception error)
        {
            return Describe(error);
        }
    }

    /// `TerrainModule.LoadFromStream` over a body under a file name.
    public static string ModuleLoad(ITerrainModule terrain, string filename, byte[] body)
    {
        using var stream = new MemoryStream(body, writable: false);
        try
        {
            terrain.LoadFromStream(filename, stream);
            return "loaded";
        }
        catch (Exception error)
        {
            return Describe(error);
        }
    }

    /// `TerrainModule.SaveToStream` over the scene's own channel.
    public static Outcome ModuleSave(ITerrainModule terrain, string filename)
    {
        using var stream = new MemoryStream();
        try
        {
            terrain.SaveToStream(filename, stream);
        }
        catch (Exception error)
        {
            return new Outcome { Threw = Describe(error) };
        }
        byte[] written = stream.ToArray();
        return written.Length == 0
            ? new Outcome { Note = "wrote nothing" }
            : new Outcome { Bytes = written };
    }

    /// `SaveToStream` on a channel whose maximum puts `SupportedHeight` at or
    /// below the gate, which is the branch at 568 that selects no loader. The
    /// scene's own channel is put back afterwards, so the next measurement reads
    /// the map it expects.
    public static string ModuleSaveGate(Scene scene, string filename, float maximum)
    {
        ITerrainModule terrain = scene.RequestModuleInterface<ITerrainModule>()!;
        ITerrainChannel before = scene.Heightmap;
        terrain.UndoTerrain(Filled(maximum));
        Outcome outcome = ModuleSave(terrain, filename);
        terrain.UndoTerrain(before);
        return outcome.Described();
    }

    /// A 16x16 channel every cell of which is `value`.
    public static TerrainChannel Filled(float value)
    {
        var channel = new TerrainChannel(16, 16);
        for (int x = 0; x < 16; x++)
        {
            for (int y = 0; y < 16; y++)
                channel[x, y] = value;
        }
        return channel;
    }

    public static string Describe(Exception error) =>
        FormattableString.Invariant($"{error.GetType().Name}: {error.Message}");
}