default
{
    state_entry()
    {
        llSay(102, "sib entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(102, "sib got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
