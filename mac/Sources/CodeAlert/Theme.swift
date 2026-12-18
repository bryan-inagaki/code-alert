// Colours, the creature, and the small pieces every card shares.

import CCodeAlert
import SwiftUI

func rgb(_ r: Int, _ g: Int, _ b: Int) -> Color {
    Color(.sRGB, red: Double(r) / 255, green: Double(g) / 255, blue: Double(b) / 255, opacity: 1)
}

extension Color {
    /// A colour the core sent as red, green and blue.
    init(_ c: [Int]) {
        self = c.count == 3 ? rgb(c[0], c[1], c[2]) : .gray
    }
}

/// The smallest size for text that is read. Smaller sizes are for marks only.
func small(_ size: CGFloat) -> CGFloat {
    max(11, size)
}

/// The same colours as app/src/palette.rs.
enum Ink {
    /// The panel itself is pure black so it melts into the camera notch.
    static let ink = Color.black
    static let card = rgb(20, 21, 23)
    static let cardHover = rgb(29, 30, 33)
    static let well = rgb(12, 12, 14)
    static let line = rgb(38, 40, 44)
    static let text = rgb(242, 243, 245)
    static let dim = rgb(163, 166, 173)
    static let faint = rgb(128, 132, 140)
    /// Buttons, choices and selections.
    static let mint = rgb(94, 234, 212)
    /// Waiting for the person.
    static let need = rgb(255, 212, 82)
    /// Errors and "deny".
    static let coral = rgb(251, 113, 133)
    /// An agent or subagent at work.
    static let work = rgb(63, 208, 194)
    /// Finished.
    static let done = rgb(140, 200, 255)
    /// "Allow": white, so the one button that lets something happen stands out.
    static let allow = rgb(242, 243, 245)
}

/// The panel's shape: square on top, round below, with two small ears that blend into the screen edge.
/// The ears take `EAR` points on each side of the frame it is given.
struct IslandShape: Shape {
    var radius: CGFloat

    var animatableData: CGFloat {
        get { radius }
        set { radius = newValue }
    }

    func path(in rect: CGRect) -> Path {
        let l = rect.minX + EAR, r = rect.maxX - EAR, t = rect.minY, b = rect.maxY
        let rad = max(0, min(radius, (r - l) / 2, b - t))
        var p = Path()
        p.move(to: CGPoint(x: rect.maxX, y: t))
        p.addArc(tangent1End: CGPoint(x: r, y: t), tangent2End: CGPoint(x: r, y: t + EAR), radius: EAR)
        p.addLine(to: CGPoint(x: r, y: b - rad))
        p.addArc(tangent1End: CGPoint(x: r, y: b), tangent2End: CGPoint(x: r - rad, y: b), radius: rad)
        p.addLine(to: CGPoint(x: l + rad, y: b))
        p.addArc(tangent1End: CGPoint(x: l, y: b), tangent2End: CGPoint(x: l, y: b - rad), radius: rad)
        p.addLine(to: CGPoint(x: l, y: t + EAR))
        p.addArc(tangent1End: CGPoint(x: l, y: t), tangent2End: CGPoint(x: rect.minX, y: t), radius: EAR)
        p.closeSubpath()
        return p
    }
}

/// The wave: the small creature that shows a session's state. How it moves is decided in the core
/// (app/src/wave.rs); this only draws the pieces.
struct WaveView: View {
    let wave: Wave
    /// When the snapshot that `wave` came from was made.
    let stamp: Date
    var scale: CGFloat = 1
    /// The pointer is on it: the wave stands up a little.
    var perk = false
    /// Seconds this one runs behind the others, so a row of them is not in step.
    var lag: Double = 0
    /// Draw every part in the tint, not only the working ones: a subagent stays in its parent's colour
    /// when it has finished too.
    var tintAll = false
    /// Reduced motion: everything in its settled pose.
    var still = false

    /// Nothing moves any more: a finished or failed state long after its change, with no subagent beside it.
    private var settled: Bool {
        still || ((wave.phase == 9 || wave.phase == 10) && wave.since > 5 && wave.kids.isEmpty)
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: wave.phase == 0 || wave.stalled ? 1.0 / 12 : 1.0 / 60, paused: settled)) { context in
            Canvas { g, size in
                let elapsed = still ? 0 : Float(max(0, context.date.timeIntervalSince(stamp)))
                let t = still ? 0 : context.date.timeIntervalSinceReferenceDate - lag
                if wave.stalled {
                    drawStalled(&g, size: size, t: t)
                } else {
                    draw(&g, size: size, since: wave.since + elapsed, elapsed: elapsed, t: t)
                }
            }
        }
        .frame(width: 46 * scale, height: 26 * scale)
        .allowsHitTesting(false)
    }

    /// No progress: the wave gone flat, in the colour of something that wants a look, breathing slowly.
    private func drawStalled(_ g: inout GraphicsContext, size: CGSize, t: Double) {
        let breath = still ? 1 : 0.7 + 0.3 * (0.5 + 0.5 * sin(t * 1.6))
        let thick = 2 * scale, gap = 4 * scale
        for i in 0..<5 {
            let x = size.width / 2 + CGFloat(i - 2) * gap
            var bar = Path()
            bar.move(to: CGPoint(x: x, y: size.height / 2 - 1.2 * scale))
            bar.addLine(to: CGPoint(x: x, y: size.height / 2 + 1.2 * scale))
            g.stroke(bar, with: .color(Ink.need.opacity(breath)), style: StrokeStyle(lineWidth: thick, lineCap: .round))
        }
    }

    /// The colour the core draws work in (`WORK` in palette.rs).
    private static let work: (Float, Float, Float) = (63.0 / 255, 208.0 / 255, 194.0 / 255)

    private func draw(_ g: inout GraphicsContext, size: CGSize, since: Float, elapsed: Float, t: Double) {
        let cap = 16
        var out = [Float](repeating: 0, count: cap * Int(CA_WAVE_PART))
        var kids: [Float] = []
        for k in wave.kids.prefix(2) where k.count == 2 {
            kids.append(k[0] + elapsed)
            kids.append(k[1] < 0 ? -1 : k[1] + elapsed)
        }
        let n = ca_wave(wave.phase, since, wave.long, wave.unread, perk, t, kids, kids.count / 2, &out, cap)
        let center = CGPoint(x: size.width / 2, y: size.height / 2)
        for i in 0..<n {
            let p = out[(i * Int(CA_WAVE_PART))..<((i + 1) * Int(CA_WAVE_PART))]
            let b = p.startIndex
            let (x, y, w, h, turn) = (CGFloat(p[b]), CGFloat(p[b + 1]), CGFloat(p[b + 2]), CGFloat(p[b + 3]), CGFloat(p[b + 4]))
            let (opacity, glow) = (Double(p[b + 8]), Double(p[b + 9]))
            if opacity <= 0.01 || (w <= 0.05 && h <= 0.05) { continue }
            // The core draws work in the sea colour; each session shows it in its own.
            let work = abs(p[b + 5] - WaveView.work.0) < 0.004 && abs(p[b + 6] - WaveView.work.1) < 0.004 && abs(p[b + 7] - WaveView.work.2) < 0.004
            let color = (work || tintAll) && wave.tint.count == 3 ? Color(wave.tint) : Color(.sRGB, red: Double(p[b + 5]), green: Double(p[b + 6]), blue: Double(p[b + 7]), opacity: 1)
            let thick = min(w, h) * scale
            let length = (max(w, h) - min(w, h)) * scale
            let angle = turn * .pi / 180 + (h > w ? .pi / 2 : 0)
            let dx = cos(angle) * length / 2, dy = sin(angle) * length / 2
            let mid = CGPoint(x: center.x + x * scale, y: center.y + y * scale)
            var capsule = Path()
            capsule.move(to: CGPoint(x: mid.x - dx, y: mid.y - dy))
            // A dot is a line of no length with round ends.
            capsule.addLine(to: CGPoint(x: mid.x + dx + (length > 0.05 ? 0 : 0.001), y: mid.y + dy))
            if glow > 0.01 {
                g.stroke(capsule, with: .color(color.opacity(0.22 * glow * opacity)), style: StrokeStyle(lineWidth: thick + 5 * scale * glow, lineCap: .round))
            }
            g.stroke(capsule, with: .color(color.opacity(opacity)), style: StrokeStyle(lineWidth: thick, lineCap: .round))
        }
    }
}

/// An agent's badge: its own mark on its colour, or two letters when it has none.
struct Badge: View {
    let letters: String
    let color: Color
    var size: CGFloat = 18
    /// The agent's id, to find its mark by.
    var agent = ""

    var body: some View {
        Group {
            if let logo = Logos.image(agent) {
                Image(nsImage: logo)
                    .resizable()
                    .renderingMode(.template)
                    .aspectRatio(contentMode: .fit)
                    .frame(width: size * 0.62, height: size * 0.62)
                    .accessibilityHidden(true)
            } else {
                Text(letters).font(.system(size: size * 0.46, design: .monospaced))
            }
        }
        .foregroundStyle(color)
        .frame(width: size, height: size)
        .background(RoundedRectangle(cornerRadius: size * 0.3).fill(color.opacity(0.2)))
    }
}

/// The rounded buttons on a card.
struct PillButtonStyle: ButtonStyle {
    var fill: Color
    var text: Color
    var outline: Color?
    var radius: CGFloat = 8

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(text)
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, 10)
            .frame(minHeight: 28)
            .background(RoundedRectangle(cornerRadius: radius).fill(fill))
            .overlay(RoundedRectangle(cornerRadius: radius).strokeBorder(outline ?? .clear, lineWidth: 1))
            .opacity(configuration.isPressed ? 0.7 : 1)
            .contentShape(Rectangle())
    }
}

/// The small text-only buttons ("Add a note", "Back").
struct QuietButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 12))
            .foregroundStyle(configuration.isPressed ? Ink.text : Ink.dim)
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, 4)
            .frame(minHeight: 24)
            .contentShape(Rectangle())
    }
}

/// A text box inside the panel.
struct PanelField: View {
    let hint: String
    @Binding var text: String
    let size: CGFloat
    var onSubmit: () -> Void = {}

    var body: some View {
        TextField("", text: $text, prompt: Text(hint).foregroundStyle(Ink.faint))
            .textFieldStyle(.plain)
            .font(.system(size: size))
            .foregroundStyle(Ink.text)
            .padding(.horizontal, 8)
            .frame(minHeight: 26)
            .background(RoundedRectangle(cornerRadius: 7).fill(Ink.well))
            .overlay(RoundedRectangle(cornerRadius: 7).strokeBorder(Ink.line, lineWidth: 1))
            .onSubmit(onSubmit)
    }
}

/// A dark box with an outline, for text the person should read.
struct Well<Content: View>: View {
    var horizontal: CGFloat = 9
    var vertical: CGFloat = 7
    @ViewBuilder var content: Content

    var body: some View {
        content
            .padding(.horizontal, horizontal)
            .padding(.vertical, vertical)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 8).fill(Ink.well))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Ink.line, lineWidth: 1))
    }
}
