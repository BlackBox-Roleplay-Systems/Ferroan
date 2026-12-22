default
{
    state_entry()
    {
        llSay(0, "entry");
        llSetScale(<9.0, 8.0, 7.0>);
    }
    changed(integer c)
    {
        llSay(0, "changed " + (string)(c));
    }
}
