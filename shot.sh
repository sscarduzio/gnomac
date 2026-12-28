#!/bin/bash
# shot.sh FILE: a picture of our window only
cd "$(dirname "$0")"; P=$(pgrep -f '^./win vm/')
N=$(python3 - $P <<'X' 2>/dev/null || swift - $P <<'Y'
import sys
from Quartz import *
print([w['kCGWindowNumber'] for w in CGWindowListCopyWindowInfo(kCGWindowListOptionAll,0) if w['kCGWindowOwnerPID']==int(sys.argv[1]) and w['kCGWindowBounds']['Width']>300][0])
X
import CoreGraphics
let p = Int(CommandLine.arguments.last!)!
for w in CGWindowListCopyWindowInfo(.optionAll, kCGNullWindowID) as! [[String: Any]] where w["kCGWindowOwnerPID"] as! Int == p && (w["kCGWindowBounds"] as! [String: Double])["Width"]! > 300 { print(w["kCGWindowNumber"]!); break }
Y
)
screencapture -x -o -l "$N" "$1"
