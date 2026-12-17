"""Create short binaural filters from the MIT KEMAR normal pinna set.
See assets/sounds/KEMAR.txt. Only needed to rebuild the filter bank.
Requires Python 3, libmysofa and the public SOFA data file.
"""
import argparse
from ctypes import CDLL, byref, c_float, c_int, c_void_p, util
from math import sin, cos, radians
from pathlib import Path
import struct

parser = argparse.ArgumentParser()
parser.add_argument("file", nargs="?", default="/usr/share/libmysofa/MIT_KEMAR_normal_pinna.sofa")
args = parser.parse_args()
lib = CDLL(util.find_library("mysofa"))
lib.mysofa_open.restype = c_void_p
n, err = c_int(), c_int()
ref = c_void_p(lib.mysofa_open(str(args.file).encode(), c_float(48000), byref(n), byref(err)))
if not ref or err.value or n.value < 128:
    raise RuntimeError(f"Could not load SOFA file, status {err.value}")
left, right = (c_float*n.value)(), (c_float*n.value)()
ld, rd = c_float(), c_float()
buf = bytearray(b"BWKEMAR1")
try:
    for elevation in range(-60, 61, 20):
        e = radians(elevation)
        for angle in range(0, 360, 15):
            az = radians(angle)
            v = cos(e)*cos(az), -cos(e)*sin(az), sin(e)
            lib.mysofa_getfilter_float(ref, *(c_float(1.4*x) for x in v), left, right, byref(ld), byref(rd))
            for response, delay in [(left,ld),(right,rd)]:
                if abs(delay.value)>1e-6:
                    raise ValueError("Expected the interaural delay in the response")
                # Remove early silence equally from both ears. Fade last eight taps.
                coeffs = [x*min(1,(96-i)/8) for i,x in enumerate(response[32:128])]
                buf.extend(struct.pack('<96f', *coeffs))
finally:
    lib.mysofa_close(ref)
out = Path(__file__).resolve().parents[2]/"assets/sounds/kemar.bin"
out.write_bytes(buf)
print(out,len(buf))
