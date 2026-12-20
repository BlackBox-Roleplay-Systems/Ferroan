# `profiles.rpc-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `profiles.rpc-depth` | 128 | `crates/ferroan-services/src/profiles/wire/parse.rs` | hard | no | No matching cap. LitJson's reader recurses one level per nested bracket, so `OSDParser.DeserializeJson` on a body of nested arrays and objects would run until the stack overflows; the capture's eighty-deep `params` is answered and a deeper one is not. Ferroan refuses nesting past 128 with the 500 and empty body and reports `profiles.rpc-depth`. The eighty-deep case is under the cap and still parses (`nesting_under_the_cap_is_parsed`), the bound is refused and reported (`the_request_bounds_refuse_instead_of_reading`), and the depth is checked on the way in, before the contents are read, so a refused body is never copied deeper than the cap. |
