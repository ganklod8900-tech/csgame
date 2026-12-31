// Run from the repository root with Node 18+. The inputs are real, committed server measurements.
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';

const html=readFileSync('tools/windows/TickLab.html','utf8');
const measurements='benchmarks/results/cadence-win64-2026-12-21/';
const series=JSON.parse(readFileSync(measurements+'summary.json','utf8')).runs;
const reports=[...series['64'],...series['128']].map(entry=>{
    const raw=readFileSync(measurements+entry.file);
    if(createHash('sha256').update(raw).digest('hex')!==entry.sha256) throw new Error(entry.file+' has changed');
    return JSON.parse(raw);
});
async function verify() {
    const extract = id => {
        const match=html.match(new RegExp('<script[^>]+id="'+id+'">([\\s\\S]*?)</script>'));
        if (!match) throw new Error('Missing script '+id);
        return match[1];
    };
    const check=(condition,msg)=>{ if(!condition) throw new Error(msg); };
    const same=(a,b,label)=>check(JSON.stringify(a)===JSON.stringify(b),label);
    const logic=extract('logic'), ui=extract('view'), fixture=extract('fixture');
    const api=Function(logic+'\nreturn {decode,parseText,peakRound,peakPhase,csv,ms}')();
    const clone=value=>JSON.parse(JSON.stringify(value));
    check(!/innerHTML|fetch\(|localStorage|eval\(|createElement\(.script|XMLHttpRequest/.test(logic+ui),'local-only');
    check(!/<script[^>]+src=|<link |<img |url\(|<iframe/.test(html),'no external resources');
    check(html.includes("connect-src 'none'"),'no connections');
    check(reports.length>=8,'Expected eight archived Win64 trials');
    same(JSON.parse(fixture),reports[5].server,'built-in sample matches the server report');
    let count=0,clients=0;
    for (const report of reports) {
        const m=api.decode(report);
        same(m,api.parseText('\uFEFF'+JSON.stringify(report.server)),'direct metric import');
        const csv=api.csv(m).trim().split('\r\n').map(row=>row.split(','));
        const head=csv.shift();
        check(new Set(head).size===head.length && head.includes('p99_us'),'unique CSV fields');
        check(m.rounds.length===csv.length,'round count');
        for (const [i,r] of m.rounds.entries()) {
            check(csv[i].length===head.length,'CSV layout');
            for (const k of ['round','reason','peak_tick','first_tick','last_tick','site','p99_us','mean_tick_us',
                              'simulation_us','over_budget','bytes','score0','score1','tickrate','mode']) {
                const value=k==='mode'||k==='tickrate'?m[k]:k.startsWith('score')?r.score[Number(k[5])]:r[k];
                same(csv[i][head.indexOf(k)],String(value??''),k);
            }
            if(r.first_tick+r.ticks-1===r.last_tick) {
                const ticks=[r.buy_ticks,r.live_ticks,r.armed_ticks,r.end_ticks];
                const stage=api.peakPhase(r);
                check(stage>=0 && stage<4,'known phase');
                const start=r.first_tick+ticks.slice(0,stage).reduce((s,n)=>s+n,0);
                check(start<=r.peak_tick && r.peak_tick<start+ticks[stage],'correct phase');
            }
            count++;
        }
        const peak=api.peakRound(m);
        if (peak>=0) check(m.rounds[peak].max_tick_us===m.max_tick_us,'matching peak');
        clients+=report.clients.length;
    }
    const original=api.parseText(fixture);
    check(api.peakRound(original)===3 && original.peak_tick===7541,'sample peak');
    check(api.peakPhase(original.rounds[3])===1,'sample peak phase');
    const change=fn=>{const m=clone(original);fn(m,m.rounds[0]);return m;};
    function reject(fn) {
        let refused=false;
        try {api.decode(change(fn));} catch(e) {refused=true;}
        check(refused,'accepted '+fn.toString());
    }
    const queued=change(m=>{
        m.reader={packets:m.received+4,overflow:3,pending_at_stop:1,oversized:0,
                  queue_wait_us:m.received*600,max_queue_wait_us:1600,cpu_us:800000};
    });
    same(api.decode(queued),queued,'worker metrics');
    for (const bad of [{overflow:-1}, {packets:0}, {pending_at_stop:129},
                       {queue_wait_us:0}, {max_queue_wait_us:1}, {oversized:-1},
                       {cpu_us:'unknown'}]) {
        reject(m=>m.reader={...queued.reader,...bad});
    }
    reject(m=>m.reader=null);
    for(const fn of [
        m=>m.rounds=Array(199).fill(m.rounds[0]),m=>m.tickrate=300,m=>m.mode='__proto__',
        m=>m.actual_hz=Infinity,m=>m.ticks=0,m=>m.mean_tick_us=-1,m=>m.waiting_ticks++,m=>m.cpu_samples=m.ticks+1,
        m=>m.max_tick_us+=3,m=>m.peak_tick=m.ticks+1,m=>m.bytes=Number.MAX_SAFE_INTEGER+1,
        (m,r)=>r.live_ticks++,(m,r)=>r.attack=3,(m,r)=>r.score=[1,'a'],(m,r)=>r.reason='=cmd()',
        (m,r)=>r.site=3,(m,r)=>r.p99_us=null,(m,r)=>r.p50_us=r.p95_us+1,(m,r)=>r.first_tick=r.peak_tick+1,
        (m,r)=>r.rejected=null,(m,r)=>r.peak_tick=0,(m,r)=>r.max_batch=11,(m,r)=>r.sent=m.sent+1
    ]) reject(fn);
    for(const s of ['null','[]','{}','{"tickrate":64}','{']) {
        let ok=false;
        try{api.parseText(s);} catch(e) {ok=true;}
        check(ok,'invalid JSON accepted');
    }
    const partial=change((m,r)=>{r.last_tick--;r.ticks--;r.live_ticks--;m.waiting_ticks++;r.reason=null;});
    api.decode(partial);
    check(api.peakPhase({...partial.rounds[0],last_tick:partial.rounds[0].last_tick+1})===-1,'pause does not imply phase');
    const overflow=change((m,r)=>{
        m.max_tick_us=r.max_tick_us=87000;
        m.peak_receive_us=87000-m.peak_simulation_us-m.peak_replication_us;
        m.peak_tick=r.peak_tick;
        r.p99_us=null;r.overflow_samples=32;
    });
    api.decode(overflow);
    check(api.ms(null).startsWith('≥') && api.csv(overflow).split('\r\n')[1].includes(',,'),'censored percentile');
    const empty=change(m=>{m.rounds=[];m.waiting_ticks=m.ticks-m.final_ticks;});
    api.decode(empty);
    const archived=change(m=>{
        m.archived_rounds=1;
        m.archived_ticks=m.rounds.shift().ticks;
    });
    api.decode(archived);
    const injected=change((m,r)=>{r.name='=1+1';m.players=['alice'];r.address='127.0.0.1';r.score0='=x';});
    same(api.csv(api.decode(injected)),api.csv(original),'no private or imported CSV values');

    // A deterministic DOM double for file races, navigation and text output.
    // This test does not measure browser layout or native downloads.
    class Element {
        constructor(tag) {
            this.tag=tag;this.children=[];this.handlers={};this.style={};this.attr={};this.textContent='';
        }
        replaceChildren(){this.children=[];}
        append(x){this.children.push(x);}
        setAttribute(k,v){this.attr[k]=v;}
        querySelectorAll(tag){return this.children.filter(n=>n.tag===tag);}
        addEventListener(k,fn){this.handlers[k]=fn;}
        click(){if (!this.disabled) this.handlers.click();}
        scrollIntoView(){}
        focus(){}
        words(){return this.textContent+this.children.map(x=>x.words()).join(' ');}
    }
    const nodes=new Map(Array.from(html.matchAll(/ id="(\w+)"/g),m=>[m[1],new Element(m[1])]));
    const el=id=>nodes.get(id);
    el('fixture').textContent=fixture;
    const dom={getElementById:el,createElement:tag=>new Element(tag)};
    const app=Function('document',logic+'\n'+ui+'\nreturn {openFile,showExample,display,active:()=>active};')(dom);
    const buttons=()=>el('rounds').querySelectorAll('button');
    check(buttons().length===4 && buttons()[3].attr['aria-pressed']==='true','default peak selection');
    check(el('peak').words().replace(/\s/g,'').includes('7541'),'peak label');
    buttons()[0].click();
    check(el('roundDetail').words().includes('раунд 1'),'select first round');
    el('jump').click();
    check(el('roundDetail').words().includes('раунд 4'),'jump back to peak');
    app.display(queued,'reader');
    check(!el('reader').hidden && el('reader').words().includes('Поток приёма UDP'),'worker details');
    check(el('reader').words().includes('1,600') && el('reader').words().includes('0,600'),'queue timing units');
    check(el('breakdown').words().includes('чтения очереди'),'worker is not socket timing');
    app.display(empty,'empty');
    check(el('reader').hidden && !el('reader').children.length,'direct read clears worker values');
    check(!buttons().length && el('save').disabled && el('jump').disabled && el('roundDetail').hidden,'no rounds');
    app.display(overflow,'overflow');
    check(el('roundDetail').words().includes('≥'),'censored readout');
    const file=(report,name='local.json')=>({name,size:128,text:()=>Promise.resolve(JSON.stringify(report))});
    for(const data of reports){
        await app.openFile(file(data));
        check(!el('message').textContent,'imported');
        check(el('source').textContent==='local.json','local source');
        same(app.active(),data.server,'active report');
        for(const b of buttons()){
            b.click();
            check(b.attr['aria-pressed']==='true','pressed');
            check(!/undefined|NaN|Infinity/.test(el('roundDetail').words()),'round data');
        }
    }
    const retained=app.active();
    await app.openFile({size:2**21+1,text(){throw new Error('unexpected read');}});
    check(el('message').textContent.includes('2 МиБ') && app.active()===retained,'size limit');
    await app.openFile(file({}));
    check(el('message').textContent && app.active()===retained,'bad import leaves active report');
    let complete;
    const slow=app.openFile({name:'old',size:100,text:()=>new Promise(resolve=>{complete=resolve;})});
    await app.openFile(file(archived,'<new>'));
    complete(fixture);
    await slow;
    same(app.active(),archived,'a delayed read cannot replace the latest file');
    check(el('source').textContent==='<new>' && !el('source').children.length,'name is plain text');
    el('example').click();
    same(app.active(),original,'load sample again');
    return {reports:reports.length,rounds:count,clients};
}
console.log('PASS Tick Lab',await verify());
