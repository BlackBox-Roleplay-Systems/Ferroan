// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Ground truth for Q569f (P5.80f), the EnvironmentSettings and ExtEnvironment
// capabilities' three reply bodies, the two bodies EnvironmentModule builds
// with LLSDxmlEncode2 itself, and — the two setters this row lands — the
// request bodies SetExtEnvironmentSettings (508-674) and SetEnvironmentSettings
// (721-807) deserialise and what FromOSD, FromWLOSD, FromAssetOSD and Clone
// leave stored on the cell afterwards.
//
// Everything recorded here runs through the pinned assemblies: `ViewerEnvironment`,
// `DayCycle`, `SkyData` and `WaterData` from OpenSim.Framework at the pin, and
// `OSDParser.SerializeLLSDXmlToBytes`, `OSDParser.Deserialize` and
// `LLSDxmlEncode2` from the UtopiaSkye.OpenMetaverse 1.2.9 packages the pin
// references. Nothing is computed by Ferroan, so the recorded bytes are the
// pinned ones and not a Ferroan round trip. The Rust ports assert them in
// crates/ferroan-region/src/environment_caps.rs and
// crates/ferroan-scene/src/viewer_environment.rs.
//
//   pin (the methods called, with the line each is cited from)
//     OpenSim.Framework/ViewerEnvironment.cs   FromOSDString          513-526
//     OpenSim.Framework/ViewerEnvironment.cs   FromOSD                331-368
//     OpenSim.Framework/ViewerEnvironment.cs   FromWLOSD              111-121
//     OpenSim.Framework/ViewerEnvironment.cs   FromAssetOSD           407-440
//     OpenSim.Framework/ViewerEnvironment.cs   Clone                  542-549
//     OpenSim.Framework/ViewerEnvironment.cs   ToOSD                  442-453
//     OpenSim.Framework/ViewerEnvironment.cs   ToWLOSD                123-129
//     OpenSim.Framework/ViewerEnvironment.cs   ToCapBytes             468-492
//     OpenSim.Framework/ViewerEnvironment.cs   ToCapWLBytes           494-511
//     OpenSim.Framework/ViewerEnvironment.cs   DefaultToOSD           551-570
//     OpenSim.Framework/ViewerDaycycle.cs      DayCycle.FromWLOSD      65-115
//     OpenSim.Framework/ViewerDaycycle.cs      DayCycle.ToWLOSD        117-137
//     OpenSim.Framework/ViewerDaycycle.cs      replaceWaterFromOSD    139-162
//     OpenSim.Framework/ViewerDaycycle.cs      replaceSkyFromOSD      164-190
//     OpenSim.Framework/ViewerDaycycle.cs      DayCycle.FromOSD       192-304
//     OpenSim.Framework/ViewerDaycycle.cs      DayCycle.ToOSD         306-375
//     OpenSim.Framework/ViewerWater.cs         WaterData.FromWLOSD     51-69
//     OpenSim.Framework/ViewerWater.cs         WaterData.ToWLOSD       71-89
//     OpenSim.Framework/ViewerWater.cs         WaterData.FromOSD       91-122
//     OpenSim.Framework/ViewerWater.cs         WaterData.ToOSD        124-143
//     OpenSim.Framework/ViewerSky.cs           SkyData.ToWLOSD        230-260
//     OpenSim.Framework/ViewerSky.cs           SkyData.ToOSD          262-324
//     OpenSim.Framework/ViewerSky.cs           SkyData.FromOSD        326-452
//     OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//                                             DeleteExtEnvironmentSettings 439-446
//                                             GetExtEnvironmentSettings 493-500
//                                             SetExtEnvironmentSettings 508-674
//                                             GetEnvironmentSettings 706-713
//                                             SetEnvironmentSettings  721-807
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
// The setters' own reply bodies are built with `LLSDxmlEncode2` at 646-651 and
// 797-805 and need a scene, an asset service and a request, so they stay cited
// from source and witnessed by the Ferroan tests alone. What is recorded for
// them is the half the port has to reproduce: the body each deserialises (581,
// 756) and the shape tests it makes before mutating (582-590, 634, 767), the
// day-asset documents 593-608 fetches through `m_assetService.Get` and hands to
// `FromAssetOSD` at 604/606, and the cell each of those mutations leaves stored.
// The four document kinds are `water`, `daycycle`, `sky` — the three `type`
// values `FromAssetOSD` branches on (416, 423, 429) — and one whose `type` none
// of them names, so the false 415 initialises and 439 returns, having changed
// nothing, has bytes behind it.
//
// Every record is one line and `bytes=` is always last, so the rig checks the
// invariant before writing rather than leaving it to a diff: no head field may
// carry a space or a newline, and no body may carry a newline. A record that
// would split the Rust reader fails the run.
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
    // A fresh environment per recording; `Load` at the foot of the file says
    // why.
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

// ---------------------------------------------------------------------------
// The two setters this row lands. SetExtEnvironmentSettings (508-674) and
// SetEnvironmentSettings (721-807) answer with a body EnvironmentModule builds
// with LLSDxmlEncode2 at 646-651 and 797-805, and neither is reachable from
// here: both need a scene, a presence, a permission check and a request. What
// is recorded is the other half of each, the part the port has to reproduce.
// ---------------------------------------------------------------------------

// (a) The request bodies the setters read.
//
// SetExtEnvironmentSettings 581 deserialises the request, 582 tests `is OSDMap`
// and 584 takes the one key `environment`; 589 casts its value to an OSDMap and
// 590 tests a `day_asset` with no `day_cycle` beside it, which both cells fail
// because each carries one, so 615 hands the inner map to FromOSD. 634 is the
// other shape: `req is OSDArray` takes the whole body as a legacy WindLight
// array, and 636-637 builds a *fresh* environment for it. SetEnvironmentSettings
// 756 deserialises and 767 refuses anything that is not an OSDArray before
// 776-777 makes the same fresh-environment read.

// The map form 582-615 reads: one key, `environment`, holding the cell's own
// ToOSD (442-453).
static OSDMap MapForm(ViewerEnvironment env) => new() { ["environment"] = env.ToOSD() };

// The same body with `env_version` taken out of the inner map, which is the
// input that reaches FromOSD's `++version` (353-354) instead of the assignment
// at 352. The copy is built key by key rather than by removing one, so the
// surviving keys keep the order ToOSD inserted them in.
static OSDMap VersionlessForm(ViewerEnvironment env)
{
    OSDMap copy = new();
    foreach (KeyValuePair<string, OSD> pair in (OSDMap)env.ToOSD())
    {
        if (pair.Key != "env_version")
            copy[pair.Key] = pair.Value;
    }
    return new OSDMap { ["environment"] = copy };
}

// (b) The day-asset documents 593-608 fetches through `m_assetService.Get` and
// 601 deserialises before 604/606 hand it to FromAssetOSD. Each is built from
// the pin's own type and serialised with that type's ToOSD, so the document is
// the pinned encoder's output and not an LLSD literal written by hand:
// WaterData.ToOSD (ViewerWater.cs 124-143) stamps `type` `water`, SkyData.ToOSD
// (ViewerSky.cs 262-324) stamps `sky`, DayCycle.ToOSD (ViewerDaycycle.cs
// 306-375) stamps `daycycle`, and the fourth is the water document with `type`
// replaced by a value none of the three branches (416, 423, 429) names, so the
// false 415 initialises and 439 returns, having changed nothing, has bytes
// behind it.
//
// The fields are moved off each type's defaults, because a document that is not
// read has to differ from one that is: a port that answered every asset with
// its own default frame would still match a document left at the defaults.

static OSDMap WaterDocument()
{
    WaterData water = new()
    {
        waterFogColor = new Vector3(0.117f, 0.243f, 0.365f),
        waterFogDensity = 4.5f,
        blurMultiplier = 0.09f,
        normScale = new Vector3(3f, 2.5f, 2f),
        underWaterFogMod = 0.4f,
        normalMap = new UUID("22222222-2222-2222-2222-222222222222"),
    };
    return water.ToOSD();
}

static OSDMap DayCycleDocument()
{
    DayCycle cycle = new() { Name = "AssetDay" };
    SkyData sky = new();
    ViewerEnvironment.convertFromAngles(sky, 0.4f, 5.2f);
    cycle.skyframes["AssetSky"] = sky;
    cycle.skyTrack0.Add(new DayCycle.TrackEntry(0f, "AssetSky"));
    WaterData water = new() { waterFogDensity = 7.25f };
    cycle.waterframes["AssetWater"] = water;
    cycle.waterTrack.Add(new DayCycle.TrackEntry(-1f, "AssetWater"));
    return cycle.ToOSD();
}

static OSD SkyDocument()
{
    SkyData sky = new()
    {
        cloud_color = new Vector3(0.61f, 0.41f, 0.21f),
        gamma = 1.4f,
        max_y = 2200f,
        dome_radius = 18000f,
        star_brightness = 12f,
        sunlight_color = new Vector4(0.9f, 0.8f, 0.7f, 0.4f),
    };
    // The pin's own helper (157-164), so sun_rotation and moon_rotation are a
    // real rotation and not two numbers typed in. SkyData.ToOSD emits them and
    // SkyData.FromOSD (326-452) reads them, while SkyData.ToWLOSD (230-260)
    // answers the angles and the lightnorm derived from them, so the document
    // and the witness below are connected only through the pin.
    ViewerEnvironment.convertFromAngles(sky, 1.1f, 2.3f);
    return sky.ToOSD();
}

static OSDMap UnknownDocument()
{
    OSDMap document = WaterDocument();
    document["type"] = "unknown";
    return document;
}

foreach ((string name, string cell) in cells)
{
    ViewerEnvironment env = Load(cell, name);

    // (a) The three bodies, recorded before their witnesses so a reader meets
    // the input first. `setwl` carries the same bytes as the `wlosd` record
    // above and is emitted under its own kind anyway, so the Rust test keys on
    // one name per handler rather than on one record serving two.
    OSDMap mapBody = MapForm(env);
    EmitOSD(sb, $"setmap cell={name}", mapBody);
    OSDMap novBody = VersionlessForm(env);
    EmitOSD(sb, $"setnov cell={name}", novBody);
    OSDArray wlBody = (OSDArray)env.ToWLOSD(nil, region);
    EmitOSD(sb, $"setwl cell={name}", wlBody);

    // (c) What each mutation stores, for the two map forms.
    //
    // Each witness is taken off the bytes recorded for the input and not off
    // the tree the rig built, because 581 deserialises a request: the walk
    // below is 581, 582, 584 and 589 in order, and the cell it mutates is a
    // fresh load of the same cell, which is what 559/576 hands 615 when the
    // region already holds it. `m_DefaultEnv.Clone()` at 587 is the other
    // starting point and has no record: 587 is reached only when neither the
    // region nor the parcel holds a cell, and `m_DefaultEnv` would be the 170
    // fallback all the same, 151-170's load needing an asset service the rig has
    // none of.
    foreach ((string input, OSDMap body) in new (string, OSDMap)[]
    {
        ("setmap", mapBody),
        ("setnov", novBody),
    })
    {
        ViewerEnvironment mutated = Load(cell, name);
        mutated.FromOSD(InnerEnvironment(body));

        // ToOSD beside ToWLOSD, because ToWLOSD (123-129) carries only the
        // cycle and FromOSD stores the version, the day length and offset, the
        // flags and the altitudes as well. `setnov` exists to exercise 353-354,
        // and 352's value is the only thing the two `storeosd` records can
        // differ in, so without them the version-less input would witness
        // nothing at all.
        EmitOSD(sb, $"storeosd input={input} cell={name}", mutated.ToOSD());
        EmitOSD(sb, $"storewl input={input} cell={name}", mutated.ToWLOSD(nil, region));
    }

    // (c) The array form. 636-637 and 776-777 both build a fresh environment
    // and call FromWLOSD on it, so the cell the region held is discarded whole.
    // ToWLOSD cannot show that, 116 replacing the cycle anyway, but ToOSD shows
    // the version and the day offset a fresh environment answers rather than
    // the cell's: 0 and 57600, not the cell's 3 and 0.
    ViewerEnvironment fresh = new();
    fresh.FromWLOSD(ArrayBody(wlBody));
    EmitOSD(sb, $"storeosd input=setwl cell={name}", fresh.ToOSD());
    EmitOSD(sb, $"storewl input=setwl cell={name}", fresh.ToWLOSD(nil, region));

    // (c) Clone() 542-549, which is ToOSD into a fresh ViewerEnvironment and
    // back through FromOSD and not a bitwise copy: the clone's version comes
    // from 352's assignment and its cycle from a second DayCycle.FromOSD. It is
    // recorded so the port's clone_via_osd has a tree to be compared against.
    //
    // It is not the tree the `osd` record above holds, and the difference is
    // the pin's: SkyData.FromOSD reads absorption_config's second element into
    // abscoefA again at ViewerSky.cs 335 and never into abscoefB, so a sky that
    // has been through one FromOSD answers absorption_config[0] with the
    // document's second coefficient and absorption_config[1] with the type's
    // own default. The two `storeosd` records above carry the same divergence,
    // because the map form's body is a ToOSD and 615 reads it straight back;
    // `storeosd input=setwl` does not, because DayCycle.FromWLOSD reaches
    // SkyData.FromWLOSD, which leaves both coefficients alone.
    //
    // Recorded as the pin answers and not as it should: whether the port
    // reproduces the divergence is a decision AGENTS.md section 1 owes its own
    // file under docs/tranquillity-bugs/, which is not this rig's to make.
    EmitOSD(sb, $"cloneosd cell={name}", env.Clone().ToOSD());
}

// (b) and (c) together for the documents: the document, then what
// FromAssetOSD leaves stored on each cell. 602-606 takes the frame name from
// the request's `day_name` when it is an OSDString and passes null otherwise;
// the rig records the null path, so each frame is named by the replace method's
// own fallback at ViewerDaycycle.cs 142-143 and 167-168. The `Sky` name is
// visible in the recorded body and the `Water` one is not, DayCycle.ToWLOSD
// 117-137 writing the water element at array[3] with no key for it. Both cells
// are walked because the two replace methods clear only
// their own half, and the records show which: the two `input=water` bodies
// differ, each carrying the cell's own sky frames beside the new water frame,
// while the two `input=sky` and the two `input=daycycle` bodies are the same
// over both cells. replaceSkyFromOSD (177-187) clears the sky half and leaves
// the water half, and neither cell carries a water frame, so what those two
// pairs agree on is the document and not the cell; FromAssetOSD's daycycle arm
// (423-428) replaces the cycle whole and so cannot depend on the cell at all.
foreach ((string asset, OSD document) in new (string, OSD)[]
{
    ("water", WaterDocument()),
    ("daycycle", DayCycleDocument()),
    ("sky", SkyDocument()),
    ("unknown", UnknownDocument()),
})
{
    EmitOSD(sb, $"assetdoc name={asset}", document);

    foreach ((string name, string cell) in cells)
    {
        ViewerEnvironment mutated = Load(cell, name);
        mutated.FromAssetOSD(null, ParseBody(OSDParser.SerializeLLSDXmlToBytes(document)));
        EmitOSD(sb, $"storewl input={asset} cell={name}", mutated.ToWLOSD(nil, region));
    }
}

// A fresh environment per recording. ToCapBytes memoizes its bytes in
// m_cachedbytes (476-487) and only InvalidateCaches (459-466) clears them, so a
// second call on one instance answers the first call's bytes whatever parcel it
// is asked for; sharing one instance across the parcel loop would record the -1
// body twice more. The port models no cache, so each recording has to be the
// bytes one parcel's own cell produces. The setters' records below need the same
// thing for a different reason: FromOSD, FromWLOSD and FromAssetOSD all mutate
// the instance they are called on, so every mutation is recorded against a cell
// loaded again rather than against one an earlier record already changed.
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

// The walk 581-589 makes over a recorded body: deserialise it, require the
// OSDMap 582 tests for, take the `environment` 584 looks up and cast the value
// the way 589 does. A body that does not survive the walk fails the run rather
// than handing FromOSD a null, which 333-334 would answer with a no-op and the
// rig would then record as a witness.
static OSDMap InnerEnvironment(OSD body)
{
    OSD parsed = ParseBody(OSDParser.SerializeLLSDXmlToBytes(body));
    if (parsed is not OSDMap)
    {
        Console.Error.WriteLine("a recorded setter body is not the OSDMap 582 tests for");
        Environment.Exit(1);
    }
    OSDMap map = (OSDMap)parsed;
    if (!map.TryGetValue("environment", out OSD env))
    {
        Console.Error.WriteLine("a recorded setter body carries no `environment` key for 584");
        Environment.Exit(1);
    }
    if (env is not OSDMap)
    {
        Console.Error.WriteLine("the `environment` a recorded setter body carries is not an OSDMap for 589");
        Environment.Exit(1);
    }
    return (OSDMap)env;
}

// The same for the shape 634 and 767 test for, which is what 767's refusal
// exists to keep out of 777.
static OSDArray ArrayBody(OSD body)
{
    OSD parsed = ParseBody(OSDParser.SerializeLLSDXmlToBytes(body));
    if (parsed is not OSDArray)
    {
        Console.Error.WriteLine("a recorded setter body is not the OSDArray 634 and 767 test for");
        Environment.Exit(1);
    }
    return (OSDArray)parsed;
}

static OSD ParseBody(byte[] bytes)
{
    OSD parsed = OSDParser.Deserialize(bytes);
    if (parsed is null || parsed.Type == OSDType.Unknown)
    {
        Console.Error.WriteLine("a recorded body did not parse back, which 581 and 756 both require");
        Environment.Exit(1);
    }
    return parsed;
}

// One record, one line. The length is taken from the same serialisation as the
// text, so the two cannot disagree, and the line-per-case form is checked here
// rather than left to a diff: every head field has to be a `key=value` pair
// with no space or newline inside it, because the Rust reader matches pairs by
// substring in the head before ` bytes=`, and no body may carry a newline,
// because the reader splits records on lines.
static void EmitOSD(StringBuilder sb, string head, OSD value)
{
    if (head.Contains('\n') || head.Contains('\r'))
    {
        Console.Error.WriteLine($"a record's fields carry a newline: {head}");
        Environment.Exit(1);
    }
    string[] fields = head.Split(' ');
    for (int index = 1; index < fields.Length; ++index)
    {
        if (!fields[index].Contains('='))
        {
            Console.Error.WriteLine($"a record's field {fields[index]} is not a key=value pair: {head}");
            Environment.Exit(1);
        }
    }

    byte[] bytes = OSDParser.SerializeLLSDXmlToBytes(value);
    string text = Encoding.UTF8.GetString(bytes);
    if (text.Contains('\n') || text.Contains('\r'))
    {
        Console.Error.WriteLine($"a recorded body carries a newline, so the line-per-case form cannot hold it: {head}");
        Environment.Exit(1);
    }
    sb.Append($"{head} len={bytes.Length} bytes={text}\n");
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