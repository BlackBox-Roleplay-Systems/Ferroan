default
{
    state_entry()
    {
        llSay(0, "id " + osLoadedCreationID());
        string d = osLoadedCreationDate();
        llSay(0, "after " + d);
    }
}
