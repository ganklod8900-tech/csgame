"""X11/ALSA end-to-end radio test for a private Xvfb display.
Only a private PulseAudio daemon is used. Its sole input is a sine source.
The three actual clients render, use CPAL, and exchange data over loopback.
"""
from contextlib import ExitStack
from pathlib import Path
import array
import json
import math
import os
import re
import signal
import socket
import subprocess as sp
import tempfile
import time

root = Path(__file__).resolve().parents[1]
binpath = root/"target/release"
out = root/".run/radio"
out.mkdir(exist_ok=True,parents=True)
clients = ["Talker", "Rival", "Ally"]

def x(*args):
    return sp.check_output(["xdotool", *map(str,args)],text=True).strip()

def stop(p):
    if p.poll() is None:
        p.terminate()
        try:
            p.wait(timeout=5)
        except sp.TimeoutExpired:
            p.kill()
            p.wait()

def until(what,ready,timeout=30):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        if ready():
            return
        time.sleep(.10)
    raise RuntimeError(f"Timed out waiting for {what}. Inspect {out}/*.log")

def strength(path):
    """Max 100 ms RMS and coherent 500 Hz amplitude, on a 0..1 scale."""
    pcm=array.array("h",path.read_bytes())
    n=1600
    assert len(pcm)>n, path
    rms=tone=0.
    tone_ms=0
    ref=[complex(math.cos(i*math.pi/16),math.sin(i*math.pi/16)) for i in range(n)]
    for start in range(0,len(pcm)-n+1,n):
        data=[v/32768 for v in pcm[start:start+n]]
        rms=max(rms,math.sqrt(sum(x*x for x in data)/n))
        amp=2*abs(sum(x*y for x,y in zip(data,ref)))/n
        tone=max(tone,amp)
        if amp>.04:
            tone_ms+=100
    return {"rms":round(rms,6),"tone":round(tone,6),"tone_ms":tone_ms}

def main():
    with ExitStack() as stack:
        work=Path(stack.enter_context(tempfile.TemporaryDirectory()))
        env=dict(os.environ,HOME=str(work),PULSE_STATE_PATH=str(work),PULSE_RUNTIME_PATH=str(work),
                 PULSE_SERVER="unix:"+str(work/"native"),PULSE_SOURCE="RadioTest.monitor",
                 ALSA_CONFIG_PATH=str(work/"alsa.conf"),BREAKWATER_ASSETS=str(root/"assets"),
                 LP_NUM_THREADS="2",MESA_SHADER_CACHE_DIR=str(out/"cache"))
        def launch(tag,args,cwd=work,environ=env,raw=None):
            log=stack.enter_context((out/(tag+".log")).open("wb"))
            stream=log if raw is None else stack.enter_context(raw.open("wb"))
            p=sp.Popen(args,cwd=cwd,stdout=stream,stderr=log,env=environ)
            stack.callback(stop,p)
            return p
        def ready(tag,event,p):
            log=out/(tag+".log")
            def check():
                if p.poll() is not None:
                    raise RuntimeError(log.read_text()[-1300:])
                return event in log.read_text()
            until(tag+" "+event,check,55)
        modules=(["-p",env["TIDE_PULSE_MODULES"]] if "TIDE_PULSE_MODULES" in env else [])
        daemon=[ "pulseaudio","-n","--daemonize=no","--use-pid-file=no",
                  "--exit-idle-time=-1","--disable-shm=yes","--disallow-module-loading=yes",
                  "--log-target=stderr",*modules,
                  "-L","module-native-protocol-unix socket="+str(work/"native"),
                  # module-sine-source has fixed two-second batches. Read a
                  # 500 Hz tone on a clocked monitor at the capture cadence.
                  "-L","module-null-sink sink_name=RadioTest rate=44100",
                  "-L","module-sine sink=RadioTest frequency=500"]
        for name in clients:
            daemon+=["-L","module-null-sink sink_name="+name+" rate=48000"]
        pulse=dict(env)
        for key in ("DISPLAY","PULSE_SERVER","PULSE_SOURCE","PULSE_SINK","PULSE_COOKIE"):
            pulse.pop(key,None)
        env.pop("PULSE_COOKIE",None)
        launch("pulse",daemon,environ=pulse)
        def listing(which):
            return sp.check_output(["pactl","-s",env["PULSE_SERVER"],"list","short",which],
                                   text=True,env=env)
        until("isolated audio socket",lambda:(work/"native").is_socket())
        until("three independent sinks",lambda:len(listing("sources").splitlines())==4)
        sources=listing("sources")
        assert "module-sine" in listing("modules") and "RadioTest.monitor" in sources
        assert all(name+".monitor" in sources for name in clients)
        source_id=next(s.split()[0] for s in sources.splitlines() if s.split()[1]=="RadioTest.monitor")
        def recording():
            return any(s.split()[1]==source_id for s in listing("source-outputs").splitlines())
        with socket.socket(type=socket.SOCK_DGRAM) as s:
            s.bind(("127.0.0.1",0))
            addr="127.0.0.1:"+str(s.getsockname()[1])
        server=launch("host",[binpath/"breakwater-server","--bind",addr,"--no-bots","--wait","3","--buy","180"])
        ready("host","server ready",server)
        windows=[]
        processes=[]
        for name,slot in zip(clients,[0,5,1]):
            home=work/name
            (home/"user").mkdir(parents=True)
            prefs={"name":name,"audio":dict(master=1.,radio=1.,effects=0.,steps=0.,ambience=0.,cues=0.),
                   "microphone": name=="Talker"}
            (home/"user/preferences.json").write_text(json.dumps(prefs))
            (home/"alsa.conf").write_text(
                f'pcm.play {{ type pulse server "{env["PULSE_SERVER"]}" device "{name}" }}\n'
                f'pcm.capture {{ type pulse server "{env["PULSE_SERVER"]}" device "RadioTest.monitor" }}\n'
                'pcm.!default { type asym playback.pcm "play" capture.pcm "capture" }\n')
            p=launch(name,[binpath/"breakwater","--size","800x450","--connect",addr,"--preset","Low"],
                     cwd=home,environ=dict(env,PULSE_SINK=name,ALSA_CONFIG_PATH=str(home/"alsa.conf")))
            processes.append(p)
            ready(name,"joined match",p)
            log=(out/(name+".log")).read_text()
            assert "audio output" in log and f"id={slot} " in log, log[-850:]
            win=x("search","--pid",p.pid,"--name","BREAKWATER").splitlines()[-1]
            windows.append(win)
            x("windowraise",win)
            def drawn():
                png=out/(name+"-ready.png")
                sp.run(["import","-window",win,str(png)],check=True)
                if png.stat().st_size>60000:
                    return True
                time.sleep(.65)
                return False
            until(name+" first visible frame",drawn,85)
            print("Joined",name,slot,flush=True)
        def focus(i):
            win=windows[i]
            x("windowraise",win)
            x("windowfocus",win)
            time.sleep(.7)
            log=(out/(clients[i]+".log")).read_text()
            if log.rfind("page=Pause") > log.rfind("page=Play"):
                x("key","Escape")
                time.sleep(1.)
        def shot(i,label):
            sp.run(["import","-window",windows[i],str(out/(label+".png"))],check=True)
        focus(1)
        x("keydown","k")
        try:
            time.sleep(1.3)
            assert not recording(),"Microphone was opened without opt-in"
        finally:
            x("keyup","k")
        focus(0)
        shot(0,"before")
        assert x("getwindowfocus")==windows[0]
        assert not recording()
        for name in clients:
            launch("listen-"+name,["parec","-s",env["PULSE_SERVER"],"--device="+name+".monitor",
                                    "--raw","--channels=1","--rate=16000","--format=s16le",
                                    "--latency-msec=45"],raw=work/(name+".pcm"))
        time.sleep(.4)
        x("keydown","k")
        try:
            until("push to talk", recording,12)
            start=time.monotonic()
            time.sleep(3.0)
            shot(0,"sending")
        finally:
            x("keyup","k")
        held=time.monotonic()-start
        until("key release",lambda:not recording(),6)
        time.sleep(.5)
        x("keydown","k")
        try:
            until("second transmission",recording,8)
            start=time.monotonic()
            time.sleep(2.0)
            held+=time.monotonic()-start
            x("windowfocus",windows[2])
            until("capture closed on focus loss",lambda:not recording(),6)
        finally:
            x("keyup","k")
        time.sleep(.9)
        assert all(p.poll() is None for p in processes)
        server.send_signal(signal.SIGINT)
        assert server.wait(timeout=10)==0
        log=(out/"host.log").read_text()
        stats={k:int(v) for k,v in re.findall(r"(voice_frames|voice_deliveries|rejected): (\d+)",log)}
        scores={name:strength(work/(name+".pcm")) for name in clients}
        stats["held_ms"]=round(held*1000)
        print(stats,scores,flush=True)
        assert stats["voice_frames"] >= 45 and stats["voice_deliveries"]==stats["voice_frames"]
        assert scores["Ally"]["tone"]>.04
        assert stats["voice_frames"]>=held*38 and scores["Ally"]["tone_ms"]>=held*650, "Too many gaps in speech"
        for name in ("Rival","Talker"):
            assert scores[name]["rms"]<.0005
        (out/"measured.json").write_text(json.dumps({"server":stats,"outputs":scores},indent=2)+"\n")
        print("Verified opt-in, hold, release, focus loss and isolated squad output")
if __name__=="__main__":
    main()
