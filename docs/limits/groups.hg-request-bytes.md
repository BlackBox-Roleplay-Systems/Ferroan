# `groups.hg-request-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.hg-request-bytes` | 1 MiB | `crates/ferroan-services/src/groups/hg.rs` | hard | no | `HGGroupsServiceRobustConnector.ProcessRequest` (Pin10 `7dbaf74dd6`) reads the whole `POST /hg-groups` body with a `StreamReader` and no cap, as it reads `POST /groups` under `groups.request-bytes`; the grids that call it are other grids, and the body arrives from outside the trust boundary `ControlPlaneAccess` draws. Ferroan bounds the body before it is copied: `to_bytes` stops at the cap, the refusal is reported, and the answer is 413 rather than the failure document, because the pin never sees the body to throw on. The bound is read before the `METHOD` key is looked at and before the two gated methods are refused, so an over-limit body on `POSTGROUP` or `ADDNOTICE` is a 413 here and a 403 at the pin. |
