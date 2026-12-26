// Run from the root with node tests/frames.mjs. No npm packages needed.
// Exercises the inline viewer and event handlers with a small DOM fixture.
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
const read = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const html = read('tools/windows/FrameLab.html');
const batch = read('tools/windows/RunBenchmark.cmd');
const labels = ['baseline','both','shadows','visibility'];
const reports = labels.map(k=>JSON.parse(read('benchmarks/results/llvmpipe/'+k+'.json')));
const fullRun = JSON.parse(read('benchmarks/results/llvmpipe/win64-alpha2-2026-12-21.json'));
const script = id => html.split('<script id="'+id+'">')[1].split('</script>')[0];
function check(v,reason){if(!v)throw Error(reason);}
check(!/innerHTML|https?:\/\/[^w]|\beval\(|fetch\(/.test(html),'unexpected HTML execution or remote dependencies');
check(html.includes("connect-src 'none'"),'viewer must work offline');
check(batch.includes('--map %VENUE% --tour 0 --clean --frames 1452 --warmup 12 --size %SIZE% --preset %PRESET% --benchmark timing.json'),
  'benchmark configuration');
check(batch.includes('if defined PROCESSOR_IDENTIFIER set PROCESSOR_IDENTIFIER>>system.txt'),
  'no trailing space on the SET prefix under cmd.exe');
check([...batch.matchAll(/set "SIZE=(\d+x\d+)"/g)].length===6,'6 explicit resolutions');
check([...batch.matchAll(/set "PRESET=(\w+)"/g)].length===5,'5 presets');
const fixture = String.raw`
class Node {
  constructor(tag) { this.tag=tag;this.children=[];this.events={};this.attrs={};this.textContent='';this.files=[]; }
  append(child){this.children.push(child);}
  replaceChildren(...nodes){this.children=nodes;}
  setAttribute(k,v){this.attrs[k]=String(v);}
  addEventListener(type,fn){this.events[type]=fn;}
  emit(type,extra={}){return this.events[type]({preventDefault(){},...extra});}
  getScreenCTM(){return {inverse(){return {};}};}
}
class DOMPoint {constructor(x,y){this.x=x;this.y=y;} matrixTransform(){return this;}}
const nodes=new Map();
for(const [,id] of html.matchAll(/\bid="([a-zA-Z]+)"/g)){
  check(!nodes.has(id),'duplicate id '+id);
  nodes.set(id,new Node(id));
}
const get=id=>{const n=nodes.get(id);check(n,'missing '+id);return n;};
const document={getElementById:get,createElement:t=>new Node(t),createElementNS:(_,t)=>new Node(t)};
get('rate').value='144';
`;
const assertions = String.raw`
(async()=>{
  const near=(a,b)=>Math.abs(a-b)<.0001;
  const copy=v=>JSON.parse(JSON.stringify(v));
  const throws=(fn,msg)=>{let rejected=false;try{fn();}catch{rejected=true;}check(rejected,'accepted '+msg);};
  const actual=reports.map(d=>Timings.parse(d)),expected=[2.775132,4.906094,3.310130,3.827485];
  for(const [i,a] of actual.entries()){
    check(a.summary.frames===106&&a.summary.gpuSamples===106,'count');
    check(near(a.summary.fps,expected[i])&&near(a.summary.low_1,reports[i].report.low_1),'fps');
    check(a.summary.low_01===null&&a.summary.p99<=a.summary.peak,'percentile');
    check(Timings.budget(a.samples,144).longest===106,'longest run');
    check(Timings.compare(actual[0],a).reason,'free camera');
  }
  const full=Timings.parse(fullRun);
  check(full.summary.frames===1440&&full.summary.threadSamples===1440&&full.summary.gpuSamples===1440,'full windows run');
  check(full.raw.os==='windows'&&full.raw.arch==='x86_64'&&full.raw.first_sample===12,'real win64 metadata');
  for(const name of ['low_1','low_01','thread_ms','fps']){
    check(near(full.summary[name],full.raw.report[name]),'cross-check '+name);
  }
  for(const n of [1,2,3,99,100,101,999,1000,1001,1440,2400]) {
    const samples=Array.from({length:n},(_,i)=>({frame:i?5:15,cpu:2,gpu:i%2?null:4}));
    const s=Timings.stats(samples);
    check(near(s.fps,1000*n/(5*n+10)),'mean '+n);
    check(s.gpuSamples===Math.ceil(n/2)&&s.gpu_ms===4,'partial gpu '+n);
    check(s.median===(n===1?15:n===2?10:5),'median '+n);
    check(s.p99===(n<100?15:5),'p99 '+n);
    for(const [size,v] of [[100,s.low_1],[1000,s.low_01]]){
      const slow=Math.ceil(n/size);
      check(n<size?v===null:near(v,1000*slow/(5*slow+10)),'tail '+n);
    }
    const area=Timings.segment(samples,n-1,n);
    check(area.frames===1&&area.mean_ms===(n===1?15:5),'single frame '+n);
  }
  const ms=[1000/144,8,12,4,8,9,10,5].map(frame=>({frame}));
  const b=Timings.budget(ms,144);
  check(b.misses===5&&b.longest===3&&b.within===37.5,'frame budget');
  for(const rate of [60,120,144,165,240,360])check(near(Timings.budget(ms,rate).limit,1000/rate),'limit');
  throws(()=>Timings.budget(ms,0),'bad rate');
  throws(()=>Timings.segment(ms,2,2),'empty interval');
  throws(()=>Timings.segment(ms,-1,4),'negative interval');
  const mutations=[
    d=>d.report.frames++,d=>d.report.fps+=1,d=>d.report.low_01=0,d=>d.samples_ms[0].gpu=-1,
    d=>d.samples_ms[0].cpu=null,d=>d.samples_ms[0].frame=0,d=>d.samples_ms[0].frame=Infinity,
    d=>d.adapter=null,d=>d.size[1]=0,d=>d.warmup_frames=-1,d=>d.tour_start=-5,d=>d.map="port",d=>d.map=null,
    d=>d.settings.vsync='false',d=>d.report.ram_mib=-1,d=>d.settings=null,
    d=>{d.report.frames=2401;d.samples_ms=Array(2401).fill(d.samples_ms[0]);}
  ];
  for(const fn of mutations){const d=copy(reports[0]);fn(d);throws(()=>Timings.parse(d),'invalid data '+fn);}
  const tour=reports.map(d=>({...copy(d),tour_start:0,fixed_step:true}));
  const measured=copy(tour[0]);
  measured.version='0.1.0-alpha.2';measured.arch='x86_64';
  measured.first_sample=measured.warmup_frames;
  measured.rendered_frames=measured.first_sample+measured.samples_ms.length;
  measured.samples_ms[0].thread=0;measured.samples_ms[1].thread=6;
  measured.report.thread_ms=3;
  const stamped=Timings.parse(measured);
  check(stamped.summary.threadSamples===2&&stamped.summary.thread_ms===3,'thread time');
  throws(()=>Timings.parse({...measured,first_sample:0}),'wrong measured range');
  measured.report.thread_ms=2;
  throws(()=>Timings.parse(measured),'invalid thread mean');
  measured.report.thread_ms=3;
  const offset={...measured,first_sample:measured.first_sample+10,rendered_frames:measured.rendered_frames+10};
  check(Timings.compare(stamped,Timings.parse(offset)).reason,'shifted window');
  const a=Timings.parse(tour[0]), c=Timings.parse(tour[1]);
  check(near(Timings.compare(a,c).delta,100*(c.summary.mean_ms/a.summary.mean_ms-1)),'delta');
  for(const diff of [{size:[1024,768]},{adapter:'other'},{os:'other'},{processors:3},
      {tour_start:1},{warmup_frames:4},{clean:false},{fixed_step:false},{texture_errors:1}]) {
    check(Timings.compare(a,Timings.parse({...tour[1],...diff})).reason,'disallow '+JSON.stringify(diff));
  }
  const snow=Timings.parse({...tour[0],map:'fjell'});
  check(snow.kind.includes('Fjell 12')&&Timings.compare(snow,c).reason,'prevent cross-map comparisons');
  check(Timings.compare(snow,Timings.parse({...tour[1],map:'fjell'})).delta!=null,'Fjell pair');
  check(Timings.compare(Timings.parse({...tour[0],map:'caldera'}),c).delta!=null,'legacy Caldera');
  const noGPU=copy(tour[0]);noGPU.samples_ms.forEach(s=>s.gpu=null);noGPU.report.gpu_ms=null;
  check(Timings.parse(noGPU).summary.gpu_ms===null,'gpu unavailable');
  const file=(d,name='timing.json')=>({name,size:100,text:async()=>JSON.stringify(d)});
  const input=async(id,f)=>{get(id).files=[f];return get(id).emit('change');};
  const print=n=>n.textContent+' '+n.children.map(print).join(' ');
  const plotted=()=>get('graph').children.filter(n=>n.tag==='polyline');
  await input('a',file(reports[0],'<file>'));
  check(!get('results').hidden&&get('nameA').textContent.startsWith('<file>'),'open one');
  check(get('cards').children.length===1&&plotted().length===1,'one plot');
  await input('b',file(reports[1]));
  check(get('comparison').textContent.includes('Caldera')&&plotted().length===2,'unaligned');
  await input('a',file(tour[0]));await input('b',file(tour[1]));
  check(get('comparison').textContent.includes('B к A'),'aligned');
  check(plotted().every(n=>n.attrs.points.split(' ').length===106&&!/NaN|Infinity/.test(n.attrs.points)),'polyline');
  get('graph').emit('pointermove',{clientX:984,clientY:12,pointerType:'mouse'});
  check(get('cursor').value==='106','pointer');
  get('cursor').value='20'; get('cursor').emit('input');
  check(get('readout').textContent.startsWith('№ 20 '),'slider');
  get('peak').emit('click');
  const peak=Math.max(a.summary.peak,c.summary.peak);
  check([a,c].some(r=>r.samples[Number(get('cursor').value)-1].frame===peak),'jump to peak');
  get('rate').value='240';get('rate').emit('change');
  check(get('limit').textContent.includes('4,17'),'target switch');
  get('start').value='22';get('end').value='7';get('span').emit('submit');
  check(!get('rangeError').hidden,'reversed bounds');
  get('start').value='7';get('span').emit('submit');
  check(get('rangeError').hidden&&print(get('cards')).includes('1 из 106 кадров'),'one selected');
  check(get('graph').children.filter(n=>n.tag==='circle').length===2,'one point each');
  get('all').emit('click');
  check(get('cursor').max==='106'&&plotted().length===2,'reset range');
  await input('b',file(noGPU));
  check(print(get('cards')).includes('0 из 106'),'gpu sample count');
  const short=copy(noGPU);
  short.samples_ms=short.samples_ms.slice(0,12);
  Object.assign(short.report,Timings.stats(short.samples_ms));
  await input('b',file(short));
  get('start').value='15';get('end').value='50';get('span').emit('submit');
  check(print(get('cards')).includes('нет кадров'),'short report');
  await input('b',file({}));
  check(get('nameB').className==='bad'&&plotted().length===1,'invalid report');
  await input('b',{size:8000000});
  check(get('nameB').textContent.includes('4 МиБ'),'file size');
  await input('b',{size:6,text:async()=>'{oops'});
  check(get('nameB').textContent.includes('JSON'),'malformed');
  let resume;
  const slow=input('a',{size:2,name:'slow',text:()=>new Promise(resolve=>{resume=resolve;})});
  await input('a',file(tour[1],'new'));
  resume(JSON.stringify(tour[0]));await slow;
  check(get('nameA').textContent.startsWith('new'),'stale read');
  await get('clearA').emit('click');
  check(get('results').hidden&&!get('blank').hidden,'clear');
  return {reports:actual.length+1,rejected:mutations.length,frames:actual.reduce((n,r)=>n+r.samples.length,full.samples.length),
    rates:6,fixture:'OK'};
})()
`;
const result = await runInNewContext([fixture,script('metrics'),script('view'),assertions].join('\n'),
  {html,reports,check,fullRun}, {timeout:15000});
console.log('PASS', result);
