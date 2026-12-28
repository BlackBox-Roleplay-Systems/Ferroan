default
{
    state_entry()
    {
        llSay(0, "before");
        llSetPrimitiveParams([9, 0, 0, "abc", 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
        llSay(0, "after");
    }
}
