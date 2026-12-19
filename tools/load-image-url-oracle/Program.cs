// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned LoadImageURLModule URL-image path, recorded for Q605 (P5.60a).
// README.md beside this file explains what it is, how to run it and what it does
// not settle.
//
// The path recorded is LoadImageURLModule.HttpRequestReturn (194-302 at Pin10
// 7dbaf74dd6), and within it everything from the decoded stream to the bytes the
// texture manager is handed: SKImage.FromEncodedData over a Stream (214, the
// overload `response.Content.ReadAsStreamAsync().Result` at 209 feeds), the
// six-rung resize ladder at 218-247, the SKSurface.Create / DrawImage /
// SKSamplingOptions.Default / Snapshot / Encode block at 249-267 for a ladder
// size that differs from the image, and the direct `image.Encode` at 268-272 for
// the sizes that are equal. The HTTP request itself (171-191) and the module's
// two collaborators — the outbound URL filter and IDynamicTextureManager — are
// not reachable from a fixture directory without a scene, a region and a
// configuration source, and neither touches a pixel: the recording is of the
// SkiaSharp path alone, at the SkiaSharp version the pin builds against
// (OpenSim.Region.CoreModules.csproj 42), which is why the csproj names the two
// packages instead of ProjectReference-ing the pin's project.
//
// What is recorded per committed input image is the source size Skia decoded and
// its colour type, alpha type and row bytes; the ladder rung the input lands on
// and whether the resize branch ran; the pre-encode bitmap's size, row bytes,
// colour type and alpha type together with the SHA-256 of its raw rows exactly
// as Skia laid them out; and the stored JPEG's length and SHA-256. The rows are
// recorded premultiplied and in Skia's own layout — no un-premultiply is applied,
// so nothing here depends on a rounding rule this program would have invented —
// and a case whose input decoded with real alpha also carries those rows in full
// as base64, so the layout can be checked byte for byte and not by digest alone.
//
// The twelve JPEGs committed under pin/ are the evidence and are never written:
// every one is recomputed and a byte difference stops the run in both modes with
// both digests named. The revision is bound to the sources the way
// tools/dynamic-texture-oracle binds it: ReferenceMismatch requires the
// --revision argument, the pin docs/REFERENCES.md records and the HEAD of the
// checkout FerroanRef names — the root baked into this assembly at build time —
// to be one and the same revision, and the root to be absolute. The culture is
// forced to the invariant one at the top of Main, as in tools/vector-render-oracle,
// so the recording is the same on every host.

using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using SkiaSharp;

namespace Ferroan.LoadImageUrlOracle;

static class Program
{
    const string Fixture = "record.json";
    const string DigestFile = "digest.txt";

    /// <summary>The one pin file the recording is of.</summary>
    const string Source = "Source/OpenSim.Region.CoreModules/Scripting/LoadImageURL/LoadImageURLModule.cs";

    static int Main(string[] args)
    {
        // The recording is defined at the invariant culture, as
        // tools/vector-render-oracle forces: the digests, the lengths and the
        // enum names below are ASCII, and the forcing keeps a host locale out of
        // the fixture.
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: LoadImageUrlOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("load-image-url: " + mismatch);
            return 2;
        }

        string directory = Path.GetFullPath(args[1]);
        Dictionary<string, object> fixture;
        try
        {
            fixture = Build(directory, args[3]);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("load-image-url: " + error.Message);
            return 1;
        }

        string json = JsonSerializer.Serialize(fixture, new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";
        byte[] encoded = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(json);
        string digest = Sha(encoded);

        string recordPath = Path.Combine(directory, Fixture);
        string digestPath = Path.Combine(directory, DigestFile);

        // Both modes re-check every committed file against the SHA-256 the
        // recording on disk holds for it. The inputs and the pin JPEGs are
        // evidence: a run that read different bytes than the committed recording
        // describes proves nothing, and `generate` must not bless moved evidence
        // by overwriting it. On a first run there is no recording yet and the
        // digests are built from the files, so nothing can drift.
        if (File.Exists(recordPath))
        {
            List<string> drift;
            try
            {
                drift = RecordingDrift(directory, recordPath);
            }
            catch (Exception error)
            {
                Console.Error.WriteLine("load-image-url: " + error.Message);
                return 1;
            }
            if (drift.Count > 0)
            {
                foreach (string problem in drift)
                    Console.Error.WriteLine("load-image-url: " + problem);
                return 1;
            }
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(directory);
            File.WriteAllBytes(recordPath, encoded);
            File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
        }
        else
        {
            if (!File.Exists(recordPath) || !File.Exists(digestPath))
            {
                Console.Error.WriteLine($"load-image-url: missing fixture {recordPath} or {digestPath}");
                return 1;
            }
            byte[] stored = File.ReadAllBytes(recordPath);
            string storedDigest = File.ReadAllText(digestPath).Trim();
            if (!stored.AsSpan().SequenceEqual(encoded) || storedDigest != digest)
            {
                Console.Error.WriteLine($"load-image-url: fixture differs from the pinned observation: {digest}");
                return 1;
            }
        }

        Console.WriteLine(
            $"load-image-url: {((List<object>)fixture["cases"]).Count} cases {args[0]} passed, digest {digest}");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is.
    /// </summary>
    static string ReferenceMismatch(string revision)
    {
        string root = Metadata("FerroanRef");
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
            using Process process = Process.Start(start);
            string output = process.StandardOutput.ReadToEnd().Trim();
            process.WaitForExit();
            return process.ExitCode == 0 ? output : null;
        }
        catch (Exception)
        {
            return null;
        }
    }

    /// <summary>One value of this assembly's metadata, or <see langword="null"/>.</summary>
    static string Metadata(string key) =>
        typeof(Program).Assembly
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == key)?.Value;

    /// <summary>
    /// The SkiaSharp versions the recording names. The managed one is read off
    /// the compiled assembly and must equal the version the project names, so a
    /// restore that resolved somewhere else stops the run instead of labelling
    /// the recording with a version it was not built against. The native asset
    /// exposes no version through the managed API — a reflection sweep of
    /// SkiaSharp's exported types finds nothing but the Vulkan context's
    /// <c>MaxAPIVersion</c> — so it is recorded as the package version the same
    /// property feeds both references, which README.md states.
    /// </summary>
    static Dictionary<string, object> SkiaVersions()
    {
        string named = Metadata("SkiaSharpManagedVersion");
        string package = Metadata("SkiaSharpNativePackage");
        string informational = typeof(SKImage).Assembly
            .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (string.IsNullOrEmpty(named))
            throw new InvalidOperationException("the assembly carries no SkiaSharpManagedVersion metadata");
        if (string.IsNullOrEmpty(informational))
            throw new InvalidOperationException("the compiled SkiaSharp assembly carries no informational version");
        string resolved = informational.Split('+')[0];
        if (resolved != named)
        {
            throw new InvalidOperationException(
                $"the compiled SkiaSharp is {informational} but the project names {named}");
        }
        return new Dictionary<string, object>
        {
            ["managed"] = resolved,
            ["managed_informational"] = informational,
            ["native"] = Metadata("SkiaSharpNativeVersion"),
            ["native_package"] = package,
            // The sampling options line 258 hands DrawImage. They are read off the
            // loaded assembly rather than transcribed, so the recording carries what
            // the pin's constant *is* at the resolved version and not a claim about
            // what the resampler then does to a pixel: the pixels themselves are
            // recorded per case, and that is the evidence.
            ["sampling_default"] = new Dictionary<string, object>
            {
                ["filter"] = SKSamplingOptions.Default.Filter.ToString(),
                ["mipmap"] = SKSamplingOptions.Default.Mipmap.ToString(),
                ["use_cubic"] = SKSamplingOptions.Default.UseCubic,
                ["is_aniso"] = SKSamplingOptions.Default.IsAniso,
            },
        };
    }

    // ------------------------------------------------------------- the recording

    /// <summary>
    /// The whole recording, built from the fixture directory. Deterministic:
    /// both directories are walked in ordinal name order and nothing else in the
    /// run varies, so <c>verify</c> can compare the file byte for byte. The pin
    /// recorded is the revision <see cref="ReferenceMismatch"/> already checked
    /// against docs/REFERENCES.md and the checkout's HEAD, not a second reading
    /// of either.
    /// </summary>
    static Dictionary<string, object> Build(string directory, string revision)
    {
        string inputsDirectory = Path.Combine(directory, "inputs");
        string pinDirectory = Path.Combine(directory, "pin");
        if (!Directory.Exists(inputsDirectory))
            throw new InvalidOperationException($"{inputsDirectory} is missing");

        string[] inputs = Directory.GetFiles(inputsDirectory);
        Array.Sort(inputs, StringComparer.Ordinal);
        if (inputs.Length == 0)
            throw new InvalidOperationException($"{inputsDirectory} holds no files");

        var byName = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (string path in inputs)
        {
            string name = Path.GetFileNameWithoutExtension(path);
            if (byName.ContainsKey(name))
                throw new InvalidOperationException($"two inputs share the name {name}");
            byName.Add(name, path);
        }

        // Every committed JPEG names an input, so a stray file under pin/ cannot
        // ride into the recording unaccounted for.
        string[] committed = Directory.Exists(pinDirectory)
            ? Directory.GetFiles(pinDirectory)
            : Array.Empty<string>();
        Array.Sort(committed, StringComparer.Ordinal);
        foreach (string path in committed)
        {
            if (!byName.ContainsKey(Path.GetFileNameWithoutExtension(path)))
            {
                throw new InvalidOperationException(
                    $"{Path.GetFileName(path)} under pin/ names no input in {inputsDirectory}");
            }
        }

        var inputFacts = new List<object>();
        var cases = new List<object>();
        int reproduced = 0;
        int withRows = 0;

        foreach (string path in inputs)
        {
            string name = Path.GetFileNameWithoutExtension(path);
            string format = Path.GetExtension(path).TrimStart('.').ToLowerInvariant();
            byte[] fileBytes = File.ReadAllBytes(path);

            // 209-214: `response.Content.ReadAsStreamAsync().Result` hands
            // SKImage.FromEncodedData a Stream, so the committed input is read
            // through a FileStream and the stream overload is the one taken. The
            // stream stays open for the whole case, as the pin's does, because
            // the decoded image is lazily generated.
            using FileStream stream = new(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            using SKImage image = SKImage.FromEncodedData(stream);
            if (image == null)
                throw new InvalidOperationException($"{name}: SKImage.FromEncodedData answered null");

            byte[] sourceRows = Rows(image, name + " decode");
            int sourceRowBytes = image.Info.RowBytes;

            var decoded = new Dictionary<string, object>
            {
                ["color_type"] = image.ColorType.ToString(),
                ["alpha_type"] = image.AlphaType.ToString(),
                ["row_bytes"] = sourceRowBytes,
                ["raw_sha256"] = Sha(sourceRows),
            };

            (int ladderWidth, int ladderHeight) = Ladder(image.Width, image.Height);
            bool resized = ladderWidth != image.Width || ladderHeight != image.Height;

            byte[] encoded;
            byte[] snapshotRows;
            SKImageInfo snapshotInfo;
            SKColorType snapshotColor;
            SKAlphaType snapshotAlpha;

            if (resized)
            {
                // 252-266, clause for clause: a surface of the ladder size, the
                // source and destination rectangles both anchored at the origin,
                // the pin's sampling options, a flush, then the snapshot the pin
                // encodes.
                var info = new SKImageInfo(ladderWidth, ladderHeight);
                using SKSurface surface = SKSurface.Create(info);
                SKCanvas canvas = surface.Canvas;
                var srcRect = SKRect.Create(0, 0, image.Width, image.Height);
                var dstRect = SKRect.Create(0, 0, ladderWidth, ladderHeight);
                canvas.DrawImage(image, srcRect, dstRect, SKSamplingOptions.Default);
                canvas.Flush();

                using SKImage resizedImage = surface.Snapshot();
                snapshotRows = Rows(resizedImage, name + " snapshot");
                snapshotInfo = resizedImage.Info;
                snapshotColor = resizedImage.ColorType;
                snapshotAlpha = resizedImage.AlphaType;
                encoded = resizedImage.Encode(SKEncodedImageFormat.Jpeg, 100).ToArray();
            }
            else
            {
                // 268-272: the ladder size equals the image size, so the pin
                // encodes the decoded image itself and creates no surface. The
                // pre-encode bitmap is the decode.
                snapshotRows = sourceRows;
                snapshotInfo = image.Info;
                snapshotColor = image.ColorType;
                snapshotAlpha = image.AlphaType;
                encoded = image.Encode(SKEncodedImageFormat.Jpeg, 100).ToArray();
            }

            if (snapshotRows.Length != snapshotInfo.RowBytes * snapshotInfo.Height)
            {
                throw new InvalidOperationException(
                    $"{name}: the pre-encode rows hold {snapshotRows.Length} bytes, not " +
                    $"{snapshotInfo.RowBytes} x {snapshotInfo.Height}");
            }

            // The committed JPEG is evidence: it is recomputed here and compared,
            // and a difference stops the run rather than being written over.
            string committedPath = Path.Combine(pinDirectory, name + ".jpg");
            string committedRelative = null;
            string committedSha = null;
            bool? committedMatches = null;
            if (File.Exists(committedPath))
            {
                byte[] storedBytes = File.ReadAllBytes(committedPath);
                committedRelative = "pin/" + Path.GetFileName(committedPath);
                committedSha = Sha(storedBytes);
                committedMatches = storedBytes.AsSpan().SequenceEqual(encoded);
                if (committedMatches != true)
                {
                    throw new InvalidOperationException(
                        $"{name}: the committed {committedRelative} is {storedBytes.Length} bytes with " +
                        $"SHA-256 {committedSha} and this run reproduced {encoded.Length} bytes with " +
                        $"SHA-256 {Sha(encoded)}; nothing under pin/ was written and the run stops");
                }
                reproduced++;
            }

            var snapshot = new Dictionary<string, object>
            {
                ["width"] = snapshotInfo.Width,
                ["height"] = snapshotInfo.Height,
                ["row_bytes"] = snapshotInfo.RowBytes,
                ["padded"] = snapshotInfo.RowBytes != snapshotInfo.Width * 4,
                ["color_type"] = snapshotColor.ToString(),
                ["alpha_type"] = snapshotAlpha.ToString(),
                ["raw_sha256"] = Sha(snapshotRows),
            };

            // A case whose input decoded with real alpha carries its rows in
            // full, so the premultiplied layout can be checked byte for byte and
            // not by digest alone. The opaque cases leave the key out, which is
            // what keeps the fixture small; the rule reads the input's own alpha
            // type, not the snapshot's, because a surface created from
            // `new SKImageInfo(w, h)` is premultiplied whatever it draws.
            if (image.AlphaType != SKAlphaType.Opaque)
            {
                snapshot["rows_base64"] = Convert.ToBase64String(snapshotRows);
                withRows++;
            }

            inputFacts.Add(new Dictionary<string, object>
            {
                ["name"] = name,
                ["file"] = "inputs/" + Path.GetFileName(path),
                ["sha256"] = Sha(fileBytes),
                ["width"] = image.Width,
                ["height"] = image.Height,
                ["format"] = format,
                ["opaque"] = image.AlphaType == SKAlphaType.Opaque,
                ["decoded"] = decoded,
            });

            cases.Add(new Dictionary<string, object>
            {
                ["name"] = name,
                ["input"] = name,
                ["source"] = new Dictionary<string, object>
                {
                    ["width"] = image.Width,
                    ["height"] = image.Height,
                },
                ["ladder"] = new Dictionary<string, object>
                {
                    ["width"] = ladderWidth,
                    ["height"] = ladderHeight,
                },
                ["resized"] = resized,
                ["snapshot"] = snapshot,
                ["stored"] = new Dictionary<string, object>
                {
                    ["bytes"] = encoded.Length,
                    ["sha256"] = Sha(encoded),
                    ["committed"] = committedRelative,
                    ["committed_sha256"] = committedSha,
                    ["committed_matches"] = committedMatches,
                },
            });
        }

        Console.WriteLine(
            $"load-image-url: {inputs.Length} inputs, {reproduced} committed JPEGs reproduced, " +
            $"{withRows} case(s) carry rows_base64");

        return new Dictionary<string, object>
        {
            ["pin"] = revision,
            ["sources"] = new List<object> { Source },
            ["skia"] = SkiaVersions(),
            ["culture"] = new Dictionary<string, object>
            {
                ["current"] = CultureInfo.CurrentCulture.Name,
                ["invariant"] = CultureInfo.InvariantCulture.Name,
            },
            ["layout"] = new Dictionary<string, object>
            {
                ["order"] = "inputs and cases are in ordinal file-name order, and the two arrays are the same length in the same order",
                ["raw_rows"] = "what raw_sha256 covers: row_bytes * height bytes, top row first, in the colour_type named beside it, exactly as Skia laid them out",
                ["padded"] = "true when row_bytes != width * 4, so the buffer holds padding the digest covers",
                ["rows_base64"] = "base64 of exactly the bytes raw_sha256 covers; present only for a case whose input decoded with an alpha_type other than Opaque, and absent otherwise",
                ["alpha"] = "the rows are premultiplied wherever alpha_type says Premul and no un-premultiply is applied, so the layout compared is Skia's own",
                ["stored"] = "the JPEG the pin hands DynamicTexture.ReturnData: SKEncodedImageFormat.Jpeg at quality 100",
            },
            ["inputs"] = inputFacts,
            ["cases"] = cases,
        };
    }

    /// <summary>
    /// <c>LoadImageURLModule.HttpRequestReturn</c>'s ladder, 218-247 at Pin10,
    /// clause for clause. Every rung tests both dimensions with
    /// <c>&amp;&amp;</c>, so an image is on a rung only when *both* of its
    /// dimensions are under that rung's bound: a 2000 x 10 image falls through
    /// all five rungs to the last rather than matching the first whose height is
    /// under its bound. Rungs 4 and 5 group the whole comparison in the pin's own
    /// text (233, 238) rather than each side, which is the same condition.
    /// </summary>
    static (int width, int height) Ladder(int width, int height)
    {
        if ((height < 64) && (width < 64)) { return (32, 32); }        // 218-222
        if ((height < 128) && (width < 128)) { return (64, 64); }      // 223-227
        if ((height < 256) && (width < 256)) { return (128, 128); }    // 228-232
        if ((height < 512) && (width < 512)) { return (256, 256); }    // 233-237
        if ((height < 1024) && (width < 1024)) { return (512, 512); }  // 238-242
        return (1024, 1024);                                           // 243-247
    }

    /// <summary>
    /// The pixels of one <see cref="SKImage"/> exactly as Skia laid them out:
    /// <c>info.RowBytes * info.Height</c> bytes, top row first.
    ///
    /// <para>
    /// <c>SKImage.PeekPixels()</c> is the obvious route and answers
    /// <see langword="null"/> for a decoded image, which
    /// <c>SKImage.FromEncodedData</c> hands back lazily generated, so the rows
    /// come from <c>SKImage.ReadPixels</c> into a buffer of the image's own row
    /// bytes. Two further routes read the same pixels —
    /// <c>SKBitmap.FromImage</c>, and <c>PeekPixels()</c> where it answers at all,
    /// which it does for a surface snapshot — and all of them must agree byte for
    /// byte, so the digest recorded is not an artefact of one native call.
    /// </para>
    /// </summary>
    static byte[] Rows(SKImage image, string what)
    {
        SKImageInfo info = image.Info;
        int size = info.RowBytes * image.Height;
        if (size <= 0)
            throw new InvalidOperationException($"{what}: the image holds no pixels");

        IntPtr pointer = Marshal.AllocHGlobal(size);
        byte[] read;
        try
        {
            if (!image.ReadPixels(info, pointer, info.RowBytes))
                throw new InvalidOperationException($"{what}: SKImage.ReadPixels answered false");
            read = new byte[size];
            Marshal.Copy(pointer, read, 0, size);
        }
        finally
        {
            Marshal.FreeHGlobal(pointer);
        }

        using SKBitmap bitmap = SKBitmap.FromImage(image);
        if (bitmap.ColorType != image.ColorType || bitmap.AlphaType != image.AlphaType
            || bitmap.RowBytes != info.RowBytes || bitmap.Width != image.Width || bitmap.Height != image.Height)
        {
            throw new InvalidOperationException(
                $"{what}: SKBitmap.FromImage laid the pixels out differently, {bitmap.ColorType}/" +
                $"{bitmap.AlphaType}/{bitmap.RowBytes} {bitmap.Width}x{bitmap.Height} against " +
                $"{image.ColorType}/{image.AlphaType}/{info.RowBytes} {image.Width}x{image.Height}");
        }
        Span<byte> viaBitmap = bitmap.GetPixelSpan();
        if (viaBitmap.Length != size || !read.AsSpan().SequenceEqual(viaBitmap))
        {
            throw new InvalidOperationException(
                $"{what}: the bitmap route holds {viaBitmap.Length} bytes against {size} and does not match");
        }

        using SKPixmap peeked = image.PeekPixels();
        if (peeked != null)
        {
            Span<byte> viaPeek = peeked.GetPixelSpan();
            if (viaPeek.Length != size || !read.AsSpan().SequenceEqual(viaPeek))
            {
                throw new InvalidOperationException(
                    $"{what}: the PeekPixels route holds {viaPeek.Length} bytes against {size} and does not match");
            }
        }
        return read;
    }

    /// <summary>
    /// Every input and every committed JPEG the recording on disk names, re-hashed
    /// from the file and compared against the digest that recording holds. The
    /// point is the error: a whole-file comparison reports one generic difference,
    /// this names the file whose bytes moved.
    /// </summary>
    static List<string> RecordingDrift(string directory, string recordPath)
    {
        var problems = new List<string>();
        using JsonDocument committed = JsonDocument.Parse(File.ReadAllText(recordPath));
        JsonElement root = committed.RootElement;
        if (root.TryGetProperty("inputs", out JsonElement inputs) && inputs.ValueKind == JsonValueKind.Array)
        {
            foreach (JsonElement input in inputs.EnumerateArray())
            {
                if (!input.TryGetProperty("file", out JsonElement file)
                    || file.ValueKind != JsonValueKind.String
                    || !input.TryGetProperty("sha256", out JsonElement held))
                {
                    continue;
                }
                string relative = file.GetString();
                string path = Path.Combine(directory, relative);
                if (!File.Exists(path))
                {
                    problems.Add($"{relative} is missing");
                    continue;
                }
                string actual = Sha(File.ReadAllBytes(path));
                if (actual != held.GetString())
                    problems.Add($"{relative} is {actual}, the committed recording holds {held.GetString()}");
            }
        }
        else
        {
            problems.Add("the committed record.json carries no inputs array");
        }

        if (!root.TryGetProperty("cases", out JsonElement cases) || cases.ValueKind != JsonValueKind.Array)
        {
            problems.Add("the committed record.json carries no cases array");
            return problems;
        }
        foreach (JsonElement record in cases.EnumerateArray())
        {
            if (!record.TryGetProperty("stored", out JsonElement stored)
                || !stored.TryGetProperty("committed", out JsonElement committedFile)
                || committedFile.ValueKind != JsonValueKind.String
                || !stored.TryGetProperty("committed_sha256", out JsonElement held))
            {
                continue;
            }
            string relative = committedFile.GetString();
            string path = Path.Combine(directory, relative);
            if (!File.Exists(path))
            {
                problems.Add($"{relative} is missing");
                continue;
            }
            string actual = Sha(File.ReadAllBytes(path));
            if (actual != held.GetString())
                problems.Add($"{relative} is {actual}, the committed recording holds {held.GetString()}");
        }
        return problems;
    }

    static string Sha(byte[] bytes) =>
        Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
}