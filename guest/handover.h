// For guest/kde/through.c and guest/omarchy/window.c: whether a full-screen app's picture is handed to the Mac as it is, or painted first.
//
// An app that draws for long needs more buffers than the Mac leaves it, and would wait for each: a page heavy on graphics came to 22 pictures
// a second instead of 56. So one that can't keep up with the display for five seconds is painted for, a second long: if that makes it faster, until it is next
// in full screen, or keeps up again (it only stumbled), and that ever more rarely. If not, it wants no more (a film), and is handed over again.
// Whoever includes it has: hand_over(on), which does it.
static enum { HANDING, SETTLING, TRYING, PAINTING } state;
static void hand_over(int on);

// At each new picture of the app in full screen. now: ms; beat: ms from one of the display's pictures to the next; handing: the last was handed over
static void on_picture(double now, double beat, int handing) {
    static double since, handed, known, tried, rest = 30000;
    static int n, slow;
    double rate;
    if (now - since > 2000) { since = now; n = 0; }  // it stood still
    n++;
    if (now - since < 1000) return;
    rate = (n - 1) * 1000 / (now - since);
    since = now;
    n = 1;
    slow = rate > 20 && rate < 880 / beat ? slow + 1 : 0;  // under 20 it is no film and no game
    switch (state) {
        case HANDING:                  // five seconds: a film can stumble for three as it starts
            if (handing && slow > 4 && (rate < known * .9 || rate > known * 1.1) && now - tried > 10000) {
                handed = rate;
                tried = now;
                state = SETTLING;
                hand_over(0);
            }
            break;
        case SETTLING: state = TRYING; break;
        case TRYING:
            state = rate > handed * 1.12 ? PAINTING : HANDING;
            if (state == PAINTING) { tried = now; break; }
            known = handed;
            hand_over(1);
            break;
        case PAINTING:
            if (rate < 950 / beat) tried = now;
            else if (now - tried > rest) { rest *= 10; tried = now - 9000; state = HANDING; hand_over(1); }  // judged five seconds later
            break;
    }
}
