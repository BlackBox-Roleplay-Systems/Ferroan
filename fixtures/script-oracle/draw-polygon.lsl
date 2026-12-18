default
{
    state_entry()
    {
        llSay(0, "tri " + osDrawPolygon("P ", [0, 10, 20], [0, 10, 0]));
        llSay(0, "fill " + osDrawFilledPolygon("", [1, 2, 3, 4], [5, 6, 7, 8]));
        llSay(0, "mismatch " + osDrawPolygon("D ", [1, 2], [1, 2, 3]));
        llSay(0, "short " + osDrawPolygon("D ", [1, 2], [1, 2]));
        llSay(0, "float " + osDrawPolygon("", [1, 2.5, 3], [0.5, 1, 2]));
        llSay(0, "tie " + osDrawPolygon("", [1, 0.0078125, 0.0234375], [-0.0078125, 1, 2]));
        llSay(0, "negzero " + osDrawPolygon("", [1, -0.0, 3], [0, 1, 2]));
        llSay(0, "underflow " + osDrawPolygon("", [1, 0.0000004, 3], [0, 1, 2]));
        llSay(0, "huge " + osDrawPolygon("", [1, 1e20, 3], [0, 1, 2]));
        llSay(0, "widen " + osDrawPolygon("", [2147483520.0, 1, 2], [0, 1, 2]));
        llSay(0, "key " + osDrawPolygon("k ", [(key)"00000000-0000-0000-0000-000000000001", 2, 3], [1, 2, 3]));
        llSay(0, "text " + osDrawPolygon("t ", ["a", 2, 3], [1, 2, 3]));
        llSay(0, "vec " + osDrawPolygon("v ", [<1, 2, 3>, 0, 0], [0, 0, 0]));
        llSay(0, "rot " + osDrawFilledPolygon("r ", [<0, 0, 0, 1>, 1, 2], [3, 4, 5]));
    }
}
