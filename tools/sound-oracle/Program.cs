// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Records what Q610 (P5.72), Q612 (P5.73) and Q613 (P5.73a) compare against,
// from the pinned Tranquillity sources: the sound geometry
// `SoundModule.TriggerSound` and `SoundModule.TriggerSoundLimited` decide
// with, the gain `TriggerSoundLimited` scales, the `[Sounds]` values
// `SoundModule.Initialise` reads, the `SoundTrigger` datagram
// `LLClientView.SendTriggeredSound` writes, the `AttachedSound` and
// `PreloadSound` datagrams `LLClientView.SendPlayAttachedSound` and
// `SendPreLoadSound` write, the `PreloadSound` radius arithmetic, and the
// null-group throw `PlayAttachedSound` 136 makes.
//
//   Source/OpenSim.Region.CoreModules/World/Sound/SoundModule.cs
//     (Initialise 64-80, PlayAttachedSound 122-160 with its null-group check
//      135-137, StopSound 260-273, PreloadSound 275-313 with the
//      `radius *= 4.0f * radius` at 287 and 307 and the strict less-than at
//      290 and 310, SetSoundQueueing 456-460, TriggerSound 163-209,
//      TriggerSoundLimited 427-454, gain scale 447 and 452)
//   Source/OpenSim.Framework/Util.cs (GetDistanceTo 281-284, IsInsideBox 1622-1626)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendPreLoadSound 3291-3304, SendPlayAttachedSound 3306-3318,
//      SendTriggeredSound 3327-3339, HandleSoundTrigger 9516-9525)
//   Source/OpenSim.Region.Framework/Scenes/EntityBase.cs (IsDeleted 90)
//   OpenMetaverse/_Packets_.cs (SoundTriggerPacket 82746, its two
//     ToBytes overloads 82799 and 82863)
//   OpenMetaverse.Types/Vector3.cs (Distance 717, DistanceSquared 723)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//
//   cargo xtask sound generate   writes fixtures/sound/geometry.json
//   cargo xtask sound verify     rebuilds it and requires the same bytes

using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Sound;

namespace Ferroan.SoundOracle;

static class Program
{
    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: SoundOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TextWriter report = Console.Out;
        try
        {
            Console.SetOut(TextWriter.Null);
            JsonObject document = Capture();
            Console.SetOut(report);
            document["revision"] = args[3];
            string json = document.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n";
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "geometry.json"), json, args[0]);
            Console.WriteLine("sound oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine("sound oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
            return 1;
        }
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
            File.WriteAllText(path, text, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != text)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
    }

    /// <summary>One vector pair and the pinned answer, as f32 bits.</summary>
    static JsonObject Pair(string name, double[] a, double[] b, float value) => new()
    {
        ["name"] = name,
        ["a"] = Vector(a),
        ["b"] = Vector(b),
        ["bits"] = Bits(value),
    };

    static JsonArray Vector(double[] v)
    {
        var array = new JsonArray();
        foreach (double item in v)
            array.Add(item);
        return array;
    }

    /// <summary>
    /// The IEEE-754 single-precision bits, as eight lowercase hex digits. A
    /// decimal would not say whether the pin narrowed once or twice.
    /// </summary>
    static string Bits(float value) =>
        BitConverter.SingleToUInt32Bits(value).ToString("x8", CultureInfo.InvariantCulture);

    static JsonObject Capture()
    {
        var document = new JsonObject();
        document["geometry"] = Geometry();
        document["gain_scale"] = GainScale();
        document["max_distance"] = MaxDistance();
        document["sound_trigger_packet"] = Packets();
        document["sound_flags"] = SoundFlags();
        document["volume_clamp"] = VolumeClamp();
        document["gain_change_packet"] = GainChangePackets();
        document["attachment_points"] = AttachmentPoints();
        document["utils_clamp_overloads"] = UtilsClampOverloads();
        document["attached_sound_packet"] = AttachedSoundPackets();
        document["preload_sound_packet"] = PreloadSoundPackets();
        document["preload_radius"] = PreloadRadius();
        document["null_group_throw"] = NullGroupThrow();
        return document;
    }

    // -----------------------------------------------------------------------
    // Geometry
    // -----------------------------------------------------------------------

    /// <summary>
    /// The four expressions the two sound methods decide with. Every case is a
    /// boundary the row names or a value where the pin's precision choice
    /// shows: <c>DistanceSquared</c> is all <c>float</c>, <c>Distance</c> is
    /// <c>(float)Math.Sqrt</c> of that, and <c>GetDistanceTo</c> widens the
    /// result to a <c>double</c> that only ever holds a <c>float</c>.
    /// </summary>
    static JsonObject Geometry()
    {
        // (name, a, b) triples. The first four are the delivery boundary at
        // MaxDistance 100: exactly at it, one ulp inside, one ulp outside, and
        // the same distance spread over three axes.
        var pairs = new (string Name, double[] A, double[] B)[]
        {
            ("at-the-radius", [0, 0, 0], [100, 0, 0]),
            ("just-inside", [0, 0, 0], [99.99999, 0, 0]),
            ("just-outside", [0, 0, 0], [100.00001, 0, 0]),
            ("diagonal-100", [0, 0, 0], [50, 86.60254, 0]),
            ("zero", [12.5, -3.25, 7], [12.5, -3.25, 7]),
            ("axis-y", [1, 2, 3], [1, 42.5, 3]),
            ("axis-z", [1, 2, 3], [1, 2, -9.75]),
            ("all-axes", [-4.5, 6.25, -0.125], [4.5, -6.25, 0.125]),
            ("mixed-sign", [-100, 0, 0], [0, 0, 100]),
            ("float-square-differs", [0, 0, 0], [33.3, 0, 0]),
            ("small-square-differs", [0, 0, 0], [0.1, 0, 0]),
            ("large-square", [0, 0, 0], [16777216, 0, 0]),
            ("beyond-float-precision", [0, 0, 0], [1e7, 0, 0]),
            ("sqrt-boundary", [0, 0, 0], [3, 4, 0]),
            ("sqrt-not-exact", [0, 0, 0], [2, 0, 0]),
            ("sqrt-cube-root", [0, 0, 0], [7, 7, 7]),
            ("tiny", [0, 0, 0], [1e-7f, 0, 0]),
            ("region-scale", [128, 256, 30], [128.5, 256.5, 30.25]),
            ("negative-radius-side", [-100, -100, -100], [0, 0, 0]),
            // Two pairs whose float answers a double port does not give.
            // `float-difference` subtracts two floats and keeps a difference the
            // float cannot hold exactly, so widening the subtraction moves the
            // sum; `double-rounded-square` subtracts in float and then squares
            // and sums in double, which double-rounds. A port that widens either
            // step lands on the other number here.
            ("float-difference",
                [32.4142951965332, 134.27330017089844, -143.88449096679688],
                [-86.89260864257812, -175.3514862060547, 180.71063232421875]),
            ("double-rounded-square",
                [72.98295593261719, 142.63467407226562, -140.15687561035156],
                [137.8548126220703, 123.4599838256836, -88.55558013916016]),
        };

        var squared = new JsonArray();
        var distance = new JsonArray();
        var widened = new JsonArray();
        foreach ((string name, double[] a, double[] b) in pairs)
        {
            Vector3 va = new((float)a[0], (float)a[1], (float)a[2]);
            Vector3 vb = new((float)b[0], (float)b[1], (float)b[2]);
            float d2 = Vector3.DistanceSquared(va, vb);
            float d = Vector3.Distance(va, vb);
            double widenedValue = Util.GetDistanceTo(va, vb);
            squared.Add(Pair(name, a, b, d2));
            distance.Add(Pair(name, a, b, d));
            widened.Add(Pair(name, a, b, (float)widenedValue));
            if (widenedValue != d)
                throw new InvalidOperationException(name + ": GetDistanceTo is not Distance widened");
        }

        // IsInsideBox is inclusive on all six faces, so each face is probed
        // from inside, on, and one float step outside.
        var boxes = new JsonArray();
        double[] min = [-10, -20.5, -0.5];
        double[] max = [10, 20.5, 0.5];
        var insides = new (string Name, double[] V)[]
        {
            ("centre", [0, 0, 0]),
            ("on-min-x", [-10, 0, 0]),
            ("on-min-y", [0, -20.5, 0]),
            ("on-min-z", [0, 0, -0.5]),
            ("on-max-x", [10, 0, 0]),
            ("on-max-y", [0, 20.5, 0]),
            ("on-max-z", [0, 0, 0.5]),
            ("on-every-min", [-10, -20.5, -0.5]),
            ("on-every-max", [10, 20.5, 0.5]),
            ("inside", [9.999999, 20.499999, 0.499999]),
        };
        foreach ((string name, double[] v) in insides)
        {
            boxes.Add(BoxCase(name, v, min, max));
        }
        var step = 1e-6;
        var outsides = new (string Name, double[] V)[]
        {
            ("below-min-x", [-10 - step, 0, 0]),
            ("below-min-y", [0, -20.5 - step, 0]),
            ("below-min-z", [0, 0, -0.5 - step]),
            ("above-max-x", [10 + step, 0, 0]),
            ("above-max-y", [0, 20.5 + step, 0]),
            ("above-max-z", [0, 0, 0.5 + step]),
            ("far-outside", [1000, -1000, 1000]),
        };
        foreach ((string name, double[] v) in outsides)
        {
            boxes.Add(BoxCase(name, v, min, max));
        }
        // A degenerate box is a point: only that exact position is inside.
        boxes.Add(BoxCase("degenerate-point", [5, 5, 5], [5, 5, 5], [5, 5, 5]));
        boxes.Add(BoxCase("degenerate-near", [5, 5, 5 + 1e-7], [5, 5, 5], [5, 5, 5]));
        // Reversed limits contain nothing, the pin included.
        boxes.Add(BoxCase("reversed", [0, 0, 0], [10, 10, 10], [-10, -10, -10]));

        var geometry = new JsonObject
        {
            ["distance_squared"] = squared,
            ["distance"] = distance,
            ["get_distance_to"] = widened,
            ["is_inside_box"] = boxes,
        };
        return geometry;
    }

    static JsonObject BoxCase(string name, double[] v, double[] min, double[] max) => new()
    {
        ["name"] = name,
        ["v"] = Vector(v),
        ["min"] = Vector(min),
        ["max"] = Vector(max),
        ["value"] = Util.IsInsideBox(new((float)v[0], (float)v[1], (float)v[2]),
            new((float)min[0], (float)min[1], (float)min[2]),
            new((float)max[0], (float)max[1], (float)max[2])),
    };

    // -----------------------------------------------------------------------
    // [Sounds]
    // -----------------------------------------------------------------------

    /// <summary>
    /// <c>SoundModule.Initialise</c> run on the ini shapes. The first six are
    /// the section shapes Q610 recorded: the no-section case, where the module
    /// is on and <c>MaxDistance</c> is 100; the shipped block; a custom
    /// distance; the block with the distance key removed; the block with no
    /// <c>Module</c> key at all; and the one P5.73a ports — another module's
    /// name leaves the module off while its own <c>MaxDistance</c> still
    /// reads. The fifteen value shapes after them are the non-finite and junk
    /// spellings the round's review measured (<c>docs/found/Q610.md</c> F8),
    /// then D243's comma family and trim axis, routed to P5.73a and measured
    /// here on the pin's own <c>GetFloat</c>, each recording the value its ini
    /// carried so the region's reader replays the whole table from this
    /// fixture. The last four are the <c>Module</c> key's own trim spellings,
    /// measured the same way, so the gate Q613 ports trims against the
    /// measured set and not a reading of Nini's sources.
    /// </summary>
    static JsonObject MaxDistance()
    {
        string module = Path.GetFileName(typeof(SoundModule).Assembly.Location) + ":SoundModule";
        var document = new JsonObject { ["module_name"] = module };
        string scratch = Path.Combine(AppContext.BaseDirectory, "sound-ini");
        Directory.CreateDirectory(scratch);

        // Every entry also records the `Module` key exactly as the ini
        // carried it — `null` where the key is absent — so the region's gate
        // reader replays the recorded `enabled` answers off the fixture
        // instead of off a second copy of these literals.
        string other = "OpenSim.Region.CoreModules.dll:OtherModule";
        var noSection = Initialise(scratch, "no-section.ini", "", module);
        noSection["module_value"] = null;
        document["no_section"] = noSection;
        var shipped = Initialise(scratch, "shipped.ini",
            "[Sounds]\n    Module = " + module + "\n    MaxDistance = 100.0\n", module);
        shipped["module_value"] = module;
        document["shipped_shape"] = shipped;
        var custom = Initialise(scratch, "custom.ini",
            "[Sounds]\n    Module = " + module + "\n    MaxDistance = 42.5\n", module);
        custom["module_value"] = module;
        document["custom_distance"] = custom;
        var noKey = Initialise(scratch, "no-key.ini",
            "[Sounds]\n    Module = " + module + "\n", module);
        noKey["module_value"] = module;
        document["no_max_distance_key"] = noKey;
        var otherAnswer = Initialise(scratch, "other.ini",
            "[Sounds]\n    Module = " + other + "\n    MaxDistance = 25.0\n",
            module);
        otherAnswer["module_value"] = other;
        document["other_module"] = otherAnswer;
        var defaultName = Initialise(scratch, "default.ini",
            "[Sounds]\n    MaxDistance = 100.0\n", module);
        defaultName["module_value"] = null;
        document["default_module_name"] = defaultName;

        // What Nini's GetFloat answers versus what it throws on, measured on
        // the pin's own Initialise: the Infinity family, NaN and the
        // overflowing literal run as the non-finite floats they spell, while
        // the bare inf family, garbage, an empty value, whitespace and a
        // double-formatted literal throw FormatException. The case and sign
        // variants of the thrown tokens are recorded beside the spellings the
        // probe ran, so the reader's refusals rest on recorded answers.
        (string name, string value)[] values =
        {
            ("garbage", "abc"),
            ("infinity", "Infinity"),
            ("negative_infinity", "-Infinity"),
            ("nan", "NaN"),
            ("lowercase_nan", "nan"),
            ("out_of_range", "1E+40"),
            ("lowercase_exponent", "1e40"),
            ("lowercase_infinity", "infinity"),
            ("bare_inf", "inf"),
            ("plus_inf", "+inf"),
            ("minus_inf", "-inf"),
            ("upper_inf", "INF"),
            ("empty", ""),
            ("whitespace", "   "),
            ("double_formatted", "100.0d"),
            // D243's comma family, routed to P5.73a: the seven spellings the
            // decision measured, the leading-separator throw, and the four it
            // left unmeasured (`1,2,3`, a bare `,`, `1,,` and a comma inside
            // an exponent), so the fixture carries the whole table the
            // reader must match instead of the eight bounds alone. The last
            // two bound where a separator is allowed: `1e1,0` throws, so the
            // question is the domain, and a comma after the decimal point and
            // one inside the integer part before an exponent say whether the
            // domain is the integer part alone.
            ("comma_thousands", "1,000"),
            ("comma_decimal", "1,000.5"),
            ("comma_short", "1,5"),
            ("comma_two_digits", "1,00"),
            ("comma_double_separator", "1,,024"),
            ("comma_grouped_large", "10,00,000"),
            ("comma_trailing", "1,"),
            ("comma_leading", ",5"),
            ("comma_repeated", "1,2,3"),
            ("comma_bare", ","),
            ("comma_empty_middle", "1,,"),
            ("comma_in_exponent", "1e1,0"),
            ("comma_after_decimal", "1.5,5"),
            ("comma_before_exponent", "1,5e3"),
            // D243's trim axis, measured here for the float path: the white
            // set the decision recorded for the integer path is U+0009-U+000D,
            // U+0020 and trailing NULs, and these spellings around a number
            // are what the pin's `GetFloat` and the reader's `str::trim()`
            // each do with them. The en space stands for the Unicode
            // whitespace `str::trim()` trims and the .NET float parser's
            // narrower set may not. The first round measured NBSP, NUL, TAB
            // and EN SPACE on one side each; the second round completes both
            // edges \u2014 the leading space and vertical tab the decision's set
            // claims, the NEL both .NET's `IsWhiteSpace` and D243's set
            // disagree about, and the en space and NEL on the trailing side,
            // which tells the Nini reader's own trim apart from the parser's.
            ("nbsp_prefix", "\u00a042.5"),
            ("nbsp_suffix", "42.5\u00a0"),
            ("nul_suffix", "42.5\u0000"),
            ("nul_prefix", "\u000042.5"),
            ("tab_prefix", "\t42.5"),
            ("tab_suffix", "42.5\t"),
            ("en_space_prefix", "\u200242.5"),
            ("en_space_suffix", "42.5\u2002"),
            ("leading_space", " 42.5"),
            ("vt_prefix", "\u000b42.5"),
            ("nel_prefix", "\u008542.5"),
            ("nel_suffix", "42.5\u0085"),
        };
        foreach (var (name, value) in values)
        {
            var answer = Initialise(scratch, name + ".ini",
                "[Sounds]\n    Module = " + module + "\n    MaxDistance = " + value + "\n",
                module);
            answer["value"] = value;
            // Every value shape carries the shipped module name, so its
            // `enabled` answer is the gate's `true` beside the distance.
            answer["module_value"] = module;
            document[name] = answer;
        }

        // Q613's gate: the `Module` key's own trim spellings, measured the
        // way D243 routed the `MaxDistance` ones. Each records whether the
        // pin's string comparison still answers enabled, so the gate reader's
        // trim set is the measured set and not a reading of Nini's sources.
        // The comparison runs on the reader's own value with no float parser
        // behind it, so these shapes say what the ini reader trims on its
        // own: the en space suffix is the one that tells Nini's trailing
        // trim apart from the parser's, since the `MaxDistance` en space
        // suffix can be answered by either layer.
        // Each variant is one string used twice \u2014 in the ini text and in the
        // recorded `module_value` \u2014 so the recorded input cannot drift from
        // the input the pin ran.
        string nbspSuffix = module + "\u00a0";
        string nulSuffix = module + "\u0000";
        string tabPrefix = "\t" + module;
        string nbspPrefix = "\u00a0" + module;
        string enSpaceSuffix = module + "\u2002";
        var moduleNbsp = Initialise(scratch, "module-nbsp.ini",
            "[Sounds]\n    Module = " + nbspSuffix + "\n    MaxDistance = 100.0\n", module);
        moduleNbsp["module_value"] = nbspSuffix;
        document["module_nbsp_suffix"] = moduleNbsp;
        var moduleNul = Initialise(scratch, "module-nul.ini",
            "[Sounds]\n    Module = " + nulSuffix + "\n    MaxDistance = 100.0\n", module);
        moduleNul["module_value"] = nulSuffix;
        document["module_nul_suffix"] = moduleNul;
        var moduleTab = Initialise(scratch, "module-tab.ini",
            "[Sounds]\n    Module = " + tabPrefix + "\n    MaxDistance = 100.0\n", module);
        moduleTab["module_value"] = tabPrefix;
        document["module_tab_prefix"] = moduleTab;
        var moduleNbspPre = Initialise(scratch, "module-nbsp-prefix.ini",
            "[Sounds]\n    Module = " + nbspPrefix + "\n    MaxDistance = 100.0\n", module);
        moduleNbspPre["module_value"] = nbspPrefix;
        document["module_nbsp_prefix"] = moduleNbspPre;
        var moduleEnSpace = Initialise(scratch, "module-en-space.ini",
            "[Sounds]\n    Module = " + enSpaceSuffix + "\n    MaxDistance = 100.0\n", module);
        moduleEnSpace["module_value"] = enSpaceSuffix;
        document["module_en_space_suffix"] = moduleEnSpace;
        return document;
    }

    static JsonObject Initialise(string directory, string file, string text, string module)
    {
        string path = Path.Combine(directory, file);
        File.WriteAllText(path, text, new UTF8Encoding(false));
        var answer = new JsonObject { ["threw"] = false };
        try
        {
            IConfigSource source = new IniConfigSource(path);
            var sound = new SoundModule();
            sound.Initialise(source);
            answer["enabled"] = sound.Enabled;
            answer["max_distance"] = sound.MaxDistance.ToString("R", CultureInfo.InvariantCulture);
            answer["max_distance_bits"] = Bits(sound.MaxDistance);
        }
        catch (Exception exception)
        {
            // Nini's GetFloat throws FormatException on the shapes the region's
            // reader must refuse with it; the type and the message are recorded
            // so the refusal table is the pin's own answer and not a guess.
            answer["threw"] = true;
            answer["exception"] = exception.GetType().FullName;
            answer["message"] = exception.Message;
        }
        // What the pin compares the key against. Recorded so a reader can
        // see why `other_module` and `default_module_name` answer as they do.
        answer["compared_with"] = module;
        return answer;
    }

    // -----------------------------------------------------------------------
    // The limited sound's gain
    // -----------------------------------------------------------------------

    /// <summary>
    /// <c>TriggerSoundLimited</c> 447 and 452: the gain the packet carries is
    /// <c>(float)(volume * ((MaxDistance - dis) / MaxDistance))</c>. <c>volume</c>
    /// and <c>dis</c> are <c>double</c>s (428, 438) and <c>MaxDistance</c> is a
    /// <c>float</c> property (60), so C# promotes the limit and does the
    /// subtraction, the division and the product in double, narrowing once at the
    /// packet. <c>all_float_bits</c> records the same line ported in single
    /// precision throughout, which is what a reader of 447 is most likely to
    /// write; the section throws unless at least one case tells the two apart, so
    /// the recording cannot go vacuous. Every case is one the 440 guard lets
    /// through, that is <c>0 &lt;= dis &lt;= MaxDistance</c>.
    /// </summary>
    static JsonArray GainScale()
    {
        // (name, volume, dis, MaxDistance). The first five walk one volume out
        // from the centre of a region to its limit, the next four are volumes a
        // script can send, and the last four are limits and distances where the
        // promotion shows.
        var cases = new (string Name, double Volume, double Dis, float Max)[]
        {
            ("none-of-the-limit", 0.8, 0.0, 100.0f),
            ("a-fifth-of-the-limit", 0.8, 20.0, 100.0f),
            ("half-the-limit", 0.8, 50.0, 100.0f),
            ("at-the-limit", 0.8, 100.0, 100.0f),
            ("just-inside-the-limit", 0.8, 99.99999, 100.0f),
            ("volume-of-one", 1.0, 0.1, 100.0f),
            ("volume-of-zero", 0.0, 10.0, 100.0f),
            ("shipped-default", 0.5, 33.3, 100.0f),
            ("distance-a-float-cannot-hold", 0.6, 72.98295593261719, 100.0f),
            ("custom-ini-limit", 0.9, 10.0, 42.5f),
            ("fractional-limit", 0.85, 180.71063232421875, 200.0f),
            ("wide-limit", 0.75, 182.6251625737574, 256.0f),
            ("tiny-distance", 0.33, 1e-7, 200.0f),
        };

        var recorded = new JsonArray();
        bool anyDiffer = false;
        foreach ((string name, double volume, double dis, float max) in cases)
        {
            if (dis < 0 || dis > max)
                throw new InvalidOperationException(name + ": the 440 guard refuses this case");

            // 447 with the pin's own types: the float limit promotes, so all
            // three steps are double, and 452 narrows the product once.
            double thisSpGain = volume * ((max - dis) / max);
            float gain = (float)thisSpGain;

            // The same line with every step single precision.
            float allFloat = (float)volume * ((max - (float)dis) / max);

            if (gain != allFloat)
                anyDiffer = true;
            recorded.Add(new JsonObject
            {
                ["name"] = name,
                ["volume"] = volume.ToString("R", CultureInfo.InvariantCulture),
                ["dis"] = dis.ToString("R", CultureInfo.InvariantCulture),
                ["max_distance"] = max.ToString("R", CultureInfo.InvariantCulture),
                ["max_distance_bits"] = Bits(max),
                ["gain"] = thisSpGain.ToString("R", CultureInfo.InvariantCulture),
                ["gain_bits"] = Bits(gain),
                ["all_float_bits"] = Bits(allFloat),
            });
        }
        if (!anyDiffer)
            throw new InvalidOperationException(
                "gain_scale: no case tells a float port from the pin's double one");
        return recorded;
    }

    // -----------------------------------------------------------------------
    // The SoundTrigger datagram
    // -----------------------------------------------------------------------

    /// <summary>
    /// The packet <c>LLClientView.SendTriggeredSound</c> builds, filled with
    /// field values that all differ, so a sender that swaps two of them lands
    /// on different bytes. <c>payload_hex</c> is everything <c>ToBytes</c>
    /// writes after the six-byte header: the message number and the block.
    /// </summary>
    static JsonArray Packets()
    {
        var cases = new JsonArray();
        cases.Add(PacketCase(
            "trigger-sound",
            new UUID("11111111-2222-3333-4444-555555555555"),
            new UUID("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"),
            new UUID("12345678-9abc-def0-1234-56789abcdeff"),
            new UUID("ffffffff-eeee-dddd-cccc-bbbbbbbbbbbb"),
            0x0000_0102_0000_0003UL,
            new Vector3(1.25f, -2.5f, 130.0625f),
            0.75f));
        cases.Add(PacketCase(
            "limited-sound",
            UUID.Zero,
            UUID.Zero,
            new UUID("00000000-0000-0000-0000-000000000001"),
            new UUID("00000000-0000-0000-0000-000000000002"),
            256000UL << 32 | 256256UL,
            new Vector3(-0.0f, 0.0f, -0.0f),
            0.0f));
        cases.Add(PacketCase(
            "gain-one",
            new UUID("deadbeef-dead-beef-dead-beefdeadbeef"),
            new UUID("cafe0000-0000-0000-0000-000000000000"),
            new UUID("00000000-0000-0000-0000-000000000003"),
            new UUID("00000000-0000-0000-0000-000000000004"),
            ulong.MaxValue,
            new Vector3(float.MaxValue, float.MinValue, 3.4e38f),
            1.0f));
        return cases;
    }

    static JsonObject PacketCase(
        string name,
        UUID soundId,
        UUID ownerId,
        UUID objectId,
        UUID parentId,
        ulong handle,
        Vector3 position,
        float gain)
    {
        var packet = new SoundTriggerPacket();
        packet.Header.Sequence = 1;
        packet.SoundData.SoundID = soundId;
        packet.SoundData.OwnerID = ownerId;
        packet.SoundData.ObjectID = objectId;
        packet.SoundData.ParentID = parentId;
        packet.SoundData.Handle = handle;
        packet.SoundData.Position = position;
        packet.SoundData.Gain = gain;

        byte[] bytes = packet.ToBytes();
        // The header is six bytes — flags, the big-endian sequence and the
        // extra length (docs/PROTOCOL.md) — and the message number and the
        // block follow it. The committed fixture is 6 + 1 + 88 = 95 bytes.
        const int header = 6;
        var payload = new byte[bytes.Length - header];
        Array.Copy(bytes, header, payload, 0, payload.Length);
        if (bytes.Length != header + 1 + packet.SoundData.Length)
            throw new InvalidOperationException(name + ": unexpected datagram length");

        return new JsonObject
        {
            ["name"] = name,
            ["sound_id"] = soundId.ToString(),
            ["owner_id"] = ownerId.ToString(),
            ["object_id"] = objectId.ToString(),
            ["parent_id"] = parentId.ToString(),
            ["handle"] = handle.ToString(CultureInfo.InvariantCulture),
            ["position"] = Vector([position.X, position.Y, position.Z]),
            ["gain"] = gain.ToString("R", CultureInfo.InvariantCulture),
            ["gain_bits"] = Bits(gain),
            ["length"] = bytes.Length,
            ["flags"] = bytes[0],
            ["reliable"] = packet.Header.Reliable,
            ["zerocoded"] = packet.Header.Zerocoded,
            ["payload_hex"] = Convert.ToHexString(payload).ToLowerInvariant(),
        };
    }

    // -----------------------------------------------------------------------
    // Q612 — P5.73, Loop sound and gain change
    // -----------------------------------------------------------------------

    /// <summary>
    /// The bits of a <c>double</c>, in sixteen lowercase hex digits. The
    /// clamps below answer values a decimal would round: a NaN keeps its
    /// payload and a subnormal keeps its exponent, so the pattern is the
    /// answer.
    /// </summary>
    static string Bits64(double value) =>
        BitConverter.DoubleToInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);

    /// <summary>
    /// <c>SoundModule.SoundFlags</c> (<c>SoundModule.cs</c> 46–56), the eight
    /// names the pin's own enum carries and its underlying type.
    /// <c>LoopSound</c> 329–336 writes <c>LOOP</c>, <c>SYNC_MASTER</c>,
    /// <c>SYNC_SLAVE</c> and <c>QUEUE</c>; <c>SendSound</c> 389–395 writes
    /// <c>SYNC_MASTER</c> and <c>SYNC_SLAVE</c>; <c>STOP</c> is
    /// <c>StopSound</c>'s, P5.73a. Recording the whole enum is what lets the
    /// Rust side check the four it writes and the three it does not against
    /// the same document.
    /// </summary>
    static JsonObject SoundFlags()
    {
        var document = new JsonObject
        {
            ["underlying_type"] =
                typeof(SoundModule.SoundFlags).GetEnumUnderlyingType().Name,
        };
        foreach (
            (string name, SoundModule.SoundFlags value) in new (string, SoundModule.SoundFlags)[]
            {
                ("none", SoundModule.SoundFlags.NONE),
                ("loop", SoundModule.SoundFlags.LOOP),
                ("sync_master", SoundModule.SoundFlags.SYNC_MASTER),
                ("sync_slave", SoundModule.SoundFlags.SYNC_SLAVE),
                ("sync_pending", SoundModule.SoundFlags.SYNC_PENDING),
                ("queue", SoundModule.SoundFlags.QUEUE),
                ("stop", SoundModule.SoundFlags.STOP),
                ("sync_mask", SoundModule.SoundFlags.SYNC_MASK),
            }
        )
        {
            document[name] = (byte) value;
        }
        // SYNC_MASK is SYNC_MASTER | SYNC_SLAVE | SYNC_PENDING (55), so the
        // three bits it names are the ones above and not three more numbers.
        if ((byte) SoundModule.SoundFlags.SYNC_MASK
            != ((byte) SoundModule.SoundFlags.SYNC_MASTER
                | (byte) SoundModule.SoundFlags.SYNC_SLAVE
                | (byte) SoundModule.SoundFlags.SYNC_PENDING))
        {
            throw new InvalidOperationException("SYNC_MASK is not the three sync bits");
        }
        return document;
    }

    /// <summary>
    /// <c>SendSound</c> 380 and 407: <c>volume = Utils.Clamp(volume, 0, 1);</c>.
    ///
    /// The symbol is <c>OpenMetaverse.Utils.Clamp(double, double, double)</c>
    /// from the <c>using OpenMetaverse;</c> at <c>SoundModule.cs</c> 30 — not
    /// <c>OpenSim.Framework.Util.Clamp&lt;T&gt;</c> at <c>Util.cs</c> 644–653,
    /// which the same spelling almost suggests. The two disagree on a NaN,
    /// because <c>Util.Clamp</c> orders with <c>CompareTo</c>, which puts NaN
    /// below every value and so answers <c>min</c>, while the package the pin
    /// calls answers <c>max</c>. Both are recorded for every case: the first is
    /// what <c>SendSound</c> stores in the gain it sends, the second is the
    /// port a reader of the call site is most likely to write.
    ///
    /// The program throws unless the two differ on at least one case, so the
    /// section cannot record a pair that agrees everywhere and prove nothing.
    /// Differing is counted by bit pattern: the negative zero is equal to zero
    /// as a value and different in sign, and the count the Rust side reads has
    /// to include it.
    /// </summary>
    static JsonObject VolumeClamp()
    {
        // Every value `llPlaySounds`'s volume argument can reach through a
        // `double`: below the limit, at both limits, above it, a negative zero,
        // the two infinities, a NaN, both extremes and the two subnormals, and
        // the two neighbours of 1 that a `float` gain cannot hold.
        double[] values =
        [
            -2.0, -1.0, -0.0, 0.0, 0.25, 0.5, 1.0, 1.5, 2.0,
            double.NaN, double.PositiveInfinity, double.NegativeInfinity,
            double.MaxValue, double.MinValue, 1e-300, -1e-300,
            double.Epsilon, -double.Epsilon, 0.9999999999999999, 1.0000000000000002,
        ];

        var recorded = new JsonArray();
        int differed = 0;
        foreach (double value in values)
        {
            // The pin's own expression, with its own integer literals and the
            // same `using OpenMetaverse;` in scope, so the overload resolves
            // the way 380 resolves it.
            double om = Utils.Clamp(value, 0, 1);
            double util = Util.Clamp<double>(value, 0.0, 1.0);
            // Counted by pattern, not by value. `-0.0 == 0.0` in C#, so a
            // value comparison would call the negative-zero case an agreement
            // and lose the one place the two clamps differ in sign; the Rust
            // side compares patterns and reads this count, so the two must
            // measure the same thing.
            if (Bits64(om) != Bits64(util))
            {
                differed++;
            }
            recorded.Add(new JsonObject
            {
                ["value"] = value.ToString("R", CultureInfo.InvariantCulture),
                ["value_bits"] = Bits64(value),
                ["utils_bits"] = Bits64(om),
                ["util_bits"] = Bits64(util),
                ["utils"] = om.ToString("R", CultureInfo.InvariantCulture),
                ["util"] = util.ToString("R", CultureInfo.InvariantCulture),
            });
        }
        if (differed == 0)
        {
            throw new InvalidOperationException(
                "OpenMetaverse.Utils.Clamp and OpenSim.Framework.Util.Clamp agree on "
                    + "every case, so the recorded pair proves nothing about which one "
                    + "SendSound 380 calls");
        }
        var document = new JsonObject
        {
            ["cases"] = recorded,
            ["differ"] = differed,
            ["limits"] = "0, 1",
        };
        return document;
    }

    /// <summary>
    /// The <c>AttachedSoundGainChangePacket</c> <c>LLClientView</c>.
    /// <c>SendAttachedSoundGainChange</c> (3341–3348) builds, filled with a
    /// different object id and gain per case, encoded with <c>ToBytes</c>.
    /// <c>payload_hex</c> is everything <c>ToBytes</c> writes after the
    /// six-byte header: the message number and the block.
    ///
    /// <c>SendAttachedSoundGainChange</c> sets no header field, so the generated
    /// packet's own defaults are the wire's, and the method clamps nothing:
    /// <c>SceneObjectPart.AdjustSoundGain</c> (2209–2220) does, with its own two
    /// <c>if</c>s, and a NaN survives them. The negative, negative-zero and NaN
    /// cases are therefore recorded here even though a clamped caller cannot
    /// produce them — the sender is what the row names, and a port that clamped
    /// inside the sender would still match a recording that held only 0..1.
    /// </summary>
    static JsonArray GainChangePackets()
    {
        var cases = new JsonArray();
        cases.Add(GainChangeCase(
            "half",
            new UUID("11111111-2222-3333-4444-555555555555"),
            0.5f));
        cases.Add(GainChangeCase(
            "one",
            new UUID("deadbeef-dead-beef-dead-beefdeadbeef"),
            1.0f));
        cases.Add(GainChangeCase(
            "zero",
            new UUID("00000000-0000-0000-0000-000000000001"),
            0.0f));
        // The four the sender itself does not refuse. `float.MaxValue` is the
        // largest finite gain the sender writes into the block as it stands,
        // and no caller reaches it: 2211–2212 clamps every `double` above 1 —
        // every one above the float range included — to 1 before 2218's
        // narrowing, and that cast answers Infinity, not saturation, for a
        // `double` above the range. The NaN is what `AdjustSoundGain`'s two
        // `if`s let through at 2211–2214, and the negative zero is what the
        // `< 0` at 2213 lets stand with its sign, which 2218's narrowing
        // carries into the block: `80000000` and `00000000` are two different
        // datagrams.
        cases.Add(GainChangeCase(
            "max-float",
            new UUID("00000000-0000-0000-0000-000000000002"),
            float.MaxValue));
        cases.Add(GainChangeCase(
            "negative",
            new UUID("00000000-0000-0000-0000-000000000003"),
            -0.25f));
        cases.Add(GainChangeCase(
            "nan",
            new UUID("00000000-0000-0000-0000-000000000004"),
            float.NaN));
        cases.Add(GainChangeCase(
            "neg-zero",
            new UUID("00000000-0000-0000-0000-000000000005"),
            -0.0f));
        return cases;
    }

    static JsonObject GainChangeCase(string name, UUID objectId, float gain)
    {
        var packet = new AttachedSoundGainChangePacket();
        packet.Header.Sequence = 1;
        packet.DataBlock.ObjectID = objectId;
        packet.DataBlock.Gain = gain;

        byte[] bytes = packet.ToBytes();
        // The header is six bytes. This packet is a Medium message, and a
        // Medium message number is two bytes: the `FF` that tells a viewer a
        // High number does not follow, then the number itself, 14. The block is
        // a 16-byte UUID and a 4-byte float, so the datagram is 6 + 2 + 20 = 28
        // bytes. A High message such as `SoundTrigger` omits the `FF` and is
        // one byte shorter for the same block.
        const int header = 6;
        const int number = 2;
        if (bytes.Length != header + number + packet.DataBlock.Length)
        {
            throw new InvalidOperationException(
                name + ": unexpected datagram length " + bytes.Length
                + ", expected " + (header + number + packet.DataBlock.Length));
        }
        if (bytes[header] != 0xFF || bytes[header + 1] != 14)
        {
            throw new InvalidOperationException(
                name + ": unexpected message number "
                + bytes[header].ToString("X2") + " " + bytes[header + 1].ToString("X2"));
        }
        var payload = new byte[bytes.Length - header];
        Array.Copy(bytes, header, payload, 0, payload.Length);

        return new JsonObject
        {
            ["name"] = name,
            ["object_id"] = objectId.ToString(),
            ["gain"] = gain.ToString("R", CultureInfo.InvariantCulture),
            ["gain_bits"] = Bits(gain),
            ["length"] = bytes.Length,
            ["flags"] = bytes[0],
            ["reliable"] = packet.Header.Reliable,
            ["zerocoded"] = packet.Header.Zerocoded,
            ["payload_hex"] = Convert.ToHexString(payload).ToLowerInvariant(),
        };
    }

    /// <summary>
    /// <c>OpenMetaverse.AttachmentPoint</c>, the enum
    /// <c>SceneObjectGroup.HasPrivateAttachmentPoint</c> (467–474) orders
    /// against: the private range runs <c>HUDCenter2</c> through
    /// <c>HUDBottomRight</c>, and Q612's F9 records that range as the private
    /// half of the attachment full-update divergence — the pin's
    /// <c>SendAttachmentUpdate</c> sends a private attachment's full update to
    /// its wearer alone. The whole enum is recorded by name - all 58 names,
    /// the package's two alias pairs (Root/Center, HindRightFoot/LastValid)
    /// included, because <c>GetValues</c> would collapse them - with its
    /// underlying type, so the Rust side reads the range, and the point 4
    /// (<c>RightShoulder</c>) the F9 frame test marks with, from the same
    /// document instead of restating either. The program throws unless the
    /// range is non-empty, so the section cannot record a "private" set that
    /// excludes everything.
    /// </summary>
    static JsonObject AttachmentPoints()
    {
        var type = typeof(OpenMetaverse.AttachmentPoint);
        var points = new JsonObject();
        // By name, not by value: GetValues collapses the package's two alias
        // pairs (Root and Center at 40, HindRightFoot and LastValid at 55),
        // and the record is the whole enum - every name the package ships,
        // the aliases in it visible as the aliases they are.
        foreach (string name in Enum.GetNames(type))
        {
            points[name] = (byte) (OpenMetaverse.AttachmentPoint) Enum.Parse(type, name);
        }
        byte from = (byte) OpenMetaverse.AttachmentPoint.HUDCenter2;
        byte to = (byte) OpenMetaverse.AttachmentPoint.HUDBottomRight;
        if (from > to)
        {
            throw new InvalidOperationException(
                "HUDCenter2 is above HUDBottomRight, so the private range is empty");
        }
        return new JsonObject
        {
            ["underlying_type"] = type.GetEnumUnderlyingType().Name,
            ["points"] = points,
            ["private_from"] = from,
            ["private_to"] = to,
        };
    }

    /// <summary>
    /// The <c>OpenMetaverse.Utils.Clamp</c> overload list behind
    /// <c>SendSound</c> 380 and 407's spelling, and the assembly that carries
    /// it. Q612's F1 records that the symbol resolves to this package and not
    /// to <c>OpenSim.Framework.Util.Clamp&lt;T&gt;</c>; <c>volume_clamp</c>
    /// records the two clamps' differing answers, and this section records the
    /// identity half the resolution claim rests on: the assembly's full name,
    /// the three overloads with their parameter and return types, the pin's
    /// own argument type reflected off the built <c>SoundModule</c> (both
    /// <c>SendSound</c> overloads take a <c>double volume</c>, so the probe's
    /// spellings are the pin's and not this file's), and the probe below —
    /// those spellings, a <c>double</c> against two <c>int</c> literals —
    /// whose runtime return type says which overload bound: <c>Double</c>,
    /// where the <c>Single</c> and <c>Int32</c> overloads answer <c>Float</c>
    /// and <c>Int32</c>. The probe is declared with <c>var</c> on purpose: a
    /// variable declared <c>double</c> answers <c>Double</c> whatever bound,
    /// and the measurement would be the declaration. The program throws unless
    /// exactly three overloads exist, both volume parameters are <c>Double</c>
    /// and the probe binds the <c>Double</c> one, so the section cannot record
    /// a package that changed under the claim.
    /// </summary>
    static JsonObject UtilsClampOverloads()
    {
        var collected = new List<(string signature, JsonObject json)>();
        foreach (
            MethodInfo method
            in typeof(Utils).GetMethods(BindingFlags.Public | BindingFlags.Static)
        )
        {
            if (method.Name != "Clamp")
            {
                continue;
            }
            string[] names = Array.ConvertAll(method.GetParameters(), p => p.ParameterType.Name);
            var parameters = new JsonArray();
            foreach (string name in names)
            {
                parameters.Add(name);
            }
            collected.Add((
                string.Join(",", names) + "->" + method.ReturnType.Name,
                new JsonObject
                {
                    ["parameters"] = parameters,
                    ["returns"] = method.ReturnType.Name,
                }
            ));
        }
        // GetMethods' order is not guaranteed, and verify compares bytes.
        collected.Sort((a, b) => string.CompareOrdinal(a.signature, b.signature));
        var overloads = new JsonArray();
        foreach (var entry in collected)
        {
            overloads.Add(entry.json);
        }
        // 380's and 407's own argument, off the built module: both SendSound
        // overloads declare a double volume, so the spellings the probe uses
        // are the pin's parameter type against the two int literals 380 and
        // 407 write, and not this file's choice.
        var volumes = new List<string>();
        foreach (
            MethodInfo send
            in typeof(SoundModule).GetMethods(BindingFlags.Public | BindingFlags.Instance)
        )
        {
            if (send.Name != "SendSound")
            {
                continue;
            }
            foreach (ParameterInfo parameter in send.GetParameters())
            {
                if (parameter.Name == "volume")
                {
                    volumes.Add(parameter.ParameterType.Name);
                }
            }
        }
        volumes.Sort((a, b) => string.CompareOrdinal(a, b));
        var volumeParameters = new JsonArray();
        foreach (string name in volumes)
        {
            volumeParameters.Add(name);
        }
        // 380's and 407's own spellings: a double volume against two int
        // literals. `var`, not `double`: a variable declared `double` reports
        // `Double` whatever bound, and only the inferred type is the overload
        // the compiler picked.
        var bound = Utils.Clamp(0.5, 0, 1);
        var document = new JsonObject
        {
            ["assembly"] = typeof(Utils).Assembly.FullName,
            ["overloads"] = overloads,
            ["send_sound_volume_parameters"] = volumeParameters,
            ["probe_arguments"] = "0.5, 0, 1",
            ["probe_returns"] = bound.GetType().Name,
            ["probe_value"] = bound.ToString("R", CultureInfo.InvariantCulture),
        };
        if (overloads.Count != 3)
        {
            throw new InvalidOperationException(
                "OpenMetaverse.Utils carries " + overloads.Count
                + " Clamp overloads; F1 recorded three");
        }
        if (volumes.Count != 2 || volumes[0] != "Double" || volumes[1] != "Double")
        {
            throw new InvalidOperationException(
                "the pin's SendSound carries " + volumes.Count
                + " volume parameters (" + string.Join(",", volumes)
                + "); 380 and 407 clamp a double"
            );
        }
        if (bound.GetType().Name != "Double")
        {
            throw new InvalidOperationException(
                "the probe bound " + bound.GetType().Name
                + ", not the Double overload 380 resolves to");
        }
        return document;
    }

    // -----------------------------------------------------------------------
    // Q613 — P5.73a, attached sound, preload, stop and queue
    // -----------------------------------------------------------------------

    /// <summary>
    /// The <c>AttachedSoundPacket</c> <c>LLClientView.SendPlayAttachedSound</c>
    /// (3306–3318) builds: <c>DataBlock.SoundID</c>, <c>ObjectID</c>,
    /// <c>OwnerID</c>, <c>Gain</c> and <c>Flags</c>, no header field set, so
    /// the generated packet's own defaults are the wire's. The flags words are
    /// the ones the two callers can produce: <c>SendSound</c>'s crossed
    /// <c>bflags</c> (389–395: <c>SYNC_MASTER</c>, <c>SYNC_SLAVE</c>, both or
    /// neither) with <c>PlayAttachedSound</c>'s queue bit OR-ed in when the
    /// part queues (132–133) — the eight cases record 0, 2 and 6 unqueued and
    /// all four queued words, 16, 18, 20 and 22. The gains include the
    /// three the sender itself does not refuse — a NaN, a negative zero and
    /// <c>float.MaxValue</c> — because <c>SendPlayAttachedSound</c> clamps
    /// nothing and the narrowing at 147–148 and 158–159 carries their bits
    /// into the block; a port that clamped or normalised here lands on
    /// different bytes. Every id differs per case, so a sender that swaps two
    /// of them lands on different bytes.
    /// </summary>
    static JsonArray AttachedSoundPackets()
    {
        var cases = new JsonArray();
        cases.Add(AttachedSoundCase(
            "plain",
            new UUID("11111111-2222-3333-4444-555555555555"),
            new UUID("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"),
            new UUID("12345678-9abc-def0-1234-56789abcdeff"),
            0.75f,
            0));
        cases.Add(AttachedSoundCase(
            "master",
            new UUID("22222222-3333-4444-5555-666666666666"),
            new UUID("bbbbbbbb-cccc-dddd-eeee-ffffffffffff"),
            new UUID("23456789-abcd-ef01-2345-6789abcdef01"),
            0.5f,
            2));
        cases.Add(AttachedSoundCase(
            "slave-queued",
            new UUID("33333333-4444-5555-6666-777777777777"),
            new UUID("cccccccc-dddd-eeee-ffff-000000000000"),
            new UUID("3456789a-bcde-f012-3456-789abcdef012"),
            1.0f,
            4 | 16));
        cases.Add(AttachedSoundCase(
            "both-queued",
            new UUID("44444444-5555-6666-7777-888888888888"),
            new UUID("dddddddd-eeee-ffff-0000-111111111111"),
            new UUID("456789ab-cdef-0123-4567-89abcdef0123"),
            0.25f,
            6 | 16));
        cases.Add(AttachedSoundCase(
            "queue-only",
            new UUID("55555555-6666-7777-8888-999999999999"),
            new UUID("eeeeeeee-ffff-0000-1111-222222222222"),
            new UUID("56789abc-def0-1234-5678-9abcdef01234"),
            0.0f,
            16));
        cases.Add(AttachedSoundCase(
            "nan-gain",
            new UUID("66666666-7777-8888-9999-aaaaaaaaaaaa"),
            new UUID("ffffffff-0000-1111-2222-333333333333"),
            new UUID("6789abcd-f012-3456-789a-bcdef0123456"),
            float.NaN,
            0));
        cases.Add(AttachedSoundCase(
            "neg-zero-gain",
            new UUID("77777777-8888-9999-aaaa-bbbbbbbbbbbb"),
            new UUID("00000000-1111-2222-3333-444444444444"),
            new UUID("789abcde-0123-4567-89ab-cdef01234567"),
            -0.0f,
            2 | 16));
        cases.Add(AttachedSoundCase(
            "max-float-gain",
            new UUID("88888888-9999-aaaa-bbbb-cccccccccccc"),
            new UUID("11111111-2222-3333-4444-555555555556"),
            new UUID("89abcdef-1234-5678-9abc-def012345678"),
            float.MaxValue,
            6));
        return cases;
    }

    static JsonObject AttachedSoundCase(
        string name,
        UUID soundId,
        UUID objectId,
        UUID ownerId,
        float gain,
        byte flags)
    {
        var packet = new AttachedSoundPacket();
        packet.Header.Sequence = 1;
        // 3311–3315, in the pin's own order.
        packet.DataBlock.SoundID = soundId;
        packet.DataBlock.ObjectID = objectId;
        packet.DataBlock.OwnerID = ownerId;
        packet.DataBlock.Gain = gain;
        packet.DataBlock.Flags = flags;

        byte[] bytes = packet.ToBytes();
        // The header is six bytes. This packet is a Medium message, so the
        // number is two bytes — `FF` then 13 — and the block is three UUIDs,
        // a float and a byte: 48 + 4 + 1 = 53, and the datagram is
        // 6 + 2 + 53 = 61, which is what `fixtures/oracle/packet/AttachedSound.bin`
        // holds. The method sets no header field, so the packet class's
        // defaults are recorded as they come.
        const int header = 6;
        const int number = 2;
        if (bytes.Length != header + number + packet.DataBlock.Length)
        {
            throw new InvalidOperationException(
                name + ": unexpected datagram length " + bytes.Length
                + ", expected " + (header + number + packet.DataBlock.Length));
        }
        if (bytes[header] != 0xFF || bytes[header + 1] != 13)
        {
            throw new InvalidOperationException(
                name + ": unexpected message number "
                + bytes[header].ToString("X2") + " " + bytes[header + 1].ToString("X2"));
        }
        var payload = new byte[bytes.Length - header];
        Array.Copy(bytes, header, payload, 0, payload.Length);

        return new JsonObject
        {
            ["name"] = name,
            ["sound_id"] = soundId.ToString(),
            ["object_id"] = objectId.ToString(),
            ["owner_id"] = ownerId.ToString(),
            ["gain"] = gain.ToString("R", CultureInfo.InvariantCulture),
            ["gain_bits"] = Bits(gain),
            ["packet_flags"] = flags,
            ["length"] = bytes.Length,
            ["flags"] = bytes[0],
            ["reliable"] = packet.Header.Reliable,
            ["zerocoded"] = packet.Header.Zerocoded,
            ["payload_hex"] = Convert.ToHexString(payload).ToLowerInvariant(),
        };
    }

    /// <summary>
    /// The <c>PreloadSoundPacket</c> <c>LLClientView.SendPreLoadSound</c>
    /// (3291–3304) builds: one <c>DataBlock</c> holding <c>ObjectID</c>,
    /// <c>OwnerID</c> and <c>SoundID</c>, and — the one header field this
    /// sender touches of the four sound senders — <c>Header.Zerocoded =
    /// true</c> (3302). The packet is a Medium message with a variable block,
    /// so the datagram is six header bytes, the two-byte number <c>FF 0F</c>,
    /// the one-byte block count and the 48-byte block: 57, which is what
    /// <c>fixtures/oracle/packet/PreloadSound.bin</c> holds. What the send
    /// path then does with the zerocode flag is
    /// <c>LLUDPServer.SendPacketData</c>'s (774–792): the coded form is kept
    /// only when it is not longer — <c>testlen &lt;= dataLength</c>, a tie
    /// kept — and the flag is cleared otherwise. The capture is the cleared
    /// side: its three UUIDs each start with one isolated zero
    /// (<c>00112233445566778899aabbccddeeff</c>), and every isolated zero
    /// costs two coded bytes for the one it replaces, so 57 grows to 60 and
    /// the flag falls to 64. The two cases recorded here are the other sides:
    /// the <c>preload</c> case's UUIDs hold no zero at all, so the encoding is
    /// the identity, the lengths tie and the sender's 192 stands over the raw
    /// body; the <c>zero-ids</c> case's 47-zero run codes to two bytes and
    /// the coding clearly helps. The recording keeps the sender's own state,
    /// flag and payload bytes; the circuit's rule is proved against the
    /// capture and both fixture cases on the Ferroan side.
    /// </summary>
    static JsonArray PreloadSoundPackets()
    {
        var cases = new JsonArray();
        cases.Add(PreloadSoundCase(
            "preload",
            new UUID("12345678-9abc-def0-1234-56789abcdeff"),
            new UUID("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"),
            new UUID("11111111-2222-3333-4444-555555555555")));
        cases.Add(PreloadSoundCase(
            "zero-ids",
            UUID.Zero,
            UUID.Zero,
            new UUID("00000000-0000-0000-0000-000000000001")));
        return cases;
    }

    static JsonObject PreloadSoundCase(string name, UUID objectId, UUID ownerId, UUID soundId)
    {
        var packet = new PreloadSoundPacket();
        packet.Header.Sequence = 1;
        // 3296–3301, in the pin's own shape: a one-element block array.
        packet.DataBlock = new PreloadSoundPacket.DataBlockBlock[1];
        packet.DataBlock[0] = new PreloadSoundPacket.DataBlockBlock
        {
            ObjectID = objectId,
            OwnerID = ownerId,
            SoundID = soundId,
        };
        // 3302: the sender's one header field.
        packet.Header.Zerocoded = true;

        byte[] bytes = packet.ToBytes();
        const int header = 6;
        const int number = 2;
        const int count = 1;
        const int block = 3 * 16;
        if (bytes.Length != header + number + count + block)
        {
            throw new InvalidOperationException(
                name + ": unexpected datagram length " + bytes.Length
                + ", expected " + (header + number + count + block));
        }
        if (bytes[header] != 0xFF || bytes[header + 1] != 15)
        {
            throw new InvalidOperationException(
                name + ": unexpected message number "
                + bytes[header].ToString("X2") + " " + bytes[header + 1].ToString("X2"));
        }
        if (bytes[header + number] != 1)
        {
            throw new InvalidOperationException(
                name + ": unexpected block count " + bytes[header + number]);
        }
        var payload = new byte[bytes.Length - header];
        Array.Copy(bytes, header, payload, 0, payload.Length);

        return new JsonObject
        {
            ["name"] = name,
            ["object_id"] = objectId.ToString(),
            ["owner_id"] = ownerId.ToString(),
            ["sound_id"] = soundId.ToString(),
            ["length"] = bytes.Length,
            ["flags"] = bytes[0],
            ["reliable"] = packet.Header.Reliable,
            ["zerocoded"] = packet.Header.Zerocoded,
            ["payload_hex"] = Convert.ToHexString(payload).ToLowerInvariant(),
        };
    }

    /// <summary>
    /// <c>PreloadSound</c> 280–290 and 300–310's arithmetic: the part's
    /// <c>SoundRadius</c> narrowed to a <c>float</c> (280), a zero replaced by
    /// <c>MaxDistance</c> and written back widened (281–285), then
    /// <c>radius *= 4.0f * radius;</c> (287, 307) — the pin's own spelling,
    /// <c>4.0f * radius</c> first and the product rounded once — which is
    /// twice the distance squared, and the strict <c>&lt;</c> at 290 and 310.
    /// Each case records the narrowing's bits, whether the write-back fired
    /// and its widened <c>double</c>, the limit's bits in the pin's spelling
    /// and in the two ports a reader is most likely to write (<c>4.0f *
    /// (radius * radius)</c> and the whole line in <c>double</c>), so the
    /// recording says which spellings the recorded radii tell apart.
    /// </summary>
    static JsonObject PreloadRadius()
    {
        (string Name, double PartRadius, float Max)[] cases =
        {
            ("zero-becomes-the-limit", 0.0, 100.0f),
            ("negative-zero-becomes-the-limit", -0.0, 100.0f),
            ("set-radius", 7.5, 100.0f),
            ("narrowing-33.3", 33.3, 100.0f),
            ("narrowing-0.1", 0.1, 100.0f),
            ("nan-is-not-zero", double.NaN, 100.0f),
            ("negative-radius", -2.0, 100.0f),
            ("custom-limit", 0.0, 42.5f),
            ("fractional-limit", 0.0, 0.1f),
            ("overflow", 1e20, 100.0f),
            ("tiny", 1e-20, 100.0f),
        };

        var recorded = new JsonArray();
        foreach ((string name, double partRadius, float max) in cases)
        {
            // 280–285 with the pin's own types.
            float radius = (float)partRadius;
            bool written = radius == 0;
            if (written)
            {
                radius = max;
            }
            // 287 as written: `radius *= 4.0f * radius;`.
            float limit = radius * (4.0f * radius);
            // The two ports the section exists to rule out.
            float fourSquared = 4.0f * (radius * radius);
            double wideRadius = radius;
            double doubleLimit = wideRadius * (4.0 * wideRadius);

            recorded.Add(new JsonObject
            {
                ["name"] = name,
                ["part_radius"] = partRadius.ToString("R", CultureInfo.InvariantCulture),
                ["part_radius_bits64"] = Bits64(partRadius),
                ["max_distance"] = max.ToString("R", CultureInfo.InvariantCulture),
                ["max_distance_bits"] = Bits(max),
                ["written"] = written,
                ["writeback_bits64"] = written
                    ? Bits64(radius)
                    : "",
                ["narrowed_bits"] = Bits(radius),
                ["limit_bits"] = Bits(limit),
                ["four_squared_bits"] = Bits(fourSquared),
                ["double_limit_bits64"] = Bits64(doubleLimit),
            });
        }

        // The 290 test is strict: `DistanceSquared(...) < radius`. The five
        // boundaries are a squared distance exactly at the limit (not served),
        // one float step inside (served), one float step outside (not served),
        // a NaN limit (never served, C#'s `<` being false against it) and a
        // pair at a non-zero position with the squared distance at zero
        // (served). The distances are real `Vector3` pairs so the squared
        // values are the pinned library's own.
        var boundaries = new JsonArray();
        boundaries.Add(PreloadBoundary("exact-limit",
            new Vector3(0, 0, 0), new Vector3(100, 0, 0), 50.0f));
        boundaries.Add(PreloadBoundary("one-step-inside",
            new Vector3(0, 0, 0), new Vector3(99.99999f, 0, 0), 50.0f));
        boundaries.Add(PreloadBoundary("one-step-outside",
            new Vector3(0, 0, 0), new Vector3(100.00001f, 0, 0), 50.0f));
        boundaries.Add(PreloadBoundary("nan-limit",
            new Vector3(0, 0, 0), new Vector3(0, 0, 0), float.NaN));
        boundaries.Add(PreloadBoundary("at-the-origin",
            new Vector3(12.5f, -3.25f, 7f), new Vector3(12.5f, -3.25f, 7f), 50.0f));

        // The strictness this section exists for needs its witness in the
        // recording: a boundary must sit exactly at its limit, or a
        // regenerated array could carry none that puts `<` at 290 against
        // equality and still verify clean. Only `exact-limit` can match —
        // the steps miss by one float each, the NaN pair compares unequal
        // bits, and the origin pair sits far inside its limit.
        bool exact = false;
        for (int i = 0; i < boundaries.Count; i++)
        {
            JsonObject boundary = (JsonObject)boundaries[i]!;
            if (boundary["limit_bits"]!.ToString() == boundary["squared_bits"]!.ToString())
            {
                exact = true;
                break;
            }
        }
        if (!exact)
        {
            throw new InvalidOperationException(
                "no boundary sits exactly at its limit; the strict '<' at 290 would be unproved");
        }

        return new JsonObject
        {
            ["cases"] = recorded,
            ["boundaries"] = boundaries,
        };
    }

    static JsonObject PreloadBoundary(string name, Vector3 a, Vector3 b, float radius)
    {
        // 287's spelling, so the boundary cases run against the same limit
        // the cases above record.
        float limit = radius * (4.0f * radius);
        float squared = Vector3.DistanceSquared(a, b);
        return new JsonObject
        {
            ["name"] = name,
            ["a"] = Vector([a.X, a.Y, a.Z]),
            ["b"] = Vector([b.X, b.Y, b.Z]),
            ["limit_bits"] = Bits(limit),
            ["squared_bits"] = Bits(squared),
            ["served"] = squared < limit,
        };
    }

    /// <summary>
    /// TB223's throw, the one <c>PlayAttachedSound</c> 136 makes and the
    /// decision of 10 December 2026 (section 5, item 12) routes here:
    /// <c>if(grp == null | grp.IsDeleted)</c> evaluates both sides of a
    /// non-short-circuit <c>|</c>, so a null group still evaluates
    /// <c>grp.IsDeleted</c> — an <c>EntityBase</c> auto-property (90) read off
    /// a null reference — and throws <c>NullReferenceException</c>. The probe
    /// runs the pin's own expression against the pin's own type; the control
    /// half runs the short-circuit <c>||</c>, which never evaluates the right
    /// side and answers <c>true</c>. The program throws unless the bit-or
    /// throws the null reference and the short circuit does not, so the
    /// recording cannot come back as a pair that proves nothing.
    /// </summary>
    static JsonObject NullGroupThrow()
    {
        OpenSim.Region.Framework.Scenes.SceneObjectGroup grp = null;
        var document = new JsonObject();

        var bitOr = new JsonObject { ["threw"] = false };
        try
        {
            bitOr["value"] = (grp == null | grp.IsDeleted);
        }
        catch (Exception exception)
        {
            bitOr["threw"] = true;
            bitOr["exception"] = exception.GetType().FullName;
        }
        document["bit_or"] = bitOr;

        var shortCircuit = new JsonObject { ["threw"] = false };
        try
        {
            shortCircuit["value"] = (grp == null || grp.IsDeleted);
        }
        catch (Exception exception)
        {
            shortCircuit["threw"] = true;
            shortCircuit["exception"] = exception.GetType().FullName;
        }
        document["bit_or_or"] = shortCircuit;

        if (!bitOr["threw"].GetValue<bool>()
            || (string)bitOr["exception"] != "System.NullReferenceException")
        {
            throw new InvalidOperationException(
                "PlayAttachedSound 136's non-short-circuit or did not throw the "
                + "null reference TB223 and section 5 item 12 record");
        }
        if (shortCircuit["threw"].GetValue<bool>()
            || !(bool)shortCircuit["value"]!)
        {
            throw new InvalidOperationException(
                "the short-circuit control threw or did not answer true");
        }
        return document;
    }
}