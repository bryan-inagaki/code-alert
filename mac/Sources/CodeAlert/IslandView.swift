// The panel: the small pill beside the notch, and the open list hanging from it.

import SwiftUI

/// The curve the panel opens and closes on.
func openAnimation(still: Bool) -> Animation? {
    still ? nil : .timingCurve(0.33, 1, 0.68, 1, duration: OPEN_SECONDS)
}

struct IslandRoot: View {
    @ObservedObject var model: AppModel

    var body: some View {
        let s = model.snap
        let width = s.open ? model.openWidth : model.closedSize.width
        let height = s.open ? model.openHeight : model.closedSize.height
        let tray = s.open ? nil : s.new_sound
        let radius: CGFloat = s.open ? 24 : tray != nil ? 20 : 11
        ZStack(alignment: .top) {
            if s.open || (!s.hidden && s.pill_w > 0.5) {
                IslandShape(radius: radius)
                    .fill(Ink.ink)
                    .frame(width: width + 2 * EAR, height: height)
            }
            if let tray {
                SoundTray(sound: tray, still: s.still)
                    .frame(width: width)
                    .background(alignment: .bottom) {
                        UnevenRoundedRectangle(bottomLeadingRadius: radius, bottomTrailingRadius: radius)
                            .strokeBorder((tray.bad ? Ink.coral : Ink.mint).opacity(0.55), lineWidth: 2)
                            .frame(width: width, height: height)
                    }
                    .padding(.top, CGFloat(s.pill_h))
                    .transition(.opacity)
            }
            if !s.hidden {
                PillView(model: model)
                    .frame(width: CGFloat(s.pill_w), height: CGFloat(s.pill_h))
                    .opacity(s.open ? 0 : 1)
                    .allowsHitTesting(!s.open)
            }
            if model.showList {
                OpenPanel(model: model)
                    .frame(width: model.openWidth, height: model.openHeight, alignment: .top)
                    .opacity(s.open ? 1 : 0)
                    .mask(alignment: .top) {
                        IslandShape(radius: radius).frame(width: width + 2 * EAR, height: height)
                    }
                    .allowsHitTesting(s.open)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        // The same for the open panel: coming in and going out are both reported.
        .onHover { _ in model.update() }
        .animation(openAnimation(still: s.still), value: s.open)
        .animation(openAnimation(still: s.still), value: model.openHeight)
        .animation(openAnimation(still: s.still), value: s.pill_w)
        .animation(openAnimation(still: s.still), value: model.closedSize)
        .coordinateSpace(.named(CANVAS_SPACE))
        .ignoresSafeArea()
        .preferredColorScheme(.dark)
    }
}

// ---------------------------------------------------------------------------
// Closed: the pill
// ---------------------------------------------------------------------------

struct PillView: View {
    @ObservedObject var model: AppModel
    @State private var hovered = false

    /// The marks are drawn as large as the rows of the open list draw them.
    private static let markScale: CGFloat = 1.15
    private static let markWidth: CGFloat = 28

    var body: some View {
        let s = model.snap
        Group {
            if let pill = s.pill {
                sides(pill, s)
            } else if !s.has_notch {
                Circle().fill(Ink.faint).frame(width: 6, height: 6)
            } else {
                Color.clear
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .contentShape(Rectangle())
        // The window's own tracking does not report the pointer over this view, which takes hover
        // for itself, so the engine is told from here too. Where the pointer is, it asks macOS.
        .onHover {
            hovered = $0
            model.update()
        }
        .onTapGesture { model.send("toggle") }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(s.summary.isEmpty ? "Code Alert" : "Code Alert, \(s.summary)")
        .accessibilityHint("Opens the list of sessions")
        .accessibilityAddTraits(.isButton)
    }

    /// Left of the notch: who, or how many. Right of it: a mark for each session. Both sides keep
    /// their width whatever they show, with the contents centred in each; what goes in them is the core's choice.
    private func sides(_ pill: Pill, _ s: Snapshot) -> some View {
        let side = max(0, CGFloat(s.pill_w - s.middle_w) / 2)
        return HStack(spacing: 0) {
            HStack(spacing: 6) {
                if let name = pill.name {
                    Badge(letters: name.badge, color: Color(name.badge_color), agent: name.agent)
                    Text(name.text).font(.system(size: 12)).foregroundStyle(Ink.text).lineLimit(1).truncationMode(.tail)
                    if !name.verb.isEmpty {
                        Text(name.verb).font(.system(size: 12)).foregroundStyle(Color(name.verb_color)).lineLimit(1).fixedSize()
                    }
                } else if pill.logo {
                    LogoBars()
                } else {
                    Text(pill.words).font(.system(size: 12)).foregroundStyle(Color(pill.words_color)).lineLimit(1).fixedSize()
                }
            }
            // Each side's contents sit in the middle of it, between the pill's end and the notch.
            .padding(.horizontal, 8)
            .frame(width: side)
            Spacer(minLength: 0).frame(width: CGFloat(s.middle_w))
            HStack(spacing: 0) {
                ForEach(Array(pill.marks.enumerated()), id: \.offset) { i, mark in
                    // A session by itself has room for the subagents that split off beside it.
                    let alone = pill.marks.count == 1 && mark.more == 0
                    WaveView(wave: mark.wave, stamp: model.snapTime, scale: mark.wave.kids.isEmpty ? PillView.markScale : 1, perk: hovered, lag: Double(i) * 0.37, still: s.still)
                        .frame(width: alone ? (mark.wave.kids.isEmpty ? 34 : 46) : PillView.markWidth)
                    if mark.more > 0 {
                        Text("\(mark.more)").font(.system(size: 12)).foregroundStyle(Ink.dim).fixedSize().padding(.leading, 1)
                    }
                }
                if !pill.status.isEmpty {
                    Text(pill.status).font(.system(size: 12)).foregroundStyle(Color(pill.status_color)).lineLimit(1).padding(.leading, 4)
                }
            }
            .padding(.horizontal, 8)
            .frame(width: side)
        }
    }
}

/// The app's mark: seven bars standing on one line, the fifth in amber. The same heights as the
/// wordmark and the icon.
struct LogoBars: View {
    private static let heights: [CGFloat] = [84, 132, 198, 258, 300, 222, 108]
    var height: CGFloat = 13

    var body: some View {
        HStack(alignment: .bottom, spacing: 1.6) {
            ForEach(Array(Self.heights.enumerated()), id: \.offset) { i, h in
                Capsule().fill(i == 4 ? Ink.need : Ink.work).frame(width: 2, height: max(2, h / 300 * height))
            }
        }
        .frame(height: height, alignment: .bottom)
        .accessibilityHidden(true)
    }
}

// ---------------------------------------------------------------------------
// Open: the header and the list
// ---------------------------------------------------------------------------

struct OpenPanel: View {
    @ObservedObject var model: AppModel
    /// Heights of what the list reports: its own contents, and setup's title and bottom row,
    /// which stay in view above and below it (Shell MA17.2).
    @State private var listHeight: CGFloat = 40
    @State private var titleHeight: CGFloat = 0
    @State private var footerHeight: CGFloat = 0
    /// The update notice's height with its margins, while it shows (MA18.1).
    @State private var noticeHeight: CGFloat = 0
    /// The Rex note's height with its margins, while it shows (MA22.1).
    @State private var rexNoteHeight: CGFloat = 0
    /// The bottom row of a page about a new feature, while it shows (MA21.2).
    @State private var newsFooterHeight: CGFloat = 0

    var body: some View {
        let s = model.snap
        // The step itself, while setup runs and is not aside (MA17.1).
        let step = s.setup.flatMap { $0.aside ? nil : $0 }
        VStack(spacing: 0) {
            HeaderView(model: model)
                .frame(height: model.headerHeight)
            if let step {
                SetupTitle(model: model, setup: step)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { titleHeight = $0; report(step: true) }
            }
            ScrollView(.vertical) {
                VStack(alignment: .leading, spacing: 7) {
                    if let setup = s.setup, setup.aside {
                        SetupAsideLine(model: model, setup: setup)
                    }
                    if let step {
                        SetupContent(model: model, setup: step)
                    }
                    if let news = s.news {
                        NewsContent(model: model, page: news)
                    }
                    if let empty = s.empty {
                        EmptyCard(model: model, empty: empty)
                    }
                    ForEach(s.sessions) { card in
                        SessionCard(model: model, card: card, flashing: card.pending != nil && card.pending?.req == s.flash)
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height in
                    listHeight = max(height, 40)
                    report(step: step != nil)
                }
            }
            .scrollBounceBehavior(.basedOnSize)
            .coordinateSpace(.named("list"))
            .onGeometryChange(for: CGSize.self) { $0.size } action: { model.setViewport($0) }
            .padding(.horizontal, 10)
            .padding(.top, 2)
            .padding(.bottom, 10)
            .frame(maxHeight: model.listShown ? .infinity : 0)
            .clipped()
            // Under the list, which keeps its own height above it (MA20.3).
            if let sound = s.new_sound {
                if sound.choosing {
                    MomentChooser(model: model, sound: sound)
                } else {
                    SoundTray(sound: sound, still: s.still)
                }
            }
            if let step {
                SetupFooter(model: model, setup: step)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { footerHeight = $0; report(step: true) }
            }
            if let news = s.news {
                NewsFooter(model: model, page: news)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { newsFooterHeight = $0; report(step: step != nil) }
                    .onDisappear { newsFooterHeight = 0; report(step: step != nil) }
            }
            // Under the list and always in view, just above any update notice (MA22.1).
            if s.rex_note {
                RexNote(model: model)
                    .padding(.horizontal, 12)
                    .padding(.bottom, s.update?.card == true ? 8 : 12)
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { rexNoteHeight = $0; report(step: step != nil) }
                    .onDisappear { rexNoteHeight = 0; report(step: step != nil) }
            }
            // Under the list and always in view: the list scrolls above it (MA18.1).
            if let update = s.update, update.card {
                UpdateNotice(model: model, update: update)
                    .padding(.horizontal, 12)
                    .padding(.bottom, 12)
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { noticeHeight = $0; report(step: step != nil) }
                    .onDisappear { noticeHeight = 0; report(step: step != nil) }
            }
        }
        .onChange(of: step == nil) { _, none in report(step: !none) }
    }

    /// The height the list wants: its contents, with a step showing the step's title and bottom row,
    /// and the update notice and the Rex note with their margins.
    private func report(step: Bool) {
        let notice = model.snap.update?.card == true ? noticeHeight : 0
        let rexNote = model.snap.rex_note ? rexNoteHeight : 0
        model.contentHeight = listHeight + (step ? titleHeight + footerHeight : 0) + (model.snap.news == nil ? 0 : newsFooterHeight) + notice + rexNote
    }
}

struct HeaderView: View {
    @ObservedObject var model: AppModel
    /// When the quit button was clicked once and is waiting for the second click.
    @State private var quitArmed: Date?

    var body: some View {
        let s = model.snap
        HStack(spacing: 4) {
            Text(s.summary)
                .font(.system(size: 13))
                .foregroundStyle(s.summary_need ? Ink.need : Ink.text)
                .lineLimit(1)
            Spacer(minLength: 0)
            IconButton(symbol: s.settings.sounds_on ? "speaker.wave.2.fill" : "speaker.slash.fill", tip: s.settings.sounds_on ? "Sounds are on" : "Sounds are off", tint: s.settings.sounds_on ? nil : Ink.coral) {
                model.send("toggle_sounds")
            }
            IconButton(symbol: "slider.horizontal.3", tip: "Settings") {
                model.send("open_settings")
            }
            if quitArmed != nil {
                // After one click the quit button turns into a "Quit?" that needs a second click.
                Button("Quit?") { model.send("quit") }
                    .buttonStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundStyle(Ink.coral)
                    .frame(width: 52, height: 26)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Ink.coral.opacity(0.2)))
                    .help("Click again to quit Code Alert")
            } else {
                IconButton(symbol: "power", tip: "Quit Code Alert") {
                    let armed = Date()
                    quitArmed = armed
                    DispatchQueue.main.asyncAfter(deadline: .now() + 4) {
                        if quitArmed == armed { quitArmed = nil }
                    }
                }
            }
        }
        .padding(.leading, 16)
        .padding(.trailing, 14)
        .onChange(of: s.open) { _, open in
            if !open { quitArmed = nil }
        }
    }
}

struct IconButton: View {
    let symbol: String
    let tip: String
    var tint: Color?
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(tint ?? Ink.text.opacity(hovered ? 1 : 0.8))
                .frame(width: 28, height: 26)
                .background(RoundedRectangle(cornerRadius: 6).fill(hovered ? Ink.cardHover : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovered = $0 }
        .help(tip)
        .accessibilityLabel(tip)
    }
}

/// A newer version is out (Shell MA18.2): install it, get it from the page, or put it off until a
/// still newer one; while it installs, how far it is, with Cancel. It belongs to no session. Its
/// buttons are drawn like the panel's others and take no keyboard.
struct UpdateNotice: View {
    @ObservedObject var model: AppModel
    let update: UpdateNote

    private var installing: Bool { update.state == "downloading" || update.state == "ready" }

    private var title: String {
        switch update.state {
        case "downloading", "ready": return "Installing \(update.version)"
        case "failed": return "Couldn't install \(update.version)"
        default: return "Update available"
        }
    }

    private var detail: String {
        switch update.state {
        case "downloading": return update.part.map { "Downloading… \($0)%" } ?? "Downloading…"
        case "ready": return "Ready. Restarts when nothing is waiting on you."
        case "failed": return "Get it from the download page."
        default: return "Version \(update.version) · you have \(update.current)"
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack(spacing: 10) {
                Circle()
                    .fill(Ink.work)
                    .frame(width: 7, height: 7)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(Ink.text)
                    Text(detail)
                        .font(.system(size: 11.5))
                        .foregroundStyle(Ink.dim)
                }
                .lineLimit(1)
                Spacer(minLength: 8)
                if installing {
                    Button("Cancel") { model.send("update_cancel") }
                        .buttonStyle(QuietButtonStyle())
                        .help("Stop, and keep this version")
                } else {
                    Button("Later") { model.send(["t": "update_later", "version": update.version]) }
                        .buttonStyle(QuietButtonStyle())
                        .help("Hide this until a newer version comes out")
                    // After a failed install only the page is offered (Settings ST8.13).
                    if update.install && update.state != "failed" {
                        Button("Install") { model.send(["t": "update_install", "version": update.version]) }
                            .buttonStyle(PillButtonStyle(fill: Ink.work, text: Ink.ink))
                            .help("Download Code Alert \(update.version) and restart into it")
                    } else {
                        Button("Get it") {
                            if let page = URL(string: update.url) { NSWorkspace.shared.open(page) }
                        }
                        .buttonStyle(PillButtonStyle(fill: Ink.work, text: Ink.ink))
                        .help("Open the download page for Code Alert \(update.version)")
                    }
                }
            }
            if update.state == "downloading" {
                UpdateBar(part: update.part)
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, 9)
        .padding(.vertical, 8)
        .background(RoundedRectangle(cornerRadius: 11).fill(Ink.card))
        .overlay(RoundedRectangle(cornerRadius: 11).strokeBorder(Ink.work.opacity(0.35), lineWidth: 1))
    }
}

/// Rex would not show a session because its Remote Control is off (Shell MA22.2): what to turn on,
/// and where. It belongs to no session. Its one button is drawn like the panel's others and takes
/// no keyboard.
struct RexNote: View {
    @ObservedObject var model: AppModel

    var body: some View {
        HStack(spacing: 10) {
            Circle()
                .fill(Ink.need)
                .frame(width: 7, height: 7)
            VStack(alignment: .leading, spacing: 2) {
                Text("Turn on Remote Control in Rex")
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundStyle(Ink.text)
                Text("Rex → Settings → General")
                    .font(.system(size: 11.5))
                    .foregroundStyle(Ink.dim)
            }
            .lineLimit(1)
            Spacer(minLength: 8)
            Button("Hide") { model.send("rex_note_hide") }
                .buttonStyle(QuietButtonStyle())
                .help("Hide this until Rex refuses a jump again")
        }
        .padding(.leading, 12)
        .padding(.trailing, 9)
        .padding(.vertical, 8)
        .background(RoundedRectangle(cornerRadius: 11).fill(Ink.card))
        .overlay(RoundedRectangle(cornerRadius: 11).strokeBorder(Ink.need.opacity(0.35), lineWidth: 1))
    }
}

/// The thin bar under a download, filled to how far it is (Shell MA18.2).
struct UpdateBar: View {
    let part: Int?

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Ink.line)
                Capsule()
                    .fill(Ink.work)
                    .frame(width: geo.size.width * CGFloat(min(max(part ?? 0, 0), 100)) / 100)
            }
        }
        .frame(height: 3)
        .padding(.leading, 17)
        .padding(.trailing, 3)
        .accessibilityLabel(part.map { "Downloaded \($0) percent" } ?? "Downloading")
    }
}

/// Shown when no agent is running and setup is not.
struct EmptyCard: View {
    @ObservedObject var model: AppModel
    let empty: EmptyState

    var body: some View {
        let size = model.textSize
        VStack(alignment: .leading, spacing: 6) {
            Text("No agents running").font(.system(size: size + 1, weight: .semibold)).foregroundStyle(Ink.text)
            Text("Start one in your terminal and it will show up here.").font(.system(size: small(size - 1))).foregroundStyle(Ink.dim)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 13).fill(Ink.card))
        .overlay(RoundedRectangle(cornerRadius: 13).strokeBorder(Ink.line, lineWidth: 1))
    }
}
