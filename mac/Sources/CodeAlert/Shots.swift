// Pictures of the panel and the settings window with made-up sessions, for checking how they look
// without touching the desktop or anybody's files.

import AppKit
import CCodeAlert
import SwiftUI

enum Shots {
    private static var window: NSWindow?

    /// The panel on a stand-in desktop: a soft two-tone backdrop with a menu bar strip and a notch.
    static func panel(to file: String, closed: Bool) {
        let size = CGSize(width: 900, height: 620)
        ca_force_open(!closed)
        let model = AppModel()
        AppModel.shared = model
        model.screen = ScreenInfo(frame: CGRect(origin: .zero, size: size), notchWidth: 186, barHeight: 32)
        model.showList = !closed
        model.fullyOpen = !closed
        model.update()
        let view = ZStack(alignment: .top) {
            LinearGradient(colors: [rgb(52, 74, 104), rgb(124, 92, 110)], startPoint: .top, endPoint: .bottom)
            Color.black.opacity(0.27).frame(height: 32)
            IslandRoot(model: model)
        }
        .frame(width: size.width, height: size.height)
        show(view, size: size, dark: true, to: file)
    }

    static func settings(to file: String, tab: String, demo: String) {
        let model = AppModel()
        AppModel.shared = model
        let size = CGSize(width: 760, height: 600)
        show(SettingsView(model: model, tab: tab, over: ["sound-row": "finished", "sound-tab": ""][demo]).frame(width: size.width, height: size.height), size: size, dark: false, to: file)
    }

    private static func show<V: View>(_ view: V, size: CGSize, dark: Bool, to file: String) {
        // Somewhere no screen shows it.
        let window = NSWindow(contentRect: NSRect(x: -20000, y: -20000, width: size.width, height: size.height), styleMask: [.borderless], backing: .buffered, defer: false)
        if dark {
            window.appearance = NSAppearance(named: .darkAqua)
        }
        let host = NSHostingView(rootView: view)
        host.safeAreaRegions = []
        host.frame = NSRect(origin: .zero, size: size)
        window.contentView = host
        window.orderFrontRegardless()
        Shots.window = window
        // A picture run must never hang whoever started it.
        DispatchQueue.global().asyncAfter(deadline: .now() + 60) {
            FileHandle.standardError.write("code-alert: no picture after 60 seconds\n".data(using: .utf8)!)
            exit(2)
        }
        // Long enough for the list to be measured and every move to have finished.
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) {
            host.layoutSubtreeIfNeeded()
            guard let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) else {
                FileHandle.standardError.write("code-alert: the window gave no picture\n".data(using: .utf8)!)
                exit(1)
            }
            host.cacheDisplay(in: host.bounds, to: rep)
            let url = URL(fileURLWithPath: file)
            do {
                try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                guard let png = rep.representation(using: .png, properties: [:]) else { throw CocoaError(.fileWriteUnknown) }
                try png.write(to: url)
            } catch {
                FileHandle.standardError.write("code-alert: could not save \(file): \(error.localizedDescription)\n".data(using: .utf8)!)
                exit(1)
            }
            ca_stop()
            exit(0)
        }
    }
}
