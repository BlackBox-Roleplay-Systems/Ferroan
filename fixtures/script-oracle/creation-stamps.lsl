default
{
    state_entry()
    {
        llSay(0, "date " + osLoadedCreationDate());
        llSay(0, "time " + osLoadedCreationTime());
        llSay(0, "id " + osLoadedCreationID());
    }
}
