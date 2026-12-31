"""Create Breakwater's two short, non-spatial radio notifications at 48 kHz."""
from math import exp, sin, tau
from pathlib import Path
from random import Random
from struct import pack
import wave

ROOT = Path(__file__).resolve().parents[2] / "assets/sounds"
RATE = 48000


def make(name, starts, duration, base, sweep):
    rng = Random(7139)
    pcm = []
    for i in range(round(RATE * duration)):
        sample = 0.
        for at in starts:
            x = i / RATE - at
            if x < 0:
                continue
            # A filtered radio squelch followed by a very short frequency sweep.
            phase = tau * (base * x + sweep * .032 * (1. - exp(-x / .032)))
            attack = 1. - exp(-x / .0016)
            release = exp(-x / .037)
            grit = rng.uniform(-1., 1.) * exp(-x / .009)
            sample += attack * (.19 * grit + release * (.50 * sin(phase) + .13 * sin(2.13 * phase)))
        sample *= min(1., (duration - i / RATE) * 140.)
        pcm.append(round(32767 * sample))
    pcm[-1] = 0
    assert 12000 < max(map(abs, pcm)) < 26000
    with wave.open(str(ROOT / (name + ".wav")), "wb") as out:
        out.setparams((1, 2, RATE, 0, "NONE", "NONE"))
        out.writeframes(pack(f"<{len(pcm)}h", *pcm))


if __name__ == "__main__":
    ROOT.mkdir(parents=True, exist_ok=True)
    make("call_rally", [0.], .196, 1120., -480.)
    make("call_danger", [0., .091], .282, 820., 790.)
