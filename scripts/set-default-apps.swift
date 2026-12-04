// Makes an app the default for the given file extensions, replacing defaults the user chose.
// Usage: swift scripts/set-default-apps.swift /Applications/Office.app docx xlsx pptx pdf

import AppKit
import UniformTypeIdentifiers

let arguments = CommandLine.arguments.dropFirst()
guard let appPath = arguments.first, arguments.count > 1,
      let bundleID = Bundle(path: appPath)?.bundleIdentifier
else {
    print("usage: set-default-apps.swift <App.app> <extension>...")
    exit(2)
}
var failed = false
for ext in arguments.dropFirst() {
    guard let type = UTType(filenameExtension: ext) else {
        print("\(ext): no system type")
        failed = true
        continue
    }
    // NSWorkspace.setDefaultApplication leaves a handler the user picked in Finder in place;
    // Launch Services' role handler replaces it.
    let status = LSSetDefaultRoleHandlerForContentType(type.identifier as CFString, .all, bundleID as CFString)
    let now = NSWorkspace.shared.urlForApplication(toOpen: type)?.lastPathComponent ?? "none"
    print("\(ext) (\(type.identifier)) → \(now)\(status == noErr ? "" : " [status \(status)]")")
    failed = failed || status != noErr
}
exit(failed ? 1 : 0)
