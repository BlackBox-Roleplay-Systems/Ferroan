default
{
    state_entry()
    {
        llSay(102, "alpha entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(102, "alpha got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
