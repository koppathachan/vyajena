"""Makes the Bouncy Balls theme's two sounds: original work, no samples.

A ball bouncing: each bounce is a soft tone whose pitch springs up and settles,
and each is shorter, quieter and sooner than the one before.

usage: bouncy.py OUTPUT_DIR
"""

import array
import math
import sys
import wave
from pathlib import Path

RATE = 22050


def bounce(out, start, length, low, high, level):
    phase = 0.0
    for i in range(int(length * RATE)):
        t = i / RATE
        spring = math.exp(-t * 26) * math.cos(t * 2 * math.pi * 17)
        hz = low + (high - low) * (1 - math.exp(-t * 30)) + 45 * spring
        phase += 2 * math.pi * hz / RATE
        tone = math.sin(phase) + 0.22 * math.sin(2 * phase)
        envelope = min(1, t / 0.004) * math.exp(-t * 4.6 / length)
        out[int(start * RATE) + i] += level * envelope * tone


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
    send = [0.0] * int(0.24 * RATE)
    bounce(send, 0, 0.24, 170, 300, 1)
    save(Path(output) / "bouncy_send.wav", send, -33)

    receive = [0.0] * int(0.78 * RATE)
    bounce(receive, 0, 0.34, 240, 430, 1)
    bounce(receive, 0.27, 0.28, 280, 500, 0.7)
    bounce(receive, 0.48, 0.24, 320, 570, 0.45)
    save(Path(output) / "bouncy_recv.wav", receive, -4.8)


if __name__ == "__main__":
    main(*sys.argv[1:])
