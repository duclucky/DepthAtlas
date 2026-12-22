'use strict';
const by=id=>document.getElementById(id);
const fmt=n=>Number(n).toLocaleString('en-US',{maximumFractionDigits:2});
const utc=t=>new Date(t).toISOString().slice(0,16).replace('T',' ')+' UTC';
const pair=k=>k==='usdc-usdc'?'USDC / USDC*':k.toUpperCase().replace('-',' / ');
const add=(box,tag,text,cls)=>{
 const el=document.createElement(tag);
 if(text!=null)el.textContent=text;
 if(cls)el.className=cls;
 box.append(el);return el;
};
const link=(box,text,url,cls)=>{const a=add(box,'a',text,cls);a.href=url;return a};
const eyebrow=(box,t)=>add(box,'div',t,'eyebrow');
const tabs=[...document.querySelectorAll('.steps button')],first=by('stage').cloneNode(true);
let vote='',report,idx=0;
const names={unfunded:'No deposit',capital:'Capital efficiency',demand:'Market impact',robust:'Resilience',coverage:'Max coverage'};
function demand(main,side,s){
 eyebrow(main,'02   /   SIX-HOUR ACTIVITY');
 add(main,'h2','How much demand would that reach?');
 add(main,'p','The three restored pairs account for '+fmt(s.proposal.incremental_activity_usdc)+' of '+fmt(s.proposal.observed_activity_usdc)+' USDC in recorded pair activity.');
 const table=add(main,'table'),head=add(table,'tr');
 for(const t of ['Policy','Spend · USDC','Pass','Added pp'])add(head,'th',t);
 for(const x of s.alternatives){
  const tr=add(table,'tr',null,x.objective==='demand'?'active':'');
  for(const t of [names[x.objective],fmt(x.spent_usdc),x.after+'/9',Number(x.volume_gain_pp).toFixed(4)])add(tr,'td',t);
 }
 add(main,'small','pp = percentage points of observed activity. No prediction of future demand.');
 eyebrow(side,vote?'YOUR VOTE  /  '+vote:'TREASURY REVIEW');
 add(side,'h2',s.proposal.decision==='WITHHOLD'?'Keep the reserve.':'Review this decision.');
 add(side,'p','The capital plan adds only '+Number(s.proposal.volume_gain_pp).toFixed(4)+' percentage points. The demand policy finds no recovery above its 1% turnover floor.');
 add(side,'p','That adds '+Number(s.proposal.increment_per_100_usdc).toFixed(4)+' USDC of activity per 100 proposed. A priority needs a stated reason, complete intervals and price checks.');
 link(side,'Test your own mandate ↗','/atlas#plan');
}
function duration(main,side){
 eyebrow(main,'03   /   RECORDED REPLAY');
 add(main,'h2','Would the plan hold up?');
 const range=add(main,'div',null,'range'),chart=add(main,'div');
 function show(w){
  for(const b of range.children)b.setAttribute('aria-pressed',String(b.textContent===w.hours+'h'));
  chart.replaceChildren();side.replaceChildren();
  add(chart,'small',utc(w.start_slot)+' → '+utc(w.end_slot));
  for(const [key,title] of [['route','Capital plan'],['buffered','Buffered native'],['cushion','Thin margins'],['flat','Flat buffer'],['unfunded','No funding']]){
   const x=w.results[key],line=add(chart,'div',null,'barline');
   add(line,'span',title+' · '+fmt(x.spent_usdc)+' USDC');add(line,'strong',x.covered+'/9');
   const m=add(chart,'meter');m.max=9;m.value=x.covered;m.setAttribute('aria-label',title+' passing pairs');
  }
  add(chart,'p','One exact window per horizon. Each starts with its own allocation and can reroute at the shared exit.');
  eyebrow(side,w.hours+'H   /   EXIT REVIEW');
  add(side,'h2',w.retained+' of '+w.entry.after+' still pass.');
  add(side,'p',w.same_best+' kept the same best path. '+w.original_paths.passed+' still pass on the original venues and splits. '+w.challenge.native_only_exit+' of nine clear the limit if external sources disappear.');
  for(const r of w.challenge.lost)add(side,'p',pair(r.pair_id)+' · '+Number(r.over_bps).toFixed(3)+' bps over the limit.');
  add(side,'p','The experimental buffer adds one slice to fragile funded markets. Here it chose the same deposits as the simple flat buffer. No advantage established.');
 }
 for(const w of report.windows)add(range,'button',w.hours+'h').onclick=()=>show(w);
 show(report.windows[2]);
}
function verify(main,side,s){
 eyebrow(main,'04   /   STELLAR EVIDENCE');
 add(main,'h2','Trace one market both ways.');
 const r=s.allocation.rows.find(x=>x.pair_id==='aqua-usdc');
 add(main,'p','AQUA / Circle USDC already passes. Its modeled deposit is zero. The contract references below belong to the liquidity providers.');
 for(const dir of ['buy','sell']){
  const q=r[dir],d=add(main,'details');
  add(d,'summary',dir.toUpperCase()+' · '+Number(q.cost_bps).toFixed(4)+' bps · '+q.legs.length+' hop'+(q.legs.length===1?'':'s'));
  for(const leg of q.legs){
   add(d,'p',leg.from+' → '+leg.to);
   add(d,'p',leg.venue);
  }
 }
 add(main,'small','Ledger reference '+s.ledger+' · USDC* denotes a different issuer. Simulations do not prove atomic execution.');
 add(main,'code','cargo run --release --locked --offline --manifest-path native/Cargo.toml -- --verify-decision');
 add(main,'small','Run from the repository after downloading locked dependencies.');
 eyebrow(side,'OFFLINE VERIFICATION');
 add(side,'h2','Recompute the decision.');
 add(side,'p','The Rust verifier checks the input digest and recalculates both directions for nine pairs at three horizons.');
 add(side,'p','Input SHA-256');
 add(side,'small',report.input_sha256);
 const p=add(side,'p');
 link(p,'Download the case JSON ↓','/api/decision').download='depthatlas-decision.json';
 link(side,'Source and method ↗','https://github.com/duclucky/DepthAtlas/blob/main/submission/Full-Orbit/Decision.md');
}
function render(i,focus=true){
 idx=i;
 const s=report.snapshot,stage=by('stage');
 tabs.forEach((b,n)=>b.setAttribute('aria-pressed',String(i===n)));
 if(!i){
  stage.replaceChildren(...first.cloneNode(true).children);
  by('amount').textContent=fmt(s.allocation.spent_usdc)+' USDC';
  by('reserve').textContent=s.allocation.before+' → '+s.allocation.after+' of 9 markets pass. The plan leaves '+fmt(s.allocation.unused_usdc)+' USDC idle.';
  for(const r of s.allocation.rows){
   const tile=add(by('matrix'),'div',pair(r.pair_id),'tile '+(r.prior?'':r.passes?'new':'fail'));
   tile.title=pair(r.pair_id)+' · '+(r.prior?'Already passing':r.passes?'Restored':'Outside limit');
   tile.setAttribute('aria-label',tile.title);
  }
  for(const b of stage.querySelectorAll('[data-vote]'))b.onclick=()=>{vote=b.dataset.vote;render(1)};
 }else{
  stage.replaceChildren(by('layout').content.cloneNode(true));
  [null,demand,duration,verify][i](...stage.children,s);
 }
 by('next').textContent=['Review demand →','Compare horizons →','Verify the case →','Open planner ↗'][i];
 if(focus)stage.focus({preventScroll:true});
}
(async()=>{
 try{
  const res=await fetch('/api/decision');
  report=await res.json();
  const {report_id,...payload}=report;
  const sha=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(JSON.stringify(payload)));
  if([...new Uint8Array(sha)].map(b=>b.toString(16).padStart(2,'0')).join('')!==report_id)throw Error();
  if(!res.ok||report.network!=='MAINNET'||report.source!=='FROZEN_MAINNET'||report.execution_authorized!==false||report.windows.length!==3||report.snapshot.allocation.rows.length!==9)throw Error();
  by('asof').textContent=utc(report.snapshot.proposal.valid_slot)+' · Recorded example · '+report.report_id.slice(0,12);
  tabs.forEach((b,i)=>b.onclick=()=>render(i));
  by('next').onclick=()=>idx===3?location.assign('/atlas#plan'):render(idx+1);
  render(0,false);by('app').hidden=false;by('loading').hidden=true;
 }catch{by('loading').textContent='Verified case unavailable. Open the planner for the latest recording.'}
})();
