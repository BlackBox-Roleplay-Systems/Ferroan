// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// Calls the unmodified pinned MapImageService (Q675, P5.59). This is the
// acceptance fetch the connector cases cannot make: the tile is one Ferroan's
// own production worker drew and posted, and the pin's map image service takes
// it in and hands it back out.

using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Services.MapImageService;
using SkiaSharp;

namespace Ferroan.HttpOracle;

static class MapServiceCases
{
    // The region scope the connector cases use, and the first cell's file name:
    // `GetTileFileName(1, x, y, scope)` at MapImageService.cs 246-249 spells it
    // `map-1-{x}-{y}-objects.jpg`, and the evidence region's first cell is 0, 0.
    static readonly UUID Scope = new("00000000-0000-4000-8000-000000000003");
    const string TileName = "map-1-0-0-objects.jpg";

    // A file name no tile was ever posted under. `GetMapTile` answers the ocean
    // `WaterJPEG` for it (178-210), which is the control that gives the "the
    // answer is not WaterJPEG" assertion its teeth: without it a service that
    // answered water for everything would pass.
    const string MissingName = "map-1-9-9-objects.jpg";

    static readonly JsonSerializerOptions Options = new() { WriteIndented = true, NewLine = "\n" };

    public static void Run(string directory, string revision, bool generate)
    {
        if (generate) Directory.CreateDirectory(Path.Combine(directory, "service"));
        string first = Execute(directory, revision).ToJsonString(Options) + "\n";
        string second = Execute(directory, revision).ToJsonString(Options) + "\n";
        if (first != second) throw new InvalidOperationException("service-round-trip is not deterministic");
        CheckOrWrite(Path.Combine(directory, "service", "round-trip.json"), first, generate);
        Console.WriteLine($"map-upload: {(generate ? "generated" : "verified")} the map image service round trip");
    }

    /// One whole run: the tile in, the tile out, and both decoded. The service is
    /// constructed once per run because its storage path is read in its
    /// constructor alone (68-89), under a one-shot `m_Initialized` guard, so a
    /// second construction in the same process keeps the first one's path.
    static JsonObject Execute(string directory, string revision)
    {
        JsonObject input = ReadInput(directory);
        byte[] tile = File.ReadAllBytes(Path.Combine(directory, "tiles", "ferroan-prim-256.jpg"));
        string digest = Digest(tile);
        if (digest != text(input, "tile_sha256"))
            throw new InvalidOperationException("the committed tile is not the tile the input names");
        if (tile.Length != number(input, "tile_length"))
            throw new InvalidOperationException("the committed tile's length is not the length the input names");

        string storage = Path.Combine(Path.GetTempPath(), "ferroan-map-service-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(storage);
        try
        {
            IConfigSource config = new IniConfigSource();
            config.AddConfig("MapImageService");
            config.Configs["MapImageService"].Set("TilesStoragePath", storage);

            MapImageService service = new(config);
            bool accepted = service.AddMapTile(0, 0, tile, Scope, out string reason);
            byte[] fetched = service.GetMapTile(TileName, Scope, out string format);
            byte[] water = MapImageService.WaterJPEG;
            byte[] missing = service.GetMapTile(MissingName, Scope, out string missingFormat);

            JsonArray prim = input["prim_colour"].AsArray();
            int tolerance = number(input, "tolerance");
            return new JsonObject
            {
                ["case"] = "service-round-trip",
                ["revision"] = revision,
                ["input"] = new JsonObject
                {
                    ["path"] = "tiles/ferroan-prim-256.jpg",
                    ["length"] = tile.Length,
                    ["sha256"] = digest,
                    ["decoded"] = Size(tile)
                },
                ["add"] = new JsonObject { ["accepted"] = accepted, ["reason"] = reason },
                ["water"] = new JsonObject { ["size"] = Size(water), ["sha256"] = Digest(water) },
                ["fetch"] = new JsonObject
                {
                    ["file_name"] = TileName,
                    ["length"] = fetched.Length,
                    ["sha256"] = Digest(fetched),
                    ["format"] = format,
                    ["is_water_jpeg"] = fetched.AsSpan().SequenceEqual(water),
                    ["decoded"] = Size(fetched)
                },
                ["missing"] = new JsonObject
                {
                    ["file_name"] = MissingName,
                    ["format"] = missingFormat,
                    ["is_water_jpeg"] = missing.AsSpan().SequenceEqual(water)
                },
                ["pixels"] = new JsonObject
                {
                    ["prim_colour"] = prim.DeepClone(),
                    ["tolerance"] = tolerance,
                    ["posted"] = Census(tile, prim, tolerance),
                    ["fetched"] = Census(fetched, prim, tolerance)
                }
            };
        }
        finally
        {
            Directory.Delete(storage, true);
        }
    }

    /// The input the Rust side committed: the tile's own digest and length, the
    /// prim's dot colour and the per-channel tolerance the census runs at. The
    /// digest and the length are checked here against the bytes on disk, so a
    /// tile edited without its input fails instead of recording a round trip of
    /// something else.
    static JsonObject ReadInput(string directory)
    {
        string path = Path.Combine(directory, "tiles", "ferroan-prim-256.json");
        if (!File.Exists(path))
            throw new InvalidOperationException(
                "missing " + path + "; write it with the ignored test write_the_committed_tile_input in crates/ferroan-region/tests/map_upload_fixtures.rs");
        JsonNode node = JsonNode.Parse(File.ReadAllText(path));
        if (node is not JsonObject value)
            throw new InvalidOperationException(path + " is not a JSON object");
        return value;
    }

    /// What `SKBitmap.Decode` makes of the bytes: their size, or null when the
    /// pin cannot decode them. `AddMapTile` refuses a tile that is not 256 by
    /// 256 (116), so a null here is the refusal's own reason and not a crash.
    static JsonArray Size(byte[] bytes)
    {
        using SKBitmap bitmap = SKBitmap.Decode(bytes);
        if (bitmap is null) return null;
        JsonArray size = new();
        size.Add(bitmap.Width);
        size.Add(bitmap.Height);
        return size;
    }

    /// How many pixels of the decoded tile are within `tolerance` per channel of
    /// the prim's dot colour, and the box they fill. The box is the witness: the
    /// pin re-encodes at quality 80 on the way in (124), so the count erodes at
    /// the block's edges and a count alone cannot tell a prim that survived from
    /// one that shrank.
    static JsonObject Census(byte[] bytes, JsonArray prim, int tolerance)
    {
        using SKBitmap bitmap = SKBitmap.Decode(bytes);
        JsonObject census = new();
        if (bitmap is null)
        {
            census["count"] = 0;
            census["bounds"] = null;
            return census;
        }
        byte red = prim[0].GetValue<byte>();
        byte green = prim[1].GetValue<byte>();
        byte blue = prim[2].GetValue<byte>();
        int count = 0;
        int minX = int.MaxValue;
        int minY = int.MaxValue;
        int maxX = int.MinValue;
        int maxY = int.MinValue;
        for (int y = 0; y < bitmap.Height; y++)
        {
            for (int x = 0; x < bitmap.Width; x++)
            {
                SKColor colour = bitmap.GetPixel(x, y);
                if (Math.Abs(colour.Red - red) <= tolerance
                    && Math.Abs(colour.Green - green) <= tolerance
                    && Math.Abs(colour.Blue - blue) <= tolerance)
                {
                    count++;
                    minX = Math.Min(minX, x);
                    minY = Math.Min(minY, y);
                    maxX = Math.Max(maxX, x);
                    maxY = Math.Max(maxY, y);
                }
            }
        }
        census["count"] = count;
        if (count > 0)
        {
            JsonArray bounds = new();
            bounds.Add(minX);
            bounds.Add(minY);
            bounds.Add(maxX);
            bounds.Add(maxY);
            census["bounds"] = bounds;
        }
        else
        {
            census["bounds"] = null;
        }
        return census;
    }

    static string text(JsonObject input, string key)
    {
        JsonNode node = input[key];
        if (node is not JsonValue)
            throw new InvalidOperationException("the tile input carries no " + key);
        return node.GetValue<string>();
    }

    static int number(JsonObject input, string key)
    {
        JsonNode node = input[key];
        if (node is not JsonValue)
            throw new InvalidOperationException("the tile input carries no " + key);
        return node.GetValue<int>();
    }

    static void CheckOrWrite(string path, string value, bool generate)
    {
        if (generate) File.WriteAllText(path, value, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != value)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the pinned map image service");
    }

    static string Digest(byte[] value) => Convert.ToHexString(SHA256.HashData(value)).ToLowerInvariant();
}