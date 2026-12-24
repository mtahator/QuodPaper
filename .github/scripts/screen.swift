// A screen that holds the app's whole window: a macOS runner starts with 1024x768.
//   swift .github/scripts/screen.swift
import CoreGraphics
import Foundation

let screen = CGMainDisplayID()
let modes = CGDisplayCopyAllDisplayModes(screen, nil) as? [CGDisplayMode] ?? []
let enough = modes.filter { $0.width >= 1440 && $0.height >= 1000 && $0.isUsableForDesktopGUI() }
// Kept after this program ends, which `CGDisplaySetDisplayMode` alone does not do.
var change: CGDisplayConfigRef?
guard let mode = enough.min(by: { $0.width * $0.height < $1.width * $1.height }),
  CGBeginDisplayConfiguration(&change) == .success,
  CGConfigureDisplayWithDisplayMode(change, screen, mode, nil) == .success,
  CGCompleteDisplayConfiguration(change, .permanently) == .success
else {
  print("no larger screen")
  exit(1)
}
// The windows are placed anew a moment later.
Thread.sleep(forTimeInterval: 2)
print("screen \(mode.width)x\(mode.height)")
