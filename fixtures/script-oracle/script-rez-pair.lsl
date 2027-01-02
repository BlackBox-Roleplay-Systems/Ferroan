// Q450f: the stored object item's name, copied one UTF-16 unit at a time
// and rezzed by the copy. RezChecked 6472 looks the copy up at 19524 after
// Op_Concat (Interpreter.Actions.cs 1756) rejoined the two surrogate units.
default
{
    state_entry()
    {
        llSay(0, "start");
        string source = llGetInventoryName(INVENTORY_OBJECT, 0);
        integer units = llStringLength(source);
        integer i;
        string result = "";
        for (i = 0; i < units; i++)
        {
            result += llGetSubString(source, i, i);
        }
        llSay(0, "units " + (string)units);
        llRezObject(result, <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
}