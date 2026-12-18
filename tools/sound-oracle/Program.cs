// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Records what Q610 (P5.72) compares against, from the pinned Tranquillity
// sources: the sound geometry `SoundModule.TriggerSound` and
// `SoundModule.TriggerSoundLimited` decide with, the gain `TriggerSoundLimited`
// scales, the `[Sounds]` values `SoundModule.Initialise` reads, and the
// `SoundTrigger` datagram `LLClientView.SendTriggeredSound` writes.
//
//   Source/OpenSim.Region.CoreModules/World/Sound/SoundModule.cs
//     (Initialise 64-80, TriggerSound 163-209, TriggerSoundLimited 427-454,
//      gain scale 447 and 452)
//   Source/OpenSim.Framework/Util.cs (GetDistanceTo 281-284, IsInsideBox 1622-1626)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendTriggeredSound 3327-3339, HandleSoundTrigger 9516-9525)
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
    /// <c>SoundModule.Initialise</c> run on six ini shapes. The first is the
    /// no-section case, where the module is on and <c>MaxDistance</c> is 100;
    /// the others read the section the way the pin does, including the module
    /// name it compares against the assembly file name, and the last is the one
    /// P5.73a ports: another module's name leaves the module off while its own
    /// <c>MaxDistance</c> still reads. The fifteen value shapes after them are
    /// the non-finite and junk spellings the round's review measured
    /// (<c>docs/found/Q610.md</c> F8), each recording the value its ini
    /// carried so the region's reader replays the whole table from this
    /// fixture.
    /// </summary>
    static JsonObject MaxDistance()
    {
        string module = Path.GetFileName(typeof(SoundModule).Assembly.Location) + ":SoundModule";
        var document = new JsonObject { ["module_name"] = module };
        string scratch = Path.Combine(AppContext.BaseDirectory, "sound-ini");
        Directory.CreateDirectory(scratch);

        document["no_section"] = Initialise(scratch, "no-section.ini", "", module);
        document["shipped_shape"] = Initialise(scratch, "shipped.ini",
            "[Sounds]\n    Module = " + module + "\n    MaxDistance = 100.0\n", module);
        document["custom_distance"] = Initialise(scratch, "custom.ini",
            "[Sounds]\n    Module = " + module + "\n    MaxDistance = 42.5\n", module);
        document["no_max_distance_key"] = Initialise(scratch, "no-key.ini",
            "[Sounds]\n    Module = " + module + "\n", module);
        document["other_module"] = Initialise(scratch, "other.ini",
            "[Sounds]\n    Module = OpenSim.Region.CoreModules.dll:OtherModule\n    MaxDistance = 25.0\n",
            module);
        document["default_module_name"] = Initialise(scratch, "default.ini",
            "[Sounds]\n    MaxDistance = 100.0\n", module);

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
        };
        foreach (var (name, value) in values)
        {
            var answer = Initialise(scratch, name + ".ini",
                "[Sounds]\n    Module = " + module + "\n    MaxDistance = " + value + "\n",
                module);
            answer["value"] = value;
            document[name] = answer;
        }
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
}