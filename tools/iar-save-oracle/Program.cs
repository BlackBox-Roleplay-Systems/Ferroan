// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The IAR save oracle records what the pinned InventoryArchiverModule does with
// `save iar`, case by case, into fixtures/iar-save/save.json.
//
// Every save case runs the whole console command through the module's handler
// against a real scene, in a working directory of its own, and records: the log
// lines, the saved event's succeeded flag and both counts and its exception, the
// file the command wrote, and that file read back with the pinned
// TarArchiveReader — every member's path, entry type, declared size, body and
// SHA-256 — plus the whole tar stream's SHA-256 and the gzip file's own. The
// control file is the first member, so its text is recorded once, as that
// member's body.
//
// Two further observations ride along. The tar stream's members are recorded, so
// the port can compare its own stream against the pin's member for member. And
// each case that wrote an archive is loaded straight back into a second user's
// tree through the same handler, which records the tree the pin places from the
// archive it wrote. That is the pin's own bytes on both sides of the round trip;
// the `crosscheck` action below is the other half of the row's clause, loading an
// archive Ferroan wrote through the same handler and recording the tree it places,
// which `cargo xtask iar-save crosscheck` compares with the recorded round trip.
//
// Q685 (row P5.68a) added the asset half: the scene's asset service is replaced
// with a scripted one through the cached `Scene.m_AssetService` field — the same
// installation the OAR save oracle uses — so the gatherer's fetches and the
// `--skipbadassets` pre-check read rows the cases seed, and a case's `seed`
// section carries its assets beside its accounts, folders and items. The asset
// service answers `null` for a key it does not hold, which is how the cases that
// leave an item's asset unseeded record the missing-asset paths, and the round
// trip's `Store` is a no-op, so what a load stores changes no later case.
//
// The grammar cases do not save. Each line runs twice: once through the
// handler's own NDesk.Options registrations copied verbatim from
// InventoryArchiverModule.cs 439-458, so what the pinned parse answers — the
// positional list, the dictionary the delegates fill and any exception — is
// recorded rather than derived, and once through HandleSaveInvConsoleCommand
// itself in a directory of its own, so what the command wrote is recorded. The
// two runs must agree on the exception and on the file; a case where they
// disagree means the verbatim copy has drifted from the handler, and the oracle
// refuses the recording over it.
//
// Usage: IarSaveOracle <generate|verify> <fixture-dir> --revision <sha>
//        IarSaveOracle crosscheck <archives-dir> <loaded-json>

using System.Globalization;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Logging.Abstractions;
using NDesk.Options;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Serialization;
using OpenSim.Region.CoreModules.Avatar.Inventory.Archiver;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
// Both OpenMetaverse and OpenSim.Framework define a PermissionMask, so the name
// is ambiguous unless it is resolved; the pin's own archiver file carries the
// same alias at InventoryArchiveWriteRequest.cs 39, and CanUserArchiveObject
// 331-333 reads the OpenSim.Framework one.
using PermissionMask = OpenSim.Framework.PermissionMask;

string action = args.Length > 0 ? args[0] : "";
bool crosscheck = action == "crosscheck";
if (crosscheck ? args.Length != 3 : args.Length != 4 || args[2] != "--revision")
{
    Console.Error.WriteLine("usage: IarSaveOracle <generate|verify> <fixture-dir> --revision <sha>");
    Console.Error.WriteLine("       IarSaveOracle crosscheck <archives-dir> <loaded-json>");
    return 2;
}

if (!crosscheck && action != "generate" && action != "verify")
{
    Console.Error.WriteLine("action must be generate, verify or crosscheck");
    return 2;
}

string fixtureDir = crosscheck ? "" : args[1];
string revision = crosscheck ? "" : args[3];

var enUs = CultureInfo.GetCultureInfo("en-US");
CultureInfo.CurrentCulture = enUs;
CultureInfo.CurrentUICulture = enUs;
CultureInfo.DefaultThreadCurrentCulture = enUs;
CultureInfo.DefaultThreadCurrentUICulture = enUs;

// SceneHelpers loads service plugins by a relative filename, so the working
// directory has to be the one that holds those assemblies while the scene
// starts; each case then resolves its archive name against a directory of its
// own and restores this one afterwards.
string baseDirectory = AppContext.BaseDirectory;
Directory.SetCurrentDirectory(baseDirectory);

string scratch = Path.Combine(Path.GetTempPath(), "ferroan-iar-save-oracle");
if (Directory.Exists(scratch))
    Directory.Delete(scratch, recursive: true);
Directory.CreateDirectory(scratch);

var oracle = new Oracle(scratch);
if (crosscheck)
{
    var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
    JsonArray loaded = oracle.Crosscheck(args[1]);
    File.WriteAllText(
        args[2],
        loaded.ToJsonString(new JsonSerializerOptions { WriteIndented = true }),
        utf8);
    Console.WriteLine($"iar save crosscheck: {loaded.Count} archives loaded");
    return 0;
}
JsonObject document = oracle.Run(revision);

string text = document.ToJsonString(new JsonSerializerOptions { WriteIndented = true });
string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text))).ToLowerInvariant();
int caseCount = document["cases"]?.AsArray().Count ?? 0;
int grammarCount = document["grammar"]?.AsArray().Count ?? 0;

Directory.CreateDirectory(fixtureDir);
string jsonPath = Path.Combine(fixtureDir, "save.json");
string digestPath = Path.Combine(fixtureDir, "digest.txt");
if (action == "generate")
{
    var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
    File.WriteAllText(jsonPath, text, utf8);
    File.WriteAllText(digestPath, digest + "\n", utf8);
    Console.WriteLine($"iar save: {caseCount} cases {grammarCount} grammar {digest}");
    return 0;
}

string gotText = File.ReadAllText(jsonPath);
string gotDigest = File.ReadAllText(digestPath).Trim();
if (gotText == text && gotDigest == digest)
{
    Console.WriteLine($"iar save: {caseCount} cases {grammarCount} grammar {digest}");
    return 0;
}

Console.Error.WriteLine("iar save fixture mismatch");
Console.Error.WriteLine($"digest file {gotDigest}");
Console.Error.WriteLine($"digest run  {digest}");
if (gotText != text)
{
    string[] gotLines = gotText.Split('\n');
    string[] wantLines = text.Split('\n');
    int shared = Math.Min(gotLines.Length, wantLines.Length);
    for (int line = 0; line < shared; line++)
    {
        if (gotLines[line] != wantLines[line])
        {
            Console.Error.WriteLine($"first difference at line {line + 1}:");
            Console.Error.WriteLine($"  file  {gotLines[line]}");
            Console.Error.WriteLine($"  run   {wantLines[line]}");
            break;
        }
    }
    Console.Error.WriteLine($"file lines {gotLines.Length}, run lines {wantLines.Length}");
}
return 1;

/// <summary>
/// The files this recording rests on, named in the fixture so a copy from
/// another oracle, or a regeneration at a stale revision, fails the port's own
/// header check rather than passing every case below it.
/// </summary>
static class SourceList
{
    public static string[] All() =>
    [
        "Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiverModule.cs",
        "Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiveWriteRequest.cs",
        "Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiveUtils.cs",
        "Source/OpenSim.Region.CoreModules/World/Archiver/AssetsRequest.cs",
        "Source/OpenSim.Region.CoreModules/World/Archiver/AssetsArchiver.cs",
        "Source/OpenSim.Framework.Serialization/External/UserInventoryItemSerializer.cs",
        "Source/OpenSim.Framework.Serialization/TarArchiveWriter.cs",
        "Source/OpenSim.Framework.Serialization/TarArchiveReader.cs",
        "Source/OpenSim.Framework.Serialization/ArchiveConstants.cs",
        "Source/OpenSim.Framework.Serialization/External/OspResolver.cs",
        "Source/OpenSim.Framework.Serialization/External/ExternalRepresentationUtils.cs",
        "Source/OpenSim.Framework/InventoryItemBase.cs",
        "Source/OpenSim.Framework/AssetBase.cs",
        "Source/OpenSim.Framework/Util.cs",
        "Source/OpenSim.Framework/SLUtil.cs",
        "Source/OpenSim.Region.Framework/Scenes/UuidGatherer.cs",
        "Library/NDesk.Options.dll",
    ];
}

sealed class AccountSpec
{
    public required UUID Id;
    public required string First;
    public required string Last;
    public required string Password;
}

sealed class FolderSpec
{
    public required UUID Id;
    public required UUID Owner;
    public required string Name;
    public short Type = -1;
    public UUID Parent = UUID.Zero;
    public ushort Version = 1;
}

/// <summary>
/// One seeded item. The creation date is a fixed constant so the saved archive
/// is byte-identical between runs, as the load oracle's seed is.
/// </summary>
sealed class SeedItemSpec
{
    public required UUID Id;
    public required UUID Folder;
    public required UUID Owner;
    public required string Name;
    public UUID AssetId = UUID.Zero;
    public int AssetType = 1;
    public int InvType = 1;
    public string CreatorId = "";
    public string CreatorData = "";
    public string Description = "";
    public uint BasePermissions;
    public uint CurrentPermissions;
    public uint EveryOnePermissions;
    public uint NextPermissions;
    public byte SaleType;
    public int SalePrice;
    public uint Flags;
    public UUID GroupId = UUID.Zero;
    public bool GroupOwned;
    public int CreationDate = 1700000000;
}

/// <summary>
/// One seeded asset: the row the scripted asset service answers with (Q685).
/// The data stays small and ASCII so the member body the fixture records as UTF-8
/// text is the bytes themselves, and the fixture carries it as lowercase hex.
/// </summary>
sealed class AssetSpec
{
    public required UUID Id;
    public sbyte Type;
    public byte[] Data = [];
}

sealed class CaseSpec
{
    public required string Name;
    /// <summary>The account whose tree is saved.</summary>
    public required UUID Source;
    public required List<AccountSpec> Accounts;
    public List<FolderSpec> Folders = new();
    public List<SeedItemSpec> Items = new();
    public List<AssetSpec> Assets = new();
    /// <summary>The full argv, "save" and "iar" included.</summary>
    public required string[] Command;
    /// <summary>The second user the round trip loads into.</summary>
    public UUID Target = UUID.Zero;
    public List<FolderSpec> TargetFolders = new();
    public string RoundTripPath = "";
    /// <summary>false skips the round trip, for a case that writes no archive.</summary>
    public bool RoundTrip = true;
}

static class Ids
{
    public static UUID Account(int n, int slot = 0) =>
        new($"00000000-0000-4000-8000-{n:x8}{slot:x4}");
    public static UUID Folder(int n, int slot) =>
        new($"00000000-0000-4000-8001-{n:x8}{slot:x4}");
    public static UUID Item(int n, int slot) =>
        new($"33333333-4444-4555-8666-{n:x8}{slot:x4}");
    public static UUID Asset(int n, int slot) =>
        new($"44444444-4444-4444-8444-{n:x8}{slot:x4}");
}

sealed class Oracle
{
    readonly string scratch;
    readonly string baseDirectory;
    readonly Scene scene;
    readonly LogRecorder logs = new();
    readonly ScriptedAssets assets = new();

    /// <summary>
    /// The cached <c>Scene.m_AssetService</c> field the asset service property
    /// reads through, found by walking the type hierarchy (Scene.cs 335, 609-623).
    /// The IAR writer reads that property twice — to build the gatherer at
    /// <c>InventoryArchiveWriteRequest.cs</c> 132 and to hand the fetch its
    /// service at 480 — and the property resolves <c>RequestModuleInterface</c>
    /// only while the field is null and then caches what it found, so replacing
    /// the module interface alone would leave both querying the connector
    /// <c>SceneHelpers</c> registered. A rename in the reference turns the run
    /// red here rather than silently recording the connector's answers.
    /// The same installation the OAR save oracle uses.
    /// </summary>
    static readonly FieldInfo AssetServiceField = FindAssetServiceField();

    static FieldInfo FindAssetServiceField()
    {
        for (Type type = typeof(Scene); type != null; type = type.BaseType)
        {
            FieldInfo field = type.GetField(
                "m_AssetService", BindingFlags.Instance | BindingFlags.NonPublic);
            if (field != null)
            {
                return field;
            }
        }
        throw new InvalidOperationException("Scene has no m_AssetService field to set");
    }

    public IarSaveModule Module { get; }
    SavedEvent lastSaved;
    LoadedEvent lastLoaded;

    public Oracle(string scratch)
    {
        this.scratch = scratch;
        baseDirectory = Directory.GetCurrentDirectory();
        LoggerProvider.LoggerFactory = logs;
        var config = new IniConfigSource();
        config.AddConfig("Modules");
        config.Configs["Modules"].Set("UserManagementModule", "BasicUserManagementModule");
        var helpers = new SceneHelpers();
        scene = helpers.SetupScene("IarSave", UUID.Random(), 256, 256, config);
        Module = new IarSaveModule();
        SceneHelpers.SetupSceneModules(scene, config, Module);
        scene.SetModuleInterfaces();
        // Q685: the scripted asset service replaces the scene's own, both through
        // the module interface and through the cached field the property reads.
        scene.RegisterModuleInterface<IAssetService>(assets);
        AssetServiceField.SetValue(scene, assets);
        Module.OnInventoryArchiveSaved += RecordSaved;
        Module.OnInventoryArchiveLoaded += RecordLoaded;
    }

    void RecordSaved(UUID id, bool succeeded, UserAccount userInfo, string invPath,
        Stream saveStream, Exception reportedException, int saveCount, int filterCount) =>
        lastSaved = new SavedEvent
        {
            Succeeded = succeeded,
            SaveCount = saveCount,
            FilterCount = filterCount,
            Exception = reportedException?.Message,
            ExceptionType = reportedException?.GetType().FullName,
        };

    void RecordLoaded(UUID id, bool succeeded, UserAccount userInfo, string invPath,
        Stream loadStream, Exception reportedException, int loadCount) =>
        lastLoaded = new LoadedEvent
        {
            Succeeded = succeeded,
            LoadCount = loadCount,
            Exception = reportedException?.Message,
            ExceptionType = reportedException?.GetType().FullName,
        };

    public JsonObject Run(string revision)
    {
        var sources = new JsonArray();
        foreach (string source in SourceList.All())
            sources.Add(source);
        var document = new JsonObject
        {
            ["revision"] = revision,
            ["sources"] = sources,
        };
        var cases = new JsonArray();
        foreach (CaseSpec spec in Cases.SaveCases())
        {
            Progress($"case {spec.Name}");
            cases.Add(RunCase(spec));
            Progress($"case {spec.Name} done");
        }
        document["cases"] = cases;
        // The grammar lines parse and then run the handler, so they need a tree
        // of their own: the scene is shared by the whole run and the last case
        // left an account with no root folder in it.
        CaseSpec grammarSeed = Cases.GrammarSeed();
        Seed(grammarSeed.Accounts, grammarSeed.Folders, grammarSeed.Items);
        var grammar = new JsonArray();
        foreach ((string name, string[] argv) in Cases.GrammarLines())
        {
            Progress($"grammar {name}");
            grammar.Add(RunGrammar(name, argv));
            Progress($"grammar {name} done");
        }
        document["grammar"] = grammar;
        return document;
    }

    void Seed(
        List<AccountSpec> accounts,
        List<FolderSpec> folders,
        List<SeedItemSpec> items,
        List<AssetSpec> assets = null)
    {
        foreach (AccountSpec account in accounts)
        {
            var ua = new UserAccount(account.Id) { FirstName = account.First, LastName = account.Last };
            ua.ServiceURLs = new Dictionary<string, object>();
            scene.UserAccountService.StoreUserAccount(ua);
            scene.AuthenticationService.SetPassword(account.Id, account.Password);
        }
        foreach (FolderSpec folder in folders)
        {
            if (!scene.InventoryService.AddFolder(ToFolder(folder)))
                throw new InvalidOperationException($"seeding folder {folder.Name} was refused");
        }
        foreach (SeedItemSpec item in items)
        {
            if (!scene.InventoryService.AddItem(ToItem(item)))
                throw new InvalidOperationException($"seeding item {item.Name} was refused");
        }
        // Q685: the asset rows the gatherer's fetches and the `--skipbadassets`
        // pre-check answer with. An id a case does not seed here is the pin's
        // null asset, which is what the missing-asset cases record.
        foreach (AssetSpec asset in assets ?? [])
            this.assets.Seed(asset.Id, asset.Type, asset.Data);
    }

    JsonObject RunCase(CaseSpec spec)
    {
        Seed(spec.Accounts, spec.Folders, spec.Items, spec.Assets);
        string dir = CaseDirectory(spec.Name);

        lastSaved = null;
        lastLoaded = null;
        logs.Clear();
        string thrown;
        // The handler receives the whole line, command words included: the pin's
        // `mainParams.Count < 6` counts `save` and `iar` as positions 0 and 1.
        string file = InDirectory(dir, () => Module.RunSaveInv("Archiving", spec.Command), out thrown);

        var json = new JsonObject
        {
            ["name"] = spec.Name,
            ["command"] = ArrayNode(spec.Command),
            ["source"] = spec.Source.ToString(),
            ["seed"] = SeedNode(spec),
            ["thrown"] = thrown,
            ["logs"] = logs.JsonRows(),
            ["event"] = SavedNode(lastSaved),
            ["file"] = file,
        };

        if (file != null)
        {
            byte[] raw = File.ReadAllBytes(Path.Combine(dir, file));
            json["gzip_sha256"] = Sha256(raw);
            // A request that throws before it writes a member still leaves the
            // constructor's `FileMode.Create` file behind, and closing the gzip
            // stream over nothing leaves a container with no tar inside it.
            byte[] tar = raw.Length == 0 ? [] : Ungzip(raw);
            json["tar_sha256"] = Sha256(tar);
            json["members"] = Members(tar);
            if (spec.RoundTrip)
                json["round_trip"] = RoundTrip(spec, dir, file);
        }
        if (json["round_trip"] is null)
            json["round_trip"] = null;
        return json;
    }

    /// <summary>
    /// The round trip: the archive the case just saved is loaded into a second
    /// user's tree through the same handler, in the same directory, and the tree
    /// the pin places is recorded in the canonical dump order — the root, its
    /// items, then each child folder's dump.
    /// </summary>
    JsonObject RoundTrip(CaseSpec spec, string dir, string file)
    {
        AccountSpec target = spec.Accounts.First(a => a.Id == spec.Target);
        Seed(
            [new AccountSpec { Id = target.Id, First = target.First, Last = target.Last, Password = target.Password }],
            spec.TargetFolders,
            []);
        lastLoaded = null;
        logs.Clear();
        string thrown;
        string[] argv = ["load", "iar", target.First, target.Last, spec.RoundTripPath, target.Password, file];
        InDirectory(dir, () => Module.RunLoadInv("Archiving", argv), out thrown);
        return new JsonObject
        {
            ["command"] = ArrayNode(argv),
            ["logs"] = logs.JsonRows(),
            ["event"] = LoadedNode(lastLoaded),
            ["thrown"] = thrown,
            ["tree"] = DumpTree(spec.Target, spec),
        };
    }

    /// <summary>
    /// The other half of the row's closing clause: an archive Ferroan wrote,
    /// loaded through the pin's own `load iar`, and the tree the pin places from
    /// it. The manifest names each archive and the file name the save gave it, so
    /// the load's log lines carry the same name the fixture's recorded round trip
    /// does and the two compare line for line. A case the manifest does not list
    /// is not loaded; the port writes only the cases that saved an archive.
    /// </summary>
    public JsonArray Crosscheck(string archivesDir)
    {
        string manifest = File.ReadAllText(Path.Combine(archivesDir, "manifest.json"));
        var rows = new JsonArray();
        foreach (JsonNode node in JsonNode.Parse(manifest)!.AsArray())
        {
            JsonObject entry = node!.AsObject();
            string name = entry["case"]!.GetValue<string>();
            string file = entry["file"]!.GetValue<string>();
            CaseSpec spec = Cases.SaveCases().First(c => c.Name == name);
            string source = Path.Combine(archivesDir, file);
            if (!File.Exists(source))
                throw new InvalidOperationException(
                    $"crosscheck {name}: the port did not write {file}");

            string dir = Path.Combine(scratch, "crosscheck", name);
            if (Directory.Exists(dir))
                Directory.Delete(dir, recursive: true);
            Directory.CreateDirectory(dir);
            File.Copy(source, Path.Combine(dir, file));

            AccountSpec target = spec.Accounts.First(a => a.Id == spec.Target);
            // Both of the case's accounts, not only the target's: the archive's
            // `CreatorUUID` is an OSPA, and the loader resolves it by name against
            // this scene. Seeding only the target leaves the creator unresolved and
            // the placed item falls back to its owner, which is a property of the
            // scene and not of the archive. Storing them here, immediately before
            // the load, is what makes the resolution match the round trip the
            // fixture recorded, where the case's own accounts were the last stored.
            Seed(spec.Accounts, spec.TargetFolders, []);
            lastLoaded = null;
            logs.Clear();
            string thrown;
            string[] argv =
                ["load", "iar", target.First, target.Last, spec.RoundTripPath, target.Password, file];
            InDirectory(dir, () => Module.RunLoadInv("Archiving", argv), out thrown);
            rows.Add(new JsonObject
            {
                ["name"] = name,
                ["archive"] = file,
                ["thrown"] = thrown,
                ["logs"] = logs.JsonRows(),
                ["event"] = LoadedNode(lastLoaded),
                ["tree"] = DumpTree(spec.Target, spec),
            });
        }
        return rows;
    }

    /// <summary>
    /// A case's own empty directory, which the command resolves its archive name
    /// against.
    /// </summary>
    string CaseDirectory(string name)
    {
        string dir = Path.Combine(scratch, "cases", name);
        if (Directory.Exists(dir))
            Directory.Delete(dir, recursive: true);
        return Directory.CreateDirectory(dir).FullName;
    }

    /// <summary>
    /// Run one action with the working directory set to <paramref name="dir"/>,
    /// answer the one file that appeared there, and restore the directory the
    /// scene started in. The name is not guessed from argv: an option can resolve
    /// the path to something else, and a case that writes nothing answers null.
    /// </summary>
    string InDirectory(string dir, Action run, out string thrown)
    {
        thrown = null;
        string previous = Directory.GetCurrentDirectory();
        try
        {
            Directory.SetCurrentDirectory(dir);
            run();
        }
        catch (Exception e)
        {
            thrown = e.GetType().FullName + ": " + e.Message;
        }
        finally
        {
            Directory.SetCurrentDirectory(previous);
        }
        string[] written = Directory.GetFiles(dir);
        if (written.Length == 0)
            return null;
        if (written.Length > 1)
            throw new InvalidOperationException(
                $"the command wrote {written.Length} files into {dir}: {string.Join(", ", written)}");
        return Path.GetFileName(written[0]);
    }

    static JsonObject SavedNode(SavedEvent saved) =>
        saved == null
            ? null
            : new JsonObject
            {
                ["succeeded"] = saved.Succeeded,
                ["save_count"] = saved.SaveCount,
                ["filter_count"] = saved.FilterCount,
                ["exception"] = saved.Exception,
                ["exception_type"] = saved.ExceptionType,
            };

    static JsonObject LoadedNode(LoadedEvent loaded) =>
        loaded == null
            ? null
            : new JsonObject
            {
                ["succeeded"] = loaded.Succeeded,
                ["load_count"] = loaded.LoadCount,
                ["exception"] = loaded.Exception,
                ["exception_type"] = loaded.ExceptionType,
            };

    /// <summary>The members of the tar stream, in order, with their bodies.</summary>
    static JsonArray Members(byte[] tar)
    {
        var members = new JsonArray();
        using var stream = new MemoryStream(tar, writable: false);
        var reader = new TarArchiveReader(stream);
        while (true)
        {
            byte[] body;
            string path;
            TarArchiveReader.TarEntryType kind;
            try
            {
                body = reader.ReadEntry(out path, out kind);
            }
            catch (Exception)
            {
                // A header the reader cannot finish ends the list.
                break;
            }
            if (body == null)
            {
                // ReadEntry answers null at the end of the archive rather than
                // throwing, and answers it for every later call as well, so a
                // loop that waits for an exception spins here.
                break;
            }
            members.Add(new JsonObject
            {
                ["path"] = path,
                ["kind"] = kind.ToString(),
                ["size"] = body.Length,
                ["body"] = Encoding.UTF8.GetString(body),
                ["sha256"] = Sha256(body),
            });
        }
        reader.Close();
        return members;
    }

    /// <summary>
    /// The canonical tree dump of one user's inventory: the root folder, its
    /// items in storage order, then each child folder's dump. The same order the
    /// load oracle records, so a placed tree compares the same way on both.
    /// </summary>
    JsonArray DumpTree(UUID user, CaseSpec spec)
    {
        var rows = new JsonArray();
        InventoryFolderBase root = scene.InventoryService.GetRootFolder(user);
        if (root != null)
            DumpFolder(root, rows);
        // The ids the load mints are random, so the record folds them the way the
        // load oracle does: a seeded id stays literal and a minted one reads
        // <uuid:N> in first-appearance order, on both sides of every comparison.
        // Without this the fixture differs on every run and `verify` can never
        // pass.
        var tokenizer = new Tokenizer(SeedIds(spec));
        foreach (JsonNode row in rows)
            FoldRow((JsonObject)row, tokenizer);
        return rows;
    }

    static List<string> SeedIds(CaseSpec spec)
    {
        var ids = new List<string>();
        foreach (AccountSpec account in spec.Accounts)
            ids.Add(account.Id.ToString());
        foreach (FolderSpec folder in spec.Folders.Concat(spec.TargetFolders))
            ids.Add(folder.Id.ToString());
        return ids;
    }

    static void FoldRow(JsonObject row, Tokenizer tokenizer)
    {
        row["id"] = JsonValue.Create(tokenizer.Fold(row["id"]!.GetValue<string>()));
        switch (row["kind"]!.GetValue<string>())
        {
            case "folder":
                row["parent"] = JsonValue.Create(tokenizer.Fold(row["parent"]!.GetValue<string>()));
                break;
            case "item":
                row["folder"] = JsonValue.Create(tokenizer.Fold(row["folder"]!.GetValue<string>()));
                // Only a link item's asset id is the remapped target id the load
                // minted; an ordinary item's asset id is the archive's own literal
                // and compares as written.
                if (row["asset_type"]!.GetValue<int>() == 24)
                    row["asset_id"] = JsonValue.Create(tokenizer.Fold(row["asset_id"]!.GetValue<string>()));
                break;
            default:
                throw new InvalidOperationException($"unknown row kind {row["kind"]}");
        }
    }

    void DumpFolder(InventoryFolderBase folder, JsonArray rows)
    {
        rows.Add(new JsonObject
        {
            ["kind"] = "folder",
            ["id"] = folder.ID.ToString(),
            ["name"] = folder.Name,
            ["type"] = (int)folder.Type,
            ["parent"] = folder.ParentID.ToString(),
            ["version"] = folder.Version,
        });
        foreach (InventoryItemBase item in scene.InventoryService.GetFolderItems(folder.Owner, folder.ID))
        {
            rows.Add(new JsonObject
            {
                ["kind"] = "item",
                ["id"] = item.ID.ToString(),
                ["folder"] = item.Folder.ToString(),
                ["name"] = item.Name,
                ["description"] = item.Description,
                ["inv_type"] = item.InvType,
                ["asset_id"] = item.AssetID.ToString(),
                ["asset_type"] = item.AssetType,
                ["sale_type"] = item.SaleType,
                ["sale_price"] = item.SalePrice,
                ["base_permissions"] = item.BasePermissions,
                ["current_permissions"] = item.CurrentPermissions,
                ["everyone_permissions"] = item.EveryOnePermissions,
                ["next_permissions"] = item.NextPermissions,
                ["group_permissions"] = item.GroupPermissions,
                ["group_id"] = item.GroupID.ToString(),
                ["group_owned"] = item.GroupOwned,
                ["flags"] = item.Flags,
                ["creation_date"] = item.CreationDate,
                ["experience_id"] = item.ExperienceID.ToString(),
                ["creator_id"] = item.CreatorId,
                ["creator_data"] = item.CreatorData,
            });
        }
        InventoryCollection content = scene.InventoryService.GetFolderContent(folder.Owner, folder.ID);
        foreach (InventoryFolderBase child in content.Folders)
            DumpFolder(child, rows);
    }

    static JsonObject SeedNode(CaseSpec spec)
    {
        var node = new JsonObject();
        var accounts = new JsonArray();
        foreach (AccountSpec account in spec.Accounts)
        {
            accounts.Add(new JsonObject
            {
                ["id"] = account.Id.ToString(),
                ["first"] = account.First,
                ["last"] = account.Last,
                ["password"] = account.Password,
            });
        }
        node["accounts"] = accounts;
        var folders = new JsonArray();
        foreach (FolderSpec folder in spec.Folders.Concat(spec.TargetFolders))
        {
            folders.Add(new JsonObject
            {
                ["id"] = folder.Id.ToString(),
                ["owner"] = folder.Owner.ToString(),
                ["name"] = folder.Name,
                ["type"] = folder.Type,
                ["parent"] = folder.Parent.ToString(),
                ["version"] = folder.Version,
            });
        }
        node["folders"] = folders;
        var items = new JsonArray();
        foreach (SeedItemSpec item in spec.Items)
        {
            items.Add(new JsonObject
            {
                ["id"] = item.Id.ToString(),
                ["folder"] = item.Folder.ToString(),
                ["owner"] = item.Owner.ToString(),
                ["name"] = item.Name,
                ["description"] = item.Description,
                ["inv_type"] = item.InvType,
                ["asset_id"] = item.AssetId.ToString(),
                ["asset_type"] = item.AssetType,
                ["sale_type"] = item.SaleType,
                ["sale_price"] = item.SalePrice,
                ["base_permissions"] = item.BasePermissions,
                ["current_permissions"] = item.CurrentPermissions,
                ["everyone_permissions"] = item.EveryOnePermissions,
                ["next_permissions"] = item.NextPermissions,
                ["group_permissions"] = 0,
                ["group_id"] = item.GroupId.ToString(),
                ["group_owned"] = item.GroupOwned,
                ["flags"] = item.Flags,
                ["creation_date"] = item.CreationDate,
                ["experience_id"] = "00000000-0000-0000-0000-000000000000",
                ["creator_id"] = item.CreatorId,
                ["creator_data"] = item.CreatorData,
            });
        }
        node["items"] = items;
        // Q685: the asset rows, with the data as lowercase hex so the recording
        // carries the bytes the service answers with and not only their sizes.
        var assets = new JsonArray();
        foreach (AssetSpec asset in spec.Assets)
        {
            assets.Add(new JsonObject
            {
                ["id"] = asset.Id.ToString(),
                ["type"] = (int)asset.Type,
                ["data"] = Convert.ToHexString(asset.Data).ToLowerInvariant(),
            });
        }
        node["assets"] = assets;
        return node;
    }

    /// <summary>
    /// One grammar line, run twice. The first run parses it with the
    /// <c>NDesk.Options</c> registrations <c>HandleSaveInvConsoleCommand</c>
    /// makes, copied verbatim from <c>InventoryArchiverModule.cs</c> 439-458
    /// into <see cref="ParseOnly"/>; the second is the handler itself, in a
    /// directory of its own. The file the command writes need not end in
    /// <c>.iar</c>: a grammar line can resolve the path to <c>--noassets</c>,
    /// <c>-q</c> or <c>x</c>, so the single file in the directory is the archive
    /// whatever it is named, and its members are not read back.
    /// </summary>
    JsonObject RunGrammar(string name, string[] argv)
    {
        JsonObject parsed = ParseOnly(argv);
        lastSaved = null;
        logs.Clear();
        string thrown;
        string dir = Path.Combine(scratch, "grammar", name);
        if (Directory.Exists(dir))
            Directory.Delete(dir, recursive: true);
        Directory.CreateDirectory(dir);
        string file = InDirectory(dir, () => Module.RunSaveInv("Archiving", argv), out thrown);

        string parseException = parsed["exception"]?.GetValue<string>();
        if (!string.Equals(parseException, thrown, StringComparison.Ordinal))
        {
            throw new InvalidOperationException(
                $"grammar {name}: the parse said {parseException ?? "nothing"} " +
                $"and the handler said {thrown ?? "nothing"}");
        }

        return new JsonObject
        {
            ["name"] = name,
            ["command"] = ArrayNode(argv),
            ["parse"] = parsed,
            ["thrown"] = thrown,
            ["logs"] = logs.JsonRows(),
            ["event"] = SavedNode(lastSaved),
            ["written"] = file,
        };
    }

    /// <summary>
    /// The handler's option registrations, verbatim, parsing without saving.
    /// InventoryArchiverModule.cs 439-458.
    /// </summary>
    static JsonObject ParseOnly(string[] cmdparams)
    {
        var options = new Dictionary<string, object>();
        var ops = new OptionSet();
        //ops.Add("v|version=", delegate(string v) { options["version"] = v; });
        ops.Add("h|home=", delegate(string v) { options["home"] = v; });
        ops.Add("v|verbose", delegate(string v) { options["verbose"] = v; });
        ops.Add("c|creators", delegate(string v) { options["creators"] = v; });
        ops.Add("noassets", delegate(string v) { options["noassets"] = v != null; });
        ops.Add("skipbadassets", delegate(string v) { options["skipbadassets"] = v != null; });
        ops.Add("e|exclude=", delegate(string v)
        {
            if (!options.ContainsKey("exclude"))
                options["exclude"] = new List<string>();
            ((List<string>)options["exclude"]).Add(v);
        });
        ops.Add("f|excludefolder=", delegate(string v)
        {
            if (!options.ContainsKey("excludefolders"))
                options["excludefolders"] = new List<string>();
            ((List<string>)options["excludefolders"]).Add(v);
        });
        ops.Add("perm=", delegate(string v) { options["checkPermissions"] = v; });

        var json = new JsonObject();
        List<string> mainParams;
        string exception = null;
        try
        {
            mainParams = ops.Parse(cmdparams);
        }
        catch (OptionException e)
        {
            mainParams = null;
            exception = e.GetType().FullName + ": " + e.Message;
        }
        json["exception"] = exception;
        if (mainParams == null)
            return json;

        json["positional"] = ArrayNode(mainParams.ToArray());
        json["main_params_count"] = mainParams.Count;
        var dictionary = new JsonObject();
        foreach ((string key, object value) in options)
            dictionary[key] = ValueNode(value);
        json["options"] = dictionary;
        // The handler needs six positions and reads 2 through 6.
        json["first"] = mainParams.Count > 2 ? mainParams[2] : null;
        json["last"] = mainParams.Count > 3 ? mainParams[3] : null;
        json["inv_path"] = mainParams.Count > 4 ? mainParams[4] : null;
        json["pass"] = mainParams.Count > 5 ? mainParams[5] : null;
        json["save_path"] = mainParams.Count > 6 ? mainParams[6] : null;
        return json;
    }

    static JsonNode ValueNode(object value) =>
        value switch
        {
            null => null,
            string text => text,
            bool flag => flag,
            List<string> list => new JsonArray(list.Select(entry => (JsonNode)entry).ToArray()),
            _ => throw new InvalidOperationException($"unrecorded option value {value.GetType()}"),
        };

    static string Sha256(byte[] data) =>
        Convert.ToHexString(SHA256.HashData(data)).ToLowerInvariant();

    static byte[] Ungzip(byte[] raw)
    {
        using var gzip = new GZipStream(new MemoryStream(raw, writable: false), CompressionMode.Decompress);
        using var outStream = new MemoryStream();
        gzip.CopyTo(outStream);
        return outStream.ToArray();
    }

    static InventoryFolderBase ToFolder(FolderSpec folder) =>
        new(folder.Id, folder.Name, folder.Owner, folder.Type, folder.Parent, folder.Version);

    static InventoryItemBase ToItem(SeedItemSpec item) =>
        new(item.Id, item.Owner)
        {
            Folder = item.Folder,
            Name = item.Name,
            Description = item.Description,
            AssetID = item.AssetId,
            AssetType = item.AssetType,
            InvType = item.InvType,
            CreatorId = item.CreatorId,
            CreatorData = item.CreatorData,
            CreationDate = item.CreationDate,
            BasePermissions = item.BasePermissions,
            CurrentPermissions = item.CurrentPermissions,
            EveryOnePermissions = item.EveryOnePermissions,
            NextPermissions = item.NextPermissions,
            SaleType = item.SaleType,
            SalePrice = item.SalePrice,
            Flags = item.Flags,
            GroupID = item.GroupId,
            GroupOwned = item.GroupOwned,
        };

    static JsonArray ArrayNode(string[] values)
    {
        var array = new JsonArray();
        foreach (string value in values)
            array.Add(value);
        return array;
    }

    static void Progress(string message) => Console.Error.WriteLine($"iar save oracle: {message}");
}

sealed class SavedEvent
{
    public bool Succeeded;
    public int SaveCount;
    public int FilterCount;
    public string Exception;
    public string ExceptionType;
}

sealed class LoadedEvent
{
    public bool Succeeded;
    public int LoadCount;
    public string Exception;
    public string ExceptionType;
}

/// <summary>
/// A seeded id stays literal and a minted one reads <c>&lt;uuid:N&gt;</c> in
/// first-appearance order, which is what makes a placed tree comparable across
/// runs. The load oracle carries the same class for the same reason.
/// </summary>
sealed class Tokenizer
{
    readonly HashSet<string> seed;
    readonly Dictionary<string, string> map = new();

    public Tokenizer(List<string> seed) => this.seed = new HashSet<string>(seed);

    public string Fold(string id)
    {
        if (seed.Contains(id))
            return id;
        if (!map.TryGetValue(id, out string token))
        {
            token = $"<uuid:{map.Count}>";
            map[id] = token;
        }
        return token;
    }
}

/// <summary>
/// The scripted asset service (Q685), the same shape the OAR save oracle
/// installs: seeded rows the `Get` calls answer, `null` for every other key —
/// which is the pin's null asset the gatherer's fetch and the `--skipbadassets`
/// pre-check both read — and a `Store` that answers without storing, so a round
/// trip's restores change no later case's answers.
/// </summary>
sealed class ScriptedAssets : IAssetService
{
    readonly Dictionary<UUID, AssetBase> answered = new();

    public void Seed(UUID id, sbyte type, byte[] data) =>
        answered[id] = new AssetBase(id, "seeded", type, UUID.Zero.ToString()) { Data = data };

    public AssetBase Get(string id)
    {
        return UUID.TryParse(id, out UUID parsed) && answered.TryGetValue(parsed, out AssetBase asset)
            ? asset
            : null;
    }

    public AssetBase Get(string id, string foreignAssetService, bool storeOnLocalGrid)
        => Get(id);

    public AssetMetadata GetMetadata(string id) => null;

    public byte[] GetData(string id) => Get(id)?.Data;

    public AssetBase GetCached(string id) => Get(id);

    public bool Get(string id, object sender, AssetRetrieved handler) => false;

    public void Get(string id, string foreignAssetService, bool storeOnLocalGrid,
        SimpleAssetRetrieved callBack)
    {
    }

    public bool[] AssetsExist(string[] ids)
    {
        var answer = new bool[ids.Length];
        for (int i = 0; i < ids.Length; i++)
            answer[i] = UUID.TryParse(ids[i], out UUID parsed) && answered.ContainsKey(parsed);
        return answer;
    }

    public string Store(AssetBase asset) => asset?.FullID.ToString();

    public bool UpdateContent(string id, byte[] data) => false;

    public bool Delete(string id) => false;
}

/// <summary>
/// The module subclass: both console handlers are protected, and the oracle
/// drives them directly, as the load oracle's does.
/// </summary>
sealed class IarSaveModule : InventoryArchiverModule
{
    public void RunSaveInv(string module, string[] cmdparams) =>
        HandleSaveInvConsoleCommand(module, cmdparams);

    public void RunLoadInv(string module, string[] cmdparams) =>
        HandleLoadInvConsoleCommand(module, cmdparams);
}

/// <summary>
/// The log recorder: the same factory swap the load oracle uses, keeping the
/// level beside every message. The authentication service's own logger stays out
/// of the record, for the reason the load oracle's gives.
/// </summary>
sealed class LogRecorder : ILoggerFactory
{
    readonly List<(LogLevel Level, string Message)> entries = new();

    public void Clear()
    {
        lock (entries)
            entries.Clear();
    }

    static bool Recorded(string category) =>
        !category.Contains("PasswordAuthenticationService", StringComparison.Ordinal) &&
        !category.Contains("AuthenticationServiceBase", StringComparison.Ordinal);

    public JsonArray JsonRows()
    {
        var rows = new JsonArray();
        lock (entries)
        {
            foreach ((LogLevel level, string message) in entries)
                rows.Add(new JsonObject { ["level"] = level.ToString(), ["message"] = message });
        }
        return rows;
    }

    public ILogger CreateLogger(string categoryName) =>
        Recorded(categoryName) ? new Recorder(this) : NullLogger.Instance;
    public void AddProvider(ILoggerProvider provider) { }
    public void Dispose() { }

    sealed class Recorder : ILogger
    {
        readonly LogRecorder owner;
        public Recorder(LogRecorder owner) => this.owner = owner;
        public IDisposable BeginScope<TState>(TState state) where TState : notnull => NullScope.Instance;
        public bool IsEnabled(LogLevel logLevel) => true;
        public void Log<TState>(LogLevel logLevel, EventId eventId, TState state, Exception exception,
            Func<TState, Exception, string> formatter)
        {
            lock (owner.entries)
                owner.entries.Add((logLevel, formatter(state, exception)));
        }
    }

    sealed class NullScope : IDisposable
    {
        public static readonly NullScope Instance = new();
        public void Dispose() { }
    }
}

/// <summary>The cases and the grammar lines, in the order the fixture records them.</summary>
static class Cases
{
    public const string Pw = "pw-save";

    /// <summary>
    /// The shared tree: a root, two child folders and three items, one in each
    /// child and one in the root. Every id derives from the case index and a
    /// slot, so a run is reproducible and no two cases collide.
    /// </summary>
    static (UUID Source, List<FolderSpec> Folders, List<SeedItemSpec> Items) Tree(int c)
    {
        UUID source = Ids.Account(c, 0);
        UUID root = Ids.Folder(c, 0);
        UUID loot = Ids.Folder(c, 1);
        UUID outfits = Ids.Folder(c, 2);
        var folders = new List<FolderSpec>
        {
            new() { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None },
            new() { Id = loot, Owner = source, Name = "Loot", Parent = root },
            new() { Id = outfits, Owner = source, Name = "My Outfits", Type = (short)FolderType.MyOutfits, Parent = root },
        };
        var items = new List<SeedItemSpec>
        {
            Item(c, 0, loot, source, "Sword"),
            Item(c, 1, root, source, "Note"),
            Item(c, 2, outfits, source, "Outfit"),
        };
        return (source, folders, items);
    }

    /// <summary>
    /// The shared tree's three items' assets (Q685): Texture, Sound and
    /// CallingCard — three types the extension table names, so the gathered
    /// members are exactly the three the case seeds, and none the gatherer's
    /// scan switch reads, so no embedded id joins them. Each is under 36 bytes,
    /// which the gatherer's own short-body guard would stop scanning behind in
    /// any case.
    /// </summary>
    static List<AssetSpec> TreeAssets(int c) =>
    [
        new() { Id = Ids.Asset(c, 0), Type = (sbyte)AssetType.Texture, Data = Encoding.UTF8.GetBytes("texture-bytes") },
        new() { Id = Ids.Asset(c, 1), Type = (sbyte)AssetType.Sound, Data = Encoding.UTF8.GetBytes("sound-bytes") },
        new() { Id = Ids.Asset(c, 2), Type = (sbyte)AssetType.CallingCard, Data = Encoding.UTF8.GetBytes("callingcard-bytes") },
    ];

    /// <summary>
    /// A case over the shared tree: the two accounts, the target's root folder,
    /// the tree's three assets, and the save command whose pieces after
    /// <c>iar</c> are <paramref name="tail"/>.
    /// </summary>
    static CaseSpec TreeCase(int c, string name, string[] tail)
    {
        var tree = Tree(c);
        UUID target = Ids.Account(c, 1);
        UUID targetRoot = Ids.Folder(c, 9);
        return new CaseSpec
        {
            Name = name,
            Source = tree.Source,
            Accounts = Accounts(c, tree.Source, target),
            Folders = tree.Folders,
            Items = tree.Items,
            Assets = TreeAssets(c),
            Command = new[] { "save", "iar" }.Concat(tail).ToArray(),
            Target = target,
            TargetFolders =
                [new FolderSpec { Id = targetRoot, Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
        };
    }

    /// <summary>
    /// The tree the grammar lines run against: the shared shape at an index no
    /// save case uses, so no case's ids collide with another's.
    /// </summary>
    public static CaseSpec GrammarSeed()
    {
        var tree = Tree(100);
        UUID target = Ids.Account(100, 1);
        return new CaseSpec
        {
            Name = "grammar",
            Source = tree.Source,
            Accounts = Accounts(100, tree.Source, target),
            Folders = tree.Folders,
            Items = tree.Items,
            Command = ["save", "iar", "Percy", "Shelley", "/", Pw],
            Target = target,
            TargetFolders = [new FolderSpec { Id = Ids.Folder(100, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
        };
    }

    public static List<CaseSpec> SaveCases()
    {
        var cases = new List<CaseSpec>();
        int n = 0;

        // 1. default-tree: the whole root, the default file name, the
        // constructor's default options, and the tree's three assets — so the
        // gather runs over real rows and the case records the `assets/` members,
        // the two summaries and the closing fetch line beside the walk.
        {
            int c = n++;
            var tree = Tree(c);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "default-tree",
                Source = tree.Source,
                Accounts = Accounts(c, tree.Source, target),
                Folders = tree.Folders,
                Items = tree.Items,
                Assets = TreeAssets(c),
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 2. home-version: --home writes control-file version 1.2 and the
        // creator tail of the item XML.
        {
            int c = n++;
            var spec = TreeCase(c, "home-version", ["--home=http://grid.example/", "Percy", "Shelley", "/", Pw, "home.iar"]);
            cases.Add(spec);
        }

        // 3. noassets: assets_included follows the option, and the archive
        // carries no `assets/` member because 352-353 clears `SaveAssets` — the
        // gatherer never runs, over the tree whose three assets are seeded. The
        // case is the truth table's false corner: the "Not saving assets" line
        // and the `assets_included` False together.
        {
            int c = n++;
            cases.Add(TreeCase(c, "noassets", ["--noassets", "Percy", "Shelley", "/", Pw, "noassets.iar"]));
        }

        // 4. single-item: the path resolves to an item, so the request writes one
        // member and no folder at all.
        {
            int c = n++;
            cases.Add(TreeCase(c, "single-item", ["Percy", "Shelley", "/Loot/Sword", Pw, "item.iar"]));
        }

        // 5. star-contents: a trailing STAR saves the folder's contents but not
        // the folder itself, so no Loot directory member appears.
        {
            int c = n++;
            cases.Add(TreeCase(c, "star-contents", ["Percy", "Shelley", "/Loot/*", Pw, "star.iar"]));
        }

        // 6. root-slash: "/" saves the root's contents and not the root folder,
        // the intuitive reading the comment at 393-395 gives. The same line as
        // case 1, which records the default file name instead.
        {
            int c = n++;
            cases.Add(TreeCase(c, "root-slash", ["Percy", "Shelley", "/", Pw, "root.iar"]));
        }

        // 7. escaped-names: a folder and an item whose names carry a slash and an
        // ampersand, so the member names carry the archive escaping.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID odd = Ids.Folder(c, 1);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "escaped-names",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders =
                [
                    new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None },
                    new FolderSpec { Id = odd, Owner = source, Name = "A/B & C", Parent = root },
                ],
                Items =
                [
                    Item(c, 0, odd, source, "Sword & Shield"),
                    Item(c, 1, root, source, "Plain"),
                ],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "odd.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 8. same-name-folders: two folders named Loot under the same parent and
        // a third nested in the second, which is what the id suffix on the member
        // name is for, and what the walk's order reads.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID first = Ids.Folder(c, 1);
            UUID second = Ids.Folder(c, 2);
            UUID nested = Ids.Folder(c, 3);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "same-name-folders",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders =
                [
                    new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None },
                    new FolderSpec { Id = first, Owner = source, Name = "Loot", Parent = root },
                    new FolderSpec { Id = second, Owner = source, Name = "Loot", Parent = root },
                    new FolderSpec { Id = nested, Owner = source, Name = "Deep", Parent = second },
                ],
                Items =
                [
                    Item(c, 0, first, source, "In First"),
                    Item(c, 1, second, source, "In Second"),
                    Item(c, 2, nested, source, "In Deep"),
                ],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "same.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 9. deep-tree: four levels, so the walk's recursion and the path it
        // builds per level are recorded past one.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID l1 = Ids.Folder(c, 1);
            UUID l2 = Ids.Folder(c, 2);
            UUID l3 = Ids.Folder(c, 3);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "deep-tree",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders =
                [
                    new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None },
                    new FolderSpec { Id = l1, Owner = source, Name = "One", Parent = root },
                    new FolderSpec { Id = l2, Owner = source, Name = "Two", Parent = l1 },
                    new FolderSpec { Id = l3, Owner = source, Name = "Three", Parent = l2 },
                ],
                Items = [Item(c, 0, l3, source, "Bottom")],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "deep.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 10. empty-inventory: a root with no children writes the control file
        // and nothing else.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "empty-inventory",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = Ids.Folder(c, 0), Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "empty.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 11. missing-path: neither a folder nor an item, so the request throws
        // and the event answers a failure with both counts at zero.
        {
            int c = n++;
            var tree = Tree(c);
            cases.Add(new CaseSpec
            {
                Name = "missing-path",
                Source = tree.Source,
                Accounts = Accounts(c, tree.Source, Ids.Account(c, 1)),
                Folders = tree.Folders,
                Items = tree.Items,
                Command = ["save", "iar", "Percy", "Shelley", "/Nope", Pw, "missing.iar"],
                RoundTrip = false,
            });
        }

        // 12. verbose: the walk's own lines, which the option turns on.
        {
            int c = n++;
            cases.Add(TreeCase(c, "verbose", ["-v", "Percy", "Shelley", "/", Pw, "verbose.iar"]));
        }

        // 13. unknown-user: the lookup finds nobody, so no archive is written.
        {
            int c = n++;
            var tree = Tree(c);
            cases.Add(new CaseSpec
            {
                Name = "unknown-user",
                Source = tree.Source,
                Accounts = Accounts(c, tree.Source, Ids.Account(c, 1)),
                Folders = tree.Folders,
                Items = tree.Items,
                Command = ["save", "iar", "Nobody", "Atall", "/", Pw, "unknown.iar"],
                RoundTrip = false,
            });
        }

        // 14. bad-password: the password is wrong, so no archive is written.
        {
            int c = n++;
            var tree = Tree(c);
            cases.Add(new CaseSpec
            {
                Name = "bad-password",
                Source = tree.Source,
                Accounts = Accounts(c, tree.Source, Ids.Account(c, 1)),
                Folders = tree.Folders,
                Items = tree.Items,
                Command = ["save", "iar", "Percy", "Shelley", "/", "wrong-pw", "badpw.iar"],
                RoundTrip = false,
            });
        }

        // 15. usage: too few positions, so the usage line logs and nothing runs.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            cases.Add(new CaseSpec
            {
                Name = "usage",
                Source = source,
                Accounts = [new AccountSpec { Id = source, First = "Percy", Last = "Shelley", Password = Pw }],
                Folders = [new FolderSpec { Id = Ids.Folder(c, 0), Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Command = ["save", "iar", "Percy", "Shelley"],
                RoundTrip = false,
            });
        }

        // 16. unknown-creator: an item whose creator resolves to no account, so
        // MakeOspa answers null and the --home tail has no account to read.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            var item = Item(c, 0, root, source, "Foreign");
            item.CreatorId = "99999999-9999-4999-8999-999999999999";
            cases.Add(new CaseSpec
            {
                Name = "unknown-creator",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Items = [item],
                Command = ["save", "iar", "--home=http://grid.example/", "Percy", "Shelley", "/", Pw, "foreign.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 17. no-root-folder: the user has no parentless folder at all, so
        // GetRootFolder answers null and every path resolves to nothing.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            cases.Add(new CaseSpec
            {
                Name = "no-root-folder",
                Source = source,
                Accounts = Accounts(c, source, Ids.Account(c, 1)),
                Folders =
                [
                    new FolderSpec { Id = Ids.Folder(c, 0), Owner = source, Name = "Orphan", Parent = Ids.Folder(c, 1) },
                ],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "orphan.iar"],
                RoundTrip = false,
            });
        }

        // 18. home-null: a bare `-` suffix hands the value-storing delegate null
        // and leaves the key in the dictionary, which is a different answer from
        // never giving the option. `ContainsKey("home")` is the pin's test at all
        // three of its readers — the handler's warning at 471, `CreateControlFile`
        // 591 and `Serialize` 282 — so the warning logs, the control file is
        // version 1.2, and the creator tail at 289 concatenates the null URL as
        // the empty string `CalcCreatorData`'s `homeURL + "/" + uuid + ";" + name`
        // leaves.
        {
            int c = n++;
            cases.Add(TreeCase(c, "home-null", ["--home-", "Percy", "Shelley", "/", Pw, "homenull.iar"]));
        }

        // 19. special-chars: an item whose name and description carry the five
        // character families the content escape set is asked about beyond the
        // ampersand — <, >, the two quotes, a CR/LF pair and two non-ASCII
        // characters — so the recorded member body captures what the pin's
        // XmlTextWriter writes for each instead of the port's comment asserting
        // it. The member name carries the same characters raw, because
        // `EscapeArchivePath` escapes only the ampersand and the slash, so the
        // path comparison reads the raw forms too.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "special-chars",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders =
                [
                    new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None },
                ],
                Items =
                [
                    Item(c, 0, root, source, "Odd <tag>\"q\"'s", "line1<line2>\r\nline3 \"quoted\" 'apos' café — em dash"),
                ],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "special.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 20. noassets-skipbadassets: both asset flags on one line, the
        // combination `Execute` 352-359 resolves to `SaveAssets == true`. The
        // constructor sets it true at 134, 352-353 clears it on `noassets` and
        // 355-359 sets it back on `skipbadassets`, so the pair leaves the
        // gatherer running: the control file carries `assets_included` True and
        // no "Not saving assets" line is logged. Case 3 records `--noassets`
        // alone and case 1 the neither-flag default, so three corners of that
        // truth table are observed rather than derived, and the port's writer
        // has to read the two flags together instead of reading `noassets` and
        // calling it `SaveAssets`.
        //
        // The tree carries the shared tree's folders and none of its items, and
        // that is deliberate: with no items the 207-254 block never runs, the
        // gatherer still runs and still logs its summary, and every line and
        // member the case records is one the port writes — which keeps the case
        // the cleanest discriminator of the two flags' combination. The
        // item-level `--skipbadassets` paths are Q685's bad-assets case below.
        {
            int c = n++;
            var tree = Tree(c);
            UUID target = Ids.Account(c, 1);
            cases.Add(new CaseSpec
            {
                Name = "noassets-skipbadassets",
                Source = tree.Source,
                Accounts = Accounts(c, tree.Source, target),
                Folders = tree.Folders,
                Command = ["save", "iar", "--noassets", "--skipbadassets", "Percy", "Shelley", "/", Pw, "bothflags.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // ---- Q685 (row P5.68a): the six filters and the asset members. Each
        // case below carries one filter or one family of asset lines, so a port
        // that applied the wrong filter — or none — records a different member
        // set, count or line than the fixture.

        // 21. exclude-two: `--exclude` twice on one line, once by the item's own
        // name and once by its hyphenated id — the two `Contains` checks at
        // 172-173. Both items skip, `CountFiltered` reaches 2 and the completion
        // line reads "Skipped 2 items"; `-v` records the two skip lines. The
        // surviving item's asset gathers, so the fetch lines ride along.
        {
            int c = n++;
            cases.Add(TreeCase(c, "exclude-two",
                ["-v", "--exclude=Sword", $"--exclude={Ids.Item(c, 1)}", "Percy", "Shelley", "/", Pw, "exclude.iar"]));
        }

        // 22. excludefolder-two: `--excludefolders` twice, once by name and once
        // by id — the two `Contains` checks at 280-281. Both folders and their
        // items skip, the verbose skip lines record, and `CountFiltered` stays 0:
        // 289's return counts nothing, so the completion line carries no "Skipped"
        // suffix even though two folders went out. The root's own item is saved.
        {
            int c = n++;
            cases.Add(TreeCase(c, "excludefolder-two",
                ["-v", "--excludefolder=Loot", $"--excludefolder={Ids.Folder(c, 2)}", "Percy", "Shelley", "/", Pw, "efolders.iar"]));
        }

        // 23. excludefolder-target: the filter on the start folder itself. The
        // path resolves to Loot, `Execute` 452 calls `SaveInvFolder` on it, and
        // 278-291 skips it before the verbose "Saving folder" line and before
        // any count — so the archive carries the control file and nothing else,
        // and the save reports zero items with no "Skipped" suffix.
        {
            int c = n++;
            var spec = TreeCase(c, "excludefolder-target",
                ["-v", "--excludefolder=Loot", "Percy", "Shelley", "/Loot", Pw, "eftarget.iar"]);
            cases.Add(spec);
        }

        // 24. perm-letters: `--perm=CTM` over a tree whose three items carry
        // three permission shapes — none of the three bits, Copy only, and all
        // three. The first fails C, the second fails T, the third passes: one
        // item saved, two "Insufficient permissions" lines, `CountFiltered` 2.
        // The letters are upper case here; case 25 gives the lower-case form.
        {
            int c = n++;
            cases.Add(PermTreeCase(c, "perm-letters", "--perm=CTM"));
        }

        // 25. perm-lower: the same tree and the same three letters lower-cased.
        // `Execute` 366 upper-cases the value once, so the two cases record the
        // same members and counts; a port that filtered on the raw value lets
        // every item through case 25 and records a different member set.
        {
            int c = n++;
            cases.Add(PermTreeCase(c, "perm-lower", "--perm=ctm"));
        }

        // 26. perm-dash: the bare `--perm-`. The delegate stored null and left
        // the key in, so 362's `ContainsKey` passes, 365's `TryGetValue` answers
        // it and 366's `temp.ToString()` throws a `NullReferenceException` before
        // the try block at 369. The handler logged its "Saving archive" line at
        // `InventoryArchiverModule.cs` 480-482 before it called `ArchiveInventory`,
        // which looked the user up and built the request at 261-262, so that line
        // is recorded beside the exception — which the handler's
        // `InventoryArchiverException` catch at 489 does not take — and the file
        // the constructor created stays empty and the event never fires.
        {
            int c = n++;
            var spec = TreeCase(c, "perm-dash", ["--perm-", "Percy", "Shelley", "/", Pw, "permnul.iar"]);
            spec.RoundTrip = false;
            cases.Add(spec);
        }

        // 27. bad-assets: `--skipbadassets` over a tree that carries all four
        // shapes the block at 206-254 reads — a good asset (gathered and written
        // as a member), a missing one (214's error line, item skipped), an empty
        // one (220's, skipped) and the two link types (207's gate: neither
        // gathered nor skipped, members written). `CountFiltered` stays 0: the
        // bad-asset counter at 215 and 221 is write-only in the pin, and the
        // event does not carry it.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            var good = Item(c, 0, root, source, "Good");
            var missing = Item(c, 1, root, source, "Missing");
            var empty = Item(c, 2, root, source, "Empty");
            var linked = Item(c, 3, root, source, "Linked");
            linked.AssetType = (int)AssetType.Link;
            var linkedFolder = Item(c, 4, root, source, "Linked Folder");
            linkedFolder.AssetType = (int)AssetType.LinkFolder;
            cases.Add(new CaseSpec
            {
                Name = "bad-assets",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Items = [good, missing, empty, linked, linkedFolder],
                Assets =
                [
                    new AssetSpec { Id = good.AssetId, Type = (sbyte)AssetType.Texture, Data = Encoding.UTF8.GetBytes("good-bytes") },
                    new AssetSpec { Id = empty.AssetId, Type = (sbyte)AssetType.Sound, Data = [] },
                ],
                Command = ["save", "iar", "--skipbadassets", "Percy", "Shelley", "/", Pw, "badassets.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 28. creators-data: `--creators` with `--home` on the same line, over
        // two items whose `CreatorData` differs. `Serialize` 280-281 writes the
        // item's own data and nothing else for the full one — no `CreatorID`,
        // and the home tail does not run — while the empty one falls through the
        // `!string.IsNullOrEmpty` to the 282 home branch and records the computed
        // tail and its `CreatorID`.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            var full = Item(c, 0, root, source, "Full");
            full.CreatorData = "grid.example/abc;Percy Shelley";
            var empty = Item(c, 1, root, source, "Empty");
            cases.Add(new CaseSpec
            {
                Name = "creators-data",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Items = [full, empty],
                Command = ["save", "iar", "-c", "--home=http://grid.example/", "Percy", "Shelley", "/", Pw, "creators.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 29. missing-asset: the gather's warning half and the fetch's
        // `previousErrorsCount`. One item's asset is seeded, the other's is not:
        // the missing one logs 242-245's warning line and is still saved, the
        // summary counts the failure, and the closing line's total reads the
        // gather's failed count — "1 of total possible" — even though the fetch
        // itself found every asset it was given.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            var good = Item(c, 0, root, source, "Good");
            var lost = Item(c, 1, root, source, "Lost");
            cases.Add(new CaseSpec
            {
                Name = "missing-asset",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Items = [good, lost],
                Assets = [new AssetSpec { Id = good.AssetId, Type = (sbyte)AssetType.Texture, Data = Encoding.UTF8.GetBytes("good-bytes") }],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "missingasset.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 30. asset-types: the five shapes `AssetsArchiver.WriteData` 125-134 and
        // `AssetsRequest.Execute` 163-168 answer with. Texture, Sound and
        // CallingCard name their extensions from `ASSET_TYPE_TO_EXTENSION`; a
        // gathered `Unknown` logs the rewrite line and is written without an
        // extension; and a type the table does not name — 30, which the enum
        // does not define either — logs "Unrecognized asset type 30" and is
        // written without one. The round trip loads the two extension-less
        // members back and records the load's own error lines for them.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            (string Name, int ItemType, sbyte AssetCode, string Data)[] rows =
            [
                ("Tex", 0, (sbyte)AssetType.Texture, "texture-ish"),
                ("Snd", 1, (sbyte)AssetType.Sound, "sound-ish"),
                ("Card", 2, (sbyte)AssetType.CallingCard, "callingcard-ish"),
                ("Broken", -1, (sbyte)AssetType.Unknown, "broken-ish"),
                ("Odd", 30, 30, "odd-ish"),
            ];
            var items = new List<SeedItemSpec>();
            var assets = new List<AssetSpec>();
            for (int i = 0; i < rows.Length; i++)
            {
                var item = Item(c, i, root, source, rows[i].Name);
                item.AssetType = rows[i].ItemType;
                items.Add(item);
                assets.Add(new AssetSpec
                {
                    Id = item.AssetId,
                    Type = rows[i].AssetCode,
                    Data = Encoding.UTF8.GetBytes(rows[i].Data),
                });
            }
            cases.Add(new CaseSpec
            {
                Name = "asset-types",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Items = items,
                Assets = assets,
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "assettypes.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        // 31. cross-filters: one item filter and one folder filter on one line —
        // the `--exclude`d item sitting outside the `--excludefolder`d folder,
        // so both fire in the one run: `Sword` is in `Loot`, and the id names
        // `My Outfits`, Loot's sibling. The item's skip counts and the folder's
        // does not — the completion line reads "Skipped 1 items" and `-v`
        // records the one skip line the item filter logs, while the folder
        // filter logs its own skip line and counts nothing: `My Outfits` and
        // the `Outfit` inside it go out uncounted, the walk never descending
        // into the folder to offer its items to the item filter.
        {
            int c = n++;
            cases.Add(TreeCase(c, "cross-filters",
                ["-v", "--exclude=Sword", $"--excludefolder={Ids.Folder(c, 2)}", "Percy", "Shelley", "/", Pw, "cross.iar"]));
        }

        // 32. embedded-asset: the gatherer's embedded-UUID scan and the warning's
        // possible half. The item's asset is an `LSLText` — the first type the
        // scan switch reads that this port carries (`UuidGatherer.cs` 602–632,
        // `RecordEmbeddedAssetDataUuids` 785–815) — and its data carries a
        // missing id in the window the scan reads: 36 hyphenated units at index
        // 8, whose own first hyphen sits at index 16. The child fails as a
        // possible non-asset rather than an error, so the item logs 249–252's
        // "may be to missing or damaged assets or not a problem" line alone, the
        // summaries count the failure, and the closing line's total reads the
        // gather's failed count. The scan's other cases — Bodypart, Clothing,
        // Gesture and Notecard, three readers — are not ported (Q679's found
        // doc), and no case seeds those types.
        {
            int c = n++;
            UUID source = Ids.Account(c, 0);
            UUID root = Ids.Folder(c, 0);
            UUID target = Ids.Account(c, 1);
            UUID missingChild = Ids.Asset(c, 300);
            var item = Item(c, 0, root, source, "Note");
            item.AssetType = (int)AssetType.LSLText;
            byte[] data = new byte[60];
            Array.Fill(data, (byte)'x');
            Array.Copy(Encoding.UTF8.GetBytes(missingChild.ToString()), 0, data, 8, 36);
            cases.Add(new CaseSpec
            {
                Name = "embedded-asset",
                Source = source,
                Accounts = Accounts(c, source, target),
                Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
                Items = [item],
                Assets = [new AssetSpec { Id = item.AssetId, Type = (sbyte)AssetType.LSLText, Data = data }],
                Command = ["save", "iar", "Percy", "Shelley", "/", Pw, "embedded.iar"],
                Target = target,
                TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
            });
        }

        return cases;
    }

    /// <summary>
    /// The permission-filter tree, shared by cases 24 and 25: a root and three
    /// items whose `CurrentPermissions` carry none of the three bits, Copy only,
    /// and all three, so `--perm=CTM` in either case skips the first two and
    /// saves the third. The saved item's asset is seeded, so the case records the
    /// filter's members and counts without the gather's noise.
    /// </summary>
    static CaseSpec PermTreeCase(int c, string name, string perm)
    {
        UUID source = Ids.Account(c, 0);
        UUID root = Ids.Folder(c, 0);
        UUID target = Ids.Account(c, 1);
        var none = Item(c, 0, root, source, "NoBits");
        none.CurrentPermissions = 0;
        var copy = Item(c, 1, root, source, "OnlyCopy");
        copy.CurrentPermissions = (uint)PermissionMask.Copy;
        var all = Item(c, 2, root, source, "AllBits");
        all.CurrentPermissions =
            (uint)(PermissionMask.Copy | PermissionMask.Transfer | PermissionMask.Modify);
        return new CaseSpec
        {
            Name = name,
            Source = source,
            Accounts = Accounts(c, source, target),
            Folders = [new FolderSpec { Id = root, Owner = source, Name = "My Inventory", Type = (short)FolderType.None }],
            Items = [none, copy, all],
            Assets = [new AssetSpec { Id = all.AssetId, Type = (sbyte)AssetType.Texture, Data = Encoding.UTF8.GetBytes("kept-bytes") }],
            Command = ["save", "iar", perm, "Percy", "Shelley", "/", Pw, $"{name}.iar"],
            Target = target,
            TargetFolders = [new FolderSpec { Id = Ids.Folder(c, 9), Owner = target, Name = "My Inventory", Type = (short)FolderType.None }],
        };
    }

    public static List<(string Name, string[] Argv)> GrammarLines() =>
    [
        ("dash-dash-close", ["save", "iar", "--", "Percy", "Shelley", "/", Pw]),
        ("dash-dash-path", ["save", "iar", "--", "Percy", "Shelley", "/", Pw, "x.iar"]),
        ("home-inline", ["save", "iar", "--home=http://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("home-separate", ["save", "iar", "--home", "http://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("home-short", ["save", "iar", "-h", "http://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("home-empty", ["save", "iar", "--home=", "Percy", "Shelley", "/", Pw]),
        ("home-colon", ["save", "iar", "--home:http://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("home-pending-dash-dash", ["save", "iar", "--home", "--", "Percy", "Shelley", "/", Pw]),
        ("home-plus", ["save", "iar", "--home+", "Percy", "Shelley", "/", Pw]),
        ("home-minus", ["save", "iar", "--home", "--home-", "Percy", "Shelley", "/", Pw]),
        ("verbose-long", ["save", "iar", "--verbose", "Percy", "Shelley", "/", Pw]),
        ("verbose-short", ["save", "iar", "-v", "Percy", "Shelley", "/", Pw]),
        ("creators", ["save", "iar", "-c", "Percy", "Shelley", "/", Pw]),
        ("noassets", ["save", "iar", "--noassets", "Percy", "Shelley", "/", Pw]),
        ("noassets-plus", ["save", "iar", "--noassets+", "Percy", "Shelley", "/", Pw]),
        ("skipbadassets", ["save", "iar", "--skipbadassets", "Percy", "Shelley", "/", Pw]),
        ("exclude-twice", ["save", "iar", "-e", "Sword", "-e", "Note", "Percy", "Shelley", "/", Pw]),
        ("excludefolder-long", ["save", "iar", "--excludefolder=Loot", "Percy", "Shelley", "/", Pw]),
        ("perm", ["save", "iar", "--perm=CTM", "Percy", "Shelley", "/", Pw]),
        ("short-bundle-flags", ["save", "iar", "-cv", "Percy", "Shelley", "/", Pw]),
        ("short-bundle-value", ["save", "iar", "-vh", "Percy", "Shelley", "/", Pw]),
        ("short-bundle-inline-value", ["save", "iar", "-hhttp://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("short-equals", ["save", "iar", "-h=http://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("unknown-short", ["save", "iar", "-q", "Percy", "Shelley", "/", Pw]),
        ("unknown-long", ["save", "iar", "--nope", "Percy", "Shelley", "/", Pw]),
        ("unknown-plus", ["save", "iar", "--nope+", "Percy", "Shelley", "/", Pw]),
        ("pending-short", ["save", "iar", "-h", "Percy"]),
        ("too-few", ["save", "iar", "Percy"]),
        ("bare-dash", ["save", "iar", "-", "Percy", "Shelley", "/", Pw]),
        ("slash-prefix", ["save", "iar", "/home=http://grid.example/", "Percy", "Shelley", "/", Pw]),
        ("case-matter", ["save", "iar", "--HOME=http://grid.example/", "Percy", "Shelley", "/", Pw]),
        // The four forms the table's delegates answer differently for, which the
        // lines above never reach: a `-` suffix on each kind of registration, an
        // unregistered character after a registered one in a bundle, and a
        // bundled value option whose value never arrives.
        ("noassets-minus", ["save", "iar", "--noassets-", "Percy", "Shelley", "/", Pw]),
        ("verbose-minus", ["save", "iar", "--verbose-", "Percy", "Shelley", "/", Pw]),
        ("bundle-unknown-second", ["save", "iar", "-vq", "Percy", "Shelley", "/", Pw]),
        ("bundle-value-pending", ["save", "iar", "Percy", "Shelley", "/", Pw, "-vh"]),
        // The one value option whose key the handler's three readers all test with
        // `ContainsKey`, in both spellings of a bare `-` suffix: the key stays
        // present with a null value, which `home-minus` above does not reach
        // because `--home` consumes the following token as its value.
        ("home-dash", ["save", "iar", "--home-", "Percy", "Shelley", "/", Pw]),
        ("home-dash-short", ["save", "iar", "-h-", "Percy", "Shelley", "/", Pw]),
    ];

    static List<AccountSpec> Accounts(int c, UUID source, UUID target) =>
    [
        new AccountSpec { Id = source, First = "Percy", Last = "Shelley", Password = Pw },
        new AccountSpec { Id = target, First = "Bea", Last = "Bo", Password = Pw },
    ];

    static SeedItemSpec Item(int c, int slot, UUID folder, UUID owner, string name, string? description = null) =>
        new()
        {
            Id = Ids.Item(c, slot),
            Folder = folder,
            Owner = owner,
            Name = name,
            AssetId = Ids.Asset(c, slot),
            AssetType = 1,
            InvType = 1,
            CreatorId = owner.ToString(),
            Description = description ?? $"the {name} desc",
            BasePermissions = 0x1A2B3C4D,
            CurrentPermissions = 0x5E6F7A8B,
            EveryOnePermissions = 0x0F0F0F0F,
            NextPermissions = 0xA5A50000,
            SaleType = (byte)(slot + 1),
            SalePrice = 100 + slot,
            Flags = (uint)(0xDEADBEE0 + slot),
            GroupId = Ids.Asset(c, 200 + slot),
            GroupOwned = slot == 2,
            CreationDate = 1700000000,
        };
}