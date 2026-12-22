// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The terrain loader table and its dispatch at Pin10 (Q733, P5.18i).
//
// What is recorded is what the pinned code answers, not what Ferroan produces:
//
//   * the loader table as `AddRegion` leaves it — the eleven keys
//     `TerrainModule.InstallDefaultEffects` registers (735-745) plus the
//     twelfth the self-scan `LoadPlugins()` (627-682) registers,
//     `GenericSystemDrawing` itself under its `.gsd` — read back through
//     reflection from an initialised module: every key in the dictionary's own
//     iteration order with the loader it maps to (`GetType().Name`,
//     `FileExtension`, `SupportedHeight`, both tile-save flags and
//     `ToString()`), and the three alias pairs (`ReferenceEquals` on the
//     values the keys hold);
//   * `TerrainModule.LoadFromStream` (440-448, the thin overload the
//     production callers use, delegating to 450-478) over a real scene for
//     every extension the table registers and for three names no key matches,
//     so the heightmap the scene carries after each load — the merged
//     channel, digest and cells — and the `TerrainException` an unknown
//     extension throws are measured rather than inferred;
//   * `TerrainChannel.Merge` (221-292) through the five-argument overload
//     (450) with displacement, a Z offset, a rotation about the body's centre
//     and a rotation about the origin, each over a scene whose channel is
//     filled to 21 m, so the copy, the clip, the smoothing and the final
//     write's missing Z are each observable in the recorded channel;
//   * `TerrainModule.SaveToStream` (562-580) over four scenes whose channel
//     maxima sit either side of both `SupportedHeight` values, so the
//     `SupportedHeight > MaxHeight()` gate (568) and `MaxHeight()`
//     (`TerrainChannel.cs` 174-186, `(int)max + 1` including the overflow
//     cast) are measured for every extension, and the two savers the pin's
//     Skia cannot run (`BMP`, `JPEG` — TB393 and TB391) are recorded throwing
//     through the module;
//   * the four derived bodies themselves: the pin's own `RAW32`, `Terragen`,
//     `LLRAW` and `PNG` savers over one 256x256 ladder map, whose bytes are
//     committed whole because the loads are compared against them, and the
//     committed hand-built 16x16 BMP the pin's Skia can decode but its
//     encoders cannot write.
//
// `fixtures/terrain-formats/bmp-body.bmp` is an **input**, committed and read
// in both modes, so a fixture cannot be regenerated against bytes this run
// invented; its layout is written out in `fixtures/terrain-formats/README.md`
// and the port's `the_bodies_are_the_bytes_the_recording_names` holds the
// committed file to that layout. `body.r32`, `body.ter`, `body.raw` and
// `body.png` are derived from the ladder map below in both modes, written in
// generate mode and compared byte for byte in verify mode, with each body's
// length and SHA-256 recorded beside the committed input's line.

using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Region.CoreModules.World.Terrain;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

if (args.Length != 4 || (args[0] != "generate" && args[0] != "verify") || args[2] != "--revision")
{
    Console.Error.WriteLine("usage: TerrainFormatsOracle generate|verify <directory> --revision <sha>");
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

// `cargo xtask` runs the oracle with the repository root as the working
// directory, and `ServerUtils.LoadPlugin` reaches the inventory service through
// `Assembly.LoadFrom("OpenSim.Services.InventoryService.dll")`, which resolves
// that bare name against the process working directory and not the application
// directory. Every other oracle that builds a `SceneHelpers` makes the same
// change for the same reason; the directory argument is absolute, so nothing
// below depends on the previous working directory.
Directory.SetCurrentDirectory(AppContext.BaseDirectory);

// ---------------------------------------------------------------------------
// The committed input and the two maps every derived body and scene is built
// from.
// ---------------------------------------------------------------------------
string bmpPath = Path.Combine(directory, "bmp-body.bmp");
if (!File.Exists(bmpPath))
{
    Console.Error.WriteLine($"bmp-body.bmp is missing from {directory}");
    return 1;
}
byte[] bmpBody = File.ReadAllBytes(bmpPath);

// The body ladder is the LLRAW fixture's: twenty values carrying the clamps
// (-1, -100), the table's ties (0, 1), the gap values (0.3, 300.5, 508), the
// maximum (508.0078125) and the heights above it (511, 1000), tiled at
// (x + 2y) mod 20 so the pattern is asymmetric in x and in y.
float[] ladder =
{
    0f, -1f, -100f, 0.0078125f, 0.25f, 0.5f, 1f, 63.5f, 64f, 100f,
    127.5f, 128f, 200f, 255f, 300.5f, 508f, 508.0078125f, 511f, 1000f, 0.3f,
};
// The low save scene's ladder: twenty distinct values under 256, so the
// scene's MaxHeight (252) leaves both SupportedHeight gates open (256 > 252
// and 4096 > 252) and every registered saver runs.
float[] lowLadder =
{
    3f, 17f, 33f, 50f, 64f, 81f, 98f, 115f, 132f, 149f,
    166f, 183f, 200f, 217f, 234f, 251f, 5f, 10f, 15f, 250f,
};

var lines = new StringBuilder();
lines.Append("pin ").Append(revision).Append('\n');
lines.Append("ladder-values ").Append(string.Join(":", Oracle.Invariant(ladder))).Append('\n');
TerrainChannel ladderMap = Oracle.Map(256, 256, ladder);
lines.Append("map ladder 256 256 ").Append(Oracle.ChannelDigest(ladderMap)).Append('\n');
lines.Append("low-ladder-values ").Append(string.Join(":", Oracle.Invariant(lowLadder))).Append('\n');
TerrainChannel lowMap = Oracle.Map(256, 256, lowLadder);
lines.Append("map low 256 256 ").Append(Oracle.ChannelDigest(lowMap)).Append('\n');

// ---------------------------------------------------------------------------
// The loader table, read back from an initialised module through reflection.
// The iteration order is the dictionary's own — the order the pin's three
// dispatch loops walk — and is part of the recording.
// ---------------------------------------------------------------------------
var helpers = new SceneHelpers();
// Every scene registers with the process-wide grid registry, and two regions
// at one loc overlap ("Region overlaps another region", Scene.cs 2425); each
// scene gets its own x, as the llraw oracle's two scenes do (1000 and 1001).
uint sceneX = 1000;
Scene NewScene(string name) => helpers.SetupScene(name, UUID.Random(), sceneX++, 1000);
Scene table = NewScene("q733-table");
table.Heightmap = new TerrainChannel(256, 256);
var module = new TerrainModule();
SceneHelpers.SetupSceneModules(table, module);
ITerrainModule tableTerrain = table.RequestModuleInterface<ITerrainModule>()
    ?? throw new InvalidOperationException("the scene registered no terrain module");

FieldInfo loadersField = typeof(TerrainModule)
        .GetField("m_loaders", BindingFlags.NonPublic | BindingFlags.Instance)
    ?? throw new InvalidOperationException("the pin carries no m_loaders field");
var loaders = (Dictionary<string, ITerrainLoader>)loadersField.GetValue(module)!;

lines.Append("table rows ").Append(loaders.Count).Append('\n');
foreach (KeyValuePair<string, ITerrainLoader> entry in loaders)
{
    ITerrainLoader loader = entry.Value;
    lines.Append("table ").Append(entry.Key)
        .Append(" type ").Append(loader.GetType().Name)
        .Append(" extension ").Append(loader.FileExtension)
        .Append(" supported-height ").Append(loader.SupportedHeight)
        .Append(" tile-save ").Append(loader.SupportsTileSave() ? "true" : "false")
        .Append(" extended-tile-save ").Append(loader.SupportsExtendedTileSave() ? "true" : "false")
        .Append(" tostring ").Append(loader.ToString()).Append('\n');
}
// The three alias pairs the registration writes (735-745), measured after
// AddRegion. The `.f32`/`.r32` and `.jpeg`/`.jpg` pairs measure **false**,
// and the twelfth key `.gsd` is in the table: `AddRegion` ends with
// `LoadPlugins()` (274), whose parameterless overload (627) scans
// `Assembly.GetCallingAssembly()` — this module's own assembly, `AddRegion`
// being its caller — and re-registers a fresh instance of every PUBLIC
// `ITerrainLoader` type under the *interface* `FileExtension` (658 skips
// abstract and non-public types; BMP, PNG, GIF, TIFF and Terragen are
// internal). That replaces `.r32`, `.raw` and `.jpg` with fresh instances —
// `.f32` and `.jpeg` keep the ones 735-745 wrote — and registers
// `GenericSystemDrawing` itself under its own `.gsd` (44-47), the twelfth
// key. The loaders are stateless, so a fresh instance behaves as its class
// does and the split is not observable through a load or a save; both facts
// are the dispatch loops' state, so both are recorded, not guarded.
foreach ((string alias, string original) in new[] { (".f32", ".r32"), (".jpeg", ".jpg"), (".tiff", ".tif") })
{
    bool same = loaders.ContainsKey(alias) && loaders.ContainsKey(original)
        && ReferenceEquals(loaders[alias], loaders[original]);
    lines.Append("table alias ").Append(alias).Append(" same-instance ").Append(original)
        .Append(' ').Append(same ? "true" : "false").Append('\n');
}

// The keys in the dictionary's iteration order; the sweeps below walk them and
// the port's table must hold them in this order.
string[] extensions = loaders.Keys.ToArray();
if (extensions.Length == 0)
{
    Console.Error.WriteLine("the loader table is empty");
    return 1;
}
// The `.gsd` row's loader is whichever GSD descendant the self-scan registered
// last; its body follows its type, like the `.bmp` and image rows' do.
if (!loaders.ContainsKey(".gsd"))
{
    Console.Error.WriteLine("the table registers no .gsd key");
    return 1;
}
string gsdLoader = loaders[".gsd"].GetType().Name;

// ---------------------------------------------------------------------------
// The derived bodies: the pin's own savers over the ladder map. The BMP the
// pin's encoders cannot write (TB393) is the committed input instead.
// ---------------------------------------------------------------------------
Oracle.Outcome r32Outcome = Oracle.Save(loaders[".r32"], ladderMap);
Oracle.Outcome terOutcome = Oracle.Save(loaders[".ter"], ladderMap);
Oracle.Outcome rawOutcome = Oracle.Save(loaders[".raw"], ladderMap);
Oracle.Outcome pngOutcome = Oracle.Save(loaders[".png"], ladderMap);
foreach ((string tag, Oracle.Outcome outcome) in new[]
         {
             ("r32", r32Outcome), ("ter", terOutcome), ("raw", rawOutcome), ("png", pngOutcome),
         })
{
    if (outcome.Bytes is null)
    {
        Console.Error.WriteLine($"the {tag} body derivation did not write bytes: {outcome.Described()}");
        return 1;
    }
}
byte[] r32Body = r32Outcome.Bytes;
byte[] terBody = terOutcome.Bytes;
byte[] rawBody = rawOutcome.Bytes;
byte[] pngBody = pngOutcome.Bytes;

lines.Append("body r32 ").Append(r32Body.Length).Append(' ').Append(Oracle.Sha(r32Body)).Append('\n');
lines.Append("body ter ").Append(terBody.Length).Append(' ').Append(Oracle.Sha(terBody)).Append('\n');
lines.Append("body raw ").Append(rawBody.Length).Append(' ').Append(Oracle.Sha(rawBody)).Append('\n');
lines.Append("body png ").Append(pngBody.Length).Append(' ').Append(Oracle.Sha(pngBody)).Append('\n');
lines.Append("body bmp ").Append(bmpBody.Length).Append(' ').Append(Oracle.Sha(bmpBody)).Append('\n');

// ---------------------------------------------------------------------------
// The direct loads: each body through the loader its extension's row holds,
// and the JPEG loader's throw over a body it never reads. These are the
// channels the module loads merge onto the scene's, so the two families of
// lines separate a routing defect from a decode defect.
// ---------------------------------------------------------------------------
lines.Append("load r32 ").Append(Oracle.Load(loaders[".r32"], r32Body)).Append('\n');
lines.Append("load ter ").Append(Oracle.Load(loaders[".ter"], terBody)).Append('\n');
lines.Append("load raw ").Append(Oracle.Load(loaders[".raw"], rawBody)).Append('\n');
lines.Append("load png ").Append(Oracle.Load(loaders[".png"], pngBody)).Append('\n');
lines.Append("load bmp ").Append(Oracle.Load(loaders[".bmp"], bmpBody)).Append('\n');
lines.Append("load jpg ").Append(Oracle.Load(loaders[".jpg"], pngBody)).Append('\n');

// ---------------------------------------------------------------------------
// The module load sweep: the thin overload over a fresh scene per extension,
// each scene's channel a fresh zeroed 256x256 TerrainChannel, so the recorded
// channel is what the merge leaves and the digest separates a load that
// routed nowhere from one that decoded to a different channel.
// ---------------------------------------------------------------------------
Dictionary<string, byte[]> bodiesByExtension = new()
{
    [".r32"] = r32Body,
    [".f32"] = r32Body,
    [".ter"] = terBody,
    [".raw"] = rawBody,
    [".jpg"] = pngBody,
    [".jpeg"] = pngBody,
    [".bmp"] = bmpBody,
    [".png"] = pngBody,
    [".gif"] = pngBody,
    [".tif"] = pngBody,
    [".tiff"] = pngBody,
    [".gsd"] = gsdLoader == "BMP" ? bmpBody : pngBody,
};
foreach (string ext in extensions)
{
    if (!bodiesByExtension.TryGetValue(ext, out byte[] body))
    {
        Console.Error.WriteLine($"the table registers {ext}, which this sweep has no body for");
        return 1;
    }
    Scene scene = NewScene("q733-load" + ext.Replace(".", "-"));
    scene.Heightmap = new TerrainChannel(256, 256);
    SceneHelpers.SetupSceneModules(scene, new TerrainModule());
    ITerrainModule terrain = scene.RequestModuleInterface<ITerrainModule>()
        ?? throw new InvalidOperationException("the scene registered no terrain module");
    lines.Append("module load ").Append(ext).Append(' ')
        .Append(Oracle.ModuleLoad(terrain, "terrain" + ext, body)).Append('\n');
    lines.Append("module channel after ").Append(ext).Append(" load ")
        .Append(Oracle.ChannelDigest(scene.Heightmap)).Append('\n');
    lines.Append("module cells after ").Append(ext).Append(" load ")
        .Append(Oracle.SampleCells(scene.Heightmap)).Append('\n');
}

// The names no key matches: an unknown extension, the same extension in upper
// case (the pin's match is case-sensitive) and a name with no extension at
// all. Each throws the TerrainException at 477 (logging 476) and leaves the channel
// untouched, which the channel and cells lines after each prove.
foreach ((string name, byte[] body) in new[]
         {
             ("terrain.xyz", pngBody), ("terrain.TER", terBody), ("terrain", terBody),
         })
{
    string tag = Path.GetExtension(name);
    if (tag == "")
    {
        tag = "terrain";
    }
    lines.Append("module load ").Append(tag).Append(' ')
        .Append(Oracle.ModuleLoad(tableTerrain, name, body)).Append('\n');
    lines.Append("module channel after ").Append(tag).Append(" load ")
        .Append(Oracle.ChannelDigest(table.Heightmap)).Append('\n');
    lines.Append("module cells after ").Append(tag).Append(" load ")
        .Append(Oracle.SampleCells(table.Heightmap)).Append('\n');
}

// ---------------------------------------------------------------------------
// The merge cases: the five-argument overload over a scene whose channel is
// filled to 21 m, each case on a fresh scene, the 16x16 BMP body under a
// displacement, a Z offset, a rotation about the body's centre and a rotation
// about the origin. The recorded parameters are what the port is driven with;
// the recorded channel is what `TerrainChannel.Merge` (221-292) leaves.
// ---------------------------------------------------------------------------
lines.Append("merge scene fill 21").Append('\n');
(string tag, Vector3 displacement, float radians, Vector2 rotationDisplacement)[] mergeCases =
{
    ("disp16x8", new Vector3(16, 8, 0), 0f, new Vector2(0, 0)),
    ("disp250x250", new Vector3(250, 250, 0), 0f, new Vector2(0, 0)),
    ("disp-neg", new Vector3(-8, -8, 0), 0f, new Vector2(0, 0)),
    ("disp3e9", new Vector3(3e9f, 0, 0), 0f, new Vector2(0, 0)),
    ("z10", new Vector3(0, 0, 10), 0f, new Vector2(0, 0)),
    ("rot90", new Vector3(0, 0, 0), (float)(Math.PI / 2), new Vector2(8, 8)),
    ("rot45", new Vector3(0, 0, 0), (float)(Math.PI / 4), new Vector2(0, 0)),
    ("rot90-z", new Vector3(0, 0, 5), (float)(Math.PI / 2), new Vector2(8, 8)),
    // The rotation centre is not exactly representable in float. The pin's two
    // offset terms are float subtractions (TerrainChannel.cs 250-255), so 0.1
    // rounds before the double products and sums widen it, while the (8, 8)
    // and (0, 0) centres subtract exactly; this case pins the single-precision
    // step the recorded rotations above cannot tell apart.
    ("rot90-tenth", new Vector3(0, 0, 0), (float)(Math.PI / 2), new Vector2(0.1f, 0.1f)),
    // A nonzero, non-integral X and Y displacement under the rotation. The pin
    // casts displacement.X and .Y to int (truncating: 2.5 -> 2, -1.25 -> -1,
    // not the floor) and adds the rotated offset with an unchecked +=, while
    // every rotation case above carries a zero X and Y displacement, so the
    // rotation branch's composition - the cast and the wrapping add, against
    // a port that cast the sum or dropped the displacement - is pinned only
    // here.
    ("rot90-disp", new Vector3(2.5f, -1.25f, 0), (float)(Math.PI / 2), new Vector2(8, 8)),
};
bool mergeSceneRecorded = false;
foreach ((string caseTag, Vector3 displacement, float radians, Vector2 rotationDisplacement) in mergeCases)
{
    Scene scene = NewScene("q733-merge-" + caseTag);
    scene.Heightmap = Oracle.Filled(256, 256, 21f);
    SceneHelpers.SetupSceneModules(scene, new TerrainModule());
    ITerrainModule terrain = scene.RequestModuleInterface<ITerrainModule>()
        ?? throw new InvalidOperationException("the scene registered no terrain module");
    if (!mergeSceneRecorded)
    {
        lines.Append("merge scene channel before ").Append(Oracle.ChannelDigest(scene.Heightmap)).Append('\n');
        lines.Append("merge scene max-height ").Append(scene.Heightmap.MaxHeight()).Append('\n');
        mergeSceneRecorded = true;
    }
    lines.Append("merge case ").Append(caseTag)
        .Append(" disp ").Append(Oracle.Invariant(displacement.X)).Append(' ')
        .Append(Oracle.Invariant(displacement.Y)).Append(' ')
        .Append(Oracle.Invariant(displacement.Z))
        .Append(" rot ").Append(Oracle.Invariant(radians))
        .Append(" rotdisp ").Append(Oracle.Invariant(rotationDisplacement.X)).Append(' ')
        .Append(Oracle.Invariant(rotationDisplacement.Y)).Append('\n');
    using var stream = new MemoryStream(bmpBody, writable: false);
    string verdict;
    try
    {
        terrain.LoadFromStream("terrain.bmp", displacement, radians, rotationDisplacement, stream);
        verdict = "loaded";
    }
    catch (Exception error)
    {
        verdict = Oracle.Describe(error);
    }
    lines.Append("module load ").Append(caseTag).Append(' ').Append(verdict).Append('\n');
    lines.Append("module channel after ").Append(caseTag).Append(" load ")
        .Append(Oracle.ChannelDigest(scene.Heightmap)).Append('\n');
    lines.Append("module cells after ").Append(caseTag).Append(" load ")
        .Append(Oracle.SampleCells(scene.Heightmap)).Append('\n');
}

// ---------------------------------------------------------------------------
// The save gate: four scenes whose channel maxima sit either side of both
// SupportedHeight values. `low` (MaxHeight 252) opens both gates and every
// registered saver runs; `255` (MaxHeight 256) closes the 256 gate strictly
// (256 > 256 is false) and opens the 4096 one; `4095` (MaxHeight 4096) closes
// both (4096 > 4096 is false); `3e9` (MaxHeight (int)3e9 + 1, which is
// int.MinValue + 1 because the cast overflows) opens every gate again and
// reaches the savers the tall map refuses (Terragen's base does not fit an
// Int16). Every scene sweeps every registered key.
// ---------------------------------------------------------------------------
(string gateTag, TerrainChannel map)[] gateScenes =
{
    ("low", lowMap),
    ("255", Oracle.Filled(256, 256, 255f)),
    ("4095", Oracle.Filled(256, 256, 4095f)),
    ("3e9", Oracle.Filled(256, 256, 3e9f)),
};
foreach ((string gateTag, TerrainChannel map) in gateScenes)
{
    Scene scene = NewScene("q733-save-" + gateTag);
    scene.Heightmap = map;
    SceneHelpers.SetupSceneModules(scene, new TerrainModule());
    ITerrainModule terrain = scene.RequestModuleInterface<ITerrainModule>()
        ?? throw new InvalidOperationException("the scene registered no terrain module");
    lines.Append("save scene ").Append(gateTag).Append(" max-height ")
        .Append(scene.Heightmap.MaxHeight()).Append('\n');
    lines.Append("save scene ").Append(gateTag).Append(" channel ")
        .Append(Oracle.ChannelDigest(scene.Heightmap)).Append('\n');
    foreach (string ext in extensions)
    {
        Oracle.Outcome outcome = Oracle.ModuleSave(terrain, "terrain" + ext);
        lines.Append("module save ").Append(gateTag).Append(' ').Append(ext).Append(' ')
            .Append(outcome.Described()).Append('\n');
    }
}

// ---------------------------------------------------------------------------
// Assemble.
// ---------------------------------------------------------------------------
byte[] encoded = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(lines.ToString());
string digest = Convert.ToHexString(SHA256.HashData(encoded)).ToLowerInvariant();
Directory.CreateDirectory(directory);
string casesPath = Path.Combine(directory, "cases.txt");
string digestPath = Path.Combine(directory, "digest.txt");
(string name, byte[] bytes)[] derived =
{
    ("body.r32", r32Body),
    ("body.ter", terBody),
    ("body.raw", rawBody),
    ("body.png", pngBody),
};

if (action == "verify")
{
    foreach (string missing in new[] { casesPath, digestPath })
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
        Console.Error.WriteLine($"terrain-formats fixture differs: {digest}");
        return 1;
    }
    foreach ((string name, byte[] bytes) in derived)
    {
        string path = Path.Combine(directory, name);
        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"{name} is missing");
            return 1;
        }
        byte[] storedBody = File.ReadAllBytes(path);
        if (!storedBody.AsSpan().SequenceEqual(bytes))
        {
            Console.Error.WriteLine(
                $"{name} differs: {Oracle.Sha(bytes)} against {storedBody.Length} stored bytes");
            return 1;
        }
    }
}
else
{
    File.WriteAllBytes(casesPath, encoded);
    File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
    foreach ((string name, byte[] bytes) in derived)
    {
        File.WriteAllBytes(Path.Combine(directory, name), bytes);
    }
}

Console.Out.Write(lines.ToString());
return 0;

/// <summary>
/// The measurements and the helpers they run over.
/// </summary>
static class Oracle
{
    /// One operation's answer: bytes it wrote, or the exception it threw, or
    /// the string a void call left.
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

    public static string[] Invariant(float[] values) =>
        values.Select(value => value.ToString("R", CultureInfo.InvariantCulture)).ToArray();

    public static string Invariant(float value) => value.ToString("R", CultureInfo.InvariantCulture);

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

    /// The twelve cells every recorded channel reads: inside the 16x16 BMP
    /// overlay, on its boundary, in the preserved field around it and at the
    /// scene's far corner, so a merge that wrote one cell too few or one too
    /// many, or clipped at the wrong edge, moves a recorded cell.
    public static string SampleCells(ITerrainChannel channel)
    {
        int[] xs = { 0, 3, 7, 15, 15, 16, 0, 16, 21, 128, 255, 255 };
        int[] ys = { 0, 12, 3, 0, 15, 0, 16, 16, 7, 64, 0, 255 };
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

    /// `loader.SaveStream` over a channel: the bytes it wrote, or what it
    /// threw.
    public static Outcome Save(ITerrainLoader loader, ITerrainChannel channel)
    {
        using var stream = new KeepStream();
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

    /// `loader.LoadStream` over a body: the channel it answered, or what it
    /// threw.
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

    /// `TerrainModule.LoadFromStream` (440-448) over a body under a file name.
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

    /// `TerrainModule.SaveToStream` (562-580) over the scene's own channel.
    /// A call that wrote no bytes and threw nothing is the gate at 568
    /// selecting no loader; no registered saver can write zero bytes without
    /// throwing, so the two cases do not overlap.
    public static Outcome ModuleSave(ITerrainModule terrain, string filename)
    {
        using var stream = new KeepStream();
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
            ? new Outcome { Note = "gate wrote nothing" }
            : new Outcome { Bytes = written };
    }

    /// A channel every cell of which is `value`.
    public static TerrainChannel Filled(int width, int height, float value)
    {
        var channel = new TerrainChannel(width, height);
        for (int x = 0; x < width; x++)
            for (int y = 0; y < height; y++)
                channel[x, y] = value;
        return channel;
    }

    /// A channel tiling `values` over its cells at (x + 2y) mod values.Length.
    public static TerrainChannel Map(int width, int height, float[] values)
    {
        var channel = new TerrainChannel(width, height);
        for (int x = 0; x < width; x++)
            for (int y = 0; y < height; y++)
                channel[x, y] = values[(x + 2 * y) % values.Length];
        return channel;
    }

    public static string Describe(Exception error) =>
        FormattableString.Invariant($"{error.GetType().Name}: {error.Message}");

    /// A `MemoryStream` whose `Dispose` does nothing, because the pin's
    /// `BinaryWriter` disposes the stream it was given and the bytes are read
    /// after the call returns.
    public sealed class KeepStream : MemoryStream
    {
        protected override void Dispose(bool disposing)
        {
        }
    }
}