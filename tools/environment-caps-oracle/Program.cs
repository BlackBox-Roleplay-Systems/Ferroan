// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Ground truth for Q569f (P5.80f), the EnvironmentSettings and ExtEnvironment
// capabilities' three reply bodies and the two bodies EnvironmentModule builds
// with LLSDxmlEncode2 itself.
//
// Everything recorded here runs through the pinned assemblies: `ViewerEnvironment`
// from OpenSim.Framework at the pin, and `OSDParser.SerializeLLSDXmlToBytes`
// and `LLSDxmlEncode2` from the UtopiaSkye.OpenMetaverse 1.2.9 packages the pin
// references. Nothing is computed by Ferroan, so the recorded bytes are the
// pinned ones and not a Ferroan round trip. The Rust ports assert them in
// crates/ferroan-region/src/environment_caps.rs and
// crates/ferroan-scene/src/viewer_environment.rs.
//
//   pin (the methods called, with the line each is cited from)
//     OpenSim.Framework/ViewerEnvironment.cs   FromOSDString          513-526
//     OpenSim.Framework/ViewerEnvironment.cs   ToOSD                  442-453
//     OpenSim.Framework/ViewerEnvironment.cs   ToWLOSD                123-129
//     OpenSim.Framework/ViewerEnvironment.cs   ToCapBytes             468-492
//     OpenSim.Framework/ViewerEnvironment.cs   ToCapWLBytes           494-511
//     OpenSim.Framework/ViewerEnvironment.cs   DefaultToOSD           551-570
//     OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//                                             DeleteExtEnvironmentSettings 439-446
//                                             GetExtEnvironmentSettings 493-500
//                                             GetEnvironmentSettings 706-713
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// The two cells are the environment-module oracle's own, copied so this rig
// needs no fixture of its own: a one-frame sky cycle and a two-frame blend. The
// parcel ids cover the three answers `DefaultToOSD`'s `parcel >= 0` test (559,
// 567) can take — the `-1` the region arm leaves, the `0` that separates a `>= 0`
// test from a `> 0` one, and an ordinary local id — and the region ids cover the
// zero uuid `LLSDxmlEncode.AddElem(string, UUID)` renders as `<uuid />` (656-670)
// beside a real one.
//
// usage: EnvironmentCapsOracle generate|verify <directory>

using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;

const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

if (args.Length != 2 || (args[0] != "generate" && args[0] != "verify"))
{
    Console.Error.WriteLine("usage: EnvironmentCapsOracle generate|verify <directory>");
    return 2;
}

string action = args[0];
string directory = Path.GetFullPath(args[1]);

// The environment-module oracle's `SingleFrameCell` and `BlendCycleCell`.
(string Name, string Cell)[] cells =
{
    (
        "single",
        """{"day_cycle":{"name":"T","frames":{"dawn":{"type":"sky","sun_rotation":[0,0,0.7071067811865476,0.7071067811865476],"moon_rotation":[0,0,0,1]}},"tracks":[[],[{"key_keyframe":0.0,"key_name":"dawn"}]]},"day_length":14400,"day_offset":0,"env_version":3}"""
    ),
    (
        "blend",
        """{"day_cycle":{"name":"T","frames":{"a":{"type":"sky","sun_rotation":[0,0,0.7071067811865476,0.7071067811865476],"moon_rotation":[0,0,0,1]},"b":{"type":"sky","sun_rotation":[0,0.7071067811865476,0,0.7071067811865476],"moon_rotation":[0.5,0.5,0.5,0.5]}},"tracks":[[],[{"key_keyframe":0.0,"key_name":"a"},{"key_keyframe":0.5,"key_name":"b"}]]},"day_length":14400,"day_offset":0,"env_version":3}"""
    ),
};

UUID region = new("11111111-1111-1111-1111-111111111111");
UUID nil = new();
// The four ids the port's tests name: `-1` the region arm's, `0` the one that
// separates `DefaultToOSD`'s `parcel >= 0` (559, 567) from a `> 0` test, `1`
// the local id the region's own parcel fixture holds and so the id a real
// delete or get reaches, and `7` an ordinary one.
int[] parcels = { -1, 0, 1, 7 };

var sb = new StringBuilder();
sb.Append("# Q569f environment-caps oracle\n");
sb.Append($"# pin {Pin}\n");
sb.Append("# ViewerEnvironment from OpenSim.Framework at the pin; OSDParser and\n");
sb.Append("# LLSDxmlEncode2 from UtopiaSkye.OpenMetaverse 1.2.9\n");

foreach ((string name, string cell) in cells)
{
    // A fresh environment per recording. ToCapBytes memoizes its bytes in
    // m_cachedbytes (476-487) and only InvalidateCaches (459-466) clears them,
    // so a second call on one instance answers the first call's bytes whatever
    // parcel it is asked for; sharing one instance across the parcel loop below
    // would record the -1 body twice more. The port models no cache, so each
    // recording has to be the bytes one parcel's own cell produces.
    static ViewerEnvironment Load(string cell, string name)
    {
        ViewerEnvironment env = ViewerEnvironment.FromOSDString(cell);
        if (env is null)
        {
            Console.Error.WriteLine($"the cell {name} did not load");
            Environment.Exit(1);
        }
        return env;
    }

    ViewerEnvironment env = Load(cell, name);

    // The cell itself, so the port's test reads its input from this fixture and
    // not from a copy of the literal above. The two cells carry no newline, so
    // the line-per-case form holds.
    sb.Append($"cell name={name} bytes={cell}\n");

    // ToOSD, the tree all three bodies carry. Recorded on its own so a port that
    // builds the outer map correctly and the inner one wrongly still differs.
    sb.Append($"osd cell={name} len={SerializeLength(env.ToOSD())} bytes={Serialize(env.ToOSD())}\n");
    // ToWLOSD(message, region), the tree ToCapWLBytes serializes at 505-506.
    sb.Append(
        $"wlosd cell={name} message={nil} region={region} " +
        $"len={SerializeLength(env.ToWLOSD(nil, region))} bytes={Serialize(env.ToWLOSD(nil, region))}\n");

    // ToCapBytes(regionID, parcelID), 468-492: the ExtEnvironment get's body.
    foreach (int parcel in parcels)
    {
        byte[] bytes = Load(cell, name).ToCapBytes(region, parcel);
        sb.Append($"cap cell={name} region={region} parcel={parcel} len={bytes.Length} bytes={Text(bytes)}\n");
    }

    // ToCapWLBytes(UUID.Zero, regionID), 494-511: the EnvironmentSettings get's
    // body. The message id is the zero the handler passes at 703.
    byte[] wl = env.ToCapWLBytes(nil, region);
    sb.Append($"capwl cell={name} message={nil} region={region} len={wl.Length} bytes={Text(wl)}\n");

    // The memoisation above, recorded rather than asserted: one instance asked
    // for two parcels answers the first parcel's bytes both times, which is what
    // 476-487 does and what a port with no cache cannot reproduce. Every mutating
    // member calls InvalidateCaches (Q569b), so a cached body never outlives the
    // state it describes and the omission stays invisible to a viewer.
    ViewerEnvironment cached = Load(cell, name);
    byte[] first = cached.ToCapBytes(region, -1);
    byte[] second = cached.ToCapBytes(region, 7);
    sb.Append(
        $"capcache cell={name} first={first.Length} second={second.Length} " +
        $"same={first.AsSpan().SequenceEqual(second)}\n");

    // DefaultToOSD(regionID, parcel), 551-570, serialized at 484 by the
    // ExtEnvironment get's default arm. The region arm never reaches it.
    foreach (int parcel in parcels)
    {
        OSD def = ViewerEnvironment.DefaultToOSD(region, parcel);
        sb.Append(
            $"default region={region} parcel={parcel} " +
            $"len={SerializeLength(def)} bytes={Serialize(def)}\n");
    }
}

// The two bodies EnvironmentModule builds with LLSDxmlEncode2 rather than the
// OSD parser. DeleteExtEnvironmentSettings 439-446 is the delete's success
// body; the array form at 493-500 and 706-713 is what each get answers when
// its serializing method answers null.
foreach (UUID target in new[] { region, nil })
{
    var deleted = LLSDxmlEncode2.Start();
    LLSDxmlEncode2.AddMap(deleted);
    LLSDxmlEncode2.AddElem("messageID", nil, deleted);
    LLSDxmlEncode2.AddElem("regionID", target, deleted);
    LLSDxmlEncode2.AddElem("success", true, deleted);
    LLSDxmlEncode2.AddEndMap(deleted);
    byte[] success = LLSDxmlEncode2.EndToBytes(deleted);
    sb.Append($"delete region={target} len={success.Length} bytes={Text(success)}\n");

    var empty = LLSDxmlEncode2.Start();
    LLSDxmlEncode2.AddArray(empty);
    LLSDxmlEncode2.AddMap(empty);
    LLSDxmlEncode2.AddElem("messageID", nil, empty);
    LLSDxmlEncode2.AddElem("regionID", target, empty);
    LLSDxmlEncode2.AddEndMap(empty);
    LLSDxmlEncode2.AddEndArray(empty);
    byte[] nullbody = LLSDxmlEncode2.EndToBytes(empty);
    sb.Append($"nullbody region={target} len={nullbody.Length} bytes={Text(nullbody)}\n");
}

// The length is recorded beside every body so a port comparing text alone still
// has to agree on the byte count, and so a body carrying a newline is visible
// here rather than in a diff.
static string Serialize(OSD value) => Text(OSDParser.SerializeLLSDXmlToBytes(value));

static int SerializeLength(OSD value) => OSDParser.SerializeLLSDXmlToBytes(value).Length;

static string Text(byte[] bytes) => Encoding.UTF8.GetString(bytes);

byte[] encoded = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(sb.ToString());
string digest = Convert.ToHexString(SHA256.HashData(encoded)).ToLowerInvariant();
Directory.CreateDirectory(directory);
string casesPath = Path.Combine(directory, "cases.txt");
string digestPath = Path.Combine(directory, "digest.txt");

if (action == "verify")
{
    if (!File.Exists(casesPath) || !File.Exists(digestPath))
    {
        Console.Error.WriteLine("environment-caps fixture is missing");
        return 1;
    }
    byte[] stored = File.ReadAllBytes(casesPath);
    string storedDigest = File.ReadAllText(digestPath).Trim();
    if (!stored.AsSpan().SequenceEqual(encoded) || storedDigest != digest)
    {
        Console.Error.WriteLine($"environment-caps fixture differs: {digest}");
        return 1;
    }
}
else
{
    File.WriteAllBytes(casesPath, encoded);
    File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
}

Console.WriteLine($"environment-caps: {digest}");
return 0;