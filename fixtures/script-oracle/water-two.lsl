// Q533 (P4.G18.4): osSetPrimFloatOnWater(2) - a false case the strict `== 1` makes, where
// a `!= 0` test would say true.
default
{
    state_entry()
    {
        llSay(0, "before");
        osSetPrimFloatOnWater(2);
        llSay(0, "after");
    }
}
