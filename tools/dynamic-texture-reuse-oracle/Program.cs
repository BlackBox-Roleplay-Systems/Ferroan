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
using OpenSim.Region.CoreModules.Scripting.VectorRender;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using SkiaSharp;

namespace Ferroan.DynamicTextureReuseOracle;

/// <summary>
/// What the pinned <c>DynamicTextureModule</c> and <c>VectorRenderModule</c>
/// answer about reuse, expiry and the string size, recorded for
/// <c>crates/ferroan-modules</c> (Q607, P5.62).
///
/// <para>
/// The recording is the pin's own code at the revision in
/// <c>docs/REFERENCES.md</c>: <c>AddDynamicTextureData</c> (224-307) and
/// <c>ReturnData</c> (106-142) driven through real scenes built by the pin's
/// own <c>SceneHelpers</c>, with the pin's <c>TestsAssetCache</c> standing in
/// for the region's <c>IAssetCache</c> exactly as the pin's own
/// <c>OsslDrawTests</c> does; <c>Initialise</c>'s <c>[Textures]</c> read
/// (331-342) through an INI source; the private <c>IsDataSizeReuseable</c>
/// (153-163) and <c>GenerateReusableTextureKey</c> (309-312) by reflection;
/// the private <c>m_reuseableDynamicTextures</c> <c>Cache</c> (79) for its
/// keys, count and item expiry; <c>VectorRenderModule.GetDrawStringSize</c>
/// (158-175) directly and through the manager's delegation (314-323); and
/// Nini's <c>GetBoolean</c>, the read 334-335 makes of the two keys.
/// </para>
///
/// <para>
/// Asset ids are random (<c>UUID.Random()</c> at 189 and 525), so no id is
/// recorded; what is recorded is the relation between them (zero or not, equal
/// to an earlier call's answer or not, the face's id after each call, which
/// ids are in the asset cache and with what flags) and the deterministic
/// strings the pin builds (the reuse-cache keys, the asset description, the
/// normalized parameters the render plugin carries). The reuse-cache keys are
/// recorded in full because they are the evidence for the asymmetry the row
/// turns on: the lookup key is <c>data + extraParams</c> as given (263,
/// 309-312) while the stored key is <c>data</c> plus the parameters
/// <c>Draw</c> normalized (303-304) and the <c>DynamicTexture</c> carries
/// (478-479), so a mixed-case parameter string is looked up under one key and
/// stored under another and never hits.
/// </para>
///
/// <para>
/// The string sizes are measured on the host through
/// <c>SKTypeface.FromFamilyName</c> (163), which is fontconfig's answer and a
/// fact about the host. Every case is therefore measured twice: once through
/// the pin's own path and once by rebuilding 158-175 over a typeface made from
/// the committed font file beside the fixture, and the run refuses to record
/// when the two disagree — a host whose fontconfig resolves the family to
/// another file fails here instead of recording that file's numbers. The
/// committed file is the one both sides name (the manager's answer of
/// 10 December 2026, recorded by Q602 in <c>draw.json</c>'s <c>font</c>
/// section, whose family, path, SHA-256 and size this recording repeats).
/// </para>
///
/// <para>
/// The revision is bound to the sources instead of passed through:
/// <see cref="ReferenceMismatch"/> requires the <c>--revision</c> argument, the
/// pin <c>docs/REFERENCES.md</c> records and the <c>HEAD</c> of the checkout
/// <c>FerroanRef</c> names — the root baked into this assembly at build time —
/// to be one and the same revision, and the root to be absolute, as
/// tools/vector-render-oracle does.
/// </para>
///
/// <para>
/// The culture is forced to the invariant one at the top of <see cref="Main"/>
/// for the same reason as in tools/vector-render-oracle: <c>Draw</c>'s
/// lowercase at 304 runs under <c>CultureInfo.CurrentCulture</c> and the
/// recorded keys are the invariant recording.
/// </para>
/// </summary>
static class Program
{
    const string Fixture = "reuse.json";

    /// <summary>The font family both sides name (the manager's answer of 10 December 2026).</summary>
    const string FontFamily = "DejaVu Sans";

    /// <summary>The committed file under <c>fixtures/vector-render/fonts</c>.</summary>
    const string FontFile = "DejaVuSans.ttf";

    static int Main(string[] args)
    {
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        // The empty directory is refused here and not left to the resolution
        // below: `Path.GetFullPath` throws on an empty string, and that call is
        // outside the `try` that answers a failure with a line of its own.
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit) || args[1].Length == 0)
        {
            Console.Error.WriteLine("usage: DynamicTextureReuseOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("dynamic-texture-reuse: " + mismatch);
            return 2;
        }

        // One resolution of the argument, here and not inside `Build`: the
        // committed font is read against this path after `Build` has moved the
        // working directory to the assembly's own folder (`FontRecord`,
        // `StringSizes`), so a relative argument would name a file under the
        // build output instead of the one the caller pointed at.
        string directory = Path.GetFullPath(args[1]);
        string path = Path.Combine(directory, Fixture);
        Dictionary<string, object> fixture;
        try
        {
            fixture = Build(args[3], directory);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("dynamic-texture-reuse: " + error);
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
                Console.Error.WriteLine($"dynamic-texture-reuse: missing fixture {path}");
                return 1;
            }
            if (File.ReadAllText(path).ReplaceLineEndings("\n") != json)
            {
                Console.Error.WriteLine("dynamic-texture-reuse: fixture differs from the pinned observation");
                return 1;
            }
        }

        var sizes = (Dictionary<string, object>)fixture["string_sizes"];
        Console.WriteLine(
            $"dynamic-texture-reuse: {((List<object>)fixture["reuse_cases"]).Count} reuse cases, "
            + $"{((List<object>)sizes["cases"]).Count} string-size cases {args[0]} passed");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is. The same binding
    /// tools/vector-render-oracle carries: the assembly metadata root, the pin
    /// docs/REFERENCES.md records and that checkout's HEAD must be one
    /// revision, and the root absolute.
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

    // ------------------------------------------------------------- the fixture

    /// <summary>
    /// One <c>SceneHelpers</c> and one <c>TestsAssetCache</c> for the whole
    /// run, as tools/maptile-oracle carries one: the services start once and
    /// every case gets its own scene, so no case's cache entries or assets
    /// leak into another's record while the asset ids stay random and
    /// collision-free.
    /// </summary>
    sealed class Shared
    {
        public SceneHelpers Helpers;
        public TestsAssetCache Cache;
    }

    static Dictionary<string, object> Build(string revision, string directory)
    {
        // SceneHelpers loads simulator service assemblies relative to the
        // working directory, as tools/maptile-oracle does. From this line on
        // the working directory is the assembly's own folder, so everything
        // read below it has to be absolute: `Main` resolves `directory` before
        // the call, and the font file is read against it in `FontRecord` and
        // `StringSizes`.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        var cache = new TestsAssetCache();
        var shared = new Shared { Helpers = new SceneHelpers(cache), Cache = cache };

        var font = FontRecord(directory);
        var fixture = new Dictionary<string, object>
        {
            ["pin"] = revision,
            ["sources"] = new List<string>
            {
                "Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs",
                "Source/OpenSim.Region.CoreModules/Scripting/VectorRender/VectorRenderModule.cs",
                "Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTexture.cs",
                "Source/OpenSim.Framework/Cache.cs",
                "Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Asset/LocalAssetServiceConnector.cs",
                "Source/OpenSim.Region.Framework/Interfaces/IDynamicTextureManager.cs",
            },
            ["culture"] = CultureInfo.CurrentCulture.Name,
            ["font"] = font,
            ["nini_getboolean"] = NiniProbes(),
            ["cache_facts"] = CacheFacts(),
            ["string_sizes"] = StringSizes(directory, font),
            ["manager_get_draw_string_size"] = ManagerDelegation(shared),
            ["reuse_cases"] = ReuseCases(shared),
        };
        return fixture;
    }

    // ------------------------------------------------------------------- font

    /// <summary>
    /// The font record, as tools/vector-render-oracle's does: the family both
    /// sides name, the committed file beside the fixture with its SHA-256 and
    /// size, and the family the file reports.
    /// </summary>
    static Dictionary<string, object> FontRecord(string directory)
    {
        string committed = Path.Combine(directory, "fonts", FontFile);
        if (!File.Exists(committed))
        {
            throw new InvalidOperationException(
                $"the committed font {committed} is missing; the recording names the file both sides use");
        }
        byte[] bytes = File.ReadAllBytes(committed);
        using var typeface = SKTypeface.FromFile(committed, 0);
        string family = typeface?.FamilyName;
        if (family != FontFamily)
        {
            throw new InvalidOperationException(
                $"the committed font reports the family {family ?? "<null>"}, not {FontFamily}");
        }
        return new Dictionary<string, object>
        {
            ["family"] = FontFamily,
            ["typeface_family"] = family,
            ["path"] = $"fonts/{FontFile}",
            ["sha256"] = Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant(),
            ["size_bytes"] = bytes.Length,
        };
    }

    // ---------------------------------------------------------- Nini GetBoolean

    /// <summary>
    /// What <c>DynamicTextureModule.Initialise</c>'s read at 334-335 answers:
    /// Nini's <c>GetBoolean</c> over the spellings an operator might write.
    /// The absent-key probes answer the default; the absent-section probe is
    /// 331-333's null test, which leaves both flags at their field defaults
    /// (false, 52 and 63).
    /// </summary>
    static Dictionary<string, object> NiniProbes()
    {
        string[] values =
        [
            "true", "True", "TRUE", "tRue",
            "false", "False", "FALSE",
            " true ", "\ttrue",
            "yes", "1", "0", "", "garbage", "truefalse", "TrU e",
        ];
        var probes = new List<object>();
        foreach (string value in values)
        {
            var config = new IniConfigSource(new StringReader($"[Textures]\nK = {value}\n"));
            var probe = new Dictionary<string, object> { ["value"] = value };
            try
            {
                probe["result"] = config.Configs["Textures"].GetBoolean("K", false);
            }
            catch (Exception error)
            {
                probe["error"] = $"{error.GetType().FullName}: {error.Message}";
            }
            probes.Add(probe);
        }
        var absent = new IniConfigSource(new StringReader("[Textures]\nOther = 1\n"));
        return new Dictionary<string, object>
        {
            ["probes"] = probes,
            ["absent_key_false_default"] = absent.Configs["Textures"].GetBoolean("ReuseDynamicTextures", false),
            ["absent_key_true_default"] = absent.Configs["Textures"].GetBoolean("ReuseDynamicTextures", true),
            ["absent_section"] =
                new IniConfigSource(new StringReader("[Other]\nx = 1\n")).Configs["Textures"] == null,
        };
    }

    // ------------------------------------------------------------- cache facts

    /// <summary>
    /// The facts about the pin's <c>Cache</c> the row's expiry sentence rests
    /// on, read from a bare module: the strategy and medium 87 names, the
    /// 24-hour <c>DefaultTTL</c> at 88 and 340, the nominal <c>Size</c> the
    /// Conservative strategy never enforces (no count eviction: 1025 keys past
    /// it all survive), the store-without-update rule (a second
    /// <c>Store</c> of a live key keeps the first value; the flags at 266
    /// carry no <c>AllowUpdate</c>), and the item expiry a stored item
    /// carries.
    /// </summary>
    static Dictionary<string, object> CacheFacts()
    {
        var module = new DynamicTextureModule();
        module.Initialise(TexturesConfig(true, false));
        var cache = ReuseCacheOf(module);
        if (cache == null)
        {
            throw new InvalidOperationException("DynamicTextureModule has no m_reuseableDynamicTextures");
        }

        var facts = new Dictionary<string, object>
        {
            ["strategy"] = (int)ReadField<CacheStrategy>(cache, "m_Strategy"),
            ["strategy_name"] = ReadField<CacheStrategy>(cache, "m_Strategy").ToString(),
            ["medium"] = (int)ReadField<CacheMedium>(cache, "m_Medium"),
            ["medium_name"] = ReadField<CacheMedium>(cache, "m_Medium").ToString(),
            ["default_ttl_hours"] = cache.DefaultTTL.TotalHours,
            ["size"] = cache.Size,
            ["module_flags"] = ModuleFlags(module),
        };

        // The item a Store carries: entered now, expires now + DefaultTTL.
        cache.Store("facts-key", "facts-id");
        CacheItemBase item = LookupItem(cache, "facts-key")!;
        // The two clock reads that bracket the store sit microseconds
        // apart, and the raw gap would make the fixture's bytes differ from
        // run to run: the gap is rounded to three decimal places, 3.6-second
        // granularity, which the replay's tolerance matches and a TTL off by
        // more than that still fails.
        facts["stored_item_expires_minus_entered_hours"] =
            Math.Round((item.expires - item.entered).TotalHours, 3);

        // Store over a live key does not update: the flags carry no
        // AllowUpdate, so the second Store returns and the first value stands.
        cache.Store("facts-key", "second-id");
        facts["store_no_update"] = new Dictionary<string, object>
        {
            ["first_kept"] = Equals(cache.Get("facts-key"), "facts-id"),
            ["count"] = cache.Count,
        };

        // No count eviction: the Conservative strategy expires by TTL only
        // (499-537's switch has no Conservative arm) and Store never looks at
        // Size. 1025 further keys — past the nominal Size of 1024 — all
        // survive beside the facts key.
        for (int i = 0; i < 1025; i++)
        {
            cache.Store($"bulk-{i}", $"id-{i}");
        }
        facts["no_count_eviction"] = new Dictionary<string, object>
        {
            ["stored"] = 1025,
            ["count"] = cache.Count,
        };
        return facts;
    }

    static Dictionary<string, object> ModuleFlags(DynamicTextureModule module) => new()
    {
        ["reuse_textures"] = module.ReuseTextures,
        ["reuse_low_data_textures"] = module.ReuseLowDataTextures,
    };

    static IniConfigSource TexturesConfig(bool reuse, bool lowData) => new(
        new StringReader(
            $"[Textures]\nReuseDynamicTextures = {(reuse ? "true" : "false")}\n"
            + $"ReuseDynamicLowDataTextures = {(lowData ? "true" : "false")}\n"
            + $"[VectorRender]\nfont_name = {FontFamily}\n"));

    // ---------------------------------------------------------- string sizes

    /// <summary>
    /// <c>GetDrawStringSize</c> (158-175) called directly on a module built
    /// through the pin's configuration read, the metrics and
    /// <c>MeasureText</c> probes the row's 2-pixel budget is measured against,
    /// and the guard that keeps the recording a property of the committed file
    /// rather than of the host's fontconfig.
    /// </summary>
    static Dictionary<string, object> StringSizes(string directory, Dictionary<string, object> font)
    {
        var module = new VectorRenderModule();
        module.Initialise(new IniConfigSource(
            new StringReader($"[VectorRender]\nfont_name = {FontFamily}\n")));
        string moduleFamily = (string)typeof(VectorRenderModule)
            .GetField("m_fontName", BindingFlags.Instance | BindingFlags.NonPublic)!
            .GetValue(module)!;
        if (moduleFamily != FontFamily)
        {
            throw new InvalidOperationException(
                $"the module holds {moduleFamily ?? "<null>"}, not the family the configuration named");
        }

        string committed = Path.Combine(directory, "fonts", FontFile);
        using var fileFace = SKTypeface.FromFile(committed, 0);

        // The cases: the default size, multiple lines, the line-splitting
        // edges 182-185, the empty text, a wide run, and the sizes .NET's
        // saturating (int) cast and Skia's size handling make pathological:
        // past the int range and at or below zero, where the metrics answer
        // as at size 1 and the measurement answers 0.
        //
        // Then the seven repeated-glyph runs at the sizes where this font's
        // hinted advance is not the single rounding of the scaled one. Each
        // separates the two-step rule string_size implements from a rule that
        // rounds once, and together they separate it from every one-rounding
        // variant: `cccc` at 10 and `EEEE` at 72 answer 4 pixels past a single
        // rounding per glyph, `A-B-C-D-E` at 18 answers 3 pixels short of a
        // ceiling, and `???` at 16, `---` at 18 and `UUU` at 28 each land on a
        // 26.6 value whose 64th is exactly a half pixel, which rounds up and
        // not to even.
        //
        // Then the four runs over the hinted threshold: 158-175 takes an
        // `int fontSize` with no clamp, and the review of 15 December 2026
        // measured that past size 256 the same `SKFont`'s hinted
        // `MeasureText` answers the unhinted linear advance, so the two-step
        // rule the sizes above carry is not the pin's answer there and the
        // `(int)` cast applies to that sum. `wide-256` holds the rule at the
        // threshold (sixteen W are 4048 on both sides), `wide-257` is the
        // first size past it, and `www-300` and `www-512` carry the review's
        // own counts: eight W at 300 answer 2373 against the two-step rule's
        // 2376, and sixteen W at 512 answer 8100 against its 8096.
        var cases = new List<object>
        {
            StringSizeCase(module, fileFace, "hello-14", "Hello", FontFamily, 14),
            StringSizeCase(module, fileFace, "three-lines-24", "One\nTwo\nThree", FontFamily, 24),
            StringSizeCase(module, fileFace, "crlf-14", "a\r\nb", FontFamily, 14),
            StringSizeCase(module, fileFace, "lone-cr-14", "a\rb", FontFamily, 14),
            StringSizeCase(module, fileFace, "trailing-newline-14", "ab\n", FontFamily, 14),
            StringSizeCase(module, fileFace, "empty-14", "", FontFamily, 14),
            StringSizeCase(module, fileFace, "wide-32", "WWWWWWWWWW", FontFamily, 32),
            StringSizeCase(module, fileFace, "narrow-48", "iii", FontFamily, 48),
            StringSizeCase(module, fileFace, "huge-size", "Hello", FontFamily, 2000000000),
            StringSizeCase(module, fileFace, "negative-size", "Hello", FontFamily, -5),
            StringSizeCase(module, fileFace, "zero-size", "Hello", FontFamily, 0),
            StringSizeCase(module, fileFace, "cccc-10", "cccc", FontFamily, 10),
            StringSizeCase(module, fileFace, "uuu-28", "UUU", FontFamily, 28),
            StringSizeCase(module, fileFace, "question-16", "???", FontFamily, 16),
            StringSizeCase(module, fileFace, "hyphen-18", "---", FontFamily, 18),
            StringSizeCase(module, fileFace, "quote-20", "'''", FontFamily, 20),
            StringSizeCase(module, fileFace, "lettered-hyphens-18", "A-B-C-D-E", FontFamily, 18),
            StringSizeCase(module, fileFace, "eeee-72", "EEEE", FontFamily, 72),
            StringSizeCase(module, fileFace, "wide-256", "WWWWWWWWWWWWWWWW", FontFamily, 256),
            StringSizeCase(module, fileFace, "wide-257", "WWWWWWWWWWWWWWWW", FontFamily, 257),
            StringSizeCase(module, fileFace, "www-300", "WWWWWWWW", FontFamily, 300),
            StringSizeCase(module, fileFace, "www-512", "WWWWWWWWWWWWWWWW", FontFamily, 512),
        };

        // The metrics the y size is built from, at every size the cases use,
        // over the committed file's typeface: Ascent is negative, Descent
        // positive, Spacing Descent - Ascent, all linear in the size and, at
        // a size at or below zero, the size-1 values.
        var metrics = new List<object>();
        foreach (int size in new[] { 1, 10, 14, 16, 18, 20, 24, 28, 32, 48, 72 })
        {
            using var skFont = new SKFont(fileFace, size);
            SKFontMetrics m = skFont.Metrics;
            metrics.Add(new Dictionary<string, object>
            {
                ["font_size"] = size,
                ["ascent"] = (double)m.Ascent,
                ["descent"] = (double)m.Descent,
                ["top"] = (double)m.Top,
                ["bottom"] = (double)m.Bottom,
                ["x_height"] = (double)m.XHeight,
                ["cap_height"] = (double)m.CapHeight,
                ["spacing"] = (double)skFont.Spacing,
            });
        }

        // The MeasureText probes: the hinted widths the recorded sizes are
        // built from and the unhinted sums the two-step advance rule is read
        // against, over whole strings at the two sizes the cases measure.
        var measure = new List<object>();
        foreach (int size in new[] { 14, 24 })
        {
            using var hinted = new SKFont(fileFace, size);
            using var unhinted = new SKFont(fileFace, size) { Hinting = SKFontHinting.None };
            foreach (string text in new[] { "Hello", "AV", "To", "yo", "We", "AVWA", "WWWW", "iii", "" })
            {
                measure.Add(new Dictionary<string, object>
                {
                    ["font_size"] = size,
                    ["text"] = text,
                    ["width"] = (double)hinted.MeasureText(text),
                    ["unhinted_width"] = (double)unhinted.MeasureText(text),
                });
            }
        }

        // The same two columns over the seven repeated-glyph runs at their own
        // sizes, so each recorded case's width arrives with the unhinted sum
        // the rule is read against beside it.
        var repeated = new (string Text, int Size)[]
        {
            ("cccc", 10), ("UUU", 28), ("???", 16), ("---", 18),
            ("'''", 20), ("A-B-C-D-E", 18), ("EEEE", 72),
        };
        foreach ((string text, int size) in repeated)
        {
            using var hinted = new SKFont(fileFace, size);
            using var unhinted = new SKFont(fileFace, size) { Hinting = SKFontHinting.None };
            measure.Add(new Dictionary<string, object>
            {
                ["font_size"] = size,
                ["text"] = text,
                ["width"] = (double)hinted.MeasureText(text),
                ["unhinted_width"] = (double)unhinted.MeasureText(text),
            });
        }

        // The per-glyph probes: every glyph the recorded case and probe
        // texts name, at all ten sizes the string-size cases use, hinted beside
        // unhinted. The two-step rule string_size implements is that the
        // hinted width is the 26.6 rounding of the scaled advance and then the
        // whole-pixel rounding of that; whole strings only show the rule's
        // sum, this section shows it per glyph and at every size the metrics
        // section records. A single rounding of the unhinted width answers
        // differently at six of the ten sizes, so the section is what tells
        // the two rules apart glyph by glyph.
        var perGlyph = new List<object>();
        // Every glyph the recorded case and probe texts name: "Hello",
        // "One\nTwo\nThree", "a\r\nb", "ab\n", "WWWWWWWWWW", "iii", the seven
        // repeated-glyph runs and the probe texts "AV", "To", "yo", "We",
        // "AVWA", distinct, upper first.
        const string Glyphs = "ABCDUHOVTWEabcehilnorwy?-'";
        foreach (int size in new[] { 10, 14, 16, 18, 20, 24, 28, 32, 48, 72 })
        {
            using var hinted = new SKFont(fileFace, size);
            using var unhinted = new SKFont(fileFace, size) { Hinting = SKFontHinting.None };
            foreach (char glyph in Glyphs.Distinct())
            {
                string text = glyph.ToString();
                perGlyph.Add(new Dictionary<string, object>
                {
                    ["char"] = text,
                    ["font_size"] = size,
                    ["width"] = (double)hinted.MeasureText(text),
                    ["unhinted_width"] = (double)unhinted.MeasureText(text),
                });
            }
        }

        // The kerning scan: every ordered pair of the 52 letters, unhinted,
        // at the size the sum rule is read at — a pair whose combined
        // advance differs from the sum of its halves carries kerning, and
        // string_size's per-glyph sum would need a kerning term for it.
        const string Letters =
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
        var kerningDiffering = new List<object>();
        using (var scan = new SKFont(fileFace, 14) { Hinting = SKFontHinting.None })
        {
            foreach (char first in Letters)
            {
                double firstWidth = (double)scan.MeasureText(first.ToString());
                foreach (char second in Letters)
                {
                    string pair = $"{first}{second}";
                    double combined = (double)scan.MeasureText(pair);
                    double halves = firstWidth + (double)scan.MeasureText(second.ToString());
                    if (Math.Abs(combined - halves) > 1e-3)
                    {
                        kerningDiffering.Add(new Dictionary<string, object>
                        {
                            ["pair"] = pair,
                            ["combined"] = combined,
                            ["halves"] = halves,
                        });
                    }
                }
            }
        }
        var kerning = new Dictionary<string, object>
        {
            ["font_size"] = 14,
            ["letters"] = Letters.Length,
            ["checked"] = Letters.Length * Letters.Length,
            ["differing"] = kerningDiffering.Count,
            ["pairs"] = kerningDiffering,
        };

        // The advance rule past the hinted threshold, recorded as the flip it
        // is: the per-glyph hinted and unhinted `MeasureText` widths at the
        // threshold, the first sizes past it, and the two sizes the cases
        // above carry. The review of 15 December 2026 measured that from 257
        // up the hinted measurement equals the unhinted linear advance, so
        // this section is the recording that says so glyph by glyph: the rule
        // string_size runs past the threshold is read off the pin's own two
        // columns and not off a comment. The glyphs are the cases' own plus a
        // narrow and a round one, so a flip that were W-specific would show.
        var beyondSizes = new[] { 256, 257, 300, 512 };
        var beyondGlyphs = "Wiw".Distinct().ToList();
        var beyondPerGlyph = new List<object>();
        foreach (int size in beyondSizes)
        {
            using var hinted = new SKFont(fileFace, size);
            using var unhinted = new SKFont(fileFace, size) { Hinting = SKFontHinting.None };
            foreach (char glyph in beyondGlyphs)
            {
                string text = glyph.ToString();
                beyondPerGlyph.Add(new Dictionary<string, object>
                {
                    ["char"] = text,
                    ["font_size"] = size,
                    ["width"] = (double)hinted.MeasureText(text),
                    ["unhinted_width"] = (double)unhinted.MeasureText(text),
                });
            }
        }
        var beyond = new Dictionary<string, object>
        {
            ["sizes"] = beyondSizes,
            ["per_glyph"] = beyondPerGlyph,
        };

        return new Dictionary<string, object>
        {
            ["module_family"] = moduleFamily,
            ["font_sha256"] = font["sha256"],
            ["cases"] = cases,
            ["metrics"] = metrics,
            ["measure_text"] = measure,
            ["per_glyph"] = perGlyph,
            ["kerning"] = kerning,
            ["beyond"] = beyond,
        };
    }

    static Dictionary<string, object> StringSizeCase(
        VectorRenderModule module, SKTypeface fileFace,
        string name, string text, string fontName, int fontSize)
    {
        // The pin's own path: 158-175 through the public method.
        module.GetDrawStringSize(text, fontName, fontSize, out double x, out double y);

        // The transcription of 158-175 over the committed file's typeface,
        // which must answer the same numbers on a host whose fontconfig
        // resolves the family to that file.
        string[] lines = text.Replace("\r\n", "\n").Split('\n');
        using var fileFont = new SKFont(fileFace, fontSize);
        float width = 0;
        foreach (string line in lines)
        {
            width = Math.Max(width, fileFont.MeasureText(line));
        }
        double fileX = (int)width;
        double fileY = (int)(fileFont.Metrics.Descent - fileFont.Metrics.Ascent
            + (lines.Length - 1) * fileFont.Spacing);
        if (fileX != x || fileY != y)
        {
            throw new InvalidOperationException(
                $"case {name}: the host's fontconfig resolved {fontName} to a file other than the "
                + $"committed one (pin answered x={x} y={y}, the committed file x={fileX} y={fileY}); "
                + "the recording would name the host's font, not the file both sides name");
        }

        return new Dictionary<string, object>
        {
            ["name"] = name,
            ["text"] = text,
            ["font_name"] = fontName,
            ["font_size"] = fontSize,
            ["x"] = x,
            ["y"] = y,
        };
    }

    /// <summary>
    /// The manager's delegation (314-323): a registered content type answers
    /// what the renderer answers, and an unregistered one answers the zeros
    /// 317-318 initialise them to without reaching any renderer.
    /// </summary>
    static Dictionary<string, object> ManagerDelegation(Shared shared)
    {
        var scene = shared.Helpers.SetupScene("dynatex-manager", UUID.Random(), 1000, 1000);
        var manager = new DynamicTextureModule();
        var renderer = new VectorRenderModule();
        SceneHelpers.SetupSceneModules(scene, TexturesConfig(true, false), manager, renderer);

        manager.GetDrawStringSize("vector", "Hello", FontFamily, 14, out double x, out double y);
        manager.GetDrawStringSize("image", "Hello", FontFamily, 14, out double mx, out double my);
        return new Dictionary<string, object>
        {
            ["vector"] = new Dictionary<string, object> { ["x"] = x, ["y"] = y },
            ["missing_content_type"] = new Dictionary<string, object> { ["x"] = mx, ["y"] = my },
        };
    }

    // ----------------------------------------------------------- reuse cases

    /// <summary>
    /// One scene per case, so no case's cache entries or assets leak into
    /// another's record. Each case drives <c>AddDynamicTextureData</c> through
    /// the real path — the manager, the registered vector renderer, the part
    /// and the asset cache — and records the relations between the random
    /// ids, the face after each call, the reuse cache's keys and count, and
    /// the assets the asset cache holds. <c>ConvertData</c> is called beside
    /// the case to record the render inputs the store gate reads
    /// (<c>IsReuseable</c>, the clamped size, the data length, the normalized
    /// parameters) and the private <c>IsDataSizeReuseable</c> answers for
    /// them.
    /// </summary>
    static List<object> ReuseCases(Shared shared)
    {
        var cases = new List<object>();

        // A detailed 256x256 draw: four edges, a filled rectangle and a
        // filled polygon, well past the 2048-byte discard-level-2 threshold a
        // 256-edge texture carries (156), so the size rule does not gate it.
        const string Detailed =
            "MoveTo 20,20;LineTo 200,20;LineTo 200,200;LineTo 20,200;LineTo 20,20;"
            + "FillRectangle 40,40,80,60;FillPolygon 100,120,150,120,125,170;";
        // The second draw of the expire cases, also detailed.
        const string DetailedB =
            "MoveTo 210,20;LineTo 20,200;LineTo 200,200;FillRectangle 50,50,90,70;";
        // A flat 1024x1024 white clear: the threshold at that edge is 32768
        // bytes and the codestream of a flat image is far below it, so this
        // is the "small image" 153-163 refuses to reuse.
        const string Flat = "MoveTo 0,0;";
        const string FlatParams = "width:1024,height:1024";
        // The Image command's URL is refused or unreachable and drawn as the
        // error box, and 663-667 marks any texture carrying it not reuseable
        // whatever the fetch answers. Port 9 on the loopback answers refused
        // at once, and the default blacklist refuses it before a connect.
        const string WithImage = "MoveTo 10,10;Image 15,16,http://127.0.0.1:9/x.png;";

        cases.Add(RunCase(shared, 0, "reuse-off-two-calls", reuse: false, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: null));
        cases.Add(RunCase(shared, 1, "expire-old-asset-off", reuse: false, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: null,
            secondData: DetailedB));
        cases.Add(RunCase(shared, 2, "reuse-on-hit", reuse: true, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: null));
        cases.Add(RunCase(shared, 3, "reuse-on-mixed-case-params", reuse: true, lowData: false,
            Detailed, "Width:256,height:256", calls: 2, afterCall0: null));
        cases.Add(RunCase(shared, 4, "reuse-on-blend", reuse: true, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: null, blending: true));
        cases.Add(RunCase(shared, 5, "reuse-on-image-command", reuse: true, lowData: false,
            WithImage, "width:256,height:256", calls: 2, afterCall0: null));
        cases.Add(RunCase(shared, 6, "reuse-on-low-data-refused", reuse: true, lowData: false,
            Flat, FlatParams, calls: 2, afterCall0: null));
        cases.Add(RunCase(shared, 7, "reuse-on-expired", reuse: true, lowData: false,
            Detailed, "width:256,height:256", calls: 3, afterCall0: "age-cache-entry"));
        cases.Add(RunCase(shared, 8, "reuse-on-asset-removed", reuse: true, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: "remove-asset"));
        cases.Add(RunCase(shared, 9, "reuse-on-two-keys", reuse: true, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: null,
            secondParams: "height:512,width:256"));
        cases.Add(RunCase(shared, 10, "expire-old-asset-on", reuse: true, lowData: false,
            Detailed, "width:256,height:256", calls: 2, afterCall0: null,
            secondData: DetailedB));
        cases.Add(RunCase(shared, 11, "reuse-on-low-data-stored", reuse: true, lowData: true,
            Flat, FlatParams, calls: 2, afterCall0: null));

        return cases;
    }

    /// <param name="afterCall0">
    /// What the oracle does to the stored entry between the calls:
    /// <c>age-cache-entry</c> sets the item's expiry to the past and forces
    /// the next sweep, <c>remove-asset</c> expires the asset out of the asset
    /// cache while the entry stands, and null leaves both alone.
    /// </param>
    static Dictionary<string, object> RunCase(
        Shared shared, int index, string name, bool reuse, bool lowData, string data, string extraParams,
        int calls, string afterCall0, string secondData = null, string secondParams = null,
        bool blending = false)
    {
        TestsAssetCache cache = shared.Cache;
        // Each case gets its own scene, and RegisterRegionWithGrid refuses two
        // regions at one location (Scene.cs 2416-2426), so the cases are
        // spaced a region apart on the grid: the manager scene sits at
        // (1000, 1000) and case i at (1000 + 512 * (i + 1), 1000).
        var scene = shared.Helpers.SetupScene($"dynatex-{name}", UUID.Random(), 1000u + 512u * (uint)(index + 1), 1000);
        var manager = new DynamicTextureModule();
        var renderer = new VectorRenderModule();
        SceneHelpers.SetupSceneModules(scene, TexturesConfig(reuse, lowData), manager, renderer);
        var group = SceneHelpers.AddSceneObject(scene, $"dynatex-{name}", UUID.Random());
        SceneObjectPart prim = group.RootPart;

        var scenario = new Dictionary<string, object>
        {
            ["name"] = name,
            ["scene"] = new Dictionary<string, object>
            {
                ["reuse_textures"] = reuse,
                ["reuse_low_data_textures"] = lowData,
            },
            ["manager_flags"] = ModuleFlags(manager),
            ["manager_registered"] = scene.RequestModuleInterface<IDynamicTextureManager>() != null,
            ["after_call0"] = afterCall0,
        };

        // The render inputs the gate reads, from the pin's own ConvertData —
        // the call AsyncConvertData makes (145-156) — and the private size
        // rule's answer for them.
        IDynamicTexture texture = renderer.ConvertData(data, extraParams);
        if (texture == null)
        {
            throw new InvalidOperationException($"case {name}: ConvertData answered null");
        }
        scenario["convert_data"] = new Dictionary<string, object>
        {
            ["is_reusable"] = texture.IsReuseable,
            ["width"] = texture.Size.Width,
            ["height"] = texture.Size.Height,
            ["data_len"] = texture.Data?.Length ?? 0,
            ["input_commands_matches_data"] = texture.InputCommands == data,
            ["input_params"] = texture.InputParams,
        };
        bool sizeReuse = (bool)typeof(DynamicTextureModule)
            .GetMethod("IsDataSizeReuseable", BindingFlags.Instance | BindingFlags.NonPublic)!
            .Invoke(manager, new object[] { texture });
        scenario["size_reuse"] = new Dictionary<string, object>
        {
            ["width"] = texture.Size.Width,
            ["height"] = texture.Size.Height,
            ["data_len"] = texture.Data?.Length ?? 0,
            ["result"] = sizeReuse,
        };
        // The private key builder, which is the lookup key 263 asks for.
        scenario["generated_key"] = (string)typeof(DynamicTextureModule)
            .GetMethod("GenerateReusableTextureKey", BindingFlags.Instance | BindingFlags.NonPublic)!
            .Invoke(manager, new object[] { data, extraParams });

        var callLogs = new List<object>();
        var returned = new List<UUID>();
        for (int call = 0; call < calls; call++)
        {
            if (call == 1 && afterCall0 != null)
            {
                ApplyBetweenCalls(name, manager, cache, returned[0], afterCall0);
            }

            string callData = call >= 1 && secondData != null ? secondData : data;
            string callParams = call >= 1 && secondParams != null ? secondParams : extraParams;
            UUID id = default;
            string error = null;
            try
            {
                id = manager.AddDynamicTextureData(
                    scene.RegionInfo.RegionID, prim.UUID, "vector", callData, callParams,
                    blending, 3, 255, -1);
            }
            catch (Exception e)
            {
                // The pin's blend path decodes the J2K codestream Draw just
                // produced with SKBitmap.Decode (BlendTextures 554), and
                // SkiaSharp carries no JPEG2000 decoder, so a call whose face
                // resolves to an asset throws before any store runs. The
                // recording carries the exception instead of an id;
                // docs/found/Q607.md and TB390 name it.
                error = $"{e.GetType().FullName}: {e.Message}";
            }
            returned.Add(id);

            UUID face = prim.Shape.Textures.DefaultTexture.TextureID;
            var log = new Dictionary<string, object>
            {
                ["data"] = callData,
                ["extra_params"] = callParams,
                ["blending"] = blending,
                ["disp"] = 3,
                ["alpha"] = 255,
                ["face"] = -1,
                ["face_after_zero"] = face == UUID.Zero,
            };
            if (error != null)
            {
                log["threw"] = true;
                log["error"] = error;
            }
            else
            {
                log["returned_zero"] = id == UUID.Zero;
                log["returned_equals_first_returned"] = call == 0 ? null : id == returned[0];
                log["face_after_equals_returned"] = id != UUID.Zero && face == id;
                log["face_after_equals_first_returned"] = call == 0 ? null : face == returned[0];
            }
            var reuseCache = ReuseCacheOf(manager);
            log["cache_count"] = reuseCache.Count;
            log["cache_keys"] = CacheKeys(reuseCache);
            log["assets"] = AssetFacts(cache, returned);
            callLogs.Add(log);
        }
        scenario["calls"] = callLogs;
        return scenario;
    }

    static void ApplyBetweenCalls(string name, DynamicTextureModule manager,
        TestsAssetCache cache, UUID firstReturned, string action)
    {
        var reuseCache = ReuseCacheOf(manager);
        switch (action)
        {
            case "age-cache-entry":
                {
                    // The 24-hour expiry cannot wait 24 hours: the stored
                    // item's expiry goes to the past and the sweep clock goes
                    // with it, so the next Get runs the sweep 483-537 does.
                    CacheItemBase item = LookupItem(reuseCache, null)
                        ?? throw new InvalidOperationException($"case {name}: nothing stored to age");
                    item.expires = DateTime.UtcNow.AddSeconds(-1);
                    typeof(Cache).GetField("m_nextExpire", BindingFlags.Instance | BindingFlags.NonPublic)!
                        .SetValue(reuseCache, DateTime.MinValue);
                    break;
                }
            case "remove-asset":
                // 266-275: a cached uuid whose asset is gone is invalidated
                // and the texture regenerated.
                cache.Expire(firstReturned.ToString());
                break;
            default:
                throw new InvalidOperationException($"case {name}: unknown between-call action {action}");
        }
    }

    static Dictionary<string, object> AssetFacts(TestsAssetCache cache, List<UUID> returned)
    {
        var assets = new Dictionary<string, object>();
        for (int i = 0; i < returned.Count; i++)
        {
            UUID id = returned[i];
            if (id == UUID.Zero)
            {
                assets[$"call{i}"] = new Dictionary<string, object> { ["present"] = false };
                continue;
            }
            AssetBase asset = cache.GetCached(id.ToString());
            assets[$"call{i}"] = asset == null
                ? new Dictionary<string, object> { ["present"] = false }
                : new Dictionary<string, object>
                {
                    ["present"] = true,
                    ["local"] = asset.Local,
                    ["temporary"] = asset.Temporary,
                    ["type"] = (int)asset.Type,
                    ["description"] = asset.Description,
                    ["name_prefix"] = asset.Name.StartsWith("DynamicImage") ? "DynamicImage" : asset.Name,
                    ["data_len"] = asset.Data?.Length ?? 0,
                };
        }
        return assets;
    }

    // ----------------------------------------------------------- reflection

    static Cache ReuseCacheOf(DynamicTextureModule module) =>
        (Cache)typeof(DynamicTextureModule)
            .GetField("m_reuseableDynamicTextures", BindingFlags.Instance | BindingFlags.NonPublic)!
            .GetValue(module)!;

    static T ReadField<T>(object target, string field) =>
        (T)typeof(Cache).GetField(field, BindingFlags.Instance | BindingFlags.NonPublic)!.GetValue(target)!;

    /// <summary>The stored keys, sorted so the recording is deterministic.</summary>
    static List<string> CacheKeys(Cache cache)
    {
        var index = (System.Collections.IList)typeof(Cache)
            .GetField("m_Index", BindingFlags.Instance | BindingFlags.NonPublic)!
            .GetValue(cache)!;
        var keys = new List<string>();
        foreach (CacheItemBase item in index)
        {
            keys.Add(item.uuid);
        }
        keys.Sort(StringComparer.Ordinal);
        return keys;
    }

    /// <summary>
    /// The stored item under a key, or under the only key when it is null
    /// (the aging case runs before a second key exists).
    /// </summary>
    static CacheItemBase LookupItem(Cache cache, string key)
    {
        var lookup = (System.Collections.IDictionary)typeof(Cache)
            .GetField("m_Lookup", BindingFlags.Instance | BindingFlags.NonPublic)!
            .GetValue(cache)!;
        if (key != null)
        {
            return lookup.Contains(key) ? (CacheItemBase)lookup[key] : null;
        }
        // m_Lookup is a Dictionary (Cache.cs 206): its Keys is a
        // KeyCollection, which is an ICollection but not an IList, so the
        // single key is enumerated rather than indexed.
        string only = null;
        foreach (object k in lookup.Keys)
        {
            if (only != null)
            {
                return null;
            }
            only = k as string;
        }
        return only != null ? (CacheItemBase)lookup[only] : null;
    }
}