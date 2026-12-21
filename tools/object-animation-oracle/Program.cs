// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The probes the Q477 object-animation row's port rests on, committed so a
// later reader can re-run them instead of taking docs/found/Q477.md's word
// for them. Four families, in transcript order:
//
//   the enums the inventory resolution compares (AssetType.Animation and
//   InventoryType.Animation, plus AssetType.Texture as the measured
//   non-Animation type the wrong-type refusal rides),
//   the .NET Dictionary slot model the pin's Animations/AnimationsNames pair
//   enumerates in — insertion order, a removed slot skipped, freed slots
//   reused most recently freed first — which is what the recording's order
//   cases and stored_scene's AnimationSet model; a widened block answers the
//   review round's collision query — the hash weights every byte, the
//   flagged id families carry distinct hashes, and the slot history holds on
//   leading-byte and recording-planted ids through a 40-entry resize stress;
//   an emptied-and-restarted block measures the two histories stored_scene's
//   emptied-set case rests on — the freed slots surviving the emptying, the
//   restarts answering reversed against the order they were started in, and
//   a fresh dictionary's baseline —
//   the UUID.TryParse grammar the stop argument's key rule rides, and
//   the serialized name path's cap: SerializeAnimations'
//   `Util.StringToBytes(kvp.Value, 64)` binds Util's ReadOnlySpan overload —
//   the string+format overload above it is commented out at the pin — which
//   is `Utils.StringToBytes(str, MaxLength)`, so a name writes verbatim,
//   capped at 63 UTF-8 bytes at a character boundary with the NUL the
//   `len = str.Length - 1` step reserves.
//
// The pin-side bindings are source-line checks against the FERROAN_REF
// checkout, as tools/object-say-oracle makes them: the probe compiles no pin
// project, so only the run needs the checkout, and every line the port's
// citations rest on is re-read there — including the commented-out overload,
// because uncommenting it would change which overload the name path binds
// and this probe's chain with it. The OpenMetaverse assemblies are the
// UtopiaSkye 1.2.9 packages REFERENCES.md names as the build Tranquillity
// ships, so UUID.TryParse, the enums and Utils.StringToBytes are the pinned
// ones. The probe writes no fixture and is not part of cargo xtask check;
// it prints the transcript this repository's documents quote.

using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using OpenMetaverse;

string want = ReferencePins.Revision("OpenSim-Tranquillity");
string root = Environment.GetEnvironmentVariable("FERROAN_REF") ?? "";
if (!Path.IsPathFullyQualified(root))
{
    Console.Error.WriteLine("set FERROAN_REF to an absolute path naming the reference checkouts root");
    return 1;
}
string checkout = Path.Combine(root, "OpenSim-Tranquillity");
if (!File.Exists(Path.Combine(checkout, "Source/OpenSim.Framework/Util.cs")))
{
    Console.Error.WriteLine("FERROAN_REF does not name a Tranquillity checkout");
    return 1;
}
if (Git(checkout, "rev-parse", "HEAD") != want)
{
    Console.Error.WriteLine("pin mismatch: the checkout is not at the revision REFERENCES.md records");
    return 1;
}
if (Git(checkout, "status", "--porcelain").Length != 0)
{
    Console.Error.WriteLine("checkout is dirty");
    return 1;
}

string part = File.ReadAllText(Path.Combine(checkout, "Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs"));
string util = File.ReadAllText(Path.Combine(checkout, "Source/OpenSim.Framework/Util.cs"));
string inventory = File.ReadAllText(Path.Combine(checkout, "Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs"));

Check(part, "if (!UUID.TryParse(anim, out UUID animId))", "the stop key's parse call");
Check(part, "if (anim.Equals(kvp.Value, StringComparison.InvariantCultureIgnoreCase))", "the name scan's fold");
Check(part, "public Dictionary<UUID, int> Animations = null;", "the ids dictionary field");
Check(part, "public Dictionary<UUID, string> AnimationsNames = null;", "the names dictionary field");
Check(part, "byte[] str = Util.StringToBytes(kvp.Value, 64);", "the serializer's name path");
Check(util, "public static byte[] StringToBytes(ReadOnlySpan<char> str, int MaxLength)", "the span overload the name path binds");
Check(util, "return Utils.StringToBytes(str, MaxLength);", "the span overload's body");
Check(util, "    /*\n    [MethodImpl(MethodImplOptions.AggressiveInlining)]\n    public static byte[] StringToBytes(string str, int MaxLength, params object[] args)", "the string+format overload staying commented out — uncommenting it changes which overload the name path binds");
Check(inventory, "if (item.Type == type && name.Equals(item.Name, StringComparison.Ordinal))", "the inventory resolution's type and ordinal-name filter");

Console.WriteLine("== binding ==");
Console.WriteLine("runtime " + RuntimeInformation.FrameworkDescription);
Console.WriteLine("pin OpenSim-Tranquillity " + want);
Console.WriteLine("checkout clean at HEAD; nine source lines re-read");

Console.WriteLine("== enums ==");
Console.WriteLine("asset-type animation " + (int)AssetType.Animation);
Console.WriteLine("inventory-type animation " + (int)InventoryType.Animation);
Console.WriteLine("asset-type texture " + (int)AssetType.Texture);

Console.WriteLine("== dictionary slot model ==");
{
    // The pin's pair, both dictionaries written and read the way
    // AddAnimation and RemoveAnimation write them: an add inserts into both,
    // a removal deletes from both, and every read answers the names
    // dictionary's enumeration, which the ids dictionary's matches slot for
    // slot under that history.
    var ids = new Dictionary<UUID, int>();
    var names = new Dictionary<UUID, string>();
    int next = 1;
    void Add(char suffix, string name)
    {
        UUID id = UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be" + suffix);
        ids[id] = next;
        names[id] = name;
        next++;
    }
    string Order() => string.Join(",", names.Select(kvp => kvp.Value));
    string IdsOrder() => string.Join(",", ids.Select(kvp => kvp.Key));
    Add('1', "walk");
    Add('2', "sit");
    Add('3', "run");
    Console.WriteLine("three inserts: names " + Order() + " ids " + IdsOrder());
    names.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be2"));
    ids.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be2"));
    Console.WriteLine("remove the middle: names " + Order() + " ids " + IdsOrder());
    Add('4', "hover");
    Console.WriteLine("insert after the removal: names " + Order() + " ids " + IdsOrder());
    names.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be1"));
    ids.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be1"));
    Console.WriteLine("remove the first: names " + Order() + " ids " + IdsOrder());
    Add('5', "crouch");
    Console.WriteLine("insert again: names " + Order() + " ids " + IdsOrder());
}

Console.WriteLine("== dictionary slot model: widened id families ==");
{
    // The review round queried the history above: every id it runs — and
    // every asset id the recording plants (tools/script-oracle's
    // ObjectAnimation.cs, 00000000-…-477000a1..a8) — differs only in its
    // last byte, so had the pinned UUID's hash ignored the trailing bytes
    // they would all land in one bucket and the observed order could not
    // tell insertion order from a collision. Four measurements settle it on
    // the packages the history above runs.

    // The hash weights every byte: one byte set at a time from the zero
    // uuid, each with its own weight; a hash that ignored a byte would
    // print the zero uuid's own 0 for it.
    Console.WriteLine("-- hash structure: one byte set at a time --");
    for (int byteIndex = 0; byteIndex < 16; byteIndex++)
    {
        char[] hex = new string('0', 32).ToCharArray();
        hex[byteIndex * 2] = '0';
        hex[byteIndex * 2 + 1] = '1';
        string s = new string(hex);
        UUID one = UUID.Parse(s.Substring(0, 8) + "-" + s.Substring(8, 4) + "-" +
                              s.Substring(12, 4) + "-" + s.Substring(16, 4) + "-" +
                              s.Substring(20, 12));
        Console.WriteLine($"byte {byteIndex,2}: hash {one.GetHashCode()}");
    }

    // The three flagged families: the oracle family is the history above's,
    // the leading family differs in its first bytes, and the record family
    // is the recording's planted asset ids a1..a8. Each family's hashes are
    // pairwise distinct — no bucket is shared inside any family, so the
    // histories run unconfounded.
    string[] oracleIds =
    {
        "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be0",
        "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be1",
        "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be2",
    };
    string[] leadIds =
    {
        "a1000000-0000-0000-0000-000000000000",
        "00b20000-0000-0000-0000-000000000000",
        "0000c300-0000-0000-0000-000000000000",
    };
    string[] recordIds =
    {
        "00000000-0000-0000-0000-0000477000a1",
        "00000000-0000-0000-0000-0000477000a2",
        "00000000-0000-0000-0000-0000477000a3",
        "00000000-0000-0000-0000-0000477000a4",
        "00000000-0000-0000-0000-0000477000a5",
        "00000000-0000-0000-0000-0000477000a6",
        "00000000-0000-0000-0000-0000477000a7",
        "00000000-0000-0000-0000-0000477000a8",
    };
    Console.WriteLine("-- family hashes --");
    foreach ((string label, string[] ids) in new[]
             { ("oracle ", oracleIds), ("leading", leadIds), ("record ", recordIds) })
    {
        int[] hashes = ids.Select(id => UUID.Parse(id).GetHashCode()).ToArray();
        Console.WriteLine($"{label}: [{string.Join(", ", hashes)}] " +
                          $"all-distinct = {hashes.Distinct().Count() == hashes.Length}");
    }

    // The slot history on the widened families: the shape the history above
    // runs — three inserts, the middle removed, an insert that lands in the
    // freed slot, the first survivor removed — answering identically for ids
    // that differ in their leading bytes and for the recording's planted
    // asset ids.
    void History(string label, string[] ids)
    {
        var d = new Dictionary<UUID, string>();
        d[UUID.Parse(ids[0])] = "a";
        d[UUID.Parse(ids[1])] = "b";
        d[UUID.Parse(ids[2])] = "c";
        Console.WriteLine($"{label} three inserts    : [{string.Join(",", d.Select(kv => kv.Value))}]");
        d.Remove(UUID.Parse(ids[1]));
        Console.WriteLine($"{label} remove the middle : [{string.Join(",", d.Select(kv => kv.Value))}]");
        d[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be9")] = "d";
        Console.WriteLine($"{label} insert after     : [{string.Join(",", d.Select(kv => kv.Value))}]");
        d.Remove(UUID.Parse(ids[0]));
        Console.WriteLine($"{label} remove the first  : [{string.Join(",", d.Select(kv => kv.Value))}]");
    }
    History("leading-byte ids  ", leadIds);
    History("recording asset ids", recordIds);

    // The stress: 40 inserts through repeated resizes, every third removed,
    // then five re-inserts printed after each — the free list reuses the
    // most recently freed slot exactly, and the enumeration keeps insertion
    // order through the growth.
    Console.WriteLine("-- resize and free-list stress --");
    var d2 = new Dictionary<UUID, string>();
    for (int i = 0; i < 40; i++)
        d2[UUID.Parse($"3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3b{i:x2}")] = i.ToString("00");
    Console.WriteLine("40 inserts    : [" + string.Join(",", d2.Select(kv => kv.Value)) + "]");
    for (int i = 2; i < 40; i += 3)
        d2.Remove(UUID.Parse($"3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3b{i:x2}"));
    Console.WriteLine("every 3rd out : [" + string.Join(",", d2.Select(kv => kv.Value)) + "]");
    for (int i = 0; i < 5; i++)
    {
        d2[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be" + (char)('a' + i))] = (100 + i).ToString();
        Console.WriteLine($"after insert {100 + i} : [" + string.Join(",", d2.Select(kv => kv.Value)) + "]");
    }
}

Console.WriteLine("== dictionary slot model: emptied and restarted ==");
{
    // The two histories stored_scene.rs's
    // an_emptied_set_reuses_its_slots_in_reverse_of_insertion_order rests
    // on: a set emptied and then restarted answers its next starts reversed
    // against the order they were started in, on the runtime the pin ships
    // on. Count and Capacity print beside the emptying because this is the
    // case a `Remove` that released its entries at zero count would show —
    // Capacity holding the grown value says the entries array and the
    // buckets survive, and the freed slots are what the next inserts reuse.
    // The fresh pair at the end is the baseline the reversed answers differ
    // from: no history, the starts enumerate as started.

    // The three-entry history, the Rust case's own shape: insert a, b, c,
    // remove all three in insertion order, start d and e. The free list is
    // [0, 1, 2] with its head at 2, so d takes the last freed slot and e
    // the one before it, and the enumeration walks the slots in array
    // order: [e, d], not the insertion pair [d, e].
    var emptied = new Dictionary<UUID, string>();
    emptied[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be1")] = "a";
    emptied[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be2")] = "b";
    emptied[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be3")] = "c";
    Console.WriteLine("three inserts: [" + string.Join(",", emptied.Select(kv => kv.Value)) + "]");
    emptied.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be1"));
    emptied.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be2"));
    emptied.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be3"));
    Console.WriteLine($"all three removed: Count={emptied.Count} Capacity={emptied.Capacity}");
    emptied[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be4")] = "d";
    emptied[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be5")] = "e";
    Console.WriteLine("two starts after the emptying: ["
                      + string.Join(",", emptied.Select(kv => kv.Value))
                      + "] Count=" + emptied.Count + " Capacity=" + emptied.Capacity);

    // The two-entry history: start x and y, stop both, start both again —
    // the restarts take the freed slots, x the last freed and y the one
    // before, so the enumeration answers [y, x], reversed against the order
    // the starts were made in.
    var pair = new Dictionary<UUID, string>();
    pair[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be6")] = "x";
    pair[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be7")] = "y";
    Console.WriteLine("two inserts: [" + string.Join(",", pair.Select(kv => kv.Value)) + "]");
    pair.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be6"));
    pair.Remove(UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be7"));
    Console.WriteLine($"both removed: Count={pair.Count} Capacity={pair.Capacity}");
    pair[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be6")] = "x";
    pair[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be7")] = "y";
    Console.WriteLine("the two restarted: ["
                      + string.Join(",", pair.Select(kv => kv.Value))
                      + "] Count=" + pair.Count + " Capacity=" + pair.Capacity);

    // The baseline: the same two starts on a dictionary with no history
    // enumerate as started, which is what the reversed answers above differ
    // from — the reversal is free-list reuse, not the enumeration's shape.
    var fresh = new Dictionary<UUID, string>();
    fresh[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be6")] = "x";
    fresh[UUID.Parse("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be7")] = "y";
    Console.WriteLine("fresh baseline, no history: [" + string.Join(",", fresh.Select(kv => kv.Value)) + "]");
}

Console.WriteLine("== uuid.TryParse grammar ==");
{
    string[] forms =
    {
        "3c59f7fe9dc847f98aafa9dd1fbc3bef",              // compact, lower
        "3C59F7FE9DC847F98AAFA9DD1FBC3BEF",              // compact, upper
        "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef",          // dashed, lower
        "3C59F7FE-9DC8-47F9-8AAF-A9DD1FBC3BEF",          // dashed, upper
        "3C59f7Fe-9Dc8-47f9-8AAf-a9DD1fbC3bEf",          // mixed case
        "  3c59f7fe9dc847f98aafa9dd1fbc3bef  ",          // surrounding spaces
        " 3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef ",        // spaces, dashed
        "\t3c59f7fe9dc847f98aafa9dd1fbc3bef",            // leading tab
        "\n3c59f7fe9dc847f98aafa9dd1fbc3bef",            // leading newline
        "\u00a03c59f7fe9dc847f98aafa9dd1fbc3bef",            // leading non-breaking space
        "3c59f7fe 9dc847f98aafa9dd1fbc3bef",             // inner space
        "{3c59f7fe9dc847f98aafa9dd1fbc3bef}",            // braces
        "urn:uuid:3c59f7fe9dc847f98aafa9dd1fbc3bef",     // urn prefix
        "3c59f7fe9dc847f98aafa9dd1fbc3be",               // 31 hex digits
        "3c59f7fe9dc847f98aafa9dd1fbc3befa",             // 33 hex digits
        "3c59f7fe9dc847f98aafa9dd1fbc3beg",              // a non-hex digit
        "",                                              // empty
        "00000000000000000000000000000000",              // nil, compact
        "00000000-0000-0000-0000-000000000000",          // nil, dashed
        "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be",           // dashed, short last group
    };
    foreach (string form in forms)
    {
        bool parsed = UUID.TryParse(form, out UUID value);
        string answer = parsed
            ? "parsed " + value + (value.Equals(UUID.Zero) ? " nil" : "")
            : "refused";
        Console.WriteLine("try-parse \"" + Escape(form) + "\" -> " + answer);
    }
}

Console.WriteLine("== serialized name path ==");
Show("ascii3", "abc");
Show("ascii63", new string('a', 63));
Show("ascii64", new string('a', 64));
Show("ascii70", new string('a', 70));
Show("eacute40", new string('é', 40));
Show("cjk40", new string('中', 40));
Show("cjk70", new string('中', 70));
Show("mixed", new string('a', 40) + new string('中', 10));
Show("brace", "{x}");
Show("bracepair", "{{a}}");
Show("brace-word", "{walk}");
Show("empty", "");

return 0;

void Show(string label, string name)
{
    // The pin's chain at the active overload: the serializer's
    // `Util.StringToBytes(kvp.Value, 64)` on a string binds Util's
    // `StringToBytes(ReadOnlySpan<char>, int)` — the string+format overload
    // is commented out at the pin, checked above — which is
    // `Utils.StringToBytes(str, MaxLength)`, and the serializer's
    // `len = str.Length - 1` then reserves the NUL.
    byte[] bytes = Utils.StringToBytes(name.AsSpan(), 64);
    int len = bytes.Length - 1;
    Console.WriteLine(
        "name " + label + ": utf16=" + name.Length + " bytes=" + bytes.Length
        + " len=" + len + " as-byte=" + (byte)len + " hex=" + Convert.ToHexString(bytes));
}

static void Check(string source, string text, string what)
{
    if (!source.Contains(text, StringComparison.Ordinal))
    {
        Console.Error.WriteLine(what + " changed");
        Environment.Exit(1);
    }
}

static string Escape(string text)
{
    var builder = new StringBuilder();
    foreach (char c in text)
    {
        switch (c)
        {
            case '\t':
                builder.Append("\\t");
                break;
            case '\n':
                builder.Append("\\n");
                break;
            case '\r':
                builder.Append("\\r");
                break;
            default:
                if (c < 0x20 || c == 0x7f || c == 0xa0)
                    builder.Append("\\u" + ((int)c).ToString("x4", System.Globalization.CultureInfo.InvariantCulture));
                else
                    builder.Append(c);
                break;
        }
    }
    return builder.ToString();
}

static string Git(string cwd, params string[] args)
{
    var start = new ProcessStartInfo
    {
        FileName = "git",
        WorkingDirectory = cwd,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        UseShellExecute = false,
    };
    foreach (string arg in args)
        start.ArgumentList.Add(arg);
    using var process = Process.Start(start);
    if (process == null)
        return "";
    string output = process.StandardOutput.ReadToEnd();
    process.WaitForExit();
    if (process.ExitCode != 0)
        return "";
    return output.Trim();
}