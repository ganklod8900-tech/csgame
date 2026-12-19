"""Loopback interoperability. Build the Linux and Windows GNU workspaces first.
The Windows side runs under Wine, with the same binary distribution as the ZIP.
"""
import argparse
import os
import shutil
import subprocess as sp
from pathlib import Path
from udp import root, run

args=argparse.ArgumentParser(description=__doc__)
args.add_argument('--radio',action='store_true',help='Verify squad-only synthetic audio in both directions')
voice=args.parse_args().radio
wine=shutil.which('wine64') or shutil.which('wine')
if not wine or os.name!='posix':
    raise SystemExit('Linux with Wine is required for this cross-build test')
win=root/'target/x86_64-pc-windows-gnu/release'
host=[wine,win/'breakwater-server.exe']
client=[wine,win/'field-test.exe']
for command in (client,host):
    assert command[-1].is_file(), command[-1]
os.environ['WINEDEBUG']='-all'
sp.run([wine,'cmd','/c','ver'],check=True,timeout=50)
server=Path(os.environ.get('WINESERVER','wineserver'))
if shutil.which(str(server)):
    sp.run([server,'-p90'],timeout=25)
print('Linux server, Win64 clients',flush=True)
run(64,4 if voice else 2,client=client,seconds=8.5,voice=voice)
print('Win64 server, Linux clients',flush=True)
run(128,10,host=host,seconds=7.,voice=voice)
