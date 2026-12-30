// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The installed .NET runtime's own sort order, recorded for the GroupMemberData
// cap's role sort (Q762). The cap's success path reaches
// `roles.Sort(CompareRolesByMembersDesc)` — `BunchOfCaps.cs` 2229 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a, with the comparator at 2085-2088 as
// `-(x.Members.CompareTo(y.Members))` — and `List<T>.Sort(Comparison<T>)` is the
// runtime's introsort, whose order among roles of an equal member count is
// decided by the pivot choice and not by the input order. A stable sort therefore
// answers a different document from the pin's on a mixed tie, which is the
// divergence the cap's own `titles-mixed-tie` recording row measures. The port is
// `crates/ferroan-region/src/dotnet_sort.rs`; this probe records the order that
// port must reproduce, over a deterministic battery of inputs. New Ferroan code;
// it does not build Tranquillity and it reads no pin source, because the sort it
// measures belongs to the runtime and not to the grid.
//
// usage: dotnet run --project tools/sort-oracle -- fixtures/dotnet-sort/battery.txt

using System.Runtime.InteropServices;
using System.Text;

if (args.Length != 1)
{
    Console.Error.WriteLine("usage: SortOracle <output.txt>");
    return 2;
}

// The recording is tied to the runtime it was measured on, the way
// tools/culture-oracle and tools/time-oracle pin theirs: the introsort's
// threshold, its median-of-three and its depth limit are the runtime's, and a
// runtime move moves the recorded order.
string description = RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.15", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

string path = args[0];
List<string> lines = Battery.Lines();
StringBuilder document = new();
document.AppendLine("# fixtures/dotnet-sort/battery.txt — the installed .NET runtime's sort order");
document.AppendLine($"# runtime: {description}");
document.AppendLine("# tools/sort-oracle, `dotnet run --project tools/sort-oracle -- <this file>`");
document.AppendLine("# The order List<Role>.Sort(Compare) leaves a deterministic input in, where");
document.AppendLine("# Compare is the GroupMemberData cap's own CompareRolesByMembersDesc");
document.AppendLine("# (BunchOfCaps.cs 2085-2088 at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a,");
document.AppendLine("# `-(x.Members.CompareTo(y.Members))`). One line per input:");
document.AppendLine("#   tag=<the battery's shape> n=<length> in=<the input> out=<the result>");
document.AppendLine("# A role is three characters — its two-digit index in the input and its");
document.AppendLine("# one-digit member count — so `in` and `out` are read by slicing and a role");
document.AppendLine("# that moves is recognised by its index. The generator is a fixed LCG, so a");
document.AppendLine("# re-run reaches the same inputs and any difference is the sort's.");
document.AppendLine("# cargo test -p ferroan-region replays every line through the port in");
document.AppendLine("# crates/ferroan-region/src/dotnet_sort.rs.");
foreach (string line in lines)
{
    document.AppendLine(line);
}
File.WriteAllText(path, document.ToString());
Console.WriteLine($"sort oracle: {lines.Count} inputs recorded from {description}");
return 0;

/// <summary>One role of the battery: its index in the input and its member count.</summary>
sealed class Role
{
    public string Name;
    public int Members;

    public Role(string name, int members)
    {
        Name = name;
        Members = members;
    }

    // Three characters: the two-digit index the input holds it at, and the
    // one-digit member count. The Rust side reads a role by slicing, so the
    // width has to be fixed and the counts have to stay below ten.
    public override string ToString() => Name + Members;
}

/// <summary>The battery itself: deterministic inputs and the runtime's order of each.</summary>
static class Battery
{
    // The cap's own comparator, `CompareRolesByMembersDesc` (2085-2088).
    static int Compare(Role x, Role y) => -(x.Members.CompareTo(y.Members));

    // A fixed-constant LCG, so a re-run over a new runtime reproduces the same
    // inputs and any difference is the sort's and not the generator's.
    static uint state = 0x5eed_0000;

    static int Next()
    {
        state = state * 1664525 + 1013904223;
        return (int)((state >> 8) & 0xff);
    }

    /// <summary>
    /// One input: <paramref name="counts"/> gives every role's member count in
    /// the input order, and the line records the order the runtime's sort left
    /// them in.
    /// </summary>
    static string Run(int n, Func<int, int> counts, string tag)
    {
        Role[] roles = new Role[n];
        StringBuilder input = new();
        for (int i = 0; i < n; i++)
        {
            roles[i] = new Role(i.ToString("D2"), counts(i));
            input.Append(roles[i]);
        }
        // `List<T>.Sort(Comparison<T>)` is what the cap's `roles.Sort(...)`
        // reaches: ArraySortHelper's introsort over the comparison.
        List<Role> list = new(roles);
        list.Sort(Compare);
        StringBuilder output = new();
        foreach (Role role in list)
        {
            output.Append(role);
        }
        return $"tag={tag} n={n} in={input} out={output}";
    }

    public static List<string> Lines()
    {
        List<string> lines = new();
        // Every length from 0 to 40 across the runtime's threshold, in four
        // spreads: every count equal, and enough distinct counts that the
        // partition path and the insertion-sort path both have real work.
        foreach (int spread in new[] { 1, 2, 4, 8 })
        {
            int s = spread;
            for (int n = 0; n <= 40; n++)
            {
                lines.Add(Run(n, i => s <= 1 ? 0 : Next() % s, $"rand{s}"));
            }
        }
        // Past the threshold, where PickPivotAndPartition runs and the depth
        // limit can be reached. Every length stays below 100 so the two-digit
        // index keeps its width.
        foreach (int n in new[] { 48, 63, 64, 65, 96, 99 })
        {
            foreach (int spread in new[] { 2, 4, 8 })
            {
                int s = spread;
                lines.Add(Run(n, i => Next() % s, $"big{s}"));
            }
        }
        // The three shapes a median-of-three picks badly on: a zigzag, an
        // ascending run and a descending one.
        for (int n = 0; n <= 40; n++)
        {
            lines.Add(Run(n, i => i % 2 == 0 ? 0 : 3, "zig"));
        }
        for (int n = 0; n <= 40; n++)
        {
            lines.Add(Run(n, i => i % 8, "asc"));
        }
        for (int n = 0; n <= 40; n++)
        {
            lines.Add(Run(n, i => 7 - (i % 8), "desc"));
        }
        return lines;
    }
}