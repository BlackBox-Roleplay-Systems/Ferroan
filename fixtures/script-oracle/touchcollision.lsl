// == touch ==
default {
    state_entry() {
        llSay(0, "entry");
    }
    touch_start(integer n) {
        llSay(0, "tstart " + (string)n);
    }
}
// == fold ==
default {
    state_entry() {
        llSay(0, "entry");
    }
    touch_start(integer n) {
        llSay(0, "tstart");
    }
    touch(integer n) {
        llSay(0, "touch");
    }
}
// == repeat ==
default {
    state_entry() {
        llSay(0, "entry");
    }
    touch_start(integer n) {
        llSay(0, "tstart");
    }
    touch(integer n) {
        llSay(0, "touch");
    }
    touch_end(integer n) {
        llSay(0, "tend");
    }
}
// == collide ==
default {
    state_entry() {
        llSay(0, "entry");
    }
    collision_start(integer n) {
        llSay(0, "collide " + (string)n);
    }
}
// == idle ==
default {
    state_entry() {
    }
}
// == land ==
default {
    state_entry() {
        llSay(0, "entry");
    }
    land_collision(vector pos) {
        llSay(0, "land");
    }
}
