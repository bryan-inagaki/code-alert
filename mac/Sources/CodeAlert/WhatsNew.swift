// What is new, in the open panel after an update (Shell MA21): a page for each new feature, with an
// example of it being used, a sentence and the way to its setting. Which page shows, and when, is the
// engine's business (Panel PN16). The example is drawn here as it plays, so nothing is shipped or
// fetched for it.

import SwiftUI

/// What a page says. A new feature needs its name in `FEATURES` (whats_new.rs), its words here and
/// its example in `NewsContent`.
struct NewsWords {
    let title: String
    let text: String
    /// The example, for someone who cannot see it.
    let example: String

    static func of(_ feature: String) -> NewsWords? {
        switch feature {
        case "own_sounds":
            NewsWords(
                title: "Use your own sounds", text: "Drop a sound on the pill, then pick when it plays. Got one handy? Drop it here.",
                example: "A sound file is dropped on the pill, which asks when to play it, and Finished is clicked.")
        case "working_sound":
            NewsWords(
                title: "Hear your agents at work", text: "Give Working a sound and it plays as an agent starts. Tick Loop to keep it going until they’re all done.",
                example: "Loop is ticked for the Working sound, which then plays until the agent is done.")
        default: nil
        }
    }
}

private let STAGE_HEIGHT: CGFloat = 226

/// The example and the words. It scrolls where the panel's height leaves it too little room.
struct NewsContent: View {
    @ObservedObject var model: AppModel
    let page: NewsPage

    var body: some View {
        let words = NewsWords.of(page.feature)
        // A picture shows the moment that says most, as Reduce Motion does.
        let still = model.snap.still || !model.snap.live
        VStack(alignment: .leading, spacing: 0) {
            GeometryReader { room in
                ZStack(alignment: .topLeading) {
                    LinearGradient(colors: [rgb(52, 74, 104), rgb(76, 78, 110), rgb(107, 81, 96)], startPoint: .top, endPoint: .bottom)
                    Color.black.opacity(0.3).frame(height: 22)
                    switch page.feature {
                    case "own_sounds": DropExample(still: still, middle: room.size.width / 2, moments: model.snap.agents.sound_moments)
                    case "working_sound": WorkingExample(still: still, middle: room.size.width / 2)
                    default: EmptyView()
                    }
                }
            }
            .frame(height: STAGE_HEIGHT)
            .clipShape(RoundedRectangle(cornerRadius: 14))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(words?.example ?? "")
            .accessibilityAddTraits(.isImage)
            // Another page starts its own example from the beginning.
            .id(page.feature)
            Text(words?.title ?? "")
                .font(.system(size: model.textSize + 3, weight: .bold))
                .foregroundStyle(Ink.text)
                .padding(.top, 12)
                .accessibilityAddTraits(.isHeader)
            Text(words?.text ?? "")
                .font(.system(size: model.textSize))
                .foregroundStyle(Ink.text.opacity(0.82))
                // Both pages are as high as two lines, so that the buttons stay where they are.
                .lineLimit(2, reservesSpace: true)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 5)
        }
        .padding(.horizontal, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The bottom row, always in view.
struct NewsFooter: View {
    @ObservedObject var model: AppModel
    let page: NewsPage

    var body: some View {
        let last = page.number >= page.count
        HStack(spacing: 8) {
            if page.count > 1 {
                HStack(spacing: 6) {
                    ForEach(1...page.count, id: \.self) { n in
                        Circle().fill(n == page.number ? Ink.mint : Ink.faint.opacity(0.45)).frame(width: 6, height: 6)
                    }
                    Text("\(page.number) of \(page.count)").font(.system(size: 12)).foregroundStyle(Ink.dim).padding(.leading, 2)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Page \(page.number) of \(page.count)")
            }
            Spacer(minLength: 0)
            if page.number > 1 {
                Button("Back") { model.send("news_back") }.buttonStyle(QuietButtonStyle())
            }
            if !last {
                Button("Skip") { model.send("news_skip") }.buttonStyle(QuietButtonStyle())
            }
            Button("Show in Settings") { model.send("news_settings") }
                .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
            Button(last ? "Done" : "Next") { model.send("news_next") }
                .buttonStyle(PillButtonStyle(fill: Ink.mint, text: Ink.ink))
        }
        .padding(.horizontal, 14)
        .padding(.bottom, 12)
    }
}

// ---------------------------------------------------------------------------
// The examples
// ---------------------------------------------------------------------------

/// Plays the frames of an example again and again, each for its time, or shows the one that says
/// most. It stops when the page goes.
private struct Frames: ViewModifier {
    @Binding var frame: Int
    let times: [Double]
    let still: Bool
    let best: Int

    func body(content: Content) -> some View {
        content.task(id: still) {
            frame = still ? best : 0
            while !still {
                try? await Task.sleep(for: .seconds(times[frame]))
                if Task.isCancelled { return }
                frame = (frame + 1) % times.count
            }
        }
    }
}

private struct Pointer: View {
    var body: some View {
        Image(systemName: "cursorarrow")
            .font(.system(size: 19, weight: .medium))
            .foregroundStyle(.black)
            // The white edge of the Mac's own pointer, to be seen on black.
            .shadow(color: .white, radius: 0.5)
            .shadow(color: .white, radius: 0.5)
            .shadow(color: .white, radius: 0.5)
            .shadow(color: .white, radius: 0.5)
    }
}

/// The pill of the example, which opens downwards from the top of the small screen.
private struct SmallPill<Top: View, Content: View>: View {
    let size: CGSize
    @ViewBuilder let top: Top
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("storefront").font(.system(size: 11, weight: .semibold)).foregroundStyle(Ink.text)
                Spacer(minLength: 0)
                top
            }
            .padding(.horizontal, 12)
            .frame(height: 22)
            content
        }
        .frame(width: size.width, height: size.height, alignment: .top)
        .background(Ink.ink)
        .clipShape(UnevenRoundedRectangle(bottomLeadingRadius: size.height > 22 ? 15 : 8, bottomTrailingRadius: size.height > 22 ? 15 : 8))
    }
}

private struct AtWorkWave: View {
    var still: Bool
    @State private var since = Date()

    var body: some View {
        WaveView(wave: Wave(phase: 2, since: 10, long: false, unread: false, kids: [], tint: [63, 208, 194]), stamp: since, scale: 0.8, still: still)
            .frame(width: 26, height: 18)
    }
}

/// A file is dropped on the pill, which then asks when to play it, and "Finished" is clicked.
private struct DropExample: View {
    let still: Bool
    let middle: CGFloat
    let moments: [[String]]
    @State private var frame = 0

    private static let shown = [("needs_you", "Knock knock"), ("finished", "Done"), ("error", "Alarm chord"), ("reminder", "Knock knock"), ("working", "Off"), ("keep", "Later")]

    /// What happens, in order, and for how long. The file is let go first; the moment is picked after.
    private enum Step: Int, CaseIterable {
        case reach, grab, drag, over, drop, ask, aim, click, given, rest

        var lasts: Double {
            switch self {
            case .reach: 1
            case .grab: 0.25
            // The pill opens a little before the file is there.
            case .drag: 0.75
            case .over: 1
            case .drop: 0.4
            case .ask: 0.9
            case .aim: 0.95
            case .click: 0.2
            case .given: 2
            case .rest: 0.9
            }
        }
    }

    private var step: Step { Step(rawValue: frame) ?? .reach }

    var body: some View {
        let step = step
        let tray = step == .over || step == .drop, open = (Step.ask.rawValue...Step.given.rawValue).contains(frame)
        let size = open ? CGSize(width: 344, height: 158) : tray ? CGSize(width: 264, height: 82) : CGSize(width: 206, height: 22)
        let home = CGPoint(x: middle - 130, y: 152)
        let pointer = switch step {
        case .reach, .grab: home
        case .drag, .over, .drop, .ask: CGPoint(x: middle + 96, y: 52)
        case .aim, .click, .given: CGPoint(x: middle + 60, y: 64)
        case .rest: CGPoint(x: middle - 60, y: 192)
        }
        let held = step == .grab || step == .drag || step == .over || step == .drop
        ZStack(alignment: .topLeading) {
            SmallPill(size: size) {
                AtWorkWave(still: still)
            } content: {
                if tray {
                    Text("Drop to add “Marimba”")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Ink.mint)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .frame(height: 48)
                        .background(RoundedRectangle(cornerRadius: 9).fill(Ink.mint.opacity(step == .drop ? 0.25 : 0)))
                        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Ink.mint, style: StrokeStyle(lineWidth: 1.5, dash: [4, 3])))
                        .padding(.horizontal, 10)
                        .padding(.top, 3)
                } else if open {
                    choices(given: step == .given)
                }
            }
            .position(x: middle, y: size.height / 2)
            .animation(still ? nil : .easeOut(duration: 0.3), value: size)
            // Lying there, until it is picked up from this very place.
            file(named: true)
                .opacity(step == .reach || step == .rest ? 1 : 0)
                .position(home)
            // The pointer and the file it holds are one thing, so the two cannot drift apart.
            ZStack {
                if held {
                    file(named: step == .grab || step == .drag)
                        .scaleEffect(step == .drop ? 0.1 : 1)
                        .opacity(step == .drop ? 0 : 1)
                        .animation(still ? nil : .easeIn(duration: 0.3), value: step)
                        .transition(.identity)
                }
                Pointer()
                    .scaleEffect(step == .click ? 0.75 : 1, anchor: .topLeading)
                    .animation(still ? nil : .easeOut(duration: 0.12), value: step == .click)
                    .offset(x: 8, y: 6)
            }
            .frame(width: 90, height: 70)
            // Moved as a whole: without this the animations inside would each move their part at their own pace.
            .geometryGroup()
            .position(pointer)
            .animation(still ? nil : .easeInOut(duration: 0.8), value: pointer)
        }
        .modifier(Frames(frame: $frame, times: Step.allCases.map(\.lasts), still: still, best: Step.given.rawValue))
    }

    /// The same size with and without its name, so that it stays put under the pointer.
    private func file(named: Bool) -> some View {
        Image(systemName: "waveform")
            .font(.system(size: 17, weight: .semibold))
            .foregroundStyle(rgb(15, 159, 143))
            .frame(width: 32, height: 40)
            .background(RoundedRectangle(cornerRadius: 5).fill(.white))
            .overlay(alignment: .bottom) {
                Text("marimba.wav").font(.system(size: 11)).foregroundStyle(.white).fixedSize().offset(y: 17).opacity(named ? 1 : 0)
            }
    }

    private func choices(given: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(given ? "“Marimba” it is" : "Play “Marimba” when…")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Ink.text)
                .frame(height: 28)
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 6), GridItem(.flexible())], spacing: 5) {
                ForEach(Self.shown, id: \.0) { key, sound in
                    let lit = key == "finished" && frame >= Step.aim.rawValue
                    HStack(spacing: 4) {
                        Text(moments.first { $0.first == key }.map { $0[1] } ?? "Just keep it").fontWeight(.semibold).foregroundStyle(Ink.text)
                        Spacer(minLength: 2)
                        Text(lit && given ? "Marimba" : sound).foregroundStyle(lit && given ? Ink.mint : Ink.dim)
                        if lit && given {
                            Image(systemName: "checkmark").font(.system(size: 9, weight: .bold)).foregroundStyle(Ink.mint)
                        }
                    }
                    .font(.system(size: 11))
                    .lineLimit(1)
                    .padding(.horizontal, 9)
                    .frame(height: 28)
                    .background(RoundedRectangle(cornerRadius: 8).fill(lit ? Ink.mint.opacity(0.18) : Ink.card))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(lit ? Ink.mint : Ink.line, lineWidth: 1))
                }
            }
        }
        .padding(.horizontal, 10)
    }
}

/// Loop is ticked, the sound plays while the agent works, and stops when it is done.
private struct WorkingExample: View {
    let still: Bool
    let middle: CGFloat
    @State private var frame = 0
    @State private var rings = false

    var body: some View {
        // 0 off, 1 the pointer is on its way, 2 ticked, 3 at work, 4 done
        let looped = frame >= 2, busy = frame == 3
        let pointer = frame == 0 ? CGPoint(x: middle + 150, y: 208) : CGPoint(x: middle + 54, y: 178)
        ZStack(alignment: .topLeading) {
            SmallPill(size: CGSize(width: 206, height: 22)) {
                if busy {
                    AtWorkWave(still: still)
                } else if frame == 4 {
                    Text("Done").font(.system(size: 11, weight: .semibold)).foregroundStyle(Ink.done)
                }
            } content: {}
            .position(x: middle, y: 11)
            ZStack {
                if busy {
                    if still {
                        Circle().strokeBorder(Ink.mint.opacity(0.6), lineWidth: 2)
                    } else {
                        TimelineView(.animation) { time in
                            let t = time.date.timeIntervalSinceReferenceDate / 1.5
                            ForEach([0, 0.5], id: \.self) { lag in
                                let part = (t + lag).truncatingRemainder(dividingBy: 1)
                                Circle().strokeBorder(Ink.mint.opacity(0.9 * (1 - part)), lineWidth: 2).scaleEffect(0.5 + 1.1 * part)
                            }
                        }
                    }
                }
                Image(systemName: "speaker.wave.2.fill")
                    .font(.system(size: 25))
                    .foregroundStyle(busy ? Ink.mint : .white.opacity(0.55))
            }
            .frame(width: 62, height: 62)
            .position(x: middle, y: 84)
            HStack(spacing: 7) {
                VStack(alignment: .leading, spacing: 1) {
                    Text("Working").fontWeight(.semibold)
                    Text("An agent starts working").font(.system(size: 11)).foregroundStyle(.black.opacity(0.62))
                }
                Spacer(minLength: 0)
                Image(systemName: "checkmark")
                    .font(.system(size: 9, weight: .heavy))
                    .foregroundStyle(.white)
                    .opacity(looped ? 1 : 0)
                    .frame(width: 15, height: 15)
                    .background(RoundedRectangle(cornerRadius: 4).fill(looped ? rgb(37, 99, 235) : .white))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(looped ? .clear : .black.opacity(0.35), lineWidth: 1))
                Text("Loop")
                Text("Marimba").fontWeight(.semibold).padding(.leading, 12)
            }
            .font(.system(size: 13))
            .foregroundStyle(.black.opacity(0.88))
            .padding(.horizontal, 16)
            .frame(width: min(middle * 2 - 24, 380), height: 56)
            .background(RoundedRectangle(cornerRadius: 12).fill(rgb(244, 245, 247)))
            .position(x: middle, y: 170)
            Pointer()
                .opacity(busy || frame == 4 ? 0 : 1)
                .position(pointer)
                .animation(still || frame == 0 ? nil : .easeInOut(duration: 0.8), value: pointer)
        }
        .modifier(Frames(frame: $frame, times: [0.9, 1, 1, 4.2, 1.8], still: still, best: 3))
    }
}
