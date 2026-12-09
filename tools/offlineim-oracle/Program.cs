// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// One IOfflineIMData call against a database Tranquillity already migrated, the
// POST /offlineim sequence through the pinned Robust connector, or the parser
// probes in Parsers.cs. stdout of a store call is one JSON object. The connection
// string stays in the environment and is not printed.

using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Data;

if (args.Length == 5 && args[0] is ("service" or "service-mysql" or "service-postgres")
    && ushort.TryParse(args[3], out var port) && port != 0)
{
    try
    {
        return ServiceCases.Run(args[1], args[2], port, args[4], args[0]);
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
}

// The parser probes need no database and no port.
if (args.Length == 4 && args[0] == "parsers" && args[1] is ("generate" or "verify"))
{
    try
    {
        return Parsers.Run(args[1], args[2], args[3]);
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
}

if (args.Length != 1 || args[0] is not ("get" or "store" or "count" or "deleteold"))
{
    Console.Error.WriteLine(
        "usage: OfflineIMOracle get|store|count|deleteold, or "
        + "service|service-mysql|service-postgres generate|verify <pin> <port> <fixture>, or "
        + "parsers generate|verify <pin> <fixture>");
    return 2;
}

string backend = Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_BACKEND") ?? "";
string ado = Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_ADO") ?? "";
string realm = Environment.GetEnvironmentVariable("FERROAN_OFFLINEIM_REALM");
if (string.IsNullOrEmpty(realm))
    realm = "im_offline";
if (backend.Length == 0 || ado.Length == 0)
{
    Console.Error.WriteLine("FERROAN_OFFLINEIM_BACKEND and FERROAN_OFFLINEIM_ADO are required");
    return 2;
}

try
{
    string text = Console.In.ReadToEnd();
    if (text.Length > 1024 * 1024)
        throw new InvalidOperationException("json is larger than 1 MiB");
    IOfflineIMData plugin = Open(backend, ado, realm);
    switch (args[0])
    {
        case "get":
            JsonNode body = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
            Write(new JsonObject { ["rows"] = Rows(plugin.Get("PrincipalID", Text(body, "principal"))) });
            break;
        case "store":
            JsonNode store = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
            Write(new JsonObject { ["stored"] = plugin.Store(ToData(store)) });
            break;
        case "count":
            JsonNode count = JsonNode.Parse(text) ?? throw new InvalidOperationException("empty json");
            Write(new JsonObject { ["count"] = plugin.GetCount("PrincipalID", Text(count, "principal")) });
            break;
        case "deleteold":
            plugin.DeleteOld();
            Write(new JsonObject { ["deleted_old"] = true });
            break;
        default:
            Console.Error.WriteLine("unknown offline IM operation");
            return 2;
    }
}
catch (Exception error)
{
    Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
    return 1;
}

return 0;

static IOfflineIMData Open(string backend, string ado, string realm) => backend switch
{
    "sqlite" => new OpenSim.Data.SQLite.SQLiteOfflineIMData(ado, realm),
    "mysql" => new OpenSim.Data.MySQL.MySQLOfflineIMData(ado, realm),
    "postgres" => new OpenSim.Data.PGSQL.PGSQLOfflineIMData(ado, realm),
    _ => throw new InvalidOperationException("backend must be sqlite, mysql or postgres"),
};

static JsonArray Rows(OfflineIMData[] rows)
{
    var array = new JsonArray();
    if (rows == null)
        return array;
    foreach (OfflineIMData row in rows)
    {
        var data = new JsonObject();
        if (row.Data != null)
        {
            foreach (KeyValuePair<string, string> pair in row.Data)
                data[pair.Key] = pair.Value ?? "";
        }
        array.Add(new JsonObject
        {
            ["principal"] = row.PrincipalID.ToString(),
            ["from"] = row.FromID.ToString(),
            ["data"] = data,
        });
    }
    return array;
}

static OfflineIMData ToData(JsonNode body)
{
    var data = new Dictionary<string, string>();
    if (body["data"] is JsonObject fields)
    {
        foreach (KeyValuePair<string, JsonNode> pair in fields)
            data[pair.Key] = pair.Value == null ? "" : pair.Value.GetValue<string>();
    }
    return new OfflineIMData
    {
        PrincipalID = UUID.Parse(Text(body, "principal")),
        FromID = UUID.Parse(Text(body, "from")),
        Data = data,
    };
}

static string Text(JsonNode body, string name)
{
    var value = body[name] ?? throw new InvalidOperationException("missing " + name);
    if (value is not JsonValue)
        throw new InvalidOperationException(name + " is not a string");
    return value.ToString().Trim('"');
}

static void Write(JsonObject obj) =>
    Console.WriteLine(obj.ToJsonString(new JsonSerializerOptions { WriteIndented = false }));

static string Scrub(string text)
{
    var lower = text.ToLowerInvariant();
    int at = lower.IndexOf("password", StringComparison.Ordinal);
    return at < 0 ? text : text[..at] + "password=redacted";
}