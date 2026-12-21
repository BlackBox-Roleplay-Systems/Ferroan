// Q533 (P4.G18.4): osSetPrimFloatOnWater(-1) - a false case the strict `== 1` makes.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetPrimFloatOnWater(-1);
        llSay(0, "after");
    }
}
