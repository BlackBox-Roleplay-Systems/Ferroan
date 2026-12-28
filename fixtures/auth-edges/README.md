# Authentication edge cases

`cargo xtask http auth-generate` writes [cases.json](cases.json). `cargo xtask http auth-verify` regenerates it in memory and compares the complete file. Both use the region server pin in [REFERENCES.md](../../docs/REFERENCES.md).

At Pin8, the authorization cases call `AuthorizationServerPostHandler.ProcessRequest` with a service that permits the request. The fixture preserves the response text, including the UTF-8 BOM. The cases include the XML version, root schema type and nil attributes, and accepted controls. A deserialization exception or a null root dereferenced by the handler is recorded as HTTP 500 with an empty body. The form case calls `AuthenticationServerPostHandler.ProcessRequest` and records the value actually stored for `AccountType[]=`.

The web-key case calls the pinned `WebkeyAuthenticationService.Authenticate` with an in-memory data plugin that returns false from the clear. The fixture records the number of attempted clears and whether a token was issued. All generated credential values stay in memory. Ferroan's SQLite test exercises the same refused write and checks for an empty authentication result and zero token rows (TB94, D79).

The reset case supplies an existing account to the pinned SetPassword and observes the fields handed to the data plugin. It records whether the previous key was supplied, the account type, and the lengths of the new hash and salt. The SQL race tests check that resetting the password preserves a concurrent key consumption (TB136, D79).

The `setauthinfo_fields` case posts one field to `METHOD=setauthinfo` and records the columns the pinned handler hands its data plugin: all four, the web key it read among them, which is the write TB136 leaves in place. Ferroan's SQLite test posts through the handler under a `BEFORE UPDATE OF webLoginKey` trigger, which fires when the column is named rather than when its value changes, and an ordered race of two posts through the handler — a web-key login and a `setauthinfo` naming one field, the consume queued between the post's read and its write — checks the key stays spent on SQLite, MySQL and PostgreSQL (D79).
