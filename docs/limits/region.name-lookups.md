# `region.name-lookups`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.name-lookups` | 5,000 waiting lookups | `crates/ferroan-client/src/names.rs` | hard | no | `UserManagementModule.HandleUUIDNameRequest` queues an uncached id on `ServiceThrottleModule`'s `JobEngine`, whose `BlockingCollection` holds 5,000 jobs and runs two at a time. A job past that is not recorded and gets no reply; C# logs one warning. Ferroan's queue is the same size, for names only, with two lookups at a time. |
