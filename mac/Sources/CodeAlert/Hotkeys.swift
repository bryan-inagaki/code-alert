// System-wide keyboard shortcuts. These are Carbon hot keys: old, but the one way to take a key
// combination from any app without asking for a permission.

import Carbon.HIToolbox

final class Hotkeys {
    /// Called with the name of the shortcut that was pressed.
    var onPress: (String) -> Void = { _ in }

    private struct Key {
        let name: String
        let code: Int
    }

    private let keys: [UInt32: Key] = [
        1: Key(name: "toggle", code: kVK_Space),
        2: Key(name: "allow", code: kVK_ANSI_Y),
        3: Key(name: "deny", code: kVK_ANSI_N),
        4: Key(name: "jump", code: kVK_ANSI_J),
    ]
    private var claimed: [UInt32: EventHotKeyRef] = [:]
    private let signature: OSType = 0x4364_416C  // "CdAl"

    init() {
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, event, user in
                var id = EventHotKeyID()
                let status = GetEventParameter(
                    event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil,
                    MemoryLayout<EventHotKeyID>.size, nil, &id)
                if status == noErr, let user {
                    Unmanaged<Hotkeys>.fromOpaque(user).takeUnretainedValue().pressed(id)
                }
                return noErr
            }, 1, &spec, Unmanaged.passUnretained(self).toOpaque(), nil)
    }

    private func pressed(_ id: EventHotKeyID) {
        guard id.signature == signature, let key = keys[id.id] else { return }
        onPress(key.name)
    }

    /// Claims or releases the open/close and jump shortcuts (`base`) and the allow and deny ones (`answer`).
    /// Allow and deny are only claimed while a request is waiting, so they stay free for other apps the rest of the time.
    func claim(base: Bool, answer: Bool) {
        for (id, wanted) in [(UInt32(1), base), (4, base), (2, answer), (3, answer)] {
            if wanted, claimed[id] == nil, let key = keys[id] {
                var ref: EventHotKeyRef?
                let status = RegisterEventHotKey(
                    UInt32(key.code), UInt32(controlKey | optionKey), EventHotKeyID(signature: signature, id: id),
                    GetApplicationEventTarget(), 0, &ref)
                if status == noErr, let ref {
                    claimed[id] = ref
                }
            } else if !wanted, let ref = claimed[id] {
                UnregisterEventHotKey(ref)
                claimed[id] = nil
            }
        }
    }
}
