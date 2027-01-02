// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q736 (P5.18q): Xfer upload observations from the pinned
// EstateTerrainXferHandler, run on the pin's own client stack. The row names
// the C# sites; every observation here runs the pin's own code.
//
// The world is the viewer-bakes pattern: SceneHelpers' scene, a
// TestLLUDPServer that is never started, a real LLUDPClient and a real
// LLClientView. The handler is the pin's own EstateTerrainXferHandler,
// subscribed to that view's OnXferReceive exactly where
// EstateManagementModule.HandleUploadTerrain subscribes it (1845), and its
// OnAbortXfer subscription mirrors AbortTerrainXferHandler's id guard
// (1721-1730) without the alert at 1728, which is P5.18g's. RequestStartXfer,
// XferReceive, SendXferRequest, SendConfirmXfer and SendAbortXferPacket are
// all the pin's.
//
// SendXferRequest and SendConfirmXfer end at LLClientView.OutPacket (6056,
// 6065), which ends at the server's virtual SendPacket (12970) — the one
// TestLLUDPServer overrides to record the packet and return
// (Mock/TestLLUDPServer.cs 62-67) — so neither reaches an outbox and the
// recording would hold no ask and no confirm at all. The tool therefore runs
// each packet the test recorded through the pin's own SendPacketData
// (LLUDPServer.cs 763-835), the very next thing the base does with the bytes
// (705-706), and then dequeues LLUDPClient's per-category outboxes by
// reflection, as tools/xfer-oracle does for the download half.
// SendAbortXferPacket (3058) goes by the non-virtual three-argument
// SendUDPPacket (912-922), which the test override (75-80) does call through,
// and lands without that step.
//
// The viewer's two messages enter through the pin's own handlers.
// HandleSendXferPacket (10354-10358) and HandleAbortXfer (10366-10370) are
// both queued on the client's JobEngine (the dispatch rows 8591-8592 carry
// `true`), which drops every job before Start(), so the tool invokes those two
// private static handler bodies by reflection: the handler code, the packet
// casts and the event wiring are the pin's, and only the queueing layer, which
// carries nothing the handler can observe, is bypassed.
//
// The same run writes the asset half, fixtures/xfer-upload/asset-upload.json:
// the pinned AssetTransactionModule's own answers for a viewer saving an edited
// shirt, skin or body shape by AssetUploadRequest (Low 333), SendXferPacket
// (High 18) and UpdateInventoryItem. SceneHelpers.SetupScene does not add that
// module (SceneHelpers.cs 138-211 adds the gods module, the physics scene and
// the asset, authentication, inventory, grid, user-account and presence
// services, then calls SetModuleInterfaces once at 201), so the asset world
// adds it in the region's own order and runs the interface pass a second time,
// because Scene.AgentTransactionsModule is a cached property (Scene.cs 778)
// filled at 1706 and read at Scene.Inventory.cs 1146.
//
// The terrain cases run before the asset cases and that order is load-bearing:
// Util.GetNextXferID (Util.cs 691-700) hands out one process-wide counter seeded
// at 5000 (159), so the nineteen terrain asks take 5000 through 5018 and the
// asset asks follow them. Running the asset cases first would move every xfer id
// in observations.json.
//
// generate writes fixtures/xfer-upload/observations.json and
// fixtures/xfer-upload/asset-upload.json; verify recomputes both and compares.

using System.Collections;
using System.Net;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Agent.AssetTransaction;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
// Both OpenMetaverse and OpenSim.Framework declare a PermissionMask and the
// file imports both namespaces, so the name is ambiguous until it is resolved.
// The pin resolves it to the framework one wherever the asset path uses it —
// `AssetXferUploader.cs` 33 and
// `Tests/OpenSim.Region.CoreModules.Tests/Asset/LibraryTextureInWearableTests.cs`
// 21 both carry this same alias — so the wearable's masks are taken from the
// same enum the pin's own `texturesfullPermMask` (572) is. The two enums agree
// on every unfolded member: Transfer 0x2000, Modify 0x4000, Copy 0x8000 and
// All 0x8e000 (Util.cs 54-92).
using PermissionMask = OpenSim.Framework.PermissionMask;

public static class Program
{
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000736");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-000000000737");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000738");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    // The asset half's fixed ids. The transaction id is the one the viewer names
    // in AssetUploadRequest and again in UpdateInventoryItem, and the derived
    // asset id is UUID.Combine of it with the client's secure session id
    // (LLClientView.cs 10340), so both halves have to be fixed for the recording
    // to name one asset id.
    static readonly UUID Transaction = UUID.Parse("00000000-0000-4000-8000-000000000739");
    static readonly UUID ItemId = UUID.Parse("00000000-0000-4000-8000-00000000073a");
    static readonly UUID FolderId = UUID.Parse("00000000-0000-4000-8000-00000000073b");
    /// What the pin derives for the two ids above: `UUID.Combine` is OpenMetaverse's
    /// and `HandleAssetUploadRequest` 10340 is the pin's call to it, so this is
    /// the helper's answer and not a reading of it. Every case carries the id the
    /// pin actually put on the wire and the two have to agree.
    static readonly UUID Derived = UUID.Combine(Transaction, Session);
    /// The asset the item points at before the upload, which nothing in the
    /// oracle's asset service holds, so `RequestUpdateInventoryItem`'s old-asset
    /// fetch (AgentAssetsTransactions.cs 200-202) finds nothing.
    static readonly UUID OldAsset = UUID.Parse("00000000-0000-4000-8000-00000000073c");
    /// A texture nobody holds and the pin's `defaultIDs` (AssetXferUploader.cs
    /// 40-54) does not name: the wearable's referenced asset is one the agent
    /// does not have.
    static readonly UUID StrangersTexture = UUID.Parse("11111111-2222-3333-4444-555555555555");
    /// `defaultIDs` 40-54's first entry, the pin's own "others == default blank".
    /// The passing side of the wearable case is taken from the pin's list rather
    /// than from a grid's library, so the case does not depend on library
    /// contents (AssetXferUploader.cs 595-599 accepts it without asking anyone).
    static readonly UUID DefaultTexture = UUID.Parse("5748decc-f629-461c-9a36-a35a221fe21f");

    /// A fixed inventory creation date. The viewer sends zero for a new item and
    /// Scene.Inventory.cs 1119-1122 then stamps `Util.UnixTimeSinceEpoch()`,
    /// which would make the recording differ on every run.
    const int CreationDate = 1_767_225_600;

    const uint LastPacket = 0x8000_0000;

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: XferUploadOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one. The
        // fixture path is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TextWriter report = Console.Out;
        try
        {
            Console.SetOut(TextWriter.Null);
            // Terrain first: the xfer ids the two documents record come off one
            // process-wide counter, and observations.json has to stay what it
            // was when it held only the terrain cases.
            JsonObject observations = Capture();
            JsonObject assetUpload = CaptureAsset();
            Console.SetOut(report);
            observations["revision"] = args[3];
            assetUpload["revision"] = args[3];
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "observations.json"), Render(observations), args[0]);
            Publish(Path.Combine(directory, "asset-upload.json"), Render(assetUpload), args[0]);
            Console.WriteLine("xfer-upload oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine("xfer-upload oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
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

    /// Both documents are written the same way and compared the same way, so the
    /// asset half cannot be indented or terminated differently from the terrain
    /// half's without `verify` saying so.
    static string Render(JsonObject document) =>
        document.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n";

    static JsonObject Capture()
    {
        var document = new JsonObject
        {
            ["tool"] = "tools/xfer-upload-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/World/Estate/EstateTerrainXferHandler.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/OutgoingPacket.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Source/OpenSim.Framework/IClientAPI.cs"),
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["region"] = Region.ToString(),
            // The byte pattern every case fills a file with, the same one
            // tools/xfer-oracle records: byte i of the file is i % modulus.
            ["pattern"] = "byte i of the file is (i % modulus) as a byte; the modulus names the pattern",
            // Util.GetNextXferID (Util.cs 691-700) hands out the value before
            // the increment of a process-wide static that Util.cs 159 seeds at
            // 5000, so the id each case's ask carries depends on how many
            // uploads ran before it in this process. The recording carries the
            // id the pin actually took and the replay uses it rather than
            // generating one.
            ["cases"] = new JsonArray(),
        };
        var cases = (JsonArray)document["cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            PacketsInOrder,
            RepeatPacketConfirmedNotAppended,
            PacketAheadWaitsSilently,
            DeclaredSizeOverMaxRefused,
            NegativeDeclaredSizeRefused,
            GrownPastMaxRefused,
            FirstPacketTooShortRefused,
            AbortEndsIt,
            ForeignXferIdDropped,
            EmptyFileOnePacket,
            SinglePacketWholeFile,
            MaxSizeExactBoundary,
            ManyPacketsInOrder,
            NameEncoding,
            NameEmpty,
            NameTrailingNul,
            NameEmbeddedNul,
            NameLoneNul,
            NameTwoTrailingNuls,
        })
        {
            cases.Add(build());
        }
        return document;
    }

    /// The asset half: the same world the terrain cases build, with the region's
    /// `AssetTransactionModule` on it, driving one viewer's save of an edited
    /// wearable through `AssetUploadRequest`, the pieces and
    /// `UpdateInventoryItem`. It is a second document rather than nineteen more
    /// cases in the first because the terrain document's case count is a constant
    /// the Rust replay asserts (`crates/ferroan-scene/tests/xfer_upload_fixture.rs`
    /// `CASE_COUNT`), and because `Util.GetNextXferID` (691-700) takes ids off
    /// one process-wide counter seeded at 5000 (Util.cs 159): the terrain cases
    /// run first and keep 5000-5018, so `observations.json` stays byte for byte
    /// what it was when it held only them, and the asset asks carry the ids the
    /// counter reached after.
    static JsonObject CaptureAsset()
    {
        var document = new JsonObject
        {
            ["tool"] = "tools/xfer-upload-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AssetTransactionModule.cs",
                "Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AgentAssetsTransactions.cs",
                "Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AssetXferUploader.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/OutgoingPacket.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneBase.cs",
                "Source/OpenSim.Services.InventoryService/XInventoryService.cs",
                "Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Asset/LocalAssetServiceConnector.cs",
                "Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Inventory/LocalInventoryServiceConnector.cs",
                "Source/OpenSim.Region.CoreModules/World/Estate/EstateTerrainXferHandler.cs",
                "Source/OpenSim.Framework/AnimationSet.cs",
                "Source/OpenSim.Framework/CustomTypes.cs",
                "Source/OpenSim.Framework/InventoryItemBase.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/ClientStackHelpers.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestLLUDPServer.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestXInventoryDataPlugin.cs",
                "Tests/OpenSim.Region.CoreModules.Tests/Asset/LibraryTextureInWearableTests.cs"),
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            // Login.SecureSession is the second half of the derived asset id:
            // HandleAssetUploadRequest (10340) combines the request's transaction
            // id with LLClientView's m_secureSessionId, which the constructor
            // copies from LoginInfo.SecureSession at 534. The terrain half's world
            // leaves that field at its UUID.Zero default because nothing it
            // records reads it; this one fixes it to the session id so the derived
            // id names one asset.
            ["secure_session"] = Session.ToString(),
            ["region"] = Region.ToString(),
            ["transaction"] = Transaction.ToString(),
            ["item"] = ItemId.ToString(),
            ["folder"] = FolderId.ToString(),
            // The asset the wearable points at before any upload. Nothing in the
            // oracle's asset service holds it, so the old-asset fetch at
            // AgentAssetsTransactions.cs 200-202 finds nothing and
            // ExtractTexturesFromOldData (660-664) has no old data to read.
            ["old_asset"] = OldAsset.ToString(),
            // UUID.Combine is OpenMetaverse's and 10340 is the pin's call to it,
            // so this is the helper's answer for the two ids above and not a
            // reading of it. Every case carries the id the pin actually derived,
            // which is the RequestXfer's vfile_id and the AssetUploadComplete's
            // uuid, and the two and this have to agree.
            ["derived_asset_id"] = Derived.ToString(),
            ["creation_date"] = CreationDate,
            // The alert the refusal at AssetXferUploader.cs 424-430 sends, quoted
            // from the pin's source at 426 and NOT measured, because this harness
            // cannot reach that branch. It is recorded under a name that admits
            // its provenance and beside the measurement that says why: rule 1 asks
            // for values seen the pin produce, and this one was not. The port still
            // has to reproduce the string byte for byte, so it belongs in the
            // document rather than only in a comment.
            ["refusal_branch"] = new JsonObject
            {
                ["cited_not_measured"] = true,
                ["alert_text"] = "Not enough permissions on asset(s) referenced by item '{0}', update failed",
                ["alert_source"] = "AssetXferUploader.cs 426",
                ["bulk_update_source"] = "AssetXferUploader.cs 429, LLClientView.SendBulkUpdateInventory",
                ["why_unreachable"] =
                    "The refusal needs ValidateAssets to return 0 at 620, which needs the lookup at " +
                    "602 to answer rather than throw. The scene's inventory service is " +
                    "SceneHelpers.cs 255-267's LocalInventoryServicesConnector over XInventoryService " +
                    "(StorageProvider OpenSim.Tests.Common.dll), whose GetAssetPermissions " +
                    "(XInventoryService.cs 802-805, delegated to by LocalInventoryServiceConnector.cs " +
                    "327-330) reaches TestXInventoryDataPlugin.GetAssetPermissions (190), which is " +
                    "`throw new NotImplementedException()`. The per-line catch at 630-633 swallows it, " +
                    "`textures--` at 627 is skipped and retPerms keeps the 0x7fffffff 548 gave it, so 620 " +
                    "is never reached and CompleteItemUpdate 423 takes the else branch at 431. The pin's " +
                    "own test for this area agrees that the instance path is not drivable from a scene: " +
                    "all four of its facts (Tests/OpenSim.Region.CoreModules.Tests/Asset/" +
                    "LibraryTextureInWearableTests.cs 52-92) call the static IsLibraryTexture overload " +
                    "with the two lookups injected, and AssetXferUploader.cs says why at 533-534 — " +
                    "'The rule itself, with the two lookups injected so it is a plain unit test: no Scene, " +
                    "no inventory service' — the instance overload at 525-530 being the one that reads " +
                    "the scene. scene.get_asset_permissions below is the " +
                    "measurement of the throw, and the wearable cases record the refusal's preconditions " +
                    "and what the pin does instead rather than the refusal.",
            },
            ["scene"] = Measure(),
            // The spellings the wearable branch's uuid field can carry, each run
            // through the constructor the pin's own two parse sites use. 592 and
            // 683 both do `new UUID(parts[1])`, and `UUID` is OpenMetaverse's and
            // not `Guid`'s, so which text it takes and which it throws on is a
            // measurement of the package the pin links and not a reading of it.
            ["uuid_spellings"] = UuidSpellings(),
            ["cases"] = new JsonArray(),
        };
        var cases = (JsonArray)document["cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            UploadRequestAsksWithTheDerivedAssetId,
            PiecesConfirmEachAndCompleteAtTheLastBit,
            ShortFirstDatagramStoresNothing,
            UpdateTransactionAfterTheUploadCompleted,
            UpdateTransactionWhileTheUploadIsStillRunning,
            WearableTextureTheAgentDoesNotHold,
            WearableDefaultTextureIsAccepted,
            InlineDataCompletesAtOnce,
        })
        {
            cases.Add(build());
        }
        return document;
    }

    /// One row per spelling: what the pin's `new UUID(parts[1])` (592, 683) does
    /// with it, what it produced when it did not throw, and what
    /// `UUID.TryParse` — the other face the pin's uuid reads reach, at
    /// `XInventoryServicesConnector.cs` 709-711 — answers for the same text. The
    /// two are not the same function and the rows record both, because a spelling
    /// one takes and the other refuses is a fact a reader needs and a comment
    /// would hide.
    ///
    /// `defaultIDs` 40-54's first entry is among them, in its dashed and in its
    /// compact-and-padded spelling, so the list the wearable branch short-circuits
    /// on at 595 is measured through the same constructor as the ids it holds.
    static JsonObject UuidSpellings()
    {
        string texture = "abcdefab-cdef-abcd-efab-cdefabcdefab";
        string compact = texture.Replace("-", "");
        string blank = DefaultTexture.ToString();
        string blankCompact = blank.Replace("-", "");

        string[] spellings =
        {
            texture,
            texture.ToUpperInvariant(),
            compact,
            compact.ToUpperInvariant(),
            " " + texture,
            texture + " ",
            "  " + texture + "  ",
            "\t" + texture,
            texture + "\t",
            "{" + texture + "}",
            "urn:uuid:" + texture,
            "urn:UUID:" + texture,
            texture + "x",
            compact + "x",
            texture.Substring(0, 35),
            "zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz",
            "",
            UUID.Zero.ToString(),
            UUID.Zero.ToString().Replace("-", ""),
            blank,
            " " + blankCompact + " ",
        };

        var rows = new JsonArray();
        foreach (string spelling in spellings)
        {
            var row = new JsonObject { ["text"] = spelling };
            try
            {
                UUID parsed = new UUID(spelling);
                row["ctor"] = "took";
                row["value"] = parsed.ToString();
                row["is_zero"] = parsed.IsZero();
            }
            catch (Exception error)
            {
                row["ctor"] = "threw " + error.GetType().Name;
            }

            row["try_parse"] = UUID.TryParse(spelling, out UUID tried);
            if (row["try_parse"]!.GetValue<bool>())
                row["try_parse_value"] = tried.ToString();
            rows.Add(row);
        }

        var document = new JsonObject
        {
            ["assembly"] = typeof(UUID).Assembly.FullName,
            ["package"] = "UtopiaSkye.OpenMetaverse 1.2.9, the NuGet build docs/REFERENCES.md "
                + "pins as libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b",
            ["why"] = "AssetXferUploader.cs 592 (ValidateAssets) and 683 "
                + "(ExtractTexturesFromOldData) both read the wire's uuid field with "
                + "`new UUID(parts[1])` inside the per-line try, so a field the "
                + "constructor throws on is a line 630-633 skips and a field it "
                + "takes is the id 596 and 602 then compare and ask about. The "
                + "port reads the same field through "
                + "crate::objects::omv_uuid_parsed, and the Rust tests read this "
                + "block rather than carrying a transcription of it.",
            ["cases"] = rows,
        };
        return document;
    }

    /// What the oracle's own scene produces for the two gates
    /// `HandleUDPUploadRequest` reads and for the services the asset path goes
    /// through, measured on a live world rather than reasoned about. Both gates
    /// are *skipped* here rather than refused, and which skip applies depends on
    /// the asset type: 241-245 admits only Texture, Sound, TextureTGA and
    /// Animation with `tempFile` false, so a wearable — `AssetType.Clothing`, 5 —
    /// never reaches either check at all. The last field is the one the wearable
    /// cases turn on, and it is the reason the refusal at 424-430 cannot fire in
    /// this harness.
    static JsonObject Measure()
    {
        using AssetWorld probe = AssetWorld.Open();
        Scene scene = probe.Region;
        // Both overloads of TryGetScenePresence take an `out`, so the argument
        // has to name the type: 249's own call passes a `ScenePresence avatar`.
        ScenePresence absent;
        bool avatar = scene.TryGetScenePresence(Agent, out absent);
        object money = scene.RequestModuleInterface<IMoneyModule>();
        object events = scene.RequestModuleInterface<IEventQueue>();
        object library = scene.LibraryService;

        // The inventory service the scene holds is the pin's XInventoryService
        // over TestXInventoryDataPlugin, whose GetAssetPermissions (190) throws
        // NotImplementedException. Measured here so the wearable cases can be read
        // against it rather than against an assumption.
        string permissions;
        try
        {
            permissions = scene.InventoryService.GetAssetPermissions(Agent, StrangersTexture).ToString();
        }
        catch (Exception error)
        {
            permissions = error.GetType().Name + ": " + error.Message;
        }

        // The pin's own default-texture list, read off a fresh uploader rather
        // than transcribed. AssetXferUploader.cs 40-54 initialises it inline, so
        // any instance carries it and constructing one runs no upload.
        var fresh = new AssetXferUploader(null, scene, Transaction, false);
        List<UUID> defaults = (List<UUID>)typeof(AssetXferUploader)
            .GetField("defaultIDs", BindingFlags.NonPublic | BindingFlags.Instance)
            .GetValue(fresh);

        // The connector's private cache field, read by reflection on its runtime
        // type. It decides what `SendCompleteMessage` 271's store call amounts to:
        // LocalAssetServicesConnector.Store (LocalAssetServiceConnector.cs
        // 312-325) caches when the field is set and then returns `asset.ID` at
        // 317-319 **without** calling m_AssetService.Store, because the asset the
        // request made is `Local`. Measured because every case below reports
        // `stored_asset` and a reader needs the reason it reads what it reads.
        object cache = scene.AssetService.GetType()
            .GetField("m_Cache", BindingFlags.NonPublic | BindingFlags.Instance)
            ?.GetValue(scene.AssetService);

        var measured = new JsonObject
        {
            ["asset_service"] = scene.AssetService.GetType().Name,
            ["asset_cache"] = cache is null ? null : cache.GetType().Name,
            ["inventory_service"] = scene.InventoryService.GetType().Name,
            ["money_module"] = money is null ? null : money.GetType().Name,
            ["event_queue_module"] = events is null ? null : events.GetType().Name,
            ["library_service"] = library is null ? null : library.GetType().Name,
            ["level_upload"] = (int)typeof(AssetTransactionModule)
                .GetField("m_levelUpload", BindingFlags.NonPublic | BindingFlags.Instance)
                .GetValue(probe.Module),
            ["avatar_present"] = avatar,
            ["level_gate"] = avatar
                ? "entered: the scene holds a ScenePresence, so 252-258 compares its GodController.UserLevel against level_upload and 255 alerts"
                : "skipped: TryGetScenePresence at 249 returns false, so 252's `if (avatar != null)` is false and no level is compared",
            ["funds_gate"] = money is null
                ? "skipped: RequestModuleInterface<IMoneyModule>() at 262 is null, so 264's `if (mm != null)` is false and UploadCovered is never called"
                : "entered: a money module is registered, so 264-270 calls UploadCovered",
            ["type_gate"] = "AssetTransactionModule.cs 241-246 admits the four types below with tempFile false; every other type, Clothing (5) and Bodypart (13) among them, never reaches either gate and goes straight to 274-276",
            ["get_asset_permissions"] = permissions,
            ["validate_assets_clothing_branch"] = "AssetXferUploader.cs 569-635, the Clothing-or-Bodypart branch of ValidateAssets (546-637); the permissions lookup at 602 throws here and the per-line catch at 630-633 swallows it, so the `return 0` at 620 is unreachable and retPerms keeps the 0x7fffffff 548 gave it",
            ["library_texture_escape"] = "AssetXferUploader.cs 613-616 asks IsLibraryTexture before the refusal at 620: the instance overload at 525-530 reads m_Scene?.LibraryService?.LibraryRootFolder?.Owner ?? UUID.Zero at 528 and delegates to the static rule at 537-544, whose `libraryOwner.IsZero()` test at 539 returns false. A scene with no library service gives UUID.Zero, which is what `library_service` measures null here. The pin's own test a_region_with_no_library_changes_nothing (Tests/OpenSim.Region.CoreModules.Tests/Asset/LibraryTextureInWearableTests.cs 83-92) states that rule. Measured because it decides whether a wearable case can reach 620 at all.",
        };
        measured["store_local_path"] =
            "SendCompleteMessage stores only through the `else if (m_asset.Local)` at 269-272, and every case here requests storeLocal true, so 271 runs. What that call amounts to is LocalAssetServicesConnector.Store (LocalAssetServiceConnector.cs 312-325): it caches when the field above is set and then returns asset.ID at 317-319 **without** calling m_AssetService.Store, because the asset the request made is Local. CompleteItemUpdate 433 makes the same call and meets the same connector. " +
            (cache is null
                ? "asset_cache is null here, so neither half happens: nothing is cached and nothing is persisted, and `stored_asset` reads null in every case below however many bytes the uploader holds. `uploader.asset_bytes` is the witness of what the transfer assembled and not of what the service kept."
                : "asset_cache is " + cache.GetType().Name + " here, so the asset is cached and `stored_asset` reads it back.");
        var admitted = new JsonObject();
        foreach (AssetType type in new[]
        {
            AssetType.Texture, AssetType.Sound, AssetType.TextureTGA, AssetType.Animation,
            AssetType.Clothing, AssetType.Bodypart,
        })
        {
            admitted[type.ToString()] = (int)type;
        }
        measured["asset_types"] = admitted;
        var defaultTextures = new JsonArray();
        foreach (UUID texture in defaults)
            defaultTextures.Add(texture.ToString());
        measured["default_textures"] = defaultTextures;
        return measured;
    }

    #region The world

    /// The viewer-bakes world both recordings stand on: a `SceneHelpers` scene,
    /// a `TestLLUDPServer` that is never started, a real `LLUDPClient` and a real
    /// `LLClientView`. The terrain cases put `EstateTerrainXferHandler` on it and
    /// the asset cases put the region's `AssetTransactionModule` on it, and the
    /// world construction, the viewer's `SendXferPacket`, the outbox drain, the
    /// datagram record and the close are one piece of code for both, so neither
    /// recording is made by a convention the other does not share.
    abstract class ClientStack : IDisposable
    {
        public readonly TestLLUDPServer Udp;
        public readonly LLUDPClient Client;
        public readonly LLClientView View;

        readonly FieldInfo outboxes = ClientField("m_packetOutboxes");
        static readonly MethodInfo HandleSend = HandlerMethod("HandleSendXferPacket");

        /// How many of `TestLLUDPServer.PacketsSent` have been run through the
        /// pin's `SendPacketData` already.
        int packetsTaken;

        protected ClientStack(TestLLUDPServer udp, LLUDPClient client, LLClientView view)
        {
            Udp = udp;
            Client = client;
            View = view;
        }

        static FieldInfo ClientField(string name) =>
            typeof(LLUDPClient).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"LLUDPClient has no field {name}");

        protected static MethodInfo HandlerMethod(string name) =>
            typeof(LLClientView).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Static)
            ?? throw new InvalidOperationException($"LLClientView has no handler method {name}");

        /// The four pieces the terrain world builds inline and the asset world
        /// builds on top of. `secureSession` is what `Login.SecureSession`
        /// carries and `LLClientView` 534 copies into `m_secureSessionId`, which
        /// is the second half of the asset id `HandleAssetUploadRequest` 10340
        /// derives with `UUID.Combine`. The terrain cases pass the field's own
        /// default, `UUID.Zero`, because nothing they record reads it; `Login`'s
        /// constructor (Login.cs 47-50) sets only `StartPos` and `StartFar`, so
        /// the object initializer leaves the terrain world what it was.
        protected static (Scene scene, TestLLUDPServer udp, LLUDPClient client, LLClientView view) Stack(
            UUID secureSession)
        {
            Scene scene = new SceneHelpers().SetupScene("XferUploadOracle", Region, 1000, 1000);
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, Remote, 0, 0);
            var session = new AuthenticateResponse
            {
                Authorised = true,
                LoginInfo = new Login { SecureSession = secureSession },
            };
            var view = new LLClientView(scene, udp, client, session, Agent, Session, 1);
            return (scene, udp, client, view);
        }

        public virtual void Dispose()
        {
            try
            {
                // The recorded packets are already taken; closing stops
                // whatever the client view started, as the viewer-bakes wire
                // and tools/xfer-oracle both do.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        /// The viewer's data packet, through `HandleSendXferPacket`
        /// (10354-10358), which reads the id, the number with its high bit and
        /// the payload and raises `OnXferReceive`. Both recordings send their
        /// pieces this way: the terrain handler and the asset uploader are each
        /// subscribed to that one event, at `EstateManagementModule.cs` 1845 and
        /// at `AssetTransactionModule.cs` 98.
        public void Packet(ulong xferId, uint number, byte[] data)
        {
            var packet = new SendXferPacketPacket();
            packet.XferID.ID = xferId;
            packet.XferID.Packet = number;
            packet.DataPacket.Data = data;
            HandleSend.Invoke(null, new object[] { View, packet });
        }

        /// The datagrams the outboxes hold, with no fields read out of them: the
        /// terrain recording.
        public JsonArray Drain() => Drain(null);

        /// The datagrams the outboxes hold, in slot then queue order. The
        /// handler's three senders all pass `ThrottleOutPacketType.Asset`
        /// (LLClientView.cs 6056, 6065, 3058); a packet in any other slot is
        /// recorded with its own slot, which the replay compares. The asset path
        /// adds two of its own to `Task` (`SendAlertMessage` 3191) and to
        /// `Asset` (`SendAssetUploadCompleteMessage` 6044,
        /// `SendInventoryItemCreateUpdate` 2917).
        ///
        /// Two of the region's sends do not all reach a socket.
        /// `SendXferRequest` and `SendConfirmXfer` end at `LLClientView.OutPacket`
        /// (6056, 6065), which ends at the virtual `SendPacket` (12970) — and
        /// `TestLLUDPServer` overrides that one to record the packet and return
        /// (Mock/TestLLUDPServer.cs 62-67), so it never reaches `SendPacketData`
        /// and never lands in an outbox. `SendAbortXferPacket` (3058) calls the
        /// non-virtual three-argument `SendUDPPacket` (912-922), which the test
        /// override (75-80) does call through, and it lands. Run each recorded
        /// packet through the pin's own `SendPacketData` (763-835), which is the
        /// very next thing the base `SendPacket` does with the bytes (705-706),
        /// so the ask and the confirms are queued by the pin's code and read out
        /// below like the abort.
        ///
        /// `fields` reads the values out of each packet after it is queued, or
        /// is null to record the datagrams alone. Every packet the asset path
        /// sends is zero-coded, so the asset cases pass `FieldsOf` and read the
        /// fields off the pin's own `Packet` object rather than off the bytes.
        /// The read sits below the send and not above it, and cannot differ
        /// from one above it: `SendPacketData` (763-835) is handed the client,
        /// the serialised bytes, the type and the category and never the
        /// `Packet`, and the only write back into the caller's array is the
        /// zerocode flag at 784 and 792, while `FieldsOf` reads typed fields.
        public JsonArray Drain(Func<Packet, JsonObject> fields)
        {
            // Two of the handler's three senders go through LLClientView's
            // OutPacket (6056, 6065), which ends at the virtual SendPacket
            // (12970, LLUDPServer.cs 687-709) — and TestLLUDPServer overrides
            // that one to record the packet and return
            // (Mock/TestLLUDPServer.cs 62-67), so it never reaches
            // SendPacketData and never lands in an outbox. The third,
            // SendAbortXferPacket (3058), calls the non-virtual three-argument
            // SendUDPPacket (912-922), which the test override (75-80) does
            // call through, and it lands. Run each recorded packet through the
            // pin's own SendPacketData (763-835), which is the very next thing
            // the base SendPacket does with the bytes (705-706), so the ask and
            // the confirms are queued by the pin's code and read out below like
            // the abort.
            List<Packet> sentPackets = Udp.PacketsSent;
            List<ThrottleOutPacketType> categories = Udp.CategoriesSent;
            // A record is attributed to a datagram by position inside its
            // category. Nothing pairs them by identity or by bytes: the
            // OutgoingPacket SendPacketData builds (813) holds the buffer and
            // the category and no reference back to the Packet, and the body is
            // zero-encoded on the way in (770-790), so the queued datagram is
            // not the bytes the Packet produced either. Each packet is queued
            // into one category and each category drains in queue order, so the
            // k-th datagram out of a category is the k-th packet sent into it.
            // The counts are checked at the end, which is what makes that a
            // fact rather than an assumption: EnqueueOutgoing (513-528) returns
            // true for every category the throttle table has, so the immediate
            // send at 826-831 cannot fire, and if that ever stops being so the
            // two lists desynchronise and this throws instead of attributing
            // one packet's fields to another's datagram.
            var queued = new Dictionary<ThrottleOutPacketType, Queue<JsonObject>>();
            var sent = new Dictionary<ThrottleOutPacketType, int>();
            // `packetsTaken` indexes into the server's own list and the list is
            // never trimmed. Taking from the front instead would advance the
            // index and shrink the count by the same one, so the next drain —
            // with one new packet in it — would compare an index already at the
            // end and send nothing at all. That is not a hypothetical: it cost a
            // recording every `ConfirmXfer` the terrain cases had, and the only
            // thing that caught it was diffing `observations.json` against its
            // committed form after a run that reported success.
            while (packetsTaken < sentPackets.Count)
            {
                Packet packet = sentPackets[packetsTaken];
                ThrottleOutPacketType category = categories[packetsTaken];
                packetsTaken++;
                // The base splits a variable-block packet past the MTU
                // (691-701) into several datagrams. None of the senders either
                // recording reaches is near it, and a split one would record as
                // pieces the replay could not name as one message.
                if (packet.Length + 20 > LLUDPServer.MTU)
                {
                    throw new InvalidOperationException(
                        $"{packet.Type} is {packet.Length} bytes and the base would split it");
                }
                Udp.SendPacketData(Client, packet.ToBytes(), packet.Type, category, null);
                if (fields is not null)
                {
                    if (!queued.TryGetValue(category, out Queue<JsonObject> taken))
                        queued[category] = taken = new Queue<JsonObject>();
                    taken.Enqueue(fields(packet));
                }
                sent[category] = sent.GetValueOrDefault(category) + 1;
            }

            var datagrams = new JsonArray();
            var dequeued = new Dictionary<ThrottleOutPacketType, int>();
            Array boxes = (Array)outboxes.GetValue(Client);
            for (int slot = 0; slot < boxes.Length; slot++)
            {
                var queue = (DoubleLocklessQueue<OutgoingPacket>)boxes.GetValue(slot);
                while (queue.Dequeue(out OutgoingPacket packet))
                {
                    byte[] data = new byte[packet.Buffer.DataLength];
                    Array.Copy(packet.Buffer.Data, data, data.Length);
                    JsonObject own = null;
                    if (queued.TryGetValue(packet.Category, out Queue<JsonObject> taken)
                        && taken.Count > 0)
                    {
                        own = taken.Dequeue();
                    }
                    datagrams.Add(PacketRecord(slot, packet.Category, data, own));
                    dequeued[packet.Category] = dequeued.GetValueOrDefault(packet.Category) + 1;
                }
            }
            foreach (ThrottleOutPacketType category in sent.Keys)
            {
                if (dequeued.GetValueOrDefault(category) != sent[category])
                {
                    throw new InvalidOperationException(
                        $"{sent[category]} {category} packets were queued and " +
                        $"{dequeued.GetValueOrDefault(category)} datagrams came back out of that " +
                        "category, so its records cannot be attributed to its datagrams");
                }
            }
            return datagrams;
        }

        /// One datagram as the outbox held it, which is not yet what the
        /// socket would see: the sequence is 0 in every recorded datagram,
        /// because `SendPacketData` queues the packet (826-831) and
        /// `SendPacketFinal` — the only place the sequence is stamped
        /// (1119-1124) — runs when the send loop transmits a queued packet,
        /// after the drain below reads it. Flags, zerocoding and bodies are
        /// the pin's, and the port does not assign sequence numbers. Only
        /// the six header bytes are read here: the ask and the two confirms
        /// are zero-coded (`SendXferRequest` 6055 and `SendConfirmXfer`
        /// 6064 both set `Header.Zerocoded`, and so are
        /// `SendAssetUploadCompleteMessage` 6043 and
        /// `SendInventoryItemCreateUpdate` 2916), and a coded body's fields
        /// are not at the offsets the plain ones are. The message number, the
        /// xfer id, the confirmed packet number and the abort's reason are
        /// read back by the replay through `ferroan_protocol`'s own parser,
        /// which zero-decodes first; the whole datagram is the evidence
        /// either way.
        static JsonObject PacketRecord(int slot, ThrottleOutPacketType category, byte[] data,
            JsonObject fields)
        {
            if (data.Length < 7)
                throw new InvalidOperationException($"the datagram is {data.Length} bytes, under the header");
            var record = new JsonObject
            {
                ["slot"] = slot,
                ["category"] = (int)category,
                ["flags"] = (int)data[0],
                ["sequence"] = (long)ReadBe32(data, 1),
                ["extra"] = (int)data[5],
                ["length"] = data.Length,
                ["datagram"] = Convert.ToHexString(data).ToLowerInvariant(),
            };
            if (fields is not null)
                record["fields"] = fields;
            return record;
        }

        /// The fields inside the packets the asset path sends, read off the pin's
        /// own `Packet` object in `TestLLUDPServer.PacketsSent`. Each of these
        /// senders sets `Header.Zerocoded`, so the datagram's body is not at the
        /// offsets a plain read takes and a reader that tried would take a
        /// zero-run marker for a length; the hex is still the evidence, and these
        /// are the pin's values rather than a second reading of them.
        public static JsonObject FieldsOf(Packet packet) => packet switch
        {
            RequestXferPacket ask => new JsonObject
            {
                ["message"] = "RequestXfer",
                ["xfer_id"] = (long)ask.XferID.ID,
                ["vfile_type"] = (int)ask.XferID.VFileType,
                ["vfile_id"] = ask.XferID.VFileID.ToString(),
                ["file_path"] = (int)ask.XferID.FilePath,
                ["filename"] = Hex(ask.XferID.Filename),
            },
            ConfirmXferPacketPacket confirm => new JsonObject
            {
                ["message"] = "ConfirmXfer",
                ["xfer_id"] = (long)confirm.XferID.ID,
                ["packet"] = (long)confirm.XferID.Packet,
            },
            AssetUploadCompletePacket complete => new JsonObject
            {
                ["message"] = "AssetUploadComplete",
                ["uuid"] = complete.AssetBlock.UUID.ToString(),
                ["type"] = (int)complete.AssetBlock.Type,
                ["success"] = complete.AssetBlock.Success,
            },
            UpdateCreateInventoryItemPacket reply => CreateUpdate(reply),
            AlertMessagePacket alert => new JsonObject
            {
                ["message"] = "AlertMessage",
                ["text"] = Util.FieldToString(alert.AlertData.Message),
                ["bytes"] = Hex(alert.AlertData.Message),
            },
            AgentAlertMessagePacket agent => new JsonObject
            {
                ["message"] = "AgentAlertMessage",
                ["agent_id"] = agent.AgentData.AgentID.ToString(),
                ["text"] = Util.FieldToString(agent.AlertData.Message),
                ["bytes"] = Hex(agent.AlertData.Message),
                ["modal"] = agent.AlertData.Modal,
            },
            _ => new JsonObject { ["message"] = packet.Type.ToString() },
        };

        /// The reply `SendInventoryItemCreateUpdate` (2867-2918) builds, every
        /// field of it: the transaction id and the callback id are what the
        /// update cases name, and the rest is what the port has to reproduce for
        /// the datagram to match.
        static JsonObject CreateUpdate(UpdateCreateInventoryItemPacket reply)
        {
            UpdateCreateInventoryItemPacket.InventoryDataBlock block = reply.InventoryData[0];
            return new JsonObject
            {
                ["message"] = "UpdateCreateInventoryItem",
                ["agent_id"] = reply.AgentData.AgentID.ToString(),
                ["sim_approved"] = reply.AgentData.SimApproved,
                ["transaction_id"] = reply.AgentData.TransactionID.ToString(),
                ["item_id"] = block.ItemID.ToString(),
                ["asset_id"] = block.AssetID.ToString(),
                ["creator_id"] = block.CreatorID.ToString(),
                ["base_mask"] = (int)block.BaseMask,
                ["description"] = Hex(block.Description),
                ["everyone_mask"] = (int)block.EveryoneMask,
                ["folder_id"] = block.FolderID.ToString(),
                ["inv_type"] = (int)block.InvType,
                ["name"] = Hex(block.Name),
                ["next_owner_mask"] = (int)block.NextOwnerMask,
                ["owner_id"] = block.OwnerID.ToString(),
                ["owner_mask"] = (int)block.OwnerMask,
                ["type"] = (int)block.Type,
                ["callback_id"] = (long)block.CallbackID,
                ["group_id"] = block.GroupID.ToString(),
                ["group_owned"] = block.GroupOwned,
                ["group_mask"] = (int)block.GroupMask,
                ["flags"] = (int)block.Flags,
                ["sale_price"] = (long)block.SalePrice,
                ["sale_type"] = (int)block.SaleType,
                ["creation_date"] = (long)block.CreationDate,
                ["crc"] = (long)block.CRC,
            };
        }

        static string Hex(byte[] data) =>
            Convert.ToHexString(data ?? Array.Empty<byte>()).ToLowerInvariant();
    }

    /// One viewer's upload on the pin's own client stack: the handler
    /// subscribed where `HandleUploadTerrain` subscribes it (1844-1847), the
    /// abort guard `AbortTerrainXferHandler` (1721-1730) applies, and the
    /// reflection handles the state dump reads through.
    /// One world per case, so no case inherits another's bytes or id.
    sealed class World : ClientStack
    {
        public readonly EstateTerrainXferHandler Handler;

        /// The reasons `TerrainUploadFailed` fired since the last clear (145).
        public readonly List<string> Failures = new();

        /// The name and bytes `TerrainUploadDone` fired with (155).
        public string DoneName;
        public byte[] DoneData;

        /// Whether the abort guard released the upload (1725-1727).
        public bool Dropped;

        readonly FieldInfo nextPacket = HandlerField("m_nextPacket");
        readonly FieldInfo doneFlag = HandlerField("m_done");
        readonly FieldInfo dataStream = HandlerField("m_data");
        static readonly MethodInfo HandleAbort = HandlerMethod("HandleAbortXfer");

        static FieldInfo HandlerField(string name) =>
            typeof(EstateTerrainXferHandler)
                .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"EstateTerrainXferHandler has no field {name}");

        public static World Open(string fileName, long maxSize)
        {
            var (scene, udp, client, view) = Stack(UUID.Zero);
            // The pin's own construction (59-65). RequestStartXfer is a step,
            // not part of the opening, so the recording shows the ask.
            var handler = new EstateTerrainXferHandler(view, fileName, maxSize);
            var world = new World(udp, client, view, handler);
            world.Attach();
            return world;
        }

        World(TestLLUDPServer udp, LLUDPClient client, LLClientView view, EstateTerrainXferHandler handler)
            : base(udp, client, view)
        {
            Handler = handler;
        }

        /// The subscriptions the pin's caller makes: `OnXferReceive` at
        /// `EstateManagementModule.cs` 1845, `OnAbortXfer` at 1846 with the
        /// guard 1721-1730 applies, and the two events the handler raises.
        void Attach()
        {
            View.OnXferReceive += Handler.XferReceive;
            View.OnAbortXfer += (sender, xferId) =>
            {
                if (Handler.XferID == xferId)
                {
                    Dropped = true;
                    View.OnXferReceive -= Handler.XferReceive;
                }
            };
            Handler.TerrainUploadDone += (name, data, sender) =>
            {
                DoneName = name;
                DoneData = data;
            };
            Handler.TerrainUploadFailed += (reason, sender) => Failures.Add(reason);
        }

        /// `RequestStartXfer` (78-82): take the process-wide next id and ask
        /// the viewer to start sending the file.
        public ulong Ask()
        {
            Handler.RequestStartXfer(View);
            return Handler.XferID;
        }

        /// The viewer's abort, through `HandleAbortXfer` (10366-10370), which
        /// reads the id and raises `OnAbortXfer`.
        public void Abort(ulong xferId)
        {
            var packet = new AbortXferPacket();
            packet.XferID.ID = xferId;
            packet.XferID.Result = 5;
            HandleAbort.Invoke(null, new object[] { View, packet });
        }

        /// The handler's whole observable state after a step (50-56): the
        /// number of the packet expected next, whether it is over, how many
        /// bytes it holds and the id it was started with, plus whether the
        /// abort guard released it.
        public JsonObject State()
        {
            var data = (MemoryStream)dataStream.GetValue(Handler);
            return new JsonObject
            {
                ["next_packet"] = (uint)nextPacket.GetValue(Handler),
                ["done"] = (bool)doneFlag.GetValue(Handler),
                ["bytes"] = data.Length,
                ["xfer_id"] = (long)Handler.XferID,
                ["dropped"] = Dropped,
            };
        }
    }

    static uint ReadBe32(byte[] data, int offset) =>
        ((uint)data[offset] << 24) | ((uint)data[offset + 1] << 16)
        | ((uint)data[offset + 2] << 8) | data[offset + 3];

    /// `byte i of the file is i % modulus`, the pattern the download recording
    /// uses, so the two fixtures fill a file the same way.
    static byte[] Pattern(int modulus, int bytes)
    {
        var data = new byte[bytes];
        for (int i = 0; i < bytes; i++)
            data[i] = (byte)(i % modulus);
        return data;
    }

    /// The first packet's shape: the file's size as a four-byte little-endian
    /// signed integer, then the payload (EstateTerrainXferHandler.cs 114-119).
    static byte[] First(int fileSize, params byte[] data)
    {
        var packet = new byte[4 + data.Length];
        BitConverter.GetBytes(fileSize).CopyTo(packet, 0);
        data.CopyTo(packet, 4);
        return packet;
    }

    /// One viewer's save on the pin's own client stack with the region's asset
    /// transaction module on it.
    ///
    /// `SceneHelpers.SetupScene` does not add that module, which is the first
    /// thing to establish. The services it registers are at SceneHelpers.cs
    /// 162-197 — asset, cache, authentication, inventory, grid, user account,
    /// presence — and `SetModuleInterfaces()` runs at 201, both before any asset
    /// module could have been added. So `Scene.AgentTransactionsModule`
    /// (Scene.cs 778) is null in a scene the helper builds, and neither
    /// `OnAssetUploadRequest` nor `OnXferReceive` is subscribed at all:
    /// `AssetTransactionModule.NewClient` (95-99), which puts both, is reached
    /// only from `EventManager.OnNewClient`, which `AddRegion` (64-69) subscribes.
    ///
    /// The world therefore adds the module in the region's own order —
    /// `Initialise` (55-62), `AddRegion` (64-69), `RegionLoaded` (71-73) and
    /// `AddRegionModule` (SceneBase.cs 309-315) — and then re-runs
    /// `SetModuleInterfaces()`, because `Scene.AgentTransactionsModule` is a
    /// cached property filled once at Scene.cs 1706 and read at
    /// Scene.Inventory.cs 1146, and the helper's pass at 201 ran before the
    /// module existed. `SubscribeToClientInventoryEvents` (3670-3689) is what
    /// puts `OnUpdateInventoryItem` on the view (3679), and
    /// `EventManager.TriggerOnNewClient` (EventManager.cs 1317-1336, which the
    /// real avatar-in path raises at Scene.cs 3466) is what `NewClient` answers.
    sealed class AssetWorld : ClientStack
    {
        public readonly Scene Region;
        public readonly AssetTransactionModule Module;

        /// The uploader a case has taken a reference to, so a probe can still
        /// reach it after `CompleteItemUpdate` 434 removed it from the module's
        /// collection. Null until a case keeps one.
        public AssetXferUploader Retained;

        readonly FieldInfo agentTransactions = ModuleField("AgentTransactions");
        readonly FieldInfo updaters = TransactionsField("XferUploaders");
        readonly FieldInfo uploadState = UploaderField("m_uploadState");
        readonly FieldInfo asset = UploaderField("m_asset");
        readonly FieldInfo oldData = UploaderField("m_oldData");
        readonly FieldInfo createItem = UploaderField("m_createItem");
        readonly FieldInfo updateItem = UploaderField("m_updateItem");
        readonly FieldInfo updateTaskItem = UploaderField("m_updateTaskItem");
        static readonly MethodInfo HandleUpload = HandlerMethod("HandleAssetUploadRequest");
        static readonly MethodInfo HandleUpdate = HandlerMethod("HandleUpdateInventoryItem");
        static readonly MethodInfo ValidateAssets =
            typeof(AssetXferUploader)
                .GetMethod("ValidateAssets", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("AssetXferUploader has no ValidateAssets");

        static FieldInfo ModuleField(string name) =>
            typeof(AssetTransactionModule)
                .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"AssetTransactionModule has no field {name}");

        static FieldInfo TransactionsField(string name) =>
            typeof(AgentAssetTransactions)
                .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"AgentAssetTransactions has no field {name}");

        static FieldInfo UploaderField(string name) =>
            typeof(AssetXferUploader)
                .GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"AssetXferUploader has no field {name}");

        public static AssetWorld Open()
        {
            var (scene, udp, client, view) = Stack(Session);
            var module = new AssetTransactionModule();
            // A "Startup" section with no LevelUpload in it, which is what
            // Initialise (55-62) reads and what leaves m_levelUpload at the 0 its
            // field initializer gave it (AssetTransactionModule.cs 45).
            var config = new IniConfigSource();
            config.AddConfig("Startup");
            module.Initialise(config);
            module.AddRegion(scene);
            module.RegionLoaded(scene);
            scene.AddRegionModule(module.Name, module);
            scene.SetModuleInterfaces();
            scene.SubscribeToClientInventoryEvents(view);
            scene.EventManager.TriggerOnNewClient(view);
            return new AssetWorld(scene, module, udp, client, view);
        }

        AssetWorld(Scene scene, AssetTransactionModule module, TestLLUDPServer udp,
            LLUDPClient client, LLClientView view)
            : base(udp, client, view)
        {
            Region = scene;
            Module = module;
        }

        /// The viewer's `AssetUploadRequest`, through
        /// `HandleAssetUploadRequest` (10334-10346), which derives the asset id
        /// with `UUID.Combine(request.AssetBlock.TransactionID, c.SecureSessionId)`
        /// and raises `OnAssetUploadRequest` with the derived id, the request's
        /// own transaction id, the type, the data and the two flags. The dispatch
        /// table (8589) marks it async, so — as with the terrain handler's two —
        /// the body is invoked by reflection and only the queueing is bypassed.
        public void Request(sbyte type, byte[] data, bool storeLocal, bool tempFile)
        {
            var packet = new AssetUploadRequestPacket();
            packet.AssetBlock.TransactionID = Transaction;
            packet.AssetBlock.Type = type;
            packet.AssetBlock.AssetData = data;
            packet.AssetBlock.StoreLocal = storeLocal;
            packet.AssetBlock.Tempfile = tempFile;
            HandleUpload.Invoke(null, new object[] { View, packet });
        }

        /// The viewer's `UpdateInventoryItem`, through
        /// `HandleUpdateInventoryItem` (10479-10509), which builds an
        /// `InventoryItemBase` out of the wire block and raises
        /// `OnUpdateInventoryItem` with the block's transaction id, its item id
        /// and the item. The scene answers at Scene.Inventory.cs 1017-1166, whose
        /// transaction branch (1144-1147) is what reaches the module. The
        /// dispatch table (8603) marks it async too.
        ///
        /// `CreatorID` and `OwnerID` are on the wire block and the handler does
        /// not read either (the item the handler builds names fourteen fields at
        /// 10489-10502 and those are not
        /// two of them), so the item the module holds carries `UUID.Zero` for
        /// both however the viewer filled them. They are set here so the reply's
        /// `creator_id` and `owner_id` witness that rather than witness this
        /// tool's omission, and the block carries no asset id at all: the item's
        /// stored `AssetID` is what survives until `CompleteItemUpdate` 436 or
        /// the holding branch at 373 repoints it.
        public void Update(InventoryItemBase item)
        {
            var packet = new UpdateInventoryItemPacket();
            packet.InventoryData = new[]
            {
                new UpdateInventoryItemPacket.InventoryDataBlock
                {
                    TransactionID = Transaction,
                    ItemID = item.ID,
                    CreatorID = item.CreatorIdAsUuid,
                    OwnerID = item.Owner,
                    Name = Util.StringToBytes256(item.Name),
                    Description = Util.StringToBytes256(item.Description),
                    GroupID = item.GroupID,
                    GroupOwned = item.GroupOwned,
                    GroupMask = item.GroupPermissions,
                    NextOwnerMask = item.NextPermissions,
                    EveryoneMask = item.EveryOnePermissions,
                    CreationDate = item.CreationDate,
                    FolderID = item.Folder,
                    InvType = (sbyte)item.InvType,
                    SalePrice = item.SalePrice,
                    SaleType = item.SaleType,
                    Flags = item.Flags,
                },
            };
            HandleUpdate.Invoke(null, new object[] { View, packet });
        }

        /// Put the wearable in the inventory service before the update arrives.
        /// `Scene.Inventory.cs` 1026-1029 reads the item out and does nothing at
        /// all when it is not there, so a case that has not stored one records a
        /// refusal the viewer never caused. This is the pin's own `AddItem`, not a
        /// mock of it.
        public bool Store(InventoryItemBase item) => Region.InventoryService.AddItem(item);

        /// The single uploader the module holds for the fixed transaction, or null
        /// when it holds none. Two private dictionaries stand between the module
        /// and the uploader — `AssetTransactionModule.AgentTransactions` per agent
        /// and `AgentAssetTransactions.XferUploaders` per transaction — and
        /// neither has a public accessor that takes no id.
        public AssetXferUploader Uploader()
        {
            object holder = null;
            foreach (DictionaryEntry entry in (IDictionary)agentTransactions.GetValue(Module))
            {
                if ((UUID)entry.Key == Agent)
                    holder = entry.Value;
            }
            if (holder is null)
                return null;
            IDictionary held = (IDictionary)updaters.GetValue(holder);
            return held.Contains(Transaction) ? (AssetXferUploader)held[Transaction] : null;
        }

        /// Keep the module's current uploader for a probe to reach after
        /// `CompleteItemUpdate` 434 removed it.
        public AssetXferUploader Keep() => Retained = Uploader();

        /// The item as the inventory service holds it, or null.
        public InventoryItemBase Item() => Region.InventoryService.GetItem(Agent, ItemId);

        /// The asset the service holds under the id the pin derived, or null when
        /// nothing holds it. `SendCompleteMessage` 271-273 stores it when the
        /// request said `storeLocal`, and `CompleteItemUpdate` 432-436 stores it
        /// again when the upload finished after an item update.
        public AssetBase Stored() => Region.AssetService.Get(Derived.ToString());

        /// The uploader's whole observable state, or null when the module holds
        /// none. `m_uploadState` is a private nested enum (64-69: New, Uploading,
        /// Complete), so it is read as a boxed value and named rather than cast.
        public JsonObject UploaderState()
        {
            AssetXferUploader uploader = Uploader();
            if (uploader is null)
                return null;
            AssetBase held = (AssetBase)asset.GetValue(uploader);
            return new JsonObject
            {
                ["upload_state"] = uploadState.GetValue(uploader)?.ToString(),
                ["xfer_id"] = (long)uploader.XferID,
                ["asset_id"] = held.FullID.ToString(),
                ["asset_type"] = (int)held.Type,
                ["asset_bytes"] = held.Data?.Length ?? 0,
                ["asset_local"] = held.Local,
                ["old_data_bytes"] = oldData.GetValue(uploader) is byte[] old ? old.Length : 0,
                ["create_item"] = (bool)createItem.GetValue(uploader),
                ["update_item"] = (bool)updateItem.GetValue(uploader),
                ["update_task_item"] = (bool)updateTaskItem.GetValue(uploader),
            };
        }

        /// The item's whole stored state, or null when nothing is stored under the
        /// fixed item id. `asset_id` is the one the update cases read before and
        /// after.
        public JsonObject ItemState()
        {
            InventoryItemBase item = Item();
            return item is null
                ? null
                : new JsonObject
                {
                    ["asset_id"] = item.AssetID.ToString(),
                    ["asset_type"] = item.AssetType,
                    ["inv_type"] = item.InvType,
                    ["name"] = item.Name,
                    ["description"] = item.Description,
                    ["owner"] = item.Owner.ToString(),
                    ["creator"] = item.CreatorIdAsUuid.ToString(),
                    ["folder"] = item.Folder.ToString(),
                    ["creation_date"] = item.CreationDate,
                    ["base_permissions"] = (long)item.BasePermissions,
                    ["current_permissions"] = (long)item.CurrentPermissions,
                    ["next_permissions"] = (long)item.NextPermissions,
                    ["everyone_permissions"] = (long)item.EveryOnePermissions,
                    ["flags"] = (long)item.Flags,
                };
        }

        /// What the world holds after a step.
        public JsonObject State() => new()
        {
            ["uploader"] = UploaderState(),
            ["item"] = ItemState(),
            ["stored_asset"] = Stored()?.Data is byte[] held
                ? Convert.ToHexString(held).ToLowerInvariant()
                : null,
        };

        /// The private `ValidateAssets` (546-637) invoked on a kept uploader, and
        /// the number it returned. A probe and not a step in the flow: the flow
        /// calls it itself from `CompleteItemUpdate` 421, and this reads the same
        /// call's answer so a wearable case can be read against the number rather
        /// than against an assumption about it. With a texture named, it also
        /// records whether the pin's own `defaultIDs` list (40-54) contains it,
        /// read off the live uploader rather than transcribed.
        public JsonObject ValidateAssetsProbe(UUID? texture = null)
        {
            uint perms = (uint)ValidateAssets.Invoke(Retained, Array.Empty<object>());
            var probe = new JsonObject
            {
                ["op"] = "probe",
                ["validate_assets_returned"] = (long)perms,
                ["is_zero"] = perms == 0,
            };
            if (texture is UUID asked)
            {
                List<UUID> defaults = (List<UUID>)typeof(AssetXferUploader)
                    .GetField("defaultIDs", BindingFlags.NonPublic | BindingFlags.Instance)
                    .GetValue(Retained);
                probe["default_textures_contain"] = defaults.Contains(asked);
            }
            return probe;
        }
    }

    #endregion

    #region Step helpers

    /// One step: the action, what it sent, the handler's state after it, the
    /// branch the pin took and the events it fired.
    static JsonObject Step(JsonObject head, string reply, JsonObject state, JsonArray sent,
        List<string> failures, string doneName, byte[] doneData)
    {
        var step = new JsonObject { ["sent"] = sent, ["state"] = state, ["reply"] = reply };
        foreach (KeyValuePair<string, JsonNode> field in head)
            step[field.Key] = field.Value?.DeepClone();
        step["completed"] = doneData == null
            ? null
            : JsonSerializer.SerializeToNode(new
            {
                name = doneName,
                len = doneData.Length,
                bytes = Convert.ToHexString(doneData).ToLowerInvariant(),
            });
        step["failed"] = failures.Count == 0 ? null : JsonSerializer.SerializeToNode(failures);
        return step;
    }

    /// The `RequestStartXfer` step.
    static JsonObject AskStep(World world, string file, long max)
    {
        ulong id = world.Ask();
        return Step(
            new JsonObject { ["op"] = "ask", ["file"] = file, ["max"] = max, ["id"] = (long)id },
            "asked",
            world.State(),
            world.Drain(),
            world.Failures,
            world.DoneName,
            world.DoneData);
    }

    /// One `SendXferPacket` step. The reply is the branch the pin took. The
    /// three that do not depend on the packet's bytes — `gone` for a released
    /// upload, `foreign` for 89-90, `awaited` for 108-109 and `reconfirmed`
    /// for 101-105 — are read off the handler's state before the call;
    /// `refused` and `taken` are read off what the call did after it, because
    /// 115-123 decides the refusal from the packet's own bytes.
    static JsonObject PacketStep(World world, ulong id, uint number, byte[] data)
    {
        world.Failures.Clear();
        world.DoneName = null;
        world.DoneData = null;
        bool dropped = world.Dropped;
        string reply;
        if (dropped)
            reply = "gone";
        else if (world.Handler.XferID != id)
            reply = "foreign";
        else
        {
            uint next = NextPacket(world);
            bool done = DoneFlag(world);
            uint sent = number & ~LastPacket;
            if (done || sent < next)
                reply = "reconfirmed";
            else if (sent > next)
                reply = "awaited";
            else
                reply = null;
        }
        world.Packet(id, number, data);
        if (reply is null)
            reply = world.Failures.Count > 0 ? "refused" : "taken";
        return Step(
            new JsonObject
            {
                ["op"] = "packet",
                ["id"] = (long)id,
                ["number"] = (long)number,
                ["data"] = Convert.ToHexString(data).ToLowerInvariant(),
            },
            reply,
            world.State(),
            world.Drain(),
            world.Failures,
            world.DoneName,
            world.DoneData);
    }

    /// One `AbortXfer` step. `ended` is the guard at 1725 matching this
    /// upload's own id; `left_running` is any other id.
    static JsonObject AbortStep(World world, ulong id)
    {
        world.Failures.Clear();
        world.DoneName = null;
        world.DoneData = null;
        bool before = world.Dropped;
        world.Abort(id);
        return Step(
            new JsonObject { ["op"] = "abort", ["id"] = (long)id },
            world.Dropped && !before ? "ended" : "left_running",
            world.State(),
            world.Drain(),
            world.Failures,
            world.DoneName,
            world.DoneData);
    }

    static uint NextPacket(World world) =>
        (uint)typeof(EstateTerrainXferHandler)
            .GetField("m_nextPacket", BindingFlags.NonPublic | BindingFlags.Instance)
            .GetValue(world.Handler);

    static bool DoneFlag(World world) =>
        (bool)typeof(EstateTerrainXferHandler)
            .GetField("m_done", BindingFlags.NonPublic | BindingFlags.Instance)
            .GetValue(world.Handler);

    static JsonObject Case(string name, string why, JsonArray steps) =>
        new JsonObject { ["name"] = name, ["why"] = why, ["steps"] = steps };

    /// One asset step: the action, what the pin put on the wire, what the
    /// uploader and the inventory service held after it, and the branch the pin
    /// took. The asset path raises no `TerrainUploadDone` and no
    /// `TerrainUploadFailed`, so what stands in for the terrain half's
    /// `completed` and `failed` is the item as the inventory service holds it and
    /// the datagrams themselves.
    static JsonObject AssetStep(JsonObject head, string reply, JsonObject state, JsonArray sent)
    {
        var step = new JsonObject { ["sent"] = sent, ["state"] = state, ["reply"] = reply };
        foreach (KeyValuePair<string, JsonNode> field in head)
            step[field.Key] = field.Value?.DeepClone();
        return step;
    }

    /// Does the step's wire carry this message? Read off the fields the tool took
    /// off the pin's own `Packet` objects, and it is what tells `refused` from
    /// `updated` in a wearable case: the two differ only in whether an alert went
    /// out instead of the reply.
    static bool Sent(JsonArray datagrams, string message)
    {
        foreach (JsonNode node in datagrams)
        {
            JsonNode field = (node as JsonObject)?["fields"]?["message"];
            if (field is not null && field.GetValue<string>() == message)
                return true;
        }
        return false;
    }

    /// The wearable put in the inventory service before the flow starts. Not a
    /// packet and not a branch the asset path took: the viewer never creates it
    /// here, the region already holds it, and `Scene.Inventory.cs` 1026-1029 does
    /// nothing at all when it is not there.
    static JsonObject StoreStep(AssetWorld world, InventoryItemBase item)
    {
        bool stored = world.Store(item);
        return AssetStep(
            new JsonObject { ["op"] = "store", ["item"] = SentItem(item) },
            stored ? "stored" : "not_stored",
            world.State(),
            new JsonArray());
    }

    /// The `AssetUploadRequest` step. `StartUpload` (228-235) asks when the data
    /// is two bytes or fewer and completes on the spot when it is longer, and
    /// `RequestStartXfer` (237-246) is the only thing that gives the uploader an
    /// xfer id, so the reply is read off the id rather than off the length: an id
    /// of 0 means no ask went out. The datagrams carry the same fact independently,
    /// as a `RequestXfer` or the absence of one.
    static JsonObject RequestStep(AssetWorld world, sbyte type, byte[] data, bool storeLocal,
        bool tempFile)
    {
        world.Request(type, data, storeLocal, tempFile);
        AssetXferUploader uploader = world.Uploader();
        return AssetStep(
            new JsonObject
            {
                ["op"] = "request",
                ["type"] = (int)type,
                ["data"] = data is null ? null : Convert.ToHexString(data).ToLowerInvariant(),
                ["store_local"] = storeLocal,
                ["tempfile"] = tempFile,
            },
            uploader is not null && uploader.XferID != 0 ? "asked" : "completed",
            world.State(),
            world.Drain(ClientStack.FieldsOf));
    }

    /// One `SendXferPacket` step. `HandleXferPacket` (138-179) takes a piece only
    /// when its id matches the uploader's (145), confirms it whatever happened to
    /// its bytes (167), and completes it when the number's high bit is set
    /// (170-175) — so the reply names which of those the step was, and
    /// `foreign` and `no_uploader` are the two ways the id does not match.
    static JsonObject PacketStep(AssetWorld world, ulong id, uint number, byte[] data)
    {
        AssetXferUploader uploader = world.Uploader();
        string reply;
        if (uploader is null)
            reply = "no_uploader";
        else if (uploader.XferID != id)
            reply = "foreign";
        else
            reply = (number & LastPacket) != 0 ? "completed" : "taken";
        world.Packet(id, number, data);
        return AssetStep(
            new JsonObject
            {
                ["op"] = "packet",
                ["id"] = (long)id,
                ["number"] = (long)number,
                ["data"] = Convert.ToHexString(data).ToLowerInvariant(),
            },
            reply,
            world.State(),
            world.Drain(ClientStack.FieldsOf));
    }

    /// The `UpdateInventoryItem` step. `RequestUpdateInventoryItem`
    /// (AssetXferUploader.cs 341-389) runs `CompleteItemUpdate` 417-445 at once
    /// when the upload is already over and holds the item for later when it is
    /// not, so the reply names which; and which of `CompleteItemUpdate`'s two
    /// branches took is read off the wire, an alert instead of the reply being
    /// 424-430. `no_item` is Scene.Inventory.cs 1026-1029 and 1155-1160 finding
    /// no such item, which reaches neither the module nor the wire.
    static JsonObject UpdateStep(AssetWorld world, InventoryItemBase item)
    {
        bool present = world.Item() is not null;
        JsonObject before = world.UploaderState();
        string state = before?["upload_state"]?.GetValue<string>();
        world.Update(item);
        JsonArray sent = world.Drain(ClientStack.FieldsOf);
        string reply;
        if (!present)
            reply = "no_item";
        else if (state == "Complete")
            reply = Sent(sent, "AlertMessage") ? "refused" : "updated";
        else
            reply = Sent(sent, "UpdateCreateInventoryItem") ? "updated" : "held";
        return AssetStep(
            new JsonObject
            {
                ["op"] = "update",
                ["item"] = SentItem(item),
                ["upload_state_before"] = state,
            },
            reply,
            world.State(),
            sent);
    }

    /// The item as the wire block carried it, recorded so a reader can tell what
    /// the viewer sent from what the inventory service ended up holding.
    static JsonObject SentItem(InventoryItemBase item) => new()
    {
        ["id"] = item.ID.ToString(),
        ["asset_id"] = item.AssetID.ToString(),
        ["asset_type"] = item.AssetType,
        ["inv_type"] = item.InvType,
        ["name"] = item.Name,
        ["description"] = item.Description,
        ["creation_date"] = item.CreationDate,
        ["folder"] = item.Folder.ToString(),
    };

    /// The wearable the update cases store before the flow starts. The asset type
    /// is the one a wearable carries because `RequestUpdateInventoryItem`
    /// (AssetXferUploader.cs 344) takes `m_asset.Type` from `item.AssetType` and
    /// `ValidateAssets` 569-570 only takes its clothing branch for Clothing and
    /// Bodypart; the inventory type is the one the viewer sends, and
    /// `HandleUpdateInventoryItem` 10493 reads it back off the wire block. The
    /// creation date is fixed because the viewer sends zero for a new item and
    /// Scene.Inventory.cs 1119-1122 would then stamp the wall clock.
    static InventoryItemBase Shirt(UUID assetId) => new()
    {
        ID = ItemId,
        Name = "Shirt",
        Description = "an edited shirt",
        Owner = Agent,
        CreatorId = Agent.ToString(),
        Folder = FolderId,
        AssetID = assetId,
        AssetType = (int)AssetType.Clothing,
        InvType = (int)InventoryType.Wearable,
        CreationDate = CreationDate,
        BasePermissions = (uint)PermissionMask.All,
        CurrentPermissions = (uint)PermissionMask.All,
        NextPermissions = (uint)PermissionMask.All,
        EveryOnePermissions = (uint)PermissionMask.All,
        GroupPermissions = (uint)PermissionMask.All,
        GroupID = UUID.Zero,
        GroupOwned = false,
        Flags = 0,
        SalePrice = 0,
        SaleType = 0,
    };

    /// A wearable's asset data: the count line `ValidateAssets` 585-586 reads and
    /// one `id uuid` line per texture, the shape 590-593 splits on whitespace.
    static byte[] ClothingData(UUID texture) =>
        Encoding.ASCII.GetBytes("textures 1\n0 " + texture + "\n");

    /// The same data as the two `SendXferPacket` payloads the wearable cases send.
    /// The first carries the four bytes `HandleXferPacket` 161-165 strips — the
    /// declared length the terrain handler reads and the asset handler drops
    /// without reading — and the first twenty bytes of the text after them; the
    /// second carries the rest and is the one whose number has the last-packet
    /// bit, so 148-152 appends it to those twenty rather than stripping it again.
    static (byte[] head, byte[] tail) ClothingPieces(UUID texture)
    {
        byte[] clothing = ClothingData(texture);
        var head = new byte[24];
        BitConverter.GetBytes(20).CopyTo(head, 0);
        Array.Copy(clothing, 0, head, 4, 20);
        var tail = new byte[clothing.Length - 20];
        Array.Copy(clothing, 20, tail, 0, tail.Length);
        return (head, tail);
    }

    #endregion

    #region The cases

    /// The row's first three closures: the ask, the packets appended in order
    /// and the assembled file (EstateTerrainXferHandler.cs 78-82, 125-134,
    /// 153-156). The pin's own test asserts the same six bytes
    /// (EstateTerrainTests.cs 79-91).
    static JsonObject PacketsInOrder()
    {
        using World world = World.Open("terrain.raw", 1000);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0, First(6, 1, 2)));
        steps.Add(PacketStep(world, world.Handler.XferID, 1, new byte[] { 3, 4 }));
        steps.Add(PacketStep(world, world.Handler.XferID, 2 | LastPacket, new byte[] { 5, 6 }));

        return Case(
            "packets_in_order",
            "RequestStartXfer asks with the name and the process-wide id (78-82); packet 0 starts with the file's size as a four-byte little-endian signed integer (112-119); packets 1 and 2 append after it (127); the high bit on 2 is the last packet (130-134) and fires TerrainUploadDone with the six bytes assembled (147-150, 153-156). Each taken packet is confirmed with the number the viewer sent (129).",
            steps);
    }

    /// The row's deduplication closure (99-105) and the wait (108-109), the
    /// pin's own `APacketSentAgainIsConfirmedAgainButTakenOnce`
    /// (EstateTerrainTests.cs 95-108).
    static JsonObject RepeatPacketConfirmedNotAppended()
    {
        using World world = World.Open("terrain.raw", 1000);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        // The viewer's confirm of packet 0 was lost, so it sent 0 again.
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        // Ahead of the one expected: neither taken nor confirmed.
        steps.Add(PacketStep(world, id, 2 | LastPacket, new byte[] { 9 }));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4 }));
        // Done now, so the repeat takes the 101 branch and only confirms.
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4 }));

        return Case(
            "repeat_packet_confirmed_not_appended",
            "A packet already taken is confirmed again with the number it was sent with and not appended (99-105), because appending it twice would corrupt the file; a packet ahead of the next one waits, sending nothing (108-109); once the last packet is taken m_done is set (132) and every later packet takes the 101 branch. The assembled file is the four bytes 1 2 3 4 (127).",
            steps);
    }

    /// The wait on its own: an ahead packet sends nothing at all, and the two
    /// packets either side of it are taken in order.
    static JsonObject PacketAheadWaitsSilently()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 1, new byte[] { 3, 4 }));
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4 }));

        return Case(
            "packet_ahead_waits_silently",
            "Packet 1 arrives before packet 0, so it is ahead of the one expected: the viewer waits for the confirm of the packet before it, the region sends nothing and appends nothing (108-109). Packet 0 then arrives and is taken (125-129), and packet 1 again is the one expected now and is taken (127-129), completing the file (130-134).",
            steps);
    }

    /// The declared-size refusal (117-118) and the abort it sends (144).
    static JsonObject DeclaredSizeOverMaxRefused()
    {
        using World world = World.Open("terrain.raw", 10);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 10) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0, First(11, 1, 2)));

        return Case(
            "declared_size_over_max_refused",
            "The first packet declares 11 bytes against a maximum of 10 (117-118): the upload is done (138), the hand-built AbortXfer goes out (144, LLClientView.SendAbortXferPacket 3047-3060) and TerrainUploadFailed fires with the reason that names both numbers (118, 145). Nothing is appended and no file completes.",
            steps);
    }

    /// A declared size under zero (117), whose text names the negative number.
    static JsonObject NegativeDeclaredSizeRefused()
    {
        using World world = World.Open("terrain.raw", 1000);
        var steps = new JsonArray { AskStep(world, "terrain.raw", 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0, First(-5, 1, 2)));

        return Case(
            "negative_declared_size_refused",
            "Utils.BytesToInt reads the first packet's four bytes as a signed little-endian integer (117), so a negative declaration is refused by the `declared < 0` half of the test and the reason text carries the negative number itself: \"The terrain file is too large for this region (-5 bytes, 1000 at most).\" (118). An unsigned read would say 4294967291 and take the other half of the test.",
            steps);
    }

    /// The accumulated-size refusal (122-123), the pin's own second half of
    /// `AFileTooLargeForTheRegionIsRefused` (EstateTerrainTests.cs 121-125).
    static JsonObject GrownPastMaxRefused()
    {
        using World world = World.Open("t.raw", 4);
        var steps = new JsonArray { AskStep(world, "t.raw", 4) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4, 5 }));

        return Case(
            "grown_past_max_refused",
            "Packet 0 declares 4 and carries 2 bytes, which fit (122). Packet 1 would take the file to 5 against a maximum of 4, so the second refusal fires with its own text, which names only the maximum (123): \"The terrain file is too large for this region (4 bytes at most).\" The abort goes out (144), the two bytes already taken stay (127 ran once) and no file completes.",
            steps);
    }

    /// A first packet too short for the file's size (115-116), the pin's own
    /// `AFirstPacketTooShortIsRefused` (EstateTerrainTests.cs 129-137), and
    /// what the done flag does to the packets after it.
    static JsonObject FirstPacketTooShortRefused()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0 | LastPacket, new byte[] { 1, 2 }));
        steps.Add(PacketStep(world, id, 1, new byte[] { 7 }));

        return Case(
            "first_packet_too_short_refused",
            "Packet 0 carries two bytes, under the four the file's size needs (115-116): the upload is done (138), the abort goes out (144) and TerrainUploadFailed fires \"The terrain file was not sent correctly.\" (145). The next packet then takes the 101 branch, because m_done is set: it is confirmed again and appended to nothing (101-105).",
            steps);
    }

    /// The abort (the row's "an abort ends it"), through the pin's own
    /// `HandleAbortXfer` and the guard `AbortTerrainXferHandler` applies.
    static JsonObject AbortEndsIt()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(4, 1, 2)));
        // An abort for another transfer leaves this one running.
        steps.Add(AbortStep(world, id + 1));
        steps.Add(PacketStep(world, id, 1, new byte[] { 3 }));
        // The abort for this transfer's own id releases it.
        steps.Add(AbortStep(world, id));
        // And a packet after the release reaches nothing.
        steps.Add(PacketStep(world, id, 2, new byte[] { 4 }));

        return Case(
            "abort_ends_it",
            "An AbortXfer (Low 157) whose id is not the upload's leaves it running, so packet 1 is still taken (EstateManagementModule.AbortTerrainXferHandler 1722-1727). The abort with the upload's own id releases it: the handler is unsubscribed (1808) and the packet after it reaches nothing, appends nothing and is confirmed by nobody. The pin's alert at 1728 is P5.18g's and is not recorded here.",
            steps);
    }

    /// 89-90: a packet whose id is not this upload's is dropped without a word.
    static JsonObject ForeignXferIdDropped()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id + 1, 0, First(4, 1, 2)));
        steps.Add(PacketStep(world, id, 0, First(4, 7, 8)));

        return Case(
            "foreign_xfer_id_dropped",
            "A packet carrying another upload's id returns at 89-90 before the lock: nothing is sent, not even a confirm, and nothing is appended. The packet with this upload's own id is then taken (125-129); it is packet 0 and carries no last-packet bit, so the upload stays open — the recording carries `done` false, `next_packet` 1, no completed file and the two bytes 7 8 held (127-128). Completing the file is 130-134 and this case does not reach it.",
            steps);
    }

    /// An empty file: the four size bytes and the last-packet bit, one packet.
    static JsonObject EmptyFileOnePacket()
    {
        using World world = World.Open("t.raw", 16);
        var steps = new JsonArray { AskStep(world, "t.raw", 16) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, new byte[] { 0, 0, 0, 0 }));

        return Case(
            "empty_file_one_packet",
            "Packet 0 declares 0 and carries nothing after its four size bytes (114-119, 127 with offset 4), and its number carries the last-packet bit (130): the upload is done and TerrainUploadDone fires with an empty file (153-156). One confirm goes out (129).",
            steps);
    }

    /// One packet that is the whole file, size and payload together.
    static JsonObject SinglePacketWholeFile()
    {
        using World world = World.Open("t.raw", 1000);
        var steps = new JsonArray { AskStep(world, "t.raw", 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, First(3, 7, 8, 9)));

        return Case(
            "single_packet_whole_file",
            "One packet carries the size, the three bytes and the last-packet bit at once (112-119, 127, 130-134): the file is the three bytes 7 8 9 and the upload is done after one confirm (129).",
            steps);
    }

    /// The size bound is inclusive: a declaration exactly at the maximum is
    /// taken (117), and so is a file that grows to exactly it (122).
    static JsonObject MaxSizeExactBoundary()
    {
        using World world = World.Open("t.raw", 6);
        var steps = new JsonArray { AskStep(world, "t.raw", 6) };
        ulong id = world.Handler.XferID;
        steps.Add(PacketStep(world, id, 0, First(6, 1, 2)));
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 3, 4, 5, 6 }));

        return Case(
            "max_size_exact_boundary",
            "Both comparisons are strict: a declared size above the maximum is refused (117-118) and the accumulated length above it is refused (122-123), so declaring exactly 6 against a maximum of 6 and growing to exactly 6 bytes are both taken. The file is the six bytes 1 2 3 4 5 6 and the upload completes (130-134).",
            steps);
    }

    /// Forty packets of 100 bytes: the order and the counting at a size the
    /// one-packet cases cannot reach, with the accumulation bound never fired.
    static JsonObject ManyPacketsInOrder()
    {
        const int Payload = 100;
        const int Packets = 40;
        byte[] file = Pattern(251, Payload * Packets);
        using World world = World.Open("many.raw", Payload * Packets);
        var steps = new JsonArray { AskStep(world, "many.raw", Payload * Packets) };
        ulong id = world.Handler.XferID;

        var first = new byte[4 + Payload];
        BitConverter.GetBytes(file.Length).CopyTo(first, 0);
        file.AsSpan(0, Payload).CopyTo(first.AsSpan(4));
        steps.Add(PacketStep(world, id, 0, first));
        for (int n = 1; n < Packets; n++)
        {
            var payload = new byte[Payload];
            file.AsSpan(n * Payload, Payload).CopyTo(payload);
            uint number = (uint)n | (n == Packets - 1 ? LastPacket : 0u);
            steps.Add(PacketStep(world, id, number, payload));
        }

        return Case(
            "many_packets_in_order",
            "Forty packets of 100 bytes, packet 0 carrying the size and packet 39 carrying the last-packet bit (112-119, 127, 130-134). Every packet is confirmed with the number it was sent with (129), m_nextPacket counts to 40 (128) and the assembled file is the whole 4000 bytes in order, which is what the row means by the bytes assembled matching the pin's.",
            steps);
    }

    /// The file name's bytes: `Utils.StringToBytes(m_name)` (81) decides them,
    /// and a name the estate tool typed is not necessarily ASCII.
    static JsonObject NameEncoding()
    {
        const string Name = "terréain-中.raw";
        using World world = World.Open(Name, 1000);
        var steps = new JsonArray { AskStep(world, Name, 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, First(2, 5, 6)));

        return Case(
            "name_encoding",
            "RequestStartXfer puts Utils.StringToBytes(m_name) in the RequestXfer's variable Filename field (81, LLClientView.SendXferRequest 6047-6057), and the name is whatever the viewer's estate tool typed (LLClientView.cs 11253-11255). This case names the file with a two-byte and a three-byte character so the recording carries the encoding the pin actually writes; the replay reads the same bytes out of the ask datagram it compares.",
            steps);
    }

    /// One name shape's case, the five the review's fix round added. The ask
    /// carries `Utils.StringToBytes(name)` (81) in the `Filename` field, and
    /// the measurement behind the rule — the pinned `Utils.StringToBytes`
    /// itself — is `fixtures/region-write/cases/stringtobytes.txt`, produced by
    /// `tools/region-write-oracle`'s `StringToBytesCases`. These cases carry
    /// the half the replay compares: what the pinned handler's own ask puts on
    /// the wire for each shape. One packet with the size and the last-packet
    /// bit then finishes the upload, so the recording also carries the name
    /// `TerrainUploadDone` fires with (155) — the same name, U+0000 included.
    static JsonObject NameShape(string label, string name, string why)
    {
        using World world = World.Open(name, 1000);
        var steps = new JsonArray { AskStep(world, name, 1000) };
        steps.Add(PacketStep(world, world.Handler.XferID, 0 | LastPacket, First(2, 5, 6)));
        return Case("name_" + label, why, steps);
    }

    /// The empty name: the helper's first empty return, so the field is zero
    /// bytes and not the one-byte `00` the plain append writes.
    static JsonObject NameEmpty() => NameShape(
        "empty",
        "",
        "The name is empty, so `Utils.StringToBytes(m_name)` (81) answers its first empty return and the ask's `Filename` field goes out with a length of 0 and nothing behind it — not the one-byte `00` the plain 'the text plus one NUL' writes. The pinned assembly's own answer is `fixtures/region-write/cases/stringtobytes.txt`'s `stringtobytes empty -> len=0`, and the datagram here is the pinned handler's; the fields behind the name align only when the lengths happen to match, so a one-byte field would shift every one of them. One packet with the size and the last-packet bit then completes the upload, and the recording carries the name `TerrainUploadDone` fires with (155): the empty one.");

    /// The trailing-U+0000 name: the counted length does not carry it, so the
    /// field is three bytes and not four.
    static JsonObject NameTrailingNul() => NameShape(
        "trailing_nul",
        "ab\0",
        "The name is `ab` plus one U+0000 and the pin's counted length does not carry that last character: `Utils.StringToBytes` answers the three bytes `616200` — the pinned assembly's own row, `fixtures/region-write/cases/stringtobytes.txt`'s `stringtobytes trailing-nul -> len=3 hex=616200` — where appending one NUL to the whole text would answer the four `61620000`. Both the field's length byte and its body differ from the plain append, and the variable fields behind it in the coded body shift with the length.");

    /// The embedded-U+0000 name: the copy stops at the NUL and the rest of the
    /// allocation keeps its zero, so the body differs while the length happens
    /// to match.
    static JsonObject NameEmbeddedNul() => NameShape(
        "embedded_nul",
        "ab\0cd",
        "The name carries U+0000 in the middle: the pin's copy stops at it and the rest of the allocation keeps its zero initialiser, so `Utils.StringToBytes` answers the six bytes `616200000000` (`stringtobytes embedded-nul -> len=6 hex=616200000000`). Copying every byte and appending one NUL gives `616200636400` — the same length, so the fields behind it still align, and a different body: `cd` where the pin writes the allocation's zeros.");

    /// The lone-U+0000 name: the counted length shrinks to 0, the helper's
    /// second empty return, and the field is zero bytes like the empty name's.
    static JsonObject NameLoneNul() => NameShape(
        "lone_nul",
        "\0",
        "The name is one U+0000. The counted length shrinks to 0, which is the helper's second empty return — the `nbytes == 0` test after the count — so the field goes out with a length of 0 like the empty name's and not the one-byte `00` the plain append writes. No `stringtobytes` row carries it: the Q616a rows that carry a U+0000 are `ab` plus a trailing one and `ab` plus an embedded one, and a lone U+0000 is the shape the review's fix named, measured here off the pinned handler's own ask.");

    /// Two trailing U+0000: the case that tells a counted length shrinking by
    /// the one apart from one trimming every trailing U+0000.
    static JsonObject NameTwoTrailingNuls() => NameShape(
        "two_trailing_nuls",
        "a\0\0",
        "The name is `a` plus two U+0000, and the counted length shrinks by the one the last character takes and not by both: the pinned ask carries the length `03` and the field `610000` — `a` and the allocation's two zeros — where a count trimming every trailing U+0000 would answer the two bytes `6100` under a length of `02`. This is the case that tells the two rules apart, and the pin's is the shrink by the one; the plain append would have answered the four bytes `61000000`.");

    #endregion

    #region The asset cases

    /// The eight asset cases, in the pin's own order of events: the request and
    /// its ask, the pieces and the completion, the short first datagram, the two
    /// orders of the update transaction, and the two wearables. Each opens its
    /// own world, so no case inherits another's xfer id, its stored asset or its
    /// inventory item, and the ids run on from the terrain document's because
    /// `Util.GetNextXferID` (Util.cs 691-700) is one process-wide counter seeded
    /// at 5000 (159).
    ///
    /// `Main` runs the terrain half first and these second for that reason, and
    /// the two documents are separate files because
    /// `crates/ferroan-scene/tests/xfer_upload_fixture.rs` asserts
    /// `observations.json` holds exactly nineteen cases.

    /// The upload begun with no inline data, and the ask it produces with every
    /// field of it. This is the case the Rust `UUID.Combine` port is measured
    /// against: the id the pin derived is the `RequestXfer`'s `vfile_id` here and
    /// the `AssetUploadComplete`'s `uuid` in the piece cases, and the document's
    /// `derived_asset_id` is a third reading of the same value computed the same
    /// way, so all three have to agree.
    static JsonObject UploadRequestAsksWithTheDerivedAssetId()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray
        {
            RequestStep(world, (sbyte)AssetType.Texture, Array.Empty<byte>(), true, false),
        };

        return Case(
            "upload_request_asks_with_the_derived_asset_id",
            "`HandleAssetUploadRequest` (LLClientView.cs 10334-10346) derives the asset id at 10340 as `UUID.Combine(request.AssetBlock.TransactionID, c.SecureSessionId)` — the transaction the viewer named, combined with the secure session the `LLClientView` constructor copied from `LoginInfo.SecureSession` at 534, which the document fixes to `session` — and raises `OnAssetUploadRequest` with that id, the request's own transaction id, the type, the data and the two flags. `AssetTransactionModule.NewClient` (95-99) had subscribed the handler, `HandleUDPUploadRequest` (233-276) passes the type gate at 241-246 for Texture with `tempFile` false and both further gates are skipped in this scene (`scene` above measures which and why), and 274-276 makes an uploader for the transaction and calls `StartUpload` (194-235). With no inline data 227's `m_asset.Data.Length > 2` is false, so 233 takes `RequestStartXfer` (237-246): 239 takes the process-wide id off `Util.GetNextXferID` and 245 sends the ask carrying that id, the request's type as `vfile_type`, the **derived** id as `vfile_id`, `file_path` 0 and an empty filename. The five fields are read off the pin's own `RequestXferPacket` because `SendXferRequest` (6047-6057) sets `Header.Zerocoded` at 6055. Nothing is stored and no `AssetUploadComplete` goes out: `m_uploadState` is Uploading (64-69) and the transfer is open.",
            steps);
    }

    /// The pieces, with the four bytes the pin strips and the last-packet bit.
    static JsonObject PiecesConfirmEachAndCompleteAtTheLastBit()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray
        {
            RequestStep(world, (sbyte)AssetType.Texture, Array.Empty<byte>(), true, false),
        };
        ulong id = world.Uploader().XferID;
        // Twelve bytes: the declared length the terrain handler reads and this
        // one drops without reading, then eight payload bytes.
        steps.Add(PacketStep(world, id, 1, First(8, 1, 2, 3, 4, 5, 6, 7, 8)));
        steps.Add(PacketStep(world, id, 2 | LastPacket, new byte[] { 9, 10 }));

        return Case(
            "pieces_confirm_each_and_complete_at_the_last_bit",
            "`HandleXferPacket` (138-179) is the whole of the piece path. 144 matches the id against the uploader's and takes nothing on a mismatch; inside the `lock (this)` at 146 the branch is chosen by what the asset already holds and not by the packet's number: 151's `m_asset.Data.Length > 1` appends, and the else at 158 strips the first four bytes when the payload is longer than four (160-163) and **assigns nothing** when it is not (164-165). So the first piece, twelve bytes, leaves the eight payload bytes; the second, two bytes, appends to those eight because the asset is then longer than one. 169 confirms every datagram that reached the id match, with the number the viewer sent, whatever happened to its bytes — so both are confirmed and the second confirm is on the wire beside the completion. 171's high bit then takes `SendCompleteMessage` (248-289): no create, update or task item is held, `m_asset.Local` is true because the request said `storeLocal`, so 271 calls `Store` on the derived id and 273 sends `AssetUploadComplete` with that id, the request's type and `Success` true. The transfer's own witness is `uploader.asset_bytes`, which reads 10 here; what that store call amounts to is `scene.store_local_path`, and `stored_asset` is what the connector holds afterwards.",
            steps);
    }

    /// The first and only datagram is four bytes long, which the pin stores as
    /// nothing at all and then reports as a success.
    static JsonObject ShortFirstDatagramStoresNothing()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray
        {
            RequestStep(world, (sbyte)AssetType.Texture, Array.Empty<byte>(), true, false),
        };
        ulong id = world.Uploader().XferID;
        steps.Add(PacketStep(world, id, 1 | LastPacket, new byte[] { 0xde, 0xad, 0xbe, 0xef }));

        return Case(
            "short_first_datagram_stores_nothing",
            "The first and only datagram carries four bytes. 151's `m_asset.Data.Length > 1` is false on the empty array `StartUpload` 221 assigned, and 160's `dataLength > 4` is false as well, so the else branch at 158 has nothing to strip and assigns nothing: `m_asset.Data` stays empty. The confirm at 169 still goes out and 171's high bit still takes `SendCompleteMessage`, which at 271 calls `Store` on the derived id because `m_asset.Local` is true and at 273 reports `Success` true — an upload that succeeded on no data at all. `uploader.asset_bytes` reads 0, and that is the witness: what the store call amounts to is `scene.store_local_path`. Ferroan reproduces this and a reader will ask why a four-byte first packet is not the declared length the terrain handler reads at EstateTerrainXferHandler.cs 114-119: the two handlers are different code, only the terrain one reads a header, and the asset handler's `dataLength > 4` test at 160 is the only place a short first packet is treated differently at all.",
            steps);
    }

    /// The update transaction arriving after the upload is over, which is the
    /// order a viewer that finishes the transfer first produces.
    static JsonObject UpdateTransactionAfterTheUploadCompleted()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray { StoreStep(world, Shirt(OldAsset)) };
        steps.Add(RequestStep(world, (sbyte)AssetType.Clothing, Array.Empty<byte>(), true, false));
        ulong id = world.Uploader().XferID;
        (byte[] head, byte[] tail) = ClothingPieces(DefaultTexture);
        steps.Add(PacketStep(world, id, 1, head));
        steps.Add(PacketStep(world, id, 2 | LastPacket, tail));
        // Kept before the update, which is the step that removes it (440).
        world.Keep();
        steps.Add(world.ValidateAssetsProbe(DefaultTexture));
        steps.Add(UpdateStep(world, Shirt(OldAsset)));

        return Case(
            "update_transaction_after_the_upload_completed",
            "The wearable is in the inventory service under `old_asset` before the flow starts, because Scene.Inventory.cs 1027 reads the item and the whole of `UpdateInventoryItem` (1016-1166) sits inside `if (item is not null)` at 1028, the else at 1160-1165 only logging that it was not found. The request is `AssetType.Clothing`, which the type gate at 241-246 does not admit, so both gates are skipped and the uploader is made as usual. The two pieces carry the pin's own default texture and complete the transfer, and at that point `SendCompleteMessage` 262-264 finds no item held, so it stores the asset and sends `AssetUploadComplete` and the uploader stays in `XferUploaders` with `m_uploadState` Complete. The update then arrives: Scene.Inventory.cs 1144-1147 sees a transaction id and calls `HandleItemUpdateFromTransaction` (AssetTransactionModule.cs 185-195), `AgentAssetTransactions.RequestUpdateInventoryItem` (AgentAssetsTransactions.cs 189-206) finds the existing uploader and fetches the old asset at 196-203 — nothing, because the wire block carries no asset id and the stored one is `old_asset`, for which `LocalAssetServiceConnector.Get` (139-164) answers null: its cache arm at 142-146 is skipped because `scene.asset_cache` measures null, and `m_AssetService.Get` at 150 finds nothing — and `AssetXferUploader.RequestUpdateInventoryItem` (341-389) takes 361's `m_uploadState == UploadState.Complete` branch and returns `CompleteItemUpdate(item)` at 363. That runs `ValidateAssets` (423), gets a non-zero `0x7fffffff`, and at 431-441 calls `Store` on the asset (433), repoints the item to the derived id (436), writes it (437), sends `UpdateCreateInventoryItem` with the transaction id and **callback id 0** (439), removes the uploader (440) and fires `TriggerOnNewInventoryItemUploadComplete` (441). The item's `asset_id` is `old_asset` before the update and the derived id after it, and the probe's `default_textures_contain` is the reason `ValidateAssets` did not ask anyone.",
            steps);
    }

    /// The same transaction arriving while the transfer is still running, which
    /// is the order a viewer that names the item first produces.
    static JsonObject UpdateTransactionWhileTheUploadIsStillRunning()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray { StoreStep(world, Shirt(OldAsset)) };
        steps.Add(RequestStep(world, (sbyte)AssetType.Clothing, Array.Empty<byte>(), true, false));
        ulong id = world.Uploader().XferID;
        // The update arrives before any piece, so the transfer is still open.
        steps.Add(UpdateStep(world, Shirt(OldAsset)));
        (byte[] head, byte[] tail) = ClothingPieces(DefaultTexture);
        steps.Add(PacketStep(world, id, 1, head));
        steps.Add(PacketStep(world, id, 2 | LastPacket, tail));

        return Case(
            "update_transaction_while_the_upload_is_still_running",
            "`AssetXferUploader.RequestUpdateInventoryItem` (341-389) does not wait for the transfer. 361's test is false while `m_uploadState` is Uploading, so 368-375 runs instead: the comment at 370-372 names the race it exists for — the appearance module retrieving the item to set its asset id in the `AvatarAppearance` structure — and 373-374 repoint the item to the derived id and write it **straight away**, before a single byte of the asset has arrived. 382-383 then hold the item for later and 388 returns true, so nothing goes on the wire at this step and the step's `sent` is empty while `state.item.asset_id` is already the derived id. The reply comes only when the transfer finishes: the last piece takes 171, `SendCompleteMessage` 262-264 finds `m_updateItem` set and calls `CompleteItemUpdate` (417-445), which validates, stores, repoints and writes again and sends `UpdateCreateInventoryItem` at 439 with the transaction id and callback id 0. The two `UpdateItem` calls are why the item is written twice and why the second write is the one the fixture records as final.",
            steps);
    }

    /// A wearable whose referenced texture the agent does not hold. The refusal
    /// the brief names cannot fire in this harness, so the case records the
    /// refusal's preconditions, what the pin does instead, and the measurements
    /// that say why — and the alert text itself sits under `refusal_branch` in
    /// the document, marked as cited and not measured.
    static JsonObject WearableTextureTheAgentDoesNotHold()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray { StoreStep(world, Shirt(OldAsset)) };
        steps.Add(RequestStep(world, (sbyte)AssetType.Clothing, Array.Empty<byte>(), true, false));
        ulong id = world.Uploader().XferID;
        (byte[] head, byte[] tail) = ClothingPieces(StrangersTexture);
        steps.Add(PacketStep(world, id, 1, head));
        steps.Add(PacketStep(world, id, 2 | LastPacket, tail));
        world.Keep();
        steps.Add(world.ValidateAssetsProbe(StrangersTexture));
        steps.Add(UpdateStep(world, Shirt(OldAsset)));

        return Case(
            "wearable_texture_the_agent_does_not_hold",
            "The wearable's asset data names a texture in nobody's `defaultIDs` (40-54) and not the zero id, so 595-599 does not short-circuit and 602 asks the inventory service for it under the resident's id — the lookup the refusal at 604-620 turns on. In this scene that lookup does not answer. `scene.get_asset_permissions` measures it: the inventory service is SceneHelpers.cs 255-267's `LocalInventoryServicesConnector` over `XInventoryService` with `StorageProvider` OpenSim.Tests.Common.dll, and `TestXInventoryDataPlugin.GetAssetPermissions` (190) is `throw new NotImplementedException()`. The per-line catch at 630-633 swallows it, `textures--` at 627 is skipped, `retPerms` keeps the `0x7fffffff` 548 gave it and the `return 0` at 620 is never reached, so `CompleteItemUpdate` 423 takes the else branch at 431 and the viewer gets the reply rather than the alert at 426-429. The probe's `validate_assets_returned` is the measurement of that, and `is_zero` is false. Two further doors are shut and are recorded rather than argued: the library escape at 613-616 asks `IsLibraryTexture`, whose instance overload (525-530) reads `m_Scene?.LibraryService?.LibraryRootFolder?.Owner ?? UUID.Zero` at 528 and hands it to the static rule at 537-544, which returns false on `libraryOwner.IsZero()` at 539 — `scene.library_service` measures null here, and the pin's own test `a_region_with_no_library_changes_nothing` (LibraryTextureInWearableTests.cs 83-92) states that rule — and even a reached refusal would send no bulk update, because `SendBulkUpdateInventoryItem` (LLClientView.cs 2855-2860) goes through `eq?.` on a scene with no `IEventQueue` (`scene.event_queue_module` measures null). The pin's own test for this area drives only the static overload, all four of its facts at 52-92 passing the two lookups in, and `AssetXferUploader.cs` says why at 533-534: 'with the two lookups injected so it is a plain unit test: no Scene, no inventory service'.",
            steps);
    }

    /// The passing side, with the texture taken from the pin's own `defaultIDs`
    /// rather than from a grid's library, so the case does not depend on library
    /// contents.
    static JsonObject WearableDefaultTextureIsAccepted()
    {
        using AssetWorld world = AssetWorld.Open();
        var steps = new JsonArray { StoreStep(world, Shirt(OldAsset)) };
        steps.Add(RequestStep(world, (sbyte)AssetType.Clothing, Array.Empty<byte>(), true, false));
        ulong id = world.Uploader().XferID;
        (byte[] head, byte[] tail) = ClothingPieces(DefaultTexture);
        steps.Add(PacketStep(world, id, 1, head));
        steps.Add(PacketStep(world, id, 2 | LastPacket, tail));
        world.Keep();
        steps.Add(world.ValidateAssetsProbe(DefaultTexture));
        steps.Add(UpdateStep(world, Shirt(OldAsset)));

        return Case(
            "wearable_default_texture_is_accepted",
            "The same flow as `wearable_texture_the_agent_does_not_hold` with the texture taken from the pin's own `defaultIDs` list (40-54), whose first entry is the viewer's notion of the default blank. 595's `defaultIDs.Contains(tx)` is then true and 598's `continue` skips both the permissions lookup at 602 and the `textures--` at 627, so `ValidateAssets` returns `0x7fffffff` without asking the inventory service anything at all — which is what makes this side reachable in a harness whose `GetAssetPermissions` throws, and why the brief's contrast is drawn here rather than against a library texture. The probe reads `default_textures_contain` off the live uploader's own list rather than off a transcription, and `validate_assets_returned` is the number `CompleteItemUpdate` 423 got. The reply goes out at 439 with the transaction id and callback id 0.",
            steps);
    }

    /// The request that carries its data inline, which is the only one of the
    /// eight that reaches `SendCompleteMessage` without a transfer at all.
    static JsonObject InlineDataCompletesAtOnce()
    {
        using AssetWorld world = AssetWorld.Open();
        byte[] inline = { 1, 2, 3, 4, 5, 6, 7, 8 };
        var steps = new JsonArray
        {
            RequestStep(world, (sbyte)AssetType.Texture, inline, true, false),
        };

        return Case(
            "inline_data_completes_at_once",
            "`StartUpload` 227's `m_asset.Data.Length > 2` is true for eight inline bytes, so 229 calls `SendCompleteMessage` inside the request itself and 233's `RequestStartXfer` never runs. The uploader therefore keeps the xfer id 0 `RequestStartXfer` 239 would have given it, **no `RequestXfer` goes out**, and `m_uploadState` is Complete by the time the request returns — which is why the step's reply reads `completed` and not `asked`, and why the step's `sent` holds one datagram and that datagram is the `AssetUploadComplete` and not an ask. 254 sets Complete, 262-268 finds no item held, 271 calls `Store` on the derived id and 273 reports that id with the request's type and `Success` true. `uploader.asset_bytes` reads the eight inline bytes, which is the witness that 221 assigned them and 229 ran before the request returned. This is the shape a notecard or a task-item save takes, and `AssetTransactionModule.cs` 197-205 names it at 201-203: 'a notecard in a prim is saved. The data is sent up through a single AssetUploadRequest'. It is the one path through the module that needs no `SendXferPacket` at all.",
            steps);
    }

    #endregion
}