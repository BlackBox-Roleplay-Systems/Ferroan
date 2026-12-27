default
{
    state_entry()
    {
        llSay(0, "before");
        llSetPrimitiveParams([9, 0, llUnescapeURL("%C2%A00"), <0.5,0.5,0.5>, 0.0, <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);
        llSay(0, "after");
    }
}
