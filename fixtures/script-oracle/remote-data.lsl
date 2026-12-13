key g_open_channel;

default
{
    state_entry()
    {
        llSay(0, "entered");
        llOpenRemoteDataChannel();
        llRemoteDataSetRegion();
        key sent = llSendRemoteData("sendchan", "http://127.0.0.1:9100/x", 5, "hello");
        llSay(0, "send " + (string)sent);
        llRemoteDataReply(NULL_KEY, NULL_KEY, "x", 0);
        llCloseRemoteDataChannel(NULL_KEY);
        llSay(0, "tail");
    }

    remote_data(integer event_type, key channel, key message_id, string sender, integer idata, string sdata)
    {
        if (event_type == 1)
        {
            g_open_channel = channel;
            llSay(7, "chan " + (string)channel);
            llSay(0, "open " + (string)event_type + " " + (string)message_id + " [" + sender + "] " + (string)idata + " [" + sdata + "]");
        }
        else if (event_type == 2)
        {
            llSay(0, "inbound " + (string)event_type + " " + (string)idata + " [" + sdata + "] [" + sender + "]");
            // No ternary in LSL: the pin's lexer takes no '?' token (the first
            // draft of this script died on exactly that), so the two probes are
            // if/else with a local.
            string chanMatch = "no";
            if ((string)channel == (string)g_open_channel)
            {
                chanMatch = "yes";
            }
            llSay(0, "chan-match " + chanMatch);
            string msgShape = "no";
            if (llGetSubString((string)message_id, 8, 8) == "-" && llGetSubString((string)message_id, 13, 13) == "-" && llGetSubString((string)message_id, 35, 35) != "")
            {
                msgShape = "yes";
            }
            llSay(0, "msg-shape " + msgShape);
            llRemoteDataReply(channel, message_id, "pong", 99);
            llCloseRemoteDataChannel(channel);
        }
    }
}