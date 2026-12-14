// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The engine-seat height chain for Q198a (P3.78a), from the pin's own
// AvatarAppearance: the one figure the Ferroan side cannot re-derive
// independently. sit_seat_height re-implements the SetSize clamp/adjust/
// floor chain and its unit tests transcribe the same chain, so a misread of
// the pin passes both; the seated-cross capture runs the chain at one height
// (the default 1.9). This probe compiles the pin's AvatarAppearance and runs
// the real SetSize over a grid covering every branch the Z path has.
//
// The chain, cited not copied:
//   AvatarAppearance.cs        AVBOXAJUST 44 (0.2), AVBOXMINZ 48 (1.2),
//                              SetSize 488-514: the clamp to 0.1..32
//                              (499-503), box.Z = size.Z + 0.2 (506),
//                              floored at 1.2 (511-512).
//   ScenePresence.cs           AddToPhysicalScene hands the appearance box
//                              to the physics actor (5552); BasicPhysics
//                              keeps it as the actor's Size
//                              (BasicPhysicsActor.cs 34-39); SendSitResponse
//                              reads m_sitAvatarHeight = PhysicsActor.Size.Z
//                              * 0.5 (3500-3501) over the engine fallback
//                              (3516).
//   OpenSim-NGC/OpenSim-Tranquillity at the revision docs/REFERENCES.md
//   records (Pin10 for this row; the fixture header names the revision the
//   figures ran at).
//
// The seat figure is the pin's box Z times the one multiplication
// (3500-3501) this program applies to the probe's own output; everything
// branchy is the pin's code. The grid covers the box floor (h < 1.0), the
// floor boundary, the linear span including the capture's 1.9, the 32 clamp
// and a height past it. The clamp's 0.1 lower bound is not separately
// observable for Z: the box floor (1.2) masks it for every height below
// 1.0, so the fixture records what the pin can show, not what it cannot.
//
//   cargo xtask sit-height generate   (writes fixtures/sit-height/heights.txt)
//   cargo xtask sit-height verify     (compares against the committed file;
//                                      the revision header makes a pin move
//                                      stop the gate until someone re-runs)

using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;

namespace Ferroan.SitHeightOracle;

static class Program
{
    // Below the clamp, the floor branch, its boundary, the linear span
    // including the capture's default, the 32 clamp and a height past it.
    static readonly float[] Heights =
    {
        0.05f, 0.1f, 0.5f, 0.99f, 1.0f, 1.7f, 1.9f, 2.5f, 32.0f, 40.0f,
    };

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: SitHeightOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        try
        {
            string text = Capture(args[3]);
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "heights.txt"), text, args[0]);
            Console.Out.Write(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    static string Capture(string revision)
    {
        var body = new StringBuilder();
        body.Append("# The pin's AvatarAppearance.SetSize chain: box.Z = clamp(h, 0.1, 32) + 0.2, floored at 1.2;");
        body.Append("\n");
        body.Append("# seat = box.Z * 0.5 (ScenePresence.cs 3500-3501 over the 3516 fallback; the actor carries the box, 5552).");
        body.Append("\n");
        body.Append("# Regenerate with `cargo xtask sit-height generate`; verify with `cargo xtask sit-height verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append("# columns: avatar_height box_z seat_z\n");
        foreach (float height in Heights)
        {
            AvatarAppearance appearance = new AvatarAppearance();
            appearance.SetSize(new Vector3(0.45f, 0.6f, height));
            float boxZ = appearance.AvatarBoxSize.Z;
            float seat = boxZ * 0.5f;
            body.Append(height.ToString("R", CultureInfo.InvariantCulture)).Append(' ');
            body.Append(boxZ.ToString("R", CultureInfo.InvariantCulture)).Append(' ');
            body.Append(seat.ToString("R", CultureInfo.InvariantCulture)).Append('\n');
        }
        return body.ToString();
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }
        if (!File.Exists(path))
            throw new InvalidOperationException("missing " + path);
        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
            throw new InvalidOperationException(path + " does not match this pin");
    }
}