// Run from the repository with node tests/replay_desk.mjs. No external packages.
// Verify the actual inline reader and event handlers against the bundled replays.
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
const getBytes = path => readFileSync(new URL('../'+path,import.meta.url));
const read = path => getBytes(path).toString('utf8');
const html = read('tools/windows/ReplayDesk.html');
const raw = ['caldera','riptide','fjell'].map(k=>new Uint8Array(getBytes('replays/'+k+'.replay')));
const show = JSON.parse(read('replays/riptide.shots.json'));
const north = JSON.parse(read('replays/northbound.shots.json'));
const diagrams={};
function footprint([,x0,z0,x1,z1]) {
  const f=Math.fround;
  return f(f(f(x1)-f(x0))*f(f(z1)-f(z0)));
}
for(const key of ['caldera','fjell']) {
const level = JSON.parse(read('assets/maps/'+key+'.json'));
const expectedMap = {
  bounds: level.bounds,
  spawns:level.spawns.map(s=>[s.center[0],s.center[2],s.side]),
  sites:level.sites.map(s=>[s.center[0],s.center[2],s.radius]),
  walls:level.solids.filter(b=>b.center[1]>0&&b.center[1]-b.size[1]/2<=2.1)
    .map(b=>[b.center[0],b.center[2],b.size[0],b.size[2],Math.round((b.center[1]+b.size[1]/2)*10)/10]),
  ladders:level.ladders.map(l=>[l.center[0],l.center[2]]),
  props:level.props.map(p=>[p[0],p[2]]),
  places:JSON.parse(read('assets/maps/'+key+'.places.json')).map(p=>[p.name,...p.min,...p.max])
    .sort((a,b)=>footprint(a)-footprint(b))
};
const geometry=html.split('id="'+key+'">')[1].split('</script>')[0];
if(JSON.stringify(expectedMap)!==JSON.stringify(JSON.parse(geometry)))throw Error('Collision data and overhead map diverge for '+key);
diagrams[key]=geometry;
}
const expectedWeapons=['rift','aster','kestrel','flux','quarry','fin','mist','pulse'].map((slug,i)=>{
  const {name,clip,reserve}=JSON.parse(read('assets/config/weapons/'+slug+'.json'));
  return {name,slot:[0,1,0,0,0,2,3,3][i],clip,reserve};
});
const script=id=>html.split('<script id="'+id+'">')[1].split('</script>')[0];
if(/innerHTML|fetch\(|XMLHttpRequest|\.eval\(|new Function/.test(html)||!html.includes("connect-src 'none'"))throw Error('offline boundary');
const checks = String.raw`function check(ok, message) {
  if (!ok) throw new Error(message);
}
function rejects(fn, message) {
  try { fn(); } catch { return; }
  throw new Error(message);
}
function verifyZip(bytes, files) {
  const view = new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
  const u16 = offset => view.getUint16(offset, true);
  const u32 = offset => view.getUint32(offset, true);
  const end = bytes.length - 22;
  const count = Object.keys(files).length;
  check(u32(end) === 0x06054b50 && u16(end+10) === count, 'ZIP end');
  const dir = u32(end+16);
  check(dir + u32(end+12) === end, 'directory size');
  let entry = dir, position = 0;
  for (const [name,source] of Object.entries(files)) {
    check(u32(entry) === 0x02014b50 && u32(entry+42) === position, 'bad index');
    check(u32(position) === 0x04034b50 && u16(position+8) === 0, 'bad local record');
    const length = u16(entry+28);
    check(length === u16(position+26) && length === name.length, 'name length');
    for(let i=0;i<length;i++) {
      check(bytes[entry+46+i] === name.charCodeAt(i) &&
            bytes[position+30+i] === name.charCodeAt(i), 'name mismatch');
    }
    const start = position + 30 + length;
    const data = bytes.slice(start,start + u32(entry+20));
    check(data.length === u32(position+22) && data.length === u32(entry+24), 'sizes');
    const crc = RoomZip.checksum(data);
    check(u32(entry+16) === crc && u32(position+14) === crc, 'CRC32');
    const expected = typeof source === 'string' ? RoomZip.utf8(source) : source;
    check(expected.length === data.length && expected.every((b,i)=>b===data[i]), 'bytes');
    position = start + data.length;
    entry += 46 + length;
  }
  check(entry === end && position === dir, 'trailing data');
}

check(JSON.stringify(Tape.weapons)===JSON.stringify(expectedWeapons),'catalogue');
const cal=Tape.parse(raw[0]), rip=Tape.parse(raw[1]);
const snow=Tape.parse(raw[2]);
const tapes=[cal,rip,snow];
const plain=x=>JSON.stringify(x);
let packages=0, views=0;
for(const [i,t] of tapes.entries()){
  const good=[
    {source:'caldera',rows:992,rounds:2,score:[1,1],count:20,events:[280,191,50,14,654,15,1,0,2,0]},
    {source:'riptide',rows:1708,rounds:4,score:[4,0],count:38,events:[522,322,93,25,1147,19,0,0,4,1]},
    {source:'fjell',rows:2304,rounds:5,score:[1,4],count:53,events:[1138,745,160,36,989,42,2,4,5,2]}
  ][i];
  check(t.rules.venue.id===(i===2?'fjell':'caldera'),'content-based selection');
  check(t.done&&!t.tail&&Deck.source(t)===good.source,'source');
  check(t.rows.length===good.rows&&t.duration===(good.rows-1)/16,'presentation times');
  check(t.rounds.length===good.rounds&&t.marks.length===good.count,'marker count');
  check(plain(t.events)===plain(good.events),'all event types');
  check(plain(t.at(t.rows.length-1).status.score)===plain(good.score),'score');
  check(t.rules.hz===128&&t.rules.mode===0,'header');
  for(let i=0;i<t.rows.length;i++){
    const f=t.at(i),orig=plain(f);
    check(f.players.length===10&&f.status.round===t.rounds[t.roundIndex(i)].round,'round assignment');
    const smooth=t.sample((i+.5)/16);
    check(smooth.players.every(p=>Number.isFinite(p.yaw)&&p.p.every(Number.isFinite)),'interpolation');
    check(plain(t.at(i))===orig,'cache intact');
    views++;
  }
  check(t.cache.size<=96,'bounded cache');
  for(const m of t.marks) {
    check(m.start>=t.rounds[m.ri].start/16 && m.start<=m.i/16,'lead');
    for(const rate of Tape.rates) {
      const end=Math.min(t.duration,m.i/16+1.75);
      const cut=Tape.makeCut(t,m.start,end,rate,m.camera!=null?'player':'map',m.camera+1,false);
      const last=Math.fround(cut.seek)+(cut.frames-1)/rate;
      check(last<=end+.000001&&last+1/rate>end,'frame quantization');
      const files=Deck.files(t,[cut],rate,Deck.sizes[packages%6],Deck.presets[packages%5]);
      const cmd=files['Desk/Render.cmd'];
      check(cmd.includes('..\\replays\\'+good.source+'.replay')&&cmd.includes('--fps '+rate+' --movie'),'cmd');
      check(!/[^\x00-\x7f]/.test(cmd)&&!cmd.replaceAll('\r\n','').includes('\n'),'Windows batch');
      check(plain(JSON.parse(files['Desk/shots.json']))===plain([cut]),'sequence round trip');
      verifyZip(RoomZip.make(files),files);
      packages++;
    }
  }
}
check(cal.marks[1].i===115&&cal.marks[1].camera===7&&cal.marks[1].start===4.6875,'first Caldera frag');
const d=rip.marks.find(m=>m.type==='defuse');
check(d.site===1&&d.i===1659&&d.camera===0&&d.ri===3,'defuse');
check(plain(rip.rounds.map(r=>r.attack))==='[0,0,0,1]','attack duty');
const northbound=Tape.validate(snow,north,24);
check(northbound.total===744&&north.length===13,'Northbound sequence');
const original=Tape.validate(rip,show,24);
check(original.total===696&&original.duration===29&&original.list.length===11,'showcase');
check(plain(JSON.parse(original.json))===plain(show),'free-camera rail preserved');
const edge=Tape.makeCut(rip,rip.duration,rip.duration,60,'map',1,false);
check(edge.frames===1,'last frame valid');
const badCuts=[
  [],Array(1025).fill(edge),[{...edge,seek:-1}],[{...edge,frames:2}],[{...edge,frames:0}],
  [{...edge,pov:0}],[{...edge,pov:11}],[{...edge,clean:0}],[{...edge,camera:'bad'}],
  [{...edge,other:'x'}],[{...edge,seek:NaN}],[{...edge,pose:[0,0,0,0,0,45]}],
  [{...edge,camera:'free',to_pose:[0,2,0,0,0,45]}],[{...edge,camera:'free',pose:[0,2,0,0,0,5]}],
  [{...edge,camera:'free',pose:[0,2,0,366,0,45]}]
];
for(const shots of badCuts)rejects(()=>Tape.validate(rip,shots,24),'accepted invalid camera or timing');
rejects(()=>Deck.files(rip,[edge],23,'1280x720','High'),'unsupported rate');
rejects(()=>Deck.files(rip,[edge],24,'1280x720 & who','High'),'unexpected size');
rejects(()=>Deck.files(rip,[edge],24,'1280x720','High%PATH%'),'unexpected preset');
const broken=raw[0].slice(0,cal.rows[3]+25);
const short=Tape.parse(broken);
check(short.rows.length===3&&short.tail===25,'interrupted recording keeps only full records');
check(Deck.source(short)==='input','custom recording');
const cmd=Deck.files(short,[{seek:0,frames:1}],30,'1280x720','Low')['Desk/Render.cmd'];
check(cmd.includes('"input.replay"')&&!cmd.includes('caldera.replay'),'fixed custom path');
for(const n of [0,1,8,15,59,60])rejects(()=>Tape.parse(raw[0].subarray(0,n)),'incomplete header or empty file');
function mutate(offset,value,recompute){
  const bytes=raw[0].slice(0,cal.rows[2]);
  const view=new DataView(bytes.buffer);
  bytes[offset]=value;
  if(recompute!=null){
    const len=view.getUint32(recompute,true),pos=recompute+8;
    view.setUint32(recompute+4,Tape.fingerprint(bytes.subarray(pos,pos+len)),true);
  }
  return bytes;
}
const first=cal.rows[0];
const invalid=[mutate(0,0),mutate(16,6,8),mutate(17,5,8),mutate(22,4,8),
  mutate(first+4,0),mutate(first+8,255),mutate(first+9,255,first),mutate(first+19,42,first),
  mutate(first+24,127,first),mutate(first+29,7,first),mutate(first+32,255,first),
  mutate(first+33,13,first)];
for(const f of invalid)rejects(()=>Tape.parse(f),'corruption accepted');
const incomplete=Tape.parse(raw[0].subarray(0,cal.rows[5]));
incomplete.missing[1].push(3);
rejects(()=>Tape.validate(incomplete,[{seek:0,frames:7,pov:2}],24),'empty slot');
check(Tape.validate(incomplete,[{seek:0,frames:2,pov:2}],24).total===2,'occupied slot');
`;
const fixture=String.raw`
const downloads=[],urlMap=new Map(),timers=new Map(),paintQueue=new Map();
let yes=true,wall=0,id=0;
const confirm=()=>yes;
const performance={now:()=>wall};
const requestAnimationFrame=fn=>{const key=++id;paintQueue.set(key,fn);return key;};
const cancelAnimationFrame=k=>paintQueue.delete(k);
function tick(ms){
  wall+=ms;
  const actions=Array.from(paintQueue.values());
  paintQueue.clear();
  for(const update of actions)update(wall);
}
const setTimeout=fn=>fn();
class Blob {constructor([data],{type}){this.data=data;this.type=type;}}
const URL={
  createObjectURL(data){const key='blob:'+String(++id);urlMap.set(key,data);return key;},
  revokeObjectURL(key){urlMap.delete(key);}
};
class Element {
  constructor(tagName){
    this.tagName=tagName.toUpperCase();this.style={};this.attrs={};this.events={};this.children=[];
    this.value='';this.textContent='';this.hidden=false;this.files=[];this.checked=false;
  }
  cloneNode(deep){
    const el=new Element(this.tagName);
    el.attrs={...this.attrs};el.textContent=this.textContent;
    if(deep)for(const n of this.children)el.append(n.cloneNode(true));
    return el;
  }
  append(el){this.children.push(el);el.parent=this;}
  replaceChildren(...els){this.children.length=0;for(const el of els)this.append(el);}
  remove(){this.parent.children=this.parent.children.filter(n=>n!==this);}
  setAttribute(k,v){
    if(/NaN|undefined|Infinity/.test(String(v)))throw Error('invalid SVG attribute '+k+' '+v);
    this.attrs[k]=String(v);
  }
  addEventListener(type,fn){this.events[type]=fn;}
  emit(type,more={}){return this.events[type]({target:this,preventDefault(){},...more});}
  click(){
    if(this.disabled)return;
    if(this.tagName==='A'){downloads.push([this.download,urlMap.get(this.href)]);return;}
    return this.emit('click');
  }
}
class XMLSerializer {
  serializeToString(root){
    const escape=s=>String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
    const serialize=el=>{
      const tag=el.tagName.toLowerCase();
      const attrs=Object.entries(el.attrs).map(([key,value])=>' '+key+'="'+escape(value)+'"').join('');
      const ns=el===root?' xmlns="http://www.w3.org/2000/svg"':'';
      return '<'+tag+ns+attrs+'>'+escape(el.textContent)+el.children.map(serialize).join('')+'</'+tag+'>';
    };
    return serialize(root);
  }
}
const table=new Map(),document=new Element('document');
document.body=new Element('body');
for(const [,tag,name] of html.matchAll(/<([a-zA-Z0-9]+)\b[^>]*?\bid="([A-Za-z-]+)"[^>]*>/g)){
  check(!table.has(name),'duplicate id '+name);
  table.set(name,new Element(tag));
}
const elem=name=>{const n=table.get(name);check(n,'missing id '+name);return n;};
document.getElementById=elem;
document.createElement=t=>new Element(t);
document.createElementNS=(_,t)=>new Element(t);
function allText(n){return n.textContent+' '+n.children.map(allText).join(' ');}
function setVal(name,value){elem(name).value=String(value);}
for(const [k,v] of Object.entries({speed:1,rate:24,camera:'player',filter:'all'}))setVal(k,v);
for(const key of ['caldera','fjell'])elem(key).textContent=diagrams[key];
elem('names').checked=elem('trails').checked=true;
function click(name){return elem(name).click();}
function key(code){return document.emit('keydown',{code});}
function change(name,value){setVal(name,value);return elem(name).emit('change');}
function open(el,file){elem(el).files=[file];return elem(el).emit('change');}
function rec(index,name='Riptide.replay'){
  const bytes=raw[index];return {name,size:bytes.length,arrayBuffer:async()=>bytes.buffer};
}
function custom(value){return {text:async()=>JSON.stringify(value),size:100};}
`;
const events=String.raw`
(async()=>{
  check(elem('floor').children.length>=80,'map geometry');
  await open('replay',rec(1,'<img bad>'));
  check(!elem('stats').hidden&&elem('summary').textContent.startsWith('<img bad>'),'loaded Riptide');
  check(elem('scoreboard').children.length===11&&elem('round').children.length===4,'squads');
  check(elem('strip').children.length===38&&elem('score').textContent==='0 : 0','initial frame');
  check(elem('actors').children.length>=10&&elem('seek').max==='1707','markers');
  change('filter','goals');
  check(elem('marks').children.length===1,'first round goals');
  click('next');
  check(elem('seek').value==='207'&&elem('detail').textContent.includes('Reef'),'first plant');
  click('moment');click('add');
  check(elem('rate').disabled&&elem('clipList').children.length===1,'first shot');
  change('round',3);
  check(elem('seek').value==='1150'&&elem('marks').children.length===2,'fourth round goals');
  elem('marks').children[1].click();
  check(elem('seek').value==='1659'&&elem('momentName').textContent.includes('Обезвреживание'),'defuse index');
  click('moment');click('add');
  check(elem('clipList').children.length===2,'paired shots');
  elem('clipList').children[1].children[2].click();
  click('json');
  const seq=JSON.parse(downloads.at(-1)[1].data);
  check(seq.length===2&&seq[0].pov===1&&seq[1].pov===4,'move cut to front');
  click('kit');
  verifyZip(downloads.at(-1)[1].data,Deck.files(rip,seq,24,'1280x720','High'));
  check(!urlMap.size&&downloads.length===2,'downloads released');
  elem('clipList').children[1].children[4].click();
  check(elem('clipList').children.length===1,'remove one');
  elem('clipList').children[0].children[4].click();
  check(!elem('rate').disabled&&elem('kit').disabled,'empty deck');
  await open('loadCuts',custom(show));
  check(elem('total').textContent.includes('696')&&elem('clipList').children.length===11,'import');
  click('json');check(plain(JSON.parse(downloads.at(-1)[1].data))===plain(show),'showcase round trip');
  click('kit');verifyZip(downloads.at(-1)[1].data,Deck.files(rip,show,24,'1280x720','High'));
  setVal('seek',1600);elem('seek').emit('input');click('snapshot');
  const named=downloads.at(-1)[1].data;
  check(named.includes('Mako')&&named.includes('<svg')&&!named.includes('<script'),'map export');
  elem('names').checked=false;elem('names').emit('change');click('snapshot');
  const safe=downloads.at(-1)[1].data;
  check(!rip.at(1600).players.some(p=>safe.includes(p.name))&&!safe.includes('Riptide.replay'),'anonymous export');
  elem('names').checked=true;elem('names').emit('change');
  await open('loadCuts',custom([edge,{...edge,frames:2}]));
  check(elem('cutNote').textContent.includes('План 2')&&elem('clipList').children.length===11,'invalid import non-destructive');
  setVal('seek',32);elem('seek').emit('input');
  key('KeyI');key('ArrowRight');key('KeyO');
  check(elem('from').value==='2'&&elem('to').value==='2.0625','keyboard marks');
  click('watchCut');tick(1000);
  check(elem('seek').value==='33'&&!paintQueue.size,'selection end');
  key('Space');tick(500);key('Space');
  check(elem('seek').value==='41'&&!paintQueue.size,'transport');
  key('ArrowLeft');check(elem('seek').value==='40','step');
  click('back');check(elem('seek').value==='8','jump back');
  click('ahead');check(elem('seek').value==='40','jump ahead');
  setVal('speed',2);click('play');tick(500);document.hidden=true;document.emit('visibilitychange');
  check(elem('seek').value==='56'&&!paintQueue.size,'speed and pause');
  elem('scoreboard').children[2].click();
  check(elem('detail').textContent.includes('Vega'),'select player');
  change('filter','me');
  check(allText(elem('marks')).includes('Vega')||allText(elem('marks')).includes('Нет событий'),'filter by slot');
  change('filter','all');click('next');
  check(Number(elem('seek').value)>56,'next event');
  click('previous');check(Number(elem('seek').value)===0,'previous event');
  change('round',1);check(elem('paths').children.length===0,'trails reset on round change');
  setVal('seek',575);elem('seek').emit('input');
  check(elem('paths').children.length>0,'movement trails');
  elem('trails').checked=false;elem('trails').emit('change');
  check(!elem('paths').children.length,'paths off');
  yes=false;
  await open('replay',rec(0));check(elem('round').children.length===4,'decline losing cuts');
  yes=true;
  await open('replay',{size:96*1024*1024+1});
  check(elem('status').textContent.includes('96')&&elem('clipList').children.length===11,'large file');
  await open('replay',{size:7,arrayBuffer:async()=>new ArrayBuffer(7)});
  check(elem('status').className==='warn'&&elem('clipList').children.length===11,'reject preserving edit');
  let resume;
  const earlier=open('replay',{name:'late',size:10,arrayBuffer:()=>new Promise(resolve=>{resume=resolve;})});
  await document.emit('drop',{dataTransfer:{files:[rec(0,'Caldera.replay')]}});
  resume(raw[1].buffer);await earlier;
  check(elem('summary').textContent.startsWith('Caldera')&&elem('clipList').children.length===0,'drop and stale reads');
  change('filter','kills');click('next');click('moment');
  check(elem('seek').value==='115'&&elem('from').value==='4.6875','first Caldera lead');
  setVal('from',11);setVal('to',2);click('add');
  check(!elem('clipList').children.length&&elem('cutNote').textContent.length>0,'reject reversed marks');
  const port=new XMLSerializer().serializeToString(elem('floor'));
  await open('replay',rec(2,'changed-name.replay'));
  check(elem('summary').textContent.includes('Fjell 12')&&elem('strip').children.length===53,'snow markers');
  check(new XMLSerializer().serializeToString(elem('floor'))!==port&&elem('seek').max==='2303','new floor');
  click('snapshot');
  check(downloads.at(-1)[0].startsWith('Fjell-R')&&downloads.at(-1)[1].data.includes('FJELL 12'),'Fjell SVG');
  await open('loadCuts',custom(north));
  check(elem('total').textContent.includes('744')&&elem('clipList').children.length===13,'Fjell plan import');
  click('kit');verifyZip(downloads.at(-1)[1].data,Deck.files(snow,north,24,'1280x720','High'));
  await open('replay',{name:'interrupted.replay',size:broken.length,arrayBuffer:async()=>broken.buffer});
  check(elem('status').textContent.includes('оборван')&&elem('instructions').textContent.includes('input.replay'),'partial file');
  check(new XMLSerializer().serializeToString(elem('floor'))===port,'restore Caldera after Fjell');
  return {views,packages,downloads:downloads.length,markers:rip.marks.length+cal.marks.length+snow.marks.length,
    badRecords:invalid.length,badCuts:badCuts.length,originalFrames:original.total};
})()
`;
const program = [script('tape'),script('deck'),script('zip'),checks,fixture,script('view'),events].join('\n');
const result=await runInNewContext(program,{html,diagrams,raw,show,north,expectedWeapons},{timeout:120000});
if(result.packages!==666||result.views!==5004)throw Error('Incomplete verification');
console.log('PASS',result);
