// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pin's refresh timer and its guard, transcribed: what Q675 records as the
// TB434 divergence. It is committed as the witness for `refresh.txt` beside it,
// not as a workspace member or an oracle input: nothing builds this file and no
// gate runs it. Run it from the repository root with the .NET 10 SDK:
//
//     dotnet run fixtures/maptile-refresh/RefreshProbe.cs
//
// Two measurements about MapImageServiceModule.cs at Pin10, both read-only
// probes with no pin project reference.
//
// 1. Does System.Timers.Timer with AutoReset (line 112) raise Elapsed again
//    while a previous handler is still running? The module builds one at
//    110-114 with Enabled, AutoReset and Interval set in that order.
// 2. Does the module's own guard survive an overlap? HandleMaptileRefresh
//    (164-189) returns on `m_lastrefresh > 0 && tick - m_lastrefresh <
//    m_refreshtime` (169-170) and stamps `m_lastrefresh` at 188, after the
//    foreach, so the guard is measured against the last *completed* refresh.
using System.Diagnostics;

Console.WriteLine($"runtime {Environment.Version}");

// --- 1. the bare timer -----------------------------------------------------
foreach (int interval in new[] { 50, 200 })
{
    int handlerMs = interval * 4;
    int fired = 0;
    int concurrent = 0;
    int running = 0;
    using System.Timers.Timer timer = new();
    timer.Enabled = true; // 111
    timer.AutoReset = true; // 112
    timer.Interval = interval; // 113
    timer.Elapsed += (_, _) =>
    {
        if (Interlocked.Increment(ref running) > 1) Interlocked.Increment(ref concurrent);
        Interlocked.Increment(ref fired);
        Thread.Sleep(handlerMs);
        Interlocked.Decrement(ref running);
    };
    Thread.Sleep(interval * 12);
    Console.WriteLine(
        $"bare: interval={interval}ms handler={handlerMs}ms fired={fired} concurrent={concurrent}");
}

// --- 2. the module's own guard ---------------------------------------------
foreach (int interval in new[] { 50, 200 })
{
    int handlerMs = interval * 4;
    int fired = 0;
    int skipped = 0;
    int concurrent = 0;
    int running = 0;
    int lastRefresh = 0; // m_lastrefresh, 55
    using System.Timers.Timer timer = new();
    timer.Enabled = true;
    timer.AutoReset = true;
    timer.Interval = interval;
    timer.Elapsed += (_, _) =>
    {
        Interlocked.Increment(ref fired);
        // 169-170
        if (Volatile.Read(ref lastRefresh) > 0
            && Environment.TickCount - Volatile.Read(ref lastRefresh) < interval)
        {
            Interlocked.Increment(ref skipped);
            return;
        }
        // 173-186, the foreach over m_scenes, with one scene whose upload is
        // slower than the refresh period.
        if (Interlocked.Increment(ref running) > 1) Interlocked.Increment(ref concurrent);
        Thread.Sleep(handlerMs);
        Interlocked.Decrement(ref running);
        // 188
        Volatile.Write(ref lastRefresh, Environment.TickCount);
    };
    Thread.Sleep(interval * 12);
    Console.WriteLine(
        $"guarded: interval={interval}ms handler={handlerMs}ms fired={fired} skipped={skipped} concurrent={concurrent}");
}
