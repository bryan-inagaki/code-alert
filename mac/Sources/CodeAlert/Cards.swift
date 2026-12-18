// A session in the list, and the cards for what it is waiting on: an approval, a question or a plan.

import SwiftUI

/// Width of the column at the left of a session: its mark, or its dot on a one-line row.
private let GUTTER: CGFloat = 34
/// The tallest the text inside the action box may be, so a card's box and buttons fit in the smallest panel.
private let ACTION_TEXT_MAX: CGFloat = 124
/// The same for a plan.
private let PLAN_TEXT_MAX: CGFloat = 170

struct SessionCard: View {
    @ObservedObject var model: AppModel
    let card: Card
    /// An answer on this card did not take effect just now.
    let flashing: Bool
    @State private var hovered = false

    var body: some View {
        let jumps = model.snap.settings.click_to_jump
        VStack(alignment: .leading, spacing: 5) {
            head
                .contentShape(Rectangle())
                .onTapGesture {
                    model.send(["t": "mark_read", "ses": card.id.json])
                    if jumps {
                        model.send(["t": "jump", "ses": card.id.json])
                    }
                }
                .help(card.tip ?? "")
                .contextMenu {
                    Button("Go to this session") { model.send(["t": "jump", "ses": card.id.json]) }
                    Button("Remove from the list") { model.send(["t": "remove", "ses": card.id.json]) }
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(jumps ? .isButton : [])
            if let subs = card.subs {
                // The wave of a full row sits 3 points to the left of the middle of its column.
                SubagentBox(
                    subs: subs, tint: card.wave.tint, waveCentre: GUTTER / 2 - (card.full ? 3 : 0), textStart: GUTTER + 8, stamp: model.snapTime, size: model.textSize,
                    still: model.snap.still)
            }
            if let p = card.pending {
                PendingCard(model: model, p: p, form: model.form(for: p))
                    .padding(.top, 2)
                    // A request that takes another's place starts afresh, scrolled to the top.
                    .id(p.req)
                if p.queued > 0 {
                    Text("\(p.queued) more request\(p.queued == 1 ? "" : "s") from this session after this one")
                        .font(.system(size: small(model.textSize - 2)))
                        .foregroundStyle(Ink.faint)
                }
            } else if card.attention {
                Button("Go to it") { model.send(["t": "jump", "ses": card.id.json]) }
                    .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.need, outline: Ink.need.opacity(0.5)))
            }
        }
        // The outline's width counts in the layout: a flash takes it from the margin, so no card moves
        // (a card that moves starts its one second again).
        .padding(.horizontal, card.full ? 11 : 12)
        .padding(.vertical, card.full ? 9 : 2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 13).fill(fill))
        .overlay(RoundedRectangle(cornerRadius: 13).strokeBorder(outline, lineWidth: flashing ? 2 : 1))
        .onHover { hovered = $0 }
    }

    // Only a session that needs the person gets a box around it.
    private var fill: Color {
        if flashing { return Ink.need.opacity(0.14) }
        if card.needs && card.full { return Ink.card }
        return hovered ? Ink.card.opacity(0.7) : .clear
    }

    private var outline: Color {
        guard card.full else { return .clear }
        if flashing { return Ink.need }
        return card.needs ? Ink.need.opacity(0.55) : .clear
    }

    private var head: some View {
        let size = model.textSize
        return HStack(alignment: .center, spacing: 8) {
            WaveView(wave: card.wave, stamp: model.snapTime, scale: card.full ? 1.15 : 0.75, still: model.snap.still)
                .frame(width: GUTTER, height: size + 6)
                .offset(x: card.full ? -3 : 0)
            VStack(alignment: .leading, spacing: 2) {
                titleLine
                if let prompt = card.prompt {
                    (Text("You: ").foregroundStyle(Ink.dim) + Text(prompt).foregroundStyle(Ink.text.opacity(0.88)))
                        .font(.system(size: small(size - 1)))
                        .lineLimit(1)
                }
                if let line = card.line {
                    Text(line.text)
                        .font(.system(size: small(size - 1)))
                        .foregroundStyle(Color(line.color))
                        .lineLimit(line.rows)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// "project ⎇ worktree · name", cut short where the tags begin. The last tag says how long ago the
    /// session was last heard from; a finished one nobody has looked at yet has its mark there.
    private var titleLine: some View {
        let size = model.textSize
        let color = card.full ? Ink.text : Ink.dim
        var title = Text("")
        if let project = card.project {
            title = title + Text(project).fontWeight(.semibold)
            if let worktree = card.worktree {
                title = title + Text(" ⎇ \(worktree)").foregroundStyle(Ink.faint)
            }
            title = title + Text(" · ").fontWeight(.semibold)
        }
        title = title + Text(card.name).fontWeight(.semibold)
        return HStack(spacing: 5) {
            title
                .font(.system(size: size))
                .foregroundStyle(color)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
            ForEach(Array(card.tags.enumerated()), id: \.offset) { _, tag in
                Chip(text: tag.text, color: tag.plain ? Ink.dim : Color(tag.color), fill: tag.plain ? Ink.cardHover : Color(tag.color).opacity(0.18), size: size)
            }
            if let age = card.age {
                Chip(text: age, color: Ink.faint, fill: Ink.card, size: size, minWidth: 28)
            } else {
                WaveView(wave: Wave(phase: 9, since: 30, long: false, unread: true, kids: [], tint: []), stamp: model.snapTime, scale: 0.85, still: true)
                    .frame(width: 28, height: size + 4)
            }
        }
        .frame(height: size + 6)
    }
}

/// A small tag on a session's first line.
struct Chip: View {
    let text: String
    let color: Color
    let fill: Color
    let size: CGFloat
    var minWidth: CGFloat = 0

    var body: some View {
        Text(text)
            .font(.system(size: small(size - 2.5)))
            .foregroundStyle(color)
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, 6)
            .frame(minWidth: minWidth)
            .frame(height: size + 4)
            .background(RoundedRectangle(cornerRadius: 5).fill(fill))
    }
}

/// The box under a session with its subagents: what each one is, how it is going, and what it is doing.
struct SubagentBox: View {
    let subs: Subs
    /// The parent's colour: the line and every subagent's wave are drawn in it.
    let tint: [Int]
    /// How far the parent's wave sits from the row's left edge, so the line starts under it.
    let waveCentre: CGFloat
    /// Where the parent's title starts, so the rows line up with it.
    let textStart: CGFloat
    let stamp: Date
    let size: CGFloat
    let still: Bool

    var body: some View {
        let plain = Font.system(size: small(size - 1))
        let bold = Font.system(size: small(size - 1), weight: .semibold)
        let colour = tint.count == 3 ? Color(tint) : Ink.work
        VStack(alignment: .leading, spacing: 2) {
            Text("Subagents · \(subs.summary)")
                .font(.system(size: small(size - 2)))
                .foregroundStyle(Ink.faint)
                .lineLimit(1)
                .frame(height: size + 3)
            ForEach(Array(subs.rows.enumerated()), id: \.offset) { i, row in
                HStack(spacing: 0) {
                    // A running one moves, a little out of step with the others; a finished one has come to rest.
                    // Both are in the parent's colour, except one that waits for the person.
                    WaveView(wave: row.wave, stamp: stamp, scale: 0.6, lag: Double(i) * 0.3, tintAll: !row.waiting, still: still)
                        .frame(width: 14)
                        .opacity(row.over ? 0.6 : 1)
                    Text(row.name)
                        .font(bold)
                        .foregroundStyle(row.over ? Ink.dim : Ink.text)
                        .lineLimit(1)
                        .padding(.leading, 6)
                    // A long name gives way to the state.
                    Text(row.state).font(plain).foregroundStyle(Ink.faint).lineLimit(1).fixedSize().padding(.leading, 8)
                    Spacer(minLength: 0)
                }
                .frame(height: size + 5)
                if let activity = row.activity {
                    Text(activity)
                        .font(plain)
                        .foregroundStyle(row.waiting ? Ink.need : Ink.dim)
                        .lineLimit(1)
                        .padding(.leading, 20)
                        .frame(height: size + 5)
                }
            }
            if let more = subs.more {
                Text(more).font(plain).foregroundStyle(Ink.faint).padding(.leading, 20).frame(height: size + 5)
            }
        }
        .padding(.vertical, 2)
        // The line is 2 points wide and centred under the wave; the rows start where the title does.
        .padding(.leading, textStart - waveCentre + 1)
        .frame(maxWidth: .infinity, alignment: .leading)
        // The line that says whose they are: it comes down from under the parent's wave.
        .overlay(alignment: .leading) {
            Capsule().fill(colour.opacity(0.45)).frame(width: 2)
        }
        .padding(.leading, waveCentre - 1)
        .padding(.bottom, 4)
        .accessibilityElement(children: .combine)
    }
}

// ---------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------

struct PendingCard: View {
    @ObservedObject var model: AppModel
    let p: PendingView
    @ObservedObject var form: FormState

    var body: some View {
        Group {
            switch p.ask {
            case "approval": ApprovalCard(model: model, p: p, form: form)
            case "plan": PlanCard(model: model, p: p, form: form)
            default: QuestionCard(model: model, p: p, form: form)
            }
        }
        .onDisappear { model.place(p.req, nil) }
    }
}

/// Reports where a card's text box and buttons are, so the core can tell whether they are wholly on screen.
private struct Placed: ViewModifier {
    let model: AppModel
    let req: ReqId

    func body(content: Content) -> some View {
        content.onGeometryChange(for: CGRect.self) { $0.frame(in: .named("list")) } action: { frame in
            model.place(req, frame)
        }
    }
}

/// Text in a box that scrolls once it is taller than `maxHeight`. Says whether all of it can be seen:
/// it fits, or the box is scrolled to its end.
private struct ScrollBox<Content: View>: View {
    let maxHeight: CGFloat
    var seen: (_ fits: Bool, _ atEnd: Bool) -> Void = { _, _ in }
    @ViewBuilder var content: Content
    @State private var height: CGFloat = 0
    @State private var atEnd = false

    var body: some View {
        ScrollView(.vertical) {
            content
                .frame(maxWidth: .infinity, alignment: .leading)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { h in
                    height = h
                    seen(h <= maxHeight + 0.5, atEnd)
                }
        }
        .frame(height: min(max(height, 1), maxHeight))
        .scrollBounceBehavior(.basedOnSize)
        .onScrollGeometryChange(for: Bool.self) { g in
            g.contentOffset.y + g.containerSize.height >= g.contentSize.height - 1
        } action: { _, end in
            atEnd = end
            seen(height > 0 && height <= maxHeight + 0.5, end)
        }
    }
}

/// The whole action, line by line: additions and removals in colour, notes faint.
private func actionText(_ detail: String, size: CGFloat) -> Text {
    var out = AttributedString()
    let lines = detail.split(separator: "\n", omittingEmptySubsequences: false)
    for (i, line) in lines.enumerated() {
        var piece = AttributedString(i + 1 < lines.count ? String(line) + "\n" : String(line))
        piece.foregroundColor = line.hasPrefix("+ ") ? Ink.work : line.hasPrefix("- ") ? Ink.coral : line.hasPrefix("# ") ? Ink.faint : Ink.text
        out.append(piece)
    }
    return Text(out).font(.system(size: size, design: .monospaced))
}

struct ApprovalCard: View {
    @ObservedObject var model: AppModel
    let p: PendingView
    @ObservedObject var form: FormState
    @State private var fits = true

    var body: some View {
        let size = model.textSize
        VStack(alignment: .leading, spacing: 5) {
            Text(p.heading).font(.system(size: small(size - 1))).foregroundStyle(Ink.need).lineLimit(1)
            VStack(alignment: .leading, spacing: 5) {
                if !p.detail.isEmpty {
                    Well {
                        ScrollBox(maxHeight: ACTION_TEXT_MAX) { fits, atEnd in
                            self.fits = fits
                            model.readable(p.req, fits || atEnd)
                        } content: {
                            actionText(p.detail, size: small(size - 1.5))
                        }
                    }
                }
                if p.too_large {
                    Text("\(p.not_shown) characters are not shown, so this can't be allowed from here.")
                        .font(.system(size: small(size - 1.5))).foregroundStyle(Ink.need)
                } else if !p.read && !fits {
                    Text("Scroll to the end to allow.").font(.system(size: small(size - 1.5))).foregroundStyle(Ink.dim)
                }
                if form.feedbackOpen {
                    PanelField(hint: "Tell the agent why (optional)", text: $form.feedback, size: size) { deny() }
                }
                if form.rememberOpen && p.can_always && !p.too_large {
                    rememberList
                }
                buttons
            }
            .modifier(Placed(model: model, req: p.req))
        }
        .onAppear {
            // With nothing to read there is nothing to scroll.
            if p.detail.isEmpty { model.readable(p.req, true) }
        }
    }

    private func deny() {
        model.send(["t": "deny", "req": p.req.json, "note": form.feedback])
    }

    /// From the left: the quiet choices, then Deny, then the ones that let the agent go ahead.
    private var buttons: some View {
        HStack(spacing: 8) {
            Spacer(minLength: 0)
            if !form.feedbackOpen {
                Button("Add a note") { form.feedbackOpen = true }.buttonStyle(QuietButtonStyle())
            }
            Button("Deny") { deny() }
                .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.coral, outline: Ink.coral.opacity(0.5)))
            if p.too_large {
                // A card that cannot be allowed offers Deny and a way to answer in the terminal.
                Button("Decide in the terminal") { model.send(["t": "pass_through", "req": p.req.json]) }
                    .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
            } else {
                if p.can_always {
                    if form.rememberOpen {
                        let any = zip(form.ticks, p.suggestions).contains { $0 && $1.kind != "not_sendable" }
                        Button("Back") { form.rememberOpen = false }.buttonStyle(QuietButtonStyle())
                        Button("Allow and remember") {
                            model.send(["t": "allow_always", "req": p.req.json, "ticks": form.ticks])
                        }
                        .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line, radius: 14))
                        .disabled(!any)
                        .opacity(any ? 1 : 0.45)
                    } else {
                        // Opens the list; nothing is answered.
                        Button("Always allow") { form.rememberOpen = true }
                            .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                    }
                }
                Button("Allow once") { model.send(["t": "allow", "req": p.req.json]) }
                    .buttonStyle(PillButtonStyle(fill: Ink.allow, text: Ink.ink))
            }
        }
        .frame(height: 28)
    }

    /// One row per suggestion, with what it permits and where it is saved.
    private var rememberList: some View {
        let size = model.textSize
        return VStack(alignment: .leading, spacing: 5) {
            Text("Always allow remembers what you tick:").font(.system(size: small(size - 1.5))).foregroundStyle(Ink.dim)
            ForEach(Array(p.suggestions.enumerated()), id: \.offset) { i, s in
                Well(vertical: 6) {
                    HStack(alignment: .top, spacing: 8) {
                        if s.kind == "not_sendable" {
                            Text("–").font(.system(size: size)).foregroundStyle(Ink.faint).frame(width: 16)
                        } else if i < form.ticks.count {
                            Toggle("", isOn: $form.ticks[i])
                                .toggleStyle(.checkbox)
                                .labelsHidden()
                                .frame(width: 16)
                                .accessibilityLabel(s.words)
                        }
                        VStack(alignment: .leading, spacing: 1) {
                            Text(s.words).font(.system(size: small(size - 0.5))).foregroundStyle(Ink.text).fixedSize(horizontal: false, vertical: true)
                            if s.kind == "not_sendable" {
                                Text("Can't be sent from this app").font(.system(size: small(size - 2))).foregroundStyle(Ink.faint)
                            } else if let saved = s.saved {
                                Text("Saved for \(saved)").font(.system(size: small(size - 2))).foregroundStyle(Ink.dim)
                                if s.kind == "broad" {
                                    Text("Broad: this reaches well beyond this one action.").font(.system(size: small(size - 2))).foregroundStyle(Ink.need)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

struct QuestionCard: View {
    @ObservedObject var model: AppModel
    let p: PendingView
    @ObservedObject var form: FormState

    var body: some View {
        let size = model.textSize
        VStack(alignment: .leading, spacing: 5) {
            if !p.cut_note.isEmpty {
                // The engine refuses any answer to a request that arrived cut; say so and offer the way out.
                Text(p.heading).font(.system(size: small(size - 1))).foregroundStyle(Ink.need)
                Text(p.cut_note).font(.system(size: small(size - 1.5))).foregroundStyle(Ink.need).fixedSize(horizontal: false, vertical: true)
                Button("Answer in the terminal") { model.send(["t": "pass_through", "req": p.req.json]) }
                    .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
            } else if p.questions.isEmpty {
                Text("The agent asked something this panel cannot show.").font(.system(size: small(size - 1))).foregroundStyle(Ink.dim)
                Button("Answer in the terminal") { model.send(["t": "pass_through", "req": p.req.json]) }
                    .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
            } else {
                question(min(form.step, p.questions.count - 1), size: size)
            }
        }
        .modifier(Placed(model: model, req: p.req))
    }

    @ViewBuilder
    private func question(_ step: Int, size: CGFloat) -> some View {
        let q = p.questions[step]
        let total = p.questions.count
        let picked = step < form.picked.count ? form.picked[step] : []
        let typed = step < form.typed.count ? form.typed[step] : ""
        let hasAnswer = !typed.trimmingCharacters(in: .whitespaces).isEmpty || !picked.isEmpty
        HStack(spacing: 8) {
            Text(q.header.isEmpty ? p.heading : q.header).foregroundStyle(Ink.need)
            if total > 1 {
                Text("\(step + 1) of \(total)").foregroundStyle(Ink.faint)
            }
            if q.multi {
                Text("pick any").foregroundStyle(Ink.faint)
            }
        }
        .font(.system(size: small(size - 1.5)))
        Text(q.text).font(.system(size: size + 0.5)).foregroundStyle(Ink.text).fixedSize(horizontal: false, vertical: true)

        ForEach(Array(q.choices.enumerated()), id: \.offset) { i, choice in
            let chosen = picked.contains(i)
            Button {
                choose(i, step: step, multi: q.multi, chosen: chosen)
            } label: {
                HStack(alignment: .top, spacing: 8) {
                    if q.multi {
                        Image(systemName: chosen ? "checkmark.square.fill" : "square")
                            .font(.system(size: size))
                            .foregroundStyle(chosen ? Ink.mint : Ink.dim)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(choice.label).font(.system(size: size, weight: .semibold)).foregroundStyle(Ink.text)
                        if !choice.description.isEmpty {
                            Text(choice.description).font(.system(size: small(size - 1.5))).foregroundStyle(Ink.dim).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(RoundedRectangle(cornerRadius: 8).fill(chosen ? Ink.mint.opacity(0.16) : Ink.well))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(chosen ? Ink.mint : Ink.line, lineWidth: 1))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(chosen ? .isSelected : [])
        }

        // A free-text answer.
        HStack(spacing: 8) {
            if step < form.typed.count {
                PanelField(hint: "Or type your own answer", text: $form.typed[step], size: size) {
                    if hasAnswer { typedAnswer(step: step, multi: q.multi) }
                }
            }
            Button(step + 1 < total ? "Next" : "Send") { typedAnswer(step: step, multi: q.multi) }
                .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                .frame(minWidth: 60)
                .disabled(!hasAnswer)
                .opacity(hasAnswer ? 1 : 0.45)
        }

        HStack(spacing: 8) {
            if step > 0 {
                Button("Back") { form.step = step - 1 }.buttonStyle(QuietButtonStyle())
            }
            Button("Answer in the terminal instead") { model.send(["t": "pass_through", "req": p.req.json]) }
                .buttonStyle(QuietButtonStyle())
        }
    }

    private func choose(_ i: Int, step: Int, multi: Bool, chosen: Bool) {
        guard step < form.picked.count else { return }
        if multi {
            if chosen {
                form.picked[step].removeAll { $0 == i }
            } else {
                form.picked[step].append(i)
            }
        } else {
            form.picked[step] = [i]
            form.typed[step] = ""
            advance(step)
        }
    }

    private func typedAnswer(step: Int, multi: Bool) {
        guard step < form.typed.count else { return }
        // On a pick-one question, what was typed replaces what was picked.
        if !multi && !form.typed[step].trimmingCharacters(in: .whitespaces).isEmpty {
            form.picked[step] = []
        }
        advance(step)
    }

    private func advance(_ step: Int) {
        if step + 1 < p.questions.count {
            form.step = step + 1
        } else {
            model.send(["t": "answer", "req": p.req.json, "picked": form.picked, "typed": form.typed])
        }
    }
}

struct PlanCard: View {
    @ObservedObject var model: AppModel
    let p: PendingView
    @ObservedObject var form: FormState

    var body: some View {
        let size = model.textSize
        VStack(alignment: .leading, spacing: 5) {
            Text(p.heading).font(.system(size: small(size - 1))).foregroundStyle(Ink.need).fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 5) {
                Well(horizontal: 10, vertical: 8) {
                    ScrollBox(maxHeight: PLAN_TEXT_MAX) {
                        VStack(alignment: .leading, spacing: 3) {
                            ForEach(Array(p.plan.split(separator: "\n", omittingEmptySubsequences: false).enumerated()), id: \.offset) { _, line in
                                planLine(String(line), size: size)
                            }
                        }
                    }
                }
                if !p.cut_note.isEmpty {
                    Text(p.cut_note).font(.system(size: small(size - 1.5))).foregroundStyle(Ink.need).fixedSize(horizontal: false, vertical: true)
                }
                if form.feedbackOpen {
                    HStack(spacing: 8) {
                        PanelField(hint: "What should change?", text: $form.feedback, size: size) { revise() }
                        Button("Send") { revise() }
                            .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                    }
                }
                HStack(spacing: 8) {
                    Spacer(minLength: 0)
                    if !form.feedbackOpen {
                        Button("Keep planning") { form.feedbackOpen = true }
                            .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                    }
                    if p.cut_note.isEmpty {
                        Button("Approve plan") { model.send(["t": "allow", "req": p.req.json]) }
                            .buttonStyle(PillButtonStyle(fill: Ink.allow, text: Ink.ink))
                    } else {
                        Button("Decide in the terminal") { model.send(["t": "pass_through", "req": p.req.json]) }
                            .buttonStyle(PillButtonStyle(fill: Ink.cardHover, text: Ink.text, outline: Ink.line))
                    }
                }
                .frame(height: 28)
            }
            .modifier(Placed(model: model, req: p.req))
        }
        .onAppear { model.readable(p.req, true) }
    }

    @ViewBuilder
    private func planLine(_ line: String, size: CGFloat) -> some View {
        let trimmed = line.drop { $0 == " " || $0 == "\t" }
        if trimmed.isEmpty {
            Color.clear.frame(height: 3)
        } else if trimmed.hasPrefix("#") {
            Text(trimmed.drop { $0 == "#" }.trimmingCharacters(in: .whitespaces))
                .font(.system(size: size, weight: .semibold)).foregroundStyle(Ink.text)
        } else {
            Text(line).font(.system(size: small(size - 0.5))).foregroundStyle(Ink.dim).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func revise() {
        let note = form.feedback.trimmingCharacters(in: .whitespaces).isEmpty ? "Please revise the plan." : form.feedback
        model.send(["t": "deny", "req": p.req.json, "note": note])
    }
}
