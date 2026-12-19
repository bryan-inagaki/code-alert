// Code Alert: a panel at the top of the screen that shows what your coding agents are doing and
// lets you answer them without switching windows.
//
// Started plainly it runs as a menu bar app with the floating panel. The picture options open
// nothing on the desktop, read and write nothing else, save one picture and exit.

import AppKit
import CCodeAlert

let arguments = Array(CommandLine.arguments.dropFirst())

func argument(_ name: String) -> String? {
    guard let i = arguments.firstIndex(of: name), i + 1 < arguments.count else { return nil }
    return arguments[i + 1]
}

enum Mode {
    /// The real thing: a floating panel at the top of the screen.
    case live(samples: Bool)
    /// A picture of the panel with sample sessions on a stand-in desktop.
    case panelShot(file: String, closed: Bool)
    /// Test builds only: records the panel frame by frame (see Film.swift).
    case film(folder: String)
    /// A picture of the settings window.
    case settingsShot(file: String)
}

let version = String(cString: ca_version())
if arguments.contains("--version") {
    print("code-alert \(version)")
    exit(0)
}
if arguments.contains("--help") || arguments.contains("-h") {
    print(
        """
        Code Alert \(version)

          code-alert                        run the panel
          code-alert --samples              run the panel with made-up sessions
          code-alert --screenshot FILE      save a picture of the open panel with sample sessions, then exit
                     [--demo asks|cut|calm|busy|solo|empty|update|update-installing|update-failed]
                                               which sample sessions
                     [--demo setup-welcome|setup-connect|setup-sounds|setup-behaviour|setup-tour]
                                               a step of setup
                     [--demo sound-over|sound-bad|sound-choose|sound-aim|sound-set|sound-asks]
                                               a sound being added (the first two with --closed)
                     [--demo news-own_sounds|news-working_sound]
                                               a page about what is new
                     [--closed]                the pill instead of the open panel
          code-alert --settings-shot FILE   save a picture of the settings window, then exit
                     [--tab agents|panel|sounds|shortcuts|about] [--demo sound-kept|sound-row|sound-tab]
        """)
    exit(0)
}

// A picture option with no file to write must not fall through to the real thing, which would
// write the launcher and start listening.
for option in ["--screenshot", "--settings-shot"] where arguments.contains(option) && argument(option) == nil {
    FileHandle.standardError.write("\(option) needs a file to write the picture to, for example: \(option) out.png\n".data(using: .utf8)!)
    exit(2)
}

let mode: Mode
if let file = argument("--screenshot") {
    mode = .panelShot(file: file, closed: arguments.contains("--closed"))
} else if let folder = argument("--film") {
    mode = .film(folder: folder)
} else if let file = argument("--settings-shot") {
    mode = .settingsShot(file: file)
} else {
    mode = .live(samples: arguments.contains("--samples"))
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var controller: PanelController?

    func applicationDidFinishLaunching(_ notification: Notification) {
        var config: [String: Any] = [:]
        switch mode {
        case .live(let samples):
            config["mode"] = samples ? "samples" : "live"
            // Started by a person: the panel opens once, so that starting the app can be seen.
            config["greet"] = true
        case .film:
            config["mode"] = "live"
        case .panelShot, .settingsShot:
            config["mode"] = "demo"
            config["demo"] = argument("--demo") ?? ProcessInfo.processInfo.environment["CODE_ALERT_DEMO"] ?? ""
        }
        let text = String(data: try! JSONSerialization.data(withJSONObject: config), encoding: .utf8)!
        let answer = text.withCString { ca_start($0, { DispatchQueue.main.async { AppModel.shared?.update() } }) }
        if let answer {
            defer { ca_free(answer) }
            let reply = try? JSONSerialization.jsonObject(with: Data(bytes: answer, count: strlen(answer))) as? [String: Any]
            if let problem = reply?["error"] as? String {
                FileHandle.standardError.write("\(problem)\n".data(using: .utf8)!)
                let running = problem.contains("already running")
                // Opened by hand while a copy is already running: say so, or it looks as if
                // nothing happened. The app has no Dock icon to show that it is there.
                if running, case .live = mode {
                    let note = NSAlert()
                    note.messageText = "Code Alert is already running"
                    note.informativeText = "Look for it at the top of your screen, around the notch, and in the menu bar. To use this copy instead, quit the one that is running first."
                    NSApp.activate(ignoringOtherApps: true)
                    note.runModal()
                }
                exit(running ? 0 : 1)
            }
        }

        switch mode {
        case .live:
            let model = AppModel()
            AppModel.shared = model
            // Started by a person: the one copy with an updater, worked out right after the first
            // snapshot (Shell MA19.2). Pictures, recordings and demos never make one.
            let updater = Updater(model: model)
            model.updater = updater
            updater.start()
            NSApp.mainMenu = standardMenu()
            controller = PanelController(model: model)
            // For automated smoke tests: leave by itself after the given number of seconds.
            if let seconds = ProcessInfo.processInfo.environment["CODE_ALERT_EXIT_AFTER"].flatMap(Double.init) {
                DispatchQueue.main.asyncAfter(deadline: .now() + seconds) {
                    ca_stop()
                    // Through the usual quit, so an install under way is ended first (MA19.5).
                    NSApp.terminate(nil)
                }
            }
            #if DEBUG
                // Test builds only: press shortcuts by themselves, as "seconds:name,seconds:name".
                for press in (ProcessInfo.processInfo.environment["CODE_ALERT_TEST_HOTKEYS"] ?? "").split(separator: ",") {
                    let parts = press.split(separator: ":")
                    if parts.count == 2, let seconds = Double(parts[0]) {
                        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) {
                            debug("test press \(parts[1])")
                            model.send(["t": "hotkey", "id": String(parts[1])])
                        }
                    }
                }
            #endif
        case .film(let folder):
            #if DEBUG
                Film.record(to: folder, seconds: argument("--seconds").flatMap(Double.init) ?? 5, fps: argument("--fps").flatMap(Double.init) ?? 30, script: argument("--script") ?? "")
            #else
                FileHandle.standardError.write("--film is only in a test build\n".data(using: .utf8)!)
                exit(2)
            #endif
        case .panelShot(let file, let closed):
            Shots.panel(to: file, closed: closed)
        case .settingsShot(let file):
            Shots.settings(to: file, tab: argument("--tab") ?? "agents", demo: argument("--demo") ?? "")
        }
    }

    /// Every quit but the engine's word to relaunch ends an install under way first, so that the
    /// copy that starts next is this one (Shell MA19.5, Settings ST8.13). The quit waits until the
    /// updater says its installer has heard (see `Updater.endForQuit`).
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let waits = AppModel.shared?.updater?.endForQuit(done: {
            sender.reply(toApplicationShouldTerminate: true)
        })
        return waits == true ? .terminateLater : .terminateNow
    }

    func applicationWillTerminate(_ notification: Notification) {
        ca_stop()
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
// No Dock icon, and never pull focus away from what the person is doing.
app.setActivationPolicy(.accessory)
app.run()
