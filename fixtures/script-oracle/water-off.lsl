// Q533 (P4.G18.4): osSetPrimFloatOnWater(0) - a false case of the strict `== 1`.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetPrimFloatOnWater(0);
        llSay(0, "after");
    }
}
