// Repeats the sound for agents at work for as long as the engine asks (Settings ST4.7). A sound
// that has begun always plays to its end: when the asking stops, it is only not begun again.

import AppKit

final class Looper: NSObject, NSSoundDelegate {
    private var sound: NSSound?
    private var path = ""
    private var wanted: PlaySound?
    /// A file that would not play, so that it is not tried again at every snapshot.
    private var dud = ""

    func follow(_ loop: PlaySound?) {
        wanted = loop
        if loop?.path != dud { dud = "" }
        guard let sound else {
            begin()
            return
        }
        let goesOn = loop?.path == path
        if sound.loops != goesOn { debug(goesOn ? "loop goes on" : "loop plays to its end") }
        sound.loops = goesOn
        if goesOn, let loop { sound.volume = Float(loop.volume) }
    }

    private func begin() {
        guard let wanted, wanted.path != dud else { return }
        guard let next = NSSound(contentsOfFile: wanted.path, byReference: true) else {
            dud = wanted.path
            return
        }
        next.volume = Float(wanted.volume)
        next.loops = true
        next.delegate = self
        if next.play() {
            debug("loop begins")
            (sound, path) = (next, wanted.path)
        } else {
            dud = wanted.path
        }
    }

    /// The last pass is over. Another sound may have been chosen meanwhile, or work begun again.
    func sound(_ sound: NSSound, didFinishPlaying finished: Bool) {
        guard sound === self.sound else { return }
        debug("loop ended")
        self.sound = nil
        // After a trouble with the sound output, not at once: it may fail again straight away.
        DispatchQueue.main.asyncAfter(deadline: .now() + (finished ? 0 : 1)) { [weak self] in
            if self?.sound == nil { self?.begin() }
        }
    }
}
