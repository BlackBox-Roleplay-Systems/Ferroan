default
{
    state_entry()
    {
        llSay(0, "entry");
    }
    changed(integer mask)
    {
    }
    touch_start(integer count)
    {
        llSay(0, "spin start");
        while (1)
        {
        }
    }
}
