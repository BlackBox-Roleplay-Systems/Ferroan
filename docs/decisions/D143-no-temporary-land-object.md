# D143

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D143 | No temporary land object in an OAR parcel load | Ferroan reshapes each loaded parcel's bitmap in place and hands the parcel on once. Nothing from the load stays subscribed to the frame, updates dwell or stores land rows. | Pin8 leaves one `LandObject` per parcel file on `OnFrame`, sharing the installed parcel's data until its first update. It splits dwell time and can store the load-time land row and access list back over later edits (TB204). Not reproducing it changes what the store holds after an edit, which is the fixed behavior. Recorded by Q220, 26 Nov 2026. |
