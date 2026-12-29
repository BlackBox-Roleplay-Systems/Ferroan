default
{
    state_entry()
    {
        llSay(0, "before");
        llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, llUnescapeURL("%E2%80%AF%E2%88%9E"), <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
        llSay(0, "after");
    }
}
