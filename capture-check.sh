#!/bin/bash
# capture-check.sh: whose a shortcut is while Linux has them all (capture.h)
cd "$(dirname "$0")" || exit 1; t=$(mktemp -d); cat > $t/t.m <<'C'
#include "capture.h"
#include <assert.h>
int main(void) { NSUInteger S = NSEventModifierFlagShift, C = NSEventModifierFlagControl, O = NSEventModifierFlagOption, M = NSEventModifierFlagCommand; enum { SPACE = 49, TAB = 48, ESC = 53, F = 3, Q = 12, LEFT = 123, THREE = 20 };
    assert(whose(SPACE, M) == LINUX && whose(TAB, M) == LINUX && whose(50, M) == LINUX && whose(LEFT, C) == LINUX && whose(THREE, M | S) == LINUX && whose(Q, M) == LINUX && whose(F, C | M) == LINUX && whose(ESC, 0) == LINUX && whose(ESC, M) == LINUX);
    assert(whose(Q, C | M) == MAC && whose(F, C | O | M) == MAC && whose(ESC, O | M) == MAC && whose(ESC, O | M | S) == MAC);
    assert(whose(ESC, C | O) == BACK && whose(ESC, C | O | NSEventModifierFlagCapsLock) == BACK && whose(ESC, C | O | M) == LINUX); }
C
clang -fobjc-arc -I. -framework AppKit -o $t/t $t/t.m && $t/t && echo "whose a shortcut is: ok"; r=$?; rm -r $t; exit $r
