default
{
    state_entry()
    {
        osMakeNotecard("made", "hello\nworld");
        llSay(0, "done");
    }
}
