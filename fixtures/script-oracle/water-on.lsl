// Q533 (P4.G18.4): osSetPrimFloatOnWater(1) - the conversion's true case; the flag is
// stored nowhere, and the section reads the part's bits and actor around it.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetPrimFloatOnWater(1);
        llSay(0, "after");
    }
}
