default
{
    state_entry()
    {
        llSay(0, "entered");
    }
    on_rez(integer param)
    {
        llSay(0, "rez " + (string)param);
    }
    changed(integer change)
    {
        llSay(0, "changed " + (string)change);
    }
}
