default
{
    state_entry()
    {
        llSay(0, "before");
        string d = osLoadedCreationDate();
        llSay(0, "after " + d);
    }
}
