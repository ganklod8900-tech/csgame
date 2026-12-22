// Independent layout audit for static axis-aligned collision volumes.
// This tool does not emit .nav files. Only the Rust compiler can generate and
// publish those. Use the real map-compiler output for --baked comparisons.
// Cast down from 2.65 m in box-local coordinates as in the Rapier queries.
// Float32 rounding is important on stair nosings and the edge of a pallet.
export function analyticalGrid(map) {
    const [width,depth]=map.bounds.map(u=>u*4), length=width*depth;
    const heights=Array(length).fill(-32768),edges=Array(length).fill(0);
    const dirs=[[1,0],[0,1],[-1,0],[0,-1],[1,1],[-1,1],[-1,-1],[1,-1]];
    const f=Math.fround;
    const boxes=map.solids.map(b=>[...b.center.map((x,i)=>f(f(x)-f(b.size[i])*.5)),...b.center.map((x,i)=>f(f(x)+f(b.size[i])*.5))]);
    function blocked(x,y,z,r,h) {
        const xmin=f(x-f(r)),xmax=f(x+f(r)),ymin=f(y+f(.002)),ymax=f(y+f(h)),zmin=f(z-f(r)),zmax=f(z+f(r));
        for(const [x0,y0,z0,x1,y1,z1] of boxes)if(xmin<x1&&xmax>x0&&ymin<y1&&ymax>y0&&zmin<z1&&zmax>z0)return true;
        return false;
    }
    const local=map.solids.map(b=>[...b.center.map(f),...b.size.map(x=>f(x)*.5)]);
    function height(x,z) {
        let top=-Infinity;
        for(const [cx,cy,cz,hx,hy,hz] of local){
            if(Math.abs(f(x-cx))>hx||Math.abs(f(z-cz))>hz||cy-hy>2.65||cy+hy<-.35)continue;
            top=Math.max(top,f(f(2.65)-Math.max(0.,f(f(f(2.65)-cy)-hy))));
        }
        return top;
    }
    for(let i=0;i<length;i++){
        const x=(i%width+.5-width/2)*.5, z=(Math.floor(i/width)+.5-depth/2)*.5;
        const y=height(x,z);
        if(!Number.isFinite(y)||y>1.61)continue;
        let top=y;
        for(const dx of [-.36,.36])for(const dz of [-.36,.36])top=Math.max(top,height(f(x+f(dx)),f(z+f(dz))));
        if(top-y>.385||blocked(x,top,z,.37,1.81))continue;
        heights[i]=Math.round(top*100);
    }
    for(let i=0;i<length;i++){
        if(heights[i]===-32768)continue;
        const cx=i%width,cz=Math.floor(i/width);
        for(let d=0;d<8;d++){
            const [dx,dz]=dirs[d];
            if(cx+dx<0||cx+dx>=width||cz+dz<0||cz+dz>=depth)continue;
            const j=i+dx+dz*width;
            if(heights[j]===-32768||Math.abs(heights[i]-heights[j])>37)continue;
            if(d>=4&&(!(edges[i]&(1<<(d-4)))||!(edges[i]&(1<<((d-3)%4)))))continue;
            const x=(cx+.5-width/2)*.5+dx*.25,z=(cz+.5-depth/2)*.5+dz*.25;
            if(!blocked(x,f(Math.max(heights[i],heights[j])/100),z,.34,1.78))edges[i]|=1<<d;
        }
    }
    return {width,depth,heights,edges};
}

// Use the baked graph in both directions. The alternate must leave the primary
// lane when an eight-metre section at its midpoint is closed.
const directions=[[1,0],[0,1],[-1,0],[0,-1],[1,1],[-1,1],[-1,-1],[1,-1]];
const distance=(a,b)=>Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2]);

function requireValue(ok, message) {
    if (!ok) throw new Error(message);
}

function obstructed(map,a,b) {
    for (const {center,size} of map.solids) {
        let low=0,high=1;
        for(let i=0;i<3;i++){
            const diff=b[i]-a[i], rel=center[i]-a[i], half=size[i]/2;
            if(diff===0) {
                if (Math.abs(rel)>half) low=2;
                continue;
            }
            const u=(rel-half)/diff,v=(rel+half)/diff;
            low=Math.max(low,Math.min(u,v));
            high=Math.min(high,Math.max(u,v));
        }
        if(low<=high) return true;
    }
    return false;
}

function verifyMarkers(map,teams) {
    const markers=[...teams.flat(),...map.props,...map.targets,...map.cover];
    for (const [x,y,z] of markers) {
        const hit=map.solids.find(({center:c,size:s})=>
            Math.abs(x-c[0])<s[0]/2+.32 && Math.abs(z-c[2])<s[2]/2+.32 &&
            Math.abs(y+.89-c[1])<s[1]/2+.8899);
        requireValue(!hit,"Marker intersects geometry at "+[x,y,z]);
    }
    let checks=0;
    for(const a of teams[0]) for(const b of teams[1]) for(const h of [1.1,1.62]) {
        const eye=([x,y,z])=>[x,y+h,z];
        requireValue(obstructed(map,eye(a),eye(b)), "Exposed deployment "+[a,b,h]);
        checks++;
    }
    return checks;
}

// Entries are [cost,index]. Resolve equal lengths by cell index, matching the
// deterministic order of the original heap-based route check.
class MinHeap {
    data=[];
    before(a,b) {return a[0]===b[0]?a[1]<b[1]:a[0]<b[0];}
    push(value) {
        const data=this.data;
        let i=data.length;
        while (i && this.before(value,data[(i-1)>>1])) {
            data[i]=data[(i-1)>>1];
            i=(i-1)>>1;
        }
        data[i]=value;
    }
    pop() {
        const a=this.data, head=a[0], end=a.pop();
        if(a.length) {
            let i=0;
            while(i*2+1<a.length) {
                let j=i*2+1;
                if(j+1<a.length && this.before(a[j+1],a[j]))j++;
                if(!this.before(a[j],end)) break;
                a[i]=a[j]; i=j;
            }
            a[i]=end;
        }
        return head;
    }
}

export function auditRoutes(map,nav) {
    const {width:w,depth:h,heights,edges}=nav;
    requireValue(w===map.bounds[0]*4 && h===map.bounds[1]*4 &&
        w*h===edges.length && heights.length===edges.length, "Wrong dimensions");
    const teams=[0,1].map(side=>map.spawns.filter(s=>s.side===side).map(s=>s.center));
    requireValue(teams.every(t=>t.length===5)&&map.sites.length===2,"Expected two squads and two objectives");
    const sightlines=verifyMarkers(map,teams);
    const points=new Map(),graph=new Map();
    for(let i=0;i<edges.length;i++) if(edges[i])
        points.set(i,[(i%w+.5-w/2)*.5,heights[i]/100,(Math.floor(i/w)+.5-h/2)*.5]);
    for(const [i,p] of points) {
        const adj=[];
        for(let d=0;d<8;d++) if(edges[i]&(1<<d)) {
            const [dx,dz]=directions[d], j=i+dz*w+dx;
            requireValue(j>=0&&j<edges.length&&j%w===i%w+dx,"Invalid edge "+i);
            if(edges[j]&(1<<(d^2))) adj.push([j,distance(p,points.get(j))]);
        }
        graph.set(i,adj);
    }
    function nearest(p) {
        let best=Infinity,index;
        for(const [i,q] of points) {
            const d=distance(p,q);
            if(d<best){index=i;best=d;}
        }
        requireValue(best<.65,"Spawn outside navigation mesh "+p);
        return index;
    }
    function search(site,cut) {
        // A point exactly on the inset is a valid destination. Compare
        // squared millimetres to avoid choosing a different terminal cell
        // depending on the last place of a JS / Python hypot operation.
        const radius=Math.round((site.radius-.25)*1000);
        const inside=p=>p.reduce((s,v,i)=>s+Math.round((v-site.center[i])*1000)**2,0)<=radius*radius;
        const costs=new Float64Array(w*h).fill(Infinity);
        const next=new Int32Array(w*h).fill(-1);
        const queue=new MinHeap();
        for (const [i,p] of points) {
            if(Math.abs(p[1]-site.center[1])<.1&&inside(p)) {
                costs[i]=0; queue.push([0,i]);
            }
        }
        while(queue.data.length) {
            const [cost,i]=queue.pop();
            if(costs[i]<cost)continue;
            for(const [j,leg] of graph.get(i)) {
                const alt=cost+leg;
                if(alt>=costs[j] || (cut&&distance(points.get(j),cut)<4))continue;
                next[j]=i;costs[j]=alt;queue.push([alt,j]);
            }
        }
        return start=>{
            const path=[];
            for(let j=start;j!==-1;j=next[j]) path.push(points.get(j));
            requireValue(Number.isFinite(costs[start]),"Site unreachable from "+points.get(start));
            return {path,meters:costs[start]};
        };
    }
    const routes=[];
    for(const [siteId,site] of map.sites.entries()) {
        const main=search(site);
        const means=[];
        for(const [team,starts] of teams.entries()) {
            let sum=0;
            for(const [slot,p] of starts.entries()) {
                const start=nearest(p);
                const direct=main(start);
                const cut=direct.path[Math.floor(direct.path.length/2)];
                const other=search(site,cut)(start);
                requireValue(other.path.every(x=>distance(x,cut)>=4),"Detour crosses closure");
                requireValue(direct.meters>18&&direct.meters<55&&other.meters>=direct.meters&&other.meters<65,
                    "Out of range route "+[team,siteId,slot,direct.meters,other.meters]);
                routes.push({team,siteId,slot,direct,other,cut});
                sum+=direct.meters;
            }
            means.push(sum/starts.length);
        }
        requireValue(means[0]>means[1]&&means[0]-means[1]<14,"Review opening distances "+means);
    }
    return {sightlines,cells:points.size,routes};
}

export function diagram(arena,checked) {
    const blue="#54f0d2", orange="#ff9f56", paper="#eaf5f1", ink="#0c1c25";
    const parts=[
        '<svg xmlns="http://www.w3.org/2000/svg" width="990" height="880" viewBox="0 0 990 880">',
        '<title>Фьелл 12. Подходы команд к радару и терминалу</title>',
        '<desc>Пути с первых стартовых позиций обоих отрядов. Пунктир показывает обход при перекрытии восьми метров основного маршрута.</desc>',
        '<rect width="990" height="880" rx="15" fill="#0b1d27"/>',
        '<g font-family="DejaVu Sans,Arial,sans-serif">'
    ];
    function label(x,y,s,r,color=paper,weight=500,anchor="start") {
        parts.push(`<text x="${x}" y="${y}" font-size="${r}" fill="${color}" font-weight="${weight}" text-anchor="${anchor}">${s}</text>`);
    }
    label(39,50,"FJELL  /  12",28,blue,700);
    label(235,48,"Станция дальней связи",20);
    label(943,46,"T I D E     /     5 × 5",14,blue,700,"end");
    parts.push('<path d="M38 72H949" stroke="#486270"/><g transform="translate(397 466) scale(12)">',
        '<rect x="-29" y="-30" width="58" height="60" fill="#233b49"/>');
    for(let n=-25;n<=25;n+=5)
        parts.push(`<path d="M${n} -30v60 M-29 ${n}h58" stroke="#3a5160" stroke-width=".06"/>`);
    for(const {center:[x,y,z],size:[w,h,d]} of arena.solids) {
        if(y<0 || y>h/2+1.5)continue;
        const fill=y+h/2>2?"#7494a3":w>8||Math.min(w,d)<.5?"#3b6373":"#537180";
        parts.push(`<rect x="${+(x-w/2).toFixed(3)}" y="${+(z-d/2).toFixed(3)}" width="${w}" height="${d}" fill="${fill}" stroke="${ink}" stroke-width=".095"/>`);
    }
    for(const {center:[x,,z],radius} of arena.sites)
        parts.push(`<circle cx="${x}" cy="${z}" r="${radius}" fill="#e5fa97" fill-opacity=".15" stroke="#daf6a3" stroke-width=".15"/>`);
    for(const [route,style] of [["other",'stroke-width=".21" stroke-dasharray=".6 .46" opacity=".9"'],["direct",'stroke-width=".31"']]){
        for(const entry of checked.routes.filter(r=>r.slot===0)){
            const xy=entry[route].path.map(([x,,z])=>x+","+z).join(" ");
            parts.push(`<polyline fill="none" points="${xy}" stroke="${entry.team?orange:blue}" ${style} stroke-linecap="round" stroke-linejoin="round"/>`);
        }
    }
    for(const {center:[x,,z],side} of arena.spawns)
        parts.push(`<circle cx="${x}" cy="${z}" r=".47" stroke="${ink}" stroke-width=".12" fill="${side?orange:blue}"/>`);
    parts.push('</g>');
    for(const [i,{center:[x,,z]}] of arena.sites.entries())
        label(397+12*x,477+12*z,"AB"[i],31,paper,700,"middle");
    for(const [i,title] of ["A   Радар","B   Терминал"].entries()) {
        const y=[174,645][i];
        label(778,y,title,19,paper,700);
        label(778,y+24,["+1,44 м","Под навесом"][i],14,"#a7c0cd");
        for(let side=0;side<2;side++){
            const m=checked.routes.find(r=>r.slot===0&&r.team===side&&r.siteId===i).direct.meters;
            label(778,y+63+side*26,side?"Защита":"Атака",15,side?orange:blue);
            label(943,y+63+side*26,m.toFixed(1).replace(".",",")+" м",15,paper,600,"end");
        }
    }
    label(778,372,"Маршруты",16,paper,700);
    for(let i=0;i<2;i++){
        const y=406+32*i;
        parts.push(`<path d="M778 ${y-5}h28" stroke="${paper}" stroke-width="2.5" stroke-dasharray="${i?"5 3":"28"}"/>`);
        label(816,y,i?"Обход":"Кратчайший",14);
    }
    ["Первые позиции","обеих команд.","Обход рассчитан","при перекрытии","участка длиной 8 м."].forEach((s,i)=>label(778,480+20*i,s,14,"#b2c9d2"));
    parts.push(`<path d="M794 810v6h120v-6" fill="none" stroke="${paper}" stroke-width="2"/>`);
    label(854,803,"10 м",14,paper,500,"middle");
    return parts.concat('</g></svg>',"").join("\n");
}
