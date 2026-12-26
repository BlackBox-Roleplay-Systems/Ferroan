// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q224 (P2.0e4.w1) parcel legs: a non-default parcel with an access list and
// a third parcel the pin stores and then removes through its own
// `RemoveLandObject`, on all three backends. The Q75/Q75b swap's
// `SwapParcelLand` writes one default whole-region parcel and no access rows,
// and this row's evidence needs both, so the legs live here rather than beside
// it: the swap's fixture files and its commands are untouched, and Q668's
// linkset legs have their own file for the same reason.
//
// Three parcels and two regions. The pin writes `CutParcel` and `RemovedParcel`
// into `PinRegion`; Ferroan writes the same two parcels into `FerroanRegion` in
// the swap's second database, because `land` and `landaccesslist` key on the
// parcel UUID alone and carry no region in the key. The pin then removes
// `RemovedParcel` from its own region, after Ferroan has loaded both parcels
// out of it, so the removal is the last write on either side and the two dumps
// differ only in the region text.
//
// The dump is the raw cells of both tables, in the format
// `mysql-raw-dump`/`postgres-raw-dump` use, scoped to the region and to the two
// parcels the fixture names: a removal that leaves access rows standing has to
// be visible, and those rows are the removed parcel's, not the stored one's.
// The load is the pin's own `LoadLandObjects` reading of that store, which is
// what decides whether an orphan access row is ever returned.
//
// What the three backends do with a removal is not the same, and the fixture
// records each one rather than a single expected shape:
//   SQLite   (1029-1067) deletes the `land` row and every `landaccesslist` row
//            of that parcel, in one `Commit()`.
//   PostgreSQL (869-887) deletes the same two, on two connections, no transaction.
//   MySQL    (759-777) deletes the `land` row and nothing else, so the removed
//            parcel's access rows stand as orphans on that backend alone.
// Every backend's `LoadLandObjects` selects the region's `land` rows first and
// reads access rows only for a parcel that is there, so an orphan is never
// returned and the load sections agree across the three.
using System.Data.Common;
using System.Data.SQLite;
using System.Globalization;
using System.Text.Json;
using MySqlConnector;
using Npgsql;
using OpenMetaverse;
using OpenSim.Data.MySQL;
using OpenSim.Data.PGSQL;
using OpenSim.Data.SQLite;
using OpenSim.Framework;

/// <summary>
/// The Q224 parcel store, removal and read legs. Every command takes the same
/// arguments the swap's equivalent commands take, so the xtask drives all three
/// backends the same way.
/// </summary>
static class ParcelLegs
{
    /// <summary>
    /// The non-default parcel: a 32-cell bitmap, an area of 512 m2 and the access
    /// list. It is not the default whole-region parcel by any of those three, not
    /// by its local id: Ferroan's write side loads the pin's rows through
    /// `ParcelMap`, whose `insert` renumbers a stored parcel to its position in
    /// the vector, so the two parcels carry the ids that renumbering gives — 1 and
    /// 2 — and the pin writes the same two.
    /// </summary>
    public const string CutParcel = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0224";
    /// <summary>The parcel stored and then removed.</summary>
    public const string RemovedParcel = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0225";
    public const string Owner = "eeeeeeee-eeee-eeee-eeee-eeeeeeee022a";
    public const string AllowedAgent = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0226";
    public const string BannedAgent = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0227";
    public const string ExpiringAgent = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0228";
    public const string RemovedAgent = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0229";
    /// <summary>The region the pin writes.</summary>
    public const string PinRegion = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0771";
    /// <summary>The region Ferroan writes, in the swap's second database.</summary>
    public const string FerroanRegion = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0772";
    /// <summary>The expiring entry's epoch seconds; nonzero is the point.</summary>
    public const int CutExpiry = 1700000600;
    public const int RemovedExpiry = 1700000700;
    /// <summary>32 claimed cells of a 4096-cell 256 m grid, so 512 m2 of area.</summary>
    public const int CutArea = 512;
    public const int ClaimedCells = 32;

    // ---------------------------------------------------------------- SQLite

    public static void StoreSqlite(string path, string regionText)
    {
        SQLiteSimulationData store = new SQLiteSimulationData();
        List<string> notes = new();
        try
        {
            store.Initialise(SqliteConnection(path));
            UUID region = Region(regionText);
            notes.Add(Attempt(() => store.StoreLandObject(new FixtureLand(Cut(regionText), region))));
            notes.Add(Attempt(() => store.StoreLandObject(new FixtureLand(Removed(regionText), region))));
        }
        finally
        {
            store.Dispose();
        }
        WriteNotes(notes);
    }

    public static void RemoveSqlite(string path, string parcelText)
    {
        SQLiteSimulationData store = new SQLiteSimulationData();
        try
        {
            store.Initialise(SqliteConnection(path));
            store.RemoveLandObject(new UUID(parcelText));
        }
        finally
        {
            store.Dispose();
        }
    }

    public static void DumpSqlite(string path, string regionText, string pin)
    {
        Console.WriteLine("# pin " + pin);
        using SQLiteConnection db = new SQLiteConnection(SqliteConnection(path));
        db.Open();
        Dump(db, "land",
            "SELECT * FROM land WHERE RegionUUID = @region ORDER BY UUID",
            ("@region", regionText));
        Dump(db, "landaccesslist",
            "SELECT * FROM landaccesslist WHERE LandUUID IN (@cut, @removed) ORDER BY LandUUID, AccessUUID, Flags",
            ("@cut", CutParcel), ("@removed", RemovedParcel));
    }

    public static void LoadSqlite(string path, string regionText, string pin)
    {
        SQLiteSimulationData store = new SQLiteSimulationData();
        try
        {
            store.Initialise(SqliteConnection(path));
            WriteLoad(store.LoadLandObjects(new UUID(regionText)), regionText, pin);
        }
        finally
        {
            store.Dispose();
        }
    }

    static string SqliteConnection(string path) =>
        "Data Source=" + Path.GetFullPath(path) + ";Version=3;";

    // ---------------------------------------------------------------- MySQL

    public static void StoreMysql(string ado, string regionText)
    {
        MySQLSimulationData store = new MySQLSimulationData();
        List<string> notes = new();
        try
        {
            store.Initialise(ado);
            UUID region = Region(regionText);
            notes.Add(Attempt(() => store.StoreLandObject(new FixtureLand(Cut(region.ToString()), region))));
            notes.Add(Attempt(() => store.StoreLandObject(new FixtureLand(Removed(region.ToString()), region))));
        }
        finally
        {
            store.Dispose();
        }
        WriteNotes(notes);
    }

    public static void RemoveMysql(string ado, string parcelText)
    {
        MySQLSimulationData store = new MySQLSimulationData();
        try
        {
            store.Initialise(ado);
            store.RemoveLandObject(new UUID(parcelText));
        }
        finally
        {
            store.Dispose();
        }
    }

    public static void DumpMysql(string ado, string regionText, string pin)
    {
        Console.WriteLine("# pin " + pin);
        using MySqlConnection db = new MySqlConnection(ado);
        db.Open();
        Dump(db, "land",
            "SELECT * FROM land WHERE RegionUUID = @region ORDER BY UUID",
            ("@region", regionText));
        Dump(db, "landaccesslist",
            "SELECT * FROM landaccesslist WHERE LandUUID IN (@cut, @removed) ORDER BY LandUUID, AccessUUID, Flags",
            ("@cut", CutParcel), ("@removed", RemovedParcel));
    }

    public static void LoadMysql(string ado, string regionText, string pin)
    {
        MySQLSimulationData store = new MySQLSimulationData();
        try
        {
            store.Initialise(ado);
            WriteLoad(store.LoadLandObjects(Region(regionText)), regionText, pin);
        }
        finally
        {
            store.Dispose();
        }
    }

    // ---------------------------------------------------------- PostgreSQL

    public static void StorePostgres(string ado, string regionText)
    {
        PGSQLSimulationData store = new PGSQLSimulationData();
        List<string> notes = new();
        try
        {
            store.Initialise(ado);
            Guid region = Region(regionText).Guid;
            notes.Add(Attempt(() => store.StoreLandObject(new FixtureLand(Cut(regionText), new UUID(region)))));
            notes.Add(Attempt(() => store.StoreLandObject(new FixtureLand(Removed(regionText), new UUID(region)))));
        }
        finally
        {
            store.Dispose();
        }
        WriteNotes(notes);
    }

    public static void RemovePostgres(string ado, string parcelText)
    {
        PGSQLSimulationData store = new PGSQLSimulationData();
        try
        {
            store.Initialise(ado);
            store.RemoveLandObject(new UUID(parcelText));
        }
        finally
        {
            store.Dispose();
        }
    }

    public static void DumpPostgres(string ado, string regionText, string pin)
    {
        Console.WriteLine("# pin " + pin);
        using NpgsqlConnection db = new NpgsqlConnection(ado);
        db.Open();
        Dump(db, "land",
            "SELECT * FROM land WHERE \"RegionUUID\" = :region ORDER BY \"UUID\"",
            ("region", Region(regionText).Guid));
        Dump(db, "landaccesslist",
            "SELECT * FROM landaccesslist WHERE \"LandUUID\" IN (:cut, :removed) ORDER BY \"LandUUID\", \"AccessUUID\", \"Flags\"",
            ("cut", new UUID(CutParcel).Guid), ("removed", new UUID(RemovedParcel).Guid));
    }

    public static void LoadPostgres(string ado, string regionText, string pin)
    {
        PGSQLSimulationData store = new PGSQLSimulationData();
        try
        {
            store.Initialise(ado);
            WriteLoad(store.LoadLandObjects(Region(regionText)), regionText, pin);
        }
        finally
        {
            store.Dispose();
        }
    }

    /// <summary>
    /// One <c>StoreLandObject</c>, and what its access-list half did. The note
    /// goes to stdout and the xtask puts it at the head of the fixture, so a
    /// backend that cannot write an access list says so in the file rather than
    /// leaving an empty table to be read as a skipped write.
    ///
    /// On PostgreSQL that half always throws. <c>CreateLandAccessParameters</c>
    /// (PGSQLSimulationData.cs 1778-1790) hands an <c>AccessList</c> enum to
    /// <c>PGSQLManager.CreateParameter</c>, whose <c>DbtypeFromType</c> (65-117)
    /// has no arm for an enum and falls through to <c>NpgsqlDbType.Varchar</c>
    /// at 116, and Npgsql refuses to write an enum value as varchar. The
    /// exception surfaces at <c>ExecuteNonQuery</c>, after the <c>land</c> insert
    /// has committed on its own connection (841-847), so the store leaves the
    /// parcel's row and no access rows. The access list is therefore not
    /// storable through the pin on that backend at all, and Ferroan's arm — which
    /// binds the flags as an integer — is the only one that can write one there.
    /// </summary>
    static string Attempt(Action store)
    {
        try
        {
            store();
            return "# access-list write: ok";
        }
        catch (Exception error)
        {
            return "# access-list write: " + error.GetType().Name + ": " + error.Message;
        }
    }

    static void WriteNotes(List<string> notes)
    {
        foreach (string note in notes)
            Console.WriteLine(note);
    }

    // ------------------------------------------------------------- the two parcels

    /// <summary>
    /// The pin's two parcels. The cut is not the default whole-region parcel:
    /// local id 2, a 32-cell bitmap and an access list of one allowed agent, one
    /// banned agent and one allowed agent whose entry carries an expiry. The
    /// removed parcel carries one access row of its own, so a backend that leaves
    /// access rows standing shows them.
    /// </summary>
    static LandData Cut(string regionText)
    {
        var data = Base();
        data.GlobalID = new UUID(CutParcel);
        data.LocalID = 1;
        data.Area = CutArea;
        data.Name = "Q224 cut";
        data.Description = "A parcel that is not the default whole-region one";
        data.Bitmap = Bitmap(0);
        data.ParcelAccessList.Add(new LandAccessEntry
        {
            AgentID = new UUID(AllowedAgent),
            Expires = 0,
            Flags = AccessList.Access,
        });
        data.ParcelAccessList.Add(new LandAccessEntry
        {
            AgentID = new UUID(BannedAgent),
            Expires = 0,
            Flags = AccessList.Ban,
        });
        data.ParcelAccessList.Add(new LandAccessEntry
        {
            AgentID = new UUID(ExpiringAgent),
            Expires = CutExpiry,
            Flags = AccessList.Access,
        });
        return data;
    }

    static LandData Removed(string regionText)
    {
        var data = Base();
        data.GlobalID = new UUID(RemovedParcel);
        data.LocalID = 2;
        data.Area = CutArea;
        data.Name = "Q224 removed";
        data.Description = "Stored, then removed through RemoveLandObject";
        data.Bitmap = Bitmap(ClaimedCells);
        data.ParcelAccessList.Add(new LandAccessEntry
        {
            AgentID = new UUID(RemovedAgent),
            Expires = RemovedExpiry,
            Flags = AccessList.Access,
        });
        return data;
    }

    static LandData Base() => new LandData
    {
        OwnerID = new UUID(Owner),
        ClaimDate = 1700000000,
        Dwell = 15,
    };

    /// <summary>
    /// <paramref name="firstCell"/> is where the 32 claimed cells start, so the
    /// two parcels claim disjoint cells and neither is the all-ones default
    /// bitmap. A cell is one bit, 4 m across, 16 m2, which is why the area is 512.
    /// </summary>
    static byte[] Bitmap(int firstCell)
    {
        byte[] bitmap = new byte[512];
        for (int cell = firstCell; cell < firstCell + ClaimedCells; cell++)
            bitmap[cell / 8] |= (byte)(1 << (cell % 8));
        return bitmap;
    }

    static UUID Region(string text)
    {
        if (!UUID.TryParse(text, out UUID region))
            throw new ArgumentException("region id is not a UUID");
        return region;
    }

    // ------------------------------------------------------------- the writers

    static void Dump(DbConnection db, string table, string sql, params (string Name, object Value)[] parameters)
    {
        using DbCommand command = db.CreateCommand();
        command.CommandText = sql;
        foreach ((string name, object value) in parameters)
        {
            DbParameter parameter = command.CreateParameter();
            parameter.ParameterName = name;
            parameter.Value = value;
            command.Parameters.Add(parameter);
        }

        using DbDataReader reader = command.ExecuteReader();
        string[] columns = new string[reader.FieldCount];
        for (int index = 0; index < columns.Length; index++)
            columns[index] = reader.GetName(index);
        List<string> rows = new List<string>();
        while (reader.Read())
        {
            string[] cells = new string[reader.FieldCount];
            for (int index = 0; index < cells.Length; index++)
                cells[index] = Cell(reader.GetValue(index));
            rows.Add(string.Join("|", cells));
        }

        Console.WriteLine("# {0} columns: {1}", table, string.Join(", ", columns));
        Console.WriteLine("# {0} rows: {1}", table, rows.Count);
        foreach (string row in rows)
            Console.WriteLine(row);
    }

    static string Cell(object value) => value switch
    {
        null => "NULL",
        DBNull => "NULL",
        byte[] bytes => Convert.ToHexString(bytes).ToLowerInvariant(),
        bool flag => flag ? "true" : "false",
        string text => Escape(text),
        DateTime stamp => stamp.ToString("yyyy-MM-dd HH:mm:ss.fffffff", CultureInfo.InvariantCulture),
        IFormattable number => number.ToString(null, CultureInfo.InvariantCulture),
        _ => Convert.ToString(value, CultureInfo.InvariantCulture) ?? "NULL",
    };

    static string Escape(string text) => text
        .Replace("\\", "\\\\")
        .Replace("|", "\\|")
        .Replace("\n", "\\n")
        .Replace("\r", "\\r")
        .Replace("\t", "\\t");

    /// <summary>
    /// The pin's own reading of the store, and the two facts the row's open
    /// question about the access flag turns on: what the enum's members are
    /// called and what they hold, which the pinned tree does not declare
    /// (`AccessList` comes from the OpenMetaverse package), and what an access
    /// entry reads back as on each backend. SQLite's `landaccesslist` has no
    /// `Expires` column, so its entries read back with `expires` 0.
    /// </summary>
    static void WriteLoad(List<LandData> parcels, string regionText, string pin)
    {
        Console.WriteLine(JsonSerializer.Serialize(new
        {
            pin,
            region = regionText,
            access_enum = new
            {
                access = new { name = AccessList.Access.ToString(), value = (uint)AccessList.Access },
                ban = new { name = AccessList.Ban.ToString(), value = (uint)AccessList.Ban },
            },
            parcels = parcels.Select(Fields),
        }, new JsonSerializerOptions { WriteIndented = true }));
    }

    static object Fields(LandData p) => new
    {
        id = p.GlobalID.ToString(),
        local_id = p.LocalID,
        name = p.Name,
        area = p.Area,
        bitmap = Convert.ToHexString(p.Bitmap).ToLowerInvariant(),
        owner = p.OwnerID.ToString(),
        claim_date = p.ClaimDate,
        dwell = p.Dwell,
        access = p.ParcelAccessList.Select(e => new
        {
            agent = e.AgentID.ToString(),
            flags = (uint)e.Flags,
            expires = e.Expires,
        }),
    };
}