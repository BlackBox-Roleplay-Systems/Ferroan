// Q371's os-shipped section: the gate's refusal stops this script.
default
{
    state_entry()
    {
        llSay(0, "os entry");
        llSay(0, "before");
        osMessageObject("00000000-0000-0000-0000-000003710005", "hello");
        llSay(0, "after");
    }
}
