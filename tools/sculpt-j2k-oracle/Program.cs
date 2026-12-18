// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned CoreJ2K cold decode of the sculpt JPEG 2000 streams Q140 (P3.10b)
// compares against pnj2k. README.md beside this file names the commands, the
// pin, the package pair and the verdict rule; xtask/src/sculpt_j2k.rs drives
// this program, does the pnj2k side and writes or checks the fixture.
//
// The decode path is Meshmerizer.cs verbatim, and that file is byte-identical
// at Pin9 41f18f983b and Pin10 7dbaf74dd6: the decoder configuration is
// `new J2KDecoderConfiguration().WithHighestResolution()` (81-82), the
// cold-cache branch (`if (idata == null)`, 669) calls
// `J2kImage.FromBytes(primShape.SculptData, decoderConfig)` (679) and
// `j2k?.As<SKBitmap>()` (680), and the pixels are read with
// `GetPixel(x, y).Red/Green/Blue` exactly as SculptMap.cs 108-116 reads them.
// The cached-sculpt branch at 655-667, which reads a decoded PNG off disk, is
// the branch this program does not take: every decode here is cold, from the
// compressed bytes.
//
// `presets` also writes the three codestreams the pin does not ship. They are
// CoreJ2K's encode of the repository's standard 64x64 sculpt pattern, the same
// pattern tools/jolt-config-oracle/SculptOracle.cs 130-144 and the
// crates/ferroan-physics/src/sculpt.rs test image use, under the encoder presets
// the row's lossless and lossy streams are named after. xtask/src/sculpt_j2k.rs
// rebuilds that pattern and checks the digest printed here, so the two sides
// start from one bitmap and only the decoder differs.
//
// `decode` reads codestream files the caller names and writes one RGBA hex plane
// per file, so the pin's own stock textures can be compared without copying any
// of them into this repository. Nothing is written beside the output directory.

using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using CoreJ2K;
using CoreJ2K.Configuration;
using CoreJ2K.Util;
using SkiaSharp;

namespace Ferroan.SculptJ2kOracle;

internal static class Program
{
    /// The pattern's width and height: the size the row's sculpt streams are
    /// encoded at, and the size a 64x64 sculpt map reads without resizing.
    private const int Width = 64;
    private const int Height = 64;

    /// A bound on one input codestream, checked before the file is read, and
    /// named after the limit id `sculpt-j2k.codestream-bytes`, which the Rust
    /// side of the same run holds in `docs/limits/`. The pin's largest stock
    /// texture is 45,583 bytes; this is a refusal ceiling for a hand-run tool
    /// and not a product limit — no viewer, network or database input reaches
    /// it.
    private const long MaxInputBytes = 64L * 1024 * 1024;

    /// The largest canvas one codestream may declare, in samples, mirroring
    /// `sculpt-j2k.canvas-samples` on the Rust side of the same run. Both planes
    /// below are sized from the decoded image's own dimensions, and the product
    /// of two int dimensions overflows silently, so a codestream inside the
    /// compressed ceiling could otherwise ask for a bitmap far larger than that
    /// ceiling suggests, or wrap to a small one and write past it. This process
    /// cannot report through `ferroan_diag`, which is a Rust crate, so the
    /// refusal names the id instead.
    private const long MaxCanvasSamples = 4096L * 4096L;

    private static int Main(string[] args)
    {
        if (args.Length < 2 || (args[0] != "presets" && args[0] != "decode"))
        {
            Console.Error.WriteLine("usage: SculptJ2kOracle presets <output-directory>");
            Console.Error.WriteLine(
                "       SculptJ2kOracle decode <output-directory> <codestream-file>...");
            return 2;
        }

        string outDir = args[1];
        try
        {
            Directory.CreateDirectory(outDir);
            return args[0] == "presets" ? Presets(outDir) : Decode(outDir, args[2..]);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine($"sculpt-j2k-oracle: {e.GetType().Name}: {e.Message}");
            return 1;
        }
    }

    /// <summary>
    /// Encode the pattern under the three presets, cold-decode each codestream
    /// and write the codestreams, the CoreJ2K planes and a summary.
    /// </summary>
    private static int Presets(string outDir)
    {
        using SKBitmap pattern = Pattern();
        byte[] source = RgbOf(pattern);
        Console.WriteLine($"pattern {Width}x{Height}");
        Console.WriteLine($"pattern_rgb_sha256 {Sha256(source)}");

        var presets = new (string Name, CompleteEncoderConfigurationBuilder Builder)[]
        {
            ("lossless", new CompleteEncoderConfigurationBuilder().ForLossless()),
            ("balanced", new CompleteEncoderConfigurationBuilder().ForBalanced()),
            ("highquality", new CompleteEncoderConfigurationBuilder().ForHighQuality()),
        };

        // The decoder configuration is Meshmerizer.cs 81-82 verbatim, and one
        // instance serves every stream the way the module's one field does.
        J2KDecoderConfiguration decoderConfig = new J2KDecoderConfiguration()
            .WithHighestResolution();

        StringBuilder summary = new();
        summary.Append("format 1\n");
        summary.Append("source Meshmerizer.cs 81-82 669 679-680\n");
        summary.Append("source SculptMap.cs 108-116\n");
        summary.Append(CultureInfo.InvariantCulture, $"pattern {Width}x{Height}\n");
        // xtask/src/sculpt_j2k.rs rebuilds this pattern and reads the digest
        // back, so a run cannot compare two different bitmaps.
        summary.Append("pattern_rgb_sha256 ").Append(Sha256(source)).Append('\n');

        foreach ((string name, CompleteEncoderConfigurationBuilder builder) in presets)
        {
            byte[] encoded = builder.Encode(pattern);
            File.WriteAllBytes(Path.Combine(outDir, name + ".jp2"), encoded);

            DecodeResult decoded = ColdDecode(encoded, decoderConfig, name);
            File.WriteAllText(
                Path.Combine(outDir, name + ".cs.rgba.hex"),
                ToHex(decoded.Plane) + "\n");

            byte[] rgb = Rgb(decoded.Plane);
            byte[] rawRgb = RawToRgb(decoded.Raw, decoded.RawComponents);
            string planeSha = Sha256(rgb);
            string rawSha = Sha256(rawRgb);
            int diffFromSource = 0;
            for (int i = 0; i < rgb.Length; i++)
            {
                if (rgb[i] != source[i])
                {
                    diffFromSource++;
                }
            }

            Console.WriteLine($"{name} bytes {encoded.Length} components {decoded.Components}");
            Console.WriteLine($"{name} codestream_sha256 {Sha256(encoded)}");
            Console.WriteLine($"{name} first4 {First4(encoded)}");
            Console.WriteLine($"{name} bitmap {decoded.Bitmap} {decoded.AlphaType}");
            Console.WriteLine($"{name} plane_sha256 {planeSha}");
            Console.WriteLine($"{name} samples {rgb.Length}");

            summary.Append("case ").Append(name).Append('\n');
            summary.Append("file ").Append(name).Append(".jp2\n");
            summary.Append("bytes ").Append(encoded.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
            summary.Append("codestream_sha256 ").Append(Sha256(encoded)).Append('\n');
            summary.Append("first4 ").Append(First4(encoded)).Append('\n');
            summary.Append("bitmap ").Append(decoded.Bitmap).Append(' ').Append(decoded.AlphaType).Append('\n');
            summary.Append("components ").Append(decoded.Components.ToString(CultureInfo.InvariantCulture)).Append('\n');
            summary.Append("alpha_not_255 ").Append(decoded.AlphaNot255.ToString(CultureInfo.InvariantCulture)).Append('\n');
            summary.Append("samples ").Append(rgb.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
            summary.Append("plane_sha256 ").Append(planeSha).Append('\n');
            summary.Append("raw_sha256 ").Append(rawSha).Append('\n');
            summary.Append("plane_equals_raw ").Append(planeSha == rawSha ? "true" : "false").Append('\n');
            summary.Append("diff_from_source ").Append(diffFromSource.ToString(CultureInfo.InvariantCulture)).Append('\n');
        }

        string summaryPath = Path.Combine(outDir, "presets.txt");
        File.WriteAllText(summaryPath, summary.ToString());
        Console.WriteLine($"wrote {summaryPath}");
        return 0;
    }

    /// <summary>
    /// Cold-decode each named codestream and write its RGBA plane, recording a
    /// per-file failure instead of stopping the run.
    /// </summary>
    private static int Decode(string outDir, string[] inputs)
    {
        J2KDecoderConfiguration decoderConfig = new J2KDecoderConfiguration()
            .WithHighestResolution();
        int failed = 0;
        foreach (string path in inputs)
        {
            string name = Path.GetFileName(path);
            try
            {
                FileInfo info = new(path);
                if (!info.Exists)
                {
                    throw new FileNotFoundException("no such file", path);
                }
                if (info.Length > MaxInputBytes)
                {
                    throw new IOException(
                        $"{info.Length} bytes is over the {MaxInputBytes} byte ceiling (sculpt-j2k.codestream-bytes)");
                }

                byte[] encoded = File.ReadAllBytes(path);
                DecodeResult decoded = ColdDecode(encoded, decoderConfig, name);
                File.WriteAllText(
                    Path.Combine(outDir, name + ".cs.rgba.hex"),
                    ToHex(decoded.Plane) + "\n");
                Console.WriteLine(
                    $"{name} bytes {encoded.Length} {decoded.Width}x{decoded.Height} components {decoded.Components} alpha_not_255 {decoded.AlphaNot255} plane_sha256 {Sha256(Rgb(decoded.Plane))}");
            }
            catch (Exception e)
            {
                failed++;
                Console.WriteLine($"{name}: FAIL {e.GetType().Name}: {e.Message}");
            }
        }

        Console.Error.WriteLine($"done, {failed} failures of {inputs.Length}");
        return failed == 0 ? 0 : 1;
    }

    /// <summary>
    /// The decode Meshmerizer.cs 669-684 performs on a cold cache and the pixel
    /// read SculptMap.cs 108-116 performs on the result: one RGBA plane, row
    /// major. It also reads the decoder's own interleaved samples from a second
    /// decode, so the caller can check the bitmap conversion changed nothing.
    /// </summary>
    private static DecodeResult ColdDecode(
        byte[] encoded,
        J2KDecoderConfiguration decoderConfig,
        string name)
    {
        // Meshmerizer.cs 679 writes `var j2k = J2kImage.FromBytes(...)`; the
        // static type it infers is InterleavedImage, which is what carries
        // `As<SKBitmap>()`, `NumberOfComponents`, `GetPixel` and `BitDepths`.
        InterleavedImage j2k = J2kImage.FromBytes(encoded, decoderConfig)
            ?? throw new InvalidOperationException($"{name}: the decode gave null");
        using SKBitmap idata = j2k.As<SKBitmap>()
            ?? throw new InvalidOperationException($"{name}: As<SKBitmap> gave null");
        if (idata.ColorType != SKColorType.Rgba8888 && idata.ColorType != SKColorType.Rgb888x)
        {
            throw new InvalidOperationException(
                $"{name}: unexpected bitmap colour type {idata.ColorType}");
        }

        int width = idata.Width;
        int height = idata.Height;
        // The canvas is bounded before either plane is allocated, and the sample
        // count is carried as a long so the product cannot overflow silently:
        // both dimensions come from the codestream's own declaration, and a
        // codestream inside the compressed ceiling can declare a canvas far
        // larger than that ceiling suggests.
        long samples = (long)width * height;
        if (samples == 0 || samples > MaxCanvasSamples)
        {
            throw new InvalidDataException(
                $"{name}: the codestream declares {width}x{height} ({samples} samples), over the {MaxCanvasSamples} a plane may declare (sculpt-j2k.canvas-samples)");
        }
        byte[] plane = new byte[checked((int)(samples * 4))];
        int ndx = 0;
        int alphaNot255 = 0;
        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                SKColor c = idata.GetPixel(x, y);
                plane[ndx++] = c.Red;
                plane[ndx++] = c.Green;
                plane[ndx++] = c.Blue;
                plane[ndx++] = c.Alpha;
                if (c.Alpha != 255)
                {
                    alphaNot255++;
                }
            }
        }

        using InterleavedImage rawImage = J2kImage.FromBytes(encoded, decoderConfig)
            ?? throw new InvalidOperationException($"{name}: the raw decode gave null");
        int rawComponents = rawImage.NumberOfComponents;
        if (rawComponents < 1 || rawComponents > 4)
        {
            throw new InvalidOperationException(
                $"{name}: {rawComponents} components, outside 1 to 4");
        }
        byte[] raw = new byte[checked((int)(samples * rawComponents))];
        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                int[] pixels = rawImage.GetPixel(x, y);
                if (pixels.Length < rawComponents)
                {
                    throw new InvalidOperationException(
                        $"{name}: the raw decode gave {pixels.Length} of {rawComponents} components");
                }
                for (int c = 0; c < rawComponents; c++)
                {
                    raw[(y * width + x) * rawComponents + c] = (byte)pixels[c];
                }
            }
        }

        Console.WriteLine(
            $"{name} raw_components {rawComponents} bitdepths {string.Join(",", rawImage.BitDepths)}");
        return new DecodeResult
        {
            Plane = plane,
            Raw = raw,
            RawComponents = rawComponents,
            Components = j2k.NumberOfComponents,
            AlphaNot255 = alphaNot255,
            Width = width,
            Height = height,
            Bitmap = idata.ColorType.ToString(),
            AlphaType = idata.AlphaType.ToString(),
        };
    }

    private sealed class DecodeResult
    {
        public required byte[] Plane { get; init; }

        public required byte[] Raw { get; init; }

        public required int RawComponents { get; init; }

        public required int Components { get; init; }

        public required int AlphaNot255 { get; init; }

        public required int Width { get; init; }

        public required int Height { get; init; }

        public required string Bitmap { get; init; }

        public required string AlphaType { get; init; }
    }

    /// <summary>
    /// The repository's standard 64x64 sculpt pattern, as
    /// tools/jolt-config-oracle/SculptOracle.cs 130-144 builds it.
    /// </summary>
    private static SKBitmap Pattern()
    {
        SKBitmap bitmap = new(Width, Height, SKColorType.Rgba8888, SKAlphaType.Opaque);
        for (int y = 0; y < Height; y++)
        {
            for (int x = 0; x < Width; x++)
            {
                byte r = (byte)((x * 17 + y * 3) & 255);
                byte g = (byte)((y * 13 + 40) & 255);
                byte b = (byte)((x * 5 + y * 7 + 9) & 255);
                bitmap.SetPixel(x, y, new SKColor(r, g, b, 255));
            }
        }
        return bitmap;
    }

    private static byte[] RgbOf(SKBitmap bitmap)
    {
        byte[] rgb = new byte[bitmap.Width * bitmap.Height * 3];
        int ndx = 0;
        for (int y = 0; y < bitmap.Height; y++)
        {
            for (int x = 0; x < bitmap.Width; x++)
            {
                SKColor c = bitmap.GetPixel(x, y);
                rgb[ndx++] = c.Red;
                rgb[ndx++] = c.Green;
                rgb[ndx++] = c.Blue;
            }
        }
        return rgb;
    }

    /// <summary>Drop the alpha of an interleaved RGBA plane, keeping R, G, B.</summary>
    private static byte[] Rgb(byte[] rgba) => DropAlpha(rgba);

    private static byte[] RawToRgb(byte[] raw, int components)
    {
        if (components == 3)
        {
            return raw;
        }
        if (components != 4)
        {
            throw new InvalidOperationException($"{components} components, not 3 or 4");
        }
        return DropAlpha(raw);
    }

    private static byte[] DropAlpha(byte[] interleaved)
    {
        byte[] rgb = new byte[interleaved.Length / 4 * 3];
        for (int i = 0; i < rgb.Length; i++)
        {
            rgb[i] = interleaved[i / 3 * 4 + i % 3];
        }
        return rgb;
    }

    private static string Sha256(byte[] data) => Convert.ToHexString(SHA256.HashData(data));

    private static string First4(byte[] data) =>
        BitConverter.ToString(data, 0, 4).Replace("-", "", StringComparison.Ordinal);

    private static string ToHex(byte[] data) => Convert.ToHexString(data).ToLowerInvariant();
}