default
{
    state_entry()
    {
        llSay(0, "before");
        float f = osMax(1.5, 2.5);
        llSay(0, "after " + (string)f);
    }
}
