# TB21

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB21 | 21 Nov 2026, Q20 (#59) | `Source/OpenSim.Data.PGSQL/Resources/MuteListStore.migrations` is not an `EmbeddedResource` in `OpenSim.Data.PGSQL.csproj` (`c70fee205f`) | `Migration.Update` only sees embedded resources, so a PostgreSQL server never creates the `MuteListStore` row. The file is version 1 and `ferroan-db` expects that version. MySQL embeds its MuteList file | `#473`, merge `a29d817c84` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `fixtures/db/postgres` from `cargo xtask schema servers` at Pin7. No schema-oracle fallback since Pin6 |
