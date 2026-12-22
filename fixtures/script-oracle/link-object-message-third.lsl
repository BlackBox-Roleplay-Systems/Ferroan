default
{
    state_entry()
    {
        llSay(103, "third entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(103, "third got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
