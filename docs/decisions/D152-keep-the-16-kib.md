# D152

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D152 | Keep the 16 KiB script HTTP body caps | `script-http.request-bytes` stays 16,384 bytes. `HttpRequestModule.SendRequest` writes the outbound body with no length check (`HttpRequestModule.cs` 619–623 at Pin9) and caps only the response read at `HttpBodyMaxLen` (`HttpRequestModule.cs` 664), whose configured ceiling is `m_HttpBodyMaxLenMAX` (`HttpRequestModule.cs` 72). `lsl-http.body-bytes` stays 16,384 bytes. `UrlModule` reads the request stream to the end (`UrlModule.cs` 797–800) after the server has accepted a content length up to `MAXCONTENTLENGTH` (`HttpRequest.cs` 15 and 327–328), and `HttpResponse` stores any response body (`UrlModule.cs` 393–421). Ferroan refuses a longer body before it is stored. | Recorded with the Q333 and Q334 reviews. Both caps stay. |
