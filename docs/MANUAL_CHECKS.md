# Manual checks

Everything a program can check is checked by the live harness ([D15](DECISIONS.md), [TESTING.md](TESTING.md)). `cargo xtask live run all` already checks login, walk, chat, build, teleport, a texture upload and fetch, and inventory. `cargo xtask live assets` compares that texture and inventory HTTP with `ferroan-robust`. This file is what a person checks by hand with Firestorm at each phase gate: what the bot cannot see, mostly what the viewer draws and how it feels to use.

Record each run in the gate's row in [TASKS.md](../TASKS.md): date, Firestorm version and build (Help > About Firestorm), the Ferroan commit, the Tranquillity revision, and a pass, fail or note for every step. A failed step gets a bug report ([BUG_REPORTING.md](BUG_REPORTING.md)) with the viewer log.

## Setting up Firestorm for a local grid

1. Start the test region with `cargo xtask live up --assets ferroan` for G0, or `cargo xtask live up` for the C# asset-service comparison. It prints the login URL (`http://127.0.0.1:<port>/`). The account is `Test User`. The password is in the run configuration under `.scratch/live/` and is not printed.
2. In Firestorm: Preferences > OpenSim > Grid Manager. Add the login URL (for example `http://127.0.0.1:9100/`), press Apply, and pick the grid on the login screen.
3. Use a fresh Firestorm cache for each gate run: Preferences > Network & Files > Directories > Clear Cache, then restart. A warm cache hides texture and inventory faults.

## G0: Phase 0 gate

Log in to the local C# region while its asset service is `ferroan-robust`. Start it with:

```sh
cargo xtask live build
cargo xtask live up --assets ferroan
cargo xtask live run assets --running
```

After the build, `live up --assets ferroan` seeds a copy of the C# asset store with library assets, starts `ferroan-robust`, and leaves the region pointed at it. It prints the login URL and the region and asset ports. `live run assets --running` checks texture upload, library texture fetch and inventory with `ferroan-bot`, leaving both services running for Firestorm. Use the printed login URL and the generated password from `.scratch/live/run/password`. Record the login URL, asset port and Ferroan commit in the G0 row. The maintainer's completed G0 run recorded there used the earlier manual setup; these commands are the setup for subsequent runs.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Log in as the test account | Login completes in under a minute, no error dialog. You arrive standing on the ground |
| 2 | Look around for a minute | Terrain is textured. Your avatar is not a cloud or grey; its skin, clothes and shape appear |
| 3 | Open inventory, then the Library folder, then Textures | Folders load. Open three textures: each preview loads sharply, not stuck blurry |
| 4 | Build > rez a cube. Edit it: Texture tab, pick a Library texture | The texture shows on the cube within a few seconds |
| 5 | Upload a texture (Build > Upload > Image) from a small PNG of your own | Upload succeeds. The new item appears in Inventory > Textures and its preview loads |
| 6 | Apply the uploaded texture to the cube | It shows on the cube |
| 7 | Log out, clear the cache, log in again | The cube and both textures load again from the asset service, not from the cache |
| 8 | Walk, fly, say something in local chat, teleport within the region (map, double click) | All work as they do on your usual Tranquillity region |
| 9 | Log out | Clean logout, no crash dialog |

Notes worth recording even when the step passes: slow texture loads, textures that never sharpen, anything that looks different from the same steps on `cargo xtask live up` (in-process C# asset service).

After the viewer has logged out, `cargo xtask live down` stops both the region and `ferroan-robust`. To run the C# comparison, stop this setup first and start `cargo xtask live up`. `cargo xtask live assets` separately compares the two services' captured texture and inventory HTTP and stops its processes when finished.

## Firestorm on the Ferroan region (before G2)

These are informal maintainer checks. Firestorm validation is pending; this
setup does not mark G2 or any other gate passed.

```sh
cargo xtask live build
cargo xtask live up grid --region ferroan
```

The command leaves C# Robust, the C# neighbour and the Ferroan home region
running. Add the printed Robust login URL in Firestorm's Grid Manager, then
log in as the printed account using the password from the printed file path.
Keep that password and private viewer logs out of public reports. All servers
bind to loopback by default, so run Firestorm on the same machine.

| Step | Expected |
| --- | --- |
| Log in to `Ferroan Test` | Login completes and the viewer arrives on the Ferroan region |
| Stay connected for at least two minutes | The session remains connected without a timeout |
| Log out | The viewer completes logout |
| Log in again with the same account, then log out | A fresh session arrives and completes logout |

Inventory and texture fetch, terrain, and the no-bake avatar appearance
packets are implemented. The Firestorm inventory window, texture loading, and
whether the avatar renders as a body rather than a cloud remain pending
maintainer checks. Local chat, a teleport inside the region, and the teleport
to the neighbour and back are in the harness. [G2](#g2-first-login) is where
the maintainer checks those steps in Firestorm. Objects, physics and scripts
are not this check. A blank scene is not evidence those later items have passed.

Record informal notes with the date, Firestorm version/build, printed Ferroan
commit, Tranquillity pin and result for each step. The maintainer supplies
these observations; automated login checks cannot establish what Firestorm
renders. After logging out, stop all three processes from this worktree:

```sh
cargo xtask live down
```

Use the same command after an interrupted launch. The harness retains process
identities for recovery. Stop this grid before running another live scenario.

## First login through Ferroan's login server

The same check with the login served by `ferroan-robust` instead of by C#
Robust. It is a separate setup from the two above, it needs the machine it runs
on, and **it does not pass [G2](#g2-first-login)**: G2 stays pending until the
maintainer records the Firestorm version and the result in its row of
[TASKS.md](../TASKS.md).

From a fresh checkout, with `FERROAN_REF` naming the directory that holds the
reference `OpenSim-Tranquillity` checkout at the pin
[REFERENCES.md](REFERENCES.md) records:

```sh
cargo xtask live build
cargo xtask live up grid --region ferroan --rust login
```

This leaves C# Robust, the C# neighbour and the Ferroan home region running, and
one `ferroan-robust` serving the login, the seven services the login subsumes —
accounts, auth, grid user, grid, avatar, inventory and presence — and, from Q816,
the grid-info surface. Its report says which server answers which service:

| Line | What it carries |
| --- | --- |
| `login_uri` | The URL to log in at. With this flag that is `ferroan-robust`'s own listener, not C# Robust's public port |
| `account` | The test account, `Test User` |
| `password_file` | The path of the file holding the generated password. The password itself is never printed |
| `serves` | One `name=server` pair per service, in the order the ini sections appear |
| `rust_http`, `rust_services_pid` | The Rust listener and the process behind it |
| `ferroan_commit` | The commit the region was built from |

`--bind <IPv4>` moves C# Robust and the two regions only: the Rust listener
stays on `127.0.0.1`, and the command says so on stderr. Run Firestorm on the
same machine.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Preferences > OpenSim > Grid Manager, add the printed `login_uri`, press Apply | Record what Firestorm says. The Grid Manager asks the login URL for `/get_grid_info`, and from Q816 `ferroan-robust` answers it on that port, so this step is expected to work (below) |
| 2 | Clear the cache (Preferences > Network & Files > Directories > Clear Cache) and restart Firestorm | A fresh cache, so a warm one hides texture and inventory faults |
| 3 | Pick the grid and log in as the printed account, using the password read from the printed file path | Login completes and the viewer arrives standing on Ferroan Test |
| 4 | Stay connected for two minutes | The session stays up, with no timeout dialog |
| 5 | Log out, then log in again, then log out | A fresh session arrives and completes logout both times |
| 6 | `cargo xtask live down` | Every process the report named stops, the Rust services process included |

Keep the password and any private viewer log out of public reports. Record the
date, the Firestorm version and build (Help > About Firestorm), the printed
`ferroan_commit`, the Tranquillity pin, and a pass, fail or note for every
step. A failed step gets a bug report ([BUG_REPORTING.md](BUG_REPORTING.md))
with the viewer log.

### What is not expected to work yet

Everything this section lists is untested with a viewer: inventory and texture
loading, terrain, and whether the avatar renders as a body rather than a cloud.
A blank scene is not evidence the later items have passed.

**The Grid Manager's `/get_grid_info` fetch is answered now, from Q816.** At
Pin10 `7dbaf74dd6` the pin registers `/get_grid_info`, `/json_grid_info` and the
XML-RPC `get_grid_info` in
`Source/OpenSim.Server.Handlers/Grid/GridInfoServerInConnector.cs` 47–55, on the
server its connector is built with, and the bodies come from
`GridInfoHandlers.cs`, 363 lines: `RestGetGridInfoMethod` 206,
`JsonGetGridInfoMethod` 250, `RestGridStatsHandler` 330 and
`XmlRpcGridInfoMethod` 190. In this harness C# Robust templates that connector
and its `[GridInfoService]` section unconditionally (`grid.rs`'s `robust_ini`),
so it answers the surface on its own public port in both forms. Q816 gave
`ferroan-robust` the same section — `assets.rs`'s `services_ini` writes it for
the `--rust login` form with the three values `robust_ini` uses and its `login`
value naming that process's own listener — and removed the two startup refusals
that kept the section away from `[LoginService]` and `[UserProfilesService]`.
`crates/ferroan-robust/src/status.rs` mounts the three simple-stream routes
behind `grid_info_enabled`, and the merged root dispatch
(`crates/ferroan-services/src/root.rs`, built from
`Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs` 659–693) owns
`POST /` and answers the XML-RPC method on it, so the printed login URL answers
all three surfaces.
[D-Q34f](decisions/D-Q34f-the-profiles-and-grid-info-root-pair-is-refused.md)
records the refusal that stood in the way and the merged root router it named as
a row of its own; P1.13i (Q816) is that row. P1.6e (Q29e) owns the grid-info
surface's content, not this port.
[docs/found/Q815.md](found/Q815.md) records the reading and the measurements
that found the gap.

`cargo xtask live persistent-grid-check --rust login` is the automated witness:
it starts this grid, fetches `/get_grid_info` from the printed URL and requires
both the pin's body and a `<login>` entry naming that same listener — the one
part of the reply that tells `ferroan-robust`'s surface from C# Robust's — then
logs the bot in over it twice with a logout between, brings the grid down and
proves no owned process and no listener remains.

## G2: first login

This is the maintainer's Firestorm check. It stays pending until the maintainer
records the Firestorm version and the result in the G2 row of
[TASKS.md](../TASKS.md). The harness does not pass G2.

`cargo xtask live compare region` runs login, local chat, the in-region
teleport and the teleport to the neighbour in grid mode, once against the C#
home region and once against the Ferroan home region. Each side has its own
port base. The command fails if those report lines differ. The queue allows
no TB or D id for these lines, so the command lists none.

Firestorm still has to show what the bot cannot see. Start the grid and leave
it up:

```sh
cargo xtask live build
cargo xtask live up grid --region ferroan
```

Add the printed Robust login URL in Firestorm's Grid Manager. Log in as the
printed account using the password from the printed file path. Keep that
password and private viewer logs out of public reports. The servers bind to
loopback, so run Firestorm on the same machine. After logging out:

```sh
cargo xtask live down
```

| # | Step | Expected |
| --- | --- | --- |
| 1 | Log in as the test account | Login completes. You arrive standing on Ferroan Test |
| 2 | Stay connected for two minutes | The session stays up, with no timeout dialog |
| 3 | Say something in local chat | The text appears in local chat |
| 4 | Teleport within the region (map, double click) | You arrive at the clicked point |
| 5 | Teleport to Ferroan Neighbour, then back to Ferroan Test | You arrive on the neighbour, then back on the home region |
| 6 | Log out | Clean logout, no crash dialog |

Record the date, Firestorm version and build (Help > About Firestorm), the
printed Ferroan commit, the Tranquillity pin, and a pass, fail or note for
every step. A failed step gets a bug report
([BUG_REPORTING.md](BUG_REPORTING.md)) with the viewer log. Do not mark G2
passed from the harness result.

## Later gates

Each phase adds a section here when its packages are written. The Phase 2 gate
is G3, after the later region work.
