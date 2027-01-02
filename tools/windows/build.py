"""Build and check Windows x64 packages using the native MSVC Rust toolchain.

Run python tools/windows/build.py from a source checkout on Windows. The
standard run opens game windows. Use --headless for a machine with no GPU.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import struct
import subprocess
import sys
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[2]
DIST = ROOT / "dist"
TARGET = "x86_64-pc-windows-msvc"


def run(*args):
    print(">", subprocess.list2cmdline(args), flush=True)
    subprocess.run(args, cwd=ROOT, check=True)


def verify_pe(data, name):
    if len(data) < 64 or data[:2] != b"MZ":
        raise ValueError(f"Missing DOS header in {name}")
    offset, = struct.unpack_from("<I", data, 60)
    if data[offset:offset+6] != b"PE\0\0\x64\x86":
        raise ValueError(f"Expected x86-64 PE image in {name}")


def verify_bundle(server):
    """Validate the package against the binaries from this build, not a previous ZIP."""
    folder = "Breakwater-win64" + ("-server" if server else "")
    archive = DIST / (folder + ".zip")
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    expected = archive.with_suffix(".zip.sha256").read_text("ascii").strip()
    if expected != f"{checksum}  {archive.name}":
        raise ValueError(f"Bad SHA-256 for {archive}")
    names = {"breakwater-server.exe"}
    if not server:
        names.update(("breakwater.exe", "tide-editor.exe", "asset-compiler.exe", "map-compiler.exe"))
    with ZipFile(archive) as z:
        files = z.namelist()
        if len(set(f.casefold() for f in files)) != len(files):
            raise ValueError(f"Duplicate Windows paths in {archive}")
        if any(not p.startswith(folder + "/") or ".." in p.split("/") or "\\" in p for p in files):
            raise ValueError(f"Unexpected path in {archive}")
        if {p for p in files if p.lower().endswith(".exe")} != {folder + "/" + n for n in names}:
            raise ValueError(f"Wrong executable list in {archive}")
        for name in names:
            data = z.read(f"{folder}/{name}")
            verify_pe(data, name)
            if data != (ROOT / "target/release" / name).read_bytes():
                raise ValueError(f"Stale executable in {archive}: {name}")
        if not server:
            for name in ("caldera", "fjell", "riptide"):
                src = "replays/" + name + ".replay"
                if z.read(f"{folder}/{src}") != (ROOT / src).read_bytes():
                    raise ValueError(f"Stale replay in {archive}: {name}")
    return dict(name=archive.name, sha256=checksum, bytes=archive.stat().st_size, files=len(files))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--headless", action="store_true", help="Skip GPU-window tests on build servers")
    parser.add_argument("--match", action="store_true", help="Also check a four-round relay match with ten clients")
    args = parser.parse_args()
    if os.name != "nt" or platform.machine().lower() not in ("amd64", "x86_64"):
        parser.error("Use a Windows x64 host")
    if not __debug__ or os.environ.get("PYTHONOPTIMIZE"):
        parser.error("The release tests need Python assertions enabled")
    os.environ["PYTHONUTF8"] = "1"
    os.environ["CARGO_TARGET_DIR"] = str(ROOT / "target")
    for key in ("BREAKWATER_ASSETS", "TIDE_SHADER_DIR"):
        os.environ.pop(key, None)
    if os.environ.get("CARGO_BUILD_TARGET"):
        parser.error("Unset CARGO_BUILD_TARGET to build in the native target/release directory")
    compiler = subprocess.check_output(["rustc", "-vV"], cwd=ROOT, text=True)
    if f"host: {TARGET}" not in compiler.splitlines():
        parser.error(f"Use the native {TARGET} toolchain")
    version, = re.findall(r'^version\s*=\s*"([^"]+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)
    print("Breakwater", version, compiler.strip(), sep="\n", flush=True)
    DIST.mkdir(exist_ok=True)
    manifest = DIST / "Breakwater-win64.build.json"
    manifest.unlink(missing_ok=True)
    run("cargo", "fmt", "--all", "--check")
    run("cargo", "check", "--workspace", "--locked")
    run("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings")
    run("cargo", "test", "--workspace", "--locked")
    run("cargo", "build", "--release", "--workspace", "--locked")
    run(str(ROOT / "target/release/asset-compiler.exe"), "--check")
    run(sys.executable, "tools/package.py", "win64", "--server")
    run(sys.executable, "tools/package.py", "win64", "--showcase")
    packages = [verify_bundle(False), verify_bundle(True)]
    run(sys.executable, "tests/windows_server.py")
    run(sys.executable, "tests/distribution.py", *(["--headless"] if args.headless else []))
    if args.match:
        run(sys.executable, "benchmarks/match.py", "--map", "fjell", "--hz", "128",
            "--half", "2", "--out", ".run/win64-match.json")
    record = dict(version=version, toolchain=compiler.splitlines()[0], target=TARGET,
                  graphics_tested=not args.headless, match_tested=args.match, packages=packages)
    temporary = manifest.with_suffix(".tmp")
    temporary.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    os.replace(temporary, manifest)
    print(manifest.read_text(encoding="utf-8"), flush=True)


if __name__ == "__main__":
    main()
