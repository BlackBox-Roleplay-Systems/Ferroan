// P4.F3.3's cap script: llListen until the engine refuses one. The
// refusal's own answer is kept, and the script runs on past the loop.
default
{
    state_entry()
    {
        integer held = 0;
        integer refused = -1;
        integer i = 0;
        integer h = 0;
        while (i < 70 && refused < 0)
        {
            h = llListen(200 + i, "", NULL_KEY, "");
            if (h < 0)
                refused = i;
            else
            {
                held = i + 1;
                ++i;
            }
        }
        llSay(0, "reg held " + (string)held);
        llSay(0, "reg refused " + (string)refused);
    }
}
