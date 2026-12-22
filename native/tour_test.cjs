'use strict';
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict');
const root=process.argv.includes('--https')?'https://depthatlas.xyz':'http://127.0.0.1:'+(process.argv[2]||8788);
class Element{
 constructor(){this.children=[];this.events={};this.textContent=''}
 addEventListener(k,f){this.events[k]=f}
 append(...x){this.children.push(...x)}
 replaceChildren(...x){this.children=x}
 setAttribute(k,v){this[k]=v}
 click(){this.events.click?.()}
}
async function simulate(d,hash=''){
 let at=0,cb,blobs=[];
 const nodes={},html=fs.readFileSync('web/demo.html','utf8');
 for(const [,id]of html.matchAll(/id="([^"]+)"/g)){assert(!nodes[id]);nodes[id]=new Element()}
 const doc=Object.assign(new Element(),{getElementById:k=>nodes[k],createElement:()=>new Element(),createElementNS:()=>new Element()});
 const context=vm.createContext({window:new Element(),location:{hash,replace:path=>{nodes.redirect=path}},document:doc,performance:{now:()=>at},
   requestAnimationFrame:f=>{cb=f;return 1},cancelAnimationFrame:()=>{cb=null},fetch:async path=>{assert.equal(path,'/api/tour');return{ok:true,json:async()=>d}},
   Blob,URL:{createObjectURL:b=>{blobs.push(b);return 'blob:local'}},setTimeout:()=>{}});
 vm.runInContext(fs.readFileSync('web/tour.js','utf8'),context);
 await new Promise(r=>setImmediate(r));
 return {nodes,doc,blobs,advance:ms=>{at+=ms;cb?.()}};
}
(async()=>{
 const data=await (await fetch(root+'/api/tour')).json();
 for(const file of ['demo.html','tour.js','tour.css','index.html','mainnet.css']){
 const res=await fetch(root+(file==='demo.html'?'/demo':file==='index.html'?(process.argv.includes('--public')?'/workspace':'/'):'/'+file));
 assert.equal(res.status,200);assert.match(res.headers.get('content-security-policy'),/connect-src 'self'/);
 assert.deepEqual(Buffer.from(await res.arrayBuffer()),fs.readFileSync('web/'+file));}
 const {nodes:n,advance,doc,blobs}=await simulate(data);
 assert.equal(n['tour-app'].hidden,false);assert.equal(n.chapters.children.length,5);
 n['tour-play'].click();advance(15999);assert.match(n['tour-title'].textContent,/100,000/);
 advance(1);assert.match(n['tour-title'].textContent,/50%/);
 for(let i=0;i<6;i++){n['tour-choices'].children[i].click();assert.equal(n['tour-insight'].children[0].textContent,data.cases[i].before+' / 9')}
 advance(22000);n['tour-choices'].children[0].click();assert.equal(n['tour-insight'].children[0].textContent,'2 / 9');
 n['tour-choices'].children[1].click();assert.equal(n['tour-insight'].children[0].textContent,'5 / 9');
 advance(26000);assert.equal(n['tour-insight'].children[0].textContent,'54.63%');
 advance(11000);assert.match(n['tour-title'].textContent,/another path/);
 assert.equal(n['tour-insight'].children[0].textContent,'5 → 8 / 9');
 n['tour-choices'].children[2].click();assert.match(n['tour-detail'].children[1].textContent,/outside/);
 advance(14999);assert.match(n['tour-play'].textContent,/Pause/);
 advance(1);assert.match(n['tour-play'].textContent,/Replay/);
 n['tour-play'].click();advance(5000);doc.hidden=true;doc.events.visibilitychange();advance(100000);
 assert.match(n['tour-time'].textContent,/0:05/);
 n['tour-seek'].events.input({target:{value:'64'}});assert.equal(n['tour-insight'].children[0].textContent,'65.74%');
 n['tour-prev'].click();n['tour-next'].click();n['tour-download'].click();
 assert.deepEqual(JSON.parse(await blobs[0].text()),data);
 assert.equal((await simulate(data,'#play')).nodes.redirect,'/decision');
 const auto=await simulate(data,'#archive');auto.advance(90000);assert.match(auto.nodes['tour-play'].textContent,/Replay/);
 for(const change of [x=>x.routes.plan.after=9,x=>x.execution_authorized=true,x=>x.network='TESTNET',x=>x.cases[3].covered=9,x=>x.history[3].summary[0].pass_pct='100']){
 const bad=structuredClone(data);change(bad);assert.equal((await simulate(bad)).nodes['tour-app'].hidden,true)}
 console.log('PASS · timeline, 6 shocks, allocation toggle, replay, visibility, export, invalid evidence, HTTP assets');
})().catch(e=>{console.error(e);process.exitCode=1});
