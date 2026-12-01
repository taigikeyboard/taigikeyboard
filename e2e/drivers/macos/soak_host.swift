// The soak run's text field on macOS, and its keyboard: one NSTextView in its
// own window, driven over stdin / stdout by e2e/drivers/macos/soak.py. Built
// with swiftc (a SwiftUI-free AppKit app; known-pitfalls: compile, never
// `swift -`). One JSON line answers each command:
//
//   state                         {"text": committed, "preedit": marked text, "focused"}
//   clear | present               empty the field | activate this app and focus the field
//   move center|bottom|right      place the window in the visible frame
//   frame                         {"x", "y", "width", "height"}: the window in screen points, top-left origin
//   select <input source id> [probe]  {"current": id} once the source is selected; with `probe`,
//                                 once a probe key composes there (the input method is attached)
//   current                       {"current": id} of the active input source
//   prefs <domain> <json object>  write the keys into the domain (null removes one), then sync once
//   others <input source id>      {"sources": [...]}: the enabled keyboard sources one can switch to, but this one
//   tap <wait s> <shift 0|1> <c>  wait, then type the US key that types c unshifted
//   press <name> <shift 0|1>      enter space backspace escape tab capslock left right up down home end
//   chord <mod+mod> <c or name>   ctrl alt shift cmd held around one key
//
// Keys are CGEvents posted to the HID tap, so they reach the active input
// method like a hardware keyboard's (the terminal running this needs the
// Accessibility permission). Every key first checks that this app is
// frontmost with the field focused, and answers an error instead of typing
// anywhere else. Started with `backdrop` as the title, the window instead
// fills the visible screen: the app-switch target, and an opaque wall behind
// the host so screenshots never show what else is on the maintainer's screen.
import AppKit
import Carbon

// US (ANSI) virtual key codes, by the unshifted character or key name.
let keyCodes: [String: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12,
    "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23,
    "=": 24, "9": 25, "7": 26, "-": 27, "8": 28, "0": 29, "]": 30, "o": 31, "u": 32, "[": 33, "i": 34,
    "p": 35, "l": 37, "j": 38, "'": 39, "k": 40, ";": 41, "\\": 42, ",": 43, "/": 44, "n": 45, "m": 46,
    ".": 47, "`": 50, " ": 49,
    "enter": 36, "tab": 48, "space": 49, "backspace": 51, "escape": 53, "capslock": 57,
    "home": 115, "end": 119, "left": 123, "right": 124, "down": 125, "up": 126,
]
let modifierFlags: [String: CGEventFlags] = [
    "ctrl": .maskControl, "alt": .maskAlternate, "shift": .maskShift, "cmd": .maskCommand,
]
// IMK attaches to the field a moment after the source is selected (spiked 2026-12-01: keys typed
// before it arrive as plain letters), so a `select … probe` types `a` until it composes.
let attachTimeout: TimeInterval = 10

final class Host: NSObject {
    let window: NSWindow
    let field = NSTextView(frame: NSRect(x: 0, y: 0, width: 900, height: 60))

    init(title: String) {
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 900, height: 60),
                          styleMask: [.titled], backing: .buffered, defer: false)
        super.init()
        window.title = title
        field.font = NSFont.systemFont(ofSize: 18)
        window.contentView = field
        window.center()
        if title == "backdrop", let area = NSScreen.main?.visibleFrame {
            window.setFrame(area, display: true)
            window.backgroundColor = .windowBackgroundColor
        }
        present()
    }

    func present() {
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(field)
    }

    var focused: Bool {
        NSApp.isActive && window.isKeyWindow && window.firstResponder === field
            && NSWorkspace.shared.frontmostApplication?.processIdentifier == getpid()
    }

    func state() -> [String: Any] {
        let text = field.string as NSString
        let marked = field.hasMarkedText() ? field.markedRange() : NSRange(location: NSNotFound, length: 0)
        let preedit = marked.location == NSNotFound ? "" : text.substring(with: marked)
        let committed = marked.location == NSNotFound ? text as String : text.replacingCharacters(in: marked, with: "")
        return ["text": committed, "preedit": preedit, "focused": focused]
    }

    func move(_ at: String) {
        guard let area = window.screen?.visibleFrame ?? NSScreen.main?.visibleFrame else { return }
        let size = window.frame.size, margin: CGFloat = 24
        let x = at == "right" ? area.maxX - size.width - margin : area.midX - size.width / 2
        let y = at == "bottom" ? area.minY + margin : area.midY - size.height / 2
        window.setFrameOrigin(NSPoint(x: x, y: y))
    }

    func send(_ code: CGKeyCode, flags: CGEventFlags) -> String? {
        guard focused else { return "not frontmost: keys go only to the soak host field" }
        for down in [true, false] {
            guard let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down) else {
                return "could not create the key event"
            }
            event.flags = flags
            event.post(tap: .cghidEventTap)
            if down { usleep(10_000) }
        }
        return nil
    }

    /// Selects the source; the reader thread waits for it, off the main run loop.
    func select(_ sourceID: String) -> String? {
        let filter = [kTISPropertyInputSourceID as String: sourceID] as CFDictionary
        guard let sources = TISCreateInputSourceList(filter, false)?.takeRetainedValue() as? [TISInputSource],
              let source = sources.first else { return "no input source \(sourceID)" }
        TISSelectInputSource(source)
        return nil
    }

    /// Writes every key into another app's preferences and syncs once, so its
    /// observers see one change rather than one per key.
    func prefs(domain: String, json: String) -> [String: Any] {
        guard let values = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] else {
            return ["error": "prefs takes a JSON object"]
        }
        for (key, value) in values {
            CFPreferencesSetAppValue(key as CFString, value is NSNull ? nil : value as CFPropertyList, domain as CFString)
        }
        CFPreferencesAppSynchronize(domain as CFString)
        return ["ok": true]
    }

    func others(than sourceID: String) -> [String] {
        let filter = [kTISPropertyInputSourceIsSelectCapable as String: true,
                      kTISPropertyInputSourceCategory as String: kTISCategoryKeyboardInputSource as String] as CFDictionary
        let sources = TISCreateInputSourceList(filter, false)?.takeRetainedValue() as? [TISInputSource] ?? []
        return sources.compactMap { source -> String? in
            guard let pointer = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { return nil }
            let id = Unmanaged<CFString>.fromOpaque(pointer).takeUnretainedValue() as String
            return id == sourceID ? nil : id
        }
    }

    func currentSource() -> String {
        let source = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
        guard let pointer = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { return "" }
        return Unmanaged<CFString>.fromOpaque(pointer).takeUnretainedValue() as String
    }

    func run(_ line: String) -> [String: Any] {
        let parts = line.split(separator: " ", maxSplits: 3, omittingEmptySubsequences: false).map(String.init)
        func keyResult(_ error: String?) -> [String: Any] { error.map { ["error": $0] } ?? ["ok": true] }
        switch parts.first ?? "" {
        case "state": return state()
        case "clear":
            // A composition left open must not carry into the next clause's field.
            field.inputContext?.discardMarkedText()
            field.string = ""
            return ["ok": true]
        case "present": present(); return ["ok": true]
        case "move": move(parts.count > 1 ? parts[1] : "center"); return ["ok": true]
        case "current": return ["current": currentSource()]
        case "frame":
            // screencapture -R counts from the top-left of the main display.
            let frame = window.frame, top = NSScreen.screens.first?.frame.maxY ?? frame.maxY
            return ["x": frame.minX, "y": top - frame.maxY, "width": frame.width, "height": frame.height]
        case "prefs" where parts.count >= 3:
            return prefs(domain: parts[1], json: parts.dropFirst(2).joined(separator: " "))
        case "others": return ["sources": others(than: parts.count > 1 ? parts[1] : "")]
        case "tap" where parts.count == 4:
            // The wait already happened on the reader thread, off the main run loop.
            guard let code = keyCodes[parts[3]] else { return ["error": "no US key types \(parts[3])"] }
            return keyResult(send(code, flags: parts[2] == "1" ? .maskShift : []))
        case "press" where parts.count >= 3:
            guard let code = keyCodes[parts[1]] else { return ["error": "no key \(parts[1])"] }
            return keyResult(send(code, flags: parts[2] == "1" ? .maskShift : []))
        case "chord" where parts.count >= 3:
            let key = parts.count == 4 ? " " : parts[2]
            guard let code = keyCodes[key] else { return ["error": "no key \(key)"] }
            let flags = parts[1].split(separator: "+").reduce(CGEventFlags()) { $0.union(modifierFlags[String($1)] ?? []) }
            return keyResult(send(code, flags: flags))
        default: return ["error": "unknown command \(line)"]
        }
    }
}

/// `select <id> [probe]`, run on the reader thread so the waits never block the main run loop.
func selectAndWait(_ arguments: [String]) -> [String: Any] {
    guard let wanted = arguments.first else { return ["error": "select takes an input source id"] }
    var error: String?
    DispatchQueue.main.sync { error = host.select(wanted) }
    if let error { return ["error": error] }
    var current = ""
    let deadline = Date().addingTimeInterval(attachTimeout)
    repeat {
        usleep(50_000)
        DispatchQueue.main.sync { current = host.currentSource() }
    } while current != wanted && Date() < deadline
    guard arguments.contains("probe"), current == wanted else { return ["current": current] }
    var attached = false
    while !attached && Date() < deadline {
        DispatchQueue.main.sync { _ = host.send(keyCodes["a"]!, flags: []) }
        usleep(150_000)
        DispatchQueue.main.sync {
            attached = host.field.hasMarkedText()
            _ = host.send(keyCodes["escape"]!, flags: [])
            host.field.inputContext?.discardMarkedText()
            host.field.string = ""
        }
    }
    return attached ? ["current": current] : ["error": "\(wanted) never composed a probe key"]
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let host = Host(title: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "soakhost")
DispatchQueue.global().async {
    while let line = readLine() {
        if line.hasPrefix("tap "), let wait = Double(line.split(separator: " ")[1]) {
            usleep(useconds_t(wait * 1_000_000))
        }
        var answer: [String: Any] = [:]
        if line.hasPrefix("select ") {
            answer = selectAndWait(line.split(separator: " ").dropFirst().map(String.init))
        } else {
            DispatchQueue.main.sync { answer = host.run(line) }
        }
        let data = (try? JSONSerialization.data(withJSONObject: answer)) ?? Data("{}".utf8)
        FileHandle.standardOutput.write(data + Data("\n".utf8))
    }
    exit(0)
}
app.run()
