"""Validate local release archives in a fresh directory, never using workspace assets.

    python tests/distribution.py
    python tests/distribution.py --wine  # Windows binaries on Linux with Wine configured
"""
import argparse
import hashlib
import json
import math
import re
import time
import os
from pathlib import Path
import shutil
import struct
import subprocess as sp
import tempfile
import zipfile

root = Path(__file__).resolve().parents[1]
args = argparse.ArgumentParser()
args.add_argument("--wine", action="store_true")
args.add_argument("--no-demo", action="store_true")
modes = args.add_mutually_exclusive_group()
modes.add_argument("--graphics-only", action="store_true", help="Check both ZIPs and graphics without the non-shipping field-test binary")
modes.add_argument("--headless", action="store_true", help="Check both archives and run both server maps, without opening any GPU windows")
args.add_argument("--keep", action="store_true", help="Keep the two unpacked directories with logs")
opt = args.parse_args()
win = opt.wine or os.name == 'nt'
name = 'Breakwater-' + ('win64' if win else 'linux')
shots = root / '.run' / name
shots.mkdir(parents=True, exist_ok=True)
env = dict(os.environ)
env.pop('BREAKWATER_ASSETS', None)
env['RUST_LOG'] = 'info'
env['NO_COLOR'] = '1'
if opt.wine:
    runner = shutil.which("wine64") or shutil.which("wine")
    assert runner, "Wine executable required"

def unpack(temp, suffix):
    base = name + suffix
    zip_path = root / 'dist' / (base + '.zip')
    digest = zip_path.with_suffix('.zip.sha256').read_text().split()[0]
    assert digest == hashlib.sha256(zip_path.read_bytes()).hexdigest()
    with zipfile.ZipFile(zip_path) as z:
        for f in z.namelist():
            p = Path(f)
            assert p.parts[0] == base and '..' not in p.parts
            z.extract(f, temp)
            if not win and len(p.parts) == 2 and not p.suffix:
                (temp / p).chmod(0o755)
    return temp / base

def run(cwd, exe, *argv, shot=None, expect=()):
    command = [str(cwd / (exe + ('.exe' if win else ''))), *map(str, argv)]
    if shot:
        command.extend(['--capture', shot+'.png'])
    if opt.wine:
        command.insert(0, runner)
    log = shots / ((shot or exe) + '.log')
    with log.open("wb") as out:
        result = sp.run(command, cwd=cwd, env=env, stdout=out, stderr=sp.STDOUT, timeout=float(os.getenv('BW_PROCESS_TIMEOUT','150')))
    text = log.read_text(errors='replace')
    assert result.returncode == 0 and all(s in text for s in expect), text[-2200:]
    if shot:
        path = cwd / (shot+'.png')
        png = path.read_bytes()
        assert png[:8] == b'\x89PNG\r\n\x1a\n' and len(png)>15000
        size = next(str(argv[i+1]) for i,a in enumerate(argv) if a == '--size')
        assert struct.unpack('>II',png[16:24]) == tuple(map(int,size.split('x')))
        shutil.copyfile(path, shots / path.name)
    print('PASS', shot or exe, text.splitlines()[-1][:140], flush=True)

def connect_arenas(cli, srv):
    # Bind only on loopback. Select the map from the server's content ID,
    # with a different local preference and no map argument on the client.
    log = shots / "direct-host.log"
    server = [srv / ("breakwater-server.exe" if win else "breakwater"),
              "--map","fjell","--bind","127.0.0.1:0","--wait","1","--tickrate","64",
              "--ticks","7680"]
    if opt.wine:
        server.insert(0, runner)
    with log.open("wb") as out:
        host = sp.Popen(server,cwd=srv,env=env,stdout=out,stderr=sp.STDOUT)
        try:
            deadline=time.monotonic()+45
            while host.poll() is None and time.monotonic()<deadline:
                address = re.search(r"server ready listen=(127\.0\.0\.1:\d+)",log.read_text(errors='replace'))
                if address:
                    break
                time.sleep(.1)
            else:
                raise AssertionError(log.read_text(errors='replace')[-800:])
            run(cli, 'breakwater','--connect',address[1],'--frames','12','--size','1024x576','--preset','Low',
                shot='direct',expect=['loaded arena map="fjell"','match state'])
            assert 'assigned slot id=' in log.read_text(errors='replace')
        finally:
            if host.poll() is None:
                host.terminate()
            host.wait(timeout=20)


def check(temp):
    cli, srv = unpack(temp, ''), unpack(temp, '-server')
    assert not (srv/'assets/models').exists() and not (srv/'assets/sounds').exists()
    assert sorted(x.name for x in (srv/'assets/maps').iterdir()) == [
        'caldera.json','caldera.nav','fjell.json','fjell.nav']
    for item in (srv/'assets/maps').iterdir():
        assert item.read_bytes()==(cli/'assets/maps'/item.name).read_bytes()
    if win:
        assert (srv / 'README.md').read_bytes() == (root / 'tools/windows/server_readme.md').read_bytes()
        for bundle in [cli, srv]:
            for key, venue in [('FjellServer', 'fjell'), ('LocalServer', 'caldera')]:
                launcher = (bundle / (key+'.cmd')).read_text(encoding='ascii')
                assert f'--map {venue} --bind 127.0.0.1:29370' in launcher
                assert '--metrics "%REPORT%"' in launcher and 'if exist "%REPORT%"' in launcher
                assert '--record' not in launcher
            for page in ['MatchSetup.html', 'TickLab.html']:
                assert (bundle / page).read_bytes() == (root / 'tools/windows' / page).read_bytes()
            assert (bundle / 'docs/TICK_LAB.md').is_file()
        assert '--connect 127.0.0.1:29370' in (cli/'JoinLocal.cmd').read_text()
        assert not (srv/'JoinLocal.cmd').exists()
        for key in ['Play','Bots','Studio','Range','Armory','Slipway','Vulkan','DirectX12','LocalServer','Fjell','FjellRange','FjellStudio','SafeMode','CheckGame','RunBenchmark']:
            assert (cli / (key+'.cmd')).is_file()
        assert 'breakwater.exe --inventory' in (cli / 'Armory.cmd').read_text(encoding='ascii')
        assert (cli / 'docs/images/armory.png').stat().st_size > 15000
        assert '--safe-mode' in (cli / 'SafeMode.cmd').read_text(encoding='ascii')
        for key in ['CheckGame.cmd', 'RunBenchmark.cmd', 'FrameLab.html', 'ReplayDesk.html']:
            assert not (srv / key).exists()
            assert (cli / key).read_text(encoding='utf-8') == (root / 'tools/windows' / key).read_text(encoding='utf-8')
        assert '--tour 0 --clean --frames 1452 --warmup 12' in (cli / 'RunBenchmark.cmd').read_text(encoding='ascii')
        for cmd in cli.glob('*.cmd'):
            content = cmd.read_bytes()
            assert b'\r\n' in content and b'\n' not in content.replace(b'\r\n', b''), cmd
    assert not (srv/'assets/maps/slipway.json').exists()
    assert not (cli/'user').exists(), "User settings must not ship in the archive"
    versions = re.findall(r'^version\s*=\s*"([^"]+)"', (root / 'Cargo.toml').read_text(encoding='utf-8'), re.M)
    assert len(versions) == 1, "Expected one workspace version"
    run(srv, 'breakwater-server', '--version',
        expect=[f'breakwater-server {versions[0]} / protocol 13'])
    expected = ['Content ID']
    for key, title, signature in [('caldera','Caldera 07','e55fea1c'), ('fjell','Fjell 12','5748aad1')]:
        labels = Path('assets/maps') / (key + '.places.json')
        data = (cli / labels).read_bytes()
        assert data == (root / labels).read_bytes(), f"Stale labels for {key}"
        regions = json.loads(data)
        assert 0 < len(regions) <= 256
        expected.append(f'{title}: {len(regions)} named regions, content {signature}')
    run(cli, 'asset-compiler', '--check', expect=expected)
    if not opt.graphics_only:
        check_servers(srv)
    if opt.headless:
        print('Verified both archives and server replays. Graphical tests skipped by --headless.', flush=True)
        return
    check_graphics(cli)
    connect_arenas(cli, srv)
    print('Verified', name, 'screenshots in', shots, flush=True)


def check_servers(srv):
    run(srv,'breakwater-server','--config','assets/config/server.json','--bind','127.0.0.1:0',
        '--wait',0,'--tickrate',128,'--ticks',320,'--record','trial.replay','--metrics','trial.json',expect=['ticks: 320'])
    metrics=json.loads((srv/'trial.json').read_text())
    assert metrics['ticks']==metrics['cpu_samples']==320
    assert 0 < metrics['peak_tick'] <= 320 and metrics['peak_cpu_known']
    # Cross-build check. A native reader checks every frame produced by the standalone server.
    tool = root / 'target/release' / ('field-test.exe' if os.name=='nt' else 'field-test')
    sp.run([tool,'replay=trial.replay'],cwd=srv,env=env,check=True)
    run(srv,'breakwater-server','--config','assets/config/server.json','--map','fjell','--bind','127.0.0.1:0',
        '--wait',0,'--tickrate',64,'--ticks',160,'--record','snow.replay','--metrics','snow.json',expect=['ticks: 160'])
    assert json.loads((srv/'snow.json').read_text())['ticks']==160
    sp.run([tool,'replay=snow.replay'],cwd=srv,env=env,check=True)


def check_graphics(cli):
    common = ['--size','1024x576','--preset','Low']
    run(cli,'breakwater','--test-play','--frames',53,*common,shot='reload',expect=['shots=1 kills=1','frames=53'])
    run(cli,'breakwater','--map','fjell','--test-play','--frames',16,'--benchmark','snow.json',*common,
        shot='fjell-range',expect=['shots=1 kills=1','frames=16','loaded arena map="fjell"'])
    snow = json.loads((cli/'snow.json').read_text())
    assert snow['map']=='fjell' and snow['textures']==[10,10] and not snow['texture_errors']
    run(cli,'breakwater','--drill','signal','--weapon','aster','--frames',3,*common,
        shot='practice',expect=['started Slipway','frames=3'])
    # Safe mode must skip even a valid, working profile and leave it intact.
    user = cli / 'user'
    user.mkdir(exist_ok=True)
    prefs = user / 'preferences.json'
    original = b'{"fullscreen":true,"microphone":true,"graphics":{"preset":"Ultra"}}'
    prefs.write_bytes(original)
    run(cli, 'breakwater', '--safe-mode', '--range', '--settings', '--frames', 4,
        '--size', '800x450', '--benchmark', 'recovery.json', shot='recovery',
        expect=['safe mode started', 'frames=4'])
    assert prefs.read_bytes() == original
    profile = json.loads((cli/'recovery.json').read_bytes())
    assert profile['size'] == [800, 450]
    assert 'version = "' + profile['version'] + '"' in (root/'Cargo.toml').read_text()
    if win:
        assert profile['os']=='windows' and profile['arch']=='x86_64'
    assert profile['first_sample']==profile['warmup_frames']==2
    assert profile['rendered_frames']==4
    assert profile['report']['frames']==len(profile['samples_ms'])==2
    times=[s['thread'] for s in profile['samples_ms'] if s['thread'] is not None]
    if win or os.sys.platform=='linux':
        assert len(times)==2
    if times:
        assert all(math.isfinite(t) and t>=0 for t in times)
        assert math.isclose(sum(times)/len(times),profile['report']['thread_ms'],rel_tol=1e-5)
    assert profile['settings']['preset'] == 'Low' and not profile['settings']['gpu_culling']
    prefs.unlink()
    if not opt.no_demo:
        if win:
            assert '--events' in (cli/'Events.cmd').read_text()
            assert '--camera map' in (cli/'Tactics.cmd').read_text()
        run(cli,'breakwater','--replay','replays/caldera.replay','--frames',12,*common,shot='replay',expect=['match state'])
        run(cli,'breakwater','--replay','replays/caldera.replay','--camera','map','--seek','8',
            '--trace-input','--frames',6,*common,shot='tactics',expect=['recorded view mode=Map','first=false'])
        run(cli,'breakwater','--replay','replays/caldera.replay','--events','--frames',7,
            *common,shot='events',expect=['replay index ready markers=', 'match state'])
        if (cli/'replays/riptide.replay').is_file():
            if win:
                assert all((cli/(key+'.cmd')).is_file() for key in ['Riptide','ExportRiptide'])
                assert '--sequence replays/riptide.shots.json' in (cli/'ExportRiptide.cmd').read_text()
            shots_plan=json.loads((cli/'replays/riptide.shots.json').read_text())
            assert len(shots_plan)>4 and all(x['frames']>0 for x in shots_plan)
            run(cli,'breakwater','--replay','replays/riptide.replay','--pov','4','--seek','11.875',
                '--trace-input','--frames',5,*common,shot='link',expect=['slot=3 first=true','match state'])
        if (cli/'replays/fjell.replay').is_file():
            if win:
                assert 'replays/fjell.replay --events' in (cli/'FjellReplay.cmd').read_text()
                assert 'replays/northbound.shots.json' in (cli/'ExportNorthbound.cmd').read_text()
            shots_plan=json.loads((cli/'replays/northbound.shots.json').read_text())
            assert len(shots_plan)==13 and sum(x['frames'] for x in shots_plan)==744
            run(cli,'breakwater','--replay','replays/fjell.replay','--events','--seek','48',
                '--frames',6,*common,shot='northbound',
                expect=['loaded arena map="fjell"','replay index ready markers=53','match state'])
    run(cli,'tide-editor','--map','fjell','--nav','--frames',5,'--size','1224x690',shot='fjell-studio')
    run(cli,'tide-editor','--nav','--frames',5,'--size','1224x690',shot='studio')

if __name__ == "__main__":
    if opt.keep:
        place = Path(tempfile.mkdtemp(prefix=name+'-'))
        print(place,flush=True)
        check(place)
    else:
        with tempfile.TemporaryDirectory(prefix=name+'-') as tmp:
            check(Path(tmp))
