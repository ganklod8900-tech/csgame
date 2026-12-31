// Run manually with node tests/rooms.mjs. No packages or server required.
// The DOM fixture tests the event handlers and downloads, not browser layout.
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
const read = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const html = read('tools/windows/MatchSetup.html');
function footprint([,x0,z0,x1,z1]) {
  const f=Math.fround;
  return f(f(f(x1)-f(x0))*f(f(z1)-f(z0)));
}
for(const key of ['caldera','fjell']) {
const map = JSON.parse(read('assets/maps/'+key+'.json'));
const want = {
  bounds:map.bounds,
  spawns:map.spawns.map(s=>[s.center[0],s.center[2],s.side]),
  sites:map.sites.map(s=>[s.center[0],s.center[2],s.radius]),
  walls:map.solids.filter(b=>b.center[1]>0 && b.center[1]-b.size[1]/2<=2.1)
    .map(b=>[b.center[0],b.center[2],b.size[0],b.size[2],Math.round((b.center[1]+b.size[1]/2)*10)/10]),
  cover:map.cover.map(p=>[p[0],p[2]]),
  ladders:map.ladders.map(s=>[s.center[0],s.center[2]]),
  props:map.props.map(p=>[p[0],p[2]]),
  places:JSON.parse(read('assets/maps/'+key+'.places.json')).map(p=>[p.name,...p.min,...p.max])
    .sort((a,b)=>footprint(a)-footprint(b))
};
const staticMap = html.split('id="'+key+'">')[1].split('</script>')[0];
if (JSON.stringify(want)!==JSON.stringify(JSON.parse(staticMap))) throw Error('Room diagram is out of date for '+key);
}
const script = id=>html.split('<script id="'+id+'">')[1].split('</script>')[0];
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
function testRooms() {
  check(RoomZip.checksum(RoomZip.utf8('123456789')) === 0xcbf43926, 'CRC32 test vector');
  rejects(() => RoomZip.make({'../server.json':'no'}), 'relative ZIP traversal');
  rejects(() => RoomZip.make({'/server.json':'no'}), 'absolute ZIP path');
  const bools=[true,false];
  const risky='Реле #7 ⚓ " & exit /b 5 & %PATH% !';
  let count=0;
  for (const map of ['caldera','fjell'])
  for (const mode of Object.keys(Room.presets))
  for (const bots of bools)
  for (const difficulty of ['Recruit','Operator','Veteran'])
  for (const hz of [64,128])
  for (const friendly of bools)
  for (const once of bools)
  for (const record of bools)
  for (const lan of bools)
  for (const speed of [45,145]) {
    const input={...Room.presets[mode],map,mode,bots,difficulty,hz,friendly,once,record,lan,
                 ip:'192.168.23.9',speed,name:risky,port:55212};
    const files=Room.files(input);
    const server=JSON.parse(files['Room/server.json']);
    const host=files['Room/Host.cmd'],join=files['Room/Join.cmd'];
    const address=lan?'192.168.23.9:55212':'127.0.0.1:55212';
    check(server.map===map && host.includes('ID='+map+'-') && join.includes(Room.maps[map]),'venue');
    check(server.name===risky && server.bind===address && server.once===once,'server data');
    check(server.rules.mode===mode && server.rules.hz===hz && server.rules.speed===speed/100,'rules');
    check(server.rules.friendly_fire===(mode!=='Deathmatch' && friendly),'teams');
    check(server.bots===bots && server.difficulty===difficulty,'bots');
    check(host.includes('--record ')===record && host.includes('--config "%~dp0server.json"'),'recording');
    check(join.includes('--connect '+address+'\r\n'),'join address');
    for(const cmd of [host,join]) {
      check(!cmd.includes('%PATH%') && !cmd.includes('exit /b 5'),'name leaked into shell');
      check(/^[\x00-\x7f]+$/.test(cmd) && !cmd.replaceAll('\r\n','').includes('\n'),'batch encoding');
    }
    verifyZip(RoomZip.make(files),files);
    count++;
  }
  for(const ip of ['127.0.0.1','0.0.0.0','8.8.8.8','192.168.0.256','192.168.1.1 & echo X',
      '172.15.1.4','172.32.0.1','10.001.2.3','10.1.1.1:81','10.0.0.1\nstart','%1']) {
    rejects(()=>Room.build({lan:true,ip}),'bad host was accepted '+ip);
  }
  for(const ip of ['10.33.9.1','172.16.0.1','172.31.25.5','192.168.0.8']) {
    check(Room.build({lan:true,ip}).config.bind === ip+':29370','LAN range');
  }
  for(const opts of [{map:'../fjell'},{map:'constructor'},{map:['fjell']},{map:'port & exit'},{mode:'Training'},{mode:'__proto__'},{wait:0},{wait:11},{hz:32},{speed:146},
      {disarm:2.2},{name:' '},{name:'r\u200ble'},{name:'X'.repeat(49)},{port:65536},{half:0},
      {port:'29370 & quit'},{difficulty:'Pro'},{bots:'false'},{live:NaN},{buy:Infinity}]) {
    rejects(()=>Room.build(opts),'bad option was accepted '+JSON.stringify(opts));
  }
  return count;
}`;
const fixture = String.raw`const fields = new Map();
const listeners={};
const mock=(id='')=>({
  id,hidden:false,checked:false,disabled:false,value:'',children:[],textContent:'',
  dataset:{},attributes:{},
  setAttribute(k,v){this.attributes[k]=String(v)},
  addEventListener(k,fn){listeners[id+':'+k]=fn},
  replaceChildren(){this.children.length=0},
  appendChild(el){this.children.push(el)},
  getScreenCTM(){return {inverse(){return {}}}},
  createSVGPoint(){return {matrixTransform(){return this}}},
  click(){if(this.download)downloads.push([this.download,this.href])},
  remove(){}
});
for(const [,id] of html.matchAll(/\bid="([^"]+)"/g)){
  if(fields.has(id)) throw Error('Duplicate HTML id '+id);
  fields.set(id,mock(id));
}
for(const key of ['caldera','fjell'])fields.get(key).textContent=html.split('id="'+key+'">')[1].split('</script>')[0];
const buttons=[...html.matchAll(/data-mode="(\w+)"/g)].map(([,mode])=>({...mock(),dataset:{mode}}));
const downloads=[];
const document={
  getElementById(id){if(!fields.has(id)) throw Error('missing field '+id);return fields.get(id)},
  querySelectorAll(tag){check(tag==='[data-mode]','mode selector');return buttons},
  body:mock(),createElement:mock,createElementNS:mock
};
class Blob{constructor(parts,attrs){this.bytes=parts[0]; this.type=attrs.type}}
const URL={createObjectURL:v=>v,revokeObjectURL:()=>{}};
const setTimeout=()=>0;
`;
const handlers = String.raw`check(field("addr").textContent==='127.0.0.1:29370','loopback first');
check(field('bundle').disabled===false && field('network').hidden===true,'ready');
const mapped=field("chart").children.length;
field('cover').checked=true;field('cover').oninput();
check(field('chart').children.length===mapped+46,'cover markers');
listeners['chart:click']({clientX:-22,clientY:-5});
listeners['chart:click']({clientX:22,clientY:-5});
check(field('ruler').textContent==='44,0 м','site distance');
check(field('leg').textContent==='A · Водозабор → B · Ретранслятор','Caldera landmarks');
field('map').value='fjell';field('map').oninput();
check(!pins.length && field('name').value==='Fjell 12' && field('venue').textContent==='FJELL','map switch');
check(field('leg').textContent==='','switch clears labels');
listeners['chart:pointermove']({clientX:4.35,clientY:-20.25});
check(field('district').textContent==='A · Радар','hover at A');
listeners['chart:pointermove']({clientX:3.5,clientY:-26.74});
check(field('district').textContent==='A · Стремянка','precise ladder');
listeners['chart:pointerleave']();
check(field('district').textContent==='Наведите курсор','leave chart');
const snow=field('chart').children.length;
field('cover').checked=false; field('cover').oninput();
check(field('chart').children.length===snow-50,'Fjell cover markers');
listeners['chart:click']({clientX:4.35,clientY:-20.25});
listeners['chart:click']({clientX:4.4,clientY:19.6});
check(field('ruler').textContent==='39,9 м','Fjell site distance');
check(field('leg').textContent==='A · Радар → B · Терминал','Fjell landmarks');
field('bundle').onclick();
check(downloads.at(-1)[0]==='Fjell-Room.zip','zip naming');
verifyZip(downloads.at(-1)[1].bytes,Room.files(readValues()));
field('name').value='Northbound';
field('map').value='caldera';field('map').oninput();
check(field('name').value==='Northbound','custom room name');
field('clear').onclick();
check(pins.length===0,'clear ruler');
for(const el of buttons){
  el.onclick();
  check(JSON.parse(field('json').textContent).rules.mode===el.dataset.mode,'mode switch');
  check(field('respawnRow').hidden===(el.dataset.mode==='Relay'),'respawn mode');
  field('lan').checked=true;field('ip').value='';field('lan').oninput();
  check(field('bundle').disabled && field('rulesFile').disabled,'missing address');
  field('ip').value='192.168.40.7';field('ip').oninput();
  check(!field('bundle').disabled && field('addr').textContent==='192.168.40.7:29370','local address');
  field('bundle').onclick();field('rulesFile').onclick();
  verifyZip(downloads.at(-2)[1].bytes,Room.files(readValues()));
  check(JSON.parse(downloads.at(-1)[1].bytes).rules.mode===el.dataset.mode,'downloaded JSON');
  field('reset').onclick();
}
check(downloads.length===7,'download count');
check(field("addr").textContent==='127.0.0.1:29370','safe reset');
({ids:fields.size,mapped,buttons:buttons.length,downloads:downloads.length})`;
const program = [fixture, script('core'), checks, 'const count = testRooms();', script('view'),
  handlers, ';({configurations:count,downloads:downloads.length});'].join('\n');
const result = runInNewContext(program, { html }, { timeout:120000 });
if (result.configurations!==2304 || result.downloads!==7) throw Error('Incomplete test matrix');
console.log('PASS', result);
