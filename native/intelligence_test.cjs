'use strict';
// Exercise the shipped browser scripts against a running Rust binary without browser access.
const vm=require('node:vm'),assert=require('node:assert/strict');
const base=process.argv.includes('--public')?'https://depthatlas.xyz':'http://127.0.0.1:'+(process.argv[2]||8788);
const elements=new Map();
class Element{
 constructor(tag){this.tag=tag;this.value='';this.children=[];this.classList={toggle(){}};this.elements=[];this.parentElement={};}
 set id(v){elements.set(v,this);}
 get firstChild(){return this.children[0];}
 get lastChild(){return this.children.at(-1);}
 get options(){return this.children;}
 append(...items){this.children.push(...items);}
 replaceChildren(...items){this.children=items;}
 add(item){this.children.push(item);}
 setAttribute(k,v){this[k]=v;}
 reportValidity(){return true;}
 querySelectorAll(tag){return this.children.filter(x=>x.tag===tag);}
 querySelector(tag){return this.querySelectorAll(tag)[0];}
 click(){return this.onclick?.();}
}
const get=k=>elements.get(k);
const document={createElement:t=>new Element(t),createElementNS:(ns,t)=>new Element(t),getElementById:get,body:new Element('body')};
const read=async path=>(await fetch(base+path)).text();
(async()=>{
 const html=await read('/atlas');
 for(const [,tag,id,tail] of html.matchAll(/<(\w+) [^>]*?id="([^"]+)"([^>]*)>/g)){
  const el=new Element(tag);el.id=id;el.value=tail.match(/value="([^"]+)"/)?.[1]||'';
 }
 for(const [k,v] of Object.entries({exit:'50',issuer:'all',objective:'capital',period:'24','l-hours':'24','l-shock':'0'}))get(k).value=v;
 let unavailable=false,latest;
 const env=vm.createContext({document,URL,URLSearchParams,location:new URL(base+'/atlas'),history:{replaceState(){}},window:{addEventListener(){}},setInterval(){},Option:class{constructor(text,value){this.value=value;this.text=text;}},fetch:async(path,opt)=>{
  if(unavailable&&path==='/api/status')return Response.json({execution_authorized:false,network:'MAINNET',hosted_history:true});
  const p=opt?.body&&JSON.parse(opt.body);
  if(unavailable&&p?.dataset==='history')return new Response('',{status:503});
  const r=await fetch(base+path,opt);
  if(p?.model&&r.ok)latest=await r.clone().json();
  return r;
 }});
 const run=s=>vm.runInContext(s,env);
 await run((await read('/atlas.js')).replace('else run(review,true);','else globalThis.ready=run(review,true);'));
 await run(await read('/brief.js'));await env.ready;
 assert.equal(get('paths').querySelectorAll('button').length,9,get('state').textContent);
 assert.equal(run('scan.venue_review.risk.assets.length'),9);
 const v=run('scan.venue_review'),fund=v.paths.allocation;
 assert.equal(fund.rows.length,9);
 const proposal=run('scan.proposal');
 assert.equal(proposal.pairs.length,9);
 assert.equal(proposal.execution_authorized,false);
 assert.equal(proposal.stress_fallback,fund.rows.filter(r=>r.stress_fallback).length);
 assert.equal(proposal.recheck_at_ms,proposal.valid_slot+300000);
 assert.equal(proposal.status,fund.screening.state);
 const proposalPDF=run('routeBrief(scan)');
 assert(proposalPDF.startsWith('%PDF-1.4')&&proposalPDF.includes('Treasury route proposal')&&proposalPDF.includes(run('scan.report_id')));
 assert(proposalPDF.includes(proposal.decision));
 assert(['FUND','WITHHOLD','DEFER'].includes(proposal.decision));
 if(v.ready)assert.equal(v.alternatives.length,5);
 if(!v.ready)assert.notEqual(proposal.decision,'FUND');
 if(proposal.status==='HOLD')assert.equal(+fund.spent_usdc,0);
 if(process.argv.includes('--public')&&run('!archived')){
  for(const horizon of [1,6,24]){
   const result=await run("request('/api/performance',{...config,observed_ms:scan.frame.observed_ms,hours:72,route_horizon:"+horizon+"})");
   const r=result.route_replay;
   assert.equal(r.eligible+r.missing_end_slots.length,12);
   assert.equal(r.source,'RECORDED_ONLY');assert.equal(r.horizon,horizon);
   for(const w of r.windows){assert.equal(w.end_slot-w.start_slot,horizon*3600000);assert.equal(w.entry.spent_usdc,w.results.route.spent_usdc)}
   console.log('Route replay',horizon,r.eligible,'of 12');
  }
 }
 assert.equal(fund.execution_authorized,false);
 assert.equal(fund.after,fund.rows.filter(r=>r.buy?.passes&&r.sell?.passes).length);
 assert(fund.rows.reduce((s,r)=>s+r.units,0)<=90);
 assert(Math.abs(Number(fund.spent_usdc)+Number(fund.unused_usdc)-Number(run('config.budget_usdc')))<1e-6);
 assert.equal(v.curve.comparison.directions.length,16);
 assert.equal(v.curve.comparison.allocation_eligible,false);
 if(v.activity?.state==='COMPLETE'){
  assert.equal(v.activity.max-v.activity.min+1,360);
  assert.equal(Object.values(v.activity.counts).flatMap(x=>Object.values(x)).reduce((a,b)=>a+b,0),v.activity.events);
 }
 if(v.bell)assert(v.bell.hash.length===64&&v.bell.protocol>=30);
 if(v.registry)assert(v.registry.rows.every(r=>r.state!=='MATCH'||r.resolved===r.expected));
 assert(get('network-evidence')&&get('capital-network'));
 const launch=()=>get('launch-form').onsubmit({preventDefault(){}});
 await launch();
 assert.equal(get('l-output').querySelectorAll('details').length,3,get('l-note').textContent);
 assert.equal(latest.execution_authorized,false);
 assert.equal(latest.source_ms,run('scan.frame.observed_ms'));
 const pdf=run('launchBrief('+JSON.stringify(latest)+')');
 assert(pdf.startsWith('%PDF-1.4')&&pdf.includes(latest.report_id)&&pdf.includes('USDQ'));
 assert(pdf.slice(Number(pdf.split('startxref\n')[1].split('\n')[0])).startsWith('xref'));
 assert(run('allocationBrief(scan,plan,true)').includes('Treasury funding review'));
 get('l-shock').value='5';get('launch-form').oninput();assert.equal(get('l-output').children.length,0);
 await launch();assert.equal(latest.recommended,null);
 assert.equal(get('l-output').querySelectorAll('details').length,3,get('l-note').textContent);
 console.log('PASS routes, asset controls, launch, PDF and shock',get('state').textContent);
 if(base.startsWith('http:')){
  for(const delta of [-1,0,1])assert.equal(run('expired(scan,scan.proposal.recheck_at_ms+('+delta+'))'),delta>=0);
  assert(!run("sameReview(scan,{...scan,proposal:{...scan.proposal,input_id:'delayed context'}})"));
  assert(run('routeBrief(scan,true)').includes('HISTORICAL'));
  run("archived=false;previousScan=scan;document.visibilityState='visible';scan.venue_review.ready=false;scan.proposal.recheck_at_ms=Date.now()+60000;lastAttempt=0;replayRequest={abort(){throw Error('history interrupted')}}");
  await run("checkClock()");assert(run("scan===previousScan&&!!replayRequest"));
  run("replayRequest=null;document.visibilityState='hidden'");
  await run('checkClock(true)');assert(run('scan===previousScan'));
  unavailable=true;
  await run("document.visibilityState='visible';checkClock(true)");
  assert(!run("scan"));assert(run("!!previousScan"));
  run('scan=previousScan;plan=scan.plan');
  await run("exportScan('route')");assert.match(get('message').textContent,/Export paused/);
  console.log('PASS expiry, delayed context, hidden tab, foreground disconnect and blocked export');
  await run('archived=false;run(false,true)');
  assert.match(get('state').textContent,/Archived example/);
  assert.match(get('message').textContent,/unavailable/);
  assert.equal(run('scan.venue_review.risk.status'),'ARCHIVE');
  assert.equal(get('refresh').textContent,'Retry Mainnet');
  assert.equal(run('scan.venue_review.rows.every(r=>r.routes.sources.join()==="Native")'),true);
  await run('compare()');assert.equal(run('report.windows.length'),12);
  console.log('PASS hosted failure, labeled archive and 12 replay windows');
  unavailable=false;
  for(const invalid of [{model:'unknown'},{supply:'Infinity'},{target_bps:'0'},{code:'XLM'},{dataset:'history'},{hours:168},{depeg_pct:2},{execute:true},{include_recovery:true},{include_recovery:'true'}]){
   const r=await fetch(base+'/api/scanner',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({...latest.params,...invalid})});
   assert.equal(r.status,400,JSON.stringify(invalid));
  }
  console.log('PASS rejected unsafe or unsupported launch inputs');
 }else{
  assert.equal(run('scan.coverage.mode'),'RECORDED');
  await run('compare()');
  if(!run('report.windows.length')){
   const next=get('metrics').querySelector('button');
   assert(next&&next.textContent.includes('72'));
   await run('document.getElementById("period").value="72";compare()');
   assert.equal(run('report.requested_hours'),72);
  }
  assert.equal(run('report.eligible_hours+report.missed_hours'),run('report.requested_hours'));
  console.log('PASS observed and missing replay counts');
  if(run('canRecover')){
   get('period').value='72';get('recovery').value='include';
   await run('compare()');
   assert.equal(run('report?.replay'),'RETROSPECTIVE',get('metrics').textContent);
   const recovered=run('report');
   const frames=recovered.anchors.slice(recovered.warmup_hours);
   const affected=frames.slice(1).filter((f,i)=>f&&frames[i]&&(f.retrospective||frames[i].retrospective));
   assert.equal(recovered.recovery.reconstructed_hours,affected.length);
   assert.equal(recovered.eligible_hours+recovered.missed_hours,72);
   assert(!frames.at(-1).retrospective);
   get('l-hours').value='72';get('l-recovery').value='include';
   await launch();
   assert.equal(latest.params.include_recovery,true,get('l-note').textContent);
   assert.equal(latest.reconstructed_samples,frames.filter(f=>f?.retrospective).length);
   assert(latest.bridge_evidence.every(f=>!f.retrospective||f.retrieved_ms>f.observed_ms));
   console.log('PASS optional reconstruction',affected.length,'of 72 comparisons,',latest.reconstructed_samples,'launch samples');
  }
 }
})().catch(e=>{console.error(e);process.exitCode=1;});
