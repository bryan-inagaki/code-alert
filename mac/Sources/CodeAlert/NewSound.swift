// Adding a sound of the person's own: the line under the pill and the moments in the panel while a
// file is dragged there and let go, and the view that takes the drop. What is shown, whether the
// file is taken and what it replaces are the engine's to say (Panel PN15).

import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// The space the drop is measured in: the fixed square the whole panel is drawn on.
let CANVAS_SPACE = "canvas"
/// Height of the line under the pill, with the room below it.
let TRAY: CGFloat = 56
private let CELL: CGFloat = 38
private let CELL_GAP: CGFloat = 6

enum SoundFile {
    /// What the file chooser offers. The engine has the last word on what is taken.
    static let types: [UTType] = [.wav, .aiff, .mp3, .mpeg4Audio] + [UTType("com.apple.coreaudio-format")].compactMap { $0 }

    /// How long the player says a file plays; 0 when it cannot play it.
    static func seconds(_ path: String) -> Double {
        // Looked at before it is opened: opening a pipe would wait for ever.
        var there = stat()
        guard stat(path, &there) == 0, there.st_mode & S_IFMT == S_IFREG else { return 0 }
        guard let sound = NSSound(contentsOfFile: path, byReference: true), sound.duration.isFinite else { return 0 }
        return sound.duration
    }
}

/// Holds the panel's drawing and takes files dragged onto it. It only reports: where the file is,
/// what it is called, and what was let go.
final class SoundDropView: NSView {
    weak var model: AppModel?
    /// The view the panel is drawn in, `CANVAS` on each side.
    weak var host: NSView?
    private var said: String?

    /// Files are taken only while the engine says so; otherwise the drag passes as if over any window.
    var takes = false {
        didSet {
            if takes == oldValue { return }
            if takes { registerForDraggedTypes([.fileURL]) } else { unregisterDraggedTypes() }
        }
    }

    private var busy: Bool { ["choose", "set"].contains(model?.snap.new_sound?.state) }

    private func files(_ drag: NSDraggingInfo) -> [URL] {
        drag.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    }

    private func place(_ drag: NSDraggingInfo) -> String {
        guard let model, let host, model.snap.open else { return "pill" }
        let at = host.convert(drag.draggingLocation, from: nil)
        let point = CGPoint(x: at.x, y: host.isFlipped ? at.y : host.bounds.height - at.y)
        return model.momentFrames.first { $0.value.contains(point) }?.key ?? "pill"
    }

    private func follow(_ drag: NSDraggingInfo) -> NSDragOperation {
        // The last sound is still being settled, and the engine takes no other until then.
        guard let model, !busy else {
            said = nil
            return []
        }
        let place = place(drag)
        if said != place {
            said = place
            let files = files(drag)
            guard let first = files.first else { return [] }
            model.send(["t": "drag_sound", "place": place, "name": first.lastPathComponent, "count": files.count])
        }
        // "Copy" puts a plus beside the pointer, so a file that is not taken gets the plain sign;
        // it can still be let go, to be told why.
        let wanted: NSDragOperation = model.snap.new_sound?.bad == true ? .generic : .copy
        let offered = drag.draggingSourceOperationMask
        return offered.contains(wanted) ? wanted : offered.intersection([.copy, .generic, .link])
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        said = nil
        return follow(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { follow(sender) }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        said = nil
        model?.send(["t": "drag_sound", "place": ""])
    }

    override func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool { true }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        said = nil
        let files = files(sender)
        guard let model, !busy, let first = files.first else {
            draggingExited(sender)
            return false
        }
        model.send(["t": "drop_sound", "place": place(sender), "path": first.path, "count": files.count, "seconds": SoundFile.seconds(first.path)])
        return model.snap.new_sound?.state != "refused"
    }
}

/// One line about the file over the pill, or why one was not taken.
struct SoundTray: View {
    let sound: NewSoundInfo
    let still: Bool
    @State private var shakes: CGFloat = 0

    var body: some View {
        let color = sound.bad ? Ink.coral : Ink.mint
        Text(sound.text)
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(color)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
            .padding(.horizontal, 10)
            .frame(maxWidth: .infinity)
            .frame(height: TRAY - 12)
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(color, style: StrokeStyle(lineWidth: 1.5, dash: [4, 3])))
            .modifier(Shake(turns: shakes))
            .padding(.horizontal, 12)
            .padding(.bottom, 12)
            .onAppear { shake(sound.state) }
            .onChange(of: sound.state) { _, state in shake(state) }
    }

    private func shake(_ state: String) {
        guard state == "refused", !still else { return }
        withAnimation(.linear(duration: 0.42)) { shakes += 1 }
    }
}

private struct Shake: GeometryEffect {
    var turns: CGFloat
    var animatableData: CGFloat {
        get { turns }
        set { turns = newValue }
    }

    func effectValue(size: CGSize) -> ProjectionTransform {
        let part = turns - turns.rounded(.down)
        return ProjectionTransform(CGAffineTransform(translationX: sin(part * .pi * 6) * 7 * (1 - part), y: 0))
    }
}

/// The moments a sound can be given to: dropped on, or clicked once it was let go.
struct MomentChooser: View {
    @ObservedObject var model: AppModel
    let sound: NewSoundInfo

    /// Fixed, so that the panel can open to its full size at once under the dragged file.
    static func height(_ sound: NewSoundInfo) -> CGFloat {
        let rows = CGFloat((sound.moments.count + 1) / 2)
        return 2 + 44 + rows * CELL + (rows - 1) * CELL_GAP + 38 + 8
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 10) {
                Button { model.send(["t": "test_sound", "name": sound.sound]) } label: {
                    Image(systemName: "play.fill")
                        .font(.system(size: 11))
                        .foregroundStyle(Ink.ink)
                        .frame(width: 28, height: 28)
                        .background(Circle().fill(Ink.mint))
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .disabled(sound.sound.isEmpty)
                .opacity(sound.sound.isEmpty ? 0.4 : 1)
                .help("Play it")
                .accessibilityLabel("Play it")
                Text(sound.text).font(.system(size: 14, weight: .semibold)).foregroundStyle(Ink.text).lineLimit(1)
            }
            .frame(height: 44)
            LazyVGrid(columns: [GridItem(.flexible(), spacing: CELL_GAP), GridItem(.flexible())], spacing: CELL_GAP) {
                ForEach(sound.moments, id: \.key) { moment in
                    MomentCell(moment: moment, waits: sound.state == "choose", still: model.snap.still) {
                        model.send(["t": "give_sound", "moment": moment.key])
                    }
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(CANVAS_SPACE)) } action: { model.momentFrames[moment.key] = $0 }
                }
            }
            HStack {
                Text(sound.foot).font(.system(size: 12)).foregroundStyle(Ink.dim).lineLimit(1)
                Spacer(minLength: 8)
                if !sound.back.isEmpty {
                    Button(sound.back) { model.send("sound_back") }
                        .buttonStyle(.plain)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Ink.text)
                        .padding(.horizontal, 8)
                        .frame(height: 28)
                        .contentShape(Rectangle())
                }
            }
            .frame(height: 38)
        }
        .padding(.horizontal, 12)
        .padding(.top, 2)
        .frame(height: MomentChooser.height(sound), alignment: .top)
        .onDisappear { model.momentFrames = [:] }
    }
}

private struct MomentCell: View {
    let moment: MomentChoice
    /// A click is waited for.
    let waits: Bool
    let still: Bool
    let pick: () -> Void
    @State private var hovered = false

    var body: some View {
        let lit = moment.hot || moment.on
        Button(action: pick) {
            HStack(spacing: 6) {
                Text(moment.name).font(.system(size: 13, weight: .semibold)).foregroundStyle(Ink.text).fixedSize()
                Spacer(minLength: 4)
                Text(moment.now).font(.system(size: 11.5)).foregroundStyle(moment.on ? Ink.mint : Ink.dim).truncationMode(.tail)
                if moment.on {
                    Image(systemName: "checkmark").font(.system(size: 11, weight: .bold)).foregroundStyle(Ink.mint)
                }
            }
            .lineLimit(1)
            .padding(.horizontal, 11)
            .frame(maxWidth: .infinity)
            .frame(height: CELL)
            .background(RoundedRectangle(cornerRadius: 10).fill(lit ? Ink.mint.opacity(moment.hot ? 0.2 : 0.12) : hovered && waits ? Ink.cardHover : Ink.card))
            .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(lit ? Ink.mint : Ink.line, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .allowsHitTesting(waits)
        .onHover { hovered = $0 }
        .scaleEffect(moment.hot && !still ? 1.035 : 1)
        .animation(still ? nil : .spring(duration: 0.18, bounce: 0.4), value: moment.hot)
        .accessibilityLabel("\(moment.name), now \(moment.now)")
    }
}
