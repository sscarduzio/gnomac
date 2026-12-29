// What the Mac types: swift e2e-keys.swift LAYOUT. One line per key and level: "KEYS<tab>TEXT", KEYS as in "S+R+5" (Linux key codes; S: Shift,
// R: right Option). After a dead key come the vowels, n, c and Space. The user's own layout is neither used nor changed.
import Carbon
let id = "com.apple.keylayout." + CommandLine.arguments[1]
let list = TISCreateInputSourceList([kTISPropertyInputSourceID as String: id] as CFDictionary, true).takeRetainedValue() as! [TISInputSource]
let data = Unmanaged<CFData>.fromOpaque(TISGetInputSourceProperty(list[0], kTISPropertyUnicodeKeyLayoutData)!).takeUnretainedValue() as Data
let kind = UInt32(LMGetKbdType()), iso = KBGetLayoutType(Int16(kind)) == UInt32(kKeyboardISO)
let codes: [(Int, [Int])] = [(2, [18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24]), (16, [12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30]), (30, [0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39]),
    (44, [6, 7, 8, 9, 11, 45, 46, 43, 47, 44]), (41, [iso ? 10 : 50]), (43, [42]), (86, [iso ? 50 : 10]), (57, [49])]
func press(_ key: Int, _ mods: UInt32, _ dead: inout UInt32) -> String {
    var n = 0, out = [UniChar](repeating: 0, count: 8)
    _ = data.withUnsafeBytes { UCKeyTranslate($0.bindMemory(to: UCKeyboardLayout.self).baseAddress!, UInt16(key), UInt16(kUCKeyActionDown), mods, kind, 0, &dead, 8, &n, &out) }
    return String(utf16CodeUnits: out, count: n)
}
for (first, row) in codes { for (i, key) in row.enumerated() { for (mods, name) in [(0, ""), (2, "S+"), (8, "R+"), (10, "S+R+")] {
    var dead: UInt32 = 0
    let text = press(key, UInt32(mods), &dead), keys = name + String(first + i)
    if dead == 0 { print(keys, text.unicodeScalars.allSatisfy { $0.value >= 32 } ? text : "", separator: "\t"); continue }
    for (linux, mac) in [(30, 0), (18, 14), (23, 34), (24, 31), (22, 32), (49, 45), (46, 8), (57, 49)] {
        // only what the Mac combines: after others, as in ´c, GNOME's input method swallows what comes next
        var d = dead; let both = press(mac, 0, &d); if both.count == 1 { print("\(keys) \(linux)", both, separator: "\t") } }
} } }
