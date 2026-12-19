// The panel's window and everything around it that belongs to macOS: where the notch is, the pointer,
// the keyboard, the menu bar item and the settings window.

import AppKit
import CCodeAlert
import Combine
import SwiftUI

/// A panel that floats above everything and never makes Code Alert the active app. Clicking a
/// button leaves the keyboard where it was; clicking a text box takes it, and only for that long.
/// The side of the square the panel is drawn on: more than the open panel can ever need.
let CANVAS: CGFloat = 1200

final class IslandPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    /// macOS moves windows down out of the menu bar. This one belongs there, around the notch.
    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect { frameRect }
}

/// Lets the first click on the panel count, though its window is never the active one.
final class FirstMouseHostingView<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

final class PanelController: NSObject {
    private let model: AppModel
    private let panel: IslandPanel
    private let hotkeys = Hotkeys()
    private var host: NSView?
    private let holder = SoundDropView(frame: .zero)
    private var statusItem: NSStatusItem?
    private var soundsItem: NSMenuItem?
    private var settingsWindow: NSWindow?
    private var watching: [AnyCancellable] = []
    private var keyMonitor: Any?
    /// Counts changes of size, so a delayed step that has been overtaken does nothing.
    private var sizeTurn = 0
    private var openTurn = 0
    private var lastPointerIn = false

    init(model: AppModel) {
        self.model = model
        panel = IslandPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        super.init()

        // Just above the menu bar, so the panel can cover the notch area; on every desktop and over full-screen apps.
        panel.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenAuxiliary]
        // Making it a floating panel sets its level, so the level we want is set after.
        panel.isFloatingPanel = true
        panel.level = NSWindow.Level(rawValue: NSWindow.Level.mainMenu.rawValue + 3)
        panel.becomesKeyOnlyIfNeeded = true
        panel.hidesOnDeactivate = false
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.isMovable = false
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.appearance = NSAppearance(named: .darkAqua)
        panel.setAccessibilityTitle("Code Alert")

        let host = FirstMouseHostingView(rootView: IslandRoot(model: model))
        // The panel covers the notch; nothing of it should be pushed out of the way.
        host.safeAreaRegions = []
        host.sizingOptions = []
        // The drawing keeps one size and hangs from the top centre of the window, which only ever
        // uncovers more or less of it. Resizing the window then never moves what is drawn.
        host.frame = NSRect(x: -CANVAS / 2, y: -CANVAS, width: CANVAS, height: CANVAS)
        holder.model = model
        holder.host = host
        holder.autoresizesSubviews = true
        holder.addSubview(host)
        panel.contentView = holder
        self.host = host
        host.addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))

        model.pointerIn = { [weak self] in self?.pointerIn() ?? false }
        model.typing = { [weak self] in
            guard let panel = self?.panel else { return false }
            return panel.isKeyWindow && panel.firstResponder is NSText
        }
        model.onSnapshot = { [weak self] new, old in self?.react(new, old) }
        hotkeys.onPress = { [weak self] name in self?.model.send(["t": "hotkey", "id": name]) }

        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(screenChanged), name: NSApplication.didChangeScreenParametersNotification, object: nil)
        center.addObserver(self, selector: #selector(keyChanged), name: NSWindow.didBecomeKeyNotification, object: panel)
        center.addObserver(self, selector: #selector(keyChanged), name: NSWindow.didResignKeyNotification, object: panel)
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(keyChanged), name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        // The list's height decides the window's.
        model.$contentHeight.removeDuplicates().sink { [weak self] _ in
            DispatchQueue.main.async { self?.layout() }
        }.store(in: &watching)
        // Escape closes the panel while it has the keyboard.
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, event.keyCode == 53, event.window === self.panel, self.model.snap.open else { return event }
            self.model.send("escape")
            return nil
        }

        if debugging {
            NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseUp]) { event in
                debug("\(event.type == .leftMouseDown ? "mouse down" : "mouse up") at \(event.locationInWindow) in \(event.window === self.panel ? "the panel" : "another window"), key \(self.panel.isKeyWindow)")
                return event
            }
            #if DEBUG
            // Test builds only: press the mouse by itself, as "seconds:x,y" from the window's bottom left.
            for press in (ProcessInfo.processInfo.environment["CODE_ALERT_TEST_CLICK"] ?? "").split(separator: ";") {
                let parts = press.split(separator: ":"), at = parts.last?.split(separator: ",") ?? []
                guard parts.count == 2, at.count == 2, let seconds = Double(parts[0]), let x = Double(at[0]), let y = Double(at[1]) else { continue }
                DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
                    guard let panel = self?.panel else { return }
                    for (type, wait) in [(NSEvent.EventType.leftMouseDown, 0.0), (.leftMouseUp, 0.08)] {
                        DispatchQueue.main.asyncAfter(deadline: .now() + wait) {
                            if let event = NSEvent.mouseEvent(
                                with: type, location: NSPoint(x: x, y: y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                windowNumber: panel.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
                            {
                                debug("test \(type == .leftMouseDown ? "down" : "up") at \(x),\(y)")
                                panel.sendEvent(event)
                            }
                        }
                    }
                }
            }
            #endif
        }
        addStatusItem()
        react(model.snap, model.snap)
        if model.snap.open { openChanged(true) }
    }

    // ------------------------------------------------------------------
    // The pointer and the keyboard
    // ------------------------------------------------------------------

    /// The pointer is on the pill while the panel is closed, or on the panel while it is open.
    private func pointerIn() -> Bool {
        guard panel.isVisible else { return false }
        let mouse = NSEvent.mouseLocation
        if model.snap.open {
            return NSMouseInRect(mouse, panel.frame.insetBy(dx: -10, dy: -10), false)
        }
        let screen = model.screen.frame
        let w = model.closedSize.width + 8, h = model.closedSize.height + 2
        return NSMouseInRect(mouse, NSRect(x: screen.midX - w / 2, y: screen.maxY - h, width: w, height: h), false)
    }

    private func pointerMoved() {
        let now = pointerIn()
        if now != lastPointerIn {
            lastPointerIn = now
            model.update()
        }
    }

    @objc func mouseEntered(with event: NSEvent) { pointerMoved() }
    @objc func mouseExited(with event: NSEvent) { pointerMoved() }
    @objc func mouseMoved(with event: NSEvent) { pointerMoved() }

    @objc private func keyChanged() {
        model.updateSoon()
    }

    @objc private func screenChanged() {
        model.screen = ScreenInfo.current()
        model.update()
        layout()
    }

    // ------------------------------------------------------------------
    // Following the core
    // ------------------------------------------------------------------

    private func react(_ new: Snapshot, _ old: Snapshot) {
        if new.quit {
            quit()
            return
        }
        hotkeys.claim(base: new.hotkeys_base, answer: new.hotkeys_answer)
        holder.takes = new.takes_sounds
        soundsItem?.state = new.settings.sounds_on ? .on : .off
        if new.show_settings {
            model.showPlace(new.settings_place)
            showSettings()
        }
        if new.open != old.open {
            debug(new.open ? "panel opens" : "panel closes")
            openChanged(new.open)
        }
        layout()
        // A text box that went away (its card was answered) must not leave the keyboard with the panel.
        if panel.isKeyWindow {
            DispatchQueue.main.async { [weak self] in
                guard let panel = self?.panel, panel.isKeyWindow, !(panel.firstResponder is NSText) else { return }
                self?.releaseKeyboard()
            }
        }
    }

    private func openChanged(_ open: Bool) {
        openTurn += 1
        let turn = openTurn
        if open {
            model.showList = true
            // Cards count as on screen only once the panel has finished opening.
            DispatchQueue.main.asyncAfter(deadline: .now() + OPEN_SECONDS + 0.03) { [weak self] in
                guard let self, turn == self.openTurn, self.model.snap.open else { return }
                self.model.setFullyOpen(true)
            }
        } else {
            model.setFullyOpen(false)
            releaseKeyboard()
            DispatchQueue.main.asyncAfter(deadline: .now() + OPEN_SECONDS + 0.05) { [weak self] in
                guard let self, turn == self.openTurn, !self.model.snap.open else { return }
                self.model.showList = false
            }
        }
    }

    /// Gives the keyboard back to the app the person was working in.
    private func releaseKeyboard() {
        guard panel.isKeyWindow else { return }
        panel.makeFirstResponder(nil)
        panel.orderOut(nil)
        panel.orderFrontRegardless()
    }

    private func wanted() -> (size: CGSize, visible: Bool) {
        let s = model.snap
        if s.open {
            return (CGSize(width: model.openWidth + 2 * EAR, height: model.openHeight), true)
        }
        return (CGSize(width: model.closedSize.width + 2 * EAR, height: model.closedSize.height), !s.hidden && s.pill_w > 0.5)
    }

    /// Sizes the window to what is drawn in it. It grows at once, so there is room for the panel to
    /// animate into, and shrinks when the animation is over, so nothing invisible is left in the way of clicks.
    private func layout() {
        let (target, visible) = wanted()
        let current = panel.isVisible ? panel.frame.size : .zero
        let cover = CGSize(width: max(current.width, target.width), height: max(current.height, target.height))
        if visible {
            setSize(cover)
            if !panel.isVisible {
                panel.orderFrontRegardless()
            }
        }
        sizeTurn += 1
        let turn = sizeTurn
        if !visible || abs(cover.width - target.width) > 1 || abs(cover.height - target.height) > 1 {
            DispatchQueue.main.asyncAfter(deadline: .now() + OPEN_SECONDS + 0.05) { [weak self] in
                guard let self, turn == self.sizeTurn else { return }
                let (target, visible) = self.wanted()
                if visible {
                    self.setSize(target)
                } else {
                    self.panel.orderOut(nil)
                }
                self.pointerMoved()
            }
        }
        pointerMoved()
    }

    /// The window hangs from the top of the screen, centred.
    private func setSize(_ size: CGSize) {
        let screen = model.screen.frame
        let w = (size.width / 2).rounded(.up) * 2, h = size.height.rounded(.up)
        let frame = NSRect(x: (screen.midX - w / 2).rounded(), y: screen.maxY - h, width: w, height: h)
        if panel.frame != frame {
            host?.autoresizingMask = []
            panel.setFrame(frame, display: false)
            host?.frame = NSRect(x: (w - CANVAS) / 2, y: h - CANVAS, width: CANVAS, height: CANVAS)
            panel.display()
            debug("window \(Int(w)) x \(Int(h)) at \(Int(panel.frame.minX)),\(Int(panel.frame.minY))")
        }
    }

    // ------------------------------------------------------------------
    // Menu bar item, settings window, quitting
    // ------------------------------------------------------------------

    private func addStatusItem() {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        item.button?.image = PanelController.mark()
        item.button?.toolTip = "Code Alert"
        item.button?.setAccessibilityLabel("Code Alert")
        let menu = NSMenu()
        menu.addItem(withTitle: "Open Panel", action: #selector(menuToggle), keyEquivalent: "").target = self
        menu.addItem(withTitle: "Settings…", action: #selector(menuSettings), keyEquivalent: "").target = self
        menu.addItem(.separator())
        let sounds = menu.addItem(withTitle: "Sounds", action: #selector(menuSounds), keyEquivalent: "")
        sounds.target = self
        soundsItem = sounds
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit Code Alert", action: #selector(menuQuit), keyEquivalent: "").target = self
        item.menu = menu
        statusItem = item
    }

    /// The mark: a small swell of seven rounded bars.
    static func mark() -> NSImage {
        let image = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
            NSColor.black.setFill()
            for (i, h) in [7.0, 13, 21, 27, 21, 13, 7].enumerated() {
                let height = CGFloat(h) / 2
                let x = 9 + (CGFloat(i) - 3) * 2.4 - 0.75
                NSBezierPath(roundedRect: NSRect(x: x, y: 9 - height / 2, width: 1.5, height: height), xRadius: 0.75, yRadius: 0.75).fill()
            }
            return true
        }
        image.isTemplate = true
        return image
    }

    @objc private func menuToggle() { model.send("toggle") }
    @objc private func menuSettings() { model.send("open_settings") }
    @objc private func menuSounds() { model.send("toggle_sounds") }
    @objc private func menuQuit() { quit() }

    private func showSettings() {
        if settingsWindow == nil {
            let window = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 760, height: 600), styleMask: [.titled, .closable, .miniaturizable, .resizable],
                backing: .buffered, defer: false)
            window.title = "Code Alert Settings"
            window.contentViewController = NSHostingController(rootView: SettingsView(model: model))
            window.setContentSize(NSSize(width: 760, height: 600))
            window.contentMinSize = NSSize(width: 620, height: 420)
            window.isReleasedWhenClosed = false
            window.center()
            settingsWindow = window
        }
        NSApp.activate(ignoringOtherApps: true)
        settingsWindow?.makeKeyAndOrderFront(nil)
    }

    private func quit() {
        ca_stop()
        NSApp.terminate(nil)
    }
}

/// The menus nobody sees (Code Alert has no menu bar of its own) but whose shortcuts still work in
/// the settings window and the panel's text boxes: quit, close, and cut, copy and paste.
func standardMenu() -> NSMenu {
    let main = NSMenu()
    let app = NSMenu()
    app.addItem(withTitle: "Quit Code Alert", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    let file = NSMenu(title: "File")
    file.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
    let edit = NSMenu(title: "Edit")
    edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
    edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
    edit.addItem(.separator())
    edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
    edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
    edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
    edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
    for menu in [app, file, edit] {
        let item = NSMenuItem()
        item.submenu = menu
        main.addItem(item)
    }
    return main
}
