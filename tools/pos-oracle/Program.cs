// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Measures the POS module's only avatar collision and checks the fixture that
// records it: POSScene.Simulate's CBCD block (POSScene.cs 222-258 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a) tests the avatar's overlap against
// every added prim and restores the avatar's Z, while Ferroan's walking
// stand-in ignores prims. D-Q924 records the measured difference as a
// deliberate compatibility exception and this file is its evidence.
//
// `print` writes fixtures/walk/pos-cbcd-drop.json from the module as built;
// `verify` rebuilds the module and checks the fixture against it bit for bit.
// `verify` does not rewrite the file. Number tokens are parsed as float.
//
// The drop is the one the independent review measured: an avatar from
// (40, 40, 13) over flat terrain (every heightmap cell 0) for 25 steps of
// 0.05 s, with a 4 m cube centred at (40, 40, 10) for the box case. Without
// the cube the avatar falls through everything; with it the pin's overlap
// test stops it, and Ferroan's stand-in reproduces neither.

using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.POS;

namespace Ferroan.PosOracle;

static class Program
{
    /// The revision the fixture is measured at, printed into it so a pin move
    /// is visible in the diff and not only in the recipe.
    const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    const float Dt = 0.05f;
    const int Steps = 25;

    /// `Constants.RegionSize` (OpenSim.Framework/Constants.cs 46), the region the
    /// heightmap is indexed by and the clamp bound is taken in.
    const int Side = 256;

    static readonly Vector3 AvatarStart = new(40f, 40f, 13f);
    static readonly Vector3 CubeCentre = new(40f, 40f, 10f);
    static readonly Vector3 CubeSize = new(4f, 4f, 4f);

    static int Main(string[] args)
    {
        try
        {
            if (args.Length == 1 && args[0] == "print")
            {
                Console.Write(Print());
                return 0;
            }
            if (args.Length != 2 || args[0] != "verify")
            {
                Console.Error.WriteLine("usage: PosOracle verify <pos-cbcd-drop.json>");
                Console.Error.WriteLine("       PosOracle print");
                return 2;
            }
            Verify(File.ReadAllText(args[1]));
        }
        catch (Exception exception)
        {
            Console.Error.WriteLine(exception.Message);
            return 1;
        }
        Console.WriteLine("pos oracle: match");
        return 0;
    }

    /// One trace per case: the row before any `Simulate`, then one per step.
    static Dictionary<string, List<float[]>> Traces() =>
        new() { ["box"] = Trace(true), ["control"] = Trace(false) };

    static List<float[]> Trace(bool cube)
    {
        var scene = new POSScene();
        // Flat terrain, every cell 0. That is the height the recorded numbers
        // carry: the control falls past the `terrain + 2` snap without touching
        // it, and a non-zero flat height would land it on `terrain + Size.Z`.
        scene.SetTerrain(new float[Side * Side]);
        // POSScene.AddAvatar (POSScene.cs 113-122) drops the size and velocity
        // arguments: the actor keeps Vector3.Zero for both, and that Zero is the
        // avatar half of the overlap test's per-axis threshold. The size passed
        // here is therefore a witness of nothing and is the stand-in's box.
        var actor = scene.AddAvatar(
            "avatar",
            AvatarStart,
            Vector3.Zero,
            new Vector3(1f, 1f, 2.1f),
            false);
        if (cube)
        {
            scene.AddPrimShape(
                "cube",
                null,
                CubeCentre,
                CubeSize,
                new Quaternion(0f, 0f, 0f, 1f),
                true,
                1);
        }
        var rows = new List<float[]> { new[] { actor.Position.Z, actor.Velocity.Z } };
        for (int step = 0; step < Steps; step++)
        {
            scene.Simulate(Dt);
            rows.Add(new[] { actor.Position.Z, actor.Velocity.Z });
        }
        return rows;
    }

    static string Print()
    {
        Dictionary<string, List<float[]>> traces = Traces();
        var text = new StringBuilder();
        text.Append("{\n");
        text.Append("  \"pin\": \"").Append(Pin).Append("\",\n");
        text.Append("  \"dt\": ").Append(R(Dt)).Append(",\n");
        text.Append("  \"steps\": ").Append(Steps).Append(",\n");
        text.Append("  \"terrain\": ").Append(R(0f)).Append(",\n");
        AppendVector(text, "  \"avatar_start\": ", AvatarStart, ",\n");
        AppendVector(text, "  \"cube_centre\": ", CubeCentre, ",\n");
        AppendVector(text, "  \"cube_size\": ", CubeSize, ",\n");
        AppendTrace(text, "box", traces["box"], false);
        AppendTrace(text, "control", traces["control"], true);
        text.Append("}\n");
        return text.ToString();
    }

    static void AppendVector(StringBuilder text, string prefix, Vector3 value, string suffix) =>
        text.Append(prefix).Append('[').Append(R(value.X)).Append(", ").Append(R(value.Y))
            .Append(", ").Append(R(value.Z)).Append(']').Append(suffix);

    static void AppendTrace(StringBuilder text, string key, List<float[]> rows, bool last)
    {
        text.Append("  \"").Append(key).Append("\": [\n");
        for (int index = 0; index < rows.Count; index++)
        {
            text.Append("    [").Append(R(rows[index][0])).Append(", ").Append(R(rows[index][1]))
                .Append(']');
            text.Append(index == rows.Count - 1 ? "\n" : ",\n");
        }
        text.Append("  ]").Append(last ? "\n" : ",\n");
    }

    static string R(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    static void Verify(string json)
    {
        if (!json.Contains(Pin, StringComparison.Ordinal))
            throw new InvalidOperationException("the fixture does not name the pin it was measured at");
        Same(Scalar(json, "dt"), Dt, "dt");
        Same(Scalar(json, "terrain"), 0f, "terrain");
        if ((int)Scalar(json, "steps") != Steps)
            throw new InvalidOperationException("steps != " + Steps);
        SameVector(Flat(json, "avatar_start"), AvatarStart, "avatar_start");
        SameVector(Flat(json, "cube_centre"), CubeCentre, "cube_centre");
        SameVector(Flat(json, "cube_size"), CubeSize, "cube_size");
        Dictionary<string, List<float[]>> traces = Traces();
        CheckTrace(json, "box", traces["box"]);
        CheckTrace(json, "control", traces["control"]);
    }

    static void CheckTrace(string json, string key, List<float[]> want)
    {
        List<float[]> got = Rows(json, key);
        if (got.Count != want.Count)
            throw new InvalidOperationException(key + " has " + got.Count + " rows, the module gives " + want.Count);
        for (int index = 0; index < want.Count; index++)
        {
            if (got[index].Length < 2)
                throw new InvalidOperationException(key + " row " + index + " is short");
            Same(got[index][0], want[index][0], key + " row " + index + " z");
            Same(got[index][1], want[index][1], key + " row " + index + " vz");
        }
    }

    static void Same(float got, float want, string where)
    {
        if (BitConverter.SingleToInt32Bits(got) != BitConverter.SingleToInt32Bits(want))
            throw new InvalidOperationException(where + ": " + got + " != " + want);
    }

    static void SameVector(List<float> got, Vector3 want, string where)
    {
        if (got.Count != 3)
            throw new InvalidOperationException(where + " needs three numbers");
        Same(got[0], want.X, where + " x");
        Same(got[1], want.Y, where + " y");
        Same(got[2], want.Z, where + " z");
    }

    static float Scalar(string json, string key)
    {
        string marker = "\"" + key + "\"";
        int at = json.IndexOf(marker, StringComparison.Ordinal);
        if (at < 0)
            throw new InvalidOperationException("missing " + key);
        string rest = json.Substring(at + marker.Length).TrimStart();
        if (rest.StartsWith(':'))
            rest = rest.Substring(1).TrimStart();
        int end = rest.IndexOfAny(new[] { ',', '\n', '}', ' ' });
        if (end < 0)
            throw new InvalidOperationException("missing value for " + key);
        return Parse(rest.Substring(0, end).Trim(), key);
    }

    /// One flat array of numbers, `[a, b, c]`.
    static List<float> Flat(string json, string key)
    {
        string marker = "\"" + key + "\"";
        int at = json.IndexOf(marker, StringComparison.Ordinal);
        if (at < 0)
            throw new InvalidOperationException("missing " + key);
        string rest = json.Substring(at + marker.Length);
        int open = rest.IndexOf('[');
        int close = open < 0 ? -1 : rest.IndexOf(']');
        if (open < 0 || close < open)
            throw new InvalidOperationException("bad array " + key);
        var values = new List<float>();
        foreach (string token in rest.Substring(open + 1, close - open - 1).Split(','))
        {
            string trimmed = token.Trim();
            if (trimmed.Length > 0)
                values.Add(Parse(trimmed, key));
        }
        return values;
    }

    /// Nested arrays of numbers, `[[a, b], [c, d]]`, as the walk fixture's rows.
    static List<float[]> Rows(string json, string key)
    {
        string marker = "\"" + key + "\"";
        int at = json.IndexOf(marker, StringComparison.Ordinal);
        if (at < 0)
            throw new InvalidOperationException("missing " + key);
        string rest = json.Substring(at + marker.Length);
        int open = rest.IndexOf('[');
        if (open < 0)
            throw new InvalidOperationException("missing array " + key);
        int depth = 0;
        int end = -1;
        for (int index = open; index < rest.Length; index++)
        {
            if (rest[index] == '[')
                depth++;
            else if (rest[index] == ']')
            {
                depth--;
                if (depth == 0)
                {
                    end = index + 1;
                    break;
                }
            }
        }
        if (end < 0)
            throw new InvalidOperationException("unclosed array " + key);
        string body = rest.Substring(open, end - open);
        var rows = new List<float[]>();
        var row = new List<float>();
        var token = new StringBuilder();
        depth = 0;
        foreach (char ch in body)
        {
            if (ch == '[')
            {
                depth++;
                if (depth == 2)
                    row.Clear();
            }
            else if (ch == ']')
            {
                if (depth == 2)
                {
                    Push(token, row);
                    rows.Add(row.ToArray());
                    row = new List<float>();
                }
                depth--;
            }
            else if (ch == ',' && depth == 2)
                Push(token, row);
            else if (depth == 2 && (char.IsDigit(ch) || ch == '.' || ch == '-' || ch == '+' || ch == 'e' || ch == 'E'))
                token.Append(ch);
        }
        return rows;
    }

    static void Push(StringBuilder token, List<float> row)
    {
        if (token.Length == 0)
            return;
        row.Add(Parse(token.ToString(), "row"));
        token.Clear();
    }

    static float Parse(string token, string where)
    {
        if (!float.TryParse(token, NumberStyles.Float, CultureInfo.InvariantCulture, out float value))
            throw new InvalidOperationException("bad " + where + " " + token);
        return value;
    }
}