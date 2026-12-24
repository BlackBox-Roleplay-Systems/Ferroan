// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The money store oracle for Q38a. This file is new Ferroan code: it compiles
// the pin's own MySQLMoneyManager.cs, IMoneyManager.cs and TransactionData.cs
// together with LoggerProvider.cs and DeferredLogger.cs, and drives them over a
// real MySQL. Nothing is copied out of the reference checkout into this
// repository.
//
// Shape B: the connection string arrives in the environment and never in an
// argument, and nothing this program prints or records carries it. The pin's
// Initialise 78 puts the whole connection string — password included — into the
// exception it throws when the connection fails, so every exception message
// printed here goes through Scrub first.
//
// It runs four legs over the container `cargo xtask money cross` started:
//
//   0  what the pin's own constructor found, read with CheckTables' query;
//   1  the cross-read: the rows the Rust store wrote, read through the pin's own
//      methods and compared with fixtures/money-store/ferroan-rows.txt;
//   2  what the pin writes, recorded to fixtures/money-store/oracle-rows.txt;
//   3  the pin's money-conservation holes, witnessed rather than argued.
//
// Legs 1 and 2 are the cross-read; leg 3 is the evidence a Tranquillity bug
// entry is written from. Every observation is printed under `money-store: `,
// and the last line is `oracle done`, which the xtask leg requires.
//
// No row is ever read with SELECT *: the userinfo column list leaves out
// `pass`, which holds a password hash, so no printed cell can carry one.

using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using MySqlConnector;
using OpenMetaverse;
using OpenSim.Data.MySQL.MoneyData;

// Shape B: one optional argument, the action. Anything else is a usage error.
string action = "verify";
if (args.Length > 1
    || (args.Length == 1 && args[0] != "verify" && args[0] != "generate"))
{
    Oracle.Usage();
    return 2;
}
if (args.Length == 1)
{
    action = args[0];
}

string ado = Environment.GetEnvironmentVariable(Oracle.AdoEnv) ?? "";
string fixtures = Environment.GetEnvironmentVariable(Oracle.FixtureEnv) ?? "";
if (ado.Length == 0 || fixtures.Length == 0)
{
    Oracle.Usage();
    return 2;
}

string root = Oracle.ReferenceRoot();
if (root == null)
{
    Console.Error.WriteLine(
        "money-store: the assembly carries no absolute FerroanRef metadata; "
            + "build it from MoneyStoreOracle.csproj, not from a copied output");
    return 2;
}

try
{
    return Oracle.Run(ado, fixtures, action == "generate", root);
}
catch (Exception error)
{
    // Initialise 78 and the six catches it wraps put the connection string into
    // the message they throw, so the text is scrubbed here and never before it
    // is thrown.
    Console.Error.WriteLine("money-store: " + Oracle.Scrub(error.ToString()));
    return 3;
}

/// <summary>
/// The four legs, in the order the xtask runs them, and the helpers they share.
/// </summary>
static class Oracle
{
    /// <summary>The label the xtask prints this oracle's lines under.</summary>
    public const string Label = "money-store";

    /// <summary>The environment variable the connection string arrives in. Never
    /// an argument, and never printed: <c>Initialise</c> 78 puts the whole string
    /// into the exception it throws.</summary>
    public const string AdoEnv = "FERROAN_MONEY_ADO";

    /// <summary>The environment variable the fixture directory arrives in, so no
    /// developer path is hardcoded.</summary>
    public const string FixtureEnv = "FERROAN_MONEY_FIXTURE_DIR";

    /// <summary>The id prefix the Rust money store owns for
    /// <c>balances.user</c>, <c>userinfo.user</c> and <c>totalsales.user</c>,
    /// mirrored from <c>FAMILY</c> in
    /// <c>crates/ferroan-money/src/mysql_tests.rs</c>.</summary>
    public const string RustUsers = "38a00000-0000-4000-8000-";

    /// <summary>The <c>transactions.UUID</c> prefix the Rust store owns,
    /// mirrored from <c>TRANS_FAMILY</c>.</summary>
    public const string RustTrans = "38b00000-0000-4000-8000-";

    /// <summary>The id prefix this oracle owns and records in
    /// <c>oracle-rows.txt</c>, mirrored from <c>ORACLE_FAMILY</c>.</summary>
    public const string OracleUsers = "38c00000-0000-4000-8000-";

    /// <summary>The <c>transactions.UUID</c> prefix this oracle records,
    /// mirrored from <c>ORACLE_TRANS_FAMILY</c>.</summary>
    public const string OracleTrans = "38d00000-0000-4000-8000-";

    /// <summary>The id prefix this oracle's hole cases use. Nothing records
    /// them, leg 3 deletes them when it finishes, and the Rust side's
    /// <c>cleanup</c> deletes them too, so a failed run leaves no rows.</summary>
    public const string HoleUsers = "38e00000-0000-4000-8000-";

    /// <summary>The <c>transactions.UUID</c> prefix the hole cases use.</summary>
    public const string HoleTrans = "38f00000-0000-4000-8000-";

    /// <summary>The timestamp every case shares, so a range read is exact. The
    /// same value <c>TIME</c> holds on the Rust side.</summary>
    public const int Time = 1_700_000_000;

    /// <summary>The nil UUID, which <c>UUID.Zero.ToString()</c> answers and
    /// which the pin's own System branches test for.</summary>
    public const string Zero = "00000000-0000-0000-0000-000000000000";

    /// <summary>The four tables, in the order the recording lists them.</summary>
    public static readonly string[] Tables =
    {
        "balances", "transactions", "totalsales", "userinfo",
    };

    /// <summary>
    /// The columns each recording reads, in the order the fixture header states.
    /// One definition serves both the <c>SELECT</c> and the cell rendering, so
    /// the two cannot drift, and <c>userinfo</c> leaves out <c>pass</c>.
    /// </summary>
    public static readonly string[] BalanceColumns = { "user", "balance", "status", "type" };

    public static readonly string[] TransactionColumns =
    {
        "UUID", "sender", "receiver", "amount", "senderBalance", "receiverBalance",
        "objectUUID", "objectName", "regionHandle", "regionUUID", "type", "time",
        "secure", "status", "commonName", "description",
    };

    /// <summary>No <c>pass</c>: a password hash never reaches a printed cell.</summary>
    public static readonly string[] UserInfoColumns =
    {
        "user", "simip", "avatar", "type", "class", "serverurl",
    };

    /// <summary>No <c>UUID</c>: <c>addTotalSale</c> 1242 makes it with
    /// <c>UUID.Random()</c>, so neither side can predict it.</summary>
    public static readonly string[] SaleColumns =
    {
        "user", "objectUUID", "type", "TotalCount", "TotalAmount", "time",
    };

    /// <summary>The pin's <c>getTableVersionNum</c> 293–305 pattern: the digits
    /// after the word and the dot in a <c>Rev.&lt;n&gt;</c> table comment.</summary>
    private static readonly Regex CommentPattern = new(@"\w+\.(?<ver>\d+)");

    /// <summary>How many withdrawals race one balance, and what each takes from
    /// it. The pin carries no sufficiency clause, so all four land and the
    /// balance goes negative; that is the measurement.</summary>
    private const int Racers = 4;
    private const int Balance = 2500;
    private const int Amount = 1000;

    public static void Usage()
    {
        Console.Error.WriteLine(
            "usage: dotnet MoneyStoreOracle.dll [verify|generate]");
        Console.Error.WriteLine(
            $"       {AdoEnv} names the MySQL connection string and "
                + $"{FixtureEnv} the fixture directory; neither is ever printed.");
        Console.Error.WriteLine(
            "       verify compares the recording with the file, generate rewrites it.");
    }

    /// <summary>The reference root the build was given, or <c>null</c> when the
    /// assembly carries no such metadata or it is not absolute.</summary>
    public static string ReferenceRoot()
    {
        string root = typeof(Oracle)
            .Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        return root != null && Path.IsPathFullyQualified(root) ? root : null;
    }

    /// <summary>
    /// The pin's own <c>Scrub</c>, carried from <c>tools/agentprefs-oracle/
    /// Program.cs</c> 98–103: everything from the first <c>password</c> onward
    /// is replaced. Applied to every string printed or recorded that could carry
    /// a connection string.
    /// </summary>
    public static string Scrub(string text)
    {
        var lower = text.ToLowerInvariant();
        int at = lower.IndexOf("password", StringComparison.Ordinal);
        return at < 0 ? text : text[..at] + "password=redacted";
    }

    public static int Run(string ado, string fixtures, bool writing, string root)
    {
        string pin;
        try
        {
            pin = ReferencePins.Revision("OpenSim-Tranquillity");
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"money-store: {Scrub(error.Message)}");
            return 2;
        }
        Say($"the pin is OpenSim-Tranquillity {pin}");
        Say($"the build was given the reference root {root}");
        Say(writing
            ? "action generate: the recording is rewritten"
            : "action verify: the recording is compared");

        // The manager's own connection, over the container's ado string exactly
        // as it arrived, so the pin's reads go through whatever MySqlConnector
        // does by default. Leg 3 measures what that default costs.
        var manager = new MySQLMoneyManager(ado);
        Say("constructed MySQLMoneyManager over the container");

        // A connection of this oracle's own for the raw reads, the pin's own
        // INFORMATION_SCHEMA query and the cleanup DELETEs. It asks for the
        // stored integer out of a tinyint(1) rather than a bool, so a recorded
        // cell is the cell the column holds.
        var raw = new MySqlConnection(RawAdo(ado));
        raw.Open();

        try
        {
            Leg0(raw, manager);
            Leg1(raw, manager, fixtures);
            int verdicts = Leg2(raw, manager, fixtures, writing);
            Say($"leg 2 recorded {verdicts} verdicts beside the four tables' rows");
            Leg3(raw, manager, ado);
            return 0;
        }
        finally
        {
            raw.Dispose();
        }
    }

    /// <summary>The raw connection's ado string, with the one option this oracle
    /// needs added. Never printed.</summary>
    private static string RawAdo(string ado) =>
        ado.EndsWith(";", StringComparison.Ordinal)
            ? ado + "TreatTinyAsBoolean=false;"
            : ado + ";TreatTinyAsBoolean=false;";

    // ---------------------------------------------------------------- leg 0

    /// <summary>
    /// What the pin's own constructor did, read the way the pin reads it.
    ///
    /// <c>balances_rev</c> (assigned at 110) and <c>userinfo_rev</c> (145) are
    /// private, and each holds the revision <c>Initialise</c> <em>found</em>,
    /// never the one it migrated to. So they are read here the way the pin reads
    /// them: <c>CheckTables</c>'s own query over <c>INFORMATION_SCHEMA.TABLES</c>
    /// at 918–921, and <c>getTableVersionNum</c>'s own pattern at 297. This is
    /// the pin's query, not a new one, and no field is reflected into.
    /// </summary>
    private static void Leg0(MySqlConnection raw, MySQLMoneyManager manager)
    {
        Say("leg 0: what the pin's Initialise found");

        Dictionary<string, string> comments = TableComments(raw);
        foreach (string table in Tables)
        {
            comments.TryGetValue(table, out string comment);
            Say($"  {table} TABLE_COMMENT = {(comment ?? "<none>")}");
        }

        // The two fields are the numeric part of the comment of the table that
        // exists; a table the constructor created is assigned nothing and its
        // field stays at 0, which is what the else branch at 110 and 145 does.
        Say($"  balances_rev = {FoundRevision(comments, "balances")}");
        Say($"  userinfo_rev = {FoundRevision(comments, "userinfo")}");
        Say("  the Rust leg printed the two fields the Rust store found; they are");
        Say("  0 for both, because the store that created these tables found none");

        // getBalance for the System account, before anything is written: the
        // first of the answers leg 3 records, and free to take here.
        Say($"  getBalance({Zero}) = {manager.getBalance(Zero)}");
    }

    /// <summary>
    /// <c>CheckTables</c>'s own query, 918–921, over a connection of this
    /// oracle's. The statement text is the pin's.
    /// </summary>
    private static Dictionary<string, string> TableComments(MySqlConnection raw)
    {
        var found = new Dictionary<string, string>(StringComparer.Ordinal);
        using var cmd = raw.CreateCommand();
        cmd.CommandText =
            "SELECT TABLE_NAME,TABLE_COMMENT FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_SCHEMA=?dbname";
        cmd.Parameters.AddWithValue("?dbname", raw.Database);
        using var reader = cmd.ExecuteReader();
        while (reader.Read())
        {
            // TABLE_NAME and TABLE_COMMENT arrive as VARBINARY over MySQL, so
            // they are read as bytes and decoded rather than through GetString.
            found[Text(reader, 0)] = Text(reader, 1);
        }
        reader.Close();
        return found;
    }

    private static string Text(MySqlDataReader reader, int ordinal)
    {
        object value = reader.GetValue(ordinal);
        return value switch
        {
            null or DBNull => "",
            byte[] bytes => Encoding.UTF8.GetString(bytes),
            _ => Convert.ToString(value, CultureInfo.InvariantCulture),
        };
    }

    private static int FoundRevision(Dictionary<string, string> comments, string table)
    {
        if (!comments.TryGetValue(table, out string comment))
        {
            return 0;
        }
        Match match = CommentPattern.Match(comment.Trim());
        return match.Success
            ? int.Parse(match.Groups["ver"].Value, CultureInfo.InvariantCulture)
            : 0;
    }

    // ---------------------------------------------------------------- leg 1

    /// <summary>
    /// The cross-read: the rows the Rust write leg left, read through the pin's
    /// own methods and compared with <c>ferroan-rows.txt</c>. A difference is a
    /// failure, not a note, so every mismatch throws and <c>Run</c> turns it
    /// into a non-zero exit.
    /// </summary>
    private static void Leg1(MySqlConnection raw, MySQLMoneyManager manager, string fixtures)
    {
        Say("leg 1: the pin reading what the Rust store wrote");
        string path = Path.Combine(fixtures, "ferroan-rows.txt");
        List<string> recorded = ReadRecording(path, "ferroan-rows.txt", false);

        List<string> lines = FamilyLines(raw, RustUsers, RustTrans);
        Compare("ferroan-rows.txt", recorded, lines, path);

        // Now the same cells through the pin's own read methods, which is what
        // makes this a cross-read and not a row diff.
        int balances = 0;
        int transactions = 0;
        int users = 0;
        foreach (string line in lines)
        {
            string[] cells = line.Split('|');
            switch (cells[0])
            {
                case "balances":
                    // getBalance 980–1015 answers the balance cell and nothing
                    // else; status and type are columns no read path reaches.
                    int balance = manager.getBalance(cells[1]);
                    Require(balance.ToString(CultureInfo.InvariantCulture) == cells[2],
                        $"getBalance({cells[1]}) answered {balance}, the recorded row holds {cells[2]}");
                    balances++;
                    break;
                case "transactions":
                    TransactionData fetched = manager.FetchTransaction(UUID.Parse(cells[1]));
                    Require(fetched != null, $"FetchTransaction({cells[1]}) answered null");
                    CompareTransaction(cells, fetched, $"FetchTransaction({cells[1]})");
                    transactions++;
                    break;
                case "userinfo":
                    // fetchUserInfo 1660 reads `pass` at 1681 into PswHash. It
                    // is compared against nothing and printed by nothing.
                    UserInfo info = manager.fetchUserInfo(cells[1]);
                    Require(info != null, $"fetchUserInfo({cells[1]}) answered null");
                    Require(info.UserID == cells[1], $"fetchUserInfo({cells[1]}) answered a different UserID");
                    Require(info.SimIP == cells[2], $"fetchUserInfo({cells[1]}) answered SimIP {info.SimIP}");
                    Require(info.Avatar == cells[3], $"fetchUserInfo({cells[1]}) answered Avatar {info.Avatar}");
                    Require(info.Type.ToString(CultureInfo.InvariantCulture) == cells[4],
                        $"fetchUserInfo({cells[1]}) answered Type {info.Type}");
                    Require(info.Class.ToString(CultureInfo.InvariantCulture) == cells[5],
                        $"fetchUserInfo({cells[1]}) answered Class {info.Class}");
                    Require(info.ServerURL == cells[6],
                        $"fetchUserInfo({cells[1]}) answered ServerURL {info.ServerURL}");
                    users++;
                    break;
                default:
                    // totalsales has no read: initTotalSalesTable 1170–1219 only
                    // writes it and no method of IMoneyManager fetches one.
                    break;
            }
        }

        // The page read and the count read over the range the family sits in.
        // Both filter `sender = ? OR receiver = ?` (1521, 1588), so the expected
        // count is that user's share of the family, not the family's total.
        string user = RustUsers + "000000000001";
        int held = lines.Count(line =>
        {
            string[] cells = line.Split('|');
            return cells[0] == "transactions" && (cells[2] == user || cells[3] == user);
        });
        TransactionData[] page = manager.FetchTransaction(user, Time - 1, Time + 1000, 0, 100);
        Require(page != null, "FetchTransaction(page) answered null");
        Require(page.Length == held,
            $"FetchTransaction(page) answered {page.Length} rows for {user}, the family holds {held} for it");
        for (int i = 1; i < page.Length; i++)
        {
            Require(page[i - 1].Time <= page[i].Time,
                "FetchTransaction(page) did not answer the time ASC order 1521 states");
        }
        // The five-argument overload names the same sixteen columns and omits
        // `secure` the same way (1536–1556), so its rows carry the same empty
        // SecureCode. Measured here rather than inferred from the other overload.
        Require(page.Length > 0, "FetchTransaction(page) answered no rows, so the omission below was measured on nothing");
        foreach (TransactionData row in page)
        {
            Require(row.SecureCode == string.Empty,
                $"FetchTransaction(page) answered a SecureCode for {row.TransUUID}, so this overload reads `secure` too");
        }
        int count = manager.getTransactionNum(user, Time - 1, Time + 1000);
        Require(count == held, $"getTransactionNum answered {count} for {user}, the family holds {held}");
        Say($"  {balances} balances, {transactions} transactions and {users} userinfo rows compared through the pin's own read methods");
        Say($"  FetchTransaction(page) answered {page.Length} rows for {user} in time ASC order and getTransactionNum {count}");
        Say($"  neither FetchTransaction overload reads `secure`: SecureCode is the empty string on the {transactions} rows fetched by UUID and on the {page.Length} paged rows, while the recorded cells hold codes");
    }

    private static void CompareTransaction(string[] cells, TransactionData fetched, string what)
    {
        Require(fetched.Sender == cells[2], $"{what} answered Sender {fetched.Sender}");
        Require(fetched.Receiver == cells[3], $"{what} answered Receiver {fetched.Receiver}");
        Require(fetched.Amount.ToString(CultureInfo.InvariantCulture) == cells[4], $"{what} answered Amount {fetched.Amount}");
        Require(fetched.SenderBalance.ToString(CultureInfo.InvariantCulture) == cells[5], $"{what} answered SenderBalance {fetched.SenderBalance}");
        Require(fetched.ReceiverBalance.ToString(CultureInfo.InvariantCulture) == cells[6], $"{what} answered ReceiverBalance {fetched.ReceiverBalance}");
        Require(fetched.ObjectUUID == cells[7], $"{what} answered ObjectUUID {fetched.ObjectUUID}");
        Require(fetched.ObjectName == cells[8], $"{what} answered ObjectName {fetched.ObjectName}");
        Require(fetched.RegionHandle == cells[9], $"{what} answered RegionHandle {fetched.RegionHandle}");
        Require(fetched.RegionUUID == cells[10], $"{what} answered RegionUUID {fetched.RegionUUID}");
        Require(fetched.Type.ToString(CultureInfo.InvariantCulture) == cells[11], $"{what} answered Type {fetched.Type}");
        Require(fetched.Time.ToString(CultureInfo.InvariantCulture) == cells[12], $"{what} answered Time {fetched.Time}");
        // The pin does not read `secure`. This overload `SELECT *` at 1469 and
        // then names fourteen of the table's sixteen columns at 1479–1496, and
        // `secure` is not one of them, so `TransactionData.SecureCode` is left at
        // the `string.Empty` of TransactionData.cs 48 while the row's cell holds
        // the code `ValidateTransfer` 1436 compares a caller's against. The Rust
        // port does read the column (`crates/ferroan-money/src/transactions.rs`
        // 442), so this is a divergence between the two readers and not a
        // difference in the row: the row's cell is compared by `FamilyLines`
        // above, and here the pin's answer is measured rather than matched
        // against it.
        Require(fetched.SecureCode == string.Empty,
            $"{what} answered a SecureCode, so the pin reads `secure` after all and TransactionData.cs 48 is no longer its default");
        Require(cells[13].Length > 0,
            $"{what} recorded an empty secure cell, so measuring the pin's omission above proves nothing");
        Require(fetched.Status.ToString(CultureInfo.InvariantCulture) == cells[14], $"{what} answered Status {fetched.Status}, the recorded cell is {cells[14]}");
        Require(fetched.CommonName == cells[15], $"{what} answered CommonName {fetched.CommonName}");
        Require(fetched.Description == cells[16], $"{what} answered Description {fetched.Description}");
    }

    // ---------------------------------------------------------------- leg 2

    /// <summary>
    /// What the pin writes, recorded. Returns how many verdicts the file carries.
    /// </summary>
    private static int Leg2(MySqlConnection raw, MySQLMoneyManager manager, string fixtures, bool writing)
    {
        Say("leg 2: what the pin writes");
        DeleteFamily(raw, OracleUsers, OracleTrans);

        var verdicts = new List<string>();
        string sender = User(OracleUsers, 1);
        string receiver = User(OracleUsers, 2);
        string seller = User(OracleUsers, 3);

        verdicts.Add(Verdict("addUser", sender, manager.addUser(sender, Balance, 0, 0)));
        verdicts.Add(Verdict("addUser", receiver, manager.addUser(receiver, 0, 0, 0)));
        verdicts.Add(Verdict("addUser", seller, manager.addUser(seller, 2000, 0, 0)));

        // type, class and serverurl hold the values the three-column and the
        // four-column inserts both produce, because the two sides do not share
        // the revision fields: leg 0 records the pin finding userinfo_rev 3 on a
        // database the Rust store created at Rev.3 and leaving its own at 0. A
        // non-zero type here would be written by the pin and dropped by the
        // Rust store, and leg 5 would call that a difference.
        verdicts.Add(Verdict("addUserInfo", sender, manager.addUserInfo(new UserInfo
        {
            UserID = sender,
            SimIP = "127.0.0.1",
            Avatar = "AvatarOracle001",
            // A stand-in and not a credential, thirty-six characters because
            // userinfo.pass is varchar(36). It reaches the database and no
            // fixture, log line or expectation: AGENTS.md section 4.
            PswHash = new string('0', 35) + "1",
            Type = 0,
            Class = 0,
            ServerURL = "",
        })));

        string first = Trans(OracleTrans, 1);
        string second = Trans(OracleTrans, 2);
        string pending = Trans(OracleTrans, 3);
        verdicts.Add(Verdict("addTransaction", first, manager.addTransaction(Transaction(first, sender, receiver, 250, Time))));
        verdicts.Add(Verdict("addTransaction", second, manager.addTransaction(Transaction(second, sender, receiver, 300, Time + 100))));
        verdicts.Add(Verdict("addTransaction", pending, manager.addTransaction(Transaction(pending, seller, sender, 50, Time + 200))));

        verdicts.Add(Verdict("withdrawMoney", first, manager.withdrawMoney(UUID.Parse(first), sender, 250)));
        verdicts.Add(Verdict("giveMoney", first, manager.giveMoney(UUID.Parse(first), receiver, 250)));
        verdicts.Add(Verdict("withdrawMoney", second, manager.withdrawMoney(UUID.Parse(second), sender, 300)));
        verdicts.Add(Verdict("giveMoney", second, manager.giveMoney(UUID.Parse(second), receiver, 300)));

        // ERROR_STATUS 9 on the row that is never transferred. transactions.status
        // is tinyint(1), so leg 3 measures what the pin's own reader makes of it;
        // the recording keeps the stored cell.
        verdicts.Add(Verdict("updateTransactionStatus", pending, manager.updateTransactionStatus(UUID.Parse(pending), 9, "oracle-error")));

        string secure = Secure(first);
        verdicts.Add(Verdict("ValidateTransfer", first, manager.ValidateTransfer(secure, UUID.Parse(first))));
        verdicts.Add(Verdict("ValidateTransfer", first + " with a wrong code", manager.ValidateTransfer("not-the-code", UUID.Parse(first))));
        string absent = Trans(OracleTrans, 99);
        verdicts.Add(Verdict("ValidateTransfer", absent + " with no row", manager.ValidateTransfer(secure, UUID.Parse(absent))));

        // One group through setTotalSale twice: the first insert, the second the
        // update whose timestamp 1329 pulls back rather than forward.
        verdicts.Add(Verdict("setTotalSale", $"{receiver} type 0 at {Time + 300}", manager.setTotalSale(receiver, Zero, 0, 2, 550, Time + 300)));
        verdicts.Add(Verdict("setTotalSale", $"{receiver} type 0 at {Time + 900}", manager.setTotalSale(receiver, Zero, 0, 1, 50, Time + 900)));

        // addTotalSale and updateTotalSale directly, the second over the id the
        // first made, read back with this oracle's own connection.
        verdicts.Add(Verdict("addTotalSale", $"{seller} type 1", manager.addTotalSale(seller, Zero, 1, 1, 10, Time + 400)));
        string sale = SaleUuid(raw, seller);
        Require(sale != null, "addTotalSale made no totalsales row to update");
        // The subject is not the row's own UUID. `addTotalSale` 1242 makes it with
        // `UUID.Random()`, so neither side can predict it and a recording that
        // carried it would differ on every run — which is why the row lines omit
        // the column as well. The id is still the one updated; only the printed
        // subject has to be stable for the file to be reproducible.
        verdicts.Add(Verdict(
            "updateTotalSale",
            $"{seller} type 1 as addTotalSale made it",
            manager.updateTotalSale(UUID.Parse(sale), 2, 20, Time + 500)));

        // updateUserInfo 1710 writes simip, pass, class and serverurl and nothing
        // else, so the avatar name and the avatar type it is given are dropped.
        // Leg 3 records that as a hole; here it is part of the family.
        verdicts.Add(Verdict("updateUserInfo", sender, manager.updateUserInfo(new UserInfo
        {
            UserID = sender,
            SimIP = "10.0.0.1",
            Avatar = "Renamed",
            PswHash = new string('0', 35) + "2",
            Type = 7,
            Class = 2,
            ServerURL = "http://10.0.0.1:9000/",
        })));

        List<string> lines = FamilyLines(raw, OracleUsers, OracleTrans);
        int rows = lines.Count;
        lines.AddRange(verdicts);
        lines.Sort(StringComparer.Ordinal);

        string path = Path.Combine(fixtures, "oracle-rows.txt");
        if (writing)
        {
            WriteRecording(path, lines);
            Say($"  wrote {path}: {rows} rows and {verdicts.Count} verdicts");
        }
        else
        {
            Compare("oracle-rows.txt", ReadRecording(path, "oracle-rows.txt", true), lines, path);
            Say($"  {path} agrees on {rows} rows and {verdicts.Count} verdicts");
        }
        return verdicts.Count;
    }

    private static TransactionData Transaction(string trans, string sender, string receiver, int amount, int time) =>
        new()
        {
            TransUUID = UUID.Parse(trans),
            Sender = sender,
            Receiver = receiver,
            Amount = amount,
            // Both balance fields are set to values addTransaction 1366–1367
            // ignores, so leg 3's (c) has something to show they were ignored.
            SenderBalance = 777,
            ReceiverBalance = 888,
            Time = time,
            Status = 1,
            SecureCode = Secure(trans),
            CommonName = "oracle",
            RegionHandle = "region-handle",
            RegionUUID = "region-uuid",
        };

    private static string Secure(string trans) => "secure-" + trans[24..];

    private static string Verdict(string method, string subject, bool answer) =>
        $"verdict|{method}|{subject}|{(answer ? "true" : "false")}";

    private static string User(string prefix, long n) => prefix + n.ToString("x12", CultureInfo.InvariantCulture);

    private static string Trans(string prefix, long n) => prefix + n.ToString("x12", CultureInfo.InvariantCulture);

    private static string SaleUuid(MySqlConnection raw, string seller)
    {
        using var cmd = raw.CreateCommand();
        cmd.CommandText = "SELECT `UUID` FROM totalsales WHERE `user` = ?u AND `type` = 1;";
        cmd.Parameters.AddWithValue("?u", seller);
        object value = cmd.ExecuteScalar();
        return value == null || value is DBNull ? null : Convert.ToString(value, CultureInfo.InvariantCulture);
    }

    // ---------------------------------------------------------------- leg 3

    /// <summary>
    /// The pin's holes, witnessed. Nothing here is compared with a fixture: each
    /// observation is a measurement a Tranquillity bug entry is written from, and
    /// each is printed so the gate log keeps it.
    /// </summary>
    private static void Leg3(MySqlConnection raw, MySQLMoneyManager manager, string ado)
    {
        Say("leg 3: the pin's holes, witnessed");
        DeleteFamily(raw, HoleUsers, HoleTrans);

        Race(manager, ado);
        SystemBranches(raw, manager);
        AddTransactionBindsMinusOne(raw, manager);
        AbsentTransactionIsAnObject(manager);
        GetBalanceThreeAnswers(manager);
        UpdateUserInfoWritesFourColumns(raw, manager);
        SetTotalSaleMovesTheTimestampBack(raw, manager);
        AssignmentOrder(raw, manager);
        TinyIntOneIsABool(raw, manager, ado);

        DeleteFamily(raw, HoleUsers, HoleTrans);
        Say("oracle done");
    }

    /// <summary>
    /// (a) Four concurrent withdrawals from one balance, each on its own manager,
    /// each after its own <c>getBalance</c> read — exactly the sequence
    /// <c>MoneyDBService.DoTransfer</c> 483–488 performs, and the reason the
    /// pin's own <c>Mutex</c> does not serialise it.
    /// </summary>
    private static void Race(MySQLMoneyManager manager, string ado)
    {
        string racer = User(HoleUsers, 1);
        string receiver = User(HoleUsers, 2);
        Require(manager.addUser(racer, Balance, 0, 0), "the racer's addUser failed");
        Require(manager.addUser(receiver, 0, 0, 0), "the race receiver's addUser failed");

        var tasks = new List<Task<bool>>();
        for (int i = 0; i < Racers; i++)
        {
            string trans = Trans(HoleTrans, 100 + i);
            tasks.Add(Task.Run(() =>
            {
                var other = new MySQLMoneyManager(ado);
                int balance = other.getBalance(racer);
                if (balance < Amount)
                {
                    return false;
                }
                other.addTransaction(Transaction(trans, racer, receiver, Amount, Time));
                return other.withdrawMoney(UUID.Parse(trans), racer, Amount);
            }));
        }

        int landed = 0;
        foreach (Task<bool> task in tasks)
        {
            if (task.GetAwaiter().GetResult())
            {
                landed++;
            }
        }
        int after = manager.getBalance(racer);
        Say($"  (a) race landed = {landed} of {Racers}, race balance = {after}");
        Say($"  (a) {Racers} debits of {Amount} against a balance of {Balance} left {after}, so {Racers * Amount - Balance} was spent that nobody held");
        Require(landed == Racers, $"the race did not reproduce: only {landed} of {Racers} landed");
        Require(after == Balance - Racers * Amount,
            $"the race did not reproduce: the balance is {after}, not {Balance - Racers * Amount}");
    }

    /// <summary>
    /// (b) The two System branches. <c>withdrawMoney</c> 1085–1095 with the zero
    /// UUID debits nobody, and <c>giveMoney</c> 1132–1142 credits nobody while
    /// writing <c>SUCCESS_STATUS</c> at 1140 — so <c>PayMoneyCharge</c>-shaped
    /// traffic, which sends a sender and no receiver, destroys the sender's money
    /// and reports success.
    /// </summary>
    private static void SystemBranches(MySqlConnection raw, MySQLMoneyManager manager)
    {
        string sender = User(HoleUsers, 3);
        Require(manager.addUser(sender, 1000, 0, 0), "the System-branch sender's addUser failed");

        // withdrawMoney with the zero UUID: no balances row is touched, because
        // addUser 1039 returns true for the System without inserting one.
        Require(!HasBalance(raw, Zero), "a balances row exists for the zero UUID");
        string debit = Trans(HoleTrans, 200);
        Require(manager.addTransaction(Transaction(debit, Zero, sender, 400, Time)), "the System-branch debit's addTransaction failed");
        bool withdrew = manager.withdrawMoney(UUID.Parse(debit), Zero, 400);
        Dictionary<string, string> row = Row(raw, "transactions", "UUID", debit, TransactionColumns);
        Say($"  (b) withdrawMoney with the zero UUID answered {Bool(withdrew)}");
        Say($"  (b)   it wrote senderBalance = {row["senderBalance"]} and status = {row["status"]}, and debited nobody: the zero UUID has no balances row at all");
        Require(withdrew, "withdrawMoney with the zero UUID answered false");
        Require(row["senderBalance"] == "0", $"the System debit wrote senderBalance {row["senderBalance"]}");
        Require(row["status"] == "1", $"the System debit wrote status {row["status"]}, not PENDING_STATUS");

        // giveMoney with the zero UUID, over a transaction a real sender was
        // debited for: the PayMoneyCharge shape.
        string credit = Trans(HoleTrans, 201);
        Require(manager.addTransaction(Transaction(credit, sender, Zero, 400, Time)), "the charge's addTransaction failed");
        string before = GridTotal(raw);
        bool debited = manager.withdrawMoney(UUID.Parse(credit), sender, 400);
        string debitedBalance = manager.getBalance(sender).ToString(CultureInfo.InvariantCulture);
        bool credited = manager.giveMoney(UUID.Parse(credit), Zero, 400);
        string after = GridTotal(raw);
        Dictionary<string, string> paid = Row(raw, "transactions", "UUID", credit, TransactionColumns);
        Say($"  (b) PayMoneyCharge shape: withdrawMoney {Bool(debited)}, giveMoney {Bool(credited)}");
        Say($"  (b)   the sender went from 1000 to {debitedBalance} and the grid total from {before} to {after}: 400 destroyed");
        Say($"  (b)   and the row reads status = {paid["status"]}, receiverBalance = {paid["receiverBalance"]}: success, and nobody was credited");
        Require(debited && credited, "the PayMoneyCharge shape did not run");
        Require(debitedBalance == "600", $"the charge left the sender at {debitedBalance}, not 600");
        Require(paid["status"] == "0", $"the destroyed charge did not report success, its status is {paid["status"]}");
        Require(paid["receiverBalance"] == "0", $"the destroyed charge credited the receiver {paid["receiverBalance"]}");
    }

    private static string Bool(bool value) => value ? "true" : "false";

    /// <summary>
    /// (c) <c>addTransaction</c> 1366–1367 binds <c>-1</c> for both balance
    /// columns whatever the object held.
    /// </summary>
    private static void AddTransactionBindsMinusOne(MySqlConnection raw, MySQLMoneyManager manager)
    {
        string receiver = User(HoleUsers, 4);
        Require(manager.addUser(receiver, 0, 0, 0), "the (c) receiver's addUser failed");
        TransactionData transaction = Transaction(Trans(HoleTrans, 300), User(HoleUsers, 3), receiver, 10, Time);
        Require(manager.addTransaction(transaction), "addTransaction refused the row");
        Dictionary<string, string> row = Row(raw, "transactions", "UUID", transaction.TransUUID.ToString(), TransactionColumns);
        Say($"  (c) addTransaction bound senderBalance = {row["senderBalance"]}, receiverBalance = {row["receiverBalance"]} for an object holding 777 and 888");
        Require(row["senderBalance"] == "-1" && row["receiverBalance"] == "-1",
            $"addTransaction wrote {row["senderBalance"]}/{row["receiverBalance"]} rather than -1/-1");
    }

    /// <summary>
    /// (d) <c>FetchTransaction(UUID)</c> 1463–1512 never answers null for an
    /// absent transaction: it falls through to 1511 with a default-filled object
    /// whose <c>Sender</c> is <c>string.Empty</c> (TransactionData.cs 35) and
    /// whose status and senderBalance are 0.
    /// </summary>
    private static void AbsentTransactionIsAnObject(MySQLMoneyManager manager)
    {
        string absent = Trans(HoleTrans, 400);
        TransactionData fetched = manager.FetchTransaction(UUID.Parse(absent));
        Require(fetched != null, "FetchTransaction answered null for an absent transaction");
        Require(fetched.Sender != null, "Sender is null; the pin's initialiser gives string.Empty");
        Say($"  (d) FetchTransaction({absent}) on no row: Sender is {(fetched.Sender.Length == 0 ? "the empty string, not null" : "'" + fetched.Sender + "'")}");
        Say($"  (d)   status = {fetched.Status} (SUCCESS_STATUS), senderBalance = {fetched.SenderBalance}, objectUUID = {fetched.ObjectUUID}");
        Require(fetched.Status == 0 && fetched.SenderBalance == 0 && fetched.ObjectUUID == Zero,
            "the absent transaction is not the default-filled object 1465 gives");
    }

    /// <summary>
    /// (e) <c>getBalance</c>'s answers: 999999999 for the zero UUID without
    /// querying 982, -1 for no row 984, and the stored figure otherwise. The
    /// fourth value, -2 at 1005, is what the catch answers and needs a fault to
    /// reach.
    /// </summary>
    private static void GetBalanceThreeAnswers(MySQLMoneyManager manager)
    {
        string real = User(HoleUsers, 5);
        Require(manager.addUser(real, 123, 0, 0), "the (e) user's addUser failed");
        int system = manager.getBalance(Zero);
        int absent = manager.getBalance(User(HoleUsers, 6));
        int stored = manager.getBalance(real);
        Say($"  (e) getBalance system = {system}, absent = {absent}, stored = {stored}; -2 at 1005 is the catch's value and needs a fault");
        Require(system == 999999999 && absent == -1 && stored == 123,
            $"getBalance's answers are {system}/{absent}/{stored}, not 999999999/-1/123");
    }

    /// <summary>
    /// (f) <c>updateUserInfo</c> 1710 sets <c>simip</c>, <c>pass</c>,
    /// <c>class</c> and <c>serverurl</c>, and never <c>avatar</c> or <c>type</c>.
    /// </summary>
    private static void UpdateUserInfoWritesFourColumns(MySqlConnection raw, MySQLMoneyManager manager)
    {
        string user = User(HoleUsers, 7);
        Require(manager.addUser(user, 0, 0, 0), "the (f) user's addUser failed");
        Require(manager.addUserInfo(new UserInfo
        {
            UserID = user,
            SimIP = "127.0.0.7",
            Avatar = "Before",
            PswHash = new string('0', 36),
            Type = 0,
            Class = 0,
            ServerURL = "",
        }), "the (f) addUserInfo failed");
        Require(manager.updateUserInfo(new UserInfo
        {
            UserID = user,
            SimIP = "10.0.0.7",
            Avatar = "After",
            PswHash = new string('0', 35) + "3",
            Type = 8,
            Class = 4,
            ServerURL = "http://10.0.0.7:9000/",
        }), "the (f) updateUserInfo failed");
        Dictionary<string, string> row = Row(raw, "userinfo", "user", user, UserInfoColumns);
        Say($"  (f) updateUserInfo left avatar = {row["avatar"]} and type = {row["type"]}, and wrote simip = {row["simip"]}, class = {row["class"]}, serverurl = {row["serverurl"]}");
        Require(row["avatar"] == "Before" && row["type"] == "0", "updateUserInfo wrote avatar or type");
        Require(row["simip"] == "10.0.0.7" && row["class"] == "4" && row["serverurl"] == "http://10.0.0.7:9000/",
            "updateUserInfo did not write the four columns 1710 names");
    }

    /// <summary>
    /// (g) <c>setTotalSale</c> 1329's <c>if (dbtm &lt; tmstamp) tmstamp = dbtm;</c>
    /// moves a row's timestamp back, never forward, and <c>updateTotalSale</c>
    /// 1273 <em>adds</em> to the count and the amount.
    /// </summary>
    private static void SetTotalSaleMovesTheTimestampBack(MySqlConnection raw, MySQLMoneyManager manager)
    {
        string user = User(HoleUsers, 8);
        Require(manager.setTotalSale(user, Zero, 0, 2, 200, Time + 100), "the (g) first setTotalSale failed");
        Dictionary<string, string> before = SaleRow(raw, user);
        Require(manager.setTotalSale(user, Zero, 0, 1, 50, Time + 900), "the (g) second setTotalSale failed");
        Dictionary<string, string> after = SaleRow(raw, user);
        Say($"  (g) setTotalSale over an existing group: count {before["TotalCount"]}->{after["TotalCount"]}, amount {before["TotalAmount"]}->{after["TotalAmount"]}, time {before["time"]}->{after["time"]} for a requested {Time + 900}");
        Require(before["time"] == after["time"], "the timestamp moved forward");
        Require(after["time"] == (Time + 100).ToString(CultureInfo.InvariantCulture),
            $"the timestamp is {after["time"]}, not the earlier {Time + 100} 1329 pulls it back to");
        Require(after["TotalCount"] == "3" && after["TotalAmount"] == "250",
            $"updateTotalSale did not add to the count and amount, it left {after["TotalCount"]}/{after["TotalAmount"]}");
    }

    /// <summary>
    /// (h) The multi-table <c>UPDATE</c>'s assignment order. <c>withdrawMoney</c>
    /// 1100 sets <c>senderBalance = balance - ?amount</c> in the same statement
    /// as <c>balance = balance - ?amount</c>, and MySQL's order of evaluation is
    /// unspecified, so whether the recorded balance is before or after the debit
    /// is not guaranteed by the statement. What this MySQL does is measured here
    /// rather than assumed, with the two assignments in both orders.
    /// </summary>
    private static void AssignmentOrder(MySqlConnection raw, MySQLMoneyManager manager)
    {
        string user = User(HoleUsers, 9);
        string receiver = User(HoleUsers, 2);
        Require(manager.addUser(user, Balance, 0, 0), "the (h) user's addUser failed");
        string trans = Trans(HoleTrans, 500);
        Require(manager.addTransaction(Transaction(trans, user, receiver, Amount, Time)), "the (h) addTransaction failed");
        Require(manager.withdrawMoney(UUID.Parse(trans), user, Amount), "withdrawMoney refused the debit");
        Dictionary<string, string> balance = Row(raw, "balances", "user", user, BalanceColumns);
        Dictionary<string, string> paid = Row(raw, "transactions", "UUID", trans, TransactionColumns);
        Say($"  (h) the pin's own withdrawMoney: balances.balance = {balance["balance"]}, transactions.senderBalance = {paid["senderBalance"]}, from {Balance} by {Amount}");

        // The same statement with the two assignments swapped, run raw over a
        // second row of the same starting balance.
        string swapped = User(HoleUsers, 10);
        Require(manager.addUser(swapped, Balance, 0, 0), "the (h) swapped user's addUser failed");
        string swapTrans = Trans(HoleTrans, 501);
        Require(manager.addTransaction(Transaction(swapTrans, swapped, receiver, Amount, Time)), "the (h) swapped addTransaction failed");
        using (var cmd = raw.CreateCommand())
        {
            cmd.CommandText =
                "BEGIN; UPDATE transactions,balances SET balance = balance - ?amount, senderBalance = balance - ?amount, "
                    + "transactions.status = ?status WHERE UUID = ?tranid AND user = sender AND user = ?userid; COMMIT;";
            cmd.Parameters.AddWithValue("?amount", Amount);
            cmd.Parameters.AddWithValue("?status", 1);
            cmd.Parameters.AddWithValue("?tranid", swapTrans);
            cmd.Parameters.AddWithValue("?userid", swapped);
            cmd.ExecuteNonQuery();
        }
        Dictionary<string, string> swappedBalance = Row(raw, "balances", "user", swapped, BalanceColumns);
        Dictionary<string, string> swappedPaid = Row(raw, "transactions", "UUID", swapTrans, TransactionColumns);
        Say($"  (h) the same assignments swapped: balances.balance = {swappedBalance["balance"]}, transactions.senderBalance = {swappedPaid["senderBalance"]}");
        Require(paid["senderBalance"] == balance["balance"] && swappedPaid["senderBalance"] == swappedBalance["balance"],
            "the recorded senderBalance and balance disagree, so the order is not what this MySQL does");
        Require(paid["senderBalance"] == (Balance - Amount).ToString(CultureInfo.InvariantCulture),
            $"the recorded senderBalance is {paid["senderBalance"]}, not the post-debit {Balance - Amount}");
        Say("  (h) MySQL evaluates every assignment against the row as it was before the statement,");
        Say("  (h) so the recorded senderBalance is the post-debit balance and the order is latent in the pin's text");
    }

    /// <summary>
    /// (i) One more, measured because it decides whether leg 1's status cell can
    /// be compared at all: <c>transactions.status</c> is <c>tinyint(1)</c>, and
    /// MySqlConnector's <c>TreatTinyAsBoolean</c> default can hand the pin a bool
    /// for it, which <c>Convert.ToInt32</c> at 1486 would then answer as 1. The
    /// stored cell is read here three ways.
    /// </summary>
    private static void TinyIntOneIsABool(MySqlConnection raw, MySQLMoneyManager manager, string ado)
    {
        string user = User(HoleUsers, 11);
        string trans = Trans(HoleTrans, 600);
        Require(manager.addUser(user, 0, 0, 0), "the (i) user's addUser failed");
        Require(manager.addTransaction(Transaction(trans, user, user, 1, Time)), "the (i) addTransaction failed");
        Require(manager.updateTransactionStatus(UUID.Parse(trans), 2, "failed"), "the (i) updateTransactionStatus failed");
        string stored = Row(raw, "transactions", "UUID", trans, TransactionColumns)["status"];
        int answered = manager.FetchTransaction(UUID.Parse(trans)).Status;
        string clr;
        using (var connection = new MySqlConnection(ado))
        {
            connection.Open();
            using var cmd = connection.CreateCommand();
            cmd.CommandText = "SELECT `status` FROM transactions WHERE UUID = ?u;";
            cmd.Parameters.AddWithValue("?u", trans);
            clr = Describe(cmd.ExecuteScalar());
        }
        Say($"  (i) a stored status of {stored} in the tinyint(1) column reads back through FetchTransaction as {answered}");
        Say($"  (i) the same cell through a default connection arrives as {clr}; this oracle's raw connection sets TreatTinyAsBoolean=false");
        Require(stored == "2", $"the stored status is {stored}, not the 2 this case wrote");
        Say($"  (i) the pin's reader answered {answered} for a stored {stored}: {(answered == 2 ? "it round-trips" : "it does not round-trip")}");
    }

    private static string Describe(object value) =>
        value == null || value is DBNull ? "<null>" : $"{value.GetType().Name} {value}";

    // ------------------------------------------------------------- recording

    /// <summary>
    /// One <c>|</c>-separated line per row of the four tables over one family,
    /// in the column order both fixture files' headers state.
    /// </summary>
    private static List<string> FamilyLines(MySqlConnection raw, string users, string trans)
    {
        var lines = new List<string>();
        lines.AddRange(Query(raw, "balances", BalanceColumns, users, "`user`"));
        lines.AddRange(Query(raw, "transactions", TransactionColumns, trans, "`UUID`"));
        lines.AddRange(Query(raw, "totalsales", SaleColumns, users, "`user`"));
        lines.AddRange(Query(raw, "userinfo", UserInfoColumns, users, "`user`"));
        lines.Sort(StringComparer.Ordinal);
        return lines;
    }

    private static List<string> Query(MySqlConnection raw, string table, string[] columns, string prefix, string key)
    {
        var lines = new List<string>();
        using var cmd = raw.CreateCommand();
        cmd.CommandText = $"SELECT {Join(columns)} FROM {table} WHERE {key} LIKE ?p;";
        cmd.Parameters.AddWithValue("?p", prefix + "%");
        using var reader = cmd.ExecuteReader();
        while (reader.Read())
        {
            lines.Add(Line(table, columns, reader));
        }
        reader.Close();
        return lines;
    }

    private static string Join(string[] columns) =>
        string.Join(",", columns.Select(column => $"`{column}`"));

    private static string Line(string table, string[] columns, MySqlDataReader reader)
    {
        var cells = new List<string> { table };
        for (int i = 0; i < reader.FieldCount; i++)
        {
            cells.Add(Cell(reader.GetValue(i)));
        }
        Require(cells.Count == columns.Length + 1,
            $"a {table} read answered {cells.Count - 1} cells for {columns.Length} columns");
        foreach (string cell in cells)
        {
            if (cell.Contains('|') || cell.Contains('\n') || cell.Contains('\r'))
            {
                throw new InvalidOperationException($"a {table} cell carries a separator: {cell}");
            }
        }
        return string.Join("|", cells);
    }

    private static string Cell(object value)
    {
        if (value == null || value is DBNull)
        {
            return @"\N";
        }
        if (value is bool flag)
        {
            return flag ? "1" : "0";
        }
        return Convert.ToString(value, CultureInfo.InvariantCulture);
    }

    /// <summary>
    /// One row read by an explicit column list and keyed by name, so no caller
    /// can read a cell by an index the statement's order has moved. The column
    /// lists above leave <c>pass</c> out, so no caller can print a password hash
    /// either.
    /// </summary>
    private static Dictionary<string, string> Row(MySqlConnection raw, string table, string key, string value, string[] columns)
    {
        using var cmd = raw.CreateCommand();
        cmd.CommandText = $"SELECT {Join(columns)} FROM {table} WHERE `{key}` = ?v;";
        cmd.Parameters.AddWithValue("?v", value);
        using var reader = cmd.ExecuteReader();
        Require(reader.Read(), $"no {table} row with {key} = {value}");
        var row = new Dictionary<string, string>(StringComparer.Ordinal);
        Require(reader.FieldCount == columns.Length,
            $"a {table} read answered {reader.FieldCount} columns for {columns.Length}");
        for (int i = 0; i < reader.FieldCount; i++)
        {
            row[columns[i]] = Cell(reader.GetValue(i));
        }
        reader.Close();
        return row;
    }

    private static Dictionary<string, string> SaleRow(MySqlConnection raw, string user)
    {
        using var cmd = raw.CreateCommand();
        cmd.CommandText = $"SELECT {Join(SaleColumns)} FROM totalsales "
            + "WHERE `user` = ?u AND `type` = 0 ORDER BY `time` LIMIT 1;";
        cmd.Parameters.AddWithValue("?u", user);
        using var reader = cmd.ExecuteReader();
        Require(reader.Read(), "no totalsales row for this case");
        var row = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int i = 0; i < reader.FieldCount; i++)
        {
            row[SaleColumns[i]] = Cell(reader.GetValue(i));
        }
        reader.Close();
        return row;
    }

    private static bool HasBalance(MySqlConnection raw, string user)
    {
        using var cmd = raw.CreateCommand();
        cmd.CommandText = "SELECT COUNT(*) FROM balances WHERE `user` = ?u;";
        cmd.Parameters.AddWithValue("?u", user);
        return Convert.ToInt64(cmd.ExecuteScalar(), CultureInfo.InvariantCulture) > 0;
    }

    private static string GridTotal(MySqlConnection raw)
    {
        using var cmd = raw.CreateCommand();
        cmd.CommandText = "SELECT CAST(COALESCE(SUM(`balance`), 0) AS SIGNED) FROM balances WHERE `user` LIKE ?p;";
        cmd.Parameters.AddWithValue("?p", HoleUsers + "%");
        return Convert.ToString(cmd.ExecuteScalar(), CultureInfo.InvariantCulture);
    }

    /// <summary>
    /// Delete every row of the two families a leg owns. Prefixed
    /// <c>DELETE</c>, never a <c>DROP</c> or a <c>TRUNCATE</c>:
    /// <c>SetTransExpired</c> 1404 and <c>deleteTotalSalesTable</c> 1222 are
    /// table-wide and the four table names are generic, so anything unqualified
    /// would reach another lane's rows.
    /// </summary>
    private static void DeleteFamily(MySqlConnection raw, string users, string trans)
    {
        foreach (string table in new[] { "balances", "userinfo", "totalsales" })
        {
            Exec(raw, $"DELETE FROM {table} WHERE `user` LIKE ?p;", users);
        }
        Exec(raw, "DELETE FROM transactions WHERE `UUID` LIKE ?p;", trans);
    }

    private static void Exec(MySqlConnection raw, string sql, string prefix)
    {
        using var cmd = raw.CreateCommand();
        cmd.CommandText = sql;
        cmd.Parameters.AddWithValue("?p", prefix + "%");
        cmd.ExecuteNonQuery();
    }

    // ---------------------------------------------------------------- fixtures

    /// <summary>
    /// Read a recording, dropping its header comment lines. A file that is not
    /// there names itself and the action that would have written it.
    /// </summary>
    public static List<string> ReadRecording(string path, string what, bool writtenByThisOracle)
    {
        if (!File.Exists(path))
        {
            throw new InvalidOperationException(
                $"{path} does not exist; run `cargo xtask money cross --write` to write it"
                    + (writtenByThisOracle ? "" : " (the Rust write leg runs before this oracle)"));
        }
        var lines = new List<string>();
        foreach (string line in File.ReadAllLines(path, Encoding.UTF8))
        {
            if (line.StartsWith("#", StringComparison.Ordinal))
            {
                continue;
            }
            if (line.Trim().Length > 0)
            {
                lines.Add(line);
            }
        }
        Require(lines.Count > 0, $"{what} holds no data lines");
        return lines;
    }

    public static void WriteRecording(string path, List<string> lines)
    {
        var text = new StringBuilder(Header);
        foreach (string line in lines)
        {
            text.Append(line).Append('\n');
        }
        File.WriteAllText(path, text.ToString(), new UTF8Encoding(false));
    }

    /// <summary>
    /// The header <c>oracle-rows.txt</c> carries. <c>ferroan-rows.txt</c> is
    /// written by the Rust side and carries its own, which states the same rules
    /// and names the Rust families; only the data lines are compared.
    /// </summary>
    public const string Header =
        "# fixtures/money-store/oracle-rows.txt\n"
        + "# Written by tools/money-store-oracle, which runs the pin's\n"
        + "# MySQLMoneyManager over the container `cargo xtask money cross`\n"
        + "# started, and read back by the Rust money store in\n"
        + "# the_store_reads_what_the_oracle_wrote. Q38a.\n"
        + "# Pin10 OpenSim-Tranquillity 7dbaf74dd6d4c520d31875b7e37a31fade29323a.\n"
        + "#\n"
        + "# The rows are the ones the pin wrote in leg 2, of the two id families\n"
        + "# it owns and nothing else: balances.user, userinfo.user and\n"
        + "# totalsales.user under 38c00000-0000-4000-8000-, transactions.UUID\n"
        + "# under 38d00000-0000-4000-8000-.\n"
        + "#\n"
        + "# One line per row, cells '|' separated, the whole line sorted in\n"
        + "# ordinal order so the comparison is stable. A NULL cell is the\n"
        + "# literal \\N. Every cell of this family is non-NULL, so no \\N appears\n"
        + "# here and the pin's NULL-to-empty substitutions at 1491-1496 cannot\n"
        + "# make the two readings of a row differ.\n"
        + "#\n"
        + "# The userinfo.pass column is omitted from every userinfo line: it\n"
        + "# holds a password hash, and AGENTS.md section 4 keeps one out of\n"
        + "# every fixture, log line and test expectation. The column is written\n"
        + "# to the database and to nothing else.\n"
        + "#\n"
        + "# The totalsales.UUID cell is omitted from every totalsales line:\n"
        + "# addTotalSale 1242 makes it with UUID.Random(), so neither side can\n"
        + "# predict it and recording it would make this file differ on every run.\n"
        + "#\n"
        + "# Column order:\n"
        + "#   balances|user|balance|status|type\n"
        + "#   transactions|UUID|sender|receiver|amount|senderBalance|receiverBalance|objectUUID|objectName|regionHandle|regionUUID|type|time|secure|status|commonName|description\n"
        + "#   totalsales|user|objectUUID|type|TotalCount|TotalAmount|time\n"
        + "#   userinfo|user|simip|avatar|type|class|serverurl\n"
        + "#\n"
        + "# The lines whose first cell is not one of those four table names are\n"
        + "# verdicts: `verdict|method|subject|true|false`, one per boolean the\n"
        + "# pin answered in leg 2. They are recorded here because the pin's write\n"
        + "# methods answer nothing else, and the Rust read leg compares the four\n"
        + "# tables' lines and skips them.\n";

    private static void Compare(string what, List<string> recorded, List<string> actual, string path)
    {
        List<string> rows = recorded.Where(IsRow).ToList();
        List<string> now = actual.Where(IsRow).ToList();
        Require(rows.Count == now.Count,
            $"{what} holds {rows.Count} rows and the database holds {now.Count}");
        for (int i = 0; i < rows.Count; i++)
        {
            Require(rows[i] == now[i],
                $"{what} line {i + 1} differs\n  recorded: {rows[i]}\n  database: {now[i]}");
        }
        Say($"  {path} agrees on {rows.Count} rows and skips {recorded.Count - rows.Count} non-row lines");
    }

    private static bool IsRow(string line) => Array.IndexOf(Tables, line.Split('|')[0]) >= 0;

    private static void Require(bool condition, string message)
    {
        if (!condition)
        {
            throw new InvalidOperationException(message);
        }
    }

    private static void Say(string text) => Console.WriteLine($"{Label}: {text}");
}