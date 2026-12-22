// Run from the workspace root with Node 18+.
// Default mode checks the gameplay layout without any compiled binaries.
// --baked requires both Blender exports and Rust navigation meshes.
import { readFileSync,writeFileSync } from "node:fs";
import { deepStrictEqual,strictEqual,throws } from "node:assert";
import { analyticalGrid,auditRoutes,diagram } from "./arena_layout.mjs";

const json=path=>JSON.parse(readFileSync(path,"utf8"));
const map=json("assets/maps/fjell.json");
const grid=analyticalGrid(map);
function compare(nav,check) {
    for(const k of ["width","depth","heights","edges"])deepStrictEqual(nav[k],check[k],k);
}
compare(json("assets/maps/caldera.nav"),analyticalGrid(json("assets/maps/caldera.json")));
let nav=grid;
if(process.argv.includes("--baked")) {
    const original=json("assets/maps/fjell_blockout.json");
    deepStrictEqual(JSON.stringify(original),JSON.stringify(map),"layers diverged");
    nav=json("assets/maps/fjell.nav");
    compare(nav,grid);
    deepStrictEqual(nav,json("assets/maps/fjell_blockout.nav"));
}
const results=auditRoutes(map,nav);
strictEqual(results.cells,9505);
strictEqual(results.sightlines,50);
strictEqual(results.routes.length,20);
function range(values) {
    return [Math.min(...values),Math.max(...values)].map(n=>n.toFixed(2));
}
const bounds=[];
for(const siteId of [0,1])for(const team of [0,1]){
    const set=results.routes.filter(r=>r.siteId===siteId&&r.team===team);
    bounds.push(["direct","other"].map(k=>range(set.map(route=>route[k].meters))));
}
deepStrictEqual(bounds,[
    [["36.79","42.30"],["37.99","42.77"]],
    [["30.28","35.53"],["32.87","36.11"]],
    [["34.01","40.42"],["35.76","42.01"]],
    [["26.06","32.18"],["30.66","35.40"]],
]);
const figure="docs/images/fjell-routes.svg";
const svg=diagram(map,results);
if(process.argv.includes("--svg"))writeFileSync(figure,svg);
else strictEqual(svg,readFileSync(figure,"utf8"),"Regenerate the plan with --svg");
const bad=JSON.parse(JSON.stringify(map));
bad.cover[16]=[16.6,0,-8.2];
throws(()=>auditRoutes(bad,grid),/Marker intersects/);
throws(()=>auditRoutes(map,{...grid,edges:grid.edges.map(()=>0)}),/outside navigation/);
console.log("PASS",results.cells,"cells, 50 protected sightlines and 20 route pairs",bounds);
