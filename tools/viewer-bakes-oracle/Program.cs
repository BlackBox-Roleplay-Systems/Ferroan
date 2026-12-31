// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Collections.Specialized;
using System.Globalization;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Xml;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Framework.Capabilities;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Avatar.Gestures;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

namespace Ferroan.ViewerBakesOracle;

static class Program
{
    static readonly UUID Agent = new UUID("00000000-0000-0000-0000-000000000001");
    static readonly UUID Session = new UUID("00000000-0000-0000-0000-000000000002");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ViewerBakesOracle generate|verify <directory> --revision <40 hex>");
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
            Publish(Path.Combine(directory, "cases.json"), json, args[0]);
            Console.WriteLine("viewer-bakes oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine("viewer-bakes oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
            return 1;
        }
        finally
        {
            Console.SetOut(report);
        }
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
            File.WriteAllText(path, text, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != text)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
    }

    static JsonObject Capture()
    {
        using Wire wire = Wire.Open();
        var wearables = new JsonArray
        {
            WearableCase(wire, "defaults", AvatarWearable.DefaultWearables, 0),
            WearableCase(wire, "two-layer-shirt", TwoLayerShirt(), 0),
            WearableCase(wire, "empty", EmptyWearables(), 0),
            WearableCase(wire, "serial-minus-one", AvatarWearable.DefaultWearables, -1),
            AddCase(wire, "nil-item", new[] { (UUID.Zero, Id(1)) }),
            AddCase(wire, "duplicate-item", new[] { (Id(1), Id(2)), (Id(1), Id(3)) }),
            AddCase(wire, "sixth-layer", new[]
            {
                (Id(1), Id(0x11)), (Id(2), Id(0x12)), (Id(3), Id(0x13)),
                (Id(4), Id(0x14)), (Id(5), Id(0x15)), (Id(6), Id(0x16))
            })
        };
        // HandleAgentTextureCached returns before a reply when the agent is not in the scene.
        JsonObject absent = CachedCase(wire, "absent", null, 0, false, new[] { Query(UUID.Zero, 8) });
        wire.Seat();
        var cached = new JsonArray
        {
            CachedCase(wire, "null-cache", null, 0, true, new[] { Query(UUID.Zero, 8) }),
            CachedCase(wire, "match", CacheWith(8, Id(0xc8), Id(0xd8)), 0, true, new[] { Query(Id(0xc8), 8) }),
            CachedCase(wire, "mismatch", CacheWith(8, Id(0xc8), Id(0xd8)), 0, true, new[] { Query(Id(0xe8), 8) }),
            CachedCase(wire, "out-of-range", CacheWith(8, Id(0xc8), Id(0xd8)), 0, true, new[] { Query(UUID.Zero, 255) }),
            absent,
            CachedCase(wire, "serial-minus-four", null, -4, true, new[] { Query(UUID.Zero, 8) })
        };
        return new JsonObject
        {
            ["default_texture"] = AppearanceManager.DEFAULT_AVATAR_TEXTURE.ToString(),
            ["max_bytes"] = 6000000,
            ["wearables"] = wearables,
            ["cached"] = cached,
            ["set_appearance"] = SetAppearance(),
            ["is_now_wearing"] = IsNowWearing(),
            ["texture_bakes"] = TextureBakes(),
            ["upload"] = Upload(),
            ["validate"] = ValidateCases(),
            ["saved_item_asset"] = SavedItemAsset(),
            ["gesture_toggles"] = GestureToggles(),
            ["user_set_parse"] = UserSetParse(),
            ["json_rpc_root"] = JsonRpcRootCases()
        };
    }

    /// <summary>
    /// The `AgentSetAppearance` bake of Q52: the entry a viewer's bake pass
    /// sends, the pinned `AvatarAppearance.SetTextureEntries` conversion of
    /// it, and `GetBakesBytes` of the result, plus the two datagrams
    /// `AgentSetAppearancePacket` encodes to. Ferroan replays
    /// `packet_hex` and `packet_bare_hex` through its circuit and pins its
    /// conversion and its default entry against `incoming_hex` and
    /// `bakes_hex`. Face 8 carries a repeat the conversion drops — it copies
    /// the `TextureID` only — so the recorded wire entry and the recorded
    /// conversion are different bytes and a pass-through would match neither.
    /// Applying the entry a second time pins the unchanged appearance's
    /// `changed` as well.
    ///
    /// `absent_default` and `short_stub` pin the two incoming entries whose
    /// absent faces are *not* `DEFAULT_AVATAR_TEXTURE`: one whose default face
    /// is a real bake id, and one too short to carry a default face at all.
    /// `AbsentFaceFacts` measures what the pinned code does with them — the id
    /// an absent face reads, how many of the 45 faces `SetTextureEntries` then
    /// copies, its return value, and the conversion's `GetBakesBytes` — so a
    /// port that reads an absent face as the global default, or that writes
    /// the `GetBytes` form where the pin reads `GetBakesBytes`, is held to the
    /// C# bytes. On these two entries the two encoders of the same converted
    /// entry disagree (287 bytes against 141 and 87), which is the gap the
    /// review's `GetBakesBytes` FIX closes; the shipped entry above is the one
    /// shape where they coincide, and both are recorded.
    /// </summary>
    static JsonObject SetAppearance()
    {
        UUID def = AppearanceManager.DEFAULT_AVATAR_TEXTURE;
        string[] bakedText =
        {
            "aaaaaaaa-0000-4000-8000-000000000008",
            "aaaaaaaa-0000-4000-8000-000000000009",
            "aaaaaaaa-0000-4000-8000-00000000000a",
            "aaaaaaaa-0000-4000-8000-00000000000b"
        };
        var baked = bakedText.Select(UUID.Parse).ToArray();

        // The entry the viewer's bake pass sends: the default entry with
        // faces 8..=11 carrying the baked ids, as CreateFace and TextureID
        // build it, face 8 with a repeat on top, and its wire bytes.
        var incoming = new Primitive.TextureEntry(def);
        for (int i = 0; i < baked.Length; i++)
        {
            var face = incoming.CreateFace((uint)(8 + i));
            face.TextureID = baked[i];
            if (i == 0)
                face.RepeatU = 2.5f;
        }
        byte[] wire = incoming.GetBytes();

        // The packet a viewer puts on the wire for it, and the same packet
        // with an empty texture entry: a size and slider change with no bake.
        var packet = new AgentSetAppearancePacket();
        // The sequences differ: a viewer numbers its reliable packets, and a
        // circuit reads a repeated sequence as a resend to drop.
        packet.Header.Sequence = 1;
        packet.AgentData.AgentID = Agent;
        packet.AgentData.SessionID = Session;
        packet.AgentData.SerialNum = 1;
        packet.AgentData.Size = new Vector3(0.45f, 0.6f, 1.95f);
        packet.VisualParam = Params();
        packet.WearableData = Wearables(baked);
        packet.ObjectData.TextureEntry = wire;
        string packetHex = OnWire(packet);

        var bare = new AgentSetAppearancePacket();
        bare.Header.Sequence = 2;
        bare.AgentData.AgentID = Agent;
        bare.AgentData.SessionID = Session;
        bare.AgentData.SerialNum = 1;
        bare.AgentData.Size = new Vector3(0.45f, 0.6f, 1.95f);
        bare.VisualParam = Params();
        bare.WearableData = Wearables(baked);
        bare.ObjectData.TextureEntry = new byte[0];
        string bareHex = OnWire(bare);

        // The pinned decision code: a default appearance takes the entry the
        // way AvatarFactoryModule.SetAppearance does, and the stored bytes
        // are GetBakesBytes of the result.
        var appearance = new AvatarAppearance();
        bool changed = appearance.SetTextureEntries(new Primitive.TextureEntry(wire, 0, wire.Length));
        string bakes = Hex(appearance.Texture.GetBakesBytes());
        bool changedAgain = appearance.SetTextureEntries(new Primitive.TextureEntry(wire, 0, wire.Length));
        string bakesAgain = Hex(appearance.Texture.GetBakesBytes());

        var faces = new JsonArray();
        for (int i = 0; i < baked.Length; i++)
        {
            var face = new JsonObject { ["index"] = 8 + i, ["id"] = baked[i].ToString() };
            if (i == 0)
                face["repeat_u"] = 2.5f;
            faces.Add(face);
        }

        // The two incoming entries whose absent faces are *not* the global
        // default, and what the pinned code does with them.
        //
        // `TextureEntry.GetFace(i)` does not report an absent face: it creates
        // one from the entry's own `DefaultTexture`, so the id the loop reads is
        // that default's — not `DEFAULT_AVATAR_TEXTURE` unless the entry's
        // default happens to be. `AbsentFaceFacts` measures exactly that, plus
        // how many of the 45 faces `SetTextureEntries` then copies, which is the
        // whole of the decision a port can get wrong.
        //
        // The recorded bytes are the conversion's `GetBakesBytes`: on these two
        // entries the pin's two encoders of the same converted entry disagree
        // (`GetBakesBytes` 287 bytes, `GetBytes` 141 and 87), the shipped case
        // above is the one shape where they coincide at 136, and Ferroan now
        // stores and sends the `GetBakesBytes` form on all three. See
        // docs/found/Q52.md.
        UUID packedDefault = baked[baked.Length - 1];
        var repacked = new Primitive.TextureEntry(packedDefault);
        for (int i = 0; i < baked.Length; i++)
            repacked.CreateFace((uint)(8 + i)).TextureID = baked[i];
        byte[] repackedWire = repacked.GetBytes();

        // An entry too short to carry a default face. `FromBytes` leaves
        // `DefaultTexture` null for 2 to 15 bytes, `GetFace(i)` then builds
        // every face from a null default and its `TextureID` is `UUID.Zero`,
        // which is not the default either — so C# copies all 45 and reports a
        // change. The stub is the first eight bytes of the entry above;
        // `HandlerAgentSetAppearance` builds an entry past one byte, so this is
        // a payload a viewer can put on the wire.
        byte[] stubWire = new byte[8];
        Array.Copy(wire, stubWire, stubWire.Length);

        // Two entries carrying a *present* face without the TextureID attribute
        // bit: face 8 carries only the colour bit, so the wire carries no id
        // for it and the pinned `TextureID` getter reads the entry's default
        // face through the fallback (`TextureEntry.cs` 525-529).
        // `default_default` is the shape whose default is the global one, so
        // the face reads as "no bake" and the look is left alone;
        // `default_bake` is the shape whose default is a real bake id, so the
        // face reads as that id and every face takes the copy branch. A port
        // that reads the raw field instead of the property writes a zero id
        // where the pin writes the default's.
        var attrDefault = new Primitive.TextureEntry(def);
        attrDefault.CreateFace(8).RGBA = new Color4(0f, 0f, 0f, 1f);
        byte[] attrDefaultWire = attrDefault.GetBytes();

        var attrBake = new Primitive.TextureEntry(packedDefault);
        attrBake.CreateFace(8).RGBA = new Color4(0f, 0f, 0f, 1f);
        byte[] attrBakeWire = attrBake.GetBytes();

        return new JsonObject
        {
            ["default_hex"] = Hex(new Primitive.TextureEntry(def).GetBytes()),
            ["incoming_hex"] = Hex(wire),
            ["baked_faces"] = faces,
            ["packet_hex"] = packetHex,
            ["packet_bare_hex"] = bareHex,
            ["size"] = new JsonArray { 0.45f, 0.6f, 1.95f },
            ["visual_params"] = new JsonArray { 9, 8, 7 },
            ["changed"] = changed,
            ["changed_again"] = changedAgain,
            ["bakes_hex"] = bakes,
            ["bakes_hex_again"] = bakesAgain,
            ["absent_default"] = AbsentFaceFacts(repackedWire),
            ["short_stub"] = AbsentFaceFacts(stubWire),
            ["attribute_bits"] = new JsonObject
            {
                ["default_default"] = AttributeBitFacts(attrDefaultWire),
                ["default_bake"] = AttributeBitFacts(attrBakeWire)
            }
        };
    }

    /// <summary>
    /// What the pinned code does with an incoming entry's absent faces, and
    /// what it keeps of the result. <paramref name="wire"/> is decoded twice,
    /// because <c>TextureEntry.GetFace</c> creates the face it reports: the
    /// first decode answers the id an absent face reads, the second is the
    /// entry <c>SetTextureEntries</c> takes, and <c>copied_faces</c> counts
    /// the faces that run takes the copy branch for by the pinned predicate
    /// (<c>AvatarAppearance.cs</c> 394), on a third decode of the same bytes.
    ///
    /// The bytes are the conversion's <c>GetBakesBytes</c> — the form the
    /// pin broadcasts and re-decodes. <c>changed_again</c> and
    /// <c>bakes_hex_again</c> run the same entry a second time on the
    /// appearance the copy constructor re-decodes to
    /// (<c>AvatarAppearance.cs</c> 276-277), which is the state a stored look
    /// in that form reads as: the baked faces survived the round trip and the
    /// rest did not, so the second run reports a change on the faces the wire
    /// entry does not carry and writes the same bytes back.
    /// <c>stored_faces</c> and <c>stored_default_face_id</c> are that
    /// re-decoded entry read face by face.
    /// </summary>
    static JsonObject AbsentFaceFacts(byte[] wire)
    {
        var probe = new Primitive.TextureEntry(wire, 0, wire.Length);
        string absentId = probe.GetFace(0).TextureID.ToString();
        bool hasDefault = probe.DefaultTexture != null;
        UUID? defaultId = probe.DefaultTexture?.TextureID;

        var appearance = new AvatarAppearance();
        bool changed = appearance.SetTextureEntries(new Primitive.TextureEntry(wire, 0, wire.Length));
        byte[] bakes = appearance.Texture.GetBakesBytes();

        int copied = 0;
        var scan = new Primitive.TextureEntry(wire, 0, wire.Length);
        for (uint i = 0; i < AvatarAppearance.TEXTURE_COUNT; ++i)
        {
            if (!scan.GetFace(i).TextureID.Equals(AppearanceManager.DEFAULT_AVATAR_TEXTURE))
                ++copied;
        }

        // The copy constructor's re-decode of the same conversion, and the
        // second run on it.
        var copy = new AvatarAppearance(appearance);
        bool changedAgain = copy.SetTextureEntries(new Primitive.TextureEntry(wire, 0, wire.Length));
        byte[] bakesAgain = copy.Texture.GetBakesBytes();
        var stored = new Primitive.TextureEntry(bakes, 0, bakes.Length);
        var storedFaces = new JsonArray();
        for (uint i = 0; i < AvatarAppearance.TEXTURE_COUNT; ++i)
        {
            if (stored.FaceTextures[i] != null)
            {
                storedFaces.Add(new JsonObject
                {
                    ["index"] = (int)i,
                    ["id"] = stored.FaceTextures[i].TextureID.ToString()
                });
            }
        }

        return new JsonObject
        {
            ["bytes"] = wire.Length,
            ["incoming_hex"] = Hex(wire),
            ["has_default_face"] = hasDefault,
            ["default_face_id"] = defaultId?.ToString(),
            ["absent_face_id"] = absentId,
            ["copied_faces"] = copied,
            ["changed"] = changed,
            ["bakes_hex"] = Hex(bakes),
            ["changed_again"] = changedAgain,
            ["bakes_hex_again"] = Hex(bakesAgain),
            ["stored_faces"] = storedFaces,
            ["stored_default_face_id"] = stored.DefaultTexture?.TextureID.ToString()
        };
    }

    /// <summary>
    /// What the pinned code does with an incoming entry whose face is
    /// *present* but carries no TextureID attribute bit: the wire carries no
    /// id for it, and the `TextureID` getter reads the entry's default face
    /// through the fallback (<c>TextureEntry.cs</c> 525-529), so the recorded
    /// <c>present_face_id</c> is what <c>GetFace(8).TextureID</c> answers —
    /// the id <c>SetTextureEntries</c>'s first comparison sees. The conversion
    /// then runs as <see cref="AbsentFaceFacts"/> records it: the first
    /// application, the copy constructor's re-decode and the second
    /// application, with the stored bytes the conversion's
    /// <c>GetBakesBytes</c>. Face 8 is baked, so the recorded bytes show what
    /// the face was read as: the global default leaves the look unchanged,
    /// and a real bake id takes the copy branch on every face.
    /// </summary>
    static JsonObject AttributeBitFacts(byte[] wire)
    {
        var probe = new Primitive.TextureEntry(wire, 0, wire.Length);
        string presentId = probe.GetFace(8).TextureID.ToString();
        bool hasDefault = probe.DefaultTexture != null;
        UUID? defaultId = probe.DefaultTexture?.TextureID;

        var appearance = new AvatarAppearance();
        bool changed = appearance.SetTextureEntries(new Primitive.TextureEntry(wire, 0, wire.Length));
        byte[] bakes = appearance.Texture.GetBakesBytes();

        var copy = new AvatarAppearance(appearance);
        bool changedAgain = copy.SetTextureEntries(new Primitive.TextureEntry(wire, 0, wire.Length));
        byte[] bakesAgain = copy.Texture.GetBakesBytes();

        return new JsonObject
        {
            ["bytes"] = wire.Length,
            ["incoming_hex"] = Hex(wire),
            ["face_index"] = 8,
            ["has_default_face"] = hasDefault,
            ["default_face_id"] = defaultId?.ToString(),
            ["present_face_id"] = presentId,
            ["changed"] = changed,
            ["bakes_hex"] = Hex(bakes),
            ["changed_again"] = changedAgain,
            ["bakes_hex_again"] = Hex(bakesAgain)
        };
    }

    /// <summary>
    /// The seven `GetBakesBytes` cases the ferroan-types encoder tests replay.
    /// Each builds the entry the Rust test builds — a `TextureEntry` on the
    /// default below with `CreateFace` per face and the same ids — and records
    /// the pinned encoder's answer, so every byte those tests assert comes from
    /// the pin's assemblies through this oracle and `cargo xtask viewer-bakes
    /// generate` regenerates it. The default is the synthetic id the Rust tests
    /// use, not the grid's `DEFAULT_AVATAR_TEXTURE`: these cases pin the
    /// encoder's shape, while the shipped `set_appearance` entry above pins the
    /// conversion on the pin's own default. The NaN case pins the .NET
    /// `float.NaN` bit pattern on this runtime, `0xffc00000` with the sign bit
    /// set, which the encoder stores as given; the legacy case records the
    /// 21-face pick beside the 45-face one.
    /// </summary>
    static JsonArray TextureBakes()
    {
        UUID def = new UUID("00112233-4455-6677-8899-aabbccddeeff");

        // Faces 8..=11 carrying four different ids, as a viewer's bake entry
        // does: the one shape where the two encoders agree.
        var distinct = new Primitive.TextureEntry(def);
        for (int i = 0; i < 4; i++)
            distinct.CreateFace((uint)(8 + i)).TextureID = Id(8 + i);

        // The four baked faces carry one id and a non-baked pair (0 and 3)
        // another: GetBakesBytes writes each baked face on its own and never
        // the pair, GetBytes groups the run and writes the pair.
        var shared = new Primitive.TextureEntry(def);
        UUID x = Id(0xb);
        for (int i = 0; i < 4; i++)
            shared.CreateFace((uint)(8 + i)).TextureID = x;
        shared.CreateFace(0).TextureID = Id(1);
        shared.CreateFace(3).TextureID = Id(1);

        // One property-driven difference per section, each on its own baked
        // face, and no texture id on any of them: the texture section stays
        // empty and every section below it shows its own write.
        var sections = new Primitive.TextureEntry(def);
        sections.CreateFace(9).RepeatU = 2.5f;
        sections.CreateFace(41).RepeatV = 2.5f;
        sections.CreateFace(10).RGBA = new Color4(0f, 0f, 0f, 1f);
        sections.CreateFace(11).OffsetU = 0.5f;
        sections.CreateFace(42).OffsetV = 0.5f;
        sections.CreateFace(20).Rotation = 90f;
        sections.CreateFace(44).Glow = 0.5f;
        sections.CreateFace(8).Bump = Bumpiness.Darkness;
        sections.CreateFace(19).MediaFlags = true;
        sections.CreateFace(40).MaterialID = Id(7);

        // A NaN repeat is never equal, so the RepeatU section writes it, and
        // the value written is the face's stored bits.
        var nan = new Primitive.TextureEntry(def);
        nan.CreateFace(10).RepeatU = float.NaN;

        // Fewer than 16 bytes leave the default face null, and both encoders
        // answer an empty array.
        var stub = new Primitive.TextureEntry(new byte[8], 0, 8);

        // Faces 44 and 8 carry distinct ids: with 45 faces the full set
        // writes both, 44 first; with 21 the legacy six leave out face 44.
        var legacy = new Primitive.TextureEntry(def);
        legacy.CreateFace(44).TextureID = Id(2);
        legacy.CreateFace(8).TextureID = Id(3);

        // The entry a presence holds before its first bake: no faces, and the
        // two encoders agree at the 64-byte default.
        var bare = new Primitive.TextureEntry(def);

        return new JsonArray
        {
            BakesCase("distinct", distinct),
            BakesCase("shared", shared),
            BakesCase("sections", sections),
            BakesCase("nan", nan),
            BakesCase("null-default", stub),
            new JsonObject
            {
                ["name"] = "legacy",
                ["bakes_hex"] = Hex(legacy.GetBakesBytes(45)),
                ["bytes_hex"] = Hex(legacy.GetBytes()),
                ["bakes_hex_21"] = Hex(legacy.GetBakesBytes(21))
            },
            BakesCase("default-entry", bare)
        };
    }

    static JsonObject BakesCase(string name, Primitive.TextureEntry entry)
    {
        return new JsonObject
        {
            ["name"] = name,
            ["bakes_hex"] = Hex(entry.GetBakesBytes()),
            ["bytes_hex"] = Hex(entry.GetBytes())
        };
    }

    static AgentSetAppearancePacket.VisualParamBlock[] Params() => new[]
    {
        new AgentSetAppearancePacket.VisualParamBlock { ParamValue = 9 },
        new AgentSetAppearancePacket.VisualParamBlock { ParamValue = 8 },
        new AgentSetAppearancePacket.VisualParamBlock { ParamValue = 7 }
    };

    static AgentSetAppearancePacket.WearableDataBlock[] Wearables(UUID[] baked) => baked
        .Select((id, i) => new AgentSetAppearancePacket.WearableDataBlock
        {
            CacheID = id,
            TextureIndex = (byte)(8 + i)
        })
        .ToArray();

    /// <summary>
    /// POSTs with `Content-Type: application/json-rpc` to `/` on a started
    /// `BaseHttpServer` bound to loopback, so `OnRequest`, `HandleRequest`'s
    /// root switch, `HandleJsonRpcRequests` and its exception path all run.
    /// No JSON-RPC method is registered.
    /// </summary>
    static JsonArray JsonRpcRootCases()
    {
        var text = new (string Name, string Body)[]
        {
            ("empty", ""),
            ("whitespace", " \r\n\t"),
            ("line-comment-only", "// c"),
            ("open-block-comment", "/* c"),
            ("slash", "/"),
            ("empty-object", "{}"),
            ("unknown-method", "{\"jsonrpc\":\"2.0\",\"id\":\"1\",\"method\":\"no_such_method\",\"params\":{}}"),
            ("no-method", "{\"jsonrpc\":\"2.0\",\"id\":7}"),
            ("version-1", "{\"jsonrpc\":\"1.0\",\"method\":\"m\"}"),
            ("duplicate-key", "{\"a\":1,\"a\":2}"),
            ("empty-key", "{\"\":1}"),
            ("object-trailing", "{} x"),
            ("leading-space-object", "  {}"),
            ("comment-object", "/* c */ {}"),
            ("bad-member", "{\"a\" 1}"),
            ("object-with-array-value", "{\"a\":[1,{\"b\":null}]}"),
            ("open-object", "{"),
            ("empty-array", "[]"),
            ("array-of-object", "[{\"jsonrpc\":\"2.0\",\"method\":\"m\"}]"),
            ("array-of-values", "[true,false,null,-0.5e+3,0,1E2,\"s\",'q',[],{}]"),
            ("array-escapes", "[\"\\u00e9\\n\\/\\'\"]"),
            ("array-short-unicode", "[\"\\u12\"]"),
            ("array-bad-escape", "[\"\\x\"]"),
            ("array-non-ascii", "[\"\u00e9\"]"),
            ("array-comments", "[ /* a */ 1 // b\n ]"),
            ("array-trailing-comma", "[1,]"),
            ("array-leading-comma", "[,]"),
            ("array-colon", "[1:2]"),
            ("array-number-colon", "[1 :2]"),
            ("array-zero-colon", "[0:]"),
            ("array-exponent-sign-only", "[1e+]"),
            ("array-dot", "[1.]"),
            ("array-minus", "[-]"),
            ("array-huge-number", "[99999999999999999999999]"),
            ("unsigned-id", "{\"jsonrpc\":\"2.0\",\"id\":9223372036854775808,\"method\":\"no_such_method\"}"),
            ("ulong-max-id", "{\"jsonrpc\":\"2.0\",\"id\":18446744073709551615,\"method\":\"no_such_method\"}"),
            ("unsigned-in-params", "{\"jsonrpc\":\"2.0\",\"id\":\"1\",\"method\":\"no_such_method\",\"params\":{\"a\":[18446744073709551615]}}"),
            ("long-max-id", "{\"jsonrpc\":\"2.0\",\"id\":9223372036854775807,\"method\":\"no_such_method\"}"),
            ("past-ulong-id", "{\"jsonrpc\":\"2.0\",\"id\":18446744073709551616,\"method\":\"no_such_method\"}"),
            ("negative-past-long", "{\"a\":-9223372036854775809}"),
            ("unsigned-real", "{\"a\":9223372036854775808.0}"),
            ("unsigned-exponent", "{\"a\":9223372036854775808e0}"),
            ("unsigned-then-bad-char", "{\"a\":9223372036854775808 x}"),
            ("unsigned-then-number", "{\"a\":9223372036854775808 1 }"),
            ("unsigned-eof", "{\"a\":9223372036854775808"),
            ("unsigned-space-eof", "{\"a\":9223372036854775808 "),
            ("unsigned-then-bad-member", "{\"a\":9223372036854775808,\"b\":}"),
            ("bad-member-then-unsigned", "{\"a\":,\"b\":9223372036854775808}"),
            ("object-trailing-unsigned", "{} 9223372036854775808 "),
            ("array-unclosed-object", "[{]"),
            ("array-key-number", "[{1:2}]"),
            ("array-trailing", "[] x"),
            ("array-trailing-object", "[] {"),
            ("array-trailing-number-eof", "[] 1"),
            ("array-trailing-number-space", "[] 1 "),
            ("array-trailing-zero", "[] 0"),
            ("array-trailing-partial-literal", "[] tr"),
            ("array-trailing-open-string", "[] \"abc"),
            ("array-trailing-open-comment", "[] /* c"),
            ("array-trailing-close", "[]]"),
            ("array-trailing-then-garbage", "[] ] x"),
            ("open-array", "["),
            ("array-eof-in-number", "[1"),
            ("nested-arrays", "[[[]],[[1]]]"),
            ("string", "\"x\""),
            ("empty-string", "\"\""),
            ("number", "1"),
            ("number-space", "1 "),
            ("zero", "0"),
            ("negative", "-2"),
            ("real", "1.5"),
            ("exponent", "2e5"),
            ("big-number", "99999999999999999999999"),
            ("number-then-object", "1{}"),
            ("true", "true"),
            ("false", "false"),
            ("null", "null"),
            ("unterminated-string", "\"x"),
            ("bad-literal", "tru"),
            ("bare-word", "x"),
            ("close-bracket", "]"),
            ("xml", "<?xml version=\"1.0\"?><methodCall/>"),
            ("single-quoted", "'x'"),
            ("bom-object", "\uFEFF{}"),
            ("bom-array", "\uFEFF[]")
        };
        var bytes = new (string Name, byte[] Body)[]
        {
            ("utf16le-bom-array", new byte[] { 0xFF, 0xFE, (byte)'[', 0, (byte)']', 0 }),
            ("utf16be-bom-array", new byte[] { 0xFE, 0xFF, 0, (byte)'[', 0, (byte)']' }),
            ("utf16le-bom-odd-byte", new byte[] { 0xFF, 0xFE, (byte)'[', 0, (byte)']', 0, (byte)' ' }),
            ("utf32le-bom-array", new byte[] { 0xFF, 0xFE, 0, 0, (byte)'[', 0, 0, 0, (byte)']', 0, 0, 0 }),
            ("utf32be-bom-array", new byte[] { 0, 0, 0xFE, 0xFF, 0, 0, 0, (byte)'[', 0, 0, 0, (byte)']' }),
            ("invalid-utf8-in-string", new byte[] { (byte)'[', (byte)'"', 0xC3, (byte)'"', (byte)']' }),
            ("invalid-utf8-outside", new byte[] { (byte)'[', (byte)']', (byte)' ', 0xFF }),
            ("nul-after-array", new byte[] { (byte)'[', (byte)']', 0 })
        };
        var cases = new List<(string Name, byte[] Body, bool Raw)>();
        foreach ((string name, string body) in text)
            cases.Add((name, new UTF8Encoding(false).GetBytes(body), false));
        foreach ((string name, byte[] body) in bytes)
            cases.Add((name, body, true));
        var server = new OracleServer(FreePort()) { ListenIPAddress = IPAddress.Loopback };
        server.Start(false, false);
        try
        {
            using var client = new HttpClient();
            var result = new JsonArray();
            foreach ((string name, byte[] body, bool raw) in cases)
            {
                var content = new ByteArrayContent(body);
                content.Headers.TryAddWithoutValidation("Content-Type", "application/json-rpc");
                using HttpResponseMessage reply = client.PostAsync("http://127.0.0.1:" + server.Port + "/", content)
                    .GetAwaiter().GetResult();
                byte[] answer = reply.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                result.Add(new JsonObject
                {
                    ["name"] = name,
                    [raw ? "body_hex" : "body"] = raw ? Convert.ToHexString(body).ToLowerInvariant() : Encoding.UTF8.GetString(body),
                    ["status"] = (int)reply.StatusCode,
                    ["content_type"] = reply.Content.Headers.ContentType?.ToString(),
                    ["reply"] = Encoding.UTF8.GetString(answer)
                });
            }
            return result;
        }
        finally
        {
            server.Stop();
        }
    }

    static uint FreePort()
    {
        var probe = new System.Net.Sockets.TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        int port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        return (uint)port;
    }

    static UUID Id(int tail)
    {
        return new UUID("00000000-0000-4000-8000-" + tail.ToString("x12"));
    }

    static (UUID id, byte index) Query(UUID id, int index)
    {
        return (id, (byte)index);
    }

    static AvatarWearable[] EmptyWearables()
    {
        var wearables = new AvatarWearable[AvatarWearable.LEGACY_VERSION_MAX_WEARABLES];
        for (int i = 0; i < wearables.Length; i++)
            wearables[i] = new AvatarWearable();
        return wearables;
    }

    static AvatarWearable[] TwoLayerShirt()
    {
        AvatarWearable[] wearables = AvatarWearable.DefaultWearables;
        wearables[AvatarWearable.SHIRT].Add(
            new UUID("00000000-0000-0000-0000-000000000010"),
            new UUID("00000000-0000-0000-0000-000000000011"));
        return wearables;
    }

    static WearableCacheItem[] CacheWith(int index, UUID cacheId, UUID textureId)
    {
        WearableCacheItem[] items = WearableCacheItem.GetDefaultCacheItem();
        items[index].CacheId = cacheId;
        items[index].TextureID = textureId;
        return items;
    }

    static JsonObject AddCase(Wire wire, string name, (UUID item, UUID asset)[] adds)
    {
        AvatarWearable[] wearables = EmptyWearables();
        var offered = new JsonArray();
        foreach ((UUID item, UUID asset) in adds)
        {
            wearables[AvatarWearable.SHIRT].Add(item, asset);
            offered.Add(new JsonObject
            {
                ["type"] = AvatarWearable.SHIRT,
                ["item"] = item.ToString(),
                ["asset"] = asset.ToString()
            });
        }
        JsonObject document = WearableCase(wire, name, wearables, 0);
        document["offered"] = offered;
        return document;
    }

    static JsonObject WearableCase(Wire wire, string name, AvatarWearable[] wearables, int serial)
    {
        AgentWearablesUpdatePacket packet = wire.SendWearables(wearables, serial);
        packet.Header.Reliable = true;
        packet.Header.Sequence = 1;
        packet.Header.Zerocoded = true;
        var layers = new JsonArray();
        for (int i = 0; i < wearables.Length; i++)
        {
            for (int j = 0; j < wearables[i].Count; j++)
            {
                WearableItem item = wearables[i][j];
                layers.Add(new JsonObject
                {
                    ["type"] = i,
                    ["item"] = item.ItemID.ToString(),
                    ["asset"] = item.AssetID.ToString()
                });
            }
        }
        return new JsonObject
        {
            ["name"] = name,
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["serial"] = serial,
            ["layers"] = layers,
            ["datagram"] = OnWire(packet)
        };
    }

    static JsonObject CachedCase(Wire wire, string name, WearableCacheItem[] cache, int serial, bool present, (UUID id, byte index)[] queries)
    {
        var listed = new JsonArray();
        foreach ((UUID id, byte index) in queries)
        {
            listed.Add(new JsonObject
            {
                ["id"] = id.ToString(),
                ["index"] = index
            });
        }
        JsonObject document = new JsonObject
        {
            ["name"] = name,
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["serial"] = serial,
            ["present"] = present,
            ["queries"] = listed
        };
        if (cache == null)
        {
            document["cache"] = null;
        }
        else
        {
            document["cache_len"] = cache.Length;
            var items = new JsonArray();
            for (int i = 0; i < cache.Length; i++)
            {
                if (cache[i].CacheId.IsZero() && cache[i].TextureID.IsZero())
                    continue;
                items.Add(new JsonObject
                {
                    ["index"] = i,
                    ["cache_id"] = cache[i].CacheId.ToString(),
                    ["texture_id"] = cache[i].TextureID.ToString()
                });
            }
            document["cache_items"] = items;
        }
        AgentCachedTextureResponsePacket packet = wire.QueryCached(name, cache, serial, present, queries);
        if (packet == null)
        {
            document["datagram"] = null;
            return document;
        }
        packet.Header.Reliable = true;
        packet.Header.Sequence = 1;
        packet.Header.Zerocoded = true;
        document["datagram"] = OnWire(packet);
        return document;
    }

    static string OnWire(Packet packet)
    {
        byte[] data = packet.ToBytes();
        if ((data[0] & Helpers.MSG_ZEROCODED) == 0)
            return Hex(data);
        byte[] dest = new byte[Math.Max(data.Length * 2 + 16, 64)];
        try
        {
            int length = LLUDPServer.ZeroEncode(data, data.Length, dest);
            if (length <= data.Length)
                return Hex(dest, length);
        }
        catch (IndexOutOfRangeException)
        {
        }
        data[0] = (byte)(data[0] & ~Helpers.MSG_ZEROCODED);
        return Hex(data);
    }

    static string Hex(byte[] data)
    {
        return Hex(data, data.Length);
    }

    static string Hex(byte[] data, int length)
    {
        return Convert.ToHexString(data, 0, length).ToLowerInvariant();
    }

    // -----------------------------------------------------------------------
    // Q917: a change of clothes is kept and seen
    // -----------------------------------------------------------------------

    /// <summary>
    /// The ids the Q917 cases name, so the recording is the same on every run
    /// and no two cases share an item. They are past every id the other sections
    /// use. <see cref="AvatarWearable.DEFAULT_SHIRT_ITEM"/> is named rather than
    /// invented because the guard at `AvatarFactoryModule.cs` 962-967 compares
    /// against it, and an invented id would witness nothing.
    /// </summary>
    static readonly UUID Q917Known = Id(0x911);
    static readonly UUID Q917KnownAsset = Id(0x918);
    static readonly UUID Q917DefaultAsset = Id(0x919);
    static readonly UUID Q917Unknown = Id(0x915);
    static readonly UUID Q917Sentinel = Id(0x916);
    static readonly UUID Q917Folder = Id(0x900);

    /// <summary>
    /// The six items the unguarded-slot cases store, each under its own asset.
    /// </summary>
    static readonly (UUID Item, UUID Asset)[] Q917Stored =
    {
        (Id(0x920), Id(0x930)), (Id(0x921), Id(0x931)), (Id(0x922), Id(0x932)),
        (Id(0x923), Id(0x933)), (Id(0x924), Id(0x934)), (Id(0x925), Id(0x935))
    };

    /// <summary>
    /// `AgentIsNowWearing`, the four things the pinned code does with it and
    /// Ferroan has to do the same:
    ///
    /// * `handler` — the rows `LLClientView.HandlerAgentIsNowWearing`
    ///   (9364-9380) lifts off the packet, in packet order, and the early return
    ///   its first three lines make when nobody subscribed.
    /// * `merge` — what `AvatarFactoryModule.MergeNowWearing` (1370-1410) makes
    ///   of those rows against an outfit the presence already holds, and the
    ///   `changed` its `SameItemIds` (1412-1428) answers.
    /// * `stored` — the row form `AvatarData(AvatarAppearance)`
    ///   (`IAvatarService.cs` 214-274) writes and `ToAvatarAppearance` (274-440)
    ///   reads back, each key with the escape `ServerUtils.BuildXmlResponse`
    ///   (441) puts on the wire.
    /// * `resolution` — the legs of `SetAppearanceAssets` (936-1002) against a
    ///   rig's own inventory.
    ///
    /// The packet a viewer sends is recorded as `packet_hex` beside the rows it
    /// carries, so a port is held to the bytes and not only to the count. Every
    /// id below is fixed; the one thing a rig makes at random, the folder a real
    /// item of this agent goes in, is used and never recorded.
    /// </summary>
    static JsonObject IsNowWearing()
    {
        // The packet a viewer sends: a shirt it has changed, a pants slot it has
        // cleared, and a second item into the shirt's slot, which is what
        // `AvatarWearable` layers.
        (UUID item, byte slot)[] three =
        {
            (Q917Known, (byte)AvatarWearable.SHIRT),
            (UUID.Zero, (byte)AvatarWearable.PANTS),
            (Id(0x913), (byte)AvatarWearable.SHIRT)
        };
        var handler = new JsonArray();
        using (Wire wire = Wire.Open())
        {
            handler.Add(NowWearingCase(wire, "three-rows", three, true));
            handler.Add(NowWearingCase(wire, "no-subscriber", three, false));
            handler.Add(NowWearingCase(wire, "no-rows", Array.Empty<(UUID, byte)>(), true));
        }

        var merge = new JsonArray
        {
            MergeCase("a-changed-shirt", AvatarWearable.DefaultWearables,
                new[] { (Q917Known, (byte)AvatarWearable.SHIRT) }),
            // The pin's own reason for the merge: a partial list must not delete
            // the slots it does not name.
            MergeCase("a-partial-list-deletes-nothing", AvatarWearable.DefaultWearables,
                new[] { (Id(0x913), (byte)AvatarWearable.JACKET) }),
            MergeCase("a-zero-item-clears-its-slot", AvatarWearable.DefaultWearables,
                new[] { (UUID.Zero, (byte)AvatarWearable.SHIRT) }),
            // `SameItemIds` compares item ids and never assets, so a list that
            // says what is already worn is not a change and nothing is saved.
            MergeCase("an-unchanged-list-is-not-a-change", AvatarWearable.DefaultWearables,
                new[] { (AvatarWearable.DEFAULT_SHIRT_ITEM, (byte)AvatarWearable.SHIRT) }),
            MergeCase("a-zero-alongside-an-item-is-not-a-clear", AvatarWearable.DefaultWearables,
                new[] { (Q917Known, (byte)AvatarWearable.SHIRT), (UUID.Zero, (byte)AvatarWearable.SHIRT) }),
            MergeCase("a-listed-slot-is-replaced-not-appended", TwoLayerShirt(),
                new[] { (Q917Known, (byte)AvatarWearable.SHIRT) }),
            MergeCase("an-asset-carries-over-and-is-not-a-change", CarriedShirt(),
                new[] { (Q917Known, (byte)AvatarWearable.SHIRT) }),
            MergeCase("a-universal-slot-grows-the-set", AvatarWearable.DefaultWearables,
                new[] { (Q917Known, (byte)AvatarWearable.UNIVERSAL) }),
            MergeCase("a-slot-past-a-short-set", OneSlot(),
                new[] { (Id(0x913), (byte)AvatarWearable.JACKET) }),
            MergeCase("a-null-set", null,
                new[] { (Q917Known, (byte)AvatarWearable.SHIRT) }),
            MergeCase("six-items-in-one-slot-keep-five", AvatarWearable.DefaultWearables,
                new[]
                {
                    (Q917Stored[0].Item, (byte)AvatarWearable.SHIRT),
                    (Q917Stored[1].Item, (byte)AvatarWearable.SHIRT),
                    (Q917Stored[2].Item, (byte)AvatarWearable.SHIRT),
                    (Q917Stored[3].Item, (byte)AvatarWearable.SHIRT),
                    (Q917Stored[4].Item, (byte)AvatarWearable.SHIRT),
                    (Q917Stored[5].Item, (byte)AvatarWearable.SHIRT)
                })
        };

        var stored = new JsonArray
        {
            StoredCase("defaults", AvatarWearable.DefaultWearables),
            StoredCase("a-changed-shirt", ChangedShirt()),
            StoredCase("a-two-item-shirt", TwoLayerShirt()),
            StoredCase("a-slot-past-fifteen", SeventeenSlots()),
            StoredCase("empty", EmptyWearables())
        };

        return new JsonObject
        {
            ["handler"] = handler,
            ["merge"] = merge,
            ["stored"] = stored,
            ["resolution"] = Resolution()
        };
    }

    /// <summary>
    /// One `AgentIsNowWearing` case: the packet a viewer would send, the rows
    /// the handler lifts off it, what the subscriber heard, and what the handler
    /// sent back. `sent` is zero in every case: the handler only lifts the rows
    /// and invokes the event, and the region behind it says at 1345-1346 that it
    /// does not send the appearance either, arming only the save. With
    /// `subscribe` false nothing is subscribed, which is the handler's own first
    /// three lines (9365-9367) — it returns before it casts the packet when
    /// `OnAvatarNowWearing` is null, so the rows the viewer sent are heard as
    /// nothing at all.
    /// </summary>
    static JsonObject NowWearingCase(
        Wire wire, string name, (UUID item, byte slot)[] rows, bool subscribe)
    {
        var packet = new AgentIsNowWearingPacket();
        packet.AgentData.AgentID = Agent;
        packet.AgentData.SessionID = Session;
        packet.WearableData = new AgentIsNowWearingPacket.WearableDataBlock[rows.Length];
        for (int i = 0; i < rows.Length; i++)
        {
            packet.WearableData[i] = new AgentIsNowWearingPacket.WearableDataBlock
            {
                ItemID = rows[i].item,
                WearableType = rows[i].slot
            };
        }
        packet.Header.Reliable = true;
        packet.Header.Sequence = 1;
        packet.Header.Zerocoded = true;

        var listed = new JsonArray();
        foreach ((UUID item, byte slot) in rows)
            listed.Add(new JsonObject { ["item"] = item.ToString(), ["type"] = slot });

        (JsonArray heard, int sent) = wire.NowWearing(packet, subscribe);
        return new JsonObject
        {
            ["name"] = name,
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["rows"] = listed,
            ["packet_hex"] = OnWire(packet),
            ["subscribe"] = subscribe,
            ["heard"] = heard,
            ["sent"] = sent
        };
    }

    /// <summary>
    /// One `MergeNowWearing` (1370-1410) case. `stored` is what the presence
    /// already holds and `listed` what the viewer says, and both are recorded as
    /// rows so a port that reorders, drops or duplicates one is caught by the
    /// bytes and not by a count. `stored_len` and `merged_len` are the array
    /// widths, which is where a slot past the end shows.
    /// </summary>
    static JsonObject MergeCase(
        string name, AvatarWearable[] existing, (UUID item, byte slot)[] list)
    {
        var now = new List<AvatarWearingArgs.Wearable>();
        var listed = new JsonArray();
        foreach ((UUID item, byte slot) in list)
        {
            now.Add(new AvatarWearingArgs.Wearable(item, slot));
            listed.Add(new JsonObject { ["item"] = item.ToString(), ["type"] = slot });
        }
        AvatarWearable[] merged = AvatarFactoryModule.MergeNowWearing(existing, now, out bool changed);
        return new JsonObject
        {
            ["name"] = name,
            ["stored_len"] = existing?.Length ?? 0,
            ["stored"] = LayersJson(existing),
            ["listed"] = listed,
            ["changed"] = changed,
            ["merged_len"] = merged.Length,
            ["merged"] = LayersJson(merged)
        };
    }

    /// <summary>
    /// One case of the stored row form. `AvatarData`'s constructor (214) writes
    /// the outfit into `Data` and `ToAvatarAppearance` (274) reads it back into a
    /// fresh appearance, so `worn` and `read` are the same outfit seen from
    /// either side of the store and `fields` is what crosses the wire between
    /// them. Each key is recorded with `XmlConvert.EncodeLocalName`'s form
    /// beside its own, because the reader matches on the decoded one —
    /// `Wearable 4:0` starts with `"Wearable "` and its escaped form does not —
    /// and because `ServerUtils.ScanXmlResponse` (473-481) decodes with
    /// `XmlConvert.DecodeName` on the way back.
    /// </summary>
    static JsonObject StoredCase(string name, AvatarWearable[] wearables)
    {
        // The builder's own array, not one rebuilt through `Add`. `ClearWearables`
        // makes a legacy fifteen-slot set (`AvatarAppearance.cs` 320-325), so a
        // rebuild would silently drop the two slots past it that
        // `a-slot-past-fifteen` exists to carry, and the writer is driven off the
        // array's own length (`IAvatarService.cs` 231) rather than off a bound.
        // `Add`'s five-per-slot cap and its zero-ignore are witnessed by the
        // builders and by the merge cases, not here.
        AvatarAppearance appearance = new();
        appearance.Wearables = wearables;
        AvatarData data = new(appearance);
        var fields = new JsonArray();
        foreach (KeyValuePair<string, string> pair in data.Data.OrderBy(pair => pair.Key, StringComparer.Ordinal))
        {
            fields.Add(new JsonObject
            {
                ["name"] = pair.Key,
                ["encoded"] = XmlConvert.EncodeLocalName(pair.Key),
                ["value"] = pair.Value
            });
        }
        AvatarAppearance back = data.ToAvatarAppearance();
        return new JsonObject
        {
            ["name"] = name,
            ["worn_len"] = appearance.Wearables.Length,
            ["worn"] = LayersJson(appearance.Wearables),
            ["fields"] = fields,
            ["read_len"] = back.Wearables.Length,
            ["read"] = LayersJson(back.Wearables),
            ["serial"] = back.Serial,
            ["height"] = back.AvatarHeight.ToString("R", CultureInfo.InvariantCulture)
        };
    }

    /// <summary>
    /// What `SetAppearanceAssets` (936-1002) does to an outfit whose every slot
    /// holds <see cref="Q917Sentinel"/>, so what comes out says which leg touched
    /// it: the inventory's asset for an item the inventory names, the sentinel
    /// for one it does not, and the sentinel for one the "ignore ruth's assets"
    /// guard (962-967) skips even though the inventory does name it. `rooted` is
    /// the measurement the outer `if` (944) makes, taken here rather than
    /// asserted, and a stranger's id is the leg that answers false.
    ///
    /// The zero-item leg (949-957) is not recorded, because it cannot be reached:
    /// the only way into an `AvatarWearable` is `Add` (151), which returns on a
    /// zero id at 153-154, so no layer the writer can build holds a zero row for
    /// the loop to skip. The merge cases record what `Add` does with a zero id
    /// instead, and Ferroan keeps the branch only to match the pin's order.
    /// </summary>
    static JsonObject Resolution()
    {
        SaveRig rig = SaveRig.Open(false, false, 0x9170000);
        Scene scene = rig.Scene;
        UUID folder = UserInventoryHelpers.CreateInventoryItem(
            scene, "the folder", Q917Folder, UUID.Zero, Agent, InventoryType.Notecard).Folder;

        Store(scene, folder, Q917Known, Q917KnownAsset);
        Store(scene, folder, AvatarWearable.DEFAULT_SHIRT_ITEM, Q917DefaultAsset);
        foreach ((UUID item, UUID asset) in Q917Stored)
            Store(scene, folder, item, asset);

        var module = new AvatarFactoryModule();
        module.AddRegion(scene);
        MethodInfo resolve = typeof(AvatarFactoryModule).GetMethod(
            "SetAppearanceAssets", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("the pin has no private SetAppearanceAssets");

        var inventory = new JsonArray();
        foreach ((UUID item, UUID asset) in Q917Stored)
            inventory.Add(new JsonObject { ["item"] = item.ToString(), ["asset"] = asset.ToString() });
        inventory.Add(new JsonObject
        {
            ["item"] = AvatarWearable.DEFAULT_SHIRT_ITEM.ToString(),
            ["asset"] = Q917DefaultAsset.ToString()
        });
        inventory.Add(new JsonObject
        {
            ["item"] = Q917Known.ToString(),
            ["asset"] = Q917KnownAsset.ToString()
        });

        var cases = new JsonArray
        {
            ResolutionCase(scene, resolve, module, Agent,
                "a-known-item-takes-the-inventories-asset",
                new[] { (AvatarWearable.BODY, Q917Known) }, AvatarWearable.LEGACY_VERSION_MAX_WEARABLES),
            ResolutionCase(scene, resolve, module, Agent,
                "an-unknown-item-keeps-its-slot",
                new[] { (AvatarWearable.SKIN, Q917Unknown) }, AvatarWearable.LEGACY_VERSION_MAX_WEARABLES),
            // The item is in the inventory, so only the guard keeps the sentinel.
            ResolutionCase(scene, resolve, module, Agent,
                "a-default-item-is-skipped-whole",
                new[] { (AvatarWearable.SHIRT, AvatarWearable.DEFAULT_SHIRT_ITEM) },
                AvatarWearable.LEGACY_VERSION_MAX_WEARABLES),
            // Slot 6 is past the six slots `DefaultWearables` fills, so
            // `DefaultWearables[6][0]` is the indexer's zero and the guard does
            // not fire: an item the inventory names is resolved here.
            ResolutionCase(scene, resolve, module, Agent,
                "an-empty-default-slot-is-not-guarded",
                new[] { (AvatarWearable.SHOES, Q917Stored[0].Item) },
                AvatarWearable.LEGACY_VERSION_MAX_WEARABLES),
            // Slots 15 and 16 are past the guard's own bound, `i <
            // DefaultWearables.Length`, and the appearance has to be widened for
            // the loop to reach them at all.
            ResolutionCase(scene, resolve, module, Agent,
                "a-slot-past-the-legacy-bound-is-not-guarded",
                new[] { (AvatarWearable.UNIVERSAL, Q917Stored[1].Item) },
                AvatarWearable.MAX_WEARABLES),
            ResolutionCase(scene, resolve, module, Agent,
                "two-known-items-in-one-slot",
                new[] { (AvatarWearable.PANTS, Q917Known), (AvatarWearable.PANTS, Q917Stored[2].Item) },
                AvatarWearable.LEGACY_VERSION_MAX_WEARABLES),
            ResolutionCase(scene, resolve, module, Stranger,
                "a-stranger-has-no-inventory",
                new[] { (AvatarWearable.BODY, Q917Known) }, AvatarWearable.LEGACY_VERSION_MAX_WEARABLES)
        };
        return new JsonObject { ["inventory"] = inventory, ["cases"] = cases };
    }

    /// <summary>
    /// One run of the private `SetAppearanceAssets` over a set the caller builds
    /// with the sentinel in every slot. `width` is the appearance's own array
    /// length, which the pin's constructor makes
    /// <see cref="AvatarWearable.LEGACY_VERSION_MAX_WEARABLES"/> and
    /// `ToAvatarAppearance` grows to whatever the stored rows name.
    /// </summary>
    static JsonObject ResolutionCase(
        Scene scene, MethodInfo resolve, AvatarFactoryModule module, UUID agent, string name,
        (int slot, UUID item)[] worn, int width)
    {
        AvatarAppearance appearance = new();
        appearance.ClearWearables();
        if (width != appearance.Wearables.Length)
        {
            var widened = new AvatarWearable[width];
            for (int i = 0; i < width; i++)
                widened[i] = new AvatarWearable();
            appearance.Wearables = widened;
        }
        foreach ((int slot, UUID item) in worn)
            appearance.Wearables[slot].Add(item, Q917Sentinel);

        JsonArray before = LayersJson(appearance.Wearables);
        int length = appearance.Wearables.Length;
        bool rooted = scene.InventoryService.GetRootFolder(agent) is not null;
        resolve.Invoke(module, new object[] { agent, appearance });

        return new JsonObject
        {
            ["name"] = name,
            ["agent"] = agent.ToString(),
            ["rooted"] = rooted,
            ["worn_len"] = length,
            ["before"] = before,
            ["after"] = LayersJson(appearance.Wearables),
            ["after_len"] = appearance.Wearables.Length
        };
    }

    /// <summary>
    /// Stores one item under a fixed id and a fixed asset, the way
    /// <see cref="SaveRig.Seed"/> stores the item a save case offers, with the
    /// trigger off so a seeding store is not heard as an upload.
    /// </summary>
    static void Store(Scene scene, UUID folder, UUID item, UUID asset)
    {
        scene.AddInventoryItem(new InventoryItemBase
        {
            ID = item,
            Name = "the wearable",
            Description = "what it is",
            AssetID = asset,
            Owner = Agent,
            AssetType = (int)AssetType.Clothing,
            InvType = (int)InventoryType.Wearable,
            CurrentPermissions = uint.MaxValue,
            BasePermissions = (uint)OpenMetaverse.PermissionMask.All,
            Folder = folder
        }, false);
    }

    /// <summary>
    /// One layer set as rows: every slot, every item in it, in the order the set
    /// holds them. A slot past the array's end is not a row —
    /// `AvatarWearable`'s indexer answers `WearableItem(Zero, Zero)` there (208)
    /// and the row would say nothing.
    /// </summary>
    static JsonArray LayersJson(AvatarWearable[] wearables)
    {
        var layers = new JsonArray();
        if (wearables is null)
            return layers;
        for (int i = 0; i < wearables.Length; i++)
        {
            if (wearables[i] is null)
                continue;
            for (int j = 0; j < wearables[i].Count; j++)
            {
                WearableItem item = wearables[i][j];
                layers.Add(new JsonObject
                {
                    ["type"] = i,
                    ["index"] = j,
                    ["item"] = item.ItemID.ToString(),
                    ["asset"] = item.AssetID.ToString()
                });
            }
        }
        return layers;
    }

    /// <summary>
    /// A set whose only item is one the inventory will not be asked about, with
    /// an asset already in the slot, so a listed row carries that asset over
    /// (`MergeNowWearing` 1401-1404) and `changed` stays false.
    /// </summary>
    static AvatarWearable[] CarriedShirt()
    {
        AvatarWearable[] wearables = EmptyWearables();
        wearables[AvatarWearable.SHIRT].Add(Q917Known, Q917Sentinel);
        return wearables;
    }

    /// <summary>A set one slot wide, so a listed slot past its end grows it.</summary>
    static AvatarWearable[] OneSlot() => new[] { new AvatarWearable() };

    /// <summary>The default outfit with the shirt changed rather than added to.</summary>
    static AvatarWearable[] ChangedShirt()
    {
        AvatarWearable[] wearables = AvatarWearable.DefaultWearables;
        wearables[AvatarWearable.SHIRT].Wear(Q917Known, Q917KnownAsset);
        return wearables;
    }

    /// <summary>
    /// A set as wide as the wire's own table, every slot filled: the two the
    /// legacy bound stops at, Physics (15) and Universal (16), included, which
    /// is what `AvatarData`'s writer is driven off the array's own length for
    /// (`IAvatarService.cs` 222-243).
    /// </summary>
    static AvatarWearable[] SeventeenSlots()
    {
        AvatarWearable[] wearables = new AvatarWearable[AvatarWearable.MAX_WEARABLES];
        for (int i = 0; i < wearables.Length; i++)
        {
            wearables[i] = new AvatarWearable();
            wearables[i].Add(Id(0x940 + i), Id(0x950 + i));
        }
        return wearables;
    }

    /// <summary>
    /// The two-stage upload as the region runs it: `UploadBakedTextureModule.RegisterCaps`
    /// with `Cap_UploadBakedTexture = localhost`, the cap's own handler, then the
    /// `SimpleBinaryHandler` it adds, which calls `BakedTextureUploader.process`.
    /// The uploader id and the new asset id are random; they are replaced.
    /// </summary>
    static JsonObject Upload()
    {
        var cases = new JsonArray
        {
            UploadCase("same-address", "POST", "POST", "127.0.0.1", "127.0.0.1", Encoding.UTF8.GetBytes("bake-body")),
            UploadCase("other-address", "POST", "POST", "127.0.0.1", "127.0.0.2", Encoding.UTF8.GetBytes("bake-body")),
            UploadCase("mapped-address", "POST", "POST", "127.0.0.1", "::ffff:127.0.0.1", Encoding.UTF8.GetBytes("bake-body")),
            UploadCase("empty-body", "POST", "POST", "127.0.0.1", "127.0.0.1", Array.Empty<byte>()),
            UploadCase("oversized-body", "POST", "POST", "127.0.0.1", "127.0.0.1", new byte[6000001]),
            UploadCase("limit-body", "POST", "POST", "127.0.0.1", "127.0.0.1", new byte[6000000]),
            UploadCase("get-uploader", "POST", "GET", "127.0.0.1", "127.0.0.1", Encoding.UTF8.GetBytes("bake-body")),
            UploadCase("get-offer", "GET", "POST", "127.0.0.1", "127.0.0.1", Encoding.UTF8.GetBytes("bake-body"))
        };
        JsonObject document = new JsonObject
        {
            ["registration"] = new JsonArray
            {
                Registration("localhost"),
                Registration(""),
                Registration("   "),
                Registration("http://bakes.example:8002/bake")
            },
            ["cases"] = cases,
            ["addresses"] = new JsonArray
            {
                Address("127.0.0.1", "127.0.0.1"),
                Address("127.0.0.1", "127.0.0.2"),
                Address("10.0.0.1", "10.0.0.1"),
                Address("::1", "::1"),
                Address("127.0.0.1", "::1"),
                Address("127.0.0.1", "::ffff:127.0.0.1")
            },
            ["max_bytes"] = 6000000
        };
        return document;
    }

    static readonly FieldInfo CacheField =
        typeof(OpenSim.Region.ClientStack.LindenCaps.UploadBakedTextureModule)
            .GetField("m_assetCache", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("UploadBakedTextureModule has no m_assetCache");

    static (OpenSim.Region.ClientStack.LindenCaps.UploadBakedTextureModule module, OracleServer server, OpenSim.Framework.Capabilities.Caps caps, BakeCache cache)
        Region(string setting)
    {
        var source = new IniConfigSource();
        source.AddConfig("ClientStack.LindenCaps").Set("Cap_UploadBakedTexture", setting);
        var module = new OpenSim.Region.ClientStack.LindenCaps.UploadBakedTextureModule();
        module.Initialise(source);
        var cache = new BakeCache();
        CacheField.SetValue(module, cache);
        var server = new OracleServer();
        var caps = new OpenSim.Framework.Capabilities.Caps(server, "127.0.0.1", 9000, "/CAPS/oracle/", Agent, "Oracle");
        module.RegisterCaps(Agent, caps);
        return (module, server, caps, cache);
    }

    /// <summary>What `RegisterCaps` grants for one `Cap_UploadBakedTexture` value.</summary>
    static JsonObject Registration(string setting)
    {
        var (_, server, caps, _) = Region(setting);
        Hashtable details = caps.CapsHandlers.GetCapsDetails(false, new List<string> { "UploadBakedTexture" });
        bool local = details.ContainsKey("UploadBakedTexture");
        string path = local ? caps.CapsHandlers.GetCapsLocalPaths()["UploadBakedTexture"] : null;
        caps.ExternalCapsHandlers.TryGetValue("UploadBakedTexture", out string external);
        return new JsonObject
        {
            ["setting"] = setting,
            ["local"] = local,
            ["local_path_is_uuid"] = path != null && path.Length == 37 && path[0] == '/' && UUID.TryParse(path.Substring(1), out _),
            ["listener_has_path"] = path != null && server.Find(path) != null,
            ["external"] = external
        };
    }

    static JsonObject UploadCase(string name, string offerMethod, string uploadMethod, string offerFrom, string uploadFrom, byte[] body)
    {
        var (_, server, caps, cache) = Region("localhost");
        string capPath = caps.CapsHandlers.GetCapsLocalPaths()["UploadBakedTexture"];
        ISimpleStreamHandler offerHandler = server.Find(capPath)
            ?? throw new InvalidOperationException(name + ": the cap path is not on the listener");
        int before = server.Count;
        var offerReply = new TestOSHttpResponse();
        offerHandler.Handle(new PostedBody(offerMethod, capPath, IPAddress.Parse(offerFrom), new MemoryStream()), offerReply);
        var result = new JsonObject
        {
            ["name"] = name,
            ["offer_method"] = offerMethod,
            ["upload_method"] = uploadMethod,
            ["offer_from"] = offerFrom,
            ["upload_from"] = uploadFrom,
            ["body_len"] = body.Length,
            ["body_sha256"] = Convert.ToHexString(SHA256.HashData(body)).ToLowerInvariant(),
            ["offer_status"] = offerReply.StatusCode,
            ["offer_content_type"] = offerReply.ContentType
        };
        if (offerReply.RawBuffer == null)
        {
            result["offer_body"] = null;
            result["uploaders_added"] = server.Count - before;
            return result;
        }
        string offer = Encoding.UTF8.GetString(offerReply.RawBuffer);
        const string open = "<key>uploader</key><string>";
        int at = offer.IndexOf(open, StringComparison.Ordinal) + open.Length;
        string uploader = offer.Substring(at, offer.IndexOf("</string>", at, StringComparison.Ordinal) - at);
        const string prefix = "http://127.0.0.1:9000/";
        if (!uploader.StartsWith(prefix, StringComparison.Ordinal) || !uploader.EndsWith("-BK", StringComparison.Ordinal)
            || !UUID.TryParse(uploader.Substring(prefix.Length, uploader.Length - prefix.Length - 3), out _))
            throw new InvalidOperationException(name + ": uploader URL has another shape: " + uploader);
        string uploaderPath = uploader.Substring(prefix.Length - 1);
        result["offer_body"] = offer.Replace(uploader, "http://127.0.0.1:9000/UPLOADER-BK");
        result["uploaders_added"] = server.Count - before;
        ISimpleStreamHandler binary = server.Find(uploaderPath)
            ?? throw new InvalidOperationException(name + ": the uploader path is not on the listener");
        result["max_data_size"] = ((SimpleBinaryHandler)binary).MaxDataSize;
        var uploadReply = new TestOSHttpResponse();
        binary.Handle(new PostedBody(uploadMethod, uploaderPath, IPAddress.Parse(uploadFrom), new MemoryStream(body)), uploadReply);
        result["upload_status"] = uploadReply.StatusCode;
        result["upload_content_type"] = uploadReply.ContentType;
        result["uploader_kept"] = server.Find(uploaderPath) != null;
        string complete = uploadReply.RawBuffer == null ? null : Encoding.UTF8.GetString(uploadReply.RawBuffer);
        result["cached"] = cache.Cached.Count;
        if (cache.Cached.Count > 1)
            throw new InvalidOperationException(name + ": more than one asset cached");
        if (cache.Cached.Count == 1)
        {
            AssetBase asset = cache.Cached[0];
            string id = asset.ID;
            if (complete == null || !complete.Contains("<string>" + id + "</string>", StringComparison.Ordinal))
                throw new InvalidOperationException(name + ": the completion does not name the cached asset");
            complete = complete.Replace(id, "00000000-0000-0000-0000-00000000ba4e");
            result["asset"] = new JsonObject
            {
                ["name"] = asset.Name,
                ["description"] = asset.Description,
                ["type"] = asset.Type,
                ["temporary"] = asset.Temporary,
                ["local"] = asset.Local,
                ["flags"] = (int)asset.Flags,
                ["creator"] = asset.CreatorID,
                ["data_sha256"] = Convert.ToHexString(SHA256.HashData(asset.Data)).ToLowerInvariant(),
                ["replace"] = cache.Replace[0]
            };
        }
        result["upload_body"] = complete;
        return result;
    }

    /// <summary>A listener that never binds. It exposes its simple handlers by path.</summary>
    sealed class OracleServer : BaseHttpServer
    {
        public OracleServer() : base(9000) { }

        public OracleServer(uint port) : base(port) { }

        public ISimpleStreamHandler Find(string path)
        {
            return m_simpleStreamHandlers.TryGetValue(path, out ISimpleStreamHandler handler) ? handler : null;
        }

        public int Count => m_simpleStreamHandlers.Count;
    }

    /// <summary>The region's asset cache, reduced to the call `process` makes.</summary>
    sealed class BakeCache : IAssetCache
    {
        public readonly List<AssetBase> Cached = new List<AssetBase>();
        public readonly List<bool> Replace = new List<bool>();

        public void Cache(AssetBase asset, bool replace = false)
        {
            Cached.Add(asset);
            Replace.Add(replace);
        }

        public void CacheNegative(string id) => throw new NotSupportedException();
        public bool Get(string id, out AssetBase asset) => throw new NotSupportedException();
        public AssetBase GetCached(string id) => throw new NotSupportedException();
        public bool GetFromMemory(string id, out AssetBase asset) => throw new NotSupportedException();
        public bool Check(string id) => throw new NotSupportedException();
        public void Expire(string id) => throw new NotSupportedException();
        public void Clear() => throw new NotSupportedException();
    }

    static JsonObject Address(string stored, string request)
    {
        return new JsonObject
        {
            ["stored"] = stored,
            ["request"] = request,
            ["equal"] = IPAddress.Parse(stored).Equals(IPAddress.Parse(request))
        };
    }

    static JsonArray ValidateCases()
    {
        Harness cache = Harness.Open(true);
        Harness bare = Harness.Open(false);
        UUID head = Id(0x081);
        UUID aux = Id(0x421);
        UUID hit = Id(0x0a1);
        UUID miss = Id(0x0b1);
        UUID baked = Id(0x0c1);
        UUID skirt = Id(0x131);
        UUID skirtFace = Id(0x132);
        cache.Seed(hit);
        return new JsonArray
        {
            cache.Run(new VInput
            {
                Name = "npc",
                Npc = true,
                RegionBakes = true,
                Faces = new[] { (8, head), (42, aux) }
            }),
            cache.Run(new VInput
            {
                Name = "region-bakes",
                RegionBakes = true,
                Zeros = true,
                Faces = new[] { (8, head), (42, aux) }
            }),
            bare.Run(new VInput
            {
                Name = "no-cache",
                Faces = new[] { (8, head) },
                Zeros = true
            }),
            cache.Run(new VInput
            {
                Name = "null-wearable-cache"
            }),
            cache.Run(new VInput
            {
                Name = "default-face",
                Zeros = true,
                Faces = new[] { (8, AppearanceManager.DEFAULT_AVATAR_TEXTURE) }
            }),
            cache.Run(new VInput
            {
                Name = "fs-junk",
                Zeros = true,
                Faces = new[] { (42, aux) }
            }),
            cache.Run(new VInput
            {
                Name = "cache-hit",
                Zeros = true,
                CacheItems = new[] { (8, hit, hit) },
                Faces = new[] { (8, hit) },
                Seeded = new[] { hit }
            }),
            cache.Run(new VInput
            {
                Name = "cache-miss",
                Zeros = true,
                CacheItems = new[] { (8, miss, miss) },
                Faces = new[] { (8, miss) }
            }),
            cache.Run(new VInput
            {
                Name = "external",
                Zeros = true,
                Faces = new[] { (8, miss) },
                External = new[] { (8, baked, Id(0x0c2), true) }
            }),
            cache.Run(new VInput
            {
                Name = "skirt",
                Zeros = true,
                Faces = new[] { (8, miss), (19, skirtFace) },
                External = new[] { (19, skirt, Id(0x133), false) }
            })
        };
    }

    sealed class VInput
    {
        public string Name;
        public bool Npc;
        public bool RegionBakes;
        public bool Zeros;
        public (int index, UUID texture)[] Faces = Array.Empty<(int, UUID)>();
        public (int index, UUID cache, UUID texture)[] CacheItems = Array.Empty<(int, UUID, UUID)>();
        public UUID[] Seeded = Array.Empty<UUID>();
        public (int index, UUID texture, UUID cache, bool hasAsset)[] External;
    }

    sealed class Harness
    {
        public Scene Scene;
        public ScenePresence Presence;
        public RecordingCache Recorder;
        public bool HasCache;

        public static Harness Open(bool hasCache)
        {
            TestsAssetCache cache = hasCache ? new TestsAssetCache() : null;
            var helpers = new SceneHelpers(cache);
            Scene scene = helpers.SetupScene("viewer-bakes", new UUID("00000000-0000-4000-8000-000000000901"), 1000, 1000);
            var module = new AvatarFactoryModule();
            SceneHelpers.SetupSceneModules(scene, module);
            ScenePresence presence = SceneHelpers.AddScenePresence(scene, new UUID("00000000-0000-4000-8000-0000000000a1"));
            RecordingCache recorder = null;
            if (hasCache)
            {
                recorder = new RecordingCache(cache);
                scene.UnregisterModuleInterface<IAssetCache>(cache);
                scene.RegisterModuleInterface<IAssetCache>(recorder);
            }
            return new Harness { Scene = scene, Presence = presence, Recorder = recorder, HasCache = hasCache };
        }

        public void Seed(UUID id)
        {
            var asset = new AssetBase(id, "Baked Texture", (sbyte)AssetType.Texture, Agent.ToString());
            asset.Data = new byte[] { 1 };
            asset.Temporary = true;
            asset.Local = true;
            Recorder.Inner.Cache(asset);
        }

        public JsonObject Run(VInput input)
        {
            Presence.Appearance.WearableCacheItems = input.Zeros ? WearableCacheItem.GetDefaultCacheItem() : null;
            if (input.Zeros)
            {
                foreach ((int index, UUID cache, UUID texture) in input.CacheItems)
                {
                    Presence.Appearance.WearableCacheItems[index].CacheId = cache;
                    Presence.Appearance.WearableCacheItems[index].TextureID = texture;
                }
            }
            Primitive.TextureEntryFace[] faces = Presence.Appearance.Texture.FaceTextures;
            for (int i = 0; i < faces.Length; i++)
                faces[i] = null;
            foreach ((int index, UUID texture) in input.Faces)
                Presence.Appearance.Texture.CreateFace((uint)index).TextureID = texture;

            IServerSideBakingRegion baking = null;
            if (input.RegionBakes)
            {
                baking = new BakingRegion();
                Scene.RegisterModuleInterface(baking);
            }
            ExternalBakes external = null;
            if (input.External != null)
            {
                var items = new WearableCacheItem[input.External.Length];
                for (int i = 0; i < input.External.Length; i++)
                {
                    (int index, UUID texture, UUID cacheId, bool hasAsset) = input.External[i];
                    AssetBase asset = null;
                    if (hasAsset)
                    {
                        asset = new AssetBase(texture, "Baked Texture", (sbyte)AssetType.Texture, Agent.ToString());
                        asset.Data = new byte[] { 2 };
                        asset.Temporary = true;
                        asset.Local = true;
                    }
                    items[i] = new WearableCacheItem
                    {
                        TextureIndex = (uint)index,
                        TextureID = texture,
                        CacheId = cacheId,
                        TextureAsset = asset
                    };
                }
                external = new ExternalBakes { Items = items };
                Scene.RegisterModuleInterface<IBakedTextureModule>(external);
            }
            if (input.Npc)
                SetNpc(Presence, true);
            if (Recorder != null)
            {
                Recorder.Stored.Clear();
                Recorder.Record = true;
            }
            var factory = new AvatarFactoryModule();
            factory.AddRegion(Scene);
            bool result = false;
            try
            {
                result = factory.ValidateBakedTextureCache(Presence);
            }
            finally
            {
                if (Recorder != null)
                    Recorder.Record = false;
                if (input.Npc)
                    SetNpc(Presence, false);
                if (baking != null)
                    Scene.UnregisterModuleInterface(baking);
                if (external != null)
                    Scene.UnregisterModuleInterface<IBakedTextureModule>(external);
            }
            return Document(input, result);
        }

        JsonObject Document(VInput input, bool result)
        {
            var seeded = new JsonArray();
            foreach (UUID id in input.Seeded)
                seeded.Add(id.ToString());
            var faces = new JsonObject();
            foreach ((int index, UUID texture) in input.Faces)
                faces[index.ToString()] = texture.ToString();
            JsonNode external = null;
            if (input.External != null)
            {
                var list = new JsonArray();
                foreach ((int index, UUID texture, UUID cacheId, bool hasAsset) in input.External)
                {
                    list.Add(new JsonObject
                    {
                        ["index"] = index,
                        ["texture_id"] = texture.ToString(),
                        ["cache_id"] = cacheId.ToString(),
                        ["has_asset"] = hasAsset
                    });
                }
                external = list;
            }
            var stored = new JsonArray();
            if (Recorder != null)
            {
                foreach (string id in Recorder.Stored)
                    stored.Add(id);
            }
            return new JsonObject
            {
                ["name"] = input.Name,
                ["npc"] = input.Npc,
                ["region_bakes"] = input.RegionBakes,
                ["has_cache"] = HasCache,
                ["cached_assets"] = seeded,
                ["wearable_cache"] = input.Zeros ? (JsonNode)JsonValue.Create("zeros") : null,
                ["cache_items"] = CacheOverrides(input),
                ["faces"] = faces,
                ["external"] = external,
                ["result"] = result,
                ["faces_after"] = FaceList(Presence.Appearance.Texture.FaceTextures),
                ["cache_after"] = CacheList(Presence.Appearance.WearableCacheItems),
                ["stored"] = stored
            };
        }

        static JsonArray CacheOverrides(VInput input)
        {
            var items = new JsonArray();
            foreach ((int index, UUID cache, UUID texture) in input.CacheItems)
            {
                items.Add(new JsonObject
                {
                    ["index"] = index,
                    ["cache_id"] = cache.ToString(),
                    ["texture_id"] = texture.ToString()
                });
            }
            return items;
        }
    }

    static void SetNpc(ScenePresence presence, bool value)
    {
        typeof(ScenePresence).GetProperty("IsNPC").GetSetMethod(true).Invoke(presence, new object[] { value });
    }

    static JsonArray FaceList(Primitive.TextureEntryFace[] faces)
    {
        var list = new JsonArray();
        int count = faces == null ? 0 : faces.Length;
        for (int i = 0; i < AvatarAppearance.TEXTURE_COUNT; i++)
        {
            if (i < count && faces[i] != null)
                list.Add(faces[i].TextureID.ToString());
            else
                list.Add((JsonNode)null);
        }
        return list;
    }

    static JsonNode CacheList(WearableCacheItem[] items)
    {
        if (items == null)
            return null;
        var list = new JsonArray();
        foreach (WearableCacheItem item in items)
        {
            list.Add(new JsonObject
            {
                ["cache_id"] = item.CacheId.ToString(),
                ["texture_id"] = item.TextureID.ToString()
            });
        }
        return list;
    }

    sealed class BakingRegion : IServerSideBakingRegion
    {
        public bool ServerSideBakingEnabled => true;
        public int BakedCofVersion(UUID agentId) => 7;
        public bool BakesFor(UUID agentId) => true;
    }

    sealed class ExternalBakes : IBakedTextureModule
    {
        public WearableCacheItem[] Items;
        public WearableCacheItem[] Get(UUID id) => Items;
        public void Store(UUID id) { }
        public void Store(UUID id, WearableCacheItem[] wearableCache) { }
        public void UpdateMeshAvatar(UUID id) { }
    }

    sealed class RecordingCache : IAssetCache
    {
        public readonly TestsAssetCache Inner;
        public readonly List<string> Stored = new List<string>();
        public bool Record;

        public RecordingCache(TestsAssetCache inner)
        {
            Inner = inner;
        }

        public void Cache(AssetBase asset, bool replace = false)
        {
            if (Record && asset != null)
                Stored.Add(asset.ID);
            Inner.Cache(asset, replace);
        }

        public void CacheNegative(string id) => Inner.CacheNegative(id);
        public bool Get(string id, out AssetBase asset) => Inner.Get(id, out asset);
        public AssetBase GetCached(string id) => Inner.GetCached(id);
        public bool GetFromMemory(string id, out AssetBase asset) => Inner.GetFromMemory(id, out asset);
        public bool Check(string id) => Inner.Check(id);
        public void Expire(string id) => Inner.Expire(id);
        public void Clear() => Inner.Clear();
    }

    /// <summary>
    /// One <see cref="LLClientView"/> on a <see cref="TestLLUDPServer"/> that records
    /// packets before they are encoded. The UDP server is never started.
    /// </summary>
    sealed class Wire : IDisposable
    {
        readonly TestLLUDPServer udp;
        readonly LLClientView client;
        readonly Scene scene;
        ScenePresence presence;

        Wire(Scene scene, TestLLUDPServer udp, LLClientView client)
        {
            this.scene = scene;
            this.udp = udp;
            this.client = client;
        }

        public static Wire Open()
        {
            Scene scene = new SceneHelpers().SetupScene();
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var remote = new IPEndPoint(IPAddress.Loopback, 999);
            var udpClient = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, remote, 0, 0);
            var session = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            var client = new LLClientView(scene, udp, udpClient, session, Agent, Session, 1);
            return new Wire(scene, udp, client);
        }

        public Scene Scene => scene;

        public LLClientView Client => client;

        public void Seat()
        {
            presence = SceneHelpers.AddScenePresence(scene, Agent);
        }

        public AgentWearablesUpdatePacket SendWearables(AvatarWearable[] wearables, int serial)
        {
            udp.PacketsSent.Clear();
            client.SendWearables(wearables, serial);
            AgentWearablesUpdatePacket[] sent = udp.PacketsSent.OfType<AgentWearablesUpdatePacket>().ToArray();
            if (sent.Length != 1)
                throw new InvalidOperationException("SendWearables produced " + sent.Length + " packets");
            return sent[0];
        }

        public AgentCachedTextureResponsePacket QueryCached(
            string name, WearableCacheItem[] cache, int serial, bool present, (UUID id, byte index)[] queries)
        {
            if (present && presence == null)
                throw new InvalidOperationException(name + " ran before the agent was seated");
            if (present)
            {
                var appearance = new AvatarAppearance();
                appearance.WearableCacheItems = cache;
                presence.Appearance = appearance;
            }
            var packet = new AgentCachedTexturePacket();
            packet.AgentData.AgentID = Agent;
            packet.AgentData.SessionID = Session;
            packet.AgentData.SerialNum = serial;
            packet.WearableData = new AgentCachedTexturePacket.WearableDataBlock[queries.Length];
            for (int i = 0; i < queries.Length; i++)
            {
                packet.WearableData[i] = new AgentCachedTexturePacket.WearableDataBlock
                {
                    ID = queries[i].id,
                    TextureIndex = queries[i].index
                };
            }
            udp.PacketsSent.Clear();
            client.ProcessInPacket(packet);
            AgentCachedTextureResponsePacket[] sent =
                udp.PacketsSent.OfType<AgentCachedTextureResponsePacket>().ToArray();
            if (!present)
            {
                if (sent.Length != 0)
                    throw new InvalidOperationException(name + " sent a reply with no presence");
                return null;
            }
            if (sent.Length != 1)
                throw new InvalidOperationException(name + " produced " + sent.Length + " cached-texture replies");
            return sent[0];
        }

        /// <summary>
        /// Sends a packet through the pin's real dispatch and returns once the
        /// pin's async queue has drained past it. The two gesture handlers are
        /// registered async (`LLClientView.cs` 8657-8658:
        /// `new(HandleActivateGestures, true)`), and `ProcessPacketMethod`
        /// (777-812) hands an async packet to `m_asyncPacketProcess.QueueJob`,
        /// discarding the result — so a packet sent to an engine nobody started
        /// is dropped in silence (`JobEngine.cs`: `if (!IsRunning) return
        /// false;`). The engine is a public field (326) and `Start()` (818) is
        /// what `Client.Start` runs; starting it here and queueing a probe job
        /// behind the packet's job gives a deterministic wait: the engine runs
        /// one worker over a FIFO queue (concurrency defaults to 1, and
        /// `QueueJob` spawns a second worker only while `m_numberThreads` is
        /// under it), and `ProcessRequests` catches a job's exception and goes
        /// on, so a throwing handler leaves the rows unmarked instead of hanging
        /// the wait. `Close` stops the engine (`LLClientView.cs` 637), which
        /// `Dispose` already runs.
        /// </summary>
        public void SendThroughDispatch(Packet packet)
        {
            var drained = new ManualResetEventSlim();
            client.m_asyncPacketProcess.Start();
            client.ProcessInPacket(packet);
            if (!client.m_asyncPacketProcess.QueueJob("oracle-drain-probe", () => drained.Set()))
                throw new InvalidOperationException("the async packet engine refused the drain probe");
            if (!drained.Wait(30_000))
                throw new InvalidOperationException("the async packet engine did not drain within 30 seconds");
        }

        /// <summary>
        /// Hand a packet to the client the way the UDP reader does —
        /// `ProcessInPacket` (12990), which drops a packet its own drop set names
        /// and otherwise calls `ProcessPacketMethod` (777) — and return the rows
        /// the subscriber heard, in the order `HandlerAgentIsNowWearing` (9364)
        /// lifted them, beside the count of packets the handler put on the wire.
        ///
        /// The handler is registered async (8556), so `ProcessPacketMethod` hands
        /// it to `m_asyncPacketProcess` and returns at once, and `QueueJob` (184)
        /// drops the job outright while the engine is stopped — which a rig that
        /// never called `Start` (816) leaves it. So the engine is started here and
        /// a marker job is queued behind the packet: one worker drains one FIFO
        /// queue, so waiting for the marker waits for the handler, and the wait
        /// ends whether or not anything was subscribed.
        ///
        /// With `subscribe` false nothing is subscribed, which is the handler's
        /// first three lines: it returns before it casts the packet when
        /// `OnAvatarNowWearing` is null. The subscriber is taken off again so a
        /// case that runs after this one hears nothing it did not earn.
        /// </summary>
        public (JsonArray Heard, int Sent) NowWearing(AgentIsNowWearingPacket packet, bool subscribe)
        {
            var heard = new JsonArray();
            var drained = new ManualResetEventSlim();
            AvatarNowWearing subscriber = (_, args) =>
            {
                foreach (AvatarWearingArgs.Wearable wear in args.NowWearing)
                {
                    heard.Add(new JsonObject
                    {
                        ["item"] = wear.ItemID.ToString(),
                        ["type"] = wear.Type
                    });
                }
            };
            if (subscribe)
                client.OnAvatarNowWearing += subscriber;
            try
            {
                client.m_asyncPacketProcess.Start();
                udp.PacketsSent.Clear();
                client.ProcessInPacket(packet);
                if (!client.m_asyncPacketProcess.QueueJob("q917 drain", () => drained.Set()))
                    throw new InvalidOperationException("the packet engine refused the drain marker");
                if (!drained.Wait(TimeSpan.FromSeconds(30)))
                    throw new InvalidOperationException("the packet engine never drained");
            }
            finally
            {
                if (subscribe)
                    client.OnAvatarNowWearing -= subscriber;
            }
            return (heard, udp.PacketsSent.Count);
        }

        public void Dispose()
        {
            try
            {
                client.Close(false, true);
            }
            catch (Exception)
            {
                // The recorded packets are already taken. Closing stops the async packet engine.
            }
        }
    }

    /// <summary>Enough of <see cref="IOSHttpRequest"/> for <see cref="SimpleBinaryHandler.Handle"/>.</summary>
    sealed class PostedBody : IOSHttpRequest
    {
        public PostedBody(string method, string path, IPAddress from, Stream body)
        {
            HttpMethod = method;
            InputStream = body;
            RawUrl = path;
            UriPath = path;
            Url = new Uri("http://127.0.0.1:9000" + path);
            RemoteIPEndPoint = new IPEndPoint(from, 9);
        }

        public string[] AcceptTypes { get; } = Array.Empty<string>();
        public Encoding ContentEncoding { get; } = Encoding.UTF8;
        public long ContentLength => InputStream == null ? 0 : InputStream.Length;
        public long ContentLength64 => ContentLength;
        public string ContentType { get; } = "application/octet-stream";
        public bool HasEntityBody => ContentLength > 0;
        public NameValueCollection Headers { get; } = new NameValueCollection();
        public string HttpMethod { get; }
        public Stream InputStream { get; }
        public bool IsSecured => false;
        public bool KeepAlive => false;
        public NameValueCollection QueryString { get; } = new NameValueCollection();
        public Hashtable Query { get; } = new Hashtable();
        public HashSet<string> QueryFlags { get; } = new HashSet<string>();
        public Dictionary<string, string> QueryAsDictionary { get; } = new Dictionary<string, string>();
        public string RawUrl { get; }
        public IPEndPoint RemoteIPEndPoint { get; }
        public IPEndPoint LocalIPEndPoint { get; } = new IPEndPoint(IPAddress.Loopback, 9000);
        public Uri Url { get; }
        public string UriPath { get; }
        public string UserAgent { get; } = "viewer-bakes-oracle";
        public double ArrivalTS => 0;
    }

    // -----------------------------------------------------------------------
    // Q857: the saved-item-asset caps
    // -----------------------------------------------------------------------

    static readonly UUID SaveRegion = new UUID("00000000-0000-4000-8000-000000000902");
    static readonly UUID Stranger = new UUID("00000000-0000-0000-0000-000000000003");
    static readonly UUID SavedItem = new UUID("00000000-0000-0000-0000-000000000857");
    static readonly UUID MissingItem = new UUID("00000000-0000-0000-0000-000000000858");
    static readonly UUID SavedObject = new UUID("00000000-0000-0000-0000-0000000007e5");

    /// The two random ids of one run, named here so the recorded document is
    /// the same on every run. The item's own id is fixed and recorded as it is.
    const string Uploader = "UPLOADER";
    const string NewAsset = "NEW-ASSET";
    const string OldAsset = "OLD-ASSET";

    /// <summary>
    /// Every name <c>RegisterInventoryServiceHandlers</c> (240-300) binds, in
    /// the order the file binds them. The first is a request handler rather
    /// than a simple one, and the last three sit behind a script-engine setting
    /// or are copied verbatim from the file so the census is the file's own.
    /// </summary>
    static readonly string[] SavedCapNames =
    {
        "NewFileAgentInventory",
        "UpdateNotecardAgentInventory",
        "UpdateNotecardTaskInventory",
        "UpdateAnimSetAgentInventory",
        "UpdateScriptAgent",
        "UpdateScriptAgentInventory",
        "UpdateSettingsAgentInventory",
        "UpdateSettingsTaskInventory",
        "UpdateMaterialAgentInventory",
        "UpdateMaterialTaskInventory",
        "UpdateGestureAgentInventory",
        "UpdateGestureTaskInventory",
        "UpdateScriptTask",
        "UpdateScriptTaskInventory",
        "SetScriptEngine",
        "CopyInventoryFromNotecard",
        "CreateInventoryCategory"
    };

    /// <summary>
    /// The two-phase save of Q857. <c>UpdateInventoryItemAsset</c>
    /// (`UpdateItemAsset.cs` 51-140) offers an uploader path and
    /// <c>ItemUpdater.process</c> (416-465) takes the bytes, behind
    /// <c>Scene.CapsUpdateItemAsset</c> (`Scene.Inventory.cs` 736-800) and
    /// <c>BasicInventoryAccessModule.CapsUpdateInventoryItemAsset</c>
    /// (`InventoryAccessModule.cs` 322-420), on scenes built by
    /// <c>SceneHelpers</c> with their in-memory inventory and asset services
    /// and a real <c>DefaultPermissionsModule</c>. Every status, body, alert and
    /// stored asset below is the pinned code's own.
    /// </summary>
    static JsonObject SavedItemAsset()
    {
        SaveRig seated = SaveRig.Open(true, false, 0x857_1000);
        SaveRig unseated = SaveRig.Open(false, false, 0x857_2000);
        SaveRig bypassed = SaveRig.Open(true, true, 0x857_3000);
        // The two rigs the script arm's other two reads need: one whose
        // `allowed_script_editors` admits no one but an administrator and whose
        // agent is not one, and one whose agent's account level is a god's. Both
        // run with permissions enforced, so neither decision can come from the
        // bypass flag the `bypassed` rig carries.
        SaveRig editors = SaveRig.Open(true, false, 0x857_4000, "Administrators", 0);
        SaveRig administrator = SaveRig.Open(true, false, 0x857_5000, "Administrators", 200);
        // The three configurations the remaining reads turn on. The first writes
        // `allowed_script_editors` as the number 1, which `Enum.Parse` (598) reads
        // as `Administrators` exactly as the name does, so 1426-1427 refuses the
        // script whatever the bits say. The second turns `[Startup]
        // ScriptEngineChoice` off, which closes `SaveTargetHere` (Scene.Inventory.cs
        // 314-315) and `ScriptEngineCodeFor` (295-296) on a save, so an engine
        // target reaches 726 with nothing in it. The third carries the Hypergrid
        // module name the pin's own shipped configurations use (GridHypergrid.ini 28,
        // StandaloneHypergrid.ini 26): that module enables itself on its own name
        // (81-118), registers the interface through the base (120-125) and runs its
        // save through it (291).
        SaveRig numericEditors = SaveRig.Open(true, false, 0x857_6000, "1", 0);
        SaveRig noEngineChoice = SaveRig.Open(true, false, 0x857_7000, engineChoice: false);
        SaveRig hypergrid = SaveRig.Open(true, false, 0x857_8000, inventoryModule: "HGInventoryAccessModule");
        var cases = new JsonArray
        {
            SaveCase(seated, new() { Name = "notecard" }),
            SaveCase(seated, new()
            {
                Name = "script", Cap = "UpdateScriptAgent",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText, Target = "mono"
            }),
            SaveCase(seated, new()
            {
                Name = "script-without-a-target", Cap = "UpdateScriptAgent",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText
            }),
            SaveCase(seated, new()
            {
                Name = "a-notecard-at-the-script-cap", Cap = "UpdateScriptAgent"
            }),
            SaveCase(seated, new()
            {
                Name = "a-script-at-the-notecard-cap",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText
            }),
            SaveCase(seated, new()
            {
                Name = "a-texture-at-the-notecard-cap",
                InvType = InventoryType.Texture, Asset = AssetType.Texture
            }),
            SaveCase(seated, new()
            {
                Name = "an-inconsistent-item", InvType = InventoryType.Object
            }),
            SaveCase(seated, new() { Name = "another-agents-item", Owner = Stranger }),
            SaveCase(seated, new() { Name = "no-such-item", ItemId = MissingItem }),
            SaveCase(seated, new() { Name = "no-item-id", ItemId = UUID.Zero }),
            SaveCase(seated, new() { Name = "a-task-item", TaskId = SavedObject }),
            SaveCase(seated, new()
            {
                Name = "an-item-without-modify-or-copy",
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(seated, new()
            {
                Name = "an-item-without-copy",
                Permissions = (uint)(OpenSim.Framework.PermissionMask.Modify
                    | OpenSim.Framework.PermissionMask.Transfer)
            }),
            SaveCase(seated, new()
            {
                Name = "a-script-without-modify-or-copy", Cap = "UpdateScriptAgent",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            // The four cases that separate the two arms beyond the item's own
            // bits. The first two run on a region whose `allowed_script_editors`
            // is `Administrators` and whose agent is not one: 1426-1427 refuses
            // the script whatever its bits say, and 1443-1518 never reads the
            // setting, so the notecard on the same region and with the same bits
            // is saved. The last two run on a region whose agent's account level
            // is 200 under `allow_grid_gods`, so `IsAdministrator` (617-631)
            // answers true: 2089-2090 admits the script the bits refuse, and the
            // notecard arm has no such read and refuses it.
            SaveCase(editors, new()
            {
                Name = "a-script-the-configured-editor-set-refuses", Cap = "UpdateScriptAgent",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText
            }),
            SaveCase(editors, new()
            {
                Name = "a-notecard-the-configured-editor-set-does-not-refuse"
            }),
            SaveCase(administrator, new()
            {
                Name = "a-script-an-administrator-saves-what-the-bits-refuse",
                Cap = "UpdateScriptAgent",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(administrator, new()
            {
                Name = "a-notecard-an-administrator-cannot-save-what-the-bits-refuse",
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(bypassed, new()
            {
                Name = "bypassed-region",
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            // The numeric form of the editor set the named pair above uses.
            // `ParseUserSetConfigSetting` (583-612) folds only the whole string
            // "gods" (592-593) and hands the rest to `Enum.Parse` (598), which
            // reads 1 as `Administrators` exactly as the name does, so 1426
            // refuses the script on this region too and the notecard beside it —
            // whose arm (1443-1518) never reads the setting — is saved.
            SaveCase(numericEditors, new()
            {
                Name = "a-script-the-numeric-editor-set-refuses", Cap = "UpdateScriptAgent",
                InvType = InventoryType.LSL, Asset = AssetType.LSLText
            }),
            SaveCase(numericEditors, new()
            {
                Name = "a-notecard-the-numeric-editor-set-does-not-refuse"
            }),
            // The engine-choice switch, on and off, over the one target that moves
            // a bit only where choices are kept. "engine:YEngine" is in
            // `ScriptEngineChoices`'s table (208-212) on every region, so with
            // `[Startup] ScriptEngineChoice` true the save resolves code 1 and 726
            // sets bits 25 to 27, which makes 730 a second write. With it false,
            // `SaveTargetHere` (314-315) hands 726 no target and
            // `ScriptEngineCodeFor` (294-308, guard 296-297) would answer `None`
            // for the same name, so the item keeps the flags it had and the save
            // writes once.
            SaveCase(seated, new()
            {
                Name = "an-engine-target-on-a-region-that-keeps-choices",
                Cap = "UpdateScriptAgent", InvType = InventoryType.LSL, Asset = AssetType.LSLText,
                Target = "engine:YEngine"
            }),
            SaveCase(noEngineChoice, new()
            {
                Name = "an-engine-target-on-a-region-that-keeps-no-choices",
                Cap = "UpdateScriptAgent", InvType = InventoryType.LSL, Asset = AssetType.LSLText,
                Target = "engine:YEngine"
            }),
            // The control beside it: "luau" is a compile target and not an engine
            // name, so `SaveTargetHere` leaves it alone and `ApplySaveTarget`
            // (115-119) keeps it without ever asking the region. The switch
            // narrows an engine target only, which is what makes the pair above a
            // witness of the switch rather than of every target.
            SaveCase(noEngineChoice, new()
            {
                Name = "a-luau-target-on-a-region-that-keeps-no-choices",
                Cap = "UpdateScriptAgent", InvType = InventoryType.LSL, Asset = AssetType.LSLText,
                Target = "luau"
            }),
            // The Hypergrid configuration the pin's own shipped setups carry
            // (GridHypergrid.ini 28, StandaloneHypergrid.ini 26). That module
            // enables itself on its own name (81-118, comparison 87), `AddRegion`
            // registers the interface through the base (120-125 over 115) and only
            // then turns itself off for a region with no Hypergrid config (126-129),
            // so a local resident's save is admitted and runs the base first (291).
            // The post that follows (304) finds a local user and does nothing
            // (216-228 over 444-447), so what this records is the basic module's
            // own outcome under the other name.
            SaveCase(hypergrid, new()
            {
                Name = "a-local-resident-saves-on-the-hypergrid-configuration"
            }),
            // The two outcomes of a store that did not take the asset. The first is
            // the refusal `AssetService.Store` answers itself (177-180): 414
            // returns, 416 runs, the item is repointed at an asset nothing stored
            // and the viewer is told the save completed with the new id. The second
            // is the fault the same method raises when `m_Database` cannot answer
            // (172, 177): 416 and 756 are never reached, the item keeps the
            // reference it had and the transport answers a bare 500 with no body
            // (`SimpleBinaryHandler.cs` 147-150), the uploader path already
            // consumed by `Stop()` (418).
            SaveCase(seated, new()
            {
                Name = "an-asset-store-that-refuses", AssetStore = "refuses"
            }),
            SaveCase(seated, new()
            {
                Name = "an-asset-store-that-throws", AssetStore = "throws"
            }),
            // The third shape of a write that did not take: the document stored
            // (414 admitted), then the item's own write at 416 raising the fault
            // `InventoryService.UpdateItem` leaves its caller when
            // `m_Database.StoreItem` (709) cannot answer. The throw passes through
            // 419 and through the module's unguarded call (`Scene.Inventory.cs`
            // 754), so 755-756 never runs: a script saved under a target that
            // moves a bit keeps no compile target, the item keeps the reference it
            // had, and the transport answers a bare 500. `inventory_write_calls`
            // is one — 416's write alone — the witness that the throw took
            // 755-756 with it rather than the target being stored a second time.
            SaveCase(seated, new()
            {
                Name = "an-inventory-write-that-throws",
                Cap = "UpdateScriptAgent", InvType = InventoryType.LSL,
                Asset = AssetType.LSLText, Target = "luau", InventoryWrite = "throws"
            }),
            SaveCase(unseated, new() { Name = "absent-presence" }),
            SaveCase(seated, new() { Name = "another-address", UploadFrom = "127.0.0.2" }),
            SaveCase(seated, new()
            {
                Name = "mapped-address", UploadFrom = "::ffff:127.0.0.1"
            }),
            SaveCase(seated, new() { Name = "get-on-the-cap", OfferMethod = "GET" }),
            SaveCase(seated, new() { Name = "get-on-the-uploader", UploadMethod = "GET" }),
            SaveCase(seated, new() { Name = "a-body-that-will-not-parse", Raw = "not llsd at all" }),
            SaveCase(seated, new()
            {
                Name = "a-body-that-is-no-map",
                Raw = "<llsd><array><integer>1</integer></array></llsd>"
            }),
            SaveCase(seated, new() { Name = "an-empty-body", Body = Array.Empty<byte>() }),
            SaveCase(seated, new() { Name = "one-byte-over-the-bound", Body = new byte[10000001] }),
            SaveCase(seated, new() { Name = "at-the-bound", Body = new byte[10000000] }),
            // ---- Q929: the four savers Q857 left ----
            // The gesture, the environment settings and the material each save
            // end to end on the region the notecard and the script run on, and
            // each sends the alert its own arm names: 387 "gesture updated" in
            // lower case, 398 "Setting updated", and nothing at all for the
            // material, whose arm (401-409) breaks without sending.
            SaveCase(seated, new()
            {
                Name = "gesture", Cap = "UpdateGestureAgentInventory",
                InvType = InventoryType.Gesture, Asset = AssetType.Gesture
            }),
            // The one bit the gesture's arm asks. `an-item-without-copy` above
            // is refused with Modify and Transfer and no Copy, because
            // `CanEditNotecard` (1448-1471) wants both, while 381 wants Modify
            // alone — so this case is admitted where that one is refused, and
            // the pair fixes the gesture's question to the bit and no other.
            SaveCase(seated, new()
            {
                Name = "a-gesture-with-modify-but-no-copy", Cap = "UpdateGestureAgentInventory",
                InvType = InventoryType.Gesture, Asset = AssetType.Gesture,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Modify
            }),
            SaveCase(seated, new()
            {
                Name = "a-gesture-the-bits-refuse", Cap = "UpdateGestureAgentInventory",
                InvType = InventoryType.Gesture, Asset = AssetType.Gesture,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            // The three configurations the notecard's and the script's arms move
            // on and the gesture's does not. 381 reads `item.CurrentPermissions`
            // and nothing else, so no bypass flag, no account level and no
            // configured editor set reaches it, and each of these three refuses
            // where `bypassed-region`,
            // `a-script-an-administrator-saves-what-the-bits-refuse` and
            // `a-script-the-configured-editor-set-refuses` admit.
            SaveCase(bypassed, new()
            {
                Name = "a-gesture-the-bypassed-region-still-refuses",
                Cap = "UpdateGestureAgentInventory",
                InvType = InventoryType.Gesture, Asset = AssetType.Gesture,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(administrator, new()
            {
                Name = "a-gesture-an-administrator-cannot-save-what-the-bits-refuse",
                Cap = "UpdateGestureAgentInventory",
                InvType = InventoryType.Gesture, Asset = AssetType.Gesture,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(seated, new()
            {
                Name = "settings", Cap = "UpdateSettingsAgentInventory",
                InvType = InventoryType.Settings, Asset = AssetType.Settings
            }),
            SaveCase(seated, new()
            {
                Name = "a-setting-the-bits-refuse", Cap = "UpdateSettingsAgentInventory",
                InvType = InventoryType.Settings, Asset = AssetType.Settings,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(bypassed, new()
            {
                Name = "a-setting-the-bypassed-region-still-refuses",
                Cap = "UpdateSettingsAgentInventory",
                InvType = InventoryType.Settings, Asset = AssetType.Settings,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(seated, new()
            {
                Name = "material", Cap = "UpdateMaterialAgentInventory",
                InvType = InventoryType.Material, Asset = AssetType.Material
            }),
            // 405: the material arm's refusal is the settings' text copied, so
            // these two carry one message between them and only the case's own
            // `inv_type` tells them apart.
            SaveCase(seated, new()
            {
                Name = "a-material-the-bits-refuse", Cap = "UpdateMaterialAgentInventory",
                InvType = InventoryType.Material, Asset = AssetType.Material,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            SaveCase(bypassed, new()
            {
                Name = "a-material-the-bypassed-region-still-refuses",
                Cap = "UpdateMaterialAgentInventory",
                InvType = InventoryType.Material, Asset = AssetType.Material,
                Permissions = (uint)OpenSim.Framework.PermissionMask.Transfer
            }),
            // The cap's own asset type against the item's, for the three new
            // types. Each is the shape `a-notecard-at-the-script-cap` already
            // carries, and together they fix `ItemAssetType` (145-155) to the
            // number the cap was registered with and not to the item's.
            SaveCase(seated, new()
            {
                Name = "a-gesture-at-the-notecard-cap",
                InvType = InventoryType.Gesture, Asset = AssetType.Gesture
            }),
            SaveCase(seated, new()
            {
                Name = "a-notecard-at-the-gesture-cap", Cap = "UpdateGestureAgentInventory"
            }),
            SaveCase(seated, new()
            {
                Name = "a-setting-at-the-material-cap", Cap = "UpdateMaterialAgentInventory",
                InvType = InventoryType.Settings, Asset = AssetType.Settings
            }),
            // ---- Q929: the anim-set, whose delegate is commented out ----
            // `UpdateAnimSetItemAsset` (26-29) is one commented-out call, so the
            // cap is registered and answered (257, with no partner: 258 is
            // commented out too) and nothing else happens. The item is seeded as
            // an anim-set on both numbers — 96 for `InvType` and 96 for
            // `AssetType`, `CustomInventoryType.AnimationSet` and
            // `CustomAssetType.AnimationSet` (`CustomTypes.cs` 30-40) — so a
            // region that ran the save instead would have to match asset type 96
            // at the offer and would answer an `LLSDAssetUploadResponse` here,
            // which the recording reads as no body at all, one uploader and a
            // repointed item.
            SaveCase(seated, new()
            {
                Name = "anim-set", Cap = "UpdateAnimSetAgentInventory",
                InvType = (InventoryType)OpenSim.Framework.CustomInventoryType.AnimationSet,
                Asset = (AssetType)OpenSim.Framework.CustomAssetType.AnimationSet
            }),
            // The handler's own three gates still run ahead of the delegate, so
            // the two refusals above it are the anim-set cap's as well.
            SaveCase(seated, new()
            {
                Name = "get-on-the-anim-set-cap", Cap = "UpdateAnimSetAgentInventory",
                OfferMethod = "GET"
            }),
            SaveCase(seated, new()
            {
                Name = "a-body-that-will-not-parse-on-the-anim-set-cap",
                Cap = "UpdateAnimSetAgentInventory", Raw = "not llsd at all"
            }),
            // An anim-set item at a cap whose asset type is the gesture's, which
            // is the one place the anim-set's number is compared with anything.
            SaveCase(seated, new()
            {
                Name = "an-anim-set-at-the-gesture-cap", Cap = "UpdateGestureAgentInventory",
                InvType = (InventoryType)OpenSim.Framework.CustomInventoryType.AnimationSet,
                Asset = (AssetType)OpenSim.Framework.CustomAssetType.AnimationSet
            }),
        };
        return new JsonObject
        {
            ["max_data_size"] = 10000000,
            ["constants"] = new JsonObject
            {
                ["asset_type_notecard"] = (int)AssetType.Notecard,
                ["asset_type_lsl_text"] = (int)AssetType.LSLText,
                ["asset_type_texture"] = (int)AssetType.Texture,
                // The three Q929 adds, and the anim-set's, which is not an
                // `OpenMetaverse.AssetType` member at all: 28's commented-out
                // call passes `CustomInventoryType.AnimationSet`, and
                // `CustomTypes.cs` 30-40 declares the asset and the inventory
                // number as the one value 0x60 under two names.
                ["asset_type_gesture"] = (int)AssetType.Gesture,
                ["asset_type_settings"] = (int)AssetType.Settings,
                ["asset_type_material"] = (int)AssetType.Material,
                ["asset_type_animation_set"] = (int)OpenSim.Framework.CustomAssetType.AnimationSet,
                ["inventory_type_notecard"] = (int)InventoryType.Notecard,
                ["inventory_type_lsl"] = (int)InventoryType.LSL,
                ["inventory_type_object"] = (int)InventoryType.Object,
                ["inventory_type_texture"] = (int)InventoryType.Texture,
                ["inventory_type_gesture"] = (int)InventoryType.Gesture,
                ["inventory_type_settings"] = (int)InventoryType.Settings,
                ["inventory_type_material"] = (int)InventoryType.Material,
                ["inventory_type_animation_set"] =
                    (int)OpenSim.Framework.CustomInventoryType.AnimationSet,
                ["permission_mask_modify"] = (int)OpenSim.Framework.PermissionMask.Modify,
                ["permission_mask_copy"] = (int)OpenSim.Framework.PermissionMask.Copy,
                ["permission_mask_transfer"] = (int)OpenSim.Framework.PermissionMask.Transfer
            },
            ["registration"] = SavedCapRegistration(seated),
            ["cases"] = cases
        };
    }

    /// <summary>
    /// The pinned gesture toggles of Q929 FIX 2: two initially inactive gesture
    /// rows, the activate packet the viewer sends for both, and the deactivate
    /// packet for the first, each run through the pin's real dispatch, with the
    /// rows the packets actually updated recorded after each step. Ferroan
    /// replays the recorded rows through its selection and its login list
    /// (`crates/ferroan-services/src/inventory/tests.rs`) and the recorded
    /// blocks through its gesture walk (`crates/ferroan-region/src/gesture_save.rs`).
    ///
    /// The rows are seeded through `Scene.AddInventoryItem` (Scene.Inventory.cs
    /// 614-624) with a fixed folder UUID that has no folder row of its own: the
    /// test plugin's `StoreItem` does no folder validation, and
    /// `AddInventoryItem`'s first branch stores the item as given when its
    /// folder is nonzero. Each row's asset id differs from its item id — the
    /// activate block carries both, and the pinned handler passes
    /// `data[i].AssetID` before `data[i].ItemID` (LLClientView.cs 11514-11517),
    /// so a walk that swapped the two would write the wrong row's bit.
    ///
    /// The pin's own login list cannot be recorded here: the test storage
    /// plugin's `GetActiveGestures` (TestXInventoryDataPlugin.cs 189) throws
    /// `NotImplementedException`. The selection SQL is witnessed separately by
    /// `tools/inventory-oracle`'s get-active-gestures recording; what this
    /// section witnesses is the packet path — the bit each packet writes to the
    /// rows it updates, over the ids the packets carry.
    /// </summary>
    static JsonObject GestureToggles()
    {
        using Wire wire = Wire.Open();
        Scene scene = wire.Scene;
        // The module subscribes its two delegates on the client's OnNewClient
        // event (GesturesModule.cs 54-58, 79-83), the way a region hears of a
        // client connecting; TriggerOnNewClient (EventManager.cs 1317) fires it.
        new GesturesModule().AddRegion(scene);
        scene.EventManager.TriggerOnNewClient(wire.Client);

        UUID folder = GestureIdAt(0xf1);
        var rows = new (UUID Item, UUID Asset, string Name)[]
        {
            (GestureIdAt(1), GestureIdAt(0xa1), "gesture one"),
            (GestureIdAt(2), GestureIdAt(0xa2), "gesture two")
        };
        foreach ((UUID item, UUID asset, string name) in rows)
        {
            var seeded = new InventoryItemBase
            {
                ID = item,
                Name = name,
                Description = "a seeded gesture",
                AssetID = asset,
                Owner = Agent,
                Folder = folder,
                AssetType = (int)AssetType.Gesture,
                InvType = (int)InventoryType.Gesture
            };
            if (!scene.AddInventoryItem(seeded, false))
                throw new InvalidOperationException("the pin did not take the seeded row " + item);
        }

        var seed = new JsonArray();
        foreach (var (item, _, _) in rows)
            seed.Add(DescribeGestureRow(scene, item));

        var activateBlocks = new JsonArray();
        var activate = new ActivateGesturesPacket
        {
            AgentData = new ActivateGesturesPacket.AgentDataBlock
            {
                AgentID = Agent,
                SessionID = Session,
                Flags = 0
            },
            Data = new ActivateGesturesPacket.DataBlock[rows.Length]
        };
        for (int i = 0; i < rows.Length; i++)
        {
            activate.Data[i] = new ActivateGesturesPacket.DataBlock
            {
                ItemID = rows[i].Item,
                AssetID = rows[i].Asset,
                GestureFlags = 0
            };
            activateBlocks.Add(new JsonObject
            {
                ["item_id"] = rows[i].Item.ToString(),
                ["asset_id"] = rows[i].Asset.ToString(),
                ["gesture_flags"] = 0
            });
        }
        wire.SendThroughDispatch(activate);

        var afterActivate = new JsonArray();
        foreach (var (item, _, _) in rows)
            afterActivate.Add(DescribeGestureRow(scene, item));

        var deactivate = new DeactivateGesturesPacket
        {
            AgentData = new DeactivateGesturesPacket.AgentDataBlock
            {
                AgentID = Agent,
                SessionID = Session,
                Flags = 0
            },
            Data = new[]
            {
                new DeactivateGesturesPacket.DataBlock { ItemID = rows[0].Item, GestureFlags = 0 }
            }
        };
        var deactivateBlocks = new JsonArray
        {
            new JsonObject { ["item_id"] = rows[0].Item.ToString(), ["gesture_flags"] = 0 }
        };
        wire.SendThroughDispatch(deactivate);

        var afterDeactivate = new JsonArray();
        foreach (var (item, _, _) in rows)
            afterDeactivate.Add(DescribeGestureRow(scene, item));

        return new JsonObject
        {
            ["agent"] = Agent.ToString(),
            ["folder"] = folder.ToString(),
            ["seed"] = seed,
            ["activate"] = new JsonObject
            {
                ["blocks"] = activateBlocks,
                ["rows_after"] = afterActivate
            },
            ["deactivate"] = new JsonObject
            {
                ["blocks"] = deactivateBlocks,
                ["rows_after"] = afterDeactivate
            }
        };
    }

    /// <summary>
    /// A fixed id for the gesture rig, on the pattern the save rigs'
    /// <c>ItemIdAt</c> uses. The base is this section's because the wearables and
    /// saved-item rigs carry their own and the same id in two inventories would
    /// read as one item; the asset ids sit at <c>0xa1</c> and <c>0xa2</c> against
    /// the item ids' <c>1</c> and <c>2</c>, so no row's asset id is its item id.
    /// </summary>
    static UUID GestureIdAt(long serial)
    {
        string text = string.Format("00000000-0000-0000-0000-{0:X12}", 0x929_0000 + serial);
        return UUID.TryParse(text, out UUID id)
            ? id
            : throw new InvalidOperationException(text);
    }

    /// <summary>
    /// One row as the pin's inventory service sees it, read back through the
    /// <c>GetItem</c> (XInventoryService.cs 755-763) the module's two methods
    /// call themselves. Throws rather than records a null: a row the packets
    /// should have updated and the service does not hold is a broken rig, not an
    /// observation.
    /// </summary>
    static JsonObject DescribeGestureRow(Scene scene, UUID id)
    {
        InventoryItemBase item = scene.InventoryService.GetItem(Agent, id);
        if (item is null)
            throw new InvalidOperationException("the pin's inventory does not hold " + id);
        return new JsonObject
        {
            ["item_id"] = item.ID.ToString(),
            ["asset_id"] = item.AssetID.ToString(),
            ["name"] = item.Name,
            ["description"] = item.Description,
            ["inv_type"] = item.InvType,
            ["asset_type"] = item.AssetType,
            ["owner"] = item.Owner.ToString(),
            ["folder"] = item.Folder.ToString(),
            ["permissions"] = item.CurrentPermissions,
            ["flags"] = item.Flags
        };
    }

    /// <summary>
    /// What <c>DefaultPermissionsModule.ParseUserSetConfigSetting</c>
    /// (<c>PermissionsModule.cs</c> 583-610) makes of the
    /// <c>allowed_script_editors</c> value, and which section it reads. The
    /// method and the <c>UserSet</c> enum it returns (70-74) are both private, so
    /// this reaches them by reflection rather than by writing the grammar out
    /// again: the decision the save reads is
    /// <c>m_allowedScriptEditors == UserSet.Administrators</c> at 1426, and every
    /// value the parse at 598 throws on leaves the default the field carries
    /// (102, kept by the catch at 600-607).
    ///
    /// <c>administrators</c> is that decision and <c>parsed</c> the member's own
    /// name, so a value that parses to no member (<c>2</c>, <c>-1</c>) is told
    /// from one that does not parse at all. <c>sections</c> is the read the
    /// helper makes at 587-588 through <c>Util.GetConfigVarFromSections</c> over
    /// the two sections it names, which is what decides between a value in
    /// <c>[Permissions]</c> and one in <c>[Startup]</c>; row 0 is the answer for
    /// a region whose configuration names no such section at all, and the rows
    /// whose <c>permissions</c> is empty or blank are the answer for one that
    /// names the section and leaves the key with nothing to read.
    /// </summary>
    static JsonObject UserSetParse()
    {
        MethodInfo parse = typeof(OpenSim.Region.CoreModules.World.Permissions.DefaultPermissionsModule)
            .GetMethod("ParseUserSetConfigSetting", BindingFlags.NonPublic | BindingFlags.Static)
            ?? throw new InvalidOperationException("no ParseUserSetConfigSetting");
        Type userSet = typeof(OpenSim.Region.CoreModules.World.Permissions.DefaultPermissionsModule)
            .GetNestedType("UserSet", BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("no nested UserSet");
        object administrators = Enum.Parse(userSet, "Administrators");
        object everybody = Enum.Parse(userSet, "All");

        JsonObject Outcome(string startup, string permissions)
        {
            var config = new IniConfigSource();
            if (startup is not null)
                config.AddConfig("Startup").Set("allowed_script_editors", startup);
            if (permissions is not null)
                config.AddConfig("Permissions").Set("allowed_script_editors", permissions);
            object parsed = parse.Invoke(null, new object[]
            {
                config, "allowed_script_editors", everybody
            });
            return new JsonObject
            {
                ["startup"] = startup,
                ["permissions"] = permissions,
                ["parsed"] = parsed.ToString(),
                ["administrators"] = parsed.Equals(administrators)
            };
        }

        var values = new JsonArray();
        foreach (string raw in new[]
        {
            // Nothing at all, and the words a YAML-or-JSON habit would put here.
            "", " ", "null", "true", "false",
            // The two names the enum declares, in the cases the parse compares.
            "All", "Administrators", "all", "administrators", "ADMINISTRATORS",
            "AdMiNiStRaToRs",
            // The whitespace the parse trims, and the fold it does not trim for.
            " Administrators", "Administrators ", " Administrators ", "\tAdministrators",
            "gods", "Gods", "GODS", " gods ", "GODS\n",
            // A number naming a value by its own, up to the underlying type's
            // range, and the forms that are neither a name nor a decimal.
            "0", "1", "01", "+1", "-1", "-0", "2", "2147483647", "2147483648",
            "4294967296", "9999999999999999999999", " 1", "1 ", " 1 ",
            "1.0", "0x1", "1e0", "1_0",
            // A list of names, which the parse combines, and a list carrying a
            // number or a name the enum does not declare, which it refuses.
            "All,All", "Administrators,Administrators", "All,Administrators",
            "Administrators,All", "all,administrators", "ADMINISTRATORS,all",
            "All, Administrators", "All , Administrators",
            "1,1", "Administrators,1", "1,Administrators", "0,1", "1,0",
            "YEngine,All", "All,YEngine", "one,All", "All,one",
            ",", "All,", ",All", "All,,Administrators", "All, ,Administrators",
            // Digits and letters no ASCII comparison reaches.
            "１", "ａｌｌ", "Ⅰ", "YEngine",
        })
        {
            // No `[Startup]` section here, so the walk at `Util.cs` 2156-2172 has
            // one section to carry and the parse is handed `raw` and nothing else.
            // A blank therefore reaches the parse rather than falling through to a
            // value underneath, which is the shape the rows below the sections
            // array are built to tell apart.
            values.Add(Outcome(null, raw));
        }

        // The two sections 587-588 names, in the order `GetConfigVarFromSections`
        // walks them. The first row holds neither, which is the case the shipped
        // ini is in: no section exists to read, so the parse is handed the
        // default's own name and answers the default. A row whose `permissions`
        // is empty holds the section with the key set to nothing, which Nini
        // 0.9.2.16 keeps as an empty value rather than dropping -- measured with
        // the pinned package, where `Configs["Permissions"].GetString(key, "All")`
        // answers `""` for both `key =` in a file and `Set(key, "")` -- so the
        // section wins the walk, the parse throws on the empty string, and the
        // default is left. That is what makes `gods` in `[Startup]` unable to
        // answer under an empty `[Permissions]` key, which the `("gods", "")` and
        // `("gods", "   ")` rows record.
        var sections = new JsonArray
        {
            Outcome(null, null),
            Outcome(null, "Administrators"),
            Outcome("Administrators", null),
            Outcome("Administrators", "Administrators"),
            Outcome("All", "Administrators"),
            Outcome("Administrators", "All"),
            Outcome("1", "All"),
            Outcome("All", "1"),
            Outcome("gods", "All"),
            Outcome("All", "gods"),
            Outcome("Administrators", "not a value"),
            Outcome("gods", ""),
            Outcome("gods", "   "),
            Outcome("", "Administrators"),
            Outcome(null, ""),
            Outcome(null, " "),
        };
        return new JsonObject
        {
            ["setting"] = "allowed_script_editors",
            ["enum"] = "UserSet",
            ["values"] = values,
            ["sections"] = sections
        };
    }

    /// <summary>
    /// Which of the names the pin registers, the random local path it minted,
    /// and whether that path is in the listener's simple-stream dictionary,
    /// which is where <c>BaseHttpServer.AddSimpleStreamHandler</c> puts a cap
    /// and where <c>Find</c> reads. <c>CapsHandlers.AddSimpleHandler</c> adds
    /// the handler to the cap dictionary and, only when <c>addToListener</c> is
    /// set, to the listener. A pair's two names share one handler and so one
    /// path, one handler being built per asset type and registered under both
    /// names, and the name registered with <c>true</c> has already put that
    /// path there, so all sixteen answer on it, the second reaching the same
    /// handler through it even though its own <c>addToListener</c> was false.
    /// <c>NewFileAgentInventory</c> goes through <c>Caps.RegisterHandler</c>,
    /// whose indexer adds an ordinary stream handler rather than a simple one,
    /// so its path is not in the dictionary this reads.
    /// </summary>
    static JsonArray SavedCapRegistration(SaveRig rig)
    {
        var rows = new JsonArray();
        Dictionary<string, string> paths = rig.Caps.CapsHandlers.GetCapsLocalPaths();
        foreach (string name in SavedCapNames)
        {
            bool known = paths.TryGetValue(name, out string path);
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["local"] = known,
                ["local_path_is_uuid"] = known && path.Length == 37 && path[0] == '/'
                    && UUID.TryParse(path.Substring(1), out _),
                ["listener_has_path"] = known && rig.Server.Find(path) != null,
                ["external"] = rig.Caps.ExternalCapsHandlers.TryGetValue(name, out string url)
                    ? url
                    : null
            });
        }
        return rows;
    }

    /// <summary>What one case changes about the rig, the offer and the upload.</summary>
    sealed class SaveSettings
    {
        public string Name = "case";
        public string Cap = "UpdateNotecardAgentInventory";
        public InventoryType InvType = InventoryType.Notecard;
        public AssetType Asset = AssetType.Notecard;
        public UUID Owner = Agent;
        public uint Permissions = uint.MaxValue;
        public UUID ItemId = SavedItem;
        public UUID TaskId = UUID.Zero;
        public string Target;
        public string OfferMethod = "POST";
        public string OfferFrom = "127.0.0.1";
        public string UploadMethod = "POST";
        public string UploadFrom = "127.0.0.1";
        public byte[] Body = Encoding.UTF8.GetBytes("the saved bytes");

        /// Replaces the LLSD body the settings would build, for the two cases
        /// that send a body the pin's own parser refuses.
        public string Raw;

        /// <summary>
        /// The asset service the upload's 414 reaches, in place of the one the
        /// rig loaded: <c>null</c> leaves it alone, <c>"refuses"</c> installs the
        /// refusal <c>AssetService.Store</c> itself answers and <c>"throws"</c>
        /// installs the fault the same method raises. The two are the pin's only
        /// two outcomes for a store that did not take the asset, and they differ
        /// in whether 416 runs.
        /// </summary>
        public string AssetStore;

        /// <summary>
        /// The inventory service the upload's 416 reaches, in place of the one the
        /// rig loaded: <c>null</c> leaves it alone and <c>"throws"</c> installs the
        /// fault <c>InventoryService.UpdateItem</c> raises when its
        /// <c>m_Database.StoreItem</c> (709) cannot answer. The reads the save
        /// makes still go to the rig's own service, so only the write fails, and
        /// the throw leaves 419 and 755-756 unreached the way a fault at 414 does.
        /// </summary>
        public string InventoryWrite;
    }

    /// <summary>
    /// Sets the scene's asset service, the protected field <c>Scene.AssetService</c>
    /// (613-623) reads and caches, which is the only door a case has onto the
    /// service the save's 414 reaches.
    /// </summary>
    static void SetAssetService(Scene scene, IAssetService service)
    {
        FieldInfo field = typeof(Scene).GetField(
            "m_AssetService", BindingFlags.Instance | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException("Scene carries no m_AssetService field");
        field.SetValue(scene, service);
    }

    /// <summary>
    /// Sets the scene's inventory service, the protected field
    /// <c>Scene.m_InventoryService</c> (337) that the <c>InventoryService</c>
    /// property (636-650) caches and returns, which is the only door a case has
    /// onto the service the save's 416 reaches.
    /// </summary>
    static void SetInventoryService(Scene scene, IInventoryService service)
    {
        FieldInfo field = typeof(Scene).GetField(
            "m_InventoryService", BindingFlags.Instance | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException("Scene carries no m_InventoryService field");
        field.SetValue(scene, service);
    }

    /// <summary>
    /// An asset service standing in for the one the save's 414 reaches, in the
    /// two ways a real service differs from the one a rig loads.
    ///
    /// `refuses` is the refusal <c>AssetService.Store</c> answers itself
    /// (`AssetService.cs` 170-189): <c>m_Database.StoreAsset</c> returned false,
    /// so <c>Store</c> answers <c>UUID.Zero.ToString()</c> (177-180) and nothing
    /// was stored. `throws` is the other outcome the same method has, when
    /// <c>m_Database</c> (172, 177) cannot answer at all: the exception leaves 414
    /// before 416 and reaches the bare 500 at `SimpleBinaryHandler.cs` 147-150.
    ///
    /// Every other member raises in both modes. A case that installs one reads
    /// nothing back through it — <c>CreateAsset</c> (412) is a local builder and
    /// the item service is the rig's own — and the real service goes back before
    /// the recording looks anything up.
    /// </summary>
    sealed class StubAssetService : IAssetService
    {
        /// <summary>How many times 414 reached this service.</summary>
        public int Stores;

        readonly bool _throws;

        public StubAssetService(bool throws) => _throws = throws;

        public AssetBase Get(string id) => throw new NotSupportedException(id);

        public AssetBase Get(string id, string foreignAssetService, bool storeOnLocalGrid)
            => throw new NotSupportedException(id);

        public AssetMetadata GetMetadata(string id) => throw new NotSupportedException(id);

        public byte[] GetData(string id) => throw new NotSupportedException(id);

        public AssetBase GetCached(string id) => throw new NotSupportedException(id);

        public bool Get(string id, object sender, AssetRetrieved handler)
            => throw new NotSupportedException(id);

        public void Get(string id, string foreignAssetService, bool storeOnLocalGrid,
            SimpleAssetRetrieved callBack) => throw new NotSupportedException(id);

        public bool[] AssetsExist(string[] ids) => throw new NotSupportedException();

        public string Store(AssetBase asset)
        {
            Stores++;
            if (_throws)
                throw new InvalidOperationException("the asset database could not take the asset");
            return UUID.Zero.ToString();
        }

        public bool UpdateContent(string id, byte[] data) => throw new NotSupportedException(id);

        public bool Delete(string id) => throw new NotSupportedException(id);
    }

    /// <summary>
    /// An inventory service standing in for the one the save's 416 reaches, in
    /// the one way a real service differs from the one a rig loads: the write
    /// fails. <c>GetItem</c> hands every read to the service the rig loaded, so
    /// the offer's read and the module's 324 re-read both find the seeded item,
    /// and only <c>UpdateItem</c> — 416 — raises, the fault
    /// <c>XInventoryService.UpdateItem</c> leaves its caller when
    /// <c>m_Database.StoreItem</c> (709) cannot answer. The throw passes through
    /// 419 and through <c>Scene.CapsUpdateItemAsset</c>'s unguarded module call
    /// (<c>Scene.Inventory.cs</c> 754), so 755-756 never runs and the item keeps
    /// the reference it had.
    ///
    /// Every other member raises: a case that installs one writes nothing else
    /// through it, and the real service goes back before the recording looks
    /// anything up.
    /// </summary>
    sealed class StubInventoryService : IInventoryService
    {
        /// <summary>How many times 416 reached this service.</summary>
        public int Updates;

        readonly IInventoryService _real;

        public StubInventoryService(IInventoryService real) => _real = real;

        public bool CreateUserInventory(UUID user) => throw new NotSupportedException();

        public List<InventoryFolderBase> GetInventorySkeleton(UUID userId)
            => throw new NotSupportedException();

        public InventoryFolderBase GetRootFolder(UUID userID) => throw new NotSupportedException();

        public InventoryFolderBase GetFolderForType(UUID userID, FolderType type)
            => throw new NotSupportedException();

        public InventoryCollection GetFolderContent(UUID userID, UUID folderID)
            => throw new NotSupportedException();

        public InventoryCollection[] GetMultipleFoldersContent(UUID userID, UUID[] folderIDs)
            => throw new NotSupportedException();

        public List<InventoryItemBase> GetFolderItems(UUID userID, UUID folderID)
            => throw new NotSupportedException();

        public bool AddFolder(InventoryFolderBase folder) => throw new NotSupportedException();

        public bool UpdateFolder(InventoryFolderBase folder) => throw new NotSupportedException();

        public bool MoveFolder(InventoryFolderBase folder) => throw new NotSupportedException();

        public bool DeleteFolders(UUID userID, List<UUID> folderIDs)
            => throw new NotSupportedException();

        public bool DeleteFolders(UUID userID, List<UUID> folderIDs, bool onlyIfTrash)
            => throw new NotSupportedException();

        public bool PurgeFolder(InventoryFolderBase folder) => throw new NotSupportedException();

        public bool AddItem(InventoryItemBase item) => throw new NotSupportedException();

        public bool UpdateItem(InventoryItemBase item)
        {
            Updates++;
            throw new InvalidOperationException("the inventory database could not store the item");
        }

        public bool MoveItems(UUID ownerID, List<InventoryItemBase> items)
            => throw new NotSupportedException();

        public bool DeleteItems(UUID userID, List<UUID> itemIDs)
            => throw new NotSupportedException();

        public InventoryItemBase GetItem(UUID userID, UUID itemID) => _real.GetItem(userID, itemID);

        public InventoryItemBase[] GetMultipleItems(UUID userID, UUID[] ids)
            => throw new NotSupportedException();

        public InventoryFolderBase GetFolder(UUID userID, UUID folderID)
            => throw new NotSupportedException();

        public bool HasInventoryForUser(UUID userID) => throw new NotSupportedException();

        public List<InventoryItemBase> GetActiveGestures(UUID userId)
            => throw new NotSupportedException();

        public int GetAssetPermissions(UUID userID, UUID assetID)
            => throw new NotSupportedException();
    }

    static JsonObject SaveCase(SaveRig rig, SaveSettings s)
    {
        rig.Seed(s);
        Dictionary<string, string> paths = rig.Caps.CapsHandlers.GetCapsLocalPaths();
        if (!paths.TryGetValue(s.Cap, out string capPath))
            throw new InvalidOperationException(s.Name + ": " + s.Cap + " is not registered");
        ISimpleStreamHandler offerHandler = rig.Server.Find(capPath)
            ?? throw new InvalidOperationException(s.Name + ": the cap path is not on the listener");
        byte[] request = s.Raw == null ? LlsdOffer(s) : Encoding.UTF8.GetBytes(s.Raw);
        int before = rig.Server.Count;
        // `HttpResponse`'s constructor sets `Status = HttpStatusCode.OK`
        // (`HttpResponse.cs` 34-47), and every status recorded below comes from
        // a handler that sets one of its own — except the anim-set's, whose
        // delegate is commented out (`UpdateItemAsset.cs` 26-29) and leaves the
        // response untouched. The mock's own default is 0, which is the mock's
        // and not the server's, so each reply starts where the server's does.
        var offerReply = new TestOSHttpResponse { StatusCode = 200 };
        offerHandler.Handle(
            new PostedBody(s.OfferMethod, capPath, IPAddress.Parse(s.OfferFrom),
                new MemoryStream(request)),
            offerReply);
        var result = new JsonObject
        {
            ["name"] = s.Name,
            ["cap"] = s.Cap,
            ["seated"] = rig.Seated,
            ["bypass"] = rig.Bypass,
            // The configuration facts the rig was built with, so a replay can
            // run the case on a region that reads the same editor set, the same
            // account level, the same inventory module and the same engine-choice
            // switch. `null` is the shipped default, `UserSet.All` (102).
            ["script_editors"] = rig.ScriptEditors,
            ["account_level"] = rig.AccountLevel,
            ["inventory_access_module"] = rig.InventoryModule,
            ["script_engine_choice"] = rig.ScriptEngineChoice,
            ["asset_store"] = s.AssetStore,
            ["request"] = s.Raw ?? Encoding.UTF8.GetString(request),
            ["item"] = rig.Item is null ? null : rig.Describe(rig.Item),
            ["offer_method"] = s.OfferMethod,
            ["offer_from"] = s.OfferFrom,
            ["upload_method"] = s.UploadMethod,
            ["upload_from"] = s.UploadFrom,
            ["body_len"] = s.Body.Length,
            ["body_sha256"] = Convert.ToHexString(SHA256.HashData(s.Body)).ToLowerInvariant(),
            ["offer_status"] = offerReply.StatusCode,
            ["offer_content_type"] = offerReply.ContentType,
            ["uploaders_added"] = rig.Server.Count - before,
            ["offer_alerts"] = rig.AlertFacts()
        };
        if (offerReply.RawBuffer == null)
        {
            result["offer_body"] = null;
            // The read-back is recorded here as well as after an upload, so a
            // cap whose delegate answers nothing at all — the anim-set, whose
            // body is one commented-out call (`UpdateItemAsset.cs` 26-29) — is
            // witnessed as leaving the item, the store and the viewer exactly as
            // it found them, and not merely as offering nothing.
            RecordOutcome(result, rig, s, null);
            return result;
        }
        string offer = Encoding.UTF8.GetString(offerReply.RawBuffer);
        const string open = "<key>uploader</key><string>";
        int at = offer.IndexOf(open, StringComparison.Ordinal);
        if (at < 0)
        {
            result["offer_body"] = offer;
            // The same read-back, for the shape a refusal at the offer takes: the
            // module answered and wrote a body, and there is no uploader in it,
            // so no upload runs. The item, the store and the viewer are recorded
            // as they stand, which is what tells a reader that the refusal
            // happened before the module's write at 412-416 rather than instead
            // of a write that never differed from the seed.
            RecordOutcome(result, rig, s, null);
            return result;
        }
        at += open.Length;
        string uploader = offer.Substring(
            at, offer.IndexOf("</string>", at, StringComparison.Ordinal) - at);
        const string prefix = "http://127.0.0.1:9000";
        if (!uploader.StartsWith(prefix + "/", StringComparison.Ordinal)
            || !UUID.TryParse(uploader.Substring(prefix.Length + 1), out _))
            throw new InvalidOperationException(s.Name + ": uploader URL has another shape: " + uploader);
        string uploaderPath = uploader.Substring(prefix.Length);
        result["offer_body"] = offer.Replace(uploader, prefix + "/" + Uploader);
        ISimpleStreamHandler binary = rig.Server.Find(uploaderPath);
        result["max_data_size"] = binary is SimpleBinaryHandler simple ? simple.MaxDataSize : (int?)null;
        if (binary == null)
        {
            // The offer named an uploader and the listener holds no handler for
            // it. No case in the set reaches this — every offer the pin writes
            // names an uploader `SimpleBinaryHandler` added — so the branch is
            // recorded rather than assumed: the same read-back, an absent
            // `max_data_size`, and nothing uploaded.
            RecordOutcome(result, rig, s, null);
            return result;
        }
        // `s.AssetStore` installs the service 414 reaches. `Scene.AssetService`
        // (613-623) caches the module's service into `m_AssetService` on its first
        // read, so the real one is read here first and put back below: the seed
        // ran before this and needed it, and `Stored` reads it after. A refusal
        // leaves 416 to run and the item to be repointed at an asset nothing
        // stored; a throw leaves 416 and 756 unwritten and reaches the bare 500 at
        // `SimpleBinaryHandler.cs` 147-150.
        IAssetService kept = rig.Scene.AssetService;
        StubAssetService stub = null;
        if (s.AssetStore is not null)
        {
            stub = new StubAssetService(s.AssetStore == "throws");
            SetAssetService(rig.Scene, stub);
        }
        // `s.InventoryWrite` installs the service 416 reaches, for the case whose
        // write fails rather than the document's. `Scene.InventoryService`
        // (636-650) caches the module's service into `m_InventoryService` on its
        // first read, so the real one is read here first and put back below: the
        // seed ran before this and needed it, and the read-back after the upload
        // needs it. The stub's `GetItem` hands every read to it, so the offer's
        // read and the module's 324 re-read still find the seeded item and only
        // the 416 write raises — which leaves 419 and 755-756 unreached and the
        // item pointing at the reference it had.
        IInventoryService keptInventory = rig.Scene.InventoryService;
        StubInventoryService inventoryStub = null;
        if (s.InventoryWrite is not null)
        {
            inventoryStub = new StubInventoryService(keptInventory);
            SetInventoryService(rig.Scene, inventoryStub);
        }
        var uploadReply = new TestOSHttpResponse();
        binary.Handle(
            new PostedBody(s.UploadMethod, uploaderPath, IPAddress.Parse(s.UploadFrom),
                new MemoryStream(s.Body)),
            uploadReply);
        if (stub is not null)
        {
            SetAssetService(rig.Scene, kept);
            result["asset_store_calls"] = stub.Stores;
        }
        if (inventoryStub is not null)
        {
            SetInventoryService(rig.Scene, keptInventory);
            // One call is 416's own write, which raised. A compile target the
            // throw had not taken 755-756 with it would be a second call here, so
            // the count witnesses the skip and not only the fault.
            result["inventory_write_calls"] = inventoryStub.Updates;
        }
        result["upload_status"] = uploadReply.StatusCode;
        result["upload_content_type"] = uploadReply.ContentType;
        // `Stop()` is `process`'s first act, so the path is gone whether the
        // upload was admitted or refused; the transport's own 400 and 413 are
        // answered before it and leave the path where it was.
        result["uploader_kept"] = rig.Server.Find(uploaderPath) != null;
        RecordOutcome(result, rig, s, uploadReply);
        return result;
    }

    /// <summary>
    /// What the case left behind: the upload's body when there was one, the
    /// item read back after it, the document the asset store holds for it and
    /// the two alerts the viewer heard.
    /// </summary>
    /// <param name="uploadReply">
    /// Null when the offer wrote no answer and so there was no upload to run —
    /// a refusal at the offer, or a cap whose delegate answers nothing at all.
    /// </param>
    static void RecordOutcome(
        JsonObject result, SaveRig rig, SaveSettings s, TestOSHttpResponse uploadReply)
    {
        // Read back under the item's own owner, not the cap's agent: for
        // `another-agents-item` the agent lookup finds nothing, which is the
        // pin's own reason for answering `item not found`, and this is the only
        // way to record that the stranger's item was left alone.
        InventoryItemBase after = rig.Scene.InventoryService.GetItem(s.Owner, s.ItemId);
        bool saved = after != null && after.AssetID != UUID.Zero && after.AssetID != rig.OldAssetId;
        if (uploadReply is not null)
        {
            string complete = uploadReply.RawBuffer == null
                ? null
                : Encoding.UTF8.GetString(uploadReply.RawBuffer)
                    .Replace((saved ? after.AssetID : rig.OldAssetId).ToString(),
                        saved ? NewAsset : OldAsset);
            if (complete != null
                && complete.Contains("<key>state</key><string>complete</string>", StringComparison.Ordinal)
                && !complete.Contains(">" + NewAsset + "<", StringComparison.Ordinal))
                throw new InvalidOperationException(
                    s.Name + ": the completion does not name the stored asset");
            result["upload_body"] = complete;
        }
        result["item_after"] = after is null ? null : rig.Describe(after);
        result["stored"] = saved ? SaveRig.Stored(rig.Scene, after.AssetID) : null;
        result["alerts"] = rig.AlertFacts();
    }

    static byte[] LlsdOffer(SaveSettings s)
    {
        var map = new OpenMetaverse.StructuredData.OSDMap();
        if (s.ItemId != UUID.Zero)
            map["item_id"] = OpenMetaverse.StructuredData.OSD.FromUUID(s.ItemId);
        if (s.TaskId != UUID.Zero)
            map["task_id"] = OpenMetaverse.StructuredData.OSD.FromUUID(s.TaskId);
        if (s.Target != null)
            map["target"] = OpenMetaverse.StructuredData.OSD.FromString(s.Target);
        return Encoding.UTF8.GetBytes(
            OpenMetaverse.StructuredData.OSDParser.SerializeLLSDXmlString(map));
    }

    /// <summary>
    /// One scene with its presence, its own listener and the items the cases
    /// save. `bypass` is a `DefaultPermissionsModule.Initialise` reading, so a
    /// region that bypasses needs a scene of its own. `scriptEditors` names the
    /// `allowed_script_editors` value `PermissionsModule.Initialise` (177-178)
    /// reads and `CanEditScript` (1426) applies, and `accountLevel` is the
    /// saving agent's account level, which `ScenePresence` (1209-1212) carries
    /// into the presence's `GodController` and `IsGridAdministrator` (648-652)
    /// compares against 200 under `allow_grid_gods`; both are the two reads the
    /// script arm makes that the item's own bits do not answer, so a rig that
    /// needs one of them needs a scene of its own.
    /// </summary>
    sealed class SaveRig
    {
        public Scene Scene;
        public OracleServer Server;
        public OpenSim.Framework.Capabilities.Caps Caps;
        public OpenSim.Region.ClientStack.LindenCaps.BunchOfCaps Bunch;
        public InventoryItemBase Item;
        public UUID OldAssetId;
        public UUID Folder;
        public bool Seated;
        public bool Bypass;
        public long Base;
        public string ScriptEditors;
        public int AccountLevel;
        /// <summary>The `[Modules] InventoryAccessModule` name the rig was built with.</summary>
        public string InventoryModule = "BasicInventoryAccessModule";
        /// <summary>The rig's `[Startup] ScriptEngineChoice`, whose code default is true.</summary>
        public bool ScriptEngineChoice = true;
        int Serial = 1;
        readonly List<string> Alerts = new();
        readonly List<(string Message, bool Modal)> AgentAlerts = new();

        public static SaveRig Open(
            bool seated, bool bypass, long itemBase, string scriptEditors = null, int accountLevel = 0,
            string inventoryModule = "BasicInventoryAccessModule", bool engineChoice = true)
        {
            var config = new IniConfigSource();
            IConfig startup = config.AddConfig("Startup");
            startup.Set("serverside_object_permissions", bypass ? "false" : "true");
            // `[Startup] ScriptEngineChoice` (Scene.cs 1079, field default true at
            // 433) is the switch `SaveTargetHere` (Scene.Inventory.cs 314-315) and
            // `ScriptEngineCodeFor` (295-296) close on a save, and the shipped
            // region sets it true (RegionServerDefaults.ini 336), so only the
            // region that keeps no choices is worth a key of its own.
            if (!engineChoice)
                startup.Set("ScriptEngineChoice", "false");
            // `BasicInventoryAccessModule.Initialise` (76-91) and
            // `HGInventoryAccessModule.Initialise` (81-118) each turn their module
            // on only when the [Modules] section names it, and `AddRegion` returns
            // before `RegisterModuleInterface<IInventoryAccessModule>` while it is
            // off, so without this the agent arm of `Scene.CapsUpdateItemAsset`
            // finds no module and every save answers the transport's failure
            // untouched. The Hypergrid name is what the pin's own shipped
            // configurations carry (GridHypergrid.ini 28,
            // StandaloneHypergrid.ini 26); that module derives from the basic one
            // (43) and runs its save through it (291).
            config.AddConfig("Modules")
                .Set("InventoryAccessModule", inventoryModule);
            // Both keys are read through `Util.GetConfigVarFromSections` over the
            // sections 155 names, `[Startup]` and `[Permissions]`, and
            // `[Permissions]` is the one the shipped ini documents, so one section
            // is added once and carries both.
            if (scriptEditors is not null || accountLevel >= 200)
            {
                IConfig permissions = config.AddConfig("Permissions");
                if (scriptEditors is not null)
                    permissions.Set("allowed_script_editors", scriptEditors);
                // `IsGridAdministrator` (648-652) reads the presence's level only
                // while `allow_grid_gods` is on (157), and `IsAdministrator`
                // (617-631) is the read `CanEditScript` (1426) and `CanViewScript`
                // (2089) make.
                if (accountLevel >= 200)
                    permissions.Set("allow_grid_gods", "true");
            }
            Scene scene = new SceneHelpers().SetupScene("save-asset", SaveRegion, 1000, 1000, config);
            SceneHelpers.SetupSceneModules(
                new[] { scene }, config,
                new OpenSim.Region.CoreModules.World.Permissions.DefaultPermissionsModule(),
                OpenInventoryModule(inventoryModule));
            // `UserAccountHelpers.CreateUserWithInventory`'s own account, the
            // chain 123-137 reaches into 150-155, with the level a rig names: the
            // store keeps it (`UserAccountService.cs` 332-348) and `ScenePresence`
            // reads it back into the `GodController` (1209-1212) when the presence
            // is added below.
            UserAccount account = new UserAccount(Agent)
            {
                FirstName = "Bill", LastName = "Bailey", UserLevel = accountLevel
            };
            UserAccountHelpers.CreateUserWithInventory(scene, account, "troll");
            var server = new OracleServer();
            var caps = new OpenSim.Framework.Capabilities.Caps(
                server, "127.0.0.1", 9000, "/CAPS/oracle/", Agent, "Oracle");
            var rig = new SaveRig
            {
                Scene = scene,
                Server = server,
                Caps = caps,
                Seated = seated,
                Bypass = bypass,
                Base = itemBase,
                ScriptEditors = scriptEditors,
                AccountLevel = accountLevel,
                InventoryModule = inventoryModule,
                ScriptEngineChoice = engineChoice
            };
            rig.Bunch = new OpenSim.Region.ClientStack.LindenCaps.BunchOfCaps(
                scene, Agent, caps, new OpenSim.Region.ClientStack.LindenCaps.BunchOfCapsConfigOptions());
            if (seated)
            {
                var client = (TestClient)SceneHelpers.AddScenePresence(scene, Agent).ControllingClient;
                client.OnReceivedAlertMessage += message => rig.Alerts.Add(message);
                client.OnReceivedAgentAlertMessage +=
                    (message, modal) => rig.AgentAlerts.Add((message, modal));
            }
            return rig;
        }

        /// <summary>
        /// The module a rig's `[Modules]` key names. The key and the instance have
        /// to agree, or `Initialise` (76-91, 81-118) leaves the module off and
        /// `AddRegion` registers no `IInventoryAccessModule`.
        /// </summary>
        public static object OpenInventoryModule(string name) => name switch
        {
            "BasicInventoryAccessModule" =>
                new OpenSim.Region.CoreModules.Framework.InventoryAccess.BasicInventoryAccessModule(),
            "HGInventoryAccessModule" =>
                new OpenSim.Region.CoreModules.Framework.InventoryAccess.HGInventoryAccessModule(),
            _ => throw new InvalidOperationException("no inventory module named " + name),
        };

        /// <summary>
        /// Stores the item this case saves and returns the id the offer must
        /// name. Each case gets an item of its own, because
        /// <c>XInventoryService.UpdateItem</c> (657-710) restores
        /// <c>InvType</c>, <c>AssetType</c>, <c>Folder</c>,
        /// <c>CreatorIdentification</c> and <c>Owner</c> from what is already
        /// stored under the "do not allow invariants to change" comment, so one
        /// item cannot be re-typed between cases. The two cases that name no
        /// item, or one the inventory does not have, store nothing.
        /// </summary>
        public UUID Seed(SaveSettings s)
        {
            if (s.ItemId == UUID.Zero || s.ItemId == MissingItem)
            {
                Item = null;
                return s.ItemId;
            }
            if (Folder == UUID.Zero)
            {
                // The one item `UserInventoryHelpers` can build, asked for only
                // to learn the folder a real item of this agent goes in.
                Folder = UserInventoryHelpers.CreateInventoryItem(
                    Scene, "the notecard", SavedItem, UUID.Random(), Agent, InventoryType.Notecard).Folder;
            }
            s.ItemId = ItemIdAt(Serial++);
            AssetBase asset = new(UUID.Random(), "the notecard", (sbyte)s.Asset, Agent.ToString())
            {
                Data = Encoding.UTF8.GetBytes("what it says")
            };
            Scene.AssetService.Store(asset);
            Item = new InventoryItemBase
            {
                ID = s.ItemId,
                Name = "the notecard",
                Description = "what it says",
                AssetID = asset.FullID,
                Owner = s.Owner,
                AssetType = (int)asset.Type,
                InvType = (int)s.InvType,
                CurrentPermissions = s.Permissions,
                BasePermissions = (uint)OpenMetaverse.PermissionMask.All,
                Folder = Folder
            };
            // Without the event: a seeding upload must not be heard as a save.
            Scene.AddInventoryItem(Item, false);
            OldAssetId = Item.AssetID;
            return s.ItemId;
        }

        /// <summary>
        /// A fixed id per case, so the recorded document is the same on every
        /// run and no two cases share an item. The base is the rig's, because
        /// the three rigs hold three inventories and the same id in two of them
        /// would read as one item.
        /// </summary>
        UUID ItemIdAt(int serial)
        {
            string text = string.Format("00000000-0000-0000-0000-{0:X12}", Base + serial);
            return UUID.TryParse(text, out UUID id)
                ? id
                : throw new InvalidOperationException(text);
        }

        /// <summary>
        /// What one item looks like to the record. The asset id is a label and
        /// never the id itself: both are random per run, and a random id in the
        /// document would make `verify` fail on the next run.
        /// </summary>
        public JsonObject Describe(InventoryItemBase item) => new()
        {
            ["id"] = item.ID.ToString(),
            ["name"] = item.Name,
            ["description"] = item.Description,
            ["inv_type"] = item.InvType,
            ["asset_type"] = item.AssetType,
            ["owner"] = item.Owner.ToString(),
            ["permissions"] = item.CurrentPermissions,
            ["asset_id"] = item.AssetID == UUID.Zero || item.AssetID == OldAssetId
                ? OldAsset
                : NewAsset,
            ["flags"] = item.Flags
        };

        /// The two alerts the viewer hears: `SendAlertMessage` for a save that
        /// went through and `SendAgentAlertMessage` for one a permission
        /// refused. Ferroan sends neither; `docs/found/Q857.md` records why.
        public JsonObject AlertFacts()
        {
            var alerts = new JsonArray();
            foreach (string message in Alerts)
                alerts.Add(message);
            var agent = new JsonArray();
            foreach ((string message, bool modal) in AgentAlerts)
                agent.Add(new JsonObject { ["message"] = message, ["modal"] = modal });
            Alerts.Clear();
            AgentAlerts.Clear();
            return new JsonObject { ["alerts"] = alerts, ["agent_alerts"] = agent };
        }

        /// The asset `CreateAsset` and `Store` left behind (412-414).
        public static JsonObject Stored(Scene scene, UUID id)
        {
            AssetBase asset = scene.AssetService.Get(id.ToString());
            if (asset is null)
                return null;
            return new JsonObject
            {
                ["id"] = NewAsset,
                ["name"] = asset.Name,
                ["description"] = asset.Description,
                ["type"] = (int)asset.Type,
                ["temporary"] = asset.Temporary,
                ["local"] = asset.Local,
                ["flags"] = (int)asset.Flags,
                ["creator"] = asset.CreatorID,
                ["data_len"] = asset.Data?.Length ?? 0,
                ["data_sha256"] = asset.Data is null
                    ? null
                    : Convert.ToHexString(SHA256.HashData(asset.Data)).ToLowerInvariant()
            };
        }
    }
}