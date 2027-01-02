"""Include licenses shipped in the resolved crate sources of this build."""
from pathlib import Path
import json
import subprocess


def collect(target, executables):
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--filter-platform", target,
        "--format-version", "1",
    ]))
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    pending = [p["id"] for p in packages.values()
               if p["source"] is None and p["name"] in executables]
    if not pending:
        raise ValueError("Cargo executables not found")
    selected = set()
    while pending:
        key = pending.pop()
        if key in selected:
            continue
        selected.add(key)
        for dep in nodes[key]["deps"]:
            if any(k["kind"] != "dev" for k in dep["dep_kinds"]):
                pending.append(dep["pkg"])
    rows = []
    texts = {}
    for key in sorted(selected):
        p = packages[key]
        if p["source"] is None:
            continue
        desc = f'{p["name"]} {p["version"]}'
        loc = Path(p["manifest_path"]).parent
        rows.append(f'{desc}  |  {p["license"] or p["license_file"]}  |  '
                    f'https://crates.io/crates/{p["name"]}/{p["version"]}')
        docs = [x for x in loc.iterdir()
                if x.name.lower().startswith(("licen", "copying", "copyright", "notice", "unlicense"))]
        if p["name"] == "epaint_default_fonts":
            docs += list((loc/"fonts").glob("*.txt"))
        if p.get("license_file"):
            docs.append(loc/p["license_file"])
        if not docs and "Apache-2.0" in (p["license"] or ""):
            docs.append(Path("assets/fonts/OpenSans-Apache-2.0.txt"))
        for src in sorted(set(docs)):
            for path in ([src] if src.is_file() else sorted(src.rglob("*"))):
                if not path.is_file() or path.suffix in (".png", ".jpg", ".gz"):
                    continue
                content = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
                if content:
                    texts.setdefault(content, set()).add(desc)
    out = ["Breakwater / Tide  -  Cargo dependencies and license notices",
           f"Target: {target}. Includes build dependencies.", "", *rows,
           "", "CC0 1.0  https://creativecommons.org/publicdomain/zero/1.0/legalcode"]
    for text, names in texts.items():
        out.extend(["", "="*70, ", ".join(sorted(names)), "", text])
    return "\n".join(out)+"\n"
