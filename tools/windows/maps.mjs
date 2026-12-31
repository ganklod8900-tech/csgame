// Keep both offline Windows tools self contained. Embed trusted coordinates and escape all designer labels.
import {readFileSync, writeFileSync} from 'node:fs';
const check=process.argv.includes('--check');
for(const name of ['MatchSetup','ReplayDesk']) {
    const file=new URL(name+'.html',import.meta.url);
    const original=readFileSync(file,'utf8');
    let html=original;
    for(const id of ['caldera','fjell']) {
        const map=JSON.parse(readFileSync(new URL('../../assets/maps/'+id+'.json',import.meta.url),'utf8'));
        const flat=p=>[p[0],p[2]];
        const data={
            bounds:map.bounds,
            spawns:map.spawns.map(s=>[...flat(s.center),s.side]),
            sites:map.sites.map(s=>[...flat(s.center),s.radius]),
            walls:map.solids.filter(b=>b.center[1]>0 && b.center[1]-b.size[1]/2<=2.1)
               .map(b=>[...flat(b.center),...flat(b.size),Math.round((b.center[1]+b.size[1]/2)*10)/10]),
            ...(name==='MatchSetup'?{cover:map.cover.map(flat)}:{}),
            ladders:map.ladders.map(l=>flat(l.center)),
            props:map.props.map(flat)
        };
        if (!Object.values(data).flat(2).every(Number.isFinite)) throw Error('Invalid coordinates for '+id);
        const regions=JSON.parse(readFileSync(new URL('../../assets/maps/'+id+'.places.json',import.meta.url),'utf8'));
        if (!Array.isArray(regions) || !regions.length || regions.length>256) throw Error('Invalid labels for '+id);
        data.places=regions.map(({name,min,max})=>{
            if (typeof name!=='string' || !name || name.trim()!==name || [...name].length>20 ||
                ![min,max].every(p=>Array.isArray(p) && p.length===2 && p.every(x=>Number.isFinite(x) && Math.abs(x)<=4096)) ||
                max[0]-min[0]<.25 || max[1]-min[1]<.25) throw Error('Invalid map label in '+id);
            return [name,...min,...max];
        });
        // Keep the same stable precedence as tide_assets::places (f32 dimensions).
        const f=Math.fround;
        const area=([,a,b,c,d])=>f(f(f(c)-f(a))*f(f(d)-f(b)));
        data.places.sort((a,b)=>area(a)-area(b));
        const start='<script type="application/json" id="'+id+'">';
        const index=html.indexOf(start), end=html.indexOf('</script>',index);
        if (index<0 || end<0 || html.lastIndexOf(start)!==index) throw Error(name+' needs one diagram for '+id);
        html=html.slice(0,index+start.length)+JSON.stringify(data).replaceAll('<','\\u003c')+html.slice(end);
    }
    if(html!==original) {
        if (check) throw Error('Run node tools/windows/maps.mjs to refresh '+name);
        writeFileSync(file,html);
    }
    console.log(name+'   Caldera 07 + Fjell 12');
}
