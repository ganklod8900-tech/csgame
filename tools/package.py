"""Package already-built release targets. Includes a recording only when explicitly specified."""
from pathlib import Path
import argparse
import hashlib
import os
import subprocess
from zipfile import ZipFile, ZIP_DEFLATED

root=Path(__file__).resolve().parents[1]
os.chdir(root)
parser=argparse.ArgumentParser()
parser.add_argument('platform',choices=['win64','linux','source'])
parser.add_argument('--bin-dir',type=Path)
parser.add_argument('--client-only',action='store_true')
parser.add_argument('--server',action='store_true')
parser.add_argument('--demo',type=Path,help='Verified bot-only replay to include')
parser.add_argument('--showcase', action='store_true',
                    help='Include three validated bot matches and both director shot lists')
args=parser.parse_args()
if args.showcase and (args.demo or args.server or args.platform=='source'):
    parser.error('--showcase is for the full release, without --demo or --server')
if args.showcase:
    args.demo=Path("replays/caldera.replay")
win=args.platform=='win64'
source=args.platform=='source'
folder='Breakwater-'+args.platform+('-server' if args.server else '')
binaries=args.bin_dir or Path('target/x86_64-pc-windows-gnu/release' if win and os.name!='nt' else 'target/release')
dist=root/'dist'
dist.mkdir(exist_ok=True)
target=dist/(folder+'.zip')
temporary=target.with_suffix('.tmp')
with ZipFile(temporary,'w',compression=ZIP_DEFLATED,compresslevel=6) as z:
    def add(path,filename=None):
        z.write(path,folder+'/'+(filename or Path(path).as_posix()))
    if source:
        paths=subprocess.check_output(['git','ls-files','-z']).decode().split('\0')
        for f in filter(bool,paths):
            add(f)
    else:
        names=['breakwater-server']
        if not args.server:
            names+=['breakwater','map-compiler','asset-compiler']
            if not args.client_only:
                names+=['tide-editor']
        from notices import collect
        triple='x86_64-pc-windows-gnu' if win and os.name!='nt' else 'x86_64-pc-windows-msvc' if win else 'x86_64-unknown-linux-gnu'
        z.writestr(folder+'/docs/CRATE-NOTICES.txt',collect(triple,names))
        if args.demo and not args.server:
            check=Path('target/release')/('field-test.exe' if os.name=='nt' else 'field-test')
            def bot_match(file,name):
                subprocess.run([check,'replay='+str(file),'--bot-demo'],check=True)
                add(file,'replays/'+name+'.replay')
            bot_match(args.demo,'caldera')
            if args.showcase:
                bot_match(Path("replays/riptide.replay"),'riptide')
                bot_match(Path("replays/fjell.replay"),'fjell')
                add('replays/riptide.shots.json')
                add('replays/northbound.shots.json')
        for name in names:
            exe=name+('.exe' if win else '')
            add(binaries/exe,exe)
        for path in sorted(Path('assets').rglob('*')):
            if not path.is_file() or path.suffix in ('.tmp','.log') or '.new.' in path.name:
                continue
            if args.server and path.parts[1]!='config' and path.as_posix() not in (
                    'assets/maps/caldera.nav','assets/maps/caldera.json',
                    'assets/maps/fjell.nav','assets/maps/fjell.json'):
                continue
            add(path)
        server_guide = win and args.server
        add('tools/windows/server_readme.md' if server_guide else 'README.md', 'README.md')
        for f in ['docs/NETWORK.md','docs/THIRD_PARTY.md']:
            if Path(f).is_file():add(f)
        if not server_guide:
            add('ROADMAP.md')
            add('docs/CONTROLS.md')
        if not args.server:
            add('tools/blender_addon/tide_bridge.py','tools/tide_bridge.py')
            add('tools/render_sequence.py')
            add('docs/images/riptide.png')
            add('docs/images/fjell.png')
            add('docs/images/fjell-air.png')
            add('docs/images/fjell-routes.svg')
            add('docs/FJELL.md')
            add('docs/images/drills.png')
            add('docs/images/armory.png')
            add('docs/images/round.svg')
            add('docs/DEVELOPMENT.md')
            if win:
                add('docs/WINDOWS_ALPHA5.md')
            add('benchmarks/README.md')
            add('benchmarks/FJELL.md')
            for report in ('CELLS', 'OBSERVERS', 'RECEIVE'):
                add('benchmarks/' + report + '.md')
            for folder_name in ('cells-stable', 'alpha5'):
                for report_path in sorted((Path('benchmarks/results') / folder_name).glob('*.json')):
                    add(report_path)
            for result in sorted(Path('benchmarks/results').glob('fjell-*.json')):
                add(result)
        if win:
            add('tools/windows/MatchSetup.html', 'MatchSetup.html')
            add('tools/windows/TickLab.html', 'TickLab.html')
            add('docs/TICK_LAB.md')
            def batch(key,command):
                lines = ['@echo off', 'setlocal EnableExtensions DisableDelayedExpansion',
                         'pushd "%~dp0" || exit /b 1', command, 'set "RESULT=%ERRORLEVEL%"',
                         'if not "%RESULT%"=="0" (',
                         '  echo Breakwater exited with code %RESULT%.']
                if not args.server and 'breakwater.exe' in command:
                    lines += ['  echo For startup issues try SafeMode.cmd or CheckGame.cmd.',
                              '  echo If available, see user/last-error.txt for details.']
                lines += ['  pause', ')', 'popd', 'exit /b %RESULT%', '']
                z.writestr(folder+'/'+key+'.cmd', '\r\n'.join(lines))
            if not args.server:
                batch('Play','breakwater.exe')
                batch('JoinLocal','breakwater.exe --connect 127.0.0.1:29370')
                batch('SafeMode','breakwater.exe --safe-mode')
                add('tools/windows/FrameLab.html', 'FrameLab.html')
                add('tools/windows/ReplayDesk.html', 'ReplayDesk.html')
                for name in ('CheckGame.cmd', 'RunBenchmark.cmd'):
                    script = (Path('tools/windows') / name).read_text(encoding='ascii')
                    z.writestr(folder+'/'+name, script.replace('\n', '\r\n'))
                batch('Range','breakwater.exe --range')
                batch('FjellRange','breakwater.exe --map fjell --range')
                batch('Fjell','breakwater.exe --map fjell --bots')
                batch('Armory','breakwater.exe --inventory')
                batch('Slipway','breakwater.exe --drills')
                if not args.client_only:
                    batch('Studio','tide-editor.exe')
                    batch('FjellStudio','tide-editor.exe --map fjell')
                if args.demo:
                    batch('Replay','breakwater.exe --replay replays/caldera.replay')
                    batch('Events','breakwater.exe --replay replays/caldera.replay --events')
                    batch('Tactics','breakwater.exe --replay replays/caldera.replay --camera map')
                if args.showcase:
                    batch('Riptide','breakwater.exe --replay replays/riptide.replay --events')
                    batch('FjellReplay','breakwater.exe --replay replays/fjell.replay --events')
                    for film,tape in [('Riptide','riptide'),('Northbound','fjell')]:
                        batch('Export'+film,
                              f'if exist "clips\\{film}.mp4" (echo Rename the previous clips\\{film}.mp4 before exporting again. & pause & exit /b 1)\r\n'
                              'if not defined BREAKWATER_FFMPEG where ffmpeg.exe >nul 2>nul || (echo Install FFmpeg including libx264 and AAC. & pause & exit /b 1)\r\n'
                              f'start "" /wait breakwater.exe --replay replays/{tape}.replay --sequence replays/{film.lower()}.shots.json --size 1280x720 --preset High --fps 24 --movie clips/{film}.mp4\r\n'
                              f'if not exist "clips\\{film}.mp4" (echo Could not export {film}. Check FFmpeg and free space. & pause & exit /b 1)\r\n'
                              f'echo Saved clips\\{film}.mp4')
                batch('Bots','breakwater.exe --bots')
                batch('Vulkan','set WGPU_BACKEND=vulkan\r\nbreakwater.exe')
                batch('DirectX12','set WGPU_BACKEND=dx12\r\nbreakwater.exe')
            for launcher, arena, title in [('LocalServer', 'caldera', 'Caldera 07'),
                                           ('FjellServer', 'fjell', 'Fjell 12')]:
                batch(launcher, '\r\n'.join([
                    ':chooseReport',
                    f'set "REPORT=user\\checks\\{arena}-%RANDOM%-%RANDOM%.json"',
                    'if exist "%REPORT%" goto chooseReport',
                    f'echo {title} / local UDP 127.0.0.1:29370',
                    'echo Open JoinLocal.cmd on this PC when the server is ready.',
                    'echo Press Ctrl+C to save the report for TickLab.html in "%REPORT%".',
                    'breakwater-server.exe --config assets/config/server.json '
                    f'--map {arena} --bind 127.0.0.1:29370 --name "{title} / Local" --metrics "%REPORT%"',
                ]))
with ZipFile(temporary) as z:
    bad=z.testzip()
    if bad:raise RuntimeError('Broken archive member '+bad)
    count=len(z.infolist())
os.replace(temporary,target)
digest=hashlib.sha256(target.read_bytes()).hexdigest()
target.with_suffix('.zip.sha256').write_text(f'{digest}  {target.name}\n')
print(target.name, count, target.stat().st_size, digest)
