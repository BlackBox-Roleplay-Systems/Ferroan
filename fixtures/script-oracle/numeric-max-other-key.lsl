default
{
    state_entry()
    {
        llSay(0, "max " + (string)osMax(1.5, 2.5));
        llSay(0, "min " + (string)osMin(1.5, 2.5));
    }
}
