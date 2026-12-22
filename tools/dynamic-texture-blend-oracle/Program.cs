// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.Scripting.DynamicTexture;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.DynamicTextureBlendOracle;

/// <summary>
/// What the pinned <c>DynamicTextureModule</c> does when a request blends onto
/// the texture a face already carries, recorded for <c>crates/ferroan-scene</c>
/// and <c>crates/ferroan-modules</c> (Q606, P5.60b).
///
/// <para>
/// The recording is the pin's own code at the revision in
/// <c>docs/REFERENCES.md</c>: the blend arms of <c>DataReceived</c> (489-521),
/// the expiry arm (538-546), <c>BlendTextures</c> (551-612),
/// <c>MergeBitMaps</c> (614-644) and <c>SetAlpha</c> (646-667), reached
/// through the module's public <c>AddDynamicTextureData</c> (224-307) with the
/// recording's own test render plugin as the content type's plugin — the same
/// registration <c>VectorRenderModule</c> makes at RegionLoaded (258-267), and
/// the same synchronous <c>ReturnData</c> call the vector plugin makes at 152.
/// The scene is <c>SceneHelpers.SetupScene</c> over the pin's own test harness
/// with its <c>TestsAssetCache</c>, so the old-asset lookup (507, 540) runs
/// through the <c>LocalAssetServicesConnector</c>'s cache-first,
/// service-second order the real region wires; every call the module makes to
/// the cache is answered from the cache the recording seeded.
/// </para>
///
/// <para>
/// The fronts are the committed source images beside this fixture — two small
/// differently coloured 8x8 PNGs and a 4x4 one — plus the committed pin
/// codestream (the JPEG 2000 the pin's own encoder wrote, which the pin's
/// SkiaSharp carries no codec for: TB390) and the committed text body Q602's
/// format measurement recorded as refused. The inputs are the bytes both sides
/// read: the recording names each file's SHA-256 and the Ferroan replay reads
/// the same files.
/// </para>
///
/// <para>
/// <strong>What is masked, and why.</strong> A generated asset's id
/// (<c>UUID.Random()</c>, 525) and name suffix
/// (<c>Util.RandomClass.Next(1, 10000)</c>, 525) are random per run: the ids
/// become the fixed tokens named under <c>mask</c> in the order they were born,
/// and the name becomes <c>DynamicImage{SUFFIX}</c> after the C# proves the
/// observed suffix is inside the pin's range. Everything else — the description,
/// the type, the flags, the temporary bit, the creator, the stored entry, the
/// face list, the cache and service probes and, for every JPEG the blend
/// produced, the encoded bytes themselves — is deterministic for a given
/// request and is recorded raw, so <c>verify</c> compares the whole file byte
/// for byte. The JPEG bytes are the pixel comparison's input, not a pin fact
/// to match: section 5 item 1 of <c>plans/PHASE5-REGION-FEATURES.md</c> gates
/// the two assets decoded, at a mean absolute error of at most 3 per channel.
/// </para>
///
/// <para>
/// The revision is bound to the sources instead of passed through:
/// <see cref="ReferenceMismatch"/> requires the <c>--revision</c> argument, the
/// pin <c>docs/REFERENCES.md</c> records and the <c>HEAD</c> of the checkout
/// <c>FerroanRef</c> names — the root baked into this assembly at build time —
/// to be one and the same revision, and the root to be absolute. The culture
/// is forced to the invariant one at the top of <see cref="Main"/>, as in
/// tools/dynamic-texture-oracle, so the recording is the same on every host.
/// </para>
/// </summary>
static class Program
{
    const string Fixture = "record.json";

    /// <summary>The content type the recording's test plugin answers.</summary>
    const string ContentType = "test-image";

    /// <summary>The recorded part's name and owner, as the asset's creator names it (526).</summary>
    const string PartName = "BlendFace";

    // The fixed ids of the recording. The version nibble and the variant
    // nibbles follow the RFC 4122 shape the random ids carry, so nothing in
    // a recording reads as a shape fact about a fixed id.
    static readonly UUID Owner = UUID.Parse("11111111-2222-4333-8444-555555555555");
    static readonly UUID PartUuid = UUID.Parse("66666666-7777-4888-9999-aaaaaaaaaaaa");
    /// <summary>An entry id no case caches and no service holds: the face points at nothing.</summary>
    static readonly UUID EntryDefault = UUID.Parse("0c0c0c0c-0d0d-4e0e-8f0f-101010101010");
    /// <summary>A second entry id, for the faces a case seeds by hand.</summary>
    static readonly UUID EntryFace = UUID.Parse("23232323-3434-4545-a6a7-a8a9aaaaaaa1");
    /// <summary>The fixed id of the hand-cached JPEG 2000 asset the back-decode cases seed.</summary>
    static readonly UUID J2kBack = UUID.Parse("5c5c5c5c-5d5d-4e4e-8f8f-909090909090");
    /// <summary>The fixed id of the hand-cached corrupt-PNG asset the back case seeds.</summary>
    static readonly UUID CorruptBack = UUID.Parse("6d6d6d6d-6e6e-4f4f-8a8b-9c9d0e0f1011");
    /// <summary>
    /// The tokens the random dynamic texture ids become in the recording, in
    /// the order the ids are born. Three cover the most a case generates: a
    /// seed asset, a second seed asset and the case's own.
    /// </summary>
    static readonly UUID[] Tokens =
    {
        UUID.Parse("00000000-0000-4000-8000-000000000001"),
        UUID.Parse("00000000-0000-4000-8000-000000000002"),
        UUID.Parse("00000000-0000-4000-8000-000000000003"),
    };

    static int Main(string[] args)
    {
        // The recording is defined at the invariant culture, as
        // tools/dynamic-texture-oracle forces: the description format and the
        // name are ASCII, and the forcing keeps a host locale out of the
        // fixture.
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: DynamicTextureBlendOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("dynamic-texture-blend: " + mismatch);
            return 2;
        }

        // The argument is resolved once, before the working directory moves:
        // SceneHelpers loads the simulator service assemblies relative to the
        // working directory (as tools/dynamic-texture-reuse-oracle notes), and
        // every input path below is derived from this absolute one.
        string directory = Path.GetFullPath(args[1]);

        string path = Path.Combine(directory, Fixture);
        Dictionary<string, object> fixture;
        try
        {
            fixture = Build(args[3], directory);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("dynamic-texture-blend: " + error);
            return 1;
        }
        string json = JsonSerializer.Serialize(fixture, new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"dynamic-texture-blend: missing fixture {path}");
                return 1;
            }
            if (File.ReadAllText(path).ReplaceLineEndings("\n") != json)
            {
                Console.Error.WriteLine("dynamic-texture-blend: fixture differs from the pinned observation");
                return 1;
            }
        }

        Console.WriteLine(
            $"dynamic-texture-blend: {((List<object>)fixture["cases"]).Count} cases {args[0]} passed");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is.
    /// </summary>
    static string ReferenceMismatch(string revision)
    {
        string root = typeof(Program).Assembly
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        if (string.IsNullOrEmpty(root))
        {
            return "the assembly carries no FerroanRef metadata; build it from the project, not a copied output";
        }
        if (!Path.IsPathFullyQualified(root))
        {
            return $"the reference root {root} is not an absolute path";
        }
        string pin;
        try
        {
            pin = ReferencePins.Revision("OpenSim-Tranquillity");
        }
        catch (Exception error)
        {
            return error.Message;
        }
        if (revision != pin)
        {
            return $"--revision {revision} is not the pin docs/REFERENCES.md records for OpenSim-Tranquillity, {pin}";
        }
        string checkout = Path.Combine(root, "OpenSim-Tranquillity");
        if (!Directory.Exists(checkout))
        {
            return $"the reference root names no OpenSim-Tranquillity checkout at {checkout}";
        }
        string head = Git(checkout, "rev-parse", "HEAD");
        if (head == null)
        {
            return $"could not read the revision of {checkout}";
        }
        return head == pin
            ? null
            : $"{checkout} is at {head}, so the sources compiled are not the pin {pin} this fixture would be labelled with";
    }

    static string Git(string directory, params string[] arguments)
    {
        try
        {
            var start = new ProcessStartInfo("git", arguments)
            {
                WorkingDirectory = directory,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            using var process = Process.Start(start);
            if (process == null)
            {
                return null;
            }
            string output = process.StandardOutput.ReadToEnd();
            process.WaitForExit();
            return process.ExitCode == 0 ? output.Trim() : null;
        }
        catch (Exception)
        {
            return null;
        }
    }

    // ------------------------------------------------------------- the inputs

    /// <summary>
    /// One committed input file: the bytes both sides read, and the path the
    /// recording names. The recorded path is the fixture-relative one — never
    /// the absolute path the run resolved, which would put a host path in a
    /// tracked file.
    /// </summary>
    sealed record Input(string Relative, byte[] Bytes)
    {
        public string Sha256 => Sha256Hex(Bytes);

        public Dictionary<string, object> Fact() => new()
        {
            ["path"] = Relative,
            ["sha256"] = Sha256,
            ["size_bytes"] = Bytes.Length,
        };
    }

    static Dictionary<string, Input> LoadInputs(string directory)
    {
        // SceneHelpers moves the working directory only in the Q604 oracle;
        // this one resolves everything against `directory` before the build,
        // so the reads below are relative to the fixture folder and the two
        // sibling folders the committed inputs live in.
        string Read(string relative)
        {
            string full = Path.GetFullPath(Path.Combine(directory, relative));
            if (!File.Exists(full))
            {
                throw new InvalidOperationException(
                    $"the committed input {full} is missing; the recording names the files both sides use");
            }
            return full;
        }

        // The sibling folders the two committed inputs live in, spelled the
        // way every path in this repository is spelled: the run is on Linux
        // and the recorded path is the one both sides resolve.
        const string J2k = "../vector-render/codestream/pin-256.j2k";
        const string Text = "../vector-render/formats/text.bin";
        const string CorruptPng = "../vector-render/formats/corrupt-png.bin";
        const string Wbmp = "../vector-render/formats/wbmp.bin";
        var inputs = new Dictionary<string, Input>
        {
            ["red"] = new("red-8.png", File.ReadAllBytes(Read("red-8.png"))),
            ["blue"] = new("blue-8.png", File.ReadAllBytes(Read("blue-8.png"))),
            ["green"] = new("green-8.png", File.ReadAllBytes(Read("green-8.png"))),
            ["blue-small"] = new("blue-4.png", File.ReadAllBytes(Read("blue-4.png"))),
            // The pin's own codestream, committed by Q603 beside the encoder
            // test that gates it: the JPEG 2000 body TB390's throw rests on.
            ["j2k"] = new(J2k, File.ReadAllBytes(Read(J2k))),
            // The body Q602's format measurement recorded as refused by the
            // decode: the throw the blend's own decode answers for it, which
            // the undecodable-front-throws case records.
            ["text"] = new(Text, File.ReadAllBytes(Read(Text))),
            // Q602's corrupt PNG: a valid signature and IHDR over an IDAT the
            // deflate stream refuses. The pin's codec set carries a PNG codec
            // for the family, and the decode still refused the body — the
            // recording names the throw for it (corrupt-png-front), the same
            // codec-null shape TB390 carries for the codestream.
            ["corrupt-png"] = new(CorruptPng, File.ReadAllBytes(Read(CorruptPng))),
            // The hand-built WBMP Q602 measured: five bytes under a valid
            // type-0 header. The recording names the throw for it
            // (wbmp-front): this port's decoder set carries no WBMP decoder,
            // and the pin's decode refused the body as well.
            ["wbmp"] = new(Wbmp, File.ReadAllBytes(Read(Wbmp))),
        };
        // The throw cases rest on the codestream's markers: a fixture swap
        // that changed the family would change the case's meaning silently.
        byte[] j2k = inputs["j2k"].Bytes;
        if (j2k.Length < 4 || j2k[0] != 0xff || j2k[1] != 0x4f || j2k[2] != 0xff || j2k[3] != 0x51)
        {
            throw new InvalidOperationException("the committed codestream does not open at the raw markers");
        }
        return inputs;
    }

    static Dictionary<string, object> InputFacts(Dictionary<string, Input> inputs)
    {
        var facts = new Dictionary<string, object>();
        foreach (var (key, input) in inputs)
        {
            facts[key] = input.Fact();
        }
        return facts;
    }

    // ------------------------------------------------------------- the fixture

    /// <summary>One generate call a case runs before its own.</summary>
    sealed record Seed(string Image, bool Blend, int Alpha, int Disp, int Face);

    /// <summary>The call the case records.</summary>
    sealed record Call(string Image, bool Blend, int Alpha, int Disp, int Face);

    /// <summary>One case: the entry it starts from, the assets it seeds, the calls it runs.</summary>
    sealed record CaseSpec(
        string Name,
        UUID InitialDefault,
        (int Face, UUID Id)[] InitialFaces,
        (UUID Id, string Image, bool Temporary)[] CacheSeeds,
        Seed[] Seeds,
        Call Call);

    static Dictionary<string, object> Build(string revision, string directory)
    {
        // SceneHelpers loads the simulator service assemblies relative to the
        // working directory (as tools/maptile-oracle notes). From this line on
        // the working directory is the assembly's own folder, so everything
        // read below it has to be absolute: `Main` resolved `directory` before
        // the call.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        var inputs = LoadInputs(directory);

        // One TestsAssetCache for the whole run and one scene per case, as
        // tools/dynamic-texture-reuse-oracle carries: the services start once,
        // the cases are spaced a region apart on the grid (RegisterRegionWithGrid
        // refuses two live regions at one location, Scene.cs 2416-2426), and
        // every asset id stays random and collision-free, so no case's cache
        // entries leak into another's record.
        var cache = new TestsAssetCache();
        var helpers = new SceneHelpers(cache);

        var cases = new List<object>();
        var specs = CaseSpecs();
        for (int index = 0; index < specs.Count; index++)
        {
            cases.Add(RunCase(helpers, cache, inputs, specs[index], index));
        }

        return new Dictionary<string, object>
        {
            ["pin"] = revision,
            ["sources"] = new List<string>
            {
                "Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs",
                "Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Asset/LocalAssetServiceConnector.cs",
                "Source/OpenSim.Region.Framework/Interfaces/IDynamicTextureManager.cs",
                "Tests/OpenSim.Tests.Common/TestsAssetCache.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs",
            },
            ["culture"] = "invariant",
            ["content_type"] = ContentType,
            ["part"] = new Dictionary<string, object>
            {
                ["uuid"] = PartUuid.ToString(),
                ["name"] = PartName,
                ["owner"] = Owner.ToString(),
            },
            ["inputs"] = InputFacts(inputs),
            ["mask"] = new Dictionary<string, object>
            {
                ["tokens"] = Tokens.Select(token => token.ToString()).ToList(),
                ["note"] = "the tokens replace the random dynamic texture ids (UUID.Random(), 525) in the order they were born — each generate call's asset, then the case call's; the name carries the constant suffix token DynamicImage{SUFFIX}, the C# asserting the observed suffix is inside the pin's Next(1, 10000) range; the fixed entry and cache-seed ids are recorded raw",
            },
            ["cases"] = cases,
        };
    }

    /// <summary>
    /// The twenty-one cases, in the order the recording runs them. Each names
    /// the entry it starts from (a fixed default and, where a face carries an
    /// id of its own, the faces), the assets it seeds into the cache by hand
    /// under a fixed id, the generate calls it runs first and the call it
    /// records. The hand-seeded cases are the ones whose face state a
    /// generate call cannot build: a face equal to the default vanishes on
    /// the wire, and the JPEG 2000 back has no generate call that stores it.
    /// </summary>
    static List<CaseSpec> CaseSpecs() => new()
    {
        // The row's core: blue blended over the red a previous call left on
        // the default face, at half alpha — the mixed pixels are the evidence.
        new("blend-mix-all-sides", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("blue", true, 128, 3, -1)),
        // The same at full alpha: the front covers, the back is underneath.
        new("blend-mix-alpha-255", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("blue", true, 255, 3, -1)),
        // The same at zero: MergeBitMaps draws nothing and the back stands.
        new("blend-mix-alpha-0", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("blue", true, 0, 3, -1)),
        // Blend off with an alpha below 255: the 513-514 arm blends against a
        // null back — the old asset on the face is not consulted, and the
        // expiry arm still runs on it.
        new("front-alpha-blend-off", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("blue", false, 128, 3, -1)),
        // Blend off at 255: no decode at all, the front bytes stand as they
        // are (the raw copy at 517-521).
        new("front-alpha-255-raw-copy", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("blue", false, 255, 3, -1)),
        // Blend on with no asset under the face: the 509-510 guard skips the
        // blend, and the expiry's 540 lookup finds nothing to expire.
        new("blend-no-old-asset", EntryDefault, NoFaces(), NoCacheSeeds(), NoSeeds(),
            new Call("blue", true, 128, 3, -1)),
        // A face equal to the default's id: the wire cannot tell it from an
        // absent face, and the recording's initial entry shows it gone — but
        // GetFace still answers the face object for the index below
        // MAX_FACES, and its TextureID reads through to the default's id, so
        // the blend finds the cache-seeded asset and the face takes the
        // mixed id.
        new("face-equal-to-default-reads-through", EntryFace, new[] { (0, EntryFace) },
            new[] { (EntryFace, "red", true) }, NoSeeds(),
            new Call("blue", true, 128, 3, 0)),
        // A face that does not exist: GetFace answers the face object for any
        // index below MAX_FACES, its TextureID reads through to the default's
        // id, the blend finds the cache-seeded asset, and UpdatePart's
        // CreateFace writes the face from that same id — which the expiry arm
        // then expires.
        new("absent-face-reads-through-default", EntryFace, NoFaces(),
            new[] { (EntryFace, "red", true) }, NoSeeds(),
            new Call("blue", true, 128, 3, 5)),
        // A face past MAX_FACES: in UpdatePart the cast's throw lands in the
        // catch at 449-452 and the default takes the id; the blend arm's own
        // GetFace (498) threw into the catch at 500-503, curFace stayed null,
        // and the front copies raw.
        new("face-past-max", EntryFace, NoFaces(),
            new[] { (EntryFace, "red", true) }, NoSeeds(),
            new Call("blue", true, 128, 3, 45)),
        // The 418-419 no-face arm beside a blend: the raw copy stands, no face
        // is written and the expiry's IsNotZero test fails on the zero, so
        // the temporary asset under the default is still retrievable.
        new("no-face", EntryFace, NoFaces(),
            new[] { (EntryFace, "red", true) }, NoSeeds(),
            new Call("blue", true, 128, 3, -9999)),
        // TB390's throw, recorded on a controlled state: the pin's codestream
        // as the front, an asset under the face, and the exception out of
        // SKBitmap.Decode at 554 — nothing stored, no face written, no expiry.
        new("j2k-front-throws", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("j2k", true, 128, 3, -1)),
        // The refusal shape outside the codestream family: Q602's text body as
        // the front. The pin's `SKBitmap.Decode` threw the same
        // codec-null exception for it as for the codestream — the 555-556 null
        // this case first expected is unreachable on this native asset — so
        // nothing stored, no face written, no expiry.
        new("undecodable-front-throws", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("text", true, 128, 3, -1)),
        // The throw on the back's side: the front decodes, the old asset's
        // JPEG 2000 data does not, and 582's decode throws out of
        // BlendTextures before any store runs.
        new("j2k-back-throws", J2kBack, NoFaces(),
            new[] { (J2kBack, "j2k", true) }, NoSeeds(),
            new Call("blue", true, 128, 3, -1)),
        // The order the two decodes run in: the front's decode at 554 runs
        // first, and a refused front throws before the back is ever read. The
        // back beside it is the codestream, so the recording names the throw
        // on both readings of the order; the case that separates the sides is
        // j2k-back-throws, where the front decodes and only the back refuses.
        new("undecodable-front-before-j2k-back", J2kBack, NoFaces(),
            new[] { (J2kBack, "j2k", true) }, NoSeeds(),
            new Call("text", true, 128, 3, -1)),
        // MergeBitMaps takes the back's size: a 4x4 front over an 8x8 back
        // joins at 8x8, the front clipped into the top-left corner.
        new("size-mismatch-joint-is-back", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("blue-small", true, 128, 3, -1)),
        // The row's expiry sentence, second half: an old asset the generate
        // call stored without DISP_TEMP is permanent, and the expiry arm
        // leaves it retrievable.
        new("persistent-old-asset-survives", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 0, -1) },
            new Call("blue", true, 128, 3, -1)),
        // The row's changed-face-beside-a-neighbour: face 0 blends over its
        // own red asset while face 1 keeps its green one and the default
        // keeps the id nothing cached.
        new("neighbour-face-untouched", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, 0), new Seed("green", false, 255, 0, 1) },
            new Call("blue", true, 128, 3, 0)),
        // The failure shape the refused-codec cases leave open: a valid PNG
        // signature and IHDR over an IDAT the deflate stream refuses. The
        // pin's codec set carries a PNG codec for the family, and the decode
        // still threw — the 555-556 null is unreachable on this native asset
        // for a refused body, the throw stands, and the expiry does not run.
        new("corrupt-png-front", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("corrupt-png", true, 128, 3, -1)),
        // The same failure on the back's side (582): the front decodes, the
        // old asset's corrupt PNG does not, and the decode throws out of
        // BlendTextures before any store runs — the recording names it.
        new("corrupt-png-back", CorruptBack, NoFaces(),
            new[] { (CorruptBack, "corrupt-png", true) }, NoSeeds(),
            new Call("blue", true, 128, 3, -1)),
        // TB390's claim that the non-blend alpha arm (513-514) runs the same
        // front decode: blend off, alpha under 255, and the undecodable front —
        // the recording names the throw, with nothing stored and the seed
        // surviving beside it.
        new("undecodable-front-blend-off", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("text", false, 128, 3, -1)),
        // The hand-built WBMP: SkiaSharp compiles a WBMP codec in, and this
        // port's decoder set has none. The recording names the throw for it —
        // the pin's decode refused the body too, so both sides refuse it and
        // the refusal shapes agree.
        new("wbmp-front", EntryDefault, NoFaces(), NoCacheSeeds(),
            new[] { new Seed("red", false, 255, 3, -1) },
            new Call("wbmp", true, 128, 3, -1)),
    };

    static (int Face, UUID Id)[] NoFaces() => Array.Empty<(int Face, UUID Id)>();

    static (UUID Id, string Image, bool Temporary)[] NoCacheSeeds() =>
        Array.Empty<(UUID Id, string Image, bool Temporary)>();

    static Seed[] NoSeeds() => Array.Empty<Seed>();

    /// <summary>
    /// One case over its own scene: the entry and the cache seeded, the
    /// generate calls run, the call recorded, the probes taken last.
    /// </summary>
    static Dictionary<string, object> RunCase(
        SceneHelpers helpers,
        TestsAssetCache cache,
        Dictionary<string, Input> inputs,
        CaseSpec spec,
        int index)
    {
        // The manager wired the way the region's loader wires it, with the
        // recording's test plugin registered under the case's content type —
        // the registration VectorRenderModule makes at RegionLoaded
        // (VectorRenderModule.cs 258-267) through the module's public
        // RegisterRender (93-99).
        var config = new IniConfigSource();
        config.AddConfig("Textures");
        config.Configs["Textures"].Set("ReuseDynamicTextures", "false");
        var scene = helpers.SetupScene(
            $"dynatex-blend-{spec.Name}", UUID.Random(), 1000u + 512u * (uint)(index + 1), 1000, config);
        var manager = new DynamicTextureModule();
        manager.Initialise(config);
        manager.AddRegion(scene);
        manager.RegionLoaded(scene);
        var plugin = new TestImagePlugin(manager, inputs);
        manager.RegisterRender(ContentType, plugin);

        var part = new SceneObjectPart(Owner, FreshShape(spec), Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PartName,
            UUID = PartUuid,
        };
        // The entry the case starts from, captured before any call runs: the
        // fixed ids FreshShape wrote and nothing else, so the field carries no
        // random id to mask — and for the face equal to the default's id it
        // records the wire's own answer, that a face carrying no attribute of
        // its own is not on the entry at all. The seeds' and the call's own
        // writes ride `entry_hex_after` and `part_after`, each masked.
        string initial_entry = Hex(part.Shape.TextureEntry);
        var group = new SceneObjectGroup(part);
        scene.AddNewSceneObject(group, false);

        // The empty-data chat arm (477-484) is the only SimChat this module
        // writes, and no case can reach it: every front is over a byte and
        // the part is resolved before the call. The guard fails the run if a
        // pin change ever writes one beside a case.
        var chats = new List<OSChatMessage>();
        scene.EventManager.OnChatFromWorld += (_, chat) => chats.Add(chat);

        // The hand-cached assets: what a generate call's iac.Cache (534) would
        // have stored, placed directly so the case controls the id and the
        // data. The connector's cache-first lookup (LocalAssetServiceConnector
        // Get) answers them exactly as it answers a generated asset.
        // The placement answers as it runs: the record's `present` field
        // describes the case's starting state, and the post-case state is the
        // probe's to carry — reading it at record construction time would fold
        // the expiry outcome into the starting-state field, and the cases
        // whose expiry runs would read as never placed.
        var cacheSeedsPresent = new List<bool>();
        foreach (var (id, image, temporary) in spec.CacheSeeds)
        {
            var seed = new AssetBase(id, "BlendSeed", (sbyte)AssetType.Texture, Owner.ToString())
            {
                Data = inputs[image].Bytes,
                Local = true,
                Temporary = temporary,
            };
            cache.Cache(seed);
            cacheSeedsPresent.Add(cache.GetCached(id.ToString()) != null);
        }

        var masks = new List<(UUID Id, UUID Token)>();
        var seeds = new List<object>();
        var seedReturns = new List<UUID>();
        foreach (var seed in spec.Seeds)
        {
            UUID returned = manager.AddDynamicTextureData(
                scene.RegionInfo.RegionID, PartUuid, ContentType, seed.Image, "",
                seed.Blend, seed.Disp, (byte)seed.Alpha, seed.Face);
            seedReturns.Add(returned);
            if (returned != UUID.Zero)
            {
                masks.Add((returned, Tokens[masks.Count]));
            }
            seeds.Add(SeedRecord(cache, scene, returned, seed, masks));
        }

        UUID caseReturned;
        string threw = null;
        try
        {
            caseReturned = manager.AddDynamicTextureData(
                scene.RegionInfo.RegionID, PartUuid, ContentType, spec.Call.Image, "",
                spec.Call.Blend, spec.Call.Disp, (byte)spec.Call.Alpha, spec.Call.Face);
        }
        catch (Exception error)
        {
            // TB390: the pin's BlendTextures decodes a JPEG 2000 body with
            // SKBitmap.Decode and this SkiaSharp carries no codec for it, so
            // the exception leaves DataReceived, ReturnData, AsyncConvertData
            // and AddDynamicTextureData to the caller: nothing is stored and
            // the face is untouched.
            threw = $"{error.GetType().FullName}: {error.Message}";
            caseReturned = UUID.Zero;
        }
        if (caseReturned != UUID.Zero)
        {
            masks.Add((caseReturned, Tokens[masks.Count]));
        }
        if (chats.Count > 0)
        {
            throw new InvalidOperationException(
                $"case {spec.Name}: the pin wrote {chats.Count} chat message(s); this row's cases write none");
        }

        var record = new Dictionary<string, object>
        {
            ["name"] = spec.Name,
            ["initial_entry_hex"] = initial_entry,
            ["cache_seeds"] = spec.CacheSeeds
                .Select((seed, i) => new Dictionary<string, object>
                {
                    ["id"] = seed.Id.ToString(),
                    ["image"] = seed.Image,
                    ["temporary"] = seed.Temporary,
                    ["present"] = cacheSeedsPresent[i],
                })
                .ToList(),
            ["seeds"] = seeds,
            ["call"] = new Dictionary<string, object>
            {
                ["image"] = spec.Call.Image,
                ["blend"] = spec.Call.Blend,
                ["alpha"] = spec.Call.Alpha,
                ["disp"] = spec.Call.Disp,
                ["face"] = spec.Call.Face,
            },
        };

        var answer = new Dictionary<string, object>
        {
            ["kind"] = threw != null ? "threw" : caseReturned == UUID.Zero ? "zero" : "id",
        };
        if (threw != null)
        {
            answer["exception"] = threw;
        }
        else if (caseReturned != UUID.Zero)
        {
            answer["returned_id_shape"] = IdShape(caseReturned);
        }
        record["answer"] = answer;

        record["asset"] = caseReturned == UUID.Zero
            ? new Dictionary<string, object> { ["cached"] = false }
            : AssetRecord(cache.GetCached(caseReturned.ToString()));

        var entry = part.Shape.Textures;
        var faces = new List<object>();
        for (int faceIndex = 0; faceIndex < 45; faceIndex++)
        {
            var face = entry.FaceTextures[faceIndex];
            if (face == null)
            {
                continue;
            }
            faces.Add(new Dictionary<string, object>
            {
                ["index"] = faceIndex,
                ["id"] = MaskedId(face.TextureID, masks),
            });
        }
        record["part_after"] = new Dictionary<string, object>
        {
            ["entry_hex"] = MaskedHex(part.Shape.TextureEntry, masks),
            ["default_id"] = MaskedId(entry.DefaultTexture.TextureID, masks),
            ["faces"] = faces,
        };

        // The probes run last: the service lookup (507, 540's path) caches
        // what it finds and refuses nothing, so a probe taken before the
        // state above was read could change what the next probe answers.
        var probes = new Dictionary<string, object>
        {
            ["initial-default"] = Probe(scene, cache, spec.InitialDefault),
        };
        foreach (var (id, _, _) in spec.CacheSeeds)
        {
            probes[$"cache-seed-{id}"] = Probe(scene, cache, id);
        }
        for (int seedIndex = 0; seedIndex < seedReturns.Count; seedIndex++)
        {
            if (seedReturns[seedIndex] != UUID.Zero)
            {
                probes[$"seed-{seedIndex}"] = Probe(scene, cache, seedReturns[seedIndex]);
            }
        }
        if (caseReturned != UUID.Zero)
        {
            probes["case"] = Probe(scene, cache, caseReturned);
        }
        record["probes"] = probes;
        return record;
    }

    /// <summary>One generate call's record: what it answered and what it stored.</summary>
    static Dictionary<string, object> SeedRecord(
        TestsAssetCache cache,
        Scene scene,
        UUID returned,
        Seed seed,
        List<(UUID Id, UUID Token)> masks)
    {
        var record = new Dictionary<string, object>
        {
            ["image"] = seed.Image,
            ["blend"] = seed.Blend,
            ["alpha"] = seed.Alpha,
            ["disp"] = seed.Disp,
            ["face"] = seed.Face,
            ["returned_zero"] = returned == UUID.Zero,
        };
        if (returned != UUID.Zero)
        {
            record["asset"] = AssetRecord(cache.GetCached(returned.ToString()));
            record["entry_hex_after"] = MaskedHex(
                scene.GetSceneObjectPart(PartUuid).Shape.TextureEntry, masks);
        }
        return record;
    }

    /// <summary>
    /// One retrievability probe, the way the module's own lookups (507, 540)
    /// ask: the asset cache first, then the service the connector falls
    /// through to.
    /// </summary>
    static Dictionary<string, object> Probe(Scene scene, TestsAssetCache cache, UUID id)
    {
        var cached = cache.GetCached(id.ToString());
        var served = scene.AssetService.Get(id.ToString());
        return new Dictionary<string, object>
        {
            ["cache"] = cached != null,
            ["service"] = served != null,
            ["service_sha256"] = served?.Data == null ? null : Sha256Hex(served.Data),
        };
    }

    /// <summary>The shape one case starts from: the fixed default and its faces.</summary>
    static PrimitiveBaseShape FreshShape(CaseSpec spec)
    {
        var shape = PrimitiveBaseShape.Default;
        var entry = new Primitive.TextureEntry(spec.InitialDefault);
        foreach (var (face, id) in spec.InitialFaces)
        {
            entry.CreateFace((uint)face).TextureID = id;
        }
        shape.Textures = entry;
        return shape;
    }

    // ------------------------------------------------------------------ helpers

    /// <summary>
    /// The asset's fields as the recording carries them: the name masked to
    /// its suffix token after the observed suffix is proven inside the pin's
    /// range, and — for every JPEG the blend produced, recognised by its
    /// start-of-image marker — the encoded bytes themselves, which are the
    /// pixel comparison's input rather than a fact to match.
    /// </summary>
    static Dictionary<string, object> AssetRecord(AssetBase asset)
    {
        if (asset == null)
        {
            return new Dictionary<string, object> { ["cached"] = false };
        }
        var record = new Dictionary<string, object>
        {
            ["cached"] = true,
            ["id_shape"] = IdShape(asset.FullID),
            ["name"] = NormalizedName(asset.Name),
            ["description"] = asset.Description,
            ["type"] = asset.Type,
            ["local"] = asset.Local,
            ["temporary"] = asset.Temporary,
            ["creator"] = asset.CreatorID,
            ["flags"] = asset.Flags,
            ["data_bytes"] = asset.Data?.Length ?? 0,
            ["data_sha256"] = asset.Data == null ? null : Sha256Hex(asset.Data),
            ["data_head_hex"] = asset.Data == null || asset.Data.Length < 4
                ? ""
                : Hex(asset.Data[..4]),
        };
        if (asset.Data != null && asset.Data.Length > 2 && asset.Data[0] == 0xff && asset.Data[1] == 0xd8)
        {
            record["data_hex"] = Hex(asset.Data);
        }
        return record;
    }

    /// <summary>
    /// The asset name with its random suffix replaced by the constant token,
    /// after the observed suffix is proven inside the pin's
    /// <c>Next(1, 10000)</c> range (525).
    /// </summary>
    static string NormalizedName(string name)
    {
        const string prefix = "DynamicImage";
        if (!name.StartsWith(prefix, StringComparison.Ordinal))
        {
            throw new InvalidOperationException("the asset name is " + name + ", not DynamicImage + the random suffix");
        }
        string suffix = name[prefix.Length..];
        if (!int.TryParse(suffix, out int value) || value < 1 || value > 9999)
        {
            throw new InvalidOperationException("the name suffix " + suffix + " is outside the pin's Next(1, 10000)");
        }
        return prefix + "{SUFFIX}";
    }

    static Dictionary<string, object> IdShape(UUID id)
    {
        var guid = Guid.Parse(id.ToString());
        byte[] bytes = guid.ToByteArray();
        return new Dictionary<string, object>
        {
            ["version"] = guid.Version,
            ["variant_rfc4122"] = (bytes[8] & 0xC0) == 0x80,
        };
    }

    /// <summary>One id as the recording names it: the token when it is one of the run's random ids.</summary>
    static string MaskedId(UUID id, List<(UUID Id, UUID Token)> masks)
    {
        foreach (var (masked, token) in masks)
        {
            if (id == masked)
            {
                return token.ToString();
            }
        }
        return id.ToString();
    }

    /// <summary>
    /// The hex of <paramref name="bytes"/> with every random id's raw bytes
    /// replaced by its token, as tools/dynamic-texture-oracle's MaskedHex does
    /// for the one id; the replacements are chained because a case can carry
    /// three random ids, and no id's bytes can contain another's by accident
    /// of the RFC 4122 shapes both sides carry.
    /// </summary>
    static string MaskedHex(byte[] bytes, List<(UUID Id, UUID Token)> masks)
    {
        string hex = Hex(bytes);
        foreach (var (id, token) in masks)
        {
            if (id == UUID.Zero)
            {
                continue;
            }
            hex = hex.Replace(Hex(id.GetBytes()), Hex(token.GetBytes()));
        }
        return hex;
    }

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    static string Sha256Hex(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();

    // ------------------------------------------------------- the test plugin

    /// <summary>
    /// The recording's render plugin: a content type whose "conversion" hands
    /// committed bytes to the module's public <c>ReturnData</c>, synchronously
    /// — the shape <c>VectorRenderModule.AsyncConvertData</c> has
    /// (VectorRenderModule.cs 145-156, "XXX: This isn't actually being done
    /// asynchronously!"). The draw-list parameter walk the vector plugin runs
    /// is not part of this row: the blend arms read the bytes
    /// <c>DataReceived</c> is handed, whatever produced them.
    /// </summary>
    sealed class TestImagePlugin : IDynamicTextureRender
    {
        readonly DynamicTextureModule m_manager;
        readonly Dictionary<string, Input> m_inputs;

        public TestImagePlugin(DynamicTextureModule manager, Dictionary<string, Input> inputs)
        {
            m_manager = manager;
            m_inputs = inputs;
        }

        public string GetName() => "TestImagePlugin";

        public string GetContentType() => ContentType;

        public bool SupportsAsynchronous() => false;

        public IDynamicTexture ConvertUrl(string url, string extraParams) => null;

        public IDynamicTexture ConvertData(string bodyData, string extraParams) => null;

        public bool AsyncConvertUrl(UUID id, string url, string extraParams) => false;

        public bool AsyncConvertData(UUID id, string bodyData, string extraParams)
        {
            if (!m_inputs.TryGetValue(bodyData, out Input input))
            {
                throw new InvalidOperationException(
                    "the case named an input the recording does not hold: " + bodyData);
            }
            m_manager.ReturnData(id, new TestImage(input));
            return true;
        }

        public void GetDrawStringSize(string text, string fontName, int fontSize,
                                      out double xSize, out double ySize)
        {
            xSize = 0;
            ySize = 0;
        }
    }

    /// <summary>
    /// The texture the plugin returns: the committed bytes, and the size a
    /// decodable image carries (the reuse gate at 125-132 is off for this
    /// recording — reuse is false — so the size feeds nothing here).
    /// </summary>
    sealed class TestImage : IDynamicTexture
    {
        readonly Input m_input;
        readonly (int Width, int Height) m_size;

        public TestImage(Input input)
        {
            m_input = input;
            m_size = (0, 0);
            // The size is the image's when the bytes are one: SKBitmap.Decode
            // reads the header without drawing, and the committed PNGs carry
            // it. The codestream and the text body are not images and the
            // module never reads their size on this path.
            if (input.Bytes.Length > 24 && input.Bytes[0] == 0x89 && input.Bytes[1] == 0x50)
            {
                int width = (input.Bytes[16] << 24) | (input.Bytes[17] << 16) | (input.Bytes[18] << 8) | input.Bytes[19];
                int height = (input.Bytes[20] << 24) | (input.Bytes[21] << 16) | (input.Bytes[22] << 8) | input.Bytes[23];
                m_size = (width, height);
            }
        }

        public string InputCommands => null;

        public Uri InputUri => null;

        public string InputParams => null;

        public byte[] Data => m_input.Bytes;

        public (int Width, int Height) Size => m_size;

        public bool IsReuseable => false;
    }
}