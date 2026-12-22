# D127

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D127 | Cap a multi-parcel `ParcelProperties` reply | A scan that selects more than one parcel sends at most `(metres_x/64)*(metres_y/64)` elements, and at most 256. The prefix follows the C# scan order. A parcel whose element is longer than the empty element for that region plus 8192 bytes is not sent. | Pin8 sends every selected parcel and does not bound the element. The single-cell request, both sides at most one land unit, is not this cap. `parcel.reply` drops the extras. `parcel.text` refuses the oversized element. `event.bytes` stays the queue cap. Recorded by Q61c2, 26 Nov 2026. |
