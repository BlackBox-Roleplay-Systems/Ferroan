// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The user-account suite: the pinned UserAccountService over the pinned
// XInventoryService and AvatarService, each on its own SQLite file, recording
// what the calls to CreateUser leave in the three stores and what they log.
// There is no HTTP here and no server. The shipped grid ini reaches the account
// service in process and names its two plugins and the appearance flag under
// [UserAccountService] (xtask/src/grid.rs 638-647), so this drives the service
// the way Robust does rather than the way a viewer reaches it.
//
// Every observation is what the pin does, including the four the pin does not
// guard. An inventory service that answers false still reaches the appearance
// block (UserAccountService.cs 827-847), and with no folders to read it answers
// null at 860 and 862 and dereferences the first at 870, raising
// NullReferenceException; an inventory service that throws escapes
// CreateUser with the account row already stored (791 against 827-829); a model
// with no appearance rows of her own does not take the "does not have an
// established appearance" branch at 1010-1016, because GetAppearance answers an
// appearance the default wearables fill in; and a duplicate name is refused
// before the account is stored (772-778). Q813b ports those.

using System.Data.SQLite;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Microsoft.Extensions.Logging;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data.SQLite;
using OpenSim.Framework;
using OpenSim.Services.AvatarService;
using OpenSim.Services.Interfaces;
using OpenSim.Services.InventoryService;
using OpenSim.Services.UserAccountService;

static partial class UserAccountCases
{
    // ---- bounds -----------------------------------------------------------
    //
    // The rows these dumps return come from the three files the suite created
    // itself, so none of them is a bound on outside input; each is a bound on
    // what one run may accumulate before it refuses instead of growing. The
    // fixture `verify` reads is the one value that arrives from outside the
    // process, and MaxFixtureBytes bounds it before the read.

    /// Rows one dump statement may return. A fresh principal gets 22 folders,
    /// 12 items and 10 appearance rows, and the largest case, `model-dressed`,
    /// dumps 22, 16 and 12, so this is two orders of magnitude past it.
    const int MaxDumpRows = 4096;

    /// Log lines one attempt may collect. The pin writes a handful per attempt;
    /// the largest, `model-dressed`, writes 22.
    const int MaxLoggedLines = 4096;

    /// The committed fixture `verify` reads, in bytes. The recording is a few
    /// hundred kilobytes; the bound sits far past it so a wrong path or a
    /// truncated write is refused rather than read in full.
    const long MaxFixtureBytes = 16 * 1024 * 1024;

    /// Attempts this file may record. They are constants of this file, so the
    /// bound is a refusal against an edit that adds one without adding it to
    /// `Cases()`.
    const int MaxAttempts = 32;

    const string Zero = "00000000-0000-0000-0000-000000000000";

    /// The three committed schema fixtures `FERROAN_USERACCOUNT_SQLITE_DIR` has
    /// to name. Each store is copied into its own file because
    /// `SQLiteGenericTableHandler<T>` keeps one static connection per closed
    /// generic instantiation (50-51): the account, avatar, folder and item
    /// stores are four instantiations and so four connections. The shipped grid
    /// ini gives all of them one file (`[DatabaseService] ConnectionString`,
    /// xtask/src/grid.rs 452 and 774-776), which works because SQLite allows
    /// several connections to one file; one file per store here keeps a case's
    /// rows out of another's reads without changing what any store sees.
    static readonly string[] Fixtures = { "UserAccount.db", "XInventoryStore.db", "Avatar.db" };

    // ---- the principals this recording owns --------------------------------
    //
    // 8-4-4-4-12 lowercase hex, unique, and past the ids any other fixture in
    // this repository uses. `AssertKnownShape` refuses a longer or repeated one
    // before an attempt runs, for the reason `tools/inventory-oracle` records:
    // OpenMetaverse's `UUID(string)` constructor drops everything past the
    // 36-character body instead of refusing it, so a longer constant silently
    // becomes another id and every write for the intended one replaces one row.

    const string EntriesOn = "813a0001-0000-4000-8000-000000000001";
    const string EntriesOff = "813a0002-0000-4000-8000-000000000002";
    const string DuplicateFirst = "813a0003-0000-4000-8000-000000000003";
    const string DuplicateSecond = "813a0004-0000-4000-8000-000000000004";
    const string InventoryFalse = "813a0005-0000-4000-8000-000000000005";
    const string InventoryThrows = "813a0006-0000-4000-8000-000000000006";
    const string NoInventory = "813a0007-0000-4000-8000-000000000007";
    const string NoAvatar = "813a0008-0000-4000-8000-000000000008";
    const string ModelOneWord = "813a0009-0000-4000-8000-000000000009";
    const string ModelMissing = "813a000a-0000-4000-8000-00000000000a";
    const string ModelNoAppearance = "813a000b-0000-4000-8000-00000000000b";
    const string ModelEstablished = "813a000c-0000-4000-8000-00000000000c";

    // ---- the dressing the twelfth case seeds --------------------------------
    //
    // The model the transfer copies from is Ada Entries, whom the first case
    // created through the real `CreateUser`, so her twenty-two folders, her six
    // default wearables and her generated ids are all in the run-wide maps
    // before this case runs. No path in the pin puts an attachment or a link
    // wearable into an appearance, so the four items below are seeded into her
    // clothing folder and her appearance is then written through the pin's own
    // `GetAppearance`/`SetAppearance`; she is not in `Dump`, so none of her rows
    // enters the recording and every id her copy carries is one of these
    // constants rather than a generated one.

    /// The destination the dressed model's appearance is copied to.
    const string DressedDestination = "813a000d-0000-4000-8000-00000000000d";

    /// The item the worn link names. Its asset type and asset id are what the
    /// transfer's copy has to carry, so they are constants the recording reads
    /// back rather than values only this build produces.
    const string SeededCoatID = "813a000e-0000-4000-8000-00000000000e";
    const string SeededCoatAssetID = "813a0013-0000-4000-8000-000000000013";

    /// The link the model wears. The transfer resolves it at 1093-1099, so the
    /// copy it makes is of `SeededCoatID` and not of this one.
    const string SeededCoatLinkID = "813a000f-0000-4000-8000-00000000000f";

    /// The asset half of the worn appearance layer. It is a different constant
    /// from `SeededCoatAssetID` on purpose: 1130 stores `wearable.AssetID`, the
    /// appearance's own, and not the copy's, so a recording whose two were equal
    /// could not tell the two apart.
    const string SeededWornAssetID = "813a0012-0000-4000-8000-000000000012";

    /// The item the attached link names. The transfer does **not** resolve the
    /// attachment leg (1156 reads `GetItem` once and 1158 tests for null only),
    /// so this item is never copied and its asset id reaches the recording only
    /// as the copy's `assetID` cell.
    const string SeededTorchID = "813a0010-0000-4000-8000-000000000010";
    const string SeededTorchAssetID = "813a0014-0000-4000-8000-000000000014";

    /// The link the model has attached. Its inv type is `Object` and not
    /// `Wearable`, so 1191's `destinationItem.InvType` and 1133's hardcoded
    /// `(int)InventoryType.Wearable` give different answers and the recording
    /// can say which one the pin wrote.
    const string SeededTorchLinkID = "813a0011-0000-4000-8000-000000000011";

    /// The password `CreateUser` is called with. No case names an authentication
    /// plugin, so `m_AuthenticationService` is null and the pin never stores it;
    /// this is a placeholder that is not one, and no observation carries it.
    const string UnusedPassword = "placeholder-not-a-credential";

    /// The connection string the throwing inventory service asks its driver for.
    /// A path under a character device cannot be a database, so `Open` raises
    /// the pin's own driver's own exception rather than a fabricated one. The
    /// shared static connection in `SQLiteGenericTableHandler.cs` 50-51 binds
    /// one file per store type per process, so a second unreachable inventory
    /// store cannot be built in the same run and the throw has to come from the
    /// driver instead.
    const string Unopenable = "Data Source=/dev/null/ferroan-q813a.db;Version=3;Pooling=False;";

    /// Refuses to start unless that path really does raise, so the case cannot
    /// quietly record a success.
    static void AssertTheUnopenablePathThrows()
    {
        try
        {
            using var connection = new SQLiteConnection(Unopenable);
            connection.Open();
        }
        catch (SQLiteException)
        {
            return;
        }
        throw new InvalidOperationException(
            "the unopenable database path opened; the throwing case would record a success");
    }

    /// The uuids every row of this recording carries, either as one this file
    /// chose or as one the pin's own constants give. A row carrying any other
    /// uuid is one `UUID.Random()` produced at run time and records as a
    /// placeholder instead.
    static string[] Known =>
    [
        Zero,
        Constants.servicesGodAgentID.ToString(),
        AvatarWearable.DEFAULT_BODY_ASSET.ToString(),
        AvatarWearable.DEFAULT_EYES_ASSET.ToString(),
        AvatarWearable.DEFAULT_HAIR_ASSET.ToString(),
        AvatarWearable.DEFAULT_SKIN_ASSET.ToString(),
        AvatarWearable.DEFAULT_SHIRT_ASSET.ToString(),
        AvatarWearable.DEFAULT_PANTS_ASSET.ToString(),
        // The six item ids the appearance reader fills an empty appearance with
        // (`AvatarWearable.cs` 78-94, through `defaultWearables` at 238-253).
        // They are the pin's own constants, not ids this run generated, and a
        // model with no appearance rows of her own puts them into the transfer
        // log lines, so they are known too.
        AvatarWearable.DEFAULT_BODY_ITEM.ToString(),
        AvatarWearable.DEFAULT_EYES_ITEM.ToString(),
        AvatarWearable.DEFAULT_HAIR_ITEM.ToString(),
        AvatarWearable.DEFAULT_SKIN_ITEM.ToString(),
        AvatarWearable.DEFAULT_SHIRT_ITEM.ToString(),
        AvatarWearable.DEFAULT_PANTS_ITEM.ToString(),
        EntriesOn,
        EntriesOff,
        DuplicateFirst,
        DuplicateSecond,
        InventoryFalse,
        InventoryThrows,
        NoInventory,
        NoAvatar,
        ModelOneWord,
        ModelMissing,
        ModelNoAppearance,
        ModelEstablished,
        // The twelfth case's destination and the four items it seeds into Ada
        // Entries, with the three asset ids and the worn asset half that the
        // seeded copies carry into the recording. Each is a constant of this
        // file and not an id the run generated, so `Canon` passes it through and
        // the item placeholder map is left alone.
        DressedDestination,
        SeededCoatID,
        SeededCoatLinkID,
        SeededTorchID,
        SeededTorchLinkID,
        SeededCoatAssetID,
        SeededTorchAssetID,
        SeededWornAssetID,
    ];

    /// Refuses to start on a fixture id that is not 8-4-4-4-12 lowercase hex or
    /// that repeats. `Known` names every constant this file seeds or writes, so
    /// checking it checks them all.
    static void AssertKnownShape()
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (string value in Known)
        {
            if (value.Length != 36
                || value[8] != '-' || value[13] != '-' || value[18] != '-' || value[23] != '-')
            {
                throw new InvalidOperationException(
                    "useraccount oracle: fixture uuid " + value
                    + " is not 8-4-4-4-12; a longer id would truncate through UUID(string)");
            }
            for (int i = 0; i < value.Length; i++)
            {
                if (i == 8 || i == 13 || i == 18 || i == 23)
                    continue;
                char c = value[i];
                if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f')))
                {
                    throw new InvalidOperationException(
                        "useraccount oracle: fixture uuid " + value
                        + " is not 8-4-4-4-12 lowercase hex");
                }
            }
            if (!seen.Add(value))
                throw new InvalidOperationException("useraccount oracle: fixture uuid " + value + " is listed twice");
        }
    }

    public static int Run(string action, string pin, string path)
    {
        AssertKnownShape();
        AssertTheUnopenablePathThrows();
        Pin = pin;

        var temporary = new List<string>();
        Stores stores;
        try
        {
            stores = Prepare(temporary);
        }
        catch
        {
            foreach (string file in temporary)
                TryDelete(file);
            throw;
        }

        // Deletion is attempted on every exit path, not only the success path:
        // an attempt can throw, a dump can throw and the verify comparison can
        // throw, and `Program` catches and returns 1, so a failing run would
        // otherwise leave its three copies behind. `TryDelete` names a copy a
        // platform refuses to unlink on stderr instead of dropping it.
        try
        {
            var document = Record(stores);
            var json = JsonSerializer.Serialize(
                    document,
                    new JsonSerializerOptions { WriteIndented = true })
                .ReplaceLineEndings("\n") + "\n";
            if (action == "generate")
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
                File.WriteAllText(path, json);
            }
            else
            {
                var info = new FileInfo(path);
                if (!info.Exists)
                    throw new InvalidOperationException("the fixture " + path + " does not exist");
                if (info.Length > MaxFixtureBytes)
                    throw new InvalidOperationException(
                        "the fixture " + path + " is larger than " + MaxFixtureBytes + " bytes");
                if (File.ReadAllText(path) != json)
                    throw new InvalidOperationException("the user-account observations differ");
            }
            var cases = (JsonArray)document["cases"]!.AsArray();
            Console.WriteLine(
                "useraccount: " + cases.Count + " cases recorded on sqlite; the first carries "
                + cases[0]!["counts"]!["folders"]!.GetValue<int>() + " folders and "
                + cases[0]!["counts"]!["items"]!.GetValue<int>() + " items");
            return 0;
        }
        finally
        {
            foreach (string file in temporary)
                TryDelete(file);
        }
    }

    // ---- the stores --------------------------------------------------------

    /// The three connection strings, in the order `Fixtures` names them.
    sealed class Stores
    {
        public required string Accounts { get; init; }
        public required string Inventory { get; init; }
        public required string Avatars { get; init; }
    }

    /// Copies the three committed schema fixtures into temporary files and
    /// refuses without them, the way `tools/inventory-oracle` does: the pin's
    /// stores are started from a schema it does not migrate at run time, so an
    /// empty file would leave the first read without its tables.
    static Stores Prepare(List<string> temporary)
    {
        string directory = Environment.GetEnvironmentVariable("FERROAN_USERACCOUNT_SQLITE_DIR") ?? "";
        if (directory.Length == 0)
        {
            throw new InvalidOperationException(
                "FERROAN_USERACCOUNT_SQLITE_DIR must name the directory holding the committed "
                + string.Join(", ", Fixtures));
        }
        string accounts = Copy(directory, Fixtures[0], temporary);
        string inventory = Copy(directory, Fixtures[1], temporary);
        string avatars = Copy(directory, Fixtures[2], temporary);
        Console.WriteLine("sqlite: started from the committed " + string.Join(", ", Fixtures));
        return new Stores
        {
            Accounts = Ado(accounts),
            Inventory = Ado(inventory),
            Avatars = Ado(avatars),
        };
    }

    static string Copy(string directory, string name, List<string> temporary)
    {
        string committed = Path.Combine(directory, name);
        if (!File.Exists(committed))
        {
            throw new InvalidOperationException(
                "FERROAN_USERACCOUNT_SQLITE_DIR must hold " + name + "; missing " + committed);
        }
        string file = Path.Combine(
            Path.GetTempPath(),
            "ferroan-useraccount-" + Guid.NewGuid().ToString("N") + "-" + name);
        // Registered before the copy, not after: `File.Copy` can throw partway
        // through, and a path only the caller's list knows about is the one
        // file a failed run leaves behind in the temp directory.
        temporary.Add(file);
        File.Copy(committed, file);
        return file;
    }

    static string Ado(string file) => "Data Source=" + file + ";Version=3;Pooling=False;";

    /// Best effort, and visible when it is not. The pin's stores keep one static
    /// connection per closed generic instantiation for the life of the process
    /// (`SQLiteGenericTableHandler.cs` 50-51), so the three copies are still open
    /// when this runs, and a platform that refuses to unlink an open file — or a
    /// read-only one — raises `UnauthorizedAccessException` rather than
    /// `IOException`. A copy left behind is then named on stderr instead of
    /// vanishing, and it cannot displace the run's own error, which is what the
    /// caller is reporting.
    static void TryDelete(string file)
    {
        try
        {
            File.Delete(file);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            Console.Error.WriteLine(
                "useraccount: could not delete the temporary store copy "
                + file + ": " + error.Message);
        }
    }

    // ---- the cases ---------------------------------------------------------

    /// One call to `CreateUser`. A case carries one attempt, except the
    /// duplicate, which carries two with the same name and different principals.
    sealed record Attempt(UUID Principal, string First, string Last, string Email, string Model);

    /// What a case configures. `Inventory` and `Avatar` name how the account
    /// service gets each plugin: `ini` is the key under `[UserAccountService]`
    /// the shipped grid ini sets, so the pin's own `LoadPlugin` builds it;
    /// `none` omits the key, which is what the service sees when the grid names
    /// no such plugin; `stub-false` and `stub-throws` inject a service over the
    /// same store whose `CreateUserInventory` answers false or raises.
    sealed record CaseSpec(
        string Name,
        Attempt[] Attempts,
        UUID[] Dump,
        bool Entries,
        string Inventory,
        string Avatar,
        Seed Dressing = null);

    /// One inventory item a case seeds into its model before the attempt runs.
    /// Every column the transfer copies is carried here and recorded, so the
    /// Rust replay builds the same object out of the fixture and not out of a
    /// second description of it. `CreationDate` is the one column absent: both
    /// sides stamp it from the clock and the recording reads it as a clock
    /// placeholder, so carrying it would carry a value nothing compares.
    sealed record SeededItem(
        string InventoryID,
        string AssetID,
        int AssetType,
        int InvType,
        string Name,
        string Description,
        uint Flags);

    /// What a case dresses its model in before the attempt runs, and records so
    /// that the replay can dress hers the same way. The owner and the creator of
    /// every seeded item are `Model`; the five permission cells are all
    /// `Permissions`, which is also what makes `ApplyNextOwnerPermissions`
    /// (1228-1239) leave the copy's three masked cells unchanged.
    sealed record Seed(
        string Model,
        uint Permissions,
        SeededItem[] Items,
        int WearableSlot,
        string WearableItem,
        string WearableAsset,
        int AttachPoint,
        string AttachItem);

    /// The twelfth case's dressing. The slot is `SHOES` (6) because the pin's six
    /// defaults fill 0 to 5 (`AvatarWearable.cs` 50-55 through
    /// `defaultWearables` at 238-253) and `SetWearable` replaces the layer
    /// (`AvatarAppearance.cs` 516-531) rather than joining it. The attachment
    /// point is `RightHand`; its number is an OpenMetaverse constant the pin's own
    /// source never spells out, so the recording carries it and neither side
    /// hardcodes it.
    ///
    /// The two flags are the tie's other half. A copy and the link made for it
    /// carry the same name, the same asset type and the same flags, and differ
    /// only in `creatorID` — the copy inherits the source item's (1165) and the
    /// link is stamped with the destination's (1208) — which is why that column
    /// is the fifth key of `ItemPlaceholderOrder`.
    /// `(uint)PermissionMask.All`, the value the pin's own default items carry in
    /// all five cells (UserAccountService.cs 871-875). A number rather than the
    /// enum because this file imports both `OpenSim.Framework` and `OpenMetaverse`
    /// and each exports a `PermissionMask`.
    const uint SeedPermissions = 581632;

    static readonly Seed Dressed = new(
        EntriesOn,
        SeedPermissions,
        [
            new SeededItem(
                SeededCoatID, SeededCoatAssetID,
                (int)AssetType.Clothing, (int)InventoryType.Wearable,
                "Seeded Coat", "the item the worn link names", 6),
            new SeededItem(
                SeededCoatLinkID, SeededCoatID,
                (int)AssetType.Link, (int)InventoryType.Wearable,
                "Seeded Coat Link", "a wearable that is a link", 6),
            new SeededItem(
                SeededTorchID, SeededTorchAssetID,
                (int)AssetType.Object, (int)InventoryType.Object,
                "Seeded Torch", "the item the attached link names", 7),
            new SeededItem(
                SeededTorchLinkID, SeededTorchID,
                (int)AssetType.Link, (int)InventoryType.Object,
                "Seeded Torch Link", "an attachment that is a link", 7),
        ],
        AvatarWearable.SHOES,
        SeededCoatLinkID,
        SeededWornAssetID,
        (int)AttachmentPoint.RightHand,
        SeededTorchLinkID);

    static List<CaseSpec> Cases()
    {
        List<CaseSpec> cases =
        [
            new("default-entries-on",
                [new Attempt(UUID.Parse(EntriesOn), "Ada", "Entries", "ada.entries@example.test", "")],
                [UUID.Parse(EntriesOn)], true, "ini", "ini"),
            new("default-entries-off",
                [new Attempt(UUID.Parse(EntriesOff), "Bo", "Plain", "bo.plain@example.test", "")],
                [UUID.Parse(EntriesOff)], false, "ini", "ini"),
            new("duplicate-user",
                [
                    new Attempt(UUID.Parse(DuplicateFirst), "Cy", "Duplicate", "cy.duplicate@example.test", ""),
                    new Attempt(UUID.Parse(DuplicateSecond), "Cy", "Duplicate", "cy.duplicate@example.test", ""),
                ],
                [UUID.Parse(DuplicateFirst), UUID.Parse(DuplicateSecond)], true, "ini", "ini"),
            new("inventory-answers-false",
                [new Attempt(UUID.Parse(InventoryFalse), "Di", "False", "di.false@example.test", "")],
                [UUID.Parse(InventoryFalse)], true, "stub-false", "ini"),
            new("inventory-throws",
                [new Attempt(UUID.Parse(InventoryThrows), "Ed", "Throws", "ed.throws@example.test", "")],
                [UUID.Parse(InventoryThrows)], true, "stub-throws", "ini"),
            new("no-inventory-service",
                [new Attempt(UUID.Parse(NoInventory), "Fin", "None", "fin.none@example.test", "")],
                [UUID.Parse(NoInventory)], true, "none", "ini"),
            new("no-avatar-service",
                [new Attempt(UUID.Parse(NoAvatar), "Gil", "Noavatar", "gil.noavatar@example.test", "")],
                [UUID.Parse(NoAvatar)], true, "ini", "none"),
            new("model-one-word",
                [new Attempt(UUID.Parse(ModelOneWord), "Hal", "Model", "hal.model@example.test", "OneWord")],
                [UUID.Parse(ModelOneWord)], true, "ini", "ini"),
            new("model-not-found",
                [new Attempt(UUID.Parse(ModelMissing), "Ivy", "Model", "ivy.model@example.test", "Nobody Here")],
                [UUID.Parse(ModelMissing)], true, "ini", "ini"),
            new("model-no-appearance",
                [new Attempt(UUID.Parse(ModelNoAppearance), "Jay", "Model", "jay.model@example.test", "Bo Plain")],
                [UUID.Parse(ModelNoAppearance)], true, "ini", "ini"),
            new("model-established",
                [new Attempt(UUID.Parse(ModelEstablished), "Kai", "Model", "kai.model@example.test", "Ada Entries")],
                [UUID.Parse(ModelEstablished)], true, "ini", "ini"),
            // The attachment leg and the two link branches of the wearables leg,
            // which no case before this one enters: `model-established` copies a
            // model whose six wearables are the pin's defaults and none of which
            // is a link, and no recording has an attachment at all.
            new("model-dressed",
                [new Attempt(UUID.Parse(DressedDestination), "Lex", "Dressed", "lex.dressed@example.test", "Ada Entries")],
                [UUID.Parse(DressedDestination)], true, "ini", "ini", Dressed),
        ];
        int attempts = cases.Sum(c => c.Attempts.Length);
        if (attempts > MaxAttempts)
            throw new InvalidOperationException("the attempt count is longer than MaxAttempts");
        return cases;
    }

    static string Pin;

    static JsonNode Record(Stores stores)
    {
        InstallLogging();
        long started = UnixNow();
        string god = Constants.servicesGodAgentID.ToString();
        int godBefore = Count(stores.Accounts, AccountSelect + " where PrincipalID = '" + god + "'");

        var recorded = new List<JsonObject>();
        foreach (CaseSpec spec in Cases())
            recorded.Add(RunCase(stores, spec, started));

        int godAfter = Count(stores.Accounts, AccountSelect + " where PrincipalID = '" + god + "'");
        var godRow = Dump(
            stores.Accounts,
            AccountSelect + " where PrincipalID = '" + god + "'",
            "PrincipalID");
        foreach (JsonNode node in godRow)
            CanonClock((JsonObject)node, "Created", started);

        // One placeholder map for the whole run rather than one per case,
        // because a case's log lines name ids another case created: the model
        // case's transfer lines carry the model account's own generated item
        // ids, and the duplicate case's second attempt names nothing the first
        // did not already create. The sort keys carry the agent, so the same
        // rule that numbers one case's folders numbers every case's.
        var allFolders = new JsonArray();
        var allItems = new JsonArray();
        foreach (JsonObject caseNode in recorded)
        {
            foreach (JsonNode node in (JsonArray)caseNode["folders"]!.AsArray())
                allFolders.Add(Clone(node));
            foreach (JsonNode node in (JsonArray)caseNode["items"]!.AsArray())
                allItems.Add(Clone(node));
        }

        var generatedFolders = Generated(allFolders, "folderID");
        generatedFolders.Sort(FolderPlaceholderOrder);
        NoTies(generatedFolders, FolderPlaceholderOrder, "folders");
        var folderPlaceholders = Placeholders(generatedFolders, "folderID", "generated-");

        var generatedItems = Generated(allItems, "inventoryID");
        generatedItems.Sort(ItemPlaceholderOrder);
        NoTies(generatedItems, ItemPlaceholderOrder, "items");
        var itemPlaceholders = Placeholders(generatedItems, "inventoryID", "item-");

        var known = new HashSet<string>(Known, StringComparer.Ordinal);
        var cases = new JsonArray();
        foreach (JsonObject caseNode in recorded)
        {
            NormalizeCase(caseNode, known, folderPlaceholders, itemPlaceholders, started);
            cases.Add(caseNode);
        }

        return new JsonObject
        {
            ["pin"] = Pin,
            ["suite"] = "useraccount",
            ["backend"] = "sqlite",
            ["fixtures"] = new JsonArray(Fixtures.Select(f => (JsonNode)f).ToArray()),
            ["known_uuids"] = new JsonArray(Known.Select(k => (JsonNode)k).ToArray()),
            ["services_god"] = new JsonObject
            {
                // The constructor's root-instance block (86-110) creates the GRID
                // SERVICES account once per process: `Interlocked.CompareExchange`
                // at 87 makes exactly one instance the root and the rest skip the
                // whole block. So the row belongs to the first case that
                // constructed the service and to no later one.
                ["principal"] = god,
                ["rows_before_the_first_case"] = godBefore,
                ["rows_after_the_last_case"] = godAfter,
                ["row"] = godRow.Count == 0 ? null : Clone(godRow[0]),
            },
            ["cases"] = cases,
        };
    }

    static JsonObject RunCase(Stores stores, CaseSpec spec, long started)
    {
        if (spec.Dressing is not null)
            Dress(stores, spec, spec.Dressing);

        var attempts = new JsonArray();
        foreach (Attempt attempt in spec.Attempts)
        {
            Captured.Clear();
            IConfigSource config = BuildConfig(stores, spec);
            UserAccountService service = BuildService(config, spec);

            var outcome = new JsonObject();
            try
            {
                UserAccount account = service.CreateUser(
                    UUID.Zero, attempt.Principal, attempt.First, attempt.Last, UnusedPassword,
                    attempt.Email, attempt.Model);
                if (account is null)
                {
                    outcome["kind"] = "null";
                }
                else
                {
                    outcome["kind"] = "account";
                    outcome["principal"] = account.PrincipalID.ToString();
                    outcome["scope"] = account.ScopeID.ToString();
                    outcome["user_level"] = account.UserLevel;
                    outcome["user_flags"] = account.UserFlags;
                    outcome["created"] = Clock(account.Created.ToString(), started);
                    var urls = new JsonArray();
                    foreach (KeyValuePair<string, object> pair in account.ServiceURLs)
                        urls.Add(pair.Key);
                    outcome["service_url_keys"] = urls;
                }
            }
            catch (Exception error)
            {
                // CreateUser has no catch of its own between StoreUserAccount
                // (791) and the inventory block (827-847), so whatever the
                // inventory service raises escapes to the caller with the
                // account row already stored.
                outcome["kind"] = "threw";
                outcome["error"] = ExceptionOf(error);
            }

            attempts.Add(new JsonObject
            {
                ["principal"] = attempt.Principal.ToString(),
                ["first"] = attempt.First,
                ["last"] = attempt.Last,
                ["email"] = attempt.Email,
                ["model"] = attempt.Model,
                ["outcome"] = outcome,
                ["logs"] = Logs(),
            });
        }

        var accounts = Dump(stores.Accounts, AccountSelect + AccountWhere(spec), "PrincipalID");
        foreach (JsonNode node in accounts)
            CanonClock((JsonObject)node, "Created", started);

        var recorded = new JsonObject
        {
            ["name"] = spec.Name,
            ["config"] = new JsonObject
            {
                ["CreateDefaultAvatarEntries"] = spec.Entries,
                ["inventory"] = spec.Inventory,
                ["avatar"] = spec.Avatar,
                // The three plugins the constructor also reads and this file
                // names no ini key for, so each is null and the home-region
                // branch at 805-825 takes its else at 821.
                ["GridService"] = "absent",
                ["AuthenticationService"] = "absent",
                ["GridUserService"] = "absent",
            },
            ["attempts"] = attempts,
            ["accounts"] = accounts,
            ["folders"] = Dump(stores.Inventory, FolderSelect + WhereIn("agentID", spec.Dump), "folderID"),
            ["items"] = Dump(stores.Inventory, ItemSelect + WhereIn("avatarID", spec.Dump), "inventoryID"),
            ["avatars"] = Dump(
                stores.Avatars,
                AvatarSelect + WhereIn("PrincipalID", spec.Dump),
                "PrincipalID, Name, Value"),
        };
        // The dressing is recorded on the case that applied it, and only on that
        // case: the other eleven carry no `seed` key at all, so adding one here
        // would change their bytes and the verify comparison would fail on a
        // case that recorded nothing different.
        if (spec.Dressing is not null)
            recorded["seed"] = SeedNode(spec.Dressing);
        return recorded;
    }

    /// The dressing as the fixture carries it. This is the one description of
    /// the seed: `Dress` builds the pin's objects from the record and this writes
    /// the record, and the Rust replay reads this and builds its own from it, so
    /// a column the two disagree about shows up as a differing row rather than as
    /// a second account of the same item.
    static JsonObject SeedNode(Seed seed) => new()
    {
        ["model"] = seed.Model,
        ["permissions"] = seed.Permissions,
        ["items"] = new JsonArray(seed.Items.Select(item => (JsonNode)new JsonObject
        {
            ["inventoryID"] = item.InventoryID,
            ["assetID"] = item.AssetID,
            ["assetType"] = item.AssetType,
            ["invType"] = item.InvType,
            ["inventoryName"] = item.Name,
            ["inventoryDescription"] = item.Description,
            ["flags"] = item.Flags,
        }).ToArray()),
        ["wearable_slot"] = seed.WearableSlot,
        ["wearable_item"] = seed.WearableItem,
        ["wearable_asset"] = seed.WearableAsset,
        ["attach_point"] = seed.AttachPoint,
        ["attach_item"] = seed.AttachItem,
    };

    /// Puts an attachment and a link wearable into the model's appearance
    /// through the pin's own services, which no `CreateUser` path does. The four
    /// items go into her clothing folder, because that is the folder the transfer
    /// reads them from (`GetItem` takes no folder, and 1049 looks the receiver's
    /// up rather than the model's, so the model's own folder is where a seeded
    /// item has to sit to be found by a reader that walks her tree).
    static void Dress(Stores stores, CaseSpec spec, Seed seed)
    {
        IConfigSource config = BuildConfig(stores, spec);
        IInventoryService inventory = new XInventoryService(config);
        IAvatarService avatar = new AvatarService(config);
        UUID model = UUID.Parse(seed.Model);

        InventoryFolderBase clothing = inventory.GetFolderForType(model, FolderType.Clothing);
        if (clothing is null)
            throw new InvalidOperationException(
                "the model " + seed.Model + " has no clothing folder to seed into");

        foreach (SeededItem item in seed.Items)
        {
            var seeded = new InventoryItemBase(UUID.Parse(item.InventoryID), model)
            {
                AssetID = UUID.Parse(item.AssetID),
                AssetType = item.AssetType,
                Name = item.Name,
                Description = item.Description,
                InvType = item.InvType,
                CreatorId = model.ToString(),
                CreatorData = string.Empty,
                NextPermissions = seed.Permissions,
                CurrentPermissions = seed.Permissions,
                BasePermissions = seed.Permissions,
                EveryOnePermissions = seed.Permissions,
                GroupPermissions = seed.Permissions,
                GroupID = UUID.Zero,
                GroupOwned = false,
                SalePrice = 0,
                SaleType = 0,
                Flags = item.Flags,
                Folder = clothing.ID,
                ExperienceID = UUID.Zero,
            };
            if (!inventory.AddItem(seeded))
                throw new InvalidOperationException(
                    "the inventory service refused the seeded item " + item.InventoryID);
        }

        AvatarAppearance appearance = avatar.GetAppearance(model);
        if (appearance is null)
            throw new InvalidOperationException("the model " + seed.Model + " has no appearance");
        appearance.SetWearable(
            seed.WearableSlot,
            new AvatarWearable(UUID.Parse(seed.WearableItem), UUID.Parse(seed.WearableAsset)));
        // The asset half is zero because that is what the persistence reader
        // writes: `ToAvatarAppearance` (IAvatarService.cs 407-412) sets the item
        // at `point | 0x80` with `UUID.Zero`, and `AvatarData` stores only the
        // item ids under `_ap_`, so an asset here would not survive the write.
        if (!appearance.SetAttachment(seed.AttachPoint, UUID.Parse(seed.AttachItem), UUID.Zero))
            throw new InvalidOperationException("the attachment at " + seed.AttachPoint + " was refused");
        if (!avatar.SetAppearance(model, appearance))
            throw new InvalidOperationException("the avatar service refused the model's appearance");
    }

    static JsonObject ExceptionOf(Exception error)
    {
        var node = new JsonObject
        {
            ["type"] = error.GetType().FullName,
            ["message"] = Scrub(error.Message),
        };
        if (error.InnerException is not null)
            node["inner"] = ExceptionOf(error.InnerException);
        return node;
    }

    // ---- the configuration -------------------------------------------------

    static IConfigSource BuildConfig(Stores stores, CaseSpec spec)
    {
        var config = new IniConfigSource();

        var database = config.AddConfig("DatabaseService");
        database.Set("StorageProvider", typeof(SQLiteUserAccountData).Assembly.Location);
        database.Set("ConnectionString", stores.Accounts);

        var account = config.AddConfig("UserAccountService");
        account.Set("StorageProvider", typeof(SQLiteUserAccountData).Assembly.Location);
        account.Set("ConnectionString", stores.Accounts);
        account.Set("CreateDefaultAvatarEntries", spec.Entries ? "true" : "false");
        // The two plugin keys are the ones the shipped grid ini sets
        // (xtask/src/grid.rs 643-644). Omitting one is what the service sees
        // when the grid names no such plugin, and it is how the "no inventory
        // service" and "no avatar service" cases are built.
        if (spec.Inventory == "ini")
            account.Set("InventoryService", typeof(XInventoryService).Assembly.Location + ":XInventoryService");
        if (spec.Avatar == "ini")
            account.Set("AvatarService", typeof(AvatarService).Assembly.Location + ":AvatarService");

        var inventory = config.AddConfig("InventoryService");
        inventory.Set("StorageProvider", typeof(SQLiteXInventoryData).Assembly.Location);
        inventory.Set("ConnectionString", stores.Inventory);
        inventory.Set("AllowDelete", "true");

        var avatar = config.AddConfig("AvatarService");
        avatar.Set("StorageProvider", typeof(SQLiteAvatarData).Assembly.Location);
        avatar.Set("ConnectionString", stores.Avatars);

        return config;
    }

    /// The account service under test. `ini` is the pin's own construction from
    /// the configuration, which is the one the shipped grid ini builds; the two
    /// stubs need a service whose plugins this file supplies, so they go through
    /// `ProbeAccountService` with the avatar service built here.
    static UserAccountService BuildService(IConfigSource config, CaseSpec spec)
    {
        if (spec.Inventory == "ini")
            return new UserAccountService(config);
        IAvatarService avatar = spec.Avatar == "none" ? null : new AvatarService(config);
        IInventoryService inventory = spec.Inventory switch
        {
            "stub-false" => new FalseInventory(config),
            "stub-throws" => new ThrowingInventory(config),
            _ => null,
        };
        return new ProbeAccountService(config, inventory, avatar);
    }

    /// The pinned account service with its two optional plugins replaced. The
    /// fields are the ones the constructor's `LoadPlugin` calls fill (51-55 and
    /// 66-82), and the constructor leaves them null when the ini names no
    /// plugin, so assigning them here is the same seam the configuration uses.
    sealed class ProbeAccountService : UserAccountService
    {
        public ProbeAccountService(IConfigSource config, IInventoryService inventory, IAvatarService avatar)
            : base(config)
        {
            m_InventoryService = inventory;
            m_AvatarService = avatar;
        }
    }

    /// An inventory service whose `CreateUserInventory` answers false — the
    /// answer the pin's own store gives when the principal already has a root
    /// folder (`XInventoryService.cs` 146-159, where `result` at 152 stays false
    /// unless the root was created at 159).
    sealed class FalseInventory : XInventoryService
    {
        public FalseInventory(IConfigSource config)
            : base(config)
        {
        }

        public override bool CreateUserInventory(UUID principalID) => false;
    }

    /// An inventory service that raises. The exception is the pin's own SQLite
    /// driver's, from a path that cannot be a database; see `Unopenable`.
    sealed class ThrowingInventory : XInventoryService
    {
        public ThrowingInventory(IConfigSource config)
            : base(config)
        {
        }

        public override bool CreateUserInventory(UUID principalID)
        {
            using var connection = new SQLiteConnection(Unopenable);
            connection.Open();
            return base.CreateUserInventory(principalID);
        }
    }

    // ---- the log capture ---------------------------------------------------

    static readonly List<JsonObject> Captured = [];

    /// Installs a factory that keeps every line the pin logs at Debug and above.
    /// `LoggerProvider.CreateLogger` returns a `DeferredLogger` that resolves the
    /// factory at the first write (`LoggerProvider.cs` 25-29), and the services'
    /// `m_log` is a static resolved at class load, so installing before the first
    /// attempt runs reaches every logger in the process.
    static void InstallLogging() => LoggerProvider.LoggerFactory = new CapturingFactory();

    static JsonArray Logs()
    {
        var array = new JsonArray();
        foreach (JsonObject line in Captured)
            array.Add(Clone(line));
        return array;
    }

    sealed class CapturingFactory : ILoggerFactory
    {
        public ILogger CreateLogger(string categoryName) => new CapturingLogger(categoryName);

        public void AddProvider(ILoggerProvider provider)
        {
        }

        public void Dispose()
        {
        }
    }

    sealed class CapturingLogger : ILogger
    {
        private readonly string category;

        public CapturingLogger(string category) => this.category = category;

        public IDisposable BeginScope<TState>(TState state)
            where TState : notnull => new NoScope();

        public bool IsEnabled(LogLevel logLevel) =>
            logLevel is >= LogLevel.Debug and <= LogLevel.Critical;

        public void Log<TState>(
            LogLevel logLevel,
            EventId eventId,
            TState state,
            Exception exception,
            Func<TState, Exception, string> formatter)
        {
            if (!IsEnabled(logLevel))
                return;
            if (Captured.Count >= MaxLoggedLines)
                throw new InvalidOperationException("an attempt logged more than MaxLoggedLines lines");
            var line = new JsonObject
            {
                ["level"] = logLevel.ToString(),
                ["category"] = category,
                ["message"] = Scrub(formatter(state, exception)),
            };
            if (exception is not null)
                line["exception"] = Scrub(exception.GetType().Name + ": " + exception.Message);
            Captured.Add(line);
        }

        sealed class NoScope : IDisposable
        {
            public void Dispose()
            {
            }
        }
    }

    static long UnixNow() => DateTimeOffset.UtcNow.ToUnixTimeSeconds();

    // ---- the dumps ---------------------------------------------------------

    const string AccountSelect =
        "select cast(PrincipalID as text) as PrincipalID, cast(ScopeID as text) as ScopeID, "
        + "cast(FirstName as text) as FirstName, cast(LastName as text) as LastName, "
        + "cast(Email as text) as Email, cast(ServiceURLs as text) as ServiceURLs, "
        + "cast(Created as text) as Created, cast(UserLevel as text) as UserLevel, "
        + "cast(UserFlags as text) as UserFlags, cast(UserTitle as text) as UserTitle, "
        + "cast(active as text) as active, cast(DisplayName as text) as DisplayName, "
        + "cast(NameChanged as text) as NameChanged, cast(UserCountry as text) as UserCountry "
        + "from UserAccounts";

    const string FolderSelect =
        "select cast(folderName as text) as folderName, cast(type as text) as type, "
        + "cast(version as text) as version, cast(folderID as text) as folderID, "
        + "cast(agentID as text) as agentID, cast(parentFolderID as text) as parentFolderID "
        + "from inventoryfolders";

    const string ItemSelect =
        "select cast(assetID as text) as assetID, cast(assetType as text) as assetType, "
        + "cast(inventoryName as text) as inventoryName, "
        + "cast(inventoryDescription as text) as inventoryDescription, "
        + "cast(inventoryNextPermissions as text) as inventoryNextPermissions, "
        + "cast(inventoryCurrentPermissions as text) as inventoryCurrentPermissions, "
        + "cast(invType as text) as invType, cast(creatorID as text) as creatorID, "
        + "cast(inventoryBasePermissions as text) as inventoryBasePermissions, "
        + "cast(inventoryEveryOnePermissions as text) as inventoryEveryOnePermissions, "
        + "cast(salePrice as text) as salePrice, cast(saleType as text) as saleType, "
        + "cast(creationDate as text) as creationDate, cast(groupID as text) as groupID, "
        + "cast(groupOwned as text) as groupOwned, cast(flags as text) as flags, "
        + "cast(inventoryID as text) as inventoryID, "
        + "cast(parentFolderID as text) as parentFolderID, cast(avatarID as text) as avatarID, "
        + "cast(inventoryGroupPermissions as text) as inventoryGroupPermissions, "
        + "cast(experienceID as text) as experienceID "
        + "from inventoryitems";

    const string AvatarSelect =
        "select cast(PrincipalID as text) as PrincipalID, cast(Name as text) as Name, "
        + "cast(Value as text) as Value from Avatars";

    static string AccountWhere(CaseSpec spec) =>
        " where FirstName = '" + Escape(spec.Attempts[0].First) + "'"
        + " and LastName = '" + Escape(spec.Attempts[0].Last) + "'";

    static string WhereIn(string column, UUID[] values)
    {
        var quoted = new StringBuilder();
        foreach (UUID value in values)
        {
            if (quoted.Length > 0)
                quoted.Append(", ");
            quoted.Append('\'').Append(Escape(value.ToString())).Append('\'');
        }
        return " where " + column + " in (" + quoted + ")";
    }

    /// One dump statement, bounded and ordered by the key the caller names.
    /// The key is a column or columns that separate the rows the statement
    /// returns, so a run and a re-run list them the same way; SQLite answers a
    /// query with no `order by` in whatever order its scan happens to return,
    /// and the fixture is byte-compared, so an order nothing promises would be
    /// an order the file cannot carry. The canonicalisation re-sorts the
    /// folders and items afterwards by their placeholder, which is a different
    /// order again.
    static JsonArray Dump(string ado, string sql, string orderBy)
    {
        var rows = new JsonArray();
        using var connection = new SQLiteConnection(ado);
        connection.Open();
        using var command = new SQLiteCommand(
            sql + " order by " + orderBy + " limit " + (MaxDumpRows + 1), connection);
        using SQLiteDataReader reader = command.ExecuteReader();
        int count = 0;
        while (reader.Read())
        {
            if (count == MaxDumpRows)
                throw new InvalidOperationException("a dump returned more than MaxDumpRows rows");
            var row = new JsonObject();
            for (int i = 0; i < reader.FieldCount; i++)
                row[reader.GetName(i)] = reader.IsDBNull(i) ? null : reader.GetValue(i).ToString();
            rows.Add(row);
            count++;
        }
        return rows;
    }

    static int Count(string ado, string sql)
    {
        using var connection = new SQLiteConnection(ado);
        connection.Open();
        using var command = new SQLiteCommand("select count(*) from (" + sql + ")", connection);
        return Convert.ToInt32(command.ExecuteScalar());
    }

    static string Escape(string value) => value.Replace("'", "''");

    // ---- the canonicalisation ----------------------------------------------

    /// A wall-clock column is not reproducible, so it records as a placeholder
    /// beside the two stable facts that tell a wrong value from a right one:
    /// `Util.UnixTimeSinceEpoch()` — which is what the account's `Created`
    /// (`IUserAccountService.cs` 70 and 81) and the item's `creationDate` both
    /// are — is a ten-digit count of seconds, and it is written during this run.
    /// A zero, an empty cell or a millisecond scale fails one or both.
    static JsonObject Clock(string text, long started) => new()
    {
        ["clock"] = "clock",
        ["digits"] = text.Length,
        ["after_run_start"] = int.TryParse(text, out int seconds) && seconds >= started,
    };

    static void CanonClock(JsonObject row, string field, long started) =>
        row[field] = JsonSerializer.SerializeToNode(Clock(Text(row, field) ?? "", started));

    /// The generated uuids replaced by content-assigned placeholders, so the
    /// file is reproducible across runs.
    ///
    /// Folders take the rule `tools/inventory-oracle` states and
    /// `crates/ferroan-services/tests/inventory_service.rs` mirrors: a folder
    /// row whose `folderID` is not one of `Known` records as `generated-NN`,
    /// the numbers assigned by sorting the generated folder rows by
    /// `(folderName, type, agentID)` ordinal, a tie throwing rather than
    /// guessing, and parent references remapped through the same map.
    ///
    /// Items are new to this recording and take the same shape under an `item-`
    /// prefix, because `CreateDefaultAppearanceEntries` and
    /// `CreateCurrentOutfitLink` give every item and every link a
    /// `UUID.Random()` id (UserAccountService.cs 864 and 1203) while the
    /// inventory suite's items all carry ids that file chooses. The sort key is
    /// `(inventoryName, assetType, flags, avatarID, creatorID)`: a wearable and
    /// the link that points at it share a name and a flag and differ in
    /// `assetType`, so the pair is told apart and the twelve rows of a
    /// default-entries case are distinct, and the fifth key tells apart the copy
    /// of an attached link and the link made for it, which share all four
    /// (`ItemPlaceholderOrder` records why). An item's `parentFolderID` is
    /// remapped through the folder map and a link's `assetID` through the item
    /// map, which is how the two tables' placeholders stay connected.
    static void NormalizeCase(
        JsonObject caseNode,
        HashSet<string> known,
        Dictionary<string, string> folderPlaceholders,
        Dictionary<string, string> itemPlaceholders,
        long started)
    {
        var folders = (JsonArray)caseNode["folders"]!.AsArray();
        var items = (JsonArray)caseNode["items"]!.AsArray();
        var avatars = (JsonArray)caseNode["avatars"]!.AsArray();

        foreach (JsonNode node in folders)
        {
            var row = (JsonObject)node;
            row["folderID"] = Canon(Text(row, "folderID"), known, folderPlaceholders, "folder");
            row["agentID"] = Canon(Text(row, "agentID"), known, folderPlaceholders, "folder");
            row["parentFolderID"] =
                Canon(Text(row, "parentFolderID"), known, folderPlaceholders, "folder");
        }
        foreach (JsonNode node in items)
        {
            var row = (JsonObject)node;
            row["inventoryID"] = Canon(Text(row, "inventoryID"), known, itemPlaceholders, "item");
            row["assetID"] = Canon(Text(row, "assetID"), known, itemPlaceholders, "item");
            row["parentFolderID"] =
                Canon(Text(row, "parentFolderID"), known, folderPlaceholders, "folder");
            foreach (string field in new[] { "groupID", "avatarID", "experienceID" })
            {
                string value = Text(row, field);
                if (value is not null && !known.Contains(value))
                {
                    throw new InvalidOperationException(
                        "item uuid " + value + " is neither known nor generated");
                }
            }
            // `AddItem` stamps the item with the store's clock, so this column
            // is as volatile as the account's `Created` and records the same
            // way. Two items written in one second carry the same value and two
            // written across a boundary do not, which is why a re-run of the
            // suite differs in this column and nowhere else.
            CanonClock(row, "creationDate", started);
        }
        // The appearance rows carry the item ids the wearables were stored
        // under, so their values are remapped through the item map. The asset
        // half of each `Wearable <type>:<index>` value is one of the pin's
        // default asset constants and stays as it is.
        foreach (JsonNode node in avatars)
        {
            var row = (JsonObject)node;
            string principal = Text(row, "PrincipalID");
            if (principal is null || !known.Contains(principal))
            {
                throw new InvalidOperationException(
                    "avatar uuid " + principal + " is not one of this file's");
            }
            string value = Text(row, "Value");
            if (value is not null)
                row["Value"] = CanonAvatarValue(value, known, itemPlaceholders);
        }

        // The log lines name the same generated ids, and the pin formats them
        // into the message, so they are canonicalised through the same two maps.
        // An id neither map holds would make the file differ between runs, so it
        // throws rather than passing a random uuid through.
        foreach (JsonNode node in (JsonArray)caseNode["attempts"]!.AsArray())
        {
            var attempt = (JsonObject)node;
            foreach (JsonNode line in (JsonArray)attempt["logs"]!.AsArray())
            {
                var entry = (JsonObject)line;
                entry["message"] = CanonText(
                    entry["message"]!.GetValue<string>(), known, folderPlaceholders, itemPlaceholders);
                if (entry["exception"] is not null)
                {
                    entry["exception"] = CanonText(
                        entry["exception"]!.GetValue<string>(), known, folderPlaceholders,
                        itemPlaceholders);
                }
            }
        }

        caseNode["folders"] = SortedCopy(folders, "folderID");
        caseNode["items"] = SortedCopy(items, "inventoryID");
        caseNode["counts"] = Counts(caseNode);
    }

    [GeneratedRegex("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")]
    private static partial Regex UuidText();

    static string CanonText(
        string text,
        HashSet<string> known,
        Dictionary<string, string> folders,
        Dictionary<string, string> items) =>
        UuidText().Replace(text, match =>
        {
            string value = match.Value;
            if (known.Contains(value))
                return value;
            if (folders.TryGetValue(value, out string folder))
                return folder;
            if (items.TryGetValue(value, out string item))
                return item;
            throw new InvalidOperationException(
                "a log line names uuid " + value + ", which is neither known nor generated");
        });

    static string CanonAvatarValue(
        string value,
        HashSet<string> known,
        Dictionary<string, string> items) =>
        UuidText().Replace(value, match =>
        {
            string part = match.Value;
            if (known.Contains(part))
                return part;
            return items.TryGetValue(part, out string item)
                ? item
                : throw new InvalidOperationException(
                    "an appearance value names uuid " + part + ", which is neither known nor generated");
        });

    static List<JsonObject> Generated(JsonArray rows, string idField)
    {
        var known = new HashSet<string>(Known, StringComparer.Ordinal);
        var generated = new List<JsonObject>();
        foreach (JsonNode node in rows)
        {
            var row = (JsonObject)node;
            if (!known.Contains(Text(row, idField)))
                generated.Add(row);
        }
        return generated;
    }

    /// The order a generated folder's placeholder is assigned by: name, then
    /// type, then agent, each compared ordinal, so the order is the same on
    /// every run. A created folder's name, type and agent do not change, and the
    /// names are distinct within an agent, so two never compare equal; `NoTies`
    /// throws on a tie rather than guess.
    static int FolderPlaceholderOrder(JsonObject x, JsonObject y)
    {
        int order = string.CompareOrdinal(Text(x, "folderName"), Text(y, "folderName"));
        if (order != 0)
            return order;
        order = string.CompareOrdinal(Text(x, "type"), Text(y, "type"));
        if (order != 0)
            return order;
        return string.CompareOrdinal(Text(x, "agentID"), Text(y, "agentID"));
    }

    /// The same rule over the columns an item's identity is made of. A wearable
    /// and the link pointing at it share a name and a flag and differ in
    /// `assetType`, so the pair is told apart; the owner distinguishes the same
    /// item in two cases.
    ///
    /// `creatorID` is the fifth key because the attachment leg makes a pair the
    /// first four cannot: it does not resolve a link (1156-1158), so the copy it
    /// makes of an attached link carries that link's own name, asset type 24 and
    /// flags, and the link 1191 makes for it carries the same three and the same
    /// owner. What separates them is who made the row — the copy inherits the
    /// source item's `CreatorId` at 1165 and the link is stamped with the
    /// destination's at 1208.
    ///
    /// Adding the level reorders nothing in the eleven cases before it: the run
    /// that produced them ran `NoTies` over the four keys and did not throw, so
    /// no two of them tie there, and a set with no ties on four keys is ordered
    /// the same by four keys or by five. The placeholder numbers did move,
    /// because the four rows this case seeds join the same run-wide list.
    static int ItemPlaceholderOrder(JsonObject x, JsonObject y)
    {
        int order = string.CompareOrdinal(Text(x, "inventoryName"), Text(y, "inventoryName"));
        if (order != 0)
            return order;
        order = string.CompareOrdinal(Text(x, "assetType"), Text(y, "assetType"));
        if (order != 0)
            return order;
        order = string.CompareOrdinal(Text(x, "flags"), Text(y, "flags"));
        if (order != 0)
            return order;
        order = string.CompareOrdinal(Text(x, "avatarID"), Text(y, "avatarID"));
        if (order != 0)
            return order;
        return string.CompareOrdinal(Text(x, "creatorID"), Text(y, "creatorID"));
    }

    static void NoTies(List<JsonObject> rows, Comparison<JsonObject> order, string what)
    {
        for (int i = 1; i < rows.Count; i++)
        {
            if (order(rows[i - 1], rows[i]) == 0)
            {
                throw new InvalidOperationException(
                    "two generated " + what + " share a placeholder key; the normalisation is ambiguous");
            }
        }
    }

    static Dictionary<string, string> Placeholders(List<JsonObject> rows, string idField, string prefix)
    {
        var map = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int i = 0; i < rows.Count; i++)
        {
            string id = Text(rows[i], idField);
            if (id is null)
                throw new InvalidOperationException(
                    "a generated " + prefix + " row carries a null " + idField);
            map[id] = prefix + i.ToString("D2");
        }
        return map;
    }

    static string Canon(
        string value,
        HashSet<string> known,
        Dictionary<string, string> placeholders,
        string kind)
    {
        if (value is null)
            throw new InvalidOperationException("a " + kind + " row carries a null uuid");
        if (known.Contains(value))
            return value;
        if (placeholders.TryGetValue(value, out string placeholder))
            return placeholder;
        throw new InvalidOperationException(
            "uuid " + value + " is neither known nor a generated " + kind);
    }

    /// The array's rows in canonical-`idField` order, each row a fresh copy of
    /// the values it carries, because a `JsonNode` lives in one parent only. The
    /// copy is a copy of the node and not of its text, because a canonicalised
    /// clock column is an object rather than a cell.
    static JsonArray SortedCopy(JsonArray rows, string idField)
    {
        var sorted = new JsonArray();
        foreach (JsonNode node in rows
            .OrderBy((JsonNode row) => Text((JsonObject)row, idField)!, StringComparer.Ordinal))
        {
            var row = (JsonObject)node;
            var copy = new JsonObject();
            foreach (KeyValuePair<string, JsonNode> property in row)
                copy[property.Key] = property.Value is null ? null : Clone(property.Value);
            sorted.Add(copy);
        }
        return sorted;
    }

    /// A cell's text, or null when the column is NULL. The account table's
    /// `Email`, `DisplayName` and `NameChanged` are nullable and the pin writes
    /// NULL into the ones it does not set, so a dump row carries a null and the
    /// comparisons that read one have to survive it.
    static string Text(JsonObject row, string field)
    {
        JsonNode value = row[field]!;
        return value is null || value.GetValueKind() == JsonValueKind.Null ? null : value.GetValue<string>();
    }

    static JsonObject Counts(JsonObject caseNode)
    {
        var folders = (JsonArray)caseNode["folders"]!.AsArray();
        var items = (JsonArray)caseNode["items"]!.AsArray();
        var avatars = (JsonArray)caseNode["avatars"]!.AsArray();
        var accounts = (JsonArray)caseNode["accounts"]!.AsArray();
        int links = 0;
        string linkType = ((int)AssetType.Link).ToString();
        foreach (JsonNode node in items)
        {
            if (Text((JsonObject)node, "assetType") == linkType)
                links++;
        }
        return new JsonObject
        {
            ["accounts"] = accounts.Count,
            ["folders"] = folders.Count,
            ["items"] = items.Count,
            ["links"] = links,
            ["avatars"] = avatars.Count,
        };
    }

    /// A copy of a node that can be attached somewhere else. A `JsonNode` lives
    /// in one parent only, so a row taken out of an array and written into the
    /// document has to be copied rather than moved.
    static JsonNode Clone(JsonNode node) => JsonNode.Parse(node.ToJsonString());

    static string Scrub(string text) =>
        Regex.Replace(text, "(?i)(password\\s*=\\s*)([^;\\s'\"]+)", "$1***");
}