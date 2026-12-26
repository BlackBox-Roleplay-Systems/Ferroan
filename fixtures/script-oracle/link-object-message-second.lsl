default
{
    state_entry()
    {
        llSay(102, "second entry");
    }
    link_message(integer sender_num, integer num, string str, key id)
    {
        llSay(102, "second got " + (string)sender_num + " " + (string)num + " " + str + " " + (string)id);
    }
}
