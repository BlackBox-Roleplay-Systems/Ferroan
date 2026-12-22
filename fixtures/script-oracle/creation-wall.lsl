default
{
    state_entry()
    {
        llSay(0, "pst " + (string)osGetPSTWallclock());
    }
}
