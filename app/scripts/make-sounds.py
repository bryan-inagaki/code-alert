#!/usr/bin/env python3
"""The recipe for Code Alert's own sounds: felt hammers on wooden bars, all computed here.

    python3 scripts/make-sounds.py FOLDER

The files in assets/sounds are the ones that were listened to and chosen. A new run sounds the same
but is not identical byte for byte, because the touch of the hammer is random noise.

Settling down means done, going up means you are needed, unresolved and rough means it broke,
a wave that swells into an open chord means it is tidying up, and three light steps up to a note
left ringing means the app has started.
"""
import math
import random
import struct
import sys
import wave

RATE = 44100
LEAD = .08
TAIL = .3
NAMES = "C Db D Eb E F Gb G Ab A Bb B".split()

# How a bar rings: (pitch relative to the note, loudness, how fast it dies away)
BAR = [(1, 1, 7.5), (3.95, .10, 26), (9.1, .03, 60)]
SHORT = [(1, 1, 16), (3.95, .12, 40), (9.1, .03, 80)]
CHORD = [(1, 1, 6.5), (2, .10, 11), (3.95, .09, 24)]
CHORD_RING = [(1, 1, 3.4), (2, .10, 7), (3.95, .07, 18)]
TENSE = [(1, 1, 6.5), (2, .14, 11), (3.95, .10, 24)]
TENSE_RING = [(1, 1, 4.2), (2, .18, 8), (3.95, .09, 20)]
ROLL = [(1, 1, 9), (3.95, .08, 30)]
HELD = [(1, 1, 1.5), (2, .07, 4), (3.95, .04, 12)]
# Out of tune with itself: a piece of wood that splinters.
SPLINTER = [(1, 1, 48), (1.83, .7, 60), (3.17, .5, 85), (5.43, .3, 120)]


def hz(note):
    return 440 * 2 ** ((NAMES.index(note[:-1]) + 12 * (int(note[-1]) + 1) - 69) / 12)


def silence(seconds):
    return [0.0] * int(seconds * RATE)


def hit(buf, at, freq, modes, amp=1.0, touch=.2, touch_hz=500, soft=.007):
    """One struck bar: its ringing, plus the muffled touch of the hammer."""
    start = int(at * RATE)
    for i in range(int(max(6.5 / d for _, _, d in modes) * RATE)):
        if start + i >= len(buf):
            break
        t = i / RATE
        rise = .5 - .5 * math.cos(math.pi * min(1, t / soft))
        buf[start + i] += amp * rise * sum(g * math.exp(-t * d) * math.sin(2 * math.pi * freq * m * t) for m, g, d in modes)
    a = b = 0.0
    k = 1 - math.exp(-2 * math.pi * touch_hz / RATE)
    for i in range(int(.03 * RATE)):
        if start + i >= len(buf):
            break
        a += k * (random.uniform(-1, 1) - a)
        b += k * (a - b)
        buf[start + i] += amp * touch * 4 * b * math.exp(-i / RATE * 170) * min(1, i / RATE / .001)


def chord(buf, at, notes, modes, amp, roll, loudness, touch, touch_hz=600, soft=.008):
    """Several bars together; `loudness` is for the lowest, the middle and the highest notes."""
    low, middle, top = loudness
    notes = notes.split()
    for i, n in enumerate(notes):
        loud = low if i == 0 else top if i == len(notes) - 1 else middle
        hit(buf, at + i * roll, hz(n), modes, loud * amp, touch, touch_hz, soft)


def crack(buf, at, amp):
    for later, g in ((0, 1), (.011, .55), (.019, .75), (.034, .3)):
        hit(buf, at + later, random.uniform(760, 1180), SPLINTER, amp * g * .5, 1.5 * g, 5200, .0006)


def grit(buf, drive):
    top = max(map(abs, buf))
    return [math.tanh(drive * x / top) / math.tanh(drive) for x in buf]


def save(path, buf, peak, felt=5200):
    out, y, k = [], 0.0, 1 - math.exp(-2 * math.pi * felt / RATE)
    for x in buf:
        y += k * (x - y)
        out.append(y)
    for ms, g in ((13, .10), (29, .06)):  # the walls of a small box
        d = int(ms * RATE / 1000)
        for i in range(len(out) - 1, d - 1, -1):
            out[i] += g * out[i - d]
    fade = int(.04 * RATE)
    for i in range(fade):
        out[-1 - i] *= i / fade
    scale = peak / max(map(abs, out))
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        # A moment of nothing first: a speaker that was asleep garbles the first instant it plays,
        # and every sound here starts with the hammer.
        w.writeframes(b"\0\0" * int(LEAD * RATE))
        w.writeframes(b"".join(struct.pack("<h", int(x * scale * 32767)) for x in out))
        # And nothing after: the player can drop the last instant, which must not be part of the note.
        w.writeframes(b"\0\0" * int(TAIL * RATE))


def main(folder):
    random.seed(7)

    # Done: a light touch, then a soft note just below it.
    b = silence(.62)
    hit(b, 0, hz("G4"), SHORT, .55, .3, 700, .004)
    hit(b, .10, hz("F4"), BAR)
    save(f"{folder}/done.wav", b, .5)

    # Big finish: the chords 4, 5 and 1, left to ring.
    b = silence(2.42)
    chord(b, 0, "Bb2 F3 D4 F4", CHORD, .72, .010, (.85, .5, .7), .14)
    chord(b, .24, "C3 G3 E4 G4", CHORD, .72, .010, (.85, .5, .7), .14)
    chord(b, .52, "F2 F3 C4 F4 A4", CHORD_RING, 1, .018, (.85, .5, .7), .14)
    save(f"{folder}/big-finish.wav", b, .6)

    # Knock knock: up, and it stays up there waiting. Twice.
    b = silence(1.15)
    for at, a in ((0, .8), (.42, 1)):
        hit(b, at, hz("F4"), SHORT, .65 * a, .35, 900, .003)
        hit(b, at + .11, hz("C5"), BAR, a, .25, 900, .004)
    save(f"{folder}/knock-knock.wav", b, .62)

    # Alarm chord: two diminished chords, the second a half step lower with a note that clashes.
    b = silence(1.45)
    chord(b, 0, "C3 Gb3 A3 Eb4", TENSE, .85, .003, (.85, .6, .6), .5, 700, .005)
    chord(b, .21, "B1 B2 F3 Ab3 D4 Eb4", TENSE_RING, 1, .003, (.85, .6, .6), .6, 700, .005)
    crack(b, .21, .45)
    save(f"{folder}/alarm-chord.wav", grit(b, 3.2), .64, 7000)

    # Wave: a mallet roll on the notes of D sus2 that grows for 1.5 s, while the chord swells in
    # under it without being struck; then the roll thins out and leaves the chord ringing.
    random.seed(11)
    notes = "D3 A3 D4 E4 A4".split()
    order = [notes[2], notes[1], notes[3], notes[0], notes[4]]
    rise, fall = 1.5, .6
    b = silence(rise + fall + 2.4)
    t = 0.0
    while t < rise + fall:
        level = (t / rise) ** 1.1 if t < rise else (1 - (t - rise) / fall) ** 1.6
        for k, n in enumerate(order):
            need = k / len(order) * .85
            if t < rise and level < need:
                continue
            g = min(1, (level - need) / .2) if t < rise else 1
            hit(b, t + random.uniform(0, .01), hz(n), ROLL, g * (.15 + .75 * level) * .55 * (1 if t < rise else .8), .05, 400, .012)
        t += .08 * (1 - .25 * min(1, level))
    for i, n in enumerate(notes):
        hit(b, rise - .35 + i * .03, hz(n), HELD, .62 if i == 0 else .44, 0, 400, .45)
    save(f"{folder}/wave.wav", b, .46, 3600)

    # Hello: three light steps up an open chord, the last one left to ring. Quieter than the rest:
    # it answers something the person just did.
    random.seed(23)
    b = silence(1.25)
    hit(b, 0, hz("F3"), SHORT, .50, .22, 600, .005)
    hit(b, .09, hz("C4"), SHORT, .58, .22, 700, .005)
    hit(b, .18, hz("A4"), BAR, .80, .20, 800, .005)
    hit(b, .18, hz("F4"), BAR, .30, 0, 600, .012)
    save(f"{folder}/hello.wav", b, .44)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
