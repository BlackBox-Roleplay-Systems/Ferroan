# TB10

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB10 | 19 Nov 2026, Q10h | `WebUtil.MakePostRequest` | Grid register and deregister accepted HTTP 302 and 500 | `#438`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | `fixtures/http-status` grid register and deregister. A non-2xx status stays an error |
