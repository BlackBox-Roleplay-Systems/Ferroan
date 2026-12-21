# `format.precision`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `format.precision` | 999 digits | `crates/ferroan-format/src/number.rs` | hard | no | A standard numeric precision may be up to 999,999,999 digits, and `string.Format` will try to build that string. Ferroan refuses a precision above 999 before it formats. A precision of 999 still formats. A run of digits that overflows the parser's own nine-digit counter is still `Format specifier was invalid.` |
