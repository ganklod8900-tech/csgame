// Keep both offline Windows tools self contained. Only embed numeric geometry.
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
        const start='<script type="application/json" id="'+id+'">';
        const index=html.indexOf(start), end=html.indexOf('</script>',index);
        if (index<0 || end<0 || html.lastIndexOf(start)!==index) throw Error(name+' needs one diagram for '+id);
        html=html.slice(0,index+start.length)+JSON.stringify(data)+html.slice(end);
    }
    if(html!==original) {
        if (check) throw Error('Run node tools/windows/maps.mjs to refresh '+name);
        writeFileSync(file,html);
    }
    console.log(name+'   Caldera 07 + Fjell 12');
}
