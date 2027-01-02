"""Makes the Bouncy Balls theme's two sounds: original work, no samples.

A bubble's "bloop" is a short tone that slides up while it dies away. Sending
is two bloops; receiving is a ball bouncing to rest, each bounce a bloop that
comes sooner, higher and quieter than the one before.

usage: bouncy.py app/assets/themes/bouncy
"""

import array
import math
import sys
import wave
from pathlib import Path

RATE = 22050


def bloop(out, start, low, high, level, decay=0.045):
    phase = 0.0
    begin = int(start * RATE)
    for i in range(min(int(decay * 6 * RATE), len(out) - begin)):
        t = i / RATE
        hz = low + (high - low) * (1 - math.exp(-t / 0.035))
        phase += 2 * math.pi * hz / RATE
        attack = min(1, t / 0.003)
        thump = 0.5 * math.sin(2 * math.pi * 170 * t) * math.exp(-t / 0.02)
        out[begin + i] += level * attack * (math.sin(phase) * math.exp(-t / decay) + thump)


def save(path, samples, peak_db):
    peak = max(abs(s) for s in samples)
    fade = int(0.01 * RATE)
    for i in range(fade):
        samples[-1 - i] *= i / fade
    gain = 32767 * 10 ** (peak_db / 20) / peak
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(array.array("h", [round(s * gain) for s in samples]).tobytes())


def main(output):
    send = [0.0] * int(0.3 * RATE)
    bloop(send, 0, 380, 820, 1)
    bloop(send, 0.11, 560, 1150, 0.6, decay=0.035)
    save(Path(output) / "send.wav", send, -26)

    receive = [0.0] * int(0.95 * RATE)
    at, gap, pitch, level = 0.0, 0.25, 1.0, 1.0
    for _ in range(6):
        bloop(receive, at, 360 * pitch, 800 * pitch, level)
        at, gap, pitch, level = at + gap, gap * 0.68, pitch * 1.09, level * 0.72
    save(Path(output) / "receive.wav", receive, -4.8)


if __name__ == "__main__":
    main(*sys.argv[1:])
