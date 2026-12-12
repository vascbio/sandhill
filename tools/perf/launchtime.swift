// Times a program from its start to its first window, without changing it.
//
//   launchtime [--quit-after MS] [--watch FILE] [--stderr FILE] PROGRAM [ARGS...]
//
// Starts PROGRAM with this process's environment and prints, in
// milliseconds from the start:
//   listed   the first window the window server lists for it (layer 0,
//            at least 200 points wide);
//   onscreen that window marked as on screen;
//   watch    FILE existing and not empty (the check aid's log, written when
//            the first window has been built).
// PROGRAM's own log (its stderr) goes to --stderr FILE when given.
// Then it ends PROGRAM (SIGTERM) after --quit-after milliseconds (default 0).
import CoreGraphics
import Foundation

var args = Array(CommandLine.arguments.dropFirst())
var quitAfter = 0.0
var watch: String? = nil
var errFile: String? = nil
while let first = args.first, first.hasPrefix("--") {
    args.removeFirst()
    if first == "--quit-after" { quitAfter = Double(args.removeFirst()) ?? 0 }
    if first == "--watch" { watch = args.removeFirst() }
    if first == "--stderr" { errFile = args.removeFirst() }
}
guard let program = args.first else {
    FileHandle.standardError.write("usage: launchtime [--quit-after MS] [--watch FILE] PROGRAM [ARGS...]\n".data(using: .utf8)!)
    exit(2)
}
let process = Process()
process.executableURL = URL(fileURLWithPath: program)
process.arguments = Array(args.dropFirst())
process.standardOutput = FileHandle.nullDevice
if let errFile {
    FileManager.default.createFile(atPath: errFile, contents: nil)
    process.standardError = FileHandle(forWritingAtPath: errFile)
} else {
    process.standardError = FileHandle.nullDevice
}

func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }
let start = now()
try process.run()
let pid = process.processIdentifier
var listed: Double? = nil
var onscreen: Double? = nil
var watched: Double? = nil
let deadline = start + 60_000
while now() < deadline && process.isRunning {
    if listed == nil || onscreen == nil {
        let info = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
        for w in info {
            guard (w[kCGWindowOwnerPID as String] as? Int32) == pid,
                  (w[kCGWindowLayer as String] as? Int) == 0,
                  let b = w[kCGWindowBounds as String] as? [String: Any],
                  let width = b["Width"] as? Double, width >= 200
            else { continue }
            if listed == nil { listed = now() - start }
            if onscreen == nil, (w[kCGWindowIsOnscreen as String] as? Bool) == true {
                onscreen = now() - start
            }
        }
    }
    if watched == nil, let watch {
        let size = (try? FileManager.default.attributesOfItem(atPath: watch)[.size] as? Int) ?? 0
        if size > 0 { watched = now() - start }
    }
    if listed != nil && onscreen != nil && (watch == nil || watched != nil) { break }
    usleep(2000)
}
func show(_ v: Double?) -> String { v.map { String(format: "%.0f", $0) } ?? "-" }
print("start=\(String(format: "%.3f", Date().timeIntervalSince1970 - (now() - start) / 1000)) pid=\(pid) listed=\(show(listed)) onscreen=\(show(onscreen)) watch=\(show(watched))")
usleep(UInt32(quitAfter * 1000))
process.terminate()
process.waitUntilExit()
