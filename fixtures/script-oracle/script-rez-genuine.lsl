// Q450f: the same cut over a name the prim holds, whose fourth unit is a
// genuine U+FFFD and not half of a pair. RezChecked 6472 looks it up at
// 19524 and finds it, so the run places the object.
default
{
    state_entry()
    {
        llSay(0, "start");
        string name = llGetSubString(llGetInventoryName(INVENTORY_OBJECT, 0), 0, 3);
        llSay(0, "units " + (string)llStringLength(name));
        llRezObject(name, <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
}