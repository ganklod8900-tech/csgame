"""Synthesize the Fjell 12 sound set. Run with the same NumPy/SciPy environment as synth.py."""
from pathlib import Path
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, sosfilt

ROOT = Path(__file__).resolve().parents[2] / "assets/sounds"
RATE = 48000
rng = np.random.default_rng(120745)
TAU = np.pi * 2


def save(name, x, reference, gain):
    sr, old = wavfile.read(ROOT / (reference + ".wav"))
    assert sr == RATE
    target = gain * np.linalg.norm(old.astype("d") / 32768)
    x = x - x.mean()
    # Match loudness of the existing surface effects before applying distance attenuation.
    x = np.tanh(x / np.std(x) * .33)
    x *= min(.91 / abs(x).max(), target / np.linalg.norm(x))
    assert abs(x).max() < .93
    print(name, len(x), "peak", round(abs(x).max(), 3), "rms", round(np.std(x), 3))
    wavfile.write(ROOT / (name + ".wav"), RATE, np.rint(x * 32767).astype("<i2"))


def wind():
    seconds = 16
    n = seconds * RATE
    u = np.arange(n) / n
    hz = np.fft.rfftfreq(n, d=1 / RATE)

    # All stochastic layers are circular. The join preserves both timbre and level.
    def layer(center, width):
        w = (rng.normal(size=len(hz)) + 1j * rng.normal(size=len(hz)))
        w *= np.exp(-.5 * np.square((hz - center) / width)) * np.minimum(hz / 88, 1)
        y = np.fft.irfft(w, n)
        return y / y.std()

    gust = (.5 + .17 * np.cos(TAU * (2 * u - .2)) +
            .15 * np.cos(TAU * (3 * u + .4)) + .12 * np.cos(TAU * (5 * u - .1)))
    air = .63 * layer(156, 82) + .27 * layer(495, 205) + .09 * layer(1720, 880)
    snow = .11 * layer(4150, 903) * (gust ** 3)
    cable = .11 * layer(325, 13) + .047 * layer(652, 9)
    motor = .16 * layer(98, 4.4) * (.85 + .15 * np.cos(TAU * 66 * u))
    x = air * (.39 + gust) + snow + motor + gust * cable
    # Start at a zero crossing. No dipping to silence during traversal of a loop.
    x = np.roll(x, -np.flatnonzero(np.diff(np.signbit(x)))[0])
    save("summit", x, "coast", .87)


def snow(index):
    t = np.arange(int(.49 * RATE)) / RATE

    def noise(lo, hi):
        y = sosfilt(butter(3, [lo, hi], fs=RATE, btype="bandpass", output="sos"),
                    rng.normal(size=len(t)))
        return y / y.std()

    def pulse(at, rise, decay):
        u = np.maximum(t - at, 0)
        return (1 - np.exp(-u / rise)) * np.exp(-u / decay)

    def grains(at, width, count):
        # Discontinuous compression of ice grains near heel contact and toe release.
        hits = np.zeros_like(t)
        pos = (RATE * (at + width * rng.beta(1.6, 2.3, count))).astype(int)
        np.add.at(hits, pos, rng.uniform(-1, 1, count))
        y = sosfilt(butter(2, [1040, 5900], fs=RATE, btype="bandpass", output="sos"), hits)
        return y / y.std()

    shift = rng.uniform(.067, .087)
    low = noise(49, 137) * pulse(.003, .004, .057)
    crush = noise(378, 1930) * (pulse(.008, .007, .044) + .7 * pulse(shift, .012, .052))
    scuff = noise(1820, 6200) * pulse(shift + .012, .023, .045)
    crisp = grains(.013, .066, 112) + .83 * grains(shift, .095, 162)
    if index is None:
        shot = noise(170, 711) * pulse(0, .001, .032)
        shot += .45 * noise(1320, 8600) * pulse(0, .0003, .012)
        save("impact_snow", shot + .027 * crisp, "impact_stone", .84)
    else:
        save(f"step_snow{index}", low + .69 * crush + .38 * scuff + .052 * crisp,
             f"step_stone{index}", .99)


if __name__ == "__main__":
    wind()
    for i in (0, 1, 2, None):
        snow(i)
