// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q511b (P4.G14.1b): the local teleport's velocity. This program runs the pin's
// own `ScenePresence.LocalTeleport` (1909-2000) at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a` over a real TestScene presence and
// records, for one case per region edge and one for a corner and for each kind
// of non-finite or very large velocity, the position and the velocity the call
// left the presence with. The subject is the boundary clamp 1914-1938: an axis
// whose position the clamp puts at the region edge zeroes the velocity component
// that points outward and keeps the one that points inward, and the momentum
// gate 1993-1997 (`flags & 1`) writes the survivor to `m_velocity`.
//
// The compare is Rust against C# (D150):
// `crates/ferroan-scene/src/frame/tests/local_teleport_replay.rs` holds
// Ferroan's `clamp_teleport_velocity` against the recorded `out_v*` of every
// row at exact equality, so a clamp that zeroed both components at an edge, or
// that dropped a `NaN` or an infinity, fails on the pin's own figures and not on
// a transcription of them. Nothing here runs Ferroan and no Ferroan round trip
// is a fixture.
//
// What the program does, and where each piece comes from:
//
// - The real path. `SceneHelpers.SetupScene()` builds a TestScene on BasicPhysics
//   (`SceneHelpers.cs` 112-115 into 122-125, whose physics is `StartPhysicsScene`
//   331-342 with `physics = basicphysics` at 335) and `AddScenePresence` (486-523)
//   adds a presence with a real `TestClient`, seated as a root agent by
//   `CompleteMovement` (557-558). The call runs through `LocalTeleport` itself,
//   the door the pin's script bridge reaches (`Scene.cs` 5365-5369), so the clamp
//   and the gate are the pin's and not a transcription of them. `flags` is 1, the
//   `SetHomeToTarget` bit the pin's momentum gate tests (1993), which is the only
//   value of `flags` under which `LocalTeleport` writes the call's velocity to
//   `m_velocity`; every row carries it.
// - The rig is actor-free, and that is what makes the velocity recordable.
//   `BasicPhysicsActor.SetMomentum` (220-222) is a no-op and
//   `ScenePresence.Velocity`'s getter reads through `PhysicsActor.Velocity`
//   (875-889, the read at 881), so with an actor held the getter answers the
//   actor's own velocity - which `SetMomentum` never wrote - and the clamped
//   velocity the gate stored in `m_velocity` (1996) is shadowed on every read.
//   `RemoveFromPhysicalScene`
//   (1821-1836) takes the actor away, after which the getter returns `m_velocity`
//   and the position setter stores `m_pos` for a root agent (843). The boundary
//   clamp (1914-1938) reads no actor, so the clamp recorded here is the pin's on
//   the real path; only the actor's own momentum - a no-op on BasicPhysics - is
//   absent. The `actor` column witnesses it is zero on every row. The Jolt
//   character's `SetMomentum` (JoltCharacter.cs 378-382), which the row's second
//   body carries, needs native Jolt and is not on BasicPhysics; Ferroan's carry
//   leg is held against the worker's own readback and cited by line.
// - The inputs are the case's own constants and the readback is off the pin's
//   object. `in_*` is the position and velocity the case hands `LocalTeleport`;
//   `out_*` is `OffsetPosition` (`m_pos`, 856-858, what the `else` branch's
//   `AbsolutePosition = newpos` at 1991 stored - the write at 1987 is the other
//   branch, and `flags` 1 does not take it) and `Velocity` (`m_velocity` through the
//   actor-free getter) after the call. Floats are the round-trippable `R` format,
//   so a `NaN` or an infinity records as the word the pin's own formatting
//   produces. The region is `Constants.RegionSize` (256) on both axes.

using System.Globalization;
using System.Text;

using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.LocalTeleportOracle;

internal static class Program
{
    /// One recorded case: a position and a velocity handed to `LocalTeleport`
    /// with the momentum gate's flag set, and the two figures the call answers.
    private sealed class Case
    {
        public required string Name { get; init; }

        /// The request's `newpos` (1909), before the clamp narrows it.
        public required Vector3 Position { get; init; }

        /// The request's `newvel` (1909), the velocity the row carries.
        public required Vector3 Velocity { get; init; }

        /// `LocalTeleport`'s `flags`. Every row is 1, the bit the momentum gate
        /// (1993) tests, so the gate writes the survivor to `m_velocity`.
        public int Flags { get; init; } = 1;
    }

    private static readonly Case[] Cases =
    [
        // Interior: no axis is clamped, so the velocity passes through whole.
        new() { Name = "interior", Position = new(128, 128, 40), Velocity = new(3, -4, 5) },
        // 1914-1925's low branch: a position at or below zero clamps the axis to
        // 0.1 and zeroes the velocity component that points outward (negative X),
        // keeping the one that points inward.
        new() { Name = "x-low-edge", Position = new(0, 128, 40), Velocity = new(-2, 3, 0) },
        // 1920-1924's high branch: a position at or beyond RegionSizeX clamps to
        // RegionSizeX - 0.1 and zeroes a positive X, keeping a negative one.
        new() { Name = "x-high-edge", Position = new(256, 128, 40), Velocity = new(2, -3, 0) },
        // 1927-1938 does the same pair on Y.
        new() { Name = "y-low-edge", Position = new(128, 0, 40), Velocity = new(3, -2, 0) },
        new() { Name = "y-high-edge", Position = new(128, 256, 40), Velocity = new(-3, 2, 0) },
        // A corner clamps both axes and zeroes both outward components.
        new() { Name = "corner-high", Position = new(256, 256, 40), Velocity = new(2, 2, 0) },
        new() { Name = "corner-low", Position = new(0, 0, 40), Velocity = new(-2, -2, 0) },
        // The discriminating pair: at an edge only the OUTWARD component is
        // zeroed, so a positive X at the low edge and a negative X at the high
        // edge both survive. A clamp that zeroed both components at an edge, or
        // that keyed on the clamped position rather than the request's, answers
        // zero here.
        new() { Name = "inward-kept-low-x", Position = new(0, 128, 40), Velocity = new(2, 0, 0) },
        new() { Name = "inward-kept-high-x", Position = new(256, 128, 40), Velocity = new(-2, 0, 0) },
        // A non-finite velocity survives the clamp: `NaN < 0` and `NaN > 0` are
        // both false, so 1917 and 1922 leave it and the gate stores it. The high
        // edge is the case that tells a clamp reading `>=` against a `NaN` apart
        // from one that dropped it.
        new() { Name = "nan-x-interior", Position = new(128, 128, 40), Velocity = new(float.NaN, 3, 0) },
        new() { Name = "nan-x-high-edge", Position = new(256, 128, 40), Velocity = new(float.NaN, 0, 0) },
        // Infinities are zeroed outward at an edge and kept inside, by the same
        // two comparisons (`inf > 0` is true at the high edge, `inf < 0` is false
        // at the low edge for a positive infinity).
        new()
        {
            Name = "inf-interior",
            Position = new(128, 128, 40),
            Velocity = new(float.PositiveInfinity, float.NegativeInfinity, 0),
        },
        new() { Name = "inf-pos-high-edge", Position = new(256, 128, 40), Velocity = new(float.PositiveInfinity, 0, 0) },
        new() { Name = "inf-neg-low-edge", Position = new(0, 128, 40), Velocity = new(float.NegativeInfinity, 0, 0) },
        // Very large finite values are kept inside the region: the pin sets no
        // bound on the momentum, so `m_velocity` carries what the call sent.
        new() { Name = "large", Position = new(128, 128, 40), Velocity = new(1e6f, -1e6f, 0) },
        new() { Name = "max-finite", Position = new(128, 128, 40), Velocity = new(float.MaxValue, 0, 0) },
    ];

    private static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine(
                "usage: LocalTeleportOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        try
        {
            // SceneHelpers loads the simulator service assemblies relative to
            // the working directory (the script oracle's note applies here too).
            Directory.SetCurrentDirectory(AppContext.BaseDirectory);
            string text = Capture(args[3]);
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "local-teleport.txt"), text, args[0]);
            Console.Out.Write(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static string Capture(string revision)
    {
        StringBuilder body = new();
        body.Append("# The local teleport's velocity: `ScenePresence.LocalTeleport` (1909-2000) over a\n");
        body.Append("# real TestScene presence at Pin10, one case per region edge and one for a corner\n");
        body.Append("# and for each kind of non-finite or very large velocity the row names.\n");
        body.Append("# Regenerate with `cargo xtask local-teleport generate`; verify with `cargo xtask local-teleport verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append(
            "# columns: name in_x in_y in_z in_vx in_vy in_vz out_x out_y out_z out_vx out_vy out_vz actor\n");
        body.Append(
            "# `in_*` is the `newpos` and `newvel` the case hands `LocalTeleport` (1909); `out_*` is\n");
        body.Append(
            "# `OffsetPosition` (`m_pos`, 856-858) and `Velocity` (`m_velocity`, 875-889) after the call.\n");
        body.Append(
            "# The region is `Constants.RegionSize` (256) on both axes - `SceneHelpers.cs` 124 hands it\n");
        body.Append(
            "# to `SetupScene`, which sets `RegionInfo.RegionSizeX/Y` at 149-150 - and every row's `flags`\n");
        body.Append(
            "# is 1, the bit the momentum gate (1993-1997) tests, so the gate writes the clamped survivor\n");
        body.Append(
            "# to `m_velocity`. With `flags` 1 the `(flags & 0x1e)` branch at 1955 is not taken, so no\n");
        body.Append(
            "# flying or look-at flag runs and no `SendLocalTeleport` packet goes out: the row records the\n");
        body.Append(
            "# clamp and the gate and nothing beside them.\n");
        body.Append(
            "# The boundary clamp (1914-1938) zeroes an axis's outward velocity component where the\n");
        body.Append(
            "# position is clamped and keeps the inward one. A `NaN` survives it wherever the row sits,\n");
        body.Append(
            "# because `NaN < 0` and `NaN > 0` are both false; an infinity survives it only inside the\n");
        body.Append(
            "# region, where neither test fires, and an edge zeroes one because `inf > 0` and `-inf < 0`\n");
        body.Append(
            "# are both true. `out_v*` is therefore the velocity the clamp left - the figures\n");
        body.Append(
            "# `local_teleport_replay.rs` holds Ferroan's clamp against, at bit equality.\n");
        body.Append(
            "# `out_x`/`out_y`/`out_z` are the pin's placement, recorded for context and not compared:\n");
        body.Append(
            "# `TestLandRestrictions` (Scene.cs 4593-4647) runs between the boundary clamp and the write,\n");
        body.Append(
            "# and the rig's presence is a god (`IsGod`, Scene.Permissions.cs 883, true with no\n");
        body.Append(
            "# `OnIsAdministrator` handler registered), so it returns true at 4606-4607 after narrowing\n");
        body.Append(
            "# `posX`/`posY` into `[0, Size - 0.5]` (4595-4603) - a narrowing that does not bind here,\n");
        body.Append(
            "# because it tests against `Size` itself (4598, 4602) and the boundary clamp has already put\n");
        body.Append(
            "# the position at 0.1 or `Size - 0.1`, strictly inside. The Z floor (1949-1953) does not bind\n");
        body.Append(
            "# either at the rows' Z of 40. Ferroan's own placement is\n");
        body.Append(
            "# `place_teleport`, pinned by the tests beside it, and is not this row's subject.\n");
        body.Append(
            "# `actor` is zero on every row: the rig removes the presence's physics actor\n");
        body.Append(
            "# (`RemoveFromPhysicalScene`, 1821), because `BasicPhysicsActor.SetMomentum` (220-222) is a\n");
        body.Append(
            "# no-op and the `Velocity` getter reads through `PhysicsActor.Velocity`, which would shadow\n");
        body.Append(
            "# the `m_velocity` the gate wrote. The clamp reads no actor, so what these rows record is the\n");
        body.Append(
            "# pin's clamp on the real path; only the actor's own momentum - a no-op on BasicPhysics - is\n");
        body.Append(
            "# absent, and the Jolt character's `SetMomentum` (JoltCharacter.cs 378-382) needs native Jolt\n");
        body.Append("# that BasicPhysics does not load.\n");

        var helpers = new SceneHelpers();
        TestScene scene = helpers.SetupScene();
        for (int index = 0; index < Cases.Length; index++)
        {
            body.Append(RunCase(scene, Cases[index], index));
            body.Append('\n');
        }
        return body.ToString();
    }

    private static string RunCase(TestScene scene, Case c, int index)
    {
        // A presence per case, so a teleport one case leaves cannot reach the
        // next. A distinct UUID tail per case, for the reason the stand oracle
        // gives.
        ScenePresence sp = SceneHelpers.AddScenePresence(scene, TestHelpers.ParseTail(0x200 + index));

        // Actor-free, so the velocity the gate writes is the velocity the getter
        // answers (the header's reason). A no-op when the presence holds no actor.
        sp.RemoveFromPhysicalScene();

        // The call the row ports, through the pin's own door.
        sp.LocalTeleport(c.Position, c.Velocity, Vector3.UnitY, c.Flags);

        // The readback, off the pin's object and never echoed.
        Vector3 position = sp.OffsetPosition;
        Vector3 velocity = sp.Velocity;
        bool actor = sp.PhysicsActor != null;

        StringBuilder line = new();
        line.Append(c.Name).Append(' ');
        AppendVector(line, c.Position);
        AppendVector(line, c.Velocity);
        AppendVector(line, position);
        AppendVector(line, velocity);
        line.Append(actor ? 1 : 0);
        return line.ToString();
    }

    private static void AppendVector(StringBuilder line, Vector3 value)
    {
        AppendFloat(line, value.X);
        line.Append(' ');
        AppendFloat(line, value.Y);
        line.Append(' ');
        AppendFloat(line, value.Z);
        line.Append(' ');
    }

    private static void AppendFloat(StringBuilder line, float value) =>
        line.Append(value.ToString("R", CultureInfo.InvariantCulture));

    private static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }
        if (!File.Exists(path))
        {
            throw new InvalidOperationException("missing " + path);
        }
        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
        {
            throw new InvalidOperationException(path + " does not match this pin");
        }
    }
}
