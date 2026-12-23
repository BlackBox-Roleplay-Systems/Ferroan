default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "cmd=[" + (string)osConsoleCommand("q545-noop") + "]");
        llSay(0, "after");
    }
}
