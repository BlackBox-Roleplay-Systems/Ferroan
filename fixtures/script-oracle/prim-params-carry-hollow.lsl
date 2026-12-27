default
{
    state_entry()
    {
        llSay(0, "before");
        llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, llUnescapeURL("0%00"), <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
        llSay(0, "after");
    }
}
