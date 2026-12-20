"""Check real GPU readback, camera timestamps, PCM, FFmpeg and failure cleanup."""
from array import array
from pathlib import Path
from tempfile import TemporaryDirectory
import argparse
import json
import math
import os
import re
import subprocess as sp
import sys

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("record", type=Path, help="full Caldera demo")
parser.add_argument("--exe", type=Path, default=root/"target/release/breakwater")
args = parser.parse_args()
binary = args.exe.resolve()
record = args.record.resolve()
assert binary.exists() and record.exists()
encoder = os.environ.get("BREAKWATER_FFMPEG", "ffmpeg")
trace = re.compile(r"recorded view mode=(\w+) t=([\d.]+) slot=(\d+) first=(true|false) "
                   r"x=([-\de.]+) y=([-\de.]+) z=([-\de.]+) yaw=([-\de.]+) pitch=([-\de.]+) fov=([\d.]+)")

def invoke(*cmd, failure=None, override=None):
    env = dict(os.environ, BREAKWATER_ASSETS=str(root/"assets"))
    if override:
        env["BREAKWATER_FFMPEG"] = str(override)
    result = sp.run(list(map(str, [binary, *cmd])), stdout=sp.PIPE, stderr=sp.STDOUT,
                    text=True, errors="replace", cwd=dest, env=env, timeout=200)
    if failure is None:
        assert not result.returncode and "movie ready" in result.stdout, result.stdout[-1500:]
    else:
        assert result.returncode and failure in result.stdout, result.stdout[-1500:]
    assert not list(dest.rglob(".tide-film-*")), "stale private folder"
    return result.stdout

def inspect(movie, size, fps, frames, audio=True):
    data = json.loads(sp.check_output(["ffprobe", "-v", "error", "-show_streams",
                                       "-print_format", "json", movie]))
    video, sound = data["streams"]
    assert (video["width"], video["height"]) == size
    assert (video["codec_name"], video["pix_fmt"]) == ("h264", "yuv420p")
    assert video["color_range"] == "tv"
    assert all(video[k]=="bt709" for k in ("color_space","color_transfer","color_primaries"))
    assert video["r_frame_rate"] == f"{fps}/1" and int(video["nb_frames"]) == frames
    assert (sound["codec_name"], sound["channels"], sound["sample_rate"]) == ("aac", 2, "48000")
    for stream in (video, sound):
        assert abs(float(stream["start_time"])) < .0001
        assert abs(float(stream["duration"]) - frames / fps) <= .0011, stream
    if audio:
        pcm = array("f", sp.check_output([encoder, "-v", "error", "-i", movie,
                                          "-map", "0:a:0", "-f", "f32le", "pipe:1"]))
        if sys.byteorder != "little":
            pcm.byteswap()
        expected = 48000 * frames // fps * 2
        # The final AAC packet can decode a few extra samples of padding.
        assert expected <= len(pcm) < expected + 2048
        assert all(math.isfinite(s) for s in pcm)
        peak = max(map(abs, pcm))
        assert .001 < peak < 1.05, peak
        assert any(abs(l-r) > .0001 for l, r in zip(pcm[::2], pcm[1::2]))
        print(f"Decoded stereo · {len(pcm)//2} samples/channel · peak {peak:.4f}")
    hashes = sp.check_output([encoder, "-v", "error", "-i", movie,
                              "-map", "0:v:0", "-f", "framemd5", "pipe:1"], text=True)
    values = [row.split(",")[-1] for row in hashes.splitlines() if not row.startswith("#")]
    assert len(set(values)) == len(values) == frames, "missing or duplicated picture"

with TemporaryDirectory(prefix="tide-movie-") as folder:
    dest = Path(folder)
    output = dest / "recordings" / "слот 02.mp4"
    base = ["--replay", record, "--preset", "Low", "--frames", "24",
            "--seek", "4", "--fps", "24", "--size", "854x480", "--trace-input"]
    movie = [*base, "--movie", output]
    for incorrect, message in [
        (["--size", "855x480"], "even"), (["--frames", "0"], "positive"),
        (["--fps", "23"], "--fps"), (["--pov", "0"], "--pov"), (["--pov", "11"], "--pov"),
        (["--seek", "NaN"], "--seek"), (["--capture", "still.png"], "screenshots"),
        (["--pose", "1,2,3,4,5,50"], "--camera free"),
        (["--to-pose", "1,2,3,4,5,50"], "--pose"),
        (["--camera", "free", "--pose", "1,NaN,3,4,5,50"], "volume"),
        (["--events"], "menus"), (["--movie", "demo.mov"], ".mp4"),
    ]:
        log = invoke(*movie, *incorrect, failure=message)
        assert "GPU selected" not in log
    invoke("--movie", output, "--frames", "1", failure="--replay")
    invoke(*base, failure="--movie")
    invoke(*movie, "--seek", "10000", failure="exceeds replay")
    invoke(*movie, failure="Install FFmpeg", override=dest / "missing-ffmpeg")
    if os.name == "posix" and Path("/bin/false").is_file():
        invoke(*movie, failure="FFmpeg", override="/bin/false")
    assert not output.exists()
    log = invoke(*movie, "--camera", "follow", "--pov", "2")
    rows = trace.findall(log)
    assert len(rows) == 24 and "samples=48000" in log, log[-1000:]
    for i, (mode, t, slot, *_) in enumerate(rows):
        assert (mode, slot) == ("Follow", "1")
        assert abs(float(t) - (4+i/24)) < .000002
    inspect(output, (854, 480), 24, 24)
    original = output.read_bytes()
    invoke(*movie, failure="already exists")
    assert output.read_bytes() == original
    rail = dest / "rail.mp4"
    log = invoke(*base, "--movie", rail, "--frames", 5, "--fps", 25, "--clean",
                 "--camera", "free", "--pose", "-10,12,0,176,-22,60", "--to-pose", "0,8,2,-176,-14,44")
    rows = trace.findall(log)
    assert len(rows) == 5 and "samples=9600" in log
    for i, row in enumerate(rows):
        assert row[0] == "Free" and row[3] == "false"
        x, y, z, yaw, pitch, fov = map(float, row[4:])
        s = i/4
        t = s*s*(3-2*s)
        assert abs(x-(-10+10*t)) < .0001 and abs(y-(12-4*t)) < .0001
        assert abs(z-2*t) < .0001 and abs(fov-(60-16*t)) < .0001
        assert abs(math.degrees(yaw)) > 175.9 and abs(math.degrees(pitch)-(-22+8*t)) < .0001
    inspect(rail, (854, 480), 25, 5, audio=False)
    cuts = dest / "cuts.json"
    montage = dest / "montage.mp4"
    plan = [{"seek":10.25, "frames":3, "camera":"map"},
            {"seek":4, "frames":4, "pov":8},
            {"seek":2, "frames":2, "camera":"free", "pose":[-52,6,14,57,-18,50], "clean":True}]
    cuts.write_text(json.dumps(plan))
    cmd = ["--replay",record,"--sequence",cuts,"--movie",montage,
           "--size","854x480","--fps",30,"--trace-input","--preset","Low"]
    invoke(*cmd,"--frames","18",failure="shot list")
    invoke(*cmd,"--pov",1,failure="shot list")
    log = invoke(*cmd)
    rows = trace.findall(log)
    assert [row[0] for row in rows] == ["Map"]*3+["Player"]*4+["Free"]*2
    assert [row[2] for row in rows] == ["0"]*3+["7"]*4+["0"]*2
    assert [float(rows[i][1]) for i in (0,3,7)] == [10.25,4.,2.]
    assert "samples=14400" in log
    inspect(montage, (854,480),30,9, audio=False)
    assert not (dest/"user/preferences.json").exists()
print("PASS · clocks, chase, rail, shot list, 38 unique frames, BT.709, stereo sync, cleanup and overwrite protection")
