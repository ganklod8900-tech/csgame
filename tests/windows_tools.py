"""Exercise offline player tools in Chromium with actual release files.

    python tests/windows_tools.py [--bundle path/to/Breakwater-win64]
Expected test dependency: Playwright for Python with Chromium installed.
"""
import argparse
import csv
import json
from pathlib import Path
import shutil
from xml.etree import ElementTree
from zipfile import ZipFile

from playwright.sync_api import sync_playwright, expect

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--bundle", type=Path, help="unpacked Windows game root")
parser.add_argument("--browser", default=shutil.which("chromium"))
parser.add_argument("--reader-report", type=Path, help="also check a --receive-worker server or match report")
args = parser.parse_args()
tools = args.bundle.resolve() if args.bundle else root / "tools/windows"
replays = (args.bundle.resolve() if args.bundle else root) / "replays"
out = root / ".run/player-tools"
out.mkdir(parents=True, exist_ok=True)


def download(page, selector, name):
    path = out / name
    with page.expect_download() as file:
        page.locator(selector).click()
    file.value.save_as(path)
    assert path.stat().st_size
    return path


def widths(page, name):
    for width, height in [(1440, 960), (1280, 720), (800, 600), (390, 840)]:
        page.set_viewport_size({"width": width, "height": height})
        page.evaluate("document.fonts.ready")
        page.evaluate("window.scrollTo(0,0)")
        page.screenshot(path=out/f"{name}-{width}.png", full_page=True)
        actual = page.evaluate("document.documentElement.scrollWidth")
        assert actual <= width, (name, width, actual)
    page.set_viewport_size({"width": 1440, "height": 960})


def run(browser):
    page = browser.new_page(accept_downloads=True, viewport={"width": 1440, "height": 960})
    errors, remote = [], []
    page.on("pageerror", lambda err: errors.append(str(err)))
    page.on("request", lambda req: remote.append(req.url) if req.url.startswith(("http:", "https:")) else None)
    page.on("dialog", lambda dialog: dialog.accept())
    page.set_default_timeout(20000)
    def display(path):
        page.goto("about:blank")
        page.set_content(path.read_text(encoding="utf-8"))

    display(tools / "TickLab.html")
    expect(page.locator("#context")).to_contain_text("Архивный")
    expect(page.locator("#rounds button")).to_have_count(4)
    expect(page.locator("#roundDetail")).to_contain_text("раунд 4")
    expect(page.locator("#breakdown")).to_contain_text("26,094")
    widths(page, "ticks")
    page.locator("#rounds button").first.click()
    expect(page.locator("#roundDetail")).to_contain_text("раунд 1")
    page.locator("#jump").click()
    expect(page.locator("#roundDetail")).to_contain_text("раунд 4")
    measured = root / "benchmarks/results/cadence-win64-2026-12-21"
    reference = measured / "64-1-reference.json"
    recorded = json.loads(reference.read_bytes())["server"]
    page.locator("#input").set_input_files(reference)
    expect(page.locator("#source")).to_have_text(reference.name)
    expect(page.locator("#reader")).to_be_hidden()
    if args.reader_report:
        data = json.loads(args.reader_report.read_bytes())
        server = data.get("server", data)
        reader = server["reader"]
        assert server["received"] and reader["packets"] == (
            server["received"] + reader["overflow"] + reader["pending_at_stop"]
        )
        page.locator("#input").set_input_files(args.reader_report)
        expect(page.locator("#source")).to_have_text(args.reader_report.name)
        expect(page.locator("#reader")).to_be_visible()
        expect(page.locator("#reader")).to_contain_text("Поток приёма UDP")
        expect(page.locator("#breakdown")).to_contain_text("чтения очереди")
        widths(page, "reader")
        # A report from a direct reader must clear both the labels and the values.
        page.locator("#input").set_input_files(reference)
        expect(page.locator("#source")).to_have_text(reference.name)
        expect(page.locator("#reader")).to_be_hidden()
        expect(page.locator("#reader")).to_be_empty()
        expect(page.locator("#breakdown")).to_contain_text("чтения сокета")
    expect(page.locator("#context")).to_contain_text("64 Гц")
    csv_file = download(page, "#save", "tick-report.csv")
    with csv_file.open(encoding="utf8", newline="") as stream:
        parsed = list(csv.DictReader(stream))
    assert len(parsed) == len(recorded["rounds"]) == 4
    for saved, original in zip(parsed, recorded["rounds"]):
        assert saved["tickrate"] == "64" and saved["mode"] == recorded["mode"]
        assert int(saved["max_tick_us"]) == original["max_tick_us"]
        assert int(saved["peak_tick"]) == original["peak_tick"]
    page.locator("#input").set_input_files({"name": "bad.json", "mimeType": "application/json", "buffer": b"{}"})
    expect(page.locator("#message")).to_contain_text("предыдущий")
    expect(page.locator("#source")).to_have_text(reference.name)
    page.locator("#example").click()
    expect(page.locator("#source")).to_contain_text("Пример")
    assert not errors, errors
    assert not remote, remote
    print("PASS Tick Lab, local JSON and CSV", flush=True)

    display(tools / "MatchSetup.html")
    expect(page.locator("#addr")).to_have_text("127.0.0.1:29370")
    page.locator("#cover").check()
    widths(page, "room")
    page.locator("#map").select_option("fjell")
    expect(page.locator("#name")).to_have_value("Fjell 12")
    expect(page.locator("#venue")).to_have_text("FJELL")
    expect(page.locator("#chart circle")).to_have_count(62)
    chart = page.locator("#chart")
    chart.scroll_into_view_if_needed()
    box = chart.bounding_box()
    assert box
    cx, cy = box["x"]+box["width"]/2, box["y"]+box["height"]/2
    unit = min(box["width"]/76,box["height"]/74)
    page.mouse.move(cx+4.35*unit, cy-20.25*unit)
    expect(page.locator("#district")).to_have_text("A · Радар")
    page.mouse.click(cx+4.35*unit, cy-20.25*unit)
    page.mouse.click(cx+4.4*unit, cy+19.6*unit)
    expect(page.locator("#leg")).to_have_text("A · Радар → B · Терминал")
    widths(page, "room-fjell")
    page.locator("#clear").click()
    expect(page.locator("#leg")).to_have_text("")
    page.locator("#lan").check()
    page.locator("#ip").fill("8.8.8.8")
    expect(page.locator("#bundle")).to_be_disabled()
    page.locator("#ip").fill("192.168.0.47")
    expect(page.locator("#bundle")).to_be_enabled()
    page.locator("#lan").uncheck()
    with ZipFile(download(page, "#bundle", "room.zip")) as room:
        assert room.testzip() is None
        rules = json.loads(room.read("Room/server.json"))
        assert rules["bind"] == "127.0.0.1:29370" and rules["rules"]["hz"] == 128
        assert b"breakwater-server.exe" in room.read("Room/Host.cmd")
        assert rules["map"] == "fjell" and b"ID=fjell-" in room.read("Room/Host.cmd")
    print("PASS Match Setup", flush=True)

    display(tools / "FrameLab.html")
    logs = root / "benchmarks/results/llvmpipe"
    page.locator("#a").set_input_files(logs / "baseline.json")
    page.locator("#b").set_input_files(logs / "both.json")
    expect(page.locator("#graph polyline")).to_have_count(2)
    page.locator("#rate").select_option("240")
    page.locator("#peak").click()
    expect(page.locator("#limit")).to_contain_text("4,17")
    page.locator("#start").fill("3")
    page.locator("#end").fill("39")
    page.locator("#span button[type=submit]").click()
    expect(page.locator("#cards article").first).to_contain_text("37 из 106")
    page.locator("#all").click()
    widths(page, "frames")
    full = logs / "win64-alpha2-2026-12-21.json"
    page.locator("#a").set_input_files(full)
    card = page.locator("#cards article").first
    expect(card).to_contain_text("0.1.0-alpha.2")
    expect(card).to_contain_text("CPU Thread · 1440 из 1440")
    expect(card).to_contain_text("0,1% Low")
    expect(page.locator("#cursor")).to_have_attribute("max", "1440")
    page.locator("#peak").click()
    expect(page.locator("#cursor")).not_to_have_value("1")
    report = tools / "recovery.json"
    if args.bundle and report.is_file():
        data = json.loads(report.read_bytes())
        page.locator("#a").set_input_files(report)
        card = page.locator("#cards article").first
        expect(card).to_contain_text(data["version"])
        expect(card).to_contain_text(data["arch"])
        expect(card).to_contain_text("CPU Thread")
    print("PASS Frame Lab", flush=True)

    display(tools / "ReplayDesk.html")
    page.locator("#replay").set_input_files(replays / "riptide.replay")
    expect(page.locator("#summary")).to_contain_text("1708")
    expect(page.locator("#scoreboard button")).to_have_count(10)
    page.locator("#filter").select_option("goals")
    page.locator("#round").select_option("3")
    page.locator("#marks button.defuse").click()
    expect(page.locator("#seek")).to_have_value("1659")
    page.locator("#moment").click()
    page.locator("#add").click()
    expect(page.locator("#clipList .item")).to_have_count(1)
    cuts = json.loads(download(page, "#json", "short.shots.json").read_text(encoding="utf8"))
    assert cuts[0]["pov"] == 1 and 98.08 < cuts[0]["seek"] < 98.10
    page.locator("#loadCuts").set_input_files(replays / "riptide.shots.json")
    expect(page.locator("#total")).to_contain_text("696")
    with ZipFile(download(page, "#kit", "desk.zip")) as deck:
        assert deck.testzip() is None
        assert json.loads(deck.read("Desk/shots.json")) == json.loads((replays/"riptide.shots.json").read_bytes())
        assert b"riptide.replay" in deck.read("Desk/Render.cmd")
    page.locator("#filter").select_option("all")
    page.locator("#round").select_option("0")
    page.locator("#marks button.plant").first.click()
    expect(page.locator("#seek")).to_have_value("207")
    page.locator("#play").click()
    expect(page.locator("#seek")).not_to_have_value("207")
    page.locator("#play").click()
    page.locator("#marks button.plant").first.click()
    widths(page, "desk")
    captions = page.locator("#actors rect.caption").evaluate_all(
        "(nodes) => nodes.map(node => node.getBoundingClientRect().toJSON())")
    assert len(captions) > 1
    for i, box in enumerate(captions):
        for other in captions[:i]:
            assert (box["left"] >= other["right"] or box["right"] <= other["left"]
                    or box["top"] >= other["bottom"] or box["bottom"] <= other["top"])
    svg = download(page, "#snapshot", "round.svg")
    assert "Reef" in svg.read_text(encoding="utf-8")
    page.locator("#names").uncheck()
    redacted = download(page, "#snapshot", "anonymous.svg")
    source = redacted.read_text(encoding="utf-8")
    assert "Reef" not in source and "Mako" not in source
    assert ElementTree.fromstring(source).tag == "{http://www.w3.org/2000/svg}svg"
    page.locator("#replay").set_input_files(replays / "fjell.replay")
    expect(page.locator("#summary")).to_contain_text("Fjell 12")
    expect(page.locator("#summary")).to_contain_text("2304")
    expect(page.locator("#round option")).to_have_count(5)
    page.locator("#marks button.plant").first.click()
    assert any(name in page.locator("#detail").inner_text() for name in ["A · Радар", "B · Терминал"])
    assert "FJELL 12" in download(page, "#snapshot", "fjell.svg").read_text(encoding="utf-8")
    page.locator("#loadCuts").set_input_files(replays / "northbound.shots.json")
    expect(page.locator("#total")).to_contain_text("744")
    with ZipFile(download(page, "#kit", "northbound.zip")) as deck:
        assert deck.testzip() is None
        assert json.loads(deck.read("Desk/shots.json")) == json.loads((replays/"northbound.shots.json").read_bytes())
        assert b"fjell.replay" in deck.read("Desk/Render.cmd")
    widths(page, "desk-fjell")
    display(svg)
    page.locator("svg").screenshot(path=out/"round.png")
    assert not errors, errors
    assert not remote, remote
    print("PASS Replay Desk and local-only requests", flush=True)


if __name__ == "__main__":
    with sync_playwright() as p:
        instance = p.chromium.launch(executable_path=args.browser, headless=True)
        try:
            print("Chromium", instance.version, flush=True)
            run(instance)
        finally:
            instance.close()
