# The map refresh timer's two measurements

Q675's two figures about the pin's map refresh timer that no Rust test can
produce: what the timer does when a handler outlives its own period, and what a
configured `RefreshTime` does to the `int` the timer's `Interval` is set from.
The first is [TB434](../../docs/tranquillity-bugs/tb434-a-second-map-refresh-starts-while-the-first-is-drawing.md)'s
divergence and the second is the `mapupload.refresh-minutes` bound; both were
measured with probes that lived only in a gitignored directory, so this
directory holds the instruments and the one sample of what each measured.

| file | what it is |
| --- | --- |
| `RefreshProbe.cs` | the first instrument — the pin's own timer construction (`MapImageServiceModule.cs` 110–114, `Enabled` then `AutoReset = true` then `Interval`), the pin's own guard (169–170) and the pin's own stamp (188) transcribed into one handler, with the handler four times the period. It reads no pin project and needs no server: the timer, the guard and the stamp are the whole of the behaviour in question. |
| `refresh.txt` | its sample — runtime 10.0.15, .NET SDK 10.0.114. |
| `IntervalProbe.cs` | the second instrument — the pin's own unchecked product `refreshminutes * 60 * 1000` (108) assigned to `System.Timers.Timer.Interval` (113), for the largest configured value whose product still fits an `int`, two past it, one far past it, and `int.MaxValue`. |
| `interval.txt` | its sample — the same runtime. |

Run either from the repository root with the .NET 10 SDK:

    dotnet run fixtures/maptile-refresh/RefreshProbe.cs
    dotnet run fixtures/maptile-refresh/IntervalProbe.cs

Nothing in the workspace builds either file and no gate runs it. Each transcribes
the pin's lines and names them in its own comments, so a pin move is checked by
reading the two files against the module, not by rebuilding an oracle.

**`refresh.txt` is a timing measurement and is not a digest.** One run's counts
need not reproduce on a loaded host, so what the sample witnesses is the pair of
properties the divergence rests on: under the pin's own guard `concurrent` is
above zero at both periods, which is a tick landing during a draw starting a
second upload the guard does not stop, and `skipped` is above zero at both,
which is the guard not being inert. The bare run has no guard to skip with, and
overlaps at both periods. Those two properties are what a pin move has to be
re-read against; the exact raise and overlap counts are this run's, on the
runtime the sample's first line names.

`interval.txt` is arithmetic and does not move. 35791 minutes is the last
configured value whose product fits an `int` (2147460000) and is installed
silently; 35792 and 35793 wrap negative and the setter throws
`ArgumentException`, which escapes the module load because the loader's
`try`/`catch` wraps the constructor call alone; 100000 wraps to a positive
1705032704 and is installed as an interval of just under twenty days; and
`int.MaxValue` wraps to -60000 and throws. Ferroan refuses the whole range past
35791 while reading the configuration, so neither answer is reproduced — the row
in `docs/limits/mapupload.refresh-minutes.md` is the bound and this is what it
bounds.