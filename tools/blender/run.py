"""Run a content build on Linux or Windows. Blender is never needed at runtime."""
import shutil,subprocess,sys,os,pathlib
root=pathlib.Path(__file__).resolve().parents[2]
exe=os.getenv("BLENDER") or shutil.which('blender')
if not exe:
    found=sorted(pathlib.Path('C:/Program Files/Blender Foundation').glob('Blender */blender.exe'))
    if found:exe=str(found[-1])
if not exe:sys.exit('Set BLENDER to the Blender 4.3 executable')
subprocess.run([exe,'--version'],check=True)
subprocess.run([exe,'--background','--factory-startup','--python-exit-code','1','--python','tools/blender/generate_assets.py','--',*sys.argv[1:]],cwd=root,check=True)
