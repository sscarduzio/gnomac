import AppKit
let p = Int(CommandLine.arguments[1])!
for w in CGWindowListCopyWindowInfo([.optionAll], 0) as! [[String: Any]] where w["kCGWindowOwnerPID"] as? Int == p {
  let b = w["kCGWindowBounds"] as! [String: Double]
  if b["Height"]! > 300 { let t = Process(); t.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture"); t.arguments = ["-x", "-o", "-l", "\(w["kCGWindowNumber"]!)", "shot.png"]; try! t.run(); t.waitUntilExit() } }
