// Q450f: four units of a five-unit name, cut where the pin's own
// llGetSubString leaves the high surrogate half alone. RezChecked 6472
// looks the cut up at 19524 against an item stored under box and U+FFFD.
default
{
    state_entry()
    {
        llSay(0, "start");
        string name = llGetSubString("box😀", 0, 3);
        llSay(0, "units " + (string)llStringLength(name));
        llRezObject(name, <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
}