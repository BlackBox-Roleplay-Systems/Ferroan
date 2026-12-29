// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pin's `RefreshTime` minutes-to-milliseconds product assigned to
// `System.Timers.Timer.Interval`: what `docs/limits/mapupload.refresh-minutes.md`
// bounds. It is committed as the witness for `interval.txt` beside it, not as a
// workspace member or an oracle input: nothing builds this file and no gate runs
// it. Run it from the repository root with the .NET 10 SDK:
//
//     dotnet run fixtures/maptile-refresh/IntervalProbe.cs
//
// What System.Timers.Timer does with the Interval the pin's wrapped int product
// assigns at MapImageServiceModule.cs 113. Read-only probe, no pin project.
using System.Timers;

Console.WriteLine($"runtime {Environment.Version}");
foreach (int minutes in new[] { 35791, 35792, 35793, 100000, int.MaxValue })
{
    int wrapped = minutes * 60 * 1000; // the pin's own unchecked int product, line 108
    Console.WriteLine($"minutes={minutes} product={wrapped}");
    try
    {
        var timer = new System.Timers.Timer();
        timer.Enabled = true;            // line 111, before the Interval
        timer.AutoReset = true;          // line 112
        timer.Interval = wrapped;        // line 113
        Console.WriteLine($"  set ok, Interval reads back {timer.Interval}, Enabled {timer.Enabled}");
        timer.Dispose();
    }
    catch (Exception e)
    {
        Console.WriteLine($"  threw {e.GetType().FullName}: {e.Message}");
    }
}
