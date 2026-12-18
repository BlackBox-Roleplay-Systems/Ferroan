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
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Scripting.DynamicTexture;
using OpenSim.Region.CoreModules.Scripting.VectorRender;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.DynamicTextureOracle;

/// <summary>
/// What the pinned <c>DynamicTextureModule</c> answers a dynamic texture
/// request with, recorded for <c>crates/ferroan-scene</c> (Q604, P5.60).
///
/// <para>
/// The recording is the pin's own code at the revision in
/// <c>docs/REFERENCES.md</c>: <c>AddDynamicTextureData</c> (224-307) and
/// <c>AddDynamicTextureURL</c> (178-208) through their public entry points,
/// the <c>DynamicTextureUpdater.DataReceived</c> arm at 468-549 reached
/// directly for the empty-data case the vector render cannot produce on this
/// host, and <c>LLClientView.CreatePartImprovedTerseBlock</c> (7169-7226,
/// the static twin of the writer <c>SendEntityUpdate</c> calls at 5635)
/// reached by reflection for the wire block the improved-terse update
/// carries. The scene is <c>SceneHelpers.SetupScene</c> over the pin's own
/// test harness, the modules are wired the way the module loader wires them
/// (<c>Initialise</c>, <c>AddRegion</c>, <c>RegionLoaded</c>), and the asset
/// cache the pin's <c>DataReceived</c> asks the scene for
/// (471-473) is a recording <c>IAssetCache</c> this program registers on the
/// scene, so every asset field and every <c>Expire</c> call is captured.
/// </para>
///
/// <para>
/// <strong>What is masked, and why.</strong> Two values of a recording are
/// random per run: the asset's id (<c>UUID.Random()</c>, 525) and the name
/// suffix (<c>Util.RandomClass.Next(1, 10000)</c>, 525). The id is replaced
/// by the fixed token named under <c>mask</c> everywhere it appears — the
/// asset's own id, the stored texture entry and the wire block's texture
/// section — and the name is replaced by the constant
/// <c>DynamicImage{SUFFIX}</c>; the C# asserts the observed suffix is inside
/// the pin's range before it does, so a pin that left the range fails the
/// run instead of recording. The id's shape (version, variant) is recorded
/// per case, and the name's range is recorded once. Everything else — the
/// description, the type, the flags, the temporary bit, the creator, the
/// codestream's length and digest, the stored entry, the wire block, the
/// chat — is deterministic for a given request and is recorded raw, so
/// <c>verify</c> compares the whole file byte for byte.
/// </para>
///
/// <para>
/// The codestream's bytes are not compared across the two implementations:
/// section 5 item 1 of <c>plans/PHASE5-REGION-FEATURES.md</c> settles that
/// the compressed bytes need not match (the two assets are compared decoded,
/// at a mean absolute error of at most 3 per channel, which
/// <c>crates/ferroan-modules</c>'s own codestream test already gates against
/// the committed pin codestream). What the recording carries of the data is
/// its length, its SHA-256 and its first four bytes — the raw codestream's
/// start-of-codestream and start-of-header markers, which every conforming
/// encoder writes.
/// </para>
///
/// <para>
/// The revision is bound to the sources instead of passed through:
/// <see cref="ReferenceMismatch"/> requires the <c>--revision</c> argument,
/// the pin <c>docs/REFERENCES.md</c> records and the <c>HEAD</c> of the
/// checkout <c>FerroanRef</c> names — the root baked into this assembly at
/// build time — to be one and the same revision, and the root to be
/// absolute. The culture is forced to the invariant one at the top of
/// <see cref="Main"/>, as in tools/vector-render-oracle, so the recording is
/// the same on every host.
/// </para>
/// </summary>
static class Program
{
    const string Fixture = "record.json";

    /// <summary>The font family both sides name (the manager's answer of 10 December 2026).</summary>
    const string FontFamily = "DejaVu Sans";

    /// <summary>The recorded part's name, as the chat names it (481).</summary>
    const string PartName = "DynamicFace";

    // The fixed ids of the recording. The version nibble and the variant
    // nibbles follow the RFC 4122 shape the random ids carry, so nothing in
    // a recording reads as a shape fact about a fixed id.
    static readonly UUID RegionId = UUID.Parse("4d4d4d4d-4e4e-4f4f-8b8b-9c9c9c9c9c9c");
    static readonly UUID Owner = UUID.Parse("11111111-2222-4333-8444-555555555555");
    static readonly UUID PartUuid = UUID.Parse("66666666-7777-4888-9999-aaaaaaaaaaaa");
    /// <summary>The stored entry's default texture id before any case runs.</summary>
    static readonly UUID OldDefault = UUID.Parse("0c0c0c0c-0d0d-4e0e-8f0f-101010101010");
    /// <summary>Face 0's own texture id: different from the default, so the face carries the bit.</summary>
    static readonly UUID Face0Id = UUID.Parse("23232323-3434-4545-a6a7-a8a9aaaaaaa1");
    /// <summary>The token every random dynamic texture id becomes in the recording.</summary>
    static readonly UUID MaskToken = UUID.Parse("00000000-0000-4000-8000-000000000001");
    /// <summary>
    /// The token the part's local id becomes in the recording. The pin
    /// assigns it afresh on every run — two runs of this oracle measured
    /// two different ids — so it cannot be recorded as a fact; the block's
    /// first four bytes are the id (LLClientView.cs 7169-7226), and
    /// <see cref="Wire"/> guards the substitution at that offset.
    /// </summary>
    const uint LocalIdToken = 1;

    /// <summary>The group's position; the chat names the root's absolute position (481).</summary>
    static readonly Vector3 PrimAt = new(10.0f, 20.0f, 30.0f);

    static int Main(string[] args)
    {
        // The recording is defined at the invariant culture, as
        // tools/vector-render-oracle forces: the description format and the
        // name are ASCII, and the forcing keeps a host locale out of the
        // fixture.
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: DynamicTextureOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("dynamic-texture: " + mismatch);
            return 2;
        }

        // SceneHelpers loads the simulator service assemblies relative to the
        // working directory (as tools/script-oracle notes).
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        string path = Path.GetFullPath(Path.Combine(args[1], Fixture));
        Dictionary<string, object> fixture;
        try
        {
            fixture = Build(args[3]);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("dynamic-texture: " + error);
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
                Console.Error.WriteLine($"dynamic-texture: missing fixture {path}");
                return 1;
            }
            if (File.ReadAllText(path).ReplaceLineEndings("\n") != json)
            {
                Console.Error.WriteLine("dynamic-texture: fixture differs from the pinned observation");
                return 1;
            }
        }

        Console.WriteLine(
            $"dynamic-texture: {((List<object>)fixture["cases"]).Count} cases {args[0]} passed");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is.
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
        if (head == null)
        {
            return $"could not read the revision of {checkout}";
        }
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

    /// <summary>One request the recording runs, in the terms the module's parameters are in.</summary>
    sealed record Request(
        string Name,
        string ContentType,
        string Body,
        string Data,
        string Url,
        string Extra,
        bool Blend,
        int Alpha,
        int Disp,
        int Face);

    static Dictionary<string, object> Build(string revision)
    {
        // The shipped region's config: [Textures] with reuse off
        // (RegionServerDefaults.ini 1171-1190) and the [VectorRender] font
        // the manager's instruction names, as tools/vector-render-oracle sets
        // it through the config key.
        var config = new IniConfigSource();
        config.AddConfig("Textures");
        config.Configs["Textures"].Set("ReuseDynamicTextures", "false");
        config.AddConfig("VectorRender");
        config.Configs["VectorRender"].Set("font_name", FontFamily);

        var helpers = new SceneHelpers();
        var scene = helpers.SetupScene("Dynamic texture region", RegionId, 256, 256, config);

        // The module wiring the region's loader runs: the manager first, so
        // the vector plugin's RegionLoaded finds the manager to register
        // with (VectorRenderModule.cs 258-267), and the recording cache the
        // manager's DataReceived asks the scene for (471-473).
        var manager = new DynamicTextureModule();
        manager.Initialise(config);
        manager.AddRegion(scene);
        manager.RegionLoaded(scene);

        var vector = new VectorRenderModule();
        vector.Initialise(config);
        vector.AddRegion(scene);
        vector.RegionLoaded(scene);

        var cache = new RecordingAssetCache();
        scene.RegisterModuleInterface<IAssetCache>(cache);

        var chats = new List<OSChatMessage>();
        scene.EventManager.OnChatFromWorld += (_, chat) => chats.Add(chat);

        var part = new SceneObjectPart(Owner, FreshShape(), Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PartName,
            UUID = PartUuid,
        };
        var group = new SceneObjectGroup(part);
        scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        var requests = new List<Request>
        {
            new("vector_data_all_sides", "vector", "data", "", null, "", false, 255, 3, -1),
            new("vector_data_single_face", "vector", "data", "", null, "", false, 255, 3, 0),
            new("vector_data_face_without_bit", "vector", "data", "", null, "", false, 255, 3, 5),
            new("vector_data_no_face", "vector", "data", "", null, "", false, 255, 3, -9999),
            new("vector_data_temp_off", "vector", "data", "", null, "", false, 255, 0, -1),
            new("vector_data_expire_only", "vector", "data", "", null, "", false, 255, 1, -1),
            new("unknown_content_type", "image", "data", "", null, "", false, 255, 3, -1),
            new("url_request", "vector", "url", null, "http://127.0.0.1:9/x.png", "", false, 255, 3, -1),
            new("url_unknown_content_type", "image", "url", null, "http://127.0.0.1:9/x.png", "", false, 255, 3, -1),
            new("altdatadelim_throws", "vector", "data", "", null, "altdatadelim:", false, 255, 3, -1),
        };

        var cases = new List<object>();
        foreach (var request in requests)
        {
            cases.Add(RunCase(manager, scene, part, cache, chats, request));
        }

        // The empty-data arm (477-484), reached the way the pin reaches it:
        // the vector render cannot produce empty data on this host — the
        // encode only fails on an allocation the clamped sizes never ask
        // for — so the arm is recorded through the module's own public
        // DataReceived over a hand-built updater, exactly the call
        // ReturnData makes at 123.
        part.Shape = FreshShape();
        cache.Clear();
        var chatsBefore = chats.Count;
        var crcBefore = part.PseudoCRC;
        var updater = new DynamicTextureModule.DynamicTextureUpdater
        {
            PrimID = PartUuid,
            ContentType = "vector",
            Url = "Local image",
            UpdaterID = UUID.Random(),
            Params = "",
            BlendWithOldTexture = false,
            FrontAlpha = 255,
            Face = -1,
            Disp = 3,
        };
        UUID returned = updater.DataReceived(new byte[0], scene);
        var direct = new Request("chat_empty_data", "vector", "direct", "(empty)", null, "", false, 255, 3, -1);
        var chatCase = Record(scene, part, cache, chats, chatsBefore, crcBefore, direct, returned, null);
        cases.Add(chatCase);

        var fontField = typeof(VectorRenderModule).GetField("m_fontName", BindingFlags.NonPublic | BindingFlags.Instance);
        var initial = FreshShape();
        return new Dictionary<string, object>
        {
            ["pin"] = revision,
            ["sources"] = new List<string>
            {
                "Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs",
                "Source/OpenSim.Region.CoreModules/Scripting/VectorRender/VectorRenderModule.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs",
                "Source/OpenSim.Region.Framework/Scenes/PrimitiveBaseShape.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
            },
            ["culture"] = "invariant",
            ["font"] = new Dictionary<string, object>
            {
                ["family"] = FontFamily,
                ["module_family"] = fontField?.GetValue(vector) as string ?? throw new InvalidOperationException("VectorRenderModule carries no m_fontName field"),
            },
            ["scene"] = new Dictionary<string, object>
            {
                ["region_id"] = RegionId.ToString(),
                ["owner"] = Owner.ToString(),
                ["part_uuid"] = PartUuid.ToString(),
                ["part_name"] = PartName,
                ["part_local_id"] = LocalIdToken,
                ["position"] = new List<object> { PrimAt.X, PrimAt.Y, PrimAt.Z },
                ["clients"] = scene.GetNumberOfClients(),
                ["initial_entry_hex"] = Hex(initial.TextureEntry),
                ["initial_default_id"] = OldDefault.ToString(),
                ["initial_faces"] = new List<object>
                {
                    new Dictionary<string, object> { ["index"] = 0, ["id"] = Face0Id.ToString() },
                    new Dictionary<string, object> { ["index"] = 1, ["id"] = OldDefault.ToString() },
                },
            },
            ["mask"] = new Dictionary<string, object>
            {
                ["token"] = MaskToken.ToString(),
                ["note"] = "the token replaces the random dynamic texture id (UUID.Random(), 525) everywhere it appears; the name carries the constant suffix token DynamicImage{SUFFIX}, the C# asserting the observed suffix is inside the pin's Next(1, 10000) range; the part's local id, which the pin assigns afresh on every run, becomes the number 1 in scene.part_local_id, wire.local_id and the wire block's first four bytes",
            },
            ["cases"] = cases,
        };
    }

    /// <summary>One request run against the fresh scene: reset, call, record.</summary>
    static Dictionary<string, object> RunCase(
        DynamicTextureModule manager,
        Scene scene,
        SceneObjectPart part,
        RecordingAssetCache cache,
        List<OSChatMessage> chats,
        Request request)
    {
        part.Shape = FreshShape();
        cache.Clear();
        var chatsBefore = chats.Count;
        var crcBefore = part.PseudoCRC;
        UUID returned;
        string refused = null;
        try
        {
            returned = Call(manager, scene, request);
        }
        catch (Exception error)
        {
            // The altdatadelim arm: the pin's walk throws
            // IndexOutOfRangeException (VectorRenderModule.cs 394-400) and
            // it leaves AddDynamicTextureData through the caller.
            refused = error.GetType().Name;
            returned = UUID.Zero;
        }
        var record = Record(scene, part, cache, chats, chatsBefore, crcBefore, request, returned, refused);
        if (request.Name == "vector_data_all_sides")
        {
            // The wire block the improved-terse update carries: the writer
            // SendEntityUpdate calls at 5635, read through its static twin.
            record["wire"] = Wire(part, returned);
        }
        return record;
    }

    static UUID Call(DynamicTextureModule manager, Scene scene, Request request)
    {
        return request.Body switch
        {
            "data" => manager.AddDynamicTextureData(
                scene.RegionInfo.RegionID, PartUuid, request.ContentType, request.Data,
                request.Extra, request.Blend, request.Disp, (byte)request.Alpha, request.Face),
            "url" => manager.AddDynamicTextureURL(
                scene.RegionInfo.RegionID, PartUuid, request.ContentType, request.Url,
                request.Extra, request.Blend, request.Disp, (byte)request.Alpha, request.Face),
            _ => throw new InvalidOperationException("the request body is neither data nor url: " + request.Body),
        };
    }

    /// <summary>The recording of one run: the answer, the asset, the part, the cache and the chat.</summary>
    static Dictionary<string, object> Record(
        Scene scene,
        SceneObjectPart part,
        RecordingAssetCache cache,
        List<OSChatMessage> chats,
        int chatsBefore,
        int crcBefore,
        Request request,
        UUID returned,
        string refused)
    {
        var record = new Dictionary<string, object>
        {
            ["name"] = request.Name,
            ["request"] = new Dictionary<string, object>
            {
                ["content_type"] = request.ContentType,
                ["body"] = request.Body,
                ["data"] = request.Data,
                ["url"] = request.Url,
                ["extra"] = request.Extra,
                ["blend"] = request.Blend,
                ["alpha"] = request.Alpha,
                ["disp"] = request.Disp,
                ["face"] = request.Face,
            },
        };

        var answer = new Dictionary<string, object>
        {
            ["kind"] = refused != null ? "refused" : returned == UUID.Zero ? "zero" : "id",
        };
        if (refused != null)
        {
            answer["exception"] = refused;
        }
        else if (returned != UUID.Zero)
        {
            answer["returned_id_shape"] = IdShape(returned);
        }
        record["answer"] = answer;

        if (cache.Cached.Count > 0)
        {
            var asset = cache.Cached[cache.Cached.Count - 1];
            record["asset"] = new Dictionary<string, object>
            {
                ["cached"] = true,
                ["id_shape"] = IdShape(asset.FullID),
                ["name"] = NormalizedName(asset.Name),
                ["description"] = asset.Description,
                ["type"] = asset.Type,
                ["local"] = asset.Local,
                ["temporary"] = asset.Temporary,
                ["creator"] = asset.CreatorID,
                ["flags"] = asset.Flags,
                ["data_bytes"] = asset.Data?.Length ?? 0,
                ["data_sha256"] = asset.Data == null ? null : Sha256Hex(asset.Data),
                // The raw codestream's start-of-codestream and
                // start-of-header markers (FF 4F, FF 51): the shape fact the
                // two implementations share; the bytes themselves are
                // encoder-dependent (section 5 item 1 of the phase 5 plan).
                ["data_head_hex"] = asset.Data == null || asset.Data.Length < 4
                    ? ""
                    : Hex(asset.Data[..4]),
            };
        }
        else
        {
            record["asset"] = new Dictionary<string, object> { ["cached"] = false };
        }

        var entry = part.Shape.Textures;
        var faces = new List<object>();
        for (int index = 0; index < 45; index++)
        {
            var face = entry.FaceTextures[index];
            if (face == null)
            {
                continue;
            }
            faces.Add(new Dictionary<string, object>
            {
                ["index"] = index,
                ["id"] = MaskedId(face.TextureID, returned),
            });
        }
        record["part"] = new Dictionary<string, object>
        {
            ["entry_hex"] = MaskedHex(part.Shape.TextureEntry, returned),
            ["default_id"] = MaskedId(entry.DefaultTexture.TextureID, returned),
            ["faces"] = faces,
            ["pseudo_crc_delta"] = part.PseudoCRC - crcBefore,
            ["group_changed_after"] = part.ParentGroup.HasGroupChanged,
            ["update_flag_after"] = (int)part.UpdateFlag,
            ["clients"] = scene.GetNumberOfClients(),
        };

        record["cache"] = new Dictionary<string, object>
        {
            ["count"] = cache.Cached.Count,
            ["expired"] = new List<string>(cache.Expired),
        };

        var newChats = chats.GetRange(chatsBefore, chats.Count - chatsBefore);
        if (newChats.Count > 1)
        {
            throw new InvalidOperationException(request.Name + ": the run wrote " + newChats.Count + " chats, the pin writes one at most");
        }
        record["chat"] = newChats.Count == 0 ? null : OneChat(newChats[0]);

        return record;
    }

    /// <summary>
    /// The improved-terse block <c>CreatePartImprovedTerseBlock</c> writes
    /// for the part with its texture entry (LLClientView.cs 7169-7226, the
    /// static twin of the writer <c>SendEntityUpdate</c> calls at 5635),
    /// split the way the port rebuilds it: the size byte, the 44-byte block
    /// behind it, and the texture section (the u16 total length, the u32
    /// length and the entry bytes).
    /// </summary>
    static Dictionary<string, object> Wire(SceneObjectPart part, UUID assetId)
    {
        var method = typeof(LLClientView).GetMethod(
            "CreatePartImprovedTerseBlock",
            BindingFlags.NonPublic | BindingFlags.Static,
            null,
            new[] { typeof(SceneObjectPart), typeof(byte[]), typeof(int).MakeByRefType(), typeof(bool) },
            null);
        if (method == null)
        {
            throw new InvalidOperationException(
                "LLClientView.CreatePartImprovedTerseBlock is no longer the static (part, buffer, ref pos, includeTexture) writer the recording reads");
        }
        var buffer = new byte[512];
        var arguments = new object[] { part, buffer, 0, true };
        method.Invoke(null, arguments);
        int written = (int)arguments[2];
        // 1 + 44 + 2 + 4 + len, the comment at 7226's end: "total size 47 +
        // (texture size + 4)". The guard exists so a pin that changed the
        // writer fails here instead of recording a block the port cannot
        // reproduce.
        int len = part.Shape.TextureEntry.Length & 0x7fff;
        if (written != 51 + len)
        {
            throw new InvalidOperationException(
                "the improved-terse block is " + written + " bytes, not the pin's 51 + " + len);
        }
        // The local id the pin assigned this run, read little-endian off the
        // block's first four bytes, and the token in its place: the id is a
        // per-run fact (see LocalIdToken), the offset a layout fact the
        // guard pins down.
        uint observed = buffer[1] | (uint)buffer[2] << 8 | (uint)buffer[3] << 16 | (uint)buffer[4] << 24;
        if (observed != part.LocalId)
        {
            throw new InvalidOperationException(
                "the improved-terse block does not open with the part's local id");
        }
        byte[] block = new byte[44];
        Array.Copy(buffer, 1, block, 0, 44);
        block[0] = (byte)LocalIdToken;
        block[1] = (byte)(LocalIdToken >> 8);
        block[2] = (byte)(LocalIdToken >> 16);
        block[3] = (byte)(LocalIdToken >> 24);
        return new Dictionary<string, object>
        {
            ["size_byte"] = buffer[0],
            ["block_hex"] = Hex(block),
            ["texture_section_hex"] = MaskedHex(buffer[45..written], assetId),
            ["local_id"] = LocalIdToken,
        };
    }

    // ------------------------------------------------------------------ helpers

    /// <summary>
    /// A fresh shape over the recording's initial entry: the default face at
    /// <see cref="OldDefault"/>, face 0 at its own id (the bit set), face 1
    /// at the default's id (the face exists, the bit is not set).
    /// </summary>
    static PrimitiveBaseShape FreshShape()
    {
        var shape = PrimitiveBaseShape.Default;
        var entry = new Primitive.TextureEntry(OldDefault);
        entry.CreateFace(0).TextureID = Face0Id;
        entry.CreateFace(1).TextureID = OldDefault;
        shape.Textures = entry;
        return shape;
    }

    static Dictionary<string, object> IdShape(UUID id)
    {
        var guid = Guid.Parse(id.ToString());
        byte[] bytes = guid.ToByteArray();
        return new Dictionary<string, object>
        {
            ["version"] = guid.Version,
            ["variant_rfc4122"] = (bytes[8] & 0xC0) == 0x80,
        };
    }

    static Dictionary<string, object> OneChat(OSChatMessage chat) => new()
    {
        ["text"] = chat.Message,
        ["channel"] = chat.Channel,
        ["type"] = chat.Type.ToString(),
        ["position"] = new List<object> { chat.Position.X, chat.Position.Y, chat.Position.Z },
        ["name"] = chat.From,
        ["source"] = chat.SenderUUID.ToString(),
    };

    /// <summary>
    /// The asset name with its random suffix replaced by the constant token,
    /// after the observed suffix is proven inside the pin's
    /// <c>Next(1, 10000)</c> range (525).
    /// </summary>
    static string NormalizedName(string name)
    {
        const string prefix = "DynamicImage";
        if (!name.StartsWith(prefix, StringComparison.Ordinal))
        {
            throw new InvalidOperationException("the asset name is " + name + ", not DynamicImage + the random suffix");
        }
        string suffix = name[prefix.Length..];
        if (!int.TryParse(suffix, out int value) || value < 1 || value > 9999)
        {
            throw new InvalidOperationException("the name suffix " + suffix + " is outside the pin's Next(1, 10000)");
        }
        return prefix + "{SUFFIX}";
    }

    static string MaskedId(UUID id, UUID maskFrom)
    {
        return maskFrom != UUID.Zero && id == maskFrom ? MaskToken.ToString() : id.ToString();
    }

    /// <summary>
    /// The hex of <paramref name="bytes"/> with every occurrence of
    /// <paramref name="maskFrom"/>'s raw bytes replaced by the token's.
    ///
    /// There is no containment guard, and that is measured rather than
    /// assumed. Requiring the id's hex to be present aborts the run: a
    /// <c>verify</c> leg died in this function with
    /// <c>InvalidOperationException: the id de8e3994-bcf4-4c38-8b53-a53a106baf87
    /// is not in the recorded bytes in any byte order</c>, after a C# build
    /// that succeeded with 0 warnings and 0 errors, so it was the guard and not
    /// the environment. <c>RunCase</c> hands in the id <c>Call</c> returned, and
    /// in the committed <c>record.json</c> the entry's bytes carry the sentinel
    /// <c>00000000-0000-4000-8000-000000000001</c> in 5 of the 11 cases and the
    /// terse packet's texture section in 1 of the 11, so in the rest the module
    /// never writes that id into the bytes at all and <c>Replace</c> has nothing
    /// to replace. That is the correct outcome, not a hole: those bytes then
    /// hold the initial default and the two face ids, they are deterministic
    /// across runs, and there is no per-run random id for <c>verify</c>'s
    /// byte-for-byte comparison to disagree about.
    ///
    /// The comparison this replaces - the input's containment of the id read
    /// against the output's containment of the token - could not fire on the
    /// case its comment named. <c>Replace</c> puts the token in the output
    /// exactly when it replaced something, so the two readments differ only
    /// when the token was already in the bytes: an inverse false positive that
    /// stays silent when the id's byte order does not land and nothing is
    /// replaced at all. Removing it costs nothing, because the replacement is
    /// the mask and nothing was ever checking it.
    /// </summary>
    static string MaskedHex(byte[] bytes, UUID maskFrom)
    {
        string hex = Hex(bytes);
        if (maskFrom == UUID.Zero)
        {
            return hex;
        }
        return hex.Replace(Hex(maskFrom.GetBytes()), Hex(MaskToken.GetBytes()));
    }

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    static string Sha256Hex(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();

    /// <summary>
    /// The recording <c>IAssetCache</c>: every <c>Cache</c>, <c>Expire</c>
    /// and <c>CacheNegative</c> call the pin's module makes is captured, and
    /// <c>Get</c> answers from the captured assets, as the pin's cache
    /// answers from its file cache.
    /// </summary>
    sealed class RecordingAssetCache : IAssetCache
    {
        public readonly List<AssetBase> Cached = new();
        public readonly List<string> Expired = new();
        public readonly List<string> Negatives = new();

        public void Cache(AssetBase asset, bool replace = false) => Cached.Add(asset);

        public void CacheNegative(string id) => Negatives.Add(id);

        public bool Get(string id, out AssetBase asset)
        {
            asset = Find(id);
            return asset != null;
        }

        public AssetBase GetCached(string id) => Find(id);

        public bool GetFromMemory(string id, out AssetBase asset) => Get(id, out asset);

        public bool Check(string id) => Find(id) != null;

        public void Expire(string id) => Expired.Add(id);

        public void Clear()
        {
            Cached.Clear();
            Expired.Clear();
            Negatives.Clear();
        }

        AssetBase Find(string id)
        {
            foreach (AssetBase asset in Cached)
            {
                if (asset.FullID.ToString() == id)
                {
                    return asset;
                }
            }
            return null;
        }
    }
}