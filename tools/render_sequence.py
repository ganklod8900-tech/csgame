"""Render a local Breakwater replay in resumable cuts. Requires FFmpeg and FFprobe."""
from argparse import ArgumentParser
from fractions import Fraction
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import json
import os
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FFMPEG = os.environ.get("BREAKWATER_FFMPEG", "ffmpeg")
PROBE = os.environ.get("BREAKWATER_FFPROBE", "ffprobe")
BINARY = "breakwater.exe" if os.name == "nt" else "breakwater"


def verify(path, frames, rate, size, master):
    lines = subprocess.check_output([PROBE, "-v", "error", "-show_streams",
                                     "-of", "json", path])
    streams = json.loads(lines)["streams"]
    video, audio = streams
    codec = "pcm_f32le" if master else "aac"
    if (video["codec_name"] != "h264" or video["pix_fmt"] != "yuv420p"
            or video["color_space"] != "bt709" or video["color_transfer"] != "bt709"
            or video["color_primaries"] != "bt709" or video["has_b_frames"] != 0
            or int(video["nb_frames"]) != frames or Fraction(video["avg_frame_rate"]) != rate
            or f"{video['width']}x{video['height']}" != size
            or audio["codec_name"] != codec or audio["channels"] != 2
            or int(audio["sample_rate"]) != 48000):
        keys = ("codec_name","avg_frame_rate","has_b_frames","nb_frames","pix_fmt",
                "color_space","color_transfer","color_primaries","channels","sample_rate")
        info = [{k: s[k] for k in keys if k in s} for s in streams]
        raise ValueError(f"Wrong media parameters in {path}: {info}")
    for stream in streams:
        duration = Fraction(stream["time_base"]) * int(stream["duration_ts"])
        if int(stream["start_pts"]) != 0 or duration != Fraction(frames, rate):
            raise ValueError(f"Wrong timestamps or duration in {path}: {duration}")


def fingerprint(digest, name, path):
    digest.update(name.encode("utf8") + b"\0")
    digest.update(path.stat().st_size.to_bytes(8, "little"))
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024*1024), b""):
            digest.update(block)


def publish(source, path):
    # Both paths are under the output directory. Keep prior exports intact.
    try:
        os.link(source, path)
    except FileExistsError:
        raise
    except OSError:
        with path.open("xb") as dest:
            try:
                with source.open("rb") as f:
                    shutil.copyfileobj(f, dest)
                dest.flush()
            except BaseException:
                dest.close()
                path.unlink()
                raise


def movie(args):
    binary = args.exe.resolve(strict=True)
    record = args.replay.resolve(strict=True)
    assets = args.assets.resolve(strict=True)
    output = args.output.absolute()
    rate = args.fps
    if output.suffix.lower() != ".mp4" or os.path.lexists(output):
        raise ValueError("Choose a new .mp4 file")
    if not shutil.which(FFMPEG) or not shutil.which(PROBE):
        raise ValueError("Install FFmpeg and FFprobe")
    if args.sequence.stat().st_size > 262144:
        raise ValueError("Shot list exceeds 256 KiB")
    shots = json.loads(args.sequence.read_bytes())
    if not isinstance(shots, list) or not 1 <= len(shots) <= 1024:
        raise ValueError("Supply 1 to 1024 shots")
    for shot in shots:
        if (not isinstance(shot, dict) or type(shot.get("frames")) is not int
                or not 1 <= shot["frames"] <= 2**32 - 1):
            raise ValueError("Every shot needs a positive integer frame count")
    if sum(c["frames"] for c in shots) >= 2**32:
        raise ValueError("Too many frames")
    # A clean working directory keeps local gameplay preferences out of the render.
    base = hashlib.sha256(f"tide-mov2 {rate} {args.size} {args.preset}".encode())
    fingerprint(base, "client", binary)
    fingerprint(base, "replay", record)
    for path in sorted(assets.rglob("*")):
        if path.is_file() and ".new." not in path.name and path.suffix != ".tmp":
            fingerprint(base, path.relative_to(assets).as_posix(), path)
    work = args.work.absolute() / base.hexdigest()[:32]
    work.mkdir(parents=True, exist_ok=True)
    output.parent.mkdir(parents=True, exist_ok=True)
    playlist = ["ffconcat version 1.0"]
    frames, micros = 0, 0
    for index, shot in enumerate(shots):
        data = json.dumps([shot], sort_keys=True, allow_nan=False).encode()
        stem = hashlib.sha256(data).hexdigest()
        cut = work / (stem + ".mov")
        n = shot["frames"]
        status = f"Shot {index+1}/{len(shots)} · {n} frames"
        if cut.is_symlink():
            raise ValueError(f"Refusing a link in the cache: {cut}")
        if cut.exists():
            verify(cut, n, rate, args.size, True)
            print(status, "· verified cache", flush=True)
        else:
            print(status, "· rendering", flush=True)
            with TemporaryDirectory(dir=work, prefix="take-") as folder:
                source = Path(folder)/"shot.json"
                source.write_bytes(data)
                cmd = [binary, "--replay", record, "--sequence", source, "--size", args.size,
                       "--preset", args.preset, "--fps", str(rate), "--movie", cut]
                if args.trace:
                    cmd.append("--trace-input")
                subprocess.run(cmd, cwd=folder, check=True,
                               env=dict(os.environ, BREAKWATER_ASSETS=str(assets)))
            verify(cut, n, rate, args.size, True)
        frames += n
        end = (frames * 1_000_000 + rate//2) // rate
        playlist.extend([f"file {cut.name}", f"duration {(end-micros)/1e6:.6f}"])
        micros = end
    # Durations come from the cumulative frame index. Copy all original video
    # packets and encode the uncompressed stereo signal exactly once.
    with TemporaryDirectory(dir=work, prefix="mix-") as lists, TemporaryDirectory(
            dir=output.parent, prefix="mux-") as temp:
        # The manifest contains only controlled, relative, alphanumeric names.
        manifest = work / (Path(lists).name + ".ffconcat")
        result = Path(temp)/"complete.mp4"
        with manifest.open("x", encoding="ascii") as fp:
            fp.write("\n".join(playlist) + "\n")
        try:
            subprocess.run([FFMPEG, "-nostdin", "-v", "error", "-n", "-f", "concat", "-safe", "1",
                            "-i", manifest, "-map", "0:v:0", "-map", "0:a:0", "-c:v", "copy",
                            # Same compensated peak limiter as game/client/src/film.rs.
                            "-af", "asetpts=N/SR/TB,volume=-1.5dB,alimiter=limit=0.59:attack=5:release=65:level=false:latency=true",
                            "-c:a", "aac", "-b:a", "192k",
                            "-movie_timescale", "48000", "-movflags", "+faststart", result], check=True)
        finally:
            manifest.unlink()
        verify(result, frames, rate, args.size, False)
        subprocess.run([FFMPEG, "-nostdin", "-v", "error", "-xerror", "-i", result,
                        "-map", "0:v", "-map", "0:a", "-f", "null", "-"], check=True)
        publish(result, output)
    print(f"{output} · {frames} frames · {frames*48000//rate} samples per channel", flush=True)


def main():
    p = ArgumentParser(description=__doc__)
    p.add_argument("replay", type=Path)
    p.add_argument("sequence", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--work", type=Path, default=Path(".run/sequence"))
    local = ROOT/BINARY
    p.add_argument("--exe", type=Path, default=local if local.exists() else ROOT/"target/release"/BINARY)
    p.add_argument("--assets", type=Path, default=ROOT/"assets")
    p.add_argument("--size", default="1280x720")
    p.add_argument("--preset", default="High", choices=("Competitive","Low","Medium","High","Ultra"))
    p.add_argument("--fps", default=24, type=int, choices=(24,25,30,48,50,60))
    p.add_argument("--trace", action="store_true")
    try:
        movie(p.parse_args())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as e:
        sys.exit(f"Sequence export failed: {e}")


if __name__ == "__main__":
    main()
