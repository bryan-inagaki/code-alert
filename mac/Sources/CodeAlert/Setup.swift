// The guided setup in the open panel (Shell MA17): each step drawn from the snapshot's `setup`, and
// what is clicked sent back. Which step shows, and what a click does, is the engine's business.
// Nothing here is a text box, and nothing here takes the keyboard: the switch and the slider are
// drawn by hand rather than with the Mac's controls.

import SwiftUI

extension SetupInfo {
    var title: String {
        switch step {
        case "welcome": "Welcome to Code Alert"
        case "connect": "Connect your coding agents"
        case "sounds": "Sounds you can tell apart"
        case "behaviour": "When the panel opens by itself"
        case "tour": "See it work"
        default: ""
        }
    }

    /// What the forward button says: begin on the first step, finish on the last.
    var forward: String {
        number <= 1 ? "Get started" : number >= count ? "Done" : "Next"
    }
}

/// The step's title, always in view at the top (MA17.2).
struct SetupTitle: View {
    @ObservedObject var model: AppModel
    let setup: SetupInfo

    var body: some View {
        Text(setup.title)
            .font(.system(size: model.textSize + 2, weight: .semibold))
            .foregroundStyle(Ink.text)
            .lineLimit(2)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16)
            .padding(.top, 4)
            .padding(.bottom, 8)
            .accessibilityAddTraits(.isHeader)
    }
}

/// The bottom row, always in view: `Skip setup`, the dots, `Back` and the forward button (MA17.2).
struct SetupFooter: View {
    @ObservedObject var model: AppModel
    let setup: SetupInfo

    var body: some View {
        ZStack {
            HStack(spacing: 6) {
                ForEach(1...max(1, setup.count), id: \.self) { n in
                    Circle()
                        .fill(n == setup.number ? Ink.work : Ink.faint.opacity(0.45))
                        .frame(width: 6, height: 6)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Step \(setup.number) of \(setup.count)")
            HStack(spacing: 8) {
                Button("Skip setup") { model.send("setup_skip") }
                    .buttonStyle(QuietButtonStyle())
                Spacer(minLength: 0)
                if setup.number > 1 {
                    Button("Back") { model.send("setup_back") }
                        .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                }
                Button(setup.forward) { model.send("setup_next") }
                    .buttonStyle(PillButtonStyle(fill: Ink.mint, text: Ink.ink))
            }
        }
        .padding(.horizontal, 14)
        .padding(.top, 8)
        .padding(.bottom, 12)
        .overlay(alignment: .top) { Rectangle().fill(Ink.line).frame(height: 1).padding(.horizontal, 10) }
    }
}

/// While a real request waits, setup is only this line above the list (MA17.1).
struct SetupAsideLine: View {
    @ObservedObject var model: AppModel
    let setup: SetupInfo

    var body: some View {
        Text("Setup · step \(setup.number) of \(setup.count)")
            .font(.system(size: small(model.textSize - 1)))
            .foregroundStyle(Ink.dim)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
    }
}

/// The step's own content, between the title and the bottom row. It scrolls with the list.
struct SetupContent: View {
    @ObservedObject var model: AppModel
    let setup: SetupInfo

    private var size: CGFloat { model.textSize }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            switch setup.step {
            case "welcome": welcome
            case "connect": connect
            case "sounds": sounds
            case "behaviour": behaviour
            case "tour": tour
            default: EmptyView()
            }
        }
        .padding(.horizontal, 6)
        .padding(.bottom, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func words(_ text: String, color: Color = Ink.dim) -> some View {
        Text(text)
            .font(.system(size: small(size - 1)))
            .foregroundStyle(color)
            .fixedSize(horizontal: false, vertical: true)
    }

    // MA17.3
    private var welcome: some View {
        words("A quiet panel at the top of your screen that shows what your coding agents are doing, and tells you the moment one needs you. Setup takes about a minute.", color: Ink.text)
    }

    // MA17.4
    @ViewBuilder private var connect: some View {
        let agents = setup.agents ?? []
        if agents.isEmpty {
            words("No supported agent was found on this Mac.", color: Ink.text)
            if let names = setup.supported, !names.isEmpty {
                words(names.joined(separator: "  ·  "))
            }
            words("Install one, then choose Show Setup Again in Settings.")
        } else {
            words("Connecting adds a small hook entry to each agent's own settings, with a backup first.")
            if agents.filter({ $0.status != "installed" }).count > 1 {
                HStack {
                    Spacer(minLength: 0)
                    Button("Connect all") { model.send("connect_all") }
                        .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                }
            }
            VStack(spacing: 6) {
                ForEach(agents) { agent in
                    agentRow(agent)
                }
            }
        }
    }

    private func agentRow(_ agent: AgentRow) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 10) {
                Badge(letters: agent.badge, color: Color(agent.color), size: 22, agent: agent.id)
                Text(agent.name)
                    .font(.system(size: size, weight: .medium))
                    .foregroundStyle(Ink.text)
                    .lineLimit(1)
                Spacer(minLength: 8)
                switch agent.status {
                case "installed":
                    Text("Connected").font(.system(size: small(size - 1))).foregroundStyle(Ink.work).fixedSize()
                case "partial":
                    connectButton("Repair", agent)
                case "broken":
                    connectButton("Try Again", agent)
                default:
                    connectButton("Connect", agent)
                }
            }
            if let note = agent.note {
                Text(note)
                    .font(.system(size: small(size - 1)))
                    .foregroundStyle(agent.status == "broken" ? Ink.coral : Ink.dim)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 11).fill(Ink.card))
        .overlay(RoundedRectangle(cornerRadius: 11).strokeBorder(Ink.line, lineWidth: 1))
    }

    private func connectButton(_ label: String, _ agent: AgentRow) -> some View {
        Button(label) { model.send(["t": "connect", "id": agent.id]) }
            .buttonStyle(PillButtonStyle(fill: Ink.mint, text: Ink.ink))
            .accessibilityLabel("\(label) \(agent.name)")
    }

    // MA17.5
    @ViewBuilder private var sounds: some View {
        words("Each sound is shaped to say what happened, so you know without looking.")
        VStack(spacing: 6) {
            ForEach(setup.moments ?? [], id: \.moment) { moment in
                HStack(alignment: .center, spacing: 8) {
                    IconButton(symbol: "play.fill", tip: "Play the sound for \(moment.label)") {
                        model.send(["t": "test_sound", "name": moment.sound])
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(moment.label).font(.system(size: size)).foregroundStyle(Ink.text).lineLimit(1)
                        if let meaning = moment.meaning {
                            Text(meaning)
                                .font(.system(size: small(size - 2)))
                                .foregroundStyle(Ink.dim)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 5)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 11).fill(Ink.card))
                .overlay(RoundedRectangle(cornerRadius: 11).strokeBorder(Ink.line, lineWidth: 1))
            }
        }
        if let on = setup.sounds_on {
            SwitchRow(label: "Sounds", size: size, value: on) { model.binding(\.sounds_on).wrappedValue = $0 }
        }
        if let volume = setup.volume {
            HStack(spacing: 10) {
                Text("Volume").font(.system(size: size)).foregroundStyle(Ink.text)
                PanelSlider(label: "Volume", value: volume) { model.binding(\.volume).wrappedValue = $0 }
            }
            .padding(.horizontal, 6)
        }
    }

    // MA17.6: the labels the Settings window uses.
    @ViewBuilder private var behaviour: some View {
        if let attention = setup.expand_for_attention {
            SwitchRow(label: "Open when you are needed", help: "For approvals, questions and plans. Off: the pill just turns amber.", size: size, value: attention) {
                model.binding(\.expand_for_attention).wrappedValue = $0
            }
        }
        if let done = setup.expand_when_done {
            SwitchRow(label: "Open when an agent finishes", size: size, value: done) {
                model.binding(\.expand_when_done).wrappedValue = $0
            }
        }
    }

    // MA17.7: the caption; the tour's session follows in the list as any session.
    @ViewBuilder private var tour: some View {
        if let caption = setup.caption {
            words(caption, color: Ink.text)
        }
    }
}

/// A label, an optional explanation, and a switch at the right.
private struct SwitchRow: View {
    let label: String
    var help = ""
    let size: CGFloat
    let value: Bool
    let set: (Bool) -> Void

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(label).font(.system(size: size)).foregroundStyle(Ink.text)
                if !help.isEmpty {
                    Text(help)
                        .font(.system(size: small(size - 2)))
                        .foregroundStyle(Ink.dim)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            PanelSwitch(label: label, value: value, set: set)
        }
        .padding(.horizontal, 6)
    }
}

/// An on/off switch drawn in the panel's colours. It is not one of the Mac's controls, so a click
/// on it never gives the panel the keyboard.
struct PanelSwitch: View {
    let label: String
    let value: Bool
    let set: (Bool) -> Void

    var body: some View {
        Capsule()
            .fill(value ? Ink.mint : Ink.line)
            .frame(width: 34, height: 20)
            .overlay(alignment: value ? .trailing : .leading) {
                Circle().fill(value ? Ink.ink : Ink.dim).frame(width: 14, height: 14).padding(.horizontal, 3)
            }
            .contentShape(Capsule())
            .onTapGesture { set(!value) }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
            .accessibilityValue(value ? "On" : "Off")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { set(!value) }
    }
}

/// A slider from 0 to 1 drawn in the panel's colours, moved by dragging or clicking along it.
struct PanelSlider: View {
    let label: String
    let value: Double
    let set: (Double) -> Void

    var body: some View {
        GeometryReader { geo in
            let width = max(1, geo.size.width - 14)
            let at = min(1, max(0, value))
            ZStack(alignment: .leading) {
                Capsule().fill(Ink.line).frame(height: 4).padding(.horizontal, 7)
                Capsule().fill(Ink.mint).frame(width: width * at, height: 4).padding(.leading, 7)
                Circle().fill(Ink.text).frame(width: 14, height: 14).offset(x: width * at)
            }
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0).onChanged { drag in
                    let v = Double(min(1, max(0, (drag.location.x - 7) / width)))
                    set((v * 20).rounded() / 20)
                })
        }
        .frame(height: 20)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue("\(Int((value * 100).rounded())) percent")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: set(min(1, value + 0.05))
            case .decrement: set(max(0, value - 0.05))
            @unknown default: break
            }
        }
    }
}
