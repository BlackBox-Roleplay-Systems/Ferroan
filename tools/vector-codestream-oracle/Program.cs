// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned JPEG 2000 codestream for a fixed detailed bitmap, for the Q603
// (P5.61a) encoding metric. README.md beside this file explains what it is and
// why it does not ProjectReference the pin's project the way
// tools/vector-render-oracle does.
//
// The codestream VectorRenderModule.Draw finishes with (VectorRenderModule.cs
// 469 at Pin10 7dbaf74dd6) is J2kImage.ToBytes(bitmap, BuildEncoderConfig(...)),
// and BuildEncoderConfig (87-94) only assembles a CoreJ2K J2KEncoderConfiguration,
// so those bytes are CoreJ2K.Skia's output for the bitmap and the configuration
// and no VectorRenderModule code runs during the encode. This program reproduces
// BuildEncoderConfig clause for clause and calls the same J2kImage.ToBytes over a
// fixed detailed bitmap, at the encoder version the pin builds against
// (OpenSim.Region.CoreModules.csproj 41-42: CoreJ2K.Skia 2.4.2.112).
//
// The bitmap is a deterministic pattern and not a solid fill: a solid input
// decodes to the same colour under any codestream and cannot tell a correct
// encoder from a wrong one, while the pattern's checkerboard, gradients and solid
// corner block exercise the irreversible 9/7 wavelet, the five decomposition
// levels and the LRCP progression. The Rust test
// crates/ferroan-modules/src/draw/codestream.rs rebuilds the same pattern (its
// `pattern`) and asserts the input digest printed here, so the two sides start
// from one bitmap and only the encoder differs.

using System.Security.Cryptography;
using CoreJ2K;
using CoreJ2K.Configuration;
using SkiaSharp;

namespace Ferroan.VectorCodestreamOracle;

internal static class Program
{
    private static int Main(string[] args)
    {
        if (args.Length < 1)
        {
            Console.Error.WriteLine("usage: dotnet run -- <output-codestream> [width] [height]");
            return 2;
        }

        string output = args[0];
        // The width and height default to the pin's default draw size, 256
        // (VectorRenderModule.Draw's defaults at 294-295), the size the committed
        // fixture is cut at and the size at which BuildEncoderConfig's three
        // quality layers come out as three layers; docs/found/Q603.md carries the
        // measurement that makes the layer count size-dependent.
        int width = args.Length > 1 ? int.Parse(args[1]) : 256;
        int height = args.Length > 2 ? int.Parse(args[2]) : 256;

        byte[] rgba = Pattern(width, height);

        // The bitmap Draw allocates and clears at 442-453: RGBA, premultiplied.
        var info = new SKImageInfo(width, height, SKColorType.Rgba8888, SKAlphaType.Premul);
        using var bitmap = new SKBitmap(info);
        System.Runtime.InteropServices.Marshal.Copy(rgba, 0, bitmap.GetPixels(), rgba.Length);

        byte[] codestream = J2kImage.ToBytes(bitmap, BuildEncoderConfig(width, height));
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(output))!);
        File.WriteAllBytes(output, codestream);

        Console.WriteLine($"width={width} height={height}");
        Console.WriteLine($"input_sha256={Sha256(rgba)}");
        Console.WriteLine($"codestream_bytes={codestream.Length}");
        Console.WriteLine($"codestream_sha256={Sha256(codestream)}");
        // A raw codestream opens with the SOC marker ff 4f; a JP2 wrapper would
        // open with the JP2 signature box. WithFileFormat(false) at 93 is the raw
        // form the row names.
        Console.WriteLine($"first_two={codestream[0]:x2}{codestream[1]:x2}");
        return 0;
    }

    /// <summary>
    /// The deterministic input bitmap, byte for byte the pattern
    /// <c>crates/ferroan-modules/src/draw/codestream.rs</c> rebuilds: a per-pixel
    /// RGB gradient, an 8-pixel checkerboard inversion over it, and a solid
    /// yellow block in the lower-right quarter.
    /// </summary>
    private static byte[] Pattern(int width, int height)
    {
        var rgba = new byte[width * height * 4];
        int boxX = (3 * width) / 4;
        int boxY = (3 * height) / 4;
        int boxW = width / 8;
        int boxH = height / 8;
        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                int i = (y * width + x) * 4;
                int r = (x * 7 + y * 13) % 256;
                int g = (x * 13 + y * 7 + 100) % 256;
                int b = (x * 29 + y * 17) % 256;
                if (((x / 8) + (y / 8)) % 2 == 0)
                {
                    r ^= 0xFF;
                    g ^= 0xFF;
                    b ^= 0xFF;
                }
                if (x >= boxX && x < boxX + boxW && y >= boxY && y < boxY + boxH)
                {
                    r = 255;
                    g = 255;
                    b = 0;
                }
                rgba[i] = (byte)r;
                rgba[i + 1] = (byte)g;
                rgba[i + 2] = (byte)b;
                rgba[i + 3] = 255;
            }
        }
        return rgba;
    }

    /// <summary>
    /// <c>VectorRenderModule.BuildEncoderConfig</c> (87-94 at Pin10), clause for
    /// clause: one tile the size of the image, the irreversible 9/7 wavelet at
    /// five decomposition levels, LRCP progression with quality layers 0.1, 0.5
    /// and 1.0, and a raw codestream with no JP2 wrapper.
    /// </summary>
    private static J2KEncoderConfiguration BuildEncoderConfig(int width, int height)
    {
        return new J2KEncoderConfiguration()
            .WithTiles(t => t.SetSize(width, height))
            .WithWavelet(w => w.UseIrreversible97().WithDecompositionLevels(5))
            .WithProgression(p => p.WithOrder(ProgressionOrder.LRCP).WithQualityLayers(0.1f, 0.5f, 1.0f))
            .WithFileFormat(false);
    }

    private static string Sha256(byte[] bytes) =>
        Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
}