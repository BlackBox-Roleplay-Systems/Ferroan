default
{
    state_entry()
    {
        llSay(0, "entered");
        state other;
    }
    on_rez(integer param)
    {
        llSay(0, "rez " + (string)param);
    }
}
state other
{
    state_entry()
    {
        llSay(0, "other-entry");
    }
    on_rez(integer param)
    {
        llSay(0, "rez " + (string)param);
    }
}
