//! Generates a self-contained `overview.html` force-directed graph of the index.

use crate::graph::CodeGraph;
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
struct VizNode {
    id: i64,
    label: String,
    kind: String,
    lang: String,
    path: String,
    line: u32,
    deg: u32,
}

#[derive(Serialize)]
struct VizEdge {
    source: i64,
    target: i64,
    kind: String,
}

#[derive(Serialize)]
struct VizData {
    title: String,
    generated_at: String,
    nodes: Vec<VizNode>,
    edges: Vec<VizEdge>,
}

/// Render `overview.html` for the given graph to `path`.
pub fn write_overview(graph: &CodeGraph, title: &str, generated_at: &str, path: &Path) -> Result<()> {
    let export = graph.to_export();
    let data = VizData {
        title: title.to_string(),
        generated_at: generated_at.to_string(),
        nodes: export
            .nodes
            .iter()
            .map(|n| VizNode {
                id: n.id,
                label: n.name.clone(),
                kind: n.kind.clone(),
                lang: n.lang.clone(),
                path: n.path.clone(),
                line: n.start_line,
                deg: n.degree,
            })
            .collect(),
        edges: export
            .edges
            .iter()
            .map(|e| VizEdge {
                source: e.source,
                target: e.target,
                kind: e.kind.clone(),
            })
            .collect(),
    };
    let json = serde_json::to_string(&data)?;
    let html = TEMPLATE.replace("/*__DATA__*/", &json);
    std::fs::write(path, html).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

const TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<title>Rustdex — Codebase Graph</title>
<style>
  html,body{margin:0;height:100%;background:#15161a;color:#cfd2dc;font:13px/1.4 -apple-system,Segoe UI,Roboto,sans-serif;overflow:hidden}
  #hud{position:fixed;top:10px;left:12px;z-index:10;pointer-events:none}
  #hud h1{font-size:14px;margin:0 0 2px;font-weight:600;color:#e8eaf0}
  #hud .sub{color:#8a8f9c;font-size:11px}
  #legend{position:fixed;top:10px;right:12px;z-index:10;text-align:right;font-size:11px}
  #legend span{display:inline-block;margin-left:8px}
  #legend i{display:inline-block;width:9px;height:9px;border-radius:50%;margin-right:3px;vertical-align:middle}
  #search{position:fixed;bottom:12px;left:12px;z-index:10}
  #search input{background:#23252e;border:1px solid #34384a;color:#cfd2dc;border-radius:6px;padding:6px 9px;width:220px;outline:none}
  #tip{position:fixed;z-index:20;background:#23252e;border:1px solid #34384a;border-radius:6px;padding:6px 9px;display:none;pointer-events:none;max-width:340px}
  #tip b{color:#e8eaf0}
  #tip .k{color:#8a8f9c}
  canvas{display:block}
</style>
</head>
<body>
<div id="hud"><h1 id="title">Rustdex</h1><div class="sub" id="sub"></div></div>
<div id="legend"></div>
<div id="search"><input id="q" placeholder="filter symbols…"/></div>
<div id="tip"></div>
<canvas id="c"></canvas>
<script>
const DATA = /*__DATA__*/;
const COLORS = {rust:"#dea584",python:"#4b8bbe",javascript:"#e8d44d",typescript:"#3178c6",tsx:"#3178c6",
  go:"#00ADD8",java:"#c97c3a",c:"#9aa0aa",cpp:"#f34b7d",csharp:"#4ec820",ruby:"#d34a4a",php:"#7782c4",file:"#6b7180"};
const color = n => COLORS[n.lang] || "#9aa0aa";

document.getElementById("title").textContent = DATA.title || "Rustdex";
document.getElementById("sub").textContent =
  DATA.nodes.length + " nodes · " + DATA.edges.length + " edges · " + (DATA.generated_at||"");
const legend = document.getElementById("legend");
[...new Set(DATA.nodes.map(n=>n.lang))].sort().forEach(l=>{
  const s=document.createElement("span");
  s.innerHTML='<i style="background:'+(COLORS[l]||"#9aa")+'"></i>'+l; legend.appendChild(s);
});

const cv = document.getElementById("c"), ctx = cv.getContext("2d");
let W,H,DPR=window.devicePixelRatio||1;
function resize(){W=cv.width=innerWidth*DPR;H=cv.height=innerHeight*DPR;cv.style.width=innerWidth+"px";cv.style.height=innerHeight+"px";}
resize(); addEventListener("resize",resize);

// Build nodes/edges with positions.
const idx = new Map();
const N = DATA.nodes.map((n,i)=>{idx.set(n.id,i);
  return {...n, x:(Math.random()-0.5)*800, y:(Math.random()-0.5)*800, vx:0, vy:0, r:3+Math.sqrt(n.deg||0)*1.6};});
const E = DATA.edges.map(e=>({s:idx.get(e.source), t:idx.get(e.target), kind:e.kind})).filter(e=>e.s!=null&&e.t!=null);
const adj = N.map(()=>[]); E.forEach(e=>{adj[e.s].push(e.t);adj[e.t].push(e.s);});

// Force simulation (grid-accelerated repulsion).
let alpha=1.0;
const CELL=60;
function step(){
  if(alpha<0.02) return;
  const grid=new Map();
  for(let i=0;i<N.length;i++){const gx=Math.floor(N[i].x/CELL),gy=Math.floor(N[i].y/CELL);
    const k=gx+","+gy;(grid.get(k)||grid.set(k,[]).get(k)).push(i);}
  // Repulsion from neighbors in 3x3 cells.
  for(let i=0;i<N.length;i++){const a=N[i];const gx=Math.floor(a.x/CELL),gy=Math.floor(a.y/CELL);
    for(let dx=-1;dx<=1;dx++)for(let dy=-1;dy<=1;dy++){const c=grid.get((gx+dx)+","+(gy+dy));if(!c)continue;
      for(const j of c){if(j<=i)continue;const b=N[j];let ddx=a.x-b.x,ddy=a.y-b.y;let d2=ddx*ddx+ddy*ddy+0.01;
        if(d2>CELL*CELL*9)continue;const f=900/d2;const d=Math.sqrt(d2);ddx/=d;ddy/=d;
        a.vx+=ddx*f;a.vy+=ddy*f;b.vx-=ddx*f;b.vy-=ddy*f;}}}
  // Springs.
  for(const e of E){const a=N[e.s],b=N[e.t];let dx=b.x-a.x,dy=b.y-a.y;const d=Math.sqrt(dx*dx+dy*dy)+0.01;
    const f=(d-40)*0.015;dx/=d;dy/=d;a.vx+=dx*f;a.vy+=dy*f;b.vx-=dx*f;b.vy-=dy*f;}
  // Gravity toward center + integrate.
  for(const a of N){a.vx-=a.x*0.002;a.vy-=a.y*0.002;a.x+=a.vx*alpha;a.y+=a.vy*alpha;a.vx*=0.85;a.vy*=0.85;}
  alpha*=0.992;
}

// View transform.
let scale=1, ox=0, oy=0, drag=null, panning=false, lastX,lastY, hover=-1, pinned=null, filter="";
cv.addEventListener("wheel",ev=>{ev.preventDefault();const f=ev.deltaY<0?1.1:0.9;
  const mx=ev.clientX*DPR,my=ev.clientY*DPR;ox=mx-(mx-ox)*f;oy=my-(my-oy)*f;scale*=f;},{passive:false});
cv.addEventListener("mousedown",ev=>{const p=toWorld(ev);const i=pick(p);
  if(i>=0){drag=i;pinned=i;}else{panning=true;}lastX=ev.clientX;lastY=ev.clientY;});
addEventListener("mousemove",ev=>{
  if(drag>=0){const p=toWorld(ev);N[drag].x=p.x;N[drag].y=p.y;N[drag].vx=0;N[drag].vy=0;alpha=Math.max(alpha,0.3);}
  else if(panning){ox+=(ev.clientX-lastX)*DPR;oy+=(ev.clientY-lastY)*DPR;lastX=ev.clientX;lastY=ev.clientY;}
  else{const p=toWorld(ev);hover=pick(p);showTip(ev);}
});
addEventListener("mouseup",()=>{drag=null;panning=false;});
function toWorld(ev){return {x:(ev.clientX*DPR-ox-W/2)/scale,y:(ev.clientY*DPR-oy-H/2)/scale};}
function pick(p){let best=-1,bd=1e9;for(let i=0;i<N.length;i++){const dx=N[i].x-p.x,dy=N[i].y-p.y;const d=dx*dx+dy*dy;
  const rr=(N[i].r+4)*(N[i].r+4);if(d<rr&&d<bd){bd=d;best=i;}}return best;}
const tip=document.getElementById("tip");
function showTip(ev){if(hover<0){tip.style.display="none";return;}const n=N[hover];
  tip.innerHTML="<b>"+esc(n.label)+"</b> <span class='k'>"+n.kind+"</span><br><span class='k'>"+esc(n.path)+":"+n.line+"</span>";
  tip.style.display="block";tip.style.left=(ev.clientX+12)+"px";tip.style.top=(ev.clientY+12)+"px";}
function esc(s){return (s||"").replace(/[&<>]/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;"}[c]));}
document.getElementById("q").addEventListener("input",e=>{filter=e.target.value.toLowerCase();});

function draw(){
  ctx.setTransform(1,0,0,1,0,0);ctx.clearRect(0,0,W,H);
  ctx.setTransform(scale,0,0,scale,ox+W/2,oy+H/2);
  // Edges.
  ctx.lineWidth=0.6/scale;
  for(const e of E){const a=N[e.s],b=N[e.t];
    ctx.strokeStyle=e.kind==="contains"?"rgba(120,128,150,0.18)":"rgba(120,170,230,0.30)";
    ctx.beginPath();ctx.moveTo(a.x,a.y);ctx.lineTo(b.x,b.y);ctx.stroke();}
  // Highlight set when a node is pinned/hovered.
  const focus = pinned!=null?pinned:hover;
  const near = new Set(); if(focus>=0){near.add(focus);adj[focus].forEach(j=>near.add(j));}
  // Nodes.
  for(let i=0;i<N.length;i++){const n=N[i];
    const match = !filter || n.label.toLowerCase().includes(filter) || n.path.toLowerCase().includes(filter);
    const dim = (focus>=0 && !near.has(i)) || !match;
    ctx.globalAlpha = dim?0.12:1;
    ctx.fillStyle = n.kind==="file" ? "#3b3f4d" : color(n);
    ctx.beginPath();ctx.arc(n.x,n.y,n.r,0,6.2832);ctx.fill();
    if(n.kind==="file"){ctx.strokeStyle="#5a6072";ctx.lineWidth=0.8/scale;ctx.stroke();}
  }
  ctx.globalAlpha=1;
  // Labels for big or focused nodes.
  ctx.fillStyle="#cfd2dc";ctx.font=(11/scale)+"px sans-serif";
  for(let i=0;i<N.length;i++){const n=N[i];
    if(n.r>6 || near.has(i)){ctx.fillText(n.label, n.x+n.r+2, n.y+3);}}
}
function loop(){step();draw();requestAnimationFrame(loop);}
loop();
</script>
</body>
</html>
"##;
