// Build a single-map Windows preview from the immutable Alpha 3 release.
// The shipped PE files are copied byte-for-byte. The older engine uses a
// single fixed set of file names for its map, machinery and light texture.
// Usage from the repository root:
//   node tools/windows/fjell_preview.mjs Alpha3/Breakwater-win64.zip Alpha3/Breakwater-win64-server.zip
import {readFileSync, writeFileSync, mkdirSync} from "node:fs";
import {createHash} from "node:crypto";
import {inflateRawSync} from "node:zlib";
import {strict as assert} from "node:assert";

const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const text = data => new TextDecoder().decode(data);
const utf8 = value => new TextEncoder().encode(value);
const crcTable = Uint32Array.from({length:256}, (_, n) => {
    for (let i=0; i<8; i++) n=(n>>>1)^((n&1)?0xedb88320:0);
    return n;
});
function crc32(bytes) {
    let n=0xffffffff;
    for (let i=0; i<bytes.length; i++) n=crcTable[(n^bytes[i])&255]^(n>>>8);
    return (n^0xffffffff)>>>0;
}
function fingerprint(bytes) {
    let h=0xcbf29ce4, l=0x84222325;
    for (let i=0; i<bytes.length; i++) {
        const v=(l^bytes[i])>>>0, t=v*435;
        h=(Math.imul(h,435)+(v<<8)+Math.floor(t/4294967296))>>>0;
        l=t>>>0;
    }
    return (BigInt(h)<<32n)|BigInt(l);
}
function view(bytes) {return new DataView(bytes.buffer,bytes.byteOffset,bytes.length);}
function checkName(name) {
    assert(/^[\w.-]+(\/[\w.-]+)*$/.test(name) && !name.split("/").some(v=>v==="."||v===".."),name);
}
// Read the two verified release archives and the generated output. No ZIP64,
// split volumes, descriptors, encrypted entries, links or comments are expected.
function directory(bytes) {
    const d=view(bytes), u=p=>d.getUint32(p,true), s=p=>d.getUint16(p,true);
    const e=bytes.length-22;
    assert.equal(u(e),0x06054b50);
    assert.equal(s(e+20),0);
    const count=s(e+10), names=new Set(), result=new Map(), start=u(e+16);
    assert.equal(start+u(e+12),e);
    assert.equal(count,s(e+8));
    let p=start, end=0;
    for (let i=0;i<count;i++) {
        assert.equal(u(p),0x02014b50);
        const n=s(p+28), name=text(bytes.subarray(p+46,p+46+n)), off=u(p+42);
        checkName(name);
        assert(!names.has(name.toLowerCase()),name);
        names.add(name.toLowerCase());
        const method=s(p+10), packed=u(p+20), size=u(p+24), crc=u(p+16);
        assert(method===0 || method===8);
        assert.equal(s(p+8)&9,0);
        assert.notEqual(u(p+38)>>>28,10);
        assert.equal(off,end);
        assert.equal(u(off),0x04034b50);
        assert.equal(s(off+6),s(p+8));
        assert.equal(s(off+8),method);
        assert.equal(u(off+14),crc);
        assert.equal(u(off+18),packed);
        assert.equal(u(off+22),size);
        assert.equal(s(off+26),n);
        assert.equal(text(bytes.subarray(off+30,off+30+n)),name);
        const begin=off+30+n+s(off+28);
        end=begin+packed;
        assert(end<=start);
        result.set(name,{method, size, crc, data:bytes.subarray(begin,end)});
        p+=46+n+s(p+30)+s(p+32);
    }
    assert.equal(end,start);
    assert.equal(p,e);
    return result;
}
// One standard RFC 1951 fixed-code block per new resource. Reuse of the compressed
// streams from Alpha 3 keeps their bytes identical across versions of Node and zlib.
// Bounded search and deterministic tie breaking keep the map pack reproducible.
function fixedDeflate(bytes) {
    const n=bytes.length;
    const output=new Uint8Array(n+Math.ceil(n/8)+128);
    let value=0, bits=0, pos=0;
    function send(x,count) {
        value|=x<<bits;
        bits+=count;
        while(bits>=8) {
            output[pos++]=value&255;
            bits-=8;
            value>>>=8;
        }
    }
    function reverse(x,count) {
        let r=0;
        for(let i=0;i<count;i++)r=(r<<1)|((x>>>i)&1);
        return r;
    }
    const codes=new Uint16Array(288), widths=new Uint8Array(288);
    for(let c=0;c<288;c++){
        const length=c<144?8:c<256?9:c<280?7:8;
        const code=c<144?48+c:c<256?400+c-144:c<280?c-256:192+c-280;
        widths[c]=length;
        codes[c]=reverse(code,length);
    }
    const symbol=c=>send(codes[c],widths[c]);
    const bases=[3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258];
    const lenCodes=Uint8Array.from({length:259},(_,len)=>{
        let i=0;
        while(i+1<bases.length && len>=bases[i+1])i++;
        return i;
    });
    const distanceCodes=Uint8Array.from({length:30},(_,i)=>reverse(i,5));
    function match(distance,length) {
        const i=lenCodes[length];
        symbol(257+i);
        if(i>=8 && i<28)send(length-bases[i],(i>>2)-1);
        const v=distance-1;
        if(v<4) send(distanceCodes[v],5);
        else {
            const extra=30-Math.clz32(v);
            const code=2*extra+(v>>>extra);
            send(distanceCodes[code],5);
            send(v&((1<<extra)-1),extra);
        }
    }
    const heads=new Int32Array(262144).fill(-1);
    const chain=new Int32Array(32768).fill(-1);
    const hash=i=>Math.imul(bytes[i]|bytes[i+1]<<8|bytes[i+2]<<16,0x1e35a7bd)>>>14;
    function insert(i) {
        if(i+2>=n)return;
        const key=hash(i);
        chain[i&32767]=heads[key];
        heads[key]=i;
    }
    send(3,3);
    for(let at=0;at<n;) {
        let len=2, distance=0;
        const max=Math.min(n-at,258), minimum=Math.max(0,at-32768);
        if(max>=3) {
            let left=48;
            for(let prev=heads[hash(at)];prev>=minimum && left>0;prev=chain[prev&32767],left--) {
                if(bytes[prev+len]!==bytes[at+len] || bytes[prev]!==bytes[at])continue;
                let count=1;
                while(count<max && bytes[prev+count]===bytes[at+count])count++;
                if(count>len && (count!==3 || at-prev<=4096)) {
                    len=count;
                    distance=at-prev;
                    if(len===max)break;
                }
            }
        }
        if(distance) {
            match(distance,len);
            const end=at+len;
            while(at<end)insert(at++);
        } else {
            symbol(bytes[at]);
            insert(at++);
        }
    }
    symbol(256);
    if(bits)output[pos++]=value&255;
    return output.slice(0,pos);
}

function store(data) {
    const bytes=typeof data==="string"?utf8(data):data;
    const crc=crc32(bytes);
    if(bytes.length>=262144 && !(bytes[0]===0x89 || text(bytes.subarray(0,4))==="RIFF")) {
        const packed=fixedDeflate(bytes);
        if(packed.length<bytes.length)return {data:packed,method:8,crc,size:bytes.length};
    }
    return {data:bytes,method:0,crc,size:bytes.length};
}
function makeZip(entries) {
    const items=Array.from(entries,([path,e])=>{
        checkName(path);
        return {...e,name:utf8(path)};
    });
    const size=items.reduce((total,e)=>total+76+2*e.name.length+e.data.length,22);
    assert(size<0x100000000 && items.length<65535);
    const bytes=new Uint8Array(size), d=view(bytes);
    let at=0;
    const short=n=>{d.setUint16(at,n,true);at+=2;};
    const word=n=>{d.setUint32(at,n,true);at+=4;};
    const put=b=>{bytes.set(b,at);at+=b.length;};
    function header(e) {
        short(20);short(0x800);short(e.method);short(0);short(0x21);
        word(e.crc);word(e.data.length);word(e.size);short(e.name.length);short(0);
    }
    for (const e of items) {
        e.pos=at;
        word(0x04034b50);header(e);put(e.name);put(e.data);
    }
    const start=at;
    for (const e of items) {
        word(0x02014b50);short(20);header(e);
        short(0);short(0);short(0);word(0);word(e.pos);put(e.name);
    }
    const len=at-start;
    word(0x06054b50);short(0);short(0);short(items.length);short(items.length);
    word(len);word(start);short(0);
    assert.equal(at,size);
    return bytes;
}
function unpack(entry) {
    const data=entry.method===0 ? entry.data : inflateRawSync(entry.data,{maxOutputLength:entry.size});
    assert.equal(data.length,entry.size);
    assert.equal(crc32(data),entry.crc);
    return data;
}

// Alpha 3 understands a single bake. Keep the seven resident pairs and the
// atmosphere, replace the light layer with the second bake, then re-checksum.
function bake(input) {
    const stride=64*64*4;
    assert.equal(text(input.subarray(0,8)),"TIDEMIP3");
    assert.equal(input.length,16+17*stride);
    assert.equal(view(input).getBigUint64(input.length-8,true),fingerprint(input.subarray(0,-8)));
    const out=new Uint8Array(16+16*stride);
    out.set(input.subarray(0,8+14*stride));
    out.set(utf8("TIDEMIP2"));
    out.set(input.subarray(8+15*stride,-8),8+14*stride);
    view(out).setBigUint64(out.length-8,fingerprint(out.subarray(0,-8)),true);
    return out;
}
function catalog(original, next) {
    const lines = next.split(/\n  (?=\{\n    "file": )/).slice(1)
        .map(v=>v.slice(0,v.lastIndexOf("\n  }")+4));
    assert.equal(lines.length,JSON.parse(next).length);
    const pick=name=>lines.find(l=>JSON.parse(l).file===name);
    let result=original;
    for(const [oldFile,newFile] of [["maps/caldera.glb","maps/fjell.glb"],
                                   ["models/caldera_drive.glb","models/fjell_drive.glb"]]) {
        const before=pick(oldFile);
        assert(before && result.includes(before),oldFile);
        result=result.replace(before,pick(newFile).replace(newFile,oldFile));
    }
    assert.equal(JSON.parse(result).length,JSON.parse(original).length);
    return result;
}
function validateMap() {
    const map=JSON.parse(readFileSync("assets/maps/fjell.json","utf8"));
    const nav=JSON.parse(readFileSync("assets/maps/fjell.nav","utf8"));
    assert.equal(map.name,"Fjell 12");
    assert.equal(map.sites.length,2);
    assert.equal(map.targets.length,9);
    for(const team of [0,1])assert.equal(map.spawns.filter(p=>p.side===team).length,5);
    assert.equal(nav.width*nav.depth,nav.heights.length);
    assert.equal(nav.heights.length,nav.edges.length);
    // The authored map uses plain decimal floats within the fixed-point range
    // of serde_json. Integers in [f32; 3] are written as 1.0, not 1.
    const f=x=>Number.isInteger(x)?(Object.is(x,-0)?"-0":String(x))+".0":String(x);
    const vec=a=>"["+a.map(f).join(",")+"]";
    const encoded="["+map.solids.map(b=>'{"center":'+vec(b.center)+',"size":'+vec(b.size)+',"surface":'+JSON.stringify(b.surface)+'}').join(",")+"]";
    let signature=0x13a2d;
    for(const c of utf8(encoded))signature=(((signature<<7)|(signature>>>25))^c)>>>0;
    assert.equal(signature,nav.signature);
    const motion=readFileSync("assets/animations/fjell_drive.motion");
    const drive=readFileSync("assets/models/fjell_drive.glb");
    const atlas=JSON.parse(readFileSync("assets/catalog.json","utf8"));
    const id=bytes=>fingerprint(bytes).toString(16).padStart(16,"0");
    for (const [key,data] of [["models/fjell_drive.glb",drive],["maps/fjell.glb",readFileSync("assets/maps/fjell.glb")]]) {
        const item=atlas.find(e=>e.file===key);
        assert.equal(item.size,data.length);
        assert.equal(item.checksum,id(data));
    }
    assert.equal(text(motion.subarray(0,8)),"TIDEMOT1");
    assert.equal(view(motion).getBigUint64(8,true),fingerprint(drive));
    assert.equal(view(motion).getBigUint64(16,true),fingerprint(motion.subarray(24)));
    const tape=readFileSync("replays/fjell.replay");
    const html=readFileSync("tools/windows/ReplayDesk.html","utf8");
    const logic=html.match(/<script id="tape">([\s\S]*?)<\/script>/)[1];
    const parsed=Function(logic+"\nreturn Tape;")().parse(new Uint8Array(tape));
    assert.equal(parsed.rules.venue.id,"fjell");
    assert.equal(parsed.rows.length,2304);
    assert.equal(parsed.marks.length,53);
    assert.equal(parsed.rounds.length,5);
    assert.equal(parsed.tail,0);
    assert(parsed.missing.every(gaps=>gaps.length===0));
}
const materialFiles = {
    "maps/caldera.glb":"maps/fjell.glb",
    "models/caldera_drive.glb":"models/fjell_drive.glb",
    "animations/caldera_drive.motion":"animations/fjell_drive.motion",
    "textures/caldera_light.png":"textures/fjell_light.png",
    "sounds/coast.wav":"sounds/summit.wav",
    "sounds/step_stone0.wav":"sounds/step_snow0.wav",
    "sounds/step_stone1.wav":"sounds/step_snow1.wav",
    "sounds/step_stone2.wav":"sounds/step_snow2.wav",
    "sounds/impact_stone.wav":"sounds/impact_snow.wav"
};
function roomSetup() {
    const result=readFileSync("tools/windows/MatchSetup.html","utf8")
        .replace('<option value="caldera">Caldera 07 · Порт</option>',"")
        .replace("caldera:'Caldera 07',","")
        .replace("map: 'caldera',","map: 'fjell',")
        .replace("name: 'Caldera 07',","name: 'Fjell 12',")
        .replace("Схема Caldera 07.","Схема Fjell 12.")
        .replace('ПОРТ　/　07</span><h2 id="venue">CALDERA','СТАНЦИЯ　/　12</span><h2 id="venue">FJELL')
        .replace(/<script type="application\/json" id="caldera">[^<]*<\/script>/,"");
    assert(!result.includes('value="caldera"') && result.includes("map: 'fjell',"));
    const core=result.match(/<script id="core">([\s\S]*?)<\/script>/)[1];
    const room=Function(core+"\nreturn Room;")();
    for(const hz of [64,128])for(const mode of ["Relay","TeamDeathmatch","Deathmatch"]) {
        const files=room.files({hz,mode});
        const cfg=JSON.parse(files["Room/server.json"]);
        assert.equal(cfg.map,"fjell");
        assert.equal(cfg.rules.hz,hz);
        assert.equal(cfg.bind,"127.0.0.1:29370");
        assert(!files["Room/Host.cmd"].includes("--map"));
    }
    return result;
}

function cmd(command) {
    return ["@echo off","setlocal EnableExtensions DisableDelayedExpansion",
        'pushd "%~dp0" || exit /b 1','set "BREAKWATER_ASSETS=%CD%\\assets"',
        ...command.split("\n"),'set "EXIT=%ERRORLEVEL%"','popd',
        'if not "%EXIT%"=="0" pause','exit /b %EXIT%',""].join("\r\n");
}
// Match the order of Rust fields for these two data sets. Compare against
// both known content IDs before combining the old executable with Fjell.
function contentId(map,config) {
    const pick=(obj, keys)=>Object.fromEntries(keys.split(" ").map(k=>[k,obj[k]]));
    const numbers=new Set("side price damage clip reserve pellets".split(" "));
    const encode=(v,k)=>{
        if(Array.isArray(v))return '['+v.map(a=>encode(a,'')).join(',')+']';
        if(typeof v==='number'&&!numbers.has(k)){
            if(Object.is(v,-0))return '-0.0';
            if(Number.isInteger(v))return v+'.0';
            return String(v);
        }
        if(v && typeof v==='object')return '{'+Object.keys(v).map(key=>JSON.stringify(key)+':'+encode(v[key],key)).join(',')+'}';
        if(v===undefined)throw Error('missing '+k);
        return JSON.stringify(v);
    };
    const m=pick(map,"name bounds solids spawns sites targets lights ladders cover props");
    for (const field of ['targets','lights','ladders','cover','props']) m[field]??=[];
    m.spawns=m.spawns.map(s=>pick(s,'center yaw side'));
    m.lights=m.lights.map(s=>pick(s,'center color radius'));
    m.ladders=m.ladders.map(s=>pick(s,'center height'));
    m.sites=m.sites.map(s=>pick(s,'center radius'));
    m.solids=m.solids.map(s=>pick(s,'center size surface'));
    const items="rift aster kestrel flux quarry fin mist pulse".split(" ").map(key=>
        pick(JSON.parse(config[key+'.json']),"kind name model price damage clip reserve period pellets full_auto reload_time empty_time speed spread move_spread range penetration pattern"));
    const boxes=pick(JSON.parse(config["hitboxes.json"]),"head body legs height multipliers");
    const code=encode([m,items,boxes]);
    let h=2166136261;
    for(let b of utf8(code))h=Math.imul(h^b,16777619)>>>0;
    return h.toString(16).padStart(8,'0');
}
function files(base, server) {
    const src=directory(base);
    const prefix=server?"Breakwater-win64-server/":"Breakwater-win64/";
    const name=server?"Breakwater-Fjell-Server":"Breakwater-Fjell";
    const folder=name+"/";
    const keep=new Map();
    const include=["breakwater-server.exe","docs/THIRD_PARTY.md","docs/CRATE-NOTICES.txt","docs/NETWORK.md"];
    if(!server)include.push("breakwater.exe","asset-compiler.exe","docs/CONTROLS.md");
    for(const [full,e] of src) {
        assert(full.startsWith(prefix));
        const path=full.slice(prefix.length);
        if(path.startsWith("assets/") || include.includes(path))keep.set(folder+path,e);
    }
    for (const path of include) assert(keep.has(folder+path),path);
    function replace(path,data) {
        assert(keep.has(folder+path),path);
        keep.set(folder+path,store(data));
    }
    function add(path,data) {
        assert(!keep.has(folder+path),path);
        keep.set(folder+path,store(data));
    }

    const configs = {};
    for(const [path,e] of src) {
        if(path.includes("/assets/config/") && path.endsWith(".json"))
            configs[path.split("/").pop()]=text(unpack(e));
    }
    const caldera=JSON.parse(text(unpack(src.get(prefix+"assets/maps/caldera.json"))));
    const fjell=JSON.parse(readFileSync("assets/maps/fjell.json","utf8"));
    assert.equal(contentId(caldera,configs),"e55fea1c");
    assert.equal(contentId(fjell,configs),"5748aad1");
    const cfg=JSON.parse(text(unpack(src.get(prefix+"assets/config/server.json"))));
    cfg.name="Fjell 12 / Preview";
    cfg.bind="127.0.0.1:29370";
    replace("assets/config/server.json",JSON.stringify(cfg,null,2)+"\n");
    replace("assets/maps/caldera.nav",readFileSync("assets/maps/fjell.nav"));
    replace("assets/maps/caldera.json",readFileSync("assets/maps/fjell.json"));
    add("README.txt","\ufeff"+readFileSync("docs/FJELL_PREVIEW.md","utf8").replace(/\r?\n/g,"\r\n"));
    add("docs/fjell-routes.svg",readFileSync("docs/images/fjell-routes.svg"));
    add("MatchSetup.html",roomSetup());
    add("TickLab.html",readFileSync("tools/windows/TickLab.html","utf8").replace(" --map fjell --metrics"," --metrics"));
    add("FjellServer.cmd",cmd([
        'if not exist "user\\checks" mkdir "user\\checks"',
        ':newReport',
        'set "REPORT=user\\checks\\fjell-%RANDOM%-%RANDOM%.json"',
        'if exist "%REPORT%" goto newReport',
        'echo Fjell 12 / loopback 127.0.0.1:29370 / open JoinFjell.cmd on this PC',
        'echo Server metrics will be saved to "%REPORT%" when the server stops.',
        '".\\breakwater-server.exe" --config "assets\\config\\server.json" --bind 127.0.0.1:29370 --metrics "%REPORT%"'
    ].join("\n")));
    if(!server) {
        const manifest=text(unpack(src.get(prefix+"assets/catalog.json")));
        replace("assets/catalog.json",catalog(manifest,readFileSync("assets/catalog.json","utf8")));
        replace("assets/textures/resident.tbm",bake(readFileSync("assets/textures/resident.tbm")));
        for (const [slot,file] of Object.entries(materialFiles)) {
            const bytes=readFileSync("assets/"+file);
            if(file.endsWith(".wav")) {
                const data=view(bytes);
                assert.equal(text(bytes.subarray(0,4)),"RIFF");
                assert.equal(data.getUint16(20,true),1);
                assert.equal(data.getUint16(22,true),1);
                assert.equal(data.getUint32(24,true),48000);
                assert.equal(data.getUint16(34,true),16);
                assert.equal(data.getUint32(4,true)+8,bytes.length);
            }
            if(file.endsWith(".png")) {
                assert.equal(view(bytes).getUint32(16),1024);
                assert.equal(view(bytes).getUint32(20),1024);
            }
            replace("assets/"+slot,bytes);
        }
        add("ReplayDesk.html",readFileSync("tools/windows/ReplayDesk.html"));
        add("replays/fjell.replay",readFileSync("replays/fjell.replay"));
        for(const [title,args] of Object.entries({
            Fjell:"--bots",
            FjellRange:"--range",
            FjellReplay:"--replay replays/fjell.replay --events",
            JoinFjell:"--connect 127.0.0.1:29370",
            SafeFjell:"--safe-mode --range",
            Armory:"--inventory"
        })) add(title+".cmd",cmd('".\\breakwater.exe" '+args));
        const check=readFileSync("tools/windows/CheckGame.cmd","utf8").replace(/\r\n/g,"\n")
            .replace("the Caldera range","the Fjell range").replaceAll("caldera.png","fjell.png")
            .replace('pushd "%OUTPUT%" || goto bad',
                'findstr /i /c:"5748aad1" "%OUTPUT%\\assets.txt" >nul || goto bad\npushd "%OUTPUT%" || goto bad')
            .replace("PASS. Files, window, training shot and screenshot completed.",
                     "PASS. Asset ID, window and range screenshot checked.");
        assert(check.includes("5748aad1") && check.includes("fjell.png"));
        assert(check.indexOf("5748aad1") < check.indexOf('pushd "%OUTPUT%"'));
        add("CheckGame.cmd",check.replace(/\n/g,"\r\n"));
    }
    return {name,keep};
}
function verify(archive, entries) {
    const actual=directory(archive);
    assert.equal(actual.size,entries.size);
    for(const [path,e] of actual) {
        const expected=entries.get(path);
        assert(expected,path);
        assert.equal(e.method,expected.method);
        assert.equal(e.data.length,expected.data.length);
        assert(e.data.every((v,i)=>v===expected.data[i]),path);
        const raw=unpack(e);
        if(path.endsWith(".exe")) {
            const pe=view(raw).getUint32(60,true);
            assert.equal(view(raw).getUint32(pe,true),0x4550);
            assert.equal(view(raw).getUint16(pe+4,true),0x8664);
        }
        if(path.endsWith(".cmd"))assert(!/(^|[^\r])\n/.test(text(raw)),path);
    }
}
function run(server, file, expected) {
    const base=readFileSync(file);
    assert.equal(sha(base), expected, "Wrong Alpha 3 archive");
    const {name,keep}=files(base,server);
    const output=makeZip(keep);
    verify(output,keep);
    const checksum=sha(output);
    mkdirSync("dist/fjell",{recursive:true});
    writeFileSync("dist/fjell/"+name+".zip",output);
    writeFileSync("dist/fjell/"+name+".zip.sha256",checksum+"  "+name+".zip\n");
    console.log(name,output.length,keep.size,checksum);
}
validateMap();
run(true,process.argv[3],"e0db2c923a202e98bbc4d2c1a99edfaf8574d22623f3e1dae6a9cb4f2fc1bfb9");
run(false,process.argv[2],"575f6c83f84262a5a61bcf127b06c5cfb38ba2f4a5139cd9602a26f9ffa051ab");
