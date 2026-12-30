# Region trace oracle

Runs the fresh region start through the Tranquillity pin's own scheduler harness — `Tests/InWorldz.Phlox.Tests` `SchedulerHarness`, a real `PhloxEngine` on a test scene with `DoWork` pumped by hand — and captures the observed execution trace: the actual event order (`state_entry` then `changed(CHANGED_REGION_START)`), what the item's lifetime looks like after the start (the registered interpreter, and a later touch reaching it), the stopped item's fresh hold, the parcel-paused outcome, the sleep that parks and resumes, a `changed` handler that sleeps (run once) and a start that needs many timeslices. Every scenario starts the way the region starts: an inventory item, then `SceneObjectPartInventory.CreateScriptInstance(item, 0, false, engine, 0)` — `StateSource.RegionStart`, no `PostOnRez`.

Fourteen scenarios. Seven are the fresh region start; five go past it (Q799) and record the script lifecycle the thread now implements — a stopped sibling beside a running one, a reset of a running script, of a stopped one and of a crashed one, and the window between an enable request and its apply, which the harness can show because it stops the master thread; two are Q878's (P4.G12.12a1) and record the two acts the review's two FIXes turn on — the first enable of a held script whose state handles `changed`, and a kill inside the load's own first slice. `fixtures/region-trace/README.md` lists what each records.

It writes `fixtures/region-trace/trace.txt` and its digest. The Rust comparison tests in `crates/ferroan-scripting/tests/region_trace.rs` run the same sources on the script thread and compare the actual event order, the held lifetime and the paused outcome against the capture.

The harness is the pin's (MPL-2.0, Legion Builds); the oracle references its test project and copies no code. It needs the clean pin checkout: set `FERROAN_REF` to its parent (the `.scratch/oracle-sources` clone works, as with the other pin-building oracles) and run from the tool's own output directory, because the pin's plugin loader resolves service assemblies by relative path. Two things the recipe below carries that a first attempt does not:

- `FERROAN_REF` must be the **canonical** path of the clone (`realpath`). Spelled through a mount the build fails with 1265 `CS0234` errors in `Tests/InWorldz.Phlox.Tests` alone — every `Source` project builds and every other reference resolves, but MSBuild gives the two spellings of the same file different project identities, so the test project compiles without its references. The same command with `realpath` succeeds.
- The tool refuses to run off .NET 10.0.14, and a host that also carries 10.0.15 picks it by default roll-forward. The `runtimeconfig.json` in the output directory is pinned to 10.0.14 with `rollForward: Disable` after every build, because the build regenerates it.

```sh
ROOT=$(realpath .)
FERROAN_REF=$ROOT/.scratch/oracle-sources dotnet build tools/region-trace-oracle -c Release -m:1 \
    -p:UseArtifactsOutput=true -p:ArtifactsPath=$ROOT/.scratch/region-trace-artifacts
# pin the runtime the fixture was captured on
python3 - "$ROOT" <<'PY'
import json, pathlib, sys
cfg = pathlib.Path(sys.argv[1]) / ".scratch/region-trace-oracle/release/RegionTraceOracle.runtimeconfig.json"
data = json.loads(cfg.read_text())
data["runtimeOptions"]["framework"]["version"] = "10.0.14"
data["runtimeOptions"]["rollForward"] = "Disable"
cfg.write_text(json.dumps(data, indent=2))
PY
cd .scratch/region-trace-oracle/release
FERROAN_REF=$ROOT/.scratch/oracle-sources dotnet RegionTraceOracle.dll $ROOT/fixtures/region-trace
```

`-m:1` is not optional: without it the parallel `GenerateDepsFile` lock fails, the same shape Q794 records.

It is not part of `cargo xtask check`. The full Phlox harness recording is `tools/script-oracle` (the P4.19 family, checked with `cargo xtask script-oracle verify`), whose README lists every set it records and the row that recorded it — the list is that file's and not repeated here, because a copy goes stale every time a row adds a set; this tool is the region-start slice beside it, recording what the region start itself runs.