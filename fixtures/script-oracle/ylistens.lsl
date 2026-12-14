// P4.19c's YEngine listen script: the delivery predicate
// WorldCommModule applies to a YEngine listener. The listen
// handler relays the four arguments on channel 0, pipe-
// separated; the run records them in the file's own form.
default
{
    state_entry()
    {
        llListen(41, "", NULL_KEY, "");
    }
    listen(integer channel, string name, key id, string message)
    {
        llSay(0, "y " + (string)channel + "|" + name + "|" + id + "|" + message);
    }
}
