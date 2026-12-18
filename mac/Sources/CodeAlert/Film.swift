// Records the panel as it really is: the real views, driven by the real engine listening on its
// real socket, drawn somewhere no screen shows and saved frame by frame. Messages come in from the
// bridge helper like any agent's; the pointer and its clicks come from a script on the command line.
//
// Test builds only. A recording clicks its own buttons, and nothing that can answer an approval by
// itself may exist in the app people run. Run it with HOME set to a throwaway folder.

#if DEBUG
    import AppKit
    import CCodeAlert
    import SwiftUI

    /// A window that draws at twice the size whatever screen it is on, so a recording made on a
    /// plain screen is as sharp as one made on a Retina screen.
    private final class SharpWindow: NSWindow {
        override var backingScaleFactor: CGFloat { 2 }
    }

    enum Film {
        private static var window: NSWindow?
        private static var timer: DispatchSourceTimer?
        private static var pointerIn = false
        private static var openTurn = 0

        /// `script` is "seconds:what,seconds:what": `toggle`, `in` and `out` (the pointer on or off the
        /// panel), or `click@x;y` in points from the top left of the picture.
        static func record(to folder: String, seconds: Double, fps: Double, script: String) {
            let size = CGSize(width: 900, height: 620)
            let model = AppModel()
            AppModel.shared = model
            model.screen = ScreenInfo(frame: CGRect(origin: .zero, size: size), notchWidth: 186, barHeight: 32)
            model.pointerIn = { pointerIn }
            // What the panel's own window does when the engine opens or closes it.
            model.onSnapshot = { new, old in
                guard new.open != old.open else { return }
                openTurn += 1
                let turn = openTurn
                if new.open {
                    model.showList = true
                    DispatchQueue.main.asyncAfter(deadline: .now() + OPEN_SECONDS + 0.03) {
                        if turn == openTurn, model.snap.open { model.setFullyOpen(true) }
                    }
                } else {
                    model.setFullyOpen(false)
                    DispatchQueue.main.asyncAfter(deadline: .now() + OPEN_SECONDS + 0.05) {
                        if turn == openTurn, !model.snap.open { model.showList = false }
                    }
                }
            }
            model.update()

            // On the main screen, so it is drawn as sharply as that screen draws, but wholly see-through
            // and deaf to the real pointer: nobody sees it and nothing reaches it but the script.
            // The sharpest screen there is.
            let sharpest = NSScreen.screens.max { $0.backingScaleFactor < $1.backingScaleFactor }
            debug("film screens \(NSScreen.screens.map { $0.backingScaleFactor })")
            let corner = sharpest?.frame.origin ?? .zero
            let window = SharpWindow(contentRect: NSRect(x: corner.x, y: corner.y, width: size.width, height: size.height), styleMask: [.borderless], backing: .buffered, defer: false)
            window.appearance = NSAppearance(named: .darkAqua)
            window.isOpaque = false
            window.backgroundColor = .clear
            window.alphaValue = 0
            window.ignoresMouseEvents = true
            window.hasShadow = false
            let host = NSHostingView(rootView: IslandRoot(model: model).frame(width: size.width, height: size.height))
            host.safeAreaRegions = []
            host.frame = NSRect(origin: .zero, size: size)
            window.contentView = host
            window.orderFrontRegardless()
            Film.window = window
            debug("film at scale \(window.backingScaleFactor)")

            let url = URL(fileURLWithPath: folder)
            try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)

            for step in script.split(separator: ",") {
                let parts = step.split(separator: ":", maxSplits: 1)
                guard parts.count == 2, let at = Double(parts[0]) else { continue }
                let what = String(parts[1])
                DispatchQueue.main.asyncAfter(deadline: .now() + at) {
                    debug("film \(what)")
                    if what == "toggle" {
                        model.send("toggle")
                    } else if what == "in" || what == "out" {
                        pointerIn = what == "in"
                        model.update()
                    } else if what.hasPrefix("click@") {
                        let xy = what.dropFirst(6).split(separator: ";").compactMap { Double($0) }
                        guard xy.count == 2 else { return }
                        let point = NSPoint(x: xy[0], y: Double(size.height) - xy[1])
                        for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                            if let event = NSEvent.mouseEvent(with: kind, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: kind == .leftMouseDown ? 1 : 0) {
                                window.sendEvent(event)
                            }
                        }
                    }
                }
            }

            // Frames are drawn on the main thread as the clock allows and written off it. Each is named
            // by when it was drawn, so whoever puts them together can space them truly.
            let writers = DispatchGroup()
            let slots = DispatchSemaphore(value: 6)
            let began = Date()
            var count = 0
            let timer = DispatchSource.makeTimerSource(queue: .main)
            timer.schedule(deadline: .now() + 0.5, repeating: 1 / fps)
            timer.setEventHandler {
                let at = Date().timeIntervalSince(began) - 0.5
                if at >= seconds {
                    timer.cancel()
                    writers.wait()
                    FileHandle.standardError.write("code-alert: \(count) frames in \(folder)\n".data(using: .utf8)!)
                    ca_stop()
                    exit(0)
                }
                let scale = window.backingScaleFactor
                guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width * scale), pixelsHigh: Int(size.height * scale), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return }
                rep.size = size
                host.cacheDisplay(in: host.bounds, to: rep)
                count += 1
                let name = String(format: "f-%07.3f.png", at)
                slots.wait()
                DispatchQueue.global().async(group: writers) {
                    try? rep.representation(using: .png, properties: [:])?.write(to: url.appendingPathComponent(name))
                    slots.signal()
                }
            }
            timer.resume()
            Film.timer = timer
        }
    }
#endif
